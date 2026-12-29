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
    let (repair_path, mut rs) =
        write_and_open(tmp.path(), "repair_orig.html", &default_rich_sheet());
    let _ = repair_path;
    rs.edit_original_skill(2, "修復後", "同意あり", true)
        .unwrap();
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
    run_case("08-middle-delete", &|s| s.delete_skill(0).unwrap(), &|r| {
        assert_eq!(r.skills()[0].kind, SkillKind::EmptySlot);
        assert_eq!(r.skills()[0].key.as_deref(), Some("__ce2_empty_slot__"));
    });
    // 9. Tail deletion
    run_case("09-tail-delete", &|s| s.delete_skill(3).unwrap(), &|r| {
        assert_eq!(r.skills().len(), 3)
    });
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

#[test]
fn aud_108_readonly_skills_does_not_block_other_section_recovery() {
    use sheet_core::{
        MemoryField, PersonalityKeywordRecord, ProfileField, SectionName, StatusField, StatusRank,
    };
    let tmp = TempDirGuard::new("aud108");

    let build_variant = |skills_json: &str,
                         skills_lis: &str,
                         pers_json: &str,
                         pers_lis: &str,
                         fmt: &str| {
        format!(
            concat!(
                "<!DOCTYPE html>\r\n<html lang=\"ja\"><body>\r\n",
                "<h1 id=\"name-value\">AUD108</h1>\r\n",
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
                "<ul id=\"personality-value\">{}</ul>\r\n",
                "<ul id=\"memories-value\">",
                "<li data-memory-id=\"m0\" data-memory-title=\"記憶0\" data-memory-summary=\"s0\" data-memory-location=\"l0\" data-memory-intent=\"i0\" data-memory-outcome=\"o0\" data-memory-tags=\"[&quot;t0&quot;]\">記憶0</li>",
                "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
                "</ul>\n",
                "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
                "{{\"formatVersion\":\"{}\",\"exportedAt\":\"2026-12-29T00:00:00Z\",\"data\":{{",
                "\"name\":\"AUD108\",",
                "\"profile\":{{\"basicSettings\":\"基本設定\",\"appearance\":\"外見\",\"personality\":\"性格\",\"speechStyle\":\"口調\",\"background\":\"背景\",\"talentsAndRole\":\"役割\",\"otherFeatures\":\"\"}},",
                "\"status\":{{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"}},",
                "\"icon\":{{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},",
                "\"skills\":{},",
                "\"personalities\":{},",
                "\"memories\":[{{\"id\":\"m0\",\"title\":\"記憶0\",\"summary\":\"s0\",\"location\":\"l0\",\"intent\":\"i0\",\"outcome\":\"o0\",\"tags\":[\"t0\"],\"isPlaceholder\":false}}]",
                "}}}}\r\n</script>\r\n</body></html>\r\n"
            ),
            skills_lis, pers_lis, fmt, skills_json, pers_json
        )
        .into_bytes()
    };

    let ok_skills_j = r#"[{"id":"sk1","name":"技","description":"説明","type":"","key":""}]"#;
    let ok_skills_l = r#"<li data-skill-id="sk1" data-skill-name="技" data-skill-type="" data-skill-description="説明">技</li><li>&nbsp;</li>"#;
    let ro_skills_j = r#"[{"id":"sk1","name":"壊れ","description":"不一致","type":"","key":""}]"#;
    let ro_skills_l = r#"<li>&nbsp;</li>"#;
    let ok_pers_j = r#"[{"id":1,"name":"慎重","type":"長所","karma":"+1"}]"#;
    let ok_pers_l =
        "<li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>";
    let ro_pers_j = r#"[{"id":1,"name":"不一致性格","type":"長所","karma":"+1"}]"#;
    let ro_pers_l =
        "<li>別名</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>";

    let fixtures = [
        (
            "skills-ro",
            build_variant(ro_skills_j, ro_skills_l, ok_pers_j, ok_pers_l, "1.0.0"),
            false,
            true,
            false,
        ),
        (
            "pers-ro",
            build_variant(ok_skills_j, ok_skills_l, ro_pers_j, ro_pers_l, "1.0.0"),
            true,
            false,
            false,
        ),
        (
            "both-ro",
            build_variant(ro_skills_j, ro_skills_l, ro_pers_j, ro_pers_l, "1.0.0"),
            false,
            false,
            false,
        ),
        (
            "whole-ro",
            build_variant(ok_skills_j, ok_skills_l, ok_pers_j, ok_pers_l, "9.9.9"),
            false,
            false,
            true,
        ),
        (
            "zero-skills",
            build_variant(
                "[]",
                "<li>&nbsp;</li><li>&nbsp;</li>",
                ok_pers_j,
                ok_pers_l,
                "1.0.0",
            ),
            true,
            true,
            false,
        ),
    ];

    for (label, bytes, skills_ok, pers_ok, whole_ro) in fixtures {
        let (path, sheet_s) = write_and_open(tmp.path(), &format!("{label}.html"), &bytes);
        let base_sheet = sheet_s.verified_baseline().sheet();
        assert_eq!(base_sheet.whole_sheet_read_only(), whole_ro, "{label}");
        assert_eq!(
            base_sheet.is_section_editable(SectionName::Skills),
            skills_ok,
            "{label}"
        );
        assert_eq!(
            base_sheet.is_section_editable(SectionName::Personalities),
            pers_ok,
            "{label}"
        );

        if whole_ro {
            let mut s = Session::open_file(&path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            assert!(s.edit_name("不可").is_err(), "{label}");
            let base_sha = s.verified_baseline().sha256().to_hex();
            let tampered = format!(
                "SSSE-DRAFT-2\nbaseline_sha256={base_sha}\nname=\"改ざん\"\nskills.count=1\n\
                 skill.0.id=\"sk1\"\nskill.0.kind=Original\nskill.0.name=\"技\"\nskill.0.description=\"説明\"\nskill.0.repaired=false\n\
                 personalities.count=1\npersonality.0.id=1\npersonality.0.name=\"慎重\"\npersonality.0.keyword_type=\"長所\"\npersonality.0.karma=\"+1\"\n\
                 memories.count=1\nmemory.0.placeholder=false\nmemory.0.id=\"m0\"\nmemory.0.title=\"記憶0\"\nmemory.0.summary=\"s0\"\n\
                 memory.0.location=\"l0\"\nmemory.0.intent=\"i0\"\nmemory.0.outcome=\"o0\"\nmemory.0.tags.count=1\nmemory.0.tag.0=\"t0\""
            );
            assert!(
                s.apply_recovery_payload(&tampered).is_err(),
                "{label} whole-ro must reject tampered name"
            );
            continue;
        }

        // Individual edits for all 6 editable sections -> recover into fresh Session!
        type SessionEdit = (&'static str, Box<dyn Fn(&mut Session)>);
        let mut edits: Vec<SessionEdit> = vec![
            ("name", Box::new(|s| s.edit_name("新名前").unwrap())),
            (
                "name_reading",
                Box::new(|s| s.edit_name_reading("しんよみ").unwrap()),
            ),
            (
                "profile",
                Box::new(|s| {
                    s.edit_profile_field(ProfileField::BasicSettings, "新基本")
                        .unwrap()
                }),
            ),
            (
                "status",
                Box::new(|s| {
                    s.edit_status_rank(StatusField::Strength, StatusRank::S)
                        .unwrap()
                }),
            ),
            (
                "memories",
                Box::new(|s| {
                    s.edit_memory_field(0, MemoryField::Title, "新記憶")
                        .unwrap()
                }),
            ),
        ];
        if pers_ok {
            edits.push((
                "personalities",
                Box::new(|s| {
                    s.set_personalities(vec![PersonalityKeywordRecord {
                        id: 2,
                        name: "勇敢".to_owned(),
                        keyword_type: "力".to_owned(),
                        karma: "美徳".to_owned(),
                    }])
                    .unwrap()
                }),
            ));
        }

        for (ename, edit_fn) in edits {
            let rec_dir = tmp.path().join(format!("rec-{label}-{ename}"));
            let mut s = Session::open_file(&path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            edit_fn(&mut s);
            let mut store = RecoveryStore::open(&rec_dir).unwrap();
            let cp = s.save_recovery_checkpoint(&mut store).unwrap();

            let mut r = Session::open_file(&path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            r.apply_recovered_checkpoint(&cp)
                .unwrap_or_else(|e| panic!("AUD-108 [{label}/{ename}] recovery failed: {e}"));
            assert_eq!(
                r.render_draft_bytes().unwrap(),
                s.render_draft_bytes().unwrap(),
                "{label}/{ename}"
            );
            // Verify original skills section bytes remained completely untouched.
            assert_eq!(r.skills(), s.skills(), "{label}/{ename}");
        }

        // Tampered recovery attempting to modify read-only skills MUST still fail!
        if !skills_ok {
            let mut r = Session::open_file(&path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            let tampered = r
                .export_recovery_payload()
                .replace("skill.0.name=\"壊れ\"", "skill.0.name=\"改ざん\"")
                .replace("skill.0.op=unchanged", "skill.0.op=edit_original");
            assert!(
                r.apply_recovery_payload(&tampered).is_err(),
                "AUD-108 [{label}]: tampered read-only skills must still be rejected"
            );
        }
    }
}

#[test]
fn aud_109_pending_confirm_composite_recovery_and_saved_default_protection() {
    let tmp = TempDirGuard::new("aud109");
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let def3 = sample_default("3");

    let run_recover_eq = |label: &str, path: &Path, edit: &dyn Fn(&mut Session)| {
        let rec_dir = tmp.path().join(format!("rec-{label}"));
        let mut s = Session::open_file(path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        edit(&mut s);
        let expected_bytes = s.render_draft_bytes().unwrap();
        let expected_skills = s.skills().to_vec();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();

        let mut r = Session::open_file(path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp)
            .unwrap_or_else(|e| panic!("AUD-109 [{label}] recovery failed: {e}"));
        assert_eq!(
            r.skills(),
            expected_skills.as_slice(),
            "AUD-109 [{label}] skills"
        );
        assert_eq!(
            r.render_draft_bytes().unwrap(),
            expected_bytes,
            "AUD-109 [{label}] bytes"
        );
    };

    let (orig_path, _) = write_and_open(tmp.path(), "rich.html", &default_rich_sheet());

    // Problem A: pending -> edit to Original -> confirm -> recovery across ALL 7 origins!
    run_recover_eq("A1-origin-Original", &orig_path, &|s| {
        s.select_pending_default_skill(0, def2.clone()).unwrap();
        s.edit_pending_default_skill(0, "確定Orig1", "d").unwrap();
        s.confirm_pending_default_skill(0).unwrap();
    });
    run_recover_eq("A2-origin-NeedsIdRepair", &orig_path, &|s| {
        s.select_pending_default_skill(2, def2.clone()).unwrap();
        s.edit_pending_default_skill(2, "確定Repair", "d").unwrap();
        s.confirm_pending_default_skill(2).unwrap();
    });
    run_recover_eq("A3-origin-Default-via-other-catalog", &orig_path, &|s| {
        s.select_pending_default_skill(1, def2.clone()).unwrap();
        s.edit_pending_default_skill(1, "確定Default", "d").unwrap();
        s.confirm_pending_default_skill(1).unwrap();
    });
    run_recover_eq("A4-origin-EmptySlot", &orig_path, &|s| {
        s.select_pending_default_skill(3, def2.clone()).unwrap();
        s.edit_pending_default_skill(3, "確定Empty", "d").unwrap();
        s.confirm_pending_default_skill(3).unwrap();
    });
    run_recover_eq("A5-origin-VacantSlot", &orig_path, &|s| {
        s.select_pending_default_skill(4, def2.clone()).unwrap();
        s.edit_pending_default_skill(4, "確定Vacant", "d").unwrap();
        s.confirm_pending_default_skill(4).unwrap();
    });
    run_recover_eq("A6-origin-AddedUnsavedOriginal", &orig_path, &|s| {
        s.add_vacant_original_skill(4, "先行追加", "pre").unwrap();
        s.select_pending_default_skill(4, def2.clone()).unwrap();
        s.edit_pending_default_skill(4, "確定Added", "d").unwrap();
        s.confirm_pending_default_skill(4).unwrap();
    });
    run_recover_eq("A7-origin-MiddleDeletedEmpty", &orig_path, &|s| {
        s.delete_skill(0).unwrap();
        s.select_pending_default_skill(0, def2.clone()).unwrap();
        s.edit_pending_default_skill(0, "確定MidDel", "d").unwrap();
        s.confirm_pending_default_skill(0).unwrap();
    });

    // Problem B: ALL 8 composite sequences -> recovery!
    run_recover_eq("B1-middel-then-editempty", &orig_path, &|s| {
        s.delete_skill(0).unwrap();
        s.edit_empty_skill(0, "削除後作成", "説明").unwrap();
    });
    run_recover_eq("B2-middel-then-delete-all-tail", &orig_path, &|s| {
        s.delete_skill(0).unwrap();
        s.delete_skill(3).unwrap();
        s.delete_skill(2).unwrap();
        s.delete_skill(1).unwrap();
    });
    run_recover_eq("B3-vacantadd-then-middel", &orig_path, &|s| {
        s.add_vacant_original_skill(4, "追加1", "d1").unwrap();
        s.add_vacant_original_skill(5, "追加2", "d2").unwrap();
        s.delete_skill(4).unwrap();
    });
    run_recover_eq("B4-pending-modify-confirm-reedit", &orig_path, &|s| {
        s.select_pending_default_skill(0, def2.clone()).unwrap();
        s.edit_pending_default_skill(0, "途中名", "途中").unwrap();
        s.confirm_pending_default_skill(0).unwrap();
        s.edit_original_skill(0, "再編集名", "再編集", false)
            .unwrap();
    });
    run_recover_eq(
        "B5-multi-pending-cancel-one-preserves-others",
        &orig_path,
        &|s| {
            s.edit_name("保持名前").unwrap();
            s.select_pending_default_skill(0, def2.clone()).unwrap();
            s.select_pending_default_skill(3, def3.clone()).unwrap();
            s.cancel_pending_default_skill(0).unwrap();
            assert_eq!(s.name_value(), Some("保持名前"));
            assert!(!s.has_pending_default_skills() || s.pending_default_skill(3) == Some(&def3));
        },
    );
    run_recover_eq("B6-pending-reorder-cancel", &orig_path, &|s| {
        s.select_pending_default_skill(0, def2.clone()).unwrap();
        s.reorder_skills(vec![1, 0, 2, 3]).unwrap();
        s.cancel_pending_default_skill(1).unwrap();
    });
    run_recover_eq("B7-add-repair-add", &orig_path, &|s| {
        s.add_vacant_original_skill(4, "追加A", "da").unwrap();
        s.edit_original_skill(2, "修復済み", "dr", true).unwrap();
        s.add_vacant_original_skill(5, "追加B", "db").unwrap();
    });
    run_recover_eq("B8-repair-add-reorder", &orig_path, &|s| {
        s.edit_original_skill(2, "修復済み", "dr", true).unwrap();
        s.add_vacant_original_skill(4, "追加A", "da").unwrap();
        s.reorder_skills(vec![4, 2, 0, 3, 1]).unwrap();
    });

    // Problem C: Same catalog item re-selected as pending on persisted protected Default MUST be no-op!
    {
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let gen_before = s.generation();
        s.select_pending_default_skill(1, def1.clone()).unwrap();
        assert_eq!(
            s.pending_default_skill(1),
            None,
            "AUD-109 Problem C: selecting the exact same persisted Default must not bypass 2-step protection"
        );
        assert_eq!(s.generation(), gen_before);
        assert!(
            s.edit_pending_default_skill(1, "回避オリジナル", "d")
                .is_err()
        );
        assert_eq!(s.skills()[1].kind, SkillKind::Default);
    }
}

#[test]
fn aud_110_post_save_undo_redo_recovery_roundtrip_and_meta_sync() {
    let tmp = TempDirGuard::new("aud110");
    let def1 = sample_default("1");
    let def2 = sample_default("2");
    let (orig_path, _) = write_and_open(tmp.path(), "base.html", &default_rich_sheet());

    let verify_post_save_recover =
        |label: &str, edit_before: &dyn Fn(&mut Session), post_save: &dyn Fn(&mut Session)| {
            let save_path = tmp.path().join(format!("saved-{label}.html"));
            let rec_dir = tmp.path().join(format!("rec-{label}"));
            let mut s =
                Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            edit_before(&mut s);
            s.save_as(&save_path, &SaveDestination::New, &WindowsSaveOps)
                .unwrap();
            post_save(&mut s);
            let expected_bytes = s.render_draft_bytes().unwrap();
            let expected_skills = s.skills().to_vec();

            let mut store = RecoveryStore::open(&rec_dir).unwrap();
            let cp = s.save_recovery_checkpoint(&mut store).unwrap();

            let mut r =
                Session::open_file(&save_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            r.apply_recovered_checkpoint(&cp)
                .unwrap_or_else(|e| panic!("AUD-110 [{label}] post-save recovery failed: {e}"));
            assert_eq!(
                r.skills(),
                expected_skills.as_slice(),
                "AUD-110 [{label}] skills"
            );
            assert_eq!(
                r.render_draft_bytes().unwrap(),
                expected_bytes,
                "AUD-110 [{label}] bytes"
            );
        };

    // 1. add -> save -> undo -> recovery
    verify_post_save_recover(
        "01-add-save-undo",
        &|s| s.add_vacant_original_skill(4, "追加1", "d1").unwrap(),
        &|s| assert!(s.undo().unwrap()),
    );
    // 2. tail delete -> save -> undo -> recovery
    verify_post_save_recover(
        "02-taildel-save-undo",
        &|s| s.delete_skill(3).unwrap(),
        &|s| assert!(s.undo().unwrap()),
    );
    // 3. middle delete -> save -> undo -> recovery
    verify_post_save_recover(
        "03-middel-save-undo",
        &|s| s.delete_skill(0).unwrap(),
        &|s| assert!(s.undo().unwrap()),
    );
    // 4. reorder -> save -> undo -> recovery
    verify_post_save_recover(
        "04-reorder-save-undo",
        &|s| s.reorder_skills(vec![3, 2, 1, 0]).unwrap(),
        &|s| assert!(s.undo().unwrap()),
    );
    // 5. protected replace -> save -> undo -> recovery
    verify_post_save_recover(
        "05-replace-save-undo",
        &|s| {
            s.replace_default_skill_with_original(1, "置換", "dr", true, true)
                .unwrap()
        },
        &|s| assert!(s.undo().unwrap()),
    );
    // 6. default apply -> save -> undo -> recovery
    verify_post_save_recover(
        "06-default-save-undo",
        &|s| s.apply_default_skill(0, def2.clone()).unwrap(),
        &|s| assert!(s.undo().unwrap()),
    );
    // 7. multi add -> save -> multi undo -> recovery
    verify_post_save_recover(
        "07-multiadd-save-multiundo",
        &|s| {
            s.add_vacant_original_skill(4, "追加1", "d1").unwrap();
            s.add_vacant_original_skill(5, "追加2", "d2").unwrap();
        },
        &|s| {
            assert!(s.undo().unwrap());
            assert!(s.undo().unwrap());
        },
    );
    // 8. undo -> redo -> recovery
    verify_post_save_recover(
        "08-save-undo-redo",
        &|s| s.add_vacant_original_skill(4, "追加1", "d1").unwrap(),
        &|s| {
            assert!(s.undo().unwrap());
            assert!(s.redo().unwrap());
        },
    );
    // 9. save -> undo -> new edit -> recovery
    verify_post_save_recover(
        "09-save-undo-newedit",
        &|s| s.add_vacant_original_skill(4, "追加1", "d1").unwrap(),
        &|s| {
            assert!(s.undo().unwrap());
            s.add_vacant_default_skill(4, def2.clone()).unwrap();
        },
    );
    // 10. multi save (A->B->C) -> undo -> recovery
    {
        let save_b = tmp.path().join("saved-10-b.html");
        let save_c = tmp.path().join("saved-10-c.html");
        let rec_dir = tmp.path().join("rec-10-multi-save");
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        s.add_vacant_original_skill(4, "B追加", "b").unwrap();
        s.save_as(&save_b, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        s.add_vacant_default_skill(5, def2.clone()).unwrap();
        s.save_as(&save_c, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        assert!(s.undo().unwrap());
        let expected_bytes = s.render_draft_bytes().unwrap();
        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r = Session::open_file(&save_c, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.render_draft_bytes().unwrap(), expected_bytes);
        let _ = def1;
    }

    // Duplicate name/desc AND duplicate IDs differing only in unknown JSON keys / HTML attrs must not swap!
    {
        let dup_json = concat!(
            "[",
            r#"{"id":"dupX","name":"同名","description":"同説明","type":"","key":"","tag":"ALPHA"},"#,
            r#"{"id":"dupX","name":"同名","description":"同説明","type":"","key":"","tag":"BETA"},"#,
            r#"{"id":"other1","name":"別スキル","description":"別説明","type":"","key":""}"#,
            "]"
        );
        let dup_lis = concat!(
            r#"<li data-tag="ALPHA" data-skill-id="dupX" data-skill-name="同名" data-skill-type="" data-skill-description="同説明">同名</li>"#,
            r#"<li data-tag="BETA" data-skill-id="dupX" data-skill-name="同名" data-skill-type="" data-skill-description="同説明">同名</li>"#,
            r#"<li data-skill-id="other1" data-skill-name="別スキル" data-skill-type="" data-skill-description="別説明">別スキル</li>"#,
            "<li></li>",
            "<li> </li>"
        );
        let dup_bytes = synthetic_g3a_sheet(dup_json, dup_lis);
        let (dup_orig, mut s) = write_and_open(tmp.path(), "dup.html", &dup_bytes);
        let dup_saved = tmp.path().join("dup-saved.html");
        let dup_rec_dir = tmp.path().join("rec-dup-id-unknown");
        s.edit_original_skill(2, "別スキル改", "別説明", false)
            .unwrap();
        s.save_as(&dup_saved, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        assert!(s.undo().unwrap());
        let expected_bytes = s.render_draft_bytes().unwrap();
        let out = String::from_utf8(expected_bytes.clone()).unwrap();
        let alpha_json = out.find(r#""tag":"ALPHA""#).expect("ALPHA JSON present");
        let beta_json = out.find(r#""tag":"BETA""#).expect("BETA JSON present");
        let alpha_li = out.find(r#"data-tag="ALPHA""#).expect("ALPHA li present");
        let beta_li = out.find(r#"data-tag="BETA""#).expect("BETA li present");
        assert!(
            alpha_json < beta_json,
            "duplicate-ID JSON unknown keys must not swap"
        );
        assert!(
            alpha_li < beta_li,
            "duplicate-ID HTML unknown attrs must not swap"
        );

        let mut store = RecoveryStore::open(&dup_rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r =
            Session::open_file(&dup_saved, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.render_draft_bytes().unwrap(), expected_bytes);
        let _ = dup_orig;
    }

    // AUD-72: rejected post-save Undo leaves Draft, stacks, generation, and recovery_retained untouched!
    {
        let (_, mut rs) = write_and_open(tmp.path(), "aud72-check.html", &default_rich_sheet());
        rs.edit_original_skill(2, "修復後", "d", true).unwrap();
        let saved = tmp.path().join("aud72-saved.html");
        rs.save_as(&saved, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        let draft_before = rs.draft().clone();
        let gen_before = rs.generation();
        let rec_before = rs.recovery_retained();
        assert!(rs.undo().is_err());
        assert_eq!(rs.draft(), &draft_before);
        assert_eq!(rs.generation(), gen_before);
        assert_eq!(rs.recovery_retained(), rec_before);
        assert!(!rs.redo().unwrap());
    }
}

fn permute_4(items: &mut [usize; 4], start: usize, out: &mut Vec<Vec<usize>>) {
    if start == 4 {
        out.push(items.to_vec());
        return;
    }
    for i in start..4 {
        items.swap(start, i);
        permute_4(items, start + 1, out);
        items.swap(start, i);
    }
}

#[test]
fn aud_113_post_save_undo_reorder_all_24_permutations_and_repair_guard() {
    let tmp = TempDirGuard::new("aud113");
    let (orig_path, _) = write_and_open(tmp.path(), "rich.html", &default_rich_sheet());

    // Exact reproducer: reorder([2, 1, 0, 3]) -> save_as -> undo -> recovery -> redo.
    {
        let save_path = tmp.path().join("saved-repro.html");
        let rec_dir = tmp.path().join("rec-repro");
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let orig_bytes = s.render_draft_bytes().unwrap();
        let orig_skills = s.skills().to_vec();

        s.reorder_skills(vec![2, 1, 0, 3]).unwrap();
        let saved_skills_expected = s.skills().to_vec();
        s.save_as(&save_path, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        let saved_bytes = std::fs::read(&save_path).unwrap();

        let undone = s
            .undo()
            .unwrap_or_else(|e| panic!("AUD-113 reproducer undo failed: {e}"));
        assert!(undone, "AUD-113 reproducer undo must report true");
        assert!(s.dirty(), "AUD-113 undo after reorder save must be dirty");
        assert_eq!(s.skills(), orig_skills.as_slice());
        assert_eq!(s.render_draft_bytes().unwrap(), orig_bytes);

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r =
            Session::open_file(&save_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(r.skills(), orig_skills.as_slice());
        assert_eq!(r.render_draft_bytes().unwrap(), orig_bytes);

        assert!(s.redo().unwrap());
        assert!(!s.dirty());
        assert_eq!(s.skills(), saved_skills_expected.as_slice());
        assert_eq!(s.render_draft_bytes().unwrap(), saved_bytes);
    }

    // Table-driven check across ALL 24 permutations of [0, 1, 2, 3].
    let mut all_perms = Vec::new();
    permute_4(&mut [0, 1, 2, 3], 0, &mut all_perms);
    assert_eq!(all_perms.len(), 24);
    for (pi, perm) in all_perms.into_iter().enumerate() {
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let orig_bytes = s.render_draft_bytes().unwrap();
        let orig_skills = s.skills().to_vec();
        let gen0 = s.generation();

        s.reorder_skills(perm.clone()).unwrap();
        if perm == [0, 1, 2, 3] {
            assert!(!s.dirty(), "identity perm must remain clean");
            assert_eq!(s.generation(), gen0, "identity perm must not bump gen");
            assert!(!s.undo().unwrap(), "identity perm must be no-op");
            continue;
        }

        let expected_saved_skills = s.skills().to_vec();
        let save_path = tmp.path().join(format!("saved-perm-{pi}.html"));
        let rec_dir = tmp.path().join(format!("rec-perm-{pi}"));
        s.save_as(&save_path, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();
        let saved_bytes = std::fs::read(&save_path).unwrap();

        let undone = s
            .undo()
            .unwrap_or_else(|e| panic!("AUD-113 perm {perm:?} undo failed: {e}"));
        assert!(undone, "AUD-113 perm {perm:?} undo returned false");
        assert_eq!(
            s.skills(),
            orig_skills.as_slice(),
            "AUD-113 perm {perm:?} skills"
        );
        assert_eq!(
            s.render_draft_bytes().unwrap(),
            orig_bytes,
            "AUD-113 perm {perm:?} bytes"
        );

        let mut store = RecoveryStore::open(&rec_dir).unwrap();
        let cp = s.save_recovery_checkpoint(&mut store).unwrap();
        let mut r =
            Session::open_file(&save_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        r.apply_recovered_checkpoint(&cp).unwrap();
        assert_eq!(
            r.render_draft_bytes().unwrap(),
            orig_bytes,
            "AUD-113 perm {perm:?} recovery bytes"
        );

        assert!(
            s.redo().unwrap(),
            "AUD-113 perm {perm:?} redo returned false"
        );
        assert_eq!(
            s.skills(),
            expected_saved_skills.as_slice(),
            "AUD-113 perm {perm:?} redo skills"
        );
        assert_eq!(
            s.render_draft_bytes().unwrap(),
            saved_bytes,
            "AUD-113 perm {perm:?} redo bytes"
        );
    }

    // Negative test 1 (AUD-72/73): repair(2) -> reorder([2, 1, 0, 3]) -> save_as
    //   1st undo (reorder only) MUST succeed; 2nd undo (saved ID repair) MUST fail with invariance!
    {
        let save_path = tmp.path().join("saved-repair-then-reorder.html");
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        s.edit_original_skill(2, "修復済み", "dr", true).unwrap();
        let after_repair_bytes = s.render_draft_bytes().unwrap();
        s.reorder_skills(vec![2, 1, 0, 3]).unwrap();
        let after_reorder_bytes = s.render_draft_bytes().unwrap();
        s.save_as(&save_path, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();

        assert!(
            s.undo().unwrap(),
            "undoing reorder after repair should succeed"
        );
        assert_eq!(s.render_draft_bytes().unwrap(), after_repair_bytes);

        let draft_before = s.draft().clone();
        let gen_before = s.generation();
        let rec_before = s.recovery_retained();
        assert!(
            s.undo().is_err(),
            "AUD-72/AUD-113: reverting saved ID repair after reorder undo must be rejected"
        );
        assert_eq!(s.draft(), &draft_before);
        assert_eq!(s.generation(), gen_before);
        assert_eq!(s.recovery_retained(), rec_before);

        assert!(
            s.redo().unwrap(),
            "redo back to saved reorder must still work"
        );
        assert_eq!(s.render_draft_bytes().unwrap(), after_reorder_bytes);
    }

    // Negative test 2 (AUD-72/73): reorder([2, 1, 0, 3]) -> repair(0) -> save_as
    //   undo (attempts to revert saved ID repair) MUST fail with full state invariance!
    {
        let save_path = tmp.path().join("saved-reorder-then-repair.html");
        let mut s =
            Session::open_file(&orig_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        s.reorder_skills(vec![2, 1, 0, 3]).unwrap();
        s.edit_original_skill(0, "並替後修復", "dr2", true).unwrap();
        s.save_as(&save_path, &SaveDestination::New, &WindowsSaveOps)
            .unwrap();

        let draft_before = s.draft().clone();
        let gen_before = s.generation();
        let rec_before = s.recovery_retained();
        assert!(
            s.undo().is_err(),
            "AUD-72/AUD-113: reverting saved ID repair after reorder must be rejected"
        );
        assert_eq!(s.draft(), &draft_before);
        assert_eq!(s.generation(), gen_before);
        assert_eq!(s.recovery_retained(), rec_before);
        assert!(!s.redo().unwrap());
    }
}

#[test]
fn aud_114_post_save_undo_duplicate_semantic_reorder_preserves_unknown_fields() {
    let tmp = TempDirGuard::new("aud114");
    let dup_json = concat!(
        "[",
        r#"{"id":"dupX","name":"同名","description":"同説明","type":"","key":"","tag":"ALPHA"},"#,
        r#"{"id":"dupX","name":"同名","description":"同説明","type":"","key":"","tag":"BETA"},"#,
        r#"{"id":"other1","name":"別スキル","description":"別説明","type":"","key":""}"#,
        "]"
    );
    let dup_lis = concat!(
        r#"<li data-tag="ALPHA" data-skill-id="dupX" data-skill-name="同名" data-skill-type="" data-skill-description="同説明">同名</li>"#,
        r#"<li data-tag="BETA" data-skill-id="dupX" data-skill-name="同名" data-skill-type="" data-skill-description="同説明">同名</li>"#,
        r#"<li data-skill-id="other1" data-skill-name="別スキル" data-skill-type="" data-skill-description="別説明">別スキル</li>"#,
        "<li></li>",
        "<li> </li>"
    );
    let assert_tag_order = |bytes: &[u8], first: &str, second: &str, label: &str| {
        let s = std::str::from_utf8(bytes).unwrap();
        let j1 = s.find(&format!(r#""tag":"{first}""#)).unwrap();
        let j2 = s.find(&format!(r#""tag":"{second}""#)).unwrap();
        let h1 = s.find(&format!(r#"data-tag="{first}""#)).unwrap();
        let h2 = s.find(&format!(r#"data-tag="{second}""#)).unwrap();
        assert!(
            j1 < j2,
            "AUD-114 [{label}] JSON tag order expected {first}->{second}"
        );
        assert!(
            h1 < h2,
            "AUD-114 [{label}] HTML data-tag order expected {first}->{second}"
        );
    };

    let dup_bytes = synthetic_g3a_sheet(dup_json, dup_lis);
    let (_, mut s) = write_and_open(tmp.path(), "dup.html", &dup_bytes);
    let orig_bytes = s.render_draft_bytes().unwrap();
    assert_tag_order(&orig_bytes, "ALPHA", "BETA", "original");

    let saved_b = tmp.path().join("dup-saved-b.html");
    let rec_b = tmp.path().join("rec-b");
    s.reorder_skills(vec![1, 0, 2]).unwrap();
    s.save_as(&saved_b, &SaveDestination::New, &WindowsSaveOps)
        .unwrap();
    let saved_b_bytes = std::fs::read(&saved_b).unwrap();
    assert_tag_order(&saved_b_bytes, "BETA", "ALPHA", "saved-b");

    // Undo after save MUST restore ALPHA->BETA (NOT a silent no-op!).
    assert!(s.undo().unwrap());
    assert!(s.dirty(), "AUD-114 undo must mark session dirty");
    let after_undo_bytes = s.render_draft_bytes().unwrap();
    assert_tag_order(&after_undo_bytes, "ALPHA", "BETA", "after-undo");
    assert_eq!(
        after_undo_bytes, orig_bytes,
        "AUD-114 undo must match pre-reorder bytes"
    );

    // Recovery checkpoint round-trip against saved_b must also preserve ALPHA->BETA.
    let mut store_b = RecoveryStore::open(&rec_b).unwrap();
    let cp_b = s.save_recovery_checkpoint(&mut store_b).unwrap();
    let mut r_b = Session::open_file(&saved_b, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    r_b.apply_recovered_checkpoint(&cp_b).unwrap();
    let rec_b_bytes = r_b.render_draft_bytes().unwrap();
    assert_tag_order(&rec_b_bytes, "ALPHA", "BETA", "recovered-b");
    assert_eq!(rec_b_bytes, orig_bytes);

    // Redo must restore BETA->ALPHA.
    assert!(s.redo().unwrap());
    assert!(!s.dirty());
    let after_redo_bytes = s.render_draft_bytes().unwrap();
    assert_tag_order(&after_redo_bytes, "BETA", "ALPHA", "after-redo");
    assert_eq!(after_redo_bytes, saved_b_bytes);

    // Multi-save + multi-Undo/Redo + recovery: edit other1 -> save_c -> undo x2 -> recover -> redo x2.
    let saved_c = tmp.path().join("dup-saved-c.html");
    let rec_c = tmp.path().join("rec-c");
    s.edit_original_skill(2, "別スキル改", "別説明", false)
        .unwrap();
    s.save_as(&saved_c, &SaveDestination::New, &WindowsSaveOps)
        .unwrap();
    let saved_c_bytes = std::fs::read(&saved_c).unwrap();
    assert_tag_order(&saved_c_bytes, "BETA", "ALPHA", "saved-c");

    assert!(s.undo().unwrap());
    assert_eq!(s.render_draft_bytes().unwrap(), saved_b_bytes);
    assert!(s.undo().unwrap());
    assert_eq!(s.render_draft_bytes().unwrap(), orig_bytes);

    let mut store_c = RecoveryStore::open(&rec_c).unwrap();
    let cp_c = s.save_recovery_checkpoint(&mut store_c).unwrap();
    let mut r_c = Session::open_file(&saved_c, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    r_c.apply_recovered_checkpoint(&cp_c).unwrap();
    assert_eq!(r_c.render_draft_bytes().unwrap(), orig_bytes);

    assert!(s.redo().unwrap());
    assert_eq!(s.render_draft_bytes().unwrap(), saved_b_bytes);
    assert!(s.redo().unwrap());
    assert_eq!(s.render_draft_bytes().unwrap(), saved_c_bytes);
}

fn serde_json_like_str(s: &str) -> String {
    String::from_utf8(sheet_core::encode_script_safe_json_string(s)).unwrap()
}
