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
