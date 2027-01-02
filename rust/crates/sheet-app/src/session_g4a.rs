// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Variable-length `memories` (0..=15), `voiceId`, and `subIcons` (0..=8) history tracking,
//! post-save draft reconstruction, and 4-stage backward-compatible `SSSE-DRAFT-2` recovery
//! helpers for [`crate::Session`] (`R4-G4a` / `AUD-135` / `AUD-139`–`145`).
//!
//! Ephemeral `memory_uid` / `origin_uid` / `sub_icon_uid` identifiers stay strictly in-memory
//! and are NEVER serialized to HTML, JSON, or `SSSE-DRAFT-2`.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use sheet_core::{
    CharacterSheet, CharacterSheetDraft, CoreError, MAX_ADDITIONAL_ICONS, MAX_MEMORIES,
    MAX_MEMORY_EXTRA_ATTRS, MAX_RAW_MEMORY_OBJECT_JSON_BYTES, MemoryField, MemoryHtmlPreservation,
    MemoryRecord, MemoryTagEncoding, SubIconInfo, VoiceEmptyKind, VoiceState,
    patch_memory_json_object, patch_sub_icon_label_in_object, sanitize_json_object_for_script,
    validate_additional_icon_label, validate_loadable_sub_icon_label,
    validate_memory_html_preservation, validate_raw_memory_object_json,
    validate_raw_sub_icon_object_json, validate_webp_data_uri,
};

use crate::AppError;
use crate::session::{decode_recovery_json_string, encode_recovery_str, parse_recovery_bool};

const ALL_MEM_FIELDS: [MemoryField; 5] = [
    MemoryField::Title,
    MemoryField::Summary,
    MemoryField::Location,
    MemoryField::Intent,
    MemoryField::Outcome,
];

/// Ephemeral per-memory history metadata aligned with `SemanticState::memories`.
///
/// `memory_uid` tracks UI slot continuity while `origin_uid` tracks item identity across
/// placeholder recreation so recreated memories never inherit stale baseline unknown attrs (`AUD-139`).
/// `raw_object_json` and `html_preservation` use `Arc` for zero-copy cloning across Undo history (`AUD-143`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemoryHistoryMeta {
    pub(crate) source_index: Option<usize>,
    pub(crate) memory_uid: u64,
    pub(crate) origin_uid: u64,
    pub(crate) raw_object_json: Option<Arc<str>>,
    pub(crate) html_preservation: Option<Arc<MemoryHtmlPreservation>>,
}

/// Ephemeral per-additional-icon history metadata aligned with `SemanticState::sub_icons`.
///
/// `raw_object_json` preserves script-safe unknown outer/inner JSON attributes across deletion,
/// save, Undo, and recovery without requiring the original file to remain on disk (`AUD-141` / `AUD-144`).
/// `restorable_legacy_label` remembers a loadable legacy label (blank or >20 UTF-16, `chars <= 20`)
/// loaded from disk so post-save Undo and verified recovery can restore it without relaxing
/// new-input validation (`AUD-146`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SubIconHistoryMeta {
    pub(crate) source_index: Option<usize>,
    pub(crate) sub_icon_uid: u64,
    pub(crate) raw_object_json: Option<Arc<str>>,
    pub(crate) restorable_legacy_label: Option<Arc<str>>,
}

pub(crate) fn sanitize_raw_object_to_arc_str(bytes: &[u8]) -> Option<Arc<str>> {
    let sanitized = sanitize_json_object_for_script(bytes).ok()?;
    let s = std::str::from_utf8(&sanitized).ok()?;
    Some(Arc::from(s))
}

pub(crate) fn patch_memory_raw_json_field(
    raw: &Arc<str>,
    field: MemoryField,
    value: &str,
) -> Option<Arc<str>> {
    let mut edits = BTreeMap::new();
    edits.insert(field, value.to_owned());
    let patched = patch_memory_json_object(raw.as_bytes(), &edits, None).ok()?;
    let s = std::str::from_utf8(&patched).ok()?;
    Some(Arc::from(s))
}

pub(crate) fn patch_memory_raw_json_tags(raw: &Arc<str>, tags: &[String]) -> Option<Arc<str>> {
    let patched = patch_memory_json_object(raw.as_bytes(), &BTreeMap::new(), Some(tags)).ok()?;
    let s = std::str::from_utf8(&patched).ok()?;
    Some(Arc::from(s))
}

pub(crate) fn patch_memory_raw_json_to_match(
    raw_bytes: &[u8],
    base_rec: &MemoryRecord,
    target_rec: &MemoryRecord,
) -> Option<Arc<str>> {
    let sanitized = sanitize_json_object_for_script(raw_bytes).ok()?;
    let mut field_edits = BTreeMap::new();
    for field in ALL_MEM_FIELDS {
        if base_rec.field_value(field) != target_rec.field_value(field) {
            field_edits.insert(field, target_rec.field_value(field).to_owned());
        }
    }
    let tags_edit = (base_rec.tags != target_rec.tags).then_some(target_rec.tags.as_slice());
    let final_bytes = if !field_edits.is_empty() || tags_edit.is_some() {
        patch_memory_json_object(&sanitized, &field_edits, tags_edit).ok()?
    } else {
        sanitized
    };
    let s = std::str::from_utf8(&final_bytes).ok()?;
    Some(Arc::from(s))
}

pub(crate) fn snapshot_memory_meta(
    sheet: &CharacterSheet,
    baseline_uids: &[u64],
    baseline_origins: &[u64],
) -> Vec<MemoryHistoryMeta> {
    (0..sheet.memories().len())
        .map(|i| {
            let raw_object_json = sheet
                .memory_raw_object_json(i)
                .and_then(sanitize_raw_object_to_arc_str)
                .filter(|s| s.len() <= MAX_RAW_MEMORY_OBJECT_JSON_BYTES);
            let html_preservation = sheet.memory_html_preservation(i).map(Arc::new);
            MemoryHistoryMeta {
                source_index: Some(i),
                memory_uid: baseline_uids.get(i).copied().unwrap_or(0),
                origin_uid: baseline_origins.get(i).copied().unwrap_or(0),
                raw_object_json,
                html_preservation,
            }
        })
        .collect()
}

pub(crate) fn snapshot_sub_icon_meta(
    sheet: &CharacterSheet,
    baseline_uids: &[u64],
) -> Vec<SubIconHistoryMeta> {
    (0..sheet.sub_icons().len())
        .map(|i| {
            let raw_object_json = sheet
                .sub_icon_raw_object_json(i)
                .and_then(sanitize_raw_object_to_arc_str);
            let restorable_legacy_label = sheet.sub_icons().get(i).and_then(|icon| {
                validate_additional_icon_label(&icon.label)
                    .is_err()
                    .then(|| Arc::from(icon.label.as_str()))
            });
            SubIconHistoryMeta {
                source_index: Some(i),
                sub_icon_uid: baseline_uids.get(i).copied().unwrap_or(0),
                raw_object_json,
                restorable_legacy_label,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Stage 1: Export `SSSE-DRAFT-2` lines
// ---------------------------------------------------------------------------

pub(crate) fn emit_memory_recovery_lines(
    lines: &mut Vec<String>,
    baseline: &CharacterSheet,
    memories: &[MemoryRecord],
    memory_meta: &[MemoryHistoryMeta],
) {
    lines.push(format!("memories.count={}", memories.len()));
    for (idx, m) in memories.iter().enumerate() {
        let meta = memory_meta.get(idx);
        let src_idx = meta.and_then(|mt| mt.source_index);
        let src_str = src_idx.map_or_else(|| "null".to_owned(), |i| i.to_string());
        lines.push(format!("memory.{idx}.source_index={src_str}"));
        lines.push(format!("memory.{idx}.placeholder={}", m.is_placeholder));
        lines.push(format!("memory.{idx}.id={}", encode_recovery_str(&m.id)));
        lines.push(format!(
            "memory.{idx}.title={}",
            encode_recovery_str(&m.title)
        ));
        lines.push(format!(
            "memory.{idx}.summary={}",
            encode_recovery_str(&m.summary)
        ));
        lines.push(format!(
            "memory.{idx}.location={}",
            encode_recovery_str(&m.location)
        ));
        lines.push(format!(
            "memory.{idx}.intent={}",
            encode_recovery_str(&m.intent)
        ));
        lines.push(format!(
            "memory.{idx}.outcome={}",
            encode_recovery_str(&m.outcome)
        ));
        lines.push(format!("memory.{idx}.tags.count={}", m.tags.len()));
        for (t_idx, tag) in m.tags.iter().enumerate() {
            lines.push(format!(
                "memory.{idx}.tag.{t_idx}={}",
                encode_recovery_str(tag)
            ));
        }
        if src_idx.is_none()
            && let Some(raw_obj) = meta.and_then(|mt| mt.raw_object_json.as_deref())
        {
            lines.push(format!(
                "memory.{idx}.raw_object_json={}",
                encode_recovery_str(raw_obj)
            ));
        }
        let baseline_lacks_html_li =
            src_idx.is_some_and(|si| baseline.memories()[si].html_li_span.is_none());
        if !m.is_placeholder
            && (src_idx.is_none() || baseline_lacks_html_li)
            && let Some(pres) = meta.and_then(|mt| mt.html_preservation.as_deref())
        {
            let enc = match pres.tag_encoding {
                MemoryTagEncoding::Pipe => "pipe",
                MemoryTagEncoding::Json => "json",
            };
            lines.push(format!("memory.{idx}.tag_encoding={enc}"));
            lines.push(format!(
                "memory.{idx}.extra_attrs.count={}",
                pres.extra_attrs.len()
            ));
            for (k, (name, value)) in pres.extra_attrs.iter().enumerate() {
                lines.push(format!(
                    "memory.{idx}.extra_attr.{k}.name={}",
                    encode_recovery_str(name)
                ));
                lines.push(format!(
                    "memory.{idx}.extra_attr.{k}.value={}",
                    encode_recovery_str(value)
                ));
            }
        }
    }
}

pub(crate) fn emit_voice_recovery_lines(
    lines: &mut Vec<String>,
    voice: &VoiceState,
    voice_empty_kind: Option<VoiceEmptyKind>,
    voice_editable: bool,
) {
    if voice_editable {
        match voice {
            VoiceState::Absent => lines.push("voice.state=absent".to_owned()),
            VoiceState::Empty => {
                lines.push("voice.state=empty".to_owned());
                if let Some(kind) = voice_empty_kind {
                    let kind_str = match kind {
                        VoiceEmptyKind::Null => "null",
                        VoiceEmptyKind::EmptyString => "empty_string",
                    };
                    lines.push(format!("voice.empty_kind={kind_str}"));
                }
            }
            VoiceState::Set(id) => {
                lines.push("voice.state=present".to_owned());
                lines.push(format!("voice.id={}", encode_recovery_str(id)));
            }
        }
    }
}

pub(crate) fn emit_sub_icon_recovery_lines(
    lines: &mut Vec<String>,
    sub_icons: &[SubIconInfo],
    has_sub_icons_key: bool,
    sub_icons_editable: bool,
    sub_icon_meta: &[SubIconHistoryMeta],
) {
    if sub_icons_editable {
        if !has_sub_icons_key {
            lines.push("sub_icons.present=false".to_owned());
            lines.push("sub_icons.count=0".to_owned());
        } else {
            lines.push("sub_icons.present=true".to_owned());
            lines.push(format!("sub_icons.count={}", sub_icons.len()));
            for (idx, icon) in sub_icons.iter().enumerate() {
                let meta = sub_icon_meta.get(idx);
                let src_idx = meta.and_then(|m| m.source_index);
                let src_str = src_idx.map_or_else(|| "null".to_owned(), |i| i.to_string());
                lines.push(format!("sub_icon.{idx}.source_index={src_str}"));
                lines.push(format!(
                    "sub_icon.{idx}.label={}",
                    encode_recovery_str(&icon.label)
                ));
                lines.push(format!(
                    "sub_icon.{idx}.data_uri={}",
                    encode_recovery_str(&icon.data_uri)
                ));
                if src_idx.is_none()
                    && let Some(raw_obj) = meta.and_then(|m| m.raw_object_json.as_deref())
                {
                    lines.push(format!(
                        "sub_icon.{idx}.raw_object_json={}",
                        encode_recovery_str(raw_obj)
                    ));
                } else if src_idx.is_some()
                    && validate_additional_icon_label(&icon.label).is_err()
                    && meta.and_then(|m| m.restorable_legacy_label.as_deref())
                        == Some(icon.label.as_str())
                {
                    lines.push(format!("sub_icon.{idx}.legacy_label_restore=true"));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stage 2: Strict parsing & pre-allocation bounds validation (`AUD-86` / `AUD-135`)
// ---------------------------------------------------------------------------

fn take<'a>(map: &mut BTreeMap<&str, &'a str>, key: &str) -> Result<&'a str, AppError> {
    map.remove(key)
        .ok_or_else(|| AppError::Io(format!("missing recovery draft key: {key}")))
}

fn parse_optional_source_index(
    raw: &str,
    baseline_len: usize,
    seen: &mut HashSet<usize>,
    label: &str,
) -> Result<Option<usize>, AppError> {
    if raw == "null" {
        return Ok(None);
    }
    let idx: usize = raw
        .parse()
        .map_err(|_| AppError::Io(format!("invalid {label} source_index '{raw}'")))?;
    if idx >= baseline_len {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovery {label} source_index ({idx}) out of baseline range ({baseline_len})"
        ))));
    }
    if !seen.insert(idx) {
        return Err(AppError::Io(format!(
            "duplicate recovery {label} source_index ({idx})"
        )));
    }
    Ok(Some(idx))
}

/// Parsed `memories.*` recovery payload result (`AUD-143`).
pub(crate) struct ParsedMemories {
    pub(crate) records: Vec<MemoryRecord>,
    pub(crate) sources: Vec<Option<usize>>,
    pub(crate) raw_objects: Vec<Option<Arc<str>>>,
    pub(crate) html_preservations: Vec<Option<Arc<MemoryHtmlPreservation>>>,
}

fn parse_memory_html_preservation_lines(
    kv: &mut BTreeMap<&str, &str>,
    idx: usize,
) -> Result<Option<Arc<MemoryHtmlPreservation>>, AppError> {
    let enc_key = format!("memory.{idx}.tag_encoding");
    let count_key = format!("memory.{idx}.extra_attrs.count");
    let extra_prefix = format!("memory.{idx}.extra_attr.");

    let Some(enc_raw) = kv.remove(enc_key.as_str()) else {
        if kv.contains_key(count_key.as_str())
            || kv.keys().any(|k| k.starts_with(extra_prefix.as_str()))
        {
            return Err(AppError::Io(format!(
                "recovery memory.{idx} has stray extra_attr keys without tag_encoding"
            )));
        }
        return Ok(None);
    };
    let tag_encoding = match enc_raw {
        "pipe" => MemoryTagEncoding::Pipe,
        "json" => MemoryTagEncoding::Json,
        other => {
            return Err(AppError::Io(format!(
                "invalid recovery memory.{idx}.tag_encoding '{other}'"
            )));
        }
    };
    let extra_count: usize = take(kv, &count_key)?
        .parse()
        .map_err(|_| AppError::Io(format!("invalid recovery memory.{idx}.extra_attrs.count")))?;
    // AUD-86 / AUD-143: Bound before allocation.
    if extra_count > MAX_MEMORY_EXTRA_ATTRS || extra_count > kv.len() {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovery memory.{idx}.extra_attrs.count ({extra_count}) exceeds allowed maximum ({MAX_MEMORY_EXTRA_ATTRS})"
        ))));
    }
    let mut extra_attrs = Vec::with_capacity(extra_count);
    for k in 0..extra_count {
        let name = decode_recovery_json_string(take(kv, &format!("{extra_prefix}{k}.name"))?)?;
        let value = decode_recovery_json_string(take(kv, &format!("{extra_prefix}{k}.value"))?)?;
        extra_attrs.push((name, value));
    }
    let pres = MemoryHtmlPreservation {
        tag_encoding,
        extra_attrs,
    };
    validate_memory_html_preservation(&pres)?;
    Ok(Some(Arc::new(pres)))
}

pub(crate) fn parse_memory_recovery_lines(
    kv: &mut BTreeMap<&str, &str>,
    baseline: &CharacterSheet,
) -> Result<ParsedMemories, AppError> {
    let base_len = baseline.memories().len();
    let max_allowed = MAX_MEMORIES.max(base_len);
    let memories_count: usize = take(kv, "memories.count")?
        .parse()
        .map_err(|_| AppError::Io("invalid memories.count in recovery draft".to_owned()))?;
    // AUD-86 / AUD-135: Validate against max capacity (15, or existing over-limit baseline)
    // AND remaining payload entries BEFORE allocation.
    if memories_count > max_allowed || memories_count > kv.len() {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovery memories.count ({memories_count}) exceeds allowed maximum ({max_allowed})"
        ))));
    }

    let mut parsed_memories = Vec::with_capacity(memories_count);
    let mut parsed_sources: Vec<Option<usize>> = Vec::with_capacity(memories_count);
    let mut parsed_raws: Vec<Option<Arc<str>>> = Vec::with_capacity(memories_count);
    let mut parsed_html_pres: Vec<Option<Arc<MemoryHtmlPreservation>>> =
        Vec::with_capacity(memories_count);
    let mut seen_sources = HashSet::new();
    let mut seen_normal_ids = HashSet::new();
    let mut present_source_keys = 0usize;

    for idx in 0..memories_count {
        let src_key = format!("memory.{idx}.source_index");
        let src_idx = if let Some(raw_src) = kv.remove(src_key.as_str()) {
            present_source_keys += 1;
            parse_optional_source_index(raw_src, base_len, &mut seen_sources, "memory")?
        } else {
            None
        };
        let is_placeholder = parse_recovery_bool(take(kv, &format!("memory.{idx}.placeholder"))?)?;
        let id = decode_recovery_json_string(take(kv, &format!("memory.{idx}.id"))?)?;
        if !is_placeholder {
            if id.trim().is_empty() {
                return Err(AppError::Io(format!(
                    "recovery normal memory.{idx}.id must not be empty"
                )));
            }
            if !seen_normal_ids.insert(id.clone()) {
                return Err(AppError::Io(format!(
                    "duplicate recovery normal memory id '{id}'"
                )));
            }
        }
        // AUD-142: Verify reference integrity when `source_index` points to a baseline entry.
        if let Some(si) = src_idx {
            let base_rec = &baseline.memories()[si].record;
            if base_rec.is_placeholder != is_placeholder {
                return Err(AppError::Io(format!(
                    "recovery memory.{idx}.source_index ({si}) placeholder state mismatches baseline"
                )));
            }
            if !is_placeholder && base_rec.id != id {
                return Err(AppError::Io(format!(
                    "recovery memory.{idx}.source_index ({si}) id '{id}' mismatches baseline id '{}'",
                    base_rec.id
                )));
            }
        }
        let title = decode_recovery_json_string(take(kv, &format!("memory.{idx}.title"))?)?;
        let summary = decode_recovery_json_string(take(kv, &format!("memory.{idx}.summary"))?)?;
        let location = decode_recovery_json_string(take(kv, &format!("memory.{idx}.location"))?)?;
        let intent = decode_recovery_json_string(take(kv, &format!("memory.{idx}.intent"))?)?;
        let outcome = decode_recovery_json_string(take(kv, &format!("memory.{idx}.outcome"))?)?;
        let tags_count: usize = take(kv, &format!("memory.{idx}.tags.count"))?
            .parse()
            .map_err(|_| AppError::Io(format!("invalid memory.{idx}.tags.count")))?;
        // AUD-86: Bound tags_count by actual remaining payload keys BEFORE allocation.
        if tags_count > kv.len() {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovery memory.{idx}.tags.count ({tags_count}) exceeds payload entries"
            ))));
        }
        let mut tags = Vec::with_capacity(tags_count);
        for t_idx in 0..tags_count {
            let tag = decode_recovery_json_string(take(kv, &format!("memory.{idx}.tag.{t_idx}"))?)?;
            tags.push(tag);
        }
        if is_placeholder
            && (!id.is_empty()
                || !title.is_empty()
                || !summary.is_empty()
                || !location.is_empty()
                || !intent.is_empty()
                || !outcome.is_empty()
                || !tags.is_empty())
        {
            return Err(AppError::Io(format!(
                "recovery placeholder memory.{idx} must have empty fields and tags"
            )));
        }
        let record = MemoryRecord {
            id,
            title,
            summary,
            location,
            intent,
            outcome,
            tags,
            is_placeholder,
        };

        let raw_obj_key = format!("memory.{idx}.raw_object_json");
        let raw_object_json: Option<Arc<str>> =
            if let Some(encoded_raw) = kv.remove(raw_obj_key.as_str()) {
                Some(Arc::from(decode_recovery_json_string(encoded_raw)?))
            } else {
                None
            };
        let html_pres = parse_memory_html_preservation_lines(kv, idx)?;

        if let Some(si) = src_idx {
            if raw_object_json.is_some() {
                return Err(AppError::Io(format!(
                    "recovery memory.{idx}.raw_object_json is invalid when source_index is {si}"
                )));
            }
            if html_pres.is_some() && baseline.memories()[si].html_li_span.is_some() {
                return Err(AppError::Io(format!(
                    "recovery memory.{idx} HTML preservation is invalid when baseline slot {si} already has HTML <li>"
                )));
            }
        } else {
            if let Some(ref raw_obj) = raw_object_json {
                let parsed_raw = validate_raw_memory_object_json(raw_obj.as_bytes())?;
                if parsed_raw != record {
                    return Err(AppError::Io(format!(
                        "recovery memory.{idx}.raw_object_json mismatches parsed memory record"
                    )));
                }
            }
            if is_placeholder && html_pres.is_some() {
                return Err(AppError::Io(format!(
                    "recovery placeholder memory.{idx} must not carry HTML preservation"
                )));
            }
        }

        parsed_memories.push(record);
        parsed_sources.push(src_idx);
        parsed_raws.push(raw_object_json);
        parsed_html_pres.push(html_pres);
    }

    // AUD-142: Reject partially omitted `memory.*.source_index`.
    if present_source_keys > 0 && present_source_keys < memories_count {
        return Err(AppError::Io(format!(
            "recovery draft partially omitted memory.*.source_index ({present_source_keys}/{memories_count})"
        )));
    }

    // Legacy compatibility: when NO `memory.*.source_index` key appeared at all, infer
    // `source_index` deterministically by normal ID or unused placeholder slot.
    if present_source_keys == 0 {
        let mut used = vec![false; base_len];
        for (idx, rec) in parsed_memories.iter().enumerate() {
            let found = baseline.memories().iter().enumerate().position(|(bi, be)| {
                if used[bi] {
                    return false;
                }
                if rec.is_placeholder {
                    be.record.is_placeholder
                } else {
                    !be.record.is_placeholder && be.record.id == rec.id
                }
            });
            if let Some(bi) = found {
                used[bi] = true;
                parsed_sources[idx] = Some(bi);
            }
        }
    }

    Ok(ParsedMemories {
        records: parsed_memories,
        sources: parsed_sources,
        raw_objects: parsed_raws,
        html_preservations: parsed_html_pres,
    })
}

/// Returns `Ok(None)` when legacy payload omits `voice.*` (meaning: inherit baseline).
pub(crate) fn parse_voice_recovery_lines(
    kv: &mut BTreeMap<&str, &str>,
    baseline: &CharacterSheet,
) -> Result<Option<(VoiceState, Option<VoiceEmptyKind>)>, AppError> {
    let Some(state) = kv.remove("voice.state") else {
        if kv.contains_key("voice.id") || kv.contains_key("voice.empty_kind") {
            return Err(AppError::Io(
                "recovery draft contains stray voice keys without voice.state".to_owned(),
            ));
        }
        return Ok(None);
    };
    match state {
        "absent" => {
            if kv.contains_key("voice.id") || kv.contains_key("voice.empty_kind") {
                return Err(AppError::Io(
                    "recovery draft contradicts voice.state=absent with extra voice keys"
                        .to_owned(),
                ));
            }
            Ok(Some((VoiceState::Absent, None)))
        }
        "empty" => {
            if kv.contains_key("voice.id") {
                return Err(AppError::Io(
                    "recovery draft contradicts voice.state=empty with voice.id".to_owned(),
                ));
            }
            let empty_kind = match kv.remove("voice.empty_kind") {
                Some("null") => Some(VoiceEmptyKind::Null),
                Some("empty_string") => Some(VoiceEmptyKind::EmptyString),
                Some(other) => {
                    return Err(AppError::Io(format!(
                        "invalid recovery voice.empty_kind '{other}'"
                    )));
                }
                None => {
                    // Older draft without `voice.empty_kind`: accept only when baseline itself is Empty.
                    if baseline.voice_state() == &VoiceState::Empty {
                        baseline.voice_empty_kind()
                    } else {
                        return Err(AppError::Io(
                            "recovery draft voice.state=empty is missing required voice.empty_kind"
                                .to_owned(),
                        ));
                    }
                }
            };
            Ok(Some((VoiceState::Empty, empty_kind)))
        }
        "present" => {
            if kv.contains_key("voice.empty_kind") {
                return Err(AppError::Io(
                    "recovery draft contradicts voice.state=present with voice.empty_kind"
                        .to_owned(),
                ));
            }
            let id = decode_recovery_json_string(take(kv, "voice.id")?)?;
            if id.trim().is_empty() {
                return Err(AppError::Io(
                    "recovery voice.id must not be empty when voice.state=present".to_owned(),
                ));
            }
            Ok(Some((VoiceState::Set(id), None)))
        }
        other => Err(AppError::Io(format!(
            "invalid recovery voice.state '{other}'"
        ))),
    }
}

/// Parsed `sub_icons.*` recovery payload result.
pub(crate) struct ParsedSubIcons {
    pub(crate) has_key: bool,
    pub(crate) icons: Vec<SubIconInfo>,
    pub(crate) sources: Vec<Option<usize>>,
    pub(crate) raw_objects: Vec<Option<Arc<str>>>,
    pub(crate) legacy_label_restores: Vec<bool>,
}

/// Returns `Ok(None)` when legacy payload omits `sub_icons.*` (meaning: inherit baseline).
pub(crate) fn parse_sub_icons_recovery_lines(
    kv: &mut BTreeMap<&str, &str>,
    baseline: &CharacterSheet,
) -> Result<Option<ParsedSubIcons>, AppError> {
    let Some(raw_present) = kv.remove("sub_icons.present") else {
        if kv.contains_key("sub_icons.count") || kv.keys().any(|k| k.starts_with("sub_icon.")) {
            return Err(AppError::Io(
                "recovery draft contains stray sub_icons keys without sub_icons.present".to_owned(),
            ));
        }
        return Ok(None);
    };
    let present = parse_recovery_bool(raw_present)?;
    let count: usize = take(kv, "sub_icons.count")?
        .parse()
        .map_err(|_| AppError::Io("invalid sub_icons.count in recovery draft".to_owned()))?;
    if !present {
        if count != 0 || kv.keys().any(|k| k.starts_with("sub_icon.")) {
            return Err(AppError::Io(
                "recovery draft contradicts sub_icons.present=false with non-empty entries"
                    .to_owned(),
            ));
        }
        return Ok(Some(ParsedSubIcons {
            has_key: false,
            icons: Vec::new(),
            sources: Vec::new(),
            raw_objects: Vec::new(),
            legacy_label_restores: Vec::new(),
        }));
    }
    if count > MAX_ADDITIONAL_ICONS || count > kv.len() {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovery sub_icons.count ({count}) exceeds allowed maximum ({MAX_ADDITIONAL_ICONS})"
        ))));
    }

    let base_len = baseline.sub_icons().len();
    let mut icons = Vec::with_capacity(count);
    let mut sources: Vec<Option<usize>> = Vec::with_capacity(count);
    let mut raw_objects: Vec<Option<Arc<str>>> = Vec::with_capacity(count);
    let mut legacy_label_restores: Vec<bool> = Vec::with_capacity(count);
    let mut seen_sources = HashSet::new();

    for idx in 0..count {
        // AUD-142: New-format `sub_icons.present=true` requires explicit `source_index` on every entry
        // (numeric baseline index or explicit `null` for new/replaced entries).
        let raw_src = take(kv, &format!("sub_icon.{idx}.source_index"))?;
        let src_idx =
            parse_optional_source_index(raw_src, base_len, &mut seen_sources, "sub_icon")?;
        let label = decode_recovery_json_string(take(kv, &format!("sub_icon.{idx}.label"))?)?;
        let data_uri = decode_recovery_json_string(take(kv, &format!("sub_icon.{idx}.data_uri"))?)?;
        validate_webp_data_uri(&data_uri)?;
        let raw_obj_key = format!("sub_icon.{idx}.raw_object_json");
        let raw_object_json: Option<Arc<str>> =
            if let Some(encoded_raw) = kv.remove(raw_obj_key.as_str()) {
                Some(Arc::from(decode_recovery_json_string(encoded_raw)?))
            } else {
                None
            };
        let legacy_key = format!("sub_icon.{idx}.legacy_label_restore");
        let legacy_label_restore = match kv.remove(legacy_key.as_str()) {
            Some("true") => true,
            Some(other) => {
                return Err(AppError::Io(format!(
                    "invalid recovery sub_icon.{idx}.legacy_label_restore '{other}' (only 'true' is allowed)"
                )));
            }
            None => false,
        };
        if legacy_label_restore {
            if src_idx.is_none() {
                return Err(AppError::Io(format!(
                    "recovery sub_icon.{idx}.legacy_label_restore is invalid when source_index is null"
                )));
            }
            validate_loadable_sub_icon_label(&label)?;
        }
        let mut preserved_unchanged = false;
        if let Some(si) = src_idx {
            // AUD-142: Existing reference MUST match baseline `data_uri` and MUST NOT carry `raw_object_json`.
            if baseline.sub_icons()[si].data_uri != data_uri {
                return Err(AppError::Io(format!(
                    "recovery sub_icon.{idx}.source_index ({si}) data_uri mismatches baseline"
                )));
            }
            if raw_object_json.is_some() {
                return Err(AppError::Io(format!(
                    "recovery sub_icon.{idx}.raw_object_json is invalid when source_index is {si}"
                )));
            }
        } else if let Some(ref raw_obj) = raw_object_json {
            let parsed_raw = validate_raw_sub_icon_object_json(raw_obj.as_bytes())?;
            if parsed_raw.label != label || parsed_raw.data_uri != data_uri {
                return Err(AppError::Io(format!(
                    "recovery sub_icon.{idx}.raw_object_json mismatches label or data_uri"
                )));
            }
            // AUD-144: `validate_raw_sub_icon_object_json` enforces load rules (`chars().count() <= 20`,
            // script-safe JSON, valid mime/dataUri). Existing blank or 11-emoji labels round-trip intact
            // without forcing new-input 20 UTF-16/non-blank validation during unchanged restoration.
            preserved_unchanged = true;
        }
        // Validate edited/new labels strictly while preserving untouched legacy/recovered labels verbatim.
        let untouched_existing = src_idx.is_some_and(|si| {
            baseline.sub_icons()[si].label == label && baseline.sub_icons()[si].data_uri == data_uri
        });
        if !untouched_existing && !preserved_unchanged && !legacy_label_restore {
            validate_additional_icon_label(&label)?;
        }
        icons.push(SubIconInfo { label, data_uri });
        sources.push(src_idx);
        raw_objects.push(raw_object_json);
        legacy_label_restores.push(legacy_label_restore);
    }

    Ok(Some(ParsedSubIcons {
        has_key: true,
        icons,
        sources,
        raw_objects,
        legacy_label_restores,
    }))
}

// ---------------------------------------------------------------------------
// Stage 3 & 4: Replay into `CharacterSheetDraft` & post-save `rebuild_draft`
// ---------------------------------------------------------------------------

pub(crate) struct MemoryReplayTarget<'a> {
    pub(crate) records: &'a [MemoryRecord],
    pub(crate) sources: &'a [Option<usize>],
    pub(crate) raw_objects: &'a [Option<Arc<str>>],
    pub(crate) html_preservations: &'a [Option<Arc<MemoryHtmlPreservation>>],
}

pub(crate) fn replay_memories_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target: &MemoryReplayTarget<'_>,
) -> Result<(), AppError> {
    let base_entries = baseline.memories();
    let unchanged = target.records.len() == base_entries.len()
        && target.records.iter().enumerate().all(|(i, rec)| {
            target.sources.get(i).copied().flatten() == Some(i) && base_entries[i].record == *rec
        });
    if unchanged {
        // Short-circuit so a read-only memories section NEVER blocks recovery/Undo of other sections.
        return Ok(());
    }

    let keep: HashSet<usize> = target.sources.iter().copied().flatten().collect();
    let mut working: Vec<(usize, MemoryRecord)> = base_entries
        .iter()
        .enumerate()
        .map(|(i, e)| (i, e.record.clone()))
        .collect();

    // 1. Remove unreferenced baseline entries (descending so indices stay stable).
    for bi in (0..base_entries.len()).rev() {
        if !keep.contains(&bi) {
            draft.remove_memory(baseline, bi)?;
            working.remove(bi);
        }
    }

    // 2. Insert/reorder/patch items into exact target positions.
    for (pos, target_rec) in target.records.iter().enumerate() {
        let matched_src = target.sources.get(pos).copied().flatten();
        let html_pres = target
            .html_preservations
            .get(pos)
            .and_then(|o| o.as_ref().map(|arc| arc.as_ref().clone()));
        if let Some(src_bi) = matched_src {
            let base_rec = &base_entries[src_bi].record;
            if base_rec.is_placeholder != target_rec.is_placeholder
                || (!target_rec.is_placeholder && base_rec.id != target_rec.id)
            {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "memory baseline index {src_bi} does not match target id '{}' / placeholder={}",
                    target_rec.id, target_rec.is_placeholder
                ))));
            }
            let cur_idx = working
                .iter()
                .position(|(bi, _)| *bi == src_bi)
                .ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "memory baseline index {src_bi} missing during replay"
                    )))
                })?;
            if cur_idx != pos {
                draft.move_memory(baseline, cur_idx, pos)?;
                let item = working.remove(cur_idx);
                working.insert(pos, item);
            }
            if !target_rec.is_placeholder {
                for field in ALL_MEM_FIELDS {
                    if working[pos].1.field_value(field) != target_rec.field_value(field) {
                        draft.set_memory_field(
                            baseline,
                            pos,
                            field,
                            target_rec.field_value(field).to_owned(),
                        )?;
                        working[pos]
                            .1
                            .set_field_value(field, target_rec.field_value(field).to_owned());
                    }
                }
                if working[pos].1.tags != target_rec.tags {
                    draft.set_memory_tags(baseline, pos, target_rec.tags.clone())?;
                    working[pos].1.tags = target_rec.tags.clone();
                }
                if base_entries[src_bi].html_li_span.is_none() && html_pres.is_some() {
                    draft.set_memory_html_preservation(baseline, pos, html_pres)?;
                }
            }
        } else if let Some(raw_obj) = target.raw_objects.get(pos).and_then(|o| o.as_deref()) {
            let end_pos = draft.add_preserved_memory(
                baseline,
                raw_obj.as_bytes().to_vec(),
                target_rec.clone(),
                html_pres,
            )?;
            if end_pos != pos {
                draft.move_memory(baseline, end_pos, pos)?;
            }
            working.insert(pos, (usize::MAX, target_rec.clone()));
        } else if target_rec.is_placeholder {
            let end_pos = draft.add_placeholder_memory(baseline)?;
            if end_pos != pos {
                draft.move_memory(baseline, end_pos, pos)?;
            }
            working.insert(pos, (usize::MAX, MemoryRecord::empty_placeholder()));
        } else {
            let end_pos = draft.add_normal_memory(baseline, target_rec.id.clone())?;
            for field in ALL_MEM_FIELDS {
                let val = target_rec.field_value(field);
                if !val.is_empty() {
                    draft.set_memory_field(baseline, end_pos, field, val.to_owned())?;
                }
            }
            if !target_rec.tags.is_empty() {
                draft.set_memory_tags(baseline, end_pos, target_rec.tags.clone())?;
            }
            if end_pos != pos {
                draft.move_memory(baseline, end_pos, pos)?;
            }
            if html_pres.is_some() {
                draft.set_memory_html_preservation(baseline, pos, html_pres)?;
            }
            working.insert(pos, (usize::MAX, target_rec.clone()));
        }
    }
    Ok(())
}

pub(crate) fn rebuild_memories_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_records: &[MemoryRecord],
    target_meta: &[MemoryHistoryMeta],
    baseline_memory_origins: &[u64],
) -> Result<Vec<MemoryHistoryMeta>, AppError> {
    let mut mapped_sources: Vec<Option<usize>> = Vec::with_capacity(target_records.len());
    let mut raw_objects: Vec<Option<Arc<str>>> = Vec::with_capacity(target_records.len());
    let mut html_preservations: Vec<Option<Arc<MemoryHtmlPreservation>>> =
        Vec::with_capacity(target_records.len());
    let mut used = HashSet::new();
    for (idx, meta) in target_meta.iter().enumerate() {
        // AUD-139: Match strictly by `origin_uid` (item origin, NOT UI slot `memory_uid`) AND
        // matching `(is_placeholder, id)` so recreated memories never inherit old baseline unknown attrs.
        let by_origin = if meta.origin_uid != 0 {
            baseline_memory_origins
                .iter()
                .position(|&u| u == meta.origin_uid)
                .filter(|si| {
                    let base_rec = &baseline.memories()[*si].record;
                    !used.contains(si)
                        && base_rec.is_placeholder == target_records[idx].is_placeholder
                        && (target_records[idx].is_placeholder
                            || base_rec.id == target_records[idx].id)
                })
        } else {
            None
        };
        if let Some(si) = by_origin {
            used.insert(si);
        }
        mapped_sources.push(by_origin);
        raw_objects.push(meta.raw_object_json.clone());
        html_preservations.push(meta.html_preservation.clone());
    }

    replay_memories_into_draft(
        baseline,
        draft,
        &MemoryReplayTarget {
            records: target_records,
            sources: &mapped_sources,
            raw_objects: &raw_objects,
            html_preservations: &html_preservations,
        },
    )?;

    Ok(target_meta
        .iter()
        .zip(mapped_sources)
        .enumerate()
        .map(|(idx, (m, si))| {
            let (raw_object_json, html_preservation) = if let Some(s) = si {
                let raw = baseline
                    .memory_raw_object_json(s)
                    .and_then(|b| {
                        patch_memory_raw_json_to_match(
                            b,
                            &baseline.memories()[s].record,
                            &target_records[idx],
                        )
                    })
                    .filter(|s| s.len() <= MAX_RAW_MEMORY_OBJECT_JSON_BYTES)
                    .or_else(|| {
                        m.raw_object_json
                            .clone()
                            .filter(|s| s.len() <= MAX_RAW_MEMORY_OBJECT_JSON_BYTES)
                    });
                let html = baseline
                    .memory_html_preservation(s)
                    .map(Arc::new)
                    .or_else(|| m.html_preservation.clone());
                (raw, html)
            } else {
                (
                    m.raw_object_json
                        .clone()
                        .filter(|s| s.len() <= MAX_RAW_MEMORY_OBJECT_JSON_BYTES),
                    m.html_preservation.clone(),
                )
            };
            MemoryHistoryMeta {
                source_index: si,
                memory_uid: m.memory_uid,
                origin_uid: m.origin_uid,
                raw_object_json,
                html_preservation,
            }
        })
        .collect())
}

pub(crate) fn replay_voice_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_voice: &VoiceState,
    target_empty_kind: Option<VoiceEmptyKind>,
) -> Result<(), AppError> {
    if target_voice == baseline.voice_state() && target_empty_kind == baseline.voice_empty_kind() {
        return Ok(());
    }
    match target_voice {
        VoiceState::Absent => draft.clear_voice_id(baseline)?,
        VoiceState::Set(id) => draft.set_voice_id(baseline, id.clone())?,
        VoiceState::Empty => {
            let kind = target_empty_kind.ok_or_else(|| {
                AppError::Core(CoreError::InvalidEdit(
                    "cannot restore voice.state=empty without exact empty kind (null vs empty_string)"
                        .to_owned(),
                ))
            })?;
            draft.restore_empty_voice_id(baseline, kind)?;
        }
    }
    Ok(())
}

pub(crate) struct SubIconReplayTarget<'a> {
    pub(crate) has_key: bool,
    pub(crate) icons: &'a [SubIconInfo],
    pub(crate) sources: &'a [Option<usize>],
    pub(crate) raw_objects: &'a [Option<Arc<str>>],
    pub(crate) legacy_label_restores: &'a [bool],
}

pub(crate) fn replay_sub_icons_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target: &SubIconReplayTarget<'_>,
) -> Result<(), AppError> {
    let base_icons = baseline.sub_icons();
    for (pos, icon) in target.icons.iter().enumerate() {
        if let Some(src_bi) = target.sources.get(pos).copied().flatten()
            && base_icons
                .get(src_bi)
                .is_none_or(|b| b.data_uri != icon.data_uri)
        {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "sub_icon baseline index {src_bi} data_uri does not match target"
            ))));
        }
    }
    let unchanged = target.has_key == baseline.has_sub_icons_key()
        && target.icons.len() == base_icons.len()
        && target.icons.iter().enumerate().all(|(i, icon)| {
            target.sources.get(i).copied().flatten() == Some(i) && base_icons[i] == *icon
        });
    if unchanged {
        // Short-circuit so a read-only subIcons section NEVER blocks recovery/Undo of other sections.
        return Ok(());
    }

    if !target.has_key {
        if base_icons.is_empty() {
            if baseline.has_sub_icons_key() {
                draft.set_sub_icons(baseline, Vec::new())?;
            }
            return Ok(());
        }
        for i in (0..base_icons.len()).rev() {
            draft.remove_sub_icon(baseline, i)?;
        }
        return Ok(());
    }

    // AUD-145: Preserve explicit empty `"subIcons": []` distinct from key omission.
    if target.icons.is_empty() {
        draft.restore_empty_sub_icons_array(baseline)?;
        return Ok(());
    }

    // 1. Remove unreferenced baseline entries (descending) to keep unknown JSON attrs on survivors.
    let keep: HashSet<usize> = target.sources.iter().copied().flatten().collect();
    let mut working: Vec<Option<usize>> = (0..base_icons.len()).map(Some).collect();
    for bi in (0..base_icons.len()).rev() {
        if !keep.contains(&bi) {
            draft.remove_sub_icon(baseline, bi)?;
            working.remove(bi);
        }
    }

    // 2. Reorder kept baseline items to their relative order in `target.sources`.
    let kept_target_order: Vec<usize> = target.sources.iter().copied().flatten().collect();
    if working.len() == kept_target_order.len() && !kept_target_order.is_empty() {
        let perm: Vec<usize> = kept_target_order
            .iter()
            .map(|src| {
                working
                    .iter()
                    .position(|w| *w == Some(*src))
                    .expect("kept source present")
            })
            .collect();
        let is_identity = perm.iter().enumerate().all(|(i, &p)| i == p);
        if !is_identity {
            draft.reorder_sub_icons(baseline, perm.clone())?;
            working = perm.into_iter().map(|p| working[p]).collect();
        }
    }

    // 3. Patch labels of kept baseline items in-place (preserves all unknown JSON keys).
    for (pos, icon) in target.icons.iter().enumerate() {
        if let Some(src_bi) = target.sources.get(pos).copied().flatten()
            && let Some(w_idx) = working.iter().position(|w| *w == Some(src_bi))
            && base_icons[src_bi].label != icon.label
        {
            if target
                .legacy_label_restores
                .get(pos)
                .copied()
                .unwrap_or(false)
            {
                draft.restore_sub_icon_label(baseline, w_idx, icon.label.clone())?;
            } else {
                draft.edit_sub_icon_label(baseline, w_idx, icon.label.clone())?;
            }
        }
    }

    // 4. Append new / preserved-raw entries and reorder into exact final positions.
    let mut slot_pos: Vec<usize> = Vec::with_capacity(target.icons.len());
    for (pos, icon) in target.icons.iter().enumerate() {
        if let Some(src_bi) = target.sources.get(pos).copied().flatten() {
            let w_idx = working
                .iter()
                .position(|w| *w == Some(src_bi))
                .expect("kept icon present");
            slot_pos.push(w_idx);
        } else if let Some(raw_obj) = target.raw_objects.get(pos).and_then(|o| o.as_deref()) {
            let appended = draft.add_preserved_sub_icon(
                baseline,
                raw_obj.as_bytes().to_vec(),
                Some(icon.label.clone()),
            )?;
            working.push(None);
            slot_pos.push(appended);
        } else {
            let appended = draft.add_sub_icon(baseline, icon.clone())?;
            working.push(None);
            slot_pos.push(appended);
        }
    }
    let is_final_identity = slot_pos.iter().enumerate().all(|(i, &p)| i == p);
    if !is_final_identity {
        draft.reorder_sub_icons(baseline, slot_pos)?;
    }

    Ok(())
}

pub(crate) fn rebuild_sub_icons_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_has_key: bool,
    target_icons: &[SubIconInfo],
    target_meta: &[SubIconHistoryMeta],
    baseline_sub_icon_uids: &[u64],
) -> Result<Vec<SubIconHistoryMeta>, AppError> {
    let mut mapped_sources: Vec<Option<usize>> = Vec::with_capacity(target_icons.len());
    let mut raw_objects: Vec<Option<Arc<str>>> = Vec::with_capacity(target_icons.len());
    let mut legacy_label_restores: Vec<bool> = Vec::with_capacity(target_icons.len());
    let mut used = HashSet::new();
    let mut seen_uids = HashSet::new();
    for (idx, meta) in target_meta.iter().enumerate() {
        if meta.sub_icon_uid != 0 && !seen_uids.insert(meta.sub_icon_uid) {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "追加アイコンUID {} が重複しているため復元できません。",
                meta.sub_icon_uid
            ))));
        }
        let by_uid = if meta.sub_icon_uid != 0 {
            baseline_sub_icon_uids
                .iter()
                .position(|&u| u == meta.sub_icon_uid)
                .filter(|si| {
                    !used.contains(si)
                        && baseline.sub_icons()[*si].data_uri == target_icons[idx].data_uri
                })
        } else {
            None
        };
        if let Some(si) = by_uid {
            used.insert(si);
        }
        mapped_sources.push(by_uid);
        raw_objects.push(meta.raw_object_json.clone());
        let is_legacy_restore = by_uid.is_some()
            && validate_additional_icon_label(&target_icons[idx].label).is_err()
            && meta.restorable_legacy_label.as_deref() == Some(target_icons[idx].label.as_str());
        legacy_label_restores.push(is_legacy_restore);
    }

    replay_sub_icons_into_draft(
        baseline,
        draft,
        &SubIconReplayTarget {
            has_key: target_has_key,
            icons: target_icons,
            sources: &mapped_sources,
            raw_objects: &raw_objects,
            legacy_label_restores: &legacy_label_restores,
        },
    )?;

    Ok(target_meta
        .iter()
        .zip(mapped_sources)
        .enumerate()
        .map(|(idx, (m, si))| {
            let raw_object_json = if let Some(s) = si {
                baseline
                    .sub_icon_raw_object_json(s)
                    .and_then(|b| sanitize_json_object_for_script(b).ok())
                    .and_then(|sanitized| {
                        let target_lbl = &target_icons[idx].label;
                        if target_lbl != &baseline.sub_icons()[s].label {
                            patch_sub_icon_label_in_object(&sanitized, target_lbl)
                                .ok()
                                .and_then(|p| String::from_utf8(p).ok())
                        } else {
                            String::from_utf8(sanitized).ok()
                        }
                    })
                    .map(|s| Arc::from(s.as_str()))
                    .or_else(|| m.raw_object_json.clone())
            } else {
                m.raw_object_json.clone()
            };
            let restorable_legacy_label = m.restorable_legacy_label.clone().or_else(|| {
                si.and_then(|s| baseline.sub_icons().get(s))
                    .and_then(|icon| {
                        validate_additional_icon_label(&icon.label)
                            .is_err()
                            .then(|| Arc::from(icon.label.as_str()))
                    })
            });
            SubIconHistoryMeta {
                source_index: si,
                sub_icon_uid: m.sub_icon_uid,
                raw_object_json,
                restorable_legacy_label,
            }
        })
        .collect())
}
