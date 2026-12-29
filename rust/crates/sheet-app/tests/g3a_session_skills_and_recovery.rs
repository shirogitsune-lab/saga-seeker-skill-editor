// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G3a / AUD-107 acceptance, round-trip, legacy compatibility, and negative tests for
//! variable-count `Session` skill editing, pending default catalog state, Undo/Redo, post-save
//! `rebuild_draft` (preserving AUD-72), and backward-compatible `SSSE-DRAFT-2` recovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sheet_app::{
    AppError, ProcessSaveGate, RecoveryStore, SaveDestination, SaveFailure, Session, Sha256Digest,
    WindowsSaveOps,
};
use sheet_core::{
    CoreError, DefaultSkillRecord, SkillKind, bundled_default_skill_catalog, load_character_sheet,
};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "saga-seeker-g3a-{prefix}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample_default(id: &str) -> DefaultSkillRecord {
    bundled_default_skill_catalog()
        .expect("bundled default catalog must load")
        .get_by_id(id)
        .expect("default skill must exist")
        .clone()
}

fn synthetic_g3a_sheet(skills_json: &str, skills_lis: &str) -> Vec<u8> {
    format!(
        concat!(
            "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n",
            "<h1 id=\"name-value\">G3aキャラ</h1>\r\n",
            "<img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n",
            "<section id=\"detail\">\r\n",
            "  <div class=\"tab-content\" data-tab-key=\"Basic Settings\">基本設定</div>\n",
            "  <div class=\"tab-content\" data-tab-key=\"Appearance\">外見</div>\r\n",
            "  <div class=\"tab-content\" data-tab-key=\"Personality\">性格</div>\n",
            "  <div class=\"tab-content\" data-tab-key=\"Speaking Style\">口調</div>\r\n",
            "  <div class=\"tab-content\" data-tab-key=\"Background\">背景</div>\n",
            "  <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">役割</div>\r\n",
            "  <div class=\"tab-content\" data-tab-key=\"Other Traits\">（未入力）</div>\n",
            "</section>\r\n",
            "<ul id=\"abilities-value\">\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">D</span></li>\r\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐久力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">C</span></li>\r\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精神力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li></ul><span class=\"parameter-rank\">B</span></li>\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素早さ</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li></ul><span class=\"parameter-rank\">A</span></li>\r\n",
            "  <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li></ul><span class=\"parameter-rank\">S</span></li>\n",
            "</ul>\r\n",
            "<ul id=\"skills-value\">{}</ul>\n",
            "<ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
            "<ul id=\"memories-value\">",
            "<li data-memory-id=\"m0\" data-memory-title=\"記憶0\" data-memory-summary=\"s0\" data-memory-location=\"l0\" data-memory-intent=\"i0\" data-memory-outcome=\"o0\" data-memory-tags=\"[&quot;t0&quot;]\">記憶0</li>",
            "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
            "</ul>\n",
            "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
            "{{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-29T00:00:00Z\",\"data\":{{",
            "\"name\":\"G3aキャラ\",",
            "\"profile\":{{\"basicSettings\":\"基本設定\",\"appearance\":\"外見\",\"personality\":\"性格\",\"speechStyle\":\"口調\",\"background\":\"背景\",\"talentsAndRole\":\"役割\",\"otherFeatures\":\"\"}},",
            "\"status\":{{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"}},",
            "\"icon\":{{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},",
            "\"skills\":{},",
            "\"personalities\":[{{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}}],",
            "\"memories\":[{{\"id\":\"m0\",\"title\":\"記憶0\",\"summary\":\"s0\",\"location\":\"l0\",\"intent\":\"i0\",\"outcome\":\"o0\",\"tags\":[\"t0\"],\"isPlaceholder\":false}}]",
            "}}}}\r\n</script>\r\n</body>\n</html>\r\n"
        ),
        skills_lis, skills_json
    )
    .into_bytes()
}

fn default_rich_sheet() -> Vec<u8> {
    let def1 = sample_default("1");
    let json = format!(
        concat!(
            "[",
            r#"{{"id":"sk1","name":"元技","description":"元説明","type":"","key":"","extraOrig":"stay"}},"#,
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}},"#,
            r#"{{"id":"","name":"要修復","description":"修復説明","type":"","key":""}},"#,
            r#"{{"id":"","name":"","description":"","type":"","key":"__ce2_empty_slot__"}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let lis = format!(
        concat!(
            r#"<li data-x="keep0" data-skill-id="sk1" data-skill-name="元技" data-skill-type="" data-skill-description="元説明">元技</li>"#,
            r#"<li data-x="keep1" data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li data-x="keep2" data-skill-id="" data-skill-name="要修復" data-skill-type="" data-skill-description="修復説明">要修復</li>"#,
            r#"<li>&nbsp;</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    synthetic_g3a_sheet(&json, &lis)
}

fn write_and_open(dir: &Path, name: &str, bytes: &[u8]) -> (PathBuf, Session) {
    let p = dir.join(name);
    fs::write(&p, bytes).expect("write sheet");
    let s = Session::open_file(&p, ProcessSaveGate::new(), &WindowsSaveOps).expect("open session");
    (p, s)
}

#[test]
fn g3a_06_session_skill_commands_and_pending_default_lifecycle() {
    let tmp = TempDirGuard::new("commands");
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let (_, mut s) = write_and_open(tmp.path(), "sheet.html", &default_rich_sheet());

    assert_eq!(s.total_skill_slot_count(), 6);
    assert_eq!(s.vacant_skill_slot_count(), 2);
    assert!(!s.has_pending_default_skills());

    // Select pending default on slot 0 (existing Original).
    let g0 = s.generation();
    s.select_pending_default_skill(0, def2.clone()).unwrap();
    assert!(s.has_pending_default_skills());
    assert_eq!(s.pending_default_skill(0), Some(&def2));
    assert_eq!(s.skills()[0].kind, SkillKind::Default);
    assert_ne!(s.generation(), g0);

    // Edit pending text with CRLF matching catalog -> stays exact Default!
    let crlf_desc = def2.description.replace('\n', "\r\n");
    s.edit_pending_default_skill(0, &def2.name, &crlf_desc)
        .unwrap();
    assert_eq!(s.skills()[0].kind, SkillKind::Default);
    assert_eq!(s.skills()[0].id.as_deref(), Some(def2.id.as_str()));

    // Edit pending text to diverge -> converts to Original WITHOUT 2-step confirmations!
    s.edit_pending_default_skill(0, "改変pending", "独自説明")
        .unwrap();
    assert_eq!(s.skills()[0].kind, SkillKind::Original);
    assert_eq!(s.skills()[0].name.as_deref(), Some("改変pending"));
    assert_eq!(s.pending_default_skill(0), Some(&def2));

    // Revert pending text back to catalog -> returns to exact Default!
    s.edit_pending_default_skill(0, &def2.name, &def2.description)
        .unwrap();
    assert_eq!(s.skills()[0].kind, SkillKind::Default);
    assert_eq!(s.skills()[0].id.as_deref(), Some(def2.id.as_str()));

    // Cancel pending restores pre-selection Original (`sk1`, "元技") and clears dirty!
    s.cancel_pending_default_skill(0).unwrap();
    assert!(!s.has_pending_default_skills());
    assert_eq!(s.skills()[0].id.as_deref(), Some("sk1"));
    assert_eq!(s.skills()[0].name.as_deref(), Some("元技"));
    assert!(!s.dirty());

    // Select pending on trailing vacant slot (4), then cancel -> slot removed!
    s.select_pending_default_skill(4, def1.clone()).unwrap();
    assert_eq!(s.skills().len(), 5);
    s.cancel_pending_default_skill(4).unwrap();
    assert_eq!(s.skills().len(), 4);
    assert!(!s.has_pending_default_skills());
    assert!(!s.dirty());

    // Confirm pending clears pending marker while keeping the edit!
    s.select_pending_default_skill(3, def2.clone()).unwrap();
    s.confirm_pending_default_skill(3).unwrap();
    assert!(!s.has_pending_default_skills());
    assert_eq!(s.skills()[3].kind, SkillKind::Default);
    assert!(s.dirty());

    // Protected default replacement on slot 1 strictly rejects missing confirmations in Session.
    let gen_before = s.generation();
    let rec_before = s.recovery_retained();
    for (c1, c2) in [(false, false), (true, false), (false, true)] {
        assert!(matches!(
            s.replace_default_skill_with_original(1, "置換", "説明", c1, c2),
            Err(AppError::Core(CoreError::ConsentRequired(_)))
        ));
        assert_eq!(s.generation(), gen_before);
        assert_eq!(s.recovery_retained(), rec_before);
        assert_eq!(s.skills()[1].kind, SkillKind::Default);
    }

    // No-op apply_default_skill does NOT increment generation.
    let gen_noop = s.generation();
    s.apply_default_skill(1, def1).unwrap();
    assert_eq!(s.generation(), gen_noop);

    // Remaining commands: replace_default (with 2 confirms), edit_empty, add_vacant_original,
    // add_vacant_default, delete (middle & tail), reorder, ID repair.
    s.replace_default_skill_with_original(1, "保護置換", "置換説明", true, true)
        .unwrap();
    assert_eq!(s.skills()[1].kind, SkillKind::Original);
    s.edit_original_skill(2, "修復済み", "同意", true).unwrap();
    assert_eq!(s.skills()[2].kind, SkillKind::Original);
    s.add_vacant_original_skill(4, "空き枠追加", "説明4")
        .unwrap();
    s.add_vacant_default_skill(5, def2).unwrap();
    assert_eq!(s.skills().len(), 6);
    s.delete_skill(0).unwrap(); // middle delete -> explicit empty
    assert_eq!(s.skills()[0].kind, SkillKind::EmptySlot);
    assert_eq!(s.skills()[0].key.as_deref(), Some("__ce2_empty_slot__"));
    s.edit_empty_skill(0, "空枠再入力", "再作成").unwrap();
    assert_eq!(s.skills()[0].kind, SkillKind::Original);
    s.delete_skill(5).unwrap(); // tail delete -> len 5
    assert_eq!(s.skills().len(), 5);
    s.reorder_skills(vec![4, 3, 2, 1, 0]).unwrap();
    assert_eq!(s.skills()[0].name.as_deref(), Some("空き枠追加"));
    assert_eq!(s.skills()[4].name.as_deref(), Some("空枠再入力"));
}

#[test]
fn g3a_07_variable_count_undo_redo_and_post_save_rebuild() {
    let tmp = TempDirGuard::new("undo-redo");
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let (orig_path, mut s) = write_and_open(tmp.path(), "orig.html", &default_rich_sheet());
    let orig_sha = Sha256Digest::of(&fs::read(&orig_path).unwrap());

    // Pre-save Undo/Redo across add -> middle delete -> reorder -> protected replace -> pending.
    s.add_vacant_original_skill(4, "追加1", "d1").unwrap();
    assert_eq!(s.skills().len(), 5);
    s.delete_skill(0).unwrap();
    assert_eq!(s.skills()[0].kind, SkillKind::EmptySlot);
    s.reorder_skills(vec![4, 1, 2, 3, 0]).unwrap();
    assert_eq!(s.skills()[0].name.as_deref(), Some("追加1"));
    s.replace_default_skill_with_original(1, "置換1", "r1", true, true)
        .unwrap();
    s.select_pending_default_skill(2, def2.clone()).unwrap();
    assert!(s.has_pending_default_skills());

    // Undo pending -> undo replace -> undo reorder -> undo middle delete -> undo add -> clean!
    assert!(s.undo().unwrap());
    assert!(!s.has_pending_default_skills());
    assert!(s.undo().unwrap());
    assert_eq!(s.skills()[1].kind, SkillKind::Default);
    assert!(s.undo().unwrap());
    assert_eq!(s.skills()[0].kind, SkillKind::EmptySlot);
    assert!(s.undo().unwrap());
    assert_eq!(s.skills()[0].id.as_deref(), Some("sk1"));
    assert!(s.undo().unwrap());
    assert_eq!(s.skills().len(), 4);
    assert!(!s.dirty());

    // Redo one step, then new edit invalidates Redo stack.
    assert!(s.redo().unwrap());
    assert_eq!(s.skills().len(), 5);
    s.add_vacant_default_skill(5, def2.clone()).unwrap();
    assert!(!s.redo().unwrap());

    // Save failure (attempting overwrite of original) keeps edits and pending state intact.
    s.select_pending_default_skill(0, def1).unwrap();
    assert!(matches!(
        s.save_as(&orig_path, &SaveDestination::New, &WindowsSaveOps),
        Err(SaveFailure::OriginalOverwriteRejected)
    ));
    assert!(s.has_pending_default_skills());
    assert_eq!(s.skills().len(), 6);

    // Save to new path clears pending state and updates verified_baseline.
    let saved_a = tmp.path().join("saved_a.html");
    let out_a = s
        .save_as(&saved_a, &SaveDestination::New, &WindowsSaveOps)
        .expect("save_a must succeed");
    assert!(!s.dirty());
    assert!(!s.has_pending_default_skills());
    assert!(matches!(out_a, sheet_app::SaveOutcome::Saved { .. }));
    assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);

    // Post-save Undo across variable-count add/pending succeeds and re-marks dirty.
    assert!(s.undo().unwrap());
    assert!(s.dirty());
    assert_eq!(s.skills()[0].id.as_deref(), Some("sk1"));
    assert!(s.redo().unwrap());
    assert!(!s.dirty());
    assert_eq!(s.skills()[0].kind, SkillKind::Default);

    // AUD-72 contract strictly preserved: saving an ID repair MUST reject post-save Undo!
    let (repair_path, mut rs) = write_and_open(tmp.path(), "repair_orig.html", &default_rich_sheet());
    let _ = repair_path;
    rs.edit_original_skill(2, "修復後", "同意あり", true).unwrap();
    let saved_repair = tmp.path().join("saved_repair.html");
    rs.save_as(&saved_repair, &SaveDestination::New, &WindowsSaveOps)
        .unwrap();
    assert_eq!(rs.skills()[2].kind, SkillKind::Original);
    assert!(matches!(
        rs.undo(),
        Err(AppError::Core(CoreError::InvalidEdit(_)))
    ));
    // Rejected undo leaves state & clean status intact.
    assert_eq!(rs.skills()[2].kind, SkillKind::Original);
    assert!(!rs.dirty());
}

#[test]
fn g3a_08_ssse_draft2_recovery_roundtrip_all_13_scenarios() {
    let tmp = TempDirGuard::new("recovery-13");
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let (orig_path, _) = write_and_open(tmp.path(), "orig.html", &default_rich_sheet());
    let orig_sha = Sha256Digest::of(&fs::read(&orig_path).unwrap());

    let run_case = |label: &str, edit: &dyn Fn(&mut Session), check: &dyn Fn(&mut Session)| {
        let rec_dir = tmp.path().join(format!("rec-{label}"));
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        edit(&mut s);
        let expected_skills = s.skills().to_vec();
        let expected_has_pending = s.has_pending_default_skills();
        let expected_rendered =
            sheet_core::render_and_verify(s.verified_baseline().sheet(), s.draft())
                .unwrap()
                .into_bytes();

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();

        let mut r =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp)
            .unwrap_or_else(|e| panic!("recovery scenario '{label}' failed: {e}"));
        assert_eq!(r.skills(), expected_skills.as_slice(), "scenario {label}");
        assert_eq!(
            r.has_pending_default_skills(),
            expected_has_pending,
            "scenario {label}"
        );
        let recovered_rendered =
            sheet_core::render_and_verify(r.verified_baseline().sheet(), r.draft())
                .unwrap()
                .into_bytes();
        assert_eq!(recovered_rendered, expected_rendered, "scenario {label}");
        assert_eq!(Sha256Digest::of(&fs::read(&orig_path).unwrap()), orig_sha);
        check(&mut r);
    };

    // 1. Default apply
    run_case(
        "01-default-apply",
        &|s| s.apply_default_skill(0, def2.clone()).unwrap(),
        &|r| assert_eq!(r.skills()[0].id.as_deref(), Some(def2.id.as_str())),
    );
    // 2. Pending catalog selection (including cancel after recovery!)
    run_case(
        "02-pending-select",
        &|s| s.select_pending_default_skill(0, def2.clone()).unwrap(),
        &|r| {
            assert_eq!(r.pending_default_skill(0), Some(&def2));
            r.cancel_pending_default_skill(0).unwrap();
            assert!(!r.has_pending_default_skills());
            assert_eq!(r.skills()[0].id.as_deref(), Some("sk1"));
            assert!(!r.dirty());
        },
    );
    // 3. Pending name/description modification
    run_case(
        "03-pending-modify",
        &|s| {
            s.select_pending_default_skill(0, def2.clone()).unwrap();
            s.edit_pending_default_skill(0, "改変済pending", "変更説明")
                .unwrap();
        },
        &|r| {
            assert_eq!(r.pending_default_skill(0), Some(&def2));
            assert_eq!(r.skills()[0].kind, SkillKind::Original);
            assert_eq!(r.skills()[0].name.as_deref(), Some("改変済pending"));
        },
    );
    // 4. Original edit
    run_case(
        "04-original-edit",
        &|s| s.edit_original_skill(0, "元技改", "新説明", false).unwrap(),
        &|r| assert_eq!(r.skills()[0].name.as_deref(), Some("元技改")),
    );
    // 5. Empty-slot edit
    run_case(
        "05-empty-edit",
        &|s| s.edit_empty_skill(3, "空枠新規", "空枠説明").unwrap(),
        &|r| assert_eq!(r.skills()[3].kind, SkillKind::Original),
    );
    // 6. Single vacant append
    run_case(
        "06-vacant-single",
        &|s| s.add_vacant_original_skill(4, "単一追加", "d").unwrap(),
        &|r| assert_eq!(r.skills().len(), 5),
    );
    // 7. Multiple contiguous vacant appends
    run_case(
        "07-vacant-multi",
        &|s| {
            s.add_vacant_original_skill(4, "連続1", "d1").unwrap();
            s.add_vacant_original_skill(5, "連続2", "d2").unwrap();
        },
        &|r| assert_eq!(r.skills().len(), 6),
    );
    // 8. Middle deletion
    run_case(
        "08-middle-delete",
        &|s| s.delete_skill(0).unwrap(),
        &|r| {
            assert_eq!(r.skills()[0].kind, SkillKind::EmptySlot);
            assert_eq!(r.skills()[0].key.as_deref(), Some("__ce2_empty_slot__"));
        },
    );
    // 9. Tail deletion
    run_case(
        "09-tail-delete",
        &|s| s.delete_skill(3).unwrap(),
        &|r| assert_eq!(r.skills().len(), 3),
    );
    // 10. Reorder
    run_case(
        "10-reorder",
        &|s| s.reorder_skills(vec![3, 1, 2, 0]).unwrap(),
        &|r| {
            assert_eq!(r.skills()[1].id.as_deref(), Some(def1.id.as_str()));
            assert_eq!(r.skills()[3].id.as_deref(), Some("sk1"));
        },
    );
    // 11. Protected replacement
    run_case(
        "11-protected-replace",
        &|s| {
            s.replace_default_skill_with_original(1, "保護置換", "置換後", true, true)
                .unwrap()
        },
        &|r| assert_eq!(r.skills()[1].kind, SkillKind::Original),
    );
    // 12. ID repair
    run_case(
        "12-id-repair",
        &|s| s.edit_original_skill(2, "修復技", "修復後", true).unwrap(),
        &|r| assert_eq!(r.skills()[2].kind, SkillKind::Original),
    );
    // 13. Mixed multi-operation sequence (add + edit + middle delete + reorder + pending)
    run_case(
        "13-mixed",
        &|s| {
            s.edit_original_skill(0, "元技改", "説明改", false).unwrap();
            s.add_vacant_original_skill(4, "新規4", "d4").unwrap();
            s.delete_skill(1).unwrap();
            s.select_pending_default_skill(2, def2.clone()).unwrap();
            s.reorder_skills(vec![4, 2, 0, 1, 3]).unwrap();
        },
        &|r| {
            assert_eq!(r.skills().len(), 5);
            assert_eq!(r.pending_default_skill(1), Some(&def2));
            assert_eq!(r.skills()[3].key.as_deref(), Some("__ce2_empty_slot__"));
            let out = String::from_utf8(
                sheet_core::render_and_verify(r.verified_baseline().sheet(), r.draft())
                    .unwrap()
                    .into_bytes(),
            )
            .unwrap();
            assert!(out.contains(r#""extraOrig":"stay""#));
            assert!(out.contains(r#"data-x="keep0""#));
        },
    );
}

#[test]
fn g3a_09_ssse_draft2_legacy_compat_and_corruption_negative_tests() {
    let tmp = TempDirGuard::new("recovery-neg");
    let def1 = sample_default("1");
    let skills_json = format!(
        concat!(
            "[",
            r#"{{"id":"sk1","name":"元技","description":"元説明","type":"","key":""}},"#,
            r#"{{"id":"sk2","name":"","description":"未知","type":"","key":""}},"#,
            r#"{{"id":"{}","name":"{}","description":"{}","type":"{}","key":"{}"}}"#,
            "]"
        ),
        def1.id, def1.name, def1.description, def1.skill_type, def1.key
    );
    let skills_lis = format!(
        concat!(
            r#"<li data-skill-id="sk1" data-skill-name="元技" data-skill-type="" data-skill-description="元説明">元技</li>"#,
            r#"<li data-skill-id="sk2" data-skill-name="" data-skill-type="" data-skill-description="未知"></li>"#,
            r#"<li data-skill-id="{}" data-skill-name="{}" data-skill-type="{}" data-skill-description="{}">{}</li>"#,
            r#"<li>&nbsp;</li><li>&nbsp;</li>"#
        ),
        def1.id, def1.name, def1.skill_type, def1.description, def1.name
    );
    let sheet_bytes = synthetic_g3a_sheet(&skills_json, &skills_lis);
    let (_, mut s) = write_and_open(tmp.path(), "legacy.html", &sheet_bytes);
    let base_sha = s.verified_baseline().sha256().to_hex();

    // 1. Legacy SSSE-DRAFT-2 payload WITHOUT any new optional skill keys restores cleanly.
    let legacy_payload = [
        "SSSE-DRAFT-2".to_owned(),
        format!("baseline_sha256={base_sha}"),
        "name=\"G3aキャラ\"".to_owned(),
        "skills.count=3".to_owned(),
        "skill.0.id=\"sk1\"".to_owned(),
        "skill.0.kind=Original".to_owned(),
        "skill.0.name=\"旧形式復旧技\"".to_owned(),
        "skill.0.description=\"旧形式説明\"".to_owned(),
        "skill.0.repaired=false".to_owned(),
        "skill.1.id=\"sk2\"".to_owned(),
        "skill.1.kind=Unknown".to_owned(),
        "skill.1.name=\"\"".to_owned(),
        "skill.1.description=\"未知\"".to_owned(),
        "skill.1.repaired=false".to_owned(),
        format!("skill.2.id=\"{}\"", def1.id),
        "skill.2.kind=Default".to_owned(),
        format!("skill.2.name=\"{}\"", def1.name),
        format!(
            "skill.2.description={}",
            serde_json_like_str(&def1.description)
        ),
        "skill.2.repaired=false".to_owned(),
        "personalities.count=1".to_owned(),
        "personality.0.id=1".to_owned(),
        "personality.0.name=\"慎重\"".to_owned(),
        "personality.0.keyword_type=\"長所\"".to_owned(),
        "personality.0.karma=\"+1\"".to_owned(),
        "memories.count=1".to_owned(),
        "memory.0.placeholder=false".to_owned(),
        "memory.0.id=\"m0\"".to_owned(),
        "memory.0.title=\"記憶0\"".to_owned(),
        "memory.0.summary=\"s0\"".to_owned(),
        "memory.0.location=\"l0\"".to_owned(),
        "memory.0.intent=\"i0\"".to_owned(),
        "memory.0.outcome=\"o0\"".to_owned(),
        "memory.0.tags.count=1".to_owned(),
        "memory.0.tag.0=\"t0\"".to_owned(),
    ]
    .join("\n");
    s.apply_recovery_payload(&legacy_payload)
        .expect("legacy SSSE-DRAFT-2 must remain readable");
    assert_eq!(s.skills()[0].name.as_deref(), Some("旧形式復旧技"));
    assert_eq!(s.skills()[1].kind, SkillKind::Unknown);

    // Prepare a known-good current payload as base for corruption tests.
    let (_, mut live) = write_and_open(tmp.path(), "live.html", &sheet_bytes);
    live.edit_name("保持される編集").unwrap();
    let gen_before = live.generation();
    let skills_before = live.skills().to_vec();

    let assert_rejected = |session: &mut Session, bad: &str, label: &str| {
        assert!(
            session.apply_recovery_payload(bad).is_err(),
            "corrupted payload '{label}' must be rejected"
        );
        assert_eq!(session.name_value(), Some("保持される編集"), "{label}");
        assert_eq!(session.generation(), gen_before, "{label}");
        assert_eq!(session.skills(), skills_before.as_slice(), "{label}");
    };

    // Baseline SHA mismatch
    let bad_sha = legacy_payload.replace(&base_sha, &"0".repeat(64));
    assert_rejected(&mut live, &bad_sha, "baseline-sha-mismatch");

    // Count exceeding total slots (3 base + 2 vacant = 5)
    let bad_count = legacy_payload.replace("skills.count=3", "skills.count=6");
    assert_rejected(&mut live, &bad_count, "skills-count-exceeds-capacity");

    // Duplicate source_index
    let dup_src = format!("{legacy_payload}\nskill.0.source_index=0\nskill.1.source_index=0");
    assert_rejected(&mut live, &dup_src, "duplicate-source-index");

    // Out-of-bounds source_index
    let oob_src = format!("{legacy_payload}\nskill.0.source_index=99");
    assert_rejected(&mut live, &oob_src, "oob-source-index");

    // Invalid/unknown pending_default_id
    let bad_pending = format!("{legacy_payload}\nskill.0.pending_default_id=\"99999\"");
    assert_rejected(&mut live, &bad_pending, "unknown-pending-default-id");

    // Mismatched apply_default catalog fields
    let bad_def = legacy_payload.replace(
        &format!("skill.2.name=\"{}\"", def1.name),
        "skill.2.name=\"改ざん名\"",
    );
    let bad_def = format!("{bad_def}\nskill.2.op=apply_default");
    assert_rejected(&mut live, &bad_def, "mismatched-default-catalog");

    // Tampered edit of Unknown skill
    let bad_unk = legacy_payload.replace("skill.1.name=\"\"", "skill.1.name=\"改ざん未知\"");
    assert_rejected(&mut live, &bad_unk, "tampered-unknown-skill");

    // Empty name for original skill
    let bad_empty_name =
        legacy_payload.replace("skill.0.name=\"旧形式復旧技\"", "skill.0.name=\"\"");
    assert_rejected(&mut live, &bad_empty_name, "empty-name-original");

    // Ensure load_character_sheet still agrees on original untouched file
    assert_eq!(load_character_sheet(sheet_bytes).unwrap().skills().len(), 3);
}

fn serde_json_like_str(s: &str) -> String {
    String::from_utf8(sheet_core::encode_script_safe_json_string(s)).unwrap()
}
