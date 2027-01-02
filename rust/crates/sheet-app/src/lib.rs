// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![deny(unsafe_code)]
//! Application session, undo/redo, original protection, and Windows atomic save for v3 (R3-S1).
//!
//! Memory profile: allocation-conscious; Win32 FFI is isolated under `platform::windows`.

mod dispatcher;
mod identity;
mod ops;
pub(crate) mod platform;
mod recovery;
mod session;
mod session_g4a;
mod session_skills;
mod settings;

use std::path::PathBuf;

use sheet_core::CoreError;
use thiserror::Error;

pub use crate::dispatcher::{SaveCancelDelivery, SaveDispatchDelivery, SaveDispatcher};
pub use crate::identity::{
    FileIdentity, InitialOriginalPin, SaveDestination, Sha256Digest, TargetProbe, TargetSnapshot,
};
#[cfg(windows)]
pub use crate::ops::WindowsSaveOps;
pub use crate::ops::{SaveOps, SaveStage};
pub use crate::recovery::{
    MAX_RECOVERY_PAYLOAD_BYTES, RecoveredCheckpoint, RecoveryCorruption, RecoveryScanReport,
    RecoverySlot, RecoveryStore, SlotState, encode_checkpoint, parse_and_verify_checkpoint,
    parse_and_verify_checkpoint_detailed,
};
pub use crate::session::{
    ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    ERROR_UNABLE_TO_REMOVE_REPLACED, MemoryHistorySlotSummary, ProcessSaveGate,
    RemovedSubIconBackup, SaveCapability, SaveExecution, SaveOutcome, SaveRequest, SaveRequestId,
    SaveResult, Session, SessionGeneration, SessionId, SkillHistorySlotSummary, SkillSnapshot,
    SubIconHistorySlotSummary, VerifiedBaseline, execute_save, handle_replace_error, sha256_bytes,
};
#[cfg(windows)]
pub use crate::settings::WindowsHkcuReader;
pub use crate::settings::{
    AppSettings, BackgroundMode, LegacyRegistryReader, SettingsStore, StartupDisplayMode,
    ThemeMode, V230_HKCU_BASE_KEY,
};

/// Win32 API error capturing `GetLastError()` immediately at the failing call site.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{api} failed with Win32 error {code}")]
pub struct Win32Error {
    pub code: u32,
    pub api: &'static str,
}

impl Win32Error {
    pub const fn new(code: u32, api: &'static str) -> Self {
        Self { code, api }
    }
}

/// General application-layer error.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Core(#[from] CoreError),

    #[error("I/O error: {0}")]
    Io(String),

    #[error("file state indeterminate (Win32 error {code}): {message}")]
    IndeterminateFile { code: u32, message: String },

    #[error("could not allocate an unused backup filename in destination directory")]
    BackupAllocationFailed,

    #[error(
        "recovery slot {slot:?} is unreadable ({reason}); refusing to overwrite unverified generation"
    )]
    RecoverySlotUnreadable { slot: RecoverySlot, reason: String },
}

/// Structured failure outcomes of [`Session::save_as`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveFailure {
    #[error("save blocked by current capability state: {0:?}")]
    SaveBlockedByCapability(SaveCapability),

    #[error("refused to overwrite the initial original character sheet")]
    OriginalOverwriteRejected,

    #[error("destination already exists and requires explicit overwrite confirmation")]
    OverwriteConfirmationRequired,

    #[error("destination state is indeterminate (Win32 error {code}): {message}")]
    IndeterminateTarget { code: u32, message: String },

    #[error("destination changed externally before publish")]
    ExternalUpdateBeforePublish,

    #[error("session generation changed before publish; save aborted without writing")]
    GenerationChangedBeforePublish,

    #[error("save request does not match this session's active in-flight save")]
    MismatchedSaveRequest,

    #[error("save result does not match this session's active in-flight save")]
    MismatchedSaveResult,

    #[error("save aborted before publish: {0}")]
    PrePublishAborted(String),

    #[error("save outcome is uncertain (process save disabled): {cause}")]
    Uncertain {
        cause: String,
        preserved_paths: Vec<PathBuf>,
    },
}
