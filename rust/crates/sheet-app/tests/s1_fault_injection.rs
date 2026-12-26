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
    Win32Error, WindowsSaveOps, execute_save, handle_replace_error,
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
        WindowsSaveOps.remove_file(path)
    }

    fn remove_verified_backup(
        &self,
        path: &Path,
        expected: &TargetSnapshot,
    ) -> Result<(), AppError> {
        if self.fail_backup_delete && self.last_backup_path.lock().unwrap().as_deref() == Some(path)
        {
            return Err(AppError::Io("injected backup delete failure".to_owned()));
        }
        WindowsSaveOps.remove_verified_backup(path, expected)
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

        let exec = execute_save(req_a, |_| session.generation(), &WindowsSaveOps);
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
            req_a,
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
        let exec_a = execute_save(req_a, |_| gen_a, &WindowsSaveOps);
        assert!(exec_a.is_ok());
        assert_eq!(exec_a.saved_generation(), gen_a);

        // Meanwhile, user makes edit B on the live session before save A's result is applied
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B_後続編集")
            .unwrap();
        assert_ne!(session.generation(), gen_a);

        // Stale save result A now arrives
        let outcome = session.apply_save_result(exec_a).unwrap();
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
        fn remove_verified_backup(
            &self,
            p: &Path,
            expected: &TargetSnapshot,
        ) -> Result<(), AppError> {
            WindowsSaveOps.remove_verified_backup(p, expected)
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

#[test]
fn aud_59_replacefilew_partial_failures_without_backup_lower_level() {
    for code in [
        ERROR_UNABLE_TO_REMOVE_REPLACED,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    ] {
        let dir = TempDir::new(&format!("aud59-nobak-{code}"));
        let dest = dir.path().join("dest.html");
        let temp = dir.path().join("temp.tmp");
        let raw = minimal_valid_html("初期A");
        let h_pre = Sha256Digest::of(&raw);
        fs::write(&dest, &raw).unwrap();
        fs::write(&temp, b"temp-payload").unwrap();

        if code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 {
            // Simulate 1177 where dest was renamed to an unknown OS alias when backup_path is None
            fs::remove_file(&dest).unwrap();
        }

        let gate = ProcessSaveGate::new();
        let failure = handle_replace_error(
            &gate,
            Win32Error::new(code, "ReplaceFileW(backup=None, lower-level)"),
            &dest,
            &temp,
            None,
            h_pre,
            &WindowsSaveOps,
        );
        let SaveFailure::Uncertain {
            cause,
            preserved_paths,
        } = failure
        else {
            panic!("expected Uncertain for {code} without backup, got {failure:?}");
        };
        assert!(temp.exists(), "temp must be preserved");
        assert!(preserved_paths.contains(&temp));
        if code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 {
            assert!(
                cause.contains("別名特定不可"),
                "1177 without backup must note unknown alias; got: {cause}"
            );
        } else {
            assert!(dest.exists(), "dest must be preserved on {code}");
            assert!(preserved_paths.contains(&dest));
        }
        assert!(matches!(
            gate.capability(),
            SaveCapability::SaveUncertain { .. }
        ));
    }
}

#[test]
fn aud_59_stage_8_1_reload_io_diag_mismatch_and_original_pin_failure() {
    // 1. Stage 8-1 published reload I/O failure (read_bytes error on dest after publish)
    {
        let dir = TempDir::new("aud59-8-1-read-err");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_b, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        struct FailPublishedReadOps {
            dest: PathBuf,
            after_publish: AtomicBool,
        }
        impl SaveOps for FailPublishedReadOps {
            fn probe_file(&self, p: &Path) -> TargetProbe {
                WindowsSaveOps.probe_file(p)
            }
            fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, AppError> {
                if self.after_publish.load(Ordering::SeqCst) && p == self.dest {
                    return Err(AppError::Io("injected stage 8-1 read error".to_owned()));
                }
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
                d: &Path,
                t: &Path,
                b: Option<&Path>,
            ) -> Result<(), Win32Error> {
                WindowsSaveOps.replace_existing(d, t, b)
            }
            fn remove_file(&self, p: &Path) -> Result<(), AppError> {
                WindowsSaveOps.remove_file(p)
            }
            fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
                WindowsSaveOps.remove_verified_backup(p, e)
            }
            fn path_exists(&self, p: &Path) -> bool {
                WindowsSaveOps.path_exists(p)
            }
            fn on_stage(&self, stage: SaveStage) {
                if stage == SaveStage::AfterPublishBeforeReload {
                    self.after_publish.store(true, Ordering::SeqCst);
                }
            }
        }

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        let old_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "8-1読込失敗")
            .unwrap();
        let ops = FailPublishedReadOps {
            dest: path_b.clone(),
            after_publish: AtomicBool::new(false),
        };
        let err = session
            .save_as(&path_b, &confirm_existing(&path_b), &ops)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::Uncertain { .. }));
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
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

    // 2. Stage 8-1 published diagnostic mismatch -> SaveUncertain
    {
        let dir = TempDir::new("aud59-8-1-diag-mismatch");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        // Mutate the published file's <h1 id="name-value"> so its name section becomes mismatched,
        // while spoofing probe_file's sha256 to let Stage 8-1 reach load_character_sheet + diagnostic check.
        // Note: In production, byte hash check would catch this first; we override read_bytes & probe_file
        // consistently on the published file to directly exercise the diagnostic-baseline divergence guard.
        struct DiagDivergeOps {
            dest: PathBuf,
            after_publish: AtomicBool,
            diverged_bytes: Vec<u8>,
        }
        impl SaveOps for DiagDivergeOps {
            fn probe_file(&self, p: &Path) -> TargetProbe {
                let mut probe = WindowsSaveOps.probe_file(p);
                if self.after_publish.load(Ordering::SeqCst)
                    && p == self.dest
                    && let TargetProbe::Existing {
                        identity,
                        file_size,
                        last_write_time,
                        ..
                    } = probe
                {
                    probe = TargetProbe::Existing {
                        identity,
                        file_size,
                        last_write_time,
                        sha256: Sha256Digest::of(&self.diverged_bytes),
                    };
                }
                probe
            }
            fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, AppError> {
                if self.after_publish.load(Ordering::SeqCst) && p == self.dest {
                    return Ok(self.diverged_bytes.clone());
                }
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
                d: &Path,
                t: &Path,
                b: Option<&Path>,
            ) -> Result<(), Win32Error> {
                WindowsSaveOps.replace_existing(d, t, b)
            }
            fn remove_file(&self, p: &Path) -> Result<(), AppError> {
                WindowsSaveOps.remove_file(p)
            }
            fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
                WindowsSaveOps.remove_verified_backup(p, e)
            }
            fn path_exists(&self, p: &Path) -> bool {
                WindowsSaveOps.path_exists(p)
            }
            fn on_stage(&self, stage: SaveStage) {
                if stage == SaveStage::AfterPublishBeforeReload {
                    self.after_publish.store(true, Ordering::SeqCst);
                }
            }
        }

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "8-1診断不一致")
            .unwrap();
        let diverged = String::from_utf8(minimal_valid_html("8-1診断不一致"))
            .unwrap()
            .replace(
                "<h1 id=\"name-value\">テスト</h1>",
                "<h1 id=\"name-value\">改変された名前</h1>",
            )
            .into_bytes();
        let ops = DiagDivergeOps {
            dest: path_b.clone(),
            after_publish: AtomicBool::new(false),
            diverged_bytes: diverged,
        };
        let err = session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap_err();
        assert!(matches!(err, SaveFailure::Uncertain { .. }));
        assert_uncertain_persists_across_edit_undo_and_sheet_switch(
            &mut session,
            gate,
            &path_other,
            &dir.path().join("retry.html"),
        );
    }

    // 3. Stage 8-1 post-publish initial original pin failure (original A modified right after publish)
    {
        let dir = TempDir::new("aud59-8-1-orig-pin");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_b, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        struct TamperOriginalAfterPublish {
            orig: PathBuf,
        }
        impl SaveOps for TamperOriginalAfterPublish {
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
                d: &Path,
                t: &Path,
                b: Option<&Path>,
            ) -> Result<(), Win32Error> {
                WindowsSaveOps.replace_existing(d, t, b)
            }
            fn remove_file(&self, p: &Path) -> Result<(), AppError> {
                WindowsSaveOps.remove_file(p)
            }
            fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
                WindowsSaveOps.remove_verified_backup(p, e)
            }
            fn path_exists(&self, p: &Path) -> bool {
                WindowsSaveOps.path_exists(p)
            }
            fn on_stage(&self, stage: SaveStage) {
                if stage == SaveStage::AfterPublishBeforeReload {
                    fs::write(&self.orig, b"externally-modified-original-a").unwrap();
                }
            }
        }

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        let old_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "8-1原本不変性失敗")
            .unwrap();
        let ops = TamperOriginalAfterPublish {
            orig: path_a.clone(),
        };
        let err = session
            .save_as(&path_b, &confirm_existing(&path_b), &ops)
            .unwrap_err();
        let SaveFailure::Uncertain {
            cause,
            preserved_paths,
        } = err
        else {
            panic!("expected Uncertain on original pin failure, got {err:?}");
        };
        assert!(cause.contains("original pin"), "unexpected cause: {cause}");
        assert!(preserved_paths.contains(&path_a));
        assert!(preserved_paths.contains(&path_b));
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
fn aud_59_stage_8_2_backup_verify_interrupted_and_mid_verify_change() {
    for mode in ["verify_read_error", "mid_verify_content_change"] {
        let dir = TempDir::new(&format!("aud59-8-2-{mode}"));
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_other = dir.path().join("other.html");
        let raw_a = minimal_valid_html("初期A");
        fs::write(&path_a, &raw_a).unwrap();
        fs::write(&path_b, &raw_a).unwrap();
        fs::write(&path_other, &raw_a).unwrap();

        struct BackupVerifyFaultOps {
            mode: &'static str,
            last_bak: std::sync::Mutex<Option<PathBuf>>,
        }
        impl SaveOps for BackupVerifyFaultOps {
            fn probe_file(&self, p: &Path) -> TargetProbe {
                WindowsSaveOps.probe_file(p)
            }
            fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, AppError> {
                if self.last_bak.lock().unwrap().as_deref() == Some(p) {
                    if self.mode == "verify_read_error" {
                        return Err(AppError::Io(
                            "injected backup verify interruption".to_owned(),
                        ));
                    }
                    if self.mode == "mid_verify_content_change" {
                        fs::write(p, b"changed-mid-verify").unwrap();
                    }
                }
                WindowsSaveOps.read_bytes(p)
            }
            fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, AppError> {
                WindowsSaveOps.write_temp_and_sync(d, b)
            }
            fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, AppError> {
                let p = WindowsSaveOps.allocate_backup_path(d)?;
                *self.last_bak.lock().unwrap() = Some(p.clone());
                Ok(p)
            }
            fn rename_new_non_overwriting(&self, t: &Path, d: &Path) -> Result<(), Win32Error> {
                WindowsSaveOps.rename_new_non_overwriting(t, d)
            }
            fn replace_existing(
                &self,
                d: &Path,
                t: &Path,
                b: Option<&Path>,
            ) -> Result<(), Win32Error> {
                WindowsSaveOps.replace_existing(d, t, b)
            }
            fn remove_file(&self, p: &Path) -> Result<(), AppError> {
                WindowsSaveOps.remove_file(p)
            }
            fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
                WindowsSaveOps.remove_verified_backup(p, e)
            }
            fn path_exists(&self, p: &Path) -> bool {
                WindowsSaveOps.path_exists(p)
            }
        }

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate.clone(), &WindowsSaveOps).unwrap();
        let old_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "8-2照合障害")
            .unwrap();
        let ops = BackupVerifyFaultOps {
            mode,
            last_bak: std::sync::Mutex::new(None),
        };
        let err = session
            .save_as(&path_b, &confirm_existing(&path_b), &ops)
            .unwrap_err();
        let SaveFailure::Uncertain {
            preserved_paths, ..
        } = err
        else {
            panic!("expected Uncertain for {mode}, got {err:?}");
        };
        let bak_p = ops.last_bak.lock().unwrap().clone().unwrap();
        assert!(bak_p.exists(), "backup must be preserved on {mode}");
        assert!(preserved_paths.contains(&bak_p));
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
fn aud_59_stage_8_4_backup_swapped_before_delete_preserves_unrelated_file() {
    let dir = TempDir::new("aud59-8-4-bak-swap");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let raw_a = minimal_valid_html("初期A");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();
    fs::write(&path_b, &raw_a).unwrap();

    struct SwapBackupBeforeDeleteOps {
        last_bak: std::sync::Mutex<Option<PathBuf>>,
    }
    impl SaveOps for SwapBackupBeforeDeleteOps {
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
            let p = WindowsSaveOps.allocate_backup_path(d)?;
            *self.last_bak.lock().unwrap() = Some(p.clone());
            Ok(p)
        }
        fn rename_new_non_overwriting(&self, t: &Path, d: &Path) -> Result<(), Win32Error> {
            WindowsSaveOps.rename_new_non_overwriting(t, d)
        }
        fn replace_existing(&self, d: &Path, t: &Path, b: Option<&Path>) -> Result<(), Win32Error> {
            WindowsSaveOps.replace_existing(d, t, b)
        }
        fn remove_file(&self, p: &Path) -> Result<(), AppError> {
            WindowsSaveOps.remove_file(p)
        }
        fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
            WindowsSaveOps.remove_verified_backup(p, e)
        }
        fn path_exists(&self, p: &Path) -> bool {
            WindowsSaveOps.path_exists(p)
        }
        fn on_stage(&self, stage: SaveStage) {
            if stage == SaveStage::BeforeBackupDelete
                && let Some(bak) = self.last_bak.lock().unwrap().clone()
            {
                // Swap backup_path with an unrelated file right after Stage 8-2 verify!
                let aside = bak.with_extension("old-aside");
                fs::rename(&bak, &aside).unwrap();
                fs::write(&bak, b"unrelated-important-file-must-not-be-deleted").unwrap();
            }
        }
    }

    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    session
        .edit_profile_field(ProfileField::BasicSettings, "退避差し替え保護")
        .unwrap();
    let ops = SwapBackupBeforeDeleteOps {
        last_bak: std::sync::Mutex::new(None),
    };
    let outcome = session
        .save_as(&path_b, &confirm_existing(&path_b), &ops)
        .unwrap();
    let SaveOutcome::SavedWithBackupDeleteWarning {
        dest, backup_path, ..
    } = outcome
    else {
        panic!("expected SavedWithBackupDeleteWarning when backup swapped, got {outcome:?}");
    };
    assert_eq!(dest, path_b);
    assert!(
        backup_path.exists(),
        "swapped unrelated file at backup_path MUST NOT be deleted!"
    );
    assert_eq!(
        fs::read(&backup_path).unwrap(),
        b"unrelated-important-file-must-not-be-deleted"
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    assert_eq!(session.save_capability(), SaveCapability::Available);
    assert!(!session.dirty());
}

#[test]
fn aud_59_cancel_save_request_preserves_all_state() {
    let dir = TempDir::new("aud59-cancel");
    let path_a = dir.path().join("a.html");
    let path_b = dir.path().join("b.html");
    let raw_a = minimal_valid_html("初期A");
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).unwrap();

    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    let base_sha = session.verified_baseline().sha256();
    session
        .edit_profile_field(ProfileField::BasicSettings, "取消される保存要求")
        .unwrap();

    let req = session.begin_save(&path_b, SaveDestination::New).unwrap();
    assert!(!session.can_start_save(), "in-flight save blocks re-entry");
    session.cancel_save(req).unwrap();

    assert!(!path_b.exists());
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    assert_eq!(session.verified_baseline().sha256(), base_sha);
    assert_eq!(
        session.profile_value(ProfileField::BasicSettings),
        Some("取消される保存要求")
    );
    assert!(session.dirty());
    assert!(session.recovery_retained());
    assert_eq!(session.last_saved_dir(), None);
    assert_eq!(session.save_capability(), SaveCapability::Available);
    assert!(
        session.can_start_save(),
        "can_start_save restored after cancel"
    );
}

#[test]
fn aud_63_stale_save_undo_redo_dirty_and_recovery_transitions() {
    // AUD63-01: B保存完了後、結果反映前にUndoでAへ戻す
    {
        let dir = TempDir::new("aud63-01");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, minimal_valid_html("初期A")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let base_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();
        let req = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let saved_gen = req.saved_generation();
        let exec = execute_save(req, |_| saved_gen, &WindowsSaveOps);
        assert!(exec.is_ok());

        assert!(session.undo().unwrap());
        let gen_after_undo = session.generation();
        assert_ne!(gen_after_undo, saved_gen);

        let outcome = session.apply_save_result(exec).unwrap();
        assert_eq!(
            outcome,
            SaveOutcome::Saved {
                dest: path_b.clone(),
                post_publish_edit_pending: true,
            }
        );
        assert_eq!(
            load_character_sheet(fs::read(&path_b).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("初期A")
        );
        assert_eq!(session.verified_baseline().sha256(), base_sha);
        assert!(session.dirty(), "AUD63-01: disk=B, live=A -> dirty=true");
        assert!(session.recovery_retained());
        assert_eq!(session.generation(), gen_after_undo);
        assert_eq!(session.last_saved_dir(), None);
        assert_eq!(session.save_capability(), SaveCapability::Available);
        // Undo/Redo history preserved
        assert!(session.redo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert!(session.dirty());
    }

    // AUD63-02: B保存完了後、結果反映前にUndo→RedoでBへ戻る
    // (Generation advanced, so VerifiedBaseline remains A per R2 contract; live=B != baseline=A -> dirty=true)
    {
        let dir = TempDir::new("aud63-02");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, minimal_valid_html("初期A")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let base_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();
        let req = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let saved_gen = req.saved_generation();
        let exec = execute_save(req, |_| saved_gen, &WindowsSaveOps);
        assert!(exec.is_ok());

        assert!(session.undo().unwrap());
        assert!(session.redo().unwrap());
        let gen_after_redo = session.generation();
        assert_ne!(gen_after_redo, saved_gen);

        let outcome = session.apply_save_result(exec).unwrap();
        assert_eq!(
            outcome,
            SaveOutcome::Saved {
                dest: path_b.clone(),
                post_publish_edit_pending: true,
            }
        );
        assert_eq!(
            load_character_sheet(fs::read(&path_b).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert_eq!(session.verified_baseline().sha256(), base_sha);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.generation(), gen_after_redo);
        assert_eq!(session.last_saved_dir(), None);
        assert_eq!(session.save_capability(), SaveCapability::Available);
    }

    // AUD63-03: B保存完了後、結果反映前にCへ再編集する
    {
        let dir = TempDir::new("aud63-03");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, minimal_valid_html("初期A")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let base_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();
        let req = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let saved_gen = req.saved_generation();
        let exec = execute_save(req, |_| saved_gen, &WindowsSaveOps);
        assert!(exec.is_ok());

        session
            .edit_profile_field(ProfileField::BasicSettings, "編集C")
            .unwrap();
        let gen_c = session.generation();
        let outcome = session.apply_save_result(exec).unwrap();
        assert!(matches!(
            outcome,
            SaveOutcome::Saved {
                post_publish_edit_pending: true,
                ..
            }
        ));
        assert_eq!(
            load_character_sheet(fs::read(&path_b).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集C")
        );
        assert_eq!(session.verified_baseline().sha256(), base_sha);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert_eq!(session.generation(), gen_c);
        assert_eq!(session.last_saved_dir(), None);
        assert_eq!(session.save_capability(), SaveCapability::Available);
    }

    // AUD63-04, AUD63-05, AUD63-06: 複数回Undoで旧保存基準へ戻す → 繰り返しUndo/Redo → 再度の正常保存で解除
    {
        let dir = TempDir::new("aud63-04-05-06");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        let path_d = dir.path().join("d.html");
        fs::write(&path_a, minimal_valid_html("初期A")).unwrap();

        let mut session =
            Session::open_file(&path_a, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let base_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "中間X")
            .unwrap();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();
        let req = session.begin_save(&path_b, SaveDestination::New).unwrap();
        let saved_gen = req.saved_generation();
        let exec = execute_save(req, |_| saved_gen, &WindowsSaveOps);
        assert!(exec.is_ok());

        // Multiple Undos back to old baseline A
        assert!(session.undo().unwrap());
        assert!(session.undo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("初期A")
        );
        let outcome = session.apply_save_result(exec).unwrap();
        assert!(matches!(
            outcome,
            SaveOutcome::Saved {
                post_publish_edit_pending: true,
                ..
            }
        ));
        assert_eq!(session.verified_baseline().sha256(), base_sha);
        assert!(session.dirty(), "AUD63-04: multi-undo to A must stay dirty");
        assert!(session.recovery_retained());
        assert_eq!(session.last_saved_dir(), None);

        // AUD63-06: Repeated Undo/Redo after generation mismatch keeps dirty/recovery consistent
        assert!(session.redo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("中間X")
        );
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert!(session.redo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("編集B")
        );
        assert!(session.dirty());
        assert!(session.recovery_retained());
        assert!(session.undo().unwrap());
        assert!(session.undo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("初期A")
        );
        assert!(session.dirty());
        assert!(session.recovery_retained());

        // AUD63-05: Subsequent normal save clears dirty and recovery_retained and updates baseline
        let gen_before_d = session.generation();
        let outcome_d = session
            .save_as(&path_d, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        assert_eq!(
            outcome_d,
            SaveOutcome::Saved {
                dest: path_d.clone(),
                post_publish_edit_pending: false,
            }
        );
        assert_eq!(
            load_character_sheet(fs::read(&path_d).unwrap())
                .unwrap()
                .profile_value(ProfileField::BasicSettings),
            Some("初期A")
        );
        assert_ne!(session.generation(), gen_before_d);
        assert!(!session.dirty(), "AUD63-05: clean save clears dirty");
        assert!(!session.recovery_retained());
        assert_eq!(session.last_saved_dir(), Some(dir.path()));
        assert_eq!(session.save_capability(), SaveCapability::Available);
        // Undo/Redo history still intact after clean save
        assert!(session.redo().unwrap());
        assert_eq!(
            session.profile_value(ProfileField::BasicSettings),
            Some("中間X")
        );
        assert!(session.dirty());
        assert!(session.undo().unwrap());
        assert!(!session.dirty());
    }

    // AUD63-07: 世代不一致と保存失敗 / SaveUncertain の併発
    {
        let dir = TempDir::new("aud63-07");
        let path_a = dir.path().join("a.html");
        let path_b = dir.path().join("b.html");
        fs::write(&path_a, minimal_valid_html("初期A")).unwrap();
        fs::write(&path_b, minimal_valid_html("初期A")).unwrap();

        let gate = ProcessSaveGate::new();
        let mut session = Session::open_file(&path_a, gate, &WindowsSaveOps).unwrap();
        let base_sha = session.verified_baseline().sha256();
        session
            .edit_profile_field(ProfileField::BasicSettings, "編集B")
            .unwrap();
        let req = session
            .begin_save(&path_b, confirm_existing(&path_b))
            .unwrap();
        let saved_gen = req.saved_generation();
        let fault_ops = FaultOps {
            corrupt_dest_after_publish: true,
            ..Default::default()
        };
        let exec_err = execute_save(req, |_| saved_gen, &fault_ops);
        assert!(exec_err.is_err());
        // User undoes to A before applying the Uncertain failure
        assert!(session.undo().unwrap());
        let err = session.apply_save_result(exec_err).unwrap_err();
        assert!(matches!(err, SaveFailure::Uncertain { .. }));
        assert!(matches!(
            session.save_capability(),
            SaveCapability::SaveUncertain { .. }
        ));
        assert!(!session.can_start_save());
        assert!(session.recovery_retained());
        assert_eq!(session.verified_baseline().sha256(), base_sha);
        assert_eq!(session.last_saved_dir(), None);
        // Even Undo/Redo cannot clear SaveUncertain or recovery_retained
        assert!(session.redo().unwrap());
        assert!(session.undo().unwrap());
        assert!(!session.can_start_save());
        assert!(session.recovery_retained());
    }
}

#[test]
fn aud_64_save_request_identity_correlation_and_gate_checks() {
    let dir = TempDir::new("aud64");
    let path_a1 = dir.path().join("a1.html");
    let path_a2 = dir.path().join("a2.html");
    fs::write(&path_a1, minimal_valid_html("初期1")).unwrap();
    fs::write(&path_a2, minimal_valid_html("初期2")).unwrap();

    // AUD64-01 & AUD64-06: Reject result from another session with the exact same SessionGeneration,
    // AND preserve session_a's own active in-flight save request!
    {
        let gate = ProcessSaveGate::new();
        let mut session_a = Session::open_file(&path_a1, gate.clone(), &WindowsSaveOps).unwrap();
        let mut session_b = Session::open_file(&path_a2, gate, &WindowsSaveOps).unwrap();
        assert_ne!(session_a.session_id(), session_b.session_id());

        // Both advance to the exact same SessionGeneration (2)
        session_a
            .edit_profile_field(ProfileField::BasicSettings, "セッションA編集")
            .unwrap();
        session_b
            .edit_profile_field(ProfileField::BasicSettings, "セッションB編集")
            .unwrap();
        assert_eq!(session_a.generation(), session_b.generation());

        let dest_a = dir.path().join("out_a1.html");
        let dest_b = dir.path().join("out_b1.html");
        let req_a = session_a.begin_save(&dest_a, SaveDestination::New).unwrap();
        let req_b = session_b.begin_save(&dest_b, SaveDestination::New).unwrap();
        let req_a_id = req_a.request_id();

        let gen_b = req_b.saved_generation();
        let res_b = execute_save(req_b, |_| gen_b, &WindowsSaveOps);
        assert!(res_b.is_ok());

        // Delivering session_b's result to session_a MUST fail with MismatchedSaveResult
        // and MUST NOT clear session_a's active in-flight request!
        assert_eq!(
            session_a.apply_save_result(res_b).unwrap_err(),
            SaveFailure::MismatchedSaveResult
        );
        assert_eq!(session_a.in_flight_request_id(), Some(req_a_id));
        assert!(!session_a.can_start_save());
        assert_eq!(session_a.last_saved_dir(), None);

        // session_a's legitimate request req_a still completes cleanly!
        let gen_a = req_a.saved_generation();
        let res_a = execute_save(req_a, |_| gen_a, &WindowsSaveOps);
        assert!(matches!(
            session_a.apply_save_result(res_a).unwrap(),
            SaveOutcome::Saved {
                post_publish_edit_pending: false,
                ..
            }
        ));
        assert_eq!(session_a.in_flight_request_id(), None);
        assert!(session_a.can_start_save());
    }

    // AUD64-02 & AUD64-09 & AUD64-10: Reject cancel with another session's request without
    // releasing session_a's lock; valid cancel unlocks next begin_save; valid save unlocks next.
    {
        let gate = ProcessSaveGate::new();
        let mut session_a = Session::open_file(&path_a1, gate.clone(), &WindowsSaveOps).unwrap();
        let mut session_b = Session::open_file(&path_a2, gate, &WindowsSaveOps).unwrap();

        let dest_a = dir.path().join("out_a2.html");
        let dest_a_next = dir.path().join("out_a2_next.html");
        let dest_b = dir.path().join("out_b2.html");
        let req_a = session_a.begin_save(&dest_a, SaveDestination::New).unwrap();
        let req_b = session_b.begin_save(&dest_b, SaveDestination::New).unwrap();
        let req_a_id = req_a.request_id();

        // AUD64-02: Cancelling session_a using session_b's request fails and keeps req_a active
        assert_eq!(
            session_a.cancel_save(req_b).unwrap_err(),
            SaveFailure::MismatchedSaveRequest
        );
        assert_eq!(session_a.in_flight_request_id(), Some(req_a_id));
        assert!(!session_a.can_start_save());

        // AUD64-09: Valid cancel releases lock so a new save request can start
        session_a.cancel_save(req_a).unwrap();
        assert_eq!(session_a.in_flight_request_id(), None);
        assert!(session_a.can_start_save());

        // AUD64-10: Normal completion releases lock so subsequent save request succeeds
        let req_a2 = session_a.begin_save(&dest_a, SaveDestination::New).unwrap();
        let g = req_a2.saved_generation();
        let res_a2 = execute_save(req_a2, |_| g, &WindowsSaveOps);
        session_a.apply_save_result(res_a2).unwrap();
        assert!(session_a.can_start_save());
        let req_a3 = session_a
            .begin_save(&dest_a_next, SaveDestination::New)
            .unwrap();
        let g3 = req_a3.saved_generation();
        let res_a3 = execute_save(req_a3, |_| g3, &WindowsSaveOps);
        session_a.apply_save_result(res_a3).unwrap();
        assert!(dest_a_next.exists());
    }

    // AUD64-07: Another session latches SaveUncertain AFTER req was created -> execute_save blocks!
    {
        let gate = ProcessSaveGate::new();
        let mut session_a = Session::open_file(&path_a1, gate.clone(), &WindowsSaveOps).unwrap();
        let dest_blocked = dir.path().join("blocked_entry.html");
        let req_a = session_a
            .begin_save(&dest_blocked, SaveDestination::New)
            .unwrap();
        let gen_a = req_a.saved_generation();

        // Another session sharing `gate` enters SaveUncertain
        gate.latch_uncertain("other session failed post-publish", vec![]);
        let res = execute_save(req_a, |_| gen_a, &WindowsSaveOps);
        assert!(matches!(
            session_a.apply_save_result(res),
            Err(SaveFailure::SaveBlockedByCapability(
                SaveCapability::SaveUncertain { .. }
            ))
        ));
        assert!(
            !dest_blocked.exists(),
            "AUD64-07: must not write destination when gate closed after begin_save"
        );
    }

    // AUD64-08: Shared ProcessSaveGate closes right before Stage 7 publish -> temp deleted, no publish!
    {
        let gate = ProcessSaveGate::new();
        let mut session_a = Session::open_file(&path_a1, gate.clone(), &WindowsSaveOps).unwrap();
        let dest_blocked = dir.path().join("blocked_stage7.html");
        let req_a = session_a
            .begin_save(&dest_blocked, SaveDestination::New)
            .unwrap();
        let gen_a = req_a.saved_generation();

        struct CloseGateBeforePublishOps {
            gate: ProcessSaveGate,
            last_temp: std::sync::Mutex<Option<PathBuf>>,
        }
        impl SaveOps for CloseGateBeforePublishOps {
            fn probe_file(&self, p: &Path) -> TargetProbe {
                WindowsSaveOps.probe_file(p)
            }
            fn read_bytes(&self, p: &Path) -> Result<Vec<u8>, AppError> {
                WindowsSaveOps.read_bytes(p)
            }
            fn write_temp_and_sync(&self, d: &Path, b: &[u8]) -> Result<PathBuf, AppError> {
                let p = WindowsSaveOps.write_temp_and_sync(d, b)?;
                *self.last_temp.lock().unwrap() = Some(p.clone());
                Ok(p)
            }
            fn allocate_backup_path(&self, d: &Path) -> Result<PathBuf, AppError> {
                WindowsSaveOps.allocate_backup_path(d)
            }
            fn rename_new_non_overwriting(&self, t: &Path, d: &Path) -> Result<(), Win32Error> {
                WindowsSaveOps.rename_new_non_overwriting(t, d)
            }
            fn replace_existing(
                &self,
                d: &Path,
                t: &Path,
                b: Option<&Path>,
            ) -> Result<(), Win32Error> {
                WindowsSaveOps.replace_existing(d, t, b)
            }
            fn remove_file(&self, p: &Path) -> Result<(), AppError> {
                WindowsSaveOps.remove_file(p)
            }
            fn remove_verified_backup(&self, p: &Path, e: &TargetSnapshot) -> Result<(), AppError> {
                WindowsSaveOps.remove_verified_backup(p, e)
            }
            fn path_exists(&self, p: &Path) -> bool {
                WindowsSaveOps.path_exists(p)
            }
            fn on_stage(&self, stage: SaveStage) {
                if stage == SaveStage::BeforePublish {
                    self.gate
                        .latch_uncertain("gate closed right before publish", vec![]);
                }
            }
        }

        let ops = CloseGateBeforePublishOps {
            gate,
            last_temp: std::sync::Mutex::new(None),
        };
        let res = execute_save(req_a, |_| gen_a, &ops);
        assert!(matches!(
            session_a.apply_save_result(res),
            Err(SaveFailure::SaveBlockedByCapability(
                SaveCapability::SaveUncertain { .. }
            ))
        ));
        assert!(
            !dest_blocked.exists(),
            "AUD64-08: must not publish when gate closed at Stage 7"
        );
        let temp = ops.last_temp.lock().unwrap().clone().unwrap();
        assert!(
            !temp.exists(),
            "temp file must be cleaned up on Stage 7 gate abort"
        );
    }
}
