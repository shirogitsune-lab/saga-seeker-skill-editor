// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI Kit view rendering and real-window GUI-event tests for R4-G4c Tab 6 (Voice & Additional
//! Icons).
//!
//! Layout and safety invariants:
//! - Uses semantic `ThemePalette` / `cx.theme()` tokens and rem-based sizing only (zero raw hex
//!   or `rgb(...)` literals, zero raw layout `px(...)` values).
//! - 2-section vertical layout inside outer scroll `voice-icons-tab-scroll`:
//!   - Top: Voice section (current voice, hints, choose button, clear/restore button).
//!   - Bottom: Additional Icons section (count `N / 8`, disabled `R4-G5` add/replace with reason,
//!     flat `48×48` (`rem(3.0)`) thumbnail list under `sub_icons_scroll`, responsive `128–160` px
//!     (`rem(8.0)` / `rem(10.0)`) detail preview, always-mounted `sub_icon_label_input` (`AUD-123`),
//!     UTF-16 counter, inline warnings, reorder, snapshot-guarded delete confirmation (`AUD-150`),
//!     and unsaved `"削除を取り消す"` restore).
//! - In-tab modal-style Voice Search Overlay (all 12 requirements) with `.occlude()` background
//!   blocking, flat `.flex_shrink_0()` candidate rows directly under `voice_catalog_scroll`
//!   (`AUD-118`), 3 filter button groups + reset, IME commit-Enter guard (`AUD-116`), and focus
//!   return to `voice_choose_focus` on cancel/confirm.
//! - `render()` NEVER decodes Base64 or image data; thumbnails come exclusively from
//!   `VoiceIconsTabState::build_sub_icon_rows` (cache peek only).

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        input::{Input, InputState, Redo as InputRedo, Undo as InputUndo},
        label::Label,
    },
    *,
};
use sheet_core::MAX_ADDITIONAL_ICONS;

use crate::g4c_voice_icons::{
    R4_G5_IMAGE_EDIT_DISABLED_REASON, SubIconThumbnail, VOICE_AGE_CHOICES, VOICE_GENDER_CHOICES,
    VOICE_MOOD_CHOICES, format_sub_icon_label_counter, voice_age_label, voice_gender_label,
    voice_mood_label,
};
use crate::theme::{StatusTone, ThemePalette};
use crate::{
    CloseVoiceSearchOverlay, ConfirmSelectedVoiceCandidate, DeleteSelectedSubIcon,
    DismissSubIconConfirm, MainWindow, SelectNextSubIconSlot, SelectNextVoiceCandidate,
    SelectPrevSubIconSlot, SelectPrevVoiceCandidate,
};

/// Provisional available-content-width breakpoint (logical px) for narrow preview sizing.
pub const VOICE_ICONS_NARROW_BREAKPOINT_PX: f32 = 720.0;

/// Returns detail preview square edge in `rem` (`8.0rem` = 128px narrow, `10.0rem` = 160px wide,
/// strictly within the 128–192px design range).
pub const fn detail_preview_size_rem(available_content_width_px: f32) -> f32 {
    if available_content_width_px < VOICE_ICONS_NARROW_BREAKPOINT_PX {
        8.0
    } else {
        10.0
    }
}

fn compute_tab6_available_width(
    viewport_width_px: f32,
    rem_size_px: f32,
    high_contrast: bool,
) -> f32 {
    let padding = rem_size_px * 3.5;
    let borders = if high_contrast { 4.0 } else { 2.0 };
    (viewport_width_px - padding - borders).max(0.0)
}

fn badge(text: impl Into<SharedString>, fg: Rgba, border_col: Rgba) -> impl IntoElement {
    div()
        .px_2()
        .py_0p5()
        .rounded_sm()
        .border_1()
        .border_color(border_col)
        .text_xs()
        .text_color(fg)
        .child(Label::new(text))
}

fn shared_undo_sub_icon_input(
    field: &Entity<InputState>,
    main_window: WeakEntity<MainWindow>,
    aria: &'static str,
    disabled: bool,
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
        .child(Input::new(field).aria_label(aria).disabled(disabled))
}

impl MainWindow {
    pub(crate) fn reset_voice_search_input_and_ime(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.voice_icons_tab.overlay.ime_commit_enter_suppressed = false;
        let had_ime_target = self.ime_voice_search_target.take().is_some();
        if had_ime_target && let Some(ws) = &self.workspace {
            ws.update(cx, |w, _| {
                w.end_ime_for_source(crate::ImeCompositionSource::MainVoiceSearch);
            });
        }
        self.syncing_inputs = true;
        self.voice_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.syncing_inputs = false;
        let still_composing = self.voice_search_input.read(cx).is_composing()
            || self.sub_icon_label_input.read(cx).is_composing();
        self.voice_icons_tab.set_ime_composing(still_composing);
        self.voice_catalog_scroll.scroll_to_item(0);
    }

    pub(crate) fn open_voice_overlay_in_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ws) = &self.workspace else {
            return false;
        };
        if !self.voice_icons_tab.open_voice_overlay(ws.read(cx)) {
            return false;
        }
        self.reset_voice_search_input_and_ime(window, cx);
        let fh = self.voice_search_input.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        true
    }

    pub(crate) fn cancel_voice_overlay_in_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.voice_icons_tab.cancel_voice_overlay() {
            return false;
        }
        self.reset_voice_search_input_and_ime(window, cx);
        self.voice_icons_tab.pending_focus_choose_voice = false;
        window.focus(&self.voice_choose_focus, cx);
        true
    }

    pub(crate) fn confirm_voice_overlay_in_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let Some(ws) = self.workspace.clone() else {
            return Err("シートが開かれていません。".to_owned());
        };
        let res = ws.update(cx, |w, cx| {
            let r = self.voice_icons_tab.confirm_voice_overlay(w);
            cx.notify();
            r
        });
        if res.is_ok() {
            self.reset_voice_search_input_and_ime(window, cx);
            self.voice_icons_tab.pending_focus_choose_voice = false;
            window.focus(&self.voice_choose_focus, cx);
        }
        res
    }

    pub(crate) fn sync_sub_icon_detail_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let target_label = self.voice_icons_tab.active_label_text(ws.read(cx));
        if self.sub_icon_label_input.read(cx).value().as_ref() != target_label
            && !self.sub_icon_label_input.read(cx).is_composing()
        {
            self.syncing_inputs = true;
            self.sub_icon_label_input
                .update(cx, |s, cx| s.set_value(target_label, window, cx));
            self.syncing_inputs = false;
        }
    }

    pub(crate) fn scroll_voice_catalog_to(&self, ix: usize) {
        #[cfg(test)]
        if self.test_disable_voice_catalog_scroll_follow {
            return;
        }
        self.voice_catalog_scroll.scroll_to_item(ix);
    }

    pub(crate) fn scroll_sub_icons_to(&self, ix: usize) {
        self.sub_icons_scroll.scroll_to_item(ix);
    }

    pub(crate) fn render_voice_icons_tab(
        &mut self,
        pal: ThemePalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.voice_icons_tab.pending_focus_choose_voice {
            self.voice_icons_tab.pending_focus_choose_voice = false;
            window.focus(&self.voice_choose_focus, cx);
        }
        if self.voice_icons_tab.pending_focus_icon_list {
            self.voice_icons_tab.pending_focus_icon_list = false;
            let has_icons = self
                .workspace
                .as_ref()
                .is_some_and(|w| !w.read(cx).sub_icons().is_empty());
            if has_icons {
                window.focus(&self.sub_icons_list_focus, cx);
            } else {
                window.focus(&self.focus_handle, cx);
            }
        }
        if let Some(ix) = self.voice_icons_tab.pending_scroll_to_icon_ix.take() {
            self.scroll_sub_icons_to(ix);
        }
        if let Some(ix) = self.voice_icons_tab.overlay.pending_scroll_ix.take() {
            self.scroll_voice_catalog_to(ix);
        }

        let Some(ws_entity) = self.workspace.clone() else {
            return div()
                .id("voice-icons-unloaded")
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(pal.border)
                .bg(pal.inner_bg)
                .child(Label::new(
                    crate::shell::TabId::VoiceAndSubIcons.skeleton_summary(),
                ))
                .into_any_element();
        };

        let hc = self.state.settings().theme == sheet_app::ThemeMode::HighContrast;
        let viewport_w = f32::from(window.viewport_size().width);
        let rem_px = f32::from(window.rem_size());
        let avail_w = compute_tab6_available_width(viewport_w, rem_px, hc);
        let preview_rem = detail_preview_size_rem(avail_w);
        let is_narrow = avail_w < VOICE_ICONS_NARROW_BREAKPOINT_PX;

        let ws = ws_entity.read(cx);
        let voice_model = self.voice_icons_tab.voice_display_model(ws);
        let icon_rows = self.voice_icons_tab.build_sub_icon_rows(ws);
        let icon_count = icon_rows.len();
        let sub_icons_editable = ws.sub_icons_section_editable();
        let sub_icons_ro_reason = ws.sub_icons_read_only_reason();
        let selected_uid = self.voice_icons_tab.selected_sub_icon_uid();
        let selected_ix = self.voice_icons_tab.selected_sub_icon_index(ws);
        let selected_label_text = self.voice_icons_tab.active_label_text(ws);
        let selected_committed_label = selected_ix
            .and_then(|ix| ws.sub_icon_slot_summary(ix))
            .map(|s| s.label)
            .unwrap_or_default();
        let selected_row = selected_ix.and_then(|ix| icon_rows.get(ix)).cloned();
        let has_removed_backup = self.voice_icons_tab.has_removed_backup();
        let confirm_snap = self.voice_icons_tab.confirm_delete_snapshot().cloned();
        let overlay_open = self.voice_icons_tab.is_voice_overlay_open();
        let feedback = self
            .voice_icons_tab
            .last_feedback()
            .map(|(tone, msg)| (tone, msg.to_owned()));

        // --- Section 1: Voice Panel (top) ---
        let mut voice_panel = div()
            .id("voice-section-panel")
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.inner_bg)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().font_bold().child(Label::new("現在のボイス")))
                    .when(!ws.voice_section_editable(), |d| {
                        d.child(badge("[読取専用]", pal.status_badge_fg, pal.accent))
                    }),
            )
            .child(
                div()
                    .id("voice-current-value")
                    .text_base()
                    .font_bold()
                    .child(Label::new(voice_model.primary_text.clone())),
            );

        for hint in &voice_model.hints {
            voice_panel = voice_panel.child(
                div()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new(hint.clone())),
            );
        }

        let choose_enabled = voice_model.choose_enabled && !overlay_open && confirm_snap.is_none();
        let clear_enabled = voice_model.clear_enabled && !overlay_open && confirm_snap.is_none();

        let choose_btn_wrap = div()
            .id("voice-btn-choose-wrap")
            .track_focus(&self.voice_choose_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "enter" || ev.keystroke.key == "space" {
                    let _ = this.open_voice_overlay_in_window(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .rounded_md()
            .child(
                Button::new("voice-btn-choose")
                    .small()
                    .label("ボイスを選ぶ")
                    .disabled(!choose_enabled)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let _ = this.open_voice_overlay_in_window(window, cx);
                        cx.notify();
                    })),
            );

        let clear_btn = Button::new("voice-btn-clear")
            .small()
            .label(voice_model.clear_button_label)
            .disabled(!clear_enabled)
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        let _ = this.voice_icons_tab.trigger_voice_clear_or_restore(w);
                        cx.notify();
                    });
                }
                cx.notify();
            }));

        voice_panel = voice_panel.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(choose_btn_wrap)
                .child(clear_btn),
        );

        // --- Section 2: Additional Icons Panel (bottom) ---
        let count_text = if icon_count >= MAX_ADDITIONAL_ICONS {
            format!("登録済み {icon_count} / {MAX_ADDITIONAL_ICONS}件（上限に達しました）")
        } else {
            format!("登録済み {icon_count} / {MAX_ADDITIONAL_ICONS}件")
        };

        let mut icons_header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().font_bold().child(Label::new("追加アイコン")))
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new(count_text)),
                    )
                    .when(!sub_icons_editable, |d| {
                        d.child(badge("[読取専用]", pal.status_badge_fg, pal.accent))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(has_removed_backup, |d| {
                        d.child(
                            Button::new("subicon-btn-undo-delete")
                                .small()
                                .label("削除を取り消す")
                                .disabled(overlay_open || confirm_snap.is_some())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        ws.update(cx, |w, cx| {
                                            let _ =
                                                this.voice_icons_tab.restore_last_removed_icon(w);
                                            cx.notify();
                                        });
                                        this.sync_sub_icon_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("subicon-btn-add-g5")
                            .small()
                            .label("画像を追加（R4-G5）")
                            .disabled(true),
                    ),
            );

        if let Some(reason) = sub_icons_ro_reason {
            icons_header = icons_header.child(
                div()
                    .w_full()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new(reason)),
            );
        }

        let g5_notice = div()
            .text_xs()
            .text_color(pal.muted)
            .child(Label::new(R4_G5_IMAGE_EDIT_DISABLED_REASON));

        // Flat icon list directly under `.track_scroll(&self.sub_icons_scroll)` (AUD-118).
        let mut list_box = div()
            .id("subicons-list")
            .key_context("SubIconsList")
            .when(!icon_rows.is_empty(), |d| {
                d.track_focus(&self.sub_icons_list_focus)
            })
            .track_scroll(&self.sub_icons_scroll)
            .on_action(cx.listener(|this, _: &SelectPrevSubIconSlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace
                    && this.voice_icons_tab.select_prev_sub_icon(ws.read(cx))
                {
                    this.sync_sub_icon_detail_inputs(window, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &SelectNextSubIconSlot, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace
                    && this.voice_icons_tab.select_next_sub_icon(ws.read(cx))
                {
                    this.sync_sub_icon_detail_inputs(window, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteSelectedSubIcon, _, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let _ = this.voice_icons_tab.begin_delete_selected(ws.read(cx));
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &DismissSubIconConfirm, _, cx| {
                if this.voice_icons_tab.cancel_delete_confirm() {
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .max_h(rems(18.0))
            .overflow_y_scroll()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.canvas_bg);

        if icon_rows.is_empty() {
            list_box = list_box.child(
                div()
                    .flex_shrink_0()
                    .p_3()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new("追加アイコンはまだ登録されていません。")),
            );
        } else {
            for row in &icon_rows {
                let is_selected = selected_uid == Some(row.sub_icon_uid);
                let ix = row.slot_index;
                let thumb_el: AnyElement = match &row.thumbnail {
                    Some(SubIconThumbnail::Ready { image, .. }) => div()
                        .w_12()
                        .h_12()
                        .flex_shrink_0()
                        .rounded_sm()
                        .border_1()
                        .border_color(pal.border)
                        .overflow_hidden()
                        .child(
                            img(image.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element(),
                    Some(SubIconThumbnail::Failed { .. }) => div()
                        .w_12()
                        .h_12()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .border_1()
                        .border_color(pal.accent)
                        .bg(pal.inner_bg)
                        .text_xs()
                        .child(Label::new("破損"))
                        .into_any_element(),
                    None => div()
                        .w_12()
                        .h_12()
                        .flex_shrink_0()
                        .rounded_sm()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.inner_bg)
                        .into_any_element(),
                };
                list_box = list_box.child(
                    div()
                        .id(("subicon-row", row.sub_icon_uid))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .rounded_sm()
                        .when(is_selected || hc, |d| d.border_2())
                        .when(!is_selected && !hc, |d| d.border_1())
                        .border_color(if is_selected { pal.accent } else { pal.border })
                        .bg(pal.inner_bg)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(ws) = &this.workspace
                                && this.voice_icons_tab.select_sub_icon_index(ws.read(cx), ix)
                            {
                                this.sync_sub_icon_detail_inputs(window, cx);
                                window.focus(&this.sub_icons_list_focus, cx);
                            }
                            cx.notify();
                        }))
                        .child(thumb_el)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(div().text_sm().font_bold().child(Label::new(format!(
                                    "No.{} {}",
                                    ix + 1,
                                    row.display_label
                                ))))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1()
                                        .when(row.is_dirty_draft, |d| {
                                            d.child(badge(
                                                "[未反映]",
                                                pal.status_badge_fg,
                                                pal.accent,
                                            ))
                                        })
                                        .when(row.is_legacy_exceeded, |d| {
                                            d.child(badge("[旧形式保持]", pal.muted, pal.border))
                                        })
                                        .when(row.is_duplicate_label, |d| {
                                            d.child(badge(
                                                "[重複注意]",
                                                pal.status_badge_fg,
                                                pal.accent,
                                            ))
                                        })
                                        .when(
                                            matches!(
                                                row.thumbnail,
                                                Some(SubIconThumbnail::Failed { .. })
                                            ),
                                            |d| {
                                                d.child(badge(
                                                    "[画像エラー]",
                                                    pal.status_badge_fg,
                                                    pal.accent,
                                                ))
                                            },
                                        ),
                                ),
                        ),
                );
            }
        }

        // Detail pane (always mounts `sub_icon_label_input` when structurally editable — AUD-123).
        let (counter_text, counter_over) = format_sub_icon_label_counter(&selected_label_text);
        let is_selected_blank = selected_label_text.trim().is_empty();
        let is_selected_dirty = selected_row.as_ref().is_some_and(|r| r.is_dirty_draft);
        let is_selected_dup = selected_row.as_ref().is_some_and(|r| r.is_duplicate_label);
        let detail_preview: AnyElement =
            match selected_row.as_ref().and_then(|r| r.thumbnail.as_ref()) {
                Some(SubIconThumbnail::Ready {
                    image,
                    width,
                    height,
                    ..
                }) => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .w(rems(preview_rem))
                            .h(rems(preview_rem))
                            .flex_shrink_0()
                            .rounded_md()
                            .border_1()
                            .border_color(pal.border)
                            .overflow_hidden()
                            .bg(pal.canvas_bg)
                            .child(
                                img(image.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new(format!(
                                "{width} × {height} px（表示プレビュー）"
                            ))),
                    )
                    .into_any_element(),
                Some(SubIconThumbnail::Failed { reason }) => div()
                    .w(rems(preview_rem))
                    .min_h(rems(preview_rem))
                    .p_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .rounded_md()
                    .border_2()
                    .border_color(pal.accent)
                    .bg(pal.canvas_bg)
                    .text_xs()
                    .child(Label::new("画像を表示できません"))
                    .child(
                        div()
                            .text_color(pal.muted)
                            .child(Label::new(reason.clone())),
                    )
                    .into_any_element(),
                None => div()
                    .w(rems(preview_rem))
                    .h(rems(preview_rem))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.canvas_bg)
                    .text_xs()
                    .text_color(pal.muted)
                    .child(Label::new("未選択"))
                    .into_any_element(),
            };

        let can_move_up = sub_icons_editable
            && !overlay_open
            && confirm_snap.is_none()
            && selected_ix.is_some_and(|i| i > 0);
        let can_move_down = sub_icons_editable
            && !overlay_open
            && confirm_snap.is_none()
            && selected_ix.is_some_and(|i| i + 1 < icon_count);
        let can_delete =
            sub_icons_editable && !overlay_open && confirm_snap.is_none() && selected_ix.is_some();

        let main_weak = cx.entity().downgrade();
        let detail_controls = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .when(selected_ix.is_some() && sub_icons_editable, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(div().text_sm().font_bold().child(Label::new("用途")))
                        .child(
                            div()
                                .text_xs()
                                .text_color(if counter_over { pal.accent } else { pal.muted })
                                .child(Label::new(counter_text.clone())),
                        ),
                )
                .child(shared_undo_sub_icon_input(
                    &self.sub_icon_label_input,
                    main_weak,
                    "追加アイコンの用途",
                    overlay_open || confirm_snap.is_some(),
                ))
                .when(confirm_snap.is_some(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.accent)
                            .child(Label::new("削除確認中は用途ラベルを編集できません。")),
                    )
                })
                .when(is_selected_blank, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.accent)
                            .child(Label::new("用途は空白のみでは反映できません（既存旧形式は保持されています）。")),
                    )
                })
                .when(counter_over, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.accent)
                            .child(Label::new("用途が 20 文字分（UTF-16）を超えています。入力内容は消さずに訂正できます。")),
                    )
                })
                .when(is_selected_dup, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new("同じ用途ラベルの追加アイコンが存在します（保存は可能ですが識別しやすさの注意表示です）。")),
                    )
                })
                .when(selected_committed_label != selected_label_text, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new("用途の変更はまだ反映されていません。")),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("subicon-btn-apply-label")
                                .small()
                                .label("変更を反映")
                                .disabled(overlay_open || confirm_snap.is_some())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        ws.update(cx, |w, cx| {
                                            let _ = this.voice_icons_tab.apply_selected_label(w);
                                            cx.notify();
                                        });
                                        this.sync_sub_icon_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("subicon-btn-discard-label")
                                .small()
                                .label("未反映を破棄")
                                .disabled(!is_selected_dirty || overlay_open || confirm_snap.is_some())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        let _ = this
                                            .voice_icons_tab
                                            .discard_selected_uncommitted_label(ws.read(cx));
                                        this.sync_sub_icon_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(selected_ix.is_none() || !sub_icons_editable, |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(pal.muted)
                        .child(Label::new(if selected_ix.is_none() {
                            "一覧から追加アイコンを選択すると詳細を確認できます。"
                        } else {
                            "追加アイコン区画は読取専用のため編集できません。"
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("subicon-btn-replace-g5")
                            .small()
                            .label("画像を差し替える（R4-G5）")
                            .disabled(true),
                    )
                    .child(
                        Button::new("subicon-btn-up")
                            .small()
                            .label("上へ移動")
                            .disabled(!can_move_up)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = this.voice_icons_tab.move_selected_sub_icon(w, -1);
                                        cx.notify();
                                    });
                                    this.sync_sub_icon_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("subicon-btn-down")
                            .small()
                            .label("下へ移動")
                            .disabled(!can_move_down)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = this.voice_icons_tab.move_selected_sub_icon(w, 1);
                                        cx.notify();
                                    });
                                    this.sync_sub_icon_detail_inputs(window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("subicon-btn-delete")
                            .small()
                            .label("削除")
                            .disabled(!can_delete)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = &this.workspace {
                                    let _ = this.voice_icons_tab.begin_delete_selected(ws.read(cx));
                                }
                                cx.notify();
                            })),
                    ),
            );

        let confirm_banner = confirm_snap.map(|snap| {
            div()
                .id("subicon-delete-confirm")
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .when(hc, |d| d.border_2())
                .when(!hc, |d| d.border_1())
                .border_color(pal.accent)
                .bg(pal.canvas_bg)
                .child(Label::new(format!(
                    "No.{}「{}」を削除しますか？（保存前なら「削除を取り消す」で復元できます）",
                    snap.slot_index + 1,
                    crate::g4c_voice_icons::format_sub_icon_list_label(&snap.committed_label)
                )))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("subicon-btn-confirm-delete")
                                .small()
                                .primary()
                                .label("削除を実行")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = &this.workspace {
                                        ws.update(cx, |w, cx| {
                                            let _ = this.voice_icons_tab.confirm_delete_selected(w);
                                            cx.notify();
                                        });
                                        this.sync_sub_icon_detail_inputs(window, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("subicon-btn-cancel-delete")
                                .small()
                                .label("キャンセル")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let _ = this.voice_icons_tab.cancel_delete_confirm();
                                    cx.notify();
                                })),
                        ),
                )
        });

        let detail_panel = div()
            .id("subicon-detail-panel")
            .flex()
            .when(is_narrow, |d| d.flex_col())
            .when(!is_narrow, |d| d.flex_row())
            .gap_3()
            .p_3()
            .rounded_md()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.canvas_bg)
            .child(detail_preview)
            .child(detail_controls);

        let icons_panel = div()
            .id("subicons-section-panel")
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.inner_bg)
            .child(icons_header)
            .child(g5_notice)
            .children(confirm_banner)
            .child(list_box)
            .child(detail_panel);

        let feedback_banner = feedback.map(|(tone, msg)| {
            let border_col = match tone {
                StatusTone::Warning | StatusTone::Uncertain => pal.accent,
                StatusTone::Normal | StatusTone::Modified => pal.border,
            };
            div()
                .id("voice-icons-feedback")
                .px_3()
                .py_2()
                .rounded_md()
                .when(hc, |d| d.border_2())
                .when(!hc, |d| d.border_1())
                .border_color(border_col)
                .bg(pal.inner_bg)
                .child(div().text_sm().child(Label::new(msg)))
        });

        let outer = div()
            .id("voice-icons-tab-container")
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("voice-icons-tab-scroll")
                    .track_scroll(&self.voice_icons_tab_scroll)
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .overflow_y_scroll()
                    .children(feedback_banner)
                    .child(voice_panel)
                    .child(icons_panel),
            )
            .when(overlay_open, |d| {
                d.child(self.render_voice_search_overlay(pal, hc, cx))
            });

        outer.into_any_element()
    }

    fn render_voice_search_overlay(
        &mut self,
        pal: ThemePalette,
        hc: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current_voice_label = self
            .workspace
            .as_ref()
            .map(|w| {
                self.voice_icons_tab
                    .voice_display_model(w.read(cx))
                    .primary_text
            })
            .unwrap_or_else(|| "未読込".to_owned());
        let gender_f = self.voice_icons_tab.overlay.gender_filter;
        let age_f = self.voice_icons_tab.overlay.age_filter;
        let mood_f = self.voice_icons_tab.overlay.mood_filter;
        let result_count = self.voice_icons_tab.overlay.result_count_label();
        let selected_id = self.voice_icons_tab.overlay.selected_voice_id.clone();
        let selected_rec = self.voice_icons_tab.overlay.selected_record().cloned();
        let results = self.voice_icons_tab.overlay.results.clone();

        let mut gender_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_xs().font_bold().child(Label::new("性別:")))
            .child(
                Button::new("voice-filter-gender-all")
                    .small()
                    .label("すべて")
                    .when(gender_f.is_none(), |b| b.primary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab.overlay.set_gender_filter(None, &cat);
                        }
                        cx.notify();
                    })),
            );
        for (code, label) in VOICE_GENDER_CHOICES {
            let active = gender_f == Some(code);
            gender_row = gender_row.child(
                Button::new(SharedString::from(format!("voice-filter-gender-{code}")))
                    .small()
                    .label(label)
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab
                                .overlay
                                .set_gender_filter(Some(code), &cat);
                        }
                        cx.notify();
                    })),
            );
        }

        let mut age_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_xs().font_bold().child(Label::new("年齢:")))
            .child(
                Button::new("voice-filter-age-all")
                    .small()
                    .label("すべて")
                    .when(age_f.is_none(), |b| b.primary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab.overlay.set_age_filter(None, &cat);
                        }
                        cx.notify();
                    })),
            );
        for (code, label) in VOICE_AGE_CHOICES {
            let active = age_f == Some(code);
            age_row = age_row.child(
                Button::new(SharedString::from(format!("voice-filter-age-{code}")))
                    .small()
                    .label(label)
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab
                                .overlay
                                .set_age_filter(Some(code), &cat);
                        }
                        cx.notify();
                    })),
            );
        }

        let mut mood_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(div().text_xs().font_bold().child(Label::new("雰囲気:")))
            .child(
                Button::new("voice-filter-mood-all")
                    .small()
                    .label("すべて")
                    .when(mood_f.is_none(), |b| b.primary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab.overlay.set_mood_filter(None, &cat);
                        }
                        cx.notify();
                    })),
            );
        for (code, label) in VOICE_MOOD_CHOICES {
            let active = mood_f == Some(code);
            mood_row = mood_row.child(
                Button::new(SharedString::from(format!("voice-filter-mood-{code}")))
                    .small()
                    .label(label)
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                            this.voice_icons_tab
                                .overlay
                                .set_mood_filter(Some(code), &cat);
                        }
                        cx.notify();
                    })),
            );
        }

        // Flat candidate list directly under `.track_scroll(&self.voice_catalog_scroll)` (AUD-118).
        let mut candidate_list = div()
            .id("voice-catalog-list")
            .key_context("VoiceCatalog")
            .track_focus(&self.voice_catalog_focus)
            .track_scroll(&self.voice_catalog_scroll)
            .flex_1()
            .min_h(rems(10.0))
            .max_h(rems(22.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .overflow_y_scroll()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.canvas_bg);

        for (ix, rec) in results.iter().enumerate() {
            let is_sel = selected_id.as_deref() == Some(rec.id.as_str());
            candidate_list = candidate_list.child(
                div()
                    .id(ElementId::Name(format!("voice-cand-{}", rec.id).into()))
                    .flex_shrink_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .when(is_sel || hc, |d| d.border_2())
                    .when(!is_sel && !hc, |d| d.border_1())
                    .border_color(if is_sel { pal.accent } else { pal.border })
                    .bg(pal.inner_bg)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let _ = this.voice_icons_tab.overlay.select_index(ix);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .font_bold()
                            .child(Label::new(rec.ja.clone())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new(format!(
                                "{} / {} / {}",
                                voice_gender_label(&rec.gender),
                                voice_age_label(&rec.age),
                                voice_mood_label(&rec.mood)
                            ))),
                    ),
            );
        }

        let detail_box = div()
            .id("voice-overlay-detail")
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.canvas_bg)
            .child(Label::new(
                selected_rec
                    .as_ref()
                    .map(|r| {
                        format!(
                            "{}（{}・{}・{}）",
                            r.ja,
                            voice_gender_label(&r.gender),
                            voice_age_label(&r.age),
                            voice_mood_label(&r.mood)
                        )
                    })
                    .unwrap_or_else(|| "候補が選択されていません。".to_owned()),
            ))
            .when_some(selected_rec.as_ref(), |d, r| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(pal.muted)
                        .child(Label::new(r.tone.clone())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(pal.muted)
                        .child(Label::new(format!("識別名　{}", r.id))),
                )
            });

        let can_confirm = selected_rec.is_some();

        div()
            .id("voice-search-overlay")
            .key_context("VoiceCatalog")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .p_3()
            .bg(pal.canvas_bg)
            .on_action(cx.listener(|this, _: &SelectPrevVoiceCandidate, _, cx| {
                if this.voice_search_input.read(cx).is_composing() {
                    return;
                }
                if this.voice_icons_tab.overlay.select_prev() {
                    if let Some(ix) = this.voice_icons_tab.overlay.pending_scroll_ix.take() {
                        this.scroll_voice_catalog_to(ix);
                    }
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &SelectNextVoiceCandidate, _, cx| {
                if this.voice_search_input.read(cx).is_composing() {
                    return;
                }
                if this.voice_icons_tab.overlay.select_next() {
                    if let Some(ix) = this.voice_icons_tab.overlay.pending_scroll_ix.take() {
                        this.scroll_voice_catalog_to(ix);
                    }
                    cx.notify();
                }
            }))
            .on_action(
                cx.listener(|this, _: &ConfirmSelectedVoiceCandidate, window, cx| {
                    if this.voice_search_input.read(cx).is_composing()
                        || this.voice_icons_tab.overlay.ime_commit_enter_suppressed
                    {
                        this.voice_icons_tab.overlay.ime_commit_enter_suppressed = false;
                        return;
                    }
                    let _ = this.confirm_voice_overlay_in_window(window, cx);
                    cx.notify();
                }),
            )
            .on_action(
                cx.listener(|this, _: &CloseVoiceSearchOverlay, window, cx| {
                    if this.voice_search_input.read(cx).is_composing() {
                        return;
                    }
                    if this.cancel_voice_overlay_in_window(window, cx) {
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .id("voice-search-overlay-card")
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .when(hc, |d| d.border_2())
                    .when(!hc, |d| d.border_1())
                    .border_color(pal.accent)
                    .bg(pal.inner_bg)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(div().font_bold().child(Label::new("ボイスを選ぶ")))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child(Label::new(format!(
                                        "現在の設定　{current_voice_label}"
                                    ))),
                            ),
                    )
                    .child(Input::new(&self.voice_search_input).aria_label("ボイスを検索"))
                    .child(gender_row)
                    .child(age_row)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(mood_row)
                            .child(
                                Button::new("voice-filter-reset")
                                    .small()
                                    .label("フィルタをリセット")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                                            this.voice_icons_tab.overlay.reset_filters(&cat);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.muted)
                            .child(Label::new(result_count)),
                    )
                    .child(candidate_list)
                    .child(detail_box)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("voice-overlay-confirm")
                                    .small()
                                    .primary()
                                    .label("このボイスに設定")
                                    .disabled(!can_confirm)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let _ = this.confirm_voice_overlay_in_window(window, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("voice-overlay-cancel")
                                    .small()
                                    .label("キャンセル")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let _ = this.cancel_voice_overlay_in_window(window, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::TabId;
    use crate::shell_keybindings;

    #[::core::prelude::v1::test]
    fn g4c_05_keybindings_focus_contexts_and_copy_consistency() {
        let bindings = shell_keybindings();
        assert_eq!(
            bindings.len(),
            45,
            "expected 37 existing + 8 R4-G4c keybindings"
        );
        let expected_contexts = [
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
        for (key, action, ctx) in expected_contexts {
            let parsed = Keystroke::parse(key).expect("parse keystroke");
            let found = bindings.iter().any(|b| {
                b.keystrokes().len() == 1
                    && b.keystrokes()[0].inner() == &parsed
                    && b.action().name() == action
                    && b.predicate().is_some_and(|p| p.to_string().contains(ctx))
            });
            assert!(found, "missing binding ({key}, {action}, {ctx})");
        }
        for tab in TabId::ALL {
            assert!(tab.is_connected());
            assert_eq!(tab.tab_bar_label(), tab.label());
        }
        assert!(R4_G5_IMAGE_EDIT_DISABLED_REASON.contains("R4-G5"));
        assert!(crate::g4c_voice_icons::VOICE_CATALOG_UNAVAILABLE_REASON.contains("読み込めない"));
        assert_eq!(detail_preview_size_rem(640.0), 8.0);
        assert_eq!(detail_preview_size_rem(719.9), 8.0);
        assert_eq!(detail_preview_size_rem(720.0), 10.0);
        assert_eq!(detail_preview_size_rem(1280.0), 10.0);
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
            .timer(std::time::Duration::from_millis(60))
            .await;
    }

    #[cfg(windows)]
    fn check_row_visible(scroll: &ScrollHandle, ix: usize, label: &str) -> Result<(), String> {
        let count = scroll.children_count();
        if count <= ix {
            return Err(format!(
                "[{label}] ScrollHandle children_count={count} <= {ix}"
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
        if vis_top >= viewport.top() - px(1.) && vis_bottom <= viewport.bottom() + px(1.) {
            Ok(())
        } else {
            Err(format!(
                "[{label}] row {ix} NOT visible: vp={}..{}, item={}..{}, off={}",
                viewport.top(),
                viewport.bottom(),
                item.top(),
                item.bottom(),
                off.y
            ))
        }
    }

    #[cfg(windows)]
    fn make_tab6_html(extras: &str) -> Vec<u8> {
        let base = sheet_app::Session::create_blank_sheet_html(
            sheet_core::DEFAULT_MINIMAL_WEBP_ICON,
            &sheet_core::NewSheetInputs {
                character_id: "g4c-win".to_owned(),
                exported_at: "2027-01-02T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html");
        String::from_utf8(base)
            .unwrap()
            .replace("\"icon\": {", &format!("{extras}\n      \"icon\": {{"))
            .into_bytes()
    }

    #[cfg(windows)]
    const SAMPLE_WEBP_A: &str =
        "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";
    #[cfg(windows)]
    const SAMPLE_WEBP_B: &str =
        "data:image/webp;base64,UklGRiQAAABXRUJQVlA4IBgAAAAwAQCdASoBAAEAAwA0JaQAA3AA/vuUAAA=";

    #[::core::prelude::v1::test]
    fn g4c_06_real_window_tab6_mouse_free_keyboard_overlay_and_scroll_bounds() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4C] CI_SKIPPED_REAL_WINDOW: g4c_06 real GPUI window mouse-free keyboard/overlay/scroll test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::g4c_voice_icons::synthetic_voice_csv_100;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use sheet_core::{VoiceState, parse_voice_catalog_csv};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g4c06-{}", std::process::id()));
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
        let cat = parse_voice_catalog_csv(&synthetic_voice_csv_100()).unwrap();
        let extras = format!(
            r#""voiceId": "syn_voice_001", "subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_A}"}}}},{{"label":"驚き","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_B}"}}}}],"#
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(40.0), px(40.0)),
                size(px(1280.0), px(820.0)),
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
                    mw.set_voice_catalog(Some(cat));
                    mw.open_sheet_from_bytes(
                        "g4c06.html".to_owned(),
                        make_tab6_html(&extras),
                        window,
                        cx,
                    )
                    .expect("open g4c06 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // Continuous zero-mouse, zero-window.focus() keyboard E2E flow:
                // 1. Alt+6 switches to Tab 6.
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "alt-6", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::VoiceAndSubIcons
                );

                // 2. Ctrl+F opens Voice Search Overlay (no mouse, no window.focus!).
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                assert!(view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));

                // 3. Move down across 100 synthetic voices and verify flat ScrollHandle bounds (AUD-118).
                for _ in 0..35 {
                    main_win
                        .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "tab", cx))
                        .unwrap();
                    let in_list = main_win
                        .update(cx, |_, w, cx| {
                            view.read(cx).voice_catalog_focus.is_focused(w)
                        })
                        .unwrap();
                    if in_list {
                        break;
                    }
                }
                for _ in 0..50 {
                    main_win
                        .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "down", cx))
                        .unwrap();
                }
                pump_frame(&main_win, cx).await;
                let selected_ix = view.read_with(cx, |v, _| {
                    v.voice_icons_tab.overlay.selected_index().unwrap()
                });
                assert!(
                    selected_ix >= 40,
                    "expected Down to advance across catalog: {selected_ix}"
                );
                main_win
                    .update(cx, |_, _, cx| {
                        let scroll = view.read(cx).voice_catalog_scroll.clone();
                        check_row_visible(&scroll, selected_ix, "AUD-118 voice catalog").unwrap();
                    })
                    .unwrap();

                // 4. Esc cancels overlay without changing voiceId and returns focus to voice_choose_focus.
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "escape", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .voice_state()
                        .clone()),
                    VoiceState::Set("syn_voice_001".to_owned())
                );
                let returned_to_choose = main_win
                    .update(cx, |_, w, cx| {
                        view.read(cx).voice_choose_focus.is_focused(w)
                    })
                    .unwrap();
                assert!(
                    returned_to_choose,
                    "Esc cancel must return focus to voice_choose_focus"
                );

                // 5. Re-open with Enter (still zero mouse, zero window.focus!), step down, Enter confirm.
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "enter", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "enter", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));

                // 6. Tab to sub_icons_list_focus -> Down -> Alt+Up -> verify keyboard navigation & reorder.
                let mut reached_subicons = false;
                for _ in 0..30 {
                    main_win
                        .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "tab", cx))
                        .unwrap();
                    let focused = main_win
                        .update(cx, |_, w, cx| {
                            view.read(cx).sub_icons_list_focus.is_focused(w)
                        })
                        .unwrap();
                    if focused {
                        reached_subicons = true;
                        break;
                    }
                }
                assert!(
                    reached_subicons,
                    "Tab navigation without mouse must reach sub_icons_list_focus"
                );
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "down", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .voice_icons_tab
                        .selected_sub_icon_index(v.workspace.as_ref().unwrap().read(cx))),
                    Some(1)
                );
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "alt-up", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .sub_icons()[0]
                        .label
                        .clone()),
                    "驚き"
                );

                // 7. Delete opens snapshot confirmation; Escape cancels and keeps both icons.
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "delete", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.voice_icons_tab.has_active_confirm()));
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "escape", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.voice_icons_tab.has_active_confirm()));
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .sub_icons()
                        .len()),
                    2
                );

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        let _ = std::fs::remove_dir_all(&dir);
        assert!(done.load(Ordering::SeqCst));
    }

    #[::core::prelude::v1::test]
    fn g4c_07_real_window_tab6_ime_guards_corrupt_icon_and_cross_tab_regression() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4C] CI_SKIPPED_REAL_WINDOW: g4c_07 real GPUI window IME/corrupt-icon/cross-tab test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::g2_editor::CloseRequestDecision;
        use crate::g4c_voice_icons::synthetic_voice_csv_100;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use sheet_core::parse_voice_catalog_csv;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-g4c07-{}", std::process::id()));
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
        let cat = parse_voice_catalog_csv(&synthetic_voice_csv_100()).unwrap();
        let extras = format!(
            r#""voiceId": "syn_voice_001", "subIcons": [{{"label":"正常","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_A}"}}}},{{"label":"破損","icon":{{"mime":"image/webp","dataUri":"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAP////////////////8="}}}}],"#
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(60.0), px(60.0)),
                size(px(680.0), px(760.0)),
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
                    mw.set_voice_catalog(Some(cat));
                    mw.open_sheet_from_bytes(
                        "g4c07.html".to_owned(),
                        make_tab6_html(&extras),
                        window,
                        cx,
                    )
                    .expect("open g4c07 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;

                // 1. Switch to Tab 6 (narrow 680px viewport) with corrupt + valid mixed icons -> renders cleanly.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.state.select_tab(TabId::VoiceAndSubIcons);
                            cx.notify();
                        });
                        w.refresh();
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let metrics = view.read_with(cx, |v, _| v.voice_icons_tab.cache.metrics());
                assert_eq!(metrics.current_entries, 2);
                assert_eq!(metrics.decodes, 2);

                // 2. IME composing in sub_icon_label_input blocks tab switch & close & keeps input mounted.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.sub_icon_label_input.read(cx).focus_handle(cx);
                            w.focus(&fh, cx);
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "へんかんちゅう", w, cx);
                                s.replace_and_mark_text_in_range(None, "みかくてい", None, w, cx);
                            });
                            assert!(v.sub_icon_label_input.read(cx).is_composing());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::BlockImeComposing
                            );
                            cx.notify();
                        });
                        send_key_no_simulated_ime(w, "alt-1", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::VoiceAndSubIcons,
                    "tab switch must be blocked while IME composing"
                );
                // Cancel IME marking, pump observer frame, verify uncommitted dirty state still guards close!
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.sub_icon_label_input
                                .update(cx, |s, cx| s.unmark_text(w, cx));
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            assert!(!v.is_any_input_composing(cx));
                            assert!(v.voice_icons_tab.has_gui_uncommitted_changes());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            // Discard uncommitted label -> clean close allowed.
                            let _ = v.voice_icons_tab.discard_selected_uncommitted_label(
                                v.workspace.as_ref().unwrap().read(cx),
                            );
                            v.sync_sub_icon_detail_inputs(w, cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 3. Overlay open blocks tab switch (Alt+1) & close.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            assert!(
                                v.voice_icons_tab
                                    .open_voice_overlay(v.workspace.as_ref().unwrap().read(cx))
                            );
                            cx.notify();
                        });
                        send_key_no_simulated_ime(w, "alt-1", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::VoiceAndSubIcons
                );
                // IME composing inside voice_search_input suppresses ConfirmSelectedVoiceCandidate.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.voice_search_input.read(cx).focus_handle(cx);
                            w.focus(&fh, cx);
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "ごうせい", None, w, cx);
                            });
                            cx.notify();
                        });
                        send_key_no_simulated_ime(w, "enter", cx);
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input
                                .update(cx, |s, cx| s.unmark_text(w, cx));
                            let _ = v.voice_icons_tab.cancel_voice_overlay();
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 4. Cross-tab regression: Tab 1 edit + Tab 6 untouched bytes remain intact.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.workspace.as_ref().unwrap().update(cx, |ws, cx| {
                                ws.edit_name("クロス検証").unwrap();
                                cx.notify();
                            });
                            let rendered = String::from_utf8(
                                v.workspace
                                    .as_ref()
                                    .unwrap()
                                    .read(cx)
                                    .render_draft_bytes()
                                    .unwrap(),
                            )
                            .unwrap();
                            assert!(rendered.contains("クロス検証"));
                            assert!(rendered.contains(SAMPLE_WEBP_A));
                            cx.notify();
                        });
                        w.refresh();
                    })
                    .unwrap();

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        let _ = std::fs::remove_dir_all(&dir);
        assert!(done.load(Ordering::SeqCst));
    }

    #[::core::prelude::v1::test]
    fn aud_152_real_window_delete_confirm_label_input_sync_and_guards() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4C] CI_SKIPPED_REAL_WINDOW: aud_152 real GPUI window delete-confirm label input test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::g4c_voice_icons::synthetic_voice_csv_100;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use sheet_core::parse_voice_catalog_csv;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-aud152-{}", std::process::id()));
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
        let cat = parse_voice_catalog_csv(&synthetic_voice_csv_100()).unwrap();
        let extras = format!(
            r#""voiceId": "syn_voice_001", "subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_A}"}}}},{{"label":"驚き","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_B}"}}}}],"#
        );
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(40.0), px(40.0)),
                size(px(1280.0), px(820.0)),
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
                    mw.set_voice_catalog(Some(cat));
                    mw.open_sheet_from_bytes(
                        "aud152.html".to_owned(),
                        make_tab6_html(&extras),
                        window,
                        cx,
                    )
                    .expect("open aud152 sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "alt-6", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // Seed sibling icon B with an uncommitted label draft, then switch back to A.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.voice_icons_tab.select_sub_icon_index(ws, 1));
                            v.sync_sub_icon_detail_inputs(w, cx);
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                let len = s.value().encode_utf16().count();
                                s.replace_text_in_range(Some(0..len), "B未反映", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.voice_icons_tab.select_sub_icon_index(ws, 0));
                            v.sync_sub_icon_detail_inputs(w, cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 1. Open delete confirm on A and try typing into sub_icon_label_input.
                main_win
                    .update(cx, |_, _, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            v.voice_icons_tab.begin_delete_selected(ws).unwrap();
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            assert!(v.voice_icons_tab.has_active_confirm());
                            let fh = v.sub_icon_label_input.read(cx).focus_handle(cx);
                            w.focus(&fh, cx);
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "x", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let (vis_after_type, internal_after_type) = view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    (
                        v.sub_icon_label_input.read(cx).value().to_string(),
                        v.voice_icons_tab.active_label_text(ws),
                    )
                });
                assert_eq!(
                    vis_after_type, internal_after_type,
                    "AUD-152: visual input must match internal state during delete confirm (typed)"
                );

                // 2. Paste-like replacement while delete confirm is active.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "貼付", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let (vis_after_paste, internal_after_paste) = view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    (
                        v.sub_icon_label_input.read(cx).value().to_string(),
                        v.voice_icons_tab.active_label_text(ws),
                    )
                });
                assert_eq!(
                    vis_after_paste, internal_after_paste,
                    "AUD-152: visual input must match internal state during delete confirm (paste)"
                );

                // 5. Target change blocked while delete confirm is active.
                let switched = view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    v.voice_icons_tab.select_sub_icon_index(ws, 1)
                });
                assert!(
                    !switched,
                    "AUD-152: target switch must be blocked during delete confirm"
                );

                // 3. Cancel delete confirm -> visual & internal state both remain "笑顔".
                view.update(cx, |v, cx| {
                    assert!(v.voice_icons_tab.cancel_delete_confirm());
                    cx.notify();
                });
                pump_frame(&main_win, cx).await;
                let (vis_after_cancel, internal_after_cancel) = view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    (
                        v.sub_icon_label_input.read(cx).value().to_string(),
                        v.voice_icons_tab.active_label_text(ws),
                    )
                });
                assert_eq!(vis_after_cancel, "笑顔");
                assert_eq!(internal_after_cancel, "笑顔");

                // 4a. IME composing blocks starting delete confirm.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "かな", None, w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.update(cx, |v, cx| {
                        let ws = v.workspace.as_ref().unwrap().read(cx);
                        v.voice_icons_tab.begin_delete_selected(ws).is_err()
                    }),
                    "AUD-152: IME composing must block opening delete confirm"
                );
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.unmark_text(w, cx);
                            });
                            let _ = v.voice_icons_tab.discard_selected_uncommitted_label(
                                v.workspace.as_ref().unwrap().read(cx),
                            );
                            v.sync_sub_icon_detail_inputs(w, cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 4b. While delete confirm is active, `Input::disabled(true)` should block
                //     IME composing; if a programmatic/OS path still initiates composing, the
                //     stale delete confirm must be cancelled and visual/internal state kept equal.
                main_win
                    .update(cx, |_, _, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            v.voice_icons_tab.begin_delete_selected(ws).unwrap();
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.sub_icon_label_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "変換", None, w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let (still_composing_4b, confirm_open_4b) = view.read_with(cx, |v, cx| {
                    (
                        v.sub_icon_label_input.read(cx).is_composing(),
                        v.voice_icons_tab.has_active_confirm(),
                    )
                });
                if still_composing_4b {
                    assert!(
                        !confirm_open_4b,
                        "AUD-152: IME composing must cancel stale delete confirm instead of desyncing"
                    );
                    main_win
                        .update(cx, |_, w, cx| {
                            view.update(cx, |v, cx| {
                                v.sub_icon_label_input
                                    .update(cx, |s, cx| s.unmark_text(w, cx));
                                cx.notify();
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                } else {
                    let (vis_blocked, internal_blocked) = view.read_with(cx, |v, cx| {
                        let ws = v.workspace.as_ref().unwrap().read(cx);
                        (
                            v.sub_icon_label_input.read(cx).value().to_string(),
                            v.voice_icons_tab.active_label_text(ws),
                        )
                    });
                    assert_eq!(vis_blocked, "笑顔");
                    assert_eq!(internal_blocked, "笑顔");
                    view.update(cx, |v, cx| {
                        let _ = v.voice_icons_tab.cancel_delete_confirm();
                        cx.notify();
                    });
                    pump_frame(&main_win, cx).await;
                    main_win
                        .update(cx, |_, w, cx| {
                            view.update(cx, |v, cx| {
                                v.sub_icon_label_input.update(cx, |s, cx| {
                                    s.replace_and_mark_text_in_range(None, "変換", None, w, cx);
                                });
                                cx.notify();
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                    assert!(view.read_with(cx, |v, cx| v.sub_icon_label_input.read(cx).is_composing()));
                    main_win
                        .update(cx, |_, w, cx| {
                            view.update(cx, |v, cx| {
                                v.sub_icon_label_input
                                    .update(cx, |s, cx| s.unmark_text(w, cx));
                                cx.notify();
                            });
                        })
                        .unwrap();
                    pump_frame(&main_win, cx).await;
                }
                let (vis_post_ime, internal_post_ime) = view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    (
                        v.sub_icon_label_input.read(cx).value().to_string(),
                        v.voice_icons_tab.active_label_text(ws),
                    )
                });
                assert_eq!(vis_post_ime, internal_post_ime);
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let _ = v.voice_icons_tab.discard_selected_uncommitted_label(
                                v.workspace.as_ref().unwrap().read(cx),
                            );
                            v.sync_sub_icon_detail_inputs(w, cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // 6. Stale confirm guard rejects delete when live label drifted.
                view.update(cx, |v, cx| {
                    let ws_entity = v.workspace.clone().unwrap();
                    v.voice_icons_tab
                        .begin_delete_selected(ws_entity.read(cx))
                        .unwrap();
                    ws_entity.update(cx, |w, cx| {
                        w.edit_sub_icon_label(0, "外部変更").unwrap();
                        cx.notify();
                    });
                    let res = ws_entity.update(cx, |w, cx| {
                        let r = v.voice_icons_tab.confirm_delete_selected(w);
                        cx.notify();
                        r
                    });
                    assert!(res.is_err(), "stale confirm must be rejected");
                    assert!(!v.voice_icons_tab.has_active_confirm());
                    assert_eq!(ws_entity.read(cx).sub_icons().len(), 2);
                });
                pump_frame(&main_win, cx).await;

                // 7. Sibling icon B uncommitted draft is intact.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.voice_icons_tab.select_sub_icon_index(ws, 1));
                            v.sync_sub_icon_detail_inputs(w, cx);
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                let (vis_b, internal_b) = view.read_with(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    (
                        v.sub_icon_label_input.read(cx).value().to_string(),
                        v.voice_icons_tab.active_label_text(ws),
                    )
                });
                assert_eq!(vis_b, "B未反映");
                assert_eq!(internal_b, "B未反映");

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        let _ = std::fs::remove_dir_all(&dir);
        assert!(done.load(Ordering::SeqCst));
    }

    #[::core::prelude::v1::test]
    fn aud_153_real_window_voice_overlay_resync_across_reopen_ime_and_sheet_switch() {
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G4C] CI_SKIPPED_REAL_WINDOW: aud_153 real GPUI window voice overlay resync test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }
        use crate::bind_shell_keys;
        use crate::g4c_voice_icons::synthetic_voice_csv_100;
        use crate::shell::G1ShellState;
        use sheet_app::{AppSettings, BackgroundMode, SettingsStore, ThemeMode};
        use sheet_core::{VoiceState, parse_voice_catalog_csv};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let dir = std::env::temp_dir().join(format!("saga-seeker-aud153-{}", std::process::id()));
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
        let cat = parse_voice_catalog_csv(&synthetic_voice_csv_100()).unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(40.0), px(40.0)),
                size(px(1280.0), px(820.0)),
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
                    mw.set_voice_catalog(Some(cat));
                    mw.open_sheet_from_bytes(
                        "aud153-a.html".to_owned(),
                        make_tab6_html(r#""voiceId": "syn_voice_001","#),
                        window,
                        cx,
                    )
                    .expect("open aud153-a sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "alt-6", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;

                // Case 1: search -> Esc -> reopen must clear visible input AND internal query/filters.
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "syn_voice_042", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.overlay.results.len()),
                    1
                );
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "escape", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()));
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                let (vis1, q1, len1, sel1) = view.read_with(cx, |v, cx| {
                    (
                        v.voice_search_input.read(cx).value().to_string(),
                        v.voice_icons_tab.overlay.query.clone(),
                        v.voice_icons_tab.overlay.results.len(),
                        v.voice_icons_tab.overlay.selected_voice_id.clone(),
                    )
                });
                assert_eq!(
                    vis1, "",
                    "AUD-153 case1: visible input must reset on reopen"
                );
                assert_eq!(q1, "");
                assert_eq!(len1, 100);
                assert_eq!(sel1.as_deref(), Some("syn_voice_001"));

                // Case 2: search -> confirm -> reopen resets visible input and keeps confirmed selection.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "syn_voice_007", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "enter", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .voice_state()
                        .clone()),
                    VoiceState::Set("syn_voice_007".to_owned())
                );
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                let (vis2, q2, len2, sel2) = view.read_with(cx, |v, cx| {
                    (
                        v.voice_search_input.read(cx).value().to_string(),
                        v.voice_icons_tab.overlay.query.clone(),
                        v.voice_icons_tab.overlay.results.len(),
                        v.voice_icons_tab.overlay.selected_voice_id.clone(),
                    )
                });
                assert_eq!(
                    vis2, "",
                    "AUD-153 case2: visible input must reset after confirm"
                );
                assert_eq!(q2, "");
                assert_eq!(len2, 100);
                assert_eq!(sel2.as_deref(), Some("syn_voice_007"));

                // Case 3: 0-result search -> Esc -> reopen.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "NO_MATCH_ZZZ", w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.overlay.results.len()),
                    0
                );
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "escape", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                let (vis3, len3, sel3) = view.read_with(cx, |v, cx| {
                    (
                        v.voice_search_input.read(cx).value().to_string(),
                        v.voice_icons_tab.overlay.results.len(),
                        v.voice_icons_tab.overlay.selected_voice_id.clone(),
                    )
                });
                assert_eq!(
                    vis3, "",
                    "AUD-153 case3: visible input must reset after 0-result"
                );
                assert_eq!(len3, 100);
                assert_eq!(sel3.as_deref(), Some("syn_voice_007"));

                // Case 4: Japanese IME commit -> cancel -> reopen clears stale IME guard flags & input.
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.voice_search_input.read(cx).focus_handle(cx);
                            w.focus(&fh, cx);
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "ごうせい", None, w, cx);
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input
                                .update(cx, |s, cx| s.unmark_text(w, cx));
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "escape", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                let (vis4, sup4, tgt4) = view.read_with(cx, |v, cx| {
                    (
                        v.voice_search_input.read(cx).value().to_string(),
                        v.voice_icons_tab.overlay.ime_commit_enter_suppressed,
                        v.ime_voice_search_target.is_some(),
                    )
                });
                assert_eq!(
                    vis4, "",
                    "AUD-153 case4: visible input must reset after IME"
                );
                assert!(
                    !sup4,
                    "AUD-153 case4: ime_commit_enter_suppressed must reset on reopen"
                );
                assert!(!tgt4);
                // Pressing Enter right after reopen must confirm (not be swallowed by stale IME flag).
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "enter", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    !view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "AUD-153 case4: Enter after reopen must confirm, not be swallowed"
                );

                // Case 5: sheet switch -> reopen resets input and tracks new sheet voiceId.
                // First revert the unsaved voice change on sheet A so the unsaved-change guard allows switching.
                main_win
                    .update(cx, |_, _, cx| {
                        view.update(cx, |v, cx| {
                            v.workspace.as_ref().unwrap().update(cx, |ws, cx| {
                                ws.restore_baseline_voice_id().unwrap();
                                cx.notify();
                            });
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                main_win
                    .update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.voice_search_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "syn_voice_015", w, cx);
                            });
                            v.open_sheet_from_bytes(
                                "aud153-b.html".to_owned(),
                                make_tab6_html(r#""voiceId": "syn_voice_020","#),
                                w,
                                cx,
                            )
                            .expect("open aud153-b sheet");
                            cx.notify();
                        });
                    })
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "alt-6", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                main_win
                    .update(cx, |_, w, cx| send_key_no_simulated_ime(w, "ctrl-f", cx))
                    .unwrap();
                pump_frame(&main_win, cx).await;
                assert!(
                    view.read_with(cx, |v, _| v.voice_icons_tab.is_voice_overlay_open()),
                    "Ctrl+F must open voice overlay"
                );
                let (vis5, q5, len5, sel5) = view.read_with(cx, |v, cx| {
                    (
                        v.voice_search_input.read(cx).value().to_string(),
                        v.voice_icons_tab.overlay.query.clone(),
                        v.voice_icons_tab.overlay.results.len(),
                        v.voice_icons_tab.overlay.selected_voice_id.clone(),
                    )
                });
                assert_eq!(
                    vis5, "",
                    "AUD-153 case5: visible input must reset after sheet switch"
                );
                assert_eq!(q5, "");
                assert_eq!(len5, 100);
                assert_eq!(sel5.as_deref(), Some("syn_voice_020"));

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        let _ = std::fs::remove_dir_all(&dir);
        assert!(done.load(Ordering::SeqCst));
    }
}
