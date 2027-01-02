// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Pure state model for the R4-G1 desktop shell (6-tab skeleton, 3 themes, background, settings).
//!
//! Kept independent of GPUI window handles so tab navigation, theme/background rules,
//! settings migration/persistence, and disabled-control invariants are deterministically tested.

use sheet_app::{
    AppSettings, BackgroundMode, LegacyRegistryReader, SettingsStore, StartupDisplayMode, ThemeMode,
};

#[cfg(test)]
use crate::theme::effective_background_enabled;
use crate::theme::{StatusTone, next_theme};

/// Exact fixed v2.3.0 6-tab display order (R2 §4.5).
pub const V230_TABS: [&str; 6] = [
    "基本情報",
    "ステータス",
    "スキル",
    "性格キーワード",
    "思い出",
    "ボイス・追加アイコン",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabId {
    BasicInfo,
    Status,
    Skills,
    Personalities,
    Memories,
    VoiceAndSubIcons,
}

impl TabId {
    pub const ALL: [Self; 6] = [
        Self::BasicInfo,
        Self::Status,
        Self::Skills,
        Self::Personalities,
        Self::Memories,
        Self::VoiceAndSubIcons,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::BasicInfo => 0,
            Self::Status => 1,
            Self::Skills => 2,
            Self::Personalities => 3,
            Self::Memories => 4,
            Self::VoiceAndSubIcons => 5,
        }
    }

    pub const fn label(self) -> &'static str {
        V230_TABS[self.index()]
    }

    pub const fn element_id(self) -> &'static str {
        match self {
            Self::BasicInfo => "tab-basic-info",
            Self::Status => "tab-status",
            Self::Skills => "tab-skills",
            Self::Personalities => "tab-personalities",
            Self::Memories => "tab-memories",
            Self::VoiceAndSubIcons => "tab-voice-subicons",
        }
    }

    pub const fn is_connected(self) -> bool {
        matches!(
            self,
            Self::BasicInfo | Self::Status | Self::Skills | Self::Personalities | Self::Memories
        )
    }

    pub const fn tab_bar_label(self) -> &'static str {
        match self {
            Self::BasicInfo => "基本情報",
            Self::Status => "ステータス",
            Self::Skills => "スキル",
            Self::Personalities => "性格キーワード",
            Self::Memories => "思い出",
            Self::VoiceAndSubIcons => "ボイス・追加アイコン（未接続）",
        }
    }

    pub const fn skeleton_summary(self) -> &'static str {
        match self {
            Self::BasicInfo => {
                "Tab 1: 基本情報（未読込。「開く…」から HTML シートを選択すると名前・読み仮名・プロフィール 7 項目・比較表示を編集できます）"
            }
            Self::Status => {
                "Tab 2: ステータス（未読込。「開く…」から HTML シートを選択すると能力値 6 項目を編集できます）"
            }
            Self::Skills => {
                "Tab 3: スキル（未読込。「開く…」から HTML シートを選択するとスキル一覧・詳細・内蔵 96 件デフォルト検索・保護置換を編集できます）"
            }
            Self::Personalities => {
                "Tab 4: 性格キーワード（未読込。「開く…」から HTML シートを選択すると内蔵 150 件カタログから最大 6 枠を編集できます）"
            }
            Self::Memories => {
                "Tab 5: 思い出（未読込。「開く…」から HTML シートを選択すると思い出最大 15 件・1〜6 表示枠/7〜15 JSON のみ・タグ管理を編集できます）"
            }
            Self::VoiceAndSubIcons => {
                "Tab 6: ボイス・追加アイコン — 未接続（参照枠のみ・編集不可）。現在このタブの内容表示および編集には対応していません（R4-G4 で接続予定）。"
            }
        }
    }

    pub const fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// R4-G1 shell state (no file editing or save execution connected yet).
#[derive(Debug, Clone)]
pub struct G1ShellState {
    settings: AppSettings,
    active_tab: TabId,
    settings_open: bool,
    background_asset_available: bool,
    status_tone: StatusTone,
    status_message: String,
    last_settings_error: Option<String>,
}

impl G1ShellState {
    pub fn load(
        store: &SettingsStore,
        legacy_reader: &dyn LegacyRegistryReader,
        background_asset_available: bool,
    ) -> Self {
        let settings = store.load_with_legacy_migration(legacy_reader);
        Self::from_settings(settings, background_asset_available)
    }

    pub fn from_settings(settings: AppSettings, background_asset_available: bool) -> Self {
        Self {
            settings,
            active_tab: TabId::BasicInfo,
            settings_open: false,
            background_asset_available,
            status_tone: StatusTone::Warning,
            status_message: "未読込（「開く…」から HTML シートを選択できます。Tab 6 および新規作成・保存・Markdown 入出力は未接続です）"
                .to_owned(),
            last_settings_error: None,
        }
    }

    pub const fn settings(&self) -> AppSettings {
        self.settings
    }

    pub const fn active_tab(&self) -> TabId {
        self.active_tab
    }

    pub const fn settings_open(&self) -> bool {
        self.settings_open
    }

    pub const fn background_asset_available(&self) -> bool {
        self.background_asset_available
    }

    pub const fn status_tone(&self) -> StatusTone {
        self.status_tone
    }

    pub fn status_message(&self) -> &str {
        &self.status_message
    }

    #[cfg(test)]
    pub fn last_settings_error(&self) -> Option<&str> {
        self.last_settings_error.as_deref()
    }

    /// `開く…` is individually enabled in R4-G2 so normal startup can open an HTML sheet (AUD-91).
    pub const fn open_html_enabled(&self) -> bool {
        true
    }

    /// Unconnected file/save/Markdown operations stay strictly disabled until R4-G5.
    pub const fn file_and_save_controls_enabled(&self) -> bool {
        false
    }

    #[cfg(test)]
    pub const fn effective_background_enabled(&self) -> bool {
        effective_background_enabled(
            self.settings.theme,
            self.settings.basic_background,
            self.background_asset_available,
        )
    }

    pub fn select_tab(&mut self, tab: TabId) {
        self.active_tab = tab;
    }

    pub fn next_tab(&mut self) {
        self.active_tab = self.active_tab.next();
    }

    pub fn prev_tab(&mut self) {
        self.active_tab = self.active_tab.prev();
    }

    pub fn toggle_settings_panel(&mut self) {
        self.settings_open = !self.settings_open;
    }

    pub fn cycle_theme(&mut self, store: &SettingsStore) {
        self.set_theme(next_theme(self.settings.theme), store);
    }

    pub fn set_theme(&mut self, theme: ThemeMode, store: &SettingsStore) {
        self.settings.theme = theme;
        self.persist_settings(store);
    }

    pub fn toggle_background(&mut self, store: &SettingsStore) {
        self.settings.basic_background = match self.settings.basic_background {
            BackgroundMode::None => BackgroundMode::Image,
            BackgroundMode::Image => BackgroundMode::None,
        };
        self.persist_settings(store);
    }

    pub fn set_startup_display(&mut self, display: StartupDisplayMode, store: &SettingsStore) {
        self.settings.startup_display = display;
        self.persist_settings(store);
    }

    fn persist_settings(&mut self, store: &SettingsStore) {
        match store.save_v3(&self.settings) {
            Ok(()) => {
                self.last_settings_error = None;
            }
            Err(e) => {
                self.last_settings_error = Some(format!("設定の保存に失敗しました: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    struct MockLegacyReader {
        values: BTreeMap<(&'static str, &'static str), String>,
    }

    impl LegacyRegistryReader for MockLegacyReader {
        fn read_string(&self, section: &str, key: &str) -> Result<Option<String>, String> {
            Ok(self.values.get(&(section, key)).cloned())
        }
    }

    fn temp_settings_path(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-r4g1-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir.join("settings-v3.ini")
    }

    #[test]
    fn r4_g1_shell_themes_tabs_settings_and_background() {
        // 1. Exact v2.3.0 6-tab order & names.
        let labels: Vec<&str> = TabId::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(
            labels,
            vec![
                "基本情報",
                "ステータス",
                "スキル",
                "性格キーワード",
                "思い出",
                "ボイス・追加アイコン",
            ]
        );

        // 2. Settings migration from read-only legacy HKCU & restart persistence.
        let settings_path = temp_settings_path("shell");
        let store = SettingsStore::new(&settings_path);
        let mut legacy_vals = BTreeMap::new();
        legacy_vals.insert(("appearance", "theme"), "dark".to_owned());
        legacy_vals.insert(("appearance", "basic_background"), "image".to_owned());
        legacy_vals.insert(("window", "startup_display"), "maximized".to_owned());
        let legacy = MockLegacyReader {
            values: legacy_vals,
        };

        // Background asset missing: must render cleanly without background image decoration.
        let mut state = G1ShellState::load(&store, &legacy, false);
        assert_eq!(state.settings().theme, ThemeMode::Dark);
        assert_eq!(state.settings().basic_background, BackgroundMode::Image);
        assert_eq!(
            state.settings().startup_display,
            StartupDisplayMode::Maximized
        );
        assert!(
            !state.effective_background_enabled(),
            "missing background asset must gracefully disable image decoration"
        );
        assert!(state.open_html_enabled());
        assert!(!state.file_and_save_controls_enabled());
        assert_eq!(state.status_tone(), StatusTone::Warning);
        assert_eq!(state.status_tone().badge_text(), "[読取専用]");

        // 3. Keyboard tab navigation (next/prev wrap + direct selection).
        assert_eq!(state.active_tab(), TabId::BasicInfo);
        state.next_tab();
        assert_eq!(state.active_tab(), TabId::Status);
        state.prev_tab();
        assert_eq!(state.active_tab(), TabId::BasicInfo);
        state.prev_tab();
        assert_eq!(state.active_tab(), TabId::VoiceAndSubIcons);
        state.next_tab();
        assert_eq!(state.active_tab(), TabId::BasicInfo);
        state.select_tab(TabId::Memories);
        assert_eq!(state.active_tab(), TabId::Memories);

        // 4. Theme cycling & HighContrast forced background disable even if asset IS available.
        let mut state_with_asset = G1ShellState::load(&store, &legacy, true);
        assert!(state_with_asset.effective_background_enabled());
        state_with_asset.cycle_theme(&store); // Dark -> HighContrast
        assert_eq!(state_with_asset.settings().theme, ThemeMode::HighContrast);
        assert!(
            !state_with_asset.effective_background_enabled(),
            "HighContrast must force background decoration off"
        );
        assert!(state_with_asset.last_settings_error().is_none());

        // 5. Restart persistence: v3 saved HighContrast takes precedence over legacy Dark.
        state_with_asset.set_startup_display(StartupDisplayMode::Windowed, &store);
        let restarted = G1ShellState::load(&store, &legacy, true);
        assert_eq!(restarted.settings().theme, ThemeMode::HighContrast);
        assert_eq!(
            restarted.settings().startup_display,
            StartupDisplayMode::Windowed
        );

        let _ = fs::remove_dir_all(settings_path.parent().unwrap());
    }

    #[test]
    fn r4_g3_init_unconnected_tab_labels_and_copy_consistency() {
        // Canonical v2.3.0 tab names remain untouched.
        let labels: Vec<&str> = TabId::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(labels, V230_TABS);

        // Tab 1–5 are connected (Tab 5 connected in R4-G4b); Tab 6 remains clearly marked unconnected.
        for tab in [
            TabId::BasicInfo,
            TabId::Status,
            TabId::Skills,
            TabId::Personalities,
            TabId::Memories,
        ] {
            assert!(tab.is_connected());
            assert_eq!(tab.tab_bar_label(), tab.label());
            assert!(!tab.skeleton_summary().contains("R4-G2 で接続予定"));
            assert!(!tab.skeleton_summary().contains("R4-G3 本格実装で接続予定"));
            assert!(!tab.skeleton_summary().contains("R4-G3c で接続予定"));
            assert!(!tab.skeleton_summary().contains("R4-G4 で接続予定"));
            assert!(tab.skeleton_summary().contains("未読込"));
        }
        assert!(TabId::Memories.skeleton_summary().contains("最大 15 件"));
        assert!(
            TabId::Memories
                .skeleton_summary()
                .contains("1〜6 表示枠/7〜15 JSON のみ")
        );
        assert!(TabId::Memories.skeleton_summary().contains("タグ管理"));

        let voice = TabId::VoiceAndSubIcons;
        assert!(!voice.is_connected());
        assert!(voice.tab_bar_label().contains("未接続"));
        assert!(voice.skeleton_summary().contains("未接続"));
        assert!(voice.skeleton_summary().contains("編集不可"));

        let state = G1ShellState::from_settings(AppSettings::default(), false);
        assert!(state.open_html_enabled());
        assert!(!state.file_and_save_controls_enabled());
        assert!(state.status_message().contains("Tab 6"));
        assert!(!state.status_message().contains("Tab 5・6"));
        assert!(state.status_message().contains("未接続"));
    }
}
