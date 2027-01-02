// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S3-09: Real PNG/JPEG/WebP pixel decode, EXIF Orientation 1..=8 normalization,
//! square crop, 512×512 Lanczos3 resize, isolated lossy WebP (quality 90) encoding,
//! sheet reflection, reload verification, and negative/security cases.

mod common;

use std::cell::Cell;
use std::io::Cursor;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use image::{DynamicImage, ImageBuffer, ImageFormat as ImgFmt, Rgba, RgbaImage};
use sheet_core::{
    CharacterSheetDraft, CoreError, ExifOrientation, ICON_TARGET_SIZE, ICON_WEBP_DATA_URI_PREFIX,
    ICON_WEBP_QUALITY, ImageFormat, LibwebpEncoder, SectionName, SquareCropRect, SubIconInfo,
    WebpEncoder, convert_image_to_512_webp, convert_image_to_512_webp_with_encoder,
    load_character_sheet, render_and_verify,
};

/// Builds a canonical asymmetric upright image with 4 distinct quadrant colors:
/// - Top-Left:     Red    (220,  30,  30, 255)
/// - Top-Right:    Green  ( 30, 210,  40, 255)
/// - Bottom-Left:  Blue   ( 30,  50, 220, 255)
/// - Bottom-Right: Yellow (230, 210,  30, br_alpha)
fn make_asymmetric_quadrants(width: u32, height: u32, br_alpha: u8) -> RgbaImage {
    ImageBuffer::from_fn(width, height, |x, y| {
        let right = x >= width / 2;
        let bottom = y >= height / 2;
        match (right, bottom) {
            (false, false) => Rgba([220, 30, 30, 255]),
            (true, false) => Rgba([30, 210, 40, 255]),
            (false, true) => Rgba([30, 50, 220, 255]),
            (true, true) => Rgba([230, 210, 30, br_alpha]),
        }
    })
}

fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Vec::new();
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut Cursor::new(&mut buf), ImgFmt::Png)
        .expect("encode PNG");
    buf
}

fn encode_jpeg_with_exif_orientation(img: &RgbaImage, orientation: u16) -> Vec<u8> {
    let mut raw_jpeg = Vec::new();
    DynamicImage::ImageRgba8(img.clone())
        .to_rgb8()
        .write_to(&mut Cursor::new(&mut raw_jpeg), ImgFmt::Jpeg)
        .expect("encode JPEG");
    assert_eq!(&raw_jpeg[0..2], b"\xff\xd8");

    // Build minimal little-endian TIFF EXIF APP1 segment with Orientation tag (0x0112).
    let mut app1 = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(b"II");
    app1.extend_from_slice(&42u16.to_le_bytes());
    app1.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset
    app1.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
    app1.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation
    app1.extend_from_slice(&3u16.to_le_bytes()); // SHORT
    app1.extend_from_slice(&1u32.to_le_bytes()); // count = 1
    app1.extend_from_slice(&orientation.to_le_bytes());
    app1.extend_from_slice(&0u16.to_le_bytes());
    app1.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

    let mut out = Vec::with_capacity(raw_jpeg.len() + app1.len() + 4);
    out.extend_from_slice(&raw_jpeg[0..2]); // SOI
    out.extend_from_slice(&[0xff, 0xe1]);
    let seg_len = u16::try_from(app1.len() + 2).expect("APP1 length fits u16");
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&app1);
    out.extend_from_slice(&raw_jpeg[2..]);
    out
}

/// Applies the inverse of `orientation` so that when the pipeline applies `orientation`,
/// the result recovers the canonical upright image.
fn inverse_exif_orientation(img: DynamicImage, orientation: ExifOrientation) -> DynamicImage {
    match orientation {
        ExifOrientation::Normal => img,
        ExifOrientation::FlipHorizontal => img.fliph(),
        ExifOrientation::Rotate180 => img.rotate180(),
        ExifOrientation::FlipVertical => img.flipv(),
        ExifOrientation::Transpose => img.rotate90().fliph(), // self-inverse
        ExifOrientation::Rotate90Cw => img.rotate270(),
        ExifOrientation::Transverse => img.rotate270().fliph(), // self-inverse
        ExifOrientation::Rotate270Cw => img.rotate90(),
    }
}

fn assert_quadrants_canonical(webp_bytes: &[u8], expect_semi_transparent_br: bool) {
    let decoded = image::load_from_memory_with_format(webp_bytes, ImgFmt::WebP)
        .expect("re-decode generated WebP")
        .to_rgba8();
    assert_eq!(decoded.width(), ICON_TARGET_SIZE);
    assert_eq!(decoded.height(), ICON_TARGET_SIZE);

    let tl = decoded.get_pixel(128, 128).0;
    let tr = decoded.get_pixel(384, 128).0;
    let bl = decoded.get_pixel(128, 384).0;
    let br = decoded.get_pixel(384, 384).0;

    // Top-Left: Red dominant
    assert!(
        tl[0] > 180 && tl[1] < 80 && tl[2] < 80,
        "TL not red: {tl:?}"
    );
    // Top-Right: Green dominant
    assert!(
        tr[1] > 170 && tr[0] < 80 && tr[2] < 90,
        "TR not green: {tr:?}"
    );
    // Bottom-Left: Blue dominant
    assert!(
        bl[2] > 180 && bl[0] < 80 && bl[1] < 90,
        "BL not blue: {bl:?}"
    );
    // Bottom-Right: Yellow (Red + Green high, Blue low)
    assert!(
        br[0] > 180 && br[1] > 170 && br[2] < 80,
        "BR not yellow: {br:?}"
    );
    if expect_semi_transparent_br {
        assert!(
            (90..=165).contains(&br[3]),
            "BR alpha not preserved near 128: {br:?}"
        );
        assert!(tl[3] > 240, "TL should remain opaque: {tl:?}");
    }
}

struct SpyEncoder {
    last_width: Cell<u32>,
    last_height: Cell<u32>,
    last_quality: Cell<f32>,
    calls: Cell<usize>,
}

impl SpyEncoder {
    fn new() -> Self {
        Self {
            last_width: Cell::new(0),
            last_height: Cell::new(0),
            last_quality: Cell::new(-1.0),
            calls: Cell::new(0),
        }
    }
}

impl WebpEncoder for SpyEncoder {
    fn encode_rgba_lossy(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        quality: f32,
    ) -> Result<Vec<u8>, CoreError> {
        self.last_width.set(width);
        self.last_height.set(height);
        self.last_quality.set(quality);
        self.calls.set(self.calls.get() + 1);
        LibwebpEncoder.encode_rgba_lossy(rgba, width, height, quality)
    }
}

#[test]
fn s3_09_real_image_decode_exif_crop_and_512_webp_q90() {
    // 1. Asymmetric RGBA PNG (240×160, semi-transparent BR) -> centered crop (40,0,160) -> 512×512 WebP q=90.
    let png_img = make_asymmetric_quadrants(240, 160, 128);
    let png_bytes = encode_png(&png_img);
    let spy = SpyEncoder::new();
    let converted_png =
        convert_image_to_512_webp_with_encoder(&png_bytes, Some(ImageFormat::Png), None, &spy)
            .expect("PNG conversion should succeed");

    assert_eq!(spy.calls.get(), 1);
    assert_eq!(spy.last_width.get(), ICON_TARGET_SIZE);
    assert_eq!(spy.last_height.get(), ICON_TARGET_SIZE);
    assert_eq!(spy.last_quality.get(), ICON_WEBP_QUALITY);
    assert_eq!(converted_png.width, 512);
    assert_eq!(converted_png.height, 512);
    assert_eq!(converted_png.quality, 90.0);
    assert_eq!(
        converted_png.applied_crop,
        SquareCropRect {
            x: 40,
            y: 0,
            side: 160,
        }
    );
    assert!(
        converted_png
            .data_uri
            .starts_with(ICON_WEBP_DATA_URI_PREFIX)
    );
    assert!(!converted_png.webp_bytes.is_empty());
    assert_quadrants_canonical(&converted_png.webp_bytes, true);

    // 2. Asymmetric JPEG with ALL 8 EXIF Orientations (1..=8) -> canonical upright 512×512 WebP q=90.
    let upright_jpeg_src = make_asymmetric_quadrants(160, 120, 255);
    for orient_val in 1u16..=8u16 {
        let orient = ExifOrientation::from_u16(orient_val).expect("valid orientation");
        let raw_oriented =
            inverse_exif_orientation(DynamicImage::ImageRgba8(upright_jpeg_src.clone()), orient)
                .to_rgba8();
        let jpeg_bytes = encode_jpeg_with_exif_orientation(&raw_oriented, orient_val);
        let converted = convert_image_to_512_webp(&jpeg_bytes, Some(ImageFormat::Jpeg), None)
            .unwrap_or_else(|e| panic!("JPEG orientation {orient_val} failed: {e}"));
        assert_eq!(converted.source_info.orientation, orient);
        assert_eq!(
            converted.applied_crop,
            SquareCropRect {
                x: 20,
                y: 0,
                side: 120
            }
        );
        assert_quadrants_canonical(&converted.webp_bytes, false);
    }

    // 3. Asymmetric WebP input with explicit non-centered square crop (bottom-right yellow only).
    let webp_src_rgba = make_asymmetric_quadrants(200, 200, 255);
    let webp_src_bytes = LibwebpEncoder
        .encode_rgba_lossy(webp_src_rgba.as_raw(), 200, 200, 95.0)
        .expect("encode source WebP");
    let br_crop = SquareCropRect {
        x: 100,
        y: 100,
        side: 100,
    };
    let converted_webp =
        convert_image_to_512_webp(&webp_src_bytes, Some(ImageFormat::Webp), Some(br_crop))
            .expect("WebP conversion with explicit crop should succeed");
    let decoded_br = image::load_from_memory_with_format(&converted_webp.webp_bytes, ImgFmt::WebP)
        .expect("re-decode cropped WebP")
        .to_rgba8();
    assert_eq!(decoded_br.width(), 512);
    assert_eq!(decoded_br.height(), 512);
    for (px, py) in [(64, 64), (448, 64), (64, 448), (448, 448)] {
        let p = decoded_br.get_pixel(px, py).0;
        assert!(
            p[0] > 180 && p[1] > 170 && p[2] < 80,
            "cropped BR should be yellow everywhere, got {p:?} at ({px},{py})"
        );
    }

    // 4. Negative cases: format mismatch, corrupt PNG, truncated JPEG, out-of-bounds crop.
    assert!(convert_image_to_512_webp(&png_bytes, Some(ImageFormat::Jpeg), None).is_err());

    let mut corrupt_png = png_bytes.clone();
    if let Some(tail) = corrupt_png.get_mut(40..) {
        for b in tail.iter_mut() {
            *b ^= 0xff;
        }
    }
    assert!(convert_image_to_512_webp(&corrupt_png, Some(ImageFormat::Png), None).is_err());

    let valid_jpeg = encode_jpeg_with_exif_orientation(&upright_jpeg_src, 1);
    let truncated_jpeg = &valid_jpeg[..valid_jpeg.len() / 2];
    assert!(convert_image_to_512_webp(truncated_jpeg, Some(ImageFormat::Jpeg), None).is_err());

    assert!(
        convert_image_to_512_webp(
            &png_bytes,
            Some(ImageFormat::Png),
            Some(SquareCropRect {
                x: 200,
                y: 0,
                side: 100,
            }),
        )
        .is_err()
    );

    // 5. Sheet integration: T-SURVEY-08 PNG preservation when unedited, then replacement with
    //    real 512×512 WebP q=90 for both main icon and subIcons, followed by full reload verification.
    let existing_png_uri = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let original_html = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/png",
        icon_uri: existing_png_uri,
        extra_data_members: r#""nameReading": "そのまま""#,
        ..Default::default()
    });
    let sheet = load_character_sheet(original_html).expect("load sheet");

    // 5a. Edit only name -> existing PNG icon remains byte-identical (no re-encoding).
    let mut name_only = CharacterSheetDraft::new();
    name_only.set_name(&sheet, "ボブ").expect("set_name");
    let rendered_name = render_and_verify(&sheet, &name_only).expect("render name-only");
    let reloaded_name = rendered_name.reloaded();
    assert_eq!(reloaded_name.name_value(), Some("ボブ"));
    assert_eq!(
        reloaded_name.icon_info().map(|i| i.mime.as_str()),
        Some("image/png")
    );
    assert_eq!(
        reloaded_name.icon_info().map(|i| i.data_uri.as_str()),
        Some(existing_png_uri)
    );
    let name_html = std::str::from_utf8(rendered_name.bytes()).expect("utf-8 html");
    assert!(name_html.contains(r#""nameReading": "そのまま""#));

    // 5b. Replace main icon and add subIcon using real converted 512×512 WebP q=90.
    let mut icon_draft = CharacterSheetDraft::new();
    icon_draft
        .set_icon_webp(&sheet, &converted_png.data_uri)
        .expect("set_icon_webp");
    icon_draft
        .set_sub_icons(
            &sheet,
            vec![SubIconInfo {
                label: "立ち絵".to_owned(),
                data_uri: converted_webp.data_uri.clone(),
            }],
        )
        .expect("set_sub_icons");
    let rendered_icon = render_and_verify(&sheet, &icon_draft).expect("render icon replacement");
    let reloaded_icon = rendered_icon.reloaded();
    assert_eq!(
        reloaded_icon.icon_info().map(|i| i.mime.as_str()),
        Some("image/webp")
    );
    assert_eq!(
        reloaded_icon.icon_info().map(|i| i.data_uri.as_str()),
        Some(converted_png.data_uri.as_str())
    );
    assert_eq!(reloaded_icon.sub_icons().len(), 1);
    assert_eq!(reloaded_icon.sub_icons()[0].label, "立ち絵");
    assert_eq!(
        reloaded_icon.sub_icons()[0].data_uri,
        converted_webp.data_uri
    );
    assert_eq!(reloaded_icon.name_value(), Some("合成冒険者"));
    assert!(reloaded_icon.is_section_editable(SectionName::Icon));
    assert!(reloaded_icon.is_section_editable(SectionName::SubIcons));
    let html_str = std::str::from_utf8(rendered_icon.bytes()).expect("utf-8 html");
    assert!(
        html_str.contains(&format!(r#"src="{}""#, converted_png.data_uri)),
        "HTML img#icon-value src must match converted 512x512 WebP data URI"
    );
    assert!(html_str.contains(r#""nameReading": "そのまま""#));
    println!(
        "S3-09 measured WebP q90 sizes: png_quadrants_512={} bytes, cropped_webp_512={} bytes",
        converted_png.webp_bytes.len(),
        converted_webp.webp_bytes.len()
    );
}

fn synthetic_png_header(width: u32, height: u32, bit_depth: u8, color_type: u8) -> Vec<u8> {
    let mut buf = Vec::with_capacity(33);
    buf.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    buf.extend_from_slice(&13u32.to_be_bytes());
    buf.extend_from_slice(b"IHDR");
    buf.extend_from_slice(&width.to_be_bytes());
    buf.extend_from_slice(&height.to_be_bytes());
    buf.push(bit_depth);
    buf.push(color_type);
    buf.extend_from_slice(&[0, 0, 0]);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    buf
}

#[test]
fn aud_77_stage_peak_memory_and_16bit_pre_decode_rejection() {
    use sheet_core::{
        MAX_IMAGE_ESTIMATED_PEAK_BYTES, WEBP_OUTPUT_RESERVE_BYTES, estimate_pipeline_peak_bytes,
        validate_image_before_decode,
    };

    // 1. RGBA8 full-frame vs partial crop stage-wise breakdown (5120x5120 = 100 MiB/frame).
    let est_5120_full = estimate_pipeline_peak_bytes(
        5120,
        5120,
        4,
        true,
        ExifOrientation::Normal,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 5120,
        },
    )
    .expect("5120x5120 RGBA8 full-frame estimate");
    let frame_100m = 5120u64 * 5120 * 4;
    let resize_5120 = frame_100m + (5120u64 * 512 * 16) + (512u64 * 512 * 4);
    assert_eq!(est_5120_full.decode_bytes, frame_100m);
    assert_eq!(est_5120_full.orientation_bytes, frame_100m);
    assert_eq!(est_5120_full.crop_bytes, frame_100m); // zero-copy full-frame move
    assert_eq!(est_5120_full.rgba8_convert_bytes, frame_100m); // zero-copy into_rgba8
    assert_eq!(est_5120_full.resize_bytes, resize_5120); // 141 MiB
    assert_eq!(
        est_5120_full.encode_bytes,
        (512u64 * 512 * 4) + WEBP_OUTPUT_RESERVE_BYTES
    );
    assert_eq!(est_5120_full.peak_bytes, resize_5120);
    assert!(est_5120_full.peak_bytes <= MAX_IMAGE_ESTIMATED_PEAK_BYTES);

    // Partial crop on 5120x5120 (4096x4096 = 64 MiB): Stage 3 holds source + cropped = 164 MiB <= 256 MiB.
    let est_5120_partial = estimate_pipeline_peak_bytes(
        5120,
        5120,
        4,
        true,
        ExifOrientation::Normal,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 4096,
        },
    )
    .expect("5120x5120 partial crop estimate");
    assert_eq!(
        est_5120_partial.crop_bytes,
        frame_100m + (4096u64 * 4096 * 4)
    );
    assert!(est_5120_partial.peak_bytes <= MAX_IMAGE_ESTIMATED_PEAK_BYTES);

    // 6000x6000 RGBA8: full-frame Normal is 185.2 MiB (accepted), but 5900x5900 partial crop is 270.1 MiB (rejected before decode!).
    let rgba8_6000_hdr = synthetic_png_header(6000, 6000, 8, 6);
    let info_6000 = validate_image_before_decode(&rgba8_6000_hdr, Some(ImageFormat::Png))
        .expect("6000x6000 RGBA8 full-frame fits within 256 MiB after zero-copy optimization");
    assert_eq!(info_6000.decoded_bytes_per_pixel, 4);
    assert!(info_6000.decoded_is_rgba8);
    assert!(info_6000.estimated_peak_bytes <= MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    let expected_6000_partial = estimate_pipeline_peak_bytes(
        6000,
        6000,
        4,
        true,
        ExifOrientation::Normal,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 5900,
        },
    )
    .expect("stage-wise estimate for 6000x6000 partial crop 5900x5900");
    assert_eq!(
        expected_6000_partial.crop_bytes,
        (6000u64 * 6000 * 4) + (5900u64 * 5900 * 4)
    );
    assert_eq!(
        expected_6000_partial.peak_bytes,
        expected_6000_partial.crop_bytes
    );
    let err_6000_partial = convert_image_to_512_webp(
        &rgba8_6000_hdr,
        Some(ImageFormat::Png),
        Some(SquareCropRect {
            x: 0,
            y: 0,
            side: 5900,
        }),
    );
    // AUD-79: Must fail specifically with MemoryLimitExceeded (not downstream decode InvalidEdit).
    assert_eq!(
        err_6000_partial,
        Err(CoreError::MemoryLimitExceeded {
            estimated: expected_6000_partial.peak_bytes,
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        })
    );

    // 2. 16-bit PNG pre-decode color-depth check & conservative fallback.
    //    5120x5120 RGBA16 needs 200 MiB (RGBA16) + 100 MiB (RGBA8) = 300 MiB > 256 MiB -> rejected BEFORE decode.
    let rgba16_5120 = synthetic_png_header(5120, 5120, 16, 6);
    assert_eq!(
        validate_image_before_decode(&rgba16_5120, Some(ImageFormat::Png)),
        Err(CoreError::MemoryLimitExceeded {
            estimated: (5120u64 * 5120 * 8) + (5120u64 * 5120 * 4),
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        })
    );
    assert_eq!(
        convert_image_to_512_webp(&rgba16_5120, Some(ImageFormat::Png), None),
        Err(CoreError::MemoryLimitExceeded {
            estimated: (5120u64 * 5120 * 8) + (5120u64 * 5120 * 4),
            max: MAX_IMAGE_ESTIMATED_PEAK_BYTES,
        })
    );
    // 4096x4096 RGBA16 needs 128 MiB + 64 MiB = 192 MiB <= 256 MiB -> accepted pre-decode.
    let rgba16_4096 = synthetic_png_header(4096, 4096, 16, 6);
    let info_16_4096 = validate_image_before_decode(&rgba16_4096, Some(ImageFormat::Png))
        .expect("4096x4096 16-bit RGBA PNG fits within 256 MiB");
    assert_eq!(info_16_4096.decoded_bytes_per_pixel, 8);
    assert!(!info_16_4096.decoded_is_rgba8);
    assert_eq!(
        info_16_4096.estimated_peak_bytes,
        (4096u64 * 4096 * 8) + (4096u64 * 4096 * 4)
    );
    // Unknown PNG color_type falls back conservatively to 8 bpp non-RGBA8.
    let unknown_ct = synthetic_png_header(100, 100, 8, 99);
    let info_unknown = validate_image_before_decode(&unknown_ct, Some(ImageFormat::Png))
        .expect("small unknown color_type falls back conservatively");
    assert_eq!(info_unknown.decoded_bytes_per_pixel, 8);
    assert!(!info_unknown.decoded_is_rgba8);

    // Real small 16-bit RGBA16 PNG end-to-end conversion (64x64 -> 512x512 WebP q=90).
    let img16: image::ImageBuffer<Rgba<u16>, Vec<u16>> =
        ImageBuffer::from_fn(64, 64, |x, y| match (x >= 32, y >= 32) {
            (false, false) => Rgba([56000, 7000, 7000, 65535]),
            (true, false) => Rgba([7000, 54000, 10000, 65535]),
            (false, true) => Rgba([7000, 12000, 56000, 65535]),
            (true, true) => Rgba([59000, 54000, 7000, 32768]),
        });
    let mut png16_bytes = Vec::new();
    DynamicImage::ImageRgba16(img16)
        .write_to(&mut Cursor::new(&mut png16_bytes), ImgFmt::Png)
        .expect("encode 16-bit PNG");
    let conv16 = convert_image_to_512_webp(&png16_bytes, Some(ImageFormat::Png), None)
        .expect("small 16-bit RGBA16 PNG conversion should succeed");
    assert_eq!(conv16.source_info.decoded_bytes_per_pixel, 8);
    assert!(!conv16.source_info.decoded_is_rgba8);
    assert_quadrants_canonical(&conv16.webp_bytes, true);

    // 3. EXIF orientation: in-place (1..=4) vs axis-swapping (5..=8).
    let crop_6000 = SquareCropRect {
        x: 0,
        y: 0,
        side: 6000,
    };
    for orient in [
        ExifOrientation::Normal,
        ExifOrientation::FlipHorizontal,
        ExifOrientation::Rotate180,
        ExifOrientation::FlipVertical,
    ] {
        let est = estimate_pipeline_peak_bytes(6000, 6000, 4, true, orient, crop_6000).unwrap();
        assert_eq!(est.orientation_bytes, 6000u64 * 6000 * 4);
        assert!(est.peak_bytes <= MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    }
    for orient in [
        ExifOrientation::Transpose,
        ExifOrientation::Rotate90Cw,
        ExifOrientation::Transverse,
        ExifOrientation::Rotate270Cw,
    ] {
        let est = estimate_pipeline_peak_bytes(6000, 6000, 4, true, orient, crop_6000).unwrap();
        assert_eq!(est.orientation_bytes, 2 * 6000u64 * 6000 * 4);
        assert!(est.peak_bytes > MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    }

    // 4. Exact 256 MiB boundary: below, equal, and above.
    //    8192 x 4096 RGBA8 with Rotate90Cw (6): Stage 2 = 2 * 4 * 8192 * 4096 = 268,435,456 == 256 MiB exact!
    let est_exact = estimate_pipeline_peak_bytes(
        8192,
        4096,
        4,
        true,
        ExifOrientation::Rotate90Cw,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 4096,
        },
    )
    .unwrap();
    assert_eq!(est_exact.peak_bytes, MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    let est_below = estimate_pipeline_peak_bytes(
        8192,
        4095,
        4,
        true,
        ExifOrientation::Rotate90Cw,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 4095,
        },
    )
    .unwrap();
    assert!(est_below.peak_bytes < MAX_IMAGE_ESTIMATED_PEAK_BYTES);
    let est_above = estimate_pipeline_peak_bytes(
        8192,
        4097,
        4,
        true,
        ExifOrientation::Rotate90Cw,
        SquareCropRect {
            x: 0,
            y: 0,
            side: 4097,
        },
    )
    .unwrap();
    assert!(est_above.peak_bytes > MAX_IMAGE_ESTIMATED_PEAK_BYTES);

    // 5. Arithmetic overflow detection returns typed CoreError::SpanOverflow.
    assert_eq!(
        estimate_pipeline_peak_bytes(
            u32::MAX,
            u32::MAX,
            8,
            false,
            ExifOrientation::Rotate90Cw,
            SquareCropRect {
                x: 0,
                y: 0,
                side: u32::MAX,
            },
        ),
        Err(CoreError::SpanOverflow)
    );

    // 6. Failed image conversion preserves existing sheet icon and pending draft edits.
    let existing_png_uri = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let original_html = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/png",
        icon_uri: existing_png_uri,
        ..Default::default()
    });
    let sheet = load_character_sheet(original_html).expect("load sheet");
    let mut draft = CharacterSheetDraft::new();
    draft.set_name(&sheet, "保護確認").expect("set_name");
    assert!(convert_image_to_512_webp(&rgba16_5120, Some(ImageFormat::Png), None).is_err());
    let rendered = render_and_verify(&sheet, &draft).expect("render after rejected conversion");
    assert_eq!(rendered.reloaded().name_value(), Some("保護確認"));
    assert_eq!(
        rendered.reloaded().icon_info().map(|i| i.data_uri.as_str()),
        Some(existing_png_uri)
    );
}
