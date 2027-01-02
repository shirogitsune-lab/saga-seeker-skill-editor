// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Pure, deterministic new character-sheet HTML generator (ADR 0007 / Phase 0 schema, R3-S4).
//!
//! Caller injects `character_id` and `exported_at` so `sheet-core` performs zero clock/RNG I/O.

use crate::CoreError;
use crate::escape::{encode_html_attr, encode_html_text, encode_script_safe_json_string};
use crate::image_check::{
    ICON_WEBP_DATA_URI_PREFIX, ImageFormat, encode_standard_base64, validate_image_before_decode,
};
use crate::markdown::MarkdownImportPlan;
use crate::models::{PersonalityKeywordRecord, StatusField, StatusRank};
use crate::sheet::{ProfileField, load_character_sheet};

/// Canonical ADR 0007 / Phase 0 formatVersion for newly generated sheets.
pub const NEW_SHEET_FORMAT_VERSION: &str = "1.0.0";
/// Canonical CSP header for generated self-contained sheets.
pub const NEW_SHEET_CSP: &str = "default-src 'none'; img-src data:; style-src 'unsafe-inline'";
/// Number of visible HTML list slots for skills, personalities, and memories.
const VISIBLE_SLOT_COUNT: usize = 6;

/// Minimal valid 1×1 transparent WebP bytes for deterministic tests / fallback default icon.
pub const DEFAULT_MINIMAL_WEBP_ICON: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4c,
    0x17, 0x00, 0x00, 0x00, 0x2f, 0x00, 0x00, 0x00, 0x10, 0x07, 0x10, 0x11, 0x11, 0x88, 0x88, 0xfe,
    0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Injected deterministic identity and timestamp inputs for new sheet generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSheetInputs {
    /// Canonical `data.characterId`, e.g. `<uuid4_lower>_<YYYY-MM-DD>`.
    pub character_id: String,
    /// Canonical `exportedAt`, e.g. `2026-07-24T12:34:56.7890120Z`.
    pub exported_at: String,
}

impl NewSheetInputs {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.character_id.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "character_id must not be empty".to_owned(),
            ));
        }
        if self.exported_at.trim().is_empty() {
            return Err(CoreError::InvalidEdit(
                "exported_at must not be empty".to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
struct NewSheetIdentity<'a> {
    name: &'a str,
    name_reading: Option<&'a str>,
}

#[derive(Debug, Clone)]
struct NewSkillSpec {
    id: String,
    name: String,
    description: String,
}

/// Generates a blank, ADR 0007-compliant character sheet HTML byte buffer (omits `nameReading`
/// for byte-for-byte parity with Python v2.3.0).
pub fn create_blank_sheet_html(
    icon_webp: &[u8],
    inputs: &NewSheetInputs,
) -> Result<Vec<u8>, CoreError> {
    create_blank_sheet_html_with_name_reading(icon_webp, inputs, None)
}

/// Generates a blank ADR 0007-compliant character sheet HTML byte buffer with optional `data.nameReading`.
pub fn create_blank_sheet_html_with_name_reading(
    icon_webp: &[u8],
    inputs: &NewSheetInputs,
    name_reading: Option<&str>,
) -> Result<Vec<u8>, CoreError> {
    inputs.validate()?;
    let empty_profile = [
        (ProfileField::BasicSettings, String::new()),
        (ProfileField::Appearance, String::new()),
        (ProfileField::Personality, String::new()),
        (ProfileField::SpeechStyle, String::new()),
        (ProfileField::Background, String::new()),
        (ProfileField::TalentsAndRole, String::new()),
        (ProfileField::OtherFeatures, String::new()),
    ];
    let default_status = [
        (StatusField::Strength, StatusRank::E),
        (StatusField::Endurance, StatusRank::E),
        (StatusField::Intelligence, StatusRank::E),
        (StatusField::MentalStrength, StatusRank::E),
        (StatusField::Agility, StatusRank::E),
        (StatusField::Luck, StatusRank::E),
    ];
    render_new_sheet_html(
        NewSheetIdentity {
            name: "",
            name_reading,
        },
        &empty_profile,
        &default_status,
        &[],
        &[],
        icon_webp,
        inputs,
    )
}

/// Generates a new ADR 0007-compliant character sheet HTML byte buffer from a validated
/// [`MarkdownImportPlan`].
pub fn create_sheet_html_from_markdown_plan(
    plan: &MarkdownImportPlan,
    icon_webp: &[u8],
    inputs: &NewSheetInputs,
) -> Result<Vec<u8>, CoreError> {
    inputs.validate()?;
    if !plan.can_create() {
        let errs: Vec<&str> = plan
            .issues
            .iter()
            .filter(|i| i.is_error())
            .map(|i| i.message.as_str())
            .collect();
        return Err(CoreError::InvalidEdit(if errs.is_empty() {
            "Markdownの取り込み条件を満たしていません".to_owned()
        } else {
            errs.join("; ")
        }));
    }
    let skills: Vec<NewSkillSpec> = plan
        .skills
        .iter()
        .enumerate()
        .map(|(idx, s)| NewSkillSpec {
            id: format!("sk{}", idx + 1),
            name: s.name.clone(),
            description: s.description.clone(),
        })
        .collect();
    render_new_sheet_html(
        NewSheetIdentity {
            name: &plan.name,
            name_reading: plan.name_reading.as_deref(),
        },
        &plan.profile,
        &plan.status,
        &skills,
        &plan.personalities,
        icon_webp,
        inputs,
    )
}

fn html_text(s: &str) -> String {
    String::from_utf8(encode_html_text(s)).expect("UTF-8 HTML text")
}

fn html_attr(s: &str) -> String {
    String::from_utf8(encode_html_attr(s)).expect("UTF-8 HTML attr")
}

fn json_str(s: &str) -> String {
    String::from_utf8(encode_script_safe_json_string(s)).expect("UTF-8 JSON string")
}

fn render_new_sheet_html(
    identity: NewSheetIdentity<'_>,
    profile: &[(ProfileField, String); 7],
    status: &[(StatusField, StatusRank); 6],
    skills: &[NewSkillSpec],
    personalities: &[PersonalityKeywordRecord],
    icon_webp: &[u8],
    inputs: &NewSheetInputs,
) -> Result<Vec<u8>, CoreError> {
    if icon_webp.is_empty() {
        return Err(CoreError::InvalidEdit(
            "default icon bytes must not be empty".to_owned(),
        ));
    }
    validate_image_before_decode(icon_webp, Some(ImageFormat::Webp))?;
    let icon_uri = format!(
        "{ICON_WEBP_DATA_URI_PREFIX}{}",
        encode_standard_base64(icon_webp)
    );

    // Build HTML sections matching Python `phase0_candidate_sheet.py::render_candidate_html`.
    let profile_meta: [(ProfileField, &str, &str); 7] = [
        (ProfileField::BasicSettings, "Basic Settings", "基本設定"),
        (ProfileField::Appearance, "Appearance", "外見"),
        (ProfileField::Personality, "Personality", "性格"),
        (ProfileField::SpeechStyle, "Speaking Style", "口調"),
        (ProfileField::Background, "Background", "経歴"),
        (
            ProfileField::TalentsAndRole,
            "Special Skills & Role",
            "特技と役割",
        ),
        (ProfileField::OtherFeatures, "Other Traits", "その他の特徴"),
    ];
    let mut profile_html_lines = Vec::with_capacity(7);
    for ((field, tab_key, label), (pfield, value)) in profile_meta.iter().zip(profile.iter()) {
        debug_assert_eq!(field, pfield);
        profile_html_lines.push(format!(
            "        <section class=\"profile-field\"><h3>{}</h3><div class=\"tab-content\" data-tab-key=\"{}\">{}</div></section>",
            html_text(label),
            html_attr(tab_key),
            display_html_text(value),
        ));
    }
    let profile_html = profile_html_lines.join("\n");

    let status_meta: [(StatusField, &str, &str); 6] = [
        (StatusField::Strength, "Strength", "筋力"),
        (StatusField::Endurance, "Endurance", "耐久力"),
        (StatusField::Intelligence, "Intelligence", "知力"),
        (StatusField::MentalStrength, "Willpower", "精神力"),
        (StatusField::Agility, "Agility", "素早さ"),
        (StatusField::Luck, "Luck", "運"),
    ];
    let mut status_html_lines = Vec::with_capacity(6);
    for ((field, i18n_key, label), (sfield, rank)) in status_meta.iter().zip(status.iter()) {
        debug_assert_eq!(field, sfield);
        status_html_lines.push(render_status_li(i18n_key, label, *rank));
    }
    let status_html = status_html_lines.join("\n");

    let mut skills_html_lines = Vec::with_capacity(VISIBLE_SLOT_COUNT);
    for idx in 0..VISIBLE_SLOT_COUNT {
        if let Some(sk) = skills.get(idx) {
            skills_html_lines.push(format!(
                "      <li data-skill-id=\"{}\" data-skill-name=\"{}\" data-skill-type=\"\" data-skill-description=\"{}\">{}</li>",
                html_attr(&sk.id),
                html_attr(&sk.name),
                html_attr(&sk.description),
                html_text(&sk.name),
            ));
        } else {
            skills_html_lines.push("      <li>&nbsp;</li>".to_owned());
        }
    }
    let skills_html = skills_html_lines.join("\n");

    let mut pers_html_lines = Vec::with_capacity(VISIBLE_SLOT_COUNT);
    for idx in 0..VISIBLE_SLOT_COUNT {
        if let Some(pk) = personalities.get(idx) {
            pers_html_lines.push(format!("      <li>{}</li>", html_text(&pk.name)));
        } else {
            pers_html_lines.push("      <li>&nbsp;</li>".to_owned());
        }
    }
    let personalities_html = pers_html_lines.join("\n");

    let memories_html = (0..VISIBLE_SLOT_COUNT)
        .map(|_| "      <li>&nbsp;</li>")
        .collect::<Vec<_>>()
        .join("\n");

    // Build script-safe JSON matching ADR 0007 / Phase 0 schema.
    let json_text = build_new_sheet_json(
        identity,
        profile,
        status,
        skills,
        personalities,
        &icon_uri,
        inputs,
    );

    let html = format!(
        r#"<!doctype html>
<html lang="ja">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="{csp}">
  <title>Saga &amp; Seeker Phase 0 Candidate</title>
  <style>
    :root {{ color-scheme: dark; font-family: system-ui, sans-serif; }}
    * {{ box-sizing: border-box; }}
    body {{ margin: 0; background: #16181d; color: #f6f1e7; }}
    main {{ width: min(1100px, 100%); margin: auto; padding: 24px; }}
    .panel {{ border: 1px solid #8b7448; background: #22252b; padding: 18px; margin: 0 0 18px; }}
    h1, h2, h3 {{ color: #e5bf6a; }}
    h1 {{ margin-top: 0; }}
    h3 {{ font-size: 0.95rem; margin-bottom: 6px; }}
    #identity {{ display: grid; grid-template-columns: 160px 1fr; gap: 20px; align-items: center; }}
    #icon-value {{ width: 144px; height: 144px; object-fit: cover; border: 1px solid #aa8c50; }}
    #name-value {{ font-size: 1.5rem; overflow-wrap: anywhere; }}
    #profile-value {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }}
    .profile-field {{ border-top: 1px solid #555; }}
    .tab-content {{ white-space: pre-wrap; overflow-wrap: anywhere; }}
    #abilities-value, .item-list {{ list-style: none; margin: 0; padding: 0; }}
    #abilities-value {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 10px; }}
    .parameter {{ display: grid; grid-template-columns: 6em 1fr 2em; align-items: center; gap: 8px; }}
    .parameter-block {{ display: grid; grid-template-columns: repeat(6, 1fr); gap: 3px; list-style: none; padding: 0; }}
    .parameter-block li {{ height: 7px; background: #555; }}
    .parameter-block li.active {{ background: #d8ae51; }}
    .item-list {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }}
    .item-list > li {{ min-height: 2.5em; padding: 8px; border-bottom: 1px solid #555; white-space: pre-wrap; overflow-wrap: anywhere; }}
    @media (max-width: 700px) {{
      #identity {{ grid-template-columns: 1fr; }}
      .item-list {{ grid-template-columns: 1fr; }}
    }}
  </style>
</head>
<body>
<main>
  <h1>Phase 0 独自互換シート候補</h1>
  <section id="identity" class="panel">
    <img id="icon-value" src="{icon_src}" alt="キャラクターアイコン">
    <div><h2>キャラクター名</h2><div id="name-value" class="contents">{name_html}</div></div>
  </section>
  <section id="detail" class="panel">
    <h2>プロフィール</h2>
    <div id="profile-value">
{profile_html}
    </div>
  </section>
  <section id="abilities" class="panel">
    <h2>ステータス</h2>
    <ul id="abilities-value">
{status_html}
    </ul>
  </section>
  <section id="skills" class="panel">
    <h2>スキル</h2>
    <ul id="skills-value" class="item-list grid">
{skills_html}
    </ul>
  </section>
  <section id="personality" class="panel">
    <h2>性格キーワード</h2>
    <ul id="personality-value" class="item-list grid">
{personalities_html}
    </ul>
  </section>
  <section id="memories" class="panel">
    <h2>思い出</h2>
    <ul id="memories-value" class="item-list grid">
{memories_html}
    </ul>
  </section>
</main>
<script id="character-sheet-data" type="application/json">{json_text}</script>
</body>
</html>
"#,
        csp = NEW_SHEET_CSP,
        icon_src = html_attr(&icon_uri),
        name_html = display_html_text(identity.name),
    );
    let bytes = html.into_bytes();

    // Self-verify round-trip loadability before returning.
    let loaded = load_character_sheet(bytes.clone())?;
    if loaded.whole_sheet_read_only() {
        return Err(CoreError::PostRenderValidation(
            "newly generated sheet failed reload validation (whole sheet read-only)".to_owned(),
        ));
    }
    Ok(bytes)
}

fn display_html_text(value: &str) -> String {
    if value.is_empty() {
        "（未入力）".to_owned()
    } else {
        html_text(value)
    }
}

fn render_status_li(i18n_key: &str, label: &str, rank: StatusRank) -> String {
    let active_count = rank.active_count();
    let mut blocks = Vec::with_capacity(6);
    for idx in 0..6 {
        if idx < active_count {
            blocks.push("          <li class=\"active\"></li>");
        } else {
            blocks.push("          <li></li>");
        }
    }
    format!(
        "      <li class=\"parameter\">\n        <span class=\"ability-label\" data-i18n-key=\"{}\">{}</span>\n        <ul class=\"parameter-block\">\n{}\n        </ul>\n        <span class=\"parameter-rank\">{}</span>\n      </li>",
        html_attr(i18n_key),
        html_text(label),
        blocks.join("\n"),
        rank.as_str(),
    )
}

fn build_new_sheet_json(
    identity: NewSheetIdentity<'_>,
    profile: &[(ProfileField, String); 7],
    status: &[(StatusField, StatusRank); 6],
    skills: &[NewSkillSpec],
    personalities: &[PersonalityKeywordRecord],
    icon_uri: &str,
    inputs: &NewSheetInputs,
) -> String {
    let s = json_str;
    let rank_of = |f: StatusField| -> &'static str {
        status
            .iter()
            .find(|(sf, _)| *sf == f)
            .map(|(_, r)| r.as_str())
            .unwrap_or("E")
    };
    let prof_of = |f: ProfileField| -> &str {
        profile
            .iter()
            .find(|(pf, _)| *pf == f)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };

    let skills_json = if skills.is_empty() {
        "[]".to_owned()
    } else {
        let items: Vec<String> = skills
            .iter()
            .map(|sk| {
                format!(
                    "      {{\n        \"id\": {},\n        \"name\": {},\n        \"description\": {},\n        \"type\": \"\",\n        \"key\": \"\"\n      }}",
                    s(&sk.id),
                    s(&sk.name),
                    s(&sk.description),
                )
            })
            .collect();
        format!("[\n{}\n    ]", items.join(",\n"))
    };

    let pers_json = if personalities.is_empty() {
        "[]".to_owned()
    } else {
        let items: Vec<String> = personalities
            .iter()
            .map(|pk| {
                format!(
                    "      {{\n        \"id\": {},\n        \"name\": {},\n        \"type\": {},\n        \"karma\": {}\n      }}",
                    pk.id,
                    s(&pk.name),
                    s(&pk.keyword_type),
                    s(&pk.karma),
                )
            })
            .collect();
        format!("[\n{}\n    ]", items.join(",\n"))
    };

    let name_reading_line = match identity.name_reading {
        Some(nr) if !nr.is_empty() => format!("    \"nameReading\": {},\n", s(nr)),
        _ => String::new(),
    };

    format!(
        "{{\n  \"formatVersion\": {},\n  \"exportedAt\": {},\n  \"data\": {{\n    \"characterId\": {},\n    \"name\": {},\n{name_reading_line}    \"profile\": {{\n      \"basicSettings\": {},\n      \"appearance\": {},\n      \"personality\": {},\n      \"speechStyle\": {},\n      \"background\": {},\n      \"talentsAndRole\": {},\n      \"otherFeatures\": {}\n    }},\n    \"status\": {{\n      \"strength\": {},\n      \"endurance\": {},\n      \"intelligence\": {},\n      \"mentalStrength\": {},\n      \"agility\": {},\n      \"charm\": \"E\",\n      \"luck\": {}\n    }},\n    \"skills\": {},\n    \"personalities\": {},\n    \"memories\": [],\n    \"icon\": {{\n      \"mime\": \"image/webp\",\n      \"dataUri\": {}\n    }}\n  }}\n}}",
        s(NEW_SHEET_FORMAT_VERSION),
        s(&inputs.exported_at),
        s(&inputs.character_id),
        s(identity.name),
        s(prof_of(ProfileField::BasicSettings)),
        s(prof_of(ProfileField::Appearance)),
        s(prof_of(ProfileField::Personality)),
        s(prof_of(ProfileField::SpeechStyle)),
        s(prof_of(ProfileField::Background)),
        s(prof_of(ProfileField::TalentsAndRole)),
        s(prof_of(ProfileField::OtherFeatures)),
        s(rank_of(StatusField::Strength)),
        s(rank_of(StatusField::Endurance)),
        s(rank_of(StatusField::Intelligence)),
        s(rank_of(StatusField::MentalStrength)),
        s(rank_of(StatusField::Agility)),
        s(rank_of(StatusField::Luck)),
        skills_json,
        pers_json,
        s(icon_uri),
    )
}
