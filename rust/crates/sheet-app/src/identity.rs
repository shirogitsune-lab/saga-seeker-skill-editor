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
        sha256: Sha256Digest,
    },
    Indeterminate {
        code: u32,
        message: String,
    },
}

/// Immutable protection pin for the initial original sheet (A) opened in a session (AUD-35).
///
/// Remains unchanged across subsequent saves (B, C, ...) so A can never be overwritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialOriginalPin {
    path: PathBuf,
    identity: FileIdentity,
    sha256: Sha256Digest,
}

impl InitialOriginalPin {
    pub fn new(path: PathBuf, identity: FileIdentity, sha256: Sha256Digest) -> Self {
        Self {
            path,
            identity,
            sha256,
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn identity(&self) -> &FileIdentity {
        &self.identity
    }

    pub fn sha256(&self) -> Sha256Digest {
        self.sha256
    }
}

/// Snapshot of an existing target file captured at overwrite-confirmation time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSnapshot {
    pub identity: FileIdentity,
    pub sha256: Sha256Digest,
}
