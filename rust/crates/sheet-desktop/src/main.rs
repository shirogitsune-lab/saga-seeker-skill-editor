// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Saga & Seeker Skill Editor v3 — R4-G1 GPUI Kit main window shell.
//!
//! Implements R2 §4.5 G1 scope:
//! - Main window, top summary & file-operations bar, 6-tab skeleton in exact v2.3.0 order,
//!   3 themes (Light / Dark / HighContrast), background toggle with HC forced-off and
//!   missing-asset fallback, and persisted settings with read-only v2.3.0 HKCU migration.
//! - Theme toggle is placed at the top-right; `別名で保存…` is placed at the bottom-right.
//! - Unconnected G2–G5 controls stay explicitly disabled and never emit fake success banners.

mod shell;
mod theme;

use std::path::PathBuf;

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, Theme, ThemeMode as GpuiThemeMode,
        button::{Button, ButtonVariants},
        label::Label,
    },
    *,
};
use sheet_app::{BackgroundMode, SettingsStore, StartupDisplayMode, ThemeMode, WindowsHkcuReader};

use crate::shell::{G1ShellState, TabId};
use crate::theme::{ThemePalette, background_button_label, theme_button_label};

actions!(
    g1_shell,
    [
        NextTab,
        PrevTab,
        ToggleSettings,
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

fn sync_gpui_theme(theme: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    let mode = match theme {
        ThemeMode::Light => GpuiThemeMode::Light,
        ThemeMode::Dark | ThemeMode::HighContrast => GpuiThemeMode::Dark,
    };
    Theme::change(mode, window, cx);
}

struct MainWindow {
    state: G1ShellState,
    settings_store: SettingsStore,
    focus_handle: FocusHandle,
}

impl MainWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings_store = SettingsStore::new(default_v3_settings_path());
        let legacy_reader = WindowsHkcuReader::for_v230();
        // Public standard builds ship without private background assets; shell falls back cleanly.
        let state = G1ShellState::load(&settings_store, &legacy_reader, false);
        sync_gpui_theme(state.settings().theme, Some(window), cx);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            state,
            settings_store,
            focus_handle,
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.state.settings();
        let pal = ThemePalette::for_theme(settings.theme);
        let hc = pal.high_contrast;
        let tone = self.state.status_tone();
        let status_color = pal.status_color(tone);
        let bg_label = background_button_label(
            settings.theme,
            settings.basic_background,
            self.state.background_asset_available(),
        );

        // Top summary & file-operations bar (Theme toggle placed at top-right per R2 §4.5).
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
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new("シート未読込（R4-G1 主窓・6タブ骨格）")),
                    ),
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

        // 6-tab bar in exact v2.3.0 order (keyboard & click switchable across all 6 skeletons).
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
                                this.state.select_tab(tab);
                                cx.notify();
                            })),
                    ),
            );
        }

        // Optional settings card (theme, background none/image, startup display).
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
                .child(div().text_sm().text_color(pal.muted).child(Label::new(
                    if self.state.effective_background_enabled() {
                        "背景装飾は有効です。"
                    } else {
                        match settings.basic_background {
                            BackgroundMode::None => "背景装飾は無効です。",
                            BackgroundMode::Image if hc => {
                                "ハイコントラスト時は背景装飾を自動的に無効化します。"
                            }
                            BackgroundMode::Image => {
                                "背景画像が未配置のため既定キャンバス色で表示します。"
                            }
                        }
                    },
                )))
                .children(self.state.last_settings_error().map(|err| {
                    div()
                        .text_sm()
                        .text_color(pal.status_uncertain)
                        .child(Label::new(err.to_owned()))
                }))
        });

        // Main tab skeleton content area.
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
            .child(
                div()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.inner_bg)
                    .child(Label::new(active_tab.skeleton_summary())),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(pal.muted)
                    .child(Label::new(
                        "キーボード操作: Ctrl+Tab / Ctrl+Shift+Tab または Alt+1〜6 でタブを切り替えられます。",
                    )),
            );

        // Bottom status bar (`別名で保存…` placed at bottom-right as primary CTA, disabled in G1).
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

        div()
            .id("r4-g1-root")
            .track_focus(&self.focus_handle)
            .key_context("G1Shell")
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                this.state.next_tab();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                this.state.prev_tab();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| {
                this.state.toggle_settings_panel();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab1, _, cx| {
                this.state.select_tab(TabId::BasicInfo);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab2, _, cx| {
                this.state.select_tab(TabId::Status);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab3, _, cx| {
                this.state.select_tab(TabId::Skills);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab4, _, cx| {
                this.state.select_tab(TabId::Personalities);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab5, _, cx| {
                this.state.select_tab(TabId::Memories);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Tab6, _, cx| {
                this.state.select_tab(TabId::VoiceAndSubIcons);
                cx.notify();
            }))
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .bg(pal.canvas_bg)
            .text_color(pal.foreground)
            .child(top_bar)
            .child(tab_bar)
            .children(settings_card)
            .child(tab_content)
            .child(bottom_bar)
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-tab", NextTab, Some("G1Shell")),
            KeyBinding::new("ctrl-shift-tab", PrevTab, Some("G1Shell")),
            KeyBinding::new("ctrl-,", ToggleSettings, Some("G1Shell")),
            KeyBinding::new("alt-1", Tab1, Some("G1Shell")),
            KeyBinding::new("alt-2", Tab2, Some("G1Shell")),
            KeyBinding::new("alt-3", Tab3, Some("G1Shell")),
            KeyBinding::new("alt-4", Tab4, Some("G1Shell")),
            KeyBinding::new("alt-5", Tab5, Some("G1Shell")),
            KeyBinding::new("alt-6", Tab6, Some("G1Shell")),
        ]);
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Saga & Seeker Skill Editor v3 (R4-G1)".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| MainWindow::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
