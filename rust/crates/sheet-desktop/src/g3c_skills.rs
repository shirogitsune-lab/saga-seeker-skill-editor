// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G3c view state model for Tab 3 (Skills editor).
//!
//! Editing semantics stay strictly in `sheet-core` and `sheet-app::Session`.
//! This module manages only UI selection, per-slot uncommitted detail buffers,
//! bundled 96-entry default-skill catalog search/filtering, scroll index tracking,
//! progressive-disclosure 2-step protected-default confirmation state, ID-repair
//! consent state, IME commit-Enter suppression, and user-facing feedback.

use std::collections::BTreeMap;

use sheet_app::SkillHistorySlotSummary;
use sheet_core::{
    CoreError, DefaultSkillCatalog, DefaultSkillRecord, SkillKind, bundled_default_skill_catalog,
};

use crate::g2_editor::SheetWorkspace;

/// Canonical skill type filters for the bundled 96-entry default skill catalog.
pub const DEFAULT_SKILL_TYPES: [&str; 3] = ["肉体", "精神", "社会"];

/// Key identifying the owner of a GUI-only uncommitted skill detail buffer (AUD-119).
///
/// Registered skills are keyed by the ephemeral session-internal `slot_uid` so reorders,
/// other-section edits, and unrelated deletions never drop or mis-route uncommitted edits.
/// Trailing vacant slots (not yet registered in `Session`) are keyed by slot index.
/// Neither key is ever serialized to HTML, JSON, or `SSSE-DRAFT-2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkillDraftKey {
    Registered(u64),
    VacantSlot(usize),
}

/// Per-slot uncommitted detail buffer held purely in the GUI so switching slots preserves
/// unsaved edits on their owning slot without leaking across slots or touching `Session`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillDetailDraft {
    pub name: String,
    pub description: String,
}

/// Visual/semantic slot category displayed in the Tab 3 master list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillSlotCategory {
    Default,
    PendingDefault,
    PendingOriginal,
    Original,
    OriginalNeedsIdRepair,
    EmptySlot,
    Unknown,
    VacantNext,
    VacantGapBlocked,
}

impl SkillSlotCategory {
    pub const fn kind_badge(self) -> &'static str {
        match self {
            Self::Default => "[デフォルト]",
            Self::PendingDefault => "[仮適用デフォルト]",
            Self::PendingOriginal => "[仮適用オリジナル]",
            Self::Original | Self::OriginalNeedsIdRepair => "[オリジナル]",
            Self::EmptySlot => "[空スロット]",
            Self::Unknown => "[形式不明]",
            Self::VacantNext | Self::VacantGapBlocked => "[未使用枠]",
        }
    }

    pub const fn protection_badge(self) -> &'static str {
        match self {
            Self::Default => "[保護中]",
            Self::PendingDefault | Self::PendingOriginal => "[仮適用中]",
            Self::Original => "[編集可]",
            Self::OriginalNeedsIdRepair => "[要ID修復]",
            Self::EmptySlot => "[追加可]",
            Self::Unknown => "[編集不可]",
            Self::VacantNext => "[順次追加]",
            Self::VacantGapBlocked => "[前の枠が未登録]",
        }
    }
}

/// Read-only view model for one row in the Tab 3 master list (`0..total_skill_slot_count()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRowSummary {
    pub slot_index: usize,
    pub id_display: String,
    pub name_display: String,
    pub type_display: String,
    pub category: SkillSlotCategory,
    pub changed: bool,
    pub has_uncommitted_draft: bool,
}

/// Choice offered in Step 1 of the saved protected-default replacement flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedReplaceMode {
    Blank,
    InheritNameAndDescription,
}

/// Immutable identity snapshot of the saved protected `Default` skill captured when entering
/// the 2-step replacement flow (AUD-125). Prevents a stale confirmation from ever applying to a
/// different skill that moved into the same slot index or changed content/kind/pending state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedReplaceTarget {
    pub slot_index: usize,
    pub slot_uid: u64,
    pub skill_id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub skill_type: Option<String>,
    pub key: Option<String>,
}

impl ProtectedReplaceTarget {
    /// Captures identity + exact semantic content if `slot_index` is currently a saved protected
    /// `Default` skill (not pending, with an ephemeral `slot_uid`).
    pub fn capture(ws: &SheetWorkspace, slot_index: usize) -> Option<Self> {
        let snap = ws.skills().get(slot_index)?;
        if snap.kind != SkillKind::Default || ws.pending_default_skill(slot_index).is_some() {
            return None;
        }
        let slot_uid = ws.skill_slot_uid(slot_index)?;
        Some(Self {
            slot_index,
            slot_uid,
            skill_id: snap.id.clone(),
            name: snap.name.clone(),
            description: snap.description.clone(),
            skill_type: snap.skill_type.clone(),
            key: snap.key.clone(),
        })
    }

    /// Returns `true` iff `self.slot_index` still holds the exact same saved protected `Default`
    /// skill (same `slot_uid`, non-pending `Default`, and identical 5 canonical fields).
    pub fn matches_current(&self, ws: &SheetWorkspace) -> bool {
        let Some(snap) = ws.skills().get(self.slot_index) else {
            return false;
        };
        ws.skill_slot_uid(self.slot_index) == Some(self.slot_uid)
            && snap.kind == SkillKind::Default
            && ws.pending_default_skill(self.slot_index).is_none()
            && snap.id == self.skill_id
            && snap.name == self.name
            && snap.description == self.description
            && snap.skill_type == self.skill_type
            && snap.key == self.key
    }
}

/// Explicit 2-step confirmation state machine for replacing a saved protected `Default` skill.
/// Unpersisted pending catalog selections never use this flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProtectedReplaceFlow {
    #[default]
    Idle,
    Step1ChooseMode {
        target: ProtectedReplaceTarget,
    },
    Step2FinalConfirm {
        target: ProtectedReplaceTarget,
        mode: ProtectedReplaceMode,
        initial_name: String,
        initial_description: String,
        draft_name: String,
        draft_description: String,
        first_confirmed: bool,
        confirmation_invalidated: bool,
        invalidation_reason: Option<String>,
    },
}

/// Explicit consent state for repairing an `OriginalNeedsIdRepair` skill's ID on edit (AUD-122).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum IdRepairConsentFlow {
    #[default]
    Idle,
    AwaitingConsent {
        slot_index: usize,
        slot_uid: u64,
        draft_name: String,
        draft_description: String,
        reason: String,
    },
}

/// Pure UI state model for Tab 3 (Skills), kept independent of GPUI window handles.
pub struct SkillTabState {
    catalog: DefaultSkillCatalog,
    selected_slot: Option<usize>,
    uncommitted_drafts: BTreeMap<SkillDraftKey, SkillDetailDraft>,
    catalog_open: bool,
    catalog_query: String,
    catalog_type_filter: Option<&'static str>,
    selected_catalog_id: Option<String>,
    ime_commit_enter_guard: bool,
    advanced_replace_open: bool,
    protected_replace: ProtectedReplaceFlow,
    id_repair_consent: IdRepairConsentFlow,
    last_feedback: Option<(String, bool)>,
}

impl SkillTabState {
    pub fn new() -> Result<Self, CoreError> {
        let catalog = bundled_default_skill_catalog()?;
        Ok(Self {
            catalog,
            selected_slot: None,
            uncommitted_drafts: BTreeMap::new(),
            catalog_open: false,
            catalog_query: String::new(),
            catalog_type_filter: None,
            selected_catalog_id: None,
            ime_commit_enter_guard: false,
            advanced_replace_open: false,
            protected_replace: ProtectedReplaceFlow::Idle,
            id_repair_consent: IdRepairConsentFlow::Idle,
            last_feedback: None,
        })
    }

    pub fn reset_view_state(&mut self) {
        self.selected_slot = None;
        self.uncommitted_drafts.clear();
        self.catalog_open = false;
        self.catalog_query.clear();
        self.catalog_type_filter = None;
        self.selected_catalog_id = None;
        self.ime_commit_enter_guard = false;
        self.advanced_replace_open = false;
        self.protected_replace = ProtectedReplaceFlow::Idle;
        self.id_repair_consent = IdRepairConsentFlow::Idle;
        self.last_feedback = None;
    }

    pub fn catalog(&self) -> &DefaultSkillCatalog {
        &self.catalog
    }

    pub const fn selected_slot(&self) -> Option<usize> {
        self.selected_slot
    }

    pub const fn is_catalog_open(&self) -> bool {
        self.catalog_open
    }

    pub fn catalog_query(&self) -> &str {
        &self.catalog_query
    }

    pub const fn catalog_type_filter(&self) -> Option<&'static str> {
        self.catalog_type_filter
    }

    pub fn selected_catalog_id(&self) -> Option<&str> {
        self.selected_catalog_id.as_deref()
    }

    pub const fn advanced_replace_open(&self) -> bool {
        self.advanced_replace_open
    }

    pub fn protected_replace(&self) -> &ProtectedReplaceFlow {
        &self.protected_replace
    }

    pub fn id_repair_consent(&self) -> &IdRepairConsentFlow {
        &self.id_repair_consent
    }

    pub fn last_feedback(&self) -> Option<(&str, bool)> {
        self.last_feedback
            .as_ref()
            .map(|(msg, is_err)| (msg.as_str(), *is_err))
    }

    pub fn draft_key_for_slot(ws: &SheetWorkspace, slot_index: usize) -> Option<SkillDraftKey> {
        if slot_index >= ws.total_skill_slot_count() {
            return None;
        }
        if let Some(uid) = ws.skill_slot_uid(slot_index) {
            Some(SkillDraftKey::Registered(uid))
        } else {
            Some(SkillDraftKey::VacantSlot(slot_index))
        }
    }

    pub fn uncommitted_draft(
        &self,
        ws: &SheetWorkspace,
        slot_index: usize,
    ) -> Option<&SkillDetailDraft> {
        let key = Self::draft_key_for_slot(ws, slot_index)?;
        self.uncommitted_drafts.get(&key)
    }

    pub fn uncommitted_draft_count(&self) -> usize {
        self.uncommitted_drafts.len()
    }

    pub fn has_uncommitted_drafts(&self) -> bool {
        !self.uncommitted_drafts.is_empty()
    }

    pub fn has_in_progress_confirmation(&self) -> bool {
        !matches!(self.id_repair_consent, IdRepairConsentFlow::Idle)
            || !matches!(self.protected_replace, ProtectedReplaceFlow::Idle)
    }

    pub fn has_active_protected_replace_step2(&self) -> bool {
        matches!(
            self.protected_replace,
            ProtectedReplaceFlow::Step2FinalConfirm { .. }
        )
    }

    pub fn protected_replace_draft(&self) -> Option<(&str, &str)> {
        match &self.protected_replace {
            ProtectedReplaceFlow::Step2FinalConfirm {
                draft_name,
                draft_description,
                ..
            } => Some((draft_name.as_str(), draft_description.as_str())),
            _ => None,
        }
    }

    fn hold_if_protected_replace_step2(&mut self, action_label: &str) -> Result<(), String> {
        if self.has_active_protected_replace_step2() {
            return Err(self.set_err(format!(
                "保護済みデフォルト置換（2 段階目入力中）のため{action_label}を保留しました。先に確定または「キャンセル」してください。"
            )));
        }
        Ok(())
    }

    /// Returns `true` when GUI-only Tab 3 state (uncommitted detail buffers or an in-progress
    /// confirmation/replacement dialog) would be lost on window close, sheet switch, or export
    /// (AUD-120). Strictly distinct from `Session::dirty()`.
    pub fn has_gui_uncommitted_changes(&self) -> bool {
        self.has_uncommitted_drafts() || self.has_in_progress_confirmation()
    }

    pub fn gui_uncommitted_summary(&self) -> Option<String> {
        if !self.has_gui_uncommitted_changes() {
            return None;
        }
        let mut parts: Vec<String> = Vec::new();
        if !self.uncommitted_drafts.is_empty() {
            parts.push(format!(
                "スキル未反映入力 {} 件",
                self.uncommitted_drafts.len()
            ));
        }
        if matches!(
            self.id_repair_consent,
            IdRepairConsentFlow::AwaitingConsent { .. }
        ) {
            parts.push("ID 修復同意確認中".to_owned());
        }
        if matches!(
            self.protected_replace,
            ProtectedReplaceFlow::Step1ChooseMode { .. }
                | ProtectedReplaceFlow::Step2FinalConfirm { .. }
        ) {
            parts.push("保護済みデフォルト置換確認中".to_owned());
        }
        Some(parts.join("・"))
    }

    /// Explicitly discards the uncommitted draft of ONLY the currently selected slot (AUD-119).
    pub fn discard_selected_uncommitted_draft(&mut self, ws: &SheetWorkspace) -> bool {
        let Some(slot_index) = self.selected_slot else {
            return false;
        };
        let Some(key) = Self::draft_key_for_slot(ws, slot_index) else {
            return false;
        };
        let removed = self.uncommitted_drafts.remove(&key).is_some();
        if matches!(
            &self.id_repair_consent,
            IdRepairConsentFlow::AwaitingConsent {
                slot_index: ci,
                ..
            } if *ci == slot_index
        ) {
            self.id_repair_consent = IdRepairConsentFlow::Idle;
        }
        if removed {
            self.set_ok(format!(
                "枠 {} の未反映入力を破棄しました。",
                slot_index + 1
            ));
        }
        removed
    }

    /// Explicitly discards all GUI-only uncommitted drafts and transient confirmations (e.g., only
    /// after explicit user discard confirmation on close).
    pub fn discard_all_uncommitted_drafts(&mut self) {
        self.uncommitted_drafts.clear();
        self.clear_transient_confirmations();
    }

    fn current_slot_summary_for_uid(
        ws: &SheetWorkspace,
        uid: u64,
    ) -> Option<SkillHistorySlotSummary> {
        (0..ws.skills().len()).find_map(|i| {
            if ws.skill_slot_uid(i) == Some(uid) {
                Some(SkillHistorySlotSummary {
                    slot_uid: uid,
                    kind: ws.skills()[i].kind,
                    is_pending: ws.pending_default_skill(i).is_some(),
                })
            } else {
                None
            }
        })
    }

    fn hold_if_slot_has_uncommitted_draft(
        &mut self,
        ws: &SheetWorkspace,
        slot_index: usize,
        action_label: &str,
    ) -> Result<(), String> {
        if self.uncommitted_draft(ws, slot_index).is_some() {
            return Err(self.set_err(format!(
                "枠 {} には未反映入力があるため{action_label}を保留しました。先に反映または「未反映を破棄」してください。",
                slot_index + 1
            )));
        }
        Ok(())
    }

    /// Guards Undo so uncommitted drafts whose owning skill would disappear, change kind/pending
    /// state, become non-editable, collide with a vacant draft, or conflict with an active Step 2
    /// protected-replace draft are never silently dropped or mis-routed
    /// (AUD-119 / AUD-125 / AUD-126 / AUD-128).
    pub fn guard_undo_for_uncommitted(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        self.hold_if_protected_replace_step2("「元に戻す」")?;
        let Some(target_summaries) = ws.peek_undo_skill_slot_summaries() else {
            return Ok(());
        };
        self.check_uncommitted_against_target_summaries(ws, &target_summaries, "元に戻す")
    }

    /// Guards Redo so uncommitted drafts whose owning skill would disappear, change kind/pending
    /// state, become non-editable, collide with a vacant draft, or conflict with an active Step 2
    /// protected-replace draft are never silently dropped or mis-routed
    /// (AUD-119 / AUD-125 / AUD-126 / AUD-128).
    pub fn guard_redo_for_uncommitted(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        self.hold_if_protected_replace_step2("「やり直す」")?;
        let Some(target_summaries) = ws.peek_redo_skill_slot_summaries() else {
            return Ok(());
        };
        self.check_uncommitted_against_target_summaries(ws, &target_summaries, "やり直す")
    }

    fn check_uncommitted_against_target_summaries(
        &mut self,
        ws: &SheetWorkspace,
        target_summaries: &[SkillHistorySlotSummary],
        action_label: &str,
    ) -> Result<(), String> {
        for key in self.uncommitted_drafts.keys() {
            match *key {
                SkillDraftKey::Registered(uid) => {
                    let Some(target_slot) = target_summaries.iter().find(|s| s.slot_uid == uid)
                    else {
                        return Err(self.set_err(format!(
                            "未反映入力のあるスキルが「{action_label}」で消失するため保留しました。先に反映または「未反映を破棄」してください。"
                        )));
                    };
                    if !target_slot.is_detail_editable() {
                        return Err(self.set_err(format!(
                            "未反映入力のあるスキルが「{action_label}」で編集不可の種別へ変化するため保留しました。先に反映または「未反映を破棄」してください。"
                        )));
                    }
                    if let Some(cur_slot) = Self::current_slot_summary_for_uid(ws, uid)
                        && (cur_slot.kind != target_slot.kind
                            || cur_slot.is_pending != target_slot.is_pending)
                    {
                        return Err(self.set_err(format!(
                            "未反映入力のあるスキルの種別または仮適用状態が「{action_label}」で変化するため保留しました。先に反映または「未反映を破棄」してください。"
                        )));
                    }
                }
                SkillDraftKey::VacantSlot(idx) => {
                    if idx < target_summaries.len() {
                        return Err(self.set_err(format!(
                            "未使用枠 {} の未反映入力が「{action_label}」後の登録枠と競合するため保留しました。先に反映または「未反映を破棄」してください。",
                            idx + 1
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn mark_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = true;
    }

    pub fn clear_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = false;
    }

    /// Returns `true` once if the preceding `InputEvent::Change` came from committing an IME
    /// composition, preventing the IME-confirm `Enter` from simultaneously applying a catalog item.
    pub fn consume_ime_commit_enter_guard(&mut self) -> bool {
        if self.ime_commit_enter_guard {
            self.ime_commit_enter_guard = false;
            true
        } else {
            false
        }
    }

    fn set_ok(&mut self, msg: impl Into<String>) {
        self.last_feedback = Some((msg.into(), false));
    }

    fn set_err(&mut self, msg: impl Into<String>) -> String {
        let s = msg.into();
        self.last_feedback = Some((s.clone(), true));
        s
    }

    fn clear_transient_confirmations(&mut self) {
        self.advanced_replace_open = false;
        self.protected_replace = ProtectedReplaceFlow::Idle;
        self.id_repair_consent = IdRepairConsentFlow::Idle;
    }

    /// Clears transient confirmations EXCEPT an active Step 2 protected-replace draft (AUD-126).
    fn clear_step1_and_id_repair_confirmations(&mut self) {
        self.id_repair_consent = IdRepairConsentFlow::Idle;
        if !self.has_active_protected_replace_step2() {
            self.advanced_replace_open = false;
            self.protected_replace = ProtectedReplaceFlow::Idle;
        }
    }

    /// Builds the read-only master list rows using slot position only (never ID or name).
    pub fn row_summaries(&self, ws: &SheetWorkspace) -> Vec<SkillRowSummary> {
        let total = ws.total_skill_slot_count();
        let skills = ws.skills();
        let baseline = ws.session().verified_baseline().sheet();
        let base_skills = baseline.skills();
        let draft = ws.session().draft();

        let mut rows = Vec::with_capacity(total);
        for slot_index in 0..total {
            let has_uncommitted_draft = self.uncommitted_draft(ws, slot_index).is_some();
            if let Some(snap) = skills.get(slot_index) {
                let pending = ws.pending_default_skill(slot_index);
                let category = match (pending, snap.kind) {
                    (Some(_), SkillKind::Default) => SkillSlotCategory::PendingDefault,
                    (Some(_), _) => SkillSlotCategory::PendingOriginal,
                    (None, SkillKind::Default) => SkillSlotCategory::Default,
                    (None, SkillKind::Original) => SkillSlotCategory::Original,
                    (None, SkillKind::OriginalNeedsIdRepair) => {
                        SkillSlotCategory::OriginalNeedsIdRepair
                    }
                    (None, SkillKind::EmptySlot) => SkillSlotCategory::EmptySlot,
                    (None, SkillKind::Unknown) => SkillSlotCategory::Unknown,
                };
                let changed = if pending.is_some() {
                    true
                } else {
                    match draft.skill_source_index(baseline, slot_index) {
                        None => true,
                        Some(src) => {
                            src != slot_index
                                || base_skills.get(src).is_none_or(|b| {
                                    b.id != snap.id
                                        || b.classification.kind != snap.kind
                                        || b.name != snap.name
                                        || b.description != snap.description
                                        || b.skill_type != snap.skill_type
                                        || b.key != snap.key
                                })
                        }
                    }
                };
                let name_display = match snap.kind {
                    SkillKind::EmptySlot => "（空スロット）".to_owned(),
                    _ => snap
                        .name
                        .as_deref()
                        .filter(|n| !n.is_empty())
                        .unwrap_or("（名前なし）")
                        .to_owned(),
                };
                let id_display = snap
                    .id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("（空ID）")
                    .to_owned();
                let type_display = snap
                    .skill_type
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("—")
                    .to_owned();
                rows.push(SkillRowSummary {
                    slot_index,
                    id_display,
                    name_display,
                    type_display,
                    category,
                    changed,
                    has_uncommitted_draft,
                });
            } else {
                let category = if slot_index == skills.len() {
                    SkillSlotCategory::VacantNext
                } else {
                    SkillSlotCategory::VacantGapBlocked
                };
                rows.push(SkillRowSummary {
                    slot_index,
                    id_display: "—".to_owned(),
                    name_display: if category == SkillSlotCategory::VacantNext {
                        "（未使用枠・追加可）".to_owned()
                    } else {
                        "（未使用枠・前の枠が未登録）".to_owned()
                    },
                    type_display: "—".to_owned(),
                    category,
                    changed: false,
                    has_uncommitted_draft,
                });
            }
        }
        rows
    }

    pub fn row_summary(&self, ws: &SheetWorkspace, slot_index: usize) -> Option<SkillRowSummary> {
        self.row_summaries(ws).into_iter().nth(slot_index)
    }

    /// Returns the effective `(name, description)` displayed in the right-hand detail editor
    /// for `slot_index` (uncommitted buffer if present and slot is structurally editable,
    /// otherwise current `Session` value). Registered structurally read-only slots (e.g., saved
    /// `Default` / `Unknown`) always return their real `Session` text so display never diverges
    /// from the underlying sheet (AUD-123 / AUD-128).
    pub fn detail_values(&self, ws: &SheetWorkspace, slot_index: usize) -> (String, String) {
        let is_registered = ws.skills().get(slot_index).is_some();
        if (!is_registered || self.can_mount_detail_inputs(ws, slot_index))
            && let Some(d) = self.uncommitted_draft(ws, slot_index)
        {
            return (d.name.clone(), d.description.clone());
        }
        if let Some(snap) = ws.skills().get(slot_index) {
            if snap.kind == SkillKind::EmptySlot {
                (String::new(), String::new())
            } else {
                (
                    snap.name.clone().unwrap_or_default(),
                    snap.description.clone().unwrap_or_default(),
                )
            }
        } else {
            (String::new(), String::new())
        }
    }

    /// Explains why `slot_index` is **structurally** read-only independent of transient IME state.
    /// The view mounts `Input`/`Textarea` whenever this returns `None`, so IME composition never
    /// unmounts the focused input widget during re-render (AUD-123).
    pub fn detail_structural_readonly_reason(
        &self,
        ws: &SheetWorkspace,
        slot_index: usize,
    ) -> Option<&'static str> {
        if let Some(reason) = ws.skills_readonly_reason() {
            return Some(reason);
        }
        if let Some(snap) = ws.skills().get(slot_index) {
            if ws.pending_default_skill(slot_index).is_some() {
                return None;
            }
            match snap.kind {
                SkillKind::Default => Some(
                    "保護済みのデフォルトスキルです。直接編集できません。変更する場合は下の「高度な操作」から 2 段階確認でオリジナルへ置換してください。",
                ),
                SkillKind::Unknown => {
                    Some("形式不明（Unknown）のスキルのため安全のため読取専用です。")
                }
                SkillKind::Original | SkillKind::OriginalNeedsIdRepair | SkillKind::EmptySlot => {
                    None
                }
            }
        } else if slot_index == ws.skills().len() {
            None
        } else {
            Some("途中に未登録の未使用枠が残るため、先に手前の未使用枠を追加してください。")
        }
    }

    /// Explains why the currently selected slot cannot be applied right now (structural reason OR
    /// active IME composition).
    pub fn detail_readonly_reason(
        &self,
        ws: &SheetWorkspace,
        slot_index: usize,
    ) -> Option<&'static str> {
        if let Some(reason) = self.detail_structural_readonly_reason(ws, slot_index) {
            return Some(reason);
        }
        if ws.is_ime_composing() {
            return Some("日本語 IME 変換中のため変更を反映できません。");
        }
        None
    }

    /// Returns `true` when the detail `Input`/`Textarea` widgets MUST be mounted (independent of
    /// transient IME composition, AUD-123).
    pub fn can_mount_detail_inputs(&self, ws: &SheetWorkspace, slot_index: usize) -> bool {
        self.detail_structural_readonly_reason(ws, slot_index)
            .is_none()
    }

    /// Returns `true` when applying detail changes is currently allowed (structural AND not IME).
    pub fn can_edit_detail(&self, ws: &SheetWorkspace, slot_index: usize) -> bool {
        self.detail_readonly_reason(ws, slot_index).is_none()
    }

    /// Returns `true` when the 96-entry default catalog search can target `slot_index`.
    pub fn can_open_catalog_for(&self, ws: &SheetWorkspace, slot_index: usize) -> bool {
        if ws.skills_readonly_reason().is_some() || ws.is_ime_composing() {
            return false;
        }
        if let Some(snap) = ws.skills().get(slot_index) {
            snap.kind != SkillKind::Unknown
        } else {
            slot_index == ws.skills().len()
        }
    }

    /// Selects a slot by position. Blocked while IME composition is active so preedit text
    /// cannot leak onto another slot. Clears transient confirmation dialogs for the old slot.
    pub fn select_slot(&mut self, slot_index: usize, ws: &SheetWorkspace) -> bool {
        if ws.is_ime_composing() {
            let _ = self.set_err(
                "日本語 IME 変換中のためスキル枠を切り替えられません。変換を確定または取り消してください。",
            );
            return false;
        }
        if slot_index >= ws.total_skill_slot_count() {
            return false;
        }
        if self.selected_slot != Some(slot_index) {
            if self
                .hold_if_protected_replace_step2("スキル枠の切替")
                .is_err()
            {
                return false;
            }
            self.selected_slot = Some(slot_index);
            self.clear_step1_and_id_repair_confirmations();
            self.catalog_open = false;
            self.ime_commit_enter_guard = false;
        }
        true
    }

    pub fn select_next_slot(&mut self, ws: &SheetWorkspace) -> Option<usize> {
        if ws.is_ime_composing() {
            return None;
        }
        let total = ws.total_skill_slot_count();
        if total == 0 {
            self.selected_slot = None;
            return None;
        }
        let next = match self.selected_slot {
            Some(idx) => (idx + 1).min(total - 1),
            None => 0,
        };
        if self.select_slot(next, ws) {
            Some(next)
        } else {
            None
        }
    }

    pub fn select_prev_slot(&mut self, ws: &SheetWorkspace) -> Option<usize> {
        if ws.is_ime_composing() {
            return None;
        }
        let total = ws.total_skill_slot_count();
        if total == 0 {
            self.selected_slot = None;
            return None;
        }
        let prev = match self.selected_slot {
            Some(idx) => idx.saturating_sub(1),
            None => 0,
        };
        if self.select_slot(prev, ws) {
            Some(prev)
        } else {
            None
        }
    }

    /// Reconciles UI selection and transient confirmation flows with `ws` WITHOUT ever clearing
    /// unrelated uncommitted detail buffers (AUD-119 / AUD-122).
    pub fn reconcile_with_workspace(&mut self, ws: &SheetWorkspace) {
        let total = ws.total_skill_slot_count();
        let skills_len = ws.skills().len();
        if total == 0 {
            self.selected_slot = None;
        } else if let Some(sel) = self.selected_slot {
            if sel >= total {
                self.selected_slot = Some(total - 1);
            }
        } else {
            self.selected_slot = Some(0);
        }

        // Prune ONLY vacant-slot entries that are out-of-range, or entries whose content now
        // exactly matches the owning `Session` skill (never drop unrelated uncommitted drafts!).
        self.uncommitted_drafts.retain(|key, draft| match *key {
            SkillDraftKey::Registered(uid) => (0..skills_len).any(|i| {
                ws.skill_slot_uid(i) == Some(uid) && {
                    let snap = &ws.skills()[i];
                    let (bn, bd) = if snap.kind == SkillKind::EmptySlot {
                        ("", "")
                    } else {
                        (
                            snap.name.as_deref().unwrap_or(""),
                            snap.description.as_deref().unwrap_or(""),
                        )
                    };
                    draft.name != bn || draft.description != bd
                }
            }),
            SkillDraftKey::VacantSlot(idx) => idx < total && idx >= skills_len,
        });

        match &mut self.protected_replace {
            ProtectedReplaceFlow::Idle => {}
            ProtectedReplaceFlow::Step1ChooseMode { target } => {
                if !target.matches_current(ws) {
                    self.protected_replace = ProtectedReplaceFlow::Idle;
                    self.advanced_replace_open = false;
                    let _ = self.set_err(
                        "対象スキルが変更または移動したため、保護済みデフォルト置換の 1 段階目確認を失効しました。",
                    );
                }
            }
            ProtectedReplaceFlow::Step2FinalConfirm {
                target,
                confirmation_invalidated,
                invalidation_reason,
                ..
            } => {
                if !target.matches_current(ws) && !*confirmation_invalidated {
                    let msg = "対象スキルが変更・移動または種別変化したため、2 段階確認を失効しました。入力内容は保持しています。確認のうえ「キャンセル」してからやり直してください。";
                    *confirmation_invalidated = true;
                    *invalidation_reason = Some(msg.to_owned());
                    self.last_feedback = Some((msg.to_owned(), true));
                }
            }
        }

        // Invalidate ID repair consent if the target UID moved/changed/disappeared or its draft
        // no longer matches the consented `(draft_name, draft_description)` (AUD-122).
        if let IdRepairConsentFlow::AwaitingConsent {
            slot_index,
            slot_uid,
            draft_name,
            draft_description,
            ..
        } = &self.id_repair_consent
        {
            let still_valid = *slot_index < skills_len
                && ws.skill_slot_uid(*slot_index) == Some(*slot_uid)
                && ws.skills()[*slot_index].kind == SkillKind::OriginalNeedsIdRepair
                && self.detail_values(ws, *slot_index)
                    == (draft_name.clone(), draft_description.clone());
            if !still_valid {
                self.id_repair_consent = IdRepairConsentFlow::Idle;
            }
        }
    }

    /// Updates ONLY the uncommitted detail buffer for `slot_index` keyed by `SkillDraftKey`
    /// (never touches `Session`). Invalidates any active ID-repair consent on that slot when its
    /// content changes so stale text can never be confirmed (AUD-119 / AUD-122).
    pub fn update_detail_draft(
        &mut self,
        slot_index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        ws: &SheetWorkspace,
    ) {
        let Some(key) = Self::draft_key_for_slot(ws, slot_index) else {
            return;
        };
        let name = name.into();
        let description = description.into();
        let base_vals = if let Some(snap) = ws.skills().get(slot_index) {
            if snap.kind == SkillKind::EmptySlot {
                (String::new(), String::new())
            } else {
                (
                    snap.name.clone().unwrap_or_default(),
                    snap.description.clone().unwrap_or_default(),
                )
            }
        } else {
            (String::new(), String::new())
        };
        if name == base_vals.0 && description == base_vals.1 {
            self.uncommitted_drafts.remove(&key);
        } else {
            self.uncommitted_drafts.insert(
                key,
                SkillDetailDraft {
                    name: name.clone(),
                    description: description.clone(),
                },
            );
        }

        // AUD-122: invalidate pending ID-repair consent if the target slot's text changed.
        if let IdRepairConsentFlow::AwaitingConsent {
            slot_uid,
            draft_name,
            draft_description,
            ..
        } = &self.id_repair_consent
            && ws.skill_slot_uid(slot_index) == Some(*slot_uid)
            && (*draft_name != name || *draft_description != description)
        {
            self.id_repair_consent = IdRepairConsentFlow::Idle;
            let _ = self.set_err(
                "入力内容が変更されたため ID 修復同意を失効しました。最新内容で「変更を反映」から再確認してください。",
            );
        }
    }

    /// Commits the detail buffer of the currently selected slot through `SheetWorkspace` / `Session`.
    /// For `OriginalNeedsIdRepair`, opens explicit ID-repair consent instead of mutating immediately.
    pub fn apply_selected_detail(&mut self, ws: &mut SheetWorkspace) -> Result<bool, String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため変更を反映できません。変換を確定または取り消してください。",
            ));
        }
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        if slot_index > ws.skills().len() {
            return Err(self.set_err(
                "途中に未登録の未使用枠が残るため追加できません。手前の未使用枠から追加してください。",
            ));
        }
        let (name, description) = self.detail_values(ws, slot_index);
        let draft_key = Self::draft_key_for_slot(ws, slot_index);

        if let Some(snap) = ws.skills().get(slot_index).cloned() {
            if ws.pending_default_skill(slot_index).is_some() {
                ws.edit_pending_default_skill(slot_index, name, description)
                    .map_err(|e| self.set_err(format!("仮適用スキルを更新できません: {e}")))?;
                if let Some(k) = draft_key {
                    self.uncommitted_drafts.remove(&k);
                }
                self.set_ok(format!(
                    "枠 {} の仮適用スキルを更新しました。",
                    slot_index + 1
                ));
                return Ok(true);
            }
            match snap.kind {
                SkillKind::Default => {
                    return Err(self.set_err(
                        "保護済みのデフォルトスキルは直接編集できません。「高度な操作」から 2 段階確認で置換してください。",
                    ));
                }
                SkillKind::Unknown => {
                    return Err(self.set_err("形式不明（Unknown）のスキルは編集できません。"));
                }
                SkillKind::OriginalNeedsIdRepair => {
                    let Some(slot_uid) = ws.skill_slot_uid(slot_index) else {
                        return Err(self.set_err("対象スキルの内部識別子を取得できませんでした。"));
                    };
                    let reason = if snap.id.as_deref().is_none_or(str::is_empty) {
                        "このスキルは空 ID のため、編集するには新しい skN への ID 修復同意が必要です。"
                    } else {
                        "このスキルは重複 ID のため、編集するには新しい skN への ID 修復同意が必要です。"
                    };
                    self.id_repair_consent = IdRepairConsentFlow::AwaitingConsent {
                        slot_index,
                        slot_uid,
                        draft_name: name,
                        draft_description: description,
                        reason: reason.to_owned(),
                    };
                    self.set_ok(
                        "ID 修復の同意待ちです。内容を確認して同意またはキャンセルしてください。",
                    );
                    return Ok(false);
                }
                SkillKind::Original => {
                    ws.edit_original_skill(slot_index, name, description, false)
                        .map_err(|e| self.set_err(format!("スキルを更新できません: {e}")))?;
                    if let Some(k) = draft_key {
                        self.uncommitted_drafts.remove(&k);
                    }
                    self.set_ok(format!(
                        "枠 {} のオリジナルスキルを更新しました。",
                        slot_index + 1
                    ));
                    return Ok(true);
                }
                SkillKind::EmptySlot => {
                    ws.edit_empty_skill(slot_index, name, description)
                        .map_err(|e| self.set_err(format!("空スロットへ登録できません: {e}")))?;
                    if let Some(k) = draft_key {
                        self.uncommitted_drafts.remove(&k);
                    }
                    self.set_ok(format!(
                        "枠 {} の空スロットへオリジナルスキルを登録しました。",
                        slot_index + 1
                    ));
                    return Ok(true);
                }
            }
        }

        ws.add_vacant_original_skill(slot_index, name, description)
            .map_err(|e| self.set_err(format!("未使用枠へ追加できません: {e}")))?;
        if let Some(k) = draft_key {
            self.uncommitted_drafts.remove(&k);
        }
        self.set_ok(format!(
            "枠 {} の未使用枠へオリジナルスキルを追加しました。",
            slot_index + 1
        ));
        Ok(true)
    }

    // --- ID Repair Consent Flow (AUD-122) ---

    pub fn confirm_id_repair(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため ID 修復を確定できません。変換を確定または取り消してください。",
            ));
        }
        let IdRepairConsentFlow::AwaitingConsent {
            slot_index,
            slot_uid,
            draft_name,
            draft_description,
            ..
        } = std::mem::take(&mut self.id_repair_consent)
        else {
            return Err(self.set_err("ID 修復の確認待ち状態ではありません。"));
        };
        if self.selected_slot != Some(slot_index) {
            return Err(self.set_err(
                "選択枠が切り替わったため ID 修復同意を失効しました。再度確認してください。",
            ));
        }
        if ws.skill_slot_uid(slot_index) != Some(slot_uid)
            || ws
                .skills()
                .get(slot_index)
                .is_none_or(|s| s.kind != SkillKind::OriginalNeedsIdRepair)
        {
            return Err(self
                .set_err("対象スキルの位置または種別が変わったため ID 修復同意を失効しました。"));
        }
        let current_vals = self.detail_values(ws, slot_index);
        if current_vals != (draft_name.clone(), draft_description.clone()) {
            return Err(self.set_err(
                "同意画面の表示後に入力内容が変更されたため ID 修復同意を失効しました。最新内容で再確認してください。",
            ));
        }
        ws.edit_original_skill(slot_index, draft_name, draft_description, true)
            .map_err(|e| self.set_err(format!("ID 修復と更新に失敗しました: {e}")))?;
        self.uncommitted_drafts
            .remove(&SkillDraftKey::Registered(slot_uid));
        self.set_ok(format!(
            "枠 {} の ID を修復してオリジナルスキルを更新しました。",
            slot_index + 1
        ));
        Ok(())
    }

    pub fn cancel_id_repair(&mut self) {
        self.id_repair_consent = IdRepairConsentFlow::Idle;
        self.set_ok("ID 修復をキャンセルしました。変更は適用されていません。");
    }

    // --- Protected Saved Default 2-Step Replacement Flow ---

    pub fn toggle_advanced_replace(&mut self, ws: &SheetWorkspace) -> Result<bool, String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため高度な操作を開閉できません。"));
        }
        if self.advanced_replace_open {
            self.hold_if_protected_replace_step2("「高度な操作」の閉鎖")?;
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        if ProtectedReplaceTarget::capture(ws, slot_index).is_none() {
            return Err(
                self.set_err("2 段階確認置換は保護済みの既保存デフォルトスキルのみ対象です。")
            );
        }
        self.advanced_replace_open = !self.advanced_replace_open;
        if !self.advanced_replace_open {
            self.protected_replace = ProtectedReplaceFlow::Idle;
        }
        Ok(self.advanced_replace_open)
    }

    pub fn begin_protected_replace_step1(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため置換確認を開始できません。"));
        }
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        if !self.advanced_replace_open {
            return Err(self.set_err("先に「高度な操作」を展開してください。"));
        }
        self.hold_if_protected_replace_step2("置換確認の再開")?;
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        self.hold_if_slot_has_uncommitted_draft(ws, slot_index, "保護済みデフォルト置換の開始")?;
        let Some(target) = ProtectedReplaceTarget::capture(ws, slot_index) else {
            return Err(self.set_err("対象は保護済みの既保存デフォルトスキルではありません。"));
        };
        self.protected_replace = ProtectedReplaceFlow::Step1ChooseMode { target };
        Ok(())
    }

    pub fn advance_protected_replace_step2(
        &mut self,
        ws: &SheetWorkspace,
        mode: ProtectedReplaceMode,
    ) -> Result<(String, String), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため 2 段階目確認へ進めません。"));
        }
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let ProtectedReplaceFlow::Step1ChooseMode { target } = self.protected_replace.clone()
        else {
            return Err(self.set_err("1 段階目の確認が完了していません。"));
        };
        if self.selected_slot != Some(target.slot_index) {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            self.advanced_replace_open = false;
            return Err(self.set_err("選択枠が切り替わったため置換確認を中止しました。"));
        }
        if !target.matches_current(ws) {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            self.advanced_replace_open = false;
            return Err(self.set_err(
                "対象スキルが変更・移動または種別変化したため、1 段階目確認を失効しました。やり直してください。",
            ));
        }
        self.hold_if_slot_has_uncommitted_draft(
            ws,
            target.slot_index,
            "保護済みデフォルト置換の 2 段階目確認",
        )?;
        let (initial_name, initial_description) = match mode {
            ProtectedReplaceMode::Blank => (String::new(), String::new()),
            ProtectedReplaceMode::InheritNameAndDescription => (
                target.name.clone().unwrap_or_default(),
                target.description.clone().unwrap_or_default(),
            ),
        };
        self.protected_replace = ProtectedReplaceFlow::Step2FinalConfirm {
            target,
            mode,
            initial_name: initial_name.clone(),
            initial_description: initial_description.clone(),
            draft_name: initial_name.clone(),
            draft_description: initial_description.clone(),
            first_confirmed: true,
            confirmation_invalidated: false,
            invalidation_reason: None,
        };
        Ok((initial_name, initial_description))
    }

    pub fn update_protected_replace_draft(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
    ) {
        if let ProtectedReplaceFlow::Step2FinalConfirm {
            draft_name,
            draft_description,
            confirmation_invalidated: false,
            ..
        } = &mut self.protected_replace
        {
            *draft_name = name.into();
            *draft_description = description.into();
        }
    }

    pub fn confirm_protected_replace_step2(
        &mut self,
        ws: &mut SheetWorkspace,
    ) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため置換を確定できません。変換を確定または取り消してください。",
            ));
        }
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let ProtectedReplaceFlow::Step2FinalConfirm {
            target,
            draft_name,
            draft_description,
            first_confirmed,
            confirmation_invalidated,
            invalidation_reason,
            ..
        } = self.protected_replace.clone()
        else {
            return Err(self.set_err("2 段階確認が完了していません。"));
        };
        if !first_confirmed {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            return Err(self.set_err("1 段階確認が完了していません。"));
        }
        if confirmation_invalidated
            || self.selected_slot != Some(target.slot_index)
            || !target.matches_current(ws)
        {
            let msg = invalidation_reason.unwrap_or_else(|| {
                "対象スキルが変更・移動または種別変化したため、2 段階確認を失効しました。入力内容は保持しています。確認のうえ「キャンセル」してからやり直してください。"
                    .to_owned()
            });
            if let ProtectedReplaceFlow::Step2FinalConfirm {
                confirmation_invalidated: flag,
                invalidation_reason: reason_slot,
                ..
            } = &mut self.protected_replace
            {
                *flag = true;
                *reason_slot = Some(msg.clone());
            }
            return Err(self.set_err(msg));
        }
        let slot_index = target.slot_index;
        let old_key = SkillDraftKey::Registered(target.slot_uid);
        if self.uncommitted_drafts.contains_key(&old_key) {
            return Err(self.set_err(format!(
                "枠 {} には未反映入力があるため保護済みデフォルト置換の確定を保留しました。先に「未反映を破棄」してください。",
                slot_index + 1
            )));
        }
        ws.replace_default_skill_with_original(
            slot_index,
            draft_name,
            draft_description,
            true,
            true,
        )
        .map_err(|e| self.set_err(format!("保護済みデフォルトを置換できません: {e}")))?;
        self.protected_replace = ProtectedReplaceFlow::Idle;
        self.advanced_replace_open = false;
        debug_assert!(!self.uncommitted_drafts.contains_key(&old_key));
        self.set_ok(format!(
            "枠 {} のデフォルトスキルをオリジナルスキルへ置換しました。",
            slot_index + 1
        ));
        Ok(())
    }

    pub fn cancel_protected_replace(&mut self) {
        self.protected_replace = ProtectedReplaceFlow::Idle;
        self.set_ok("保護済みデフォルトスキルの置換をキャンセルしました。");
    }

    // --- 96-Entry Default Skill Catalog Search & Pending Lifecycle ---

    pub fn open_catalog_dialog(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のためデフォルトスキル検索を開けません。"));
        }
        self.hold_if_protected_replace_step2("デフォルトスキル検索")?;
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("適用先のスキル枠を選択してください。"));
        };
        if !self.can_open_catalog_for(ws, slot_index) {
            return Err(self.set_err(
                "この枠へデフォルトスキルを適用できません（形式不明または途中の未使用枠）。",
            ));
        }
        self.catalog_open = true;
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
        Ok(())
    }

    pub fn close_catalog_dialog(&mut self) {
        self.catalog_open = false;
        self.ime_commit_enter_guard = false;
    }

    fn reconcile_selected_catalog(&mut self) {
        if let Some(id) = self.selected_catalog_id.as_deref() {
            let visible = self
                .catalog
                .search(&self.catalog_query, self.catalog_type_filter)
                .iter()
                .any(|item| item.id == id);
            if !visible {
                self.selected_catalog_id = None;
            }
        }
    }

    pub fn set_catalog_query(&mut self, query: impl Into<String>) {
        self.catalog_query = query.into();
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    pub fn toggle_catalog_type_filter(&mut self, skill_type: &'static str) {
        if self.catalog_type_filter == Some(skill_type) {
            self.catalog_type_filter = None;
        } else {
            self.catalog_type_filter = Some(skill_type);
        }
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    pub fn clear_catalog_filters(&mut self) {
        self.catalog_query.clear();
        self.catalog_type_filter = None;
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    pub fn clear_catalog_filters_guarded(&mut self, is_ime_composing: bool) -> Result<(), String> {
        if is_ime_composing {
            return Err(self.set_err(
                "日本語 IME 変換中のため絞り込みを解除できません。変換を確定または取り消してください。",
            ));
        }
        self.clear_catalog_filters();
        Ok(())
    }

    pub fn filtered_catalog_items(&self) -> Vec<&DefaultSkillRecord> {
        self.catalog
            .search(&self.catalog_query, self.catalog_type_filter)
    }

    pub fn select_catalog_id(&mut self, id: &str) -> bool {
        if self.catalog.get_by_id(id).is_some() {
            self.selected_catalog_id = Some(id.to_owned());
            self.ime_commit_enter_guard = false;
            true
        } else {
            false
        }
    }

    pub fn selected_catalog_filtered_index(&self) -> Option<usize> {
        let id = self.selected_catalog_id.as_deref()?;
        self.filtered_catalog_items()
            .iter()
            .position(|item| item.id == id)
    }

    pub fn select_next_catalog_item(&mut self) -> Option<usize> {
        let items = self.filtered_catalog_items();
        if items.is_empty() {
            self.selected_catalog_id = None;
            return None;
        }
        let next_idx = match self
            .selected_catalog_id
            .as_deref()
            .and_then(|id| items.iter().position(|item| item.id == id))
        {
            Some(idx) => (idx + 1).min(items.len() - 1),
            None => 0,
        };
        self.selected_catalog_id = Some(items[next_idx].id.clone());
        self.ime_commit_enter_guard = false;
        Some(next_idx)
    }

    pub fn select_prev_catalog_item(&mut self) -> Option<usize> {
        let items = self.filtered_catalog_items();
        if items.is_empty() {
            self.selected_catalog_id = None;
            return None;
        }
        let prev_idx = match self
            .selected_catalog_id
            .as_deref()
            .and_then(|id| items.iter().position(|item| item.id == id))
        {
            Some(idx) => idx.saturating_sub(1),
            None => items.len() - 1,
        };
        self.selected_catalog_id = Some(items[prev_idx].id.clone());
        self.ime_commit_enter_guard = false;
        Some(prev_idx)
    }

    /// Applies the currently selected visible default skill as an unpersisted **pending** choice
    /// on the selected slot (exact 5 fields; saved same-default re-select stays no-op per AUD-109).
    pub fn apply_selected_catalog_to_slot(
        &mut self,
        ws: &mut SheetWorkspace,
    ) -> Result<(), String> {
        self.ime_commit_enter_guard = false;
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のためデフォルトスキルを適用できません。"));
        }
        self.hold_if_protected_replace_step2("デフォルトスキルの仮適用")?;
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("適用先のスキル枠を選択してください。"));
        };
        if self.uncommitted_draft(ws, slot_index).is_some() {
            return Err(self.set_err(
                "この枠には未反映入力があります。別のデフォルトスキルを仮適用する前に反映または「未反映を破棄」してください。",
            ));
        }
        let Some(id) = self.selected_catalog_id.clone() else {
            return Err(self.set_err("デフォルトスキル候補が選択されていません。"));
        };
        let visible = self
            .filtered_catalog_items()
            .iter()
            .any(|item| item.id == id);
        if !visible {
            self.selected_catalog_id = None;
            return Err(self.set_err("現在の検索条件に表示されていない候補は適用できません。"));
        }
        let record = self
            .catalog
            .get_by_id(&id)
            .cloned()
            .ok_or_else(|| self.set_err("指定されたデフォルトスキルが見つかりません。"))?;
        let name = record.name.clone();
        ws.select_pending_default_skill(slot_index, record)
            .map_err(|e| self.set_err(format!("デフォルトスキルを仮適用できません: {e}")))?;
        self.catalog_open = false;
        self.clear_step1_and_id_repair_confirmations();
        self.set_ok(format!(
            "枠 {} に「{name}」を仮適用しました（保存前は名前・説明を編集できます）。",
            slot_index + 1
        ));
        Ok(())
    }

    /// Confirms the selected pending default skill INCLUDING any latest uncommitted detail edits
    /// in one atomic commit (AUD-121). On validation error, uncommitted input and pending state
    /// remain intact.
    pub fn confirm_pending_selected(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため仮適用を確定できません。"));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        let draft_key = Self::draft_key_for_slot(ws, slot_index);
        let pending_draft = self.uncommitted_draft(ws, slot_index).cloned();
        if let Some(d) = pending_draft {
            ws.confirm_pending_default_skill_with_text(slot_index, d.name, d.description)
                .map_err(|e| self.set_err(format!("仮適用を確定できません: {e}")))?;
        } else {
            ws.confirm_pending_default_skill(slot_index)
                .map_err(|e| self.set_err(format!("仮適用を確定できません: {e}")))?;
        }
        if let Some(k) = draft_key {
            self.uncommitted_drafts.remove(&k);
        }
        self.set_ok(format!("枠 {} の仮適用を確定しました。", slot_index + 1));
        Ok(())
    }

    pub fn cancel_pending_selected(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため仮適用を取り消せません。"));
        }
        self.hold_if_protected_replace_step2("仮適用の取消")?;
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        let draft_key = Self::draft_key_for_slot(ws, slot_index);
        ws.cancel_pending_default_skill(slot_index)
            .map_err(|e| self.set_err(format!("仮適用を取り消せません: {e}")))?;
        if let Some(k) = draft_key {
            self.uncommitted_drafts.remove(&k);
        }
        self.clear_step1_and_id_repair_confirmations();
        self.set_ok(format!(
            "枠 {} の仮適用を取り消し、元の状態へ復元しました。",
            slot_index + 1
        ));
        Ok(())
    }

    // --- Delete & Reorder (AUD-119: never drop unrelated uncommitted drafts) ---

    /// Deletes the selected skill slot (middle -> explicit `EmptySlot`, tail -> vacant slot).
    /// Never compacts remaining skill slots and never drops uncommitted edits of other slots.
    /// If the targeted slot itself has an uncommitted edit, deletion is held until resolved.
    pub fn delete_selected_skill(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のためスキルを削除できません。変換を確定または取り消してください。",
            ));
        }
        self.hold_if_protected_replace_step2("スキル削除")?;
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("削除するスキル枠が選択されていません。"));
        };
        if slot_index >= ws.skills().len() {
            return Err(self.set_err("未使用枠は削除できません。"));
        }
        if self.uncommitted_draft(ws, slot_index).is_some() {
            return Err(self.set_err(format!(
                "枠 {} には未反映入力があるため削除を保留しました。先に反映または「未反映を破棄」してください。",
                slot_index + 1
            )));
        }
        let was_tail = slot_index + 1 == ws.skills().len();
        ws.delete_skill(slot_index)
            .map_err(|e| self.set_err(format!("スキルを削除できません: {e}")))?;
        if matches!(
            &self.id_repair_consent,
            IdRepairConsentFlow::AwaitingConsent { slot_index: ci, .. } if *ci == slot_index
        ) {
            self.id_repair_consent = IdRepairConsentFlow::Idle;
        }
        if matches!(
            &self.protected_replace,
            ProtectedReplaceFlow::Step1ChooseMode { target }
                if target.slot_index == slot_index
        ) {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            self.advanced_replace_open = false;
        }
        if was_tail {
            self.set_ok(format!(
                "末尾枠 {} を削除し、未使用枠へ戻しました。",
                slot_index + 1
            ));
        } else {
            self.set_ok(format!(
                "中間枠 {} を空スロットに置き換えました（後続枠は詰めません）。",
                slot_index + 1
            ));
        }
        Ok(())
    }

    pub fn move_selected_skill_up(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため並べ替えできません。"));
        }
        self.hold_if_protected_replace_step2("並べ替え")?;
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("並べ替えるスキル枠が選択されていません。"));
        };
        let len = ws.skills().len();
        if slot_index == 0 || slot_index >= len {
            return Err(self.set_err("これ以上、上へ移動できません。"));
        }
        let mut perm: Vec<usize> = (0..len).collect();
        perm.swap(slot_index - 1, slot_index);
        ws.reorder_skills(perm)
            .map_err(|e| self.set_err(format!("スキルを並べ替えできません: {e}")))?;
        self.selected_slot = Some(slot_index - 1);
        // Uncommitted drafts follow their owning `slot_uid`; only position-bound confirmations reset.
        self.clear_step1_and_id_repair_confirmations();
        self.set_ok(format!(
            "枠 {} を枠 {} へ移動しました。",
            slot_index + 1,
            slot_index
        ));
        Ok(())
    }

    pub fn move_selected_skill_down(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため並べ替えできません。"));
        }
        self.hold_if_protected_replace_step2("並べ替え")?;
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("並べ替えるスキル枠が選択されていません。"));
        };
        let len = ws.skills().len();
        if slot_index + 1 >= len {
            return Err(self.set_err("これ以上、下へ移動できません。"));
        }
        let mut perm: Vec<usize> = (0..len).collect();
        perm.swap(slot_index, slot_index + 1);
        ws.reorder_skills(perm)
            .map_err(|e| self.set_err(format!("スキルを並べ替えできません: {e}")))?;
        self.selected_slot = Some(slot_index + 1);
        // Uncommitted drafts follow their owning `slot_uid`; only position-bound confirmations reset.
        self.clear_step1_and_id_repair_confirmations();
        self.set_ok(format!(
            "枠 {} を枠 {} へ移動しました。",
            slot_index + 1,
            slot_index + 2
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2_editor::{AUD_72_UNDO_REPAIR_GUIDANCE, ImeCompositionSource, ImeEditTarget};
    use sheet_app::{
        ProcessSaveGate, RecoveryStore, SaveDestination, Sha256Digest, WindowsSaveOps,
    };
    use sheet_core::{
        DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, bundled_personality_catalog,
    };
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-g3c-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn blank_html(id: &str) -> Vec<u8> {
        sheet_app::Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: id.to_owned(),
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html")
    }

    fn replace_json_and_skills_html(base: &[u8], skills_json: &str, skills_lis: &str) -> Vec<u8> {
        let s = String::from_utf8(base.to_vec()).expect("utf8");
        let with_json = s.replace("\"skills\": []", &format!("\"skills\": {skills_json}"));
        assert_ne!(with_json, s, "skills json anchor not found");
        let ul_start = with_json
            .find("<ul id=\"skills-value\"")
            .expect("skills ul start");
        let ul_open_end = with_json[ul_start..].find('>').expect("ul open end") + ul_start + 1;
        let ul_end = with_json[ul_open_end..].find("</ul>").expect("ul end") + ul_open_end;
        let mut out = String::new();
        out.push_str(&with_json[..ul_open_end]);
        out.push_str(skills_lis);
        out.push_str(&with_json[ul_end..]);
        out.into_bytes()
    }

    fn make_default_rich_html() -> Vec<u8> {
        let cat = bundled_default_skill_catalog().expect("catalog");
        let def = cat.get_by_id("1").expect("default 1");
        let skills_json = format!(
            r#"[
      {{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}","x_meta":"KEEP_DEF"}},
      {{"id":"sk1","name":"独自技","description":"説明A","type":"","key":"","x_tag":"ALPHA"}},
      {{"id":"","name":"空ID技","description":"要修復","type":"","key":""}},
      {{"id":"","name":"","description":"","type":"","key":"__ce2_empty_slot__"}}
    ]"#,
            def.id, def.name, def.description, def.skill_type, def.key
        );
        let skills_lis = format!(
            r#"<li data-x="DEF" data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-x="ORIG" data-skill-id="sk1" data-skill-name="独自技" data-skill-type="" data-skill-description="説明A">独自技</li><li data-x="BAD" data-skill-id="" data-skill-name="空ID技" data-skill-type="" data-skill-description="要修復">空ID技</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
            def.id, def.name, def.skill_type, def.description, def.name
        );
        replace_json_and_skills_html(&blank_html("g3c-rich"), &skills_json, &skills_lis)
    }

    fn make_dup_id_semantic_html() -> Vec<u8> {
        let skills_json = r#"[
      {"id":"dup","name":"同名技","description":"同説明","type":"","key":"","x_marker":"ALPHA"},
      {"id":"dup","name":"同名技","description":"同説明","type":"","key":"","x_marker":"BETA"},
      {"id":"sk5","name":"第三技","description":"他","type":"","key":""}
    ]"#;
        let skills_lis = r#"<li data-tag="ALPHA" data-skill-id="dup" data-skill-name="同名技" data-skill-type="" data-skill-description="同説明">同名技</li><li data-tag="BETA" data-skill-id="dup" data-skill-name="同名技" data-skill-type="" data-skill-description="同説明">同名技</li><li data-tag="GAMMA" data-skill-id="sk5" data-skill-name="第三技" data-skill-type="" data-skill-description="他">第三技</li><li>&nbsp;</li><li>&nbsp;</li>"#;
        replace_json_and_skills_html(&blank_html("g3c-dup"), skills_json, skills_lis)
    }

    fn make_unknown_skill_html() -> Vec<u8> {
        let skills_json = r#"[
      {"id":"sk1","name":"通常技","description":"編集可","type":"","key":""},
      {"mystery":true,"foo":123}
    ]"#;
        let skills_lis = r#"<li data-skill-id="sk1" data-skill-name="通常技" data-skill-type="" data-skill-description="編集可">通常技</li><li><span>不明</span></li><li>&nbsp;</li>"#;
        replace_json_and_skills_html(&blank_html("g3c-unk"), skills_json, skills_lis)
    }

    fn make_skills_readonly_html() -> Vec<u8> {
        let skills_json = r#"[
      {"id":"sk1","name":"通常技","description":"編集可","type":"","key":""}
    ]"#;
        let skills_lis = r#"<li data-skill-id="sk1" data-skill-name="通常技" data-skill-type="" data-skill-description="編集可">通常技</li><li data-skill-id="extra" data-skill-name="不整合余分" data-skill-type="" data-skill-description="読取専用">不整合余分</li>"#;
        replace_json_and_skills_html(&blank_html("g3c-ro"), skills_json, skills_lis)
    }

    fn make_whole_readonly_html() -> Vec<u8> {
        let s = String::from_utf8(blank_html("g3c-whole-ro")).unwrap();
        let replaced = if s.contains("\"formatVersion\": \"1.0.0\"") {
            s.replace(
                "\"formatVersion\": \"1.0.0\"",
                "\"formatVersion\": \"9.9.9\"",
            )
        } else {
            s.replace("\"formatVersion\":\"1.0.0\"", "\"formatVersion\":\"9.9.9\"")
        };
        assert_ne!(replaced, s, "formatVersion anchor must exist");
        replaced.into_bytes()
    }

    #[test]
    fn g3c_01_master_list_detail_edit_vacant_multi_add_and_uncommitted_isolation() {
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut state = SkillTabState::new().unwrap();

        let rows = state.row_summaries(&ws);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].category, SkillSlotCategory::Default);
        assert_eq!(rows[0].category.protection_badge(), "[保護中]");
        assert_eq!(rows[1].category, SkillSlotCategory::Original);
        assert_eq!(rows[2].category, SkillSlotCategory::OriginalNeedsIdRepair);
        assert_eq!(rows[2].category.protection_badge(), "[要ID修復]");
        assert_eq!(rows[2].id_display, "（空ID）");
        assert_eq!(rows[3].category, SkillSlotCategory::EmptySlot);
        assert_eq!(rows[4].category, SkillSlotCategory::VacantNext);
        assert_eq!(rows[5].category, SkillSlotCategory::VacantGapBlocked);

        // Gap-blocked trailing vacant slot (index 5 while index 4 is still vacant) MUST reject.
        assert!(state.select_slot(5, &ws));
        assert!(!state.can_edit_detail(&ws, 5));
        state.update_detail_draft(5, "飛躍枠", "拒否される", &ws);
        assert!(state.apply_selected_detail(&mut ws).is_err());
        assert_eq!(ws.skills().len(), 4);

        // Uncommitted edit stays attached to slot 1 across switching to slot 3 and back.
        assert!(state.select_slot(1, &ws));
        state.update_detail_draft(1, "編集中<>&\"'", "長文説明テスト\n改行付き", &ws);
        assert!(state.row_summary(&ws, 1).unwrap().has_uncommitted_draft);
        assert!(state.select_slot(3, &ws));
        assert_eq!(state.detail_values(&ws, 3), (String::new(), String::new()));
        assert!(state.select_slot(1, &ws));
        assert_eq!(
            state.detail_values(&ws, 1),
            (
                "編集中<>&\"'".to_owned(),
                "長文説明テスト\n改行付き".to_owned()
            )
        );

        // Apply Original edit with special characters.
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert!(state.row_summary(&ws, 1).unwrap().changed);
        assert!(!state.row_summary(&ws, 1).unwrap().has_uncommitted_draft);
        assert_eq!(ws.skills()[1].name.as_deref(), Some("編集中<>&\"'"));

        // Populate EmptySlot (index 3) and two contiguous vacant slots (4, 5).
        assert!(state.select_slot(3, &ws));
        state.update_detail_draft(3, "空枠埋め", "説明3", &ws);
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills()[3].name.as_deref(), Some("空枠埋め"));

        assert!(state.select_slot(4, &ws));
        state.update_detail_draft(4, "新規1", "説明4", &ws);
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills().len(), 5);
        assert_eq!(
            state.row_summary(&ws, 5).unwrap().category,
            SkillSlotCategory::VacantNext
        );

        assert!(state.select_slot(5, &ws));
        state.update_detail_draft(5, "新規2", "説明5", &ws);
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills().len(), 6);

        // Rendered HTML round-trips special characters safely inside script#character-sheet-data.
        let rendered = String::from_utf8(ws.render_draft_bytes().unwrap()).unwrap();
        assert!(!rendered.contains("編集中<>&"));
        assert!(rendered.contains("編集中\\u003c\\u003e\\u0026"));
        let reloaded = SheetWorkspace::open_bytes(
            "reloaded.html",
            rendered.into_bytes(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        assert_eq!(reloaded.skills()[1].name.as_deref(), Some("編集中<>&\"'"));
        assert_eq!(reloaded.skills()[5].name.as_deref(), Some("新規2"));
    }

    #[test]
    fn g3c_02_catalog_search_filter_pending_lifecycle_and_generation_invariance() {
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut state = SkillTabState::new().unwrap();
        assert_eq!(state.catalog().all().len(), 96);

        let gen0 = ws.generation();
        assert!(state.select_slot(4, &ws));
        assert!(state.open_catalog_dialog(&ws).is_ok());
        assert_eq!(state.filtered_catalog_items().len(), 96);

        // Type filter: 32 entries each.
        for ty in DEFAULT_SKILL_TYPES {
            state.toggle_catalog_type_filter(ty);
            assert_eq!(state.filtered_catalog_items().len(), 32);
            state.toggle_catalog_type_filter(ty);
        }
        state.toggle_catalog_type_filter("肉体");
        let first_phys = state.filtered_catalog_items()[0].id.clone();
        assert!(state.select_catalog_id(&first_phys));

        // Filter switch hides selected candidate -> cleared so Enter cannot apply stale hidden item.
        state.toggle_catalog_type_filter("社会");
        assert!(state.selected_catalog_id().is_none());
        assert!(state.apply_selected_catalog_to_slot(&mut ws).is_err());

        // 0-match query.
        state.set_catalog_query("絶対存在しないスキルXYZ999");
        assert!(state.filtered_catalog_items().is_empty());
        assert!(state.select_next_catalog_item().is_none());

        // Search/filter/open/close/nav MUST NOT bump SessionGeneration or Undo history.
        state.clear_catalog_filters();
        assert!(state.select_next_catalog_item().is_some());
        state.close_catalog_dialog();
        assert_eq!(ws.generation(), gen0);
        assert!(!ws.dirty());

        // Apply exact 5-field catalog entry as pending on slot 4.
        assert!(state.open_catalog_dialog(&ws).is_ok());
        let def2 = state.catalog().get_by_id("2").unwrap().clone();
        assert!(state.select_catalog_id("2"));
        assert!(state.apply_selected_catalog_to_slot(&mut ws).is_ok());
        assert!(!state.is_catalog_open());
        assert_eq!(ws.skills()[4].id.as_deref(), Some(def2.id.as_str()));
        assert_eq!(ws.skills()[4].name.as_deref(), Some(def2.name.as_str()));
        assert_eq!(
            ws.skills()[4].description.as_deref(),
            Some(def2.description.as_str())
        );
        assert_eq!(
            ws.skills()[4].skill_type.as_deref(),
            Some(def2.skill_type.as_str())
        );
        assert_eq!(ws.skills()[4].key.as_deref(), Some(def2.key.as_str()));
        assert!(ws.pending_default_skill(4).is_some());
        assert_eq!(
            state.row_summary(&ws, 4).unwrap().category,
            SkillSlotCategory::PendingDefault
        );

        // Editing pending default with CRLF-normalized identical text keeps Default classification.
        state.update_detail_draft(4, &def2.name, def2.description.replace('\n', "\r\n"), &ws);
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills()[4].kind, SkillKind::Default);

        // Editing pending default text converts to Original without 2-step confirmation.
        state.update_detail_draft(4, "仮適用から改変", "独自説明", &ws);
        assert!(state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills()[4].kind, SkillKind::Original);
        assert_eq!(
            state.row_summary(&ws, 4).unwrap().category,
            SkillSlotCategory::PendingOriginal
        );

        // Edit another section, then cancel pending -> other section edit MUST survive.
        ws.edit_profile_field(ProfileField::Appearance, "青い目")
            .unwrap();
        assert!(state.cancel_pending_selected(&mut ws).is_ok());
        assert_eq!(ws.skills().len(), 4);
        assert_eq!(
            ws.session().profile_value(ProfileField::Appearance),
            Some("青い目")
        );

        // Re-select same saved Default on slot 0 -> AUD-109 no-op (never enters pending mode).
        let gen_before_same = ws.generation();
        assert!(state.select_slot(0, &ws));
        assert!(state.open_catalog_dialog(&ws).is_ok());
        assert!(state.select_catalog_id("1"));
        assert!(state.apply_selected_catalog_to_slot(&mut ws).is_ok());
        assert!(ws.pending_default_skill(0).is_none());
        assert_eq!(ws.generation(), gen_before_same);
    }

    #[test]
    fn g3c_03_protected_default_two_step_replace_and_id_repair_consent_and_aud72() {
        let dir = temp_dir("g3c-03");
        let ops = WindowsSaveOps;
        let orig_path = dir.join("orig.html");
        let orig_bytes = make_default_rich_html();
        fs::write(&orig_path, &orig_bytes).unwrap();

        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let mut state = SkillTabState::new().unwrap();

        // Direct edit of saved Default is forbidden.
        assert!(state.select_slot(0, &ws));
        assert!(!state.can_edit_detail(&ws, 0));
        assert!(state.apply_selected_detail(&mut ws).is_err());
        // Cannot skip progressive disclosure or Step 1.
        assert!(state.begin_protected_replace_step1(&ws).is_err());
        assert!(
            state
                .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
                .is_err()
        );
        assert!(state.confirm_protected_replace_step2(&mut ws).is_err());

        // Step 1 cancel leaves state untouched.
        assert!(state.toggle_advanced_replace(&ws).unwrap());
        assert!(state.begin_protected_replace_step1(&ws).is_ok());
        state.cancel_protected_replace();
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);

        // Step 2 cancel (Blank mode) leaves state untouched.
        assert!(state.begin_protected_replace_step1(&ws).is_ok());
        let (n_blank, d_blank) = state
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        assert!(n_blank.is_empty() && d_blank.is_empty());
        state.cancel_protected_replace();
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);

        // Slot switch mid-confirmation aborts stale dialog.
        assert!(state.begin_protected_replace_step1(&ws).is_ok());
        assert!(state.select_slot(1, &ws));
        assert!(state.confirm_protected_replace_step2(&mut ws).is_err());

        // Full 2-step Inherit confirmation converts Default -> Original with new skN ID.
        assert!(state.select_slot(0, &ws));
        assert!(state.toggle_advanced_replace(&ws).unwrap());
        assert!(state.begin_protected_replace_step1(&ws).is_ok());
        let orig_def_name = ws.skills()[0].name.clone().unwrap();
        let (n_inh, d_inh) = state
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::InheritNameAndDescription)
            .unwrap();
        assert_eq!(n_inh, orig_def_name);
        state.update_protected_replace_draft("置換後技", d_inh);
        assert!(state.confirm_protected_replace_step2(&mut ws).is_ok());
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("置換後技"));
        assert!(ws.skills()[0].id.as_deref().unwrap().starts_with("sk"));

        // ID repair consent flow (slot 2 has empty ID).
        assert!(state.select_slot(2, &ws));
        state.update_detail_draft(2, "修復後技", "修復説明", &ws);
        // First apply opens consent without mutating Session.
        assert!(!state.apply_selected_detail(&mut ws).unwrap());
        assert_eq!(ws.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);
        assert!(matches!(
            state.id_repair_consent(),
            IdRepairConsentFlow::AwaitingConsent { slot_index: 2, .. }
        ));
        state.cancel_id_repair();
        assert_eq!(ws.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);

        // Confirm repair -> save -> Undo MUST fail with AUD-72 Japanese guidance!
        assert!(!state.apply_selected_detail(&mut ws).unwrap());
        assert!(state.confirm_id_repair(&mut ws).is_ok());
        assert_eq!(ws.skills()[2].kind, SkillKind::Original);
        assert!(ws.skills()[2].id.as_deref().unwrap().starts_with("sk"));

        let saved_path = dir.join("saved.html");
        ws.save_as(&saved_path, &SaveDestination::New, &ops)
            .unwrap();
        assert!(ws.undo().is_err());
        let notice = ws
            .last_error()
            .expect("AUD-72 error notice")
            .message
            .clone();
        assert_eq!(notice, AUD_72_UNDO_REPAIR_GUIDANCE);
        assert!(notice.contains("ID 修復"));
        assert!(notice.contains("AUD-72"));

        // Original HTML remains untouched.
        assert_eq!(
            Sha256Digest::of(&fs::read(&orig_path).unwrap()),
            Sha256Digest::of(&orig_bytes)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn g3c_04_delete_middle_tail_reorder_readonly_and_composite_recovery() {
        let dir = temp_dir("g3c-04");
        let ops = WindowsSaveOps;
        let orig_path = dir.join("dup.html");
        let orig_bytes = make_dup_id_semantic_html();
        let orig_sha = Sha256Digest::of(&orig_bytes);
        fs::write(&orig_path, &orig_bytes).unwrap();

        // 1. Duplicate ID / same-semantic reorder + save + Undo + recovery + Redo preserves ALPHA/BETA.
        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let mut state = SkillTabState::new().unwrap();
        assert!(state.select_slot(0, &ws));
        assert!(state.move_selected_skill_down(&mut ws).is_ok());
        assert_eq!(state.selected_slot(), Some(1));
        let saved_dup = dir.join("dup_saved.html");
        ws.save_as(&saved_dup, &SaveDestination::New, &ops).unwrap();
        let saved_txt = String::from_utf8(fs::read(&saved_dup).unwrap()).unwrap();
        assert!(saved_txt.find("BETA").unwrap() < saved_txt.find("ALPHA").unwrap());

        assert!(ws.undo().unwrap());
        let undone_txt = String::from_utf8(ws.render_draft_bytes().unwrap()).unwrap();
        assert!(undone_txt.find("ALPHA").unwrap() < undone_txt.find("BETA").unwrap());

        // Recovery checkpoint round-trip across duplicate-ID undo state.
        let mut store = RecoveryStore::open(dir.join("recovery")).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();
        let mut recovered_ws =
            SheetWorkspace::open_file(&saved_dup, ProcessSaveGate::new(), &ops).unwrap();
        recovered_ws.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(
            recovered_ws.render_draft_bytes().unwrap(),
            ws.render_draft_bytes().unwrap()
        );
        assert!(ws.redo().unwrap());
        let redone_txt = String::from_utf8(ws.render_draft_bytes().unwrap()).unwrap();
        assert!(redone_txt.find("BETA").unwrap() < redone_txt.find("ALPHA").unwrap());

        // 2. Middle delete -> EmptySlot (no compaction); tail delete -> vacant slot.
        let mut ws_del = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st_del = SkillTabState::new().unwrap();
        assert!(st_del.select_slot(1, &ws_del));
        assert!(st_del.delete_selected_skill(&mut ws_del).is_ok());
        assert_eq!(ws_del.skills().len(), 4);
        assert_eq!(ws_del.skills()[1].kind, SkillKind::EmptySlot);
        assert_eq!(ws_del.skills()[2].name.as_deref(), Some("空ID技")); // NOT compacted!

        assert!(st_del.select_slot(3, &ws_del));
        assert!(st_del.delete_selected_skill(&mut ws_del).is_ok());
        assert_eq!(ws_del.skills().len(), 3);
        assert_eq!(ws_del.vacant_skill_slot_count(), 3);

        // 3. Mixed skill + personality + nameReading edits remain independent.
        let pcat = bundled_personality_catalog().unwrap();
        let kw = pcat.all()[0].clone();
        ws_del.edit_name_reading("よみがな").unwrap();
        ws_del.set_personalities(vec![kw.clone()]).unwrap();
        assert_eq!(ws_del.session().name_reading_value(), Some("よみがな"));
        assert_eq!(ws_del.personalities(), &[kw]);

        // 4. Unknown skill read-only, skills-only read-only, and whole-sheet read-only isolation.
        let mut ws_unk = SheetWorkspace::open_bytes(
            "unk.html",
            make_unknown_skill_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st_unk = SkillTabState::new().unwrap();
        assert!(st_unk.select_slot(1, &ws_unk));
        assert!(!st_unk.can_edit_detail(&ws_unk, 1));
        assert!(st_unk.delete_selected_skill(&mut ws_unk).is_err());
        assert!(st_unk.open_catalog_dialog(&ws_unk).is_err());
        ws_unk.edit_name("変更可").unwrap();
        assert_eq!(ws_unk.session().name_value(), Some("変更可"));

        let mut ws_ro = SheetWorkspace::open_bytes(
            "ro.html",
            make_skills_readonly_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st_ro = SkillTabState::new().unwrap();
        assert!(!ws_ro.is_skills_editable());
        assert!(st_ro.select_slot(0, &ws_ro));
        assert!(st_ro.delete_selected_skill(&mut ws_ro).is_err());
        assert!(st_ro.open_catalog_dialog(&ws_ro).is_err());
        ws_ro.edit_name("他区画は編集可").unwrap();
        assert_eq!(ws_ro.session().name_value(), Some("他区画は編集可"));

        let mut ws_whole = SheetWorkspace::open_bytes(
            "whole.html",
            make_whole_readonly_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        assert!(!ws_whole.is_skills_editable());
        assert!(ws_whole.edit_name("不可").is_err());

        // 5. SaveUncertain disables saving while preserving draft edits.
        let gate = ProcessSaveGate::new();
        let mut ws_unc =
            SheetWorkspace::open_bytes("rich.html", make_default_rich_html(), gate.clone())
                .unwrap();
        gate.latch_uncertain("simulated", Vec::new());
        assert!(!ws_unc.session().can_start_save());
        assert!(ws_unc.edit_original_skill(1, "維持", "説明", false).is_ok());
        assert_eq!(ws_unc.skills()[1].name.as_deref(), Some("維持"));

        // Original file SHA-256 unchanged.
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn g3c_05_ime_guards_across_skill_inputs_catalog_and_confirm_flows() {
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut state = SkillTabState::new().unwrap();
        assert!(state.select_slot(1, &ws));
        assert!(state.open_catalog_dialog(&ws).is_ok());
        assert!(state.select_catalog_id("2"));
        let gen0 = ws.generation();

        // Start IME composition on catalog search.
        ws.begin_ime_for_target(
            ImeCompositionSource::MainSkillCatalogSearch,
            ImeEditTarget::SkillCatalogSearch,
            "かいひ",
        );
        assert!(!state.select_slot(2, &ws));
        assert!(!ws.can_close_or_switch_context());
        assert!(state.apply_selected_catalog_to_slot(&mut ws).is_err());
        assert!(state.clear_catalog_filters_guarded(true).is_err());
        assert!(state.delete_selected_skill(&mut ws).is_err());
        assert!(state.move_selected_skill_up(&mut ws).is_err());
        assert!(state.apply_selected_detail(&mut ws).is_err());
        assert!(!state.undo_blocked_check(&mut ws));
        assert_eq!(ws.generation(), gen0);

        // End composition -> mark IME commit Enter guard -> first Enter suppressed, second applies.
        let _ = ws.end_ime_for_source(ImeCompositionSource::MainSkillCatalogSearch);
        state.mark_ime_commit_enter_guard();
        assert!(state.consume_ime_commit_enter_guard());
        assert!(!state.consume_ime_commit_enter_guard());

        // Guard also clears on explicit navigation/cancel so normal Enter is never stuck.
        state.mark_ime_commit_enter_guard();
        let _ = state.select_next_catalog_item();
        assert!(!state.consume_ime_commit_enter_guard());

        // IME composing blocks protected-default 2-step confirmation advance/commit.
        state.close_catalog_dialog();
        assert!(state.select_slot(0, &ws));
        assert!(state.toggle_advanced_replace(&ws).is_ok());
        assert!(state.begin_protected_replace_step1(&ws).is_ok());
        ws.begin_ime_for_target(
            ImeCompositionSource::MainSkillReplaceName,
            ImeEditTarget::SkillReplaceName(0),
            "へんかん",
        );
        assert!(
            state
                .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
                .is_err()
        );
        let _ = ws.end_ime_for_source(ImeCompositionSource::MainSkillReplaceName);
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);
    }

    trait UndoBlockedExt {
        fn undo_blocked_check(&self, ws: &mut SheetWorkspace) -> bool;
    }

    impl UndoBlockedExt for SkillTabState {
        fn undo_blocked_check(&self, ws: &mut SheetWorkspace) -> bool {
            ws.undo().unwrap_or(false)
        }
    }

    #[test]
    fn aud_119_uncommitted_drafts_preserved_across_edits_reorder_delete_and_undo() {
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // 1. Uncommitted draft on slot 1 survives unrelated edits (name, status, personality).
        assert!(st.select_slot(1, &ws));
        st.update_detail_draft(1, "未反映A", "説明A", &ws);
        ws.edit_name("基本情報変更").unwrap();
        ws.edit_status_rank(sheet_core::StatusField::ALL[0], sheet_core::StatusRank::A)
            .unwrap();
        let pcat = bundled_personality_catalog().unwrap();
        ws.set_personalities(vec![pcat.all()[0].clone()]).unwrap();
        st.reconcile_with_workspace(&ws);
        assert_eq!(
            st.detail_values(&ws, 1),
            ("未反映A".to_owned(), "説明A".to_owned())
        );

        // 2. Uncommitted draft on slot 1 survives editing & committing another skill (slot 3).
        assert!(st.select_slot(3, &ws));
        st.update_detail_draft(3, "別スキルB", "説明B", &ws);
        assert!(st.apply_selected_detail(&mut ws).unwrap());
        st.reconcile_with_workspace(&ws);
        assert_eq!(
            st.detail_values(&ws, 1),
            ("未反映A".to_owned(), "説明A".to_owned())
        );
        assert!(st.uncommitted_draft(&ws, 3).is_none());

        // 3. Uncommitted draft follows its owning `slot_uid` across reorder (1 -> 0).
        assert!(st.select_slot(1, &ws));
        assert!(st.move_selected_skill_up(&mut ws).is_ok());
        assert_eq!(st.selected_slot(), Some(0));
        st.reconcile_with_workspace(&ws);
        assert_eq!(
            st.detail_values(&ws, 0),
            ("未反映A".to_owned(), "説明A".to_owned())
        );
        assert!(st.uncommitted_draft(&ws, 1).is_none());

        // 4. Deleting OTHER skill (tail slot 3) preserves slot 0 uncommitted draft.
        assert!(st.select_slot(3, &ws));
        assert!(st.delete_selected_skill(&mut ws).is_ok());
        st.reconcile_with_workspace(&ws);
        assert_eq!(
            st.detail_values(&ws, 0),
            ("未反映A".to_owned(), "説明A".to_owned())
        );

        // 5. Deleting the slot WITH an uncommitted draft is held until resolved.
        assert!(st.select_slot(0, &ws));
        assert!(st.delete_selected_skill(&mut ws).is_err());
        assert_eq!(
            st.detail_values(&ws, 0),
            ("未反映A".to_owned(), "説明A".to_owned())
        );

        // 6. Multiple uncommitted drafts: applying one clears ONLY that one.
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "未反映C", "説明C", &ws);
        assert_eq!(st.uncommitted_draft_count(), 2);
        assert!(st.select_slot(0, &ws));
        assert!(st.apply_selected_detail(&mut ws).unwrap());
        st.reconcile_with_workspace(&ws);
        assert_eq!(st.uncommitted_draft_count(), 1);
        assert_eq!(
            st.detail_values(&ws, 2),
            ("未反映C".to_owned(), "説明C".to_owned())
        );

        // 7. Undo/Redo guard allows Undo when owning UID survives, blocks when it would vanish.
        assert!(st.guard_undo_for_uncommitted(&ws).is_ok());
        assert!(ws.undo().unwrap()); // undoes apply of slot 0; slot 2 UID still present
        st.reconcile_with_workspace(&ws);
        assert_eq!(
            st.detail_values(&ws, 2),
            ("未反映C".to_owned(), "説明C".to_owned())
        );

        // Add vacant slot 3 -> draft on slot 3 -> Undo would remove slot 3's UID -> MUST hold!
        assert!(st.select_slot(3, &ws));
        st.update_detail_draft(3, "新規D", "説明D", &ws);
        assert!(st.apply_selected_detail(&mut ws).unwrap());
        st.update_detail_draft(3, "新規D未反映", "説明D2", &ws);
        assert!(st.guard_undo_for_uncommitted(&ws).is_err());
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(st.guard_undo_for_uncommitted(&ws).is_ok());
    }

    #[test]
    fn aud_120_gui_uncommitted_blocks_close_switch_and_export_distinct_from_session_dirty() {
        let ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // Clean initial state.
        assert!(!ws.dirty());
        assert!(!st.has_gui_uncommitted_changes());
        assert!(st.gui_uncommitted_summary().is_none());

        // Name-only uncommitted edit: Session::dirty() stays false, GUI flag is true!
        assert!(st.select_slot(1, &ws));
        st.update_detail_draft(1, "名前のみ未反映", "説明A", &ws);
        assert!(!ws.dirty());
        assert!(st.has_gui_uncommitted_changes());
        assert!(st.gui_uncommitted_summary().unwrap().contains("1 件"));

        // Clear name-only edit -> clean again.
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(!st.has_gui_uncommitted_changes());

        // Description-only uncommitted edit.
        st.update_detail_draft(1, "独自技", "説明のみ変更", &ws);
        assert!(!ws.dirty());
        assert!(st.has_gui_uncommitted_changes());
        assert!(st.discard_selected_uncommitted_draft(&ws));

        // ID repair consent in progress (with draft matching).
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "修復待ち", "説明", &ws);
        let mut ws_mut = ws;
        assert!(!st.apply_selected_detail(&mut ws_mut).unwrap());
        assert!(!ws_mut.dirty());
        assert!(st.has_in_progress_confirmation());
        assert!(st.has_gui_uncommitted_changes());
        assert!(
            st.gui_uncommitted_summary()
                .unwrap()
                .contains("ID 修復同意確認中")
        );
        st.cancel_id_repair();
        assert!(st.discard_selected_uncommitted_draft(&ws_mut));
        assert!(!st.has_gui_uncommitted_changes());

        // Protected default replacement in progress.
        assert!(st.select_slot(0, &ws_mut));
        assert!(st.toggle_advanced_replace(&ws_mut).unwrap());
        assert!(st.begin_protected_replace_step1(&ws_mut).is_ok());
        assert!(!ws_mut.dirty());
        assert!(st.has_in_progress_confirmation());
        assert!(
            st.gui_uncommitted_summary()
                .unwrap()
                .contains("保護済みデフォルト置換確認中")
        );
        st.cancel_protected_replace();
        assert!(!st.has_gui_uncommitted_changes());
    }

    #[test]
    fn aud_121_pending_confirm_commits_latest_uncommitted_text_atomically() {
        let dir = temp_dir("aud-121");
        let ops = WindowsSaveOps;
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // 1. Apply pending default on slot 4, edit name WITHOUT clicking apply, then confirm directly.
        assert!(st.select_slot(4, &ws));
        assert!(st.open_catalog_dialog(&ws).is_ok());
        assert!(st.select_catalog_id("2"));
        assert!(st.apply_selected_catalog_to_slot(&mut ws).is_ok());
        let def2 = st.catalog().get_by_id("2").unwrap().clone();
        let gen_before_confirm = ws.generation();
        st.update_detail_draft(4, "仮適用最新編集", "最新説明", &ws);
        assert!(st.confirm_pending_selected(&mut ws).is_ok());
        assert_eq!(ws.skills()[4].name.as_deref(), Some("仮適用最新編集"));
        assert_eq!(ws.skills()[4].description.as_deref(), Some("最新説明"));
        assert_eq!(ws.skills()[4].kind, SkillKind::Original);
        assert!(ws.pending_default_skill(4).is_none());
        assert!(st.uncommitted_draft(&ws, 4).is_none());
        // Single atomic generation bump!
        assert_eq!(ws.generation().get(), gen_before_confirm.get() + 1);

        // Undo reverts to pending state, Redo restores confirmed Original, recovery round-trips.
        assert!(ws.undo().unwrap());
        assert!(ws.pending_default_skill(4).is_some());
        assert!(ws.redo().unwrap());
        assert_eq!(ws.skills()[4].name.as_deref(), Some("仮適用最新編集"));
        let mut store = RecoveryStore::open(dir.join("recovery")).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();
        let mut rec_ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        rec_ws.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(
            rec_ws.render_draft_bytes().unwrap(),
            ws.render_draft_bytes().unwrap()
        );

        // 2. CRLF-normalized matching catalog text confirms as Default!
        assert!(st.select_slot(5, &ws));
        assert!(st.open_catalog_dialog(&ws).is_ok());
        assert!(st.select_catalog_id("3"));
        assert!(st.apply_selected_catalog_to_slot(&mut ws).is_ok());
        let def3 = st.catalog().get_by_id("3").unwrap().clone();
        st.update_detail_draft(5, &def3.name, def3.description.replace('\n', "\r\n"), &ws);
        assert!(st.confirm_pending_selected(&mut ws).is_ok());
        assert_eq!(ws.skills()[5].kind, SkillKind::Default);
        assert_eq!(ws.skills()[5].id.as_deref(), Some(def3.id.as_str()));

        // 3. Invalid empty name on confirm keeps pending state AND uncommitted draft intact.
        assert!(st.select_slot(1, &ws));
        assert!(st.open_catalog_dialog(&ws).is_ok());
        assert!(st.select_catalog_id("4"));
        assert!(st.apply_selected_catalog_to_slot(&mut ws).is_ok());
        st.update_detail_draft(1, "", "空名テスト", &ws);
        let gen_before_fail = ws.generation();
        assert!(st.confirm_pending_selected(&mut ws).is_err());
        assert!(ws.pending_default_skill(1).is_some());
        assert!(st.uncommitted_draft(&ws, 1).is_some());
        assert_eq!(ws.generation(), gen_before_fail);

        // Re-selecting another catalog item on a slot with uncommitted draft is held.
        assert!(st.open_catalog_dialog(&ws).is_ok());
        assert!(st.select_catalog_id("5"));
        assert!(st.apply_selected_catalog_to_slot(&mut ws).is_err());
        let _ = (def2, ops);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_122_id_repair_consent_invalidates_on_change_and_matches_committed_values() {
        let mut ws = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // 1. Name change A -> open consent -> change B -> consent invalidated, confirm MUST reject!
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "変更A", "説明A", &ws);
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(matches!(
            st.id_repair_consent(),
            IdRepairConsentFlow::AwaitingConsent { slot_index: 2, .. }
        ));
        st.update_detail_draft(2, "変更B", "説明A", &ws);
        assert!(matches!(st.id_repair_consent(), IdRepairConsentFlow::Idle));
        assert!(st.confirm_id_repair(&mut ws).is_err());
        assert_eq!(ws.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);
        assert_eq!(ws.skills()[2].name.as_deref(), Some("空ID技"));

        // 2. Description-only change invalidates consent.
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        st.update_detail_draft(2, "変更B", "説明Bのみ変更", &ws);
        assert!(matches!(st.id_repair_consent(), IdRepairConsentFlow::Idle));
        assert!(st.confirm_id_repair(&mut ws).is_err());

        // 3. Reorder invalidates consent.
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(st.move_selected_skill_up(&mut ws).is_ok());
        assert!(matches!(st.id_repair_consent(), IdRepairConsentFlow::Idle));
        assert!(st.confirm_id_repair(&mut ws).is_err());

        // 4. Slot switch invalidates consent.
        assert_eq!(st.selected_slot(), Some(1));
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(st.select_slot(0, &ws));
        assert!(matches!(st.id_repair_consent(), IdRepairConsentFlow::Idle));

        // 5. Undo invalidates consent.
        assert!(st.select_slot(1, &ws));
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);
        assert!(matches!(st.id_repair_consent(), IdRepairConsentFlow::Idle));

        // 6. Confirm with exact unchanged draft succeeds ONCE; second rapid click fails!
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "確定技", "確定説明", &ws);
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(st.confirm_id_repair(&mut ws).is_ok());
        assert_eq!(ws.skills()[2].kind, SkillKind::Original);
        assert_eq!(ws.skills()[2].name.as_deref(), Some("確定技"));
        assert_eq!(ws.skills()[2].description.as_deref(), Some("確定説明"));
        assert!(st.confirm_id_repair(&mut ws).is_err());

        // 7. Cancel keeps uncommitted draft intact without repairing ID.
        let mut ws2 = SheetWorkspace::open_bytes(
            "rich.html",
            make_default_rich_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st2 = SkillTabState::new().unwrap();
        assert!(st2.select_slot(2, &ws2));
        st2.update_detail_draft(2, "キャンセル後保持", "説明", &ws2);
        assert!(!st2.apply_selected_detail(&mut ws2).unwrap());
        st2.cancel_id_repair();
        assert_eq!(ws2.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);
        assert_eq!(
            st2.detail_values(&ws2, 2),
            ("キャンセル後保持".to_owned(), "説明".to_owned())
        );
    }

    fn make_two_defaults_html() -> Vec<u8> {
        let cat = bundled_default_skill_catalog().expect("catalog");
        let def_a = cat.get_by_id("1").expect("default 1");
        let def_b = cat.get_by_id("2").expect("default 2");
        let skills_json = format!(
            r#"[
      {{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},
      {{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},
      {{"id":"sk1","name":"独自技","description":"説明A","type":"","key":""}},
      {{"id":"","name":"空ID技","description":"要修復","type":"","key":""}}
    ]"#,
            def_a.id,
            def_a.name,
            def_a.description,
            def_a.skill_type,
            def_a.key,
            def_b.id,
            def_b.name,
            def_b.description,
            def_b.skill_type,
            def_b.key
        );
        let skills_lis = format!(
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-skill-id="sk1" data-skill-name="独自技" data-skill-type="" data-skill-description="説明A">独自技</li><li data-skill-id="" data-skill-name="空ID技" data-skill-type="" data-skill-description="要修復">空ID技</li><li>&nbsp;</li><li>&nbsp;</li>"#,
            def_a.id,
            def_a.name,
            def_a.skill_type,
            def_a.description,
            def_a.name,
            def_b.id,
            def_b.name,
            def_b.skill_type,
            def_b.description,
            def_b.name
        );
        replace_json_and_skills_html(&blank_html("g3c-two-def"), &skills_json, &skills_lis)
    }

    #[test]
    fn aud_125_protected_replace_target_uid_and_content_identity_guard() {
        let orig_bytes = make_two_defaults_html();
        let orig_sha = Sha256Digest::of(&orig_bytes);
        let mut ws =
            SheetWorkspace::open_bytes("two_def.html", orig_bytes.clone(), ProcessSaveGate::new())
                .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // Prepare unrelated uncommitted draft on slot 2 (Original sk1).
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "無関係未反映", "無関係説明", &ws);

        // 1. Reorder Default A (id=1) and Default B (id=2) -> B at slot 0, A at slot 1.
        assert!(st.select_slot(0, &ws));
        assert!(st.move_selected_skill_down(&mut ws).is_ok()); // A moves 0->1, B moves 1->0
        assert!(st.select_slot(0, &ws));
        assert_eq!(ws.skills()[0].id.as_deref(), Some("2"));
        assert_eq!(ws.skills()[1].id.as_deref(), Some("1"));

        // 2. Step 1 invalidation via Undo: B Step 1 -> Undo moves A back to 0 -> advance MUST fail.
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        assert!(ws.undo().unwrap());
        assert_eq!(ws.skills()[0].id.as_deref(), Some("1"));
        assert!(
            st.advance_protected_replace_step2(
                &ws,
                ProtectedReplaceMode::InheritNameAndDescription
            )
            .is_err()
        );
        assert!(matches!(st.protected_replace(), ProtectedReplaceFlow::Idle));
        assert_eq!(ws.skills()[0].id.as_deref(), Some("1"));
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);

        // 3. Step 1 invalidation via Redo: A Step 1 -> Redo moves B back to 0 -> reconcile resets.
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        assert!(ws.redo().unwrap());
        assert_eq!(ws.skills()[0].id.as_deref(), Some("2"));
        st.reconcile_with_workspace(&ws);
        assert!(matches!(st.protected_replace(), ProtectedReplaceFlow::Idle));

        // 4. Step 2 invalidation via Undo (Inherit mode): draft text MUST survive, confirm MUST fail,
        // Default A, Session, dirty, Undo/Redo, and unrelated uncommitted draft remain untouched.
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let (_init_n, _init_d) = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::InheritNameAndDescription)
            .unwrap();
        st.update_protected_replace_draft("B置換名", "B置換説明");
        assert!(ws.undo().unwrap());
        let gen_after_undo = ws.generation();
        let dirty_after_undo = ws.dirty();
        assert_eq!(ws.skills()[0].id.as_deref(), Some("1"));
        st.reconcile_with_workspace(&ws);
        assert!(matches!(
            st.protected_replace(),
            ProtectedReplaceFlow::Step2FinalConfirm {
                draft_name,
                draft_description,
                confirmation_invalidated: true,
                invalidation_reason: Some(_),
                ..
            } if draft_name == "B置換名" && draft_description == "B置換説明"
        ));
        // Draft stays protected against overwrite while invalidated.
        st.update_protected_replace_draft("上書き不可", "上書き不可");
        assert_eq!(st.protected_replace_draft(), Some(("B置換名", "B置換説明")));
        assert!(st.has_gui_uncommitted_changes());
        let confirm_res = st.confirm_protected_replace_step2(&mut ws);
        assert!(confirm_res.is_err());
        assert_eq!(ws.skills()[0].id.as_deref(), Some("1"));
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);
        assert_eq!(ws.generation(), gen_after_undo);
        assert_eq!(ws.dirty(), dirty_after_undo);
        assert_eq!(
            st.detail_values(&ws, 2),
            ("無関係未反映".to_owned(), "無関係説明".to_owned())
        );

        // Explicit cancel resumes normal state; unrelated draft survives.
        st.cancel_protected_replace();
        assert!(matches!(st.protected_replace(), ProtectedReplaceFlow::Idle));
        assert_eq!(
            st.detail_values(&ws, 2),
            ("無関係未反映".to_owned(), "無関係説明".to_owned())
        );

        // 5. Target kind change / pending化 detection (Blank mode).
        let cat = bundled_default_skill_catalog().unwrap();
        let def3 = cat.get_by_id("3").unwrap().clone();
        if !st.advanced_replace_open() {
            assert!(st.toggle_advanced_replace(&ws).unwrap());
        }
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("A置換予定", "説明");
        ws.select_pending_default_skill(0, def3).unwrap();
        st.reconcile_with_workspace(&ws);
        assert!(matches!(
            st.protected_replace(),
            ProtectedReplaceFlow::Step2FinalConfirm {
                confirmation_invalidated: true,
                ..
            }
        ));
        assert!(st.confirm_protected_replace_step2(&mut ws).is_err());
        st.cancel_protected_replace();
        assert!(ws.undo().unwrap()); // reverts pending default back to Default A

        // 6. Target disappearance (replaced directly with Original).
        if !st.advanced_replace_open() {
            assert!(st.toggle_advanced_replace(&ws).unwrap());
        }
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("退避入力", "退避説明");
        ws.replace_default_skill_with_original(0, "外部置換", "外部", true, true)
            .unwrap();
        st.reconcile_with_workspace(&ws);
        assert!(matches!(
            st.protected_replace(),
            ProtectedReplaceFlow::Step2FinalConfirm {
                confirmation_invalidated: true,
                draft_name,
                draft_description,
                ..
            } if draft_name == "退避入力" && draft_description == "退避説明"
        ));
        assert!(st.confirm_protected_replace_step2(&mut ws).is_err());
        st.cancel_protected_replace();
        assert!(ws.undo().unwrap()); // restores Default A

        // 7. Validation failure on confirm (empty name) leaves Session, history, and draft intact.
        if !st.advanced_replace_open() {
            assert!(st.toggle_advanced_replace(&ws).unwrap());
        }
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("", "空名エラー");
        let gen_before_err = ws.generation();
        assert!(st.confirm_protected_replace_step2(&mut ws).is_err());
        assert_eq!(ws.generation(), gen_before_err);
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);
        assert_eq!(st.protected_replace_draft(), Some(("", "空名エラー")));

        // 8. Valid same-UID replacement succeeds (Blank on A, Inherit on B) and preserves slot 2 draft.
        st.update_protected_replace_draft("A正常置換", "A説明");
        assert!(st.confirm_protected_replace_step2(&mut ws).is_ok());
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("A正常置換"));
        assert!(ws.skills()[0].id.as_deref().unwrap().starts_with("sk"));
        assert_eq!(
            st.detail_values(&ws, 2),
            ("無関係未反映".to_owned(), "無関係説明".to_owned())
        );

        assert!(st.select_slot(1, &ws));
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let (bn, bd) = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::InheritNameAndDescription)
            .unwrap();
        assert!(!bn.is_empty());
        st.update_protected_replace_draft("B引継置換", bd);
        assert!(st.confirm_protected_replace_step2(&mut ws).is_ok());
        assert_eq!(ws.skills()[1].kind, SkillKind::Original);
        assert_eq!(ws.skills()[1].name.as_deref(), Some("B引継置換"));

        // 9. Existing ID repair consent flow remains non-regressed.
        assert!(st.select_slot(3, &ws));
        st.update_detail_draft(3, "修復技", "修復説明", &ws);
        assert!(!st.apply_selected_detail(&mut ws).unwrap());
        assert!(st.confirm_id_repair(&mut ws).is_ok());
        assert_eq!(ws.skills()[3].kind, SkillKind::Original);

        // Source bytes remain untouched.
        assert_eq!(Sha256Digest::of(&orig_bytes), orig_sha);
    }

    #[test]
    fn aud_126_protected_replace_step2_draft_preserved_against_competing_ops() {
        let mut ws = SheetWorkspace::open_bytes(
            "two_def.html",
            make_two_defaults_html(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st = SkillTabState::new().unwrap();

        // Prepare unrelated uncommitted draft on slot 2 (Original sk1).
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "通常未反映", "通常説明", &ws);

        // Start protected replace Step 2 on slot 0 (Default A) while Session::dirty() == false!
        assert!(st.select_slot(0, &ws));
        assert!(!ws.dirty());
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("編集中置換名", "編集中置換説明");
        assert!(st.has_gui_uncommitted_changes());
        assert!(
            st.gui_uncommitted_summary()
                .unwrap()
                .contains("保護済みデフォルト置換確認中")
        );

        // Competing operations MUST hold/reject with Japanese notice and preserve BOTH drafts!
        assert!(!st.select_slot(1, &ws));
        assert!(st.last_feedback().unwrap().0.contains("保留"));
        assert!(st.select_next_slot(&ws).is_none());
        assert_eq!(st.select_prev_slot(&ws), Some(0)); // already 0, stays on 0 (no-op)
        assert!(st.move_selected_skill_up(&mut ws).is_err());
        assert!(st.move_selected_skill_down(&mut ws).is_err());
        assert!(st.delete_selected_skill(&mut ws).is_err());
        assert!(st.open_catalog_dialog(&ws).is_err());
        assert!(st.apply_selected_catalog_to_slot(&mut ws).is_err());
        assert!(st.toggle_advanced_replace(&ws).is_err());
        assert!(st.guard_undo_for_uncommitted(&ws).is_err());
        assert!(st.guard_redo_for_uncommitted(&ws).is_err());
        assert!(st.begin_protected_replace_step1(&ws).is_err());
        assert!(st.cancel_pending_selected(&mut ws).is_err());

        // IME composing guard blocks confirm while preserving Step 2 draft.
        ws.begin_ime_for_target(
            ImeCompositionSource::MainSkillReplaceName,
            ImeEditTarget::SkillReplaceName(0),
            "へんかん",
        );
        assert!(st.confirm_protected_replace_step2(&mut ws).is_err());
        let _ = ws.end_ime_for_source(ImeCompositionSource::MainSkillReplaceName);

        assert!(matches!(
            st.protected_replace(),
            ProtectedReplaceFlow::Step2FinalConfirm {
                draft_name,
                draft_description,
                confirmation_invalidated: false,
                ..
            } if draft_name == "編集中置換名" && draft_description == "編集中置換説明"
        ));
        assert_eq!(
            st.detail_values(&ws, 2),
            ("通常未反映".to_owned(), "通常説明".to_owned())
        );

        // After explicit cancel, competing operations resume normally and unrelated draft survives.
        st.cancel_protected_replace();
        assert!(matches!(st.protected_replace(), ProtectedReplaceFlow::Idle));
        assert!(st.select_slot(1, &ws));
        assert_eq!(st.selected_slot(), Some(1));
        assert!(st.guard_undo_for_uncommitted(&ws).is_ok());
        assert!(st.guard_redo_for_uncommitted(&ws).is_ok());
        assert!(st.open_catalog_dialog(&ws).is_ok());
        st.close_catalog_dialog();
        assert_eq!(
            st.detail_values(&ws, 2),
            ("通常未反映".to_owned(), "通常説明".to_owned())
        );
    }

    #[test]
    fn aud_128_same_uid_kind_transition_and_uncommitted_draft_guard() {
        let orig_bytes = make_two_defaults_html();
        let orig_sha = Sha256Digest::of(&orig_bytes);
        let mut ws =
            SheetWorkspace::open_bytes("two_def.html", orig_bytes.clone(), ProcessSaveGate::new())
                .unwrap();
        let mut st = SkillTabState::new().unwrap();

        let def_a_name = ws.skills()[0].name.clone().unwrap();
        let def_a_desc = ws.skills()[0].description.clone().unwrap();
        let slot0_uid = ws.skill_slot_uid(0).unwrap();

        // Keep an unrelated uncommitted draft on slot 2 (Original sk1) throughout.
        assert!(st.select_slot(2, &ws));
        st.update_detail_draft(2, "無関係未反映", "無関係説明", &ws);

        // 1. Default A -> 2-step protected replace -> Original B (same UID) -> uncommitted edit.
        assert!(st.select_slot(0, &ws));
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("置換後B", "置換後説明B");
        assert!(st.confirm_protected_replace_step2(&mut ws).is_ok());
        assert_eq!(ws.skill_slot_uid(0), Some(slot0_uid));
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("置換後B"));

        // Uncommitted detail edit on Original B.
        st.update_detail_draft(0, "未反映B", "未反映説明B", &ws);
        let gen_before_undo = ws.generation();
        let dirty_before_undo = ws.dirty();

        // Undo would revert same UID Original B -> saved Default A: MUST be held with Japanese msg!
        let err = st
            .guard_undo_for_uncommitted(&ws)
            .expect_err("AUD-128: Undo changing same-UID kind to Default must be held");
        assert!(err.contains("保留"), "unexpected hold message: {err}");
        assert_eq!(ws.generation(), gen_before_undo);
        assert_eq!(ws.dirty(), dirty_before_undo);
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("置換後B"));
        assert_eq!(
            st.detail_values(&ws, 0),
            ("未反映B".to_owned(), "未反映説明B".to_owned())
        );
        assert_eq!(
            st.detail_values(&ws, 2),
            ("無関係未反映".to_owned(), "無関係説明".to_owned())
        );

        // 2. Defense-in-depth if ws.undo() ran directly leaving a stale same-UID draft on Default A.
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);
        assert_eq!(ws.skill_slot_uid(0), Some(slot0_uid));
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);
        // Read-only detail display must show real Session Default A, NOT stale uncommitted B.
        assert_eq!(
            st.detail_values(&ws, 0),
            (def_a_name.clone(), def_a_desc.clone())
        );
        assert!(
            st.row_summary(&ws, 0).unwrap().has_uncommitted_draft,
            "stale same-UID draft must stay flagged so user can explicitly discard it"
        );
        // Starting protected replacement while a same-UID draft exists must be rejected without dropping draft.
        assert!(st.toggle_advanced_replace(&ws).unwrap());
        assert!(
            st.begin_protected_replace_step1(&ws).is_err(),
            "AUD-128: protected replace start must reject when same-UID uncommitted draft exists"
        );
        assert!(st.row_summary(&ws, 0).unwrap().has_uncommitted_draft);
        // Explicit discard clears ONLY slot 0 draft; unrelated slot 2 draft stays intact.
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(!st.row_summary(&ws, 0).unwrap().has_uncommitted_draft);
        assert_eq!(
            st.detail_values(&ws, 2),
            ("無関係未反映".to_owned(), "無関係説明".to_owned())
        );

        // 3. Direct Step 2 confirm conflict check: if a same-UID draft appears before confirm, reject without loss.
        assert!(st.begin_protected_replace_step1(&ws).is_ok());
        let _ = st
            .advance_protected_replace_step2(&ws, ProtectedReplaceMode::Blank)
            .unwrap();
        st.update_protected_replace_draft("再置換名", "再置換説明");
        st.update_detail_draft(0, "競合未反映", "競合説明", &ws);
        let gen_before_conf = ws.generation();
        assert!(
            st.confirm_protected_replace_step2(&mut ws).is_err(),
            "AUD-128: Step 2 confirm must reject when same-UID uncommitted draft exists"
        );
        assert_eq!(ws.generation(), gen_before_conf);
        assert_eq!(ws.skills()[0].kind, SkillKind::Default);
        assert!(st.row_summary(&ws, 0).unwrap().has_uncommitted_draft);
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(st.confirm_protected_replace_step2(&mut ws).is_ok());
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("再置換名"));

        // 4. Same-UID editability change on Redo: Original -> apply_default_skill (Default) -> Undo -> draft -> Redo held.
        let cat = bundled_default_skill_catalog().unwrap();
        let def3 = cat.get_by_id("3").unwrap().clone();
        assert!(st.select_slot(2, &ws));
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(ws.apply_default_skill(2, def3.clone()).is_ok());
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);
        assert_eq!(ws.skills()[2].kind, SkillKind::Original);
        st.update_detail_draft(2, "redo前未反映", "説明", &ws);
        assert!(
            st.guard_redo_for_uncommitted(&ws).is_err(),
            "AUD-128: Redo changing Original -> Default on same UID must be held"
        );
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(st.guard_redo_for_uncommitted(&ws).is_ok());
        assert!(ws.redo().unwrap());
        assert_eq!(ws.skills()[2].kind, SkillKind::Default);
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);

        // 5. Same-UID kind change on Redo: Original -> middle delete (EmptySlot) -> Undo -> draft -> Redo held.
        assert!(ws.delete_skill(2).is_ok());
        assert_eq!(ws.skills()[2].kind, SkillKind::EmptySlot);
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);
        st.update_detail_draft(2, "削除redo前未反映", "説明", &ws);
        assert!(
            st.guard_redo_for_uncommitted(&ws).is_err(),
            "AUD-128: Redo changing Original -> EmptySlot on same UID must be held"
        );
        assert!(st.discard_selected_uncommitted_draft(&ws));
        assert!(ws.redo().unwrap());
        assert!(ws.undo().unwrap());
        st.reconcile_with_workspace(&ws);

        // 6. Pending Default + history ops (saved Default -> pending, and Original -> pending).
        let mut ws_p = SheetWorkspace::open_bytes(
            "two_def_p.html",
            orig_bytes.clone(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut st_p = SkillTabState::new().unwrap();
        assert!(st_p.select_slot(0, &ws_p));
        assert!(ws_p.select_pending_default_skill(0, def3.clone()).is_ok());
        // No uncommitted draft -> Undo/Redo succeed cleanly.
        assert!(st_p.guard_undo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.undo().unwrap());
        assert!(st_p.guard_redo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.redo().unwrap());
        // With uncommitted draft on pending Default -> Undo back to saved Default is held.
        st_p.update_detail_draft(0, "pending未反映", "説明", &ws_p);
        assert!(
            st_p.guard_undo_for_uncommitted(&ws_p).is_err(),
            "AUD-128: Undo from pending Default back to saved Default with draft must be held"
        );
        assert!(st_p.discard_selected_uncommitted_draft(&ws_p));
        assert!(st_p.guard_undo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.undo().unwrap());

        // Original -> pending Default -> uncommitted draft -> Undo back to Original is held.
        assert!(st_p.select_slot(2, &ws_p));
        assert!(ws_p.select_pending_default_skill(2, def3.clone()).is_ok());
        st_p.update_detail_draft(2, "orig_pending未反映", "説明", &ws_p);
        assert!(
            st_p.guard_undo_for_uncommitted(&ws_p).is_err(),
            "AUD-128: Undo changing pending state on same UID with draft must be held"
        );
        assert!(st_p.discard_selected_uncommitted_draft(&ws_p));
        assert!(st_p.guard_undo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.undo().unwrap());

        // 7. Normal reorder preserves uncommitted draft across Undo/Redo, and unrelated draft does not block slot 0 ops.
        st_p.update_detail_draft(2, "並替保持", "並替説明", &ws_p);
        assert!(st_p.move_selected_skill_up(&mut ws_p).is_ok()); // slot 2 -> slot 1
        assert!(st_p.guard_undo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.undo().unwrap());
        st_p.reconcile_with_workspace(&ws_p);
        assert_eq!(
            st_p.detail_values(&ws_p, 2),
            ("並替保持".to_owned(), "並替説明".to_owned())
        );
        assert!(st_p.guard_redo_for_uncommitted(&ws_p).is_ok());
        assert!(ws_p.redo().unwrap());
        st_p.reconcile_with_workspace(&ws_p);
        assert_eq!(
            st_p.detail_values(&ws_p, 1),
            ("並替保持".to_owned(), "並替説明".to_owned())
        );
        // Unrelated draft on slot 1 (Original) must NOT interfere with slot 0 protected replace.
        assert!(st_p.select_slot(0, &ws_p));
        assert!(st_p.toggle_advanced_replace(&ws_p).unwrap());
        assert!(st_p.begin_protected_replace_step1(&ws_p).is_ok());
        let _ = st_p
            .advance_protected_replace_step2(&ws_p, ProtectedReplaceMode::Blank)
            .unwrap();
        st_p.update_protected_replace_draft("非干渉置換", "説明");
        assert!(st_p.confirm_protected_replace_step2(&mut ws_p).is_ok());
        assert!(st_p.guard_undo_for_uncommitted(&ws_p).is_ok());
        assert_eq!(
            st_p.detail_values(&ws_p, 1),
            ("並替保持".to_owned(), "並替説明".to_owned())
        );

        // 8. Source bytes untouched.
        assert_eq!(Sha256Digest::of(&orig_bytes), orig_sha);
    }
}
