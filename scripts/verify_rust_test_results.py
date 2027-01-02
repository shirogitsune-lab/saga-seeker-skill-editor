#!/usr/bin/env python3
"""Verify `cargo test --workspace --locked` output against required R3-S1, R3-S2, and R3-S3 acceptance tests (AUD-61).

Prevents false-pass CI runs when required tests are deleted, ignored, skipped, or unparseable.
Separately tracks R3-S1 (28 tests + 3 compile_fail doctests), R3-S2 (16 tests + S1 regression),
and R3-S3 (11 tests: AUD-70, AUD-73, 3 catalogs, pre-decode image checks, AUD-74/75 subIcons/voice,
icon/voiceId patch, S3-09 real 512x512 WebP q90 pipeline, and AUD-77 stage-wise peak memory) and outputs a machine-readable JSON
summary for dynamic GitHub Actions Job Summary generation.

Usage:
  python scripts/verify_rust_test_results.py --log work/cargo-test.txt --summary-out work/test-summary.json
  python scripts/verify_rust_test_results.py --self-test
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

REQUIRED_TESTS: dict[str, tuple[str, ...]] = {
    "S1-01": (
        "s1_01_load_synthetic_html_diagnoses_only_mismatched_section",
        "unsupported_format_version_makes_whole_sheet_readonly",
        "adr0016_duplicate_json_key_in_profile_makes_only_profile_readonly",
        "s1_01_and_s1_02_open_edit_save_as_and_verify_on_real_ntfs",
    ),
    "S1-02": (
        "s1_02_core_local_patch_preserves_unedited_bytes_newlines_unknown_keys_and_readonly_section",
        "empty_profile_value_renders_placeholder_and_reloads_empty",
        "restoring_baseline_value_clears_dirty_state",
        "s1_01_and_s1_02_open_edit_save_as_and_verify_on_real_ntfs",
    ),
    "S1-03": (
        "s1_03a_b_c_d_continuous_saves_and_undo_redo_dirty_semantics",
    ),
    "S1-04": (
        "s1_04_differential_comparison_against_isolated_python_v230",
    ),
    "S1-05": (
        "s1_05_ntfs_original_hardlink_lock_external_update_and_new_race",
        "s1_05_ntfs_restricted_dacl_inheritance_and_access_denied",
        "s1_05_win32_non_overwriting_rename_rejects_existing_and_cancel_preserves_state",
        "s1_05_stage7_acl_merge_failure_aborts_without_ignore_retry",
        "aud_57_overwrite_confirmation_and_destination_protection",
        "aud_65_initial_original_metadata_protection",
    ),
    "S1-06": (
        "s1_06_replacefilew_partial_failures_1175_1176_1177",
        "s1_06_stage_8_1_reload_failure_and_stage_8_2_backup_missing_or_unreadable",
        "s1_06_stage_8_2_toctou_external_update_preserves_backup_and_warns",
        "s1_06_stage_8_4_backup_delete_failure_after_match_is_warning_not_uncertain",
        "aud_59_replacefilew_partial_failures_without_backup_lower_level",
        "aud_59_stage_8_1_reload_io_diag_mismatch_and_original_pin_failure",
        "aud_59_stage_8_2_backup_verify_interrupted_and_mid_verify_change",
        "aud_59_stage_8_4_backup_swapped_before_delete_preserves_unrelated_file",
        "aud_59_cancel_save_request_preserves_all_state",
        "session::tests::aud_59_diagnostics_match_expected_detects_section_divergence",
    ),
    "S1-07": (
        "s1_07_generation_changes_pre_and_post_publish",
        "aud_63_stale_save_undo_redo_dirty_and_recovery_transitions",
        "aud_64_save_request_identity_correlation_and_gate_checks",
    ),
    "S2-01": ("s2_01_parse_all_nine_sections_and_accessors",),
    "S2-02": ("s2_02_per_section_mismatch_and_readonly_isolation",),
    "S2-03": ("s2_03_duplicate_json_key_detection_all_nine_sections",),
    "S2-04": ("s2_04_local_patch_preserves_unedited_bytes_and_escapes",),
    "S2-05": ("s2_05_name_and_profile_multi_edit_and_continuous_save",),
    "S2-06": ("s2_06_skills_classification_id_repair_and_reorder",),
    "S2-07": ("s2_07_personalities_independent_of_skills_and_patching",),
    "S2-08": ("s2_08_memories_display_boundary_limits_and_tags",),
    "S2-09": ("s2_09_status_structure_and_local_patch",),
    "S2-10": ("s2_10_icon_subicons_voice_preservation",),
    "S2-11": ("s2_11_survey_319_synthetic_regression_suite",),
    "S2-12": ("s2_12_differential_comparison_all_sections_against_v230",),
    "S2-13": (
        "s2_13_multi_section_session_undo_redo_dirty_and_stale_save",
        "aud_69_post_save_undo_redo_and_delayed_skill_save",
        "aud_72_skill_id_repair_history_and_post_save_undo",
    ),
    "S2-14": ("s2_14_invalid_inputs_bounds_and_patch_conflicts",),
    "S3-01": ("s3_01_aud70_v230_diff_skills_personalities_and_memory_boundary",),
    "S3-03": ("aud_73_null_and_duplicate_skill_id_repair_and_repeated_undo",),
    "S3-04": ("s3_04_default_skills_and_personality_catalogs",),
    "S3-05": ("s3_05_voice_catalog_csv_bounds_and_validation",),
    "S3-06": ("s3_06_image_pre_decode_bounds_exif_and_crop_validation",),
    "S3-07": (
        "s3_07_sub_icons_validation_and_local_patch",
        "aud_74_simultaneous_voice_and_sub_icons_removal",
        "aud_75_sub_icons_load_validation_and_unknown_key_preservation",
    ),
    "S3-08": ("s3_08_main_icon_png_preservation_and_webp_replacement_and_voice_patch",),
    "S3-09": (
        "s3_09_real_image_decode_exif_crop_and_512_webp_q90",
        "aud_77_stage_peak_memory_and_16bit_pre_decode_rejection",
    ),
    "S4-01": ("s4_01_markdown_v2_export_all_memories_and_special_chars",),
    "S4-02": (
        "s4_02_markdown_8_classifications_bounds_utf8_and_legacy_consent",
        "aud_80_legacy_personality_slot_overflow_and_bounds",
    ),
    "S4-03": ("s4_03_new_blank_and_markdown_sheet_generation_and_reload",),
    "S4-04": ("s4_04_differential_comparison_markdown_and_new_sheet_against_v230",),
    "S4-05": ("s4_05_session_unsaved_markdown_export_preview_failure_and_save_new_sheet",),
    "S5-01": ("s5_01_windows_junction_identity_and_save_fault_matrix",),
    "S5-02": (
        "s5_02_two_generation_recovery_and_t_safe_07b",
        "aud_82_full_session_edit_recovery_and_baseline_validation",
        "aud_83_unreadable_recovery_slot_protection_and_limit",
    ),
    "S5-03": ("s5_03_settings_migration_hkcu_readonly_and_fallbacks",),
    "R4-INIT": (
        "aud_66_multi_session_save_dispatch_misdelivery_and_worker_loss",
        "aud_66_cancel_request_misdelivery_recovery_and_isolation",
        "aud_85_same_store_instance_retry_after_unlock",
        "aud_86_recovery_bounds_and_strict_string_decode",
    ),
    "R4-G1": (
        "shell::tests::r4_g1_shell_themes_tabs_settings_and_background",
        "tests::aud_87_startup_display_maps_to_window_options_and_persists",
        "tests::aud_88_background_asset_detection_decode_hc_override_and_restore",
        "tests::r4_g1_gpui_action_dispatch_and_focus_traversal",
    ),
    "R4-G2": (
        "tests::aud_90_background_blur_and_real_window_verification",
        "g2_editor::tests::r4_g2_shared_session_compare_window_undo_redo_and_isolation",
        "g2_editor::tests::r4_g2_profile_status_readonly_ime_and_recovery_roundtrip",
        "g2_editor::tests::aud_92_detached_compare_token_lifecycle_and_failure_rollback",
        "g2_editor::tests::aud_93_ime_target_lock_and_cancel_commit_semantics",
        "tests::aud_91_92_93_normal_startup_two_window_and_ime_integration",
    ),
    "V3-NR": (
        "tests::v3_rename_identity_and_legacy_data_preservation",
        "nr_01_preserve_absent_empty_and_existing_name_reading",
        "nr_02_add_update_name_independence_and_held_deletion",
        "nr_03_special_characters_escaping_and_unchanged_bytes",
        "nr_04_duplicate_null_number_and_readonly_rejection",
        "g2_editor::tests::nr_05_name_reading_ime_composition_undo_redo_and_guard",
        "nr_06_name_reading_recovery_crash_and_legacy_draft2_compat",
        "nr_07_new_sheet_and_markdown_roundtrip_with_and_without_name_reading",
        "nr_08_windows_web_roundtrip_and_fixture_parity",
    ),
    "R4-G3-INIT": (
        "g2_editor::tests::aud_94_compare_window_lifecycle_stale_events_and_rapid_toggle",
        "g2_editor::tests::aud_95_main_close_guard_ime_unsaved_and_reentrancy",
        "tests::aud_94_95_real_window_compare_lifecycle_and_ime_close_guard",
        "shell::tests::r4_g3_init_unconnected_tab_labels_and_copy_consistency",
    ),
    "R4-G3A": (
        "g3a_01_default_catalog_apply_and_exact_validation",
        "g3a_02_empty_slot_vacant_append_and_contiguous_multi_add",
        "g3a_03_middle_and_tail_deletion_and_variable_reorder",
        "g3a_04_protected_default_replacement_and_id_repair",
        "g3a_05_negative_and_boundary_rejections",
        "g3a_06_session_skill_commands_and_pending_default_lifecycle",
        "g3a_07_variable_count_undo_redo_and_post_save_rebuild",
        "g3a_08_ssse_draft2_recovery_roundtrip_all_13_scenarios",
        "g3a_09_ssse_draft2_legacy_compat_and_corruption_negative_tests",
        "aud_111_unedited_vacant_li_byte_preservation",
        "aud_112_rejected_operations_preserve_draft_invariance",
        "aud_108_readonly_skills_does_not_block_other_section_recovery",
        "aud_109_pending_confirm_composite_recovery_and_saved_default_protection",
        "aud_110_post_save_undo_redo_recovery_roundtrip_and_meta_sync",
        "aud_113_post_save_undo_reorder_all_24_permutations_and_repair_guard",
        "aud_114_post_save_undo_duplicate_semantic_reorder_preserves_unknown_fields",
    ),
    "R4-G3B": (
        "g3b_personalities::tests::g3b_01_catalog_filters_search_and_contiguous_edit_flow",
        "g3b_personalities::tests::g3b_02_bounds_duplicates_invalid_drops_and_invariance",
        "g3b_personalities::tests::g3b_03_readonly_isolation_unknown_skill_and_byte_preservation",
        "g3b_personalities::tests::g3b_04_ime_search_guard_and_compare_window_sync",
        "tests::g3b_05_keyboard_actions_dnd_themes_and_real_window_tab4",
        "g3b_personalities::tests::aud_115_keyboard_navigation_filter_reconcile_and_ime_enter_guard",
        "g3b_personalities::tests::aud_117_dnd_occupied_insert_empty_append_and_rejection_contract",
        "g3b_personalities_view::tests::aud_115_keybindings_and_focus_contexts",
        "g3b_personalities_view::tests::aud_116_real_window_gui_event_flow_and_negative_cases",
        "g3b_personalities_view::tests::aud_118_real_window_catalog_scroll_tracking_and_bounds",
        "g3b_personalities_view::tests::aud_116_real_window_ime_commit_enter_with_selected_candidate",
    ),
    "R4-G3C": (
        "g3c_skills::tests::g3c_01_master_list_detail_edit_vacant_multi_add_and_uncommitted_isolation",
        "g3c_skills::tests::g3c_02_catalog_search_filter_pending_lifecycle_and_generation_invariance",
        "g3c_skills::tests::g3c_03_protected_default_two_step_replace_and_id_repair_consent_and_aud72",
        "g3c_skills::tests::g3c_04_delete_middle_tail_reorder_readonly_and_composite_recovery",
        "g3c_skills::tests::g3c_05_ime_guards_across_skill_inputs_catalog_and_confirm_flows",
        "g3c_skills_view::tests::g3c_06_keybindings_focus_contexts_and_copy_consistency",
        "g3c_skills_view::tests::g3c_07_real_window_tab3_gui_event_flow_and_catalog_scroll_bounds",
        "g3c_skills_view::tests::g3c_08_real_window_tab3_ime_protected_replace_and_id_repair",
        "g3c_skills::tests::aud_119_uncommitted_drafts_preserved_across_edits_reorder_delete_and_undo",
        "g3c_skills::tests::aud_120_gui_uncommitted_blocks_close_switch_and_export_distinct_from_session_dirty",
        "g3c_skills::tests::aud_121_pending_confirm_commits_latest_uncommitted_text_atomically",
        "g3c_skills::tests::aud_122_id_repair_consent_invalidates_on_change_and_matches_committed_values",
        "g3c_skills_view::tests::aud_123_real_window_ime_inputs_stay_mounted_across_rerender",
        "g3c_skills_view::tests::aud_124_real_window_gui_event_buttons_and_true_scroll_negative_control",
        "g3c_skills::tests::aud_125_protected_replace_target_uid_and_content_identity_guard",
        "g3c_skills::tests::aud_126_protected_replace_step2_draft_preserved_against_competing_ops",
        "g3c_skills_view::tests::aud_125_126_real_window_protected_replace_gui_events_and_compare_undo",
        "g3c_skills::tests::aud_128_same_uid_kind_transition_and_uncommitted_draft_guard",
    ),
    "R4-G3D": (
        "g3d_integration::tests::g3d_01_cross_tab_multi_section_edit_save_reload_recovery_and_byte_preservation",
        "g3d_integration::tests::g3d_02_windows_web_all_tab1_to_4_parity_and_roundtrip",
        "g3d_integration::tests::g3d_03_real_window_cross_tab_compare_window_and_focus_integration",
        "g2_status::tests::tab2_01_status_dropdown_model_unset_readonly_layout_and_invariance",
        "g2_status_view::tests::tab2_02_real_window_status_dropdown_expand_select_esc_undo_readonly_and_bottom_popup",
        "tests::aud_136_close_guard_saved_edited_uncommitted_and_ime_recovery",
        "g2_status::tests::aud_134_readonly_status_blocks_edit_without_error_pollution_and_preserves_other_sections",
    ),
    "R4-G4A": (
        "g4a_01_core_fill_placeholder_memories_bounds_and_invariance",
        "g4a_02_session_memory_6_commands_0_to_15_to_0_and_6_7_boundary",
        "g4a_03_session_voice_and_sub_icons_commands_aud74_aud75_and_utf16",
        "g4a_04_aud135_ssse_draft2_recovery_compatibility_and_atomic_rejection",
        "g4a_05_aud135_post_save_undo_redo_multi_save_recovery_and_readonly_isolation",
        "aud_139_recreated_memory_id_consistency_and_unknown_attr_isolation",
        "aud_140_voice_null_empty_string_absent_and_set_roundtrip",
        "aud_141_deleted_and_saved_sub_icons_preserve_unknown_outer_and_inner_attrs",
        "aud_142_recovery_reference_integrity_and_semantic_output_parity",
        "aud_143_deleted_and_saved_memory_preserves_unknown_json_html_and_tag_encoding",
        "aud_144_sub_icon_character_compatibility_and_script_safe_preservation",
        "aud_145_empty_sub_icons_array_vs_absent_key_roundtrip",
        "aud_146_sub_icon_legacy_label_edit_save_undo_recovery_and_parity",
        "aud_147_memory_html_and_json_preservation_bounds_and_loss_prevention",
        "aud_147_oversize_json_boundary_move_and_shared_eligibility",
    ),
    "R4-G4B": (
        "g4b_api_atomic_commit_slot_summaries_and_memory_id",
        "g4b_memories::tests::g4b_01_memory_list_bounds_0_1_6_7_15_16_and_all_6_commands",
        "g4b_memories::tests::g4b_02_aud147_shared_eligibility_direct_indirect_and_live_overflow",
        "g4b_memories::tests::g4b_03_bound_uncommitted_drafts_recreation_isolation_and_multi_item",
        "g4b_memories::tests::g4b_04_tags_empty_dup_order_special_guideline_counter_and_atomic_apply",
        "g4b_memories::tests::g4b_05_undo_redo_recovery_readonly_isolation_tab1_to_5_and_source_bytes",
        "g4b_memories_view::tests::g4b_06_keybindings_layout_and_focus_contexts",
        "g4b_memories_view::tests::g4b_06_real_window_tab5_gui_event_flow_and_scroll_bounds",
        "g4b_memories_view::tests::g4b_07_real_window_tab5_ime_uncommitted_conflicts_and_aud147_controls",
        "g4b_memories::tests::aud_148_tag_input_draft_preserved_per_memory_and_guarded",
        "g4b_memories::tests::aud_148_dirty_tag_input_blocks_delete_button_and_key_without_loss",
        "g4b_memories_view::tests::aud_148_real_window_dirty_tag_delete_button_and_key_guard",
        "g4b_memories_view::tests::aud_149_real_window_mouse_free_tab_order_and_tag_keyboard_flow",
        "g4b_memories::tests::aud_150_confirm_flow_guards_post_request_edits_and_state_changes",
    ),
    "R4-G4C": (
        "g4c_api_sub_icon_slot_summaries_voice_restore_and_backup",
        "g4c_voice_icons::tests::g4c_01_voice_display_overlay_12_requirements_and_aud140",
        "g4c_voice_icons::tests::g4c_02_sub_icons_legacy_label_aud146_uid_draft_aud148_and_confirm_aud150",
        "g4c_voice_icons::tests::g4c_03_thumbnail_cache_bounds_lru_stale_async_and_corrupt_isolation",
        "g4c_voice_icons::tests::g4c_04_aud74_combined_delete_readonly_isolation_and_cross_tab_bytes",
        "g4c_voice_icons_view::tests::g4c_05_keybindings_focus_contexts_and_copy_consistency",
        "g4c_voice_icons_view::tests::g4c_06_real_window_tab6_mouse_free_keyboard_overlay_and_scroll_bounds",
        "g4c_voice_icons_view::tests::g4c_07_real_window_tab6_ime_guards_corrupt_icon_and_cross_tab_regression",
        "aud_151_sub_icon_double_restore_prevention_and_uid_uniqueness",
        "g4c_voice_icons::tests::aud_151_gui_backup_invalidated_on_undo_and_double_restore_rejected",
        "g4c_voice_icons_view::tests::aud_152_real_window_delete_confirm_label_input_sync_and_guards",
        "g4c_voice_icons_view::tests::aud_153_real_window_voice_overlay_resync_across_reopen_ime_and_sheet_switch",
    ),
}

# Exact list of Rust tests gated by SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 (aud_90 stays unconditional).
REAL_WINDOW_GATED_TESTS = (
    "g2_status_view::tests::tab2_02_real_window_status_dropdown_expand_select_esc_undo_readonly_and_bottom_popup",
    "g3b_personalities_view::tests::aud_116_real_window_gui_event_flow_and_negative_cases",
    "g3b_personalities_view::tests::aud_118_real_window_catalog_scroll_tracking_and_bounds",
    "g3b_personalities_view::tests::aud_116_real_window_ime_commit_enter_with_selected_candidate",
    "g3c_skills_view::tests::g3c_07_real_window_tab3_gui_event_flow_and_catalog_scroll_bounds",
    "g3c_skills_view::tests::g3c_08_real_window_tab3_ime_protected_replace_and_id_repair",
    "g3c_skills_view::tests::aud_123_real_window_ime_inputs_stay_mounted_across_rerender",
    "g3c_skills_view::tests::aud_124_real_window_gui_event_buttons_and_true_scroll_negative_control",
    "g3c_skills_view::tests::aud_125_126_real_window_protected_replace_gui_events_and_compare_undo",
    "g3d_integration::tests::g3d_03_real_window_cross_tab_compare_window_and_focus_integration",
    "g4b_memories_view::tests::g4b_06_real_window_tab5_gui_event_flow_and_scroll_bounds",
    "g4b_memories_view::tests::g4b_07_real_window_tab5_ime_uncommitted_conflicts_and_aud147_controls",
    "g4b_memories_view::tests::aud_148_real_window_dirty_tag_delete_button_and_key_guard",
    "g4b_memories_view::tests::aud_149_real_window_mouse_free_tab_order_and_tag_keyboard_flow",
    "g4c_voice_icons_view::tests::g4c_06_real_window_tab6_mouse_free_keyboard_overlay_and_scroll_bounds",
    "g4c_voice_icons_view::tests::g4c_07_real_window_tab6_ime_guards_corrupt_icon_and_cross_tab_regression",
    "g4c_voice_icons_view::tests::aud_152_real_window_delete_confirm_label_input_sync_and_guards",
    "g4c_voice_icons_view::tests::aud_153_real_window_voice_overlay_resync_across_reopen_ime_and_sheet_switch",
    "tests::r4_g1_gpui_action_dispatch_and_focus_traversal",
    "tests::aud_91_92_93_normal_startup_two_window_and_ime_integration",
    "tests::aud_94_95_real_window_compare_lifecycle_and_ime_close_guard",
    "tests::g3b_05_keyboard_actions_dnd_themes_and_real_window_tab4",
    "tests::aud_136_close_guard_saved_edited_uncommitted_and_ime_recovery",
)

S1_GROUPS = ("S1-01", "S1-02", "S1-03", "S1-04", "S1-05", "S1-06", "S1-07")
S2_GROUPS = (
    "S2-01",
    "S2-02",
    "S2-03",
    "S2-04",
    "S2-05",
    "S2-06",
    "S2-07",
    "S2-08",
    "S2-09",
    "S2-10",
    "S2-11",
    "S2-12",
    "S2-13",
    "S2-14",
)
S3_GROUPS = ("S3-01", "S3-03", "S3-04", "S3-05", "S3-06", "S3-07", "S3-08", "S3-09")
S4_GROUPS = ("S4-01", "S4-02", "S4-03", "S4-04", "S4-05")
S5_GROUPS = ("S5-01", "S5-02", "S5-03")
R4_GROUPS = ("R4-INIT", "R4-G1", "R4-G2", "V3-NR", "R4-G3-INIT", "R4-G3A", "R4-G3B", "R4-G3C", "R4-G3D", "R4-G4A", "R4-G4B", "R4-G4C")

REQUIRED_COMPILE_FAIL_DOCTESTS = 3
DOCTEST_COMPILE_FAIL_RE = re.compile(
    r"^test\s+.+session\.rs\s+-\s+session::(?:SaveRequest|SaveResult)\s+\(line\s+\d+\)\s+-\s+compile fail\s+\.\.\.\s+(ok|FAILED|ignored)"
)

TEST_LINE_RE = re.compile(r"^test\s+([A-Za-z0-9_:]+)\s+\.\.\.\s+(ok|FAILED|ignored)(?:\s|$)")
RESULT_LINE_RE = re.compile(
    r"^test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)


def read_text_auto(path: Path) -> str:
    raw = path.read_bytes()
    if raw.startswith(b"\xff\xfe") or raw.startswith(b"\xfe\xff"):
        return raw.decode("utf-16")
    if raw.startswith(b"\xef\xbb\xbf"):
        return raw.decode("utf-8-sig")
    return raw.decode("utf-8")


def verify_test_log(text: str, real_window_mode: str = "auto") -> tuple[dict, list[str]]:
    errors: list[str] = []
    observed: dict[str, str] = {}
    compile_fail_ok = 0
    passed = 0
    failed = 0
    ignored = 0
    result_blocks = 0

    for line in text.splitlines():
        s = line.strip()
        m_doc = DOCTEST_COMPILE_FAIL_RE.match(s)
        if m_doc:
            if m_doc.group(1) == "ok":
                compile_fail_ok += 1
            else:
                errors.append(f"[doctest-not-ok] compile_fail doctest not ok: {s}")
            continue
        m_test = TEST_LINE_RE.match(s)
        if m_test:
            observed[m_test.group(1)] = m_test.group(2)
            continue
        m_res = RESULT_LINE_RE.match(s)
        if m_res:
            result_blocks += 1
            passed += int(m_res.group(2))
            failed += int(m_res.group(3))
            ignored += int(m_res.group(4))

    if result_blocks == 0:
        errors.append("[test-parse] no 'test result:' summary lines found in cargo test output")

    required_all = sorted({name for names in REQUIRED_TESTS.values() for name in names})
    missing: list[str] = []
    not_ok: list[str] = []
    group_status: dict[str, str] = {}

    for group, names in REQUIRED_TESTS.items():
        group_missing = [n for n in names if n not in observed]
        group_bad = [f"{n}({observed[n]})" for n in names if n in observed and observed[n] != "ok"]
        if group_missing or group_bad:
            group_status[group] = "失敗"
        else:
            group_status[group] = "成功"

    # S2-15 verifies R3-S1 regression suite (all S1-01..S1-07 + 3 compile_fail doctests).
    s1_all_ok = (
        all(group_status.get(g) == "成功" for g in S1_GROUPS)
        and compile_fail_ok >= REQUIRED_COMPILE_FAIL_DOCTESTS
    )
    group_status["S2-15"] = "成功" if s1_all_ok else "失敗"

    s1_req_names = sorted({n for g in S1_GROUPS for n in REQUIRED_TESTS[g]})
    s2_req_names = sorted({n for g in S2_GROUPS for n in REQUIRED_TESTS[g]})
    s3_req_names = sorted({n for g in S3_GROUPS for n in REQUIRED_TESTS[g]})
    s4_req_names = sorted({n for g in S4_GROUPS for n in REQUIRED_TESTS[g]})
    s5_req_names = sorted({n for g in S5_GROUPS for n in REQUIRED_TESTS[g]})
    r4_req_names = sorted({n for g in R4_GROUPS for n in REQUIRED_TESTS[g]})
    s1_passed = sum(1 for n in s1_req_names if observed.get(n) == "ok")
    s2_passed = sum(1 for n in s2_req_names if observed.get(n) == "ok")
    s3_passed = sum(1 for n in s3_req_names if observed.get(n) == "ok")
    s4_passed = sum(1 for n in s4_req_names if observed.get(n) == "ok")
    s5_passed = sum(1 for n in s5_req_names if observed.get(n) == "ok")
    r4_passed = sum(1 for n in r4_req_names if observed.get(n) == "ok")

    for req in required_all:
        if req not in observed:
            missing.append(req)
        elif observed[req] != "ok":
            not_ok.append(f"{req}={observed[req]}")

    if missing:
        errors.append(f"[test-missing] missing required tests: {', '.join(missing)}")
    if not_ok:
        errors.append(f"[test-not-ok] required tests not ok: {', '.join(not_ok)}")
    if passed == 0:
        errors.append("[test-zero] zero tests passed")
    if failed != 0:
        errors.append(f"[test-failed] {failed} test(s) failed")
    if ignored != 0:
        errors.append(f"[test-ignored] {ignored} test(s) ignored")
    if compile_fail_ok < REQUIRED_COMPILE_FAIL_DOCTESTS:
        errors.append(
            f"[doctest-missing] expected >= {REQUIRED_COMPILE_FAIL_DOCTESTS} ownership compile_fail doctests, observed {compile_fail_ok}"
        )

    rw_total = len(REAL_WINDOW_GATED_TESTS)
    rw_passed = sum(1 for n in REAL_WINDOW_GATED_TESTS if observed.get(n) == "ok")
    if real_window_mode == "skipped_in_ci":
        rw_ui_executed = False
        rw_note = (
            "CI_SKIPPED_REAL_WINDOW: SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 is unset on normal CI; "
            f"{rw_passed}/{rw_total} gated harnesses exited ok with their real-window UI bodies skipped "
            "(NOT real-window UI pass)."
        )
    elif real_window_mode == "executed":
        rw_ui_executed = True
        rw_note = (
            f"EXECUTED_LOCAL_REAL_WINDOW: SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 enabled; "
            f"{rw_passed}/{rw_total} gated real GPUI window tests passed."
        )
    else:
        rw_ui_executed = None
        rw_note = (
            f"AUTO_UNSPECIFIED: {rw_passed}/{rw_total} gated harnesses exited ok; "
            "caller did not declare whether SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 was set."
        )

    summary = {
        "ok": len(errors) == 0,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "required_total": len(required_all),
        "required_passed": len(required_all) - len(missing) - len(not_ok),
        "s1_required_total": len(s1_req_names),
        "s1_required_passed": s1_passed,
        "s2_required_total": len(s2_req_names),
        "s2_required_passed": s2_passed,
        "s3_required_total": len(s3_req_names),
        "s3_required_passed": s3_passed,
        "s4_required_total": len(s4_req_names),
        "s4_required_passed": s4_passed,
        "s5_required_total": len(s5_req_names),
        "s5_required_passed": s5_passed,
        "r4_required_total": len(r4_req_names),
        "r4_required_passed": r4_passed,
        "compile_fail_doctests_ok": compile_fail_ok,
        "real_window_mode": real_window_mode,
        "real_window_gated_total": rw_total,
        "real_window_gated_passed_in_log": rw_passed,
        "real_window_ui_executed": rw_ui_executed,
        "real_window_note": rw_note,
        "missing_required": missing,
        "not_ok_required": not_ok,
        "groups": group_status,
        "errors": errors,
    }
    return summary, errors


def run_self_test() -> int:
    required_all = sorted({name for names in REQUIRED_TESTS.values() for name in names})
    doctest_lines = [
        "test crates\\sheet-app\\src\\session.rs - session::SaveRequest (line 184) - compile fail ... ok",
        "test crates\\sheet-app\\src\\session.rs - session::SaveRequest (line 193) - compile fail ... ok",
        "test crates\\sheet-app\\src\\session.rs - session::SaveResult (line 271) - compile fail ... ok",
    ]
    good_lines = [f"test {n} ... ok" for n in required_all] + doctest_lines
    good_lines.append(
        f"test result: ok. {len(required_all) + len(doctest_lines)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;"
    )
    summary, errs = verify_test_log("\n".join(good_lines))
    if errs or not summary["ok"]:
        print(f"SELF_TEST_FAILED(clean): {errs}", file=sys.stderr)
        return 1

    # 1. Missing a required test (e.g. S1-04 deleted)
    missing_lines = [f"test {n} ... ok" for n in required_all if "s1_04" not in n] + doctest_lines
    missing_lines.append(f"test result: ok. {len(missing_lines)} passed; 0 failed; 0 ignored;")
    _, errs_m = verify_test_log("\n".join(missing_lines))
    if not any("[test-missing]" in e for e in errs_m):
        print(f"SELF_TEST_FAILED(missing required not detected): {errs_m}", file=sys.stderr)
        return 1

    # 2. Required test ignored
    ignored_lines = [
        f"test {n} ... ignored" if "s1_05_ntfs_restricted_dacl" in n else f"test {n} ... ok"
        for n in required_all
    ] + doctest_lines
    ignored_lines.append(f"test result: ok. {len(required_all) + len(doctest_lines) - 1} passed; 0 failed; 1 ignored;")
    _, errs_i = verify_test_log("\n".join(ignored_lines))
    if not any("[test-ignored]" in e for e in errs_i) or not any("[test-not-ok]" in e for e in errs_i):
        print(f"SELF_TEST_FAILED(ignored test not detected): {errs_i}", file=sys.stderr)
        return 1

    # 3. Missing compile_fail doctests must fail
    no_doc_lines = [f"test {n} ... ok" for n in required_all]
    no_doc_lines.append(f"test result: ok. {len(required_all)} passed; 0 failed; 0 ignored;")
    _, errs_d = verify_test_log("\n".join(no_doc_lines))
    if not any("[doctest-missing]" in e for e in errs_d):
        print(f"SELF_TEST_FAILED(missing doctests not detected): {errs_d}", file=sys.stderr)
        return 1

    # 4. Unparseable / empty log
    _, errs_p = verify_test_log("build failed before running tests\n")
    if not any("[test-parse]" in e for e in errs_p):
        print(f"SELF_TEST_FAILED(unparseable log not detected): {errs_p}", file=sys.stderr)
        return 1

    # 5. Missing an S2 required test (e.g. S2-12 v2.3.0 diff deleted)
    missing_s2 = [f"test {n} ... ok" for n in required_all if "s2_12" not in n] + doctest_lines
    missing_s2.append(f"test result: ok. {len(missing_s2)} passed; 0 failed; 0 ignored;")
    s2_sum, errs_s2 = verify_test_log("\n".join(missing_s2))
    if not any("[test-missing]" in e and "s2_12" in e for e in errs_s2) or s2_sum["groups"]["S2-12"] != "失敗":
        print(f"SELF_TEST_FAILED(missing S2 required not detected): {errs_s2}", file=sys.stderr)
        return 1

    # 6. Missing AUD-69 post-save Undo/Redo regression test under S2-13
    missing_aud69 = [f"test {n} ... ok" for n in required_all if "aud_69" not in n] + doctest_lines
    missing_aud69.append(f"test result: ok. {len(missing_aud69)} passed; 0 failed; 0 ignored;")
    a69_sum, errs_a69 = verify_test_log("\n".join(missing_aud69))
    if not any("[test-missing]" in e and "aud_69" in e for e in errs_a69) or a69_sum["groups"]["S2-13"] != "失敗":
        print(f"SELF_TEST_FAILED(missing AUD-69 required not detected): {errs_a69}", file=sys.stderr)
        return 1

    # 7. Missing AUD-72 skill ID repair regression test under S2-13
    missing_aud72 = [f"test {n} ... ok" for n in required_all if "aud_72" not in n] + doctest_lines
    missing_aud72.append(f"test result: ok. {len(missing_aud72)} passed; 0 failed; 0 ignored;")
    a72_sum, errs_a72 = verify_test_log("\n".join(missing_aud72))
    if not any("[test-missing]" in e and "aud_72" in e for e in errs_a72) or a72_sum["groups"]["S2-13"] != "失敗":
        print(f"SELF_TEST_FAILED(missing AUD-72 required not detected): {errs_a72}", file=sys.stderr)
        return 1

    # 8. Missing R3-S3 test (e.g. S3-06 image pre-decode bounds)
    missing_s3 = [f"test {n} ... ok" for n in required_all if "s3_06" not in n] + doctest_lines
    missing_s3.append(f"test result: ok. {len(missing_s3)} passed; 0 failed; 0 ignored;")
    s3_sum, errs_s3 = verify_test_log("\n".join(missing_s3))
    if not any("[test-missing]" in e and "s3_06" in e for e in errs_s3) or s3_sum["groups"]["S3-06"] != "失敗":
        print(f"SELF_TEST_FAILED(missing S3 required not detected): {errs_s3}", file=sys.stderr)
        return 1

    # 9. Missing S3-09 / AUD-74 / AUD-75 / AUD-77 / S4-04 / AUD-80 / S5-02 tests must fail their groups
    for needle, group in (
        ("s3_09", "S3-09"),
        ("aud_74", "S3-07"),
        ("aud_75", "S3-07"),
        ("aud_77", "S3-09"),
        ("s4_04", "S4-04"),
        ("aud_80", "S4-02"),
        ("s5_02", "S5-02"),
        ("aud_82", "S5-02"),
        ("aud_83", "S5-02"),
        ("aud_66_multi", "R4-INIT"),
        ("aud_66_cancel", "R4-INIT"),
        ("aud_85", "R4-INIT"),
        ("aud_86", "R4-INIT"),
        ("r4_g1_shell", "R4-G1"),
        ("aud_87", "R4-G1"),
        ("aud_88", "R4-G1"),
        ("r4_g1_gpui_action", "R4-G1"),
        ("aud_90", "R4-G2"),
        ("r4_g2_shared_session", "R4-G2"),
        ("r4_g2_profile_status", "R4-G2"),
        ("aud_92_detached_compare", "R4-G2"),
        ("aud_93_ime_target", "R4-G2"),
        ("aud_91_92_93_normal_startup", "R4-G2"),
        ("v3_rename_identity", "V3-NR"),
        ("nr_01_preserve", "V3-NR"),
        ("nr_02_add_update", "V3-NR"),
        ("nr_03_special_characters", "V3-NR"),
        ("nr_04_duplicate_null", "V3-NR"),
        ("nr_05_name_reading_ime", "V3-NR"),
        ("nr_06_name_reading_recovery", "V3-NR"),
        ("nr_07_new_sheet_and_markdown", "V3-NR"),
        ("nr_08_windows_web_roundtrip", "V3-NR"),
        ("aud_94_compare_window_lifecycle", "R4-G3-INIT"),
        ("aud_95_main_close_guard", "R4-G3-INIT"),
        ("aud_94_95_real_window_compare", "R4-G3-INIT"),
        ("r4_g3_init_unconnected_tab", "R4-G3-INIT"),
        ("g3a_01_default_catalog_apply", "R4-G3A"),
        ("g3a_02_empty_slot_vacant_append", "R4-G3A"),
        ("g3a_03_middle_and_tail_deletion", "R4-G3A"),
        ("g3a_04_protected_default_replacement", "R4-G3A"),
        ("g3a_05_negative_and_boundary", "R4-G3A"),
        ("g3a_06_session_skill_commands", "R4-G3A"),
        ("g3a_07_variable_count_undo_redo", "R4-G3A"),
        ("g3a_08_ssse_draft2_recovery_roundtrip", "R4-G3A"),
        ("g3a_09_ssse_draft2_legacy_compat", "R4-G3A"),
        ("aud_111_unedited_vacant_li_byte_preservation", "R4-G3A"),
        ("aud_112_rejected_operations_preserve_draft_invariance", "R4-G3A"),
        ("aud_108_readonly_skills_does_not_block_other_section_recovery", "R4-G3A"),
        ("aud_109_pending_confirm_composite_recovery_and_saved_default_protection", "R4-G3A"),
        ("aud_110_post_save_undo_redo_recovery_roundtrip_and_meta_sync", "R4-G3A"),
        ("aud_113_post_save_undo_reorder_all_24_permutations_and_repair_guard", "R4-G3A"),
        ("aud_114_post_save_undo_duplicate_semantic_reorder_preserves_unknown_fields", "R4-G3A"),
        ("g3b_01_catalog_filters_search_and_contiguous_edit_flow", "R4-G3B"),
        ("g3b_02_bounds_duplicates_invalid_drops_and_invariance", "R4-G3B"),
        ("g3b_03_readonly_isolation_unknown_skill_and_byte_preservation", "R4-G3B"),
        ("g3b_04_ime_search_guard_and_compare_window_sync", "R4-G3B"),
        ("g3b_05_keyboard_actions_dnd_themes_and_real_window_tab4", "R4-G3B"),
        ("aud_115_keyboard_navigation_filter_reconcile_and_ime_enter_guard", "R4-G3B"),
        ("aud_117_dnd_occupied_insert_empty_append_and_rejection_contract", "R4-G3B"),
        ("aud_115_keybindings_and_focus_contexts", "R4-G3B"),
        ("aud_116_real_window_gui_event_flow_and_negative_cases", "R4-G3B"),
        ("aud_118_real_window_catalog_scroll_tracking_and_bounds", "R4-G3B"),
        ("aud_116_real_window_ime_commit_enter_with_selected_candidate", "R4-G3B"),
        ("g3c_01_master_list_detail_edit_vacant_multi_add_and_uncommitted_isolation", "R4-G3C"),
        ("g3c_02_catalog_search_filter_pending_lifecycle_and_generation_invariance", "R4-G3C"),
        ("g3c_03_protected_default_two_step_replace_and_id_repair_consent_and_aud72", "R4-G3C"),
        ("g3c_04_delete_middle_tail_reorder_readonly_and_composite_recovery", "R4-G3C"),
        ("g3c_05_ime_guards_across_skill_inputs_catalog_and_confirm_flows", "R4-G3C"),
        ("g3c_06_keybindings_focus_contexts_and_copy_consistency", "R4-G3C"),
        ("g3c_07_real_window_tab3_gui_event_flow_and_catalog_scroll_bounds", "R4-G3C"),
        ("g3c_08_real_window_tab3_ime_protected_replace_and_id_repair", "R4-G3C"),
        ("aud_119_uncommitted_drafts_preserved_across_edits_reorder_delete_and_undo", "R4-G3C"),
        ("aud_120_gui_uncommitted_blocks_close_switch_and_export_distinct_from_session_dirty", "R4-G3C"),
        ("aud_121_pending_confirm_commits_latest_uncommitted_text_atomically", "R4-G3C"),
        ("aud_122_id_repair_consent_invalidates_on_change_and_matches_committed_values", "R4-G3C"),
        ("aud_123_real_window_ime_inputs_stay_mounted_across_rerender", "R4-G3C"),
        ("aud_124_real_window_gui_event_buttons_and_true_scroll_negative_control", "R4-G3C"),
        ("aud_125_protected_replace_target_uid_and_content_identity_guard", "R4-G3C"),
        ("aud_126_protected_replace_step2_draft_preserved_against_competing_ops", "R4-G3C"),
        ("aud_125_126_real_window_protected_replace_gui_events_and_compare_undo", "R4-G3C"),
        ("aud_128_same_uid_kind_transition_and_uncommitted_draft_guard", "R4-G3C"),
        ("g3d_01_cross_tab_multi_section_edit_save_reload_recovery_and_byte_preservation", "R4-G3D"),
        ("g3d_02_windows_web_all_tab1_to_4_parity_and_roundtrip", "R4-G3D"),
        ("g3d_03_real_window_cross_tab_compare_window_and_focus_integration", "R4-G3D"),
        ("tab2_01_status_dropdown_model_unset_readonly_layout_and_invariance", "R4-G3D"),
        ("tab2_02_real_window_status_dropdown_expand_select_esc_undo_readonly_and_bottom_popup", "R4-G3D"),
        ("aud_136_close_guard_saved_edited_uncommitted_and_ime_recovery", "R4-G3D"),
        ("aud_134_readonly_status_blocks_edit_without_error_pollution_and_preserves_other_sections", "R4-G3D"),
        ("g4a_01_core_fill_placeholder_memories_bounds_and_invariance", "R4-G4A"),
        ("g4a_02_session_memory_6_commands_0_to_15_to_0_and_6_7_boundary", "R4-G4A"),
        ("g4a_03_session_voice_and_sub_icons_commands_aud74_aud75_and_utf16", "R4-G4A"),
        ("g4a_04_aud135_ssse_draft2_recovery_compatibility_and_atomic_rejection", "R4-G4A"),
        ("g4a_05_aud135_post_save_undo_redo_multi_save_recovery_and_readonly_isolation", "R4-G4A"),
        ("aud_139_recreated_memory_id_consistency_and_unknown_attr_isolation", "R4-G4A"),
        ("aud_140_voice_null_empty_string_absent_and_set_roundtrip", "R4-G4A"),
        ("aud_141_deleted_and_saved_sub_icons_preserve_unknown_outer_and_inner_attrs", "R4-G4A"),
        ("aud_142_recovery_reference_integrity_and_semantic_output_parity", "R4-G4A"),
        ("aud_143_deleted_and_saved_memory_preserves_unknown_json_html_and_tag_encoding", "R4-G4A"),
        ("aud_144_sub_icon_character_compatibility_and_script_safe_preservation", "R4-G4A"),
        ("aud_145_empty_sub_icons_array_vs_absent_key_roundtrip", "R4-G4A"),
        ("aud_146_sub_icon_legacy_label_edit_save_undo_recovery_and_parity", "R4-G4A"),
        ("aud_147_memory_html_and_json_preservation_bounds_and_loss_prevention", "R4-G4A"),
        ("aud_147_oversize_json_boundary_move_and_shared_eligibility", "R4-G4A"),
        ("g4b_api_atomic_commit_slot_summaries_and_memory_id", "R4-G4B"),
        ("g4b_01_memory_list_bounds_0_1_6_7_15_16_and_all_6_commands", "R4-G4B"),
        ("g4b_02_aud147_shared_eligibility_direct_indirect_and_live_overflow", "R4-G4B"),
        ("g4b_03_bound_uncommitted_drafts_recreation_isolation_and_multi_item", "R4-G4B"),
        ("g4b_04_tags_empty_dup_order_special_guideline_counter_and_atomic_apply", "R4-G4B"),
        ("g4b_05_undo_redo_recovery_readonly_isolation_tab1_to_5_and_source_bytes", "R4-G4B"),
        ("g4b_06_keybindings_layout_and_focus_contexts", "R4-G4B"),
        ("g4b_06_real_window_tab5_gui_event_flow_and_scroll_bounds", "R4-G4B"),
        ("g4b_07_real_window_tab5_ime_uncommitted_conflicts_and_aud147_controls", "R4-G4B"),
        ("aud_148_tag_input_draft_preserved_per_memory_and_guarded", "R4-G4B"),
        ("aud_148_dirty_tag_input_blocks_delete_button_and_key_without_loss", "R4-G4B"),
        ("aud_148_real_window_dirty_tag_delete_button_and_key_guard", "R4-G4B"),
        ("aud_149_real_window_mouse_free_tab_order_and_tag_keyboard_flow", "R4-G4B"),
        ("aud_150_confirm_flow_guards_post_request_edits_and_state_changes", "R4-G4B"),
        ("g4c_api_sub_icon_slot_summaries_voice_restore_and_backup", "R4-G4C"),
        ("g4c_01_voice_display_overlay_12_requirements_and_aud140", "R4-G4C"),
        ("g4c_02_sub_icons_legacy_label_aud146_uid_draft_aud148_and_confirm_aud150", "R4-G4C"),
        ("g4c_03_thumbnail_cache_bounds_lru_stale_async_and_corrupt_isolation", "R4-G4C"),
        ("g4c_04_aud74_combined_delete_readonly_isolation_and_cross_tab_bytes", "R4-G4C"),
        ("g4c_05_keybindings_focus_contexts_and_copy_consistency", "R4-G4C"),
        ("g4c_06_real_window_tab6_mouse_free_keyboard_overlay_and_scroll_bounds", "R4-G4C"),
        ("g4c_07_real_window_tab6_ime_guards_corrupt_icon_and_cross_tab_regression", "R4-G4C"),
        ("aud_151_sub_icon_double_restore_prevention_and_uid_uniqueness", "R4-G4C"),
        ("aud_151_gui_backup_invalidated_on_undo_and_double_restore_rejected", "R4-G4C"),
        ("aud_152_real_window_delete_confirm_label_input_sync_and_guards", "R4-G4C"),
        ("aud_153_real_window_voice_overlay_resync_across_reopen_ime_and_sheet_switch", "R4-G4C"),
    ):
        missing_case = [f"test {n} ... ok" for n in required_all if needle not in n] + doctest_lines
        missing_case.append(f"test result: ok. {len(missing_case)} passed; 0 failed; 0 ignored;")
        c_sum, errs_c = verify_test_log("\n".join(missing_case))
        if not any("[test-missing]" in e and needle in e for e in errs_c) or c_sum["groups"][group] != "失敗":
            print(f"SELF_TEST_FAILED(missing {needle} not detected): {errs_c}", file=sys.stderr)
            return 1

    # Verify real-window mode reporting explicitly distinguishes skipped_in_ci vs executed.
    rw_skip_sum, rw_skip_errs = verify_test_log("\n".join(good_lines), real_window_mode="skipped_in_ci")
    if (
        rw_skip_errs
        or rw_skip_sum["real_window_mode"] != "skipped_in_ci"
        or rw_skip_sum["real_window_ui_executed"] is not False
        or rw_skip_sum["real_window_gated_total"] != 23
        or rw_skip_sum["real_window_gated_passed_in_log"] != 23
    ):
        print(f"SELF_TEST_FAILED(real_window skipped_in_ci): {rw_skip_sum}", file=sys.stderr)
        return 1

    rw_exec_sum, rw_exec_errs = verify_test_log("\n".join(good_lines), real_window_mode="executed")
    if (
        rw_exec_errs
        or rw_exec_sum["real_window_mode"] != "executed"
        or rw_exec_sum["real_window_ui_executed"] is not True
        or rw_exec_sum["real_window_gated_total"] != 23
        or rw_exec_sum["real_window_gated_passed_in_log"] != 23
    ):
        print(f"SELF_TEST_FAILED(real_window executed): {rw_exec_sum}", file=sys.stderr)
        return 1

    print("VERIFY_RUST_TEST_RESULTS_SELFTEST_OK (137/137 cases passed)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Rust cargo test output (AUD-61)")
    parser.add_argument("--log", type=Path, help="Path to captured cargo test output")
    parser.add_argument("--summary-out", type=Path, help="Optional path to write JSON summary")
    parser.add_argument(
        "--real-window-mode",
        choices=("auto", "executed", "skipped_in_ci"),
        default="auto",
        help="Explicitly declare whether SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 executed UI bodies",
    )
    parser.add_argument("--self-test", action="store_true", help="Run self-tests")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.log:
        parser.error("--log is required unless --self-test is set")

    summary, errors = verify_test_log(read_text_auto(args.log), real_window_mode=args.real_window_mode)
    if args.summary_out:
        args.summary_out.parent.mkdir(parents=True, exist_ok=True)
        args.summary_out.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if errors:
        print("VERIFY_RUST_TEST_RESULTS_FAILED:", file=sys.stderr)
        for e in errors:
            print("  -", e, file=sys.stderr)
        return 1

    print(
        f"VERIFY_RUST_TEST_RESULTS_OK: passed={summary['passed']} failed={summary['failed']} "
        f"ignored={summary['ignored']} required={summary['required_passed']}/{summary['required_total']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
