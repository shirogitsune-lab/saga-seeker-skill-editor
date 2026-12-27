// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Saga & Seeker Skill Editor v3 — R4-G1 GPUI Kit main window shell.
//!
//! Implements R2 §4.5 G1 scope:
//! - Main window with persisted `startup_display` (`Windowed` / `Maximized`) applied to actual
//!   `WindowOptions::window_bounds` (AUD-87).
//! - Top summary & file-operations bar, 6-tab skeleton in exact v2.3.0 order, 3 themes
//!   (Light / Dark / HighContrast), approved local background image rendering with soft overlay
//!   and HighContrast forced-off / missing-asset fallback (AUD-88), and persisted settings with
//!   read-only v2.3.0 HKCU migration.
//! - Theme toggle is placed at the top-right; `別名で保存…` is placed at the bottom-right.
//! - Unconnected G2–G5 controls stay explicitly disabled and never emit fake success banners.

mod background;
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

use crate::background::{
    BackgroundAsset, BackgroundRenderTarget, default_background_candidates, load_background_asset,
    select_background_target,
};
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

/// Builds GPUI [`WindowOptions`] applying the loaded [`StartupDisplayMode`] (`Windowed` or
/// `Maximized`) directly to `window_bounds` (AUD-87).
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
            title: Some("Saga & Seeker Skill Editor v3 (R4-G1)".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn shell_keybindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-tab", NextTab, Some("G1Shell")),
        KeyBinding::new("ctrl-shift-tab", PrevTab, Some("G1Shell")),
        KeyBinding::new("ctrl-,", ToggleSettings, Some("G1Shell")),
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

struct MainWindow {
    state: G1ShellState,
    settings_store: SettingsStore,
    background_asset: Option<BackgroundAsset>,
    focus_handle: FocusHandle,
}

impl MainWindow {
    fn with_state(
        state: G1ShellState,
        settings_store: SettingsStore,
        background_asset: Option<BackgroundAsset>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        sync_gpui_theme(state.settings().theme, Some(window), cx);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            state,
            settings_store,
            background_asset,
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
        let bg_target = select_background_target(
            settings.theme,
            settings.basic_background,
            self.background_asset.as_ref(),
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
                        "背景装飾は有効です（許諾済みローカル素材を表示中）。"
                    } else {
                        match settings.basic_background {
                            BackgroundMode::None => "背景装飾は無効です。",
                            BackgroundMode::Image if hc => {
                                "ハイコントラスト時は背景装飾を自動的に無効化します。"
                            }
                            BackgroundMode::Image => {
                                "背景画像が未配置または読込不可のため既定キャンバス色で表示します。"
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

        // Optional softened background image layer rendered strictly when Light/Dark + Image + valid asset (AUD-88).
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
                            .opacity(0.22),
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
                MainWindow::with_state(initial_state, settings_store, background_asset, window, cx)
            })
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheet_app::LegacyRegistryReader;
    use sheet_core::DEFAULT_MINIMAL_WEBP_ICON;
    use std::collections::BTreeMap;
    use std::fs;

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
            "saga-seeker-r4g1-main-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[::core::prelude::v1::test]
    fn aud_87_startup_display_maps_to_window_options_and_persists() {
        let dir = temp_dir("aud87");
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };

        // 1. Default startup -> Windowed -> WindowBounds::Windowed
        let mut s1 = G1ShellState::load(&store, &empty_legacy, false);
        assert_eq!(s1.settings().startup_display, StartupDisplayMode::Windowed);
        assert!(matches!(
            build_window_options(s1.settings().startup_display).window_bounds,
            Some(WindowBounds::Windowed(_))
        ));

        // 2. Switch to Maximized, restart -> WindowBounds::Maximized
        s1.set_startup_display(StartupDisplayMode::Maximized, &store);
        let mut s2 = G1ShellState::load(&store, &empty_legacy, false);
        assert_eq!(s2.settings().startup_display, StartupDisplayMode::Maximized);
        assert!(matches!(
            build_window_options(s2.settings().startup_display).window_bounds,
            Some(WindowBounds::Maximized(_))
        ));

        // 3. Switch back to Windowed, restart -> WindowBounds::Windowed
        s2.set_startup_display(StartupDisplayMode::Windowed, &store);
        let s3 = G1ShellState::load(&store, &empty_legacy, false);
        assert_eq!(s3.settings().startup_display, StartupDisplayMode::Windowed);
        assert!(matches!(
            build_window_options(s3.settings().startup_display).window_bounds,
            Some(WindowBounds::Windowed(_))
        ));

        // 4. Legacy HKCU migration when v3 is unset -> Maximized applies to WindowOptions!
        let unset_store = SettingsStore::new(dir.join("unset-v3.ini"));
        let mut legacy_vals = BTreeMap::new();
        legacy_vals.insert(("window", "startup_display"), "maximized".to_owned());
        let legacy = MockLegacyReader {
            values: legacy_vals,
        };
        let migrated = G1ShellState::load(&unset_store, &legacy, false);
        assert_eq!(
            migrated.settings().startup_display,
            StartupDisplayMode::Maximized
        );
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

        // 1. Missing or corrupt asset -> None -> SolidCanvas fallback
        assert!(load_background_asset(std::slice::from_ref(&missing_path)).is_none());
        assert!(load_background_asset(std::slice::from_ref(&corrupt_path)).is_none());
        assert!(
            !select_background_target(ThemeMode::Light, BackgroundMode::Image, None).is_image()
        );

        // 2. Valid synthetic WebP asset -> loads cleanly and renders Image in Light & Dark
        let asset = load_background_asset(&[missing_path, corrupt_path, valid_path])
            .expect("valid synthetic WebP must load");
        assert!(
            select_background_target(ThemeMode::Light, BackgroundMode::Image, Some(&asset))
                .is_image()
        );
        assert!(
            select_background_target(ThemeMode::Dark, BackgroundMode::Image, Some(&asset))
                .is_image()
        );
        assert!(
            !select_background_target(ThemeMode::Light, BackgroundMode::None, Some(&asset))
                .is_image()
        );

        // 3. Full theme cycle including Light: HighContrast forces SolidCanvas while preserving
        //    user's BackgroundMode::Image preference, and returning to Light restores Image!
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let mut state = G1ShellState::load(&store, &empty_legacy, true);
        assert_eq!(state.settings().theme, ThemeMode::Light);
        state.toggle_background(&store); // None -> Image
        assert_eq!(state.settings().basic_background, BackgroundMode::Image);
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );

        state.cycle_theme(&store); // Light -> Dark
        assert_eq!(state.settings().theme, ThemeMode::Dark);
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image()
        );

        state.cycle_theme(&store); // Dark -> HighContrast
        assert_eq!(state.settings().theme, ThemeMode::HighContrast);
        assert_eq!(
            state.settings().basic_background,
            BackgroundMode::Image,
            "user background preference must be preserved under HighContrast"
        );
        assert!(
            !select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image(),
            "HighContrast must force background target to SolidCanvas"
        );

        state.cycle_theme(&store); // HighContrast -> Light (full cycle!)
        assert_eq!(state.settings().theme, ThemeMode::Light);
        assert!(
            select_background_target(
                state.settings().theme,
                state.settings().basic_background,
                Some(&asset)
            )
            .is_image(),
            "returning to Light must restore user's Image background target"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn r4_g1_gpui_action_dispatch_and_focus_traversal() {
        // 1. Always-on headless verification: every G1 shell keybinding parses and targets G1Shell.
        let bindings = shell_keybindings();
        assert_eq!(bindings.len(), 9);
        for key in [
            "ctrl-tab",
            "ctrl-shift-tab",
            "ctrl-,",
            "alt-1",
            "alt-2",
            "alt-3",
            "alt-4",
            "alt-5",
            "alt-6",
        ] {
            assert!(
                Keystroke::parse(key).is_ok(),
                "G1 keystroke '{key}' must parse cleanly"
            );
        }

        // 2. Interactive Windows 11 desktop verification (run locally with
        //    SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1; skipped in headless CI without ignoring the test).
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_some() {
            let dir = temp_dir("real-gpui-window");
            let settings_path = dir.join("settings-v3.ini");
            let store = SettingsStore::new(&settings_path);
            let empty_legacy = MockLegacyReader {
                values: BTreeMap::new(),
            };
            let bg_path = dir.join("synthetic-bg.webp");
            fs::write(&bg_path, DEFAULT_MINIMAL_WEBP_ICON).unwrap();
            let bg_asset = load_background_asset(&[bg_path]).expect("load synthetic bg");

            let initial_state = G1ShellState::load(&store, &empty_legacy, true);
            let options = build_window_options(initial_state.settings().startup_display);
            let observed_tabs = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let observed_settings = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let observed_maximized = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let tabs_ref = observed_tabs.clone();
            let settings_ref = observed_settings.clone();
            let max_ref = observed_maximized.clone();

            gpui_kit::application().run(move |cx| {
                gpui_kit::init(cx);
                bind_shell_keys(cx);
                let store_for_max = store.clone();
                let bg_for_max = bg_asset.clone();
                let store_for_win2 = store.clone();
                let bg_for_win2 = bg_asset.clone();
                let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                    cx.new(|cx| {
                        MainWindow::with_state(initial_state, store, Some(bg_asset), window, cx)
                    })
                });
                cx.spawn(async move |cx| {
                    let (window, view) = opened.await.expect("open real GPUI window (Windowed)");
                    window
                        .update(cx, |_, window, cx| {
                            max_ref.borrow_mut().push(window.is_maximized());
                            for key in [
                                "ctrl-tab",
                                "ctrl-shift-tab",
                                "alt-3",
                                "alt-6",
                                "alt-1",
                                "ctrl-,",
                                "ctrl-,",
                            ] {
                                let ks = Keystroke::parse(key).unwrap();
                                window.dispatch_keystroke(ks.clone(), cx);
                                window.dispatch_event(
                                    PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                    cx,
                                );
                                tabs_ref.borrow_mut().push(view.read(cx).state.active_tab());
                                settings_ref
                                    .borrow_mut()
                                    .push(view.read(cx).state.settings_open());
                            }
                            view.update(cx, |this, _| {
                                this.state.set_startup_display(
                                    StartupDisplayMode::Maximized,
                                    &this.settings_store,
                                );
                            });
                        })
                        .expect("update real GPUI window");

                    // Reload persisted Maximized setting and open real Maximized window (AUD-87).
                    let empty_legacy_2 = MockLegacyReader {
                        values: BTreeMap::new(),
                    };
                    let state_max = G1ShellState::load(&store_for_max, &empty_legacy_2, true);
                    let opts_max = build_window_options(state_max.settings().startup_display);
                    let opened_max = cx.update(|cx| {
                        gpui_kit::open_window(opts_max, cx, move |window, cx| {
                            cx.new(|cx| {
                                MainWindow::with_state(
                                    state_max,
                                    store_for_max,
                                    Some(bg_for_max),
                                    window,
                                    cx,
                                )
                            })
                        })
                    });
                    let (win_max, view_max) =
                        opened_max.await.expect("open real GPUI window (Maximized)");
                    win_max
                        .update(cx, |_, window, cx| {
                            max_ref.borrow_mut().push(window.is_maximized());
                            view_max.update(cx, |this, _| {
                                this.state.set_startup_display(
                                    StartupDisplayMode::Windowed,
                                    &this.settings_store,
                                );
                            });
                        })
                        .expect("update Maximized GPUI window");

                    // Reload persisted Windowed setting and open real Windowed window again (AUD-87).
                    let empty_legacy_3 = MockLegacyReader {
                        values: BTreeMap::new(),
                    };
                    let state_win2 = G1ShellState::load(&store_for_win2, &empty_legacy_3, true);
                    let opts_win2 = build_window_options(state_win2.settings().startup_display);
                    let opened_win2 = cx.update(|cx| {
                        gpui_kit::open_window(opts_win2, cx, move |window, cx| {
                            cx.new(|cx| {
                                MainWindow::with_state(
                                    state_win2,
                                    store_for_win2,
                                    Some(bg_for_win2),
                                    window,
                                    cx,
                                )
                            })
                        })
                    });
                    let (win2, _) = opened_win2
                        .await
                        .expect("open real GPUI window (Windowed #2)");
                    win2.update(cx, |_, window, _| {
                        max_ref.borrow_mut().push(window.is_maximized());
                    })
                    .expect("update Windowed #2 GPUI window");

                    cx.update(|cx| cx.quit());
                })
                .detach();
            });

            assert_eq!(
                *observed_maximized.borrow(),
                vec![false, true, false],
                "real GPUI window state must follow Windowed -> Maximized -> Windowed"
            );
            assert_eq!(
                *observed_tabs.borrow(),
                vec![
                    TabId::Status,
                    TabId::BasicInfo,
                    TabId::Skills,
                    TabId::VoiceAndSubIcons,
                    TabId::BasicInfo,
                    TabId::BasicInfo,
                    TabId::BasicInfo,
                ]
            );
            assert_eq!(
                *observed_settings.borrow(),
                vec![false, false, false, false, false, true, false]
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
