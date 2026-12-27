// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Two-generation alternating crash-recovery checkpoint store (AUD-38 / T-SAFE-07b, R3-S5).
//!
//! Stores checkpoints strictly inside a caller-supplied v3-dedicated local directory (never
//! inside the user's original sheet directory). Each checkpoint carries a structured header
//! with magic, monotonically increasing generation number, declared byte length, SHA-256
//! digest, and strict UTF-8 payload.
//!
//! AUD-38 retention contract:
//! - Applying a recovered checkpoint does NOT delete the sole valid checkpoint file.
//! - The recovered state remains `dirty` until the user saves through Stage 8, explicitly
//!   discards changes, or returns cleanly to `VerifiedBaseline`.
//! - Subsequent edits write `generation + 1` into the alternate slot so a mid-write crash
//!   never destroys the previous valid generation.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{AppError, Sha256Digest};

const HEADER_MAGIC: &str = "SSSE-V3-RECOVERY-1";
/// Maximum recovery payload size (16 MiB, matching sheet-core HTML bound).
pub const MAX_RECOVERY_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Which of the two alternating recovery slots holds a checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoverySlot {
    Slot0,
    Slot1,
}

impl RecoverySlot {
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Slot0 => "checkpoint-slot-0.v3rec",
            Self::Slot1 => "checkpoint-slot-1.v3rec",
        }
    }

    pub const fn alternate(self) -> Self {
        match self {
            Self::Slot0 => Self::Slot1,
            Self::Slot1 => Self::Slot0,
        }
    }
}

/// Verified checkpoint recovered from one of the two alternating slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredCheckpoint {
    pub slot: RecoverySlot,
    pub generation: u64,
    pub payload: String,
    pub sha256: Sha256Digest,
}

/// Two-generation alternating checkpoint store in a v3-dedicated local directory.
#[derive(Debug, Clone)]
pub struct RecoveryStore {
    dir: PathBuf,
    last_written_slot: Option<RecoverySlot>,
    last_generation: u64,
}

impl RecoveryStore {
    /// Opens (creating if needed) a v3-dedicated recovery directory and inspects existing valid slots.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, AppError> {
        let dir = dir.into();
        fs::create_dir_all(&dir)
            .map_err(|e| AppError::Io(format!("create recovery dir failed: {e}")))?;
        let latest = scan_latest_valid_in_dir(&dir);
        let (last_written_slot, last_generation) = match latest {
            Some(cp) => (Some(cp.slot), cp.generation),
            None => (None, 0),
        };
        Ok(Self {
            dir,
            last_written_slot,
            last_generation,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn slot_path(&self, slot: RecoverySlot) -> PathBuf {
        self.dir.join(slot.file_name())
    }

    /// Scans both slots and returns the highest-generation valid checkpoint without deleting it (AUD-38).
    pub fn scan_latest_valid(&self) -> Option<RecoveredCheckpoint> {
        scan_latest_valid_in_dir(&self.dir)
    }

    /// Writes a new generation (`last_generation + 1`) to the alternate slot using a same-dir
    /// temporary file, `sync_all`, read-back verification, and rename, preserving the previous slot.
    pub fn write_next_generation(
        &mut self,
        payload: &str,
    ) -> Result<RecoveredCheckpoint, AppError> {
        let payload_bytes = payload.as_bytes();
        if payload_bytes.len() > MAX_RECOVERY_PAYLOAD_BYTES {
            return Err(AppError::Io(format!(
                "recovery payload {} exceeds max {}",
                payload_bytes.len(),
                MAX_RECOVERY_PAYLOAD_BYTES
            )));
        }
        let next_gen = self
            .last_generation
            .checked_add(1)
            .ok_or_else(|| AppError::Io("recovery generation overflow".to_owned()))?;
        let target_slot = match self.last_written_slot {
            Some(prev) => prev.alternate(),
            None => RecoverySlot::Slot0,
        };

        let digest = Sha256Digest::of(payload_bytes);
        let encoded = encode_checkpoint(next_gen, payload_bytes, digest);

        // Write to a same-dir exclusive temp file, flush + sync_all, read back, then publish into target_slot.
        let tmp_path = self
            .dir
            .join(format!(".tmp-gen-{next_gen}-{}.v3rec", std::process::id()));
        let _ = fs::remove_file(&tmp_path);
        {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)
                .map_err(|e| AppError::Io(format!("create recovery temp failed: {e}")))?;
            f.write_all(&encoded)
                .map_err(|e| AppError::Io(format!("write recovery temp failed: {e}")))?;
            f.flush()
                .map_err(|e| AppError::Io(format!("flush recovery temp failed: {e}")))?;
            f.sync_all()
                .map_err(|e| AppError::Io(format!("sync recovery temp failed: {e}")))?;
        }

        // Read-back verification of temp file before replacing the older slot.
        let verify_bytes = fs::read(&tmp_path)
            .map_err(|e| AppError::Io(format!("verify read recovery temp failed: {e}")))?;
        let verified =
            parse_and_verify_checkpoint(target_slot, &verify_bytes).ok_or_else(|| {
                let _ = fs::remove_file(&tmp_path);
                AppError::Io("recovery temp failed read-back verification".to_owned())
            })?;
        if verified.generation != next_gen || verified.sha256 != digest {
            let _ = fs::remove_file(&tmp_path);
            return Err(AppError::Io(
                "recovery temp verification mismatch".to_owned(),
            ));
        }

        let target_path = self.slot_path(target_slot);
        if target_path.exists() {
            fs::remove_file(&target_path)
                .map_err(|e| AppError::Io(format!("replace old recovery slot failed: {e}")))?;
        }
        fs::rename(&tmp_path, &target_path)
            .map_err(|e| AppError::Io(format!("publish recovery slot failed: {e}")))?;

        // Sync target file to ensure metadata persistence.
        if let Ok(f) = File::open(&target_path) {
            let _ = f.sync_all();
        }

        self.last_written_slot = Some(target_slot);
        self.last_generation = next_gen;
        Ok(verified)
    }

    /// Discards both recovery slots (allowed ONLY after verified Stage 8 save, explicit user
    /// discard, or clean Undo back to `VerifiedBaseline` per AUD-38).
    pub fn discard_all(&mut self) -> Result<(), AppError> {
        for slot in [RecoverySlot::Slot0, RecoverySlot::Slot1] {
            let p = self.slot_path(slot);
            if p.exists() {
                fs::remove_file(&p)
                    .map_err(|e| AppError::Io(format!("remove recovery slot failed: {e}")))?;
            }
        }
        self.last_written_slot = None;
        Ok(())
    }
}

fn scan_latest_valid_in_dir(dir: &Path) -> Option<RecoveredCheckpoint> {
    let mut best: Option<RecoveredCheckpoint> = None;
    for slot in [RecoverySlot::Slot0, RecoverySlot::Slot1] {
        let path = dir.join(slot.file_name());
        let Ok(raw) = fs::read(&path) else {
            continue;
        };
        let Some(cp) = parse_and_verify_checkpoint(slot, &raw) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| cp.generation > b.generation) {
            best = Some(cp);
        }
    }
    best
}

/// Encodes a recovery checkpoint with structured header + exact payload bytes.
pub fn encode_checkpoint(generation: u64, payload: &[u8], digest: Sha256Digest) -> Vec<u8> {
    let header = format!(
        "{HEADER_MAGIC}\ngeneration={generation}\npayload_len={}\nsha256={}\n\n",
        payload.len(),
        digest.to_hex()
    );
    let mut out = Vec::with_capacity(header.len() + payload.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(payload);
    out
}

/// Strictly validates header magic, generation (> 0), declared byte length, SHA-256, and UTF-8.
pub fn parse_and_verify_checkpoint(slot: RecoverySlot, raw: &[u8]) -> Option<RecoveredCheckpoint> {
    let sep = raw.windows(2).position(|w| w == b"\n\n")?;
    let header_bytes = &raw[..sep];
    let payload_bytes = &raw[sep + 2..];
    if payload_bytes.len() > MAX_RECOVERY_PAYLOAD_BYTES {
        return None;
    }
    let header_str = std::str::from_utf8(header_bytes).ok()?;
    let mut lines = header_str.split('\n');
    if lines.next()? != HEADER_MAGIC {
        return None;
    }
    let gen_line = lines.next()?;
    let len_line = lines.next()?;
    let sha_line = lines.next()?;
    if lines.next().is_some() {
        return None;
    }

    let generation: u64 = gen_line.strip_prefix("generation=")?.parse().ok()?;
    if generation == 0 {
        return None;
    }
    let declared_len: usize = len_line.strip_prefix("payload_len=")?.parse().ok()?;
    if declared_len != payload_bytes.len() {
        return None;
    }
    let declared_hex = sha_line.strip_prefix("sha256=")?;
    let actual_digest = Sha256Digest::of(payload_bytes);
    if declared_hex != actual_digest.to_hex() {
        return None;
    }
    let payload = std::str::from_utf8(payload_bytes).ok()?.to_owned();
    Some(RecoveredCheckpoint {
        slot,
        generation,
        payload,
        sha256: actual_digest,
    })
}
