// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Session state, Undo/Redo, `VerifiedBaseline`, `SaveCapability`, and 8-stage atomic save.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use sheet_core::{
    CharacterSheet, CharacterSheetDraft, CoreError, DefaultSkillRecord, MAX_ADDITIONAL_ICONS,
    MemoryField, MemoryPreservationReport, MemoryRecord, PersonalityKeywordRecord, ProfileField,
    SkillKind, StatusField, StatusRank, SubIconInfo, VoiceEmptyKind, VoiceState,
    load_character_sheet, patch_sub_icon_label_in_object, render_and_verify,
    validate_additional_icon_label,
};

use crate::identity::{
    InitialOriginalPin, SaveDestination, Sha256Digest, TargetProbe, TargetSnapshot,
};
use crate::ops::{SaveOps, SaveStage};
use crate::session_g4a::{
    MemoryHistoryMeta, MemoryReplayTarget, SubIconHistoryMeta, SubIconReplayTarget,
    emit_memory_recovery_lines, emit_sub_icon_recovery_lines, emit_voice_recovery_lines,
    parse_memory_recovery_lines, parse_sub_icons_recovery_lines, parse_voice_recovery_lines,
    patch_memory_raw_json_field, patch_memory_raw_json_tags, patch_memory_raw_json_to_match,
    rebuild_memories_draft, rebuild_sub_icons_draft, replay_memories_into_draft,
    replay_sub_icons_into_draft, replay_voice_into_draft, sanitize_raw_object_to_arc_str,
    snapshot_memory_meta, snapshot_sub_icon_meta,
};
use crate::session_skills::{
    PendingSkillBackup, SkillHistoryMeta, SkillOpKind, emit_skill_recovery_lines,
    normalize_newlines, parse_optional_skill_meta, rebuild_skills_draft, replay_skills_into_draft,
    snapshot_skills_from_baseline, sync_skill_snapshot_from_draft,
};
use crate::{AppError, SaveFailure, Win32Error};

pub const ERROR_UNABLE_TO_REMOVE_REPLACED: u32 = 1175;
pub const ERROR_UNABLE_TO_MOVE_REPLACEMENT: u32 = 1176;
pub const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: u32 = 1177;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_SAVE_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

/// Unique identifier for one editing [`Session`] instance (AUD-64).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(u64);

impl SessionId {
    fn next_unique() -> Self {
        Self(NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Unique identifier for one in-flight [`SaveRequest`] issued by a [`Session`] (AUD-64).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SaveRequestId(u64);

impl SaveRequestId {
    fn next_unique() -> Self {
        Self(NEXT_SAVE_REQUEST_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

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

/// Single-use, non-`Clone` save request snapshot pinning `session_id`, `request_id`, and
/// `saved_generation` at save start (AUD-58 / AUD-64).
///
/// Ownership enforces at compile time that a cancelled request cannot be executed (AUD64-03)
/// and that the same request cannot be executed twice (AUD64-04):
///
/// ```compile_fail
/// use sheet_app::{SaveRequest, Session, WindowsSaveOps, execute_save};
/// fn cannot_execute_cancelled(session: &mut Session, req: SaveRequest) {
///     let _ = session.cancel_save(req);
///     let g = session.generation();
///     let _ = execute_save(req, |_| g, &WindowsSaveOps);
/// }
/// ```
///
/// ```compile_fail
/// use sheet_app::{SaveRequest, Session, WindowsSaveOps, execute_save};
/// fn cannot_execute_twice(session: &Session, req: SaveRequest) {
///     let g = session.generation();
///     let _ = execute_save(req, |_| g, &WindowsSaveOps);
///     let _ = execute_save(req, |_| g, &WindowsSaveOps);
/// }
/// ```
#[derive(Debug)]
pub struct SaveRequest {
    session_id: SessionId,
    request_id: SaveRequestId,
    saved_generation: SessionGeneration,
    dest: PathBuf,
    dest_dir: PathBuf,
    destination: SaveDestination,
    initial_original: InitialOriginalPin,
    baseline_sheet: CharacterSheet,
    draft: CharacterSheetDraft,
    gate: ProcessSaveGate,
}

impl SaveRequest {
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    pub fn request_id(&self) -> SaveRequestId {
        self.request_id
    }

    pub fn saved_generation(&self) -> SessionGeneration {
        self.saved_generation
    }

    pub fn dest(&self) -> &Path {
        &self.dest
    }

    pub fn destination(&self) -> &SaveDestination {
        &self.destination
    }
}

#[derive(Debug)]
enum BackupDisposition {
    None,
    Deleted,
    DeleteWarning {
        backup_path: PathBuf,
        delete_error: String,
    },
    ExternalUpdate {
        backup_path: PathBuf,
    },
}

/// Completed file-system save payload embedded inside [`SaveResult`] (AUD-58 / AUD-64).
#[derive(Debug)]
pub struct SaveExecution {
    dest: PathBuf,
    dest_dir: PathBuf,
    reloaded_sheet: CharacterSheet,
    rendered_sha: Sha256Digest,
    backup_disposition: BackupDisposition,
}

impl SaveExecution {
    pub fn dest(&self) -> &Path {
        &self.dest
    }
}

/// Single-use, non-`Clone` result of [`execute_save`] correlated to its originating
/// [`SessionId`], [`SaveRequestId`], and [`SessionGeneration`] on both success and failure (AUD-64).
///
/// Ownership enforces at compile time that the same result cannot be applied twice (AUD64-05):
///
/// ```compile_fail
/// use sheet_app::{SaveResult, Session};
/// fn cannot_apply_twice(session: &mut Session, res: SaveResult) {
///     let _ = session.apply_save_result(res);
///     let _ = session.apply_save_result(res);
/// }
/// ```
#[derive(Debug)]
pub struct SaveResult {
    session_id: SessionId,
    request_id: SaveRequestId,
    saved_generation: SessionGeneration,
    outcome: Result<SaveExecution, SaveFailure>,
}

impl SaveResult {
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    pub fn request_id(&self) -> SaveRequestId {
        self.request_id
    }

    pub fn saved_generation(&self) -> SessionGeneration {
        self.saved_generation
    }

    pub fn is_ok(&self) -> bool {
        self.outcome.is_ok()
    }

    pub fn is_err(&self) -> bool {
        self.outcome.is_err()
    }
}

/// Semantic snapshot of one skill slot tracked in Undo/Redo and stale-save checks (AUD-69 / AUD-107).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSnapshot {
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub kind: SkillKind,
    pub skill_type: Option<String>,
    pub key: Option<String>,
}

/// Ephemeral identity and editability summary of one skill slot in a history snapshot (AUD-128).
/// Never serialized to HTML, JSON, or `SSSE-DRAFT-2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillHistorySlotSummary {
    pub slot_uid: u64,
    pub kind: SkillKind,
    pub is_pending: bool,
}

impl SkillHistorySlotSummary {
    /// Returns `true` iff this slot's name/description detail fields are structurally editable
    /// (pending catalog selection, `Original`, `OriginalNeedsIdRepair`, or `EmptySlot`).
    pub const fn is_detail_editable(self) -> bool {
        self.is_pending
            || matches!(
                self.kind,
                SkillKind::Original | SkillKind::OriginalNeedsIdRepair | SkillKind::EmptySlot
            )
    }
}

/// Ephemeral identity and record summary of one memory slot in a history snapshot (`R4-G4b`).
/// Never serialized to HTML, JSON, or `SSSE-DRAFT-2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryHistorySlotSummary {
    pub memory_uid: u64,
    pub origin_uid: u64,
    pub record: MemoryRecord,
}

/// Ephemeral session-internal summary for an additional icon slot (R4-G4c).
/// Never serialized to HTML, JSON, or `SSSE-DRAFT-2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubIconHistorySlotSummary {
    pub sub_icon_uid: u64,
    pub label: String,
    pub data_uri: String,
}

/// Opaque in-session backup returned when deleting an additional icon so an unsaved deletion can
/// be restored with its original `sub_icon_uid`, `source_index`, legacy label, and unknown JSON
/// attributes intact (`R4-G4c` / `AUD-141` / `AUD-144` / `AUD-145` / `AUD-146`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedSubIconBackup {
    baseline_sha256: Sha256Digest,
    original_index: usize,
    info: SubIconInfo,
    meta: SubIconHistoryMeta,
}

impl RemovedSubIconBackup {
    /// Returns the session-local `sub_icon_uid` of the backed-up additional icon (`AUD-151`).
    pub fn sub_icon_uid(&self) -> u64 {
        self.meta.sub_icon_uid
    }
}

/// Thin SHA-256 helper reusing `sheet-app`'s existing `sha2` dependency (no new crates).
pub fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    let out = sha2::Sha256::digest(bytes);
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&out);
    digest
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemanticState {
    name: Option<String>,
    name_reading: Option<String>,
    profile: BTreeMap<ProfileField, String>,
    status: BTreeMap<StatusField, StatusRank>,
    skills: Vec<SkillSnapshot>,
    personalities: Vec<PersonalityKeywordRecord>,
    memories: Vec<MemoryRecord>,
    voice: VoiceState,
    voice_empty_kind: Option<VoiceEmptyKind>,
    sub_icons: Vec<SubIconInfo>,
    has_sub_icons_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EditSnapshot {
    semantic: SemanticState,
    skill_meta: Vec<SkillHistoryMeta>,
    memory_meta: Vec<MemoryHistoryMeta>,
    sub_icon_meta: Vec<SubIconHistoryMeta>,
    baseline_sha: Sha256Digest,
    draft: CharacterSheetDraft,
}

/// Active editing session for one loaded character sheet.
pub struct Session {
    session_id: SessionId,
    gate: ProcessSaveGate,
    initial_original: InitialOriginalPin,
    verified_baseline: VerifiedBaseline,
    current: EditSnapshot,
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
    last_saved_dir: Option<PathBuf>,
    generation: SessionGeneration,
    in_flight_request: Option<SaveRequestId>,
    recovery_retained: bool,
    /// Semantic state of the most recent published save whose generation mismatched the live
    /// session (AUD-63). Keeps `dirty()` true whenever the live editor differs from what was
    /// published to disk, even if Undo returned the draft to the old `VerifiedBaseline`.
    /// Cleared on the next generation-matched verified save.
    stale_published_state: Option<SemanticState>,
    /// Ephemeral session-internal slot IDs aligned with `verified_baseline.sheet().skills()`
    /// for reorder- and duplicate-semantic-safe post-save Undo/Redo (AUD-113 / AUD-114).
    /// Never serialized to HTML/JSON or `SSSE-DRAFT-2`.
    baseline_slot_uids: Vec<u64>,
    next_skill_slot_uid: u64,
    /// Ephemeral session-internal IDs aligned with `verified_baseline.sheet().memories()`
    /// and `sub_icons()` (R4-G4a / AUD-135). Never serialized to HTML/JSON or `SSSE-DRAFT-2`.
    baseline_memory_uids: Vec<u64>,
    next_memory_uid: u64,
    baseline_memory_origins: Vec<u64>,
    next_memory_origin_uid: u64,
    baseline_sub_icon_uids: Vec<u64>,
    next_sub_icon_uid: u64,
}

impl Session {
    fn alloc_skill_slot_uid(&mut self) -> u64 {
        let uid = self.next_skill_slot_uid;
        self.next_skill_slot_uid = self.next_skill_slot_uid.saturating_add(1);
        uid
    }

    fn alloc_memory_uid(&mut self) -> u64 {
        let uid = self.next_memory_uid;
        self.next_memory_uid = self.next_memory_uid.saturating_add(1);
        uid
    }

    fn alloc_memory_origin_uid(&mut self) -> u64 {
        let uid = self.next_memory_origin_uid;
        self.next_memory_origin_uid = self.next_memory_origin_uid.saturating_add(1);
        uid
    }

    fn alloc_sub_icon_uid(&mut self) -> u64 {
        let uid = self.next_sub_icon_uid;
        self.next_sub_icon_uid = self.next_sub_icon_uid.saturating_add(1);
        uid
    }

    /// Opens an HTML character sheet file, pinning `InitialOriginalPin` (identity, size,
    /// last-write time, and SHA-256 from a single handle) and `VerifiedBaseline` (AUD-35 / AUD-65).
    pub fn open_file(
        path: impl AsRef<Path>,
        gate: ProcessSaveGate,
        ops: &dyn SaveOps,
    ) -> Result<Self, AppError> {
        let path = path.as_ref().to_path_buf();
        let (bytes, snapshot) = ops.read_file_with_snapshot(&path)?;
        let sha256 = snapshot.sha256;
        let sheet = load_character_sheet(bytes)?;
        let initial_original = InitialOriginalPin::new(path.clone(), snapshot);
        let baseline_slot_uids: Vec<u64> = (1..=(sheet.skills().len() as u64)).collect();
        let next_skill_slot_uid = (sheet.skills().len() as u64) + 1;
        let baseline_memory_uids: Vec<u64> = (1..=(sheet.memories().len() as u64)).collect();
        let next_memory_uid = (sheet.memories().len() as u64) + 1;
        let baseline_memory_origins: Vec<u64> = (1..=(sheet.memories().len() as u64)).collect();
        let next_memory_origin_uid = (sheet.memories().len() as u64) + 1;
        let baseline_sub_icon_uids: Vec<u64> = (1..=(sheet.sub_icons().len() as u64)).collect();
        let next_sub_icon_uid = (sheet.sub_icons().len() as u64) + 1;
        let (semantic, skill_meta, memory_meta, sub_icon_meta) = snapshot_semantic_and_meta(
            &sheet,
            &baseline_slot_uids,
            &baseline_memory_uids,
            &baseline_memory_origins,
            &baseline_sub_icon_uids,
        );
        let current = EditSnapshot {
            semantic,
            skill_meta,
            memory_meta,
            sub_icon_meta,
            baseline_sha: sha256,
            draft: CharacterSheetDraft::new(),
        };
        let verified_baseline = VerifiedBaseline {
            sheet,
            sha256,
            path,
        };

        Ok(Self {
            session_id: SessionId::next_unique(),
            gate,
            initial_original,
            verified_baseline,
            current,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_saved_dir: None,
            generation: SessionGeneration::new(1),
            in_flight_request: None,
            recovery_retained: false,
            stale_published_state: None,
            baseline_slot_uids,
            next_skill_slot_uid,
            baseline_memory_uids,
            next_memory_uid,
            baseline_memory_origins,
            next_memory_origin_uid,
            baseline_sub_icon_uids,
            next_sub_icon_uid,
        })
    }

    /// Opens an HTML character sheet from an in-memory byte buffer (portable across native and Wasm).
    pub fn open_bytes(
        display_name: impl Into<PathBuf>,
        bytes: Vec<u8>,
        gate: ProcessSaveGate,
    ) -> Result<Self, AppError> {
        let path = display_name.into();
        let sha256 = Sha256Digest::of(&bytes);
        let len = bytes.len() as u64;
        let sheet = load_character_sheet(bytes)?;
        let snapshot = TargetSnapshot {
            identity: crate::FileIdentity {
                volume_serial: 0,
                file_index_high: 0,
                file_index_low: 0,
                final_path: path.clone(),
            },
            file_size: len,
            last_write_time: 0,
            sha256,
        };
        let initial_original = InitialOriginalPin::new(path.clone(), snapshot);
        let baseline_slot_uids: Vec<u64> = (1..=(sheet.skills().len() as u64)).collect();
        let next_skill_slot_uid = (sheet.skills().len() as u64) + 1;
        let baseline_memory_uids: Vec<u64> = (1..=(sheet.memories().len() as u64)).collect();
        let next_memory_uid = (sheet.memories().len() as u64) + 1;
        let baseline_memory_origins: Vec<u64> = (1..=(sheet.memories().len() as u64)).collect();
        let next_memory_origin_uid = (sheet.memories().len() as u64) + 1;
        let baseline_sub_icon_uids: Vec<u64> = (1..=(sheet.sub_icons().len() as u64)).collect();
        let next_sub_icon_uid = (sheet.sub_icons().len() as u64) + 1;
        let (semantic, skill_meta, memory_meta, sub_icon_meta) = snapshot_semantic_and_meta(
            &sheet,
            &baseline_slot_uids,
            &baseline_memory_uids,
            &baseline_memory_origins,
            &baseline_sub_icon_uids,
        );
        let current = EditSnapshot {
            semantic,
            skill_meta,
            memory_meta,
            sub_icon_meta,
            baseline_sha: sha256,
            draft: CharacterSheetDraft::new(),
        };
        let verified_baseline = VerifiedBaseline {
            sheet,
            sha256,
            path,
        };

        Ok(Self {
            session_id: SessionId::next_unique(),
            gate,
            initial_original,
            verified_baseline,
            current,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_saved_dir: None,
            generation: SessionGeneration::new(1),
            in_flight_request: None,
            recovery_retained: false,
            stale_published_state: None,
            baseline_slot_uids,
            next_skill_slot_uid,
            baseline_memory_uids,
            next_memory_uid,
            baseline_memory_origins,
            next_memory_origin_uid,
            baseline_sub_icon_uids,
            next_sub_icon_uid,
        })
    }

    /// Returns the current sparse [`CharacterSheetDraft`] relative to `verified_baseline`.
    pub fn draft(&self) -> &CharacterSheetDraft {
        &self.current.draft
    }

    /// Returns the ephemeral session-internal `slot_uid` for the skill currently at `index`,
    /// if present (never serialized to HTML/JSON/`SSSE-DRAFT-2`). Used by GUI uncommitted-draft
    /// tracking (AUD-119).
    pub fn skill_slot_uid(&self, index: usize) -> Option<u64> {
        self.current.skill_meta.get(index).map(|m| m.slot_uid)
    }

    /// Peeks the ephemeral `slot_uid` list of the next Undo target snapshot without mutating state.
    pub fn peek_undo_skill_slot_uids(&self) -> Option<Vec<u64>> {
        self.undo_stack
            .last()
            .map(|s| s.skill_meta.iter().map(|m| m.slot_uid).collect())
    }

    /// Peeks the ephemeral `slot_uid` list of the next Redo target snapshot without mutating state.
    pub fn peek_redo_skill_slot_uids(&self) -> Option<Vec<u64>> {
        self.redo_stack
            .last()
            .map(|s| s.skill_meta.iter().map(|m| m.slot_uid).collect())
    }

    /// Peeks ephemeral `(slot_uid, kind, is_pending)` summaries of the next Undo target snapshot
    /// without mutating state (AUD-128).
    pub fn peek_undo_skill_slot_summaries(&self) -> Option<Vec<SkillHistorySlotSummary>> {
        self.undo_stack.last().map(snapshot_skill_history_summaries)
    }

    /// Peeks ephemeral `(slot_uid, kind, is_pending)` summaries of the next Redo target snapshot
    /// without mutating state (AUD-128).
    pub fn peek_redo_skill_slot_summaries(&self) -> Option<Vec<SkillHistorySlotSummary>> {
        self.redo_stack.last().map(snapshot_skill_history_summaries)
    }

    /// Returns the ephemeral `(memory_uid, origin_uid, record)` summary for the memory currently
    /// at `pos`, if present (never serialized to HTML, JSON, or `SSSE-DRAFT-2`).
    pub fn memory_slot_summary(&self, pos: usize) -> Option<MemoryHistorySlotSummary> {
        let record = self.current.semantic.memories.get(pos)?;
        let meta = self.current.memory_meta.get(pos)?;
        Some(MemoryHistorySlotSummary {
            memory_uid: meta.memory_uid,
            origin_uid: meta.origin_uid,
            record: record.clone(),
        })
    }

    /// Returns ephemeral `(memory_uid, origin_uid, record)` summaries for all memories in the
    /// current snapshot without mutating state.
    pub fn memory_slot_summaries(&self) -> Vec<MemoryHistorySlotSummary> {
        snapshot_memory_history_summaries(&self.current)
    }

    /// Peeks ephemeral `(memory_uid, origin_uid, record)` summaries of the next Undo target
    /// snapshot without mutating state.
    pub fn peek_undo_memory_slot_summaries(&self) -> Option<Vec<MemoryHistorySlotSummary>> {
        self.undo_stack
            .last()
            .map(snapshot_memory_history_summaries)
    }

    /// Peeks ephemeral `(memory_uid, origin_uid, record)` summaries of the next Redo target
    /// snapshot without mutating state.
    pub fn peek_redo_memory_slot_summaries(&self) -> Option<Vec<MemoryHistorySlotSummary>> {
        self.redo_stack
            .last()
            .map(snapshot_memory_history_summaries)
    }

    /// Returns the ephemeral summary for the additional icon at `pos`, if present.
    pub fn sub_icon_slot_summary(&self, pos: usize) -> Option<SubIconHistorySlotSummary> {
        let icon = self.current.semantic.sub_icons.get(pos)?;
        let meta = self.current.sub_icon_meta.get(pos)?;
        Some(SubIconHistorySlotSummary {
            sub_icon_uid: meta.sub_icon_uid,
            label: icon.label.clone(),
            data_uri: icon.data_uri.clone(),
        })
    }

    /// Returns ephemeral summaries for all additional icons in the current snapshot.
    pub fn sub_icon_slot_summaries(&self) -> Vec<SubIconHistorySlotSummary> {
        snapshot_sub_icon_history_summaries(&self.current)
    }

    /// Peeks ephemeral additional-icon summaries of the next Undo target snapshot.
    pub fn peek_undo_sub_icon_slot_summaries(&self) -> Option<Vec<SubIconHistorySlotSummary>> {
        self.undo_stack
            .last()
            .map(snapshot_sub_icon_history_summaries)
    }

    /// Peeks ephemeral additional-icon summaries of the next Redo target snapshot.
    pub fn peek_redo_sub_icon_slot_summaries(&self) -> Option<Vec<SubIconHistorySlotSummary>> {
        self.redo_stack
            .last()
            .map(snapshot_sub_icon_history_summaries)
    }

    /// Returns the baseline `voiceId` state from `verified_baseline` (for undo-clear / undo-select UX).
    pub fn baseline_voice_state(&self) -> &VoiceState {
        self.verified_baseline.sheet().voice_state()
    }

    /// Returns the baseline `VoiceEmptyKind` (`Null` vs `EmptyString`) when baseline is `Empty`.
    pub fn baseline_voice_empty_kind(&self) -> Option<VoiceEmptyKind> {
        self.verified_baseline.sheet().voice_empty_kind()
    }

    /// Returns the pending catalog skill record at `index`, if any (R4-G3a / AUD-107).
    pub fn pending_default_skill(&self, index: usize) -> Option<&DefaultSkillRecord> {
        self.current
            .skill_meta
            .get(index)
            .and_then(|m| m.pending_default.as_ref())
    }

    /// Returns `true` if any skill slot currently holds an unpersisted pending catalog selection.
    pub fn has_pending_default_skills(&self) -> bool {
        self.current
            .skill_meta
            .iter()
            .any(|m| m.pending_default.is_some())
    }

    /// Returns the total number of registered + vacant HTML skill slots on the current baseline.
    pub fn total_skill_slot_count(&self) -> usize {
        let base = self.verified_baseline.sheet();
        base.skills().len() + base.vacant_skill_slot_count()
    }

    /// Returns the number of currently unused trailing skill slots.
    pub fn vacant_skill_slot_count(&self) -> usize {
        self.total_skill_slot_count()
            .saturating_sub(self.current.semantic.skills.len())
    }

    /// Renders and verifies the current draft into an output HTML byte vector without touching disk.
    pub fn render_draft_bytes(&self) -> Result<Vec<u8>, AppError> {
        let rendered = render_and_verify(self.verified_baseline.sheet(), &self.current.draft)?;
        Ok(rendered.bytes().to_vec())
    }

    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    pub fn in_flight_request_id(&self) -> Option<SaveRequestId> {
        self.in_flight_request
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
        self.gate.is_available() && self.in_flight_request.is_none()
    }

    pub fn last_saved_dir(&self) -> Option<&Path> {
        self.last_saved_dir.as_deref()
    }

    pub fn recovery_retained(&self) -> bool {
        self.recovery_retained
    }

    /// Returns `true` if current edited state differs from `VerifiedBaseline` OR from the
    /// last generation-mismatched published save (AUD-35 / AUD-63).
    pub fn dirty(&self) -> bool {
        self.current.draft.has_changes()
            || self
                .stale_published_state
                .as_ref()
                .is_some_and(|published| published != &self.current.semantic)
    }

    pub fn name_value(&self) -> Option<&str> {
        self.current.semantic.name.as_deref()
    }

    pub fn name_reading_value(&self) -> Option<&str> {
        self.current.semantic.name_reading.as_deref()
    }

    pub fn name_reading_state(&self) -> &sheet_core::NameReadingState {
        self.verified_baseline.sheet().name_reading_state()
    }

    pub fn is_name_reading_editable(&self) -> bool {
        self.verified_baseline.sheet().is_name_reading_editable()
    }

    pub fn profile_value(&self, field: ProfileField) -> Option<&str> {
        self.current
            .semantic
            .profile
            .get(&field)
            .map(String::as_str)
    }

    pub fn status_rank(&self, field: StatusField) -> Option<StatusRank> {
        self.current.semantic.status.get(&field).copied()
    }

    pub fn skills(&self) -> &[SkillSnapshot] {
        &self.current.semantic.skills
    }

    pub fn personalities(&self) -> &[PersonalityKeywordRecord] {
        &self.current.semantic.personalities
    }

    pub fn memories(&self) -> &[MemoryRecord] {
        &self.current.semantic.memories
    }

    /// Reports whether the memory at `pos` can be losslessly preserved across destructive edits,
    /// 6↔7 boundary moves, and recovery/Undo (`AUD-147`). Delegates to the live draft check so
    /// UI queries and mutation guards share one source of truth. Returns `None` if out of range.
    pub fn memory_preservation_report(&self, pos: usize) -> Option<MemoryPreservationReport> {
        self.current
            .draft
            .memory_preservation_report(self.verified_baseline.sheet(), pos)
    }

    /// Checks whether removing the memory at `pos` is permitted without mutating session state (`AUD-147`).
    pub fn can_remove_memory(&self, pos: usize) -> Result<(), AppError> {
        Ok(self
            .current
            .draft
            .check_remove_memory(self.verified_baseline.sheet(), pos)?)
    }

    /// Checks whether replacing the memory at `pos` with a blank placeholder is permitted without
    /// mutating session state (`AUD-147`).
    pub fn can_replace_memory_with_placeholder(&self, pos: usize) -> Result<(), AppError> {
        Ok(self
            .current
            .draft
            .check_replace_memory_with_placeholder(self.verified_baseline.sheet(), pos)?)
    }

    /// Checks whether moving the memory from `from_pos` to `to_pos` (including indirect 6↔7 pushes)
    /// is permitted without mutating session state (`AUD-147`).
    pub fn can_move_memory(&self, from_pos: usize, to_pos: usize) -> Result<(), AppError> {
        Ok(self.current.draft.check_move_memory(
            self.verified_baseline.sheet(),
            from_pos,
            to_pos,
        )?)
    }

    pub fn voice_state(&self) -> &VoiceState {
        &self.current.semantic.voice
    }

    pub fn voice_empty_kind(&self) -> Option<VoiceEmptyKind> {
        self.current.semantic.voice_empty_kind
    }

    pub fn sub_icons(&self) -> &[SubIconInfo] {
        &self.current.semantic.sub_icons
    }

    pub fn has_sub_icons_key(&self) -> bool {
        self.current.semantic.has_sub_icons_key
    }

    /// Exports the current in-memory draft (including unsaved edits) as UTF-8 AI Markdown v2
    /// without altering `VerifiedBaseline`, `dirty`, Undo/Redo history, recovery state, or disk (R3-S4).
    pub fn export_markdown_v2(&self) -> Result<Vec<u8>, AppError> {
        Ok(sheet_core::render_draft_ai_markdown_v2(
            &self.verified_baseline.sheet,
            &self.current.draft,
        )?)
    }

    /// Parses and previews a Markdown import without mutating the current session or draft (R3-S4).
    pub fn preview_markdown_import(
        &self,
        raw: &[u8],
        catalog: &sheet_core::PersonalityCatalog,
        allow_legacy: bool,
    ) -> Result<sheet_core::MarkdownImportPlan, AppError> {
        Ok(sheet_core::parse_character_markdown(
            raw,
            catalog,
            allow_legacy,
        )?)
    }

    /// Generates a new blank ADR 0007 sheet HTML buffer using caller-supplied deterministic inputs (R3-S4).
    pub fn create_blank_sheet_html(
        icon_webp: &[u8],
        inputs: &sheet_core::NewSheetInputs,
    ) -> Result<Vec<u8>, AppError> {
        Ok(sheet_core::create_blank_sheet_html(icon_webp, inputs)?)
    }

    /// Generates a new ADR 0007 sheet HTML buffer from a confirmed Markdown preview plan (R3-S4).
    pub fn create_sheet_html_from_markdown_plan(
        plan: &sheet_core::MarkdownImportPlan,
        icon_webp: &[u8],
        inputs: &sheet_core::NewSheetInputs,
    ) -> Result<Vec<u8>, AppError> {
        Ok(sheet_core::create_sheet_html_from_markdown_plan(
            plan, icon_webp, inputs,
        )?)
    }

    /// Serializes all `Session`-editable draft state (`name`, `nameReading`, 7 `profile` fields,
    /// 6 `status` ranks, `skills`, `personalities`, and `memories`) into `SSSE-DRAFT-2` text pinned
    /// to `VerifiedBaseline`'s SHA-256 (shared by Desktop `RecoveryStore` and Web storage).
    pub fn export_recovery_payload(&self) -> String {
        let baseline = self.verified_baseline.sheet();
        let mut lines = vec![
            "SSSE-DRAFT-2".to_owned(),
            format!("baseline_sha256={}", self.verified_baseline.sha256.to_hex()),
            format!(
                "name={}",
                encode_recovery_opt_str(self.current.semantic.name.as_deref())
            ),
            format!(
                "name_reading={}",
                encode_recovery_opt_str(self.current.semantic.name_reading.as_deref())
            ),
        ];
        for field in ProfileField::ALL {
            if let Some(val) = self.current.semantic.profile.get(&field) {
                lines.push(format!(
                    "profile.{}={}",
                    field.json_key(),
                    encode_recovery_str(val)
                ));
            }
        }
        for field in StatusField::ALL {
            if let Some(rank) = self.current.semantic.status.get(&field) {
                lines.push(format!("status.{}={}", field.json_key(), rank.as_str()));
            }
        }

        emit_skill_recovery_lines(
            &mut lines,
            baseline,
            &self.current.semantic.skills,
            &self.current.skill_meta,
        );

        lines.push(format!(
            "personalities.count={}",
            self.current.semantic.personalities.len()
        ));
        for (idx, p) in self.current.semantic.personalities.iter().enumerate() {
            lines.push(format!("personality.{idx}.id={}", p.id));
            lines.push(format!(
                "personality.{idx}.name={}",
                encode_recovery_str(&p.name)
            ));
            lines.push(format!(
                "personality.{idx}.keyword_type={}",
                encode_recovery_str(&p.keyword_type)
            ));
            lines.push(format!(
                "personality.{idx}.karma={}",
                encode_recovery_str(&p.karma)
            ));
        }

        emit_memory_recovery_lines(
            &mut lines,
            baseline,
            &self.current.semantic.memories,
            &self.current.memory_meta,
        );
        emit_voice_recovery_lines(
            &mut lines,
            &self.current.semantic.voice,
            self.current.semantic.voice_empty_kind,
            baseline.is_section_editable(sheet_core::SectionName::VoiceId),
        );
        emit_sub_icon_recovery_lines(
            &mut lines,
            &self.current.semantic.sub_icons,
            self.current.semantic.has_sub_icons_key,
            baseline.is_section_editable(sheet_core::SectionName::SubIcons),
            &self.current.sub_icon_meta,
        );

        lines.join("\n")
    }

    /// Writes the `SSSE-DRAFT-2` recovery checkpoint to the next alternating slot in `store`.
    pub fn save_recovery_checkpoint(
        &mut self,
        store: &mut crate::RecoveryStore,
    ) -> Result<crate::RecoveredCheckpoint, AppError> {
        let payload = self.export_recovery_payload();
        let cp = store.write_next_generation(&payload)?;
        self.recovery_retained = true;
        Ok(cp)
    }

    /// Atomically validates and applies a verified [`RecoveredCheckpoint`] (`SSSE-DRAFT-2`).
    pub fn apply_recovered_checkpoint(
        &mut self,
        cp: &crate::RecoveredCheckpoint,
    ) -> Result<(), AppError> {
        self.apply_recovery_payload(&cp.payload)
    }

    /// Atomically validates and applies a raw `SSSE-DRAFT-2` recovery payload string (portable
    /// across Desktop `RecoveryStore` and Web browser storage).
    pub fn apply_recovery_payload(&mut self, payload: &str) -> Result<(), AppError> {
        let mut lines = payload.split('\n');
        match lines.next() {
            Some("SSSE-DRAFT-2") => {}
            Some("SSSE-DRAFT-1") => {
                return Err(AppError::Io(
                    "legacy SSSE-DRAFT-1 recovery payload lacks baseline_sha256 and only recorded name/profile; refusing unverified partial recovery".to_owned(),
                ));
            }
            _ => {
                return Err(AppError::Io(
                    "unsupported recovery draft payload header".to_owned(),
                ));
            }
        }

        let mut kv: BTreeMap<&str, &str> = BTreeMap::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| AppError::Io(format!("malformed recovery draft line: {line}")))?;
            if kv.insert(k, v).is_some() {
                return Err(AppError::Io(format!("duplicate recovery draft key: {k}")));
            }
        }

        fn take<'a>(map: &mut BTreeMap<&str, &'a str>, key: &str) -> Result<&'a str, AppError> {
            map.remove(key)
                .ok_or_else(|| AppError::Io(format!("missing recovery draft key: {key}")))
        }

        // 1. Verify baseline SHA-256 pin before accepting any field.
        let baseline_hex = take(&mut kv, "baseline_sha256")?;
        if baseline_hex.len() != 64 || !baseline_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::Io(
                "invalid baseline_sha256 in recovery draft".to_owned(),
            ));
        }
        let expected_hex = self.verified_baseline.sha256.to_hex();
        if !baseline_hex.eq_ignore_ascii_case(&expected_hex) {
            return Err(AppError::Io(
                "recovery checkpoint baseline_sha256 does not match current sheet baseline"
                    .to_owned(),
            ));
        }

        // 2. Parse all fields strictly into staged structures.
        let parsed_name = decode_recovery_opt_str(take(&mut kv, "name")?)?;
        // Older SSSE-DRAFT-2 checkpoints without `name_reading` preserve the baseline's value.
        let parsed_name_reading: Option<Option<String>> = match kv.remove("name_reading") {
            Some(raw) => Some(decode_recovery_opt_str(raw)?),
            None => None,
        };

        let mut parsed_profile: BTreeMap<ProfileField, String> = BTreeMap::new();
        for field in ProfileField::ALL {
            let key = format!("profile.{}", field.json_key());
            if let Some(raw) = kv.remove(key.as_str()) {
                parsed_profile.insert(field, decode_recovery_json_string(raw)?);
            }
        }

        let mut parsed_status: BTreeMap<StatusField, StatusRank> = BTreeMap::new();
        for field in StatusField::ALL {
            let key = format!("status.{}", field.json_key());
            if let Some(raw) = kv.remove(key.as_str()) {
                let rank = StatusRank::parse(raw).ok_or_else(|| {
                    AppError::Io(format!("invalid status rank '{raw}' for {key}"))
                })?;
                parsed_status.insert(field, rank);
            }
        }

        let baseline = self.verified_baseline.sheet();
        let total_skill_slots = baseline.skills().len() + baseline.vacant_skill_slot_count();
        let skills_count: usize = take(&mut kv, "skills.count")?
            .parse()
            .map_err(|_| AppError::Io("invalid skills.count in recovery draft".to_owned()))?;
        // AUD-86 / AUD-107: Validate count against total baseline+vacant slots & remaining payload lines BEFORE allocation.
        if skills_count > total_skill_slots || skills_count > kv.len() {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovery skills.count ({skills_count}) exceeds allowed slot capacity ({total_skill_slots})"
            ))));
        }
        let mut parsed_skills: Vec<SkillSnapshot> = Vec::with_capacity(skills_count);
        let mut parsed_repaired: Vec<bool> = Vec::with_capacity(skills_count);
        let mut parsed_skill_meta: Vec<SkillHistoryMeta> = Vec::with_capacity(skills_count);
        for idx in 0..skills_count {
            let id = decode_recovery_opt_str(take(&mut kv, &format!("skill.{idx}.id"))?)?;
            let kind = parse_skill_kind(take(&mut kv, &format!("skill.{idx}.kind"))?)?;
            let name = decode_recovery_opt_str(take(&mut kv, &format!("skill.{idx}.name"))?)?;
            let description =
                decode_recovery_opt_str(take(&mut kv, &format!("skill.{idx}.description"))?)?;
            let repaired = parse_recovery_bool(take(&mut kv, &format!("skill.{idx}.repaired"))?)?;
            let mut snap = SkillSnapshot {
                id,
                name,
                description,
                kind,
                skill_type: None,
                key: None,
            };
            // Peek optional `skill_type`/`key` before calling `parse_optional_skill_meta`? Actually
            // we can capture them directly here so `replay_skills_into_draft` verifies `EMPTY_SKILL_KEY`.
            if let Some(raw_st) = kv.get(format!("skill.{idx}.skill_type").as_str()).copied() {
                snap.skill_type = decode_recovery_opt_str(raw_st)?;
            }
            if let Some(raw_key) = kv.get(format!("skill.{idx}.key").as_str()).copied() {
                snap.key = decode_recovery_opt_str(raw_key)?;
            }
            let (meta, _) = parse_optional_skill_meta(&mut kv, idx, &snap, repaired, baseline)?;
            parsed_skills.push(snap);
            parsed_repaired.push(repaired);
            parsed_skill_meta.push(meta);
        }

        let personalities_count: usize =
            take(&mut kv, "personalities.count")?.parse().map_err(|_| {
                AppError::Io("invalid personalities.count in recovery draft".to_owned())
            })?;
        // AUD-86: Validate against spec limit (max 6 personality keywords) BEFORE allocation.
        if personalities_count > 6 || personalities_count > kv.len() {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovery personalities.count ({personalities_count}) exceeds maximum 6"
            ))));
        }
        let mut parsed_personalities: Vec<PersonalityKeywordRecord> =
            Vec::with_capacity(personalities_count);
        for idx in 0..personalities_count {
            let id: i64 = take(&mut kv, &format!("personality.{idx}.id"))?
                .parse()
                .map_err(|_| AppError::Io(format!("invalid personality.{idx}.id")))?;
            let name =
                decode_recovery_json_string(take(&mut kv, &format!("personality.{idx}.name"))?)?;
            let keyword_type = decode_recovery_json_string(take(
                &mut kv,
                &format!("personality.{idx}.keyword_type"),
            )?)?;
            let karma =
                decode_recovery_json_string(take(&mut kv, &format!("personality.{idx}.karma"))?)?;
            parsed_personalities.push(PersonalityKeywordRecord {
                id,
                name,
                keyword_type,
                karma,
            });
        }

        let parsed_memories = parse_memory_recovery_lines(&mut kv, baseline)?;
        let parsed_voice = parse_voice_recovery_lines(&mut kv, baseline)?;
        let parsed_sub_icons = parse_sub_icons_recovery_lines(&mut kv, baseline)?;

        if let Some((unknown_key, _)) = kv.into_iter().next() {
            return Err(AppError::Io(format!(
                "unknown or out-of-range recovery draft key: {unknown_key}"
            )));
        }

        // 3. Stage full CharacterSheetDraft and SemanticState against VerifiedBaseline;
        //    validate everything before mutating live Session state.
        let mut draft = CharacterSheetDraft::new();
        let (mut staged_semantic, _, _, _) = snapshot_semantic_and_meta(
            baseline,
            &self.baseline_slot_uids,
            &self.baseline_memory_uids,
            &self.baseline_memory_origins,
            &self.baseline_sub_icon_uids,
        );

        if parsed_name != staged_semantic.name {
            let Some(new_name) = parsed_name else {
                return Err(AppError::Core(CoreError::InvalidEdit(
                    "cannot clear required name field during recovery".to_owned(),
                )));
            };
            draft.set_name(baseline, new_name.clone())?;
            staged_semantic.name = Some(new_name);
        }

        if let Some(target_reading) = parsed_name_reading
            && target_reading != staged_semantic.name_reading
        {
            match target_reading {
                Some(new_reading) => {
                    draft.set_name_reading(baseline, new_reading.clone())?;
                    staged_semantic.name_reading = Some(new_reading);
                }
                None => {
                    draft.set_name_reading(baseline, "")?;
                    staged_semantic.name_reading = None;
                }
            }
        }

        for (field, val) in &parsed_profile {
            if staged_semantic.profile.get(field) != Some(val) {
                draft.set_profile_field(baseline, *field, val.clone())?;
                staged_semantic.profile.insert(*field, val.clone());
            }
        }

        for (field, rank) in &parsed_status {
            if staged_semantic.status.get(field) != Some(rank) {
                draft.set_status_rank(baseline, *field, *rank)?;
                staged_semantic.status.insert(*field, *rank);
            }
        }

        replay_skills_into_draft(
            baseline,
            &mut draft,
            &parsed_skills,
            &parsed_repaired,
            &parsed_skill_meta,
        )?;
        let synced_skills: Vec<SkillSnapshot> = (0..draft.skill_len(baseline))
            .filter_map(|i| sync_skill_snapshot_from_draft(baseline, &draft, i))
            .collect();
        staged_semantic.skills = synced_skills;
        let staged_skill_meta = parsed_skill_meta;

        if parsed_personalities != staged_semantic.personalities {
            draft.set_personalities(baseline, parsed_personalities.clone())?;
            staged_semantic.personalities = parsed_personalities;
        }

        replay_memories_into_draft(
            baseline,
            &mut draft,
            &MemoryReplayTarget {
                records: &parsed_memories.records,
                sources: &parsed_memories.sources,
                raw_objects: &parsed_memories.raw_objects,
                html_preservations: &parsed_memories.html_preservations,
            },
        )?;
        staged_semantic.memories = parsed_memories.records;

        if let Some((target_voice, target_empty_kind)) = parsed_voice {
            replay_voice_into_draft(baseline, &mut draft, &target_voice, target_empty_kind)?;
            staged_semantic.voice = target_voice;
            staged_semantic.voice_empty_kind = target_empty_kind;
        }

        let staged_sub_icon_info = if let Some(parsed) = parsed_sub_icons {
            replay_sub_icons_into_draft(
                baseline,
                &mut draft,
                &SubIconReplayTarget {
                    has_key: parsed.has_key,
                    icons: &parsed.icons,
                    sources: &parsed.sources,
                    raw_objects: &parsed.raw_objects,
                    legacy_label_restores: &parsed.legacy_label_restores,
                },
            )?;
            staged_semantic.has_sub_icons_key = parsed.has_key;
            staged_semantic.sub_icons = parsed.icons;
            Some((
                parsed.sources,
                parsed.raw_objects,
                parsed.legacy_label_restores,
            ))
        } else {
            None
        };

        // Verify the staged draft renders cleanly AND matches staged semantics before committing (`AUD-142`).
        let rendered = if draft != CharacterSheetDraft::new() {
            Some(render_and_verify(baseline, &draft)?)
        } else {
            None
        };
        let reloaded = rendered.as_ref().map_or(baseline, |r| r.reloaded());
        let reloaded_memories: Vec<MemoryRecord> = reloaded
            .memories()
            .iter()
            .map(|e| e.record.clone())
            .collect();
        if reloaded_memories != staged_semantic.memories {
            return Err(AppError::Core(CoreError::PostRenderValidation(
                "recovered memories do not match rendered output".to_owned(),
            )));
        }
        if reloaded.voice_state() != &staged_semantic.voice
            || reloaded.voice_empty_kind() != staged_semantic.voice_empty_kind
        {
            return Err(AppError::Core(CoreError::PostRenderValidation(
                "recovered voiceId state does not match rendered output".to_owned(),
            )));
        }
        if reloaded.has_sub_icons_key() != staged_semantic.has_sub_icons_key
            || reloaded.sub_icons() != staged_semantic.sub_icons.as_slice()
        {
            return Err(AppError::Core(CoreError::PostRenderValidation(
                "recovered subIcons state does not match rendered output".to_owned(),
            )));
        }

        // Assign ephemeral session-internal slot_uids for the recovered skills (AUD-113 / AUD-114).
        let mut staged_skill_meta = staged_skill_meta;
        let mut next_uid = self.next_skill_slot_uid;
        let mut alloc_uid = || {
            let u = next_uid;
            next_uid = next_uid.saturating_add(1);
            u
        };
        for meta in &mut staged_skill_meta {
            let slot_uid = match meta
                .source_index
                .and_then(|si| self.baseline_slot_uids.get(si))
            {
                Some(&uid) => uid,
                None => alloc_uid(),
            };
            meta.slot_uid = slot_uid;
            if let Some(prev) = meta.pending_prev.as_deref_mut() {
                prev.slot_uid = match prev
                    .source_index
                    .and_then(|si| self.baseline_slot_uids.get(si))
                {
                    Some(&uid) => uid,
                    None => slot_uid,
                };
            }
        }
        self.next_skill_slot_uid = next_uid;

        // Assign ephemeral session-internal memory_uid / origin_uid / sub_icon_uid (AUD-135 / AUD-139 / AUD-141).
        let mut next_mem_uid = self.next_memory_uid;
        let mut alloc_mem_uid = || {
            let u = next_mem_uid;
            next_mem_uid = next_mem_uid.saturating_add(1);
            u
        };
        let mut next_origin_uid = self.next_memory_origin_uid;
        let mut alloc_origin_uid = || {
            let u = next_origin_uid;
            next_origin_uid = next_origin_uid.saturating_add(1);
            u
        };
        let staged_memory_meta: Vec<MemoryHistoryMeta> = parsed_memories
            .sources
            .into_iter()
            .zip(parsed_memories.raw_objects)
            .zip(parsed_memories.html_preservations)
            .enumerate()
            .map(|(idx, ((src, parsed_raw), parsed_html))| {
                let uid = match src.and_then(|si| self.baseline_memory_uids.get(si)) {
                    Some(&u) => u,
                    None => alloc_mem_uid(),
                };
                let origin_uid = match src.and_then(|si| self.baseline_memory_origins.get(si)) {
                    Some(&u) => u,
                    None => alloc_origin_uid(),
                };
                let (raw_object_json, html_preservation) = if let Some(si) = src {
                    let raw = baseline
                        .memory_raw_object_json(si)
                        .and_then(|b| {
                            patch_memory_raw_json_to_match(
                                b,
                                &baseline.memories()[si].record,
                                &staged_semantic.memories[idx],
                            )
                        })
                        .filter(|s| s.len() <= sheet_core::MAX_RAW_MEMORY_OBJECT_JSON_BYTES);
                    let html = baseline
                        .memory_html_preservation(si)
                        .map(Arc::new)
                        .or(parsed_html);
                    (raw, html)
                } else {
                    (parsed_raw, parsed_html)
                };
                MemoryHistoryMeta {
                    source_index: src,
                    memory_uid: uid,
                    origin_uid,
                    raw_object_json,
                    html_preservation,
                }
            })
            .collect();
        self.next_memory_uid = next_mem_uid;
        self.next_memory_origin_uid = next_origin_uid;

        let staged_sub_icon_meta: Vec<SubIconHistoryMeta> = match staged_sub_icon_info {
            Some((sources, raw_objects, legacy_restores)) => {
                let mut next_icon_uid = self.next_sub_icon_uid;
                let mut alloc_icon_uid = || {
                    let u = next_icon_uid;
                    next_icon_uid = next_icon_uid.saturating_add(1);
                    u
                };
                let meta = sources
                    .into_iter()
                    .zip(raw_objects)
                    .zip(legacy_restores)
                    .enumerate()
                    .map(|(idx, ((src, parsed_raw), legacy_restore))| {
                        let uid = match src.and_then(|si| self.baseline_sub_icon_uids.get(si)) {
                            Some(&u) => u,
                            None => alloc_icon_uid(),
                        };
                        let raw_object_json = if let Some(si) = src {
                            baseline
                                .sub_icon_raw_object_json(si)
                                .and_then(|b| sheet_core::sanitize_json_object_for_script(b).ok())
                                .and_then(|sanitized| {
                                    let target_lbl = &staged_semantic.sub_icons[idx].label;
                                    if target_lbl != &baseline.sub_icons()[si].label {
                                        patch_sub_icon_label_in_object(&sanitized, target_lbl)
                                            .ok()
                                            .and_then(|p| String::from_utf8(p).ok())
                                    } else {
                                        String::from_utf8(sanitized).ok()
                                    }
                                })
                                .map(|s| Arc::from(s.as_str()))
                        } else {
                            parsed_raw
                        };
                        let restorable_legacy_label = if legacy_restore {
                            Some(Arc::from(staged_semantic.sub_icons[idx].label.as_str()))
                        } else {
                            src.and_then(|si| baseline.sub_icons().get(si))
                                .and_then(|icon| {
                                    validate_additional_icon_label(&icon.label)
                                        .is_err()
                                        .then(|| Arc::from(icon.label.as_str()))
                                })
                        };
                        SubIconHistoryMeta {
                            source_index: src,
                            sub_icon_uid: uid,
                            raw_object_json,
                            restorable_legacy_label,
                        }
                    })
                    .collect();
                self.next_sub_icon_uid = next_icon_uid;
                meta
            }
            None => snapshot_sub_icon_meta(baseline, &self.baseline_sub_icon_uids),
        };

        // 4. Commit atomically.
        let next = EditSnapshot {
            semantic: staged_semantic,
            skill_meta: staged_skill_meta,
            memory_meta: staged_memory_meta,
            sub_icon_meta: staged_sub_icon_meta,
            baseline_sha: self.verified_baseline.sha256,
            draft,
        };
        if next.semantic != self.current.semantic
            || next.skill_meta != self.current.skill_meta
            || next.memory_meta != self.current.memory_meta
            || next.sub_icon_meta != self.current.sub_icon_meta
        {
            self.commit_edit(next);
        }
        self.recovery_retained = true;
        Ok(())
    }

    /// Reconciles `store` after a save attempt according to AUD-38:
    /// discards checkpoints ONLY on verified Stage 8 completion with no pending post-publish edits;
    /// retains checkpoints on save failure, `SaveUncertain`, or delayed/stale save results.
    pub fn reconcile_recovery_after_save(
        &mut self,
        store: &mut crate::RecoveryStore,
        outcome: &Result<SaveOutcome, SaveFailure>,
    ) -> Result<(), AppError> {
        match outcome {
            Ok(
                SaveOutcome::Saved { .. }
                | SaveOutcome::ExternalUpdateDetected { .. }
                | SaveOutcome::SavedWithBackupDeleteWarning { .. },
            ) if !self.dirty() && !self.recovery_retained => {
                store.discard_all()?;
            }
            _ => {
                self.recovery_retained = true;
            }
        }
        Ok(())
    }

    /// Explicitly discards unsaved edits back to `VerifiedBaseline` and deletes recovery checkpoints
    /// (AUD-38 condition 3).
    pub fn discard_changes_and_recovery(
        &mut self,
        store: &mut crate::RecoveryStore,
    ) -> Result<(), AppError> {
        let (semantic, skill_meta, memory_meta, sub_icon_meta) = snapshot_semantic_and_meta(
            &self.verified_baseline.sheet,
            &self.baseline_slot_uids,
            &self.baseline_memory_uids,
            &self.baseline_memory_origins,
            &self.baseline_sub_icon_uids,
        );
        self.current = EditSnapshot {
            semantic,
            skill_meta,
            memory_meta,
            sub_icon_meta,
            baseline_sha: self.verified_baseline.sha256,
            draft: CharacterSheetDraft::new(),
        };
        self.stale_published_state = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.recovery_retained = false;
        self.generation = self.generation.next();
        store.discard_all()
    }

    /// Discards recovery checkpoints on clean close ONLY when all fields match `VerifiedBaseline`
    /// (`!dirty`) and `SaveCapability::Available` holds (AUD-38 condition 4).
    pub fn finish_clean_close_recovery(
        &mut self,
        store: &mut crate::RecoveryStore,
    ) -> Result<(), AppError> {
        if !self.dirty() && self.save_capability() == SaveCapability::Available {
            self.recovery_retained = false;
            store.discard_all()?;
        }
        Ok(())
    }

    fn commit_edit(&mut self, next: EditSnapshot) {
        self.undo_stack.push(self.current.clone());
        self.redo_stack.clear();
        self.current = next;
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
    }

    /// Edits `data.name`, recording Undo history and updating sparse draft against `VerifiedBaseline`.
    pub fn edit_name(&mut self, new_name: impl Into<String>) -> Result<(), AppError> {
        let new_name = new_name.into();
        if self.current.semantic.name.as_deref() == Some(new_name.as_str()) {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .set_name(self.verified_baseline.sheet(), new_name.clone())?;
        next.semantic.name = Some(new_name);
        self.commit_edit(next);
        Ok(())
    }

    /// Edits optional `data.nameReading`, recording Undo history and updating sparse draft against
    /// `VerifiedBaseline`. Never touches `data.name` or visible `#name-value`.
    pub fn edit_name_reading(&mut self, new_reading: impl Into<String>) -> Result<(), AppError> {
        let new_reading = new_reading.into();
        let current_as_str = self.current.semantic.name_reading.as_deref().unwrap_or("");
        if current_as_str == new_reading.as_str() {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .set_name_reading(self.verified_baseline.sheet(), new_reading.clone())?;
        next.semantic.name_reading = if new_reading.is_empty()
            && matches!(
                self.verified_baseline.sheet().name_reading_state(),
                sheet_core::NameReadingState::Absent
            ) {
            None
        } else {
            Some(new_reading)
        };
        self.commit_edit(next);
        Ok(())
    }

    /// Edits a profile field, recording Undo history and updating sparse draft against `VerifiedBaseline`.
    pub fn edit_profile_field(
        &mut self,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<(), AppError> {
        let new_value = new_value.into();
        if self.current.semantic.profile.get(&field) == Some(&new_value) {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .set_profile_field(self.verified_baseline.sheet(), field, new_value.clone())?;
        next.semantic.profile.insert(field, new_value);
        self.commit_edit(next);
        Ok(())
    }

    /// Edits one visible status ability rank, recording Undo history.
    pub fn edit_status_rank(
        &mut self,
        field: StatusField,
        new_rank: StatusRank,
    ) -> Result<(), AppError> {
        if self.current.semantic.status.get(&field) == Some(&new_rank) {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .set_status_rank(self.verified_baseline.sheet(), field, new_rank)?;
        next.semantic.status.insert(field, new_rank);
        self.commit_edit(next);
        Ok(())
    }

    /// Edits an existing original skill's name and description, recording Undo history.
    pub fn edit_original_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        repair_id_confirmed: bool,
    ) -> Result<(), AppError> {
        let name = name.into();
        let description = description.into();
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        next.draft
            .edit_original_skill(baseline, index, name, description, repair_id_confirmed)?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index)
            && let Some(target) = next.semantic.skills.get_mut(index)
        {
            *target = slot;
        }
        if let Some(meta) = next.skill_meta.get_mut(index) {
            if meta.op == SkillOpKind::Unchanged {
                meta.op = SkillOpKind::EditOriginal;
            }
            meta.pending_default = None;
            meta.pending_prev = None;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Populates or edits an existing `EmptySlot` (including middle-deleted empty slots).
    pub fn edit_empty_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        next.draft
            .edit_empty_skill(baseline, index, name, description)?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index)
            && let Some(target) = next.semantic.skills.get_mut(index)
        {
            *target = slot;
        }
        if let Some(meta) = next.skill_meta.get_mut(index) {
            meta.op = if meta.source_index.is_some() {
                if meta.op == SkillOpKind::DeleteMiddleEmpty {
                    SkillOpKind::EditMiddleDeletedEmpty
                } else {
                    SkillOpKind::EditEmpty
                }
            } else {
                SkillOpKind::AddVacantOriginal
            };
            meta.pending_default = None;
            meta.pending_prev = None;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Appends a new original skill into the next contiguous trailing vacant slot.
    pub fn add_vacant_original_skill(
        &mut self,
        slot_index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        next.draft
            .add_vacant_original_skill(baseline, slot_index, name, description)?;
        let slot =
            sync_skill_snapshot_from_draft(baseline, &next.draft, slot_index).ok_or_else(|| {
                AppError::Core(CoreError::InvalidEdit("added skill missing".to_owned()))
            })?;
        next.semantic.skills.push(slot);
        let slot_uid = self.alloc_skill_slot_uid();
        next.skill_meta.push(SkillHistoryMeta {
            source_index: None,
            op: SkillOpKind::AddVacantOriginal,
            pending_default: None,
            pending_prev: None,
            slot_uid,
        });
        self.commit_edit(next);
        Ok(())
    }

    /// Appends a validated 96-entry default skill into the next contiguous trailing vacant slot.
    pub fn add_vacant_default_skill(
        &mut self,
        slot_index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        if slot_index != self.current.semantic.skills.len() {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "add_vacant_default_skill requires contiguous trailing slot {} (got {slot_index})",
                self.current.semantic.skills.len()
            ))));
        }
        self.apply_default_skill(slot_index, record)
    }

    /// Applies a validated 96-entry bundled default skill record immediately (non-pending).
    pub fn apply_default_skill(
        &mut self,
        index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        let was_len = next.semantic.skills.len();
        next.draft.apply_default_skill(baseline, index, record)?;
        if next.draft == self.current.draft
            && next
                .skill_meta
                .get(index)
                .is_none_or(|m| m.pending_default.is_none())
        {
            return Ok(());
        }
        let slot =
            sync_skill_snapshot_from_draft(baseline, &next.draft, index).ok_or_else(|| {
                AppError::Core(CoreError::InvalidEdit("applied default missing".to_owned()))
            })?;
        if index == was_len {
            next.semantic.skills.push(slot);
            let slot_uid = self.alloc_skill_slot_uid();
            next.skill_meta.push(SkillHistoryMeta {
                source_index: None,
                op: SkillOpKind::AddVacantDefault,
                pending_default: None,
                pending_prev: None,
                slot_uid,
            });
        } else {
            next.semantic.skills[index] = slot;
            if let Some(meta) = next.skill_meta.get_mut(index) {
                meta.op = if let Some(src_idx) = meta.source_index {
                    if next.draft.skill_source_index(baseline, index).is_some()
                        && baseline.skills()[src_idx].id == next.semantic.skills[index].id
                        && baseline.skills()[src_idx].classification.kind == SkillKind::Default
                    {
                        SkillOpKind::Unchanged
                    } else {
                        SkillOpKind::ApplyDefault
                    }
                } else {
                    SkillOpKind::AddVacantDefault
                };
                meta.pending_default = None;
                meta.pending_prev = None;
            }
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Selects a 96-entry bundled default skill as an unpersisted **pending** choice so the user
    /// can edit its text before save without triggering the protected-default 2-confirmation flow.
    pub fn select_pending_default_skill(
        &mut self,
        index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let was_len = self.current.semantic.skills.len();
        // AUD-109 Problem C: Re-selecting the exact same catalog entry on an already-saved
        // protected `Default` slot must NOT enter pending mode or bypass 2-step confirmation.
        if index < was_len
            && self.current.skill_meta[index].pending_default.is_none()
            && self.current.semantic.skills[index].kind == SkillKind::Default
            && self.current.semantic.skills[index].id.as_deref() == Some(record.id.as_str())
            && self.current.semantic.skills[index].name.as_deref() == Some(record.name.as_str())
            && self.current.semantic.skills[index].description.as_deref()
                == Some(record.description.as_str())
            && self.current.semantic.skills[index].skill_type.as_deref()
                == Some(record.skill_type.as_str())
            && self.current.semantic.skills[index].key.as_deref() == Some(record.key.as_str())
        {
            return Ok(());
        }
        let backup = if index < was_len {
            let existing_meta = &self.current.skill_meta[index];
            if let Some(prev_backup) = &existing_meta.pending_prev {
                prev_backup.clone()
            } else {
                Box::new(PendingSkillBackup {
                    was_vacant: false,
                    snapshot: Some(self.current.semantic.skills[index].clone()),
                    op: existing_meta.op,
                    source_index: existing_meta.source_index,
                    slot_uid: existing_meta.slot_uid,
                })
            }
        } else {
            Box::new(PendingSkillBackup {
                was_vacant: true,
                snapshot: None,
                op: SkillOpKind::AddVacantDefault,
                source_index: None,
                slot_uid: 0,
            })
        };

        let mut next = self.current.clone();
        next.draft
            .apply_default_skill(baseline, index, record.clone())?;
        let slot =
            sync_skill_snapshot_from_draft(baseline, &next.draft, index).ok_or_else(|| {
                AppError::Core(CoreError::InvalidEdit("pending default missing".to_owned()))
            })?;
        if index == was_len {
            next.semantic.skills.push(slot);
            let slot_uid = self.alloc_skill_slot_uid();
            next.skill_meta.push(SkillHistoryMeta {
                source_index: None,
                op: SkillOpKind::AddVacantDefault,
                pending_default: Some(record),
                pending_prev: Some(backup),
                slot_uid,
            });
        } else {
            next.semantic.skills[index] = slot;
            let meta = &mut next.skill_meta[index];
            meta.op = if meta.source_index.is_some() {
                SkillOpKind::ApplyDefault
            } else {
                SkillOpKind::AddVacantDefault
            };
            meta.pending_default = Some(record);
            meta.pending_prev = Some(backup);
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Edits the text of an unpersisted pending catalog choice.
    ///
    /// - Matching normalized (`\r\n`/`\r` -> `\n`) `(name, description)` confirms the exact default.
    /// - Diverging text (with non-empty `name`) converts the slot into an `Original` skill with a
    ///   newly allocated `skN` ID without requiring the 2-step persisted-default confirmations.
    pub fn edit_pending_default_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        let Some(record) = self.pending_default_skill(index).cloned() else {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "skill slot {index} does not have an active pending default selection"
            ))));
        };
        let name = name.into();
        let description = description.into();
        let baseline = self.verified_baseline.sheet();
        let matches_catalog = normalize_newlines(&name) == normalize_newlines(&record.name)
            && normalize_newlines(&description) == normalize_newlines(&record.description);

        let mut next = self.current.clone();
        if matches_catalog {
            next.draft
                .apply_default_skill(baseline, index, record.clone())?;
            next.skill_meta[index].op = if next.skill_meta[index].source_index.is_some() {
                SkillOpKind::ApplyDefault
            } else {
                SkillOpKind::AddVacantDefault
            };
        } else {
            next.draft
                .convert_pending_default_to_original(baseline, index, name, description)?;
            next.skill_meta[index].op = SkillOpKind::PendingDefaultOriginal;
        }
        if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index) {
            next.semantic.skills[index] = slot;
        }
        if next.semantic == self.current.semantic && next.skill_meta == self.current.skill_meta {
            return Ok(());
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Cancels an unpersisted pending catalog choice and restores the pre-selection slot state.
    pub fn cancel_pending_default_skill(&mut self, index: usize) -> Result<(), AppError> {
        let Some(backup) = self
            .current
            .skill_meta
            .get(index)
            .and_then(|m| m.pending_prev.as_deref())
            .cloned()
        else {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "skill slot {index} does not have an active pending default selection"
            ))));
        };
        let baseline = self.verified_baseline.sheet();
        let mut next_skills = self.current.semantic.skills.clone();
        let mut next_meta = self.current.skill_meta.clone();
        if backup.was_vacant {
            next_skills.remove(index);
            next_meta.remove(index);
        } else {
            let prev_snap = backup.snapshot.ok_or_else(|| {
                AppError::Core(CoreError::InvalidEdit(
                    "pending backup is missing previous snapshot".to_owned(),
                ))
            })?;
            next_skills[index] = prev_snap;
            next_meta[index] = SkillHistoryMeta {
                source_index: backup.source_index,
                op: backup.op,
                pending_default: None,
                pending_prev: None,
                slot_uid: backup.slot_uid,
            };
        }

        // AUD-109: Preserve ALL other section edits (including icon/voiceId/subIcons) by clearing
        // only skill edits on the cloned draft and replaying the restored skill slice.
        let mut next_draft = self.current.draft.clone();
        next_draft.clear_skill_edits();
        let repaired_flags: Vec<bool> = next_skills
            .iter()
            .zip(&next_meta)
            .map(|(s, m)| {
                m.source_index
                    .and_then(|si| baseline.skills().get(si))
                    .is_some_and(|b| b.classification.needs_id_repair)
                    && s.kind == SkillKind::Original
            })
            .collect();
        replay_skills_into_draft(
            baseline,
            &mut next_draft,
            &next_skills,
            &repaired_flags,
            &next_meta,
        )?;

        let mut next = self.current.clone();
        next.semantic.skills = next_skills;
        next.skill_meta = next_meta;
        next.draft = next_draft;
        self.commit_edit(next);
        Ok(())
    }

    /// Atomically applies the latest `(name, description)` text AND confirms an unpersisted pending
    /// catalog choice in a single Undo/generation commit (AUD-121).
    ///
    /// - Matching normalized (`\r\n`/`\r` -> `\n`) `(name, description)` confirms the exact default.
    /// - Diverging text (with non-empty `name`) converts the slot into an `Original` skill using
    ///   the same `AUD-109` origin rules (`ConfirmedPendingOriginal` / `AddVacantOriginal`).
    /// - On validation error, `self.current`, `undo_stack`, and `generation` remain unchanged.
    pub fn confirm_pending_default_skill_with_text(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        let Some(record) = self.pending_default_skill(index).cloned() else {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "skill slot {index} does not have an active pending default selection"
            ))));
        };
        let name = name.into();
        let description = description.into();
        let baseline = self.verified_baseline.sheet();
        let matches_catalog = normalize_newlines(&name) == normalize_newlines(&record.name)
            && normalize_newlines(&description) == normalize_newlines(&record.description);

        let mut next = self.current.clone();
        if matches_catalog {
            next.draft
                .apply_default_skill(baseline, index, record.clone())?;
            let meta = &mut next.skill_meta[index];
            meta.op = if meta.source_index.is_some() {
                SkillOpKind::ApplyDefault
            } else {
                SkillOpKind::AddVacantDefault
            };
            meta.pending_default = None;
            meta.pending_prev = None;
        } else {
            next.draft
                .convert_pending_default_to_original(baseline, index, name, description)?;
            let meta = &mut next.skill_meta[index];
            meta.op = if meta.source_index.is_some() {
                SkillOpKind::ConfirmedPendingOriginal
            } else {
                SkillOpKind::AddVacantOriginal
            };
            meta.pending_default = None;
            meta.pending_prev = None;
        }
        if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index) {
            next.semantic.skills[index] = slot;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Explicitly confirms an unpersisted pending catalog choice, clearing the pending marker
    /// while preserving the resulting `Default` or `Original` draft edit.
    pub fn confirm_pending_default_skill(&mut self, index: usize) -> Result<(), AppError> {
        if self.pending_default_skill(index).is_none() {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "skill slot {index} does not have an active pending default selection"
            ))));
        }
        let mut next = self.current.clone();
        if let Some(meta) = next.skill_meta.get_mut(index) {
            meta.pending_default = None;
            meta.pending_prev = None;
            if meta.op == SkillOpKind::PendingDefaultOriginal {
                meta.op = if meta.source_index.is_some() {
                    SkillOpKind::ConfirmedPendingOriginal
                } else {
                    SkillOpKind::AddVacantOriginal
                };
            }
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Replaces a protected default skill with an original skill (two confirmations required).
    pub fn replace_default_skill_with_original(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        first_confirmation: bool,
        second_confirmation: bool,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        next.draft.replace_default_skill_with_original(
            baseline,
            index,
            name,
            description,
            first_confirmation,
            second_confirmation,
        )?;
        if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index)
            && let Some(target) = next.semantic.skills.get_mut(index)
        {
            *target = slot;
        }
        if let Some(meta) = next.skill_meta.get_mut(index) {
            meta.op = if meta.source_index.is_some() {
                SkillOpKind::ReplaceDefault
            } else {
                SkillOpKind::AddVacantOriginal
            };
            meta.pending_default = None;
            meta.pending_prev = None;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Deletes a skill slot (middle -> explicit empty slot; tail -> removes object & restores vacant slot).
    pub fn delete_skill(&mut self, index: usize) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let was_len = self.current.semantic.skills.len();
        let mut next = self.current.clone();
        next.draft.delete_skill(baseline, index)?;
        if index == was_len - 1 {
            next.semantic.skills.pop();
            next.skill_meta.pop();
        } else {
            if let Some(slot) = sync_skill_snapshot_from_draft(baseline, &next.draft, index) {
                next.semantic.skills[index] = slot;
            }
            if let Some(meta) = next.skill_meta.get_mut(index) {
                meta.op = SkillOpKind::DeleteMiddleEmpty;
                meta.pending_default = None;
                meta.pending_prev = None;
            }
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Reorders current draft skill entries by permutation while preserving unedited bytes.
    pub fn reorder_skills(&mut self, new_order: Vec<usize>) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let identity: Vec<usize> = (0..self.current.semantic.skills.len()).collect();
        if new_order == identity {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft.reorder_skills(baseline, new_order.clone())?;
        next.semantic.skills = new_order
            .iter()
            .map(|&i| self.current.semantic.skills[i].clone())
            .collect();
        next.skill_meta = new_order
            .iter()
            .map(|&i| self.current.skill_meta[i].clone())
            .collect();
        self.commit_edit(next);
        Ok(())
    }

    /// Updates the contiguous personality keyword slots (0..=6), recording Undo history.
    pub fn set_personalities(
        &mut self,
        keywords: Vec<PersonalityKeywordRecord>,
    ) -> Result<(), AppError> {
        if self.current.semantic.personalities == keywords {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .set_personalities(self.verified_baseline.sheet(), keywords.clone())?;
        next.semantic.personalities = keywords;
        self.commit_edit(next);
        Ok(())
    }

    /// Edits one text field of a normal memory at `pos`, recording Undo history.
    pub fn edit_memory_field(
        &mut self,
        pos: usize,
        field: MemoryField,
        value: impl Into<String>,
    ) -> Result<(), AppError> {
        let value = value.into();
        let mut next = self.current.clone();
        next.draft
            .set_memory_field(self.verified_baseline.sheet(), pos, field, value.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        if let Some(rec) = next.semantic.memories.get_mut(pos) {
            rec.set_field_value(field, value.clone());
        }
        if let Some(meta) = next.memory_meta.get_mut(pos)
            && let Some(raw) = meta.raw_object_json.as_ref()
            && let Some(patched) = patch_memory_raw_json_field(raw, field, &value)
        {
            meta.raw_object_json = Some(patched);
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Moves a memory from `from_pos` to `to_pos`, recording Undo history.
    pub fn move_memory(&mut self, from_pos: usize, to_pos: usize) -> Result<(), AppError> {
        if from_pos == to_pos {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .move_memory(self.verified_baseline.sheet(), from_pos, to_pos)?;
        let moved = next.semantic.memories.remove(from_pos);
        next.semantic.memories.insert(to_pos, moved);
        let moved_meta = next.memory_meta.remove(from_pos);
        next.memory_meta.insert(to_pos, moved_meta);
        self.commit_edit(next);
        Ok(())
    }

    /// Replaces the tag list of a normal memory at `pos` (ADR 0012 exact preservation).
    pub fn set_memory_tags(&mut self, pos: usize, tags: Vec<String>) -> Result<(), AppError> {
        let mut next = self.current.clone();
        next.draft
            .set_memory_tags(self.verified_baseline.sheet(), pos, tags.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        if let Some(rec) = next.semantic.memories.get_mut(pos) {
            rec.tags = tags.clone();
        }
        if let Some(meta) = next.memory_meta.get_mut(pos)
            && let Some(raw) = meta.raw_object_json.as_ref()
            && let Some(patched) = patch_memory_raw_json_tags(raw, &tags)
        {
            meta.raw_object_json = Some(patched);
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Atomically applies all 5 text fields and tags of a normal memory at `pos` as a single
    /// Undo/Redo step (`R4-G4b`). Leaves session state untouched on error or no-op.
    #[allow(clippy::too_many_arguments)]
    pub fn commit_memory_edits(
        &mut self,
        pos: usize,
        title: String,
        summary: String,
        location: String,
        intent: String,
        outcome: String,
        tags: Vec<String>,
    ) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let mut next = self.current.clone();
        next.draft
            .set_memory_field(baseline, pos, MemoryField::Title, title.clone())?;
        next.draft
            .set_memory_field(baseline, pos, MemoryField::Summary, summary.clone())?;
        next.draft
            .set_memory_field(baseline, pos, MemoryField::Location, location.clone())?;
        next.draft
            .set_memory_field(baseline, pos, MemoryField::Intent, intent.clone())?;
        next.draft
            .set_memory_field(baseline, pos, MemoryField::Outcome, outcome.clone())?;
        next.draft.set_memory_tags(baseline, pos, tags.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        let prev_rec = &self.current.semantic.memories[pos];
        if let Some(rec) = next.semantic.memories.get_mut(pos) {
            rec.title = title;
            rec.summary = summary;
            rec.location = location;
            rec.intent = intent;
            rec.outcome = outcome;
            rec.tags = tags;
        }
        if let Some(meta) = next.memory_meta.get_mut(pos)
            && let Some(raw) = meta.raw_object_json.as_ref()
        {
            meta.raw_object_json = patch_memory_raw_json_to_match(
                raw.as_bytes(),
                prev_rec,
                &next.semantic.memories[pos],
            )
            .filter(|s| s.len() <= sheet_core::MAX_RAW_MEMORY_OBJECT_JSON_BYTES);
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Generates a unique memory ID matching the v2.3.0 `format_memory_id` contract:
    /// `memory_<uuid-v4>_YYYY-MM-DD-HH-MM` (UTC), checking non-collision against existing
    /// non-placeholder IDs in `self.memories()`. Uses pure stdlib (no new deps, no `unsafe`).
    pub fn generate_unique_memory_id(&self) -> String {
        let (year, month, day, hour, minute) = utc_timestamp_minutes(std::time::SystemTime::now());
        let salt = self.memories().len() as u64;
        let existing: std::collections::HashSet<&str> = self
            .current
            .semantic
            .memories
            .iter()
            .filter(|m| !m.is_placeholder)
            .map(|m| m.id.as_str())
            .collect();
        let mut attempt = 0u64;
        loop {
            let b = generate_uuid_v4_bytes(salt, attempt);
            let candidate = format!(
                "memory_{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}_{:04}-{:02}-{:02}-{:02}-{:02}",
                b[0],
                b[1],
                b[2],
                b[3],
                b[4],
                b[5],
                b[6],
                b[7],
                b[8],
                b[9],
                b[10],
                b[11],
                b[12],
                b[13],
                b[14],
                b[15],
                year,
                month,
                day,
                hour,
                minute
            );
            if !existing.contains(candidate.as_str()) {
                return candidate;
            }
            attempt = attempt.wrapping_add(1);
        }
    }

    /// Appends a new normal memory with `id` (up to `MAX_MEMORIES = 15`), recording Undo history.
    pub fn add_normal_memory(&mut self, id: impl Into<String>) -> Result<usize, AppError> {
        let id = id.into();
        let mut next = self.current.clone();
        let pos = next
            .draft
            .add_normal_memory(self.verified_baseline.sheet(), id.clone())?;
        next.semantic.memories.push(MemoryRecord::new_normal(id));
        let memory_uid = self.alloc_memory_uid();
        let origin_uid = self.alloc_memory_origin_uid();
        next.memory_meta.push(MemoryHistoryMeta {
            source_index: None,
            memory_uid,
            origin_uid,
            raw_object_json: None,
            html_preservation: None,
        });
        self.commit_edit(next);
        Ok(pos)
    }

    /// Appends empty placeholder memories until `MAX_MEMORIES` (15), returning count added.
    pub fn fill_placeholder_memories(&mut self) -> Result<usize, AppError> {
        let mut next = self.current.clone();
        let added = next
            .draft
            .fill_placeholder_memories(self.verified_baseline.sheet())?;
        if added == 0 {
            return Ok(0);
        }
        for _ in 0..added {
            next.semantic
                .memories
                .push(MemoryRecord::empty_placeholder());
            let memory_uid = self.alloc_memory_uid();
            let origin_uid = self.alloc_memory_origin_uid();
            next.memory_meta.push(MemoryHistoryMeta {
                source_index: None,
                memory_uid,
                origin_uid,
                raw_object_json: None,
                html_preservation: None,
            });
        }
        self.commit_edit(next);
        Ok(added)
    }

    /// Removes the memory entry at `pos`, shifting subsequent entries and recording Undo history.
    pub fn remove_memory(&mut self, pos: usize) -> Result<(), AppError> {
        let mut next = self.current.clone();
        next.draft
            .remove_memory(self.verified_baseline.sheet(), pos)?;
        next.semantic.memories.remove(pos);
        next.memory_meta.remove(pos);
        self.commit_edit(next);
        Ok(())
    }

    /// Converts a placeholder memory at `pos` into a normal memory with `id`.
    ///
    /// Keeps `memory_uid` (UI slot identity) while resetting `source_index = None` and allocating
    /// a fresh `origin_uid` so the recreated entry never inherits stale baseline unknown attrs (`AUD-139`).
    pub fn convert_placeholder_to_normal(
        &mut self,
        pos: usize,
        id: impl Into<String>,
    ) -> Result<(), AppError> {
        let id = id.into();
        let mut next = self.current.clone();
        next.draft.convert_placeholder_to_normal(
            self.verified_baseline.sheet(),
            pos,
            id.clone(),
        )?;
        next.semantic.memories[pos] = MemoryRecord::new_normal(id);
        let new_origin_uid = self.alloc_memory_origin_uid();
        if let Some(meta) = next.memory_meta.get_mut(pos) {
            meta.source_index = None;
            meta.origin_uid = new_origin_uid;
            meta.raw_object_json = None;
            meta.html_preservation = None;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Replaces a normal memory at `pos` with an empty placeholder slot.
    ///
    /// Keeps `memory_uid` (UI slot identity) while resetting `source_index = None` and allocating
    /// a fresh `origin_uid` (`AUD-139`).
    pub fn replace_memory_with_placeholder(&mut self, pos: usize) -> Result<(), AppError> {
        let mut next = self.current.clone();
        next.draft
            .replace_memory_with_placeholder(self.verified_baseline.sheet(), pos)?;
        next.semantic.memories[pos] = MemoryRecord::empty_placeholder();
        let new_origin_uid = self.alloc_memory_origin_uid();
        if let Some(meta) = next.memory_meta.get_mut(pos) {
            meta.source_index = None;
            meta.origin_uid = new_origin_uid;
            meta.raw_object_json = None;
            meta.html_preservation = None;
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Sets `data.voiceId`, recording Undo history.
    pub fn set_voice_id(&mut self, voice_id: impl Into<String>) -> Result<(), AppError> {
        let voice_id = voice_id.into();
        let mut next = self.current.clone();
        next.draft
            .set_voice_id(self.verified_baseline.sheet(), voice_id.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        next.semantic.voice = VoiceState::Set(voice_id);
        next.semantic.voice_empty_kind = None;
        self.commit_edit(next);
        Ok(())
    }

    /// Removes `data.voiceId` (`VoiceState::Absent`), recording Undo history.
    pub fn clear_voice_id(&mut self) -> Result<(), AppError> {
        let mut next = self.current.clone();
        next.draft.clear_voice_id(self.verified_baseline.sheet())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        next.semantic.voice = VoiceState::Absent;
        next.semantic.voice_empty_kind = None;
        self.commit_edit(next);
        Ok(())
    }

    /// Restores the exact baseline `data.voiceId` state (`Absent`, `Empty(Null)`,
    /// `Empty(EmptyString)`, or `Set(id)`) as a normal Undoable edit (`AUD-140` / `R4-G4c`).
    pub fn restore_baseline_voice_id(&mut self) -> Result<(), AppError> {
        let baseline = self.verified_baseline.sheet();
        let target_voice = baseline.voice_state().clone();
        let target_empty = baseline.voice_empty_kind();
        let mut next = self.current.clone();
        match &target_voice {
            VoiceState::Absent => next.draft.clear_voice_id(baseline)?,
            VoiceState::Empty => {
                let kind = target_empty.unwrap_or(VoiceEmptyKind::EmptyString);
                next.draft.restore_empty_voice_id(baseline, kind)?;
            }
            VoiceState::Set(id) => next.draft.set_voice_id(baseline, id.clone())?,
        }
        if next.draft == self.current.draft
            && next.semantic.voice == target_voice
            && next.semantic.voice_empty_kind == target_empty
        {
            return Ok(());
        }
        next.semantic.voice = target_voice;
        next.semantic.voice_empty_kind = target_empty;
        self.commit_edit(next);
        Ok(())
    }

    /// Replaces the additional icons list (`0..=8`), recording Undo history.
    pub fn set_sub_icons(&mut self, icons: Vec<SubIconInfo>) -> Result<(), AppError> {
        let mut next = self.current.clone();
        next.draft
            .set_sub_icons(self.verified_baseline.sheet(), icons.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        let baseline = self.verified_baseline.sheet();
        let mut used_src = vec![false; baseline.sub_icons().len()];
        let mut next_icon_uid = self.next_sub_icon_uid;
        let mut alloc_icon_uid = || {
            let u = next_icon_uid;
            next_icon_uid = next_icon_uid.saturating_add(1);
            u
        };
        let mut next_meta = Vec::with_capacity(icons.len());
        for icon in &icons {
            if let Some(src_idx) = baseline
                .sub_icons()
                .iter()
                .enumerate()
                .position(|(j, b)| !used_src[j] && b == icon)
            {
                used_src[src_idx] = true;
                let uid = self
                    .baseline_sub_icon_uids
                    .get(src_idx)
                    .copied()
                    .unwrap_or_else(&mut alloc_icon_uid);
                let raw_object_json = baseline
                    .sub_icon_raw_object_json(src_idx)
                    .and_then(sanitize_raw_object_to_arc_str);
                let restorable_legacy_label = validate_additional_icon_label(&icon.label)
                    .is_err()
                    .then(|| Arc::from(icon.label.as_str()));
                next_meta.push(SubIconHistoryMeta {
                    source_index: Some(src_idx),
                    sub_icon_uid: uid,
                    raw_object_json,
                    restorable_legacy_label,
                });
            } else {
                let uid = alloc_icon_uid();
                next_meta.push(SubIconHistoryMeta {
                    source_index: None,
                    sub_icon_uid: uid,
                    raw_object_json: None,
                    restorable_legacy_label: None,
                });
            }
        }
        self.next_sub_icon_uid = next_icon_uid;
        next.semantic.has_sub_icons_key = !icons.is_empty();
        next.semantic.sub_icons = icons;
        next.sub_icon_meta = next_meta;
        self.commit_edit(next);
        Ok(())
    }

    /// Appends one validated additional icon (`MAX_ADDITIONAL_ICONS = 8`), recording Undo history.
    pub fn add_sub_icon(&mut self, icon: SubIconInfo) -> Result<usize, AppError> {
        let mut next = self.current.clone();
        let pos = next
            .draft
            .add_sub_icon(self.verified_baseline.sheet(), icon.clone())?;
        next.semantic.sub_icons.push(icon);
        next.semantic.has_sub_icons_key = true;
        let sub_icon_uid = self.alloc_sub_icon_uid();
        next.sub_icon_meta.push(SubIconHistoryMeta {
            source_index: None,
            sub_icon_uid,
            raw_object_json: None,
            restorable_legacy_label: None,
        });
        self.commit_edit(next);
        Ok(pos)
    }

    /// Edits the label of the additional icon at `index` (1..=20 UTF-16 code units).
    pub fn edit_sub_icon_label(
        &mut self,
        index: usize,
        label: impl Into<String>,
    ) -> Result<(), AppError> {
        let label = label.into();
        let mut next = self.current.clone();
        next.draft
            .edit_sub_icon_label(self.verified_baseline.sheet(), index, label.clone())?;
        if next.draft == self.current.draft {
            return Ok(());
        }
        if let Some(icon) = next.semantic.sub_icons.get_mut(index) {
            icon.label = label.clone();
        }
        if let Some(meta) = next.sub_icon_meta.get_mut(index)
            && let Some(raw_obj) = meta.raw_object_json.as_deref()
            && let Ok(patched) = patch_sub_icon_label_in_object(raw_obj.as_bytes(), &label)
            && let Ok(patched_str) = String::from_utf8(patched)
        {
            meta.raw_object_json = Some(Arc::from(patched_str.as_str()));
        }
        self.commit_edit(next);
        Ok(())
    }

    /// Reorders additional icons by permutation while preserving unknown JSON attributes.
    pub fn reorder_sub_icons(&mut self, new_order: Vec<usize>) -> Result<(), AppError> {
        let identity: Vec<usize> = (0..self.current.semantic.sub_icons.len()).collect();
        if new_order == identity {
            return Ok(());
        }
        let mut next = self.current.clone();
        next.draft
            .reorder_sub_icons(self.verified_baseline.sheet(), new_order.clone())?;
        next.semantic.sub_icons = new_order
            .iter()
            .map(|&i| self.current.semantic.sub_icons[i].clone())
            .collect();
        next.sub_icon_meta = new_order
            .iter()
            .map(|&i| self.current.sub_icon_meta[i].clone())
            .collect();
        self.commit_edit(next);
        Ok(())
    }

    /// Removes the additional icon at `index`, deleting the `"subIcons"` key when the last icon
    /// is removed (`AUD-74`).
    pub fn remove_sub_icon(&mut self, index: usize) -> Result<(), AppError> {
        let _ = self.remove_sub_icon_returning_backup(index)?;
        Ok(())
    }

    /// Removes the additional icon at `index` and returns an opaque [`RemovedSubIconBackup`] so
    /// the unsaved deletion can be restored losslessly while on the same verified baseline.
    pub fn remove_sub_icon_returning_backup(
        &mut self,
        index: usize,
    ) -> Result<RemovedSubIconBackup, AppError> {
        let mut next = self.current.clone();
        next.draft
            .remove_sub_icon(self.verified_baseline.sheet(), index)?;
        let info = next.semantic.sub_icons.remove(index);
        let meta = next.sub_icon_meta.remove(index);
        if next.semantic.sub_icons.is_empty() {
            next.semantic.has_sub_icons_key = false;
        }
        let backup = RemovedSubIconBackup {
            baseline_sha256: self.verified_baseline.sha256,
            original_index: index,
            info,
            meta,
        };
        self.commit_edit(next);
        Ok(backup)
    }

    /// Restores a previously deleted additional icon from [`RemovedSubIconBackup`], preserving
    /// its `sub_icon_uid`, `source_index`, legacy label, and unknown JSON attributes. Rejects
    /// stale backups from a different verified baseline, read-only `subIcons`, or when at max capacity.
    pub fn restore_removed_sub_icon(
        &mut self,
        backup: RemovedSubIconBackup,
    ) -> Result<usize, AppError> {
        let baseline = self.verified_baseline.sheet();
        if backup.baseline_sha256 != self.verified_baseline.sha256 {
            return Err(AppError::Core(CoreError::InvalidEdit(
                "削除控えは別の保存基準から作成されたため復元できません。".to_owned(),
            )));
        }
        if !baseline.is_section_editable(sheet_core::SectionName::SubIcons) {
            return Err(AppError::Core(CoreError::SectionReadOnly(
                sheet_core::SectionName::SubIcons,
            )));
        }
        if backup.meta.sub_icon_uid != 0
            && self
                .current
                .sub_icon_meta
                .iter()
                .any(|m| m.sub_icon_uid == backup.meta.sub_icon_uid)
        {
            return Err(AppError::Core(CoreError::InvalidEdit(
                "復元対象の追加アイコンは既に存在するため復元できません。".to_owned(),
            )));
        }
        if self.current.semantic.sub_icons.len() >= MAX_ADDITIONAL_ICONS {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "追加アイコンは最大 {MAX_ADDITIONAL_ICONS} 件のため復元できません。"
            ))));
        }
        let insert_at = backup
            .original_index
            .min(self.current.semantic.sub_icons.len());
        let mut next = self.current.clone();
        next.semantic.sub_icons.insert(insert_at, backup.info);
        next.sub_icon_meta.insert(insert_at, backup.meta);
        next.semantic.has_sub_icons_key = true;
        next.draft.reset_sub_icons_edit();
        let rebuilt_meta = rebuild_sub_icons_draft(
            baseline,
            &mut next.draft,
            true,
            &next.semantic.sub_icons,
            &next.sub_icon_meta,
            &self.baseline_sub_icon_uids,
        )?;
        next.sub_icon_meta = rebuilt_meta;
        self.commit_edit(next);
        Ok(insert_at)
    }

    /// Undoes the last edit across any section. Works across verified saves while preserving `dirty` accuracy.
    /// Never clears `recovery_retained` while `SaveUncertain` is active (AUD-36 / AUD-52 / AUD-69).
    /// If draft reconstruction fails, `undo_stack`, `redo_stack`, and `current` remain untouched.
    pub fn undo(&mut self) -> Result<bool, AppError> {
        let Some(prev) = self.undo_stack.last() else {
            return Ok(false);
        };
        let rebuilt = rebuild_draft(
            self.verified_baseline.sheet(),
            self.verified_baseline.sha256,
            &self.baseline_slot_uids,
            &self.baseline_memory_origins,
            &self.baseline_sub_icon_uids,
            prev,
        )?;
        let prev = self.undo_stack.pop().expect("undo_stack checked non-empty");
        self.redo_stack.push(self.current.clone());
        self.current = EditSnapshot {
            semantic: prev.semantic,
            skill_meta: rebuilt.skill_meta,
            memory_meta: rebuilt.memory_meta,
            sub_icon_meta: rebuilt.sub_icon_meta,
            baseline_sha: self.verified_baseline.sha256,
            draft: rebuilt.draft,
        };
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
        Ok(true)
    }

    /// Redoes the last undone edit across any section.
    /// Never clears `recovery_retained` while `SaveUncertain` is active (AUD-36 / AUD-52 / AUD-69).
    /// If draft reconstruction fails, `undo_stack`, `redo_stack`, and `current` remain untouched.
    pub fn redo(&mut self) -> Result<bool, AppError> {
        let Some(next) = self.redo_stack.last() else {
            return Ok(false);
        };
        let rebuilt = rebuild_draft(
            self.verified_baseline.sheet(),
            self.verified_baseline.sha256,
            &self.baseline_slot_uids,
            &self.baseline_memory_origins,
            &self.baseline_sub_icon_uids,
            next,
        )?;
        let next = self.redo_stack.pop().expect("redo_stack checked non-empty");
        self.undo_stack.push(self.current.clone());
        self.current = EditSnapshot {
            semantic: next.semantic,
            skill_meta: rebuilt.skill_meta,
            memory_meta: rebuilt.memory_meta,
            sub_icon_meta: rebuilt.sub_icon_meta,
            baseline_sha: self.verified_baseline.sha256,
            draft: rebuilt.draft,
        };
        self.generation = self.generation.next();
        self.recovery_retained = self.dirty() || !self.gate.is_available();
        Ok(true)
    }

    /// Captures an immutable [`SaveRequest`] pinning the current [`SessionGeneration`] (AUD-58).
    ///
    /// Marks the session as having a save in flight so a second concurrent save cannot start
    /// until [`Session::apply_save_result`] or [`Session::cancel_save`] is called.
    /// Edits, Undo, and Redo remain permitted and advance `self.generation`.
    pub fn begin_save(
        &mut self,
        dest: impl AsRef<Path>,
        destination: SaveDestination,
    ) -> Result<SaveRequest, SaveFailure> {
        if !self.can_start_save() {
            return Err(SaveFailure::SaveBlockedByCapability(self.save_capability()));
        }
        let dest = dest.as_ref().to_path_buf();
        let Some(dest_dir) = dest.parent().map(Path::to_path_buf) else {
            return Err(SaveFailure::PrePublishAborted(
                "destination has no parent directory".to_owned(),
            ));
        };

        let request_id = SaveRequestId::next_unique();
        self.in_flight_request = Some(request_id);
        Ok(SaveRequest {
            session_id: self.session_id,
            request_id,
            saved_generation: self.generation,
            dest,
            dest_dir,
            destination,
            initial_original: self.initial_original.clone(),
            baseline_sheet: self.verified_baseline.sheet().clone(),
            draft: self.current.draft.clone(),
            gate: self.gate.clone(),
        })
    }

    /// Cancels an unexecuted [`SaveRequest`] by value, verifying that both `session_id` and
    /// `request_id` match this session's active in-flight save (AUD-64).
    ///
    /// A mismatched request from another session is rejected without releasing this session's
    /// active in-flight lock.
    pub fn cancel_save(&mut self, request: SaveRequest) -> Result<(), SaveFailure> {
        if request.session_id != self.session_id
            || self.in_flight_request != Some(request.request_id)
        {
            return Err(SaveFailure::MismatchedSaveRequest);
        }
        self.in_flight_request = None;
        Ok(())
    }

    /// Recovers session `in_flight_request` state when an async save worker disconnects or panics
    /// before delivering a [`SaveResult`] (AUD-66).
    ///
    /// - When `may_have_published` is `true` (e.g. worker panicked after starting `execute_save`),
    ///   latches `ProcessSaveGate` to `SaveUncertain`, retains `recovery_retained = true`, and
    ///   preserves draft/Undo/`VerifiedBaseline`.
    /// - When `may_have_published` is `false` (strictly pre-publish channel drop), releases
    ///   `in_flight_request` while preserving draft/Undo/`VerifiedBaseline` and `Available` state.
    pub fn abort_in_flight_on_worker_loss(
        &mut self,
        request_id: SaveRequestId,
        may_have_published: bool,
        cause: impl Into<String>,
        preserved_paths: Vec<PathBuf>,
    ) -> Result<(), SaveFailure> {
        if self.in_flight_request != Some(request_id) {
            return Err(SaveFailure::MismatchedSaveRequest);
        }
        self.in_flight_request = None;
        self.recovery_retained = true;
        if may_have_published {
            let reason = cause.into();
            self.gate
                .latch_uncertain(reason.clone(), preserved_paths.clone());
            return Err(SaveFailure::Uncertain {
                cause: reason,
                preserved_paths,
            });
        }
        Ok(())
    }

    /// Applies the single-use [`SaveResult`] of [`execute_save`] back to this [`Session`],
    /// verifying `session_id`, `request_id`, and `saved_generation` (AUD-58 / AUD-63 / AUD-64).
    ///
    /// Any result whose `(session_id, request_id)` does not match this session's active in-flight
    /// save (whether success or failure) is rejected with [`SaveFailure::MismatchedSaveResult`]
    /// without altering the active in-flight lock or any session state.
    pub fn apply_save_result(&mut self, result: SaveResult) -> Result<SaveOutcome, SaveFailure> {
        if result.session_id != self.session_id || self.in_flight_request != Some(result.request_id)
        {
            return Err(SaveFailure::MismatchedSaveResult);
        }
        self.in_flight_request = None;
        let exec = match result.outcome {
            Ok(exec) => exec,
            Err(failure) => {
                if matches!(failure, SaveFailure::Uncertain { .. }) {
                    self.recovery_retained = true;
                }
                return Err(failure);
            }
        };

        // Stage 8-3: Compare current live session generation with the pinned saved_generation.
        // If subsequent edits/undos occurred while the save was executing, NEVER overwrite them,
        // keep old VerifiedBaseline, record stale_published_state so dirty() stays true when
        // live != published, and retain recovery_retained.
        let post_publish_edit_pending = self.generation != result.saved_generation;
        if post_publish_edit_pending {
            self.stale_published_state = Some(snapshot_semantic(&exec.reloaded_sheet));
            self.recovery_retained = self.dirty() || !self.gate.is_available();
        } else {
            self.verified_baseline = VerifiedBaseline {
                sheet: exec.reloaded_sheet,
                sha256: exec.rendered_sha,
                path: exec.dest.clone(),
            };
            self.last_saved_dir = Some(exec.dest_dir);
            self.stale_published_state = None;
            let reloaded_len = self.verified_baseline.sheet().skills().len();
            let mut next_uid = self.next_skill_slot_uid;
            let mut next_baseline_uids: Vec<u64> = self
                .current
                .skill_meta
                .iter()
                .map(|m| {
                    if m.slot_uid != 0 {
                        m.slot_uid
                    } else {
                        let u = next_uid;
                        next_uid = next_uid.saturating_add(1);
                        u
                    }
                })
                .collect();
            while next_baseline_uids.len() < reloaded_len {
                let u = next_uid;
                next_uid = next_uid.saturating_add(1);
                next_baseline_uids.push(u);
            }
            next_baseline_uids.truncate(reloaded_len);
            self.next_skill_slot_uid = next_uid;
            self.baseline_slot_uids = next_baseline_uids;

            let reloaded_mem_len = self.verified_baseline.sheet().memories().len();
            let mut next_mem_uid = self.next_memory_uid;
            let mut next_baseline_mem_uids: Vec<u64> = self
                .current
                .memory_meta
                .iter()
                .map(|m| {
                    if m.memory_uid != 0 {
                        m.memory_uid
                    } else {
                        let u = next_mem_uid;
                        next_mem_uid = next_mem_uid.saturating_add(1);
                        u
                    }
                })
                .collect();
            while next_baseline_mem_uids.len() < reloaded_mem_len {
                let u = next_mem_uid;
                next_mem_uid = next_mem_uid.saturating_add(1);
                next_baseline_mem_uids.push(u);
            }
            next_baseline_mem_uids.truncate(reloaded_mem_len);
            self.next_memory_uid = next_mem_uid;
            self.baseline_memory_uids = next_baseline_mem_uids;

            let mut next_origin_uid = self.next_memory_origin_uid;
            let mut next_baseline_mem_origins: Vec<u64> = self
                .current
                .memory_meta
                .iter()
                .map(|m| {
                    if m.origin_uid != 0 {
                        m.origin_uid
                    } else {
                        let u = next_origin_uid;
                        next_origin_uid = next_origin_uid.saturating_add(1);
                        u
                    }
                })
                .collect();
            while next_baseline_mem_origins.len() < reloaded_mem_len {
                let u = next_origin_uid;
                next_origin_uid = next_origin_uid.saturating_add(1);
                next_baseline_mem_origins.push(u);
            }
            next_baseline_mem_origins.truncate(reloaded_mem_len);
            self.next_memory_origin_uid = next_origin_uid;
            self.baseline_memory_origins = next_baseline_mem_origins;

            let reloaded_icon_len = self.verified_baseline.sheet().sub_icons().len();
            let mut next_icon_uid = self.next_sub_icon_uid;
            let mut next_baseline_icon_uids: Vec<u64> = self
                .current
                .sub_icon_meta
                .iter()
                .map(|m| {
                    if m.sub_icon_uid != 0 {
                        m.sub_icon_uid
                    } else {
                        let u = next_icon_uid;
                        next_icon_uid = next_icon_uid.saturating_add(1);
                        u
                    }
                })
                .collect();
            while next_baseline_icon_uids.len() < reloaded_icon_len {
                let u = next_icon_uid;
                next_icon_uid = next_icon_uid.saturating_add(1);
                next_baseline_icon_uids.push(u);
            }
            next_baseline_icon_uids.truncate(reloaded_icon_len);
            self.next_sub_icon_uid = next_icon_uid;
            self.baseline_sub_icon_uids = next_baseline_icon_uids;

            let (semantic, skill_meta, memory_meta, sub_icon_meta) = snapshot_semantic_and_meta(
                self.verified_baseline.sheet(),
                &self.baseline_slot_uids,
                &self.baseline_memory_uids,
                &self.baseline_memory_origins,
                &self.baseline_sub_icon_uids,
            );
            self.current = EditSnapshot {
                semantic,
                skill_meta,
                memory_meta,
                sub_icon_meta,
                baseline_sha: self.verified_baseline.sha256,
                draft: CharacterSheetDraft::new(),
            };
            self.recovery_retained = self.dirty() || !self.gate.is_available();
            self.generation = self.generation.next();
        }

        match exec.backup_disposition {
            BackupDisposition::ExternalUpdate { backup_path } => {
                Ok(SaveOutcome::ExternalUpdateDetected {
                    dest: exec.dest,
                    backup_path,
                    post_publish_edit_pending,
                })
            }
            BackupDisposition::DeleteWarning {
                backup_path,
                delete_error,
            } => Ok(SaveOutcome::SavedWithBackupDeleteWarning {
                dest: exec.dest,
                backup_path,
                delete_error,
                post_publish_edit_pending,
            }),
            BackupDisposition::None | BackupDisposition::Deleted => Ok(SaveOutcome::Saved {
                dest: exec.dest,
                post_publish_edit_pending,
            }),
        }
    }

    /// Executes the 8-stage protected Save As protocol synchronously (AUD-35/36/37/39/42/43/44/52/57/58/63/64).
    pub fn save_as(
        &mut self,
        dest: impl AsRef<Path>,
        destination: &SaveDestination,
        ops: &dyn SaveOps,
    ) -> Result<SaveOutcome, SaveFailure> {
        let request = self.begin_save(dest, destination.clone())?;
        let pinned_gen = request.saved_generation();
        let result = execute_save(request, |_| pinned_gen, ops);
        self.apply_save_result(result)
    }
}

/// Executes the 8-stage file-system save protocol by consuming [`SaveRequest`] by value,
/// checking the shared [`ProcessSaveGate`] at entry and Stage 7, and querying
/// `current_generation(stage)` at pre-publish checkpoints (AUD-58 / AUD-64).
pub fn execute_save<F>(request: SaveRequest, current_generation: F, ops: &dyn SaveOps) -> SaveResult
where
    F: Fn(SaveStage) -> SessionGeneration,
{
    let session_id = request.session_id;
    let request_id = request.request_id;
    let saved_generation = request.saved_generation;
    let outcome = execute_save_inner(&request, current_generation, ops);
    SaveResult {
        session_id,
        request_id,
        saved_generation,
        outcome,
    }
}

fn execute_save_inner<F>(
    request: &SaveRequest,
    current_generation: F,
    ops: &dyn SaveOps,
) -> Result<SaveExecution, SaveFailure>
where
    F: Fn(SaveStage) -> SessionGeneration,
{
    // Entry gate check (AUD-64): refuse to start if another session latched SaveUncertain
    // after this SaveRequest was created.
    if !request.gate.is_available() {
        return Err(SaveFailure::SaveBlockedByCapability(
            request.gate.capability(),
        ));
    }

    let dest = request.dest.as_path();
    let dest_dir = request.dest_dir.as_path();

    // Stage 1: Verify initial original pin & probe destination identity/metadata/hash.
    verify_original_unchanged(&request.initial_original, ops)
        .map_err(SaveFailure::PrePublishAborted)?;

    let initial_dest_probe = ops.probe_file(dest);
    let initial_existing: Option<TargetSnapshot> = match (&request.destination, initial_dest_probe)
    {
        (_, TargetProbe::Indeterminate { code, message }) => {
            return Err(SaveFailure::IndeterminateTarget { code, message });
        }
        (SaveDestination::New, TargetProbe::NotFound) => None,
        (SaveDestination::New, TargetProbe::Existing { identity, .. }) => {
            if identity.same_physical_file(request.initial_original.identity()) {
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
            if identity.same_physical_file(request.initial_original.identity()) {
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

    // Stage 2: Post-confirmation hook & real SessionGeneration check.
    ops.on_stage(SaveStage::AfterTargetConfirm);
    if current_generation(SaveStage::AfterTargetConfirm) != request.saved_generation {
        return Err(SaveFailure::GenerationChangedBeforePublish);
    }

    // Stage 3: Render in memory with runtime invariant-segment byte verification.
    let rendered = render_and_verify(&request.baseline_sheet, &request.draft)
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
    if Sha256Digest::of(&temp_bytes) != rendered_sha {
        let _ = ops.remove_file(&temp_path);
        return Err(SaveFailure::PrePublishAborted(
            "temp file reload verification failed".to_owned(),
        ));
    }
    let expected_sheet = match load_character_sheet(temp_bytes) {
        Ok(s) => s,
        Err(_) => {
            let _ = ops.remove_file(&temp_path);
            return Err(SaveFailure::PrePublishAborted(
                "temp file reload verification failed".to_owned(),
            ));
        }
    };

    // Stage 7: Final pre-publish re-check (shared gate, real SessionGeneration, original pin, destination state).
    ops.on_stage(SaveStage::BeforePublish);
    if !request.gate.is_available() {
        let _ = ops.remove_file(&temp_path);
        return Err(SaveFailure::SaveBlockedByCapability(
            request.gate.capability(),
        ));
    }
    if current_generation(SaveStage::BeforePublish) != request.saved_generation {
        let _ = ops.remove_file(&temp_path);
        return Err(SaveFailure::GenerationChangedBeforePublish);
    }
    if let Err(msg) = verify_original_unchanged(&request.initial_original, ops) {
        let _ = ops.remove_file(&temp_path);
        return Err(SaveFailure::PrePublishAborted(msg));
    }

    let pre_publish_dest = ops.probe_file(dest);
    let existing_h_pre: Option<Sha256Digest> = match (&initial_existing, pre_publish_dest) {
        (None, TargetProbe::NotFound) => None,
        (None, TargetProbe::Existing { identity, .. }) => {
            let _ = ops.remove_file(&temp_path);
            if identity.same_physical_file(request.initial_original.identity()) {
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
            if identity.same_physical_file(request.initial_original.identity()) {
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
                return Err(handle_replace_error(
                    &request.gate,
                    win32,
                    dest,
                    &temp_path,
                    Some(&bak),
                    h_pre,
                    ops,
                ));
            }
            Some(bak)
        }
    };

    // =========================================================================
    // Stage 8 (AUD-52 unified order):
    // NO baseline update, recovery discard, or success notification before 8-1 & 8-2 pass!
    // =========================================================================

    // Stage 8-1: Published target reload, byte & diagnostic check, original pin check.
    ops.on_stage(SaveStage::AfterPublishBeforeReload);
    let published_identity = match ops.probe_file(dest) {
        TargetProbe::Existing {
            identity, sha256, ..
        } if sha256 == rendered_sha => identity,
        _ => {
            return Err(enter_uncertain(
                &request.gate,
                "stage 8-1 published probe failed or hash mismatch".to_owned(),
                collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
            ));
        }
    };
    let published_bytes = match ops.read_bytes(dest) {
        Ok(b) => b,
        Err(e) => {
            return Err(enter_uncertain(
                &request.gate,
                format!("stage 8-1 published reload read failed: {e}"),
                collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
            ));
        }
    };
    if Sha256Digest::of(&published_bytes) != rendered_sha {
        return Err(enter_uncertain(
            &request.gate,
            "stage 8-1 published bytes did not match rendered output".to_owned(),
            collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
        ));
    }
    let reloaded_sheet = match load_character_sheet(published_bytes) {
        Ok(s) => s,
        Err(e) => {
            return Err(enter_uncertain(
                &request.gate,
                format!("stage 8-1 published sheet reload validation failed: {e}"),
                collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
            ));
        }
    };
    if !diagnostics_match_expected(
        expected_sheet.diagnostic_baseline(),
        reloaded_sheet.diagnostic_baseline(),
    ) {
        return Err(enter_uncertain(
            &request.gate,
            "stage 8-1 published sheet diagnostic baseline diverged from expected baseline"
                .to_owned(),
            collect_surviving_paths(ops, &[Some(dest), backup_path.as_deref()]),
        ));
    }
    if let Err(msg) = verify_original_unchanged(&request.initial_original, ops) {
        return Err(enter_uncertain(
            &request.gate,
            format!("stage 8-1 original pin verification failed: {msg}"),
            collect_surviving_paths(
                ops,
                &[
                    Some(request.initial_original.path()),
                    Some(dest),
                    backup_path.as_deref(),
                ],
            ),
        ));
    }

    // Stage 8-2: Backup verification (existing-target replacement only):
    // verify existence, distinct FileIdentity, metadata, and content hash vs H_pre (AUD-52 / AUD-59).
    let backup_verified: Option<(bool, TargetSnapshot)> = match (&backup_path, existing_h_pre) {
        (Some(bak), Some(h_pre)) => {
            ops.on_stage(SaveStage::BeforeBackupVerify);
            match ops.probe_file(bak) {
                TargetProbe::Existing {
                    identity,
                    file_size,
                    last_write_time,
                    sha256,
                } => {
                    if identity.same_physical_file(request.initial_original.identity())
                        || identity.same_physical_file(&published_identity)
                    {
                        return Err(enter_uncertain(
                            &request.gate,
                            "stage 8-2 backup identity collided with original or destination"
                                .to_owned(),
                            collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                        ));
                    }
                    let bak_bytes = match ops.read_bytes(bak) {
                        Ok(b) => b,
                        Err(e) => {
                            return Err(enter_uncertain(
                                &request.gate,
                                format!("stage 8-2 backup read failed: {e}"),
                                collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                            ));
                        }
                    };
                    let actual_bak_sha = Sha256Digest::of(&bak_bytes);
                    if actual_bak_sha != sha256 {
                        return Err(enter_uncertain(
                            &request.gate,
                            "stage 8-2 backup changed during verification".to_owned(),
                            collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                        ));
                    }
                    let snap = TargetSnapshot {
                        identity,
                        file_size,
                        last_write_time,
                        sha256,
                    };
                    Some((actual_bak_sha != h_pre, snap))
                }
                TargetProbe::NotFound => {
                    return Err(enter_uncertain(
                        &request.gate,
                        "stage 8-2 backup file disappeared before verification".to_owned(),
                        collect_surviving_paths(ops, &[Some(dest)]),
                    ));
                }
                TargetProbe::Indeterminate { code, message } => {
                    return Err(enter_uncertain(
                        &request.gate,
                        format!("stage 8-2 backup verification indeterminate ({code}): {message}"),
                        collect_surviving_paths(ops, &[Some(dest), Some(bak.as_path())]),
                    ));
                }
            }
        }
        _ => None,
    };

    // Stage 8-4: TOCTOU-safe backup deletion (only if verified H(backup) == H_pre AND live
    // handle identity/metadata/hash still matches the verified snapshot; AUD-59).
    let backup_disposition = match (backup_path, backup_verified) {
        (Some(bak), Some((true, _))) => BackupDisposition::ExternalUpdate { backup_path: bak },
        (Some(bak), Some((false, snap))) => {
            ops.on_stage(SaveStage::BeforeBackupDelete);
            match ops.remove_verified_backup(&bak, &snap) {
                Ok(()) => BackupDisposition::Deleted,
                Err(err) => BackupDisposition::DeleteWarning {
                    backup_path: bak,
                    delete_error: err.to_string(),
                },
            }
        }
        _ => BackupDisposition::None,
    };

    Ok(SaveExecution {
        dest: dest.to_path_buf(),
        dest_dir: dest_dir.to_path_buf(),
        reloaded_sheet,
        rendered_sha,
        backup_disposition,
    })
}

/// Classifies a `ReplaceFileW` failure (including 1175/1176/1177 partial failures with or
/// without an explicit `backup_path`) and probes all surviving files (AUD-42 / AUD-59).
///
/// The production `execute_save` path ALWAYS passes `Some(&bak)` for existing-file replacement;
/// `backup_path: None` is supported here strictly for lower-level fault-classification testing
/// without weakening the production contract.
pub fn handle_replace_error(
    gate: &ProcessSaveGate,
    win32: Win32Error,
    dest: &Path,
    temp_path: &Path,
    backup_path: Option<&Path>,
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
        let preserved = collect_surviving_paths(ops, &[Some(dest), Some(temp_path), backup_path]);
        let alias_note = if win32.code == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2
            && backup_path.is_none_or(|bp| !preserved.iter().any(|p| p == bp))
        {
            " (別名特定不可)"
        } else {
            ""
        };
        return enter_uncertain(
            gate,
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
                collect_surviving_paths(ops, &[Some(dest), Some(temp_path), backup_path]);
            enter_uncertain(
                gate,
                format!(
                    "ReplaceFileW failed (code {}) and destination integrity could not be confirmed",
                    win32.code
                ),
                preserved,
            )
        }
    }
}

fn enter_uncertain(
    gate: &ProcessSaveGate,
    cause: String,
    preserved_paths: Vec<PathBuf>,
) -> SaveFailure {
    gate.latch_uncertain(cause.clone(), preserved_paths.clone());
    SaveFailure::Uncertain {
        cause,
        preserved_paths,
    }
}

fn verify_original_unchanged(
    initial_original: &InitialOriginalPin,
    ops: &dyn SaveOps,
) -> Result<(), String> {
    match ops.probe_file(initial_original.path()) {
        TargetProbe::Existing {
            identity,
            file_size,
            last_write_time,
            sha256,
        } => {
            let expected = initial_original.snapshot();
            if !expected.matches(&identity, file_size, last_write_time, sha256) {
                if !expected.identity.same_physical_file(&identity) {
                    return Err("initial original file identity changed".to_owned());
                }
                if expected.file_size != file_size {
                    return Err("initial original file size changed".to_owned());
                }
                if expected.sha256 != sha256 {
                    return Err("initial original file content hash changed".to_owned());
                }
                return Err("initial original file last-write time changed".to_owned());
            }
            Ok(())
        }
        TargetProbe::NotFound => Err("initial original file no longer exists".to_owned()),
        TargetProbe::Indeterminate { code, message } => Err(format!(
            "initial original file unreadable ({code}): {message}"
        )),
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

fn diagnostics_match_expected(
    expected: &sheet_core::DiagnosticBaseline,
    actual: &sheet_core::DiagnosticBaseline,
) -> bool {
    sheet_core::SectionName::ALL.iter().all(|&sec| {
        let e = expected.section(sec);
        let a = actual.section(sec);
        e.editable == a.editable
            && e.severity == a.severity
            && e.diagnostic_codes == a.diagnostic_codes
            && e.json_count == a.json_count
            && e.html_count == a.html_count
            && e.position_consistent == a.position_consistent
    })
}

fn snapshot_skill_history_summaries(snapshot: &EditSnapshot) -> Vec<SkillHistorySlotSummary> {
    snapshot
        .semantic
        .skills
        .iter()
        .zip(&snapshot.skill_meta)
        .map(|(skill, meta)| SkillHistorySlotSummary {
            slot_uid: meta.slot_uid,
            kind: skill.kind,
            is_pending: meta.pending_default.is_some(),
        })
        .collect()
}

fn snapshot_memory_history_summaries(snapshot: &EditSnapshot) -> Vec<MemoryHistorySlotSummary> {
    snapshot
        .semantic
        .memories
        .iter()
        .zip(&snapshot.memory_meta)
        .map(|(record, meta)| MemoryHistorySlotSummary {
            memory_uid: meta.memory_uid,
            origin_uid: meta.origin_uid,
            record: record.clone(),
        })
        .collect()
}

fn snapshot_sub_icon_history_summaries(snapshot: &EditSnapshot) -> Vec<SubIconHistorySlotSummary> {
    snapshot
        .semantic
        .sub_icons
        .iter()
        .zip(&snapshot.sub_icon_meta)
        .map(|(icon, meta)| SubIconHistorySlotSummary {
            sub_icon_uid: meta.sub_icon_uid,
            label: icon.label.clone(),
            data_uri: icon.data_uri.clone(),
        })
        .collect()
}

/// Converts Unix epoch seconds (UTC) into `(year, month, day, hour, minute)` using Howard
/// Hinnant's `civil_from_days` algorithm. Clamps `year` to `0..=9999` for fixed 4-digit format.
fn utc_timestamp_minutes(now: std::time::SystemTime) -> (i64, u32, u32, u32, u32) {
    let secs = now
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400) as u32;
    let hour = day_secs / 3_600;
    let minute = (day_secs % 3_600) / 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(m <= 2)).clamp(0, 9999);
    (year, m as u32, d as u32, hour, minute)
}

fn generate_uuid_v4_bytes(salt: u64, attempt: u64) -> [u8; 16] {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());

    let mut h1 = RandomState::new().build_hasher();
    h1.write_u128(nanos);
    h1.write_u64(salt);
    h1.write_u64(attempt);
    h1.write_u32(std::process::id());
    let part1 = h1.finish();

    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(part1);
    h2.write_u128(nanos.rotate_left(17));
    h2.write_u64(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    h2.write_u64(attempt.wrapping_add(1));
    let part2 = h2.finish();

    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&part1.to_be_bytes());
    bytes[8..].copy_from_slice(&part2.to_be_bytes());
    // RFC 4122 version 4 (0100xxxx) and variant 1 (10xxxxxx).
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    bytes
}

fn snapshot_semantic(sheet: &CharacterSheet) -> SemanticState {
    snapshot_semantic_and_meta(sheet, &[], &[], &[], &[]).0
}

fn snapshot_semantic_and_meta(
    sheet: &CharacterSheet,
    baseline_slot_uids: &[u64],
    baseline_memory_uids: &[u64],
    baseline_memory_origins: &[u64],
    baseline_sub_icon_uids: &[u64],
) -> (
    SemanticState,
    Vec<SkillHistoryMeta>,
    Vec<MemoryHistoryMeta>,
    Vec<SubIconHistoryMeta>,
) {
    let mut profile = BTreeMap::new();
    for &field in &ProfileField::ALL {
        if let Some(val) = sheet.profile_value(field) {
            profile.insert(field, val.to_owned());
        }
    }
    let mut status = BTreeMap::new();
    for &field in &StatusField::ALL {
        if let Some(rank) = sheet.status_rank(field) {
            status.insert(field, rank);
        }
    }
    let (skills, skill_meta) = snapshot_skills_from_baseline(sheet, baseline_slot_uids);
    let memory_meta = snapshot_memory_meta(sheet, baseline_memory_uids, baseline_memory_origins);
    let sub_icon_meta = snapshot_sub_icon_meta(sheet, baseline_sub_icon_uids);
    (
        SemanticState {
            name: sheet.name_value().map(str::to_owned),
            name_reading: sheet.name_reading_value().map(str::to_owned),
            profile,
            status,
            skills,
            personalities: sheet
                .personalities()
                .iter()
                .map(|e| e.keyword.clone())
                .collect(),
            memories: sheet.memories().iter().map(|e| e.record.clone()).collect(),
            voice: sheet.voice_state().clone(),
            voice_empty_kind: sheet.voice_empty_kind(),
            sub_icons: sheet.sub_icons().to_vec(),
            has_sub_icons_key: sheet.has_sub_icons_key(),
        },
        skill_meta,
        memory_meta,
        sub_icon_meta,
    )
}

struct RebuiltDraft {
    draft: CharacterSheetDraft,
    skill_meta: Vec<SkillHistoryMeta>,
    memory_meta: Vec<MemoryHistoryMeta>,
    sub_icon_meta: Vec<SubIconHistoryMeta>,
}

fn rebuild_draft(
    baseline: &CharacterSheet,
    baseline_sha: Sha256Digest,
    baseline_slot_uids: &[u64],
    baseline_memory_origins: &[u64],
    baseline_sub_icon_uids: &[u64],
    snapshot: &EditSnapshot,
) -> Result<RebuiltDraft, AppError> {
    if snapshot.baseline_sha == baseline_sha {
        return Ok(RebuiltDraft {
            draft: snapshot.draft.clone(),
            skill_meta: snapshot.skill_meta.clone(),
            memory_meta: snapshot.memory_meta.clone(),
            sub_icon_meta: snapshot.sub_icon_meta.clone(),
        });
    }
    let mut draft = CharacterSheetDraft::new();
    if let Some(name) = &snapshot.semantic.name
        && baseline.name_value() != Some(name.as_str())
    {
        draft.set_name(baseline, name.clone())?;
    }
    if snapshot.semantic.name_reading.as_deref() != baseline.name_reading_value() {
        match &snapshot.semantic.name_reading {
            Some(val) => draft.set_name_reading(baseline, val.clone())?,
            None => draft.set_name_reading(baseline, "")?,
        }
    }
    for (&field, val) in &snapshot.semantic.profile {
        if baseline.profile_value(field) != Some(val.as_str()) {
            draft.set_profile_field(baseline, field, val.clone())?;
        }
    }
    for (&field, &rank) in &snapshot.semantic.status {
        if baseline.status_rank(field) != Some(rank) {
            draft.set_status_rank(baseline, field, rank)?;
        }
    }

    // Reconstruct skill edits & aligned `SkillHistoryMeta` against the updated baseline (AUD-69 / AUD-72 / AUD-110 / AUD-113 / AUD-114).
    let rebuilt_skill_meta = rebuild_skills_draft(
        baseline,
        &mut draft,
        &snapshot.semantic.skills,
        &snapshot.skill_meta,
        baseline_slot_uids,
    )?;

    let base_personalities: Vec<PersonalityKeywordRecord> = baseline
        .personalities()
        .iter()
        .map(|e| e.keyword.clone())
        .collect();
    if snapshot.semantic.personalities != base_personalities {
        draft.set_personalities(baseline, snapshot.semantic.personalities.clone())?;
    }

    // Reconstruct variable-length memories, voiceId, and subIcons against updated baseline (R4-G4a / AUD-135 / AUD-139-141).
    let rebuilt_memory_meta = rebuild_memories_draft(
        baseline,
        &mut draft,
        &snapshot.semantic.memories,
        &snapshot.memory_meta,
        baseline_memory_origins,
    )?;
    replay_voice_into_draft(
        baseline,
        &mut draft,
        &snapshot.semantic.voice,
        snapshot.semantic.voice_empty_kind,
    )?;
    let rebuilt_sub_icon_meta = rebuild_sub_icons_draft(
        baseline,
        &mut draft,
        snapshot.semantic.has_sub_icons_key,
        &snapshot.semantic.sub_icons,
        &snapshot.sub_icon_meta,
        baseline_sub_icon_uids,
    )?;

    Ok(RebuiltDraft {
        draft,
        skill_meta: rebuilt_skill_meta,
        memory_meta: rebuilt_memory_meta,
        sub_icon_meta: rebuilt_sub_icon_meta,
    })
}

pub(crate) fn encode_recovery_str(s: &str) -> String {
    String::from_utf8(sheet_core::encode_script_safe_json_string(s)).expect("utf-8")
}

pub(crate) fn encode_recovery_opt_str(s: Option<&str>) -> String {
    match s {
        Some(v) => encode_recovery_str(v),
        None => "null".to_owned(),
    }
}

pub(crate) fn decode_recovery_opt_str(raw: &str) -> Result<Option<String>, AppError> {
    if raw == "null" {
        Ok(None)
    } else {
        decode_recovery_json_string(raw).map(Some)
    }
}

pub(crate) fn skill_kind_to_str(kind: SkillKind) -> &'static str {
    match kind {
        SkillKind::Unknown => "Unknown",
        SkillKind::EmptySlot => "EmptySlot",
        SkillKind::Default => "Default",
        SkillKind::Original => "Original",
        SkillKind::OriginalNeedsIdRepair => "OriginalNeedsIdRepair",
    }
}

pub(crate) fn parse_skill_kind(raw: &str) -> Result<SkillKind, AppError> {
    match raw {
        "Unknown" => Ok(SkillKind::Unknown),
        "EmptySlot" => Ok(SkillKind::EmptySlot),
        "Default" => Ok(SkillKind::Default),
        "Original" => Ok(SkillKind::Original),
        "OriginalNeedsIdRepair" => Ok(SkillKind::OriginalNeedsIdRepair),
        _ => Err(AppError::Io(format!("invalid skill kind: {raw}"))),
    }
}

pub(crate) fn parse_recovery_bool(raw: &str) -> Result<bool, AppError> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(AppError::Io(format!("invalid recovery bool: {raw}"))),
    }
}

pub(crate) fn decode_recovery_json_string(raw: &str) -> Result<String, AppError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return Err(AppError::Io("invalid recovery string token".to_owned()));
    }
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        // AUD-86: Reject unescaped quotes and unescaped ASCII control characters.
        if ch == '"' || (ch as u32) < 0x20 {
            return Err(AppError::Io(
                "unescaped quote or control character in recovery string".to_owned(),
            ));
        }
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\x08'),
            Some('f') => out.push('\x0c'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                // AUD-86: Require exactly 4 ASCII hex digits (reject short \u escapes).
                if hex.len() != 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(AppError::Io(
                        "short or malformed recovery unicode escape".to_owned(),
                    ));
                }
                let code = u32::from_str_radix(&hex, 16)
                    .map_err(|_| AppError::Io("invalid recovery unicode escape".to_owned()))?;
                let c = char::from_u32(code)
                    .ok_or_else(|| AppError::Io("invalid recovery unicode scalar".to_owned()))?;
                out.push(c);
            }
            _ => return Err(AppError::Io("invalid recovery escape sequence".to_owned())),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::diagnostics_match_expected;
    use sheet_core::load_character_sheet;

    fn sample_html(name_html: &str) -> Vec<u8> {
        format!(
            "<!DOCTYPE html><html lang=\"ja\"><body>\
             <h1 id=\"name-value\">{name_html}</h1>\
             <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\
             <section id=\"detail\">\
             <div class=\"tab-content\" data-tab-key=\"Basic Settings\">A</div>\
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
             \"name\":\"テスト\",\"profile\":{{\"basicSettings\":\"A\",\"appearance\":\"A\",\"personality\":\"P\",\"speechStyle\":\"S\",\"background\":\"B\",\"talentsAndRole\":\"T\",\"otherFeatures\":\"O\"}},\
             \"status\":{{\"strength\":\"E\",\"endurance\":\"E\",\"intelligence\":\"E\",\"mentalStrength\":\"E\",\"agility\":\"E\",\"luck\":\"E\",\"charm\":\"E\"}},\
             \"icon\":{{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},\
             \"skills\":[],\"personalities\":[],\"memories\":[]}}}}</script></body></html>"
        )
        .into_bytes()
    }

    #[test]
    fn aud_59_diagnostics_match_expected_detects_section_divergence() {
        let baseline = load_character_sheet(sample_html("テスト")).unwrap();
        let diverged = load_character_sheet(sample_html("改変された名前")).unwrap();
        assert!(diagnostics_match_expected(
            baseline.diagnostic_baseline(),
            baseline.diagnostic_baseline()
        ));
        assert!(!diagnostics_match_expected(
            baseline.diagnostic_baseline(),
            diverged.diagnostic_baseline()
        ));
    }
}
