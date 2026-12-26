// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S3 tests for pre-decode image security checks (S3-06), additional icons `subIcons` (S3-07),
//! main `icon` PNG preservation & WebP replacement (S3-08 / T-SURVEY-08), and `voiceId` local patching (S3-05).

mod common;

use common::{SAMPLE_PNG_URI, SAMPLE_WEBP_URI, SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, ExifOrientation, ImageFormat, MAX_ADDITIONAL_ICONS,
    MAX_IMAGE_DIMENSION, MAX_IMAGE_ENCODED_BYTES, SectionName, SquareCropRect, SubIconInfo,
    VoiceState, center_square_crop, check_image_bounds, load_character_sheet,
    reject_external_url_or_svg, render_and_verify, validate_additional_icon_label,
    validate_image_before_decode, validate_square_crop, validate_webp_data_uri,
};

fn build_minimal_png(width: u32, height: u32, color_type: u8) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(8); // bit depth
    out.push(color_type);
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&[0, 0, 0, 0]); // dummy CRC
    out
}

fn build_minimal_jpeg(width: u16, height: u16, exif_orientation: Option<u16>) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8];
    if let Some(orient) = exif_orientation {
        // Minimal little-endian TIFF EXIF APP1 with 1 IFD0 entry (tag 0x0112 = Orientation)
        let mut app1 = Vec::new();
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(b"II");
        app1.extend_from_slice(&42u16.to_le_bytes());
        app1.extend_from_slice(&8u32.to_le_bytes());
        app1.extend_from_slice(&1u16.to_le_bytes());
        app1.extend_from_slice(&0x0112u16.to_le_bytes());
        app1.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        app1.extend_from_slice(&1u32.to_le_bytes());
        app1.extend_from_slice(&orient.to_le_bytes());
        app1.extend_from_slice(&0u16.to_le_bytes());
        let seg_len = (app1.len() + 2) as u16;
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(&app1);
    }
    // SOF0
    out.extend_from_slice(&[0xff, 0xc0, 0x00, 0x0b, 0x08]);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x01, 0x11, 0x00]);
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}

#[test]
fn s3_06_image_pre_decode_bounds_exif_and_crop_validation() {
    // 1. Valid PNG (RGBA alpha), valid JPEG with EXIF Orientation=6 (Rotate90Cw), valid WebP data URI.
    let png = build_minimal_png(1024, 512, 6);
    let png_info = validate_image_before_decode(&png, Some(ImageFormat::Png)).expect("valid PNG");
    assert_eq!(png_info.width, 1024);
    assert_eq!(png_info.height, 512);
    assert!(png_info.has_alpha);

    let jpg = build_minimal_jpeg(800, 600, Some(6));
    let jpg_info = validate_image_before_decode(&jpg, Some(ImageFormat::Jpeg)).expect("valid JPEG");
    assert_eq!(jpg_info.orientation, ExifOrientation::Rotate90Cw);
    assert_eq!(jpg_info.oriented_dimensions(), (600, 800));
    let crop = center_square_crop(600, 800).unwrap();
    assert_eq!(
        crop,
        SquareCropRect {
            x: 0,
            y: 100,
            side: 600
        }
    );
    assert!(validate_square_crop(600, 800, crop).is_ok());
    assert!(
        validate_square_crop(
            600,
            800,
            SquareCropRect {
                x: 1,
                y: 100,
                side: 600
            }
        )
        .is_err()
    );

    let webp_info = validate_webp_data_uri(SAMPLE_WEBP_URI).expect("valid WebP data URI");
    assert_eq!(webp_info.format, ImageFormat::Webp);
    assert_eq!((webp_info.width, webp_info.height), (1, 1));

    // 2. Bounds & overflow: >64 MiB, dim 0 / >16384, >64M pixels, >256 MiB peak.
    assert!(matches!(
        check_image_bounds(100, 100, MAX_IMAGE_ENCODED_BYTES + 1),
        Err(CoreError::InputTooLarge { .. })
    ));
    assert!(check_image_bounds(0, 100, 100).is_err());
    assert!(check_image_bounds(MAX_IMAGE_DIMENSION + 1, 10, 100).is_err());
    // 10000 * 10000 = 100M > 64M pixels
    assert!(check_image_bounds(10_000, 10_000, 100).is_err());
    // 6000 * 6000 = 36M pixels -> peak = 36M * 8 + 16 MiB = 304M > 256 MiB
    assert!(check_image_bounds(6_000, 6_000, 100).is_err());

    // 3. Format spoofing, corrupt headers, external URLs, SVG rejected.
    assert!(validate_image_before_decode(&png, Some(ImageFormat::Jpeg)).is_err());
    assert!(validate_image_before_decode(b"not an image", None).is_err());
    assert!(
        validate_image_before_decode(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>", None)
            .is_err()
    );
    assert!(reject_external_url_or_svg("https://example.com/a.webp").is_err());
    assert!(reject_external_url_or_svg("file:///C:/a.png").is_err());
    assert!(reject_external_url_or_svg("data:image/svg+xml;base64,PHN2Zz4=").is_err());
    assert!(validate_webp_data_uri(SAMPLE_PNG_URI).is_err());
}

#[test]
fn s3_07_sub_icons_validation_and_local_patch() {
    // Label rules: blank rejected, >20 UTF-16 units rejected (surrogate-pair emoji counts as 2!).
    assert!(validate_additional_icon_label("   ").is_err());
    assert!(validate_additional_icon_label("笑顔").is_ok());
    assert!(validate_additional_icon_label(&"あ".repeat(20)).is_ok());
    assert!(validate_additional_icon_label(&"あ".repeat(21)).is_err());
    assert!(validate_additional_icon_label(&"🦊".repeat(10)).is_ok()); // 20 UTF-16 units
    assert!(validate_additional_icon_label(&"🦊".repeat(11)).is_err()); // 22 UTF-16 units

    // Start without `subIcons`, add 2 valid WebP icons, then exceed 8 -> rejected,
    // then delete all -> `subIcons` member & comma removed cleanly!
    let raw = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: r#""nameReading": "ほじ""#,
        ..Default::default()
    });
    let sheet = load_character_sheet(raw).expect("load sheet");
    assert!(!sheet.has_sub_icons_key());

    let icon1 = SubIconInfo {
        label: "笑顔".to_owned(),
        data_uri: SAMPLE_WEBP_URI.to_owned(),
    };
    let icon2 = SubIconInfo {
        label: "驚き".to_owned(),
        data_uri: SAMPLE_WEBP_URI.to_owned(),
    };

    // >8 icons rejected; invalid PNG data URI rejected; blank label rejected.
    let mut bad = CharacterSheetDraft::new();
    assert!(
        bad.set_sub_icons(&sheet, vec![icon1.clone(); MAX_ADDITIONAL_ICONS + 1])
            .is_err()
    );
    assert!(
        bad.set_sub_icons(
            &sheet,
            vec![SubIconInfo {
                label: "NG".to_owned(),
                data_uri: SAMPLE_PNG_URI.to_owned(),
            }]
        )
        .is_err()
    );
    assert!(
        bad.set_sub_icons(
            &sheet,
            vec![SubIconInfo {
                label: "   ".to_owned(),
                data_uri: SAMPLE_WEBP_URI.to_owned(),
            }]
        )
        .is_err()
    );

    let mut draft = CharacterSheetDraft::new();
    draft
        .set_sub_icons(&sheet, vec![icon1.clone(), icon2.clone()])
        .expect("add 2 subIcons");
    let rendered = render_and_verify(&sheet, &draft).expect("render added subIcons");
    assert!(rendered.reloaded().has_sub_icons_key());
    assert_eq!(rendered.reloaded().sub_icons().len(), 2);
    assert_eq!(rendered.reloaded().sub_icons()[0].label, "笑顔");
    let txt1 = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    assert!(txt1.contains(r#""nameReading": "ほじ""#));

    // Delete last remaining icons -> `subIcons` member & comma cleanly removed!
    let sheet2 = rendered.reloaded().clone();
    let mut draft2 = CharacterSheetDraft::new();
    draft2
        .set_sub_icons(&sheet2, Vec::new())
        .expect("remove all subIcons");
    let rendered2 = render_and_verify(&sheet2, &draft2).expect("render removed subIcons");
    assert!(!rendered2.reloaded().has_sub_icons_key());
    assert!(rendered2.reloaded().sub_icons().is_empty());
    let txt2 = String::from_utf8(rendered2.bytes().to_vec()).unwrap();
    assert!(!txt2.contains("\"subIcons\""));
    assert!(txt2.contains(r#""nameReading": "ほじ""#));
}

#[test]
fn s3_08_main_icon_png_preservation_and_webp_replacement_and_voice_patch() {
    // 1. T-SURVEY-08: Unedited PNG preserved byte-for-byte; replaced with validated WebP updates
    //    both `data.icon.{mime,dataUri}` and `img#icon-value[src]` while preserving unedited sections.
    let raw_png = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/png",
        icon_uri: SAMPLE_PNG_URI,
        extra_data_members: r#""nameReading": "そのまま""#,
        ..Default::default()
    });
    let sheet = load_character_sheet(raw_png).expect("load PNG sheet");
    assert_eq!(
        sheet.icon_info().map(|i| i.mime.as_str()),
        Some("image/png")
    );
    assert_eq!(sheet.voice_state(), &VoiceState::Absent);

    let mut draft = CharacterSheetDraft::new();
    // Reject non-WebP replacement URI
    assert!(draft.set_icon_webp(&sheet, SAMPLE_PNG_URI).is_err());
    draft
        .set_icon_webp(&sheet, SAMPLE_WEBP_URI)
        .expect("set validated WebP icon");
    draft
        .set_voice_id(&sheet, "synth-voice-99")
        .expect("set voiceId");

    let rendered = render_and_verify(&sheet, &draft).expect("render icon + voiceId");
    let reloaded = rendered.reloaded();
    assert_eq!(
        reloaded.icon_info().map(|i| i.mime.as_str()),
        Some("image/webp")
    );
    assert_eq!(
        reloaded.icon_info().map(|i| i.data_uri.as_str()),
        Some(SAMPLE_WEBP_URI)
    );
    assert_eq!(
        reloaded.voice_state(),
        &VoiceState::Set("synth-voice-99".to_owned())
    );
    assert!(reloaded.is_section_editable(SectionName::Icon));
    assert!(reloaded.is_section_editable(SectionName::VoiceId));
    let txt = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    assert!(txt.contains(r#""nameReading": "そのまま""#));

    // 2. Clear voiceId removes `"voiceId"` member + comma cleanly while keeping unedited bytes.
    let mut draft2 = CharacterSheetDraft::new();
    draft2.clear_voice_id(reloaded).expect("clear voiceId");
    let rendered2 = render_and_verify(reloaded, &draft2).expect("render cleared voiceId");
    assert_eq!(rendered2.reloaded().voice_state(), &VoiceState::Absent);
    let txt2 = String::from_utf8(rendered2.bytes().to_vec()).unwrap();
    assert!(!txt2.contains("\"voiceId\""));
    assert!(txt2.contains(r#""nameReading": "そのまま""#));
}
