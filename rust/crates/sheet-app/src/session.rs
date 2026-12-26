// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Session state, Undo/Redo, `VerifiedBaseline`, `SaveCapability`, and 8-stage atomic save.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sheet_core::{
    CharacterSheet, CharacterSheetDraft, ProfileField, load_character_sheet, render_and_verify,
};

use crate::identity::{
    InitialOriginalPin, SaveDestination, Sha256Digest, TargetProbe, TargetSnapshot,
};
use crate::ops::{SaveOps, SaveStage};
use crate::{AppError, SaveFailure, Win32Error};

pub const ERROR_UNABLE_TO_REMOVE_REPLACED: u32 = 1175;
pub const ERROR_UNABLE_TO_MOVE_REPLACEMENT: u32 = 1176;
pub const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: u32 = 1177;

/// Monotonic session generation counter used to guard pre-publish and post-publish races (AUD-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionGeneration(u64);

impl SessionGeneration {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// Process-wide save capability axis, independent of `EditState` (AUD-36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveCapability {
    Available,
    SaveUncertain {
        cause: String,
        preserved_paths: Vec<PathBuf>,
    },
    SetupFailed(String),
}

/// Shared process-level gate enforcing that `SaveUncertain` persists across edits, Undo/Redo,
/// and sheet switches for the remainder of the process lifetime (AUD-36).
#[derive(Debug, Clone)]
pub struct ProcessSaveGate {
    state: Arc<Mutex<SaveCapability>>,
}

impl Default for ProcessSaveGate {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessSaveGate {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(SaveCapability::Available)),
        }
    }

    pub fn capability(&self) -> SaveCapability {
        match self.state.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self.capability(), SaveCapability::Available)
    }

    /// Latches the process into `SaveUncertain`. Irreversible within the process (AUD-36).
    pub fn latch_uncertain(&self, cause: impl Into<String>, preserved_paths: Vec<PathBuf>) {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if !matches!(*guard, SaveCapability::SaveUncertain { .. }) {
            *guard = SaveCapability::SaveUncertain {
                cause: cause.into(),
                preserved_paths,
            };
        }
    }
}

/// Verified baseline sheet used as the base for subsequent local patches and `dirty` comparison.
#[derive(Debug, Clone)]
pub struct VerifiedBaseline {
    sheet: CharacterSheet,
    sha256: Sha256Digest,
    path: PathBuf,
}

impl VerifiedBaseline {
    pub fn sheet(&self) -> &CharacterSheet {
        &self.sheet
    }

    pub fn sha256(&self) -> Sha256Digest {
        self.sha256
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Outcome of a completed `save_as` operation (Stage 8-3 / 8-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Normal verified save (new destination, or existing destination with matching backup deleted).
    Saved {
        dest: PathBuf,
        post_publish_edit_pending: bool,
    },
    /// Output and backup hash match were verified, but deleting the unneeded backup failed.
    /// Distinct from `SaveUncertain`: `SaveCapability` remains `Available` (AUD-52).
    SavedWithBackupDeleteWarning {
        dest: PathBuf,
        backup_path: PathBuf,
        delete_error: String,
        post_publish_edit_pending: bool,
    },
    /// Output verified, but backup hash differed from `H_pre` (TOCTOU external update detected).
    /// Backup is preserved and NOT deleted; both paths are reported (AUD-44 / AUD-52).
    ExternalUpdateDetected {
        dest: PathBuf,
        backup_path: PathBuf,
        post_publish_edit_pending: bool,
    },
}

/// Active editing session for one loaded character sheet.
pub struct Session {
    gate: ProcessSaveGate,
    initial_original: InitialOriginalPin,
    verified_baseline: VerifiedBaseline,
    current_profile: BTreeMap<ProfileField, String>,
    draft: CharacterSheetDraft,
    undo_stack: Vec<BTreeMap<ProfileField, String>>,
    redo_stack: Vec<BTreeMap<ProfileField, String>>,
    last_saved_dir: Option<PathBuf>,
    generation: SessionGeneration,
    saving_in_flight: bool,
    recovery_retained: bool,
}

impl Session {
    /// Opens an HTML character sheet file, pinning `InitialOriginalPin` and `VerifiedBaseline`.
    pub fn open_file(
        path: impl AsRef<Path>,
        gate: ProcessSaveGate,
        ops: &dyn SaveOps,
    ) -> Result<Self, AppError> {
        let path = path.as_ref().to_path_buf();
        let probe = ops.probe_file(&path);
        let (identity, sha256) = match probe {
            TargetProbe::Existing {
                identity, sha256, ..
            } => (identity, sha256),
            TargetProbe::NotFound => {
                return Err(AppError::Io(format!(
                    "original sheet not found: {}",
                    path.display()
                )));
            }
            TargetProbe::Indeterminate { code, message } => {
                return Err(AppError::IndeterminateFile { code, message });
            }
        };

        let bytes = ops.read_bytes(&path)?;
        if Sha256Digest::of(&bytes) != sha256 {
            return Err(AppError::Io(
                "original sheet changed while being opened".to_owned(),
            ));
        }
        let sheet = load_character_sheet(bytes)?;
        let initial_original = InitialOriginalPin::new(path.clone(), identity, sha256);
        let current_profile = snapshot_profile(&sheet);
        let verified_baseline = VerifiedBaseline {
            sheet,
            sha256,
            path,
        };

        Ok(Self {
            gate,
            initial_original,
            verified_baseline,
            current_profile,
            draft: CharacterSheetDraft::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_saved_dir: None,
            generation: SessionGeneration::new(1),
            saving_in_flight: false,
            recovery_retained: false,
        })
    }

    pub fn initial_original(&self) -> &InitialOriginalPin {
        &self.initial_original
    }

    pub fn verified_baseline(&self) -> &VerifiedBaseline {
        &self.verified_baseline
    }

    pub fn generation(&self) -> SessionGeneration {
        self.generation
    }

    pub fn save_capability(&self) -> SaveCapability {
        self.gate.capability()
    }

    /// Single gate for all save entry points (button, menu, shortcut, close dialog) (AUD-36).
    pub fn can_start_save(&self) -> bool {
        self.gate.is_available() && !self.saving_in_flight
    }

    pub fn last_saved_dir(&self) -> Option<&Path> {
        self.last_saved_dir.as_deref()
    }

    pub fn recovery_retained(&self) -> bool {
        self.recovery_retained
    }

    /// Returns `true` if current profile values differ from `VerifiedBaseline` (AUD-35).
    pub fn dirty(&self) -> bool {
        self.draft.has_changes()
    }

    pub fn profile_value(&self, field: ProfileField) -> Option<&str> {
        self.current_profile.get(&field).map(String::as_str)
    }

    /// Edits a profile field, recording Undo history and updating sparse draft against `VerifiedBaseline`.
    pub fn edit_profile_field(
        &mut self,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<(), AppError> {
        let new_value = new_value.into();
        if self.current_profile.get(&field) == Some(&new_value) {
            return Ok(());
        }
        let mut next_draft = self.draft.clone();
        next_draft.set_profile_field(self.verified_baseline.sheet(), field, new_value.clone())?;

        self.undo_stack.push(self.current_profile.clone());
        self.redo_stack.clear();
        self.current_profile.insert(field, new_value);
        self.draft = next_draft;
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
        Ok(())
    }

    /// Undoes the last profile edit. Works across verified saves while preserving `dirty` accuracy.
    /// Never clears `recovery_retained` while `SaveUncertain` is active (AUD-36 / AUD-52).
    pub fn undo(&mut self) -> Result<bool, AppError> {
        let Some(prev) = self.undo_stack.pop() else {
            return Ok(false);
        };
        let next_draft = rebuild_draft(self.verified_baseline.sheet(), &prev)?;
        self.redo_stack.push(self.current_profile.clone());
        self.current_profile = prev;
        self.draft = next_draft;
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
        Ok(true)
    }

    /// Redoes the last undone profile edit.
    /// Never clears `recovery_retained` while `SaveUncertain` is active (AUD-36 / AUD-52).
    pub fn redo(&mut self) -> Result<bool, AppError> {
        let Some(next) = self.redo_stack.pop() else {
            return Ok(false);
        };
        let next_draft = rebuild_draft(self.verified_baseline.sheet(), &next)?;
        self.undo_stack.push(self.current_profile.clone());
        self.current_profile = next;
        self.draft = next_draft;
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
        Ok(true)
    }

    /// Executes the 8-stage protected Save As protocol (AUD-35/36/37/39/42/43/44/52/57).
    pub fn save_as(
        &mut self,
        dest: impl AsRef<Path>,
        destination: &SaveDestination,
        ops: &dyn SaveOps,
    ) -> Result<SaveOutcome, SaveFailure> {
        if !self.can_start_save() {
            return Err(SaveFailure::SaveBlockedByCapability(self.save_capability()));
        }

        let dest = dest.as_ref();
        let Some(dest_dir) = dest.parent() else {
            return Err(SaveFailure::PrePublishAborted(
                "destination has no parent directory".to_owned(),
            ));
        };

        self.saving_in_flight = true;
        let result = self.save_as_inner(dest, dest_dir, destination, ops);
        self.saving_in_flight = false;
        result
    }

    fn save_as_inner(
        &mut self,
        dest: &Path,
        dest_dir: &Path,
        destination: &SaveDestination,
        ops: &dyn SaveOps,
    ) -> Result<SaveOutcome, SaveFailure> {
        // Stage 1: Verify initial original pin & probe destination identity/metadata/hash.
        self.verify_original_unchanged(ops)
            .map_err(SaveFailure::PrePublishAborted)?;

        let initial_dest_probe = ops.probe_file(dest);
        let initial_existing: Option<TargetSnapshot> = match (destination, initial_dest_probe) {
            (_, TargetProbe::Indeterminate { code, message }) => {
                return Err(SaveFailure::IndeterminateTarget { code, message });
            }
            (SaveDestination::New, TargetProbe::NotFound) => None,
            (SaveDestination::New, TargetProbe::Existing { identity, .. }) => {
                if identity.same_physical_file(self.initial_original.identity()) {
                    return Err(SaveFailure::OriginalOverwriteRejected);
                }
                return Err(SaveFailure::OverwriteConfirmationRequired);
            }
            (SaveDestination::ConfirmedOverwrite(_), TargetProbe::NotFound) => {
                return Err(SaveFailure::ExternalUpdateBeforePublish);
            }
            (
                SaveDestination::ConfirmedOverwrite(confirmed),
                TargetProbe::Existing {
                    identity,
                    file_size,
                    last_write_time,
                    sha256,
                },
            ) => {
                if identity.same_physical_file(self.initial_original.identity()) {
                    return Err(SaveFailure::OriginalOverwriteRejected);
                }
                if !confirmed.matches(&identity, file_size, last_write_time, sha256) {
                    return Err(SaveFailure::ExternalUpdateBeforePublish);
                }
                Some(TargetSnapshot {
                    identity,
                    file_size,
                    last_write_time,
                    sha256,
                })
            }
        };

        // Stage 2: Post-confirmation hook & pre-publish generation check.
        ops.on_stage(SaveStage::AfterTargetConfirm);
        if ops.generation_changed_externally(SaveStage::AfterTargetConfirm) {
            return Err(SaveFailure::GenerationChangedBeforePublish);
        }

        // Stage 3: Render in memory with runtime invariant-segment byte verification.
        let rendered = render_and_verify(self.verified_baseline.sheet(), &self.draft)
            .map_err(|e| SaveFailure::PrePublishAborted(e.to_string()))?;
        let rendered_sha = Sha256Digest::of(rendered.bytes());

        // Stage 4 & 5: Same-directory exclusive temp file + write_all + sync_all.
        let temp_path = ops
            .write_temp_and_sync(dest_dir, rendered.bytes())
            .map_err(|e| SaveFailure::PrePublishAborted(e.to_string()))?;

        // Stage 6: Reload temp file and verify byte equality + parse integrity.
        let temp_bytes = match ops.read_bytes(&temp_path) {
            Ok(b) => b,
            Err(e) => {
                let _ = ops.remove_file(&temp_path);
                return Err(SaveFailure::PrePublishAborted(format!(
                    "temp reload read failed: {e}"
                )));
            }
        };
        if Sha256Digest::of(&temp_bytes) != rendered_sha
            || load_character_sheet(temp_bytes).is_err()
        {
            let _ = ops.remove_file(&temp_path);
            return Err(SaveFailure::PrePublishAborted(
                "temp file reload verification failed".to_owned(),
            ));
        }

        // Stage 7: Final pre-publish re-check (generation, original pin, destination state).
        ops.on_stage(SaveStage::BeforePublish);
        if ops.generation_changed_externally(SaveStage::BeforePublish) {
            let _ = ops.remove_file(&temp_path);
            return Err(SaveFailure::GenerationChangedBeforePublish);
        }
        if let Err(msg) = self.verify_original_unchanged(ops) {
            let _ = ops.remove_file(&temp_path);
            return Err(SaveFailure::PrePublishAborted(msg));
        }

        let pre_publish_dest = ops.probe_file(dest);
        let existing_h_pre: Option<Sha256Digest> = match (&initial_existing, pre_publish_dest) {
            (None, TargetProbe::NotFound) => None,
            (None, TargetProbe::Existing { identity, .. }) => {
                let _ = ops.remove_file(&temp_path);
                if identity.same_physical_file(self.initial_original.identity()) {
                    return Err(SaveFailure::OriginalOverwriteRejected);
                }
                return Err(SaveFailure::ExternalUpdateBeforePublish);
            }
            (
                Some(init),
                TargetProbe::Existing {
                    identity,
                    file_size,
                    last_write_time,
                    sha256,
                },
            ) => {
                if identity.same_physical_file(self.initial_original.identity()) {
                    let _ = ops.remove_file(&temp_path);
                    return Err(SaveFailure::OriginalOverwriteRejected);
                }
                if !init.matches(&identity, file_size, last_write_time, sha256) {
                    let _ = ops.remove_file(&temp_path);
                    return Err(SaveFailure::ExternalUpdateBeforePublish);
                }
                Some(sha256)
            }
            (Some(_), TargetProbe::NotFound) => {
                let _ = ops.remove_file(&temp_path);
                return Err(SaveFailure::ExternalUpdateBeforePublish);
            }
            (_, TargetProbe::Indeterminate { code, message }) => {
                let _ = ops.remove_file(&temp_path);
                return Err(SaveFailure::IndeterminateTarget { code, message });
            }
        };

        // Publish: New target -> non-overwriting rename; Existing target -> ReplaceFileW(flags=0) + backup.
        let backup_path: Option<PathBuf> = match existing_h_pre {
            None => {
                if let Err(win32) = ops.rename_new_non_overwriting(&temp_path, dest) {
                    let _ = ops.remove_file(&temp_path);
                    return Err(SaveFailure::PrePublishAborted(format!(
                        "non-overwriting publish failed: {win32}"
                    )));
                }
                None
            }
            Some(h_pre) => {
                let bak = match ops.allocate_backup_path(dest_dir) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = ops.remove_file(&temp_path);
                        return Err(SaveFailure::PrePublishAborted(e.to_string()));
                    }
                };
                if let Err(win32) = ops.replace_existing(dest, &temp_path, Some(&bak)) {
                    return Err(
                        self.handle_replace_error(win32, dest, &temp_path, &bak, h_pre, ops)
                    );
                }
                Some(bak)
            }
        };

        // =========================================================================
        // Stage 8 (AUD-52 unified order):
        // NO baseline update, recovery discard, or success notification before 8-1 & 8-2 pass!
        // =========================================================================

        // Stage 8-1: Published target reload, byte & diagnostic check, original pin check, generation check.
        ops.on_stage(SaveStage::AfterPublishBeforeReload);
        let published_identity = match ops.probe_file(dest) {
            TargetProbe::Existing {
                identity, sha256, ..
            } if sha256 == rendered_sha => identity,
            _ => {
                return Err(self.enter_uncertain(
                    "stage 8-1 published probe failed or hash mismatch".to_owned(),
                    collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
                ));
            }
        };
        let published_bytes = match ops.read_bytes(dest) {
            Ok(b) => b,
            Err(e) => {
                return Err(self.enter_uncertain(
                    format!("stage 8-1 published reload read failed: {e}"),
                    collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
                ));
            }
        };
        if Sha256Digest::of(&published_bytes) != rendered_sha {
            return Err(self.enter_uncertain(
                "stage 8-1 published bytes did not match rendered output".to_owned(),
                collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
            ));
        }
        let reloaded_sheet = match load_character_sheet(published_bytes) {
            Ok(s) => s,
            Err(e) => {
                return Err(self.enter_uncertain(
                    format!("stage 8-1 published sheet reload validation failed: {e}"),
                    collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
                ));
            }
        };
        if let Err(msg) = self.verify_original_unchanged(ops) {
            return Err(self.enter_uncertain(
                format!("stage 8-1 original pin verification failed: {msg}"),
                collect_surviving_paths(
                    ops,
                    &[
                        Some(self.initial_original.path()),
                        Some(dest),
                        backup_path.as_deref(),
                    ],
                ),
            ));
        }
        let post_publish_edit_pending =
            ops.generation_changed_externally(SaveStage::AfterPublishBeforeReload);

        // Stage 8-2: Backup verification (existing-target replacement only):
        // verify existence, distinct FileIdentity, and content hash vs H_pre (AUD-52).
        let backup_external_update: Option<bool> = match (&backup_path, existing_h_pre) {
            (Some(bak), Some(h_pre)) => {
                ops.on_stage(SaveStage::BeforeBackupVerify);
                match ops.probe_file(bak) {
                    TargetProbe::Existing {
                        identity, sha256, ..
                    } => {
                        if identity.same_physical_file(self.initial_original.identity())
                            || identity.same_physical_file(&published_identity)
                        {
                            return Err(self.enter_uncertain(
                                "stage 8-2 backup identity collided with original or destination"
                                    .to_owned(),
                                collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                            ));
                        }
                        let bak_bytes = match ops.read_bytes(bak) {
                            Ok(b) => b,
                            Err(e) => {
                                return Err(self.enter_uncertain(
                                    format!("stage 8-2 backup read failed: {e}"),
                                    collect_surviving_paths(
                                        ops,
                                        &[Some(dest), Some(bak.as_path())],
                                    ),
                                ));
                            }
                        };
                        let actual_bak_sha = Sha256Digest::of(&bak_bytes);
                        if actual_bak_sha != sha256 {
                            return Err(self.enter_uncertain(
                                "stage 8-2 backup changed during verification".to_owned(),
                                collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                            ));
                        }
                        Some(actual_bak_sha != h_pre)
                    }
                    TargetProbe::NotFound => {
                        return Err(self.enter_uncertain(
                            "stage 8-2 backup file disappeared before verification".to_owned(),
                            collect_surviving_paths(ops, &[Some(dest)]),
                        ));
                    }
                    TargetProbe::Indeterminate { code, message } => {
                        return Err(self.enter_uncertain(
                            format!(
                                "stage 8-2 backup verification indeterminate ({code}): {message}"
                            ),
                            collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                        ));
                    }
                }
            }
            _ => None,
        };

        // Stage 8-3 & 8-4: Apply verified state update and safe backup deletion.
        // AUD-39 / S1-07: Only update VerifiedBaseline when generation still matches;
        // if a post-publish edit occurred, retain old baseline, dirty=true, and recovery_retained=true.
        if post_publish_edit_pending {
            self.recovery_retained = true;
        } else {
            self.verified_baseline = VerifiedBaseline {
                sheet: reloaded_sheet,
                sha256: rendered_sha,
                path: dest.to_path_buf(),
            };
            self.last_saved_dir = Some(dest_dir.to_path_buf());
            self.draft = rebuild_draft(self.verified_baseline.sheet(), &self.current_profile)
                .unwrap_or_default();
            self.recovery_retained = self.dirty();
            self.generation = self.generation.next();
        }

        match (backup_path, backup_external_update) {
            (Some(bak), Some(true)) => {
                // External update detected (H(backup) != H_pre): PRESERVE backup, warn both paths!
                Ok(SaveOutcome::ExternalUpdateDetected {
                    dest: dest.to_path_buf(),
                    backup_path: bak,
                    post_publish_edit_pending,
                })
            }
            (Some(bak), Some(false)) => {
                // Verified H(backup) == H_pre: safe to delete backup.
                ops.on_stage(SaveStage::BeforeBackupDelete);
                match ops.remove_file(&bak) {
                    Ok(()) => Ok(SaveOutcome::Saved {
                        dest: dest.to_path_buf(),
                        post_publish_edit_pending,
                    }),
                    Err(err) => Ok(SaveOutcome::SavedWithBackupDeleteWarning {
                        dest: dest.to_path_buf(),
                        backup_path: bak,
                        delete_error: err.to_string(),
                        post_publish_edit_pending,
                    }),
                }
            }
            _ => Ok(SaveOutcome::Saved {
                dest: dest.to_path_buf(),
                post_publish_edit_pending,
            }),
        }
    }

    fn handle_replace_error(
        &self,
        win32: Win32Error,
        dest: &Path,
        temp_path: &Path,
        backup_path: &Path,
        h_pre: Sha256Digest,
        ops: &dyn SaveOps,
    ) -> SaveFailure {
        // AUD-42: 1175 / 1176 / 1177 partial failures -> probe & preserve ALL surviving files!
        if matches!(
            win32.code,
            ERROR_UNABLE_TO_REMOVE_REPLACED
                | ERROR_UNABLE_TO_MOVE_REPLACEMENT
                | ERROR_UNABLE_TO_MOVE_REPLACEMENT_2
        ) {
            let preserved =
                collect_surviving_paths(ops, &[Some(dest), Some(temp_path), Some(backup_path)]);
            let alias_note = if win32.code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2
                && !preserved.iter().any(|p| p == backup_path)
            {
                " (別名特定不可)"
            } else {
                ""
            };
            return self.enter_uncertain(
                format!(
                    "ReplaceFileW partial failure ({}): {}{}",
                    win32.code, win32.api, alias_note
                ),
                preserved,
            );
        }

        // Pre-publish failure (e.g. ERROR_ACCESS_DENIED / ACL merge failure with dwReplaceFlags=0):
        // Confirm dest is still intact with h_pre before removing temp; never retry with ignore flags.
        match ops.probe_file(dest) {
            TargetProbe::Existing { sha256, .. } if sha256 == h_pre => {
                let _ = ops.remove_file(temp_path);
                SaveFailure::PrePublishAborted(format!(
                    "ReplaceFileW aborted before publish (code {}): {}",
                    win32.code, win32.api
                ))
            }
            _ => {
                let preserved =
                    collect_surviving_paths(ops, &[Some(dest), Some(temp_path), Some(backup_path)]);
                self.enter_uncertain(
                    format!(
                        "ReplaceFileW failed (code {}) and destination integrity could not be confirmed",
                        win32.code
                    ),
                    preserved,
                )
            }
        }
    }

    fn enter_uncertain(&self, cause: String, preserved_paths: Vec<PathBuf>) -> SaveFailure {
        self.gate
            .latch_uncertain(cause.clone(), preserved_paths.clone());
        SaveFailure::Uncertain {
            cause,
            preserved_paths,
        }
    }

    fn verify_original_unchanged(&self, ops: &dyn SaveOps) -> Result<(), String> {
        match ops.probe_file(self.initial_original.path()) {
            TargetProbe::Existing {
                identity, sha256, ..
            } => {
                if !identity.same_physical_file(self.initial_original.identity()) {
                    return Err("initial original file identity changed".to_owned());
                }
                if sha256 != self.initial_original.sha256() {
                    return Err("initial original file content hash changed".to_owned());
                }
                Ok(())
            }
            TargetProbe::NotFound => Err("initial original file no longer exists".to_owned()),
            TargetProbe::Indeterminate { code, message } => Err(format!(
                "initial original file unreadable ({code}): {message}"
            )),
        }
    }
}

/// Collects surviving file paths using `probe_file` so access-denied / locked files
/// (`TargetProbe::Indeterminate`) are NEVER silently dropped (AUD-42 / AUD-52).
fn collect_surviving_paths(ops: &dyn SaveOps, candidates: &[Option<&Path>]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in candidates.iter().flatten() {
        match ops.probe_file(path) {
            TargetProbe::Existing { .. } | TargetProbe::Indeterminate { .. } => {
                out.push((*path).to_path_buf());
            }
            TargetProbe::NotFound => {}
        }
    }
    out
}

fn snapshot_profile(sheet: &CharacterSheet) -> BTreeMap<ProfileField, String> {
    let mut map = BTreeMap::new();
    for &field in &ProfileField::ALL {
        if let Some(val) = sheet.profile_value(field) {
            map.insert(field, val.to_owned());
        }
    }
    map
}

fn rebuild_draft(
    baseline: &CharacterSheet,
    values: &BTreeMap<ProfileField, String>,
) -> Result<CharacterSheetDraft, AppError> {
    let mut draft = CharacterSheetDraft::new();
    for (&field, val) in values {
        if baseline.profile_value(field) != Some(val.as_str()) {
            draft.set_profile_field(baseline, field, val.clone())?;
        }
    }
    Ok(draft)
}
