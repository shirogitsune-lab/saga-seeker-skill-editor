// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI view rendering and GUI-event tests for R4-G3c Tab 3 (Skills editor).
//!
//! Extracted from `lib.rs` to keep the shell concise. Both scrollable lists
//! (`skill_list_scroll` and `skill_catalog_scroll`) place `.flex_shrink_0()` rows
//! directly under the `.track_scroll(...)` container to satisfy `gpui 0.3.0`'s
//! `ScrollHandle` direct-child bounds contract (AUD-118).

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        input::{IndentInline, Input, MoveDown, MoveUp, OutdentInline, Textarea, TextareaState},
        label::Label,
    },
    *,
};

use crate::g3c_skills::{
    DEFAULT_SKILL_TYPES, IdRepairConsentFlow, ProtectedReplaceFlow, ProtectedReplaceMode,
    SkillSlotCategory,
};
use crate::shell::TabId;
use crate::theme::ThemePalette;
use crate::{
    ApplySelectedSkillCandidate, CloseSkillCatalog, DeleteSelectedSkill, MainWindow,
    SelectNextSkillCandidate, SelectNextSkillSlot, SelectPrevSkillCandidate, SelectPrevSkillSlot,
};

fn focus_safe_textarea(field: &Entity<TextareaState>, aria: &'static str) -> impl IntoElement {
    let next = field.clone();
    let prev = field.clone();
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
        .child(Textarea::new(field).aria_label(aria).h_24())
}

impl MainWindow {
    fn wrap_test_skill_btn(&self, id: &'static str, child: impl IntoElement) -> AnyElement {
        #[cfg(test)]
        {
            let map = self.test_skill_button_bounds.clone();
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

    pub(crate) fn sync_skill_detail_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let slot = self.skill_tab.selected_slot().unwrap_or(0);
        let (name_val, desc_val) = self.skill_tab.detail_values(ws.read(cx), slot);
        self.syncing_inputs = true;
        if self.skill_name_input.read(cx).value().as_ref() != name_val
            && !self.skill_name_input.read(cx).is_composing()
        {
            self.skill_name_input
                .update(cx, |s, cx| s.set_value(name_val, window, cx));
        }
        if self.skill_desc_area.read(cx).value().as_ref() != desc_val
            && !self.skill_desc_area.read(cx).is_composing()
        {
            self.skill_desc_area
                .update(cx, |s, cx| s.set_value(desc_val, window, cx));
        }
        self.syncing_inputs = false;
    }

    pub(crate) fn sync_skill_replace_inputs(
        &mut self,
        name: String,
        desc: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.syncing_inputs = true;
        if !self.skill_replace_name_input.read(cx).is_composing() {
            self.skill_replace_name_input
                .update(cx, |s, cx| s.set_value(name, window, cx));
        }
        if !self.skill_replace_desc_area.read(cx).is_composing() {
            self.skill_replace_desc_area
                .update(cx, |s, cx| s.set_value(desc, window, cx));
        }
        self.syncing_inputs = false;
    }

    pub(crate) fn scroll_skill_catalog_to(&mut self, ix: usize) {
        #[cfg(test)]
        let allow_scroll = !self.test_disable_skill_catalog_scroll_follow;
        #[cfg(not(test))]
        let allow_scroll = true;
        if allow_scroll {
            self.skill_catalog_scroll.scroll_to_item(ix);
        }
    }

    pub(crate) fn render_skills_tab(
        &self,
        pal: ThemePalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .id("tab3-unloaded")
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::Skills.skeleton_summary()));
        };

        #[cfg(test)]
        self.test_skill_button_bounds.borrow_mut().clear();

        let hc = pal.high_contrast;
        let composing = self.is_any_input_composing(cx);
        let slots_focused = self.skill_slots_focus.is_focused(window);
        let catalog_focused = self.skill_catalog_focus.is_focused(window);
        let w = ws.read(cx);
        let section_editable = w.is_skills_editable();
        let section_ro_reason = w.skills_readonly_reason();
        let rows = self.skill_tab.row_summaries(w);
        let selected_slot = self.skill_tab.selected_slot();
        let selected_row = selected_slot.and_then(|s| rows.get(s).cloned());
        let selected_detail_values = selected_slot
            .map(|s| self.skill_tab.detail_values(w, s))
            .unwrap_or_default();
        let selected_readonly_reason =
            selected_slot.and_then(|s| self.skill_tab.detail_readonly_reason(w, s));
        // AUD-123: Mount Input/Textarea based on structural editability ONLY so transient IME
        // composition never unmounts the focused input widget during re-render.
        let can_mount_detail =
            selected_slot.is_some_and(|s| self.skill_tab.can_mount_detail_inputs(w, s));
        let can_apply_detail =
            !composing && selected_slot.is_some_and(|s| self.skill_tab.can_edit_detail(w, s));
        let can_discard_draft = !composing
            && selected_row
                .as_ref()
                .is_some_and(|r| r.has_uncommitted_draft);
        let can_open_catalog =
            !composing && selected_slot.is_some_and(|s| self.skill_tab.can_open_catalog_for(w, s));
        let has_pending = selected_slot.is_some_and(|s| w.pending_default_skill(s).is_some());
        let is_saved_default = selected_row
            .as_ref()
            .is_some_and(|r| r.category == SkillSlotCategory::Default)
            && !has_pending;
        let skills_len = w.skills().len();
        let can_move_up = !composing
            && section_editable
            && selected_slot.is_some_and(|s| s > 0 && s < skills_len);
        let can_move_down =
            !composing && section_editable && selected_slot.is_some_and(|s| s + 1 < skills_len);
        let can_delete = !composing
            && section_editable
            && selected_slot.is_some_and(|s| s < skills_len)
            && selected_row
                .as_ref()
                .is_some_and(|r| r.category != SkillSlotCategory::Unknown);
        let feedback = self
            .skill_tab
            .last_feedback()
            .map(|(m, is_err)| (m.to_owned(), is_err));

        // Master list rows MUST be direct `.flex_shrink_0()` children of `.track_scroll(...)` (AUD-118).
        let mut master_rows: Vec<AnyElement> = Vec::with_capacity(rows.len().max(1));
        if rows.is_empty() {
            master_rows.push(
                div()
                    .flex_shrink_0()
                    .p_3()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new("スキル枠がありません（0 件）。"))
                    .into_any_element(),
            );
        } else {
            for row in &rows {
                let slot_idx = row.slot_index;
                let is_selected = selected_slot == Some(slot_idx);
                let border_color = if is_selected { pal.accent } else { pal.border };
                master_rows.push(
                    div()
                        .id(("skill-slot-row", slot_idx))
                        .flex_shrink_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .p_2()
                        .rounded_sm()
                        .when(is_selected || hc, |d| d.border_2())
                        .when(!is_selected && !hc, |d| d.border_1())
                        .border_color(border_color)
                        .bg(pal.card_bg)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let ok = this.workspace.as_ref().is_some_and(|ws| {
                                this.skill_tab.select_slot(slot_idx, ws.read(cx))
                            });
                            if ok {
                                this.sync_skill_detail_inputs(window, cx);
                                window.focus(&this.skill_slots_focus, cx);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .font_bold()
                                        .child(Label::new(format!("No.{}", slot_idx + 1))),
                                )
                                .child(
                                    div()
                                        .font_bold()
                                        .child(Label::new(row.name_display.clone())),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(pal.muted)
                                        .child(Label::new(format!("[{}]", row.type_display))),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(pal.muted)
                                        .child(Label::new(row.category.kind_badge())),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(match row.category {
                                            SkillSlotCategory::Default
                                            | SkillSlotCategory::Unknown
                                            | SkillSlotCategory::VacantGapBlocked => {
                                                pal.status_warning
                                            }
                                            SkillSlotCategory::OriginalNeedsIdRepair => {
                                                pal.status_uncertain
                                            }
                                            _ => pal.muted,
                                        })
                                        .child(Label::new(row.category.protection_badge())),
                                )
                                .when(row.changed, |d| {
                                    d.child(
                                        div()
                                            .text_sm()
                                            .text_color(pal.status_modified)
                                            .child(Label::new("[変更あり]")),
                                    )
                                })
                                .when(row.has_uncommitted_draft, |d| {
                                    d.child(
                                        div()
                                            .text_sm()
                                            .text_color(pal.status_warning)
                                            .child(Label::new("[未反映]")),
                                    )
                                })
                                .when(is_selected, |d| {
                                    d.child(
                                        div()
                                            .text_sm()
                                            .text_color(pal.accent)
                                            .child(Label::new("[選択中]")),
                                    )
                                }),
                        )
                        .into_any_element(),
                );
            }
        }

        let master_list = div()
            .id("skill-slots-scroll")
            .tab_stop(true)
            .track_focus(&self.skill_slots_focus)
            .track_scroll(&self.skill_list_scroll)
            .key_context("SkillSlots")
            .max_h(px(360.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_md()
            .when(slots_focused, |d| d.border_2().border_color(pal.accent))
            .when(!slots_focused, |d| d.border_1().border_color(pal.border))
            .bg(pal.inner_bg)
            .on_action(cx.listener(|this, _: &SelectPrevSkillSlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace
                    && let Some(ix) = this.skill_tab.select_prev_slot(ws.read(cx))
                {
                    this.skill_list_scroll.scroll_to_item(ix);
                    this.sync_skill_detail_inputs(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectNextSkillSlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace
                    && let Some(ix) = this.skill_tab.select_next_slot(ws.read(cx))
                {
                    this.skill_list_scroll.scroll_to_item(ix);
                    this.sync_skill_detail_inputs(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DeleteSelectedSkill, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        let _ = this.skill_tab.delete_selected_skill(w);
                        cx.notify();
                    });
                    this.sync_skill_detail_inputs(window, cx);
                }
                cx.notify();
            }))
            .children(master_rows);

        let left_pane = div()
            .flex_1()
            .min_w(px(300.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().font_bold().child(Label::new(format!(
                        "スキル一覧（登録 {skills_len} / 全 {} 枠）",
                        rows.len()
                    ))))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                self.wrap_test_skill_btn(
                                    "skill-move-up",
                                    Button::new("skill-move-up")
                                        .label("上へ (Alt+Up)")
                                        .disabled(!can_move_up)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                ws.update(cx, |w, cx| {
                                                    let _ =
                                                        this.skill_tab.move_selected_skill_up(w);
                                                    cx.notify();
                                                });
                                                this.sync_skill_detail_inputs(window, cx);
                                            }
                                            cx.notify();
                                        })),
                                ),
                            )
                            .child(
                                self.wrap_test_skill_btn(
                                    "skill-move-down",
                                    Button::new("skill-move-down")
                                        .label("下へ (Alt+Down)")
                                        .disabled(!can_move_down)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                ws.update(cx, |w, cx| {
                                                    let _ =
                                                        this.skill_tab.move_selected_skill_down(w);
                                                    cx.notify();
                                                });
                                                this.sync_skill_detail_inputs(window, cx);
                                            }
                                            cx.notify();
                                        })),
                                ),
                            )
                            .child(
                                self.wrap_test_skill_btn(
                                    "skill-delete",
                                    Button::new("skill-delete")
                                        .label("削除 (Delete)")
                                        .disabled(!can_delete)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                ws.update(cx, |w, cx| {
                                                    let _ = this.skill_tab.delete_selected_skill(w);
                                                    cx.notify();
                                                });
                                                this.sync_skill_detail_inputs(window, cx);
                                            }
                                            cx.notify();
                                        })),
                                ),
                            ),
                    ),
            )
            .child(master_list);

        // --- Right Pane: Detail editor, Pending actions, ID repair consent, Protected 2-step replace ---
        let pending_bar = has_pending.then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(pal.accent)
                .bg(pal.inner_bg)
                .child(div().text_sm().font_bold().child(Label::new(
                    "[仮適用中] 保存前は名前・説明を自由に編集できます",
                )))
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(
                            self.wrap_test_skill_btn(
                                "skill-pending-confirm",
                                Button::new("skill-pending-confirm")
                                    .label("仮適用を確定")
                                    .disabled(composing)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(ws) = &this.workspace {
                                            ws.update(cx, |w, cx| {
                                                let _ = this.skill_tab.confirm_pending_selected(w);
                                                cx.notify();
                                            });
                                            this.sync_skill_detail_inputs(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                        )
                        .child(
                            self.wrap_test_skill_btn(
                                "skill-pending-cancel",
                                Button::new("skill-pending-cancel")
                                    .label("仮適用を取り消す")
                                    .disabled(composing)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(ws) = &this.workspace {
                                            ws.update(cx, |w, cx| {
                                                let _ = this.skill_tab.cancel_pending_selected(w);
                                                cx.notify();
                                            });
                                            this.sync_skill_detail_inputs(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                        ),
                )
        });

        let id_repair_panel = match self.skill_tab.id_repair_consent() {
            IdRepairConsentFlow::Idle => None,
            IdRepairConsentFlow::AwaitingConsent {
                reason,
                draft_name,
                draft_description,
                ..
            } => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_2()
                    .border_color(pal.status_uncertain)
                    .bg(pal.inner_bg)
                    .child(
                        div()
                            .font_bold()
                            .text_color(pal.status_uncertain)
                            .child(Label::new("[要ID修復] ID 修復の確認")),
                    )
                    .child(div().text_sm().child(Label::new(reason.clone())))
                    .child(
                        div().text_sm().child(Label::new(format!(
                            "反映対象の名前: {}",
                            if draft_name.is_empty() {
                                "（空）"
                            } else {
                                draft_name.as_str()
                            }
                        ))),
                    )
                    .child(
                        div().text_sm().child(Label::new(format!(
                            "反映対象の説明: {}",
                            if draft_description.is_empty() {
                                "（なし）"
                            } else {
                                draft_description.as_str()
                            }
                        ))),
                    )
                    .child(div().text_sm().text_color(pal.muted).child(Label::new(
                        "※ 保存後の ID 修復は「元に戻す」で取り消せません（ADR 0003 / AUD-72）。入力内容を変更すると同意は失効します。",
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.wrap_test_skill_btn(
                                "skill-id-repair-confirm",
                                Button::new("skill-id-repair-confirm")
                                    .primary()
                                    .label("ID 修復に同意して反映")
                                    .disabled(composing)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(ws) = &this.workspace {
                                            ws.update(cx, |w, cx| {
                                                let _ = this.skill_tab.confirm_id_repair(w);
                                                cx.notify();
                                            });
                                            this.sync_skill_detail_inputs(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            ))
                            .child(self.wrap_test_skill_btn(
                                "skill-id-repair-cancel",
                                Button::new("skill-id-repair-cancel")
                                    .label("キャンセル")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.skill_tab.cancel_id_repair();
                                        cx.notify();
                                    })),
                            )),
                    ),
            ),
        };

        let advanced_open = self.skill_tab.advanced_replace_open();
        let has_step2 = self.skill_tab.has_active_protected_replace_step2();
        let protected_replace_panel =
            (is_saved_default || has_step2).then(|| {
                let flow = self.skill_tab.protected_replace().clone();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(pal.status_warning)
                    .bg(pal.inner_bg)
                    .child(
                        self.wrap_test_skill_btn(
                            "skill-advanced-toggle",
                            Button::new("skill-advanced-toggle")
                                .label(if advanced_open {
                                    "高度な操作（保護済みデフォルトの置換）を閉じる"
                                } else {
                                    "高度な操作（保護済みデフォルトの置換）を開く"
                                })
                                .disabled(composing)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ws) = &this.workspace {
                                        let _ = this.skill_tab.toggle_advanced_replace(ws.read(cx));
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .when(advanced_open || has_step2, |d| {
                        match flow {
                    ProtectedReplaceFlow::Idle => d.child(self.wrap_test_skill_btn(
                        "skill-replace-start",
                        Button::new("skill-replace-start")
                            .label("オリジナルスキルへ置換…（1 段階目確認へ）")
                            .disabled(composing)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = &this.workspace {
                                    let _ =
                                        this.skill_tab.begin_protected_replace_step1(ws.read(cx));
                                }
                                cx.notify();
                            })),
                    )),
                    ProtectedReplaceFlow::Step1ChooseMode { target } => d
                        .child(
                            div()
                                .font_bold()
                                .text_color(pal.status_warning)
                                .child(Label::new("1 段階目確認: 置換時の初期内容を選択")),
                        )
                        .child(div().text_sm().text_color(pal.muted).child(Label::new(
                            format!(
                                "置換対象: No.{} {} (ID: {})",
                                target.slot_index + 1,
                                target.name.as_deref().unwrap_or("（名前なし）"),
                                target.skill_id.as_deref().unwrap_or("—"),
                            ),
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(self.wrap_test_skill_btn(
                                    "skill-replace-mode-blank",
                                    Button::new("skill-replace-mode-blank")
                                        .label("空欄から作成（2 段階目へ）")
                                        .disabled(composing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace
                                                && let Ok((n, desc)) =
                                                    this.skill_tab.advance_protected_replace_step2(
                                                        ws.read(cx),
                                                        ProtectedReplaceMode::Blank,
                                                    )
                                            {
                                                this.sync_skill_replace_inputs(n, desc, window, cx);
                                            }
                                            cx.notify();
                                        })),
                                ))
                                .child(self.wrap_test_skill_btn(
                                    "skill-replace-mode-inherit",
                                    Button::new("skill-replace-mode-inherit")
                                        .label("名前・説明を引き継ぐ（2 段階目へ）")
                                        .disabled(composing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace
                                                && let Ok((n, desc)) = this
                                                    .skill_tab
                                                    .advance_protected_replace_step2(
                                                    ws.read(cx),
                                                    ProtectedReplaceMode::InheritNameAndDescription,
                                                )
                                            {
                                                this.sync_skill_replace_inputs(n, desc, window, cx);
                                            }
                                            cx.notify();
                                        })),
                                ))
                                .child(self.wrap_test_skill_btn(
                                    "skill-replace-cancel-1",
                                    Button::new("skill-replace-cancel-1")
                                        .label("キャンセル")
                                        .disabled(composing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.skill_tab.cancel_protected_replace();
                                            this.sync_skill_replace_inputs(
                                                String::new(),
                                                String::new(),
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                )),
                        ),
                    ProtectedReplaceFlow::Step2FinalConfirm {
                        target,
                        draft_name,
                        draft_description,
                        confirmation_invalidated,
                        invalidation_reason,
                        ..
                    } => d
                        .child(div().font_bold().text_color(pal.status_uncertain).child(
                            Label::new(
                                "2 段階目（最終確認）: 置換後のオリジナルスキル内容を入力して確定",
                            ),
                        ))
                        .child(div().text_sm().text_color(pal.muted).child(Label::new(
                            format!(
                                "置換対象: No.{} {} (ID: {})",
                                target.slot_index + 1,
                                target.name.as_deref().unwrap_or("（名前なし）"),
                                target.skill_id.as_deref().unwrap_or("—"),
                            ),
                        )))
                        .when(confirmation_invalidated, |d| {
                            d.child(
                                div()
                                    .p_2()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(pal.status_uncertain)
                                    .text_sm()
                                    .text_color(pal.status_uncertain)
                                    .child(Label::new(
                                        invalidation_reason.unwrap_or_else(|| {
                                            "対象スキルが変更されたため 2 段階確認を失効しました。入力内容は保持しています。"
                                                .to_owned()
                                        }),
                                    )),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_sm().child(Label::new("置換後の名前")))
                                .when(!confirmation_invalidated, |d| {
                                    d.child(
                                        Input::new(&self.skill_replace_name_input)
                                            .aria_label("置換後のスキル名"),
                                    )
                                })
                                .when(confirmation_invalidated, |d| {
                                    d.child(
                                        div()
                                            .p_2()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(pal.border)
                                            .bg(pal.card_bg)
                                            .text_sm()
                                            .child(Label::new(if draft_name.is_empty() {
                                                "（空）".to_owned()
                                            } else {
                                                draft_name.clone()
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_sm().child(Label::new("置換後の説明")))
                                .when(!confirmation_invalidated, |d| {
                                    d.child(focus_safe_textarea(
                                        &self.skill_replace_desc_area,
                                        "置換後のスキル説明",
                                    ))
                                })
                                .when(confirmation_invalidated, |d| {
                                    d.child(
                                        div()
                                            .p_2()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(pal.border)
                                            .bg(pal.card_bg)
                                            .text_sm()
                                            .child(Label::new(if draft_description.is_empty() {
                                                "（なし）".to_owned()
                                            } else {
                                                draft_description.clone()
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(self.wrap_test_skill_btn(
                                    "skill-replace-confirm-2",
                                    Button::new("skill-replace-confirm-2")
                                        .primary()
                                        .label("オリジナルへ置換する（最終確定）")
                                        .disabled(composing || confirmation_invalidated)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ws) = &this.workspace {
                                                let n = this
                                                    .skill_replace_name_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                let desc = this
                                                    .skill_replace_desc_area
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                this.skill_tab
                                                    .update_protected_replace_draft(n, desc);
                                                ws.update(cx, |w, cx| {
                                                    let _ = this
                                                        .skill_tab
                                                        .confirm_protected_replace_step2(w);
                                                    cx.notify();
                                                });
                                                this.sync_skill_detail_inputs(window, cx);
                                                if !this
                                                    .skill_tab
                                                    .has_active_protected_replace_step2()
                                                {
                                                    window.focus(&this.skill_slots_focus, cx);
                                                }
                                            }
                                            cx.notify();
                                        })),
                                ))
                                .child(self.wrap_test_skill_btn(
                                    "skill-replace-cancel-2",
                                    Button::new("skill-replace-cancel-2")
                                        .label("キャンセル")
                                        .disabled(composing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.skill_tab.cancel_protected_replace();
                                            this.sync_skill_replace_inputs(
                                                String::new(),
                                                String::new(),
                                                window,
                                                cx,
                                            );
                                            window.focus(&this.skill_slots_focus, cx);
                                            cx.notify();
                                        })),
                                )),
                        ),
                }
                    })
            });

        let (active_replace_top, idle_replace_bottom) = if advanced_open || has_step2 {
            (protected_replace_panel, None)
        } else {
            (None, protected_replace_panel)
        };

        let right_pane = div()
            .flex_1()
            .min_w(px(320.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div().font_bold().child(Label::new(
                            selected_row
                                .as_ref()
                                .map(|r| {
                                    format!(
                                        "詳細編集 — No.{} {} {} (ID: {})",
                                        r.slot_index + 1,
                                        r.category.kind_badge(),
                                        r.category.protection_badge(),
                                        r.id_display
                                    )
                                })
                                .unwrap_or_else(|| "詳細編集（枠未選択）".to_owned()),
                        )),
                    )
                    .child(
                        self.wrap_test_skill_btn(
                            "skill-open-catalog",
                            Button::new("skill-open-catalog")
                                .label("デフォルト検索 (Ctrl+F)")
                                .disabled(!can_open_catalog)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace
                                        && this.skill_tab.open_catalog_dialog(ws.read(cx)).is_ok()
                                    {
                                        let fh = this
                                            .skill_catalog_search_input
                                            .read(cx)
                                            .focus_handle(cx);
                                        window.focus(&fh, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .children(selected_readonly_reason.map(|reason| {
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_warning)
                    .text_sm()
                    .text_color(pal.status_warning)
                    .child(Label::new(reason))
            }))
            .children(pending_bar)
            .children(active_replace_top)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().font_bold().child(Label::new("スキル名")))
                    .when(can_mount_detail, |d| {
                        d.child(Input::new(&self.skill_name_input).aria_label("スキル名"))
                    })
                    .when(!can_mount_detail, |d| {
                        d.child(
                            div()
                                .p_2()
                                .rounded_sm()
                                .border_1()
                                .border_color(pal.border)
                                .bg(pal.inner_bg)
                                .text_sm()
                                .child(Label::new(if !selected_detail_values.0.is_empty() {
                                    selected_detail_values.0.clone()
                                } else {
                                    selected_row
                                        .as_ref()
                                        .map(|r| r.name_display.clone())
                                        .unwrap_or_default()
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_sm().font_bold().child(Label::new("説明")))
                    .when(can_mount_detail, |d| {
                        d.child(focus_safe_textarea(&self.skill_desc_area, "スキル説明"))
                    })
                    .when(!can_mount_detail, |d| {
                        d.child(
                            div()
                                .p_2()
                                .rounded_sm()
                                .border_1()
                                .border_color(pal.border)
                                .bg(pal.inner_bg)
                                .text_sm()
                                .child(Label::new(if !selected_detail_values.1.is_empty() {
                                    selected_detail_values.1.clone()
                                } else {
                                    "（なし）".to_owned()
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.wrap_test_skill_btn(
                            "skill-apply-detail",
                            Button::new("skill-apply-detail")
                                .primary()
                                .label("変更を反映")
                                .disabled(!can_apply_detail)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        ws.update(cx, |w, cx| {
                                            let _ = this.skill_tab.apply_selected_detail(w);
                                            cx.notify();
                                        });
                                        this.sync_skill_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        self.wrap_test_skill_btn(
                            "skill-discard-draft",
                            Button::new("skill-discard-draft")
                                .label("未反映を破棄")
                                .disabled(!can_discard_draft)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        let _ = this
                                            .skill_tab
                                            .discard_selected_uncommitted_draft(ws.read(cx));
                                        this.sync_skill_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .children(id_repair_panel)
            .children(idle_replace_bottom);

        // --- 96-Entry Default Skill Catalog Search Panel (flat direct-child ScrollHandle, AUD-118) ---
        let catalog_panel = self.skill_tab.is_catalog_open().then(|| {
            let type_filter = self.skill_tab.catalog_type_filter();
            let selected_cid = self.skill_tab.selected_catalog_id().map(str::to_owned);
            let filtered: Vec<_> = self
                .skill_tab
                .filtered_catalog_items()
                .into_iter()
                .cloned()
                .collect();

            let mut type_bar = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(div().text_sm().font_bold().child(Label::new("種別:")))
                .child(
                    Button::new("skill-cat-type-all")
                        .label(if type_filter.is_none() {
                            "すべて [適用]"
                        } else {
                            "すべて"
                        })
                        .when(type_filter.is_none(), |b| b.primary())
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = this
                                .skill_tab
                                .clear_catalog_filters_guarded(this.is_any_input_composing(cx));
                            this.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                            cx.notify();
                        })),
                );
            for ty in DEFAULT_SKILL_TYPES {
                let active = type_filter == Some(ty);
                let label = if active {
                    format!("{ty} [適用]")
                } else {
                    ty.to_owned()
                };
                type_bar = type_bar.child(
                    Button::new((ElementId::from("skill-cat-type"), ty))
                        .label(label)
                        .when(active, |b| b.primary())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.skill_tab.toggle_catalog_type_filter(ty);
                            this.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                            cx.notify();
                        })),
                );
            }

            let search_box = div()
                .flex_1()
                .min_w(px(200.))
                .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                    if this.state.active_tab() != TabId::Skills
                        || !this.skill_tab.is_catalog_open()
                        || this.is_any_input_composing(cx)
                    {
                        return;
                    }
                    if let Some(ix) = this.skill_tab.select_next_catalog_item() {
                        this.scroll_skill_catalog_to(ix);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                    if this.state.active_tab() != TabId::Skills
                        || !this.skill_tab.is_catalog_open()
                        || this.is_any_input_composing(cx)
                    {
                        return;
                    }
                    if let Some(ix) = this.skill_tab.select_prev_catalog_item() {
                        this.scroll_skill_catalog_to(ix);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(
                    Input::new(&self.skill_catalog_search_input).aria_label("デフォルトスキル検索"),
                );

            let mut cat_rows: Vec<AnyElement> = Vec::with_capacity(filtered.len().max(1));
            if filtered.is_empty() {
                cat_rows.push(
                    div()
                        .flex_shrink_0()
                        .p_3()
                        .text_sm()
                        .text_color(pal.muted)
                        .child(Label::new("該当するデフォルトスキルがありません（0 件）。"))
                        .into_any_element(),
                );
            } else {
                for rec in &filtered {
                    let id = rec.id.clone();
                    let is_cand = selected_cid.as_deref() == Some(rec.id.as_str());
                    let id_num: u64 = rec.id.parse().unwrap_or(0);
                    cat_rows.push(
                        div()
                            .id(("skill-catalog-item", id_num))
                            .flex_shrink_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .p_2()
                            .rounded_sm()
                            .when(is_cand, |d| d.border_2().border_color(pal.accent))
                            .when(!is_cand, |d| d.border_1().border_color(pal.border))
                            .bg(pal.card_bg)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let _ = this.skill_tab.select_catalog_id(&id);
                                window.focus(&this.skill_catalog_focus, cx);
                                cx.notify();
                            }))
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
                                            .gap_2()
                                            .child(
                                                div()
                                                    .font_bold()
                                                    .child(Label::new(rec.name.clone())),
                                            )
                                            .child(div().text_sm().text_color(pal.muted).child(
                                                Label::new(format!(
                                                    "[{}] [ID:{}]",
                                                    rec.skill_type, rec.id
                                                )),
                                            ))
                                            .when(is_cand, |d| {
                                                d.child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(pal.accent)
                                                        .child(Label::new("[候補]")),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(pal.muted)
                                            .child(Label::new(rec.description.clone())),
                                    ),
                            )
                            .into_any_element(),
                    );
                }
            }

            let catalog_list = div()
                .id("skill-catalog-scroll")
                .tab_stop(true)
                .track_focus(&self.skill_catalog_focus)
                .track_scroll(&self.skill_catalog_scroll)
                .max_h(px(300.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .p_1()
                .rounded_md()
                .when(catalog_focused, |d| d.border_2().border_color(pal.accent))
                .when(!catalog_focused, |d| d.border_1().border_color(pal.border))
                .bg(pal.inner_bg)
                .on_action(cx.listener(|this, _: &SelectPrevSkillCandidate, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ix) = this.skill_tab.select_prev_catalog_item() {
                        this.scroll_skill_catalog_to(ix);
                    }
                    cx.notify();
                }))
                .on_action(cx.listener(|this, _: &SelectNextSkillCandidate, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ix) = this.skill_tab.select_next_catalog_item() {
                        this.scroll_skill_catalog_to(ix);
                    }
                    cx.notify();
                }))
                .on_action(
                    cx.listener(|this, _: &ApplySelectedSkillCandidate, window, cx| {
                        if this.is_any_input_composing(cx)
                            || this.skill_tab.consume_ime_commit_enter_guard()
                        {
                            return;
                        }
                        if let Some(ws) = &this.workspace {
                            ws.update(cx, |w, cx| {
                                let _ = this.skill_tab.apply_selected_catalog_to_slot(w);
                                cx.notify();
                            });
                            this.sync_skill_detail_inputs(window, cx);
                        }
                        if !this.skill_tab.is_catalog_open() {
                            window.focus(&this.skill_slots_focus, cx);
                        }
                        cx.notify();
                    }),
                )
                .children(cat_rows);

            div()
                .id("skill-catalog-panel")
                .key_context("SkillCatalog")
                .on_action(cx.listener(|this, _: &CloseSkillCatalog, window, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    this.skill_tab.close_catalog_dialog();
                    window.focus(&this.skill_slots_focus, cx);
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_lg()
                .border_2()
                .border_color(pal.accent)
                .bg(pal.panel_bg)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(div().font_bold().child(Label::new(format!(
                            "デフォルトスキル検索（内蔵 96 件中 {} 件表示）",
                            filtered.len()
                        ))))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(
                                    self.wrap_test_skill_btn(
                                        "skill-catalog-apply",
                                        Button::new("skill-catalog-apply")
                                            .primary()
                                            .label("仮適用する (Enter)")
                                            .disabled(
                                                composing
                                                    || self
                                                        .skill_tab
                                                        .selected_catalog_id()
                                                        .is_none(),
                                            )
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some(ws) = &this.workspace {
                                                    ws.update(cx, |w, cx| {
                                                        let _ = this
                                                            .skill_tab
                                                            .apply_selected_catalog_to_slot(w);
                                                        cx.notify();
                                                    });
                                                    this.sync_skill_detail_inputs(window, cx);
                                                }
                                                if !this.skill_tab.is_catalog_open() {
                                                    window.focus(&this.skill_slots_focus, cx);
                                                }
                                                cx.notify();
                                            })),
                                    ),
                                )
                                .child(
                                    self.wrap_test_skill_btn(
                                        "skill-catalog-close",
                                        Button::new("skill-catalog-close")
                                            .label("閉じる (Esc)")
                                            .disabled(composing)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.skill_tab.close_catalog_dialog();
                                                window.focus(&this.skill_slots_focus, cx);
                                                cx.notify();
                                            })),
                                    ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(search_box)
                        .child(type_bar)
                        .child(
                            self.wrap_test_skill_btn(
                                "skill-catalog-clear",
                                Button::new("skill-catalog-clear")
                                    .label("絞り込み解除")
                                    .disabled(composing)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let _ = this.skill_tab.clear_catalog_filters_guarded(
                                            this.is_any_input_composing(cx),
                                        );
                                        this.syncing_inputs = true;
                                        this.skill_catalog_search_input
                                            .update(cx, |s, cx| s.set_value("", window, cx));
                                        this.syncing_inputs = false;
                                        this.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                                        cx.notify();
                                    })),
                            ),
                        ),
                )
                .child(catalog_list)
        });

        div()
            .id("tab3-skills-root")
            .flex()
            .flex_col()
            .gap_3()
            .children(section_ro_reason.map(|reason| {
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_warning)
                    .text_color(pal.status_warning)
                    .child(Label::new(format!("[読取専用] {reason}")))
            }))
            .children(feedback.map(|(msg, is_err)| {
                let color = if is_err {
                    pal.status_uncertain
                } else {
                    pal.status_normal
                };
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(color)
                    .text_sm()
                    .text_color(color)
                    .child(Label::new(msg))
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(left_pane)
                    .child(right_pane),
            )
            .children(catalog_panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_keybindings;

    #[::core::prelude::v1::test]
    fn g3c_06_keybindings_focus_contexts_and_copy_consistency() {
        let bindings = shell_keybindings();
        let expected_contexts = [
            ("up", "g1_shell::SelectPrevSkillSlot", "SkillSlots"),
            ("down", "g1_shell::SelectNextSkillSlot", "SkillSlots"),
            ("delete", "g1_shell::DeleteSelectedSkill", "SkillSlots"),
            ("up", "g1_shell::SelectPrevSkillCandidate", "SkillCatalog"),
            ("down", "g1_shell::SelectNextSkillCandidate", "SkillCatalog"),
            (
                "enter",
                "g1_shell::ApplySelectedSkillCandidate",
                "SkillCatalog",
            ),
            ("escape", "g1_shell::CloseSkillCatalog", "SkillCatalog"),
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

        // Tab 3, Tab 5 & Tab 6 connected (Tab 6 connected in R4-G4c).
        assert!(TabId::Skills.is_connected());
        assert_eq!(TabId::Skills.tab_bar_label(), "スキル");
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
    async fn pump_frame(main_win: &AnyWindowHandle, cx: &mut AsyncApp) {
        main_win
            .update(cx, |_, window, _| window.refresh())
            .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(50))
            .await;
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
    fn make_g3c_window_html() -> Vec<u8> {
        use sheet_core::{
            DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, bundled_default_skill_catalog,
        };
        let cat = bundled_default_skill_catalog().unwrap();
        let def1 = cat.get_by_id("1").unwrap();
        let base = sheet_app::Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "g3c-win".to_owned(),
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        let s = String::from_utf8(base).unwrap();
        let skills_json = format!(
            r#"[{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},{{"id":"sk1","name":"独自技A","description":"説明A","type":"","key":""}},{{"id":"","name":"要修復技","description":"空ID","type":"","key":""}}]"#,
            def1.id, def1.name, def1.description, def1.skill_type, def1.key
        );
        let with_json = s.replace("\"skills\": []", &format!("\"skills\": {skills_json}"));
        let ul_start = with_json.find("<ul id=\"skills-value\"").unwrap();
        let ul_open_end = with_json[ul_start..].find('>').unwrap() + ul_start + 1;
        let ul_end = with_json[ul_open_end..].find("</ul>").unwrap() + ul_open_end;
        let lis = format!(
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-skill-id="sk1" data-skill-name="独自技A" data-skill-type="" data-skill-description="説明A">独自技A</li><li data-skill-id="" data-skill-name="要修復技" data-skill-type="" data-skill-description="空ID">要修復技</li><li>&nbsp;</li><li>&nbsp;</li>"#,
            def1.id, def1.name, def1.skill_type, def1.description, def1.name
        );
        let mut out = String::new();
        out.push_str(&with_json[..ul_open_end]);
        out.push_str(&lis);
        out.push_str(&with_json[ul_end..]);
        out.into_bytes()
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn g3c_07_real_window_tab3_gui_event_flow_and_catalog_scroll_bounds() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3C] CI_SKIPPED_REAL_WINDOW: g3c_07 real GPUI window GUI-event/scroll test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::shell::G1ShellState;
        use crate::{bind_shell_keys, build_window_options};
        use sheet_app::{AppSettings, SettingsStore};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g3c07-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(sheet_app::StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "g3c.html".to_owned(),
                        make_g3c_window_html(),
                        window,
                        cx,
                    )
                    .expect("open synthetic sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Alt+3 switches to Tab 3; Ctrl+F opens 96-entry catalog search.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let active_tab = view.read_with(cx, |v, _| v.state.active_tab());
                assert_eq!(active_tab, TabId::Skills);

                let gen_before = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).generation()
                });

                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "ctrl-f", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.skill_tab.is_catalog_open()));

                // 2. Scroll down past viewport (ix=15, ix=95), back up, filter 32, 0-match recovery.
                for _ in 0..16 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let off_15 = view
                    .read_with(cx, |v, _| {
                        assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(15));
                        check_row_visible(&v.skill_catalog_scroll, 15, "cat-ix15")
                    })
                    .expect("row 15 visible");
                assert!(off_15.y < px(0.));

                // True scroll-disable negative control (AUD-124): reset to top, disable follow,
                // then dispatch 15 real `down` keys and confirm visibility check fails.
                view.update(cx, |v, cx| {
                    v.skill_tab.select_catalog_id("1");
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    v.test_disable_skill_catalog_scroll_follow = true;
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let neg_err = view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(15));
                    check_row_visible(&v.skill_catalog_scroll, 15, "neg-disabled-ix15")
                });
                assert!(
                    neg_err.is_err(),
                    "disabled scroll follow must fail visibility check after real key navigation"
                );
                // Re-enable scroll follow, reset to top, dispatch the exact same 15 `down` keys -> passes.
                view.update(cx, |v, cx| {
                    v.test_disable_skill_catalog_scroll_follow = false;
                    v.skill_tab.select_catalog_id("1");
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(15));
                    check_row_visible(&v.skill_catalog_scroll, 15, "reenabled-ix15")
                })
                .expect("re-enabled scroll follow must make row 15 visible");

                // Re-enable and go to end (ix=95).
                for _ in 0..96 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(95));
                    assert_eq!(v.skill_catalog_scroll.children_count(), 96);
                    check_row_visible(&v.skill_catalog_scroll, 95, "cat-ix95")
                        .expect("row 95 visible");
                });

                // Go back to top (ix=0).
                for _ in 0..96 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "up", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(0));
                    check_row_visible(&v.skill_catalog_scroll, 0, "cat-ix0")
                        .expect("row 0 visible");
                });

                // Filter to 32-item type (肉体), scroll to bottom ix=31, verify bounds.
                view.update(cx, |v, cx| {
                    v.skill_tab.toggle_catalog_type_filter("肉体");
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..32 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.filtered_catalog_items().len(), 32);
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(31));
                    assert_eq!(v.skill_catalog_scroll.children_count(), 32);
                    check_row_visible(&v.skill_catalog_scroll, 31, "cat-filter32-ix31")
                        .expect("filtered row 31 visible");
                });

                // 0-match recovery -> clear filter -> scroll back to ix=25.
                view.update(cx, |v, cx| {
                    v.skill_tab.set_catalog_query("存在しないスキルZZZ999");
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.skill_tab.filtered_catalog_items().is_empty()));
                view.update(cx, |v, cx| {
                    v.skill_tab.clear_catalog_filters();
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..26 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(25));
                    check_row_visible(&v.skill_catalog_scroll, 25, "cat-recover-ix25")
                        .expect("recovered row 25 visible");
                });

                // Open/search/scroll did NOT bump SessionGeneration!
                let gen_after_nav = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).generation()
                });
                assert_eq!(gen_after_nav, gen_before);

                // 3. Close catalog via Esc (works even while focus is inside search input).
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view
                            .read(cx)
                            .skill_catalog_search_input
                            .read(cx)
                            .focus_handle(cx);
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "escape", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.skill_tab.is_catalog_open()));

                // Focus master list, navigate to vacant slot 3 via Down, Ctrl+F, Down, Enter.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).skill_slots_focus.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                        send_key_no_simulated_ime(window, "down", cx);
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(3)
                );

                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "ctrl-f", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    4
                );

                // 4. Reorder slot 3 up via Alt+Up, then Undo/Redo via Ctrl+Z / Ctrl+Y.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-up", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(2)
                );
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "ctrl-z", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "ctrl-y", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    4
                );

                // 5. Middle delete -> EmptySlot (no compaction); tail delete -> vacant slot; Undo restores.
                view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().clone();
                    assert!(v.skill_tab.select_slot(1, ws.read(cx)));
                    ws.update(cx, |w, _| {
                        assert!(v.skill_tab.delete_selected_skill(w).is_ok());
                        assert_eq!(w.skills().len(), 4);
                        assert_eq!(w.skills()[1].kind, sheet_core::SkillKind::EmptySlot);
                    });
                    assert!(v.skill_tab.select_slot(3, ws.read(cx)));
                    ws.update(cx, |w, _| {
                        assert!(v.skill_tab.delete_selected_skill(w).is_ok());
                        assert_eq!(w.skills().len(), 3);
                        assert!(w.undo().unwrap());
                        assert_eq!(w.skills().len(), 4);
                    });
                    cx.notify();
                });

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "g3c_07 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn g3c_08_real_window_tab3_ime_protected_replace_and_id_repair() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3C] CI_SKIPPED_REAL_WINDOW: g3c_08 real GPUI window IME/replace/ID-repair test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::shell::G1ShellState;
        use crate::{bind_shell_keys, build_window_options};
        use sheet_app::{AppSettings, SettingsStore};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g3c08-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let orig_path = dir.join("g3c08.html");
        std::fs::write(&orig_path, make_g3c_window_html()).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(sheet_app::StartupDisplayMode::Windowed);
        let save_dir = dir.clone();

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_path(orig_path, window, cx)
                        .expect("open synthetic sheet file");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // Switch to Tab 3, select vacant slot 3, open catalog search, pre-select eligible candidate.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.skill_tab.select_slot(3, ws));
                    assert!(v.skill_tab.open_catalog_dialog(ws).is_ok());
                    assert!(v.skill_tab.select_catalog_id("2"));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                let gen_before = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).generation()
                });

                // Simulate IME composition on catalog search input (pre-selected eligible candidate!).
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.skill_catalog_search_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_catalog_search_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "か", None, window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                // Enter during active composition MUST NOT apply!
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    3
                );
                // Commit IME with candidate still eligible (empty query keeps "2" visible) -> commit Enter MUST NOT apply!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_catalog_search_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .generation()),
                    gen_before
                );
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    3,
                    "IME-commit Enter must NOT simultaneously apply pre-selected candidate"
                );
                // Subsequent intentional Enter applies exactly once!
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    4
                );

                // IME composing in skill name / description blocks slot switch, tab switch, and close without leaking preedit.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.skill_tab.select_slot(1, ws));
                            let fh = v.skill_name_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_name_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "へんかん",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let allowed_close = view.update(cx, |v, cx| {
                            assert!(
                                !v.skill_tab
                                    .select_slot(0, v.workspace.as_ref().unwrap().read(cx))
                            );
                            v.handle_os_close_request(window, cx)
                        });
                        assert!(
                            !allowed_close,
                            "IME composing in skill name must block close"
                        );
                        send_key_no_simulated_ime(window, "alt-1", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::Skills
                );
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(1)
                );
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_name_input.update(cx, |s, cx| {
                                s.unmark_text(window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // Saved Default 2-step replace (cancel Step 1, cancel Step 2, complete Inherit & Blank) + ID repair confirm + AUD-72 notice.
                let save_path = save_dir.join("g3c08_saved.html");
                view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().clone();
                    assert!(v.skill_tab.select_slot(0, ws.read(cx)));
                    assert!(v.skill_tab.toggle_advanced_replace(ws.read(cx)).unwrap());
                    assert!(
                        v.skill_tab
                            .begin_protected_replace_step1(ws.read(cx))
                            .is_ok()
                    );
                    v.skill_tab.cancel_protected_replace();
                    assert_eq!(ws.read(cx).skills()[0].kind, sheet_core::SkillKind::Default);

                    // Step 2 Blank cancel
                    assert!(
                        v.skill_tab
                            .begin_protected_replace_step1(ws.read(cx))
                            .is_ok()
                    );
                    let (nb, db) = v
                        .skill_tab
                        .advance_protected_replace_step2(ws.read(cx), ProtectedReplaceMode::Blank)
                        .unwrap();
                    assert!(nb.is_empty() && db.is_empty());
                    v.skill_tab.cancel_protected_replace();
                    assert_eq!(ws.read(cx).skills()[0].kind, sheet_core::SkillKind::Default);

                    // Step 2 Inherit complete
                    assert!(
                        v.skill_tab
                            .begin_protected_replace_step1(ws.read(cx))
                            .is_ok()
                    );
                    let (ni, di) = v
                        .skill_tab
                        .advance_protected_replace_step2(
                            ws.read(cx),
                            ProtectedReplaceMode::InheritNameAndDescription,
                        )
                        .unwrap();
                    assert!(!ni.is_empty());
                    v.skill_tab
                        .update_protected_replace_draft("置換後デフォルト", di);
                    ws.update(cx, |w, _| {
                        assert!(v.skill_tab.confirm_protected_replace_step2(w).is_ok());
                        assert_eq!(w.skills()[0].kind, sheet_core::SkillKind::Original);
                    });

                    // ID repair consent cancel -> confirm -> save -> AUD-72 Undo refusal guidance
                    assert!(v.skill_tab.select_slot(2, ws.read(cx)));
                    v.skill_tab
                        .update_detail_draft(2, "修復済み", "説明", ws.read(cx));
                    ws.update(cx, |w, _| {
                        assert!(!v.skill_tab.apply_selected_detail(w).unwrap());
                        assert!(matches!(
                            v.skill_tab.id_repair_consent(),
                            IdRepairConsentFlow::AwaitingConsent { slot_index: 2, .. }
                        ));
                        v.skill_tab.cancel_id_repair();
                        assert_eq!(
                            w.skills()[2].kind,
                            sheet_core::SkillKind::OriginalNeedsIdRepair
                        );
                        assert!(!v.skill_tab.apply_selected_detail(w).unwrap());
                        assert!(v.skill_tab.confirm_id_repair(w).is_ok());
                        assert_eq!(w.skills()[2].kind, sheet_core::SkillKind::Original);
                        w.save_as(
                            &save_path,
                            &sheet_app::SaveDestination::New,
                            &sheet_app::WindowsSaveOps,
                        )
                        .expect("save repaired sheet");
                        assert!(w.undo().is_err());
                        let err_msg = w.last_error().expect("AUD-72 notice").message.clone();
                        assert_eq!(err_msg, crate::g2_editor::AUD_72_UNDO_REPAIR_GUIDANCE);
                    });
                    cx.notify();
                });

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "g3c_08 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn click_bounds(window: &mut Window, bounds: Bounds<Pixels>, cx: &mut App) {
        let pos = bounds.center();
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: pos,
                pressed_button: None,
                modifiers: Modifiers::default(),
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: pos,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn aud_123_real_window_ime_inputs_stay_mounted_across_rerender() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3C] CI_SKIPPED_REAL_WINDOW: aud_123 real GPUI window IME-mount test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::shell::G1ShellState;
        use crate::{bind_shell_keys, build_window_options};
        use sheet_app::{AppSettings, SettingsStore};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-aud123-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(sheet_app::StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "aud123.html".to_owned(),
                        make_g3c_window_html(),
                        window,
                        cx,
                    )
                    .expect("open synthetic sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 1. Structurally read-only saved Default slot exposes real name & description.
                let def_vals = view.read_with(cx, |v, cx| {
                    v.skill_tab
                        .detail_values(v.workspace.as_ref().unwrap().read(cx), 0)
                });
                assert!(!def_vals.0.is_empty());
                assert!(!def_vals.1.is_empty());
                assert!(!view.read_with(cx, |v, cx| {
                    v.skill_tab
                        .can_mount_detail_inputs(v.workspace.as_ref().unwrap().read(cx), 0)
                }));

                // 2. Editable Original slot (slot 1): skill_name_input stays mounted, focused,
                // composing, and preserves preedit across re-renders triggered by begin_ime!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.skill_tab.select_slot(1, ws));
                            v.sync_skill_detail_inputs(window, cx);
                            let fh = v.skill_name_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_name_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "へんかんちゅう",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.read_with(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(ws.is_ime_composing(), "workspace IME lock active");
                            assert!(
                                v.skill_tab.can_mount_detail_inputs(ws, 1),
                                "AUD-123: detail inputs MUST remain mounted during IME"
                            );
                            assert!(v.skill_name_input.read(cx).is_composing());
                            assert!(
                                v.skill_name_input
                                    .read(cx)
                                    .value()
                                    .contains("へんかんちゅう")
                            );
                            assert!(
                                v.skill_name_input
                                    .read(cx)
                                    .focus_handle(cx)
                                    .is_focused(window),
                                "skill_name_input MUST retain focus across re-render"
                            );
                        });
                        view.update(cx, |v, cx| {
                            v.skill_name_input
                                .update(cx, |s, cx| s.unmark_text(window, cx));
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 3. Same check for skill_desc_area (Textarea).
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.skill_desc_area.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_desc_area.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "せつめいへんかん",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.read_with(cx, |v, cx| {
                            assert!(v.skill_desc_area.read(cx).is_composing());
                            assert!(
                                v.skill_desc_area
                                    .read(cx)
                                    .value()
                                    .contains("せつめいへんかん")
                            );
                            assert!(
                                v.skill_desc_area
                                    .read(cx)
                                    .focus_handle(cx)
                                    .is_focused(window),
                                "skill_desc_area MUST retain focus across re-render"
                            );
                        });
                        view.update(cx, |v, cx| {
                            v.skill_desc_area
                                .update(cx, |s, cx| s.unmark_text(window, cx));
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 4. Protected replace Step 2 inputs stay mounted during IME.
                view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.skill_tab.select_slot(0, ws));
                    assert!(v.skill_tab.toggle_advanced_replace(ws).unwrap());
                    assert!(v.skill_tab.begin_protected_replace_step1(ws).is_ok());
                    let _ = v
                        .skill_tab
                        .advance_protected_replace_step2(ws, ProtectedReplaceMode::Blank)
                        .unwrap();
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.skill_replace_name_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_replace_name_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "ちかんめい",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.read_with(cx, |v, cx| {
                            assert!(v.skill_replace_name_input.read(cx).is_composing());
                            assert!(
                                v.skill_replace_name_input
                                    .read(cx)
                                    .focus_handle(cx)
                                    .is_focused(window)
                            );
                        });
                        view.update(cx, |v, cx| {
                            v.skill_replace_name_input
                                .update(cx, |s, cx| s.unmark_text(window, cx));
                        });
                    })
                    .unwrap();

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "aud_123 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn aud_124_real_window_gui_event_buttons_and_true_scroll_negative_control() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3C] CI_SKIPPED_REAL_WINDOW: aud_124 real GPUI window GUI-event button/scroll test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::shell::G1ShellState;
        use crate::{bind_shell_keys, build_window_options};
        use sheet_app::{AppSettings, SettingsStore};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-aud124-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(sheet_app::StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "aud124.html".to_owned(),
                        make_g3c_window_html(),
                        window,
                        cx,
                    )
                    .expect("open synthetic sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Alt+3 to Tab 3, focus slots, navigate down to Original slot 1 and verify
                // AUD-120 blocks close/switch/export when ONLY GUI uncommitted state exists.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).skill_slots_focus.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(1)
                );
                // Type uncommitted edit while Session::dirty() == false.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "仮入力X", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            assert!(!v.workspace.as_ref().unwrap().read(cx).dirty());
                            assert!(v.skill_tab.has_gui_uncommitted_changes());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                crate::g2_editor::CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            assert!(v.can_save_or_checkpoint_now(cx).is_err());
                            assert!(
                                v.open_sheet_from_bytes(
                                    "other.html".to_owned(),
                                    make_g3c_window_html(),
                                    window,
                                    cx
                                )
                                .is_err()
                            );
                        });
                    })
                    .unwrap();
                // Discard via real click on `skill-discard-draft`.
                let discard0_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-discard-draft")
                            .copied()
                    })
                    .expect("skill-discard-draft bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, discard0_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert!(!v.skill_tab.has_gui_uncommitted_changes());
                    assert_eq!(
                        v.evaluate_close_request(cx),
                        crate::g2_editor::CloseRequestDecision::AllowClose
                    );
                });

                // Navigate down 2 more times to vacant slot 3.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).skill_slots_focus.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                for _ in 0..2 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(3)
                );

                // 2. Click `skill-open-catalog` via real MouseDown/MouseUp on captured bounds.
                let open_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-open-catalog")
                            .copied()
                    })
                    .expect("skill-open-catalog bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, open_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.skill_tab.is_catalog_open()));

                // 3. True scroll-disable negative control: down 16 keys with follow off -> NOT visible.
                view.update(cx, |v, cx| {
                    v.test_disable_skill_catalog_scroll_follow = true;
                    v.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                for _ in 0..16 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let neg = view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(15));
                    check_row_visible(&v.skill_catalog_scroll, 15, "aud124-neg-ix15")
                });
                assert!(neg.is_err(), "disabled follow must fail visibility check");

                // 4. Re-enable follow, click `skill-catalog-clear`, navigate back to top via 15 `up`
                // keys, then 15 `down` keys -> row 15 MUST be visible.
                view.update(cx, |v, _| {
                    v.test_disable_skill_catalog_scroll_follow = false;
                });
                let clear_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-catalog-clear")
                            .copied()
                    })
                    .expect("skill-catalog-clear bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, clear_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view
                            .read(cx)
                            .skill_catalog_search_input
                            .read(cx)
                            .focus_handle(cx);
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "up", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_catalog_filtered_index()),
                    Some(0)
                );
                for _ in 0..15 {
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key_no_simulated_ime(window, "down", cx)
                        })
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, _| {
                    assert_eq!(v.skill_tab.selected_catalog_filtered_index(), Some(15));
                    check_row_visible(&v.skill_catalog_scroll, 15, "aud124-ok-ix15")
                })
                .expect("re-enabled follow must make row 15 visible");

                // 5. Click `skill-catalog-apply` button to apply pending default skill.
                let apply_cat_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-catalog-apply")
                            .copied()
                    })
                    .expect("skill-catalog-apply bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, apply_cat_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .skills()
                        .len()),
                    4
                );

                // 6. Type uncommitted edit into `skill_name_input`, then click `skill-pending-confirm`
                // WITHOUT clicking `skill-apply-detail` -> AUD-121 commits latest text!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let cur_len = v.skill_name_input.read(cx).value().len();
                            let range = Some(0..cur_len);
                            v.skill_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(range, "クリック確定最新名", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let confirm_pending_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-pending-confirm")
                            .copied()
                    })
                    .expect("skill-pending-confirm bounds captured");
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, confirm_pending_b, cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let s = &v.workspace.as_ref().unwrap().read(cx).skills()[3];
                    assert_eq!(s.name.as_deref(), Some("クリック確定最新名"));
                    assert_eq!(s.kind, sheet_core::SkillKind::Original);
                });

                // 7. Click `skill-move-up` button moves slot 3 -> 2.
                let up_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-move-up")
                            .copied()
                    })
                    .expect("skill-move-up bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, up_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(2)
                );

                // 8. Uncommitted edit blocks close -> discard via `skill-discard-draft` button.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let cur_len = v.skill_name_input.read(cx).value().len();
                            let range = Some(0..cur_len);
                            v.skill_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(range, "破棄前テキスト", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.skill_tab.has_gui_uncommitted_changes()));
                let discard_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-discard-draft")
                            .copied()
                    })
                    .expect("skill-discard-draft bounds captured");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, discard_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.skill_tab.has_gui_uncommitted_changes()));

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "aud_124 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn make_g3c_two_defaults_window_html() -> Vec<u8> {
        use sheet_core::{
            DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, bundled_default_skill_catalog,
        };
        let cat = bundled_default_skill_catalog().unwrap();
        let def_a = cat.get_by_id("1").unwrap();
        let def_b = cat.get_by_id("2").unwrap();
        let base = sheet_app::Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "g3c-two-def".to_owned(),
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        let s = String::from_utf8(base).unwrap();
        let skills_json = format!(
            r#"[{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},{{"id":"sk1","name":"独自技A","description":"説明A","type":"","key":""}},{{"id":"","name":"要修復技","description":"空ID","type":"","key":""}}]"#,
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
        let with_json = s.replace("\"skills\": []", &format!("\"skills\": {skills_json}"));
        let ul_start = with_json.find("<ul id=\"skills-value\"").unwrap();
        let ul_open_end = with_json[ul_start..].find('>').unwrap() + ul_start + 1;
        let ul_end = with_json[ul_open_end..].find("</ul>").unwrap() + ul_open_end;
        let lis = format!(
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li><li data-skill-id="sk1" data-skill-name="独自技A" data-skill-type="" data-skill-description="説明A">独自技A</li><li data-skill-id="" data-skill-name="要修復技" data-skill-type="" data-skill-description="空ID">要修復技</li><li>&nbsp;</li><li>&nbsp;</li>"#,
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
        let mut out = String::new();
        out.push_str(&with_json[..ul_open_end]);
        out.push_str(&lis);
        out.push_str(&with_json[ul_end..]);
        out.into_bytes()
    }

    #[cfg(windows)]
    #[::core::prelude::v1::test]
    fn aud_125_126_real_window_protected_replace_gui_events_and_compare_undo() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3C] CI_SKIPPED_REAL_WINDOW: aud_125_126 real GPUI window protected-replace/CompareWindow test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::shell::G1ShellState;
        use crate::{bind_shell_keys, build_window_options};
        use sheet_app::{AppSettings, SettingsStore};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir =
            std::env::temp_dir().join(format!("saga-seeker-aud125126-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(sheet_app::StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "aud125126.html".to_owned(),
                        make_g3c_two_defaults_window_html(),
                        window,
                        cx,
                    )
                    .expect("open synthetic sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Alt+3 to Tab 3; click `skill-move-down` to swap Default A (1) and Default B (2) -> B at 0, A at 1.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let down_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-move-down")
                            .copied()
                    })
                    .expect("skill-move-down bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, down_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                // Navigate up to slot 0 (Default B).
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).skill_slots_focus.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "up", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert_eq!(v.skill_tab.selected_slot(), Some(0));
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).skills()[0]
                            .id
                            .as_deref(),
                        Some("2")
                    );
                });

                // 2. Real clicks: toggle -> start Step 1 -> Inherit -> Step 2 on Default B.
                let adv_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-advanced-toggle")
                            .copied()
                    })
                    .expect("skill-advanced-toggle bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, adv_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let start_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-start")
                            .copied()
                    })
                    .expect("skill-replace-start bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, start_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let inherit_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-mode-inherit")
                            .copied()
                    })
                    .expect("skill-replace-mode-inherit bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, inherit_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 3. Edit Step 2 replacement name + simulate IME compose & commit (must NOT confirm or lose text).
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let cur_len = v.skill_replace_name_input.read(cx).value().len();
                            let fh = v.skill_replace_name_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.skill_replace_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(Some(0..cur_len), "実窓置換B", window, cx);
                            });
                            v.skill_replace_name_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "へんかん",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert!(v.skill_tab.has_active_protected_replace_step2());
                    assert!(v.skill_replace_name_input.read(cx).is_composing());
                });
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_replace_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "確定", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v
                        .skill_tab
                        .protected_replace_draft()
                        .map(|(n, d)| (n.to_owned(), d.to_owned()))),
                    Some((
                        "実窓置換B確定".to_owned(),
                        view.read_with(cx, |v, _| v
                            .skill_tab
                            .protected_replace_draft()
                            .unwrap()
                            .1
                            .to_owned())
                    ))
                );

                // 4. Competing ops MUST hold while preserving Step 2 draft:
                // (a) slot down key
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).skill_slots_focus.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "down", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.skill_tab.selected_slot()),
                    Some(0)
                );
                // (b) clicking `skill-advanced-toggle`
                let adv2_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-advanced-toggle")
                            .copied()
                    })
                    .expect("skill-advanced-toggle bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, adv2_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.skill_tab.has_active_protected_replace_step2())
                );
                // (c) Ctrl+Z on MainWindow
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "ctrl-z", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).skills()[0]
                            .id
                            .as_deref(),
                        Some("2"),
                        "MainWindow Ctrl+Z MUST be held during Step 2"
                    );
                });
                // (d) Live CompareWindow Ctrl+Z MUST ALSO be held!
                view.update(cx, |v, cx| v.open_compare_window(cx));
                pump_frame(&main_win, cx).await;
                pump_frame(&main_win, cx).await;
                let (cmp_handle, cmp_view) = view
                    .read_with(cx, |v, _| {
                        v.detached_compare
                            .as_ref()
                            .map(|d| (d.handle, d.view.clone()))
                    })
                    .expect("detached compare window opened");
                cmp_handle
                    .update(cx, |_, cmp_win, cx| {
                        let fh = cmp_view
                            .upgrade()
                            .expect("CompareWindow alive")
                            .read(cx)
                            .focus_handle
                            .clone();
                        cmp_win.focus(&fh, cx);
                        send_key_no_simulated_ime(cmp_win, "ctrl-z", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).skills()[0]
                            .id
                            .as_deref(),
                        Some("2"),
                        "CompareWindow Ctrl+Z MUST be held during Step 2"
                    );
                    assert!(v.skill_tab.has_active_protected_replace_step2());
                    assert!(
                        v.open_error.as_deref().is_some_and(|m| m.contains("保留")),
                        "CompareWindow Ctrl+Z must produce a hold error notice"
                    );
                });
                // (e) Tab switch Alt+1 -> Alt+3 preserves Step 2 draft.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-1", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "alt-3", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v
                        .skill_tab
                        .protected_replace_draft()
                        .map(|(n, _)| n.to_owned())),
                    Some("実窓置換B確定".to_owned())
                );
                // (f) close / file-switch / export blocked.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                crate::g2_editor::CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            assert!(v.can_save_or_checkpoint_now(cx).is_err());
                            assert!(
                                v.open_sheet_from_bytes(
                                    "other.html".to_owned(),
                                    make_g3c_two_defaults_window_html(),
                                    window,
                                    cx
                                )
                                .is_err()
                            );
                        });
                    })
                    .unwrap();

                // 5. Explicit cancel -> Ctrl+Z succeeds and restores Default A (id=1) to slot 0!
                let cancel2_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-cancel-2")
                            .copied()
                    })
                    .expect("skill-replace-cancel-2 bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, cancel2_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    !view.read_with(cx, |v, _| v.skill_tab.has_active_protected_replace_step2())
                );
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        send_key_no_simulated_ime(window, "ctrl-z", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).skills()
                        [0]
                    .id
                    .clone()),
                    Some("1".to_owned())
                );

                // 6. Step 1 on A (panel remains open after explicit cancel) -> Ctrl+Y (Redo moves B to slot 0) -> Step 1 invalidated!
                let start3_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-start")
                            .copied()
                    })
                    .expect("skill-replace-start bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, start3_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        send_key_no_simulated_ime(window, "ctrl-y", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).skills()[0]
                            .id
                            .as_deref(),
                        Some("2")
                    );
                    assert!(matches!(
                        v.skill_tab.protected_replace(),
                        ProtectedReplaceFlow::Idle
                    ));
                });

                // 7. Complete valid 2-step Blank replacement on B via real clicks -> B becomes Original (skN), A stays Default.
                let adv4_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-advanced-toggle")
                            .copied()
                    })
                    .expect("skill-advanced-toggle bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, adv4_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let start4_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-start")
                            .copied()
                    })
                    .expect("skill-replace-start bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, start4_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let blank_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-mode-blank")
                            .copied()
                    })
                    .expect("skill-replace-mode-blank bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, blank_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_replace_name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "最終置換B", window, cx);
                            });
                            v.skill_replace_desc_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "最終説明B", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let confirm2_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-replace-confirm-2")
                            .copied()
                    })
                    .expect("skill-replace-confirm-2 bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, confirm2_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let skills = v.workspace.as_ref().unwrap().read(cx).skills();
                    assert_eq!(skills[0].kind, sheet_core::SkillKind::Original);
                    assert_eq!(skills[0].name.as_deref(), Some("最終置換B"));
                    assert_eq!(skills[0].description.as_deref(), Some("最終説明B"));
                    assert!(skills[0].id.as_deref().unwrap().starts_with("sk"));
                    assert_eq!(skills[1].kind, sheet_core::SkillKind::Default);
                    assert_eq!(skills[1].id.as_deref(), Some("1"));
                });

                // 8. AUD-128: Same-UID uncommitted draft on replaced Original B blocks Undo on BOTH
                // MainWindow and live CompareWindow until explicitly discarded via `skill-discard-draft`.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.skill_name_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(
                                    Some(0..len),
                                    "最終置換B未反映",
                                    window,
                                    cx,
                                );
                            });
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.skill_tab.uncommitted_draft(ws, 0).is_some());
                });

                // (a) MainWindow Ctrl+Z MUST be held.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        send_key_no_simulated_ime(window, "ctrl-z", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(ws.skills()[0].kind, sheet_core::SkillKind::Original);
                    assert_eq!(ws.skills()[0].name.as_deref(), Some("最終置換B"));
                    assert!(v.skill_tab.uncommitted_draft(ws, 0).is_some());
                    assert!(v.open_error.is_some());
                });

                // (b) Live CompareWindow Ctrl+Z MUST ALSO be held (verify hold notice is emitted!).
                view.update(cx, |v, _| v.open_error = None);
                cmp_handle
                    .update(cx, |_, cmp_win, cx| {
                        let fh = cmp_view
                            .upgrade()
                            .expect("CompareWindow alive")
                            .read(cx)
                            .focus_handle
                            .clone();
                        cmp_win.focus(&fh, cx);
                        send_key_no_simulated_ime(cmp_win, "ctrl-z", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(ws.skills()[0].kind, sheet_core::SkillKind::Original);
                    assert!(v.skill_tab.uncommitted_draft(ws, 0).is_some());
                    assert!(
                        v.open_error.as_deref().is_some_and(|m| m.contains("保留")),
                        "CompareWindow Ctrl+Z must produce a hold error notice"
                    );
                });

                // (c) Real click on `skill-discard-draft` clears the uncommitted draft.
                let discard_b = view
                    .read_with(cx, |v, _| {
                        v.test_skill_button_bounds
                            .borrow()
                            .get("skill-discard-draft")
                            .copied()
                    })
                    .expect("skill-discard-draft bounds");
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, discard_b, cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.skill_tab.uncommitted_draft(ws, 0).is_none());
                });

                // (d) Live CompareWindow Ctrl+Z now succeeds -> reverts to saved Default B (id=2),
                // and detail_values matches real Session Default B.
                cmp_handle
                    .update(cx, |_, cmp_win, cx| {
                        let fh = cmp_view
                            .upgrade()
                            .expect("CompareWindow alive")
                            .read(cx)
                            .focus_handle
                            .clone();
                        cmp_win.focus(&fh, cx);
                        send_key_no_simulated_ime(cmp_win, "ctrl-z", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(ws.skills()[0].kind, sheet_core::SkillKind::Default);
                    assert_eq!(ws.skills()[0].id.as_deref(), Some("2"));
                    assert_eq!(
                        v.skill_tab.detail_values(ws, 0),
                        (
                            ws.skills()[0].name.clone().unwrap_or_default(),
                            ws.skills()[0].description.clone().unwrap_or_default(),
                        )
                    );
                });

                // (e) Live CompareWindow Ctrl+Y restores Original "最終置換B".
                cmp_handle
                    .update(cx, |_, cmp_win, cx| {
                        send_key_no_simulated_ime(cmp_win, "ctrl-y", cx)
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(ws.skills()[0].kind, sheet_core::SkillKind::Original);
                    assert_eq!(ws.skills()[0].name.as_deref(), Some("最終置換B"));
                });

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "aud_125_126 real-window test did not finish"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
