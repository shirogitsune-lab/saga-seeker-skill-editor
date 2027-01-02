// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S2-11: 319-sheet anonymous structural survey synthetic regression suite (T-SURVEY-01..08).
//!
//! Strictly synthetic test data derived solely from the documented anonymous structural
//! observations in `docs/rust-migration/r2-domain-and-safety.md`. Contains zero real
//! character sheets, personal data, private assets, or real hashes.

mod common;

use common::{SAMPLE_PNG_URI, SAMPLE_WEBP_URI, SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, MAX_MEMORIES, MemoryField, MemoryTagEncoding, ProfileField,
    SectionName, SkillKind, load_character_sheet, render_and_verify,
};

#[test]
fn s2_11_survey_319_synthetic_regression_suite() {
    // -------------------------------------------------------------------------
    // T-SURVEY-01: Mixed LF+CRLF, <br>/<br/>/<br />, unmodified exact byte match,
    // and 1-field edit preserving other sections' newlines verbatim.
    // -------------------------------------------------------------------------
    let raw_01 = build_synthetic_sheet(&SyntheticSheetOptions::default());
    let sheet_01 = load_character_sheet(raw_01.clone()).expect("T-SURVEY-01 load");
    let unchanged =
        render_and_verify(&sheet_01, &CharacterSheetDraft::new()).expect("T-SURVEY-01 no-op");
    assert_eq!(unchanged.bytes(), raw_01.as_slice());

    let mut d01 = CharacterSheetDraft::new();
    d01.set_profile_field(&sheet_01, ProfileField::Appearance, "銀髪")
        .expect("T-SURVEY-01 edit");
    let r01 = render_and_verify(&sheet_01, &d01).expect("T-SURVEY-01 render");
    let txt01 = String::from_utf8(r01.bytes().to_vec()).expect("utf8");
    assert!(txt01.contains("<!DOCTYPE html>\r\n<html lang=\"ja\">\n"));
    assert!(txt01.contains("一行目<br>二行目<br/>三行目<br />四行目"));

    // -------------------------------------------------------------------------
    // T-SURVEY-02 & T-SURVEY-03: Unknown key `nameReading` preserved byte-for-byte;
    // missing `characterId` edits and saves cleanly; 8 synthetic `data` key combinations
    // covering mandatory 7 keys + subsets of `{characterId, subIcons, voiceId, nameReading}`.
    // -------------------------------------------------------------------------
    let sub_icons_json = format!(
        r#""subIcons": [{{"label": "通常", "icon": {{"mime": "image/webp", "dataUri": "{SAMPLE_WEBP_URI}"}}}}]"#
    );
    let key_combos: Vec<String> = vec![
        String::new(), // 1. mandatory 7 only (T-SURVEY-03: no characterId)
        r#""characterId": "synth-cid-01""#.to_owned(), // 2. +characterId
        r#""voiceId": "synth-v-01""#.to_owned(), // 3. +voiceId
        sub_icons_json.clone(), // 4. +subIcons
        r#""nameReading": "ごうせいぼうけんしゃ""#.to_owned(), // 5. +nameReading (T-SURVEY-02)
        r#""characterId": "synth-cid-02", "voiceId": "synth-v-02""#.to_owned(), // 6. +characterId +voiceId
        format!(r#""characterId": "synth-cid-03", {sub_icons_json}"#), // 7. +characterId +subIcons
        format!(
            r#""characterId": "synth-cid-04", "voiceId": "synth-v-04", {sub_icons_json}, "nameReading": "よみがな""#
        ), // 8. all 4 optional/unknown keys
    ];
    for (idx, extra) in key_combos.iter().enumerate() {
        let raw = build_synthetic_sheet(&SyntheticSheetOptions {
            extra_data_members: extra,
            ..Default::default()
        });
        let sheet = load_character_sheet(raw).unwrap_or_else(|e| panic!("combo {idx}: {e}"));
        assert!(sheet.is_section_editable(SectionName::Name));
        let mut d = CharacterSheetDraft::new();
        d.set_name(&sheet, format!("合成名{idx}"))
            .expect("edit name");
        let r = render_and_verify(&sheet, &d).expect("render combo");
        let t = String::from_utf8(r.bytes().to_vec()).expect("utf8");
        if extra.contains("nameReading") {
            assert!(t.contains("nameReading"));
        }
        if extra.contains("characterId") {
            assert!(t.contains("characterId"));
        } else {
            assert!(!t.contains("characterId"));
        }
    }

    // -------------------------------------------------------------------------
    // T-SURVEY-04 & T-SURVEY-05: Missing `key` original skill, non-`skN` ID,
    // empty/null/duplicate IDs; unedited abnormal skills preserved byte-for-byte;
    // consent required before repairing abnormal ID with smallest unused `skN`.
    // -------------------------------------------------------------------------
    let skills_json_0405 = concat!(
        "[",
        r#"{"id":"ai-custom-99","name":"鍵欠落技","type":"","description":"説明A"},"#,
        r#"{"id":"sk1","name":"既存技","type":"","key":"","description":"説明B"},"#,
        r#"{"id":"","name":"空ID技","type":"","key":"","description":"説明C"},"#,
        r#"{"id":null,"name":"NullID技","type":"","key":"","description":"説明D"},"#,
        r#"{"id":"dup-id","name":"重複1","type":"","key":"","description":"説明E"},"#,
        r#"{"id":"dup-id","name":"重複2","type":"","key":"","description":"説明F"}"#,
        "]"
    );
    let skills_html_0405 = concat!(
        r#"<li data-skill-id="ai-custom-99" data-skill-name="鍵欠落技" data-skill-type="" data-skill-description="説明A">鍵欠落技</li>"#,
        r#"<li data-skill-id="sk1" data-skill-name="既存技" data-skill-type="" data-skill-description="説明B">既存技</li>"#,
        r#"<li data-skill-id="" data-skill-name="空ID技" data-skill-type="" data-skill-description="説明C">空ID技</li>"#,
        r#"<li data-skill-id="" data-skill-name="NullID技" data-skill-type="" data-skill-description="説明D">NullID技</li>"#,
        r#"<li data-skill-id="dup-id" data-skill-name="重複1" data-skill-type="" data-skill-description="説明E">重複1</li>"#,
        r#"<li data-skill-id="dup-id" data-skill-name="重複2" data-skill-type="" data-skill-description="説明F">重複2</li>"#
    );
    let raw_0405 = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: skills_json_0405,
        skills_html_lis: skills_html_0405,
        ..Default::default()
    });
    let sheet_0405 = load_character_sheet(raw_0405).expect("T-SURVEY-04/05 load");
    assert!(sheet_0405.is_section_editable(SectionName::Skills));
    assert_eq!(
        sheet_0405.skills()[0].classification.kind,
        SkillKind::Original
    );
    assert_eq!(
        sheet_0405.skills()[1].classification.kind,
        SkillKind::Original
    );
    assert_eq!(
        sheet_0405.skills()[2].classification.kind,
        SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(
        sheet_0405.skills()[3].classification.kind,
        SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(
        sheet_0405.skills()[4].classification.kind,
        SkillKind::OriginalNeedsIdRepair
    );

    // Edit missing-key skill (index 0): preserves non-skN id and missing `key`.
    let mut d0405 = CharacterSheetDraft::new();
    d0405
        .edit_original_skill(&sheet_0405, 0, "鍵欠落技改", "更新説明A", false)
        .expect("edit missing-key original");
    // Repairing index 2 without consent fails; with consent issues `sk2` (sk1 is already used).
    assert!(matches!(
        d0405.edit_original_skill(&sheet_0405, 2, "修復技", "修復後", false),
        Err(CoreError::ConsentRequired(_))
    ));
    d0405
        .edit_original_skill(&sheet_0405, 2, "修復技", "修復後", true)
        .expect("edit with repair consent");
    let r0405 = render_and_verify(&sheet_0405, &d0405).expect("render T-SURVEY-04/05");
    let t0405 = String::from_utf8(r0405.bytes().to_vec()).expect("utf8");
    assert!(t0405.contains(
        r#"{"id":"ai-custom-99","name":"鍵欠落技改","type":"","description":"更新説明A"}"#
    ));
    assert_eq!(r0405.reloaded().skills()[2].id.as_deref(), Some("sk2"));
    // Unedited abnormal skills (null id, duplicate ids) remain untouched verbatim!
    assert!(
        t0405.contains(r#"{"id":null,"name":"NullID技","type":"","key":"","description":"説明D"}"#)
    );
    assert!(
        t0405
            .contains(r#"{"id":"dup-id","name":"重複1","type":"","key":"","description":"説明E"}"#)
    );

    // -------------------------------------------------------------------------
    // T-SURVEY-06: JSON 3 skills + HTML 6 direct-child `li` (trailing 3 vacant
    // including `&nbsp;`) is editable; non-empty trailing `li` becomes read-only.
    // -------------------------------------------------------------------------
    let skills_json_06 = concat!(
        "[",
        r#"{"id":"sk1","name":"技1","type":"","key":"","description":"d1"},"#,
        r#"{"id":"sk2","name":"技2","type":"","key":"","description":"d2"},"#,
        r#"{"id":"sk3","name":"技3","type":"","key":"","description":"d3"}"#,
        "]"
    );
    let skills_html_06_ok = concat!(
        r#"<li data-skill-id="sk1" data-skill-name="技1" data-skill-type="" data-skill-description="d1">技1</li>"#,
        r#"<li data-skill-id="sk2" data-skill-name="技2" data-skill-type="" data-skill-description="d2">技2</li>"#,
        r#"<li data-skill-id="sk3" data-skill-name="技3" data-skill-type="" data-skill-description="d3">技3</li>"#,
        "<li>&nbsp;</li><li></li><li>&nbsp;</li>"
    );
    let sheet_06_ok = load_character_sheet(build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: skills_json_06,
        skills_html_lis: skills_html_06_ok,
        ..Default::default()
    }))
    .expect("T-SURVEY-06 ok");
    assert!(sheet_06_ok.is_section_editable(SectionName::Skills));

    let skills_html_06_bad = skills_html_06_ok.replace("<li></li>", "<li data-extra=\"1\"></li>");
    let sheet_06_bad = load_character_sheet(build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: skills_json_06,
        skills_html_lis: &skills_html_06_bad,
        ..Default::default()
    }))
    .expect("T-SURVEY-06 bad");
    assert!(!sheet_06_bad.is_section_editable(SectionName::Skills));

    // -------------------------------------------------------------------------
    // T-SURVEY-07: 15-memory boundary (normal + placeholder + JSON-only),
    // add limit enforcement, 6↔7 display move, and PIPE/JSON tag preservation.
    // -------------------------------------------------------------------------
    let mut mem_json_items = Vec::new();
    let mut mem_html_items = Vec::new();
    mem_json_items.push(
        r#"{"id":"m-0","title":"記憶0","summary":"s0","location":"l0","intent":"i0","outcome":"o0","tags":["a","b"],"isPlaceholder":false}"#.to_owned(),
    );
    mem_html_items.push(
        r#"<li data-memory-id="m-0" data-memory-title="記憶0" data-memory-summary="s0" data-memory-location="l0" data-memory-intent="i0" data-memory-outcome="o0" data-memory-tags="a|b">記憶0</li>"#.to_owned(),
    );
    mem_json_items.push(
        r#"{"id":"","title":"","summary":"","location":"","intent":"","outcome":"","tags":[],"isPlaceholder":true}"#.to_owned(),
    );
    mem_html_items.push("<li>&nbsp;</li>".to_owned());
    for i in 2..MAX_MEMORIES {
        mem_json_items.push(format!(
            r#"{{"id":"m-{i}","title":"記憶{i}","summary":"s{i}","location":"l{i}","intent":"i{i}","outcome":"o{i}","tags":["t{i}"],"isPlaceholder":false}}"#
        ));
        if i < 6 {
            mem_html_items.push(format!(
                r#"<li data-memory-id="m-{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags="[&quot;t{i}&quot;]">記憶{i}</li>"#
            ));
        }
    }
    let mem_json_07 = format!("[{}]", mem_json_items.join(", "));
    let mem_html_07 = mem_html_items.join("");
    let sheet_07 = load_character_sheet(build_synthetic_sheet(&SyntheticSheetOptions {
        memories_json: &mem_json_07,
        memories_html_lis: &mem_html_07,
        ..Default::default()
    }))
    .expect("T-SURVEY-07 load");
    assert_eq!(sheet_07.memories().len(), MAX_MEMORIES);
    assert_eq!(
        sheet_07.memories()[0].tag_encoding,
        Some(MemoryTagEncoding::Pipe)
    );

    let mut d07 = CharacterSheetDraft::new();
    assert!(matches!(
        d07.add_normal_memory(&sheet_07, "m-over"),
        Err(CoreError::InvalidEdit(_))
    ));
    d07.set_memory_tags(&sheet_07, 0, vec!["x".to_owned(), "y".to_owned()])
        .expect("edit pipe tags");
    d07.move_memory(&sheet_07, 6, 2)
        .expect("move 7th memory into display slot 2");
    d07.set_memory_field(&sheet_07, 2, MemoryField::Title, "昇格記憶6")
        .expect("edit promoted memory");
    let r07 = render_and_verify(&sheet_07, &d07).expect("render T-SURVEY-07");
    let t07 = String::from_utf8(r07.bytes().to_vec()).expect("utf8");
    assert!(t07.contains(r#"data-memory-tags="x|y""#));
    assert_eq!(r07.reloaded().memories()[2].record.id, "m-6");
    assert_eq!(r07.reloaded().memories()[2].record.title, "昇格記憶6");
    assert!(r07.reloaded().memories()[6].html_li_span.is_none());

    // -------------------------------------------------------------------------
    // T-SURVEY-08 (R3-S2 scope): Existing `image/png` icon preserved verbatim
    // when editing other sections. (512x512 WebP conversion is deferred to R3-S3.)
    // -------------------------------------------------------------------------
    let raw_08 = build_synthetic_sheet(&SyntheticSheetOptions {
        icon_mime: "image/png",
        icon_uri: SAMPLE_PNG_URI,
        ..Default::default()
    });
    let sheet_08 = load_character_sheet(raw_08).expect("T-SURVEY-08 load");
    let mut d08 = CharacterSheetDraft::new();
    d08.set_name(&sheet_08, "PNG不変確認")
        .expect("T-SURVEY-08 edit");
    let r08 = render_and_verify(&sheet_08, &d08).expect("T-SURVEY-08 render");
    assert_eq!(
        r08.reloaded().icon_info().map(|i| i.data_uri.as_str()),
        Some(SAMPLE_PNG_URI)
    );
    assert_eq!(
        r08.reloaded()
            .diagnostic_baseline()
            .section(SectionName::Icon)
            .json_bytes,
        sheet_08
            .diagnostic_baseline()
            .section(SectionName::Icon)
            .json_bytes
    );
}
