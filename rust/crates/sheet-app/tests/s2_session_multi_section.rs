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

fn synthetic_aud69_html() -> Vec<u8> {
    // 8 memories (0..5 HTML-linked, 6..7 JSON-only) + 2 original skills + 1 default skill + unknown attrs/keys
    let mut mem_json = Vec::new();
    let mut mem_html = Vec::new();
    mem_json.push(
        r#"{"id":"m0","title":"記憶A","summary":"s0","location":"l0","intent":"i0","outcome":"o0","tags":["t0a","t0b"],"isPlaceholder":false,"customKeep":7}"#.to_owned(),
    );
    mem_html.push(
        r#"<li data-keep="orig0" data-memory-id="m0" data-memory-title="記憶A" data-memory-summary="s0" data-memory-location="l0" data-memory-intent="i0" data-memory-outcome="o0" data-memory-tags="t0a|t0b">記憶A</li>"#.to_owned(),
    );
    for idx in 1..8 {
        mem_json.push(format!(
            r#"{{"id":"m{idx}","title":"記憶{idx}","summary":"s{idx}","location":"l{idx}","intent":"i{idx}","outcome":"o{idx}","tags":["t{idx}"],"isPlaceholder":false}}"#
        ));
        if idx < 6 {
            mem_html.push(format!(
                r#"<li data-memory-id="m{idx}" data-memory-title="記憶{idx}" data-memory-summary="s{idx}" data-memory-location="l{idx}" data-memory-intent="i{idx}" data-memory-outcome="o{idx}" data-memory-tags="[&quot;t{idx}&quot;]">記憶{idx}</li>"#
            ));
        }
    }
    format!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n\
         <h1 id=\"name-value\">原本名</h1>\r\n\
         <img id=\"icon-value\" src=\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\">\n\
         <section id=\"detail\">\r\n\
           <div class=\"tab-content\" data-tab-key=\"Basic Settings\">基本A</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Background\">旅人</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">探索</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Other Traits\">（未入力）</div>\n\
         </section>\r\n\
         <ul id=\"abilities-value\">\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">D</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐久力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">C</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精神力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li></ul><span class=\"parameter-rank\">B</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素早さ</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li></ul><span class=\"parameter-rank\">A</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li></ul><span class=\"parameter-rank\">S</span></li>\n\
         </ul>\r\n\
         <ul id=\"skills-value\">\
         <li data-skill-id=\"ai-orig-1\" data-skill-name=\"剣技A\" data-skill-type=\"\" data-skill-description=\"説明A\" data-skill-extra=\"keep\">剣技A</li>\
         <li data-skill-id=\"sk2\" data-skill-name=\"守備A\" data-skill-type=\"\" data-skill-description=\"防御A\">守備A</li>\
         <li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>\
         </ul>\n\
         <ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n\
         <ul id=\"memories-value\">{mem_html}</ul>\n\
         <script id=\"character-sheet-data\" type=\"application/json\">\r\n\
         {{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-26T00:00:00Z\",\"data\":{{\
         \"name\":\"原本名\",\"nameReading\":\"げんぽんめい\",\
         \"profile\":{{\"basicSettings\":\"基本A\",\"appearance\":\"黒髪\",\"personality\":\"冷静\",\"speechStyle\":\"丁寧\",\"background\":\"旅人\",\"talentsAndRole\":\"探索\",\"otherFeatures\":\"\"}},\
         \"status\":{{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"}},\
         \"icon\":{{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"}},\
         \"skills\":[{{\"id\":\"ai-orig-1\",\"name\":\"剣技A\",\"type\":\"\",\"key\":\"\",\"description\":\"説明A\",\"extraSkill\":99}},{{\"id\":\"sk2\",\"name\":\"守備A\",\"type\":\"\",\"key\":\"\",\"description\":\"防御A\"}}],\
         \"personalities\":[{{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}}],\
         \"memories\":[{mem_json}]\
         }}}}\r\n</script>\r\n</body>\n</html>\r\n",
        mem_html = mem_html.join(""),
        mem_json = mem_json.join(", ")
    )
    .into_bytes()
}

#[test]
fn aud_69_post_save_undo_redo_and_delayed_skill_save() {
    let ops = WindowsSaveOps;

    // -------------------------------------------------------------------------
    // Case 1 & 3: Edit memory title A -> B, save B, Undo -> A & dirty=true;
    //             Save As C -> reloaded HTML & JSON both have A;
    //             Also check B -> Undo -> Redo (without re-saving) returns to B & dirty=false.
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud69-mem-title");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud69_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        session
            .edit_memory_field(0, MemoryField::Title, "記憶B")
            .unwrap();
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        // Undo after saving B -> live value must be A, dirty must be true!
        assert!(session.undo().unwrap());
        assert_eq!(session.memories()[0].title, "記憶A");
        assert!(
            session.dirty(),
            "AUD-69: dirty must be true after post-save memory Undo"
        );

        // Case 3: Redo without re-saving -> returns to B and dirty becomes false!
        assert!(session.redo().unwrap());
        assert_eq!(session.memories()[0].title, "記憶B");
        assert!(
            !session.dirty(),
            "AUD-69: dirty must be false after Redo back to saved B"
        );

        // Undo again to A and Save As C -> reloaded HTML & JSON must both have A!
        assert!(session.undo().unwrap());
        assert_eq!(session.memories()[0].title, "記憶A");
        assert!(session.dirty());
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        let bytes_c = fs::read(&path_c).unwrap();
        let text_c = String::from_utf8(bytes_c.clone()).unwrap();
        let reloaded_c = load_character_sheet(bytes_c).unwrap();
        assert_eq!(reloaded_c.memories()[0].record.title, "記憶A");
        assert!(text_c.contains(r#"data-memory-title="記憶A""#));
        assert!(text_c.contains(">記憶A</li>"));
        assert!(text_c.contains(r#""customKeep":7"#));
        assert!(text_c.contains(r#"data-keep="orig0""#));
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }

    // -------------------------------------------------------------------------
    // Case 2a: Original skill name & description A -> B, save B, Undo -> A,
    //          Save As C -> target skill, non-skN ID, unknown fields/attrs restored!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud69-skill-undo");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud69_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        session
            .edit_original_skill(0, "剣技B", "説明B", false)
            .unwrap();
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        assert!(session.undo().unwrap());
        assert_eq!(session.skills()[0].name.as_deref(), Some("剣技A"));
        assert_eq!(session.skills()[0].description.as_deref(), Some("説明A"));
        assert!(
            session.dirty(),
            "AUD-69: dirty must be true after post-save skill Undo"
        );

        // Redo without re-saving -> returns to B & dirty=false
        assert!(session.redo().unwrap());
        assert_eq!(session.skills()[0].name.as_deref(), Some("剣技B"));
        assert!(!session.dirty());

        // Undo again and Save As C -> HTML & JSON must restore 剣技A / 説明A with ai-orig-1 & extras!
        assert!(session.undo().unwrap());
        assert!(session.dirty());
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();

        let bytes_c = fs::read(&path_c).unwrap();
        let text_c = String::from_utf8(bytes_c.clone()).unwrap();
        let reloaded_c = load_character_sheet(bytes_c).unwrap();
        assert_eq!(reloaded_c.skills()[0].id.as_deref(), Some("ai-orig-1"));
        assert_eq!(reloaded_c.skills()[0].name.as_deref(), Some("剣技A"));
        assert_eq!(reloaded_c.skills()[0].description.as_deref(), Some("説明A"));
        assert_eq!(reloaded_c.skills()[1].name.as_deref(), Some("守備A"));
        assert!(text_c.contains(r#"data-skill-name="剣技A""#));
        assert!(text_c.contains(r#"data-skill-description="説明A""#));
        assert!(text_c.contains(r#"data-skill-extra="keep""#));
        assert!(text_c.contains(r#""extraSkill":99"#));
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }

    // -------------------------------------------------------------------------
    // Case 2b: Memory reorder across 6↔7 display boundary (6 -> 1), save B,
    //          Undo -> original order restored, Save As C -> display boundary &
    //          unedited parts verified!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud69-mem-reorder");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud69_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        session.move_memory(6, 1).unwrap();
        assert_eq!(session.memories()[1].id, "m6");
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        let reloaded_b = load_character_sheet(fs::read(&path_b).unwrap()).unwrap();
        assert_eq!(reloaded_b.memories()[1].record.id, "m6");
        assert!(reloaded_b.memories()[1].html_li_span.is_some());
        assert_eq!(reloaded_b.memories()[6].record.id, "m5");
        assert!(reloaded_b.memories()[6].html_li_span.is_none());

        // Undo after saving B -> m1 back at index 1, m6 back at index 6 (JSON-only)
        assert!(session.undo().unwrap());
        assert_eq!(session.memories()[1].id, "m1");
        assert_eq!(session.memories()[5].id, "m5");
        assert_eq!(session.memories()[6].id, "m6");
        assert!(
            session.dirty(),
            "AUD-69: dirty must be true after post-save memory reorder Undo"
        );

        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        let bytes_c = fs::read(&path_c).unwrap();
        let text_c = String::from_utf8(bytes_c.clone()).unwrap();
        let reloaded_c = load_character_sheet(bytes_c).unwrap();
        let ids_c: Vec<&str> = reloaded_c
            .memories()
            .iter()
            .map(|e| e.record.id.as_str())
            .collect();
        assert_eq!(ids_c, vec!["m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7"]);
        assert!(reloaded_c.memories()[5].html_li_span.is_some());
        assert!(reloaded_c.memories()[6].html_li_span.is_none());
        assert!(text_c.contains(r#"data-keep="orig0""#));
        assert!(text_c.contains(r#""nameReading":"げんぽんめい""#));
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }

    // -------------------------------------------------------------------------
    // Case 4: Edit ONLY a skill, execute_save, Undo BEFORE apply_save_result ->
    //         delayed success does NOT overwrite live value, and dirty &
    //         recovery_retained BOTH remain true while live != published!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud69-delayed-skill");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        fs::write(&path_a, synthetic_aud69_html()).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        session
            .edit_original_skill(0, "剣技遅延", "説明遅延", false)
            .unwrap();
        let req = session
            .begin_save(&path_b, SaveDestination::New)
            .expect("begin skill save");
        let pinned_gen = req.saved_generation();
        let res = execute_save(req, |_| pinned_gen, &ops);
        assert!(res.is_ok());

        // Undo BEFORE applying delayed result
        assert!(session.undo().unwrap());
        let outcome = session
            .apply_save_result(res)
            .expect("apply delayed result");
        assert!(matches!(
            outcome,
            SaveOutcome::Saved {
                post_publish_edit_pending: true,
                ..
            }
        ));
        assert!(
            session.dirty(),
            "AUD-69: dirty must remain true after delayed skill-only save + Undo"
        );
        assert!(
            session.recovery_retained(),
            "AUD-69: recovery_retained must remain true after delayed skill-only save + Undo"
        );

        // Save As C confirms live state was NOT overwritten by delayed save B (remains 剣技A)
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        let reloaded_b = load_character_sheet(fs::read(&path_b).unwrap()).unwrap();
        let reloaded_c = load_character_sheet(fs::read(&path_c).unwrap()).unwrap();
        assert_eq!(reloaded_b.skills()[0].name.as_deref(), Some("剣技遅延"));
        assert_eq!(reloaded_c.skills()[0].name.as_deref(), Some("剣技A"));
        assert!(!session.dirty());
    }

    // -------------------------------------------------------------------------
    // Case 5: Multi-section edit -> save B -> partial Undo -> edit another section ->
    //         re-save C -> each section matches exact history; original & unedited protected!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud69-multi-partial-undo");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud69_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        // Edit 1: name
        session.edit_name("名前B").unwrap();
        // Edit 2: skill 0
        session
            .edit_original_skill(0, "剣技B", "説明B", false)
            .unwrap();
        // Edit 3: memory 0 title
        session
            .edit_memory_field(0, MemoryField::Title, "記憶B")
            .unwrap();
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        // Partial Undo: undo memory 0 (back to 記憶A) and skill 0 (back to 剣技A), keep 名前B!
        assert!(session.undo().unwrap());
        assert!(session.undo().unwrap());
        assert!(session.dirty());
        assert_eq!(session.name_value(), Some("名前B"));
        assert_eq!(session.memories()[0].title, "記憶A");

        // Edit another section (status) and re-save to C
        session
            .edit_status_rank(StatusField::Strength, StatusRank::S)
            .unwrap();
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        let bytes_c = fs::read(&path_c).unwrap();
        let text_c = String::from_utf8(bytes_c.clone()).unwrap();
        let reloaded_c = load_character_sheet(bytes_c).unwrap();
        assert_eq!(reloaded_c.name_value(), Some("名前B"));
        assert_eq!(reloaded_c.skills()[0].name.as_deref(), Some("剣技A"));
        assert_eq!(reloaded_c.skills()[0].description.as_deref(), Some("説明A"));
        assert_eq!(reloaded_c.memories()[0].record.title, "記憶A");
        assert_eq!(
            reloaded_c.status_rank(StatusField::Strength),
            Some(StatusRank::S)
        );
        assert!(text_c.contains(r#""nameReading":"げんぽんめい""#));
        assert!(text_c.contains(r#""extraSkill":99"#));
        assert!(text_c.contains(r#""customKeep":7"#));
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }
}

fn synthetic_aud72_html() -> Vec<u8> {
    // Matches S2-06 skill fixture: non-skN original + empty-ID original (`空ID技`) + default skill + unknown attrs/keys.
    concat!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n",
        "<h1 id=\"name-value\">修復検証</h1>\r\n",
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
        "<li data-skill-id=\"ai-gen-77\" data-skill-name=\"固有技\" data-skill-type=\"\" data-skill-description=\"元説明\">固有技</li>",
        "<li data-keep-attr=\"yes\" data-skill-id=\"\" data-skill-name=\"空ID技\" data-skill-type=\"\" data-skill-description=\"修復対象\">空ID技</li>",
        "<li data-skill-id=\"1\" data-skill-name=\"剛力\" data-skill-type=\"肉体\" data-skill-description=\"既定\">剛力</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-26T00:00:00Z\",\"data\":{",
        "\"name\":\"修復検証\",\"nameReading\":\"しゅうふくけんしょう\",",
        "\"profile\":{\"basicSettings\":\"基本A\",\"appearance\":\"黒髪\",\"personality\":\"冷静\",\"speechStyle\":\"丁寧\",\"background\":\"旅人\",\"talentsAndRole\":\"探索\",\"otherFeatures\":\"\"},",
        "\"status\":{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"},",
        "\"icon\":{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"},",
        "\"skills\":[",
        "{\"id\":\"ai-gen-77\",\"name\":\"固有技\",\"type\":\"\",\"description\":\"元説明\",\"extraKeep\":1},",
        "{\"id\":\"\",\"name\":\"空ID技\",\"type\":\"\",\"key\":\"\",\"description\":\"修復対象\",\"repairKeep\":2},",
        "{\"id\":\"1\",\"name\":\"剛力\",\"type\":\"肉体\",\"key\":\"strength_1\",\"description\":\"既定\"}",
        "],",
        "\"personalities\":[{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}],",
        "\"memories\":[]",
        "}}\r\n</script>\r\n</body>\n</html>\r\n"
    )
    .as_bytes()
    .to_vec()
}

#[test]
fn aud_72_skill_id_repair_history_and_post_save_undo() {
    let ops = WindowsSaveOps;

    // -------------------------------------------------------------------------
    // Case 1: Consent-less repair rejected; ID-only repair updates Session ID & kind;
    //         same-slot re-edit reuses `sk1` without renumbering; post-save Undo
    //         across repaired ID returns Err while preserving history & current state!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud72-id-only-and-post-save");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud72_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        assert_eq!(session.skills()[1].id.as_deref(), Some(""));
        assert_eq!(
            session.skills()[1].kind,
            sheet_core::SkillKind::OriginalNeedsIdRepair
        );

        // 1a. Without consent: rejected; no slot or dirty state changes.
        assert!(matches!(
            session.edit_original_skill(1, "空ID技", "修復対象", false),
            Err(sheet_app::AppError::Core(
                sheet_core::CoreError::ConsentRequired(_)
            ))
        ));
        assert!(!session.dirty());
        assert_eq!(session.skills()[1].id.as_deref(), Some(""));
        assert_eq!(
            session.skills()[1].kind,
            sheet_core::SkillKind::OriginalNeedsIdRepair
        );

        // 1b. ID-only repair (same name & description, repair_id_confirmed = true).
        session
            .edit_original_skill(1, "空ID技", "修復対象", true)
            .unwrap();
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(session.skills()[1].kind, sheet_core::SkillKind::Original);
        assert!(session.dirty());
        assert!(session.recovery_retained());
        // Other slots untouched.
        assert_eq!(session.skills()[0].id.as_deref(), Some("ai-gen-77"));
        assert_eq!(session.skills()[2].id.as_deref(), Some("1"));

        // 1c. Same-slot re-edit before save must reuse `sk1` (no renumbering to `sk2`!).
        session
            .edit_original_skill(1, "修復名1", "修復説明1", true)
            .unwrap();
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(session.skills()[1].name.as_deref(), Some("修復名1"));
        assert_eq!(session.skills()[1].kind, sheet_core::SkillKind::Original);

        // Pre-save Undo returns to ID-only repair (`空ID技`, still `sk1`), then to original (`""`).
        assert!(session.undo().unwrap());
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(session.skills()[1].name.as_deref(), Some("空ID技"));
        assert!(session.dirty());

        assert!(session.undo().unwrap());
        assert_eq!(session.skills()[1].id.as_deref(), Some(""));
        assert_eq!(
            session.skills()[1].kind,
            sheet_core::SkillKind::OriginalNeedsIdRepair
        );
        assert!(!session.dirty());

        // Redo back to ID-only repair and Save As B.
        assert!(session.redo().unwrap());
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert!(session.dirty());
        session
            .save_as(&path_b, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        let bytes_b = fs::read(&path_b).unwrap();
        let text_b = String::from_utf8(bytes_b.clone()).unwrap();
        let reloaded_b = load_character_sheet(bytes_b).unwrap();
        assert_eq!(reloaded_b.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(
            reloaded_b.skills()[1].classification.kind,
            sheet_core::SkillKind::Original
        );
        assert!(text_b.contains(r#"data-keep-attr="yes""#));
        assert!(text_b.contains(r#""repairKeep":2"#));
        assert!(text_b.contains(r#""extraKeep":1"#));
        assert!(text_b.contains(r#""nameReading":"しゅうふくけんしょう""#));

        // 1d. Post-save Undo across repaired ID MUST fail rather than silently returning Ok(true)
        //     with a mismatched history vs output, AND must preserve current state & history!
        let gen_before = session.generation();
        assert!(matches!(
            session.undo(),
            Err(sheet_app::AppError::Core(
                sheet_core::CoreError::InvalidEdit(_)
            ))
        ));
        assert_eq!(session.generation(), gen_before);
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(session.skills()[1].kind, sheet_core::SkillKind::Original);
        assert!(!session.dirty());

        // 1e. Subsequent name/description edit on the now-repaired skill -> save C -> post-save
        //     Undo & Redo work cleanly and match HTML & JSON!
        session
            .edit_original_skill(1, "修復後名称", "修復後説明", false)
            .unwrap();
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        assert!(!session.dirty());

        assert!(session.undo().unwrap());
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(session.skills()[1].name.as_deref(), Some("空ID技"));
        assert!(session.dirty());

        assert!(session.redo().unwrap());
        assert_eq!(session.skills()[1].name.as_deref(), Some("修復後名称"));
        assert!(!session.dirty());

        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }

    // -------------------------------------------------------------------------
    // Case 2: Repair with name & description + Undo BEFORE apply_save_result
    //         (delayed save) -> live remains unrepaired `""`, dirty & recovery_retained
    //         stay true, and saving C writes unrepaired state (or matches live)!
    // -------------------------------------------------------------------------
    {
        let dir = TempDirGuard::new("aud72-delayed-repair");
        let path_a = dir.path().join("orig.html");
        let path_b = dir.path().join("save_b.html");
        let path_c = dir.path().join("save_c.html");
        let raw_a = synthetic_aud72_html();
        let sha_a = Sha256Digest::of(&raw_a);
        fs::write(&path_a, &raw_a).expect("write orig");

        let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
        session
            .edit_original_skill(1, "遅延修復名", "遅延修復説明", true)
            .unwrap();
        assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));

        let req = session
            .begin_save(&path_b, SaveDestination::New)
            .expect("begin repair save");
        let pinned_gen = req.saved_generation();
        let res = execute_save(req, |_| pinned_gen, &ops);
        assert!(res.is_ok());

        // Undo BEFORE applying delayed result -> returns to unrepaired `""`
        assert!(session.undo().unwrap());
        assert_eq!(session.skills()[1].id.as_deref(), Some(""));
        assert_eq!(
            session.skills()[1].kind,
            sheet_core::SkillKind::OriginalNeedsIdRepair
        );

        let outcome = session
            .apply_save_result(res)
            .expect("apply delayed result");
        assert!(matches!(
            outcome,
            SaveOutcome::Saved {
                post_publish_edit_pending: true,
                ..
            }
        ));
        assert_eq!(session.skills()[1].id.as_deref(), Some(""));
        assert_eq!(
            session.skills()[1].kind,
            sheet_core::SkillKind::OriginalNeedsIdRepair
        );
        assert!(
            session.dirty(),
            "AUD-72: dirty must stay true when live unrepaired != published sk1"
        );
        assert!(
            session.recovery_retained(),
            "AUD-72: recovery_retained must stay true when live unrepaired != published sk1"
        );

        // Save As C outputs live state (unrepaired original) matching Session; B has `sk1`.
        session
            .save_as(&path_c, &SaveDestination::New, &ops)
            .unwrap();
        let reloaded_b = load_character_sheet(fs::read(&path_b).unwrap()).unwrap();
        let reloaded_c = load_character_sheet(fs::read(&path_c).unwrap()).unwrap();
        assert_eq!(reloaded_b.skills()[1].id.as_deref(), Some("sk1"));
        assert_eq!(reloaded_b.skills()[1].name.as_deref(), Some("遅延修復名"));
        assert_eq!(reloaded_c.skills()[1].id.as_deref(), Some(""));
        assert_eq!(reloaded_c.skills()[1].name.as_deref(), Some("空ID技"));
        assert!(!session.dirty());
        assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
    }
}

/// AUD-73 (S3-03): Null and duplicate skill IDs in Session, single-side duplicate repair
/// reclassification on reload, unedited byte preservation, and repeated rejected post-save Undo.
#[test]
fn aud_73_null_and_duplicate_skill_id_repair_and_repeated_undo() {
    let ops = WindowsSaveOps;
    let dir = TempDirGuard::new("aud73-null-dup");
    let path_a = dir.path().join("orig.html");
    let path_b = dir.path().join("save_b.html");
    let path_c = dir.path().join("save_c.html");

    let raw_a = concat!(
        "<!DOCTYPE html>\r\n<html lang=\"ja\">\n<body>\r\n",
        "<h1 id=\"name-value\">重複検証</h1>\r\n",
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
        "<li data-skill-id=\"\" data-skill-name=\"Null技\" data-skill-type=\"\" data-skill-description=\"説明0\">Null技</li>",
        "<li data-skill-id=\"dup-sk\" data-skill-name=\"重複技1\" data-skill-type=\"\" data-skill-description=\"説明1\">重複技1</li>",
        "<li data-keep=\"dup2\" data-skill-id=\"dup-sk\" data-skill-name=\"重複技2\" data-skill-type=\"\" data-skill-description=\"説明2\">重複技2</li>",
        "<li data-keep=\"ai\" data-skill-id=\"ai-keep\" data-skill-name=\"固有技\" data-skill-type=\"\" data-skill-description=\"説明3\">固有技</li>",
        "<li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>\n",
        "<ul id=\"personality-value\"><li>慎重</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\r\n",
        "<ul id=\"memories-value\"><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li></ul>\n",
        "<script id=\"character-sheet-data\" type=\"application/json\">\r\n",
        "{\"formatVersion\":\"1.0.0\",\"exportedAt\":\"2026-12-26T00:00:00Z\",\"data\":{",
        "\"name\":\"重複検証\",",
        "\"profile\":{\"basicSettings\":\"基本A\",\"appearance\":\"黒髪\",\"personality\":\"冷静\",\"speechStyle\":\"丁寧\",\"background\":\"旅人\",\"talentsAndRole\":\"探索\",\"otherFeatures\":\"\"},",
        "\"status\":{\"strength\":\"D\",\"endurance\":\"E\",\"intelligence\":\"C\",\"mentalStrength\":\"B\",\"agility\":\"A\",\"luck\":\"S\",\"charm\":\"E\"},",
        "\"icon\":{\"mime\":\"image/webp\",\"dataUri\":\"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=\"},",
        "\"skills\":[",
        "{\"id\":null,\"name\":\"Null技\",\"type\":\"\",\"key\":\"\",\"description\":\"説明0\"},",
        "{\"id\":\"dup-sk\",\"name\":\"重複技1\",\"type\":\"\",\"key\":\"\",\"description\":\"説明1\"},",
        "{\"id\":\"dup-sk\",\"name\":\"重複技2\",\"type\":\"\",\"key\":\"\",\"description\":\"説明2\",\"dup2Extra\":7},",
        "{\"id\":\"ai-keep\",\"name\":\"固有技\",\"type\":\"\",\"description\":\"説明3\",\"aiExtra\":9}",
        "],",
        "\"personalities\":[{\"id\":1,\"name\":\"慎重\",\"type\":\"長所\",\"karma\":\"+1\"}],",
        "\"memories\":[]",
        "}}\r\n</script>\r\n</body>\n</html>\r\n"
    )
    .as_bytes()
    .to_vec();
    let sha_a = Sha256Digest::of(&raw_a);
    fs::write(&path_a, &raw_a).expect("write orig");

    let mut session = Session::open_file(&path_a, ProcessSaveGate::new(), &ops).unwrap();
    assert_eq!(session.skills()[0].id, None);
    assert_eq!(
        session.skills()[0].kind,
        sheet_core::SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(
        session.skills()[1].kind,
        sheet_core::SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(
        session.skills()[2].kind,
        sheet_core::SkillKind::OriginalNeedsIdRepair
    );
    assert_eq!(session.skills()[3].kind, sheet_core::SkillKind::Original);

    // 1. Repair ONLY slot 1 (one of the two duplicate IDs) and Save As B.
    session
        .edit_original_skill(1, "重複技1修復", "説明1修復", true)
        .unwrap();
    assert_eq!(session.skills()[1].id.as_deref(), Some("sk1"));
    assert_eq!(session.skills()[1].kind, sheet_core::SkillKind::Original);
    session
        .save_as(&path_b, &SaveDestination::New, &ops)
        .unwrap();

    // Reload B: slot 2 (`dup-sk`) is NO LONGER duplicated -> reclassified as Original,
    // while its JSON object and HTML <li> remain byte-for-byte unchanged!
    let bytes_b = fs::read(&path_b).unwrap();
    let text_b = String::from_utf8(bytes_b.clone()).unwrap();
    let reloaded_b = load_character_sheet(bytes_b).unwrap();
    assert_eq!(reloaded_b.skills()[1].id.as_deref(), Some("sk1"));
    assert_eq!(
        reloaded_b.skills()[1].classification.kind,
        sheet_core::SkillKind::Original
    );
    assert_eq!(reloaded_b.skills()[2].id.as_deref(), Some("dup-sk"));
    assert_eq!(
        reloaded_b.skills()[2].classification.kind,
        sheet_core::SkillKind::Original
    );
    assert_eq!(session.skills()[2].kind, sheet_core::SkillKind::Original);
    assert!(text_b.contains(
        r#"{"id":"dup-sk","name":"重複技2","type":"","key":"","description":"説明2","dup2Extra":7}"#
    ));
    assert!(text_b.contains(r#"data-keep="dup2""#));
    assert!(
        text_b.contains(r#"{"id":null,"name":"Null技","type":"","key":"","description":"説明0"}"#)
    );
    assert!(text_b.contains(r#""aiExtra":9"#));

    // 2. Repeated rejected post-save Undo: calling undo() TWICE must NOT consume history
    //    and must leave generation, skills, dirty, and recovery_retained unchanged!
    let gen_snap = session.generation();
    let skills_snap = session.skills().to_vec();
    let dirty_snap = session.dirty();
    let rec_snap = session.recovery_retained();
    for attempt in 0..2 {
        assert!(
            matches!(
                session.undo(),
                Err(sheet_app::AppError::Core(
                    sheet_core::CoreError::InvalidEdit(_)
                ))
            ),
            "AUD-73: post-save Undo attempt {attempt} must be rejected"
        );
        assert_eq!(session.generation(), gen_snap);
        assert_eq!(session.skills(), skills_snap.as_slice());
        assert_eq!(session.dirty(), dirty_snap);
        assert_eq!(session.recovery_retained(), rec_snap);
    }

    // 3. Repair slot 0 (`id: null`) -> Save As C -> reloaded C has `sk2`, unedited bytes preserved.
    session
        .edit_original_skill(0, "Null技修復", "説明0修復", true)
        .unwrap();
    assert_eq!(session.skills()[0].id.as_deref(), Some("sk2"));
    assert_eq!(session.skills()[0].kind, sheet_core::SkillKind::Original);
    session
        .save_as(&path_c, &SaveDestination::New, &ops)
        .unwrap();
    let reloaded_c = load_character_sheet(fs::read(&path_c).unwrap()).unwrap();
    assert_eq!(reloaded_c.skills()[0].id.as_deref(), Some("sk2"));
    assert_eq!(reloaded_c.skills()[0].name.as_deref(), Some("Null技修復"));
    assert_eq!(reloaded_c.skills()[2].id.as_deref(), Some("dup-sk"));
    assert_eq!(
        reloaded_c.skills()[2].classification.kind,
        sheet_core::SkillKind::Original
    );
    assert_eq!(Sha256Digest::of(&fs::read(&path_a).unwrap()), sha_a);
}
