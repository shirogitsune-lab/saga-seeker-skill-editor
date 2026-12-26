// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! File identity, SHA-256 digest, and initial original pin types.

use std::fmt;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// 32-byte SHA-256 digest.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sha256Digest([u8; 32]);

impl Sha256Digest {
    pub const fn from_raw(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let out = hasher.finalize();
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&out);
        Self(arr)
    }

    pub fn to_hex(self) -> String {
        use std::fmt::Write as _;
        let mut s = String::with_capacity(64);
        for b in self.0 {
            let _ = write!(s, "{b:02X}");
        }
        s
    }
}

impl fmt::Debug for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sha256({})", self.to_hex())
    }
}

/// OS-level file identity (volume serial + 64-bit file index on NTFS) plus resolved final path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    pub volume_serial: u32,
    pub file_index_high: u32,
    pub file_index_low: u32,
    pub final_path: PathBuf,
}

impl FileIdentity {
    /// Returns `true` if two identities refer to the same physical file (including hardlinks,
    /// case variants, relative paths, symlinks, and junctions).
    pub fn same_physical_file(&self, other: &Self) -> bool {
        self.volume_serial == other.volume_serial
            && self.file_index_high == other.file_index_high
            && self.file_index_low == other.file_index_low
    }
}

/// Result of probing a candidate destination or original file.
///
/// Crucially distinguishes `NotFound` (`ERROR_FILE_NOT_FOUND` only) from `Indeterminate`
/// (`ERROR_ACCESS_DENIED`, sharing violations, broken reparse points, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetProbe {
    NotFound,
    Existing {
        identity: FileIdentity,
        file_size: u64,
        last_write_time: u64,
        sha256: Sha256Digest,
    },
    Indeterminate {
        code: u32,
        message: String,
    },
}

/// Immutable protection pin for the initial original sheet (A) opened in a session (AUD-35 / AUD-65).
///
/// Captures physical file identity, byte size, last-write timestamp, and SHA-256 via a shared
/// [`TargetSnapshot`], and remains unchanged across subsequent saves (B, C, ...) so A can never
/// be overwritten or silently altered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialOriginalPin {
    path: PathBuf,
    snapshot: TargetSnapshot,
}

impl InitialOriginalPin {
    pub fn new(path: PathBuf, snapshot: TargetSnapshot) -> Self {
        Self { path, snapshot }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn snapshot(&self) -> &TargetSnapshot {
        &self.snapshot
    }

    pub fn identity(&self) -> &FileIdentity {
        &self.snapshot.identity
    }

    pub fn file_size(&self) -> u64 {
        self.snapshot.file_size
    }

    pub fn last_write_time(&self) -> u64 {
        self.snapshot.last_write_time
    }

    pub fn sha256(&self) -> Sha256Digest {
        self.snapshot.sha256
    }
}

/// Snapshot of an existing target file captured at overwrite-confirmation time (AUD-57).
///
/// Captures physical file identity, byte size, last-write timestamp, and SHA-256 so any
/// deletion, replacement, content edit, or timestamp-only modification after confirmation
/// is detected before publishing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSnapshot {
    pub identity: FileIdentity,
    pub file_size: u64,
    pub last_write_time: u64,
    pub sha256: Sha256Digest,
}

impl TargetSnapshot {
    /// Converts an existing [`TargetProbe`] into a [`TargetSnapshot`].
    pub fn from_probe(probe: TargetProbe) -> Option<Self> {
        match probe {
            TargetProbe::Existing {
                identity,
                file_size,
                last_write_time,
                sha256,
            } => Some(Self {
                identity,
                file_size,
                last_write_time,
                sha256,
            }),
            TargetProbe::NotFound | TargetProbe::Indeterminate { .. } => None,
        }
    }

    /// Returns `true` only if physical identity, file size, last-write time, and SHA-256 all match.
    pub fn matches(
        &self,
        identity: &FileIdentity,
        file_size: u64,
        last_write_time: u64,
        sha256: Sha256Digest,
    ) -> bool {
        self.identity.same_physical_file(identity)
            && self.file_size == file_size
            && self.last_write_time == last_write_time
            && self.sha256 == sha256
    }
}

/// Explicit save destination mode distinguishing new-file creation from confirmed overwrite (AUD-57).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveDestination {
    /// User selected a new destination path that must not exist at save time.
    New,
    /// User confirmed overwriting an existing file captured by this snapshot.
    ConfirmedOverwrite(TargetSnapshot),
}
