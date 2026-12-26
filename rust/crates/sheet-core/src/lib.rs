// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Byte-preserving character sheet core for Saga & Seeker Skill Editor v3 (R3-S1).
//!
//! Memory profile: allocation-conscious with explicit input size (`MAX_HTML_BYTES`)
//! and JSON nesting depth (`MAX_JSON_DEPTH`) bounds.

mod catalog;
mod escape;
mod html;
mod json;
mod models;
mod patch;
mod sheet;
mod span;

use thiserror::Error;

pub use crate::catalog::{
    DefaultSkillCatalog, DefaultSkillRecord, MAX_VOICE_CSV_BYTES, PersonalityCatalog, VoiceCatalog,
    VoicePresetRecord, bundled_default_skill_catalog, bundled_personality_catalog,
    parse_default_skills_csv, parse_personality_catalog_csv, parse_voice_catalog_csv,
};
pub use crate::escape::{
    encode_html_attr, encode_html_text, encode_profile_html, encode_script_safe_json_string,
};
pub use crate::json::MAX_JSON_DEPTH;
pub use crate::models::{
    IconInfo, MemoryEntry, MemoryField, MemoryRecord, MemoryTagEncoding, PersonalityEntry,
    PersonalityKeywordRecord, SkillClassification, SkillEntry, SkillKind, StatusField, StatusRank,
    SubIconInfo, VoiceState, classify_skill, next_unused_sk_id,
};
pub use crate::sheet::{
    CharacterSheet, CharacterSheetDraft, DiagnosticBaseline, MAX_HTML_BYTES, MAX_MEMORIES,
    OriginalBytes, ProfileField, RenderedSheet, SectionDiagnostic, SectionName, Severity,
    VerificationReport, load_character_sheet, render_and_verify,
};
pub use crate::span::{ByteSpan, PatchOp, PatchPlan, PatchResult};

/// Structured error type for `sheet-core` operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("input HTML size ({actual} bytes) exceeds maximum ({max} bytes)")]
    InputTooLarge { actual: usize, max: usize },

    #[error("HTML structure error: {0}")]
    HtmlStructure(String),

    #[error("JSON parse error: {0}")]
    InvalidJson(String),

    #[error("JSON nesting depth exceeded maximum ({max_depth})")]
    JsonDepthExceeded { max_depth: usize },

    #[error("invalid byte span [{start}..{end}) for buffer of length {source_len}")]
    InvalidSpan {
        start: usize,
        end: usize,
        source_len: usize,
    },

    #[error("byte span arithmetic overflow")]
    SpanOverflow,

    #[error("overlapping patch spans: previous ended at {prev_end}, next started at {next_start}")]
    OverlappingPatch { prev_end: usize, next_start: usize },

    #[error(
        "immutable byte segment mismatch: original [{orig_start}..{orig_end}) vs updated [{new_start}..{new_end})"
    )]
    InvariantSegmentViolation {
        orig_start: usize,
        orig_end: usize,
        new_start: usize,
        new_end: usize,
    },

    #[error("whole sheet is read-only")]
    WholeSheetReadOnly,

    #[error("section '{}' is read-only", .0.as_str())]
    SectionReadOnly(SectionName),

    #[error("invalid edit operation: {0}")]
    InvalidEdit(String),

    #[error("explicit user consent required: {0}")]
    ConsentRequired(String),

    #[error("post-render validation failed: {0}")]
    PostRenderValidation(String),
}
