// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Bounded-depth, byte-exact JSON span parser with full duplicate-key detection.
//!
//! Tracks exact [`ByteSpan`]s for every value and object member relative to the JSON slice,
//! and records duplicate keys at every object level (ADR 0016).

use std::collections::HashSet;

use crate::CoreError;
use crate::span::ByteSpan;

/// Maximum JSON nesting depth to prevent stack exhaustion on malicious input.
pub const MAX_JSON_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonMember {
    pub key: String,
    pub key_span: ByteSpan,
    pub member_span: ByteSpan,
    pub value: JsonNode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonObject {
    pub members: Vec<JsonMember>,
    pub duplicate_keys: Vec<String>,
}

impl JsonObject {
    /// Returns the last member with `key` (matching standard JSON last-value-wins semantics).
    pub fn get(&self, key: &str) -> Option<&JsonMember> {
        self.members.iter().rev().find(|m| m.key == key)
    }

    pub fn has_duplicate_key(&self, key: &str) -> bool {
        self.duplicate_keys.iter().any(|k| k == key)
    }

    pub fn has_any_duplicate_keys(&self) -> bool {
        !self.duplicate_keys.is_empty()
    }

    /// Returns all direct members matching `key`.
    pub fn all_members(&self, key: &str) -> Vec<&JsonMember> {
        self.members.iter().filter(|m| m.key == key).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonKind {
    Null,
    Bool(bool),
    Number,
    String {
        value: String,
        has_lone_surrogate: bool,
    },
    Array(Vec<JsonNode>),
    Object(JsonObject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonNode {
    pub span: ByteSpan,
    pub kind: JsonKind,
}

impl JsonNode {
    pub fn as_object(&self) -> Option<&JsonObject> {
        match &self.kind {
            JsonKind::Object(obj) => Some(obj),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonNode]> {
        match &self.kind {
            JsonKind::Array(arr) => Some(arr),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            JsonKind::String { value, .. } => Some(value.as_str()),
            _ => None,
        }
    }

    pub fn has_lone_surrogate(&self) -> bool {
        matches!(
            &self.kind,
            JsonKind::String {
                has_lone_surrogate: true,
                ..
            }
        )
    }

    /// Returns `true` if this node or any nested descendant object contains duplicate JSON keys.
    pub fn contains_duplicate_keys(&self) -> bool {
        match &self.kind {
            JsonKind::Object(obj) => {
                obj.has_any_duplicate_keys()
                    || obj
                        .members
                        .iter()
                        .any(|m| m.value.contains_duplicate_keys())
            }
            JsonKind::Array(arr) => arr.iter().any(JsonNode::contains_duplicate_keys),
            _ => false,
        }
    }
}

pub fn parse_json(input: &[u8]) -> Result<JsonNode, CoreError> {
    if std::str::from_utf8(input).is_err() {
        return Err(CoreError::InvalidJson("JSON is not valid UTF-8".to_owned()));
    }
    let mut parser = Parser { input, pos: 0 };
    parser.skip_ws();
    let node = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != input.len() {
        return Err(CoreError::InvalidJson(format!(
            "trailing bytes after JSON value at byte {}",
            parser.pos
        )));
    }
    Ok(node)
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.input.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonNode, CoreError> {
        if depth > MAX_JSON_DEPTH {
            return Err(CoreError::JsonDepthExceeded {
                max_depth: MAX_JSON_DEPTH,
            });
        }
        let b = self
            .peek()
            .ok_or_else(|| CoreError::InvalidJson("unexpected end of JSON".to_owned()))?;
        match b {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => self.parse_string_node(),
            b't' => self.parse_literal(b"true", JsonKind::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonKind::Bool(false)),
            b'n' => self.parse_literal(b"null", JsonKind::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(CoreError::InvalidJson(format!(
                "unexpected byte 0x{other:02x} at position {}",
                self.pos
            ))),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], kind: JsonKind) -> Result<JsonNode, CoreError> {
        let start = self.pos;
        let end = start
            .checked_add(lit.len())
            .ok_or(CoreError::SpanOverflow)?;
        if self.input.get(start..end) != Some(lit) {
            return Err(CoreError::InvalidJson(format!(
                "invalid literal at position {start}"
            )));
        }
        self.pos = end;
        Ok(JsonNode {
            span: ByteSpan::new(start, end, self.input.len())?,
            kind,
        })
    }

    fn parse_number(&mut self) -> Result<JsonNode, CoreError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(CoreError::InvalidJson(format!(
                    "invalid number at position {start}"
                )));
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(CoreError::InvalidJson(format!(
                    "invalid fractional number at position {start}"
                )));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(CoreError::InvalidJson(format!(
                    "invalid exponent in number at position {start}"
                )));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(JsonNode {
            span: ByteSpan::new(start, self.pos, self.input.len())?,
            kind: JsonKind::Number,
        })
    }

    fn parse_string_raw(&mut self) -> Result<(ByteSpan, String, bool), CoreError> {
        let start = self.pos;
        if self.peek() != Some(b'"') {
            return Err(CoreError::InvalidJson(format!(
                "expected '\"' at position {start}"
            )));
        }
        self.pos += 1;
        let mut out = String::new();
        let mut has_lone_surrogate = false;

        while self.pos < self.input.len() {
            let b = self.input[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    let span = ByteSpan::new(start, self.pos, self.input.len())?;
                    return Ok((span, out, has_lone_surrogate));
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self.peek().ok_or_else(|| {
                        CoreError::InvalidJson("unterminated escape sequence".to_owned())
                    })?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code_unit = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code_unit) {
                                // High surrogate: check for following \uXXXX low surrogate
                                if self
                                    .input
                                    .get(self.pos..)
                                    .is_some_and(|s| s.starts_with(b"\\u"))
                                {
                                    let saved = self.pos;
                                    self.pos += 2;
                                    let low = self.parse_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let combined = 0x10000
                                            + (((code_unit as u32 - 0xD800) << 10)
                                                | (low as u32 - 0xDC00));
                                        if let Some(ch) = char::from_u32(combined) {
                                            out.push(ch);
                                        } else {
                                            has_lone_surrogate = true;
                                            out.push(char::REPLACEMENT_CHARACTER);
                                        }
                                    } else {
                                        self.pos = saved;
                                        has_lone_surrogate = true;
                                        out.push(char::REPLACEMENT_CHARACTER);
                                    }
                                } else {
                                    has_lone_surrogate = true;
                                    out.push(char::REPLACEMENT_CHARACTER);
                                }
                            } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                                has_lone_surrogate = true;
                                out.push(char::REPLACEMENT_CHARACTER);
                            } else if let Some(ch) = char::from_u32(code_unit as u32) {
                                out.push(ch);
                            } else {
                                return Err(CoreError::InvalidJson(
                                    "invalid unicode scalar".to_owned(),
                                ));
                            }
                        }
                        _ => {
                            return Err(CoreError::InvalidJson(format!(
                                "invalid escape byte 0x{esc:02x} at position {}",
                                self.pos - 1
                            )));
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(CoreError::InvalidJson(format!(
                        "unescaped control byte 0x{b:02x} at position {}",
                        self.pos
                    )));
                }
                _ => {
                    // Valid UTF-8 verified upfront; read until next quote, backslash, or control.
                    let rest = std::str::from_utf8(&self.input[self.pos..]).map_err(|_| {
                        CoreError::InvalidJson("invalid UTF-8 inside string".to_owned())
                    })?;
                    let mut consumed = 0;
                    for ch in rest.chars() {
                        if ch == '"' || ch == '\\' || (ch as u32) < 0x20 {
                            break;
                        }
                        out.push(ch);
                        consumed += ch.len_utf8();
                    }
                    self.pos += consumed;
                }
            }
        }
        Err(CoreError::InvalidJson(
            "unterminated JSON string".to_owned(),
        ))
    }

    fn parse_hex4(&mut self) -> Result<u16, CoreError> {
        let end = self.pos.checked_add(4).ok_or(CoreError::SpanOverflow)?;
        let hex_bytes = self
            .input
            .get(self.pos..end)
            .ok_or_else(|| CoreError::InvalidJson("truncated \\uXXXX escape".to_owned()))?;
        let hex_str = std::str::from_utf8(hex_bytes)
            .map_err(|_| CoreError::InvalidJson("non-UTF8 \\uXXXX escape".to_owned()))?;
        let val = u16::from_str_radix(hex_str, 16)
            .map_err(|_| CoreError::InvalidJson(format!("invalid \\uXXXX escape: {hex_str}")))?;
        self.pos = end;
        Ok(val)
    }

    fn parse_string_node(&mut self) -> Result<JsonNode, CoreError> {
        let (span, value, has_lone_surrogate) = self.parse_string_raw()?;
        Ok(JsonNode {
            span,
            kind: JsonKind::String {
                value,
                has_lone_surrogate,
            },
        })
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonNode, CoreError> {
        let start = self.pos;
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonNode {
                span: ByteSpan::new(start, self.pos, self.input.len())?,
                kind: JsonKind::Array(items),
            });
        }
        loop {
            self.skip_ws();
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonNode {
                        span: ByteSpan::new(start, self.pos, self.input.len())?,
                        kind: JsonKind::Array(items),
                    });
                }
                _ => {
                    return Err(CoreError::InvalidJson(format!(
                        "expected ',' or ']' in array at position {}",
                        self.pos
                    )));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonNode, CoreError> {
        let start = self.pos;
        self.pos += 1; // '{'
        self.skip_ws();
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        let mut duplicate_keys = Vec::new();

        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonNode {
                span: ByteSpan::new(start, self.pos, self.input.len())?,
                kind: JsonKind::Object(JsonObject {
                    members,
                    duplicate_keys,
                }),
            });
        }

        loop {
            self.skip_ws();
            let (key_span, key, _surrogate) = self.parse_string_raw()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(CoreError::InvalidJson(format!(
                    "expected ':' after object key at position {}",
                    self.pos
                )));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_value(depth)?;
            let member_span = ByteSpan::new(key_span.start(), value.span.end(), self.input.len())?;

            if !seen.insert(key.clone()) && !duplicate_keys.contains(&key) {
                duplicate_keys.push(key.clone());
            }
            members.push(JsonMember {
                key,
                key_span,
                member_span,
                value,
            });

            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonNode {
                        span: ByteSpan::new(start, self.pos, self.input.len())?,
                        kind: JsonKind::Object(JsonObject {
                            members,
                            duplicate_keys,
                        }),
                    });
                }
                _ => {
                    return Err(CoreError::InvalidJson(format!(
                        "expected ',' or '}}' in object at position {}",
                        self.pos
                    )));
                }
            }
        }
    }
}
