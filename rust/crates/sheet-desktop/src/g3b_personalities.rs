// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G3b view state model for Tab 4 (Personality Keywords editor).
//!
//! Editing semantics stay strictly in `sheet-core` and `sheet-app::Session`.
//! This module manages only UI filter/search/selection/feedback state, validates
//! bundled 150-entry catalog membership before delegating edits, and handles
//! drag-and-drop payload validation with zero state or history mutation on error.

use std::collections::HashSet;

use sheet_core::{
    CoreError, PersonalityCatalog, PersonalityKeywordRecord, bundled_personality_catalog,
};

use crate::g2_editor::SheetWorkspace;

/// Maximum contiguous personality keyword slots defined by v2.3.0 / ADR 0005.
pub const MAX_PERSONALITY_SLOTS: usize = 6;

/// Canonical 5 personality systems in v2.3.0 display order.
pub const PERSONALITY_SYSTEMS: [&str; 5] = ["力", "知恵", "富", "愛", "法"];

/// Canonical 3 karma axes in v2.3.0 display order.
pub const PERSONALITY_KARMAS: [&str; 3] = ["美徳", "中庸", "悪徳"];

/// Drag-and-drop payload shared between Tab 4 slot rows and catalog rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonalityDragPayload {
    CatalogItem {
        id: i64,
        name: String,
    },
    SelectedSlot {
        slot_index: usize,
        id: i64,
        name: String,
    },
    Invalid {
        reason: String,
    },
}

/// Drop target classification for Tab 4 drag-and-drop operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonalityDropTarget {
    Slot(usize),
    OutsideSlots,
}

/// Formats the live read-only personality keyword reference summary shown in Tab 1 inline compare
/// and the detached `CompareWindow`.
pub fn format_personality_summary(keywords: &[PersonalityKeywordRecord]) -> String {
    if keywords.is_empty() {
        return format!("選択中の性格キーワード（参照）: 0/{MAX_PERSONALITY_SLOTS} 件");
    }
    let names: Vec<&str> = keywords.iter().map(|k| k.name.as_str()).collect();
    format!(
        "選択中の性格キーワード（参照）: {}/{MAX_PERSONALITY_SLOTS} 件（{}）",
        keywords.len(),
        names.join("、")
    )
}

/// Pure UI state model for Tab 4 (Personality Keywords), kept independent of GPUI window handles
/// so filtering, bounds checks, read-only isolation, IME guards, and drop rejection are tested
/// deterministically.
pub struct PersonalityTabState {
    catalog: PersonalityCatalog,
    query: String,
    system_filter: Option<&'static str>,
    karma_filter: Option<&'static str>,
    selected_catalog_id: Option<i64>,
    selected_slot: Option<usize>,
    ime_commit_enter_guard: bool,
    last_feedback: Option<(String, bool)>,
}

impl PersonalityTabState {
    pub fn new() -> Result<Self, CoreError> {
        let catalog = bundled_personality_catalog()?;
        Ok(Self {
            catalog,
            query: String::new(),
            system_filter: None,
            karma_filter: None,
            selected_catalog_id: None,
            selected_slot: None,
            ime_commit_enter_guard: false,
            last_feedback: None,
        })
    }

    pub fn reset_view_state(&mut self) {
        self.query.clear();
        self.system_filter = None;
        self.karma_filter = None;
        self.selected_catalog_id = None;
        self.selected_slot = None;
        self.ime_commit_enter_guard = false;
        self.last_feedback = None;
    }

    pub fn mark_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = true;
    }

    pub fn clear_ime_commit_enter_guard(&mut self) {
        self.ime_commit_enter_guard = false;
    }

    /// Returns `true` once if the preceding `InputEvent::Change` came from committing an IME
    /// composition, preventing the IME-confirm `Enter` from simultaneously adding a keyword.
    pub fn consume_ime_commit_enter_guard(&mut self) -> bool {
        if self.ime_commit_enter_guard {
            self.ime_commit_enter_guard = false;
            true
        } else {
            false
        }
    }

    fn reconcile_selected_catalog(&mut self) {
        if let Some(id) = self.selected_catalog_id {
            let visible = self
                .catalog
                .search(&self.query, self.system_filter, self.karma_filter)
                .iter()
                .any(|item| item.id == id);
            if !visible {
                self.selected_catalog_id = None;
            }
        }
    }

    pub fn catalog(&self) -> &PersonalityCatalog {
        &self.catalog
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Updates the catalog search query. Never touches `Session`, Undo/Redo, or generation.
    /// Clears any candidate that is no longer visible under the updated query.
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    pub const fn system_filter(&self) -> Option<&'static str> {
        self.system_filter
    }

    /// Independently toggles the system filter (`力` / `知恵` / `富` / `愛` / `法`).
    /// Never modifies `karma_filter` or `Session`. Clears hidden stale candidates.
    pub fn toggle_system_filter(&mut self, system: &'static str) {
        if self.system_filter == Some(system) {
            self.system_filter = None;
        } else {
            self.system_filter = Some(system);
        }
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    pub const fn karma_filter(&self) -> Option<&'static str> {
        self.karma_filter
    }

    /// Independently toggles the karma filter (`美徳` / `中庸` / `悪徳`).
    /// Never modifies `system_filter` or `Session`. Clears hidden stale candidates.
    pub fn toggle_karma_filter(&mut self, karma: &'static str) {
        if self.karma_filter == Some(karma) {
            self.karma_filter = None;
        } else {
            self.karma_filter = Some(karma);
        }
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
    }

    /// Clears search query and both filters without affecting selected sheet data or history.
    pub fn clear_filters(&mut self) {
        self.query.clear();
        self.system_filter = None;
        self.karma_filter = None;
        self.ime_commit_enter_guard = false;
        self.reconcile_selected_catalog();
        self.last_feedback = None;
    }

    /// Refuses clearing search/filters while IME composition is active so uncommitted preedit
    /// text is never discarded unexpectedly (AUD-115).
    pub fn clear_filters_guarded(&mut self, is_ime_composing: bool) -> Result<(), String> {
        if is_ime_composing {
            return Err(self.set_err(
                "日本語 IME 変換中のため絞り込みを解除できません。変換を確定または取り消してください。",
            ));
        }
        self.clear_filters();
        Ok(())
    }

    /// Returns catalog entries matching the current search query and independent filters.
    pub fn filtered_items(&self) -> Vec<&PersonalityKeywordRecord> {
        self.catalog
            .search(&self.query, self.system_filter, self.karma_filter)
    }

    pub const fn selected_catalog_id(&self) -> Option<i64> {
        self.selected_catalog_id
    }

    pub fn select_catalog_id(&mut self, id: i64) -> bool {
        if self.catalog.get_by_id(id).is_some() {
            self.selected_catalog_id = Some(id);
            self.ime_commit_enter_guard = false;
            true
        } else {
            false
        }
    }

    /// Returns the 0-based row index of the currently selected catalog candidate within
    /// `filtered_items()`, used to scroll long lists into view (AUD-115).
    pub fn selected_catalog_filtered_index(&self) -> Option<usize> {
        let id = self.selected_catalog_id?;
        self.filtered_items().iter().position(|item| item.id == id)
    }

    /// Moves catalog candidate selection forward inside `filtered_items()` without touching
    /// `Session`, Undo/Redo, or `SessionGeneration`. Returns the new row index for scroll tracking.
    pub fn select_next_catalog_item(&mut self) -> Option<usize> {
        let items = self.filtered_items();
        if items.is_empty() {
            self.selected_catalog_id = None;
            return None;
        }
        let next_idx = match self
            .selected_catalog_id
            .and_then(|id| items.iter().position(|item| item.id == id))
        {
            Some(idx) => (idx + 1).min(items.len() - 1),
            None => 0,
        };
        self.selected_catalog_id = Some(items[next_idx].id);
        self.ime_commit_enter_guard = false;
        Some(next_idx)
    }

    /// Moves catalog candidate selection backward inside `filtered_items()` without touching
    /// `Session`, Undo/Redo, or `SessionGeneration`. Returns the new row index for scroll tracking.
    pub fn select_prev_catalog_item(&mut self) -> Option<usize> {
        let items = self.filtered_items();
        if items.is_empty() {
            self.selected_catalog_id = None;
            return None;
        }
        let prev_idx = match self
            .selected_catalog_id
            .and_then(|id| items.iter().position(|item| item.id == id))
        {
            Some(idx) => idx.saturating_sub(1),
            None => items.len() - 1,
        };
        self.selected_catalog_id = Some(items[prev_idx].id);
        self.ime_commit_enter_guard = false;
        Some(prev_idx)
    }

    pub const fn selected_slot(&self) -> Option<usize> {
        self.selected_slot
    }

    pub fn select_slot(&mut self, slot: usize) {
        if slot < MAX_PERSONALITY_SLOTS {
            self.selected_slot = Some(slot);
        }
    }

    /// Moves slot selection forward within populated contiguous slots (`0..populated_len`).
    /// Never modifies `Session`, Undo/Redo, or `SessionGeneration`.
    pub fn select_next_slot(&mut self, populated_len: usize) -> Option<usize> {
        if populated_len == 0 {
            self.selected_slot = None;
            return None;
        }
        let next = match self.selected_slot {
            Some(idx) if idx < populated_len => (idx + 1).min(populated_len - 1),
            _ => 0,
        };
        self.selected_slot = Some(next);
        Some(next)
    }

    /// Moves slot selection backward within populated contiguous slots (`0..populated_len`).
    /// Never modifies `Session`, Undo/Redo, or `SessionGeneration`.
    pub fn select_prev_slot(&mut self, populated_len: usize) -> Option<usize> {
        if populated_len == 0 {
            self.selected_slot = None;
            return None;
        }
        let prev = match self.selected_slot {
            Some(idx) if idx < populated_len => idx.saturating_sub(1),
            _ => populated_len - 1,
        };
        self.selected_slot = Some(prev);
        Some(prev)
    }

    /// Clamps or clears `selected_slot` after Undo/Redo/removal changes the populated count.
    pub fn reconcile_selected_slot(&mut self, populated_len: usize) {
        if populated_len == 0 {
            self.selected_slot = None;
        } else if let Some(slot) = self.selected_slot
            && slot >= populated_len
        {
            self.selected_slot = Some(populated_len - 1);
        }
    }

    /// Removes the currently selected populated slot via keyboard (`Delete`) or button.
    pub fn remove_selected_slot(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let Some(slot) = self.selected_slot else {
            return Err(self.set_err("削除できる性格キーワードが選択されていません。"));
        };
        self.remove_slot(ws, slot)
    }

    /// Returns `(message, is_error)` for the most recent Tab 4 operation or rejection.
    pub fn last_feedback(&self) -> Option<(&str, bool)> {
        self.last_feedback
            .as_ref()
            .map(|(m, err)| (m.as_str(), *err))
    }

    pub fn is_keyword_assigned(&self, ws: &SheetWorkspace, id: i64) -> bool {
        ws.personalities().iter().any(|k| k.id == id)
    }

    fn set_ok(&mut self, message: impl Into<String>) {
        self.last_feedback = Some((message.into(), false));
    }

    fn set_err(&mut self, message: impl Into<String>) -> String {
        let msg = message.into();
        self.last_feedback = Some((msg.clone(), true));
        msg
    }

    fn check_editable_and_idle(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため性格キーワードを変更できません。変換を確定または取り消してください。",
            ));
        }
        if let Some(reason) = ws.personalities_readonly_reason() {
            return Err(self.set_err(reason));
        }
        Ok(())
    }

    /// Adds a catalog keyword by ID to the next contiguous slot.
    pub fn add_keyword_by_id(&mut self, ws: &mut SheetWorkspace, id: i64) -> Result<(), String> {
        self.ime_commit_enter_guard = false;
        let len = ws.personalities().len();
        self.insert_keyword_at(ws, id, len)
    }

    /// Adds the currently selected catalog entry (used by the `追加` button and non-IME `Enter`).
    pub fn add_selected_catalog_keyword(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        self.ime_commit_enter_guard = false;
        if ws.is_ime_composing() {
            return Err(self.set_err(
                "日本語 IME 変換中のため追加できません。変換を確定または取り消してください。",
            ));
        }
        let Some(id) = self.selected_catalog_id else {
            return Err(self.set_err("追加する性格キーワードをカタログから選択してください。"));
        };
        let filtered = self.filtered_items();
        if !filtered.iter().any(|item| item.id == id) {
            return Err(self.set_err(
                "選択中のキーワードは現在の絞り込み結果に含まれていません。再度選択してください。",
            ));
        }
        self.add_keyword_by_id(ws, id)
    }

    /// Validates that a record matches the bundled 150-entry catalog exactly before adding.
    /// Free-form or tampered keyword creation is strictly prohibited.
    pub fn add_catalog_record(
        &mut self,
        ws: &mut SheetWorkspace,
        record: &PersonalityKeywordRecord,
    ) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        if !self.catalog.contains_exact(record) {
            return Err(self
                .set_err("カタログ外の自由入力キーワードや改変されたレコードは追加できません。"));
        }
        self.add_keyword_by_id(ws, record.id)
    }

    /// Inserts a bundled catalog keyword contiguously at `target_slot.min(current.len())`.
    pub fn insert_keyword_at(
        &mut self,
        ws: &mut SheetWorkspace,
        id: i64,
        target_slot: usize,
    ) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        if target_slot >= MAX_PERSONALITY_SLOTS {
            return Err(self.set_err("指定されたスロット番号が範囲外です（1〜6）。"));
        }
        let Some(record) = self.catalog.get_by_id(id).cloned() else {
            return Err(self.set_err(format!(
                "カタログに存在しない性格キーワード ID ({id}) は追加できません。"
            )));
        };
        let mut next = ws.personalities().to_vec();
        if next.iter().any(|k| k.id == id) {
            return Err(self.set_err(format!(
                "「{}」はすでに選択済みのため重複追加できません。",
                record.name
            )));
        }
        if next.len() >= MAX_PERSONALITY_SLOTS {
            return Err(self.set_err(format!(
                "性格キーワードは最大 {MAX_PERSONALITY_SLOTS} 件までです。先に既存枠を削除してください。"
            )));
        }
        let prev_len = next.len();
        let insert_pos = target_slot.min(prev_len);
        let name = record.name.clone();
        next.insert(insert_pos, record);
        ws.set_personalities(next)
            .map_err(|e| self.set_err(format!("性格キーワードの追加に失敗しました: {e}")))?;
        self.selected_slot = Some(insert_pos);
        self.selected_catalog_id = Some(id);
        let msg = if target_slot < prev_len {
            format!(
                "「{name}」を枠 {} に挿入しました（後続枠を後方へ移動）。",
                insert_pos + 1
            )
        } else if target_slot > prev_len {
            format!(
                "空き枠 {} へのドロップを連続末尾の枠 {} に追加しました（「{name}」）。",
                target_slot + 1,
                insert_pos + 1
            )
        } else {
            format!("「{name}」を枠 {} に追加しました。", insert_pos + 1)
        };
        self.set_ok(msg);
        Ok(())
    }

    /// Removes the keyword at `slot` and compacts all following slots forward.
    pub fn remove_slot(&mut self, ws: &mut SheetWorkspace, slot: usize) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let mut next = ws.personalities().to_vec();
        if slot >= next.len() {
            return Err(self.set_err("削除できる性格キーワードが選択されていません。"));
        }
        let removed = next.remove(slot);
        let new_len = next.len();
        ws.set_personalities(next)
            .map_err(|e| self.set_err(format!("性格キーワードの削除に失敗しました: {e}")))?;
        self.selected_slot = if new_len == 0 {
            None
        } else {
            Some(slot.min(new_len - 1))
        };
        self.set_ok(format!(
            "枠 {} の「{}」を削除し、後続枠を詰めました。",
            slot + 1,
            removed.name
        ));
        Ok(())
    }

    /// Moves a populated keyword slot to another contiguous position (`0..len`).
    /// Moving to the same index is a no-op and never bumps `SessionGeneration`.
    pub fn move_slot(
        &mut self,
        ws: &mut SheetWorkspace,
        from: usize,
        to: usize,
    ) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let mut next = ws.personalities().to_vec();
        if from >= next.len() || to >= next.len() {
            return Err(self.set_err("移動元または移動先のスロットが範囲外です。"));
        }
        if from == to {
            self.selected_slot = Some(to);
            return Ok(());
        }
        let item = next.remove(from);
        let name = item.name.clone();
        next.insert(to, item);
        ws.set_personalities(next)
            .map_err(|e| self.set_err(format!("性格キーワードの並べ替えに失敗しました: {e}")))?;
        self.selected_slot = Some(to);
        self.set_ok(format!(
            "「{name}」を枠 {} から枠 {} へ移動しました。",
            from + 1,
            to + 1
        ));
        Ok(())
    }

    pub fn move_selected_up(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let Some(slot) = self.selected_slot else {
            return Err(self.set_err("並べ替えるスロットを選択してください。"));
        };
        let len = ws.personalities().len();
        if slot >= len {
            return Err(self.set_err("選択中のスロットは空です。"));
        }
        if slot == 0 {
            return Err(self.set_err("先頭の枠はこれ以上上へ移動できません。"));
        }
        self.move_slot(ws, slot, slot - 1)
    }

    pub fn move_selected_down(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let Some(slot) = self.selected_slot else {
            return Err(self.set_err("並べ替えるスロットを選択してください。"));
        };
        let len = ws.personalities().len();
        if slot >= len {
            return Err(self.set_err("選択中のスロットは空です。"));
        }
        if slot + 1 >= len {
            return Err(self.set_err("末尾の枠はこれ以上下へ移動できません。"));
        }
        self.move_slot(ws, slot, slot + 1)
    }

    /// Validates a 6-slot array and rejects non-contiguous (sparse), duplicate, or unknown entries
    /// before calling `Session::set_personalities`.
    pub fn apply_slot_array(
        &mut self,
        ws: &mut SheetWorkspace,
        slots: [Option<i64>; MAX_PERSONALITY_SLOTS],
    ) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        let mut seen_empty = false;
        let mut seen_ids = HashSet::new();
        let mut compact = Vec::with_capacity(MAX_PERSONALITY_SLOTS);
        for (idx, slot) in slots.into_iter().enumerate() {
            match slot {
                None => {
                    seen_empty = true;
                }
                Some(id) => {
                    if seen_empty {
                        return Err(self.set_err(format!(
                            "性格キーワード配列は先頭から連続している必要があります（空枠の後の枠 {} は拒否されました）。",
                            idx + 1
                        )));
                    }
                    let Some(rec) = self.catalog.get_by_id(id).cloned() else {
                        return Err(self.set_err(format!(
                            "カタログに存在しない性格キーワード ID ({id}) は設定できません。"
                        )));
                    };
                    if !seen_ids.insert(id) {
                        return Err(self.set_err(format!(
                            "「{}」が重複しているため適用できません。",
                            rec.name
                        )));
                    }
                    compact.push(rec);
                }
            }
        }
        ws.set_personalities(compact)
            .map_err(|e| self.set_err(format!("性格キーワードの適用に失敗しました: {e}")))?;
        self.set_ok("性格キーワードの並びを更新しました。");
        Ok(())
    }

    /// Handles a Tab 4 drag-and-drop operation, rejecting outside drops, invalid payloads,
    /// mismatched slot IDs, duplicates, capacity overflow, read-only sheets, and IME composition
    /// with zero mutation to `Session`, history, or `SessionGeneration`.
    pub fn handle_drop(
        &mut self,
        ws: &mut SheetWorkspace,
        payload: &PersonalityDragPayload,
        target: PersonalityDropTarget,
    ) -> Result<(), String> {
        self.check_editable_and_idle(ws)?;
        match (payload, target) {
            (PersonalityDragPayload::Invalid { reason }, _) => {
                Err(self.set_err(format!("不正なドロップを拒否しました: {reason}")))
            }
            (_, PersonalityDropTarget::OutsideSlots) => {
                Err(self.set_err("ドロップ先が無効です（左側の 6 枠内にドロップしてください）。"))
            }
            (
                PersonalityDragPayload::CatalogItem { id, .. },
                PersonalityDropTarget::Slot(slot_index),
            ) => self.insert_keyword_at(ws, *id, slot_index),
            (
                PersonalityDragPayload::SelectedSlot {
                    slot_index: from,
                    id,
                    ..
                },
                PersonalityDropTarget::Slot(target_slot),
            ) => {
                let current = ws.personalities();
                let Some(entry) = current.get(*from) else {
                    return Err(self.set_err(
                        "不正なドロップを拒否しました（ドラッグ元の枠が存在しません）。",
                    ));
                };
                if entry.id != *id {
                    return Err(self.set_err(
                        "不正なドロップを拒否しました（ドラッグ開始時から枠内容が変化しています）。",
                    ));
                }
                if target_slot >= MAX_PERSONALITY_SLOTS {
                    return Err(self.set_err("ドロップ先の枠番号が範囲外です（1〜6）。"));
                }
                let len = current.len();
                let to = target_slot.min(len.saturating_sub(1));
                let name = entry.name.clone();
                self.move_slot(ws, *from, to)?;
                if target_slot >= len {
                    let msg = if *from == to {
                        format!(
                            "空き枠 {} へのドロップにより「{name}」を連続末尾の枠 {} に保持しました。",
                            target_slot + 1,
                            to + 1
                        )
                    } else {
                        format!(
                            "空き枠 {} へのドロップにより「{name}」を連続末尾の枠 {} へ移動しました。",
                            target_slot + 1,
                            to + 1
                        )
                    };
                    self.set_ok(msg);
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2_editor::{ImeCompositionSource, ImeEditTarget};
    use sheet_app::{ProcessSaveGate, RecoveryStore, SaveDestination, Session, WindowsSaveOps};
    use sheet_core::{
        DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, SectionName, load_character_sheet,
    };
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-r4g3b-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn blank_html(id: &str) -> Vec<u8> {
        Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: id.to_owned(),
                exported_at: "2026-12-30T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html")
    }

    fn make_unknown_skill_sheet() -> Vec<u8> {
        let base = String::from_utf8(blank_html("g3b-unknown-skill")).unwrap();
        let injected_json = base.replace(
            "\"skills\": []",
            "\"skills\": [{\"id\":\"custom-x\",\"name\":\"Mystery\",\"description\":\"Odd\",\"type\":\"未知種別\",\"key\":\"odd_key\",\"data-extra\":\"KEEP_ME\"}]",
        );
        let skills_start = injected_json
            .find("<ul id=\"skills-value\"")
            .expect("skills ul");
        let li_offset = injected_json[skills_start..]
            .find("<li>&nbsp;</li>")
            .expect("skills first li");
        let li_pos = skills_start + li_offset;
        let mut injected_html = String::with_capacity(injected_json.len() + 48);
        injected_html.push_str(&injected_json[..li_pos]);
        injected_html.push_str("<li data-keep=\"ATTR_KEEP\"><span>Mystery</span></li>");
        injected_html.push_str(&injected_json[li_pos + "<li>&nbsp;</li>".len()..]);
        assert_ne!(injected_html, base);
        injected_html.into_bytes()
    }

    fn make_extra_attr_sheet() -> Vec<u8> {
        let base = String::from_utf8(blank_html("g3b-extra-attrs")).unwrap();
        let modified = base
            .replace(
                "\"personalities\": [],",
                "\"personalities\": [],\n    \"customRootMeta\": \"ROOT_KEEP\",",
            )
            .replace(
                "<ul id=\"personality-value\" class=\"item-list grid\">",
                "<ul id=\"personality-value\" class=\"item-list grid\" data-custom-list=\"LIST_KEEP\">",
            );
        assert_ne!(modified, base);
        modified.into_bytes()
    }

    fn make_personalities_readonly_sheet() -> Vec<u8> {
        let base = String::from_utf8(blank_html("g3b-p-ro")).unwrap();
        // Mismatch ul#personality-value direct li count (5 instead of 6) so ONLY personalities is read-only.
        let start = base
            .find("<ul id=\"personality-value\"")
            .expect("personality ul");
        let end_rel = base[start..].find("</ul>").expect("personality ul close");
        let end = start + end_rel + "</ul>".len();
        let mut modified = String::with_capacity(base.len());
        modified.push_str(&base[..start]);
        modified.push_str(
            "<ul id=\"personality-value\" class=\"item-list grid\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>",
        );
        modified.push_str(&base[end..]);
        assert_ne!(modified, base);
        modified.into_bytes()
    }

    fn make_skills_readonly_sheet() -> Vec<u8> {
        let base = String::from_utf8(blank_html("g3b-s-ro")).unwrap();
        // Replace ul#skills-value direct li with only 1 li while keeping ul#personality-value intact.
        let start = base.find("<ul id=\"skills-value\"").expect("skills ul");
        let end_rel = base[start..].find("</ul>").expect("skills ul close");
        let end = start + end_rel + "</ul>".len();
        let mut modified = String::with_capacity(base.len());
        modified.push_str(&base[..start]);
        modified.push_str("<ul id=\"skills-value\" class=\"item-list grid\"><li>broken</li></ul>");
        modified.push_str(&base[end..]);
        assert_ne!(modified, base);
        modified.into_bytes()
    }

    #[test]
    fn g3b_01_catalog_filters_search_and_contiguous_edit_flow() {
        let dir = temp_dir("g3b-01");
        let ops = WindowsSaveOps;
        let path = dir.join("g3b_01.html");
        fs::write(&path, blank_html("g3b-01")).unwrap();

        let mut ws = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        let mut tab = PersonalityTabState::new().expect("load 150-entry catalog");
        assert_eq!(tab.catalog().all().len(), 150);

        // Filtering and search must NOT touch SessionGeneration, dirty, or Undo history.
        let gen0 = ws.generation();
        tab.toggle_system_filter("力");
        assert_eq!(tab.system_filter(), Some("力"));
        assert!(tab.karma_filter().is_none());
        let force_count = tab.filtered_items().len();
        assert!(force_count > 0 && force_count < 150);

        tab.toggle_karma_filter("美徳");
        assert_eq!(tab.system_filter(), Some("力"));
        assert_eq!(tab.karma_filter(), Some("美徳"));
        let force_virtue = tab.filtered_items();
        assert!(!force_virtue.is_empty());
        assert!(force_virtue.len() < force_count);
        assert!(
            force_virtue
                .iter()
                .all(|k| k.keyword_type == "力" && k.karma == "美徳")
        );

        let target_name = force_virtue[0].name.clone();
        let target_id = force_virtue[0].id;
        tab.set_query("___NO_SUCH_PERSONALITY___");
        assert!(tab.filtered_items().is_empty());
        tab.clear_filters();
        assert_eq!(tab.filtered_items().len(), 150);
        tab.set_query(&target_name);
        assert!(tab.filtered_items().iter().any(|k| k.id == target_id));
        assert_eq!(ws.generation(), gen0);
        assert!(!ws.dirty());

        // Add 3 keywords via ID, selected Enter path, and catalog drop.
        let kw1 = tab.catalog().all()[0].clone();
        let kw2 = tab.catalog().all()[1].clone();
        let kw3 = tab.catalog().all()[2].clone();
        tab.clear_filters();
        tab.add_keyword_by_id(&mut ws, kw1.id).unwrap();
        assert!(tab.select_catalog_id(kw2.id));
        tab.add_selected_catalog_keyword(&mut ws).unwrap();
        tab.handle_drop(
            &mut ws,
            &PersonalityDragPayload::CatalogItem {
                id: kw3.id,
                name: kw3.name.clone(),
            },
            PersonalityDropTarget::Slot(1),
        )
        .unwrap();
        let ids: Vec<i64> = ws.personalities().iter().map(|k| k.id).collect();
        assert_eq!(ids, vec![kw1.id, kw3.id, kw2.id]);
        assert!(tab.is_keyword_assigned(&ws, kw1.id));

        // Middle removal compacts automatically: [kw1, kw3, kw2] -> [kw1, kw2].
        tab.remove_slot(&mut ws, 1).unwrap();
        let ids: Vec<i64> = ws.personalities().iter().map(|k| k.id).collect();
        assert_eq!(ids, vec![kw1.id, kw2.id]);

        // Reorder via Alt+Up/Alt+Down helpers: [kw1, kw2] -> [kw2, kw1].
        tab.select_slot(1);
        tab.move_selected_up(&mut ws).unwrap();
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![kw2.id, kw1.id]
        );
        tab.move_selected_down(&mut ws).unwrap();
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![kw1.id, kw2.id]
        );

        // No-op move_slot(0, 0) must NOT advance generation.
        let gen_before_noop = ws.generation();
        tab.move_slot(&mut ws, 0, 0).unwrap();
        assert_eq!(ws.generation(), gen_before_noop);

        // Mix with skill + profile edits to verify unified Undo/Redo history order and SSSE-DRAFT-2 recovery.
        ws.session_mut()
            .add_vacant_original_skill(0, "混在スキル", "説明")
            .unwrap();
        ws.edit_profile_field(ProfileField::Personality, "性格メモ")
            .unwrap();
        let mut rec_store = RecoveryStore::open(dir.join("rec")).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut rec_store).unwrap();
        let mut restored = SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &ops).unwrap();
        restored.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(
            restored
                .personalities()
                .iter()
                .map(|k| k.id)
                .collect::<Vec<_>>(),
            vec![kw1.id, kw2.id]
        );
        assert_eq!(
            restored
                .session()
                .skills()
                .first()
                .and_then(|s| s.name.as_deref()),
            Some("混在スキル")
        );
        assert_eq!(
            restored.session().profile_value(ProfileField::Personality),
            Some("性格メモ")
        );

        // Save-as -> reload verifies HTML & JSON match, then post-save Undo/Redo still works!
        let saved_path = dir.join("g3b_01_saved.html");
        ws.save_as(&saved_path, &SaveDestination::New, &ops)
            .unwrap();
        let reloaded = load_character_sheet(fs::read(&saved_path).unwrap()).unwrap();
        assert_eq!(
            reloaded
                .personalities()
                .iter()
                .map(|e| e.keyword.id)
                .collect::<Vec<_>>(),
            vec![kw1.id, kw2.id]
        );
        assert_eq!(
            reloaded.skills().first().and_then(|s| s.name.as_deref()),
            Some("混在スキル")
        );
        assert!(ws.undo().unwrap()); // undo profile
        assert_eq!(
            ws.session().profile_value(ProfileField::Personality),
            Some("")
        );
        assert!(ws.undo().unwrap()); // undo skill add
        assert!(ws.session().skills().is_empty());
        assert!(ws.undo().unwrap()); // undo move_down
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![kw2.id, kw1.id]
        );
        assert!(ws.redo().unwrap()); // redo move_down
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![kw1.id, kw2.id]
        );
        assert!(ws.redo().unwrap()); // redo skill add
        assert_eq!(
            ws.session()
                .skills()
                .first()
                .and_then(|s| s.name.as_deref()),
            Some("混在スキル")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn g3b_02_bounds_duplicates_invalid_drops_and_invariance() {
        let mut ws =
            SheetWorkspace::open_bytes("g3b-02.html", blank_html("g3b-02"), ProcessSaveGate::new())
                .unwrap();
        let mut tab = PersonalityTabState::new().unwrap();
        let all = tab.catalog().all().to_vec();

        // Fill all 6 contiguous slots.
        for kw in all.iter().take(6) {
            tab.add_keyword_by_id(&mut ws, kw.id).unwrap();
        }
        assert_eq!(ws.personalities().len(), 6);
        let snap = ws.personalities().to_vec();
        let gen_snap = ws.generation();
        let html_snap = ws.render_draft_bytes().unwrap();

        // 1. Duplicate rejected.
        assert!(tab.add_keyword_by_id(&mut ws, all[0].id).is_err());
        // 2. 7th item rejected.
        assert!(tab.add_keyword_by_id(&mut ws, all[6].id).is_err());
        // 3. Unknown catalog ID rejected.
        assert!(tab.add_keyword_by_id(&mut ws, 999_999).is_err());
        // 4. Free-form / tampered record rejected.
        let fake = PersonalityKeywordRecord {
            id: 999_999,
            name: "自由入力".to_owned(),
            keyword_type: "力".to_owned(),
            karma: "中庸".to_owned(),
        };
        assert!(tab.add_catalog_record(&mut ws, &fake).is_err());
        let tampered = PersonalityKeywordRecord {
            name: "改変名".to_owned(),
            ..all[7].clone()
        };
        assert!(tab.add_catalog_record(&mut ws, &tampered).is_err());
        // 5. Sparse (non-contiguous) slot array rejected.
        assert!(
            tab.apply_slot_array(
                &mut ws,
                [Some(all[0].id), None, Some(all[1].id), None, None, None],
            )
            .is_err()
        );
        // 6. Invalid drop payloads & outside drops rejected.
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::Invalid {
                    reason: "壊れたデータ".to_owned(),
                },
                PersonalityDropTarget::Slot(0),
            )
            .is_err()
        );
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::SelectedSlot {
                    slot_index: 0,
                    id: all[0].id,
                    name: all[0].name.clone(),
                },
                PersonalityDropTarget::OutsideSlots,
            )
            .is_err()
        );
        // 7. Mismatched drag source ID rejected.
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::SelectedSlot {
                    slot_index: 0,
                    id: all[1].id,
                    name: all[1].name.clone(),
                },
                PersonalityDropTarget::Slot(2),
            )
            .is_err()
        );
        // 8. Out-of-bounds move/remove/insert rejected.
        assert!(tab.insert_keyword_at(&mut ws, all[6].id, 6).is_err());
        assert!(tab.remove_slot(&mut ws, 6).is_err());
        assert!(tab.move_slot(&mut ws, 0, 6).is_err());
        tab.select_slot(0);
        assert!(tab.move_selected_up(&mut ws).is_err());
        tab.select_slot(5);
        assert!(tab.move_selected_down(&mut ws).is_err());

        // Verify STRICT invariance across all rejections.
        assert_eq!(ws.personalities(), snap.as_slice());
        assert_eq!(ws.generation(), gen_snap);
        assert_eq!(ws.render_draft_bytes().unwrap(), html_snap);
        assert!(tab.last_feedback().is_some_and(|(_, is_err)| is_err));
    }

    #[test]
    fn g3b_03_readonly_isolation_unknown_skill_and_byte_preservation() {
        use sheet_app::Sha256Digest;

        let dir = temp_dir("g3b-03");
        let ops = WindowsSaveOps;
        let mut tab = PersonalityTabState::new().unwrap();
        let kw1 = tab.catalog().all()[0].clone();

        // 1. Personalities-only read-only rejects personality edits while keeping Profile editable.
        let p_ro_path = dir.join("p_ro.html");
        let p_ro_bytes = make_personalities_readonly_sheet();
        let p_ro_sha = Sha256Digest::of(&p_ro_bytes);
        fs::write(&p_ro_path, &p_ro_bytes).unwrap();
        let mut ws_p_ro =
            SheetWorkspace::open_file(&p_ro_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(!ws_p_ro.is_personalities_editable());
        assert!(ws_p_ro.is_profile_editable());
        assert!(tab.add_keyword_by_id(&mut ws_p_ro, kw1.id).is_err());
        assert!(!ws_p_ro.dirty());
        assert_eq!(Sha256Digest::of(&fs::read(&p_ro_path).unwrap()), p_ro_sha);

        // 2. Skills-only read-only must NOT disable personality editing!
        let s_ro_path = dir.join("s_ro.html");
        let s_ro_bytes = make_skills_readonly_sheet();
        let s_ro_sha = Sha256Digest::of(&s_ro_bytes);
        fs::write(&s_ro_path, &s_ro_bytes).unwrap();
        let mut ws_s_ro =
            SheetWorkspace::open_file(&s_ro_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(
            !ws_s_ro
                .session()
                .verified_baseline()
                .sheet()
                .is_section_editable(SectionName::Skills)
        );
        assert!(ws_s_ro.is_personalities_editable());
        tab.add_keyword_by_id(&mut ws_s_ro, kw1.id).unwrap();
        assert_eq!(ws_s_ro.personalities().len(), 1);
        assert_eq!(Sha256Digest::of(&fs::read(&s_ro_path).unwrap()), s_ro_sha);

        // 3. Unknown skill sheet keeps personality editing enabled & preserves Unknown skill byte-for-byte.
        let unk_path = dir.join("unk_skill.html");
        let unk_bytes = make_unknown_skill_sheet();
        let unk_sha = Sha256Digest::of(&unk_bytes);
        fs::write(&unk_path, &unk_bytes).unwrap();
        let mut ws_unk =
            SheetWorkspace::open_file(&unk_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(ws_unk.is_personalities_editable());
        tab.add_keyword_by_id(&mut ws_unk, kw1.id).unwrap();
        let rendered_unk = String::from_utf8(ws_unk.render_draft_bytes().unwrap()).unwrap();
        assert!(rendered_unk.contains("\"data-extra\":\"KEEP_ME\""));
        assert!(rendered_unk.contains("data-keep=\"ATTR_KEEP\""));
        assert!(rendered_unk.contains(&kw1.name));
        assert_eq!(Sha256Digest::of(&fs::read(&unk_path).unwrap()), unk_sha);

        // 3b. Legacy-style HTML without `nameReading` preserves untouched bytes outside
        // `ul#personality-value` and `"personalities"`.
        let legacy_path = dir.join("legacy_no_reading.html");
        let legacy_base = String::from_utf8(blank_html("g3b-legacy")).unwrap();
        assert!(!legacy_base.contains("nameReading"));
        let legacy_bytes = legacy_base
            .replace(
                "<section id=\"personality\" class=\"panel\">",
                "<section id=\"personality\" class=\"panel\" data-legacy=\"LEGACY_KEEP\">",
            )
            .into_bytes();
        let legacy_sha = Sha256Digest::of(&legacy_bytes);
        fs::write(&legacy_path, &legacy_bytes).unwrap();
        let mut ws_legacy =
            SheetWorkspace::open_file(&legacy_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(ws_legacy.is_personalities_editable());
        tab.add_keyword_by_id(&mut ws_legacy, kw1.id).unwrap();
        let rendered_legacy = String::from_utf8(ws_legacy.render_draft_bytes().unwrap()).unwrap();
        assert!(rendered_legacy.contains("data-legacy=\"LEGACY_KEEP\""));
        assert!(!rendered_legacy.contains("nameReading"));
        assert!(rendered_legacy.contains(&kw1.name));
        assert_eq!(
            Sha256Digest::of(&fs::read(&legacy_path).unwrap()),
            legacy_sha
        );

        // 4. Extra root JSON key & HTML attribute on ul#personality-value are preserved untouched.
        let extra_path = dir.join("extra_attrs.html");
        let extra_bytes = make_extra_attr_sheet();
        let extra_sha = Sha256Digest::of(&extra_bytes);
        fs::write(&extra_path, &extra_bytes).unwrap();
        let mut ws_extra =
            SheetWorkspace::open_file(&extra_path, ProcessSaveGate::new(), &ops).unwrap();
        tab.add_keyword_by_id(&mut ws_extra, kw1.id).unwrap();
        let saved_extra = dir.join("extra_saved.html");
        ws_extra
            .save_as(&saved_extra, &SaveDestination::New, &ops)
            .unwrap();
        let rendered_extra = fs::read_to_string(&saved_extra).unwrap();
        assert!(rendered_extra.contains("\"customRootMeta\": \"ROOT_KEEP\""));
        assert!(rendered_extra.contains("data-custom-list=\"LIST_KEEP\""));
        assert!(rendered_extra.contains(&kw1.name));
        assert_eq!(Sha256Digest::of(&fs::read(&extra_path).unwrap()), extra_sha);

        // 5. Whole-sheet read-only (`formatVersion != "1.0.0"`) deterministically rejects personality edits.
        let whole_ro_path = dir.join("whole_ro.html");
        let base_str = String::from_utf8(blank_html("g3b-whole-ro")).unwrap();
        let whole_ro_bytes = base_str
            .replace(
                "\"formatVersion\": \"1.0.0\"",
                "\"formatVersion\": \"99.0.0\"",
            )
            .into_bytes();
        assert_ne!(whole_ro_bytes, base_str.as_bytes());
        let whole_ro_sha = Sha256Digest::of(&whole_ro_bytes);
        fs::write(&whole_ro_path, &whole_ro_bytes).unwrap();
        let mut ws_whole =
            SheetWorkspace::open_file(&whole_ro_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(
            ws_whole
                .session()
                .verified_baseline()
                .sheet()
                .whole_sheet_read_only()
        );
        assert!(!ws_whole.is_personalities_editable());
        assert!(tab.add_keyword_by_id(&mut ws_whole, kw1.id).is_err());
        assert!(!ws_whole.dirty());
        assert_eq!(
            Sha256Digest::of(&fs::read(&whole_ro_path).unwrap()),
            whole_ro_sha
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn g3b_04_ime_search_guard_and_compare_window_sync() {
        let mut ws =
            SheetWorkspace::open_bytes("g3b-04.html", blank_html("g3b-04"), ProcessSaveGate::new())
                .unwrap();
        let mut tab = PersonalityTabState::new().unwrap();
        let kw1 = tab.catalog().all()[0].clone();
        tab.select_catalog_id(kw1.id);

        let gen0 = ws.generation();
        // Start IME composition in Tab 4 search field -> blocks add/move/tab-switch/close, zero dirty!
        ws.begin_ime_for_target(
            ImeCompositionSource::MainPersonalitySearch,
            ImeEditTarget::PersonalitySearch,
            "ちから",
        );
        assert!(ws.is_ime_composing());
        assert!(!ws.can_close_or_switch_context());
        assert!(tab.add_selected_catalog_keyword(&mut ws).is_err());
        assert!(tab.add_keyword_by_id(&mut ws, kw1.id).is_err());
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen0);

        // Cancel IME -> lock cleared, zero history, still clean.
        assert_eq!(
            ws.end_ime_for_source(ImeCompositionSource::MainPersonalitySearch),
            Some(ImeEditTarget::PersonalitySearch)
        );
        assert!(!ws.is_ime_composing());
        assert!(ws.can_close_or_switch_context());
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen0);

        // Commit IME on search field -> must NOT write to Session or create Undo history (no double commit).
        ws.begin_ime_for_target(
            ImeCompositionSource::MainPersonalitySearch,
            ImeEditTarget::PersonalitySearch,
            "ち",
        );
        ws.commit_ime_target_edit(
            ImeCompositionSource::MainPersonalitySearch,
            ImeEditTarget::PersonalitySearch,
            kw1.name.clone(),
        )
        .unwrap();
        assert!(!ws.is_ime_composing());
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen0);

        // After commit ends, adding kw1 updates Tab 1 inline & CompareWindow reference summary immediately.
        tab.set_query(&kw1.name);
        tab.add_selected_catalog_keyword(&mut ws).unwrap();
        let gen_after_add = ws.generation();
        assert!(ws.open_detached_compare());
        let summary_1 = format_personality_summary(ws.personalities());
        assert!(summary_1.contains("1/6 件"));
        assert!(summary_1.contains(&kw1.name));
        // Closing & reopening detached compare window and reading summary must NOT bump generation.
        ws.close_detached_compare();
        assert!(ws.open_detached_compare());
        let summary_2 = format_personality_summary(ws.personalities());
        assert_eq!(summary_1, summary_2);
        assert_eq!(ws.generation(), gen_after_add);

        // Undo & Redo update summary cleanly.
        assert!(ws.undo().unwrap());
        assert!(format_personality_summary(ws.personalities()).contains("0/6 件"));
        assert!(ws.redo().unwrap());
        assert!(format_personality_summary(ws.personalities()).contains("1/6 件"));

        // Recovery restoration updates summary cleanly, and view-only reads never bump generation.
        let payload = ws.export_recovery_payload();
        let mut restored =
            SheetWorkspace::open_bytes("g3b-04.html", blank_html("g3b-04"), ProcessSaveGate::new())
                .unwrap();
        restored.apply_recovery_payload(&payload).unwrap();
        let gen_after_restore = restored.generation();
        let restored_summary = format_personality_summary(restored.personalities());
        assert!(restored_summary.contains("1/6 件"));
        assert!(restored_summary.contains(&kw1.name));
        assert_eq!(restored.generation(), gen_after_restore);
    }

    #[test]
    fn aud_115_keyboard_navigation_filter_reconcile_and_ime_enter_guard() {
        let mut ws =
            SheetWorkspace::open_bytes("aud115.html", blank_html("aud115"), ProcessSaveGate::new())
                .unwrap();
        let mut tab = PersonalityTabState::new().unwrap();
        let gen0 = ws.generation();

        // 1. Catalog Down/Up navigation across 150 items updates index for scroll tracking
        //    without mutating SessionGeneration or dirty state.
        assert_eq!(tab.select_next_catalog_item(), Some(0));
        let first_id = tab.selected_catalog_id().unwrap();
        for expected in 1..25 {
            assert_eq!(tab.select_next_catalog_item(), Some(expected));
        }
        assert_eq!(tab.selected_catalog_filtered_index(), Some(24));
        assert_eq!(tab.select_prev_catalog_item(), Some(23));
        // Clamp at start.
        assert!(tab.select_catalog_id(first_id));
        assert_eq!(tab.select_prev_catalog_item(), Some(0));
        assert_eq!(ws.generation(), gen0);
        assert!(!ws.dirty());

        // 2. Stale hidden candidate must be cleared when query/system/karma changes.
        let target_kw = tab.catalog().get_by_id(first_id).unwrap().clone();
        let other_system = PERSONALITY_SYSTEMS
            .iter()
            .copied()
            .find(|&s| s != target_kw.keyword_type)
            .unwrap();
        tab.toggle_system_filter(other_system);
        assert_eq!(
            tab.selected_catalog_id(),
            None,
            "AUD-115: candidate hidden by system filter must be cleared"
        );
        assert!(tab.add_selected_catalog_keyword(&mut ws).is_err());

        tab.clear_filters();
        assert!(tab.select_catalog_id(first_id));
        let other_karma = PERSONALITY_KARMAS
            .iter()
            .copied()
            .find(|&k| k != target_kw.karma)
            .unwrap();
        tab.toggle_karma_filter(other_karma);
        assert_eq!(
            tab.selected_catalog_id(),
            None,
            "AUD-115: candidate hidden by karma filter must be cleared"
        );
        assert!(tab.add_selected_catalog_keyword(&mut ws).is_err());

        tab.clear_filters();
        assert!(tab.select_catalog_id(first_id));
        tab.set_query("___ZERO_MATCH___");
        assert!(tab.filtered_items().is_empty());
        assert_eq!(tab.selected_catalog_id(), None);
        assert_eq!(tab.select_next_catalog_item(), None);
        assert_eq!(tab.select_prev_catalog_item(), None);
        assert!(tab.add_selected_catalog_keyword(&mut ws).is_err());
        assert_eq!(ws.generation(), gen0);

        // 3. Clearing filters during IME composition is blocked to protect uncommitted preedit.
        tab.set_query("へんかん");
        assert!(tab.clear_filters_guarded(true).is_err());
        assert_eq!(tab.query(), "へんかん");
        assert!(tab.clear_filters_guarded(false).is_ok());
        assert!(tab.query().is_empty());

        // 4. IME-confirm Enter guard suppresses simultaneous add exactly once.
        tab.mark_ime_commit_enter_guard();
        assert!(tab.consume_ime_commit_enter_guard());
        assert!(!tab.consume_ime_commit_enter_guard());
        // Manual navigation clears any leftover guard so intentional Enter works.
        tab.mark_ime_commit_enter_guard();
        assert_eq!(tab.select_next_catalog_item(), Some(0));
        assert!(!tab.consume_ime_commit_enter_guard());

        // 5. Slot keyboard navigation + Delete removal + Undo/Redo reconcile.
        let kw2 = tab.catalog().all()[1].clone();
        tab.add_selected_catalog_keyword(&mut ws).unwrap();
        tab.add_keyword_by_id(&mut ws, kw2.id).unwrap();
        let gen_after_adds = ws.generation();
        assert_eq!(tab.select_prev_slot(ws.personalities().len()), Some(0));
        assert_eq!(tab.select_next_slot(ws.personalities().len()), Some(1));
        assert_eq!(ws.generation(), gen_after_adds);
        tab.remove_selected_slot(&mut ws).unwrap();
        assert_eq!(ws.personalities().len(), 1);
        tab.reconcile_selected_slot(0);
        assert_eq!(tab.selected_slot(), None);
        assert!(tab.remove_selected_slot(&mut ws).is_err());
    }

    #[test]
    fn aud_117_dnd_occupied_insert_empty_append_and_rejection_contract() {
        let mut ws =
            SheetWorkspace::open_bytes("aud117.html", blank_html("aud117"), ProcessSaveGate::new())
                .unwrap();
        let mut tab = PersonalityTabState::new().unwrap();
        let all = tab.catalog().all().to_vec();

        // Start with 1 keyword [all[0]].
        tab.add_keyword_by_id(&mut ws, all[0].id).unwrap();

        // 1. Dropping onto trailing empty slot 4 (枠 5) appends contiguously at slot 1 (枠 2)
        //    and explicitly notifies the user of the actual appended position.
        tab.handle_drop(
            &mut ws,
            &PersonalityDragPayload::CatalogItem {
                id: all[1].id,
                name: all[1].name.clone(),
            },
            PersonalityDropTarget::Slot(4),
        )
        .unwrap();
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![all[0].id, all[1].id]
        );
        let (msg_append, is_err) = tab.last_feedback().unwrap();
        assert!(!is_err);
        assert!(msg_append.contains("空き枠 5"));
        assert!(msg_append.contains("連続末尾の枠 2"));

        // 2. Dropping onto occupied slot 0 (枠 1) inserts at slot 0 and shifts trailing items back.
        tab.handle_drop(
            &mut ws,
            &PersonalityDragPayload::CatalogItem {
                id: all[2].id,
                name: all[2].name.clone(),
            },
            PersonalityDropTarget::Slot(0),
        )
        .unwrap();
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![all[2].id, all[0].id, all[1].id]
        );
        let (msg_insert, is_err) = tab.last_feedback().unwrap();
        assert!(!is_err);
        assert!(msg_insert.contains("枠 1 に挿入"));

        // 3. Dragging SelectedSlot(0) onto trailing empty slot 5 moves to contiguous tail (枠 3).
        tab.handle_drop(
            &mut ws,
            &PersonalityDragPayload::SelectedSlot {
                slot_index: 0,
                id: all[2].id,
                name: all[2].name.clone(),
            },
            PersonalityDropTarget::Slot(5),
        )
        .unwrap();
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            vec![all[0].id, all[1].id, all[2].id]
        );
        let (msg_move, is_err) = tab.last_feedback().unwrap();
        assert!(!is_err);
        assert!(msg_move.contains("空き枠 6"));
        assert!(msg_move.contains("連続末尾の枠 3"));

        // 4. Rejections leave Draft, history, and generation strictly unchanged.
        let snap_ids: Vec<i64> = ws.personalities().iter().map(|k| k.id).collect();
        let snap_gen = ws.generation();
        let snap_html = ws.render_draft_bytes().unwrap();

        assert!(
            tab.apply_slot_array(
                &mut ws,
                [Some(all[0].id), None, Some(all[1].id), None, None, None],
            )
            .is_err()
        );
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::CatalogItem {
                    id: all[3].id,
                    name: all[3].name.clone(),
                },
                PersonalityDropTarget::Slot(6),
            )
            .is_err()
        );
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::CatalogItem {
                    id: all[3].id,
                    name: all[3].name.clone(),
                },
                PersonalityDropTarget::OutsideSlots,
            )
            .is_err()
        );
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::Invalid {
                    reason: "壊れたペイロード".to_owned(),
                },
                PersonalityDropTarget::Slot(0),
            )
            .is_err()
        );
        assert!(
            tab.handle_drop(
                &mut ws,
                &PersonalityDragPayload::SelectedSlot {
                    slot_index: 0,
                    id: all[9].id,
                    name: all[9].name.clone(),
                },
                PersonalityDropTarget::Slot(1),
            )
            .is_err()
        );
        assert_eq!(
            ws.personalities().iter().map(|k| k.id).collect::<Vec<_>>(),
            snap_ids
        );
        assert_eq!(ws.generation(), snap_gen);
        assert_eq!(ws.render_draft_bytes().unwrap(), snap_html);
    }
}
