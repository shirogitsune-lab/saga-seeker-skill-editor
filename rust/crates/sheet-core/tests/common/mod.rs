// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Shared synthetic HTML builders for R3-S2 9-section and 319-sheet-survey tests.
//!
//! Strictly synthetic data only; contains zero real character sheets or private assets.

#![allow(dead_code)]

pub const SAMPLE_WEBP_URI: &str =
    "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";
pub const SAMPLE_PNG_URI: &str =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

pub struct SyntheticSheetOptions<'a> {
    pub name_html: &'a str,
    pub name_json: &'a str,
    pub extra_data_members: &'a str,
    pub skills_json: &'a str,
    pub skills_html_lis: &'a str,
    pub personalities_json: &'a str,
    pub personalities_html_lis: &'a str,
    pub memories_json: &'a str,
    pub memories_html_lis: &'a str,
    pub icon_mime: &'a str,
    pub icon_uri: &'a str,
}

impl Default for SyntheticSheetOptions<'_> {
    fn default() -> Self {
        Self {
            name_html: "合成冒険者",
            name_json: "合成冒険者",
            extra_data_members: "",
            skills_json: "[]",
            skills_html_lis: "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
            personalities_json: "[]",
            personalities_html_lis: "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
            memories_json: "[]",
            memories_html_lis: "<li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li><li>&nbsp;</li>",
            icon_mime: "image/webp",
            icon_uri: SAMPLE_WEBP_URI,
        }
    }
}

pub fn build_synthetic_sheet(opt: &SyntheticSheetOptions<'_>) -> Vec<u8> {
    let extra = if opt.extra_data_members.is_empty() {
        String::new()
    } else {
        format!(",\r\n    {}", opt.extra_data_members)
    };
    format!(
        "<!DOCTYPE html>\r\n\
         <html lang=\"ja\">\n\
         <head><meta charset=\"UTF-8\"><title>R3-S2 Synthetic</title></head>\r\n\
         <body>\n\
         <h1 id=\"name-value\">{name_html}</h1>\r\n\
         <img id=\"icon-value\" src=\"{icon_uri}\">\n\
         <section id=\"detail\">\r\n\
           <div class=\"tab-content\" data-tab-key=\"Basic Settings\">一行目<br>二行目<br/>三行目<br />四行目</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Appearance\">黒髪</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Personality\">冷静</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Speaking Style\">丁寧語</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Background\">記録者</div>\n\
           <div class=\"tab-content\" data-tab-key=\"Special Skills &amp; Role\">調査</div>\r\n\
           <div class=\"tab-content\" data-tab-key=\"Other Traits\">（未入力）</div>\n\
         </section>\r\n\
         <ul id=\"abilities-value\">\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Strength\">筋力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">D</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Endurance\">耐久力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li></li><li></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">E</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Intelligence\">知力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li><li></li></ul><span class=\"parameter-rank\">C</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Willpower\">精神力</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li><li></li></ul><span class=\"parameter-rank\">B</span></li>\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Agility\">素早さ</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li></li></ul><span class=\"parameter-rank\">A</span></li>\r\n\
           <li><span class=\"ability-label\" data-i18n-key=\"Luck\">運</span><ul class=\"parameter-block\"><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li><li class=\"active\"></li></ul><span class=\"parameter-rank\">S</span></li>\n\
         </ul>\r\n\
         <ul id=\"skills-value\">{skills_html}</ul>\n\
         <ul id=\"personality-value\">{personalities_html}</ul>\r\n\
         <ul id=\"memories-value\">{memories_html}</ul>\n\
         <script id=\"character-sheet-data\" type=\"application/json\">\r\n\
         {{\n\
           \"formatVersion\": \"1.0.0\",\r\n\
           \"exportedAt\": \"2026-12-26T00:00:00.000Z\",\n\
           \"data\": {{\r\n\
             \"name\": \"{name_json}\",\n\
             \"profile\": {{\n\
               \"basicSettings\": \"一行目\\n二行目\\r\\n三行目\\n四行目\",\r\n\
               \"appearance\": \"黒髪\",\n\
               \"personality\": \"冷静\",\r\n\
               \"speechStyle\": \"丁寧語\",\n\
               \"background\": \"記録者\",\r\n\
               \"talentsAndRole\": \"調査\",\n\
               \"otherFeatures\": \"\"\r\n\
             }},\n\
             \"status\": {{\r\n\
               \"strength\": \"D\",\n\
               \"endurance\": \"E\",\r\n\
               \"intelligence\": \"C\",\n\
               \"mentalStrength\": \"B\",\r\n\
               \"agility\": \"A\",\n\
               \"luck\": \"S\",\r\n\
               \"charm\": \"E\"\n\
             }},\r\n\
             \"icon\": {{\n\
               \"mime\": \"{icon_mime}\",\r\n\
               \"dataUri\": \"{icon_uri}\"\n\
             }},\r\n\
             \"skills\": {skills_json},\n\
             \"personalities\": {personalities_json},\r\n\
             \"memories\": {memories_json}{extra}\n\
           }}\r\n\
         }}\n\
         </script>\r\n\
         </body>\n\
         </html>\r\n",
        name_html = opt.name_html,
        name_json = opt.name_json,
        icon_uri = opt.icon_uri,
        icon_mime = opt.icon_mime,
        skills_html = opt.skills_html_lis,
        skills_json = opt.skills_json,
        personalities_html = opt.personalities_html_lis,
        personalities_json = opt.personalities_json,
        memories_html = opt.memories_html_lis,
        memories_json = opt.memories_json,
        extra = extra,
    )
    .into_bytes()
}
