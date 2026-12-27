// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Multi-session save request/result dispatcher with misdelivery recovery and worker-loss
//! handling (AUD-66, R4 prerequisite before multi-window async save).

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::{SaveFailure, SaveOutcome, SaveRequest, SaveRequestId, SaveResult, Session, SessionId};

/// Outcome of attempting to deliver a [`SaveResult`] to a target [`Session`].
#[derive(Debug)]
pub enum SaveDispatchDelivery {
    /// Result matched the registered `(session_id, request_id)` and was applied to the session.
    Applied(Result<SaveOutcome, SaveFailure>),
    /// Result belonged to a different session; ownership of `result` is returned intact so the
    /// caller can route it to `expected_session_id` without disturbing the wrong session's state.
    Misdelivered {
        expected_session_id: SessionId,
        result: SaveResult,
    },
    /// Result was unknown, stale, or forged (not tracked in the active pending registry);
    /// rejected without modifying any legitimate in-flight request.
    RejectedUnknown(SaveResult),
}

/// Outcome of attempting to cancel a registered [`SaveRequest`] on a target [`Session`] (AUD-66).
///
/// Always returns ownership of `SaveRequest` on mismatch or unknown registration so a misdelivered
/// cancellation can be re-routed to the true issuing session without leaving `in_flight_request`
/// or `pending` stuck.
#[derive(Debug)]
pub enum SaveCancelDelivery {
    /// Request matched the registered `(session_id, request_id)` and was cancelled on `target_session`.
    Cancelled(Result<(), SaveFailure>),
    /// Request belonged to a different registered session; ownership of `request` is returned intact
    /// so the caller can re-deliver it to `expected_session_id` without disturbing either session.
    Misdelivered {
        expected_session_id: SessionId,
        request: SaveRequest,
    },
    /// Request was not tracked in `pending` (or its `session_id` mismatched the registry);
    /// ownership of `request` is returned intact without modifying `target_session`.
    RejectedUnknown(SaveRequest),
}

/// Tracks active dispatched save requests across multiple [`Session`] instances (AUD-66).
///
/// Enforces all 6 AUD-66 invariants:
/// 1. Explicit ownership & routing of `(SessionId, SaveRequestId)`.
/// 2. Returning misdelivered `SaveResult` values to the issuing session without clobbering
///    the wrong session's `in_flight_request`.
/// 3. Clearing `in_flight_request` only on verified completion, cancellation, or worker-loss
///    recovery of that exact request.
/// 4. Safe recovery on channel disconnect (pre-publish) or worker panic (`SaveUncertain`).
/// 5. Rejecting unknown/forged results while keeping legitimate pending requests intact.
/// 6. Deterministic multi-session coordination.
#[derive(Debug, Default)]
pub struct SaveDispatcher {
    pending: BTreeMap<SaveRequestId, (SessionId, PathBuf)>,
}

impl SaveDispatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a [`SaveRequest`] before handing it off to an async worker.
    pub fn register_dispatch(&mut self, request: &SaveRequest) -> Result<(), SaveFailure> {
        let req_id = request.request_id();
        if self.pending.contains_key(&req_id) {
            return Err(SaveFailure::PrePublishAborted(
                "duplicate SaveRequestId registered in dispatcher".to_owned(),
            ));
        }
        self.pending
            .insert(req_id, (request.session_id(), request.dest().to_path_buf()));
        Ok(())
    }

    /// Returns the number of currently tracked pending save requests.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Attempts to deliver `result` to `target_session`.
    ///
    /// - If `result` belongs to another tracked session, returns `Misdelivered` with ownership
    ///   of `result` preserved and `pending` untouched.
    /// - If `result` is not tracked in `pending`, returns `RejectedUnknown` without mutating
    ///   `target_session` or its legitimate `in_flight_request`.
    /// - If `result` matches both `pending` and `target_session`, removes it from `pending`
    ///   and applies it via `target_session.apply_save_result(result)`.
    pub fn deliver_result(
        &mut self,
        target_session: &mut Session,
        result: SaveResult,
    ) -> SaveDispatchDelivery {
        let req_id = result.request_id();
        let Some(&(expected_session_id, _)) = self.pending.get(&req_id) else {
            return SaveDispatchDelivery::RejectedUnknown(result);
        };
        if result.session_id() != expected_session_id {
            return SaveDispatchDelivery::RejectedUnknown(result);
        }
        if target_session.session_id() != expected_session_id {
            return SaveDispatchDelivery::Misdelivered {
                expected_session_id,
                result,
            };
        }
        self.pending.remove(&req_id);
        let outcome = target_session.apply_save_result(result);
        SaveDispatchDelivery::Applied(outcome)
    }

    /// Cancels a registered request that was never executed on a worker, returning ownership of
    /// `request` intact on misdelivery or unknown registration so the caller can recover cleanly
    /// without cloning `SaveRequest` or leaving `in_flight_request` stuck (AUD-66).
    pub fn cancel_registered(
        &mut self,
        target_session: &mut Session,
        request: SaveRequest,
    ) -> SaveCancelDelivery {
        let req_id = request.request_id();
        let Some(&(expected_session_id, _)) = self.pending.get(&req_id) else {
            return SaveCancelDelivery::RejectedUnknown(request);
        };
        if request.session_id() != expected_session_id {
            return SaveCancelDelivery::RejectedUnknown(request);
        }
        if target_session.session_id() != expected_session_id {
            return SaveCancelDelivery::Misdelivered {
                expected_session_id,
                request,
            };
        }
        self.pending.remove(&req_id);
        SaveCancelDelivery::Cancelled(target_session.cancel_save(request))
    }

    /// Handles worker channel disconnect or worker panic for a registered `request_id` (AUD-66).
    pub fn handle_worker_loss(
        &mut self,
        target_session: &mut Session,
        request_id: SaveRequestId,
        may_have_published: bool,
        cause: impl Into<String>,
    ) -> Result<(), SaveFailure> {
        let Some(&(expected_session_id, ref dest)) = self.pending.get(&request_id) else {
            return Err(SaveFailure::PrePublishAborted(
                "worker loss request_id is not registered in dispatcher".to_owned(),
            ));
        };
        if target_session.session_id() != expected_session_id {
            return Err(SaveFailure::PrePublishAborted(
                "worker loss target session does not match registered owner".to_owned(),
            ));
        }
        let preserved = vec![dest.clone()];
        self.pending.remove(&request_id);
        target_session.abort_in_flight_on_worker_loss(
            request_id,
            may_have_published,
            cause,
            preserved,
        )
    }
}
