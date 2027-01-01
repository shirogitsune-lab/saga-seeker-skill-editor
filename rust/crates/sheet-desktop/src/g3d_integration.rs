// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G3d cross-phase integration, regression, and Windows/portable-memory parity verification tests.
//!
//! Covers `T-G3-01`..`T-G3-11` integration seams across `R3`–`R4-G2` and `R4-G3a`/`G3b`/`G3c`:
//! - `g3d_01`: Multi-section continuous editing (Tabs 1–4) on both legacy (no `nameReading`) and
//!   modern (v3 `nameReading`) HTML with mixed CRLF/LF, unknown keys/attributes, non-`skN` AI IDs,
//!   `OriginalNeedsIdRepair` + `AUD-72`, saved `Default` 2-step replacement, `Unknown` read-only
//!   isolation, uncommitted-draft guards (`AUD-119`–`128`), simulated save failure retention,
//!   8-stage `save_as` + original SHA-256 invariance, reload, `SSSE-DRAFT-2` recovery round-trip,
//!   independent expected-value verification (`AUD-131`), and 5 negative-mutation checks.
//! - `g3d_02` (`AUD-130` scope): Executed on Windows to compare (1) the Windows native file-save
//!   path (`open_file` + `WindowsSaveOps::save_as`) against (2) the portable in-memory path
//!   (`open_bytes` + `render_draft_bytes`) plus Windows -> portable -> Windows round-trips with
//!   independent expected-value verification (`AUD-131`). Distinct from (3) `wasm32` compilation
//!   checks, (4) Chrome/Edge/Firefox Wasm prototype checks, and (5) future full-tab live-browser
//!   integration (unexecuted / Web production scope).
//! - `g3d_03` (`AUD-132` scope): Windows real-window GUI-event cross-tab integration (`nameReading`
//!   below `name` visual bounds, focus survival after mouse `tab_bar` clicks and unmounting Tab 3
//!   catalog panel, Tab 4 keyboard add, cross-tab uncommitted draft survival + close block,
//!   opening `CompareWindow` + verifying shared `Workspace` personality summary sync + programmatic
//!   close cleanup, and `AUD-95`/`123` IME tab/close guards). `CompareWindow` reopen lifecycle is
//!   covered by `aud_94_95_real_window_compare_lifecycle_and_ime_close_guard`, `CompareWindow`
//!   `Ctrl+Z`/`Ctrl+Y` & `AUD-128` hold are covered by
//!   `aud_125_126_real_window_protected_replace_gui_events_and_compare_undo`, and OS-native
//!   human dialogs/close checks remain in `M-G3-02` (`未判定`).

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use sheet_app::{
        AppError, ProcessSaveGate, RecoveryStore, SaveDestination, SaveOps, SaveOutcome, Session,
        Sha256Digest, TargetProbe, TargetSnapshot, Win32Error,
    };
    use sheet_core::{
        DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, SkillKind, StatusField,
        StatusRank, bundled_default_skill_catalog, bundled_personality_catalog,
    };

    use crate::g2_editor::{AUD_72_UNDO_REPAIR_GUIDANCE, SheetWorkspace};
    use crate::g3b_personalities::{PersonalityTabState, format_personality_summary};
    use crate::g3c_skills::{ProtectedReplaceMode, SkillTabState};

    fn sha256_bytes(bytes: &[u8]) -> Sha256Digest {
        Sha256Digest::of(bytes)
    }

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "saga-seeker-{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn replace_ul_inner(html: &str, ul_id: &str, new_inner: &str) -> String {
        let marker = format!("<ul id=\"{ul_id}\"");
        let start = html.find(&marker).expect("find ul marker");
        let open_end = html[start..].find('>').expect("find ul open >") + start + 1;
        let close = html[open_end..].find("</ul>").expect("find </ul>") + open_end;
        let mut out = String::with_capacity(html.len() + new_inner.len());
        out.push_str(&html[..open_end]);
        out.push_str(new_inner);
        out.push_str(&html[close..]);
        out
    }

    /// Builds a deterministic synthetic rich sheet supporting both legacy (no `nameReading`,
    /// mixed CRLF/LF) and modern v3 (`nameReading` present) compatibility checks.
    fn build_rich_g3d_html(include_name_reading: bool, mixed_crlf: bool) -> Vec<u8> {
        let def_cat = bundled_default_skill_catalog().expect("default skill catalog");
        let def1 = def_cat.get_by_id("1").expect("default id 1");
        let def2 = def_cat.get_by_id("2").expect("default id 2");
        let p_cat = bundled_personality_catalog().expect("personality catalog");
        let p1 = p_cat.all()[0].clone();

        let base = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: if include_name_reading {
                    "g3d-modern".to_owned()
                } else {
                    "g3d-legacy".to_owned()
                },
                exported_at: "2026-12-31T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank sheet");
        let mut s = String::from_utf8(base).expect("utf8 blank sheet");

        // Add unknown top-level JSON field + seed rich skills + 1 personality.
        let skills_json = format!(
            concat!(
                "[",
                r#"{{"id":"{d1_id}","name":"{d1_name}","description":"{d1_desc}","type":"{d1_type}","key":"{d1_key}","x-keep":"def1-meta"}},"#,
                r#"{{"id":"{d2_id}","name":"{d2_name}","description":"{d2_desc}","type":"{d2_type}","key":"{d2_key}","x-keep":"def2-meta"}},"#,
                r#"{{"id":"ai_custom_alpha","name":"独自AI技","description":"AI非skN","type":"","key":"","x-ai":"keep-ai"}},"#,
                r#"{{"id":"","name":"要修復スキル","description":"空ID元技","type":"","key":"","x-repair":"keep-rep"}},"#,
                r#"{{"id":"unk-1","name":"不明種別技","description":"読取専用","type":123,"key":null,"x-unk":"keep-unk"}},"#,
                r#"{{"id":"","name":"","description":"","type":"","key":""}}"#,
                "]"
            ),
            d1_id = def1.id,
            d1_name = def1.name,
            d1_desc = def1.description,
            d1_type = def1.skill_type,
            d1_key = def1.key,
            d2_id = def2.id,
            d2_name = def2.name,
            d2_desc = def2.description,
            d2_type = def2.skill_type,
            d2_key = def2.key,
        );
        s = s.replace("\"skills\": []", &format!("\"skills\": {skills_json}"));

        let p_json = format!(
            r#"[{{"id":{},"name":"{}","type":"{}","karma":"{}"}}]"#,
            p1.id, p1.name, p1.keyword_type, p1.karma
        );
        s = s.replace(
            "\"personalities\": []",
            &format!("\"personalities\": {p_json}, \"xTopLevelUnknown\": {{\"keep\": 42}}"),
        );

        let skills_lis = format!(
            concat!(
                r#"<li data-skill-id="{d1_id}" data-skill-name="{d1_name}" data-skill-type="{d1_type}" data-skill-description="{d1_desc}" data-extra="d1">{d1_name}</li>"#,
                r#"<li data-skill-id="{d2_id}" data-skill-name="{d2_name}" data-skill-type="{d2_type}" data-skill-description="{d2_desc}" data-extra="d2">{d2_name}</li>"#,
                r#"<li data-skill-id="ai_custom_alpha" data-skill-name="独自AI技" data-skill-type="" data-skill-description="AI非skN" data-extra="ai">独自AI技</li>"#,
                r#"<li data-skill-id="" data-skill-name="要修復スキル" data-skill-type="" data-skill-description="空ID元技" data-extra="rep">要修復スキル</li>"#,
                r#"<li data-skill-id="unk-1" data-skill-name="不明種別技" data-skill-type="未知" data-skill-description="読取専用" data-extra="unk">不明種別技</li>"#,
                r#"<li>&nbsp;</li>"#,
                r#"<li>&nbsp;</li>"#,
                r#"<li>&nbsp;</li>"#,
            ),
            d1_id = def1.id,
            d1_name = def1.name,
            d1_type = def1.skill_type,
            d1_desc = def1.description,
            d2_id = def2.id,
            d2_name = def2.name,
            d2_type = def2.skill_type,
            d2_desc = def2.description,
        );
        s = replace_ul_inner(&s, "skills-value", &skills_lis);

        let p_lis = format!(
            r#"<li data-personality-id="{}">{}</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>"#,
            p1.id, p1.name
        );
        s = replace_ul_inner(&s, "personality-value", &p_lis);

        if include_name_reading {
            // Modern v3 sheet explicitly carries `nameReading` key + `#name-reading-value` element.
            s = s.replace(
                "\"name\": \"\",",
                "\"name\": \"\",\n    \"nameReading\": \"\",",
            );
            s = s.replace(
                "<div id=\"name-value\" class=\"contents\"></div>",
                "<div id=\"name-value\" class=\"contents\"></div><div id=\"name-reading-value\"></div>",
            );
        }

        // Preserve unedited sentinel marker in memories so byte preservation is strictly verified.
        s = s.replace("</body>", "<!-- G3D-UNEDITED-FOOTER-SENTINEL -->\n</body>");

        if mixed_crlf {
            // Turn the first half of LF newlines into CRLF to verify mixed newline preservation.
            let mut count = 0usize;
            let mut mixed = String::with_capacity(s.len() + 64);
            for ch in s.chars() {
                if ch == '\n' {
                    if count.is_multiple_of(2) {
                        mixed.push('\r');
                    }
                    count += 1;
                }
                mixed.push(ch);
            }
            s = mixed;
        }

        s.into_bytes()
    }

    fn build_readonly_skills_html() -> Vec<u8> {
        let mut s = String::from_utf8(build_rich_g3d_html(true, false)).expect("utf8");
        // Mismatch ul#skills-value direct-child li count vs JSON skills length -> only Skills becomes read-only.
        s = replace_ul_inner(&s, "skills-value", "<li data-ro=\"keep\">不一致</li>");
        s.into_bytes()
    }

    /// Failing `SaveOps` double simulating a write-temp failure to confirm in-memory edits stay intact.
    struct FailingTempWriteSaveOps;

    impl SaveOps for FailingTempWriteSaveOps {
        fn probe_file(&self, _path: &Path) -> TargetProbe {
            TargetProbe::NotFound
        }
        fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, AppError> {
            Err(AppError::Io("simulated read failure".to_owned()))
        }
        fn write_temp_and_sync(&self, _dir: &Path, _bytes: &[u8]) -> Result<PathBuf, AppError> {
            Err(AppError::Io("simulated disk-full write failure".to_owned()))
        }
        fn allocate_backup_path(&self, _dir: &Path) -> Result<PathBuf, AppError> {
            Err(AppError::Io("unused".to_owned()))
        }
        fn rename_new_non_overwriting(&self, _temp: &Path, _dest: &Path) -> Result<(), Win32Error> {
            Err(Win32Error::new(5, "simulated_rename_failure"))
        }
        fn replace_existing(
            &self,
            _dest: &Path,
            _temp: &Path,
            _backup: Option<&Path>,
        ) -> Result<(), Win32Error> {
            Err(Win32Error::new(5, "simulated_replace_failure"))
        }
        fn remove_file(&self, _path: &Path) -> Result<(), AppError> {
            Ok(())
        }
        fn remove_verified_backup(
            &self,
            _path: &Path,
            _expected: &TargetSnapshot,
        ) -> Result<(), AppError> {
            Ok(())
        }
        fn path_exists(&self, _path: &Path) -> bool {
            false
        }
    }

    /// Independent expected semantic state for `AUD-131` verification.
    /// Constructed solely from known edit constants and bundled catalog lookups—never copied from
    /// any rendered or edited test output.
    struct ExpectedCrossTabState {
        name: String,
        name_reading: String,
        profiles: Vec<(ProfileField, String)>,
        statuses: Vec<(StatusField, StatusRank)>,
        personality_ids: Vec<i64>,
        skills: Vec<ExpectedSkill>,
    }

    enum ExpectedSkillId {
        Exact(&'static str),
        GeneratedPositiveSk,
    }

    struct ExpectedSkill {
        kind: SkillKind,
        id: ExpectedSkillId,
        name: String,
        description: String,
        skill_type: Option<String>,
        key: Option<String>,
    }

    impl ExpectedCrossTabState {
        fn standard(with_other_features: bool) -> Self {
            let def_cat = bundled_default_skill_catalog().expect("default skill catalog");
            let def1 = def_cat.get_by_id("1").expect("default id 1");
            let def4 = def_cat.get_by_id("4").expect("default id 4");
            let p_cat = bundled_personality_catalog().expect("personality catalog");

            let mut personality_ids = vec![p_cat.all()[0].id];
            for rec in p_cat
                .all()
                .iter()
                .filter(|k| k.keyword_type == "知恵" && k.karma == "美徳")
                .take(2)
            {
                if !personality_ids.contains(&rec.id) {
                    personality_ids.push(rec.id);
                }
            }
            for rec in p_cat.all().iter().take(6) {
                if personality_ids.len() >= 3 {
                    break;
                }
                if !personality_ids.contains(&rec.id) {
                    personality_ids.push(rec.id);
                }
            }
            personality_ids.swap(0, 1);

            let mut profiles = vec![
                (
                    ProfileField::BasicSettings,
                    "1行目\r\n2行目 <script>alert(1)</script> & \"quote\" 'apos'".to_owned(),
                ),
                (ProfileField::Appearance, "銀髪・青眼・長文".repeat(12)),
                (ProfileField::Background, "統合検証背景テキスト".to_owned()),
                (ProfileField::SpeechStyle, "丁寧語".to_owned()),
            ];
            if with_other_features {
                profiles.push((ProfileField::OtherFeatures, "Web往復追補 <>&".to_owned()));
            }

            let skills = vec![
                ExpectedSkill {
                    kind: SkillKind::Original,
                    id: ExpectedSkillId::GeneratedPositiveSk,
                    name: "保護置換後技".to_owned(),
                    description: "置換後説明 <>&".to_owned(),
                    skill_type: Some(String::new()),
                    key: Some(String::new()),
                },
                ExpectedSkill {
                    kind: SkillKind::Default,
                    id: ExpectedSkillId::Exact("1"),
                    name: def1.name.clone(),
                    description: def1.description.clone(),
                    skill_type: Some(def1.skill_type.clone()),
                    key: Some(def1.key.clone()),
                },
                ExpectedSkill {
                    kind: SkillKind::Original,
                    id: ExpectedSkillId::Exact("ai_custom_alpha"),
                    name: "独自AI技改".to_owned(),
                    description: "AI説明 <tag>&\"ok\"".to_owned(),
                    skill_type: Some(String::new()),
                    key: Some(String::new()),
                },
                ExpectedSkill {
                    kind: SkillKind::Original,
                    id: ExpectedSkillId::GeneratedPositiveSk,
                    name: "修復後スキル".to_owned(),
                    description: "修復確認済み".to_owned(),
                    skill_type: Some(String::new()),
                    key: Some(String::new()),
                },
                ExpectedSkill {
                    kind: SkillKind::Unknown,
                    id: ExpectedSkillId::Exact("unk-1"),
                    name: "不明種別技".to_owned(),
                    description: "読取専用".to_owned(),
                    skill_type: None,
                    key: None,
                },
                ExpectedSkill {
                    kind: SkillKind::Original,
                    id: ExpectedSkillId::GeneratedPositiveSk,
                    name: "派生オリジナル".to_owned(),
                    description: "仮適用編集確定".to_owned(),
                    skill_type: Some(String::new()),
                    key: Some(String::new()),
                },
                ExpectedSkill {
                    kind: SkillKind::Default,
                    id: ExpectedSkillId::Exact("4"),
                    name: def4.name.clone(),
                    description: def4.description.clone(),
                    skill_type: Some(def4.skill_type.clone()),
                    key: Some(def4.key.clone()),
                },
            ];

            Self {
                name: "統合 試験キャラ <α>&\"'".to_owned(),
                name_reading: format!("とうごう しけんきゃら {}", "あ".repeat(120)),
                profiles,
                statuses: vec![
                    (StatusField::Strength, StatusRank::S),
                    (StatusField::Intelligence, StatusRank::A),
                    (StatusField::Agility, StatusRank::B),
                    (StatusField::Luck, StatusRank::E),
                ],
                personality_ids,
                skills,
            }
        }
    }

    fn is_positive_sk_id(id: &str) -> bool {
        let Some(num) = id.strip_prefix("sk") else {
            return false;
        };
        !num.is_empty()
            && num.chars().all(|c| c.is_ascii_digit())
            && num.parse::<u64>().is_ok_and(|v| v > 0)
    }

    fn assert_workspace_matches_expected(
        ws: &SheetWorkspace,
        expected: &ExpectedCrossTabState,
        label: &str,
    ) -> Result<(), String> {
        let actual_name = ws.session().name_value().unwrap_or("");
        if actual_name != expected.name {
            return Err(format!(
                "[{label}] name mismatch: got {actual_name:?}, expected {:?}",
                expected.name
            ));
        }
        let actual_reading = ws.session().name_reading_value().unwrap_or("");
        if actual_reading != expected.name_reading {
            return Err(format!(
                "[{label}] nameReading mismatch: got len={}, expected len={}",
                actual_reading.len(),
                expected.name_reading.len()
            ));
        }
        for (field, exp_val) in &expected.profiles {
            let act_val = ws.session().profile_value(*field).unwrap_or("");
            if act_val != exp_val {
                return Err(format!(
                    "[{label}] profile {field:?} mismatch: got {act_val:?}, expected {exp_val:?}"
                ));
            }
        }
        for (field, exp_rank) in &expected.statuses {
            let act_rank = ws.session().status_rank(*field);
            if act_rank != Some(*exp_rank) {
                return Err(format!(
                    "[{label}] status {field:?} mismatch: got {act_rank:?}, expected {exp_rank:?}"
                ));
            }
        }
        let actual_p_ids: Vec<i64> = ws.personalities().iter().map(|k| k.id).collect();
        if actual_p_ids != expected.personality_ids {
            return Err(format!(
                "[{label}] personality IDs/order mismatch: got {actual_p_ids:?}, expected {:?}",
                expected.personality_ids
            ));
        }
        let skills = ws.skills();
        if skills.len() != expected.skills.len() {
            return Err(format!(
                "[{label}] skill count mismatch: got {}, expected {}",
                skills.len(),
                expected.skills.len()
            ));
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        for (idx, (act, exp)) in skills.iter().zip(expected.skills.iter()).enumerate() {
            if act.kind != exp.kind {
                return Err(format!(
                    "[{label}] skill[{idx}] kind mismatch: got {:?}, expected {:?}",
                    act.kind, exp.kind
                ));
            }
            let act_id = act.id.as_deref().unwrap_or("");
            match exp.id {
                ExpectedSkillId::Exact(e) if act_id != e => {
                    return Err(format!(
                        "[{label}] skill[{idx}] id mismatch: got {act_id:?}, expected {e:?}"
                    ));
                }
                ExpectedSkillId::GeneratedPositiveSk if !is_positive_sk_id(act_id) => {
                    return Err(format!(
                        "[{label}] skill[{idx}] expected positive skN id, got {act_id:?}"
                    ));
                }
                _ => {}
            }
            if !act_id.is_empty() && !seen_ids.insert(act_id.to_owned()) {
                return Err(format!(
                    "[{label}] duplicate skill id {act_id:?} at index {idx}"
                ));
            }
            if act.name.as_deref().unwrap_or("") != exp.name {
                return Err(format!(
                    "[{label}] skill[{idx}] name mismatch: got {:?}, expected {:?}",
                    act.name, exp.name
                ));
            }
            if act.description.as_deref().unwrap_or("") != exp.description {
                return Err(format!(
                    "[{label}] skill[{idx}] description mismatch: got {:?}, expected {:?}",
                    act.description, exp.description
                ));
            }
            if let Some(exp_type) = &exp.skill_type
                && act.skill_type.as_deref().unwrap_or("") != exp_type
            {
                return Err(format!(
                    "[{label}] skill[{idx}] type mismatch: got {:?}, expected {exp_type:?}",
                    act.skill_type
                ));
            }
            if let Some(exp_key) = &exp.key
                && act.key.as_deref().unwrap_or("") != exp_key
            {
                return Err(format!(
                    "[{label}] skill[{idx}] key mismatch: got {:?}, expected {exp_key:?}",
                    act.key
                ));
            }
        }
        Ok(())
    }

    /// Runs the full cross-tab multi-section editing flow shared by `g3d_01` and `g3d_02`.
    fn apply_cross_tab_edits(
        ws: &mut SheetWorkspace,
        p_tab: &mut PersonalityTabState,
        s_tab: &mut SkillTabState,
        expect_reading_editable: bool,
    ) {
        // Tab 1: Name, optional nameReading, multiple Profile fields (Unicode, special chars, long text).
        ws.edit_name("統合 試験キャラ <α>&\"'").unwrap();
        if expect_reading_editable {
            let long_reading = format!("とうごう しけんきゃら {}", "あ".repeat(120));
            ws.edit_name_reading(long_reading).unwrap();
        }
        ws.edit_profile_field(
            ProfileField::BasicSettings,
            "1行目\r\n2行目 <script>alert(1)</script> & \"quote\" 'apos'",
        )
        .unwrap();
        ws.edit_profile_field(ProfileField::Appearance, "銀髪・青眼・長文".repeat(12))
            .unwrap();
        ws.edit_profile_field(ProfileField::Background, "統合検証背景テキスト")
            .unwrap();

        // Tab 2: Status ranks.
        ws.edit_status_rank(StatusField::Strength, StatusRank::S)
            .unwrap();
        ws.edit_status_rank(StatusField::Intelligence, StatusRank::A)
            .unwrap();
        ws.edit_status_rank(StatusField::Luck, StatusRank::E)
            .unwrap();

        // Tab 4: Personalities (filter/search must NOT bump SessionGeneration).
        let gen_before_filter = ws.generation();
        p_tab.toggle_system_filter("知恵");
        p_tab.toggle_karma_filter("美徳");
        p_tab.set_query("");
        assert_eq!(ws.generation(), gen_before_filter);
        let filtered_ids: Vec<i64> = p_tab
            .filtered_items()
            .into_iter()
            .take(2)
            .map(|k| k.id)
            .collect();
        assert!(!filtered_ids.is_empty());
        for id in filtered_ids {
            if !p_tab.is_keyword_assigned(ws, id) {
                p_tab.add_keyword_by_id(ws, id).unwrap();
            }
        }
        p_tab.clear_filters();
        let all_ids: Vec<i64> = p_tab.catalog().all().iter().take(6).map(|k| k.id).collect();
        for id in all_ids {
            if ws.personalities().len() >= 3 {
                break;
            }
            if !p_tab.is_keyword_assigned(ws, id) {
                p_tab.add_keyword_by_id(ws, id).unwrap();
            }
        }
        assert!(ws.personalities().len() >= 2);
        // Move slot 1 up, then verify Tab 1 / CompareWindow summary matches order.
        p_tab.select_slot(1);
        p_tab.move_selected_up(ws).unwrap();
        let summary = format_personality_summary(ws.personalities());
        assert!(summary.contains(&format!("{}/6 件", ws.personalities().len())));

        // Tab 3: Original skill edit preserving AI non-skN ID (`ai_custom_alpha`).
        s_tab.reconcile_with_workspace(ws);
        assert!(s_tab.select_slot(2, ws));
        s_tab.update_detail_draft(2, "独自AI技改", "AI説明 <tag>&\"ok\"", ws);
        assert!(s_tab.apply_selected_detail(ws).unwrap());
        assert_eq!(ws.skills()[2].id.as_deref(), Some("ai_custom_alpha"));
        assert_eq!(ws.skills()[2].kind, SkillKind::Original);

        // Tab 3: Uncommitted draft on slot 2 MUST survive Tab 1/2/4 edits (AUD-119) and block close/export (AUD-120).
        s_tab.update_detail_draft(2, "未反映AI技", "未反映説明", ws);
        assert!(s_tab.has_gui_uncommitted_changes());
        ws.edit_status_rank(StatusField::Agility, StatusRank::B)
            .unwrap();
        ws.edit_profile_field(ProfileField::SpeechStyle, "丁寧語")
            .unwrap();
        assert_eq!(
            s_tab.uncommitted_draft(ws, 2).map(|d| d.name.as_str()),
            Some("未反映AI技")
        );
        // Explicit discard restores committed value.
        assert!(s_tab.discard_selected_uncommitted_draft(ws));
        assert!(!s_tab.has_gui_uncommitted_changes());

        // Tab 3: EmptySlot (index 5) -> catalog pending apply -> edit text -> confirm as Original (AUD-121).
        assert!(s_tab.select_slot(5, ws));
        s_tab.open_catalog_dialog(ws).unwrap();
        s_tab.select_catalog_id("3");
        s_tab.apply_selected_catalog_to_slot(ws).unwrap();
        assert!(ws.pending_default_skill(5).is_some());
        s_tab.update_detail_draft(5, "派生オリジナル", "仮適用編集確定", ws);
        s_tab.confirm_pending_selected(ws).unwrap();
        assert_eq!(ws.skills()[5].kind, SkillKind::Original);
        assert_eq!(ws.skills()[5].name.as_deref(), Some("派生オリジナル"));

        // Tab 3: Trailing vacant slot (index 6) -> catalog pending apply -> unmodified confirm as Default.
        assert!(s_tab.select_slot(6, ws));
        s_tab.open_catalog_dialog(ws).unwrap();
        s_tab.select_catalog_id("4");
        s_tab.apply_selected_catalog_to_slot(ws).unwrap();
        s_tab.confirm_pending_selected(ws).unwrap();
        assert_eq!(ws.skills()[6].kind, SkillKind::Default);
        assert_eq!(ws.skills()[6].id.as_deref(), Some("4"));

        // Tab 3: Middle delete of newly added slot 6? No, append slot 7 first, reorder slot 0 & 1, then delete tail.
        assert!(s_tab.select_slot(7, ws));
        s_tab.update_detail_draft(7, "一時末尾技", "削除予定", ws);
        assert!(s_tab.apply_selected_detail(ws).unwrap());
        assert_eq!(ws.skills().len(), 8);
        s_tab.delete_selected_skill(ws).unwrap();
        assert_eq!(ws.skills().len(), 7);

        // Tab 3: Move slot 1 (Default id=2) up to slot 0 (Default id=1 moves to slot 1).
        assert!(s_tab.select_slot(1, ws));
        s_tab.move_selected_skill_up(ws).unwrap();
        assert_eq!(ws.skills()[0].id.as_deref(), Some("2"));
        assert_eq!(ws.skills()[1].id.as_deref(), Some("1"));

        // Tab 3: Saved protected Default (slot 0, id=2) 2-step replacement -> Original.
        assert!(s_tab.select_slot(0, ws));
        s_tab.toggle_advanced_replace(ws).unwrap();
        s_tab.begin_protected_replace_step1(ws).unwrap();
        s_tab
            .advance_protected_replace_step2(ws, ProtectedReplaceMode::InheritNameAndDescription)
            .unwrap();
        s_tab.update_protected_replace_draft("保護置換後技", "置換後説明 <>&");
        s_tab.confirm_protected_replace_step2(ws).unwrap();
        assert_eq!(ws.skills()[0].kind, SkillKind::Original);
        assert_eq!(ws.skills()[0].name.as_deref(), Some("保護置換後技"));
        assert!(ws.skills()[0].id.as_deref().unwrap().starts_with("sk"));

        // Tab 3: OriginalNeedsIdRepair (slot 3, empty ID) explicit consent repair.
        assert!(s_tab.select_slot(3, ws));
        s_tab.update_detail_draft(3, "修復後スキル", "修復確認済み", ws);
        assert!(!s_tab.apply_selected_detail(ws).unwrap()); // waits for explicit consent
        s_tab.confirm_id_repair(ws).unwrap();
        assert_eq!(ws.skills()[3].kind, SkillKind::Original);
        assert!(ws.skills()[3].id.as_deref().unwrap().starts_with("sk"));
        assert!(!s_tab.has_gui_uncommitted_changes());
    }

    #[test]
    fn g3d_01_cross_tab_multi_section_edit_save_reload_recovery_and_byte_preservation() {
        let dir = unique_temp_dir("g3d01");
        let rec_dir = dir.join("recovery");

        for (label, include_nr, mixed_crlf) in [
            ("legacy-no-nameReading-mixed-crlf", false, true),
            ("modern-with-nameReading-lf", true, false),
        ] {
            let src_bytes = build_rich_g3d_html(include_nr, mixed_crlf);
            let src_sha_before = sha256_bytes(&src_bytes);
            let src_path = dir.join(format!("{label}-src.html"));
            std::fs::write(&src_path, &src_bytes).expect("write src");

            let mut ws = {
                #[cfg(windows)]
                {
                    SheetWorkspace::open_file(
                        &src_path,
                        ProcessSaveGate::new(),
                        &sheet_app::WindowsSaveOps,
                    )
                    .expect("open_file")
                }
                #[cfg(not(windows))]
                {
                    SheetWorkspace::open_bytes(
                        format!("{label}-src.html"),
                        src_bytes.clone(),
                        ProcessSaveGate::new(),
                    )
                    .expect("open_bytes")
                }
            };
            let mut p_tab = PersonalityTabState::new().expect("p_tab");
            let mut s_tab = SkillTabState::new().expect("s_tab");

            // By approved NR-01/NR-02 contract, both legacy (absent) and modern (present) sheets
            // allow editing/adding `nameReading` unless structurally malformed.
            let expected = ExpectedCrossTabState::standard(false);
            assert!(ws.is_name_reading_editable(), "{label}");
            apply_cross_tab_edits(&mut ws, &mut p_tab, &mut s_tab, true);
            assert!(ws.dirty(), "{label}");
            // Checkpoint 1: immediately after edits.
            assert_workspace_matches_expected(&ws, &expected, &format!("{label}/after-edits"))
                .unwrap();

            // Redo clearing after Undo + new edit.
            let name_after_edits = ws.session().name_value().unwrap().to_owned();
            ws.edit_name("一時変更前").unwrap();
            assert!(ws.undo().unwrap());
            assert_eq!(ws.session().name_value().unwrap(), name_after_edits);
            ws.edit_name("分岐新規編集").unwrap();
            assert!(
                !ws.redo().unwrap(),
                "{label}: new edit must clear Redo stack"
            );
            assert!(ws.undo().unwrap());
            assert_eq!(ws.session().name_value().unwrap(), name_after_edits);

            // Simulated save failure MUST keep all in-memory edits & dirty intact for retry.
            let fail_dest = dir.join(format!("{label}-fail.html"));
            let before_fail_bytes = ws.render_draft_bytes().expect("render before fail");
            assert!(
                ws.save_as(&fail_dest, &SaveDestination::New, &FailingTempWriteSaveOps)
                    .is_err(),
                "{label}"
            );
            assert!(ws.dirty(), "{label}: dirty must persist after save failure");
            assert_eq!(
                ws.render_draft_bytes().expect("render after fail"),
                before_fail_bytes,
                "{label}"
            );

            // SSSE-DRAFT-2 recovery store round-trip BEFORE save (reproduces exact rendered bytes).
            let sub_rec_dir = rec_dir.join(label);
            let mut rec_store = RecoveryStore::open(&sub_rec_dir).expect("open recovery store");
            let cp = ws
                .save_recovery_checkpoint(&mut rec_store)
                .expect("write recovery checkpoint");
            assert!(cp.payload.starts_with("SSSE-DRAFT-2"), "{label}");

            let mut recovered_ws = {
                #[cfg(windows)]
                {
                    SheetWorkspace::open_file(
                        &src_path,
                        ProcessSaveGate::new(),
                        &sheet_app::WindowsSaveOps,
                    )
                    .expect("re-open src for recovery")
                }
                #[cfg(not(windows))]
                {
                    SheetWorkspace::open_bytes(
                        format!("{label}-src.html"),
                        src_bytes.clone(),
                        ProcessSaveGate::new(),
                    )
                    .expect("re-open src for recovery")
                }
            };
            let latest = rec_store.scan_latest_valid().expect("latest checkpoint");
            recovered_ws
                .apply_recovered_checkpoint(&latest)
                .expect("apply recovery checkpoint");
            assert!(recovered_ws.dirty(), "{label}: recovered state stays dirty");
            assert_eq!(
                recovered_ws.render_draft_bytes().expect("recovered bytes"),
                before_fail_bytes,
                "{label}: SSSE-DRAFT-2 recovery must reproduce identical bytes"
            );
            // Checkpoint 2: after SSSE-DRAFT-2 recovery.
            assert_workspace_matches_expected(
                &recovered_ws,
                &expected,
                &format!("{label}/after-recovery"),
            )
            .unwrap();

            // Save to a separate destination (8-stage NTFS save on Windows).
            let dest_path = dir.join(format!("{label}-saved.html"));
            #[cfg(windows)]
            let saved_bytes = {
                let outcome = ws
                    .save_as(
                        &dest_path,
                        &SaveDestination::New,
                        &sheet_app::WindowsSaveOps,
                    )
                    .expect("save_as");
                assert!(!ws.dirty(), "{label}");
                match outcome {
                    SaveOutcome::Saved { dest, .. } => assert_eq!(dest, dest_path),
                    other => panic!("{label}: unexpected save outcome: {other:?}"),
                }
                std::fs::read(&dest_path).expect("read saved")
            };
            #[cfg(not(windows))]
            let saved_bytes = {
                let b = ws.render_draft_bytes().expect("render");
                std::fs::write(&dest_path, &b).expect("write");
                b
            };

            // Original source SHA-256 MUST be byte-for-byte untouched.
            let src_after = std::fs::read(&src_path).expect("read src after");
            assert_eq!(sha256_bytes(&src_after), src_sha_before, "{label}");

            // Unedited sentinels, unknown JSON keys, unknown `li` attributes, and Unknown skill preserved.
            let saved_str = String::from_utf8(saved_bytes.clone()).expect("saved utf8");
            assert!(saved_str.contains("<!-- G3D-UNEDITED-FOOTER-SENTINEL -->"));
            assert!(saved_str.contains("\"xTopLevelUnknown\""));
            assert!(
                saved_str.contains("\"x-ai\": \"keep-ai\"")
                    || saved_str.contains("\"x-ai\":\"keep-ai\"")
            );
            assert!(
                saved_str.contains("\"x-unk\": \"keep-unk\"")
                    || saved_str.contains("\"x-unk\":\"keep-unk\"")
            );
            assert!(saved_str.contains("data-extra=\"unk\""));
            // Script escaping: `<script>` inside profile JSON must never appear unescaped.
            let script_start = saved_str
                .find("id=\"character-sheet-data\"")
                .expect("script tag");
            let script_end = saved_str[script_start..]
                .find("</script>")
                .expect("script close")
                + script_start;
            let script_body = &saved_str[script_start..script_end];
            assert!(
                !script_body.contains("<script>"),
                "{label}: raw <script> must be escaped inside character-sheet-data"
            );
            assert!(script_body.contains("\\u003cscript\\u003e"), "{label}");
            if mixed_crlf {
                assert!(saved_str.contains("\r\n"), "{label}: mixed CRLF preserved");
            }

            // Reload saved HTML cleanly with zero unexpected section mismatches.
            let reloaded = SheetWorkspace::open_bytes(
                format!("{label}-saved.html"),
                saved_bytes,
                ProcessSaveGate::new(),
            )
            .expect("reload saved HTML");
            assert!(reloaded.is_name_editable(), "{label}");
            assert!(reloaded.is_profile_editable(), "{label}");
            assert!(reloaded.is_name_reading_editable(), "{label}");
            assert_eq!(
                reloaded.session().name_value().unwrap(),
                "統合 試験キャラ <α>&\"'"
            );
            assert_eq!(reloaded.skills().len(), 7, "{label}");
            assert_eq!(reloaded.skills()[2].id.as_deref(), Some("ai_custom_alpha"));
            assert_eq!(reloaded.skills()[4].kind, SkillKind::Unknown);
            // Checkpoint 3: after Windows save_as reload (AUD-131).
            assert_workspace_matches_expected(
                &reloaded,
                &expected,
                &format!("{label}/after-save-reload"),
            )
            .unwrap();

            // AUD-131 negative self-verification on isolated copies: deliberate single-field
            // corruptions MUST all be detected by `assert_workspace_matches_expected`.
            let saved_for_neg = std::fs::read(&dest_path).expect("read saved for negative checks");
            {
                let mut neg = SheetWorkspace::open_bytes(
                    "neg-reading.html".to_owned(),
                    saved_for_neg.clone(),
                    ProcessSaveGate::new(),
                )
                .expect("open neg reading");
                neg.edit_name_reading("誤った読み仮名").unwrap();
                let err = assert_workspace_matches_expected(&neg, &expected, "neg-reading")
                    .expect_err("reading tamper must fail");
                assert!(err.contains("nameReading mismatch"), "got: {err}");
            }
            {
                let mut neg = SheetWorkspace::open_bytes(
                    "neg-status.html".to_owned(),
                    saved_for_neg.clone(),
                    ProcessSaveGate::new(),
                )
                .expect("open neg status");
                neg.edit_status_rank(StatusField::Strength, StatusRank::E)
                    .unwrap();
                let err = assert_workspace_matches_expected(&neg, &expected, "neg-status")
                    .expect_err("status tamper must fail");
                assert!(err.contains("status Strength mismatch"), "got: {err}");
            }
            {
                let mut neg = SheetWorkspace::open_bytes(
                    "neg-p-order.html".to_owned(),
                    saved_for_neg.clone(),
                    ProcessSaveGate::new(),
                )
                .expect("open neg personality order");
                let mut p_neg = PersonalityTabState::new().unwrap();
                p_neg.select_slot(1);
                p_neg.move_selected_up(&mut neg).unwrap();
                let err = assert_workspace_matches_expected(&neg, &expected, "neg-p-order")
                    .expect_err("personality order tamper must fail");
                assert!(err.contains("personality IDs/order mismatch"), "got: {err}");
            }
            {
                let mut neg = SheetWorkspace::open_bytes(
                    "neg-skill-desc.html".to_owned(),
                    saved_for_neg.clone(),
                    ProcessSaveGate::new(),
                )
                .expect("open neg skill desc");
                neg.edit_original_skill(2, "独自AI技改", "改ざん説明", false)
                    .unwrap();
                let err = assert_workspace_matches_expected(&neg, &expected, "neg-skill-desc")
                    .expect_err("skill description tamper must fail");
                assert!(err.contains("skill[2] description mismatch"), "got: {err}");
            }
            {
                let mut neg = SheetWorkspace::open_bytes(
                    "neg-skill-order.html".to_owned(),
                    saved_for_neg,
                    ProcessSaveGate::new(),
                )
                .expect("open neg skill order");
                neg.reorder_skills(vec![1, 0, 2, 3, 4, 5, 6]).unwrap();
                let err = assert_workspace_matches_expected(&neg, &expected, "neg-skill-order")
                    .expect_err("skill order tamper must fail");
                assert!(err.contains("skill[0]"), "got: {err}");
            }

            // AUD-72: post-save Undo MUST reject reverting saved ID repair (guidance check).
            #[cfg(windows)]
            {
                let mut undo_hits = 0usize;
                let mut hit_aud72 = false;
                while undo_hits < 32 {
                    match ws.undo() {
                        Ok(true) => undo_hits += 1,
                        Ok(false) => break,
                        Err(err) => {
                            let msg = err.to_string();
                            assert!(
                                msg.contains("cannot revert saved skill id/classification change")
                                    || msg.contains(AUD_72_UNDO_REPAIR_GUIDANCE),
                                "{label}: unexpected undo error: {msg}"
                            );
                            hit_aud72 = true;
                            break;
                        }
                    }
                }
                assert!(
                    hit_aud72,
                    "{label}: post-save Undo must hit AUD-72 saved ID repair guard"
                );
            }
        }

        // Section-isolated read-only sheet: mismatched Skills must NOT block editing or SSSE-DRAFT-2
        // recovery of Name, nameReading, Profile, Status, and Personalities (AUD-108).
        let ro_bytes = build_readonly_skills_html();
        let ro_rec_dir = rec_dir.join("ro-skills");
        let mut ro_store = RecoveryStore::open(&ro_rec_dir).expect("ro rec store");
        let mut ro_ws = SheetWorkspace::open_bytes(
            "ro-skills.html".to_owned(),
            ro_bytes.clone(),
            ProcessSaveGate::new(),
        )
        .expect("open ro skills");
        assert!(!ro_ws.is_skills_editable());
        assert!(ro_ws.is_name_editable());
        assert!(ro_ws.is_name_reading_editable());
        ro_ws.edit_name("読取専用隔離テスト").unwrap();
        ro_ws.edit_name_reading("どくしゅせんようかくり").unwrap();
        ro_ws
            .edit_status_rank(StatusField::MentalStrength, StatusRank::A)
            .unwrap();
        ro_ws
            .save_recovery_checkpoint(&mut ro_store)
            .expect("save ro checkpoint");
        let mut ro_re = SheetWorkspace::open_bytes(
            "ro-skills.html".to_owned(),
            ro_bytes,
            ProcessSaveGate::new(),
        )
        .expect("reopen ro skills");
        let ro_cp = ro_store.scan_latest_valid().expect("ro cp");
        ro_re
            .apply_recovered_checkpoint(&ro_cp)
            .expect("apply ro cp");
        let ro_out = String::from_utf8(ro_re.render_draft_bytes().unwrap()).unwrap();
        assert!(ro_out.contains("<li data-ro=\"keep\">不一致</li>"));
        assert_eq!(ro_re.session().name_value().unwrap(), "読取専用隔離テスト");
        assert_eq!(
            ro_re.session().name_reading_value().unwrap(),
            "どくしゅせんようかくり"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn g3d_02_windows_web_all_tab1_to_4_parity_and_roundtrip() {
        let dir = unique_temp_dir("g3d02");

        for (label, include_nr, mixed_crlf) in [
            ("legacy-parity", false, true),
            ("modern-parity", true, false),
        ] {
            let src_bytes = build_rich_g3d_html(include_nr, mixed_crlf);
            let src_path = dir.join(format!("{label}-src.html"));
            let win_dest = dir.join(format!("{label}-win.html"));
            std::fs::write(&src_path, &src_bytes).expect("write src");

            // AUD-130: This test runs on Windows and compares:
            //   (1) Windows native file-save path (`open_file` + `WindowsSaveOps::save_as`), vs.
            //   (2) Portable in-memory path (`open_bytes` + `render_draft_bytes`).
            // Distinct from (3) `wasm32` compilation checks, (4) Chrome/Edge/Firefox existing
            // Wasm prototype checks, and (5) future full-tab live-browser integration (unexecuted).
            let expected_base = ExpectedCrossTabState::standard(false);
            let expected_roundtrip = ExpectedCrossTabState::standard(true);

            // Path A: Windows native file open -> cross-tab edits -> atomic save_as.
            let mut win_ws = {
                #[cfg(windows)]
                {
                    SheetWorkspace::open_file(
                        &src_path,
                        ProcessSaveGate::new(),
                        &sheet_app::WindowsSaveOps,
                    )
                    .expect("win open_file")
                }
                #[cfg(not(windows))]
                {
                    SheetWorkspace::open_bytes(
                        format!("{label}-src.html"),
                        src_bytes.clone(),
                        ProcessSaveGate::new(),
                    )
                    .expect("win fallback open_bytes")
                }
            };
            let mut win_p = PersonalityTabState::new().unwrap();
            let mut win_s = SkillTabState::new().unwrap();
            apply_cross_tab_edits(&mut win_ws, &mut win_p, &mut win_s, true);

            let win_bytes = {
                #[cfg(windows)]
                {
                    win_ws
                        .save_as(&win_dest, &SaveDestination::New, &sheet_app::WindowsSaveOps)
                        .expect("win save_as");
                    std::fs::read(&win_dest).expect("read win saved")
                }
                #[cfg(not(windows))]
                {
                    let b = win_ws.render_draft_bytes().expect("win render");
                    std::fs::write(&win_dest, &b).expect("write win fallback");
                    b
                }
            };

            // Path B: Portable in-memory open_bytes -> identical edits -> render_draft_bytes.
            let mut web_ws = SheetWorkspace::open_bytes(
                format!("{label}-src.html"),
                src_bytes,
                ProcessSaveGate::new(),
            )
            .expect("web open_bytes");
            let mut web_p = PersonalityTabState::new().unwrap();
            let mut web_s = SkillTabState::new().unwrap();
            apply_cross_tab_edits(&mut web_ws, &mut web_p, &mut web_s, true);
            assert_workspace_matches_expected(
                &win_ws,
                &expected_base,
                &format!("{label}/win-after-edits"),
            )
            .unwrap();
            assert_workspace_matches_expected(
                &web_ws,
                &expected_base,
                &format!("{label}/portable-after-edits"),
            )
            .unwrap();
            let web_bytes = web_ws.render_draft_bytes().expect("web render_draft_bytes");

            assert_eq!(
                win_bytes.len(),
                web_bytes.len(),
                "{label}: byte length mismatch Windows vs portable memory path"
            );
            assert_eq!(
                sha256_bytes(&win_bytes),
                sha256_bytes(&web_bytes),
                "{label}: SHA-256 mismatch Windows vs portable memory path"
            );
            assert_eq!(
                win_bytes, web_bytes,
                "{label}: raw bytes must be 100% identical across Windows file-save and portable memory paths"
            );
            // Checkpoint 4: reload portable memory output independently.
            let portable_reloaded = SheetWorkspace::open_bytes(
                format!("{label}-portable.html"),
                web_bytes,
                ProcessSaveGate::new(),
            )
            .expect("reload portable bytes");
            assert_workspace_matches_expected(
                &portable_reloaded,
                &expected_base,
                &format!("{label}/portable-reload"),
            )
            .unwrap();

            // Bidirectional round-trip: Windows file -> portable memory -> Windows file.
            let mut web_hop = SheetWorkspace::open_bytes(
                format!("{label}-win.html"),
                win_bytes.clone(),
                ProcessSaveGate::new(),
            )
            .expect("web reopen win output");
            web_hop
                .edit_profile_field(ProfileField::OtherFeatures, "Web往復追補 <>&")
                .unwrap();
            let web_hop_bytes = web_hop.render_draft_bytes().expect("web hop bytes");
            let web_hop_path = dir.join(format!("{label}-web-hop.html"));
            std::fs::write(&web_hop_path, &web_hop_bytes).expect("write web hop");

            let win_final = {
                #[cfg(windows)]
                {
                    SheetWorkspace::open_file(
                        &web_hop_path,
                        ProcessSaveGate::new(),
                        &sheet_app::WindowsSaveOps,
                    )
                    .expect("win reopen web hop")
                }
                #[cfg(not(windows))]
                {
                    SheetWorkspace::open_bytes(
                        format!("{label}-web-hop.html"),
                        web_hop_bytes.clone(),
                        ProcessSaveGate::new(),
                    )
                    .expect("win reopen fallback")
                }
            };
            assert_eq!(
                win_final
                    .session()
                    .profile_value(ProfileField::OtherFeatures),
                Some("Web往復追補 <>&")
            );
            assert_eq!(win_final.skills().len(), 7);
            assert_eq!(win_final.skills()[2].id.as_deref(), Some("ai_custom_alpha"));
            // Checkpoint 5: after Windows -> portable -> Windows round-trip (AUD-131).
            assert_workspace_matches_expected(
                &win_final,
                &expected_roundtrip,
                &format!("{label}/roundtrip-final"),
            )
            .unwrap();
            let win_final_str = String::from_utf8(win_final.render_draft_bytes().unwrap()).unwrap();
            assert!(win_final_str.contains("\"xTopLevelUnknown\""));
            assert!(win_final_str.contains("data-extra=\"unk\""));
            if mixed_crlf {
                assert!(win_final_str.contains("\r\n"));
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn g3d_03_real_window_cross_tab_compare_window_and_focus_integration() {
        use crate::g2_editor::CloseRequestDecision;
        use crate::shell::{G1ShellState, TabId};
        use crate::{MainWindow, bind_shell_keys, build_window_options};
        use gpui_kit::*;
        use sheet_app::{AppSettings, SettingsStore, StartupDisplayMode};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        if std::env::var_os("SAGA_SEEKER_RUN_REAL_GPUI_WINDOW").is_none() {
            println!(
                "[R4-G3D] CI_SKIPPED_REAL_WINDOW: g3d_03 real GPUI window cross-tab integration test not executed (SAGA_SEEKER_RUN_REAL_GPUI_WINDOW=1 unset; NOT counted as real-window pass)."
            );
            return;
        }

        fn send_key(window: &mut Window, key: &'static str, cx: &mut App) {
            let mut ks = Keystroke::parse(key).expect("parse keystroke");
            ks.key_char = None;
            window.dispatch_event(
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: ks.clone(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                cx,
            );
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: ks }), cx);
        }

        fn click_bounds(window: &mut Window, bounds: Bounds<Pixels>, cx: &mut App) {
            let pos = bounds.center();
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: pos,
                    pressed_button: None,
                    modifiers: Modifiers::default(),
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: pos,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: pos,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                }),
                cx,
            );
        }

        async fn pump(win: &AnyWindowHandle, cx: &mut AsyncApp) {
            win.update(cx, |_, window, _| window.refresh()).unwrap();
            cx.background_executor()
                .timer(std::time::Duration::from_millis(60))
                .await;
        }

        let dir = unique_temp_dir("g3d03");
        let store = SettingsStore::new(dir.join("settings.ini"));
        let state = G1ShellState::from_settings(AppSettings::default(), false);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let opts = build_window_options(StartupDisplayMode::Windowed);

        gpui_kit::application().run(move |cx| {
            gpui_kit::init(cx);
            bind_shell_keys(cx);
            let task = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut mw = MainWindow::with_state(state, store, None, None, window, cx);
                    mw.open_sheet_from_bytes(
                        "g3d-win.html".to_owned(),
                        build_rich_g3d_html(true, false),
                        window,
                        cx,
                    )
                    .expect("open g3d html");
                    mw
                })
            });
            cx.spawn(async move |cx| {
                let (main_win, view) = task.await.expect("open main window");
                pump(&main_win, cx).await;

                // 1. Tab 1 layout: `読み仮名（任意）` row MUST sit visually strictly below `名前`.
                let (name_row_b, reading_row_b) = view.read_with(cx, |v, _| {
                    let m = v.test_shell_bounds.borrow();
                    (
                        m.get("row-name").copied().expect("row-name bounds"),
                        m.get("row-name-reading")
                            .copied()
                            .expect("row-name-reading bounds"),
                    )
                });
                assert!(
                    reading_row_b.origin.y > name_row_b.origin.y,
                    "nameReading ({}) must be below name ({})",
                    reading_row_b.origin.y,
                    name_row_b.origin.y
                );

                // 2. Focus `name_input`, edit Name, then CLICK `tab-skills` button in tab_bar.
                //    `Ctrl+Z` / `Ctrl+Y` / `Alt+1` MUST still fire through `G1Shell` after unmounting `name_input`!
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let fh = v.name_input.read(cx).focus_handle(cx);
                            window.focus(&fh, cx);
                            v.name_input.update(cx, |s, cx| {
                                s.replace_text_in_range(None, "マウス切替前名", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let tab_skills_b = view
                    .read_with(cx, |v, _| {
                        v.test_shell_bounds
                            .borrow()
                            .get("tab-skills")
                            .copied()
                            .expect("tab-skills bounds")
                    });
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, tab_skills_b, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(view.read_with(cx, |v, _| v.state.active_tab()), TabId::Skills);

                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-z", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .session()
                        .name_value()
                        .unwrap_or("")
                        .to_owned()),
                    "",
                    "Ctrl+Z MUST work immediately after mouse-clicking tab_bar away from a focused input"
                );
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-y", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v
                        .workspace
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .session()
                        .name_value()
                        .unwrap_or("")
                        .to_owned()),
                    "マウス切替前名"
                );

                // 3. On Tab 3, open catalog (Ctrl+F), pick vacant slot 6, press Enter inside search input
                //    (closes & unmounts catalog). Next keyboard action (`alt-4`) MUST still fire!
                view.update(cx, |v, cx| {
                    let ws = v.workspace.as_ref().unwrap().read(cx);
                    assert!(v.skill_tab.select_slot(6, ws));
                });
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "ctrl-f", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert!(view.read_with(cx, |v, _| v.skill_tab.is_catalog_open()));
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                assert!(!view.read_with(cx, |v, _| v.skill_tab.is_catalog_open()));
                // Immediately dispatch `alt-4` with NO manual re-focus helper!
                main_win
                    .update(cx, |_, window, cx| send_key(window, "alt-4", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::Personalities,
                    "Alt+4 MUST work immediately after catalog apply unmounts catalog_panel"
                );

                // 4. Add a second personality via real keyboard on Tab 4 (index 0 is already assigned).
                main_win
                    .update(cx, |_, window, cx| {
                        send_key(window, "ctrl-f", cx);
                        send_key(window, "down", cx);
                        send_key(window, "down", cx);
                        send_key(window, "enter", cx);
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                let p_count = view.read_with(cx, |v, cx| {
                    v.workspace.as_ref().unwrap().read(cx).personalities().len()
                });
                assert!(p_count >= 2);

                // 5. Return to Tab 3, leave an uncommitted detail draft on slot 2 (`ai_custom_alpha`),
                //    switch to Tab 1 via real keystroke, verify draft survives & blocks close/open.
                main_win
                    .update(cx, |_, window, cx| send_key(window, "alt-3", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            let ws = v.workspace.as_ref().unwrap().read(cx);
                            assert!(v.skill_tab.select_slot(2, ws));
                            v.sync_skill_detail_inputs(window, cx);
                            v.skill_name_input.update(cx, |s, cx| {
                                let len = s.value().len();
                                s.replace_text_in_range(Some(0..len), "横断未反映", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                main_win
                    .update(cx, |_, window, cx| send_key(window, "alt-1", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                view.read_with(cx, |v, cx| {
                    assert!(v.skill_tab.has_gui_uncommitted_changes());
                    assert_eq!(
                        v.evaluate_close_request(cx),
                        CloseRequestDecision::ConfirmUnsavedDiscard
                    );
                });

                // 6. Real click `g2-detach-compare` -> verify CompareWindow opens and reflects
                //    shared Workspace personality summary (reopen lifecycle is covered by
                //    `aud_94_95_real_window_compare_lifecycle_and_ime_close_guard`, CompareWindow
                //    Ctrl+Z/Ctrl+Y & AUD-128 hold by `aud_125_126_...`, and OS-native human
                //    dialog/close checks by `M-G3-02` [`未判定`]).
                let detach_b = view.read_with(cx, |v, _| {
                    v.test_shell_bounds
                        .borrow()
                        .get("g2-detach-compare")
                        .copied()
                        .expect("g2-detach-compare bounds")
                });
                main_win
                    .update(cx, |_, window, cx| click_bounds(window, detach_b, cx))
                    .unwrap();
                pump(&main_win, cx).await;
                pump(&main_win, cx).await;
                let (cmp_handle, cmp_view) = view.read_with(cx, |v, _| {
                    let entry = v
                        .detached_compare
                        .as_ref()
                        .expect("detached compare opened");
                    (entry.handle, entry.view.clone())
                });
                cmp_handle
                    .update(cx, |_, _, cx| {
                        let cmp_entity = cmp_view.upgrade().expect("cmp alive");
                        let summary = format_personality_summary(
                            cmp_entity.read(cx).workspace.read(cx).personalities(),
                        );
                        assert!(summary.contains(&format!("{p_count}/6 件")));
                    })
                    .unwrap();

                // Real IME composition on Tab 1 `name_reading_input` blocks both tab switch & close.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.name_reading_input.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(
                                    None,
                                    "へんかんちゅう",
                                    None,
                                    window,
                                    cx,
                                );
                            });
                        });
                    })
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, cx| v.evaluate_close_request(cx)),
                    CloseRequestDecision::BlockImeComposing
                );
                main_win
                    .update(cx, |_, window, cx| send_key(window, "alt-2", cx))
                    .unwrap();
                pump(&main_win, cx).await;
                assert_eq!(
                    view.read_with(cx, |v, _| v.state.active_tab()),
                    TabId::BasicInfo
                );
                // Cancel IME preedit.
                main_win
                    .update(cx, |_, window, cx| {
                        view.update(cx, |v, cx| {
                            v.name_reading_input.update(cx, |s, cx| {
                                s.unmark_text(window, cx);
                                s.set_value("", window, cx);
                            });
                        });
                    })
                    .unwrap();
                pump(&main_win, cx).await;

                // Close CompareWindow cleanly and quit.
                let _ = cmp_handle.update(cx, |_, w, _| w.remove_window());
                pump(&main_win, cx).await;
                view.update(cx, |v, cx| {
                    let _ = v.reconcile_detached_compare(cx);
                    assert!(v.detached_compare.is_none());
                });

                done_flag.store(true, Ordering::SeqCst);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert!(
            done.load(Ordering::SeqCst),
            "g3d_03 real-window test must complete"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
