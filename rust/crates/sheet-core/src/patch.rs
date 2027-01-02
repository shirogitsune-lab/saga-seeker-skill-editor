// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Byte-preserving JSON object/array and HTML `<li>` local patch builders for R3-S2.

use std::collections::BTreeMap;

use crate::CoreError;
use crate::escape::{
    encode_compact_json_string_array_for_attr, encode_html_attr, encode_html_text,
    encode_script_safe_json_string, encode_script_safe_json_string_array, patch_json_object_fields,
    replace_double_quoted_attr,
};
use crate::models::{
    MemoryField, MemoryHtmlPreservation, MemoryRecord, MemoryTagEncoding, PersonalityKeywordRecord,
    SubIconInfo,
};
use crate::span::ByteSpan;

type LiParts<'a> = (&'a [u8], &'a [u8], &'a [u8]);

/// Splits an HTML `<li>...</li>` byte slice into `(start_tag, inner, end_tag)`.
fn split_li_parts(raw_li: &[u8]) -> Result<LiParts<'_>, CoreError> {
    let start_end = raw_li
        .iter()
        .position(|&b| b == b'>')
        .ok_or_else(|| CoreError::HtmlStructure("malformed <li> start tag".to_owned()))?
        + 1;
    let end_start = raw_li
        .windows(5)
        .rposition(|w| w.eq_ignore_ascii_case(b"</li>"))
        .ok_or_else(|| CoreError::HtmlStructure("malformed <li> closing tag".to_owned()))?;
    if end_start < start_end {
        return Err(CoreError::HtmlStructure("overlapping <li> tags".to_owned()));
    }
    let inner = &raw_li[start_end..end_start];
    if inner.contains(&b'<') || inner.contains(&b'>') {
        return Err(CoreError::HtmlStructure(
            "li has nested or complex HTML content".to_owned(),
        ));
    }
    Ok((&raw_li[..start_end], inner, &raw_li[end_start..]))
}

/// Patches a skill `<li>` while preserving unknown attributes and closing tag formatting.
pub fn build_patched_skill_li(
    raw_li: &[u8],
    skill_id: Option<&str>,
    name: &str,
    skill_type: Option<&str>,
    description: &str,
) -> Result<Vec<u8>, CoreError> {
    let (start_tag, _inner, end_tag) = split_li_parts(raw_li)?;
    let mut patched_start = start_tag.to_vec();
    if let Some(id) = skill_id {
        patched_start =
            replace_double_quoted_attr(&patched_start, "data-skill-id", &encode_html_attr(id))?;
    }
    patched_start =
        replace_double_quoted_attr(&patched_start, "data-skill-name", &encode_html_attr(name))?;
    if let Some(st) = skill_type {
        patched_start =
            replace_double_quoted_attr(&patched_start, "data-skill-type", &encode_html_attr(st))?;
    }
    patched_start = replace_double_quoted_attr(
        &patched_start,
        "data-skill-description",
        &encode_html_attr(description),
    )?;
    let mut out = patched_start;
    out.extend_from_slice(&encode_html_text(name));
    out.extend_from_slice(end_tag);
    Ok(out)
}

/// Returns `true` if the `<li>` start tag has no attributes (e.g. `<li>&nbsp;</li>`).
pub fn is_attr_free_li(raw_li: &[u8]) -> bool {
    let Some(start_end) = raw_li.iter().position(|&b| b == b'>') else {
        return false;
    };
    let tag_inner = &raw_li[..start_end];
    tag_inner.len() >= 3
        && tag_inner[0] == b'<'
        && tag_inner[1].eq_ignore_ascii_case(&b'l')
        && tag_inner[2].eq_ignore_ascii_case(&b'i')
        && tag_inner[3..].iter().all(u8::is_ascii_whitespace)
}

/// Builds a canonical skill `<li>` element matching Python v2.3.0 `build_new_skill_li`.
pub fn build_new_skill_li(
    skill_id: &str,
    name: &str,
    skill_type: &str,
    description: &str,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"<li data-skill-id=\"");
    out.extend_from_slice(&encode_html_attr(skill_id));
    out.extend_from_slice(b"\" data-skill-name=\"");
    out.extend_from_slice(&encode_html_attr(name));
    out.extend_from_slice(b"\" data-skill-type=\"");
    out.extend_from_slice(&encode_html_attr(skill_type));
    out.extend_from_slice(b"\" data-skill-description=\"");
    out.extend_from_slice(&encode_html_attr(description));
    out.extend_from_slice(b"\">");
    out.extend_from_slice(&encode_html_text(name));
    out.extend_from_slice(b"</li>");
    out
}

/// Serializes a 5-field skill JSON object matching Python v2.3.0 `dumps_script_safe`.
pub fn encode_skill_json(
    id: &str,
    name: &str,
    description: &str,
    skill_type: &str,
    key: &str,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"{\n        \"id\": ");
    out.extend_from_slice(&encode_script_safe_json_string(id));
    out.extend_from_slice(b",\n        \"name\": ");
    out.extend_from_slice(&encode_script_safe_json_string(name));
    out.extend_from_slice(b",\n        \"description\": ");
    out.extend_from_slice(&encode_script_safe_json_string(description));
    out.extend_from_slice(b",\n        \"type\": ");
    out.extend_from_slice(&encode_script_safe_json_string(skill_type));
    out.extend_from_slice(b",\n        \"key\": ");
    out.extend_from_slice(&encode_script_safe_json_string(key));
    out.extend_from_slice(b"\n      }");
    out
}

/// Serializes a replaced original skill JSON object matching Python v2.3.0 `dumps_script_safe`.
pub fn encode_original_skill_json(id: &str, name: &str, description: &str) -> Vec<u8> {
    encode_skill_json(id, name, description, "", "")
}

/// Serializes a personality keyword JSON object matching Python v2.3.0 `dumps_script_safe`.
pub fn encode_personality_json(kw: &PersonalityKeywordRecord) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"{\"id\": ");
    out.extend_from_slice(kw.id.to_string().as_bytes());
    out.extend_from_slice(b", \"name\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&kw.name));
    out.extend_from_slice(b", \"type\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&kw.keyword_type));
    out.extend_from_slice(b", \"karma\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&kw.karma));
    out.push(b'}');
    out
}

/// Rebuilds a JSON object array preserving original object bytes, prefix, suffix, and separators.
pub fn rebuild_object_array(
    raw_html: &[u8],
    array_span: ByteSpan,
    object_spans: &[ByteSpan],
    order: &[isize],
    overrides: &BTreeMap<isize, Vec<u8>>,
) -> Result<Vec<u8>, CoreError> {
    let arr_start = array_span.start();
    let arr_end = array_span.end();
    if arr_end < arr_start + 2 {
        return Err(CoreError::InvalidJson(
            "malformed JSON array span".to_owned(),
        ));
    }

    if order.is_empty() {
        return Ok(b"[]".to_vec());
    }

    let (prefix, suffix) =
        if let (Some(first), Some(last)) = (object_spans.first(), object_spans.last()) {
            (
                &raw_html[arr_start..first.start()],
                &raw_html[last.end()..arr_end],
            )
        } else {
            (b"[".as_slice(), b"]".as_slice())
        };

    let mut separators: Vec<&[u8]> = Vec::new();
    for pair in object_spans.windows(2) {
        separators.push(&raw_html[pair[0].end()..pair[1].start()]);
    }

    let mut out = Vec::new();
    out.extend_from_slice(prefix);
    for (pos, &src_token) in order.iter().enumerate() {
        if pos > 0 {
            let sep = separators
                .get(pos - 1)
                .or_else(|| separators.last())
                .copied()
                .unwrap_or(b", ");
            out.extend_from_slice(sep);
        }
        if let Some(custom) = overrides.get(&src_token) {
            out.extend_from_slice(custom);
        } else {
            let idx = usize::try_from(src_token).map_err(|_| {
                CoreError::InvalidEdit("invalid negative object token without payload".to_owned())
            })?;
            let span = object_spans.get(idx).ok_or_else(|| {
                CoreError::InvalidEdit(format!("object index {idx} out of range"))
            })?;
            out.extend_from_slice(span.slice(raw_html)?);
        }
    }
    out.extend_from_slice(suffix);
    Ok(out)
}

/// Patches selected text/tag fields inside a memory JSON object while preserving unknown keys.
pub fn patch_memory_json_object(
    object_bytes: &[u8],
    field_edits: &BTreeMap<MemoryField, String>,
    tags_edit: Option<&[String]>,
) -> Result<Vec<u8>, CoreError> {
    let mut reps: Vec<(&str, Vec<u8>)> = Vec::new();
    for (&field, val) in field_edits {
        reps.push((field.json_key(), encode_script_safe_json_string(val)));
    }
    if let Some(tags) = tags_edit {
        reps.push(("tags", encode_script_safe_json_string_array(tags, false)));
    }
    patch_json_object_fields(object_bytes, &reps)
}

/// Patches selected attributes on an existing memory `<li>` while preserving unknown attributes
/// and the original `PIPE` or `JSON` tag encoding (ADR 0012).
pub fn build_patched_memory_li(
    raw_li: &[u8],
    field_edits: &BTreeMap<MemoryField, String>,
    tags_edit: Option<&[String]>,
    tag_encoding: MemoryTagEncoding,
) -> Result<Vec<u8>, CoreError> {
    let (start_tag, inner, end_tag) = split_li_parts(raw_li)?;
    let mut patched_start = start_tag.to_vec();
    for (&field, val) in field_edits {
        patched_start =
            replace_double_quoted_attr(&patched_start, field.html_attr(), &encode_html_attr(val))?;
    }
    if let Some(tags) = tags_edit {
        let encoded_tags = match tag_encoding {
            MemoryTagEncoding::Pipe => tags.join("|"),
            MemoryTagEncoding::Json => encode_compact_json_string_array_for_attr(tags),
        };
        patched_start = replace_double_quoted_attr(
            &patched_start,
            "data-memory-tags",
            &encode_html_attr(&encoded_tags),
        )?;
    }
    let mut out = patched_start;
    if let Some(new_title) = field_edits.get(&MemoryField::Title) {
        out.extend_from_slice(&encode_html_text(new_title));
    } else {
        out.extend_from_slice(inner);
    }
    out.extend_from_slice(end_tag);
    Ok(out)
}

/// Builds a safe memory `<li>` element restoring original ADR 0012 tag encoding and escaped
/// validated unknown attributes without inserting raw HTML (`AUD-143`).
pub fn build_preserved_memory_li(
    record: &MemoryRecord,
    html_pres: Option<&MemoryHtmlPreservation>,
) -> Vec<u8> {
    if record.is_placeholder {
        return b"<li>&nbsp;</li>".to_vec();
    }
    let tag_encoding = html_pres.map_or(MemoryTagEncoding::Json, |p| p.tag_encoding);
    let tags_encoded = match tag_encoding {
        MemoryTagEncoding::Pipe => record.tags.join("|"),
        MemoryTagEncoding::Json => encode_compact_json_string_array_for_attr(&record.tags),
    };
    let mut out = Vec::new();
    out.extend_from_slice(b"<li data-memory-id=\"");
    out.extend_from_slice(&encode_html_attr(&record.id));
    out.extend_from_slice(b"\" data-memory-title=\"");
    out.extend_from_slice(&encode_html_attr(&record.title));
    out.extend_from_slice(b"\" data-memory-summary=\"");
    out.extend_from_slice(&encode_html_attr(&record.summary));
    out.extend_from_slice(b"\" data-memory-location=\"");
    out.extend_from_slice(&encode_html_attr(&record.location));
    out.extend_from_slice(b"\" data-memory-intent=\"");
    out.extend_from_slice(&encode_html_attr(&record.intent));
    out.extend_from_slice(b"\" data-memory-outcome=\"");
    out.extend_from_slice(&encode_html_attr(&record.outcome));
    out.extend_from_slice(b"\" data-memory-tags=\"");
    out.extend_from_slice(&encode_html_attr(&tags_encoded));
    out.push(b'"');
    if let Some(pres) = html_pres {
        for (name, val) in &pres.extra_attrs {
            out.push(b' ');
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(b"=\"");
            out.extend_from_slice(&encode_html_attr(val));
            out.push(b'"');
        }
    }
    out.push(b'>');
    out.extend_from_slice(&encode_html_text(&record.title));
    out.extend_from_slice(b"</li>");
    out
}

/// Serializes a complete memory JSON object (normal or placeholder) matching Python v2.3.0.
pub fn encode_memory_json(record: &MemoryRecord) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"{\n        \"id\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.id));
    out.extend_from_slice(b",\n        \"title\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.title));
    out.extend_from_slice(b",\n        \"summary\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.summary));
    out.extend_from_slice(b",\n        \"location\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.location));
    out.extend_from_slice(b",\n        \"intent\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.intent));
    out.extend_from_slice(b",\n        \"outcome\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&record.outcome));
    out.extend_from_slice(b",\n        \"tags\": ");
    out.extend_from_slice(&encode_script_safe_json_string_array(&record.tags, false));
    out.extend_from_slice(b",\n        \"isPlaceholder\": ");
    out.extend_from_slice(if record.is_placeholder {
        b"true"
    } else {
        b"false"
    });
    out.extend_from_slice(b"\n      }");
    out
}

/// Encodes a single `data.subIcons[*]` entry as script-safe JSON.
pub fn encode_single_sub_icon_json(icon: &SubIconInfo) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"{\"label\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&icon.label));
    out.extend_from_slice(b", \"icon\": {\"mime\": \"image/webp\", \"dataUri\": ");
    out.extend_from_slice(&encode_script_safe_json_string(&icon.data_uri));
    out.extend_from_slice(b"}}");
    out
}

/// Patches only `label` inside an existing `subIcons[*]` JSON object while preserving
/// all unknown outer keys and all inner `icon` object keys verbatim (AUD-75).
pub fn patch_sub_icon_label_in_object(
    object_bytes: &[u8],
    new_label: &str,
) -> Result<Vec<u8>, CoreError> {
    patch_json_object_fields(
        object_bytes,
        &[("label", encode_script_safe_json_string(new_label))],
    )
}

/// Computes disjoint byte spans to delete one or more JSON object members and their exact
/// required commas without overlapping or leaving trailing commas (AUD-74).
pub fn json_member_removal_spans(
    raw_html: &[u8],
    data_obj_span: ByteSpan,
    member_spans: &[ByteSpan],
) -> Result<Vec<ByteSpan>, CoreError> {
    if member_spans.is_empty() {
        return Ok(Vec::new());
    }
    let obj_start = data_obj_span.start();
    let obj_end = data_obj_span.end();

    let mut sorted = member_spans.to_vec();
    sorted.sort_by_key(|s| s.start());
    for (idx, s) in sorted.iter().enumerate() {
        if s.start() <= obj_start || s.end() >= obj_end {
            return Err(CoreError::InvalidJson(
                "member span is outside parent JSON object".to_owned(),
            ));
        }
        if idx > 0 && s.start() < sorted[idx - 1].end() {
            return Err(CoreError::OverlappingPatch {
                prev_end: sorted[idx - 1].end(),
                next_start: s.start(),
            });
        }
    }

    // Merge consecutive members that are separated only by whitespace and a single comma.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for s in sorted {
        if let Some(last) = runs.last_mut() {
            let between = &raw_html[last.1..s.start()];
            let comma_count = between.iter().filter(|&&b| b == b',').count();
            let only_ws_and_one_comma = comma_count == 1
                && between
                    .iter()
                    .all(|&b| b == b',' || b.is_ascii_whitespace());
            if only_ws_and_one_comma {
                last.1 = s.end();
                continue;
            }
        }
        runs.push((s.start(), s.end()));
    }

    let mut out = Vec::with_capacity(runs.len());
    for (run_start, run_end) in runs {
        let mut after = run_end;
        while after < obj_end && raw_html[after].is_ascii_whitespace() {
            after += 1;
        }
        if after < obj_end && raw_html[after] == b',' {
            out.push(ByteSpan::new(run_start, after + 1, raw_html.len())?);
            continue;
        }

        let mut before = run_start;
        while before > obj_start && raw_html[before - 1].is_ascii_whitespace() {
            before -= 1;
        }
        if before > obj_start && raw_html[before - 1] == b',' {
            out.push(ByteSpan::new(before - 1, run_end, raw_html.len())?);
            continue;
        }

        out.push(ByteSpan::new(run_start, run_end, raw_html.len())?);
    }
    Ok(out)
}

/// Computes a zero-length insertion span right after the last member value inside `data_obj_span`
/// and returns `(span, insertion_bytes)` to append a new JSON member cleanly.
pub fn json_member_insertion_patch(
    raw_html: &[u8],
    data_obj_span: ByteSpan,
    key: &str,
    value_json: &[u8],
) -> Result<(ByteSpan, Vec<u8>), CoreError> {
    let obj_start = data_obj_span.start();
    let obj_end = data_obj_span.end();
    if obj_end < obj_start + 2 || raw_html[obj_end - 1] != b'}' {
        return Err(CoreError::InvalidJson(
            "malformed parent JSON object span".to_owned(),
        ));
    }
    let mut pos = obj_end - 1;
    while pos > obj_start && raw_html[pos - 1].is_ascii_whitespace() {
        pos -= 1;
    }
    let needs_comma = pos > obj_start + 1 && raw_html[pos - 1] != b'{';
    let mut payload = Vec::new();
    if needs_comma {
        payload.extend_from_slice(b",\n    ");
    } else {
        payload.extend_from_slice(b"\n    ");
    }
    payload.extend_from_slice(&encode_script_safe_json_string(key));
    payload.extend_from_slice(b": ");
    payload.extend_from_slice(value_json);
    let span = ByteSpan::new(pos, pos, raw_html.len())?;
    Ok((span, payload))
}
