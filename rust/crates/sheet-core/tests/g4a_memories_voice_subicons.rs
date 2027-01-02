// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G4a unit tests for `sheet-core` memory placeholder filling and `add_sub_icon`
//! (`AUD-112` draft invariance on rejected/no-op calls).

use sheet_core::{
    CharacterSheetDraft, CoreError, DEFAULT_MINIMAL_WEBP_ICON, MAX_ADDITIONAL_ICONS, MAX_MEMORIES,
    NewSheetInputs, SectionName, SubIconInfo, create_blank_sheet_html, load_character_sheet,
    render_and_verify,
};

const SAMPLE_WEBP_URI: &str =
    "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";

fn blank_sheet(memories_readonly: bool, sub_icons_readonly: bool) -> sheet_core::CharacterSheet {
    let raw = create_blank_sheet_html(
        DEFAULT_MINIMAL_WEBP_ICON,
        &NewSheetInputs {
            character_id: "g4a-core".to_owned(),
            exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
        },
    )
    .expect("blank sheet");
    let mut s = String::from_utf8(raw).expect("utf8");
    if memories_readonly {
        let start = s.find("<ul id=\"memories-value\"").unwrap();
        let close = s[start..].find("</ul>").unwrap() + start;
        s.replace_range(
            start..close + 5,
            "<ul id=\"memories-value\" class=\"item-list grid\"><li>mismatch</li></ul>",
        );
    }
    if sub_icons_readonly {
        s = s.replace(
            "\"memories\": []",
            "\"memories\": [], \"subIcons\": \"bad-not-array\"",
        );
    }
    load_character_sheet(s.into_bytes()).expect("load sheet")
}

#[test]
fn g4a_01_core_fill_placeholder_memories_bounds_and_invariance() {
    let sheet = blank_sheet(false, false);
    assert_eq!(sheet.memories().len(), 0);

    // 1. Fill from 0 -> 15 placeholders.
    let mut draft = CharacterSheetDraft::new();
    let added = draft.fill_placeholder_memories(&sheet).unwrap();
    assert_eq!(added, MAX_MEMORIES);
    assert_eq!(draft.memory_count(&sheet), MAX_MEMORIES);
    assert!(draft.has_changes());
    for i in 0..MAX_MEMORIES {
        let rec = draft.memory_record(&sheet, i).unwrap();
        assert!(rec.is_placeholder);
        assert_eq!(rec.id, "");
    }
    let rendered = render_and_verify(&sheet, &draft).expect("render 15 placeholders");
    assert_eq!(rendered.reloaded().memories().len(), MAX_MEMORIES);
    assert!(
        rendered
            .reloaded()
            .memories()
            .iter()
            .all(|m| m.record.is_placeholder)
    );

    // 2. Filling an already-15-item sheet MUST be a pure no-op (`has_changes() == false`).
    let mut full_draft = CharacterSheetDraft::new();
    assert_eq!(
        full_draft
            .fill_placeholder_memories(rendered.reloaded())
            .unwrap(),
        0
    );
    assert!(!full_draft.has_changes());
    assert_eq!(
        full_draft
            .add_placeholder_memory(rendered.reloaded())
            .unwrap_err(),
        CoreError::InvalidEdit(format!(
            "cannot add memory beyond {MAX_MEMORIES}-item limit"
        ))
    );
    assert!(
        !full_draft.has_changes(),
        "AUD-112: rejected add must not dirty draft"
    );

    // 3. Partial fill (after 2 normal memories -> adds 13 placeholders).
    let mut partial_draft = CharacterSheetDraft::new();
    partial_draft.add_normal_memory(&sheet, "mem-a").unwrap();
    partial_draft.add_normal_memory(&sheet, "mem-b").unwrap();
    assert_eq!(partial_draft.fill_placeholder_memories(&sheet).unwrap(), 13);
    assert_eq!(partial_draft.memory_count(&sheet), MAX_MEMORIES);
    assert!(
        !partial_draft
            .memory_record(&sheet, 0)
            .unwrap()
            .is_placeholder
    );
    assert!(
        !partial_draft
            .memory_record(&sheet, 1)
            .unwrap()
            .is_placeholder
    );
    assert!(
        partial_draft
            .memory_record(&sheet, 2)
            .unwrap()
            .is_placeholder
    );
    let partial_rendered = render_and_verify(&sheet, &partial_draft).expect("render partial fill");
    assert_eq!(partial_rendered.reloaded().memories().len(), MAX_MEMORIES);

    // 4. Existing over-limit sheet (16 items) stays untouched & fill returns Ok(0) no-op.
    let mut over_text = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    let ph = r#",{"id":"","title":"","summary":"","location":"","intent":"","outcome":"","tags":[],"isPlaceholder":true}"#;
    let idx = over_text.find(r#""memories": ["#).unwrap();
    let arr_open = over_text[idx..].find('[').unwrap() + idx;
    let mut depth = 0usize;
    let mut arr_end = None;
    for (off, ch) in over_text[arr_open..].char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    arr_end = Some(arr_open + off);
                    break;
                }
            }
            _ => {}
        }
    }
    over_text.insert_str(arr_end.expect("closing bracket of memories array"), ph);
    let over_sheet = load_character_sheet(over_text.into_bytes()).expect("load 16-item sheet");
    assert_eq!(over_sheet.memories().len(), 16);
    let mut over_draft = CharacterSheetDraft::new();
    assert_eq!(
        over_draft.fill_placeholder_memories(&over_sheet).unwrap(),
        0
    );
    assert!(!over_draft.has_changes());

    // 5. Read-only memories section rejects fill/add without mutating draft.
    let ro_mem = blank_sheet(true, false);
    let mut ro_mem_draft = CharacterSheetDraft::new();
    assert_eq!(
        ro_mem_draft.fill_placeholder_memories(&ro_mem).unwrap_err(),
        CoreError::SectionReadOnly(SectionName::Memories)
    );
    assert_eq!(
        ro_mem_draft.add_placeholder_memory(&ro_mem).unwrap_err(),
        CoreError::SectionReadOnly(SectionName::Memories)
    );
    assert!(!ro_mem_draft.has_changes());

    // 6. `add_sub_icon`: validates bounds, WebP URI, and 20 UTF-16 label BEFORE dirtying draft.
    let mut icon_draft = CharacterSheetDraft::new();
    let bad_uri = SubIconInfo {
        label: "OK".to_owned(),
        data_uri: "https://example.invalid/bad.webp".to_owned(),
    };
    assert!(icon_draft.add_sub_icon(&sheet, bad_uri).is_err());
    assert!(!icon_draft.has_changes());
    let bad_label = SubIconInfo {
        label: "   ".to_owned(),
        data_uri: SAMPLE_WEBP_URI.to_owned(),
    };
    assert!(icon_draft.add_sub_icon(&sheet, bad_label).is_err());
    assert!(!icon_draft.has_changes());
    for i in 0..MAX_ADDITIONAL_ICONS {
        let pos = icon_draft
            .add_sub_icon(
                &sheet,
                SubIconInfo {
                    label: format!("アイコン{i}"),
                    data_uri: SAMPLE_WEBP_URI.to_owned(),
                },
            )
            .unwrap();
        assert_eq!(pos, i);
    }
    assert!(
        icon_draft
            .add_sub_icon(
                &sheet,
                SubIconInfo {
                    label: "9件目".to_owned(),
                    data_uri: SAMPLE_WEBP_URI.to_owned(),
                },
            )
            .is_err()
    );
    let rendered_icons = render_and_verify(&sheet, &icon_draft).expect("render 8 subIcons");
    assert_eq!(
        rendered_icons.reloaded().sub_icons().len(),
        MAX_ADDITIONAL_ICONS
    );

    // 7. Read-only subIcons section rejects add_sub_icon without dirtying draft.
    let ro_sub = blank_sheet(false, true);
    let mut ro_sub_draft = CharacterSheetDraft::new();
    assert_eq!(
        ro_sub_draft
            .add_sub_icon(
                &ro_sub,
                SubIconInfo {
                    label: "OK".to_owned(),
                    data_uri: SAMPLE_WEBP_URI.to_owned(),
                },
            )
            .unwrap_err(),
        CoreError::SectionReadOnly(SectionName::SubIcons)
    );
    assert!(!ro_sub_draft.has_changes());
}
