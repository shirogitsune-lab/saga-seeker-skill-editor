// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Context-specific escaping for script-embedded JSON and HTML text/attributes.

use std::fmt::Write as _;

/// Encodes a string as a JSON string token safe inside `<script id="character-sheet-data">`.
///
/// Matches Python v2.3.0 `dumps_script_safe_string`:
/// - Raw UTF-8 for non-ASCII characters (`ensure_ascii=False`)
/// - Escapes `"`, `\`, control chars `U+0000..=U+001F` (`\b`, `\f`, `\n`, `\r`, `\t`, `\u00xx`)
/// - Escapes `<` (`\u003c`), `>` (`\u003e`), `&` (`\u0026`)
pub fn encode_script_safe_json_string(value: &str) -> Vec<u8> {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out.into_bytes()
}

/// Normalizes `\r\n` and `\r` to `\n` for profile comparison and rendering (ADR 0009).
pub fn normalize_newlines(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Encodes plain HTML element text (`&`, `<`, `>` escaped; matches Python `html.escape(..., quote=False)`).
pub fn encode_html_text(value: &str) -> Vec<u8> {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out.into_bytes()
}

/// Encodes an HTML attribute value (`&`, `<`, `>`, `"`, `'` escaped; matches Python `escape_attr_value`).
pub fn encode_html_attr(value: &str) -> Vec<u8> {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out.into_bytes()
}

/// Encodes a JSON array of strings safe inside `<script>` (`compact = false` uses `", "` matching
/// Python `json.dumps`; `compact = true` uses `","` matching HTML `data-memory-tags`).
pub fn encode_script_safe_json_string_array(values: &[String], compact: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'[');
    for (i, val) in values.iter().enumerate() {
        if i > 0 {
            if compact {
                out.push(b',');
            } else {
                out.extend_from_slice(b", ");
            }
        }
        out.extend_from_slice(&encode_script_safe_json_string(val));
    }
    out.push(b']');
    out
}

/// Encodes a plain JSON string array (without `<`/`>`/`&` unicode escapes) for HTML `data-memory-tags`.
pub fn encode_compact_json_string_array_for_attr(values: &[String]) -> String {
    let mut out = String::from("[");
    for (i, val) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        for ch in val.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\u{0008}' => out.push_str("\\b"),
                '\u{000C}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

/// Replaces one double-quoted attribute value inside an HTML start tag while preserving
/// unknown attributes, attribute order, and surrounding whitespace.
pub fn replace_double_quoted_attr(
    start_tag: &[u8],
    attr_name: &str,
    escaped_value: &[u8],
) -> Result<Vec<u8>, crate::CoreError> {
    let target = attr_name.as_bytes();
    let mut matches: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    // Skip `<tagname`
    while i < start_tag.len() && !start_tag[i].is_ascii_whitespace() && start_tag[i] != b'>' {
        i += 1;
    }
    while i < start_tag.len() {
        while i < start_tag.len() && start_tag[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= start_tag.len() || start_tag[i] == b'>' || start_tag[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < start_tag.len()
            && !start_tag[i].is_ascii_whitespace()
            && start_tag[i] != b'='
            && start_tag[i] != b'>'
            && start_tag[i] != b'/'
        {
            i += 1;
        }
        let name_slice = &start_tag[name_start..i];
        while i < start_tag.len() && start_tag[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < start_tag.len() && start_tag[i] == b'=' {
            i += 1;
            while i < start_tag.len() && start_tag[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < start_tag.len() && (start_tag[i] == b'"' || start_tag[i] == b'\'') {
                let quote = start_tag[i];
                let val_start = i + 1;
                i = val_start;
                while i < start_tag.len() && start_tag[i] != quote {
                    i += 1;
                }
                let val_end = i;
                if i < start_tag.len() {
                    i += 1;
                }
                if name_slice.eq_ignore_ascii_case(target) {
                    if quote != b'"' {
                        return Err(crate::CoreError::HtmlStructure(format!(
                            "{attr_name} must use double quotes for safe patching"
                        )));
                    }
                    matches.push((val_start, val_end));
                }
            } else {
                while i < start_tag.len()
                    && !start_tag[i].is_ascii_whitespace()
                    && start_tag[i] != b'>'
                {
                    i += 1;
                }
            }
        }
    }
    if matches.len() != 1 {
        return Err(crate::CoreError::HtmlStructure(format!(
            "expected exactly one {attr_name} attribute, found {}",
            matches.len()
        )));
    }
    let (vstart, vend) = matches[0];
    let mut out = Vec::with_capacity(start_tag.len() + escaped_value.len());
    out.extend_from_slice(&start_tag[..vstart]);
    out.extend_from_slice(escaped_value);
    out.extend_from_slice(&start_tag[vend..]);
    Ok(out)
}

/// Patches selected direct member values inside a single JSON object byte slice while
/// preserving unknown keys, key order, indentation, and whitespace.
pub fn patch_json_object_fields(
    object_bytes: &[u8],
    replacements: &[(&str, Vec<u8>)],
) -> Result<Vec<u8>, crate::CoreError> {
    let parsed = crate::json::parse_json(object_bytes)?;
    let obj = parsed
        .as_object()
        .ok_or_else(|| crate::CoreError::InvalidJson("expected JSON object".to_owned()))?;
    let mut plan = crate::span::PatchPlan::new();
    for (key, new_value_bytes) in replacements {
        let members = obj.all_members(key);
        if members.len() != 1 {
            return Err(crate::CoreError::InvalidJson(format!(
                "expected unique JSON field '{key}', found {}",
                members.len()
            )));
        }
        plan.push(members[0].value.span, new_value_bytes.clone());
    }
    let res = plan.apply_and_verify(object_bytes)?;
    Ok(res.bytes)
}

/// Encodes profile text into HTML content (`&`, `<`, `>` escaped; `\n` rendered as `<br>`).
///
/// Matches Python v2.3.0 `_profile_text_to_html` (`html.escape(..., quote=False)` + `<br>`).
pub fn encode_profile_html(value: &str) -> Vec<u8> {
    let normalized = normalize_newlines(value);
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("<br>"),
            c => out.push(c),
        }
    }
    out.into_bytes()
}

/// Converts profile HTML inner bytes to semantic text (ADR 0009).
///
/// Only attribute-less `<br>`, `<br/>`, and `<br />` (ASCII case-insensitive) are accepted as
/// semantic line breaks. Any other `<` or `>` causes `None` (read-only fallback).
pub fn decode_profile_html(raw: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut with_breaks = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(br_len) = match_profile_br_tag(&bytes[i..]) {
                with_breaks.push('\n');
                i += br_len;
                continue;
            }
            return None;
        }
        if bytes[i] == b'>' {
            return None;
        }
        // Safe: `text` is valid UTF-8 and we only jump across ASCII `<br...>` sequences.
        let rest = &text[i..];
        let next_special = rest.find(['<', '>']).unwrap_or(rest.len());
        with_breaks.push_str(&rest[..next_special]);
        i += next_special;
    }
    Some(unescape_html(&with_breaks))
}

/// Decodes plain HTML element text (rejects any `<` or `>`).
pub fn decode_plain_html_text(raw: &[u8]) -> Option<String> {
    if raw.contains(&b'<') || raw.contains(&b'>') {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?;
    Some(unescape_html(text))
}

/// Matches `<br>`, `<br/>`, or `<br />` (ASCII case-insensitive, no attributes).
fn match_profile_br_tag(slice: &[u8]) -> Option<usize> {
    if slice.len() >= 4
        && slice[0] == b'<'
        && slice[1].eq_ignore_ascii_case(&b'b')
        && slice[2].eq_ignore_ascii_case(&b'r')
    {
        if slice[3] == b'>' {
            return Some(4);
        }
        if slice.len() >= 5 && slice[3] == b'/' && slice[4] == b'>' {
            return Some(5);
        }
        if slice.len() >= 6 && slice[3] == b' ' && slice[4] == b'/' && slice[5] == b'>' {
            return Some(6);
        }
    }
    None
}

/// Decodes common HTML named and numeric character references.
pub fn unescape_html(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        if let Some(semi) = after_amp.find(';') {
            let entity = &after_amp[..semi];
            if let Some(decoded) = decode_entity(entity) {
                out.push_str(decoded.as_str());
                rest = &after_amp[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<String> {
    match entity {
        "amp" => Some("&".to_owned()),
        "lt" => Some("<".to_owned()),
        "gt" => Some(">".to_owned()),
        "quot" => Some("\"".to_owned()),
        "apos" => Some("'".to_owned()),
        "nbsp" => Some("\u{00A0}".to_owned()),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let code = u32::from_str_radix(&entity[2..], 16).ok()?;
            char::from_u32(code).map(|c| c.to_string())
        }
        _ if entity.starts_with('#') => {
            let code = entity[1..].parse::<u32>().ok()?;
            char::from_u32(code).map(|c| c.to_string())
        }
        _ => None,
    }
}
