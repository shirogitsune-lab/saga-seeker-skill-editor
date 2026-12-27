// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Read-only v2.3.0 HKCU settings migration and v3 dedicated settings store (R3-S5).
//!
//! Contract (R2 architecture):
//! - v3 stores settings in its own dedicated local file (never mutating v2.3.0's HKCU keys).
//! - Only when a v3 setting is unset, v2.3.0's 3 HKCU keys under
//!   `HKCU\Software\shirogitsune-lab\SagaSeekerSkillEditor` (`appearance\theme`,
//!   `appearance\basic_background`, `window\startup_display`) are queried read-only (`KEY_READ`).
//! - Missing, corrupt, or access-denied entries fall back to canonical defaults
//!   (`light`, `none`, `windowed`) without writing back to v2.3.0.
//! - Existing v3 values always take precedence over v2.3.0 values.

use std::fs;
use std::path::{Path, PathBuf};

use crate::AppError;

/// Default v2.3.0 HKCU registry base path (PySide6 `QSettings`).
pub const V230_HKCU_BASE_KEY: &str = r"Software\shirogitsune-lab\SagaSeekerSkillEditor";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
    HighContrast,
}

impl ThemeMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high_contrast",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "high_contrast" => Some(Self::HighContrast),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackgroundMode {
    #[default]
    None,
    Image,
}

impl BackgroundMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Image => "image",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "none" => Some(Self::None),
            "image" => Some(Self::Image),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartupDisplayMode {
    #[default]
    Windowed,
    Maximized,
}

impl StartupDisplayMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windowed => "windowed",
            Self::Maximized => "maximized",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "windowed" => Some(Self::Windowed),
            "maximized" => Some(Self::Maximized),
            _ => None,
        }
    }
}

/// Complete v3 application preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub basic_background: BackgroundMode,
    pub startup_display: StartupDisplayMode,
}

/// Read-only registry seam for v2.3.0 HKCU migration (injectable for isolated testing).
pub trait LegacyRegistryReader {
    /// Reads a string value from `<base_key>\<subkey>` -> `value_name` with `KEY_READ` only.
    /// Returns `Ok(None)` when missing, `Err(_)` on access denied / non-string / I/O failure.
    fn read_string(&self, subkey: &str, value_name: &str) -> Result<Option<String>, String>;
}

/// Real Windows HKCU read-only registry reader (`RegOpenKeyExW` with `KEY_READ`).
#[cfg(windows)]
#[derive(Debug, Clone)]
pub struct WindowsHkcuReader {
    base_key: String,
}

#[cfg(windows)]
impl WindowsHkcuReader {
    pub fn for_v230() -> Self {
        Self {
            base_key: V230_HKCU_BASE_KEY.to_owned(),
        }
    }

    /// Creates a reader scoped to an isolated HKCU subkey (for tests).
    pub fn with_base_key(base_key: impl Into<String>) -> Self {
        Self {
            base_key: base_key.into(),
        }
    }
}

#[cfg(windows)]
impl LegacyRegistryReader for WindowsHkcuReader {
    fn read_string(&self, subkey: &str, value_name: &str) -> Result<Option<String>, String> {
        let full_subkey = if subkey.is_empty() {
            self.base_key.clone()
        } else {
            format!("{}\\{subkey}", self.base_key)
        };
        crate::platform::windows::read_hkcu_string_readonly(&full_subkey, value_name)
            .map_err(|e| e.to_string())
    }
}

/// Dedicated v3 settings file store with read-only fallback migration from v2.3.0 HKCU.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    v3_file: PathBuf,
}

impl SettingsStore {
    pub fn new(v3_file: impl Into<PathBuf>) -> Self {
        Self {
            v3_file: v3_file.into(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.v3_file
    }

    /// Loads v3 settings, consulting `legacy_reader` read-only ONLY for fields unset in v3.
    /// Never writes to `legacy_reader`. Corrupt or unreadable values fall back to defaults.
    pub fn load_with_legacy_migration(
        &self,
        legacy_reader: &dyn LegacyRegistryReader,
    ) -> AppSettings {
        let (v3_theme, v3_bg, v3_startup) = self.read_v3_partial();

        let theme = v3_theme
            .or_else(|| {
                legacy_reader
                    .read_string("appearance", "theme")
                    .ok()
                    .flatten()
                    .and_then(|v| ThemeMode::parse(&v))
            })
            .unwrap_or_default();

        let basic_background = v3_bg
            .or_else(|| {
                legacy_reader
                    .read_string("appearance", "basic_background")
                    .ok()
                    .flatten()
                    .and_then(|v| BackgroundMode::parse(&v))
            })
            .unwrap_or_default();

        let startup_display = v3_startup
            .or_else(|| {
                legacy_reader
                    .read_string("window", "startup_display")
                    .ok()
                    .flatten()
                    .and_then(|v| StartupDisplayMode::parse(&v))
            })
            .unwrap_or_default();

        AppSettings {
            theme,
            basic_background,
            startup_display,
        }
    }

    /// Saves v3 settings to the dedicated v3 file (never touches v2.3.0 HKCU).
    pub fn save_v3(&self, settings: &AppSettings) -> Result<(), AppError> {
        if let Some(parent) = self.v3_file.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::Io(format!("create v3 settings dir failed: {e}")))?;
        }
        let body = format!(
            "theme={}\nbasic_background={}\nstartup_display={}\n",
            settings.theme.as_str(),
            settings.basic_background.as_str(),
            settings.startup_display.as_str(),
        );
        fs::write(&self.v3_file, body.as_bytes())
            .map_err(|e| AppError::Io(format!("write v3 settings failed: {e}")))
    }

    fn read_v3_partial(
        &self,
    ) -> (
        Option<ThemeMode>,
        Option<BackgroundMode>,
        Option<StartupDisplayMode>,
    ) {
        let Ok(raw) = fs::read_to_string(&self.v3_file) else {
            return (None, None, None);
        };
        let mut theme = None;
        let mut bg = None;
        let mut startup = None;
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("theme=") {
                theme = ThemeMode::parse(val);
            } else if let Some(val) = trimmed.strip_prefix("basic_background=") {
                bg = BackgroundMode::parse(val);
            } else if let Some(val) = trimmed.strip_prefix("startup_display=") {
                startup = StartupDisplayMode::parse(val);
            }
        }
        (theme, bg, startup)
    }
}
