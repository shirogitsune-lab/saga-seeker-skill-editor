// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G2 shared sheet workspace for Tab 1 (Basic Info + Accordion + Profile Compare) and
//! Tab 2 (Status), shared across the main window and non-modal comparison window (ADR 0016).

#![allow(
    dead_code,
    reason = "File-open/save dialogs connect in R4-G5; G2 workspace API is exercised by G2 tests and CompareWindow"
)]

use std::path::Path;

use sheet_app::{
    AppError, ProcessSaveGate, RecoveredCheckpoint, RecoveryStore, SaveDestination, SaveFailure,
    SaveOps, SaveOutcome, Session, SessionGeneration,
};
use sheet_core::{ProfileField, SectionName, StatusField, StatusRank};

/// Display mode of the profile comparison view (R2 §4.5: starts `Hidden`, `Ctrl+Shift+P` toggles
/// `InlineThreePane`, and the user can detach into a non-modal `DetachedWindow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileCompareMode {
    Hidden,
    InlineThreePane,
    DetachedWindow,
}

/// Result of pressing Enter/Esc while checking the IME composition guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeKeyGuard {
    DeferToIme,
    AllowUiAction,
}

/// Inline error notice paired with the section that needs user attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorErrorNotice {
    pub section: SectionName,
    pub message: String,
}

/// Single-source-of-truth workspace for one open character sheet, shared by both `MainWindow`
/// and any detached non-modal `CompareWindow` (ADR 0016).
pub struct SheetWorkspace {
    session: Session,
    expanded_profile: ProfileField,
    compare_mode: ProfileCompareMode,
    compare_field: ProfileField,
    ime_composing: bool,
    ime_preedit: String,
    last_error: Option<EditorErrorNotice>,
}

impl SheetWorkspace {
    pub fn open_file(
        path: impl AsRef<Path>,
        gate: ProcessSaveGate,
        ops: &dyn SaveOps,
    ) -> Result<Self, AppError> {
        let session = Session::open_file(path, gate, ops)?;
        Ok(Self::from_session(session))
    }

    pub fn from_session(session: Session) -> Self {
        Self {
            session,
            expanded_profile: ProfileField::BasicSettings,
            compare_mode: ProfileCompareMode::Hidden,
            compare_field: ProfileField::Personality,
            ime_composing: false,
            ime_preedit: String::new(),
            last_error: None,
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn generation(&self) -> SessionGeneration {
        self.session.generation()
    }

    pub fn dirty(&self) -> bool {
        self.session.dirty()
    }

    pub fn expanded_profile(&self) -> ProfileField {
        self.expanded_profile
    }

    pub fn set_expanded_profile(&mut self, field: ProfileField) {
        self.expanded_profile = field;
    }

    pub fn compare_mode(&self) -> ProfileCompareMode {
        self.compare_mode
    }

    pub fn compare_field(&self) -> ProfileField {
        self.compare_field
    }

    pub fn set_compare_field(&mut self, field: ProfileField) {
        self.compare_field = field;
    }

    pub fn last_error(&self) -> Option<&EditorErrorNotice> {
        self.last_error.as_ref()
    }

    pub fn is_name_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Name)
    }

    pub fn is_profile_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Profile)
    }

    pub fn is_status_editable(&self) -> bool {
        let sheet = self.session.verified_baseline().sheet();
        !sheet.whole_sheet_read_only() && sheet.is_section_editable(SectionName::Status)
    }

    /// Toggles inline 3-pane profile comparison (`Ctrl+Shift+P`).
    /// Never modifies `Session` or Undo/Redo history.
    pub fn toggle_inline_compare(&mut self) {
        self.compare_mode = match self.compare_mode {
            ProfileCompareMode::Hidden => ProfileCompareMode::InlineThreePane,
            ProfileCompareMode::InlineThreePane | ProfileCompareMode::DetachedWindow => {
                ProfileCompareMode::Hidden
            }
        };
    }

    /// Marks the comparison view as detached into a non-modal separate window.
    /// Blocked while IME composition is active so uncommitted text is never lost.
    pub fn open_detached_compare(&mut self) -> bool {
        if self.ime_composing {
            self.last_error = Some(EditorErrorNotice {
                section: SectionName::Profile,
                message: "変換を確定または取り消してから比較別窓を開いてください。".to_owned(),
            });
            return false;
        }
        self.compare_mode = ProfileCompareMode::DetachedWindow;
        true
    }

    /// Called when the detached comparison window closes; preserves `Session` and Undo/Redo history.
    pub fn close_detached_compare(&mut self) {
        if self.compare_mode == ProfileCompareMode::DetachedWindow {
            self.compare_mode = ProfileCompareMode::Hidden;
        }
    }

    // --- IME composition guard ---

    pub fn is_ime_composing(&self) -> bool {
        self.ime_composing
    }

    #[cfg(test)]
    pub fn ime_preedit(&self) -> &str {
        &self.ime_preedit
    }

    pub fn begin_ime_composition(&mut self, preedit: impl Into<String>) {
        self.ime_composing = true;
        self.ime_preedit = preedit.into();
    }

    pub fn update_ime_preedit(&mut self, preedit: impl Into<String>) {
        self.ime_composing = true;
        self.ime_preedit = preedit.into();
    }

    pub fn cancel_ime_composition(&mut self) {
        self.ime_composing = false;
        self.ime_preedit.clear();
    }

    pub fn guard_enter_or_escape(&self) -> ImeKeyGuard {
        if self.ime_composing {
            ImeKeyGuard::DeferToIme
        } else {
            ImeKeyGuard::AllowUiAction
        }
    }

    pub fn can_close_or_switch_context(&self) -> bool {
        !self.ime_composing
    }

    /// Commits a finished IME composition into `ProfileField` without double-committing.
    pub fn commit_ime_profile_edit(
        &mut self,
        field: ProfileField,
        committed_value: impl Into<String>,
    ) -> Result<(), AppError> {
        self.ime_composing = false;
        self.ime_preedit.clear();
        self.edit_profile_field(field, committed_value)
    }

    /// Commits a finished IME composition into `name` without double-committing.
    #[cfg(test)]
    pub fn commit_ime_name_edit(
        &mut self,
        committed_value: impl Into<String>,
    ) -> Result<(), AppError> {
        self.ime_composing = false;
        self.ime_preedit.clear();
        self.edit_name(committed_value)
    }

    // --- Shared Session editing commands (Tab 1 & Tab 2) ---

    /// Synchronizes view display state from `Session` without ever creating a new edit in history.
    pub fn sync_view_snapshot(&self, last_synced: &mut SessionGeneration) -> Option<ViewSyncData> {
        let current_gen = self.session.generation();
        if *last_synced == current_gen {
            return None;
        }
        *last_synced = current_gen;
        Some(ViewSyncData {
            name: self.session.name_value().unwrap_or("").to_owned(),
            expanded_profile_text: self
                .session
                .profile_value(self.expanded_profile)
                .unwrap_or("")
                .to_owned(),
            compare_profile_text: self
                .session
                .profile_value(self.compare_field)
                .unwrap_or("")
                .to_owned(),
        })
    }

    pub fn edit_name(&mut self, new_name: impl Into<String>) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_name(new_name) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Name,
                    message: format!("名前を編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_profile_field(
        &mut self,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<(), AppError> {
        if self.ime_composing {
            return Ok(());
        }
        match self.session.edit_profile_field(field, new_value) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Profile,
                    message: format!("プロフィールを編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn edit_status_rank(
        &mut self,
        field: StatusField,
        new_rank: StatusRank,
    ) -> Result<(), AppError> {
        match self.session.edit_status_rank(field, new_rank) {
            Ok(()) => {
                self.last_error = None;
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(EditorErrorNotice {
                    section: SectionName::Status,
                    message: format!("能力値を編集できません: {e}"),
                });
                Err(e)
            }
        }
    }

    pub fn undo(&mut self) -> Result<bool, AppError> {
        if self.ime_composing {
            return Ok(false);
        }
        self.session.undo()
    }

    pub fn redo(&mut self) -> Result<bool, AppError> {
        if self.ime_composing {
            return Ok(false);
        }
        self.session.redo()
    }

    pub fn save_recovery_checkpoint(
        &mut self,
        store: &mut RecoveryStore,
    ) -> Result<RecoveredCheckpoint, AppError> {
        self.session.save_recovery_checkpoint(store)
    }

    pub fn apply_recovered_checkpoint(&mut self, cp: &RecoveredCheckpoint) -> Result<(), AppError> {
        self.session.apply_recovered_checkpoint(cp)
    }

    pub fn save_as(
        &mut self,
        dest: impl AsRef<Path>,
        destination: &SaveDestination,
        ops: &dyn SaveOps,
    ) -> Result<SaveOutcome, SaveFailure> {
        self.session.save_as(dest, destination, ops)
    }
}

/// Read-only snapshot delivered to UI views on generation change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSyncData {
    pub name: String,
    pub expanded_profile_text: String,
    pub compare_profile_text: String,
}

pub const fn profile_field_label(field: ProfileField) -> &'static str {
    match field {
        ProfileField::BasicSettings => "基本設定",
        ProfileField::Appearance => "外見",
        ProfileField::Personality => "性格",
        ProfileField::SpeechStyle => "話し方",
        ProfileField::Background => "背景",
        ProfileField::TalentsAndRole => "特技・役割",
        ProfileField::OtherFeatures => "その他",
    }
}

pub const fn status_field_label(field: StatusField) -> &'static str {
    match field {
        StatusField::Strength => "筋力",
        StatusField::Endurance => "耐久力",
        StatusField::Intelligence => "知力",
        StatusField::MentalStrength => "精神力",
        StatusField::Agility => "素早さ",
        StatusField::Luck => "運",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheet_app::{Sha256Digest, WindowsSaveOps};
    use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, load_character_sheet};
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::rc::Rc;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saga-seeker-r4g2-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn blank_inputs(id: &str) -> NewSheetInputs {
        NewSheetInputs {
            character_id: id.to_owned(),
            exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
        }
    }

    #[test]
    fn r4_g2_shared_session_compare_window_undo_redo_and_isolation() {
        let dir = temp_dir("shared-undo");
        let ops = WindowsSaveOps;
        let path_a = dir.join("sheet_a.html");
        let path_b = dir.join("sheet_b.html");
        let html_a =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-a"))
                .unwrap();
        let html_b =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-b"))
                .unwrap();
        fs::write(&path_a, &html_a).unwrap();
        fs::write(&path_b, &html_b).unwrap();

        // Main window and Compare window share ONE SheetWorkspace (Rc<RefCell<...>> models GPUI Entity).
        let ws_a = Rc::new(RefCell::new(
            SheetWorkspace::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap(),
        ));
        let ws_b = Rc::new(RefCell::new(
            SheetWorkspace::open_file(&path_b, ProcessSaveGate::new(), &ops).unwrap(),
        ));

        // 1. Compare mode starts Hidden; Ctrl+Shift+P toggles InlineThreePane; detach opens DetachedWindow.
        assert_eq!(ws_a.borrow().compare_mode(), ProfileCompareMode::Hidden);
        ws_a.borrow_mut().toggle_inline_compare();
        assert_eq!(
            ws_a.borrow().compare_mode(),
            ProfileCompareMode::InlineThreePane
        );
        assert!(ws_a.borrow_mut().open_detached_compare());
        assert_eq!(
            ws_a.borrow().compare_mode(),
            ProfileCompareMode::DetachedWindow
        );

        let mut main_synced_gen = ws_a.borrow().generation();
        let mut compare_synced_gen = ws_a.borrow().generation();

        // 2. Main window edits BasicSettings -> Compare window sees it & Undoes it!
        ws_a.borrow_mut()
            .edit_profile_field(ProfileField::BasicSettings, "主窓からの編集")
            .unwrap();
        let gen_after_main_edit = ws_a.borrow().generation();
        // View sync in compare window MUST NOT add any new Undo entry or advance generation.
        let synced = ws_a
            .borrow()
            .sync_view_snapshot(&mut compare_synced_gen)
            .expect("compare view receives updated snapshot");
        assert_eq!(synced.expanded_profile_text, "主窓からの編集");
        assert_eq!(ws_a.borrow().generation(), gen_after_main_edit);

        // Compare window executes Undo -> returns to baseline and clears dirty!
        assert!(ws_a.borrow_mut().undo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::BasicSettings),
            Some("")
        );
        assert!(!ws_a.borrow().dirty());

        // 3. Compare window edits Personality -> Main window Redo/Undo works across windows!
        ws_a.borrow_mut()
            .edit_profile_field(ProfileField::Personality, "比較別窓での性格編集")
            .unwrap();
        assert!(ws_a.borrow().dirty());
        let _ = ws_a.borrow().sync_view_snapshot(&mut main_synced_gen);

        // Close & reopen compare window MUST preserve Undo/Redo history and current edit!
        ws_a.borrow_mut().close_detached_compare();
        assert_eq!(ws_a.borrow().compare_mode(), ProfileCompareMode::Hidden);
        assert!(ws_a.borrow_mut().open_detached_compare());

        // Undo from main window, then Redo from main window!
        assert!(ws_a.borrow_mut().undo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("")
        );
        assert!(!ws_a.borrow().dirty());
        assert!(ws_a.borrow_mut().redo().unwrap());
        assert_eq!(
            ws_a.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("比較別窓での性格編集")
        );
        assert!(ws_a.borrow().dirty());

        // 4. Separate sheet B is completely isolated (zero cross-sheet propagation).
        assert!(!ws_b.borrow().dirty());
        assert_eq!(
            ws_b.borrow()
                .session()
                .profile_value(ProfileField::Personality),
            Some("")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn r4_g2_profile_status_readonly_ime_and_recovery_roundtrip() {
        let dir = temp_dir("profile-status-ime-rec");
        let rec_dir = dir.join("recovery");
        let ops = WindowsSaveOps;

        let orig_path = dir.join("orig.html");
        let orig_html =
            Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &blank_inputs("g2-full"))
                .unwrap();
        fs::write(&orig_path, &orig_html).unwrap();
        let orig_sha = Sha256Digest::of(&orig_html);

        let mut ws = SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();

        // 1. IME composition guard: preedit NEVER enters Session, blocks Enter/Esc/close/detach.
        let gen_before_ime = ws.generation();
        ws.begin_ime_composition("にほんごへんかんちゅう");
        assert!(ws.is_ime_composing());
        assert_eq!(ws.ime_preedit(), "にほんごへんかんちゅう");
        assert_eq!(ws.guard_enter_or_escape(), ImeKeyGuard::DeferToIme);
        assert!(!ws.can_close_or_switch_context());
        assert!(!ws.open_detached_compare());
        // Direct edit while composing is ignored until IME commits.
        ws.edit_profile_field(ProfileField::BasicSettings, "ignored-during-ime")
            .unwrap();
        assert!(!ws.dirty());
        assert_eq!(ws.generation(), gen_before_ime);
        // Cancel IME leaves Session untouched.
        ws.cancel_ime_composition();
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.guard_enter_or_escape(), ImeKeyGuard::AllowUiAction);
        assert!(!ws.dirty());

        // Commit IME once -> single edit, no double-commit.
        ws.begin_ime_composition("あいう");
        ws.update_ime_preedit("愛憂");
        ws.commit_ime_name_edit("日本語テスト勇者").unwrap();
        assert!(!ws.is_ime_composing());
        assert_eq!(ws.session().name_value(), Some("日本語テスト勇者"));
        assert!(ws.dirty());

        // 2. Edit ALL 7 profile fields (including long Japanese multiline text) and ALL 6 status fields!
        let long_jp = format!(
            "長文行1\n{}\n長文行3（改行・特殊文字 <>&\"'）",
            "あ".repeat(1200)
        );
        ws.commit_ime_profile_edit(ProfileField::BasicSettings, long_jp.clone())
            .unwrap();
        ws.edit_profile_field(ProfileField::Appearance, "白銀の髪\n蒼い瞳")
            .unwrap();
        ws.edit_profile_field(ProfileField::Personality, "冷静沈着")
            .unwrap();
        ws.edit_profile_field(ProfileField::SpeechStyle, "丁寧語")
            .unwrap();
        ws.edit_profile_field(ProfileField::Background, "古都の探索者")
            .unwrap();
        ws.edit_profile_field(ProfileField::TalentsAndRole, "解読・交渉")
            .unwrap();
        ws.edit_profile_field(ProfileField::OtherFeatures, "夜行性")
            .unwrap();

        let target_ranks = [
            (StatusField::Strength, StatusRank::S),
            (StatusField::Endurance, StatusRank::A),
            (StatusField::Intelligence, StatusRank::B),
            (StatusField::MentalStrength, StatusRank::C),
            (StatusField::Agility, StatusRank::D),
            (StatusField::Luck, StatusRank::S),
        ];
        for (field, rank) in target_ranks {
            ws.edit_status_rank(field, rank).unwrap();
        }

        // 3. Recovery checkpoint -> restart -> recover -> save_as -> reload HTML & JSON match!
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = ws.save_recovery_checkpoint(&mut store).unwrap();

        let mut restarted =
            SheetWorkspace::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
        restarted.apply_recovered_checkpoint(&cp).unwrap();
        assert!(restarted.dirty());
        assert_eq!(restarted.session().name_value(), Some("日本語テスト勇者"));
        assert_eq!(
            restarted
                .session()
                .profile_value(ProfileField::BasicSettings),
            Some(long_jp.as_str())
        );
        for (field, rank) in target_ranks {
            assert_eq!(restarted.session().status_rank(field), Some(rank));
        }

        let saved_path = dir.join("g2_saved.html");
        let outcome = restarted.save_as(&saved_path, &SaveDestination::New, &ops);
        assert!(
            outcome.is_ok(),
            "save recovered G2 edits failed: {outcome:?}"
        );
        assert!(!restarted.dirty());
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);

        let reloaded = load_character_sheet(fs::read(&saved_path).unwrap()).unwrap();
        assert_eq!(reloaded.name_value(), Some("日本語テスト勇者"));
        assert_eq!(
            reloaded.profile_value(ProfileField::BasicSettings),
            Some(long_jp.as_str())
        );
        assert_eq!(
            reloaded.profile_value(ProfileField::OtherFeatures),
            Some("夜行性")
        );
        for (field, rank) in target_ranks {
            assert_eq!(reloaded.status_rank(field), Some(rank));
        }

        // 4. Read-only section protection: unsupported formatVersion -> whole sheet read-only!
        let orig_str = String::from_utf8(orig_html).unwrap();
        let ro_html = orig_str.replacen("\"1.0.0\"", "\"9.9.9\"", 1);
        assert_ne!(
            ro_html, orig_str,
            "must mutate formatVersion to unsupported 9.9.9"
        );
        let ro_path = dir.join("readonly.html");
        fs::write(&ro_path, ro_html.as_bytes()).unwrap();
        let mut ro_ws = SheetWorkspace::open_file(&ro_path, ProcessSaveGate::new(), &ops).unwrap();
        assert!(!ro_ws.is_name_editable());
        assert!(!ro_ws.is_profile_editable());
        assert!(!ro_ws.is_status_editable());
        assert!(ro_ws.edit_name("禁止").is_err());
        assert!(
            ro_ws
                .last_error()
                .is_some_and(|e| e.section == SectionName::Name)
        );
        assert!(
            ro_ws
                .edit_status_rank(StatusField::Strength, StatusRank::S)
                .is_err()
        );
        assert!(
            ro_ws
                .last_error()
                .is_some_and(|e| e.section == SectionName::Status)
        );
        assert!(!ro_ws.dirty());

        let _ = fs::remove_dir_all(&dir);
    }
}
