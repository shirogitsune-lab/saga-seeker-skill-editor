// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S5: Real Windows NTFS junction original-protection, two-generation crash recovery
//! (`T-SAFE-07b` / AUD-38), and read-only v2.3.0 HKCU settings migration.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use sheet_app::{
    AppSettings, BackgroundMode, LegacyRegistryReader, ProcessSaveGate, RecoverySlot,
    RecoveryStore, SaveDestination, SaveFailure, SaveOps, Session, SettingsStore,
    StartupDisplayMode, TargetSnapshot, ThemeMode, WindowsHkcuReader, WindowsSaveOps,
    encode_checkpoint,
};
use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("saga-seeker-s5-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn s5_01_windows_junction_identity_and_save_fault_matrix() {
    let dir = temp_dir("junction");
    let orig_dir = dir.join("orig_dir");
    fs::create_dir_all(&orig_dir).unwrap();
    let orig_path = orig_dir.join("sheet.html");

    let inputs = NewSheetInputs {
        character_id: "12345678-1234-4234-8234-123456789abc_2026-12-27".to_owned(),
        exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
    };
    let blank_html = Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &inputs).unwrap();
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

    // Clean up junction cleanly before removing directory.
    let _ = Command::new("cmd")
        .args(["/C", "rmdir", junction_dir.to_str().unwrap()])
        .status();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn s5_02_two_generation_recovery_and_t_safe_07b() {
    let dir = temp_dir("recovery");
    let rec_dir = dir.join("v3-local-recovery");
    let sheet_dir = dir.join("user-sheet-dir");
    fs::create_dir_all(&sheet_dir).unwrap();

    // 1. Alternating 2-generation writes in v3-dedicated local directory (never touches sheet_dir).
    let mut store = RecoveryStore::open(&rec_dir).expect("open recovery store");
    let cp1 = store
        .write_next_generation("世代1: 冒険者の記録")
        .expect("write gen 1");
    assert_eq!(cp1.slot, RecoverySlot::Slot0);
    assert_eq!(cp1.generation, 1);
    assert_eq!(fs::read_dir(&sheet_dir).unwrap().count(), 0);

    let cp2 = store
        .write_next_generation("世代2: 最新の確定入力（日本語テスト）")
        .expect("write gen 2");
    assert_eq!(cp2.slot, RecoverySlot::Slot1);
    assert_eq!(cp2.generation, 2);
    assert_eq!(store.scan_latest_valid().unwrap().generation, 2);

    // 2. T-SAFE-07b Condition 1:
    //    Immediately after recovery (no edits), crash again -> sole valid checkpoint is NOT
    //    deleted upon recovery, so restart recovers the exact same content!
    let _ = fs::remove_file(store.slot_path(RecoverySlot::Slot0)); // Leave ONLY Slot1 as sole valid checkpoint
    let restarted_1 = RecoveryStore::open(&rec_dir).expect("reopen after crash 1");
    let rec_1 = restarted_1
        .scan_latest_valid()
        .expect("recover sole valid checkpoint");
    assert_eq!(rec_1.generation, 2);
    assert_eq!(rec_1.payload, "世代2: 最新の確定入力（日本語テスト）");
    assert!(
        restarted_1.slot_path(RecoverySlot::Slot1).exists(),
        "AUD-38: recovery must NOT delete sole valid checkpoint"
    );
    // Crash again immediately without editing -> second restart still recovers gen 2!
    let restarted_2 = RecoveryStore::open(&rec_dir).expect("reopen after crash 2");
    let rec_2 = restarted_2
        .scan_latest_valid()
        .expect("recover same checkpoint after second crash");
    assert_eq!(rec_2, rec_1);

    // 3. T-SAFE-07b Condition 2:
    //    Next-generation write (gen 3 -> Slot0) is truncated mid-multibyte UTF-8 character ->
    //    declared-length mismatch and invalid UTF-8 rejected, falling back to Slot1 (gen 2)!
    let multibyte = "世代3: 日本語マルチバイト途中切断試験";
    let full_gen3 = encode_checkpoint(3, multibyte.as_bytes(), cp2.sha256);
    // Cut inside the multibyte UTF-8 sequence near the end
    let truncated_gen3 = &full_gen3[..full_gen3.len() - 4];
    fs::write(restarted_2.slot_path(RecoverySlot::Slot0), truncated_gen3).unwrap();

    let restarted_3 = RecoveryStore::open(&rec_dir).expect("reopen after truncated gen 3");
    let rec_3 = restarted_3
        .scan_latest_valid()
        .expect("fallback to gen 2 on truncated gen 3");
    assert_eq!(rec_3.slot, RecoverySlot::Slot1);
    assert_eq!(rec_3.generation, 2);
    assert_eq!(rec_3.payload, "世代2: 最新の確定入力（日本語テスト）");

    // 4. T-SAFE-07b Condition 3:
    //    Latest generation (gen 4 -> Slot0) has corrupted header or invalid UTF-8 ->
    //    rejects corrupted latest slot and presents ONLY valid previous generation (gen 2)!
    let bad_utf8_payload: &[u8] = &[0xFF, 0xFE, 0x80, 0xC3];
    let bad_header_gen4 = format!(
        "SSSE-V3-RECOVERY-1\ngeneration=4\npayload_len={}\nsha256=0000000000000000000000000000000000000000000000000000000000000000\n\n",
        bad_utf8_payload.len()
    );
    let mut bad_bytes = bad_header_gen4.into_bytes();
    bad_bytes.extend_from_slice(bad_utf8_payload);
    fs::write(restarted_3.slot_path(RecoverySlot::Slot0), &bad_bytes).unwrap();

    let restarted_4 = RecoveryStore::open(&rec_dir).expect("reopen after corrupt gen 4");
    let rec_4 = restarted_4
        .scan_latest_valid()
        .expect("present only valid gen 2");
    assert_eq!(rec_4.slot, RecoverySlot::Slot1);
    assert_eq!(rec_4.generation, 2);

    // 5. AUD-38 explicit discard removes checkpoints cleanly.
    let mut store_final = restarted_4;
    store_final.discard_all().expect("explicit discard");
    assert!(store_final.scan_latest_valid().is_none());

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
    // Confirm v2.3.0 HKCU still has the exact untouched corrupt strings (read-only guarantee!).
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
