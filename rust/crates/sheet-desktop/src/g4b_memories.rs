// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G4b pure state model for Tab 5 (Memories editor).
//!
//! Editing semantics and `AUD-147` preservation eligibility stay strictly in `sheet-core` and
//! `sheet-app::Session`. This module manages only UI selection, `(memory_uid, origin_uid,
//! committed_record_snapshot)`-bound uncommitted detail buffers, tag editing state, confirmation
//! and conflict flows, indirect-push pre-action notices derived from `Session::can_move_memory`,
//! IME commit-Enter suppression, Undo/Redo uncommitted guards, and user-facing feedback.
//!
//! Internal identifiers (`memory_uid`, `origin_uid`) are strictly ephemeral and are NEVER
//! serialized to HTML, JSON, or `SSSE-DRAFT-2`.

use std::collections::BTreeMap;

use sheet_app::MemoryHistorySlotSummary;
use sheet_core::{MAX_MEMORIES, MemoryPreservationIssue, MemoryPreservationReport, MemoryRecord};

use crate::g2_editor::SheetWorkspace;

/// Recommended (non-blocking) character count guideline for memory text fields.
/// Values above this limit display a warning state but are never truncated or rejected.
pub const MEMORY_TEXT_GUIDELINE_CHARS: usize = 1000;

/// Number of leading memory slots (`0..6`) mirrored to HTML `ul#memories-value > li`.
pub const MEMORY_HTML_DISPLAY_LIMIT: usize = 6;

/// Formats a memory text field counter as `"{chars} / 1000（目安）"` together with whether the
/// recommended guideline has been exceeded. Never truncates or blocks save.
pub fn format_memory_char_count(text: &str) -> (String, bool) {
    let chars = text.chars().count();
    (
        format!("{chars} / {MEMORY_TEXT_GUIDELINE_CHARS}（目安）"),
        chars > MEMORY_TEXT_GUIDELINE_CHARS,
    )
}

/// Formats a tag for display while making empty strings explicit (`"（空文字）"`).
pub fn format_tag_display(tag: &str) -> String {
    if tag.is_empty() {
        "（空文字）".to_owned()
    } else {
        tag.to_owned()
    }
}

/// Formats a memory title for list/confirmation display.
pub fn format_memory_title_display(record: &MemoryRecord) -> String {
    if record.is_placeholder {
        "［空白保持枠］".to_owned()
    } else if record.title.is_empty() {
        "（タイトル未設定）".to_owned()
    } else {
        record.title.clone()
    }
}

/// Formats a memory ID for list/detail display.
pub fn format_memory_id_display(record: &MemoryRecord) -> String {
    if record.is_placeholder {
        "—".to_owned()
    } else if record.id.is_empty() {
        "（IDなし）".to_owned()
    } else {
        record.id.clone()
    }
}

/// Summarizes a single `AUD-147` preservation issue in concise Japanese for badges and banners.
pub fn summarize_preservation_issue_ja(issue: &MemoryPreservationIssue) -> String {
    match issue {
        MemoryPreservationIssue::ExtraAttrCountExceeded { count, max } => {
            format!("未知 HTML 属性数が上限超過（{count} / {max} 件）")
        }
        MemoryPreservationIssue::ExtraAttrNameTooLong { name_len, max } => {
            format!("未知 HTML 属性名が長すぎます（{name_len} / {max} B）")
        }
        MemoryPreservationIssue::ExtraAttrValueTooLong { value_len, max } => {
            format!("未知 HTML 属性値が長すぎます（{value_len} / {max} B）")
        }
        MemoryPreservationIssue::UnsafeOrDisallowedHtmlAttr { name } => {
            format!("安全上または予約済みの HTML 属性 '{name}'")
        }
        MemoryPreservationIssue::DuplicateHtmlAttr { name } => {
            format!("重複した HTML 属性 '{name}'")
        }
        MemoryPreservationIssue::RawJsonSizeExceeded { bytes, max } => {
            format!("思い出 JSON サイズが上限超過（{bytes} / {max} B）")
        }
        MemoryPreservationIssue::InvalidRawJson { reason } => {
            format!("思い出 JSON が不正または重複キーあり（{reason}）")
        }
    }
}

fn summarize_preservation_report_issues(report: Option<&MemoryPreservationReport>) -> Vec<String> {
    match report {
        Some(MemoryPreservationReport::Unpreservable { issues }) => {
            issues.iter().map(summarize_preservation_issue_ja).collect()
        }
        _ => Vec::new(),
    }
}

/// Storage/display zone determined strictly by slot position (`0..6` vs `6..`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemorySlotZone {
    HtmlDisplay,
    JsonOnly,
}

impl MemorySlotZone {
    pub const fn from_slot_index(slot_index: usize) -> Self {
        if slot_index < MEMORY_HTML_DISPLAY_LIMIT {
            Self::HtmlDisplay
        } else {
            Self::JsonOnly
        }
    }

    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::HtmlDisplay => "[表示枠]",
            Self::JsonOnly => "[JSONのみ]",
        }
    }
}

/// Which of the 5 editable memory text fields is being updated in the uncommitted draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryTextField {
    Title,
    Summary,
    Location,
    Intent,
    Outcome,
}

/// GUI-only uncommitted detail buffer bound to `(memory_uid, origin_uid, committed_record_snapshot)`
/// so Undo/Redo, reorders, and placeholder recreation can never silently overwrite or mis-route
/// edits onto a different memory (`AUD-119` / `AUD-139` / `AUD-148`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundMemoryDetailDraft {
    pub memory_uid: u64,
    pub origin_uid: u64,
    pub committed_record_snapshot: MemoryRecord,
    pub title: String,
    pub summary: String,
    pub location: String,
    pub intent: String,
    pub outcome: String,
    pub tags: Vec<String>,
    /// GUI-only selected tag index for this memory (`AUD-148`). Never serialized.
    pub selected_tag_index: Option<usize>,
    /// GUI-only baseline text in the tag input box when editing/adding started (`AUD-148`).
    pub tag_input_baseline: String,
    /// GUI-only current text in the tag input box for this memory (`AUD-148`).
    pub tag_input_text: String,
    /// `true` iff `tag_input_text != tag_input_baseline` (including `"t1" -> ""`, `AUD-148`).
    pub tag_input_dirty: bool,
    pub has_conflict: bool,
    pub conflict_reason: Option<String>,
}

impl BoundMemoryDetailDraft {
    pub fn from_summary(summary: &MemoryHistorySlotSummary) -> Self {
        Self {
            memory_uid: summary.memory_uid,
            origin_uid: summary.origin_uid,
            committed_record_snapshot: summary.record.clone(),
            title: summary.record.title.clone(),
            summary: summary.record.summary.clone(),
            location: summary.record.location.clone(),
            intent: summary.record.intent.clone(),
            outcome: summary.record.outcome.clone(),
            tags: summary.record.tags.clone(),
            selected_tag_index: None,
            tag_input_baseline: String::new(),
            tag_input_text: String::new(),
            tag_input_dirty: false,
            has_conflict: false,
            conflict_reason: None,
        }
    }

    /// Returns `true` only when `summary` matches the exact owning slot UID, origin UID, and
    /// committed record snapshot captured when editing began.
    pub fn matches_committed(&self, summary: &MemoryHistorySlotSummary) -> bool {
        self.memory_uid == summary.memory_uid
            && self.origin_uid == summary.origin_uid
            && self.committed_record_snapshot == summary.record
    }

    /// Returns `true` when any committed record field or tag differs from `committed_record_snapshot`.
    pub fn has_record_edits(&self) -> bool {
        self.title != self.committed_record_snapshot.title
            || self.summary != self.committed_record_snapshot.summary
            || self.location != self.committed_record_snapshot.location
            || self.intent != self.committed_record_snapshot.intent
            || self.outcome != self.committed_record_snapshot.outcome
            || self.tags != self.committed_record_snapshot.tags
    }

    /// Returns `true` when any editable field, tag, OR uncommitted tag-input box text differs from
    /// its baseline (`AUD-148`).
    pub fn is_modified_from_committed(&self) -> bool {
        self.has_record_edits() || self.tag_input_dirty
    }

    pub fn text_field(&self, field: MemoryTextField) -> &str {
        match field {
            MemoryTextField::Title => &self.title,
            MemoryTextField::Summary => &self.summary,
            MemoryTextField::Location => &self.location,
            MemoryTextField::Intent => &self.intent,
            MemoryTextField::Outcome => &self.outcome,
        }
    }

    pub fn set_text_field(&mut self, field: MemoryTextField, value: String) {
        match field {
            MemoryTextField::Title => self.title = value,
            MemoryTextField::Summary => self.summary = value,
            MemoryTextField::Location => self.location = value,
            MemoryTextField::Intent => self.intent = value,
            MemoryTextField::Outcome => self.outcome = value,
        }
    }
}

/// Read-only view model for one row in the Tab 5 master list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRowSummary {
    pub slot_index: usize,
    pub memory_uid: u64,
    pub origin_uid: u64,
    pub zone: MemorySlotZone,
    pub is_placeholder: bool,
    pub title_display: String,
    pub id_display: String,
    pub changed_from_baseline: bool,
    pub has_uncommitted_draft: bool,
    pub has_conflict: bool,
    pub preservation_issues: Vec<String>,
    pub is_preservation_restricted: bool,
}

/// Operation eligibility derived EXCLUSIVELY from `SheetWorkspace` / `Session` single-source
/// `AUD-147` checks (never re-implements preservation eligibility rules in GUI code).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryActionEligibility {
    pub can_remove: Result<(), String>,
    pub can_replace_placeholder: Result<(), String>,
    pub can_move_up: Result<(), String>,
    pub can_move_down: Result<(), String>,
    pub indirect_push_notice_up: Option<String>,
    pub indirect_push_notice_down: Option<String>,
}

/// Pending action deferred while an uncommitted-draft conflict confirmation is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingMemoryConflictAction {
    Delete {
        origin_uid: u64,
        slot_index: usize,
    },
    ReplaceWithPlaceholder {
        origin_uid: u64,
        slot_index: usize,
    },
    ConvertToNormal {
        origin_uid: u64,
        slot_index: usize,
    },
    Move {
        origin_uid: u64,
        from_pos: usize,
        to_pos: usize,
    },
    Apply,
    Undo,
    Redo,
}

/// Immutable snapshot captured when opening a confirmation or conflict flow (`AUD-150`).
/// Re-verified immediately before executing any mutating confirmation action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryConfirmSnapshot {
    pub memory_uid: u64,
    pub origin_uid: u64,
    pub slot_index: usize,
    pub is_placeholder: bool,
    pub committed_record: MemoryRecord,
    pub draft_snapshot: Option<BoundMemoryDetailDraft>,
}

/// Esc-dismissible confirmation / conflict state machine for Tab 5.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MemoryConfirmFlow {
    #[default]
    None,
    Delete {
        snapshot: MemoryConfirmSnapshot,
        display_title: String,
    },
    ReplaceWithPlaceholder {
        snapshot: MemoryConfirmSnapshot,
        display_title: String,
    },
    ConvertToNormal {
        snapshot: MemoryConfirmSnapshot,
    },
    DiscardUncommitted {
        memory_uid: u64,
        display_title: String,
        committed_record: Option<MemoryRecord>,
        draft_snapshot: Option<BoundMemoryDetailDraft>,
    },
    UncommittedConflict {
        memory_uid: u64,
        origin_uid: Option<u64>,
        slot_index: Option<usize>,
        committed_record: Option<MemoryRecord>,
        draft_snapshot: Option<BoundMemoryDetailDraft>,
        display_title: String,
        reason: String,
        pending_action: PendingMemoryConflictAction,
    },
}

impl MemoryConfirmFlow {
    /// Returns `(message, confirm_button_label)` with explicit object + verb Japanese copy.
    pub fn dialog_copy(&self) -> Option<(String, &'static str)> {
        match self {
            Self::None => None,
            Self::Delete {
                snapshot,
                display_title,
            } => Some((
                format!(
                    "枠 {}「{}」を一覧から削除しますか？",
                    snapshot.slot_index + 1,
                    display_title
                ),
                "削除",
            )),
            Self::ReplaceWithPlaceholder {
                snapshot,
                display_title,
            } => Some((
                format!(
                    "枠 {}「{}」を空白保持枠へ置換しますか？（元の内容は「元に戻す」で復元できます）",
                    snapshot.slot_index + 1,
                    display_title
                ),
                "空白枠へ置換",
            )),
            Self::ConvertToNormal { snapshot } => Some((
                format!(
                    "枠 {} の空白保持枠を通常思い出へ変換しますか？",
                    snapshot.slot_index + 1
                ),
                "通常へ変換",
            )),
            Self::DiscardUncommitted { display_title, .. } => Some((
                format!("「{}」の未反映入力を破棄しますか？", display_title),
                "未反映を破棄",
            )),
            Self::UncommittedConflict {
                display_title,
                reason,
                ..
            } => Some((
                format!(
                    "「{}」に未反映入力の競合があります：{reason} 未反映入力を破棄して続行する場合は確認してください。",
                    display_title
                ),
                "破棄して続行",
            )),
        }
    }
}

const CONFIRM_ACTIVE_GUARD_MSG: &str =
    "確認中の操作があります。先に確定または「キャンセル (Esc)」で閉じてください。";
const DIRTY_TAG_SWITCH_GUARD_MSG: &str = "タグ入力欄に未確定の入力があります。先に「追加」「更新」または「入力クリア」を行ってください。";

/// Parses `(old_idx, new_idx)` from `CharacterSheetDraft::check_move_memory` boundary error:
/// `"cannot move memory across HTML/JSON boundary (slot {old_idx} -> {new_idx}): unpreservable attributes (...)"`
fn parse_boundary_push_indices(err_text: &str) -> Option<(usize, usize)> {
    let (_, rest) = err_text.split_once("(slot ")?;
    let (pair, _) = rest.split_once("):")?;
    let (old_s, new_s) = pair.split_once(" -> ")?;
    Some((old_s.trim().parse().ok()?, new_s.trim().parse().ok()?))
}

fn format_move_error_and_indirect_notice(
    ws: &SheetWorkspace,
    from_pos: usize,
    raw_err: &str,
) -> (String, Option<String>) {
    if let Some((pushed_old_idx, pushed_new_idx)) = parse_boundary_push_indices(raw_err) {
        let issues = summarize_preservation_report_issues(
            ws.memory_preservation_report(pushed_old_idx).as_ref(),
        );
        let issues_text = if issues.is_empty() {
            raw_err.to_owned()
        } else {
            issues.join("／")
        };
        let pushed_title = ws
            .memory_slot_summary(pushed_old_idx)
            .map(|s| format_memory_title_display(&s.record))
            .unwrap_or_else(|| "対象の思い出".to_owned());
        if pushed_old_idx != from_pos {
            let moved_title = ws
                .memory_slot_summary(from_pos)
                .map(|s| format_memory_title_display(&s.record))
                .unwrap_or_else(|| "対象の思い出".to_owned());
            let notice = format!(
                "枠 {}「{}」の移動により、復元制限のある枠 {}「{}」が枠 {}（JSONのみ）へ押し出されるため移動できません（{issues_text}）。",
                from_pos + 1,
                moved_title,
                pushed_old_idx + 1,
                pushed_title,
                pushed_new_idx + 1
            );
            return (notice.clone(), Some(notice));
        }
        return (
            format!(
                "復元制限のある枠 {}「{}」を枠 {}（JSONのみ）へ移動できません（{issues_text}）。",
                pushed_old_idx + 1,
                pushed_title,
                pushed_new_idx + 1
            ),
            None,
        );
    }
    (format!("移動できません: {raw_err}"), None)
}

fn format_destructive_error_ja(
    ws: &SheetWorkspace,
    pos: usize,
    action_label: &str,
    raw_err: &str,
) -> String {
    let issues = summarize_preservation_report_issues(ws.memory_preservation_report(pos).as_ref());
    if !issues.is_empty() {
        format!(
            "復元制限のある項目は{action_label}できません（{}）。",
            issues.join("／")
        )
    } else {
        format!("{action_label}できません: {raw_err}")
    }
}

/// Evaluates arbitrary `from_pos -> to_pos` move eligibility directly via `ws.can_move_memory`.
/// Returns `(can_move, indirect_push_notice)`.
pub fn check_move_eligibility(
    ws: &SheetWorkspace,
    from_pos: usize,
    to_pos: usize,
) -> (Result<(), String>, Option<String>) {
    if !ws.memories_section_editable() {
        let reason = ws
            .memories_read_only_reason()
            .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned());
        return (Err(reason), None);
    }
    let len = ws.memories().len();
    if from_pos >= len || to_pos >= len {
        return (Err("移動先の枠がありません。".to_owned()), None);
    }
    if from_pos == to_pos {
        return (Ok(()), None);
    }
    match ws.can_move_memory(from_pos, to_pos) {
        Ok(()) => (Ok(()), None),
        Err(e) => {
            let (msg, indirect) =
                format_move_error_and_indirect_notice(ws, from_pos, &e.to_string());
            (Err(msg), indirect)
        }
    }
}

/// Pure UI state model for Tab 5 (Memories), independent of GPUI window handles.
#[derive(Debug, Default)]
pub struct MemoryTabState {
    selected_memory_uid: Option<u64>,
    last_selected_row: usize,
    uncommitted_drafts: BTreeMap<u64, BoundMemoryDetailDraft>,
    selected_tag_index: Option<usize>,
    /// Clean active-memory tag input baseline (used when no draft entry exists yet, `AUD-148`).
    selected_tag_baseline: String,
    /// Clean active-memory tag input text (used when no draft entry exists yet, `AUD-148`).
    selected_tag_text: String,
    confirm_flow: MemoryConfirmFlow,
    ime_commit_enter_guard: bool,
    last_feedback: Option<(String, bool)>,
}

impl MemoryTabState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_view_state(&mut self) {
        *self = Self::default();
    }

    pub const fn selected_memory_uid(&self) -> Option<u64> {
        self.selected_memory_uid
    }

    pub const fn last_selected_row(&self) -> usize {
        self.last_selected_row
    }

    pub fn selected_tag_index(&self) -> Option<usize> {
        if let Some(uid) = self.selected_memory_uid
            && let Some(draft) = self.uncommitted_drafts.get(&uid)
        {
            return draft.selected_tag_index;
        }
        self.selected_tag_index
    }

    pub fn tag_input_draft(&self) -> &str {
        if let Some(uid) = self.selected_memory_uid
            && let Some(draft) = self.uncommitted_drafts.get(&uid)
        {
            return &draft.tag_input_text;
        }
        &self.selected_tag_text
    }

    pub fn has_dirty_tag_input(&self) -> bool {
        self.selected_memory_uid
            .and_then(|uid| self.uncommitted_drafts.get(&uid))
            .is_some_and(|d| d.tag_input_dirty)
    }

    pub fn can_clear_tag_input(&self) -> bool {
        self.has_dirty_tag_input() || !self.tag_input_draft().is_empty()
    }

    pub fn confirm_flow(&self) -> &MemoryConfirmFlow {
        &self.confirm_flow
    }

    pub fn has_active_confirm(&self) -> bool {
        !matches!(self.confirm_flow, MemoryConfirmFlow::None)
    }

    pub fn last_feedback(&self) -> Option<(&str, bool)> {
        self.last_feedback
            .as_ref()
            .map(|(msg, is_err)| (msg.as_str(), *is_err))
    }

    pub fn uncommitted_draft(&self, memory_uid: u64) -> Option<&BoundMemoryDetailDraft> {
        self.uncommitted_drafts.get(&memory_uid)
    }

    pub fn uncommitted_draft_count(&self) -> usize {
        self.uncommitted_drafts
            .values()
            .filter(|d| d.is_modified_from_committed() || d.has_conflict)
            .count()
    }

    pub fn has_uncommitted_drafts(&self) -> bool {
        self.uncommitted_drafts
            .values()
            .any(|d| d.is_modified_from_committed() || d.has_conflict)
    }

    /// Returns `true` when GUI-only Tab 5 state (modified/conflicting uncommitted detail buffers or
    /// an active confirmation/conflict prompt) would be lost on close, sheet switch, or export
    /// (`AUD-120`). Strictly distinct from `Session::dirty()`.
    pub fn has_gui_uncommitted_changes(&self) -> bool {
        self.has_uncommitted_drafts() || self.has_active_confirm()
    }

    pub fn gui_uncommitted_summary(&self) -> Option<String> {
        if !self.has_gui_uncommitted_changes() {
            return None;
        }
        let mut parts: Vec<String> = Vec::new();
        let draft_count = self.uncommitted_draft_count();
        if draft_count > 0 {
            parts.push(format!("思い出未反映入力 {draft_count} 件"));
        }
        if self.has_active_confirm() {
            parts.push("思い出確認中".to_owned());
        }
        Some(parts.join("・"))
    }

    pub fn mark_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = true;
    }

    pub fn clear_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = false;
    }

    /// Consumes the IME commit-Enter guard once so committing a Japanese IME composition cannot
    /// simultaneously submit a tag/dialog action.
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

    pub fn dismiss_confirm(&mut self) {
        self.confirm_flow = MemoryConfirmFlow::None;
    }

    fn clear_clean_tag_view_state(&mut self) {
        self.selected_tag_index = None;
        self.selected_tag_baseline.clear();
        self.selected_tag_text.clear();
    }

    fn sync_clean_tag_view_from_selected(&mut self) {
        if let Some(uid) = self.selected_memory_uid
            && let Some(draft) = self.uncommitted_drafts.get(&uid)
        {
            self.selected_tag_index = draft.selected_tag_index;
            self.selected_tag_baseline = draft.tag_input_baseline.clone();
            self.selected_tag_text = draft.tag_input_text.clone();
        } else {
            self.clear_clean_tag_view_state();
        }
    }

    /// Discards all GUI-only uncommitted drafts and active confirmations (e.g. only after explicit
    /// user confirmation on window close or sheet replacement).
    pub fn discard_all_uncommitted_drafts(&mut self) {
        self.uncommitted_drafts.clear();
        self.confirm_flow = MemoryConfirmFlow::None;
        self.clear_clean_tag_view_state();
    }

    pub fn selected_slot_index(&self, ws: &SheetWorkspace) -> Option<usize> {
        let uid = self.selected_memory_uid?;
        ws.memory_slot_summaries()
            .iter()
            .position(|s| s.memory_uid == uid)
    }

    /// Reconciles selection and conflict flags against the live `SheetWorkspace` without EVER
    /// bulk-clearing `uncommitted_drafts` on `SessionGeneration` changes (`AUD-119` / `AUD-139`).
    pub fn reconcile_with_workspace(&mut self, ws: &SheetWorkspace) {
        let summaries = ws.memory_slot_summaries();
        let by_uid: BTreeMap<u64, &MemoryHistorySlotSummary> =
            summaries.iter().map(|s| (s.memory_uid, s)).collect();

        for (uid, draft) in &mut self.uncommitted_drafts {
            if let Some(cur) = by_uid.get(uid) {
                if draft.matches_committed(cur) {
                    draft.has_conflict = false;
                    draft.conflict_reason = None;
                } else {
                    let reason = if draft.origin_uid != cur.origin_uid {
                        "この思い出枠は別項目へ置換・再作成されたため、古い未反映入力を自動適用しません。"
                    } else if draft.committed_record_snapshot.is_placeholder
                        != cur.record.is_placeholder
                    {
                        "この思い出枠の種別（通常↔空白保持枠）が変化したため、未反映入力を保留しています。"
                    } else {
                        "この思い出の確定内容が Undo/Redo または他操作で変化したため、未反映入力を保留しています。"
                    };
                    draft.has_conflict = true;
                    draft.conflict_reason = Some(reason.to_owned());
                }
            } else {
                draft.has_conflict = true;
                draft.conflict_reason = Some(
                    "対象の思い出が一覧から消失したため、未反映入力を保持・保留しています。破棄するか、元に戻す/やり直すで復元してください。"
                        .to_owned(),
                );
            }
        }

        // Preserve selection on the same `memory_uid` across reorders and Undo/Redo.
        if let Some(uid) = self.selected_memory_uid {
            if let Some(pos) = summaries.iter().position(|s| s.memory_uid == uid) {
                self.last_selected_row = pos;
                let has_dirty_draft = self
                    .uncommitted_drafts
                    .get(&uid)
                    .is_some_and(|d| d.tag_input_dirty);
                if !has_dirty_draft
                    && self
                        .selected_tag_index
                        .is_some_and(|ix| ix >= summaries[pos].record.tags.len())
                {
                    self.clear_clean_tag_view_state();
                }
            } else if summaries.is_empty() {
                self.selected_memory_uid = None;
                self.last_selected_row = 0;
                self.clear_clean_tag_view_state();
            } else {
                let clamped = self.last_selected_row.min(summaries.len() - 1);
                self.last_selected_row = clamped;
                self.selected_memory_uid = Some(summaries[clamped].memory_uid);
                self.sync_clean_tag_view_from_selected();
            }
        } else if let Some(first) = summaries.first() {
            self.selected_memory_uid = Some(first.memory_uid);
            self.last_selected_row = 0;
            self.sync_clean_tag_view_from_selected();
        }
    }

    pub fn row_summaries(&self, ws: &SheetWorkspace) -> Vec<MemoryRowSummary> {
        let summaries = ws.memory_slot_summaries();
        let baseline_memories = ws.session().verified_baseline().sheet().memories();
        summaries
            .into_iter()
            .enumerate()
            .map(|(slot_index, summary)| {
                let draft = self.uncommitted_drafts.get(&summary.memory_uid);
                let has_uncommitted_draft =
                    draft.is_some_and(BoundMemoryDetailDraft::is_modified_from_committed);
                let has_conflict = draft.is_some_and(|d| d.has_conflict);
                let report = ws.memory_preservation_report(slot_index);
                let preservation_issues = summarize_preservation_report_issues(report.as_ref());
                let is_preservation_restricted =
                    report.as_ref().is_some_and(|r| !r.is_preservable());
                let changed_from_baseline = baseline_memories
                    .get(slot_index)
                    .is_none_or(|b| b.record != summary.record);
                MemoryRowSummary {
                    slot_index,
                    memory_uid: summary.memory_uid,
                    origin_uid: summary.origin_uid,
                    zone: MemorySlotZone::from_slot_index(slot_index),
                    is_placeholder: summary.record.is_placeholder,
                    title_display: format_memory_title_display(&summary.record),
                    id_display: format_memory_id_display(&summary.record),
                    changed_from_baseline,
                    has_uncommitted_draft,
                    has_conflict,
                    preservation_issues,
                    is_preservation_restricted,
                }
            })
            .collect()
    }

    /// Computes action eligibility strictly from `ws` (`AUD-147` single source of truth).
    pub fn action_eligibility(
        &self,
        ws: &SheetWorkspace,
        slot_index: usize,
    ) -> MemoryActionEligibility {
        let len = ws.memories().len();
        if !ws.memories_section_editable() {
            let reason = ws
                .memories_read_only_reason()
                .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned());
            return MemoryActionEligibility {
                can_remove: Err(reason.clone()),
                can_replace_placeholder: Err(reason.clone()),
                can_move_up: Err(reason.clone()),
                can_move_down: Err(reason),
                indirect_push_notice_up: None,
                indirect_push_notice_down: None,
            };
        }
        if slot_index >= len {
            let msg = "対象の思い出枠が存在しません。".to_owned();
            return MemoryActionEligibility {
                can_remove: Err(msg.clone()),
                can_replace_placeholder: Err(msg.clone()),
                can_move_up: Err(msg.clone()),
                can_move_down: Err(msg),
                indirect_push_notice_up: None,
                indirect_push_notice_down: None,
            };
        }

        let is_placeholder = ws
            .memory_slot_summary(slot_index)
            .is_some_and(|s| s.record.is_placeholder);
        let can_remove = ws.can_remove_memory(slot_index).map_err(|e| {
            format_destructive_error_ja(ws, slot_index, "一覧から削除", &e.to_string())
        });
        let can_replace_placeholder = if is_placeholder {
            Err("すでに空白保持枠です。".to_owned())
        } else {
            ws.can_replace_memory_with_placeholder(slot_index)
                .map_err(|e| {
                    format_destructive_error_ja(ws, slot_index, "空白保持枠へ置換", &e.to_string())
                })
        };
        let (can_move_up, indirect_push_notice_up) = if slot_index == 0 {
            (Err("先頭の思い出は上へ移動できません。".to_owned()), None)
        } else {
            check_move_eligibility(ws, slot_index, slot_index - 1)
        };
        let (can_move_down, indirect_push_notice_down) = if slot_index + 1 >= len {
            (Err("末尾の思い出は下へ移動できません。".to_owned()), None)
        } else {
            check_move_eligibility(ws, slot_index, slot_index + 1)
        };

        MemoryActionEligibility {
            can_remove,
            can_replace_placeholder,
            can_move_up,
            can_move_down,
            indirect_push_notice_up,
            indirect_push_notice_down,
        }
    }

    pub fn can_add_normal_memory(&self, ws: &SheetWorkspace) -> Result<(), String> {
        if !ws.memories_section_editable() {
            return Err(ws
                .memories_read_only_reason()
                .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned()));
        }
        if ws.memories().len() >= MAX_MEMORIES {
            return Err(format!(
                "思い出は最大 {MAX_MEMORIES} 件までのため追加できません。"
            ));
        }
        Ok(())
    }

    pub fn can_fill_placeholders(&self, ws: &SheetWorkspace) -> Result<(), String> {
        if !ws.memories_section_editable() {
            return Err(ws
                .memories_read_only_reason()
                .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned()));
        }
        if ws.memories().len() >= MAX_MEMORIES {
            return Err(format!("すでに {MAX_MEMORIES} 件に達しています。"));
        }
        Ok(())
    }

    /// Returns the detail values displayed for `slot_index` (uncommitted draft when present,
    /// otherwise committed `Session` record).
    pub fn detail_record(&self, ws: &SheetWorkspace, slot_index: usize) -> Option<MemoryRecord> {
        let summary = ws.memory_slot_summary(slot_index)?;
        if let Some(draft) = self.uncommitted_drafts.get(&summary.memory_uid) {
            let mut rec = summary.record;
            if !rec.is_placeholder {
                rec.title = draft.title.clone();
                rec.summary = draft.summary.clone();
                rec.location = draft.location.clone();
                rec.intent = draft.intent.clone();
                rec.outcome = draft.outcome.clone();
                rec.tags = draft.tags.clone();
            }
            Some(rec)
        } else {
            Some(summary.record)
        }
    }

    /// Structural editability of the detail form (independent of transient IME composition, `AUD-123`).
    pub fn can_mount_detail_inputs(&self, ws: &SheetWorkspace, slot_index: usize) -> bool {
        if !ws.memories_section_editable() {
            return false;
        }
        ws.memory_slot_summary(slot_index)
            .is_some_and(|s| !s.record.is_placeholder)
    }

    pub fn select_slot_by_index(&mut self, slot_index: usize, ws: &SheetWorkspace) -> bool {
        if self.has_active_confirm() {
            let _ = self.set_err(CONFIRM_ACTIVE_GUARD_MSG);
            return false;
        }
        if ws.is_ime_composing() {
            let _ = self.set_err(
                "日本語 IME 変換中のため思い出を切り替えられません。変換を確定または取り消してください。",
            );
            return false;
        }
        let Some(summary) = ws.memory_slot_summary(slot_index) else {
            return false;
        };
        if self.selected_memory_uid != Some(summary.memory_uid) {
            self.selected_memory_uid = Some(summary.memory_uid);
            self.last_selected_row = slot_index;
            self.sync_clean_tag_view_from_selected();
            self.ime_commit_enter_guard = false;
        }
        true
    }

    pub fn select_slot_by_uid(&mut self, memory_uid: u64, ws: &SheetWorkspace) -> bool {
        let Some(pos) = ws
            .memory_slot_summaries()
            .iter()
            .position(|s| s.memory_uid == memory_uid)
        else {
            return false;
        };
        self.select_slot_by_index(pos, ws)
    }

    fn ensure_selected_editable_draft_mut(
        &mut self,
        ws: &SheetWorkspace,
    ) -> Result<&mut BoundMemoryDetailDraft, String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if !ws.memories_section_editable() {
            return Err(self.set_err(
                ws.memories_read_only_reason()
                    .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned()),
            ));
        }
        let Some(slot_index) = self.selected_slot_index(ws) else {
            return Err(self.set_err("編集対象の思い出が選択されていません。"));
        };
        let Some(summary) = ws.memory_slot_summary(slot_index) else {
            return Err(self.set_err("編集対象の思い出が見つかりません。"));
        };
        if summary.record.is_placeholder {
            return Err(self.set_err(
                "空白保持枠は直接編集できません。先に「通常思い出へ変換」してください。",
            ));
        }
        let uid = summary.memory_uid;
        if let Some(existing) = self.uncommitted_drafts.get(&uid)
            && !existing.matches_committed(&summary)
        {
            return Err(self.set_err(
                "未反映入力と確定内容が競合しているため編集を保留しました。破棄または確認してください。",
            ));
        }
        let sel_tag_ix = self.selected_tag_index;
        let sel_tag_base = self.selected_tag_baseline.clone();
        let sel_tag_text = self.selected_tag_text.clone();
        Ok(self.uncommitted_drafts.entry(uid).or_insert_with(|| {
            let mut d = BoundMemoryDetailDraft::from_summary(&summary);
            d.selected_tag_index = sel_tag_ix;
            d.tag_input_baseline = sel_tag_base;
            d.tag_input_text = sel_tag_text;
            d.tag_input_dirty = d.tag_input_text != d.tag_input_baseline;
            d
        }))
    }

    fn cleanup_unmodified_draft(&mut self, memory_uid: u64) {
        let should_remove = self
            .uncommitted_drafts
            .get(&memory_uid)
            .is_some_and(|d| !d.is_modified_from_committed() && !d.has_conflict);
        if should_remove
            && let Some(removed) = self.uncommitted_drafts.remove(&memory_uid)
            && self.selected_memory_uid == Some(memory_uid)
        {
            self.selected_tag_index = removed.selected_tag_index;
            self.selected_tag_baseline = removed.tag_input_baseline;
            self.selected_tag_text = removed.tag_input_text;
        }
    }

    /// Updates one of the 5 editable text fields in the selected memory's uncommitted buffer.
    /// Does NOT mutate `Session` until [`Self::apply_selected_memory`] is called.
    pub fn set_selected_text_field(
        &mut self,
        ws: &SheetWorkspace,
        field: MemoryTextField,
        value: String,
    ) -> Result<(), String> {
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        draft.set_text_field(field, value);
        self.cleanup_unmodified_draft(uid);
        Ok(())
    }

    // --- Tag editor operations (preserves empty string, duplicates, order, special chars, AUD-148) ---

    pub fn set_tag_input_draft(
        &mut self,
        ws: &SheetWorkspace,
        value: String,
    ) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグ入力を変更できません。"));
        }
        let Some(uid) = self.selected_memory_uid else {
            return Err(self.set_err("編集対象の思い出が選択されていません。"));
        };
        // Avoid allocating a draft entry when the clean tag input stays equal to its baseline.
        if !self.uncommitted_drafts.contains_key(&uid) && value == self.selected_tag_baseline {
            self.selected_tag_text = value;
            return Ok(());
        }
        let (uid, sel_ix, sel_base) = {
            let draft = self.ensure_selected_editable_draft_mut(ws)?;
            draft.tag_input_text = value.clone();
            draft.tag_input_dirty = draft.tag_input_text != draft.tag_input_baseline;
            (
                draft.memory_uid,
                draft.selected_tag_index,
                draft.tag_input_baseline.clone(),
            )
        };
        self.selected_tag_index = sel_ix;
        self.selected_tag_baseline = sel_base;
        self.selected_tag_text = value;
        self.cleanup_unmodified_draft(uid);
        Ok(())
    }

    pub fn clear_tag_input_draft(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグ入力をクリアできません。"));
        }
        if let Some(uid) = self.selected_memory_uid
            && let Some(draft) = self.uncommitted_drafts.get_mut(&uid)
        {
            draft.selected_tag_index = None;
            draft.tag_input_baseline.clear();
            draft.tag_input_text.clear();
            draft.tag_input_dirty = false;
            self.cleanup_unmodified_draft(uid);
        }
        self.clear_clean_tag_view_state();
        self.set_ok("タグ入力欄をクリアしました。");
        Ok(())
    }

    pub fn select_tag(&mut self, index: Option<usize>, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        let Some(idx) = index else {
            if self.has_dirty_tag_input() {
                return Err(self.set_err(DIRTY_TAG_SWITCH_GUARD_MSG));
            }
            if let Some(uid) = self.selected_memory_uid
                && let Some(draft) = self.uncommitted_drafts.get_mut(&uid)
            {
                draft.selected_tag_index = None;
                draft.tag_input_baseline.clear();
                draft.tag_input_text.clear();
                draft.tag_input_dirty = false;
                self.cleanup_unmodified_draft(uid);
            }
            self.clear_clean_tag_view_state();
            return Ok(());
        };
        if self.has_dirty_tag_input() && self.selected_tag_index() != Some(idx) {
            return Err(self.set_err(DIRTY_TAG_SWITCH_GUARD_MSG));
        }
        if self.has_dirty_tag_input() && self.selected_tag_index() == Some(idx) {
            return Ok(());
        }
        let Some(slot_index) = self.selected_slot_index(ws) else {
            self.clear_clean_tag_view_state();
            return Ok(());
        };
        let Some(rec) = self.detail_record(ws, slot_index) else {
            self.clear_clean_tag_view_state();
            return Ok(());
        };
        if let Some(tag) = rec.tags.get(idx) {
            let tag_clone = tag.clone();
            if let Some(uid) = self.selected_memory_uid
                && let Some(draft) = self.uncommitted_drafts.get_mut(&uid)
            {
                draft.selected_tag_index = Some(idx);
                draft.tag_input_baseline = tag_clone.clone();
                draft.tag_input_text = tag_clone.clone();
                draft.tag_input_dirty = false;
            }
            self.selected_tag_index = Some(idx);
            self.selected_tag_baseline = tag_clone.clone();
            self.selected_tag_text = tag_clone;
        }
        Ok(())
    }

    pub fn select_prev_tag(&mut self, ws: &SheetWorkspace) -> Result<Option<usize>, String> {
        if ws.is_ime_composing() {
            return Ok(None);
        }
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        let Some(slot_index) = self.selected_slot_index(ws) else {
            return Ok(None);
        };
        let Some(rec) = self.detail_record(ws, slot_index) else {
            return Ok(None);
        };
        if rec.tags.is_empty() {
            return Ok(None);
        }
        let target = self
            .selected_tag_index()
            .map_or(0, |cur| cur.saturating_sub(1));
        self.select_tag(Some(target), ws)?;
        Ok(Some(target))
    }

    pub fn select_next_tag(&mut self, ws: &SheetWorkspace) -> Result<Option<usize>, String> {
        if ws.is_ime_composing() {
            return Ok(None);
        }
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        let Some(slot_index) = self.selected_slot_index(ws) else {
            return Ok(None);
        };
        let Some(rec) = self.detail_record(ws, slot_index) else {
            return Ok(None);
        };
        if rec.tags.is_empty() {
            return Ok(None);
        }
        let target = self
            .selected_tag_index()
            .map_or(0, |cur| (cur + 1).min(rec.tags.len() - 1));
        self.select_tag(Some(target), ws)?;
        Ok(Some(target))
    }

    pub fn add_tag(&mut self, ws: &SheetWorkspace) -> Result<usize, String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグを追加できません。"));
        }
        let new_tag = self.tag_input_draft().to_owned();
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        draft.tags.push(new_tag.clone());
        let new_idx = draft.tags.len() - 1;
        draft.selected_tag_index = Some(new_idx);
        draft.tag_input_baseline = new_tag.clone();
        draft.tag_input_text = new_tag.clone();
        draft.tag_input_dirty = false;
        self.selected_tag_index = Some(new_idx);
        self.selected_tag_baseline = new_tag.clone();
        self.selected_tag_text = new_tag;
        self.cleanup_unmodified_draft(uid);
        self.set_ok("タグを追加しました（未反映）。");
        Ok(new_idx)
    }

    pub fn update_selected_tag(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグを更新できません。"));
        }
        let Some(tag_idx) = self.selected_tag_index() else {
            return Err(self.set_err("更新するタグを選択してください。"));
        };
        let new_tag = self.tag_input_draft().to_owned();
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        let Some(slot) = draft.tags.get_mut(tag_idx) else {
            return Err(self.set_err("選択中のタグが見つかりません。"));
        };
        *slot = new_tag.clone();
        draft.selected_tag_index = Some(tag_idx);
        draft.tag_input_baseline = new_tag.clone();
        draft.tag_input_text = new_tag.clone();
        draft.tag_input_dirty = false;
        self.selected_tag_index = Some(tag_idx);
        self.selected_tag_baseline = new_tag.clone();
        self.selected_tag_text = new_tag;
        self.cleanup_unmodified_draft(uid);
        self.set_ok("タグを更新しました（未反映）。");
        Ok(())
    }

    pub fn remove_selected_tag(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグを削除できません。"));
        }
        if self.has_dirty_tag_input() {
            return Err(self.set_err(
                "タグ入力欄に未確定の入力があるため削除できません。先に「更新」または「入力クリア」を行ってください。",
            ));
        }
        let Some(tag_idx) = self.selected_tag_index() else {
            return Err(self.set_err("削除するタグを選択してください。"));
        };
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        if tag_idx >= draft.tags.len() {
            return Err(self.set_err("選択中のタグが見つかりません。"));
        }
        draft.tags.remove(tag_idx);
        let next_idx = if draft.tags.is_empty() {
            None
        } else {
            Some(tag_idx.min(draft.tags.len() - 1))
        };
        let next_input = next_idx
            .and_then(|i| draft.tags.get(i).cloned())
            .unwrap_or_default();
        draft.selected_tag_index = next_idx;
        draft.tag_input_baseline = next_input.clone();
        draft.tag_input_text = next_input.clone();
        draft.tag_input_dirty = false;
        self.selected_tag_index = next_idx;
        self.selected_tag_baseline = next_input.clone();
        self.selected_tag_text = next_input;
        self.cleanup_unmodified_draft(uid);
        self.set_ok("タグを削除しました（未反映）。");
        Ok(())
    }

    pub fn move_selected_tag_up(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグを並べ替えできません。"));
        }
        let Some(tag_idx) = self.selected_tag_index() else {
            return Err(self.set_err("移動するタグを選択してください。"));
        };
        if tag_idx == 0 {
            return Ok(());
        }
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        if tag_idx >= draft.tags.len() {
            return Err(self.set_err("選択中のタグが見つかりません。"));
        }
        draft.tags.swap(tag_idx - 1, tag_idx);
        draft.selected_tag_index = Some(tag_idx - 1);
        self.selected_tag_index = Some(tag_idx - 1);
        self.cleanup_unmodified_draft(uid);
        Ok(())
    }

    pub fn move_selected_tag_down(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中はタグを並べ替えできません。"));
        }
        let Some(tag_idx) = self.selected_tag_index() else {
            return Err(self.set_err("移動するタグを選択してください。"));
        };
        let draft = self.ensure_selected_editable_draft_mut(ws)?;
        let uid = draft.memory_uid;
        if tag_idx + 1 >= draft.tags.len() {
            return Ok(());
        }
        draft.tags.swap(tag_idx, tag_idx + 1);
        draft.selected_tag_index = Some(tag_idx + 1);
        self.selected_tag_index = Some(tag_idx + 1);
        self.cleanup_unmodified_draft(uid);
        Ok(())
    }

    // --- Commit / Discard ---

    /// Atomically commits ONLY the selected memory's uncommitted draft via
    /// `ws.commit_memory_edits(...)` (single Undo entry). Preserves all other memories' drafts and
    /// preserves this draft intact on error.
    pub fn apply_selected_memory(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中は反映できません。変換を確定または取り消してください。",
            ));
        }
        if !ws.memories_section_editable() {
            return Err(self.set_err(
                ws.memories_read_only_reason()
                    .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned()),
            ));
        }
        let Some(slot_index) = self.selected_slot_index(ws) else {
            return Err(self.set_err("反映対象の思い出が選択されていません。"));
        };
        let Some(summary) = ws.memory_slot_summary(slot_index) else {
            return Err(self.set_err("反映対象の思い出が見つかりません。"));
        };
        if summary.record.is_placeholder {
            return Err(self.set_err("空白保持枠は直接編集・反映できません。"));
        }
        let Some(draft) = self.uncommitted_drafts.get(&summary.memory_uid).cloned() else {
            self.set_ok("未反映の変更はありません。");
            return Ok(());
        };
        if draft.has_conflict || !draft.matches_committed(&summary) {
            let reason = draft
                .conflict_reason
                .clone()
                .unwrap_or_else(|| "編集開始後にこの思い出の確定内容が変化しました。".to_owned());
            self.confirm_flow = MemoryConfirmFlow::UncommittedConflict {
                memory_uid: summary.memory_uid,
                origin_uid: Some(summary.origin_uid),
                slot_index: Some(slot_index),
                committed_record: Some(summary.record.clone()),
                draft_snapshot: Some(draft),
                display_title: format_memory_title_display(&summary.record),
                reason: reason.clone(),
                pending_action: PendingMemoryConflictAction::Apply,
            };
            return Err(self.set_err(reason));
        }
        if draft.tag_input_dirty {
            let kind_label = if draft.selected_tag_index.is_some() {
                "未更新のタグ入力"
            } else {
                "未追加のタグ入力"
            };
            let msg = format!(
                "タグ入力欄に{kind_label}「{}」があります。先に「追加」「更新」または「入力クリア」を行ってから「変更を反映」してください。",
                format_tag_display(&draft.tag_input_text)
            );
            return Err(self.set_err(msg));
        }

        ws.commit_memory_edits(
            slot_index,
            draft.title,
            draft.summary,
            draft.location,
            draft.intent,
            draft.outcome,
            draft.tags,
        )
        .map_err(|e| self.set_err(format!("思い出を反映できませんでした: {e}")))?;

        self.uncommitted_drafts.remove(&summary.memory_uid);
        if let Some(ix) = draft.selected_tag_index
            && let Some(tag) = ws
                .memory_slot_summary(slot_index)
                .and_then(|s| s.record.tags.get(ix).cloned())
        {
            self.selected_tag_index = Some(ix);
            self.selected_tag_baseline = tag.clone();
            self.selected_tag_text = tag;
        } else {
            self.clear_clean_tag_view_state();
        }
        self.confirm_flow = MemoryConfirmFlow::None;
        self.reconcile_with_workspace(ws);
        let committed_title = ws
            .memory_slot_summary(slot_index)
            .map(|s| format_memory_title_display(&s.record))
            .unwrap_or_else(|| format_memory_title_display(&summary.record));
        self.set_ok(format!(
            "枠 {}「{}」を反映しました。",
            slot_index + 1,
            committed_title
        ));
        Ok(())
    }

    /// Returns `(memory_uid, display_title, reason)` for uncommitted conflict drafts whose owning
    /// memory no longer exists in `ws` (so the UI can display and dismiss them individually).
    pub fn orphaned_conflict_drafts(&self, ws: &SheetWorkspace) -> Vec<(u64, String, String)> {
        let live_uids: std::collections::BTreeSet<u64> = ws
            .memory_slot_summaries()
            .into_iter()
            .map(|s| s.memory_uid)
            .collect();
        self.uncommitted_drafts
            .values()
            .filter(|d| !live_uids.contains(&d.memory_uid))
            .map(|d| {
                let title = format_memory_title_display(&d.committed_record_snapshot);
                let reason = d.conflict_reason.clone().unwrap_or_else(|| {
                    "対象の思い出が一覧から消失したため、未反映入力を保持・保留しています。"
                        .to_owned()
                });
                (d.memory_uid, title, reason)
            })
            .collect()
    }

    /// Discards a single uncommitted draft identified by `memory_uid` (including orphaned conflict
    /// drafts whose owning slot vanished from `ws`).
    pub fn discard_uncommitted_by_uid(&mut self, memory_uid: u64) -> bool {
        let removed = self.uncommitted_drafts.remove(&memory_uid).is_some();
        if removed {
            if self.selected_memory_uid == Some(memory_uid) {
                self.clear_clean_tag_view_state();
            }
            let clear_confirm = match &self.confirm_flow {
                MemoryConfirmFlow::Delete { snapshot, .. }
                | MemoryConfirmFlow::ReplaceWithPlaceholder { snapshot, .. }
                | MemoryConfirmFlow::ConvertToNormal { snapshot } => {
                    snapshot.memory_uid == memory_uid
                }
                MemoryConfirmFlow::DiscardUncommitted {
                    memory_uid: uid, ..
                }
                | MemoryConfirmFlow::UncommittedConflict {
                    memory_uid: uid, ..
                } => *uid == memory_uid,
                MemoryConfirmFlow::None => false,
            };
            if clear_confirm {
                self.confirm_flow = MemoryConfirmFlow::None;
            }
            self.set_ok("未反映入力を破棄しました。");
        }
        removed
    }

    pub fn request_discard_selected_uncommitted(&mut self, ws: &SheetWorkspace) -> bool {
        if self.has_active_confirm() {
            let _ = self.set_err(CONFIRM_ACTIVE_GUARD_MSG);
            return false;
        }
        if ws.is_ime_composing() {
            let _ = self.set_err("日本語 IME 変換中は未反映入力を破棄できません。");
            return false;
        }
        let Some(uid) = self.selected_memory_uid else {
            return false;
        };
        let Some(draft) = self.uncommitted_drafts.get(&uid).cloned() else {
            return false;
        };
        if !draft.is_modified_from_committed() && !draft.has_conflict {
            self.uncommitted_drafts.remove(&uid);
            return false;
        }
        let live_summary = self
            .selected_slot_index(ws)
            .and_then(|pos| ws.memory_slot_summary(pos));
        let display_title = live_summary
            .as_ref()
            .map(|s| format_memory_title_display(&s.record))
            .unwrap_or_else(|| format_memory_title_display(&draft.committed_record_snapshot));
        self.confirm_flow = MemoryConfirmFlow::DiscardUncommitted {
            memory_uid: uid,
            display_title,
            committed_record: live_summary.map(|s| s.record),
            draft_snapshot: Some(draft),
        };
        true
    }

    pub fn discard_selected_uncommitted_immediately(&mut self, ws: &SheetWorkspace) -> bool {
        if ws.is_ime_composing() {
            return false;
        }
        let Some(uid) = self.selected_memory_uid else {
            return false;
        };
        let removed = self.uncommitted_drafts.remove(&uid).is_some();
        if removed {
            self.clear_clean_tag_view_state();
            self.confirm_flow = MemoryConfirmFlow::None;
            self.set_ok("選択中の思い出の未反映入力を破棄しました。");
        }
        removed
    }

    // --- Collection commands & confirmation flows ---

    pub fn add_normal_memory(&mut self, ws: &mut SheetWorkspace) -> Result<usize, String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は通常思い出を追加できません。"));
        }
        self.can_add_normal_memory(ws)
            .map_err(|e| self.set_err(e))?;
        let Some(pos) = ws
            .add_normal_memory_auto_id()
            .map_err(|e| self.set_err(format!("通常思い出を追加できません: {e}")))?
        else {
            return Err(self.set_err("日本語 IME 変換中は通常思い出を追加できません。"));
        };
        if let Some(summary) = ws.memory_slot_summary(pos) {
            self.selected_memory_uid = Some(summary.memory_uid);
            self.last_selected_row = pos;
            self.clear_clean_tag_view_state();
        }
        self.reconcile_with_workspace(ws);
        self.set_ok(format!("枠 {} に通常思い出を追加しました。", pos + 1));
        Ok(pos)
    }

    pub fn fill_placeholder_memories(&mut self, ws: &mut SheetWorkspace) -> Result<usize, String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は空白保持枠を補充できません。"));
        }
        self.can_fill_placeholders(ws)
            .map_err(|e| self.set_err(e))?;
        let added = ws
            .fill_placeholder_memories()
            .map_err(|e| self.set_err(format!("空白保持枠を補充できません: {e}")))?;
        self.reconcile_with_workspace(ws);
        self.set_ok(format!("空白保持枠を {added} 件補充しました。"));
        Ok(added)
    }

    pub fn move_memory(
        &mut self,
        ws: &mut SheetWorkspace,
        from_pos: usize,
        to_pos: usize,
    ) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は思い出を並べ替えできません。"));
        }
        let (elig, _) = check_move_eligibility(ws, from_pos, to_pos);
        elig.map_err(|e| self.set_err(e))?;
        if from_pos == to_pos {
            return Ok(());
        }
        ws.move_memory(from_pos, to_pos)
            .map_err(|e| self.set_err(format!("思い出を移動できません: {e}")))?;
        self.reconcile_with_workspace(ws);
        self.set_ok(format!(
            "枠 {} を枠 {} へ移動しました。",
            from_pos + 1,
            to_pos + 1
        ));
        Ok(())
    }

    pub fn move_selected_up(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        let Some(pos) = self.selected_slot_index(ws) else {
            return Err(self.set_err("移動する思い出を選択してください。"));
        };
        if pos == 0 {
            return Err(self.set_err("先頭の思い出は上へ移動できません。"));
        }
        self.move_memory(ws, pos, pos - 1)
    }

    pub fn move_selected_down(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        let Some(pos) = self.selected_slot_index(ws) else {
            return Err(self.set_err("移動する思い出を選択してください。"));
        };
        if pos + 1 >= ws.memories().len() {
            return Err(self.set_err("末尾の思い出は下へ移動できません。"));
        }
        self.move_memory(ws, pos, pos + 1)
    }

    fn capture_confirm_snapshot(
        &self,
        slot_index: usize,
        summary: &MemoryHistorySlotSummary,
    ) -> MemoryConfirmSnapshot {
        MemoryConfirmSnapshot {
            memory_uid: summary.memory_uid,
            origin_uid: summary.origin_uid,
            slot_index,
            is_placeholder: summary.record.is_placeholder,
            committed_record: summary.record.clone(),
            draft_snapshot: self.uncommitted_drafts.get(&summary.memory_uid).cloned(),
        }
    }

    pub fn request_delete_selected(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は削除確認を開けません。"));
        }
        let Some(pos) = self.selected_slot_index(ws) else {
            return Err(self.set_err("削除する思い出を選択してください。"));
        };
        let elig = self.action_eligibility(ws, pos);
        elig.can_remove.map_err(|e| self.set_err(e))?;
        let Some(summary) = ws.memory_slot_summary(pos) else {
            return Err(self.set_err("削除対象の思い出が見つかりません。"));
        };
        let display_title = format_memory_title_display(&summary.record);
        let draft_opt = self.uncommitted_drafts.get(&summary.memory_uid).cloned();
        if draft_opt
            .as_ref()
            .is_some_and(|d| d.is_modified_from_committed() || d.has_conflict)
        {
            self.confirm_flow = MemoryConfirmFlow::UncommittedConflict {
                memory_uid: summary.memory_uid,
                origin_uid: Some(summary.origin_uid),
                slot_index: Some(pos),
                committed_record: Some(summary.record.clone()),
                draft_snapshot: draft_opt,
                display_title,
                reason: "この思い出に未反映入力があります。".to_owned(),
                pending_action: PendingMemoryConflictAction::Delete {
                    origin_uid: summary.origin_uid,
                    slot_index: pos,
                },
            };
            return Ok(());
        }
        self.confirm_flow = MemoryConfirmFlow::Delete {
            snapshot: self.capture_confirm_snapshot(pos, &summary),
            display_title,
        };
        Ok(())
    }

    pub fn request_replace_selected_with_placeholder(
        &mut self,
        ws: &SheetWorkspace,
    ) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は置換確認を開けません。"));
        }
        let Some(pos) = self.selected_slot_index(ws) else {
            return Err(self.set_err("置換する思い出を選択してください。"));
        };
        let elig = self.action_eligibility(ws, pos);
        elig.can_replace_placeholder.map_err(|e| self.set_err(e))?;
        let Some(summary) = ws.memory_slot_summary(pos) else {
            return Err(self.set_err("置換対象の思い出が見つかりません。"));
        };
        if summary.record.is_placeholder {
            return Err(self.set_err("すでに空白保持枠です。"));
        }
        let display_title = format_memory_title_display(&summary.record);
        let draft_opt = self.uncommitted_drafts.get(&summary.memory_uid).cloned();
        if draft_opt
            .as_ref()
            .is_some_and(|d| d.is_modified_from_committed() || d.has_conflict)
        {
            self.confirm_flow = MemoryConfirmFlow::UncommittedConflict {
                memory_uid: summary.memory_uid,
                origin_uid: Some(summary.origin_uid),
                slot_index: Some(pos),
                committed_record: Some(summary.record.clone()),
                draft_snapshot: draft_opt,
                display_title,
                reason: "この思い出に未反映入力があります。".to_owned(),
                pending_action: PendingMemoryConflictAction::ReplaceWithPlaceholder {
                    origin_uid: summary.origin_uid,
                    slot_index: pos,
                },
            };
            return Ok(());
        }
        self.confirm_flow = MemoryConfirmFlow::ReplaceWithPlaceholder {
            snapshot: self.capture_confirm_snapshot(pos, &summary),
            display_title,
        };
        Ok(())
    }

    pub fn request_convert_selected_to_normal(
        &mut self,
        ws: &SheetWorkspace,
    ) -> Result<(), String> {
        if self.has_active_confirm() {
            return Err(self.set_err(CONFIRM_ACTIVE_GUARD_MSG));
        }
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は変換確認を開けません。"));
        }
        if !ws.memories_section_editable() {
            return Err(self.set_err(
                ws.memories_read_only_reason()
                    .unwrap_or_else(|| "思い出区画は読取専用です。".to_owned()),
            ));
        }
        let Some(pos) = self.selected_slot_index(ws) else {
            return Err(self.set_err("変換する思い出枠を選択してください。"));
        };
        let Some(summary) = ws.memory_slot_summary(pos) else {
            return Err(self.set_err("変換対象の思い出枠が見つかりません。"));
        };
        if !summary.record.is_placeholder {
            return Err(self.set_err("すでに通常思い出です。"));
        }
        let draft_opt = self.uncommitted_drafts.get(&summary.memory_uid).cloned();
        if draft_opt
            .as_ref()
            .is_some_and(|d| d.is_modified_from_committed() || d.has_conflict)
        {
            self.confirm_flow = MemoryConfirmFlow::UncommittedConflict {
                memory_uid: summary.memory_uid,
                origin_uid: Some(summary.origin_uid),
                slot_index: Some(pos),
                committed_record: Some(summary.record.clone()),
                draft_snapshot: draft_opt,
                display_title: format_memory_title_display(&summary.record),
                reason: "この思い出枠に未反映入力があります。".to_owned(),
                pending_action: PendingMemoryConflictAction::ConvertToNormal {
                    origin_uid: summary.origin_uid,
                    slot_index: pos,
                },
            };
            return Ok(());
        }
        self.confirm_flow = MemoryConfirmFlow::ConvertToNormal {
            snapshot: self.capture_confirm_snapshot(pos, &summary),
        };
        Ok(())
    }

    fn verify_confirm_snapshot(
        &self,
        ws: &SheetWorkspace,
        snapshot: &MemoryConfirmSnapshot,
        action_label: &str,
    ) -> Result<MemoryHistorySlotSummary, String> {
        if !ws.memories_section_editable() {
            return Err(format!(
                "確認後に思い出区画が読取専用になったため{action_label}を中止しました。"
            ));
        }
        let Some(cur) = ws.memory_slot_summary(snapshot.slot_index) else {
            return Err(format!(
                "確認後に一覧が変化したため{action_label}を中止しました。"
            ));
        };
        if cur.memory_uid != snapshot.memory_uid
            || cur.origin_uid != snapshot.origin_uid
            || cur.record.is_placeholder != snapshot.is_placeholder
            || cur.record != snapshot.committed_record
        {
            return Err(format!(
                "確認後に対象の思い出が変化したため{action_label}を中止しました。"
            ));
        }
        let live_draft = self.uncommitted_drafts.get(&snapshot.memory_uid).cloned();
        if live_draft != snapshot.draft_snapshot {
            return Err(format!(
                "確認後に未反映入力が変化したため{action_label}を中止しました。"
            ));
        }
        Ok(cur)
    }

    /// Executes the currently active confirmation flow after strictly re-validating the immutable
    /// [`MemoryConfirmSnapshot`] (UID, origin UID, slot, placeholder state, committed record,
    /// draft snapshot, editability, live `can_*`, and IME state) (`AUD-150`).
    pub fn confirm_active_flow(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err("日本語 IME 変換中は確認操作を確定できません。"));
        }
        let flow = self.confirm_flow.clone();
        match flow {
            MemoryConfirmFlow::None => Ok(()),
            MemoryConfirmFlow::DiscardUncommitted {
                memory_uid,
                committed_record,
                draft_snapshot,
                ..
            } => {
                let live_draft = self.uncommitted_drafts.get(&memory_uid).cloned();
                if live_draft != draft_snapshot {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(
                        self.set_err("確認後に未反映入力が変化したため破棄を中止しました。")
                    );
                }
                if let Some(expected_rec) = committed_record {
                    let live_rec = ws
                        .memory_slot_summaries()
                        .into_iter()
                        .find(|s| s.memory_uid == memory_uid)
                        .map(|s| s.record);
                    if live_rec.as_ref() != Some(&expected_rec) {
                        self.confirm_flow = MemoryConfirmFlow::None;
                        return Err(
                            self.set_err("確認後に対象の思い出が変化したため破棄を中止しました。")
                        );
                    }
                }
                self.uncommitted_drafts.remove(&memory_uid);
                self.clear_clean_tag_view_state();
                self.confirm_flow = MemoryConfirmFlow::None;
                self.set_ok("未反映入力を破棄しました。");
                Ok(())
            }
            MemoryConfirmFlow::Delete {
                snapshot,
                display_title,
            } => {
                if let Err(msg) = self.verify_confirm_snapshot(ws, &snapshot, "削除") {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err(msg));
                }
                if let Err(e) = ws.can_remove_memory(snapshot.slot_index) {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err(format_destructive_error_ja(
                        ws,
                        snapshot.slot_index,
                        "一覧から削除",
                        &e.to_string(),
                    )));
                }
                self.confirm_flow = MemoryConfirmFlow::None;
                ws.remove_memory(snapshot.slot_index)
                    .map_err(|e| self.set_err(format!("思い出を削除できません: {e}")))?;
                self.uncommitted_drafts.remove(&snapshot.memory_uid);
                self.clear_clean_tag_view_state();
                self.reconcile_with_workspace(ws);
                self.set_ok(format!(
                    "枠 {}「{}」を一覧から削除しました。",
                    snapshot.slot_index + 1,
                    display_title
                ));
                Ok(())
            }
            MemoryConfirmFlow::ReplaceWithPlaceholder {
                snapshot,
                display_title,
            } => {
                if let Err(msg) = self.verify_confirm_snapshot(ws, &snapshot, "置換") {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err(msg));
                }
                if snapshot.is_placeholder {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err("すでに空白保持枠です。"));
                }
                if let Err(e) = ws.can_replace_memory_with_placeholder(snapshot.slot_index) {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err(format_destructive_error_ja(
                        ws,
                        snapshot.slot_index,
                        "空白保持枠へ置換",
                        &e.to_string(),
                    )));
                }
                self.confirm_flow = MemoryConfirmFlow::None;
                ws.replace_memory_with_placeholder(snapshot.slot_index)
                    .map_err(|e| self.set_err(format!("空白保持枠へ置換できません: {e}")))?;
                self.uncommitted_drafts.remove(&snapshot.memory_uid);
                self.clear_clean_tag_view_state();
                self.reconcile_with_workspace(ws);
                self.set_ok(format!(
                    "枠 {}「{}」を空白保持枠へ置換しました。",
                    snapshot.slot_index + 1,
                    display_title
                ));
                Ok(())
            }
            MemoryConfirmFlow::ConvertToNormal { snapshot } => {
                if let Err(msg) = self.verify_confirm_snapshot(ws, &snapshot, "変換") {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err(msg));
                }
                if !snapshot.is_placeholder {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self.set_err("すでに通常思い出です。"));
                }
                self.confirm_flow = MemoryConfirmFlow::None;
                ws.convert_placeholder_to_normal_auto_id(snapshot.slot_index)
                    .map_err(|e| self.set_err(format!("通常思い出へ変換できません: {e}")))?;
                self.uncommitted_drafts.remove(&snapshot.memory_uid);
                self.clear_clean_tag_view_state();
                self.reconcile_with_workspace(ws);
                self.set_ok(format!(
                    "枠 {} を通常思い出へ変換しました。",
                    snapshot.slot_index + 1
                ));
                Ok(())
            }
            MemoryConfirmFlow::UncommittedConflict {
                memory_uid,
                origin_uid: expected_origin,
                slot_index: expected_slot,
                committed_record: expected_rec,
                draft_snapshot,
                pending_action,
                ..
            } => {
                let live_draft = self.uncommitted_drafts.get(&memory_uid).cloned();
                if live_draft != draft_snapshot {
                    self.confirm_flow = MemoryConfirmFlow::None;
                    return Err(self
                        .set_err("確認後に未反映入力が変化したため、破棄と続行を中止しました。"));
                }
                if let (Some(slot), Some(origin)) = (expected_slot, expected_origin) {
                    let valid = ws.memory_slot_summary(slot).is_some_and(|s| {
                        s.memory_uid == memory_uid
                            && s.origin_uid == origin
                            && expected_rec.as_ref().is_none_or(|r| &s.record == r)
                    });
                    if !valid {
                        self.confirm_flow = MemoryConfirmFlow::None;
                        self.reconcile_with_workspace(ws);
                        return Err(self.set_err(
                            "確認後に対象の思い出が変化したため、破棄と続行を中止しました。",
                        ));
                    }
                }
                // Re-validate pending action target BEFORE discarding the draft or executing.
                match &pending_action {
                    PendingMemoryConflictAction::Delete {
                        origin_uid,
                        slot_index,
                    } => {
                        if !ws.memories_section_editable()
                            || ws.memory_slot_summary(*slot_index).is_none_or(|s| {
                                s.memory_uid != memory_uid || s.origin_uid != *origin_uid
                            })
                            || ws.can_remove_memory(*slot_index).is_err()
                        {
                            self.confirm_flow = MemoryConfirmFlow::None;
                            self.reconcile_with_workspace(ws);
                            return Err(self.set_err(
                                "確認後に対象の思い出が変化したか削除不可となったため、未反映入力の破棄と削除を中止しました。",
                            ));
                        }
                    }
                    PendingMemoryConflictAction::ReplaceWithPlaceholder {
                        origin_uid,
                        slot_index,
                    } => {
                        if !ws.memories_section_editable()
                            || ws.memory_slot_summary(*slot_index).is_none_or(|s| {
                                s.memory_uid != memory_uid
                                    || s.origin_uid != *origin_uid
                                    || s.record.is_placeholder
                            })
                            || ws.can_replace_memory_with_placeholder(*slot_index).is_err()
                        {
                            self.confirm_flow = MemoryConfirmFlow::None;
                            self.reconcile_with_workspace(ws);
                            return Err(self.set_err(
                                "確認後に対象の思い出が変化したか置換不可となったため、未反映入力の破棄と置換を中止しました。",
                            ));
                        }
                    }
                    PendingMemoryConflictAction::ConvertToNormal {
                        origin_uid,
                        slot_index,
                    } => {
                        if !ws.memories_section_editable()
                            || ws.memory_slot_summary(*slot_index).is_none_or(|s| {
                                s.memory_uid != memory_uid
                                    || s.origin_uid != *origin_uid
                                    || !s.record.is_placeholder
                            })
                        {
                            self.confirm_flow = MemoryConfirmFlow::None;
                            self.reconcile_with_workspace(ws);
                            return Err(self.set_err(
                                "確認後に対象の思い出枠が変化したため、未反映入力の破棄と変換を中止しました。",
                            ));
                        }
                    }
                    PendingMemoryConflictAction::Move {
                        origin_uid,
                        from_pos,
                        to_pos,
                    } => {
                        let valid = ws.memory_slot_summary(*from_pos).is_some_and(|s| {
                            s.memory_uid == memory_uid && s.origin_uid == *origin_uid
                        }) && check_move_eligibility(ws, *from_pos, *to_pos).0.is_ok();
                        if !valid {
                            self.confirm_flow = MemoryConfirmFlow::None;
                            self.reconcile_with_workspace(ws);
                            return Err(self.set_err(
                                "確認後に対象の思い出が変化したか移動不可となったため、未反映入力の破棄と移動を中止しました。",
                            ));
                        }
                    }
                    PendingMemoryConflictAction::Undo => {
                        if let Some(target_summaries) = ws.peek_undo_memory_slot_summaries() {
                            self.check_history_target_for_uncommitted_excluding(
                                &target_summaries,
                                "元に戻す",
                                Some(memory_uid),
                            )
                            .map_err(|e| {
                                self.confirm_flow = MemoryConfirmFlow::None;
                                self.set_err(e)
                            })?;
                        }
                    }
                    PendingMemoryConflictAction::Redo => {
                        if let Some(target_summaries) = ws.peek_redo_memory_slot_summaries() {
                            self.check_history_target_for_uncommitted_excluding(
                                &target_summaries,
                                "やり直す",
                                Some(memory_uid),
                            )
                            .map_err(|e| {
                                self.confirm_flow = MemoryConfirmFlow::None;
                                self.set_err(e)
                            })?;
                        }
                    }
                    PendingMemoryConflictAction::Apply => {}
                }

                self.uncommitted_drafts.remove(&memory_uid);
                self.clear_clean_tag_view_state();
                self.confirm_flow = MemoryConfirmFlow::None;
                self.reconcile_with_workspace(ws);
                match pending_action {
                    PendingMemoryConflictAction::Delete { slot_index, .. } => {
                        self.selected_memory_uid =
                            ws.memory_slot_summary(slot_index).map(|s| s.memory_uid);
                        self.request_delete_selected(ws)
                    }
                    PendingMemoryConflictAction::ReplaceWithPlaceholder { slot_index, .. } => {
                        self.selected_memory_uid =
                            ws.memory_slot_summary(slot_index).map(|s| s.memory_uid);
                        self.request_replace_selected_with_placeholder(ws)
                    }
                    PendingMemoryConflictAction::ConvertToNormal { slot_index, .. } => {
                        self.selected_memory_uid =
                            ws.memory_slot_summary(slot_index).map(|s| s.memory_uid);
                        self.request_convert_selected_to_normal(ws)
                    }
                    PendingMemoryConflictAction::Move {
                        from_pos, to_pos, ..
                    } => self.move_memory(ws, from_pos, to_pos),
                    PendingMemoryConflictAction::Apply => {
                        self.set_ok("競合していた未反映入力を破棄しました。");
                        Ok(())
                    }
                    PendingMemoryConflictAction::Undo => {
                        ws.undo()
                            .map_err(|e| self.set_err(format!("元に戻せません: {e}")))?;
                        self.reconcile_with_workspace(ws);
                        Ok(())
                    }
                    PendingMemoryConflictAction::Redo => {
                        ws.redo()
                            .map_err(|e| self.set_err(format!("やり直せません: {e}")))?;
                        self.reconcile_with_workspace(ws);
                        Ok(())
                    }
                }
            }
        }
    }

    // --- Undo / Redo uncommitted guards ---

    fn check_history_target_for_uncommitted_excluding(
        &self,
        target_summaries: &[MemoryHistorySlotSummary],
        action_label: &str,
        exclude_uid: Option<u64>,
    ) -> Result<(), String> {
        let by_uid: BTreeMap<u64, &MemoryHistorySlotSummary> =
            target_summaries.iter().map(|s| (s.memory_uid, s)).collect();
        for draft in self.uncommitted_drafts.values() {
            if exclude_uid == Some(draft.memory_uid) {
                continue;
            }
            if !draft.is_modified_from_committed() && !draft.has_conflict {
                continue;
            }
            let Some(target) = by_uid.get(&draft.memory_uid) else {
                return Err(format!(
                    "未反映入力のある思い出が「{action_label}」で消失するため保留しました。先に反映または「未反映を破棄」してください。"
                ));
            };
            if draft.origin_uid != target.origin_uid {
                return Err(format!(
                    "未反映入力のある思い出が「{action_label}」で別項目へ入れ替わるため保留しました。先に反映または「未反映を破棄」してください。"
                ));
            }
            if draft.committed_record_snapshot.is_placeholder != target.record.is_placeholder {
                return Err(format!(
                    "未反映入力のある思い出の種別が「{action_label}」で変化するため保留しました。先に反映または「未反映を破棄」してください。"
                ));
            }
            if draft.committed_record_snapshot != target.record {
                return Err(format!(
                    "未反映入力のある思い出の確定内容が「{action_label}」で変化するため保留しました。先に反映または「未反映を破棄」してください。"
                ));
            }
        }
        Ok(())
    }

    fn check_history_target_for_uncommitted(
        &self,
        target_summaries: &[MemoryHistorySlotSummary],
        action_label: &str,
    ) -> Result<(), String> {
        self.check_history_target_for_uncommitted_excluding(target_summaries, action_label, None)
    }

    pub fn check_undo_for_uncommitted(&self, ws: &SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err("日本語 IME 変換中は「元に戻す」を実行できません。".to_owned());
        }
        if self.has_active_confirm() {
            return Err(CONFIRM_ACTIVE_GUARD_MSG.to_owned());
        }
        let Some(target_summaries) = ws.peek_undo_memory_slot_summaries() else {
            return Ok(());
        };
        self.check_history_target_for_uncommitted(&target_summaries, "元に戻す")
    }

    pub fn check_redo_for_uncommitted(&self, ws: &SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err("日本語 IME 変換中は「やり直す」を実行できません。".to_owned());
        }
        if self.has_active_confirm() {
            return Err(CONFIRM_ACTIVE_GUARD_MSG.to_owned());
        }
        let Some(target_summaries) = ws.peek_redo_memory_slot_summaries() else {
            return Ok(());
        };
        self.check_history_target_for_uncommitted(&target_summaries, "やり直す")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2_editor::{ImeCompositionSource, ImeEditTarget};
    use sheet_app::{ProcessSaveGate, SaveDestination, Session, Sha256Digest, WindowsSaveOps};
    use sheet_core::{
        DEFAULT_MINIMAL_WEBP_ICON, MAX_MEMORY_EXTRA_ATTRS, MAX_RAW_MEMORY_OBJECT_JSON_BYTES,
        NewSheetInputs, ProfileField, StatusField, StatusRank, load_character_sheet,
    };
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-r4g4b-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn blank_html(id: &str) -> Vec<u8> {
        Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: id.to_owned(),
                exported_at: "2027-01-02T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html")
    }

    fn workspace_from_bytes(bytes: Vec<u8>) -> SheetWorkspace {
        SheetWorkspace::open_bytes("synthetic.html", bytes, ProcessSaveGate::new())
            .expect("open workspace")
    }

    fn inject_extra_li_attrs_on_memory(html: Vec<u8>, slot: usize, extra_attrs: &str) -> Vec<u8> {
        let s = String::from_utf8(html).unwrap();
        let needle = format!("data-memory-id=\"mem-{slot}\"");
        let replaced = s.replacen(&needle, &format!("{needle} {extra_attrs}"), 1);
        assert_ne!(
            replaced, s,
            "failed to inject extra HTML attrs on slot {slot}"
        );
        replaced.into_bytes()
    }

    #[test]
    fn g4b_01_memory_list_bounds_0_1_6_7_15_16_and_all_6_commands() {
        let mut ws = workspace_from_bytes(blank_html("g4b-01"));
        let mut state = MemoryTabState::new();

        // 0 memories
        assert!(ws.memories().is_empty());
        state.reconcile_with_workspace(&ws);
        assert_eq!(state.selected_memory_uid(), None);
        assert!(state.row_summaries(&ws).is_empty());
        assert!(state.can_add_normal_memory(&ws).is_ok());
        assert!(state.can_fill_placeholders(&ws).is_ok());

        // 1 memory (HTML display zone)
        let pos0 = state.add_normal_memory(&mut ws).unwrap();
        assert_eq!(pos0, 0);
        let rows = state.row_summaries(&ws);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].zone, MemorySlotZone::HtmlDisplay);
        assert_eq!(rows[0].zone.badge_label(), "[表示枠]");
        assert!(!rows[0].is_placeholder);

        // Add up to 6 (all HtmlDisplay)
        for _ in 1..6 {
            state.add_normal_memory(&mut ws).unwrap();
        }
        assert_eq!(ws.memories().len(), 6);
        assert!(
            state
                .row_summaries(&ws)
                .iter()
                .all(|r| r.zone == MemorySlotZone::HtmlDisplay)
        );

        // 7th memory is JsonOnly
        state.add_normal_memory(&mut ws).unwrap();
        let rows7 = state.row_summaries(&ws);
        assert_eq!(rows7.len(), 7);
        assert_eq!(rows7[5].zone, MemorySlotZone::HtmlDisplay);
        assert_eq!(rows7[6].zone, MemorySlotZone::JsonOnly);
        assert_eq!(rows7[6].zone.badge_label(), "[JSONのみ]");

        // Fill placeholders up to 15
        let added = state.fill_placeholder_memories(&mut ws).unwrap();
        assert_eq!(added, 8);
        assert_eq!(ws.memories().len(), MAX_MEMORIES);
        assert!(state.row_summaries(&ws)[14].is_placeholder);
        assert!(state.can_add_normal_memory(&ws).is_err());
        assert!(state.can_fill_placeholders(&ws).is_err());

        // 16th addition rejected without mutating generation/dirty state
        let gen_before = ws.generation();
        assert!(state.add_normal_memory(&mut ws).is_err());
        assert_eq!(ws.memories().len(), MAX_MEMORIES);
        assert_eq!(ws.generation(), gen_before);

        // Move across 6<->7 boundary (slot 5 -> 6 and back 6 -> 5)
        let uid5 = ws.memory_slot_summary(5).unwrap().memory_uid;
        assert!(state.select_slot_by_uid(uid5, &ws));
        state.move_selected_down(&mut ws).unwrap();
        assert_eq!(ws.memory_slot_summary(6).unwrap().memory_uid, uid5);
        assert_eq!(state.selected_slot_index(&ws), Some(6));
        state.move_selected_up(&mut ws).unwrap();
        assert_eq!(ws.memory_slot_summary(5).unwrap().memory_uid, uid5);

        // Replace normal with placeholder (via confirmation)
        state
            .request_replace_selected_with_placeholder(&ws)
            .unwrap();
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::ReplaceWithPlaceholder { .. }
        ));
        state.confirm_active_flow(&mut ws).unwrap();
        assert!(ws.memories()[5].is_placeholder);
        // Finding #3: action_eligibility reports Err on already-placeholder slot
        assert!(
            state
                .action_eligibility(&ws, 5)
                .can_replace_placeholder
                .is_err()
        );

        // Convert placeholder back to normal (via confirmation)
        state.request_convert_selected_to_normal(&ws).unwrap();
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::ConvertToNormal { .. }
        ));
        state.confirm_active_flow(&mut ws).unwrap();
        assert!(!ws.memories()[5].is_placeholder);

        // Delete confirmed
        state.request_delete_selected(&ws).unwrap();
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::Delete { .. }
        ));
        state.confirm_active_flow(&mut ws).unwrap();
        assert_eq!(ws.memories().len(), 14);
    }

    #[test]
    fn g4b_02_aud147_shared_eligibility_direct_indirect_and_live_overflow() {
        // 1. Build a sheet with 7 memories where slot 5 (1-based #6) has 33 extra HTML attrs (AUD-147).
        let mut ws_seed = workspace_from_bytes(blank_html("g4b-02"));
        for i in 0..7 {
            let id = format!("mem-{i}");
            let pos = ws_seed.session_mut().add_normal_memory(id).unwrap();
            ws_seed
                .session_mut()
                .commit_memory_edits(
                    pos,
                    format!("記憶{}", i + 1),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    vec![],
                )
                .unwrap();
        }
        let base_bytes = ws_seed.render_draft_bytes().unwrap();
        let attrs: String = (0..=MAX_MEMORY_EXTRA_ATTRS)
            .map(|i| format!("data-extra-{i}=\"v{i}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let restricted_bytes = inject_extra_li_attrs_on_memory(base_bytes, 5, &attrs);

        let mut ws = workspace_from_bytes(restricted_bytes);
        let mut state = MemoryTabState::new();
        state.reconcile_with_workspace(&ws);

        let rows = state.row_summaries(&ws);
        assert!(rows[5].is_preservation_restricted);
        assert!(!rows[5].preservation_issues.is_empty());
        assert!(!rows[6].is_preservation_restricted);

        // Direct eligibility on restricted slot 5 matches Session::can_*
        let elig5 = state.action_eligibility(&ws, 5);
        assert_eq!(elig5.can_remove.is_err(), ws.can_remove_memory(5).is_err());
        assert_eq!(
            elig5.can_replace_placeholder.is_err(),
            ws.can_replace_memory_with_placeholder(5).is_err()
        );
        assert_eq!(
            elig5.can_move_down.is_err(),
            ws.can_move_memory(5, 6).is_err()
        );
        assert!(elig5.can_move_down.is_err());
        assert!(elig5.can_move_up.is_ok()); // within 0..6 stays allowed

        // Indirect push: moving slot 6 -> slot 0 pushes restricted slot 5 -> slot 6 (JSON-only)!
        let (indirect_res, indirect_notice) = check_move_eligibility(&ws, 6, 0);
        assert!(indirect_res.is_err());
        let notice = indirect_notice.expect("indirect push notice must be populated");
        assert!(notice.contains("枠 7"));
        assert!(notice.contains("枠 6"));
        assert!(notice.contains("JSONのみ"));

        // Indirect push on adjacent move_up for slot 6 -> 5? Wait: moving 6 -> 5 pushes 5 -> 6!
        let elig6 = state.action_eligibility(&ws, 6);
        assert!(elig6.can_move_up.is_err());
        assert!(elig6.indirect_push_notice_up.is_some());
        assert!(state.move_memory(&mut ws, 6, 0).is_err());

        // 2. Live-edit JSON overflow (>256 KiB) dynamically turns slot 0 Unpreservable!
        let mut ws_live_seed = workspace_from_bytes(blank_html("g4b-02-live"));
        for i in 0..7 {
            let pos = ws_live_seed
                .session_mut()
                .add_normal_memory(format!("live-{i}"))
                .unwrap();
            ws_live_seed
                .session_mut()
                .commit_memory_edits(
                    pos,
                    format!("ライブ{}", i + 1),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    vec![],
                )
                .unwrap();
        }
        let mut ws_live = workspace_from_bytes(ws_live_seed.render_draft_bytes().unwrap());
        let mut live_state = MemoryTabState::new();
        live_state.reconcile_with_workspace(&ws_live);
        assert!(
            live_state
                .action_eligibility(&ws_live, 0)
                .can_remove
                .is_ok()
        );
        // Overflow slot 0 JSON > 256 KiB
        let huge = "a".repeat(MAX_RAW_MEMORY_OBJECT_JSON_BYTES + 128);
        ws_live
            .session_mut()
            .commit_memory_edits(
                0,
                "巨大".to_owned(),
                huge,
                String::new(),
                String::new(),
                String::new(),
                vec![],
            )
            .unwrap();
        live_state.reconcile_with_workspace(&ws_live);
        let live_rows = live_state.row_summaries(&ws_live);
        assert!(live_rows[0].is_preservation_restricted);
        assert!(
            live_state
                .action_eligibility(&ws_live, 0)
                .can_remove
                .is_err()
        );
        // Undo restores eligibility cleanly!
        assert!(ws_live.undo().unwrap());
        live_state.reconcile_with_workspace(&ws_live);
        assert!(!live_state.row_summaries(&ws_live)[0].is_preservation_restricted);
        assert!(
            live_state
                .action_eligibility(&ws_live, 0)
                .can_remove
                .is_ok()
        );
    }

    #[test]
    fn g4b_03_bound_uncommitted_drafts_recreation_isolation_and_multi_item() {
        let mut ws = workspace_from_bytes(blank_html("g4b-03"));
        let mut state = MemoryTabState::new();
        state.add_normal_memory(&mut ws).unwrap();
        state.add_normal_memory(&mut ws).unwrap();
        let uid0 = ws.memory_slot_summary(0).unwrap().memory_uid;
        let uid1 = ws.memory_slot_summary(1).unwrap().memory_uid;

        // Edit both memories without applying
        state.select_slot_by_uid(uid0, &ws);
        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "未反映0".to_owned())
            .unwrap();
        state.select_slot_by_uid(uid1, &ws);
        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "未反映1".to_owned())
            .unwrap();
        assert_eq!(state.uncommitted_draft_count(), 2);
        assert!(state.has_gui_uncommitted_changes());

        // Applying uid1 clears ONLY uid1; uid0 remains intact! Feedback shows newly committed title.
        state.apply_selected_memory(&mut ws).unwrap();
        assert_eq!(state.uncommitted_draft_count(), 1);
        assert!(state.uncommitted_draft(uid0).is_some());
        assert!(state.uncommitted_draft(uid1).is_none());
        assert!(
            state
                .last_feedback()
                .is_some_and(|(msg, is_err)| !is_err && msg.contains("未反映1"))
        );

        // Reordering moves uid0 from slot 0 -> 1; selection & draft follow uid0!
        state.select_slot_by_uid(uid0, &ws);
        state.move_memory(&mut ws, 0, 1).unwrap();
        assert_eq!(state.selected_slot_index(&ws), Some(1));
        assert_eq!(state.uncommitted_draft(uid0).unwrap().title, "未反映0");

        // Unrelated Tab 1 edit bumps SessionGeneration but does NOT drop uncommitted drafts!
        let gen_before = ws.generation();
        ws.edit_name("別タブ編集").unwrap();
        assert_ne!(ws.generation(), gen_before);
        state.reconcile_with_workspace(&ws);
        assert_eq!(state.uncommitted_draft(uid0).unwrap().title, "未反映0");
        assert!(!state.uncommitted_draft(uid0).unwrap().has_conflict);

        // Recreating slot 1 (normal -> placeholder -> normal) keeps memory_uid but changes origin_uid!
        // Draft MUST be marked conflicting (never silently applied onto the recreated item).
        let orig_uid_before = ws.memory_slot_summary(1).unwrap().origin_uid;
        ws.replace_memory_with_placeholder(1).unwrap();
        ws.convert_placeholder_to_normal_auto_id(1).unwrap();
        let orig_uid_after = ws.memory_slot_summary(1).unwrap().origin_uid;
        assert_ne!(orig_uid_before, orig_uid_after);
        state.reconcile_with_workspace(&ws);
        let d0 = state.uncommitted_draft(uid0).unwrap();
        assert!(d0.has_conflict);
        assert!(d0.conflict_reason.is_some());
        assert!(state.apply_selected_memory(&mut ws).is_err());
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::UncommittedConflict { .. }
        ));
        // Esc dismisses conflict without discarding draft
        state.dismiss_confirm();
        assert!(state.uncommitted_draft(uid0).is_some());

        // Stale UncommittedConflict target rejected BEFORE discarding draft (Finding #1)
        state.request_delete_selected(&ws).unwrap();
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::UncommittedConflict { .. }
        ));
        ws.move_memory(0, 1).unwrap(); // swap slot occupants before confirm!
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert!(
            state.uncommitted_draft(uid0).is_some(),
            "stale conflict confirm must NOT discard draft"
        );
        assert_eq!(ws.memories().len(), 2);

        // Orphaned conflict draft can be listed and dismissed individually (Finding #2)
        let vanished_slot = ws
            .memory_slot_summaries()
            .iter()
            .position(|s| s.memory_uid == uid0)
            .unwrap();
        ws.remove_memory(vanished_slot).unwrap();
        state.reconcile_with_workspace(&ws);
        let orphans = state.orphaned_conflict_drafts(&ws);
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].0, uid0);
        assert!(state.has_gui_uncommitted_changes());
        assert!(state.discard_uncommitted_by_uid(uid0));
        assert!(state.orphaned_conflict_drafts(&ws).is_empty());
        assert!(!state.has_gui_uncommitted_changes());

        // Stale confirmation rejected when target changes before confirm_active_flow
        state.reconcile_with_workspace(&ws);
        state.request_delete_selected(&ws).unwrap();
        ws.replace_memory_with_placeholder(0).unwrap(); // origin_uid changed!
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert_eq!(ws.memories().len(), 1);
    }

    #[test]
    fn g4b_04_tags_empty_dup_order_special_guideline_counter_and_atomic_apply() {
        let dir = temp_dir("g4b-04");
        let orig_path = dir.join("orig.html");
        fs::write(&orig_path, blank_html("g4b-04")).unwrap();
        let ops = WindowsSaveOps;
        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let mut state = MemoryTabState::new();
        state.add_normal_memory(&mut ws).unwrap();

        // Guideline counter > 1000 never truncates or blocks save
        let long_text = format!("先頭\n{}\n末尾<>&\"'", "あ".repeat(1050));
        let (counter_text, over_limit) = format_memory_char_count(&long_text);
        assert!(over_limit);
        assert!(counter_text.contains("（目安）"));
        assert!(!format_memory_char_count("abc").1);

        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "特殊<>&\"'題".to_owned())
            .unwrap();
        state
            .set_selected_text_field(&ws, MemoryTextField::Summary, long_text.clone())
            .unwrap();
        state
            .set_selected_text_field(&ws, MemoryTextField::Location, "港町\n灯台".to_owned())
            .unwrap();
        state
            .set_selected_text_field(&ws, MemoryTextField::Intent, "意図".to_owned())
            .unwrap();
        state
            .set_selected_text_field(&ws, MemoryTextField::Outcome, "結果".to_owned())
            .unwrap();

        // Tags: empty, duplicates, order, special chars including '|'
        state.set_tag_input_draft(&ws, "t1".to_owned()).unwrap();
        state.add_tag(&ws).unwrap();
        state.select_tag(None, &ws).unwrap();
        state.set_tag_input_draft(&ws, String::new()).unwrap();
        state.add_tag(&ws).unwrap();
        assert_eq!(format_tag_display(""), "（空文字）");
        state
            .set_tag_input_draft(&ws, "a|b<>&\"'".to_owned())
            .unwrap();
        state.add_tag(&ws).unwrap();
        state.set_tag_input_draft(&ws, "t1".to_owned()).unwrap();
        state.add_tag(&ws).unwrap();

        // Update & reorder tags
        state.select_tag(Some(1), &ws).unwrap();
        state.move_selected_tag_down(&ws).unwrap();
        state.move_selected_tag_up(&ws).unwrap();
        state.select_tag(Some(3), &ws).unwrap();
        state.set_tag_input_draft(&ws, "t1".to_owned()).unwrap();
        state.update_selected_tag(&ws).unwrap();

        let expected_tags = vec![
            "t1".to_owned(),
            String::new(),
            "a|b<>&\"'".to_owned(),
            "t1".to_owned(),
        ];

        // Atomic single-Undo apply
        state.apply_selected_memory(&mut ws).unwrap();
        assert_eq!(ws.memories()[0].title, "特殊<>&\"'題");
        assert_eq!(ws.memories()[0].summary, long_text);
        assert_eq!(ws.memories()[0].tags, expected_tags);
        assert!(!state.has_gui_uncommitted_changes());

        // Single Undo reverts ALL 5 fields + tags together!
        assert!(ws.undo().unwrap());
        assert_eq!(ws.memories()[0].title, "");
        assert_eq!(ws.memories()[0].summary, "");
        assert!(ws.memories()[0].tags.is_empty());

        // Single Redo restores ALL 5 fields + tags together!
        assert!(ws.redo().unwrap());
        assert_eq!(ws.memories()[0].title, "特殊<>&\"'題");
        assert_eq!(ws.memories()[0].summary, long_text);
        assert_eq!(ws.memories()[0].tags, expected_tags);

        // Save -> reload preserves >1000 chars and exact tags without truncation
        let dest = dir.join("saved.html");
        ws.save_as(&dest, &SaveDestination::New, &ops).unwrap();
        let reloaded = load_character_sheet(fs::read(&dest).unwrap()).unwrap();
        assert_eq!(reloaded.memories()[0].record.summary, long_text);
        assert_eq!(reloaded.memories()[0].record.tags, expected_tags);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn g4b_05_undo_redo_recovery_readonly_isolation_tab1_to_5_and_source_bytes() {
        let dir = temp_dir("g4b-05");
        let orig_path = dir.join("orig.html");
        let orig_bytes = blank_html("g4b-05");
        fs::write(&orig_path, &orig_bytes).unwrap();
        let orig_sha = Sha256Digest::of(&orig_bytes);
        let ops = WindowsSaveOps;

        // 1. Tab 1–5 continuous edits + SSSE-DRAFT-2 recovery + source bytes untouched
        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        let mut state = MemoryTabState::new();
        ws.edit_name("統合キャラ").unwrap();
        ws.edit_profile_field(ProfileField::BasicSettings, "設定本文")
            .unwrap();
        ws.edit_status_rank(StatusField::Strength, StatusRank::A)
            .unwrap();
        state.add_normal_memory(&mut ws).unwrap();
        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "旅立ち".to_owned())
            .unwrap();
        state.apply_selected_memory(&mut ws).unwrap();

        // Undo guard blocks when an uncommitted draft would be lost/changed
        state
            .set_selected_text_field(&ws, MemoryTextField::Summary, "未反映概要".to_owned())
            .unwrap();
        assert!(state.check_undo_for_uncommitted(&ws).is_err());
        // IME guard blocks Undo/Redo/delete/apply
        ws.begin_ime_for_target(
            ImeCompositionSource::MainMemoryTitle,
            ImeEditTarget::MemoryTitle(ws.memory_slot_summary(0).unwrap().memory_uid),
            "へんかん",
        );
        assert!(state.apply_selected_memory(&mut ws).is_err());
        assert!(state.request_delete_selected(&ws).is_err());
        assert!(state.check_undo_for_uncommitted(&ws).is_err());
        ws.end_ime_for_source(ImeCompositionSource::MainMemoryTitle);
        assert!(state.discard_selected_uncommitted_immediately(&ws));
        assert!(state.check_undo_for_uncommitted(&ws).is_ok());

        // Recovery payload roundtrip (internal UIDs must NEVER appear in payload!)
        let payload = ws.export_recovery_payload();
        assert!(!payload.contains("memory_uid"));
        assert!(!payload.contains("origin_uid"));
        let mut restored =
            SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        restored.apply_recovery_payload(&payload).unwrap();
        assert_eq!(restored.session().name_value(), Some("統合キャラ"));
        assert_eq!(
            restored.session().status_rank(StatusField::Strength),
            Some(StatusRank::A)
        );
        assert_eq!(restored.memories()[0].title, "旅立ち");

        // Save to separate file & verify original source HTML bytes strictly unchanged
        let saved_path = dir.join("saved.html");
        restored
            .save_as(&saved_path, &SaveDestination::New, &ops)
            .unwrap();
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);

        // 2. Read-only whole sheet isolates memories cleanly
        let ro_str = String::from_utf8(orig_bytes.clone()).unwrap();
        let ro_html = ro_str.replacen("\"1.0.0\"", "\"9.9.9\"", 1);
        let mut ro_ws = workspace_from_bytes(ro_html.into_bytes());
        let mut ro_state = MemoryTabState::new();
        assert!(!ro_ws.memories_section_editable());
        assert!(ro_ws.memories_read_only_reason().is_some());
        assert!(ro_state.add_normal_memory(&mut ro_ws).is_err());
        assert!(ro_state.fill_placeholder_memories(&mut ro_ws).is_err());
        assert!(!ro_ws.dirty());

        // 3. Memories-only read-only isolation (Finding #5): missing `ul#memories-value` leaves
        //    Tab 1–4 editing, Undo/Redo, and SSSE-DRAFT-2 recovery fully operational.
        let sec_str = String::from_utf8(orig_bytes).unwrap();
        let sec_html = sec_str.replacen("id=\"memories-value\"", "id=\"memories-broken\"", 1);
        assert_ne!(sec_html, sec_str);
        let mut sec_ws = workspace_from_bytes(sec_html.as_bytes().to_vec());
        let mut sec_state = MemoryTabState::new();
        assert!(!sec_ws.memories_section_editable());
        assert!(sec_ws.memories_read_only_reason().is_some());
        assert!(sec_state.add_normal_memory(&mut sec_ws).is_err());
        assert!(sec_state.fill_placeholder_memories(&mut sec_ws).is_err());
        // Tab 1–2 edits, Undo/Redo, and recovery still work!
        sec_ws.edit_name("区画隔離キャラ").unwrap();
        sec_ws
            .edit_status_rank(StatusField::Strength, StatusRank::S)
            .unwrap();
        let sec_payload = sec_ws.export_recovery_payload();
        assert!(sec_ws.undo().unwrap());
        assert_eq!(
            sec_ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::E)
        );
        assert!(sec_ws.redo().unwrap());
        assert_eq!(
            sec_ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::S)
        );
        let mut sec_restored = workspace_from_bytes(sec_html.into_bytes());
        sec_restored.apply_recovery_payload(&sec_payload).unwrap();
        assert_eq!(sec_restored.session().name_value(), Some("区画隔離キャラ"));
        assert_eq!(
            sec_restored.session().status_rank(StatusField::Strength),
            Some(StatusRank::S)
        );
        assert!(!sec_restored.memories_section_editable());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aud_148_tag_input_draft_preserved_per_memory_and_guarded() {
        let mut ws = workspace_from_bytes(blank_html("aud148"));
        let mut state = MemoryTabState::new();
        let _ = state.add_normal_memory(&mut ws).unwrap();
        let _ = state.add_normal_memory(&mut ws).unwrap();
        // Seed memory A with existing tag "t1" for "t1" -> "" test.
        ws.commit_memory_edits(
            0,
            "記憶A".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            vec!["t1".to_owned(), "t2".to_owned()],
        )
        .unwrap();
        state.reconcile_with_workspace(&ws);
        assert!(state.select_slot_by_index(0, &ws));
        assert!(!state.has_gui_uncommitted_changes());

        // 1. New tag input on memory A without clicking Add -> dirty + summary + badge.
        state
            .set_tag_input_draft(&ws, "未確定タグA".to_owned())
            .unwrap();
        assert!(state.has_dirty_tag_input());
        assert!(state.has_gui_uncommitted_changes());
        assert!(
            state
                .gui_uncommitted_summary()
                .is_some_and(|s| s.contains("思い出未反映入力 1 件"))
        );
        let rows = state.row_summaries(&ws);
        assert!(rows[0].has_uncommitted_draft);
        assert!(!rows[1].has_uncommitted_draft);

        // 2. Selecting another existing tag while tag input is dirty must refuse silent overwrite.
        assert!(state.select_tag(Some(0), &ws).is_err());
        assert_eq!(state.tag_input_draft(), "未確定タグA");

        // 3. Switch A -> B -> A: B is clean & empty, A restores exact dirty tag input.
        assert!(state.select_slot_by_index(1, &ws));
        assert_eq!(state.tag_input_draft(), "");
        assert!(!state.has_dirty_tag_input());
        assert!(state.select_slot_by_index(0, &ws));
        assert_eq!(state.tag_input_draft(), "未確定タグA");
        assert!(state.has_dirty_tag_input());

        // 4. Reorder memory A (0 -> 1) preserves dirty tag input tied to memory A's UID.
        let uid_a = ws.memory_slot_summary(0).unwrap().memory_uid;
        state.move_memory(&mut ws, 0, 1).unwrap();
        assert_eq!(state.selected_memory_uid(), Some(uid_a));
        assert_eq!(state.selected_slot_index(&ws), Some(1));
        assert_eq!(state.tag_input_draft(), "未確定タグA");
        assert!(state.has_dirty_tag_input());

        // 5. Undo / Redo guard: pure reorder preserves A's committed record & UID so Undo is allowed;
        //    after reverting the reorder, the next Undo would alter A's committed record and MUST be blocked!
        assert!(state.check_undo_for_uncommitted(&ws).is_ok());
        ws.undo().unwrap();
        state.reconcile_with_workspace(&ws);
        assert_eq!(state.selected_slot_index(&ws), Some(0));
        assert_eq!(state.tag_input_draft(), "未確定タグA");
        assert!(state.has_dirty_tag_input());
        assert!(state.check_undo_for_uncommitted(&ws).is_err());

        // 6. apply_selected_memory must NOT silently discard or auto-add dirty tag input.
        let g0 = ws.session().generation();
        let d0 = ws.dirty();
        assert!(state.apply_selected_memory(&mut ws).is_err());
        assert_eq!(state.tag_input_draft(), "未確定タグA");
        assert_eq!(ws.memories()[0].tags, vec!["t1", "t2"]);
        assert_eq!(ws.session().generation(), g0);
        assert_eq!(ws.dirty(), d0);

        // 7. Explicit "入力クリア" clears only tag input draft (preserves edited title).
        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "編集題A".to_owned())
            .unwrap();
        state.clear_tag_input_draft(&ws).unwrap();
        assert_eq!(state.tag_input_draft(), "");
        assert!(!state.has_dirty_tag_input());
        assert!(state.has_gui_uncommitted_changes());
        assert_eq!(state.detail_record(&ws, 0).unwrap().title, "編集題A");
        state.apply_selected_memory(&mut ws).unwrap();
        assert!(!state.has_gui_uncommitted_changes());

        // 8. Selecting existing tag "t1" is clean; clearing it to "" IS dirty!
        state.select_tag(Some(0), &ws).unwrap();
        assert_eq!(state.tag_input_draft(), "t1");
        assert!(!state.has_dirty_tag_input());
        assert!(!state.has_gui_uncommitted_changes());
        state.set_tag_input_draft(&ws, String::new()).unwrap();
        assert!(state.has_dirty_tag_input());
        assert!(state.has_gui_uncommitted_changes());
        assert!(state.select_slot_by_index(1, &ws));
        assert!(state.select_slot_by_index(0, &ws));
        assert_eq!(state.selected_tag_index(), Some(0));
        assert_eq!(state.tag_input_draft(), "");
        assert!(state.has_dirty_tag_input());
        assert!(state.apply_selected_memory(&mut ws).is_err());

        // Reverting "" -> "t1" restores clean state.
        state.set_tag_input_draft(&ws, "t1".to_owned()).unwrap();
        assert!(!state.has_dirty_tag_input());
        assert!(!state.has_gui_uncommitted_changes());

        // 9. Update existing tag with empty string & duplicate preserves exact order.
        state.set_tag_input_draft(&ws, String::new()).unwrap();
        state.update_selected_tag(&ws).unwrap();
        assert!(!state.has_dirty_tag_input());
        state.apply_selected_memory(&mut ws).unwrap();
        assert_eq!(ws.memories()[0].tags, vec!["", "t2"]);

        // 10. Dirty tag input under IME composing blocks mutation and keeps text intact.
        state
            .set_tag_input_draft(&ws, "IME保持タグ".to_owned())
            .unwrap();
        ws.begin_ime_composition("変換中");
        assert!(state.set_tag_input_draft(&ws, "別".to_owned()).is_err());
        assert!(state.clear_tag_input_draft(&ws).is_err());
        assert!(state.add_tag(&ws).is_err());
        ws.cancel_ime_composition();
        assert_eq!(state.tag_input_draft(), "IME保持タグ");

        // 11. Same-slot placeholder replacement/recreation conflicts rather than silently clearing.
        let uid0 = ws.memory_slot_summary(0).unwrap().memory_uid;
        ws.replace_memory_with_placeholder(0).unwrap();
        ws.convert_placeholder_to_normal_auto_id(0).unwrap();
        state.reconcile_with_workspace(&ws);
        let d = state.uncommitted_draft(uid0).unwrap();
        assert!(d.has_conflict);
        assert_eq!(d.tag_input_text, "IME保持タグ");
        assert!(state.has_gui_uncommitted_changes());

        // 12. Discard clears dirty tag input cleanly.
        state.discard_uncommitted_by_uid(uid0);
        assert!(!state.has_gui_uncommitted_changes());
        assert_eq!(state.tag_input_draft(), "");
    }

    #[test]
    fn aud_150_confirm_flow_guards_post_request_edits_and_state_changes() {
        let mut ws = workspace_from_bytes(blank_html("aud150"));
        let mut state = MemoryTabState::new();
        let _ = state.add_normal_memory(&mut ws).unwrap();
        let _ = state.add_normal_memory(&mut ws).unwrap();
        assert!(state.select_slot_by_index(0, &ws));

        // 1. Delete confirm on clean memory 0: competing edits/moves/switches blocked while open.
        state.request_delete_selected(&ws).unwrap();
        assert!(state.has_active_confirm());
        assert!(
            state
                .set_selected_text_field(&ws, MemoryTextField::Title, "確認中の新入力".to_owned())
                .is_err()
        );
        assert!(
            state
                .set_tag_input_draft(&ws, "確認中タグ".to_owned())
                .is_err()
        );
        assert!(!state.select_slot_by_index(1, &ws));
        assert!(state.move_memory(&mut ws, 0, 1).is_err());
        assert!(
            state
                .request_replace_selected_with_placeholder(&ws)
                .is_err()
        );
        assert!(state.add_normal_memory(&mut ws).is_err());
        assert!(state.fill_placeholder_memories(&mut ws).is_err());
        assert!(state.apply_selected_memory(&mut ws).is_err());
        assert!(state.check_undo_for_uncommitted(&ws).is_err());
        assert!(state.check_redo_for_uncommitted(&ws).is_err());

        // Esc dismiss restores clean idle state with zero mutation.
        state.dismiss_confirm();
        assert!(!state.has_active_confirm());
        assert_eq!(ws.memories().len(), 2);

        // 2. Programmatic / CompareWindow / Undo state change while Delete confirm is open:
        //    confirm_active_flow MUST reject stale snapshot with zero mutation!
        state.request_delete_selected(&ws).unwrap();
        let g_before = ws.session().generation();
        let d_before = ws.dirty();
        // External edit changes committed record of slot 0 (same UID & origin UID!).
        ws.commit_memory_edits(
            0,
            "外部編集タイトル".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            vec![],
        )
        .unwrap();
        let g_after_ext = ws.session().generation();
        let d_after_ext = ws.dirty();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert!(!state.has_active_confirm());
        assert_eq!(ws.memories().len(), 2);
        assert_eq!(ws.memories()[0].title, "外部編集タイトル");
        assert_eq!(ws.session().generation(), g_after_ext);
        assert_eq!(ws.dirty(), d_after_ext);
        let _ = (g_before, d_before);

        // 3. Reorder while ReplaceWithPlaceholder confirm is open -> rejected, zero mutation.
        state
            .request_replace_selected_with_placeholder(&ws)
            .unwrap();
        ws.move_memory(0, 1).unwrap();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert!(!ws.memories()[0].is_placeholder);
        assert!(!ws.memories()[1].is_placeholder);

        // 4. Undo while Delete confirm is open -> rejected, zero mutation.
        state.reconcile_with_workspace(&ws);
        assert!(state.select_slot_by_index(1, &ws));
        state.request_delete_selected(&ws).unwrap();
        ws.undo().unwrap();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert_eq!(ws.memories().len(), 2);

        // 5. Same-UID record change during DiscardUncommitted confirm -> rejected, draft kept!
        state.reconcile_with_workspace(&ws);
        assert!(state.select_slot_by_index(0, &ws));
        state
            .set_selected_text_field(&ws, MemoryTextField::Title, "保護する未反映".to_owned())
            .unwrap();
        assert!(state.request_discard_selected_uncommitted(&ws));
        ws.commit_memory_edits(
            0,
            "別窓確定".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            vec![],
        )
        .unwrap();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        let uid0 = ws.memory_slot_summary(0).unwrap().memory_uid;
        assert_eq!(
            state.uncommitted_draft(uid0).unwrap().title,
            "保護する未反映"
        );

        // 6. Confirm blocked during IME composition (keeps confirm open until IME ends).
        state.discard_uncommitted_by_uid(uid0);
        state.reconcile_with_workspace(&ws);
        state.request_delete_selected(&ws).unwrap();
        ws.begin_ime_composition("変換中");
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert!(state.has_active_confirm());
        ws.cancel_ime_composition();
        assert_eq!(ws.memories().len(), 2);
        state.dismiss_confirm();

        // 7. ConvertToNormal confirm rejects if slot 0 changes from placeholder to normal externally.
        ws.replace_memory_with_placeholder(0).unwrap();
        state.reconcile_with_workspace(&ws);
        state.request_convert_selected_to_normal(&ws).unwrap();
        ws.convert_placeholder_to_normal_auto_id(0).unwrap();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert!(!state.has_active_confirm());

        // 8. UncommittedConflict rejects if underlying draft changes externally.
        state.reconcile_with_workspace(&ws);
        state
            .set_selected_text_field(&ws, MemoryTextField::Summary, "競合前入力".to_owned())
            .unwrap();
        state.request_delete_selected(&ws).unwrap();
        assert!(matches!(
            state.confirm_flow(),
            MemoryConfirmFlow::UncommittedConflict { .. }
        ));
        state.uncommitted_drafts.get_mut(&uid0).unwrap().summary = "変更後入力".to_owned();
        assert!(state.confirm_active_flow(&mut ws).is_err());
        assert_eq!(ws.memories().len(), 2);
        assert_eq!(state.uncommitted_draft(uid0).unwrap().summary, "変更後入力");
    }

    #[test]
    fn aud_148_dirty_tag_input_blocks_delete_button_and_key_without_loss() {
        let mut ws = workspace_from_bytes(blank_html("aud148-residual"));
        let mut state = MemoryTabState::new();
        state.add_normal_memory(&mut ws).unwrap();
        state.add_normal_memory(&mut ws).unwrap();
        let uid0 = ws.memory_slot_summary(0).unwrap().memory_uid;
        ws.commit_memory_edits(
            0,
            "記憶A".to_owned(),
            "概要A".to_owned(),
            "場所A".to_owned(),
            "意図A".to_owned(),
            "結果A".to_owned(),
            vec!["冒険".to_owned(), "旅".to_owned()],
        )
        .unwrap();
        ws.commit_memory_edits(
            1,
            "記憶B".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            vec!["別タグ".to_owned()],
        )
        .unwrap();
        state.reconcile_with_workspace(&ws);
        assert!(state.select_slot_by_index(0, &ws));
        state.select_tag(Some(0), &ws).unwrap();
        assert_eq!(state.tag_input_draft(), "冒険");

        // 1. Dirty edit "冒険" -> "冒険者ギルド探索" WITHOUT update: delete MUST be rejected.
        state
            .set_tag_input_draft(&ws, "冒険者ギルド探索".to_owned())
            .unwrap();
        assert!(state.has_dirty_tag_input());
        let gen_before = ws.session().generation();
        let dirty_before = ws.dirty();
        let err = state
            .remove_selected_tag(&ws)
            .expect_err("AUD-148 residual: dirty tag input must block delete");
        assert!(err.contains("未確定") || err.contains("更新") || err.contains("入力クリア"));
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["冒険", "旅"]
        );
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");
        assert!(state.has_dirty_tag_input());
        assert_eq!(state.selected_tag_index(), Some(0));
        assert_eq!(ws.session().generation(), gen_before);
        assert_eq!(ws.dirty(), dirty_before);
        assert_eq!(ws.memories()[0].tags, vec!["冒険", "旅"]);

        // 2. Existing tag edited to empty string "" (still dirty) MUST block delete.
        state.set_tag_input_draft(&ws, String::new()).unwrap();
        assert!(state.has_dirty_tag_input());
        assert!(state.remove_selected_tag(&ws).is_err());
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["冒険", "旅"]
        );
        assert_eq!(state.tag_input_draft(), "");
        assert!(state.has_dirty_tag_input());

        // Restore dirty text for downstream checks.
        state
            .set_tag_input_draft(&ws, "冒険者ギルド探索".to_owned())
            .unwrap();

        // 3. Tag move down/up while dirty swaps tag order WITHOUT losing dirty input.
        state.move_selected_tag_down(&ws).unwrap();
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["旅", "冒険"]
        );
        assert_eq!(state.selected_tag_index(), Some(1));
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");
        assert!(state.has_dirty_tag_input());
        state.move_selected_tag_up(&ws).unwrap();
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["冒険", "旅"]
        );
        assert_eq!(state.selected_tag_index(), Some(0));
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");
        assert!(state.has_dirty_tag_input());

        // 4. Selecting another tag while dirty is rejected (both next from 0 and prev from 1).
        assert!(state.select_tag(Some(1), &ws).is_err());
        assert!(state.select_next_tag(&ws).is_err());
        state.move_selected_tag_down(&ws).unwrap();
        assert_eq!(state.selected_tag_index(), Some(1));
        assert!(state.select_prev_tag(&ws).is_err());
        state.move_selected_tag_up(&ws).unwrap();
        assert_eq!(state.selected_tag_index(), Some(0));
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");

        // 5. Memory switch A -> B -> A preserves A's dirty tag input and isolates B.
        assert!(state.select_slot_by_index(1, &ws));
        assert!(!state.has_dirty_tag_input());
        assert_eq!(state.tag_input_draft(), "");
        assert!(state.select_slot_by_index(0, &ws));
        assert!(state.has_dirty_tag_input());
        assert_eq!(state.selected_tag_index(), Some(0));
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");

        // 6. Body apply is blocked while dirty tag input exists; unrelated Undo preserves A's dirty input,
        //    while Undo affecting A itself is blocked by check_undo_for_uncommitted.
        assert!(state.apply_selected_memory(&mut ws).is_err());
        assert!(state.check_undo_for_uncommitted(&ws).is_ok()); // latest undo targets memory B (slot 1)
        ws.undo().unwrap();
        state.reconcile_with_workspace(&ws);
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");
        assert!(state.has_dirty_tag_input());
        // Now latest undo targets memory A (slot 0) itself -> check_undo_for_uncommitted MUST reject!
        assert!(state.check_undo_for_uncommitted(&ws).is_err());
        // Redo restores memory B cleanly without losing A's dirty tag input.
        ws.redo().unwrap();
        state.reconcile_with_workspace(&ws);
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");

        // 7. IME composing & post-commit guard preserve dirty input and reject delete.
        ws.begin_ime_composition("変換中");
        assert!(state.remove_selected_tag(&ws).is_err());
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");
        ws.cancel_ime_composition();
        state.mark_ime_commit_enter_guard();
        assert!(state.consume_ime_commit_enter_guard());
        assert!(!state.consume_ime_commit_enter_guard());
        assert_eq!(state.tag_input_draft(), "冒険者ギルド探索");

        // 8. Explicit clear_tag_input_draft clears dirty state so delete succeeds.
        state.clear_tag_input_draft(&ws).unwrap();
        assert!(!state.has_dirty_tag_input());
        state.select_tag(Some(0), &ws).unwrap();
        state.remove_selected_tag(&ws).unwrap();
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["旅"]);

        // 9. Single last tag edited -> delete rejected; after clear -> delete empties tags.
        state.select_tag(Some(0), &ws).unwrap();
        state
            .set_tag_input_draft(&ws, "最後の編集".to_owned())
            .unwrap();
        assert!(state.remove_selected_tag(&ws).is_err());
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["旅"]);
        assert_eq!(state.tag_input_draft(), "最後の編集");
        state.clear_tag_input_draft(&ws).unwrap();
        state.select_tag(Some(0), &ws).unwrap();
        state.remove_selected_tag(&ws).unwrap();
        assert!(state.detail_record(&ws, 0).unwrap().tags.is_empty());

        // 10. Duplicate tags edited -> delete rejected; after update -> deletes only selected index.
        state.set_tag_input_draft(&ws, "重複".to_owned()).unwrap();
        state.add_tag(&ws).unwrap();
        state.set_tag_input_draft(&ws, "重複".to_owned()).unwrap();
        state.add_tag(&ws).unwrap();
        state.select_tag(Some(0), &ws).unwrap();
        state
            .set_tag_input_draft(&ws, "重複更新".to_owned())
            .unwrap();
        assert!(state.remove_selected_tag(&ws).is_err());
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["重複", "重複"]
        );
        state.update_selected_tag(&ws).unwrap();
        assert_eq!(
            state.detail_record(&ws, 0).unwrap().tags,
            vec!["重複更新", "重複"]
        );
        state.remove_selected_tag(&ws).unwrap();
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["重複"]);

        // 11. Empty tag "" edited -> delete rejected; clean "" tag deletes normally.
        state.select_tag(None, &ws).unwrap();
        state.set_tag_input_draft(&ws, String::new()).unwrap();
        state.add_tag(&ws).unwrap();
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["重複", ""]);
        state.select_tag(Some(1), &ws).unwrap();
        state
            .set_tag_input_draft(&ws, "空から編集".to_owned())
            .unwrap();
        assert!(state.remove_selected_tag(&ws).is_err());
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["重複", ""]);
        state.clear_tag_input_draft(&ws).unwrap();
        state.select_tag(Some(1), &ws).unwrap();
        state.remove_selected_tag(&ws).unwrap();
        assert_eq!(state.detail_record(&ws, 0).unwrap().tags, vec!["重複"]);

        // 12. Discard cleans up cleanly and leaves Session untouched.
        state.discard_uncommitted_by_uid(uid0);
        assert_eq!(ws.memories()[0].tags, vec!["冒険", "旅"]);
    }
}
