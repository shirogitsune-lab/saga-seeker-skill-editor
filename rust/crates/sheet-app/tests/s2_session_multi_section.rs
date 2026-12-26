// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R3-S2 multi-section Session tests: continuous save A -> B -> C on real NTFS,
//! multi-section Undo/Redo, and AUD-63 stale-save dirty tracking on non-profile sections (S2-13).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sheet_app::{
    ProcessSaveGate, SaveDestination, SaveOutcome, Session, Sha256Digest, WindowsSaveOps,
    execute_save,
};
use sheet_core::{
    MemoryField, PersonalityKeywordRecord, ProfileField, StatusField, StatusRank,
    load_character_sheet,
};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "saga-seeker-{prefix}-{}-{nanos}",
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

fn synthetic_multi_section_html() -> Vec<u8> {
    concat!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n",
        "<h1 id=\"name-value\">原本A名前</h1>\r\n",
        "<img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n",
        "<section id=\"detail\">\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Basic Settings\">基本A</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧</div>\r\n",
        "  <div class=\"tab-content\" data-tab-key=\"Background\">旅人</div>\n",
        "  <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">探索</div>\r\n",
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
        "<ul id=\"skills-value\">",
        "<li data-skill-id=\"sk1\" data-skill-name=\"剣技\" data-skill-type=\"\" data-skill-description=\"基本斬撃\">剣技</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\">",
        "<li data-memory-id=\"m0\" data-memory-title=\"記憶0\" data-memory-summary=\"s0\" data-memory-location=\"l0\" data-memory-intent=\"i0\" data-memory-outcome=\"o0\" data-memory-tags=\"[&quot;t0&quot;]\">記憶0</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-26T00:00:00Z\",\"data\":{",
        "\"name\":\"原本A名前\",",
        "\"profile\":{\"basicSettings\":\"基本A\",\"appearance\":\"黒髪\",\"personality\":\"冷静\",\"speechStyle\":\"丁寧\",\"background\":\"旅人\",\"talentsAndRole\":\"探索\",\"otherFeatures\":\"\"},",
        "\"status\":{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"},",
        "\"icon\":{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"},",
        "\"skills\":[{\"id\":\"sk1\",\"name\":\"剣技\",\"type\":\"\",\"key\":\"\",\"description\":\"基本斬撃\"}],",
        "\"personalities\":[{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}],",
        "\"memories\":[{\"id\":\"m0\",\"title\":\"記憶0\",\"summary\":\"s0\",\"location\":\"l0\",\"intent\":\"i0\",\"outcome\":\"o0\",\"tags\":[\"t0\"],\"isPlaceholder\":false}]",
        "}}\r\n</script>\r\n</body>\n</html>\r\n"
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn s2_13_multi_section_session_undo_redo_dirty_and_stale_save() {
    let dir = TempDirGuard::new("s2-13");
    let path_a = dir.path().join("orig_a.html");
    let path_b = dir.path().join("save_b.html");
    let path_c = dir.path().join("save_c.html");
    let path_stale = dir.path().join("save_stale.html");

    let raw_a = synthetic_multi_section_html();
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).expect("write A");

    let ops = WindowsSaveOps;
    let gate = ProcessSaveGate::new();
    let mut session = Session::open_file(&path_a, gate, &ops).expect("open A");
    assert!(!session.dirty());

    // 1. Continuous save A -> edit profile -> save B -> edit name -> save C on real NTFS.
    session
        .edit_profile_field(ProfileField::Appearance, "銀髪B")
        .expect("edit profile");
    assert!(session.dirty());
    let out_b = session
        .save_as(&path_b, &SaveDestination::New, &ops)
        .expect("save B");
    assert!(matches!(
        out_b,
        SaveOutcome::Saved {
            post_publish_edit_pending: false,
            ..
        }
    ));
    assert!(!session.dirty());
    let sha_b = Sha256Digest::of(&fs::read(&path_b).expect("read B"));

    session.edit_name("名前C").expect("edit name");
    assert!(session.dirty());
    let out_c = session
        .save_as(&path_c, &SaveDestination::New, &ops)
        .expect("save C");
    assert!(matches!(
        out_c,
        SaveOutcome::Saved {
            post_publish_edit_pending: false,
            ..
        }
    ));
    assert!(!session.dirty());

    // Verify A and B unchanged; C has BOTH B's profile and C's name!
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    assert_eq!(Sha256Digest::of(&fs::read(&path_b).unwrap()), sha_b);
    let sheet_c = load_character_sheet(fs::read(&path_c).unwrap()).expect("reload C");
    assert_eq!(sheet_c.name_value(), Some("名前C"));
    assert_eq!(
        sheet_c.profile_value(ProfileField::Appearance),
        Some("銀髪B")
    );

    // 2. Multi-section Undo/Redo across status, personalities, skills, and memories.
    session
        .edit_status_rank(StatusField::Strength, StatusRank::S)
        .expect("edit status");
    session
        .set_personalities(vec![
            PersonalityKeywordRecord {
                id: 1,
                name: "慎重".to_owned(),
                keyword_type: "長所".to_owned(),
                karma: "+1".to_owned(),
            },
            PersonalityKeywordRecord {
                id: 2,
                name: "勇敢".to_owned(),
                keyword_type: "長所".to_owned(),
                karma: "+1".to_owned(),
            },
        ])
        .expect("edit personalities");
    session
        .edit_original_skill(0, "連撃", "二連斬り", false)
        .expect("edit skill");
    session
        .edit_memory_field(0, MemoryField::Title, "新しい記憶")
        .expect("edit memory");
    assert!(session.dirty());
    assert_eq!(
        session.status_rank(StatusField::Strength),
        Some(StatusRank::S)
    );
    assert_eq!(session.personalities().len(), 2);
    assert_eq!(session.memories()[0].title, "新しい記憶");

    // Undo all 4 edits -> returns cleanly to VerifiedBaseline C (`dirty() == false`).
    for _ in 0..4 {
        assert!(session.undo().expect("undo"));
    }
    assert!(!session.dirty());
    assert_eq!(
        session.status_rank(StatusField::Strength),
        Some(StatusRank::D)
    );
    assert_eq!(session.personalities().len(), 1);
    assert_eq!(session.memories()[0].title, "記憶0");

    // Redo back 1 edit (status -> S) and verify AUD-63 stale save + Undo on non-profile section!
    assert!(session.redo().expect("redo status"));
    assert_eq!(
        session.status_rank(StatusField::Strength),
        Some(StatusRank::S)
    );

    let req = session
        .begin_save(&path_stale, SaveDestination::New)
        .expect("begin stale save");
    let pinned_gen = req.saved_generation();
    let res = execute_save(req, |_| pinned_gen, &ops);
    assert!(res.is_ok());

    // Undo BEFORE applying save result -> live state returns to D (old VerifiedBaseline),
    // while disk has S!
    assert!(session.undo().expect("undo before apply"));
    assert_eq!(
        session.status_rank(StatusField::Strength),
        Some(StatusRank::D)
    );

    let stale_outcome = session.apply_save_result(res).expect("apply stale result");
    assert!(matches!(
        stale_outcome,
        SaveOutcome::Saved {
            post_publish_edit_pending: true,
            ..
        }
    ));
    // AUD-63 generalized: live (D) != published (S), so dirty() and recovery_retained() MUST stay true!
    assert!(session.dirty());
    assert!(session.recovery_retained());
}
