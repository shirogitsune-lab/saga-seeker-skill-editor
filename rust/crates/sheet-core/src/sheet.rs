// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Character sheet domain model, 9-section diagnostic baseline, sparse draft,
//! and verified byte-preserving renderer (R3-S1).

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use crate::CoreError;
use crate::escape::{
    decode_plain_html_text, decode_profile_html, encode_profile_html,
    encode_script_safe_json_string, normalize_newlines,
};
use crate::html::{
    ElementSpan, find_direct_lis, find_unique_descendant_by_attrs, find_unique_element_by_id,
    find_unique_script_json, find_unique_start_tag_by_id,
};
use crate::json::{JsonNode, JsonObject, parse_json};
use crate::span::{ByteSpan, PatchPlan};

/// Maximum accepted HTML input size (64 MiB).
pub const MAX_HTML_BYTES: usize = 64 * 1024 * 1024;

const EMPTY_DISPLAY: &str = "（未入力）";

/// Immutable original HTML bytes owned via `Arc<[u8]>` (converted once at load boundary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalBytes(Arc<[u8]>);

impl OriginalBytes {
    pub fn from_vec(raw: Vec<u8>) -> Self {
        Self(Arc::from(raw))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn as_arc(&self) -> Arc<[u8]> {
        Arc::clone(&self.0)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The 9 independent diagnostic sections in canonical v2.3.0 order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SectionName {
    Name,
    Profile,
    Status,
    Icon,
    Skills,
    Personalities,
    Memories,
    VoiceId,
    SubIcons,
}

impl SectionName {
    pub const ALL: [Self; 9] = [
        Self::Name,
        Self::Profile,
        Self::Status,
        Self::Icon,
        Self::Skills,
        Self::Personalities,
        Self::Memories,
        Self::VoiceId,
        Self::SubIcons,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Profile => "profile",
            Self::Status => "status",
            Self::Icon => "icon",
            Self::Skills => "skills",
            Self::Personalities => "personalities",
            Self::Memories => "memories",
            Self::VoiceId => "voiceId",
            Self::SubIcons => "subIcons",
        }
    }
}

/// The 7 profile fields in canonical order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProfileField {
    BasicSettings,
    Appearance,
    Personality,
    SpeechStyle,
    Background,
    TalentsAndRole,
    OtherFeatures,
}

impl ProfileField {
    pub const ALL: [Self; 7] = [
        Self::BasicSettings,
        Self::Appearance,
        Self::Personality,
        Self::SpeechStyle,
        Self::Background,
        Self::TalentsAndRole,
        Self::OtherFeatures,
    ];

    pub const fn json_key(self) -> &'static str {
        match self {
            Self::BasicSettings => "basicSettings",
            Self::Appearance => "appearance",
            Self::Personality => "personality",
            Self::SpeechStyle => "speechStyle",
            Self::Background => "background",
            Self::TalentsAndRole => "talentsAndRole",
            Self::OtherFeatures => "otherFeatures",
        }
    }

    pub const fn data_tab_key(self) -> &'static str {
        match self {
            Self::BasicSettings => "Basic Settings",
            Self::Appearance => "Appearance",
            Self::Personality => "Personality",
            Self::SpeechStyle => "Speaking Style",
            Self::Background => "Background",
            Self::TalentsAndRole => "Special Skills & Role",
            Self::OtherFeatures => "Other Traits",
        }
    }
}

const STATUS_FIELDS: [(&str, &str); 6] = [
    ("strength", "Strength"),
    ("endurance", "Endurance"),
    ("intelligence", "Intelligence"),
    ("mentalStrength", "Willpower"),
    ("agility", "Agility"),
    ("luck", "Luck"),
];

fn status_rank_level(rank: &str) -> Option<usize> {
    match rank {
        "E" => Some(1),
        "D" => Some(2),
        "C" => Some(3),
        "B" => Some(4),
        "A" => Some(5),
        "S" => Some(6),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    None,
    Error,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Error => "error",
        }
    }
}

/// Load-time diagnostic baseline for one section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionDiagnostic {
    pub section: SectionName,
    pub editable: bool,
    pub diagnostic_codes: Vec<String>,
    pub severity: Severity,
    pub json_count: Option<usize>,
    pub html_count: Option<usize>,
    pub position_consistent: Option<bool>,
    pub json_bytes: Vec<u8>,
    pub html_bytes: Vec<u8>,
    pub read_only_reason: String,
}

#[derive(PartialEq, Eq)]
struct InvariantFacts<'a> {
    codes: &'a [String],
    severity: Severity,
    json_count: Option<usize>,
    html_count: Option<usize>,
    position_consistent: Option<bool>,
    reason: &'a str,
}

impl SectionDiagnostic {
    fn invariant_facts(&self) -> InvariantFacts<'_> {
        InvariantFacts {
            codes: &self.diagnostic_codes,
            severity: self.severity,
            json_count: self.json_count,
            html_count: self.html_count,
            position_consistent: self.position_consistent,
            reason: &self.read_only_reason,
        }
    }
}

/// Immutable diagnostic baseline across all 9 sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticBaseline {
    sections: Vec<SectionDiagnostic>,
}

impl DiagnosticBaseline {
    pub fn sections(&self) -> &[SectionDiagnostic] {
        &self.sections
    }

    pub fn section(&self, name: SectionName) -> &SectionDiagnostic {
        // Invariant: `load_character_sheet` always populates all 9 sections in `SectionName::ALL` order.
        let idx = SectionName::ALL
            .iter()
            .position(|&s| s == name)
            .unwrap_or(0);
        &self.sections[idx]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProfileFieldSlot {
    json_value_span: ByteSpan,
    html_content_span: ByteSpan,
    value: String,
}

/// Loaded, verified character sheet retaining immutable original bytes and byte spans.
#[derive(Debug, Clone)]
pub struct CharacterSheet {
    raw: OriginalBytes,
    format_version: Option<String>,
    whole_sheet_read_only: bool,
    diagnostic_baseline: DiagnosticBaseline,
    profile_slots: BTreeMap<ProfileField, ProfileFieldSlot>,
}

impl CharacterSheet {
    pub fn raw_bytes(&self) -> &[u8] {
        self.raw.as_bytes()
    }

    pub fn original_bytes(&self) -> &OriginalBytes {
        &self.raw
    }

    pub fn format_version(&self) -> Option<&str> {
        self.format_version.as_deref()
    }

    pub fn whole_sheet_read_only(&self) -> bool {
        self.whole_sheet_read_only
    }

    pub fn diagnostic_baseline(&self) -> &DiagnosticBaseline {
        &self.diagnostic_baseline
    }

    pub fn is_section_editable(&self, section: SectionName) -> bool {
        !self.whole_sheet_read_only && self.diagnostic_baseline.section(section).editable
    }

    pub fn profile_value(&self, field: ProfileField) -> Option<&str> {
        self.profile_slots.get(&field).map(|s| s.value.as_str())
    }
}

/// Sparse edit intent relative to a [`CharacterSheet`] baseline.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharacterSheetDraft {
    profile_edits: BTreeMap<ProfileField, String>,
}

impl CharacterSheetDraft {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records or clears an edit for a profile field against `baseline`.
    ///
    /// Restoring the exact baseline value removes the sparse edit so `has_changes()` becomes `false`.
    pub fn set_profile_field(
        &mut self,
        baseline: &CharacterSheet,
        field: ProfileField,
        new_value: impl Into<String>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Profile) {
            return Err(CoreError::SectionReadOnly(SectionName::Profile));
        }
        let Some(base_val) = baseline.profile_value(field) else {
            return Err(CoreError::SectionReadOnly(SectionName::Profile));
        };
        let new_value = new_value.into();
        if new_value == base_val {
            self.profile_edits.remove(&field);
        } else {
            self.profile_edits.insert(field, new_value);
        }
        Ok(())
    }

    pub fn has_changes(&self) -> bool {
        !self.profile_edits.is_empty()
    }

    pub fn clear(&mut self) {
        self.profile_edits.clear();
    }

    pub fn profile_value<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        field: ProfileField,
    ) -> Option<&'a str> {
        if let Some(edited) = self.profile_edits.get(&field) {
            Some(edited.as_str())
        } else {
            baseline.profile_value(field)
        }
    }

    pub fn edited_profile_fields(&self) -> &BTreeMap<ProfileField, String> {
        &self.profile_edits
    }
}

/// Verification metrics returned from [`render_and_verify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReport {
    pub unchanged_segment_count: usize,
    pub verified_unchanged_bytes: usize,
    pub patch_count: usize,
}

/// Verified output of [`render_and_verify`], containing both raw bytes and the reloaded sheet.
#[derive(Debug, Clone)]
pub struct RenderedSheet {
    bytes: Vec<u8>,
    reloaded: CharacterSheet,
    report: VerificationReport,
}

impl RenderedSheet {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn reloaded(&self) -> &CharacterSheet {
        &self.reloaded
    }

    pub fn report(&self) -> &VerificationReport {
        &self.report
    }
}

/// Loads a character sheet from raw HTML bytes without executing scripts or normalizing input.
pub fn load_character_sheet(raw_vec: Vec<u8>) -> Result<CharacterSheet, CoreError> {
    if raw_vec.len() > MAX_HTML_BYTES {
        return Err(CoreError::InputTooLarge {
            actual: raw_vec.len(),
            max: MAX_HTML_BYTES,
        });
    }
    let raw = OriginalBytes::from_vec(raw_vec);
    let raw_bytes = raw.as_bytes();

    let script_span = find_unique_script_json(raw_bytes)?;
    let skills_ul_span = find_unique_element_by_id(raw_bytes, "skills-value", Some("ul"))?;

    let json_bytes = script_span.content.slice(raw_bytes)?;
    let root_node = parse_json(json_bytes)?;
    let root_obj = root_node
        .as_object()
        .ok_or_else(|| CoreError::InvalidJson("JSON root is not an object".to_owned()))?;

    let data_member = root_obj
        .get("data")
        .ok_or_else(|| CoreError::InvalidJson("character-sheet-data.data is missing".to_owned()))?;
    let data_obj = data_member.value.as_object().ok_or_else(|| {
        CoreError::InvalidJson("character-sheet-data.data is not an object".to_owned())
    })?;

    // Skills must be an array of objects (v2.3.0 load-time structural precondition).
    let skills_arr = data_obj
        .get("skills")
        .and_then(|m| m.value.as_array())
        .filter(|arr| arr.iter().all(|item| item.as_object().is_some()))
        .ok_or_else(|| {
            CoreError::InvalidJson(
                "character-sheet-data.data.skills is not a list of objects".to_owned(),
            )
        })?;

    // Determine whole-sheet read-only state (root ambiguity or unsupported formatVersion).
    let known_section_keys: HashSet<&str> = SectionName::ALL.iter().map(|s| s.as_str()).collect();
    let unassignable_data_dup = data_obj
        .duplicate_keys
        .iter()
        .any(|k| !known_section_keys.contains(k.as_str()));
    let ambiguous_root = root_obj.has_duplicate_key("data")
        || root_obj.has_duplicate_key("formatVersion")
        || unassignable_data_dup;

    let format_version_member = root_obj.get("formatVersion");
    let format_version = format_version_member.and_then(|m| m.value.as_str().map(str::to_owned));
    let unsupported_version =
        format_version_member.is_some() && format_version.as_deref() != Some("1.0.0");

    let whole_sheet_read_only = ambiguous_root || unsupported_version;
    let (whole_code, whole_reason) = if ambiguous_root {
        (
            Some("ambiguous-json-root"),
            "キャラクターシートの設定範囲を一意に確認できません",
        )
    } else if unsupported_version {
        (
            Some("unknown-format-version"),
            "unknown or unsupported formatVersion",
        )
    } else {
        (None, "")
    };

    let mut sections = Vec::with_capacity(9);

    // 1. name
    sections.push(diagnose_name(
        raw_bytes,
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 2. profile
    let (profile_diag, profile_slots) = diagnose_profile(
        raw_bytes,
        json_bytes,
        script_span.content.start(),
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(profile_diag);

    // 3. status
    sections.push(diagnose_status(
        raw_bytes,
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 4. icon
    sections.push(diagnose_icon(
        raw_bytes,
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 5. skills
    sections.push(diagnose_skills(
        raw_bytes,
        json_bytes,
        data_obj,
        skills_arr,
        &skills_ul_span,
        whole_code,
        whole_reason,
    ));

    // 6. personalities (independent of skills read-only per ADR 0016!)
    sections.push(diagnose_personalities(
        raw_bytes,
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 7. memories
    sections.push(diagnose_memories(
        raw_bytes,
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 8. voiceId
    sections.push(diagnose_voice_id(
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    // 9. subIcons
    sections.push(diagnose_sub_icons(
        json_bytes,
        data_obj,
        whole_code,
        whole_reason,
    ));

    Ok(CharacterSheet {
        raw,
        format_version,
        whole_sheet_read_only,
        diagnostic_baseline: DiagnosticBaseline { sections },
        profile_slots,
    })
}

/// Renders a sparse draft using local byte patches, verifies every unpatched byte segment
/// byte-for-byte, and reloads the output to confirm diagnostic and read-only preservation.
pub fn render_and_verify(
    sheet: &CharacterSheet,
    draft: &CharacterSheetDraft,
) -> Result<RenderedSheet, CoreError> {
    if !draft.has_changes() {
        let bytes = sheet.raw_bytes().to_vec();
        let reloaded = load_character_sheet(bytes.clone())?;
        return Ok(RenderedSheet {
            report: VerificationReport {
                unchanged_segment_count: 1,
                verified_unchanged_bytes: bytes.len(),
                patch_count: 0,
            },
            bytes,
            reloaded,
        });
    }

    if sheet.whole_sheet_read_only() {
        return Err(CoreError::WholeSheetReadOnly);
    }
    if !sheet.is_section_editable(SectionName::Profile) {
        return Err(CoreError::SectionReadOnly(SectionName::Profile));
    }

    let mut plan = PatchPlan::new();
    let mut patch_count = 0usize;

    for (&field, new_value) in draft.edited_profile_fields() {
        let slot = sheet
            .profile_slots
            .get(&field)
            .ok_or(CoreError::SectionReadOnly(SectionName::Profile))?;
        let json_replacement = encode_script_safe_json_string(new_value);
        let display_value = if new_value.is_empty() {
            EMPTY_DISPLAY
        } else {
            new_value.as_str()
        };
        let html_replacement = encode_profile_html(display_value);

        plan.push(slot.json_value_span, json_replacement);
        plan.push(slot.html_content_span, html_replacement);
        patch_count += 2;
    }

    let patched = plan.apply_and_verify(sheet.raw_bytes())?;
    let reloaded = load_character_sheet(patched.bytes.clone())?;

    // Post-render semantic & diagnostic preservation validation (v2.3.0 parity)
    if reloaded.whole_sheet_read_only() {
        return Err(CoreError::PostRenderValidation(
            "rendered sheet became whole-sheet read-only".to_owned(),
        ));
    }
    if reloaded.format_version() != sheet.format_version() {
        return Err(CoreError::PostRenderValidation(
            "formatVersion changed during rendering".to_owned(),
        ));
    }

    for &sec_name in &SectionName::ALL {
        let base_sec = sheet.diagnostic_baseline().section(sec_name);
        let cand_sec = reloaded.diagnostic_baseline().section(sec_name);

        if base_sec.editable {
            if !cand_sec.editable {
                return Err(CoreError::PostRenderValidation(format!(
                    "editable section {} became read-only after render",
                    sec_name.as_str()
                )));
            }
            if matches!(sec_name, SectionName::VoiceId | SectionName::SubIcons)
                && cand_sec.json_bytes != base_sec.json_bytes
            {
                return Err(CoreError::PostRenderValidation(format!(
                    "unchanged {} bytes changed during rendering",
                    sec_name.as_str()
                )));
            }
        } else {
            if cand_sec.json_bytes != base_sec.json_bytes
                || cand_sec.html_bytes != base_sec.html_bytes
            {
                return Err(CoreError::PostRenderValidation(format!(
                    "read-only section {} bytes changed during rendering",
                    sec_name.as_str()
                )));
            }
            if cand_sec.invariant_facts() != base_sec.invariant_facts() {
                return Err(CoreError::PostRenderValidation(format!(
                    "read-only section {} diagnostics changed during rendering",
                    sec_name.as_str()
                )));
            }
        }
    }

    // Confirm edited profile values reloaded accurately.
    for (&field, expected) in draft.edited_profile_fields() {
        let actual = reloaded.profile_value(field);
        if actual != Some(expected.as_str()) {
            return Err(CoreError::PostRenderValidation(format!(
                "reloaded profile field {} did not match drafted value",
                field.json_key()
            )));
        }
    }

    Ok(RenderedSheet {
        bytes: patched.bytes,
        reloaded,
        report: VerificationReport {
            unchanged_segment_count: patched.unchanged_segment_count,
            verified_unchanged_bytes: patched.verified_unchanged_bytes,
            patch_count,
        },
    })
}

fn data_field_bytes(json_bytes: &[u8], data_obj: &JsonObject, key: &str) -> Vec<u8> {
    data_obj
        .get(key)
        .and_then(|m| m.value.span.slice(json_bytes).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default()
}

fn section_has_dup_key(data_obj: &JsonObject, key: &str) -> bool {
    if data_obj.has_duplicate_key(key) {
        return true;
    }
    data_obj
        .get(key)
        .is_some_and(|m| m.value.contains_duplicate_keys())
}

struct WholeRoContext<'a> {
    code: &'a str,
    reason: &'a str,
}

fn make_whole_ro_section(
    section: SectionName,
    ctx: WholeRoContext<'_>,
    json_bytes: Vec<u8>,
    html_bytes: Vec<u8>,
    counts: (Option<usize>, Option<usize>),
    position_consistent: Option<bool>,
) -> SectionDiagnostic {
    SectionDiagnostic {
        section,
        editable: false,
        diagnostic_codes: vec![ctx.code.to_owned()],
        severity: Severity::Error,
        json_count: counts.0,
        html_count: counts.1,
        position_consistent,
        json_bytes,
        html_bytes,
        read_only_reason: ctx.reason.to_owned(),
    }
}

fn diagnose_name(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "name");
    let name_elem = find_unique_element_by_id(raw_html, "name-value", None).ok();
    let html_bytes = name_elem
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let json_val = data_obj.get("name").and_then(|m| m.value.as_str());
    let dup = section_has_dup_key(data_obj, "name");
    let displayed = name_elem
        .as_ref()
        .and_then(|e| e.content.slice(raw_html).ok())
        .and_then(decode_plain_html_text);

    let pos_ok = match (json_val, displayed.as_deref()) {
        (Some(j), Some(h)) => j == h || (j.is_empty() && (h.is_empty() || h == EMPTY_DISPLAY)),
        _ => false,
    };

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Name,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (None, None),
            Some(pos_ok),
        );
    }

    if dup {
        return SectionDiagnostic {
            section: SectionName::Name,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }

    if json_val.is_none() {
        return SectionDiagnostic {
            section: SectionName::Name,
            editable: false,
            diagnostic_codes: vec!["invalid-json-section".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "data.name has an unsupported type".to_owned(),
        };
    }

    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Name,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "JSON and HTML name values do not match".to_owned(),
        };
    }

    SectionDiagnostic {
        section: SectionName::Name,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count: None,
        html_count: None,
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn diagnose_profile(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<(SectionDiagnostic, BTreeMap<ProfileField, ProfileFieldSlot>), CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "profile");
    let detail_elem = find_unique_element_by_id(raw_html, "detail", None).ok();
    let html_bytes = detail_elem
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let dup = section_has_dup_key(data_obj, "profile");
    let profile_obj = data_obj.get("profile").and_then(|m| m.value.as_object());

    let mut json_valid = profile_obj.is_some();
    if let Some(pobj) = profile_obj {
        for &field in &ProfileField::ALL {
            if pobj
                .get(field.json_key())
                .and_then(|m| m.value.as_str())
                .is_none()
            {
                json_valid = false;
                break;
            }
        }
    }

    let mut slots = BTreeMap::new();
    let mut pos_ok = false;
    let mut mismatch_reason = String::new();

    if json_valid && let (Some(pobj), Some(detail)) = (profile_obj, detail_elem.as_ref()) {
        pos_ok = true;
        for &field in &ProfileField::ALL {
            let member = match pobj.get(field.json_key()) {
                Some(m) => m,
                None => {
                    pos_ok = false;
                    mismatch_reason = format!("data.profile.{} is missing", field.json_key());
                    break;
                }
            };
            let json_str = member.value.as_str().unwrap_or("");
            let tab_elem = match find_unique_descendant_by_attrs(
                raw_html,
                detail,
                "div",
                &[
                    ("class", "tab-content"),
                    ("data-tab-key", field.data_tab_key()),
                ],
            ) {
                Ok(e) => e,
                Err(err) => {
                    pos_ok = false;
                    mismatch_reason = err.to_string();
                    break;
                }
            };
            let inner = tab_elem.content.slice(raw_html)?;
            let displayed = decode_profile_html(inner);
            let matches = match displayed.as_deref() {
                Some(h) => {
                    normalize_newlines(h) == normalize_newlines(json_str)
                        || (json_str.is_empty() && (h.is_empty() || h == EMPTY_DISPLAY))
                }
                None => false,
            };
            if !matches {
                pos_ok = false;
                mismatch_reason = format!(
                    "JSON and HTML profile values do not match for {}",
                    field.json_key()
                );
                break;
            }
            let abs_json_span = member
                .value
                .span
                .offset_by(script_content_offset, raw_html.len())?;
            slots.insert(
                field,
                ProfileFieldSlot {
                    json_value_span: abs_json_span,
                    html_content_span: tab_elem.content,
                    value: json_str.to_owned(),
                },
            );
        }
    } else if detail_elem.is_none() {
        mismatch_reason = "could not locate element with id=detail".to_owned();
    }

    if !pos_ok {
        slots.clear();
    }

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Profile,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (None, None),
                Some(pos_ok),
            ),
            BTreeMap::new(),
        ));
    }

    if dup {
        return Ok((
            SectionDiagnostic {
                section: SectionName::Profile,
                editable: false,
                diagnostic_codes: vec!["duplicate-key".to_owned()],
                severity: Severity::Error,
                json_count: None,
                html_count: None,
                position_consistent: Some(pos_ok),
                json_bytes: field_json,
                html_bytes,
                read_only_reason: "duplicate-key".to_owned(),
            },
            BTreeMap::new(),
        ));
    }

    if !json_valid {
        return Ok((
            SectionDiagnostic {
                section: SectionName::Profile,
                editable: false,
                diagnostic_codes: vec!["invalid-json-section".to_owned()],
                severity: Severity::Error,
                json_count: None,
                html_count: None,
                position_consistent: Some(false),
                json_bytes: field_json,
                html_bytes,
                read_only_reason: "data.profile has an unsupported type".to_owned(),
            },
            BTreeMap::new(),
        ));
    }

    if !pos_ok {
        return Ok((
            SectionDiagnostic {
                section: SectionName::Profile,
                editable: false,
                diagnostic_codes: vec!["json-html-mismatch".to_owned()],
                severity: Severity::Error,
                json_count: None,
                html_count: None,
                position_consistent: Some(false),
                json_bytes: field_json,
                html_bytes,
                read_only_reason: mismatch_reason,
            },
            BTreeMap::new(),
        ));
    }

    Ok((
        SectionDiagnostic {
            section: SectionName::Profile,
            editable: true,
            diagnostic_codes: Vec::new(),
            severity: Severity::None,
            json_count: None,
            html_count: None,
            position_consistent: Some(true),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: String::new(),
        },
        slots,
    ))
}

fn diagnose_status(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "status");
    let abilities_ul = find_unique_element_by_id(raw_html, "abilities-value", Some("ul")).ok();
    let html_bytes = abilities_ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let dup = section_has_dup_key(data_obj, "status");
    let status_obj = data_obj.get("status").and_then(|m| m.value.as_object());
    let json_valid = status_obj.is_some_and(|sobj| {
        sobj.get("charm").and_then(|m| m.value.as_str()).is_some()
            && STATUS_FIELDS.iter().all(|&(k, _)| {
                sobj.get(k)
                    .and_then(|m| m.value.as_str())
                    .and_then(status_rank_level)
                    .is_some()
            })
    });

    let mut pos_ok = false;
    let mut reason = String::new();
    if json_valid && let (Some(sobj), Some(ul)) = (status_obj, abilities_ul.as_ref()) {
        match find_direct_lis(raw_html, ul) {
            Ok(rows) if rows.len() == STATUS_FIELDS.len() => {
                pos_ok = true;
                for (idx, &(key, label)) in STATUS_FIELDS.iter().enumerate() {
                    let rank = sobj
                        .get(key)
                        .and_then(|m| m.value.as_str())
                        .unwrap_or_default();
                    let expected_active = status_rank_level(rank).unwrap_or(0);
                    let row = &rows[idx];
                    let label_ok = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "span",
                        &[("class", "ability-label"), ("data-i18n-key", label)],
                    )
                    .ok()
                    .and_then(|s| s.content.slice(raw_html).ok())
                    .and_then(decode_plain_html_text)
                    .is_some();
                    let rank_ok = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "span",
                        &[("class", "parameter-rank")],
                    )
                    .ok()
                    .and_then(|s| s.content.slice(raw_html).ok())
                    .and_then(decode_plain_html_text)
                    .as_deref()
                        == Some(rank);
                    let gauge_ok = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "ul",
                        &[("class", "parameter-block")],
                    )
                    .ok()
                    .and_then(|g| find_direct_lis(raw_html, &g).ok())
                    .is_some_and(|glis| {
                        glis.len() == 6
                            && glis.iter().enumerate().all(|(i, li)| {
                                let is_active = li
                                    .attrs
                                    .get("class")
                                    .is_some_and(|c| c.split_whitespace().any(|t| t == "active"));
                                is_active == (i < expected_active)
                            })
                    });
                    if !(label_ok && rank_ok && gauge_ok) {
                        pos_ok = false;
                        reason = format!("status mismatch for {key}");
                        break;
                    }
                }
            }
            Ok(rows) => {
                reason = format!(
                    "status count mismatch: expected {}, found {}",
                    STATUS_FIELDS.len(),
                    rows.len()
                );
            }
            Err(err) => {
                reason = err.to_string();
            }
        }
    } else if abilities_ul.is_none() {
        reason = "could not locate ul#abilities-value".to_owned();
    }

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Status,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (None, None),
            Some(pos_ok),
        );
    }
    if dup {
        return SectionDiagnostic {
            section: SectionName::Status,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }
    if !json_valid {
        return SectionDiagnostic {
            section: SectionName::Status,
            editable: false,
            diagnostic_codes: vec!["invalid-json-section".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "data.status has an unsupported type".to_owned(),
        };
    }
    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Status,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: reason,
        };
    }
    SectionDiagnostic {
        section: SectionName::Status,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count: None,
        html_count: None,
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn diagnose_icon(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "icon");
    let img = find_unique_start_tag_by_id(raw_html, "icon-value", "img").ok();
    let html_bytes = img
        .as_ref()
        .and_then(|s| s.span.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let dup = section_has_dup_key(data_obj, "icon");
    let icon_obj = data_obj.get("icon").and_then(|m| m.value.as_object());
    let mime = icon_obj
        .and_then(|o| o.get("mime"))
        .and_then(|m| m.value.as_str());
    let data_uri = icon_obj
        .and_then(|o| o.get("dataUri"))
        .and_then(|m| m.value.as_str());
    let json_valid = mime.is_some() && data_uri.is_some();

    let pos_ok = match (data_uri, img.as_ref()) {
        (Some(uri), Some(tag)) => tag.attrs.get("src").map(String::as_str) == Some(uri),
        _ => false,
    };

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Icon,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (None, None),
            Some(pos_ok),
        );
    }
    if dup {
        return SectionDiagnostic {
            section: SectionName::Icon,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }
    if !json_valid {
        return SectionDiagnostic {
            section: SectionName::Icon,
            editable: false,
            diagnostic_codes: vec!["invalid-json-section".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "data.icon has an unsupported type".to_owned(),
        };
    }
    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Icon,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count: None,
            html_count: None,
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "JSON and HTML icon src do not match".to_owned(),
        };
    }
    SectionDiagnostic {
        section: SectionName::Icon,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count: None,
        html_count: None,
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn is_vacant_li(raw_html: &[u8], li: &ElementSpan) -> bool {
    if !li.attrs.is_empty() {
        return false;
    }
    let Ok(inner) = li.content.slice(raw_html) else {
        return false;
    };
    if inner.contains(&b'<') || inner.contains(&b'>') {
        return false;
    }
    let Ok(s) = std::str::from_utf8(inner) else {
        return false;
    };
    let trimmed = s.trim();
    trimmed.is_empty() || trimmed == "&nbsp;" || trimmed == "\u{00A0}"
}

fn diagnose_skills(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    skills_arr: &[JsonNode],
    skills_ul: &ElementSpan,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "skills");
    let html_bytes = skills_ul
        .full
        .slice(raw_html)
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "skills");

    let (lis, lis_ok) = match find_direct_lis(raw_html, skills_ul) {
        Ok(v) => (v, true),
        Err(_) => (Vec::new(), false),
    };
    let json_count = skills_arr.len();
    let html_count = lis.len();

    let trailing_vacant = lis_ok
        && html_count >= json_count
        && lis[json_count..]
            .iter()
            .all(|li| is_vacant_li(raw_html, li));

    let mut pos_ok = lis_ok && html_count >= json_count && trailing_vacant;
    let mut reason = if !pos_ok {
        format!(
            "skill count mismatch: JSON has {json_count}, HTML has {html_count} direct li elements"
        )
    } else {
        String::new()
    };

    if pos_ok {
        for (idx, skill_node) in skills_arr.iter().enumerate() {
            let Some(sobj) = skill_node.as_object() else {
                pos_ok = false;
                reason = "skill entry is not an object".to_owned();
                break;
            };
            let li = &lis[idx];
            let json_name = sobj
                .get("name")
                .and_then(|m| m.value.as_str())
                .unwrap_or("");
            let json_desc = sobj
                .get("description")
                .and_then(|m| m.value.as_str())
                .unwrap_or("");
            let html_text = li
                .content
                .slice(raw_html)
                .ok()
                .and_then(decode_plain_html_text);
            let html_title = li.attrs.get("data-skill-name").map(String::as_str);
            let html_desc = li.attrs.get("data-skill-description").map(String::as_str);

            // Empty slot or matching skill attributes/text
            let empty_json = json_name.is_empty() && json_desc.is_empty();
            let empty_li = is_vacant_li(raw_html, li);
            let matched = if empty_json && empty_li {
                true
            } else if let (Some(ht), Some(hd)) = (html_title, html_desc) {
                ht == json_name && hd == json_desc
            } else if let Some(ht) = html_text.as_deref() {
                ht.trim() == json_name
            } else {
                false
            };
            if !matched {
                pos_ok = false;
                reason = "JSON and HTML skill entries do not safely match by position".to_owned();
                break;
            }
        }
    }

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Skills,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (Some(json_count), Some(html_count)),
            Some(pos_ok),
        );
    }
    if dup {
        return SectionDiagnostic {
            section: SectionName::Skills,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count: Some(json_count),
            html_count: Some(html_count),
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }
    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Skills,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count: Some(json_count),
            html_count: Some(html_count),
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: reason,
        };
    }
    SectionDiagnostic {
        section: SectionName::Skills,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count: Some(json_count),
        html_count: Some(html_count),
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn diagnose_personalities(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "personalities");
    let ul = find_unique_element_by_id(raw_html, "personality-value", Some("ul")).ok();
    let html_bytes = ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "personalities");

    let arr = data_obj
        .get("personalities")
        .and_then(|m| m.value.as_array())
        .filter(|a| a.iter().all(|item| item.as_object().is_some()));
    let json_count = arr.map_or(0, |a| a.len());
    let lis = ul
        .as_ref()
        .and_then(|u| find_direct_lis(raw_html, u).ok())
        .unwrap_or_default();
    let html_count = lis.len();

    let mut pos_ok = arr.is_some() && html_count == 6 && json_count <= 6;
    if pos_ok && let Some(items) = arr {
        for (idx, li) in lis.iter().enumerate() {
            if idx < items.len() {
                let name = items[idx]
                    .as_object()
                    .and_then(|o| o.get("name"))
                    .and_then(|m| m.value.as_str());
                let displayed = li
                    .content
                    .slice(raw_html)
                    .ok()
                    .and_then(decode_plain_html_text);
                if name.is_none() || displayed.as_deref() != name {
                    pos_ok = false;
                    break;
                }
            } else if !is_vacant_li(raw_html, li) {
                pos_ok = false;
                break;
            }
        }
    }

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Personalities,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (Some(json_count), Some(html_count)),
            Some(pos_ok),
        );
    }
    if dup {
        return SectionDiagnostic {
            section: SectionName::Personalities,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count: Some(json_count),
            html_count: Some(html_count),
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }
    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Personalities,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count: Some(json_count),
            html_count: Some(html_count),
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "性格キーワード欄を確認できません".to_owned(),
        };
    }
    SectionDiagnostic {
        section: SectionName::Personalities,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count: Some(json_count),
        html_count: Some(html_count),
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn diagnose_memories(
    raw_html: &[u8],
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let field_json = data_field_bytes(json_bytes, data_obj, "memories");
    let ul = find_unique_element_by_id(raw_html, "memories-value", Some("ul")).ok();
    let html_bytes = ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "memories");

    let arr = data_obj.get("memories").and_then(|m| m.value.as_array());
    let json_valid = arr.is_some_and(|a| a.iter().all(|item| item.as_object().is_some()));
    let json_count = arr.map(|a| a.len());
    let lis = ul
        .as_ref()
        .and_then(|u| find_direct_lis(raw_html, u).ok())
        .unwrap_or_default();
    let html_count = lis.len();

    let mut pos_ok = json_valid && html_count == 6;
    if pos_ok && let Some(items) = arr {
        for (idx, li) in lis.iter().enumerate() {
            if idx >= items.len() {
                if !is_vacant_li(raw_html, li) {
                    pos_ok = false;
                    break;
                }
            } else {
                let obj = items[idx].as_object();
                let is_placeholder = obj
                    .and_then(|o| o.get("isPlaceholder"))
                    .is_some_and(|m| matches!(m.value.kind, crate::json::JsonKind::Bool(true)));
                if is_placeholder {
                    if !is_vacant_li(raw_html, li) {
                        pos_ok = false;
                        break;
                    }
                } else {
                    let title = obj
                        .and_then(|o| o.get("title"))
                        .and_then(|m| m.value.as_str());
                    let html_title = li.attrs.get("data-memory-title").map(String::as_str);
                    if title.is_none() || html_title != title {
                        pos_ok = false;
                        break;
                    }
                }
            }
        }
    }

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::Memories,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            field_json,
            html_bytes,
            (json_count, Some(html_count)),
            Some(pos_ok),
        );
    }
    if dup {
        return SectionDiagnostic {
            section: SectionName::Memories,
            editable: false,
            diagnostic_codes: vec!["duplicate-key".to_owned()],
            severity: Severity::Error,
            json_count,
            html_count: Some(html_count),
            position_consistent: Some(pos_ok),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "duplicate-key".to_owned(),
        };
    }
    if !json_valid {
        return SectionDiagnostic {
            section: SectionName::Memories,
            editable: false,
            diagnostic_codes: vec!["invalid-json-section".to_owned()],
            severity: Severity::Error,
            json_count,
            html_count: Some(html_count),
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "data.memories has an unsupported type".to_owned(),
        };
    }
    if !pos_ok {
        return SectionDiagnostic {
            section: SectionName::Memories,
            editable: false,
            diagnostic_codes: vec!["json-html-mismatch".to_owned()],
            severity: Severity::Error,
            json_count,
            html_count: Some(html_count),
            position_consistent: Some(false),
            json_bytes: field_json,
            html_bytes,
            read_only_reason: "memory HTML does not match JSON".to_owned(),
        };
    }
    SectionDiagnostic {
        section: SectionName::Memories,
        editable: true,
        diagnostic_codes: Vec::new(),
        severity: Severity::None,
        json_count,
        html_count: Some(html_count),
        position_consistent: Some(true),
        json_bytes: field_json,
        html_bytes,
        read_only_reason: String::new(),
    }
}

fn diagnose_voice_id(
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let members = data_obj.all_members("voiceId");
    let member_bytes = join_member_bytes(json_bytes, &members);

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::VoiceId,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            member_bytes,
            Vec::new(),
            (None, None),
            None,
        );
    }

    let err_code = if members.len() > 1 {
        Some("duplicate-key")
    } else if let Some(m) = members.first() {
        match &m.value.kind {
            crate::json::JsonKind::Null => None,
            crate::json::JsonKind::String {
                has_lone_surrogate: false,
                ..
            } => None,
            _ => Some("invalid-voice"),
        }
    } else {
        None
    };

    SectionDiagnostic {
        section: SectionName::VoiceId,
        editable: err_code.is_none(),
        diagnostic_codes: err_code.into_iter().map(str::to_owned).collect(),
        severity: if err_code.is_some() {
            Severity::Error
        } else {
            Severity::None
        },
        json_count: None,
        html_count: None,
        position_consistent: None,
        json_bytes: member_bytes,
        html_bytes: Vec::new(),
        read_only_reason: err_code.unwrap_or("").to_owned(),
    }
}

fn diagnose_sub_icons(
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> SectionDiagnostic {
    let members = data_obj.all_members("subIcons");
    let member_bytes = join_member_bytes(json_bytes, &members);
    let arr = data_obj.get("subIcons").and_then(|m| m.value.as_array());
    let count = match data_obj.get("subIcons") {
        None => Some(0),
        Some(_) => arr.map(|a| a.len()),
    };

    if let Some(code) = whole_code {
        return make_whole_ro_section(
            SectionName::SubIcons,
            WholeRoContext {
                code,
                reason: whole_reason,
            },
            member_bytes,
            Vec::new(),
            (count, None),
            None,
        );
    }

    let err_code = if members.len() > 1
        || data_obj
            .get("subIcons")
            .is_some_and(|m| m.value.contains_duplicate_keys())
    {
        Some("duplicate-key")
    } else if let Some(m) = data_obj.get("subIcons") {
        match m.value.as_array() {
            Some(items) if items.len() <= 8 => {
                let valid_items = items.iter().all(|item| {
                    item.as_object().is_some_and(|obj| {
                        let label_ok = obj.get("label").is_some_and(|lm| {
                            !lm.value.has_lone_surrogate()
                                && lm.value.as_str().is_some_and(|s| s.chars().count() <= 20)
                        });
                        let icon_ok = obj
                            .get("icon")
                            .and_then(|im| im.value.as_object())
                            .is_some_and(|io| {
                                io.get("mime").and_then(|m| m.value.as_str()) == Some("image/webp")
                                    && io
                                        .get("dataUri")
                                        .and_then(|m| m.value.as_str())
                                        .is_some_and(|u| u.starts_with("data:image/webp;base64,"))
                            });
                        label_ok && icon_ok
                    })
                });
                if valid_items {
                    None
                } else {
                    Some("invalid-additional-icons")
                }
            }
            _ => Some("invalid-additional-icons"),
        }
    } else {
        None
    };

    SectionDiagnostic {
        section: SectionName::SubIcons,
        editable: err_code.is_none(),
        diagnostic_codes: err_code.into_iter().map(str::to_owned).collect(),
        severity: if err_code.is_some() {
            Severity::Error
        } else {
            Severity::None
        },
        json_count: count,
        html_count: None,
        position_consistent: None,
        json_bytes: member_bytes,
        html_bytes: Vec::new(),
        read_only_reason: err_code.unwrap_or("").to_owned(),
    }
}

fn join_member_bytes(json_bytes: &[u8], members: &[&crate::json::JsonMember]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, m) in members.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        if let Ok(slice) = m.member_span.slice(json_bytes) {
            out.extend_from_slice(slice);
        }
    }
    out
}
