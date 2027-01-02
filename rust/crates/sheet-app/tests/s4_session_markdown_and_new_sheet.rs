// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S4-05: Session-level Markdown v2 export with unsaved edits, preview/cancel/failure state
//! preservation, and end-to-end NTFS reload & save of newly generated sheets.

use std::fs;
use std::path::PathBuf;

use sheet_app::{ProcessSaveGate, SaveDestination, Session, WindowsSaveOps};
use sheet_core::{
    DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, V1_MARKER, bundled_personality_catalog,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "saga-seeker-s4-session-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn s4_05_session_unsaved_markdown_export_preview_failure_and_save_new_sheet() {
    let dir = temp_dir("flow");
    let inputs = NewSheetInputs {
        character_id: "12345678-1234-4234-8234-123456789abc_2026-12-26".to_owned(),
        exported_at: "2026-12-26T12:34:56.7890120Z".to_owned(),
    };
    let catalog = bundled_personality_catalog().expect("catalog");

    // 1. Create a blank sheet, write to NTFS, open in Session, and make unsaved edits.
    let blank_html = Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs)
        .expect("create blank sheet");
    let orig_path = dir.join("orig.html");
    fs::write(&orig_path, &blank_html).expect("write orig.html");

    let ops = WindowsSaveOps;
    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&orig_path, gate.clone(), &ops).expect("open orig.html");
    assert!(!session.dirty());

    session.edit_name("未保存アリス").expect("edit name");
    session
        .edit_profile_field(ProfileField::BasicSettings, "未保存の基本設定")
        .expect("edit profile");
    assert!(session.dirty());
    let gen_before = session.generation();
    let baseline_sha_before = session.verified_baseline().sha256();
    let recovery_before = session.recovery_retained();

    // 2. Export Markdown v2 reflects unsaved edits WITHOUT mutating baseline, dirty, Undo/Redo, or disk.
    let exported = session.export_markdown_v2().expect("export markdown v2");
    let exported_str = std::str::from_utf8(&exported).unwrap();
    assert!(exported_str.contains("未保存アリス"));
    assert!(exported_str.contains("未保存の基本設定"));
    assert!(session.dirty());
    assert_eq!(session.generation(), gen_before);
    assert_eq!(session.verified_baseline().sha256(), baseline_sha_before);
    assert_eq!(session.recovery_retained(), recovery_before);
    assert_eq!(fs::read(&orig_path).unwrap(), blank_html);

    // 3. Preview failure (invalid Markdown) and legacy refusal/cancel leave current session untouched.
    assert!(
        session
            .preview_markdown_import(b"<!-- saga-seeker-ai-markdown:999 -->\n", &catalog, false)
            .is_err()
    );
    let legacy_md = format!("{V1_MARKER}\n## キャラクター名\n旧キャラ\n");
    assert!(
        session
            .preview_markdown_import(legacy_md.as_bytes(), &catalog, false)
            .is_err()
    );
    assert_eq!(session.name_value(), Some("未保存アリス"));
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("未保存の基本設定")
    );
    assert!(session.dirty());
    assert_eq!(session.generation(), gen_before);

    // Undo still works intact after export and failed previews.
    assert!(session.undo().expect("undo profile"));
    assert_eq!(session.profile_value(ProfileField::BasicSettings), Some(""));
    assert!(session.redo().expect("redo profile"));
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("未保存の基本設定")
    );

    // 4. Preview valid exported v2 -> confirm new sheet -> open on NTFS -> edit & Save As!
    let plan = session
        .preview_markdown_import(&exported, &catalog, false)
        .expect("preview valid v2");
    assert!(plan.can_create());
    let generated_html =
        Session::create_sheet_html_from_markdown_plan(&plan, DEFAULT_MINIMAL_WEBP_ICON, &inputs)
            .expect("generate from preview");
    let gen_path = dir.join("generated.html");
    fs::write(&gen_path, &generated_html).expect("write generated.html");

    let mut gen_session = Session::open_file(&gen_path, gate, &ops).expect("open generated.html");
    assert_eq!(gen_session.name_value(), Some("未保存アリス"));
    assert!(!gen_session.dirty());
    gen_session
        .edit_name("保存済みアリス")
        .expect("edit generated name");
    let saved_path = dir.join("saved.html");
    let outcome = gen_session
        .save_as(&saved_path, &SaveDestination::New, &ops)
        .expect("save generated sheet");
    assert!(matches!(outcome, sheet_app::SaveOutcome::Saved { .. }));
    assert!(!gen_session.dirty());
    let reopened = Session::open_file(&saved_path, ProcessSaveGate::new(), &ops)
        .expect("reopen saved generated sheet");
    assert_eq!(reopened.name_value(), Some("保存済みアリス"));
    assert_eq!(
        reopened.profile_value(ProfileField::BasicSettings),
        Some("未保存の基本設定")
    );

    let _ = fs::remove_dir_all(&dir);
}
