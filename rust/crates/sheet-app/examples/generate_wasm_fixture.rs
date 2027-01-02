// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Deterministically generates the synthetic HTML input, Windows expected outputs
//! (API NR-08 parity + UI-only `nameReading` input), and synthetic 64×64 PNG icon
//! used by `experiments/wasm-gpui/verify_browsers.mjs` and `verify_firefox.mjs`
//! both locally and on non-publishing GitHub Actions CI (AUD-97).

use std::env;
use std::fs;
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use sheet_app::{ProcessSaveGate, Session};
use sheet_core::{
    DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, StatusField, StatusRank,
    create_blank_sheet_html,
};

fn sha256_upper(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02X}");
    }
    out
}

/// Minimal valid 64×64 asymmetric RGBA PNG (no external encoder dependency needed;
/// built using standard zlib-stored PNG chunks with exact CRC32 and Adler32).
fn build_synthetic_64x64_png() -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }
    fn adler32(data: &[u8]) -> u32 {
        const MOD: u32 = 65_521;
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + u32::from(byte)) % MOD;
            b = (b + a) % MOD;
        }
        (b << 16) | a
    }
    fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        let mut crc_buf = Vec::with_capacity(4 + payload.len());
        crc_buf.extend_from_slice(kind);
        crc_buf.extend_from_slice(payload);
        out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
    }

    let w: u32 = 64;
    let h: u32 = 64;
    let mut raw_scanlines = Vec::with_capacity((h as usize) * (1 + (w as usize) * 4));
    for y in 0..h {
        raw_scanlines.push(0u8); // filter type 0 (None)
        for x in 0..w {
            let r = if x < 32 && y < 32 { 220 } else { 40 };
            let g = if x >= 32 && y < 32 { 180 } else { 90 };
            let b = if y >= 32 { 210 } else { 60 };
            let a = if x > 48 && y > 48 { 128 } else { 255 };
            raw_scanlines.extend_from_slice(&[r, g, b, a]);
        }
    }

    // Wrap raw_scanlines in a valid zlib stream using uncompressed DEFLATE blocks (<= 65535 B each).
    let mut zlib = Vec::with_capacity(raw_scanlines.len() + 32);
    zlib.extend_from_slice(&[0x78, 0x01]); // CMF/FLG (no compression)
    let mut offset = 0usize;
    while offset < raw_scanlines.len() {
        let remaining = raw_scanlines.len() - offset;
        let chunk_len = remaining.min(65_535);
        let is_final = offset + chunk_len >= raw_scanlines.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw_scanlines[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw_scanlines).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib);
    push_chunk(&mut png, b"IEND", &[]);
    png
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../work/wasm-verify"));
    fs::create_dir_all(&out_dir)?;

    // 1. Deterministic synthetic input (identical to NR-08 blank sheet with fixed ID/timestamp).
    let syn_in = create_blank_sheet_html(
        DEFAULT_MINIMAL_WEBP_ICON,
        &NewSheetInputs {
            character_id: "00000000-0000-4000-8000-000000000008_2026-12-29".to_owned(),
            exported_at: "2026-12-29T00:00:00.0000000Z".to_owned(),
        },
    )?;
    let syn_path = out_dir.join("synthetic_in.html");
    fs::write(&syn_path, &syn_in)?;

    // 2. Windows expected output for NR-08 API parity (Name, nameReading, Profile, Status).
    let mut session =
        Session::open_bytes("synthetic_in.html", syn_in.clone(), ProcessSaveGate::new())?;
    session.edit_name("白銀 花子")?;
    session.edit_name_reading("しろがね はなこ")?;
    session.edit_profile_field(
        ProfileField::BasicSettings,
        "一行目\n二行目（Web⇔Windows 往復 <>&\"'）",
    )?;
    session.edit_status_rank(StatusField::Strength, StatusRank::S)?;
    let win_expected = session.render_draft_bytes()?;
    let win_path = out_dir.join("windows_expected.html");
    fs::write(&win_path, &win_expected)?;

    // 3. Windows expected output for real UI keyboard/IME input of `nameReading` only.
    let mut ui_session =
        Session::open_bytes("synthetic_in.html", syn_in.clone(), ProcessSaveGate::new())?;
    ui_session.edit_name_reading("かな入力テスト")?;
    let win_ui_expected = ui_session.render_draft_bytes()?;
    let win_ui_path = out_dir.join("windows_ui_reading_expected.html");
    fs::write(&win_ui_path, &win_ui_expected)?;

    // 4. Deterministic 64×64 synthetic RGBA PNG for Wasm crop/resize + Canvas WebP test.
    let syn_png = build_synthetic_64x64_png();
    let png_path = out_dir.join("synthetic_icon.png");
    fs::write(&png_path, &syn_png)?;

    // 5. Public-safe manifest (no absolute paths).
    let manifest = format!(
        "{{\n  \"generator\": \"cargo run -p sheet-app --example generate_wasm_fixture --locked\",\n  \"synthetic_in\": {{ \"bytes\": {}, \"sha256\": \"{}\" }},\n  \"windows_expected\": {{ \"bytes\": {}, \"sha256\": \"{}\" }},\n  \"windows_ui_reading_expected\": {{ \"bytes\": {}, \"sha256\": \"{}\" }},\n  \"synthetic_icon_png\": {{ \"bytes\": {}, \"sha256\": \"{}\" }}\n}}\n",
        syn_in.len(),
        sha256_upper(&syn_in),
        win_expected.len(),
        sha256_upper(&win_expected),
        win_ui_expected.len(),
        sha256_upper(&win_ui_expected),
        syn_png.len(),
        sha256_upper(&syn_png),
    );
    fs::write(out_dir.join("fixture_manifest.json"), &manifest)?;
    println!("WASM_FIXTURES_GENERATED_OK");
    println!("{manifest}");
    Ok(())
}
