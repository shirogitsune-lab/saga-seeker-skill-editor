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

#[test]
fn aud_74_simultaneous_voice_and_sub_icons_removal() {
    let sub_json = format!(
        r#""subIcons": [{{"label": "笑顔", "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}"}}}}]"#
    );

    // 1. Adjacent at tail: voiceId followed by subIcons
    let extra_1 = format!(r#""nameReading": "そのまま", "voiceId": "v-1", {sub_json}"#);
    // 2. Reverse order adjacent at tail: subIcons followed by voiceId
    let extra_2 = format!(r#""nameReading": "そのまま", {sub_json}, "voiceId": "v-1""#);
    // 3. Non-adjacent (separated by nameReading)
    let extra_3 = format!(r#""voiceId": "v-1", "nameReading": "そのまま", {sub_json}"#);
    // 4. Both in middle (followed by nameReading at tail)
    let extra_4 = format!(r#""voiceId": "v-1", {sub_json}, "nameReading": "そのまま""#);

    for (case_idx, extra) in [extra_1, extra_2, extra_3, extra_4].iter().enumerate() {
        let raw = build_synthetic_sheet(&SyntheticSheetOptions {
            extra_data_members: extra,
            ..Default::default()
        });
        let sheet = load_character_sheet(raw).unwrap();
        assert_eq!(sheet.voice_state(), &VoiceState::Set("v-1".to_owned()));
        assert!(sheet.has_sub_icons_key());

        let mut draft = CharacterSheetDraft::new();
        draft.clear_voice_id(&sheet).unwrap();
        draft.set_sub_icons(&sheet, Vec::new()).unwrap();

        let rendered = render_and_verify(&sheet, &draft)
            .unwrap_or_else(|e| panic!("AUD-74 case {case_idx} failed: {e}"));
        let reloaded = rendered.reloaded();
        assert_eq!(reloaded.voice_state(), &VoiceState::Absent);
        assert!(!reloaded.has_sub_icons_key());
        assert!(reloaded.sub_icons().is_empty());
        let txt = String::from_utf8(rendered.bytes().to_vec()).unwrap();
        assert!(!txt.contains("\"voiceId\""));
        assert!(!txt.contains("\"subIcons\""));
        assert!(txt.contains(r#""nameReading": "そのまま""#));
    }

    // 5. Head-of-object simultaneous removal (voiceId & subIcons placed before "name")
    let base_txt =
        String::from_utf8(build_synthetic_sheet(&SyntheticSheetOptions::default())).unwrap();
    let head_html = base_txt.replace(
        "\"name\": \"合成冒険者\",",
        &format!("\"voiceId\": \"v-head\", {sub_json}, \"name\": \"合成冒険者\","),
    );
    let head_sheet = load_character_sheet(head_html.into_bytes()).unwrap();
    let mut head_draft = CharacterSheetDraft::new();
    head_draft.clear_voice_id(&head_sheet).unwrap();
    head_draft.set_sub_icons(&head_sheet, Vec::new()).unwrap();
    let head_rendered = render_and_verify(&head_sheet, &head_draft).expect("AUD-74 head removal");
    assert_eq!(head_rendered.reloaded().voice_state(), &VoiceState::Absent);
    assert!(!head_rendered.reloaded().has_sub_icons_key());
    assert_eq!(head_rendered.reloaded().name_value(), Some("合成冒険者"));

    // 6. Single-key removal still works cleanly
    let single_raw = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: &format!(r#""voiceId": "v-only", {sub_json}"#),
        ..Default::default()
    });
    let single_sheet = load_character_sheet(single_raw).unwrap();
    let mut single_draft = CharacterSheetDraft::new();
    single_draft.clear_voice_id(&single_sheet).unwrap();
    let single_rendered = render_and_verify(&single_sheet, &single_draft).unwrap();
    assert_eq!(
        single_rendered.reloaded().voice_state(),
        &VoiceState::Absent
    );
    assert!(single_rendered.reloaded().has_sub_icons_key());
}

#[test]
fn aud_75_sub_icons_load_validation_and_unknown_key_preservation() {
    // 1. Load-time pre-decode validation: invalid base64, PNG under WebP prefix,
    //    truncated RIFF, and RIFF length mismatch must make ONLY `SubIcons` read-only!
    let png_b64 = SAMPLE_PNG_URI
        .strip_prefix("data:image/png;base64,")
        .unwrap();
    let bad_uris = [
        "data:image/webp;base64,!!!invalid!!!".to_owned(),
        format!("data:image/webp;base64,{png_b64}"),
        "data:image/webp;base64,UklGRg==".to_owned(), // truncated "RIFF"
        // Valid RIFF..WEBP header with wrong RIFF size (0x00001000 != actual)
        "data:image/webp;base64,UklGRgAQAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=".to_owned(),
    ];
    for (idx, bad_uri) in bad_uris.iter().enumerate() {
        let extra = format!(
            r#""subIcons": [{{"label": "不正{idx}", "icon": {{"mime": "image/webp", "dataUri": "{bad_uri}"}}}}]"#
        );
        let raw = build_synthetic_sheet(&SyntheticSheetOptions {
            extra_data_members: &extra,
            ..Default::default()
        });
        let sheet = load_character_sheet(raw).unwrap();
        assert!(
            !sheet.is_section_editable(SectionName::SubIcons),
            "AUD-75 case {idx}: invalid subIcons must be read-only on load"
        );
        assert!(
            sheet
                .diagnostic_baseline()
                .section(SectionName::SubIcons)
                .diagnostic_codes
                .contains(&"invalid-additional-icons".to_owned())
        );
        assert!(sheet.is_section_editable(SectionName::Name));
        let mut d = CharacterSheetDraft::new();
        d.set_name(&sheet, format!("他区画編集{idx}")).unwrap();
        let r = render_and_verify(&sheet, &d).unwrap();
        assert_eq!(
            r.reloaded()
                .diagnostic_baseline()
                .section(SectionName::SubIcons)
                .json_bytes,
            sheet
                .diagnostic_baseline()
                .section(SectionName::SubIcons)
                .json_bytes
        );
    }

    // 2. Unknown keys on BOTH outer object AND inner `icon` object must be preserved across
    //    label edit, reorder, and deletion of another entry!
    let extra_unknown = format!(
        r#""subIcons": [{{"label": "笑顔", "outerExtra": 1, "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}", "innerExtra": "keep1"}}}}, {{"label": "驚き", "outerExtra": 2, "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}", "innerExtra": "keep2"}}}}]"#
    );
    let raw = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: &extra_unknown,
        ..Default::default()
    });
    let sheet = load_character_sheet(raw).unwrap();
    assert!(sheet.is_section_editable(SectionName::SubIcons));
    assert_eq!(sheet.sub_icons().len(), 2);

    // 2a. Label edit on entry 0 + reorder [1, 0] -> BOTH entries keep outerExtra & innerExtra!
    let mut d1 = CharacterSheetDraft::new();
    d1.edit_sub_icon_label(&sheet, 0, "微笑").unwrap();
    d1.reorder_sub_icons(&sheet, vec![1, 0]).unwrap();
    let r1 = render_and_verify(&sheet, &d1).expect("render label edit + reorder");
    let txt1 = String::from_utf8(r1.bytes().to_vec()).unwrap();
    assert_eq!(r1.reloaded().sub_icons()[0].label, "驚き");
    assert_eq!(r1.reloaded().sub_icons()[1].label, "微笑");
    assert!(txt1.contains(r#""outerExtra": 1"#));
    assert!(txt1.contains(r#""innerExtra": "keep1""#));
    assert!(txt1.contains(r#""outerExtra": 2"#));
    assert!(txt1.contains(r#""innerExtra": "keep2""#));

    // 2b. Delete entry 1 ("微笑") -> surviving entry 0 ("驚き") keeps outerExtra: 2 & innerExtra: "keep2"!
    let sheet2 = r1.reloaded().clone();
    let mut d2 = CharacterSheetDraft::new();
    d2.remove_sub_icon(&sheet2, 1).unwrap();
    let r2 = render_and_verify(&sheet2, &d2).expect("render delete 1 subIcon");
    let txt2 = String::from_utf8(r2.bytes().to_vec()).unwrap();
    assert_eq!(r2.reloaded().sub_icons().len(), 1);
    assert_eq!(r2.reloaded().sub_icons()[0].label, "驚き");
    assert!(txt2.contains(r#""outerExtra": 2"#));
    assert!(txt2.contains(r#""innerExtra": "keep2""#));
    assert!(!txt2.contains(r#""outerExtra": 1"#));
}
