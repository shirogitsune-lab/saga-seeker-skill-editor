// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Pure state model and keyboard command policy for Tab 2 (6 status ranks with linked 6-bar gauges).
//!
//! Keeps rank selection semantics, unset/invalid non-rounding, read-only enforcement, responsive
//! wide/narrow breakpoint selection, and accessibility metadata independent of GPUI rendering so
//! every rule is deterministically unit-tested.

use sheet_app::AppError;
use sheet_core::{StatusField, StatusRank};

use crate::g2_editor::{SheetWorkspace, status_field_label};

/// Canonical ascending rank order (left to right: E=1 bar .. S=6 bars).
pub const STATUS_RANKS: [StatusRank; 6] = [
    StatusRank::E,
    StatusRank::D,
    StatusRank::C,
    StatusRank::B,
    StatusRank::A,
    StatusRank::S,
];

/// Maximum logical width of the centered status editor column on wide viewports.
pub const STATUS_EDITOR_MAX_WIDTH_PX: f32 = 720.0;

/// Viewport width below which each row stacks its 6-bar strip beneath the label & current rank.
pub const STATUS_NARROW_BREAKPOINT_PX: f32 = 600.0;

/// Fixed height of each clickable bar cell (within the 44–52 logical px comfort range).
pub const STATUS_CELL_HEIGHT_PX: f32 = 44.0;

/// Responsive layout mode for Tab 2 status rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLayoutMode {
    Wide,
    Narrow,
}

/// Chooses between wide inline rows and narrow stacked rows using the window viewport width.
pub fn select_status_layout_mode(viewport_width_px: f32) -> StatusLayoutMode {
    if viewport_width_px < STATUS_NARROW_BREAKPOINT_PX {
        StatusLayoutMode::Narrow
    } else {
        StatusLayoutMode::Wide
    }
}

/// Visual & accessible state for one clickable bar segment in a status row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusBarCellState {
    pub rank: StatusRank,
    pub index: usize,
    pub lit: bool,
    pub selected: bool,
}

/// Complete view-model snapshot for one status row (no per-bar E..S text labels).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRowModel {
    pub field: StatusField,
    pub label: &'static str,
    pub current_rank: Option<StatusRank>,
    pub editable: bool,
    pub lit_count: usize,
    pub rank_badge_text: &'static str,
    pub cells: [StatusBarCellState; 6],
    pub aria_group_label: String,
    pub aria_group_description: String,
}

/// Builds a [`StatusRowModel`] directly from `Session::status_rank(field)`.
///
/// Unset / invalid values (`None`) render `lit_count = 0`, zero selected cells, and `"未設定"`,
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
    let lit_count = current_rank.map_or(0, StatusRank::active_count);
    let rank_badge_text = current_rank.map_or("未設定", StatusRank::as_str);

    let cells = std::array::from_fn(|index| {
        let rank = STATUS_RANKS[index];
        let lit = index < lit_count;
        let selected = current_rank == Some(rank);
        StatusBarCellState {
            rank,
            index,
            lit,
            selected,
        }
    });

    let state_note = if editable {
        "編集可"
    } else {
        "読取専用"
    };
    let aria_group_label = format!("{label}（現在: {rank_badge_text}・{state_note}）");
    let aria_group_description = if editable {
        "左右キーで1段階変更、HomeでE、EndでS、クリックで直接変更".to_owned()
    } else {
        readonly_reason
            .unwrap_or("ステータス区画は読取専用のため変更できません")
            .to_owned()
    };

    StatusRowModel {
        field,
        label,
        current_rank,
        editable,
        lit_count,
        rank_badge_text,
        cells,
        aria_group_label,
        aria_group_description,
    }
}

/// Scoped keyboard rank-adjustment commands while a `StatusRow` holds focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusRankCommand {
    Decrement,
    Increment,
    Min,
    Max,
}

/// Computes the next rank for `cmd`, returning `None` when the command is a clamped/unset no-op.
///
/// - When `current` is `Some(rank)`: clamps strictly within `E..=S` and returns `None` if unchanged.
/// - When `current` is `None` (unset / invalid): `Decrement` is a safe no-op (`None`);
///   `Increment` and `Min` select `E`; `Max` selects `S`.
pub fn resolve_status_rank_command(
    current: Option<StatusRank>,
    cmd: StatusRankCommand,
) -> Option<StatusRank> {
    match (current, cmd) {
        (Some(rank), StatusRankCommand::Decrement) => {
            let idx = STATUS_RANKS.iter().position(|&r| r == rank)?;
            idx.checked_sub(1).map(|prev| STATUS_RANKS[prev])
        }
        (Some(rank), StatusRankCommand::Increment) => {
            let idx = STATUS_RANKS.iter().position(|&r| r == rank)?;
            (idx + 1 < STATUS_RANKS.len()).then(|| STATUS_RANKS[idx + 1])
        }
        (Some(StatusRank::E), StatusRankCommand::Min) => None,
        (Some(_), StatusRankCommand::Min) => Some(StatusRank::E),
        (Some(StatusRank::S), StatusRankCommand::Max) => None,
        (Some(_), StatusRankCommand::Max) => Some(StatusRank::S),
        (None, StatusRankCommand::Decrement) => None,
        (None, StatusRankCommand::Increment | StatusRankCommand::Min) => Some(StatusRank::E),
        (None, StatusRankCommand::Max) => Some(StatusRank::S),
    }
}

/// Applies a keyboard [`StatusRankCommand`] through [`SheetWorkspace::edit_status_rank`].
///
/// Short-circuits before calling `edit_status_rank` when the status section is read-only (AUD-134)
/// so unrelated `last_error` notices, history, `generation`, and `dirty` remain strictly untouched.
/// The underlying `Session::edit_status_rank` defense remains intact for direct callers.
///
/// Returns:
/// - `Ok(true)` when a change was committed (exactly 1 Undo history entry).
/// - `Ok(false)` when read-only, clamped, same-value, or unset-decrement produced no edit.
pub fn apply_status_rank_command(
    ws: &mut SheetWorkspace,
    field: StatusField,
    cmd: StatusRankCommand,
) -> Result<bool, AppError> {
    if !ws.is_status_editable() {
        return Ok(false);
    }
    let current = ws.session().status_rank(field);
    let Some(next) = resolve_status_rank_command(current, cmd) else {
        return Ok(false);
    };
    ws.edit_status_rank(field, next)?;
    Ok(true)
}

/// Applies a direct bar click through [`SheetWorkspace::edit_status_rank`].
///
/// Short-circuits without touching `edit_status_rank` (or `last_error`) when the status section
/// is read-only (AUD-134) or when the clicked rank already matches the current value.
pub fn apply_status_rank_click(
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
    use crate::theme::ThemePalette;
    use crate::{shell_keybindings, theme};
    use gpui_kit::Keystroke;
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
    fn tab2_01_status_bar_model_keyboard_bounds_unset_readonly_and_invariance() {
        // 1. All 6 fields x all 6 ranks: exact lit_count, single selected cell, badge & ARIA.
        for field in StatusField::ALL {
            for (rank_idx, &rank) in STATUS_RANKS.iter().enumerate() {
                let model = build_status_row_model(field, Some(rank), true);
                assert_eq!(model.lit_count, rank_idx + 1);
                assert_eq!(model.rank_badge_text, rank.as_str());
                assert!(model.aria_group_label.contains(model.label));
                assert!(model.aria_group_label.contains(rank.as_str()));
                assert!(model.aria_group_label.contains("編集可"));
                for (i, cell) in model.cells.iter().enumerate() {
                    assert_eq!(cell.rank, STATUS_RANKS[i]);
                    assert_eq!(cell.lit, i <= rank_idx);
                    assert_eq!(cell.selected, i == rank_idx);
                }
            }
        }

        // 2. Unset / invalid (`None`): NEVER rounded to E.
        let unset = build_status_row_model(StatusField::Strength, None, true);
        assert_eq!(unset.lit_count, 0);
        assert_eq!(unset.rank_badge_text, "未設定");
        assert!(unset.aria_group_label.contains("未設定"));
        assert!(unset.cells.iter().all(|c| !c.lit && !c.selected));
        assert_eq!(
            resolve_status_rank_command(None, StatusRankCommand::Decrement),
            None
        );
        assert_eq!(
            resolve_status_rank_command(None, StatusRankCommand::Increment),
            Some(StatusRank::E)
        );
        assert_eq!(
            resolve_status_rank_command(None, StatusRankCommand::Min),
            Some(StatusRank::E)
        );
        assert_eq!(
            resolve_status_rank_command(None, StatusRankCommand::Max),
            Some(StatusRank::S)
        );

        // 3. Layout breakpoint policy.
        assert_eq!(select_status_layout_mode(1280.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(600.0), StatusLayoutMode::Wide);
        assert_eq!(select_status_layout_mode(599.0), StatusLayoutMode::Narrow);

        // 4. Scoped keybindings (`StatusRow` only; no collision with global/Tab 3/Tab 4 contexts).
        let bindings = shell_keybindings();
        for (key, action_name) in [
            ("left", "g1_shell::StatusRankDecrement"),
            ("right", "g1_shell::StatusRankIncrement"),
            ("home", "g1_shell::StatusRankMin"),
            ("end", "g1_shell::StatusRankMax"),
        ] {
            let matches: Vec<_> = bindings
                .iter()
                .filter(|b| {
                    b.keystrokes().len() == 1
                        && b.keystrokes()[0].inner() == &Keystroke::parse(key).unwrap()
                        && b.action().name() == action_name
                })
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "expected 1 binding for {key} -> {action_name}"
            );
            assert_eq!(
                matches[0].predicate().map(|p| p.to_string()).as_deref(),
                Some("StatusRow"),
                "{key} must be scoped strictly to StatusRow"
            );
        }

        // 5. Distinct theme tokens (focus_ring != accent; track != accent) across all 3 themes.
        for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
            let pal = ThemePalette::for_theme(mode);
            assert_ne!(
                pal.focus_ring, pal.accent,
                "{mode:?}: focus_ring must differ from selection accent"
            );
            assert_ne!(
                pal.status_track_bg, pal.accent,
                "{mode:?}: unlit track must differ from lit accent"
            );
        }
        let _ = theme::StatusTone::Normal;

        // 6. Session keyboard/click semantics, clamping, same-rank no-op, Undo/Redo, recovery round-trip,
        //    and uncommitted Tab 3 skill draft preservation.
        let html = build_html(false, "C");
        let mut ws = SheetWorkspace::open_bytes(
            "tab2-unit.html".to_owned(),
            html.clone(),
            ProcessSaveGate::new(),
        )
        .expect("open workspace");
        let mut skill_tab = SkillTabState::new().expect("skill catalog");
        skill_tab.select_slot(0, &ws);
        let gen0 = ws.generation();
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::C)
        );

        // Same rank click -> no-op.
        ws.edit_status_rank(StatusField::Strength, StatusRank::C)
            .expect("same rank no-op");
        assert_eq!(ws.generation(), gen0);
        assert!(ws.session().peek_undo_skill_slot_uids().is_none());

        // Increment -> B (1 entry), Max -> S (2nd entry), Max clamp -> no-op.
        assert!(
            apply_status_rank_command(&mut ws, StatusField::Strength, StatusRankCommand::Increment)
                .unwrap()
        );
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::B)
        );
        let gen_b = ws.generation();
        assert!(
            apply_status_rank_command(&mut ws, StatusField::Strength, StatusRankCommand::Max)
                .unwrap()
        );
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::S)
        );
        let gen_s = ws.generation();
        assert!(
            !apply_status_rank_command(
                &mut ws,
                StatusField::Strength,
                StatusRankCommand::Increment
            )
            .unwrap()
        );
        assert!(
            !apply_status_rank_command(&mut ws, StatusField::Strength, StatusRankCommand::Max)
                .unwrap()
        );
        assert_eq!(ws.generation(), gen_s);

        // Min -> E, Decrement clamp -> no-op.
        assert!(
            apply_status_rank_command(&mut ws, StatusField::Strength, StatusRankCommand::Min)
                .unwrap()
        );
        assert_eq!(
            ws.session().status_rank(StatusField::Strength),
            Some(StatusRank::E)
        );
        let gen_e = ws.generation();
        assert!(
            !apply_status_rank_command(
                &mut ws,
                StatusField::Strength,
                StatusRankCommand::Decrement
            )
            .unwrap()
        );
        assert!(
            !apply_status_rank_command(&mut ws, StatusField::Strength, StatusRankCommand::Min)
                .unwrap()
        );
        assert_eq!(ws.generation(), gen_e);

        // Undo step by step: E -> S -> B -> C.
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
        // Seed one original skill edit by opening blank vacant slot index 0.
        st.select_slot(0, &ws_uncomm);
        st.update_detail_draft(
            0,
            "未反映名".to_owned(),
            "未反映説明".to_owned(),
            &ws_uncomm,
        );
        assert!(st.has_uncommitted_drafts());
        ws_uncomm
            .edit_status_rank(StatusField::Luck, StatusRank::A)
            .expect("edit luck");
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

        // 7. Read-only status section rejects both mouse and keyboard with zero mutation.
        let ro_html = build_html(true, "C");
        let mut ro_ws =
            SheetWorkspace::open_bytes("tab2-ro.html".to_owned(), ro_html, ProcessSaveGate::new())
                .expect("open ro");
        let ro_gen = ro_ws.generation();
        assert!(!ro_ws.is_status_editable());
        let ro_model = build_status_row_model(
            StatusField::Strength,
            ro_ws.session().status_rank(StatusField::Strength),
            false,
        );
        assert!(ro_model.aria_group_label.contains("読取専用"));
        assert!(
            ro_ws
                .edit_status_rank(StatusField::Strength, StatusRank::S)
                .is_err()
        );
        assert!(
            !apply_status_rank_command(
                &mut ro_ws,
                StatusField::Strength,
                StatusRankCommand::Increment
            )
            .expect("readonly command short-circuits")
        );
        assert!(
            !apply_status_rank_command(
                &mut ro_ws,
                StatusField::Strength,
                StatusRankCommand::Decrement
            )
            .expect("readonly command short-circuits")
        );
        assert_eq!(ro_ws.generation(), ro_gen);
        assert!(ro_ws.session().peek_undo_skill_slot_uids().is_none());
        assert!(!ro_ws.dirty());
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

        assert!(!apply_status_rank_click(&mut ws, StatusField::Strength, StatusRank::S).unwrap());
        for cmd in [
            StatusRankCommand::Decrement,
            StatusRankCommand::Increment,
            StatusRankCommand::Min,
            StatusRankCommand::Max,
        ] {
            assert!(!apply_status_rank_command(&mut ws, StatusField::Strength, cmd).unwrap());
        }
        assert_eq!(ws.session().status_rank(StatusField::Strength), rank0);
        assert_eq!(ws.generation(), gen0);
        assert!(!ws.dirty());
        assert!(ws.session().peek_undo_skill_slot_uids().is_none());
        assert!(ws.session().peek_redo_skill_slot_uids().is_none());
        assert_eq!(
            ws.last_error(),
            Some(&seeded_err),
            "read-only status click/keys must not alter unrelated last_error"
        );

        // Verify read-only ARIA metadata carries exact reason.
        let model = build_status_row_model_with_reason(
            StatusField::Strength,
            rank0,
            false,
            Some(ro_reason),
        );
        assert!(!model.editable);
        assert!(model.aria_group_label.contains("読取専用"));
        assert_eq!(model.aria_group_description, ro_reason);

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
