// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G2 shared sheet workspace for Tab 1 (Basic Info + Accordion + Profile Compare) and
//! Tab 2 (Status), shared across the main window and non-modal comparison window (ADR 0016).

#![allow(
    dead_code,
    reason = "File-open/save dialogs connect in R4-G5; G2 workspace API is exercised by G2 tests and CompareWindow"
)]

use std::path::Path;

use sheet_app::{
    AppError, MemoryHistorySlotSummary, ProcessSaveGate, RecoveredCheckpoint, RecoveryStore,
    RemovedSubIconBackup, SaveDestination, SaveFailure, SaveOps, SaveOutcome, Session,
    SessionGeneration, SkillHistorySlotSummary, SkillSnapshot, SubIconHistorySlotSummary,
};
use sheet_core::{
    DefaultSkillRecord, MemoryPreservationReport, MemoryRecord, PersonalityKeywordRecord,
    ProfileField, SectionName, StatusField, StatusRank, SubIconInfo, VoiceEmptyKind, VoiceState,
};

/// Display mode of the profile comparison view (R2 §4.5: starts `Hidden`, `Ctrl+Shift+P` toggles
/// `InlineThreePane`, and the user can detach into a non-modal `DetachedWindow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileCompareMode {
    Hidden,
    InlineThreePane,
    DetachedWindow,
}

/// Result of pressing Enter/Esc while checking the IME composition guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeKeyGuard {
    DeferToIme,
    AllowUiAction,
}

/// Inline error notice paired with the section that needs user attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorErrorNotice {
    pub section: SectionName,
    pub message: String,
}

/// Target field locked when IME composition starts so a mid-composition field switch can never
/// redirect the committed text into another field (AUD-93).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeEditTarget {
    Name,
    NameReading,
    Profile(ProfileField),
    PersonalitySearch,
    SkillName(usize),
    SkillDescription(usize),
    SkillCatalogSearch,
    SkillReplaceName(usize),
    SkillReplaceDescription(usize),
    MemoryTitle(u64),
    MemorySummary(u64),
    MemoryLocation(u64),
    MemoryIntent(u64),
    MemoryOutcome(u64),
    MemoryTagInput(u64),
    VoiceSearch,
    SubIconLabel(u64),
}

/// Identifies which input control across `MainWindow` or `CompareWindow` owns an active IME lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeCompositionSource {
    MainName,
    MainNameReading,
    MainProfile,
    MainCompare,
    MainPersonalitySearch,
    MainSkillName,
    MainSkillDescription,
    MainSkillCatalogSearch,
    MainSkillReplaceName,
    MainSkillReplaceDescription,
    MainMemoryTitle,
    MainMemorySummary,
    MainMemoryLocation,
    MainMemoryIntent,
    MainMemoryOutcome,
    MainMemoryTagInput,
    MainVoiceSearch,
    MainSubIconLabel,
    DetachedLeft,
    DetachedRight,
    ModelDirect,
}

/// Decision returned when evaluating a main-window close or app-quit request (AUD-95).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseRequestDecision {
    /// Safe to close immediately (not composing IME, and either clean or discard explicitly confirmed).
    AllowClose,
    /// Blocked because IME composition is active (in MainWindow or CompareWindow).
    /// Never implicitly commits or discards uncommitted preedit.
    BlockImeComposing,
    /// Blocked pending explicit user confirmation because unsaved edits exist (Discard vs Cancel).
    ConfirmUnsavedDiscard,
    /// Ignored duplicate/re-entrant close request while a confirmation prompt is already open.
    IgnoreDuplicateInFlight,
}

/// Re-entrancy-safe close guard state for `MainWindow` (AUD-95).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MainCloseGuardState {
    confirm_in_flight: bool,
    discard_confirmed: bool,
}

impl MainCloseGuardState {
    pub const fn new() -> Self {
        Self {
            confirm_in_flight: false,
            discard_confirmed: false,
        }
    }

    pub const fn is_confirm_in_flight(&self) -> bool {
        self.confirm_in_flight
    }

    /// Evaluates whether a close or quit request may proceed.
    /// IME composition always takes precedence over unsaved-discard prompts and confirmed flags.
    pub const fn evaluate(&self, is_ime_composing: bool, is_dirty: bool) -> CloseRequestDecision {
        if is_ime_composing {
            return CloseRequestDecision::BlockImeComposing;
        }
        if self.discard_confirmed {
            return CloseRequestDecision::AllowClose;
        }
        if self.confirm_in_flight {
            return CloseRequestDecision::IgnoreDuplicateInFlight;
        }
        if is_dirty {
            return CloseRequestDecision::ConfirmUnsavedDiscard;
        }
        CloseRequestDecision::AllowClose
    }

    /// Marks an unsaved-discard confirmation prompt as in flight to prevent re-entrant prompts.
    pub fn begin_unsaved_confirm(&mut self) -> bool {
        if self.confirm_in_flight {
            return false;
        }
        self.confirm_in_flight = true;
        true
    }

    /// Resolves an in-flight unsaved-discard prompt. If IME composition started before confirmation
    /// returned, closing remains blocked and `discard_confirmed` stays `false`.
    pub fn resolve_unsaved_confirm(&mut self, discard: bool, is_ime_composing: bool) -> bool {
        self.confirm_in_flight = false;
        if discard && !is_ime_composing {
            self.discard_confirmed = true;
            true
        } else {
            self.discard_confirmed = false;
            false
        }
    }

    /// Resets transient confirmation flags (e.g., when attaching a new sheet workspace).
    pub fn reset(&mut self) {
        self.confirm_in_flight = false;
        self.discard_confirmed = false;
    }
}

/// Single-source-of-truth workspace for one open character sheet, shared by both `MainWindow`
/// and any detached non-modal `CompareWindow` (ADR 0016).
pub struct SheetWorkspace {
    session: Session,
    expanded_profile: ProfileField,
    compare_mode: ProfileCompareMode,
    compare_field: ProfileField,
    next_compare_token: u64,
    opening_detached: bool,
    detached_window_token: Option<u64>,
    ime_composing: bool,
    ime_preedit: String,
    active_ime_lock: Option<(ImeCompositionSource, ImeEditTarget)>,
    last_error: Option<EditorErrorNotice>,
}

impl SheetWorkspace {
    pub fn open_file(
        path: impl AsRef<Path>,
        gate: ProcessSaveGate,
        ops: &dyn SaveOps,
    ) -> Result<Self, AppError> {
        let session = Session::open_file(path, gate, ops)?;
        Ok(Self::from_session(session))
    }

    pub fn open_bytes(
        display_name: impl Into<std::path::PathBuf>,
        bytes: Vec<u8>,
        gate: ProcessSaveGate,
    ) -> Result<Self, AppError> {
        let session = Session::open_bytes(display_name, bytes, gate)?;
        Ok(Self::from_session(session))
    }

    pub fn render_draft_bytes(&self) -> Result<Vec<u8>, AppError> {
        self.session.render_draft_bytes()
    }

    pub fn export_recovery_payload(&self) -> String {
        self.session.export_recovery_payload()
    }

    pub fn apply_recovery_payload(&mut self, payload: &str) -> Result<(), AppError> {
        self.session.apply_recovery_payload(payload)
    }

    pub fn from_session(session: Session) -> Self {
        Self {
            session,
            expanded_profile: ProfileField::BasicSettings,
            compare_mode: ProfileCompareMode::Hidden,
            compare_field: ProfileField::Personality,
            next_compare_token: 0,
            opening_detached: false,
            detached_window_token: None,
            ime_composing: false,
            ime_preedit: String::new(),
            active_ime_lock: None,
            last_error: None,
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    #[cfg(test)]
    pub(crate) fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    pub fn generation(&self) -> SessionGeneration {
        self.session.generation()
    }

    pub fn baseline_sha256(&self) -> sheet_app::Sha256Digest {
        self.session.verified_baseline().sha256()
    }

    pub fn dirty(&self) -> bool {
        self.session.dirty()
    }

    pub fn expanded_profile(&self) -> ProfileField {
        self.expanded_profile
    }

    /// Switches the expanded profile field. Blocked while IME composition is active (AUD-93).
    pub fn set_expanded_profile(&mut self, field: ProfileField) -> bool {
        if self.ime_composing {
            return false;
        }
        self.expanded_profile = field;
        true
    }

    pub fn compare_mode(&self) -> ProfileCompareMode {
        self.compare_mode
    }

    pub fn compare_field(&self) -> ProfileField {
        self.compare_field
    }

    /// Switches the right-pane comparison profile field. Blocked while IME composition is active (AUD-93).
    pub fn set_compare_field(&mut self, field: ProfileField) -> bool {
        if self.ime_composing {
            return false;
        }
        self.compare_field = field;
        true
    }

    pub fn last_error(&self) -> Option<&EditorErrorNotice> {
        self.last_error.as_ref()
    }

    pub fn detached_window_token(&self) -> Option<u64> {
        self.detached_window_token
    }

    pub fn is_current_detached_token(&self, token: u64) -> bool {
        self.detached_window_token == Some(token)
    }

    pub fn is_detached_open_or_opening(&self) -> bool {
        self.opening_detached || self.detached_window_token.is_some()
    }

    pub fn is_name_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Name)
    }

    pub fn is_name_reading_editable(&self) -> bool {
        self.session.is_name_reading_editable()
    }

    pub fn name_reading_readonly_reason(&self) -> Option<&str> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のため読み仮名を編集できません。");
        }
        match sheet.name_reading_state() {
            sheet_core::NameReadingState::ReadOnlyUnsupported { reason } => Some(reason.as_str()),
            _ => None,
        }
    }

    pub fn is_profile_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Profile)
    }

    pub fn is_status_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Status)
    }

    pub fn status_readonly_reason(&self) -> Option<&'static str> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のためステータスを編集できません。");
        }
        if !sheet.is_section_editable(SectionName::Status) {
            return Some("ステータス区画は構造保護のため読取専用です。");
        }
        None
    }

    pub fn is_personalities_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Personalities)
    }

    pub fn personalities_readonly_reason(&self) -> Option<&'static str> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のため性格キーワードを編集できません。");
        }
        if !sheet.is_section_editable(SectionName::Personalities) {
            return Some("性格キーワード区画は読取専用のため編集できません。");
        }
        None
    }

    pub fn personalities(&self) -> &[PersonalityKeywordRecord] {
        self.session.personalities()
    }

    pub fn is_skills_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Skills)
    }

    pub fn skills_readonly_reason(&self) -> Option<&'static str> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のためスキルを編集できません。");
        }
        if !sheet.is_section_editable(SectionName::Skills) {
            return Some("スキル区画は読取専用のため編集できません。");
        }
        None
    }

    pub fn skills(&self) -> &[SkillSnapshot] {
        self.session.skills()
    }

    pub fn total_skill_slot_count(&self) -> usize {
        self.session.total_skill_slot_count()
    }

    pub fn vacant_skill_slot_count(&self) -> usize {
        self.session.vacant_skill_slot_count()
    }

    pub fn skill_slot_uid(&self, index: usize) -> Option<u64> {
        self.session.skill_slot_uid(index)
    }

    pub fn peek_undo_skill_slot_uids(&self) -> Option<Vec<u64>> {
        self.session.peek_undo_skill_slot_uids()
    }

    pub fn peek_redo_skill_slot_uids(&self) -> Option<Vec<u64>> {
        self.session.peek_redo_skill_slot_uids()
    }

    pub fn peek_undo_skill_slot_summaries(&self) -> Option<Vec<SkillHistorySlotSummary>> {
        self.session.peek_undo_skill_slot_summaries()
    }

    pub fn peek_redo_skill_slot_summaries(&self) -> Option<Vec<SkillHistorySlotSummary>> {
        self.session.peek_redo_skill_slot_summaries()
    }

    pub fn pending_default_skill(&self, index: usize) -> Option<&DefaultSkillRecord> {
        self.session.pending_default_skill(index)
    }

    pub fn has_pending_default_skills(&self) -> bool {
        self.session.has_pending_default_skills()
    }

    pub fn memories(&self) -> &[MemoryRecord] {
        self.session.memories()
    }

    pub fn memories_section_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Memories)
    }

    pub fn memories_read_only_reason(&self) -> Option<String> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のため思い出を編集できません。".to_owned());
        }
        if !sheet.is_section_editable(SectionName::Memories) {
            return Some("思い出区画は構造保護のため読取専用です。".to_owned());
        }
        None
    }

    pub fn memory_slot_summary(&self, pos: usize) -> Option<MemoryHistorySlotSummary> {
        self.session.memory_slot_summary(pos)
    }

    pub fn memory_slot_summaries(&self) -> Vec<MemoryHistorySlotSummary> {
        self.session.memory_slot_summaries()
    }

    pub fn peek_undo_memory_slot_summaries(&self) -> Option<Vec<MemoryHistorySlotSummary>> {
        self.session.peek_undo_memory_slot_summaries()
    }

    pub fn peek_redo_memory_slot_summaries(&self) -> Option<Vec<MemoryHistorySlotSummary>> {
        self.session.peek_redo_memory_slot_summaries()
    }

    pub fn memory_preservation_report(&self, pos: usize) -> Option<MemoryPreservationReport> {
        self.session.memory_preservation_report(pos)
    }

    pub fn can_remove_memory(&self, pos: usize) -> Result<(), AppError> {
        self.session.can_remove_memory(pos)
    }

    pub fn can_replace_memory_with_placeholder(&self, pos: usize) -> Result<(), AppError> {
        self.session.can_replace_memory_with_placeholder(pos)
    }

    pub fn can_move_memory(&self, from_pos: usize, to_pos: usize) -> Result<(), AppError> {
        self.session.can_move_memory(from_pos, to_pos)
    }

    pub fn voice_state(&self) -> &VoiceState {
        self.session.voice_state()
    }

    pub fn voice_empty_kind(&self) -> Option<VoiceEmptyKind> {
        self.session.voice_empty_kind()
    }

    pub fn baseline_voice_state(&self) -> &VoiceState {
        self.session.baseline_voice_state()
    }

    pub fn baseline_voice_empty_kind(&self) -> Option<VoiceEmptyKind> {
        self.session.baseline_voice_empty_kind()
    }

    pub fn voice_section_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::VoiceId)
    }

    pub fn voice_read_only_reason(&self) -> Option<String> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のためボイス設定を編集できません。".to_owned());
        }
        if !sheet.is_section_editable(SectionName::VoiceId) {
            return Some("ボイス区画は構造保護のため読取専用です。".to_owned());
        }
        None
    }

    pub fn set_voice_id(&mut self, voice_id: impl Into<String>) -> Result<(), AppError> {
        self.session.set_voice_id(voice_id)
    }

    pub fn clear_voice_id(&mut self) -> Result<(), AppError> {
        self.session.clear_voice_id()
    }

    pub fn restore_baseline_voice_id(&mut self) -> Result<(), AppError> {
        self.session.restore_baseline_voice_id()
    }

    pub fn sub_icons(&self) -> &[SubIconInfo] {
        self.session.sub_icons()
    }

    pub fn has_sub_icons_key(&self) -> bool {
        self.session.has_sub_icons_key()
    }

    pub fn sub_icons_section_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::SubIcons)
    }

    pub fn sub_icons_read_only_reason(&self) -> Option<String> {
        let sheet = self.session.verified_baseline().sheet();
        if sheet.whole_sheet_read_only() {
            return Some("シート全体が読取専用のため追加アイコンを編集できません。".to_owned());
        }
        if !sheet.is_section_editable(SectionName::SubIcons) {
            return Some("追加アイコン区画は構造保護のため読取専用です。".to_owned());
        }
        None
    }

    pub fn sub_icon_slot_summary(&self, pos: usize) -> Option<SubIconHistorySlotSummary> {
        self.session.sub_icon_slot_summary(pos)
    }

    pub fn sub_icon_slot_summaries(&self) -> Vec<SubIconHistorySlotSummary> {
        self.session.sub_icon_slot_summaries()
    }

    pub fn peek_undo_sub_icon_slot_summaries(&self) -> Option<Vec<SubIconHistorySlotSummary>> {
        self.session.peek_undo_sub_icon_slot_summaries()
    }

    pub fn peek_redo_sub_icon_slot_summaries(&self) -> Option<Vec<SubIconHistorySlotSummary>> {
        self.session.peek_redo_sub_icon_slot_summaries()
    }

    pub fn edit_sub_icon_label(
        &mut self,
        index: usize,
        label: impl Into<String>,
    ) -> Result<(), AppError> {
        self.session.edit_sub_icon_label(index, label)
    }

    pub fn reorder_sub_icons(&mut self, new_order: Vec<usize>) -> Result<(), AppError> {
        self.session.reorder_sub_icons(new_order)
    }

    pub fn remove_sub_icon_returning_backup(
        &mut self,
        index: usize,
    ) -> Result<RemovedSubIconBackup, AppError> {
        self.session.remove_sub_icon_returning_backup(index)
    }

    pub fn restore_removed_sub_icon(
        &mut self,
        backup: RemovedSubIconBackup,
    ) -> Result<usize, AppError> {
        self.session.restore_removed_sub_icon(backup)
    }

    pub fn clear_last_error(&mut self) {
        self.last_error = None;
    }

    /// Toggles inline 3-pane profile comparison (`Ctrl+Shift+P`).
    /// Never modifies `Session` or Undo/Redo history.
    /// Refuses while IME composition is active or while a detached window is still open/opening
    /// (AUD-92: window existence and `compare_mode` must stay strictly synchronized).
    pub fn toggle_inline_compare(&mut self) -> bool {
        if self.ime_composing || self.opening_detached || self.detached_window_token.is_some() {
            return false;
        }
        self.compare_mode = match self.compare_mode {
            ProfileCompareMode::Hidden => ProfileCompareMode::InlineThreePane,
            ProfileCompareMode::InlineThreePane => ProfileCompareMode::Hidden,
            ProfileCompareMode::DetachedWindow => return false,
        };
        true
    }

    /// Reserves a monotonic token before asynchronously opening a detached comparison window (AUD-92).
    /// Does NOT set `ProfileCompareMode::DetachedWindow` until [`Self::finish_open_detached_compare`]
    /// confirms window creation succeeded.
    pub fn begin_open_detached_compare(&mut self) -> Option<u64> {
        if self.ime_composing {
            self.last_error = Some(EditorErrorNotice {
                section: SectionName::Profile,
                message: "変換を確定または取り消してから比較別窓を開いてください。".to_owned(),
            });
            return None;
        }
        if self.opening_detached || self.detached_window_token.is_some() {
            return None;
        }
        self.next_compare_token += 1;
        self.opening_detached = true;
        Some(self.next_compare_token)
    }

    /// Confirms that the detached comparison window for `token` was created successfully (AUD-92).
    pub fn finish_open_detached_compare(&mut self, token: u64) -> bool {
        if !self.opening_detached || self.next_compare_token != token {
            return false;
        }
        self.opening_detached = false;
        self.detached_window_token = Some(token);
        self.compare_mode = ProfileCompareMode::DetachedWindow;
        self.last_error = None;
        true
    }

    /// Rolls back an in-flight detached window open on creation failure so `DetachedWindow` is never
    /// left behind without a live window (AUD-92).
    pub fn abort_open_detached_compare(&mut self, token: u64, reason: impl Into<String>) {
        if self.opening_detached && self.next_compare_token == token {
            self.opening_detached = false;
            self.last_error = Some(EditorErrorNotice {
                section: SectionName::Profile,
                message: format!("比較別窓を開けませんでした: {}", reason.into()),
            });
        }
    }

    /// Records closure of the detached window identified by `token`.
    /// Stale close notifications from an older window token are ignored so they cannot clear a newer
    /// window's `DetachedWindow` state (AUD-92 / AUD-94). If the closing detached window still owned
    /// an active IME lock (`DetachedLeft` / `DetachedRight`), that lock is cleared without modifying
    /// `Session` or Undo/Redo history.
    pub fn on_detached_compare_closed(&mut self, token: u64) -> bool {
        if self.detached_window_token != Some(token) {
            return false;
        }
        self.detached_window_token = None;
        if self.compare_mode == ProfileCompareMode::DetachedWindow {
            self.compare_mode = ProfileCompareMode::Hidden;
        }
        if matches!(
            self.active_ime_lock,
            Some((
                ImeCompositionSource::DetachedLeft | ImeCompositionSource::DetachedRight,
                _
            ))
        ) {
            self.active_ime_lock = None;
            self.ime_composing = false;
            self.ime_preedit.clear();
        }
        true
    }

    /// Starts an IME lock only if `token` matches the currently live detached compare window (AUD-94).
    pub fn begin_ime_for_detached_token(
        &mut self,
        token: u64,
        source: ImeCompositionSource,
        target: ImeEditTarget,
        preedit: impl Into<String>,
    ) -> bool {
        if !self.is_current_detached_token(token) {
            return false;
        }
        self.begin_ime_for_target(source, target, preedit);
        true
    }

    /// Ends an IME lock only if `token` matches the currently live detached compare window (AUD-94).
    pub fn end_ime_for_detached_token(
        &mut self,
        token: u64,
        source: ImeCompositionSource,
    ) -> Option<ImeEditTarget> {
        if !self.is_current_detached_token(token) {
            return None;
        }
        self.end_ime_for_source(source)
    }

    /// Commits a finished IME composition only if `token` matches the currently live detached compare window (AUD-94).
    pub fn commit_ime_for_detached_token(
        &mut self,
        token: u64,
        source: ImeCompositionSource,
        target: ImeEditTarget,
        committed_value: impl Into<String>,
    ) -> Result<bool, AppError> {
        if !self.is_current_detached_token(token) {
            return Ok(false);
        }
        self.commit_ime_target_edit(source, target, committed_value)?;
        Ok(true)
    }

    /// Edits a profile field only if `token` matches the currently live detached compare window (AUD-94).
    pub fn edit_profile_field_for_detached_token(
        &mut self,
        token: u64,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<bool, AppError> {
        if !self.is_current_detached_token(token) {
            return Ok(false);
        }
        self.edit_profile_field(field, new_value)?;
        Ok(true)
    }

    /// Executes Undo only if `token` matches the currently live detached compare window (AUD-94).
    pub fn undo_for_detached_token(&mut self, token: u64) -> Result<bool, AppError> {
        if !self.is_current_detached_token(token) {
            return Ok(false);
        }
        self.undo()
    }

    /// Executes Redo only if `token` matches the currently live detached compare window (AUD-94).
    pub fn redo_for_detached_token(&mut self, token: u64) -> Result<bool, AppError> {
        if !self.is_current_detached_token(token) {
            return Ok(false);
        }
        self.redo()
    }

    /// Model-level helper for synchronous unit tests: reserves and immediately finishes a detached
    /// compare window token.
    #[cfg(test)]
    pub fn open_detached_compare(&mut self) -> bool {
        let Some(token) = self.begin_open_detached_compare() else {
            return false;
        };
        self.finish_open_detached_compare(token)
    }

    /// Model-level helper for synchronous unit tests: closes the active detached compare window.
    #[cfg(test)]
    pub fn close_detached_compare(&mut self) {
        if let Some(token) = self.detached_window_token {
            self.on_detached_compare_closed(token);
        }
    }

    // --- IME composition guard (AUD-93: shared across MainWindow and CompareWindow) ---

    pub fn is_ime_composing(&self) -> bool {
        self.ime_composing
    }

    pub fn active_ime_lock(&self) -> Option<(ImeCompositionSource, ImeEditTarget)> {
        self.active_ime_lock
    }

    #[cfg(test)]
    pub fn ime_preedit(&self) -> &str {
        &self.ime_preedit
    }

    pub fn begin_ime_for_target(
        &mut self,
        source: ImeCompositionSource,
        target: ImeEditTarget,
        preedit: impl Into<String>,
    ) {
        self.ime_composing = true;
        self.ime_preedit = preedit.into();
        self.active_ime_lock = Some((source, target));
    }

    pub fn end_ime_for_source(&mut self, source: ImeCompositionSource) -> Option<ImeEditTarget> {
        match self.active_ime_lock {
            Some((owner, target)) if owner == source => {
                self.active_ime_lock = None;
                self.ime_composing = false;
                self.ime_preedit.clear();
                Some(target)
            }
            _ => None,
        }
    }

    /// Commits a finished IME composition to the exact `target` locked when composition began,
    /// ensuring a single edit entry and preventing redirection to another field (AUD-93).
    pub fn commit_ime_target_edit(
        &mut self,
        source: ImeCompositionSource,
        target: ImeEditTarget,
        committed_value: impl Into<String>,
    ) -> Result<(), AppError> {
        let locked = self.end_ime_for_source(source).unwrap_or(target);
        match locked {
            ImeEditTarget::Name => self.edit_name(committed_value),
            ImeEditTarget::NameReading => self.edit_name_reading(committed_value),
            ImeEditTarget::Profile(field) => self.edit_profile_field(field, committed_value),
            ImeEditTarget::PersonalitySearch
            | ImeEditTarget::SkillName(_)
            | ImeEditTarget::SkillDescription(_)
            | ImeEditTarget::SkillCatalogSearch
            | ImeEditTarget::SkillReplaceName(_)
            | ImeEditTarget::SkillReplaceDescription(_)
            | ImeEditTarget::MemoryTitle(_)
            | ImeEditTarget::MemorySummary(_)
            | ImeEditTarget::MemoryLocation(_)
            | ImeEditTarget::MemoryIntent(_)
            | ImeEditTarget::MemoryOutcome(_)
            | ImeEditTarget::MemoryTagInput(_)
            | ImeEditTarget::VoiceSearch
            | ImeEditTarget::SubIconLabel(_) => Ok(()),
        }
    }

    #[cfg(test)]
    pub fn begin_ime_composition(&mut self, preedit: impl Into<String>) {
        let field = self.expanded_profile;
        self.begin_ime_for_target(
            ImeCompositionSource::ModelDirect,
            ImeEditTarget::Profile(field),
            preedit,
        );
    }

    #[cfg(test)]
    pub fn update_ime_preedit(&mut self, preedit: impl Into<String>) {
        self.ime_composing = true;
        self.ime_preedit = preedit.into();
    }

    #[cfg(test)]
    pub fn cancel_ime_composition(&mut self) {
        self.ime_composing = false;
        self.ime_preedit.clear();
        self.active_ime_lock = None;
    }

    pub fn guard_enter_or_escape(&self) -> ImeKeyGuard {
        if self.ime_composing {
            ImeKeyGuard::DeferToIme
        } else {
            ImeKeyGuard::AllowUiAction
        }
    }

    pub fn can_close_or_switch_context(&self) -> bool {
        !self.ime_composing
    }

    /// Commits a finished IME composition into `ProfileField` without double-committing.
    #[cfg(test)]
    pub fn commit_ime_profile_edit(
        &mut self,
        field: ProfileField,
        committed_value: impl Into<String>,
    ) -> Result<(), AppError> {
        self.ime_composing = false;
        self.ime_preedit.clear();
        self.active_ime_lock = None;
        self.edit_profile_field(field, committed_value)
    }

    /// Commits a finished IME composition into `name` without double-committing.
    #[cfg(test)]
    pub fn commit_ime_name_edit(
        &mut self,
        committed_value: impl Into<String>,
    ) -> Result<(), AppError> {
        self.ime_composing = false;
        self.ime_preedit.clear();
        self.active_ime_lock = None;
        self.edit_name(committed_value)
    }

    // --- Shared Session editing commands (Tab 1 & Tab 2) ---

    /// Synchronizes view display state from `Session` without ever creating a new edit in history.
    pub fn sync_view_snapshot(&self, last_synced: &mut SessionGeneration) -> Option<ViewSyncData> {
        let current_gen = self.session.generation();
        if *last_synced == current_gen {
            return None;
        }
        *last_synced = current_gen;
        Some(ViewSyncData {
            name: self.session.name_value().unwrap_or("").to_owned(),
            name_reading: self.session.name_reading_value().unwrap_or("").to_owned(),
            expanded_profile_text: self
                .session
                .profile_value(self.expanded_profile)
                .unwrap_or("")
                .to_owned(),
            compare_profile_text: self
                .session
                .profile_value(self.compare_field)
                .unwrap_or("")
                .to_owned(),
        })
    }

    pub fn edit_name(&mut self, new_name: impl Into<String>) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_name(new_name) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Name,
                    message: format!("名前を編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_name_reading(&mut self, new_reading: impl Into<String>) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_name_reading(new_reading) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Name,
                    message: format!("読み仮名を編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_profile_field(
        &mut self,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_profile_field(field, new_value) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Profile,
                    message: format!("プロフィールを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_status_rank(
        &mut self,
        field: StatusField,
        new_rank: StatusRank,
    ) -> Result<(), AppError> {
        match self.session.edit_status_rank(field, new_rank) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Status,
                    message: format!("能力値を編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn set_personalities(
        &mut self,
        keywords: Vec<PersonalityKeywordRecord>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.set_personalities(keywords) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Personalities,
                    message: format!("性格キーワードを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_original_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        repair_id_confirmed: bool,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self
            .session
            .edit_original_skill(index, name, description, repair_id_confirmed)
        {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("スキルを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_empty_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_empty_skill(index, name, description) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("空スロットを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn add_vacant_original_skill(
        &mut self,
        slot_index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self
            .session
            .add_vacant_original_skill(slot_index, name, description)
        {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("未使用枠へスキルを追加できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn add_vacant_default_skill(
        &mut self,
        slot_index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.add_vacant_default_skill(slot_index, record) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("未使用枠へデフォルトスキルを追加できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn apply_default_skill(
        &mut self,
        index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.apply_default_skill(index, record) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("デフォルトスキルを適用できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn select_pending_default_skill(
        &mut self,
        index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.select_pending_default_skill(index, record) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("デフォルトスキルを仮適用できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_pending_default_skill(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self
            .session
            .edit_pending_default_skill(index, name, description)
        {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("仮適用スキルを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn cancel_pending_default_skill(&mut self, index: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.cancel_pending_default_skill(index) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("仮適用を取り消せません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn confirm_pending_default_skill_with_text(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self
            .session
            .confirm_pending_default_skill_with_text(index, name, description)
        {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("仮適用を確定できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn confirm_pending_default_skill(&mut self, index: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.confirm_pending_default_skill(index) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("仮適用を確定できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn replace_default_skill_with_original(
        &mut self,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        first_confirmation: bool,
        second_confirmation: bool,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.replace_default_skill_with_original(
            index,
            name,
            description,
            first_confirmation,
            second_confirmation,
        ) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("保護済みデフォルトスキルを置換できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn delete_skill(&mut self, index: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.delete_skill(index) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("スキルを削除できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn reorder_skills(&mut self, new_order: Vec<usize>) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.reorder_skills(new_order) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("スキルを並べ替えできません: {e}"),
                });
                Err(e)
            }
        }
    }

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
        if self.ime_composing {
            return Ok(());
        }
        match self
            .session
            .commit_memory_edits(pos, title, summary, location, intent, outcome, tags)
        {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("思い出を反映できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn move_memory(&mut self, from_pos: usize, to_pos: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.move_memory(from_pos, to_pos) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("思い出を移動できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn add_normal_memory_auto_id(&mut self) -> Result<Option<usize>, AppError> {
        if self.ime_composing {
            return Ok(None);
        }
        let id = self.session.generate_unique_memory_id();
        match self.session.add_normal_memory(id) {
            Ok(pos) => {
                self.last_error = None;
                Ok(Some(pos))
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("通常思い出を追加できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn fill_placeholder_memories(&mut self) -> Result<usize, AppError> {
        if self.ime_composing {
            return Ok(0);
        }
        match self.session.fill_placeholder_memories() {
            Ok(added) => {
                self.last_error = None;
                Ok(added)
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("空白保持枠を補充できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn remove_memory(&mut self, pos: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.remove_memory(pos) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("思い出を削除できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn convert_placeholder_to_normal_auto_id(&mut self, pos: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        let id = self.session.generate_unique_memory_id();
        match self.session.convert_placeholder_to_normal(pos, id) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("通常思い出へ変換できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn replace_memory_with_placeholder(&mut self, pos: usize) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.replace_memory_with_placeholder(pos) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Memories,
                    message: format!("空白保持枠へ置換できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn undo(&mut self) -> Result<bool, AppError> {
        if self.ime_composing {
            return Ok(false);
        }
        match self.session.undo() {
            Ok(changed) => {
                if changed {
                    self.last_error = None;
                }
                Ok(changed)
            }
            Err(e) => {
                let raw = e.to_string();
                let message = if raw.contains("cannot revert saved skill id/classification change")
                {
                    AUD_72_UNDO_REPAIR_GUIDANCE.to_owned()
                } else {
                    format!("元に戻せません: {e}")
                };
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message,
                });
                Err(e)
            }
        }
    }

    pub fn redo(&mut self) -> Result<bool, AppError> {
        if self.ime_composing {
            return Ok(false);
        }
        match self.session.redo() {
            Ok(changed) => {
                if changed {
                    self.last_error = None;
                }
                Ok(changed)
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Skills,
                    message: format!("やり直せません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn save_recovery_checkpoint(
        &mut self,
        store: &mut RecoveryStore,
    ) -> Result<RecoveredCheckpoint, AppError> {
        self.session.save_recovery_checkpoint(store)
    }

    pub fn apply_recovered_checkpoint(&mut self, cp: &RecoveredCheckpoint) -> Result<(), AppError> {
        self.session.apply_recovered_checkpoint(cp)
    }

    pub fn save_as(
        &mut self,
        dest: impl AsRef<Path>,
        destination: &SaveDestination,
        ops: &dyn SaveOps,
    ) -> Result<SaveOutcome, SaveFailure> {
        self.session.save_as(dest, destination, ops)
    }
}

/// User-facing guidance shown when Undo refuses to revert a saved skill ID repair (AUD-72 / ADR 0003).
pub const AUD_72_UNDO_REPAIR_GUIDANCE: &str = "保存済みのスキル ID 修復は原本整合性と ID 一意性保護のため「元に戻す」で取り消せません（ADR 0003 / AUD-72）。";

/// Read-only snapshot delivered to UI views on generation change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSyncData {
    pub name: String,
    pub name_reading: String,
    pub expanded_profile_text: String,
    pub compare_profile_text: String,
}

pub const fn profile_field_label(field: ProfileField) -> &'static str {
    match field {
        ProfileField::BasicSettings => "基本設定",
        ProfileField::Appearance => "外見",
        ProfileField::Personality => "性格",
        ProfileField::SpeechStyle => "話し方",
        ProfileField::Background => "背景",
        ProfileField::TalentsAndRole => "特技・役割",
        ProfileField::OtherFeatures => "その他",
    }
}

pub const fn status_field_label(field: StatusField) -> &'static str {
    match field {
        StatusField::Strength => "筋力",
        StatusField::Endurance => "耐久力",
        StatusField::Intelligence => "知力",
        StatusField::MentalStrength => "精神力",
        StatusField::Agility => "素早さ",
        StatusField::Luck => "運",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheet_app::{Sha256Digest, WindowsSaveOps};
    use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, load_character_sheet};
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::rc::Rc;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-r4g2-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn blank_inputs(id: &str) -> NewSheetInputs {
        NewSheetInputs {
            character_id: id.to_owned(),
            exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
        }
    }

    #[test]
    fn r4_g2_shared_session_compare_window_undo_redo_and_isolation() {
        let dir = temp_dir("shared-undo");
        let ops = WindowsSaveOps;
        let path_a = dir.join("sheet_a.html");
        let path_b = dir.join("sheet_b.html");
        let html_a =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-a"))
                .unwrap();
        let html_b =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-b"))
                .unwrap();
        fs::write(&path_a, &html_a).unwrap();
        fs::write(&path_b, &html_b).unwrap();

        // Main window and Compare window share ONE SheetWorkspace (Rc<RefCell<...>> models GPUI Entity).
        let ws_a = Rc::new(RefCell::new(
            SheetWorkspace::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap(),
        ));
        let ws_b = Rc::new(RefCell::new(
            SheetWorkspace::open_file(&path_b, ProcessSaveGate::new(), &ops).unwrap(),
        ));

        // 1. Compare mode starts Hidden; Ctrl+Shift+P toggles InlineThreePane; detach opens DetachedWindow.
        assert_eq!(ws_a.borrow().compare_mode(), ProfileCompareMode::Hidden);
        ws_a.borrow_mut().toggle_inline_compare();
        assert_eq!(
            ws_a.borrow().compare_mode(),
            ProfileCompareMode::InlineThreePane
        );
        assert!(ws_a.borrow_mut().open_detached_compare());
        assert_eq!(
            ws_a.borrow().compare_mode(),
            ProfileCompareMode::DetachedWindow
        );

        let mut main_synced_gen = ws_a.borrow().generation();
        let mut compare_synced_gen = ws_a.borrow().generation();

        // 2. Main window edits BasicSettings -> Compare window sees it & Undoes it!
        ws_a.borrow_mut()
            .edit_profile_field(ProfileField::BasicSettings, "主窓からの編集")
            .unwrap();
        let gen_after_main_edit = ws_a.borrow().generation();
        // View sync in compare window MUST NOT add any new Undo entry or advance generation.
        let synced = ws_a
            .borrow()
            .sync_view_snapshot(&mut compare_synced_gen)
            .expect("compare view receives updated snapshot");
        assert_eq!(synced.expanded_profile_text, "主窓からの編集");
        assert_eq!(ws_a.borrow().generation(), gen_after_main_edit);

        // Compare window executes Undo -> returns to baseline and clears dirty!
        assert!(ws_a.borrow_mut().undo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::BasicSettings),
            Some("")
        );
        assert!(!ws_a.borrow().dirty());

        // 3. Compare window edits Personality -> Main window Redo/Undo works across windows!
        ws_a.borrow_mut()
            .edit_profile_field(ProfileField::Personality, "比較別窓での性格編集")
            .unwrap();
        assert!(ws_a.borrow().dirty());
        let _ = ws_a.borrow().sync_view_snapshot(&mut main_synced_gen);

        // Close & reopen compare window MUST preserve Undo/Redo history and current edit!
        ws_a.borrow_mut().close_detached_compare();
        assert_eq!(ws_a.borrow().compare_mode(), ProfileCompareMode::Hidden);
        assert!(ws_a.borrow_mut().open_detached_compare());

        // Undo from main window, then Redo from main window!
        assert!(ws_a.borrow_mut().undo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("")
        );
        assert!(!ws_a.borrow().dirty());
        assert!(ws_a.borrow_mut().redo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("比較別窓での性格編集")
        );
        assert!(ws_a.borrow().dirty());

        // 4. Separate sheet B is completely isolated (zero cross-sheet propagation).
        assert!(!ws_b.borrow().dirty());
        assert_eq!(
            ws_b.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn r4_g2_profile_status_readonly_ime_and_recovery_roundtrip() {
        let dir = temp_dir("profile-status-ime-rec");
        let rec_dir = dir.join("recovery");
        let ops = WindowsSaveOps;

        let orig_path = dir.join("orig.html");
        let orig_html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-full"))
                .unwrap();
        fs::write(&orig_path, &orig_html).unwrap();
        let orig_sha = Sha256Digest::of(&orig_html);

        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();

        // 1. IME composition guard: preedit NEVER enters Session, blocks Enter/Esc/close/detach.
        let gen_before_ime = ws.generation();
        ws.begin_ime_composition("にほんごへんかんちゅう");
        assert!(ws.is_ime_composing());
        assert_eq!(ws.ime_preedit(), "にほんごへんかんちゅう");
        assert_eq!(ws.guard_enter_or_escape(), ImeKeyGuard::DeferToIme);
        assert!(!ws.can_close_or_switch_context());
        assert!(!ws.open_detached_compare());
        // Direct edit while composing is ignored until IME commits.
        ws.edit_profile_field(ProfileField::BasicSettings, "ignored-during-ime")
            .unwrap();
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen_before_ime);
        // Cancel IME leaves Session untouched.
        ws.cancel_ime_composition();
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.guard_enter_or_escape(), ImeKeyGuard::AllowUiAction);
        assert!(!ws.dirty());

        // Commit IME once -> single edit, no double-commit.
        ws.begin_ime_composition("あいう");
        ws.update_ime_preedit("愛憂");
        ws.commit_ime_name_edit("日本語テスト勇者").unwrap();
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.session().name_value(), Some("日本語テスト勇者"));
        assert!(ws.dirty());

        // 2. Edit ALL 7 profile fields (including long Japanese multiline text) and ALL 6 status fields!
        let long_jp = format!(
            "長文行1\n{}\n長文行3（改行・特殊文字 <>&\"'）",
            "あ".repeat(1200)
        );
        ws.commit_ime_profile_edit(ProfileField::BasicSettings, long_jp.clone())
            .unwrap();
        ws.edit_profile_field(ProfileField::Appearance, "白銀の髪\n蒼い瞳")
            .unwrap();
        ws.edit_profile_field(ProfileField::Personality, "冷静沈着")
            .unwrap();
        ws.edit_profile_field(ProfileField::SpeechStyle, "丁寧語")
            .unwrap();
        ws.edit_profile_field(ProfileField::Background, "古都の探索者")
            .unwrap();
        ws.edit_profile_field(ProfileField::TalentsAndRole, "解読・交渉")
            .unwrap();
        ws.edit_profile_field(ProfileField::OtherFeatures, "夜行性")
            .unwrap();

        let target_ranks = [
            (StatusField::Strength, StatusRank::S),
            (StatusField::Endurance, StatusRank::A),
            (StatusField::Intelligence, StatusRank::B),
            (StatusField::MentalStrength, StatusRank::C),
            (StatusField::Agility, StatusRank::D),
            (StatusField::Luck, StatusRank::S),
        ];
        for (field, rank) in target_ranks {
            ws.edit_status_rank(field, rank).unwrap();
        }

        // 3. Recovery checkpoint -> restart -> recover -> save_as -> reload HTML & JSON match!
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();

        let mut restarted =
            SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        restarted.apply_recovered_checkpoint(&cp).unwrap();
        assert!(restarted.dirty());
        assert_eq!(restarted.session().name_value(), Some("日本語テスト勇者"));
        assert_eq!(
            restarted
                .session()
                .profile_value(ProfileField::BasicSettings),
            Some(long_jp.as_str())
        );
        for (field, rank) in target_ranks {
            assert_eq!(restarted.session().status_rank(field), Some(rank));
        }

        let saved_path = dir.join("g2_saved.html");
        let outcome = restarted.save_as(&saved_path, &SaveDestination::New, &ops);
        assert!(
            outcome.is_ok(),
            "save recovered G2 edits failed: {outcome:?}"
        );
        assert!(!restarted.dirty());
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);

        let reloaded = load_character_sheet(fs::read(&saved_path).unwrap()).unwrap();
        assert_eq!(reloaded.name_value(), Some("日本語テスト勇者"));
        assert_eq!(
            reloaded.profile_value(ProfileField::BasicSettings),
            Some(long_jp.as_str())
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::Appearance),
            Some("白銀の髪\n蒼い瞳")
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::Personality),
            Some("冷静沈着")
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::SpeechStyle),
            Some("丁寧語")
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::Background),
            Some("古都の探索者")
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::TalentsAndRole),
            Some("解読・交渉")
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::OtherFeatures),
            Some("夜行性")
        );
        for (field, rank) in target_ranks {
            assert_eq!(reloaded.status_rank(field), Some(rank));
        }

        // 4. Read-only section protection: unsupported formatVersion -> whole sheet read-only!
        let orig_str = String::from_utf8(orig_html).unwrap();
        let ro_html = orig_str.replacen("\"1.0.0\"", "\"9.9.9\"", 1);
        assert_ne!(
            ro_html, orig_str,
            "must mutate formatVersion to unsupported 9.9.9"
        );
        let ro_path = dir.join("readonly.html");
        fs::write(&ro_path, ro_html.as_bytes()).unwrap();
        let mut ro_ws = SheetWorkspace::open_file(&ro_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(!ro_ws.is_name_editable());
        assert!(!ro_ws.is_profile_editable());
        assert!(!ro_ws.is_status_editable());
        assert!(ro_ws.edit_name("禁止").is_err());
        assert!(
            ro_ws
                .last_error()
                .is_some_and(|e| e.section == SectionName::Name)
        );
        assert!(
            ro_ws
                .edit_status_rank(StatusField::Strength, StatusRank::S)
                .is_err()
        );
        assert!(
            ro_ws
                .last_error()
                .is_some_and(|e| e.section == SectionName::Status)
        );
        assert!(!ro_ws.dirty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_92_detached_compare_token_lifecycle_and_failure_rollback() {
        let dir = temp_dir("aud92-token");
        let ops = WindowsSaveOps;
        let path = dir.join("sheet.html");
        let html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("aud92"))
                .unwrap();
        fs::write(&path, &html).unwrap();

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert!(!ws.is_detached_open_or_opening());

        // 1. Begin opening -> rapid duplicate click returns None -> creation failure rolls back!
        let tok1 = ws
            .begin_open_detached_compare()
            .expect("first open reserves token");
        assert!(ws.is_detached_open_or_opening());
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert!(
            ws.begin_open_detached_compare().is_none(),
            "rapid duplicate open must be blocked while in-flight"
        );
        assert!(
            !ws.toggle_inline_compare(),
            "inline toggle must be blocked while detached open is in-flight"
        );
        ws.abort_open_detached_compare(tok1, "simulated window creation error");
        assert!(!ws.is_detached_open_or_opening());
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert!(ws.last_error().is_some());

        // 2. Retry succeeds -> DetachedWindow active -> inline toggle refused without closing window.
        let tok2 = ws
            .begin_open_detached_compare()
            .expect("retry after rollback succeeds");
        assert!(ws.finish_open_detached_compare(tok2));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::DetachedWindow);
        assert_eq!(ws.detached_window_token(), Some(tok2));
        assert!(ws.begin_open_detached_compare().is_none());
        assert!(
            !ws.toggle_inline_compare(),
            "mode cannot flip to Hidden while detached window token is live"
        );

        // 3. Stale close notification from older token MUST NOT clear tok2!
        assert!(!ws.on_detached_compare_closed(tok1));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::DetachedWindow);
        assert_eq!(ws.detached_window_token(), Some(tok2));

        // 4. Closing tok2 transitions cleanly to Hidden and preserves Undo/Redo history.
        ws.edit_profile_field(ProfileField::Personality, "別窓中編集")
            .unwrap();
        assert!(ws.on_detached_compare_closed(tok2));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert_eq!(ws.detached_window_token(), None);
        assert!(ws.undo().unwrap());
        assert_eq!(
            ws.session().profile_value(ProfileField::Personality),
            Some("")
        );
        assert!(ws.redo().unwrap());
        assert_eq!(
            ws.session().profile_value(ProfileField::Personality),
            Some("別窓中編集")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_93_ime_target_lock_and_cancel_commit_semantics() {
        let dir = temp_dir("aud93-ime");
        let rec_dir = dir.join("rec");
        let ops = WindowsSaveOps;
        let path = dir.join("sheet.html");
        let html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("aud93"))
                .unwrap();
        fs::write(&path, &html).unwrap();

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        assert_eq!(ws.expanded_profile(), ProfileField::BasicSettings);

        // 1. Detached window starts IME on BasicSettings: blocks field switch, compare toggle,
        //    Undo/Redo, close, and never leaks preedit into Session or RecoveryStore.
        let gen0 = ws.generation();
        ws.begin_ime_for_target(
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "みかくてい",
        );
        assert!(ws.is_ime_composing());
        assert_eq!(
            ws.active_ime_lock(),
            Some((
                ImeCompositionSource::DetachedLeft,
                ImeEditTarget::Profile(ProfileField::BasicSettings),
            ))
        );
        assert!(!ws.set_expanded_profile(ProfileField::Appearance));
        assert_eq!(ws.expanded_profile(), ProfileField::BasicSettings);
        assert!(!ws.set_compare_field(ProfileField::Background));
        assert!(!ws.toggle_inline_compare());
        assert!(ws.begin_open_detached_compare().is_none());
        assert!(!ws.can_close_or_switch_context());
        assert!(!ws.undo().unwrap());
        assert!(!ws.redo().unwrap());

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();
        assert!(
            !cp.payload.contains("みかくてい"),
            "IME preedit must never leak into recovery checkpoint"
        );

        // 2. Cancel composition -> clears lock with zero history added.
        let canceled_target = ws.end_ime_for_source(ImeCompositionSource::DetachedLeft);
        assert_eq!(
            canceled_target,
            Some(ImeEditTarget::Profile(ProfileField::BasicSettings))
        );
        assert!(!ws.is_ime_composing());
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen0);

        // 3. Second composition commits ONCE to locked BasicSettings (single undo returns to baseline).
        ws.begin_ime_for_target(
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "かくてい",
        );
        ws.commit_ime_target_edit(
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "確定した基本設定",
        )
        .unwrap();
        assert!(!ws.is_ime_composing());
        assert_eq!(
            ws.session().profile_value(ProfileField::BasicSettings),
            Some("確定した基本設定")
        );
        assert_eq!(
            ws.session().profile_value(ProfileField::Appearance),
            Some("")
        );
        assert!(ws.dirty());
        assert!(ws.undo().unwrap());
        assert!(!ws.dirty());
        assert_eq!(
            ws.session().profile_value(ProfileField::BasicSettings),
            Some("")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nr_05_name_reading_ime_composition_undo_redo_and_guard() {
        let dir = temp_dir("nr05-ime");
        let rec_dir = dir.join("rec");
        let ops = WindowsSaveOps;
        let path = dir.join("sheet.html");
        let html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("nr05"))
                .unwrap();
        fs::write(&path, &html).unwrap();

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        let gen0 = ws.generation();

        // 1. IME composition on MainNameReading blocks field switch, compare, Undo/Redo, close,
        //    and never leaks preedit into RecoveryStore.
        ws.begin_ime_for_target(
            ImeCompositionSource::MainNameReading,
            ImeEditTarget::NameReading,
            "しろがねへんかんちゅう",
        );
        assert!(ws.is_ime_composing());
        assert!(!ws.set_expanded_profile(ProfileField::Appearance));
        assert!(!ws.toggle_inline_compare());
        assert!(!ws.can_close_or_switch_context());
        assert!(!ws.undo().unwrap());
        assert!(!ws.redo().unwrap());

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();
        assert!(!cp.payload.contains("しろがねへんかんちゅう"));

        // 2. Cancel adds zero history and keeps dirty == false.
        assert_eq!(
            ws.end_ime_for_source(ImeCompositionSource::MainNameReading),
            Some(ImeEditTarget::NameReading)
        );
        assert!(!ws.is_ime_composing());
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen0);

        // 3. Single commit lands on nameReading once; single Undo restores baseline & dirty == false!
        ws.begin_ime_for_target(
            ImeCompositionSource::MainNameReading,
            ImeEditTarget::NameReading,
            "しろがね",
        );
        ws.commit_ime_target_edit(
            ImeCompositionSource::MainNameReading,
            ImeEditTarget::NameReading,
            "しろがね はなこ",
        )
        .unwrap();
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.session().name_reading_value(), Some("しろがね はなこ"));
        assert_eq!(ws.session().name_value(), Some(""));
        assert!(ws.dirty());

        assert!(ws.undo().unwrap());
        assert_eq!(ws.session().name_reading_value(), None);
        assert!(!ws.dirty());
        assert!(ws.redo().unwrap());
        assert_eq!(ws.session().name_reading_value(), Some("しろがね はなこ"));
        assert!(ws.dirty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_94_compare_window_lifecycle_stale_events_and_rapid_toggle() {
        let dir = temp_dir("aud94-lifecycle");
        let ops = WindowsSaveOps;
        let path = dir.join("sheet.html");
        let html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("aud94"))
                .unwrap();
        fs::write(&path, &html).unwrap();
        let orig_sha = Sha256Digest::of(&html);

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();

        // 1. Rapid open/close cycles keep monotonic tokens and reject duplicate open.
        let tok1 = ws.begin_open_detached_compare().expect("open tok1");
        assert!(ws.begin_open_detached_compare().is_none());
        assert!(ws.finish_open_detached_compare(tok1));
        assert!(ws.is_current_detached_token(tok1));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::DetachedWindow);
        ws.edit_profile_field_for_detached_token(tok1, ProfileField::BasicSettings, "第1世代編集")
            .unwrap();
        assert!(ws.on_detached_compare_closed(tok1));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert_eq!(ws.detached_window_token(), None);

        // 2. Reopen produces a strictly newer token; edits & Undo/Redo remain intact.
        let tok2 = ws.begin_open_detached_compare().expect("reopen tok2");
        assert_ne!(tok1, tok2);
        assert!(ws.finish_open_detached_compare(tok2));
        assert!(ws.is_current_detached_token(tok2));
        assert_eq!(
            ws.session().profile_value(ProfileField::BasicSettings),
            Some("第1世代編集")
        );

        // 3. Delayed events carrying stale tok1 MUST NOT affect tok2, Session, or IME lock!
        let gen_before_stale = ws.generation();
        assert!(!ws.on_detached_compare_closed(tok1));
        assert!(ws.is_current_detached_token(tok2));
        assert_eq!(ws.compare_mode(), ProfileCompareMode::DetachedWindow);
        assert!(
            !ws.edit_profile_field_for_detached_token(
                tok1,
                ProfileField::BasicSettings,
                "古い世代の遅延書込"
            )
            .unwrap()
        );
        assert!(!ws.begin_ime_for_detached_token(
            tok1,
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "ちえん",
        ));
        assert!(!ws.is_ime_composing());
        assert!(
            !ws.commit_ime_for_detached_token(
                tok1,
                ImeCompositionSource::DetachedLeft,
                ImeEditTarget::Profile(ProfileField::BasicSettings),
                "古いIME確定",
            )
            .unwrap()
        );
        assert!(
            ws.end_ime_for_detached_token(tok1, ImeCompositionSource::DetachedLeft)
                .is_none()
        );
        assert!(!ws.undo_for_detached_token(tok1).unwrap());
        assert!(!ws.redo_for_detached_token(tok1).unwrap());
        assert_eq!(ws.generation(), gen_before_stale);
        assert_eq!(
            ws.session().profile_value(ProfileField::BasicSettings),
            Some("第1世代編集")
        );

        // 4. Unexpected close while tok2 owns a DetachedLeft IME lock clears the lock cleanly
        //    without committing preedit or mutating Session/Undo history.
        assert!(ws.begin_ime_for_detached_token(
            tok2,
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::Appearance),
            "みかくてい",
        ));
        assert!(ws.is_ime_composing());
        assert!(ws.on_detached_compare_closed(tok2));
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.active_ime_lock(), None);
        assert_eq!(ws.compare_mode(), ProfileCompareMode::Hidden);
        assert_eq!(ws.generation(), gen_before_stale);
        assert_eq!(
            ws.session().profile_value(ProfileField::Appearance),
            Some("")
        );

        // 5. Reopen tok3 and verify shared Undo/Redo & untouched original file bytes.
        let tok3 = ws.begin_open_detached_compare().expect("reopen tok3");
        assert!(ws.finish_open_detached_compare(tok3));
        assert!(ws.undo_for_detached_token(tok3).unwrap());
        assert!(!ws.dirty());
        assert!(ws.redo_for_detached_token(tok3).unwrap());
        assert!(ws.dirty());
        assert_eq!(Sha256Digest::of(&fs::read(&path).unwrap()), orig_sha);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_95_main_close_guard_ime_unsaved_and_reentrancy() {
        let dir = temp_dir("aud95-close-guard");
        let ops = WindowsSaveOps;
        let path = dir.join("sheet.html");
        let html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("aud95"))
                .unwrap();
        fs::write(&path, &html).unwrap();

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        let mut guard = MainCloseGuardState::new();

        // Clean & not composing -> AllowClose.
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::AllowClose
        );

        // 1–3. MainWindow IME composing (close button / Alt+F4 / app quit all consult guard) -> blocked!
        ws.begin_ime_for_target(
            ImeCompositionSource::MainName,
            ImeEditTarget::Name,
            "なまえ",
        );
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::BlockImeComposing
        );
        // Cancel IME -> clean -> AllowClose (zero history added).
        ws.end_ime_for_source(ImeCompositionSource::MainName);
        assert!(!ws.dirty());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::AllowClose
        );

        // 4. CompareWindow IME composing -> MainWindow close also blocked!
        let tok = ws.begin_open_detached_compare().unwrap();
        assert!(ws.finish_open_detached_compare(tok));
        assert!(ws.begin_ime_for_detached_token(
            tok,
            ImeCompositionSource::DetachedLeft,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "べつまどへんかん",
        ));
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::BlockImeComposing
        );
        assert!(!ws.can_close_or_switch_context());
        // Cancel CompareWindow IME -> clean -> AllowClose.
        ws.end_ime_for_detached_token(tok, ImeCompositionSource::DetachedLeft);
        assert!(!ws.dirty());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::AllowClose
        );

        // 5–6. Right after IME commit -> single history entry (dirty=true) -> ConfirmUnsavedDiscard.
        ws.begin_ime_for_target(
            ImeCompositionSource::MainName,
            ImeEditTarget::Name,
            "ゆうしゃ",
        );
        ws.commit_ime_target_edit(ImeCompositionSource::MainName, ImeEditTarget::Name, "勇者")
            .unwrap();
        assert!(ws.dirty());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );

        // 7. Unsaved edits + IME coexisting -> BlockImeComposing takes priority over discard prompt!
        ws.begin_ime_for_target(
            ImeCompositionSource::MainProfile,
            ImeEditTarget::Profile(ProfileField::BasicSettings),
            "ついきちゅう",
        );
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::BlockImeComposing
        );
        // Even if discard confirmation returns while composing, close remains blocked!
        assert!(guard.begin_unsaved_confirm());
        assert!(!guard.resolve_unsaved_confirm(true, ws.is_ime_composing()));
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::BlockImeComposing
        );
        ws.end_ime_for_source(ImeCompositionSource::MainProfile);
        assert!(ws.dirty());

        // 8. Rapid consecutive close requests -> IgnoreDuplicateInFlight (no recursive prompt).
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );
        assert!(guard.begin_unsaved_confirm());
        assert!(guard.is_confirm_in_flight());
        assert!(!guard.begin_unsaved_confirm());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::IgnoreDuplicateInFlight
        );
        // Cancel keeps window open and edits intact.
        assert!(!guard.resolve_unsaved_confirm(false, ws.is_ime_composing()));
        assert!(!guard.is_confirm_in_flight());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );
        // Explicit discard allows close once; reset clears flag for next workspace.
        assert!(guard.begin_unsaved_confirm());
        assert!(guard.resolve_unsaved_confirm(true, ws.is_ime_composing()));
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::AllowClose
        );
        guard.reset();
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );

        // Single Undo clears the single IME commit cleanly.
        assert!(ws.undo().unwrap());
        assert!(!ws.dirty());
        assert_eq!(
            guard.evaluate(ws.is_ime_composing(), ws.dirty()),
            CloseRequestDecision::AllowClose
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
