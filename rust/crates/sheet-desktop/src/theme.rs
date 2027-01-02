// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G1 3-theme palette tokens (v2.3.0 / R1-B Ver D) and background decoration policy.

use gpui_kit::{Rgba, rgb};
use sheet_app::{BackgroundMode, ThemeMode};

/// Semantic status tone always paired with an explicit text badge (color + text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Normal,
    Modified,
    Warning,
    Uncertain,
}

impl StatusTone {
    pub const fn badge_text(self) -> &'static str {
        match self {
            Self::Normal => "[準備完了]",
            Self::Modified => "[未保存]",
            Self::Warning => "[読取専用]",
            Self::Uncertain => "[結果不明]",
        }
    }
}

/// Complete v2.3.0-derived color palette for one theme mode.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub canvas_bg: Rgba,
    pub panel_bg: Rgba,
    pub card_bg: Rgba,
    pub inner_bg: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub focus_ring: Rgba,
    pub status_track_bg: Rgba,
    pub status_selected_bg: Rgba,
    pub status_hover_bg: Rgba,
    pub status_divider: Rgba,
    pub status_badge_fg: Rgba,
    pub foreground: Rgba,
    pub muted: Rgba,
    pub status_normal: Rgba,
    pub status_modified: Rgba,
    pub status_warning: Rgba,
    pub status_uncertain: Rgba,
    pub high_contrast: bool,
}

impl ThemePalette {
    pub fn for_theme(theme: ThemeMode) -> Self {
        match theme {
            ThemeMode::Light => Self {
                canvas_bg: rgb(0xeaf1f8),
                panel_bg: rgb(0xf5f8fc),
                card_bg: rgb(0xffffff),
                inner_bg: rgb(0xf7fafd),
                border: rgb(0x6f7d88),
                accent: rgb(0x1f6feb),
                focus_ring: rgb(0xbc5400),
                status_track_bg: rgb(0xd6e1eb),
                status_selected_bg: rgb(0xe2f1ff),
                status_hover_bg: rgb(0xecf5fc),
                status_divider: rgb(0xdae5ed),
                status_badge_fg: rgb(0x07508a),
                foreground: rgb(0x18212b),
                muted: rgb(0x4a5866),
                status_normal: rgb(0x1a7f37),
                status_modified: rgb(0x9a6700),
                status_warning: rgb(0x9a6700),
                status_uncertain: rgb(0xcf222e),
                high_contrast: false,
            },
            ThemeMode::Dark => Self {
                canvas_bg: rgb(0x141b24),
                panel_bg: rgb(0x1b2430),
                card_bg: rgb(0x212c3a),
                inner_bg: rgb(0x18212c),
                border: rgb(0x5b6c80),
                accent: rgb(0x58a6ff),
                focus_ring: rgb(0xffab40),
                status_track_bg: rgb(0x2d3c4e),
                status_selected_bg: rgb(0x1b334f),
                status_hover_bg: rgb(0x253548),
                status_divider: rgb(0x324254),
                status_badge_fg: rgb(0x93c5fd),
                foreground: rgb(0xe6edf3),
                muted: rgb(0x9fb0c2),
                status_normal: rgb(0x82d19d),
                status_modified: rgb(0xf5c156),
                status_warning: rgb(0xf5c156),
                status_uncertain: rgb(0xff7b72),
                high_contrast: false,
            },
            ThemeMode::HighContrast => Self {
                canvas_bg: rgb(0x030303),
                panel_bg: rgb(0x0c0c0c),
                card_bg: rgb(0x000000),
                inner_bg: rgb(0x000000),
                border: rgb(0xffffff),
                accent: rgb(0x00d7ff),
                focus_ring: rgb(0xffea00),
                status_track_bg: rgb(0x000000),
                status_selected_bg: rgb(0x12262e),
                status_hover_bg: rgb(0x1a1a1a),
                status_divider: rgb(0x808080),
                status_badge_fg: rgb(0xffffff),
                foreground: rgb(0xffffff),
                muted: rgb(0xe0e0e0),
                status_normal: rgb(0x67ff91),
                status_modified: rgb(0xffea00),
                status_warning: rgb(0xffea00),
                status_uncertain: rgb(0xff5c77),
                high_contrast: true,
            },
        }
    }

    pub const fn status_color(&self, tone: StatusTone) -> Rgba {
        match tone {
            StatusTone::Normal => self.status_normal,
            StatusTone::Modified => self.status_modified,
            StatusTone::Warning => self.status_warning,
            StatusTone::Uncertain => self.status_uncertain,
        }
    }
}

/// Returns `true` ONLY when background image decoration is allowed and available:
/// - Always `false` in `HighContrast` (R2 §4.5: opaque surfaces, no background decoration).
/// - Always `false` when `pref == BackgroundMode::None`.
/// - Always `false` when no approved background image asset is available (falls back cleanly to `canvas_bg`).
#[cfg(test)]
pub const fn effective_background_enabled(
    theme: ThemeMode,
    pref: BackgroundMode,
    asset_available: bool,
) -> bool {
    if matches!(theme, ThemeMode::HighContrast) {
        return false;
    }
    matches!(pref, BackgroundMode::Image) && asset_available
}

pub const fn theme_button_label(theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::Light => "テーマ: ライト",
        ThemeMode::Dark => "テーマ: ダーク",
        ThemeMode::HighContrast => "テーマ: ハイコントラスト",
    }
}

pub const fn next_theme(theme: ThemeMode) -> ThemeMode {
    match theme {
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::HighContrast,
        ThemeMode::HighContrast => ThemeMode::Light,
    }
}

pub const fn background_button_label(
    theme: ThemeMode,
    pref: BackgroundMode,
    asset_available: bool,
) -> &'static str {
    if matches!(theme, ThemeMode::HighContrast) {
        return "背景: なし（高コントラスト時は無効）";
    }
    match (pref, asset_available) {
        (BackgroundMode::None, _) => "背景: なし",
        (BackgroundMode::Image, true) => "背景: 画像あり",
        (BackgroundMode::Image, false) => "背景: 画像あり（素材未配置・単色代替）",
    }
}
