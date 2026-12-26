// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S1-04: Differential comparison between isolated Python v2.3.0 and Rust `sheet-core`/`sheet-app`.
//!
//! Feeds the exact same synthetic HTML (with `formatVersion: "1.0.0"`, mixed CRLF/LF, unknown key
//! `nameReading`, `<br>` variants, and an intentional mismatch in `name`) and the exact same
//! `basicSettings` edit to both Python v2.3.0 and Rust, verifying 0 unexplained byte or diagnostic
//! differences.

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sheet_app::{ProcessSaveGate, SaveDestination, Session, WindowsSaveOps};
use sheet_core::{ProfileField, SectionName};

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR = <repo>/rust/crates/sheet-app
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("resolve repo root")
        .to_path_buf()
}

fn synthetic_s1_04_html() -> Vec<u8> {
    concat!(
        "<!DOCTYPE html>\r\n",
        "<html lang=\"ja\">\n",
        "<head><meta charset=\"UTF-8\"><title>S1-04 Diff</title></head>\r\n",
        "<body>\n",
        "<h1 id=\"name-value\">意図的不一致の名前</h1>\r\n",
        "<img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n",
        "<section id=\"detail\">\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Basic Settings\">一行目<br>二行目<br/>三行目<br />四行目</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧語</div>\r\n",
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
        "<ul id=\"skills-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n",
        "<ul id=\"personality-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\n",
        "  \"formatVersion\": \"1.0.0\",\r\n",
        "  \"exportedAt\": \"2026-12-26T00:00:00.000Z\",\n",
        "  \"data\": {\r\n",
        "    \"name\": \"テスト冒険者\",\n",
        "    \"nameReading\": \"てすとぼうけんしゃ\",\r\n",
        "    \"profile\": {\n",
        "      \"basicSettings\": \"一行目\\n二行目\\r\\n三行目\\n四行目\",\r\n",
        "      \"appearance\": \"黒髪\",\n",
        "      \"personality\": \"冷静\",\r\n",
        "      \"speechStyle\": \"丁寧語\",\n",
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
        "    \"skills\": [],\n",
        "    \"personalities\": [],\r\n",
        "    \"memories\": []\n",
        "  }\r\n",
        "}\n",
        "</script>\r\n",
        "</body>\n",
        "</html>\r\n",
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn s1_04_differential_comparison_against_isolated_python_v230() {
    let tmp = std::env::temp_dir().join(format!("ssse-s1-04-diff-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let input_path = tmp.join("input.html");
    let rust_out_path = tmp.join("rust_out.html");
    let py_out_path = tmp.join("py_out.html");
    let py_diag_path = tmp.join("py_diag.txt");

    let raw = synthetic_s1_04_html();
    fs::write(&input_path, &raw).unwrap();

    let edit_value = "差分検証B</script>&<>\"'\n二行目の検証\tタブ付き";

    // 1. Run Rust product path
    let mut session =
        Session::open_file(&input_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    let rust_diag: Vec<String> = SectionName::ALL
        .iter()
        .map(|&sec| {
            let d = session
                .verified_baseline()
                .sheet()
                .diagnostic_baseline()
                .section(sec);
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
    session
        .edit_profile_field(ProfileField::BasicSettings, edit_value)
        .unwrap();
    session
        .save_as(&rust_out_path, &SaveDestination::New, &WindowsSaveOps)
        .unwrap();
    let rust_bytes = fs::read(&rust_out_path).unwrap();

    // 2. Run isolated Python v2.3.0 reference implementation
    let py_script = r#"
import sys
from pathlib import Path
from saga_seeker_skill_editor.core.character_sheet import (
    CharacterSheetDraft,
    load_character_sheet,
    render_character_sheet,
    validate_rendered_character_sheet,
)
inp, out_html, out_diag, new_val = sys.argv[1:5]
raw = Path(inp).read_bytes()
sheet = load_character_sheet(raw)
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
draft = CharacterSheetDraft.from_sheet(sheet)
draft.set_profile("basicSettings", new_val)
rendered = render_character_sheet(sheet, draft)
validate_rendered_character_sheet(sheet, rendered, draft=draft)
Path(out_html).write_bytes(rendered)
"#;

    let root = repo_root();
    let ref_py = root.join("work/python-reference/Scripts/python.exe");
    let py_exe = if ref_py.exists() {
        ref_py
    } else {
        PathBuf::from("python")
    };

    let status = Command::new(&py_exe)
        .current_dir(&root)
        .env("PYTHONPATH", root.join("src"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args([
            "-c",
            py_script,
            input_path.to_str().unwrap(),
            py_out_path.to_str().unwrap(),
            py_diag_path.to_str().unwrap(),
            edit_value,
        ])
        .output()
        .expect("invoke isolated Python v2.3.0");

    assert!(
        status.status.success(),
        "Python v2.3.0 reference failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );

    let py_bytes = fs::read(&py_out_path).unwrap();
    let py_diag: Vec<String> = fs::read_to_string(&py_diag_path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();

    let _ = fs::remove_dir_all(&tmp);

    // Zero unexplained diagnostic differences
    assert_eq!(
        rust_diag, py_diag,
        "9-section diagnostic baseline differed between Rust and Python v2.3.0"
    );

    // Zero unexplained byte differences (exact byte-for-byte parity!)
    assert_eq!(
        rust_bytes, py_bytes,
        "rendered HTML bytes differed between Rust and Python v2.3.0"
    );
}
