// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Save I/O seam (`SaveOps`) separating real Windows NTFS operations from fault-injection tests.

use std::path::{Path, PathBuf};

use crate::identity::{TargetProbe, TargetSnapshot};
use crate::{AppError, Win32Error};

/// Execution checkpoints exposed to `SaveOps` hooks for deterministic fault/race injection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStage {
    AfterTargetConfirm,
    BeforePublish,
    AfterPublishBeforeReload,
    BeforeBackupVerify,
    BeforeBackupDelete,
}

/// Seam for file-system operations during the 8-stage atomic save protocol.
pub trait SaveOps {
    fn probe_file(&self, path: &Path) -> TargetProbe;
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, AppError>;

    /// Reads file bytes and full [`TargetSnapshot`] atomically from a single handle where
    /// supported (AUD-65). Default fallback probes and verifies hash consistency.
    fn read_file_with_snapshot(&self, path: &Path) -> Result<(Vec<u8>, TargetSnapshot), AppError> {
        let snap = match self.probe_file(path) {
            TargetProbe::Existing {
                identity,
                file_size,
                last_write_time,
                sha256,
            } => TargetSnapshot {
                identity,
                file_size,
                last_write_time,
                sha256,
            },
            TargetProbe::NotFound => {
                return Err(AppError::Io(format!(
                    "original sheet not found: {}",
                    path.display()
                )));
            }
            TargetProbe::Indeterminate { code, message } => {
                return Err(AppError::IndeterminateFile { code, message });
            }
        };
        let bytes = self.read_bytes(path)?;
        if crate::identity::Sha256Digest::of(&bytes) != snap.sha256 {
            return Err(AppError::Io(
                "original sheet changed while being opened".to_owned(),
            ));
        }
        Ok((bytes, snap))
    }
    fn write_temp_and_sync(&self, dir: &Path, bytes: &[u8]) -> Result<PathBuf, AppError>;
    fn allocate_backup_path(&self, dir: &Path) -> Result<PathBuf, AppError>;
    fn rename_new_non_overwriting(&self, temp: &Path, dest: &Path) -> Result<(), Win32Error>;
    fn replace_existing(
        &self,
        dest: &Path,
        temp: &Path,
        backup: Option<&Path>,
    ) -> Result<(), Win32Error>;
    fn remove_file(&self, path: &Path) -> Result<(), AppError>;
    /// Deletes a verified backup file ONLY if its live physical identity, size, timestamp, and
    /// SHA-256 still match `expected` (AUD-59 TOCTOU-safe deletion).
    fn remove_verified_backup(
        &self,
        path: &Path,
        expected: &TargetSnapshot,
    ) -> Result<(), AppError>;
    fn path_exists(&self, path: &Path) -> bool;

    /// Optional stage hook (no-op in production; used by fault-injection tests for S1-05/06/07).
    fn on_stage(&self, _stage: SaveStage) {}
}

/// Production Windows NTFS adapter backed by `platform::windows`.
#[cfg(windows)]
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsSaveOps;

#[cfg(windows)]
impl SaveOps for WindowsSaveOps {
    fn probe_file(&self, path: &Path) -> TargetProbe {
        crate::platform::windows::probe_file(path)
    }

    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, AppError> {
        std::fs::read(path).map_err(|e| AppError::Io(e.to_string()))
    }

    fn read_file_with_snapshot(&self, path: &Path) -> Result<(Vec<u8>, TargetSnapshot), AppError> {
        crate::platform::windows::read_file_with_snapshot(path)
    }

    fn write_temp_and_sync(&self, dir: &Path, bytes: &[u8]) -> Result<PathBuf, AppError> {
        crate::platform::windows::write_exclusive_temp_and_sync(dir, bytes)
    }

    fn allocate_backup_path(&self, dir: &Path) -> Result<PathBuf, AppError> {
        crate::platform::windows::allocate_unused_backup_path(dir)
    }

    fn rename_new_non_overwriting(&self, temp: &Path, dest: &Path) -> Result<(), Win32Error> {
        crate::platform::windows::rename_new_non_overwriting(temp, dest)
    }

    fn replace_existing(
        &self,
        dest: &Path,
        temp: &Path,
        backup: Option<&Path>,
    ) -> Result<(), Win32Error> {
        crate::platform::windows::replace_existing_file(dest, temp, backup)
    }

    fn remove_file(&self, path: &Path) -> Result<(), AppError> {
        std::fs::remove_file(path).map_err(|e| AppError::Io(e.to_string()))
    }

    fn remove_verified_backup(
        &self,
        path: &Path,
        expected: &TargetSnapshot,
    ) -> Result<(), AppError> {
        crate::platform::windows::remove_file_if_snapshot_matches(path, expected)
    }

    fn path_exists(&self, path: &Path) -> bool {
        path.exists()
    }
}
