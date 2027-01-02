// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G4a acceptance tests for `sheet-app` (`AUD-135` 4-stage `SSSE-DRAFT-2` recovery,
//! `rebuild_draft`, 12 Session commands, `AUD-74`/`AUD-75` via Session, ADR 0012 tags,
//! legacy compatibility, atomic rejection, and read-only section isolation).

use std::path::PathBuf;

use sheet_app::{ProcessSaveGate, RecoveryStore, Session, WindowsSaveOps, execute_save};
use sheet_core::{
    DEFAULT_MINIMAL_WEBP_ICON, MAX_ADDITIONAL_ICONS, MAX_MEMORIES, MemoryField,
    MemoryPreservationIssue, MemoryPreservationReport, NewSheetInputs, ProfileField, SubIconInfo,
    VoiceEmptyKind, VoiceState, load_character_sheet,
};

const SAMPLE_WEBP_URI: &str =
    "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";
const SAMPLE_WEBP_URI_2: &str =
    "data:image/webp;base64,UklGRiQAAABXRUJQVlA4IBgAAAAwAQCdASoBAAEAAwA0JaQAA3AA/vuUAAA=";

fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "saga-seeker-g4a-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn blank_html() -> Vec<u8> {
    Session::create_blank_sheet_html(
        DEFAULT_MINIMAL_WEBP_ICON,
        &NewSheetInputs {
            character_id: "g4a-app".to_owned(),
            exported_at: "2027-01-01T00:00:00.0000000Z".to_owned(),
        },
    )
    .expect("blank sheet")
}

/// Builds a synthetic sheet with explicit pipe-encoded tags (`data-memory-tags="a|b"`)
/// AND optional `voiceId` / `subIcons` carrying distinct unknown JSON keys on same-label icons.
fn rich_pipe_and_optional_html(
    include_voice: bool,
    include_same_label_icons: bool,
    memories_readonly: bool,
    voice_readonly: bool,
    sub_icons_readonly: bool,
) -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    // Inject 1 normal memory with JSON-array tags containing pipe/empty/dup and 1 pipe-encoded memory.
    let mem_json = r#""memories": [
      {"id":"mem-pipe","title":"パイプ記憶","summary":"要約1","location":"港","intent":"探索","outcome":"発見","tags":["alpha","beta","alpha",""],"isPlaceholder":false,"customKeep":"KEEP_PIPE"},
      {"id":"mem-json","title":"JSON記憶","summary":"要約2","location":"森","intent":"調査","outcome":"帰還","tags":["x|y","","x|y","end"],"isPlaceholder":false,"customKeep":"KEEP_JSON"}
    ]"#;
    s = s.replace("\"memories\": []", mem_json);
    let mem_li = concat!(
        "<ul id=\"memories-value\" class=\"item-list grid\">",
        "<li data-memory-id=\"mem-pipe\" data-memory-title=\"パイプ記憶\" data-memory-summary=\"要約1\" data-memory-location=\"港\" data-memory-intent=\"探索\" data-memory-outcome=\"発見\" data-memory-tags=\"alpha|beta|alpha|\">パイプ記憶</li>",
        "<li data-memory-id=\"mem-json\" data-memory-title=\"JSON記憶\" data-memory-summary=\"要約2\" data-memory-location=\"森\" data-memory-intent=\"調査\" data-memory-outcome=\"帰還\" data-memory-tags=\"[&quot;x|y&quot;,&quot;&quot;,&quot;x|y&quot;,&quot;end&quot;]\">JSON記憶</li>",
        "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
        "</ul>"
    );
    let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
    let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
    if memories_readonly {
        s.replace_range(
            ul_start..ul_end,
            "<ul id=\"memories-value\" class=\"item-list grid\"><li>bad</li></ul>",
        );
    } else {
        s.replace_range(ul_start..ul_end, mem_li);
    }

    let mut extras = Vec::new();
    if voice_readonly {
        extras.push(r#""voiceId": 12345"#.to_owned());
    } else if include_voice {
        extras.push(r#""voiceId": "unknown-voice-999""#.to_owned());
    }
    if sub_icons_readonly {
        extras.push(r#""subIcons": "not-an-array""#.to_owned());
    } else if include_same_label_icons {
        extras.push(format!(
            r#""subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"ALPHA"}},{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"BETA"}}]"#
        ));
    }
    if !extras.is_empty() {
        let joined = extras.join(", ");
        s = s.replace("\"icon\": {", &format!("{joined},\n      \"icon\": {{"));
    }
    s.into_bytes()
}

fn save_to(session: &mut Session, dest: &PathBuf) -> Vec<u8> {
    let req = session
        .begin_save(dest.clone(), sheet_app::SaveDestination::New)
        .expect("begin save");
    let live_gen = session.generation();
    let ops = WindowsSaveOps;
    let res = execute_save(req, |_| live_gen, &ops);
    let outcome = session.apply_save_result(res).expect("apply save");
    assert!(matches!(outcome, sheet_app::SaveOutcome::Saved { .. }));
    std::fs::read(dest).expect("read saved")
}

#[test]
fn g4a_02_session_memory_6_commands_0_to_15_to_0_and_6_7_boundary() {
    let raw = blank_html();
    let mut sess =
        Session::open_bytes("g4a-mem.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    assert_eq!(sess.memories().len(), 0);

    // 0 -> 15 via add_normal_memory + fill_placeholder_memories.
    for i in 0..7 {
        let pos = sess.add_normal_memory(format!("m-{i}")).unwrap();
        assert_eq!(pos, i);
        sess.edit_memory_field(pos, MemoryField::Title, format!("記憶{i}"))
            .unwrap();
        sess.set_memory_tags(
            pos,
            vec![
                format!("t{i}|raw"),
                "".to_owned(),
                "dup".to_owned(),
                "dup".to_owned(),
            ],
        )
        .unwrap();
    }
    assert_eq!(sess.memories().len(), 7);
    let added = sess.fill_placeholder_memories().unwrap();
    assert_eq!(added, 8);
    assert_eq!(sess.memories().len(), MAX_MEMORIES);
    // Already 15 -> fill is no-op, 16th rejected.
    assert_eq!(sess.fill_placeholder_memories().unwrap(), 0);
    assert!(sess.add_normal_memory("m-16").is_err());
    assert_eq!(sess.memories().len(), MAX_MEMORIES);

    // Convert placeholder at index 7 -> normal, then replace index 0 with placeholder.
    sess.convert_placeholder_to_normal(7, "m-conv-7").unwrap();
    assert!(!sess.memories()[7].is_placeholder);
    assert_eq!(sess.memories()[7].id, "m-conv-7");
    sess.replace_memory_with_placeholder(0).unwrap();
    assert!(sess.memories()[0].is_placeholder);

    // Move across the 6 <-> 7 HTML display boundary (index 7 -> index 5).
    sess.move_memory(7, 5).unwrap();
    assert_eq!(sess.memories()[5].id, "m-conv-7");

    // Verify rendered HTML first 6 slots + JSON all 15 items reload consistently.
    let rendered =
        sheet_core::render_and_verify(sess.verified_baseline().sheet(), sess.draft()).unwrap();
    let reloaded = rendered.reloaded();
    assert_eq!(reloaded.memories().len(), MAX_MEMORIES);
    assert_eq!(reloaded.memories()[5].record.id, "m-conv-7");
    assert!(reloaded.memories()[5].html_li_span.is_some());
    assert!(reloaded.memories()[6].html_li_span.is_none());
    assert_eq!(
        reloaded.memories()[1].record.tags,
        vec!["t1|raw", "", "dup", "dup"]
    );

    // 15 -> 0 by removing every memory.
    for _ in 0..MAX_MEMORIES {
        let last = sess.memories().len() - 1;
        sess.remove_memory(last).unwrap();
    }
    assert_eq!(sess.memories().len(), 0);
    let rendered0 =
        sheet_core::render_and_verify(sess.verified_baseline().sheet(), sess.draft()).unwrap();
    assert_eq!(rendered0.reloaded().memories().len(), 0);

    // ADR 0012: pipe-encoded & JSON-array tag edits preserve exact encoding & unedited bytes!
    let pipe_raw = rich_pipe_and_optional_html(false, false, false, false, false);
    let mut pipe_sess = Session::open_bytes("pipe.html", pipe_raw, ProcessSaveGate::new()).unwrap();
    pipe_sess
        .set_memory_tags(
            0,
            vec![
                "p1".to_owned(),
                "p2".to_owned(),
                "".to_owned(),
                "p1".to_owned(),
            ],
        )
        .unwrap();
    let pipe_out =
        sheet_core::render_and_verify(pipe_sess.verified_baseline().sheet(), pipe_sess.draft())
            .unwrap();
    let pipe_str = String::from_utf8(pipe_out.bytes().to_vec()).unwrap();
    assert!(pipe_str.contains(r#"data-memory-tags="p1|p2||p1""#));
    assert!(pipe_str.contains(r#""customKeep":"KEEP_PIPE""#));
    assert!(pipe_str.contains(r#""customKeep":"KEEP_JSON""#));
    assert!(pipe_str.contains(
        r#"data-memory-tags="[&quot;x|y&quot;,&quot;&quot;,&quot;x|y&quot;,&quot;end&quot;]""#
    ));
}

#[test]
fn g4a_03_session_voice_and_sub_icons_commands_aud74_aud75_and_utf16() {
    let raw = rich_pipe_and_optional_html(true, true, false, false, false);
    let mut sess = Session::open_bytes("g4a-voice-sub.html", raw, ProcessSaveGate::new()).unwrap();
    assert_eq!(
        sess.voice_state(),
        &VoiceState::Set("unknown-voice-999".to_owned())
    );
    assert_eq!(sess.sub_icons().len(), 2);
    assert!(sess.has_sub_icons_key());

    // 1. Same-label icons reordered: unknown JSON attributes ALPHA/BETA MUST follow their icons!
    sess.reorder_sub_icons(vec![1, 0]).unwrap();
    let reordered =
        sheet_core::render_and_verify(sess.verified_baseline().sheet(), sess.draft()).unwrap();
    let reordered_txt = String::from_utf8(reordered.bytes().to_vec()).unwrap();
    let beta_pos = reordered_txt.find(r#""meta":"BETA""#).unwrap();
    let alpha_pos = reordered_txt.find(r#""meta":"ALPHA""#).unwrap();
    assert!(
        beta_pos < alpha_pos,
        "BETA must precede ALPHA after reorder"
    );

    // 2. Edit label of index 0 (which is BETA) with exact 20 UTF-16 boundary (9 kanji + 5 emoji? 10 emoji = 20 UTF-16!).
    let twenty_utf16 = "😀".repeat(10); // 10 * 2 = 20 UTF-16 code units
    let twenty_one_utf16 = format!("a{twenty_utf16}"); // 21 UTF-16 code units
    sess.edit_sub_icon_label(0, twenty_utf16.clone()).unwrap();
    assert!(sess.edit_sub_icon_label(0, twenty_one_utf16).is_err());
    assert!(sess.edit_sub_icon_label(0, "   ").is_err());
    assert_eq!(sess.sub_icons()[0].label, twenty_utf16);

    // 3. Add up to 8, reject 9th.
    for i in 2..MAX_ADDITIONAL_ICONS {
        sess.add_sub_icon(SubIconInfo {
            label: format!("追加{i}"),
            data_uri: SAMPLE_WEBP_URI_2.to_owned(),
        })
        .unwrap();
    }
    assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS);
    assert!(
        sess.add_sub_icon(SubIconInfo {
            label: "9個目".to_owned(),
            data_uri: SAMPLE_WEBP_URI_2.to_owned(),
        })
        .is_err()
    );

    // 4. AUD-74 simultaneous voiceId clear + last subIcons removal via Session, plus Undo/Redo!
    let mut del_sess = Session::open_bytes(
        "aud74.html",
        rich_pipe_and_optional_html(true, true, false, false, false),
        ProcessSaveGate::new(),
    )
    .unwrap();
    del_sess.clear_voice_id().unwrap();
    del_sess.remove_sub_icon(1).unwrap();
    del_sess.remove_sub_icon(0).unwrap();
    assert_eq!(del_sess.voice_state(), &VoiceState::Absent);
    assert!(del_sess.sub_icons().is_empty());
    assert!(!del_sess.has_sub_icons_key());
    let rendered =
        sheet_core::render_and_verify(del_sess.verified_baseline().sheet(), del_sess.draft())
            .unwrap();
    let txt = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    assert!(!txt.contains("\"voiceId\""));
    assert!(!txt.contains("\"subIcons\""));

    // Undo restores last subIcon, Undo restores first removed, Undo restores voiceId!
    assert!(del_sess.undo().unwrap());
    assert_eq!(del_sess.sub_icons().len(), 1);
    assert!(del_sess.has_sub_icons_key());
    assert!(del_sess.undo().unwrap());
    assert_eq!(del_sess.sub_icons().len(), 2);
    assert!(del_sess.undo().unwrap());
    assert_eq!(
        del_sess.voice_state(),
        &VoiceState::Set("unknown-voice-999".to_owned())
    );
    assert!(!del_sess.dirty());

    // Set voiceId works too.
    del_sess.set_voice_id("voice-new-01").unwrap();
    assert_eq!(
        del_sess.voice_state(),
        &VoiceState::Set("voice-new-01".to_owned())
    );
    assert!(del_sess.set_voice_id("   ").is_err());

    // `set_sub_icons(vec![])` removes the `"subIcons"` key cleanly.
    let mut clear_sub_sess = Session::open_bytes(
        "clear-sub.html",
        rich_pipe_and_optional_html(true, true, false, false, false),
        ProcessSaveGate::new(),
    )
    .unwrap();
    assert!(clear_sub_sess.has_sub_icons_key());
    clear_sub_sess.set_sub_icons(Vec::new()).unwrap();
    assert!(clear_sub_sess.sub_icons().is_empty());
    assert!(!clear_sub_sess.has_sub_icons_key());
    let cleared = sheet_core::render_and_verify(
        clear_sub_sess.verified_baseline().sheet(),
        clear_sub_sess.draft(),
    )
    .unwrap();
    assert!(
        !String::from_utf8(cleared.bytes().to_vec())
            .unwrap()
            .contains("\"subIcons\"")
    );
}

#[test]
fn g4a_04_aud135_ssse_draft2_recovery_compatibility_and_atomic_rejection() {
    let raw = rich_pipe_and_optional_html(true, true, false, false, false);
    let mut sess = Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();

    // Complex edit: reorder same-label icons (keeping BETA/ALPHA), edit voice, add memories across 6<->7, pipe tags.
    sess.reorder_sub_icons(vec![1, 0]).unwrap();
    sess.edit_sub_icon_label(0, "BETA側").unwrap();
    sess.clear_voice_id().unwrap();
    sess.set_memory_tags(
        0,
        vec![
            "tag|1".to_owned(),
            "".to_owned(),
            "dup".to_owned(),
            "dup".to_owned(),
        ],
    )
    .unwrap();
    for i in 2..8 {
        sess.add_normal_memory(format!("rec-{i}")).unwrap();
        sess.edit_memory_field(i, MemoryField::Title, format!("復旧{i}"))
            .unwrap();
    }
    sess.move_memory(7, 5).unwrap();
    let payload = sess.export_recovery_payload();
    assert!(payload.contains("voice.state=absent"));
    assert!(payload.contains("sub_icons.present=true"));
    assert!(payload.contains("sub_icons.count=2"));

    let mut restored =
        Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    restored.apply_recovery_payload(&payload).unwrap();
    assert_eq!(restored.voice_state(), &VoiceState::Absent);
    assert_eq!(restored.sub_icons().len(), 2);
    assert_eq!(restored.sub_icons()[0].label, "BETA側");
    assert_eq!(restored.memories().len(), 8);
    assert_eq!(restored.memories()[5].id, "rec-7");
    assert_eq!(restored.memories()[0].tags, vec!["tag|1", "", "dup", "dup"]);
    let rec_out =
        sheet_core::render_and_verify(restored.verified_baseline().sheet(), restored.draft())
            .unwrap();
    let rec_txt = String::from_utf8(rec_out.bytes().to_vec()).unwrap();
    let beta_pos = rec_txt.find(r#""meta":"BETA""#).unwrap();
    let alpha_pos = rec_txt.find(r#""meta":"ALPHA""#).unwrap();
    assert!(
        beta_pos < alpha_pos,
        "recovered reorder preserved BETA before ALPHA"
    );
    assert!(!rec_txt.contains("\"voiceId\""));

    // Explicit deletion (memories.count=0, voice.state=absent, sub_icons.present=false) vs legacy omission!
    let mut empty_sess =
        Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    empty_sess.remove_memory(1).unwrap();
    empty_sess.remove_memory(0).unwrap();
    empty_sess.clear_voice_id().unwrap();
    empty_sess.remove_sub_icon(1).unwrap();
    empty_sess.remove_sub_icon(0).unwrap();
    let empty_payload = empty_sess.export_recovery_payload();
    assert!(empty_payload.contains("memories.count=0"));
    assert!(empty_payload.contains("voice.state=absent"));
    assert!(empty_payload.contains("sub_icons.present=false"));
    let mut empty_restored =
        Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    empty_restored
        .apply_recovery_payload(&empty_payload)
        .unwrap();
    assert_eq!(empty_restored.memories().len(), 0);
    assert_eq!(empty_restored.voice_state(), &VoiceState::Absent);
    assert!(!empty_restored.has_sub_icons_key());

    // Legacy SSSE-DRAFT-2 (no voice.*, no sub_icons.*, no memory.*.source_index) inherits baseline!
    let base_sess = Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    let legacy_payload = base_sess
        .export_recovery_payload()
        .lines()
        .filter(|l| {
            !l.starts_with("voice.")
                && !l.starts_with("sub_icons.")
                && !l.starts_with("sub_icon.")
                && !l.contains(".source_index=")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut legacy_restored =
        Session::open_bytes("rec.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    legacy_restored
        .apply_recovery_payload(&legacy_payload)
        .unwrap();
    assert_eq!(
        legacy_restored.voice_state(),
        &VoiceState::Set("unknown-voice-999".to_owned())
    );
    assert_eq!(legacy_restored.sub_icons().len(), 2);
    assert!(legacy_restored.has_sub_icons_key());

    // Atomic rejection matrix (unknown key, contradiction, stray key, pre-alloc overflow):
    // live Session state MUST stay completely untouched!
    let mut target = Session::open_bytes("rec.html", raw, ProcessSaveGate::new()).unwrap();
    target.edit_name("保持される名前").unwrap();
    let snap_gen = target.generation();
    let snap_name = target.name_value().map(str::to_owned);

    let bad_payloads = [
        format!("{payload}\nunknown.future_key=1"),
        payload.replace(
            "voice.state=absent",
            "voice.state=absent\nvoice.id=\"oops\"",
        ),
        payload.replace(
            "sub_icons.present=true\nsub_icons.count=2",
            "sub_icons.present=false\nsub_icons.count=2",
        ),
        format!("{legacy_payload}\nvoice.id=\"stray\""),
        payload.replace("memories.count=8", "memories.count=16"),
        payload.replace("sub_icons.count=2", "sub_icons.count=9"),
        payload.replace("memory.0.tags.count=4", "memory.0.tags.count=99999"),
        payload.replace("sub_icon.0.label=\"BETA側\"", "sub_icon.0.label=\"   \""),
        payload.replace(
            "memory.0.placeholder=false\nmemory.0.id=\"mem-pipe\"",
            "memory.0.placeholder=true\nmemory.0.id=\"\"",
        ),
    ];
    for (i, bad) in bad_payloads.iter().enumerate() {
        assert!(
            target.apply_recovery_payload(bad).is_err(),
            "bad recovery payload #{i} must be rejected atomically"
        );
        assert_eq!(
            target.generation(),
            snap_gen,
            "gen mutated on bad payload #{i}"
        );
        assert_eq!(
            target.name_value().map(str::to_owned),
            snap_name,
            "name mutated on bad payload #{i}"
        );
        assert_eq!(target.memories().len(), 2);
        assert_eq!(target.sub_icons().len(), 2);
    }
}

#[test]
fn g4a_05_aud135_post_save_undo_redo_multi_save_recovery_and_readonly_isolation() {
    let dir = unique_temp_dir("g4a-post-save");
    let raw = rich_pipe_and_optional_html(true, true, false, false, false);
    let base_path = dir.join("base.html");
    std::fs::write(&base_path, &raw).expect("write base");
    let mut sess = Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();

    // Multi-save round-trip across memories (2 -> 8 -> 0) and voice/subIcons simultaneous delete.
    for i in 2..8 {
        sess.add_normal_memory(format!("ps-{i}")).unwrap();
    }
    sess.move_memory(7, 5).unwrap();
    sess.clear_voice_id().unwrap();
    sess.remove_sub_icon(1).unwrap();
    sess.remove_sub_icon(0).unwrap();
    let save1 = dir.join("save1.html");
    let _b1 = save_to(&mut sess, &save1);
    assert_eq!(sess.memories().len(), 8);
    assert_eq!(sess.voice_state(), &VoiceState::Absent);
    assert!(!sess.has_sub_icons_key());

    // Post-save Undo restores last subIcon, Undo restores first subIcon, Undo restores voiceId!
    assert!(sess.undo().unwrap());
    assert_eq!(sess.sub_icons().len(), 1);
    assert!(sess.has_sub_icons_key());
    assert!(sess.undo().unwrap());
    assert_eq!(sess.sub_icons().len(), 2);
    assert!(sess.undo().unwrap());
    assert_eq!(
        sess.voice_state(),
        &VoiceState::Set("unknown-voice-999".to_owned())
    );

    // Recovery checkpoint after post-save Undo!
    let mut store = RecoveryStore::open(dir.join("recovery")).unwrap();
    let cp = sess.save_recovery_checkpoint(&mut store).unwrap();
    let save1_bytes = std::fs::read(&save1).unwrap();
    let mut reopened =
        Session::open_bytes("save1.html", save1_bytes, ProcessSaveGate::new()).unwrap();
    reopened.apply_recovered_checkpoint(&cp).unwrap();
    assert_eq!(
        reopened.voice_state(),
        &VoiceState::Set("unknown-voice-999".to_owned())
    );
    assert_eq!(reopened.sub_icons().len(), 2);

    // Save2 from Undo state, then Redo back to empty voice/subIcons and save3!
    let save2 = dir.join("save2.html");
    let _b2 = save_to(&mut sess, &save2);
    assert!(sess.redo().unwrap());
    assert_eq!(sess.voice_state(), &VoiceState::Absent);
    assert!(sess.redo().unwrap());
    assert!(sess.redo().unwrap());
    assert!(!sess.has_sub_icons_key());
    let save3 = dir.join("save3.html");
    let _b3 = save_to(&mut sess, &save3);
    let reloaded3 = load_character_sheet(std::fs::read(&save3).unwrap()).unwrap();
    assert_eq!(reloaded3.voice_state(), &VoiceState::Absent);
    assert!(!reloaded3.has_sub_icons_key());
    assert_eq!(reloaded3.memories().len(), 8);

    // Read-only isolation: memories-only, voice-only, and subIcons-only read-only sheets
    // MUST allow editing, recovering, and Undo/Redo on unrelated sections (Profile).
    for (label, m_ro, v_ro, s_ro) in [
        ("memories-ro", true, false, false),
        ("voice-ro", false, true, false),
        ("subicons-ro", false, false, true),
    ] {
        let ro_raw = rich_pipe_and_optional_html(true, true, m_ro, v_ro, s_ro);
        let mut ro_sess = Session::open_bytes(
            format!("{label}.html"),
            ro_raw.clone(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        ro_sess
            .edit_profile_field(ProfileField::BasicSettings, format!("編集OK:{label}"))
            .unwrap();
        let ro_payload = ro_sess.export_recovery_payload();
        let mut ro_rec =
            Session::open_bytes(format!("{label}.html"), ro_raw, ProcessSaveGate::new()).unwrap();
        ro_rec
            .apply_recovery_payload(&ro_payload)
            .unwrap_or_else(|e| panic!("{label}: recovery of unrelated section failed: {e}"));
        assert_eq!(
            ro_rec.profile_value(ProfileField::BasicSettings),
            Some(format!("編集OK:{label}").as_str())
        );
        assert!(ro_rec.undo().unwrap());
        assert!(ro_rec.redo().unwrap());
    }
}

fn sheet_with_unknown_memory_a_and_extras() -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    let mem_json = r#""memories": [
      {"id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false,"customKeep":"KEEP_A"},
      {"id":"mem-1","title":"記憶1","summary":"s1","location":"l1","intent":"i1","outcome":"o1","tags":[],"isPlaceholder":false},
      {"id":"mem-2","title":"記憶2","summary":"s2","location":"l2","intent":"i2","outcome":"o2","tags":[],"isPlaceholder":false},
      {"id":"mem-3","title":"記憶3","summary":"s3","location":"l3","intent":"i3","outcome":"o3","tags":[],"isPlaceholder":false},
      {"id":"mem-4","title":"記憶4","summary":"s4","location":"l4","intent":"i4","outcome":"o4","tags":[],"isPlaceholder":false},
      {"id":"mem-5","title":"記憶5","summary":"s5","location":"l5","intent":"i5","outcome":"o5","tags":[],"isPlaceholder":false},
      {"id":"mem-6","title":"記憶6","summary":"s6","location":"l6","intent":"i6","outcome":"o6","tags":[],"isPlaceholder":false},
      {"id":"mem-7","title":"記憶7","summary":"s7","location":"l7","intent":"i7","outcome":"o7","tags":[],"isPlaceholder":false}
    ]"#;
    s = s.replace("\"memories\": []", mem_json);
    let mem_li = concat!(
        "<ul id=\"memories-value\" class=\"item-list grid\">",
        "<li data-memory-id=\"mem-A\" data-memory-title=\"旧タイトル\" data-memory-summary=\"旧要約\" data-memory-location=\"旧場所\" data-memory-intent=\"旧意図\" data-memory-outcome=\"旧結果\" data-memory-tags=\"t1|t2\" data-extra=\"HTML_A\">旧タイトル</li>",
        "<li data-memory-id=\"mem-1\" data-memory-title=\"記憶1\" data-memory-summary=\"s1\" data-memory-location=\"l1\" data-memory-intent=\"i1\" data-memory-outcome=\"o1\" data-memory-tags=\"\">記憶1</li>",
        "<li data-memory-id=\"mem-2\" data-memory-title=\"記憶2\" data-memory-summary=\"s2\" data-memory-location=\"l2\" data-memory-intent=\"i2\" data-memory-outcome=\"o2\" data-memory-tags=\"\">記憶2</li>",
        "<li data-memory-id=\"mem-3\" data-memory-title=\"記憶3\" data-memory-summary=\"s3\" data-memory-location=\"l3\" data-memory-intent=\"i3\" data-memory-outcome=\"o3\" data-memory-tags=\"\">記憶3</li>",
        "<li data-memory-id=\"mem-4\" data-memory-title=\"記憶4\" data-memory-summary=\"s4\" data-memory-location=\"l4\" data-memory-intent=\"i4\" data-memory-outcome=\"o4\" data-memory-tags=\"\">記憶4</li>",
        "<li data-memory-id=\"mem-5\" data-memory-title=\"記憶5\" data-memory-summary=\"s5\" data-memory-location=\"l5\" data-memory-intent=\"i5\" data-memory-outcome=\"o5\" data-memory-tags=\"\">記憶5</li>",
        "</ul>"
    );
    let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
    let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
    s.replace_range(ul_start..ul_end, mem_li);
    s.into_bytes()
}

fn sheet_with_voice_json_fragment(fragment: Option<&str>) -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    if let Some(frag) = fragment {
        s = s.replace("\"icon\": {", &format!("{frag},\n      \"icon\": {{"));
    }
    s.into_bytes()
}

fn sheet_with_sub_icons_outer_and_inner_meta() -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    let frag = format!(
        r#""subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}","innerMeta":"IN_ALPHA"}},"meta":"ALPHA"}},{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}","innerMeta":"IN_BETA"}},"meta":"BETA"}}]"#
    );
    s = s.replace("\"icon\": {", &format!("{frag},\n      \"icon\": {{"));
    s.into_bytes()
}

#[test]
fn aud_139_recreated_memory_id_consistency_and_unknown_attr_isolation() {
    let dir = unique_temp_dir("aud-139");
    let raw = sheet_with_unknown_memory_a_and_extras();
    let base_path = dir.join("base.html");
    std::fs::write(&base_path, &raw).expect("write base");

    for (case_name, same_body) in [("same-body", true), ("changed-body", false)] {
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.replace_memory_with_placeholder(0).unwrap();
        sess.convert_placeholder_to_normal(0, "mem-B").unwrap();
        if same_body {
            sess.edit_memory_field(0, MemoryField::Title, "旧タイトル")
                .unwrap();
            sess.edit_memory_field(0, MemoryField::Summary, "旧要約")
                .unwrap();
            sess.edit_memory_field(0, MemoryField::Location, "旧場所")
                .unwrap();
            sess.edit_memory_field(0, MemoryField::Intent, "旧意図")
                .unwrap();
            sess.edit_memory_field(0, MemoryField::Outcome, "旧結果")
                .unwrap();
            sess.set_memory_tags(0, vec!["t1".to_owned(), "t2".to_owned()])
                .unwrap();
        } else {
            sess.edit_memory_field(0, MemoryField::Title, "新タイトルB")
                .unwrap();
            sess.set_memory_tags(0, vec!["new-b".to_owned()]).unwrap();
        }

        // Pre-save recovery applied to original sheet.
        let payload = sess.export_recovery_payload();
        let mut recovered =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        recovered
            .apply_recovery_payload(&payload)
            .unwrap_or_else(|e| panic!("{case_name}: apply recovery failed: {e}"));
        assert_eq!(
            recovered.memories()[0].id,
            "mem-B",
            "{case_name}: recovered Session id must be mem-B"
        );
        let rendered_bytes = recovered.render_draft_bytes().unwrap();
        let rendered_sheet = load_character_sheet(rendered_bytes.clone()).unwrap();
        assert_eq!(
            rendered_sheet.memories()[0].record.id,
            "mem-B",
            "{case_name}: rendered sheet id must be mem-B"
        );
        let rendered_txt = String::from_utf8(rendered_bytes).unwrap();
        assert!(
            !rendered_txt.contains("KEEP_A"),
            "{case_name}: old unknown JSON attr KEEP_A must NOT leak onto recreated mem-B"
        );
        assert!(
            !rendered_txt.contains("data-extra=\"HTML_A\""),
            "{case_name}: old unknown HTML attr HTML_A must NOT leak onto recreated mem-B"
        );

        let save1 = dir.join(format!("save1-{case_name}.html"));
        let saved1 = save_to(&mut recovered, &save1);
        let reloaded1 = load_character_sheet(saved1.clone()).unwrap();
        assert_eq!(
            reloaded1.memories()[0].record.id,
            "mem-B",
            "{case_name}: saved sheet id must be mem-B"
        );
        let saved1_txt = String::from_utf8(saved1).unwrap();
        assert!(!saved1_txt.contains("KEEP_A"));
        assert!(!saved1_txt.contains("data-extra=\"HTML_A\""));

        // Save-crossing Undo/Redo + 6<->7 boundary check on the session itself.
        sess.move_memory(0, 7).unwrap();
        let save_moved = dir.join(format!("save-moved-{case_name}.html"));
        let moved_bytes = save_to(&mut sess, &save_moved);
        let moved_sheet = load_character_sheet(moved_bytes.clone()).unwrap();
        assert_eq!(moved_sheet.memories()[7].record.id, "mem-B");
        assert!(moved_sheet.memories()[7].html_li_span.is_none());
        let moved_txt = String::from_utf8(moved_bytes).unwrap();
        assert!(!moved_txt.contains("KEEP_A"));
        assert!(!moved_txt.contains("data-extra=\"HTML_A\""));

        // Undo 6<->7 move back to index 0.
        assert!(sess.undo().unwrap(), "{case_name}: undo move failed");
        assert_eq!(sess.memories()[0].id, "mem-B");
        assert!(sess.redo().unwrap(), "{case_name}: redo move failed");
        assert_eq!(sess.memories()[7].id, "mem-B");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_140_voice_null_empty_string_absent_and_set_roundtrip() {
    let dir = unique_temp_dir("aud-140");
    let cases = [
        (
            "null",
            Some(r#""voiceId": null"#),
            VoiceState::Empty,
            Some(VoiceEmptyKind::Null),
            Some("null"),
        ),
        (
            "empty-str",
            Some(r#""voiceId": """#),
            VoiceState::Empty,
            Some(VoiceEmptyKind::EmptyString),
            Some("\"\""),
        ),
        ("absent", None, VoiceState::Absent, None, None),
        (
            "set",
            Some(r#""voiceId": "voice-orig""#),
            VoiceState::Set("voice-orig".to_owned()),
            None,
            Some("\"voice-orig\""),
        ),
    ];

    for (label, frag, expected_state, expected_empty_kind, expected_token) in cases {
        let raw = sheet_with_voice_json_fragment(frag);
        let base_path = dir.join(format!("base-{label}.html"));
        std::fs::write(&base_path, &raw).unwrap();

        // Sub-case A: set_voice_id("voice-set-1") -> save -> Undo -> recovery -> reload -> Redo
        {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            let gen0 = sess.generation();
            assert_eq!(sess.voice_state(), &expected_state, "{label}/set: initial");
            assert_eq!(
                sess.voice_empty_kind(),
                expected_empty_kind,
                "{label}/set: initial empty_kind"
            );
            sess.set_voice_id("voice-set-1").unwrap();
            assert_eq!(sess.voice_empty_kind(), None, "{label}/set: cleared on set");
            assert!(sess.dirty(), "{label}/set: dirty after set");
            assert!(sess.generation() > gen0, "{label}/set: gen incremented");

            let save1 = dir.join(format!("save-{label}-set.html"));
            let b1 = save_to(&mut sess, &save1);
            assert!(!sess.dirty(), "{label}/set: clean after save");
            let r1 = load_character_sheet(b1).unwrap();
            assert_eq!(r1.voice_state(), &VoiceState::Set("voice-set-1".to_owned()));

            assert!(
                sess.undo().unwrap(),
                "{label}/set: post-save Undo must succeed"
            );
            assert!(sess.dirty(), "{label}/set: dirty after Undo");
            assert_eq!(
                sess.voice_state(),
                &expected_state,
                "{label}/set: undone state"
            );
            assert_eq!(
                sess.voice_empty_kind(),
                expected_empty_kind,
                "{label}/set: undone empty_kind"
            );
            let undone_txt = String::from_utf8(sess.render_draft_bytes().unwrap()).unwrap();
            match expected_token {
                Some(tok) => assert!(
                    undone_txt.contains(&format!("\"voiceId\": {tok}")),
                    "{label}/set: undone rendered JSON must restore exact token {tok}"
                ),
                None => assert!(
                    !undone_txt.contains("\"voiceId\""),
                    "{label}/set: undone rendered JSON must omit voiceId"
                ),
            }

            let mut store = RecoveryStore::open(dir.join(format!("rec-{label}-set"))).unwrap();
            let cp = sess.save_recovery_checkpoint(&mut store).unwrap();
            let mut reopened = Session::open_bytes(
                format!("save-{label}-set.html"),
                std::fs::read(&save1).unwrap(),
                ProcessSaveGate::new(),
            )
            .unwrap();
            reopened
                .apply_recovered_checkpoint(&cp)
                .unwrap_or_else(|e| panic!("{label}/set: recovery after Undo failed: {e}"));
            assert!(reopened.dirty(), "{label}/set: recovered dirty");
            assert_eq!(reopened.voice_state(), &expected_state);
            assert_eq!(
                reopened.voice_empty_kind(),
                expected_empty_kind,
                "{label}/set: recovered empty_kind"
            );
            let rec_txt = String::from_utf8(reopened.render_draft_bytes().unwrap()).unwrap();
            match expected_token {
                Some(tok) => assert!(
                    rec_txt.contains(&format!("\"voiceId\": {tok}")),
                    "{label}/set: recovered JSON must preserve exact token {tok}"
                ),
                None => assert!(!rec_txt.contains("\"voiceId\"")),
            }

            let gen_before_redo = sess.generation();
            assert!(sess.redo().unwrap(), "{label}/set: redo failed");
            assert!(!sess.dirty(), "{label}/set: clean after redo");
            assert!(sess.generation() > gen_before_redo);
            assert_eq!(
                sess.voice_state(),
                &VoiceState::Set("voice-set-1".to_owned())
            );
        }

        // Sub-case B: clear_voice_id() -> save (or no-op for absent) -> Undo -> recovery -> Redo
        {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            let gen0 = sess.generation();
            sess.clear_voice_id().unwrap();
            if expected_state == VoiceState::Absent {
                assert!(!sess.dirty(), "absent/clear must be no-op");
                assert_eq!(sess.generation(), gen0, "absent/clear gen unchanged");
                assert!(!sess.undo().unwrap(), "absent/clear no Undo entry");
                continue;
            }
            assert!(sess.dirty(), "{label}/clear: dirty after clear");
            assert!(sess.generation() > gen0);

            let save1 = dir.join(format!("save-{label}-clear.html"));
            let b1 = save_to(&mut sess, &save1);
            assert!(!sess.dirty());
            assert!(!String::from_utf8(b1).unwrap().contains("\"voiceId\""));

            assert!(
                sess.undo().unwrap(),
                "{label}/clear: post-save Undo must succeed"
            );
            assert!(sess.dirty());
            assert_eq!(sess.voice_state(), &expected_state);
            assert_eq!(
                sess.voice_empty_kind(),
                expected_empty_kind,
                "{label}/clear: undone empty_kind"
            );
            let undone_txt = String::from_utf8(sess.render_draft_bytes().unwrap()).unwrap();
            let tok = expected_token.unwrap();
            assert!(
                undone_txt.contains(&format!("\"voiceId\": {tok}")),
                "{label}/clear: undone JSON must restore exact token {tok}"
            );

            let mut store = RecoveryStore::open(dir.join(format!("rec-{label}-clear"))).unwrap();
            let cp = sess.save_recovery_checkpoint(&mut store).unwrap();
            let mut reopened = Session::open_bytes(
                format!("save-{label}-clear.html"),
                std::fs::read(&save1).unwrap(),
                ProcessSaveGate::new(),
            )
            .unwrap();
            reopened
                .apply_recovered_checkpoint(&cp)
                .unwrap_or_else(|e| panic!("{label}/clear: recovery after Undo failed: {e}"));
            assert_eq!(reopened.voice_state(), &expected_state);
            assert_eq!(
                reopened.voice_empty_kind(),
                expected_empty_kind,
                "{label}/clear: recovered empty_kind"
            );
            let rec_txt = String::from_utf8(reopened.render_draft_bytes().unwrap()).unwrap();
            assert!(
                rec_txt.contains(&format!("\"voiceId\": {tok}")),
                "{label}/clear: recovered JSON must preserve exact token {tok}"
            );

            assert!(sess.redo().unwrap(), "{label}/clear: redo failed");
            assert!(!sess.dirty());
            assert_eq!(sess.voice_state(), &VoiceState::Absent);
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn aud_141_deleted_and_saved_sub_icons_preserve_unknown_outer_and_inner_attrs() {
    let dir = unique_temp_dir("aud-141");
    let iso_dir = dir.join("isolated");
    std::fs::create_dir_all(&iso_dir).unwrap();
    let raw = sheet_with_sub_icons_outer_and_inner_meta();
    let base_path = dir.join("base.html");
    std::fs::write(&base_path, &raw).unwrap();

    let mut sess = Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    sess.remove_sub_icon(1).unwrap();
    sess.remove_sub_icon(0).unwrap();
    let save1 = dir.join("save1.html");
    let b1 = save_to(&mut sess, &save1);
    assert!(
        !String::from_utf8(b1.clone())
            .unwrap()
            .contains("\"subIcons\"")
    );

    // Undo both deletions so ALPHA then BETA are restored on top of save1 baseline.
    assert!(sess.undo().unwrap());
    assert!(sess.undo().unwrap());
    assert_eq!(sess.sub_icons().len(), 2);

    // Save recovery checkpoint BEFORE deleting original base.html & opening save1 in isolation!
    let valid_payload = sess.export_recovery_payload();
    let mut store = RecoveryStore::open(dir.join("recovery")).unwrap();
    let cp = sess.save_recovery_checkpoint(&mut store).unwrap();

    // Save2 from original session after 2x Undo.
    let save2 = dir.join("save2.html");
    let b2 = save_to(&mut sess, &save2);
    let txt2 = String::from_utf8(b2).unwrap();
    let r2 = load_character_sheet(txt2.as_bytes().to_vec()).unwrap();
    assert_eq!(r2.sub_icons().len(), 2);
    assert_eq!(r2.sub_icons()[0].label, "笑顔");
    assert_eq!(r2.sub_icons()[1].label, "笑顔");
    assert_eq!(r2.sub_icons()[0].data_uri, SAMPLE_WEBP_URI);
    assert_eq!(r2.sub_icons()[1].data_uri, SAMPLE_WEBP_URI);
    let a2 = txt2
        .find(r#""meta":"ALPHA""#)
        .expect("save2 must keep ALPHA");
    let b2p = txt2.find(r#""meta":"BETA""#).expect("save2 must keep BETA");
    assert!(a2 < b2p, "save2 order ALPHA < BETA");
    let ia2 = txt2
        .find(r#""innerMeta":"IN_ALPHA""#)
        .expect("save2 must keep IN_ALPHA");
    let ib2 = txt2
        .find(r#""innerMeta":"IN_BETA""#)
        .expect("save2 must keep IN_BETA");
    assert!(ia2 < ib2, "save2 inner order IN_ALPHA < IN_BETA");

    // Copy save1 to isolated dir with original base.html deleted, apply recovery, save3!
    let iso_save1 = iso_dir.join("save1.html");
    std::fs::copy(&save1, &iso_save1).unwrap();
    std::fs::remove_file(&base_path).unwrap();
    let mut reopened =
        Session::open_file(&iso_save1, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    reopened
        .apply_recovered_checkpoint(&cp)
        .expect("recover subIcons onto save1 without base.html");
    let save3 = iso_dir.join("save3.html");
    let b3 = save_to(&mut reopened, &save3);
    let txt3 = String::from_utf8(b3).unwrap();
    let a3 = txt3
        .find(r#""meta":"ALPHA""#)
        .expect("save3 must keep ALPHA");
    let b3p = txt3.find(r#""meta":"BETA""#).expect("save3 must keep BETA");
    assert!(a3 < b3p, "save3 order ALPHA < BETA");
    let ia3 = txt3
        .find(r#""innerMeta":"IN_ALPHA""#)
        .expect("save3 must keep IN_ALPHA");
    let ib3 = txt3
        .find(r#""innerMeta":"IN_BETA""#)
        .expect("save3 must keep IN_BETA");
    assert!(ia3 < ib3, "save3 inner order IN_ALPHA < IN_BETA");

    // Label edit after recovery still keeps ALPHA / IN_ALPHA!
    reopened.edit_sub_icon_label(0, "編集笑顔").unwrap();
    let edited_txt = String::from_utf8(reopened.render_draft_bytes().unwrap()).unwrap();
    assert!(edited_txt.contains(r#""label":"編集笑顔""#));
    assert!(edited_txt.contains(r#""meta":"ALPHA""#));
    assert!(edited_txt.contains(r#""innerMeta":"IN_ALPHA""#));

    // Also verify edit label -> recover -> delete -> save -> Undo -> recover keeps BOTH edited label and unknown attrs.
    let base_edit_path = dir.join("base-edit.html");
    std::fs::write(&base_edit_path, &raw).unwrap();
    let mut edit_sess =
        Session::open_file(&base_edit_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    edit_sess.edit_sub_icon_label(0, "改称笑顔").unwrap();
    let edit_payload = edit_sess.export_recovery_payload();
    let mut rec_edit =
        Session::open_file(&base_edit_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    rec_edit.apply_recovery_payload(&edit_payload).unwrap();
    assert_eq!(rec_edit.sub_icons()[0].label, "改称笑顔");
    rec_edit.remove_sub_icon(1).unwrap();
    rec_edit.remove_sub_icon(0).unwrap();
    let save_del = dir.join("save-del-edited.html");
    let del_bytes = save_to(&mut rec_edit, &save_del);
    assert!(rec_edit.undo().unwrap());
    assert!(rec_edit.undo().unwrap());
    assert_eq!(rec_edit.sub_icons()[0].label, "改称笑顔");
    let post_undo_payload = rec_edit.export_recovery_payload();
    let mut rec_post_undo =
        Session::open_bytes("save-del-edited.html", del_bytes, ProcessSaveGate::new()).unwrap();
    rec_post_undo
        .apply_recovery_payload(&post_undo_payload)
        .expect("recover edited label + unknown attrs after delete/save/undo");
    assert_eq!(rec_post_undo.sub_icons()[0].label, "改称笑顔");
    let post_undo_txt = String::from_utf8(rec_post_undo.render_draft_bytes().unwrap()).unwrap();
    assert!(
        post_undo_txt.contains(r#""label":"改称笑顔""#),
        "recovered JSON must keep edited label"
    );
    assert!(
        post_undo_txt.contains(r#""meta":"ALPHA""#)
            && post_undo_txt.contains(r#""innerMeta":"IN_ALPHA""#),
        "recovered JSON must keep ALPHA and IN_ALPHA"
    );

    // Reject corrupted/script-unsafe/duplicate-key/mismatched raw_object_json atomically.
    let mut guard_sess =
        Session::open_file(&iso_save1, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    guard_sess.edit_name("保持").unwrap();
    let g0 = guard_sess.generation();
    let d0 = guard_sess.dirty();
    let bad_raw_cases = [
        (
            "raw_lt",
            format!(
                r#"{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}","x":"<script>"}},"meta":"ALPHA"}}"#
            ),
        ),
        (
            "dup_key",
            format!(
                r#"{{"label":"笑顔","label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}}}}"#
            ),
        ),
        (
            "label_mismatch",
            format!(
                r#"{{"label":"別名","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}}}}"#
            ),
        ),
        (
            "uri_mismatch",
            format!(
                r#"{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI_2}"}}}}"#
            ),
        ),
    ];
    for (case_label, bad_raw) in bad_raw_cases {
        let encoded_bad = json_quote(&bad_raw);
        let mutated: String = valid_payload
            .lines()
            .map(|l| {
                if l.starts_with("sub_icon.0.raw_object_json=") {
                    format!("sub_icon.0.raw_object_json={encoded_bad}")
                } else {
                    l.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            guard_sess.apply_recovery_payload(&mutated).is_err(),
            "{case_label}: invalid raw_object_json MUST be rejected"
        );
        assert_eq!(guard_sess.generation(), g0, "{case_label}: gen mutated");
        assert_eq!(guard_sess.dirty(), d0, "{case_label}: dirty mutated");
        assert_eq!(guard_sess.name_value(), Some("保持"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_142_recovery_reference_integrity_and_semantic_output_parity() {
    let raw = rich_pipe_and_optional_html(true, true, false, false, false);
    let mut sess = Session::open_bytes("ref.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    let valid_payload = sess.export_recovery_payload();

    // Edit one field so live session has non-trivial Undo/dirty/generation state to verify invariance.
    sess.edit_name("保持名").unwrap();
    let snap_gen = sess.generation();
    let snap_dirty = sess.dirty();
    let snap_name = sess.name_value().map(str::to_owned);

    // 1. Partially omitted memory.*.source_index (present on 0, removed on 1)
    let partial_mem_src = valid_payload
        .lines()
        .filter(|l| *l != "memory.1.source_index=1")
        .collect::<Vec<_>>()
        .join("\n");
    // 2. Partially omitted sub_icon.*.source_index (present on 0, removed on 1)
    let partial_icon_src = valid_payload
        .lines()
        .filter(|l| *l != "sub_icon.1.source_index=1")
        .collect::<Vec<_>>()
        .join("\n");
    // 3. All omitted sub_icon.*.source_index while sub_icons.present=true
    let missing_all_icon_src = valid_payload
        .lines()
        .filter(|l| !l.starts_with("sub_icon.") || !l.contains(".source_index="))
        .collect::<Vec<_>>()
        .join("\n");
    // 4. Existing sub_icon.0.source_index=0 paired with DIFFERENT valid WebP data_uri
    let mismatched_icon_uri = valid_payload.replace(
        &format!("sub_icon.0.data_uri=\"{SAMPLE_WEBP_URI}\""),
        &format!("sub_icon.0.data_uri=\"{SAMPLE_WEBP_URI_2}\""),
    );
    // 5. Existing normal memory.0.source_index=0 paired with DIFFERENT normal id
    let mismatched_mem_id =
        valid_payload.replace("memory.0.id=\"mem-pipe\"", "memory.0.id=\"mem-WRONG\"");
    // 6. Existing normal memory.0.source_index=0 paired with placeholder=true
    let mismatched_mem_placeholder = valid_payload
        .replace("memory.0.placeholder=false", "memory.0.placeholder=true")
        .replace("memory.0.id=\"mem-pipe\"", "memory.0.id=\"\"")
        .replace("memory.0.title=\"pipe\"", "memory.0.title=\"\"");
    // 7. Existing sub_icon.0.source_index=0 carrying contradictory raw_object_json
    let stray_raw_obj_json = json_quote(&format!(
        r#"{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}}}}"#
    ));
    let stray_raw_on_existing_icon =
        format!("{valid_payload}\nsub_icon.0.raw_object_json={stray_raw_obj_json}");

    for (label, bad) in [
        ("partial_mem_src", &partial_mem_src),
        ("partial_icon_src", &partial_icon_src),
        ("missing_all_icon_src", &missing_all_icon_src),
        ("mismatched_icon_uri", &mismatched_icon_uri),
        ("mismatched_mem_id", &mismatched_mem_id),
        ("mismatched_mem_placeholder", &mismatched_mem_placeholder),
        ("stray_raw_on_existing_icon", &stray_raw_on_existing_icon),
    ] {
        assert!(
            sess.apply_recovery_payload(bad).is_err(),
            "{label}: contradictory/partial recovery payload MUST be rejected"
        );
        assert_eq!(sess.generation(), snap_gen, "{label}: generation mutated");
        assert_eq!(sess.dirty(), snap_dirty, "{label}: dirty mutated");
        assert_eq!(
            sess.name_value().map(str::to_owned),
            snap_name,
            "{label}: name mutated"
        );
    }

    // Legacy compatibility: ALL memory.*.source_index omitted (sub_icons keeps explicit source_index).
    let legacy_all_mem_omitted = valid_payload
        .lines()
        .filter(|l| !l.starts_with("memory.") || !l.contains(".source_index="))
        .collect::<Vec<_>>()
        .join("\n");
    let mut legacy_sess =
        Session::open_bytes("ref.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    legacy_sess
        .apply_recovery_payload(&legacy_all_mem_omitted)
        .expect("legacy all-omitted memory.*.source_index must remain accepted");
    assert_eq!(legacy_sess.memories()[0].id, "mem-pipe");

    // Explicit source_index=null for intentional replacement (new icon URI) MUST succeed & match output!
    let intentional_replace = valid_payload
        .replace("sub_icon.0.source_index=0", "sub_icon.0.source_index=null")
        .replace(
            &format!("sub_icon.0.data_uri=\"{SAMPLE_WEBP_URI}\""),
            &format!("sub_icon.0.data_uri=\"{SAMPLE_WEBP_URI_2}\""),
        );
    let mut rep_sess =
        Session::open_bytes("ref.html", raw.clone(), ProcessSaveGate::new()).unwrap();
    rep_sess
        .apply_recovery_payload(&intentional_replace)
        .expect("explicit source_index=null replacement must succeed");
    assert_eq!(rep_sess.sub_icons()[0].data_uri, SAMPLE_WEBP_URI_2);
    let rep_reloaded = load_character_sheet(rep_sess.render_draft_bytes().unwrap()).unwrap();
    assert_eq!(rep_reloaded.sub_icons()[0].data_uri, SAMPLE_WEBP_URI_2);
}

fn sheet_with_unknown_memory_a_and_j() -> Vec<u8> {
    let mut s = String::from_utf8(sheet_with_unknown_memory_a_and_extras()).unwrap();
    s = s.replace(
        r#"{"id":"mem-7","title":"記憶7","summary":"s7","location":"l7","intent":"i7","outcome":"o7","tags":[],"isPlaceholder":false}"#,
        r#"{"id":"mem-7","title":"記憶7","summary":"s7","location":"l7","intent":"i7","outcome":"o7","tags":[],"isPlaceholder":false,"customKeep":"KEEP_J"}"#,
    );
    s.into_bytes()
}

fn sheet_with_sub_icon_fragment(sub_icons_json_frag: Option<&str>) -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    if let Some(frag) = sub_icons_json_frag {
        s = s.replace("\"icon\": {", &format!("{frag},\n      \"icon\": {{"));
    }
    s.into_bytes()
}

#[test]
fn aud_143_deleted_and_saved_memory_preserves_unknown_json_html_and_tag_encoding() {
    let dir = unique_temp_dir("aud-143");
    let iso_dir = dir.join("isolated");
    std::fs::create_dir_all(&iso_dir).unwrap();
    let raw = sheet_with_unknown_memory_a_and_j();

    // (a) Delete mem-A -> save1 -> Undo -> save2 & isolated recovery onto save1 (original deleted) -> save3
    {
        let base_path = dir.join("base-a.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.remove_memory(0).unwrap();
        let save1 = dir.join("save1-a.html");
        let b1 = save_to(&mut sess, &save1);
        assert!(
            !String::from_utf8(b1.clone()).unwrap().contains("KEEP_A"),
            "save1 must not contain deleted KEEP_A"
        );

        assert!(sess.undo().unwrap(), "undo delete mem-A");
        let cp_payload = sess.export_recovery_payload();
        let save2 = dir.join("save2-a.html");
        let b2 = save_to(&mut sess, &save2);
        let txt2 = String::from_utf8(b2.clone()).unwrap();
        assert!(
            txt2.contains(r#""customKeep":"KEEP_A""#),
            "save2 must restore unknown JSON attr KEEP_A"
        );
        assert!(
            txt2.contains(r#"data-extra="HTML_A""#),
            "save2 must restore unknown HTML attr HTML_A"
        );
        assert!(
            txt2.contains(r#"data-memory-tags="t1|t2""#),
            "save2 must preserve ADR 0012 pipe tag encoding"
        );
        let r2 = load_character_sheet(b2).unwrap();
        assert_eq!(r2.memories()[0].record.id, "mem-A");
        assert_eq!(r2.memories()[0].record.tags, vec!["t1", "t2"]);

        let iso_save1 = iso_dir.join("save1-a.html");
        std::fs::copy(&save1, &iso_save1).unwrap();
        std::fs::remove_file(&base_path).unwrap();
        let mut rec =
            Session::open_file(&iso_save1, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        rec.apply_recovery_payload(&cp_payload)
            .expect("apply recovery onto save1 without base.html");
        let save3 = iso_dir.join("save3-a.html");
        let b3 = save_to(&mut rec, &save3);
        let txt3 = String::from_utf8(b3).unwrap();
        assert!(
            txt3.contains(r#""customKeep":"KEEP_A""#),
            "save3 must restore KEEP_A"
        );
        assert!(
            txt3.contains(r#"data-extra="HTML_A""#),
            "save3 must restore HTML_A"
        );
        assert!(
            txt3.contains(r#"data-memory-tags="t1|t2""#),
            "save3 must preserve pipe tag encoding"
        );
    }

    // (b) Normal -> placeholder -> save -> Undo -> save & recovery
    {
        let base_path = dir.join("base-b.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.replace_memory_with_placeholder(0).unwrap();
        let save1 = dir.join("save1-b.html");
        let b1 = save_to(&mut sess, &save1);
        assert!(sess.undo().unwrap());
        let cp = sess.export_recovery_payload();
        let b2 = save_to(&mut sess, &dir.join("save2-b.html"));
        let txt2 = String::from_utf8(b2).unwrap();
        assert!(
            txt2.contains(r#""customKeep":"KEEP_A""#)
                && txt2.contains(r#"data-extra="HTML_A""#)
                && txt2.contains(r#"data-memory-tags="t1|t2""#),
            "b/save2 must restore KEEP_A, HTML_A, pipe tags"
        );
        let mut rec = Session::open_bytes("save1-b.html", b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp).unwrap();
        let rtxt = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(
            rtxt.contains(r#""customKeep":"KEEP_A""#)
                && rtxt.contains(r#"data-extra="HTML_A""#)
                && rtxt.contains(r#"data-memory-tags="t1|t2""#),
            "b/rec must restore KEEP_A, HTML_A, pipe tags"
        );
    }

    // (c) Normal mem-A -> placeholder -> mem-B (identical body/tags) -> save_b -> 2x Undo -> save & recovery -> 2x Redo -> save
    {
        let base_path = dir.join("base-c.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.replace_memory_with_placeholder(0).unwrap();
        sess.convert_placeholder_to_normal(0, "mem-B").unwrap();
        sess.edit_memory_field(0, MemoryField::Title, "旧タイトル")
            .unwrap();
        sess.edit_memory_field(0, MemoryField::Summary, "旧要約")
            .unwrap();
        sess.edit_memory_field(0, MemoryField::Location, "旧場所")
            .unwrap();
        sess.edit_memory_field(0, MemoryField::Intent, "旧意図")
            .unwrap();
        sess.edit_memory_field(0, MemoryField::Outcome, "旧結果")
            .unwrap();
        sess.set_memory_tags(0, vec!["t1".to_owned(), "t2".to_owned()])
            .unwrap();

        let save_b = dir.join("save-b-c.html");
        let bb = save_to(&mut sess, &save_b);
        let btxt = String::from_utf8(bb.clone()).unwrap();
        assert!(!btxt.contains("KEEP_A"), "mem-B must NOT inherit KEEP_A");
        assert!(
            !btxt.contains(r#"data-extra="HTML_A""#),
            "mem-B must NOT inherit HTML_A"
        );

        while sess.memories()[0].id != "mem-A" {
            assert!(sess.undo().unwrap());
        }
        let cp_a = sess.export_recovery_payload();
        let ba = save_to(&mut sess, &dir.join("save-a-c.html"));
        let atxt = String::from_utf8(ba).unwrap();
        assert!(
            atxt.contains(r#""customKeep":"KEEP_A""#)
                && atxt.contains(r#"data-extra="HTML_A""#)
                && atxt.contains(r#"data-memory-tags="t1|t2""#),
            "c/undo to mem-A must restore KEEP_A, HTML_A, pipe tags"
        );
        let mut rec = Session::open_bytes("save-b-c.html", bb, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp_a).unwrap();
        let rtxt = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(
            rtxt.contains(r#""customKeep":"KEEP_A""#)
                && rtxt.contains(r#"data-extra="HTML_A""#)
                && rtxt.contains(r#"data-memory-tags="t1|t2""#),
            "c/rec to mem-A must restore KEEP_A, HTML_A, pipe tags"
        );

        while sess.redo().unwrap() {}
        let br = save_to(&mut sess, &dir.join("save-redo-c.html"));
        let redotxt = String::from_utf8(br).unwrap();
        assert_eq!(sess.memories()[0].id, "mem-B");
        assert!(
            !redotxt.contains("KEEP_A"),
            "redo mem-B must NOT get KEEP_A"
        );
        assert!(
            !redotxt.contains(r#"data-extra="HTML_A""#),
            "redo mem-B must NOT get HTML_A"
        );
    }

    // (d) 6<->7 boundary: move mem-A to index 7 -> save -> Undo -> save & recovery; delete mem-7 (KEEP_J) -> save -> Undo -> save & recovery
    {
        let base_path = dir.join("base-d.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.move_memory(0, 7).unwrap();
        let b_moved = save_to(&mut sess, &dir.join("save-moved-d.html"));
        let mtxt = String::from_utf8(b_moved.clone()).unwrap();
        assert!(mtxt.contains(r#""customKeep":"KEEP_A""#));
        assert!(!mtxt.contains(r#"data-extra="HTML_A""#));

        assert!(sess.undo().unwrap());
        let cp_back = sess.export_recovery_payload();
        let b_back = save_to(&mut sess, &dir.join("save-back-d.html"));
        let back_txt = String::from_utf8(b_back).unwrap();
        assert!(
            back_txt.contains(r#""customKeep":"KEEP_A""#)
                && back_txt.contains(r#"data-extra="HTML_A""#)
                && back_txt.contains(r#"data-memory-tags="t1|t2""#),
            "d/undo 6<->7 move must restore KEEP_A, HTML_A, pipe tags"
        );
        let mut rec =
            Session::open_bytes("save-moved-d.html", b_moved, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp_back).unwrap();
        let rtxt = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(
            rtxt.contains(r#""customKeep":"KEEP_A""#)
                && rtxt.contains(r#"data-extra="HTML_A""#)
                && rtxt.contains(r#"data-memory-tags="t1|t2""#),
            "d/rec 6<->7 move must restore KEEP_A, HTML_A, pipe tags"
        );

        sess.remove_memory(7).unwrap();
        let b_del_j = save_to(&mut sess, &dir.join("save-del-j.html"));
        assert!(
            !String::from_utf8(b_del_j.clone())
                .unwrap()
                .contains("KEEP_J")
        );
        assert!(sess.undo().unwrap());
        let cp_j = sess.export_recovery_payload();
        let b_res_j = save_to(&mut sess, &dir.join("save-res-j.html"));
        assert!(
            String::from_utf8(b_res_j)
                .unwrap()
                .contains(r#""customKeep":"KEEP_J""#),
            "d/undo delete JSON-only mem-7 must restore KEEP_J"
        );
        let mut rec_j =
            Session::open_bytes("save-del-j.html", b_del_j, ProcessSaveGate::new()).unwrap();
        rec_j.apply_recovery_payload(&cp_j).unwrap();
        assert!(
            String::from_utf8(rec_j.render_draft_bytes().unwrap())
                .unwrap()
                .contains(r#""customKeep":"KEEP_J""#),
            "d/rec delete JSON-only mem-7 must restore KEEP_J"
        );
    }

    // (e) Security & bounds negative checks for memory raw_object_json / extra_attrs (AUD-143)
    {
        let base_path = dir.join("base-sec.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.remove_memory(0).unwrap();
        let save1_bytes = save_to(&mut sess, &dir.join("save1-sec.html"));
        assert!(sess.undo().unwrap());
        let valid_cp = sess.export_recovery_payload();
        assert!(valid_cp.contains("memory.0.raw_object_json="));
        assert!(valid_cp.contains("memory.0.tag_encoding=pipe"));

        let mut guard = Session::open_bytes(
            "save1-sec.html",
            save1_bytes.clone(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        guard.edit_name("保護名").unwrap();
        let g0 = guard.generation();
        let d0 = guard.dirty();

        let replace_line = |payload: &str, prefix: &str, new_line: &str| -> String {
            payload
                .lines()
                .map(|l| {
                    if l.starts_with(prefix) {
                        new_line.to_owned()
                    } else {
                        l.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        let raw_script = format!(
            "memory.0.raw_object_json={}",
            json_quote(
                r#"{"id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false,"x":"<script>"}"#
            )
        );
        let dup_key_raw = format!(
            "memory.0.raw_object_json={}",
            json_quote(
                r#"{"id":"mem-A","id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false}"#
            )
        );
        let mismatch_raw = format!(
            "memory.0.raw_object_json={}",
            json_quote(
                r#"{"id":"mem-A","title":"改ざん","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false}"#
            )
        );
        let big_pad = "a".repeat(260 * 1024);
        let oversize_raw = format!(
            "memory.0.raw_object_json={}",
            json_quote(&format!(
                r#"{{"id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false,"pad":"{big_pad}"}}"#
            ))
        );
        let neg_raw_cases = [
            (
                "raw_script",
                replace_line(&valid_cp, "memory.0.raw_object_json=", &raw_script),
            ),
            (
                "dup_key",
                replace_line(&valid_cp, "memory.0.raw_object_json=", &dup_key_raw),
            ),
            (
                "field_mismatch",
                replace_line(&valid_cp, "memory.0.raw_object_json=", &mismatch_raw),
            ),
            (
                "oversize_256k",
                replace_line(&valid_cp, "memory.0.raw_object_json=", &oversize_raw),
            ),
            (
                "raw_on_existing_source",
                format!(
                    "{}\nmemory.1.raw_object_json={}",
                    valid_cp,
                    json_quote(
                        r#"{"id":"mem-1","title":"記憶1","summary":"s1","location":"l1","intent":"i1","outcome":"o1","tags":[],"isPlaceholder":false}"#
                    )
                ),
            ),
            (
                "unsafe_onclick",
                replace_line(
                    &valid_cp,
                    "memory.0.extra_attr.0.name=",
                    r#"memory.0.extra_attr.0.name="onclick""#,
                ),
            ),
            (
                "reserved_data_memory_id",
                replace_line(
                    &valid_cp,
                    "memory.0.extra_attr.0.name=",
                    r#"memory.0.extra_attr.0.name="data-memory-id""#,
                ),
            ),
            (
                "invalid_attr_space",
                replace_line(
                    &valid_cp,
                    "memory.0.extra_attr.0.name=",
                    r#"memory.0.extra_attr.0.name="a b""#,
                ),
            ),
            (
                "extra_attrs_over_32",
                replace_line(
                    &valid_cp,
                    "memory.0.extra_attrs.count=",
                    "memory.0.extra_attrs.count=33",
                ),
            ),
            (
                "dup_extra_attr_name",
                format!(
                    "{}\nmemory.0.extra_attr.1.name=\"data-extra\"\nmemory.0.extra_attr.1.value=\"dup\"",
                    replace_line(
                        &valid_cp,
                        "memory.0.extra_attrs.count=",
                        "memory.0.extra_attrs.count=2"
                    )
                ),
            ),
        ];
        for (lbl, bad) in neg_raw_cases {
            assert!(
                guard.apply_recovery_payload(&bad).is_err(),
                "aud_143/{lbl}: must reject invalid payload atomically"
            );
            assert_eq!(guard.generation(), g0, "aud_143/{lbl}: gen mutated");
            assert_eq!(guard.dirty(), d0, "aud_143/{lbl}: dirty mutated");
            assert_eq!(
                guard.name_value(),
                Some("保護名"),
                "aud_143/{lbl}: name mutated"
            );
        }

        // Safe extra attr value containing HTML-special chars MUST be escaped in emitted HTML.
        let special_val = "\"<script>&'";
        let escaped_cp = replace_line(
            &valid_cp,
            "memory.0.extra_attr.0.value=",
            &format!("memory.0.extra_attr.0.value={}", json_quote(special_val)),
        );
        let mut ok_rec =
            Session::open_bytes("save1-sec.html", save1_bytes, ProcessSaveGate::new()).unwrap();
        ok_rec.apply_recovery_payload(&escaped_cp).unwrap();
        let out_html = String::from_utf8(ok_rec.render_draft_bytes().unwrap()).unwrap();
        assert!(
            out_html.contains("data-extra=\"&quot;&lt;script&gt;&amp;&#x27;\""),
            "safe extra attr value must be HTML-attr escaped"
        );
        assert!(
            !out_html.contains("data-extra=\"\"<script>"),
            "raw HTML injection must never appear"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_144_sub_icon_character_compatibility_and_script_safe_preservation() {
    let dir = unique_temp_dir("aud-144");
    let emoji10 = "😀".repeat(10); // 10 chars, 20 UTF-16
    let emoji11 = "😀".repeat(11); // 11 chars, 22 UTF-16 (loadable by chars().count()<=20)

    let cases: [(&str, String, &str, Option<&str>); 6] = [
        (
            "raw-amp-and-lt-gt",
            format!(
                r#""subIcons": [{{"label":"喜び&驚き","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"note":"A&B<tag>C>D"}}]"#
            ),
            "喜び&驚き",
            Some("A&B<tag>C>D"),
        ),
        (
            "json-escaped",
            format!(
                r#""subIcons": [{{"label":"喜\u0026\"\\驚","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"note":"x\u0026y"}}]"#
            ),
            "喜&\"\\驚",
            Some("x&y"),
        ),
        (
            "empty-label",
            format!(
                r#""subIcons": [{{"label":"","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"E"}}]"#
            ),
            "",
            Some("E"),
        ),
        (
            "ws-label",
            format!(
                r#""subIcons": [{{"label":"   ","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"WS"}}]"#
            ),
            "   ",
            Some("WS"),
        ),
        (
            "emoji11-loadable",
            format!(
                r#""subIcons": [{{"label":"{emoji11}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"E11"}}]"#
            ),
            &emoji11,
            Some("E11"),
        ),
        (
            "emoji10-boundary",
            format!(
                r#""subIcons": [{{"label":"{emoji10}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"E10"}}]"#
            ),
            &emoji10,
            Some("E10"),
        ),
    ];

    for (name, frag, expected_label, expected_note) in cases {
        let raw = sheet_with_sub_icon_fragment(Some(&frag));
        let base_path = dir.join(format!("base-{name}.html"));
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        assert_eq!(
            sess.sub_icons()[0].label,
            expected_label,
            "{name}: initial load must succeed"
        );

        sess.remove_sub_icon(0).unwrap();
        let save1 = dir.join(format!("save1-{name}.html"));
        let b1 = save_to(&mut sess, &save1);
        assert!(sess.undo().unwrap(), "{name}: undo after delete");
        let cp = sess.export_recovery_payload();
        let b2 = save_to(&mut sess, &dir.join(format!("save2-{name}.html")));
        let r2 = load_character_sheet(b2.clone()).unwrap();
        assert_eq!(r2.sub_icons().len(), 1, "{name}: save2 count");
        assert_eq!(
            r2.sub_icons()[0].label,
            expected_label,
            "{name}: save2 label"
        );
        let script2_slice = String::from_utf8(b2).unwrap();
        let s_start = script2_slice
            .find("<script id=\"character-sheet-data\"")
            .unwrap();
        let s_end = script2_slice[s_start..].find("</script>").unwrap() + s_start;
        let json2 = &script2_slice[s_start..s_end];
        assert!(
            !json2.contains("喜び&驚き") && !json2.contains("A&B<tag>C>D"),
            "{name}: emitted script JSON must escape raw <, >, &"
        );
        if let Some(note) = expected_note {
            let escaped_note =
                String::from_utf8(sheet_core::encode_script_safe_json_string(note)).unwrap();
            assert!(
                json2.contains(&escaped_note),
                "{name}: save2 must preserve script-safe unknown attr {escaped_note} (got {json2})"
            );
        }

        let mut rec =
            Session::open_bytes(format!("save1-{name}.html"), b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp)
            .unwrap_or_else(|e| panic!("{name}: recovery failed: {e}"));
        let r3 = load_character_sheet(rec.render_draft_bytes().unwrap()).unwrap();
        assert_eq!(r3.sub_icons()[0].label, expected_label, "{name}: rec label");
    }

    // Negative security checks on recovery `sub_icon.0.raw_object_json` (AUD-144).
    {
        let raw_valid = sheet_with_sub_icon_fragment(Some(&format!(
            r#""subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"S"}}]"#
        )));
        let base_p = dir.join("base-sec-144.html");
        std::fs::write(&base_p, &raw_valid).unwrap();
        let mut s = Session::open_file(&base_p, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        s.remove_sub_icon(0).unwrap();
        let b1 = save_to(&mut s, &dir.join("save1-sec-144.html"));
        assert!(s.undo().unwrap());
        let valid_cp = s.export_recovery_payload();
        let mut g = Session::open_bytes("save1-sec-144.html", b1, ProcessSaveGate::new()).unwrap();
        g.edit_name("保護名144").unwrap();
        let g0 = g.generation();
        let d0 = g.dirty();
        for (lbl, bad_json) in [
            ("invalid_json", "{not-json".to_owned()),
            (
                "dup_key",
                format!(
                    r#"{{"label":"笑顔","label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}}}}"#
                ),
            ),
            (
                "uri_mismatch",
                format!(
                    r#"{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI_2}"}}}}"#
                ),
            ),
            (
                "raw_script_close",
                format!(
                    r#"{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}","x":"</script>"}}}}"#
                ),
            ),
        ] {
            let mutated = valid_cp
                .lines()
                .map(|l| {
                    if l.starts_with("sub_icon.0.raw_object_json=") {
                        format!("sub_icon.0.raw_object_json={}", json_quote(&bad_json))
                    } else {
                        l.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                g.apply_recovery_payload(&mutated).is_err(),
                "aud_144/{lbl}: must reject invalid raw_object_json"
            );
            assert_eq!(g.generation(), g0, "aud_144/{lbl}: gen mutated");
            assert_eq!(g.dirty(), d0, "aud_144/{lbl}: dirty mutated");
            assert_eq!(g.name_value(), Some("保護名144"));
        }
    }

    // New/edited inputs keep strict 20 UTF-16 & non-blank rules.
    let mut sess = Session::open_bytes("new.html", blank_html(), ProcessSaveGate::new()).unwrap();
    assert!(
        sess.add_sub_icon(SubIconInfo {
            label: "喜び&驚き".to_owned(),
            data_uri: SAMPLE_WEBP_URI.to_owned(),
        })
        .is_ok()
    );
    assert!(
        sess.add_sub_icon(SubIconInfo {
            label: emoji10.clone(),
            data_uri: SAMPLE_WEBP_URI.to_owned(),
        })
        .is_ok()
    );
    for bad_lbl in ["", "   ", emoji11.as_str(), &format!("{emoji10}a")] {
        assert!(
            sess.add_sub_icon(SubIconInfo {
                label: bad_lbl.to_owned(),
                data_uri: SAMPLE_WEBP_URI.to_owned(),
            })
            .is_err(),
            "new add_sub_icon must reject invalid label {bad_lbl:?}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_145_empty_sub_icons_array_vs_absent_key_roundtrip() {
    let dir = unique_temp_dir("aud-145");
    let one_icon_frag = format!(
        r#""subIcons": [{{"label":"笑顔","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}}}}]"#
    );
    let cases = [
        ("absent", None, false, 0usize),
        ("empty-array", Some(r#""subIcons": []"#), true, 0usize),
        ("one-icon", Some(one_icon_frag.as_str()), true, 1usize),
    ];

    for (label, frag, expected_has_key, expected_len) in cases {
        let raw = sheet_with_sub_icon_fragment(frag);
        let base_path = dir.join(format!("base-{label}.html"));
        std::fs::write(&base_path, &raw).unwrap();

        // 1. Unchanged save preserves exact key existence & bytes.
        {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            let b0 = save_to(&mut sess, &dir.join(format!("unchanged-{label}.html")));
            assert_eq!(b0, raw, "{label}: unchanged save byte-for-byte");
            let r0 = load_character_sheet(b0).unwrap();
            assert_eq!(
                r0.has_sub_icons_key(),
                expected_has_key,
                "{label}: unchanged has_key"
            );
            assert_eq!(r0.sub_icons().len(), expected_len, "{label}: unchanged len");
        }

        // 2. add_sub_icon -> save1 -> Undo -> recovery -> save2 -> Redo -> save3
        {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            sess.add_sub_icon(SubIconInfo {
                label: "追加".to_owned(),
                data_uri: SAMPLE_WEBP_URI_2.to_owned(),
            })
            .unwrap();
            let save1 = dir.join(format!("add-save1-{label}.html"));
            let b1 = save_to(&mut sess, &save1);
            assert_eq!(
                load_character_sheet(b1.clone()).unwrap().sub_icons().len(),
                expected_len + 1
            );

            assert!(sess.undo().unwrap(), "{label}/add: undo");
            assert!(sess.dirty(), "{label}/add: dirty after undo");
            assert_eq!(
                sess.has_sub_icons_key(),
                expected_has_key,
                "{label}/add: Session::has_sub_icons_key after undo"
            );
            let cp = sess.export_recovery_payload();
            let b2 = save_to(&mut sess, &dir.join(format!("add-save2-{label}.html")));
            let r2 = load_character_sheet(b2).unwrap();
            assert_eq!(
                r2.has_sub_icons_key(),
                expected_has_key,
                "{label}/add: save2 after undo must preserve has_sub_icons_key={expected_has_key}"
            );
            assert_eq!(r2.sub_icons().len(), expected_len);
            assert!(!sess.dirty());

            let mut rec = Session::open_bytes(
                format!("add-save1-{label}.html"),
                b1,
                ProcessSaveGate::new(),
            )
            .unwrap();
            rec.apply_recovery_payload(&cp)
                .unwrap_or_else(|e| panic!("{label}/add: recovery failed: {e}"));
            assert_eq!(
                rec.has_sub_icons_key(),
                expected_has_key,
                "{label}/add: recovered Session::has_sub_icons_key"
            );
            let rrec = load_character_sheet(rec.render_draft_bytes().unwrap()).unwrap();
            assert_eq!(
                rrec.has_sub_icons_key(),
                expected_has_key,
                "{label}/add: recovery must preserve has_sub_icons_key={expected_has_key}"
            );
            assert_eq!(rrec.sub_icons().len(), expected_len);

            assert!(sess.redo().unwrap(), "{label}/add: redo");
            let b3 = save_to(&mut sess, &dir.join(format!("add-save3-{label}.html")));
            assert_eq!(
                load_character_sheet(b3).unwrap().sub_icons().len(),
                expected_len + 1
            );
        }

        // 3. Explicit delete-all (`remove_sub_icon` or `set_sub_icons(vec![])`) -> save -> Undo -> save
        if expected_len == 1 {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            sess.remove_sub_icon(0).unwrap();
            let b1 = save_to(&mut sess, &dir.join(format!("del-save1-{label}.html")));
            assert!(!load_character_sheet(b1).unwrap().has_sub_icons_key());
            assert!(sess.undo().unwrap());
            let b2 = save_to(&mut sess, &dir.join(format!("del-save2-{label}.html")));
            let r2 = load_character_sheet(b2).unwrap();
            assert!(r2.has_sub_icons_key());
            assert_eq!(r2.sub_icons().len(), 1);
        } else if expected_has_key {
            let mut sess =
                Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
            let gen0 = sess.generation();
            sess.set_sub_icons(Vec::new()).unwrap();
            assert!(
                sess.dirty(),
                "empty-array: explicit set_sub_icons([]) must remove key"
            );
            assert!(sess.generation() > gen0);
            let b1 = save_to(&mut sess, &dir.join("del-save1-empty.html"));
            assert!(!load_character_sheet(b1).unwrap().has_sub_icons_key());
            assert!(sess.undo().unwrap());
            let b2 = save_to(&mut sess, &dir.join("del-save2-empty.html"));
            let r2 = load_character_sheet(b2).unwrap();
            assert!(
                r2.has_sub_icons_key(),
                "empty-array: undo explicit delete-all must restore empty array key"
            );
            assert!(r2.sub_icons().is_empty());
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_146_sub_icon_legacy_label_edit_save_undo_recovery_and_parity() {
    let dir = unique_temp_dir("aud-146");
    let emoji10 = "😀".repeat(10); // 10 chars, 20 UTF-16
    let emoji11 = "😀".repeat(11); // 11 chars, 22 UTF-16 (loadable by chars().count()<=20)
    let emoji10_plus_a = format!("{emoji10}a"); // 11 chars, 21 UTF-16 (loadable)

    let cases: [(&str, String, &str); 6] = [
        (
            "empty",
            format!(
                r#""subIcons": [{{"label":"","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            "",
        ),
        (
            "whitespace",
            format!(
                r#""subIcons": [{{"label":"   ","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            "   ",
        ),
        (
            "emoji11",
            format!(
                r#""subIcons": [{{"label":"{emoji11}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            &emoji11,
        ),
        (
            "emoji10-plus-a",
            format!(
                r#""subIcons": [{{"label":"{emoji10_plus_a}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            &emoji10_plus_a,
        ),
        (
            "amp-label",
            format!(
                r#""subIcons": [{{"label":"喜び&驚き","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            "喜び&驚き",
        ),
        (
            "normal-jp",
            format!(
                r#""subIcons": [{{"label":"通常ラベル","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
            ),
            "通常ラベル",
        ),
    ];

    for (name, frag, expected_label) in cases {
        let raw = sheet_with_sub_icon_fragment(Some(&frag));
        let base_path = dir.join(format!("base-{name}.html"));
        std::fs::write(&base_path, &raw).unwrap();

        // 1. Load original sheet
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        assert_eq!(sess.sub_icons()[0].label, expected_label, "{name}: load");

        // 2. Edit label to a valid new label
        sess.edit_sub_icon_label(0, "編集後ラベル")
            .unwrap_or_else(|e| panic!("{name}: edit_sub_icon_label failed: {e}"));
        assert_eq!(sess.sub_icons()[0].label, "編集後ラベル");

        // 3. Save (save1)
        let save1 = dir.join(format!("save1-{name}.html"));
        let b1 = save_to(&mut sess, &save1);
        assert_eq!(
            load_character_sheet(b1.clone()).unwrap().sub_icons()[0].label,
            "編集後ラベル"
        );

        // 4. Undo to restore original label
        let undo_res = sess.undo();
        assert!(
            matches!(undo_res, Ok(true)),
            "{name}: undo after label edit must restore original label (got {undo_res:?})"
        );
        assert_eq!(
            sess.sub_icons()[0].label,
            expected_label,
            "{name}: restored label after undo"
        );
        assert_eq!(
            sess.sub_icons()[0].data_uri,
            SAMPLE_WEBP_URI,
            "{name}: restored data_uri after undo"
        );

        // 5. Export recovery checkpoint
        let cp = sess.export_recovery_payload();

        // 6. Recover onto save1 fresh
        let mut rec =
            Session::open_bytes(format!("save1-{name}.html"), b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp)
            .unwrap_or_else(|e| panic!("{name}: recovery onto save1 failed: {e}"));
        assert_eq!(
            rec.sub_icons()[0].label,
            expected_label,
            "{name}: recovered label"
        );
        assert_eq!(rec.sub_icons()[0].data_uri, SAMPLE_WEBP_URI);

        // 7. Re-save & reload (both original session and recovered session)
        let b2 = save_to(&mut sess, &dir.join(format!("save2-{name}.html")));
        let r2 = load_character_sheet(b2.clone()).unwrap();
        assert_eq!(
            r2.sub_icons()[0].label,
            expected_label,
            "{name}: save2 label"
        );
        assert_eq!(r2.sub_icons()[0].data_uri, SAMPLE_WEBP_URI);
        let txt2 = String::from_utf8(b2).unwrap();
        assert!(
            txt2.contains(r#""meta":"M_ORIG""#),
            "{name}: save2 must preserve unknown meta M_ORIG"
        );
        let s_start = txt2.find("<script id=\"character-sheet-data\"").unwrap();
        let s_end = txt2[s_start..].find("</script>").unwrap() + s_start;
        assert!(
            !txt2[s_start..s_end].contains("喜び&驚き"),
            "{name}: script JSON must escape raw &"
        );

        let b_rec = rec.render_draft_bytes().unwrap();
        let r_rec = load_character_sheet(b_rec.clone()).unwrap();
        assert_eq!(
            r_rec.sub_icons()[0].label,
            expected_label,
            "{name}: recovery rendered label"
        );
        assert!(
            String::from_utf8(b_rec)
                .unwrap()
                .contains(r#""meta":"M_ORIG""#),
            "{name}: recovery rendered output must preserve M_ORIG"
        );

        // 8. Redo back to edited label
        assert!(sess.redo().unwrap(), "{name}: redo to edited label");
        assert_eq!(sess.sub_icons()[0].label, "編集後ラベル");
        let b3 = save_to(&mut sess, &dir.join(format!("save3-{name}.html")));
        assert_eq!(
            load_character_sheet(b3).unwrap().sub_icons()[0].label,
            "編集後ラベル"
        );
    }

    // Combined: same-name + same-image + reorder + label edit + save + Undo + recovery + Redo
    {
        let frag = format!(
            r#""subIcons": [{{"label":"{emoji11}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"ALPHA"}},{{"label":"{emoji11}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"BETA"}}]"#
        );
        let raw = sheet_with_sub_icon_fragment(Some(&frag));
        let base_path = dir.join("base-combo.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.reorder_sub_icons(vec![1, 0]).unwrap();
        sess.edit_sub_icon_label(0, "編集後").unwrap();
        let b1 = save_to(&mut sess, &dir.join("save1-combo.html"));
        let t1 = String::from_utf8(b1.clone()).unwrap();
        assert!(
            t1.find("BETA").unwrap() < t1.find("ALPHA").unwrap(),
            "combo/save1 order must be BETA then ALPHA"
        );
        assert!(sess.undo().unwrap(), "combo: undo label edit");
        let cp = sess.export_recovery_payload();
        let mut rec = Session::open_bytes("save1-combo.html", b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp)
            .expect("combo: recovery must restore legacy label after reorder");
        assert_eq!(rec.sub_icons()[0].label, emoji11);
        assert_eq!(rec.sub_icons()[1].label, emoji11);
        let trec = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(
            trec.find("BETA").unwrap() < trec.find("ALPHA").unwrap(),
            "combo/rec must preserve BETA before ALPHA"
        );
        assert!(sess.undo().unwrap(), "combo: undo reorder");
        let b2 = save_to(&mut sess, &dir.join("save2-combo.html"));
        let t2 = String::from_utf8(b2).unwrap();
        assert!(
            t2.find("ALPHA").unwrap() < t2.find("BETA").unwrap(),
            "combo/save2 must restore ALPHA before BETA"
        );
        assert!(sess.redo().unwrap(), "combo: redo reorder");
        assert!(sess.redo().unwrap(), "combo: redo label edit");
        assert_eq!(sess.sub_icons()[0].label, "編集後");
        assert_eq!(sess.sub_icons()[1].label, emoji11);
    }

    // New-input strictness MUST remain unchanged.
    {
        let mut sess =
            Session::open_bytes("strict.html", blank_html(), ProcessSaveGate::new()).unwrap();
        sess.add_sub_icon(SubIconInfo {
            label: "有効".to_owned(),
            data_uri: SAMPLE_WEBP_URI.to_owned(),
        })
        .unwrap();
        let g0 = sess.generation();
        for bad in ["", "   ", emoji11.as_str(), emoji10_plus_a.as_str()] {
            assert!(
                sess.add_sub_icon(SubIconInfo {
                    label: bad.to_owned(),
                    data_uri: SAMPLE_WEBP_URI.to_owned(),
                })
                .is_err(),
                "add_sub_icon must reject {bad:?}"
            );
            assert!(
                sess.edit_sub_icon_label(0, bad).is_err(),
                "edit_sub_icon_label must reject {bad:?}"
            );
            assert!(
                sess.set_sub_icons(vec![SubIconInfo {
                    label: bad.to_owned(),
                    data_uri: SAMPLE_WEBP_URI.to_owned(),
                }])
                .is_err(),
                "set_sub_icons must reject {bad:?}"
            );
        }
        assert_eq!(sess.generation(), g0);
    }

    // Negative recovery tests (AUD-146): never weaken validation for untrusted payloads.
    {
        let frag = format!(
            r#""subIcons": [{{"label":"{emoji11}","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"M_ORIG"}}]"#
        );
        let raw = sheet_with_sub_icon_fragment(Some(&frag));
        let base_path = dir.join("base-neg146.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.edit_sub_icon_label(0, "編集後ラベル").unwrap();
        let b1 = save_to(&mut sess, &dir.join("save1-neg146.html"));
        assert!(sess.undo().unwrap());
        let valid_cp = sess.export_recovery_payload();
        assert!(
            valid_cp.contains("sub_icon.0.legacy_label_restore=true"),
            "checkpoint must emit legacy_label_restore=true for legacy Undo restoration"
        );

        let mut guard =
            Session::open_bytes("save1-neg146.html", b1, ProcessSaveGate::new()).unwrap();
        guard.edit_name("保護146").unwrap();
        let g0 = guard.generation();
        let d0 = guard.dirty();

        let without_flag = valid_cp
            .lines()
            .filter(|l| *l != "sub_icon.0.legacy_label_restore=true")
            .collect::<Vec<_>>()
            .join("\n");
        let flag_false = valid_cp.replace(
            "sub_icon.0.legacy_label_restore=true",
            "sub_icon.0.legacy_label_restore=false",
        );
        let flag_invalid = valid_cp.replace(
            "sub_icon.0.legacy_label_restore=true",
            "sub_icon.0.legacy_label_restore=maybe",
        );
        let flag_on_new =
            valid_cp.replace("sub_icon.0.source_index=0", "sub_icon.0.source_index=null");
        let char21 = "😀".repeat(21);
        let flag_with_21_chars = valid_cp.replace(
            &format!("sub_icon.0.label={}", json_quote(&emoji11)),
            &format!("sub_icon.0.label={}", json_quote(&char21)),
        );
        for (lbl, bad_cp) in [
            ("missing_flag_for_emoji11", without_flag),
            ("flag_false", flag_false),
            ("flag_invalid", flag_invalid),
            ("flag_on_null_source", flag_on_new),
            ("flag_with_21_chars", flag_with_21_chars),
        ] {
            assert!(
                guard.apply_recovery_payload(&bad_cp).is_err(),
                "aud_146/{lbl}: tampered recovery MUST be rejected"
            );
            assert_eq!(guard.generation(), g0, "aud_146/{lbl}: gen mutated");
            assert_eq!(guard.dirty(), d0, "aud_146/{lbl}: dirty mutated");
            assert_eq!(guard.name_value(), Some("保護146"));
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn sheet_with_custom_mem0(mem0_json: &str, mem0_extra_html_attrs: &str) -> Vec<u8> {
    let mut s = String::from_utf8(blank_html()).unwrap();
    let mut mems = vec![mem0_json.to_owned()];
    for i in 1..8 {
        mems.push(format!(
            r#"{{"id":"mem-{i}","title":"記憶{i}","summary":"s{i}","location":"l{i}","intent":"i{i}","outcome":"o{i}","tags":[],"isPlaceholder":false}}"#
        ));
    }
    s = s.replace(
        "\"memories\": []",
        &format!("\"memories\": [{}]", mems.join(",\n      ")),
    );
    let mut lis = vec![format!(
        r#"<li data-memory-id="mem-A" data-memory-title="旧タイトル" data-memory-summary="旧要約" data-memory-location="旧場所" data-memory-intent="旧意図" data-memory-outcome="旧結果" data-memory-tags="t1|t2"{mem0_extra_html_attrs}>旧タイトル</li>"#
    )];
    for i in 1..6 {
        lis.push(format!(
            r#"<li data-memory-id="mem-{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags="">記憶{i}</li>"#
        ));
    }
    let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
    let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
    s.replace_range(
        ul_start..ul_end,
        &format!(
            "<ul id=\"memories-value\" class=\"item-list grid\">{}</ul>",
            lis.join("")
        ),
    );
    s.into_bytes()
}

fn normal_mem0_json() -> String {
    r#"{"id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false,"customKeep":"KEEP_A"}"#.to_owned()
}

fn mem0_json_with_exact_bytes(target_bytes: usize) -> String {
    let prefix = r#"{"id":"mem-A","title":"旧タイトル","summary":"旧要約","location":"旧場所","intent":"旧意図","outcome":"旧結果","tags":["t1","t2"],"isPlaceholder":false,"pad":""#;
    let suffix = r#""}"#;
    let pad_len = target_bytes
        .checked_sub(prefix.len() + suffix.len())
        .expect("target too small");
    let out = format!("{prefix}{}{suffix}", "x".repeat(pad_len));
    assert_eq!(out.len(), target_bytes);
    out
}

#[test]
fn aud_147_memory_html_and_json_preservation_bounds_and_loss_prevention() {
    let dir = unique_temp_dir("aud-147");
    let base_mem0 = normal_mem0_json();

    // 1. Safe unknown HTML attrs: 31 and 32 MUST preserve all attrs across delete/save/undo/recovery.
    for count in [31usize, 32usize] {
        let extra = (0..count)
            .map(|i| format!(r#" data-x{i}="V{i}""#))
            .collect::<String>();
        let raw = sheet_with_custom_mem0(&base_mem0, &extra);
        let sheet = load_character_sheet(raw.clone()).unwrap();
        let pres = sheet
            .memory_html_preservation(0)
            .unwrap_or_else(|| panic!("count={count}: must be preservable"));
        assert_eq!(pres.extra_attrs.len(), count);
        let base_path = dir.join(format!("cnt-{count}.html"));
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.remove_memory(0).unwrap();
        let b1 = save_to(&mut sess, &dir.join(format!("cnt-{count}-s1.html")));
        assert!(sess.undo().unwrap());
        let cp = sess.export_recovery_payload();
        let b2 = save_to(&mut sess, &dir.join(format!("cnt-{count}-s2.html")));
        let txt2 = String::from_utf8(b2).unwrap();
        assert!(
            txt2.contains(&format!(r#"data-x{}="V{}""#, count - 1, count - 1)),
            "count={count}: last attr must survive"
        );
        let mut rec = Session::open_bytes("s1.html", b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp).unwrap();
        let trec = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(trec.contains(&format!(r#"data-x{}="V{}""#, count - 1, count - 1)));
    }

    // 2. Attr value bytes: 8191, 8192 preservable; attr name bytes: 127, 128 preservable.
    for vlen in [8191usize, 8192usize] {
        let extra = format!(r#" data-big="{}""#, "v".repeat(vlen));
        let raw = sheet_with_custom_mem0(&base_mem0, &extra);
        let sheet = load_character_sheet(raw).unwrap();
        let pres = sheet
            .memory_html_preservation(0)
            .unwrap_or_else(|| panic!("vlen={vlen}: must be preservable"));
        assert_eq!(pres.extra_attrs[0].1.len(), vlen);
    }
    for nlen in [127usize, 128usize] {
        let aname = format!("d{}", "n".repeat(nlen - 1));
        let extra = format!(r#" {aname}="OK""#);
        let raw = sheet_with_custom_mem0(&base_mem0, &extra);
        let sheet = load_character_sheet(raw).unwrap();
        let pres = sheet
            .memory_html_preservation(0)
            .unwrap_or_else(|| panic!("nlen={nlen}: must be preservable"));
        assert_eq!(pres.extra_attrs[0].0, aname);
    }

    // 3. Memory JSON size around 256 KiB (262,144 B): 262,143 and 262,144 preservable.
    for jlen in [262_143usize, 262_144usize] {
        let mem0 = mem0_json_with_exact_bytes(jlen);
        let raw = sheet_with_custom_mem0(&mem0, r#" data-extra="OK""#);
        let base_path = dir.join(format!("jlen-{jlen}.html"));
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.remove_memory(0).unwrap();
        let b1 = save_to(&mut sess, &dir.join(format!("jlen-{jlen}-s1.html")));
        assert!(sess.undo().unwrap());
        let cp = sess.export_recovery_payload();
        let mut rec = Session::open_bytes("s1.html", b1, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp)
            .unwrap_or_else(|e| panic!("jlen={jlen}: recovery failed: {e}"));
        assert_eq!(rec.memories()[0].id, "mem-A");
    }

    // 4. HTML special chars in unknown attr value: preservable, decoded, and escaped safely.
    {
        let extra = r#" data-special="&quot;&lt;script&gt;&amp;&#x27;""#;
        let raw = sheet_with_custom_mem0(&base_mem0, extra);
        let sheet = load_character_sheet(raw.clone()).unwrap();
        let pres = sheet
            .memory_html_preservation(0)
            .expect("special chars attr must be preservable");
        assert_eq!(pres.extra_attrs[0].1, "\"<script>&'");
        let base_path = dir.join("special-147.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        sess.move_memory(0, 7).unwrap();
        let b_moved = save_to(&mut sess, &dir.join("special-moved.html"));
        assert!(sess.undo().unwrap());
        let cp = sess.export_recovery_payload();
        let b_back = save_to(&mut sess, &dir.join("special-back.html"));
        let t_back = String::from_utf8(b_back).unwrap();
        assert!(t_back.contains("data-special=\"&quot;&lt;script&gt;&amp;&#x27;\""));
        let mut rec =
            Session::open_bytes("special-moved.html", b_moved, ProcessSaveGate::new()).unwrap();
        rec.apply_recovery_payload(&cp).unwrap();
        let trec = String::from_utf8(rec.render_draft_bytes().unwrap()).unwrap();
        assert!(trec.contains("data-special=\"&quot;&lt;script&gt;&amp;&#x27;\""));
        assert!(!trec.contains("data-special=\"\"<script>"));
    }

    // 5. Unpreservable boundary cases MUST NOT silently drop attributes on destructive edit!
    let attr33 = (0..33)
        .map(|i| format!(r#" data-x{i}="V{i}""#))
        .collect::<String>();
    let val8193 = format!(r#" data-big="{}""#, "v".repeat(8193));
    let name129 = format!(r#" d{}="OK""#, "n".repeat(128));
    let json262145 = mem0_json_with_exact_bytes(262_145);
    let unpreservable_cases: [(&str, String, String, bool, &str); 8] = [
        ("33-attrs", base_mem0.clone(), attr33, true, "count"),
        ("8193-val", base_mem0.clone(), val8193, true, "val_len"),
        ("129-name", base_mem0.clone(), name129, true, "name_len"),
        (
            "262145-json",
            json262145,
            r#" data-extra="OK""#.to_owned(),
            true,
            "raw_json",
        ),
        (
            "dangerous-onclick",
            base_mem0.clone(),
            r#" onclick="alert(1)""#.to_owned(),
            true,
            "unsafe",
        ),
        (
            "dangerous-href",
            base_mem0.clone(),
            r#" href="javascript:void(0)""#.to_owned(),
            true,
            "unsafe",
        ),
        (
            "duplicate-attr",
            base_mem0.clone(),
            r#" data-dup="1" data-dup="2""#.to_owned(),
            true,
            "dup",
        ),
        (
            "duplicate-reserved-attr-same-val",
            base_mem0.clone(),
            r#" data-memory-title="旧タイトル""#.to_owned(),
            true,
            "dup",
        ),
    ];

    for (label, mem0, extra, is_html_unpreservable, expected_issue_kind) in unpreservable_cases {
        let raw = sheet_with_custom_mem0(&mem0, &extra);
        let sheet = load_character_sheet(raw.clone()).unwrap();
        let report = sheet.memory_preservation_report(0);
        assert!(
            matches!(report, MemoryPreservationReport::Unpreservable { .. }),
            "{label}: expected Unpreservable report, got {report:?}"
        );
        let issues = report.issues();
        let matched = match expected_issue_kind {
            "count" => issues.iter().any(|i| {
                matches!(
                    i,
                    MemoryPreservationIssue::ExtraAttrCountExceeded { count: 33, max: 32 }
                )
            }),
            "val_len" => issues.iter().any(|i| {
                matches!(
                    i,
                    MemoryPreservationIssue::ExtraAttrValueTooLong {
                        value_len: 8193,
                        max: 8192
                    }
                )
            }),
            "name_len" => issues.iter().any(|i| {
                matches!(
                    i,
                    MemoryPreservationIssue::ExtraAttrNameTooLong {
                        name_len: 129,
                        max: 128
                    }
                )
            }),
            "raw_json" => issues
                .iter()
                .any(|i| matches!(i, MemoryPreservationIssue::RawJsonSizeExceeded { .. })),
            "unsafe" => issues.iter().any(|i| {
                matches!(
                    i,
                    MemoryPreservationIssue::UnsafeOrDisallowedHtmlAttr { .. }
                )
            }),
            "dup" => issues
                .iter()
                .any(|i| matches!(i, MemoryPreservationIssue::DuplicateHtmlAttr { .. })),
            _ => false,
        };
        assert!(matched, "{label}: unexpected issues {issues:?}");
        assert!(
            sheet.memory_html_preservation(0).is_none(),
            "{label}: unpreservable memory must not return silently truncated preservation"
        );
        let base_path = dir.join(format!("unp-{label}.html"));
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Unpreservable { .. })
        ));
        let g0 = sess.generation();
        let d0 = sess.dirty();

        // Destructive edits on unpreservable memory MUST be refused without mutating Session.
        assert!(
            sess.remove_memory(0).is_err(),
            "{label}: remove_memory(0) must be rejected to prevent silent data loss"
        );
        assert_eq!(sess.generation(), g0, "{label}: gen mutated on remove");
        assert_eq!(sess.dirty(), d0, "{label}: dirty mutated on remove");
        assert!(
            sess.replace_memory_with_placeholder(0).is_err(),
            "{label}: replace_memory_with_placeholder(0) must be rejected"
        );
        assert_eq!(sess.generation(), g0, "{label}: gen mutated on replace");
        assert_eq!(sess.dirty(), d0, "{label}: dirty mutated on replace");

        if is_html_unpreservable {
            // Crossing 6 <-> 7 boundary (moving out of HTML slots 0..6) MUST be rejected.
            assert!(
                sess.move_memory(0, 6).is_err(),
                "{label}: move_memory(0, 6) must be rejected to prevent HTML attr loss"
            );
            assert_eq!(sess.generation(), g0, "{label}: gen mutated on move(0,6)");

            // Moving WITHIN HTML slots 0..6 keeps original <li> attrs verbatim.
            sess.move_memory(0, 1).unwrap();
            let b_in = sess.render_draft_bytes().unwrap();
            let t_in = String::from_utf8(b_in).unwrap();
            assert!(
                t_in.contains(extra.trim()),
                "{label}: in-HTML move(0,1) must preserve raw <li> attrs verbatim"
            );
            assert!(sess.undo().unwrap());
        }

        // Tampered recovery attempting to delete unpreservable mem-A MUST be rejected atomically.
        let del_cp_sess =
            Session::open_bytes("empty.html", blank_html(), ProcessSaveGate::new()).unwrap();
        let bad_del_cp = del_cp_sess.export_recovery_payload();
        let g_before_rec = sess.generation();
        assert!(
            sess.apply_recovery_payload(&bad_del_cp).is_err(),
            "{label}: recovery payload deleting unpreservable memory must be rejected"
        );
        assert_eq!(
            sess.generation(),
            g_before_rec,
            "{label}: gen mutated on bad recovery"
        );

        // Non-destructive edits on unrelated section remain ALLOWED.
        sess.edit_name("別区画").unwrap();
        if label == "duplicate-reserved-attr-same-val" {
            // Canonical attr appears twice so patching Title fails closed during render/save.
            let b_name_only = save_to(&mut sess, &dir.join(format!("unp-{label}-name.html")));
            assert_eq!(
                load_character_sheet(b_name_only).unwrap().name_value(),
                Some("別区画")
            );
            sess.edit_memory_field(0, MemoryField::Title, "更新後")
                .unwrap();
            let err = sess.render_draft_bytes();
            assert!(
                err.is_err(),
                "duplicate canonical attr must fail closed when patching Title"
            );
        } else {
            sess.edit_memory_field(0, MemoryField::Title, "更新後")
                .unwrap();
            let b_out = save_to(&mut sess, &dir.join(format!("unp-{label}-out.html")));
            assert_eq!(
                load_character_sheet(b_out).unwrap().name_value(),
                Some("別区画")
            );
        }
    }

    // 6. Indirect push guard: HTML-unpreservable item at slot 5 pushed to slot 6 by move_memory(6, 0).
    {
        let mut s = String::from_utf8(blank_html()).unwrap();
        let mut mems = Vec::new();
        for i in 0..8 {
            mems.push(format!(
                r#"{{"id":"mem-{i}","title":"記憶{i}","summary":"s{i}","location":"l{i}","intent":"i{i}","outcome":"o{i}","tags":[],"isPlaceholder":false}}"#
            ));
        }
        s = s.replace(
            "\"memories\": []",
            &format!("\"memories\": [{}]", mems.join(",\n      ")),
        );
        let mut lis = Vec::new();
        for i in 0..6 {
            let extra = if i == 5 { r#" onclick="alert(1)""# } else { "" };
            lis.push(format!(
                r#"<li data-memory-id="mem-{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags=""{extra}>記憶{i}</li>"#
            ));
        }
        let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
        let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
        s.replace_range(
            ul_start..ul_end,
            &format!(
                "<ul id=\"memories-value\" class=\"item-list grid\">{}</ul>",
                lis.join("")
            ),
        );
        let mut sess =
            Session::open_bytes("indirect-push.html", s.into_bytes(), ProcessSaveGate::new())
                .unwrap();
        let g0 = sess.generation();
        assert!(
            sess.move_memory(6, 0).is_err(),
            "indirect push of HTML-unpreservable slot 5 -> 6 MUST be rejected"
        );
        assert_eq!(sess.generation(), g0);
    }

    // 7. Duplicate reserved attr with mismatched value is already rejected as read-only by diagnose_memories.
    {
        let raw = sheet_with_custom_mem0(&base_mem0, r#" data-memory-title="dup""#);
        let sheet = load_character_sheet(raw).unwrap();
        assert!(!sheet.is_section_editable(sheet_core::SectionName::Memories));
        assert!(sheet.memories().is_empty());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_147_oversize_json_boundary_move_and_shared_eligibility() {
    let dir = unique_temp_dir("aud-147-oversize");
    let build_sheet_with_mem_at = |target_slot: usize, mem_json: &str, extra_html: &str| {
        let mut s = String::from_utf8(blank_html()).unwrap();
        let mut mems = Vec::new();
        for i in 0..8 {
            if i == target_slot {
                mems.push(mem_json.to_owned());
            } else {
                mems.push(format!(
                    r#"{{"id":"mem-{i}","title":"記憶{i}","summary":"s{i}","location":"l{i}","intent":"i{i}","outcome":"o{i}","tags":[],"isPlaceholder":false}}"#
                ));
            }
        }
        s = s.replace(
            "\"memories\": []",
            &format!("\"memories\": [{}]", mems.join(",\n      ")),
        );
        let mut lis = Vec::new();
        for i in 0..6 {
            if i == target_slot {
                lis.push(format!(
                    r#"<li data-memory-id="mem-A" data-memory-title="旧タイトル" data-memory-summary="旧要約" data-memory-location="旧場所" data-memory-intent="旧意図" data-memory-outcome="旧結果" data-memory-tags="t1|t2"{extra_html}>旧タイトル</li>"#
                ));
            } else {
                lis.push(format!(
                    r#"<li data-memory-id="mem-{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags="">記憶{i}</li>"#
                ));
            }
        }
        let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
        let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
        s.replace_range(
            ul_start..ul_end,
            &format!(
                "<ul id=\"memories-value\" class=\"item-list grid\">{}</ul>",
                lis.join("")
            ),
        );
        s.into_bytes()
    };

    // 0. Exact boundary: 262,143 and 262,144 B stay preservable and allow 6 <-> 7 boundary move.
    for jlen in [262_143usize, 262_144usize] {
        let mem = mem0_json_with_exact_bytes(jlen);
        let raw = build_sheet_with_mem_at(0, &mem, r#" data-extra="OK""#);
        let mut sess =
            Session::open_bytes(format!("ok-{jlen}.html"), raw, ProcessSaveGate::new()).unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Preservable(Some(_)))
        ));
        assert!(sess.can_move_memory(0, 6).is_ok());
        assert!(sess.can_remove_memory(0).is_ok());
        assert!(sess.can_replace_memory_with_placeholder(0).is_ok());
        sess.move_memory(0, 6).unwrap();
        assert!(sess.undo().unwrap());
        let txt = String::from_utf8(sess.render_draft_bytes().unwrap()).unwrap();
        assert!(txt.contains(r#"data-extra="OK""#));
        assert!(txt.contains(r#"data-memory-tags="t1|t2""#));
    }

    // 1. Direct move_memory(0, 6) on 262,145 B JSON with safe data-extra="OK" + pipe tags + unknown JSON key.
    {
        let json262145 = mem0_json_with_exact_bytes(262_145);
        assert!(json262145.contains("\"pad\":\""));
        let raw = build_sheet_with_mem_at(0, &json262145, r#" data-extra="OK""#);
        let base_path = dir.join("direct-262145.html");
        std::fs::write(&base_path, &raw).unwrap();
        let mut sess =
            Session::open_file(&base_path, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Unpreservable { .. })
        ));
        assert!(sess.can_remove_memory(0).is_err());
        assert!(sess.can_replace_memory_with_placeholder(0).is_err());
        assert!(sess.can_move_memory(0, 6).is_err());
        assert!(sess.can_move_memory(0, 1).is_ok());
        let g0 = sess.generation();
        let d0 = sess.dirty();
        let rendered0 = sess.render_draft_bytes().unwrap();

        assert!(sess.move_memory(0, 6).is_err());
        assert_eq!(sess.generation(), g0);
        assert_eq!(sess.dirty(), d0);
        assert!(!sess.undo().unwrap());
        assert_eq!(sess.render_draft_bytes().unwrap(), rendered0);
        assert!(sess.remove_memory(0).is_err());
        assert!(sess.replace_memory_with_placeholder(0).is_err());
        assert_eq!(sess.generation(), g0);
        assert_eq!(sess.dirty(), d0);

        // Moving WITHIN HTML slots 0..6 stays allowed and preserves attrs + pipe tags verbatim.
        sess.move_memory(0, 1).unwrap();
        let in_html = String::from_utf8(sess.render_draft_bytes().unwrap()).unwrap();
        assert!(in_html.contains(r#"data-extra="OK""#));
        assert!(in_html.contains(r#"data-memory-tags="t1|t2""#));
        assert!(sess.undo().unwrap());

        // Unrelated memories and sections remain editable, and source file stays untouched.
        assert!(sess.can_remove_memory(1).is_ok());
        sess.edit_name("別区画編集OK").unwrap();
        sess.edit_memory_field(1, MemoryField::Title, "他記憶更新")
            .unwrap();
        let out_path = dir.join("direct-262145-other.html");
        let saved = save_to(&mut sess, &out_path);
        let saved_txt = String::from_utf8(saved).unwrap();
        assert!(saved_txt.contains(r#"data-extra="OK""#));
        assert!(saved_txt.contains(r#"data-memory-tags="t1|t2""#));
        assert_eq!(std::fs::read(&base_path).unwrap(), raw);
    }

    // 2. Indirect push: 262,145 B at slot 5 pushed to slot 6 by move_memory(6, 0).
    {
        let json262145 = mem0_json_with_exact_bytes(262_145);
        let raw = build_sheet_with_mem_at(5, &json262145, r#" data-extra="OK""#);
        let mut sess =
            Session::open_bytes("indirect-262145.html", raw, ProcessSaveGate::new()).unwrap();
        let g0 = sess.generation();
        let d0 = sess.dirty();
        let rendered0 = sess.render_draft_bytes().unwrap();
        assert!(sess.can_move_memory(6, 0).is_err());
        assert!(
            sess.move_memory(6, 0).is_err(),
            "indirect push of 262,145 B memory (slot 5 -> 6) MUST be rejected"
        );
        assert_eq!(sess.generation(), g0);
        assert_eq!(sess.dirty(), d0);
        assert!(!sess.undo().unwrap());
        assert_eq!(sess.render_draft_bytes().unwrap(), rendered0);
    }

    // 3. JSON-only slot (>= 6) with 262,145 B can still reorder within 6.. and accept non-destructive edit.
    {
        let json262145 = mem0_json_with_exact_bytes(262_145);
        let raw = build_sheet_with_mem_at(6, &json262145, "");
        let mut sess =
            Session::open_bytes("json-only-262145.html", raw, ProcessSaveGate::new()).unwrap();
        assert!(matches!(
            sess.memory_preservation_report(6),
            Some(MemoryPreservationReport::Unpreservable { .. })
        ));
        assert!(sess.can_remove_memory(6).is_err());
        assert!(sess.can_move_memory(6, 7).is_ok());
        sess.move_memory(6, 7).unwrap();
        sess.edit_memory_field(7, MemoryField::Title, "JSON枠編集")
            .unwrap();
        let rendered = sess.render_draft_bytes().unwrap();
        let reloaded = load_character_sheet(rendered).unwrap();
        assert_eq!(reloaded.memories()[7].record.title, "JSON枠編集");
    }

    // 4. SSSE-DRAFT-2 recovery boundary move: source_index=0 moved to slot 6.
    {
        let json262145 = mem0_json_with_exact_bytes(262_145);
        let raw = build_sheet_with_mem_at(0, &json262145, r#" data-extra="OK""#);
        let donor =
            Session::open_bytes("donor-262145.html", raw.clone(), ProcessSaveGate::new()).unwrap();
        let mut rec =
            Session::open_bytes("target-262145.html", raw, ProcessSaveGate::new()).unwrap();
        let cp = donor.export_recovery_payload();
        // Rewrite memory indices so source_index=0 lands at index 6 (crosses 6 <-> 7).
        let mut lines: Vec<String> = cp.lines().map(ToOwned::to_owned).collect();
        let mut slot_blocks: Vec<Vec<String>> = vec![Vec::new(); 8];
        let mut other_lines = Vec::new();
        for line in lines.drain(..) {
            if let Some(rest) = line.strip_prefix("memory.")
                && let Some((idx_s, suffix)) = rest.split_once('.')
                && let Ok(idx) = idx_s.parse::<usize>()
                && idx < 8
            {
                slot_blocks[idx].push(suffix.to_owned());
            } else {
                other_lines.push(line);
            }
        }
        let moved_block = slot_blocks.remove(0);
        slot_blocks.insert(6, moved_block);
        let mut forged = other_lines;
        for (new_idx, block) in slot_blocks.iter().enumerate() {
            for suffix in block {
                forged.push(format!("memory.{new_idx}.{suffix}"));
            }
        }
        let forged_cp = forged.join("\n");
        let g0 = rec.generation();
        let d0 = rec.dirty();
        let rendered0 = rec.render_draft_bytes().unwrap();
        assert!(
            rec.apply_recovery_payload(&forged_cp).is_err(),
            "SSSE-DRAFT-2 recovery moving 262,145 B memory from slot 0 to 6 MUST be rejected"
        );
        assert_eq!(rec.generation(), g0);
        assert_eq!(rec.dirty(), d0);
        assert_eq!(rec.render_draft_bytes().unwrap(), rendered0);
    }

    // 5. Live-edited JSON overflow: 262,140 B baseline -> edit Summary past 262,144 B -> Undo restores eligibility.
    {
        let json262140 = mem0_json_with_exact_bytes(262_140);
        let raw = build_sheet_with_mem_at(0, &json262140, r#" data-extra="OK""#);
        let mut sess =
            Session::open_bytes("live-overflow.html", raw, ProcessSaveGate::new()).unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Preservable(_))
        ));
        assert!(sess.can_move_memory(0, 6).is_ok());
        sess.edit_memory_field(0, MemoryField::Summary, "旧要約XXXXXXXX")
            .unwrap();
        let live_report = sess.memory_preservation_report(0);
        assert!(
            matches!(
                live_report,
                Some(MemoryPreservationReport::Unpreservable { .. })
            ),
            "live-edited JSON crossing 262,144 B MUST report Unpreservable, got {live_report:?}"
        );
        assert!(sess.can_move_memory(0, 6).is_err());
        assert!(sess.can_remove_memory(0).is_err());
        assert!(sess.can_replace_memory_with_placeholder(0).is_err());
        let g1 = sess.generation();
        assert!(
            sess.move_memory(0, 6).is_err(),
            "live-edited overflow memory MUST refuse move_memory(0, 6)"
        );
        assert!(sess.remove_memory(0).is_err());
        assert!(sess.replace_memory_with_placeholder(0).is_err());
        assert_eq!(sess.generation(), g1);

        // Undo brings JSON back to 262,140 B -> Preservable and boundary move allowed again.
        assert!(sess.undo().unwrap());
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Preservable(_))
        ));
        assert!(sess.can_move_memory(0, 6).is_ok());
        sess.move_memory(0, 6).unwrap();
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn is_valid_memory_id_v230(id: &str) -> bool {
    // Contract: ^memory_[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}_\d{4}-\d{2}-\d{2}-\d{2}-\d{2}$
    let Some(rest) = id.strip_prefix("memory_") else {
        return false;
    };
    let Some((uuid, ts)) = rest.split_once('_') else {
        return false;
    };
    if uuid.len() != 36 || ts.len() != 16 {
        return false;
    }
    let ub = uuid.as_bytes();
    let is_lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    for (i, &b) in ub.iter().enumerate() {
        match i {
            8 | 13 | 18 | 23 => {
                if b != b'-' {
                    return false;
                }
            }
            14 => {
                if b != b'4' {
                    return false;
                }
            }
            19 => {
                if !matches!(b, b'8' | b'9' | b'a' | b'b') {
                    return false;
                }
            }
            _ => {
                if !is_lower_hex(b) {
                    return false;
                }
            }
        }
    }
    let tb = ts.as_bytes();
    for (i, &b) in tb.iter().enumerate() {
        match i {
            4 | 7 | 10 | 13 => {
                if b != b'-' {
                    return false;
                }
            }
            _ => {
                if !b.is_ascii_digit() {
                    return false;
                }
            }
        }
    }
    let month: u32 = ts[5..7].parse().unwrap_or(0);
    let day: u32 = ts[8..10].parse().unwrap_or(0);
    let hour: u32 = ts[11..13].parse().unwrap_or(99);
    let minute: u32 = ts[14..16].parse().unwrap_or(99);
    (1..=12).contains(&month) && (1..=31).contains(&day) && hour <= 23 && minute <= 59
}

#[test]
fn g4b_api_atomic_commit_slot_summaries_and_memory_id() {
    // 1. Atomic commit_memory_edits: 5 fields + tags in ONE Undo and ONE Redo step,
    //    no-op invariant, mid-commit/error invariants, >1000 chars/multiline/Unicode/special chars,
    //    empty/duplicate/ordered tags, and unedited byte preservation.
    {
        let raw = rich_pipe_and_optional_html(false, false, false, false, false);
        let mut sess = Session::open_bytes("g4b-commit.html", raw, ProcessSaveGate::new()).unwrap();
        let orig_rendered = sess.render_draft_bytes().unwrap();
        let orig_gen = sess.generation();
        let orig_dirty = sess.dirty();
        assert_eq!(sess.peek_undo_memory_slot_summaries(), None);
        assert_eq!(sess.peek_redo_memory_slot_summaries(), None);

        // No-op commit leaves generation, dirty, and Undo stack untouched.
        let m0 = sess.memories()[0].clone();
        sess.commit_memory_edits(
            0,
            m0.title.clone(),
            m0.summary.clone(),
            m0.location.clone(),
            m0.intent.clone(),
            m0.outcome.clone(),
            m0.tags.clone(),
        )
        .unwrap();
        assert_eq!(sess.generation(), orig_gen);
        assert_eq!(sess.dirty(), orig_dirty);
        assert_eq!(sess.peek_undo_memory_slot_summaries(), None);

        // Out-of-range error leaves Session completely invariant.
        assert!(
            sess.commit_memory_edits(
                99,
                "t".into(),
                "s".into(),
                "l".into(),
                "i".into(),
                "o".into(),
                vec![]
            )
            .is_err()
        );
        assert_eq!(sess.generation(), orig_gen);
        assert_eq!(sess.dirty(), orig_dirty);
        assert_eq!(sess.render_draft_bytes().unwrap(), orig_rendered);

        // Placeholder error leaves Session completely invariant.
        sess.fill_placeholder_memories().unwrap();
        let ph_pos = sess.memories().len() - 1;
        let ph_gen = sess.generation();
        let ph_rendered = sess.render_draft_bytes().unwrap();
        let ph_undo_before = sess.peek_undo_memory_slot_summaries();
        assert!(
            sess.commit_memory_edits(
                ph_pos,
                "bad".into(),
                "s".into(),
                "l".into(),
                "i".into(),
                "o".into(),
                vec!["x".into()]
            )
            .is_err()
        );
        assert_eq!(sess.generation(), ph_gen);
        assert_eq!(sess.peek_undo_memory_slot_summaries(), ph_undo_before);
        assert_eq!(sess.render_draft_bytes().unwrap(), ph_rendered);
        assert!(sess.undo().unwrap()); // revert fill_placeholder_memories

        // Atomic 6-part edit with >1000 chars, multiline, Unicode, special chars <>&"', empty/dup/ordered tags.
        let long_summary = format!(
            "冒頭<script>alert(\"x&y\")</script>\n2行目'quote'🌟\r\n{}",
            "あ".repeat(1050)
        );
        let new_tags = vec![
            "".to_owned(),
            "dup".to_owned(),
            "a<b>&\"'".to_owned(),
            "dup".to_owned(),
            "tail|pipe".to_owned(),
        ];
        let before_edit_summaries = sess.memory_slot_summaries();
        let gen_before = sess.generation();
        sess.commit_memory_edits(
            0,
            "新タイトル<&>\"'".to_owned(),
            long_summary.clone(),
            "港町\n北桟橋".to_owned(),
            "追跡・調査🧭".to_owned(),
            "記録完了\n次章へ".to_owned(),
            new_tags.clone(),
        )
        .unwrap();
        assert_eq!(sess.generation().get(), gen_before.get() + 1);
        assert!(sess.dirty());
        assert_eq!(
            sess.peek_undo_memory_slot_summaries(),
            Some(before_edit_summaries.clone())
        );
        assert_eq!(sess.peek_redo_memory_slot_summaries(), None);

        let after_edit_summaries = sess.memory_slot_summaries();
        let edited = &sess.memories()[0];
        assert_eq!(edited.title, "新タイトル<&>\"'");
        assert_eq!(edited.summary, long_summary);
        assert_eq!(edited.location, "港町\n北桟橋");
        assert_eq!(edited.intent, "追跡・調査🧭");
        assert_eq!(edited.outcome, "記録完了\n次章へ");
        assert_eq!(edited.tags, new_tags);

        // Verify HTML/JSON round-trip and untouched second memory byte preservation.
        let out_bytes = sess.render_draft_bytes().unwrap();
        let out_str = String::from_utf8(out_bytes.clone()).unwrap();
        assert!(out_str.contains(r#""customKeep":"KEEP_PIPE""#));
        assert!(out_str.contains(r#""customKeep":"KEEP_JSON""#));
        assert!(out_str.contains(
            r#"data-memory-tags="[&quot;x|y&quot;,&quot;&quot;,&quot;x|y&quot;,&quot;end&quot;]""#
        ));
        let reloaded = load_character_sheet(out_bytes).unwrap();
        assert_eq!(reloaded.memories()[0].record.title, "新タイトル<&>\"'");
        assert_eq!(reloaded.memories()[0].record.summary, long_summary);
        assert_eq!(reloaded.memories()[0].record.tags, new_tags);

        // ONE Undo reverts all 5 fields + tags together.
        assert!(sess.undo().unwrap());
        assert_eq!(sess.memory_slot_summaries(), before_edit_summaries);
        assert_eq!(sess.memories()[0], m0);
        assert!(!sess.dirty());
        assert_eq!(
            sess.peek_redo_memory_slot_summaries(),
            Some(after_edit_summaries.clone())
        );

        // ONE Redo re-applies all 5 fields + tags together.
        assert!(sess.redo().unwrap());
        assert_eq!(sess.memory_slot_summaries(), after_edit_summaries);
        assert_eq!(sess.memories()[0].summary, long_summary);
        assert_eq!(sess.memories()[0].tags, new_tags);
    }

    // 2. Read-only memories section refuses commit_memory_edits without mutating Session.
    {
        let ro_raw = rich_pipe_and_optional_html(false, false, true, false, false);
        let mut ro_sess =
            Session::open_bytes("g4b-ro.html", ro_raw, ProcessSaveGate::new()).unwrap();
        let g0 = ro_sess.generation();
        let d0 = ro_sess.dirty();
        let mem0 = ro_sess.memories().to_vec();
        let bytes0 = ro_sess.render_draft_bytes().unwrap();
        assert!(
            ro_sess
                .commit_memory_edits(
                    0,
                    "x".into(),
                    "y".into(),
                    "z".into(),
                    "i".into(),
                    "o".into(),
                    vec!["t".into()]
                )
                .is_err()
        );
        assert_eq!(ro_sess.generation(), g0);
        assert_eq!(ro_sess.dirty(), d0);
        assert_eq!(ro_sess.memories(), mem0.as_slice());
        assert_eq!(ro_sess.render_draft_bytes().unwrap(), bytes0);
    }

    // 3. Live raw_object_json > 256 KiB via commit_memory_edits triggers AUD-147 Unpreservable,
    //    and single Undo restores Preservable + boundary-move eligibility.
    {
        let mut s = String::from_utf8(blank_html()).unwrap();
        let mem0 = mem0_json_with_exact_bytes(262_140);
        let mut mems = vec![mem0];
        for i in 1..8 {
            mems.push(format!(
                r#"{{"id":"mem-{i}","title":"記憶{i}","summary":"s{i}","location":"l{i}","intent":"i{i}","outcome":"o{i}","tags":[],"isPlaceholder":false}}"#
            ));
        }
        s = s.replace(
            "\"memories\": []",
            &format!("\"memories\": [{}]", mems.join(",\n      ")),
        );
        let mut lis = vec![
            r#"<li data-memory-id="mem-A" data-memory-title="旧タイトル" data-memory-summary="旧要約" data-memory-location="旧場所" data-memory-intent="旧意図" data-memory-outcome="旧結果" data-memory-tags="t1|t2" data-extra="OK">旧タイトル</li>"#.to_owned(),
        ];
        for i in 1..6 {
            lis.push(format!(
                r#"<li data-memory-id="mem-{i}" data-memory-title="記憶{i}" data-memory-summary="s{i}" data-memory-location="l{i}" data-memory-intent="i{i}" data-memory-outcome="o{i}" data-memory-tags="">記憶{i}</li>"#
            ));
        }
        let ul_start = s.find("<ul id=\"memories-value\"").unwrap();
        let ul_end = s[ul_start..].find("</ul>").unwrap() + ul_start + 5;
        s.replace_range(
            ul_start..ul_end,
            &format!(
                "<ul id=\"memories-value\" class=\"item-list grid\">{}</ul>",
                lis.join("")
            ),
        );
        let mut sess = Session::open_bytes(
            "g4b-live-overflow.html",
            s.into_bytes(),
            ProcessSaveGate::new(),
        )
        .unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Preservable(_))
        ));
        assert!(sess.can_move_memory(0, 6).is_ok());

        sess.commit_memory_edits(
            0,
            "旧タイトル".to_owned(),
            "旧要約XXXXXXXXXX".to_owned(),
            "旧場所".to_owned(),
            "旧意図".to_owned(),
            "旧結果".to_owned(),
            vec!["t1".to_owned(), "t2".to_owned()],
        )
        .unwrap();
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Unpreservable { ref issues })
            if issues.iter().any(|i| matches!(i, MemoryPreservationIssue::RawJsonSizeExceeded { .. }))
        ));
        assert!(sess.can_move_memory(0, 6).is_err());
        assert!(sess.can_remove_memory(0).is_err());
        assert!(sess.can_replace_memory_with_placeholder(0).is_err());

        // Single Undo restores Preservable and move eligibility.
        assert!(sess.undo().unwrap());
        assert!(matches!(
            sess.memory_preservation_report(0),
            Some(MemoryPreservationReport::Preservable(_))
        ));
        assert!(sess.can_move_memory(0, 6).is_ok());
    }

    // 4. memory_slot_summary / summaries / peek_undo / peek_redo:
    //    memory_uid stays stable on reorder & placeholder replacement/recreation;
    //    origin_uid stays stable on reorder and CHANGES on replacement & recreation.
    {
        let raw = rich_pipe_and_optional_html(false, false, false, false, false);
        let mut sess =
            Session::open_bytes("g4b-slot-ids.html", raw, ProcessSaveGate::new()).unwrap();
        assert!(sess.memory_slot_summary(2).is_none());
        let s0 = sess.memory_slot_summary(0).unwrap();
        let s1 = sess.memory_slot_summary(1).unwrap();
        assert_ne!(s0.memory_uid, s1.memory_uid);
        assert_ne!(s0.origin_uid, s1.origin_uid);

        // Reorder 0 -> 1 keeps both memory_uid and origin_uid attached to each item.
        sess.move_memory(0, 1).unwrap();
        assert_eq!(
            sess.memory_slot_summary(0).unwrap().memory_uid,
            s1.memory_uid
        );
        assert_eq!(
            sess.memory_slot_summary(0).unwrap().origin_uid,
            s1.origin_uid
        );
        assert_eq!(
            sess.memory_slot_summary(1).unwrap().memory_uid,
            s0.memory_uid
        );
        assert_eq!(
            sess.memory_slot_summary(1).unwrap().origin_uid,
            s0.origin_uid
        );
        assert_eq!(
            sess.peek_undo_memory_slot_summaries(),
            Some(vec![s0.clone(), s1.clone()])
        );

        // Replace slot 0 with placeholder: memory_uid stays s1.memory_uid, origin_uid changes!
        sess.replace_memory_with_placeholder(0).unwrap();
        let ph = sess.memory_slot_summary(0).unwrap();
        assert!(ph.record.is_placeholder);
        assert_eq!(ph.memory_uid, s1.memory_uid);
        assert_ne!(ph.origin_uid, s1.origin_uid);

        // Convert placeholder back to normal: memory_uid stays s1.memory_uid, origin_uid changes again!
        let recreated_id = sess.generate_unique_memory_id();
        assert!(is_valid_memory_id_v230(&recreated_id));
        sess.convert_placeholder_to_normal(0, recreated_id.clone())
            .unwrap();
        let rec = sess.memory_slot_summary(0).unwrap();
        assert!(!rec.record.is_placeholder);
        assert_eq!(rec.record.id, recreated_id);
        assert_eq!(rec.memory_uid, s1.memory_uid);
        assert_ne!(rec.origin_uid, ph.origin_uid);
        assert_ne!(rec.origin_uid, s1.origin_uid);

        // Peek does not mutate generation or stacks.
        let gen_check = sess.generation();
        assert_eq!(sess.peek_undo_memory_slot_summaries().unwrap()[0], ph);
        assert_eq!(sess.peek_redo_memory_slot_summaries(), None);
        assert_eq!(sess.generation(), gen_check);
        assert!(sess.undo().unwrap());
        assert_eq!(sess.peek_redo_memory_slot_summaries().unwrap()[0], rec);
        assert_eq!(sess.memory_slot_summary(0).unwrap(), ph);
    }

    // 5. generate_unique_memory_id: contract check + uniqueness across 15 generated calls.
    {
        let mut sess =
            Session::open_bytes("g4b-id-gen.html", blank_html(), ProcessSaveGate::new()).unwrap();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..MAX_MEMORIES {
            let id = sess.generate_unique_memory_id();
            assert!(
                is_valid_memory_id_v230(&id),
                "generated memory id violates v2.3.0 contract: {id}"
            );
            assert!(seen.insert(id.clone()), "duplicate generated id: {id}");
            sess.add_normal_memory(id).unwrap();
        }
        assert_eq!(seen.len(), 15);
    }
}

#[test]
fn g4c_api_sub_icon_slot_summaries_voice_restore_and_backup() {
    let dir = unique_temp_dir("g4c-api");

    // 1. decode_validated_webp_data_uri & sha256_bytes
    let (decoded, info) = sheet_core::decode_validated_webp_data_uri(SAMPLE_WEBP_URI).unwrap();
    assert_eq!(info.format, sheet_core::ImageFormat::Webp);
    assert!(decoded.starts_with(b"RIFF"));
    assert!(sheet_core::decode_validated_webp_data_uri("https://example.com/a.webp").is_err());
    assert!(
        sheet_core::decode_validated_webp_data_uri("data:image/svg+xml;base64,PHN2Zz4=").is_err()
    );
    assert!(sheet_core::decode_validated_webp_data_uri("data:image/webp;base64,!!!").is_err());
    let h1 = sheet_app::sha256_bytes(SAMPLE_WEBP_URI.as_bytes());
    let h2 = sheet_app::sha256_bytes(SAMPLE_WEBP_URI.as_bytes());
    let h3 = sheet_app::sha256_bytes(SAMPLE_WEBP_URI_2.as_bytes());
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);

    // 2. restore_baseline_voice_id preserves exact Absent / Empty(Null) / Empty(EmptyString) / Set
    for (snippet, expected_state, expected_empty) in [
        ("", VoiceState::Absent, None),
        (
            r#""voiceId": null,"#,
            VoiceState::Empty,
            Some(VoiceEmptyKind::Null),
        ),
        (
            r#""voiceId": "","#,
            VoiceState::Empty,
            Some(VoiceEmptyKind::EmptyString),
        ),
        (
            r#""voiceId": "known-v1","#,
            VoiceState::Set("known-v1".to_owned()),
            None,
        ),
    ] {
        let html = String::from_utf8(blank_html())
            .unwrap()
            .replace("\"icon\": {", &format!("{snippet}\n      \"icon\": {{"))
            .into_bytes();
        let mut sess = Session::open_bytes("v.html", html, ProcessSaveGate::new()).unwrap();
        assert_eq!(sess.baseline_voice_state(), &expected_state);
        assert_eq!(sess.baseline_voice_empty_kind(), expected_empty);

        sess.set_voice_id("new-voice").unwrap();
        assert_eq!(sess.voice_state(), &VoiceState::Set("new-voice".to_owned()));
        sess.restore_baseline_voice_id().unwrap();
        assert_eq!(sess.voice_state(), &expected_state);
        assert_eq!(sess.voice_empty_kind(), expected_empty);
        assert!(!sess.dirty());

        sess.clear_voice_id().unwrap();
        sess.restore_baseline_voice_id().unwrap();
        assert_eq!(sess.voice_state(), &expected_state);
        assert_eq!(sess.voice_empty_kind(), expected_empty);
    }

    // 3. sub_icon_slot_summaries, peek_undo/redo, remove_sub_icon_returning_backup,
    //    restore_removed_sub_icon preserving unknown attrs & legacy blank label,
    //    and stale backup rejection after save.
    let raw = String::from_utf8(blank_html())
        .unwrap()
        .replace(
            "\"icon\": {",
            &format!(
                r#""subIcons": [{{"label":"   ","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI}"}},"meta":"KEEP_LEGACY"}},{{"label":"通常","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_URI_2}"}},"meta":"KEEP_NORM"}}],
      "icon": {{"#
            ),
        )
        .into_bytes();
    let orig = dir.join("orig.html");
    std::fs::write(&orig, &raw).expect("write orig");
    let mut sess = Session::open_file(&orig, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
    let initial = sess.sub_icon_slot_summaries();
    assert_eq!(initial.len(), 2);
    assert_eq!(initial[0].label, "   ");
    assert_eq!(sess.sub_icon_slot_summary(0), Some(initial[0].clone()));
    let uid0 = initial[0].sub_icon_uid;
    let uid1 = initial[1].sub_icon_uid;
    assert_ne!(uid0, uid1);

    let backup0 = sess.remove_sub_icon_returning_backup(0).unwrap();
    assert_eq!(sess.sub_icons().len(), 1);
    assert_eq!(
        sess.peek_undo_sub_icon_slot_summaries(),
        Some(initial.clone())
    );
    assert_eq!(sess.peek_redo_sub_icon_slot_summaries(), None);

    let restored_pos = sess.restore_removed_sub_icon(backup0.clone()).unwrap();
    assert_eq!(restored_pos, 0);
    let after_restore = sess.sub_icon_slot_summaries();
    assert_eq!(after_restore.len(), 2);
    assert_eq!(after_restore[0].sub_icon_uid, uid0);
    assert_eq!(after_restore[0].label, "   ");
    let rendered =
        sheet_core::render_and_verify(sess.verified_baseline().sheet(), sess.draft()).unwrap();
    let text = String::from_utf8(rendered.bytes().to_vec()).unwrap();
    assert!(text.contains(r#""meta":"KEEP_LEGACY""#));
    assert!(text.contains(r#""meta":"KEEP_NORM""#));

    // Delete both -> save -> stale backup from pre-save baseline MUST be rejected!
    let pre_save_backup = sess.remove_sub_icon_returning_backup(0).unwrap();
    sess.remove_sub_icon(0).unwrap();
    assert!(!sess.has_sub_icons_key());
    let dest = dir.join("saved.html");
    save_to(&mut sess, &dest);
    assert!(sess.restore_removed_sub_icon(pre_save_backup).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aud_151_sub_icon_double_restore_prevention_and_uid_uniqueness() {
    let dir = unique_temp_dir("aud-151");

    let assert_all_uids_unique = |sess: &Session, label: &str| {
        let summaries = sess.sub_icon_slot_summaries();
        let mut seen = std::collections::HashSet::new();
        for s in &summaries {
            assert_ne!(s.sub_icon_uid, 0, "{label}: sub_icon_uid must be non-zero");
            assert!(
                seen.insert(s.sub_icon_uid),
                "{label}: duplicate sub_icon_uid {} in {summaries:?}",
                s.sub_icon_uid
            );
        }
    };

    let make_sheet_bytes = |entries: &[(&str, &str, &str)]| -> Vec<u8> {
        let items = entries
            .iter()
            .map(|(label, uri, meta)| {
                format!(r#"{{"label":"{label}","icon":{{"mime":"image/webp","dataUri":"{uri}"}},"meta":"{meta}"}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        String::from_utf8(blank_html())
            .unwrap()
            .replace(
                "\"icon\": {",
                &format!(r#""subIcons": [{items}],"icon": {{"#),
            )
            .into_bytes()
    };

    // Case 1 & 7: Delete -> Undo -> restore rejected; state/history/generation immutable.
    {
        let raw = make_sheet_bytes(&[
            ("A", SAMPLE_WEBP_URI, "META_A"),
            ("B", SAMPLE_WEBP_URI_2, "META_B"),
        ]);
        let mut sess = Session::open_bytes("c1.html", raw, ProcessSaveGate::new()).unwrap();
        let orig_uids: Vec<u64> = sess
            .sub_icon_slot_summaries()
            .into_iter()
            .map(|s| s.sub_icon_uid)
            .collect();
        let backup = sess.remove_sub_icon_returning_backup(0).unwrap();
        assert_eq!(sess.sub_icons().len(), 1);
        assert!(sess.undo().unwrap());
        assert_eq!(sess.sub_icons().len(), 2);

        let snap_gen = sess.generation();
        let snap_dirty = sess.dirty();
        let snap_summaries = sess.sub_icon_slot_summaries();
        let snap_undo = sess.peek_undo_sub_icon_slot_summaries();
        let snap_redo = sess.peek_redo_sub_icon_slot_summaries();
        let err = sess.restore_removed_sub_icon(backup.clone()).unwrap_err();
        assert!(
            err.to_string().contains("既に存在") || err.to_string().contains("重複"),
            "unexpected error for duplicate UID restore: {err}"
        );
        assert_eq!(sess.generation(), snap_gen);
        assert_eq!(sess.dirty(), snap_dirty);
        assert_eq!(sess.sub_icon_slot_summaries(), snap_summaries);
        assert_eq!(sess.peek_undo_sub_icon_slot_summaries(), snap_undo);
        assert_eq!(sess.peek_redo_sub_icon_slot_summaries(), snap_redo);
        assert_eq!(
            sess.sub_icon_slot_summaries()
                .into_iter()
                .map(|s| s.sub_icon_uid)
                .collect::<Vec<_>>(),
            orig_uids
        );
        assert_all_uids_unique(&sess, "case1");
    }

    // Case 2: Delete -> restore -> re-restore with same backup rejected.
    {
        let raw = make_sheet_bytes(&[
            ("A", SAMPLE_WEBP_URI, "META_A"),
            ("B", SAMPLE_WEBP_URI_2, "META_B"),
        ]);
        let mut sess = Session::open_bytes("c2.html", raw, ProcessSaveGate::new()).unwrap();
        let backup = sess.remove_sub_icon_returning_backup(0).unwrap();
        assert_eq!(sess.restore_removed_sub_icon(backup.clone()).unwrap(), 0);
        assert_all_uids_unique(&sess, "case2-after-first-restore");

        let snap_gen = sess.generation();
        let snap_summaries = sess.sub_icon_slot_summaries();
        let snap_undo = sess.peek_undo_sub_icon_slot_summaries();
        let snap_redo = sess.peek_redo_sub_icon_slot_summaries();
        assert!(sess.restore_removed_sub_icon(backup).is_err());
        assert_eq!(sess.generation(), snap_gen);
        assert_eq!(sess.sub_icon_slot_summaries(), snap_summaries);
        assert_eq!(sess.peek_undo_sub_icon_slot_summaries(), snap_undo);
        assert_eq!(sess.peek_redo_sub_icon_slot_summaries(), snap_redo);
        assert_all_uids_unique(&sess, "case2-after-rejected-second-restore");
    }

    // Case 3: Delete -> Undo -> Redo.
    {
        let raw = make_sheet_bytes(&[
            ("A", SAMPLE_WEBP_URI, "META_A"),
            ("B", SAMPLE_WEBP_URI_2, "META_B"),
        ]);
        let mut sess = Session::open_bytes("c3.html", raw, ProcessSaveGate::new()).unwrap();
        let uid_a = sess.sub_icon_slot_summaries()[0].sub_icon_uid;
        let backup = sess.remove_sub_icon_returning_backup(0).unwrap();
        assert!(sess.undo().unwrap());
        assert!(sess.restore_removed_sub_icon(backup.clone()).is_err());
        assert!(sess.redo().unwrap());
        assert_eq!(sess.sub_icons().len(), 1);
        assert_all_uids_unique(&sess, "case3-after-redo");
        let pos = sess.restore_removed_sub_icon(backup).unwrap();
        assert_eq!(pos, 0);
        assert_eq!(sess.sub_icon_slot_summaries()[0].sub_icon_uid, uid_a);
        assert_all_uids_unique(&sess, "case3-after-restore-post-redo");
    }

    // Case 4: Reorder + delete + Undo/Redo + restore combination.
    {
        let raw = make_sheet_bytes(&[
            ("A", SAMPLE_WEBP_URI, "META_A"),
            ("B", SAMPLE_WEBP_URI_2, "META_B"),
            ("C", SAMPLE_WEBP_URI, "META_C"),
        ]);
        let mut sess = Session::open_bytes("c4.html", raw, ProcessSaveGate::new()).unwrap();
        let orig = sess.sub_icon_slot_summaries();
        sess.reorder_sub_icons(vec![2, 0, 1]).unwrap();
        let backup_a = sess.remove_sub_icon_returning_backup(1).unwrap();
        assert_eq!(sess.sub_icons().len(), 2);
        // Undo delete -> A is live again -> backup must be rejected.
        assert!(sess.undo().unwrap());
        assert!(sess.restore_removed_sub_icon(backup_a.clone()).is_err());
        assert_all_uids_unique(&sess, "case4-after-undo-delete");
        // Undo reorder -> A is still live -> backup must still be rejected.
        assert!(sess.undo().unwrap());
        assert!(sess.restore_removed_sub_icon(backup_a.clone()).is_err());
        assert_all_uids_unique(&sess, "case4-after-undo-reorder");
        // Redo both -> A is absent -> restore succeeds with original UID & meta intact.
        assert!(sess.redo().unwrap());
        assert!(sess.redo().unwrap());
        let pos = sess.restore_removed_sub_icon(backup_a).unwrap();
        assert_eq!(pos, 1);
        let after = sess.sub_icon_slot_summaries();
        assert_eq!(after.len(), 3);
        assert_eq!(after[0].sub_icon_uid, orig[2].sub_icon_uid);
        assert_eq!(after[1].sub_icon_uid, orig[0].sub_icon_uid);
        assert_eq!(after[2].sub_icon_uid, orig[1].sub_icon_uid);
        assert_all_uids_unique(&sess, "case4-final");
        let rendered =
            sheet_core::render_and_verify(sess.verified_baseline().sheet(), sess.draft()).unwrap();
        let text = String::from_utf8(rendered.bytes().to_vec()).unwrap();
        assert!(text.contains(r#""meta":"META_A""#));
        assert!(text.contains(r#""meta":"META_B""#));
        assert!(text.contains(r#""meta":"META_C""#));
    }

    // Case 5: Max 8 icons boundary (capacity rejection AND UID conflict rejection).
    {
        let entries: Vec<(&str, &str, &str)> = vec![
            ("0", SAMPLE_WEBP_URI, "M0"),
            ("1", SAMPLE_WEBP_URI_2, "M1"),
            ("2", SAMPLE_WEBP_URI, "M2"),
            ("3", SAMPLE_WEBP_URI_2, "M3"),
            ("4", SAMPLE_WEBP_URI, "M4"),
            ("5", SAMPLE_WEBP_URI_2, "M5"),
            ("6", SAMPLE_WEBP_URI, "M6"),
            ("7", SAMPLE_WEBP_URI_2, "M7"),
        ];
        let raw = make_sheet_bytes(&entries);
        let mut sess = Session::open_bytes("c5.html", raw, ProcessSaveGate::new()).unwrap();
        assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS);
        let backup = sess.remove_sub_icon_returning_backup(3).unwrap();
        assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS - 1);
        // Undo brings back 8 icons -> rejected.
        assert!(sess.undo().unwrap());
        assert!(sess.restore_removed_sub_icon(backup.clone()).is_err());
        assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS);
        // Redo (7 icons) + add a new distinct icon (8 icons, deleted UID absent) -> rejected for capacity.
        assert!(sess.redo().unwrap());
        let (_decoded, _info) =
            sheet_core::decode_validated_webp_data_uri(SAMPLE_WEBP_URI).unwrap();
        sess.add_sub_icon(sheet_core::SubIconInfo {
            label: "追加8".to_owned(),
            data_uri: SAMPLE_WEBP_URI.to_owned(),
        })
        .unwrap();
        assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS);
        let snap_gen = sess.generation();
        let snap_summaries = sess.sub_icon_slot_summaries();
        assert!(sess.restore_removed_sub_icon(backup.clone()).is_err());
        assert_eq!(sess.generation(), snap_gen);
        assert_eq!(sess.sub_icon_slot_summaries(), snap_summaries);
        // Remove the newly added icon (7 icons) -> restore now succeeds back to 8 icons.
        sess.remove_sub_icon(MAX_ADDITIONAL_ICONS - 1).unwrap();
        let pos = sess.restore_removed_sub_icon(backup).unwrap();
        assert_eq!(pos, 3);
        assert_eq!(sess.sub_icons().len(), MAX_ADDITIONAL_ICONS);
        assert_all_uids_unique(&sess, "case5-final");
    }

    // Case 6: Identical image Data URI with distinct UIDs is allowed.
    {
        let raw = make_sheet_bytes(&[
            ("同一1", SAMPLE_WEBP_URI, "SAME_1"),
            ("同一2", SAMPLE_WEBP_URI, "SAME_2"),
        ]);
        let mut sess = Session::open_bytes("c6.html", raw, ProcessSaveGate::new()).unwrap();
        let initial = sess.sub_icon_slot_summaries();
        assert_ne!(initial[0].sub_icon_uid, initial[1].sub_icon_uid);
        let backup0 = sess.remove_sub_icon_returning_backup(0).unwrap();
        assert_eq!(sess.restore_removed_sub_icon(backup0.clone()).unwrap(), 0);
        let restored = sess.sub_icon_slot_summaries();
        assert_eq!(restored[0].sub_icon_uid, initial[0].sub_icon_uid);
        assert_eq!(restored[1].sub_icon_uid, initial[1].sub_icon_uid);
        assert!(sess.restore_removed_sub_icon(backup0).is_err());
        assert_all_uids_unique(&sess, "case6");
    }

    // Case 8: Stale backup rejected after verified save changes baseline.
    {
        let raw = make_sheet_bytes(&[
            ("A", SAMPLE_WEBP_URI, "META_A"),
            ("B", SAMPLE_WEBP_URI_2, "META_B"),
        ]);
        let orig = dir.join("c8-orig.html");
        std::fs::write(&orig, &raw).unwrap();
        let mut sess = Session::open_file(&orig, ProcessSaveGate::new(), &WindowsSaveOps).unwrap();
        let backup = sess.remove_sub_icon_returning_backup(0).unwrap();
        let dest = dir.join("c8-saved.html");
        save_to(&mut sess, &dest);
        let snap_gen = sess.generation();
        let snap_summaries = sess.sub_icon_slot_summaries();
        assert!(sess.restore_removed_sub_icon(backup).is_err());
        assert_eq!(sess.generation(), snap_gen);
        assert_eq!(sess.sub_icon_slot_summaries(), snap_summaries);
        assert_all_uids_unique(&sess, "case8");
    }

    let _ = std::fs::remove_dir_all(&dir);
}
