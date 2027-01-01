// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Pure state model and selection policy for Tab 2 (legacy-style 6 vertical status dropdowns, UI-STATUS-03).
//!
//! Matches the published Python/Qt v2.3.0 status editor structure:
//! - Vertical 6 rows (`筋力`..`運`)
//! - Fixed-width left label column + full-width E..S `Select` dropdown directly to its right
//! - Current value shown on the left inside the dropdown trigger
//! - Outer panel hugs the 6 rows instead of stretching to the window bottom
//! - Unset/invalid values (`None`) render `"未設定"` and are NEVER silently rounded to `E`.

use gpui_kit::SharedString;
use gpui_kit::component::select::{SearchableVec, SelectItem};
use sheet_app::AppError;
use sheet_core::{StatusField, StatusRank};

use crate::g2_editor::{SheetWorkspace, status_field_label};

/// Canonical ascending rank order (`E` .. `S`), matching Python v2.3.0 `QComboBox`.
pub const STATUS_RANKS: [StatusRank; 6] = [
    StatusRank::E,
    StatusRank::D,
    StatusRank::C,
    StatusRank::B,
    StatusRank::A,
    StatusRank::S,
];

/// Fixed width (logical px) reserved for the left label column on wide/standard layouts.
pub const STATUS_LABEL_WIDTH_PX: f32 = 88.0;

/// Viewport width below which each row stacks the dropdown below its label so nothing clips.
pub const STATUS_NARROW_BREAKPOINT_PX: f32 = 420.0;

/// Trigger height (logical px) tuned for clear readability across 100% / 150% / 200% DPI.
pub const STATUS_SELECT_HEIGHT_PX: f32 = 38.0;

/// Responsive layout mode for Tab 2 status rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLayoutMode {
    Wide,
    Narrow,
}

/// Chooses between side-by-side label+dropdown rows and stacked rows.
pub fn select_status_layout_mode(viewport_width_px: f32) -> StatusLayoutMode {
    if viewport_width_px < STATUS_NARROW_BREAKPOINT_PX {
        StatusLayoutMode::Narrow
    } else {
        StatusLayoutMode::Wide
    }
}

/// Maps a [`StatusRank`] to its canonical index inside [`STATUS_RANKS`].
pub fn status_rank_index(rank: StatusRank) -> usize {
    STATUS_RANKS
        .iter()
        .position(|&r| r == rank)
        .expect("STATUS_RANKS contains all 6 StatusRank variants")
}

/// GPUI Kit `SelectItem` representing one rank (`E`..`S`) in a Tab 2 status dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusRankSelectItem {
    pub rank: StatusRank,
}

impl SelectItem for StatusRankSelectItem {
    type Value = StatusRank;

    fn title(&self) -> SharedString {
        SharedString::from(self.rank.as_str())
    }

    fn value(&self) -> &Self::Value {
        &self.rank
    }
}

/// Builds the 6-item dropdown delegate (`E`..`S`) for one status row.
pub fn status_rank_select_items() -> SearchableVec<StatusRankSelectItem> {
    SearchableVec::new(
        STATUS_RANKS
            .into_iter()
            .map(|rank| StatusRankSelectItem { rank })
            .collect::<Vec<_>>(),
    )
}

/// Complete view-model snapshot for one status dropdown row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRowModel {
    pub field: StatusField,
    pub label: &'static str,
    pub current_rank: Option<StatusRank>,
    pub selected_index: Option<usize>,
    pub display_text: &'static str,
    pub editable: bool,
    pub aria_label: String,
    pub aria_description: String,
}

/// Builds a [`StatusRowModel`] directly from `Session::status_rank(field)`.
///
/// Unset / invalid values (`None`) render `selected_index = None` and `"未設定"`,
/// and are **never** silently rounded to `E`.
pub fn build_status_row_model(
    field: StatusField,
    current_rank: Option<StatusRank>,
    editable: bool,
) -> StatusRowModel {
    build_status_row_model_with_reason(field, current_rank, editable, None)
}

/// Builds a [`StatusRowModel`] with an explicit read-only reason for UI & accessibility notices (AUD-134).
pub fn build_status_row_model_with_reason(
    field: StatusField,
    current_rank: Option<StatusRank>,
    editable: bool,
    readonly_reason: Option<&str>,
) -> StatusRowModel {
    let label = status_field_label(field);
    let selected_index = current_rank.map(status_rank_index);
    let display_text = current_rank.map_or("未設定", StatusRank::as_str);
    let state_note = if editable {
        "編集可"
    } else {
        "読取専用"
    };
    let aria_label = format!("{label}（現在: {display_text}・{state_note}）");
    let aria_description = if editable {
        "E〜Sのドロップダウンからランクを選択（Space/Enterで展開、上下キーで移動、Escで取消）"
            .to_owned()
    } else {
        readonly_reason
            .unwrap_or("ステータス区画は読取専用のため変更できません")
            .to_owned()
    };

    StatusRowModel {
        field,
        label,
        current_rank,
        selected_index,
        display_text,
        editable,
        aria_label,
        aria_description,
    }
}

/// Applies a dropdown selection through [`SheetWorkspace::edit_status_rank`].
///
/// Short-circuits without touching `edit_status_rank` (or `last_error`) when the status section
/// is read-only (AUD-134) or when the selected rank already matches the current value (preventing
/// duplicate Undo history entries).
pub fn apply_status_rank_selection(
    ws: &mut SheetWorkspace,
    field: StatusField,
    rank: StatusRank,
) -> Result<bool, AppError> {
    if !ws.is_status_editable() || ws.session().status_rank(field) == Some(rank) {
        return Ok(false);
    }
    ws.edit_status_rank(field, rank)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g3c_skills::SkillTabState;
    use crate::theme;
    use crate::theme::ThemePalette;
    use sheet_app::{ProcessSaveGate, Session, ThemeMode};
    use sheet_core::{DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs};

    fn build_html(status_readonly: bool, custom_strength: &str) -> Vec<u8> {
        let base = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "tab2-unit".to_owned(),
                exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("blank sheet");
        let mut s = String::from_utf8(base).expect("utf8");
        if custom_strength != "E" {
            s = s.replace(
                "\"strength\": \"E\"",
                &format!("\"strength\": \"{custom_strength}\""),
            );
            let active_count =
                StatusRank::parse(custom_strength).map_or(0, StatusRank::active_count);
            let blocks = (0..6)
                .map(|i| {
                    if i < active_count {
                        "          <li class=\"active\"></li>"
                    } else {
                        "          <li></li>"
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let marker =
                "data-i18n-key=\"Strength\">筋力</span>\n        <ul class=\"parameter-block\">\n";
            if let Some(pos) = s.find(marker) {
                let start = pos + marker.len();
                let end = s[start..].find("\n        </ul>").unwrap() + start;
                s.replace_range(start..end, &blocks);
            }
            let rank_marker = "<span class=\"parameter-rank\">E</span>";
            if let Some(rpos) = s.find(rank_marker) {
                s.replace_range(
                    rpos..rpos + rank_marker.len(),
                    &format!("<span class=\"parameter-rank\">{custom_strength}</span>"),
                );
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

    #[::core::prelude::v1::test]
    fn tab2_01_status_dropdown_model_unset_readonly_layout_and_invariance() {
        // 1. All 6 fields x all 6 ranks: exact index, display text, and ARIA labels.
        for field in StatusField::ALL {
            for (rank_idx, &rank) in STATUS_RANKS.iter().enumerate() {
                let model = build_status_row_model(field, Some(rank), true);
                assert_eq!(model.selected_index, Some(rank_idx));
                assert_eq!(status_rank_index(rank), rank_idx);
                assert_eq!(model.display_text, rank.as_str());
                assert!(model.aria_label.contains(model.label));
                assert!(model.aria_label.contains(rank.as_str()));
                assert!(model.aria_label.contains("編集可"));
                assert!(model.aria_description.contains("ドロップダウン"));
            }
        }

        // 2. SelectItem trait contract preserves E..S order.
        let items: Vec<StatusRankSelectItem> = STATUS_RANKS
            .into_iter()
            .map(|rank| StatusRankSelectItem { rank })
            .collect();
        for (i, item) in items.iter().enumerate() {
            assert_eq!(item.title().as_ref(), STATUS_RANKS[i].as_str());
            assert_eq!(item.value(), &STATUS_RANKS[i]);
        }
        let _vec = status_rank_select_items();

        // 3. Unset / invalid (`None`): NEVER rounded to E.
        let unset = build_status_row_model(StatusField::Strength, None, true);
        assert_eq!(unset.selected_index, None);
        assert_eq!(unset.display_text, "未設定");
        assert!(unset.aria_label.contains("未設定"));

        // 4. Layout breakpoint policy (540px keeps horizontal label+dropdown; <420px stacks).
        assert_eq!(select_status_layout_mode(1280.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(540.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(420.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(419.0), StatusLayoutMode::Narrow);

        // 5. Distinct theme tokens across Light / Dark / HighContrast.
        for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
            let pal = ThemePalette::for_theme(mode);
            assert_ne!(pal.focus_ring, pal.accent);
            assert_ne!(pal.foreground, pal.inner_bg);
            assert_ne!(pal.border, pal.card_bg);
        }
        let _ = theme::StatusTone::Normal;

        // 6. Session dropdown selection semantics: same-value no-op, Undo/Redo, recovery round-trip,
        //    and uncommitted Tab 3 skill draft preservation.
        let html = build_html(false, "C");
        let mut ws = SheetWorkspace::open_bytes(
            "tab2-unit.html".to_owned(),
            html.clone(),
            ProcessSaveGate::new(),
        )
        .expect("open workspace");
        let gen0 = ws.generation();
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::C)
        );

        // Same rank selection -> no-op (zero Undo entry, unchanged generation).
        assert!(
            !apply_status_rank_selection(&mut ws, StatusField::Strength, StatusRank::C).unwrap()
        );
        assert_eq!(ws.generation(), gen0);
        assert!(ws.session().peek_undo_skill_slot_uids().is_none());

        // C -> B -> S -> E.
        assert!(
            apply_status_rank_selection(&mut ws, StatusField::Strength, StatusRank::B).unwrap()
        );
        let gen_b = ws.generation();
        assert!(
            apply_status_rank_selection(&mut ws, StatusField::Strength, StatusRank::S).unwrap()
        );
        assert!(
            apply_status_rank_selection(&mut ws, StatusField::Strength, StatusRank::E).unwrap()
        );
        assert!(
            !apply_status_rank_selection(&mut ws, StatusField::Strength, StatusRank::E).unwrap()
        );
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::E)
        );

        // Undo step by step: E -> S -> B -> C; Redo -> B.
        assert!(ws.undo().unwrap());
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::S)
        );
        assert!(ws.undo().unwrap());
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::B)
        );
        assert!(ws.undo().unwrap());
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::C)
        );
        assert!(ws.session().peek_undo_skill_slot_uids().is_none());
        assert!(ws.redo().unwrap());
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::B)
        );
        assert_ne!(gen_b, gen0);

        // Uncommitted Tab 3 skill buffer survives Tab 2 status edits.
        let mut ws_uncomm = SheetWorkspace::open_bytes(
            "tab2-uncomm.html".to_owned(),
            build_html(false, "C"),
            ProcessSaveGate::new(),
        )
        .expect("open ws");
        let mut st = SkillTabState::new().expect("skill catalog");
        st.select_slot(0, &ws_uncomm);
        st.update_detail_draft(
            0,
            "未反映名".to_owned(),
            "未反映説明".to_owned(),
            &ws_uncomm,
        );
        assert!(st.has_uncommitted_drafts());
        assert!(
            apply_status_rank_selection(&mut ws_uncomm, StatusField::Luck, StatusRank::A).unwrap()
        );
        st.reconcile_with_workspace(&ws_uncomm);
        assert!(
            st.has_uncommitted_drafts(),
            "status edit must NOT discard uncommitted Tab 3 skill drafts"
        );
        let (dn, dd) = st.detail_values(&ws_uncomm, 0);
        assert_eq!(dn, "未反映名");
        assert_eq!(dd, "未反映説明");

        // Recovery payload round-trip preserves updated status rank.
        let payload = ws.session().export_recovery_payload();
        let mut restored =
            SheetWorkspace::open_bytes("tab2-unit.html".to_owned(), html, ProcessSaveGate::new())
                .expect("reopen baseline");
        restored
            .session_mut()
            .apply_recovery_payload(&payload)
            .expect("apply recovery");
        assert_eq!(
            restored.session().status_rank(StatusField::Strength),
            Some(StatusRank::B)
        );
    }

    #[::core::prelude::v1::test]
    fn aud_134_readonly_status_blocks_edit_without_error_pollution_and_preserves_other_sections() {
        let ro_html = build_html(true, "C");
        let mut ws = SheetWorkspace::open_bytes(
            "aud134-ro.html".to_owned(),
            ro_html,
            ProcessSaveGate::new(),
        )
        .expect("open status-only readonly sheet");
        assert!(!ws.is_status_editable());
        let ro_reason = ws
            .status_readonly_reason()
            .expect("status readonly reason must be present");
        assert!(ro_reason.contains("読取専用"));
        assert!(ws.is_name_editable());
        assert!(ws.is_profile_editable());

        // Pre-seed an unrelated error notice (Profile detached-compare abort) to confirm
        // read-only status interactions NEVER overwrite or clear unrelated `last_error`.
        let tok = ws.begin_open_detached_compare().expect("compare token");
        ws.abort_open_detached_compare(tok, "テスト用の無関係エラー");
        let seeded_err = ws.last_error().cloned().expect("seeded unrelated error");
        let gen0 = ws.generation();
        let rank0 = ws.session().status_rank(StatusField::Strength);

        for rank in STATUS_RANKS {
            assert!(!apply_status_rank_selection(&mut ws, StatusField::Strength, rank).unwrap());
        }
        assert_eq!(ws.session().status_rank(StatusField::Strength), rank0);
        assert_eq!(ws.generation(), gen0);
        assert!(!ws.dirty());
        assert!(ws.session().peek_undo_skill_slot_uids().is_none());
        assert!(ws.session().peek_redo_skill_slot_uids().is_none());
        assert_eq!(
            ws.last_error(),
            Some(&seeded_err),
            "read-only status selection must not alter unrelated last_error"
        );

        // Verify read-only ARIA metadata carries exact reason.
        let model = build_status_row_model_with_reason(
            StatusField::Strength,
            rank0,
            false,
            Some(ro_reason),
        );
        assert!(!model.editable);
        assert!(model.aria_label.contains("読取専用"));
        assert_eq!(model.aria_description, ro_reason);

        // Direct Session / Workspace edit defense MUST remain intact.
        assert!(
            ws.edit_status_rank(StatusField::Strength, StatusRank::S)
                .is_err()
        );
        assert_eq!(ws.session().status_rank(StatusField::Strength), rank0);
        assert!(!ws.dirty());

        // Other sections (Name, Profile) MUST remain editable on the same sheet.
        ws.edit_name("他区画編集OK").unwrap();
        assert_eq!(ws.session().name_value(), Some("他区画編集OK"));
        assert!(ws.dirty());
    }
}
