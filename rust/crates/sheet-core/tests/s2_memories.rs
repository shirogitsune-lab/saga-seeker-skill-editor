// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 tests for Memories local patching, 0..15 limits, 6↔7 display boundary,
//! placeholder conversion, and PIPE/JSON tag encoding preservation (S2-08).

mod common;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, MAX_MEMORIES, MemoryField, MemoryTagEncoding, SectionName,
    load_character_sheet, render_and_verify,
};

fn build_eight_memory_sheet() -> Vec<u8> {
    let mut json_objs = Vec::new();
    let mut html_lis = Vec::new();

    // 0: normal with PIPE tags + unknown JSON field + unknown HTML attr
    json_objs.push(
        r#"{"id":"mem-0","title":"旅立ち","summary":"要約0","location":"港","intent":"出航","outcome":"成功","tags":["序章","港"],"isPlaceholder":false,"customMemo":42}"#.to_owned(),
    );
    html_lis.push(
        r#"<li data-keep="yes" data-memory-id="mem-0" data-memory-title="旅立ち" data-memory-summary="要約0" data-memory-location="港" data-memory-intent="出航" data-memory-outcome="成功" data-memory-tags="序章|港">旅立ち</li>"#.to_owned(),
    );

    // 1: normal with JSON tags
    json_objs.push(
        r#"{"id":"mem-1","title":"約束","summary":"要約1","location":"広場","intent":"誓う","outcome":"成立","tags":["誓い"],"isPlaceholder":false}"#.to_owned(),
    );
    html_lis.push(
        r#"<li data-memory-id="mem-1" data-memory-title="約束" data-memory-summary="要約1" data-memory-location="広場" data-memory-intent="誓う" data-memory-outcome="成立" data-memory-tags="[&quot;誓い&quot;]">約束</li>"#.to_owned(),
    );

    // 2: placeholder
    json_objs.push(
        r#"{"id":"","title":"","summary":"","location":"","intent":"","outcome":"","tags":[],"isPlaceholder":true}"#.to_owned(),
    );
    html_lis.push("<li>&nbsp;</li>".to_owned());

    // 3..7: normal memories (6 and 7 are JSON-only beyond the 6 HTML display slots)
    for idx in 3..8 {
        json_objs.push(format!(
            r#"{{"id":"mem-{idx}","title":"記憶{idx}","summary":"要約{idx}","location":"場所{idx}","intent":"意図{idx}","outcome":"結果{idx}","tags":["tag{idx}"],"isPlaceholder":false}}"#
        ));
        if idx < 6 {
            html_lis.push(format!(
                r#"<li data-memory-id="mem-{idx}" data-memory-title="記憶{idx}" data-memory-summary="要約{idx}" data-memory-location="場所{idx}" data-memory-intent="意図{idx}" data-memory-outcome="結果{idx}" data-memory-tags="[&quot;tag{idx}&quot;]">記憶{idx}</li>"#
            ));
        }
    }

    let memories_json = format!("[{}]", json_objs.join(", "));
    let memories_html = html_lis.join("");
    build_synthetic_sheet(&SyntheticSheetOptions {
        memories_json: &memories_json,
        memories_html_lis: &memories_html,
        ..Default::default()
    })
}

#[test]
fn s2_08_memories_display_boundary_limits_and_tags() {
    let raw = build_eight_memory_sheet();
    let sheet = load_character_sheet(raw).expect("load 8-memory sheet");
    assert!(sheet.is_section_editable(SectionName::Memories));
    assert_eq!(sheet.memories().len(), 8);
    assert_eq!(
        sheet.memories()[0].tag_encoding,
        Some(MemoryTagEncoding::Pipe)
    );
    assert_eq!(
        sheet.memories()[1].tag_encoding,
        Some(MemoryTagEncoding::Json)
    );
    assert!(sheet.memories()[2].record.is_placeholder);
    assert!(sheet.memories()[5].html_li_span.is_some());
    assert!(sheet.memories()[6].html_li_span.is_none());

    // 1. Editing a placeholder directly must be rejected.
    let mut bad = CharacterSheetDraft::new();
    assert!(matches!(
        bad.set_memory_field(&sheet, 2, MemoryField::Title, "NG"),
        Err(CoreError::InvalidEdit(_))
    ));
    assert!(matches!(
        bad.set_memory_tags(&sheet, 2, vec!["NG".to_owned()]),
        Err(CoreError::InvalidEdit(_))
    ));

    // 2. In-place edit on slot 0 (PIPE tags) and slot 6 (JSON-only) preserves unknown JSON/attr and PIPE encoding.
    let mut draft = CharacterSheetDraft::new();
    draft
        .set_memory_field(&sheet, 0, MemoryField::Title, "新たな旅立ち & <港>")
        .expect("edit slot 0 title");
    draft
        .set_memory_tags(&sheet, 0, vec!["序章".to_owned(), "出航".to_owned()])
        .expect("edit slot 0 pipe tags");
    draft
        .set_memory_field(&sheet, 6, MemoryField::Summary, "JSON専用要約</script>")
        .expect("edit json-only slot 6");

    let rendered = render_and_verify(&sheet, &draft).expect("render in-place memory edits");
    let text = String::from_utf8(rendered.bytes().to_vec()).expect("utf8");
    assert!(text.contains("\"customMemo\":42"));
    assert!(text.contains("data-keep=\"yes\""));
    assert!(text.contains("data-memory-tags=\"序章|出航\""));
    assert!(!text.contains("</script>\""));
    assert_eq!(
        rendered.reloaded().memories()[0].tag_encoding,
        Some(MemoryTagEncoding::Pipe)
    );
    assert_eq!(
        rendered.reloaded().memories()[0].record.title,
        "新たな旅立ち & <港>"
    );
    assert_eq!(
        rendered.reloaded().memories()[6].record.summary,
        "JSON専用要約</script>"
    );

    // 3. Move memory across the 6↔7 display boundary (index 6 -> index 1).
    let sheet2 = rendered.reloaded().clone();
    let mut draft2 = CharacterSheetDraft::new();
    draft2
        .move_memory(&sheet2, 6, 1)
        .expect("promote index 6 to index 1");
    let rendered2 = render_and_verify(&sheet2, &draft2).expect("render boundary move");
    let reloaded2 = rendered2.reloaded();
    assert_eq!(reloaded2.memories()[0].record.id, "mem-0");
    assert_eq!(reloaded2.memories()[1].record.id, "mem-6");
    assert_eq!(reloaded2.memories()[2].record.id, "mem-1");
    // Original slot 5 (mem-5) was demoted to index 6 (JSON-only).
    assert_eq!(reloaded2.memories()[6].record.id, "mem-5");
    assert!(reloaded2.memories()[6].html_li_span.is_none());
    // Promoted mem-6 now has an HTML li with canonical JSON tags.
    assert!(reloaded2.memories()[1].html_li_span.is_some());
    let text2 = String::from_utf8(rendered2.bytes().to_vec()).expect("utf8");
    assert!(text2.contains("data-keep=\"yes\""));

    // 4. Placeholder conversion, add up to MAX_MEMORIES (15), reject 16th, and remove down to 1 placeholder.
    let mut draft3 = CharacterSheetDraft::new();
    assert!(reloaded2.memories()[3].record.is_placeholder);
    draft3
        .convert_placeholder_to_normal(reloaded2, 3, "mem-converted")
        .expect("convert placeholder");
    draft3
        .set_memory_field(reloaded2, 3, MemoryField::Title, "変換済み記憶")
        .expect("set converted title");

    for n in 8..MAX_MEMORIES {
        let pos = draft3
            .add_normal_memory(reloaded2, format!("mem-new-{n}"))
            .expect("add up to 15");
        draft3
            .set_memory_field(reloaded2, pos, MemoryField::Title, format!("追加{n}"))
            .expect("set added title");
    }
    assert_eq!(draft3.memory_count(reloaded2), MAX_MEMORIES);
    assert!(matches!(
        draft3.add_normal_memory(reloaded2, "mem-over-15"),
        Err(CoreError::InvalidEdit(_))
    ));

    let rendered3 = render_and_verify(reloaded2, &draft3).expect("render 15 memories");
    assert_eq!(rendered3.reloaded().memories().len(), MAX_MEMORIES);
    assert!(!rendered3.reloaded().memories()[3].record.is_placeholder);
    assert_eq!(
        rendered3.reloaded().memories()[3].record.title,
        "変換済み記憶"
    );

    let sheet4 = rendered3.reloaded().clone();
    let mut draft4 = CharacterSheetDraft::new();
    draft4
        .replace_memory_with_placeholder(&sheet4, 0)
        .expect("replace with placeholder");
    for _ in 1..MAX_MEMORIES {
        draft4.remove_memory(&sheet4, 1).expect("remove tail");
    }
    let rendered4 = render_and_verify(&sheet4, &draft4).expect("render single placeholder");
    assert_eq!(rendered4.reloaded().memories().len(), 1);
    assert!(rendered4.reloaded().memories()[0].record.is_placeholder);
    let text4 = String::from_utf8(rendered4.bytes().to_vec()).expect("utf8");
    assert_eq!(text4.matches("<li>&nbsp;</li>").count(), 18); // 6 skills + 6 personalities + 6 memories
}
