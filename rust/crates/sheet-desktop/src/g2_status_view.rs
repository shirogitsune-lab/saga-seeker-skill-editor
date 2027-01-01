// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! GPUI Kit view for Tab 2 (legacy-style 6 vertical status dropdowns, UI-STATUS-03).
//!
//! Matches the published Python/Qt v2.3.0 status editor layout:
//! - Vertical 6 rows (`筋力`..`運`) inside an outer card that hugs the 6 rows
//!   (wrapped in a scroll host in `MainWindow::render`, never stretched to the window bottom).
//! - Fixed-width left label column (`88px`) paired with a full-width E..S `Select` dropdown
//!   directly to its right (current rank shown on the left inside the trigger).
//! - Automatically stacks label over dropdown below `420px` so narrow/high-DPI viewports
//!   never clip labels or controls.
//! - Uses GPUI Kit `Select` natively (`Space`/`Enter`/`Up`/`Down`/`Escape` + focus return +
//!   automatic above-trigger popup flipping when bottom room is limited).

#[cfg(test)]
use std::collections::BTreeMap;

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{Sizable, Size, label::Label, select::Select},
    *,
};
use sheet_core::StatusField;

use crate::MainWindow;
use crate::g2_status::{
    STATUS_LABEL_WIDTH_PX, STATUS_SELECT_HEIGHT_PX, StatusLayoutMode,
    build_status_row_model_with_reason, select_status_layout_mode,
};
use crate::shell::TabId;
use crate::theme::ThemePalette;

/// Snapshot of rendered Tab 2 dropdown row state recorded during `render_status_tab`.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedStatusRowSnapshot {
    pub display_text: &'static str,
    pub selected_index: Option<usize>,
    pub editable: bool,
    pub aria_label: String,
    pub aria_description: String,
}

/// Recorded rendered bounds & painted row snapshots for `tab2_02` geometry & real-event checks.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub(crate) struct StatusTestBounds {
    pub card: Option<Bounds<Pixels>>,
    pub row_labels: BTreeMap<usize, Bounds<Pixels>>,
    pub row_selects: BTreeMap<usize, Bounds<Pixels>>,
    pub row_containers: BTreeMap<usize, Bounds<Pixels>>,
    pub rendered_rows: BTreeMap<usize, RenderedStatusRowSnapshot>,
}

impl MainWindow {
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
        let is_wide = select_status_layout_mode(viewport_width) == StatusLayoutMode::Wide;

        let mut rows = div()
            .id("status-dropdown-rows")
            .w_full()
            .flex()
            .flex_col()
            .gap_2p5();

        if !editable {
            rows = rows.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .pb_1()
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .when(hc, |d| d.border_2())
                            .when(!hc, |d| d.border_1())
                            .border_color(pal.status_warning)
                            .text_sm()
                            .font_bold()
                            .text_color(pal.status_warning)
                            .child(Label::new("[読取専用]")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new(
                                readonly_reason
                                    .unwrap_or("ステータス区画は構造保護のため読取専用です。"),
                            )),
                    ),
            );
        }

        for (row_idx, field) in StatusField::ALL.into_iter().enumerate() {
            let current = w.session().status_rank(field);
            let model =
                build_status_row_model_with_reason(field, current, editable, readonly_reason);

            #[cfg(test)]
            {
                self.test_status_bounds.borrow_mut().rendered_rows.insert(
                    row_idx,
                    RenderedStatusRowSnapshot {
                        display_text: model.display_text,
                        selected_index: model.selected_index,
                        editable: model.editable,
                        aria_label: model.aria_label.clone(),
                        aria_description: model.aria_description.clone(),
                    },
                );
            }

            let label_el = div()
                .when(is_wide, |d| {
                    d.w(px(STATUS_LABEL_WIDTH_PX)).flex_shrink_0()
                })
                .when(!is_wide, |d| d.w_full())
                .text_base()
                .font_semibold()
                .text_color(pal.foreground)
                .child(Label::new(model.label));

            let select_el = Select::new(&self.status_selects[row_idx])
                .id((ElementId::from("status-select"), field.json_key()))
                .w_full()
                .h(px(STATUS_SELECT_HEIGHT_PX))
                .with_size(Size::Large)
                .text_base()
                .bg(pal.inner_bg)
                .text_color(pal.foreground)
                .border_color(pal.border)
                .when(hc, |s| s.border_2())
                .placeholder("未設定")
                .disabled(!editable)
                .accessibility_label(model.aria_label.clone());

            let select_host = div()
                .relative()
                .when(is_wide, |d| d.flex_1().min_w_0())
                .when(!is_wide, |d| d.w_full().min_w_0())
                .child(self.wrap_status_select_bounds(row_idx, select_el))
                // `gpui-kit` is built with `default-features = false` (no `assets` feature), so
                // `Select`'s bundled SVG chevron renders blank; draw a lightweight text chevron
                // without modifying Cargo.toml/Cargo.lock. No `.id`/mouse handler so clicks pass
                // straight through to `Select`.
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_3()
                        .flex()
                        .items_center()
                        .text_sm()
                        .text_color(if editable {
                            pal.foreground
                        } else {
                            pal.muted
                        })
                        .child("▾"),
                );

            // Keep read-only rows focusable for Tab browsing & screen-reader reason exposure
            // (gpui 0.3.0 has no aria_disabled/aria_readonly; AUD-134).
            let row_el = div()
                .id((ElementId::from("status-row"), field.json_key()))
                .w_full()
                .when(!editable, |d| {
                    let fh = self.status_row_focuses[row_idx].clone();
                    d.track_focus(&fh)
                        .role(Role::Group)
                        .aria_label(model.aria_label)
                        .aria_description(model.aria_description)
                })
                .when(is_wide, |d| {
                    d.flex().flex_row().items_center().gap_3()
                })
                .when(!is_wide, |d| d.flex().flex_col().gap_1())
                .child(self.wrap_status_label_bounds(row_idx, label_el, is_wide))
                .child(select_host);

            rows = rows.child(self.wrap_status_row_bounds(row_idx, row_el));
        }

        div()
            .id("status-tab-body")
            .w_full()
            .flex()
            .flex_col()
            .child(rows)
    }

    #[cfg(not(test))]
    pub(crate) fn wrap_status_card_bounds<E: IntoElement>(&self, el: E) -> E {
        el
    }
    #[cfg(test)]
    pub(crate) fn wrap_status_card_bounds<E: IntoElement>(&self, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .w_full()
            .flex_shrink_0()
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
    fn wrap_status_label_bounds<E: IntoElement>(
        &self,
        _row_idx: usize,
        el: E,
        _is_wide: bool,
    ) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_label_bounds<E: IntoElement>(
        &self,
        row_idx: usize,
        el: E,
        is_wide: bool,
    ) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .when(is_wide, |d| {
                d.w(px(STATUS_LABEL_WIDTH_PX)).flex_shrink_0()
            })
            .when(!is_wide, |d| d.w_full())
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_labels.insert(row_idx, b);
                }
            })
            .child(el)
    }

    #[cfg(not(test))]
    fn wrap_status_select_bounds<E: IntoElement>(&self, _row_idx: usize, el: E) -> E {
        el
    }
    #[cfg(test)]
    fn wrap_status_select_bounds<E: IntoElement>(&self, row_idx: usize, el: E) -> impl IntoElement {
        let store = self.test_status_bounds.clone();
        div()
            .w_full()
            .min_w_0()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(b) = bounds.first().copied() {
                    store.borrow_mut().row_selects.insert(row_idx, b);
                }
            })
            .child(el)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::g2_status::STATUS_RANKS;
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
            .timer(std::time::Duration::from_millis(80))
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

    fn assert_legacy_layout(b: &StatusTestBounds, vp_w: f32, vp_h: f32, tag: &str) {
        let card = b.card.expect("card bounds");
        let card_w = f32::from(card.size.width);
        let card_h = f32::from(card.size.height);
        assert!(
            card_h < vp_h * 0.65,
            "{tag}: outer panel must hug 6 rows (card_h={card_h}, vp_h={vp_h})"
        );
        let ref_lbl_x = f32::from(b.row_labels[&0].origin.x);
        let ref_sel_x = f32::from(b.row_selects[&0].origin.x);
        for r in 0..6 {
            let lbl = b.row_labels[&r];
            let sel = b.row_selects[&r];
            assert!(
                (f32::from(lbl.origin.x) - ref_lbl_x).abs() <= 1.5,
                "{tag} row {r}: label X drift"
            );
            assert!(
                (f32::from(sel.origin.x) - ref_sel_x).abs() <= 1.5,
                "{tag} row {r}: select X drift"
            );
            assert!(
                f32::from(sel.origin.x) > f32::from(lbl.origin.x + lbl.size.width),
                "{tag} row {r}: select must sit directly to the right of label"
            );
            assert!(
                f32::from(sel.size.width) > card_w * 0.70,
                "{tag} row {r}: select must fill available horizontal width (sel_w={}, card_w={card_w})",
                f32::from(sel.size.width)
            );
            assert!(
                f32::from(sel.origin.x + sel.size.width) <= vp_w + 1.0,
                "{tag} row {r}: select overflows viewport"
            );
            assert!(
                f32::from(sel.size.height) >= 34.0,
                "{tag} row {r}: select height too small ({})",
                f32::from(sel.size.height)
            );
        }
    }

    #[::core::prelude::v1::test]
    fn tab2_02_real_window_status_dropdown_expand_select_esc_undo_readonly_and_bottom_popup() {
        // Always-on CI checks (layout policy & constants).
        assert_eq!(select_status_layout_mode(1280.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(540.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(419.0), StatusLayoutMode::Narrow);
        assert!((34.0..=44.0).contains(&STATUS_SELECT_HEIGHT_PX));

        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[UI-STATUS-03] CI_SKIPPED_REAL_WINDOW: tab2_02 real GPUI window status dropdown test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = unique_temp_dir("tab202-dropdown");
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

                // 1. Standard wide 1280x800 Light: tight card height + full-width dropdowns.
                let (b_wide, vp_w, vp_h) = main_win
                    .update(cx, |_, window, cx| {
                        let s = window.viewport_size();
                        (
                            view.read(cx).test_status_bounds.borrow().clone(),
                            f32::from(s.width),
                            f32::from(s.height),
                        )
                    })
                    .unwrap();
                assert_legacy_layout(&b_wide, vp_w, vp_h, "light-1280x800");
                maybe_capture_png("after-wide-1280x800-light.png", cx).await;

                let assert_tab2_state = |cx: &AsyncApp,
                                         tag: &str,
                                         expected_str: StatusRank,
                                         expected_dirty: bool,
                                         expected_undo: bool,
                                         expected_redo: bool| {
                    let (sess_all, sel_all, rendered, dirty, can_undo, can_redo) =
                        view.read_with(cx, |v, cx| {
                            let w = v.workspace.as_ref().unwrap().read(cx);
                            let all: Vec<Option<StatusRank>> = StatusField::ALL
                                .into_iter()
                                .map(|f| w.session().status_rank(f))
                                .collect();
                            let sels: Vec<Option<StatusRank>> = (0..6)
                                .map(|i| v.status_selects[i].read(cx).selected_value().copied())
                                .collect();
                            (
                                all,
                                sels,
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
                    assert_eq!(sess_all[0], Some(expected_str), "{tag}: row 0 session");
                    assert_eq!(sel_all[0], Some(expected_str), "{tag}: row 0 select state");
                    assert_eq!(rendered[&0].display_text, expected_str.as_str(), "{tag}: row 0 text");
                    assert_eq!(rendered[&0].selected_index, Some(expected_idx), "{tag}: row 0 idx");
                    for (idx, er) in [
                        (1usize, StatusRank::B),
                        (2, StatusRank::A),
                        (3, StatusRank::S),
                        (4, StatusRank::D),
                        (5, StatusRank::E),
                    ] {
                        assert_eq!(sess_all[idx], Some(er), "{tag}: row {idx} session");
                        assert_eq!(sel_all[idx], Some(er), "{tag}: row {idx} select state");
                        assert_eq!(rendered[&idx].display_text, er.as_str(), "{tag}: row {idx} text");
                    }
                    assert_eq!(dirty, expected_dirty, "{tag}: dirty");
                    assert_eq!(can_undo, expected_undo, "{tag}: can_undo");
                    assert_eq!(can_redo, expected_redo, "{tag}: can_redo");
                };

                assert_tab2_state(cx, "initial-C", StatusRank::C, false, false, false);

                // 2. Click Strength dropdown (row 0, initial index 2 = C), press Down 3x (B->A->S), Enter!
                let sel0_trigger_fh = view.read_with(cx, |v, cx| v.status_selects[0].read(cx).focus_handle(cx));
                let sel0_bounds = b_wide.row_selects[&0];
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, sel0_bounds, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                let sel0_open_fh = view.read_with(cx, |v, cx| v.status_selects[0].read(cx).focus_handle(cx));
                assert_ne!(
                    sel0_open_fh, sel0_trigger_fh,
                    "clicking Strength dropdown must open popup and transfer focus to list"
                );
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "down", cx);
                        send_key(window, "down", cx);
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "select-S", StatusRank::S, true, true, false);
                let gen_after_s = view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).generation());

                // 3. Re-open Strength dropdown and confirm same value S -> zero new Undo entry / generation.
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, sel0_bounds, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "enter", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                let gen_after_same = view.read_with(cx, |v, cx| v.workspace.as_ref().unwrap().read(cx).generation());
                assert_eq!(gen_after_same, gen_after_s, "same-rank selection must be a no-op");
                assert_tab2_state(cx, "reselect-S-noop", StatusRank::S, true, true, false);

                // 4. Open dropdown, move Down/Up, press Escape -> popup closes, value unchanged, focus returned to trigger.
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, sel0_bounds, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "up", cx);
                        send_key(window, "escape", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "escape-keeps-S", StatusRank::S, true, true, false);
                let closed_fh_focused = main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).status_selects[0].read(cx).focus_handle(cx);
                        fh == sel0_trigger_fh && fh.is_focused(window)
                    })
                    .unwrap();
                assert!(closed_fh_focused, "Escape must close popup and return focus to trigger");

                // 5. Undo (Ctrl+Z -> C) and Redo (Ctrl+Y -> S) sync SelectState + Session + rendered snapshot.
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-z", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "ctrl-z-C", StatusRank::C, false, false, true);
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-y", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "ctrl-y-S", StatusRank::S, true, true, false);
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-z", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_tab2_state(cx, "restore-C", StatusRank::C, false, false, true);

                // 6. Bottom row (Luck, row 5) popup opens cleanly in normal 1280x800 AND compact 1280x420.
                let sel5_trigger_fh = view.read_with(cx, |v, cx| v.status_selects[5].read(cx).focus_handle(cx));
                let sel5_bounds = b_wide.row_selects[&5];
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, sel5_bounds, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                let sel5_open_fh = view.read_with(cx, |v, cx| v.status_selects[5].read(cx).focus_handle(cx));
                assert_ne!(sel5_open_fh, sel5_trigger_fh, "Luck dropdown must open popup");
                maybe_capture_png("after-popup-luck-1280x800-light.png", cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "escape", cx))
                    .unwrap();
                pump(&main_win, cx).await;

                // Compact height 1280x560: Luck trigger stays visible near the bottom edge so the
                // popup flips above the trigger and remains selectable without clipping.
                main_win
                    .update(cx, |_, window, _| window.resize(size(px(1280.0), px(560.0))))
                    .unwrap();
                pump(&main_win, cx).await;
                pump(&main_win, cx).await;
                let (sel5_compact, compact_vp_h) = main_win
                    .update(cx, |_, window, cx| {
                        (
                            view.read(cx).test_status_bounds.borrow().row_selects[&5],
                            f32::from(window.viewport_size().height),
                        )
                    })
                    .unwrap();
                assert!(
                    f32::from(sel5_compact.origin.y + sel5_compact.size.height) <= compact_vp_h,
                    "Luck trigger must remain inside 560px compact viewport (bottom={}, vp_h={compact_vp_h})",
                    f32::from(sel5_compact.origin.y + sel5_compact.size.height)
                );
                main_win
                    .update(cx, |_, window, cx| {
                        window.focus(&sel5_trigger_fh, cx);
                        send_key(window, "space", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                pump(&main_win, cx).await;
                let sel5_compact_open = view.read_with(cx, |v, cx| v.status_selects[5].read(cx).focus_handle(cx));
                assert_ne!(
                    sel5_compact_open, sel5_trigger_fh,
                    "Luck dropdown must open via Space on compact height (sel5={sel5_compact:?}, vp_h={compact_vp_h})"
                );
                maybe_capture_png("after-popup-luck-compact-1280x560-light.png", cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "escape", cx))
                    .unwrap();
                pump(&main_win, cx).await;

                // 7. Dark & HighContrast wide 1280x800 screenshots + Maximized-equivalent 1920x1034.
                main_win
                    .update(cx, |_, window, cx| {
                        window.resize(size(px(1280.0), px(800.0)));
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Dark
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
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
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                maybe_capture_png("after-wide-1280x800-hc.png", cx).await;

                // Back to Light @ 1920x1034 (verify card still hugs 6 rows, never stretches!).
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.state.cycle_theme(&v.settings_store); // Light
                            crate::sync_gpui_theme(v.state.settings().theme, Some(window), cx);
                            cx.notify();
                        });
                        window.resize(size(px(1920.0), px(1034.0)));
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (b_max, max_w, max_h) = main_win
                    .update(cx, |_, window, cx| {
                        let s = window.viewport_size();
                        (
                            view.read(cx).test_status_bounds.borrow().clone(),
                            f32::from(s.width),
                            f32::from(s.height),
                        )
                    })
                    .unwrap();
                assert_legacy_layout(&b_max, max_w, max_h, "light-1920x1034");
                maybe_capture_png("after-maximized-1920x1034-light.png", cx).await;

                // 8. Narrow 540x720 (stays horizontal label + dropdown) & ultra-narrow 400x640 (stacked).
                main_win
                    .update(cx, |_, window, _| window.resize(size(px(540.0), px(720.0))))
                    .unwrap();
                pump(&main_win, cx).await;
                let (b_540, w540, h540) = main_win
                    .update(cx, |_, window, cx| {
                        let s = window.viewport_size();
                        (
                            view.read(cx).test_status_bounds.borrow().clone(),
                            f32::from(s.width),
                            f32::from(s.height),
                        )
                    })
                    .unwrap();
                assert!(f32::from(b_540.card.unwrap().size.height) < h540 * 0.65);
                for r in 0..6 {
                    let sel = b_540.row_selects[&r];
                    assert!(
                        f32::from(sel.origin.x + sel.size.width) <= w540 + 1.0,
                        "540px row {r}: select overflows viewport"
                    );
                }
                maybe_capture_png("after-narrow-540x720-light.png", cx).await;

                main_win
                    .update(cx, |_, window, _| window.resize(size(px(400.0), px(640.0))))
                    .unwrap();
                pump(&main_win, cx).await;
                let (b_400, w400) = main_win
                    .update(cx, |_, window, cx| {
                        (
                            view.read(cx).test_status_bounds.borrow().clone(),
                            f32::from(window.viewport_size().width),
                        )
                    })
                    .unwrap();
                for r in 0..6 {
                    let lbl = b_400.row_labels[&r];
                    let sel = b_400.row_selects[&r];
                    assert!(
                        f32::from(sel.origin.y) >= f32::from(lbl.origin.y + lbl.size.height) - 1.0,
                        "400px row {r}: select must stack below label"
                    );
                    assert!(
                        f32::from(sel.origin.x + sel.size.width) <= w400 + 1.0,
                        "400px row {r}: select overflows viewport"
                    );
                }

                // 9. Read-only status sheet (AUD-134): disabled select stays closed, zero error pollution,
                //    Tab traversal works, other sections stay editable.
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
                        window.resize(size(px(1280.0), px(800.0)));
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (ro_gen0, ro_sel_b, ro_rank0, ro_err0, ro_rendered0, ro_fh0) =
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        let src = v.test_status_bounds.borrow();
                        (
                            w.generation(),
                            src.row_selects[&0],
                            w.session().status_rank(StatusField::Strength),
                            w.last_error().cloned(),
                            src.rendered_rows[&0].clone(),
                            v.status_selects[0].read(cx).focus_handle(cx),
                        )
                    });
                assert!(ro_err0.is_none());
                assert!(!ro_rendered0.editable);
                assert!(ro_rendered0.aria_label.contains("読取専用"));
                assert!(ro_rendered0.aria_description.contains("読取専用"));

                main_win
                    .update(cx, |_, window, cx| {
                        click_bounds(window, ro_sel_b, cx);
                        send_key(window, "space", cx);
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let (ro_gen1, ro_rank1, ro_dirty, ro_err1, ro_fh1, ro_undo, ro_redo) =
                    view.read_with(cx, |v, cx| {
                        let w = v.workspace.as_ref().unwrap().read(cx);
                        (
                            w.generation(),
                            w.session().status_rank(StatusField::Strength),
                            w.dirty(),
                            w.last_error().cloned(),
                            v.status_selects[0].read(cx).focus_handle(cx),
                            w.session().peek_undo_skill_slot_uids().is_some(),
                            w.session().peek_redo_skill_slot_uids().is_some(),
                        )
                    });
                assert_eq!(ro_fh1, ro_fh0, "read-only disabled select must NOT open popup");
                assert_eq!(ro_gen1, ro_gen0);
                assert_eq!(ro_rank1, ro_rank0);
                assert!(!ro_dirty);
                assert!(!ro_undo);
                assert!(!ro_redo);
                assert!(ro_err1.is_none());

                // Tab traversal across read-only rows MUST remain intact.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = view.read(cx).status_row_focuses[0].clone();
                        window.focus(&fh, cx);
                        send_key(window, "tab", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let ro_row1_focused = main_win
                    .update(cx, |_, window, cx| {
                        view.read(cx).status_row_focuses[1].is_focused(window)
                    })
                    .unwrap();
                assert!(ro_row1_focused, "AUD-134: Tab must traverse read-only status rows");

                // Another section (Name) MUST remain editable.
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

                done_flag.store(true, Ordering::Release);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(done.load(Ordering::Acquire), "tab2_02 real-window test did not finish");
    }
}
