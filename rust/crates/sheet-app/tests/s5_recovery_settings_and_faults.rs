// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S5: Real Windows NTFS junction original-protection, two-generation crash recovery
//! integrated with `Session` (`T-SAFE-07b` / AUD-38 / AUD-82 / AUD-83), and read-only
//! v2.3.0 HKCU settings migration.

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Command;

use sheet_app::{
    AppError, AppSettings, BackgroundMode, LegacyRegistryReader, MAX_RECOVERY_PAYLOAD_BYTES,
    ProcessSaveGate, RecoveryCorruption, RecoverySlot, RecoveryStore, SaveCapability,
    SaveDestination, SaveFailure, SaveOps, Session, SettingsStore, Sha256Digest, SlotState,
    StartupDisplayMode, TargetSnapshot, ThemeMode, WindowsHkcuReader, WindowsSaveOps,
    encode_checkpoint, execute_save, parse_and_verify_checkpoint_detailed,
};
use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("saga-seeker-s5-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn default_inputs() -> NewSheetInputs {
    NewSheetInputs {
        character_id: "12345678-1234-4234-8234-123456789abc_2026-12-27".to_owned(),
        exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
    }
}

#[test]
fn s5_01_windows_junction_identity_and_save_fault_matrix() {
    let dir = temp_dir("junction");
    let orig_dir = dir.join("orig_dir");
    fs::create_dir_all(&orig_dir).unwrap();
    let orig_path = orig_dir.join("sheet.html");

    let blank_html =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs()).unwrap();
    fs::write(&orig_path, &blank_html).unwrap();

    // Create a real NTFS directory junction pointing to `orig_dir` (no admin required on Windows 11).
    let junction_dir = dir.join("junction_dir");
    let mklink_out = Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            junction_dir.to_str().unwrap(),
            orig_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run mklink /J");
    assert!(
        mklink_out.status.success(),
        "mklink /J failed: {}",
        String::from_utf8_lossy(&mklink_out.stderr)
    );
    let via_junction = junction_dir.join("sheet.html");
    assert!(via_junction.exists());

    let ops = WindowsSaveOps;
    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&orig_path, gate, &ops).expect("open orig");
    session
        .edit_profile_field(ProfileField::BasicSettings, "ジャンクション保護試験")
        .unwrap();

    // Attempting to save through the NTFS junction to the same underlying original file MUST fail!
    let snap = ops.probe_file(&via_junction);
    let dest = match snap {
        sheet_app::TargetProbe::Existing {
            identity,
            file_size,
            last_write_time,
            sha256,
        } => SaveDestination::ConfirmedOverwrite(TargetSnapshot {
            identity,
            file_size,
            last_write_time,
            sha256,
        }),
        other => panic!("expected Existing target via junction, got {other:?}"),
    };
    let err = session
        .save_as(&via_junction, &dest, &ops)
        .expect_err("saving to original via NTFS junction must be rejected");
    assert_eq!(err, SaveFailure::OriginalOverwriteRejected);

    // Original bytes untouched; draft and dirty state preserved.
    assert_eq!(fs::read(&orig_path).unwrap(), blank_html);
    assert!(session.dirty());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("ジャンクション保護試験")
    );

    let _ = Command::new("cmd")
        .args(["/C", "rmdir", junction_dir.to_str().unwrap()])
        .status();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn s5_02_two_generation_recovery_and_t_safe_07b() {
    // Child-process crash helper mode for T-SAFE-07b Condition 1 (real process termination!).
    if let (Ok(child_sheet), Ok(child_rec_dir)) = (
        std::env::var("SAGA_SEEKER_S5_CRASH_SHEET"),
        std::env::var("SAGA_SEEKER_S5_CRASH_REC_DIR"),
    ) {
        let ops = WindowsSaveOps;
        let mut child_sess =
            Session::open_file(&child_sheet, ProcessSaveGate::new(), &ops).expect("child open");
        let child_store = RecoveryStore::open(&child_rec_dir).expect("child open store");
        let cp = child_store
            .scan_latest_valid()
            .expect("child recover latest");
        child_sess
            .apply_recovered_checkpoint(&cp)
            .expect("child apply recovered");
        assert!(child_sess.dirty());
        assert!(child_sess.recovery_retained());
        assert_eq!(child_sess.name_value(), Some("復旧対象アリス"));
        assert_eq!(
            child_sess.profile_value(ProfileField::BasicSettings),
            Some("世代2: 最新の確定入力（日本語テスト）")
        );
        // Crash immediately without editing or discarding!
        std::process::exit(73);
    }

    let dir = temp_dir("recovery");
    let rec_dir = dir.join("v3-local-recovery");
    let sheet_dir = dir.join("user-sheet-dir");
    fs::create_dir_all(&sheet_dir).unwrap();

    let orig_path = sheet_dir.join("orig.html");
    let blank_html =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs()).unwrap();
    fs::write(&orig_path, &blank_html).unwrap();

    let ops = WindowsSaveOps;
    let mut store = RecoveryStore::open(&rec_dir).expect("open recovery store");
    let mut sess = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();

    // 1. Apply unsaved Japanese edits and persist 2 alternating generations in v3-dedicated dir.
    sess.edit_name("復旧対象アリス").unwrap();
    sess.edit_profile_field(ProfileField::BasicSettings, "世代1: 冒険者の記録")
        .unwrap();
    let cp1 = sess
        .save_recovery_checkpoint(&mut store)
        .expect("write gen 1");
    assert_eq!(cp1.slot, RecoverySlot::Slot0);
    assert_eq!(cp1.generation, 1);

    sess.edit_profile_field(
        ProfileField::BasicSettings,
        "世代2: 最新の確定入力（日本語テスト）",
    )
    .unwrap();
    let cp2 = sess
        .save_recovery_checkpoint(&mut store)
        .expect("write gen 2");
    assert_eq!(cp2.slot, RecoverySlot::Slot1);
    assert_eq!(cp2.generation, 2);
    // When both Slot0 (gen 1) and Slot1 (gen 2) are valid, reopening MUST select gen 2 (Slot1).
    let reopened_both = RecoveryStore::open(&rec_dir).unwrap();
    let latest_both = reopened_both
        .scan_latest_valid()
        .expect("select latest generation when both slots are valid");
    assert_eq!(latest_both.slot, RecoverySlot::Slot1);
    assert_eq!(latest_both.generation, 2);
    // Original directory untouched (only orig.html).
    assert_eq!(fs::read_dir(&sheet_dir).unwrap().count(), 1);
    assert_eq!(fs::read(&orig_path).unwrap(), blank_html);

    // 2. T-SAFE-07b Condition 1 (real isolated child process crash immediately after recovery):
    //    Remove Slot0 so Slot1 is the SOLE valid checkpoint, spawn child process that recovers
    //    into a fresh Session and immediately exits with code 73 without editing.
    let _ = fs::remove_file(store.slot_path(RecoverySlot::Slot0));
    let exe = std::env::current_exe().expect("current test exe");
    let child_status = Command::new(exe)
        .args([
            "s5_02_two_generation_recovery_and_t_safe_07b",
            "--exact",
            "--nocapture",
        ])
        .env("SAGA_SEEKER_S5_CRASH_SHEET", &orig_path)
        .env("SAGA_SEEKER_S5_CRASH_REC_DIR", &rec_dir)
        .status()
        .expect("spawn crash child");
    assert_eq!(
        child_status.code(),
        Some(73),
        "child process must simulate immediate crash (exit 73)"
    );
    // Sole valid checkpoint must STILL exist and recover identically in a new Session!
    assert!(store.slot_path(RecoverySlot::Slot1).exists());
    let restarted = RecoveryStore::open(&rec_dir).unwrap();
    let rec_after_crash = restarted
        .scan_latest_valid()
        .expect("recover after child crash");
    assert_eq!(rec_after_crash.generation, 2);
    let mut sess2 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    sess2.apply_recovered_checkpoint(&rec_after_crash).unwrap();
    assert!(sess2.dirty());
    assert!(sess2.recovery_retained());
    assert_eq!(sess2.name_value(), Some("復旧対象アリス"));
    assert_eq!(
        sess2.profile_value(ProfileField::BasicSettings),
        Some("世代2: 最新の確定入力（日本語テスト）")
    );
    // Baseline remains original blank sheet (distinct from current recovered draft).
    assert_eq!(sess2.verified_baseline().sheet().name_value(), Some(""));
    assert_eq!(fs::read(&orig_path).unwrap(), blank_html);

    // 3. T-SAFE-07b Condition 2: Next-generation write truncated mid-UTF-8 multibyte character ->
    //    falls back to Slot1 (gen 2).
    let multibyte = "SSSE-DRAFT-1\nname=\"世代3日本語マルチバイト途中切断\"";
    let full_gen3 = encode_checkpoint(
        3,
        multibyte.as_bytes(),
        Sha256Digest::of(multibyte.as_bytes()),
    );
    let truncated_gen3 = &full_gen3[..full_gen3.len() - 4];
    fs::write(restarted.slot_path(RecoverySlot::Slot0), truncated_gen3).unwrap();
    assert!(matches!(
        parse_and_verify_checkpoint_detailed(RecoverySlot::Slot0, truncated_gen3),
        Err(RecoveryCorruption::DeclaredLengthMismatch { .. })
    ));
    assert_eq!(restarted.scan_latest_valid().unwrap().generation, 2);

    // 4. AUD-82 Individual corruption checks:
    //    (a) Invalid header
    assert_eq!(
        parse_and_verify_checkpoint_detailed(RecoverySlot::Slot0, b"GARBAGE\n\npayload"),
        Err(RecoveryCorruption::InvalidHeader)
    );
    //    (b) SHA-256 mismatch (valid header + valid length + wrong digest)
    let wrong_sha = encode_checkpoint(4, b"valid utf8", Sha256Digest::of(b"different"));
    assert_eq!(
        parse_and_verify_checkpoint_detailed(RecoverySlot::Slot0, &wrong_sha),
        Err(RecoveryCorruption::Sha256Mismatch)
    );
    //    (c) Invalid UTF-8 with VALID declared length AND VALID SHA-256 (reaches UTF-8 check!)
    let invalid_utf8: &[u8] = &[0xFF, 0xFE, 0x80, 0xC3];
    let valid_sha_bad_utf8 = encode_checkpoint(4, invalid_utf8, Sha256Digest::of(invalid_utf8));
    assert_eq!(
        parse_and_verify_checkpoint_detailed(RecoverySlot::Slot0, &valid_sha_bad_utf8),
        Err(RecoveryCorruption::InvalidUtf8)
    );
    // T-SAFE-07b Condition 3: Latest gen 4 with invalid UTF-8 rejected -> presents ONLY gen 2!
    fs::write(
        restarted.slot_path(RecoverySlot::Slot0),
        &valid_sha_bad_utf8,
    )
    .unwrap();
    let rec_cond3 = restarted.scan_latest_valid().expect("present only gen 2");
    assert_eq!(rec_cond3.slot, RecoverySlot::Slot1);
    assert_eq!(rec_cond3.generation, 2);

    // 5. AUD-38 discard & retention rules with Session:
    let mut rec_store = RecoveryStore::open(&rec_dir).unwrap();
    // 5a. Save failure (original overwrite rejected) -> checkpoint MUST be retained!
    let orig_snap = match ops.probe_file(&orig_path) {
        sheet_app::TargetProbe::Existing {
            identity,
            file_size,
            last_write_time,
            sha256,
        } => SaveDestination::ConfirmedOverwrite(TargetSnapshot {
            identity,
            file_size,
            last_write_time,
            sha256,
        }),
        other => panic!("unexpected probe: {other:?}"),
    };
    let fail_res = sess2.save_as(&orig_path, &orig_snap, &ops);
    assert!(fail_res.is_err());
    sess2
        .reconcile_recovery_after_save(&mut rec_store, &fail_res)
        .unwrap();
    assert!(rec_store.scan_latest_valid().is_some());

    // 5b. Delayed/stale save result (subsequent edit before applying save result) -> checkpoint retained!
    let stale_out = sheet_dir.join("stale_out.html");
    let req = sess2.begin_save(&stale_out, SaveDestination::New).unwrap();
    let pinned_gen = req.saved_generation();
    let exec_res = execute_save(req, |_| pinned_gen, &ops);
    sess2
        .edit_profile_field(ProfileField::BasicSettings, "保存結果適用前の後続編集")
        .unwrap();
    let delayed_outcome = sess2.apply_save_result(exec_res);
    assert!(matches!(
        delayed_outcome,
        Ok(sheet_app::SaveOutcome::Saved {
            post_publish_edit_pending: true,
            ..
        })
    ));
    sess2
        .reconcile_recovery_after_save(&mut rec_store, &delayed_outcome)
        .unwrap();
    assert!(sess2.recovery_retained());
    assert!(rec_store.scan_latest_valid().is_some());

    // 5c. SaveUncertain outcome -> checkpoint retained!
    let uncertain_res: Result<sheet_app::SaveOutcome, SaveFailure> = Err(SaveFailure::Uncertain {
        cause: "simulated uncertain".to_owned(),
        preserved_paths: vec![],
    });
    sess2
        .reconcile_recovery_after_save(&mut rec_store, &uncertain_res)
        .unwrap();
    assert!(rec_store.scan_latest_valid().is_some());

    // 5d. Verified Stage 8 save (no post-publish edits) -> checkpoint discarded!
    let clean_out = sheet_dir.join("clean_out.html");
    let ok_res = sess2.save_as(&clean_out, &SaveDestination::New, &ops);
    assert!(matches!(ok_res, Ok(sheet_app::SaveOutcome::Saved { .. })));
    sess2
        .reconcile_recovery_after_save(&mut rec_store, &ok_res)
        .unwrap();
    assert!(rec_store.scan_latest_valid().is_none());

    // 5e. Explicit discard -> checkpoint discarded!
    sess2.edit_name("破棄テスト").unwrap();
    sess2.save_recovery_checkpoint(&mut rec_store).unwrap();
    assert!(rec_store.scan_latest_valid().is_some());
    sess2.discard_changes_and_recovery(&mut rec_store).unwrap();
    assert!(!sess2.dirty());
    assert!(rec_store.scan_latest_valid().is_none());

    // 5f. Undo back to VerifiedBaseline + clean close -> checkpoint discarded!
    sess2.edit_name("一時編集").unwrap();
    sess2.save_recovery_checkpoint(&mut rec_store).unwrap();
    assert!(sess2.undo().unwrap());
    assert!(!sess2.dirty());
    assert_eq!(sess2.save_capability(), SaveCapability::Available);
    sess2.finish_clean_close_recovery(&mut rec_store).unwrap();
    assert!(rec_store.scan_latest_valid().is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aud_83_unreadable_recovery_slot_protection_and_limit() {
    let dir = temp_dir("aud83");
    let rec_dir = dir.join("rec");
    let mut store = RecoveryStore::open(&rec_dir).unwrap();

    // 1. Create 2 generations: Slot0 = gen 1, Slot1 = gen 2.
    let cp1 = store.write_next_generation("gen1-content").unwrap();
    let cp2 = store.write_next_generation("gen2-latest-content").unwrap();
    assert_eq!(cp1.slot, RecoverySlot::Slot0);
    assert_eq!(cp1.generation, 1);
    assert_eq!(cp2.slot, RecoverySlot::Slot1);
    assert_eq!(cp2.generation, 2);

    // 2. Lock Slot1 exclusively (`share_mode(0)`) so Slot1 is temporarily unreadable!
    let slot1_path = store.slot_path(RecoverySlot::Slot1);
    {
        let _exclusive_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&slot1_path)
            .expect("acquire exclusive lock on Slot1");

        // Re-open store while Slot1 is locked: Slot0 is Valid(1), Slot1 MUST be Unreadable!
        let mut locked_store = RecoveryStore::open(&rec_dir).unwrap();
        let report = locked_store.scan();
        assert!(matches!(report.slot0, SlotState::Valid(ref c) if c.generation == 1));
        assert!(matches!(report.slot1, SlotState::Unreadable(_)));
        assert!(report.has_unreadable_slot());

        // Attempting to write while Slot1 is unreadable MUST fail rather than overwrite Slot1!
        let err = locked_store
            .write_next_generation("must-not-overwrite-locked-slot1")
            .expect_err("write must fail while a slot is unreadable");
        assert!(matches!(
            err,
            AppError::RecoverySlotUnreadable {
                slot: RecoverySlot::Slot1,
                ..
            }
        ));
    } // Exclusive lock released here!

    // 3. After lock release, reopening or writing discovers Slot1 (gen 2), writes gen 3 into Slot0,
    //    preserves Slot1 (gen 2) untouched, and never regresses/duplicates generation numbers!
    let mut unlocked_store = RecoveryStore::open(&rec_dir).unwrap();
    let report_after = unlocked_store.scan();
    assert!(!report_after.has_unreadable_slot());
    assert_eq!(report_after.latest_valid().unwrap().generation, 2);

    let cp3 = unlocked_store
        .write_next_generation("gen3-after-unlock")
        .expect("write gen 3 after unlock");
    assert_eq!(cp3.slot, RecoverySlot::Slot0);
    assert_eq!(cp3.generation, 3);
    // Slot1 still holds gen 2 untouched!
    let final_report = unlocked_store.scan();
    assert!(
        matches!(final_report.slot1, SlotState::Valid(ref c) if c.generation == 2 && c.payload == "gen2-latest-content")
    );
    assert!(
        matches!(final_report.slot0, SlotState::Valid(ref c) if c.generation == 3 && c.payload == "gen3-after-unlock")
    );

    // 4. Payload exceeding MAX_RECOVERY_PAYLOAD_BYTES (16 MiB + 1) is rejected while keeping existing checkpoints!
    let oversized = "a".repeat(MAX_RECOVERY_PAYLOAD_BYTES + 1);
    assert!(unlocked_store.write_next_generation(&oversized).is_err());
    assert_eq!(unlocked_store.scan_latest_valid().unwrap().generation, 3);

    let _ = fs::remove_dir_all(&dir);
}

struct IsolatedHkcuKey {
    base_key: String,
}

impl IsolatedHkcuKey {
    fn create(tag: &str) -> Self {
        let base_key = format!(
            r"Software\SagaSeekerSkillEditorTest\r3-s5-{tag}-{}",
            std::process::id()
        );
        Self { base_key }
    }

    fn set_str(&self, sub: &str, name: &str, val: &str) {
        let full = format!(r"HKCU\{}\{sub}", self.base_key);
        let status = Command::new("reg.exe")
            .args(["add", &full, "/v", name, "/t", "REG_SZ", "/d", val, "/f"])
            .status()
            .expect("reg.exe add");
        assert!(status.success(), "reg.exe add failed for {full}\\{name}");
    }
}

impl Drop for IsolatedHkcuKey {
    fn drop(&mut self) {
        let full = format!(r"HKCU\{}", self.base_key);
        let _ = Command::new("reg.exe")
            .args(["delete", &full, "/f"])
            .status();
    }
}

struct DeniedRegistryReader;
impl LegacyRegistryReader for DeniedRegistryReader {
    fn read_string(&self, _subkey: &str, _value_name: &str) -> Result<Option<String>, String> {
        Err("ERROR_ACCESS_DENIED".to_owned())
    }
}

#[test]
fn s5_03_settings_migration_hkcu_readonly_and_fallbacks() {
    let dir = temp_dir("settings");
    let v3_path = dir.join("v3-settings.ini");
    let store = SettingsStore::new(&v3_path);

    // 1. Isolated real Windows HKCU read-only migration when v3 is unset.
    let hkcu = IsolatedHkcuKey::create("migrate");
    hkcu.set_str("appearance", "theme", "dark");
    hkcu.set_str("appearance", "basic_background", "image");
    hkcu.set_str("window", "startup_display", "maximized");
    let reader = WindowsHkcuReader::with_base_key(&hkcu.base_key);

    let migrated = store.load_with_legacy_migration(&reader);
    assert_eq!(
        migrated,
        AppSettings {
            theme: ThemeMode::Dark,
            basic_background: BackgroundMode::Image,
            startup_display: StartupDisplayMode::Maximized,
        }
    );

    // 2. Corrupt HKCU values fall back to defaults WITHOUT writing back to HKCU!
    hkcu.set_str("appearance", "theme", "invalid_corrupt_theme");
    hkcu.set_str("appearance", "basic_background", "bad_bg");
    hkcu.set_str("window", "startup_display", "bad_window");
    let fallback = store.load_with_legacy_migration(&reader);
    assert_eq!(fallback, AppSettings::default());
    assert_eq!(
        reader
            .read_string("appearance", "theme")
            .unwrap()
            .as_deref(),
        Some("invalid_corrupt_theme")
    );

    // 3. v3 existing values always take precedence over HKCU and persist across restart.
    hkcu.set_str("appearance", "theme", "dark");
    let v3_prefs = AppSettings {
        theme: ThemeMode::HighContrast,
        basic_background: BackgroundMode::None,
        startup_display: StartupDisplayMode::Windowed,
    };
    store.save_v3(&v3_prefs).expect("save v3 settings");
    let reloaded_store = SettingsStore::new(&v3_path);
    let after_restart = reloaded_store.load_with_legacy_migration(&reader);
    assert_eq!(after_restart, v3_prefs);

    // 4. Access-denied registry falls back cleanly to defaults when v3 is unset.
    let unset_store = SettingsStore::new(dir.join("unset-v3.ini"));
    assert_eq!(
        unset_store.load_with_legacy_migration(&DeniedRegistryReader),
        AppSettings::default()
    );

    let _ = fs::remove_dir_all(&dir);
}

fn aud82_rich_synthetic_html() -> Vec<u8> {
    concat!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n",
        "<h1 id=\"name-value\">原本A名前</h1>\r\n",
        "<img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n",
        "<section id=\"detail\">\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Basic Settings\">基本A</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Background\">旅人</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">探索</div>\r\n",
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
        "<ul id=\"skills-value\">",
        "<li data-skill-id=\"sk1\" data-skill-name=\"剣技\" data-skill-type=\"\" data-skill-description=\"基本斬撃\">剣技</li>",
        "<li data-skill-id=\"\" data-skill-name=\"空ID技\" data-skill-type=\"\" data-skill-description=\"修復対象\">空ID技</li>",
        "<li data-skill-id=\"def1\" data-skill-name=\"規定技\" data-skill-type=\"攻撃\" data-skill-description=\"保護対象\">規定技</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\">",
        "<li data-memory-id=\"m0\" data-memory-title=\"記憶0\" data-memory-summary=\"s0\" data-memory-location=\"l0\" data-memory-intent=\"i0\" data-memory-outcome=\"o0\" data-memory-tags=\"[&quot;t0&quot;]\">記憶0</li>",
        "<li data-memory-id=\"m1\" data-memory-title=\"記憶1\" data-memory-summary=\"s1\" data-memory-location=\"l1\" data-memory-intent=\"i1\" data-memory-outcome=\"o1\" data-memory-tags=\"[&quot;t1&quot;]\">記憶1</li>",
        "<li data-memory-id=\"m2\" data-memory-title=\"記憶2\" data-memory-summary=\"s2\" data-memory-location=\"l2\" data-memory-intent=\"i2\" data-memory-outcome=\"o2\" data-memory-tags=\"[&quot;t2&quot;]\">記憶2</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-27T00:00:00Z\",\"data\":{",
        "\"name\":\"原本A名前\",",
        "\"profile\":{\"basicSettings\":\"基本A\",\"appearance\":\"黒髪\",\"personality\":\"冷静\",\"speechStyle\":\"丁寧\",\"background\":\"旅人\",\"talentsAndRole\":\"探索\",\"otherFeatures\":\"\"},",
        "\"status\":{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"},",
        "\"icon\":{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"},",
        "\"skills\":[",
        "{\"id\":\"sk1\",\"name\":\"剣技\",\"type\":\"\",\"key\":\"\",\"description\":\"基本斬撃\"},",
        "{\"id\":\"\",\"name\":\"空ID技\",\"type\":\"\",\"key\":\"\",\"description\":\"修復対象\"},",
        "{\"id\":\"def1\",\"name\":\"規定技\",\"type\":\"攻撃\",\"key\":\"def_slash\",\"description\":\"保護対象\"}",
        "],",
        "\"personalities\":[{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}],",
        "\"memories\":[",
        "{\"id\":\"m0\",\"title\":\"記憶0\",\"summary\":\"s0\",\"location\":\"l0\",\"intent\":\"i0\",\"outcome\":\"o0\",\"tags\":[\"t0\"],\"isPlaceholder\":false},",
        "{\"id\":\"m1\",\"title\":\"記憶1\",\"summary\":\"s1\",\"location\":\"l1\",\"intent\":\"i1\",\"outcome\":\"o1\",\"tags\":[\"t1\"],\"isPlaceholder\":false},",
        "{\"id\":\"m2\",\"title\":\"記憶2\",\"summary\":\"s2\",\"location\":\"l2\",\"intent\":\"i2\",\"outcome\":\"o2\",\"tags\":[\"t2\"],\"isPlaceholder\":false}",
        "]",
        "}}\r\n</script>\r\n</body>\n</html>\r\n"
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn aud_82_full_session_edit_recovery_and_baseline_validation() {
    use sheet_core::{
        MemoryField, PersonalityKeywordRecord, SkillKind, StatusField, StatusRank,
        load_character_sheet,
    };

    // Child-process branch for non-name/non-profile immediate crash after recovery (T-SAFE-07b Cond 1).
    if let (Ok(sheet_env), Ok(rec_env)) = (
        std::env::var("SAGA_SEEKER_AUD82_CRASH_SHEET"),
        std::env::var("SAGA_SEEKER_AUD82_CRASH_REC_DIR"),
    ) {
        let ops = WindowsSaveOps;
        let store = RecoveryStore::open(&rec_env).expect("child open recovery store");
        let latest = store.scan_latest_valid().expect("child scan latest");
        let mut sess =
            Session::open_file(&sheet_env, ProcessSaveGate::new(), &ops).expect("child open sheet");
        sess.apply_recovered_checkpoint(&latest)
            .expect("child apply checkpoint");
        assert!(sess.dirty());
        assert!(sess.recovery_retained());
        assert_eq!(sess.name_value(), Some("原本A名前"));
        assert_eq!(sess.status_rank(StatusField::Strength), Some(StatusRank::S));
        std::process::exit(73);
    }

    let dir = temp_dir("aud82-full-recovery");
    let sheet_dir = dir.join("sheet");
    fs::create_dir_all(&sheet_dir).unwrap();
    let ops = WindowsSaveOps;

    let orig_html = aud82_rich_synthetic_html();
    let orig_path = sheet_dir.join("orig.html");
    fs::write(&orig_path, &orig_html).unwrap();
    let orig_sha = Sha256Digest::of(&orig_html);

    // 1. Individual edits across EVERY Session editing API (without changing name/profile for non-name/profile cases).
    // (a) Name only
    {
        let rec_dir = dir.join("rec-name");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_name("名前単独変更").unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.name_value(), Some("名前単独変更"));
        assert!(r.dirty());
        assert!(r.recovery_retained());
    }

    // (b) Profile field only
    {
        let rec_dir = dir.join("rec-profile");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_profile_field(ProfileField::Appearance, "銀髪に更新")
            .unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.name_value(), Some("原本A名前"));
        assert_eq!(
            r.profile_value(ProfileField::Appearance),
            Some("銀髪に更新")
        );
        assert!(r.dirty());
        assert!(r.recovery_retained());
    }

    // (c) Status rank ONLY + clean-close retention + real child-process crash (exit 73) + restart recovery
    {
        let rec_dir = dir.join("rec-status");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_status_rank(StatusField::Strength, StatusRank::S)
            .unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();

        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.name_value(), Some("原本A名前"));
        assert_eq!(r.profile_value(ProfileField::BasicSettings), Some("基本A"));
        assert_eq!(r.status_rank(StatusField::Strength), Some(StatusRank::S));
        assert!(r.dirty());
        assert!(r.recovery_retained());
        assert_eq!(r.verified_baseline().sha256(), orig_sha);
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);

        // Clean close must NOT delete sole checkpoint while unsaved status edit is active.
        let mut store_close = RecoveryStore::open(&rec_dir).unwrap();
        r.finish_clean_close_recovery(&mut store_close).unwrap();
        assert!(store_close.slot_path(cp.slot).exists());

        // Real isolated child process recovers status-only checkpoint and exits immediately (73).
        let exe = std::env::current_exe().expect("current test exe");
        let child_status = Command::new(exe)
            .args([
                "aud_82_full_session_edit_recovery_and_baseline_validation",
                "--exact",
                "--nocapture",
            ])
            .env("SAGA_SEEKER_AUD82_CRASH_SHEET", &orig_path)
            .env("SAGA_SEEKER_AUD82_CRASH_REC_DIR", &rec_dir)
            .status()
            .expect("spawn status-only crash child");
        assert_eq!(child_status.code(), Some(73));

        // Restart again after child crash and recover identical status-only edit.
        let reopened_store = RecoveryStore::open(&rec_dir).unwrap();
        let after_crash = reopened_store.scan_latest_valid().unwrap();
        let mut r2 = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r2.apply_recovered_checkpoint(&after_crash).unwrap();
        assert_eq!(r2.status_rank(StatusField::Strength), Some(StatusRank::S));
        assert!(r2.dirty());
        assert!(r2.recovery_retained());
    }

    // (d) Original skill name & description only
    {
        let rec_dir = dir.join("rec-skill");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_original_skill(0, "改・剣技", "強化斬撃", false)
            .unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.skills()[0].id.as_deref(), Some("sk1"));
        assert_eq!(r.skills()[0].name.as_deref(), Some("改・剣技"));
        assert_eq!(r.skills()[0].description.as_deref(), Some("強化斬撃"));
        assert!(r.dirty());
    }

    // (e) Original skill with confirmed ID repair only
    {
        let rec_dir = dir.join("rec-skill-repair");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_original_skill(1, "修復済み技", "ID修復説明", true)
            .unwrap();
        let expected_id = s.skills()[1].id.clone();
        assert_eq!(expected_id.as_deref(), Some("sk2"));
        assert_eq!(s.skills()[1].kind, SkillKind::Original);

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.skills()[1].id, expected_id);
        assert_eq!(r.skills()[1].kind, SkillKind::Original);
        assert_eq!(r.skills()[1].name.as_deref(), Some("修復済み技"));
        assert_eq!(r.skills()[1].description.as_deref(), Some("ID修復説明"));
        assert!(r.dirty());
    }

    // (f) Personality keywords only
    {
        let rec_dir = dir.join("rec-personalities");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let new_p = vec![
            PersonalityKeywordRecord {
                id: 1,
                name: "慎重".to_owned(),
                keyword_type: "長所".to_owned(),
                karma: "+1".to_owned(),
            },
            PersonalityKeywordRecord {
                id: 2,
                name: "勇敢".to_owned(),
                keyword_type: "長所".to_owned(),
                karma: "+1".to_owned(),
            },
        ];
        s.set_personalities(new_p.clone()).unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.personalities(), new_p.as_slice());
        assert!(r.dirty());
    }

    // (g) Memory body edit + memory reorder only
    {
        let rec_dir = dir.join("rec-memories");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_memory_field(2, MemoryField::Title, "記憶2・改")
            .unwrap();
        s.edit_memory_field(2, MemoryField::Summary, "要約2・改")
            .unwrap();
        s.move_memory(2, 0).unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        let ids: Vec<&str> = r.memories().iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["m2", "m0", "m1"]);
        assert_eq!(r.memories()[0].title, "記憶2・改");
        assert_eq!(r.memories()[0].summary, "要約2・改");
        assert!(r.dirty());
    }

    // 2. Combined multi-section edit -> recover -> save_as -> reload -> HTML & JSON match!
    {
        let rec_dir = dir.join("rec-combined");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_name("複合復旧キャラ").unwrap();
        s.edit_profile_field(ProfileField::Background, "複合背景")
            .unwrap();
        s.edit_status_rank(StatusField::Intelligence, StatusRank::S)
            .unwrap();
        s.edit_original_skill(0, "複合剣技", "複合説明", false)
            .unwrap();
        s.edit_original_skill(1, "複合修復技", "修復後説明", true)
            .unwrap();
        s.set_personalities(vec![
            PersonalityKeywordRecord {
                id: 10,
                name: "誠実".to_owned(),
                keyword_type: "長所".to_owned(),
                karma: "+1".to_owned(),
            },
            PersonalityKeywordRecord {
                id: 11,
                name: "頑固".to_owned(),
                keyword_type: "短所".to_owned(),
                karma: "-1".to_owned(),
            },
        ])
        .unwrap();
        s.edit_memory_field(1, MemoryField::Outcome, "複合結末")
            .unwrap();
        s.move_memory(1, 0).unwrap();

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();

        let mut r = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert!(r.dirty());
        assert!(r.recovery_retained());
        assert_eq!(r.name_value(), Some("複合復旧キャラ"));
        assert_eq!(r.profile_value(ProfileField::Background), Some("複合背景"));
        assert_eq!(
            r.status_rank(StatusField::Intelligence),
            Some(StatusRank::S)
        );
        assert_eq!(r.skills()[0].name.as_deref(), Some("複合剣技"));
        assert_eq!(r.skills()[1].id.as_deref(), Some("sk2"));
        assert_eq!(r.skills()[1].kind, SkillKind::Original);
        assert_eq!(r.personalities().len(), 2);
        assert_eq!(r.personalities()[0].name, "誠実");
        assert_eq!(r.memories()[0].id, "m1");
        assert_eq!(r.memories()[0].outcome, "複合結末");

        // Save recovered state to new destination and verify reloaded HTML & JSON match.
        let saved_path = sheet_dir.join("recovered-saved.html");
        let outcome = r.save_as(&saved_path, &SaveDestination::New, &ops);
        assert!(outcome.is_ok(), "save recovered state failed: {outcome:?}");
        r.reconcile_recovery_after_save(&mut store, &outcome)
            .unwrap();
        assert!(!r.dirty());
        assert!(!r.recovery_retained());
        assert!(store.scan_latest_valid().is_none());

        let saved_bytes = fs::read(&saved_path).unwrap();
        let reloaded = load_character_sheet(saved_bytes.clone()).unwrap();
        assert_eq!(reloaded.name_value(), Some("複合復旧キャラ"));
        assert_eq!(
            reloaded.profile_value(ProfileField::Background),
            Some("複合背景")
        );
        assert_eq!(
            reloaded.status_rank(StatusField::Intelligence),
            Some(StatusRank::S)
        );
        assert_eq!(reloaded.skills()[0].name.as_deref(), Some("複合剣技"));
        assert_eq!(reloaded.skills()[1].id.as_deref(), Some("sk2"));
        assert_eq!(reloaded.personalities().len(), 2);
        assert_eq!(reloaded.personalities()[1].keyword.name, "頑固");
        assert_eq!(reloaded.memories()[0].record.id, "m1");
        assert_eq!(reloaded.memories()[0].record.outcome, "複合結末");
        let saved_text = String::from_utf8_lossy(&saved_bytes);
        assert!(saved_text.contains("data-skill-id=\"sk2\""));
        assert!(saved_text.contains("data-memory-outcome=\"複合結末\""));
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);
    }

    // 3. Baseline mismatch (different / externally updated original), legacy SSSE-DRAFT-1 rejection,
    //    and atomic rejection on mid-payload invalid field (preserving live state & valid checkpoint).
    {
        let rec_dir = dir.join("rec-validation");
        let mut s = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        s.edit_status_rank(StatusField::Luck, StatusRank::E)
            .unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();

        // (a) Different sheet / externally updated original MUST be rejected without mutating Session.
        let other_path = sheet_dir.join("other.html");
        let other_html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs()).unwrap();
        fs::write(&other_path, &other_html).unwrap();
        let mut other_sess = Session::open_file(&other_path, ProcessSaveGate::new(), &ops).unwrap();
        let gen_before = other_sess.generation();
        assert!(other_sess.apply_recovered_checkpoint(&cp).is_err());
        assert!(!other_sess.dirty());
        assert!(!other_sess.recovery_retained());
        assert_eq!(other_sess.generation(), gen_before);
        assert!(store.slot_path(cp.slot).exists());

        // (b) Legacy SSSE-DRAFT-1 lacks baseline_sha256 -> explicitly rejected without mutating Session.
        let legacy_cp = sheet_app::RecoveredCheckpoint {
            slot: RecoverySlot::Slot0,
            generation: 1,
            payload: "SSSE-DRAFT-1\nname=\"旧形式\"".to_owned(),
            sha256: Sha256Digest::of(
                b"SSSE-DRAFT-1\nname=\"\xe6\x97\xa7\xe5\xbd\xa2\xe5\xbc\x8f\"",
            ),
        };
        let mut target = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let gen_t = target.generation();
        assert!(target.apply_recovered_checkpoint(&legacy_cp).is_err());
        assert_eq!(target.name_value(), Some("原本A名前"));
        assert!(!target.dirty());
        assert_eq!(target.generation(), gen_t);

        // (c) Partially corrupt SSSE-DRAFT-2 (valid baseline + valid name edit, then invalid status rank):
        //     MUST fail atomically without applying the earlier name edit!
        let bad_payload = cp
            .payload
            .replace("name=\"原本A名前\"", "name=\"途中変更\"")
            .replace("status.luck=E", "status.luck=INVALID_RANK");
        let bad_cp = sheet_app::RecoveredCheckpoint {
            slot: cp.slot,
            generation: cp.generation,
            sha256: Sha256Digest::of(bad_payload.as_bytes()),
            payload: bad_payload,
        };
        assert!(target.apply_recovered_checkpoint(&bad_cp).is_err());
        assert_eq!(target.name_value(), Some("原本A名前"));
        assert_eq!(target.status_rank(StatusField::Luck), Some(StatusRank::S));
        assert!(!target.dirty());
        assert!(!target.recovery_retained());
        assert_eq!(target.generation(), gen_t);
        assert!(store.slot_path(cp.slot).exists());
    }

    let _ = fs::remove_dir_all(&dir);
}
