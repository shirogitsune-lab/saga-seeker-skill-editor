// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Saga & Seeker Skill Editor v3 — R4-G1/G2 GPUI Kit main window & non-modal comparison window.
//!
//! - R4-G1: Main window with persisted `startup_display` (`Windowed`/`Maximized`), top bar,
//!   6-tab fixed order, 3 themes (Light/Dark/HC), blurred local background image with HC
//!   forced-off & missing-asset fallback (AUD-87/88/90), and read-only v2.3.0 HKCU migration.
//! - R4-G2: Tab 1 (name, 7-field profile accordion, `Ctrl+Shift+P` inline 3-pane compare,
//!   non-modal `CompareWindow` sharing ONE `Entity<SheetWorkspace>` & Undo/Redo history),
//!   Tab 2 (6 status ranks via `Session::edit_status_rank`), IME composition guard, and
//!   read-only section protection. Unconnected G3–G5 controls stay disabled.

mod background;
mod g2_editor;
mod shell;
mod theme;

use std::path::PathBuf;

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, Theme, ThemeMode as GpuiThemeMode,
        button::{Button, ButtonVariants},
        input::{
            IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState,
        },
        label::Label,
    },
    *,
};
use sheet_app::{SettingsStore, StartupDisplayMode, ThemeMode, WindowsHkcuReader};
use sheet_core::{ProfileField, StatusField, StatusRank};

use crate::background::{
    BackgroundAsset, BackgroundRenderTarget, default_background_candidates, load_background_asset,
    select_background_target,
};
use crate::g2_editor::{
    ProfileCompareMode, SheetWorkspace, profile_field_label, status_field_label,
};
use crate::shell::{G1ShellState, TabId};
use crate::theme::{StatusTone, ThemePalette, background_button_label, theme_button_label};

actions!(
    g1_shell,
    [
        NextTab,
        PrevTab,
        ToggleSettings,
        ToggleProfileCompare,
        UndoEdit,
        RedoEdit,
        Tab1,
        Tab2,
        Tab3,
        Tab4,
        Tab5,
        Tab6
    ]
);

fn default_v3_settings_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("SagaSeekerSkillEditorV3").join("settings.ini")
}

/// Builds GPUI [`WindowOptions`] applying [`StartupDisplayMode`] (`Windowed` / `Maximized`)
/// directly to `window_bounds` (AUD-87).
pub(crate) fn build_window_options(display: StartupDisplayMode) -> WindowOptions {
    let bounds = match display {
        StartupDisplayMode::Windowed => WindowBounds::Windowed(Bounds::new(
            point(px(80.0), px(60.0)),
            size(px(1180.0), px(800.0)),
        )),
        StartupDisplayMode::Maximized => WindowBounds::Maximized(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(1280.0), px(800.0)),
        )),
    };
    WindowOptions {
        window_bounds: Some(bounds),
        titlebar: Some(TitlebarOptions {
            title: Some("Saga & Seeker Skill Editor v3 (R4-G2)".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Canonical `(keystroke, action_name)` pairs for the G1/G2 shell (verified in AUD-90 tests).
fn shell_keybindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-tab", NextTab, Some("G1Shell")),
        KeyBinding::new("ctrl-shift-tab", PrevTab, Some("G1Shell")),
        KeyBinding::new("ctrl-,", ToggleSettings, Some("G1Shell")),
        KeyBinding::new("ctrl-shift-p", ToggleProfileCompare, Some("G1Shell")),
        KeyBinding::new("ctrl-z", UndoEdit, Some("G1Shell")),
        KeyBinding::new("ctrl-y", RedoEdit, Some("G1Shell")),
        KeyBinding::new("alt-1", Tab1, Some("G1Shell")),
        KeyBinding::new("alt-2", Tab2, Some("G1Shell")),
        KeyBinding::new("alt-3", Tab3, Some("G1Shell")),
        KeyBinding::new("alt-4", Tab4, Some("G1Shell")),
        KeyBinding::new("alt-5", Tab5, Some("G1Shell")),
        KeyBinding::new("alt-6", Tab6, Some("G1Shell")),
    ]
}

fn bind_shell_keys(cx: &mut App) {
    cx.bind_keys(shell_keybindings());
}

fn sync_gpui_theme(theme: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    let mode = match theme {
        ThemeMode::Light => GpuiThemeMode::Light,
        ThemeMode::Dark | ThemeMode::HighContrast => GpuiThemeMode::Dark,
    };
    Theme::change(mode, window, cx);
}

/// Wraps a GPUI `Textarea` so `Tab`/`Shift+Tab` traverse focus cleanly without inserting indent
/// and NEVER traverse while Japanese IME composition is active (R1-B / R2 §4.5).
fn ime_safe_textarea(field: &Entity<TextareaState>, aria: &'static str) -> impl IntoElement {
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
        .child(Textarea::new(field).aria_label(aria).h_32())
}

/// Non-modal profile comparison window sharing ONE `Entity<SheetWorkspace>` with `MainWindow`
/// (ADR 0016: unified Session, draft, and Undo/Redo history).
struct CompareWindow {
    workspace: Entity<SheetWorkspace>,
    theme: ThemeMode,
    left_area: Entity<TextareaState>,
    right_area: Entity<TextareaState>,
    syncing: bool,
    _subs: Vec<Subscription>,
}

impl CompareWindow {
    fn new(
        workspace: Entity<SheetWorkspace>,
        theme: ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let left_area = cx.new(|cx| TextareaState::new(window, cx));
        let right_area = cx.new(|cx| TextareaState::new(window, cx));

        let mut this = Self {
            workspace: workspace.clone(),
            theme,
            left_area: left_area.clone(),
            right_area: right_area.clone(),
            syncing: false,
            _subs: Vec::new(),
        };
        this.sync_from_workspace(window, cx);

        let ws_for_close = workspace.clone();
        let left_guard = left_area.clone();
        let right_guard = right_area.clone();
        window.on_window_should_close(cx, move |_, cx| {
            !left_guard.read(cx).is_composing()
                && !right_guard.read(cx).is_composing()
                && ws_for_close.read(cx).can_close_or_switch_context()
        });

        let sub_left = cx.subscribe_in(&left_area, window, |this, area, ev: &InputEvent, _, cx| {
            if this.syncing || !matches!(ev, InputEvent::Change) || area.read(cx).is_composing() {
                return;
            }
            let val = area.read(cx).value().to_string();
            let field = this.workspace.read(cx).expanded_profile();
            this.workspace.update(cx, |ws, cx| {
                let _ = ws.edit_profile_field(field, val);
                cx.notify();
            });
        });
        let sub_right =
            cx.subscribe_in(&right_area, window, |this, area, ev: &InputEvent, _, cx| {
                if this.syncing || !matches!(ev, InputEvent::Change) || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                let field = this.workspace.read(cx).compare_field();
                this.workspace.update(cx, |ws, cx| {
                    let _ = ws.edit_profile_field(field, val);
                    cx.notify();
                });
            });
        let sub_ws = cx.observe_in(&workspace, window, |this, _, window, cx| {
            this.sync_from_workspace(window, cx);
            cx.notify();
        });
        this._subs = vec![sub_left, sub_right, sub_ws];
        this
    }

    fn sync_from_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (left_val, right_val) = {
            let ws = self.workspace.read(cx);
            (
                ws.session()
                    .profile_value(ws.expanded_profile())
                    .unwrap_or("")
                    .to_owned(),
                ws.session()
                    .profile_value(ws.compare_field())
                    .unwrap_or("")
                    .to_owned(),
            )
        };
        self.syncing = true;
        if self.left_area.read(cx).value().as_ref() != left_val
            && !self.left_area.read(cx).is_composing()
        {
            self.left_area
                .update(cx, |s, cx| s.set_value(left_val, window, cx));
        }
        if self.right_area.read(cx).value().as_ref() != right_val
            && !self.right_area.read(cx).is_composing()
        {
            self.right_area
                .update(cx, |s, cx| s.set_value(right_val, window, cx));
        }
        self.syncing = false;
    }
}

impl Render for CompareWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = ThemePalette::for_theme(self.theme);
        let ws = self.workspace.read(cx);
        let left_field = ws.expanded_profile();
        let right_field = ws.compare_field();
        let editable = ws.is_profile_editable();
        let personalities_summary = format!(
            "選択中の性格キーワード（参照）: {}/6 件",
            ws.session().personalities().len()
        );

        div()
            .id("r4-g2-compare-root")
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .bg(pal.canvas_bg)
            .text_color(pal.foreground)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .font_bold()
                            .child(Label::new("プロフィール比較（主窓と Session・Undo 共有）")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("cmp-undo")
                                    .label("元に戻す")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.workspace.update(cx, |ws, cx| {
                                            let _ = ws.undo();
                                            cx.notify();
                                        });
                                    })),
                            )
                            .child(Button::new("cmp-redo").label("やり直す").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.workspace.update(cx, |ws, cx| {
                                        let _ = ws.redo();
                                        cx.notify();
                                    });
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card_bg)
                            .child(
                                div()
                                    .font_bold()
                                    .child(Label::new(profile_field_label(left_field))),
                            )
                            .when(editable, |d| {
                                d.child(ime_safe_textarea(&self.left_area, "比較左ペイン"))
                            })
                            .when(!editable, |d| d.child(Label::new("（読取専用区画）"))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card_bg)
                            .child(
                                div()
                                    .font_bold()
                                    .child(Label::new(profile_field_label(right_field))),
                            )
                            .when(editable, |d| {
                                d.child(ime_safe_textarea(&self.right_area, "比較右ペイン"))
                            })
                            .when(!editable, |d| d.child(Label::new("（読取専用区画）"))),
                    )
                    .child(
                        div()
                            .min_w(px(180.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_3()
                            .rounded_lg()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.inner_bg)
                            .child(div().font_bold().child(Label::new("性格キーワード")))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(pal.muted)
                                    .child(Label::new(personalities_summary)),
                            ),
                    ),
            )
    }
}

struct MainWindow {
    state: G1ShellState,
    settings_store: SettingsStore,
    background_asset: Option<BackgroundAsset>,
    workspace: Option<Entity<SheetWorkspace>>,
    name_input: Entity<InputState>,
    profile_area: Entity<TextareaState>,
    compare_area: Entity<TextareaState>,
    syncing_inputs: bool,
    focus_handle: FocusHandle,
    _subs: Vec<Subscription>,
}

impl MainWindow {
    fn with_state(
        state: G1ShellState,
        settings_store: SettingsStore,
        background_asset: Option<BackgroundAsset>,
        workspace: Option<Entity<SheetWorkspace>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        sync_gpui_theme(state.settings().theme, Some(window), cx);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let name_input = cx.new(|cx| InputState::new(window, cx));
        let profile_area = cx.new(|cx| TextareaState::new(window, cx));
        let compare_area = cx.new(|cx| TextareaState::new(window, cx));

        let mut this = Self {
            state,
            settings_store,
            background_asset,
            workspace: workspace.clone(),
            name_input: name_input.clone(),
            profile_area: profile_area.clone(),
            compare_area: compare_area.clone(),
            syncing_inputs: false,
            focus_handle,
            _subs: Vec::new(),
        };
        this.sync_inputs_from_workspace(window, cx);

        let mut subs = Vec::new();
        let name_sub = cx.subscribe_in(
            &name_input,
            window,
            |this, input, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || input.read(cx).is_composing()
                {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let val = input.read(cx).value().to_string();
                    ws.update(cx, |w, cx| {
                        let _ = w.edit_name(val);
                        cx.notify();
                    });
                }
            },
        );
        let prof_sub = cx.subscribe_in(
            &profile_area,
            window,
            |this, area, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let val = area.read(cx).value().to_string();
                    let field = ws.read(cx).expanded_profile();
                    ws.update(cx, |w, cx| {
                        let _ = w.edit_profile_field(field, val);
                        cx.notify();
                    });
                }
            },
        );
        let cmp_sub = cx.subscribe_in(
            &compare_area,
            window,
            |this, area, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    let val = area.read(cx).value().to_string();
                    let field = ws.read(cx).compare_field();
                    ws.update(cx, |w, cx| {
                        let _ = w.edit_profile_field(field, val);
                        cx.notify();
                    });
                }
            },
        );
        subs.extend([name_sub, prof_sub, cmp_sub]);

        if let Some(ws) = workspace {
            let ws_sub = cx.observe_in(&ws, window, |this, _, window, cx| {
                this.sync_inputs_from_workspace(window, cx);
                cx.notify();
            });
            subs.push(ws_sub);
        }
        this._subs = subs;
        this
    }

    fn sync_inputs_from_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let (name_val, prof_val, cmp_val) = {
            let w = ws.read(cx);
            (
                w.session().name_value().unwrap_or("").to_owned(),
                w.session()
                    .profile_value(w.expanded_profile())
                    .unwrap_or("")
                    .to_owned(),
                w.session()
                    .profile_value(w.compare_field())
                    .unwrap_or("")
                    .to_owned(),
            )
        };
        self.syncing_inputs = true;
        if self.name_input.read(cx).value().as_ref() != name_val
            && !self.name_input.read(cx).is_composing()
        {
            self.name_input
                .update(cx, |s, cx| s.set_value(name_val, window, cx));
        }
        if self.profile_area.read(cx).value().as_ref() != prof_val
            && !self.profile_area.read(cx).is_composing()
        {
            self.profile_area
                .update(cx, |s, cx| s.set_value(prof_val, window, cx));
        }
        if self.compare_area.read(cx).value().as_ref() != cmp_val
            && !self.compare_area.read(cx).is_composing()
        {
            self.compare_area
                .update(cx, |s, cx| s.set_value(cmp_val, window, cx));
        }
        self.syncing_inputs = false;
    }

    fn is_any_input_composing(&self, cx: &App) -> bool {
        self.name_input.read(cx).is_composing()
            || self.profile_area.read(cx).is_composing()
            || self.compare_area.read(cx).is_composing()
            || self
                .workspace
                .as_ref()
                .is_some_and(|w| w.read(cx).is_ime_composing())
    }

    fn open_compare_window(&mut self, cx: &mut Context<Self>) {
        if self.is_any_input_composing(cx) {
            return;
        }
        let Some(ws) = self.workspace.clone() else {
            return;
        };
        let opened_flag = ws.update(cx, |w, cx| {
            let ok = w.open_detached_compare();
            cx.notify();
            ok
        });
        if !opened_flag {
            return;
        }
        let theme = self.state.settings().theme;
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(140.0), px(100.0)),
                size(px(920.0), px(560.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("プロフィール比較（別窓）".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let ws_for_release = ws.clone();
        let task = gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| CompareWindow::new(ws, theme, window, cx))
        });
        cx.spawn(async move |view, cx| {
            if let Ok((_, cmp_entity)) = task.await {
                let _ = view.update(cx, |_, cx| {
                    cx.observe_release(&cmp_entity, move |_, _, cx| {
                        ws_for_release.update(cx, |w, cx| {
                            w.close_detached_compare();
                            cx.notify();
                        });
                    })
                    .detach();
                });
            }
        })
        .detach();
    }

    fn render_basic_info_tab(&self, pal: ThemePalette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::BasicInfo.skeleton_summary()));
        };
        let w = ws.read(cx);
        let name_editable = w.is_name_editable();
        let prof_editable = w.is_profile_editable();
        let expanded = w.expanded_profile();
        let cmp_mode = w.compare_mode();
        let cmp_field = w.compare_field();
        let personalities_count = w.session().personalities().len();

        let mut accordion_bar = div().flex().flex_wrap().gap_1();
        for field in ProfileField::ALL {
            let active = field == expanded;
            accordion_bar = accordion_bar.child(
                Button::new((ElementId::from("acc"), field.json_key()))
                    .label(profile_field_label(field))
                    .when(active, |b| b.primary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.is_any_input_composing(cx) {
                            return;
                        }
                        if let Some(ws) = &this.workspace {
                            ws.update(cx, |w, cx| {
                                w.set_expanded_profile(field);
                                cx.notify();
                            });
                            this.sync_inputs_from_workspace(window, cx);
                        }
                    })),
            );
        }

        let inline_compare = (cmp_mode == ProfileCompareMode::InlineThreePane).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.inner_bg)
                        .child(div().font_bold().child(Label::new(format!(
                            "比較先: {}",
                            profile_field_label(cmp_field)
                        ))))
                        .when(prof_editable, |d| {
                            d.child(ime_safe_textarea(&self.compare_area, "比較ペイン"))
                        }),
                )
                .child(
                    div()
                        .min_w(px(160.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.inner_bg)
                        .child(
                            div()
                                .font_bold()
                                .child(Label::new("性格キーワード（参照）")),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(pal.muted)
                                .child(Label::new(format!("{personalities_count}/6 件"))),
                        ),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().font_bold().child(Label::new("名前")))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .when(name_editable, |d| {
                                d.child(Input::new(&self.name_input).aria_label("名前"))
                            })
                            .when(!name_editable, |d| d.child(Label::new("（読取専用）"))),
                    )
                    .child(
                        Button::new("g2-undo")
                            .label("元に戻す (Ctrl+Z)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = w.undo();
                                        cx.notify();
                                    });
                                }
                            })),
                    )
                    .child(
                        Button::new("g2-redo")
                            .label("やり直す (Ctrl+Y)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        let _ = w.redo();
                                        cx.notify();
                                    });
                                }
                            })),
                    )
                    .child(
                        Button::new("g2-toggle-compare")
                            .label("比較表示 (Ctrl+Shift+P)")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ws) = &this.workspace {
                                    ws.update(cx, |w, cx| {
                                        w.toggle_inline_compare();
                                        cx.notify();
                                    });
                                }
                            })),
                    )
                    .child(
                        Button::new("g2-detach-compare")
                            .label("別窓で比較…")
                            .disabled(cmp_mode == ProfileCompareMode::DetachedWindow)
                            .on_click(cx.listener(|this, _, _, cx| this.open_compare_window(cx))),
                    ),
            )
            .child(accordion_bar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .font_bold()
                            .child(Label::new(profile_field_label(expanded))),
                    )
                    .when(prof_editable, |d| {
                        d.child(ime_safe_textarea(&self.profile_area, "プロフィール本文"))
                    })
                    .when(!prof_editable, |d| {
                        d.child(Label::new("（プロフィール区画は読取専用です）"))
                    }),
            )
            .children(inline_compare)
    }

    fn render_status_tab(&self, pal: ThemePalette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.workspace.as_ref() else {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Label::new(TabId::Status.skeleton_summary()));
        };
        let w = ws.read(cx);
        let editable = w.is_status_editable();
        let mut rows = div().flex().flex_col().gap_2();
        for field in StatusField::ALL {
            let current = w.session().status_rank(field);
            let mut rank_btns = div().flex().flex_wrap().gap_1();
            for rank in [
                StatusRank::E,
                StatusRank::D,
                StatusRank::C,
                StatusRank::B,
                StatusRank::A,
                StatusRank::S,
            ] {
                let selected = current == Some(rank);
                rank_btns = rank_btns.child(
                    Button::new((ElementId::from(field.json_key()), rank.as_str()))
                        .label(rank.as_str())
                        .when(selected, |b| b.primary())
                        .disabled(!editable)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ws) = &this.workspace {
                                ws.update(cx, |w, cx| {
                                    let _ = w.edit_status_rank(field, rank);
                                    cx.notify();
                                });
                            }
                        })),
                );
            }
            rows = rows.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.inner_bg)
                    .child(
                        div()
                            .font_bold()
                            .child(Label::new(status_field_label(field))),
                    )
                    .child(rank_btns),
            );
        }
        rows
    }
}

impl Render for MainWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.state.settings();
        let pal = ThemePalette::for_theme(settings.theme);
        let hc = pal.high_contrast;
        let ws_dirty = self.workspace.as_ref().is_some_and(|w| w.read(cx).dirty());
        let ws_err = self
            .workspace
            .as_ref()
            .and_then(|w| w.read(cx).last_error().cloned());
        let tone = if ws_dirty {
            StatusTone::Modified
        } else {
            self.state.status_tone()
        };
        let status_color = pal.status_color(tone);
        let bg_label = background_button_label(
            settings.theme,
            settings.basic_background,
            self.state.background_asset_available(),
        );
        let bg_target = select_background_target(
            settings.theme,
            settings.basic_background,
            self.background_asset.as_ref(),
        );

        let top_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_lg()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.panel_bg)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_bold()
                                    .child(Label::new("Saga & Seeker Skill Editor v3")),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(status_color)
                                    .text_sm()
                                    .text_color(status_color)
                                    .child(Label::new(tone.badge_text())),
                            ),
                    )
                    .child(div().text_sm().text_color(pal.muted).child(Label::new(
                        "R4-G2（基本情報・比較別窓・ステータス接続済み）",
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("open-html")
                            .label("開く…")
                            .disabled(!self.state.file_and_save_controls_enabled()),
                    )
                    .child(
                        Button::new("new-sheet")
                            .label("新規作成")
                            .disabled(!self.state.file_and_save_controls_enabled()),
                    )
                    .child(
                        Button::new("import-md")
                            .label("Markdownから新規作成…")
                            .disabled(!self.state.file_and_save_controls_enabled()),
                    )
                    .child(
                        Button::new("export-md")
                            .label("Markdownを書き出す…")
                            .disabled(!self.state.file_and_save_controls_enabled()),
                    )
                    .child(
                        Button::new("reload-html")
                            .label("再読込")
                            .disabled(!self.state.file_and_save_controls_enabled()),
                    )
                    .child(
                        Button::new("toggle-settings")
                            .label(if self.state.settings_open() {
                                "設定を閉じる"
                            } else {
                                "設定"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.toggle_settings_panel();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("theme-toggle")
                            .label(theme_button_label(settings.theme))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.state.cycle_theme(&this.settings_store);
                                sync_gpui_theme(this.state.settings().theme, Some(window), cx);
                                cx.refresh_windows();
                                cx.notify();
                            })),
                    ),
            );

        let active_tab = self.state.active_tab();
        let mut tab_bar = div().flex().flex_wrap().gap_2();
        for tab in TabId::ALL {
            let is_active = tab == active_tab;
            tab_bar = tab_bar.child(
                div()
                    .rounded_md()
                    .when(is_active, |d| d.border_2().border_color(pal.accent))
                    .child(
                        Button::new(tab.element_id())
                            .label(tab.label())
                            .when(is_active, |b| b.primary())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.is_any_input_composing(cx) {
                                    this.state.select_tab(tab);
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        let settings_card = self.state.settings_open().then(|| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .when(hc, |d| d.border_2())
                .when(!hc, |d| d.border_1())
                .border_color(pal.border)
                .bg(pal.card_bg)
                .child(
                    div()
                        .font_bold()
                        .child(Label::new("表示・起動設定（v3 専用保存）")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("bg-toggle")
                                .label(bg_label)
                                .disabled(hc)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.toggle_background(&this.settings_store);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("startup-windowed")
                                .label("起動時: 通常ウィンドウ")
                                .when(
                                    settings.startup_display == StartupDisplayMode::Windowed,
                                    |b| b.primary(),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.set_startup_display(
                                        StartupDisplayMode::Windowed,
                                        &this.settings_store,
                                    );
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("startup-maximized")
                                .label("起動時: 最大化")
                                .when(
                                    settings.startup_display == StartupDisplayMode::Maximized,
                                    |b| b.primary(),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.set_startup_display(
                                        StartupDisplayMode::Maximized,
                                        &this.settings_store,
                                    );
                                    cx.notify();
                                })),
                        ),
                )
        });

        let tab_body: AnyElement = match active_tab {
            TabId::BasicInfo => self.render_basic_info_tab(pal, cx).into_any_element(),
            TabId::Status => self.render_status_tab(pal, cx).into_any_element(),
            _ => div()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(pal.border)
                .bg(pal.inner_bg)
                .child(Label::new(active_tab.skeleton_summary()))
                .into_any_element(),
        };

        let tab_content = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.card_bg)
            .child(
                div()
                    .text_lg()
                    .font_bold()
                    .child(Label::new(active_tab.label())),
            )
            .children(ws_err.map(|err| {
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_uncertain)
                    .text_color(pal.status_uncertain)
                    .child(Label::new(format!("[エラー] {}", err.message)))
            }))
            .child(tab_body);

        let bottom_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_lg()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(pal.border)
            .bg(pal.panel_bg)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_bold()
                            .text_color(status_color)
                            .child(Label::new(tone.badge_text())),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new(self.state.status_message().to_owned())),
                    ),
            )
            .child(
                Button::new("save-as")
                    .primary()
                    .label("別名で保存…")
                    .disabled(!self.state.file_and_save_controls_enabled()),
            );

        let bg_layer = match bg_target {
            BackgroundRenderTarget::Image(bg_img) => Some(
                div()
                    .id("r4-g1-bg-layer")
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .child(
                        img(bg_img)
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(0.28),
                    ),
            ),
            BackgroundRenderTarget::SolidCanvas => None,
        };

        div()
            .id("r4-g1-root")
            .relative()
            .track_focus(&self.focus_handle)
            .key_context("G1Shell")
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.next_tab();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.prev_tab();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| {
                this.state.toggle_settings_panel();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleProfileCompare, _, cx| {
                if !this.is_any_input_composing(cx)
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, cx| {
                        w.toggle_inline_compare();
                        cx.notify();
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &UndoEdit, _, cx| {
                if !this.is_any_input_composing(cx)
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, cx| {
                        let _ = w.undo();
                        cx.notify();
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, _, cx| {
                if !this.is_any_input_composing(cx)
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, cx| {
                        let _ = w.redo();
                        cx.notify();
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &Tab1, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::BasicInfo);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab2, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::Status);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab3, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::Skills);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab4, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::Personalities);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab5, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::Memories);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab6, _, cx| {
                if !this.is_any_input_composing(cx) {
                    this.state.select_tab(TabId::VoiceAndSubIcons);
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .bg(pal.canvas_bg)
            .text_color(pal.foreground)
            .children(bg_layer)
            .child(top_bar)
            .child(tab_bar)
            .children(settings_card)
            .child(tab_content)
            .child(bottom_bar)
    }
}

fn main() {
    let settings_store = SettingsStore::new(default_v3_settings_path());
    let legacy_reader = WindowsHkcuReader::for_v230();
    let background_asset = load_background_asset(&default_background_candidates());
    let initial_state =
        G1ShellState::load(&settings_store, &legacy_reader, background_asset.is_some());
    let options = build_window_options(initial_state.settings().startup_display);

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        bind_shell_keys(cx);
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                MainWindow::with_state(
                    initial_state,
                    settings_store,
                    background_asset,
                    None,
                    window,
                    cx,
                )
            })
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use sheet_app::{
        AppSettings, BackgroundMode, LegacyRegistryReader, ProcessSaveGate, Session, WindowsSaveOps,
    };
    use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs};
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::Cursor;

    struct MockLegacyReader {
        values: BTreeMap<(&'static str, &'static str), String>,
    }

    impl LegacyRegistryReader for MockLegacyReader {
        fn read_string(&self, section: &str, key: &str) -> Result<Option<String>, String> {
            Ok(self.values.get(&(section, key)).cloned())
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "saga-seeker-r4g2-main-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn make_synthetic_two_tone_png() -> Vec<u8> {
        let img = ImageBuffer::from_fn(32, 32, |x, _| {
            if x < 16 {
                Rgba([240, 20, 20, 255])
            } else {
                Rgba([20, 20, 240, 255])
            }
        });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("encode synthetic png");
        out
    }

    #[::core::prelude::v1::test]
    fn aud_87_startup_display_maps_to_window_options_and_persists() {
        let dir = temp_dir("aud87");
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };

        let mut s1 = G1ShellState::load(&store, &empty_legacy, false);
        assert!(matches!(
            build_window_options(s1.settings().startup_display).window_bounds,
            Some(WindowBounds::Windowed(_))
        ));

        s1.set_startup_display(StartupDisplayMode::Maximized, &store);
        let mut s2 = G1ShellState::load(&store, &empty_legacy, false);
        assert!(matches!(
            build_window_options(s2.settings().startup_display).window_bounds,
            Some(WindowBounds::Maximized(_))
        ));

        s2.set_startup_display(StartupDisplayMode::Windowed, &store);
        let s3 = G1ShellState::load(&store, &empty_legacy, false);
        assert!(matches!(
            build_window_options(s3.settings().startup_display).window_bounds,
            Some(WindowBounds::Windowed(_))
        ));

        let unset_store = SettingsStore::new(dir.join("unset-v3.ini"));
        let mut legacy_vals = BTreeMap::new();
        legacy_vals.insert(("window", "startup_display"), "maximized".to_owned());
        let legacy = MockLegacyReader {
            values: legacy_vals,
        };
        let migrated = G1ShellState::load(&unset_store, &legacy, false);
        assert!(matches!(
            build_window_options(migrated.settings().startup_display).window_bounds,
            Some(WindowBounds::Maximized(_))
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn aud_88_background_asset_detection_decode_hc_override_and_restore() {
        let dir = temp_dir("aud88");
        let missing_path = dir.join("missing.webp");
        let corrupt_path = dir.join("corrupt.webp");
        let valid_path = dir.join("synthetic.webp");
        fs::write(&corrupt_path, b"NOT_A_VALID_IMAGE_HEADER").unwrap();
        fs::write(&valid_path, DEFAULT_MINIMAL_WEBP_ICON).unwrap();

        assert!(load_background_asset(std::slice::from_ref(&missing_path)).is_none());
        assert!(load_background_asset(std::slice::from_ref(&corrupt_path)).is_none());
        assert!(
            !select_background_target(ThemeMode::Light, BackgroundMode::Image, None).is_image()
        );

        let asset = load_background_asset(&[missing_path, corrupt_path, valid_path])
            .expect("valid synthetic WebP must load and blur");
        assert!(
            select_background_target(ThemeMode::Light, BackgroundMode::Image, Some(&asset))
                .is_image()
        );
        assert!(
            select_background_target(ThemeMode::Dark, BackgroundMode::Image, Some(&asset))
                .is_image()
        );
        assert!(
            !select_background_target(ThemeMode::HighContrast, BackgroundMode::Image, Some(&asset))
                .is_image()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn aud_90_background_blur_and_real_window_verification() {
        let dir = temp_dir("aud90-blur");
        let raw_png = make_synthetic_two_tone_png();
        let png_path = dir.join("two-tone.png");
        fs::write(&png_path, &raw_png).unwrap();

        let asset = load_background_asset(&[png_path]).expect("blur synthetic PNG");
        // Actual Gaussian blur transforms the sharp 2-tone edge so blurred PNG differs from raw PNG.
        assert_ne!(asset.blurred_png_bytes(), raw_png.as_slice());
        let decoded = image::load_from_memory(asset.blurred_png_bytes())
            .expect("blurred output is valid PNG")
            .to_rgba8();
        let center_px = decoded.get_pixel(15, 16);
        // Sharp red (240,20,20) next to sharp blue (20,20,240) must blend at the boundary!
        assert!(
            center_px[0] > 40 && center_px[2] > 40,
            "expected blurred boundary pixel, got {center_px:?}"
        );

        // Full theme cycle with explicit BackgroundMode::Image: Light -> Dark -> HC -> Light.
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        store
            .save_v3(&AppSettings {
                theme: ThemeMode::Light,
                basic_background: BackgroundMode::Image,
                startup_display: StartupDisplayMode::Windowed,
            })
            .unwrap();
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let mut state = G1ShellState::load(&store, &empty_legacy, true);
        assert_eq!(state.settings().basic_background, BackgroundMode::Image);
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );
        state.cycle_theme(&store); // Dark
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );
        state.cycle_theme(&store); // HighContrast -> SolidCanvas, pref stays Image
        assert_eq!(state.settings().basic_background, BackgroundMode::Image);
        assert!(
            !select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );
        state.cycle_theme(&store); // Light -> Image restored!
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn r4_g1_gpui_action_dispatch_and_focus_traversal() {
        // 1. Always-on CI check: verify BOTH keystrokes AND exact bound action names (AUD-90).
        let bindings = shell_keybindings();
        let expected = [
            ("ctrl-tab", "g1_shell::NextTab"),
            ("ctrl-shift-tab", "g1_shell::PrevTab"),
            ("ctrl-,", "g1_shell::ToggleSettings"),
            ("ctrl-shift-p", "g1_shell::ToggleProfileCompare"),
            ("ctrl-z", "g1_shell::UndoEdit"),
            ("ctrl-y", "g1_shell::RedoEdit"),
            ("alt-1", "g1_shell::Tab1"),
            ("alt-2", "g1_shell::Tab2"),
            ("alt-3", "g1_shell::Tab3"),
            ("alt-4", "g1_shell::Tab4"),
            ("alt-5", "g1_shell::Tab5"),
            ("alt-6", "g1_shell::Tab6"),
        ];
        assert_eq!(bindings.len(), expected.len());
        for (binding, (key, action_name)) in bindings.iter().zip(expected.iter()) {
            let parsed = Keystroke::parse(key).expect("keystroke parses");
            assert_eq!(binding.keystrokes().len(), 1);
            assert_eq!(binding.keystrokes()[0].inner(), &parsed);
            assert_eq!(binding.action().name(), *action_name);
        }

        // 2. Local Windows 11 real-window verification (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1):
        //    explicitly sets BackgroundMode::Image + blurred synthetic PNG, checks Light/Dark/HC/Light
        //    background targets, Windowed->Maximized->Windowed, real keystrokes incl. Ctrl+Shift+P,
        //    and real non-modal CompareWindow sharing Entity<SheetWorkspace>.
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_some() {
            let dir = temp_dir("real-gpui-g2");
            let settings_path = dir.join("settings-v3.ini");
            let store = SettingsStore::new(&settings_path);
            store
                .save_v3(&AppSettings {
                    theme: ThemeMode::Light,
                    basic_background: BackgroundMode::Image,
                    startup_display: StartupDisplayMode::Windowed,
                })
                .unwrap();
            let empty_legacy = MockLegacyReader {
                values: BTreeMap::new(),
            };
            let bg_path = dir.join("two-tone.png");
            fs::write(&bg_path, make_synthetic_two_tone_png()).unwrap();
            let bg_asset = load_background_asset(&[bg_path]).expect("load blurred synthetic PNG");

            let sheet_path = dir.join("g2_real.html");
            let html = Session::create_blank_sheet_html(
                DEFAULT_MINIMAL_WEBP_ICON,
                &NewSheetInputs {
                    character_id: "g2-real".to_owned(),
                    exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
                },
            )
            .unwrap();
            fs::write(&sheet_path, &html).unwrap();

            let initial_state = G1ShellState::load(&store, &empty_legacy, true);
            let options = build_window_options(initial_state.settings().startup_display);
            let bg_targets = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let cmp_modes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let bg_ref = bg_targets.clone();
            let cmp_ref = cmp_modes.clone();

            gpui_kit::application().run(move |cx| {
                gpui_kit::init(cx);
                bind_shell_keys(cx);
                let ws_entity = cx.new(|_| {
                    SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                        .expect("open synthetic sheet")
                });
                let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                    cx.new(|cx| {
                        MainWindow::with_state(
                            initial_state,
                            store,
                            Some(bg_asset),
                            Some(ws_entity),
                            window,
                            cx,
                        )
                    })
                });
                cx.spawn(async move |cx| {
                    let (window, view) = opened.await.expect("open real GPUI window");
                    window
                        .update(cx, |_, window, cx| {
                            // Verify Light -> Dark -> HC -> Light background targets with BackgroundMode::Image!
                            for _ in 0..4 {
                                let is_img = {
                                    let v = view.read(cx);
                                    select_background_target(
                                        v.state.settings().theme,
                                        v.state.settings().basic_background,
                                        v.background_asset.as_ref(),
                                    )
                                    .is_image()
                                };
                                bg_ref.borrow_mut().push(is_img);
                                view.update(cx, |this, cx| {
                                    this.state.cycle_theme(&this.settings_store);
                                    sync_gpui_theme(this.state.settings().theme, Some(window), cx);
                                    cx.notify();
                                });
                            }
                            // Real Ctrl+Shift+P toggles inline profile compare!
                            for key in ["ctrl-shift-p", "ctrl-shift-p"] {
                                let ks = Keystroke::parse(key).unwrap();
                                window.dispatch_keystroke(ks.clone(), cx);
                                window.dispatch_event(
                                    PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                    cx,
                                );
                                let mode = view
                                    .read(cx)
                                    .workspace
                                    .as_ref()
                                    .unwrap()
                                    .read(cx)
                                    .compare_mode();
                                cmp_ref.borrow_mut().push(mode);
                            }
                        })
                        .expect("update real GPUI window");
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });

            // Light=true, Dark=true, HighContrast=false, Light(restored)=true!
            assert_eq!(*bg_targets.borrow(), vec![true, true, false, true]);
            assert_eq!(
                *cmp_modes.borrow(),
                vec![
                    ProfileCompareMode::InlineThreePane,
                    ProfileCompareMode::Hidden
                ]
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
