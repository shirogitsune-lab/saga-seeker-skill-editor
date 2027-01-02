// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Saga & Seeker Character Sheet Editor Desktop (v3) — GPUI Kit main window & comparison window.
//!
//! - R4-G1: Main window with persisted `startup_display` (`Windowed`/`Maximized`), top bar,
//!   6-tab fixed order, 3 themes (Light/Dark/HC), blurred local background image with HC
//!   forced-off & missing-asset fallback (AUD-87/88/90), and read-only v2.3.0 HKCU migration.
//! - R4-G2: Tab 1 (name, 7-field profile accordion, `Ctrl+Shift+P` inline 3-pane compare,
//!   non-modal `CompareWindow` sharing ONE `Entity<SheetWorkspace>` & Undo/Redo history),
//!   Tab 2 (6 status ranks via `Session::edit_status_rank`), IME composition guard, and
//!   read-only section protection. Unconnected G3–G5 controls stay disabled.

pub mod background;
pub mod g2_editor;
pub mod g2_status;
pub mod g2_status_view;
pub mod g3b_personalities;
pub mod g3b_personalities_view;
pub mod g3c_skills;
pub mod g3c_skills_view;
#[cfg(test)]
mod g3d_integration;
pub mod g4b_memories;
pub mod g4b_memories_view;
pub mod g4c_voice_icons;
pub mod g4c_voice_icons_view;
pub mod shell;
pub mod theme;

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, IndexPath, Theme, ThemeMode as GpuiThemeMode,
        button::{Button, ButtonVariants},
        input::{
            IndentInline, Input, InputEvent, InputState, OutdentInline, Redo as InputRedo,
            Textarea, TextareaState, Undo as InputUndo,
        },
        label::Label,
        select::{SearchableVec, SelectEvent, SelectState},
    },
    *,
};
use sheet_app::{ProcessSaveGate, SettingsStore, StartupDisplayMode, ThemeMode};
#[cfg(windows)]
use sheet_app::{WindowsHkcuReader, WindowsSaveOps};
#[cfg(test)]
use sheet_core::StatusRank;
use sheet_core::{ProfileField, StatusField};

use crate::background::{BackgroundAsset, BackgroundRenderTarget, select_background_target};
#[cfg(windows)]
use crate::background::{default_background_candidates, load_background_asset};
use crate::g2_editor::{
    CloseRequestDecision, ImeCompositionSource, ImeEditTarget, MainCloseGuardState,
    ProfileCompareMode, SheetWorkspace, profile_field_label,
};
use crate::g3b_personalities::{PersonalityTabState, format_personality_summary};
use crate::g3c_skills::SkillTabState;
use crate::g4b_memories::{MemoryTabState, MemoryTextField};
use crate::g4c_voice_icons::VoiceIconsTabState;
use crate::shell::{G1ShellState, TabId};
use crate::theme::{StatusTone, ThemePalette, background_button_label, theme_button_label};

pub type WebDownloadCallback = Rc<dyn Fn(String, Vec<u8>)>;

/// Host I/O bridge supplied by the isolated Web (Wasm) prototype so the EXACT same GPUI Kit
/// `MainWindow` view runs on both Windows Desktop and desktop browsers (Plan 1).
#[derive(Clone, Default)]
pub struct WebBridge {
    pub request_open: Option<Rc<dyn Fn()>>,
    pub download_html: Option<WebDownloadCallback>,
    pub save_recovery: Option<Rc<dyn Fn(String)>>,
    pub clear_recovery: Option<Rc<dyn Fn()>>,
}

actions!(
    g1_shell,
    [
        NextTab,
        PrevTab,
        ToggleSettings,
        ToggleProfileCompare,
        UndoEdit,
        RedoEdit,
        FocusPersonalitySearch,
        MovePersonalityUp,
        MovePersonalityDown,
        SelectPrevPersonalitySlot,
        SelectNextPersonalitySlot,
        RemoveSelectedPersonalitySlot,
        SelectPrevPersonalityCandidate,
        SelectNextPersonalityCandidate,
        AddSelectedPersonalityCandidate,
        SelectPrevSkillSlot,
        SelectNextSkillSlot,
        DeleteSelectedSkill,
        SelectPrevSkillCandidate,
        SelectNextSkillCandidate,
        ApplySelectedSkillCandidate,
        CloseSkillCatalog,
        SelectPrevMemorySlot,
        SelectNextMemorySlot,
        DeleteSelectedMemory,
        DismissMemoryConfirm,
        SelectPrevMemoryTag,
        SelectNextMemoryTag,
        DeleteSelectedMemoryTag,
        DismissMemoryTagConfirm,
        SelectPrevVoiceCandidate,
        SelectNextVoiceCandidate,
        ConfirmSelectedVoiceCandidate,
        CloseVoiceSearchOverlay,
        SelectPrevSubIconSlot,
        SelectNextSubIconSlot,
        DeleteSelectedSubIcon,
        DismissSubIconConfirm,
        CloseWindow,
        QuitApp,
        Tab1,
        Tab2,
        Tab3,
        Tab4,
        Tab5,
        Tab6
    ]
);

/// Official v3 Desktop & Web titles (2026-12-29 rename).
pub const V3_DESKTOP_WINDOW_TITLE: &str = "Saga & Seeker Character Sheet Editor Desktop";
pub const V3_DESKTOP_DISPLAY_TITLE: &str = "Saga & Seeker キャラクターシートエディタ Desktop";
pub const V3_WEB_DISPLAY_TITLE: &str = "Saga & Seeker キャラクターシートエディタ Web (試作)";

#[cfg(windows)]
fn default_v3_settings_path() -> PathBuf {
    // Intentionally preserves existing `SagaSeekerSkillEditorV3` storage directory so v3 settings
    // and recovery checkpoints written before the rename are inherited without data loss.
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("SagaSeekerSkillEditorV3").join("settings.ini")
}

/// Builds GPUI [`WindowOptions`] applying [`StartupDisplayMode`] (`Windowed` / `Maximized`)
/// directly to `window_bounds` (AUD-87).
#[cfg(windows)]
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
            title: Some(V3_DESKTOP_WINDOW_TITLE.into()),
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
        KeyBinding::new("ctrl-f", FocusPersonalitySearch, Some("G1Shell")),
        KeyBinding::new("ctrl-z", UndoEdit, Some("G1Shell")),
        KeyBinding::new("ctrl-y", RedoEdit, Some("G1Shell")),
        KeyBinding::new("alt-up", MovePersonalityUp, Some("G1Shell")),
        KeyBinding::new("alt-down", MovePersonalityDown, Some("G1Shell")),
        KeyBinding::new("alt-f4", CloseWindow, Some("G1Shell")),
        KeyBinding::new("alt-1", Tab1, Some("G1Shell")),
        KeyBinding::new("alt-2", Tab2, Some("G1Shell")),
        KeyBinding::new("alt-3", Tab3, Some("G1Shell")),
        KeyBinding::new("alt-4", Tab4, Some("G1Shell")),
        KeyBinding::new("alt-5", Tab5, Some("G1Shell")),
        KeyBinding::new("alt-6", Tab6, Some("G1Shell")),
        KeyBinding::new("up", SelectPrevPersonalitySlot, Some("PersonalitySlots")),
        KeyBinding::new("down", SelectNextPersonalitySlot, Some("PersonalitySlots")),
        KeyBinding::new(
            "delete",
            RemoveSelectedPersonalitySlot,
            Some("PersonalitySlots"),
        ),
        KeyBinding::new(
            "up",
            SelectPrevPersonalityCandidate,
            Some("PersonalityCatalog"),
        ),
        KeyBinding::new(
            "down",
            SelectNextPersonalityCandidate,
            Some("PersonalityCatalog"),
        ),
        KeyBinding::new(
            "enter",
            AddSelectedPersonalityCandidate,
            Some("PersonalityCatalog"),
        ),
        KeyBinding::new("up", SelectPrevSkillSlot, Some("SkillSlots")),
        KeyBinding::new("down", SelectNextSkillSlot, Some("SkillSlots")),
        KeyBinding::new("delete", DeleteSelectedSkill, Some("SkillSlots")),
        KeyBinding::new("up", SelectPrevSkillCandidate, Some("SkillCatalog")),
        KeyBinding::new("down", SelectNextSkillCandidate, Some("SkillCatalog")),
        KeyBinding::new("enter", ApplySelectedSkillCandidate, Some("SkillCatalog")),
        KeyBinding::new("escape", CloseSkillCatalog, Some("SkillCatalog")),
        KeyBinding::new("up", SelectPrevMemorySlot, Some("MemoryList")),
        KeyBinding::new("down", SelectNextMemorySlot, Some("MemoryList")),
        KeyBinding::new("delete", DeleteSelectedMemory, Some("MemoryList")),
        KeyBinding::new("escape", DismissMemoryConfirm, Some("MemoryList")),
        KeyBinding::new("up", SelectPrevMemoryTag, Some("MemoryTags")),
        KeyBinding::new("down", SelectNextMemoryTag, Some("MemoryTags")),
        KeyBinding::new("delete", DeleteSelectedMemoryTag, Some("MemoryTags")),
        KeyBinding::new("escape", DismissMemoryTagConfirm, Some("MemoryTags")),
        KeyBinding::new("up", SelectPrevVoiceCandidate, Some("VoiceCatalog")),
        KeyBinding::new("down", SelectNextVoiceCandidate, Some("VoiceCatalog")),
        KeyBinding::new("enter", ConfirmSelectedVoiceCandidate, Some("VoiceCatalog")),
        KeyBinding::new("escape", CloseVoiceSearchOverlay, Some("VoiceCatalog")),
        KeyBinding::new("up", SelectPrevSubIconSlot, Some("SubIconsList")),
        KeyBinding::new("down", SelectNextSubIconSlot, Some("SubIconsList")),
        KeyBinding::new("delete", DeleteSelectedSubIcon, Some("SubIconsList")),
        KeyBinding::new("escape", DismissSubIconConfirm, Some("SubIconsList")),
    ]
}

pub fn bind_shell_keys(cx: &mut App) {
    cx.bind_keys(shell_keybindings());
}

fn sync_gpui_theme(theme: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    let mode = match theme {
        ThemeMode::Light => GpuiThemeMode::Light,
        ThemeMode::Dark | ThemeMode::HighContrast => GpuiThemeMode::Dark,
    };
    Theme::change(mode, window, cx);
}

/// Wraps a GPUI `Input` so `Ctrl+Z`/`Ctrl+Y` route to the shared `SheetWorkspace` Undo/Redo
/// instead of mutating only the widget's local undo buffer (AUD-92), and stay blocked during IME
/// composition (AUD-93).
fn shared_undo_input(
    field: &Entity<InputState>,
    workspace: Option<Entity<SheetWorkspace>>,
    main_window: Option<WeakEntity<MainWindow>>,
    aria: &'static str,
) -> impl IntoElement {
    let undo_field = field.clone();
    let redo_field = field.clone();
    let undo_ws = workspace.clone();
    let redo_ws = workspace;
    let undo_mw = main_window.clone();
    let redo_mw = main_window;
    div()
        .capture_action(move |_: &InputUndo, _, cx| {
            cx.stop_propagation();
            if undo_field.read(cx).is_composing() {
                return;
            }
            if let Some(mw) = &undo_mw {
                let _ = mw.update(cx, |this, cx| {
                    let _ = this.try_undo(cx);
                });
            } else if let Some(ws) = &undo_ws {
                ws.update(cx, |w, cx| {
                    let _ = w.undo();
                    cx.notify();
                });
            }
        })
        .capture_action(move |_: &InputRedo, _, cx| {
            cx.stop_propagation();
            if redo_field.read(cx).is_composing() {
                return;
            }
            if let Some(mw) = &redo_mw {
                let _ = mw.update(cx, |this, cx| {
                    let _ = this.try_redo(cx);
                });
            } else if let Some(ws) = &redo_ws {
                ws.update(cx, |w, cx| {
                    let _ = w.redo();
                    cx.notify();
                });
            }
        })
        .child(Input::new(field).aria_label(aria))
}

/// Wraps a GPUI `Textarea` so `Tab`/`Shift+Tab` traverse focus cleanly without inserting indent,
/// `Ctrl+Z`/`Ctrl+Y` route to the shared `SheetWorkspace` Undo/Redo (AUD-92), and none of them
/// fire while Japanese IME composition is active (R1-B / R2 §4.5 / AUD-93). When `detached_token`
/// is `Some(tok)`, delayed Undo/Redo events from a closed compare window generation are ignored
/// (AUD-94).
fn ime_safe_textarea(
    field: &Entity<TextareaState>,
    workspace: Option<Entity<SheetWorkspace>>,
    main_window: Option<WeakEntity<MainWindow>>,
    detached_token: Option<u64>,
    aria: &'static str,
) -> impl IntoElement {
    let next = field.clone();
    let prev = field.clone();
    let undo_field = field.clone();
    let redo_field = field.clone();
    let undo_ws = workspace.clone();
    let redo_ws = workspace;
    let undo_mw = main_window.clone();
    let redo_mw = main_window;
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
            if let Some(mw) = &undo_mw {
                let _ = mw.update(cx, |this, cx| {
                    let _ = match detached_token {
                        Some(tok) => this.try_undo_for_detached_token(tok, cx),
                        None => this.try_undo(cx),
                    };
                });
            } else if let Some(ws) = &undo_ws {
                ws.update(cx, |w, cx| {
                    let _ = match detached_token {
                        Some(tok) => w.undo_for_detached_token(tok),
                        None => w.undo(),
                    };
                    cx.notify();
                });
            }
        })
        .capture_action(move |_: &InputRedo, _, cx| {
            cx.stop_propagation();
            if redo_field.read(cx).is_composing() {
                return;
            }
            if let Some(mw) = &redo_mw {
                let _ = mw.update(cx, |this, cx| {
                    let _ = match detached_token {
                        Some(tok) => this.try_redo_for_detached_token(tok, cx),
                        None => this.try_redo(cx),
                    };
                });
            } else if let Some(ws) = &redo_ws {
                ws.update(cx, |w, cx| {
                    let _ = match detached_token {
                        Some(tok) => w.redo_for_detached_token(tok),
                        None => w.redo(),
                    };
                    cx.notify();
                });
            }
        })
        .child(Textarea::new(field).aria_label(aria).h_32())
}

/// Weakly tracked handle to the active detached `CompareWindow` (AUD-94).
/// Keeping a `WeakEntity` avoids extending `CompareWindow`'s lifetime past OS/Alt+F4 closure.
#[derive(Clone)]
struct DetachedCompareHandle {
    token: u64,
    window_id: WindowId,
    handle: AnyWindowHandle,
    #[cfg(test)]
    view: WeakEntity<CompareWindow>,
}

/// Non-modal profile comparison window sharing ONE `Entity<SheetWorkspace>` with `MainWindow`
/// (ADR 0016: unified Session, draft, and Undo/Redo history).
struct CompareWindow {
    workspace: Entity<SheetWorkspace>,
    main_window: WeakEntity<MainWindow>,
    token: u64,
    theme: ThemeMode,
    left_area: Entity<TextareaState>,
    right_area: Entity<TextareaState>,
    ime_left_target: Option<ImeEditTarget>,
    ime_right_target: Option<ImeEditTarget>,
    syncing: bool,
    focus_handle: FocusHandle,
    _subs: Vec<Subscription>,
}

impl CompareWindow {
    fn new(
        workspace: Entity<SheetWorkspace>,
        main_window: WeakEntity<MainWindow>,
        token: u64,
        theme: ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let left_area = cx.new(|cx| TextareaState::new(window, cx));
        let right_area = cx.new(|cx| TextareaState::new(window, cx));

        let mut this = Self {
            workspace: workspace.clone(),
            main_window,
            token,
            theme,
            left_area: left_area.clone(),
            right_area: right_area.clone(),
            ime_left_target: None,
            ime_right_target: None,
            syncing: false,
            focus_handle,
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

        let obs_left = cx.observe_in(&left_area, window, |this, area, _, cx| {
            if this.syncing {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_left_target.is_none() {
                let target = ImeEditTarget::Profile(this.workspace.read(cx).expanded_profile());
                let preedit = area.read(cx).value().to_string();
                let locked = this.workspace.update(cx, |ws, cx| {
                    let ok = ws.begin_ime_for_detached_token(
                        this.token,
                        ImeCompositionSource::DetachedLeft,
                        target,
                        preedit,
                    );
                    if ok {
                        cx.notify();
                    }
                    ok
                });
                if locked {
                    this.ime_left_target = Some(target);
                }
            } else if !composing && this.ime_left_target.is_some() {
                // Composition ended without emitting Change (canceled): clear lock, add zero history.
                this.ime_left_target = None;
                this.workspace.update(cx, |ws, cx| {
                    let _ = ws
                        .end_ime_for_detached_token(this.token, ImeCompositionSource::DetachedLeft);
                    cx.notify();
                });
            }
        });

        let obs_right = cx.observe_in(&right_area, window, |this, area, _, cx| {
            if this.syncing {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_right_target.is_none() {
                let target = ImeEditTarget::Profile(this.workspace.read(cx).compare_field());
                let preedit = area.read(cx).value().to_string();
                let locked = this.workspace.update(cx, |ws, cx| {
                    let ok = ws.begin_ime_for_detached_token(
                        this.token,
                        ImeCompositionSource::DetachedRight,
                        target,
                        preedit,
                    );
                    if ok {
                        cx.notify();
                    }
                    ok
                });
                if locked {
                    this.ime_right_target = Some(target);
                }
            } else if !composing && this.ime_right_target.is_some() {
                this.ime_right_target = None;
                this.workspace.update(cx, |ws, cx| {
                    let _ = ws.end_ime_for_detached_token(
                        this.token,
                        ImeCompositionSource::DetachedRight,
                    );
                    cx.notify();
                });
            }
        });

        let sub_left = cx.subscribe_in(&left_area, window, |this, area, ev: &InputEvent, _, cx| {
            if this.syncing || !matches!(ev, InputEvent::Change) || area.read(cx).is_composing() {
                return;
            }
            let val = area.read(cx).value().to_string();
            if let Some(locked_target) = this.ime_left_target.take() {
                this.workspace.update(cx, |ws, cx| {
                    let _ = ws.commit_ime_for_detached_token(
                        this.token,
                        ImeCompositionSource::DetachedLeft,
                        locked_target,
                        val,
                    );
                    cx.notify();
                });
            } else {
                let field = this.workspace.read(cx).expanded_profile();
                this.workspace.update(cx, |ws, cx| {
                    let _ = ws.edit_profile_field_for_detached_token(this.token, field, val);
                    cx.notify();
                });
            }
        });
        let sub_right =
            cx.subscribe_in(&right_area, window, |this, area, ev: &InputEvent, _, cx| {
                if this.syncing || !matches!(ev, InputEvent::Change) || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                if let Some(locked_target) = this.ime_right_target.take() {
                    this.workspace.update(cx, |ws, cx| {
                        let _ = ws.commit_ime_for_detached_token(
                            this.token,
                            ImeCompositionSource::DetachedRight,
                            locked_target,
                            val,
                        );
                        cx.notify();
                    });
                } else {
                    let field = this.workspace.read(cx).compare_field();
                    this.workspace.update(cx, |ws, cx| {
                        let _ = ws.edit_profile_field_for_detached_token(this.token, field, val);
                        cx.notify();
                    });
                }
            });
        let sub_ws = cx.observe_in(&workspace, window, |this, _, window, cx| {
            this.sync_from_workspace(window, cx);
            cx.notify();
        });
        this._subs = vec![obs_left, obs_right, sub_left, sub_right, sub_ws];
        this
    }

    fn is_any_composing(&self, cx: &App) -> bool {
        self.left_area.read(cx).is_composing()
            || self.right_area.read(cx).is_composing()
            || self.workspace.read(cx).is_ime_composing()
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
        let personalities_summary = format_personality_summary(ws.session().personalities());
        let ws_handle = Some(self.workspace.clone());

        div()
            .id("r4-g2-compare-root")
            .track_focus(&self.focus_handle)
            .key_context("G1Shell")
            .on_action(cx.listener(|this, _: &UndoEdit, _, cx| {
                if !this.is_any_composing(cx) {
                    let _ = this.main_window.update(cx, |mw, cx| {
                        let _ = mw.try_undo_for_detached_token(this.token, cx);
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, _, cx| {
                if !this.is_any_composing(cx) {
                    let _ = this.main_window.update(cx, |mw, cx| {
                        let _ = mw.try_redo_for_detached_token(this.token, cx);
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if !this.is_any_composing(cx) {
                    window.remove_window();
                }
            }))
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
                                        if !this.is_any_composing(cx) {
                                            let _ = this.main_window.update(cx, |mw, cx| {
                                                let _ =
                                                    mw.try_undo_for_detached_token(this.token, cx);
                                            });
                                        }
                                    })),
                            )
                            .child(Button::new("cmp-redo").label("やり直す").on_click(
                                cx.listener(|this, _, _, cx| {
                                    if !this.is_any_composing(cx) {
                                        let _ = this.main_window.update(cx, |mw, cx| {
                                            let _ = mw.try_redo_for_detached_token(this.token, cx);
                                        });
                                    }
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
                                d.child(ime_safe_textarea(
                                    &self.left_area,
                                    ws_handle.clone(),
                                    Some(self.main_window.clone()),
                                    Some(self.token),
                                    "比較左ペイン",
                                ))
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
                                d.child(ime_safe_textarea(
                                    &self.right_area,
                                    ws_handle,
                                    Some(self.main_window.clone()),
                                    Some(self.token),
                                    "比較右ペイン",
                                ))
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

pub struct MainWindow {
    state: G1ShellState,
    settings_store: SettingsStore,
    background_asset: Option<BackgroundAsset>,
    web_bridge: Option<WebBridge>,
    web_download_notice: Option<String>,
    workspace: Option<Entity<SheetWorkspace>>,
    workspace_sub: Option<Subscription>,
    detached_compare: Option<DetachedCompareHandle>,
    detached_compare_mirror: Rc<std::cell::RefCell<Option<(u64, WindowId, AnyWindowHandle)>>>,
    close_guard: MainCloseGuardState,
    open_error: Option<String>,
    name_input: Entity<InputState>,
    name_reading_input: Entity<InputState>,
    profile_area: Entity<TextareaState>,
    compare_area: Entity<TextareaState>,
    personality_tab: PersonalityTabState,
    personality_search_input: Entity<InputState>,
    personality_slots_focus: FocusHandle,
    personality_catalog_focus: FocusHandle,
    personality_catalog_scroll: ScrollHandle,
    #[cfg(test)]
    test_personality_slot_bounds: Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    #[cfg(test)]
    test_personality_root_bounds: Rc<std::cell::RefCell<Option<Bounds<Pixels>>>>,
    #[cfg(test)]
    test_disable_catalog_scroll_follow: bool,
    skill_tab: SkillTabState,
    skill_name_input: Entity<InputState>,
    skill_desc_area: Entity<TextareaState>,
    skill_catalog_search_input: Entity<InputState>,
    skill_replace_name_input: Entity<InputState>,
    skill_replace_desc_area: Entity<TextareaState>,
    skill_slots_focus: FocusHandle,
    skill_catalog_focus: FocusHandle,
    skill_list_scroll: ScrollHandle,
    skill_catalog_scroll: ScrollHandle,
    memory_tab: MemoryTabState,
    memory_title_input: Entity<InputState>,
    memory_summary_area: Entity<TextareaState>,
    memory_location_area: Entity<TextareaState>,
    memory_intent_area: Entity<TextareaState>,
    memory_outcome_area: Entity<TextareaState>,
    memory_tag_input: Entity<InputState>,
    memory_list_focus: FocusHandle,
    memory_tags_focus: FocusHandle,
    memory_confirm_return_focus: Option<FocusHandle>,
    memory_list_scroll: ScrollHandle,
    memory_tag_scroll: ScrollHandle,
    voice_icons_tab: VoiceIconsTabState,
    voice_search_input: Entity<InputState>,
    sub_icon_label_input: Entity<InputState>,
    voice_choose_focus: FocusHandle,
    voice_catalog_focus: FocusHandle,
    sub_icons_list_focus: FocusHandle,
    voice_icons_tab_scroll: ScrollHandle,
    voice_catalog_scroll: ScrollHandle,
    sub_icons_scroll: ScrollHandle,
    #[cfg(test)]
    test_disable_voice_catalog_scroll_follow: bool,
    #[cfg(test)]
    test_disable_memory_list_scroll_follow: bool,
    #[cfg(test)]
    test_memory_button_bounds:
        Rc<std::cell::RefCell<std::collections::BTreeMap<&'static str, Bounds<Pixels>>>>,
    #[cfg(test)]
    test_memory_content_bounds: Rc<std::cell::RefCell<Option<Bounds<Pixels>>>>,
    #[cfg(test)]
    test_disable_skill_catalog_scroll_follow: bool,
    #[cfg(test)]
    test_skill_button_bounds:
        Rc<std::cell::RefCell<std::collections::BTreeMap<&'static str, Bounds<Pixels>>>>,
    #[cfg(test)]
    test_shell_bounds:
        Rc<std::cell::RefCell<std::collections::BTreeMap<&'static str, Bounds<Pixels>>>>,
    status_selects: [Entity<SelectState<SearchableVec<g2_status::StatusRankSelectItem>>>; 6],
    status_row_focuses: [FocusHandle; 6],
    syncing_status_selects: bool,
    #[cfg(test)]
    test_status_bounds: Rc<std::cell::RefCell<g2_status_view::StatusTestBounds>>,
    ime_name_target: Option<ImeEditTarget>,
    ime_name_reading_target: Option<ImeEditTarget>,
    ime_profile_target: Option<ImeEditTarget>,
    ime_compare_target: Option<ImeEditTarget>,
    ime_personality_search_target: Option<ImeEditTarget>,
    ime_skill_name_target: Option<ImeEditTarget>,
    ime_skill_desc_target: Option<ImeEditTarget>,
    ime_skill_catalog_search_target: Option<ImeEditTarget>,
    ime_skill_replace_name_target: Option<ImeEditTarget>,
    ime_skill_replace_desc_target: Option<ImeEditTarget>,
    ime_memory_title_target: Option<ImeEditTarget>,
    ime_memory_summary_target: Option<ImeEditTarget>,
    ime_memory_location_target: Option<ImeEditTarget>,
    ime_memory_intent_target: Option<ImeEditTarget>,
    ime_memory_outcome_target: Option<ImeEditTarget>,
    ime_memory_tag_input_target: Option<ImeEditTarget>,
    ime_voice_search_target: Option<ImeEditTarget>,
    ime_sub_icon_label_target: Option<ImeEditTarget>,
    syncing_inputs: bool,
    focus_handle: FocusHandle,
    _input_subs: Vec<Subscription>,
}

impl MainWindow {
    pub fn new_for_web(
        state: G1ShellState,
        bridge: WebBridge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::with_state(
            state,
            SettingsStore::new(PathBuf::from("web-memory-settings.ini")),
            None,
            None,
            window,
            cx,
        );
        this.web_bridge = Some(bridge);
        this
    }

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
        let name_reading_input = cx.new(|cx| InputState::new(window, cx));
        let profile_area = cx.new(|cx| TextareaState::new(window, cx));
        let compare_area = cx.new(|cx| TextareaState::new(window, cx));
        let personality_search_input = cx.new(|cx| InputState::new(window, cx));
        let personality_slots_focus = cx.focus_handle();
        let personality_catalog_focus = cx.focus_handle();
        let personality_catalog_scroll = ScrollHandle::new();
        let personality_tab = PersonalityTabState::new()
            .expect("bundled 150-entry personality keyword catalog must validate");
        let skill_name_input = cx.new(|cx| InputState::new(window, cx));
        let skill_desc_area = cx.new(|cx| TextareaState::new(window, cx));
        let skill_catalog_search_input = cx.new(|cx| InputState::new(window, cx));
        let skill_replace_name_input = cx.new(|cx| InputState::new(window, cx));
        let skill_replace_desc_area = cx.new(|cx| TextareaState::new(window, cx));
        let skill_slots_focus = cx.focus_handle();
        let skill_catalog_focus = cx.focus_handle();
        let skill_list_scroll = ScrollHandle::new();
        let skill_catalog_scroll = ScrollHandle::new();
        let memory_title_input = cx.new(|cx| InputState::new(window, cx));
        let memory_summary_area = cx.new(|cx| TextareaState::new(window, cx));
        let memory_location_area = cx.new(|cx| TextareaState::new(window, cx));
        let memory_intent_area = cx.new(|cx| TextareaState::new(window, cx));
        let memory_outcome_area = cx.new(|cx| TextareaState::new(window, cx));
        let memory_tag_input = cx.new(|cx| InputState::new(window, cx));
        let memory_list_focus = cx.focus_handle().tab_stop(true);
        let memory_tags_focus = cx.focus_handle().tab_stop(true);
        let memory_list_scroll = ScrollHandle::new();
        let memory_tag_scroll = ScrollHandle::new();
        let memory_tab = MemoryTabState::new();
        let voice_search_input = cx.new(|cx| InputState::new(window, cx));
        let sub_icon_label_input = cx.new(|cx| InputState::new(window, cx));
        let voice_choose_focus = cx.focus_handle().tab_stop(true);
        let voice_catalog_focus = cx.focus_handle().tab_stop(true);
        let sub_icons_list_focus = cx.focus_handle().tab_stop(true);
        let voice_icons_tab_scroll = ScrollHandle::new();
        let voice_catalog_scroll = ScrollHandle::new();
        let sub_icons_scroll = ScrollHandle::new();
        let voice_icons_tab = VoiceIconsTabState::new(None);
        let status_selects: [Entity<SelectState<SearchableVec<g2_status::StatusRankSelectItem>>>;
            6] = std::array::from_fn(|_| {
            cx.new(|cx| SelectState::new(g2_status::status_rank_select_items(), None, window, cx))
        });
        let status_row_focuses = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        let skill_tab =
            SkillTabState::new().expect("bundled 96-entry default skill catalog must validate");

        let mut this = Self {
            state,
            settings_store,
            background_asset,
            web_bridge: None,
            web_download_notice: None,
            workspace: None,
            workspace_sub: None,
            detached_compare: None,
            detached_compare_mirror: Rc::new(std::cell::RefCell::new(None)),
            close_guard: MainCloseGuardState::new(),
            open_error: None,
            name_input: name_input.clone(),
            name_reading_input: name_reading_input.clone(),
            profile_area: profile_area.clone(),
            compare_area: compare_area.clone(),
            personality_tab,
            personality_search_input: personality_search_input.clone(),
            personality_slots_focus,
            personality_catalog_focus,
            personality_catalog_scroll,
            #[cfg(test)]
            test_personality_slot_bounds: Rc::new(std::cell::RefCell::new(Vec::new())),
            #[cfg(test)]
            test_personality_root_bounds: Rc::new(std::cell::RefCell::new(None)),
            #[cfg(test)]
            test_disable_catalog_scroll_follow: false,
            skill_tab,
            skill_name_input: skill_name_input.clone(),
            skill_desc_area: skill_desc_area.clone(),
            skill_catalog_search_input: skill_catalog_search_input.clone(),
            skill_replace_name_input: skill_replace_name_input.clone(),
            skill_replace_desc_area: skill_replace_desc_area.clone(),
            skill_slots_focus,
            skill_catalog_focus,
            skill_list_scroll,
            skill_catalog_scroll,
            memory_tab,
            memory_title_input: memory_title_input.clone(),
            memory_summary_area: memory_summary_area.clone(),
            memory_location_area: memory_location_area.clone(),
            memory_intent_area: memory_intent_area.clone(),
            memory_outcome_area: memory_outcome_area.clone(),
            memory_tag_input: memory_tag_input.clone(),
            memory_list_focus,
            memory_tags_focus,
            memory_confirm_return_focus: None,
            memory_list_scroll,
            memory_tag_scroll,
            voice_icons_tab,
            voice_search_input: voice_search_input.clone(),
            sub_icon_label_input: sub_icon_label_input.clone(),
            voice_choose_focus,
            voice_catalog_focus,
            sub_icons_list_focus,
            voice_icons_tab_scroll,
            voice_catalog_scroll,
            sub_icons_scroll,
            #[cfg(test)]
            test_disable_voice_catalog_scroll_follow: false,
            #[cfg(test)]
            test_disable_memory_list_scroll_follow: false,
            #[cfg(test)]
            test_memory_button_bounds: Rc::new(std::cell::RefCell::new(
                std::collections::BTreeMap::new(),
            )),
            #[cfg(test)]
            test_memory_content_bounds: Rc::new(std::cell::RefCell::new(None)),
            #[cfg(test)]
            test_disable_skill_catalog_scroll_follow: false,
            #[cfg(test)]
            test_skill_button_bounds: Rc::new(std::cell::RefCell::new(
                std::collections::BTreeMap::new(),
            )),
            #[cfg(test)]
            test_shell_bounds: Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::new())),
            status_selects: status_selects.clone(),
            status_row_focuses,
            syncing_status_selects: false,
            #[cfg(test)]
            test_status_bounds: Rc::new(std::cell::RefCell::new(
                g2_status_view::StatusTestBounds::default(),
            )),
            ime_name_target: None,
            ime_name_reading_target: None,
            ime_profile_target: None,
            ime_compare_target: None,
            ime_personality_search_target: None,
            ime_skill_name_target: None,
            ime_skill_desc_target: None,
            ime_skill_catalog_search_target: None,
            ime_skill_replace_name_target: None,
            ime_skill_replace_desc_target: None,
            ime_memory_title_target: None,
            ime_memory_summary_target: None,
            ime_memory_location_target: None,
            ime_memory_intent_target: None,
            ime_memory_outcome_target: None,
            ime_memory_tag_input_target: None,
            ime_voice_search_target: None,
            ime_sub_icon_label_target: None,
            syncing_inputs: false,
            focus_handle,
            _input_subs: Vec::new(),
        };

        let obs_name = cx.observe_in(&name_input, window, |this, input, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = input.read(cx).is_composing();
            if composing && this.ime_name_target.is_none() {
                this.ime_name_target = Some(ImeEditTarget::Name);
                let preedit = input.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainName,
                            ImeEditTarget::Name,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_name_target.is_some() {
                this.ime_name_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainName);
                        cx.notify();
                    });
                }
            }
        });

        let obs_name_reading = cx.observe_in(&name_reading_input, window, |this, input, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = input.read(cx).is_composing();
            if composing && this.ime_name_reading_target.is_none() {
                this.ime_name_reading_target = Some(ImeEditTarget::NameReading);
                let preedit = input.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainNameReading,
                            ImeEditTarget::NameReading,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_name_reading_target.is_some() {
                this.ime_name_reading_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainNameReading);
                        cx.notify();
                    });
                }
            }
        });

        let obs_prof = cx.observe_in(&profile_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_profile_target.is_none() {
                if let Some(ws) = &this.workspace {
                    let target = ImeEditTarget::Profile(ws.read(cx).expanded_profile());
                    this.ime_profile_target = Some(target);
                    let preedit = area.read(cx).value().to_string();
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(ImeCompositionSource::MainProfile, target, preedit);
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_profile_target.is_some() {
                this.ime_profile_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainProfile);
                        cx.notify();
                    });
                }
            }
        });

        let obs_cmp = cx.observe_in(&compare_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_compare_target.is_none() {
                if let Some(ws) = &this.workspace {
                    let target = ImeEditTarget::Profile(ws.read(cx).compare_field());
                    this.ime_compare_target = Some(target);
                    let preedit = area.read(cx).value().to_string();
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(ImeCompositionSource::MainCompare, target, preedit);
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_compare_target.is_some() {
                this.ime_compare_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainCompare);
                        cx.notify();
                    });
                }
            }
        });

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
                    if let Some(locked_target) = this.ime_name_target.take() {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainName,
                                locked_target,
                                val,
                            );
                            cx.notify();
                        });
                    } else {
                        ws.update(cx, |w, cx| {
                            let _ = w.edit_name(val);
                            cx.notify();
                        });
                    }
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
                    if let Some(locked_target) = this.ime_profile_target.take() {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainProfile,
                                locked_target,
                                val,
                            );
                            cx.notify();
                        });
                    } else {
                        let field = ws.read(cx).expanded_profile();
                        ws.update(cx, |w, cx| {
                            let _ = w.edit_profile_field(field, val);
                            cx.notify();
                        });
                    }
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
                    if let Some(locked_target) = this.ime_compare_target.take() {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainCompare,
                                locked_target,
                                val,
                            );
                            cx.notify();
                        });
                    } else {
                        let field = ws.read(cx).compare_field();
                        ws.update(cx, |w, cx| {
                            let _ = w.edit_profile_field(field, val);
                            cx.notify();
                        });
                    }
                }
            },
        );
        let name_reading_sub = cx.subscribe_in(
            &name_reading_input,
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
                    if let Some(locked_target) = this.ime_name_reading_target.take() {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainNameReading,
                                locked_target,
                                val,
                            );
                            cx.notify();
                        });
                    } else {
                        ws.update(cx, |w, cx| {
                            let _ = w.edit_name_reading(val);
                            cx.notify();
                        });
                    }
                }
            },
        );
        let obs_personality_search =
            cx.observe_in(&personality_search_input, window, |this, input, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                let composing = input.read(cx).is_composing();
                if composing && this.ime_personality_search_target.is_none() {
                    this.ime_personality_search_target = Some(ImeEditTarget::PersonalitySearch);
                    let preedit = input.read(cx).value().to_string();
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.begin_ime_for_target(
                                ImeCompositionSource::MainPersonalitySearch,
                                ImeEditTarget::PersonalitySearch,
                                preedit,
                            );
                            cx.notify();
                        });
                    }
                } else if !composing && this.ime_personality_search_target.is_some() {
                    this.ime_personality_search_target = None;
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.end_ime_for_source(ImeCompositionSource::MainPersonalitySearch);
                            cx.notify();
                        });
                    }
                }
            });

        let personality_search_sub = cx.subscribe_in(
            &personality_search_input,
            window,
            |this, input, ev: &InputEvent, _, cx| {
                if this.syncing_inputs || input.read(cx).is_composing() {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        let val = input.read(cx).value().to_string();
                        if val != this.personality_tab.query() {
                            this.personality_tab.set_query(val.clone());
                        }
                        if let Some(locked_target) = this.ime_personality_search_target.take() {
                            // Suppress the IME-confirm Enter from simultaneously adding a keyword (AUD-115).
                            this.personality_tab.mark_ime_commit_enter_guard();
                            if let Some(ws) = &this.workspace {
                                ws.update(cx, |w, cx| {
                                    let _ = w.commit_ime_target_edit(
                                        ImeCompositionSource::MainPersonalitySearch,
                                        locked_target,
                                        val,
                                    );
                                    cx.notify();
                                });
                            }
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if this.personality_tab.consume_ime_commit_enter_guard() {
                            return;
                        }
                        if this.state.active_tab() == TabId::Personalities
                            && !this.is_any_input_composing(cx)
                            && let Some(ws) = &this.workspace
                        {
                            ws.update(cx, |w, cx| {
                                let _ = this.personality_tab.add_selected_catalog_keyword(w);
                                cx.notify();
                            });
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            },
        );

        let obs_skill_name = cx.observe_in(&skill_name_input, window, |this, input, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = input.read(cx).is_composing();
            if composing && this.ime_skill_name_target.is_none() {
                let slot = this.skill_tab.selected_slot().unwrap_or(0);
                let target = ImeEditTarget::SkillName(slot);
                this.ime_skill_name_target = Some(target);
                let preedit = input.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainSkillName,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_skill_name_target.is_some() {
                this.ime_skill_name_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainSkillName);
                        cx.notify();
                    });
                }
            }
        });
        let obs_skill_desc = cx.observe_in(&skill_desc_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_skill_desc_target.is_none() {
                let slot = this.skill_tab.selected_slot().unwrap_or(0);
                let target = ImeEditTarget::SkillDescription(slot);
                this.ime_skill_desc_target = Some(target);
                let preedit = area.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainSkillDescription,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_skill_desc_target.is_some() {
                this.ime_skill_desc_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainSkillDescription);
                        cx.notify();
                    });
                }
            }
        });
        let obs_skill_cat_search =
            cx.observe_in(&skill_catalog_search_input, window, |this, input, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                let composing = input.read(cx).is_composing();
                if composing && this.ime_skill_catalog_search_target.is_none() {
                    this.ime_skill_catalog_search_target = Some(ImeEditTarget::SkillCatalogSearch);
                    let preedit = input.read(cx).value().to_string();
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.begin_ime_for_target(
                                ImeCompositionSource::MainSkillCatalogSearch,
                                ImeEditTarget::SkillCatalogSearch,
                                preedit,
                            );
                            cx.notify();
                        });
                    }
                } else if !composing && this.ime_skill_catalog_search_target.is_some() {
                    this.ime_skill_catalog_search_target = None;
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.end_ime_for_source(ImeCompositionSource::MainSkillCatalogSearch);
                            cx.notify();
                        });
                    }
                }
            });
        let obs_skill_rep_name =
            cx.observe_in(&skill_replace_name_input, window, |this, input, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                let composing = input.read(cx).is_composing();
                if composing && this.ime_skill_replace_name_target.is_none() {
                    let slot = this.skill_tab.selected_slot().unwrap_or(0);
                    let target = ImeEditTarget::SkillReplaceName(slot);
                    this.ime_skill_replace_name_target = Some(target);
                    let preedit = input.read(cx).value().to_string();
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.begin_ime_for_target(
                                ImeCompositionSource::MainSkillReplaceName,
                                target,
                                preedit,
                            );
                            cx.notify();
                        });
                    }
                } else if !composing && this.ime_skill_replace_name_target.is_some() {
                    this.ime_skill_replace_name_target = None;
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.end_ime_for_source(ImeCompositionSource::MainSkillReplaceName);
                            cx.notify();
                        });
                    }
                }
            });
        let obs_skill_rep_desc =
            cx.observe_in(&skill_replace_desc_area, window, |this, area, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                let composing = area.read(cx).is_composing();
                if composing && this.ime_skill_replace_desc_target.is_none() {
                    let slot = this.skill_tab.selected_slot().unwrap_or(0);
                    let target = ImeEditTarget::SkillReplaceDescription(slot);
                    this.ime_skill_replace_desc_target = Some(target);
                    let preedit = area.read(cx).value().to_string();
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.begin_ime_for_target(
                                ImeCompositionSource::MainSkillReplaceDescription,
                                target,
                                preedit,
                            );
                            cx.notify();
                        });
                    }
                } else if !composing && this.ime_skill_replace_desc_target.is_some() {
                    this.ime_skill_replace_desc_target = None;
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, cx| {
                            w.end_ime_for_source(ImeCompositionSource::MainSkillReplaceDescription);
                            cx.notify();
                        });
                    }
                }
            });

        let skill_name_sub = cx.subscribe_in(
            &skill_name_input,
            window,
            |this, input, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || input.read(cx).is_composing()
                {
                    return;
                }
                let val = input.read(cx).value().to_string();
                let desc = this.skill_desc_area.read(cx).value().to_string();
                let locked = this.ime_skill_name_target.take();
                let target_slot = match locked {
                    Some(ImeEditTarget::SkillName(slot)) => slot,
                    _ => this.skill_tab.selected_slot().unwrap_or(0),
                };
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainSkillName,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    this.skill_tab
                        .update_detail_draft(target_slot, val, desc, ws.read(cx));
                }
                cx.notify();
            },
        );
        let skill_desc_sub = cx.subscribe_in(
            &skill_desc_area,
            window,
            |this, area, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let desc = area.read(cx).value().to_string();
                let name = this.skill_name_input.read(cx).value().to_string();
                let locked = this.ime_skill_desc_target.take();
                let target_slot = match locked {
                    Some(ImeEditTarget::SkillDescription(slot)) => slot,
                    _ => this.skill_tab.selected_slot().unwrap_or(0),
                };
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainSkillDescription,
                                lt,
                                desc.clone(),
                            );
                            cx.notify();
                        });
                    }
                    this.skill_tab
                        .update_detail_draft(target_slot, name, desc, ws.read(cx));
                }
                cx.notify();
            },
        );
        let skill_cat_search_sub = cx.subscribe_in(
            &skill_catalog_search_input,
            window,
            |this, input, ev: &InputEvent, window, cx| {
                if this.syncing_inputs || input.read(cx).is_composing() {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        let val = input.read(cx).value().to_string();
                        if val != this.skill_tab.catalog_query() {
                            this.skill_tab.set_catalog_query(val.clone());
                            this.skill_catalog_scroll.set_offset(point(px(0.), px(0.)));
                        }
                        if let Some(locked_target) = this.ime_skill_catalog_search_target.take() {
                            this.skill_tab.mark_ime_commit_enter_guard();
                            if let Some(ws) = &this.workspace {
                                ws.update(cx, |w, cx| {
                                    let _ = w.commit_ime_target_edit(
                                        ImeCompositionSource::MainSkillCatalogSearch,
                                        locked_target,
                                        val,
                                    );
                                    cx.notify();
                                });
                            }
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if this.skill_tab.consume_ime_commit_enter_guard() {
                            return;
                        }
                        if this.state.active_tab() == TabId::Skills
                            && this.skill_tab.is_catalog_open()
                            && !this.is_any_input_composing(cx)
                            && let Some(ws) = &this.workspace
                        {
                            ws.update(cx, |w, cx| {
                                let _ = this.skill_tab.apply_selected_catalog_to_slot(w);
                                cx.notify();
                            });
                            this.sync_skill_detail_inputs(window, cx);
                            if !this.skill_tab.is_catalog_open() {
                                window.focus(&this.skill_slots_focus, cx);
                            }
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            },
        );
        let skill_rep_name_sub = cx.subscribe_in(
            &skill_replace_name_input,
            window,
            |this, input, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || input.read(cx).is_composing()
                {
                    return;
                }
                let val = input.read(cx).value().to_string();
                let desc = this.skill_replace_desc_area.read(cx).value().to_string();
                if let Some(lt) = this.ime_skill_replace_name_target.take()
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, cx| {
                        let _ = w.commit_ime_target_edit(
                            ImeCompositionSource::MainSkillReplaceName,
                            lt,
                            val.clone(),
                        );
                        cx.notify();
                    });
                }
                this.skill_tab.update_protected_replace_draft(val, desc);
                cx.notify();
            },
        );
        let skill_rep_desc_sub = cx.subscribe_in(
            &skill_replace_desc_area,
            window,
            |this, area, ev: &InputEvent, _, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let desc = area.read(cx).value().to_string();
                let name = this.skill_replace_name_input.read(cx).value().to_string();
                if let Some(lt) = this.ime_skill_replace_desc_target.take()
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, cx| {
                        let _ = w.commit_ime_target_edit(
                            ImeCompositionSource::MainSkillReplaceDescription,
                            lt,
                            desc.clone(),
                        );
                        cx.notify();
                    });
                }
                this.skill_tab.update_protected_replace_draft(name, desc);
                cx.notify();
            },
        );

        let obs_mem_title = cx.observe_in(&memory_title_input, window, |this, input, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = input.read(cx).is_composing();
            if composing && this.ime_memory_title_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemoryTitle(uid);
                this.ime_memory_title_target = Some(target);
                let preedit = input.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemoryTitle,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_title_target.is_some() {
                this.ime_memory_title_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemoryTitle);
                        cx.notify();
                    });
                }
            }
        });
        let obs_mem_summary = cx.observe_in(&memory_summary_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_memory_summary_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemorySummary(uid);
                this.ime_memory_summary_target = Some(target);
                let preedit = area.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemorySummary,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_summary_target.is_some() {
                this.ime_memory_summary_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemorySummary);
                        cx.notify();
                    });
                }
            }
        });
        let obs_mem_location = cx.observe_in(&memory_location_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_memory_location_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemoryLocation(uid);
                this.ime_memory_location_target = Some(target);
                let preedit = area.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemoryLocation,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_location_target.is_some() {
                this.ime_memory_location_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemoryLocation);
                        cx.notify();
                    });
                }
            }
        });
        let obs_mem_intent = cx.observe_in(&memory_intent_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_memory_intent_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemoryIntent(uid);
                this.ime_memory_intent_target = Some(target);
                let preedit = area.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemoryIntent,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_intent_target.is_some() {
                this.ime_memory_intent_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemoryIntent);
                        cx.notify();
                    });
                }
            }
        });
        let obs_mem_outcome = cx.observe_in(&memory_outcome_area, window, |this, area, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = area.read(cx).is_composing();
            if composing && this.ime_memory_outcome_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemoryOutcome(uid);
                this.ime_memory_outcome_target = Some(target);
                let preedit = area.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemoryOutcome,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_outcome_target.is_some() {
                this.ime_memory_outcome_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemoryOutcome);
                        cx.notify();
                    });
                }
            }
        });
        let obs_mem_tag = cx.observe_in(&memory_tag_input, window, |this, input, _, cx| {
            if this.syncing_inputs {
                return;
            }
            let composing = input.read(cx).is_composing();
            if composing && this.ime_memory_tag_input_target.is_none() {
                let uid = this.memory_tab.selected_memory_uid().unwrap_or(0);
                let target = ImeEditTarget::MemoryTagInput(uid);
                this.ime_memory_tag_input_target = Some(target);
                let preedit = input.read(cx).value().to_string();
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.begin_ime_for_target(
                            ImeCompositionSource::MainMemoryTagInput,
                            target,
                            preedit,
                        );
                        cx.notify();
                    });
                }
            } else if !composing && this.ime_memory_tag_input_target.is_some() {
                this.ime_memory_tag_input_target = None;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, cx| {
                        w.end_ime_for_source(ImeCompositionSource::MainMemoryTagInput);
                        cx.notify();
                    });
                }
            }
        });

        let mem_title_sub = cx.subscribe_in(
            &memory_title_input,
            window,
            |this, input, ev: &InputEvent, window, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || input.read(cx).is_composing()
                {
                    return;
                }
                let val = input.read(cx).value().to_string();
                let locked = this.ime_memory_title_target.take();
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainMemoryTitle,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    if this
                        .memory_tab
                        .set_selected_text_field(ws.read(cx), MemoryTextField::Title, val)
                        .is_err()
                        && this.memory_tab.has_active_confirm()
                    {
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            },
        );
        let mem_summary_sub = cx.subscribe_in(
            &memory_summary_area,
            window,
            |this, area, ev: &InputEvent, window, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                let locked = this.ime_memory_summary_target.take();
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainMemorySummary,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    if this
                        .memory_tab
                        .set_selected_text_field(ws.read(cx), MemoryTextField::Summary, val)
                        .is_err()
                        && this.memory_tab.has_active_confirm()
                    {
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            },
        );
        let mem_location_sub = cx.subscribe_in(
            &memory_location_area,
            window,
            |this, area, ev: &InputEvent, window, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                let locked = this.ime_memory_location_target.take();
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainMemoryLocation,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    if this
                        .memory_tab
                        .set_selected_text_field(ws.read(cx), MemoryTextField::Location, val)
                        .is_err()
                        && this.memory_tab.has_active_confirm()
                    {
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            },
        );
        let mem_intent_sub = cx.subscribe_in(
            &memory_intent_area,
            window,
            |this, area, ev: &InputEvent, window, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                let locked = this.ime_memory_intent_target.take();
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainMemoryIntent,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    if this
                        .memory_tab
                        .set_selected_text_field(ws.read(cx), MemoryTextField::Intent, val)
                        .is_err()
                        && this.memory_tab.has_active_confirm()
                    {
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            },
        );
        let mem_outcome_sub = cx.subscribe_in(
            &memory_outcome_area,
            window,
            |this, area, ev: &InputEvent, window, cx| {
                if this.syncing_inputs
                    || !matches!(ev, InputEvent::Change)
                    || area.read(cx).is_composing()
                {
                    return;
                }
                let val = area.read(cx).value().to_string();
                let locked = this.ime_memory_outcome_target.take();
                if let Some(ws) = &this.workspace {
                    if let Some(lt) = locked {
                        ws.update(cx, |w, cx| {
                            let _ = w.commit_ime_target_edit(
                                ImeCompositionSource::MainMemoryOutcome,
                                lt,
                                val.clone(),
                            );
                            cx.notify();
                        });
                    }
                    if this
                        .memory_tab
                        .set_selected_text_field(ws.read(cx), MemoryTextField::Outcome, val)
                        .is_err()
                        && this.memory_tab.has_active_confirm()
                    {
                        this.sync_memory_detail_inputs(window, cx);
                    }
                }
                cx.notify();
            },
        );
        let mem_tag_sub = cx.subscribe_in(
            &memory_tag_input,
            window,
            |this, input, ev: &InputEvent, window, cx| {
                if this.syncing_inputs || input.read(cx).is_composing() {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        let val = input.read(cx).value().to_string();
                        if let Some(locked_target) = this.ime_memory_tag_input_target.take() {
                            this.memory_tab.mark_ime_commit_enter_guard();
                            if let Some(ws) = &this.workspace {
                                ws.update(cx, |w, cx| {
                                    let _ = w.commit_ime_target_edit(
                                        ImeCompositionSource::MainMemoryTagInput,
                                        locked_target,
                                        val.clone(),
                                    );
                                    cx.notify();
                                });
                            }
                        }
                        if let Some(ws) = &this.workspace
                            && this
                                .memory_tab
                                .set_tag_input_draft(ws.read(cx), val)
                                .is_err()
                            && this.memory_tab.has_active_confirm()
                        {
                            this.sync_memory_detail_inputs(window, cx);
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if this.memory_tab.consume_ime_commit_enter_guard() {
                            return;
                        }
                        if this.state.active_tab() == TabId::Memories
                            && !this.is_any_input_composing(cx)
                            && let Some(ws) = &this.workspace
                            && let Ok(ix) = this.memory_tab.add_tag(ws.read(cx))
                        {
                            this.memory_tag_scroll.scroll_to_item(ix);
                            this.sync_memory_detail_inputs(window, cx);
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            },
        );

        let obs_voice_search = cx.observe_in(&voice_search_input, window, |this, input, _, cx| {
            let composing = input.read(cx).is_composing();
            this.voice_icons_tab
                .set_ime_composing(composing || this.sub_icon_label_input.read(cx).is_composing());
            if composing {
                if this.ime_voice_search_target.is_none() {
                    this.ime_voice_search_target = Some(ImeEditTarget::VoiceSearch);
                    if let Some(ws) = &this.workspace {
                        ws.update(cx, |w, _| {
                            w.begin_ime_for_target(
                                ImeCompositionSource::MainVoiceSearch,
                                ImeEditTarget::VoiceSearch,
                                "",
                            );
                        });
                    }
                }
            } else if this.ime_voice_search_target.take().is_some() {
                this.voice_icons_tab.overlay.ime_commit_enter_suppressed = true;
                if let Some(ws) = &this.workspace {
                    ws.update(cx, |w, _| {
                        w.end_ime_for_source(ImeCompositionSource::MainVoiceSearch);
                    });
                }
            }
            cx.notify();
        });
        let voice_search_sub = cx.subscribe_in(
            &voice_search_input,
            window,
            |this, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    if this.syncing_inputs {
                        return;
                    }
                    let val = input.read(cx).value().to_string();
                    if let Some(cat) = this.voice_icons_tab.catalog().cloned() {
                        this.voice_icons_tab.overlay.set_query(val, &cat);
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    if this.voice_icons_tab.overlay.ime_commit_enter_suppressed {
                        this.voice_icons_tab.overlay.ime_commit_enter_suppressed = false;
                        return;
                    }
                    if this.voice_icons_tab.is_voice_overlay_open()
                        && !this.is_any_input_composing(cx)
                    {
                        let _ = this.confirm_voice_overlay_in_window(window, cx);
                        cx.notify();
                    }
                }
                _ => {}
            },
        );
        let obs_sub_icon_label =
            cx.observe_in(&sub_icon_label_input, window, |this, input, _, cx| {
                let composing = input.read(cx).is_composing();
                this.voice_icons_tab.set_ime_composing(
                    composing || this.voice_search_input.read(cx).is_composing(),
                );
                if composing {
                    if this.voice_icons_tab.has_active_confirm() {
                        let _ = this.voice_icons_tab.cancel_delete_confirm();
                        this.voice_icons_tab.set_feedback(
                            crate::theme::StatusTone::Warning,
                            "IME 変換開始のため削除確認をキャンセルしました。",
                        );
                    }
                    if this.ime_sub_icon_label_target.is_none()
                        && let Some(uid) = this.voice_icons_tab.selected_sub_icon_uid()
                    {
                        let target = ImeEditTarget::SubIconLabel(uid);
                        this.ime_sub_icon_label_target = Some(target);
                        if let Some(ws) = &this.workspace {
                            ws.update(cx, |w, _| {
                                w.begin_ime_for_target(
                                    ImeCompositionSource::MainSubIconLabel,
                                    target,
                                    "",
                                );
                            });
                        }
                    }
                } else if this.ime_sub_icon_label_target.take().is_some()
                    && let Some(ws) = &this.workspace
                {
                    ws.update(cx, |w, _| {
                        w.end_ime_for_source(ImeCompositionSource::MainSubIconLabel);
                    });
                }
                cx.notify();
            });
        let sub_icon_label_sub = cx.subscribe_in(
            &sub_icon_label_input,
            window,
            |this, input, ev: &InputEvent, window, cx| {
                if let InputEvent::Change = ev {
                    if this.syncing_inputs {
                        return;
                    }
                    let val = input.read(cx).value().to_string();
                    if let Some(ws) = &this.workspace
                        && this
                            .voice_icons_tab
                            .set_selected_label_draft(ws.read(cx), val)
                            .is_err()
                        && !input.read(cx).is_composing()
                    {
                        this.sync_sub_icon_detail_inputs(window, cx);
                    }
                    cx.notify();
                }
            },
        );

        let main_weak_close = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            main_weak_close
                .update(cx, |this, cx| this.handle_os_close_request(window, cx))
                .unwrap_or(true)
        });
        let main_window_id = window.window_handle().window_id();
        let main_weak_closed = cx.weak_entity();
        let cmp_mirror_for_close = this.detached_compare_mirror.clone();
        let window_closed_sub = cx.on_window_closed(move |cx, closed_id| {
            if closed_id == main_window_id {
                let cmp_to_close = cmp_mirror_for_close.borrow_mut().take();
                if let Some((_, _, handle)) = cmp_to_close {
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                    });
                }
                let main_weak = main_weak_closed.clone();
                cx.defer(move |cx| {
                    let _ = main_weak.update(cx, |this, cx| {
                        let _ = this.take_detached_compare_for_main_close(cx);
                    });
                });
            } else {
                let matches = cmp_mirror_for_close
                    .borrow()
                    .as_ref()
                    .is_some_and(|(_, wid, _)| *wid == closed_id);
                if matches {
                    let main_weak = main_weak_closed.clone();
                    cx.defer(move |cx| {
                        let _ = main_weak.update(cx, |this, cx| {
                            this.handle_other_window_closed(closed_id, cx);
                        });
                    });
                }
            }
        });

        this._input_subs = vec![
            obs_name,
            obs_name_reading,
            obs_prof,
            obs_cmp,
            obs_personality_search,
            obs_skill_name,
            obs_skill_desc,
            obs_skill_cat_search,
            obs_skill_rep_name,
            obs_skill_rep_desc,
            name_sub,
            name_reading_sub,
            prof_sub,
            cmp_sub,
            personality_search_sub,
            skill_name_sub,
            skill_desc_sub,
            skill_cat_search_sub,
            skill_rep_name_sub,
            skill_rep_desc_sub,
            obs_mem_title,
            obs_mem_summary,
            obs_mem_location,
            obs_mem_intent,
            obs_mem_outcome,
            obs_mem_tag,
            mem_title_sub,
            mem_summary_sub,
            mem_location_sub,
            mem_intent_sub,
            mem_outcome_sub,
            mem_tag_sub,
            obs_voice_search,
            voice_search_sub,
            obs_sub_icon_label,
            sub_icon_label_sub,
            window_closed_sub,
        ];
        for (idx, field) in StatusField::ALL.into_iter().enumerate() {
            let sub = cx.subscribe_in(
                &status_selects[idx],
                window,
                move |this,
                      _,
                      event: &SelectEvent<SearchableVec<g2_status::StatusRankSelectItem>>,
                      window,
                      cx| {
                    if this.syncing_status_selects || this.is_any_input_composing(cx) {
                        return;
                    }
                    let SelectEvent::Confirm(Some(rank)) = event else {
                        return;
                    };
                    let rank = *rank;
                    if let Some(ws) = &this.workspace {
                        if !ws.read(cx).is_status_editable() {
                            this.sync_inputs_from_workspace(window, cx);
                            return;
                        }
                        ws.update(cx, |w, cx| {
                            let _ = g2_status::apply_status_rank_selection(w, field, rank);
                            cx.notify();
                        });
                    }
                    cx.notify();
                },
            );
            this._input_subs.push(sub);
        }

        if let Some(ws) = workspace {
            this.attach_workspace(ws, window, cx);
        }
        this
    }

    /// Connects a loaded `SheetWorkspace` to `MainWindow`, closing any previous sheet's compare
    /// window and replacing the workspace observer so old sheets cannot interfere (AUD-91).
    fn attach_workspace(
        &mut self,
        ws: Entity<SheetWorkspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_detached_compare_window(cx);
        self.close_guard.reset();
        self.workspace_sub = None;
        self.ime_name_target = None;
        self.ime_name_reading_target = None;
        self.ime_profile_target = None;
        self.ime_compare_target = None;
        self.ime_personality_search_target = None;
        self.ime_skill_name_target = None;
        self.ime_skill_desc_target = None;
        self.ime_skill_catalog_search_target = None;
        self.ime_skill_replace_name_target = None;
        self.ime_skill_replace_desc_target = None;
        self.ime_memory_title_target = None;
        self.ime_memory_summary_target = None;
        self.ime_memory_location_target = None;
        self.ime_memory_intent_target = None;
        self.ime_memory_outcome_target = None;
        self.ime_memory_tag_input_target = None;
        self.ime_voice_search_target = None;
        self.ime_sub_icon_label_target = None;
        self.personality_tab.reset_view_state();
        self.skill_tab.reset_view_state();
        self.memory_tab.reset_view_state();
        self.memory_confirm_return_focus = None;
        let voice_overlay_was_open = self.voice_icons_tab.is_voice_overlay_open();
        self.voice_icons_tab.on_sheet_switched_or_closed();
        self.syncing_inputs = true;
        self.personality_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.skill_catalog_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.skill_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.skill_desc_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.skill_replace_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.skill_replace_desc_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_title_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_summary_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_location_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_intent_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_outcome_area
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.memory_tag_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.voice_search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.sub_icon_label_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.syncing_inputs = false;
        self.skill_tab.reconcile_with_workspace(ws.read(cx));
        self.memory_tab.reconcile_with_workspace(ws.read(cx));
        self.voice_icons_tab.reconcile_with_workspace(ws.read(cx));
        let ws_sub = cx.observe_in(&ws, window, |this, _, window, cx| {
            this.sync_inputs_from_workspace(window, cx);
            cx.notify();
        });
        self.workspace = Some(ws);
        self.workspace_sub = Some(ws_sub);
        self.open_error = None;
        self.sync_inputs_from_workspace(window, cx);
        if voice_overlay_was_open {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    fn combined_gui_uncommitted_summary(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(s) = self.skill_tab.gui_uncommitted_summary() {
            parts.push(s);
        }
        if let Some(m) = self.memory_tab.gui_uncommitted_summary() {
            parts.push(m);
        }
        if self.voice_icons_tab.has_gui_uncommitted_changes() {
            parts.push("追加アイコン用途（未反映）".to_owned());
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("・"))
        }
    }

    /// Returns `true` when either `Session::dirty()` OR GUI-only Tab 3 / Tab 5 uncommitted state
    /// exists (AUD-120). Strictly separates the two states while protecting both against silent loss.
    pub(crate) fn has_any_unsaved_or_uncommitted(&self, cx: &App) -> bool {
        self.workspace.as_ref().is_some_and(|w| w.read(cx).dirty())
            || self.skill_tab.has_gui_uncommitted_changes()
            || self.memory_tab.has_gui_uncommitted_changes()
            || self.voice_icons_tab.has_gui_uncommitted_changes()
    }

    fn unsaved_or_uncommitted_block_message(&self, cx: &App, action: &str) -> String {
        let ws_dirty = self.workspace.as_ref().is_some_and(|w| w.read(cx).dirty());
        let gui_summary = self.combined_gui_uncommitted_summary();
        match (ws_dirty, gui_summary) {
            (true, Some(summary)) => format!(
                "未保存の変更と未反映入力（{summary}）があるため{action}できません。先に反映・破棄してください（破棄確認は R4-G5 で接続予定）。"
            ),
            (false, Some(summary)) => format!(
                "未反映入力（{summary}）があるため{action}できません。先に「変更を反映」または「未反映を破棄」してください。"
            ),
            (true, None) => {
                format!("未保存の変更があるため{action}できません（破棄確認は R4-G5 で接続予定）。")
            }
            (false, None) => format!("{action}できません。"),
        }
    }

    /// Guard for save, recovery checkpoint, or Web export (AUD-120): rejects when IME is composing
    /// or GUI-only Tab 3 / Tab 5 uncommitted inputs / pending confirmations remain unresolved.
    pub(crate) fn can_save_or_checkpoint_now(&self, cx: &App) -> Result<(), String> {
        if self.is_any_input_composing(cx) {
            return Err(
                "日本語 IME 変換中のため出力・保存できません。変換を確定または取り消してください。"
                    .to_owned(),
            );
        }
        if self.voice_icons_tab.is_voice_overlay_open() {
            return Err("ボイス検索オーバーレイを閉じてから出力・保存してください。".to_owned());
        }
        if self.voice_icons_tab.has_active_confirm() {
            return Err(
                "追加アイコンの削除確認を完了またはキャンセルしてから出力・保存してください。"
                    .to_owned(),
            );
        }
        if let Some(summary) = self.combined_gui_uncommitted_summary() {
            return Err(format!(
                "未反映入力（{summary}）が残っているため出力・保存を保留しました。先に反映または「未反映を破棄」してください。"
            ));
        }
        Ok(())
    }

    /// Runs Undo guarded by `SkillTabState::guard_undo_for_uncommitted` and
    /// `MemoryTabState::check_undo_for_uncommitted` (AUD-119).
    pub(crate) fn try_undo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_any_input_composing(cx) {
            return false;
        }
        let Some(ws) = &self.workspace else {
            return false;
        };
        if let Err(msg) = self.skill_tab.guard_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.memory_tab.check_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.voice_icons_tab.check_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        let res = ws.update(cx, |w, cx| {
            let r = w.undo();
            cx.notify();
            r
        });
        if res.is_ok() && self.open_error.is_some() {
            self.open_error = None;
        }
        cx.notify();
        res.unwrap_or(false)
    }

    /// Runs Redo guarded by `SkillTabState::guard_redo_for_uncommitted` and
    /// `MemoryTabState::check_redo_for_uncommitted` (AUD-119).
    pub(crate) fn try_redo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_any_input_composing(cx) {
            return false;
        }
        let Some(ws) = &self.workspace else {
            return false;
        };
        if let Err(msg) = self.skill_tab.guard_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.memory_tab.check_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.voice_icons_tab.check_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        let res = ws.update(cx, |w, cx| {
            let r = w.redo();
            cx.notify();
            r
        });
        if res.is_ok() && self.open_error.is_some() {
            self.open_error = None;
        }
        cx.notify();
        res.unwrap_or(false)
    }

    pub(crate) fn try_undo_for_detached_token(
        &mut self,
        token: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_any_input_composing(cx) {
            return false;
        }
        let Some(ws) = &self.workspace else {
            return false;
        };
        if !ws.read(cx).is_current_detached_token(token) {
            return false;
        }
        if let Err(msg) = self.skill_tab.guard_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.memory_tab.check_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.voice_icons_tab.check_undo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        let res = ws.update(cx, |w, cx| {
            let r = w.undo_for_detached_token(token);
            cx.notify();
            r
        });
        if res.is_ok() && self.open_error.is_some() {
            self.open_error = None;
        }
        cx.notify();
        res.unwrap_or(false)
    }

    pub(crate) fn try_redo_for_detached_token(
        &mut self,
        token: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_any_input_composing(cx) {
            return false;
        }
        let Some(ws) = &self.workspace else {
            return false;
        };
        if !ws.read(cx).is_current_detached_token(token) {
            return false;
        }
        if let Err(msg) = self.skill_tab.guard_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.memory_tab.check_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        if let Err(msg) = self.voice_icons_tab.check_redo_for_uncommitted(ws.read(cx)) {
            self.open_error = Some(msg);
            cx.notify();
            return false;
        }
        let res = ws.update(cx, |w, cx| {
            let r = w.redo_for_detached_token(token);
            cx.notify();
            r
        });
        if res.is_ok() && self.open_error.is_some() {
            self.open_error = None;
        }
        cx.notify();
        res.unwrap_or(false)
    }

    /// Opens the OS file dialog (Desktop) or browser `<input type="file">` (Web) (AUD-91 / Plan 1).
    fn request_open_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_any_input_composing(cx) {
            self.open_error =
                Some("変換を確定または取り消してからファイルを開いてください。".to_owned());
            cx.notify();
            return;
        }
        if self.has_any_unsaved_or_uncommitted(cx) {
            self.open_error =
                Some(self.unsaved_or_uncommitted_block_message(cx, "別のシートを開く"));
            cx.notify();
            return;
        }
        if let Some(bridge) = &self.web_bridge {
            if let Some(req) = &bridge.request_open {
                req();
            }
            return;
        }
        #[cfg(windows)]
        {
            let receiver = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("キャラクターシート HTML を選択".into()),
            });
            cx.spawn_in(window, async move |view, cx| {
                let dialog_result = match receiver.await {
                    Ok(Ok(paths)) => Ok(paths),
                    Ok(Err(err)) => Err(err.to_string()),
                    Err(_) => Ok(None),
                };
                let _ = view.update_in(cx, |this, window, cx| {
                    let _ = this.handle_open_dialog_result(dialog_result, window, cx);
                });
            })
            .detach();
        }
        #[cfg(not(windows))]
        let _ = window;
    }

    /// Loads raw HTML bytes into `MainWindow` using the exact same `SheetWorkspace` & UI bindings
    /// (shared by the Web `<input type="file">` bridge and cross-platform tests).
    pub fn open_sheet_from_bytes(
        &mut self,
        display_name: String,
        bytes: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.is_any_input_composing(cx) {
            let msg = "変換を確定または取り消してからファイルを開いてください。".to_owned();
            self.open_error = Some(msg.clone());
            cx.notify();
            return Err(msg);
        }
        if self.has_any_unsaved_or_uncommitted(cx) {
            let msg = self.unsaved_or_uncommitted_block_message(cx, "別のシートを開く");
            self.open_error = Some(msg.clone());
            cx.notify();
            return Err(msg);
        }
        match SheetWorkspace::open_bytes(display_name, bytes, ProcessSaveGate::new()) {
            Ok(ws) => {
                let ws_entity = cx.new(|_| ws);
                self.web_download_notice = None;
                self.attach_workspace(ws_entity, window, cx);
                Ok(())
            }
            Err(err) => {
                let msg = format!("HTML の読込に失敗しました: {err}");
                self.open_error = Some(msg.clone());
                cx.notify();
                Err(msg)
            }
        }
    }

    /// Renders the current draft to HTML bytes and triggers browser download on Web.
    pub fn trigger_web_download(&mut self, cx: &mut Context<Self>) -> Result<Vec<u8>, String> {
        self.can_save_or_checkpoint_now(cx)?;
        let Some(ws) = &self.workspace else {
            return Err("シートが読み込まれていません。".to_owned());
        };
        let bytes = ws
            .read(cx)
            .render_draft_bytes()
            .map_err(|e| format!("HTML の生成に失敗しました: {e}"))?;
        let filename = ws
            .read(cx)
            .session()
            .verified_baseline()
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| format!("edited-{n}"))
            .unwrap_or_else(|| "edited-character-sheet.html".to_owned());
        if let Some(bridge) = &self.web_bridge
            && let Some(dl) = &bridge.download_html
        {
            dl(filename, bytes.clone());
        }
        self.web_download_notice = Some(
            "別名ダウンロードを開始しました（実際の保存完了はブラウザの保存結果を確認してください）"
                .to_owned(),
        );
        cx.notify();
        Ok(bytes)
    }

    /// Accessor to the active `SheetWorkspace` entity (used by Web prototype host bridge & tests).
    pub fn workspace_entity(&self) -> Option<Entity<SheetWorkspace>> {
        self.workspace.clone()
    }

    /// Focuses the live GPUI Kit `読み仮名（任意）` input widget (used by Web UI input tests).
    pub fn focus_name_reading_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.name_reading_input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    /// Processes the file-picker selection result through the exact product open path (AUD-91).
    /// Returns `Ok(true)` when a sheet was opened, `Ok(false)` when canceled, `Err(msg)` on error.
    #[cfg(windows)]
    fn handle_open_dialog_result(
        &mut self,
        result: Result<Option<Vec<PathBuf>>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        match result {
            Ok(None) => Ok(false),
            Ok(Some(paths)) => {
                let Some(path) = paths.into_iter().next() else {
                    return Ok(false);
                };
                self.open_sheet_from_path(path, window, cx).map(|()| true)
            }
            Err(err) => {
                let msg = format!("ファイル選択ダイアログを開けませんでした: {err}");
                self.open_error = Some(msg.clone());
                cx.notify();
                Err(msg)
            }
        }
    }

    /// Loads `path` via `SheetWorkspace::open_file` and connects it to the UI (AUD-91).
    /// Preserves the current sheet and history on IME composition, unsaved-dirty refusal, or load error.
    #[cfg(windows)]
    fn open_sheet_from_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.is_any_input_composing(cx) {
            let msg = "変換を確定または取り消してからファイルを開いてください。".to_owned();
            self.open_error = Some(msg.clone());
            cx.notify();
            return Err(msg);
        }
        if self.has_any_unsaved_or_uncommitted(cx) {
            let msg = self.unsaved_or_uncommitted_block_message(cx, "別のシートを開く");
            self.open_error = Some(msg.clone());
            cx.notify();
            return Err(msg);
        }
        match SheetWorkspace::open_file(&path, ProcessSaveGate::new(), &WindowsSaveOps) {
            Ok(ws) => {
                let ws_entity = cx.new(|_| ws);
                self.attach_workspace(ws_entity, window, cx);
                Ok(())
            }
            Err(err) => {
                let msg = format!("HTML の読込に失敗しました: {err}");
                self.open_error = Some(msg.clone());
                cx.notify();
                Err(msg)
            }
        }
    }

    /// Verifies that the tracked detached `CompareWindow` handle still exists in `cx.windows()`.
    /// Cleans up stale state if the window vanished outside normal callbacks (AUD-94).
    fn reconcile_detached_compare(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(entry) = self.detached_compare.as_ref() else {
            return false;
        };
        let is_live = cx
            .windows()
            .iter()
            .any(|handle| handle.window_id() == entry.window_id);
        if is_live {
            return true;
        }
        let stale = self.detached_compare.take().expect("checked Some above");
        *self.detached_compare_mirror.borrow_mut() = None;
        if let Some(ws) = &self.workspace {
            ws.update(cx, |w, cx| {
                let _ = w.on_detached_compare_closed(stale.token);
                cx.notify();
            });
        }
        false
    }

    /// Handles `App::on_window_closed` for a window other than `MainWindow` (AUD-94).
    /// Ignores unrelated/stale window IDs so an older generation can never clear a newer one.
    fn handle_other_window_closed(&mut self, closed_id: WindowId, cx: &mut Context<Self>) -> bool {
        let matches_active = self
            .detached_compare
            .as_ref()
            .is_some_and(|entry| entry.window_id == closed_id);
        if !matches_active {
            return false;
        }
        let entry = self.detached_compare.take().expect("checked Some above");
        *self.detached_compare_mirror.borrow_mut() = None;
        if let Some(ws) = &self.workspace {
            ws.update(cx, |w, cx| {
                let _ = w.on_detached_compare_closed(entry.token);
                cx.notify();
            });
        }
        cx.notify();
        true
    }

    /// Detaches and returns any live `CompareWindow` handle when `MainWindow` closes so no orphan
    /// window keeps the process alive (AUD-94).
    fn take_detached_compare_for_main_close(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<AnyWindowHandle> {
        let entry = self.detached_compare.take()?;
        *self.detached_compare_mirror.borrow_mut() = None;
        if let Some(ws) = &self.workspace {
            ws.update(cx, |w, cx| {
                let _ = w.on_detached_compare_closed(entry.token);
                cx.notify();
            });
        }
        let still_live = cx
            .windows()
            .iter()
            .any(|handle| handle.window_id() == entry.window_id);
        still_live.then_some(entry.handle)
    }

    /// Attaches an optional validated voice catalog (synthetic in tests/QA, optional local CSV
    /// outside public repo on Windows Desktop; never embedded per U05).
    pub(crate) fn set_voice_catalog(&mut self, catalog: Option<sheet_core::VoiceCatalog>) {
        self.voice_icons_tab.set_catalog(catalog);
    }

    fn evaluate_close_request(&self, cx: &App) -> CloseRequestDecision {
        let composing = self.is_any_input_composing(cx);
        let dirty_or_uncommitted = self.has_any_unsaved_or_uncommitted(cx);
        self.close_guard.evaluate(composing, dirty_or_uncommitted)
    }

    /// Handles OS close button (`X` / `WM_CLOSE`), `Alt+F4`, and quit requests (AUD-95 / AUD-120).
    /// Blocks closing while IME is composing (without implicitly committing or discarding preedit),
    /// and shows a non-re-entrant discard confirmation when unsaved edits OR GUI-only uncommitted
    /// Tab 3 inputs/confirmations exist.
    fn handle_os_close_request(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.web_bridge.is_some() || cfg!(target_family = "wasm") {
            return true;
        }
        if self.voice_icons_tab.is_voice_overlay_open() || self.voice_icons_tab.has_active_confirm()
        {
            self.open_error = Some(
                "ボイス検索または追加アイコンの削除確認を完了・キャンセルしてからウィンドウを閉じてください。"
                    .to_owned(),
            );
            cx.notify();
            return false;
        }
        match self.evaluate_close_request(cx) {
            CloseRequestDecision::AllowClose => {
                if let Some(cmp_handle) = self.take_detached_compare_for_main_close(cx) {
                    cx.defer(move |cx| {
                        let _ = cmp_handle.update(cx, |_, w, _| w.remove_window());
                    });
                }
                true
            }
            CloseRequestDecision::BlockImeComposing => {
                self.open_error =
                    Some("変換を確定または取り消してからウィンドウを閉じてください。".to_owned());
                cx.notify();
                false
            }
            CloseRequestDecision::ConfirmUnsavedDiscard => {
                if !self.close_guard.begin_unsaved_confirm() {
                    return false;
                }
                let ws_dirty = self.workspace.as_ref().is_some_and(|w| w.read(cx).dirty());
                let gui_summary = self.combined_gui_uncommitted_summary();
                let (title, detail) = match (ws_dirty, gui_summary) {
                    (true, Some(summary)) => (
                        "未保存の変更と未反映入力があります".to_owned(),
                        format!(
                            "このまま閉じると未保存の変更および未反映入力（{summary}）は失われます（保存機能は R4-G5 で接続予定）。"
                        ),
                    ),
                    (false, Some(summary)) => (
                        "未反映の入力があります".to_owned(),
                        format!(
                            "Session は未変更ですが、未反映入力（{summary}）が存在します。このまま閉じると失われます。"
                        ),
                    ),
                    _ => (
                        "未保存の変更があります".to_owned(),
                        "このまま閉じると未保存の変更は失われます（保存機能は R4-G5 で接続予定）。"
                            .to_owned(),
                    ),
                };
                let rx = window.prompt(
                    PromptLevel::Warning,
                    &title,
                    Some(&detail),
                    &["キャンセル", "破棄して閉じる"],
                    cx,
                );
                cx.spawn_in(window, async move |view, cx| {
                    let discard = matches!(rx.await, Ok(1));
                    let _ = view.update_in(cx, |this, window, cx| {
                        let _ = this.apply_unsaved_close_confirmation(discard, window, cx);
                    });
                })
                .detach();
                false
            }
            CloseRequestDecision::IgnoreDuplicateInFlight => false,
        }
    }

    fn apply_unsaved_close_confirmation(
        &mut self,
        discard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let composing = self.is_any_input_composing(cx);
        if self.close_guard.resolve_unsaved_confirm(discard, composing) {
            self.skill_tab.discard_all_uncommitted_drafts();
            self.memory_tab.discard_all_uncommitted_drafts();
            self.close_detached_compare_window(cx);
            window.remove_window();
            true
        } else {
            if discard && composing {
                self.open_error =
                    Some("変換を確定または取り消してからウィンドウを閉じてください。".to_owned());
            }
            cx.notify();
            false
        }
    }

    fn request_close_or_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.web_bridge.is_some() || cfg!(target_family = "wasm") {
            return false;
        }
        if self.handle_os_close_request(window, cx) {
            self.close_detached_compare_window(cx);
            window.remove_window();
            true
        } else {
            false
        }
    }

    fn close_detached_compare_window(&mut self, cx: &mut Context<Self>) {
        if !self.reconcile_detached_compare(cx) {
            return;
        }
        if let Some(entry) = self.detached_compare.take() {
            *self.detached_compare_mirror.borrow_mut() = None;
            let _ = entry.handle.update(cx, |_, window, _| {
                window.remove_window();
            });
            if let Some(ws) = &self.workspace {
                ws.update(cx, |w, cx| {
                    let _ = w.on_detached_compare_closed(entry.token);
                    cx.notify();
                });
            }
        }
    }

    fn handle_toggle_inline_compare(&mut self, cx: &mut Context<Self>) {
        if self.is_any_input_composing(cx) {
            return;
        }
        if self.reconcile_detached_compare(cx) {
            self.close_detached_compare_window(cx);
            cx.notify();
            return;
        }
        if let Some(ws) = &self.workspace {
            ws.update(cx, |w, cx| {
                w.toggle_inline_compare();
                cx.notify();
            });
        }
    }

    fn sync_inputs_from_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let p_len = ws.read(cx).personalities().len();
        self.personality_tab.reconcile_selected_slot(p_len);
        self.skill_tab.reconcile_with_workspace(ws.read(cx));
        self.memory_tab.reconcile_with_workspace(ws.read(cx));
        self.voice_icons_tab.reconcile_with_workspace(ws.read(cx));
        let (name_val, reading_val, prof_val, cmp_val, status_ranks) = {
            let w = ws.read(cx);
            (
                w.session().name_value().unwrap_or("").to_owned(),
                w.session().name_reading_value().unwrap_or("").to_owned(),
                w.session()
                    .profile_value(w.expanded_profile())
                    .unwrap_or("")
                    .to_owned(),
                w.session()
                    .profile_value(w.compare_field())
                    .unwrap_or("")
                    .to_owned(),
                StatusField::ALL.map(|f| w.session().status_rank(f)),
            )
        };
        self.sync_skill_detail_inputs(window, cx);
        self.sync_memory_detail_inputs(window, cx);
        self.sync_sub_icon_detail_inputs(window, cx);
        self.syncing_inputs = true;
        if self.name_input.read(cx).value().as_ref() != name_val
            && !self.name_input.read(cx).is_composing()
        {
            self.name_input
                .update(cx, |s, cx| s.set_value(name_val, window, cx));
        }
        if self.name_reading_input.read(cx).value().as_ref() != reading_val
            && !self.name_reading_input.read(cx).is_composing()
        {
            self.name_reading_input
                .update(cx, |s, cx| s.set_value(reading_val, window, cx));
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
        self.syncing_status_selects = true;
        for (idx, target) in status_ranks.into_iter().enumerate() {
            let current_selected = self.status_selects[idx].read(cx).selected_value().copied();
            if current_selected != target {
                let target_ix =
                    target.map(|r| IndexPath::default().row(g2_status::status_rank_index(r)));
                self.status_selects[idx].update(cx, |s, cx| {
                    s.set_selected_index(target_ix, window, cx);
                });
            }
        }
        self.syncing_status_selects = false;
        self.syncing_inputs = false;
    }

    fn is_any_input_composing(&self, cx: &App) -> bool {
        self.name_input.read(cx).is_composing()
            || self.name_reading_input.read(cx).is_composing()
            || self.profile_area.read(cx).is_composing()
            || self.compare_area.read(cx).is_composing()
            || self.personality_search_input.read(cx).is_composing()
            || self.skill_name_input.read(cx).is_composing()
            || self.skill_desc_area.read(cx).is_composing()
            || self.skill_catalog_search_input.read(cx).is_composing()
            || self.skill_replace_name_input.read(cx).is_composing()
            || self.skill_replace_desc_area.read(cx).is_composing()
            || self.memory_title_input.read(cx).is_composing()
            || self.memory_summary_area.read(cx).is_composing()
            || self.memory_location_area.read(cx).is_composing()
            || self.memory_intent_area.read(cx).is_composing()
            || self.memory_outcome_area.read(cx).is_composing()
            || self.memory_tag_input.read(cx).is_composing()
            || self.voice_search_input.read(cx).is_composing()
            || self.sub_icon_label_input.read(cx).is_composing()
            || self
                .workspace
                .as_ref()
                .is_some_and(|w| w.read(cx).is_ime_composing())
    }

    fn open_compare_window(&mut self, cx: &mut Context<Self>) {
        if self.is_any_input_composing(cx) {
            return;
        }
        let _ = self.reconcile_detached_compare(cx);
        if self.web_bridge.is_some() || cfg!(target_family = "wasm") {
            // `gpui_platform_web` supports one top-level browser canvas window; fall back cleanly
            // to the shared inline 3-pane split view while keeping the exact same Session/Undo!
            if let Some(ws) = &self.workspace {
                ws.update(cx, |w, cx| {
                    if w.compare_mode() == ProfileCompareMode::Hidden {
                        w.toggle_inline_compare();
                    }
                    cx.notify();
                });
            }
            self.web_download_notice = Some(
                "Web 版では単一キャンバス制約のため画面内 3 ペイン比較を使用します（Undo/Redo 共有）"
                    .to_owned(),
            );
            cx.notify();
            return;
        }
        let Some(ws) = self.workspace.clone() else {
            return;
        };
        let Some(token) = ws.update(cx, |w, cx| {
            let tok = w.begin_open_detached_compare();
            cx.notify();
            tok
        }) else {
            return;
        };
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
        let ws_for_finish = ws.clone();
        let mw_weak = cx.weak_entity();
        let task = gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| CompareWindow::new(ws, mw_weak, token, theme, window, cx))
        });
        cx.spawn(async move |view, cx| match task.await {
            Ok((cmp_handle, cmp_entity)) => {
                let attached = view
                    .update(cx, |this, cx| {
                        let still_same_ws = this.workspace.as_ref().is_some_and(|current| {
                            current.entity_id() == ws_for_finish.entity_id()
                        });
                        let finished = still_same_ws
                            && ws_for_finish.update(cx, |w, cx| {
                                let ok = w.finish_open_detached_compare(token);
                                cx.notify();
                                ok
                            });
                        if !finished {
                            return false;
                        }
                        let cmp_id = cmp_handle.window_id();
                        *this.detached_compare_mirror.borrow_mut() =
                            Some((token, cmp_id, cmp_handle));
                        this.detached_compare = Some(DetachedCompareHandle {
                            token,
                            window_id: cmp_id,
                            handle: cmp_handle,
                            #[cfg(test)]
                            view: cmp_entity.downgrade(),
                        });
                        #[cfg(not(test))]
                        let _ = cmp_entity;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !attached {
                    cx.update(|cx| {
                        ws_for_finish.update(cx, |w, cx| {
                            w.abort_open_detached_compare(
                                token,
                                "主窓またはワークスペースが変更されました",
                            );
                            cx.notify();
                        });
                        let _ = cmp_handle.update(cx, |_, window, _| window.remove_window());
                    });
                }
            }
            Err(err) => {
                let _ = view.update(cx, |_, cx| {
                    ws_for_finish.update(cx, |w, cx| {
                        w.abort_open_detached_compare(token, err.to_string());
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }

    fn wrap_test_shell_bounds(&self, id: &'static str, child: impl IntoElement) -> AnyElement {
        #[cfg(test)]
        {
            let map = self.test_shell_bounds.clone();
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
        let name_reading_editable = w.is_name_reading_editable();
        let name_reading_ro_reason = w.name_reading_readonly_reason().map(str::to_owned);
        let prof_editable = w.is_profile_editable();
        let expanded = w.expanded_profile();
        let cmp_mode = w.compare_mode();
        let cmp_field = w.compare_field();
        let detach_disabled = w.is_detached_open_or_opening() || w.is_ime_composing();
        let personalities_summary = format_personality_summary(w.personalities());
        let ws_handle = Some(ws.clone());
        let mw_handle = Some(cx.weak_entity());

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
                            d.child(ime_safe_textarea(
                                &self.compare_area,
                                ws_handle.clone(),
                                mw_handle.clone(),
                                None,
                                "比較ペイン",
                            ))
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
                                .child(Label::new(personalities_summary)),
                        ),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                self.wrap_test_shell_bounds(
                    "row-name",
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
                                    d.child(shared_undo_input(
                                        &self.name_input,
                                        ws_handle.clone(),
                                        mw_handle.clone(),
                                        "名前",
                                    ))
                                })
                                .when(!name_editable, |d| d.child(Label::new("（読取専用）"))),
                        )
                        .child(Button::new("g2-undo").label("元に戻す (Ctrl+Z)").on_click(
                            cx.listener(|this, _, _, cx| {
                                let _ = this.try_undo(cx);
                            }),
                        ))
                        .child(Button::new("g2-redo").label("やり直す (Ctrl+Y)").on_click(
                            cx.listener(|this, _, _, cx| {
                                let _ = this.try_redo(cx);
                            }),
                        ))
                        .child(
                            Button::new("g2-toggle-compare")
                                .label("比較表示 (Ctrl+Shift+P)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.handle_toggle_inline_compare(cx);
                                })),
                        )
                        .child(
                            self.wrap_test_shell_bounds(
                                "g2-detach-compare",
                                Button::new("g2-detach-compare")
                                    .label("別窓で比較…")
                                    .disabled(detach_disabled)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.open_compare_window(cx)),
                                    ),
                            ),
                        ),
                ),
            )
            .child(
                self.wrap_test_shell_bounds(
                    "row-name-reading",
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().font_bold().child(Label::new("読み仮名（任意）")))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(220.))
                                .when(name_reading_editable, |d| {
                                    d.child(shared_undo_input(
                                        &self.name_reading_input,
                                        ws_handle.clone(),
                                        mw_handle.clone(),
                                        "読み仮名（任意）",
                                    ))
                                })
                                .when(!name_reading_editable, |d| {
                                    d.child(Label::new(
                                        name_reading_ro_reason
                                            .unwrap_or_else(|| "（読取専用）".to_owned()),
                                    ))
                                }),
                        ),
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
                        d.child(ime_safe_textarea(
                            &self.profile_area,
                            ws_handle,
                            mw_handle,
                            None,
                            "プロフィール本文",
                        ))
                    })
                    .when(!prof_editable, |d| {
                        d.child(Label::new("（プロフィール区画は読取専用です）"))
                    }),
            )
            .children(inline_compare)
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.state.settings();
        let pal = ThemePalette::for_theme(settings.theme);
        let hc = pal.high_contrast;
        let ws_dirty = self.workspace.as_ref().is_some_and(|w| w.read(cx).dirty());
        let gui_uncommitted_summary = self.combined_gui_uncommitted_summary();
        let ws_read_only = self.workspace.as_ref().is_some_and(|w| {
            w.read(cx)
                .session()
                .verified_baseline()
                .sheet()
                .whole_sheet_read_only()
        });
        let banner_err = self.open_error.clone().or_else(|| {
            self.workspace
                .as_ref()
                .and_then(|w| w.read(cx).last_error().map(|e| e.message.clone()))
        });
        let tone = match self.workspace.as_ref() {
            None => self.state.status_tone(),
            Some(_) if ws_dirty => StatusTone::Modified,
            Some(_) if ws_read_only => StatusTone::Warning,
            Some(_) => StatusTone::Normal,
        };
        let display_title = if self.web_bridge.is_some() {
            V3_WEB_DISPLAY_TITLE
        } else {
            V3_DESKTOP_DISPLAY_TITLE
        };
        let subtitle = if self.workspace.is_some() {
            if self.web_bridge.is_some() {
                "Web 試作（端末内完結・外部送信なし：Tab 1〜5 編集・別名ダウンロード可／Tab 6 は未接続）"
            } else {
                "読込済み（Tab 1〜5 編集可／Tab 6・保存・新規作成・Markdown 入出力は未接続）"
            }
        } else if self.web_bridge.is_some() {
            "Web 試作（未読込：「開く…」からローカル HTML シートを選択／外部送信なし）"
        } else {
            "未読込（「開く…」から HTML シートを選択してください／保存・新規作成・画像追加差替は未接続）"
        };
        let bottom_status: String = if let Some(notice) = &self.web_download_notice {
            notice.clone()
        } else if self.workspace.is_some() {
            if self.web_bridge.is_some() {
                "シート読込済み（Tab 1〜6 編集はブラウザ内完結。「別名で保存…」で別ファイルとしてダウンロード可。画像追加・差替は R4-G5 予定）"
                    .to_owned()
            } else {
                "シート読込済み（Tab 1〜6 編集可。保存・新規作成・Markdown 入出力・画像追加差替は未接続）"
                    .to_owned()
            }
        } else {
            self.state.status_message().to_owned()
        };
        let save_as_enabled = if self.web_bridge.is_some() {
            self.workspace.is_some() && !ws_read_only
        } else {
            self.state.file_and_save_controls_enabled()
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
                            .child(div().text_lg().font_bold().child(Label::new(display_title)))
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
                            )
                            .when_some(gui_uncommitted_summary.clone(), |d, _| {
                                d.child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(pal.status_warning)
                                        .text_sm()
                                        .text_color(pal.status_warning)
                                        .child(Label::new("[未反映あり]")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new(subtitle)),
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
                            .disabled(!self.state.open_html_enabled())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.request_open_html(window, cx);
                            })),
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
                        self.wrap_test_shell_bounds(
                            tab.element_id(),
                            Button::new(tab.element_id())
                                .label(tab.tab_bar_label())
                                .when(is_active, |b| b.primary())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if !this.is_any_input_composing(cx)
                                        && !this.voice_icons_tab.is_voice_overlay_open()
                                        && !this.voice_icons_tab.has_active_confirm()
                                    {
                                        this.state.select_tab(tab);
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    }
                                })),
                        ),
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
            TabId::Status => self.render_status_tab(pal, window, cx).into_any_element(),
            TabId::Skills => self.render_skills_tab(pal, window, cx).into_any_element(),
            TabId::Personalities => self
                .render_personalities_tab(pal, window, cx)
                .into_any_element(),
            TabId::Memories => self.render_memories_tab(pal, window, cx).into_any_element(),
            TabId::VoiceAndSubIcons => self
                .render_voice_icons_tab(pal, window, cx)
                .into_any_element(),
        };

        let is_status_tab = active_tab == TabId::Status;
        let tab_card = div()
            .when(!is_status_tab, |d| d.flex_1().min_h_0())
            .when(is_status_tab, |d| d.w_full().flex_shrink_0())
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
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_bold()
                            .child(Label::new(active_tab.label())),
                    )
                    .when(!active_tab.is_connected(), |d| {
                        d.child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .border_1()
                                .border_color(pal.status_warning)
                                .text_sm()
                                .text_color(pal.status_warning)
                                .child(Label::new("[未接続・編集不可]")),
                        )
                    }),
            )
            .children(banner_err.map(|msg| {
                div()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(pal.status_uncertain)
                    .text_color(pal.status_uncertain)
                    .child(Label::new(format!("[エラー] {msg}")))
            }))
            .child(tab_body);

        let tab_content: AnyElement = if is_status_tab {
            div()
                .id("status-tab-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(self.wrap_status_card_bounds(tab_card))
                .into_any_element()
        } else {
            tab_card.into_any_element()
        };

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
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .font_bold()
                            .text_color(status_color)
                            .child(Label::new(tone.badge_text())),
                    )
                    .when_some(gui_uncommitted_summary, |d, summary| {
                        d.child(
                            div()
                                .text_sm()
                                .font_bold()
                                .text_color(pal.status_warning)
                                .child(Label::new(format!("[未反映あり: {summary}]"))),
                        )
                    })
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal.muted)
                            .child(Label::new(bottom_status.clone())),
                    ),
            )
            .child(
                Button::new("save-as")
                    .primary()
                    .label("別名で保存…")
                    .disabled(!save_as_enabled)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.web_bridge.is_some()
                            && let Err(msg) = this.trigger_web_download(cx)
                        {
                            this.open_error = Some(msg);
                            cx.notify();
                        }
                    })),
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
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.next_tab();
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.prev_tab();
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| {
                this.state.toggle_settings_panel();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleProfileCompare, _, cx| {
                this.handle_toggle_inline_compare(cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPersonalitySearch, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                match this.state.active_tab() {
                    TabId::Personalities => {
                        let fh = this.personality_search_input.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        cx.notify();
                    }
                    TabId::Skills => {
                        if let Some(ws) = &this.workspace
                            && this.skill_tab.open_catalog_dialog(ws.read(cx)).is_ok()
                        {
                            let fh = this.skill_catalog_search_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                        }
                        cx.notify();
                    }
                    TabId::VoiceAndSubIcons => {
                        let _ = this.open_voice_overlay_in_window(window, cx);
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .on_action(cx.listener(|this, _: &UndoEdit, _, cx| {
                let _ = this.try_undo(cx);
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, _, cx| {
                let _ = this.try_redo(cx);
            }))
            .on_action(cx.listener(|this, _: &MovePersonalityUp, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    match this.state.active_tab() {
                        TabId::Personalities => {
                            ws.update(cx, |w, cx| {
                                let _ = this.personality_tab.move_selected_up(w);
                                cx.notify();
                            });
                            cx.notify();
                        }
                        TabId::Skills => {
                            ws.update(cx, |w, cx| {
                                let _ = this.skill_tab.move_selected_skill_up(w);
                                cx.notify();
                            });
                            this.sync_skill_detail_inputs(window, cx);
                            cx.notify();
                        }
                        TabId::Memories => {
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
                            cx.notify();
                        }
                        TabId::VoiceAndSubIcons => {
                            ws.update(cx, |w, cx| {
                                let _ = this.voice_icons_tab.move_selected_sub_icon(w, -1);
                                cx.notify();
                            });
                            this.sync_sub_icon_detail_inputs(window, cx);
                            cx.notify();
                        }
                        _ => {}
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &MovePersonalityDown, window, cx| {
                if this.is_any_input_composing(cx) {
                    return;
                }
                if let Some(ws) = &this.workspace {
                    match this.state.active_tab() {
                        TabId::Personalities => {
                            ws.update(cx, |w, cx| {
                                let _ = this.personality_tab.move_selected_down(w);
                                cx.notify();
                            });
                            cx.notify();
                        }
                        TabId::Skills => {
                            ws.update(cx, |w, cx| {
                                let _ = this.skill_tab.move_selected_skill_down(w);
                                cx.notify();
                            });
                            this.sync_skill_detail_inputs(window, cx);
                            cx.notify();
                        }
                        TabId::Memories => {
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
                            cx.notify();
                        }
                        TabId::VoiceAndSubIcons => {
                            ws.update(cx, |w, cx| {
                                let _ = this.voice_icons_tab.move_selected_sub_icon(w, 1);
                                cx.notify();
                            });
                            this.sync_sub_icon_detail_inputs(window, cx);
                            cx.notify();
                        }
                        _ => {}
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                let _ = this.request_close_or_quit(window, cx);
            }))
            .on_action(cx.listener(|this, _: &QuitApp, window, cx| {
                let _ = this.request_close_or_quit(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Tab1, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::BasicInfo);
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab2, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::Status);
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab3, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::Skills);
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab4, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::Personalities);
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab5, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::Memories);
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Tab6, window, cx| {
                if !this.is_any_input_composing(cx)
                    && !this.voice_icons_tab.is_voice_overlay_open()
                    && !this.voice_icons_tab.has_active_confirm()
                {
                    this.state.select_tab(TabId::VoiceAndSubIcons);
                    window.focus(&this.focus_handle, cx);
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

/// Optional local voice catalog discovery (strictly non-Wasm, never embedded per U05).
/// Checks `SAGA_SEEKER_VOICE_CATALOG_CSV` first, then sibling `voice_presets.csv` beside the EXE.
#[cfg(windows)]
fn load_optional_local_voice_catalog() -> Option<sheet_core::VoiceCatalog> {
    use std::io::Read;
    let mut candidates = Vec::new();
    if let Some(override_path) = std::env::var_os("SAGA_SEEKER_VOICE_CATALOG_CSV") {
        candidates.push(PathBuf::from(override_path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("voice_presets.csv"));
    }
    let max_bytes = sheet_core::MAX_VOICE_CSV_BYTES as u64;
    for path in candidates {
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        let mut raw = Vec::new();
        if file.take(max_bytes + 1).read_to_end(&mut raw).is_err() {
            continue;
        }
        if raw.len() as u64 > max_bytes {
            continue;
        }
        if let Ok(catalog) = sheet_core::parse_voice_catalog_csv(&raw) {
            return Some(catalog);
        }
    }
    None
}

#[cfg(windows)]
pub fn run_desktop() {
    let settings_store = SettingsStore::new(default_v3_settings_path());
    let legacy_reader = WindowsHkcuReader::for_v230();
    let background_asset = load_background_asset(&default_background_candidates());
    let voice_catalog = load_optional_local_voice_catalog();
    let initial_state =
        G1ShellState::load(&settings_store, &legacy_reader, background_asset.is_some());
    let options = build_window_options(initial_state.settings().startup_display);

    let startup_log_path = default_v3_settings_path()
        .parent()
        .map(|p| p.join("startup-error.log"));
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        bind_shell_keys(cx);
        let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let mut mw = MainWindow::with_state(
                    initial_state,
                    settings_store,
                    background_asset,
                    None,
                    window,
                    cx,
                );
                mw.set_voice_catalog(voice_catalog);
                mw
            })
        });
        cx.spawn(async move |cx| {
            if let Err(err) = open_task.await {
                let msg = format!(
                    "Saga & Seeker キャラクターシートエディタ Desktop の起動に失敗しました: {err}"
                );
                eprintln!("{msg}");
                if let Some(path) = startup_log_path {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(path, format!("{msg}\n"));
                }
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

#[cfg(all(test, windows))]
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
            ("ctrl-f", "g1_shell::FocusPersonalitySearch"),
            ("ctrl-z", "g1_shell::UndoEdit"),
            ("ctrl-y", "g1_shell::RedoEdit"),
            ("alt-up", "g1_shell::MovePersonalityUp"),
            ("alt-down", "g1_shell::MovePersonalityDown"),
            ("alt-f4", "g1_shell::CloseWindow"),
            ("alt-1", "g1_shell::Tab1"),
            ("alt-2", "g1_shell::Tab2"),
            ("alt-3", "g1_shell::Tab3"),
            ("alt-4", "g1_shell::Tab4"),
            ("alt-5", "g1_shell::Tab5"),
            ("alt-6", "g1_shell::Tab6"),
            ("up", "g1_shell::SelectPrevPersonalitySlot"),
            ("down", "g1_shell::SelectNextPersonalitySlot"),
            ("delete", "g1_shell::RemoveSelectedPersonalitySlot"),
            ("up", "g1_shell::SelectPrevPersonalityCandidate"),
            ("down", "g1_shell::SelectNextPersonalityCandidate"),
            ("enter", "g1_shell::AddSelectedPersonalityCandidate"),
            ("up", "g1_shell::SelectPrevSkillSlot"),
            ("down", "g1_shell::SelectNextSkillSlot"),
            ("delete", "g1_shell::DeleteSelectedSkill"),
            ("up", "g1_shell::SelectPrevSkillCandidate"),
            ("down", "g1_shell::SelectNextSkillCandidate"),
            ("enter", "g1_shell::ApplySelectedSkillCandidate"),
            ("escape", "g1_shell::CloseSkillCatalog"),
            ("up", "g1_shell::SelectPrevMemorySlot"),
            ("down", "g1_shell::SelectNextMemorySlot"),
            ("delete", "g1_shell::DeleteSelectedMemory"),
            ("escape", "g1_shell::DismissMemoryConfirm"),
            ("up", "g1_shell::SelectPrevMemoryTag"),
            ("down", "g1_shell::SelectNextMemoryTag"),
            ("delete", "g1_shell::DeleteSelectedMemoryTag"),
            ("escape", "g1_shell::DismissMemoryTagConfirm"),
            ("up", "g1_shell::SelectPrevVoiceCandidate"),
            ("down", "g1_shell::SelectNextVoiceCandidate"),
            ("enter", "g1_shell::ConfirmSelectedVoiceCandidate"),
            ("escape", "g1_shell::CloseVoiceSearchOverlay"),
            ("up", "g1_shell::SelectPrevSubIconSlot"),
            ("down", "g1_shell::SelectNextSubIconSlot"),
            ("delete", "g1_shell::DeleteSelectedSubIcon"),
            ("escape", "g1_shell::DismissSubIconConfirm"),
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

    /// AUD-91/92/93 end-to-end verification:
    /// - CI always checks normal-startup button gating (`open_html_enabled` only) and full
    ///   7-profile / 6-status recovery + save_as + reload parity.
    /// - Local Windows 11 (`SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1`) runs real GPUI MainWindow
    ///   (starting from `workspace = None`) + non-modal CompareWindow for AUD-91, AUD-92, AUD-93.
    #[::core::prelude::v1::test]
    fn aud_91_92_93_normal_startup_two_window_and_ime_integration() {
        use sheet_app::{RecoveryStore, SaveDestination, Sha256Digest};
        use sheet_core::load_character_sheet;

        let dir = temp_dir("aud91-92-93");
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let state = G1ShellState::load(&store, &empty_legacy, false);
        assert!(state.open_html_enabled(), "AUD-91: 開く… must be enabled");
        assert!(
            !state.file_and_save_controls_enabled(),
            "AUD-91: unimplemented New/Save/Markdown controls must stay disabled"
        );

        let path_a = dir.join("sheet_a.html");
        let path_b = dir.join("sheet_b.html");
        let html_a = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud91-a".to_owned(),
                exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        let html_b = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud91-b".to_owned(),
                exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        fs::write(&path_a, &html_a).unwrap();
        fs::write(&path_b, &html_b).unwrap();
        let orig_a_sha = Sha256Digest::of(&html_a);

        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_some() {
            let options = build_window_options(StartupDisplayMode::Windowed);
            let dir_clone = dir.clone();
            let path_a_c = path_a.clone();
            let path_b_c = path_b.clone();
            let completed = std::rc::Rc::new(std::cell::Cell::new(false));
            let completed_ref = completed.clone();

            gpui_kit::application().run(move |cx| {
                gpui_kit::init(cx);
                bind_shell_keys(cx);
                let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                    cx.new(|cx| MainWindow::with_state(state, store, None, None, window, cx))
                });
                cx.spawn(async move |cx| {
                    let (main_win, main_view) = opened.await.expect("open MainWindow");

                    // --- AUD-91: Normal startup (workspace=None) -> cancel -> error -> open -> edit all 7+6 -> dirty refusal -> recovery -> save_as -> reload ---
                    main_win
                        .update(cx, |_, window, cx| {
                            assert!(main_view.read(cx).workspace.is_none());
                            // Cancel preserves unloaded state.
                            let cancel_res = main_view.update(cx, |m, cx| {
                                m.handle_open_dialog_result(Ok(None), window, cx)
                            });
                            assert_eq!(cancel_res, Ok(false));
                            assert!(main_view.read(cx).workspace.is_none());

                            // Missing file load error preserves state and records error.
                            let err_res = main_view.update(cx, |m, cx| {
                                m.handle_open_dialog_result(
                                    Ok(Some(vec![dir_clone.join("nonexistent.html")])),
                                    window,
                                    cx,
                                )
                            });
                            assert!(err_res.is_err());
                            assert!(main_view.read(cx).workspace.is_none());
                            assert!(main_view.read(cx).open_error.is_some());

                            // Open sheet_a through the exact product dialog-result path!
                            let open_res = main_view.update(cx, |m, cx| {
                                m.handle_open_dialog_result(
                                    Ok(Some(vec![path_a_c.clone()])),
                                    window,
                                    cx,
                                )
                            });
                            assert_eq!(open_res, Ok(true));
                            assert!(main_view.read(cx).workspace.is_some());
                            assert!(main_view.read(cx).open_error.is_none());

                            // Edit Name via MainWindow InputState (each event flushes GPUI subscriptions on update exit).
                            let name_input = main_view.read(cx).name_input.clone();
                            name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "通常起動勇者", window, cx);
                            });
                        })
                        .expect("AUD-91 open and name edit");

                    let profile_entries = [
                        (ProfileField::BasicSettings, "基本設定の値"),
                        (ProfileField::Appearance, "外見の値"),
                        (ProfileField::Personality, "性格の値"),
                        (ProfileField::SpeechStyle, "話し方の値"),
                        (ProfileField::Background, "背景の値"),
                        (ProfileField::TalentsAndRole, "特技役割の値"),
                        (ProfileField::OtherFeatures, "その他の値"),
                    ];
                    for (field, text) in profile_entries {
                        main_win
                            .update(cx, |_, window, cx| {
                                let ws = main_view.read(cx).workspace.clone().unwrap();
                                ws.update(cx, |w, cx| {
                                    assert!(w.set_expanded_profile(field));
                                    cx.notify();
                                });
                                main_view.update(cx, |m, cx| {
                                    m.sync_inputs_from_workspace(window, cx);
                                });
                            })
                            .expect("AUD-91 switch accordion field");
                        main_win
                            .update(cx, |_, window, cx| {
                                let prof_area = main_view.read(cx).profile_area.clone();
                                prof_area.update(cx, |s, cx| {
                                    s.replace_text_in_range(None, text, window, cx);
                                });
                            })
                            .expect("AUD-91 profile edit");
                    }

                    main_win
                        .update(cx, |_, window, cx| {
                            let ws = main_view.read(cx).workspace.clone().unwrap();
                            let status_entries = [
                                (StatusField::Strength, StatusRank::S),
                                (StatusField::Endurance, StatusRank::A),
                                (StatusField::Intelligence, StatusRank::B),
                                (StatusField::MentalStrength, StatusRank::C),
                                (StatusField::Agility, StatusRank::D),
                                (StatusField::Luck, StatusRank::S),
                            ];
                            ws.update(cx, |w, cx| {
                                for (sf, rank) in status_entries {
                                    w.edit_status_rank(sf, rank).unwrap();
                                }
                                cx.notify();
                            });

                            // Dirty switch refusal: attempting to open sheet_b while dirty is refused!
                            let dirty_switch = main_view.update(cx, |m, cx| {
                                m.open_sheet_from_path(path_b_c.clone(), window, cx)
                            });
                            assert!(dirty_switch.is_err());
                            assert!(main_view.read(cx).open_error.is_some());
                            assert_eq!(
                                ws.read(cx).session().name_value(),
                                Some("通常起動勇者")
                            );

                            // Recovery checkpoint -> restart -> save_as -> reload verifies ALL 7+6 fields!
                            let mut rec_store =
                                RecoveryStore::open(dir_clone.join("rec-91")).unwrap();
                            let cp = ws.update(cx, |w, _| {
                                w.save_recovery_checkpoint(&mut rec_store).unwrap()
                            });
                            let mut restarted = SheetWorkspace::open_file(
                                &path_a_c,
                                ProcessSaveGate::new(),
                                &WindowsSaveOps,
                            )
                            .unwrap();
                            restarted.apply_recovered_checkpoint(&cp).unwrap();
                            let saved_a = dir_clone.join("saved_a.html");
                            restarted
                                .save_as(&saved_a, &SaveDestination::New, &WindowsSaveOps)
                                .unwrap();
                            assert_eq!(
                                Sha256Digest::of(&fs::read(&path_a_c).unwrap()),
                                orig_a_sha
                            );
                            let reloaded =
                                load_character_sheet(fs::read(&saved_a).unwrap()).unwrap();
                            assert_eq!(reloaded.name_value(), Some("通常起動勇者"));
                            for (field, text) in profile_entries {
                                assert_eq!(reloaded.profile_value(field), Some(text));
                            }
                            for (sf, rank) in status_entries {
                                assert_eq!(reloaded.status_rank(sf), Some(rank));
                            }
                            println!("[AUD-91] normal startup open + cancel/error/dirty-refusal + all 7 profile & 6 status reload PASS");

                            // Undo all 14 edits to return to clean baseline so we can switch to sheet_b later.
                            ws.update(cx, |w, cx| {
                                while w.dirty() {
                                    assert!(w.undo().unwrap());
                                }
                                assert!(w.set_expanded_profile(ProfileField::BasicSettings));
                                cx.notify();
                            });
                        })
                        .expect("AUD-91 verify reload and undo");

                    // --- AUD-92: Real 2-window MainWindow + CompareWindow sync, rapid click, Ctrl+Z/Ctrl+Y with focused inputs, Ctrl+Shift+P ---
                    main_win
                        .update(cx, |_, _, cx| {
                            // Rapid double-click on open_compare_window: only ONE window opens.
                            main_view.update(cx, |m, cx| {
                                m.open_compare_window(cx);
                                m.open_compare_window(cx);
                            });
                        })
                        .expect("open compare window");

                    // Yield to event loop so async open_window finishes.
                    for _ in 0..20 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(15))
                            .await;
                        let ready =
                            main_view.read_with(cx, |m, _| m.detached_compare.is_some());
                        if ready {
                            break;
                        }
                    }

                    let (cmp_handle, cmp_view, ws_entity) = main_view.read_with(cx, |m, _| {
                        let entry = m
                            .detached_compare
                            .clone()
                            .expect("CompareWindow must be open");
                        (
                            entry.handle,
                            entry.view.upgrade().expect("live CompareWindow"),
                            m.workspace.clone().unwrap(),
                        )
                    });

                    // Verify MainWindow edit -> CompareWindow sync (no extra history) -> CompareWindow focused Ctrl+Z -> MainWindow focused Ctrl+Y!
                    main_win
                        .update(cx, |_, window, cx| {
                            assert_eq!(
                                ws_entity.read(cx).compare_mode(),
                                ProfileCompareMode::DetachedWindow
                            );
                            let prof_area = main_view.read(cx).profile_area.clone();
                            prof_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "主窓二窓編集", window, cx);
                            });
                        })
                        .expect("main edit");
                    let gen_after_main_edit = ws_entity.read_with(cx, |w, _| w.generation());

                    // Check CompareWindow synced text WITHOUT advancing SessionGeneration, then focus left_area and press Ctrl+Z!
                    cmp_handle
                        .update(cx, |_, window, cx| {
                            cmp_view.update(cx, |cmp, cx| {
                                cmp.sync_from_workspace(window, cx);
                                assert_eq!(cmp.left_area.read(cx).value().as_ref(), "主窓二窓編集");
                                assert_eq!(ws_entity.read(cx).generation(), gen_after_main_edit);

                                // Focus left_area and dispatch real Ctrl+Z -> MUST undo shared Session (not just local widget)!
                                let fh = cmp.left_area.read(cx).focus_handle(cx);
                                window.focus(&fh, cx);
                            });
                            let ks = Keystroke::parse("ctrl-z").unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                        })
                        .expect("compare ctrl-z");
                    assert!(!ws_entity.read_with(cx, |w, _| w.dirty()));
                    assert_eq!(
                        ws_entity.read_with(cx, |w, _| {
                            w.session()
                                .profile_value(ProfileField::BasicSettings)
                                .map(str::to_owned)
                        }),
                        Some(String::new())
                    );

                    // MainWindow sees undone state; focus profile_area and dispatch real Ctrl+Y -> shared Redo!
                    main_win
                        .update(cx, |_, window, cx| {
                            main_view.update(cx, |m, cx| m.sync_inputs_from_workspace(window, cx));
                            assert_eq!(main_view.read(cx).profile_area.read(cx).value().as_ref(), "");
                            let fh = main_view.read(cx).profile_area.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            let ks = Keystroke::parse("ctrl-y").unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                        })
                        .expect("main ctrl-y");
                    assert!(ws_entity.read_with(cx, |w, _| w.dirty()));
                    assert_eq!(
                        ws_entity.read_with(cx, |w, _| {
                            w.session()
                                .profile_value(ProfileField::BasicSettings)
                                .map(str::to_owned)
                        }),
                        Some("主窓二窓編集".to_owned())
                    );

                    // CompareWindow edits right_area (Personality) -> MainWindow focused Ctrl+Z -> CompareWindow focused Ctrl+Y!
                    cmp_handle
                        .update(cx, |_, window, cx| {
                            let right_area = cmp_view.read(cx).right_area.clone();
                            right_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "別窓からの性格編集", window, cx);
                            });
                        })
                        .expect("compare edit right");
                    assert_eq!(
                        ws_entity.read_with(cx, |w, _| {
                            w.session()
                                .profile_value(ProfileField::Personality)
                                .map(str::to_owned)
                        }),
                        Some("別窓からの性格編集".to_owned())
                    );

                    main_win
                        .update(cx, |_, window, cx| {
                            let fh = main_view.read(cx).profile_area.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            let ks = Keystroke::parse("ctrl-z").unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                        })
                        .expect("main ctrl-z after compare edit");
                    assert_eq!(
                        ws_entity.read_with(cx, |w, _| {
                            w.session()
                                .profile_value(ProfileField::Personality)
                                .map(str::to_owned)
                        }),
                        Some(String::new())
                    );

                    cmp_handle
                        .update(cx, |_, window, cx| {
                            let fh = cmp_view.read(cx).right_area.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            let ks = Keystroke::parse("ctrl-y").unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                        })
                        .expect("compare ctrl-y");
                    assert_eq!(
                        ws_entity.read_with(cx, |w, _| {
                            w.session()
                                .profile_value(ProfileField::Personality)
                                .map(str::to_owned)
                        }),
                        Some("別窓からの性格編集".to_owned())
                    );

                    // Ctrl+Shift+P on MainWindow while detached window is open MUST close real window & preserve history!
                    main_win
                        .update(cx, |_, window, cx| {
                            let fh = main_view.read(cx).focus_handle.clone();
                            window.focus(&fh, cx);
                            let ks = Keystroke::parse("ctrl-shift-p").unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                            assert!(main_view.read(cx).detached_compare.is_none());
                            assert_eq!(
                                ws_entity.read(cx).compare_mode(),
                                ProfileCompareMode::Hidden
                            );
                            // History preserved after close!
                            ws_entity.update(cx, |w, cx| {
                                assert!(w.undo().unwrap());
                                assert!(w.undo().unwrap());
                                assert!(!w.dirty());
                                cx.notify();
                            });
                            println!("[AUD-92] real 2-window edit/Ctrl+Z/Ctrl+Y/Ctrl+Shift+P close & history PASS");

                            // Switch cleanly to sheet_b and open a fresh CompareWindow for AUD-93!
                            assert!(
                                main_view
                                    .update(cx, |m, cx| m.open_sheet_from_path(
                                        path_b_c.clone(),
                                        window,
                                        cx
                                    ))
                                    .is_ok()
                            );
                            main_view.update(cx, |m, cx| m.open_compare_window(cx));
                        })
                        .expect("AUD-92 close and switch to sheet_b");

                    for _ in 0..20 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(15))
                            .await;
                        let ready =
                            main_view.read_with(cx, |m, _| m.detached_compare.is_some());
                        if ready {
                            break;
                        }
                    }

                    let (cmp_b, cmp_b_view, ws_b) = main_view.read_with(cx, |m, _| {
                        let entry = m
                            .detached_compare
                            .clone()
                            .expect("CompareWindow B must open");
                        (
                            entry.handle,
                            entry.view.upgrade().expect("live CompareWindow B"),
                            m.workspace.clone().unwrap(),
                        )
                    });

                    // --- AUD-93: Real GPUI IME composition in CompareWindow locks target across both windows ---
                    let gen_b0 = ws_b.read_with(cx, |w, _| w.generation());
                    cmp_b
                        .update(cx, |_, window, cx| {
                            let left_area = cmp_b_view.read(cx).left_area.clone();
                            left_area.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "へんかんちゅう",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                            assert!(left_area.read(cx).is_composing());
                        })
                        .expect("start IME in compare window");

                    // Verify MainWindow sees shared IME lock, blocks field switch/compare toggle/open/Undo, and preedit is absent from Session & Recovery!
                    main_win
                        .update(cx, |_, window, cx| {
                            assert!(ws_b.read(cx).is_ime_composing());
                            assert!(main_view.read(cx).is_any_input_composing(cx));
                            assert!(!ws_b.update(cx, |w, _| w.set_expanded_profile(ProfileField::Appearance)));
                            assert!(!ws_b.read(cx).can_close_or_switch_context());
                            assert!(
                                main_view
                                    .update(cx, |m, cx| m.open_sheet_from_path(
                                        path_a_c.clone(),
                                        window,
                                        cx
                                    ))
                                    .is_err()
                            );
                            let mut rec_b = RecoveryStore::open(dir_clone.join("rec-93")).unwrap();
                            let cp_b = ws_b.update(cx, |w, _| {
                                w.save_recovery_checkpoint(&mut rec_b).unwrap()
                            });
                            assert!(!cp_b.payload.contains("へんかんちゅう"));
                            assert!(!ws_b.read(cx).dirty());
                            assert_eq!(ws_b.read(cx).generation(), gen_b0);
                        })
                        .expect("verify shared IME lock in main window");

                    // Cancel IME in CompareWindow -> zero history added, lock cleared!
                    cmp_b
                        .update(cx, |_, window, cx| {
                            let left_area = cmp_b_view.read(cx).left_area.clone();
                            left_area.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "", None, window, cx);
                                s.unmark_text(window, cx);
                            });
                            assert!(!left_area.read(cx).is_composing());
                        })
                        .expect("cancel IME");

                    main_win
                        .update(cx, |_, _, cx| {
                            assert!(!ws_b.read(cx).is_ime_composing());
                            assert!(!ws_b.read(cx).dirty());
                            assert_eq!(ws_b.read(cx).generation(), gen_b0);
                        })
                        .expect("verify cancel IME");

                    // Second IME composition commits ONCE to locked BasicSettings!
                    cmp_b
                        .update(cx, |_, window, cx| {
                            let left_area = cmp_b_view.read(cx).left_area.clone();
                            left_area.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "かくてい",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        })
                        .expect("start second IME");
                    cmp_b
                        .update(cx, |_, window, cx| {
                            let left_area = cmp_b_view.read(cx).left_area.clone();
                            left_area.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "別窓IME確定", window, cx);
                            });
                            assert!(!left_area.read(cx).is_composing());
                        })
                        .expect("commit IME");

                    main_win
                        .update(cx, |_, window, cx| {
                            main_view.update(cx, |m, cx| m.sync_inputs_from_workspace(window, cx));
                            assert!(!ws_b.read(cx).is_ime_composing());
                            assert_eq!(
                                ws_b.read(cx)
                                    .session()
                                    .profile_value(ProfileField::BasicSettings),
                                Some("別窓IME確定")
                            );
                            assert_eq!(
                                ws_b.read(cx)
                                    .session()
                                    .profile_value(ProfileField::Appearance),
                                Some("")
                            );
                            assert_eq!(
                                main_view.read(cx).profile_area.read(cx).value().as_ref(),
                                "別窓IME確定"
                            );
                            // Single undo returns completely to baseline (proves single commit!).
                            ws_b.update(cx, |w, cx| {
                                assert!(w.undo().unwrap());
                                assert!(!w.dirty());
                                cx.notify();
                            });
                            println!("[AUD-93] real 2-window IME target lock + cancel + single commit PASS");
                        })
                        .expect("verify single IME commit");

                    completed_ref.set(true);
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });

            assert!(
                completed.get(),
                "real 2-window GPUI integration must complete"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn v3_rename_identity_and_legacy_data_preservation() {
        use sheet_app::{RecoveryStore, V230_HKCU_BASE_KEY};

        // 1. Official v3 Desktop window title & Japanese display title.
        let opts = build_window_options(StartupDisplayMode::Windowed);
        assert_eq!(
            opts.titlebar
                .and_then(|t| t.title)
                .map(|s| s.to_string())
                .as_deref(),
            Some("Saga & Seeker Character Sheet Editor Desktop")
        );
        assert_eq!(
            V3_DESKTOP_DISPLAY_TITLE,
            "Saga & Seeker キャラクターシートエディタ Desktop"
        );
        assert_eq!(
            V230_HKCU_BASE_KEY, r"Software\shirogitsune-lab\SagaSeekerSkillEditor",
            "legacy v2.3.0 read-only HKCU key must stay unchanged for migration"
        );

        // 2. Existing v3 storage directory (`SagaSeekerSkillEditorV3`) & recovery checkpoint inheritance.
        let dir = temp_dir("v3-rename-inherit");
        let legacy_v3_dir = dir.join("SagaSeekerSkillEditorV3");
        fs::create_dir_all(&legacy_v3_dir).unwrap();
        let settings_path = legacy_v3_dir.join("settings.ini");
        let store = SettingsStore::new(&settings_path);
        store
            .save_v3(&AppSettings {
                theme: ThemeMode::Dark,
                basic_background: BackgroundMode::Image,
                startup_display: StartupDisplayMode::Maximized,
            })
            .unwrap();
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let loaded = G1ShellState::load(&store, &empty_legacy, true);
        assert_eq!(loaded.settings().theme, ThemeMode::Dark);
        assert_eq!(loaded.settings().basic_background, BackgroundMode::Image);
        assert_eq!(
            loaded.settings().startup_display,
            StartupDisplayMode::Maximized
        );

        let rec_dir = legacy_v3_dir.join("recovery");
        let sheet_path = dir.join("rename_sheet.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "v3-rename".to_owned(),
                exported_at: "2026-12-29T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        fs::write(&sheet_path, &html).unwrap();
        let mut ws =
            SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                .unwrap();
        ws.edit_name("改名前チェックポイント").unwrap();
        let mut rec_store = RecoveryStore::open(&rec_dir).unwrap();
        ws.save_recovery_checkpoint(&mut rec_store).unwrap();

        let reopened_store = RecoveryStore::open(&rec_dir).unwrap();
        let recovered = reopened_store
            .scan_latest_valid()
            .expect("existing recovery checkpoint must be detected after rename");
        let mut ws2 =
            SheetWorkspace::open_file(&sheet_path, ProcessSaveGate::new(), &WindowsSaveOps)
                .unwrap();
        ws2.apply_recovered_checkpoint(&recovered).unwrap();
        assert_eq!(ws2.session().name_value(), Some("改名前チェックポイント"));
        assert!(ws2.dirty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn aud_94_95_real_window_compare_lifecycle_and_ime_close_guard() {
        // 1. Always-on CI checks: Alt+F4 keybinding & pure close guard wiring.
        let bindings = shell_keybindings();
        let has_alt_f4 = bindings.iter().any(|b| {
            b.keystrokes().len() == 1
                && b.keystrokes()[0].inner() == &Keystroke::parse("alt-f4").unwrap()
                && b.action().name() == "g1_shell::CloseWindow"
        });
        assert!(
            has_alt_f4,
            "AUD-95: alt-f4 must bind to g1_shell::CloseWindow"
        );

        let guard = MainCloseGuardState::new();
        assert_eq!(
            guard.evaluate(true, false),
            CloseRequestDecision::BlockImeComposing
        );
        assert_eq!(
            guard.evaluate(true, true),
            CloseRequestDecision::BlockImeComposing
        );
        assert_eq!(
            guard.evaluate(false, true),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );
        assert_eq!(
            guard.evaluate(false, false),
            CloseRequestDecision::AllowClose
        );

        // 2. Real Windows 11 GPUI window lifecycle & IME close-guard verification.
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[AUD-94/95] CI_ONLY: state-transition and Alt+F4 keybinding checks executed; real GPUI window checks skipped (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset). Manual OS-window and physical Japanese IME remain 未判定; standalone QuitApp UI/shortcut is currently unconnected."
            );
            return;
        }
        let dir = temp_dir("aud94-95-real");
        let settings_path = dir.join("settings-v3.ini");
        let store = SettingsStore::new(&settings_path);
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let state = G1ShellState::load(&store, &empty_legacy, false);
        let sheet_path = dir.join("aud94_95.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud94-95".to_owned(),
                exported_at: "2026-12-29T00:00:00.0000000Z".to_owned(),
            },
        )
        .unwrap();
        fs::write(&sheet_path, &html).unwrap();

        let options = build_window_options(StartupDisplayMode::Windowed);
        let completed = std::rc::Rc::new(std::cell::Cell::new(false));
        let completed_ref = completed.clone();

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

                // Helper loop yields briefly for async open/close processing.
                // (a) Open CompareWindow -> simulate OS close (remove_window) -> verify weak ref dropped & reopen works!
                main_win
                    .update(cx, |_, _, cx| {
                        main_view.update(cx, |m, cx| m.open_compare_window(cx));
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
                let (cmp1_handle, cmp1_id, cmp1_weak, ws_entity) =
                    main_view.read_with(cx, |m, _| {
                        let e = m.detached_compare.clone().expect("CompareWindow 1 open");
                        (e.handle, e.window_id, e.view, m.workspace.clone().unwrap())
                    });
                cmp1_handle
                    .update(cx, |_, window, _| window.remove_window())
                    .unwrap();
                for _ in 0..10 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(15))
                        .await;
                }
                cx.update(|cx| {
                    assert!(main_view.read(cx).detached_compare.is_none());
                    assert!(
                        cmp1_weak.upgrade().is_none(),
                        "AUD-94: CompareWindow entity must be dropped after OS close (no strong-ref leak)"
                    );
                    assert_eq!(ws_entity.read(cx).detached_window_token(), None);
                    assert_eq!(ws_entity.read(cx).compare_mode(), ProfileCompareMode::Hidden);
                });

                // (b) Reopen CompareWindow -> dispatch real Alt+F4 -> verify clean close & reopen!
                main_win
                    .update(cx, |_, _, cx| {
                        main_view.update(cx, |m, cx| m.open_compare_window(cx));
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
                let (cmp2_handle, cmp2_weak) = main_view.read_with(cx, |m, _| {
                    let e = m.detached_compare.clone().expect("CompareWindow 2 reopened");
                    (e.handle, e.view)
                });
                cmp2_handle
                    .update(cx, |_, window, cx| {
                        let view = cmp2_weak.upgrade().expect("live CompareWindow 2");
                        let fh = view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        let ks = Keystroke::parse("alt-f4").unwrap();
                        window.dispatch_keystroke(ks.clone(), cx);
                        window.dispatch_event(
                            PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                            cx,
                        );
                    })
                    .unwrap();
                for _ in 0..10 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(15))
                        .await;
                }
                cx.update(|cx| {
                    assert!(main_view.read(cx).detached_compare.is_none());
                    assert!(cmp2_weak.upgrade().is_none());
                    assert_eq!(ws_entity.read(cx).compare_mode(), ProfileCompareMode::Hidden);
                });

                // (c) Reopen CompareWindow 3 + stale window_closed notification ignored!
                for _ in 0..2 {
                    main_win
                        .update(cx, |_, _, cx| {
                            main_view.update(cx, |m, cx| m.open_compare_window(cx));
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
                    main_win
                        .update(cx, |_, _, cx| {
                            main_view.update(cx, |m, cx| m.close_detached_compare_window(cx));
                        })
                        .unwrap();
                    for _ in 0..10 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(15))
                            .await;
                    }
                }
                main_win
                    .update(cx, |_, _, cx| {
                        main_view.update(cx, |m, cx| m.open_compare_window(cx));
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
                let (cmp3_handle, cmp3_weak) = main_view.read_with(cx, |m, _| {
                    let e = m.detached_compare.clone().expect("CompareWindow 3 open");
                    (e.handle, e.view)
                });
                main_win
                    .update(cx, |_, _, cx| {
                        let ignored = main_view.update(cx, |m, cx| {
                            m.handle_other_window_closed(cmp1_id, cx)
                        });
                        assert!(!ignored, "stale WindowId must not clear live CompareWindow 3");
                        assert!(main_view.read(cx).detached_compare.is_some());
                    })
                    .unwrap();
                println!("[AUD-94] OS close + Alt+F4 + weak-drop + 3-cycle reopen + stale WindowId PASS");

                // (d) AUD-95: MainWindow IME composing blocks OS close, Alt+F4, and QuitApp.
                main_win
                    .update(cx, |_, window, cx| {
                        let name_input = main_view.read(cx).name_input.clone();
                        name_input.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "しゅまどへんかん", None, window, cx);
                        });
                        let allowed = main_view.update(cx, |m, cx| {
                            m.handle_os_close_request(window, cx)
                        });
                        assert!(!allowed, "AUD-95: MainWindow close must be blocked while composing");
                        assert!(!ws_entity.read(cx).dirty());
                        assert_eq!(ws_entity.read(cx).session().name_value(), Some(""));
                        let fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        let ks = Keystroke::parse("alt-f4").unwrap();
                        window.dispatch_keystroke(ks.clone(), cx);
                        window.dispatch_event(
                            PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                            cx,
                        );
                        // Also verify direct QuitApp action dispatch routes through the same IME close guard.
                        window.dispatch_action(Box::new(QuitApp), cx);
                    })
                    .unwrap();
                cx.update(|cx| {
                    assert_eq!(cx.windows().len(), 2, "MainWindow must stay open during IME (Alt+F4 & QuitApp)");
                });
                main_win
                    .update(cx, |_, window, cx| {
                        let name_input = main_view.read(cx).name_input.clone();
                        name_input.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "", None, window, cx);
                            s.unmark_text(window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, _, cx| {
                        assert!(!ws_entity.read(cx).is_ime_composing());
                        assert!(!ws_entity.read(cx).dirty());
                    })
                    .unwrap();

                // (e) AUD-95: CompareWindow IME composing blocks BOTH MainWindow close and CompareWindow Alt+F4!
                cmp3_handle
                    .update(cx, |_, window, cx| {
                        let cmp_view = cmp3_weak.upgrade().expect("live CompareWindow 3");
                        let left_area = cmp_view.read(cx).left_area.clone();
                        left_area.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "べつまどへんかん", None, window, cx);
                        });
                        let fh = cmp_view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        let ks = Keystroke::parse("alt-f4").unwrap();
                        window.dispatch_keystroke(ks.clone(), cx);
                        window.dispatch_event(
                            PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                            cx,
                        );
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let allowed = main_view.update(cx, |m, cx| {
                            m.handle_os_close_request(window, cx)
                        });
                        assert!(!allowed, "AUD-95: MainWindow close must be blocked during CompareWindow IME");
                    })
                    .unwrap();
                cmp3_handle
                    .update(cx, |_, window, cx| {
                        let cmp_view = cmp3_weak.upgrade().expect("live CompareWindow 3");
                        let left_area = cmp_view.read(cx).left_area.clone();
                        left_area.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "", None, window, cx);
                            s.unmark_text(window, cx);
                        });
                    })
                    .unwrap();

                // (f) Commit MainWindow IME -> single dirty edit -> confirm guard & cancel keep window open.
                main_win
                    .update(cx, |_, window, cx| {
                        let name_input = main_view.read(cx).name_input.clone();
                        name_input.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "かくてい", None, window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        let name_input = main_view.read(cx).name_input.clone();
                        name_input.update(cx, |s, cx| {
                            s.replace_text_in_range(None, "確定名", window, cx);
                        });
                    })
                    .unwrap();
                main_win
                    .update(cx, |_, window, cx| {
                        assert!(ws_entity.read(cx).dirty());
                        assert_eq!(
                            main_view.read(cx).evaluate_close_request(cx),
                            CloseRequestDecision::ConfirmUnsavedDiscard
                        );
                        main_view.update(cx, |m, _| assert!(m.close_guard.begin_unsaved_confirm()));
                        assert_eq!(
                            main_view.read(cx).evaluate_close_request(cx),
                            CloseRequestDecision::IgnoreDuplicateInFlight
                        );
                        let proceeded = main_view.update(cx, |m, cx| {
                            m.apply_unsaved_close_confirmation(false, window, cx)
                        });
                        assert!(!proceeded);
                        assert_eq!(
                            ws_entity.read(cx).session().name_value(),
                            Some("確定名")
                        );
                        // Undo single commit -> clean -> close allowed.
                        ws_entity.update(cx, |w, cx| {
                            assert!(w.undo().unwrap());
                            assert!(!w.dirty());
                            cx.notify();
                        });
                    })
                    .unwrap();
                println!("[AUD-95] real-window Main/Compare IME close guard + confirm cancel + single undo PASS");

                // (g) AUD-94: Closing MainWindow while CompareWindow 3 is open MUST also close CompareWindow 3!
                let cmp3_id = main_view
                    .read_with(cx, |m, _| m.detached_compare.as_ref().map(|e| e.window_id))
                    .expect("CompareWindow 3 id");
                let main_id = main_win.window_id();
                let main_closed = std::rc::Rc::new(std::cell::Cell::new(false));
                let cmp3_closed = std::rc::Rc::new(std::cell::Cell::new(false));
                let mc_flag = main_closed.clone();
                let c3_flag = cmp3_closed.clone();
                let completed_on_close = completed_ref.clone();
                let sub = cx.update(|cx| {
                    cx.on_window_closed(move |_, wid| {
                        if wid == main_id {
                            mc_flag.set(true);
                        } else if wid == cmp3_id {
                            c3_flag.set(true);
                        }
                        if mc_flag.get() && c3_flag.get() {
                            println!("[AUD-94] MainWindow close cascade closes live CompareWindow PASS");
                            completed_on_close.set(true);
                        }
                    })
                });
                main_win
                    .update(cx, |_, window, _| window.remove_window())
                    .unwrap();
                for _ in 0..15 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(15))
                        .await;
                    if main_closed.get() && cmp3_closed.get() {
                        break;
                    }
                }
                drop(sub);
                assert!(main_closed.get(), "MainWindow must close");
                assert!(
                    cmp3_closed.get(),
                    "AUD-94: closing MainWindow must close live CompareWindow (no orphan window)"
                );
                cx.update(|cx| {
                    assert!(cx.windows().is_empty());
                    assert!(cmp3_weak.upgrade().is_none());
                    cx.quit();
                });
            })
            .detach();
        });

        assert!(completed.get(), "AUD-94/95 real-window test must complete");
        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn g3b_05_keyboard_actions_dnd_themes_and_real_window_tab4() {
        // 1. Always-on CI checks: Alt+Up / Alt+Down bindings, 3-theme palette tokens, and status badges.
        let bindings = shell_keybindings();
        for (key, action_name) in [
            ("alt-up", "g1_shell::MovePersonalityUp"),
            ("alt-down", "g1_shell::MovePersonalityDown"),
        ] {
            assert!(
                bindings.iter().any(|b| {
                    b.keystrokes().len() == 1
                        && b.keystrokes()[0].inner() == &Keystroke::parse(key).unwrap()
                        && b.action().name() == action_name
                }),
                "R4-G3b: {key} must bind to {action_name}"
            );
        }
        assert!(TabId::Personalities.is_connected());
        assert_eq!(TabId::Personalities.tab_bar_label(), "性格キーワード");
        for theme in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
            let pal = ThemePalette::for_theme(theme);
            assert_ne!(pal.foreground, pal.card_bg);
            assert_ne!(pal.accent, pal.panel_bg);
            assert_eq!(pal.high_contrast, theme == ThemeMode::HighContrast);
        }

        // 2. Real Windows 11 GPUI window Tab 4 verification (IME search guard, Enter, Alt+Up/Down, CompareWindow sync).
        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3B] CI_ONLY: keybinding, Tab 4 label, and 3-theme palette checks executed; real GPUI Tab 4 window checks skipped (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset). Manual 4-condition visual DPI and physical Japanese IME remain 未判定."
            );
            return;
        }
        let dir = temp_dir("g3b-05-real");
        let store = SettingsStore::new(dir.join("settings-v3.ini"));
        let empty_legacy = MockLegacyReader {
            values: BTreeMap::new(),
        };
        let state = G1ShellState::load(&store, &empty_legacy, false);
        let sheet_path = dir.join("g3b_05.html");
        let html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "g3b-05".to_owned(),
                exported_at: "2026-12-30T00:00:00.0000000Z".to_owned(),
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
                let (kw1, kw2) = main_view.read_with(cx, |m, _| {
                    let all = m.personality_tab.catalog().all();
                    (all[0].clone(), all[1].clone())
                });

                // Switch to Tab 4 via Alt+4 and verify IME composition on search input blocks add/tab switch/close.
                main_win
                    .update(cx, |_, window, cx| {
                        let fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        let ks = Keystroke::parse("alt-4").unwrap();
                        window.dispatch_keystroke(ks.clone(), cx);
                        window
                            .dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
                        assert_eq!(main_view.read(cx).state.active_tab(), TabId::Personalities);

                        // Select kw1 candidate, start IME in search box, press Enter -> MUST NOT add!
                        main_view.update(cx, |m, _| {
                            assert!(m.personality_tab.select_catalog_id(kw1.id));
                        });
                        let search = main_view.read(cx).personality_search_input.clone();
                        let sfh = search.read(cx).focus_handle(cx);
                        window.focus(&sfh, cx);
                        search.update(cx, |s, cx| {
                            s.replace_and_mark_text_in_range(None, "へんかん", None, window, cx);
                        });
                        assert!(search.read(cx).is_composing());
                    })
                    .unwrap();

                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(ws.read(cx).is_ime_composing());
                        // Enter during IME composition must NOT add the selected catalog keyword.
                        let ent = Keystroke::parse("enter").unwrap();
                        window.dispatch_keystroke(ent.clone(), cx);
                        window.dispatch_event(
                            PlatformInput::KeyUp(KeyUpEvent { keystroke: ent }),
                            cx,
                        );
                        assert_eq!(ws.read(cx).personalities().len(), 0);
                        // Tab switch & close must be blocked while search IME is active.
                        let ks = Keystroke::parse("alt-1").unwrap();
                        window.dispatch_keystroke(ks.clone(), cx);
                        window
                            .dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
                        assert_eq!(main_view.read(cx).state.active_tab(), TabId::Personalities);
                        let allowed =
                            main_view.update(cx, |m, cx| m.handle_os_close_request(window, cx));
                        assert!(!allowed);
                        // Commit search IME -> query updates, Session stays clean & 0 keywords!
                        let search = main_view.read(cx).personality_search_input.clone();
                        search.update(cx, |s, cx| {
                            s.replace_text_in_range(None, &kw1.name, window, cx);
                        });
                    })
                    .unwrap();

                main_win
                    .update(cx, |_, window, cx| {
                        let ws = main_view.read(cx).workspace.clone().unwrap();
                        assert!(!ws.read(cx).is_ime_composing());
                        assert!(!ws.read(cx).dirty());
                        assert_eq!(ws.read(cx).personalities().len(), 0);
                        // Add kw1 and kw2, select slot 1, dispatch real Alt+Up and Alt+Down!
                        main_view.update(cx, |m, cx| {
                            ws.update(cx, |w, cx| {
                                m.personality_tab.add_keyword_by_id(w, kw1.id).unwrap();
                                m.personality_tab.add_keyword_by_id(w, kw2.id).unwrap();
                                m.personality_tab.select_slot(1);
                                cx.notify();
                            });
                        });
                        let fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        let up = Keystroke::parse("alt-up").unwrap();
                        window.dispatch_keystroke(up.clone(), cx);
                        window
                            .dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: up }), cx);
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw2.id, kw1.id]
                        );
                        let down = Keystroke::parse("alt-down").unwrap();
                        window.dispatch_keystroke(down.clone(), cx);
                        window.dispatch_event(
                            PlatformInput::KeyUp(KeyUpEvent { keystroke: down }),
                            cx,
                        );
                        assert_eq!(
                            ws.read(cx)
                                .personalities()
                                .iter()
                                .map(|k| k.id)
                                .collect::<Vec<_>>(),
                            vec![kw1.id, kw2.id]
                        );
                        // Verify CompareWindow opens & syncs live personality summary without bumping generation.
                        let gen_before_cmp = ws.read(cx).generation();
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
                let ws_entity = main_view.read_with(cx, |m, _| m.workspace.clone().unwrap());
                let summary =
                    ws_entity.read_with(cx, |w, _| format_personality_summary(w.personalities()));
                assert!(summary.contains("2/6 件"));
                assert!(summary.contains(&kw1.name));
                assert!(summary.contains(&kw2.name));
                // Verify non-IME tab switch away (`alt-1`) and back (`alt-4`) preserves search query & input
                // without mutating Session or bumping generation; also verify remove/Undo/Redo sync summary.
                main_win
                    .update(cx, |_, window, cx| {
                        let gen_before_switch = ws_entity.read(cx).generation();
                        let fh = main_view.read(cx).focus_handle.clone();
                        window.focus(&fh, cx);
                        for key in ["alt-1", "alt-4"] {
                            let ks = Keystroke::parse(key).unwrap();
                            window.dispatch_keystroke(ks.clone(), cx);
                            window.dispatch_event(
                                PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }),
                                cx,
                            );
                        }
                        assert_eq!(main_view.read(cx).state.active_tab(), TabId::Personalities);
                        assert_eq!(main_view.read(cx).personality_tab.query(), kw1.name);
                        assert_eq!(
                            main_view
                                .read(cx)
                                .personality_search_input
                                .read(cx)
                                .value()
                                .as_ref(),
                            kw1.name
                        );
                        assert_eq!(ws_entity.read(cx).generation(), gen_before_switch);

                        // Removal -> Undo -> Redo live CompareWindow summary sync.
                        main_view.update(cx, |m, cx| {
                            ws_entity.update(cx, |w, cx| {
                                m.personality_tab.remove_slot(w, 0).unwrap();
                                assert!(
                                    format_personality_summary(w.personalities())
                                        .contains("1/6 件")
                                );
                                assert!(w.undo().unwrap());
                                assert!(
                                    format_personality_summary(w.personalities())
                                        .contains("2/6 件")
                                );
                                assert!(w.redo().unwrap());
                                assert!(
                                    format_personality_summary(w.personalities())
                                        .contains("1/6 件")
                                );
                                cx.notify();
                            });
                        });
                        main_view.update(cx, |m, cx| m.close_detached_compare_window(cx));
                    })
                    .unwrap();
                println!(
                    "[R4-G3B] real-window Tab 4 IME guard + Alt+Up/Down + CompareWindow sync PASS"
                );
                completed_ref.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        assert!(completed.get(), "R4-G3b real-window test must complete");
        let _ = fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn aud_136_close_guard_saved_edited_uncommitted_and_ime_recovery() {
        // Always-on CI model check for MainCloseGuardState across all 4 states.
        let mut g = MainCloseGuardState::default();
        assert_eq!(g.evaluate(false, false), CloseRequestDecision::AllowClose);
        assert_eq!(
            g.evaluate(true, false),
            CloseRequestDecision::BlockImeComposing
        );
        assert_eq!(
            g.evaluate(false, true),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );
        assert!(g.begin_unsaved_confirm());
        assert_eq!(
            g.evaluate(false, true),
            CloseRequestDecision::IgnoreDuplicateInFlight
        );
        assert!(!g.resolve_unsaved_confirm(false, false));
        assert_eq!(
            g.evaluate(false, true),
            CloseRequestDecision::ConfirmUnsavedDiscard
        );
        assert!(g.begin_unsaved_confirm());
        assert!(g.resolve_unsaved_confirm(true, false));

        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[AUD-136] CI_SKIPPED_REAL_WINDOW: aud_136 real GPUI window close-guard test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        let dir = temp_dir("aud136-close-guard");
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Light,
                basic_background: BackgroundMode::None,
                ..AppSettings::default()
            },
            false,
        );
        let sheet_html = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud136".to_owned(),
                exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("blank sheet");
        let sheet_html_2 = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "aud136-b".to_owned(),
                exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("blank sheet 2");

        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(60.0), px(60.0)),
                size(px(1180.0), px(800.0)),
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
                    mw.open_sheet_from_bytes("aud136.html".to_owned(), sheet_html, window, cx)
                        .expect("open sheet");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                // 1. Saved (clean) state: X / Alt+F4 both evaluate AllowClose.
                main_win
                    .update(cx, |_, _, cx| {
                        let v = view.read(cx);
                        assert_eq!(
                            v.evaluate_close_request(cx),
                            CloseRequestDecision::AllowClose
                        );
                    })
                    .unwrap();

                // 2. Edited (dirty) state: close blocked -> cancel preserves -> undo cleans -> close allowed.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.workspace.as_ref().unwrap().update(cx, |w, cx| {
                                w.edit_name("AUD136変更名").unwrap();
                                cx.notify();
                            });
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            assert!(v.close_guard.begin_unsaved_confirm());
                            assert!(!v.apply_unsaved_close_confirmation(false, window, cx));
                            assert_eq!(
                                v.workspace
                                    .as_ref()
                                    .unwrap()
                                    .read(cx)
                                    .session()
                                    .name_value(),
                                Some("AUD136変更名")
                            );
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            // Undo back to clean.
                            v.workspace.as_ref().unwrap().update(cx, |w, cx| {
                                assert!(w.undo().unwrap());
                                cx.notify();
                            });
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::AllowClose
                            );
                        });
                    })
                    .unwrap();

                // 3. Skill-uncommitted-only state (ws.dirty() == false): X / Alt+F4 & open-sheet blocked,
                //    cancel preserves draft, discard recovers & allows close.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let ws_ref = v.workspace.as_ref().unwrap().clone();
                            assert!(!ws_ref.read(cx).dirty());
                            v.skill_tab.update_detail_draft(
                                0,
                                "未反映スキル",
                                "未反映説明",
                                ws_ref.read(cx),
                            );
                            assert!(v.skill_tab.has_gui_uncommitted_changes());
                            assert!(!ws_ref.read(cx).dirty());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::ConfirmUnsavedDiscard
                            );
                            let open_err = v
                                .open_sheet_from_bytes(
                                    "aud136-b.html".to_owned(),
                                    sheet_html_2.clone(),
                                    window,
                                    cx,
                                )
                                .unwrap_err();
                            assert!(
                                open_err.contains("未反映"),
                                "expected uncommitted block message, got: {open_err}"
                            );
                            assert!(v.close_guard.begin_unsaved_confirm());
                            assert!(!v.apply_unsaved_close_confirmation(false, window, cx));
                            assert!(v.skill_tab.has_gui_uncommitted_changes());

                            // Discard clears uncommitted draft and recovers open/close.
                            v.skill_tab.discard_all_uncommitted_drafts();
                            assert!(!v.skill_tab.has_gui_uncommitted_changes());
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::AllowClose
                            );
                        });
                    })
                    .unwrap();

                // 4. IME composing state: blocks X / Alt+F4 with Japanese guidance, recovers when ended.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let ws_ref = v.workspace.as_ref().unwrap().clone();
                            ws_ref.update(cx, |w, cx| {
                                w.begin_ime_composition("へんかんちゅう");
                                cx.notify();
                            });
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::BlockImeComposing
                            );
                            assert!(!v.request_close_or_quit(window, cx));
                            assert!(
                                v.open_error
                                    .as_deref()
                                    .is_some_and(|m| m.contains("変換を確定または取り消してから"))
                            );
                            ws_ref.update(cx, |w, cx| {
                                w.cancel_ime_composition();
                                cx.notify();
                            });
                            assert_eq!(
                                v.evaluate_close_request(cx),
                                CloseRequestDecision::AllowClose
                            );
                        });
                    })
                    .unwrap();

                // 5. Intentional discard path on edited sheet actually closes the main window cleanly.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.workspace.as_ref().unwrap().update(cx, |w, cx| {
                                w.edit_name("破棄して閉じる確認").unwrap();
                                cx.notify();
                            });
                            assert!(v.close_guard.begin_unsaved_confirm());
                            assert!(v.apply_unsaved_close_confirmation(true, window, cx));
                        });
                    })
                    .unwrap();

                println!(
                    "[AUD-136] real-window close guard (saved/edited/uncommitted/IME/discard) PASS"
                );
                done_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });

        assert!(
            done.load(std::sync::atomic::Ordering::SeqCst),
            "aud_136 real-window test must complete"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
