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

use sheet_core::{
    CoreError, DefaultSkillCatalog, DefaultSkillRecord, SkillKind, bundled_default_skill_catalog,
};

use crate::g2_editor::SheetWorkspace;

/// Canonical skill type filters for the bundled 96-entry default skill catalog.
pub const DEFAULT_SKILL_TYPES: [&str; 3] = ["肉体", "精神", "社会"];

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

/// Explicit 2-step confirmation state machine for replacing a saved protected `Default` skill.
/// Unpersisted pending catalog selections never use this flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProtectedReplaceFlow {
    #[default]
    Idle,
    Step1ChooseMode {
        slot_index: usize,
    },
    Step2FinalConfirm {
        slot_index: usize,
        mode: ProtectedReplaceMode,
        draft_name: String,
        draft_description: String,
        first_confirmed: bool,
    },
}

/// Explicit consent state for repairing an `OriginalNeedsIdRepair` skill's ID on edit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum IdRepairConsentFlow {
    #[default]
    Idle,
    AwaitingConsent {
        slot_index: usize,
        draft_name: String,
        draft_description: String,
        reason: String,
    },
}

/// Pure UI state model for Tab 3 (Skills), kept independent of GPUI window handles.
pub struct SkillTabState {
    catalog: DefaultSkillCatalog,
    selected_slot: Option<usize>,
    uncommitted_drafts: BTreeMap<usize, SkillDetailDraft>,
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

    pub fn uncommitted_draft(&self, slot_index: usize) -> Option<&SkillDetailDraft> {
        self.uncommitted_drafts.get(&slot_index)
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

    /// Builds the read-only master list rows using slot position only (never ID or name).
    pub fn row_summaries(&self, ws: &SheetWorkspace) -> Vec<SkillRowSummary> {
        let total = ws.total_skill_slot_count();
        let skills = ws.skills();
        let baseline = ws.session().verified_baseline().sheet();
        let base_skills = baseline.skills();
        let draft = ws.session().draft();

        let mut rows = Vec::with_capacity(total);
        for slot_index in 0..total {
            let has_uncommitted_draft = self.uncommitted_drafts.contains_key(&slot_index);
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
    /// for `slot_index` (uncommitted buffer if present, otherwise current `Session` value).
    pub fn detail_values(&self, ws: &SheetWorkspace, slot_index: usize) -> (String, String) {
        if let Some(d) = self.uncommitted_drafts.get(&slot_index) {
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

    /// Explains why the currently selected slot cannot be directly edited, if applicable.
    pub fn detail_readonly_reason(
        &self,
        ws: &SheetWorkspace,
        slot_index: usize,
    ) -> Option<&'static str> {
        if let Some(reason) = ws.skills_readonly_reason() {
            return Some(reason);
        }
        if ws.is_ime_composing() {
            return Some("日本語 IME 変換中のため変更を反映できません。");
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

    /// Returns `true` when the selected slot accepts direct text edits in the detail pane.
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
            self.selected_slot = Some(slot_index);
            self.clear_transient_confirmations();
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

    /// Reconciles UI selection and transient flows after Undo/Redo/delete/reorder/recovery.
    pub fn reconcile_with_workspace(&mut self, ws: &SheetWorkspace, clear_uncommitted: bool) {
        let total = ws.total_skill_slot_count();
        if total == 0 {
            self.selected_slot = None;
        } else if let Some(sel) = self.selected_slot {
            if sel >= total {
                self.selected_slot = Some(total - 1);
            }
        } else {
            self.selected_slot = Some(0);
        }
        if clear_uncommitted {
            self.uncommitted_drafts.clear();
            self.clear_transient_confirmations();
        } else {
            let valid_len = total;
            self.uncommitted_drafts.retain(|&idx, _| idx < valid_len);
            if let ProtectedReplaceFlow::Step1ChooseMode { slot_index }
            | ProtectedReplaceFlow::Step2FinalConfirm { slot_index, .. } =
                &self.protected_replace
                && (*slot_index >= ws.skills().len()
                    || ws.skills()[*slot_index].kind != SkillKind::Default
                    || ws.pending_default_skill(*slot_index).is_some())
            {
                self.protected_replace = ProtectedReplaceFlow::Idle;
                self.advanced_replace_open = false;
            }
            if let IdRepairConsentFlow::AwaitingConsent { slot_index, .. } = &self.id_repair_consent
                && (*slot_index >= ws.skills().len()
                    || ws.skills()[*slot_index].kind != SkillKind::OriginalNeedsIdRepair)
            {
                self.id_repair_consent = IdRepairConsentFlow::Idle;
            }
        }
    }

    /// Updates ONLY the uncommitted detail buffer for `slot_index` (never touches `Session`).
    pub fn update_detail_draft(
        &mut self,
        slot_index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        ws: &SheetWorkspace,
    ) {
        if slot_index >= ws.total_skill_slot_count() {
            return;
        }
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
            self.uncommitted_drafts.remove(&slot_index);
        } else {
            self.uncommitted_drafts
                .insert(slot_index, SkillDetailDraft { name, description });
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

        if let Some(snap) = ws.skills().get(slot_index).cloned() {
            if ws.pending_default_skill(slot_index).is_some() {
                ws.edit_pending_default_skill(slot_index, name, description)
                    .map_err(|e| self.set_err(format!("仮適用スキルを更新できません: {e}")))?;
                self.uncommitted_drafts.remove(&slot_index);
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
                    let reason = if snap.id.as_deref().is_none_or(str::is_empty) {
                        "このスキルは空 ID のため、編集するには新しい skN への ID 修復同意が必要です。"
                    } else {
                        "このスキルは重複 ID のため、編集するには新しい skN への ID 修復同意が必要です。"
                    };
                    self.id_repair_consent = IdRepairConsentFlow::AwaitingConsent {
                        slot_index,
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
                    self.uncommitted_drafts.remove(&slot_index);
                    self.set_ok(format!(
                        "枠 {} のオリジナルスキルを更新しました。",
                        slot_index + 1
                    ));
                    return Ok(true);
                }
                SkillKind::EmptySlot => {
                    ws.edit_empty_skill(slot_index, name, description)
                        .map_err(|e| self.set_err(format!("空スロットへ登録できません: {e}")))?;
                    self.uncommitted_drafts.remove(&slot_index);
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
        self.uncommitted_drafts.remove(&slot_index);
        self.set_ok(format!(
            "枠 {} の未使用枠へオリジナルスキルを追加しました。",
            slot_index + 1
        ));
        Ok(true)
    }

    // --- ID Repair Consent Flow ---

    pub fn confirm_id_repair(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため ID 修復を確定できません。変換を確定または取り消してください。",
            ));
        }
        let IdRepairConsentFlow::AwaitingConsent {
            slot_index,
            draft_name,
            draft_description,
            ..
        } = self.id_repair_consent.clone()
        else {
            return Err(self.set_err("ID 修復の確認待ち状態ではありません。"));
        };
        if ws
            .skills()
            .get(slot_index)
            .is_none_or(|s| s.kind != SkillKind::OriginalNeedsIdRepair)
        {
            self.id_repair_consent = IdRepairConsentFlow::Idle;
            return Err(self.set_err("対象スキルが要 ID 修復状態ではありません。"));
        }
        ws.edit_original_skill(slot_index, draft_name, draft_description, true)
            .map_err(|e| self.set_err(format!("ID 修復と更新に失敗しました: {e}")))?;
        self.id_repair_consent = IdRepairConsentFlow::Idle;
        self.uncommitted_drafts.remove(&slot_index);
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
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        let is_saved_default = ws
            .skills()
            .get(slot_index)
            .is_some_and(|s| s.kind == SkillKind::Default)
            && ws.pending_default_skill(slot_index).is_none();
        if !is_saved_default {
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
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        let is_saved_default = ws
            .skills()
            .get(slot_index)
            .is_some_and(|s| s.kind == SkillKind::Default)
            && ws.pending_default_skill(slot_index).is_none();
        if !is_saved_default {
            return Err(self.set_err("対象は保護済みの既保存デフォルトスキルではありません。"));
        }
        self.protected_replace = ProtectedReplaceFlow::Step1ChooseMode { slot_index };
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
        let ProtectedReplaceFlow::Step1ChooseMode { slot_index } = self.protected_replace else {
            return Err(self.set_err("1 段階目の確認が完了していません。"));
        };
        if self.selected_slot != Some(slot_index) {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            return Err(self.set_err("選択枠が切り替わったため置換確認を中止しました。"));
        }
        let Some(snap) = ws.skills().get(slot_index) else {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            return Err(self.set_err("対象枠が見つかりません。"));
        };
        if snap.kind != SkillKind::Default || ws.pending_default_skill(slot_index).is_some() {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            return Err(self.set_err("対象は保護済みの既保存デフォルトスキルではありません。"));
        }
        let (draft_name, draft_description) = match mode {
            ProtectedReplaceMode::Blank => (String::new(), String::new()),
            ProtectedReplaceMode::InheritNameAndDescription => (
                snap.name.clone().unwrap_or_default(),
                snap.description.clone().unwrap_or_default(),
            ),
        };
        self.protected_replace = ProtectedReplaceFlow::Step2FinalConfirm {
            slot_index,
            mode,
            draft_name: draft_name.clone(),
            draft_description: draft_description.clone(),
            first_confirmed: true,
        };
        Ok((draft_name, draft_description))
    }

    pub fn update_protected_replace_draft(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
    ) {
        if let ProtectedReplaceFlow::Step2FinalConfirm {
            draft_name,
            draft_description,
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
        let ProtectedReplaceFlow::Step2FinalConfirm {
            slot_index,
            draft_name,
            draft_description,
            first_confirmed,
            ..
        } = self.protected_replace.clone()
        else {
            return Err(self.set_err("2 段階確認が完了していません。"));
        };
        if !first_confirmed || self.selected_slot != Some(slot_index) {
            self.protected_replace = ProtectedReplaceFlow::Idle;
            return Err(self.set_err("1 段階確認および選択枠の一致が必要です。"));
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
        self.uncommitted_drafts.remove(&slot_index);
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
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("適用先のスキル枠を選択してください。"));
        };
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
        self.uncommitted_drafts.remove(&slot_index);
        self.clear_transient_confirmations();
        self.set_ok(format!(
            "枠 {} に「{name}」を仮適用しました（保存前は名前・説明を編集できます）。",
            slot_index + 1
        ));
        Ok(())
    }

    pub fn confirm_pending_selected(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため仮適用を確定できません。"));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        ws.confirm_pending_default_skill(slot_index)
            .map_err(|e| self.set_err(format!("仮適用を確定できません: {e}")))?;
        self.uncommitted_drafts.remove(&slot_index);
        self.set_ok(format!("枠 {} の仮適用を確定しました。", slot_index + 1));
        Ok(())
    }

    pub fn cancel_pending_selected(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中のため仮適用を取り消せません。"));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("スキル枠が選択されていません。"));
        };
        ws.cancel_pending_default_skill(slot_index)
            .map_err(|e| self.set_err(format!("仮適用を取り消せません: {e}")))?;
        self.uncommitted_drafts.remove(&slot_index);
        self.clear_transient_confirmations();
        self.set_ok(format!(
            "枠 {} の仮適用を取り消し、元の状態へ復元しました。",
            slot_index + 1
        ));
        Ok(())
    }

    // --- Delete & Reorder ---

    /// Deletes the selected skill slot (middle -> explicit `EmptySlot`, tail -> vacant slot).
    /// Never compacts remaining skill slots.
    pub fn delete_selected_skill(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のためスキルを削除できません。変換を確定または取り消してください。",
            ));
        }
        if let Some(reason) = ws.skills_readonly_reason() {
            return Err(self.set_err(reason));
        }
        let Some(slot_index) = self.selected_slot else {
            return Err(self.set_err("削除するスキル枠が選択されていません。"));
        };
        if slot_index >= ws.skills().len() {
            return Err(self.set_err("未使用枠は削除できません。"));
        }
        let was_tail = slot_index + 1 == ws.skills().len();
        ws.delete_skill(slot_index)
            .map_err(|e| self.set_err(format!("スキルを削除できません: {e}")))?;
        self.uncommitted_drafts.clear();
        self.clear_transient_confirmations();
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
        self.uncommitted_drafts.clear();
        self.clear_transient_confirmations();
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
        self.uncommitted_drafts.clear();
        self.clear_transient_confirmations();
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
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
        assert!(state.row_summary(&ws, 1).unwrap().changed);
        assert!(!state.row_summary(&ws, 1).unwrap().has_uncommitted_draft);
        assert_eq!(ws.skills()[1].name.as_deref(), Some("編集中<>&\"'"));

        // Populate EmptySlot (index 3) and two contiguous vacant slots (4, 5).
        assert!(state.select_slot(3, &ws));
        state.update_detail_draft(3, "空枠埋め", "説明3", &ws);
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
        assert_eq!(ws.skills()[3].name.as_deref(), Some("空枠埋め"));

        assert!(state.select_slot(4, &ws));
        state.update_detail_draft(4, "新規1", "説明4", &ws);
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
        assert_eq!(ws.skills().len(), 5);
        assert_eq!(
            state.row_summary(&ws, 5).unwrap().category,
            SkillSlotCategory::VacantNext
        );

        assert!(state.select_slot(5, &ws));
        state.update_detail_draft(5, "新規2", "説明5", &ws);
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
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
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
        assert_eq!(ws.skills()[4].kind, SkillKind::Default);

        // Editing pending default text converts to Original without 2-step confirmation.
        state.update_detail_draft(4, "仮適用から改変", "独自説明", &ws);
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), true);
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
        assert_eq!(state.toggle_advanced_replace(&ws).unwrap(), true);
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
        assert_eq!(state.toggle_advanced_replace(&ws).unwrap(), true);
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
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), false);
        assert_eq!(ws.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);
        assert!(matches!(
            state.id_repair_consent(),
            IdRepairConsentFlow::AwaitingConsent { slot_index: 2, .. }
        ));
        state.cancel_id_repair();
        assert_eq!(ws.skills()[2].kind, SkillKind::OriginalNeedsIdRepair);

        // Confirm repair -> save -> Undo MUST fail with AUD-72 Japanese guidance!
        assert_eq!(state.apply_selected_detail(&mut ws).unwrap(), false);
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

        assert_eq!(ws.undo().unwrap(), true);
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
        assert_eq!(ws.redo().unwrap(), true);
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
        assert_eq!(state.undo_blocked_check(&mut ws), false);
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
}
