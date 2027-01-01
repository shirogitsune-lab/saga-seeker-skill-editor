// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G4a acceptance tests for `sheet-app` (`AUD-135` 4-stage `SSSE-DRAFT-2` recovery,
//! `rebuild_draft`, 12 Session commands, `AUD-74`/`AUD-75` via Session, ADR 0012 tags,
//! legacy compatibility, atomic rejection, and read-only section isolation).

use std::path::PathBuf;

use sheet_app::{ProcessSaveGate, RecoveryStore, Session, WindowsSaveOps, execute_save};
use sheet_core::{
    DEFAULT_MINIMAL_WEBP_ICON, MAX_ADDITIONAL_ICONS, MAX_MEMORIES, MemoryField, NewSheetInputs,
    ProfileField, SubIconInfo, VoiceState, load_character_sheet,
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
