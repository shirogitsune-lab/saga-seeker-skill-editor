// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 tests for Icon/SubIcons/VoiceId preservation (S2-10) and
//! invalid inputs, bounds, and patch conflict rejection (S2-14).

mod common;

use common::{SAMPLE_PNG_URI, SAMPLE_WEBP_URI, SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    ByteSpan, CharacterSheetDraft, CoreError, MAX_HTML_BYTES, MAX_JSON_DEPTH, PatchPlan,
    ProfileField, SectionName, VoiceState, load_character_sheet, render_and_verify,
};

#[test]
fn s2_10_icon_subicons_voice_preservation() {
    // Case A: PNG icon + absent voiceId + absent subIcons (no private catalog required).
    let raw_png = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/png",
        icon_uri: SAMPLE_PNG_URI,
        ..Default::default()
    });
    let sheet_png = load_character_sheet(raw_png).expect("load PNG sheet");
    assert_eq!(
        sheet_png.icon_info().map(|i| i.mime.as_str()),
        Some("image/png")
    );
    assert_eq!(sheet_png.voice_state(), &VoiceState::Absent);
    assert!(!sheet_png.has_sub_icons_key());
    assert!(sheet_png.sub_icons().is_empty());

    let mut draft_png = CharacterSheetDraft::new();
    draft_png
        .set_name(&sheet_png, "PNG保持確認")
        .expect("edit name");
    let rendered_png = render_and_verify(&sheet_png, &draft_png).expect("render PNG sheet");
    assert_eq!(
        rendered_png
            .reloaded()
            .icon_info()
            .map(|i| i.data_uri.as_str()),
        Some(SAMPLE_PNG_URI)
    );
    assert_eq!(
        rendered_png
            .reloaded()
            .diagnostic_baseline()
            .section(SectionName::Icon)
            .json_bytes,
        sheet_png
            .diagnostic_baseline()
            .section(SectionName::Icon)
            .json_bytes
    );
    assert_eq!(rendered_png.reloaded().voice_state(), &VoiceState::Absent);
    assert!(!rendered_png.reloaded().has_sub_icons_key());

    // Case B: WebP icon + empty voiceId ("") + empty subIcons ([]).
    let extra_empty = r#""voiceId": "", "subIcons": []"#;
    let raw_empty = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/webp",
        icon_uri: SAMPLE_WEBP_URI,
        extra_data_members: extra_empty,
        ..Default::default()
    });
    let sheet_empty = load_character_sheet(raw_empty).expect("load empty optional keys");
    assert_eq!(sheet_empty.voice_state(), &VoiceState::Empty);
    assert!(sheet_empty.has_sub_icons_key());
    assert!(sheet_empty.sub_icons().is_empty());

    // Case C: WebP icon + set voiceId + populated subIcons; edit profile and confirm verbatim preservation.
    let extra_set = format!(
        r#""voiceId": "synth-voice-001", "subIcons": [{{"label": "笑顔", "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}"}}}}, {{"label": "驚き", "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}"}}}}]"#
    );
    let raw_set = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: &extra_set,
        ..Default::default()
    });
    let sheet_set = load_character_sheet(raw_set).expect("load populated optional keys");
    assert_eq!(
        sheet_set.voice_state(),
        &VoiceState::Set("synth-voice-001".to_owned())
    );
    assert!(sheet_set.has_sub_icons_key());
    assert_eq!(sheet_set.sub_icons().len(), 2);
    assert_eq!(sheet_set.sub_icons()[0].label, "笑顔");
    assert_eq!(sheet_set.sub_icons()[1].label, "驚き");

    let mut draft_set = CharacterSheetDraft::new();
    draft_set
        .set_profile_field(&sheet_set, ProfileField::Appearance, "銀髪・長身")
        .expect("edit profile");
    let rendered_set =
        render_and_verify(&sheet_set, &draft_set).expect("render with optional keys");
    for sec in [
        SectionName::Icon,
        SectionName::VoiceId,
        SectionName::SubIcons,
    ] {
        assert_eq!(
            rendered_set
                .reloaded()
                .diagnostic_baseline()
                .section(sec)
                .json_bytes,
            sheet_set.diagnostic_baseline().section(sec).json_bytes
        );
    }
    assert_eq!(
        rendered_set.reloaded().voice_state(),
        &VoiceState::Set("synth-voice-001".to_owned())
    );
    assert_eq!(rendered_set.reloaded().sub_icons().len(), 2);
}

#[test]
fn s2_14_invalid_inputs_bounds_and_patch_conflicts() {
    // 1. Input size bound (MAX_HTML_BYTES + 1) rejected cleanly.
    let oversized = vec![b' '; MAX_HTML_BYTES + 1];
    assert!(matches!(
        load_character_sheet(oversized),
        Err(CoreError::InputTooLarge { .. })
    ));

    // 2. JSON nesting depth bound (> MAX_JSON_DEPTH) rejected cleanly.
    let depth = MAX_JSON_DEPTH + 4;
    let mut nested = String::with_capacity(depth * 2 + 256);
    nested.push_str("<!DOCTYPE html><html><body><ul id=\"skills-value\"></ul><script id=\"character-sheet-data\" type=\"application/json\">");
    for _ in 0..depth {
        nested.push('[');
    }
    for _ in 0..depth {
        nested.push(']');
    }
    nested.push_str("</script></body></html>");
    assert!(matches!(
        load_character_sheet(nested.into_bytes()),
        Err(CoreError::JsonDepthExceeded { .. })
    ));

    // 3. PatchPlan rejects overlapping, contained, and crossing spans without panicking.
    let src = b"0123456789abcdef";
    let mut overlap = PatchPlan::new();
    overlap.push(ByteSpan::new(2, 6, src.len()).unwrap(), b"AA".to_vec());
    overlap.push(ByteSpan::new(4, 8, src.len()).unwrap(), b"BB".to_vec());
    assert!(matches!(
        overlap.apply_and_verify(src),
        Err(CoreError::OverlappingPatch { .. })
    ));

    let mut contained = PatchPlan::new();
    contained.push(ByteSpan::new(1, 10, src.len()).unwrap(), b"XX".to_vec());
    contained.push(ByteSpan::new(3, 5, src.len()).unwrap(), b"YY".to_vec());
    assert!(matches!(
        contained.apply_and_verify(src),
        Err(CoreError::OverlappingPatch { .. })
    ));

    // 4. Malformed HTML / invalid UTF-8 / invalid JSON / non-array skills fail cleanly.
    assert!(matches!(
        load_character_sheet(vec![0xff, 0xfe, 0xfd]),
        Err(CoreError::HtmlStructure(_))
    ));
    assert!(matches!(
        load_character_sheet(b"<html><body><ul id=\"skills-value\"></ul><script id=\"character-sheet-data\">{bad json</script></body></html>".to_vec()),
        Err(CoreError::InvalidJson(_))
    ));
    assert!(matches!(
        load_character_sheet(b"<html><body><ul id=\"skills-value\"></ul><script id=\"character-sheet-data\">{\"formatVersion\":\"1.0.0\",\"data\":{\"skills\":\"not-array\"}}</script></body></html>".to_vec()),
        Err(CoreError::InvalidJson(_))
    ));

    // 5. Read-only section rejects draft edits; whole-sheet read-only rejects all edits.
    let raw_ro_name = build_synthetic_sheet(&SyntheticSheetOptions {
        name_html: "HTML名前",
        name_json: "JSON名前",
        ..Default::default()
    });
    let sheet_ro_name = load_character_sheet(raw_ro_name).expect("load mismatched name");
    assert!(!sheet_ro_name.is_section_editable(SectionName::Name));
    let mut draft = CharacterSheetDraft::new();
    assert!(matches!(
        draft.set_name(&sheet_ro_name, "変更"),
        Err(CoreError::SectionReadOnly(SectionName::Name))
    ));

    let raw_whole_ro = String::from_utf8(build_synthetic_sheet(&SyntheticSheetOptions::default()))
        .unwrap()
        .replace(
            "\"formatVersion\": \"1.0.0\"",
            "\"formatVersion\": \"9.9.9\"",
        )
        .into_bytes();
    let sheet_whole_ro = load_character_sheet(raw_whole_ro).expect("load unsupported format");
    assert!(sheet_whole_ro.whole_sheet_read_only());
    assert!(matches!(
        draft.set_profile_field(&sheet_whole_ro, ProfileField::Appearance, "変更"),
        Err(CoreError::WholeSheetReadOnly)
    ));
}
