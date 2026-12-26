// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 acceptance tests: S2-06 (skills classification, ID repair consent, protected default
//! replacement, reorder) and S2-07 (personalities independent of skills & local patching).

mod common;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, PersonalityKeywordRecord, SectionName, SkillKind,
    load_character_sheet, render_and_verify,
};

#[test]
fn s2_06_skills_classification_id_repair_and_reorder() {
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: concat!(
            "[",
            r#"{"id":"ai-custom-99","name":"AI技","description":"説明1","type":"","extraKey":"keep-me"},"#,
            r#"{"id":"","name":"空ID技","description":"説明2","type":"","key":""},"#,
            r#"{"id":"1","name":"剛力","description":"既定説明","type":"physical","key":"strength_boost"}"#,
            "]"
        ),
        skills_html_lis: concat!(
            r#"<li data-extra="keep" data-skill-id="ai-custom-99" data-skill-name="AI技" data-skill-type="" data-skill-description="説明1">AI技</li>"#,
            r#"<li data-skill-id="" data-skill-name="空ID技" data-skill-type="" data-skill-description="説明2">空ID技</li>"#,
            r#"<li data-skill-id="1" data-skill-name="剛力" data-skill-type="physical" data-skill-description="既定説明">剛力</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        ..Default::default()
    });

    let sheet = load_character_sheet(html).unwrap();
    assert!(sheet.is_section_editable(SectionName::Skills));
    assert_eq!(sheet.skills().len(), 3);
    assert_eq!(sheet.vacant_skill_slot_count(), 3);
    assert_eq!(sheet.skills()[0].classification.kind, SkillKind::Original);
    assert!(!sheet.skills()[0].has_key_field);
    assert_eq!(
        sheet.skills()[1].classification.kind,
        SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(sheet.skills()[2].classification.kind, SkillKind::Default);

    // 1. Editing OriginalNeedsIdRepair WITHOUT consent must fail with ConsentRequired
    let mut draft = CharacterSheetDraft::new();
    assert!(matches!(
        draft.edit_original_skill(&sheet, 1, "更新2", "説明2改", false),
        Err(CoreError::ConsentRequired(_))
    ));

    // 2. Replacing Default WITHOUT both confirmations must fail with ConsentRequired
    assert!(matches!(
        draft.replace_default_skill_with_original(&sheet, 2, "置換技", "置換説明", true, false),
        Err(CoreError::ConsentRequired(_))
    ));

    // 3. Edit skill 0 (preserving non-skN ID `ai-custom-99`, missing `key`, `extraKey`, `data-extra`)
    //    AND repair skill 1 WITH consent (generates `sk1`) AND reorder [2, 0, 1]
    draft
        .edit_original_skill(&sheet, 0, "AI技改", "説明1改", false)
        .unwrap();
    draft
        .edit_original_skill(&sheet, 1, "修復後技", "説明2改", true)
        .unwrap();
    draft.reorder_skills(&sheet, vec![2, 0, 1]).unwrap();

    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out = std::str::from_utf8(rendered.bytes()).unwrap();
    let reloaded = rendered.reloaded();

    assert_eq!(reloaded.skills().len(), 3);
    // Position 0 is now the unedited Default skill ("1", "剛力")
    assert_eq!(reloaded.skills()[0].id.as_deref(), Some("1"));
    assert_eq!(reloaded.skills()[0].classification.kind, SkillKind::Default);
    // Position 1 is skill 0 with preserved non-skN ID, missing `key`, unknown JSON key & HTML attr
    assert_eq!(reloaded.skills()[1].id.as_deref(), Some("ai-custom-99"));
    assert!(!reloaded.skills()[1].has_key_field);
    assert_eq!(reloaded.skills()[1].name.as_deref(), Some("AI技改"));
    assert!(out.contains(r#""extraKey":"keep-me""#));
    assert!(out.contains(r#"data-extra="keep""#));
    // Position 2 is repaired skill 1 with newly generated `sk1`
    assert_eq!(reloaded.skills()[2].id.as_deref(), Some("sk1"));
    assert_eq!(
        reloaded.skills()[2].classification.kind,
        SkillKind::Original
    );

    // 4. Protected default replacement WITH both confirmations succeeds and generates `sk2`
    let mut rep_draft = CharacterSheetDraft::new();
    rep_draft
        .replace_default_skill_with_original(reloaded, 0, "新オリジナル", "置換済み", true, true)
        .unwrap();
    let r2 = render_and_verify(reloaded, &rep_draft).unwrap();
    assert_eq!(r2.reloaded().skills()[0].id.as_deref(), Some("sk2"));
    assert_eq!(
        r2.reloaded().skills()[0].classification.kind,
        SkillKind::Original
    );
}

#[test]
fn s2_07_personalities_independent_of_skills_and_patching() {
    // Skills is intentionally broken (JSON/HTML count mismatch), while personalities is valid!
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: r#"[{"id":"sk1","name":"壊れ","description":"不一致","type":"","key":""}]"#,
        skills_html_lis: r#"<li>&nbsp;</li>"#, // mismatch!
        personalities_json: r#"[{"id":1,"name":"剛毅","type":"力","karma":"美徳","custom":"stay"}]"#,
        personalities_html_lis: r#"<li data-p="keep">剛毅</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
        ..Default::default()
    });

    let sheet = load_character_sheet(html).unwrap();
    assert!(!sheet.is_section_editable(SectionName::Skills));
    // ADR 0016: Personalities MUST remain editable even when skills is read-only!
    assert!(sheet.is_section_editable(SectionName::Personalities));

    let kw1 = PersonalityKeywordRecord {
        id: 1,
        name: "剛毅".to_owned(),
        keyword_type: "力".to_owned(),
        karma: "美徳".to_owned(),
    };
    let kw2 = PersonalityKeywordRecord {
        id: 2,
        name: "探究".to_owned(),
        keyword_type: "知恵".to_owned(),
        karma: "中庸".to_owned(),
    };

    // Duplicate ID rejected
    let mut dup_draft = CharacterSheetDraft::new();
    assert!(
        dup_draft
            .set_personalities(&sheet, vec![kw1.clone(), kw1.clone()])
            .is_err()
    );

    // Append kw2 while preserving kw1's exact bytes (including `"custom":"stay"` and `data-p="keep"`)!
    let mut draft = CharacterSheetDraft::new();
    draft
        .set_personalities(&sheet, vec![kw1.clone(), kw2.clone()])
        .unwrap();
    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out = std::str::from_utf8(rendered.bytes()).unwrap();
    assert!(out.contains(r#""custom":"stay""#));
    assert!(out.contains(r#"<li data-p="keep">剛毅</li><li>探究</li>"#));
    assert_eq!(rendered.reloaded().personalities().len(), 2);
    // Read-only skills stayed untouched and read-only
    assert!(!rendered.reloaded().is_section_editable(SectionName::Skills));

    // Remove trailing kw2 -> returns slot 2 to `&nbsp;`
    let mut rem_draft = CharacterSheetDraft::new();
    rem_draft
        .set_personalities(rendered.reloaded(), vec![kw1])
        .unwrap();
    let r2 = render_and_verify(rendered.reloaded(), &rem_draft).unwrap();
    assert_eq!(r2.reloaded().personalities().len(), 1);
    assert!(
        std::str::from_utf8(r2.bytes())
            .unwrap()
            .contains(r#"<li data-p="keep">剛毅</li><li>&nbsp;</li>"#)
    );
}
