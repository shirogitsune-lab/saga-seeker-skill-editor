// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Domain models and classification rules for all 9 character sheet sections (R3-S2).

use std::collections::HashMap;

use crate::span::ByteSpan;

/// The 6 visible ability status fields in canonical order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StatusField {
    Strength,
    Endurance,
    Intelligence,
    MentalStrength,
    Agility,
    Luck,
}

impl StatusField {
    pub const ALL: [Self; 6] = [
        Self::Strength,
        Self::Endurance,
        Self::Intelligence,
        Self::MentalStrength,
        Self::Agility,
        Self::Luck,
    ];

    pub const fn json_key(self) -> &'static str {
        match self {
            Self::Strength => "strength",
            Self::Endurance => "endurance",
            Self::Intelligence => "intelligence",
            Self::MentalStrength => "mentalStrength",
            Self::Agility => "agility",
            Self::Luck => "luck",
        }
    }

    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Strength => "Strength",
            Self::Endurance => "Endurance",
            Self::Intelligence => "Intelligence",
            Self::MentalStrength => "Willpower",
            Self::Agility => "Agility",
            Self::Luck => "Luck",
        }
    }
}

/// Valid ability rank (`E`..=`S`) mapping directly to 1..=6 active gauge segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StatusRank {
    E,
    D,
    C,
    B,
    A,
    S,
}

impl StatusRank {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::E => "E",
            Self::D => "D",
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::S => "S",
        }
    }

    pub const fn active_count(self) -> usize {
        match self {
            Self::E => 1,
            Self::D => 2,
            Self::C => 3,
            Self::B => 4,
            Self::A => 5,
            Self::S => 6,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "E" => Some(Self::E),
            "D" => Some(Self::D),
            "C" => Some(Self::C),
            "B" => Some(Self::B),
            "A" => Some(Self::A),
            "S" => Some(Self::S),
            _ => None,
        }
    }
}

/// Fixed-order skill classification matching Python v2.3.0 `skill_classifier.py` (ADR 0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillKind {
    Unknown,
    EmptySlot,
    Default,
    Original,
    OriginalNeedsIdRepair,
}

/// Classification result for one skill slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillClassification {
    pub kind: SkillKind,
    pub editable: bool,
    pub needs_id_repair: bool,
    pub reason: &'static str,
}

/// Parsed skill slot retaining its raw spans and classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillEntry {
    pub index: usize,
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub skill_type: Option<String>,
    pub key: Option<String>,
    pub has_key_field: bool,
    pub classification: SkillClassification,
    pub json_object_span: ByteSpan,
    pub html_li_span: Option<ByteSpan>,
}

/// Classifies a skill in the exact fixed safe order defined by ADR 0003 / Python `classify_skill`.
#[allow(clippy::too_many_arguments)]
pub fn classify_skill(
    id: Option<&str>,
    id_is_valid_string: bool,
    name: Option<&str>,
    name_is_null_or_str: bool,
    description: Option<&str>,
    desc_is_null_or_str: bool,
    skill_type: Option<&str>,
    type_is_null_or_str: bool,
    key: Option<&str>,
    key_is_null_or_str: bool,
    position_consistent: bool,
    id_is_duplicate: bool,
) -> SkillClassification {
    if !position_consistent {
        return SkillClassification {
            kind: SkillKind::Unknown,
            editable: false,
            needs_id_repair: false,
            reason: "json/html mismatch",
        };
    }

    let is_empty_slot = name_is_null_or_str
        && matches!(name, None | Some(""))
        && desc_is_null_or_str
        && matches!(description, None | Some(""))
        && type_is_null_or_str
        && matches!(skill_type, None | Some(""))
        && key_is_null_or_str
        && matches!(key, None | Some("") | Some("__ce2_empty_slot__"));

    if is_empty_slot {
        return SkillClassification {
            kind: SkillKind::EmptySlot,
            editable: true,
            needs_id_repair: false,
            reason: "empty slot",
        };
    }

    let is_default = name.is_some()
        && description.is_some()
        && (skill_type.is_some_and(|s| !s.is_empty()) || key.is_some_and(|s| !s.is_empty()));

    if is_default {
        return SkillClassification {
            kind: SkillKind::Default,
            editable: false,
            needs_id_repair: false,
            reason: "protected default skill",
        };
    }

    let looks_original = name.is_some_and(|s| !s.is_empty())
        && description.is_some()
        && type_is_null_or_str
        && matches!(skill_type, None | Some(""))
        && key_is_null_or_str
        && matches!(key, None | Some(""));

    if looks_original {
        if !id_is_valid_string || id.is_none_or(str::is_empty) || id_is_duplicate {
            return SkillClassification {
                kind: SkillKind::OriginalNeedsIdRepair,
                editable: true,
                needs_id_repair: true,
                reason: "original skill requires id repair before saving edits",
            };
        }
        return SkillClassification {
            kind: SkillKind::Original,
            editable: true,
            needs_id_repair: false,
            reason: "original skill",
        };
    }

    SkillClassification {
        kind: SkillKind::Unknown,
        editable: false,
        needs_id_repair: false,
        reason: "unrecognized field combination",
    }
}

/// Computes the set of non-empty string skill IDs that appear more than once.
pub fn duplicate_skill_ids<'a>(
    ids: impl IntoIterator<Item = Option<&'a str>>,
) -> HashMap<&'a str, usize> {
    let mut counts = HashMap::new();
    for id in ids.into_iter().flatten() {
        if !id.is_empty() {
            *counts.entry(id).or_insert(0usize) += 1;
        }
    }
    counts.retain(|_, c| *c > 1);
    counts
}

/// Generates the smallest unused positive `skN` identifier given existing string IDs (ADR 0003).
pub fn next_unused_sk_id<'a>(used_ids: impl IntoIterator<Item = &'a str>) -> String {
    let used: std::collections::HashSet<&str> = used_ids.into_iter().collect();
    let mut n: u64 = 1;
    loop {
        let candidate = format!("sk{n}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// Personality keyword record (4 canonical fields matching `personality_keywords.csv`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalityKeywordRecord {
    pub id: i64,
    pub name: String,
    pub keyword_type: String,
    pub karma: String,
}

/// Parsed personality entry with its JSON and HTML spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalityEntry {
    pub index: usize,
    pub keyword: PersonalityKeywordRecord,
    pub json_object_span: ByteSpan,
    pub html_li_content_span: ByteSpan,
}

/// HTML attribute encoding observed for `data-memory-tags` (ADR 0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryTagEncoding {
    Pipe,
    Json,
}

/// Editable text fields of a normal memory record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemoryField {
    Title,
    Summary,
    Location,
    Intent,
    Outcome,
}

impl MemoryField {
    pub const fn json_key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Summary => "summary",
            Self::Location => "location",
            Self::Intent => "intent",
            Self::Outcome => "outcome",
        }
    }

    pub const fn html_attr(self) -> &'static str {
        match self {
            Self::Title => "data-memory-title",
            Self::Summary => "data-memory-summary",
            Self::Location => "data-memory-location",
            Self::Intent => "data-memory-intent",
            Self::Outcome => "data-memory-outcome",
        }
    }
}

/// Canonical memory data (normal or placeholder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRecord {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub location: String,
    pub intent: String,
    pub outcome: String,
    pub tags: Vec<String>,
    pub is_placeholder: bool,
}

impl MemoryRecord {
    pub fn empty_placeholder() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            summary: String::new(),
            location: String::new(),
            intent: String::new(),
            outcome: String::new(),
            tags: Vec::new(),
            is_placeholder: true,
        }
    }

    pub fn new_normal(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: String::new(),
            summary: String::new(),
            location: String::new(),
            intent: String::new(),
            outcome: String::new(),
            tags: Vec::new(),
            is_placeholder: false,
        }
    }

    pub fn field_value(&self, field: MemoryField) -> &str {
        match field {
            MemoryField::Title => &self.title,
            MemoryField::Summary => &self.summary,
            MemoryField::Location => &self.location,
            MemoryField::Intent => &self.intent,
            MemoryField::Outcome => &self.outcome,
        }
    }

    pub fn set_field_value(&mut self, field: MemoryField, value: String) {
        match field {
            MemoryField::Title => self.title = value,
            MemoryField::Summary => self.summary = value,
            MemoryField::Location => self.location = value,
            MemoryField::Intent => self.intent = value,
            MemoryField::Outcome => self.outcome = value,
        }
    }
}

/// Maximum raw JSON object size retained for memory recovery/Undo preservation (`AUD-143`).
pub const MAX_RAW_MEMORY_OBJECT_JSON_BYTES: usize = 256 * 1024;
/// Maximum number of unknown HTML attributes preserved per memory `<li>` (`AUD-143`).
pub const MAX_MEMORY_EXTRA_ATTRS: usize = 32;
/// Maximum byte length of a preserved memory HTML attribute name (`AUD-143`).
pub const MAX_MEMORY_EXTRA_ATTR_NAME_BYTES: usize = 128;
/// Maximum byte length of a preserved memory HTML attribute value (`AUD-143`).
pub const MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES: usize = 8 * 1024;

/// Preserved HTML `data-memory-tags` encoding and validated unknown `<li>` attributes (`AUD-143`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryHtmlPreservation {
    pub tag_encoding: MemoryTagEncoding,
    pub extra_attrs: Vec<(String, String)>,
}

/// Specific reason a memory entry cannot be losslessly preserved across destructive edits or
/// recovery/Undo (`AUD-147`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryPreservationIssue {
    ExtraAttrCountExceeded { count: usize, max: usize },
    ExtraAttrNameTooLong { name_len: usize, max: usize },
    ExtraAttrValueTooLong { value_len: usize, max: usize },
    UnsafeOrDisallowedHtmlAttr { name: String },
    DuplicateHtmlAttr { name: String },
    RawJsonSizeExceeded { bytes: usize, max: usize },
    InvalidRawJson { reason: String },
}

impl std::fmt::Display for MemoryPreservationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExtraAttrCountExceeded { count, max } => {
                write!(f, "unknown HTML attribute count ({count}) exceeds {max}")
            }
            Self::ExtraAttrNameTooLong { name_len, max } => {
                write!(
                    f,
                    "unknown HTML attribute name length ({name_len} B) exceeds {max} B"
                )
            }
            Self::ExtraAttrValueTooLong { value_len, max } => {
                write!(
                    f,
                    "unknown HTML attribute value length ({value_len} B) exceeds {max} B"
                )
            }
            Self::UnsafeOrDisallowedHtmlAttr { name } => {
                write!(f, "unsafe or disallowed HTML attribute '{name}'")
            }
            Self::DuplicateHtmlAttr { name } => {
                write!(f, "duplicate HTML attribute '{name}'")
            }
            Self::RawJsonSizeExceeded { bytes, max } => {
                write!(f, "memory JSON object size ({bytes} B) exceeds {max} B")
            }
            Self::InvalidRawJson { reason } => {
                write!(f, "invalid memory JSON object: {reason}")
            }
        }
    }
}

/// Outcome of checking whether a memory entry's HTML attributes and JSON object can be losslessly
/// preserved across delete/placeholder replacement/6↔7 moves and recovery/Undo (`AUD-147`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryPreservationReport {
    Preservable(Option<MemoryHtmlPreservation>),
    Unpreservable {
        issues: Vec<MemoryPreservationIssue>,
    },
}

impl MemoryPreservationReport {
    pub fn is_preservable(&self) -> bool {
        matches!(self, Self::Preservable(_))
    }

    pub fn issues(&self) -> &[MemoryPreservationIssue] {
        match self {
            Self::Preservable(_) => &[],
            Self::Unpreservable { issues } => issues.as_slice(),
        }
    }
}

/// Parsed memory entry (indices 0..6 have `html_li_span: Some(...)`; 6+ are JSON-only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryEntry {
    pub index: usize,
    pub record: MemoryRecord,
    pub tag_encoding: Option<MemoryTagEncoding>,
    pub json_object_span: ByteSpan,
    pub html_li_span: Option<ByteSpan>,
}

/// Existing main icon metadata (preserved without decoding at load time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconInfo {
    pub mime: String,
    pub data_uri: String,
}

/// Existing additional icon entry (`data.subIcons[*]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubIconInfo {
    pub label: String,
    pub data_uri: String,
}

/// Distinguishes JSON `null` from `""` when [`VoiceState::Empty`] is loaded (`AUD-140`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceEmptyKind {
    Null,
    EmptyString,
}

/// Presence and value state of optional `data.voiceId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceState {
    Absent,
    Empty,
    Set(String),
}
