// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Character sheet domain model, 9-section diagnostic baseline, sparse draft,
//! and verified byte-preserving renderer (R3-S1).

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use crate::CoreError;
use crate::catalog::{DefaultSkillRecord, bundled_default_skill_catalog};
use crate::escape::{
    decode_plain_html_text, decode_profile_html, encode_compact_json_string_array_for_attr,
    encode_html_attr, encode_html_text, encode_profile_html, encode_script_safe_json_string,
    normalize_newlines, patch_json_object_fields, replace_double_quoted_attr,
};
use crate::html::{
    ElementSpan, find_direct_lis, find_unique_descendant_by_attrs, find_unique_element_by_id,
    find_unique_script_json, find_unique_start_tag_by_id, parse_start_tag_attrs_ordered,
};
use crate::image_check::{
    MAX_ADDITIONAL_ICONS, validate_additional_icon_label, validate_loadable_sub_icon_label,
    validate_webp_data_uri,
};
use crate::json::{JsonKind, JsonNode, JsonObject, parse_json};
use crate::models::{
    IconInfo, MAX_MEMORY_EXTRA_ATTR_NAME_BYTES, MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES,
    MAX_MEMORY_EXTRA_ATTRS, MAX_RAW_MEMORY_OBJECT_JSON_BYTES, MemoryEntry, MemoryField,
    MemoryHtmlPreservation, MemoryPreservationIssue, MemoryPreservationReport, MemoryRecord,
    MemoryTagEncoding, PersonalityEntry, PersonalityKeywordRecord, SkillEntry, SkillKind,
    StatusField, StatusRank, SubIconInfo, VoiceEmptyKind, VoiceState, classify_skill,
    duplicate_skill_ids, next_unused_sk_id,
};
use crate::patch::{
    build_new_skill_li, build_patched_memory_li, build_patched_skill_li, build_preserved_memory_li,
    encode_memory_json, encode_original_skill_json, encode_personality_json,
    encode_single_sub_icon_json, encode_skill_json, is_attr_free_li, json_member_insertion_patch,
    json_member_removal_spans, patch_memory_json_object, patch_sub_icon_label_in_object,
    rebuild_object_array,
};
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
struct NameSlot {
    json_value_span: ByteSpan,
    html_content_span: ByteSpan,
    value: String,
}

/// Optional `data.nameReading` state in a loaded character sheet (2026-12-29 v3 support).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameReadingState {
    /// `data.nameReading` key is absent (older sheets); preserved absent unless explicitly set.
    Absent,
    /// `data.nameReading` key is present as a valid JSON string (`""` or non-empty).
    Present(String),
    /// `data.nameReading` is duplicated or has a non-string JSON type (e.g. `null`, number).
    ReadOnlyUnsupported { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProfileFieldSlot {
    json_value_span: ByteSpan,
    html_content_span: ByteSpan,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StatusFieldSlot {
    json_value_span: ByteSpan,
    rank_content_span: ByteSpan,
    gauge_li_spans: [ByteSpan; 6],
    rank: StatusRank,
}

#[derive(Debug, Clone)]
struct IconSpans {
    mime_value_span: ByteSpan,
    data_uri_value_span: ByteSpan,
    img_start_tag_span: ByteSpan,
}

/// Loaded, verified character sheet retaining immutable original bytes and byte spans across all 9 sections.
#[derive(Debug, Clone)]
pub struct CharacterSheet {
    raw: OriginalBytes,
    format_version: Option<String>,
    whole_sheet_read_only: bool,
    diagnostic_baseline: DiagnosticBaseline,
    data_object_span: ByteSpan,
    name_slot: Option<NameSlot>,
    name_reading_state: NameReadingState,
    name_reading_value_span: Option<ByteSpan>,
    profile_slots: BTreeMap<ProfileField, ProfileFieldSlot>,
    status_slots: BTreeMap<StatusField, StatusFieldSlot>,
    status_charm: Option<String>,
    icon_info: Option<IconInfo>,
    icon_spans: Option<IconSpans>,
    skills: Vec<SkillEntry>,
    skills_array_span: Option<ByteSpan>,
    vacant_skill_li_spans: Vec<ByteSpan>,
    personalities: Vec<PersonalityEntry>,
    personalities_array_span: Option<ByteSpan>,
    personality_li_content_spans: Vec<ByteSpan>,
    memories: Vec<MemoryEntry>,
    memories_array_span: Option<ByteSpan>,
    memory_li_spans: Vec<ByteSpan>,
    voice_state: VoiceState,
    voice_empty_kind: Option<VoiceEmptyKind>,
    voice_member_span: Option<ByteSpan>,
    voice_value_span: Option<ByteSpan>,
    sub_icons: Vec<SubIconInfo>,
    has_sub_icons_key: bool,
    sub_icons_member_span: Option<ByteSpan>,
    sub_icons_value_span: Option<ByteSpan>,
    sub_icon_object_spans: Vec<ByteSpan>,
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

    pub fn name_value(&self) -> Option<&str> {
        self.name_slot.as_ref().map(|s| s.value.as_str())
    }

    pub fn name_reading_state(&self) -> &NameReadingState {
        &self.name_reading_state
    }

    pub fn name_reading_value(&self) -> Option<&str> {
        match &self.name_reading_state {
            NameReadingState::Present(s) => Some(s.as_str()),
            NameReadingState::Absent | NameReadingState::ReadOnlyUnsupported { .. } => None,
        }
    }

    pub fn is_name_reading_editable(&self) -> bool {
        !self.whole_sheet_read_only
            && matches!(
                self.name_reading_state,
                NameReadingState::Absent | NameReadingState::Present(_)
            )
    }

    pub fn profile_value(&self, field: ProfileField) -> Option<&str> {
        self.profile_slots.get(&field).map(|s| s.value.as_str())
    }

    pub fn status_rank(&self, field: StatusField) -> Option<StatusRank> {
        self.status_slots.get(&field).map(|s| s.rank)
    }

    pub fn status_charm(&self) -> Option<&str> {
        self.status_charm.as_deref()
    }

    pub fn icon_info(&self) -> Option<&IconInfo> {
        self.icon_info.as_ref()
    }

    pub fn skills(&self) -> &[SkillEntry] {
        &self.skills
    }

    pub fn vacant_skill_slot_count(&self) -> usize {
        self.vacant_skill_li_spans.len()
    }

    pub fn personalities(&self) -> &[PersonalityEntry] {
        &self.personalities
    }

    pub fn memories(&self) -> &[MemoryEntry] {
        &self.memories
    }

    /// Returns the original raw JSON bytes for `memories[index]`, preserving unknown keys (`AUD-143`).
    pub fn memory_raw_object_json(&self, index: usize) -> Option<&[u8]> {
        self.memories
            .get(index)
            .and_then(|entry| entry.json_object_span.slice(self.raw.as_bytes()).ok())
    }

    /// Reports whether `memories[index]` can be losslessly preserved across destructive edits,
    /// 6↔7 boundary moves, and recovery/Undo (`AUD-147`).
    pub fn memory_preservation_report(&self, index: usize) -> MemoryPreservationReport {
        let Some(entry) = self.memories.get(index) else {
            return MemoryPreservationReport::Preservable(None);
        };
        let mut issues = Vec::new();
        let mut html_pres = None;

        if !entry.record.is_placeholder
            && let (Some(li_span), Some(tag_encoding)) = (entry.html_li_span, entry.tag_encoding)
            && let Ok(li_bytes) = li_span.slice(self.raw.as_bytes())
        {
            let (pres, html_issues) = inspect_memory_html_attrs(li_bytes, tag_encoding);
            html_pres = pres;
            issues.extend(html_issues);
        }

        if let Some(raw_obj) = self.memory_raw_object_json(index) {
            match sanitize_json_object_for_script(raw_obj) {
                Ok(sanitized) => {
                    if sanitized.len() > MAX_RAW_MEMORY_OBJECT_JSON_BYTES {
                        issues.push(MemoryPreservationIssue::RawJsonSizeExceeded {
                            bytes: sanitized.len(),
                            max: MAX_RAW_MEMORY_OBJECT_JSON_BYTES,
                        });
                    }
                }
                Err(err) => {
                    issues.push(MemoryPreservationIssue::InvalidRawJson {
                        reason: err.to_string(),
                    });
                }
            }
        }

        if issues.is_empty() {
            MemoryPreservationReport::Preservable(html_pres)
        } else {
            MemoryPreservationReport::Unpreservable { issues }
        }
    }

    /// Extracts ADR 0012 tag encoding and safe unknown HTML attributes for a normal memory `<li>`
    /// only when all HTML attributes and JSON metadata fit within lossless preservation limits
    /// (`AUD-143` / `AUD-147`). Never silently truncates attributes.
    pub fn memory_html_preservation(&self, index: usize) -> Option<MemoryHtmlPreservation> {
        match self.memory_preservation_report(index) {
            MemoryPreservationReport::Preservable(pres) => pres,
            MemoryPreservationReport::Unpreservable { .. } => None,
        }
    }

    pub fn voice_state(&self) -> &VoiceState {
        &self.voice_state
    }

    pub fn voice_empty_kind(&self) -> Option<VoiceEmptyKind> {
        self.voice_empty_kind
    }

    pub fn sub_icons(&self) -> &[SubIconInfo] {
        &self.sub_icons
    }

    /// Returns the original raw JSON bytes for `subIcons[index]`, preserving unknown outer/inner keys (`AUD-141`).
    pub fn sub_icon_raw_object_json(&self, index: usize) -> Option<&[u8]> {
        self.sub_icon_object_spans
            .get(index)
            .and_then(|span| span.slice(self.raw.as_bytes()).ok())
    }

    pub fn has_sub_icons_key(&self) -> bool {
        self.has_sub_icons_key
    }
}

const EMPTY_SKILL_KEY: &str = "__ce2_empty_slot__";

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExistingSkillEdit {
    EditOriginal {
        name: String,
        description: String,
        repaired_id: Option<String>,
    },
    EditEmptySlot {
        name: String,
        description: String,
        assigned_id: String,
        preserve_li_attrs: bool,
    },
    ApplyDefault {
        record: DefaultSkillRecord,
    },
    ReplaceDefaultWithOriginal {
        new_id: String,
        name: String,
        description: String,
    },
    MiddleDeleteToEmpty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NewSkillValue {
    Original {
        id: String,
        name: String,
        description: String,
    },
    Default {
        record: DefaultSkillRecord,
    },
    MiddleDeletedEmpty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SkillDraftItem {
    Existing {
        source_index: usize,
        edit: Option<ExistingSkillEdit>,
    },
    New(NewSkillValue),
}

impl SkillDraftItem {
    fn source_index(&self) -> Option<usize> {
        match self {
            Self::Existing { source_index, .. } => Some(*source_index),
            Self::New(_) => None,
        }
    }

    fn effective_id<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: Some(id),
                    ..
                })
                | Some(ExistingSkillEdit::EditEmptySlot {
                    assigned_id: id, ..
                })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { new_id: id, .. }) => {
                    Some(id.as_str())
                }
                Some(ExistingSkillEdit::ApplyDefault { record }) => Some(record.id.as_str()),
                Some(ExistingSkillEdit::MiddleDeleteToEmpty) => Some(""),
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: None, ..
                })
                | None => baseline
                    .skills()
                    .get(*source_index)
                    .and_then(|e| e.id.as_deref()),
            },
            Self::New(NewSkillValue::Original { id, .. }) => Some(id.as_str()),
            Self::New(NewSkillValue::Default { record }) => Some(record.id.as_str()),
            Self::New(NewSkillValue::MiddleDeletedEmpty) => Some(""),
        }
    }

    fn effective_kind(&self, baseline: &CharacterSheet) -> SkillKind {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal { .. })
                | Some(ExistingSkillEdit::EditEmptySlot { .. })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { .. }) => SkillKind::Original,
                Some(ExistingSkillEdit::ApplyDefault { .. }) => SkillKind::Default,
                Some(ExistingSkillEdit::MiddleDeleteToEmpty) => SkillKind::EmptySlot,
                None => baseline.skills()[*source_index].classification.kind,
            },
            Self::New(NewSkillValue::Original { .. }) => SkillKind::Original,
            Self::New(NewSkillValue::Default { .. }) => SkillKind::Default,
            Self::New(NewSkillValue::MiddleDeletedEmpty) => SkillKind::EmptySlot,
        }
    }

    fn effective_name<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal { name, .. })
                | Some(ExistingSkillEdit::EditEmptySlot { name, .. })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { name, .. }) => {
                    Some(name.as_str())
                }
                Some(ExistingSkillEdit::ApplyDefault { record }) => Some(record.name.as_str()),
                Some(ExistingSkillEdit::MiddleDeleteToEmpty) => Some(""),
                None => baseline
                    .skills()
                    .get(*source_index)
                    .and_then(|e| e.name.as_deref()),
            },
            Self::New(NewSkillValue::Original { name, .. }) => Some(name.as_str()),
            Self::New(NewSkillValue::Default { record }) => Some(record.name.as_str()),
            Self::New(NewSkillValue::MiddleDeletedEmpty) => Some(""),
        }
    }

    fn effective_description<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal { description, .. })
                | Some(ExistingSkillEdit::EditEmptySlot { description, .. })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { description, .. }) => {
                    Some(description.as_str())
                }
                Some(ExistingSkillEdit::ApplyDefault { record }) => {
                    Some(record.description.as_str())
                }
                Some(ExistingSkillEdit::MiddleDeleteToEmpty) => Some(""),
                None => baseline
                    .skills()
                    .get(*source_index)
                    .and_then(|e| e.description.as_deref()),
            },
            Self::New(NewSkillValue::Original { description, .. }) => Some(description.as_str()),
            Self::New(NewSkillValue::Default { record }) => Some(record.description.as_str()),
            Self::New(NewSkillValue::MiddleDeletedEmpty) => Some(""),
        }
    }

    fn effective_type<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: Some(_),
                    ..
                })
                | Some(ExistingSkillEdit::EditEmptySlot { .. })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { .. })
                | Some(ExistingSkillEdit::MiddleDeleteToEmpty) => Some(""),
                Some(ExistingSkillEdit::ApplyDefault { record }) => {
                    Some(record.skill_type.as_str())
                }
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: None, ..
                })
                | None => baseline
                    .skills()
                    .get(*source_index)
                    .and_then(|e| e.skill_type.as_deref()),
            },
            Self::New(NewSkillValue::Original { .. })
            | Self::New(NewSkillValue::MiddleDeletedEmpty) => Some(""),
            Self::New(NewSkillValue::Default { record }) => Some(record.skill_type.as_str()),
        }
    }

    fn effective_key<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        match self {
            Self::Existing { source_index, edit } => match edit {
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: Some(_),
                    ..
                })
                | Some(ExistingSkillEdit::EditEmptySlot { .. })
                | Some(ExistingSkillEdit::ReplaceDefaultWithOriginal { .. }) => Some(""),
                Some(ExistingSkillEdit::ApplyDefault { record }) => Some(record.key.as_str()),
                Some(ExistingSkillEdit::MiddleDeleteToEmpty) => Some(EMPTY_SKILL_KEY),
                Some(ExistingSkillEdit::EditOriginal {
                    repaired_id: None, ..
                })
                | None => baseline
                    .skills()
                    .get(*source_index)
                    .and_then(|e| e.key.as_deref()),
            },
            Self::New(NewSkillValue::Original { .. }) => Some(""),
            Self::New(NewSkillValue::Default { record }) => Some(record.key.as_str()),
            Self::New(NewSkillValue::MiddleDeletedEmpty) => Some(EMPTY_SKILL_KEY),
        }
    }
}

fn validate_default_skill_record(record: &DefaultSkillRecord) -> Result<(), CoreError> {
    let catalog = bundled_default_skill_catalog()?;
    if !catalog.matches_exact_selection(
        &record.id,
        &record.name,
        &record.description,
        &record.skill_type,
        &record.key,
    ) {
        return Err(CoreError::InvalidEdit(format!(
            "skill '{}' does not match bundled 96-entry default catalog",
            record.id
        )));
    }
    Ok(())
}

/// Maximum number of memories allowed when adding a new memory (v2.3.0 / ADR 0012).
pub const MAX_MEMORIES: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
enum MemoryDraftItem {
    Existing {
        source_index: usize,
        field_edits: BTreeMap<MemoryField, String>,
        tags_edit: Option<Vec<String>>,
        html_preservation: Option<MemoryHtmlPreservation>,
    },
    PreservedRaw {
        raw_object_json: Vec<u8>,
        record: MemoryRecord,
        html_preservation: Option<MemoryHtmlPreservation>,
    },
    New(MemoryRecord),
}

impl MemoryDraftItem {
    fn resolve_record(&self, baseline: &CharacterSheet) -> MemoryRecord {
        match self {
            Self::Existing {
                source_index,
                field_edits,
                tags_edit,
                ..
            } => {
                let mut rec = baseline.memories()[*source_index].record.clone();
                for (&field, val) in field_edits {
                    rec.set_field_value(field, val.clone());
                }
                if let Some(tags) = tags_edit {
                    rec.tags = tags.clone();
                }
                rec
            }
            Self::PreservedRaw { record, .. } => record.clone(),
            Self::New(rec) => rec.clone(),
        }
    }

    fn is_placeholder(&self, baseline: &CharacterSheet) -> bool {
        match self {
            Self::Existing { source_index, .. } => {
                baseline.memories()[*source_index].record.is_placeholder
            }
            Self::PreservedRaw { record, .. } => record.is_placeholder,
            Self::New(rec) => rec.is_placeholder,
        }
    }

    fn id<'a>(&'a self, baseline: &'a CharacterSheet) -> &'a str {
        match self {
            Self::Existing { source_index, .. } => &baseline.memories()[*source_index].record.id,
            Self::PreservedRaw { record, .. } => &record.id,
            Self::New(rec) => &rec.id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VoiceEdit {
    Set(String),
    Clear,
    RestoreEmpty(VoiceEmptyKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SubIconDraftItem {
    Existing {
        source_index: usize,
        label_edit: Option<String>,
    },
    PreservedRaw {
        raw_object_json: Vec<u8>,
        info: SubIconInfo,
    },
    New(SubIconInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SubIconsEdit {
    RemoveKey,
    EmptyArray,
    Items(Vec<SubIconDraftItem>),
}

/// Sparse edit intent relative to a [`CharacterSheet`] baseline across supported sections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharacterSheetDraft {
    name_edit: Option<String>,
    name_reading_edit: Option<String>,
    profile_edits: BTreeMap<ProfileField, String>,
    status_edits: BTreeMap<StatusField, StatusRank>,
    icon_webp_edit: Option<String>,
    skill_items: Option<Vec<SkillDraftItem>>,
    personality_slots: Option<Vec<PersonalityKeywordRecord>>,
    memory_items: Option<Vec<MemoryDraftItem>>,
    voice_edit: Option<VoiceEdit>,
    sub_icons_edit: Option<SubIconsEdit>,
}

impl CharacterSheetDraft {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records or clears an edit for `data.name` against `baseline`.
    pub fn set_name(
        &mut self,
        baseline: &CharacterSheet,
        new_name: impl Into<String>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Name) {
            return Err(CoreError::SectionReadOnly(SectionName::Name));
        }
        let Some(base_val) = baseline.name_value() else {
            return Err(CoreError::SectionReadOnly(SectionName::Name));
        };
        let new_name = new_name.into();
        if new_name == base_val {
            self.name_edit = None;
        } else {
            self.name_edit = Some(new_name);
        }
        Ok(())
    }

    /// Records or clears an edit for optional `data.nameReading` against `baseline`.
    ///
    /// - Preserves exact characters without trimming, whitespace compression, kana conversion, or
    ///   Unicode normalization.
    /// - Rejects whole-sheet read-only or malformed (`duplicate` / `null` / non-string) sheets.
    /// - Holds explicit deletion (clearing an existing non-empty `nameReading` to empty string)
    ///   with a clear error until the official blank-value representation is confirmed.
    pub fn set_name_reading(
        &mut self,
        baseline: &CharacterSheet,
        new_reading: impl Into<String>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        let new_reading = new_reading.into();
        match baseline.name_reading_state() {
            NameReadingState::ReadOnlyUnsupported { reason } => {
                Err(CoreError::InvalidEdit(reason.clone()))
            }
            NameReadingState::Absent => {
                if new_reading.is_empty() {
                    self.name_reading_edit = None;
                } else {
                    self.name_reading_edit = Some(new_reading);
                }
                Ok(())
            }
            NameReadingState::Present(base_val) => {
                if new_reading == *base_val {
                    self.name_reading_edit = None;
                    Ok(())
                } else if new_reading.is_empty() {
                    Err(CoreError::InvalidEdit(
                        "読み仮名の明示的な削除仕様（空文字とキー削除の扱い）は未確認のため、既存の読み仮名を空欄にして保存する操作は保留しています（他の項目の編集・保存には影響しません）。"
                            .to_owned(),
                    ))
                } else {
                    self.name_reading_edit = Some(new_reading);
                    Ok(())
                }
            }
        }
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

    /// Records or clears an edit for one visible status ability rank against `baseline`.
    pub fn set_status_rank(
        &mut self,
        baseline: &CharacterSheet,
        field: StatusField,
        new_rank: StatusRank,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Status) {
            return Err(CoreError::SectionReadOnly(SectionName::Status));
        }
        let Some(base_rank) = baseline.status_rank(field) else {
            return Err(CoreError::SectionReadOnly(SectionName::Status));
        };
        if new_rank == base_rank {
            self.status_edits.remove(&field);
        } else {
            self.status_edits.insert(field, new_rank);
        }
        Ok(())
    }

    fn ensure_skill_items(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<&mut Vec<SkillDraftItem>, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Skills) {
            return Err(CoreError::SectionReadOnly(SectionName::Skills));
        }
        Ok(self.skill_items.get_or_insert_with(|| {
            (0..baseline.skills().len())
                .map(|i| SkillDraftItem::Existing {
                    source_index: i,
                    edit: None,
                })
                .collect()
        }))
    }

    fn normalize_skill_items(&mut self, baseline: &CharacterSheet) {
        let Some(items) = &self.skill_items else {
            return;
        };
        if items.len() != baseline.skills().len() {
            return;
        }
        let unchanged = items.iter().enumerate().all(|(pos, item)| {
            matches!(
                item,
                SkillDraftItem::Existing {
                    source_index,
                    edit: None,
                } if *source_index == pos
            )
        });
        if unchanged {
            self.skill_items = None;
        }
    }

    fn allocate_skill_id_for_items(baseline: &CharacterSheet, items: &[SkillDraftItem]) -> String {
        let used: Vec<&str> = items
            .iter()
            .filter_map(|it| it.effective_id(baseline))
            .filter(|id| !id.is_empty())
            .collect();
        next_unused_sk_id(used)
    }

    fn total_skill_slots(baseline: &CharacterSheet) -> usize {
        baseline.skills().len() + baseline.vacant_skill_slot_count()
    }

    /// Checks that skills are editable before performing any mutation.
    fn check_skills_editable(baseline: &CharacterSheet) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Skills) {
            return Err(CoreError::SectionReadOnly(SectionName::Skills));
        }
        Ok(())
    }

    /// Edits an existing original skill's `name` and `description` (ADR 0003).
    ///
    /// Also updates an already-drafted `EditEmptySlot`, `ReplaceDefaultWithOriginal`, or
    /// `New(Original)` slot while reusing its assigned `skN` ID (AUD-72 / AUD-106).
    pub fn edit_original_skill(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        repair_id_confirmed: bool,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let name = name.into();
        let description = description.into();
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required for an original skill".to_owned(),
            ));
        }
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        let effective_kind = self
            .effective_skill_kind(baseline, index)
            .ok_or_else(|| CoreError::InvalidEdit(format!("skill index {index} out of range")))?;
        match effective_kind {
            SkillKind::Original => {}
            SkillKind::OriginalNeedsIdRepair => {
                if !repair_id_confirmed {
                    return Err(CoreError::ConsentRequired(
                        "original skill requires explicit id repair consent before editing"
                            .to_owned(),
                    ));
                }
            }
            _ => {
                return Err(CoreError::InvalidEdit(
                    "only original skills can be edited with edit_original_skill".to_owned(),
                ));
            }
        }
        let items = self.ensure_skill_items(baseline)?;
        let next_id = Self::allocate_skill_id_for_items(baseline, items);
        match &mut items[index] {
            SkillDraftItem::Existing { source_index, edit } => {
                let entry = &baseline.skills()[*source_index];
                match edit {
                    Some(ExistingSkillEdit::EditEmptySlot {
                        assigned_id,
                        name: old_name,
                        description: old_desc,
                        ..
                    }) => {
                        *old_name = name;
                        *old_desc = description;
                        let _ = assigned_id;
                    }
                    Some(ExistingSkillEdit::ReplaceDefaultWithOriginal {
                        new_id,
                        name: old_name,
                        description: old_desc,
                    }) => {
                        *old_name = name;
                        *old_desc = description;
                        let _ = new_id;
                    }
                    Some(ExistingSkillEdit::EditOriginal {
                        repaired_id,
                        name: old_name,
                        description: old_desc,
                    }) => {
                        if repaired_id.is_none()
                            && entry.name.as_deref() == Some(name.as_str())
                            && entry.description.as_deref() == Some(description.as_str())
                        {
                            *edit = None;
                        } else {
                            *old_name = name;
                            *old_desc = description;
                        }
                    }
                    None => {
                        let repaired_id = if entry.classification.needs_id_repair {
                            Some(next_id)
                        } else {
                            None
                        };
                        if repaired_id.is_none()
                            && entry.name.as_deref() == Some(name.as_str())
                            && entry.description.as_deref() == Some(description.as_str())
                        {
                            // No-op edit against baseline.
                        } else {
                            *edit = Some(ExistingSkillEdit::EditOriginal {
                                name,
                                description,
                                repaired_id,
                            });
                        }
                    }
                    Some(
                        ExistingSkillEdit::ApplyDefault { .. }
                        | ExistingSkillEdit::MiddleDeleteToEmpty,
                    ) => {
                        return Err(CoreError::InvalidEdit(
                            "only original skills can be edited with edit_original_skill"
                                .to_owned(),
                        ));
                    }
                }
            }
            SkillDraftItem::New(NewSkillValue::Original {
                name: old_name,
                description: old_desc,
                ..
            }) => {
                *old_name = name;
                *old_desc = description;
            }
            SkillDraftItem::New(_) => {
                return Err(CoreError::InvalidEdit(
                    "only original skills can be edited with edit_original_skill".to_owned(),
                ));
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Creates or edits an original skill inside an existing `EmptySlot` (including middle-deleted
    /// explicit empty slots), reusing a valid non-duplicate baseline ID or allocating `skN`.
    pub fn edit_empty_skill(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let name = name.into();
        let description = description.into();
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required when populating an empty slot".to_owned(),
            ));
        }
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        if self.effective_skill_kind(baseline, index) != Some(SkillKind::EmptySlot) {
            return Err(CoreError::InvalidEdit(
                "edit_empty_skill requires an empty skill slot".to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        let dup_ids: HashSet<String> = duplicate_skill_ids(
            items
                .iter()
                .map(|it| it.effective_id(baseline))
                .collect::<Vec<_>>(),
        )
        .into_keys()
        .map(str::to_owned)
        .collect();
        let next_id = Self::allocate_skill_id_for_items(baseline, items);
        match &mut items[index] {
            SkillDraftItem::Existing { source_index, edit } => {
                let assigned_id = if let Some(base_id) = baseline.skills()[*source_index]
                    .id
                    .as_deref()
                    .filter(|s| !s.is_empty() && !dup_ids.contains(*s))
                    && edit.is_none()
                {
                    base_id.to_owned()
                } else {
                    next_id
                };
                let preserve_li_attrs =
                    !matches!(edit, Some(ExistingSkillEdit::MiddleDeleteToEmpty));
                *edit = Some(ExistingSkillEdit::EditEmptySlot {
                    name,
                    description,
                    assigned_id,
                    preserve_li_attrs,
                });
            }
            SkillDraftItem::New(NewSkillValue::MiddleDeletedEmpty) => {
                items[index] = SkillDraftItem::New(NewSkillValue::Original {
                    id: next_id,
                    name,
                    description,
                });
            }
            _ => {
                return Err(CoreError::InvalidEdit(
                    "edit_empty_skill requires an empty skill slot".to_owned(),
                ));
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Appends a new original skill into the next contiguous trailing vacant slot (`slot_index == current_len`).
    pub fn add_vacant_original_skill(
        &mut self,
        baseline: &CharacterSheet,
        slot_index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let name = name.into();
        let description = description.into();
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required when adding a new original skill".to_owned(),
            ));
        }
        let total = Self::total_skill_slots(baseline);
        if slot_index >= total {
            return Err(CoreError::InvalidEdit(format!(
                "vacant skill slot {slot_index} exceeds available capacity ({total})"
            )));
        }
        let current_len = self.skill_len(baseline);
        if slot_index > current_len {
            return Err(CoreError::InvalidEdit(format!(
                "cannot leave an unregistered gap before skill slot {slot_index} (current length {current_len})"
            )));
        }
        if slot_index < current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill slot {slot_index} is already registered (current length {current_len})"
            )));
        }
        let items = self.ensure_skill_items(baseline)?;
        let id = Self::allocate_skill_id_for_items(baseline, items);
        items.push(SkillDraftItem::New(NewSkillValue::Original {
            id,
            name,
            description,
        }));
        Ok(())
    }

    /// Applies a validated 96-entry bundled default skill record to an existing safe slot or
    /// the next contiguous trailing vacant slot. Rejects `Unknown` slots and tampered records.
    pub fn apply_default_skill(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        record: DefaultSkillRecord,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        validate_default_skill_record(&record)?;
        let total = Self::total_skill_slots(baseline);
        if index >= total {
            return Err(CoreError::InvalidEdit(format!(
                "skill slot {index} exceeds available capacity ({total})"
            )));
        }
        let current_len = self.skill_len(baseline);
        if index > current_len {
            return Err(CoreError::InvalidEdit(format!(
                "cannot leave an unregistered gap before skill slot {index} (current length {current_len})"
            )));
        }
        if index < current_len
            && self.effective_skill_kind(baseline, index) == Some(SkillKind::Unknown)
        {
            return Err(CoreError::InvalidEdit(
                "unrecognized skills cannot be changed to a default skill".to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        if index == current_len {
            items.push(SkillDraftItem::New(NewSkillValue::Default { record }));
        } else {
            match &mut items[index] {
                SkillDraftItem::Existing { source_index, edit } => {
                    let base = &baseline.skills()[*source_index];
                    let matches_base = base.classification.kind == SkillKind::Default
                        && base.id.as_deref() == Some(record.id.as_str())
                        && base.name.as_deref() == Some(record.name.as_str())
                        && base.description.as_deref() == Some(record.description.as_str())
                        && base.skill_type.as_deref() == Some(record.skill_type.as_str())
                        && base.key.as_deref() == Some(record.key.as_str());
                    if matches_base {
                        *edit = None;
                    } else {
                        *edit = Some(ExistingSkillEdit::ApplyDefault { record });
                    }
                }
                SkillDraftItem::New(_) => {
                    items[index] = SkillDraftItem::New(NewSkillValue::Default { record });
                }
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Replaces a protected default skill with an original skill (requires two confirmations).
    pub fn replace_default_skill_with_original(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
        first_confirmation: bool,
        second_confirmation: bool,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        if !(first_confirmation && second_confirmation) {
            return Err(CoreError::ConsentRequired(
                "protected default skill replacement requires two confirmations".to_owned(),
            ));
        }
        let name = name.into();
        let description = description.into();
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required when replacing a default skill with an original skill"
                    .to_owned(),
            ));
        }
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        if self.effective_skill_kind(baseline, index) != Some(SkillKind::Default) {
            return Err(CoreError::InvalidEdit(
                "only protected default skills can be replaced with replace_default_skill_with_original"
                    .to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        let new_id = Self::allocate_skill_id_for_items(baseline, items);
        match &mut items[index] {
            SkillDraftItem::Existing { edit, .. } => {
                *edit = Some(ExistingSkillEdit::ReplaceDefaultWithOriginal {
                    new_id,
                    name,
                    description,
                });
            }
            SkillDraftItem::New(NewSkillValue::Default { .. }) => {
                items[index] = SkillDraftItem::New(NewSkillValue::Original {
                    id: new_id,
                    name,
                    description,
                });
            }
            _ => {
                return Err(CoreError::InvalidEdit(
                    "only protected default skills can be replaced with replace_default_skill_with_original"
                        .to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Converts an **unpersisted pending** catalog choice into an original skill with a newly
    /// allocated `skN` ID, mirroring Python v2.3.0 `render_pending_default_original`.
    ///
    /// Callers MUST only invoke this for slots whose default selection has not been persisted yet
    /// (enforced by `sheet-app::Session`). Persisted protected defaults must use
    /// [`CharacterSheetDraft::replace_default_skill_with_original`] with two confirmations.
    pub fn convert_pending_default_to_original(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let name = name.into();
        let description = description.into();
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required for an original skill".to_owned(),
            ));
        }
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        let kind = self.effective_skill_kind(baseline, index);
        if kind != Some(SkillKind::Default) && kind != Some(SkillKind::Original) {
            return Err(CoreError::InvalidEdit(
                "pending default conversion requires a default or pending-converted original slot"
                    .to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        let new_id = Self::allocate_skill_id_for_items(baseline, items);
        match &mut items[index] {
            SkillDraftItem::Existing { edit, .. } => match edit {
                Some(ExistingSkillEdit::ReplaceDefaultWithOriginal {
                    name: old_name,
                    description: old_desc,
                    ..
                }) => {
                    *old_name = name;
                    *old_desc = description;
                }
                _ => {
                    *edit = Some(ExistingSkillEdit::ReplaceDefaultWithOriginal {
                        new_id,
                        name,
                        description,
                    });
                }
            },
            SkillDraftItem::New(NewSkillValue::Original {
                name: old_name,
                description: old_desc,
                ..
            }) => {
                *old_name = name;
                *old_desc = description;
            }
            SkillDraftItem::New(NewSkillValue::Default { .. }) => {
                items[index] = SkillDraftItem::New(NewSkillValue::Original {
                    id: new_id,
                    name,
                    description,
                });
            }
            _ => {
                return Err(CoreError::InvalidEdit(
                    "pending default conversion requires a default or pending-converted original slot"
                        .to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Deletes a skill slot:
    /// - Tail slot (`index == current_len - 1`): removes the JSON object and restores `<li>&nbsp;</li>`.
    /// - Middle slot (`index < current_len - 1`): replaces with an explicit empty skill (`key: "__ce2_empty_slot__"`).
    /// - Rejects `SkillKind::Unknown` slots.
    pub fn delete_skill(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        if self.effective_skill_kind(baseline, index) == Some(SkillKind::Unknown) {
            return Err(CoreError::InvalidEdit(
                "unrecognized skills cannot be deleted".to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        if index == current_len - 1 {
            items.pop();
        } else {
            match &mut items[index] {
                SkillDraftItem::Existing { edit, .. } => {
                    *edit = Some(ExistingSkillEdit::MiddleDeleteToEmpty);
                }
                SkillDraftItem::New(_) => {
                    items[index] = SkillDraftItem::New(NewSkillValue::MiddleDeletedEmpty);
                }
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Clears ONLY skill draft edits without affecting any other section (AUD-109).
    pub fn clear_skill_edits(&mut self) {
        self.skill_items = None;
    }

    /// Replaces the skill slot at `index` with an explicit empty skill (`key: "__ce2_empty_slot__"`)
    /// even when `len == 1` (used for deterministic recovery of middle-delete followed by tail-deletes, AUD-109).
    pub fn replace_skill_with_explicit_empty(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        if self.effective_skill_kind(baseline, index) == Some(SkillKind::Unknown) {
            return Err(CoreError::InvalidEdit(
                "unrecognized skills cannot be replaced with an empty slot".to_owned(),
            ));
        }
        let items = self.ensure_skill_items(baseline)?;
        match &mut items[index] {
            SkillDraftItem::Existing { edit, .. } => {
                *edit = Some(ExistingSkillEdit::MiddleDeleteToEmpty);
            }
            SkillDraftItem::New(_) => {
                items[index] = SkillDraftItem::New(NewSkillValue::MiddleDeletedEmpty);
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Appends a new original skill with an explicit validated unique `id` into the next
    /// contiguous trailing vacant slot (`slot_index == current_len`) for deterministic recovery
    /// and post-save Undo reconstruction (AUD-109 / AUD-110).
    pub fn add_vacant_original_skill_with_id(
        &mut self,
        baseline: &CharacterSheet,
        slot_index: usize,
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let id = id.into();
        let name = name.into();
        let description = description.into();
        if id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill id must not be empty".to_owned(),
            ));
        }
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required when adding a new original skill".to_owned(),
            ));
        }
        let total = Self::total_skill_slots(baseline);
        if slot_index >= total {
            return Err(CoreError::InvalidEdit(format!(
                "vacant skill slot {slot_index} exceeds available capacity ({total})"
            )));
        }
        let current_len = self.skill_len(baseline);
        if slot_index > current_len {
            return Err(CoreError::InvalidEdit(format!(
                "cannot leave an unregistered gap before skill slot {slot_index} (current length {current_len})"
            )));
        }
        if slot_index < current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill slot {slot_index} is already registered (current length {current_len})"
            )));
        }
        let id_taken =
            (0..current_len).any(|i| self.effective_skill_id(baseline, i) == Some(id.as_str()));
        if id_taken {
            return Err(CoreError::InvalidEdit(format!("duplicate skill id '{id}'")));
        }
        let items = self.ensure_skill_items(baseline)?;
        items.push(SkillDraftItem::New(NewSkillValue::Original {
            id,
            name,
            description,
        }));
        Ok(())
    }

    /// Restores an original skill slot with an explicit validated unique `id` while preserving
    /// `SkillKind::Unknown` protection, ID-repair consent, and default-replacement consent
    /// (used for deterministic `SSSE-DRAFT-2` recovery and post-save Undo reconstruction, AUD-109 / AUD-110).
    #[allow(clippy::too_many_arguments)]
    pub fn restore_original_skill_with_id(
        &mut self,
        baseline: &CharacterSheet,
        index: usize,
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        preserve_unknown_json_keys: bool,
        preserve_li_attrs: bool,
        allow_id_repair: bool,
        allow_default_replacement: bool,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        let id = id.into();
        let name = name.into();
        let description = description.into();
        if id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill id must not be empty".to_owned(),
            ));
        }
        if name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "skill name is required for an original skill".to_owned(),
            ));
        }
        let current_len = self.skill_len(baseline);
        if index >= current_len {
            return Err(CoreError::InvalidEdit(format!(
                "skill index {index} out of range"
            )));
        }
        if self.effective_skill_kind(baseline, index) == Some(SkillKind::Unknown) {
            return Err(CoreError::InvalidEdit(
                "unrecognized skills cannot be restored as original skills".to_owned(),
            ));
        }
        let id_taken = (0..current_len)
            .any(|i| i != index && self.effective_skill_id(baseline, i) == Some(id.as_str()));
        if id_taken {
            return Err(CoreError::InvalidEdit(format!("duplicate skill id '{id}'")));
        }
        if let Some(src) = self.skill_source_index(baseline, index) {
            let base = &baseline.skills()[src];
            if base.classification.kind == SkillKind::OriginalNeedsIdRepair && !allow_id_repair {
                return Err(CoreError::ConsentRequired(
                    "original skill requires explicit id repair consent before editing".to_owned(),
                ));
            }
            if base.classification.kind == SkillKind::Default && !allow_default_replacement {
                return Err(CoreError::ConsentRequired(
                    "protected default skill replacement requires consent".to_owned(),
                ));
            }
        }
        let items = self.ensure_skill_items(baseline)?;
        match &mut items[index] {
            SkillDraftItem::Existing { source_index, edit } => {
                let base = &baseline.skills()[*source_index];
                if preserve_unknown_json_keys
                    && matches!(
                        base.classification.kind,
                        SkillKind::Original | SkillKind::OriginalNeedsIdRepair
                    )
                {
                    let repaired_id = if base.id.as_deref() == Some(id.as_str()) {
                        None
                    } else {
                        Some(id)
                    };
                    if repaired_id.is_none()
                        && base.name.as_deref() == Some(name.as_str())
                        && base.description.as_deref() == Some(description.as_str())
                    {
                        *edit = None;
                    } else {
                        *edit = Some(ExistingSkillEdit::EditOriginal {
                            name,
                            description,
                            repaired_id,
                        });
                    }
                } else if preserve_li_attrs {
                    *edit = Some(ExistingSkillEdit::ReplaceDefaultWithOriginal {
                        new_id: id,
                        name,
                        description,
                    });
                } else {
                    *edit = Some(ExistingSkillEdit::EditEmptySlot {
                        name,
                        description,
                        assigned_id: id,
                        preserve_li_attrs: false,
                    });
                }
            }
            SkillDraftItem::New(_) => {
                items[index] = SkillDraftItem::New(NewSkillValue::Original {
                    id,
                    name,
                    description,
                });
            }
        }
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Reorders current draft skill entries by permutation while preserving unedited bytes.
    pub fn reorder_skills(
        &mut self,
        baseline: &CharacterSheet,
        new_order: Vec<usize>,
    ) -> Result<(), CoreError> {
        Self::check_skills_editable(baseline)?;
        // AUD-112: Validate permutation completely BEFORE initializing `self.skill_items`.
        let count = self.skill_len(baseline);
        if new_order.len() != count {
            return Err(CoreError::InvalidEdit(
                "skill reorder permutation length mismatch".to_owned(),
            ));
        }
        let mut seen = vec![false; count];
        for &idx in &new_order {
            if idx >= count || seen[idx] {
                return Err(CoreError::InvalidEdit(
                    "skill reorder must be a valid permutation".to_owned(),
                ));
            }
            seen[idx] = true;
        }
        if new_order.iter().enumerate().all(|(pos, &src)| pos == src) {
            return Ok(());
        }
        let items = self.ensure_skill_items(baseline)?;
        let reordered: Vec<SkillDraftItem> =
            new_order.into_iter().map(|i| items[i].clone()).collect();
        *items = reordered;
        self.normalize_skill_items(baseline);
        Ok(())
    }

    /// Sets the contiguous personality keyword slots (0..=6 unique IDs), independent of `skills` (ADR 0016).
    pub fn set_personalities(
        &mut self,
        baseline: &CharacterSheet,
        keywords: Vec<PersonalityKeywordRecord>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Personalities) {
            return Err(CoreError::SectionReadOnly(SectionName::Personalities));
        }
        if keywords.len() > 6 {
            return Err(CoreError::InvalidEdit(
                "at most 6 personality keywords can be assigned".to_owned(),
            ));
        }
        let mut seen_ids = HashSet::new();
        for kw in &keywords {
            if !seen_ids.insert(kw.id) {
                return Err(CoreError::InvalidEdit(format!(
                    "duplicate personality keyword id {}",
                    kw.id
                )));
            }
        }
        let base_list: Vec<PersonalityKeywordRecord> = baseline
            .personalities()
            .iter()
            .map(|e| e.keyword.clone())
            .collect();
        if keywords == base_list {
            self.personality_slots = None;
        } else {
            self.personality_slots = Some(keywords);
        }
        Ok(())
    }

    fn ensure_memory_items(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<&mut Vec<MemoryDraftItem>, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        Ok(self.memory_items.get_or_insert_with(|| {
            (0..baseline.memories().len())
                .map(|i| MemoryDraftItem::Existing {
                    source_index: i,
                    field_edits: BTreeMap::new(),
                    tags_edit: None,
                    html_preservation: None,
                })
                .collect()
        }))
    }

    fn prune_memories_if_unchanged(&mut self, baseline: &CharacterSheet) {
        let Some(items) = &self.memory_items else {
            return;
        };
        if items.len() != baseline.memories().len() {
            return;
        }
        let unchanged = items.iter().enumerate().all(|(pos, item)| {
            matches!(
                item,
                MemoryDraftItem::Existing {
                    source_index,
                    field_edits,
                    tags_edit,
                    ..
                } if *source_index == pos && field_edits.is_empty() && tags_edit.is_none()
            )
        });
        if unchanged {
            self.memory_items = None;
        }
    }

    /// Edits one text field of a normal (non-placeholder) memory at `pos`.
    pub fn set_memory_field(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        field: MemoryField,
        value: impl Into<String>,
    ) -> Result<(), CoreError> {
        let items = self.ensure_memory_items(baseline)?;
        let item = items
            .get_mut(pos)
            .ok_or_else(|| CoreError::InvalidEdit(format!("memory index {pos} out of range")))?;
        if item.is_placeholder(baseline) {
            return Err(CoreError::InvalidEdit(
                "placeholder memories cannot be edited directly".to_owned(),
            ));
        }
        let value = value.into();
        match item {
            MemoryDraftItem::Existing {
                source_index,
                field_edits,
                ..
            } => {
                if baseline.memories()[*source_index].record.field_value(field) == value.as_str() {
                    field_edits.remove(&field);
                } else {
                    field_edits.insert(field, value);
                }
            }
            MemoryDraftItem::PreservedRaw {
                raw_object_json,
                record,
                ..
            } => {
                if record.field_value(field) != value.as_str() {
                    let mut field_edits = BTreeMap::new();
                    field_edits.insert(field, value.clone());
                    *raw_object_json =
                        patch_memory_json_object(raw_object_json, &field_edits, None)?;
                    record.set_field_value(field, value);
                }
            }
            MemoryDraftItem::New(rec) => {
                rec.set_field_value(field, value);
            }
        }
        self.prune_memories_if_unchanged(baseline);
        Ok(())
    }

    /// Updates the tag list of a normal (non-placeholder) memory at `pos`.
    pub fn set_memory_tags(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        tags: Vec<String>,
    ) -> Result<(), CoreError> {
        let items = self.ensure_memory_items(baseline)?;
        let item = items
            .get_mut(pos)
            .ok_or_else(|| CoreError::InvalidEdit(format!("memory index {pos} out of range")))?;
        if item.is_placeholder(baseline) {
            return Err(CoreError::InvalidEdit(
                "placeholder memories cannot have tags edited directly".to_owned(),
            ));
        }
        match item {
            MemoryDraftItem::Existing {
                source_index,
                tags_edit,
                ..
            } => {
                if baseline.memories()[*source_index].record.tags == tags {
                    *tags_edit = None;
                } else {
                    *tags_edit = Some(tags);
                }
            }
            MemoryDraftItem::PreservedRaw {
                raw_object_json,
                record,
                ..
            } => {
                if record.tags != tags {
                    *raw_object_json =
                        patch_memory_json_object(raw_object_json, &BTreeMap::new(), Some(&tags))?;
                    record.tags = tags;
                }
            }
            MemoryDraftItem::New(rec) => {
                rec.tags = tags;
            }
        }
        self.prune_memories_if_unchanged(baseline);
        Ok(())
    }

    /// Reports whether the draft memory at `pos` can be losslessly preserved across destructive
    /// edits, 6↔7 boundary moves, and recovery/Undo (`AUD-147`), combining baseline HTML/JSON
    /// checks with live in-draft `field_edits` / `tags_edit` size checks.
    ///
    /// Returns `None` when `pos` is out of range.
    pub fn memory_preservation_report(
        &self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Option<MemoryPreservationReport> {
        let len = self.memory_count(baseline);
        if pos >= len {
            return None;
        }
        match &self.memory_items {
            None => Some(baseline.memory_preservation_report(pos)),
            Some(items) => match &items[pos] {
                MemoryDraftItem::Existing {
                    source_index,
                    field_edits,
                    tags_edit,
                    ..
                } => {
                    let base_report = baseline.memory_preservation_report(*source_index);
                    if (!field_edits.is_empty() || tags_edit.is_some())
                        && let Some(raw_obj) = baseline.memory_raw_object_json(*source_index)
                    {
                        let mut issues = match base_report {
                            MemoryPreservationReport::Preservable(_) => Vec::new(),
                            MemoryPreservationReport::Unpreservable { issues } => issues,
                        };
                        match patch_memory_json_object(raw_obj, field_edits, tags_edit.as_deref())
                            .and_then(|patched| sanitize_json_object_for_script(&patched))
                        {
                            Ok(sanitized) => {
                                if sanitized.len() > MAX_RAW_MEMORY_OBJECT_JSON_BYTES
                                    && !issues.iter().any(|i| {
                                        matches!(
                                            i,
                                            MemoryPreservationIssue::RawJsonSizeExceeded { .. }
                                        )
                                    })
                                {
                                    issues.push(MemoryPreservationIssue::RawJsonSizeExceeded {
                                        bytes: sanitized.len(),
                                        max: MAX_RAW_MEMORY_OBJECT_JSON_BYTES,
                                    });
                                }
                            }
                            Err(err) => {
                                issues.push(MemoryPreservationIssue::InvalidRawJson {
                                    reason: err.to_string(),
                                });
                            }
                        }
                        if issues.is_empty() {
                            return Some(baseline.memory_preservation_report(*source_index));
                        }
                        return Some(MemoryPreservationReport::Unpreservable { issues });
                    }
                    Some(base_report)
                }
                MemoryDraftItem::PreservedRaw {
                    raw_object_json,
                    html_preservation,
                    ..
                } => {
                    if raw_object_json.len() > MAX_RAW_MEMORY_OBJECT_JSON_BYTES {
                        Some(MemoryPreservationReport::Unpreservable {
                            issues: vec![MemoryPreservationIssue::RawJsonSizeExceeded {
                                bytes: raw_object_json.len(),
                                max: MAX_RAW_MEMORY_OBJECT_JSON_BYTES,
                            }],
                        })
                    } else {
                        Some(MemoryPreservationReport::Preservable(
                            html_preservation.clone(),
                        ))
                    }
                }
                MemoryDraftItem::New(_) => Some(MemoryPreservationReport::Preservable(None)),
            },
        }
    }

    /// Checks whether moving the memory at `from_pos` to `to_pos` is permitted without mutating
    /// the draft (`AUD-147`).
    ///
    /// Inspects every memory that would cross the 6↔7 HTML display boundary (`old_idx < 6` to
    /// `new_idx >= 6`) — both direct moves and indirect pushes — using the unified
    /// [`Self::memory_preservation_report`].
    pub fn check_move_memory(
        &self,
        baseline: &CharacterSheet,
        from_pos: usize,
        to_pos: usize,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        let len = self.memory_count(baseline);
        if from_pos >= len || to_pos >= len {
            return Err(CoreError::InvalidEdit(
                "memory move position out of range".to_owned(),
            ));
        }
        if from_pos == to_pos {
            return Ok(());
        }
        let mut order: Vec<usize> = (0..len).collect();
        let moved = order.remove(from_pos);
        order.insert(to_pos, moved);
        for (new_idx, &old_idx) in order.iter().enumerate() {
            if old_idx < 6
                && new_idx >= 6
                && let Some(report) = self.memory_preservation_report(baseline, old_idx)
                && !report.is_preservable()
            {
                let summary = report
                    .issues()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(CoreError::InvalidEdit(format!(
                    "cannot move memory across HTML/JSON boundary (slot {old_idx} -> {new_idx}): unpreservable attributes ({summary})"
                )));
            }
        }
        Ok(())
    }

    /// Moves a memory from `from_pos` to `to_pos` (including across the 6↔7 HTML display boundary).
    ///
    /// Rejects moves that would push an unpreservable memory out of slots `0..6` into
    /// JSON-only slots `6..` (directly or indirectly) without mutating draft state (`AUD-147` /
    /// `AUD-112`).
    pub fn move_memory(
        &mut self,
        baseline: &CharacterSheet,
        from_pos: usize,
        to_pos: usize,
    ) -> Result<(), CoreError> {
        self.check_move_memory(baseline, from_pos, to_pos)?;
        if from_pos == to_pos {
            self.prune_memories_if_unchanged(baseline);
            return Ok(());
        }
        let items = self.ensure_memory_items(baseline)?;
        let item = items.remove(from_pos);
        items.insert(to_pos, item);
        self.prune_memories_if_unchanged(baseline);
        Ok(())
    }

    /// Appends a new normal memory with an explicit unique `memory_id` (enforces the 15-item limit).
    pub fn add_normal_memory(
        &mut self,
        baseline: &CharacterSheet,
        memory_id: impl Into<String>,
    ) -> Result<usize, CoreError> {
        let memory_id = memory_id.into();
        if memory_id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "memory_id must not be empty".to_owned(),
            ));
        }
        let items = self.ensure_memory_items(baseline)?;
        if items.len() >= MAX_MEMORIES {
            return Err(CoreError::InvalidEdit(format!(
                "cannot add memory beyond {MAX_MEMORIES}-item limit"
            )));
        }
        if items.iter().any(|it| it.id(baseline) == memory_id.as_str()) {
            return Err(CoreError::InvalidEdit(format!(
                "duplicate memory id {memory_id}"
            )));
        }
        items.push(MemoryDraftItem::New(MemoryRecord::new_normal(memory_id)));
        Ok(items.len() - 1)
    }

    /// Appends a validated memory object preserving unknown JSON keys, ADR 0012 tag encoding,
    /// and validated unknown HTML attributes (`AUD-143`).
    ///
    /// Performs all validation and optional field/tag patching BEFORE mutating draft state (`AUD-112`).
    pub fn add_preserved_memory(
        &mut self,
        baseline: &CharacterSheet,
        raw_object_json: Vec<u8>,
        target_record: MemoryRecord,
        html_preservation: Option<MemoryHtmlPreservation>,
    ) -> Result<usize, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        if self.memory_count(baseline) >= MAX_MEMORIES {
            return Err(CoreError::InvalidEdit(format!(
                "cannot add memory beyond {MAX_MEMORIES}-item limit"
            )));
        }
        if let Some(ref pres) = html_preservation {
            validate_memory_html_preservation(pres)?;
        }
        let parsed = validate_raw_memory_object_json(&raw_object_json)?;
        if parsed.is_placeholder != target_record.is_placeholder
            || (!target_record.is_placeholder && parsed.id != target_record.id)
        {
            return Err(CoreError::InvalidEdit(
                "preserved memory raw JSON does not match target id/placeholder".to_owned(),
            ));
        }
        if !target_record.is_placeholder {
            let duplicate = if let Some(items) = &self.memory_items {
                items
                    .iter()
                    .any(|it| !it.is_placeholder(baseline) && it.id(baseline) == target_record.id)
            } else {
                baseline
                    .memories()
                    .iter()
                    .any(|e| !e.record.is_placeholder && e.record.id == target_record.id)
            };
            if duplicate {
                return Err(CoreError::InvalidEdit(format!(
                    "duplicate memory id {}",
                    target_record.id
                )));
            }
        }
        let mut field_edits = BTreeMap::new();
        for field in [
            MemoryField::Title,
            MemoryField::Summary,
            MemoryField::Location,
            MemoryField::Intent,
            MemoryField::Outcome,
        ] {
            if parsed.field_value(field) != target_record.field_value(field) {
                field_edits.insert(field, target_record.field_value(field).to_owned());
            }
        }
        let tags_edit =
            (parsed.tags != target_record.tags).then_some(target_record.tags.as_slice());
        let final_raw = if !field_edits.is_empty() || tags_edit.is_some() {
            patch_memory_json_object(&raw_object_json, &field_edits, tags_edit)?
        } else {
            raw_object_json
        };
        let items = self.ensure_memory_items(baseline)?;
        items.push(MemoryDraftItem::PreservedRaw {
            raw_object_json: final_raw,
            record: target_record,
            html_preservation,
        });
        Ok(items.len() - 1)
    }

    /// Attaches validated HTML tag encoding / unknown attributes to a memory draft item (`AUD-143`).
    pub fn set_memory_html_preservation(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        html_preservation: Option<MemoryHtmlPreservation>,
    ) -> Result<(), CoreError> {
        if let Some(ref pres) = html_preservation {
            validate_memory_html_preservation(pres)?;
        }
        let items = self.ensure_memory_items(baseline)?;
        let item = items
            .get_mut(pos)
            .ok_or_else(|| CoreError::InvalidEdit(format!("memory index {pos} out of range")))?;
        match item {
            MemoryDraftItem::Existing {
                html_preservation: slot,
                ..
            }
            | MemoryDraftItem::PreservedRaw {
                html_preservation: slot,
                ..
            } => {
                *slot = html_preservation;
            }
            MemoryDraftItem::New(_) => {}
        }
        Ok(())
    }

    /// Appends a blank placeholder memory (`isPlaceholder: true`) while enforcing the 15-item limit.
    ///
    /// Validates read-only state and capacity BEFORE allocating draft state (AUD-112 invariance).
    pub fn add_placeholder_memory(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<usize, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        if self.memory_count(baseline) >= MAX_MEMORIES {
            return Err(CoreError::InvalidEdit(format!(
                "cannot add memory beyond {MAX_MEMORIES}-item limit"
            )));
        }
        let items = self.ensure_memory_items(baseline)?;
        items.push(MemoryDraftItem::New(MemoryRecord::empty_placeholder()));
        Ok(items.len() - 1)
    }

    /// Fills remaining memory slots up to [`MAX_MEMORIES`] (15) with blank placeholders.
    ///
    /// Returns the number of placeholder entries added. When the draft already has 15 or more
    /// memories, returns `Ok(0)` without mutating the draft (preserving `has_changes()`).
    pub fn fill_placeholder_memories(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<usize, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        let current_len = self.memory_count(baseline);
        if current_len >= MAX_MEMORIES {
            return Ok(0);
        }
        let added = MAX_MEMORIES - current_len;
        let items = self.ensure_memory_items(baseline)?;
        for _ in 0..added {
            items.push(MemoryDraftItem::New(MemoryRecord::empty_placeholder()));
        }
        Ok(added)
    }

    fn check_destructive_memory_edit(
        &self,
        baseline: &CharacterSheet,
        pos: usize,
        action: &str,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        let Some(report) = self.memory_preservation_report(baseline, pos) else {
            return Err(CoreError::InvalidEdit(format!(
                "memory index {pos} out of range"
            )));
        };
        if !report.is_preservable() {
            let summary = report
                .issues()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CoreError::InvalidEdit(format!(
                "cannot {action} memory at slot {pos}: unpreservable attributes ({summary})"
            )));
        }
        Ok(())
    }

    /// Checks whether removing the memory at `pos` is permitted without mutating the draft (`AUD-147`).
    pub fn check_remove_memory(
        &self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Result<(), CoreError> {
        self.check_destructive_memory_edit(baseline, pos, "remove")
    }

    /// Checks whether replacing the memory at `pos` with a blank placeholder is permitted without
    /// mutating the draft (`AUD-147`).
    pub fn check_replace_memory_with_placeholder(
        &self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Result<(), CoreError> {
        self.check_destructive_memory_edit(baseline, pos, "replace")
    }

    /// Removes the memory at `pos`.
    ///
    /// Rejects removal of unpreservable memories before mutating draft state (`AUD-147` / `AUD-112`).
    pub fn remove_memory(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Result<(), CoreError> {
        self.check_remove_memory(baseline, pos)?;
        let items = self.ensure_memory_items(baseline)?;
        items.remove(pos);
        self.prune_memories_if_unchanged(baseline);
        Ok(())
    }

    /// Converts a placeholder memory at `pos` into a normal memory with `memory_id`.
    pub fn convert_placeholder_to_normal(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        memory_id: impl Into<String>,
    ) -> Result<(), CoreError> {
        let memory_id = memory_id.into();
        if memory_id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "memory_id must not be empty".to_owned(),
            ));
        }
        let items = self.ensure_memory_items(baseline)?;
        if pos >= items.len() {
            return Err(CoreError::InvalidEdit(format!(
                "memory index {pos} out of range"
            )));
        }
        if !items[pos].is_placeholder(baseline) {
            return Err(CoreError::InvalidEdit(
                "target memory is not a placeholder".to_owned(),
            ));
        }
        if items.iter().any(|it| it.id(baseline) == memory_id.as_str()) {
            return Err(CoreError::InvalidEdit(format!(
                "duplicate memory id {memory_id}"
            )));
        }
        items[pos] = MemoryDraftItem::New(MemoryRecord::new_normal(memory_id));
        Ok(())
    }

    /// Replaces the memory at `pos` with a blank placeholder entry (`isPlaceholder: true`).
    ///
    /// Rejects replacement of unpreservable memories before mutating draft state (`AUD-147` / `AUD-112`).
    pub fn replace_memory_with_placeholder(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Result<(), CoreError> {
        self.check_replace_memory_with_placeholder(baseline, pos)?;
        let items = self.ensure_memory_items(baseline)?;
        items[pos] = MemoryDraftItem::New(MemoryRecord::empty_placeholder());
        Ok(())
    }

    pub fn memory_count(&self, baseline: &CharacterSheet) -> usize {
        self.memory_items
            .as_ref()
            .map_or_else(|| baseline.memories().len(), Vec::len)
    }

    pub fn memory_record(&self, baseline: &CharacterSheet, pos: usize) -> Option<MemoryRecord> {
        if let Some(items) = &self.memory_items {
            items.get(pos).map(|it| it.resolve_record(baseline))
        } else {
            baseline.memories().get(pos).map(|e| e.record.clone())
        }
    }

    /// Replaces the main icon with a validated `data:image/webp;base64,...` URI (R3-S3 / T-SURVEY-08).
    pub fn set_icon_webp(
        &mut self,
        baseline: &CharacterSheet,
        webp_data_uri: impl Into<String>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::Icon) {
            return Err(CoreError::SectionReadOnly(SectionName::Icon));
        }
        let uri = webp_data_uri.into();
        validate_webp_data_uri(&uri)?;
        if baseline
            .icon_info()
            .is_some_and(|i| i.mime == "image/webp" && i.data_uri == uri)
        {
            self.icon_webp_edit = None;
        } else {
            self.icon_webp_edit = Some(uri);
        }
        Ok(())
    }

    /// Sets `data.voiceId` to a non-empty string (R3-S3).
    pub fn set_voice_id(
        &mut self,
        baseline: &CharacterSheet,
        voice_id: impl Into<String>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::VoiceId) {
            return Err(CoreError::SectionReadOnly(SectionName::VoiceId));
        }
        let voice_id = voice_id.into();
        if voice_id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "voiceId must not be empty; use clear_voice_id to remove".to_owned(),
            ));
        }
        if baseline.voice_state() == &VoiceState::Set(voice_id.clone()) {
            self.voice_edit = None;
        } else {
            self.voice_edit = Some(VoiceEdit::Set(voice_id));
        }
        Ok(())
    }

    /// Clears `data.voiceId`, removing the JSON member and required comma (R3-S3).
    pub fn clear_voice_id(&mut self, baseline: &CharacterSheet) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::VoiceId) {
            return Err(CoreError::SectionReadOnly(SectionName::VoiceId));
        }
        if baseline.voice_state() == &VoiceState::Absent {
            self.voice_edit = None;
        } else {
            self.voice_edit = Some(VoiceEdit::Clear);
        }
        Ok(())
    }

    /// Restores an exact empty `data.voiceId` representation (`null` vs `""`) (`AUD-140`).
    pub fn restore_empty_voice_id(
        &mut self,
        baseline: &CharacterSheet,
        kind: VoiceEmptyKind,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::VoiceId) {
            return Err(CoreError::SectionReadOnly(SectionName::VoiceId));
        }
        if baseline.voice_state() == &VoiceState::Empty && baseline.voice_empty_kind() == Some(kind)
        {
            self.voice_edit = None;
        } else {
            self.voice_edit = Some(VoiceEdit::RestoreEmpty(kind));
        }
        Ok(())
    }

    fn ensure_sub_icon_items(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<&mut Vec<SubIconDraftItem>, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        let needs_init = !matches!(self.sub_icons_edit, Some(SubIconsEdit::Items(_)));
        if needs_init {
            let seeded = if matches!(
                self.sub_icons_edit,
                Some(SubIconsEdit::RemoveKey | SubIconsEdit::EmptyArray)
            ) {
                Vec::new()
            } else {
                (0..baseline.sub_icons().len())
                    .map(|i| SubIconDraftItem::Existing {
                        source_index: i,
                        label_edit: None,
                    })
                    .collect()
            };
            self.sub_icons_edit = Some(SubIconsEdit::Items(seeded));
        }
        match self.sub_icons_edit.as_mut() {
            Some(SubIconsEdit::Items(items)) => Ok(items),
            _ => unreachable!("sub_icons_edit initialized to Items"),
        }
    }

    fn current_sub_icon_len(&self, baseline: &CharacterSheet) -> usize {
        match &self.sub_icons_edit {
            Some(SubIconsEdit::Items(items)) => items.len(),
            Some(SubIconsEdit::RemoveKey | SubIconsEdit::EmptyArray) => 0,
            None => baseline.sub_icons().len(),
        }
    }

    fn prune_sub_icons_if_unchanged(&mut self, baseline: &CharacterSheet) {
        match &self.sub_icons_edit {
            None => {}
            Some(SubIconsEdit::RemoveKey) => {
                if !baseline.has_sub_icons_key() {
                    self.sub_icons_edit = None;
                }
            }
            Some(SubIconsEdit::EmptyArray) => {
                if baseline.has_sub_icons_key() && baseline.sub_icons().is_empty() {
                    self.sub_icons_edit = None;
                }
            }
            Some(SubIconsEdit::Items(items)) => {
                if items.len() != baseline.sub_icons().len() {
                    return;
                }
                let unchanged = items.iter().enumerate().all(|(pos, it)| {
                    matches!(
                        it,
                        SubIconDraftItem::Existing {
                            source_index,
                            label_edit: None
                        } if *source_index == pos
                    )
                });
                if unchanged {
                    self.sub_icons_edit = None;
                }
            }
        }
    }

    /// Restores an explicit empty `"subIcons": []` array distinct from key omission (`AUD-145`).
    pub fn restore_empty_sub_icons_array(
        &mut self,
        baseline: &CharacterSheet,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        if baseline.has_sub_icons_key() && baseline.sub_icons().is_empty() {
            self.sub_icons_edit = None;
        } else {
            self.sub_icons_edit = Some(SubIconsEdit::EmptyArray);
        }
        Ok(())
    }

    /// Clears only pending `subIcons` draft edits without disturbing any other section.
    pub fn reset_sub_icons_edit(&mut self) {
        self.sub_icons_edit = None;
    }

    /// Updates `data.subIcons` (0..=8 validated WebP entries; empty removes `subIcons` member) (R3-S3 / AUD-75).
    pub fn set_sub_icons(
        &mut self,
        baseline: &CharacterSheet,
        icons: Vec<SubIconInfo>,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        if icons.len() > MAX_ADDITIONAL_ICONS {
            return Err(CoreError::InvalidEdit(format!(
                "at most {MAX_ADDITIONAL_ICONS} additional icons are allowed"
            )));
        }
        if icons.is_empty() {
            self.sub_icons_edit = Some(SubIconsEdit::RemoveKey);
            self.prune_sub_icons_if_unchanged(baseline);
            return Ok(());
        }
        let mut used_src = vec![false; baseline.sub_icons().len()];
        let mut next_items = Vec::with_capacity(icons.len());
        for icon in icons {
            validate_webp_data_uri(&icon.data_uri)?;
            if let Some(src_idx) = baseline
                .sub_icons()
                .iter()
                .enumerate()
                .position(|(i, b)| !used_src[i] && *b == icon)
            {
                used_src[src_idx] = true;
                next_items.push(SubIconDraftItem::Existing {
                    source_index: src_idx,
                    label_edit: None,
                });
            } else {
                validate_additional_icon_label(&icon.label)?;
                next_items.push(SubIconDraftItem::New(icon));
            }
        }
        self.sub_icons_edit = Some(SubIconsEdit::Items(next_items));
        self.prune_sub_icons_if_unchanged(baseline);
        Ok(())
    }

    /// Appends one validated `subIcons` entry (up to [`MAX_ADDITIONAL_ICONS`] = 8).
    ///
    /// Validates read-only state, capacity, WebP URI, and 20 UTF-16 label BEFORE allocating
    /// draft state so rejected calls never leave `has_changes() == true` (AUD-112 invariance).
    pub fn add_sub_icon(
        &mut self,
        baseline: &CharacterSheet,
        icon: SubIconInfo,
    ) -> Result<usize, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        if self.current_sub_icon_len(baseline) >= MAX_ADDITIONAL_ICONS {
            return Err(CoreError::InvalidEdit(format!(
                "at most {MAX_ADDITIONAL_ICONS} additional icons are allowed"
            )));
        }
        validate_webp_data_uri(&icon.data_uri)?;
        validate_additional_icon_label(&icon.label)?;
        let items = self.ensure_sub_icon_items(baseline)?;
        items.push(SubIconDraftItem::New(icon));
        Ok(items.len() - 1)
    }

    /// Appends a validated `subIcons` object while preserving all unknown outer and inner JSON keys (`AUD-141`).
    ///
    /// Validates read-only state, capacity, script-safety, JSON structure, WebP URI, and optional
    /// label override BEFORE allocating draft state (`AUD-112` invariance).
    pub fn add_preserved_sub_icon(
        &mut self,
        baseline: &CharacterSheet,
        raw_object_json: Vec<u8>,
        label_override: Option<String>,
    ) -> Result<usize, CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        if self.current_sub_icon_len(baseline) >= MAX_ADDITIONAL_ICONS {
            return Err(CoreError::InvalidEdit(format!(
                "at most {MAX_ADDITIONAL_ICONS} additional icons are allowed"
            )));
        }
        let mut info = validate_raw_sub_icon_object_json(&raw_object_json)?;
        let raw_object_json = if let Some(lbl) = label_override
            && lbl != info.label
        {
            validate_additional_icon_label(&lbl)?;
            let patched = patch_sub_icon_label_in_object(&raw_object_json, &lbl)?;
            info.label = lbl;
            patched
        } else {
            raw_object_json
        };
        let items = self.ensure_sub_icon_items(baseline)?;
        items.push(SubIconDraftItem::PreservedRaw {
            raw_object_json,
            info,
        });
        Ok(items.len() - 1)
    }

    /// Edits the label of one `subIcons` entry in-place while preserving all unknown keys (AUD-75 / AUD-141).
    pub fn edit_sub_icon_label(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        new_label: impl Into<String>,
    ) -> Result<(), CoreError> {
        let new_label = new_label.into();
        validate_additional_icon_label(&new_label)?;
        self.apply_sub_icon_label_inner(baseline, pos, new_label, false)
    }

    /// Restores a loadable legacy label on an existing or preserved `subIcons` entry during
    /// lossless history Undo or verified recovery (`AUD-146`).
    ///
    /// Validates read-only state, loadable label bounds (`chars().count() <= 20`), and slot range
    /// BEFORE allocating draft state (`AUD-112` invariance). Rejects `SubIconDraftItem::New(_)`.
    pub fn restore_sub_icon_label(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        restored_label: impl Into<String>,
    ) -> Result<(), CoreError> {
        let restored_label = restored_label.into();
        validate_loadable_sub_icon_label(&restored_label)?;
        self.apply_sub_icon_label_inner(baseline, pos, restored_label, true)
    }

    fn apply_sub_icon_label_inner(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
        new_label: String,
        existing_only: bool,
    ) -> Result<(), CoreError> {
        if baseline.whole_sheet_read_only() {
            return Err(CoreError::WholeSheetReadOnly);
        }
        if !baseline.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        if pos >= self.current_sub_icon_len(baseline) {
            return Err(CoreError::InvalidEdit(format!(
                "subIcon index {pos} out of range"
            )));
        }
        if existing_only
            && let Some(SubIconsEdit::Items(items)) = &self.sub_icons_edit
            && matches!(items[pos], SubIconDraftItem::New(_))
        {
            return Err(CoreError::InvalidEdit(
                "cannot restore legacy label onto a newly created subIcon".to_owned(),
            ));
        }
        let items = self.ensure_sub_icon_items(baseline)?;
        match &mut items[pos] {
            SubIconDraftItem::Existing {
                source_index,
                label_edit,
            } => {
                if baseline.sub_icons()[*source_index].label == new_label {
                    *label_edit = None;
                } else {
                    *label_edit = Some(new_label);
                }
            }
            SubIconDraftItem::PreservedRaw {
                raw_object_json,
                info,
            } => {
                if info.label != new_label {
                    *raw_object_json = patch_sub_icon_label_in_object(raw_object_json, &new_label)?;
                    info.label = new_label;
                }
            }
            SubIconDraftItem::New(info) => {
                info.label = new_label;
            }
        }
        self.prune_sub_icons_if_unchanged(baseline);
        Ok(())
    }

    /// Reorders `subIcons` entries by permutation while preserving unknown keys verbatim (AUD-75).
    pub fn reorder_sub_icons(
        &mut self,
        baseline: &CharacterSheet,
        new_order: Vec<usize>,
    ) -> Result<(), CoreError> {
        let items = self.ensure_sub_icon_items(baseline)?;
        if new_order.len() != items.len() {
            return Err(CoreError::InvalidEdit(
                "subIcons reorder permutation length mismatch".to_owned(),
            ));
        }
        let mut seen = vec![false; items.len()];
        for &idx in &new_order {
            if idx >= items.len() || seen[idx] {
                return Err(CoreError::InvalidEdit(
                    "subIcons reorder must be a valid permutation".to_owned(),
                ));
            }
            seen[idx] = true;
        }
        let reordered: Vec<SubIconDraftItem> =
            new_order.into_iter().map(|i| items[i].clone()).collect();
        *items = reordered;
        self.prune_sub_icons_if_unchanged(baseline);
        Ok(())
    }

    /// Removes one `subIcons` entry; removing the last entry removes the `subIcons` member (AUD-75).
    pub fn remove_sub_icon(
        &mut self,
        baseline: &CharacterSheet,
        pos: usize,
    ) -> Result<(), CoreError> {
        let items = self.ensure_sub_icon_items(baseline)?;
        if pos >= items.len() {
            return Err(CoreError::InvalidEdit(format!(
                "subIcon index {pos} out of range"
            )));
        }
        items.remove(pos);
        if items.is_empty() {
            self.sub_icons_edit = Some(SubIconsEdit::RemoveKey);
        }
        self.prune_sub_icons_if_unchanged(baseline);
        Ok(())
    }

    pub fn has_changes(&self) -> bool {
        self.name_edit.is_some()
            || self.name_reading_edit.is_some()
            || !self.profile_edits.is_empty()
            || !self.status_edits.is_empty()
            || self.icon_webp_edit.is_some()
            || self.skill_items.is_some()
            || self.personality_slots.is_some()
            || self.memory_items.is_some()
            || self.voice_edit.is_some()
            || self.sub_icons_edit.is_some()
    }

    pub fn clear(&mut self) {
        self.name_edit = None;
        self.name_reading_edit = None;
        self.profile_edits.clear();
        self.status_edits.clear();
        self.icon_webp_edit = None;
        self.skill_items = None;
        self.personality_slots = None;
        self.memory_items = None;
        self.voice_edit = None;
        self.sub_icons_edit = None;
    }

    pub fn name_value<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        if let Some(edited) = self.name_edit.as_deref() {
            Some(edited)
        } else {
            baseline.name_value()
        }
    }

    pub fn edited_name(&self) -> Option<&str> {
        self.name_edit.as_deref()
    }

    pub fn name_reading_value<'a>(&'a self, baseline: &'a CharacterSheet) -> Option<&'a str> {
        if let Some(edited) = self.name_reading_edit.as_deref() {
            Some(edited)
        } else {
            baseline.name_reading_value()
        }
    }

    pub fn edited_name_reading(&self) -> Option<&str> {
        self.name_reading_edit.as_deref()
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

    pub fn status_rank(&self, baseline: &CharacterSheet, field: StatusField) -> Option<StatusRank> {
        self.status_edits
            .get(&field)
            .copied()
            .or_else(|| baseline.status_rank(field))
    }

    /// Returns the number of registered skill entries currently in the draft.
    pub fn skill_len(&self, baseline: &CharacterSheet) -> usize {
        self.skill_items
            .as_ref()
            .map_or_else(|| baseline.skills().len(), Vec::len)
    }

    /// Returns the baseline origin index of the skill at `index`, or `None` for newly added slots.
    pub fn skill_source_index(&self, baseline: &CharacterSheet, index: usize) -> Option<usize> {
        if let Some(items) = &self.skill_items {
            items.get(index).and_then(SkillDraftItem::source_index)
        } else if index < baseline.skills().len() {
            Some(index)
        } else {
            None
        }
    }

    /// Returns the effective skill ID at `index` after applying drafted edits (AUD-72 / AUD-106).
    pub fn effective_skill_id<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        index: usize,
    ) -> Option<&'a str> {
        if let Some(items) = &self.skill_items {
            return items.get(index).and_then(|it| it.effective_id(baseline));
        }
        baseline.skills().get(index).and_then(|e| e.id.as_deref())
    }

    /// Returns the effective skill classification at `index` after applying drafted edits (AUD-72 / AUD-106).
    pub fn effective_skill_kind(
        &self,
        baseline: &CharacterSheet,
        index: usize,
    ) -> Option<SkillKind> {
        if let Some(items) = &self.skill_items {
            return items.get(index).map(|it| it.effective_kind(baseline));
        }
        baseline.skills().get(index).map(|e| e.classification.kind)
    }

    /// Returns the effective skill name at `index` after applying drafted edits.
    pub fn effective_skill_name<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        index: usize,
    ) -> Option<&'a str> {
        if let Some(items) = &self.skill_items {
            return items.get(index).and_then(|it| it.effective_name(baseline));
        }
        baseline.skills().get(index).and_then(|e| e.name.as_deref())
    }

    /// Returns the effective skill description at `index` after applying drafted edits.
    pub fn effective_skill_description<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        index: usize,
    ) -> Option<&'a str> {
        if let Some(items) = &self.skill_items {
            return items
                .get(index)
                .and_then(|it| it.effective_description(baseline));
        }
        baseline
            .skills()
            .get(index)
            .and_then(|e| e.description.as_deref())
    }

    /// Returns the effective skill type at `index` after applying drafted edits.
    pub fn effective_skill_type<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        index: usize,
    ) -> Option<&'a str> {
        if let Some(items) = &self.skill_items {
            return items.get(index).and_then(|it| it.effective_type(baseline));
        }
        baseline
            .skills()
            .get(index)
            .and_then(|e| e.skill_type.as_deref())
    }

    /// Returns the effective skill key at `index` after applying drafted edits.
    pub fn effective_skill_key<'a>(
        &'a self,
        baseline: &'a CharacterSheet,
        index: usize,
    ) -> Option<&'a str> {
        if let Some(items) = &self.skill_items {
            return items.get(index).and_then(|it| it.effective_key(baseline));
        }
        baseline.skills().get(index).and_then(|e| e.key.as_deref())
    }

    pub fn edited_status_fields(&self) -> &BTreeMap<StatusField, StatusRank> {
        &self.status_edits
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

    let script_offset = script_span.content.start();

    // 1. name
    let (name_diag, name_slot) = diagnose_name(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(name_diag);

    // 2. profile
    let (profile_diag, profile_slots) = diagnose_profile(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(profile_diag);

    // 3. status
    let (status_diag, status_slots, status_charm) = diagnose_status(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(status_diag);

    // 4. icon
    let (icon_diag, icon_info, icon_spans) = diagnose_icon(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(icon_diag);

    // 5. skills
    let (skills_diag, skills, skills_array_span, vacant_skill_li_spans) = diagnose_skills(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        skills_arr,
        &skills_ul_span,
        whole_code,
        whole_reason,
    )?;
    sections.push(skills_diag);

    // 6. personalities (independent of skills read-only per ADR 0016!)
    let (personalities_diag, personalities, personalities_array_span, personality_li_content_spans) =
        diagnose_personalities(
            raw_bytes,
            json_bytes,
            script_offset,
            data_obj,
            whole_code,
            whole_reason,
        )?;
    sections.push(personalities_diag);

    // 7. memories
    let (memories_diag, memories, memories_array_span, memory_li_spans) = diagnose_memories(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(memories_diag);

    // 8. voiceId
    let (voice_diag, voice_state, voice_empty_kind) =
        diagnose_voice_id(json_bytes, data_obj, whole_code, whole_reason);
    sections.push(voice_diag);

    // 9. subIcons
    let (sub_icons_diag, sub_icons, has_sub_icons_key, sub_icon_object_spans) = diagnose_sub_icons(
        raw_bytes,
        json_bytes,
        script_offset,
        data_obj,
        whole_code,
        whole_reason,
    )?;
    sections.push(sub_icons_diag);

    let data_object_span = data_member
        .value
        .span
        .offset_by(script_offset, raw_bytes.len())?;
    let voice_member_span = data_obj
        .get("voiceId")
        .and_then(|m| m.member_span.offset_by(script_offset, raw_bytes.len()).ok());
    let voice_value_span = data_obj
        .get("voiceId")
        .and_then(|m| m.value.span.offset_by(script_offset, raw_bytes.len()).ok());
    let sub_icons_member_span = data_obj
        .get("subIcons")
        .and_then(|m| m.member_span.offset_by(script_offset, raw_bytes.len()).ok());
    let sub_icons_value_span = data_obj
        .get("subIcons")
        .and_then(|m| m.value.span.offset_by(script_offset, raw_bytes.len()).ok());

    let (name_reading_state, name_reading_value_span) = if data_obj.has_duplicate_key("nameReading")
    {
        (
            NameReadingState::ReadOnlyUnsupported {
                reason: "data.nameReading キーが重複しているため編集できません".to_owned(),
            },
            None,
        )
    } else if let Some(mem) = data_obj.get("nameReading") {
        if let Some(val) = mem.value.as_str() {
            let span = mem
                .value
                .span
                .offset_by(script_offset, raw_bytes.len())
                .ok();
            (NameReadingState::Present(val.to_owned()), span)
        } else {
            (
                NameReadingState::ReadOnlyUnsupported {
                    reason: "data.nameReading が文字列以外の型のため編集できません".to_owned(),
                },
                None,
            )
        }
    } else {
        (NameReadingState::Absent, None)
    };

    Ok(CharacterSheet {
        raw,
        format_version,
        whole_sheet_read_only,
        diagnostic_baseline: DiagnosticBaseline { sections },
        data_object_span,
        name_slot,
        name_reading_state,
        name_reading_value_span,
        profile_slots,
        status_slots,
        status_charm,
        icon_info,
        icon_spans,
        skills,
        skills_array_span,
        vacant_skill_li_spans,
        personalities,
        personalities_array_span,
        personality_li_content_spans,
        memories,
        memories_array_span,
        memory_li_spans,
        voice_state,
        voice_empty_kind,
        voice_member_span,
        voice_value_span,
        sub_icons,
        has_sub_icons_key,
        sub_icons_member_span,
        sub_icons_value_span,
        sub_icon_object_spans,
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

    let mut plan = PatchPlan::new();
    let mut patch_count = 0usize;

    // 1. Name local patch
    if let Some(new_name) = draft.edited_name() {
        if !sheet.is_section_editable(SectionName::Name) {
            return Err(CoreError::SectionReadOnly(SectionName::Name));
        }
        let slot = sheet
            .name_slot
            .as_ref()
            .ok_or(CoreError::SectionReadOnly(SectionName::Name))?;
        let display = if new_name.is_empty() {
            EMPTY_DISPLAY
        } else {
            new_name
        };
        plan.push(
            slot.json_value_span,
            encode_script_safe_json_string(new_name),
        );
        plan.push(slot.html_content_span, encode_html_text(display));
        patch_count += 2;
    }

    // 2. Profile local patches
    if !draft.edited_profile_fields().is_empty() {
        if !sheet.is_section_editable(SectionName::Profile) {
            return Err(CoreError::SectionReadOnly(SectionName::Profile));
        }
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
    }

    // 3. Status local patches
    if !draft.edited_status_fields().is_empty() {
        if !sheet.is_section_editable(SectionName::Status) {
            return Err(CoreError::SectionReadOnly(SectionName::Status));
        }
        for (&field, &new_rank) in draft.edited_status_fields() {
            let slot = sheet
                .status_slots
                .get(&field)
                .ok_or(CoreError::SectionReadOnly(SectionName::Status))?;
            plan.push(
                slot.json_value_span,
                encode_script_safe_json_string(new_rank.as_str()),
            );
            plan.push(
                slot.rank_content_span,
                new_rank.as_str().as_bytes().to_vec(),
            );
            let active = new_rank.active_count();
            for (idx, &gauge_span) in slot.gauge_li_spans.iter().enumerate() {
                let li_bytes = if idx < active {
                    b"<li class=\"active\"></li>".to_vec()
                } else {
                    b"<li></li>".to_vec()
                };
                plan.push(gauge_span, li_bytes);
            }
            patch_count += 8;
        }
    }

    // 4. Skills local patches (variable-count add/delete/default/replace/repair/reorder, AUD-106)
    if let Some(items) = &draft.skill_items {
        if !sheet.is_section_editable(SectionName::Skills) {
            return Err(CoreError::SectionReadOnly(SectionName::Skills));
        }
        let raw = sheet.raw_bytes();
        let base_skills = sheet.skills();
        let is_identity_len = items.len() == base_skills.len()
            && items
                .iter()
                .enumerate()
                .all(|(pos, it)| it.source_index() == Some(pos));

        let render_item = |item: &SkillDraftItem| -> Result<(Option<Vec<u8>>, Vec<u8>), CoreError> {
            match item {
                SkillDraftItem::Existing { source_index, edit } => {
                    let entry = base_skills.get(*source_index).ok_or_else(|| {
                        CoreError::InvalidEdit(format!(
                            "skill source index {source_index} out of range"
                        ))
                    })?;
                    let li_span = entry
                        .html_li_span
                        .ok_or(CoreError::SectionReadOnly(SectionName::Skills))?;
                    let li_bytes = li_span.slice(raw)?;
                    let Some(edit) = edit else {
                        return Ok((None, li_bytes.to_vec()));
                    };
                    let (obj_patched, li_patched) = match edit {
                        ExistingSkillEdit::EditOriginal {
                            name,
                            description,
                            repaired_id,
                        } => {
                            let obj_bytes = entry.json_object_span.slice(raw)?;
                            let mut field_reps = vec![
                                ("name", encode_script_safe_json_string(name)),
                                ("description", encode_script_safe_json_string(description)),
                            ];
                            if let Some(rep_id) = repaired_id {
                                field_reps.push(("id", encode_script_safe_json_string(rep_id)));
                            }
                            let obj_patched = patch_json_object_fields(obj_bytes, &field_reps)?;
                            let li_patched = build_patched_skill_li(
                                li_bytes,
                                repaired_id.as_deref(),
                                name,
                                repaired_id.as_ref().map(|_| ""),
                                description,
                            )?;
                            (obj_patched, li_patched)
                        }
                        ExistingSkillEdit::EditEmptySlot {
                            name,
                            description,
                            assigned_id,
                            preserve_li_attrs,
                        } => {
                            let obj_patched =
                                encode_original_skill_json(assigned_id, name, description);
                            let li_patched = if !*preserve_li_attrs || is_attr_free_li(li_bytes) {
                                build_new_skill_li(assigned_id, name, "", description)
                            } else {
                                build_patched_skill_li(
                                    li_bytes,
                                    Some(assigned_id),
                                    name,
                                    Some(""),
                                    description,
                                )?
                            };
                            (obj_patched, li_patched)
                        }
                        ExistingSkillEdit::ApplyDefault { record } => {
                            let obj_patched = encode_skill_json(
                                &record.id,
                                &record.name,
                                &record.description,
                                &record.skill_type,
                                &record.key,
                            );
                            let li_patched = if is_attr_free_li(li_bytes) {
                                build_new_skill_li(
                                    &record.id,
                                    &record.name,
                                    &record.skill_type,
                                    &record.description,
                                )
                            } else {
                                build_patched_skill_li(
                                    li_bytes,
                                    Some(&record.id),
                                    &record.name,
                                    Some(&record.skill_type),
                                    &record.description,
                                )?
                            };
                            (obj_patched, li_patched)
                        }
                        ExistingSkillEdit::ReplaceDefaultWithOriginal {
                            new_id,
                            name,
                            description,
                        } => {
                            let obj_patched = encode_original_skill_json(new_id, name, description);
                            let li_patched = if is_attr_free_li(li_bytes) {
                                build_new_skill_li(new_id, name, "", description)
                            } else {
                                build_patched_skill_li(
                                    li_bytes,
                                    Some(new_id),
                                    name,
                                    Some(""),
                                    description,
                                )?
                            };
                            (obj_patched, li_patched)
                        }
                        ExistingSkillEdit::MiddleDeleteToEmpty => (
                            encode_skill_json("", "", "", "", EMPTY_SKILL_KEY),
                            b"<li>&nbsp;</li>".to_vec(),
                        ),
                    };
                    Ok((Some(obj_patched), li_patched))
                }
                SkillDraftItem::New(NewSkillValue::Original {
                    id,
                    name,
                    description,
                }) => Ok((
                    Some(encode_original_skill_json(id, name, description)),
                    build_new_skill_li(id, name, "", description),
                )),
                SkillDraftItem::New(NewSkillValue::Default { record }) => Ok((
                    Some(encode_skill_json(
                        &record.id,
                        &record.name,
                        &record.description,
                        &record.skill_type,
                        &record.key,
                    )),
                    build_new_skill_li(
                        &record.id,
                        &record.name,
                        &record.skill_type,
                        &record.description,
                    ),
                )),
                SkillDraftItem::New(NewSkillValue::MiddleDeletedEmpty) => Ok((
                    Some(encode_skill_json("", "", "", "", EMPTY_SKILL_KEY)),
                    b"<li>&nbsp;</li>".to_vec(),
                )),
            }
        };

        if is_identity_len {
            for (pos, item) in items.iter().enumerate() {
                let (Some(new_obj), new_li) = render_item(item)? else {
                    continue;
                };
                plan.push(base_skills[pos].json_object_span, new_obj);
                let li_span = base_skills[pos]
                    .html_li_span
                    .ok_or(CoreError::SectionReadOnly(SectionName::Skills))?;
                if new_li != li_span.slice(raw)? {
                    plan.push(li_span, new_li);
                    patch_count += 2;
                } else {
                    patch_count += 1;
                }
            }
        } else {
            let arr_span = sheet
                .skills_array_span
                .ok_or(CoreError::SectionReadOnly(SectionName::Skills))?;
            let total_slots = base_skills.len() + sheet.vacant_skill_li_spans.len();
            if items.len() > total_slots {
                return Err(CoreError::InvalidEdit(format!(
                    "skill item count {} exceeds available slots ({total_slots})",
                    items.len()
                )));
            }
            let obj_spans: Vec<ByteSpan> = base_skills.iter().map(|e| e.json_object_span).collect();
            let mut order: Vec<isize> = Vec::with_capacity(items.len());
            let mut overrides: BTreeMap<isize, Vec<u8>> = BTreeMap::new();
            let mut desired_lis: Vec<Vec<u8>> = Vec::with_capacity(items.len());

            for (pos, item) in items.iter().enumerate() {
                let (maybe_obj, li_bytes) = render_item(item)?;
                if let Some(obj_bytes) = maybe_obj {
                    let token = -((pos as isize) + 1);
                    order.push(token);
                    overrides.insert(token, obj_bytes);
                } else if let Some(src_idx) = item.source_index() {
                    order.push(src_idx as isize);
                }
                desired_lis.push(li_bytes);
            }
            let rebuilt = rebuild_object_array(raw, arr_span, &obj_spans, &order, &overrides)?;
            plan.push(arr_span, rebuilt);
            patch_count += 1;

            for pos in 0..total_slots {
                let dst_li_span = if pos < base_skills.len() {
                    base_skills[pos]
                        .html_li_span
                        .ok_or(CoreError::SectionReadOnly(SectionName::Skills))?
                } else {
                    sheet.vacant_skill_li_spans[pos - base_skills.len()]
                };
                let desired = if pos < desired_lis.len() {
                    desired_lis[pos].as_slice()
                } else if pos < base_skills.len() {
                    // Previously populated baseline slot freed by tail deletion -> canonical vacant slot.
                    b"<li>&nbsp;</li>".as_slice()
                } else {
                    // AUD-111: Untouched baseline vacant slot -> preserve exact original bytes!
                    continue;
                };
                if desired != dst_li_span.slice(raw)? {
                    plan.push(dst_li_span, desired.to_vec());
                    patch_count += 1;
                }
            }
        }
    }

    // 5. Personalities local patches (independent of skills per ADR 0016!)
    if let Some(target_slots) = &draft.personality_slots {
        if !sheet.is_section_editable(SectionName::Personalities) {
            return Err(CoreError::SectionReadOnly(SectionName::Personalities));
        }
        let raw = sheet.raw_bytes();
        let arr_span = sheet
            .personalities_array_span
            .ok_or(CoreError::SectionReadOnly(SectionName::Personalities))?;
        let base_entries = sheet.personalities();
        let obj_spans: Vec<ByteSpan> = base_entries.iter().map(|e| e.json_object_span).collect();

        if target_slots.len() == base_entries.len() {
            for (idx, kw) in target_slots.iter().enumerate() {
                if base_entries[idx].keyword != *kw {
                    plan.push(
                        base_entries[idx].json_object_span,
                        encode_personality_json(kw),
                    );
                    plan.push(
                        sheet.personality_li_content_spans[idx],
                        encode_html_text(&kw.name),
                    );
                    patch_count += 2;
                }
            }
        } else {
            let mut order: Vec<isize> = Vec::with_capacity(target_slots.len());
            let mut overrides: BTreeMap<isize, Vec<u8>> = BTreeMap::new();
            for (idx, kw) in target_slots.iter().enumerate() {
                if idx < base_entries.len() && base_entries[idx].keyword == *kw {
                    order.push(idx as isize);
                } else {
                    let token = -((idx as isize) + 1);
                    order.push(token);
                    overrides.insert(token, encode_personality_json(kw));
                }
            }
            let rebuilt = rebuild_object_array(raw, arr_span, &obj_spans, &order, &overrides)?;
            plan.push(arr_span, rebuilt);
            patch_count += 1;

            for idx in 0..6 {
                let li_span = sheet.personality_li_content_spans[idx];
                let desired = if idx < target_slots.len() {
                    encode_html_text(&target_slots[idx].name)
                } else {
                    b"&nbsp;".to_vec()
                };
                if desired != li_span.slice(raw)? {
                    plan.push(li_span, desired);
                    patch_count += 1;
                }
            }
        }
    }

    // 6. Memories local patches (0..6 HTML display boundary + 6+ JSON-only)
    if let Some(items) = &draft.memory_items {
        if !sheet.is_section_editable(SectionName::Memories) {
            return Err(CoreError::SectionReadOnly(SectionName::Memories));
        }
        let raw = sheet.raw_bytes();
        let base_entries = sheet.memories();
        let arr_span = sheet
            .memories_array_span
            .ok_or(CoreError::SectionReadOnly(SectionName::Memories))?;

        let pure_in_place = items.len() == base_entries.len()
            && items.iter().enumerate().all(|(pos, item)| {
                matches!(item, MemoryDraftItem::Existing { source_index, .. } if *source_index == pos)
            });

        if pure_in_place {
            for (pos, item) in items.iter().enumerate() {
                if let MemoryDraftItem::Existing {
                    field_edits,
                    tags_edit,
                    ..
                } = item
                    && (!field_edits.is_empty() || tags_edit.is_some())
                {
                    let entry = &base_entries[pos];
                    let obj_patched = patch_memory_json_object(
                        entry.json_object_span.slice(raw)?,
                        field_edits,
                        tags_edit.as_deref(),
                    )?;
                    plan.push(entry.json_object_span, obj_patched);
                    patch_count += 1;

                    if pos < 6 {
                        let li_span = sheet.memory_li_spans[pos];
                        let li_patched = build_patched_memory_li(
                            li_span.slice(raw)?,
                            field_edits,
                            tags_edit.as_deref(),
                            entry.tag_encoding.unwrap_or(MemoryTagEncoding::Json),
                        )?;
                        plan.push(li_span, li_patched);
                        patch_count += 1;
                    }
                }
            }
        } else {
            let obj_spans: Vec<ByteSpan> =
                base_entries.iter().map(|e| e.json_object_span).collect();
            let mut order: Vec<isize> = Vec::with_capacity(items.len());
            let mut overrides: BTreeMap<isize, Vec<u8>> = BTreeMap::new();

            for (pos, item) in items.iter().enumerate() {
                match item {
                    MemoryDraftItem::Existing {
                        source_index,
                        field_edits,
                        tags_edit,
                        ..
                    } => {
                        let token = *source_index as isize;
                        order.push(token);
                        if !field_edits.is_empty() || tags_edit.is_some() {
                            let obj_patched = patch_memory_json_object(
                                base_entries[*source_index].json_object_span.slice(raw)?,
                                field_edits,
                                tags_edit.as_deref(),
                            )?;
                            overrides.insert(token, obj_patched);
                        }
                    }
                    MemoryDraftItem::PreservedRaw {
                        raw_object_json, ..
                    } => {
                        let token = -((pos as isize) + 1);
                        order.push(token);
                        overrides.insert(token, raw_object_json.clone());
                    }
                    MemoryDraftItem::New(rec) => {
                        let token = -((pos as isize) + 1);
                        order.push(token);
                        overrides.insert(token, encode_memory_json(rec));
                    }
                }
            }

            let rebuilt = rebuild_object_array(raw, arr_span, &obj_spans, &order, &overrides)?;
            plan.push(arr_span, rebuilt);
            patch_count += 1;

            for pos in 0..6 {
                let dst_li_span = sheet.memory_li_spans[pos];
                let desired = if let Some(item) = items.get(pos) {
                    match item {
                        MemoryDraftItem::Existing {
                            source_index,
                            field_edits,
                            tags_edit,
                            html_preservation,
                        } => {
                            let entry = &base_entries[*source_index];
                            if let Some(src_li_span) = entry.html_li_span {
                                let src_li = src_li_span.slice(raw)?;
                                if field_edits.is_empty() && tags_edit.is_none() {
                                    src_li.to_vec()
                                } else {
                                    build_patched_memory_li(
                                        src_li,
                                        field_edits,
                                        tags_edit.as_deref(),
                                        entry.tag_encoding.unwrap_or(MemoryTagEncoding::Json),
                                    )?
                                }
                            } else {
                                let resolved = item.resolve_record(sheet);
                                build_preserved_memory_li(&resolved, html_preservation.as_ref())
                            }
                        }
                        MemoryDraftItem::PreservedRaw {
                            record,
                            html_preservation,
                            ..
                        } => build_preserved_memory_li(record, html_preservation.as_ref()),
                        MemoryDraftItem::New(rec) => build_preserved_memory_li(rec, None),
                    }
                } else {
                    b"<li>&nbsp;</li>".to_vec()
                };
                if desired != dst_li_span.slice(raw)? {
                    plan.push(dst_li_span, desired);
                    patch_count += 1;
                }
            }
        }
    }

    // 7. Main Icon WebP replacement (R3-S3 / T-SURVEY-08)
    if let Some(new_uri) = &draft.icon_webp_edit {
        if !sheet.is_section_editable(SectionName::Icon) {
            return Err(CoreError::SectionReadOnly(SectionName::Icon));
        }
        let spans = sheet
            .icon_spans
            .as_ref()
            .ok_or(CoreError::SectionReadOnly(SectionName::Icon))?;
        plan.push(
            spans.mime_value_span,
            encode_script_safe_json_string("image/webp"),
        );
        plan.push(
            spans.data_uri_value_span,
            encode_script_safe_json_string(new_uri),
        );
        let raw_img = spans.img_start_tag_span.slice(sheet.raw_bytes())?;
        let patched_img = replace_double_quoted_attr(raw_img, "src", &encode_html_attr(new_uri))?;
        plan.push(spans.img_start_tag_span, patched_img);
        patch_count += 3;
    }

    // 8 & 9. Optional JSON-only members: nameReading, voiceId & subIcons
    let mut tail_insertions: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut member_removals: Vec<ByteSpan> = Vec::new();
    if let Some(new_reading) = draft.edited_name_reading() {
        if !sheet.is_name_reading_editable() {
            return Err(CoreError::InvalidEdit(
                "nameReading is read-only".to_owned(),
            ));
        }
        let encoded = encode_script_safe_json_string(new_reading);
        if let Some(val_span) = sheet.name_reading_value_span {
            plan.push(val_span, encoded);
            patch_count += 1;
        } else {
            tail_insertions.push(("nameReading", encoded));
        }
    }
    if let Some(voice_edit) = &draft.voice_edit {
        if !sheet.is_section_editable(SectionName::VoiceId) {
            return Err(CoreError::SectionReadOnly(SectionName::VoiceId));
        }
        match voice_edit {
            VoiceEdit::Set(new_id) => {
                let encoded = encode_script_safe_json_string(new_id);
                if let Some(val_span) = sheet.voice_value_span {
                    plan.push(val_span, encoded);
                    patch_count += 1;
                } else {
                    tail_insertions.push(("voiceId", encoded));
                }
            }
            VoiceEdit::RestoreEmpty(kind) => {
                let encoded = match kind {
                    VoiceEmptyKind::Null => b"null".to_vec(),
                    VoiceEmptyKind::EmptyString => b"\"\"".to_vec(),
                };
                if let Some(val_span) = sheet.voice_value_span {
                    plan.push(val_span, encoded);
                    patch_count += 1;
                } else {
                    tail_insertions.push(("voiceId", encoded));
                }
            }
            VoiceEdit::Clear => {
                if let Some(mem_span) = sheet.voice_member_span {
                    member_removals.push(mem_span);
                }
            }
        }
    }
    if let Some(sub_edit) = &draft.sub_icons_edit {
        if !sheet.is_section_editable(SectionName::SubIcons) {
            return Err(CoreError::SectionReadOnly(SectionName::SubIcons));
        }
        match sub_edit {
            SubIconsEdit::RemoveKey => {
                if let Some(mem_span) = sheet.sub_icons_member_span {
                    member_removals.push(mem_span);
                }
            }
            SubIconsEdit::EmptyArray => {
                if let Some(val_span) = sheet.sub_icons_value_span {
                    plan.push(val_span, b"[]".to_vec());
                    patch_count += 1;
                } else {
                    tail_insertions.push(("subIcons", b"[]".to_vec()));
                }
            }
            SubIconsEdit::Items(items) => {
                if items.is_empty() {
                    if let Some(mem_span) = sheet.sub_icons_member_span {
                        member_removals.push(mem_span);
                    }
                } else if let Some(val_span) = sheet.sub_icons_value_span {
                    let raw = sheet.raw_bytes();
                    let mut order: Vec<isize> = Vec::with_capacity(items.len());
                    let mut overrides: BTreeMap<isize, Vec<u8>> = BTreeMap::new();
                    for (pos, item) in items.iter().enumerate() {
                        match item {
                            SubIconDraftItem::Existing {
                                source_index,
                                label_edit,
                            } => {
                                let token = *source_index as isize;
                                order.push(token);
                                if let Some(new_label) = label_edit {
                                    let obj_bytes =
                                        sheet.sub_icon_object_spans[*source_index].slice(raw)?;
                                    overrides.insert(
                                        token,
                                        patch_sub_icon_label_in_object(obj_bytes, new_label)?,
                                    );
                                }
                            }
                            SubIconDraftItem::PreservedRaw {
                                raw_object_json, ..
                            } => {
                                let token = -((pos as isize) + 1);
                                order.push(token);
                                overrides.insert(token, raw_object_json.clone());
                            }
                            SubIconDraftItem::New(info) => {
                                let token = -((pos as isize) + 1);
                                order.push(token);
                                overrides.insert(token, encode_single_sub_icon_json(info));
                            }
                        }
                    }
                    let rebuilt = rebuild_object_array(
                        raw,
                        val_span,
                        &sheet.sub_icon_object_spans,
                        &order,
                        &overrides,
                    )?;
                    plan.push(val_span, rebuilt);
                    patch_count += 1;
                } else {
                    let mut array_bytes = Vec::new();
                    array_bytes.push(b'[');
                    for (idx, it) in items.iter().enumerate() {
                        if idx > 0 {
                            array_bytes.extend_from_slice(b", ");
                        }
                        match it {
                            SubIconDraftItem::PreservedRaw {
                                raw_object_json, ..
                            } => {
                                array_bytes.extend_from_slice(raw_object_json);
                            }
                            SubIconDraftItem::New(info) => {
                                array_bytes.extend_from_slice(&encode_single_sub_icon_json(info));
                            }
                            SubIconDraftItem::Existing {
                                source_index,
                                label_edit,
                            } => {
                                if let Some(obj_bytes) =
                                    sheet.sub_icon_raw_object_json(*source_index)
                                {
                                    if let Some(lbl) = label_edit {
                                        array_bytes.extend_from_slice(
                                            &patch_sub_icon_label_in_object(obj_bytes, lbl)?,
                                        );
                                    } else {
                                        array_bytes.extend_from_slice(obj_bytes);
                                    }
                                } else {
                                    let mut info = sheet.sub_icons()[*source_index].clone();
                                    if let Some(lbl) = label_edit {
                                        info.label = lbl.clone();
                                    }
                                    array_bytes
                                        .extend_from_slice(&encode_single_sub_icon_json(&info));
                                }
                            }
                        }
                    }
                    array_bytes.push(b']');
                    tail_insertions.push(("subIcons", array_bytes));
                }
            }
        }
    }
    if !member_removals.is_empty() {
        for rem in
            json_member_removal_spans(sheet.raw_bytes(), sheet.data_object_span, &member_removals)?
        {
            plan.push(rem, Vec::new());
            patch_count += 1;
        }
    }
    if !tail_insertions.is_empty() {
        let mut combined_span = None;
        let mut combined_bytes = Vec::new();
        for (key, val_json) in tail_insertions {
            let (span, chunk) = json_member_insertion_patch(
                sheet.raw_bytes(),
                sheet.data_object_span,
                key,
                &val_json,
            )?;
            combined_span = Some(span);
            combined_bytes.extend_from_slice(&chunk);
        }
        if let Some(span) = combined_span {
            plan.push(span, combined_bytes);
            patch_count += 1;
        }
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
            if ((sec_name == SectionName::VoiceId && draft.voice_edit.is_none())
                || (sec_name == SectionName::SubIcons && draft.sub_icons_edit.is_none()))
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

    // Confirm edited values reloaded accurately.
    if let Some(expected_name) = draft.edited_name()
        && reloaded.name_value() != Some(expected_name)
    {
        return Err(CoreError::PostRenderValidation(
            "reloaded name did not match drafted value".to_owned(),
        ));
    }
    if let Some(expected_reading) = draft.edited_name_reading() {
        if reloaded.name_reading_value() != Some(expected_reading) {
            return Err(CoreError::PostRenderValidation(
                "reloaded nameReading did not match drafted value".to_owned(),
            ));
        }
    } else if reloaded.name_reading_state() != sheet.name_reading_state() {
        return Err(CoreError::PostRenderValidation(
            "unedited nameReading state changed during rendering".to_owned(),
        ));
    }
    for (&field, expected) in draft.edited_profile_fields() {
        let actual = reloaded.profile_value(field);
        if actual != Some(expected.as_str()) {
            return Err(CoreError::PostRenderValidation(format!(
                "reloaded profile field {} did not match drafted value",
                field.json_key()
            )));
        }
    }
    for (&field, &expected_rank) in draft.edited_status_fields() {
        if reloaded.status_rank(field) != Some(expected_rank) {
            return Err(CoreError::PostRenderValidation(format!(
                "reloaded status field {} did not match drafted rank",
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
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<(SectionDiagnostic, Option<NameSlot>), CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "name");
    let name_elem = find_unique_element_by_id(raw_html, "name-value", None).ok();
    let html_bytes = name_elem
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let name_member = data_obj.get("name");
    let json_val = name_member.and_then(|m| m.value.as_str());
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
        return Ok((
            make_whole_ro_section(
                SectionName::Name,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (None, None),
                Some(pos_ok),
            ),
            None,
        ));
    }

    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            None,
        ));
    }

    let Some(val) = json_val else {
        return Ok((
            SectionDiagnostic {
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
            },
            None,
        ));
    };

    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            None,
        ));
    }

    let abs_json_span = name_member
        .expect("name_member present when json_val is Some")
        .value
        .span
        .offset_by(script_content_offset, raw_html.len())?;
    let slot = name_elem.map(|e| NameSlot {
        json_value_span: abs_json_span,
        html_content_span: e.content,
        value: val.to_owned(),
    });

    Ok((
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
        },
        slot,
    ))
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

type StatusDiagOutput = (
    SectionDiagnostic,
    BTreeMap<StatusField, StatusFieldSlot>,
    Option<String>,
);

fn diagnose_status(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<StatusDiagOutput, CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "status");
    let abilities_ul = find_unique_element_by_id(raw_html, "abilities-value", Some("ul")).ok();
    let html_bytes = abilities_ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let dup = section_has_dup_key(data_obj, "status");
    let status_obj = data_obj.get("status").and_then(|m| m.value.as_object());
    let charm = status_obj
        .and_then(|sobj| sobj.get("charm"))
        .and_then(|m| m.value.as_str())
        .map(str::to_owned);
    let json_valid = status_obj.is_some_and(|sobj| {
        charm.is_some()
            && StatusField::ALL.iter().all(|&f| {
                sobj.get(f.json_key())
                    .and_then(|m| m.value.as_str())
                    .and_then(StatusRank::parse)
                    .is_some()
            })
    });

    let mut slots = BTreeMap::new();
    let mut pos_ok = false;
    let mut reason = String::new();
    if json_valid && let (Some(sobj), Some(ul)) = (status_obj, abilities_ul.as_ref()) {
        match find_direct_lis(raw_html, ul) {
            Ok(rows) if rows.len() == StatusField::ALL.len() => {
                pos_ok = true;
                for (idx, &field) in StatusField::ALL.iter().enumerate() {
                    let member = sobj.get(field.json_key()).expect("validated above");
                    let rank = member
                        .value
                        .as_str()
                        .and_then(StatusRank::parse)
                        .expect("validated above");
                    let expected_active = rank.active_count();
                    let row = &rows[idx];
                    let label_ok = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "span",
                        &[
                            ("class", "ability-label"),
                            ("data-i18n-key", field.i18n_key()),
                        ],
                    )
                    .ok()
                    .and_then(|s| s.content.slice(raw_html).ok())
                    .and_then(decode_plain_html_text)
                    .is_some();
                    let rank_span = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "span",
                        &[("class", "parameter-rank")],
                    )
                    .ok();
                    let rank_ok = rank_span
                        .as_ref()
                        .and_then(|s| s.content.slice(raw_html).ok())
                        .and_then(decode_plain_html_text)
                        .as_deref()
                        == Some(rank.as_str());
                    let gauge_lis = find_unique_descendant_by_attrs(
                        raw_html,
                        row,
                        "ul",
                        &[("class", "parameter-block")],
                    )
                    .ok()
                    .and_then(|g| find_direct_lis(raw_html, &g).ok());
                    let gauge_ok = gauge_lis.as_ref().is_some_and(|glis| {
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
                        reason = format!("status mismatch for {}", field.json_key());
                        break;
                    }
                    let abs_json_span = member
                        .value
                        .span
                        .offset_by(script_content_offset, raw_html.len())?;
                    let glis = gauge_lis.expect("validated");
                    let gauge_li_spans = [
                        glis[0].full,
                        glis[1].full,
                        glis[2].full,
                        glis[3].full,
                        glis[4].full,
                        glis[5].full,
                    ];
                    slots.insert(
                        field,
                        StatusFieldSlot {
                            json_value_span: abs_json_span,
                            rank_content_span: rank_span.expect("validated").content,
                            gauge_li_spans,
                            rank,
                        },
                    );
                }
            }
            Ok(rows) => {
                reason = format!(
                    "status count mismatch: expected {}, found {}",
                    StatusField::ALL.len(),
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

    if !pos_ok {
        slots.clear();
    }

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Status,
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
            charm,
        ));
    }
    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            BTreeMap::new(),
            charm,
        ));
    }
    if !json_valid {
        return Ok((
            SectionDiagnostic {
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
            },
            BTreeMap::new(),
            charm,
        ));
    }
    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            BTreeMap::new(),
            charm,
        ));
    }
    Ok((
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
        },
        slots,
        charm,
    ))
}

type IconDiagOutput = (SectionDiagnostic, Option<IconInfo>, Option<IconSpans>);

fn diagnose_icon(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<IconDiagOutput, CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "icon");
    let img = find_unique_start_tag_by_id(raw_html, "icon-value", "img").ok();
    let html_bytes = img
        .as_ref()
        .and_then(|s| s.span.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();

    let dup = section_has_dup_key(data_obj, "icon");
    let icon_obj = data_obj.get("icon").and_then(|m| m.value.as_object());
    let mime_member = icon_obj.and_then(|o| o.get("mime"));
    let data_uri_member = icon_obj.and_then(|o| o.get("dataUri"));
    let mime = mime_member.and_then(|m| m.value.as_str());
    let data_uri = data_uri_member.and_then(|m| m.value.as_str());
    let json_valid = mime.is_some() && data_uri.is_some();
    let info = match (mime, data_uri) {
        (Some(m), Some(u)) => Some(IconInfo {
            mime: m.to_owned(),
            data_uri: u.to_owned(),
        }),
        _ => None,
    };

    let pos_ok = match (data_uri, img.as_ref()) {
        (Some(uri), Some(tag)) => tag.attrs.get("src").map(String::as_str) == Some(uri),
        _ => false,
    };

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Icon,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (None, None),
                Some(pos_ok),
            ),
            info,
            None,
        ));
    }
    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            info,
            None,
        ));
    }
    if !json_valid {
        return Ok((
            SectionDiagnostic {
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
            },
            info,
            None,
        ));
    }
    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            info,
            None,
        ));
    }
    let spans = match (mime_member, data_uri_member, img) {
        (Some(mm), Some(dm), Some(tag)) => Some(IconSpans {
            mime_value_span: mm
                .value
                .span
                .offset_by(script_content_offset, raw_html.len())?,
            data_uri_value_span: dm
                .value
                .span
                .offset_by(script_content_offset, raw_html.len())?,
            img_start_tag_span: tag.span,
        }),
        _ => None,
    };
    Ok((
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
        },
        info,
        spans,
    ))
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

type SkillsDiagOutput = (
    SectionDiagnostic,
    Vec<SkillEntry>,
    Option<ByteSpan>,
    Vec<ByteSpan>,
);

#[allow(clippy::too_many_arguments)]
fn diagnose_skills(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    skills_arr: &[JsonNode],
    skills_ul: &ElementSpan,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<SkillsDiagOutput, CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "skills");
    let html_bytes = skills_ul
        .full
        .slice(raw_html)
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "skills");

    let skills_array_span = data_obj
        .get("skills")
        .map(|m| {
            m.value
                .span
                .offset_by(script_content_offset, raw_html.len())
        })
        .transpose()?;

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

    let counts_ok = lis_ok && html_count >= json_count && trailing_vacant;
    let mut pos_ok = counts_ok;
    let mut reason = if !pos_ok {
        format!(
            "skill count mismatch: JSON has {json_count}, HTML has {html_count} direct li elements"
        )
    } else {
        String::new()
    };

    let dup_ids = duplicate_skill_ids(skills_arr.iter().map(|n| {
        n.as_object()
            .and_then(|o| o.get("id"))
            .and_then(|m| m.value.as_str())
    }));

    let mut entries = Vec::with_capacity(skills_arr.len());
    for (idx, skill_node) in skills_arr.iter().enumerate() {
        let Some(sobj) = skill_node.as_object() else {
            pos_ok = false;
            reason = "skill entry is not an object".to_owned();
            continue;
        };
        let id_node = sobj.get("id").map(|m| &m.value);
        let name_node = sobj.get("name").map(|m| &m.value);
        let desc_node = sobj.get("description").map(|m| &m.value);
        let type_node = sobj.get("type").map(|m| &m.value);
        let key_node = sobj.get("key").map(|m| &m.value);

        let id_str = id_node.and_then(|n| n.as_str());
        let name_str = name_node.and_then(|n| n.as_str());
        let desc_str = desc_node.and_then(|n| n.as_str());
        let type_str = type_node.and_then(|n| n.as_str());
        let key_str = key_node.and_then(|n| n.as_str());

        let is_null_or_str = |n: Option<&JsonNode>| {
            n.is_none_or(|v| matches!(v.kind, JsonKind::Null | JsonKind::String { .. }))
        };

        let (entry_pos_ok, html_li_span) = if counts_ok && idx < lis.len() {
            let li = &lis[idx];
            let json_name = name_str.unwrap_or("");
            let json_desc = desc_str.unwrap_or("");
            let html_text = li
                .content
                .slice(raw_html)
                .ok()
                .and_then(decode_plain_html_text);
            let html_title = li.attrs.get("data-skill-name").map(String::as_str);
            let html_desc = li.attrs.get("data-skill-description").map(String::as_str);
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
            (matched, Some(li.full))
        } else {
            (false, None)
        };

        if !entry_pos_ok {
            pos_ok = false;
            if reason.is_empty() {
                reason = "JSON and HTML skill entries do not safely match by position".to_owned();
            }
        }

        let id_is_dup = id_str.is_some_and(|s| dup_ids.contains_key(s));
        let classification = classify_skill(
            id_str,
            id_str.is_some(),
            name_str,
            is_null_or_str(name_node),
            desc_str,
            is_null_or_str(desc_node),
            type_str,
            is_null_or_str(type_node),
            key_str,
            is_null_or_str(key_node),
            entry_pos_ok,
            id_is_dup,
        );

        let abs_obj_span = skill_node
            .span
            .offset_by(script_content_offset, raw_html.len())?;
        entries.push(SkillEntry {
            index: idx,
            id: id_str.map(str::to_owned),
            name: name_str.map(str::to_owned),
            description: desc_str.map(str::to_owned),
            skill_type: type_str.map(str::to_owned),
            key: key_str.map(str::to_owned),
            has_key_field: key_node.is_some(),
            classification,
            json_object_span: abs_obj_span,
            html_li_span,
        });
    }

    let vacant_li_spans = if counts_ok {
        lis[json_count..].iter().map(|li| li.full).collect()
    } else {
        Vec::new()
    };

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Skills,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (Some(json_count), Some(html_count)),
                Some(pos_ok),
            ),
            entries,
            skills_array_span,
            vacant_li_spans,
        ));
    }
    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            skills_array_span,
            vacant_li_spans,
        ));
    }
    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            skills_array_span,
            vacant_li_spans,
        ));
    }
    Ok((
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
        },
        entries,
        skills_array_span,
        vacant_li_spans,
    ))
}

type PersonalitiesDiagOutput = (
    SectionDiagnostic,
    Vec<PersonalityEntry>,
    Option<ByteSpan>,
    Vec<ByteSpan>,
);

fn diagnose_personalities(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<PersonalitiesDiagOutput, CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "personalities");
    let ul = find_unique_element_by_id(raw_html, "personality-value", Some("ul")).ok();
    let html_bytes = ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "personalities");

    let array_span = data_obj
        .get("personalities")
        .map(|m| {
            m.value
                .span
                .offset_by(script_content_offset, raw_html.len())
        })
        .transpose()?;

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
    let li_content_spans: Vec<ByteSpan> = lis.iter().map(|li| li.content).collect();

    let mut entries = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut pos_ok = arr.is_some() && html_count == 6 && json_count <= 6;
    if pos_ok && let Some(items) = arr {
        for (idx, li) in lis.iter().enumerate() {
            if idx < items.len() {
                let Some(obj) = items[idx].as_object() else {
                    pos_ok = false;
                    break;
                };
                let id_val = obj
                    .get("id")
                    .filter(|m| matches!(m.value.kind, JsonKind::Number))
                    .and_then(|m| m.value.span.slice(json_bytes).ok())
                    .and_then(|s| std::str::from_utf8(s).ok())
                    .and_then(|s| s.parse::<i64>().ok());
                let name = obj.get("name").and_then(|m| m.value.as_str());
                let kw_type = obj.get("type").and_then(|m| m.value.as_str());
                let karma = obj.get("karma").and_then(|m| m.value.as_str());
                let displayed = li
                    .content
                    .slice(raw_html)
                    .ok()
                    .and_then(decode_plain_html_text);
                match (id_val, name, kw_type, karma) {
                    (Some(id), Some(n), Some(t), Some(k))
                        if displayed.as_deref() == Some(n) && seen_ids.insert(id) =>
                    {
                        let abs_obj = items[idx]
                            .span
                            .offset_by(script_content_offset, raw_html.len())?;
                        entries.push(PersonalityEntry {
                            index: idx,
                            keyword: PersonalityKeywordRecord {
                                id,
                                name: n.to_owned(),
                                keyword_type: t.to_owned(),
                                karma: k.to_owned(),
                            },
                            json_object_span: abs_obj,
                            html_li_content_span: li.content,
                        });
                    }
                    _ => {
                        pos_ok = false;
                        break;
                    }
                }
            } else if !is_vacant_li(raw_html, li) {
                pos_ok = false;
                break;
            }
        }
    }

    if !pos_ok {
        entries.clear();
    }

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Personalities,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (Some(json_count), Some(html_count)),
                Some(pos_ok),
            ),
            entries,
            array_span,
            li_content_spans,
        ));
    }
    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            array_span,
            li_content_spans,
        ));
    }
    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            array_span,
            li_content_spans,
        ));
    }
    Ok((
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
        },
        entries,
        array_span,
        li_content_spans,
    ))
}

fn parse_memory_record(obj: &JsonObject) -> Option<MemoryRecord> {
    let is_placeholder = match obj.get("isPlaceholder").map(|m| &m.value.kind) {
        Some(JsonKind::Bool(b)) => *b,
        _ => return None,
    };
    let id = obj.get("id").and_then(|m| m.value.as_str())?;
    let title = obj.get("title").and_then(|m| m.value.as_str())?;
    let summary = obj.get("summary").and_then(|m| m.value.as_str())?;
    let location = obj.get("location").and_then(|m| m.value.as_str())?;
    let intent = obj.get("intent").and_then(|m| m.value.as_str())?;
    let outcome = obj.get("outcome").and_then(|m| m.value.as_str())?;
    let tags_arr = obj.get("tags").and_then(|m| m.value.as_array())?;
    let mut tags = Vec::with_capacity(tags_arr.len());
    for t in tags_arr {
        tags.push(t.as_str()?.to_owned());
    }
    if is_placeholder {
        // Placeholder must have empty fields and empty tags
        if !id.is_empty()
            || !title.is_empty()
            || !summary.is_empty()
            || !location.is_empty()
            || !intent.is_empty()
            || !outcome.is_empty()
            || !tags.is_empty()
        {
            return None;
        }
    } else if id.is_empty() {
        return None;
    }
    Some(MemoryRecord {
        id: id.to_owned(),
        title: title.to_owned(),
        summary: summary.to_owned(),
        location: location.to_owned(),
        intent: intent.to_owned(),
        outcome: outcome.to_owned(),
        tags,
        is_placeholder,
    })
}

fn match_memory_tags_attr(attr_val: &str, tags: &[String]) -> Option<MemoryTagEncoding> {
    let json_encoded = encode_compact_json_string_array_for_attr(tags);
    if attr_val == json_encoded {
        return Some(MemoryTagEncoding::Json);
    }
    // Pipe-encoded form (ADR 0012): `"|".join(tags)` exact match
    if attr_val == tags.join("|") {
        return Some(MemoryTagEncoding::Pipe);
    }
    None
}

type MemoriesDiagOutput = (
    SectionDiagnostic,
    Vec<MemoryEntry>,
    Option<ByteSpan>,
    Vec<ByteSpan>,
);

fn diagnose_memories(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<MemoriesDiagOutput, CoreError> {
    let field_json = data_field_bytes(json_bytes, data_obj, "memories");
    let ul = find_unique_element_by_id(raw_html, "memories-value", Some("ul")).ok();
    let html_bytes = ul
        .as_ref()
        .and_then(|e| e.full.slice(raw_html).ok())
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let dup = section_has_dup_key(data_obj, "memories");

    let array_span = data_obj
        .get("memories")
        .map(|m| {
            m.value
                .span
                .offset_by(script_content_offset, raw_html.len())
        })
        .transpose()?;

    let arr = data_obj.get("memories").and_then(|m| m.value.as_array());
    let json_valid = arr.is_some_and(|a| a.iter().all(|item| item.as_object().is_some()));
    let json_count = arr.map(|a| a.len());
    let lis = ul
        .as_ref()
        .and_then(|u| find_direct_lis(raw_html, u).ok())
        .unwrap_or_default();
    let html_count = lis.len();
    let li_spans: Vec<ByteSpan> = lis.iter().map(|li| li.full).collect();

    let mut entries = Vec::new();
    let mut seen_normal_ids = HashSet::new();
    let mut pos_ok = json_valid && html_count == 6;

    if pos_ok && let Some(items) = arr {
        for (idx, item) in items.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                pos_ok = false;
                break;
            };
            let Some(record) = parse_memory_record(obj) else {
                pos_ok = false;
                break;
            };
            if !record.is_placeholder && !seen_normal_ids.insert(record.id.clone()) {
                pos_ok = false;
                break;
            }
            let (tag_encoding, html_li_span) = if idx < 6 {
                let li = &lis[idx];
                if record.is_placeholder {
                    if !is_vacant_li(raw_html, li) {
                        pos_ok = false;
                        break;
                    }
                    (None, Some(li.full))
                } else {
                    let displayed = li
                        .content
                        .slice(raw_html)
                        .ok()
                        .and_then(decode_plain_html_text);
                    let id_ok = li.attrs.get("data-memory-id").map(String::as_str)
                        == Some(record.id.as_str());
                    let title_ok = li.attrs.get("data-memory-title").map(String::as_str)
                        == Some(record.title.as_str())
                        && displayed.as_deref() == Some(record.title.as_str());
                    let summary_ok = li.attrs.get("data-memory-summary").map(String::as_str)
                        == Some(record.summary.as_str());
                    let loc_ok = li.attrs.get("data-memory-location").map(String::as_str)
                        == Some(record.location.as_str());
                    let intent_ok = li.attrs.get("data-memory-intent").map(String::as_str)
                        == Some(record.intent.as_str());
                    let outcome_ok = li.attrs.get("data-memory-outcome").map(String::as_str)
                        == Some(record.outcome.as_str());
                    let tag_enc = li
                        .attrs
                        .get("data-memory-tags")
                        .and_then(|v| match_memory_tags_attr(v, &record.tags));
                    if !(id_ok && title_ok && summary_ok && loc_ok && intent_ok && outcome_ok)
                        || tag_enc.is_none()
                    {
                        pos_ok = false;
                        break;
                    }
                    (tag_enc, Some(li.full))
                }
            } else {
                (None, None)
            };
            let abs_obj = item.span.offset_by(script_content_offset, raw_html.len())?;
            entries.push(MemoryEntry {
                index: idx,
                record,
                tag_encoding,
                json_object_span: abs_obj,
                html_li_span,
            });
        }
        // Remaining HTML slots beyond items.len() must be vacant
        if pos_ok && items.len() < 6 {
            for li in &lis[items.len()..] {
                if !is_vacant_li(raw_html, li) {
                    pos_ok = false;
                    break;
                }
            }
        }
    }

    if !pos_ok {
        entries.clear();
    }

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::Memories,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                field_json,
                html_bytes,
                (json_count, Some(html_count)),
                Some(pos_ok),
            ),
            entries,
            array_span,
            li_spans,
        ));
    }
    if dup {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            array_span,
            li_spans,
        ));
    }
    if !json_valid {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            array_span,
            li_spans,
        ));
    }
    if !pos_ok {
        return Ok((
            SectionDiagnostic {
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
            },
            entries,
            array_span,
            li_spans,
        ));
    }
    Ok((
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
        },
        entries,
        array_span,
        li_spans,
    ))
}

fn diagnose_voice_id(
    json_bytes: &[u8],
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> (SectionDiagnostic, VoiceState, Option<VoiceEmptyKind>) {
    let members = data_obj.all_members("voiceId");
    let member_bytes = join_member_bytes(json_bytes, &members);

    let (state, empty_kind) = match members.first() {
        None => (VoiceState::Absent, None),
        Some(m) => match &m.value.kind {
            JsonKind::Null => (VoiceState::Empty, Some(VoiceEmptyKind::Null)),
            JsonKind::String {
                value,
                has_lone_surrogate: false,
            } => {
                if value.is_empty() {
                    (VoiceState::Empty, Some(VoiceEmptyKind::EmptyString))
                } else {
                    (VoiceState::Set(value.clone()), None)
                }
            }
            _ => (VoiceState::Absent, None),
        },
    };

    if let Some(code) = whole_code {
        return (
            make_whole_ro_section(
                SectionName::VoiceId,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                member_bytes,
                Vec::new(),
                (None, None),
                None,
            ),
            state,
            empty_kind,
        );
    }

    let err_code = if members.len() > 1 {
        Some("duplicate-key")
    } else if let Some(m) = members.first() {
        match &m.value.kind {
            JsonKind::Null => None,
            JsonKind::String {
                has_lone_surrogate: false,
                ..
            } => None,
            _ => Some("invalid-voice"),
        }
    } else {
        None
    };

    (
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
        },
        if err_code.is_none() {
            state
        } else {
            VoiceState::Absent
        },
        if err_code.is_none() { empty_kind } else { None },
    )
}

fn is_canonical_memory_html_attr(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "data-memory-id"
            | "data-memory-title"
            | "data-memory-summary"
            | "data-memory-location"
            | "data-memory-intent"
            | "data-memory-outcome"
            | "data-memory-tags"
    )
}

fn inspect_memory_html_attrs(
    li_bytes: &[u8],
    tag_encoding: MemoryTagEncoding,
) -> (Option<MemoryHtmlPreservation>, Vec<MemoryPreservationIssue>) {
    let mut seen_all = HashSet::new();
    let mut extra_attrs = Vec::new();
    let mut issues = Vec::new();

    for (name, val) in parse_start_tag_attrs_ordered(li_bytes) {
        let lower = name.to_ascii_lowercase();
        if !seen_all.insert(lower.clone()) {
            issues.push(MemoryPreservationIssue::DuplicateHtmlAttr { name });
            continue;
        }
        if is_canonical_memory_html_attr(&lower) {
            continue;
        }
        if name.len() > MAX_MEMORY_EXTRA_ATTR_NAME_BYTES {
            issues.push(MemoryPreservationIssue::ExtraAttrNameTooLong {
                name_len: name.len(),
                max: MAX_MEMORY_EXTRA_ATTR_NAME_BYTES,
            });
            continue;
        }
        if !is_safe_memory_extra_attr_name(&name) {
            issues.push(MemoryPreservationIssue::UnsafeOrDisallowedHtmlAttr { name });
            continue;
        }
        if val.len() > MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES {
            issues.push(MemoryPreservationIssue::ExtraAttrValueTooLong {
                value_len: val.len(),
                max: MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES,
            });
            continue;
        }
        extra_attrs.push((name, val));
    }

    if extra_attrs.len() > MAX_MEMORY_EXTRA_ATTRS {
        issues.push(MemoryPreservationIssue::ExtraAttrCountExceeded {
            count: extra_attrs.len(),
            max: MAX_MEMORY_EXTRA_ATTRS,
        });
    }

    if issues.is_empty() {
        (
            Some(MemoryHtmlPreservation {
                tag_encoding,
                extra_attrs,
            }),
            issues,
        )
    } else {
        (None, issues)
    }
}

fn is_safe_memory_extra_attr_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_MEMORY_EXTRA_ATTR_NAME_BYTES {
        return false;
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphabetic()
        || !bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-'))
    {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("on") {
        return false;
    }
    !matches!(
        lower.as_str(),
        "srcdoc"
            | "href"
            | "src"
            | "action"
            | "formaction"
            | "xlink:href"
            | "data-memory-id"
            | "data-memory-title"
            | "data-memory-summary"
            | "data-memory-location"
            | "data-memory-intent"
            | "data-memory-outcome"
            | "data-memory-tags"
    )
}

/// Validates preserved memory HTML attributes strictly before draft/recovery use (`AUD-143`).
pub fn validate_memory_html_preservation(pres: &MemoryHtmlPreservation) -> Result<(), CoreError> {
    if pres.extra_attrs.len() > MAX_MEMORY_EXTRA_ATTRS {
        return Err(CoreError::InvalidEdit(format!(
            "preserved memory extra_attrs count ({}) exceeds maximum ({MAX_MEMORY_EXTRA_ATTRS})",
            pres.extra_attrs.len()
        )));
    }
    let mut seen = HashSet::new();
    for (name, value) in &pres.extra_attrs {
        if !is_safe_memory_extra_attr_name(name) {
            return Err(CoreError::InvalidEdit(format!(
                "unsafe or reserved memory HTML attribute name '{name}'"
            )));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(CoreError::InvalidEdit(format!(
                "duplicate preserved memory HTML attribute name '{name}'"
            )));
        }
        if value.len() > MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES {
            return Err(CoreError::InvalidEdit(format!(
                "preserved memory HTML attribute '{name}' value exceeds {MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES} bytes"
            )));
        }
    }
    Ok(())
}

fn collect_unsafe_json_string_spans(node: &JsonNode, out: &mut Vec<ByteSpan>) {
    match &node.kind {
        JsonKind::String { .. } => out.push(node.span),
        JsonKind::Array(arr) => {
            for item in arr {
                collect_unsafe_json_string_spans(item, out);
            }
        }
        JsonKind::Object(obj) => {
            for member in &obj.members {
                out.push(member.key_span);
                collect_unsafe_json_string_spans(&member.value, out);
            }
        }
        _ => {}
    }
}

/// Re-encodes any raw `<`, `>`, `&` inside JSON string tokens (keys and values) of a single JSON
/// object as `\u003c`, `\u003e`, `\u0026` while preserving unknown keys, order, and formatting
/// verbatim (`AUD-143` / `AUD-144`).
pub fn sanitize_json_object_for_script(raw_object_json: &[u8]) -> Result<Vec<u8>, CoreError> {
    let node = parse_json(raw_object_json)?;
    if node.contains_duplicate_keys() {
        return Err(CoreError::InvalidEdit(
            "raw JSON object contains duplicate keys".to_owned(),
        ));
    }
    if node.as_object().is_none() {
        return Err(CoreError::InvalidEdit(
            "raw JSON payload must be a single JSON object".to_owned(),
        ));
    }
    let mut string_spans = Vec::new();
    collect_unsafe_json_string_spans(&node, &mut string_spans);
    let mut plan = PatchPlan::new();
    let mut any = false;
    for span in string_spans {
        let slice = span.slice(raw_object_json)?;
        if slice.iter().any(|&b| matches!(b, b'<' | b'>' | b'&')) {
            let mut escaped = Vec::with_capacity(slice.len() + 12);
            for &b in slice {
                match b {
                    b'<' => escaped.extend_from_slice(br"\u003c"),
                    b'>' => escaped.extend_from_slice(br"\u003e"),
                    b'&' => escaped.extend_from_slice(br"\u0026"),
                    other => escaped.push(other),
                }
            }
            plan.push(span, escaped);
            any = true;
        }
    }
    if !any {
        return Ok(raw_object_json.to_vec());
    }
    Ok(plan.apply_and_verify(raw_object_json)?.bytes)
}

/// Strictly validates a raw `memories[*]` JSON object fragment for recovery/Undo preservation (`AUD-143`).
pub fn validate_raw_memory_object_json(raw_object_json: &[u8]) -> Result<MemoryRecord, CoreError> {
    if raw_object_json.len() > MAX_RAW_MEMORY_OBJECT_JSON_BYTES {
        return Err(CoreError::InvalidEdit(format!(
            "raw memory JSON size ({}) exceeds maximum ({MAX_RAW_MEMORY_OBJECT_JSON_BYTES} bytes)",
            raw_object_json.len()
        )));
    }
    if raw_object_json
        .iter()
        .any(|&b| matches!(b, b'<' | b'>' | b'&'))
    {
        return Err(CoreError::InvalidEdit(
            "raw memory JSON must escape <, >, and & for script safety".to_owned(),
        ));
    }
    let node = parse_json(raw_object_json)?;
    if node.contains_duplicate_keys() {
        return Err(CoreError::InvalidEdit(
            "raw memory JSON contains duplicate keys".to_owned(),
        ));
    }
    let obj = node.as_object().ok_or_else(|| {
        CoreError::InvalidEdit("raw memory JSON must be a single JSON object".to_owned())
    })?;
    parse_memory_record(obj).ok_or_else(|| {
        CoreError::InvalidEdit("raw memory JSON has invalid record fields".to_owned())
    })
}

/// Strictly validates a raw `subIcons[*]` JSON object fragment for recovery/Undo preservation (`AUD-141`).
///
/// Rejects raw `<`, `>`, `&` (script-element safety), duplicate JSON keys, non-object JSON,
/// invalid `label`, invalid `icon.mime`, or invalid `icon.dataUri`.
pub fn validate_raw_sub_icon_object_json(raw_object_json: &[u8]) -> Result<SubIconInfo, CoreError> {
    if raw_object_json
        .iter()
        .any(|&b| matches!(b, b'<' | b'>' | b'&'))
    {
        return Err(CoreError::InvalidEdit(
            "raw subIcon JSON must escape <, >, and & for script safety".to_owned(),
        ));
    }
    let node = parse_json(raw_object_json)?;
    if node.contains_duplicate_keys() {
        return Err(CoreError::InvalidEdit(
            "raw subIcon JSON contains duplicate keys".to_owned(),
        ));
    }
    let obj = node.as_object().ok_or_else(|| {
        CoreError::InvalidEdit("raw subIcon JSON must be a single JSON object".to_owned())
    })?;
    let label = obj
        .get("label")
        .filter(|lm| !lm.value.has_lone_surrogate())
        .and_then(|lm| lm.value.as_str())
        .filter(|s| s.chars().count() <= 20)
        .ok_or_else(|| CoreError::InvalidEdit("raw subIcon JSON has invalid label".to_owned()))?;
    let icon_obj = obj
        .get("icon")
        .and_then(|im| im.value.as_object())
        .ok_or_else(|| {
            CoreError::InvalidEdit("raw subIcon JSON is missing icon object".to_owned())
        })?;
    let mime_ok = icon_obj.get("mime").and_then(|m| m.value.as_str()) == Some("image/webp");
    if !mime_ok {
        return Err(CoreError::InvalidEdit(
            "raw subIcon JSON icon.mime must be image/webp".to_owned(),
        ));
    }
    let uri = icon_obj
        .get("dataUri")
        .and_then(|m| m.value.as_str())
        .ok_or_else(|| {
            CoreError::InvalidEdit("raw subIcon JSON is missing icon.dataUri".to_owned())
        })?;
    validate_webp_data_uri(uri)?;
    Ok(SubIconInfo {
        label: label.to_owned(),
        data_uri: uri.to_owned(),
    })
}

type SubIconsDiagOutput = (SectionDiagnostic, Vec<SubIconInfo>, bool, Vec<ByteSpan>);

fn diagnose_sub_icons(
    raw_html: &[u8],
    json_bytes: &[u8],
    script_content_offset: usize,
    data_obj: &JsonObject,
    whole_code: Option<&str>,
    whole_reason: &str,
) -> Result<SubIconsDiagOutput, CoreError> {
    let members = data_obj.all_members("subIcons");
    let has_key = !members.is_empty();
    let member_bytes = join_member_bytes(json_bytes, &members);
    let arr = data_obj.get("subIcons").and_then(|m| m.value.as_array());
    let count = match data_obj.get("subIcons") {
        None => Some(0),
        Some(_) => arr.map(|a| a.len()),
    };

    if let Some(code) = whole_code {
        return Ok((
            make_whole_ro_section(
                SectionName::SubIcons,
                WholeRoContext {
                    code,
                    reason: whole_reason,
                },
                member_bytes,
                Vec::new(),
                (count, None),
                None,
            ),
            Vec::new(),
            has_key,
            Vec::new(),
        ));
    }

    let mut parsed_icons = Vec::new();
    let mut object_spans = Vec::new();
    let err_code = if members.len() > 1
        || data_obj
            .get("subIcons")
            .is_some_and(|m| m.value.contains_duplicate_keys())
    {
        Some("duplicate-key")
    } else if let Some(m) = data_obj.get("subIcons") {
        match m.value.as_array() {
            Some(items) if items.len() <= 8 => {
                let mut ok = true;
                for item in items {
                    if let Some(obj) = item.as_object() {
                        let label = obj
                            .get("label")
                            .filter(|lm| !lm.value.has_lone_surrogate())
                            .and_then(|lm| lm.value.as_str())
                            .filter(|s| s.chars().count() <= 20);
                        let icon_obj = obj.get("icon").and_then(|im| im.value.as_object());
                        let mime_ok = icon_obj
                            .and_then(|io| io.get("mime"))
                            .and_then(|m| m.value.as_str())
                            == Some("image/webp");
                        let uri = icon_obj
                            .and_then(|io| io.get("dataUri"))
                            .and_then(|m| m.value.as_str())
                            .filter(|u| validate_webp_data_uri(u).is_ok());
                        if let (Some(lbl), true, Some(u)) = (label, mime_ok, uri) {
                            parsed_icons.push(SubIconInfo {
                                label: lbl.to_owned(),
                                data_uri: u.to_owned(),
                            });
                            object_spans
                                .push(item.span.offset_by(script_content_offset, raw_html.len())?);
                        } else {
                            ok = false;
                            break;
                        }
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    None
                } else {
                    parsed_icons.clear();
                    object_spans.clear();
                    Some("invalid-additional-icons")
                }
            }
            _ => Some("invalid-additional-icons"),
        }
    } else {
        None
    };

    Ok((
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
        },
        parsed_icons,
        has_key,
        object_spans,
    ))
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
