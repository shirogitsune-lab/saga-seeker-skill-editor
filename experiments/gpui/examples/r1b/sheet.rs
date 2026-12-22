//! Allocation-conscious, deliberately closed grammar for one synthetic profile.
//! Each retained span must match exactly. Never search arbitrary HTML for a key.
use super::trial::SAMPLE;
use std::fmt::Write;

const HEAD: &str = concat!(
    "<!doctype html>\r\n",
    r#"<html><body><div id="name-value">Probe</div><div id="detail"><div class="tab-content" data-x="keep" data-tab-key="Basic Settings">"#
);
const BETWEEN: &str = concat!(
    r#"</div><div class="tab-content" data-tab-key="Appearance">a</div>"#,
    r#"<div class="tab-content" data-tab-key="Personality">b</div>"#,
    r#"<div class="tab-content" data-tab-key="Speaking Style">c</div>"#,
    r#"<div class="tab-content" data-tab-key="Background">d</div>"#,
    r#"<div class="tab-content" data-tab-key="Special Skills &amp; Role">e</div>"#,
    r#"<div class="tab-content" data-tab-key="Other Traits">f</div></div>"#,
    r#"<ul id="skills-value"><li data-skill-id="ai-X" data-skill-name="X" data-skill-type="" data-skill-description="x">Mismatch</li>"#,
    "<li></li><li></li><li></li><li></li><li></li></ul>\r\n",
    r#"<ul id="personality-value"><li></li><li></li><li></li><li></li><li></li><li></li></ul>"#,
    r#"<script id="character-sheet-data" type="application/json">{"formatVersion":"1.0.0","exportedAt":"2026-01-01T00:00:00Z","data":{"name":"Probe","profile":{"basicSettings": "#
);
const TAIL: &str = concat!(
    r#","appearance":"a","personality":"b","speechStyle":"c","background":"d","talentsAndRole":"e","otherFeatures":"f"},"status":{},"#,
    r#""skills":[{"id":"ai-X","name":"X","description":"x","type":"","key":"","extra":true}],"personalities":[],"memories":[],"icon":{},"future":{ "untouched":42 }}}</script></body></html>"#
);

pub(super) fn sample() -> String {
    format!("{HEAD}{SAMPLE}{BETWEEN}\"{SAMPLE}\"{TAIL}")
}

#[derive(Debug)]
pub(super) struct ReadOnly;

fn display(value: &str) -> String {
    value
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

fn token(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '<' | '>' | '&' | '\0'..='\x1f' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn reload(raw: &str) -> Result<String, ReadOnly> {
    let (html, json) = raw
        .strip_prefix(HEAD)
        .and_then(|s| s.strip_suffix(TAIL))
        .and_then(|s| s.split_once(BETWEEN))
        .ok_or(ReadOnly)?;
    let mut chars = json
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or(ReadOnly)?
        .chars();
    let mut value = String::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        value.push(match chars.next().ok_or(ReadOnly)? {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'b' => '\x08',
            'f' => '\x0c',
            '"' => '"',
            '\\' => '\\',
            'u' => {
                let mut n = 0;
                for _ in 0..4 {
                    n = n * 16 + chars.next().and_then(|c| c.to_digit(16)).ok_or(ReadOnly)?;
                }
                char::from_u32(n).ok_or(ReadOnly)?
            }
            _ => return Err(ReadOnly),
        });
    }
    if display(&value) != html || token(&value) != json {
        return Err(ReadOnly);
    }
    Ok(value)
}

pub(super) const MAX_BYTES: usize = 1024 * 1024;

pub(super) fn patch(original: &str, value: &str) -> Result<String, ReadOnly> {
    if reload(original)? != SAMPLE || value.len() > MAX_BYTES {
        return Err(ReadOnly);
    }
    let mut edited = original.to_owned();
    let start = HEAD.len() + SAMPLE.len() + BETWEEN.len();
    edited.replace_range(start..original.len() - TAIL.len(), &token(value));
    edited.replace_range(HEAD.len()..HEAD.len() + SAMPLE.len(), &display(value));
    if reload(&edited)? != value {
        return Err(ReadOnly);
    }
    Ok(edited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_the_two_known_ranges() {
        let original = sample();
        let value = "か\u{3099}𠮷\u{e0100}🙂\r\n</script>&\"\\\t\r末尾";
        let edited = patch(&original, value).unwrap();
        let expected = original
            .replacen(
                super::super::trial::SAMPLE,
                "か\u{3099}𠮷\u{e0100}🙂<br>&lt;/script&gt;&amp;\"\\\t<br>末尾",
                1,
            )
            .replacen(
                super::super::trial::SAMPLE,
                concat!(
                    "か\u{3099}𠮷\u{e0100}🙂",
                    r#"\r\n\u003c/script\u003e\u0026\"\\\t\r末尾"#
                ),
                1,
            );
        assert_eq!(edited, expected);
        assert_eq!(reload(&edited).unwrap(), value);
        assert_eq!(
            patch(&original, super::super::trial::SAMPLE).unwrap(),
            original
        );
        for bad in [
            original.replace("1.0.0", "2.0.0"),
            original.replacen("日本語", "x", 1),
            original.replace("Basic Settings", "Other"),
            original.repeat(2),
        ] {
            assert!(patch(&bad, "x").is_err());
        }
    }
}
