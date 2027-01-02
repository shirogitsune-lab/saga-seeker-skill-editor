// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Byte-preserving character sheet core for Saga & Seeker Character Sheet Editor (v3).
//!
//! Memory profile: allocation-conscious with explicit input size (`MAX_HTML_BYTES`)
//! and JSON nesting depth (`MAX_JSON_DEPTH`) bounds.

mod catalog;
mod escape;
mod html;
mod image_check;
mod image_pipeline;
mod json;
mod markdown;
mod models;
mod new_sheet;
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
pub use crate::image_check::{
    ExifOrientation, ICON_TARGET_SIZE, ICON_WEBP_DATA_URI_PREFIX, ImageFormat, ImagePreDecodeInfo,
    MAX_ADDITIONAL_ICON_LABEL_UTF16, MAX_ADDITIONAL_ICONS, MAX_IMAGE_DIMENSION,
    MAX_IMAGE_ENCODED_BYTES, MAX_IMAGE_ESTIMATED_PEAK_BYTES, MAX_IMAGE_PIXELS,
    PipelineMemoryEstimate, SquareCropRect, WEBP_OUTPUT_RESERVE_BYTES, center_square_crop,
    check_image_bounds, decode_validated_webp_data_uri, estimate_pipeline_peak_bytes,
    reject_external_url_or_svg, validate_additional_icon_label, validate_image_before_decode,
    validate_loadable_sub_icon_label, validate_square_crop, validate_webp_data_uri,
};
pub use crate::image_pipeline::{
    ConvertedWebpIcon, ICON_WEBP_QUALITY, LibwebpEncoder, WebpEncoder, convert_image_to_512_webp,
    convert_image_to_512_webp_with_encoder,
};
pub use crate::json::MAX_JSON_DEPTH;
pub use crate::markdown::{
    CANONICAL_H1, EMPTY_DISPLAY, MAX_MARKDOWN_BYTES, MEMORY_NOTICE, MarkdownFormatDetection,
    MarkdownFormatKind, MarkdownImportIssue, MarkdownImportPlan, MarkdownIssueSeverity,
    MarkdownSkill, NON_RESTORED_MARKDOWN_FIELDS, TEXT_END, TEXT_START, V1_MARKER, V2_MARKER,
    detect_markdown_format, parse_character_markdown, render_ai_markdown_v2,
    render_draft_ai_markdown_v2,
};
pub use crate::models::{
    IconInfo, MAX_MEMORY_EXTRA_ATTR_NAME_BYTES, MAX_MEMORY_EXTRA_ATTR_VALUE_BYTES,
    MAX_MEMORY_EXTRA_ATTRS, MAX_RAW_MEMORY_OBJECT_JSON_BYTES, MemoryEntry, MemoryField,
    MemoryHtmlPreservation, MemoryPreservationIssue, MemoryPreservationReport, MemoryRecord,
    MemoryTagEncoding, PersonalityEntry, PersonalityKeywordRecord, SkillClassification, SkillEntry,
    SkillKind, StatusField, StatusRank, SubIconInfo, VoiceEmptyKind, VoiceState, classify_skill,
    next_unused_sk_id,
};
pub use crate::new_sheet::{
    DEFAULT_MINIMAL_WEBP_ICON, NEW_SHEET_CSP, NEW_SHEET_FORMAT_VERSION, NewSheetInputs,
    create_blank_sheet_html, create_blank_sheet_html_with_name_reading,
    create_sheet_html_from_markdown_plan,
};
pub use crate::patch::{patch_memory_json_object, patch_sub_icon_label_in_object};
pub use crate::sheet::{
    CharacterSheet, CharacterSheetDraft, DiagnosticBaseline, MAX_HTML_BYTES, MAX_MEMORIES,
    NameReadingState, OriginalBytes, ProfileField, RenderedSheet, SectionDiagnostic, SectionName,
    Severity, VerificationReport, load_character_sheet, render_and_verify,
    sanitize_json_object_for_script, validate_memory_html_preservation,
    validate_raw_memory_object_json, validate_raw_sub_icon_object_json,
};
pub use crate::span::{ByteSpan, PatchOp, PatchPlan, PatchResult};

/// Structured error type for `sheet-core` operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("input HTML size ({actual} bytes) exceeds maximum ({max} bytes)")]
    InputTooLarge { actual: usize, max: usize },

    #[error("estimated peak memory ({estimated} bytes) exceeds maximum ({max} bytes)")]
    MemoryLimitExceeded { estimated: u64, max: u64 },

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
