// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

use sheet_core::{
    CharacterSheetDraft, CoreError, ProfileField, SectionName, Severity, load_character_sheet,
    render_and_verify,
};

fn build_synthetic_s1_html(name_html_override: Option<&str>, extra_data_json: &str) -> Vec<u8> {
    let name_html = name_html_override.unwrap_or("テスト冒険者");
    // Deliberately mix CRLF (\r\n) and LF (\n), include unknown key `nameReading`,
    // and include <br>, <br/>, and <br /> in profile HTML.
    let html = format!(
        "<!DOCTYPE html>\r\n\
         <html lang=\"ja\">\n\
         <head><meta charset=\"UTF-8\"><title>Synthetic Sheet</title></head>\r\n\
         <body>\n\
         <h1 id=\"name-value\">{name_html}</h1>\r\n\
         <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n\
         <section id=\"detail\">\r\n\
           <div class=\"tab-content\" data-tab-key=\"Basic Settings\">一行目<br>二行目<br/>三行目<br />四行目</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧語</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Background\">旅の記録者</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">調査</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Other Traits\">（未入力）</div>\n\
         </section>\r\n\
         <ul id=\"abilities-value\">\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">D</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐久力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">C</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精神力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li></ul><span class=\"parameter-rank\">B</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素早さ</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li></ul><span class=\"parameter-rank\">A</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li></ul><span class=\"parameter-rank\">S</span></li>\n\
         </ul>\r\n\
         <ul id=\"skills-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n\
         <ul id=\"personality-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n\
         <ul id=\"memories-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n\
         <script id=\"character-sheet-data\" type=\"application/json\">\r\n\
         {{\n\
           \"formatVersion\": \"1.0.0\",\r\n\
           \"exportedAt\": \"2026-12-26T00:00:00.000Z\",\n\
           \"data\": {{\r\n\
             \"name\": \"テスト冒険者\",\n\
             \"nameReading\": \"てすとぼうけんしゃ\",\r\n\
             \"profile\": {{\n\
               \"basicSettings\": \"一行目\\n二行目\\r\\n三行目\\n四行目\",\r\n\
               \"appearance\": \"黒髪\",\n\
               \"personality\": \"冷静\",\r\n\
               \"speechStyle\": \"丁寧語\",\n\
               \"background\": \"旅の記録者\",\r\n\
               \"talentsAndRole\": \"調査\",\n\
               \"otherFeatures\": \"\"\r\n\
             }},\n\
             \"status\": {{\r\n\
               \"strength\": \"D\",\n\
               \"endurance\": \"E\",\r\n\
               \"intelligence\": \"C\",\n\
               \"mentalStrength\": \"B\",\r\n\
               \"agility\": \"A\",\n\
               \"luck\": \"S\",\r\n\
               \"charm\": \"E\"\n\
             }},\r\n\
             \"icon\": {{\n\
               \"mime\": \"image/webp\",\r\n\
               \"dataUri\": \"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"\n\
             }},\r\n\
             \"skills\": [],\n\
             \"personalities\": [],\r\n\
             \"memories\": []{extra_data_json}\n\
           }}\r\n\
         }}\n\
         </script>\r\n\
         </body>\n\
         </html>\r\n"
    );
    html.into_bytes()
}

#[test]
fn s1_01_load_synthetic_html_diagnoses_only_mismatched_section() {
    let raw = build_synthetic_s1_html(Some("不一致な名前"), "");
    let sheet = load_character_sheet(raw).expect("synthetic sheet should load");

    assert_eq!(sheet.format_version(), Some("1.0.0"));
    assert!(!sheet.whole_sheet_read_only());

    // Profile is editable despite mixed newlines, <br> variants, and unknown key `nameReading`.
    assert!(sheet.is_section_editable(SectionName::Profile));
    assert_eq!(
        sheet.profile_value(ProfileField::BasicSettings),
        Some("一行目\n二行目\r\n三行目\n四行目")
    );

    // Only `name` is read-only with `json-html-mismatch`.
    let name_diag = sheet.diagnostic_baseline().section(SectionName::Name);
    assert!(!name_diag.editable);
    assert_eq!(name_diag.severity, Severity::Error);
    assert_eq!(name_diag.diagnostic_codes, vec!["json-html-mismatch"]);

    // All other sections remain editable.
    for sec in [
        SectionName::Profile,
        SectionName::Status,
        SectionName::Icon,
        SectionName::Skills,
        SectionName::Personalities,
        SectionName::Memories,
        SectionName::VoiceId,
        SectionName::SubIcons,
    ] {
        let d = sheet.diagnostic_baseline().section(sec);
        assert!(d.editable, "section {} should be editable", sec.as_str());
        assert_eq!(d.severity, Severity::None);
        assert!(d.diagnostic_codes.is_empty());
    }
}

#[test]
fn s1_02_core_local_patch_preserves_unedited_bytes_newlines_unknown_keys_and_readonly_section() {
    let raw = build_synthetic_s1_html(Some("不一致な名前"), "");
    let sheet = load_character_sheet(raw.clone()).expect("load");
    let mut draft = CharacterSheetDraft::new();

    // Unmodified draft returns exact bytes
    let unchanged = render_and_verify(&sheet, &draft).expect("unchanged render");
    assert_eq!(unchanged.bytes(), raw.as_slice());

    // Edit basicSettings to a different byte length with script-unsafe chars and newlines
    let new_val = "新しい設定</script>&<>\"'\n二行目の説明";
    draft
        .set_profile_field(&sheet, ProfileField::BasicSettings, new_val)
        .expect("set profile");
    assert!(draft.has_changes());

    let rendered = render_and_verify(&sheet, &draft).expect("render_and_verify");
    assert_eq!(rendered.report().patch_count, 2);
    assert!(rendered.report().unchanged_segment_count >= 3);

    // Reloaded value matches exact new_val
    assert_eq!(
        rendered
            .reloaded()
            .profile_value(ProfileField::BasicSettings),
        Some(new_val)
    );

    // Output bytes contain script-safe JSON escapes and HTML <br> escapes
    let out_str = std::str::from_utf8(rendered.bytes()).expect("utf8");
    assert!(out_str.contains("\\u003c/script\\u003e\\u0026\\u003c\\u003e\\\"'\\n二行目の説明"));
    assert!(out_str.contains("新しい設定&lt;/script&gt;&amp;&lt;&gt;\"'<br>二行目の説明"));
    // Unknown key `nameReading` and mixed CRLF/LF outside patched spans remain intact
    assert!(out_str.contains("\"nameReading\": \"てすとぼうけんしゃ\",\r\n"));
    assert!(out_str.contains("<!DOCTYPE html>\r\n<html lang=\"ja\">\n"));

    // Read-only `name` section bytes and diagnostics remain identical
    assert_eq!(
        rendered
            .reloaded()
            .diagnostic_baseline()
            .section(SectionName::Name),
        sheet.diagnostic_baseline().section(SectionName::Name)
    );
}

#[test]
fn restoring_baseline_value_clears_dirty_state() {
    let raw = build_synthetic_s1_html(None, "");
    let sheet = load_character_sheet(raw).expect("load");
    let orig = sheet
        .profile_value(ProfileField::BasicSettings)
        .unwrap()
        .to_owned();
    let mut draft = CharacterSheetDraft::new();

    draft
        .set_profile_field(&sheet, ProfileField::BasicSettings, "一時的な変更")
        .expect("set");
    assert!(draft.has_changes());

    draft
        .set_profile_field(&sheet, ProfileField::BasicSettings, orig)
        .expect("restore");
    assert!(!draft.has_changes());
}

#[test]
fn empty_profile_value_renders_placeholder_and_reloads_empty() {
    let raw = build_synthetic_s1_html(None, "");
    let sheet = load_character_sheet(raw).expect("load");
    let mut draft = CharacterSheetDraft::new();

    draft
        .set_profile_field(&sheet, ProfileField::BasicSettings, "")
        .expect("set empty");
    let rendered = render_and_verify(&sheet, &draft).expect("render");
    let out_str = std::str::from_utf8(rendered.bytes()).expect("utf8");
    assert!(out_str.contains("data-tab-key=\"Basic Settings\">（未入力）</div>"));
    assert!(out_str.contains("\"basicSettings\": \"\""));
    assert_eq!(
        rendered
            .reloaded()
            .profile_value(ProfileField::BasicSettings),
        Some("")
    );
}

#[test]
fn adr0016_duplicate_json_key_in_profile_makes_only_profile_readonly() {
    let raw = build_synthetic_s1_html(None, "");
    let dup_str = std::str::from_utf8(&raw).unwrap().replace(
        "\"appearance\": \"黒髪\",",
        "\"appearance\": \"黒髪\",\n               \"appearance\": \"黒髪\",",
    );
    let sheet = load_character_sheet(dup_str.into_bytes()).expect("load");
    assert!(!sheet.whole_sheet_read_only());

    let profile_diag = sheet.diagnostic_baseline().section(SectionName::Profile);
    assert!(!profile_diag.editable);
    assert_eq!(profile_diag.diagnostic_codes, vec!["duplicate-key"]);

    // Other sections remain editable
    assert!(sheet.is_section_editable(SectionName::Status));
    assert!(sheet.is_section_editable(SectionName::Name));

    let mut draft = CharacterSheetDraft::new();
    let err = draft
        .set_profile_field(&sheet, ProfileField::BasicSettings, "変更")
        .unwrap_err();
    assert_eq!(err, CoreError::SectionReadOnly(SectionName::Profile));
}

#[test]
fn unsupported_format_version_makes_whole_sheet_readonly() {
    let raw = build_synthetic_s1_html(None, "");
    let v2 = std::str::from_utf8(&raw).unwrap().replace(
        "\"formatVersion\": \"1.0.0\"",
        "\"formatVersion\": \"2.0.0\"",
    );
    let sheet = load_character_sheet(v2.into_bytes()).expect("load");
    assert!(sheet.whole_sheet_read_only());
    for sec in SectionName::ALL {
        let d = sheet.diagnostic_baseline().section(sec);
        assert!(!d.editable);
        assert_eq!(d.diagnostic_codes, vec!["unknown-format-version"]);
    }
}
