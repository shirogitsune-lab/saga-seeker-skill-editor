// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI Kit view rendering and real-window GUI-event tests for R4-G4b Tab 5 (Memories editor).
//!
//! Layout and safety invariants:
//! - Uses semantic `ThemePalette` / `cx.theme()` tokens and rem-based spacing only (zero raw hex
//!   or `rgb(...)` literals, zero hardcoded layout `px(...)` values).
//! - Responsive 2-pane master-detail layout (`min 17.5rem..22.5rem` left, `flex_1` right),
//!   switching to vertical stacking when available content width < `720px` (provisional breakpoint).
//! - Both `memory_list_scroll` and `memory_tag_scroll` place flat `.flex_shrink_0()` direct
//!   children under `.track_scroll(...)` keyed by stable domain identity (`memory_uid` /
//!   `(memory_uid, tag_idx)`), never list index (`AUD-118`).
//! - Detail `Input`/`Textarea` widgets stay mounted whenever `can_mount_detail_inputs` is `true`,
//!   independent of transient IME composition (`AUD-123`).
//! - All `AUD-147` preservation eligibility and indirect-push pre-action notices come exclusively
//!   from `MemoryTabState::action_eligibility` / `SheetWorkspace` / `Session`.

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        input::{
            IndentInline, Input, InputState, OutdentInline, Redo as InputRedo, Textarea,
            TextareaState, Undo as InputUndo,
        },
        label::Label,
    },
    *,
};
use sheet_core::MAX_MEMORIES;

use crate::g4b_memories::{
    MEMORY_HTML_DISPLAY_LIMIT, MemoryConfirmFlow, MemoryRowSummary, MemorySlotZone,
    format_memory_char_count, format_tag_display,
};
use crate::shell::TabId;
use crate::theme::ThemePalette;
use crate::{
    DeleteSelectedMemory, DeleteSelectedMemoryTag, DismissMemoryConfirm, DismissMemoryTagConfirm,
    MainWindow, SelectNextMemorySlot, SelectNextMemoryTag, SelectPrevMemorySlot,
    SelectPrevMemoryTag,
};

/// Provisional available-content-width breakpoint (in logical px) below which Tab 5 switches
/// from horizontal 2-pane master-detail to vertical stacking.
pub const MEMORY_STACK_BREAKPOINT_PX: f32 = 720.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryLayoutMode {
    TwoPane,
    Stacked,
}

/// Selects the Tab 5 layout mode from actual available content width (in logical px).
pub fn select_memory_layout_mode(available_content_width_px: f32) -> MemoryLayoutMode {
    if available_content_width_px < MEMORY_STACK_BREAKPOINT_PX {
        MemoryLayoutMode::Stacked
    } else {
        MemoryLayoutMode::TwoPane
    }
}

/// Computes available content width inside `MainWindow`'s outer `p_3()` shell and `tab_card`
/// `p_4()` container so the `< 720px` stacking decision matches rendered geometry.
pub fn compute_memories_available_width(
    viewport_width_px: f32,
    rem_size_px: f32,
    high_contrast: bool,
) -> f32 {
    // MainWindow root p_3 (0.75rem * 2) + tab_card p_4 (1.0rem * 2) = 3.5rem.
    let padding = rem_size_px * 3.5;
    let borders = if high_contrast { 4.0 } else { 2.0 };
    (viewport_width_px - padding - borders).max(0.0)
}

fn memory_row_element_id(memory_uid: u64) -> ElementId {
    ("memory-row", memory_uid).into()
}

fn memory_tag_element_id(memory_uid: u64, tag_idx: usize) -> ElementId {
    ElementId::Name(format!("memory-tag-{memory_uid}-{tag_idx}").into())
}

fn shared_undo_memory_input(
    field: &Entity<InputState>,
    main_window: WeakEntity<MainWindow>,
    aria: &'static str,
) -> impl IntoElement {
    let undo_field = field.clone();
    let redo_field = field.clone();
    let undo_mw = main_window.clone();
    let redo_mw = main_window;
    div()
        .capture_action(move |_: &InputUndo, _, cx| {
            cx.stop_propagation();
            if undo_field.read(cx).is_composing() {
                return;
            }
            let _ = undo_mw.update(cx, |this, cx| {
                let _ = this.try_undo(cx);
            });
        })
        .capture_action(move |_: &InputRedo, _, cx| {
            cx.stop_propagation();
            if redo_field.read(cx).is_composing() {
                return;
            }
            let _ = redo_mw.update(cx, |this, cx| {
                let _ = this.try_redo(cx);
            });
        })
        .child(Input::new(field).aria_label(aria))
}

fn focus_safe_memory_textarea(
    field: &Entity<TextareaState>,
    main_window: WeakEntity<MainWindow>,
    aria: &'static str,
) -> impl IntoElement {
    let next = field.clone();
    let prev = field.clone();
    let undo_field = field.clone();
    let redo_field = field.clone();
    let undo_mw = main_window.clone();
    let redo_mw = main_window;
    let textarea = Textarea::new(field).aria_label(aria).h_16();
    div()
        .capture_action(move |_: &IndentInline, window, cx| {
            cx.stop_propagation();
            if !next.read(cx).is_composing() {
                window.focus_next(cx);
            }
        })
        .capture_action(move |_: &OutdentInline, window, cx| {
            cx.stop_propagation();
            if !prev.read(cx).is_composing() {
                window.focus_prev(cx);
            }
        })
        .capture_action(move |_: &InputUndo, _, cx| {
            cx.stop_propagation();
            if undo_field.read(cx).is_composing() {
                return;
            }
            let _ = undo_mw.update(cx, |this, cx| {
                let _ = this.try_undo(cx);
            });
        })
        .capture_action(move |_: &InputRedo, _, cx| {
            cx.stop_propagation();
            if redo_field.read(cx).is_composing() {
                return;
            }
            let _ = redo_mw.update(cx, |this, cx| {
                let _ = this.try_redo(cx);
            });
        })
        .child(textarea)
}

fn badge(label: impl Into<SharedString>, color: Rgba, border_color: Rgba) -> impl IntoElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .border_1()
        .border_color(border_color)
        .text_xs()
        .text_color(color)
        .child(Label::new(label))
}

/// Tab 5-only disabled button styling using `ThemePalette` tokens so disabled labels remain
/// clearly legible in Dark theme without altering other tabs.
fn style_tab5_button(btn: Button, is_disabled: bool, pal: ThemePalette) -> Button {
    if is_disabled {
        btn.disabled(true)
            .bg(pal.inner_bg)
            .border_1()
            .border_color(pal.status_divider)
            .text_color(pal.muted)
    } else {
        btn
    }
}

impl MainWindow {
    fn wrap_test_memory_btn(&self, id: &'static str, child: impl IntoElement) -> AnyElement {
        #[cfg(test)]
        {
            let map = self.test_memory_button_bounds.clone();
            div()
                .on_children_prepainted(move |bounds, _, _| {
                    if let Some(b) = bounds.first().copied() {
                        map.borrow_mut().insert(id, b);
                    }
                })
                .child(child)
                .into_any_element()
        }
        #[cfg(not(test))]
        {
            let _ = id;
            child.into_any_element()
        }
    }

    pub(crate) fn scroll_memory_list_to(&mut self, ix: usize) {
        #[cfg(test)]
        let allow_scroll = !self.test_disable_memory_list_scroll_follow;
        #[cfg(not(test))]
        let allow_scroll = true;
        if allow_scroll {
            self.memory_list_scroll.scroll_to_item(ix);
        }
    }

    pub(crate) fn sync_memory_detail_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, summary, location, intent, outcome, tag_val) = match &self.workspace {
            Some(ws) => {
                let w = ws.read(cx);
                let rec = self
                    .memory_tab
                    .selected_slot_index(w)
                    .and_then(|s| self.memory_tab.detail_record(w, s));
                let tag_v = self.memory_tab.tag_input_draft().to_owned();
                if let Some(r) = rec.filter(|r| !r.is_placeholder) {
                    (r.title, r.summary, r.location, r.intent, r.outcome, tag_v)
                } else {
                    (
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        tag_v,
                    )
                }
            }
            None => (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ),
        };

        self.syncing_inputs = true;
        if self.memory_title_input.read(cx).value().as_ref() != title
            && !self.memory_title_input.read(cx).is_composing()
        {
            self.memory_title_input
                .update(cx, |s, cx| s.set_value(title, window, cx));
        }
        if self.memory_summary_area.read(cx).value().as_ref() != summary
            && !self.memory_summary_area.read(cx).is_composing()
        {
            self.memory_summary_area
                .update(cx, |s, cx| s.set_value(summary, window, cx));
        }
        if self.memory_location_area.read(cx).value().as_ref() != location
            && !self.memory_location_area.read(cx).is_composing()
        {
            self.memory_location_area
                .update(cx, |s, cx| s.set_value(location, window, cx));
        }
        if self.memory_intent_area.read(cx).value().as_ref() != intent
            && !self.memory_intent_area.read(cx).is_composing()
        {
            self.memory_intent_area
                .update(cx, |s, cx| s.set_value(intent, window, cx));
        }
        if self.memory_outcome_area.read(cx).value().as_ref() != outcome
            && !self.memory_outcome_area.read(cx).is_composing()
        {
            self.memory_outcome_area
                .update(cx, |s, cx| s.set_value(outcome, window, cx));
        }
        if self.memory_tag_input.read(cx).value().as_ref() != tag_val
            && !self.memory_tag_input.read(cx).is_composing()
        {
            self.memory_tag_input
                .update(cx, |s, cx| s.set_value(tag_val, window, cx));
        }
        self.syncing_inputs = false;
    }

    pub(crate) fn dismiss_memory_confirm_and_restore_focus(
        &mut self,
        fallback_focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_any_input_composing(cx) || !self.memory_tab.has_active_confirm() {
            return;
        }
        self.memory_tab.dismiss_confirm();
        let target = self
            .memory_confirm_return_focus
            .take()
            .unwrap_or_else(|| fallback_focus.clone());
        window.focus(&target, cx);
        cx.notify();
    }

    pub(crate) fn render_memories_tab(
        &self,
        pal: ThemePalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .id("tab5-unloaded")
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::Memories.skeleton_summary()))
                .into_any_element();
        };

        #[cfg(test)]
        self.test_memory_button_bounds.borrow_mut().clear();

        let hc = pal.high_contrast;
        let composing = self.is_any_input_composing(cx);
        let mw_weak = cx.weak_entity();
        let list_focused = self.memory_list_focus.is_focused(window);
        let tags_focused = self.memory_tags_focus.is_focused(window);

        let viewport_w = f32::from(window.viewport_size().width);
        let rem_sz = f32::from(window.rem_size());
        let avail_w = compute_memories_available_width(viewport_w, rem_sz, hc);
        let layout_mode = select_memory_layout_mode(avail_w);
        let is_stacked = layout_mode == MemoryLayoutMode::Stacked;

        let w = ws.read(cx);
        let section_editable = w.memories_section_editable();
        let section_ro_reason = w.memories_read_only_reason();
        let rows: Vec<MemoryRowSummary> = self.memory_tab.row_summaries(w);
        let total_count = rows.len();
        let selected_slot = self.memory_tab.selected_slot_index(w);
        let selected_row = selected_slot.and_then(|s| rows.get(s).cloned());
        let selected_detail = selected_slot.and_then(|s| self.memory_tab.detail_record(w, s));
        let selected_draft = selected_row
            .as_ref()
            .and_then(|r| self.memory_tab.uncommitted_draft(r.memory_uid))
            .cloned();
        let selected_has_uncommitted = selected_draft
            .as_ref()
            .is_some_and(|d| d.is_modified_from_committed() || d.has_conflict);
        let selected_has_conflict = selected_draft.as_ref().is_some_and(|d| d.has_conflict);
        let any_uncommitted = self.memory_tab.has_uncommitted_drafts();
        let orphaned_conflicts = self.memory_tab.orphaned_conflict_drafts(w);

        let active_confirm = self.memory_tab.confirm_flow().clone();
        let confirm_active = self.memory_tab.has_active_confirm();
        let confirm_copy = active_confirm.dialog_copy();
        let is_delete_confirm = matches!(active_confirm, MemoryConfirmFlow::Delete { .. });

        // AUD-123: Mount Input/Textarea based on structural editability ONLY so transient IME
        // composition never unmounts the focused input widget during re-render.
        let can_mount_detail =
            selected_slot.is_some_and(|s| self.memory_tab.can_mount_detail_inputs(w, s));
        let can_add_normal =
            !composing && !confirm_active && self.memory_tab.can_add_normal_memory(w).is_ok();
        let can_fill =
            !composing && !confirm_active && self.memory_tab.can_fill_placeholders(w).is_ok();

        let elig = selected_slot.map(|s| self.memory_tab.action_eligibility(w, s));
        let can_move_up =
            !composing && !confirm_active && elig.as_ref().is_some_and(|e| e.can_move_up.is_ok());
        let can_move_down =
            !composing && !confirm_active && elig.as_ref().is_some_and(|e| e.can_move_down.is_ok());
        let can_convert = !composing
            && !confirm_active
            && section_editable
            && selected_row.as_ref().is_some_and(|r| r.is_placeholder);
        let can_replace = !composing
            && !confirm_active
            && selected_row.as_ref().is_some_and(|r| !r.is_placeholder)
            && elig
                .as_ref()
                .is_some_and(|e| e.can_replace_placeholder.is_ok());
        let can_delete =
            !composing && !confirm_active && elig.as_ref().is_some_and(|e| e.can_remove.is_ok());
        let can_apply = !composing
            && !confirm_active
            && can_mount_detail
            && selected_has_uncommitted
            && !selected_has_conflict;
        let can_discard = !composing && !confirm_active && selected_has_uncommitted;
        let feedback = self
            .memory_tab
            .last_feedback()
            .map(|(m, is_err)| (m.to_owned(), is_err));
        let selected_tag_ix = self.memory_tab.selected_tag_index();
        let can_edit_tags =
            !composing && !confirm_active && can_mount_detail && !selected_has_conflict;
        let can_clear_tag = can_edit_tags && self.memory_tab.can_clear_tag_input();
        let tag_count = selected_detail.as_ref().map_or(0, |r| r.tags.len());
        let can_tag_up = can_edit_tags && selected_tag_ix.is_some_and(|ix| ix > 0);
        let can_tag_down = can_edit_tags && selected_tag_ix.is_some_and(|ix| ix + 1 < tag_count);

        // --- Left Pane: Master list (flat direct `.flex_shrink_0()` children, AUD-118) ---
        let mut master_rows: Vec<AnyElement> = Vec::with_capacity(rows.len().max(1));
        if rows.is_empty() {
            master_rows.push(
                div()
                    .flex_shrink_0()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.card_bg)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_bold()
                            .child(Label::new("思い出はまだありません（0 / 15 件）")),
                    )
                    .child(div().text_xs().text_color(pal.muted).child(Label::new(
                        "「通常思い出を追加」で 1 件ずつ作成するか、「空白保持枠を補充」で最大 15 枠まで空白枠を補充できます。",
                    )))
                    .into_any_element(),
            );
        } else {
            for row in &rows {
                let slot_idx = row.slot_index;
                let row_uid = row.memory_uid;
                let is_selected = selected_slot == Some(slot_idx);
                let border_color = if is_selected { pal.accent } else { pal.border };
                let row_bg = if is_selected {
                    pal.status_selected_bg
                } else {
                    pal.card_bg
                };
                master_rows.push(
                    div()
                        .id(memory_row_element_id(row_uid))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_sm()
                        .when(is_selected || hc, |d| d.border_2())
                        .when(!is_selected && !hc, |d| d.border_1())
                        .border_color(border_color)
                        .bg(row_bg)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let ok = this.workspace.as_ref().is_some_and(|ws| {
                                this.memory_tab.select_slot_by_uid(row_uid, ws.read(cx))
                            });
                            if ok {
                                this.sync_memory_detail_inputs(window, cx);
                                window.focus(&this.memory_list_focus, cx);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_bold()
                                        .text_color(pal.muted)
                                        .child(Label::new(format!("No.{}", slot_idx + 1))),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_sm()
                                        .font_bold()
                                        .child(Label::new(row.title_display.clone())),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(badge(
                                    row.zone.badge_label(),
                                    if row.zone == MemorySlotZone::HtmlDisplay {
                                        pal.status_badge_fg
                                    } else {
                                        pal.muted
                                    },
                                    if row.zone == MemorySlotZone::HtmlDisplay {
                                        pal.accent
                                    } else {
                                        pal.border
                                    },
                                ))
                                .when(row.is_placeholder, |d| {
                                    d.child(badge("[空白枠]", pal.muted, pal.border))
                                })
                                .when(row.changed_from_baseline, |d| {
                                    d.child(badge(
                                        "[変更あり]",
                                        pal.status_modified,
                                        pal.status_modified,
                                    ))
                                })
                                .when(row.has_uncommitted_draft, |d| {
                                    d.child(badge(
                                        "[未反映]",
                                        pal.status_warning,
                                        pal.status_warning,
                                    ))
                                })
                                .when(row.has_conflict, |d| {
                                    d.child(badge(
                                        "[競合]",
                                        pal.status_uncertain,
                                        pal.status_uncertain,
                                    ))
                                })
                                .when(row.is_preservation_restricted, |d| {
                                    d.child(badge(
                                        "[復元制限]",
                                        pal.status_uncertain,
                                        pal.status_uncertain,
                                    ))
                                })
                                .when(is_selected, |d| {
                                    d.child(badge("[選択中]", pal.accent, pal.accent))
                                }),
                        )
                        .into_any_element(),
                );
            }
        }

        let master_list = div()
            .id("memory-list-scroll")
            .tab_stop(true)
            .track_focus(&self.memory_list_focus)
            .track_scroll(&self.memory_list_scroll)
            .key_context("MemoryList")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_md()
            .when(list_focused, |d| d.border_2().border_color(pal.focus_ring))
            .when(!list_focused, |d| d.border_1().border_color(pal.border))
            .bg(pal.inner_bg)
            .on_action(cx.listener(|this, _: &SelectPrevMemorySlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let w = ws.read(cx);
                    if let Some(cur) = this.memory_tab.selected_slot_index(w)
                        && cur > 0
                        && this.memory_tab.select_slot_by_index(cur - 1, w)
                    {
                        this.scroll_memory_list_to(cur - 1);
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectNextMemorySlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let w = ws.read(cx);
                    let len = w.memories().len();
                    if let Some(cur) = this.memory_tab.selected_slot_index(w)
                        && cur + 1 < len
                        && this.memory_tab.select_slot_by_index(cur + 1, w)
                    {
                        this.scroll_memory_list_to(cur + 1);
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DeleteSelectedMemory, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    this.memory_confirm_return_focus = Some(this.memory_list_focus.clone());
                    let _ = this.memory_tab.request_delete_selected(ws.read(cx));
                    window.focus(&this.memory_list_focus, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DismissMemoryConfirm, window, cx| {
                let fallback = this.memory_list_focus.clone();
                this.dismiss_memory_confirm_and_restore_focus(&fallback, window, cx);
            }))
            .children(master_rows);

        let left_pane = div()
            .when(!is_stacked, |d| {
                d.w(rems(20.0))
                    .min_w(rems(17.5))
                    .max_w(rems(22.5))
                    .flex_shrink_0()
                    .h_full()
                    .min_h_0()
            })
            .when(is_stacked, |d| d.w_full().h(rems(14.0)).flex_shrink_0())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(div().text_sm().font_bold().child(Label::new(format!(
                                "現在 {total_count} / {MAX_MEMORIES} 件"
                            ))))
                            .when(any_uncommitted, |d| {
                                d.child(badge(
                                    "[未反映あり]",
                                    pal.status_warning,
                                    pal.status_warning,
                                ))
                            }),
                    )
                    .child(div().text_xs().text_color(pal.muted).child(Label::new(
                        format!(
                            "1〜{MEMORY_HTML_DISPLAY_LIMIT}: HTML表示 / {}〜{MAX_MEMORIES}: JSONのみ",
                            MEMORY_HTML_DISPLAY_LIMIT + 1
                        ),
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-add",
                            style_tab5_button(
                                Button::new("memory-btn-add")
                                    .small()
                                    .label("通常思い出を追加"),
                                !can_add_normal,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    let res = ws.update(cx, |w, cx| {
                                        let r = this.memory_tab.add_normal_memory(w);
                                        cx.notify();
                                        r
                                    });
                                    if let Ok(pos) = res {
                                        this.scroll_memory_list_to(pos);
                                    }
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-fill",
                            style_tab5_button(
                                Button::new("memory-btn-fill")
                                    .small()
                                    .label("空白保持枠を補充"),
                                !can_fill,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = this.memory_tab.fill_placeholder_memories(w);
                                        cx.notify();
                                    });
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-up",
                            style_tab5_button(
                                Button::new("memory-btn-up").small().label("上へ"),
                                !can_move_up,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    let moved_ix = ws.update(cx, |w, cx| {
                                        let _ = this.memory_tab.move_selected_up(w);
                                        let ix = this.memory_tab.selected_slot_index(w);
                                        cx.notify();
                                        ix
                                    });
                                    if let Some(ix) = moved_ix {
                                        this.scroll_memory_list_to(ix);
                                    }
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-down",
                            style_tab5_button(
                                Button::new("memory-btn-down").small().label("下へ"),
                                !can_move_down,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    let moved_ix = ws.update(cx, |w, cx| {
                                        let _ = this.memory_tab.move_selected_down(w);
                                        let ix = this.memory_tab.selected_slot_index(w);
                                        cx.notify();
                                        ix
                                    });
                                    if let Some(ix) = moved_ix {
                                        this.scroll_memory_list_to(ix);
                                    }
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-convert",
                            style_tab5_button(
                                Button::new("memory-btn-convert")
                                    .small()
                                    .label("通常へ変換"),
                                !can_convert,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    this.memory_confirm_return_focus =
                                        Some(this.memory_list_focus.clone());
                                    let _ = this
                                        .memory_tab
                                        .request_convert_selected_to_normal(ws.read(cx));
                                    window.focus(&this.memory_list_focus, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-replace",
                            style_tab5_button(
                                Button::new("memory-btn-replace")
                                    .small()
                                    .label("空白枠へ置換"),
                                !can_replace,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    this.memory_confirm_return_focus =
                                        Some(this.memory_list_focus.clone());
                                    let _ = this
                                        .memory_tab
                                        .request_replace_selected_with_placeholder(ws.read(cx));
                                    window.focus(&this.memory_list_focus, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-delete",
                            style_tab5_button(
                                Button::new("memory-btn-delete")
                                    .small()
                                    .danger()
                                    .label("一覧から削除"),
                                !can_delete,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    this.memory_confirm_return_focus =
                                        Some(this.memory_list_focus.clone());
                                    let _ = this.memory_tab.request_delete_selected(ws.read(cx));
                                    window.focus(&this.memory_list_focus, cx);
                                }
                                cx.notify();
                            })),
                        ),
                    ),
            )
            .child(master_list);

        // --- Right Pane: Banners + Detail form + Inline tags + Pinned Apply/Discard bar ---
        let mut detail_scroll_body = div()
            .id("memory-detail-scroll")
            .when(!is_stacked, |d| d.flex_1().min_h_0().overflow_y_scroll())
            .when(is_stacked, |d| d.w_full().flex_shrink_0())
            .flex()
            .flex_col()
            .gap_1p5()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(pal.border)
            .bg(pal.inner_bg);

        if let Some(reason) = section_ro_reason {
            detail_scroll_body = detail_scroll_body.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_warning)
                    .bg(pal.card_bg)
                    .text_sm()
                    .text_color(pal.status_warning)
                    .child(Label::new(format!("[読取専用] {reason}"))),
            );
        }

        if let Some(ref row) = selected_row
            && row.is_preservation_restricted
        {
            let issues = if row.preservation_issues.is_empty() {
                "未知属性または JSON 保存制限を超過しています。".to_owned()
            } else {
                row.preservation_issues.join("／")
            };
            detail_scroll_body = detail_scroll_body.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .when(hc, |d| d.border_2())
                    .when(!hc, |d| d.border_1())
                    .border_color(pal.status_uncertain)
                    .bg(pal.card_bg)
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_bold()
                            .text_color(pal.status_uncertain)
                            .child(Label::new("[復元制限] この思い出は削除・置換・6→7枠目移動を制限しています")),
                    )
                    .child(div().text_xs().text_color(pal.foreground).child(Label::new(issues)))
                    .child(div().text_xs().text_color(pal.muted).child(Label::new(
                        "制限されるのは破壊的操作と JSONのみ枠への押し出し移動のみです。関係ない項目の編集は引き続き行えます。",
                    ))),
            );
        }

        if let Some(ref e) = elig {
            for notice in [
                e.indirect_push_notice_up.as_deref(),
                e.indirect_push_notice_down.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                detail_scroll_body = detail_scroll_body.child(
                    div()
                        .p_2()
                        .rounded_sm()
                        .border_1()
                        .border_color(pal.status_warning)
                        .bg(pal.card_bg)
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_bold()
                                .text_color(pal.status_warning)
                                .child(Label::new("[押し出し移動の事前注意]")),
                        )
                        .child(div().text_xs().child(Label::new(notice.to_owned()))),
                );
            }
        }

        for (orphan_uid, orphan_title, orphan_reason) in orphaned_conflicts {
            detail_scroll_body = detail_scroll_body.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .when(hc, |d| d.border_2())
                    .when(!hc, |d| d.border_1())
                    .border_color(pal.status_uncertain)
                    .bg(pal.card_bg)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_bold()
                                    .text_color(pal.status_uncertain)
                                    .child(Label::new(format!(
                                        "[競合・一覧外] 「{orphan_title}」の未反映入力を保持しています"
                                    ))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.foreground)
                                    .child(Label::new(orphan_reason)),
                            ),
                    )
                    .child(style_tab5_button(
                        Button::new(("memory-orphan-discard", orphan_uid))
                            .small()
                            .outline()
                            .label("この未反映入力を破棄"),
                        composing || confirm_active,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let _ = this.memory_tab.discard_uncommitted_by_uid(orphan_uid);
                        this.sync_memory_detail_inputs(window, cx);
                        cx.notify();
                    }))),
            );
        }

        if let Some(ref draft) = selected_draft
            && draft.has_conflict
        {
            let reason = draft
                .conflict_reason
                .as_deref()
                .unwrap_or("編集開始後に確定内容が変化しました。");
            detail_scroll_body = detail_scroll_body.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .when(hc, |d| d.border_2())
                    .when(!hc, |d| d.border_1())
                    .border_color(pal.status_uncertain)
                    .bg(pal.card_bg)
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_bold()
                            .text_color(pal.status_uncertain)
                            .child(Label::new("[競合] 未反映入力を保留しています")),
                    )
                    .child(div().text_xs().child(Label::new(reason.to_owned()))),
            );
        }

        if let Some((msg, confirm_label)) = confirm_copy {
            let confirm_border = if is_delete_confirm {
                pal.status_uncertain
            } else {
                pal.status_warning
            };
            detail_scroll_body = detail_scroll_body.child(
                div()
                    .id("memory-confirm-banner")
                    .p_2p5()
                    .rounded_md()
                    .border_2()
                    .border_color(confirm_border)
                    .bg(pal.card_bg)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().font_bold().child(Label::new(msg)))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                self.wrap_test_memory_btn(
                                    "memory-confirm-ok",
                                    style_tab5_button(
                                        Button::new("memory-confirm-ok")
                                            .small()
                                            .when(is_delete_confirm, |b| b.danger())
                                            .when(!is_delete_confirm, |b| b.primary())
                                            .label(confirm_label),
                                        composing,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                ws.update(cx, |w, cx| {
                                                    let _ = this.memory_tab.confirm_active_flow(w);
                                                    cx.notify();
                                                });
                                                this.sync_memory_detail_inputs(window, cx);
                                                let target = this
                                                    .memory_confirm_return_focus
                                                    .take()
                                                    .unwrap_or_else(|| {
                                                        this.memory_list_focus.clone()
                                                    });
                                                window.focus(&target, cx);
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                            )
                            .child(
                                self.wrap_test_memory_btn(
                                    "memory-confirm-cancel",
                                    Button::new("memory-confirm-cancel")
                                        .small()
                                        .outline()
                                        .label("キャンセル (Esc)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let fallback = this.memory_list_focus.clone();
                                            this.dismiss_memory_confirm_and_restore_focus(
                                                &fallback, window, cx,
                                            );
                                        })),
                                ),
                            ),
                    ),
            );
        }

        let feedback_chip = feedback.map(|(msg, is_err)| {
            let tone_color = if is_err {
                pal.status_uncertain
            } else {
                pal.status_normal
            };
            let prefix = if is_err { "[エラー]" } else { "[完了]" };
            div()
                .text_xs()
                .font_bold()
                .text_color(tone_color)
                .child(Label::new(format!("{prefix} {msg}")))
        });

        match (selected_row.as_ref(), selected_detail.as_ref()) {
            (None, _) | (_, None) => {
                detail_scroll_body = detail_scroll_body.child(
                    div()
                        .p_3()
                        .text_sm()
                        .text_color(pal.muted)
                        .child(Label::new(
                            "左の一覧から思い出を選択するか、「通常思い出を追加」／「空白保持枠を補充」で作成してください。",
                        )),
                );
            }
            (Some(row), Some(rec)) => {
                detail_scroll_body =
                    detail_scroll_body.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pb_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_base().font_bold().child(Label::new(
                                        format!("枠 {} の詳細", row.slot_index + 1),
                                    )))
                                    .child(badge(
                                        row.zone.badge_label(),
                                        if row.zone == MemorySlotZone::HtmlDisplay {
                                            pal.status_badge_fg
                                        } else {
                                            pal.muted
                                        },
                                        pal.border,
                                    )),
                            )
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child(Label::new(format!("ID: {}", row.id_display))),
                            ),
                    );

                if row.is_placeholder {
                    detail_scroll_body = detail_scroll_body.child(
                        div()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card_bg)
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().text_sm().font_bold().child(Label::new("空白保持枠です")))
                            .child(div().text_xs().text_color(pal.muted).child(Label::new(
                                "この枠は位置を保持するための空白枠であり、直接編集できません。編集するには「通常へ変換」を実行してください。",
                            )))
                            .child(
                                div().flex().flex_wrap().gap_2().child(
                                    self.wrap_test_memory_btn(
                                        "memory-btn-convert-detail",
                                        style_tab5_button(
                                            Button::new("memory-btn-convert-detail")
                                                .small()
                                                .primary()
                                                .label("通常へ変換"),
                                            !can_convert,
                                            pal,
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                this.memory_confirm_return_focus =
                                                    Some(this.memory_list_focus.clone());
                                                let _ = this
                                                    .memory_tab
                                                    .request_convert_selected_to_normal(ws.read(cx));
                                                window.focus(&this.memory_list_focus, cx);
                                            }
                                            cx.notify();
                                        })),
                                    ),
                                ),
                            ),
                    );
                } else {
                    let (title_cnt, title_over) = format_memory_char_count(&rec.title);
                    let (sum_cnt, sum_over) = format_memory_char_count(&rec.summary);
                    let (loc_cnt, loc_over) = format_memory_char_count(&rec.location);
                    let (int_cnt, int_over) = format_memory_char_count(&rec.intent);
                    let (out_cnt, out_over) = format_memory_char_count(&rec.outcome);

                    let field_header = |label: &'static str, cnt: String, over: bool| {
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .justify_between()
                            .gap_2()
                            .child(div().text_sm().font_bold().child(Label::new(label)))
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_xs()
                                    .text_color(if over { pal.status_warning } else { pal.muted })
                                    .child(Label::new(if over {
                                        format!("{cnt} [目安超過]")
                                    } else {
                                        cnt
                                    })),
                            )
                    };

                    let summary_field = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_header("概要", sum_cnt, sum_over))
                        .when(can_mount_detail, |d| {
                            d.child(focus_safe_memory_textarea(
                                &self.memory_summary_area,
                                mw_weak.clone(),
                                "思い出概要",
                            ))
                        })
                        .when(!can_mount_detail, |d| {
                            d.child(
                                div()
                                    .p_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(pal.card_bg)
                                    .text_sm()
                                    .child(Label::new(rec.summary.clone())),
                            )
                        });
                    let location_field = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_header("場所", loc_cnt, loc_over))
                        .when(can_mount_detail, |d| {
                            d.child(focus_safe_memory_textarea(
                                &self.memory_location_area,
                                mw_weak.clone(),
                                "思い出場所",
                            ))
                        })
                        .when(!can_mount_detail, |d| {
                            d.child(
                                div()
                                    .p_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(pal.card_bg)
                                    .text_sm()
                                    .child(Label::new(rec.location.clone())),
                            )
                        });
                    let intent_field = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_header("意図", int_cnt, int_over))
                        .when(can_mount_detail, |d| {
                            d.child(focus_safe_memory_textarea(
                                &self.memory_intent_area,
                                mw_weak.clone(),
                                "思い出意図",
                            ))
                        })
                        .when(!can_mount_detail, |d| {
                            d.child(
                                div()
                                    .p_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(pal.card_bg)
                                    .text_sm()
                                    .child(Label::new(rec.intent.clone())),
                            )
                        });
                    let outcome_field = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(field_header("結果", out_cnt, out_over))
                        .when(can_mount_detail, |d| {
                            d.child(focus_safe_memory_textarea(
                                &self.memory_outcome_area,
                                mw_weak.clone(),
                                "思い出結果",
                            ))
                        })
                        .when(!can_mount_detail, |d| {
                            d.child(
                                div()
                                    .p_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(pal.card_bg)
                                    .text_sm()
                                    .child(Label::new(rec.outcome.clone())),
                            )
                        });

                    detail_scroll_body = detail_scroll_body
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(field_header("タイトル", title_cnt, title_over))
                                .when(can_mount_detail, |d| {
                                    d.child(shared_undo_memory_input(
                                        &self.memory_title_input,
                                        mw_weak.clone(),
                                        "思い出タイトル",
                                    ))
                                })
                                .when(!can_mount_detail, |d| {
                                    d.child(
                                        div()
                                            .p_2()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(pal.border)
                                            .bg(pal.card_bg)
                                            .text_sm()
                                            .child(Label::new(rec.title.clone())),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .when(!is_stacked, |d| d.flex_row().items_start())
                                .when(is_stacked, |d| d.flex_col())
                                .gap_2()
                                .child(summary_field)
                                .child(location_field),
                        )
                        .child(
                            div()
                                .flex()
                                .when(!is_stacked, |d| d.flex_row().items_start())
                                .when(is_stacked, |d| d.flex_col())
                                .gap_2()
                                .child(intent_field)
                                .child(outcome_field),
                        );

                    // --- Inline Tag Editor (flat ScrollHandle children, no modal) ---
                    let mut tag_rows: Vec<AnyElement> = Vec::with_capacity(rec.tags.len().max(1));
                    if rec.tags.is_empty() {
                        tag_rows.push(
                            div()
                                .flex_shrink_0()
                                .p_2()
                                .text_xs()
                                .text_color(pal.muted)
                                .child(Label::new("タグはまだありません（0 件）。"))
                                .into_any_element(),
                        );
                    } else {
                        for (tag_idx, tag_val) in rec.tags.iter().enumerate() {
                            let is_sel = selected_tag_ix == Some(tag_idx);
                            let tag_display = format_tag_display(tag_val);
                            let is_empty_tag = tag_val.is_empty();
                            tag_rows.push(
                                div()
                                    .id(memory_tag_element_id(row.memory_uid, tag_idx))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .when(is_sel || hc, |d| d.border_2())
                                    .when(!is_sel && !hc, |d| d.border_1())
                                    .border_color(if is_sel { pal.accent } else { pal.border })
                                    .bg(if is_sel {
                                        pal.status_selected_bg
                                    } else {
                                        pal.card_bg
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(ws) = &this.workspace {
                                            let _ = this
                                                .memory_tab
                                                .select_tag(Some(tag_idx), ws.read(cx));
                                            this.sync_memory_detail_inputs(window, cx);
                                            window.focus(&this.memory_tags_focus, cx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .font_family("monospace")
                                                    .text_xs()
                                                    .text_color(pal.muted)
                                                    .child(Label::new(format!("#{}", tag_idx + 1))),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_sm()
                                                    .when(is_empty_tag, |d| d.text_color(pal.muted))
                                                    .child(Label::new(tag_display)),
                                            ),
                                    )
                                    .when(is_sel, |d| {
                                        d.child(badge("[選択中]", pal.accent, pal.accent))
                                    })
                                    .into_any_element(),
                            );
                        }
                    }

                    // AUD-149: keep empty tag lists out of the Tab order while focused controls
                    // (or non-empty tag lists) remain reachable via Tab / Shift+Tab.
                    let tag_list_focus = self
                        .memory_tags_focus
                        .clone()
                        .tab_stop(!rec.tags.is_empty() || tags_focused);
                    let tag_list = div()
                        .id("memory-tags-scroll")
                        .tab_stop(!rec.tags.is_empty() || tags_focused)
                        .track_focus(&tag_list_focus)
                        .track_scroll(&self.memory_tag_scroll)
                        .key_context("MemoryTags")
                        .flex_shrink_0()
                        .min_h(rems(5.0))
                        .max_h(rems(7.5))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_1()
                        .rounded_sm()
                        .when(tags_focused, |d| d.border_2().border_color(pal.focus_ring))
                        .when(!tags_focused, |d| d.border_1().border_color(pal.border))
                        .bg(pal.card_bg)
                        .on_action(cx.listener(|this, _: &SelectPrevMemoryTag, window, cx| {
                            if this.is_any_input_composing(cx) {
                                return;
                            }
                            if let Some(ws) = &this.workspace
                                && let Ok(Some(ix)) = this.memory_tab.select_prev_tag(ws.read(cx))
                            {
                                this.memory_tag_scroll.scroll_to_item(ix);
                                this.sync_memory_detail_inputs(window, cx);
                            }
                            cx.notify();
                        }))
                        .on_action(cx.listener(|this, _: &SelectNextMemoryTag, window, cx| {
                            if this.is_any_input_composing(cx) {
                                return;
                            }
                            if let Some(ws) = &this.workspace
                                && let Ok(Some(ix)) = this.memory_tab.select_next_tag(ws.read(cx))
                            {
                                this.memory_tag_scroll.scroll_to_item(ix);
                                this.sync_memory_detail_inputs(window, cx);
                            }
                            cx.notify();
                        }))
                        .on_action(
                            cx.listener(|this, _: &DeleteSelectedMemoryTag, window, cx| {
                                if this.is_any_input_composing(cx) {
                                    return;
                                }
                                if let Some(ws) = &this.workspace
                                    && this.memory_tab.remove_selected_tag(ws.read(cx)).is_ok()
                                {
                                    if let Some(ix) = this.memory_tab.selected_tag_index() {
                                        this.memory_tag_scroll.scroll_to_item(ix);
                                    } else {
                                        let fh = this.memory_tag_input.read(cx).focus_handle(cx);
                                        window.focus(&fh, cx);
                                    }
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            }),
                        )
                        .on_action(
                            cx.listener(|this, _: &DismissMemoryTagConfirm, window, cx| {
                                let fallback = this.memory_tags_focus.clone();
                                this.dismiss_memory_confirm_and_restore_focus(
                                    &fallback, window, cx,
                                );
                            }),
                        )
                        .children(tag_rows);

                    detail_scroll_body = detail_scroll_body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .pt_1()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .justify_between()
                                    .gap_2()
                                    .child(div().text_sm().font_bold().child(Label::new(format!(
                                        "タグ（{} 件・順序/重複/空文字を保持）",
                                        rec.tags.len()
                                    )))),
                            )
                            .when(can_mount_detail, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1()
                                        .child(div().flex_1().min_w(rems(10.0)).child(
                                            shared_undo_memory_input(
                                                &self.memory_tag_input,
                                                mw_weak.clone(),
                                                "タグ入力",
                                            ),
                                        ))
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-add",
                                                style_tab5_button(
                                                    Button::new("memory-tag-add")
                                                        .small()
                                                        .label("追加"),
                                                    !can_edit_tags,
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace
                                                        && let Ok(ix) =
                                                            this.memory_tab.add_tag(ws.read(cx))
                                                    {
                                                        this.memory_tag_scroll.scroll_to_item(ix);
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        )
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-clear",
                                                style_tab5_button(
                                                    Button::new("memory-tag-clear")
                                                        .small()
                                                        .outline()
                                                        .label("入力クリア"),
                                                    !can_clear_tag,
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        let _ = this
                                                            .memory_tab
                                                            .clear_tag_input_draft(ws.read(cx));
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        )
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-update",
                                                style_tab5_button(
                                                    Button::new("memory-tag-update")
                                                        .small()
                                                        .label("更新"),
                                                    !can_edit_tags || selected_tag_ix.is_none(),
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        let _ = this
                                                            .memory_tab
                                                            .update_selected_tag(ws.read(cx));
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        )
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-delete",
                                                style_tab5_button(
                                                    Button::new("memory-tag-delete")
                                                        .small()
                                                        .danger()
                                                        .label("削除"),
                                                    !can_edit_tags || selected_tag_ix.is_none(),
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace
                                                        && this
                                                            .memory_tab
                                                            .remove_selected_tag(ws.read(cx))
                                                            .is_ok()
                                                    {
                                                        if let Some(ix) =
                                                            this.memory_tab.selected_tag_index()
                                                        {
                                                            this.memory_tag_scroll
                                                                .scroll_to_item(ix);
                                                        }
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        )
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-up",
                                                style_tab5_button(
                                                    Button::new("memory-tag-up")
                                                        .small()
                                                        .label("タグを上へ"),
                                                    !can_tag_up,
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        let _ = this
                                                            .memory_tab
                                                            .move_selected_tag_up(ws.read(cx));
                                                        if let Some(ix) =
                                                            this.memory_tab.selected_tag_index()
                                                        {
                                                            this.memory_tag_scroll
                                                                .scroll_to_item(ix);
                                                        }
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        )
                                        .child(
                                            self.wrap_test_memory_btn(
                                                "memory-tag-down",
                                                style_tab5_button(
                                                    Button::new("memory-tag-down")
                                                        .small()
                                                        .label("タグを下へ"),
                                                    !can_tag_down,
                                                    pal,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        let _ = this
                                                            .memory_tab
                                                            .move_selected_tag_down(ws.read(cx));
                                                        if let Some(ix) =
                                                            this.memory_tab.selected_tag_index()
                                                        {
                                                            this.memory_tag_scroll
                                                                .scroll_to_item(ix);
                                                        }
                                                        this.sync_memory_detail_inputs(window, cx);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                        ),
                                )
                            })
                            .child(tag_list),
                    );
                }
            }
        }

        // Pinned action bar (always visible without hunting/scrolling!)
        let action_bar = div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(if selected_has_conflict {
                pal.status_uncertain
            } else if selected_has_uncommitted {
                pal.status_warning
            } else {
                pal.border
            })
            .bg(pal.panel_bg)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(if selected_has_conflict {
                        badge("[競合]", pal.status_uncertain, pal.status_uncertain)
                    } else if selected_has_uncommitted {
                        badge("[未反映あり]", pal.status_warning, pal.status_warning)
                    } else {
                        badge("[確定済み]", pal.status_normal, pal.status_normal)
                    })
                    .children(feedback_chip)
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new("5 項目＋タグを一括確定（Undo 1 回）")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-discard",
                            style_tab5_button(
                                Button::new("memory-btn-discard")
                                    .outline()
                                    .label("未反映を破棄"),
                                !can_discard,
                                pal,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        this.memory_confirm_return_focus =
                                            Some(this.memory_list_focus.clone());
                                        let _ = this
                                            .memory_tab
                                            .request_discard_selected_uncommitted(ws.read(cx));
                                        window.focus(&this.memory_list_focus, cx);
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    )
                    .child(
                        self.wrap_test_memory_btn(
                            "memory-btn-apply",
                            style_tab5_button(
                                Button::new("memory-btn-apply")
                                    .primary()
                                    .label("変更を反映"),
                                !can_apply,
                                pal,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        ws.update(cx, |w, cx| {
                                            let _ = this.memory_tab.apply_selected_memory(w);
                                            cx.notify();
                                        });
                                        this.sync_memory_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    ),
            );

        let right_pane = div()
            .when(!is_stacked, |d| d.flex_1().min_w_0().min_h_0())
            .when(is_stacked, |d| d.w_full().flex_shrink_0())
            .flex()
            .flex_col()
            .gap_2()
            .child(detail_scroll_body)
            .child(action_bar);

        let container = if is_stacked {
            div()
                .id("tab5-memories-layout")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_3()
                .child(left_pane)
                .child(right_pane)
        } else {
            div()
                .id("tab5-memories-layout")
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_row()
                .items_stretch()
                .gap_3()
                .child(left_pane)
                .child(right_pane)
        };

        #[cfg(test)]
        {
            let content_bounds = self.test_memory_content_bounds.clone();
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .on_children_prepainted(move |bounds, _, _| {
                    *content_bounds.borrow_mut() = bounds.first().copied();
                })
                .child(container)
                .into_any_element()
        }
        #[cfg(not(test))]
        {
            container.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_keybindings;

    #[::core::prelude::v1::test]
    fn g4b_06_keybindings_layout_and_focus_contexts() {
        let bindings = shell_keybindings();
        let expected_contexts = [
            ("up", "g1_shell::SelectPrevMemorySlot", "MemoryList"),
            ("down", "g1_shell::SelectNextMemorySlot", "MemoryList"),
            ("delete", "g1_shell::DeleteSelectedMemory", "MemoryList"),
            ("escape", "g1_shell::DismissMemoryConfirm", "MemoryList"),
            ("up", "g1_shell::SelectPrevMemoryTag", "MemoryTags"),
            ("down", "g1_shell::SelectNextMemoryTag", "MemoryTags"),
            ("delete", "g1_shell::DeleteSelectedMemoryTag", "MemoryTags"),
            ("escape", "g1_shell::DismissMemoryTagConfirm", "MemoryTags"),
        ];
        for (key, action, ctx) in expected_contexts {
            let found = bindings.iter().any(|b| {
                let parsed = Keystroke::parse(key).expect("parse");
                b.keystrokes().len() == 1
                    && b.keystrokes()[0].inner() == &parsed
                    && b.action().name() == action
                    && b.predicate().is_some_and(|p| p.to_string().contains(ctx))
            });
            assert!(found, "missing binding ({key}, {action}, {ctx})");
        }

        // Breakpoint < 720px switches to vertical stacking.
        assert_eq!(select_memory_layout_mode(720.0), MemoryLayoutMode::TwoPane);
        assert_eq!(select_memory_layout_mode(719.9), MemoryLayoutMode::Stacked);
        assert_eq!(select_memory_layout_mode(1220.0), MemoryLayoutMode::TwoPane);
        assert_eq!(select_memory_layout_mode(580.0), MemoryLayoutMode::Stacked);

        let avail_1280 = compute_memories_available_width(1280.0, 16.0, false);
        assert!(avail_1280 >= MEMORY_STACK_BREAKPOINT_PX);
        let avail_640 = compute_memories_available_width(640.0, 16.0, false);
        assert!(avail_640 < MEMORY_STACK_BREAKPOINT_PX);

        // Tab 5 & Tab 6 connected (Tab 6 connected in R4-G4c).
        assert!(TabId::Memories.is_connected());
        assert_eq!(TabId::Memories.tab_bar_label(), "思い出");
        assert!(TabId::VoiceAndSubIcons.is_connected());
        assert_eq!(
            TabId::VoiceAndSubIcons.tab_bar_label(),
            "ボイス・追加アイコン"
        );
    }

    #[cfg(windows)]
    fn send_key_no_simulated_ime(window: &mut Window, key: &'static str, cx: &mut App) {
        let mut ks = Keystroke::parse(key).expect("parse keystroke");
        ks.key_char = None;
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: ks.clone(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
    }

    #[cfg(windows)]
    fn click_bounds(window: &mut Window, b: Bounds<Pixels>, cx: &mut App) {
        let center = point(
            b.origin.x + b.size.width / 2.0,
            b.origin.y + b.size.height / 2.0,
        );
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: center,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: center,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    }

    #[cfg(windows)]
    async fn pump_frame(main_win: &AnyWindowHandle, cx: &mut AsyncApp) {
        main_win
            .update(cx, |_, window, _| window.refresh())
            .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(60))
            .await;
    }

    #[cfg(windows)]
    async fn maybe_capture_png(out_name: &str, cx: &AsyncApp) {
        let Some(script) = std::env::var_os("SAGA_SEEKER_CAPTURE_SCRIPT") else {
            return;
        };
        let Some(out_dir) = std::env::var_os("SAGA_SEEKER_CAPTURE_DIR") else {
            return;
        };
        let script_str = script.to_string_lossy().into_owned();
        let out_path = std::path::PathBuf::from(out_dir)
            .join(out_name)
            .to_string_lossy()
            .into_owned();
        let res = cx
            .background_spawn(async move {
                std::process::Command::new("powershell")
                    .args([
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        &script_str,
                        "-WindowTitle",
                        crate::V3_DESKTOP_WINDOW_TITLE,
                        "-OutPath",
                        &out_path,
                    ])
                    .output()
            })
            .await
            .expect("run capture script");
        assert!(
            res.status.success(),
            "capture {out_name} failed: {}",
            String::from_utf8_lossy(&res.stderr)
        );
    }

    #[cfg(windows)]
    fn check_row_visible(
        scroll: &ScrollHandle,
        ix: usize,
        label: &str,
    ) -> Result<Point<Pixels>, String> {
        let count = scroll.children_count();
        if count <= ix {
            return Err(format!(
                "[{label}] ScrollHandle children_count={count} <= selected index {ix}"
            ));
        }
        let viewport = scroll.bounds();
        if viewport.size.height <= px(0.) {
            return Err(format!("[{label}] invalid viewport bounds: {viewport:?}"));
        }
        let item = scroll
            .bounds_for_item(ix)
            .ok_or_else(|| format!("[{label}] missing bounds_for_item({ix})"))?;
        let off = scroll.offset();
        let vis_top = item.top() + off.y;
        let vis_bottom = item.bottom() + off.y;
        let ok = if item.size.height <= viewport.size.height {
            vis_top >= viewport.top() - px(1.) && vis_bottom <= viewport.bottom() + px(1.)
        } else {
            (vis_top - viewport.top()).abs() <= px(1.)
        };
        if !ok {
            return Err(format!(
                "[{label}] row {ix} NOT visible: viewport_y={}..{} (h={}), item_y={}..{} (h={}), offset_y={}, vis_y={}..{}, max_offset_y={}",
                viewport.top(),
                viewport.bottom(),
                viewport.size.height,
                item.top(),
                item.bottom(),
                item.size.height,
                off.y,
                vis_top,
                vis_bottom,
                scroll.max_offset().y
            ));
        }
        Ok(off)
    }

    #[cfg(windows)]
    fn make_blank_window_html(id: &str) -> Vec<u8> {
        use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs};
        sheet_app::Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: id.to_owned(),
                exported_at: "2027-01-02T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html")
    }

    #[cfg(windows)]
    fn make_aud147_restricted_window_html() -> Vec<u8> {
        use crate::g2_editor::SheetWorkspace;
        use sheet_app::ProcessSaveGate;
        use sheet_core::MAX_MEMORY_EXTRA_ATTRS;
        let mut ws = SheetWorkspace::open_bytes(
            "seed.html",
            make_blank_window_html("g4b-aud147"),
            ProcessSaveGate::new(),
        )
        .unwrap();
        for i in 0..7 {
            let pos = ws
                .session_mut()
                .add_normal_memory(format!("mem-{i}"))
                .unwrap();
            ws.session_mut()
                .commit_memory_edits(
                    pos,
                    format!("記憶{}", i + 1),
                    format!("概要{}", i + 1),
                    String::new(),
                    String::new(),
                    String::new(),
                    vec![],
                )
                .unwrap();
        }
        let s = String::from_utf8(ws.render_draft_bytes().unwrap()).unwrap();
        let extra_attrs: String = (0..=MAX_MEMORY_EXTRA_ATTRS)
            .map(|i| format!("data-extra-{i}=\"v{i}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let needle = "data-memory-id=\"mem-5\"";
        let replaced = s.replacen(needle, &format!("{needle} {extra_attrs}"), 1);
        assert_ne!(replaced, s);
        replaced.into_bytes()
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn g4b_06_real_window_tab5_gui_event_flow_and_scroll_bounds() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4B] CI_SKIPPED_REAL_WINDOW: g4b_06 real GPUI window GUI-event/scroll test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g4b06-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Light,
                basic_background: BackgroundMode::None,
                ..AppSettings::default()
            },
            false,
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(40.0), px(40.0)),
                size(px(1280.0), px(800.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::V3_DESKTOP_WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "g4b06.html".to_owned(),
                        make_blank_window_html("g4b-06"),
                        window,
                        cx,
                    )
                    .expect("open blank sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Alt+5 switches to Tab 5 (0-item empty state).
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-5", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::Memories
                );
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .memories()
                        .len()),
                    0
                );

                // 2. Real clicks: Add normal memory (0->1) and Fill placeholders (1->15).
                let add_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-add")
                            .copied()
                    })
                    .expect("memory-btn-add bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, add_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .memories()
                        .len()),
                    1
                );

                let fill_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-fill")
                            .copied()
                    })
                    .expect("memory-btn-fill bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, fill_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .memories()
                        .len()),
                    15
                );

                // 3. Edit slot 0 fields (>1000 chars on summary, NO truncation) + tags (empty, dup, special).
                let long_summary = format!("開始\n{}\n終端<>&\"'", "あ".repeat(1020));
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.memory_title_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "港町の誓い", window, cx);
                            });
                            v.memory_summary_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, &long_summary, window, cx);
                            });
                            v.memory_location_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "王都の港", window, cx);
                            });
                            v.memory_intent_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "仲間を守る", window, cx);
                            });
                            v.memory_outcome_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "出航できた", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                // Add tags: "重要", "" (empty), "a|b<>&\"'", "重要" (dup).
                for (expected_len, tag) in ["重要", "", "a|b<>&\"'", "重要"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| (i + 1, t))
                {
                    main_win
                        .update(cx, |_, window, cx| {
                            view.update(cx, |v, cx| {
                                v.memory_tag_input.update(cx, |s, cx| {
                                    let len = s.value().len();
                                    s.replace_text_in_range(Some(0..len), tag, window, cx);
                                });
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    let tadd_b = view
                        .read_with(cx, |v, _| {
                            v.test_memory_button_bounds
                                .borrow()
                                .get("memory-tag-add")
                                .copied()
                        })
                        .expect("memory-tag-add bounds");
                    main_win
                        .update(cx, |_, window, cx| click_bounds(window, tadd_b, cx))
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    let cur_len = view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        v.memory_tab.detail_record(w, 0).unwrap().tags.len()
                    });
                    assert_eq!(
                        cur_len, expected_len,
                        "clicking memory-tag-add at {tadd_b:?} for tag {tag:?} must add tag"
                    );
                }
                // Reorder last tag up, update tag 0, then verify order.
                let tup_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-tag-up")
                            .copied()
                    })
                    .expect("memory-tag-up bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, tup_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // Apply atomically via real click.
                let apply_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-apply")
                            .copied()
                    })
                    .expect("memory-btn-apply bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, apply_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let mem0 = &v.workspace.as_ref().unwrap().read(cx).memories()[0];
                    assert_eq!(mem0.title, "港町の誓い");
                    assert_eq!(mem0.summary, long_summary);
                    assert_eq!(mem0.tags, vec!["重要", "", "重要", "a|b<>&\"'"]);
                    assert!(!v.memory_tab.has_gui_uncommitted_changes());
                });

                // Delete last tag in uncommitted draft, then test discard confirmation!
                let tdel_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-tag-delete")
                            .copied()
                    })
                    .expect("memory-tag-delete bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, tdel_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.memory_tab.has_gui_uncommitted_changes()));
                let discard_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-discard")
                            .copied()
                    })
                    .expect("memory-btn-discard bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, discard_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let ok_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-confirm-ok")
                            .copied()
                    })
                    .expect("memory-confirm-ok bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, ok_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert!(!v.memory_tab.has_gui_uncommitted_changes());
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).memories()[0]
                            .tags
                            .len(),
                        4
                    );
                });

                // 4. Screenshot captures: Light 1280x800, Dark 1280x800, HighContrast 1280x800.
                maybe_capture_png("tab5-memories-1280x800-light.png", cx).await;

                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Dark
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                maybe_capture_png("tab5-memories-1280x800-dark.png", cx).await;

                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // HighContrast
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                maybe_capture_png("tab5-memories-1280x800-hc.png", cx).await;

                // Restore Light for scroll, keyboard, tab-switching, and narrow stacking checks.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Light
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 5. Alt+Down / Alt+Up reorder tracks memory_uid.
                let uid0 = view.read_with(cx, |v, cx| {
                    v.workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .memory_slot_summary(0)
                        .unwrap()
                        .memory_uid
                });
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).memory_list_focus.clone();
                        window.focus(&fh, cx);
                        send_key_no_simulated_ime(window, "alt-down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(w.memory_slot_summary(1).unwrap().memory_uid, uid0);
                    assert_eq!(v.memory_tab.selected_memory_uid(), Some(uid0));
                });
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-up", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(w.memory_slot_summary(0).unwrap().memory_uid, uid0);
                });

                // 6. Flat ScrollHandle bounds tracking on 15 items + true scroll-follow-disabled negative control.
                for _ in 0..14 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx);
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let off_14 = view
                    .read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(v.memory_tab.selected_slot_index(w), Some(14));
                        assert_eq!(v.memory_list_scroll.children_count(), 15);
                        check_row_visible(&v.memory_list_scroll, 14, "mem-ix14")
                    })
                    .expect("row 14 visible with scroll follow enabled");
                assert!(off_14.y < px(0.));

                // Negative control: disable scroll follow, reset to top, dispatch 14 real Down keys -> MUST fail visibility!
                view.update(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    v.memory_tab.select_slot_by_index(0, w);
                    v.memory_list_scroll.set_offset(point(px(0.), px(0.)));
                    v.test_disable_memory_list_scroll_follow = true;
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..14 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx);
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let neg_err = view.read_with(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(v.memory_tab.selected_slot_index(w), Some(14));
                    check_row_visible(&v.memory_list_scroll, 14, "neg-mem-ix14")
                });
                assert!(
                    neg_err.is_err(),
                    "disabled scroll follow must fail visibility check for row 14"
                );
                // Re-enable scroll follow -> passes again!
                view.update(cx, |v, cx| {
                    v.test_disable_memory_list_scroll_follow = false;
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    v.memory_tab.select_slot_by_index(0, w);
                    v.memory_list_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..14 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx);
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    check_row_visible(&v.memory_list_scroll, 14, "reenabled-mem-ix14")
                })
                .expect("re-enabled scroll follow must make row 14 visible");

                // Navigate back to row 0 -> visible.
                for _ in 0..14 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "up", cx);
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    check_row_visible(&v.memory_list_scroll, 0, "mem-ix0")
                })
                .expect("row 0 visible");

                // 7. Continuous Tab 1-5 switching preserves uncommitted Tab 5 draft!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.memory_title_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(Some(0..len), "タブ切替保持", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                for key in ["alt-1", "alt-2", "alt-3", "alt-4", "alt-5"] {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, key, cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                }
                view.read_with(cx, |v, cx| {
                    assert_eq!(v.state.active_tab(), TabId::Memories);
                    assert_eq!(
                        v.memory_title_input.read(cx).value().as_ref(),
                        "タブ切替保持"
                    );
                    assert!(v.memory_tab.has_gui_uncommitted_changes());
                });

                // 8. Narrow 640x760 Light -> vertical stacking (<720px available content width).
                main_win
                    .update(cx, |_, window, _| {
                        window.resize(size(px(640.0), px(760.0)));
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let vp_w = f32::from(window.viewport_size().width);
                        let rem_sz = f32::from(window.rem_size());
                        let avail = compute_memories_available_width(vp_w, rem_sz, false);
                        assert_eq!(select_memory_layout_mode(avail), MemoryLayoutMode::Stacked);
                        let content_b = view
                            .read(cx)
                            .test_memory_content_bounds
                            .borrow()
                            .expect("content bounds captured");
                        assert!(
                            f32::from(content_b.size.width) <= vp_w + 1.0,
                            "narrow layout must not overflow viewport width"
                        );
                    })
                    .unwrap();
                maybe_capture_png("tab5-memories-640x760-light.png", cx).await;

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "g4b_06 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn g4b_07_real_window_tab5_ime_uncommitted_conflicts_and_aud147_controls() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4B] CI_SKIPPED_REAL_WINDOW: g4b_07 real GPUI window IME/conflict/AUD-147 test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::g2_editor::CloseRequestDecision;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g4b07-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Light,
                basic_background: BackgroundMode::None,
                ..AppSettings::default()
            },
            false,
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(60.0), px(60.0)),
                size(px(1280.0), px(800.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::V3_DESKTOP_WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "aud147.html".to_owned(),
                        make_aud147_restricted_window_html(),
                        window,
                        cx,
                    )
                    .expect("open aud147 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-5", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 1. IME active composition keeps detail inputs mounted (AUD-123) and tag commit-Enter suppressed!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.memory_title_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.memory_title_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "かな", None, window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.memory_title_input.read(cx).is_composing());
                    assert!(ws.is_ime_composing());
                    assert!(v.memory_tab.can_mount_detail_inputs(ws, 0));
                    assert_eq!(
                        v.evaluate_close_request(cx),
                        CloseRequestDecision::BlockImeComposing
                    );
                });
                // Commit IME title text.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.memory_title_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(Some(0..len), "未反映題", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 2. While Session::dirty() == false, GUI uncommitted blocks close & file open!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            assert!(!v.workspace.as_ref().unwrap().read(cx).dirty());
                            assert!(v.memory_tab.has_gui_uncommitted_changes());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            assert!(v.can_save_or_checkpoint_now(cx).is_err());
                            assert!(
                                v.open_sheet_from_bytes(
                                    "other.html".to_owned(),
                                    make_blank_window_html("other"),
                                    window,
                                    cx
                                )
                                .is_err()
                            );
                        });
                    })
                    .unwrap();

                // 3. Tag input IME commit-Enter guard: commit-Enter must NOT add tag; next Enter adds once.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.memory_tag_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.memory_tag_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "たぐ", None, window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        v.memory_tab.detail_record(w, 0).unwrap().tags.is_empty()
                    }),
                    "Enter during IME composition must not add tag"
                );
                // Commit IME text -> commit Enter suppressed!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.memory_tag_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(Some(0..len), "タグ1", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        v.memory_tab.detail_record(w, 0).unwrap().tags.is_empty()
                    }),
                    "IME commit Enter must not accidentally add tag"
                );
                // Next intentional Enter adds tag exactly once!
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        v.memory_tab.detail_record(w, 0).unwrap().tags
                    }),
                    vec!["タグ1".to_owned()]
                );

                // 4. Commit an edit on slot 0, then verify CompareWindow Undo/Redo conflict hold when uncommitted draft exists!
                let apply_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-apply")
                            .copied()
                    })
                    .expect("memory-btn-apply bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, apply_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                // Now add uncommitted edit on slot 0.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.memory_title_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(Some(0..len), "競合保留テスト", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                // Open detached CompareWindow & try Ctrl+Z from CompareWindow -> MUST hold!
                view.update(cx, |v, cx| v.open_compare_window(cx));
                pump_frame(&main_win, cx).await;
                let cmp_handle = view
                    .read_with(cx, |v, _| v.detached_compare.as_ref().map(|c| c.handle))
                    .expect("CompareWindow opened");
                let cmp_view =
                    view.read_with(cx, |v, _| v.detached_compare.as_ref().unwrap().view.clone());
                cmp_handle
                    .update(cx, |_, cmp_win, cx| {
                        let fh = cmp_view.upgrade().unwrap().read(cx).focus_handle.clone();
                        cmp_win.focus(&fh, cx);
                        send_key_no_simulated_ime(cmp_win, "ctrl-z", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).memories()[0].title,
                        "未反映題"
                    );
                    assert!(
                        v.open_error.as_deref().is_some_and(|m| m.contains("保留")),
                        "CompareWindow Ctrl+Z must hold when Tab 5 uncommitted draft conflicts"
                    );
                });
                // Recreate slot 0 (origin_uid change) -> draft marked conflicting!
                view.update(cx, |v, cx| {
                    let ws = v.workspace.clone().unwrap();
                    ws.update(cx, |w, cx| {
                        w.replace_memory_with_placeholder(0).unwrap();
                        w.convert_placeholder_to_normal_auto_id(0).unwrap();
                        cx.notify();
                    });
                    v.memory_tab.reconcile_with_workspace(ws.read(cx));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let uid0 = v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .memory_slot_summary(0)
                        .unwrap()
                        .memory_uid;
                    assert!(v.memory_tab.uncommitted_draft(uid0).unwrap().has_conflict);
                });
                // Discard conflicting draft cleanly via discard button + confirm.
                let disc_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-discard")
                            .copied()
                    })
                    .expect("memory-btn-discard bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, disc_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let ok_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-confirm-ok")
                            .copied()
                    })
                    .expect("memory-confirm-ok bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, ok_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 5. AUD-147 restricted slot 5 (#6): delete/replace/move_down restricted; slot 6 (#7): indirect push notice!
                view.update(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    v.memory_tab.select_slot_by_index(5, w);
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    let elig5 = v.memory_tab.action_eligibility(w, 5);
                    assert!(elig5.can_remove.is_err());
                    assert!(elig5.can_replace_placeholder.is_err());
                    assert!(elig5.can_move_down.is_err());
                    assert!(elig5.can_move_up.is_ok());
                    let elig6 = v.memory_tab.action_eligibility(w, 6);
                    assert!(elig6.can_move_up.is_err());
                    assert!(elig6.indirect_push_notice_up.is_some());
                });

                // 6. Delete confirmation Esc cancels and restores focus to memory_list_focus!
                view.update(cx, |v, cx| {
                    let w = v.workspace.as_ref().unwrap().read(cx);
                    v.memory_tab.select_slot_by_index(0, w);
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                let del_b = view
                    .read_with(cx, |v, _| {
                        v.test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-delete")
                            .copied()
                    })
                    .expect("memory-btn-delete bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, del_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.memory_tab.has_active_confirm()));
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "escape", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        assert!(!view.read(cx).memory_tab.has_active_confirm());
                        assert!(view.read(cx).memory_list_focus.is_focused(window));
                        assert_eq!(
                            view.read(cx)
                                .workspace
                                .as_ref()
                                .unwrap()
                                .read(cx)
                                .memories()
                                .len(),
                            7
                        );
                    })
                    .unwrap();

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "g4b_07 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn aud_149_real_window_mouse_free_tab_order_and_tag_keyboard_flow() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4B] CI_SKIPPED_REAL_WINDOW: aud_149 real GPUI window Tab-order test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::g2_editor::SheetWorkspace;
        use crate::shell::G1ShellState;
        use crate::{MainWindow, bind_shell_keys};
        use sheet_app::{AppSettings, BackgroundMode, ProcessSaveGate, SettingsStore, ThemeMode};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let make_html = || {
            let mut ws = SheetWorkspace::open_bytes(
                "seed.html",
                make_blank_window_html("g4b-aud149"),
                ProcessSaveGate::new(),
            )
            .unwrap();
            for i in 0..3 {
                let pos = ws
                    .session_mut()
                    .add_normal_memory(format!("mem-{i}"))
                    .unwrap();
                let tags = if i == 0 {
                    vec![
                        "既存タグ1".to_owned(),
                        "既存タグ2".to_owned(),
                        "既存タグ3".to_owned(),
                    ]
                } else {
                    vec![]
                };
                ws.session_mut()
                    .commit_memory_edits(
                        pos,
                        format!("記憶{}", i + 1),
                        format!("概要{}", i + 1),
                        format!("場所{}", i + 1),
                        format!("意図{}", i + 1),
                        format!("結果{}", i + 1),
                        tags,
                    )
                    .unwrap();
            }
            ws.render_draft_bytes().unwrap()
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-aud149-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Dark,
                basic_background: BackgroundMode::None,
                ..AppSettings::default()
            },
            false,
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(60.0), px(60.0)),
                size(px(1280.0), px(800.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::V3_DESKTOP_WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes("aud149.html".to_owned(), make_html(), window, cx)
                        .expect("open aud149 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Negative control: bare FocusHandle defaults to tab_stop == false (exact AUD-149 root cause).
                main_win
                    .update(cx, |_, _, cx| {
                        let bare = cx.focus_handle();
                        assert!(
                            !bare.tab_stop,
                            "AUD-149 negative control: bare FocusHandle must default to tab_stop=false"
                        );
                        let v = view.read(cx);
                        assert!(v.memory_list_focus.tab_stop);
                        assert!(v.memory_tags_focus.tab_stop);
                    })
                    .unwrap();

                // 2. NO mouse click anywhere! Switch to Tab 5 via real keyboard shortcut Alt+5.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-5", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                maybe_capture_png("aud149_dark_1280_tags.png", cx).await;

                // 2b. AUD-149 reinforced continuous zero-mouse, zero-window.focus() keyboard E2E flow
                //     from fresh app launch state:
                //     Alt+5 -> Tab to tag input -> Tab to tag list -> Up/Down -> Shift+Tab to tag input
                //     -> edit -> Tab to 更新 button + Enter -> Tab to tag list -> Delete to 0 tags
                //     (auto focus return to tag input) -> add tag via Enter -> Tab reaches tag list again.
                let mut reached_input = false;
                for _ in 0..45 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            let v = view.read(cx);
                            reached_input = v
                                .memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                        })
                        .unwrap();
                    if reached_input {
                        break;
                    }
                }
                assert!(
                    reached_input,
                    "AUD-149 E2E: Tab must reach memory_tag_input without window.focus"
                );

                let mut reached_tags = false;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            reached_tags = view.read(cx).memory_tags_focus.is_focused(window);
                        })
                        .unwrap();
                    if reached_tags {
                        break;
                    }
                }
                assert!(
                    reached_tags,
                    "AUD-149 E2E: Tab must reach memory_tags_focus without window.focus"
                );

                for (key, expected_ix, expected_text) in [
                    ("down", Some(0), "既存タグ1"),
                    ("down", Some(1), "既存タグ2"),
                    ("up", Some(0), "既存タグ1"),
                ] {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, key, cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, _, cx| {
                            let v = view.read(cx);
                            assert_eq!(v.memory_tab.selected_tag_index(), expected_ix);
                            assert_eq!(v.memory_tab.tag_input_draft(), expected_text);
                        })
                        .unwrap();
                }

                let mut back_to_input = false;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "shift-tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            let v = view.read(cx);
                            back_to_input = v
                                .memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                        })
                        .unwrap();
                    if back_to_input {
                        break;
                    }
                }
                assert!(
                    back_to_input,
                    "AUD-149 E2E: Shift+Tab must return to memory_tag_input without window.focus"
                );

                // Edit tag input -> Tab 3x to 更新 button (追加 -> 入力クリア -> 更新) -> Enter.
                main_win
                    .update(cx, |_, window, cx| {
                        let input = view.read(cx).memory_tag_input.clone();
                        input.update(cx, |inp, cx| {
                            let len = inp.value().len();
                            inp.replace_text_in_range(Some(0..len), "更新後タグ", window, cx);
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                for _ in 0..3 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                }
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(
                            v.memory_tab.detail_record(w, 0).unwrap().tags,
                            vec!["更新後タグ", "既存タグ2", "既存タグ3"],
                            "AUD-149 E2E: keyboard Enter on 更新 button must update tag"
                        );
                        assert!(!v.memory_tab.has_dirty_tag_input());
                    })
                    .unwrap();

                let mut back_to_tags = false;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            back_to_tags = view.read(cx).memory_tags_focus.is_focused(window);
                        })
                        .unwrap();
                    if back_to_tags {
                        break;
                    }
                }
                assert!(
                    back_to_tags,
                    "AUD-149 E2E: Tab must reach memory_tags_focus after update"
                );
                for remaining in [2usize, 1, 0] {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "delete", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, _, cx| {
                            let v = view.read(cx);
                            let w = v.workspace.as_ref().unwrap().read(cx);
                            assert_eq!(
                                v.memory_tab.detail_record(w, 0).unwrap().tags.len(),
                                remaining
                            );
                        })
                        .unwrap();
                }
                main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        assert!(
                            v.memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window),
                            "AUD-149 E2E: deleting down to 0 tags must return focus to memory_tag_input"
                        );
                    })
                    .unwrap();

                // Add a tag from 0 tags via text input + Enter (NO window.focus).
                main_win
                    .update(cx, |_, window, cx| {
                        let input = view.read(cx).memory_tag_input.clone();
                        input.update(cx, |inp, cx| {
                            let len = inp.value().len();
                            inp.replace_text_in_range(Some(0..len), "ゼロから追加", window, cx);
                        });
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(
                            v.memory_tab.detail_record(w, 0).unwrap().tags,
                            vec!["ゼロから追加"]
                        );
                    })
                    .unwrap();

                // After re-render, Tab reaches the newly non-empty memory_tags_focus again.
                let mut re_reached_tags = false;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            re_reached_tags = view.read(cx).memory_tags_focus.is_focused(window);
                        })
                        .unwrap();
                    if re_reached_tags {
                        break;
                    }
                }
                assert!(
                    re_reached_tags,
                    "AUD-149 E2E: after adding tag from 0, Tab must reach memory_tags_focus again"
                );

                // Reset memory 0 back to its 3 initial tags cleanly for existing Steps 3..7.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| {
                            if let Some(ws) = &this.workspace {
                                let uids: Vec<u64> = ws
                                    .read(cx)
                                    .memory_slot_summaries()
                                    .iter()
                                    .map(|s| s.memory_uid)
                                    .collect();
                                for uid in uids {
                                    let _ = this.memory_tab.discard_uncommitted_by_uid(uid);
                                }
                                let _ = this.memory_tab.select_slot_by_index(0, ws.read(cx));
                                this.sync_memory_detail_inputs(window, cx);
                            }
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 3. Press real Tab repeatedly and track visited controls on Tab 5 (memory 0 has 3 tags).
                let mut saw_list = false;
                let mut saw_title = false;
                let mut saw_summary = false;
                let mut saw_location = false;
                let mut saw_intent = false;
                let mut saw_outcome = false;
                let mut saw_tag_input = false;
                let mut saw_tags_list = false;
                for _ in 0..45 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            let v = view.read(cx);
                            saw_list |= v.memory_list_focus.is_focused(window);
                            saw_title |= v
                                .memory_title_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_summary |= v
                                .memory_summary_area
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_location |= v
                                .memory_location_area
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_intent |= v
                                .memory_intent_area
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_outcome |= v
                                .memory_outcome_area
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_tag_input |= v
                                .memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            saw_tags_list |= v.memory_tags_focus.is_focused(window);
                        })
                        .unwrap();
                }
                assert!(saw_list, "AUD-149: Tab traversal must reach memory_list_focus");
                assert!(saw_title, "AUD-149: Tab traversal must reach memory_title_input");
                assert!(saw_summary, "AUD-149: Tab traversal must reach memory_summary_area");
                assert!(saw_location, "AUD-149: Tab traversal must reach memory_location_area");
                assert!(saw_intent, "AUD-149: Tab traversal must reach memory_intent_area");
                assert!(saw_outcome, "AUD-149: Tab traversal must reach memory_outcome_area");
                assert!(saw_tag_input, "AUD-149: Tab traversal must reach memory_tag_input");
                assert!(saw_tags_list, "AUD-149: Tab traversal must reach memory_tags_focus");

                // 4. Reverse Shift+Tab traversal from memory_tags_focus back to memory_tag_input.
                main_win
                    .update(cx, |_, window, cx| {
                        let tags_fh = view.read(cx).memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                        assert!(tags_fh.is_focused(window));
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let mut shift_tab_saw_tag_input = false;
                for _ in 0..10 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "shift-tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            let v = view.read(cx);
                            shift_tab_saw_tag_input |= v
                                .memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                        })
                        .unwrap();
                    if shift_tab_saw_tag_input {
                        break;
                    }
                }
                assert!(
                    shift_tab_saw_tag_input,
                    "AUD-149: Shift+Tab from tag list must reach memory_tag_input"
                );

                // 5. Real Up / Down / Delete keyboard flow on MemoryTags.
                main_win
                    .update(cx, |_, window, cx| {
                        let tags_fh = view.read(cx).memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        assert_eq!(view.read(cx).memory_tab.selected_tag_index(), Some(0));
                        assert_eq!(view.read(cx).memory_tab.tag_input_draft(), "既存タグ1");
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        assert_eq!(view.read(cx).memory_tab.selected_tag_index(), Some(1));
                        assert_eq!(view.read(cx).memory_tab.tag_input_draft(), "既存タグ2");
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "up", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        assert_eq!(view.read(cx).memory_tab.selected_tag_index(), Some(0));
                    })
                    .unwrap();
                // Delete tag 0 via real Delete key -> tags become ["既存タグ2", "既存タグ3"].
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "delete", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        let rec = v.memory_tab.detail_record(w, 0).unwrap();
                        assert_eq!(rec.tags, vec!["既存タグ2", "既存タグ3"]);
                        assert!(v.memory_tab.has_gui_uncommitted_changes());
                    })
                    .unwrap();

                // 6. Switch to 0-tag memory 1 via keyboard Down on MemoryList:
                //    empty tag list must be skipped by Tab while tag input stays reachable.
                main_win
                    .update(cx, |_, window, cx| {
                        let list_fh = view.read(cx).memory_list_focus.clone();
                        window.focus(&list_fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(v.memory_tab.selected_slot_index(w), Some(1));
                        assert_eq!(v.memory_tab.tag_input_draft(), "");
                    })
                    .unwrap();
                let mut zero_tag_saw_input = false;
                let mut zero_tag_saw_empty_list = false;
                for _ in 0..25 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "tab", cx);
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, window, cx| {
                            let v = view.read(cx);
                            zero_tag_saw_input |= v
                                .memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window);
                            zero_tag_saw_empty_list |= v.memory_tags_focus.is_focused(window);
                        })
                        .unwrap();
                }
                assert!(
                    zero_tag_saw_input,
                    "AUD-149: 0-tag memory must still reach memory_tag_input via Tab"
                );
                assert!(
                    !zero_tag_saw_empty_list,
                    "AUD-149: empty tag list must not trap Tab focus"
                );

                // 7. Right-pane placeholder "通常へ変換" button + Dark disabled button capture.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| {
                            if let Some(ws) = &this.workspace {
                                ws.update(cx, |w, cx| {
                                    let _ = this.memory_tab.fill_placeholder_memories(w);
                                    cx.notify();
                                });
                                let _ = this.memory_tab.select_slot_by_index(3, ws.read(cx));
                                this.sync_memory_detail_inputs(window, cx);
                            }
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                maybe_capture_png("aud149_dark_1280_placeholder_disabled.png", cx).await;
                let convert_detail_bounds = main_win
                    .update(cx, |_, _, cx| {
                        view.read(cx)
                            .test_memory_button_bounds
                            .borrow()
                            .get("memory-btn-convert-detail")
                            .copied()
                    })
                    .unwrap()
                    .expect("memory-btn-convert-detail must render on placeholder");
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, convert_detail_bounds, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        assert!(matches!(
                            view.read(cx).memory_tab.confirm_flow(),
                            MemoryConfirmFlow::ConvertToNormal { .. }
                        ));
                        send_key_no_simulated_ime(window, "escape", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        assert!(!view.read(cx).memory_tab.has_active_confirm());
                    })
                    .unwrap();

                // Optional Light / HighContrast / 640px stacked captures.
                if std::env::var_os("SAGA_SEEKER_CAPTURE_DIR").is_some() {
                    main_win
                        .update(cx, |_, window, cx| {
                            view.update(cx, |this, cx| {
                                this.state.set_theme(ThemeMode::Light, &this.settings_store);
                                crate::sync_gpui_theme(ThemeMode::Light, Some(window), cx);
                                if let Some(ws) = &this.workspace {
                                    let _ = this.memory_tab.select_slot_by_index(0, ws.read(cx));
                                    this.sync_memory_detail_inputs(window, cx);
                                }
                                cx.notify();
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    maybe_capture_png("aud149_light_1280.png", cx).await;

                    main_win
                        .update(cx, |_, window, cx| {
                            view.update(cx, |this, cx| {
                                this.state.set_theme(ThemeMode::HighContrast, &this.settings_store);
                                crate::sync_gpui_theme(ThemeMode::HighContrast, Some(window), cx);
                                cx.notify();
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    maybe_capture_png("aud149_hc_1280.png", cx).await;

                    main_win
                        .update(cx, |_, window, cx| {
                            view.update(cx, |this, cx| {
                                this.state.set_theme(ThemeMode::Light, &this.settings_store);
                                crate::sync_gpui_theme(ThemeMode::Light, Some(window), cx);
                                cx.notify();
                            });
                            window.resize(size(px(640.0), px(760.0)));
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    maybe_capture_png("aud149_light_640_stacked.png", cx).await;
                }

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "aud_149 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn aud_148_real_window_dirty_tag_delete_button_and_key_guard() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4B] CI_SKIPPED_REAL_WINDOW: aud_148 real GPUI window dirty-tag delete guard test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::g2_editor::SheetWorkspace;
        use crate::shell::G1ShellState;
        use crate::{MainWindow, bind_shell_keys};
        use sheet_app::{AppSettings, BackgroundMode, ProcessSaveGate, SettingsStore, ThemeMode};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let make_html = || {
            let mut ws = SheetWorkspace::open_bytes(
                "seed.html",
                make_blank_window_html("g4b-aud148-rw"),
                ProcessSaveGate::new(),
            )
            .unwrap();
            let pos = ws.session_mut().add_normal_memory("mem-0").unwrap();
            ws.session_mut()
                .commit_memory_edits(
                    pos,
                    "記憶A".to_owned(),
                    "概要A".to_owned(),
                    "場所A".to_owned(),
                    "意図A".to_owned(),
                    "結果A".to_owned(),
                    vec!["冒険".to_owned(), "旅".to_owned()],
                )
                .unwrap();
            ws.render_draft_bytes().unwrap()
        };

        let dir =
            std::env::temp_dir().join(format!("saga-seeker-aud148-rw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Dark,
                basic_background: BackgroundMode::None,
                ..AppSettings::default()
            },
            false,
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(60.0), px(60.0)),
                size(px(1280.0), px(800.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::V3_DESKTOP_WINDOW_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes("aud148.html".to_owned(), make_html(), window, cx)
                        .expect("open aud148 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // Switch to Tab 5 via Alt+5.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-5", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // Select tag 0 ("冒険") via MemoryTags Down key.
                main_win
                    .update(cx, |_, window, cx| {
                        let tags_fh = view.read(cx).memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        assert_eq!(view.read(cx).memory_tab.selected_tag_index(), Some(0));
                        assert_eq!(view.read(cx).memory_tab.tag_input_draft(), "冒険");
                    })
                    .unwrap();

                // Type uncommitted edit "冒険者ギルド探索" into memory_tag_input without clicking 更新.
                main_win
                    .update(cx, |_, window, cx| {
                        let input = view.read(cx).memory_tag_input.clone();
                        input.update(cx, |inp, cx| {
                            let len = inp.value().len();
                            inp.replace_text_in_range(Some(0..len), "冒険者ギルド探索", window, cx);
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        assert!(v.memory_tab.has_dirty_tag_input());
                        assert_eq!(v.memory_tab.tag_input_draft(), "冒険者ギルド探索");
                    })
                    .unwrap();

                // (a) Click memory-tag-delete button -> MUST reject with Japanese reason and keep input/tags.
                let del_btn_bounds = main_win
                    .update(cx, |_, _, cx| {
                        view.read(cx)
                            .test_memory_button_bounds
                            .borrow()
                            .get("memory-tag-delete")
                            .copied()
                    })
                    .unwrap()
                    .expect("memory-tag-delete button must be rendered");
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, del_btn_bounds, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        let rec = v.memory_tab.detail_record(w, 0).unwrap();
                        assert_eq!(
                            rec.tags,
                            vec!["冒険", "旅"],
                            "AUD-148 residual: delete button must NOT remove tag while input is dirty"
                        );
                        assert_eq!(v.memory_tab.tag_input_draft(), "冒険者ギルド探索");
                        assert_eq!(
                            v.memory_tag_input.read(cx).value().to_string(),
                            "冒険者ギルド探索"
                        );
                        assert!(v.memory_tab.has_dirty_tag_input());
                        let (fb, is_err) = v.memory_tab.last_feedback().expect("feedback error expected");
                        assert!(is_err);
                        assert!(fb.contains("未確定") || fb.contains("入力クリア"));
                    })
                    .unwrap();

                // (b) Focus MemoryTags and press real Delete key -> MUST reject and keep focus on MemoryTags.
                main_win
                    .update(cx, |_, window, cx| {
                        let tags_fh = view.read(cx).memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                        send_key_no_simulated_ime(window, "delete", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        let rec = v.memory_tab.detail_record(w, 0).unwrap();
                        assert_eq!(
                            rec.tags,
                            vec!["冒険", "旅"],
                            "AUD-148 residual: Delete key must NOT remove tag while input is dirty"
                        );
                        assert_eq!(v.memory_tab.tag_input_draft(), "冒険者ギルド探索");
                        assert_eq!(
                            v.memory_tag_input.read(cx).value().to_string(),
                            "冒険者ギルド探索"
                        );
                        assert!(
                            v.memory_tags_focus.is_focused(window),
                            "rejected Delete key must keep focus on memory_tags_focus"
                        );
                        let (fb, is_err) = v.memory_tab.last_feedback().expect("feedback error expected");
                        assert!(is_err);
                        assert!(fb.contains("未確定") || fb.contains("入力クリア"));
                    })
                    .unwrap();

                // (c) Click "入力クリア" -> re-select tag 0 -> Delete succeeds.
                let clear_btn_bounds = main_win
                    .update(cx, |_, _, cx| {
                        view.read(cx)
                            .test_memory_button_bounds
                            .borrow()
                            .get("memory-tag-clear")
                            .copied()
                    })
                    .unwrap()
                    .expect("memory-tag-clear button must be rendered");
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, clear_btn_bounds, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let tags_fh = view.read(cx).memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                        send_key_no_simulated_ime(window, "down", cx);
                        send_key_no_simulated_ime(window, "delete", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(v.memory_tab.detail_record(w, 0).unwrap().tags, vec!["旅"]);
                    })
                    .unwrap();

                // (d) Edit remaining tag "旅" -> "長旅" -> click "更新" -> Delete succeeds & returns focus to input.
                main_win
                    .update(cx, |_, window, cx| {
                        let input = view.read(cx).memory_tag_input.clone();
                        input.update(cx, |inp, cx| {
                            let len = inp.value().len();
                            inp.replace_text_in_range(Some(0..len), "長旅", window, cx);
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let update_btn_bounds = main_win
                    .update(cx, |_, _, cx| {
                        view.read(cx)
                            .test_memory_button_bounds
                            .borrow()
                            .get("memory-tag-update")
                            .copied()
                    })
                    .unwrap()
                    .expect("memory-tag-update button must be rendered");
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, update_btn_bounds, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        assert!(!v.memory_tab.has_dirty_tag_input());
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert_eq!(v.memory_tab.detail_record(w, 0).unwrap().tags, vec!["長旅"]);
                        let tags_fh = v.memory_tags_focus.clone();
                        window.focus(&tags_fh, cx);
                        send_key_no_simulated_ime(window, "delete", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        assert!(v.memory_tab.detail_record(w, 0).unwrap().tags.is_empty());
                        assert!(
                            v.memory_tag_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window),
                            "deleting last clean tag must return focus to memory_tag_input"
                        );
                    })
                    .unwrap();

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "aud_148 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
