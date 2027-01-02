// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! R4 initial remediation tests:
//! - AUD-85: Same `RecoveryStore` instance retry after unlock without reopening.
//! - AUD-86: Pre-allocation bounds and strict JSON string decoding in `Session` recovery.
//! - AUD-66: Multi-session `SaveDispatcher` misdelivery recovery, unknown rejection, and worker loss.

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use sheet_app::{
    AppError, ProcessSaveGate, RecoverySlot, RecoveryStore, SaveCancelDelivery, SaveCapability,
    SaveDestination, SaveDispatchDelivery, SaveDispatcher, SaveFailure, SaveOutcome, Session,
    Sha256Digest, WindowsSaveOps, encode_checkpoint, execute_save, parse_and_verify_checkpoint,
};
use sheet_core::{
    DEFAULT_MINIMAL_WEBP_ICON, NewSheetInputs, ProfileField, StatusField, StatusRank,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("saga-seeker-r4init-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn default_inputs(id: &str) -> NewSheetInputs {
    NewSheetInputs {
        character_id: id.to_owned(),
        exported_at: "2026-12-27T00:00:00.0000000Z".to_owned(),
    }
}

#[test]
fn aud_85_same_store_instance_retry_after_unlock() {
    let dir = temp_dir("aud85-same-store");
    let rec_dir = dir.join("recovery");

    // 1. Seed Slot0 (gen 1) and Slot1 (gen 2) using an initial store.
    let mut seed_store = RecoveryStore::open(&rec_dir).unwrap();
    let cp1 = seed_store.write_next_generation("gen1-payload").unwrap();
    let cp2 = seed_store.write_next_generation("gen2-payload").unwrap();
    assert_eq!((cp1.slot, cp1.generation), (RecoverySlot::Slot0, 1));
    assert_eq!((cp2.slot, cp2.generation), (RecoverySlot::Slot1, 2));

    // 2. Exclusively lock Slot1 (gen 2), THEN open ONE `same_store` instance while locked.
    let slot1_path = seed_store.slot_path(RecoverySlot::Slot1);
    let lock_handle = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&slot1_path)
        .expect("acquire exclusive lock on Slot1");

    let mut same_store = RecoveryStore::open(&rec_dir).unwrap();
    // While locked, write on `same_store` MUST fail with RecoverySlotUnreadable.
    let err = same_store.write_next_generation("blocked-while-locked");
    assert!(
        matches!(
            err,
            Err(AppError::RecoverySlotUnreadable {
                slot: RecoverySlot::Slot1,
                ..
            })
        ),
        "expected RecoverySlotUnreadable on Slot1, got: {err:?}"
    );

    // 3. Release lock and retry on the EXACT SAME `same_store` instance WITHOUT reopening!
    drop(lock_handle);
    let cp3 = same_store
        .write_next_generation("gen3-same-instance")
        .expect("retry on same RecoveryStore instance after unlock must succeed");
    assert_eq!(
        cp3.generation, 3,
        "fresh rescan must discover gen 2 and advance monotonically to gen 3"
    );
    assert_eq!(
        cp3.slot,
        RecoverySlot::Slot0,
        "must write gen 3 to opposite slot (Slot0), preserving Slot1 (gen 2)"
    );

    // Verify Slot1 (gen 2) is completely preserved and Slot0 holds gen 3.
    let raw_slot1 = fs::read(&slot1_path).unwrap();
    let parsed_slot1 = parse_and_verify_checkpoint(RecoverySlot::Slot1, &raw_slot1).unwrap();
    assert_eq!(parsed_slot1.generation, 2);
    assert_eq!(parsed_slot1.payload, "gen2-payload");

    let raw_slot0 = fs::read(same_store.slot_path(RecoverySlot::Slot0)).unwrap();
    let parsed_slot0 = parse_and_verify_checkpoint(RecoverySlot::Slot0, &raw_slot0).unwrap();
    assert_eq!(parsed_slot0.generation, 3);
    assert_eq!(parsed_slot0.payload, "gen3-same-instance");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aud_86_recovery_bounds_and_strict_string_decode() {
    let dir = temp_dir("aud86-bounds");
    let sheet_dir = dir.join("sheet");
    let rec_dir = dir.join("recovery");
    fs::create_dir_all(&sheet_dir).unwrap();
    let ops = WindowsSaveOps;

    let orig_html =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs("aud86-1"))
            .unwrap();
    let orig_path = sheet_dir.join("orig.html");
    fs::write(&orig_path, &orig_html).unwrap();

    // Create a valid checkpoint first, then craft malicious payloads with VALID outer SHA-256.
    let mut base_sess = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    base_sess
        .edit_profile_field(ProfileField::BasicSettings, "正常な控え")
        .unwrap();
    let mut store = RecoveryStore::open(&rec_dir).unwrap();
    let valid_cp = base_sess.save_recovery_checkpoint(&mut store).unwrap();

    // Target session with an existing unsaved edit + Undo history that MUST stay intact on rejection.
    let mut target = Session::open_file(&orig_path, ProcessSaveGate::new(), &ops).unwrap();
    target
        .edit_status_rank(StatusField::Strength, StatusRank::A)
        .unwrap();
    let gen_before = target.generation();
    let expected_rank = target.status_rank(StatusField::Strength);
    let expected_name = target.name_value().map(str::to_owned);

    let malicious_payloads = [
        // Excessive counts that would panic/OOM if passed directly to Vec::with_capacity
        valid_cp
            .payload
            .replace("skills.count=0", "skills.count=999999999"),
        valid_cp
            .payload
            .replace("personalities.count=0", "personalities.count=999999999"),
        valid_cp
            .payload
            .replace("memories.count=0", "memories.count=999999999"),
        format!("{}\nmemory.0.tags.count=999999999", valid_cp.payload),
        // Short Unicode escape (\u12 instead of 4 hex digits)
        valid_cp.payload.replace("name=\"\"", "name=\"bad\\u12\""),
        // Unescaped quote inside JSON string token
        valid_cp.payload.replace("name=\"\"", "name=\"bad\"quote\""),
        // Unescaped ASCII control character (\x01) inside JSON string token
        valid_cp
            .payload
            .replace("name=\"\"", "name=\"bad\x01ctrl\""),
    ];

    for (case_idx, bad_payload) in malicious_payloads.iter().enumerate() {
        // Wrap in a VALID outer SSSE-V3-RECOVERY-1 envelope with matching SHA-256!
        let outer = encode_checkpoint(
            10 + case_idx as u64,
            bad_payload.as_bytes(),
            Sha256Digest::of(bad_payload.as_bytes()),
        );
        let parsed_outer = parse_and_verify_checkpoint(RecoverySlot::Slot0, &outer)
            .expect("outer envelope & SHA-256 are intentionally valid");
        let res = target.apply_recovered_checkpoint(&parsed_outer);
        assert!(
            res.is_err(),
            "case {case_idx} must be rejected cleanly without panic"
        );
        // Existing edit, generation, Undo history, and valid checkpoint on disk MUST remain intact.
        assert_eq!(target.generation(), gen_before);
        assert_eq!(target.status_rank(StatusField::Strength), expected_rank);
        assert_eq!(target.name_value().map(str::to_owned), expected_name);
        assert!(target.dirty());
        assert!(store.slot_path(valid_cp.slot).exists());
    }

    // Undo history was NOT clobbered by any rejected checkpoint.
    assert!(target.undo().unwrap());
    assert_eq!(
        target.status_rank(StatusField::Strength),
        Some(StatusRank::E)
    );
    assert!(!target.dirty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aud_66_multi_session_save_dispatch_misdelivery_and_worker_loss() {
    let dir = temp_dir("aud66-multi-session");
    let ops = WindowsSaveOps;

    let html_a =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs("aud66-a"))
            .unwrap();
    let html_b =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs("aud66-b"))
            .unwrap();
    let orig_a = dir.join("orig_a.html");
    let orig_b = dir.join("orig_b.html");
    fs::write(&orig_a, &html_a).unwrap();
    fs::write(&orig_b, &html_b).unwrap();

    // Two concurrent sessions sharing a process save gate, coordinated by SaveDispatcher.
    let gate = ProcessSaveGate::new();
    let mut sess_a = Session::open_file(&orig_a, gate.clone(), &ops).unwrap();
    let mut sess_b = Session::open_file(&orig_b, gate.clone(), &ops).unwrap();
    sess_a.edit_name("セッションA編集").unwrap();
    sess_b.edit_name("セッションB編集").unwrap();

    let mut dispatcher = SaveDispatcher::new();

    // 1. Begin saves on BOTH sessions and register in dispatcher.
    let dest_a = dir.join("saved_a.html");
    let dest_b = dir.join("saved_b.html");
    let req_a = sess_a.begin_save(&dest_a, SaveDestination::New).unwrap();
    let req_b = sess_b.begin_save(&dest_b, SaveDestination::New).unwrap();
    dispatcher.register_dispatch(&req_a).unwrap();
    dispatcher.register_dispatch(&req_b).unwrap();
    assert_eq!(dispatcher.pending_count(), 2);

    let gen_a = sess_a.generation();
    let gen_b = sess_b.generation();
    let res_a = execute_save(req_a, |_| gen_a, &ops);
    let res_b = execute_save(req_b, |_| gen_b, &ops);

    // 2. Misdelivery: deliver sess_a's result to sess_b -> MUST return Misdelivered with
    //    ownership of res_a intact and WITHOUT clearing sess_b's legitimate in_flight_request!
    let recovered_res_a = match dispatcher.deliver_result(&mut sess_b, res_a) {
        SaveDispatchDelivery::Misdelivered {
            expected_session_id,
            result,
        } => {
            assert_eq!(expected_session_id, sess_a.session_id());
            result
        }
        other => panic!("expected Misdelivered, got {other:?}"),
    };
    assert!(sess_b.in_flight_request_id().is_some());
    assert_eq!(dispatcher.pending_count(), 2);

    // 3. Route recovered res_a to true owner sess_a -> succeeds cleanly; sess_b still pending!
    match dispatcher.deliver_result(&mut sess_a, recovered_res_a) {
        SaveDispatchDelivery::Applied(Ok(SaveOutcome::Saved { dest, .. })) => {
            assert_eq!(dest, dest_a);
        }
        other => panic!("expected Applied(Saved) for sess_a, got {other:?}"),
    }
    assert!(!sess_a.dirty());
    assert!(sess_a.in_flight_request_id().is_none());
    assert_eq!(dispatcher.pending_count(), 1);

    // 4. Unknown/unregistered result delivered to sess_b MUST be RejectedUnknown while keeping
    //    sess_b's legitimate in-flight request intact.
    sess_a.edit_name("再編集A").unwrap();
    let dest_a2 = dir.join("saved_a2.html");
    let unregistered_req = sess_a.begin_save(&dest_a2, SaveDestination::New).unwrap();
    let gen_a2 = sess_a.generation();
    let unregistered_res = execute_save(unregistered_req, |_| gen_a2, &ops);
    match dispatcher.deliver_result(&mut sess_b, unregistered_res) {
        SaveDispatchDelivery::RejectedUnknown(res) => {
            // Apply directly to sess_a so sess_a's own in_flight is cleared cleanly.
            sess_a.apply_save_result(res).unwrap();
        }
        other => panic!("expected RejectedUnknown, got {other:?}"),
    }
    assert!(sess_b.in_flight_request_id().is_some());

    // Now deliver sess_b's legitimate result -> succeeds!
    match dispatcher.deliver_result(&mut sess_b, res_b) {
        SaveDispatchDelivery::Applied(Ok(SaveOutcome::Saved { dest, .. })) => {
            assert_eq!(dest, dest_b);
        }
        other => panic!("expected Applied(Saved) for sess_b, got {other:?}"),
    }
    assert!(!sess_b.dirty());
    assert_eq!(dispatcher.pending_count(), 0);

    // 5. Pre-publish channel disconnect: releases in_flight_request, keeps Available & draft.
    sess_a.edit_name("チャネル切断前編集").unwrap();
    let req_drop = sess_a
        .begin_save(dir.join("never_written.html"), SaveDestination::New)
        .unwrap();
    let drop_id = req_drop.request_id();
    dispatcher.register_dispatch(&req_drop).unwrap();
    drop(req_drop); // simulate worker channel drop before execution
    dispatcher
        .handle_worker_loss(
            &mut sess_a,
            drop_id,
            false,
            "channel disconnected pre-publish",
        )
        .expect("pre-publish disconnect releases in-flight without SaveUncertain");
    assert!(sess_a.in_flight_request_id().is_none());
    assert_eq!(sess_a.save_capability(), SaveCapability::Available);
    assert!(sess_a.dirty());
    assert!(sess_a.recovery_retained());
    assert_eq!(sess_a.name_value(), Some("チャネル切断前編集"));

    // 6. Mid-save worker panic (may_have_published == true): latches SaveUncertain across BOTH sessions!
    let req_panic = sess_a
        .begin_save(dir.join("maybe_published.html"), SaveDestination::New)
        .unwrap();
    let panic_id = req_panic.request_id();
    dispatcher.register_dispatch(&req_panic).unwrap();
    drop(req_panic);
    let panic_res = dispatcher.handle_worker_loss(
        &mut sess_a,
        panic_id,
        true,
        "save worker panicked during publish",
    );
    assert!(matches!(panic_res, Err(SaveFailure::Uncertain { .. })));
    assert!(sess_a.in_flight_request_id().is_none());
    assert!(matches!(
        sess_a.save_capability(),
        SaveCapability::SaveUncertain { .. }
    ));
    assert!(!sess_a.can_start_save());
    assert!(!sess_b.can_start_save());
    assert!(sess_a.recovery_retained());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aud_66_cancel_request_misdelivery_recovery_and_isolation() {
    let dir = temp_dir("aud66-cancel-misdelivery");
    let ops = WindowsSaveOps;

    let html_a =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs("aud66-ca"))
            .unwrap();
    let html_b =
        Session::create_blank_sheet_html(DEFAULT_MINIMAL_WEBP_ICON, &default_inputs("aud66-cb"))
            .unwrap();
    let orig_a = dir.join("orig_a.html");
    let orig_b = dir.join("orig_b.html");
    fs::write(&orig_a, &html_a).unwrap();
    fs::write(&orig_b, &html_b).unwrap();

    let gate = ProcessSaveGate::new();
    let mut sess_a = Session::open_file(&orig_a, gate.clone(), &ops).unwrap();
    let mut sess_b = Session::open_file(&orig_b, gate.clone(), &ops).unwrap();
    sess_a.edit_name("取消対象A編集").unwrap();
    sess_b.edit_name("継続保存B編集").unwrap();

    let mut dispatcher = SaveDispatcher::new();
    let cancel_dest_a = dir.join("cancelled_a.html");
    let save_dest_b = dir.join("saved_b.html");

    let req_a = sess_a
        .begin_save(&cancel_dest_a, SaveDestination::New)
        .unwrap();
    let req_b = sess_b
        .begin_save(&save_dest_b, SaveDestination::New)
        .unwrap();
    dispatcher.register_dispatch(&req_a).unwrap();
    dispatcher.register_dispatch(&req_b).unwrap();
    assert_eq!(dispatcher.pending_count(), 2);

    // 1. Misdeliver A's cancel request to B -> MUST return Misdelivered with unconsumed req_a
    //    AND keep BOTH sessions' legitimate in-flight requests intact!
    let recovered_req_a = match dispatcher.cancel_registered(&mut sess_b, req_a) {
        SaveCancelDelivery::Misdelivered {
            expected_session_id,
            request,
        } => {
            assert_eq!(expected_session_id, sess_a.session_id());
            request
        }
        other => panic!("expected Misdelivered for A's cancel request sent to B, got {other:?}"),
    };
    assert!(sess_a.in_flight_request_id().is_some());
    assert!(sess_b.in_flight_request_id().is_some());
    assert_eq!(dispatcher.pending_count(), 2);

    // 2. Re-deliver recovered req_a to true owner sess_a -> Cancelled cleanly!
    match dispatcher.cancel_registered(&mut sess_a, recovered_req_a) {
        SaveCancelDelivery::Cancelled(Ok(())) => {}
        other => panic!("expected Cancelled(Ok(())) on true owner sess_a, got {other:?}"),
    }
    assert!(sess_a.in_flight_request_id().is_none());
    assert!(sess_a.can_start_save());
    assert!(sess_a.dirty());
    assert_eq!(sess_a.name_value(), Some("取消対象A編集"));
    assert!(
        !cancel_dest_a.exists(),
        "cancelled destination file must NOT be created"
    );
    assert_eq!(dispatcher.pending_count(), 1);

    // 3. Unregistered cancel request MUST return RejectedUnknown WITH ownership preserved!
    let unreg_dest = dir.join("unregistered_a.html");
    let unreg_req = sess_a
        .begin_save(&unreg_dest, SaveDestination::New)
        .unwrap();
    let returned_unreg = match dispatcher.cancel_registered(&mut sess_a, unreg_req) {
        SaveCancelDelivery::RejectedUnknown(req) => req,
        other => panic!("expected RejectedUnknown with ownership preserved, got {other:?}"),
    };
    // Because ownership was preserved, sess_a can still cancel it directly and remain healthy!
    sess_a.cancel_save(returned_unreg).unwrap();
    assert!(sess_a.in_flight_request_id().is_none());
    assert!(!unreg_dest.exists());

    // 4. Verify A can now start & complete a new save, AND B's original save completes cleanly.
    let retry_dest_a = dir.join("retried_a.html");
    let retry_req_a = sess_a
        .begin_save(&retry_dest_a, SaveDestination::New)
        .unwrap();
    dispatcher.register_dispatch(&retry_req_a).unwrap();
    let gen_a = sess_a.generation();
    let res_a = execute_save(retry_req_a, |_| gen_a, &ops);
    match dispatcher.deliver_result(&mut sess_a, res_a) {
        SaveDispatchDelivery::Applied(Ok(SaveOutcome::Saved { dest, .. })) => {
            assert_eq!(dest, retry_dest_a);
        }
        other => panic!("expected retried save for sess_a to succeed, got {other:?}"),
    }

    let gen_b = sess_b.generation();
    let res_b = execute_save(req_b, |_| gen_b, &ops);
    match dispatcher.deliver_result(&mut sess_b, res_b) {
        SaveDispatchDelivery::Applied(Ok(SaveOutcome::Saved { dest, .. })) => {
            assert_eq!(dest, save_dest_b);
        }
        other => panic!("expected original save for sess_b to succeed, got {other:?}"),
    }

    assert_eq!(dispatcher.pending_count(), 0);
    assert!(!sess_a.dirty());
    assert!(!sess_b.dirty());
    assert!(retry_dest_a.exists());
    assert!(save_dest_b.exists());
    assert!(!cancel_dest_a.exists());

    let _ = fs::remove_dir_all(&dir);
}
