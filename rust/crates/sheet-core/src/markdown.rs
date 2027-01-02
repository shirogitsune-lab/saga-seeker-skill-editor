// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Lossy, AI-oriented Markdown format v2 exporter and conservative partial importer (R3-S4).
//!
//! Matches Python v2.3.0 (`27b38bf9`) `core/markdown_interchange.py` semantics:
//! - UTF-8 with optional BOM, NUL rejected, 8 MiB max size, LF line endings.
//! - 8 canonical lexical format classifications before semantic parsing.
//! - Legacy formats require explicit `allow_legacy == true` consent.
//! - Export includes all non-placeholder memories (including 7th+ JSON-only memories).
//! - Import restores only name, 7 profile fields, 6 visible statuses, catalog personalities,
//!   and up to 6 original skills (`sk1..skN`); images, memories, charm, original IDs,
//!   timestamps, voiceId, subIcons, protected attributes, and unknown fields are not restored.

use std::collections::{HashMap, HashSet};

use crate::CoreError;
use crate::catalog::PersonalityCatalog;
use crate::json::{JsonKind, parse_json};
use crate::models::{PersonalityKeywordRecord, StatusField, StatusRank};
use crate::sheet::{CharacterSheet, CharacterSheetDraft, ProfileField, render_and_verify};

pub const V2_MARKER: &str = "<!-- saga-seeker-ai-markdown:2 -->";
pub const V1_MARKER: &str = "<!-- saga-seeker-ai-markdown:1 -->";
pub const TEXT_START: &str = "<!-- saga-seeker-text:start -->";
pub const TEXT_END: &str = "<!-- saga-seeker-text:end -->";
pub const CANONICAL_H1: &str = "# Saga & Seeker キャラクター";
pub const MEMORY_NOTICE: &str =
    "> このセクションはAI参照用です。Markdownから新規作成しても思い出は復元されません。";
pub const MAX_MARKDOWN_BYTES: usize = 8 * 1024 * 1024;
pub const EMPTY_DISPLAY: &str = "（未入力）";

/// Fields that are deliberately NOT restored from Markdown import (for user preview).
pub const NON_RESTORED_MARKDOWN_FIELDS: &[&str] = &[
    "icon",
    "memories",
    "charm",
    "original_internal_ids",
    "timestamps",
    "voiceId",
    "subIcons",
    "protected_attributes",
    "unknown_fields",
];

const PROFILE_SPEC: [(ProfileField, &str); 7] = [
    (ProfileField::BasicSettings, "基本設定"),
    (ProfileField::Appearance, "外見"),
    (ProfileField::Personality, "性格"),
    (ProfileField::SpeechStyle, "口調"),
    (ProfileField::Background, "経歴"),
    (ProfileField::TalentsAndRole, "特技と役割"),
    (ProfileField::OtherFeatures, "その他の特徴"),
];

const STATUS_SPEC: [(StatusField, &str); 6] = [
    (StatusField::Strength, "筋力"),
    (StatusField::Endurance, "耐久力"),
    (StatusField::Intelligence, "知力"),
    (StatusField::MentalStrength, "精神力"),
    (StatusField::Agility, "素早さ"),
    (StatusField::Luck, "運"),
];

/// Lexical classifications that precede Markdown interpretation (8 canonical variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkdownFormatKind {
    CanonicalV2,
    LegacyMarkedV1,
    LegacyUnmarked,
    InvalidMarkerPosition,
    UnknownVersion,
    DuplicateMarker,
    MixedVersionMarkers,
    MalformedTextBlock,
}

impl MarkdownFormatKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CanonicalV2 => "canonical-v2",
            Self::LegacyMarkedV1 => "legacy-marked-v1",
            Self::LegacyUnmarked => "legacy-unmarked",
            Self::InvalidMarkerPosition => "invalid-marker-position",
            Self::UnknownVersion => "unknown-version",
            Self::DuplicateMarker => "duplicate-marker",
            Self::MixedVersionMarkers => "mixed-version-markers",
            Self::MalformedTextBlock => "malformed-text-block",
        }
    }

    pub const fn is_legacy(self) -> bool {
        matches!(self, Self::LegacyMarkedV1 | Self::LegacyUnmarked)
    }
}

/// Result of lexical format detection prior to semantic parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownFormatDetection {
    pub kind: MarkdownFormatKind,
    pub version: Option<String>,
    pub marker_line: Option<usize>,
}

/// Parsed skill entry from Markdown (becomes a new original `skN` skill on creation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownSkill {
    pub name: String,
    pub description: String,
}

/// Severity of an import preview issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownIssueSeverity {
    Warning,
    Error,
}

/// Single diagnostic issue produced during Markdown import preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownImportIssue {
    pub code: String,
    pub message: String,
    pub severity: MarkdownIssueSeverity,
}

impl MarkdownImportIssue {
    pub const fn is_error(&self) -> bool {
        matches!(self.severity, MarkdownIssueSeverity::Error)
    }
}

/// Full preview plan produced by parsing Markdown before committing to new-sheet creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownImportPlan {
    pub name: String,
    pub name_reading: Option<String>,
    pub profile: [(ProfileField, String); 7],
    pub status: [(StatusField, StatusRank); 6],
    pub personalities: Vec<PersonalityKeywordRecord>,
    pub skills: Vec<MarkdownSkill>,
    pub issues: Vec<MarkdownImportIssue>,
    pub format_kind: MarkdownFormatKind,
    pub memory_count: usize,
    pub non_restored_fields: Vec<&'static str>,
}

impl MarkdownImportPlan {
    /// Returns `true` iff no issue has `Error` severity.
    pub fn can_create(&self) -> bool {
        !self.issues.iter().any(|i| i.is_error())
    }

    pub const fn is_legacy(&self) -> bool {
        self.format_kind.is_legacy()
    }
}

/// Decodes and validates raw Markdown bytes (≤ 8 MiB, UTF-8 / UTF-8-SIG, no NUL, LF normalized).
fn decode_markdown(raw: &[u8]) -> Result<String, CoreError> {
    if raw.len() > MAX_MARKDOWN_BYTES {
        return Err(CoreError::InputTooLarge {
            actual: raw.len(),
            max: MAX_MARKDOWN_BYTES,
        });
    }
    let text = std::str::from_utf8(raw)
        .map_err(|_| CoreError::InvalidEdit("MarkdownはUTF-8で保存してください".to_owned()))?;
    let stripped = text.strip_prefix('\u{feff}').unwrap_or(text);
    if stripped.contains('\0') {
        return Err(CoreError::InvalidEdit(
            "MarkdownにNUL文字が含まれています".to_owned(),
        ));
    }
    Ok(stripped.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Classifies Markdown format markers into the 8 canonical categories without parsing character data.
pub fn detect_markdown_format(raw: &[u8]) -> Result<MarkdownFormatDetection, CoreError> {
    let text = decode_markdown(raw)?;
    Ok(detect_markdown_format_str(&text))
}

fn detect_markdown_format_str(text: &str) -> MarkdownFormatDetection {
    let mut in_text_block = false;
    let mut malformed_block = false;
    let mut markers: Vec<(String, usize)> = Vec::new();

    for (idx, line) in text.split('\n').enumerate() {
        let line_number = idx + 1;
        if in_text_block {
            if line == TEXT_END {
                in_text_block = false;
            }
            continue;
        }
        if line == TEXT_START {
            in_text_block = true;
            continue;
        }
        if line == TEXT_END {
            malformed_block = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("<!-- saga-seeker-ai-markdown:")
            && let Some(inner) = rest.strip_suffix("-->")
        {
            if let Some(ver) = inner.strip_suffix(' ')
                && !ver.is_empty()
                && !ver.chars().any(char::is_whitespace)
            {
                markers.push((ver.to_owned(), line_number));
            } else {
                markers.push((format!("invalid:{inner}"), line_number));
            }
        }
    }

    if in_text_block || malformed_block {
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::MalformedTextBlock,
            version: None,
            marker_line: None,
        };
    }

    let versions: HashSet<&str> = markers.iter().map(|(v, _)| v.as_str()).collect();
    if versions.len() > 1 {
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::MixedVersionMarkers,
            version: None,
            marker_line: None,
        };
    }
    if markers.len() > 1 {
        let (ver, line) = markers[0].clone();
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::DuplicateMarker,
            version: Some(ver),
            marker_line: Some(line),
        };
    }
    if markers.is_empty() {
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::LegacyUnmarked,
            version: None,
            marker_line: None,
        };
    }

    let (ver, line) = markers[0].clone();
    if ver != "1" && ver != "2" {
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::UnknownVersion,
            version: Some(ver),
            marker_line: Some(line),
        };
    }
    if line != 1 {
        return MarkdownFormatDetection {
            kind: MarkdownFormatKind::InvalidMarkerPosition,
            version: Some(ver),
            marker_line: Some(line),
        };
    }
    MarkdownFormatDetection {
        kind: if ver == "2" {
            MarkdownFormatKind::CanonicalV2
        } else {
            MarkdownFormatKind::LegacyMarkedV1
        },
        version: Some(ver),
        marker_line: Some(line),
    }
}

/// Renders a loaded [`CharacterSheet`] to UTF-8 AI-readable Markdown v2 (LF line endings),
/// including all non-placeholder memories (1..15+).
pub fn render_ai_markdown_v2(sheet: &CharacterSheet) -> Result<Vec<u8>, CoreError> {
    let mut lines: Vec<String> = vec![
        V2_MARKER.to_owned(),
        CANONICAL_H1.to_owned(),
        String::new(),
        "## キャラクター名".to_owned(),
    ];
    append_text_block(&mut lines, sheet.name_value().unwrap_or(""));
    if let Some(reading) = sheet.name_reading_value()
        && !reading.is_empty()
    {
        lines.push(String::new());
        lines.push("## 読み仮名".to_owned());
        append_text_block(&mut lines, reading);
    }

    lines.push(String::new());
    lines.push("## キャラクター詳細".to_owned());
    lines.push(String::new());
    for (field, label) in PROFILE_SPEC {
        lines.push(format!("### {label}"));
        append_text_block(&mut lines, sheet.profile_value(field).unwrap_or(""));
        lines.push(String::new());
    }

    lines.push("## 性格キーワード".to_owned());
    lines.push(String::new());
    for (idx, pk) in sheet.personalities().iter().enumerate() {
        lines.push(format!("- 枠{}: {}", idx + 1, pk.keyword.name));
    }
    lines.push(String::new());

    lines.push("## ステータス".to_owned());
    lines.push(String::new());
    for (field, label) in STATUS_SPEC {
        let rank = sheet
            .status_rank(field)
            .map(StatusRank::as_str)
            .unwrap_or("E");
        lines.push(format!("- {label}: {rank}"));
    }
    lines.push(String::new());

    lines.push("## スキル".to_owned());
    lines.push(String::new());
    let mut skill_num = 0usize;
    for sk in sheet.skills() {
        let sk_name = sk.name.as_deref().unwrap_or("");
        if sk_name.is_empty() {
            continue;
        }
        let sk_desc = sk.description.as_deref().unwrap_or("");
        skill_num += 1;
        lines.push(format!("### スキル {skill_num}"));
        lines.push("#### 名前".to_owned());
        append_text_block(&mut lines, sk_name);
        lines.push(String::new());
        lines.push("#### 説明".to_owned());
        append_text_block(&mut lines, sk_desc);
        lines.push(String::new());
    }

    lines.push("## 思い出".to_owned());
    lines.push(MEMORY_NOTICE.to_owned());
    lines.push(String::new());
    let mut mem_num = 0usize;
    for mem in sheet.memories() {
        if mem.record.is_placeholder {
            continue;
        }
        mem_num += 1;
        lines.push(format!("### 思い出 {mem_num}"));
        lines.push("#### タイトル".to_owned());
        append_text_block(&mut lines, &mem.record.title);
        for (heading, value) in [
            ("概要", mem.record.summary.as_str()),
            ("場所", mem.record.location.as_str()),
            ("意図", mem.record.intent.as_str()),
            ("結果", mem.record.outcome.as_str()),
        ] {
            lines.push(String::new());
            lines.push(format!("#### {heading}"));
            append_text_block(&mut lines, value);
        }
        lines.push(String::new());
        lines.push("#### タグ（JSON）".to_owned());
        lines.push(encode_compact_json_string_array(&mem.record.tags));
        lines.push(String::new());
    }

    if lines.last().is_some_and(|l| !l.is_empty()) {
        lines.push(String::new());
    }
    Ok(lines.join("\n").into_bytes())
}

/// Renders the current in-memory draft (reflecting unsaved edits) to UTF-8 AI-readable Markdown v2
/// without mutating `sheet`, baseline, undo history, or disk.
pub fn render_draft_ai_markdown_v2(
    sheet: &CharacterSheet,
    draft: &CharacterSheetDraft,
) -> Result<Vec<u8>, CoreError> {
    if !draft.has_changes() {
        return render_ai_markdown_v2(sheet);
    }
    let rendered = render_and_verify(sheet, draft)?;
    render_ai_markdown_v2(rendered.reloaded())
}

fn append_text_block(lines: &mut Vec<String>, value: &str) {
    let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
    lines.push(TEXT_START.to_owned());
    for line in normalized.split('\n') {
        if line == TEXT_START || line == TEXT_END {
            lines.push(format!("\\{line}"));
        } else {
            lines.push(line.replace('\\', "\\\\"));
        }
    }
    lines.push(TEXT_END.to_owned());
}

fn encode_compact_json_string_array(tags: &[String]) -> String {
    let mut out = String::from("[");
    for (idx, tag) in tags.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        // Standard compact JSON string encoding (matching Python json.dumps)
        out.push('"');
        for ch in tag.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\x08' => out.push_str("\\b"),
                '\x0c' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    out.push_str(&format!("\\u{:04x}", c as u32));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

/// Parses canonical v2 or (when `allow_legacy == true`) legacy Markdown into a preview plan.
pub fn parse_character_markdown(
    raw: &[u8],
    catalog: &PersonalityCatalog,
    allow_legacy: bool,
) -> Result<MarkdownImportPlan, CoreError> {
    let text = decode_markdown(raw)?;
    let detection = detect_markdown_format_str(&text);
    match detection.kind {
        MarkdownFormatKind::CanonicalV2 => parse_canonical_v2(&text, catalog),
        MarkdownFormatKind::LegacyMarkedV1 | MarkdownFormatKind::LegacyUnmarked => {
            if !allow_legacy {
                return Err(CoreError::ConsentRequired(
                    "旧形式Markdownです。内容を解析する前に「旧形式として解析する」を明示してください"
                        .to_owned(),
                ));
            }
            parse_legacy_markdown(&text, catalog, detection.kind)
        }
        MarkdownFormatKind::InvalidMarkerPosition => Err(CoreError::InvalidEdit(
            "AI向けMarkdown形式マーカーの位置が不正です".to_owned(),
        )),
        MarkdownFormatKind::UnknownVersion => Err(CoreError::InvalidEdit(
            "未知のAI向けMarkdown形式バージョンです".to_owned(),
        )),
        MarkdownFormatKind::DuplicateMarker => Err(CoreError::InvalidEdit(
            "AI向けMarkdown形式マーカーが重複しています".to_owned(),
        )),
        MarkdownFormatKind::MixedVersionMarkers => Err(CoreError::InvalidEdit(
            "異なるAI向けMarkdown形式マーカーが混在しています".to_owned(),
        )),
        MarkdownFormatKind::MalformedTextBlock => Err(CoreError::InvalidEdit(
            "Markdownテキストブロックが不正または未閉鎖です".to_owned(),
        )),
    }
}

struct LineCursor<'a> {
    lines: Vec<&'a str>,
    index: usize,
}

impl<'a> LineCursor<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            lines: text.split('\n').collect(),
            index: 0,
        }
    }

    fn current(&self) -> Option<&'a str> {
        self.lines.get(self.index).copied()
    }

    fn expect(&mut self, expected: &str) -> Result<(), CoreError> {
        match self.current() {
            Some(actual) if actual == expected => {
                self.index += 1;
                Ok(())
            }
            actual => Err(CoreError::InvalidEdit(format!(
                "AI向けMarkdown形式 v2の構造が不正です。{expected:?}が必要ですが{actual:?}でした"
            ))),
        }
    }

    fn skip_blank_lines(&mut self) {
        while self.current() == Some("") {
            self.index += 1;
        }
    }
}

fn parse_canonical_v2(
    text: &str,
    catalog: &PersonalityCatalog,
) -> Result<MarkdownImportPlan, CoreError> {
    let mut cursor = LineCursor::new(text);
    cursor.expect(V2_MARKER)?;
    cursor.expect(CANONICAL_H1)?;
    cursor.skip_blank_lines();

    cursor.expect("## キャラクター名")?;
    let name = parse_text_block(&mut cursor)?;
    if name.contains('\n') {
        return Err(CoreError::InvalidEdit(
            "キャラクター名は単一行で指定してください".to_owned(),
        ));
    }
    cursor.skip_blank_lines();

    let name_reading = if cursor.current() == Some("## 読み仮名") {
        cursor.index += 1;
        let nr = parse_text_block(&mut cursor)?;
        if nr.contains('\n') {
            return Err(CoreError::InvalidEdit(
                "読み仮名は単一行で指定してください".to_owned(),
            ));
        }
        cursor.skip_blank_lines();
        if nr.is_empty() { None } else { Some(nr) }
    } else {
        None
    };

    cursor.expect("## キャラクター詳細")?;
    cursor.skip_blank_lines();
    let mut profile_vals: Vec<(ProfileField, String)> = Vec::with_capacity(7);
    for (field, label) in PROFILE_SPEC {
        cursor.expect(&format!("### {label}"))?;
        let val = parse_text_block(&mut cursor)?;
        profile_vals.push((field, val));
        cursor.skip_blank_lines();
    }
    let profile: [(ProfileField, String); 7] = profile_vals.try_into().expect("7 profile fields");

    cursor.expect("## 性格キーワード")?;
    cursor.skip_blank_lines();
    let personalities = parse_canonical_personalities(&mut cursor, catalog)?;

    cursor.expect("## ステータス")?;
    cursor.skip_blank_lines();
    let mut status_vals: Vec<(StatusField, StatusRank)> = Vec::with_capacity(6);
    for (field, label) in STATUS_SPEC {
        let cur = cursor.current().unwrap_or("");
        let prefix = format!("- {label}: ");
        let Some(rank_str) = cur.strip_prefix(&prefix) else {
            return Err(CoreError::InvalidEdit(format!(
                "AI向けMarkdown形式 v2のステータス「{label}」が欠落しているか不正です"
            )));
        };
        let Some(rank) = StatusRank::parse(rank_str) else {
            return Err(CoreError::InvalidEdit(format!(
                "AI向けMarkdown形式 v2のステータス「{label}」が欠落しているか不正です"
            )));
        };
        status_vals.push((field, rank));
        cursor.index += 1;
    }
    let status: [(StatusField, StatusRank); 6] = status_vals.try_into().expect("6 status fields");
    cursor.skip_blank_lines();

    cursor.expect("## スキル")?;
    cursor.skip_blank_lines();
    let mut skills: Vec<MarkdownSkill> = Vec::new();
    while cursor.current() != Some("## 思い出") {
        if cursor.current().is_none() {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2の「思い出」セクションがありません".to_owned(),
            ));
        }
        let idx = skills.len() + 1;
        if idx > 6 {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2のスキルは6件までです".to_owned(),
            ));
        }
        cursor.expect(&format!("### スキル {idx}"))?;
        cursor.expect("#### 名前")?;
        let skill_name = parse_text_block(&mut cursor)?;
        if skill_name.contains('\n') {
            return Err(CoreError::InvalidEdit(format!(
                "スキル{idx}の名前は単一行で指定してください"
            )));
        }
        if skill_name.is_empty() {
            return Err(CoreError::InvalidEdit(format!(
                "スキル{idx}の名前が空欄です"
            )));
        }
        cursor.skip_blank_lines();
        cursor.expect("#### 説明")?;
        let description = parse_text_block(&mut cursor)?;
        cursor.skip_blank_lines();
        skills.push(MarkdownSkill {
            name: skill_name,
            description,
        });
    }

    cursor.expect("## 思い出")?;
    cursor.expect(MEMORY_NOTICE)?;
    cursor.skip_blank_lines();
    let memory_count = parse_canonical_memories(&mut cursor)?;
    cursor.skip_blank_lines();
    if cursor.current().is_some() {
        return Err(CoreError::InvalidEdit(
            "AI向けMarkdown形式 v2の末尾に未知の構造があります".to_owned(),
        ));
    }

    let mut issues = Vec::new();
    append_length_issues(&mut issues, &name, &profile, &skills);
    Ok(MarkdownImportPlan {
        name,
        name_reading,
        profile,
        status,
        personalities,
        skills,
        issues,
        format_kind: MarkdownFormatKind::CanonicalV2,
        memory_count,
        non_restored_fields: NON_RESTORED_MARKDOWN_FIELDS.to_vec(),
    })
}

fn parse_canonical_personalities(
    cursor: &mut LineCursor<'_>,
    catalog: &PersonalityCatalog,
) -> Result<Vec<PersonalityKeywordRecord>, CoreError> {
    let mut personalities: Vec<PersonalityKeywordRecord> = Vec::new();
    let mut seen_ids: HashSet<i64> = HashSet::new();
    while cursor.current() != Some("## ステータス") {
        let Some(cur) = cursor.current() else {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2の「ステータス」セクションがありません".to_owned(),
            ));
        };
        if cur.is_empty() {
            cursor.skip_blank_lines();
            if cursor.current() == Some("## ステータス") {
                break;
            }
            if cursor.current().is_some_and(|l| l.starts_with("## ")) {
                return Err(CoreError::InvalidEdit(
                    "AI向けMarkdown形式 v2では「## ステータス」が次のセクションです".to_owned(),
                ));
            }
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2の性格キーワード行間に空行を入れることはできません"
                    .to_owned(),
            ));
        }
        if cur.starts_with("## ") {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2では「## ステータス」が次のセクションです".to_owned(),
            ));
        }
        let expected_slot = personalities.len() + 1;
        let expected_prefix = format!("- 枠{expected_slot}: ");
        let Some(kw_name) = cur.strip_prefix(&expected_prefix) else {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2の性格キーワード枠が1から連続していません".to_owned(),
            ));
        };
        if expected_slot > 6 || kw_name.is_empty() {
            return Err(CoreError::InvalidEdit(
                "AI向けMarkdown形式 v2の性格キーワード枠が1から連続していません".to_owned(),
            ));
        }
        let Some(kw) = catalog.find_by_name(kw_name) else {
            return Err(CoreError::InvalidEdit(format!(
                "性格キーワード「{kw_name}」は既存カタログにありません"
            )));
        };
        if !seen_ids.insert(kw.id) {
            return Err(CoreError::InvalidEdit(
                "同じ性格キーワードを複数回取り込めません".to_owned(),
            ));
        }
        personalities.push(kw.clone());
        cursor.index += 1;
    }
    Ok(personalities)
}

fn parse_canonical_memories(cursor: &mut LineCursor<'_>) -> Result<usize, CoreError> {
    let mut memory_count = 0usize;
    let fields = ["タイトル", "概要", "場所", "意図", "結果"];
    while let Some(cur) = cursor.current() {
        if cur.is_empty() {
            cursor.skip_blank_lines();
            if cursor.current().is_none() {
                break;
            }
        }
        memory_count += 1;
        cursor.expect(&format!("### 思い出 {memory_count}"))?;
        for heading in fields {
            cursor.expect(&format!("#### {heading}"))?;
            parse_text_block(cursor)?;
            cursor.skip_blank_lines();
        }
        cursor.expect("#### タグ（JSON）")?;
        let Some(tags_line) = cursor.current() else {
            return Err(CoreError::InvalidEdit(format!(
                "思い出{memory_count}のタグ配列がありません"
            )));
        };
        let parsed = parse_json(tags_line.as_bytes()).map_err(|_| {
            CoreError::InvalidEdit(format!("思い出{memory_count}のタグ配列が不正です"))
        })?;
        match parsed.kind {
            JsonKind::Array(items)
                if items
                    .iter()
                    .all(|it| matches!(it.kind, JsonKind::String { .. })) => {}
            _ => {
                return Err(CoreError::InvalidEdit(format!(
                    "思い出{memory_count}のタグは文字列配列ではありません"
                )));
            }
        }
        cursor.index += 1;
        cursor.skip_blank_lines();
    }
    Ok(memory_count)
}

fn parse_text_block(cursor: &mut LineCursor<'_>) -> Result<String, CoreError> {
    cursor.expect(TEXT_START)?;
    let mut encoded_lines: Vec<&str> = Vec::new();
    loop {
        let Some(line) = cursor.current() else {
            return Err(CoreError::InvalidEdit(
                "Markdownテキストブロックが未閉鎖です".to_owned(),
            ));
        };
        if line == TEXT_END {
            cursor.index += 1;
            break;
        }
        if line == TEXT_START {
            return Err(CoreError::InvalidEdit(
                "Markdownテキストブロック内の開始マーカーはエスケープしてください".to_owned(),
            ));
        }
        encoded_lines.push(line);
        cursor.index += 1;
    }
    if encoded_lines.is_empty() {
        return Err(CoreError::InvalidEdit(
            "空文字はMarkdownテキストブロック内の空行で表現してください".to_owned(),
        ));
    }
    let mut decoded_lines = Vec::with_capacity(encoded_lines.len());
    for line in encoded_lines {
        decoded_lines.push(decode_text_line(line)?);
    }
    Ok(decoded_lines.join("\n"))
}

fn decode_text_line(line: &str) -> Result<String, CoreError> {
    if let Some(rest) = line.strip_prefix('\\')
        && (rest == TEXT_START || rest == TEXT_END)
    {
        return Ok(rest.to_owned());
    }
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            _ => {
                return Err(CoreError::InvalidEdit(
                    "Markdownテキストブロックに未知のエスケープがあります".to_owned(),
                ));
            }
        }
    }
    Ok(out)
}

fn parse_legacy_markdown(
    text: &str,
    catalog: &PersonalityCatalog,
    format_kind: MarkdownFormatKind,
) -> Result<MarkdownImportPlan, CoreError> {
    let lines: Vec<&str> = text.split('\n').collect();
    let (sections, mut issues) = split_legacy_h2_sections(&lines);

    let name_lines = sections
        .get("キャラクター名")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let name = legacy_field_value(name_lines);
    if name.contains('\n') {
        issues.push(err_issue(
            "legacy-multiline-name",
            "旧形式のキャラクター名を一意な単一行として解釈できません",
        ));
    }

    let detail_lines = sections
        .get("キャラクター詳細")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let recognized_profile: HashSet<&str> = PROFILE_SPEC.iter().map(|(_, l)| *l).collect();
    let (detail_fields, detail_issues) =
        split_legacy_h3_fields(detail_lines, &recognized_profile, "profile");
    issues.extend(detail_issues);
    let mut profile_vals: Vec<(ProfileField, String)> = Vec::with_capacity(7);
    for (field, label) in PROFILE_SPEC {
        match detail_fields.get(label) {
            None => {
                profile_vals.push((field, String::new()));
                issues.push(warn_issue(
                    "legacy-missing-profile",
                    &format!("旧形式の{label}がないため空欄になります"),
                ));
            }
            Some(flines) => {
                let val = legacy_field_value(flines);
                if val.is_empty() && flines.iter().any(|l| l.trim() == EMPTY_DISPLAY) {
                    issues.push(warn_issue(
                        "legacy-empty-marker",
                        &format!("{label}の「{EMPTY_DISPLAY}」を空欄として取り込みます"),
                    ));
                }
                profile_vals.push((field, val));
            }
        }
    }
    let profile: [(ProfileField, String); 7] = profile_vals.try_into().expect("7 profile fields");

    let mut status_map: HashMap<StatusField, StatusRank> = STATUS_SPEC
        .iter()
        .map(|(f, _)| (*f, StatusRank::E))
        .collect();
    let status_by_label: HashMap<&str, StatusField> =
        STATUS_SPEC.iter().map(|(f, l)| (*l, *f)).collect();
    let mut seen_status: HashSet<StatusField> = HashSet::new();
    for line in sections.get("ステータス").map(Vec::as_slice).unwrap_or(&[]) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix('-') else {
            issues.push(err_issue(
                "invalid-status-line",
                "旧形式のステータス行を一意に解釈できません",
            ));
            continue;
        };
        let rest = rest.trim();
        let Some((lbl, val)) = split_colon_pair(rest) else {
            issues.push(err_issue(
                "invalid-status-line",
                "旧形式のステータス行を一意に解釈できません",
            ));
            continue;
        };
        let Some(&field) = status_by_label.get(lbl) else {
            issues.push(err_issue(
                "unknown-status",
                &format!("未知のステータス項目です: {lbl}"),
            ));
            continue;
        };
        if !seen_status.insert(field) {
            issues.push(err_issue(
                "duplicate-status",
                &format!("ステータス「{lbl}」が重複しています"),
            ));
            continue;
        }
        let Some(rank) = StatusRank::parse(val) else {
            issues.push(err_issue(
                "invalid-status-rank",
                &format!("ステータス「{lbl}」はE～Sの値ではありません: {val:?}"),
            ));
            continue;
        };
        status_map.insert(field, rank);
    }
    for (field, label) in STATUS_SPEC {
        if !seen_status.contains(&field) {
            issues.push(warn_issue(
                "legacy-missing-status",
                &format!("旧形式の{label}がないためEになります"),
            ));
        }
    }
    let status: [(StatusField, StatusRank); 6] = STATUS_SPEC
        .iter()
        .map(|(f, _)| (*f, status_map[f]))
        .collect::<Vec<_>>()
        .try_into()
        .expect("6 status fields");

    let (personalities, pers_issues) = parse_legacy_personalities(
        sections
            .get("性格キーワード")
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        catalog,
    );
    issues.extend(pers_issues);
    if personalities.is_empty() {
        issues.push(warn_issue(
            "legacy-missing-personality",
            "旧形式に性格キーワードが指定されていません",
        ));
    }

    let (skills, skill_issues) =
        parse_legacy_skills(sections.get("スキル").map(Vec::as_slice).unwrap_or(&[]));
    issues.extend(skill_issues);

    let memory_count = parse_legacy_memory_count(
        sections.get("思い出").map(Vec::as_slice).unwrap_or(&[]),
        &mut issues,
    );

    if name.is_empty() && name_lines.iter().any(|l| l.trim() == EMPTY_DISPLAY) {
        issues.push(warn_issue(
            "legacy-empty-marker",
            &format!("キャラクター名の「{EMPTY_DISPLAY}」を空欄として取り込みます"),
        ));
    }
    issues.push(warn_issue(
        "legacy-image-not-restored",
        "旧形式から画像は復元されません",
    ));
    issues.push(warn_issue(
        "legacy-memories-not-restored",
        "旧形式から思い出は復元されません",
    ));

    append_length_issues(&mut issues, &name, &profile, &skills);
    Ok(MarkdownImportPlan {
        name,
        name_reading: None,
        profile,
        status,
        personalities,
        skills,
        issues,
        format_kind,
        memory_count,
        non_restored_fields: NON_RESTORED_MARKDOWN_FIELDS.to_vec(),
    })
}

fn parse_h2_heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("##")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let heading = rest.trim();
    if heading.is_empty() {
        None
    } else {
        Some(heading)
    }
}

fn parse_h3_heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("###")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let heading = rest.trim();
    if heading.is_empty() {
        None
    } else {
        Some(heading)
    }
}

fn split_legacy_h2_sections<'a>(
    lines: &[&'a str],
) -> (HashMap<&'a str, Vec<&'a str>>, Vec<MarkdownImportIssue>) {
    let recognized: HashSet<&str> = [
        "キャラクター名",
        "キャラクター詳細",
        "性格キーワード",
        "ステータス",
        "スキル",
        "思い出",
    ]
    .into_iter()
    .collect();
    let h3_allowed: HashSet<&str> = ["キャラクター詳細", "スキル", "思い出"]
        .into_iter()
        .collect();
    let mut sections: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
    let mut issues = Vec::new();
    let mut current: Option<&'a str> = None;

    for &line in lines {
        if let Some(heading) = parse_h2_heading(line) {
            if !recognized.contains(heading) {
                issues.push(err_issue(
                    "unknown-legacy-section",
                    &format!("旧形式に未知のセクション「{heading}」があります"),
                ));
                current = None;
            } else if sections.contains_key(heading) {
                issues.push(err_issue(
                    "duplicate-section",
                    &format!("セクション「{heading}」が重複しています"),
                ));
                current = None;
            } else {
                current = Some(heading);
                sections.insert(heading, Vec::new());
            }
            continue;
        }
        if let Some(h3) = parse_h3_heading(line) {
            match current {
                None => {
                    issues.push(err_issue(
                        "orphan-legacy-h3",
                        &format!("旧形式に所属先セクションのない項目「{h3}」があります"),
                    ));
                    continue;
                }
                Some(cur) if !h3_allowed.contains(cur) => {
                    issues.push(err_issue(
                        "invalid-legacy-h3-owner",
                        &format!("旧形式のセクション「{cur}」にはH3項目「{h3}」を置けません"),
                    ));
                    current = None;
                    continue;
                }
                Some(_) => {}
            }
        }
        if let Some(cur) = current
            && let Some(buf) = sections.get_mut(cur)
        {
            buf.push(line);
        }
    }
    (sections, issues)
}

fn split_legacy_h3_fields<'a>(
    lines: &[&'a str],
    recognized: &HashSet<&str>,
    code_prefix: &str,
) -> (HashMap<&'a str, Vec<&'a str>>, Vec<MarkdownImportIssue>) {
    let mut fields: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
    let mut issues = Vec::new();
    let mut current: Option<&'a str> = None;
    for &line in lines {
        if let Some(heading) = parse_h3_heading(line) {
            if !recognized.contains(heading) {
                issues.push(err_issue(
                    &format!("unknown-{code_prefix}-field"),
                    &format!("旧形式に未知の項目「{heading}」があります"),
                ));
                current = None;
            } else if fields.contains_key(heading) {
                issues.push(err_issue(
                    &format!("duplicate-{code_prefix}-field"),
                    &format!("項目「{heading}」が重複しています"),
                ));
                current = None;
            } else {
                current = Some(heading);
                fields.insert(heading, Vec::new());
            }
            continue;
        }
        if let Some(cur) = current
            && let Some(buf) = fields.get_mut(cur)
        {
            buf.push(line);
        }
    }
    (fields, issues)
}

fn split_colon_pair(s: &str) -> Option<(&str, &str)> {
    let pos = s.find([':', '：'])?;
    let sep_len = s[pos..].chars().next()?.len_utf8();
    Some((s[..pos].trim(), s[pos + sep_len..].trim()))
}

fn parse_legacy_personalities(
    lines: &[&str],
    catalog: &PersonalityCatalog,
) -> (Vec<PersonalityKeywordRecord>, Vec<MarkdownImportIssue>) {
    let mut slots: HashMap<usize, PersonalityKeywordRecord> = HashMap::new();
    let mut sequential_slot = 1usize;
    let mut issues = Vec::new();

    for &line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == EMPTY_DISPLAY {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix('-') else {
            issues.push(err_issue(
                "ambiguous-personality-line",
                "性格キーワード行を一意に解釈できません",
            ));
            continue;
        };
        let rest = rest.trim();
        enum ParsedSlot<'a> {
            Omitted,
            Explicit(usize),
            OutOfRange(&'a str),
        }
        let (parsed_slot, name) = if let Some(after_waku) = rest.strip_prefix('枠')
            && let Some((digits, kw)) = split_colon_pair(after_waku)
            && !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
        {
            match digits.parse::<usize>() {
                Ok(n) => (ParsedSlot::Explicit(n), kw),
                Err(_) => (ParsedSlot::OutOfRange(digits), kw),
            }
        } else {
            (ParsedSlot::Omitted, rest)
        };
        if name.is_empty() || name == EMPTY_DISPLAY {
            continue;
        }
        let Some(kw) = catalog.find_by_name(name) else {
            issues.push(err_issue(
                "unknown-personality",
                &format!("性格キーワード「{name}」は既存カタログにありません"),
            ));
            continue;
        };
        let slot = match parsed_slot {
            ParsedSlot::Explicit(s) => s,
            ParsedSlot::OutOfRange(raw_digits) => {
                issues.push(err_issue(
                    "personality-slot-range",
                    &format!("性格キーワードの枠番号は1～6です: {raw_digits}"),
                ));
                continue;
            }
            ParsedSlot::Omitted => {
                let s = sequential_slot;
                sequential_slot += 1;
                s
            }
        };
        if !(1..=6).contains(&slot) {
            issues.push(err_issue(
                "personality-slot-range",
                &format!("性格キーワードの枠番号は1～6です: {slot}"),
            ));
            continue;
        }
        if slots.contains_key(&slot) {
            issues.push(err_issue(
                "duplicate-personality-slot",
                &format!("性格キーワード枠{slot}が重複しています"),
            ));
            continue;
        }
        slots.insert(slot, kw.clone());
    }

    let mut seen_ids: HashSet<i64> = HashSet::new();
    if slots.values().any(|k| !seen_ids.insert(k.id)) {
        issues.push(err_issue(
            "duplicate-personality",
            "同じ性格キーワードを複数回取り込めません",
        ));
    }
    if let Some(&max_slot) = slots.keys().max()
        && (1..=max_slot).any(|s| !slots.contains_key(&s))
    {
        issues.push(err_issue(
            "personality-gap",
            "性格キーワードは枠1から空欄を作らず連続して指定してください",
        ));
    }
    let mut ordered_keys: Vec<usize> = slots.keys().copied().collect();
    ordered_keys.sort_unstable();
    let ordered = ordered_keys
        .into_iter()
        .map(|k| slots.remove(&k).unwrap())
        .collect();
    (ordered, issues)
}

fn parse_legacy_skills(lines: &[&str]) -> (Vec<MarkdownSkill>, Vec<MarkdownImportIssue>) {
    let has_h3 = lines.iter().any(|l| parse_h3_heading(l).is_some());
    if !has_h3 {
        let meaningful = lines.iter().any(|l| {
            let t = l.trim();
            !t.is_empty() && t != EMPTY_DISPLAY
        });
        if meaningful {
            return (
                Vec::new(),
                vec![err_issue(
                    "ambiguous-legacy-skill",
                    "旧形式の箇条書きスキルは説明との区別ができません",
                )],
            );
        }
        return (Vec::new(), Vec::new());
    }

    let mut skills = Vec::new();
    let mut issues = Vec::new();
    let mut current_name: Option<&str> = None;
    let mut current_desc: Vec<&str> = Vec::new();

    for &line in lines {
        if let Some(h3) = parse_h3_heading(line) {
            if let Some(name) = current_name.take() {
                skills.push(MarkdownSkill {
                    name: name.to_owned(),
                    description: legacy_field_value(&current_desc),
                });
                current_desc.clear();
            }
            current_name = Some(h3);
            continue;
        }
        if current_name.is_some() {
            current_desc.push(line);
        } else {
            let t = line.trim();
            if !t.is_empty() && t != EMPTY_DISPLAY {
                issues.push(err_issue(
                    "ambiguous-legacy-skill",
                    "旧形式のスキル見出しより前に解釈できない本文があります",
                ));
            }
        }
    }
    if let Some(name) = current_name {
        skills.push(MarkdownSkill {
            name: name.to_owned(),
            description: legacy_field_value(&current_desc),
        });
    }
    if skills.len() > 6 {
        issues.push(err_issue(
            "too-many-skills",
            &format!("スキルは6件まで取り込めます（{}件あります）", skills.len()),
        ));
    }
    (skills, issues)
}

fn parse_legacy_memory_count(lines: &[&str], issues: &mut Vec<MarkdownImportIssue>) -> usize {
    let h3_count = lines
        .iter()
        .filter(|l| parse_h3_heading(l).is_some())
        .count();
    let bullet_count = lines
        .iter()
        .filter(|l| {
            let t = l.trim();
            t.starts_with('-') && !t[1..].trim().is_empty()
        })
        .count();
    if h3_count > 0 && bullet_count > 0 {
        issues.push(err_issue(
            "ambiguous-legacy-memory-format",
            "旧形式の思い出にH3形式と箇条書き形式が混在しているため件数を一意に解釈できません",
        ));
        return 0;
    }
    if h3_count > 0 { h3_count } else { bullet_count }
}

fn legacy_field_value(lines: &[&str]) -> String {
    let mut start = 0usize;
    let mut end = lines.len();
    while start < end && lines[start].trim().is_empty() {
        start += 1;
    }
    while end > start && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let joined = lines[start..end].join("\n");
    if joined == EMPTY_DISPLAY {
        String::new()
    } else {
        joined
    }
}

fn append_length_issues(
    issues: &mut Vec<MarkdownImportIssue>,
    name: &str,
    profile: &[(ProfileField, String); 7],
    skills: &[MarkdownSkill],
) {
    let name_len = name.chars().count();
    if name_len > 20 {
        issues.push(warn_issue(
            "name-length",
            &format!("キャラクター名が20文字を超えています（{name_len}文字）"),
        ));
    }
    for ((_, label), (_, val)) in PROFILE_SPEC.iter().zip(profile.iter()) {
        let len = val.chars().count();
        if len > 1000 {
            issues.push(warn_issue(
                "profile-length",
                &format!("{label}が1000文字を超えています（{len}文字）"),
            ));
        }
    }
    for (idx, sk) in skills.iter().enumerate() {
        let n_len = sk.name.chars().count();
        if n_len > 1000 {
            issues.push(warn_issue(
                "skill-length",
                &format!(
                    "スキル{}の名前が1000文字を超えています（{n_len}文字）",
                    idx + 1
                ),
            ));
        }
        let d_len = sk.description.chars().count();
        if d_len > 1000 {
            issues.push(warn_issue(
                "skill-length",
                &format!(
                    "スキル{}の説明が1000文字を超えています（{d_len}文字）",
                    idx + 1
                ),
            ));
        }
    }
}

fn warn_issue(code: &str, message: &str) -> MarkdownImportIssue {
    MarkdownImportIssue {
        code: code.to_owned(),
        message: message.to_owned(),
        severity: MarkdownIssueSeverity::Warning,
    }
}

fn err_issue(code: &str, message: &str) -> MarkdownImportIssue {
    MarkdownImportIssue {
        code: code.to_owned(),
        message: message.to_owned(),
        severity: MarkdownIssueSeverity::Error,
    }
}
