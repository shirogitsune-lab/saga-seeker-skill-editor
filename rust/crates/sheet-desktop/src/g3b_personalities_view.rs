// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI view rendering and GUI-event tests for R4-G3b Tab 4 (Personality Keywords editor).
//!
//! Extracted from `lib.rs` to keep the main shell module concise (AUD-115 / AUD-116 / AUD-117).

use gpui_kit::base::StyledExt;
#[cfg(test)]
use gpui_kit::component::ElementExt as _;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        input::{Input, MoveDown, MoveUp},
        label::Label,
    },
    *,
};

use crate::g3b_personalities::{
    MAX_PERSONALITY_SLOTS, PERSONALITY_KARMAS, PERSONALITY_SYSTEMS, PersonalityDragPayload,
    PersonalityDropTarget,
};
use crate::shell::TabId;
use crate::theme::ThemePalette;
use crate::{
    AddSelectedPersonalityCandidate, MainWindow, RemoveSelectedPersonalitySlot,
    SelectNextPersonalityCandidate, SelectNextPersonalitySlot, SelectPrevPersonalityCandidate,
    SelectPrevPersonalitySlot,
};

/// Ghost element rendered under the pointer while dragging a Tab 4 personality keyword.
pub(crate) struct PersonalityDragGhost {
    pub(crate) label: SharedString,
    pub(crate) high_contrast: bool,
}

impl Render for PersonalityDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .when(self.high_contrast, |d| {
                d.border_2()
                    .border_color(rgb(0x00d7ff))
                    .bg(rgb(0x000000))
                    .text_color(rgb(0xffffff))
            })
            .when(!self.high_contrast, |d| {
                d.border_1()
                    .border_color(rgb(0x1f6feb))
                    .bg(rgb(0x18212b))
                    .text_color(rgb(0xffffff))
            })
            .text_sm()
            .child(self.label.clone())
    }
}

impl MainWindow {
    pub(crate) fn render_personalities_tab(
        &self,
        pal: ThemePalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .id("tab4-unloaded")
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::Personalities.skeleton_summary()));
        };
        let hc = pal.high_contrast;
        let composing = self.is_any_input_composing(cx);
        let slots_focused = self.personality_slots_focus.is_focused(window);
        let catalog_focused = self.personality_catalog_focus.is_focused(window);
        let w = ws.read(cx);
        let section_editable = w.is_personalities_editable();
        let readonly_reason = w.personalities_readonly_reason();
        let can_edit = section_editable && !composing;
        let current = w.personalities().to_vec();
        let selected_slot = self.personality_tab.selected_slot();
        let selected_catalog_id = self.personality_tab.selected_catalog_id();
        let sys_filter = self.personality_tab.system_filter();
        let karma_filter = self.personality_tab.karma_filter();
        let filtered_items: Vec<_> = self
            .personality_tab
            .filtered_items()
            .into_iter()
            .cloned()
            .collect();
        let feedback = self
            .personality_tab
            .last_feedback()
            .map(|(msg, is_err)| (msg.to_owned(), is_err));

        let can_move_up = can_edit && selected_slot.is_some_and(|s| s > 0 && s < current.len());
        let can_move_down = can_edit && selected_slot.is_some_and(|s| s + 1 < current.len());
        let can_remove = can_edit && selected_slot.is_some_and(|s| s < current.len());
        let can_add_selected = can_edit
            && current.len() < MAX_PERSONALITY_SLOTS
            && selected_catalog_id.is_some_and(|id| {
                filtered_items.iter().any(|k| k.id == id) && !current.iter().any(|k| k.id == id)
            });

        let mut slot_rows = div().flex().flex_col().gap_2();
        for slot_idx in 0..MAX_PERSONALITY_SLOTS {
            let entry = current.get(slot_idx).cloned();
            let is_selected = selected_slot == Some(slot_idx);
            let slot_border = if is_selected { pal.accent } else { pal.border };

            let mut row = div()
                .id(("personality-slot", slot_idx))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .p_2()
                .rounded_md()
                .when(is_selected || hc, |d| d.border_2())
                .when(!is_selected && !hc, |d| d.border_1())
                .border_color(slot_border)
                .bg(pal.inner_bg)
                .can_drop(|value, _, _| value.is::<PersonalityDragPayload>())
                .drag_over::<PersonalityDragPayload>(move |style, _, _, _| {
                    style.border_2().border_color(pal.accent)
                })
                .on_drop(
                    cx.listener(move |this, payload: &PersonalityDragPayload, _, cx| {
                        cx.stop_propagation();
                        if let Some(ws) = &this.workspace {
                            ws.update(cx, |w, cx| {
                                let _ = this.personality_tab.handle_drop(
                                    w,
                                    payload,
                                    PersonalityDropTarget::Slot(slot_idx),
                                );
                                cx.notify();
                            });
                        }
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.personality_tab.select_slot(slot_idx);
                    window.focus(&this.personality_slots_focus, cx);
                    cx.notify();
                }));

            if let Some(kw) = entry {
                let drag_label = SharedString::from(format!("枠 {}: {}", slot_idx + 1, kw.name));
                let payload = PersonalityDragPayload::SelectedSlot {
                    slot_index: slot_idx,
                    id: kw.id,
                    name: kw.name.clone(),
                };
                if can_edit {
                    row = row.on_drag(payload, move |_, _, _, cx| {
                        cx.new(|_| PersonalityDragGhost {
                            label: drag_label.clone(),
                            high_contrast: hc,
                        })
                    });
                }
                row = row
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().font_bold().child(Label::new(format!(
                                "枠 {}: {}",
                                slot_idx + 1,
                                kw.name
                            ))))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(pal.muted)
                                    .child(Label::new(format!(
                                        "[{}] [{}]",
                                        kw.keyword_type, kw.karma
                                    ))),
                            )
                            .when(is_selected, |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(pal.accent)
                                        .child(Label::new("[選択中]")),
                                )
                            }),
                    )
                    .child(
                        Button::new(("personality-slot-remove", slot_idx))
                            .label("削除")
                            .tab_stop(false)
                            .disabled(!can_edit)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = this.personality_tab.remove_slot(w, slot_idx);
                                        cx.notify();
                                    });
                                }
                                cx.notify();
                            })),
                    );
            } else {
                row = row.child(
                    div()
                        .text_sm()
                        .text_color(pal.muted)
                        .child(Label::new(format!(
                            "枠 {}: （空き・ここにドロップ時は連続末尾へ追加）",
                            slot_idx + 1
                        ))),
                );
            }

            slot_rows = slot_rows.child(row);
        }

        #[cfg(test)]
        {
            let slot_bounds = self.test_personality_slot_bounds.clone();
            slot_rows = slot_rows.on_children_prepainted(move |bounds, _, _| {
                *slot_bounds.borrow_mut() = bounds;
            });
        }

        let slots_container = div()
            .id("personality-slots-list")
            .tab_stop(true)
            .track_focus(&self.personality_slots_focus)
            .key_context("PersonalitySlots")
            .p_1()
            .rounded_md()
            .when(slots_focused, |d| d.border_2().border_color(pal.accent))
            .when(!slots_focused, |d| d.border_1().border_color(pal.border))
            .on_action(cx.listener(|this, _: &SelectPrevPersonalitySlot, _, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                let len = this
                    .workspace
                    .as_ref()
                    .map_or(0, |w| w.read(cx).personalities().len());
                this.personality_tab.select_prev_slot(len);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectNextPersonalitySlot, _, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                let len = this
                    .workspace
                    .as_ref()
                    .map_or(0, |w| w.read(cx).personalities().len());
                this.personality_tab.select_next_slot(len);
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &RemoveSelectedPersonalitySlot, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            let _ = this.personality_tab.remove_selected_slot(w);
                            cx.notify();
                        });
                    }
                    cx.notify();
                }),
            )
            .child(slot_rows);

        let mut system_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_sm().font_bold().child(Label::new("系統:")));
        for sys in PERSONALITY_SYSTEMS {
            let active = sys_filter == Some(sys);
            let label = if active {
                format!("{sys} [適用]")
            } else {
                sys.to_owned()
            };
            system_bar = system_bar.child(
                Button::new((ElementId::from("personality-sys"), sys))
                    .label(label)
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.personality_tab.toggle_system_filter(sys);
                        this.personality_catalog_scroll
                            .set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }

        let mut karma_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_sm().font_bold().child(Label::new("カルマ:")));
        for karma in PERSONALITY_KARMAS {
            let active = karma_filter == Some(karma);
            let label = if active {
                format!("{karma} [適用]")
            } else {
                karma.to_owned()
            };
            karma_bar = karma_bar.child(
                Button::new((ElementId::from("personality-karma"), karma))
                    .label(label)
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.personality_tab.toggle_karma_filter(karma);
                        this.personality_catalog_scroll
                            .set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }

        let search_box = div()
            .flex_1()
            .min_w(px(180.))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.state.active_tab() != TabId::Personalities
                    || this.is_any_input_composing(cx)
                {
                    return;
                }
                if let Some(ix) = this.personality_tab.select_next_catalog_item() {
                    #[cfg(test)]
                    let allow_scroll = !this.test_disable_catalog_scroll_follow;
                    #[cfg(not(test))]
                    let allow_scroll = true;
                    if allow_scroll {
                        this.personality_catalog_scroll.scroll_to_item(ix);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.state.active_tab() != TabId::Personalities
                    || this.is_any_input_composing(cx)
                {
                    return;
                }
                if let Some(ix) = this.personality_tab.select_prev_catalog_item() {
                    #[cfg(test)]
                    let allow_scroll = !this.test_disable_catalog_scroll_follow;
                    #[cfg(not(test))]
                    let allow_scroll = true;
                    if allow_scroll {
                        this.personality_catalog_scroll.scroll_to_item(ix);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(Input::new(&self.personality_search_input).aria_label("性格キーワード検索"));

        let mut catalog_rows: Vec<AnyElement> = Vec::with_capacity(filtered_items.len().max(1));
        if filtered_items.is_empty() {
            catalog_rows.push(
                div()
                    .flex_shrink_0()
                    .p_3()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new("該当する性格キーワードがありません（0 件）。"))
                    .into_any_element(),
            );
        } else {
            for kw in &filtered_items {
                let id = kw.id;
                let already_assigned = current.iter().any(|c| c.id == id);
                let is_candidate = selected_catalog_id == Some(id);
                let drag_label = SharedString::from(format!("{} [{}]", kw.name, kw.keyword_type));
                let payload = PersonalityDragPayload::CatalogItem {
                    id,
                    name: kw.name.clone(),
                };
                let mut item_row = div()
                    .id(("personality-catalog-item", u64::try_from(id).unwrap_or(0)))
                    .flex_shrink_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_2()
                    .rounded_sm()
                    .when(is_candidate, |d| d.border_2().border_color(pal.accent))
                    .when(!is_candidate, |d| d.border_1().border_color(pal.border))
                    .bg(pal.card_bg)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let _ = this.personality_tab.select_catalog_id(id);
                        window.focus(&this.personality_catalog_focus, cx);
                        cx.notify();
                    }));
                if can_edit {
                    item_row = item_row.on_drag(payload, move |_, _, _, cx| {
                        cx.new(|_| PersonalityDragGhost {
                            label: drag_label.clone(),
                            high_contrast: hc,
                        })
                    });
                }
                item_row = item_row
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().font_bold().child(Label::new(kw.name.clone())))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(pal.muted)
                                    .child(Label::new(format!(
                                        "[{}] [{}]",
                                        kw.keyword_type, kw.karma
                                    ))),
                            )
                            .when(already_assigned, |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(pal.status_normal)
                                        .child(Label::new("[選択済み]")),
                                )
                            })
                            .when(is_candidate, |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(pal.accent)
                                        .child(Label::new("[候補]")),
                                )
                            }),
                    )
                    .child(
                        Button::new(("personality-catalog-add", u64::try_from(id).unwrap_or(0)))
                            .label("追加")
                            .tab_stop(false)
                            .disabled(
                                !can_edit
                                    || already_assigned
                                    || current.len() >= MAX_PERSONALITY_SLOTS,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = this.personality_tab.add_keyword_by_id(w, id);
                                        cx.notify();
                                    });
                                }
                                cx.notify();
                            })),
                    );
                catalog_rows.push(item_row.into_any_element());
            }
        }

        let catalog_list = div()
            .id("personality-catalog-scroll")
            .tab_stop(true)
            .track_focus(&self.personality_catalog_focus)
            .track_scroll(&self.personality_catalog_scroll)
            .key_context("PersonalityCatalog")
            .max_h(px(320.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_md()
            .when(catalog_focused, |d| d.border_2().border_color(pal.accent))
            .when(!catalog_focused, |d| d.border_1().border_color(pal.border))
            .bg(pal.inner_bg)
            .on_action(
                cx.listener(|this, _: &SelectPrevPersonalityCandidate, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ix) = this.personality_tab.select_prev_catalog_item() {
                        #[cfg(test)]
                        let allow_scroll = !this.test_disable_catalog_scroll_follow;
                        #[cfg(not(test))]
                        let allow_scroll = true;
                        if allow_scroll {
                            this.personality_catalog_scroll.scroll_to_item(ix);
                        }
                    }
                    cx.notify();
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectNextPersonalityCandidate, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ix) = this.personality_tab.select_next_catalog_item() {
                        #[cfg(test)]
                        let allow_scroll = !this.test_disable_catalog_scroll_follow;
                        #[cfg(not(test))]
                        let allow_scroll = true;
                        if allow_scroll {
                            this.personality_catalog_scroll.scroll_to_item(ix);
                        }
                    }
                    cx.notify();
                }),
            )
            .on_action(
                cx.listener(|this, _: &AddSelectedPersonalityCandidate, _, cx| {
                    if this.is_any_input_composing(cx) {
                        return;
                    }
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            let _ = this.personality_tab.add_selected_catalog_keyword(w);
                            cx.notify();
                        });
                    }
                    cx.notify();
                }),
            )
            .children(catalog_rows);

        #[cfg_attr(not(test), allow(unused_mut))]
        let mut root = div()
            .id("tab4-personalities-root")
            .flex()
            .flex_col()
            .gap_3()
            .on_drop(
                cx.listener(|this, payload: &PersonalityDragPayload, _, cx| {
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            let _ = this.personality_tab.handle_drop(
                                w,
                                payload,
                                PersonalityDropTarget::OutsideSlots,
                            );
                            cx.notify();
                        });
                    }
                    cx.notify();
                }),
            );

        #[cfg(test)]
        {
            let root_bounds = self.test_personality_root_bounds.clone();
            root = root.on_prepaint(move |bounds, _, _| {
                *root_bounds.borrow_mut() = Some(bounds);
            });
        }

        root.when_some(readonly_reason, |d, reason| {
            d.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_warning)
                    .text_color(pal.status_warning)
                    .child(Label::new(format!("[読取専用] {reason}"))),
            )
        })
        .when(composing, |d| {
            d.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_warning)
                    .text_color(pal.status_warning)
                    .child(Label::new(
                        "[IME 変換中] 変換を確定または取り消すまで追加・削除・並べ替え・絞り込み解除は抑止されます。",
                    )),
            )
        })
        .when_some(feedback, |d, (msg, is_err)| {
            let color = if is_err {
                pal.status_uncertain
            } else {
                pal.status_normal
            };
            let badge = if is_err { "[拒否]" } else { "[更新]" };
            d.child(
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(color)
                    .text_color(color)
                    .child(Label::new(format!("{badge} {msg}"))),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(300.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.panel_bg)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(div().font_bold().child(Label::new(format!(
                                    "選択済み性格キーワード（{}/{MAX_PERSONALITY_SLOTS} 枠）",
                                    current.len()
                                ))))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1()
                                        .child(
                                            Button::new("personality-move-up")
                                                .label("上へ (Alt+Up)")
                                                .disabled(!can_move_up)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        ws.update(cx, |w, cx| {
                                                            let _ = this
                                                                .personality_tab
                                                                .move_selected_up(w);
                                                            cx.notify();
                                                        });
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("personality-move-down")
                                                .label("下へ (Alt+Down)")
                                                .disabled(!can_move_down)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        ws.update(cx, |w, cx| {
                                                            let _ = this
                                                                .personality_tab
                                                                .move_selected_down(w);
                                                            cx.notify();
                                                        });
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("personality-remove-selected")
                                                .label("選択枠を削除 (Delete)")
                                                .disabled(!can_remove)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Some(ws) = &this.workspace {
                                                        ws.update(cx, |w, cx| {
                                                            let _ = this
                                                                .personality_tab
                                                                .remove_selected_slot(w);
                                                            cx.notify();
                                                        });
                                                    }
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .when(slots_focused, |d| {
                            d.child(
                                div()
                                    .text_sm()
                                    .text_color(pal.accent)
                                    .child(Label::new(
                                        "[フォーカス中・↑↓で枠選択 / Alt+↑↓で並替 / Deleteで削除]",
                                    )),
                            )
                        })
                        .child(slots_container)
                        .child(
                            div()
                                .text_sm()
                                .text_color(pal.muted)
                                .child(Label::new(
                                    "先頭から連続格納されます。登録済み枠へのドロップは指定位置へ挿入、後方空き枠へのドロップは連続末尾へ追加します（スキル区画の明示的空き枠とは別仕様）。中間枠削除時は後続枠を自動で詰めます。",
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(340.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.panel_bg)
                        .child(
                            div()
                                .font_bold()
                                .child(Label::new("内蔵カタログ（150 件・自由入力不可）")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(search_box)
                                .child(
                                    Button::new("personality-clear-filters")
                                        .label("絞り込み解除")
                                        .disabled(composing)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if this
                                                .personality_tab
                                                .clear_filters_guarded(
                                                    this.is_any_input_composing(cx),
                                                )
                                                .is_ok()
                                            {
                                                this.syncing_inputs = true;
                                                this.personality_search_input.update(
                                                    cx,
                                                    |s, cx| s.set_value("", window, cx),
                                                );
                                                this.syncing_inputs = false;
                                                this.personality_catalog_scroll
                                                    .set_offset(point(px(0.), px(0.)));
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("personality-add-selected")
                                        .label("選択中を追加 (Enter)")
                                        .disabled(!can_add_selected)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ws) = &this.workspace {
                                                ws.update(cx, |w, cx| {
                                                    let _ = this
                                                        .personality_tab
                                                        .add_selected_catalog_keyword(w);
                                                    cx.notify();
                                                });
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(system_bar)
                        .child(karma_bar)
                        .child(
                            div()
                                .text_sm()
                                .text_color(pal.muted)
                                .child(Label::new(format!(
                                    "該当: {} / 150 件（Ctrl+F で検索・↑↓で候補選択・Enter で追加。検索・絞り込みは編集履歴を作りません）",
                                    filtered_items.len()
                                ))),
                        )
                        .when(catalog_focused, |d| {
                            d.child(
                                div()
                                    .text_sm()
                                    .text_color(pal.accent)
                                    .child(Label::new(
                                        "[フォーカス中・↑↓で候補選択 / Enterで追加]",
                                    )),
                            )
                        })
                        .child(catalog_list),
                ),
        )
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::g2_editor::{ProfileCompareMode, SheetWorkspace};
    use crate::g3b_personalities::format_personality_summary;
    use crate::shell::G1ShellState;
    use crate::{
        MainWindow, StartupDisplayMode, bind_shell_keys, build_window_options, shell_keybindings,
    };
    use sheet_app::{
        LegacyRegistryReader, ProcessSaveGate, Session, SettingsStore, WindowsSaveOps,
    };
    use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    struct EmptyLegacyReader;
    impl LegacyRegistryReader for EmptyLegacyReader {
        fn read_string(&self, _section: &str, _key: &str) -> Result<Option<String>, String> {
            Ok(BTreeMap::<(&'static str, &'static str), String>::new()
                .get(&("", ""))
                .cloned())
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-aud116-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn send_key(window: &mut Window, key: &'static str, cx: &mut App) {
        let ks = Keystroke::parse(key).expect("parse keystroke");
        window.dispatch_keystroke(ks.clone(), cx);
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
    }

    #[::core::prelude::v1::test]
    fn aud_115_keybindings_and_focus_contexts() {
        let bindings = shell_keybindings();
        let expected = [
            ("ctrl-tab", "g1_shell::NextTab", "G1Shell"),
            ("ctrl-shift-tab", "g1_shell::PrevTab", "G1Shell"),
            ("ctrl-,", "g1_shell::ToggleSettings", "G1Shell"),
            ("ctrl-shift-p", "g1_shell::ToggleProfileCompare", "G1Shell"),
            ("ctrl-f", "g1_shell::FocusPersonalitySearch", "G1Shell"),
            ("ctrl-z", "g1_shell::UndoEdit", "G1Shell"),
            ("ctrl-y", "g1_shell::RedoEdit", "G1Shell"),
            ("alt-up", "g1_shell::MovePersonalityUp", "G1Shell"),
            ("alt-down", "g1_shell::MovePersonalityDown", "G1Shell"),
            ("alt-f4", "g1_shell::CloseWindow", "G1Shell"),
            ("alt-1", "g1_shell::Tab1", "G1Shell"),
            ("alt-2", "g1_shell::Tab2", "G1Shell"),
            ("alt-3", "g1_shell::Tab3", "G1Shell"),
            ("alt-4", "g1_shell::Tab4", "G1Shell"),
            ("alt-5", "g1_shell::Tab5", "G1Shell"),
            ("alt-6", "g1_shell::Tab6", "G1Shell"),
            (
                "up",
                "g1_shell::SelectPrevPersonalitySlot",
                "PersonalitySlots",
            ),
            (
                "down",
                "g1_shell::SelectNextPersonalitySlot",
                "PersonalitySlots",
            ),
            (
                "delete",
                "g1_shell::RemoveSelectedPersonalitySlot",
                "PersonalitySlots",
            ),
            (
                "up",
                "g1_shell::SelectPrevPersonalityCandidate",
                "PersonalityCatalog",
            ),
            (
                "down",
                "g1_shell::SelectNextPersonalityCandidate",
                "PersonalityCatalog",
            ),
            (
                "enter",
                "g1_shell::AddSelectedPersonalityCandidate",
                "PersonalityCatalog",
            ),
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
            ("up", "g1_shell::SelectPrevMemorySlot", "MemoryList"),
            ("down", "g1_shell::SelectNextMemorySlot", "MemoryList"),
            ("delete", "g1_shell::DeleteSelectedMemory", "MemoryList"),
            ("escape", "g1_shell::DismissMemoryConfirm", "MemoryList"),
            ("up", "g1_shell::SelectPrevMemoryTag", "MemoryTags"),
            ("down", "g1_shell::SelectNextMemoryTag", "MemoryTags"),
            ("delete", "g1_shell::DeleteSelectedMemoryTag", "MemoryTags"),
            ("escape", "g1_shell::DismissMemoryTagConfirm", "MemoryTags"),
            ("up", "g1_shell::SelectPrevVoiceCandidate", "VoiceCatalog"),
            ("down", "g1_shell::SelectNextVoiceCandidate", "VoiceCatalog"),
            (
                "enter",
                "g1_shell::ConfirmSelectedVoiceCandidate",
                "VoiceCatalog",
            ),
            (
                "escape",
                "g1_shell::CloseVoiceSearchOverlay",
                "VoiceCatalog",
            ),
            ("up", "g1_shell::SelectPrevSubIconSlot", "SubIconsList"),
            ("down", "g1_shell::SelectNextSubIconSlot", "SubIconsList"),
            ("delete", "g1_shell::DeleteSelectedSubIcon", "SubIconsList"),
            ("escape", "g1_shell::DismissSubIconConfirm", "SubIconsList"),
        ];
        assert_eq!(bindings.len(), expected.len());
        for (binding, (key, action, ctx_name)) in bindings.iter().zip(expected.iter()) {
            let parsed = Keystroke::parse(key).expect("parse keystroke");
            assert_eq!(binding.keystrokes().len(), 1);
            assert_eq!(binding.keystrokes()[0].inner(), &parsed);
            assert_eq!(binding.action().name(), *action);
            let ctx = binding
                .predicate()
                .map(|p| p.to_string())
                .unwrap_or_default();
            assert!(
                ctx.contains(ctx_name),
                "expected context {ctx_name} in {ctx} for {key} -> {action}"
            );
        }
    }

    #[::core::prelude::v1::test]
    fn aud_116_real_window_gui_event_flow_and_negative_cases() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[AUD-116] CI_SKIPPED_REAL_WINDOW: real GPUI window GUI-event test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = temp_dir("real-events");
        let store = SettingsStore::new(dir.join("settings-v3.ini"));
        let state = G1ShellState::load(&store, &EmptyLegacyReader, false);
        let sheet_path = dir.join("aud116_sheet.html");
        let ro_path = dir.join("aud116_ro.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud116".to_owned(),
                exported_at: "2026-12-30T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        let ro_html = String::from_utf8(html.clone())
            .unwrap()
            .replace(
                "\"formatVersion\": \"1.0.0\"",
                "\"formatVersion\": \"99.0.0\"",
            )
            .into_bytes();
        fs::write(&sheet_path, &html).unwrap();
        fs::write(&ro_path, &ro_html).unwrap();

        let completed = std::rc::Rc::new(std::cell::Cell::new(false));
        let completed_ref = completed.clone();
        let options = build_window_options(StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let ws_entity = cx.new(|_| {
                SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                    .expect("open synthetic sheet")
            });
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MainWindow::with_state(state, store, None, Some(ws_entity), window, cx))
            });
            cx.spawn(async move |cx| {
                let (main_win, main_view) = opened.await.expect("open MainWindow");
                let catalog_all: Vec<_> = main_view
                    .read_with(cx, |m, _| m.personality_tab.catalog().all().to_vec());
                let kw0 = catalog_all[0].clone();
                let kw1 = catalog_all[1].clone();

                // Step 1-2: Real Alt+4 switches to Tab 4; Step 3: Ctrl+F focuses search input.
                main_win
                    .update(cx, |_, window, cx| {
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "alt-4", cx);
                        assert_eq!(main_view.read(cx).state.active_tab(), TabId::Personalities);
                        send_key(window, "ctrl-f", cx);
                        assert!(
                            main_view
                                .read(cx)
                                .personality_search_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window),
                            "Ctrl+F must focus search input"
                        );
                    })
                    .unwrap();

                // Negative: no selection + Enter / Delete / Alt+Up leaves state unchanged.
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let gen0 = ws.read(cx).generation();
                        send_key(window, "enter", cx);
                        send_key(window, "alt-up", cx);
                        let slots_fh = main_view.read(cx).personality_slots_focus.clone();
                        window.focus(&slots_fh, cx);
                        send_key(window, "delete", cx);
                        assert_eq!(ws.read(cx).personalities().len(), 0);
                        assert_eq!(ws.read(cx).generation(), gen0);
                    })
                    .unwrap();

                // Negative: IME composing Enter, Down/Up, and guarded clear_filters do not add/leak/clear.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-f", cx);
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "へんかん", None, window, cx);
                        });
                        assert!(search.read(cx).is_composing());
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let gen0 = ws.read(cx).generation();
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                        assert_eq!(main_view.read(cx).personality_tab.selected_catalog_id(), None);
                        assert_eq!(ws.read(cx).personalities().len(), 0);
                        assert_eq!(ws.read(cx).generation(), gen0);
                        assert!(
                            main_view
                                .update(cx, |m, cx| {
                                    let composing = m.is_any_input_composing(cx);
                                    m.personality_tab.clear_filters_guarded(composing)
                                })
                                .is_err()
                        );
                        // Commit IME text matching kw0 -> immediate Enter must be suppressed once!
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw0.name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        send_key(window, "enter", cx);
                        assert_eq!(
                            ws.read(cx).personalities().len(),
                            0,
                            "AUD-115: IME-confirm Enter must NOT simultaneously add a keyword"
                        );
                    })
                    .unwrap();

                // Step 4-6: Search query -> Down selects candidate -> Enter adds EXACTLY 1 keyword.
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let gen_before_nav = ws.read(cx).generation();
                        send_key(window, "down", cx);
                        assert_eq!(
                            main_view.read(cx).personality_tab.selected_catalog_id(),
                            Some(kw0.id)
                        );
                        assert_eq!(ws.read(cx).generation(), gen_before_nav);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw0.id]
                        );
                        // Negative: duplicate Enter rejected.
                        let gen_dup = ws.read(cx).generation();
                        send_key(window, "enter", cx);
                        assert_eq!(gen_dup, ws.read(cx).generation());
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(ws.read(cx).personalities().len(), 1);
                    })
                    .unwrap();

                // Negative: 0-match query & query hiding prior candidate cannot add via Enter.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, "___NO_MATCH___", window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(main_view.read(cx).personality_tab.filtered_items().is_empty());
                        assert_eq!(main_view.read(cx).personality_tab.selected_catalog_id(), None);
                        send_key(window, "enter", cx);
                        assert_eq!(ws.read(cx).personalities().len(), 1);
                    })
                    .unwrap();

                // Step 7: Clear query, scroll through 150-item list via Down × 15, test keyboard filter toggle, then add kw1 via keyboard.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                        });
                        main_view.update(cx, |m, _| m.personality_tab.set_query(""));
                        send_key(window, "ctrl-f", cx);
                        for _ in 0..16 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(15),
                            "Down x16 from unset must select row 15 (scroll_to_item active)"
                        );
                    })
                    .unwrap();
                // Keyboard Tab traversal -> system filter button toggle -> clears hidden candidate -> toggle off restores all 150.
                main_win
                    .update(cx, |_, window, cx| {
                        let row15_sys = main_view.read(cx).personality_tab.filtered_items()[15]
                            .keyword_type
                            .clone();
                        let target_sys_ix = PERSONALITY_SYSTEMS
                            .iter()
                            .position(|&s| s != row15_sys)
                            .expect("different system exists");
                        let target_sys = PERSONALITY_SYSTEMS[target_sys_ix];
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let gen_before_filter = ws.read(cx).generation();
                        let len_before_filter = ws.read(cx).personalities().len();
                        send_key(window, "ctrl-f", cx);
                        // Tab order after search input: clear-filters (enabled), add-selected (enabled), system buttons[0..]
                        window.focus_next(cx); // clear-filters
                        window.focus_next(cx); // add-selected
                        for _ in 0..=target_sys_ix {
                            window.focus_next(cx);
                        }
                        send_key(window, "space", cx);
                        assert_eq!(
                            main_view.read(cx).personality_tab.system_filter(),
                            Some(target_sys),
                            "Tab + Space must toggle system filter button via keyboard"
                        );
                        assert_eq!(
                            main_view.read(cx).personality_tab.selected_catalog_id(),
                            None,
                            "hiding previously selected candidate via filter must clear selection"
                        );
                        assert!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .filtered_items()
                                .iter()
                                .all(|k| k.keyword_type == target_sys)
                        );
                        // Enter while filter button is focused toggles it back off; no accidental add.
                        send_key(window, "enter", cx);
                        assert_eq!(main_view.read(cx).personality_tab.system_filter(), None);
                        assert_eq!(
                            main_view.read(cx).personality_tab.filtered_items().len(),
                            150
                        );
                        assert_eq!(ws.read(cx).personalities().len(), len_before_filter);
                        assert_eq!(ws.read(cx).generation(), gen_before_filter);
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw1.name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                        let _ = ws;
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw0.id, kw1.id]
                        );
                    })
                    .unwrap();

                // Step 8-9: Focus PersonalitySlots -> Up/Down keyboard selection -> Alt+Up / Alt+Down reorder + boundary rejections.
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let slots_fh = main_view.read(cx).personality_slots_focus.clone();
                        window.focus(&slots_fh, cx);
                        send_key(window, "up", cx);
                        assert_eq!(main_view.read(cx).personality_tab.selected_slot(), Some(0));
                        // Boundary: Alt+Up at slot 0 rejected.
                        let gen_b = ws.read(cx).generation();
                        send_key(window, "alt-up", cx);
                        assert_eq!(ws.read(cx).generation(), gen_b);

                        send_key(window, "down", cx);
                        assert_eq!(main_view.read(cx).personality_tab.selected_slot(), Some(1));
                        // Boundary: Alt+Down at tail slot rejected.
                        send_key(window, "alt-down", cx);
                        assert_eq!(ws.read(cx).generation(), gen_b);

                        // Real Alt+Up swaps [kw0, kw1] -> [kw1, kw0].
                        send_key(window, "alt-up", cx);
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw1.id, kw0.id]
                        );
                        // Real Alt+Down restores [kw0, kw1].
                        send_key(window, "alt-down", cx);
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw0.id, kw1.id]
                        );
                    })
                    .unwrap();

                // Step 10-11: Real Delete removes slot 1 -> Undo restores len=2 -> Redo returns len=1.
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        send_key(window, "delete", cx);
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw0.id]
                        );
                        send_key(window, "ctrl-z", cx);
                        assert_eq!(ws.read(cx).personalities().len(), 2);
                        send_key(window, "ctrl-y", cx);
                        assert_eq!(ws.read(cx).personalities().len(), 1);
                    })
                    .unwrap();

                // Negative: fill to 6 via keyboard events, then verify 7th Enter is rejected.
                for extra in catalog_all.iter().skip(2).take(5) {
                    main_win
                        .update(cx, |_, window, cx| {
                            let search = main_view.read(cx).personality_search_input.clone();
                            search.update(cx, |s, cx| {
                                s.set_value("", window, cx);
                                s.replace_text_in_range(None, &extra.name, window, cx);
                            });
                            send_key(window, "ctrl-f", cx);
                        })
                        .unwrap();
                    main_win
                        .update(cx, |_, window, cx| {
                            send_key(window, "down", cx);
                            send_key(window, "enter", cx);
                        })
                        .unwrap();
                }
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(ws.read(cx).personalities().len(), 6);
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_text_in_range(None, &catalog_all[7].name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        let gen_full = ws.read(cx).generation();
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                        assert_eq!(ws.read(cx).generation(), gen_full);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(ws.read(cx).personalities().len(), 6);
                    })
                    .unwrap();

                // Step 12: Tab 1 inline compare + detached CompareWindow live sync without generation bump.
                let gen_before_cmp = main_view.read_with(cx, |m, cx| {
                    m.workspace.as_ref().unwrap().read(cx).generation()
                });
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        send_key(window, "alt-1", cx);
                        assert_eq!(main_view.read(cx).state.active_tab(), TabId::BasicInfo);
                        send_key(window, "ctrl-shift-p", cx);
                        assert_eq!(
                            ws.read(cx).compare_mode(),
                            ProfileCompareMode::InlineThreePane
                        );
                        send_key(window, "ctrl-shift-p", cx);
                        main_view.update(cx, |m, cx| m.open_compare_window(cx));
                        assert_eq!(ws.read(cx).generation(), gen_before_cmp);
                    })
                    .unwrap();
                for _ in 0..20 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(15))
                        .await;
                    if main_view.read_with(cx, |m, _| m.detached_compare.is_some()) {
                        break;
                    }
                }
                let (ws_entity, cmp_handle, cmp_view) = main_view.read_with(cx, |m, _| {
                    let entry = m.detached_compare.as_ref().expect("CompareWindow opened");
                    (
                        m.workspace.clone().unwrap(),
                        entry.handle,
                        entry.view.clone(),
                    )
                });
                assert_eq!(
                    ws_entity.read_with(cx, |w, _| w.generation()),
                    gen_before_cmp,
                    "opening CompareWindow must not bump SessionGeneration"
                );
                assert!(
                    ws_entity
                        .read_with(cx, |w, _| format_personality_summary(w.personalities()))
                        .contains("6/6 件")
                );
                // Live Ctrl+Z / Ctrl+Y dispatched on open CompareWindow updates shared personality summary.
                cmp_handle
                    .update(cx, |_, window, cx| {
                        let fh = cmp_view
                            .upgrade()
                            .expect("CompareWindow alive")
                            .read(cx)
                            .focus_handle
                            .clone();
                        window.focus(&fh, cx);
                        send_key(window, "ctrl-z", cx);
                    })
                    .unwrap();
                assert!(
                    ws_entity
                        .read_with(cx, |w, _| format_personality_summary(w.personalities()))
                        .contains("5/6 件"),
                    "CompareWindow Ctrl+Z must update shared personality summary to 5/6"
                );
                cmp_handle
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-y", cx);
                    })
                    .unwrap();
                assert!(
                    ws_entity
                        .read_with(cx, |w, _| format_personality_summary(w.personalities()))
                        .contains("6/6 件"),
                    "CompareWindow Ctrl+Y must restore shared personality summary to 6/6"
                );
                let gen_after_redo = ws_entity.read_with(cx, |w, _| w.generation());
                // Verify Tab / Shift+Tab traversal works without panic on Tab 4.
                main_win
                    .update(cx, |_, window, cx| {
                        main_view.update(cx, |m, cx| m.close_detached_compare_window(cx));
                        assert_eq!(
                            ws_entity.read(cx).generation(),
                            gen_after_redo,
                            "closing CompareWindow must not bump SessionGeneration"
                        );
                        send_key(window, "alt-4", cx);
                        send_key(window, "ctrl-f", cx);
                        let before = window.focused(cx);
                        window.focus_next(cx);
                        let after_next = window.focused(cx);
                        window.focus_prev(cx);
                        let after_prev = window.focused(cx);
                        assert_ne!(before, after_next);
                        assert_eq!(before, after_prev);
                    })
                    .unwrap();

                // Read-only sheet negative check via GUI events.
                main_win
                    .update(cx, |_, window, cx| {
                        let ro_ws = cx.new(|_| {
                            SheetWorkspace::open_file(
                                &ro_path,
                                ProcessSaveGate::new(),
                                &WindowsSaveOps,
                            )
                            .expect("open readonly sheet")
                        });
                        main_view.update(cx, |m, cx| m.attach_workspace(ro_ws.clone(), window, cx));
                        send_key(window, "alt-4", cx);
                        send_key(window, "ctrl-f", cx);
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_text_in_range(None, &kw0.name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                        send_key(window, "alt-up", cx);
                        let slots_fh = main_view.read(cx).personality_slots_focus.clone();
                        window.focus(&slots_fh, cx);
                        send_key(window, "delete", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let ro_ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(!ro_ws.read(cx).dirty());
                        assert_eq!(ro_ws.read(cx).personalities().len(), 0);
                    })
                    .unwrap();

                // Log whether real GPUI drag bounds were populated (model DnD vs real pointer DnD transparency).
                let bounds_info = main_view.read_with(cx, |m, _| {
                    (
                        m.test_personality_slot_bounds.borrow().len(),
                        m.personality_catalog_scroll.children_count(),
                        m.test_personality_root_bounds.borrow().is_some(),
                    )
                });
                println!(
                    "[AUD-116] GUI-event real-window flow PASS (12/12 normal + keyboard filter toggle + CompareWindow live Ctrl+Z/Y + 9 negative; prepainted slots={} scroll_children={} root={}; OS pointer DnD remains manual verification 未判定)",
                    bounds_info.0, bounds_info.1, bounds_info.2
                );
                completed_ref.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        assert!(
            completed.get(),
            "AUD-116 real-window GUI-event test must complete"
        );
        let _ = fs::remove_dir_all(&dir);
    }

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

    async fn pump_frame(main_win: &AnyWindowHandle, cx: &mut AsyncApp) {
        main_win
            .update(cx, |_, window, _| window.refresh())
            .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(50))
            .await;
    }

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
                "[{label}] row {ix} NOT visible in viewport: viewport_y={}..{} (h={}), item_y={}..{} (h={}), offset_y={}, vis_y={}..{}, max_offset_y={}",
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
        println!(
            "[AUD-118] {label}: children={count} ix={ix} viewport_y={}..{} (h={}) item_y={}..{} (h={}) offset_y={} vis_y={}..{} max_offset_y={}",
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
        );
        Ok(off)
    }

    #[::core::prelude::v1::test]
    fn aud_118_real_window_catalog_scroll_tracking_and_bounds() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[AUD-118] CI_SKIPPED_REAL_WINDOW: real GPUI window scroll-bounds test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = temp_dir("aud118-scroll");
        let store = SettingsStore::new(dir.join("settings-v3.ini"));
        let state = G1ShellState::load(&store, &EmptyLegacyReader, false);
        let sheet_path = dir.join("aud118_sheet.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud118".to_owned(),
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        fs::write(&sheet_path, &html).unwrap();

        let completed = std::rc::Rc::new(std::cell::Cell::new(false));
        let completed_ref = completed.clone();
        let options = build_window_options(StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let ws_entity = cx.new(|_| {
                SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                    .expect("open synthetic sheet")
            });
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MainWindow::with_state(state, store, None, Some(ws_entity), window, cx))
            });
            cx.spawn(async move |cx| {
                let (main_win, main_view) = opened.await.expect("open MainWindow");
                let gen0 = main_view.read_with(cx, |m, cx| {
                    m.workspace.as_ref().unwrap().read(cx).generation()
                });

                // (a) Open Tab 4, clear filters/search, verify 150 direct scrollable children.
                main_win
                    .update(cx, |_, window, cx| {
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "alt-4", cx);
                        main_view.update(cx, |m, _| m.personality_tab.clear_filters());
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                let scroll = main_view.read_with(cx, |m, _| m.personality_catalog_scroll.clone());
                let initial_count = scroll.children_count();
                println!(
                    "[AUD-118] initial ScrollHandle: children_count={initial_count} viewport={:?} offset_y={} max_offset_y={}",
                    scroll.bounds(),
                    scroll.offset().y,
                    scroll.max_offset().y
                );
                assert_eq!(
                    initial_count, 150,
                    "[AUD-118] ScrollHandle direct children_count must equal 150 catalog rows, got {initial_count}"
                );
                assert_eq!(scroll.offset().y, px(0.));
                assert!(
                    scroll.max_offset().y > px(0.),
                    "[AUD-118] 150-row catalog must overflow viewport (max_offset.y={})",
                    scroll.max_offset().y
                );

                // (b) Press Down 16 times (index 15) and verify real viewport bounds.
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..16 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(15)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let off15 = check_row_visible(&scroll, 15, "down-to-row-15").unwrap();
                assert!(off15.y < px(0.), "expected downward scroll offset < 0, got {}", off15.y);

                // (c) Move to 150th item (index 149).
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..134 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(149)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let off149 = check_row_visible(&scroll, 149, "down-to-row-149").unwrap();
                assert!(
                    off149.y < off15.y,
                    "expected row 149 offset ({}) < row 15 offset ({})",
                    off149.y,
                    off15.y
                );

                // (d) Move Up back to index 40 (above viewport), then back to index 0.
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..109 {
                            send_key(window, "up", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(40)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                check_row_visible(&scroll, 40, "up-to-row-40").unwrap();

                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..40 {
                            send_key(window, "up", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(0)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let off0 = check_row_visible(&scroll, 0, "up-to-row-0").unwrap();
                // ScrollStrategy::FirstVisible aligns item[0].top() to viewport.top();
                // catalog_list has p_1 (4px) + border_1/border_2 (1-2px), so offset.y is -5px..-6px.
                assert!(
                    off0.y <= px(0.) && off0.y >= px(-8.),
                    "returning to row 0 must scroll back to top (within padding+border inset), got {}",
                    off0.y
                );

                // (e) Narrow via keyboard system filter ("力" -> 30 rows) and move to index 29.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-f", cx);
                        window.focus_next(cx); // clear-filters
                        window.focus_next(cx); // add-selected
                        window.focus_next(cx); // system "力"
                        send_key(window, "space", cx);
                        assert_eq!(
                            main_view.read(cx).personality_tab.system_filter(),
                            Some(PERSONALITY_SYSTEMS[0])
                        );
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let expected_filtered_len = main_view
                    .read_with(cx, |m, _| m.personality_tab.filtered_items().len());
                assert_eq!(expected_filtered_len, 30);
                assert_eq!(scroll.children_count(), 30);
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..30 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(29)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                check_row_visible(&scroll, 29, "filtered-down-to-row-29").unwrap();

                // (f) Narrow to 0 matches via query.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_text_in_range(None, "___NO_MATCH___", window, cx);
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    main_view
                        .read_with(cx, |m, _| m.personality_tab.filtered_items().is_empty())
                );
                assert_eq!(
                    main_view.read_with(cx, |m, _| m.personality_tab.selected_catalog_id()),
                    None
                );

                // (g) Recover from 0 matches & filters via keyboard-activated 絞り込み解除 button -> 150 rows -> row 25.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-f", cx);
                        window.focus_next(cx); // clear-filters button
                        send_key(window, "space", cx);
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(scroll.children_count(), 150);
                assert_eq!(
                    scroll.offset().y,
                    px(0.),
                    "clearing filters must reset scroll offset to top"
                );
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..26 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(25)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                check_row_visible(&scroll, 25, "recovered-row-25").unwrap();

                // (h) Assert zero SessionGeneration / Undo / personality mutations across entire scroll flow.
                main_view.read_with(cx, |m, cx| {
                    let ws = m.workspace.as_ref().unwrap().read(cx);
                    assert_eq!(ws.generation(), gen0);
                    assert!(!ws.dirty());
                    assert!(ws.personalities().is_empty());
                });

                // (i) Negative control: disabling scroll_to_item MUST cause row 25 to fail viewport check.
                main_win
                    .update(cx, |_, window, cx| {
                        main_view.update(cx, |m, _| {
                            m.personality_tab.reset_view_state();
                            m.personality_catalog_scroll.set_offset(point(px(0.), px(0.)));
                            m.test_disable_catalog_scroll_follow = true;
                        });
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        for _ in 0..26 {
                            send_key(window, "down", cx);
                        }
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_tab
                                .selected_catalog_filtered_index(),
                            Some(25)
                        );
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let neg_err = check_row_visible(&scroll, 25, "disabled-scroll-negative")
                    .expect_err("disabling scroll_to_item must leave row 25 outside viewport");
                println!("[AUD-118] scroll-follow-disabled negative control DETECTED failure: {neg_err}");
                main_win
                    .update(cx, |_, _, cx| {
                        main_view.update(cx, |m, _| {
                            m.test_disable_catalog_scroll_follow = false;
                        });
                    })
                    .unwrap();

                println!(
                    "[AUD-118] real-window ScrollHandle direct-child & bounds verification PASS"
                );
                completed_ref.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        assert!(
            completed.get(),
            "AUD-118 real-window catalog scroll test must complete"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn aud_116_real_window_ime_commit_enter_with_selected_candidate() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[AUD-116-IME] CI_SKIPPED_REAL_WINDOW: real GPUI window pre-selected IME commit Enter test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = temp_dir("aud116-ime-selected");
        let store = SettingsStore::new(dir.join("settings-v3.ini"));
        let state = G1ShellState::load(&store, &EmptyLegacyReader, false);
        let sheet_path = dir.join("aud116_ime_sheet.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud116-ime".to_owned(),
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        fs::write(&sheet_path, &html).unwrap();

        let completed = std::rc::Rc::new(std::cell::Cell::new(false));
        let completed_ref = completed.clone();
        let options = build_window_options(StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let ws_entity = cx.new(|_| {
                SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                    .expect("open synthetic sheet")
            });
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MainWindow::with_state(state, store, None, Some(ws_entity), window, cx))
            });
            cx.spawn(async move |cx| {
                let (main_win, main_view) = opened.await.expect("open MainWindow");
                let catalog_all: Vec<_> = main_view
                    .read_with(cx, |m, _| m.personality_tab.catalog().all().to_vec());
                let kw0 = catalog_all[0].clone();
                let kw1 = catalog_all[1].clone();

                // Setup: editable sheet, 0/6 slots, unregistered kw0 PRE-SELECTED before IME starts.
                let gen0 = main_view.read_with(cx, |m, cx| {
                    m.workspace.as_ref().unwrap().read(cx).generation()
                });
                main_win
                    .update(cx, |_, window, cx| {
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "alt-4", cx);
                        send_key(window, "ctrl-f", cx);
                        send_key(window, "down", cx);
                        assert_eq!(
                            main_view.read(cx).personality_tab.selected_catalog_id(),
                            Some(kw0.id),
                            "kw0 must be pre-selected before IME starts"
                        );
                    })
                    .unwrap();

                // 1. Start IME composition while kw0 is selected.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "へんかん", None, window, cx);
                        });
                        assert!(search.read(cx).is_composing());
                        assert_eq!(
                            main_view.read(cx).personality_tab.selected_catalog_id(),
                            Some(kw0.id)
                        );
                    })
                    .unwrap();

                // 2. Enter during active IME composition MUST NOT add kw0 (without simulated "\r" text injection).
                main_win
                    .update(cx, |_, window, cx| {
                        send_key_no_simulated_ime(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(search.read(cx).is_composing());
                        assert!(ws.read(cx).personalities().is_empty());
                        assert_eq!(ws.read(cx).generation(), gen0);
                        assert!(!ws.read(cx).dirty());
                    })
                    .unwrap();

                // 3. Commit IME text matching kw0.name so kw0 REMAINS in filtered_items() AND selected!
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw0.name, window, cx);
                        });
                        assert!(!search.read(cx).is_composing());
                    })
                    .unwrap();
                // Next turn: verify kw0 is STILL selected & visible, then press IME-confirm Enter!
                main_win
                    .update(cx, |_, window, cx| {
                        let m = main_view.read(cx);
                        assert!(
                            m.personality_tab
                                .filtered_items()
                                .iter()
                                .any(|k| k.id == kw0.id),
                            "kw0 must remain in filtered_items after IME commit"
                        );
                        assert_eq!(
                            m.personality_tab.selected_catalog_id(),
                            Some(kw0.id),
                            "kw0 must remain selected after IME commit"
                        );
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(
                            ws.read(cx).personalities().is_empty(),
                            "IME-confirm Enter with pre-selected eligible candidate must NOT add kw0"
                        );
                        assert_eq!(ws.read(cx).generation(), gen0);
                        assert!(!ws.read(cx).dirty());
                    })
                    .unwrap();

                // 4. Subsequent intentional Enter adds EXACTLY 1 keyword (kw0), bumps gen by 1, undoable in 1 step.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw0.id]
                        );
                        assert_eq!(ws.read(cx).generation().get(), gen0.get() + 1);
                        assert!(ws.read(cx).dirty());
                        // Move focus out of search input so Ctrl+Z dispatches session UndoEdit instead of input text undo.
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "ctrl-z", cx);
                        assert!(ws.read(cx).personalities().is_empty());
                        assert!(!ws.read(cx).dirty());
                    })
                    .unwrap();

                // 5a. No lingering guard on normal non-IME typing -> 1st Enter adds kw1 immediately.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_text_in_range(None, &kw1.name, window, cx);
                        });
                        send_key(window, "ctrl-f", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw1.id],
                            "normal non-IME Enter must NOT be suppressed"
                        );
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "ctrl-z", cx);
                        assert!(ws.read(cx).personalities().is_empty());
                    })
                    .unwrap();

                // 5b. Mouse-commit path: IME commit arms guard, then candidate selection clears it -> 1st Enter adds kw1.
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_and_mark_text_in_range(None, "へんかん", None, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw1.name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        // Simulates clicking the candidate row (select_catalog_id) before pressing Enter.
                        assert!(
                            main_view
                                .update(cx, |m, _| m.personality_tab.select_catalog_id(kw1.id))
                        );
                        send_key(window, "ctrl-f", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw1.id],
                            "mouse/candidate selection after IME commit must clear Enter guard"
                        );
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "ctrl-z", cx);
                        assert!(ws.read(cx).personalities().is_empty());
                    })
                    .unwrap();

                // 5c. IME cancel path: cancel preedit -> normal input -> 1st Enter adds kw1 immediately.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-f", cx);
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.replace_and_mark_text_in_range(None, "きゃんせる", None, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, "", window, cx);
                        });
                        assert!(!search.read(cx).is_composing());
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw1.name, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let search = main_view.read(cx).personality_search_input.clone();
                        assert_eq!(search.read(cx).value().as_ref(), kw1.name);
                        assert!(
                            search.read(cx).focus_handle(cx).is_focused(window),
                            "search input must be focused in 5c"
                        );
                        send_key(window, "down", cx);
                        assert_eq!(
                            main_view.read(cx).personality_tab.selected_catalog_id(),
                            Some(kw1.id),
                            "Down must select kw1 in 5c"
                        );
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw1.id],
                            "normal input after IME cancel must NOT leave Enter suppressed"
                        );
                        let root_fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&root_fh, cx);
                        send_key(window, "ctrl-z", cx);
                        assert!(ws.read(cx).personalities().is_empty());
                    })
                    .unwrap();

                println!(
                    "[AUD-116-IME] pre-selected eligible candidate IME commit Enter guard + intentional Enter + Undo + normal/mouse/cancel non-suppression PASS"
                );
                completed_ref.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        assert!(
            completed.get(),
            "AUD-116-IME real-window test must complete"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
