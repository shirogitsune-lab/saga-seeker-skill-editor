// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! S1-06 and S1-07 deterministic fault-injection tests covering:
//! - ReplaceFileW partial failures 1175 / 1176 / 1177 (AUD-42)
//! - Stage 8-1 published reload failure (AUD-52)
//! - Stage 8-2 backup missing / unreadable / TOCTOU hash mismatch (AUD-44 / AUD-52)
//! - Stage 8-4 backup delete failure after verified match (AUD-52)
//! - SaveUncertain process-wide latch across edit, undo, and sheet switch (AUD-36)
//! - S1-07 pre-publish and post-publish SessionGeneration changes (AUD-39 / AUD-52)

#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use sheet_app::{
    AppError, ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    ERROR_UNABLE_TO_REMOVE_REPLACED, ProcessSaveGate, SaveCapability, SaveDestination, SaveFailure,
    SaveOps, SaveOutcome, SaveStage, Session, Sha256Digest, TargetProbe, TargetSnapshot,
    Win32Error, WindowsSaveOps, execute_save,
};
use sheet_core::{ProfileField, load_character_sheet};

static FAULT_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let id = FAULT_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("ssse-fault-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn minimal_valid_html(basic: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html><html lang=\"ja\"><body>\
         <h1 id=\"name-value\">テスト</h1>\
         <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\
         <section id=\"detail\">\
         <div class=\"tab-content\" data-tab-key=\"Basic Settings\">{basic}</div>\
         <div class=\"tab-content\" data-tab-key=\"Appearance\">A</div>\
         <div class=\"tab-content\" data-tab-key=\"Personality\">P</div>\
         <div class=\"tab-content\" data-tab-key=\"Speaking Style\">S</div>\
         <div class=\"tab-content\" data-tab-key=\"Background\">B</div>\
         <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">T</div>\
         <div class=\"tab-content\" data-tab-key=\"Other Traits\">O</div>\
         </section>\
         <ul id=\"abilities-value\">\
         <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\
         </ul>\
         <ul id=\"skills-value\"><li>&nbsp;</li></ul>\
         <ul id=\"personality-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\
         <ul id=\"memories-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\
         <script id=\"character-sheet-data\" type=\"application/json\">\
         {{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-26T00:00:00Z\",\"data\":{{\
         \"name\":\"テスト\",\"profile\":{{\"basicSettings\":\"{basic}\",\"appearance\":\"A\",\"personality\":\"P\",\"speechStyle\":\"S\",\"background\":\"B\",\"talentsAndRole\":\"T\",\"otherFeatures\":\"O\"}},\
         \"status\":{{\"strength\":\"E\",\"endurance\":\"E\",\"intelligence\":\"E\",\"mentalStrength\":\"E\",\"agility\":\"E\",\"luck\":\"E\",\"charm\":\"E\"}},\
         \"icon\":{{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},\
         \"skills\":[],\"personalities\":[],\"memories\":[]}}}}</script></body></html>"
    )
    .into_bytes()
}

#[derive(Default)]
struct FaultOps {
    inject_replace_error: Option<u32>,
    corrupt_dest_after_publish: bool,
    delete_backup_before_verify: bool,
    deny_backup_probe: bool,
    inject_toctou_external_update_on_replace: bool,
    fail_backup_delete: bool,
    last_backup_path: std::sync::Mutex<Option<PathBuf>>,
    last_temp_path: std::sync::Mutex<Option<PathBuf>>,
    stage_seen_before_backup: AtomicBool,
}

impl SaveOps for FaultOps {
    fn probe_file(&self, path: &Path) -> TargetProbe {
        if self.deny_backup_probe && self.last_backup_path.lock().unwrap().as_deref() == Some(path)
        {
            return TargetProbe::Indeterminate {
                code: 5,
                message: "injected backup access denied".to_owned(),
            };
        }
        WindowsSaveOps.probe_file(path)
    }

    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, AppError> {
        WindowsSaveOps.read_bytes(path)
    }

    fn write_temp_and_sync(&self, dir: &Path, bytes: &[u8]) -> Result<PathBuf, AppError> {
        let p = WindowsSaveOps.write_temp_and_sync(dir, bytes)?;
        *self.last_temp_path.lock().unwrap() = Some(p.clone());
        Ok(p)
    }

    fn allocate_backup_path(&self, dir: &Path) -> Result<PathBuf, AppError> {
        let p = WindowsSaveOps.allocate_backup_path(dir)?;
        *self.last_backup_path.lock().unwrap() = Some(p.clone());
        Ok(p)
    }

    fn rename_new_non_overwriting(&self, temp: &Path, dest: &Path) -> Result<(), Win32Error> {
        WindowsSaveOps.rename_new_non_overwriting(temp, dest)
    }

    fn replace_existing(
        &self,
        dest: &Path,
        temp: &Path,
        backup: Option<&Path>,
    ) -> Result<(), Win32Error> {
        if let Some(code) = self.inject_replace_error {
            // Simulate 1177 moving old dest to backup while leaving temp in place
            if code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2
                && let Some(bak) = backup
            {
                let _ = fs::rename(dest, bak);
            }
            return Err(Win32Error::new(code, "ReplaceFileW(injected)"));
        }
        if self.inject_toctou_external_update_on_replace {
            // Simulate another process updating dest AFTER final pre-check and BEFORE ReplaceFileW!
            fs::write(dest, b"toctou-external-writer-content").unwrap();
        }
        WindowsSaveOps.replace_existing(dest, temp, backup)?;
        if self.corrupt_dest_after_publish {
            fs::write(dest, b"corrupted-after-publish").unwrap();
        }
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> Result<(), AppError> {
        if self.fail_backup_delete && self.last_backup_path.lock().unwrap().as_deref() == Some(path)
        {
            return Err(AppError::Io("injected backup delete failure".to_owned()));
        }
        WindowsSaveOps.remove_file(path)
    }

    fn path_exists(&self, path: &Path) -> bool {
        WindowsSaveOps.path_exists(path)
    }

    fn on_stage(&self, stage: SaveStage) {
        if stage == SaveStage::BeforeBackupVerify {
            self.stage_seen_before_backup.store(true, Ordering::SeqCst);
            if self.delete_backup_before_verify
                && let Some(bak) = self.last_backup_path.lock().unwrap().clone()
            {
                let _ = fs::remove_file(bak);
            }
        }
    }
}

fn confirm_existing(path: &Path) -> SaveDestination {
    let snap = TargetSnapshot::from_probe(WindowsSaveOps.probe_file(path))
        .expect("existing target must be probeable for overwrite confirmation");
    SaveDestination::ConfirmedOverwrite(snap)
}

fn assert_uncertain_persists_across_edit_undo_and_sheet_switch(
    session: &mut Session,
    gate: ProcessSaveGate,
    other_sheet_path: &Path,
    dest: &Path,
) {
    assert!(!session.can_start_save());
    assert!(matches!(
        session.save_capability(),
        SaveCapability::SaveUncertain { .. }
    ));
    // Edit and Undo do not clear SaveUncertain OR recovery_retained (AUD-36 / AUD-52)
    session
        .edit_profile_field(ProfileField::BasicSettings, "編集しても解除不可")
        .unwrap();
    assert!(!session.can_start_save());
    assert!(session.recovery_retained());
    session.undo().unwrap();
    assert!(!session.can_start_save());
    assert!(session.recovery_retained());
    assert!(matches!(
        session.save_as(dest, &SaveDestination::New, &WindowsSaveOps),
        Err(SaveFailure::SaveBlockedByCapability(
            SaveCapability::SaveUncertain { .. }
        ))
    ));

    // Switching to another sheet on the same ProcessSaveGate STILL blocks saving!
    let mut other = Session::open_file(other_sheet_path, gate, &WindowsSaveOps).unwrap();
    assert!(!other.can_start_save());
    assert!(matches!(
        other.save_as(dest, &SaveDestination::New, &WindowsSaveOps),
        Err(SaveFailure::SaveBlockedByCapability(
            SaveCapability::SaveUncertain { .. }
        ))
    ));
}

#[test]
fn s1_06_replacefilew_partial_failures_1175_1176_1177() {
    for code in [
        ERROR_UNABLE_TO_REMOVE_REPLACED,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    ] {
        let dir = TempDir::new(&format!("s1-06-{code}"));
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_b, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        let old_baseline_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();

        let fault_ops = FaultOps {
            inject_replace_error: Some(code),
            ..Default::default()
        };
        let err = session
            .save_as(&path_b, &confirm_existing(&path_b), &fault_ops)
            .unwrap_err();
        let SaveFailure::Uncertain {
            preserved_paths, ..
        } = err
        else {
            panic!("expected Uncertain for {code}, got {err:?}");
        };

        // Surviving files preserved (never deleted)
        let temp_p = fault_ops.last_temp_path.lock().unwrap().clone().unwrap();
        assert!(temp_p.exists(), "temp file must be preserved on {code}");
        assert!(preserved_paths.contains(&temp_p));
        if code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 {
            let bak_p = fault_ops.last_backup_path.lock().unwrap().clone().unwrap();
            assert!(bak_p.exists(), "backup file must be preserved on 1177");
            assert!(preserved_paths.contains(&bak_p));
        } else {
            assert!(path_b.exists(), "old dest must be preserved on {code}");
            assert!(preserved_paths.contains(&path_b));
        }

        // Old baseline, dirty, recovery retained, last_saved_dir unchanged
        assert_eq!(session.verified_baseline().sha256(), old_baseline_sha);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.last_saved_dir(), None);

        assert_uncertain_persists_across_edit_undo_and_sheet_switch(
            &mut session,
            gate,
            &path_other,
            &dir.path().join("retry.html"),
        );
    }
}

#[test]
fn s1_06_stage_8_1_reload_failure_and_stage_8_2_backup_missing_or_unreadable() {
    for mode in ["reload_corrupt", "backup_missing", "backup_unreadable"] {
        let dir = TempDir::new(&format!("s1-06-{mode}"));
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_b, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        let old_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();

        let fault_ops = FaultOps {
            corrupt_dest_after_publish: mode == "reload_corrupt",
            delete_backup_before_verify: mode == "backup_missing",
            deny_backup_probe: mode == "backup_unreadable",
            ..Default::default()
        };
        let err = session
            .save_as(&path_b, &confirm_existing(&path_b), &fault_ops)
            .unwrap_err();
        assert!(
            matches!(err, SaveFailure::Uncertain { .. }),
            "expected Uncertain for {mode}, got {err:?}"
        );
        assert_eq!(session.verified_baseline().sha256(), old_sha);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.last_saved_dir(), None);

        assert_uncertain_persists_across_edit_undo_and_sheet_switch(
            &mut session,
            gate,
            &path_other,
            &dir.path().join("retry.html"),
        );
    }
}

#[test]
fn s1_06_stage_8_2_toctou_external_update_preserves_backup_and_warns() {
    let dir = TempDir::new("s1-06-toctou");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let raw_a = minimal_valid_html("初期A");
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();

    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&path_a, gate, &WindowsSaveOps).unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "新規保存値")
        .unwrap();

    let fault_ops = FaultOps {
        inject_toctou_external_update_on_replace: true,
        ..Default::default()
    };
    let outcome = session
        .save_as(&path_b, &confirm_existing(&path_b), &fault_ops)
        .unwrap();
    let SaveOutcome::ExternalUpdateDetected {
        dest,
        backup_path,
        post_publish_edit_pending,
    } = outcome
    else {
        panic!("expected ExternalUpdateDetected, got {outcome:?}");
    };
    assert_eq!(dest, path_b);
    assert!(!post_publish_edit_pending);
    assert!(
        backup_path.exists(),
        "backup must NOT be deleted on TOCTOU external update"
    );
    assert_eq!(
        fs::read(&backup_path).unwrap(),
        b"toctou-external-writer-content"
    );
    assert_eq!(session.save_capability(), SaveCapability::Available);
    assert!(!session.dirty());
    assert_eq!(
        session.verified_baseline().sha256(),
        Sha256Digest::of(&fs::read(&path_b).unwrap())
    );
}

#[test]
fn s1_06_stage_8_4_backup_delete_failure_after_match_is_warning_not_uncertain() {
    let dir = TempDir::new("s1-06-del-fail");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let raw_a = minimal_valid_html("初期A");
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();

    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&path_a, gate, &WindowsSaveOps).unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "退避削除失敗テスト")
        .unwrap();

    let fault_ops = FaultOps {
        fail_backup_delete: true,
        ..Default::default()
    };
    let outcome = session
        .save_as(&path_b, &confirm_existing(&path_b), &fault_ops)
        .unwrap();
    let SaveOutcome::SavedWithBackupDeleteWarning {
        dest, backup_path, ..
    } = outcome
    else {
        panic!("expected SavedWithBackupDeleteWarning, got {outcome:?}");
    };
    assert_eq!(dest, path_b);
    assert!(backup_path.exists());
    // Must remain Available (NOT SaveUncertain)
    assert_eq!(session.save_capability(), SaveCapability::Available);
    assert!(session.can_start_save());
    assert!(!session.dirty());
}

#[test]
fn s1_07_generation_changes_pre_and_post_publish() {
    use std::cell::RefCell;

    let dir = TempDir::new("s1-07-gen");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let path_c = dir.path().join("c.html");
    let raw_a = minimal_valid_html("初期A");
    fs::write(&path_a, &raw_a).unwrap();

    // 1. Generation change around target selection (AfterTargetConfirm):
    //    begin_save pins gen G2, edit B advances session to G3 before execute_save checks Stage 2.
    {
        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let old_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集A")
            .unwrap();
        let req_a = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let gen_a = req_a.saved_generation();
        assert!(
            !session.can_start_save(),
            "second save blocked while in flight"
        );

        // Concurrent edit B advances actual SessionGeneration while req_a is active
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B_選択後")
            .unwrap();
        assert_ne!(session.generation(), gen_a);

        let exec = execute_save(&req_a, |_| session.generation(), &WindowsSaveOps);
        assert_eq!(
            session.apply_save_result(exec).unwrap_err(),
            SaveFailure::GenerationChangedBeforePublish
        );
        assert!(!path_b.exists(), "destination must not be created");
        assert_eq!(session.verified_baseline().sha256(), old_sha);
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集B_選択後")
        );
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.last_saved_dir(), None);
        assert!(session.can_start_save());
    }

    // 2. Generation change after temp file creation / right before publish (Stage 7 BeforePublish):
    //    temp file is written at Stage 4/5, then edit B advances SessionGeneration before Stage 7.
    {
        let session = RefCell::new(
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap(),
        );
        let old_sha = session.borrow().verified_baseline().sha256();
        session
            .borrow_mut()
            .edit_profile_field(ProfileField::BasicSettings, "編集A_一時後")
            .unwrap();
        let req_a = session
            .borrow_mut()
            .begin_save(&path_b, SaveDestination::New)
            .unwrap();
        let gen_a = req_a.saved_generation();

        let fault_ops = FaultOps::default();
        let exec = execute_save(
            &req_a,
            |stage| {
                if stage == SaveStage::BeforePublish {
                    session
                        .borrow_mut()
                        .edit_profile_field(ProfileField::BasicSettings, "編集B_公開直前")
                        .unwrap();
                }
                session.borrow().generation()
            },
            &fault_ops,
        );
        assert_ne!(session.borrow().generation(), gen_a);
        assert_eq!(
            session.borrow_mut().apply_save_result(exec).unwrap_err(),
            SaveFailure::GenerationChangedBeforePublish
        );
        assert!(
            !path_b.exists(),
            "destination must not be created on Stage 7 gen change"
        );
        let temp_p = fault_ops
            .last_temp_path
            .lock()
            .unwrap()
            .clone()
            .expect("temp file was created before Stage 7");
        assert!(
            !temp_p.exists(),
            "temp file must be cleaned up on Stage 7 abort"
        );
        assert_eq!(session.borrow().verified_baseline().sha256(), old_sha);
        assert_eq!(
            session.borrow().profile_value(ProfileField::BasicSettings),
            Some("編集B_公開直前")
        );
        assert!(session.borrow().dirty());
        assert!(session.borrow().recovery_retained());
        assert_eq!(session.borrow().last_saved_dir(), None);
        assert!(session.borrow().can_start_save());
    }

    // 3. Delayed result A arrives AFTER newer edit B occurred post-publish:
    //    Save A publishes "編集A_公開済" to path_b; before apply_save_result runs, edit B sets
    //    "編集B_後続編集" advancing SessionGeneration. Old result A must NOT overwrite edit B!
    {
        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let baseline_before = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集A_公開済")
            .unwrap();
        let req_a = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let gen_a = req_a.saved_generation();

        // Worker executes save A while session is still at gen_a
        let exec_a = execute_save(&req_a, |_| gen_a, &WindowsSaveOps).unwrap();
        assert_eq!(exec_a.saved_generation(), gen_a);

        // Meanwhile, user makes edit B on the live session before save A's result is applied
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B_後続編集")
            .unwrap();
        assert_ne!(session.generation(), gen_a);

        // Stale save result A now arrives
        let outcome = session.apply_save_result(Ok(exec_a)).unwrap();
        assert_eq!(
            outcome,
            SaveOutcome::Saved {
                dest: path_b.clone(),
                post_publish_edit_pending: true,
            }
        );

        // Disk file B has "編集A_公開済", while live session keeps edit B untouched!
        assert_eq!(
            load_character_sheet(fs::read(&path_b).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("編集A_公開済")
        );
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集B_後続編集")
        );
        assert_eq!(session.verified_baseline().sha256(), baseline_before);
        assert_eq!(session.last_saved_dir(), None);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.save_capability(), SaveCapability::Available);
        assert!(session.can_start_save());

        // Subsequent save C persists edit B cleanly and clears dirty
        let outcome_c = session
            .save_as(&path_c, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        assert_eq!(
            outcome_c,
            SaveOutcome::Saved {
                dest: path_c.clone(),
                post_publish_edit_pending: false,
            }
        );
        assert_eq!(
            load_character_sheet(fs::read(&path_c).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("編集B_後続編集")
        );
        assert!(!session.dirty());
        assert!(!session.recovery_retained());
        assert_eq!(session.last_saved_dir(), Some(dir.path()));
    }
}

#[test]
fn s1_05_stage7_acl_merge_failure_aborts_without_ignore_retry() {
    let dir = TempDir::new("s1-05-acl-merge");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let raw_a = minimal_valid_html("初期A");
    let sha_b = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();

    struct AclMergeFailOps {
        replace_calls: std::sync::atomic::AtomicUsize,
    }
    impl SaveOps for AclMergeFailOps {
        fn probe_file(&self, p: &Path) -> TargetProbe {
            WindowsSaveOps.probe_file(p)
        }
        fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, AppError> {
            WindowsSaveOps.read_bytes(p)
        }
        fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, AppError> {
            WindowsSaveOps.write_temp_and_sync(d, b)
        }
        fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, AppError> {
            WindowsSaveOps.allocate_backup_path(d)
        }
        fn rename_new_non_overwriting(&self, t: &Path, d: &Path) -> Result<(), Win32Error> {
            WindowsSaveOps.rename_new_non_overwriting(t, d)
        }
        fn replace_existing(
            &self,
            _d: &Path,
            _t: &Path,
            _b: Option<&Path>,
        ) -> Result<(), Win32Error> {
            self.replace_calls.fetch_add(1, Ordering::SeqCst);
            Err(Win32Error::new(
                5,
                "ReplaceFileW(dwReplaceFlags=0) ACL merge denied",
            ))
        }
        fn remove_file(&self, p: &Path) -> Result<(), AppError> {
            WindowsSaveOps.remove_file(p)
        }
        fn path_exists(&self, p: &Path) -> bool {
            WindowsSaveOps.path_exists(p)
        }
    }

    let ops = AclMergeFailOps {
        replace_calls: std::sync::atomic::AtomicUsize::new(0),
    };
    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    let old_sha = session.verified_baseline().sha256();
    session
        .edit_profile_field(ProfileField::BasicSettings, "ACL統合失敗テスト")
        .unwrap();

    let err = session
        .save_as(&path_b, &confirm_existing(&path_b), &ops)
        .unwrap_err();
    assert!(matches!(err, SaveFailure::PrePublishAborted(_)));
    // Must be called exactly ONCE — no retry with REPLACEFILE_IGNORE_ACL_ERRORS / MERGE_ERRORS!
    assert_eq!(ops.replace_calls.load(Ordering::SeqCst), 1);
    assert_eq!(Sha256Digest::of(&fs::read(&path_b).unwrap()), sha_b);
    assert_eq!(session.verified_baseline().sha256(), old_sha);
    assert!(session.dirty());
    assert_eq!(session.save_capability(), SaveCapability::Available);
}
