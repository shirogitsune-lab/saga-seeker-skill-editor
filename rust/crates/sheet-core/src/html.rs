// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Byte-exact HTML element locator (non-executing, structure-preserving).
//!
//! Mirrors Python v2.3.0 `html_locator.py` for locating `script#character-sheet-data`,
//! unique elements by `id`, unique descendants by attributes, and direct-child `li` elements.

use std::collections::HashMap;

use crate::CoreError;
use crate::escape::unescape_html;
use crate::span::ByteSpan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementSpan {
    pub full: ByteSpan,
    pub start_tag: ByteSpan,
    pub content: ByteSpan,
    pub attrs: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartTagSpan {
    pub span: ByteSpan,
    pub attrs: HashMap<String, String>,
}

/// Locates the unique `<script id="character-sheet-data" ...>...</script>` element.
pub fn find_unique_script_json(raw_html: &[u8]) -> Result<ElementSpan, CoreError> {
    let mut matches = Vec::new();
    let mut pos = 0;
    while let Some(tag_start) = find_tag_start(raw_html, pos) {
        if let Some(comment_end) = skip_comment_or_doctype(raw_html, tag_start) {
            pos = comment_end;
            continue;
        }
        let Some((tag_name, is_closing, is_self_closing, tag_end, attrs)) =
            parse_tag(raw_html, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if !is_closing && tag_name.eq_ignore_ascii_case("script") {
            if is_self_closing {
                if attrs.get("id").map(String::as_str) == Some("character-sheet-data") {
                    return Err(CoreError::HtmlStructure(
                        "script#character-sheet-data cannot be self-closing".to_owned(),
                    ));
                }
                pos = tag_end;
                continue;
            }
            let close_start = find_closing_script_tag(raw_html, tag_end).ok_or_else(|| {
                CoreError::HtmlStructure("unterminated <script> element".to_owned())
            })?;
            let close_end = find_tag_end_simple(raw_html, close_start).ok_or_else(|| {
                CoreError::HtmlStructure("unterminated </script> closing tag".to_owned())
            })?;
            if attrs.get("id").map(String::as_str) == Some("character-sheet-data") {
                matches.push(ElementSpan {
                    full: ByteSpan::new(tag_start, close_end, raw_html.len())?,
                    start_tag: ByteSpan::new(tag_start, tag_end, raw_html.len())?,
                    content: ByteSpan::new(tag_end, close_start, raw_html.len())?,
                    attrs,
                });
            }
            pos = close_end;
        } else {
            pos = tag_end;
        }
    }

    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(CoreError::HtmlStructure(
            "could not locate script#character-sheet-data".to_owned(),
        )),
        n => Err(CoreError::HtmlStructure(format!(
            "found {n} script#character-sheet-data elements; expected 1"
        ))),
    }
}

/// Locates a unique non-void element by `id` (optionally restricted to `expected_tag`).
pub fn find_unique_element_by_id(
    raw_html: &[u8],
    id: &str,
    expected_tag: Option<&str>,
) -> Result<ElementSpan, CoreError> {
    let mut matches = Vec::new();
    let mut pos = 0;
    while let Some(tag_start) = find_tag_start(raw_html, pos) {
        if let Some(comment_end) = skip_comment_or_doctype(raw_html, tag_start) {
            pos = comment_end;
            continue;
        }
        let Some((tag_name, is_closing, is_self_closing, tag_end, attrs)) =
            parse_tag(raw_html, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if !is_closing
            && tag_name.eq_ignore_ascii_case("script")
            && let Some(close_start) = find_closing_script_tag(raw_html, tag_end)
            && let Some(close_end) = find_tag_end_simple(raw_html, close_start)
        {
            pos = close_end;
            continue;
        }
        if !is_closing
            && !is_self_closing
            && attrs.get("id").map(String::as_str) == Some(id)
            && expected_tag.is_none_or(|t| tag_name.eq_ignore_ascii_case(t))
        {
            let (content_end, full_end) =
                find_matching_close_tag(raw_html, tag_end, &tag_name, raw_html.len())?;
            matches.push(ElementSpan {
                full: ByteSpan::new(tag_start, full_end, raw_html.len())?,
                start_tag: ByteSpan::new(tag_start, tag_end, raw_html.len())?,
                content: ByteSpan::new(tag_end, content_end, raw_html.len())?,
                attrs,
            });
        }
        pos = tag_end;
    }

    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(CoreError::HtmlStructure(format!(
            "could not locate element with id={id}"
        ))),
        n => Err(CoreError::HtmlStructure(format!(
            "found {n} elements with id={id}; expected 1"
        ))),
    }
}

/// Locates a unique void/start tag (such as `img#icon-value`) by `id` and tag name.
pub fn find_unique_start_tag_by_id(
    raw_html: &[u8],
    id: &str,
    expected_tag: &str,
) -> Result<StartTagSpan, CoreError> {
    let mut matches = Vec::new();
    let mut pos = 0;
    while let Some(tag_start) = find_tag_start(raw_html, pos) {
        if let Some(comment_end) = skip_comment_or_doctype(raw_html, tag_start) {
            pos = comment_end;
            continue;
        }
        let Some((tag_name, is_closing, _is_self_closing, tag_end, attrs)) =
            parse_tag(raw_html, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if !is_closing
            && tag_name.eq_ignore_ascii_case("script")
            && let Some(close_start) = find_closing_script_tag(raw_html, tag_end)
            && let Some(close_end) = find_tag_end_simple(raw_html, close_start)
        {
            pos = close_end;
            continue;
        }
        if !is_closing
            && tag_name.eq_ignore_ascii_case(expected_tag)
            && attrs.get("id").map(String::as_str) == Some(id)
        {
            matches.push(StartTagSpan {
                span: ByteSpan::new(tag_start, tag_end, raw_html.len())?,
                attrs,
            });
        }
        pos = tag_end;
    }

    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(CoreError::HtmlStructure(format!(
            "could not locate <{expected_tag} id={id}>"
        ))),
        n => Err(CoreError::HtmlStructure(format!(
            "found {n} <{expected_tag} id={id}> tags; expected 1"
        ))),
    }
}

/// Locates a unique descendant element inside `container.content` matching `tag_name` and required
/// attributes (`class` checks whitespace-separated token membership; other attrs check equality).
pub fn find_unique_descendant_by_attrs(
    raw_html: &[u8],
    container: &ElementSpan,
    target_tag: &str,
    required_attrs: &[(&str, &str)],
) -> Result<ElementSpan, CoreError> {
    let limit = container.content.end();
    let mut matches = Vec::new();
    let mut pos = container.content.start();

    while pos < limit {
        let Some(tag_start) = find_tag_start(raw_html, pos) else {
            break;
        };
        if tag_start >= limit {
            break;
        }
        if let Some(comment_end) = skip_comment_or_doctype(raw_html, tag_start) {
            pos = comment_end.min(limit);
            continue;
        }
        let Some((tag_name, is_closing, is_self_closing, tag_end, attrs)) =
            parse_tag(raw_html, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if tag_end > limit {
            break;
        }
        if !is_closing
            && !is_self_closing
            && tag_name.eq_ignore_ascii_case(target_tag)
            && attrs_match(&attrs, required_attrs)
        {
            let (content_end, full_end) =
                find_matching_close_tag(raw_html, tag_end, &tag_name, limit)?;
            matches.push(ElementSpan {
                full: ByteSpan::new(tag_start, full_end, raw_html.len())?,
                start_tag: ByteSpan::new(tag_start, tag_end, raw_html.len())?,
                content: ByteSpan::new(tag_end, content_end, raw_html.len())?,
                attrs,
            });
        }
        pos = tag_end;
    }

    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(CoreError::HtmlStructure(format!(
            "could not locate descendant <{target_tag}> matching {required_attrs:?}"
        ))),
        n => Err(CoreError::HtmlStructure(format!(
            "found {n} descendant <{target_tag}> elements matching {required_attrs:?}; expected 1"
        ))),
    }
}

/// Locates ONLY direct-child `<li>...</li>` elements inside `ul_span` (never counting nested `li`s).
pub fn find_direct_lis(
    raw_html: &[u8],
    ul_span: &ElementSpan,
) -> Result<Vec<ElementSpan>, CoreError> {
    let limit = ul_span.content.end();
    let mut result = Vec::new();
    let mut pos = ul_span.content.start();
    let mut depth: usize = 0;

    while pos < limit {
        let Some(tag_start) = find_tag_start(raw_html, pos) else {
            break;
        };
        if tag_start >= limit {
            break;
        }
        if let Some(comment_end) = skip_comment_or_doctype(raw_html, tag_start) {
            pos = comment_end.min(limit);
            continue;
        }
        let Some((tag_name, is_closing, is_self_closing, tag_end, attrs)) =
            parse_tag(raw_html, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if tag_end > limit {
            break;
        }

        if is_void_tag(&tag_name) || is_self_closing {
            pos = tag_end;
            continue;
        }

        if !is_closing {
            if depth == 0 && tag_name.eq_ignore_ascii_case("li") {
                let (content_end, full_end) =
                    find_matching_close_tag(raw_html, tag_end, "li", limit)?;
                result.push(ElementSpan {
                    full: ByteSpan::new(tag_start, full_end, raw_html.len())?,
                    start_tag: ByteSpan::new(tag_start, tag_end, raw_html.len())?,
                    content: ByteSpan::new(tag_end, content_end, raw_html.len())?,
                    attrs,
                });
                pos = full_end;
                continue;
            }
            depth = depth.checked_add(1).ok_or(CoreError::SpanOverflow)?;
        } else {
            depth = depth.saturating_sub(1);
        }
        pos = tag_end;
    }

    Ok(result)
}

fn attrs_match(attrs: &HashMap<String, String>, required: &[(&str, &str)]) -> bool {
    for &(key, expected) in required {
        let Some(actual) = attrs.get(key) else {
            return false;
        };
        if key == "class" {
            if !actual.split_whitespace().any(|tok| tok == expected) {
                return false;
            }
        } else if actual != expected {
            return false;
        }
    }
    true
}

fn find_tag_start(raw: &[u8], from: usize) -> Option<usize> {
    raw.get(from..)?
        .iter()
        .position(|&b| b == b'<')
        .map(|o| from + o)
}

fn skip_comment_or_doctype(raw: &[u8], start: usize) -> Option<usize> {
    let slice = raw.get(start..)?;
    if let Some(rest) = slice.strip_prefix(b"<!--") {
        if let Some(idx) = rest.windows(3).position(|w| w == b"-->") {
            return start.checked_add(4)?.checked_add(idx)?.checked_add(3);
        }
        return Some(raw.len());
    }
    if let Some(rest) = slice.strip_prefix(b"<!") {
        if let Some(idx) = rest.iter().position(|&b| b == b'>') {
            return start.checked_add(2)?.checked_add(idx)?.checked_add(1);
        }
        return Some(raw.len());
    }
    None
}

fn find_closing_script_tag(raw: &[u8], from: usize) -> Option<usize> {
    let mut pos = from;
    while let Some(idx) = find_tag_start(raw, pos) {
        if let Some(end) = idx.checked_add(9)
            && let Some(slice) = raw.get(idx..end)
            && slice[0] == b'<'
            && slice[1] == b'/'
            && slice[2..8].eq_ignore_ascii_case(b"script")
            && matches!(slice[8], b'>' | b' ' | b'\t' | b'\r' | b'\n')
        {
            return Some(idx);
        }
        pos = idx.checked_add(1)?;
    }
    None
}

fn find_tag_end_simple(raw: &[u8], from: usize) -> Option<usize> {
    let o = raw.get(from..)?.iter().position(|&b| b == b'>')?;
    from.checked_add(o)?.checked_add(1)
}

fn find_matching_close_tag(
    raw: &[u8],
    content_start: usize,
    target_tag: &str,
    limit: usize,
) -> Result<(usize, usize), CoreError> {
    let mut depth: usize = 1;
    let mut pos = content_start;

    while pos < limit {
        let Some(tag_start) = find_tag_start(raw, pos) else {
            break;
        };
        if tag_start >= limit {
            break;
        }
        if let Some(comment_end) = skip_comment_or_doctype(raw, tag_start) {
            pos = comment_end.min(limit);
            continue;
        }
        let Some((tag_name, is_closing, is_self_closing, tag_end, _attrs)) =
            parse_tag(raw, tag_start)
        else {
            pos = tag_start + 1;
            continue;
        };
        if tag_end > limit {
            break;
        }
        if tag_name.eq_ignore_ascii_case(target_tag) && !is_self_closing {
            if is_closing {
                depth -= 1;
                if depth == 0 {
                    return Ok((tag_start, tag_end));
                }
            } else {
                depth = depth.checked_add(1).ok_or(CoreError::SpanOverflow)?;
            }
        }
        pos = tag_end;
    }

    Err(CoreError::HtmlStructure(format!(
        "unterminated <{target_tag}> element"
    )))
}

/// Parses start-tag attributes in original source order with HTML entity decoding (`AUD-143`).
pub(crate) fn parse_start_tag_attrs_ordered(raw_tag: &[u8]) -> Vec<(String, String)> {
    let mut i = 0usize;
    if raw_tag.get(i) != Some(&b'<') {
        return Vec::new();
    }
    i += 1;
    if raw_tag.get(i) == Some(&b'/') {
        return Vec::new();
    }
    while let Some(&b) = raw_tag.get(i) {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' {
            i += 1;
        } else {
            break;
        }
    }
    let mut attrs = Vec::new();
    while i < raw_tag.len() {
        while matches!(raw_tag.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            i += 1;
        }
        match raw_tag.get(i) {
            Some(b'>') | None => break,
            Some(b'/') => {
                if raw_tag.get(i + 1) == Some(&b'>') {
                    break;
                }
                i += 1;
            }
            _ => {
                let attr_start = i;
                while let Some(&b) = raw_tag.get(i) {
                    if matches!(b, b'=' | b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n') {
                        break;
                    }
                    i += 1;
                }
                if i == attr_start {
                    i += 1;
                    continue;
                }
                let Ok(attr_name_raw) = std::str::from_utf8(&raw_tag[attr_start..i]) else {
                    break;
                };
                let attr_name = attr_name_raw.to_ascii_lowercase();
                while matches!(raw_tag.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                    i += 1;
                }
                let attr_val = if raw_tag.get(i) == Some(&b'=') {
                    i += 1;
                    while matches!(raw_tag.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                        i += 1;
                    }
                    match raw_tag.get(i) {
                        Some(&q @ (b'"' | b'\'')) => {
                            i += 1;
                            let vstart = i;
                            while let Some(&b) = raw_tag.get(i) {
                                if b == q {
                                    break;
                                }
                                i += 1;
                            }
                            let vend = i;
                            if raw_tag.get(i) == Some(&q) {
                                i += 1;
                            }
                            let Ok(s) = std::str::from_utf8(&raw_tag[vstart..vend]) else {
                                break;
                            };
                            unescape_html(s)
                        }
                        _ => {
                            let vstart = i;
                            while let Some(&b) = raw_tag.get(i) {
                                if matches!(b, b'>' | b' ' | b'\t' | b'\r' | b'\n') {
                                    break;
                                }
                                i += 1;
                            }
                            let Ok(s) = std::str::from_utf8(&raw_tag[vstart..i]) else {
                                break;
                            };
                            unescape_html(s)
                        }
                    }
                } else {
                    String::new()
                };
                attrs.push((attr_name, attr_val));
            }
        }
    }
    attrs
}

type ParsedTag = (String, bool, bool, usize, HashMap<String, String>);

fn parse_tag(raw: &[u8], start: usize) -> Option<ParsedTag> {
    let mut i = start + 1;
    let is_closing = if raw.get(i) == Some(&b'/') {
        i += 1;
        true
    } else {
        false
    };
    let name_start = i;
    while let Some(&b) = raw.get(i) {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' {
            i += 1;
        } else {
            break;
        }
    }
    if i == name_start {
        return None;
    }
    let tag_name = std::str::from_utf8(&raw[name_start..i]).ok()?.to_owned();
    let mut attrs = HashMap::new();
    let mut is_self_closing = false;

    while i < raw.len() {
        while matches!(raw.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            i += 1;
        }
        match raw.get(i) {
            Some(b'>') => {
                return Some((tag_name, is_closing, is_self_closing, i + 1, attrs));
            }
            Some(b'/') => {
                if raw.get(i + 1) == Some(&b'>') {
                    is_self_closing = true;
                    return Some((tag_name, is_closing, is_self_closing, i + 2, attrs));
                }
                i += 1;
            }
            None => return None,
            _ => {
                let attr_start = i;
                while let Some(&b) = raw.get(i) {
                    if matches!(b, b'=' | b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n') {
                        break;
                    }
                    i += 1;
                }
                if i == attr_start {
                    i += 1;
                    continue;
                }
                let attr_name = std::str::from_utf8(&raw[attr_start..i])
                    .ok()?
                    .to_ascii_lowercase();
                while matches!(raw.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                    i += 1;
                }
                let attr_val = if raw.get(i) == Some(&b'=') {
                    i += 1;
                    while matches!(raw.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                        i += 1;
                    }
                    match raw.get(i) {
                        Some(&q @ (b'"' | b'\'')) => {
                            i += 1;
                            let vstart = i;
                            while let Some(&b) = raw.get(i) {
                                if b == q {
                                    break;
                                }
                                i += 1;
                            }
                            let vend = i;
                            if raw.get(i) == Some(&q) {
                                i += 1;
                            }
                            let s = std::str::from_utf8(&raw[vstart..vend]).ok()?;
                            unescape_html(s)
                        }
                        _ => {
                            let vstart = i;
                            while let Some(&b) = raw.get(i) {
                                if matches!(b, b'>' | b' ' | b'\t' | b'\r' | b'\n') {
                                    break;
                                }
                                i += 1;
                            }
                            let s = std::str::from_utf8(&raw[vstart..i]).ok()?;
                            unescape_html(s)
                        }
                    }
                } else {
                    String::new()
                };
                attrs.insert(attr_name, attr_val);
            }
        }
    }
    None
}

fn is_void_tag(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}
