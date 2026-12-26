// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S1-01, S1-02, S1-03a..d, and S1-05 real Windows NTFS acceptance tests.

#![cfg(windows)]

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sheet_app::{
    ProcessSaveGate, SaveCapability, SaveDestination, SaveFailure, SaveOps, SaveOutcome, SaveStage,
    Session, Sha256Digest, TargetProbe, TargetSnapshot, WindowsSaveOps,
};
use sheet_core::{ProfileField, SectionName, Severity, load_character_sheet};

static DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ssse-r3-s1-{tag}-{pid}-{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn synthetic_s1_html(name_html: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html>\r\n\
         <html lang=\"ja\">\n\
         <head><meta charset=\"UTF-8\"><title>S1 Synthetic</title></head>\r\n\
         <body>\n\
         <h1 id=\"name-value\">{name_html}</h1>\r\n\
         <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n\
         <section id=\"detail\">\r\n\
           <div class=\"tab-content\" data-tab-key=\"Basic Settings\">初期値A<br>二行目</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧語</div>\r\n\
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
               \"basicSettings\": \"初期値A\\n二行目\",\r\n\
               \"appearance\": \"黒髪\",\n\
               \"personality\": \"冷静\",\r\n\
               \"speechStyle\": \"丁寧語\",\n\
               \"background\": \"記録者\",\r\n\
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
             \"memories\": []\n\
           }}\r\n\
         }}\n\
         </script>\r\n\
         </body>\n\
         </html>\r\n"
    )
    .into_bytes()
}

#[test]
fn s1_01_and_s1_02_open_edit_save_as_and_verify_on_real_ntfs() {
    let dir = TempDir::new("s1-01-02");
    let path_a = dir.path().join("original_a.html");
    let path_b = dir.path().join("saved_b.html");
    let raw_a = synthetic_s1_html("意図的不一致の名前");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).expect("write A");

    let ops = WindowsSaveOps;
    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&path_a, gate, &ops).expect("open A");

    // S1-01 checks
    let name_diag = {
        let sheet = session.verified_baseline().sheet();
        assert!(!sheet.whole_sheet_read_only());
        assert!(sheet.is_section_editable(SectionName::Profile));
        let d = sheet
            .diagnostic_baseline()
            .section(SectionName::Name)
            .clone();
        assert!(!d.editable);
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.diagnostic_codes, vec!["json-html-mismatch"]);
        d
    };

    // S1-02: edit basicSettings to a different byte length value `b` and save to B
    let val_b = "変更後B（長い文字列</script>&<>）\n二行目B";
    session
        .edit_profile_field(ProfileField::BasicSettings, val_b)
        .expect("edit");
    assert!(session.dirty());

    let outcome = session
        .save_as(&path_b, &SaveDestination::New, &ops)
        .expect("save B");
    assert_eq!(
        outcome,
        SaveOutcome::Saved {
            dest: path_b.clone(),
            post_publish_edit_pending: false,
        }
    );
    assert!(!session.dirty());
    assert_eq!(session.last_saved_dir(), Some(dir.path()));

    // Verify A is byte-for-byte unchanged
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);

    // Reload B from disk and verify
    let bytes_b = fs::read(&path_b).expect("read B");
    let reloaded_b = load_character_sheet(bytes_b.clone()).expect("reload B");
    assert_eq!(
        reloaded_b.profile_value(ProfileField::BasicSettings),
        Some(val_b)
    );
    let str_b = std::str::from_utf8(&bytes_b).unwrap();
    assert!(str_b.contains("\"nameReading\": \"てすとぼうけんしゃ\",\r\n"));
    assert_eq!(
        reloaded_b.diagnostic_baseline().section(SectionName::Name),
        &name_diag
    );
}

#[test]
fn s1_03a_b_c_d_continuous_saves_and_undo_redo_dirty_semantics() {
    let dir = TempDir::new("s1-03");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let path_c_unmod = dir.path().join("c_unmod.html");
    let path_c_edit = dir.path().join("c_edit.html");

    let raw_a = synthetic_s1_html("テスト冒険者");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();

    let ops = WindowsSaveOps;
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    let val_a = session
        .profile_value(ProfileField::BasicSettings)
        .unwrap()
        .to_owned();
    let val_b = "値B・別バイト長";
    let val_c = "値C・さらに長いバイト長の更新値";

    // A -> edit b -> save B
    session
        .edit_profile_field(ProfileField::BasicSettings, val_b)
        .unwrap();
    session
        .save_as(&path_b, &SaveDestination::New, &ops)
        .unwrap();
    let bytes_b = fs::read(&path_b).unwrap();
    let sha_b = Sha256Digest::of(&bytes_b);

    // S1-03a: unmodified save B -> C_unmod must match B byte-for-byte
    session
        .save_as(&path_c_unmod, &SaveDestination::New, &ops)
        .unwrap();
    let bytes_c_unmod = fs::read(&path_c_unmod).unwrap();
    assert_eq!(bytes_c_unmod, bytes_b);
    assert!(!session.dirty());
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);

    // S1-03c: after B/C_unmod save, Undo -> a (dirty=true), Redo -> b (dirty=false)
    assert!(session.undo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some(val_a.as_str())
    );
    assert!(session.dirty());
    assert!(session.redo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some(val_b)
    );
    assert!(!session.dirty());

    // S1-03b: re-edit b -> c and save C_edit; B stays b, A stays a
    session
        .edit_profile_field(ProfileField::BasicSettings, val_c)
        .unwrap();
    session
        .save_as(&path_c_edit, &SaveDestination::New, &ops)
        .unwrap();
    let reloaded_c = load_character_sheet(fs::read(&path_c_edit).unwrap()).unwrap();
    assert_eq!(
        reloaded_c.profile_value(ProfileField::BasicSettings),
        Some(val_c)
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_b).unwrap()), sha_b);
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);

    // S1-03d: after C_edit save, Undo -> b (dirty=true), Redo -> c (dirty=false)
    assert!(session.undo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some(val_b)
    );
    assert!(session.dirty());
    assert!(session.redo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some(val_c)
    );
    assert!(!session.dirty());
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
}

#[test]
fn s1_05_ntfs_original_hardlink_lock_external_update_and_new_race() {
    let dir = TempDir::new("s1-05-ntfs");
    let path_a = dir.path().join("orig_a.html");
    let path_a_hardlink = dir.path().join("orig_a_hardlink.html");
    let path_b = dir.path().join("existing_b.html");
    let path_d = dir.path().join("race_d.html");

    let raw_a = synthetic_s1_html("テスト冒険者");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();
    fs::hard_link(&path_a, &path_a_hardlink).expect("create NTFS hardlink");
    fs::write(&path_b, &raw_a).unwrap();

    let ops = WindowsSaveOps;
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "S1-05編集値")
        .unwrap();

    // 1. Direct overwrite of original A rejected (even with ConfirmedOverwrite)
    let snap_a = TargetSnapshot::from_probe(ops.probe_file(&path_a)).expect("A exists");
    assert_eq!(
        session
            .save_as(&path_a, &SaveDestination::ConfirmedOverwrite(snap_a), &ops)
            .unwrap_err(),
        SaveFailure::OriginalOverwriteRejected
    );

    // 2. Hardlink to original A rejected via NTFS volume serial + file index
    let snap_hardlink =
        TargetSnapshot::from_probe(ops.probe_file(&path_a_hardlink)).expect("hardlink exists");
    assert_eq!(
        session
            .save_as(
                &path_a_hardlink,
                &SaveDestination::ConfirmedOverwrite(snap_hardlink),
                &ops
            )
            .unwrap_err(),
        SaveFailure::OriginalOverwriteRejected
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);

    // 3. Exclusive sharing lock on B -> IndeterminateTarget (code 32), draft & Available preserved
    {
        let _lock = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&path_b)
            .expect("open exclusively");
        let err = session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap_err();
        assert!(
            matches!(err, SaveFailure::IndeterminateTarget { code: 32, .. }),
            "expected sharing violation 32, got {err:?}"
        );
    }
    assert!(session.dirty());
    assert_eq!(session.save_capability(), SaveCapability::Available);

    // 4. External update between overwrite confirmation and save -> ExternalUpdateBeforePublish
    let snap = TargetSnapshot::from_probe(ops.probe_file(&path_b)).expect("B exists");
    let external_bytes = b"external-update-content";
    fs::write(&path_b, external_bytes).unwrap();
    assert_eq!(
        session
            .save_as(&path_b, &SaveDestination::ConfirmedOverwrite(snap), &ops)
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );
    assert_eq!(fs::read(&path_b).unwrap(), external_bytes);

    // 5. Same-name file appearing at new target D right before publish -> aborted, external D intact
    struct RaceCreateD {
        target: PathBuf,
    }
    impl SaveOps for RaceCreateD {
        fn probe_file(&self, p: &Path) -> TargetProbe {
            WindowsSaveOps.probe_file(p)
        }
        fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, sheet_app::AppError> {
            WindowsSaveOps.read_bytes(p)
        }
        fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.write_temp_and_sync(d, b)
        }
        fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.allocate_backup_path(d)
        }
        fn rename_new_non_overwriting(
            &self,
            t: &Path,
            d: &Path,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.rename_new_non_overwriting(t, d)
        }
        fn replace_existing(
            &self,
            d: &Path,
            t: &Path,
            b: Option<&Path>,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.replace_existing(d, t, b)
        }
        fn remove_file(&self, p: &Path) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_file(p)
        }
        fn remove_verified_backup(
            &self,
            p: &Path,
            expected: &TargetSnapshot,
        ) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_verified_backup(p, expected)
        }
        fn path_exists(&self, p: &Path) -> bool {
            WindowsSaveOps.path_exists(p)
        }
        fn on_stage(&self, stage: SaveStage) {
            if stage == SaveStage::BeforePublish {
                fs::write(&self.target, b"concurrent-external-d").unwrap();
            }
        }
    }
    let race_ops = RaceCreateD {
        target: path_d.clone(),
    };
    assert_eq!(
        session
            .save_as(&path_d, &SaveDestination::New, &race_ops)
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );
    assert_eq!(fs::read(&path_d).unwrap(), b"concurrent-external-d");
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
}

fn get_dacl_lines(path: &Path) -> String {
    let out = Command::new("icacls")
        .arg(path)
        .output()
        .expect("run icacls query");
    assert!(
        out.status.success(),
        "icacls query failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // Strip the leading file path from the first line so only ACL entries are compared.
    let raw = String::from_utf8_lossy(&out.stdout);
    let prefix = path.to_string_lossy();
    raw.lines()
        .map(|l| l.strip_prefix(prefix.as_ref()).unwrap_or(l).trim())
        .filter(|l| !l.is_empty() && !l.starts_with("Successfully processed"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn s1_05_ntfs_restricted_dacl_inheritance_and_access_denied() {
    let dir = TempDir::new("s1-05-dacl");
    let path_a = dir.path().join("orig_a.html");
    let path_b = dir.path().join("dacl_b.html");
    let path_denied = dir.path().join("denied_c.html");
    let raw_a = synthetic_s1_html("テスト冒険者");
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();
    fs::write(&path_denied, &raw_a).unwrap();

    let user = std::env::var("USERNAME").expect("USERNAME env");

    // 1. Apply restricted explicit DACL (disable inheritance, grant current user Full Control)
    let st = Command::new("icacls")
        .arg(&path_b)
        .args(["/inheritance:r", "/grant:r", &format!("{user}:(F)")])
        .output()
        .expect("icacls restrict");
    assert!(st.status.success(), "icacls restrict failed: {st:?}");
    let dacl_before = get_dacl_lines(&path_b);

    let ops = WindowsSaveOps;
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "DACL継承テスト値")
        .unwrap();

    let snap_b = TargetSnapshot::from_probe(ops.probe_file(&path_b)).expect("dacl_b exists");
    let outcome = session
        .save_as(&path_b, &SaveDestination::ConfirmedOverwrite(snap_b), &ops)
        .expect("save over restricted DACL");
    assert!(matches!(outcome, SaveOutcome::Saved { .. }));
    let dacl_after = get_dacl_lines(&path_b);
    assert_eq!(
        dacl_before, dacl_after,
        "ReplaceFileW(dwReplaceFlags=0) must preserve restricted DACL"
    );

    // 2. Deny read access on `path_denied` -> probe_file MUST return Indeterminate(5), NOT NotFound
    let st_deny = Command::new("icacls")
        .arg(&path_denied)
        .args(["/deny", &format!("{user}:(R)")])
        .output()
        .expect("icacls deny");
    assert!(st_deny.status.success(), "icacls deny failed: {st_deny:?}");

    session
        .edit_profile_field(ProfileField::BasicSettings, "アクセス拒否テスト")
        .unwrap();
    let err = session
        .save_as(&path_denied, &SaveDestination::New, &ops)
        .unwrap_err();

    // Always restore permissions before asserting so cleanup succeeds even on failure!
    let _ = Command::new("icacls")
        .arg(&path_denied)
        .args(["/remove:d", &user])
        .output();

    assert!(
        matches!(err, SaveFailure::IndeterminateTarget { code: 5, .. }),
        "ERROR_ACCESS_DENIED(5) must be IndeterminateTarget, never NotFound; got {err:?}"
    );
    assert!(session.dirty());
    assert_eq!(session.save_capability(), SaveCapability::Available);
}

#[test]
fn s1_05_win32_non_overwriting_rename_rejects_existing_and_cancel_preserves_state() {
    let dir = TempDir::new("s1-05-rename-cancel");
    let path_a = dir.path().join("orig_a.html");
    let path_existing = dir.path().join("already_there.html");
    let raw_a = synthetic_s1_html("テスト冒険者");
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_existing, b"do-not-overwrite").unwrap();

    // 1. Direct Win32 SetFileInformationByHandle(FileRenameInfo, ReplaceIfExists=FALSE) test:
    let ops = WindowsSaveOps;
    let temp = ops.write_temp_and_sync(dir.path(), b"new-content").unwrap();
    let err = ops
        .rename_new_non_overwriting(&temp, &path_existing)
        .unwrap_err();
    assert_eq!(err.code, 183, "expected ERROR_ALREADY_EXISTS (183)");
    assert_eq!(fs::read(&path_existing).unwrap(), b"do-not-overwrite");
    let _ = ops.remove_file(&temp);

    // 2. Save cancel (user cancels dialog before invoking save_as): baseline, draft, dirty,
    // last_saved_dir, and SaveCapability::Available remain completely unchanged.
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    let base_sha = session.verified_baseline().sha256();
    session
        .edit_profile_field(ProfileField::BasicSettings, "取消後も保持されるドラフト")
        .unwrap();
    let chosen_dest: Option<PathBuf> = None; // simulated dialog cancel
    if let Some(dest) = chosen_dest {
        let _ = session.save_as(dest, &SaveDestination::New, &ops);
    }
    assert_eq!(session.verified_baseline().sha256(), base_sha);
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("取消後も保持されるドラフト")
    );
    assert!(session.dirty());
    assert_eq!(session.last_saved_dir(), None);
    assert_eq!(session.save_capability(), SaveCapability::Available);
}

#[test]
fn aud_57_overwrite_confirmation_and_destination_protection() {
    use std::time::{Duration, SystemTime};

    let dir = TempDir::new("aud57-full");
    let path_a = dir.path().join("orig_a.html");
    let path_b = dir.path().join("existing_b.html");
    let path_new_race = dir.path().join("new_race.html");
    let raw_a = synthetic_s1_html("テスト冒険者");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();

    let ops = WindowsSaveOps;
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    let base_sha = session.verified_baseline().sha256();
    session
        .edit_profile_field(ProfileField::BasicSettings, "AUD-57ドラフト1")
        .unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "AUD-57ドラフト2")
        .unwrap();

    // 1 & 2. Existing destination without overwrite confirmation (or new file appearing before save_as)
    fs::write(&path_new_race, b"appeared-before-save").unwrap();
    assert_eq!(
        session
            .save_as(&path_new_race, &SaveDestination::New, &ops)
            .unwrap_err(),
        SaveFailure::OverwriteConfirmationRequired
    );
    assert_eq!(fs::read(&path_new_race).unwrap(), b"appeared-before-save");

    assert_eq!(
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap_err(),
        SaveFailure::OverwriteConfirmationRequired
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_b).unwrap()), sha_a);

    // 3. Target disappears after overwrite confirmation -> ExternalUpdateBeforePublish
    let path_vanish = dir.path().join("vanish.html");
    fs::write(&path_vanish, &raw_a).unwrap();
    let snap_vanish = TargetSnapshot::from_probe(ops.probe_file(&path_vanish)).unwrap();
    fs::remove_file(&path_vanish).unwrap();
    assert_eq!(
        session
            .save_as(
                &path_vanish,
                &SaveDestination::ConfirmedOverwrite(snap_vanish),
                &ops
            )
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );
    assert!(!path_vanish.exists());

    // 4. Physical FileIdentity changes after confirmation (same content, recreated file)
    let path_swap = dir.path().join("swapped.html");
    fs::write(&path_swap, &raw_a).unwrap();
    let snap_swap = TargetSnapshot::from_probe(ops.probe_file(&path_swap)).unwrap();
    let path_swap_old = dir.path().join("swapped_old_hold.html");
    // Move old file aside (keeping its file index allocated) and create a brand-new file at path_swap
    fs::rename(&path_swap, &path_swap_old).unwrap();
    fs::write(&path_swap, &raw_a).unwrap();
    let snap_swap_after = TargetSnapshot::from_probe(ops.probe_file(&path_swap)).unwrap();
    assert!(
        !snap_swap
            .identity
            .same_physical_file(&snap_swap_after.identity),
        "recreated file while old handle/entry exists must have a distinct NTFS file index"
    );
    assert_eq!(
        session
            .save_as(
                &path_swap,
                &SaveDestination::ConfirmedOverwrite(snap_swap),
                &ops
            )
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );

    // 5. Timestamp-only modification (same file, identical bytes, different last_write_time)
    let path_mtime = dir.path().join("mtime_only.html");
    fs::write(&path_mtime, &raw_a).unwrap();
    let snap_mtime = TargetSnapshot::from_probe(ops.probe_file(&path_mtime)).unwrap();
    {
        let f = OpenOptions::new().write(true).open(&path_mtime).unwrap();
        let new_time = SystemTime::now() + Duration::from_secs(120);
        f.set_modified(new_time).unwrap();
    }
    let snap_mtime_after = TargetSnapshot::from_probe(ops.probe_file(&path_mtime)).unwrap();
    assert_eq!(snap_mtime.sha256, snap_mtime_after.sha256);
    assert_eq!(snap_mtime.file_size, snap_mtime_after.file_size);
    assert_ne!(snap_mtime.last_write_time, snap_mtime_after.last_write_time);
    assert_eq!(
        session
            .save_as(
                &path_mtime,
                &SaveDestination::ConfirmedOverwrite(snap_mtime),
                &ops
            )
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );

    // 6. External update between confirmation and Stage 7 publish
    let path_mid = dir.path().join("mid_update.html");
    fs::write(&path_mid, &raw_a).unwrap();
    let snap_mid = TargetSnapshot::from_probe(ops.probe_file(&path_mid)).unwrap();
    struct MutateBeforePublish {
        target: PathBuf,
    }
    impl SaveOps for MutateBeforePublish {
        fn probe_file(&self, p: &Path) -> TargetProbe {
            WindowsSaveOps.probe_file(p)
        }
        fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, sheet_app::AppError> {
            WindowsSaveOps.read_bytes(p)
        }
        fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.write_temp_and_sync(d, b)
        }
        fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.allocate_backup_path(d)
        }
        fn rename_new_non_overwriting(
            &self,
            t: &Path,
            d: &Path,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.rename_new_non_overwriting(t, d)
        }
        fn replace_existing(
            &self,
            d: &Path,
            t: &Path,
            b: Option<&Path>,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.replace_existing(d, t, b)
        }
        fn remove_file(&self, p: &Path) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_file(p)
        }
        fn remove_verified_backup(
            &self,
            p: &Path,
            expected: &TargetSnapshot,
        ) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_verified_backup(p, expected)
        }
        fn path_exists(&self, p: &Path) -> bool {
            WindowsSaveOps.path_exists(p)
        }
        fn on_stage(&self, stage: SaveStage) {
            if stage == SaveStage::BeforePublish {
                fs::write(&self.target, b"updated-right-before-publish").unwrap();
            }
        }
    }
    assert_eq!(
        session
            .save_as(
                &path_mid,
                &SaveDestination::ConfirmedOverwrite(snap_mid),
                &MutateBeforePublish {
                    target: path_mid.clone(),
                }
            )
            .unwrap_err(),
        SaveFailure::ExternalUpdateBeforePublish
    );
    assert_eq!(
        fs::read(&path_mid).unwrap(),
        b"updated-right-before-publish"
    );

    // 7. State retention after all rejections: draft, Undo/Redo, VerifiedBaseline, recovery intact
    assert_eq!(session.verified_baseline().sha256(), base_sha);
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("AUD-57ドラフト2")
    );
    assert!(session.dirty());
    assert!(session.recovery_retained());
    assert_eq!(session.last_saved_dir(), None);
    assert_eq!(session.save_capability(), SaveCapability::Available);
    assert!(session.undo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("AUD-57ドラフト1")
    );
    assert!(session.redo().unwrap());
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("AUD-57ドラフト2")
    );

    // 8. Normal save to confirmed existing file succeeds
    let snap_b = TargetSnapshot::from_probe(ops.probe_file(&path_b)).unwrap();
    let outcome = session
        .save_as(&path_b, &SaveDestination::ConfirmedOverwrite(snap_b), &ops)
        .expect("confirmed overwrite must succeed");
    assert_eq!(
        outcome,
        SaveOutcome::Saved {
            dest: path_b.clone(),
            post_publish_edit_pending: false,
        }
    );
    assert!(!session.dirty());
    assert_eq!(
        load_character_sheet(fs::read(&path_b).unwrap())
            .unwrap()
            .profile_value(ProfileField::BasicSettings),
        Some("AUD-57ドラフト2")
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
}

#[test]
fn aud_65_initial_original_metadata_protection() {
    use std::time::{Duration, SystemTime};

    let bump_mtime = |path: &Path| {
        let before = TargetSnapshot::from_probe(WindowsSaveOps.probe_file(path)).unwrap();
        let f = OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(SystemTime::now() + Duration::from_secs(180))
            .unwrap();
        drop(f);
        let after = TargetSnapshot::from_probe(WindowsSaveOps.probe_file(path)).unwrap();
        assert_ne!(
            before.last_write_time, after.last_write_time,
            "last_write_time must actually change"
        );
    };

    // AUD65-01: Content unchanged, only last_write_time modified -> PrePublishAborted
    {
        let dir = TempDir::new("aud65-01");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, synthetic_s1_html("テスト冒険者")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-01")
            .unwrap();
        bump_mtime(&path_a);

        let err = session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("last-write")));
        assert!(!path_b.exists());
        assert!(session.dirty());
        assert_eq!(session.save_capability(), SaveCapability::Available);
    }

    // AUD65-02: Original file size changed -> PrePublishAborted
    {
        let dir = TempDir::new("aud65-02");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let mut raw = synthetic_s1_html("テスト冒険者");
        fs::write(&path_a, &raw).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-02")
            .unwrap();
        raw.extend_from_slice(b"<!-- extra -->");
        fs::write(&path_a, &raw).unwrap();

        let err = session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("size")));
        assert!(!path_b.exists());
        assert!(session.dirty());
    }

    // AUD65-03: Replaced with a distinct file having identical bytes -> PrePublishAborted
    {
        let dir = TempDir::new("aud65-03");
        let path_a = dir.path().join("a.html");
        let path_a_old = dir.path().join("a_old.html");
        let path_b = dir.path().join("b.html");
        let raw = synthetic_s1_html("テスト冒険者");
        fs::write(&path_a, &raw).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-03")
            .unwrap();
        fs::rename(&path_a, &path_a_old).unwrap();
        fs::write(&path_a, &raw).unwrap();

        let err = session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("identity")));
        assert!(!path_b.exists());
    }

    // AUD65-04: Original content changed with same byte length -> PrePublishAborted
    {
        let dir = TempDir::new("aud65-04");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let raw = synthetic_s1_html("テスト冒険者");
        fs::write(&path_a, &raw).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-04")
            .unwrap();
        let mutated = String::from_utf8(raw)
            .unwrap()
            .replace("S1 Synthetic", "S1 Mutated!!")
            .into_bytes();
        assert_eq!(
            mutated.len(),
            session.initial_original().file_size() as usize
        );
        fs::write(&path_a, &mutated).unwrap();

        let err = session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("hash")));
        assert!(!path_b.exists());
    }

    // AUD65-05: Original deleted or unreadable (exclusive lock) -> PrePublishAborted
    {
        let dir = TempDir::new("aud65-05");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, synthetic_s1_html("テスト冒険者")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-05")
            .unwrap();

        // Exclusive lock makes original unreadable
        {
            let _lock = OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&path_a)
                .unwrap();
            let err = session
                .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
                .unwrap_err();
            assert!(
                matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("unreadable"))
            );
        }
        // Deletion makes original missing
        fs::remove_file(&path_a).unwrap();
        let err = session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(
            matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("no longer exists"))
        );
        assert!(!path_b.exists());
    }

    // AUD65-06 & AUD65-07: Original mtime changed right before publish (Stage 7 -> abort)
    // and right after publish (Stage 8-1 -> SaveUncertain)
    struct BumpOriginalAtStage {
        orig: PathBuf,
        trigger: SaveStage,
    }
    impl SaveOps for BumpOriginalAtStage {
        fn probe_file(&self, p: &Path) -> TargetProbe {
            WindowsSaveOps.probe_file(p)
        }
        fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, sheet_app::AppError> {
            WindowsSaveOps.read_bytes(p)
        }
        fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.write_temp_and_sync(d, b)
        }
        fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, sheet_app::AppError> {
            WindowsSaveOps.allocate_backup_path(d)
        }
        fn rename_new_non_overwriting(
            &self,
            t: &Path,
            d: &Path,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.rename_new_non_overwriting(t, d)
        }
        fn replace_existing(
            &self,
            d: &Path,
            t: &Path,
            b: Option<&Path>,
        ) -> Result<(), sheet_app::Win32Error> {
            WindowsSaveOps.replace_existing(d, t, b)
        }
        fn remove_file(&self, p: &Path) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_file(p)
        }
        fn remove_verified_backup(
            &self,
            p: &Path,
            e: &TargetSnapshot,
        ) -> Result<(), sheet_app::AppError> {
            WindowsSaveOps.remove_verified_backup(p, e)
        }
        fn path_exists(&self, p: &Path) -> bool {
            WindowsSaveOps.path_exists(p)
        }
        fn on_stage(&self, stage: SaveStage) {
            if stage == self.trigger {
                let f = OpenOptions::new().write(true).open(&self.orig).unwrap();
                f.set_modified(SystemTime::now() + Duration::from_secs(240))
                    .unwrap();
            }
        }
    }

    // AUD65-06: Stage 7 BeforePublish
    {
        let dir = TempDir::new("aud65-06");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, synthetic_s1_html("テスト冒険者")).unwrap();
        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-06")
            .unwrap();
        let ops = BumpOriginalAtStage {
            orig: path_a.clone(),
            trigger: SaveStage::BeforePublish,
        };
        let err = session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("last-write")));
        assert!(!path_b.exists());
        assert_eq!(session.save_capability(), SaveCapability::Available);
    }

    // AUD65-07: Stage 8-1 AfterPublishBeforeReload -> SaveUncertain
    {
        let dir = TempDir::new("aud65-07");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, synthetic_s1_html("テスト冒険者")).unwrap();
        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-07")
            .unwrap();
        let ops = BumpOriginalAtStage {
            orig: path_a.clone(),
            trigger: SaveStage::AfterPublishBeforeReload,
        };
        let err = session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::Uncertain { .. }));
        assert!(matches!(
            session.save_capability(),
            SaveCapability::SaveUncertain { .. }
        ));
        assert!(!session.can_start_save());
        assert!(session.recovery_retained());
    }

    // AUD65-08: After continuous save A -> B, InitialOriginalPin still protects A's metadata on C
    {
        let dir = TempDir::new("aud65-08");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_c = dir.path().join("c.html");
        fs::write(&path_a, synthetic_s1_html("テスト冒険者")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-08-B")
            .unwrap();
        session
            .save_as(&path_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();

        // Now modify A's mtime only and attempt to save C -> MUST abort!
        bump_mtime(&path_a);
        session
            .edit_profile_field(ProfileField::BasicSettings, "AUD65-08-C")
            .unwrap();
        let err = session
            .save_as(&path_c, &SaveDestination::New, &WindowsSaveOps)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::PrePublishAborted(ref m) if m.contains("last-write")));
        assert!(!path_c.exists());
    }
}
