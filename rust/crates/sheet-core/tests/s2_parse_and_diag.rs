// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 acceptance tests: S2-01 (all 9 sections parse), S2-02 (per-section mismatch isolation),
//! and S2-03 (duplicate JSON key detection across all 9 sections).

mod common;

use common::{SAMPLE_WEBP_URI, SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    MemoryTagEncoding, ProfileField, SectionName, Severity, SkillKind, StatusField, StatusRank,
    VoiceState, load_character_sheet,
};

#[test]
fn s2_01_parse_all_nine_sections_and_accessors() {
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: &format!(
            "\"characterId\": \"char-001\",\n    \"voiceId\": \"voice-ja-01\",\n    \"subIcons\": [{{\"label\": \"笑顔\", \"icon\": {{\"mime\": \"image/webp\", \"dataUri\": \"{SAMPLE_WEBP_URI}\"}}}}]"
        ),
        skills_json: r#"[{"id":"sk1","name":"観察","description":"周囲を調べる","type":"","key":""}]"#,
        skills_html_lis: r#"<li data-skill-id="sk1" data-skill-name="観察" data-skill-type="" data-skill-description="周囲を調べる">観察</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
        personalities_json: r#"[{"id":1,"name":"剛毅","type":"力","karma":"美徳"}]"#,
        personalities_html_lis: r#"<li>剛毅</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
        memories_json: r#"[{"id":"mem-20261226-0001","title":"初陣","summary":"記録","location":"港","intent":"調査","outcome":"成功","tags":["序章","港"],"isPlaceholder":false}]"#,
        memories_html_lis: r#"<li data-memory-id="mem-20261226-0001" data-memory-title="初陣" data-memory-summary="記録" data-memory-location="港" data-memory-intent="調査" data-memory-outcome="成功" data-memory-tags="序章|港">初陣</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
        ..Default::default()
    });

    let sheet = load_character_sheet(html).expect("load full 9-section sheet");
    assert!(!sheet.whole_sheet_read_only());
    for &sec in &SectionName::ALL {
        assert!(
            sheet.is_section_editable(sec),
            "expected section {} to be editable",
            sec.as_str()
        );
    }

    assert_eq!(sheet.name_value(), Some("合成冒険者"));
    assert_eq!(sheet.profile_value(ProfileField::Appearance), Some("黒髪"));
    assert_eq!(
        sheet.status_rank(StatusField::Strength),
        Some(StatusRank::D)
    );
    assert_eq!(sheet.status_rank(StatusField::Luck), Some(StatusRank::S));
    assert_eq!(sheet.status_charm(), Some("E"));
    assert_eq!(sheet.icon_info().unwrap().mime, "image/webp");
    assert_eq!(sheet.skills().len(), 1);
    assert_eq!(sheet.skills()[0].classification.kind, SkillKind::Original);
    assert_eq!(sheet.vacant_skill_slot_count(), 5);
    assert_eq!(sheet.personalities().len(), 1);
    assert_eq!(sheet.personalities()[0].keyword.name, "剛毅");
    assert_eq!(sheet.memories().len(), 1);
    assert_eq!(
        sheet.memories()[0].tag_encoding,
        Some(MemoryTagEncoding::Pipe)
    );
    assert_eq!(
        sheet.voice_state(),
        &VoiceState::Set("voice-ja-01".to_owned())
    );
    assert_eq!(sheet.sub_icons().len(), 1);
    assert_eq!(sheet.sub_icons()[0].label, "笑顔");
    assert!(sheet.has_sub_icons_key());
}

#[test]
fn s2_02_per_section_mismatch_and_readonly_isolation() {
    // Mismatch in `name` and `status` must NOT make `profile` or `personalities` read-only.
    let mut html = String::from_utf8(build_synthetic_sheet(&SyntheticSheetOptions {
        name_html: "HTML不一致名",
        name_json: "JSON名",
        ..Default::default()
    }))
    .unwrap();
    // Corrupt Strength rank in HTML from D to S
    html = html.replacen(
        "<span class=\"parameter-rank\">D</span>",
        "<span class=\"parameter-rank\">S</span>",
        1,
    );

    let sheet = load_character_sheet(html.into_bytes()).unwrap();
    assert!(!sheet.whole_sheet_read_only());
    assert!(!sheet.is_section_editable(SectionName::Name));
    assert!(!sheet.is_section_editable(SectionName::Status));
    assert_eq!(
        sheet
            .diagnostic_baseline()
            .section(SectionName::Name)
            .diagnostic_codes,
        vec!["json-html-mismatch"]
    );
    assert_eq!(
        sheet
            .diagnostic_baseline()
            .section(SectionName::Status)
            .diagnostic_codes,
        vec!["json-html-mismatch"]
    );
    // Unrelated sections remain editable!
    for sec in [
        SectionName::Profile,
        SectionName::Icon,
        SectionName::Skills,
        SectionName::Personalities,
        SectionName::Memories,
        SectionName::VoiceId,
        SectionName::SubIcons,
    ] {
        assert!(
            sheet.is_section_editable(sec),
            "section {} must remain editable despite name/status mismatch",
            sec.as_str()
        );
    }
}

#[test]
fn s2_03_duplicate_json_key_detection_all_nine_sections() {
    // Verify ADR 0016 duplicate-key detection independently for all 9 sections!
    let base = String::from_utf8(build_synthetic_sheet(&SyntheticSheetOptions {
        extra_data_members: &format!(
            "\"voiceId\": \"v1\",\n    \"subIcons\": [{{\"label\": \"A\", \"icon\": {{\"mime\": \"image/webp\", \"dataUri\": \"{SAMPLE_WEBP_URI}\"}}}}]"
        ),
        ..Default::default()
    }))
    .unwrap();

    let cases: [(&str, &str, SectionName); 9] = [
        (
            "\"name\": \"合成冒険者\",",
            "\"name\": \"合成冒険者\", \"name\": \"合成冒険者\",",
            SectionName::Name,
        ),
        (
            "\"appearance\": \"黒髪\",",
            "\"appearance\": \"黒髪\", \"appearance\": \"黒髪\",",
            SectionName::Profile,
        ),
        (
            "\"strength\": \"D\",",
            "\"strength\": \"D\", \"strength\": \"D\",",
            SectionName::Status,
        ),
        (
            "\"mime\": \"image/webp\",",
            "\"mime\": \"image/webp\", \"mime\": \"image/webp\",",
            SectionName::Icon,
        ),
        (
            "\"skills\": [],",
            "\"skills\": [], \"skills\": [],",
            SectionName::Skills,
        ),
        (
            "\"personalities\": [],",
            "\"personalities\": [], \"personalities\": [],",
            SectionName::Personalities,
        ),
        (
            "\"memories\": [],",
            "\"memories\": [], \"memories\": [],",
            SectionName::Memories,
        ),
        (
            "\"voiceId\": \"v1\",",
            "\"voiceId\": \"v1\", \"voiceId\": \"v1\",",
            SectionName::VoiceId,
        ),
        (
            "\"label\": \"A\",",
            "\"label\": \"A\", \"label\": \"A\",",
            SectionName::SubIcons,
        ),
    ];

    for (needle, replacement, expected_ro) in cases {
        let mutated = base.replacen(needle, replacement, 1);
        assert_ne!(
            mutated, base,
            "failed to inject duplicate key for {:?}",
            expected_ro
        );
        let sheet = load_character_sheet(mutated.into_bytes()).unwrap();
        assert!(
            !sheet.whole_sheet_read_only(),
            "section-level dup key in {:?} must not make whole sheet read-only",
            expected_ro
        );
        let diag = sheet.diagnostic_baseline().section(expected_ro);
        assert!(
            !diag.editable,
            "{:?} must be read-only on duplicate key",
            expected_ro
        );
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(diag.diagnostic_codes, vec!["duplicate-key"]);
        // At least one unrelated section remains editable
        let other = if expected_ro == SectionName::Name {
            SectionName::Profile
        } else {
            SectionName::Name
        };
        assert!(
            sheet.is_section_editable(other),
            "unrelated section {:?} must stay editable when {:?} has duplicate key",
            other,
            expected_ro
        );
    }

    // Root duplicate `data` makes whole sheet read-only with `ambiguous-json-root`
    let dup_root = base.replacen(
        "\"formatVersion\": \"1.0.0\",",
        "\"formatVersion\": \"1.0.0\", \"formatVersion\": \"1.0.0\",",
        1,
    );
    let ro_sheet = load_character_sheet(dup_root.into_bytes()).unwrap();
    assert!(ro_sheet.whole_sheet_read_only());
    for &sec in &SectionName::ALL {
        assert!(!ro_sheet.is_section_editable(sec));
        assert_eq!(
            ro_sheet.diagnostic_baseline().section(sec).diagnostic_codes,
            vec!["ambiguous-json-root"]
        );
    }
}
