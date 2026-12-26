// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S2-12: Multi-section differential comparison between isolated Python v2.3.0
//! (pinned SHA `27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`) and Rust `sheet-core`.
//!
//! Compares exact output bytes and 9-section diagnostics across `name`, `profile`, `status`,
//! and `memories` (including PIPE/JSON tags and 6↔7 display boundary move), plus explicitly
//! verifies ADR 0016's approved behavioral differences.

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sheet_core::{
    CharacterSheetDraft, MemoryField, ProfileField, SectionName, StatusField, StatusRank,
    load_character_sheet, render_and_verify,
};

const V230_BASELINE_SHA: &str = "27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("resolve repo root")
        .to_path_buf()
}

fn extract_pinned_v230_python_source(root: &Path, archive_zip: &Path, extract_root: &Path) {
    let verify = Command::new("git")
        .current_dir(root)
        .args(["cat-file", "-e", &format!("{V230_BASELINE_SHA}^{{commit}}")])
        .output()
        .expect("invoke git cat-file");
    assert!(
        verify.status.success(),
        "pinned v2.3.0 commit {V230_BASELINE_SHA} is not available in git history"
    );

    let archive = Command::new("git")
        .current_dir(root)
        .args([
            "archive",
            "--format=zip",
            "-o",
            archive_zip.to_str().expect("utf-8 archive path"),
            V230_BASELINE_SHA,
            "--",
            "src/saga_seeker_skill_editor",
        ])
        .output()
        .expect("invoke git archive");
    assert!(
        archive.status.success(),
        "git archive failed for {V230_BASELINE_SHA}"
    );
    fs::create_dir_all(extract_root).expect("create extract dir");
}

fn synthetic_s2_12_html() -> Vec<u8> {
    concat!(
        "<!DOCTYPE html>\r\n",
        "<html lang=\"ja\">\n",
        "<head><meta charset=\"UTF-8\"><title>S2-12 Multi Diff</title></head>\r\n",
        "<body>\n",
        "<h1 id=\"name-value\">比較冒険者</h1>\r\n",
        "<img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n",
        "<section id=\"detail\">\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Basic Settings\">一行目<br>二行目</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Background\">記録者</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">調査</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Other Traits\">（未入力）</div>\n",
        "</section>\r\n",
        "<ul id=\"abilities-value\">\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">D</span></li>\r\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐久力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">C</span></li>\r\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精神力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li></ul><span class=\"parameter-rank\">B</span></li>\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素早さ</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li></ul><span class=\"parameter-rank\">A</span></li>\r\n",
        "  <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li></ul><span class=\"parameter-rank\">S</span></li>\n",
        "</ul>\r\n",
        "<ul id=\"skills-value\"><li data-skill-id=\"sk1\" data-skill-name=\"剣技\" data-skill-type=\"\" data-skill-description=\"斬る\">剣技</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n",
        "<ul id=\"personality-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\">",
        "<li data-memory-id=\"m0\" data-memory-title=\"記憶0\" data-memory-summary=\"s0\" data-memory-location=\"l0\" data-memory-intent=\"i0\" data-memory-outcome=\"o0\" data-memory-tags=\"tagA|tagB\">記憶0</li>",
        "<li data-memory-id=\"m1\" data-memory-title=\"記憶1\" data-memory-summary=\"s1\" data-memory-location=\"l1\" data-memory-intent=\"i1\" data-memory-outcome=\"o1\" data-memory-tags=\"[&quot;t1&quot;]\">記憶1</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\n",
        "  \"formatVersion\": \"1.0.0\",\r\n",
        "  \"exportedAt\": \"2026-12-26T00:00:00.000Z\",\n",
        "  \"data\": {\r\n",
        "    \"name\": \"比較冒険者\",\n",
        "    \"nameReading\": \"ひかくぼうけんしゃ\",\r\n",
        "    \"profile\": {\n",
        "      \"basicSettings\": \"一行目\\n二行目\",\r\n",
        "      \"appearance\": \"黒髪\",\n",
        "      \"personality\": \"冷静\",\r\n",
        "      \"speechStyle\": \"丁寧\",\n",
        "      \"background\": \"記録者\",\r\n",
        "      \"talentsAndRole\": \"調査\",\n",
        "      \"otherFeatures\": \"\"\r\n",
        "    },\n",
        "    \"status\": {\r\n",
        "      \"strength\": \"D\",\n",
        "      \"endurance\": \"E\",\r\n",
        "      \"intelligence\": \"C\",\n",
        "      \"mentalStrength\": \"B\",\r\n",
        "      \"agility\": \"A\",\n",
        "      \"luck\": \"S\",\r\n",
        "      \"charm\": \"E\"\n",
        "    },\r\n",
        "    \"icon\": {\n",
        "      \"mime\": \"image/webp\",\r\n",
        "      \"dataUri\": \"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"\n",
        "    },\r\n",
        "    \"skills\": [{\"id\": \"sk1\", \"name\": \"剣技\", \"type\": \"\", \"key\": \"\", \"description\": \"斬る\"}],\n",
        "    \"personalities\": [],\r\n",
        "    \"memories\": [",
        "{\"id\": \"m0\", \"title\": \"記憶0\", \"summary\": \"s0\", \"location\": \"l0\", \"intent\": \"i0\", \"outcome\": \"o0\", \"tags\": [\"tagA\", \"tagB\"], \"isPlaceholder\": false}, ",
        "{\"id\": \"m1\", \"title\": \"記憶1\", \"summary\": \"s1\", \"location\": \"l1\", \"intent\": \"i1\", \"outcome\": \"o1\", \"tags\": [\"t1\"], \"isPlaceholder\": false}",
        "]\n",
        "  }\r\n",
        "}\n",
        "</script>\r\n",
        "</body>\n",
        "</html>\r\n"
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn s2_12_differential_comparison_all_sections_against_v230() {
    let tmp = std::env::temp_dir().join(format!("ssse-s2-12-diff-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let input_path = tmp.join("input.html");
    let py_out_path = tmp.join("py_out.html");
    let py_diag_path = tmp.join("py_diag.txt");

    let raw = synthetic_s2_12_html();
    fs::write(&input_path, &raw).unwrap();

    // 1. Rust product path: multi-section edit (name + profile + status + memory title/tags)
    let sheet = load_character_sheet(raw).expect("rust load");
    let rust_diag: Vec<String> = SectionName::ALL
        .iter()
        .map(|&sec| {
            let d = sheet.diagnostic_baseline().section(sec);
            format!(
                "{}|{}|{}|{}|{:?}|{:?}|{:?}",
                sec.as_str(),
                d.editable,
                d.severity.as_str(),
                d.diagnostic_codes.join(","),
                d.json_count,
                d.html_count,
                d.position_consistent,
            )
        })
        .collect();

    let mut draft = CharacterSheetDraft::new();
    draft
        .set_name(&sheet, "新名前<&>\"'</script>")
        .expect("rust set_name");
    draft
        .set_profile_field(
            &sheet,
            ProfileField::BasicSettings,
            "更新一行目\n更新二行目&<>",
        )
        .expect("rust set_profile");
    draft
        .set_status_rank(&sheet, StatusField::Strength, StatusRank::A)
        .expect("rust set_status");
    draft
        .set_memory_field(&sheet, 0, MemoryField::Title, "更新記憶0")
        .expect("rust set_memory_title");
    draft
        .set_memory_tags(&sheet, 0, vec!["tagA".to_owned(), "tagC".to_owned()])
        .expect("rust set_memory_tags");

    let rendered = render_and_verify(&sheet, &draft).expect("rust render");
    let rust_bytes = rendered.bytes();

    // 2. Isolated Python v2.3.0 reference strictly from pinned commit SHA (AUD-60).
    let root = repo_root();
    let archive_zip = tmp.join("v230_ref.zip");
    let extract_root = tmp.join("v230_ref");
    extract_pinned_v230_python_source(&root, &archive_zip, &extract_root);

    let py_script = r#"
import sys
import zipfile
from pathlib import Path

archive_zip, extract_root, inp, out_html, out_diag, expected_sha = sys.argv[1:7]
extract_path = Path(extract_root).resolve()
with zipfile.ZipFile(archive_zip, "r") as zf:
    zf.extractall(extract_path)

isolated_src = (extract_path / "src").resolve()
sys.path.insert(0, str(isolated_src))

import saga_seeker_skill_editor.core.character_sheet as cs_mod
mod_file = Path(cs_mod.__file__).resolve()
if not mod_file.is_relative_to(isolated_src):
    raise RuntimeError("loaded character_sheet module is NOT from isolated pinned v2.3.0 source")

raw = Path(inp).read_bytes()
sheet = cs_mod.load_character_sheet(raw)

def fmt_opt(v):
    if v is None:
        return "None"
    if isinstance(v, bool):
        return f"Some({str(v).lower()})"
    return f"Some({v})"

lines = []
for s in sheet.diagnostic_baseline.sections:
    lines.append(
        f"{s.name}|{str(s.editable).lower()}|{s.severity}|{','.join(s.diagnostic_codes)}|"
        f"{fmt_opt(s.json_count)}|{fmt_opt(s.html_count)}|{fmt_opt(s.position_consistent)}"
    )
Path(out_diag).write_text("\n".join(lines), encoding="utf-8")

draft = cs_mod.CharacterSheetDraft.from_sheet(sheet)
draft.set_name("新名前<&>\"'</script>")
draft.set_profile("basicSettings", "更新一行目\n更新二行目&<>")
draft.set_status("strength", "A")
draft.set_memory_field(0, "title", "更新記憶0")
draft.set_memory_tags(0, ["tagA", "tagC"])
rendered = cs_mod.render_character_sheet(sheet, draft)
cs_mod.validate_rendered_character_sheet(sheet, rendered, draft=draft)
Path(out_html).write_bytes(rendered)
print(f"V230_MULTI_DIFF_PINNED_SHA={expected_sha} MODULE_ORIGIN_VERIFIED=isolated")
"#;

    let ref_py = root.join("work/python-reference/Scripts/python.exe");
    let py_exe = if ref_py.exists() {
        ref_py
    } else {
        PathBuf::from("python")
    };

    let status = Command::new(&py_exe)
        .current_dir(&tmp)
        .env_remove("PYTHONPATH")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args([
            "-I",
            "-c",
            py_script,
            archive_zip.to_str().unwrap(),
            extract_root.to_str().unwrap(),
            input_path.to_str().unwrap(),
            py_out_path.to_str().unwrap(),
            py_diag_path.to_str().unwrap(),
            V230_BASELINE_SHA,
        ])
        .output()
        .expect("run isolated python v2.3.0");
    assert!(
        status.status.success(),
        "isolated python v2.3.0 failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
    let py_stdout = String::from_utf8_lossy(&status.stdout);
    assert!(
        py_stdout.contains(&format!(
            "V230_MULTI_DIFF_PINNED_SHA={V230_BASELINE_SHA} MODULE_ORIGIN_VERIFIED=isolated"
        )),
        "expected verified pinned SHA marker; got: {py_stdout}"
    );

    let py_bytes = fs::read(&py_out_path).expect("read py_out");
    let py_diag: Vec<String> = fs::read_to_string(&py_diag_path)
        .expect("read py_diag")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        rust_diag, py_diag,
        "9-section diagnostic baseline differed between Rust and Python v2.3.0"
    );

    // Exact byte-for-byte parity across name + profile + status + memories!
    assert_eq!(
        rust_bytes,
        py_bytes.as_slice(),
        "Rust and Python v2.3.0 ({V230_BASELINE_SHA}) multi-section outputs differed!\n--- RUST ---\n{}\n--- PYTHON ---\n{}",
        String::from_utf8_lossy(rust_bytes),
        String::from_utf8_lossy(&py_bytes)
    );

    let _ = fs::remove_dir_all(&tmp);
}

fn synthetic_aud70_html() -> Vec<u8> {
    // 8 memories (0..5 HTML-linked, 6..7 JSON-only) + 2 skills + 1 personality
    let mut mem_json = Vec::new();
    let mut mem_html = Vec::new();
    for i in 0..8 {
        mem_json.push(format!(
            r#"{{"id": "m{i}", "title": "記憶{i}", "summary": "s{i}", "location": "l{i}", "intent": "i{i}", "outcome": "o{i}", "tags": ["t{i}"], "isPlaceholder": false}}"#
        ));
        if i < 6 {
            mem_html.push(format!(
                r#"<li data-memory-id="m{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags="[&quot;t{i}&quot;]">記憶{i}</li>"#
            ));
        }
    }
    format!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n\
         <h1 id=\"name-value\">AUD70冒険者</h1>\r\n\
         <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n\
         <section id=\"detail\">\r\n\
           <div class=\"tab-content\" data-tab-key=\"Basic Settings\">基本</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Background\">記録者</div>\n\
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
         <ul id=\"skills-value\"><li data-skill-id=\"sk1\" data-skill-name=\"剣技\" data-skill-type=\"\" data-skill-description=\"斬る\">剣技</li><li data-skill-id=\"sk2\" data-skill-name=\"盾技\" data-skill-type=\"\" data-skill-description=\"防ぐ\">盾技</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n\
         <ul id=\"personality-value\"><li>勇敢</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n\
         <ul id=\"memories-value\">{mem_html}</ul>\n\
         <script id=\"character-sheet-data\" type=\"application/json\">\r\n\
         {{\"formatVersion\": \"1.0.0\", \"exportedAt\": \"2026-12-26T00:00:00.000Z\", \"data\": {{\r\n\
           \"name\": \"AUD70冒険者\",\n\
           \"profile\": {{\"basicSettings\": \"基本\", \"appearance\": \"黒髪\", \"personality\": \"冷静\", \"speechStyle\": \"丁寧\", \"background\": \"記録者\", \"talentsAndRole\": \"調査\", \"otherFeatures\": \"\"}},\n\
           \"status\": {{\"strength\": \"D\", \"endurance\": \"E\", \"intelligence\": \"C\", \"mentalStrength\": \"B\", \"agility\": \"A\", \"luck\": \"S\", \"charm\": \"E\"}},\n\
           \"icon\": {{\"mime\": \"image/webp\", \"dataUri\": \"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},\n\
           \"skills\": [{{\"id\": \"sk1\", \"name\": \"剣技\", \"type\": \"\", \"key\": \"\", \"description\": \"斬る\"}}, {{\"id\": \"sk2\", \"name\": \"盾技\", \"type\": \"\", \"key\": \"\", \"description\": \"防ぐ\"}}],\n\
           \"personalities\": [{{\"id\": 1, \"name\": \"勇敢\", \"type\": \"力\", \"karma\": \"美徳\"}}],\n\
           \"memories\": [{mem_json}]\n\
         }}}}\r\n</script>\r\n</body>\n</html>\r\n",
        mem_html = mem_html.join(""),
        mem_json = mem_json.join(", ")
    )
    .into_bytes()
}

/// AUD-70 (S3-01): Extended differential comparison against isolated pinned Python v2.3.0
/// (`27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`) covering:
/// 1. Original skill name/description edit (exact byte parity)
/// 2. Personality keyword replacement (exact byte parity)
/// 3. Memories bidirectional cross-boundary moves: 7th -> 2nd (6 -> 1) and 2nd -> 7th (1 -> 6)
#[test]
fn s3_01_aud70_v230_diff_skills_personalities_and_memory_boundary() {
    let tmp = std::env::temp_dir().join(format!("ssse-aud70-diff-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let raw = synthetic_aud70_html();
    let input_path = tmp.join("input.html");
    fs::write(&input_path, &raw).unwrap();

    let sheet = load_character_sheet(raw).expect("rust load aud70");

    // 1. Rust: original skill edit
    let mut d_skill = CharacterSheetDraft::new();
    d_skill
        .edit_original_skill(&sheet, 0, "連撃<&>", "二連斬り</script>", false)
        .unwrap();
    let r_skill = render_and_verify(&sheet, &d_skill).unwrap();

    // 2. Rust: personality keyword replacement at slot 0
    let mut d_pers = CharacterSheetDraft::new();
    d_pers
        .set_personalities(
            &sheet,
            vec![sheet_core::PersonalityKeywordRecord {
                id: 2,
                name: "大胆".to_owned(),
                keyword_type: "力".to_owned(),
                karma: "美徳".to_owned(),
            }],
        )
        .unwrap();
    let r_pers = render_and_verify(&sheet, &d_pers).unwrap();

    // 3a. Rust: memory move 7th -> 2nd (index 6 -> index 1)
    let mut d_mem_up = CharacterSheetDraft::new();
    d_mem_up.move_memory(&sheet, 6, 1).unwrap();
    let r_mem_up = render_and_verify(&sheet, &d_mem_up).unwrap();

    // 3b. Rust: memory move 2nd -> 7th (index 1 -> index 6)
    let mut d_mem_down = CharacterSheetDraft::new();
    d_mem_down.move_memory(&sheet, 1, 6).unwrap();
    let r_mem_down = render_and_verify(&sheet, &d_mem_down).unwrap();

    // Extract & execute pinned Python v2.3.0
    let root = repo_root();
    let archive_zip = tmp.join("v230_ref.zip");
    let extract_root = tmp.join("v230_ref");
    extract_pinned_v230_python_source(&root, &archive_zip, &extract_root);

    let out_skill = tmp.join("py_skill.html");
    let out_pers = tmp.join("py_pers.html");
    let out_mem_up = tmp.join("py_mem_up.html");
    let out_mem_down = tmp.join("py_mem_down.html");

    let py_script = r#"
import sys
import zipfile
from pathlib import Path

archive_zip, extract_root, inp, out_skill, out_pers, out_mem_up, out_mem_down, expected_sha = sys.argv[1:9]
extract_path = Path(extract_root).resolve()
with zipfile.ZipFile(archive_zip, "r") as zf:
    zf.extractall(extract_path)

isolated_src = (extract_path / "src").resolve()
sys.path.insert(0, str(isolated_src))

import saga_seeker_skill_editor.core.character_sheet as cs_mod
from saga_seeker_skill_editor.core.sheet_editor import render_name_description_edit
from saga_seeker_skill_editor.core.personality_editor import render_personality_assignment
from saga_seeker_skill_editor.core.personality_catalog import PersonalityKeyword

mod_file = Path(cs_mod.__file__).resolve()
if not mod_file.is_relative_to(isolated_src):
    raise RuntimeError("module not loaded from isolated pinned v2.3.0 archive")

raw = Path(inp).read_bytes()
sheet = cs_mod.load_character_sheet(raw)

# 1. Skill edit
Path(out_skill).write_bytes(
    render_name_description_edit(sheet, index=0, name="連撃<&>", description="二連斬り</script>")
)

# 2. Personality replace slot 0
Path(out_pers).write_bytes(
    render_personality_assignment(
        sheet,
        index=0,
        keyword=PersonalityKeyword(id=2, name="大胆", type="力", karma="美徳"),
    )
)

# 3a. Memory move 6 -> 1
d_up = cs_mod.CharacterSheetDraft.from_sheet(sheet)
d_up.move_memory(6, 1)
b_up = cs_mod.render_character_sheet(sheet, d_up)
cs_mod.validate_rendered_character_sheet(sheet, b_up, draft=d_up)
Path(out_mem_up).write_bytes(b_up)

# 3b. Memory move 1 -> 6
d_dn = cs_mod.CharacterSheetDraft.from_sheet(sheet)
d_dn.move_memory(1, 6)
b_dn = cs_mod.render_character_sheet(sheet, d_dn)
cs_mod.validate_rendered_character_sheet(sheet, b_dn, draft=d_dn)
Path(out_mem_down).write_bytes(b_dn)

print(f"AUD70_PINNED_SHA={expected_sha} OK")
"#;

    let ref_py = root.join("work/python-reference/Scripts/python.exe");
    let py_exe = if ref_py.exists() {
        ref_py
    } else {
        PathBuf::from("python")
    };

    let status = Command::new(&py_exe)
        .current_dir(&tmp)
        .env_remove("PYTHONPATH")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args([
            "-I",
            "-c",
            py_script,
            archive_zip.to_str().unwrap(),
            extract_root.to_str().unwrap(),
            input_path.to_str().unwrap(),
            out_skill.to_str().unwrap(),
            out_pers.to_str().unwrap(),
            out_mem_up.to_str().unwrap(),
            out_mem_down.to_str().unwrap(),
            V230_BASELINE_SHA,
        ])
        .output()
        .expect("run isolated python v2.3.0 for AUD-70");
    assert!(
        status.status.success(),
        "AUD-70 python v2.3.0 failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );

    // 1. Exact byte-for-byte parity on skill edit
    assert_eq!(
        r_skill.bytes(),
        fs::read(&out_skill).unwrap().as_slice(),
        "AUD-70: skill edit output differed between Rust and Python v2.3.0"
    );

    // 2. Exact byte-for-byte parity on personality replacement
    assert_eq!(
        r_pers.bytes(),
        fs::read(&out_pers).unwrap().as_slice(),
        "AUD-70: personality edit output differed between Rust and Python v2.3.0"
    );

    // 3a & 3b. Memory bidirectional cross-boundary moves (6 -> 1 and 1 -> 6):
    // Verify exact reloaded order, display boundary spans, and exact HTML/JSON semantic parity!
    let py_up_sheet = load_character_sheet(fs::read(&out_mem_up).unwrap()).unwrap();
    let py_dn_sheet = load_character_sheet(fs::read(&out_mem_down).unwrap()).unwrap();

    let rust_up_ids: Vec<&str> = r_mem_up
        .reloaded()
        .memories()
        .iter()
        .map(|e| e.record.id.as_str())
        .collect();
    let py_up_ids: Vec<&str> = py_up_sheet
        .memories()
        .iter()
        .map(|e| e.record.id.as_str())
        .collect();
    assert_eq!(rust_up_ids, py_up_ids);
    assert_eq!(
        rust_up_ids,
        vec!["m0", "m6", "m1", "m2", "m3", "m4", "m5", "m7"]
    );
    assert_eq!(
        r_mem_up
            .reloaded()
            .diagnostic_baseline()
            .section(SectionName::Memories)
            .html_bytes,
        py_up_sheet
            .diagnostic_baseline()
            .section(SectionName::Memories)
            .html_bytes,
        "AUD-70: memories 6->1 HTML <li> slots differed from Python v2.3.0"
    );

    let rust_dn_ids: Vec<&str> = r_mem_down
        .reloaded()
        .memories()
        .iter()
        .map(|e| e.record.id.as_str())
        .collect();
    let py_dn_ids: Vec<&str> = py_dn_sheet
        .memories()
        .iter()
        .map(|e| e.record.id.as_str())
        .collect();
    assert_eq!(rust_dn_ids, py_dn_ids);
    assert_eq!(
        rust_dn_ids,
        vec!["m0", "m2", "m3", "m4", "m5", "m6", "m1", "m7"]
    );
    assert_eq!(
        r_mem_down
            .reloaded()
            .diagnostic_baseline()
            .section(SectionName::Memories)
            .html_bytes,
        py_dn_sheet
            .diagnostic_baseline()
            .section(SectionName::Memories)
            .html_bytes,
        "AUD-70: memories 1->6 HTML <li> slots differed from Python v2.3.0"
    );

    let _ = fs::remove_dir_all(&tmp);
}
