// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Variable-length `memories` (0..=15), `voiceId`, and `subIcons` (0..=8) history tracking,
//! post-save draft reconstruction, and 4-stage backward-compatible `SSSE-DRAFT-2` recovery
//! helpers for [`crate::Session`] (`R4-G4a` / `AUD-135`).
//!
//! Ephemeral `memory_uid` / `sub_icon_uid` identifiers stay strictly in-memory and are NEVER
//! serialized to HTML, JSON, or `SSSE-DRAFT-2`.

use std::collections::{BTreeMap, HashSet};

use sheet_core::{
    CharacterSheet, CharacterSheetDraft, CoreError, MAX_ADDITIONAL_ICONS, MAX_MEMORIES,
    MemoryField, MemoryRecord, SubIconInfo, VoiceState, validate_additional_icon_label,
    validate_webp_data_uri,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemoryHistoryMeta {
    pub(crate) source_index: Option<usize>,
    pub(crate) memory_uid: u64,
}

/// Ephemeral per-additional-icon history metadata aligned with `SemanticState::sub_icons`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SubIconHistoryMeta {
    pub(crate) source_index: Option<usize>,
    pub(crate) sub_icon_uid: u64,
}

pub(crate) fn snapshot_memory_meta(
    sheet: &CharacterSheet,
    baseline_uids: &[u64],
) -> Vec<MemoryHistoryMeta> {
    (0..sheet.memories().len())
        .map(|i| MemoryHistoryMeta {
            source_index: Some(i),
            memory_uid: baseline_uids.get(i).copied().unwrap_or(0),
        })
        .collect()
}

pub(crate) fn snapshot_sub_icon_meta(
    sheet: &CharacterSheet,
    baseline_uids: &[u64],
) -> Vec<SubIconHistoryMeta> {
    (0..sheet.sub_icons().len())
        .map(|i| SubIconHistoryMeta {
            source_index: Some(i),
            sub_icon_uid: baseline_uids.get(i).copied().unwrap_or(0),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Stage 1: Export `SSSE-DRAFT-2` lines
// ---------------------------------------------------------------------------

pub(crate) fn emit_memory_recovery_lines(
    lines: &mut Vec<String>,
    memories: &[MemoryRecord],
    memory_meta: &[MemoryHistoryMeta],
) {
    lines.push(format!("memories.count={}", memories.len()));
    for (idx, m) in memories.iter().enumerate() {
        let src_str = memory_meta
            .get(idx)
            .and_then(|meta| meta.source_index)
            .map_or_else(|| "null".to_owned(), |i| i.to_string());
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
    }
}

pub(crate) fn emit_voice_and_sub_icon_recovery_lines(
    lines: &mut Vec<String>,
    voice: &VoiceState,
    voice_editable: bool,
    sub_icons: &[SubIconInfo],
    has_sub_icons_key: bool,
    sub_icons_editable: bool,
    sub_icon_meta: &[SubIconHistoryMeta],
) {
    if voice_editable {
        match voice {
            VoiceState::Absent => lines.push("voice.state=absent".to_owned()),
            VoiceState::Empty => lines.push("voice.state=empty".to_owned()),
            VoiceState::Set(id) => {
                lines.push("voice.state=present".to_owned());
                lines.push(format!("voice.id={}", encode_recovery_str(id)));
            }
        }
    }

    if sub_icons_editable {
        if !has_sub_icons_key {
            lines.push("sub_icons.present=false".to_owned());
            lines.push("sub_icons.count=0".to_owned());
        } else {
            lines.push("sub_icons.present=true".to_owned());
            lines.push(format!("sub_icons.count={}", sub_icons.len()));
            for (idx, icon) in sub_icons.iter().enumerate() {
                let src_str = sub_icon_meta
                    .get(idx)
                    .and_then(|meta| meta.source_index)
                    .map_or_else(|| "null".to_owned(), |i| i.to_string());
                lines.push(format!("sub_icon.{idx}.source_index={src_str}"));
                lines.push(format!(
                    "sub_icon.{idx}.label={}",
                    encode_recovery_str(&icon.label)
                ));
                lines.push(format!(
                    "sub_icon.{idx}.data_uri={}",
                    encode_recovery_str(&icon.data_uri)
                ));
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

pub(crate) fn parse_memory_recovery_lines(
    kv: &mut BTreeMap<&str, &str>,
    baseline: &CharacterSheet,
) -> Result<(Vec<MemoryRecord>, Vec<Option<usize>>), AppError> {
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
    let mut seen_sources = HashSet::new();
    let mut seen_normal_ids = HashSet::new();
    let mut saw_any_source_key = false;

    for idx in 0..memories_count {
        let src_key = format!("memory.{idx}.source_index");
        let src_idx = if let Some(raw_src) = kv.remove(src_key.as_str()) {
            saw_any_source_key = true;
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
        parsed_memories.push(MemoryRecord {
            id,
            title,
            summary,
            location,
            intent,
            outcome,
            tags,
            is_placeholder,
        });
        parsed_sources.push(src_idx);
    }

    // Legacy compatibility: when NO `memory.*.source_index` key appeared at all, infer
    // `source_index` deterministically by normal ID or unused placeholder slot.
    if !saw_any_source_key {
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

    Ok((parsed_memories, parsed_sources))
}

/// Returns `Ok(None)` when legacy payload omits `voice.*` (meaning: inherit baseline).
pub(crate) fn parse_voice_recovery_lines(
    kv: &mut BTreeMap<&str, &str>,
) -> Result<Option<VoiceState>, AppError> {
    let Some(state) = kv.remove("voice.state") else {
        if kv.contains_key("voice.id") {
            return Err(AppError::Io(
                "recovery draft contains stray voice.id without voice.state".to_owned(),
            ));
        }
        return Ok(None);
    };
    match state {
        "absent" => {
            if kv.contains_key("voice.id") {
                return Err(AppError::Io(
                    "recovery draft contradicts voice.state=absent with voice.id".to_owned(),
                ));
            }
            Ok(Some(VoiceState::Absent))
        }
        "empty" => {
            if kv.contains_key("voice.id") {
                return Err(AppError::Io(
                    "recovery draft contradicts voice.state=empty with voice.id".to_owned(),
                ));
            }
            Ok(Some(VoiceState::Empty))
        }
        "present" => {
            let id = decode_recovery_json_string(take(kv, "voice.id")?)?;
            if id.trim().is_empty() {
                return Err(AppError::Io(
                    "recovery voice.id must not be empty when voice.state=present".to_owned(),
                ));
            }
            Ok(Some(VoiceState::Set(id)))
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
    let mut seen_sources = HashSet::new();

    for idx in 0..count {
        let src_key = format!("sub_icon.{idx}.source_index");
        let src_idx = if let Some(raw_src) = kv.remove(src_key.as_str()) {
            parse_optional_source_index(raw_src, base_len, &mut seen_sources, "sub_icon")?
        } else {
            None
        };
        let label = decode_recovery_json_string(take(kv, &format!("sub_icon.{idx}.label"))?)?;
        let data_uri = decode_recovery_json_string(take(kv, &format!("sub_icon.{idx}.data_uri"))?)?;
        validate_webp_data_uri(&data_uri)?;
        // Validate edited/new labels strictly while preserving untouched legacy labels verbatim.
        let untouched_existing = src_idx.is_some_and(|si| {
            baseline.sub_icons()[si].label == label && baseline.sub_icons()[si].data_uri == data_uri
        });
        if !untouched_existing {
            validate_additional_icon_label(&label)?;
        }
        icons.push(SubIconInfo { label, data_uri });
        sources.push(src_idx);
    }

    Ok(Some(ParsedSubIcons {
        has_key: true,
        icons,
        sources,
    }))
}

// ---------------------------------------------------------------------------
// Stage 3 & 4: Replay into `CharacterSheetDraft` & post-save `rebuild_draft`
// ---------------------------------------------------------------------------

pub(crate) fn replay_memories_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_records: &[MemoryRecord],
    target_sources: &[Option<usize>],
) -> Result<(), AppError> {
    let base_entries = baseline.memories();
    let unchanged = target_records.len() == base_entries.len()
        && target_records.iter().enumerate().all(|(i, rec)| {
            target_sources.get(i).copied().flatten() == Some(i) && base_entries[i].record == *rec
        });
    if unchanged {
        // Short-circuit so a read-only memories section NEVER blocks recovery/Undo of other sections.
        return Ok(());
    }

    // Build working list of `(Option<baseline_index>, MemoryRecord)`.
    let keep: HashSet<usize> = target_sources.iter().copied().flatten().collect();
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
    for (pos, target) in target_records.iter().enumerate() {
        let matched_src = target_sources.get(pos).copied().flatten();
        if let Some(src_bi) = matched_src {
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
            if working[pos].1.is_placeholder != target.is_placeholder {
                if target.is_placeholder {
                    draft.replace_memory_with_placeholder(baseline, pos)?;
                } else {
                    draft.convert_placeholder_to_normal(baseline, pos, target.id.clone())?;
                }
                working[pos].1 = MemoryRecord::new_normal(target.id.clone());
                if target.is_placeholder {
                    working[pos].1 = MemoryRecord::empty_placeholder();
                }
            }
            if !target.is_placeholder {
                for field in ALL_MEM_FIELDS {
                    if working[pos].1.field_value(field) != target.field_value(field) {
                        draft.set_memory_field(
                            baseline,
                            pos,
                            field,
                            target.field_value(field).to_owned(),
                        )?;
                        working[pos]
                            .1
                            .set_field_value(field, target.field_value(field).to_owned());
                    }
                }
                if working[pos].1.tags != target.tags {
                    draft.set_memory_tags(baseline, pos, target.tags.clone())?;
                    working[pos].1.tags = target.tags.clone();
                }
            }
        } else if target.is_placeholder {
            let end_pos = draft.add_placeholder_memory(baseline)?;
            if end_pos != pos {
                draft.move_memory(baseline, end_pos, pos)?;
            }
            working.insert(pos, (usize::MAX, MemoryRecord::empty_placeholder()));
        } else {
            let end_pos = draft.add_normal_memory(baseline, target.id.clone())?;
            for field in ALL_MEM_FIELDS {
                let val = target.field_value(field);
                if !val.is_empty() {
                    draft.set_memory_field(baseline, end_pos, field, val.to_owned())?;
                }
            }
            if !target.tags.is_empty() {
                draft.set_memory_tags(baseline, end_pos, target.tags.clone())?;
            }
            if end_pos != pos {
                draft.move_memory(baseline, end_pos, pos)?;
            }
            working.insert(pos, (usize::MAX, target.clone()));
        }
    }
    Ok(())
}

pub(crate) fn rebuild_memories_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_records: &[MemoryRecord],
    target_meta: &[MemoryHistoryMeta],
    baseline_memory_uids: &[u64],
) -> Result<Vec<MemoryHistoryMeta>, AppError> {
    let mut mapped_sources: Vec<Option<usize>> = Vec::with_capacity(target_records.len());
    let mut used = HashSet::new();
    for (idx, meta) in target_meta.iter().enumerate() {
        let by_uid = if meta.memory_uid != 0 {
            baseline_memory_uids
                .iter()
                .position(|&u| u == meta.memory_uid)
                .filter(|si| {
                    !used.contains(si)
                        && baseline.memories()[*si].record.is_placeholder
                            == target_records[idx].is_placeholder
                })
        } else {
            None
        };
        if let Some(si) = by_uid {
            used.insert(si);
        }
        mapped_sources.push(by_uid);
    }

    replay_memories_into_draft(baseline, draft, target_records, &mapped_sources)?;

    Ok(target_meta
        .iter()
        .zip(mapped_sources)
        .map(|(m, si)| MemoryHistoryMeta {
            source_index: si,
            memory_uid: m.memory_uid,
        })
        .collect())
}

pub(crate) fn replay_voice_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_voice: &VoiceState,
) -> Result<(), AppError> {
    if target_voice == baseline.voice_state() {
        return Ok(());
    }
    match target_voice {
        VoiceState::Absent => draft.clear_voice_id(baseline)?,
        VoiceState::Set(id) => draft.set_voice_id(baseline, id.clone())?,
        VoiceState::Empty => {
            return Err(AppError::Core(CoreError::InvalidEdit(
                "cannot recover voice.state=empty onto a baseline with a different voiceId state"
                    .to_owned(),
            )));
        }
    }
    Ok(())
}

pub(crate) fn replay_sub_icons_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_has_key: bool,
    target_icons: &[SubIconInfo],
    target_sources: &[Option<usize>],
) -> Result<(), AppError> {
    let base_icons = baseline.sub_icons();
    let unchanged = target_has_key == baseline.has_sub_icons_key()
        && target_icons.len() == base_icons.len()
        && target_icons.iter().enumerate().all(|(i, icon)| {
            target_sources.get(i).copied().flatten() == Some(i) && base_icons[i] == *icon
        });
    if unchanged {
        // Short-circuit so a read-only subIcons section NEVER blocks recovery/Undo of other sections.
        return Ok(());
    }

    if !target_has_key {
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

    // 1. Remove unreferenced baseline entries (descending) to keep unknown JSON attrs on survivors.
    let keep: HashSet<usize> = target_sources.iter().copied().flatten().collect();
    let mut working: Vec<Option<usize>> = (0..base_icons.len()).map(Some).collect();
    for bi in (0..base_icons.len()).rev() {
        if !keep.contains(&bi) {
            draft.remove_sub_icon(baseline, bi)?;
            working.remove(bi);
        }
    }

    // 2. Reorder kept baseline items to their relative order in `target_sources`.
    let kept_target_order: Vec<usize> = target_sources.iter().copied().flatten().collect();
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
    for (pos, icon) in target_icons.iter().enumerate() {
        if let Some(src_bi) = target_sources.get(pos).copied().flatten()
            && let Some(w_idx) = working.iter().position(|w| *w == Some(src_bi))
            && base_icons[src_bi].label != icon.label
        {
            draft.edit_sub_icon_label(baseline, w_idx, icon.label.clone())?;
        }
    }

    // 4. Append new entries and reorder into exact final positions.
    let mut slot_pos: Vec<usize> = Vec::with_capacity(target_icons.len());
    for (pos, icon) in target_icons.iter().enumerate() {
        if let Some(src_bi) = target_sources.get(pos).copied().flatten() {
            let w_idx = working
                .iter()
                .position(|w| *w == Some(src_bi))
                .expect("kept icon present");
            slot_pos.push(w_idx);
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

    // Edge case: explicit empty `subIcons: []` when baseline lacked `subIcons` is already no-op.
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
    let mut used = HashSet::new();
    for (idx, meta) in target_meta.iter().enumerate() {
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
    }

    replay_sub_icons_into_draft(
        baseline,
        draft,
        target_has_key,
        target_icons,
        &mapped_sources,
    )?;

    Ok(target_meta
        .iter()
        .zip(mapped_sources)
        .map(|(m, si)| SubIconHistoryMeta {
            source_index: si,
            sub_icon_uid: m.sub_icon_uid,
        })
        .collect())
}
