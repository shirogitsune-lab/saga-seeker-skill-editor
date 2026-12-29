// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Skill editing history, post-save draft reconstruction, and backward-compatible
//! `SSSE-DRAFT-2` serialization/recovery helpers for [`crate::Session`] (R4-G3a / AUD-107).

use std::collections::{BTreeMap, HashSet};

use sheet_core::{
    CharacterSheet, CharacterSheetDraft, CoreError, DefaultSkillRecord, SkillKind,
    bundled_default_skill_catalog,
};

use crate::AppError;
use crate::session::{
    SkillSnapshot, decode_recovery_opt_str, encode_recovery_opt_str, parse_skill_kind,
    skill_kind_to_str,
};

const EMPTY_SKILL_KEY: &str = "__ce2_empty_slot__";

/// Semantic skill operation recorded per slot for deterministic `SSSE-DRAFT-2` recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillOpKind {
    Unchanged,
    EditOriginal,
    EditEmpty,
    AddVacantOriginal,
    AddVacantDefault,
    ApplyDefault,
    ReplaceDefault,
    DeleteMiddleEmpty,
    PendingDefaultOriginal,
}

impl SkillOpKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::EditOriginal => "edit_original",
            Self::EditEmpty => "edit_empty",
            Self::AddVacantOriginal => "add_vacant_original",
            Self::AddVacantDefault => "add_vacant_default",
            Self::ApplyDefault => "apply_default",
            Self::ReplaceDefault => "replace_default",
            Self::DeleteMiddleEmpty => "delete_middle_empty",
            Self::PendingDefaultOriginal => "pending_default_original",
        }
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, AppError> {
        match raw {
            "unchanged" => Ok(Self::Unchanged),
            "edit_original" => Ok(Self::EditOriginal),
            "edit_empty" => Ok(Self::EditEmpty),
            "add_vacant_original" => Ok(Self::AddVacantOriginal),
            "add_vacant_default" => Ok(Self::AddVacantDefault),
            "apply_default" => Ok(Self::ApplyDefault),
            "replace_default" => Ok(Self::ReplaceDefault),
            "delete_middle_empty" => Ok(Self::DeleteMiddleEmpty),
            "pending_default_original" => Ok(Self::PendingDefaultOriginal),
            _ => Err(AppError::Io(format!(
                "invalid recovery skill op '{raw}'"
            ))),
        }
    }
}

/// Previous state captured before selecting an unpersisted pending catalog skill so canceling
/// pending selection restores the exact prior slot even after reload/recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingSkillBackup {
    pub(crate) was_vacant: bool,
    pub(crate) snapshot: Option<SkillSnapshot>,
    pub(crate) op: SkillOpKind,
    pub(crate) source_index: Option<usize>,
}

/// Per-slot metadata held alongside [`SkillSnapshot`] in `EditSnapshot` (outside `dirty()`
/// semantic equality so pending bookkeeping alone does not skew dirty detection).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkillHistoryMeta {
    pub(crate) source_index: Option<usize>,
    pub(crate) op: SkillOpKind,
    pub(crate) pending_default: Option<DefaultSkillRecord>,
    pub(crate) pending_prev: Option<Box<PendingSkillBackup>>,
}

impl SkillHistoryMeta {
    pub(crate) fn unchanged(source_index: usize) -> Self {
        Self {
            source_index: Some(source_index),
            op: SkillOpKind::Unchanged,
            pending_default: None,
            pending_prev: None,
        }
    }
}

pub(crate) fn normalize_newlines(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn snapshot_skills_from_baseline(
    baseline: &CharacterSheet,
) -> (Vec<SkillSnapshot>, Vec<SkillHistoryMeta>) {
    let mut snaps = Vec::with_capacity(baseline.skills().len());
    let mut metas = Vec::with_capacity(baseline.skills().len());
    for (idx, e) in baseline.skills().iter().enumerate() {
        snaps.push(SkillSnapshot {
            id: e.id.clone(),
            name: e.name.clone(),
            description: e.description.clone(),
            kind: e.classification.kind,
            skill_type: e.skill_type.clone(),
            key: e.key.clone(),
        });
        metas.push(SkillHistoryMeta::unchanged(idx));
    }
    (snaps, metas)
}

pub(crate) fn sync_skill_snapshot_from_draft(
    baseline: &CharacterSheet,
    draft: &CharacterSheetDraft,
    idx: usize,
) -> Option<SkillSnapshot> {
    if idx >= draft.skill_len(baseline) {
        return None;
    }
    Some(SkillSnapshot {
        id: draft.effective_skill_id(baseline, idx).map(str::to_owned),
        name: draft
            .effective_skill_name(baseline, idx)
            .map(str::to_owned),
        description: draft
            .effective_skill_description(baseline, idx)
            .map(str::to_owned),
        kind: draft.effective_skill_kind(baseline, idx)?,
        skill_type: draft
            .effective_skill_type(baseline, idx)
            .map(str::to_owned),
        key: draft.effective_skill_key(baseline, idx).map(str::to_owned),
    })
}

pub(crate) fn lookup_default_catalog_id(id: &str) -> Result<DefaultSkillRecord, AppError> {
    let catalog = bundled_default_skill_catalog()?;
    catalog.get_by_id(id).cloned().ok_or_else(|| {
        AppError::Core(CoreError::InvalidEdit(format!(
            "unknown default skill catalog id '{id}'"
        )))
    })
}

pub(crate) fn verify_exact_default_match(snap: &SkillSnapshot) -> Result<DefaultSkillRecord, AppError> {
    let id = snap.id.as_deref().ok_or_else(|| {
        AppError::Core(CoreError::InvalidEdit(
            "default skill is missing catalog id".to_owned(),
        ))
    })?;
    let record = lookup_default_catalog_id(id)?;
    let name_ok = snap.name.as_deref() == Some(record.name.as_str());
    let desc_ok = snap.description.as_deref() == Some(record.description.as_str());
    let type_ok = snap
        .skill_type
        .as_deref()
        .is_none_or(|t| t == record.skill_type.as_str());
    let key_ok = snap
        .key
        .as_deref()
        .is_none_or(|k| k == record.key.as_str());
    if !(name_ok && desc_ok && type_ok && key_ok) {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "skill '{id}' fields do not match bundled 96-entry default catalog"
        ))));
    }
    Ok(record)
}

pub(crate) fn emit_skill_recovery_lines(
    lines: &mut Vec<String>,
    baseline: &CharacterSheet,
    skills: &[SkillSnapshot],
    metas: &[SkillHistoryMeta],
) {
    let base_skills = baseline.skills();
    lines.push(format!("skills.count={}", skills.len()));
    for (idx, skill) in skills.iter().enumerate() {
        let meta = metas.get(idx);
        let src_idx = meta.and_then(|m| m.source_index);
        let repaired = src_idx
            .and_then(|si| base_skills.get(si))
            .is_some_and(|b| b.classification.needs_id_repair)
            && skill.kind == SkillKind::Original;
        lines.push(format!(
            "skill.{idx}.id={}",
            encode_recovery_opt_str(skill.id.as_deref())
        ));
        lines.push(format!(
            "skill.{idx}.kind={}",
            skill_kind_to_str(skill.kind)
        ));
        lines.push(format!(
            "skill.{idx}.name={}",
            encode_recovery_opt_str(skill.name.as_deref())
        ));
        lines.push(format!(
            "skill.{idx}.description={}",
            encode_recovery_opt_str(skill.description.as_deref())
        ));
        lines.push(format!("skill.{idx}.repaired={repaired}"));

        // Additive optional SSSE-DRAFT-2 keys (legacy checkpoints omit these safely).
        let src_str = match src_idx {
            Some(si) => si.to_string(),
            None => "null".to_owned(),
        };
        lines.push(format!("skill.{idx}.source_index={src_str}"));
        lines.push(format!(
            "skill.{idx}.skill_type={}",
            encode_recovery_opt_str(skill.skill_type.as_deref())
        ));
        lines.push(format!(
            "skill.{idx}.key={}",
            encode_recovery_opt_str(skill.key.as_deref())
        ));
        lines.push(format!(
            "skill.{idx}.op={}",
            meta.map_or("unchanged", |m| m.op.as_str())
        ));
        if let Some(pending) = meta.and_then(|m| m.pending_default.as_ref()) {
            lines.push(format!(
                "skill.{idx}.pending_default_id={}",
                encode_recovery_opt_str(Some(pending.id.as_str()))
            ));
            if let Some(prev) = meta.and_then(|m| m.pending_prev.as_deref()) {
                lines.push(format!(
                    "skill.{idx}.pending_prev.was_vacant={}",
                    prev.was_vacant
                ));
                lines.push(format!(
                    "skill.{idx}.pending_prev.op={}",
                    prev.op.as_str()
                ));
                let prev_src = match prev.source_index {
                    Some(si) => si.to_string(),
                    None => "null".to_owned(),
                };
                lines.push(format!("skill.{idx}.pending_prev.source_index={prev_src}"));
                if let Some(ps) = &prev.snapshot {
                    lines.push(format!(
                        "skill.{idx}.pending_prev.id={}",
                        encode_recovery_opt_str(ps.id.as_deref())
                    ));
                    lines.push(format!(
                        "skill.{idx}.pending_prev.kind={}",
                        skill_kind_to_str(ps.kind)
                    ));
                    lines.push(format!(
                        "skill.{idx}.pending_prev.name={}",
                        encode_recovery_opt_str(ps.name.as_deref())
                    ));
                    lines.push(format!(
                        "skill.{idx}.pending_prev.description={}",
                        encode_recovery_opt_str(ps.description.as_deref())
                    ));
                    lines.push(format!(
                        "skill.{idx}.pending_prev.skill_type={}",
                        encode_recovery_opt_str(ps.skill_type.as_deref())
                    ));
                    lines.push(format!(
                        "skill.{idx}.pending_prev.key={}",
                        encode_recovery_opt_str(ps.key.as_deref())
                    ));
                }
            }
        }
    }
}

pub(crate) fn parse_optional_skill_meta(
    kv: &mut BTreeMap<&str, &str>,
    idx: usize,
    snap: &SkillSnapshot,
    repaired: bool,
    baseline: &CharacterSheet,
) -> Result<(SkillHistoryMeta, bool), AppError> {
    let base_skills = baseline.skills();

    let raw_src = kv.remove(format!("skill.{idx}.source_index").as_str());
    let has_new_keys = raw_src.is_some();
    let source_index = match raw_src {
        Some("null") => None,
        Some(s) => Some(s.parse::<usize>().map_err(|_| {
            AppError::Io(format!("invalid skill.{idx}.source_index '{s}'"))
        })?),
        None => (idx < base_skills.len()).then_some(idx),
    };

    let skill_type_opt = match kv.remove(format!("skill.{idx}.skill_type").as_str()) {
        Some(raw) => Some(decode_recovery_opt_str(raw)?),
        None => None,
    };
    let key_opt = match kv.remove(format!("skill.{idx}.key").as_str()) {
        Some(raw) => Some(decode_recovery_opt_str(raw)?),
        None => None,
    };
    let _ = (skill_type_opt, key_opt);

    let op = match kv.remove(format!("skill.{idx}.op").as_str()) {
        Some(raw) => SkillOpKind::parse(raw)?,
        None => {
            // Legacy SSSE-DRAFT-2 inference when `skill.{idx}.op` is absent.
            match source_index.and_then(|si| base_skills.get(si)) {
                None => {
                    if snap.kind == SkillKind::Default {
                        SkillOpKind::AddVacantDefault
                    } else {
                        SkillOpKind::AddVacantOriginal
                    }
                }
                Some(base) => {
                    let changed = base.id != snap.id
                        || base.classification.kind != snap.kind
                        || base.name != snap.name
                        || base.description != snap.description;
                    if !changed {
                        SkillOpKind::Unchanged
                    } else if repaired
                        || matches!(
                            base.classification.kind,
                            SkillKind::Original | SkillKind::OriginalNeedsIdRepair
                        )
                    {
                        SkillOpKind::EditOriginal
                    } else if base.classification.kind == SkillKind::EmptySlot
                        && snap.kind == SkillKind::Original
                    {
                        SkillOpKind::EditEmpty
                    } else if snap.kind == SkillKind::Default {
                        SkillOpKind::ApplyDefault
                    } else if base.classification.kind == SkillKind::Default
                        && snap.kind == SkillKind::Original
                    {
                        SkillOpKind::ReplaceDefault
                    } else if snap.kind == SkillKind::EmptySlot {
                        SkillOpKind::DeleteMiddleEmpty
                    } else {
                        return Err(AppError::Core(CoreError::InvalidEdit(format!(
                            "cannot infer safe recovery op for skill {idx}"
                        ))));
                    }
                }
            }
        }
    };

    let pending_default = match kv.remove(format!("skill.{idx}.pending_default_id").as_str()) {
        Some(raw) => match decode_recovery_opt_str(raw)? {
            Some(id) => Some(lookup_default_catalog_id(&id)?),
            None => None,
        },
        None => None,
    };

    let pending_prev = match kv.remove(format!("skill.{idx}.pending_prev.was_vacant").as_str()) {
        Some(raw) => {
            let was_vacant = parse_bool_strict(raw)?;
            let prev_op_raw = kv
                .remove(format!("skill.{idx}.pending_prev.op").as_str())
                .ok_or_else(|| {
                    AppError::Io(format!("missing skill.{idx}.pending_prev.op"))
                })?;
            let prev_op = SkillOpKind::parse(prev_op_raw)?;
            let prev_src_raw = kv
                .remove(format!("skill.{idx}.pending_prev.source_index").as_str())
                .ok_or_else(|| {
                    AppError::Io(format!("missing skill.{idx}.pending_prev.source_index"))
                })?;
            let prev_src = match prev_src_raw {
                "null" => None,
                s => Some(s.parse::<usize>().map_err(|_| {
                    AppError::Io(format!(
                        "invalid skill.{idx}.pending_prev.source_index '{s}'"
                    ))
                })?),
            };
            let prev_snap = match kv.remove(format!("skill.{idx}.pending_prev.id").as_str()) {
                Some(id_raw) => {
                    let pid = decode_recovery_opt_str(id_raw)?;
                    let pkind = parse_skill_kind(
                        kv.remove(format!("skill.{idx}.pending_prev.kind").as_str())
                            .ok_or_else(|| {
                                AppError::Io(format!("missing skill.{idx}.pending_prev.kind"))
                            })?,
                    )?;
                    let pname = decode_recovery_opt_str(
                        kv.remove(format!("skill.{idx}.pending_prev.name").as_str())
                            .ok_or_else(|| {
                                AppError::Io(format!("missing skill.{idx}.pending_prev.name"))
                            })?,
                    )?;
                    let pdesc = decode_recovery_opt_str(
                        kv.remove(format!("skill.{idx}.pending_prev.description").as_str())
                            .ok_or_else(|| {
                                AppError::Io(format!(
                                    "missing skill.{idx}.pending_prev.description"
                                ))
                            })?,
                    )?;
                    let ptype = match kv
                        .remove(format!("skill.{idx}.pending_prev.skill_type").as_str())
                    {
                        Some(r) => decode_recovery_opt_str(r)?,
                        None => None,
                    };
                    let pkey = match kv.remove(format!("skill.{idx}.pending_prev.key").as_str()) {
                        Some(r) => decode_recovery_opt_str(r)?,
                        None => None,
                    };
                    Some(SkillSnapshot {
                        id: pid,
                        name: pname,
                        description: pdesc,
                        kind: pkind,
                        skill_type: ptype,
                        key: pkey,
                    })
                }
                None => None,
            };
            Some(Box::new(PendingSkillBackup {
                was_vacant,
                snapshot: prev_snap,
                op: prev_op,
                source_index: prev_src,
            }))
        }
        None => None,
    };

    Ok((
        SkillHistoryMeta {
            source_index,
            op,
            pending_default,
            pending_prev,
        },
        has_new_keys,
    ))
}

fn sk_numeric_id(snap: &SkillSnapshot) -> u64 {
    snap.id
        .as_deref()
        .and_then(|s| s.strip_prefix("sk"))
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(u64::MAX)
}

fn is_id_allocating_op(op: SkillOpKind, repaired: bool) -> bool {
    repaired
        || matches!(
            op,
            SkillOpKind::EditEmpty
                | SkillOpKind::ReplaceDefault
                | SkillOpKind::PendingDefaultOriginal
                | SkillOpKind::AddVacantOriginal
        )
}

/// Deterministically replays a target variable-count skill list and per-slot metadata into
/// `draft` against `baseline`, rejecting any invalid origin, `Unknown` mutation, catalog tamper,
/// or effective mismatch.
pub(crate) fn replay_skills_into_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    skills: &[SkillSnapshot],
    repaired_flags: &[bool],
    metas: &[SkillHistoryMeta],
) -> Result<(), AppError> {
    let base_skills = baseline.skills();
    let total_slots = base_skills.len() + baseline.vacant_skill_slot_count();
    if skills.len() > total_slots {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovery skill count ({}) exceeds total slots ({total_slots})",
            skills.len()
        ))));
    }

    // 1. Validate origin indices (in-bounds & unique) and protect `SkillKind::Unknown`.
    let mut seen_src: HashSet<usize> = HashSet::new();
    for (idx, meta) in metas.iter().enumerate() {
        if let Some(src) = meta.source_index {
            if src >= base_skills.len() {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "recovery skill {idx} source_index {src} out of range (baseline {})",
                    base_skills.len()
                ))));
            }
            if !seen_src.insert(src) {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "duplicate recovery source_index {src}"
                ))));
            }
            let base = &base_skills[src];
            if base.classification.kind == SkillKind::Unknown {
                let snap = &skills[idx];
                let unchanged = meta.op == SkillOpKind::Unchanged
                    && base.id == snap.id
                    && base.classification.kind == snap.kind
                    && base.name == snap.name
                    && base.description == snap.description
                    && snap
                        .skill_type
                        .as_deref()
                        .is_none_or(|t| base.skill_type.as_deref() == Some(t))
                    && snap
                        .key
                        .as_deref()
                        .is_none_or(|k| base.key.as_deref() == Some(k));
                if !unchanged {
                    return Err(AppError::Core(CoreError::InvalidEdit(format!(
                        "recovery attempted to modify unrecognized skill at baseline index {src}"
                    ))));
                }
            }
        }
        if let Some(pending) = &meta.pending_default {
            let verified = lookup_default_catalog_id(&pending.id)?;
            if &verified != pending {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "recovery pending catalog mismatch for skill {idx}"
                ))));
            }
        }
    }
    for (src, base) in base_skills.iter().enumerate() {
        if base.classification.kind == SkillKind::Unknown && !seen_src.contains(&src) {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovery attempted to delete unrecognized skill at baseline index {src}"
            ))));
        }
    }

    // 2. Partition surviving baseline origins vs tail-deleted baseline origins.
    let mut surviving_order: Vec<usize> = Vec::new();
    let mut deleted_origins: Vec<usize> = Vec::new();
    for src in 0..base_skills.len() {
        if seen_src.contains(&src) {
            surviving_order.push(src);
        } else {
            deleted_origins.push(src);
        }
    }
    if !deleted_origins.is_empty() {
        let mut perm = surviving_order.clone();
        perm.extend(deleted_origins.iter().copied());
        draft.reorder_skills(baseline, perm)?;
        for _ in 0..deleted_origins.len() {
            let last = draft.skill_len(baseline) - 1;
            draft.delete_skill(baseline, last)?;
        }
    }
    // `cur_slots` tracks which target index (or None for unedited baseline origin) lives at each
    // current draft position. Initially `cur_slots[pos]` holds baseline origin `surviving_order[pos]`.
    let mut cur_origins: Vec<Option<usize>> = surviving_order.into_iter().map(Some).collect();

    // 3. Apply edits on surviving baseline origins FIRST in ascending numeric `skN` order for
    //    ID-allocating ops so multi-slot ID allocations reproduce deterministically.
    let mut existing_targets: Vec<usize> = (0..skills.len())
        .filter(|&i| metas[i].source_index.is_some())
        .collect();
    existing_targets.sort_by_key(|&i| {
        let alloc = is_id_allocating_op(metas[i].op, repaired_flags[i]);
        (!alloc, sk_numeric_id(&skills[i]), i)
    });

    for t_idx in existing_targets {
        let meta = &metas[t_idx];
        let src = meta.source_index.expect("filtered Some");
        let cur_pos = cur_origins
            .iter()
            .position(|&o| o == Some(src))
            .expect("surviving origin present");
        let snap = &skills[t_idx];
        let repaired = repaired_flags[t_idx];

        match meta.op {
            SkillOpKind::Unchanged => {
                let base = &base_skills[src];
                if base.id != snap.id
                    || base.classification.kind != snap.kind
                    || base.name != snap.name
                    || base.description != snap.description
                {
                    return Err(AppError::Core(CoreError::InvalidEdit(format!(
                        "recovery skill {t_idx} marked unchanged but differs from baseline {src}"
                    ))));
                }
            }
            SkillOpKind::EditOriginal => {
                let name = snap.name.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered skill {t_idx} missing name"
                    )))
                })?;
                let desc = snap.description.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered skill {t_idx} missing description"
                    )))
                })?;
                draft.edit_original_skill(baseline, cur_pos, name, desc, repaired)?;
            }
            SkillOpKind::EditEmpty => {
                let name = snap.name.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered empty-slot edit {t_idx} missing name"
                    )))
                })?;
                let desc = snap.description.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered empty-slot edit {t_idx} missing description"
                    )))
                })?;
                draft.edit_empty_skill(baseline, cur_pos, name, desc)?;
            }
            SkillOpKind::ApplyDefault => {
                let record = verify_exact_default_match(snap)?;
                draft.apply_default_skill(baseline, cur_pos, record)?;
            }
            SkillOpKind::ReplaceDefault => {
                let name = snap.name.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered protected replacement {t_idx} missing name"
                    )))
                })?;
                let desc = snap.description.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered protected replacement {t_idx} missing description"
                    )))
                })?;
                draft.replace_default_skill_with_original(baseline, cur_pos, name, desc, true, true)?;
            }
            SkillOpKind::PendingDefaultOriginal => {
                let pending = meta.pending_default.as_ref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "pending_default_original skill {t_idx} is missing pending_default_id"
                    )))
                })?;
                let name = snap.name.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered pending original {t_idx} missing name"
                    )))
                })?;
                let desc = snap.description.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered pending original {t_idx} missing description"
                    )))
                })?;
                // Mirror the exact user transition (apply pending catalog default first, then
                // convert to original) so `next_unused_sk_id` observes the same active ID set
                // (e.g. reusing `sk1` when slot 0 originally held `sk1`).
                draft.apply_default_skill(baseline, cur_pos, pending.clone())?;
                draft.convert_pending_default_to_original(baseline, cur_pos, name, desc)?;
            }
            SkillOpKind::DeleteMiddleEmpty => {
                // Temporarily ensure slot is NOT at the tail (so delete_skill produces
                // MiddleDeleteToEmpty instead of popping the slot).
                let len = draft.skill_len(baseline);
                if len < 2 {
                    return Err(AppError::Core(CoreError::InvalidEdit(
                        "cannot middle-delete the sole remaining skill slot".to_owned(),
                    )));
                }
                if cur_pos == len - 1 {
                    let mut perm: Vec<usize> = (0..len).collect();
                    perm.swap(0, cur_pos);
                    draft.reorder_skills(baseline, perm)?;
                    cur_origins.swap(0, cur_pos);
                    draft.delete_skill(baseline, 0)?;
                } else {
                    draft.delete_skill(baseline, cur_pos)?;
                }
            }
            SkillOpKind::AddVacantOriginal | SkillOpKind::AddVacantDefault => {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "recovery skill {t_idx} has add_vacant op with non-null source_index"
                ))));
            }
        }
    }

    // 4. Append new vacant-slot items (source_index == None) in ascending numeric skN order.
    let mut new_targets: Vec<usize> = (0..skills.len())
        .filter(|&i| metas[i].source_index.is_none())
        .collect();
    new_targets.sort_by_key(|&i| {
        let is_orig = matches!(
            metas[i].op,
            SkillOpKind::AddVacantOriginal | SkillOpKind::PendingDefaultOriginal
        );
        (!is_orig, sk_numeric_id(&skills[i]), i)
    });
    let mut cur_new_map: Vec<(usize, usize)> = Vec::new(); // (target_idx, cur_pos)
    for t_idx in new_targets {
        let meta = &metas[t_idx];
        let snap = &skills[t_idx];
        let slot_idx = draft.skill_len(baseline);
        match meta.op {
            SkillOpKind::AddVacantOriginal | SkillOpKind::PendingDefaultOriginal => {
                let name = snap.name.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered vacant original {t_idx} missing name"
                    )))
                })?;
                let desc = snap.description.as_deref().ok_or_else(|| {
                    AppError::Core(CoreError::InvalidEdit(format!(
                        "recovered vacant original {t_idx} missing description"
                    )))
                })?;
                draft.add_vacant_original_skill(baseline, slot_idx, name, desc)?;
            }
            SkillOpKind::AddVacantDefault | SkillOpKind::ApplyDefault => {
                let record = verify_exact_default_match(snap)?;
                draft.apply_default_skill(baseline, slot_idx, record)?;
            }
            SkillOpKind::DeleteMiddleEmpty => {
                // Create a placeholder vacant original then middle-delete it (requires >= 2 slots).
                draft.add_vacant_original_skill(baseline, slot_idx, "tmp", "")?;
                let len = draft.skill_len(baseline);
                if len < 2 {
                    return Err(AppError::Core(CoreError::InvalidEdit(
                        "cannot middle-delete the sole remaining skill slot".to_owned(),
                    )));
                }
                let mut perm: Vec<usize> = (0..len).collect();
                perm.swap(0, slot_idx);
                draft.reorder_skills(baseline, perm)?;
                draft.delete_skill(baseline, 0)?;
                let mut restore: Vec<usize> = (0..len).collect();
                restore.swap(0, slot_idx);
                draft.reorder_skills(baseline, restore)?;
            }
            _ => {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "invalid recovery op {:?} for newly added skill {t_idx}",
                    meta.op
                ))));
            }
        }
        cur_origins.push(None);
        cur_new_map.push((t_idx, slot_idx));
    }

    // 5. Final reorder to match exact target indices.
    let final_len = draft.skill_len(baseline);
    if final_len != skills.len() {
        return Err(AppError::Core(CoreError::InvalidEdit(format!(
            "recovered skill length mismatch (expected {}, got {final_len})",
            skills.len()
        ))));
    }
    let mut final_perm: Vec<usize> = Vec::with_capacity(final_len);
    for t_idx in 0..final_len {
        let cur_pos = if let Some(src) = metas[t_idx].source_index {
            cur_origins
                .iter()
                .position(|&o| o == Some(src))
                .expect("origin present")
        } else {
            cur_new_map
                .iter()
                .find_map(|&(ti, cp)| (ti == t_idx).then_some(cp))
                .expect("new target present")
        };
        final_perm.push(cur_pos);
    }
    draft.reorder_skills(baseline, final_perm)?;

    // 6. Verify every slot matches target semantics strictly.
    for (idx, snap) in skills.iter().enumerate() {
        let eff_id = draft.effective_skill_id(baseline, idx);
        let eff_kind = draft.effective_skill_kind(baseline, idx);
        let eff_name = draft.effective_skill_name(baseline, idx);
        let eff_desc = draft.effective_skill_description(baseline, idx);
        let eff_key = draft.effective_skill_key(baseline, idx);
        if eff_id != snap.id.as_deref()
            || eff_kind != Some(snap.kind)
            || eff_name != snap.name.as_deref()
            || eff_desc != snap.description.as_deref()
        {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovered skill {idx} mismatch (expected {:?}/{:?}/{:?}, got {:?}/{:?}/{:?})",
                snap.id, snap.kind, snap.name, eff_id, eff_kind, eff_name
            ))));
        }
        if let Some(expected_key) = snap.key.as_deref()
            && expected_key == EMPTY_SKILL_KEY
            && eff_key != Some(EMPTY_SKILL_KEY)
        {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "recovered skill {idx} lost explicit empty key"
            ))));
        }
    }
    Ok(())
}

/// Reconstructs skill draft edits across an updated `VerifiedBaseline` for post-save Undo/Redo.
/// Strictly preserves `AUD-72`/`AUD-73`: reverting a saved ID repair back to
/// `OriginalNeedsIdRepair` or an empty/null/duplicate ID always fails with `InvalidEdit`.
pub(crate) fn rebuild_skills_draft(
    baseline: &CharacterSheet,
    draft: &mut CharacterSheetDraft,
    target_skills: &[SkillSnapshot],
) -> Result<(), AppError> {
    let base_skills = baseline.skills();
    let total_slots = base_skills.len() + baseline.vacant_skill_slot_count();
    if target_skills.len() > total_slots {
        return Err(AppError::Core(CoreError::InvalidEdit(
            "cannot rebuild skill draft exceeding available vacant slots".to_owned(),
        )));
    }

    // Fast path: identical length & identical ID/kind per slot (preserves exact AUD-72/73 behavior!).
    if target_skills.len() == base_skills.len() {
        let mut all_same_id_and_kind = true;
        for (idx, target) in target_skills.iter().enumerate() {
            let base = &base_skills[idx];
            // Never silently succeed when target ID or classification reverts a saved repair (AUD-72/73).
            if base.classification.kind == SkillKind::Original
                && target.kind == SkillKind::OriginalNeedsIdRepair
            {
                return Err(AppError::Core(CoreError::InvalidEdit(format!(
                    "cannot revert saved skill id/classification change at index {idx} across verified baseline"
                ))));
            }
            if base.id != target.id || base.classification.kind != target.kind {
                all_same_id_and_kind = false;
            }
        }
        if all_same_id_and_kind {
            for (idx, target) in target_skills.iter().enumerate() {
                let base = &base_skills[idx];
                if base.name != target.name || base.description != target.description {
                    draft.edit_original_skill(
                        baseline,
                        idx,
                        target.name.as_deref().unwrap_or(""),
                        target.description.as_deref().unwrap_or(""),
                        false,
                    )?;
                }
            }
            return Ok(());
        }
    }

    // Variable-count / post-save Undo reconstruction.
    // Pass 1..5 match unchanged slots first (so an unedited `OriginalNeedsIdRepair` elsewhere in
    // the sheet does not falsely trigger AUD-72), while Pass 5 strictly rejects any unmatched
    // `OriginalNeedsIdRepair` (reverting a saved ID repair) or unmatched `Unknown`.

    let mut used_base = vec![false; base_skills.len()];
    let mut matched_src: Vec<Option<usize>> = vec![None; target_skills.len()];
    let mut ops: Vec<SkillOpKind> = vec![SkillOpKind::Unchanged; target_skills.len()];

    // Pass 1: exact semantic match against unused baseline entries.
    for (ti, t) in target_skills.iter().enumerate() {
        if let Some(bi) = (0..base_skills.len()).find(|&bi| {
            !used_base[bi]
                && base_skills[bi].classification.kind == t.kind
                && base_skills[bi].id == t.id
                && base_skills[bi].name == t.name
                && base_skills[bi].description == t.description
                && base_skills[bi].skill_type == t.skill_type
                && base_skills[bi].key == t.key
        }) {
            used_base[bi] = true;
            matched_src[ti] = Some(bi);
            ops[ti] = SkillOpKind::Unchanged;
        }
    }
    // Pass 2: same-ID original edits.
    for (ti, t) in target_skills.iter().enumerate() {
        if matched_src[ti].is_some() || t.kind != SkillKind::Original {
            continue;
        }
        if let Some(bi) = (0..base_skills.len()).find(|&bi| {
            !used_base[bi]
                && base_skills[bi].classification.kind == SkillKind::Original
                && base_skills[bi].id == t.id
                && t.id.as_deref().is_some_and(|s| !s.is_empty())
        }) {
            used_base[bi] = true;
            matched_src[ti] = Some(bi);
            ops[ti] = SkillOpKind::EditOriginal;
        }
    }
    // Pass 3: match remaining Default targets (via ApplyDefault onto unused non-Unknown slot).
    for (ti, t) in target_skills.iter().enumerate() {
        if matched_src[ti].is_some() {
            continue;
        }
        if t.kind == SkillKind::Default {
            let _ = verify_exact_default_match(t)?;
            if let Some(bi) = (0..base_skills.len())
                .find(|&bi| !used_base[bi] && base_skills[bi].classification.kind != SkillKind::Unknown)
            {
                used_base[bi] = true;
                matched_src[ti] = Some(bi);
                ops[ti] = SkillOpKind::ApplyDefault;
            } else {
                ops[ti] = SkillOpKind::AddVacantDefault;
            }
        }
    }
    // Pass 4: explicit empty slots from middle deletes.
    for (ti, t) in target_skills.iter().enumerate() {
        if matched_src[ti].is_some() {
            continue;
        }
        if t.kind == SkillKind::EmptySlot && t.key.as_deref() == Some(EMPTY_SKILL_KEY) {
            if let Some(bi) = (0..base_skills.len())
                .find(|&bi| !used_base[bi] && base_skills[bi].classification.kind != SkillKind::Unknown)
            {
                used_base[bi] = true;
                matched_src[ti] = Some(bi);
                ops[ti] = SkillOpKind::DeleteMiddleEmpty;
            } else {
                return Err(AppError::Core(CoreError::InvalidEdit(
                    "cannot rebuild unmatched explicit empty slot across verified baseline"
                        .to_owned(),
                )));
            }
        }
    }
    // Pass 5: remaining unmatched targets must be strictly rejected if they would revert a saved
    // ID repair or Unknown skill; otherwise try vacant-original / replace-default.
    for (ti, t) in target_skills.iter().enumerate() {
        if matched_src[ti].is_some()
            || matches!(
                ops[ti],
                SkillOpKind::AddVacantDefault | SkillOpKind::DeleteMiddleEmpty
            )
        {
            continue;
        }
        if t.kind == SkillKind::OriginalNeedsIdRepair {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "cannot revert saved skill id/classification change at index {ti} across verified baseline"
            ))));
        }
        if t.kind == SkillKind::Original {
            if let Some(bi) = (0..base_skills.len())
                .find(|&bi| !used_base[bi] && base_skills[bi].classification.kind == SkillKind::Default)
            {
                used_base[bi] = true;
                matched_src[ti] = Some(bi);
                ops[ti] = SkillOpKind::ReplaceDefault;
            } else {
                ops[ti] = SkillOpKind::AddVacantOriginal;
            }
        } else {
            return Err(AppError::Core(CoreError::InvalidEdit(format!(
                "cannot safely rebuild skill at index {ti} across verified baseline"
            ))));
        }
    }

    let metas: Vec<SkillHistoryMeta> = matched_src
        .into_iter()
        .zip(ops)
        .map(|(src, op)| SkillHistoryMeta {
            source_index: src,
            op,
            pending_default: None,
            pending_prev: None,
        })
        .collect();
    let repaired = vec![false; target_skills.len()];
    replay_skills_into_draft(baseline, draft, target_skills, &repaired, &metas)
}

fn parse_bool_strict(raw: &str) -> Result<bool, AppError> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(AppError::Io(format!(
            "invalid recovery boolean '{raw}'"
        ))),
    }
}
