// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4-G4c pure state model and bounded thumbnail cache for Tab 6 (Voice & Additional Icons).
//!
//! Editing semantics, CSV parsing, pre-decode image checks, and `AUD-74`/`75`/`140`/`141`/`144`/
//! `145`/`146` invariants remain strictly in `sheet-core` and `sheet-app::Session`.
//! This module manages only:
//! - Optional loaded `VoiceCatalog` (never embedded in public builds; `U05`).
//! - In-tab modal-style Voice Search Overlay state (12 requirements, zero `Session` mutation until confirm).
//! - Ephemeral `sub_icon_uid`-keyed uncommitted label buffers (`AUD-119` / `AUD-120` / `AUD-148`).
//! - Snapshot-verified delete confirmation guard (`AUD-150`) and unsaved delete undo backup.
//! - Bounded LRU thumbnail cache (`<= 8` entries, `<= 16 MiB` decoded RGBA, NO decode in `render()`).

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat as GpuiImageFormat};
use image::{ImageFormat as DecodeFormat, ImageReader, imageops};
use sheet_app::{RemovedSubIconBackup, Sha256Digest, SubIconHistorySlotSummary, sha256_bytes};
use sheet_core::{
    ICON_TARGET_SIZE, ImageFormat as CoreImageFormat, MAX_ADDITIONAL_ICON_LABEL_UTF16,
    MAX_ADDITIONAL_ICONS, VoiceCatalog, VoicePresetRecord, VoiceState,
    decode_validated_webp_data_uri, validate_additional_icon_label,
};

use crate::g2_editor::SheetWorkspace;
use crate::theme::StatusTone;

/// Hard cache entry limit matching `MAX_ADDITIONAL_ICONS` (8).
pub const SUB_ICON_CACHE_MAX_ENTRIES: usize = MAX_ADDITIONAL_ICONS;

/// Hard decoded RGBA byte budget for cached thumbnails (16 MiB, distinct from the 256 MiB
/// per-image decode-peak cap enforced by `sheet-core::image_check`).
pub const SUB_ICON_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;

/// Maximum thumbnail edge length stored in cache (matches canonical 512 px icon target).
pub const SUB_ICON_THUMB_MAX_DIM: u32 = ICON_TARGET_SIZE;

/// Explicit disabled reason for image add/replace actions separated into `R4-G5` (`D-G4-3`).
pub const R4_G5_IMAGE_EDIT_DISABLED_REASON: &str =
    "画像追加・差替・切抜・新規 WebP 符号化は R4-G5 で接続予定です。";

/// Explicit disabled reason when no voice catalog CSV is loaded (`U05`).
pub const VOICE_CATALOG_UNAVAILABLE_REASON: &str =
    "ボイス一覧を読み込めないため、ボイスを選択できません。";

/// Exact Japanese filter choices matching Python v2.3.0 `voice_catalog.py`.
pub const VOICE_GENDER_CHOICES: [(&str, &str); 2] = [("female", "女性"), ("male", "男性")];
pub const VOICE_AGE_CHOICES: [(&str, &str); 4] = [
    ("adult", "成人"),
    ("young", "若年"),
    ("kid", "子供"),
    ("senior", "高齢"),
];
pub const VOICE_MOOD_CHOICES: [(&str, &str); 7] = [
    ("bright", "明るい"),
    ("strong", "力強い"),
    ("gentle", "優しい"),
    ("quirky", "個性的"),
    ("mysterious", "神秘的"),
    ("cool", "クール"),
    ("calm", "落ち着いた"),
];

pub fn voice_gender_label(code: &str) -> &str {
    VOICE_GENDER_CHOICES
        .iter()
        .find(|(k, _)| *k == code)
        .map(|(_, v)| *v)
        .unwrap_or(code)
}

pub fn voice_age_label(code: &str) -> &str {
    VOICE_AGE_CHOICES
        .iter()
        .find(|(k, _)| *k == code)
        .map(|(_, v)| *v)
        .unwrap_or(code)
}

pub fn voice_mood_label(code: &str) -> &str {
    VOICE_MOOD_CHOICES
        .iter()
        .find(|(k, _)| *k == code)
        .map(|(_, v)| *v)
        .unwrap_or(code)
}

/// Counts UTF-16 code units matching Python v2.3.0 (`len(s.encode("utf-16-le")) // 2`).
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Formats the additional-icon label counter and whether the 20 UTF-16 unit limit is exceeded.
pub fn format_sub_icon_label_counter(label: &str) -> (String, bool) {
    let units = utf16_len(label);
    (
        format!("用途 {units} / {MAX_ADDITIONAL_ICON_LABEL_UTF16}文字分"),
        units > MAX_ADDITIONAL_ICON_LABEL_UTF16,
    )
}

/// Formats an icon label for list display (empty/blank values show `"用途の記入なし"`).
pub fn format_sub_icon_list_label(label: &str) -> String {
    if label.trim().is_empty() {
        "用途の記入なし".to_owned()
    } else {
        label.to_owned()
    }
}

/// Stable cache key combining ephemeral `sub_icon_uid` and exact Data URI SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SubIconCacheKey {
    pub sub_icon_uid: u64,
    pub data_uri_sha256: [u8; 32],
}

impl SubIconCacheKey {
    pub fn from_summary(summary: &SubIconHistorySlotSummary) -> Self {
        Self {
            sub_icon_uid: summary.sub_icon_uid,
            data_uri_sha256: sha256_bytes(summary.data_uri.as_bytes()),
        }
    }
}

/// Decoded thumbnail state returned to views (views NEVER perform Base64 or image decoding).
#[derive(Clone)]
pub enum SubIconThumbnail {
    Ready {
        image: Arc<Image>,
        width: u32,
        height: u32,
        decoded_rgba_bytes: usize,
    },
    Failed {
        reason: String,
    },
}

struct CacheEntry {
    thumbnail: SubIconThumbnail,
    rgba_bytes: usize,
    last_used_seq: u64,
}

/// Observable cache metrics for testing bounds, eviction, stale rejection, and zero-redecode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubIconCacheMetrics {
    pub hits: u64,
    pub misses: u64,
    pub decodes: u64,
    pub evictions: u64,
    pub stale_rejected: u64,
    pub current_entries: usize,
    pub current_rgba_bytes: usize,
}

/// Bounded LRU thumbnail cache (`<= 8` entries, `<= 16 MiB` decoded RGBA).
pub struct SubIconThumbnailCache {
    entries: BTreeMap<SubIconCacheKey, CacheEntry>,
    active_keys: HashSet<SubIconCacheKey>,
    sheet_epoch: u64,
    access_seq: u64,
    current_rgba_bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    hits: u64,
    misses: u64,
    decodes: u64,
    evictions: u64,
    stale_rejected: u64,
}

impl Default for SubIconThumbnailCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SubIconThumbnailCache {
    pub fn new() -> Self {
        Self::with_limits(SUB_ICON_CACHE_MAX_ENTRIES, SUB_ICON_CACHE_MAX_BYTES)
    }

    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            active_keys: HashSet::new(),
            sheet_epoch: 1,
            access_seq: 0,
            current_rgba_bytes: 0,
            max_entries,
            max_bytes,
            hits: 0,
            misses: 0,
            decodes: 0,
            evictions: 0,
            stale_rejected: 0,
        }
    }

    pub const fn sheet_epoch(&self) -> u64 {
        self.sheet_epoch
    }

    pub fn metrics(&self) -> SubIconCacheMetrics {
        SubIconCacheMetrics {
            hits: self.hits,
            misses: self.misses,
            decodes: self.decodes,
            evictions: self.evictions,
            stale_rejected: self.stale_rejected,
            current_entries: self.entries.len(),
            current_rgba_bytes: self.current_rgba_bytes,
        }
    }

    /// Read-only lookup safe to call inside `render()`. Never decodes Base64 or images.
    pub fn peek(&self, key: &SubIconCacheKey) -> Option<&SubIconThumbnail> {
        self.entries.get(key).map(|e| &e.thumbnail)
    }

    /// Lookup that updates LRU recency and hit/miss counters without decoding.
    pub fn get(&mut self, key: &SubIconCacheKey) -> Option<SubIconThumbnail> {
        if let Some(entry) = self.entries.get_mut(key) {
            self.access_seq = self.access_seq.saturating_add(1);
            entry.last_used_seq = self.access_seq;
            self.hits = self.hits.saturating_add(1);
            Some(entry.thumbnail.clone())
        } else {
            self.misses = self.misses.saturating_add(1);
            None
        }
    }

    /// Drops all cached thumbnails and advances `sheet_epoch` so in-flight async results expire.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.active_keys.clear();
        self.current_rgba_bytes = 0;
        self.sheet_epoch = self.sheet_epoch.saturating_add(1);
    }

    /// Synchronizes cache entries with the currently live icon summaries (decodes misses once).
    pub fn sync_summaries(&mut self, summaries: &[SubIconHistorySlotSummary]) {
        let next_active: HashSet<SubIconCacheKey> = summaries
            .iter()
            .map(SubIconCacheKey::from_summary)
            .collect();
        self.retain_only(&next_active);
        self.active_keys = next_active;

        for summary in summaries {
            let key = SubIconCacheKey::from_summary(summary);
            if self.entries.contains_key(&key) {
                self.access_seq = self.access_seq.saturating_add(1);
                if let Some(entry) = self.entries.get_mut(&key) {
                    entry.last_used_seq = self.access_seq;
                }
                self.hits = self.hits.saturating_add(1);
                continue;
            }
            self.misses = self.misses.saturating_add(1);
            self.decodes = self.decodes.saturating_add(1);
            let thumb = decode_sub_icon_thumbnail(&summary.data_uri);
            let rgba_bytes = match &thumb {
                SubIconThumbnail::Ready {
                    decoded_rgba_bytes, ..
                } => *decoded_rgba_bytes,
                SubIconThumbnail::Failed { .. } => 0,
            };
            self.insert_entry(key, thumb, rgba_bytes);
        }
    }

    /// Applies an async decode result only when `epoch` matches the active sheet epoch AND
    /// `key` is still active; otherwise rejects and increments `stale_rejected`.
    pub fn apply_async_decode_result(
        &mut self,
        expected_epoch: u64,
        key: SubIconCacheKey,
        result: Result<(Arc<Image>, u32, u32, usize), String>,
    ) -> bool {
        if expected_epoch != self.sheet_epoch || !self.active_keys.contains(&key) {
            self.stale_rejected = self.stale_rejected.saturating_add(1);
            return false;
        }
        let (thumb, rgba_bytes) = match result {
            Ok((image, width, height, bytes)) => (
                SubIconThumbnail::Ready {
                    image,
                    width,
                    height,
                    decoded_rgba_bytes: bytes,
                },
                bytes,
            ),
            Err(reason) => (SubIconThumbnail::Failed { reason }, 0),
        };
        self.decodes = self.decodes.saturating_add(1);
        self.insert_entry(key, thumb, rgba_bytes);
        true
    }

    #[cfg(test)]
    pub(crate) fn insert_for_test(
        &mut self,
        key: SubIconCacheKey,
        image: Arc<Image>,
        width: u32,
        height: u32,
        reported_rgba_bytes: usize,
    ) {
        self.active_keys.insert(key);
        let thumb = SubIconThumbnail::Ready {
            image,
            width,
            height,
            decoded_rgba_bytes: reported_rgba_bytes,
        };
        self.insert_entry(key, thumb, reported_rgba_bytes);
    }

    #[cfg(test)]
    pub(crate) fn mark_active_for_test(&mut self, key: SubIconCacheKey) {
        self.active_keys.insert(key);
    }

    fn retain_only(&mut self, keep: &HashSet<SubIconCacheKey>) {
        let removed_keys: Vec<SubIconCacheKey> = self
            .entries
            .keys()
            .filter(|k| !keep.contains(*k))
            .copied()
            .collect();
        for key in removed_keys {
            if let Some(entry) = self.entries.remove(&key) {
                self.current_rgba_bytes = self.current_rgba_bytes.saturating_sub(entry.rgba_bytes);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
    }

    fn insert_entry(
        &mut self,
        key: SubIconCacheKey,
        thumbnail: SubIconThumbnail,
        rgba_bytes: usize,
    ) {
        if let Some(prev) = self.entries.remove(&key) {
            self.current_rgba_bytes = self.current_rgba_bytes.saturating_sub(prev.rgba_bytes);
        }
        if rgba_bytes > self.max_bytes {
            // Single entry itself exceeds the total cache RGBA budget -> store Failed placeholder.
            self.access_seq = self.access_seq.saturating_add(1);
            self.entries.insert(
                key,
                CacheEntry {
                    thumbnail: SubIconThumbnail::Failed {
                        reason: "サムネイル表示キャッシュ上限（16 MiB）を超過しました。".to_owned(),
                    },
                    rgba_bytes: 0,
                    last_used_seq: self.access_seq,
                },
            );
            return;
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= self.max_entries
                || self.current_rgba_bytes.saturating_add(rgba_bytes) > self.max_bytes)
        {
            if !self.evict_lru() {
                break;
            }
        }
        self.access_seq = self.access_seq.saturating_add(1);
        self.current_rgba_bytes = self.current_rgba_bytes.saturating_add(rgba_bytes);
        self.entries.insert(
            key,
            CacheEntry {
                thumbnail,
                rgba_bytes,
                last_used_seq: self.access_seq,
            },
        );
    }

    fn evict_lru(&mut self) -> bool {
        let victim = self
            .entries
            .iter()
            .min_by_key(|(_, e)| e.last_used_seq)
            .map(|(k, _)| *k);
        let Some(victim_key) = victim else {
            return false;
        };
        if let Some(entry) = self.entries.remove(&victim_key) {
            self.current_rgba_bytes = self.current_rgba_bytes.saturating_sub(entry.rgba_bytes);
            self.evictions = self.evictions.saturating_add(1);
            return true;
        }
        false
    }
}

/// Validates and decodes one embedded WebP Data URI into a bounded GPUI thumbnail image.
/// Reuses `sheet-core::decode_validated_webp_data_uri` (all size/dimension/pixel/peak-memory
/// caps) and `image` crate (already in `sheet-desktop`). Never mutates or re-encodes the sheet.
pub fn decode_sub_icon_thumbnail(data_uri: &str) -> SubIconThumbnail {
    let (bytes, info) = match decode_validated_webp_data_uri(data_uri) {
        Ok(pair) => pair,
        Err(err) => {
            return SubIconThumbnail::Failed {
                reason: format!("画像を検証できません（{err}）"),
            };
        }
    };
    if info.format != CoreImageFormat::Webp {
        return SubIconThumbnail::Failed {
            reason: "WebP 形式以外の追加アイコンは表示できません。".to_owned(),
        };
    }
    let mut reader = ImageReader::new(Cursor::new(&bytes));
    reader.set_format(DecodeFormat::WebP);
    let dyn_img = match reader.decode() {
        Ok(img) => img,
        Err(err) => {
            return SubIconThumbnail::Failed {
                reason: format!("画像をデコードできません（{err}）"),
            };
        }
    };
    let bounded =
        if dyn_img.width() > SUB_ICON_THUMB_MAX_DIM || dyn_img.height() > SUB_ICON_THUMB_MAX_DIM {
            dyn_img.resize(
                SUB_ICON_THUMB_MAX_DIM,
                SUB_ICON_THUMB_MAX_DIM,
                imageops::FilterType::Triangle,
            )
        } else {
            dyn_img
        };
    let width = bounded.width();
    let height = bounded.height();
    let decoded_rgba_bytes = match (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
    {
        Some(n) => n,
        None => {
            return SubIconThumbnail::Failed {
                reason: "サムネイル寸法が表現上限を超えています。".to_owned(),
            };
        }
    };
    let mut png_bytes = Vec::new();
    if bounded
        .write_to(&mut Cursor::new(&mut png_bytes), DecodeFormat::Png)
        .is_err()
    {
        return SubIconThumbnail::Failed {
            reason: "サムネイル変換に失敗しました。".to_owned(),
        };
    }
    SubIconThumbnail::Ready {
        image: Arc::new(Image::from_bytes(GpuiImageFormat::Png, png_bytes)),
        width,
        height,
        decoded_rgba_bytes,
    }
}

/// Display model for the Voice section (top half of Tab 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDisplayModel {
    pub primary_text: String,
    pub hints: Vec<String>,
    pub choose_enabled: bool,
    pub choose_disabled_reason: Option<String>,
    pub clear_button_label: &'static str,
    pub clear_enabled: bool,
    pub clear_is_restore_baseline: bool,
}

/// State of the in-tab modal-style Voice Search Overlay (12 requirements).
#[derive(Debug, Clone, Default)]
pub struct VoiceSearchOverlayState {
    pub open: bool,
    pub query: String,
    pub gender_filter: Option<&'static str>,
    pub age_filter: Option<&'static str>,
    pub mood_filter: Option<&'static str>,
    pub selected_voice_id: Option<String>,
    pub results: Vec<VoicePresetRecord>,
    pub pending_scroll_ix: Option<usize>,
    pub ime_commit_enter_suppressed: bool,
}

impl VoiceSearchOverlayState {
    pub fn open_with_catalog(&mut self, catalog: &VoiceCatalog, current_voice_id: Option<&str>) {
        self.open = true;
        self.query.clear();
        self.gender_filter = None;
        self.age_filter = None;
        self.mood_filter = None;
        self.selected_voice_id = current_voice_id
            .filter(|id| catalog.is_known_id(id))
            .map(str::to_owned);
        self.ime_commit_enter_suppressed = false;
        self.refresh_results(catalog);
    }

    pub fn close_cancel(&mut self) {
        self.open = false;
        self.pending_scroll_ix = None;
        self.ime_commit_enter_suppressed = false;
    }

    pub fn refresh_results(&mut self, catalog: &VoiceCatalog) {
        let prev_selected = self.selected_voice_id.clone();
        self.results = catalog
            .search(
                &self.query,
                self.gender_filter,
                self.age_filter,
                self.mood_filter,
            )
            .into_iter()
            .cloned()
            .collect();
        if let Some(prev) = prev_selected
            && let Some(ix) = self.results.iter().position(|r| r.id == prev)
        {
            self.selected_voice_id = Some(prev);
            self.pending_scroll_ix = Some(ix);
            return;
        }
        if let Some(first) = self.results.first() {
            self.selected_voice_id = Some(first.id.clone());
            self.pending_scroll_ix = Some(0);
        } else {
            self.selected_voice_id = None;
            self.pending_scroll_ix = None;
        }
    }

    pub fn set_query(&mut self, query: impl Into<String>, catalog: &VoiceCatalog) {
        self.query = query.into();
        self.refresh_results(catalog);
    }

    pub fn set_gender_filter(&mut self, gender: Option<&'static str>, catalog: &VoiceCatalog) {
        self.gender_filter = gender;
        self.refresh_results(catalog);
    }

    pub fn set_age_filter(&mut self, age: Option<&'static str>, catalog: &VoiceCatalog) {
        self.age_filter = age;
        self.refresh_results(catalog);
    }

    pub fn set_mood_filter(&mut self, mood: Option<&'static str>, catalog: &VoiceCatalog) {
        self.mood_filter = mood;
        self.refresh_results(catalog);
    }

    pub fn reset_filters(&mut self, catalog: &VoiceCatalog) {
        self.gender_filter = None;
        self.age_filter = None;
        self.mood_filter = None;
        self.refresh_results(catalog);
    }

    pub fn selected_index(&self) -> Option<usize> {
        let id = self.selected_voice_id.as_deref()?;
        self.results.iter().position(|r| r.id == id)
    }

    pub fn selected_record(&self) -> Option<&VoicePresetRecord> {
        let id = self.selected_voice_id.as_deref()?;
        self.results.iter().find(|r| r.id == id)
    }

    pub fn select_index(&mut self, ix: usize) -> bool {
        let Some(rec) = self.results.get(ix) else {
            return false;
        };
        self.selected_voice_id = Some(rec.id.clone());
        self.pending_scroll_ix = Some(ix);
        true
    }

    pub fn select_prev(&mut self) -> bool {
        if self.results.is_empty() {
            return false;
        }
        let next = self.selected_index().map_or(0, |ix| ix.saturating_sub(1));
        self.select_index(next)
    }

    pub fn select_next(&mut self) -> bool {
        if self.results.is_empty() {
            return false;
        }
        let last = self.results.len() - 1;
        let next = self
            .selected_index()
            .map_or(0, |ix| ix.saturating_add(1).min(last));
        self.select_index(next)
    }

    pub fn result_count_label(&self) -> String {
        if self.results.is_empty() {
            "条件に合うボイスがありません。検索や絞り込みの条件を変更してください。".to_owned()
        } else {
            format!("検索結果 {}件", self.results.len())
        }
    }
}

/// Ephemeral `sub_icon_uid`-bound uncommitted label buffer (`AUD-119` / `AUD-148`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundSubIconLabelDraft {
    pub sub_icon_uid: u64,
    pub committed_snapshot: String,
    pub text: String,
}

impl BoundSubIconLabelDraft {
    pub fn is_dirty(&self) -> bool {
        self.text != self.committed_snapshot
    }
}

/// Snapshot captured when entering additional-icon delete confirmation (`AUD-150`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubIconConfirmSnapshot {
    pub sub_icon_uid: u64,
    pub slot_index: usize,
    pub committed_label: String,
    pub data_uri_sha256: [u8; 32],
}

/// View row summary for the Additional Icons list (bottom half of Tab 6).
#[derive(Clone)]
pub struct SubIconRowModel {
    pub sub_icon_uid: u64,
    pub slot_index: usize,
    pub display_label: String,
    pub is_dirty_draft: bool,
    pub is_legacy_exceeded: bool,
    pub is_duplicate_label: bool,
    pub thumbnail: Option<SubIconThumbnail>,
}

/// Complete state controller for Tab 6 (Voice & Additional Icons).
pub struct VoiceIconsTabState {
    catalog: Option<VoiceCatalog>,
    pub overlay: VoiceSearchOverlayState,
    selected_sub_icon_uid: Option<u64>,
    uncommitted_labels: BTreeMap<u64, BoundSubIconLabelDraft>,
    confirm_delete: Option<SubIconConfirmSnapshot>,
    last_removed_backup: Option<RemovedSubIconBackup>,
    last_baseline_sha256: Option<Sha256Digest>,
    pub cache: SubIconThumbnailCache,
    last_feedback: Option<(StatusTone, String)>,
    ime_composing: bool,
    pub pending_scroll_to_icon_ix: Option<usize>,
    pub pending_focus_choose_voice: bool,
    pub pending_focus_icon_list: bool,
}

impl Default for VoiceIconsTabState {
    fn default() -> Self {
        Self::new(None)
    }
}

impl VoiceIconsTabState {
    pub fn new(catalog: Option<VoiceCatalog>) -> Self {
        Self {
            catalog,
            overlay: VoiceSearchOverlayState::default(),
            selected_sub_icon_uid: None,
            uncommitted_labels: BTreeMap::new(),
            confirm_delete: None,
            last_removed_backup: None,
            last_baseline_sha256: None,
            cache: SubIconThumbnailCache::new(),
            last_feedback: None,
            ime_composing: false,
            pending_scroll_to_icon_ix: None,
            pending_focus_choose_voice: false,
            pending_focus_icon_list: false,
        }
    }

    pub fn catalog(&self) -> Option<&VoiceCatalog> {
        self.catalog.as_ref()
    }

    pub fn set_catalog(&mut self, catalog: Option<VoiceCatalog>) {
        self.catalog = catalog;
        if let Some(cat) = &self.catalog {
            if self.overlay.open {
                self.overlay.refresh_results(cat);
            }
        } else {
            self.overlay.close_cancel();
        }
    }

    pub fn set_ime_composing(&mut self, composing: bool) {
        self.ime_composing = composing;
    }

    pub const fn is_ime_composing(&self) -> bool {
        self.ime_composing
    }

    pub const fn is_voice_overlay_open(&self) -> bool {
        self.overlay.open
    }

    pub fn has_active_confirm(&self) -> bool {
        self.confirm_delete.is_some()
    }

    pub fn confirm_delete_snapshot(&self) -> Option<&SubIconConfirmSnapshot> {
        self.confirm_delete.as_ref()
    }

    pub fn has_removed_backup(&self) -> bool {
        self.last_removed_backup.is_some()
    }

    pub fn last_feedback(&self) -> Option<(StatusTone, &str)> {
        self.last_feedback
            .as_ref()
            .map(|(tone, msg)| (*tone, msg.as_str()))
    }

    pub fn clear_feedback(&mut self) {
        self.last_feedback = None;
    }

    pub fn set_feedback(&mut self, tone: StatusTone, message: impl Into<String>) {
        self.last_feedback = Some((tone, message.into()));
    }

    pub fn selected_sub_icon_uid(&self) -> Option<u64> {
        self.selected_sub_icon_uid
    }

    pub fn selected_sub_icon_index(&self, ws: &SheetWorkspace) -> Option<usize> {
        let uid = self.selected_sub_icon_uid?;
        ws.sub_icon_slot_summaries()
            .iter()
            .position(|s| s.sub_icon_uid == uid)
    }

    /// Returns `true` when any additional-icon label draft diverges from its committed text.
    pub fn has_gui_uncommitted_changes(&self) -> bool {
        self.uncommitted_labels.values().any(|d| d.is_dirty())
    }

    pub fn uncommitted_label_for(&self, uid: u64) -> Option<&BoundSubIconLabelDraft> {
        self.uncommitted_labels.get(&uid)
    }

    /// Returns current input text for the selected icon (uncommitted buffer if present, else committed).
    pub fn active_label_text(&self, ws: &SheetWorkspace) -> String {
        let Some(pos) = self.selected_sub_icon_index(ws) else {
            return String::new();
        };
        let Some(summary) = ws.sub_icon_slot_summary(pos) else {
            return String::new();
        };
        self.uncommitted_labels
            .get(&summary.sub_icon_uid)
            .map(|d| d.text.clone())
            .unwrap_or(summary.label)
    }

    /// Called on opening a different sheet or closing the sheet: clears cache, overlay, confirms,
    /// backups, and uncommitted buffers completely.
    pub fn on_sheet_switched_or_closed(&mut self) {
        self.overlay = VoiceSearchOverlayState::default();
        self.selected_sub_icon_uid = None;
        self.uncommitted_labels.clear();
        self.confirm_delete = None;
        self.last_removed_backup = None;
        self.last_baseline_sha256 = None;
        self.cache.clear();
        self.last_feedback = None;
        self.ime_composing = false;
        self.pending_scroll_to_icon_ix = None;
        self.pending_focus_choose_voice = false;
        self.pending_focus_icon_list = false;
    }

    /// Reconciles selection, delete-confirm snapshot, backup validity, uncommitted labels, and
    /// thumbnail cache against the live workspace WITHOUT clearing dirty drafts on unrelated
    /// `SessionGeneration` changes.
    pub fn reconcile_with_workspace(&mut self, ws: &SheetWorkspace) {
        // Invalidate unsaved delete backup automatically when baseline SHA-256 changes (save/reload).
        let base_sha = ws.baseline_sha256();
        if self.last_baseline_sha256 != Some(base_sha) {
            if self.last_baseline_sha256.is_some() {
                self.last_removed_backup = None;
            }
            self.last_baseline_sha256 = Some(base_sha);
        }

        let summaries = ws.sub_icon_slot_summaries();
        let live_uids: HashSet<u64> = summaries.iter().map(|s| s.sub_icon_uid).collect();

        // Invalidate unsaved delete backup if Undo or another operation revived its UID (AUD-151).
        if self
            .last_removed_backup
            .as_ref()
            .is_some_and(|b| b.sub_icon_uid() != 0 && live_uids.contains(&b.sub_icon_uid()))
        {
            self.last_removed_backup = None;
        }

        // Drop clean buffers whose UID disappeared or changed committed text; keep dirty buffers
        // strictly bound to their own UID (if UID still exists).
        self.uncommitted_labels.retain(|uid, draft| {
            if !live_uids.contains(uid) {
                return false;
            }
            if !draft.is_dirty() {
                if let Some(live) = summaries.iter().find(|s| s.sub_icon_uid == *uid) {
                    return live.label == draft.committed_snapshot;
                }
                return false;
            }
            true
        });

        // Reconcile selected UID.
        if self
            .selected_sub_icon_uid
            .is_none_or(|uid| !live_uids.contains(&uid))
        {
            self.selected_sub_icon_uid = summaries.first().map(|s| s.sub_icon_uid);
        }

        // Invalidate delete confirmation if target disappeared or drifted (AUD-150).
        if let Some(snap) = self.confirm_delete.as_ref()
            && !validate_delete_snapshot(&summaries, snap)
        {
            self.confirm_delete = None;
            self.last_feedback = Some((
                StatusTone::Warning,
                "確認対象の追加アイコンが変更または削除されたため、削除確認を中止しました。"
                    .to_owned(),
            ));
        }

        // Refresh bounded thumbnail cache ONLY for live icons (never inside render()).
        self.cache.sync_summaries(&summaries);
    }

    /// Clears `last_removed_backup` after a save completes so pre-save backups cannot stay shown.
    pub fn on_save_succeeded(&mut self) {
        self.last_removed_backup = None;
    }

    /// Computes display model for the Voice section matching Python v2.3.0 copy & `AUD-140`.
    pub fn voice_display_model(&self, ws: &SheetWorkspace) -> VoiceDisplayModel {
        let editable = ws.voice_section_editable();
        let current = ws.voice_state();
        let baseline = ws.baseline_voice_state();
        let current_empty = ws.voice_empty_kind();
        let baseline_empty = ws.baseline_voice_empty_kind();
        let changed = current != baseline || current_empty != baseline_empty;
        let has_saved_voice = matches!(baseline, VoiceState::Set(_));
        let cleared = changed && has_saved_voice && !matches!(current, VoiceState::Set(_));
        let current_id = match current {
            VoiceState::Set(id) => Some(id.as_str()),
            VoiceState::Absent | VoiceState::Empty => None,
        };
        let preset = current_id.and_then(|id| self.catalog.as_ref()?.get_by_id(id));
        let mut hints = Vec::new();
        let primary_text = if !editable {
            if let Some(reason) = ws.voice_read_only_reason() {
                hints.push(reason);
            }
            "保存されているボイスを確認できません。".to_owned()
        } else if let Some(p) = preset {
            hints.push(format!(
                "{}・{}・{}",
                voice_gender_label(&p.gender),
                voice_age_label(&p.age),
                voice_mood_label(&p.mood)
            ));
            hints.push(p.tone.clone());
            hints.push(format!("識別名　{}", p.id));
            p.ja.clone()
        } else if let Some(id) = current_id {
            if self.catalog.is_some() {
                hints.push(
                    "一覧にないボイスです。変更または解除するまで、現在の設定を保持します。"
                        .to_owned(),
                );
            }
            id.to_owned()
        } else {
            "ボイスは設定されていません。".to_owned()
        };

        if cleared {
            hints.push("ボイスの解除はまだ保存されていません。".to_owned());
        } else if changed {
            hints.push("選んだボイスはまだ保存されていません。".to_owned());
        }
        let catalog_available = self.catalog.is_some();
        let choose_disabled_reason = if !editable {
            ws.voice_read_only_reason()
        } else if !catalog_available {
            hints.push(VOICE_CATALOG_UNAVAILABLE_REASON.to_owned());
            Some(VOICE_CATALOG_UNAVAILABLE_REASON.to_owned())
        } else {
            None
        };
        let (clear_button_label, clear_is_restore_baseline) = if cleared {
            ("解除を取り消す", true)
        } else if changed && !has_saved_voice {
            ("選択を取り消す", true)
        } else {
            ("ボイス設定を解除", false)
        };
        let clear_enabled = editable && (current_id.is_some() || cleared || changed);
        VoiceDisplayModel {
            primary_text,
            hints,
            choose_enabled: editable && catalog_available,
            choose_disabled_reason,
            clear_button_label,
            clear_enabled,
            clear_is_restore_baseline,
        }
    }

    pub fn open_voice_overlay(&mut self, ws: &SheetWorkspace) -> bool {
        if self.ime_composing || self.confirm_delete.is_some() {
            return false;
        }
        if !ws.voice_section_editable() {
            self.set_feedback(
                StatusTone::Warning,
                ws.voice_read_only_reason()
                    .unwrap_or_else(|| "ボイス区画は編集できません。".to_owned()),
            );
            return false;
        }
        let Some(catalog) = self.catalog.as_ref() else {
            self.set_feedback(StatusTone::Warning, VOICE_CATALOG_UNAVAILABLE_REASON);
            return false;
        };
        let current_id = match ws.voice_state() {
            VoiceState::Set(id) => Some(id.as_str()),
            VoiceState::Absent | VoiceState::Empty => None,
        };
        self.overlay.open_with_catalog(catalog, current_id);
        true
    }

    pub fn cancel_voice_overlay(&mut self) -> bool {
        if !self.overlay.open {
            return false;
        }
        self.overlay.close_cancel();
        self.pending_focus_choose_voice = true;
        true
    }

    pub fn confirm_voice_overlay(&mut self, ws: &mut SheetWorkspace) -> Result<String, String> {
        if self.ime_composing {
            return Err("IME 変換中のためボイスを確定できません。".to_owned());
        }
        if !self.overlay.open {
            return Err("ボイス検索は開かれていません。".to_owned());
        }
        let Some(rec) = self.overlay.selected_record().cloned() else {
            return Err("選択中のボイスがありません。".to_owned());
        };
        if let Err(err) = ws.set_voice_id(rec.id.clone()) {
            let msg = format!("ボイスを設定できません: {err}");
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        self.overlay.close_cancel();
        self.pending_focus_choose_voice = true;
        self.set_feedback(
            StatusTone::Normal,
            format!("ボイスを「{}」に設定しました（未保存）。", rec.ja),
        );
        Ok(rec.id)
    }

    pub fn trigger_voice_clear_or_restore(
        &mut self,
        ws: &mut SheetWorkspace,
    ) -> Result<(), String> {
        if self.ime_composing || self.overlay.open || self.confirm_delete.is_some() {
            return Err("現在の操作が完了するまでボイス設定を変更できません。".to_owned());
        }
        let model = self.voice_display_model(ws);
        if !model.clear_enabled {
            return Err("現在、解除または取り消せるボイス設定はありません。".to_owned());
        }
        let res = if model.clear_is_restore_baseline {
            ws.restore_baseline_voice_id()
        } else {
            ws.clear_voice_id()
        };
        match res {
            Ok(()) => {
                let msg = if model.clear_is_restore_baseline {
                    "ボイスの変更を保存前の状態に戻しました。"
                } else {
                    "ボイス設定を解除しました（未保存）。"
                };
                self.set_feedback(StatusTone::Normal, msg);
                Ok(())
            }
            Err(err) => {
                let msg = format!("ボイス設定を変更できません: {err}");
                self.set_feedback(StatusTone::Warning, msg.clone());
                Err(msg)
            }
        }
    }

    pub fn select_sub_icon_index(&mut self, ws: &SheetWorkspace, ix: usize) -> bool {
        if self.overlay.open || self.confirm_delete.is_some() {
            return false;
        }
        let Some(summary) = ws.sub_icon_slot_summary(ix) else {
            return false;
        };
        self.selected_sub_icon_uid = Some(summary.sub_icon_uid);
        self.pending_scroll_to_icon_ix = Some(ix);
        true
    }

    pub fn select_prev_sub_icon(&mut self, ws: &SheetWorkspace) -> bool {
        let len = ws.sub_icons().len();
        if len == 0 {
            return false;
        }
        let next = self
            .selected_sub_icon_index(ws)
            .map_or(0, |ix| ix.saturating_sub(1));
        self.select_sub_icon_index(ws, next)
    }

    pub fn select_next_sub_icon(&mut self, ws: &SheetWorkspace) -> bool {
        let len = ws.sub_icons().len();
        if len == 0 {
            return false;
        }
        let next = self
            .selected_sub_icon_index(ws)
            .map_or(0, |ix| ix.saturating_add(1).min(len - 1));
        self.select_sub_icon_index(ws, next)
    }

    pub fn set_selected_label_draft(
        &mut self,
        ws: &SheetWorkspace,
        text: impl Into<String>,
    ) -> Result<(), String> {
        if self.overlay.open {
            return Err("ボイス検索中は用途を編集できません。".to_owned());
        }
        if self.confirm_delete.is_some() {
            return Err("削除確認中は用途を編集できません。".to_owned());
        }
        let Some(pos) = self.selected_sub_icon_index(ws) else {
            return Ok(());
        };
        let Some(summary) = ws.sub_icon_slot_summary(pos) else {
            return Ok(());
        };
        let next_text = text.into();
        if next_text == summary.label {
            self.uncommitted_labels.remove(&summary.sub_icon_uid);
        } else {
            self.uncommitted_labels.insert(
                summary.sub_icon_uid,
                BoundSubIconLabelDraft {
                    sub_icon_uid: summary.sub_icon_uid,
                    committed_snapshot: summary.label,
                    text: next_text,
                },
            );
        }
        Ok(())
    }

    /// Commits the selected icon's uncommitted label using strict 20 UTF-16 / non-blank checks.
    /// On rejection, keeps the uncommitted input intact so the user can edit and retry.
    pub fn apply_selected_label(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if self.ime_composing {
            return Err("IME 変換中のため用途を確定できません。".to_owned());
        }
        if self.overlay.open || self.confirm_delete.is_some() {
            return Err("確認中または検索中は用途を変更できません。".to_owned());
        }
        let Some(pos) = self.selected_sub_icon_index(ws) else {
            return Err("追加アイコンが選択されていません。".to_owned());
        };
        let Some(summary) = ws.sub_icon_slot_summary(pos) else {
            return Err("追加アイコンが選択されていません。".to_owned());
        };
        let draft_text = self
            .uncommitted_labels
            .get(&summary.sub_icon_uid)
            .map(|d| d.text.clone())
            .unwrap_or_else(|| summary.label.clone());
        if let Err(err) = validate_additional_icon_label(&draft_text) {
            let msg = format!("用途ラベルを反映できません（入力内容は保持されます）: {err}");
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        if let Err(err) = ws.edit_sub_icon_label(pos, draft_text.clone()) {
            let msg = format!("用途ラベルを反映できません: {err}");
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        self.uncommitted_labels.remove(&summary.sub_icon_uid);
        self.set_feedback(
            StatusTone::Normal,
            format!("用途ラベルを「{draft_text}」に反映しました（未保存）。"),
        );
        Ok(())
    }

    pub fn discard_selected_uncommitted_label(&mut self, ws: &SheetWorkspace) -> bool {
        let Some(uid) = self.selected_sub_icon_uid else {
            return false;
        };
        let removed = self.uncommitted_labels.remove(&uid).is_some();
        if removed
            && let Some(pos) = ws
                .sub_icon_slot_summaries()
                .iter()
                .position(|s| s.sub_icon_uid == uid)
        {
            self.selected_sub_icon_uid = ws.sub_icon_slot_summary(pos).map(|s| s.sub_icon_uid);
        }
        removed
    }

    pub fn move_selected_sub_icon(
        &mut self,
        ws: &mut SheetWorkspace,
        delta: isize,
    ) -> Result<usize, String> {
        if self.ime_composing {
            return Err("IME 変換中のため並び替えできません。".to_owned());
        }
        if self.overlay.open || self.confirm_delete.is_some() {
            return Err("確認中または検索中は並び替えできません。".to_owned());
        }
        let len = ws.sub_icons().len();
        let Some(from) = self.selected_sub_icon_index(ws) else {
            return Err("追加アイコンが選択されていません。".to_owned());
        };
        let to_signed = from as isize + delta;
        if to_signed < 0 || to_signed >= len as isize {
            return Ok(from);
        }
        let to = to_signed as usize;
        let mut order: Vec<usize> = (0..len).collect();
        order.swap(from, to);
        if let Err(err) = ws.reorder_sub_icons(order) {
            let msg = format!("並び替えできません: {err}");
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        self.pending_scroll_to_icon_ix = Some(to);
        self.set_feedback(
            StatusTone::Normal,
            format!("追加アイコンを {} 番目へ移動しました。", to + 1),
        );
        Ok(to)
    }

    /// Starts snapshot-guarded delete confirmation (`AUD-150`).
    pub fn begin_delete_selected(&mut self, ws: &SheetWorkspace) -> Result<(), String> {
        if self.ime_composing {
            return Err("IME 変換中のため削除できません。".to_owned());
        }
        if self.overlay.open {
            return Err("ボイス検索中は削除できません。".to_owned());
        }
        if !ws.sub_icons_section_editable() {
            return Err(ws
                .sub_icons_read_only_reason()
                .unwrap_or_else(|| "追加アイコン区画は読取専用です。".to_owned()));
        }
        let Some(pos) = self.selected_sub_icon_index(ws) else {
            return Err("追加アイコンが選択されていません。".to_owned());
        };
        let Some(summary) = ws.sub_icon_slot_summary(pos) else {
            return Err("追加アイコンが選択されていません。".to_owned());
        };
        if self
            .uncommitted_labels
            .get(&summary.sub_icon_uid)
            .is_some_and(|d| d.is_dirty())
        {
            let msg = "この追加アイコンには未反映の用途入力があります。先に反映または破棄してから削除してください。"
                .to_owned();
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        self.confirm_delete = Some(SubIconConfirmSnapshot {
            sub_icon_uid: summary.sub_icon_uid,
            slot_index: pos,
            committed_label: summary.label,
            data_uri_sha256: sha256_bytes(summary.data_uri.as_bytes()),
        });
        Ok(())
    }

    pub fn cancel_delete_confirm(&mut self) -> bool {
        let was_open = self.confirm_delete.take().is_some();
        if was_open {
            self.pending_focus_icon_list = true;
        }
        was_open
    }

    /// Executes deletion only when live workspace still matches `confirm_delete` snapshot (`AUD-150`).
    pub fn confirm_delete_selected(&mut self, ws: &mut SheetWorkspace) -> Result<(), String> {
        if self.ime_composing {
            return Err("IME 変換中のため削除できません。".to_owned());
        }
        let Some(snap) = self.confirm_delete.clone() else {
            return Err("削除確認は開かれていません。".to_owned());
        };
        let summaries = ws.sub_icon_slot_summaries();
        if !validate_delete_snapshot(&summaries, &snap) {
            self.confirm_delete = None;
            let msg = "確認対象の追加アイコンが変更されたため、削除を中止しました。".to_owned();
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        if self
            .uncommitted_labels
            .get(&snap.sub_icon_uid)
            .is_some_and(|d| d.is_dirty())
        {
            self.confirm_delete = None;
            let msg = "未反映の用途入力があるため、削除を中止しました。".to_owned();
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        match ws.remove_sub_icon_returning_backup(snap.slot_index) {
            Ok(backup) => {
                self.confirm_delete = None;
                self.last_removed_backup = Some(backup);
                self.uncommitted_labels.remove(&snap.sub_icon_uid);
                let next_summaries = ws.sub_icon_slot_summaries();
                if next_summaries.is_empty() {
                    self.selected_sub_icon_uid = None;
                } else {
                    let next_ix = snap.slot_index.min(next_summaries.len() - 1);
                    self.selected_sub_icon_uid = Some(next_summaries[next_ix].sub_icon_uid);
                    self.pending_scroll_to_icon_ix = Some(next_ix);
                }
                self.cache.sync_summaries(&next_summaries);
                self.pending_focus_icon_list = true;
                self.set_feedback(
                    StatusTone::Normal,
                    "追加アイコンを削除しました（「削除を取り消す」で復元できます）。",
                );
                Ok(())
            }
            Err(err) => {
                self.confirm_delete = None;
                let msg = format!("追加アイコンを削除できません: {err}");
                self.set_feedback(StatusTone::Warning, msg.clone());
                Err(msg)
            }
        }
    }

    pub fn restore_last_removed_icon(&mut self, ws: &mut SheetWorkspace) -> Result<usize, String> {
        if self.ime_composing || self.overlay.open || self.confirm_delete.is_some() {
            return Err("現在の操作が完了するまで復元できません。".to_owned());
        }
        let Some(backup) = self.last_removed_backup.clone() else {
            return Err("復元できる削除控えはありません。".to_owned());
        };
        if backup.sub_icon_uid() != 0
            && ws
                .sub_icon_slot_summaries()
                .iter()
                .any(|s| s.sub_icon_uid == backup.sub_icon_uid())
        {
            self.last_removed_backup = None;
            let msg = "追加アイコンを復元できません: 復元対象の追加アイコンは既に存在するため復元できません。".to_owned();
            self.set_feedback(StatusTone::Warning, msg.clone());
            return Err(msg);
        }
        match ws.restore_removed_sub_icon(backup) {
            Ok(pos) => {
                self.last_removed_backup = None;
                let summaries = ws.sub_icon_slot_summaries();
                if let Some(s) = summaries.get(pos) {
                    self.selected_sub_icon_uid = Some(s.sub_icon_uid);
                }
                self.pending_scroll_to_icon_ix = Some(pos);
                self.cache.sync_summaries(&summaries);
                self.set_feedback(
                    StatusTone::Normal,
                    "削除した追加アイコンを復元しました（未保存）。",
                );
                Ok(pos)
            }
            Err(err) => {
                self.last_removed_backup = None;
                let msg = format!("追加アイコンを復元できません: {err}");
                self.set_feedback(StatusTone::Warning, msg.clone());
                Err(msg)
            }
        }
    }

    /// Blocks Undo when overlay/confirm is active or any dirty `sub_icon_uid` label would be
    /// overwritten/deleted (`AUD-119` / `AUD-150`).
    pub fn check_undo_for_uncommitted(&self, ws: &SheetWorkspace) -> Result<(), String> {
        self.check_history_target_for_uncommitted(ws.peek_undo_sub_icon_slot_summaries().as_deref())
    }

    pub fn check_redo_for_uncommitted(&self, ws: &SheetWorkspace) -> Result<(), String> {
        self.check_history_target_for_uncommitted(ws.peek_redo_sub_icon_slot_summaries().as_deref())
    }

    fn check_history_target_for_uncommitted(
        &self,
        target: Option<&[SubIconHistorySlotSummary]>,
    ) -> Result<(), String> {
        if self.overlay.open {
            return Err(
                "ボイス検索オーバーレイを閉じてから元に戻す・やり直すを実行してください。"
                    .to_owned(),
            );
        }
        if self.confirm_delete.is_some() {
            return Err(
                "追加アイコンの削除確認を完了またはキャンセルしてから実行してください。".to_owned(),
            );
        }
        let Some(target_slots) = target else {
            return Ok(());
        };
        for draft in self.uncommitted_labels.values().filter(|d| d.is_dirty()) {
            let matching = target_slots
                .iter()
                .find(|s| s.sub_icon_uid == draft.sub_icon_uid);
            match matching {
                None => {
                    return Err(
                        "未反映の追加アイコン用途入力が失われるため、元に戻す・やり直すを中止しました。"
                            .to_owned(),
                    );
                }
                Some(slot) if slot.label != draft.committed_snapshot => {
                    return Err(
                        "未反映の追加アイコン用途入力と履歴の確定内容が競合するため、元に戻す・やり直すを中止しました。"
                            .to_owned(),
                    );
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    /// Builds list rows for `render()` strictly using cached thumbnails (ZERO decoding).
    pub fn build_sub_icon_rows(&self, ws: &SheetWorkspace) -> Vec<SubIconRowModel> {
        let summaries = ws.sub_icon_slot_summaries();
        let mut label_counts: BTreeMap<String, usize> = BTreeMap::new();
        for s in &summaries {
            let effective = self
                .uncommitted_labels
                .get(&s.sub_icon_uid)
                .map(|d| d.text.as_str())
                .unwrap_or(s.label.as_str())
                .trim()
                .to_owned();
            if !effective.is_empty() {
                *label_counts.entry(effective).or_insert(0) += 1;
            }
        }
        summaries
            .iter()
            .enumerate()
            .map(|(ix, s)| {
                let draft = self.uncommitted_labels.get(&s.sub_icon_uid);
                let effective = draft.map(|d| d.text.as_str()).unwrap_or(s.label.as_str());
                let trimmed = effective.trim();
                let is_duplicate_label =
                    !trimmed.is_empty() && label_counts.get(trimmed).copied().unwrap_or(0) > 1;
                let key = SubIconCacheKey::from_summary(s);
                SubIconRowModel {
                    sub_icon_uid: s.sub_icon_uid,
                    slot_index: ix,
                    display_label: format_sub_icon_list_label(effective),
                    is_dirty_draft: draft.is_some_and(|d| d.is_dirty()),
                    is_legacy_exceeded: utf16_len(&s.label) > MAX_ADDITIONAL_ICON_LABEL_UTF16
                        || s.label.trim().is_empty(),
                    is_duplicate_label,
                    thumbnail: self.cache.peek(&key).cloned(),
                }
            })
            .collect()
    }
}

fn validate_delete_snapshot(
    summaries: &[SubIconHistorySlotSummary],
    snap: &SubIconConfirmSnapshot,
) -> bool {
    let Some(live) = summaries.get(snap.slot_index) else {
        return false;
    };
    live.sub_icon_uid == snap.sub_icon_uid
        && live.label == snap.committed_label
        && sha256_bytes(live.data_uri.as_bytes()) == snap.data_uri_sha256
}

/// Builds a synthetic 100-entry voice catalog CSV strictly for tests/QA (`U05`).
/// Contains zero real game voices or personal strings.
#[cfg(test)]
pub fn synthetic_voice_csv_100() -> Vec<u8> {
    let genders = ["female", "male"];
    let ages = ["adult", "young", "kid", "senior"];
    let moods = [
        "bright",
        "strong",
        "gentle",
        "quirky",
        "mysterious",
        "cool",
        "calm",
    ];
    let mut csv = String::from("id,gender,age,mood,ja,en,zh,tone\n");
    for i in 0..100usize {
        let g = genders[i % genders.len()];
        let a = ages[i % ages.len()];
        let m = moods[i % moods.len()];
        csv.push_str(&format!(
            "syn_voice_{i:03},{g},{a},{m},合成ボイス{i:03},SynthVoice{i:03},合成声{i:03},合成特徴トーン{i:03}\n"
        ));
    }
    csv.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheet_app::{ProcessSaveGate, Session};
    use sheet_core::{
        DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, VoiceEmptyKind, load_character_sheet,
        parse_voice_catalog_csv,
    };

    // Minimal valid 1x1 lossless WebP (VP8L) matching `g4a_session_memories_voice_subicons.rs`.
    const SAMPLE_WEBP_1: &str =
        "data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAAfQ//73v/+BiOh/AAA=";
    const SAMPLE_WEBP_2: &str =
        "data:image/webp;base64,UklGRiQAAABXRUJQVlA4IBgAAAAwAQCdASoBAAEAAwA0JaQAA3AA/vuUAAA=";

    fn base_html_with(extras: &str) -> Vec<u8> {
        let base = Session::create_blank_sheet_html(
            DEFAULT_MINIMAL_WEBP_ICON,
            &NewSheetInputs {
                character_id: "g4c-test".to_owned(),
                exported_at: "2027-01-02T00:00:00.0000000Z".to_owned(),
            },
        )
        .expect("create blank html");
        if extras.is_empty() {
            return base;
        }
        String::from_utf8(base)
            .unwrap()
            .replace("\"icon\": {", &format!("{extras}\n      \"icon\": {{"))
            .into_bytes()
    }

    fn synth_catalog_100() -> VoiceCatalog {
        parse_voice_catalog_csv(&synthetic_voice_csv_100()).expect("parse synthetic 100 CSV")
    }

    #[test]
    fn g4c_01_voice_display_overlay_12_requirements_and_aud140() {
        let cat = synth_catalog_100();
        assert_eq!(cat.all().len(), 100);

        // 1. Absent / Empty(Null) / Empty(EmptyString) / Unknown / Known + restore_baseline_voice_id
        for (snippet, expected_state, expected_empty) in [
            ("", VoiceState::Absent, None),
            (
                r#""voiceId": null,"#,
                VoiceState::Empty,
                Some(VoiceEmptyKind::Null),
            ),
            (
                r#""voiceId": "","#,
                VoiceState::Empty,
                Some(VoiceEmptyKind::EmptyString),
            ),
            (
                r#""voiceId": "unknown-v999","#,
                VoiceState::Set("unknown-v999".to_owned()),
                None,
            ),
        ] {
            let mut ws = SheetWorkspace::open_bytes(
                "v.html",
                base_html_with(snippet),
                ProcessSaveGate::new(),
            )
            .unwrap();
            let mut tab = VoiceIconsTabState::new(Some(cat.clone()));
            let gen0 = ws.generation();
            let model = tab.voice_display_model(&ws);
            if matches!(expected_state, VoiceState::Set(_)) {
                assert_eq!(model.primary_text, "unknown-v999");
                assert!(model.hints.iter().any(|h| h.contains("一覧にないボイス")));
                assert_eq!(model.clear_button_label, "ボイス設定を解除");
            } else {
                assert_eq!(model.primary_text, "ボイスは設定されていません。");
            }

            // Open overlay -> filter/search -> selection retained when still matching, reset when dropped.
            assert!(tab.open_voice_overlay(&ws));
            assert!(tab.is_voice_overlay_open());
            tab.overlay.set_query("syn_voice_042", &cat);
            assert_eq!(tab.overlay.results.len(), 1);
            assert_eq!(
                tab.overlay.selected_voice_id.as_deref(),
                Some("syn_voice_042")
            );
            // Session unchanged before confirm!
            assert_eq!(ws.generation(), gen0);
            assert!(!ws.dirty());
            // Esc cancel preserves exact voice state (Null vs EmptyString vs Absent vs Unknown).
            assert!(tab.cancel_voice_overlay());
            assert!(!tab.is_voice_overlay_open());
            assert!(tab.pending_focus_choose_voice);
            assert_eq!(ws.voice_state(), &expected_state);
            assert_eq!(ws.voice_empty_kind(), expected_empty);

            // Re-open, filter with 3 axes + reset, select syn_voice_007, confirm, then undo selection via button.
            assert!(tab.open_voice_overlay(&ws));
            tab.overlay.set_gender_filter(Some("male"), &cat);
            tab.overlay.set_age_filter(Some("senior"), &cat);
            tab.overlay.set_mood_filter(Some("calm"), &cat);
            tab.overlay.reset_filters(&cat);
            assert_eq!(tab.overlay.results.len(), 100);
            tab.overlay.set_query("SynthVoice007", &cat);
            assert_eq!(tab.overlay.results.len(), 1);
            assert_eq!(tab.confirm_voice_overlay(&mut ws).unwrap(), "syn_voice_007");
            assert!(!tab.is_voice_overlay_open());
            assert_eq!(
                ws.voice_state(),
                &VoiceState::Set("syn_voice_007".to_owned())
            );

            let after_pick = tab.voice_display_model(&ws);
            if matches!(expected_state, VoiceState::Set(_)) {
                assert_eq!(after_pick.clear_button_label, "ボイス設定を解除");
                tab.trigger_voice_clear_or_restore(&mut ws).unwrap();
                let after_clear = tab.voice_display_model(&ws);
                assert_eq!(after_clear.clear_button_label, "解除を取り消す");
                tab.trigger_voice_clear_or_restore(&mut ws).unwrap();
            } else {
                assert_eq!(after_pick.clear_button_label, "選択を取り消す");
                tab.trigger_voice_clear_or_restore(&mut ws).unwrap();
            }
            assert_eq!(ws.voice_state(), &expected_state);
            assert_eq!(ws.voice_empty_kind(), expected_empty);
        }

        // 2. Catalog unavailable disables choose button with reason while keeping clear available.
        let mut ws = SheetWorkspace::open_bytes(
            "nocat.html",
            base_html_with(r#""voiceId": "kept-id","#),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut no_cat = VoiceIconsTabState::new(None);
        let m = no_cat.voice_display_model(&ws);
        assert!(!m.choose_enabled);
        assert!(m.choose_disabled_reason.is_some());
        assert!(m.clear_enabled);
        assert!(!no_cat.open_voice_overlay(&ws));
        no_cat.trigger_voice_clear_or_restore(&mut ws).unwrap();
        assert_eq!(ws.voice_state(), &VoiceState::Absent);
        assert_eq!(
            no_cat.voice_display_model(&ws).clear_button_label,
            "解除を取り消す"
        );
    }

    #[test]
    fn g4c_02_sub_icons_legacy_label_aud146_uid_draft_aud148_and_confirm_aud150() {
        let extras = format!(
            r#""subIcons": [{{"label":"   ","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}},"meta":"KEEP_0"}},{{"label":"😀😀😀😀😀😀😀😀😀😀a","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_2}"}},"meta":"KEEP_1"}}],"#
        );
        let mut ws =
            SheetWorkspace::open_bytes("sub.html", base_html_with(&extras), ProcessSaveGate::new())
                .unwrap();
        let mut tab = VoiceIconsTabState::new(None);
        tab.reconcile_with_workspace(&ws);

        let rows = tab.build_sub_icon_rows(&ws);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].display_label, "用途の記入なし");
        assert!(rows[0].is_legacy_exceeded);
        assert!(rows[1].is_legacy_exceeded);
        let uid0 = rows[0].sub_icon_uid;
        let uid1 = rows[1].sub_icon_uid;

        // Dirty draft on icon 0 survives unrelated edit (name change), reorder, and select switch.
        tab.select_sub_icon_index(&ws, 0);
        tab.set_selected_label_draft(&ws, "未反映メモ").unwrap();
        ws.edit_name("別区画編集").unwrap();
        tab.reconcile_with_workspace(&ws);
        assert!(tab.has_gui_uncommitted_changes());
        assert_eq!(tab.active_label_text(&ws), "未反映メモ");

        // Reorder keeps draft strictly attached to uid0 (now at slot 1).
        let moved = tab.move_selected_sub_icon(&mut ws, 1).unwrap();
        assert_eq!(moved, 1);
        tab.reconcile_with_workspace(&ws);
        assert_eq!(tab.selected_sub_icon_uid(), Some(uid0));
        assert_eq!(tab.active_label_text(&ws), "未反映メモ");

        // Undo blocked while dirty draft conflicts or would be lost; delete blocked while dirty.
        assert!(tab.begin_delete_selected(&ws).is_err());

        // Strict 20 UTF-16 rejection preserves uncommitted input.
        tab.set_selected_label_draft(&ws, "😀😀😀😀😀😀😀😀😀😀a")
            .unwrap();
        assert!(tab.apply_selected_label(&mut ws).is_err());
        assert_eq!(tab.active_label_text(&ws), "😀😀😀😀😀😀😀😀😀😀a");

        // Valid label commits cleanly, clearing dirty buffer; Undo restores legacy blank label.
        tab.set_selected_label_draft(&ws, "笑顔").unwrap();
        tab.apply_selected_label(&mut ws).unwrap();
        assert!(!tab.has_gui_uncommitted_changes());
        assert!(tab.check_undo_for_uncommitted(&ws).is_ok());

        // Delete confirm snapshot guard (AUD-150): select uid1 (slot 0), open confirm, reorder via ws -> stale rejected.
        tab.select_sub_icon_index(&ws, 0);
        assert_eq!(tab.selected_sub_icon_uid(), Some(uid1));
        tab.begin_delete_selected(&ws).unwrap();
        assert!(tab.has_active_confirm());
        assert!(tab.check_undo_for_uncommitted(&ws).is_err());
        ws.reorder_sub_icons(vec![1, 0]).unwrap();
        assert!(tab.confirm_delete_selected(&mut ws).is_err());
        assert!(!tab.has_active_confirm());
        assert_eq!(ws.sub_icons().len(), 2);

        // Normal delete -> "削除を取り消す" restores exact unknown meta.
        tab.select_sub_icon_index(&ws, 0);
        tab.begin_delete_selected(&ws).unwrap();
        tab.confirm_delete_selected(&mut ws).unwrap();
        assert_eq!(ws.sub_icons().len(), 1);
        assert!(tab.has_removed_backup());
        tab.restore_last_removed_icon(&mut ws).unwrap();
        assert_eq!(ws.sub_icons().len(), 2);
        let rendered = String::from_utf8(ws.render_draft_bytes().unwrap()).unwrap();
        assert!(rendered.contains(r#""meta":"KEEP_0""#));
        assert!(rendered.contains(r#""meta":"KEEP_1""#));
        assert!(rendered.contains(SAMPLE_WEBP_1));
        assert!(rendered.contains(SAMPLE_WEBP_2));

        // AUD-145: absent subIcons vs explicit empty array [] remain distinct.
        let ws_absent =
            SheetWorkspace::open_bytes("absent.html", base_html_with(""), ProcessSaveGate::new())
                .unwrap();
        let ws_empty = SheetWorkspace::open_bytes(
            "empty.html",
            base_html_with(r#""subIcons": [],"#),
            ProcessSaveGate::new(),
        )
        .unwrap();
        assert!(!ws_absent.has_sub_icons_key());
        assert!(ws_empty.has_sub_icons_key());
        assert!(ws_empty.sub_icons().is_empty());

        // AUD-141 / AUD-144: special chars & unknown outer/inner JSON attrs survive edit & delete-restore.
        let special = format!(
            r#""subIcons": [{{"label":"喜び&驚き","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}","innerKeep":"IN_OK"}},"outerKeep":"OUT_OK"}}],"#
        );
        let mut ws_sp =
            SheetWorkspace::open_bytes("sp.html", base_html_with(&special), ProcessSaveGate::new())
                .unwrap();
        let mut tab_sp = VoiceIconsTabState::new(None);
        tab_sp.reconcile_with_workspace(&ws_sp);
        tab_sp.select_sub_icon_index(&ws_sp, 0);
        tab_sp
            .set_selected_label_draft(&ws_sp, "喜<怒>&哀")
            .unwrap();
        tab_sp.apply_selected_label(&mut ws_sp).unwrap();
        let out_sp = String::from_utf8(ws_sp.render_draft_bytes().unwrap()).unwrap();
        assert!(out_sp.contains(r#""outerKeep":"OUT_OK""#));
        assert!(out_sp.contains(r#""innerKeep":"IN_OK""#));
        assert!(out_sp.contains(r"\u003c") || out_sp.contains(r"\u003C"));
        assert!(out_sp.contains(r"\u0026"));

        // Overlay open blocks conflicting icon actions & Undo/Redo.
        let mut tab_ov = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab_ov.reconcile_with_workspace(&ws_sp);
        assert!(tab_ov.open_voice_overlay(&ws_sp));
        assert!(tab_ov.trigger_voice_clear_or_restore(&mut ws_sp).is_err());
        assert!(!tab_ov.select_sub_icon_index(&ws_sp, 0));
        assert!(tab_ov.begin_delete_selected(&ws_sp).is_err());
        assert!(tab_ov.move_selected_sub_icon(&mut ws_sp, 1).is_err());
        assert!(tab_ov.check_undo_for_uncommitted(&ws_sp).is_err());
        assert!(tab_ov.cancel_voice_overlay());
    }

    #[test]
    fn g4c_03_thumbnail_cache_bounds_lru_stale_async_and_corrupt_isolation() {
        // 1. Corrupt & non-WebP & external URL & SVG icons produce Failed placeholder without panic.
        assert!(matches!(
            decode_sub_icon_thumbnail("https://example.com/icon.webp"),
            SubIconThumbnail::Failed { .. }
        ));
        assert!(matches!(
            decode_sub_icon_thumbnail("data:image/svg+xml;base64,PHN2Zz4="),
            SubIconThumbnail::Failed { .. }
        ));
        assert!(matches!(
            decode_sub_icon_thumbnail("data:image/png;base64,AAAA"),
            SubIconThumbnail::Failed { .. }
        ));
        let extras = format!(
            r#""subIcons": [{{"label":"正常","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}}}},{{"label":"破損","icon":{{"mime":"image/webp","dataUri":"data:image/webp;base64,UklGRh4AAABXRUJQVlA4TBEAAAAvAAAAAP////////////////8="}}}}],"#
        );
        let ws =
            SheetWorkspace::open_bytes("mix.html", base_html_with(&extras), ProcessSaveGate::new())
                .unwrap();
        let mut tab = VoiceIconsTabState::new(None);
        tab.reconcile_with_workspace(&ws);
        let m1 = tab.cache.metrics();
        assert_eq!(m1.decodes, 2);
        assert_eq!(m1.current_entries, 2);
        let rows = tab.build_sub_icon_rows(&ws);
        assert!(matches!(
            rows[0].thumbnail,
            Some(SubIconThumbnail::Ready { .. })
        ));
        assert!(matches!(
            rows[1].thumbnail,
            Some(SubIconThumbnail::Failed { .. })
        ));

        // Calling build_sub_icon_rows repeatedly or reconcile again MUST NOT decode again.
        let _ = tab.build_sub_icon_rows(&ws);
        tab.reconcile_with_workspace(&ws);
        let m2 = tab.cache.metrics();
        assert_eq!(m2.decodes, 2);
        assert!(m2.hits >= 2);

        // 2. Bounded entry limit (<= 8) and decoded RGBA byte limit (<= 16 MiB) with LRU eviction.
        let mut cache = SubIconThumbnailCache::with_limits(8, 16 * 1024 * 1024);
        let dummy_img = Arc::new(Image::from_bytes(GpuiImageFormat::Png, vec![]));
        for i in 0..10u64 {
            let key = SubIconCacheKey {
                sub_icon_uid: i,
                data_uri_sha256: [i as u8; 32],
            };
            cache.insert_for_test(key, Arc::clone(&dummy_img), 100, 100, 1024 * 1024);
            assert!(cache.metrics().current_entries <= 8);
            assert!(cache.metrics().current_rgba_bytes <= 16 * 1024 * 1024);
        }
        assert_eq!(cache.metrics().current_entries, 8);
        assert_eq!(cache.metrics().evictions, 2);
        // Byte-budget eviction: 4 entries * 5 MiB -> max 3 entries (15 MiB <= 16 MiB).
        let mut byte_cache = SubIconThumbnailCache::with_limits(8, 16 * 1024 * 1024);
        for i in 0..4u64 {
            let key = SubIconCacheKey {
                sub_icon_uid: i,
                data_uri_sha256: [i as u8; 32],
            };
            byte_cache.insert_for_test(key, Arc::clone(&dummy_img), 1024, 1024, 5 * 1024 * 1024);
            assert!(byte_cache.metrics().current_rgba_bytes <= 16 * 1024 * 1024);
        }
        assert_eq!(byte_cache.metrics().current_entries, 3);
        assert_eq!(byte_cache.metrics().current_rgba_bytes, 15 * 1024 * 1024);

        // 3. Stale async decode result rejected after epoch bump (sheet switch/close).
        let stale_epoch = cache.sheet_epoch();
        let active_key = SubIconCacheKey {
            sub_icon_uid: 99,
            data_uri_sha256: [99u8; 32],
        };
        cache.mark_active_for_test(active_key);
        cache.clear();
        let accepted = cache.apply_async_decode_result(
            stale_epoch,
            active_key,
            Ok((Arc::clone(&dummy_img), 16, 16, 1024)),
        );
        assert!(!accepted);
        assert_eq!(cache.metrics().stale_rejected, 1);
        assert_eq!(cache.metrics().current_entries, 0);
    }

    #[test]
    fn g4c_04_aud74_combined_delete_readonly_isolation_and_cross_tab_bytes() {
        // 1. AUD-74: delete voiceId and last subIcons together via Tab 6 controller -> valid JSON.
        let extras = format!(
            r#""voiceId": "syn_voice_001", "subIcons": [{{"label":"最後","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}}}}],"#
        );
        let mut ws = SheetWorkspace::open_bytes(
            "aud74.html",
            base_html_with(&extras),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut tab = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab.reconcile_with_workspace(&ws);
        tab.trigger_voice_clear_or_restore(&mut ws).unwrap();
        tab.select_sub_icon_index(&ws, 0);
        tab.begin_delete_selected(&ws).unwrap();
        tab.confirm_delete_selected(&mut ws).unwrap();
        assert_eq!(ws.voice_state(), &VoiceState::Absent);
        assert!(!ws.has_sub_icons_key());
        let rendered = ws.render_draft_bytes().unwrap();
        let reopened = load_character_sheet(rendered).unwrap();
        assert_eq!(reopened.voice_state(), &VoiceState::Absent);
        assert!(!reopened.has_sub_icons_key());

        // 2. Read-only isolation: voice read-only still allows subIcons; subIcons read-only still allows voice.
        let voice_ro = format!(
            r#""voiceId": 12345, "subIcons": [{{"label":"ok","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}}}}],"#
        );
        let mut ws_vro = SheetWorkspace::open_bytes(
            "vro.html",
            base_html_with(&voice_ro),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut tab_vro = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab_vro.reconcile_with_workspace(&ws_vro);
        assert!(!tab_vro.voice_display_model(&ws_vro).choose_enabled);
        tab_vro.select_sub_icon_index(&ws_vro, 0);
        tab_vro.set_selected_label_draft(&ws_vro, "変更可").unwrap();
        tab_vro.apply_selected_label(&mut ws_vro).unwrap();

        let sub_ro = r#""voiceId": "syn_voice_001", "subIcons": "bad","#;
        let mut ws_sro =
            SheetWorkspace::open_bytes("sro.html", base_html_with(sub_ro), ProcessSaveGate::new())
                .unwrap();
        let mut tab_sro = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab_sro.reconcile_with_workspace(&ws_sro);
        assert!(tab_sro.open_voice_overlay(&ws_sro));
        let cat_sro = tab_sro.catalog().cloned().unwrap();
        tab_sro.overlay.set_query("syn_voice_002", &cat_sro);
        tab_sro.confirm_voice_overlay(&mut ws_sro).unwrap();
        assert!(tab_sro.begin_delete_selected(&ws_sro).is_err());

        // 3. Cross-tab continuity: edits on BasicInfo & Voice preserve untouched regions.
        let mut ws_cross = SheetWorkspace::open_bytes(
            "cross.html",
            base_html_with(&extras),
            ProcessSaveGate::new(),
        )
        .unwrap();
        ws_cross.edit_name("冒険者").unwrap();
        let mut tab_cross = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab_cross.reconcile_with_workspace(&ws_cross);
        tab_cross.select_sub_icon_index(&ws_cross, 0);
        tab_cross
            .set_selected_label_draft(&ws_cross, "新ラベル")
            .unwrap();
        tab_cross.apply_selected_label(&mut ws_cross).unwrap();
        let out = String::from_utf8(ws_cross.render_draft_bytes().unwrap()).unwrap();
        assert!(out.contains("冒険者"));
        assert!(out.contains("新ラベル"));
        assert!(out.contains(SAMPLE_WEBP_1));
    }

    #[test]
    fn aud_151_gui_backup_invalidated_on_undo_and_double_restore_rejected() {
        let extras = format!(
            r#""subIcons": [{{"label":"同一A","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}},"meta":"A"}},{{"label":"同一B","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_1}"}},"meta":"B"}},{{"label":"別C","icon":{{"mime":"image/webp","dataUri":"{SAMPLE_WEBP_2}"}},"meta":"C"}}],"#
        );
        // 1. Undo + reconcile clears backup when deleted UID reappears.
        let mut ws = SheetWorkspace::open_bytes(
            "gui151.html",
            base_html_with(&extras),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut tab = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab.reconcile_with_workspace(&ws);
        let uid_a = ws.sub_icon_slot_summaries()[0].sub_icon_uid;
        tab.select_sub_icon_index(&ws, 0);
        tab.begin_delete_selected(&ws).unwrap();
        tab.confirm_delete_selected(&mut ws).unwrap();
        assert!(tab.has_removed_backup());
        assert!(ws.undo().unwrap());
        tab.reconcile_with_workspace(&ws);
        assert!(
            !tab.has_removed_backup(),
            "backup must be cleared once Undo revives sub_icon_uid {uid_a}"
        );
        let gen_before = ws.generation();
        let sel_before = tab.selected_sub_icon_uid();
        assert!(tab.restore_last_removed_icon(&mut ws).is_err());
        assert_eq!(ws.generation(), gen_before);
        assert_eq!(tab.selected_sub_icon_uid(), sel_before);

        // 2. Direct restore call after Undo (before reconcile) still rejects, clears backup, and preserves state.
        let mut ws2 = SheetWorkspace::open_bytes(
            "gui151b.html",
            base_html_with(&extras),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut tab2 = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab2.reconcile_with_workspace(&ws2);
        tab2.select_sub_icon_index(&ws2, 0);
        tab2.begin_delete_selected(&ws2).unwrap();
        tab2.confirm_delete_selected(&mut ws2).unwrap();
        assert!(tab2.has_removed_backup());
        assert!(ws2.undo().unwrap());
        let gen2 = ws2.generation();
        let sel2 = tab2.selected_sub_icon_uid();
        let summaries2 = ws2.sub_icon_slot_summaries();
        assert!(tab2.restore_last_removed_icon(&mut ws2).is_err());
        assert!(!tab2.has_removed_backup());
        assert_eq!(ws2.generation(), gen2);
        assert_eq!(tab2.selected_sub_icon_uid(), sel2);
        assert_eq!(ws2.sub_icon_slot_summaries(), summaries2);

        // 3. Reordering remaining icons does NOT prematurely invalidate backup while UID is absent.
        let mut ws3 = SheetWorkspace::open_bytes(
            "gui151c.html",
            base_html_with(&extras),
            ProcessSaveGate::new(),
        )
        .unwrap();
        let mut tab3 = VoiceIconsTabState::new(Some(synth_catalog_100()));
        tab3.reconcile_with_workspace(&ws3);
        let uid3_a = ws3.sub_icon_slot_summaries()[0].sub_icon_uid;
        tab3.select_sub_icon_index(&ws3, 0);
        tab3.begin_delete_selected(&ws3).unwrap();
        tab3.confirm_delete_selected(&mut ws3).unwrap();
        assert!(tab3.has_removed_backup());
        ws3.reorder_sub_icons(vec![1, 0]).unwrap();
        tab3.reconcile_with_workspace(&ws3);
        assert!(
            tab3.has_removed_backup(),
            "backup stays valid while deleted UID {uid3_a} is still absent"
        );
        let pos = tab3.restore_last_removed_icon(&mut ws3).unwrap();
        assert_eq!(pos, 0);
        assert!(!tab3.has_removed_backup());
        assert_eq!(ws3.sub_icon_slot_summaries()[0].sub_icon_uid, uid3_a);
    }
}
