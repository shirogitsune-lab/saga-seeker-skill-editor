// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S4: AI Markdown v2 export/import, 8 format classifications, 8 MiB & UTF-8 bounds,
//! legacy consent, ADR 0007 new sheet generation, and differential comparison against
//! isolated Python v2.3.0 (`27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd`).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{SyntheticSheetOptions, build_synthetic_sheet};
use sheet_core::{
    CharacterSheetDraft, CoreError, DEFAULT_MINIMAL_WEBP_ICON, MAX_MARKDOWN_BYTES, MEMORY_NOTICE,
    MarkdownFormatKind, NEW_SHEET_CSP, NEW_SHEET_FORMAT_VERSION, NON_RESTORED_MARKDOWN_FIELDS,
    NewSheetInputs, ProfileField, SectionName, StatusField, StatusRank, TEXT_END, TEXT_START,
    V1_MARKER, V2_MARKER, bundled_personality_catalog, create_blank_sheet_html,
    create_sheet_html_from_markdown_plan, detect_markdown_format, load_character_sheet,
    parse_character_markdown, render_ai_markdown_v2, render_and_verify,
    render_draft_ai_markdown_v2,
};

const V230_COMMIT: &str = "27b38bf9e85b216e183fd66ac2367c9b1ce6e4cd";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn export_python_v230_tree(tag: &str) -> PathBuf {
    let root = repo_root();
    let base = root
        .join("work")
        .join(format!("v230-s4-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("create isolated v230 dir");
    let archive_path = base.join("v230.tar");
    let status = Command::new("git")
        .current_dir(&root)
        .args([
            "archive",
            "--format=tar",
            "-o",
            archive_path.to_str().unwrap(),
            V230_COMMIT,
            "src/saga_seeker_skill_editor",
        ])
        .status()
        .expect("git archive v2.3.0");
    assert!(status.success(), "git archive {V230_COMMIT} failed");

    let status_tar = Command::new("tar")
        .current_dir(&base)
        .args(["-xf", archive_path.to_str().unwrap()])
        .status()
        .expect("tar extract v2.3.0");
    assert!(status_tar.success(), "tar extract failed");
    base.join("src")
}

fn build_rich_s4_sheet_bytes() -> Vec<u8> {
    let memories_json = (1..=8)
        .map(|i| {
            format!(
                r#"{{"id":"mem-{i}","title":"思い出{i}","summary":"概要{i}\n## 見出し風","location":"王都{i}","intent":"意図{i}","outcome":"結果{i}","tags":["tag{i}","<tag&{i}>"],"isPlaceholder":false}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let memories_li = (1..=6)
        .map(|i| {
            format!(
                r#"<li data-memory-id="mem-{i}" data-memory-title="思い出{i}" data-memory-summary="概要{i}&#10;## 見出し風" data-memory-location="王都{i}" data-memory-intent="意図{i}" data-memory-outcome="結果{i}" data-memory-tags="[&quot;tag{i}&quot;,&quot;&lt;tag&amp;{i}&gt;&quot;]">思い出{i}</li>"#
            )
        })
        .collect::<Vec<_>>()
        .join("\n      ");

    let raw = build_synthetic_sheet(&SyntheticSheetOptions {
        skills_json: r#"[{"id":"orig-99","name":"斬撃","description":"鋭い一撃","type":"","key":""},{"id":"1","name":"剛力","description":"力強い打撃","type":"力","key":"str_1"}]"#,
        skills_html_lis: "<li data-skill-id=\"orig-99\" data-skill-name=\"斬撃\" data-skill-type=\"\" data-skill-description=\"鋭い一撃\">斬撃</li>\n      <li data-skill-id=\"1\" data-skill-name=\"剛力\" data-skill-type=\"力\" data-skill-description=\"力強い打撃\">剛力</li>\n      <li>&nbsp;</li>\n      <li>&nbsp;</li>\n      <li>&nbsp;</li>\n      <li>&nbsp;</li>",
        extra_data_members: r#""voiceId": "v-keep-ignored", "unknownExtra": 42"#,
        ..Default::default()
    });
    let mut txt = String::from_utf8(raw).unwrap();
    // Replace memories in JSON and HTML with 8 normal memories (1..6 visible + 7..8 JSON-only).
    let json_marker = "\"memories\": [";
    let j_start = txt.find(json_marker).expect("memories json start");
    let j_arr_end = txt[j_start..].find("],").expect("memories json end") + j_start + 1;
    txt.replace_range(
        j_start..j_arr_end,
        &format!("\"memories\": [{memories_json}]"),
    );

    let ul_start = txt
        .find("<ul id=\"memories-value\"")
        .expect("memories ul start");
    let ul_open_end = txt[ul_start..].find('>').unwrap() + ul_start + 1;
    let ul_close = txt[ul_open_end..].find("</ul>").unwrap() + ul_open_end;
    txt.replace_range(
        ul_open_end..ul_close,
        &format!("\n      {memories_li}\n    "),
    );
    txt.into_bytes()
}

#[test]
fn s4_01_markdown_v2_export_all_memories_and_special_chars() {
    let raw = build_rich_s4_sheet_bytes();
    let sheet = load_character_sheet(raw).expect("load rich sheet");

    let mut draft = CharacterSheetDraft::new();
    draft
        .set_profile_field(
            &sheet,
            ProfileField::BasicSettings,
            format!("一行目\r\n## 偽見出し\r\n{TEXT_START}\n{TEXT_END}\nC:\\path\\test & <script>"),
        )
        .expect("set profile with special chars");

    let md_bytes = render_draft_ai_markdown_v2(&sheet, &draft).expect("render draft md v2");
    let md = std::str::from_utf8(&md_bytes).expect("utf-8 md");

    // 1. LF only, starts with V2 marker, contains notice and ALL 8 memories (including 7th & 8th).
    assert!(!md.contains('\r'), "Markdown output must be LF-normalized");
    assert!(md.starts_with(V2_MARKER));
    assert!(md.contains(MEMORY_NOTICE));
    for i in 1..=8 {
        assert!(
            md.contains(&format!("### 思い出 {i}\n")),
            "missing exported memory {i}"
        );
    }
    // 2. Escaped text-block markers and backslashes round-trip cleanly via parser.
    assert!(md.contains(&format!("\\{TEXT_START}\n")));
    assert!(md.contains(&format!("\\{TEXT_END}\n")));
    assert!(md.contains("C:\\\\path\\\\test & <script>"));

    let catalog = bundled_personality_catalog().expect("personality catalog");
    let plan = parse_character_markdown(&md_bytes, &catalog, false).expect("parse exported v2");
    assert_eq!(plan.format_kind, MarkdownFormatKind::CanonicalV2);
    assert_eq!(plan.memory_count, 8);
    assert!(plan.can_create());
    let basic = plan
        .profile
        .iter()
        .find(|(f, _)| *f == ProfileField::BasicSettings)
        .map(|(_, v)| v.as_str())
        .unwrap();
    assert_eq!(
        basic,
        format!("一行目\n## 偽見出し\n{TEXT_START}\n{TEXT_END}\nC:\\path\\test & <script>")
    );
    assert_eq!(plan.non_restored_fields, NON_RESTORED_MARKDOWN_FIELDS);
}

#[test]
fn s4_02_markdown_8_classifications_bounds_utf8_and_legacy_consent() {
    let catalog = bundled_personality_catalog().expect("catalog");

    // 1. All 8 canonical classifications.
    let cases = [
        (
            format!("{V2_MARKER}\n# Saga & Seeker キャラクター\n"),
            MarkdownFormatKind::CanonicalV2,
        ),
        (
            format!("{V1_MARKER}\n## キャラクター名\nアリス\n"),
            MarkdownFormatKind::LegacyMarkedV1,
        ),
        (
            "## キャラクター名\nアリス\n".to_owned(),
            MarkdownFormatKind::LegacyUnmarked,
        ),
        (
            format!("\n{V2_MARKER}\n"),
            MarkdownFormatKind::InvalidMarkerPosition,
        ),
        (
            "<!-- saga-seeker-ai-markdown:99 -->\n".to_owned(),
            MarkdownFormatKind::UnknownVersion,
        ),
        (
            format!("{V2_MARKER}\n{V2_MARKER}\n"),
            MarkdownFormatKind::DuplicateMarker,
        ),
        (
            format!("{V2_MARKER}\n{V1_MARKER}\n"),
            MarkdownFormatKind::MixedVersionMarkers,
        ),
        (
            format!("{V2_MARKER}\n{TEXT_START}\nunclosed\n"),
            MarkdownFormatKind::MalformedTextBlock,
        ),
    ];
    for (input, expected) in cases {
        let det = detect_markdown_format(input.as_bytes()).expect("detect format");
        assert_eq!(det.kind, expected, "wrong classification for {input:?}");
    }

    // 2. 8 MiB boundary: exact - 1 and exact 8 MiB pass size check; 8 MiB + 1 -> InputTooLarge.
    let mut exact = format!("{V2_MARKER}\n").into_bytes();
    exact.resize(MAX_MARKDOWN_BYTES, b'\n');
    assert_eq!(exact.len(), MAX_MARKDOWN_BYTES);
    assert_eq!(
        detect_markdown_format(&exact[..MAX_MARKDOWN_BYTES - 1])
            .unwrap()
            .kind,
        MarkdownFormatKind::CanonicalV2
    );
    assert_eq!(
        detect_markdown_format(&exact).unwrap().kind,
        MarkdownFormatKind::CanonicalV2
    );
    let mut over = exact;
    over.push(b'\n');
    assert_eq!(
        detect_markdown_format(&over),
        Err(CoreError::InputTooLarge {
            actual: MAX_MARKDOWN_BYTES + 1,
            max: MAX_MARKDOWN_BYTES,
        })
    );

    // 3. Invalid UTF-8 and NUL rejected; UTF-8 BOM + CRLF accepted.
    assert!(detect_markdown_format(&[0xff, 0xfe, 0x00]).is_err());
    assert!(detect_markdown_format(b"<!-- saga-seeker-ai-markdown:2 -->\0\n").is_err());
    let bom_crlf = format!("\u{feff}{V2_MARKER}\r\n# Saga & Seeker キャラクター\r\n");
    assert_eq!(
        detect_markdown_format(bom_crlf.as_bytes()).unwrap().kind,
        MarkdownFormatKind::CanonicalV2
    );

    // 4. Legacy requires explicit consent (`allow_legacy == true`).
    let first_kw = &catalog.all()[0].name;
    let legacy = format!(
        "{V1_MARKER}\n## キャラクター名\n旧アリス\n## 性格キーワード\n- {first_kw}\n## ステータス\n- 筋力: A\n## スキル\n### 剛剣\n力強い斬撃\n"
    );
    assert!(matches!(
        parse_character_markdown(legacy.as_bytes(), &catalog, false),
        Err(CoreError::ConsentRequired(_))
    ));
    let plan = parse_character_markdown(legacy.as_bytes(), &catalog, true).expect("legacy allowed");
    assert!(plan.is_legacy());
    assert!(plan.can_create());
    assert_eq!(plan.name, "旧アリス");
    assert_eq!(plan.skills.len(), 1);
    assert_eq!(plan.skills[0].name, "剛剣");
    assert_eq!(plan.personalities.len(), 1);
    assert_eq!(plan.personalities[0].name, *first_kw);

    // 5. Over 6 skills in legacy produces an error issue (`can_create == false`).
    let too_many_skills = format!(
        "{V1_MARKER}\n## キャラクター名\n多技\n## スキル\n### 技1\n説明1\n### 技2\n説明2\n### 技3\n説明3\n### 技4\n説明4\n### 技5\n説明5\n### 技6\n説明6\n### 技7\n説明7\n"
    );
    let plan_7 = parse_character_markdown(too_many_skills.as_bytes(), &catalog, true)
        .expect("parse legacy 7");
    assert!(!plan_7.can_create());
    assert!(plan_7.issues.iter().any(|i| i.code == "too-many-skills"));

    // 6. Duplicate status and unknown personality in legacy produce error issues.
    let bad_legacy = format!(
        "{V1_MARKER}\n## キャラクター名\n不正\n## 性格キーワード\n- 存在しない性格\n## ステータス\n- 筋力: A\n- 筋力: B\n"
    );
    let plan_bad = parse_character_markdown(bad_legacy.as_bytes(), &catalog, true).unwrap();
    assert!(!plan_bad.can_create());
    assert!(
        plan_bad
            .issues
            .iter()
            .any(|i| i.code == "unknown-personality")
    );
    assert!(plan_bad.issues.iter().any(|i| i.code == "duplicate-status"));
}

#[test]
fn s4_03_new_blank_and_markdown_sheet_generation_and_reload() {
    let inputs = NewSheetInputs {
        character_id: "12345678-1234-4234-8234-123456789abc_2026-12-26".to_owned(),
        exported_at: "2026-12-26T12:34:56.7890120Z".to_owned(),
    };

    // 1. Blank sheet generation, schema check, reload, and editability.
    let blank_bytes =
        create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs).expect("create blank sheet");
    let blank_str = std::str::from_utf8(&blank_bytes).unwrap();
    assert!(blank_str.contains(&format!(
        "\"formatVersion\": \"{NEW_SHEET_FORMAT_VERSION}\""
    )));
    assert!(blank_str.contains("\"charm\": \"E\""));
    assert!(blank_str.contains(NEW_SHEET_CSP));
    let blank_sheet = load_character_sheet(blank_bytes).expect("reload blank sheet");
    assert!(!blank_sheet.whole_sheet_read_only());
    assert!(blank_sheet.is_section_editable(SectionName::Name));
    assert!(blank_sheet.is_section_editable(SectionName::Profile));
    assert!(blank_sheet.is_section_editable(SectionName::Status));
    assert!(blank_sheet.is_section_editable(SectionName::Skills));
    assert!(blank_sheet.is_section_editable(SectionName::Personalities));
    assert!(blank_sheet.is_section_editable(SectionName::Memories));
    assert_eq!(blank_sheet.name_value(), Some(""));
    assert_eq!(
        blank_sheet.status_rank(StatusField::Strength),
        Some(StatusRank::E)
    );

    // 2. Markdown-derived sheet generation: HTML special chars escaped, skills become sk1..skN,
    //    memories/voiceId/subIcons/icon/unknown fields NOT restored from Markdown.
    let raw = build_rich_s4_sheet_bytes();
    let src_sheet = load_character_sheet(raw).expect("load source");
    let mut src_draft = CharacterSheetDraft::new();
    src_draft
        .set_name(&src_sheet, "アリス <A&B> \"test\"")
        .expect("set special name");
    let md_bytes = render_draft_ai_markdown_v2(&src_sheet, &src_draft).expect("export v2");

    let catalog = bundled_personality_catalog().expect("catalog");
    let plan = parse_character_markdown(&md_bytes, &catalog, false).expect("parse v2");
    assert_eq!(plan.memory_count, 8);
    let new_bytes = create_sheet_html_from_markdown_plan(&plan, DEFAULT_MINIMAL_WEBP_ICON, &inputs)
        .expect("create from markdown");
    let new_str = std::str::from_utf8(&new_bytes).unwrap();
    assert!(new_str.contains("\\u003cA\\u0026B\\u003e"));
    assert!(!new_str.contains("voiceId"));
    assert!(!new_str.contains("unknownExtra"));

    let reloaded = load_character_sheet(new_bytes).expect("reload generated sheet");
    assert_eq!(reloaded.name_value(), Some("アリス <A&B> \"test\""));
    assert!(
        reloaded.memories().is_empty(),
        "memories must not be restored"
    );
    assert!(!reloaded.skills().is_empty());
    assert_eq!(reloaded.skills()[0].id.as_deref(), Some("sk1"));

    // Subsequent edit + render_and_verify works cleanly on generated sheet.
    let mut next_draft = CharacterSheetDraft::new();
    next_draft
        .set_name(&reloaded, "更新後アリス")
        .expect("edit generated name");
    let rendered =
        render_and_verify(&reloaded, &next_draft).expect("render edited generated sheet");
    assert_eq!(rendered.reloaded().name_value(), Some("更新後アリス"));
}

#[test]
fn s4_04_differential_comparison_markdown_and_new_sheet_against_v230() {
    let v230_src = export_python_v230_tree("diff");
    let work_dir = v230_src.parent().unwrap().to_path_buf();

    let raw_sheet = build_rich_s4_sheet_bytes();
    let sheet_path = work_dir.join("input_sheet.html");
    fs::write(&sheet_path, &raw_sheet).expect("write input sheet");

    // Rust outputs
    let rust_sheet = load_character_sheet(raw_sheet).expect("load sheet in rust");
    let rust_md = render_ai_markdown_v2(&rust_sheet).expect("rust render_ai_markdown_v2");
    let catalog = bundled_personality_catalog().expect("rust catalog");
    let rust_plan = parse_character_markdown(&rust_md, &catalog, false).expect("rust parse v2");

    let inputs = NewSheetInputs {
        character_id: "12345678-1234-4234-8234-123456789abc_2026-12-26".to_owned(),
        exported_at: "2026-12-26T12:34:56.7890120Z".to_owned(),
    };
    let rust_blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs).unwrap();
    let rust_from_md =
        create_sheet_html_from_markdown_plan(&rust_plan, DEFAULT_MINIMAL_WEBP_ICON, &inputs)
            .unwrap();

    let rust_md_path = work_dir.join("rust_md.md");
    let rust_blank_path = work_dir.join("rust_blank.html");
    let rust_from_md_path = work_dir.join("rust_from_md.html");
    let icon_path = work_dir.join("icon.webp");
    fs::write(&rust_md_path, &rust_md).unwrap();
    fs::write(&rust_blank_path, &rust_blank).unwrap();
    fs::write(&rust_from_md_path, &rust_from_md).unwrap();
    fs::write(&icon_path, DEFAULT_MINIMAL_WEBP_ICON).unwrap();

    // Run isolated Python v2.3.0 (`27b38bf9`) comparison script.
    let py_script = r#"
import datetime, pathlib, sys, uuid
src_dir = pathlib.Path(sys.argv[1]).resolve()
sys.path.insert(0, str(src_dir))
import saga_seeker_skill_editor as pkg
assert pathlib.Path(pkg.__file__).resolve().is_relative_to(src_dir), f"wrong python source: {pkg.__file__}"

from saga_seeker_skill_editor.core.character_sheet import load_character_sheet
from saga_seeker_skill_editor.core.personality_catalog import load_personality_catalog
from saga_seeker_skill_editor.core.markdown_interchange import (
    render_ai_markdown, parse_character_markdown, create_character_sheet_from_markdown
)
from saga_seeker_skill_editor.core.phase0_candidate_sheet import (
    GenerationInputs, build_candidate_golden_document, render_candidate_html
)

work = pathlib.Path(sys.argv[2])
sheet = load_character_sheet((work / "input_sheet.html").read_bytes())
py_md = render_ai_markdown(sheet)
rust_md = (work / "rust_md.md").read_bytes()
assert py_md == rust_md, f"Markdown v2 byte mismatch!\nPY={py_md[:400]!r}\nRS={rust_md[:400]!r}"

catalog = load_personality_catalog()
py_plan = parse_character_markdown(py_md, catalog=catalog, allow_legacy=False)
assert py_plan.can_create and py_plan.memory_count == 8

fixed_uuid = uuid.UUID("12345678-1234-4234-8234-123456789abc")
fixed_dt = datetime.datetime(2026, 12, 26, 12, 34, 56, 789012, tzinfo=datetime.timezone.utc)
gen = GenerationInputs(
    uuid_factory=lambda: fixed_uuid,
    clock=lambda: fixed_dt,
    local_timezone=datetime.timezone.utc,
)
icon_webp = (work / "icon.webp").read_bytes()
py_blank = render_candidate_html(build_candidate_golden_document(icon_webp=icon_webp, generation=gen))
rust_blank = (work / "rust_blank.html").read_bytes()
assert py_blank == rust_blank, f"Blank HTML byte mismatch! len py={len(py_blank)} rs={len(rust_blank)}"

py_from_md = create_character_sheet_from_markdown(py_plan, icon_webp=icon_webp, generation=gen)
rust_from_md = (work / "rust_from_md.html").read_bytes()
assert py_from_md == rust_from_md, f"From-MD HTML byte mismatch! len py={len(py_from_md)} rs={len(rust_from_md)}"
print("V230_S4_DIFF_EXACT_MATCH_OK")
"#;
    let out = Command::new("python")
        .args([
            "-c",
            py_script,
            v230_src.to_str().unwrap(),
            work_dir.to_str().unwrap(),
        ])
        .env("PYTHONUTF8", "1")
        .output()
        .expect("run python v2.3.0 diff");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let _ = fs::remove_dir_all(&work_dir);
    assert!(
        out.status.success() && stdout.contains("V230_S4_DIFF_EXACT_MATCH_OK"),
        "Python v2.3.0 ({V230_COMMIT}) S4 diff failed:\nstdout={stdout}\nstderr={stderr}"
    );
}

#[test]
fn aud_80_legacy_personality_slot_overflow_and_bounds() {
    let catalog = bundled_personality_catalog().expect("catalog");
    let kws: Vec<&str> = catalog
        .all()
        .iter()
        .take(6)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(kws.len(), 6);

    // 1. Huge slot exceeding u64/usize max (18446744073709551616) MUST be rejected as personality-slot-range!
    let huge_md = format!(
        "{V1_MARKER}\n## キャラクター名\n巨大枠\n## 性格キーワード\n- 枠18446744073709551616: {}\n",
        kws[0]
    );
    // Without legacy consent -> ConsentRequired
    assert!(matches!(
        parse_character_markdown(huge_md.as_bytes(), &catalog, false),
        Err(CoreError::ConsentRequired(_))
    ));
    let plan_huge =
        parse_character_markdown(huge_md.as_bytes(), &catalog, true).expect("parse huge slot");
    assert!(
        !plan_huge.can_create(),
        "huge explicit slot 18446744073709551616 must forbid creation, got: {plan_huge:?}"
    );
    assert!(
        plan_huge
            .issues
            .iter()
            .any(|i| i.code == "personality-slot-range" && i.is_error()),
        "expected personality-slot-range error, got: {:?}",
        plan_huge.issues
    );
    assert!(
        create_sheet_html_from_markdown_plan(
            &plan_huge,
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "12345678-1234-4234-8234-123456789abc_2026-12-27".to_owned(),
                exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
            },
        )
        .is_err()
    );

    // 2. Compare huge slot behavior directly against isolated Python v2.3.0 (27b38bf9).
    let v230_src = export_python_v230_tree("aud80");
    let work_dir = v230_src.parent().unwrap().to_path_buf();
    let huge_path = work_dir.join("huge.md");
    fs::write(&huge_path, huge_md.as_bytes()).unwrap();
    let py_check = r#"
import pathlib, sys
src_dir = pathlib.Path(sys.argv[1]).resolve()
sys.path.insert(0, str(src_dir))
from saga_seeker_skill_editor.core.personality_catalog import load_personality_catalog
from saga_seeker_skill_editor.core.markdown_interchange import parse_character_markdown
raw = pathlib.Path(sys.argv[2]).read_bytes()
plan = parse_character_markdown(raw, catalog=load_personality_catalog(), allow_legacy=True)
assert not plan.can_create
assert any(i.code == "personality-slot-range" and i.severity == "error" for i in plan.issues)
print("V230_AUD80_OK")
"#;
    let out = Command::new("python")
        .args([
            "-c",
            py_check,
            v230_src.to_str().unwrap(),
            huge_path.to_str().unwrap(),
        ])
        .env("PYTHONUTF8", "1")
        .output()
        .expect("run python v2.3.0 aud80 check");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let _ = fs::remove_dir_all(&work_dir);
    assert!(
        out.status.success() && stdout.contains("V230_AUD80_OK"),
        "Python v2.3.0 AUD-80 check failed:\nstdout={stdout}\nstderr={stderr}"
    );

    // 3. Omitted slot numbers -> sequential 1..2 (valid).
    let omitted_md = format!(
        "{V1_MARKER}\n## キャラクター名\n省略\n## 性格キーワード\n- {}\n- {}\n",
        kws[0], kws[1]
    );
    let plan_omitted = parse_character_markdown(omitted_md.as_bytes(), &catalog, true).unwrap();
    assert!(plan_omitted.can_create());
    assert_eq!(plan_omitted.personalities.len(), 2);

    // 4. Explicit slot 1 (valid) and explicit slots 1..6 (valid).
    let slot1_md = format!(
        "{V1_MARKER}\n## キャラクター名\n枠1\n## 性格キーワード\n- 枠1: {}\n",
        kws[0]
    );
    let plan_1 = parse_character_markdown(slot1_md.as_bytes(), &catalog, true).unwrap();
    assert!(plan_1.can_create());
    assert_eq!(plan_1.personalities.len(), 1);

    let slot6_md = format!(
        "{V1_MARKER}\n## キャラクター名\n枠6\n## 性格キーワード\n- 枠1: {}\n- 枠2: {}\n- 枠3: {}\n- 枠4: {}\n- 枠5: {}\n- 枠6: {}\n",
        kws[0], kws[1], kws[2], kws[3], kws[4], kws[5]
    );
    let plan_6 = parse_character_markdown(slot6_md.as_bytes(), &catalog, true).unwrap();
    assert!(plan_6.can_create());
    assert_eq!(plan_6.personalities.len(), 6);

    // 5. Out-of-range slots 0 and 7 -> personality-slot-range error.
    for bad_slot in ["0", "7"] {
        let bad_md = format!(
            "{V1_MARKER}\n## キャラクター名\n範囲外\n## 性格キーワード\n- 枠{bad_slot}: {}\n",
            kws[0]
        );
        let plan_bad = parse_character_markdown(bad_md.as_bytes(), &catalog, true).unwrap();
        assert!(!plan_bad.can_create(), "slot {bad_slot} must fail");
        assert!(
            plan_bad
                .issues
                .iter()
                .any(|i| i.code == "personality-slot-range" && i.is_error()),
            "slot {bad_slot} expected personality-slot-range, got {:?}",
            plan_bad.issues
        );
    }
}
