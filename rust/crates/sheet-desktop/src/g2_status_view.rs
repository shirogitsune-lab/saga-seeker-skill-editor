// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI Kit view for Tab 2 (6 status ranks with linked 6-bar horizontal gauges).
//!
//! Design highlights:
//! - Vertical single-column list of the 6 fields (`筋力`..`運`) inside a centered column
//!   capped at `720px` logical width so labels, current-rank badges, and 6-bar gauges stay close
//!   together on wide and maximized windows.
//! - Each row pairs the field label and current rank badge directly beside 6 bar segments
//!   (E=1 .. S=6 lit bars). Per-bar `E`..`S` labels are intentionally omitted under each cell;
//!   one quiet scale header sits once at the top of the card while hover tooltips and ARIA labels
//!   identify each segment explicitly.
//! - Every bar cell is a single 44px-tall click target (no hover mutation, one click = one edit).
//! - Scoped `StatusRow` key context handles `Left`/`Right`/`Home`/`End` without colliding with
//!   `G1Shell`, `Tab 3`, `Tab 4`, or IME composition.

#[cfg(test)]
use std::collections::BTreeMap;

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{label::Label, tooltip::Tooltip},
    *,
};
use sheet_core::StatusField;

use crate::g2_status::{
    STATUS_CELL_HEIGHT_PX, STATUS_EDITOR_MAX_WIDTH_PX, STATUS_RANKS, StatusLayoutMode,
    StatusRankCommand, apply_status_rank_click, apply_status_rank_command,
    build_status_row_model_with_reason, select_status_layout_mode,
};
use crate::shell::TabId;
use crate::theme::ThemePalette;
use crate::{MainWindow, StatusRankDecrement, StatusRankIncrement, StatusRankMax, StatusRankMin};

/// Fixed width (logical px) reserved for the `(field label + current-rank badge)` lane in wide mode.
const IDENTITY_LANE_WIDTH_PX: f32 = 148.0;
const FIELD_LABEL_WIDTH_PX: f32 = 76.0;
const RANK_BADGE_WIDTH_PX: f32 = 52.0;
const RANK_BADGE_HEIGHT_PX: f32 = 34.0;

/// Snapshot of rendered Tab 2 row state recorded during `render_status_tab` for `AUD-133`/`134`.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedStatusRowSnapshot {
    pub rank_badge_text: &'static str,
    pub lit_count: usize,
    pub selected_idx: Option<usize>,
    pub editable: bool,
    pub aria_group_label: String,
    pub aria_group_description: String,
}

/// Recorded rendered bounds & painted row snapshots for `tab2_02` geometry & real-event checks.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub(crate) struct StatusTestBounds {
    pub card: Option<Bounds<Pixels>>,
    pub row_labels: BTreeMap<usize, Bounds<Pixels>>,
    pub row_badges: BTreeMap<usize, Bounds<Pixels>>,
    pub row_cells: BTreeMap<(usize, usize), Bounds<Pixels>>,
    pub row_containers: BTreeMap<usize, Bounds<Pixels>>,
    pub rendered_rows: BTreeMap<usize, RenderedStatusRowSnapshot>,
}

impl MainWindow {
    fn handle_status_rank_action(
        &mut self,
        field: StatusField,
        cmd: StatusRankCommand,
        cx: &mut Context<Self>,
    ) {
        if self.is_any_input_composing(cx) {
            return;
        }
        if let Some(ws) = &self.workspace {
            if !ws.read(cx).is_status_editable() {
                // AUD-134: Short-circuit before edit path so read-only rows never touch
                // edit_status_rank, history, generation, dirty, or unrelated last_error.
                return;
            }
            ws.update(cx, |w, cx| {
                let _ = apply_status_rank_command(w, field, cmd);
                cx.notify();
            });
        }
        cx.notify();
    }

    pub(crate) fn render_status_tab(
        &self,
        pal: ThemePalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .id("status-tab-unloaded")
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::Status.skeleton_summary()));
        };

        let w = ws.read(cx);
        let editable = w.is_status_editable();
        let readonly_reason = w.status_readonly_reason();
        let hc = pal.high_contrast;
        let viewport_width = f32::from(window.viewport_size().width);
        let layout_mode = select_status_layout_mode(viewport_width);
        let is_wide = layout_mode == StatusLayoutMode::Wide;

        // Compact guidance header aligned with the left spine of the status card.
        let header_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new(if editable {
                        "棒をクリック、または Tab で項目移動・← → で変更・Home / End で E / S"
                    } else {
                        readonly_reason.unwrap_or("ステータス区画は構造保護のため読取専用です。")
                    })),
            )
            .when(!editable, |d| {
                d.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(pal.status_warning)
                        .text_sm()
                        .font_bold()
                        .text_color(pal.status_warning)
                        .child(Label::new("[読取専用]")),
                )
            });

        // Single quiet scale reference row ONCE at the top (never repeated per bar cell).
        let scale_header = if is_wide {
            let mut cols = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5();
            for rank in STATUS_RANKS {
                cols = cols.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .justify_center()
                        .text_xs()
                        .font_semibold()
                        .text_color(pal.muted)
                        .child(Label::new(rank.as_str())),
                );
            }
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_4()
                .px_2()
                .pb_0p5()
                .border_2()
                .border_color(rgba(0x00000000))
                .child(
                    div()
                        .w(px(IDENTITY_LANE_WIDTH_PX))
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(pal.muted)
                        .child(Label::new("項目 / 現在")),
                )
                .child(cols)
        } else {
            div()
                .px_2()
                .pb_1()
                .text_xs()
                .text_color(pal.muted)
                .child(Label::new("左から E → S の 6 段階"))
        };

        let mut card = div()
            .id("status-editor-card")
            .w_full()
            .flex()
            .flex_col()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.inner_bg)
            .when(is_wide, |d| d.px_4().py_1p5())
            .when(!is_wide, |d| d.px_3().py_2())
            .child(scale_header);

        for (row_idx, field) in StatusField::ALL.into_iter().enumerate() {
            let current = w.session().status_rank(field);
            let model =
                build_status_row_model_with_reason(field, current, editable, readonly_reason);
            #[cfg(test)]
            {
                let selected_idx = model.cells.iter().position(|c| c.selected);
                self.test_status_bounds.borrow_mut().rendered_rows.insert(
                    row_idx,
                    RenderedStatusRowSnapshot {
                        rank_badge_text: model.rank_badge_text,
                        lit_count: model.lit_count,
                        selected_idx,
                        editable: model.editable,
                        aria_group_label: model.aria_group_label.clone(),
                        aria_group_description: model.aria_group_description.clone(),
                    },
                );
            }
            let row_focus = self.status_row_focuses[row_idx].clone();
            let row_focused = row_focus.is_focused(window);

            // Field label + linked current-rank badge kept tight together.
            let label_el = div()
                .w(px(FIELD_LABEL_WIDTH_PX))
                .flex_shrink_0()
                .text_base()
                .font_bold()
                .text_color(pal.foreground)
                .child(Label::new(model.label));

            let has_rank = model.current_rank.is_some();
            let badge_el = div()
                .w(px(RANK_BADGE_WIDTH_PX))
                .h(px(RANK_BADGE_HEIGHT_PX))
                .flex_shrink_0()
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .when(hc, |d| d.border_2())
                .when(!hc, |d| d.border_1())
                .border_color(if has_rank { pal.accent } else { pal.border })
                .bg(if has_rank {
                    pal.status_selected_bg
                } else {
                    pal.card_bg
                })
                .font_bold()
                .when(has_rank, |d| d.text_lg().text_color(pal.status_badge_fg))
                .when(!has_rank, |d| d.text_xs().text_color(pal.muted))
                .child(Label::new(model.rank_badge_text));

            let identity_cluster = div()
                .when(is_wide, |d| d.w(px(IDENTITY_LANE_WIDTH_PX)).flex_shrink_0())
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(self.wrap_status_label_bounds(row_idx, label_el))
                .child(self.wrap_status_badge_bounds(row_idx, badge_el));

            // 6 clickable bar segments — NO E..S text under/inside individual bars.
            let mut bar_lane = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5();
            for cell in model.cells {
                let rank = cell.rank;
                let cell_idx = cell.index;
                let cell_focus = row_focus.clone();
                let tip_text = if editable {
                    format!("{}: ランク {} に変更", model.label, rank.as_str())
                } else {
                    format!("{}: 読取専用", model.label)
                };
                let aria_label = format!(
                    "{} {}{}{}",
                    model.label,
                    rank.as_str(),
                    if cell.selected { "（選択中）" } else { "" },
                    if editable { "" } else { "（読取専用）" }
                );
                let cell_ro_desc = if editable {
                    None
                } else {
                    Some(
                        readonly_reason
                            .unwrap_or("ステータス区画は構造保護のため読取専用です。")
                            .to_owned(),
                    )
                };

                // Encode rank state with bar height + fill + outline + selected cell frame (never color alone).
                let bar_visual = if cell.selected {
                    div()
                        .w_full()
                        .h(px(12.0))
                        .rounded_sm()
                        .bg(pal.accent)
                        .when(hc, |d| d.border_2().border_color(pal.foreground))
                } else if cell.lit {
                    div()
                        .w_full()
                        .h(px(10.0))
                        .rounded_sm()
                        .bg(pal.accent)
                        .when(hc, |d| d.border_1().border_color(pal.foreground))
                } else {
                    div()
                        .w_full()
                        .h(px(6.0))
                        .rounded_sm()
                        .bg(pal.status_track_bg)
                        .border_1()
                        .border_color(pal.border)
                };

                let cell_el = div()
                    .id((ElementId::from(field.json_key()), rank.as_str()))
                    .flex_1()
                    .min_w_0()
                    .h(px(STATUS_CELL_HEIGHT_PX))
                    .px_1p5()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_2()
                    .border_color(if cell.selected {
                        pal.accent
                    } else {
                        rgba(0x00000000)
                    })
                    .when(cell.selected, |d| d.bg(pal.status_selected_bg))
                    .when(!editable, |d| d.opacity(0.65))
                    .when(editable && !cell.selected, |d| {
                        d.hover(|s| s.bg(pal.status_hover_bg).border_color(pal.border))
                    })
                    // Note: gpui 0.3.0's StatefulInteractiveElement exposes role, accessibility_id,
                    // aria_label, aria_description, aria_selected, aria_toggled, aria_value,
                    // aria_position_in_set, and aria_size_of_set, but does NOT expose aria_disabled
                    // or aria_readonly. Read-only state and reason are therefore conveyed through
                    // aria_label and aria_description on both the row group and each bar cell (AUD-134).
                    .role(Role::RadioButton)
                    .aria_label(aria_label)
                    .when_some(cell_ro_desc, |d, desc| d.aria_description(desc))
                    .aria_selected(cell.selected)
                    .aria_toggled(if cell.selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_value(rank.as_str())
                    .aria_position_in_set(cell_idx + 1)
                    .aria_size_of_set(6)
                    .when(cell.selected, |d| d.aria_active_descendant())
                    .tooltip(move |window, cx| Tooltip::new(tip_text.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.is_any_input_composing(cx) {
                            return;
                        }
                        // Always allow focusing for inspection & Tab traversal, even when read-only.
                        window.focus(&cell_focus, cx);
                        if !editable {
                            return;
                        }
                        if let Some(ws) = &this.workspace {
                            ws.update(cx, |w, cx| {
                                let _ = apply_status_rank_click(w, field, rank);
                                cx.notify();
                            });
                        }
                        cx.notify();
                    }))
                    .child(bar_visual);

                bar_lane = bar_lane.child(self.wrap_status_cell_bounds(row_idx, cell_idx, cell_el));
            }

            let row_el = div()
                .id((ElementId::from("status-row"), field.json_key()))
                .w_full()
                .track_focus(&row_focus)
                .key_context("StatusRow")
                .on_action(cx.listener(move |this, _: &StatusRankDecrement, _, cx| {
                    this.handle_status_rank_action(field, StatusRankCommand::Decrement, cx);
                }))
                .on_action(cx.listener(move |this, _: &StatusRankIncrement, _, cx| {
                    this.handle_status_rank_action(field, StatusRankCommand::Increment, cx);
                }))
                .on_action(cx.listener(move |this, _: &StatusRankMin, _, cx| {
                    this.handle_status_rank_action(field, StatusRankCommand::Min, cx);
                }))
                .on_action(cx.listener(move |this, _: &StatusRankMax, _, cx| {
                    this.handle_status_rank_action(field, StatusRankCommand::Max, cx);
                }))
                .role(Role::RadioGroup)
                .aria_orientation(Orientation::Horizontal)
                .aria_label(model.aria_group_label)
                .aria_description(model.aria_group_description)
                .when(row_idx > 0, |d| {
                    d.border_t_1().border_color(pal.status_divider)
                })
                .child(
                    div()
                        .w_full()
                        .rounded_lg()
                        .border_2()
                        .border_color(if row_focused {
                            pal.focus_ring
                        } else {
                            rgba(0x00000000)
                        })
                        .when(is_wide, |d| {
                            d.flex().flex_row().items_center().gap_4().px_2().py_0p5()
                        })
                        .when(!is_wide, |d| d.flex().flex_col().gap_1p5().px_2().py_2())
                        .child(identity_cluster)
                        .child(bar_lane),
                );

            card = card.child(self.wrap_status_row_bounds(row_idx, row_el));
        }

        let column = div()
            .w_full()
            .max_w(px(STATUS_EDITOR_MAX_WIDTH_PX))
            .flex()
            .flex_col()
            .gap_2()
            .child(header_row)
            .child(self.wrap_status_card_bounds(card));

        div()
            .id("status-tab-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .px_2()
            .py_1()
            .pb_2()
            .child(column)
    }

    #[cfg(not(test))]
    fn wrap_status_card_bounds<E: IntoElement>(&self, el: E) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_card_bounds<E: IntoElement>(&self, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .w_full()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().card = Some(b);
                }
            })
            .child(el)
    }

    #[cfg(not(test))]
    fn wrap_status_row_bounds<E: IntoElement>(&self, _row_idx: usize, el: E) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_row_bounds<E: IntoElement>(&self, row_idx: usize, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .w_full()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_containers.insert(row_idx, b);
                }
            })
            .child(el)
    }

    #[cfg(not(test))]
    fn wrap_status_label_bounds<E: IntoElement>(&self, _row_idx: usize, el: E) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_label_bounds<E: IntoElement>(&self, row_idx: usize, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .flex_shrink_0()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_labels.insert(row_idx, b);
                }
            })
            .child(el)
    }

    #[cfg(not(test))]
    fn wrap_status_badge_bounds<E: IntoElement>(&self, _row_idx: usize, el: E) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_badge_bounds<E: IntoElement>(&self, row_idx: usize, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .flex_shrink_0()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_badges.insert(row_idx, b);
                }
            })
            .child(el)
    }

    #[cfg(not(test))]
    fn wrap_status_cell_bounds<E: IntoElement>(
        &self,
        _row_idx: usize,
        _cell_idx: usize,
        el: E,
    ) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_cell_bounds<E: IntoElement>(
        &self,
        row_idx: usize,
        cell_idx: usize,
        el: E,
    ) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .flex_1()
            .min_w_0()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_cells.insert((row_idx, cell_idx), b);
                }
            })
            .child(el)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::{G1ShellState, SettingsStore, TabId, V3_DESKTOP_WINDOW_TITLE, bind_shell_keys};
    use sheet_app::{AppSettings, BackgroundMode, ThemeMode};
    use sheet_core::StatusRank;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "saga-seeker-tab2-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn build_rich_status_html(status_readonly: bool) -> Vec<u8> {
        let base = sheet_app::Session::create_blank_sheet_html(
            sheet_core::DEFAULT_MINIMAL_WEBP_ICON,
            &sheet_core::NewSheetInputs {
                character_id: "tab2-win".to_owned(),
                exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("blank sheet");
        let mut s = String::from_utf8(base).expect("utf8");
        let initial = [
            ("strength", "Strength", "筋力", "C"),
            ("endurance", "Endurance", "耐久力", "B"),
            ("intelligence", "Intelligence", "知力", "A"),
            ("mentalStrength", "Willpower", "精神力", "S"),
            ("agility", "Agility", "素早さ", "D"),
            ("luck", "Luck", "運", "E"),
        ];
        for (json_key, i18n_key, _label, rank) in initial {
            s = s.replace(
                &format!("\"{json_key}\": \"E\""),
                &format!("\"{json_key}\": \"{rank}\""),
            );
            let active = StatusRank::parse(rank).unwrap().active_count();
            let blocks = (0..6)
                .map(|i| {
                    if i < active {
                        "          <li class=\"active\"></li>"
                    } else {
                        "          <li></li>"
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let marker = format!("data-i18n-key=\"{i18n_key}\">");
            if let Some(pos) = s.find(&marker) {
                let ul_start = s[pos..].find("<ul class=\"parameter-block\">\n").unwrap()
                    + pos
                    + "<ul class=\"parameter-block\">\n".len();
                let ul_end = s[ul_start..].find("\n        </ul>").unwrap() + ul_start;
                s.replace_range(ul_start..ul_end, &blocks);
                let r_start = s[ul_end..].find("<span class=\"parameter-rank\">").unwrap()
                    + ul_end
                    + "<span class=\"parameter-rank\">".len();
                let r_end = s[r_start..].find("</span>").unwrap() + r_start;
                s.replace_range(r_start..r_end, rank);
            }
        }
        if status_readonly {
            let start = s.find("<ul id=\"abilities-value\">").unwrap();
            let close = s[start..].find("</ul>").unwrap() + start;
            s.replace_range(
                start..close + 5,
                "<ul id=\"abilities-value\"><li>mismatch</li></ul>",
            );
        }
        s.into_bytes()
    }

    fn send_key(window: &mut Window, key: &'static str, cx: &mut App) {
        let ks = Keystroke::parse(key).unwrap();
        window.dispatch_keystroke(ks.clone(), cx);
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
    }

    fn click_bounds(window: &mut Window, b: Bounds<Pixels>, cx: &mut App) {
        let pos = b.center();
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

    async fn pump(win: &AnyWindowHandle, cx: &mut AsyncApp) {
        win.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(70))
            .await;
    }

    async fn maybe_capture_png(out_name: &str, cx: &AsyncApp) {
        let Some(script) = std::env::var_os("SAGA_SEEKER_CAPTURE_SCRIPT") else {
            return;
        };
        let Some(out_dir) = std::env::var_os("SAGA_SEEKER_CAPTURE_DIR") else {
            return;
        };
        let script_str = script.to_string_lossy().into_owned();
        let out_path = PathBuf::from(out_dir)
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
                        V3_DESKTOP_WINDOW_TITLE,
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

    fn assert_aligned_wide(b: &StatusTestBounds, viewport_w: f32, tag: &str) {
        let card = b.card.expect("card bounds");
        let card_w = f32::from(card.size.width);
        assert!(
            card_w <= STATUS_EDITOR_MAX_WIDTH_PX + 2.0,
            "{tag}: card width {card_w} must stay <= {STATUS_EDITOR_MAX_WIDTH_PX}"
        );
        // Card centered inside viewport (allowing outer shell padding symmetry).
        let left_margin = f32::from(card.origin.x);
        let right_margin = viewport_w - f32::from(card.origin.x + card.size.width);
        assert!(
            (left_margin - right_margin).abs() <= 4.0,
            "{tag}: card not centered (left={left_margin}, right={right_margin})"
        );
        let ref_label_x = f32::from(b.row_labels[&0].origin.x);
        let ref_badge_x = f32::from(b.row_badges[&0].origin.x);
        let ref_cell_xs: Vec<f32> = (0..6)
            .map(|c| f32::from(b.row_cells[&(0, c)].origin.x))
            .collect();
        for r in 0..6 {
            let lbl = b.row_labels[&r];
            let bdg = b.row_badges[&r];
            let c0 = b.row_cells[&(r, 0)];
            assert!(
                (f32::from(lbl.origin.x) - ref_label_x).abs() <= 1.5,
                "{tag} row {r} label X drift"
            );
            assert!(
                (f32::from(bdg.origin.x) - ref_badge_x).abs() <= 1.5,
                "{tag} row {r} badge X drift"
            );
            let gap_lbl_to_bar0 = f32::from(c0.origin.x) - f32::from(lbl.origin.x + lbl.size.width);
            assert!(
                gap_lbl_to_bar0 <= 120.0,
                "{tag} row {r}: label->bar0 distance too wide ({gap_lbl_to_bar0}px)"
            );
            for c in 0..6 {
                let cell = b.row_cells[&(r, c)];
                assert!(
                    (f32::from(cell.origin.x) - ref_cell_xs[c]).abs() <= 1.5,
                    "{tag} row {r} col {c} X drift"
                );
                let h = f32::from(cell.size.height);
                assert!(
                    (44.0..=52.0).contains(&h),
                    "{tag} row {r} col {c}: cell height {h} outside 44..=52"
                );
                if c > 0 {
                    let prev = b.row_cells[&(r, c - 1)];
                    assert!(
                        f32::from(cell.origin.x)
                            >= f32::from(prev.origin.x + prev.size.width) - 0.5,
                        "{tag} row {r}: cells overlap"
                    );
                }
            }
        }
    }

    #[::core::prelude::v1::test]
    fn tab2_02_real_window_status_bars_bounds_click_keyboard_and_undo() {
        // Always-on CI checks (layout policy & helper invariants).
        assert_eq!(select_status_layout_mode(1280.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(1180.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(540.0), StatusLayoutMode::Narrow);
        assert!((44.0..=52.0).contains(&STATUS_CELL_HEIGHT_PX));

        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3-TAB2] CI_SKIPPED_REAL_WINDOW: tab2_02 real GPUI window status bar test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = unique_temp_dir("tab202");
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
                title: Some(V3_DESKTOP_WINDOW_TITLE.into()),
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
                        "tab2-win.html".to_owned(),
                        build_rich_status_html(false),
                        window,
                        cx,
                    )
                    .expect("open rich status html");
                    mw.state.select_tab(TabId::Status);
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump(&main_win, cx).await;

                // 1. Wide 1280x800 Light: verify alignment & capture AFTER screenshot.
                let b_wide = view.read_with(cx, |v, _| v.test_status_bounds.borrow().clone());
                assert!(b_wide.card.is_some(), "wide bounds");
                let vp_w = main_win.update(cx, |_, window, _| f32::from(window.viewport_size().width)).unwrap();
                assert_aligned_wide(&b_wide, vp_w, "wide-1280x800");
                maybe_capture_png("after-wide-1280x800-light.png", cx).await;

                // Helper checking Strength (row 0) Session + rendered snapshot, all 5 other rows,
                // dirty, Undo availability, and Redo availability (AUD-133).
                let assert_tab2_state = |cx: &AsyncApp,
                                         tag: &str,
                                         expected_str: StatusRank,
                                         expected_dirty: bool,
                                         expected_undo: bool,
                                         expected_redo: bool| {
                    let (sess_all, rendered, dirty, can_undo, can_redo) =
                        view.read_with(cx, |v, cx| {
                            let w = v.workspace.as_ref().unwrap().read(cx);
                            let all: Vec<Option<StatusRank>> = StatusField::ALL
                                .into_iter()
                                .map(|f| w.session().status_rank(f))
                                .collect();
                            (
                                all,
                                v.test_status_bounds.borrow().rendered_rows.clone(),
                                w.dirty(),
                                w.session().peek_undo_skill_slot_uids().is_some(),
                                w.session().peek_redo_skill_slot_uids().is_some(),
                            )
                        });
                    let expected_idx = STATUS_RANKS
                        .iter()
                        .position(|&r| r == expected_str)
                        .unwrap();
                    assert_eq!(sess_all[0], Some(expected_str), "{tag}: Strength session rank");
                    let r0 = &rendered[&0];
                    assert_eq!(r0.rank_badge_text, expected_str.as_str(), "{tag}: row 0 badge");
                    assert_eq!(r0.lit_count, expected_idx + 1, "{tag}: row 0 lit_count");
                    assert_eq!(r0.selected_idx, Some(expected_idx), "{tag}: row 0 selected_idx");
                    let other_expected = [
                        (1usize, StatusRank::B),
                        (2, StatusRank::A),
                        (3, StatusRank::S),
                        (4, StatusRank::D),
                        (5, StatusRank::E),
                    ];
                    for (idx, er) in other_expected {
                        let eidx = STATUS_RANKS.iter().position(|&r| r == er).unwrap();
                        assert_eq!(sess_all[idx], Some(er), "{tag}: row {idx} session unchanged");
                        let rr = &rendered[&idx];
                        assert_eq!(rr.rank_badge_text, er.as_str(), "{tag}: row {idx} badge unchanged");
                        assert_eq!(rr.lit_count, eidx + 1, "{tag}: row {idx} lit_count unchanged");
                        assert_eq!(rr.selected_idx, Some(eidx), "{tag}: row {idx} selected_idx unchanged");
                    }
                    assert_eq!(dirty, expected_dirty, "{tag}: dirty");
                    assert_eq!(can_undo, expected_undo, "{tag}: can_undo");
                    assert_eq!(can_redo, expected_redo, "{tag}: can_redo");
                };

                // Initial baseline: Strength=C, clean, no Undo/Redo.
                assert_tab2_state(cx, "initial-C", StatusRank::C, false, false, false);

                // 2. Real mouse click on Strength -> S (single click = exactly 1 history entry).
                let s_cell = b_wide.row_cells[&(0, 5)];
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, s_cell, cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let gen_after_s = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).generation()
                });
                assert_tab2_state(cx, "click-S", StatusRank::S, true, true, false);

                // Click same S cell again -> no-op (generation & rendered state unchanged).
                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, s_cell, cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let gen_after_noop = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).generation()
                });
                assert_eq!(gen_after_noop, gen_after_s, "same-rank click must be a no-op");
                assert_tab2_state(cx, "reclick-S-noop", StatusRank::S, true, true, false);

                // Single Ctrl+Z must revert Strength directly from S back to C (no double event).
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-z", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "ctrl-z-C", StatusRank::C, false, false, true);

                // AUD-133: Single Ctrl+Y (Redo) must restore Strength to S across Session + painted row.
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-y", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "ctrl-y-S", StatusRank::S, true, true, false);

                // Restore prerequisite back to initial C before Step 3 (keyboard tests).
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-z", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "restore-C", StatusRank::C, false, false, true);

                // 3. Real keyboard on Strength row: Right -> B, End -> S, Home -> E, Left clamp -> E, Tab -> Endurance -> Right -> A.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh0 = view.read(cx).status_row_focuses[0].clone();
                        window.focus(&fh0, cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "right", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).session().status_rank(StatusField::Strength)),
                    Some(StatusRank::B)
                );
                main_win
                    .update(cx, |_, window, cx| send_key(window, "end", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).session().status_rank(StatusField::Strength)),
                    Some(StatusRank::S)
                );
                main_win
                    .update(cx, |_, window, cx| send_key(window, "home", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).session().status_rank(StatusField::Strength)),
                    Some(StatusRank::E)
                );
                let gen_e = view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).generation());
                main_win
                    .update(cx, |_, window, cx| send_key(window, "left", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).generation()),
                    gen_e,
                    "left at E must clamp with no history change"
                );
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "tab", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let row1_focused = main_win
                    .update(cx, |_, window, cx| {
                        view.read(cx).status_row_focuses[1].is_focused(window)
                    })
                    .unwrap();
                assert!(row1_focused, "Tab must advance focus from row 0 to row 1");
                main_win
                    .update(cx, |_, window, cx| send_key(window, "right", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).session().status_rank(StatusField::Endurance)),
                    Some(StatusRank::A)
                );
                // Undo twice to restore initial C/B before theme screenshots.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-z", cx);
                        send_key(window, "ctrl-z", cx);
                        send_key(window, "ctrl-z", cx);
                        send_key(window, "ctrl-z", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).session().status_rank(StatusField::Strength)),
                    Some(StatusRank::C)
                );

                // 4. Dark & HighContrast wide screenshots with focus ring visible on row 0.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Dark
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                        let fh0 = view.read(cx).status_row_focuses[0].clone();
                        window.focus(&fh0, cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                maybe_capture_png("after-wide-1280x800-dark.png", cx).await;

                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // HighContrast
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                        let fh0 = view.read(cx).status_row_focuses[0].clone();
                        window.focus(&fh0, cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                maybe_capture_png("after-wide-1280x800-hc.png", cx).await;

                // Restore Light for normal 1180x800 & narrow 540x720 checks.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Light
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                        window.resize(size(px(1180.0), px(800.0)));
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (b_norm, vp_norm) = main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        (
                            v.test_status_bounds.borrow().clone(),
                            f32::from(window.viewport_size().width),
                        )
                    })
                    .unwrap();
                assert_aligned_wide(&b_norm, vp_norm, "normal-1180x800");

                // 5. Narrow 540x720: stacked layout, single-row E..S bars, zero overflow.
                main_win
                    .update(cx, |_, window, _| {
                        window.resize(size(px(540.0), px(720.0)));
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (b_narrow, vp_narrow) = main_win
                    .update(cx, |_, window, cx| {
                        let v = view.read(cx);
                        (
                            v.test_status_bounds.borrow().clone(),
                            f32::from(window.viewport_size().width),
                        )
                    })
                    .unwrap();
                for r in 0..6 {
                    let lbl = b_narrow.row_labels[&r];
                    let c0 = b_narrow.row_cells[&(r, 0)];
                    assert!(
                        f32::from(c0.origin.y) >= f32::from(lbl.origin.y + lbl.size.height) - 1.0,
                        "narrow row {r}: bars must stack below label"
                    );
                    for c in 0..6 {
                        let cell = b_narrow.row_cells[&(r, c)];
                        assert!(
                            f32::from(cell.origin.x + cell.size.width) <= vp_narrow + 1.0,
                            "narrow row {r} col {c}: overflows viewport"
                        );
                        if c > 0 {
                            let prev = b_narrow.row_cells[&(r, c - 1)];
                            assert!(
                                f32::from(cell.origin.x) > f32::from(prev.origin.x),
                                "narrow row {r}: bars must remain left-to-right E..S"
                            );
                        }
                    }
                }
                maybe_capture_png("after-narrow-540x720-light.png", cx).await;

                // 6. Read-only status sheet rejects real mouse click & keyboard with zero mutation,
                //    zero last_error pollution, preserves focus traversal, exposes a11y reason,
                //    and keeps other sections editable (AUD-134).
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.open_sheet_from_bytes(
                                "tab2-ro.html".to_owned(),
                                build_rich_status_html(true),
                                window,
                                cx,
                            )
                            .expect("open readonly status html");
                            v.state.select_tab(TabId::Status);
                        });
                        window.resize(size(px(1180.0), px(800.0)));
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (ro_gen0, ro_cell, ro_rank0, ro_err0, ro_rendered0) =
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        let src = v.test_status_bounds.borrow();
                        (
                            w.generation(),
                            src.row_cells[&(0, 5)],
                            w.session().status_rank(StatusField::Strength),
                            w.last_error().cloned(),
                            src.rendered_rows[&0].clone(),
                        )
                    });
                assert!(ro_err0.is_none());
                assert!(!ro_rendered0.editable);
                assert!(ro_rendered0.aria_group_label.contains("読取専用"));
                assert!(ro_rendered0.aria_group_description.contains("読取専用"));

                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, ro_cell, cx);
                        send_key(window, "left", cx);
                        send_key(window, "right", cx);
                        send_key(window, "home", cx);
                        send_key(window, "end", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (ro_gen1, ro_rank1, ro_dirty, ro_err1, ro_undo, ro_redo) =
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        (
                            w.generation(),
                            w.session().status_rank(StatusField::Strength),
                            w.dirty(),
                            w.last_error().cloned(),
                            w.session().peek_undo_skill_slot_uids().is_some(),
                            w.session().peek_redo_skill_slot_uids().is_some(),
                        )
                    });
                assert_eq!(ro_gen1, ro_gen0, "read-only status must ignore click & keys");
                assert_eq!(ro_rank1, ro_rank0);
                assert!(!ro_dirty);
                assert!(!ro_undo);
                assert!(!ro_redo);
                assert!(
                    ro_err1.is_none(),
                    "AUD-134: read-only status click/keys must not populate last_error"
                );

                // Tab traversal MUST still work when status is read-only.
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "tab", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let ro_row1_focused = main_win
                    .update(cx, |_, window, cx| {
                        view.read(cx).status_row_focuses[1].is_focused(window)
                    })
                    .unwrap();
                assert!(ro_row1_focused, "AUD-134: Tab must still traverse read-only rows");

                // Another section (Name) MUST remain editable on the same status-only read-only sheet.
                view.update(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().update(cx, |w, cx| {
                        w.edit_name("読取専用ステータスでも名前編集可").unwrap();
                        cx.notify();
                    });
                    assert_eq!(
                        v.workspace.as_ref().unwrap().read(cx).session().name_value(),
                        Some("読取専用ステータスでも名前編集可")
                    );
                });

                println!(
                    "[R4-G3-TAB2] real-window Tab 2 wide/normal/narrow bounds + click + keyboard + Undo/Redo + readonly PASS"
                );
                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "tab2_02 real-window test must complete"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
