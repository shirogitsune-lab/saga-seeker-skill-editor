// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Local approved background image detection, pre-decode validation, Gaussian blur preparation,
//! and render target selection for R4-G1/G2 (AUD-88 / AUD-90 / R2 §4.5).

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat as GpuiImageFormat};
use image::{ImageFormat as DecodeFormat, ImageReader, imageops};
use sheet_app::{BackgroundMode, ThemeMode};
use sheet_core::{ImageFormat as CoreImageFormat, validate_image_before_decode};

const MAX_BACKGROUND_FILE_BYTES: u64 = 16 * 1024 * 1024;
const BACKGROUND_BLUR_SIGMA: f32 = 12.0;

/// Validated and blurred background image asset ready for GPUI rendering.
#[derive(Clone)]
pub struct BackgroundAsset {
    image: Arc<Image>,
    #[cfg(test)]
    blurred_png_bytes: Vec<u8>,
}

impl BackgroundAsset {
    pub fn image(&self) -> Arc<Image> {
        Arc::clone(&self.image)
    }

    #[cfg(test)]
    pub fn blurred_png_bytes(&self) -> &[u8] {
        &self.blurred_png_bytes
    }
}

/// Resolved background render target for the current theme and user preference.
pub enum BackgroundRenderTarget {
    /// Approved blurred background image rendered behind UI surfaces (Light/Dark only).
    Image(Arc<Image>),
    /// Opaque solid canvas color (HighContrast, `BackgroundMode::None`, or missing/invalid asset).
    SolidCanvas,
}

#[cfg(test)]
impl BackgroundRenderTarget {
    pub fn is_image(&self) -> bool {
        matches!(self, Self::Image(_))
    }
}

/// Standard candidate locations for an optional user/local approved background asset.
/// Public builds ship without private assets; missing files fall back cleanly to `SolidCanvas`.
pub fn default_background_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(override_path) = std::env::var_os("SAGA_SEEKER_BG_IMAGE") {
        paths.push(PathBuf::from(override_path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["background.webp", "background.png", "background.jpg"] {
            paths.push(dir.join("assets").join(name));
        }
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local_app_data).join("SagaSeekerSkillEditorV3");
        for name in ["background.webp", "background.png", "background.jpg"] {
            paths.push(base.join(name));
        }
    }
    paths
}

/// Loads, pre-decode validates, and blurs the first readable approved background image from
/// `candidates` (R2 §4.5 / AUD-90). Missing, oversized, unreadable, or corrupt files return
/// `None` without panicking so the caller falls back cleanly to `SolidCanvas`.
pub fn load_background_asset(candidates: &[PathBuf]) -> Option<BackgroundAsset> {
    for path in candidates {
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BACKGROUND_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let Ok(info) = validate_image_before_decode(&bytes, None) else {
            continue;
        };
        let decode_fmt = match info.format {
            CoreImageFormat::Png => DecodeFormat::Png,
            CoreImageFormat::Jpeg => DecodeFormat::Jpeg,
            CoreImageFormat::Webp => DecodeFormat::WebP,
        };
        let mut reader = ImageReader::new(Cursor::new(&bytes));
        reader.set_format(decode_fmt);
        let Ok(dyn_img) = reader.decode() else {
            continue;
        };
        // Apply genuine Gaussian blur so ordinary non-pre-blurred images match v2.3.0 blurred canvas.
        let rgba = dyn_img.to_rgba8();
        let blurred = imageops::fast_blur(&rgba, BACKGROUND_BLUR_SIGMA);
        let mut png_bytes = Vec::new();
        if image::DynamicImage::ImageRgba8(blurred)
            .write_to(&mut Cursor::new(&mut png_bytes), DecodeFormat::Png)
            .is_err()
        {
            continue;
        }
        return Some(BackgroundAsset {
            #[cfg(test)]
            blurred_png_bytes: png_bytes.clone(),
            image: Arc::new(Image::from_bytes(GpuiImageFormat::Png, png_bytes)),
        });
    }
    None
}

/// Selects the active background render target per R2 §4.5 (AUD-88 / AUD-90):
/// - `HighContrast` ALWAYS returns `SolidCanvas` (without mutating `pref`).
/// - `BackgroundMode::None` returns `SolidCanvas`.
/// - `Light`/`Dark` with `BackgroundMode::Image` returns `Image` iff a valid asset is loaded.
pub fn select_background_target(
    theme: ThemeMode,
    pref: BackgroundMode,
    asset: Option<&BackgroundAsset>,
) -> BackgroundRenderTarget {
    if matches!(theme, ThemeMode::HighContrast) || matches!(pref, BackgroundMode::None) {
        return BackgroundRenderTarget::SolidCanvas;
    }
    match asset {
        Some(a) => BackgroundRenderTarget::Image(a.image()),
        None => BackgroundRenderTarget::SolidCanvas,
    }
}
