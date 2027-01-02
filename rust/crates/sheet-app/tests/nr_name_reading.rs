// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! NR-01..NR-07 regression tests for optional `data.nameReading` (読み仮名) support.

use std::fs;
use std::path::PathBuf;

use sheet_app::{
    ProcessSaveGate, RecoveryStore, SaveDestination, Session, Sha256Digest, WindowsSaveOps,
};
use sheet_core::{
    CharacterSheetDraft, DEFAULT_MINIMAL_WEBP_ICON, NameReadingState, NewSheetInputs, ProfileField,
    StatusField, StatusRank, bundled_personality_catalog, create_blank_sheet_html,
    create_blank_sheet_html_with_name_reading, create_sheet_html_from_markdown_plan,
    load_character_sheet, parse_character_markdown, render_ai_markdown_v2, render_and_verify,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("saga-seeker-nr-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn inputs(id: &str) -> NewSheetInputs {
    NewSheetInputs {
        character_id: id.to_owned(),
        exported_at: "2026-12-29T00:00:00.0000000Z".to_owned(),
    }
}

fn with_raw_data_member(html: &[u8], extra_member: &str) -> Vec<u8> {
    let s = String::from_utf8(html.to_vec()).unwrap();
    let needle = "    \"name\": \"\",";
    assert!(s.contains(needle), "expected name field in blank sheet");
    s.replacen(needle, &format!("{needle}\n    {extra_member},"), 1)
        .into_bytes()
}

#[test]
fn nr_01_preserve_absent_empty_and_existing_name_reading() {
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr01-absent")).unwrap();
    let empty_nr = with_raw_data_member(&blank, "\"nameReading\": \"\"");
    let existing_nr = with_raw_data_member(&blank, "\"nameReading\": \"しろがね はなこ\"");

    for (label, bytes, expected_state, expected_contains) in [
        ("absent", blank, NameReadingState::Absent, None),
        (
            "empty",
            empty_nr,
            NameReadingState::Present(String::new()),
            Some("\"nameReading\": \"\""),
        ),
        (
            "existing",
            existing_nr,
            NameReadingState::Present("しろがね はなこ".to_owned()),
            Some("\"nameReading\": \"しろがね はなこ\""),
        ),
    ] {
        let sheet = load_character_sheet(bytes.clone()).unwrap();
        assert_eq!(sheet.name_reading_state(), &expected_state, "{label}");

        // 1. Unedited render preserves exact bytes.
        let untouched = render_and_verify(&sheet, &CharacterSheetDraft::new()).unwrap();
        assert_eq!(
            untouched.bytes(),
            bytes.as_slice(),
            "{label}: untouched bytes"
        );

        // 2. Editing another field (profile) preserves nameReading representation byte-for-byte.
        let mut draft = CharacterSheetDraft::new();
        draft
            .set_profile_field(&sheet, ProfileField::BasicSettings, "他項目の編集")
            .unwrap();
        let rendered = render_and_verify(&sheet, &draft).unwrap();
        assert_eq!(rendered.reloaded().name_reading_state(), &expected_state);
        let text = String::from_utf8(rendered.bytes().to_vec()).unwrap();
        match expected_contains {
            None => assert!(
                !text.contains("\"nameReading\""),
                "{label}: absent sheet must not gain nameReading key"
            ),
            Some(tok) => assert!(text.contains(tok), "{label}: must preserve exact {tok}"),
        }
    }
}

#[test]
fn nr_02_add_update_name_independence_and_held_deletion() {
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr02")).unwrap();

    // 1. Absent -> add nameReading -> visible #name-value is NOT modified!
    let sheet_absent = load_character_sheet(blank).unwrap();
    let mut draft = CharacterSheetDraft::new();
    draft
        .set_name_reading(&sheet_absent, "しろがね はなこ")
        .unwrap();
    let added = render_and_verify(&sheet_absent, &draft).unwrap();
    assert_eq!(
        added.reloaded().name_reading_value(),
        Some("しろがね はなこ")
    );
    assert_eq!(added.reloaded().name_value(), Some(""));
    let added_text = String::from_utf8(added.bytes().to_vec()).unwrap();
    assert!(added_text.contains("<div id=\"name-value\" class=\"contents\">（未入力）</div>"));

    // 2. Existing -> update nameReading & independently change name -> no cross-overwrite.
    let sheet_present = load_character_sheet(added.bytes().to_vec()).unwrap();
    let mut draft2 = CharacterSheetDraft::new();
    draft2.set_name(&sheet_present, "白銀 花子").unwrap();
    let name_only = render_and_verify(&sheet_present, &draft2).unwrap();
    assert_eq!(name_only.reloaded().name_value(), Some("白銀 花子"));
    assert_eq!(
        name_only.reloaded().name_reading_value(),
        Some("しろがね はなこ")
    );

    let sheet_named = load_character_sheet(name_only.bytes().to_vec()).unwrap();
    let mut draft3 = CharacterSheetDraft::new();
    draft3
        .set_name_reading(&sheet_named, "はくぎん はなこ")
        .unwrap();
    let reading_only = render_and_verify(&sheet_named, &draft3).unwrap();
    assert_eq!(reading_only.reloaded().name_value(), Some("白銀 花子"));
    assert_eq!(
        reading_only.reloaded().name_reading_value(),
        Some("はくぎん はなこ")
    );
    let reading_only_str = String::from_utf8(reading_only.bytes().to_vec()).unwrap();
    assert!(reading_only_str.contains("<div id=\"name-value\" class=\"contents\">白銀 花子</div>"));

    // 3. Explicit deletion of existing non-empty value is held without blocking other edits.
    let sheet_del = load_character_sheet(reading_only.bytes().to_vec()).unwrap();
    let mut draft_del = CharacterSheetDraft::new();
    let del_err = draft_del.set_name_reading(&sheet_del, "");
    assert!(
        del_err.is_err(),
        "explicit deletion must be held until official spec is confirmed"
    );
    assert_eq!(
        draft_del.name_reading_value(&sheet_del),
        Some("はくぎん はなこ")
    );
    // Other edits still succeed cleanly!
    draft_del
        .set_profile_field(&sheet_del, ProfileField::Appearance, "銀髪")
        .unwrap();
    let other_ok = render_and_verify(&sheet_del, &draft_del).unwrap();
    assert_eq!(
        other_ok.reloaded().profile_value(ProfileField::Appearance),
        Some("銀髪")
    );
    assert_eq!(
        other_ok.reloaded().name_reading_value(),
        Some("はくぎん はなこ")
    );
}

#[test]
fn nr_03_special_characters_escaping_and_unchanged_bytes() {
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr03")).unwrap();
    let sheet = load_character_sheet(blank).unwrap();

    // Preserves leading/trailing spaces, full-width space, long vowel, mixed scripts, quotes,
    // backslashes, and `</script>` breakout attempt without trimming or normalization!
    let tricky = "  しろがね　ハナコ ー 123 \"quoted\" \\path\\ </script><img onerror=alert(1)>&  ";
    let mut draft = CharacterSheetDraft::new();
    draft.set_name_reading(&sheet, tricky).unwrap();
    let rendered = render_and_verify(&sheet, &draft).unwrap();

    assert_eq!(rendered.reloaded().name_reading_value(), Some(tricky));
    let html_text = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    assert!(
        !html_text.contains("</script><img"),
        "script-breaking sequence must be escaped in JSON"
    );
    assert!(rendered.report().verified_unchanged_bytes > 0);
}

#[test]
fn nr_04_duplicate_null_number_and_readonly_rejection() {
    let dir = temp_dir("nr04");
    let ops = WindowsSaveOps;
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr04")).unwrap();

    // 1. Duplicate nameReading key
    let dup_bytes =
        with_raw_data_member(&blank, "\"nameReading\": \"いち\", \"nameReading\": \"に\"");
    let dup_path = dir.join("dup.html");
    fs::write(&dup_path, &dup_bytes).unwrap();
    let mut s_dup = Session::open_file(&dup_path, ProcessSaveGate::new(), &ops).unwrap();
    assert!(!s_dup.is_name_reading_editable());
    assert!(s_dup.edit_name_reading("修正").is_err());
    assert!(!s_dup.dirty());

    // 2. null value
    let null_bytes = with_raw_data_member(&blank, "\"nameReading\": null");
    let null_path = dir.join("null.html");
    fs::write(&null_path, &null_bytes).unwrap();
    let mut s_null = Session::open_file(&null_path, ProcessSaveGate::new(), &ops).unwrap();
    assert!(!s_null.is_name_reading_editable());
    assert!(matches!(
        s_null.name_reading_state(),
        NameReadingState::ReadOnlyUnsupported { .. }
    ));
    let gen0 = s_null.generation();
    assert!(s_null.edit_name_reading("修正").is_err());
    assert_eq!(s_null.generation(), gen0);
    assert!(!s_null.dirty());

    // 3. Numeric value
    let num_bytes = with_raw_data_member(&blank, "\"nameReading\": 12345");
    let num_path = dir.join("num.html");
    fs::write(&num_path, &num_bytes).unwrap();
    let mut s_num = Session::open_file(&num_path, ProcessSaveGate::new(), &ops).unwrap();
    assert!(!s_num.is_name_reading_editable());
    assert!(s_num.edit_name_reading("修正").is_err());
    assert!(!s_num.dirty());

    // 4. Whole-sheet read-only (`formatVersion: "9.9.9"`)
    let orig_str = String::from_utf8(blank).unwrap();
    let ro_bytes = orig_str.replacen("\"1.0.0\"", "\"9.9.9\"", 1).into_bytes();
    let ro_path = dir.join("ro.html");
    fs::write(&ro_path, &ro_bytes).unwrap();
    let mut s_ro = Session::open_file(&ro_path, ProcessSaveGate::new(), &ops).unwrap();
    assert!(!s_ro.is_name_reading_editable());
    assert!(s_ro.edit_name_reading("修正").is_err());
    assert!(!s_ro.dirty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nr_06_name_reading_recovery_crash_and_legacy_draft2_compat() {
    let dir = temp_dir("nr06");
    let ops = WindowsSaveOps;

    // Part A: nameReading-only edit -> RecoveryStore -> restart -> recover -> save_as -> reload.
    let orig_path = dir.join("orig.html");
    let orig_html = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr06-a")).unwrap();
    fs::write(&orig_path, &orig_html).unwrap();
    let orig_sha = Sha256Digest::of(&orig_html);

    let mut s1 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    s1.edit_name_reading("しろがね はなこ").unwrap();
    assert!(s1.dirty());
    let mut rec_store = RecoveryStore::open(dir.join("rec-a")).unwrap();
    let cp = s1.save_recovery_checkpoint(&mut rec_store).unwrap();

    let mut s2 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    s2.apply_recovered_checkpoint(&cp).unwrap();
    assert!(s2.dirty());
    assert_eq!(s2.name_reading_value(), Some("しろがね はなこ"));
    let saved_a = dir.join("saved_a.html");
    s2.save_as(&saved_a, &SaveDestination::New, &ops).unwrap();
    assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);
    let reloaded_a = load_character_sheet(fs::read(&saved_a).unwrap()).unwrap();
    assert_eq!(reloaded_a.name_reading_value(), Some("しろがね はなこ"));

    // Part B: Combined edit (name + nameReading + profile + status) -> recovery -> save_as -> reload.
    let mut s3 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    s3.edit_name("白銀 花子").unwrap();
    s3.edit_name_reading("しろがね　はなこ").unwrap();
    s3.edit_profile_field(ProfileField::BasicSettings, "複合編集")
        .unwrap();
    s3.edit_status_rank(StatusField::Strength, StatusRank::A)
        .unwrap();
    let mut rec_store_b = RecoveryStore::open(dir.join("rec-b")).unwrap();
    let cp_b = s3.save_recovery_checkpoint(&mut rec_store_b).unwrap();

    let mut s4 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    s4.apply_recovered_checkpoint(&cp_b).unwrap();
    let saved_b = dir.join("saved_b.html");
    s4.save_as(&saved_b, &SaveDestination::New, &ops).unwrap();
    let reloaded_b = load_character_sheet(fs::read(&saved_b).unwrap()).unwrap();
    assert_eq!(reloaded_b.name_value(), Some("白銀 花子"));
    assert_eq!(reloaded_b.name_reading_value(), Some("しろがね　はなこ"));
    assert_eq!(
        reloaded_b.profile_value(ProfileField::BasicSettings),
        Some("複合編集")
    );
    assert_eq!(
        reloaded_b.status_rank(StatusField::Strength),
        Some(StatusRank::A)
    );

    // Part C: Existing SSSE-DRAFT-2 checkpoint WITHOUT `name_reading=` line MUST preserve
    //         baseline's existing `nameReading` (never erase it!), while SSSE-DRAFT-1 stays rejected.
    let orig_with_nr_path = dir.join("orig_nr.html");
    let orig_with_nr = create_blank_sheet_html_with_name_reading(
        DEFAULT_MINIMAL_WEBP_ICON,
        &inputs("nr06-c"),
        Some("きぞん の よみ"),
    )
    .unwrap();
    fs::write(&orig_with_nr_path, &orig_with_nr).unwrap();

    let mut s5 = Session::open_file(&orig_with_nr_path, ProcessSaveGate::new(), &ops).unwrap();
    s5.edit_profile_field(ProfileField::Appearance, "旧控えから復元")
        .unwrap();
    let mut rec_store_c = RecoveryStore::open(dir.join("rec-c")).unwrap();
    let cp_full = s5.save_recovery_checkpoint(&mut rec_store_c).unwrap();
    // Strip `name_reading=` line to simulate an earlier SSSE-DRAFT-2 checkpoint!
    let older_payload: String = cp_full
        .payload
        .lines()
        .filter(|l| !l.starts_with("name_reading="))
        .collect::<Vec<_>>()
        .join("\n");
    let cp_older = rec_store_c.write_next_generation(&older_payload).unwrap();

    let mut s6 = Session::open_file(&orig_with_nr_path, ProcessSaveGate::new(), &ops).unwrap();
    s6.apply_recovered_checkpoint(&cp_older).unwrap();
    assert_eq!(s6.name_reading_value(), Some("きぞん の よみ"));
    assert_eq!(
        s6.profile_value(ProfileField::Appearance),
        Some("旧控えから復元")
    );

    let cp_v1 = rec_store_c
        .write_next_generation("SSSE-DRAFT-1\nname=\"旧形式\"")
        .unwrap();
    assert!(s6.apply_recovered_checkpoint(&cp_v1).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nr_07_new_sheet_and_markdown_roundtrip_with_and_without_name_reading() {
    let catalog = bundled_personality_catalog().unwrap();

    // 1. Blank sheet without nameReading omits key; with nameReading includes key.
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr07-blank")).unwrap();
    let sheet_blank = load_character_sheet(blank).unwrap();
    assert_eq!(sheet_blank.name_reading_state(), &NameReadingState::Absent);
    let md_without = render_ai_markdown_v2(&sheet_blank).unwrap();
    let md_without_str = String::from_utf8(md_without.clone()).unwrap();
    assert!(
        !md_without_str.contains("## 読み仮名"),
        "v2 Markdown without nameReading must stay byte-compatible with v2.3.0"
    );
    let plan_without = parse_character_markdown(&md_without, &catalog, false).unwrap();
    assert_eq!(plan_without.name_reading, None);

    // 2. Sheet with nameReading exports `## 読み仮名`, imports it, and creates new HTML with it!
    let with_nr = create_blank_sheet_html_with_name_reading(
        DEFAULT_MINIMAL_WEBP_ICON,
        &inputs("nr07-with"),
        Some("しろがね はなこ"),
    )
    .unwrap();
    let sheet_with = load_character_sheet(with_nr).unwrap();
    assert_eq!(sheet_with.name_reading_value(), Some("しろがね はなこ"));
    let md_with = render_ai_markdown_v2(&sheet_with).unwrap();
    let md_with_str = String::from_utf8(md_with.clone()).unwrap();
    assert!(md_with_str.contains("## 読み仮名"));

    let plan_with = parse_character_markdown(&md_with, &catalog, false).unwrap();
    assert!(plan_with.can_create());
    assert_eq!(plan_with.name_reading.as_deref(), Some("しろがね はなこ"));
    let created_from_md = create_sheet_html_from_markdown_plan(
        &plan_with,
        DEFAULT_MINIMAL_WEBP_ICON,
        &inputs("nr07-gen"),
    )
    .unwrap();
    let reloaded = load_character_sheet(created_from_md).unwrap();
    assert_eq!(reloaded.name_reading_value(), Some("しろがね はなこ"));

    // 3. Legacy Markdown without nameReading parses cleanly with `allow_legacy=true` and `name_reading=None`.
    let legacy_md = b"# Saga & Seeker\n\n## \xe3\x82\xad\xe3\x83\xa3\xe3\x83\xa9\xe3\x82\xaf\xe3\x82\xbf\xe3\x83\xbc\xe5\x90\x8d\n\xe6\x97\xa7\xe5\xbd\xa2\xe5\xbc\x8f\xe5\x8b\x87\xe8\x80\x85\n\n## \xe3\x82\xad\xe3\x83\xa3\xe3\x83\xa9\xe3\x82\xaf\xe3\x82\xbf\xe3\x83\xbc\xe8\xa9\xb3\xe7\xb4\xb0\n### \xe5\x9f\xba\xe6\x9c\xac\xe8\xa8\xad\xe5\xae\x9a\n\xe6\x97\xa7\xe6\x9c\xac\xe6\x96\x87\n\n## \xe6\x80\xa7\xe6\xa0\xbc\xe3\x82\xad\xe3\x83\xbc\xe3\x83\xaf\xe3\x83\xbc\xe3\x83\x89\n- \xe6\x9e\xa01: \xe5\x8b\x87\xe6\xb0\x97\n\n## \xe3\x82\xb9\xe3\x83\x86\xe3\x83\xbc\xe3\x82\xbf\xe3\x82\xb9\n- \xe7\xad\x8b\xe5\x8a\x9b: B\n- \xe8\x80\x90\xe4\xb9\x85\xe5\x8a\x9b: C\n- \xe7\x9f\xa5\xe5\x8a\x9b: D\n- \xe7\xb2\xbe\xe7\xa5\x9e\xe5\x8a\x9b: E\n- \xe7\xb4\xa0\xe6\x97\xa9\xe3\x81\x95: A\n- \xe9\x81\x8b: S\n\n## \xe3\x82\xb9\xe3\x82\xad\xe3\x83\xab\n\n## \xe6\x80\x9d\xe3\x81\x84\xe5\x87\xba\n";
    let legacy_plan = parse_character_markdown(legacy_md, &catalog, true).unwrap();
    assert_eq!(legacy_plan.name_reading, None);
    assert_eq!(legacy_plan.name, "旧形式勇者");
}

#[test]
fn nr_08_windows_web_roundtrip_and_fixture_parity() {
    let dir = temp_dir("nr08-parity");
    let ops = WindowsSaveOps;

    // Synthetic input with fixed ID/timestamp, unknown key, and mixed line endings.
    let blank = create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs("nr08-cross")).unwrap();
    let input_bytes = with_raw_data_member(&blank, "\"unknownFutureKey\": \"keep-me\"");
    let input_path = dir.join("synthetic_in.html");
    fs::write(&input_path, &input_bytes).unwrap();
    let orig_sha = Sha256Digest::of(&input_bytes);

    // 1. Windows NTFS path (open_file -> edit -> save_as)
    let mut win_session = Session::open_file(&input_path, ProcessSaveGate::new(), &ops).unwrap();
    win_session.edit_name("白銀 花子").unwrap();
    win_session.edit_name_reading("しろがね はなこ").unwrap();
    win_session
        .edit_profile_field(
            ProfileField::BasicSettings,
            "一行目\n二行目（Web⇔Windows 往復 <>&\"'）",
        )
        .unwrap();
    win_session
        .edit_status_rank(StatusField::Strength, StatusRank::S)
        .unwrap();
    let win_saved_path = dir.join("windows_out.html");
    win_session
        .save_as(&win_saved_path, &SaveDestination::New, &ops)
        .unwrap();
    let win_out = fs::read(&win_saved_path).unwrap();
    assert_eq!(Sha256Digest::of(&fs::read(&input_path).unwrap()), orig_sha);

    // 2. Portable in-memory Wasm path (open_bytes -> identical edits -> render_draft_bytes)
    let mut web_session = Session::open_bytes(
        "synthetic_in.html",
        input_bytes.clone(),
        ProcessSaveGate::new(),
    )
    .unwrap();
    web_session.edit_name("白銀 花子").unwrap();
    web_session.edit_name_reading("しろがね はなこ").unwrap();
    web_session
        .edit_profile_field(
            ProfileField::BasicSettings,
            "一行目\n二行目（Web⇔Windows 往復 <>&\"'）",
        )
        .unwrap();
    web_session
        .edit_status_rank(StatusField::Strength, StatusRank::S)
        .unwrap();
    let web_out = web_session.render_draft_bytes().unwrap();

    // Windows -> Web and Web -> Windows produce 100% byte-identical HTML!
    assert_eq!(
        win_out, web_out,
        "Windows and Web outputs must be byte-identical"
    );

    // 3. Reverse round-trip: load Web output on Windows -> edit -> reload in Web!
    let roundtrip_path = dir.join("from_web.html");
    fs::write(&roundtrip_path, &web_out).unwrap();
    let mut win_from_web =
        Session::open_file(&roundtrip_path, ProcessSaveGate::new(), &ops).unwrap();
    assert_eq!(win_from_web.name_value(), Some("白銀 花子"));
    assert_eq!(win_from_web.name_reading_value(), Some("しろがね はなこ"));
    assert_eq!(
        win_from_web.status_rank(StatusField::Strength),
        Some(StatusRank::S)
    );
    win_from_web.edit_name_reading("はくぎん はなこ").unwrap();
    let win_rt_path = dir.join("win_roundtrip.html");
    win_from_web
        .save_as(&win_rt_path, &SaveDestination::New, &ops)
        .unwrap();
    let win_rt_bytes = fs::read(&win_rt_path).unwrap();
    let web_reloaded = Session::open_bytes(
        "win_roundtrip.html",
        win_rt_bytes.clone(),
        ProcessSaveGate::new(),
    )
    .unwrap();
    assert_eq!(web_reloaded.name_value(), Some("白銀 花子"));
    assert_eq!(web_reloaded.name_reading_value(), Some("はくぎん はなこ"));
    assert!(
        String::from_utf8(win_rt_bytes)
            .unwrap()
            .contains("\"unknownFutureKey\": \"keep-me\"")
    );

    // Optional local fixture export for real-browser verification (`experiments/wasm-gpui/verify_browsers.mjs`).
    if let Some(out_dir) = std::env::var_os("SAGA_SEEKER_WASM_FIXTURE_DIR") {
        let out_dir = PathBuf::from(out_dir);
        fs::create_dir_all(&out_dir).unwrap();
        fs::write(out_dir.join("synthetic_in.html"), &input_bytes).unwrap();
        fs::write(out_dir.join("windows_expected.html"), &win_out).unwrap();
    }

    let _ = fs::remove_dir_all(&dir);
}
