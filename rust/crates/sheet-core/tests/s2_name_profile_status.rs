// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 acceptance tests: S2-04 (local patch & escaping), S2-05 (name + profile multi-edit
//! & continuous save), and S2-09 (status structure & local patch).

mod common;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, ProfileField, SectionName, StatusField, StatusRank,
    load_character_sheet, render_and_verify,
};

#[test]
fn s2_04_local_patch_preserves_unedited_bytes_and_escapes() {
    let raw = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: "\"nameReading\": \"ごうせいぼうけんしゃ\"",
        ..Default::default()
    });
    let sheet = load_character_sheet(raw.clone()).unwrap();

    // Unmodified render returns exact bytes
    let empty_draft = CharacterSheetDraft::new();
    let unmod = render_and_verify(&sheet, &empty_draft).unwrap();
    assert_eq!(unmod.bytes(), raw.as_slice());

    // Script-safe JSON escaping (`</script>&<>`) & HTML text escaping
    let mut draft = CharacterSheetDraft::new();
    draft
        .set_name(&sheet, "勇者</script>&<>\"'")
        .expect("set name");
    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out_str = std::str::from_utf8(rendered.bytes()).unwrap();
    assert!(out_str.contains(r#""name": "勇者\u003c/script\u003e\u0026\u003c\u003e\"'""#));
    assert!(out_str.contains(r#"<h1 id="name-value">勇者&lt;/script&gt;&amp;&lt;&gt;"'</h1>"#));
    // Unknown key & mixed CRLF/LF preserved byte-for-byte
    assert!(out_str.contains("\"nameReading\": \"ごうせいぼうけんしゃ\""));
    assert!(out_str.contains("<!DOCTYPE html>\r\n<html lang=\"ja\">\n"));
    assert_eq!(
        rendered.reloaded().name_value(),
        Some("勇者</script>&<>\"'")
    );

    // Empty name renders `（未入力）` and reloads as `""`
    let mut empty_name_draft = CharacterSheetDraft::new();
    empty_name_draft.set_name(&sheet, "").unwrap();
    let r_empty = render_and_verify(&sheet, &empty_name_draft).unwrap();
    assert!(
        std::str::from_utf8(r_empty.bytes())
            .unwrap()
            .contains("<h1 id=\"name-value\">（未入力）</h1>")
    );
    assert_eq!(r_empty.reloaded().name_value(), Some(""));
}

#[test]
fn s2_05_name_and_profile_multi_edit_and_continuous_save() {
    let raw_a = build_synthetic_sheet(&SyntheticSheetOptions::default());
    let sheet_a = load_character_sheet(raw_a.clone()).unwrap();

    // Step 1: Edit multiple profile fields and render B
    let mut draft_b = CharacterSheetDraft::new();
    draft_b
        .set_profile_field(&sheet_a, ProfileField::BasicSettings, "変更B1\n二行目B1")
        .unwrap();
    draft_b
        .set_profile_field(&sheet_a, ProfileField::Appearance, "銀髪・青瞳")
        .unwrap();
    let rendered_b = render_and_verify(&sheet_a, &draft_b).unwrap();
    let sheet_b = rendered_b.reloaded().clone();
    assert_eq!(
        sheet_b.profile_value(ProfileField::BasicSettings),
        Some("変更B1\n二行目B1")
    );
    assert_eq!(
        sheet_b.profile_value(ProfileField::Appearance),
        Some("銀髪・青瞳")
    );

    // Step 2: On B, edit ONLY name and render C (R3-S2 mandatory continuous save scenario!)
    let mut draft_c = CharacterSheetDraft::new();
    draft_c.set_name(&sheet_b, "改名後C").unwrap();
    let rendered_c = render_and_verify(&sheet_b, &draft_c).unwrap();
    let sheet_c = rendered_c.reloaded();

    // C retains BOTH B's profile edits AND C's name edit!
    assert_eq!(sheet_c.name_value(), Some("改名後C"));
    assert_eq!(
        sheet_c.profile_value(ProfileField::BasicSettings),
        Some("変更B1\n二行目B1")
    );
    assert_eq!(
        sheet_c.profile_value(ProfileField::Appearance),
        Some("銀髪・青瞳")
    );
    // Original A and B bytes remain completely untouched
    assert_eq!(sheet_a.raw_bytes(), raw_a.as_slice());
    assert_eq!(sheet_b.name_value(), Some("合成冒険者"));
}

#[test]
fn s2_09_status_structure_and_local_patch() {
    let raw = build_synthetic_sheet(&SyntheticSheetOptions::default());
    let sheet = load_character_sheet(raw).unwrap();
    assert_eq!(
        sheet.status_rank(StatusField::Strength),
        Some(StatusRank::D)
    );
    assert_eq!(
        sheet.status_rank(StatusField::Endurance),
        Some(StatusRank::E)
    );
    assert_eq!(sheet.status_charm(), Some("E"));

    let mut draft = CharacterSheetDraft::new();
    draft
        .set_status_rank(&sheet, StatusField::Strength, StatusRank::S)
        .unwrap();
    draft
        .set_status_rank(&sheet, StatusField::Luck, StatusRank::E)
        .unwrap();
    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(
        reloaded.status_rank(StatusField::Strength),
        Some(StatusRank::S)
    );
    assert_eq!(reloaded.status_rank(StatusField::Luck), Some(StatusRank::E));
    // Unedited abilities & JSON-only `charm` preserved
    assert_eq!(
        reloaded.status_rank(StatusField::Endurance),
        Some(StatusRank::E)
    );
    assert_eq!(
        reloaded.status_rank(StatusField::Intelligence),
        Some(StatusRank::C)
    );
    assert_eq!(reloaded.status_charm(), Some("E"));

    // Invalid rank in JSON makes ONLY status read-only
    let bad_rank = String::from_utf8(build_synthetic_sheet(&SyntheticSheetOptions::default()))
        .unwrap()
        .replacen("\"strength\": \"D\"", "\"strength\": \"Z\"", 1);
    let bad_sheet = load_character_sheet(bad_rank.into_bytes()).unwrap();
    assert!(!bad_sheet.is_section_editable(SectionName::Status));
    assert!(bad_sheet.is_section_editable(SectionName::Profile));
    let mut bad_draft = CharacterSheetDraft::new();
    assert_eq!(
        bad_draft.set_status_rank(&bad_sheet, StatusField::Strength, StatusRank::A),
        Err(CoreError::SectionReadOnly(SectionName::Status))
    );
}
