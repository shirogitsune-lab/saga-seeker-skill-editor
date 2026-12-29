// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G3a / AUD-106 acceptance and negative tests for variable-count `CharacterSheetDraft`
//! skill editing (default catalog apply, empty/vacant add, contiguous multi-add, middle/tail
//! delete, variable reorder, protected default replacement, ID repair consent, and byte safety).

mod common;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, DefaultSkillRecord, SectionName, SkillKind,
    bundled_default_skill_catalog, load_character_sheet, render_and_verify,
};

fn sample_default(id: &str) -> DefaultSkillRecord {
    bundled_default_skill_catalog()
        .expect("bundled default skill catalog must load")
        .get_by_id(id)
        .expect("bundled default skill must exist")
        .clone()
}

#[test]
fn g3a_01_default_catalog_apply_and_exact_validation() {
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: concat!(
            "[",
            r#"{"id":"sk1","name":"元オリジナル","description":"元説明","type":"","key":"","extraOrig":"keep-orig"},"#,
            r#"{"id":"","name":"","description":"","type":"","key":"__ce2_empty_slot__"},"#,
            r#"{"id":"","name":"要修復","description":"修復前","type":"","key":""}"#,
            "]"
        ),
        skills_html_lis: concat!(
            r#"<li data-extra="keep-li-0" data-skill-id="sk1" data-skill-name="元オリジナル" data-skill-type="" data-skill-description="元説明">元オリジナル</li>"#,
            r#"<li>&nbsp;</li>"#,
            r#"<li data-extra="keep-li-2" data-skill-id="" data-skill-name="要修復" data-skill-type="" data-skill-description="修復前">要修復</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        ..Default::default()
    });

    let sheet = load_character_sheet(html.clone()).unwrap();
    assert!(sheet.is_section_editable(SectionName::Skills));
    assert_eq!(sheet.skills().len(), 3);
    assert_eq!(sheet.vacant_skill_slot_count(), 2);

    // Apply default onto Original (0), attr-free EmptySlot (1), OriginalNeedsIdRepair (2),
    // and contiguous vacant slot (3).
    let mut draft = CharacterSheetDraft::new();
    draft.apply_default_skill(&sheet, 0, def1.clone()).unwrap();
    draft.apply_default_skill(&sheet, 1, def2.clone()).unwrap();
    draft.apply_default_skill(&sheet, 2, def1.clone()).unwrap();
    draft.apply_default_skill(&sheet, 3, def2.clone()).unwrap();
    assert_eq!(draft.skill_len(&sheet), 4);
    assert_eq!(
        draft.effective_skill_kind(&sheet, 0),
        Some(SkillKind::Default)
    );
    assert_eq!(draft.effective_skill_id(&sheet, 3), Some(def2.id.as_str()));
    assert_eq!(
        draft.effective_skill_type(&sheet, 3),
        Some(def2.skill_type.as_str())
    );
    assert_eq!(
        draft.effective_skill_key(&sheet, 3),
        Some(def2.key.as_str())
    );

    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out = std::str::from_utf8(rendered.bytes()).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(reloaded.skills().len(), 4);
    assert_eq!(reloaded.vacant_skill_slot_count(), 1);
    for (idx, expected) in [(0, &def1), (1, &def2), (2, &def1), (3, &def2)] {
        let s = &reloaded.skills()[idx];
        assert_eq!(s.classification.kind, SkillKind::Default);
        assert_eq!(s.id.as_deref(), Some(expected.id.as_str()));
        assert_eq!(s.name.as_deref(), Some(expected.name.as_str()));
        assert_eq!(
            s.description.as_deref(),
            Some(expected.description.as_str())
        );
        assert_eq!(s.skill_type.as_deref(), Some(expected.skill_type.as_str()));
        assert_eq!(s.key.as_deref(), Some(expected.key.as_str()));
    }
    // Existing non-empty <li> preserves unknown attrs; attr-free EmptySlot/vacant writes canonical <li>.
    assert!(out.contains(r#"data-extra="keep-li-0""#));
    assert!(out.contains(r#"data-extra="keep-li-2""#));
    assert!(out.contains(&format!(
        r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
        def2.id, def2.name, def2.skill_type, def2.description, def2.name
    )));

    // Applying a default onto a Default slot works (default-to-default).
    let mut d2 = CharacterSheetDraft::new();
    d2.apply_default_skill(reloaded, 0, def2.clone()).unwrap();
    let r2 = render_and_verify(reloaded, &d2).unwrap();
    assert_eq!(
        r2.reloaded().skills()[0].id.as_deref(),
        Some(def2.id.as_str())
    );

    // Applying the exact same default as baseline produces a no-op (no changes).
    let mut noop = CharacterSheetDraft::new();
    noop.apply_default_skill(r2.reloaded(), 0, def2).unwrap();
    assert!(!noop.has_changes());
}

#[test]
fn g3a_02_empty_slot_vacant_append_and_contiguous_multi_add() {
    let def1 = sample_default("1");
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: concat!(
            "[",
            r#"{"id":"sk1","name":"既存1","description":"説明1","type":"","key":""},"#,
            r#"{"id":"keep-empty-id","name":"","description":"","type":"","key":""},"#,
            r#"{"id":"","name":"","description":"","type":"","key":"__ce2_empty_slot__"}"#,
            "]"
        ),
        skills_html_lis: concat!(
            r#"<li data-keep="orig" data-skill-id="sk1" data-skill-name="既存1" data-skill-type="" data-skill-description="説明1">既存1</li>"#,
            r#"<li data-keep="empty-with-attr" data-skill-id="keep-empty-id" data-skill-name="" data-skill-type="" data-skill-description=""></li>"#,
            r#"<li>&nbsp;</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        ..Default::default()
    });

    let sheet = load_character_sheet(html).unwrap();
    assert_eq!(sheet.skills().len(), 3);
    assert_eq!(sheet.vacant_skill_slot_count(), 3);

    let mut draft = CharacterSheetDraft::new();
    // Empty slot with valid non-duplicate ID reuses `keep-empty-id`.
    draft
        .edit_empty_skill(&sheet, 1, "空枠1", "空枠から作成")
        .unwrap();
    // Attr-free empty slot without ID allocates `sk2`.
    draft
        .edit_empty_skill(&sheet, 2, "空枠2", "自動採番")
        .unwrap();
    // Multiple contiguous vacant additions allocate `sk3`, `sk4`, and default at slot 5.
    draft
        .add_vacant_original_skill(&sheet, 3, "新規A", "未使用枠3")
        .unwrap();
    draft
        .add_vacant_original_skill(&sheet, 4, "新規B", "未使用枠4")
        .unwrap();
    draft.apply_default_skill(&sheet, 5, def1.clone()).unwrap();

    // Repeated pre-save edit on a newly added vacant original reuses `sk3`.
    draft
        .edit_original_skill(&sheet, 3, "新規A改", "未使用枠3改", false)
        .unwrap();
    assert_eq!(draft.effective_skill_id(&sheet, 3), Some("sk3"));
    assert_eq!(draft.effective_skill_id(&sheet, 4), Some("sk4"));
    assert_eq!(draft.skill_len(&sheet), 6);

    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out = std::str::from_utf8(rendered.bytes()).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(reloaded.skills().len(), 6);
    assert_eq!(reloaded.vacant_skill_slot_count(), 0);
    assert_eq!(reloaded.skills()[1].id.as_deref(), Some("keep-empty-id"));
    assert_eq!(reloaded.skills()[2].id.as_deref(), Some("sk2"));
    assert_eq!(reloaded.skills()[3].id.as_deref(), Some("sk3"));
    assert_eq!(reloaded.skills()[3].name.as_deref(), Some("新規A改"));
    assert_eq!(reloaded.skills()[4].id.as_deref(), Some("sk4"));
    assert_eq!(reloaded.skills()[5].id.as_deref(), Some(def1.id.as_str()));
    assert!(out.contains(r#"data-keep="orig""#));
    assert!(out.contains(r#"data-keep="empty-with-attr""#));
}

#[test]
fn g3a_03_middle_and_tail_deletion_and_variable_reorder() {
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: concat!(
            "[",
            r#"{"id":"sk1","name":"技1","description":"説明1","type":"","key":"","extra1":"v1"},"#,
            r#"{"id":"sk2","name":"技2","description":"説明2","type":"","key":"","extra2":"v2"},"#,
            r#"{"id":"sk3","name":"","description":"未知","type":"","key":"","extra3":"v3"},"#,
            r#"{"id":"sk4","name":"技4","description":"説明4","type":"","key":"","extra4":"v4"}"#,
            "]"
        ),
        skills_html_lis: concat!(
            r#"<li data-u="1" data-skill-id="sk1" data-skill-name="技1" data-skill-type="" data-skill-description="説明1">技1</li>"#,
            r#"<li data-u="2" data-skill-id="sk2" data-skill-name="技2" data-skill-type="" data-skill-description="説明2">技2</li>"#,
            r#"<li data-u="3" data-skill-id="sk3" data-skill-name="" data-skill-type="" data-skill-description="未知"></li>"#,
            r#"<li data-u="4" data-skill-id="sk4" data-skill-name="技4" data-skill-type="" data-skill-description="説明4">技4</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        ..Default::default()
    });

    let sheet = load_character_sheet(html).unwrap();
    assert_eq!(sheet.skills()[2].classification.kind, SkillKind::Unknown);

    let mut draft = CharacterSheetDraft::new();
    // Append new skill at slot 4 -> len=5.
    draft
        .add_vacant_original_skill(&sheet, 4, "新規5", "説明5")
        .unwrap();
    // Middle delete slot 1 -> explicit empty skill (`__ce2_empty_slot__`).
    draft.delete_skill(&sheet, 1).unwrap();
    assert_eq!(draft.skill_len(&sheet), 5);
    assert_eq!(
        draft.effective_skill_kind(&sheet, 1),
        Some(SkillKind::EmptySlot)
    );
    assert_eq!(
        draft.effective_skill_key(&sheet, 1),
        Some("__ce2_empty_slot__")
    );
    // Tail delete slot 4 -> removes the newly added tail item (len=4).
    draft.delete_skill(&sheet, 4).unwrap();
    assert_eq!(draft.skill_len(&sheet), 4);
    // Tail delete slot 3 (`sk4`) -> len=3, slot 3 becomes vacant <li>&nbsp;</li>.
    draft.delete_skill(&sheet, 3).unwrap();
    assert_eq!(draft.skill_len(&sheet), 3);
    // Append a new skill at slot 3 -> len=4, then reorder [2, 0, 3, 1].
    draft
        .add_vacant_original_skill(&sheet, 3, "追加X", "再並替用")
        .unwrap();
    draft.reorder_skills(&sheet, vec![2, 0, 3, 1]).unwrap();
    assert_eq!(draft.skill_source_index(&sheet, 0), Some(2));
    assert_eq!(draft.skill_source_index(&sheet, 1), Some(0));
    assert_eq!(draft.skill_source_index(&sheet, 2), None);
    assert_eq!(draft.skill_source_index(&sheet, 3), Some(1));

    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let out = std::str::from_utf8(rendered.bytes()).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(reloaded.skills().len(), 4);
    assert_eq!(reloaded.vacant_skill_slot_count(), 2);
    // Moved unedited Unknown item preserves exact JSON unknown key and HTML unknown attr.
    assert_eq!(reloaded.skills()[0].classification.kind, SkillKind::Unknown);
    assert_eq!(reloaded.skills()[0].id.as_deref(), Some("sk3"));
    assert!(out.contains(r#""extra3":"v3""#));
    assert!(out.contains(r#"data-u="3""#));
    // Moved unedited Original item preserves exact JSON unknown key and HTML unknown attr.
    assert_eq!(reloaded.skills()[1].id.as_deref(), Some("sk1"));
    assert!(out.contains(r#""extra1":"v1""#));
    assert!(out.contains(r#"data-u="1""#));
    // Newly added item is at pos 2.
    assert_eq!(reloaded.skills()[2].name.as_deref(), Some("追加X"));
    // Middle-deleted item is at pos 3 as explicit empty skill with <li>&nbsp;</li>.
    assert_eq!(
        reloaded.skills()[3].classification.kind,
        SkillKind::EmptySlot
    );
    assert_eq!(
        reloaded.skills()[3].key.as_deref(),
        Some("__ce2_empty_slot__")
    );
    assert!(out.contains("<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"));
}

#[test]
fn g3a_04_protected_default_replacement_and_id_repair() {
    let def1 = sample_default("1");
    let skills_json = format!(
        concat!(
            "[",
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},"#,
            r#"{{"id":"ai_custom_7","name":"AI技","description":"保持ID","type":"","key":""}},"#,
            r#"{{"id":"","name":"要修復A","description":"同意あり","type":"","key":""}},"#,
            r#"{{"id":"","name":"要修復B","description":"未編集","type":"","key":""}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let skills_html_lis = format!(
        concat!(
            r#"<li data-d="1" data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li data-ai="7" data-skill-id="ai_custom_7" data-skill-name="AI技" data-skill-type="" data-skill-description="保持ID">AI技</li>"#,
            r#"<li data-r="a" data-skill-id="" data-skill-name="要修復A" data-skill-type="" data-skill-description="同意あり">要修復A</li>"#,
            r#"<li data-r="b" data-skill-id="" data-skill-name="要修復B" data-skill-type="" data-skill-description="未編集">要修復B</li>"#
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: &skills_json,
        skills_html_lis: &skills_html_lis,
        ..Default::default()
    });

    let sheet = load_character_sheet(html).unwrap();
    let mut draft = CharacterSheetDraft::new();
    draft
        .replace_default_skill_with_original(&sheet, 0, "置換オリジナル", "新説明", true, true)
        .unwrap();
    // Repeated edit on the already-replaced slot reuses allocated `sk1`.
    draft
        .edit_original_skill(&sheet, 0, "置換オリジナル改", "新説明改", false)
        .unwrap();
    assert_eq!(draft.effective_skill_id(&sheet, 0), Some("sk1"));

    draft
        .edit_original_skill(&sheet, 2, "修復済みA", "同意済み", true)
        .unwrap();
    assert_eq!(draft.effective_skill_id(&sheet, 2), Some("sk2"));

    let rendered = render_and_verify(&sheet, &draft).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(reloaded.skills()[0].id.as_deref(), Some("sk1"));
    assert_eq!(
        reloaded.skills()[0].name.as_deref(),
        Some("置換オリジナル改")
    );
    assert_eq!(reloaded.skills()[1].id.as_deref(), Some("ai_custom_7"));
    assert_eq!(reloaded.skills()[2].id.as_deref(), Some("sk2"));
    assert_eq!(
        reloaded.skills()[3].classification.kind,
        SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(reloaded.skills()[3].id.as_deref(), Some(""));
}

#[test]
fn g3a_05_negative_and_boundary_rejections() {
    let def1 = sample_default("1");
    let skills_json = format!(
        concat!(
            "[",
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},"#,
            r#"{{"id":"sk1","name":"","description":"未知","type":"","key":""}},"#,
            r#"{{"id":"","name":"要修復","description":"d","type":"","key":""}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let skills_html_lis = format!(
        concat!(
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li data-skill-id="sk1" data-skill-name="" data-skill-type="" data-skill-description="未知"></li>"#,
            r#"<li data-skill-id="" data-skill-name="要修復" data-skill-type="" data-skill-description="d">要修復</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    let html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: &skills_json,
        skills_html_lis: &skills_html_lis,
        ..Default::default()
    });
    let sheet = load_character_sheet(html).unwrap();

    let mut draft = CharacterSheetDraft::new();
    draft
        .add_vacant_original_skill(&sheet, 3, "事前追加", "変化しないこと")
        .unwrap();
    let before = draft.clone();

    // 1. Out-of-range vacant slot
    assert!(matches!(
        draft.add_vacant_original_skill(&sheet, 5, "範囲外", "d"),
        Err(CoreError::InvalidEdit(_))
    ));
    assert_eq!(draft, before);

    // 2. Gap vacant slot (len is 4, trying slot 4+1=5? Test on fresh draft where len=3, slot=4)
    let mut gap_draft = CharacterSheetDraft::new();
    assert!(matches!(
        gap_draft.add_vacant_original_skill(&sheet, 4, "飛び枠", "d"),
        Err(CoreError::InvalidEdit(_))
    ));
    assert!(!gap_draft.has_changes());

    // 3. Exceed capacity after filling all vacant slots
    let mut full_draft = draft.clone();
    full_draft
        .add_vacant_original_skill(&sheet, 4, "最後", "d")
        .unwrap();
    let full_before = full_draft.clone();
    assert!(matches!(
        full_draft.add_vacant_original_skill(&sheet, 5, "超過", "d"),
        Err(CoreError::InvalidEdit(_))
    ));
    assert_eq!(full_draft, full_before);

    // 4. Unknown edit / delete / default-apply / replace rejected
    assert!(
        draft
            .edit_original_skill(&sheet, 1, "改", "d", true)
            .is_err()
    );
    assert!(draft.delete_skill(&sheet, 1).is_err());
    assert!(draft.apply_default_skill(&sheet, 1, def1.clone()).is_err());
    assert!(
        draft
            .replace_default_skill_with_original(&sheet, 1, "改", "d", true, true)
            .is_err()
    );
    assert_eq!(draft, before);

    // 5. Invalid reorder permutation (wrong length / out-of-range)
    assert!(draft.reorder_skills(&sheet, vec![0, 1, 2]).is_err());
    assert!(draft.reorder_skills(&sheet, vec![0, 1, 2, 9]).is_err());
    assert_eq!(draft, before);

    // 6. Duplicate index in reorder permutation
    assert!(draft.reorder_skills(&sheet, vec![0, 0, 1, 2]).is_err());
    assert_eq!(draft, before);

    // 7. Protected default replacement missing confirmation
    for (c1, c2) in [(false, false), (true, false), (false, true)] {
        assert!(matches!(
            draft.replace_default_skill_with_original(&sheet, 0, "置換", "d", c1, c2),
            Err(CoreError::ConsentRequired(_))
        ));
    }
    assert_eq!(draft, before);

    // 8. ID repair without consent
    assert!(matches!(
        draft.edit_original_skill(&sheet, 2, "修復", "d", false),
        Err(CoreError::ConsentRequired(_))
    ));
    assert_eq!(draft, before);

    // 9. Invalid catalog record
    let mut bad_cat = def1.clone();
    bad_cat.key = "tampered_key".to_owned();
    assert!(matches!(
        draft.apply_default_skill(&sheet, 0, bad_cat),
        Err(CoreError::InvalidEdit(_))
    ));
    assert_eq!(draft, before);

    // Empty name guard for original/empty/vacant/replace
    assert!(
        draft
            .edit_original_skill(&sheet, 3, "", "non-empty", false)
            .is_err()
    );
    assert!(draft.add_vacant_original_skill(&sheet, 4, "", "d").is_err());
    assert!(
        draft
            .replace_default_skill_with_original(&sheet, 0, "", "d", true, true)
            .is_err()
    );
    assert_eq!(draft, before);

    // 10 & 11. Broken JSON/HTML correspondence (read-only skills section) & whole-sheet read-only
    let ro_html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: r#"[{"id":"sk1","name":"壊れ","description":"不一致","type":"","key":""}]"#,
        skills_html_lis: r#"<li>&nbsp;</li>"#,
        ..Default::default()
    });
    let ro_sheet = load_character_sheet(ro_html).unwrap();
    assert!(!ro_sheet.is_section_editable(SectionName::Skills));
    let mut ro_draft = CharacterSheetDraft::new();
    assert!(matches!(
        ro_draft.edit_original_skill(&ro_sheet, 0, "x", "y", false),
        Err(CoreError::SectionReadOnly(SectionName::Skills))
    ));
    assert!(matches!(
        ro_draft.apply_default_skill(&ro_sheet, 0, def1),
        Err(CoreError::SectionReadOnly(SectionName::Skills))
    ));
    assert!(matches!(
        ro_draft.delete_skill(&ro_sheet, 0),
        Err(CoreError::SectionReadOnly(SectionName::Skills))
    ));
    assert!(matches!(
        ro_draft.reorder_skills(&ro_sheet, vec![0]),
        Err(CoreError::SectionReadOnly(SectionName::Skills))
    ));
    assert!(!ro_draft.has_changes());

    // 12. Special characters round-trip safely
    let tricky_name = r#"</script><img src=x onerror=alert(1)>&"'「技」"#;
    let tricky_desc = "1行目\r\n2行目 <script>&\"'\n日本語";
    let mut sc_draft = CharacterSheetDraft::new();
    sc_draft
        .add_vacant_original_skill(&sheet, 3, tricky_name, tricky_desc)
        .unwrap();
    let sc_rendered = render_and_verify(&sheet, &sc_draft).unwrap();
    let sc_out = std::str::from_utf8(sc_rendered.bytes()).unwrap();
    assert!(
        !sc_out.contains("</script><img"),
        "raw </script> must be escaped inside script JSON"
    );
    let sc_skill = &sc_rendered.reloaded().skills()[3];
    assert_eq!(sc_skill.name.as_deref(), Some(tricky_name));
    assert_eq!(sc_skill.description.as_deref(), Some(tricky_desc));
}

#[test]
fn aud_111_unedited_vacant_li_byte_preservation() {
    let def1 = sample_default("1");
    let skills_json = format!(
        concat!(
            "[",
            r#"{{"id":"sk1","name":"既存1","description":"説明1","type":"","key":"","extra1":"keep1"}},"#,
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},"#,
            r#"{{"id":"sk2","name":"既存2","description":"説明2","type":"","key":"","extra2":"keep2"}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let skills_html_lis = format!(
        concat!(
            r#"<li data-u="1" data-skill-id="sk1" data-skill-name="既存1" data-skill-type="" data-skill-description="説明1">既存1</li>"#,
            r#"<li data-d="1" data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li data-u="2" data-skill-id="sk2" data-skill-name="既存2" data-skill-type="" data-skill-description="説明2">既存2</li>"#,
            "<li></li>",
            "<li> </li>",
            "<li>&nbsp;</li>",
            "<li>\u{00A0}</li>",
            "<li>\t\r\n</li>"
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    let orig_html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: &skills_json,
        skills_html_lis: &skills_html_lis,
        ..Default::default()
    });
    let sheet = load_character_sheet(orig_html.clone()).unwrap();
    assert_eq!(sheet.skills().len(), 3);
    assert_eq!(sheet.vacant_skill_slot_count(), 5);

    // (a) Add 1 skill -> occupies slot 3 (`<li></li>`); slots 4..8 MUST keep exact bytes!
    let mut d1 = CharacterSheetDraft::new();
    d1.add_vacant_original_skill(&sheet, 3, "追加1", "d1")
        .unwrap();
    let r1 = render_and_verify(&sheet, &d1).unwrap();
    let out1 = std::str::from_utf8(r1.bytes()).unwrap();
    assert!(
        out1.contains("<li> </li><li>&nbsp;</li><li>\u{00A0}</li><li>\t\r\n</li>"),
        "AUD-111: untouched vacant <li> bytes must remain preserved after 1 add; got: {out1}"
    );
    assert!(out1.contains(r#""extra1":"keep1""#));
    assert!(out1.contains(r#""extra2":"keep2""#));
    assert!(out1.contains(r#"data-u="1""#));
    assert!(out1.contains(r#"data-u="2""#));

    // (b) Add 2 skills -> occupies slots 3 & 4; slots 5..8 MUST keep exact bytes!
    let mut d2 = CharacterSheetDraft::new();
    d2.add_vacant_original_skill(&sheet, 3, "追加1", "d1")
        .unwrap();
    d2.add_vacant_original_skill(&sheet, 4, "追加2", "d2")
        .unwrap();
    let r2 = render_and_verify(&sheet, &d2).unwrap();
    let out2 = std::str::from_utf8(r2.bytes()).unwrap();
    assert!(
        out2.contains("<li>&nbsp;</li><li>\u{00A0}</li><li>\t\r\n</li>"),
        "AUD-111: untouched vacant <li> bytes must remain preserved after multi add"
    );

    // (c) Tail delete baseline skill 2 -> only slot 2 becomes `<li>&nbsp;</li>`; slots 3..8 verbatim!
    let mut d3 = CharacterSheetDraft::new();
    d3.delete_skill(&sheet, 2).unwrap();
    let r3 = render_and_verify(&sheet, &d3).unwrap();
    let out3 = std::str::from_utf8(r3.bytes()).unwrap();
    assert!(
        out3.contains(
            "<li>&nbsp;</li><li></li><li> </li><li>&nbsp;</li><li>\u{00A0}</li><li>\t\r\n</li>"
        ),
        "AUD-111: tail delete must only reset freed slot 2 and preserve original vacant slots"
    );

    // (d) Middle delete slot 0 -> only slot 0 becomes `<li>&nbsp;</li>`; vacant slots verbatim!
    let mut d4 = CharacterSheetDraft::new();
    d4.delete_skill(&sheet, 0).unwrap();
    let r4 = render_and_verify(&sheet, &d4).unwrap();
    let out4 = std::str::from_utf8(r4.bytes()).unwrap();
    assert!(
        out4.contains("<li></li><li> </li><li>&nbsp;</li><li>\u{00A0}</li><li>\t\r\n</li>"),
        "AUD-111: middle delete must preserve original vacant slots"
    );

    // (e) Reorder + default apply + protected replace preserve untouched vacant slots & unknown attrs!
    let mut d5 = CharacterSheetDraft::new();
    d5.replace_default_skill_with_original(&sheet, 1, "置換", "説明", true, true)
        .unwrap();
    d5.reorder_skills(&sheet, vec![2, 0, 1]).unwrap();
    let r5 = render_and_verify(&sheet, &d5).unwrap();
    let out5 = std::str::from_utf8(r5.bytes()).unwrap();
    assert!(
        out5.contains("<li></li><li> </li><li>&nbsp;</li><li>\u{00A0}</li><li>\t\r\n</li>"),
        "AUD-111: reorder + protected replace must preserve untouched vacant slots"
    );
    assert!(out5.contains(r#"data-d="1""#));
    assert!(out5.contains(r#""extra1":"keep1""#));
    assert!(out5.contains(r#""extra2":"keep2""#));

    // (f) Add vacant skill then tail-delete it back -> 0 byte diff against original HTML!
    let mut d6 = CharacterSheetDraft::new();
    d6.add_vacant_original_skill(&sheet, 3, "一時追加", "すぐ削除")
        .unwrap();
    d6.delete_skill(&sheet, 3).unwrap();
    assert!(!d6.has_changes());
    let r6 = render_and_verify(&sheet, &d6).unwrap();
    assert_eq!(r6.bytes(), orig_html.as_slice());

    // Original buffer untouched
    assert_eq!(sheet.raw_bytes(), orig_html.as_slice());
}

#[test]
fn aud_112_rejected_operations_preserve_draft_invariance() {
    let def1 = sample_default("1");
    let skills_json = format!(
        concat!(
            "[",
            r#"{{"id":"sk1","name":"既存","description":"説明","type":"","key":""}},"#,
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},"#,
            r#"{{"id":"","name":"要修復","description":"修復説明","type":"","key":""}},"#,
            r#"{{"id":"sk2","name":"","description":"未知","type":"","key":""}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let skills_html_lis = format!(
        concat!(
            r#"<li data-skill-id="sk1" data-skill-name="既存" data-skill-type="" data-skill-description="説明">既存</li>"#,
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li data-skill-id="" data-skill-name="要修復" data-skill-type="" data-skill-description="修復説明">要修復</li>"#,
            r#"<li data-skill-id="sk2" data-skill-name="" data-skill-type="" data-skill-description="未知"></li>"#,
            r#"<li>&nbsp;</li>"#
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    let orig_html = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: &skills_json,
        skills_html_lis: &skills_html_lis,
        ..Default::default()
    });
    let sheet = load_character_sheet(orig_html.clone()).unwrap();

    let run_rejections = |d: &mut CharacterSheetDraft, expect_clean: bool| {
        let before = d.clone();
        let before_has_changes = d.has_changes();
        let check = |d: &CharacterSheetDraft, label: &str| {
            assert_eq!(d, &before, "AUD-112 [{label}]: draft mutated on rejection");
            assert_eq!(
                d.has_changes(),
                before_has_changes,
                "AUD-112 [{label}]: has_changes() mutated on rejection"
            );
            if expect_clean {
                assert!(
                    !d.has_changes(),
                    "AUD-112 [{label}]: clean draft became dirty on rejection"
                );
                let out = render_and_verify(&sheet, d).unwrap();
                assert_eq!(out.bytes(), orig_html.as_slice(), "AUD-112 [{label}]");
            }
        };

        let mut bad_cat = def1.clone();
        bad_cat.key = "tampered".to_owned();

        assert!(d.reorder_skills(&sheet, vec![0, 1, 2]).is_err());
        check(d, "reorder-short");
        assert!(d.reorder_skills(&sheet, vec![0, 1, 2, 3, 4]).is_err());
        check(d, "reorder-long");
        assert!(d.reorder_skills(&sheet, vec![0, 0, 1, 2]).is_err());
        check(d, "reorder-dup");
        assert!(d.reorder_skills(&sheet, vec![0, 1, 2, 99]).is_err());
        check(d, "reorder-oob");
        assert!(d.edit_original_skill(&sheet, 3, "改", "d", true).is_err());
        check(d, "edit-unknown");
        assert!(d.edit_original_skill(&sheet, 1, "改", "d", true).is_err());
        check(d, "edit-default");
        assert!(d.edit_empty_skill(&sheet, 0, "改", "d").is_err());
        check(d, "edit-empty-on-orig");
        assert!(
            d.edit_original_skill(&sheet, 2, "修復", "d", false)
                .is_err()
        );
        check(d, "missing-id-repair-consent");
        assert!(
            d.replace_default_skill_with_original(&sheet, 1, "置換", "d", true, false)
                .is_err()
        );
        check(d, "missing-replace-consent");
        assert!(d.apply_default_skill(&sheet, 0, bad_cat).is_err());
        check(d, "tampered-catalog");
        assert!(d.edit_original_skill(&sheet, 0, "", "d", false).is_err());
        check(d, "empty-name-orig");
        assert!(d.add_vacant_original_skill(&sheet, 4, "", "d").is_err());
        check(d, "empty-name-vacant");
        assert!(
            d.replace_default_skill_with_original(&sheet, 1, "", "d", true, true)
                .is_err()
        );
        check(d, "empty-name-replace");
    };

    // Clean draft must stay completely clean (`has_changes() == false`) and unchanged.
    let mut clean = CharacterSheetDraft::new();
    run_rejections(&mut clean, true);
    // Verify ID allocation had zero side effects (first added skill still gets `sk3`).
    clean
        .add_vacant_original_skill(&sheet, 4, "新規", "d")
        .unwrap();
    assert_eq!(clean.effective_skill_id(&sheet, 4), Some("sk3"));

    // Draft with unrelated edit (`set_name`) must preserve that edit untouched.
    let mut dirty = CharacterSheetDraft::new();
    dirty.set_name(&sheet, "保持される名前").unwrap();
    run_rejections(&mut dirty, false);
    assert_eq!(dirty.name_value(&sheet), Some("保持される名前"));
}
