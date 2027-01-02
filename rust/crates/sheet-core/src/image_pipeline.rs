// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Real raster image decoding, EXIF orientation normalization, square cropping,
//! 512×512 resizing, and lossy WebP (quality 90) encoding pipeline (R3-S3 / S3-09).
//!
//! Architectural isolation contract:
//! `libwebp` (via the `webp` crate) is strictly confined to [`LibwebpEncoder`],
//! behind the replaceable [`WebpEncoder`] trait so a pure-Rust lossy WebP encoder
//! can be substituted in the future without altering callers.

use std::io::Cursor;

use image::imageops::FilterType;
use image::metadata::Orientation as CrateOrientation;
use image::{DynamicImage, ImageFormat as ImgCrateFormat, ImageReader, Limits};

use crate::CoreError;
use crate::image_check::{
    ExifOrientation, ICON_TARGET_SIZE, ICON_WEBP_DATA_URI_PREFIX, ImageFormat, ImagePreDecodeInfo,
    MAX_IMAGE_DIMENSION, MAX_IMAGE_ESTIMATED_PEAK_BYTES, PipelineMemoryEstimate, SquareCropRect,
    center_square_crop, encode_standard_base64, estimate_pipeline_peak_bytes,
    validate_image_before_decode, validate_square_crop, validate_webp_data_uri,
};

/// Canonical lossy WebP output quality (matches Python v2.3.0 specification).
pub const ICON_WEBP_QUALITY: f32 = 90.0;

/// Replaceable lossy WebP encoder seam.
///
/// Isolates `libwebp` strictly to WebP encoding so a pure-Rust encoder can replace it later.
pub trait WebpEncoder {
    /// Encodes an RGBA8 pixel buffer (`width * height * 4` bytes) into a lossy WebP byte stream.
    fn encode_rgba_lossy(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        quality: f32,
    ) -> Result<Vec<u8>, CoreError>;
}

/// Default `libwebp`-backed lossy WebP encoder (approved Option A for R3-S3).
#[derive(Debug, Default, Clone, Copy)]
pub struct LibwebpEncoder;

impl WebpEncoder for LibwebpEncoder {
    fn encode_rgba_lossy(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        quality: f32,
    ) -> Result<Vec<u8>, CoreError> {
        let expected_len = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
            .and_then(|px| px.checked_mul(4))
            .ok_or(CoreError::SpanOverflow)?;
        if rgba.len() != expected_len {
            return Err(CoreError::InvalidEdit(format!(
                "RGBA buffer length mismatch: expected {expected_len}, got {}",
                rgba.len()
            )));
        }
        if !quality.is_finite() || !(0.0..=100.0).contains(&quality) {
            return Err(CoreError::InvalidEdit(format!(
                "invalid WebP quality value: {quality}"
            )));
        }
        #[cfg(feature = "webp-encode")]
        {
            let encoded = webp::Encoder::from_rgba(rgba, width, height).encode(quality);
            Ok(encoded.to_vec())
        }
        #[cfg(not(feature = "webp-encode"))]
        {
            Err(CoreError::InvalidEdit(
                "native libwebp encoder is disabled on this target; supply a host WebpEncoder"
                    .to_owned(),
            ))
        }
    }
}

/// Result of converting a source PNG/JPEG/WebP image into a canonical 512×512 WebP icon.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedWebpIcon {
    pub webp_bytes: Vec<u8>,
    pub data_uri: String,
    pub width: u32,
    pub height: u32,
    pub quality: f32,
    pub source_info: ImagePreDecodeInfo,
    pub applied_crop: SquareCropRect,
    pub memory_estimate: PipelineMemoryEstimate,
}

/// Converts a PNG, JPEG, or WebP byte buffer into a canonical 512×512 lossy WebP (quality 90)
/// icon using [`LibwebpEncoder`].
pub fn convert_image_to_512_webp(
    encoded: &[u8],
    expected_format: Option<ImageFormat>,
    crop: Option<SquareCropRect>,
) -> Result<ConvertedWebpIcon, CoreError> {
    convert_image_to_512_webp_with_encoder(encoded, expected_format, crop, &LibwebpEncoder)
}

/// Converts a PNG, JPEG, or WebP byte buffer into a canonical 512×512 lossy WebP (quality 90)
/// icon using a caller-supplied [`WebpEncoder`].
pub fn convert_image_to_512_webp_with_encoder(
    encoded: &[u8],
    expected_format: Option<ImageFormat>,
    crop: Option<SquareCropRect>,
    encoder: &dyn WebpEncoder,
) -> Result<ConvertedWebpIcon, CoreError> {
    // 1. Pre-decode security, dimension, color-depth, and default-crop peak verification.
    let info = validate_image_before_decode(encoded, expected_format)?;
    let (ow, oh) = info.oriented_dimensions();

    // 2. Resolve and verify exact stage-wise peak memory for the actual requested crop BEFORE decode.
    let rect = match crop {
        Some(explicit) => validate_square_crop(ow, oh, explicit)?,
        None => center_square_crop(ow, oh)?,
    };
    let pre_est = estimate_pipeline_peak_bytes(
        info.width,
        info.height,
        info.decoded_bytes_per_pixel,
        info.decoded_is_rgba8,
        info.orientation,
        rect,
    )?;
    if pre_est.peak_bytes > MAX_IMAGE_ESTIMATED_PEAK_BYTES {
        return Err(CoreError::MemoryLimitExceeded {
            estimated: pre_est.peak_bytes,
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        });
    }

    // 3. Bounded decode via `image` crate (PNG/JPEG/WebP only, explicit Limits).
    if info.format == ImageFormat::Jpeg && !encoded.ends_with(b"\xff\xd9") {
        return Err(CoreError::InvalidEdit(
            "truncated JPEG stream: missing EOI marker".to_owned(),
        ));
    }
    let crate_fmt = match info.format {
        ImageFormat::Png => ImgCrateFormat::Png,
        ImageFormat::Jpeg => ImgCrateFormat::Jpeg,
        ImageFormat::Webp => ImgCrateFormat::WebP,
    };
    let mut reader = ImageReader::with_format(Cursor::new(encoded), crate_fmt);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    reader.limits(limits);

    let mut decoded = reader
        .decode()
        .map_err(|e| CoreError::InvalidEdit(format!("image decode failed: {e}")))?;

    // 4. Cross-check decoded dimensions and actual color depth against stage-wise peak budget
    //    before allocating any further orientation/crop/resize buffers.
    if decoded.width() != info.width || decoded.height() != info.height {
        return Err(CoreError::InvalidEdit(format!(
            "decoded dimensions {}x{} disagree with pre-decode header {}x{}",
            decoded.width(),
            decoded.height(),
            info.width,
            info.height
        )));
    }
    let actual_bpp = decoded.color().bytes_per_pixel();
    let actual_is_rgba8 = matches!(decoded, DynamicImage::ImageRgba8(_));
    let actual_est = estimate_pipeline_peak_bytes(
        decoded.width(),
        decoded.height(),
        actual_bpp,
        actual_is_rgba8,
        info.orientation,
        rect,
    )?;
    if actual_est.peak_bytes > MAX_IMAGE_ESTIMATED_PEAK_BYTES {
        drop(decoded);
        return Err(CoreError::MemoryLimitExceeded {
            estimated: actual_est.peak_bytes,
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        });
    }

    // 5. Normalize EXIF orientation (1..=8): in-place for 1..=4, 1 rotated buffer + in-place flip for 5..=8.
    decoded.apply_orientation(to_crate_orientation(info.orientation));
    if decoded.width() != ow || decoded.height() != oh {
        return Err(CoreError::InvalidEdit(format!(
            "oriented dimensions {}x{} disagree with expected {}x{}",
            decoded.width(),
            decoded.height(),
            ow,
            oh
        )));
    }

    // 6. Square crop: move ownership with zero copy on full-frame crop; drop source immediately
    //    after partial crop so source + cropped + RGBA8 never coexist simultaneously.
    let cropped = if rect.x == 0 && rect.y == 0 && rect.side == ow && rect.side == oh {
        decoded
    } else {
        let sub = decoded.crop_imm(rect.x, rect.y, rect.side, rect.side);
        drop(decoded);
        sub
    };

    // 7. Convert to RGBA8 via `into_rgba8` (zero-copy move when already `DynamicImage::ImageRgba8`).
    let cropped_rgba = cropped.into_rgba8();

    // 8. Resize to 512×512 RGBA8 and immediately drop `cropped_rgba` before WebP encoding.
    let resized = if rect.side == ICON_TARGET_SIZE {
        cropped_rgba
    } else {
        let out = image::imageops::resize(
            &cropped_rgba,
            ICON_TARGET_SIZE,
            ICON_TARGET_SIZE,
            FilterType::Lanczos3,
        );
        drop(cropped_rgba);
        out
    };

    // 9. Encode lossy WebP at quality 90 via isolated encoder seam.
    let webp_bytes = encoder.encode_rgba_lossy(
        resized.as_raw(),
        ICON_TARGET_SIZE,
        ICON_TARGET_SIZE,
        ICON_WEBP_QUALITY,
    )?;

    // 10. Verify encoded container and build canonical data URI.
    let out_info = validate_image_before_decode(&webp_bytes, Some(ImageFormat::Webp))?;
    if out_info.width != ICON_TARGET_SIZE || out_info.height != ICON_TARGET_SIZE {
        return Err(CoreError::PostRenderValidation(format!(
            "encoded WebP dimensions {}x{} do not match required {ICON_TARGET_SIZE}x{ICON_TARGET_SIZE}",
            out_info.width, out_info.height
        )));
    }
    let data_uri = format!(
        "{ICON_WEBP_DATA_URI_PREFIX}{}",
        encode_standard_base64(&webp_bytes)
    );
    validate_webp_data_uri(&data_uri)?;

    Ok(ConvertedWebpIcon {
        webp_bytes,
        data_uri,
        width: ICON_TARGET_SIZE,
        height: ICON_TARGET_SIZE,
        quality: ICON_WEBP_QUALITY,
        source_info: info,
        applied_crop: rect,
        memory_estimate: actual_est,
    })
}

fn to_crate_orientation(orientation: ExifOrientation) -> CrateOrientation {
    match orientation {
        ExifOrientation::Normal => CrateOrientation::NoTransforms,
        ExifOrientation::FlipHorizontal => CrateOrientation::FlipHorizontal,
        ExifOrientation::Rotate180 => CrateOrientation::Rotate180,
        ExifOrientation::FlipVertical => CrateOrientation::FlipVertical,
        ExifOrientation::Transpose => CrateOrientation::Rotate90FlipH,
        ExifOrientation::Rotate90Cw => CrateOrientation::Rotate90,
        ExifOrientation::Transverse => CrateOrientation::Rotate270FlipH,
        ExifOrientation::Rotate270Cw => CrateOrientation::Rotate270,
    }
}
