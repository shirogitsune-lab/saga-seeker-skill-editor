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
    MemoryField, MemoryRecord, MemoryTagEncoding, PersonalityKeywordRecord, SubIconInfo,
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

/// Serializes a replaced original skill JSON object matching Python v2.3.0 `dumps_script_safe`.
pub fn encode_original_skill_json(id: &str, name: &str, description: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"{\n        \"id\": ");
    out.extend_from_slice(&encode_script_safe_json_string(id));
    out.extend_from_slice(b",\n        \"name\": ");
    out.extend_from_slice(&encode_script_safe_json_string(name));
    out.extend_from_slice(b",\n        \"description\": ");
    out.extend_from_slice(&encode_script_safe_json_string(description));
    out.extend_from_slice(b",\n        \"type\": \"\",\n        \"key\": \"\"\n      }");
    out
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

/// Builds a canonical `<li>` element for a memory promoted into display slots 0..6 or newly created.
pub fn build_new_memory_li(record: &MemoryRecord) -> Vec<u8> {
    if record.is_placeholder {
        return b"<li>&nbsp;</li>".to_vec();
    }
    let tags_json = encode_compact_json_string_array_for_attr(&record.tags);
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
    out.extend_from_slice(&encode_html_attr(&tags_json));
    out.extend_from_slice(b"\">");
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

/// Encodes `data.subIcons` array as script-safe JSON matching v2.3.0 schema.
pub fn encode_sub_icons_json(icons: &[SubIconInfo]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'[');
    for (idx, icon) in icons.iter().enumerate() {
        if idx > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(b"{\"label\": ");
        out.extend_from_slice(&encode_script_safe_json_string(&icon.label));
        out.extend_from_slice(b", \"icon\": {\"mime\": \"image/webp\", \"dataUri\": ");
        out.extend_from_slice(&encode_script_safe_json_string(&icon.data_uri));
        out.extend_from_slice(b"}}");
    }
    out.push(b']');
    out
}

/// Computes the exact byte span to delete a JSON object member and its single required comma,
/// preserving surrounding whitespace and formatting outside the removed member (R3-S3).
pub fn json_member_removal_span(
    raw_html: &[u8],
    data_obj_span: ByteSpan,
    member_span: ByteSpan,
) -> Result<ByteSpan, CoreError> {
    let obj_start = data_obj_span.start();
    let obj_end = data_obj_span.end();
    if member_span.start() <= obj_start || member_span.end() >= obj_end {
        return Err(CoreError::InvalidJson(
            "member span is outside parent JSON object".to_owned(),
        ));
    }

    // Check for a trailing comma after member_span.
    let mut after = member_span.end();
    while after < obj_end && raw_html[after].is_ascii_whitespace() {
        after += 1;
    }
    if after < obj_end && raw_html[after] == b',' {
        // Also consume any horizontal spaces/newlines between comma and next token?
        // No: remove member + trailing comma only, keeping surrounding whitespace intact!
        return ByteSpan::new(member_span.start(), after + 1, raw_html.len());
    }

    // Otherwise, consume the preceding comma before member_span (last member in object).
    let mut before = member_span.start();
    while before > obj_start && raw_html[before - 1].is_ascii_whitespace() {
        before -= 1;
    }
    if before > obj_start && raw_html[before - 1] == b',' {
        return ByteSpan::new(before - 1, member_span.end(), raw_html.len());
    }

    // Sole member in object.
    Ok(member_span)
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
