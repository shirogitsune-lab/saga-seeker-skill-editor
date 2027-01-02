// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Bounded, zero-dependency pre-decode image security checks, EXIF orientation parser,
//! RIFF/WEBP container validator, square crop validator, and additional-icon label rules (R3-S3).

use crate::CoreError;

/// Maximum accepted encoded image size (64 MiB).
pub const MAX_IMAGE_ENCODED_BYTES: usize = 64 * 1024 * 1024;
/// Maximum accepted width or height in pixels.
pub const MAX_IMAGE_DIMENSION: u32 = 16_384;
/// Maximum accepted total pixel count (`width * height`).
pub const MAX_IMAGE_PIXELS: u64 = 64_000_000;
/// Maximum accepted estimated peak decode/convert memory (256 MiB).
pub const MAX_IMAGE_ESTIMATED_PEAK_BYTES: u64 = 256 * 1024 * 1024;
/// Fixed reserve for 512×512 WebP output encoding (16 MiB, matching Python `image_pipeline.py`).
pub const WEBP_OUTPUT_RESERVE_BYTES: u64 = 16 * 1024 * 1024;
/// Canonical output icon dimension.
pub const ICON_TARGET_SIZE: u32 = 512;
/// Maximum additional icons (`data.subIcons`).
pub const MAX_ADDITIONAL_ICONS: usize = 8;
/// Maximum UTF-16 code units for new/edited additional icon labels.
pub const MAX_ADDITIONAL_ICON_LABEL_UTF16: usize = 20;
/// Required data URI prefix for embedded WebP icons.
pub const ICON_WEBP_DATA_URI_PREFIX: &str = "data:image/webp;base64,";

/// Supported raster formats for pre-decode inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

/// EXIF Orientation tag values (1..=8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExifOrientation {
    #[default]
    Normal = 1,
    FlipHorizontal = 2,
    Rotate180 = 3,
    FlipVertical = 4,
    Transpose = 5,
    Rotate90Cw = 6,
    Transverse = 7,
    Rotate270Cw = 8,
}

impl ExifOrientation {
    pub fn from_u16(value: u16) -> Option<Self> {
        match value {
            1 => Some(Self::Normal),
            2 => Some(Self::FlipHorizontal),
            3 => Some(Self::Rotate180),
            4 => Some(Self::FlipVertical),
            5 => Some(Self::Transpose),
            6 => Some(Self::Rotate90Cw),
            7 => Some(Self::Transverse),
            8 => Some(Self::Rotate270Cw),
            _ => None,
        }
    }

    /// Returns `true` for orientations 5..=8 that swap width and height after rotation.
    pub const fn swaps_axes(self) -> bool {
        matches!(
            self,
            Self::Transpose | Self::Rotate90Cw | Self::Transverse | Self::Rotate270Cw
        )
    }
}

/// Stage-by-stage simultaneous pixel and working buffer peak memory estimate (bytes).
///
/// Matches the exact buffer lifetimes of `image_pipeline::convert_image_to_512_webp_with_encoder`:
/// 1. Decode: `decoded_buf`
/// 2. EXIF orientation: in-place for 1..=4 (`decoded_buf`), 1 rotated copy + in-place flip for 5..=8 (`2 * decoded_buf`)
/// 3. Crop: zero-copy move for full-frame crop (`decoded_buf`), else `decoded_buf + crop_decoded_buf` (source dropped immediately)
/// 4. RGBA8 conversion (`into_rgba8`): zero-copy move if already RGBA8 (`crop_rgba8_buf`), else `crop_decoded_buf + crop_rgba8_buf`
/// 5. Resize (`imageops::resize` to 512×512): zero-copy if `side == 512`, else `crop_rgba8_buf + (side * 512 * 16) + (512 * 512 * 4)`
/// 6. Encode 512×512 WebP: `(512 * 512 * 4) + WEBP_OUTPUT_RESERVE_BYTES`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineMemoryEstimate {
    pub decode_bytes: u64,
    pub orientation_bytes: u64,
    pub crop_bytes: u64,
    pub rgba8_convert_bytes: u64,
    pub resize_bytes: u64,
    pub encode_bytes: u64,
    pub peak_bytes: u64,
}

/// Verified pre-decode image metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImagePreDecodeInfo {
    pub format: ImageFormat,
    pub encoded_bytes: usize,
    pub width: u32,
    pub height: u32,
    pub pixel_count: u64,
    pub decoded_bytes_per_pixel: u8,
    pub decoded_is_rgba8: bool,
    pub estimated_peak_bytes: u64,
    pub orientation: ExifOrientation,
    pub has_alpha: bool,
}

impl ImagePreDecodeInfo {
    /// Returns `(width, height)` after applying EXIF orientation axis swap.
    pub const fn oriented_dimensions(&self) -> (u32, u32) {
        if self.orientation.swaps_axes() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

/// Checked square crop rectangle in oriented pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquareCropRect {
    pub x: u32,
    pub y: u32,
    pub side: u32,
}

/// Rejects external URLs and SVG inputs before any local image handling.
pub fn reject_external_url_or_svg(input: &str) -> Result<(), CoreError> {
    let trimmed = input.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("ftp://")
        || lower.starts_with("//")
    {
        return Err(CoreError::InvalidEdit(
            "external image URLs are forbidden".to_owned(),
        ));
    }
    if lower.starts_with("data:image/svg+xml")
        || lower.starts_with("<svg")
        || lower.starts_with("<?xml")
        || lower.ends_with(".svg")
    {
        return Err(CoreError::InvalidEdit(
            "SVG images are not supported".to_owned(),
        ));
    }
    Ok(())
}

/// Computes exact stage-by-stage simultaneous peak memory for the 512×512 WebP pipeline.
///
/// Uses checked arithmetic throughout and returns [`CoreError::SpanOverflow`] on overflow.
pub fn estimate_pipeline_peak_bytes(
    width: u32,
    height: u32,
    decoded_bytes_per_pixel: u8,
    decoded_is_rgba8: bool,
    orientation: ExifOrientation,
    crop: SquareCropRect,
) -> Result<PipelineMemoryEstimate, CoreError> {
    if width == 0 || height == 0 || decoded_bytes_per_pixel == 0 {
        return Err(CoreError::InvalidEdit(
            "image dimensions and color depth must be positive".to_owned(),
        ));
    }
    let (ow, oh) = if orientation.swaps_axes() {
        (height, width)
    } else {
        (width, height)
    };
    let crop = validate_square_crop(ow, oh, crop)?;

    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(CoreError::SpanOverflow)?;
    let decoded_buf = pixels
        .checked_mul(u64::from(decoded_bytes_per_pixel))
        .ok_or(CoreError::SpanOverflow)?;

    // Stage 1: Decode
    let decode_bytes = decoded_buf;

    // Stage 2: EXIF orientation (1..=4 in-place; 5..=8 allocate 1 rotated buffer + in-place flip)
    let orientation_bytes = if orientation.swaps_axes() {
        decoded_buf.checked_mul(2).ok_or(CoreError::SpanOverflow)?
    } else {
        decoded_buf
    };

    // Stage 3: Square crop (full-frame moves ownership with 0 extra allocation; partial crop
    // allocates cropped buffer while source is live, then drops source immediately)
    let crop_pixels = u64::from(crop.side)
        .checked_mul(u64::from(crop.side))
        .ok_or(CoreError::SpanOverflow)?;
    let crop_decoded_buf = crop_pixels
        .checked_mul(u64::from(decoded_bytes_per_pixel))
        .ok_or(CoreError::SpanOverflow)?;
    let is_full_frame_crop = crop.x == 0 && crop.y == 0 && crop.side == ow && crop.side == oh;
    let crop_bytes = if is_full_frame_crop {
        decoded_buf
    } else {
        decoded_buf
            .checked_add(crop_decoded_buf)
            .ok_or(CoreError::SpanOverflow)?
    };

    // Stage 4: Convert cropped image to RGBA8 via `into_rgba8` (zero-copy when already ImageRgba8)
    let crop_rgba8_buf = crop_pixels.checked_mul(4).ok_or(CoreError::SpanOverflow)?;
    let rgba8_convert_bytes = if decoded_is_rgba8 {
        crop_rgba8_buf
    } else {
        crop_decoded_buf
            .checked_add(crop_rgba8_buf)
            .ok_or(CoreError::SpanOverflow)?
    };

    // Stage 5: Resize to 512×512 (`imageops::resize` allocates `vertical_sample` Rgba32FImage
    // of `crop.side × 512 × 16` bytes + target `512 × 512 × 4` bytes while `cropped_rgba` is live)
    let target_rgba8_buf = u64::from(ICON_TARGET_SIZE)
        .checked_mul(u64::from(ICON_TARGET_SIZE))
        .and_then(|px| px.checked_mul(4))
        .ok_or(CoreError::SpanOverflow)?;
    let resize_bytes = if crop.side == ICON_TARGET_SIZE {
        crop_rgba8_buf
    } else {
        let vertical_tmp_f32 = u64::from(crop.side)
            .checked_mul(u64::from(ICON_TARGET_SIZE))
            .and_then(|px| px.checked_mul(16))
            .ok_or(CoreError::SpanOverflow)?;
        crop_rgba8_buf
            .checked_add(vertical_tmp_f32)
            .and_then(|v| v.checked_add(target_rgba8_buf))
            .ok_or(CoreError::SpanOverflow)?
    };

    // Stage 6: Lossy WebP encode of 512×512 RGBA8
    let encode_bytes = target_rgba8_buf
        .checked_add(WEBP_OUTPUT_RESERVE_BYTES)
        .ok_or(CoreError::SpanOverflow)?;

    let peak_bytes = decode_bytes
        .max(orientation_bytes)
        .max(crop_bytes)
        .max(rgba8_convert_bytes)
        .max(resize_bytes)
        .max(encode_bytes);

    Ok(PipelineMemoryEstimate {
        decode_bytes,
        orientation_bytes,
        crop_bytes,
        rgba8_convert_bytes,
        resize_bytes,
        encode_bytes,
        peak_bytes,
    })
}

/// Validates encoded byte length, dimensions, and total pixel count without assuming a specific
/// color depth or crop.
fn check_image_dimensions_and_size(
    width: u32,
    height: u32,
    encoded_bytes: usize,
) -> Result<u64, CoreError> {
    if encoded_bytes == 0 {
        return Err(CoreError::InvalidEdit("image buffer is empty".to_owned()));
    }
    if encoded_bytes > MAX_IMAGE_ENCODED_BYTES {
        return Err(CoreError::InputTooLarge {
            actual: encoded_bytes,
            max: MAX_IMAGE_ENCODED_BYTES,
        });
    }
    if width == 0 || width > MAX_IMAGE_DIMENSION {
        return Err(CoreError::InvalidEdit(format!(
            "image width {width} out of bounds 1..={MAX_IMAGE_DIMENSION}"
        )));
    }
    if height == 0 || height > MAX_IMAGE_DIMENSION {
        return Err(CoreError::InvalidEdit(format!(
            "image height {height} out of bounds 1..={MAX_IMAGE_DIMENSION}"
        )));
    }
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(CoreError::SpanOverflow)?;
    if pixel_count > MAX_IMAGE_PIXELS {
        return Err(CoreError::InvalidEdit(format!(
            "image pixel count {pixel_count} exceeds maximum {MAX_IMAGE_PIXELS}"
        )));
    }
    Ok(pixel_count)
}

/// Enforces all fixed pre-decode dimension, pixel-count, peak-memory, and overflow bounds
/// (conservative 2×RGBA8 + 16 MiB reserve fallback when format/orientation/crop are unknown).
pub fn check_image_bounds(
    width: u32,
    height: u32,
    encoded_bytes: usize,
) -> Result<(u64, u64), CoreError> {
    let pixel_count = check_image_dimensions_and_size(width, height, encoded_bytes)?;
    let rgba_bytes = pixel_count.checked_mul(4).ok_or(CoreError::SpanOverflow)?;
    let peak = rgba_bytes
        .checked_mul(2)
        .and_then(|v| v.checked_add(WEBP_OUTPUT_RESERVE_BYTES))
        .ok_or(CoreError::SpanOverflow)?;
    if peak > MAX_IMAGE_ESTIMATED_PEAK_BYTES {
        return Err(CoreError::MemoryLimitExceeded {
            estimated: peak,
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        });
    }
    Ok((pixel_count, peak))
}

/// Inspects PNG/JPEG/WebP headers without decoding full pixel buffers and enforces all bounds.
pub fn validate_image_before_decode(
    encoded: &[u8],
    expected_format: Option<ImageFormat>,
) -> Result<ImagePreDecodeInfo, CoreError> {
    if encoded.is_empty() {
        return Err(CoreError::InvalidEdit("image buffer is empty".to_owned()));
    }
    if encoded.len() > MAX_IMAGE_ENCODED_BYTES {
        return Err(CoreError::InputTooLarge {
            actual: encoded.len(),
            max: MAX_IMAGE_ENCODED_BYTES,
        });
    }

    // Reject SVG/XML payloads disguised as raster files.
    let trimmed = encoded
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|pos| &encoded[pos..])
        .unwrap_or(&[]);
    if trimmed.len() >= 4
        && (trimmed[..4].eq_ignore_ascii_case(b"<svg")
            || (trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case(b"<?xml")))
    {
        return Err(CoreError::InvalidEdit(
            "SVG/XML payload is not a supported raster image".to_owned(),
        ));
    }

    let (format, width, height, orientation, has_alpha, decoded_bytes_per_pixel, decoded_is_rgba8) =
        if encoded.starts_with(b"\x89PNG\r\n\x1a\n") {
            let (w, h, alpha, bpp, is_rgba8) = parse_png_header(encoded)?;
            (
                ImageFormat::Png,
                w,
                h,
                ExifOrientation::Normal,
                alpha,
                bpp,
                is_rgba8,
            )
        } else if encoded.starts_with(b"\xff\xd8") {
            let (w, h, orient) = parse_jpeg_header(encoded)?;
            // Conservative JPEG decode upper bound: up to 4 bpp (CMYK/YCCK) and requires RGBA8 conversion.
            (ImageFormat::Jpeg, w, h, orient, false, 4, false)
        } else if encoded.len() >= 12 && &encoded[0..4] == b"RIFF" && &encoded[8..12] == b"WEBP" {
            let (w, h, alpha) = parse_webp_header(encoded)?;
            // WebP decodes to Rgba8 (4 bpp) when alpha is present, Rgb8 (3 bpp, conservatively 4) otherwise.
            (
                ImageFormat::Webp,
                w,
                h,
                ExifOrientation::Normal,
                alpha,
                4,
                alpha,
            )
        } else {
            return Err(CoreError::InvalidEdit(
                "unsupported or corrupt image signature".to_owned(),
            ));
        };

    if let Some(exp) = expected_format
        && exp != format
    {
        return Err(CoreError::InvalidEdit(format!(
            "image format mismatch: expected {exp:?}, detected {format:?}"
        )));
    }

    let pixel_count = check_image_dimensions_and_size(width, height, encoded.len())?;
    let (ow, oh) = if orientation.swaps_axes() {
        (height, width)
    } else {
        (width, height)
    };
    let default_crop = center_square_crop(ow, oh)?;
    let mem_est = estimate_pipeline_peak_bytes(
        width,
        height,
        decoded_bytes_per_pixel,
        decoded_is_rgba8,
        orientation,
        default_crop,
    )?;
    if mem_est.peak_bytes > MAX_IMAGE_ESTIMATED_PEAK_BYTES {
        return Err(CoreError::MemoryLimitExceeded {
            estimated: mem_est.peak_bytes,
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        });
    }

    Ok(ImagePreDecodeInfo {
        format,
        encoded_bytes: encoded.len(),
        width,
        height,
        pixel_count,
        decoded_bytes_per_pixel,
        decoded_is_rgba8,
        estimated_peak_bytes: mem_est.peak_bytes,
        orientation,
        has_alpha,
    })
}

/// Validates a `data:image/webp;base64,...` URI and returns the decoded WebP bytes alongside
/// verified pre-decode metadata (strict base64 + RIFF/WEBP container + bounds).
pub fn decode_validated_webp_data_uri(
    data_uri: &str,
) -> Result<(Vec<u8>, ImagePreDecodeInfo), CoreError> {
    reject_external_url_or_svg(data_uri)?;
    let Some(b64) = data_uri.strip_prefix(ICON_WEBP_DATA_URI_PREFIX) else {
        return Err(CoreError::InvalidEdit(
            "icon data URI must start with data:image/webp;base64,".to_owned(),
        ));
    };
    let max_b64_len = MAX_IMAGE_ENCODED_BYTES.div_ceil(3) * 4;
    if b64.is_empty() || b64.len() > max_b64_len {
        return Err(CoreError::InvalidEdit(
            "base64 payload is empty or exceeds 64 MiB limit".to_owned(),
        ));
    }
    let decoded = decode_strict_base64(b64)?;
    let info = validate_image_before_decode(&decoded, Some(ImageFormat::Webp))?;
    Ok((decoded, info))
}

/// Validates a `data:image/webp;base64,...` URI (strict base64 + RIFF/WEBP container + bounds).
pub fn validate_webp_data_uri(data_uri: &str) -> Result<ImagePreDecodeInfo, CoreError> {
    decode_validated_webp_data_uri(data_uri).map(|(_, info)| info)
}

/// Validates a new or edited additional icon label (non-blank, ≤ 20 UTF-16 code units).
pub fn validate_additional_icon_label(label: &str) -> Result<(), CoreError> {
    if label.trim().is_empty() {
        return Err(CoreError::InvalidEdit(
            "additional icon label must not be blank".to_owned(),
        ));
    }
    let utf16_units = label.encode_utf16().count();
    if utf16_units > MAX_ADDITIONAL_ICON_LABEL_UTF16 {
        return Err(CoreError::InvalidEdit(format!(
            "additional icon label exceeds {MAX_ADDITIONAL_ICON_LABEL_UTF16} UTF-16 units ({utf16_units})"
        )));
    }
    Ok(())
}

/// Validates an existing loadable additional icon label during lossless history/recovery
/// restoration (`AUD-146`), matching `diagnose_sub_icons` (`chars().count() <= 20`).
///
/// New or edited user inputs must continue to use [`validate_additional_icon_label`].
pub fn validate_loadable_sub_icon_label(label: &str) -> Result<(), CoreError> {
    let char_count = label.chars().count();
    if char_count > 20 {
        return Err(CoreError::InvalidEdit(format!(
            "loadable additional icon label exceeds 20 Unicode scalar values ({char_count})"
        )));
    }
    Ok(())
}

/// Computes the centered maximum square crop for oriented image dimensions.
pub fn center_square_crop(
    oriented_width: u32,
    oriented_height: u32,
) -> Result<SquareCropRect, CoreError> {
    if oriented_width == 0 || oriented_height == 0 {
        return Err(CoreError::InvalidEdit(
            "crop source dimensions must be positive".to_owned(),
        ));
    }
    let side = oriented_width.min(oriented_height);
    let x = (oriented_width - side) / 2;
    let y = (oriented_height - side) / 2;
    Ok(SquareCropRect { x, y, side })
}

/// Validates an explicit square crop rectangle against oriented image dimensions.
pub fn validate_square_crop(
    oriented_width: u32,
    oriented_height: u32,
    rect: SquareCropRect,
) -> Result<SquareCropRect, CoreError> {
    if rect.side == 0 {
        return Err(CoreError::InvalidEdit(
            "square crop side must be positive".to_owned(),
        ));
    }
    let right = rect
        .x
        .checked_add(rect.side)
        .ok_or(CoreError::SpanOverflow)?;
    let bottom = rect
        .y
        .checked_add(rect.side)
        .ok_or(CoreError::SpanOverflow)?;
    if right > oriented_width || bottom > oriented_height {
        return Err(CoreError::InvalidEdit(
            "square crop rectangle exceeds image bounds".to_owned(),
        ));
    }
    Ok(rect)
}

fn parse_png_header(data: &[u8]) -> Result<(u32, u32, bool, u8, bool), CoreError> {
    if data.len() < 33 {
        return Err(CoreError::InvalidEdit("truncated PNG header".to_owned()));
    }
    let ihdr_len = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    if ihdr_len != 13 || &data[12..16] != b"IHDR" {
        return Err(CoreError::InvalidEdit("invalid PNG IHDR chunk".to_owned()));
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    let bit_depth = data[24];
    let color_type = data[25];
    let has_alpha = matches!(color_type, 4 | 6);
    // Determine exact decoded bytes/pixel from PNG IHDR; fall back conservatively to 8 bpp
    // (and non-RGBA8) if color_type/bit_depth is unrecognized.
    let (decoded_bpp, decoded_is_rgba8) = match (color_type, bit_depth) {
        (0, 1 | 2 | 4 | 8) => (1u8, false),
        (0, 16) => (2u8, false),
        (2, 8) => (3u8, false),
        (2, 16) => (6u8, false),
        (3, 1 | 2 | 4 | 8) => (4u8, false), // Palette may expand to RGB8 or RGBA8 (tRNS)
        (4, 8) => (2u8, false),
        (4, 16) => (4u8, false),
        (6, 8) => (4u8, true), // Guaranteed DynamicImage::ImageRgba8
        (6, 16) => (8u8, false),
        _ => (8u8, false), // Conservative upper bound
    };
    Ok((width, height, has_alpha, decoded_bpp, decoded_is_rgba8))
}

fn parse_jpeg_header(data: &[u8]) -> Result<(u32, u32, ExifOrientation), CoreError> {
    let mut i = 2usize;
    let mut orientation = ExifOrientation::Normal;
    while i < data.len() {
        while i < data.len() && data[i] != 0xff {
            i += 1;
        }
        while i < data.len() && data[i] == 0xff {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;
        // Standalone markers (TEM, RST0..7, SOI, EOI)
        if marker == 0xd9 {
            break;
        }
        if marker == 0x01 || (0xd0..=0xd8).contains(&marker) {
            continue;
        }
        if i + 2 > data.len() {
            return Err(CoreError::InvalidEdit("truncated JPEG segment".to_owned()));
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            return Err(CoreError::InvalidEdit(
                "invalid JPEG segment length".to_owned(),
            ));
        }
        let payload = &data[i + 2..i + seg_len];
        if marker == 0xe1
            && let Some(orient) = parse_exif_orientation(payload)
        {
            orientation = orient;
        }
        let is_sof = matches!(
            marker,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf
        );
        if is_sof {
            if payload.len() < 5 {
                return Err(CoreError::InvalidEdit(
                    "truncated JPEG SOF segment".to_owned(),
                ));
            }
            let height = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
            let width = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
            return Ok((width, height, orientation));
        }
        if marker == 0xda {
            break;
        }
        i += seg_len;
    }
    Err(CoreError::InvalidEdit(
        "JPEG missing Start-Of-Frame dimensions".to_owned(),
    ))
}

fn parse_exif_orientation(app1: &[u8]) -> Option<ExifOrientation> {
    let tiff = app1.strip_prefix(b"Exif\0\0")?;
    if tiff.len() < 8 {
        return None;
    }
    let little_endian = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let b = tiff.get(off..off + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let b = tiff.get(off..off + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    if read_u16(2)? != 42 {
        return None;
    }
    let ifd0 = read_u32(4)? as usize;
    let count = usize::from(read_u16(ifd0)?);
    for idx in 0..count {
        let entry = ifd0.checked_add(2)?.checked_add(idx.checked_mul(12)?)?;
        if read_u16(entry)? == 0x0112 {
            let val = read_u16(entry + 8)?;
            return ExifOrientation::from_u16(val);
        }
    }
    None
}

fn parse_webp_header(data: &[u8]) -> Result<(u32, u32, bool), CoreError> {
    if data.len() < 20 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err(CoreError::InvalidEdit("invalid WebP container".to_owned()));
    }
    let riff_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    if riff_size.checked_add(8) != Some(data.len()) {
        return Err(CoreError::InvalidEdit(
            "WebP RIFF size does not match buffer length".to_owned(),
        ));
    }

    let mut cursor = 12usize;
    let mut dims: Option<(u32, u32, bool)> = None;
    let mut has_image_chunk = false;

    while cursor + 8 <= data.len() {
        let chunk_id = &data[cursor..cursor + 4];
        let chunk_len = u32::from_le_bytes([
            data[cursor + 4],
            data[cursor + 5],
            data[cursor + 6],
            data[cursor + 7],
        ]) as usize;
        let payload_start = cursor + 8;
        let payload_end = payload_start
            .checked_add(chunk_len)
            .ok_or(CoreError::SpanOverflow)?;
        if payload_end > data.len() {
            return Err(CoreError::InvalidEdit("truncated WebP chunk".to_owned()));
        }
        let payload = &data[payload_start..payload_end];

        match chunk_id {
            b"VP8 " if chunk_len > 10 => {
                has_image_chunk = true;
                if dims.is_none() {
                    // Key frame: bit 0 of frame tag == 0, sync code 0x9d 0x01 0x2a at bytes 3..6
                    if (payload[0] & 1) != 0 || &payload[3..6] != b"\x9d\x01\x2a" {
                        return Err(CoreError::InvalidEdit(
                            "invalid VP8 key frame header".to_owned(),
                        ));
                    }
                    let w = u32::from(u16::from_le_bytes([payload[6], payload[7]]) & 0x3fff);
                    let h = u32::from(u16::from_le_bytes([payload[8], payload[9]]) & 0x3fff);
                    dims = Some((w, h, false));
                }
            }
            b"VP8L" if chunk_len > 5 => {
                has_image_chunk = true;
                if dims.is_none() {
                    if payload[0] != 0x2f {
                        return Err(CoreError::InvalidEdit(
                            "invalid VP8L signature byte".to_owned(),
                        ));
                    }
                    let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                    let w = (bits & 0x3fff) + 1;
                    let h = ((bits >> 14) & 0x3fff) + 1;
                    let alpha = ((bits >> 28) & 1) != 0;
                    dims = Some((w, h, alpha));
                }
            }
            b"VP8X" if chunk_len >= 10 => {
                let flags = payload[0];
                let alpha = (flags & 0x10) != 0;
                let w = (u32::from(payload[4])
                    | (u32::from(payload[5]) << 8)
                    | (u32::from(payload[6]) << 16))
                    + 1;
                let h = (u32::from(payload[7])
                    | (u32::from(payload[8]) << 8)
                    | (u32::from(payload[9]) << 16))
                    + 1;
                dims = Some((w, h, alpha));
            }
            _ => {}
        }

        let padded = chunk_len + (chunk_len % 2);
        cursor = payload_start
            .checked_add(padded)
            .ok_or(CoreError::SpanOverflow)?;
    }

    if cursor != data.len() || !has_image_chunk {
        return Err(CoreError::InvalidEdit(
            "invalid WebP image chunks".to_owned(),
        ));
    }
    dims.ok_or_else(|| CoreError::InvalidEdit("WebP missing dimensions".to_owned()))
}

/// Strict RFC 4648 base64 decoder (no whitespace, exact padding).
fn decode_strict_base64(input: &str) -> Result<Vec<u8>, CoreError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return Err(CoreError::InvalidEdit("invalid base64 length".to_owned()));
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (chunk_idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let is_last = (chunk_idx + 1) * 4 == bytes.len();
        let a = val(chunk[0]).ok_or_else(|| CoreError::InvalidEdit("invalid base64".to_owned()))?;
        let b = val(chunk[1]).ok_or_else(|| CoreError::InvalidEdit("invalid base64".to_owned()))?;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' || (b & 0x0f) != 0 {
                return Err(CoreError::InvalidEdit("invalid base64 padding".to_owned()));
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !is_last {
                return Err(CoreError::InvalidEdit("invalid base64 padding".to_owned()));
            }
            let c =
                val(chunk[2]).ok_or_else(|| CoreError::InvalidEdit("invalid base64".to_owned()))?;
            if (c & 0x03) != 0 {
                return Err(CoreError::InvalidEdit("invalid base64 padding".to_owned()));
            }
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c =
                val(chunk[2]).ok_or_else(|| CoreError::InvalidEdit("invalid base64".to_owned()))?;
            let d =
                val(chunk[3]).ok_or_else(|| CoreError::InvalidEdit("invalid base64".to_owned()))?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

/// Standard RFC 4648 base64 encoder with `=` padding.
pub(crate) fn encode_standard_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
