// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Bounded, zero-dependency catalog loaders and validators for R3-S3:
//! - Default Skill Catalog (96 exact records: 肉体/精神/社会 × 32, IDs `"1".."96"`)
//! - Personality Keyword Catalog (150 exact records: 5 systems × 3 karmas)
//! - Voice Preset CSV Catalog (≤ 1 MiB, UTF-8/UTF-8-SIG, NUL-forbidden, strict 8-column CSV)

use std::collections::{HashMap, HashSet};

use crate::CoreError;
use crate::models::PersonalityKeywordRecord;

/// Maximum accepted voice catalog CSV size (1 MiB, matching Python v2.3.0).
pub const MAX_VOICE_CSV_BYTES: usize = 1024 * 1024;

const BUNDLED_DEFAULT_SKILLS_CSV: &[u8] =
    include_bytes!("../../../../src/saga_seeker_skill_editor/data/default_skills.csv");
const BUNDLED_PERSONALITY_KEYWORDS_CSV: &[u8] =
    include_bytes!("../../../../src/saga_seeker_skill_editor/data/personality_keywords.csv");

const DEFAULT_SKILL_COLUMNS: [&str; 5] = ["id", "name", "description", "type", "key"];
const PERSONALITY_COLUMNS: [&str; 4] = ["id", "name", "type", "karma"];
const VOICE_COLUMNS: [&str; 8] = ["id", "gender", "age", "mood", "ja", "en", "zh", "tone"];

const VALID_SKILL_TYPES: [&str; 3] = ["肉体", "精神", "社会"];
const VALID_VOICE_GENDERS: [&str; 2] = ["female", "male"];
const VALID_VOICE_AGES: [&str; 4] = ["adult", "young", "kid", "senior"];
const VALID_VOICE_MOODS: [&str; 7] = [
    "bright",
    "strong",
    "gentle",
    "quirky",
    "mysterious",
    "cool",
    "calm",
];

/// Game-defined default skill record (5 inseparable fields; `key` is never inferred).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultSkillRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub skill_type: String,
    pub key: String,
}

/// Validated 96-entry default skill catalog.
#[derive(Debug, Clone)]
pub struct DefaultSkillCatalog {
    records: Vec<DefaultSkillRecord>,
    by_id: HashMap<String, usize>,
}

impl DefaultSkillCatalog {
    pub fn all(&self) -> &[DefaultSkillRecord] {
        &self.records
    }

    pub fn get_by_id(&self, id: &str) -> Option<&DefaultSkillRecord> {
        self.by_id.get(id).map(|&idx| &self.records[idx])
    }

    pub fn search(&self, query: &str, type_filter: Option<&str>) -> Vec<&DefaultSkillRecord> {
        let q = query.trim().to_lowercase();
        self.records
            .iter()
            .filter(|rec| {
                if let Some(tf) = type_filter
                    && !tf.is_empty()
                    && rec.skill_type != tf
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                rec.name.to_lowercase().contains(&q) || rec.description.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn matches_exact_selection(
        &self,
        id: &str,
        name: &str,
        description: &str,
        skill_type: &str,
        key: &str,
    ) -> bool {
        self.get_by_id(id).is_some_and(|rec| {
            rec.name == name
                && rec.description == description
                && rec.skill_type == skill_type
                && rec.key == key
        })
    }
}

/// Validated 150-entry personality keyword catalog.
#[derive(Debug, Clone)]
pub struct PersonalityCatalog {
    records: Vec<PersonalityKeywordRecord>,
    by_id: HashMap<i64, usize>,
}

impl PersonalityCatalog {
    pub fn all(&self) -> &[PersonalityKeywordRecord] {
        &self.records
    }

    pub fn get_by_id(&self, id: i64) -> Option<&PersonalityKeywordRecord> {
        self.by_id.get(&id).map(|&idx| &self.records[idx])
    }

    pub fn find_by_name(&self, name: &str) -> Option<&PersonalityKeywordRecord> {
        self.records.iter().find(|rec| rec.name == name)
    }

    pub fn contains_exact(&self, record: &PersonalityKeywordRecord) -> bool {
        self.get_by_id(record.id) == Some(record)
    }

    pub fn search(
        &self,
        query: &str,
        system_filter: Option<&str>,
        karma_filter: Option<&str>,
    ) -> Vec<&PersonalityKeywordRecord> {
        let q = query.trim().to_lowercase();
        self.records
            .iter()
            .filter(|rec| {
                if let Some(sf) = system_filter
                    && !sf.is_empty()
                    && rec.keyword_type != sf
                {
                    return false;
                }
                if let Some(kf) = karma_filter
                    && !kf.is_empty()
                    && rec.karma != kf
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                rec.name.to_lowercase().contains(&q)
            })
            .collect()
    }
}

/// Voice preset record loaded from a local `voice_presets.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicePresetRecord {
    pub id: String,
    pub gender: String,
    pub age: String,
    pub mood: String,
    pub ja: String,
    pub en: String,
    pub zh: String,
    pub tone: String,
}

/// Validated voice preset catalog (loaded on demand; never embedded in public binaries).
#[derive(Debug, Clone)]
pub struct VoiceCatalog {
    records: Vec<VoicePresetRecord>,
    by_id: HashMap<String, usize>,
}

impl VoiceCatalog {
    pub fn all(&self) -> &[VoicePresetRecord] {
        &self.records
    }

    pub fn get_by_id(&self, id: &str) -> Option<&VoicePresetRecord> {
        self.by_id.get(id).map(|&idx| &self.records[idx])
    }

    pub fn is_known_id(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    pub fn search(
        &self,
        query: &str,
        gender_filter: Option<&str>,
        age_filter: Option<&str>,
        mood_filter: Option<&str>,
    ) -> Vec<&VoicePresetRecord> {
        let q = query.trim().to_lowercase();
        self.records
            .iter()
            .filter(|rec| {
                if let Some(gf) = gender_filter
                    && !gf.is_empty()
                    && rec.gender != gf
                {
                    return false;
                }
                if let Some(af) = age_filter
                    && !af.is_empty()
                    && rec.age != af
                {
                    return false;
                }
                if let Some(mf) = mood_filter
                    && !mf.is_empty()
                    && rec.mood != mf
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                rec.id.to_lowercase().contains(&q)
                    || rec.ja.to_lowercase().contains(&q)
                    || rec.en.to_lowercase().contains(&q)
                    || rec.zh.to_lowercase().contains(&q)
                    || rec.tone.to_lowercase().contains(&q)
            })
            .collect()
    }
}

/// Loads and validates the bundled 96-entry default skill catalog.
pub fn bundled_default_skill_catalog() -> Result<DefaultSkillCatalog, CoreError> {
    parse_default_skills_csv(BUNDLED_DEFAULT_SKILLS_CSV)
}

/// Loads and validates the bundled 150-entry personality keyword catalog.
pub fn bundled_personality_catalog() -> Result<PersonalityCatalog, CoreError> {
    parse_personality_catalog_csv(BUNDLED_PERSONALITY_KEYWORDS_CSV)
}

/// Parses and validates a default skill CSV matching Python v2.3.0 rules.
pub fn parse_default_skills_csv(raw: &[u8]) -> Result<DefaultSkillCatalog, CoreError> {
    let rows = parse_strict_csv(raw, MAX_VOICE_CSV_BYTES)?;
    let Some((header, data_rows)) = rows.split_first() else {
        return Err(CoreError::InvalidEdit(
            "default skill catalog CSV is empty".to_owned(),
        ));
    };
    let col_idx = map_header_columns(header, &DEFAULT_SKILL_COLUMNS, "default skill catalog")?;
    let idx_id = col_idx["id"];
    let idx_name = col_idx["name"];
    let idx_desc = col_idx["description"];
    let idx_type = col_idx["type"];
    let idx_key = col_idx["key"];

    let mut records = Vec::with_capacity(96);
    let mut by_id = HashMap::with_capacity(96);
    let mut seen_names = HashSet::with_capacity(96);
    let mut type_counts: HashMap<&str, usize> = HashMap::new();

    for (idx, row) in data_rows.iter().enumerate() {
        if row.len() != 5 || row.iter().any(String::is_empty) {
            return Err(CoreError::InvalidEdit(format!(
                "default skill catalog has invalid row at line {}",
                idx + 2
            )));
        }
        if !VALID_SKILL_TYPES.contains(&row[idx_type].as_str()) {
            return Err(CoreError::InvalidEdit(format!(
                "default skill catalog has invalid type at line {}",
                idx + 2
            )));
        }
        if by_id.contains_key(&row[idx_id]) {
            return Err(CoreError::InvalidEdit(
                "default skill catalog has duplicate ID".to_owned(),
            ));
        }
        if !seen_names.insert(row[idx_name].clone()) {
            return Err(CoreError::InvalidEdit(
                "default skill catalog has duplicate name".to_owned(),
            ));
        }
        let rec = DefaultSkillRecord {
            id: row[idx_id].clone(),
            name: row[idx_name].clone(),
            description: row[idx_desc].clone(),
            skill_type: row[idx_type].clone(),
            key: row[idx_key].clone(),
        };
        let t_key = VALID_SKILL_TYPES
            .iter()
            .copied()
            .find(|&t| t == rec.skill_type)
            .expect("validated above");
        *type_counts.entry(t_key).or_insert(0) += 1;
        by_id.insert(rec.id.clone(), records.len());
        records.push(rec);
    }

    if records.len() != 96 {
        return Err(CoreError::InvalidEdit(format!(
            "default skill catalog requires exactly 96 records (found {})",
            records.len()
        )));
    }
    for n in 1..=96 {
        if !by_id.contains_key(&n.to_string()) {
            return Err(CoreError::InvalidEdit(
                "default skill catalog IDs must be exact strings \"1\"..\"96\"".to_owned(),
            ));
        }
    }
    for t in VALID_SKILL_TYPES {
        if type_counts.get(t).copied().unwrap_or(0) != 32 {
            return Err(CoreError::InvalidEdit(
                "default skill catalog requires exactly 32 records per type".to_owned(),
            ));
        }
    }

    Ok(DefaultSkillCatalog { records, by_id })
}

/// Parses and validates a personality keyword CSV matching Python v2.3.0 rules.
pub fn parse_personality_catalog_csv(raw: &[u8]) -> Result<PersonalityCatalog, CoreError> {
    let rows = parse_strict_csv(raw, MAX_VOICE_CSV_BYTES)?;
    let Some((header, data_rows)) = rows.split_first() else {
        return Err(CoreError::InvalidEdit(
            "personality catalog CSV is empty".to_owned(),
        ));
    };
    if header.iter().map(String::as_str).collect::<Vec<_>>() != PERSONALITY_COLUMNS {
        return Err(CoreError::InvalidEdit(
            "personality catalog columns are invalid".to_owned(),
        ));
    }

    let mut records = Vec::with_capacity(150);
    let mut by_id = HashMap::with_capacity(150);
    let mut seen_names = HashSet::with_capacity(150);

    for (idx, row) in data_rows.iter().enumerate() {
        if row.len() != 4 || row.iter().any(String::is_empty) {
            return Err(CoreError::InvalidEdit(format!(
                "personality catalog has invalid row at line {}",
                idx + 2
            )));
        }
        let id: i64 = row[0].parse().map_err(|_| {
            CoreError::InvalidEdit(format!(
                "personality catalog has invalid integer ID at line {}",
                idx + 2
            ))
        })?;
        if id <= 0 {
            return Err(CoreError::InvalidEdit(format!(
                "personality catalog requires positive ID at line {}",
                idx + 2
            )));
        }
        if by_id.contains_key(&id) || !seen_names.insert(row[1].clone()) {
            return Err(CoreError::InvalidEdit(
                "personality catalog has duplicate ID or name".to_owned(),
            ));
        }
        let rec = PersonalityKeywordRecord {
            id,
            name: row[1].clone(),
            keyword_type: row[2].clone(),
            karma: row[3].clone(),
        };
        by_id.insert(id, records.len());
        records.push(rec);
    }

    if records.len() != 150 {
        return Err(CoreError::InvalidEdit(format!(
            "personality catalog requires exactly 150 records (found {})",
            records.len()
        )));
    }

    Ok(PersonalityCatalog { records, by_id })
}

/// Parses and validates a voice preset CSV (≤ 1 MiB, UTF-8/UTF-8-SIG, NUL-forbidden, 8 columns).
pub fn parse_voice_catalog_csv(raw: &[u8]) -> Result<VoiceCatalog, CoreError> {
    let rows = parse_strict_csv(raw, MAX_VOICE_CSV_BYTES)?;
    let Some((header, data_rows)) = rows.split_first() else {
        return Err(CoreError::InvalidEdit(
            "voice catalog CSV is empty".to_owned(),
        ));
    };
    if header.iter().map(String::as_str).collect::<Vec<_>>() != VOICE_COLUMNS {
        return Err(CoreError::InvalidEdit(
            "voice catalog columns are invalid".to_owned(),
        ));
    }

    let mut records = Vec::new();
    let mut by_id = HashMap::new();

    for (idx, row) in data_rows.iter().enumerate() {
        if row.len() != 8 || row.iter().any(|v| v.trim().is_empty()) {
            return Err(CoreError::InvalidEdit(format!(
                "voice catalog has invalid row at line {}",
                idx + 2
            )));
        }
        if !VALID_VOICE_GENDERS.contains(&row[1].as_str())
            || !VALID_VOICE_AGES.contains(&row[2].as_str())
            || !VALID_VOICE_MOODS.contains(&row[3].as_str())
        {
            return Err(CoreError::InvalidEdit(format!(
                "voice catalog has invalid filter value at line {}",
                idx + 2
            )));
        }
        if by_id.contains_key(&row[0]) {
            return Err(CoreError::InvalidEdit(
                "voice catalog has duplicate ID".to_owned(),
            ));
        }
        let rec = VoicePresetRecord {
            id: row[0].clone(),
            gender: row[1].clone(),
            age: row[2].clone(),
            mood: row[3].clone(),
            ja: row[4].clone(),
            en: row[5].clone(),
            zh: row[6].clone(),
            tone: row[7].clone(),
        };
        by_id.insert(rec.id.clone(), records.len());
        records.push(rec);
    }

    if records.is_empty() {
        return Err(CoreError::InvalidEdit("voice catalog is empty".to_owned()));
    }

    Ok(VoiceCatalog { records, by_id })
}

/// Maps required column names to their indices, rejecting missing, extra, or duplicate headers.
fn map_header_columns<'a>(
    header: &[String],
    expected: &[&'a str],
    catalog_name: &str,
) -> Result<HashMap<&'a str, usize>, CoreError> {
    if header.len() != expected.len() {
        return Err(CoreError::InvalidEdit(format!(
            "{catalog_name} columns are invalid"
        )));
    }
    let mut map = HashMap::with_capacity(expected.len());
    for (i, col) in header.iter().enumerate() {
        let Some(&matched) = expected.iter().find(|&&e| e == col.as_str()) else {
            return Err(CoreError::InvalidEdit(format!(
                "{catalog_name} columns are invalid"
            )));
        };
        if map.insert(matched, i).is_some() {
            return Err(CoreError::InvalidEdit(format!(
                "{catalog_name} has duplicate column"
            )));
        }
    }
    Ok(map)
}

/// Strict bounded RFC-4180-like CSV parser (UTF-8 / UTF-8-SIG, rejects NUL and bare quotes).
fn parse_strict_csv(raw: &[u8], max_bytes: usize) -> Result<Vec<Vec<String>>, CoreError> {
    if raw.len() > max_bytes {
        return Err(CoreError::InputTooLarge {
            actual: raw.len(),
            max: max_bytes,
        });
    }
    let text = std::str::from_utf8(raw)
        .map_err(|_| CoreError::InvalidEdit("catalog CSV is not valid UTF-8".to_owned()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return Err(CoreError::InvalidEdit(
            "catalog CSV contains a NUL character".to_owned(),
        ));
    }

    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();

    while i < len {
        let mut field = String::new();
        if bytes[i] == b'"' {
            i += 1;
            let mut closed = false;
            while i < len {
                if bytes[i] == b'"' {
                    if i + 1 < len && bytes[i + 1] == b'"' {
                        field.push('"');
                        i += 2;
                    } else {
                        i += 1;
                        closed = true;
                        break;
                    }
                } else {
                    let ch = text[i..].chars().next().unwrap();
                    field.push(ch);
                    i += ch.len_utf8();
                }
            }
            if !closed {
                return Err(CoreError::InvalidEdit(
                    "catalog CSV has unterminated quoted field".to_owned(),
                ));
            }
            if i < len && bytes[i] != b',' && bytes[i] != b'\r' && bytes[i] != b'\n' {
                return Err(CoreError::InvalidEdit(
                    "catalog CSV has trailing characters after closing quote".to_owned(),
                ));
            }
        } else {
            while i < len && bytes[i] != b',' && bytes[i] != b'\r' && bytes[i] != b'\n' {
                if bytes[i] == b'"' {
                    return Err(CoreError::InvalidEdit(
                        "catalog CSV has bare quote in unquoted field".to_owned(),
                    ));
                }
                let ch = text[i..].chars().next().unwrap();
                field.push(ch);
                i += ch.len_utf8();
            }
        }

        row.push(field);

        if i == len {
            rows.push(std::mem::take(&mut row));
            break;
        }
        match bytes[i] {
            b',' => {
                i += 1;
                if i == len {
                    row.push(String::new());
                    rows.push(std::mem::take(&mut row));
                    break;
                }
            }
            b'\r' => {
                if i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    return Err(CoreError::InvalidEdit(
                        "catalog CSV has bare CR line ending".to_owned(),
                    ));
                }
                rows.push(std::mem::take(&mut row));
            }
            b'\n' => {
                i += 1;
                rows.push(std::mem::take(&mut row));
            }
            _ => unreachable!("handled above"),
        }
    }

    Ok(rows)
}
