import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const recovery = readFileSync(new URL("../../src-tauri/src/commands/startup_recovery.rs", import.meta.url), "utf8");
const bootstrap = readFileSync(new URL("../../src-tauri/src/app_bootstrap.rs", import.meta.url), "utf8");
const main = readFileSync(new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");
const shutdown = readFileSync(new URL("../../src-tauri/src/commands/application_runtime/shutdown.rs", import.meta.url), "utf8");
const helper = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge.rs", import.meta.url), "utf8");
const helperRuntime = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge_runtime.rs", import.meta.url), "utf8");
const transport = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport.rs", import.meta.url), "utf8");
const nativeOwner = readFileSync(new URL("../../../../Backend/NativeCuda/src/owner.rs", import.meta.url), "utf8");
const nativeDispatch = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
const meetingLifecycle = readFileSync(new URL("../../src-tauri/src/commands/meeting_session/lifecycle.rs", import.meta.url), "utf8");
const helperCancellationTests = readFileSync(
  new URL("../../src-tauri/src/commands/helper_bridge_contract_tests.rs", import.meta.url),
  "utf8",
);
const applicationLifecycle = readFileSync(
  new URL("../../src-tauri/src/commands/application_runtime/lifecycle.rs", import.meta.url),
  "utf8",
);
const resources = readFileSync(
  new URL("../../src-tauri/src/commands/application_runtime/resources.rs", import.meta.url),
  "utf8",
);
const closePolicy = readFileSync(
  new URL("../../src/app/runtime/closePolicy.ts", import.meta.url),
  "utf8",
);
const closeController = readFileSync(
  new URL("../../src/app/runtime/closeController.ts", import.meta.url),
  "utf8",
);
const meetingSound = readFileSync(
  new URL("../../src-tauri/src/engine/audio/meeting_sound_capture.rs", import.meta.url),
  "utf8",
);
const meetingConsumers = readFileSync(
  new URL("../../src-tauri/src/commands/meeting_session/consumer_runtime.rs", import.meta.url),
  "utf8",
);
const meetingPlayback = readFileSync(
  new URL("../../src-tauri/src/commands/meeting_session/playback_runtime.rs", import.meta.url),
  "utf8",
);
const sileroProducer = readFileSync(
  new URL("../../src-tauri/src/engine/audio/finalized_utterance.rs", import.meta.url),
  "utf8",
);
const sileroCpu = readFileSync(
  new URL("../../src-tauri/src/engine/audio/speech_ingress.rs", import.meta.url),
  "utf8",
);
const finalizedWav = readFileSync(
  new URL("../../src-tauri/src/engine/audio/live_segment_writer.rs", import.meta.url),
  "utf8",
);
const ttsPipeline = readFileSync(
  new URL("../../src-tauri/src/commands/meeting_session/outbound_pipeline.rs", import.meta.url),
  "utf8",
);

test("startup recovery never resumes Meeting and cleans only bounded cache namespaces", () => {
  assert.match(bootstrap, /begin_startup_recovery/);
  assert.match(recovery, /audio_segments/);
  assert.match(recovery, /meeting_tts/);
  assert.match(recovery, /helper_functional_readiness/);
  assert.doesNotMatch(recovery, /start_meeting_translation|begin_application_meeting_session/);
  assert.doesNotMatch(recovery, /remove_dir_all\([^)]*user_cache_dir/);
});

test("active previous process prevents destructive stale cleanup without trusting reused PIDs", () => {
  assert.match(recovery, /marker_process_is_alive/);
  assert.match(recovery, /process\.start_time\(\)/);
  assert.match(recovery, /marker_matches_process_start/);
  assert.match(recovery, /let Some\(marker\) = read_marker[\s\S]*stale_paths\.push\(path\)/);
  assert.match(recovery, /another_instance_detected = live_other_found/);
  assert.match(recovery, /Shared Meeting cache was left untouched|did not modify the other process's Meeting cache/);
});

test("clean app exit remains fail-closed and clears the marker after helper shutdown", () => {
  assert.match(main, /application_runtime::prepare_for_app_exit\(\)/);
  assert.match(shutdown, /if !result\.ok \|\| result\.status\.has_session/);
  assert.match(shutdown, /finish_app_exit\(\s*&latest_runtime_session_state\(\),\s*super::super::meeting_session::meeting_stop_cleanup_pending\(\),\s*super::super::helper_bridge::shutdown_helper_bridge_for_app_exit,\s*super::super::startup_recovery::mark_clean_shutdown,\s*\)/);
  assert.doesNotMatch(shutdown, /codex_gateway::/);
  assert.match(shutdown, /runtime\.blocker != "runtime_session:no_active_session"/);
  assert.match(shutdown, /\|\| cleanup_pending/);
  assert.match(shutdown, /shutdown_helper\(\) && mark_clean\(\)/);
  assert.ok(shutdown.indexOf("mark_clean_shutdown") > shutdown.indexOf("shutdown_helper_bridge_for_app_exit"));
});

test("native owner cleanup retains unjoined resources and clean-exit marker is fail-closed", () => {
  const core = helperRuntime.slice(helperRuntime.indexOf("fn try_close_native_inference("), helperRuntime.indexOf("static HELPER_BRIDGE_RUNTIME"));
  const stop = helperRuntime.slice(helperRuntime.indexOf("pub fn stop_child("), helperRuntime.indexOf("mod readiness_contract_tests"));
  assert.match(core, /native\.owner\.try_close\(\) != Ok\(true\)/);
  assert.match(core, /if native\.session_id\.is_none\(\) \{\s*self\.native_inference = None;/);
  assert.match(stop, /while !runtime\.try_close_native_inference\(\)/);
  assert.match(stop, /if started\.elapsed\(\) >= HELPER_CLEANUP_BUDGET \{ return false; \}/);
  assert.match(helperRuntime, /HELPER_CLEANUP_BUDGET: Duration = Duration::from_millis\(250\)/);
  assert.match(helper, /pub\(crate\) fn shutdown_helper_bridge_for_app_exit\(\) -> bool \{[\s\S]*?runtime\(\)\.try_lock\(\)/);
  assert.match(helper, /if !stop_child\(&mut runtime\) \{[\s\S]*?"helper_bridge:cleanup_incomplete",[\s\S]*?return false/);
  assert.match(helper, /let cleanup_unverified = runtime\.last_error\.as_deref\(\)\s*== Some\("helper_bridge:cleanup_incomplete"\)/);
  assert.match(helper, /if !stop_child\(&mut runtime\) \{[\s\S]*?"Meeting helper Stop could not verify native owner cleanup/);
  assert.match(meetingLifecycle, /helper_cancel\.ok/);
  assert.match(shutdown, /shutdown_helper\(\) && mark_clean\(\)/);
});

test("native request receipt retains the permit and owner until completion or cancellation", () => {
  assert.match(transport, /acquire_scoped_helper_task_permit\(priority, wait_generation, deferred_deadline\)/);
  assert.match(nativeOwner, /mpsc::sync_channel::<Request>\(1\)/);
  assert.match(nativeOwner, /self\.active\.as_ref\(\)\.is_some_and\(\|state\| !state\.done\.load\(Ordering::Acquire\)\)/);
  assert.match(nativeOwner, /return Err\(Error::OwnerBusy\)/);
  const dropReceipt = nativeOwner.slice(nativeOwner.indexOf("impl Drop for PendingInference"), nativeOwner.indexOf("pub struct RuntimeOwner"));
  assert.match(dropReceipt, /cancelled\.store\(true, Ordering::Release\)/);
  assert.match(dropReceipt, /reply\.recv\(\)/);
  assert.match(dropReceipt, /self\.state\.done\.store\(true, Ordering::Release\)/);
  assert.ok(nativeDispatch.indexOf("drop(host);") < nativeDispatch.indexOf("pending.wait_output()"));
  assert.match(nativeDispatch, /host\.generation_token != bridge_generation/);
  assert.match(nativeDispatch, /host\.active_request_id\.as_deref\(\) != Some\(request_id\)/);
  assert.match(nativeOwner, /fn admitted_handoff_retains_blocked_owner_and_rejects_second_request/);
});

test("native owner fault and failed join cannot be erased by Retry Stop", () => {
  const close = nativeOwner.slice(nativeOwner.indexOf("pub fn try_close("), nativeOwner.indexOf("impl Drop for RuntimeOwner"));
  assert.match(close, /self\.cancel_active\(\);/);
  assert.match(close, /drop\(self\.sender\.take\(\)\)/);
  assert.match(close, /if self\.join_failed \{ return Err\(Error::OwnerThreadFailed\); \}/);
  assert.match(close, /!thread\.is_finished\(\)/);
  assert.match(close, /return Ok\(false\)/);
  assert.match(close, /thread\.join\(\)\.is_err\(\)/);
  assert.match(close, /self\.join_failed = true/);
  assert.match(nativeOwner, /fn fatal_result_revokes_owner_even_when_receipt_is_discarded/);
  assert.match(nativeOwner, /fn wrong_stage_status_and_missing_receipt_revoke_owner_before_thread_exit/);
  assert.doesNotMatch(helperRuntime + transport, /begin_worker_stdout_read|begin_worker_stdin_write|spawn_stderr_logger|child\.kill\(\)/);
});

test("worker restart admission is native, generation-scoped, and updater-safe", () => {
  const internal = helper.slice(
    helper.indexOf("fn start_helper_bridge_internal("),
    helper.indexOf("pub fn start_helper_bridge()"),
  );
  const publicStart = helper.slice(
    helper.indexOf("pub fn start_helper_bridge()"),
    helper.indexOf("pub(crate) fn shutdown_helper_bridge_for_app_exit()"),
  );
  assert.match(helper, /fn public_worker_start_has_idle_audio_owner\(\) -> bool/);
  assert.match(helper, /latest_runtime_session_state\(\)/);
  assert.match(helper, /state\.blocker == "runtime_session:no_active_session"/);
  assert.match(publicStart, /let _update_admission = match admit_app_runtime_operation\(\)/);
  assert.match(publicStart, /if !public_worker_start_has_idle_audio_owner\(\)/);
  assert.match(publicStart, /start_helper_bridge_internal\(true, None\)/);
  assert.match(internal, /if clear_outbound_pipeline && !public_worker_start_has_idle_audio_owner\(\)/);
  assert.match(internal, /if !worker_restart_generation_allowed\(recovery_generation\)/);
  assert.match(internal, /helper_restart_denied_stale_meeting_generation/);
  assert.match(internal, /helper_restart_denied_after_cleanup_generation_revoke/);

  const recheck = internal.indexOf("helper_restart_denied_after_cleanup_generation_revoke");
  const markerReset = internal.indexOf("clear_any_meeting_outbound_pipeline();");
  const ready = internal.indexOf("initialize_native_helper_lifecycle(&mut runtime)");
  assert.ok(recheck > 0 && markerReset > recheck && ready > markerReset,
    "a revoked Meeting generation cannot clear live admission or initialize a replacement native lifecycle");
  assert.doesNotMatch(internal, /command\.spawn\(|Command::new/);
  assert.match(helper, /fn direct_helper_start_cannot_restart_while_mic_test_owns_audio\(\)/);
  assert.match(helper, /fn update_installer_reservation_blocks_direct_helper_start\(\)/);
  assert.match(helper, /fn live_recovery_requires_current_generation_even_inside_helper_lock\(\)/);
});

test("Meeting Stop helper cancellation is bounded and only its matching retry may reap retained resources", () => {
  const cancel = helper.slice(
    helper.indexOf("pub fn cancel_helper_bridge_meeting_session("),
    helper.indexOf("pub async fn helper_bridge_worker_status("),
  );
  assert.match(cancel, /if session_id\.is_empty\(\) \{/);
  assert.match(cancel, /clear_meeting_outbound_pipeline_for_session\(session_id\)/);
  assert.match(cancel, /match runtime\(\)\.try_lock\(\)/);
  assert.match(cancel, /Err\(TryLockError::WouldBlock\)/);
  assert.match(cancel, /helper_cancel_deferred_owned_mutex/);
  assert.match(cancel, /Err\(TryLockError::Poisoned\(_\)\)/);
  assert.doesNotMatch(cancel, /runtime\(\)\.lock\(\)/);
  assert.doesNotMatch(cancel, /clear_any_meeting_outbound_pipeline/);

  const scopedRelease = cancel.indexOf("runtime.pending_meeting_cleanup_session_id.as_deref() != Some(session_id)");
  const retryCleanup = cancel.indexOf("if !stop_child(&mut runtime)");
  const activeMatch = cancel.indexOf("runtime.active_meeting_session_id.as_deref() == Some(session_id)");
  assert.ok(scopedRelease > 0 && scopedRelease < retryCleanup && retryCleanup < activeMatch,
    "Retry Stop may not reap an unrelated helper before exact session attribution");
  assert.match(cancel, /helper_cancel_rejected_unattributed_or_other_session_cleanup/);
  assert.match(cancel, /helper_bridge:cleanup_completed/);
  assert.match(cancel, /helper_bridge:meeting_session_hard_cancelled/);

  const cleanup = helperRuntime.slice(
    helperRuntime.indexOf("pub fn stop_child("),
    helperRuntime.indexOf("mod readiness_contract_tests"),
  );
  assert.match(helperRuntime, /pub pending_meeting_cleanup_session_id: Option<String>/);
  assert.match(cleanup, /runtime\.pending_meeting_cleanup_session_id = runtime\.active_meeting_session_id\.clone\(\)/);
  assert.doesNotMatch(cleanup, /runtime\.pending_meeting_cleanup_session_id = None;/);
  assert.match(helper, /owner\.pending_meeting_cleanup_session_id = None;/);
  assert.match(meetingLifecycle, /let helper_cancel = cancel_helper_bridge_meeting_session\(&session_id\)/);
  assert.match(meetingLifecycle, /helper_cancel\.ok/);
  assert.match(meetingLifecycle, /mark_runtime_session_cleanup_incomplete/);
  for (const fixture of [
    "meeting_stop_defers_if_canonical_helper_mutex_is_busy_without_clearing_owner",
    "retry_stop_releases_only_exact_pending_meeting",
    "unattributed_incomplete_helper_cleanup_cannot_be_claimed_by_meeting_stop",
    "helper_hard_cancel_is_session_scoped_and_cleans_matching_metadata",
  ]) {
    assert.ok(helperCancellationTests.includes("fn " + fixture)
      || helperRuntime.includes("fn " + fixture), fixture + " must remain covered");
  }
});

test("no-snapshot Meeting orphan must be reconciled before native Stop and Close can succeed", () => {
  assert.match(helper, /pub\(crate\) fn meeting_helper_orphan_cleanup_pending\(\) -> bool/);
  assert.match(helper, /pub\(crate\) fn finish_orphaned_meeting_helper_without_session\(\) -> Result<\(\), &'static str>/);
  assert.match(helper, /helper_orphan:owner_busy/);
  assert.match(helper, /helper_orphan:cleanup_incomplete/);
  assert.match(helper, /let meeting_owned = owner\.has_meeting_resources\(\)/);
  assert.match(helper, /if !meeting_owned \{/);
  assert.match(helper, /helper_bridge:orphan_meeting_cleanup_verified/);

  const helperShutdown = helper.slice(
    helper.indexOf("pub(crate) fn shutdown_helper_bridge_for_app_exit()"),
    helper.indexOf("pub fn cancel_helper_bridge_meeting_session("),
  );
  assert.match(helperShutdown, /if runtime\.has_meeting_resources\(\)/);
  const ownership = helperRuntime.slice(helperRuntime.indexOf("pub(super) fn has_meeting_resources("), helperRuntime.indexOf("pub(super) fn release_idle_native_inference("));
  assert.match(ownership, /self\.pending_meeting_cleanup_session_id\.is_some\(\)/);
  assert.match(ownership, /self\.active_meeting_session_id\.is_some\(\)/);
  assert.match(ownership, /self\.native_meeting_session_id\(\)\.is_some\(\)/);

  const stop = meetingLifecycle.slice(
    meetingLifecycle.indexOf("pub(super) fn stop_meeting_translation_impl()"),
    meetingLifecycle.indexOf("pub(super) fn meeting_cleanup_complete("),
  );
  const orphanCleanup = stop.indexOf("finish_orphaned_meeting_helper_without_session()");
  const orphanFailed = stop.indexOf("if orphan_helper_cleanup.is_err()");
  const alreadyStopped = stop.indexOf('state: "already_stopped".to_string()');
  assert.ok(orphanCleanup >= 0 && orphanCleanup < orphanFailed && orphanFailed < alreadyStopped);
  assert.match(stop, /STOP_CLEANUP_PENDING\.store\(true, Ordering::Release\)/);
  assert.match(meetingLifecycle, /meeting_helper_orphan_cleanup_pending\(\)/);
  assert.match(meetingLifecycle, /inactive_writer_may_need_stop\(\)/);
  assert.match(meetingLifecycle, /inactive_meeting_sound_capture_may_need_stop\(\)/);
  assert.match(meetingSound, /pub fn inactive_meeting_sound_capture_may_need_stop\(\) -> bool/);
  assert.match(meetingSound, /store\.try_lock\(\)\.map\(\|guard\| guard\.is_some\(\)\)\.unwrap_or\(true\)/);
  assert.match(meetingSound, /pub fn finish_orphaned_meeting_sound_capture_without_session\(\) -> MeetingSoundCaptureStopReport/);
  assert.match(meetingSound, /runtime\.join_failed = true;/);
  assert.match(meetingSound, /runtime\.capture_thread\.take\(\)\.is_some_and\(\|thread\| thread\.join\(\)\.is_err\(\)\)/);
  assert.match(meetingSound, /if !producer_cleared \{\s*runtime\.cleanup_pending = true/);
  assert.match(meetingSound, /fn failed_capture_join_retains_old_session_and_rejects_unverified_orphan_stop\(\)/);
  assert.match(meetingSound, /let capture_thread = match thread::Builder::new\(\)/);
  assert.match(meetingSound, /meeting_sound:thread_spawn_failed/);
  assert.doesNotMatch(meetingSound, /let capture_thread = thread::spawn\(move \|\|/);
  assert.match(meetingSound, /stop_meeting_sound_capture_runtime_for_session\(session_id\)/);
  assert.match(stop, /if current\.snapshot\.is_none\(\)\s*&& \(current\.has_active_session\s*\|\| current\.blocker != "runtime_session:no_active_session"\)/);
  assert.match(stop, /let incoming_capture_stop = finish_orphaned_meeting_sound_capture_without_session\(\)/);
  assert.ok(
    stop.indexOf('current.blocker != "runtime_session:no_active_session"')
      < stop.indexOf("let orphan_producers = finalized_orphan_producer_owners()"),
    "no-snapshot cleanup must be denied before touching any orphan owner when runtime authority is unavailable",
  );

  assert.match(resources, /let orphan_cleanup = !meeting\.has_session && meeting\.lifecycle == "cleanup_incomplete"/);
  assert.match(applicationLifecycle, /if meeting\.lifecycle == "cleanup_incomplete" \{/);
  assert.match(closePolicy, /snapshot\.lifecycle === "cleanup_incomplete"/);
  assert.match(closePolicy, /snapshot\.lifecycle === "checking"/);
  assert.match(closeController, /verdict\.orphanCleanup/);
  assert.match(shutdown, /meeting_stop_cleanup_pending\(\)/);
  assert.match(shutdown, /shutdown_helper\(\) && mark_clean\(\)/);
  assert.match(helperRuntime, /pub pending_meeting_cleanup_session_id: Option<String>/);
  assert.match(helper, /helper_start_denied_orphan_meeting_cleanup/);
  const workerStart = helper.slice(
    helper.indexOf("fn start_helper_bridge_internal("),
    helper.indexOf("pub fn start_helper_bridge()"),
  );
  const lateGenerationCheck = workerStart.lastIndexOf("if !worker_restart_generation_allowed(recovery_generation)");
  const workerReady = workerStart.indexOf("initialize_native_helper_lifecycle(&mut runtime)");
  assert.ok(lateGenerationCheck >= 0 && workerReady > lateGenerationCheck,
    "a revoked Live generation cannot initialize a replacement native lifecycle");
  assert.match(workerStart, /runtime\.has_meeting_resources\(\)/);
  assert.doesNotMatch(workerStart, /runtime\.pending_meeting_cleanup_session_id = None;/);
  const orphan = helper.slice(helper.indexOf("pub(crate) fn finish_orphaned_meeting_helper_without_session("), helper.indexOf("pub(crate) fn shutdown_helper_bridge_for_app_exit("));
  assert.ok(orphan.indexOf("if !stop_child(&mut owner)") < orphan.indexOf("owner.release_closed_native_meeting_owner()"));
  assert.ok(orphan.indexOf("helper_orphan:runtime_owner_changed_after_cleanup") < orphan.indexOf("owner.pending_meeting_cleanup_session_id = None;"));

  for (const fixture of [
    "orphaned_native_helper_blocks_close_until_exact_orphan_cleanup",
    "no_snapshot_meeting_stop_does_not_terminate_standalone_worker",
    "no_snapshot_orphan_cleanup_never_waits_for_busy_helper_lock",
    "orphan_helper_cleanup_does_not_take_over_active_mic_test",
    "public_worker_restart_cannot_erase_orphaned_meeting_attribution",
  ]) {
    assert.ok(helperCancellationTests.includes("fn " + fixture), fixture);
  }
});

test("orphan Meeting consumers and playback keep exact native ownership through Retry Stop and Close", () => {
  assert.match(meetingLifecycle, /pub\(super\) fn verified_idle_for_orphan_cleanup\(\) -> bool/);
  assert.match(meetingLifecycle, /inactive_meeting_consumers_may_need_stop\(\)/);
  assert.match(meetingLifecycle, /inactive_meeting_playback_may_need_stop\(\)/);

  for (const [source, readName, finishName] of [
    [meetingConsumers, "inactive_meeting_consumers_may_need_stop", "finish_orphaned_meeting_consumers_without_session"],
    [meetingPlayback, "inactive_meeting_playback_may_need_stop", "finish_orphaned_meeting_playback_without_session"],
  ] as const) {
    assert.ok(source.includes("pub(super) fn " + readName + "() -> bool"));
    assert.ok(source.includes("pub(super) fn " + finishName + "() -> Result<(), String>"));
    assert.match(source, /join_failed: bool/);
    assert.match(source, /active\.join_failed = true;/);
    assert.match(source, /owner\.is_some\(\)\)\.unwrap_or\(true\)/);
    assert.match(source, /super::lifecycle::verified_idle_for_orphan_cleanup\(\)/);
  }
  assert.match(meetingConsumers, /outbound\.map\(stop_meeting_outbound_consumer\)/);
  assert.match(meetingConsumers, /incoming\.as_deref\(\)\.map\(stop_meeting_incoming_consumer\)/);
  assert.match(meetingConsumers, /outbound_consumer_store\(\)\.try_lock\(\)/);
  assert.match(meetingConsumers, /if !producer_cleared \{/);
  assert.match(meetingConsumers, /if !producer_cleared \|\| deferred_cleanup\.is_err\(\)/);
  assert.match(meetingConsumers, /active\.thread\.take\(\)\.is_some_and\(\|handle\| handle\.join\(\)\.is_err\(\)\)/);
  assert.match(meetingConsumers, /incoming_consumer_store\(\)\.try_lock\(\)/);
  assert.match(meetingPlayback, /playback_runtime_store\(\)\.try_lock\(\)/);
  assert.match(meetingPlayback, /stop_meeting_playback_runtime\(generation\)/);

  const idleStop = meetingLifecycle.slice(
    meetingLifecycle.indexOf("let Some(snapshot) = current.snapshot.as_ref() else {"),
    meetingLifecycle.indexOf("let generation = snapshot.generation;"),
  );
  const consumers = idleStop.indexOf("let orphan_consumers_cleanup = finish_orphaned_meeting_consumers_without_session()");
  const playback = idleStop.indexOf("let orphan_playback_cleanup = finish_orphaned_meeting_playback_without_session()");
  const deferred = idleStop.indexOf("let deferred_cleanup = if orphan_consumers_cleanup.is_ok()");
  const completed = idleStop.indexOf('state: "already_stopped".to_string()');
  assert.ok(consumers >= 0 && playback > consumers && deferred > playback && completed > deferred);
  assert.match(idleStop, /let deferred_cleanup = if orphan_consumers_cleanup\.is_ok\(\)/);
  assert.match(idleStop, /&& producer_cleanup\.is_ok\(\)/);
  assert.match(idleStop, /let temporary_wav_cleanup: Result<\(usize, usize\), String>/);
  assert.match(idleStop, /\|\| orphan_consumers_cleanup\.is_err\(\)/);
  assert.match(idleStop, /\|\| orphan_playback_cleanup\.is_err\(\)/);
  assert.match(idleStop, /STOP_CLEANUP_PENDING\.store\(true, Ordering::Release\)/);
  assert.match(meetingLifecycle, /let outbound_cleanup = stop_meeting_outbound_consumer\(generation\)/);
  assert.match(meetingLifecycle, /let playback_cleanup = stop_meeting_playback_runtime\(generation\)/);
  assert.match(meetingLifecycle, /let incoming_cleanup = stop_meeting_incoming_consumer\(&session_id\)/);
  assert.match(shutdown, /meeting_stop_cleanup_pending\(\)/);
  assert.match(shutdown, /shutdown_helper\(\) && mark_clean\(\)/);
  assert.match(closePolicy, /snapshot\.lifecycle === "cleanup_incomplete"/);

  for (const name of [
    "failed_outbound_join_cannot_be_forgotten_by_retry_stop",
    "already_joined_outbound_consumer_can_retry_scoped_producer_cleanup",
    "no_snapshot_stop_reaps_only_the_old_outbound_consumer_generation",
    "live_mic_test_prevents_orphan_consumer_cleanup",
    "panicked_playback_join_remains_owned_across_retry_stop",
    "no_snapshot_stop_reaps_only_the_old_playback_generation",
  ]) {
    assert.ok(meetingConsumers.includes("fn " + name + "()")
      || meetingPlayback.includes("fn " + name + "()"), name);
  }
});

test("Silero CPU, finalized session identity, and temporary WAV release remain owned through Retry Stop", () => {
  assert.match(sileroCpu, /join_failed: bool/);
  assert.match(sileroCpu, /if self\.join_failed \{\s*return false/);
  assert.match(sileroCpu, /self\.join_failed \|= !joined/);
  assert.match(sileroCpu, /fn panicked_silero_cpu_join_remains_unverified_across_retry_stop\(\)/);
  assert.match(sileroProducer, /pub fn finalized_orphan_producer_owners\(\) -> Result<FinalizedOrphanProducerOwners, String>/);
  assert.match(sileroProducer, /pub fn inactive_finalized_meeting_producers_may_need_stop\(\) -> bool/);
  assert.match(sileroProducer, /sync\.ingress\.try_read\(\)/);
  assert.match(sileroProducer, /sync\.state\.try_lock\(\)/);
  assert.match(sileroProducer, /silero:producer_cpu_owner_mismatch/);
  assert.match(sileroProducer, /silero:orphan_session_owner_mismatch/);
  assert.match(sileroProducer, /pub fn clear_finalized_meeting_sequence_for_session\(session_id: &str\) -> bool/);

  const stop = meetingLifecycle.slice(
    meetingLifecycle.indexOf("pub(super) fn stop_meeting_translation_impl()"),
    meetingLifecycle.indexOf("pub(super) fn meeting_cleanup_complete("),
  );
  const producerIdentity = stop.indexOf("let orphan_producers = finalized_orphan_producer_owners()");
  const consumers = stop.indexOf("let orphan_consumers_cleanup = finish_orphaned_meeting_consumers_without_session()");
  const producerCleanup = stop.indexOf("let producer_cleanup: Result<(), String>");
  const deferred = stop.indexOf("let deferred_cleanup = if orphan_consumers_cleanup.is_ok()");
  const wav = stop.indexOf("let temporary_wav_cleanup: Result<(usize, usize), String>");
  const sequence = stop.indexOf("let sequence_cleanup_ok = temporary_wav_cleanup.is_ok()");
  const completed = stop.indexOf('state: "already_stopped".to_string()');
  assert.ok(producerIdentity >= 0 && producerIdentity < consumers && consumers < producerCleanup
    && producerCleanup < deferred && deferred < wav && wav < sequence && sequence < completed,
    "Stop must retain original session identity until producer/CPU/WAV release is verified");
  assert.match(stop, /clear_finalized_outbound_utterance_producer_for_generation/);
  assert.match(stop, /clear_finalized_incoming_utterance_producer_for_session/);
  assert.match(stop, /cleanup_finalized_meeting_session_wavs\(session_id\)/);
  assert.match(stop, /cleanup_meeting_tts_for_idle_session\(session_id\)/);
  assert.match(stop, /\|\| producer_cleanup\.is_err\(\)/);
  assert.match(stop, /\|\| temporary_wav_cleanup\.is_err\(\)/);
  assert.match(stop, /\|\| !sequence_cleanup_ok/);
  assert.match(meetingLifecycle, /inactive_finalized_meeting_producers_may_need_stop\(\)/);
  assert.doesNotMatch(meetingLifecycle, /clear_finalized_meeting_sequence\(\);/);
  assert.match(meetingLifecycle, /let sequence_cleanup_ok = released_resources\s*&& clear_finalized_meeting_sequence_for_session\(&session_id\)/);
  assert.match(meetingLifecycle, /let cleanup_ok = released_resources\s*&& clear_finalized_meeting_sequence_for_session\(session_id\)/);

  assert.match(finalizedWav, /fn finalized_wav_belongs_to_session\(/);
  assert.match(finalizedWav, /session_component != session_id/);
  assert.match(finalizedWav, /strip_suffix\("\.wav\.tmp"\)/);
  assert.match(finalizedWav, /another session with a common prefix must survive/);
  assert.match(ttsPipeline, /pub\(super\) fn cleanup_meeting_tts_for_idle_session\(session_id: &str\)/);
  assert.match(ttsPipeline, /fn session_tts_filename_matches\(/);
  assert.match(ttsPipeline, /fn idle_session_tts_cleanup_handles_all_generations_but_no_other_session\(\)/);
  assert.match(shutdown, /meeting_stop_cleanup_pending\(\)/);
  assert.match(shutdown, /shutdown_helper\(\) && mark_clean\(\)/);
});


test("no-snapshot Meeting Stop cannot skip original output or physical microphone owners", () => {
  const original = readFileSync(new URL("../../src-tauri/src/engine/audio/meeting_output_runtime/original.rs", import.meta.url), "utf8");
  const capture = readFileSync(new URL("../../src-tauri/src/engine/audio/live_capture.rs", import.meta.url), "utf8");
  assert.match(meetingLifecycle, /inactive_original_output_may_need_stop\(\)/);
  assert.match(meetingLifecycle, /inactive_meeting_microphone_may_need_stop\(\)/);
  assert.match(meetingLifecycle, /let original_cleanup = finish_orphaned_original_output_without_session\(\)/);
  assert.match(meetingLifecycle, /let microphone_cleanup = finish_orphaned_meeting_microphone_without_session\(\)/);
  assert.match(meetingLifecycle, /&& original_cleanup\.is_ok\(\)\s*&& microphone_cleanup\.is_ok\(\)/);
  assert.match(meetingLifecycle, /\|\| original_cleanup\.is_err\(\)\s*\|\| microphone_cleanup\.is_err\(\)/);
  assert.match(original, /if !idle\(\)[\s\S]*?output\(\)\.try_lock\(\)[\s\S]*?if !idle\(\)[\s\S]*?stop_owned_original_output\(&mut guard, generation\)/);
  assert.match(capture, /owner\.owner_id == APPLICATION_MEETING_OWNER_ID[\s\S]*?stop_live_capture_owned\(&mut guard\)[\s\S]*?live_capture:orphan_non_meeting_owner/);
  assert.match(original, /fn original_output_orphan_is_scoped_and_never_reports_failed_join_clean/);
  assert.match(capture, /fn meeting_microphone_orphan_cleanup_keeps_non_meeting_and_failed_owners/);
});

test("startup recovery reuses owned file grammar and rejects unverified directories", () => {
  assert.match(recovery, /finalized_wav_belongs_to_session\(name, session\)/);
  assert.match(recovery, /session_tts_filename_matches\(name, session, None\)/);
  assert.match(recovery, /owned_directory\(base, directory\)/);
  assert.match(recovery, /!metadata\.is_file\(\) \|\| linked\(&metadata\)/);
  assert.match(recovery, /marker_filename_pid/);
  assert.match(recovery, /read_marker\(&path\)\.filter\(\|marker\| marker\.process_id == pid\)/);
  assert.match(recovery, /fs::File::create_new\(&temp\)/);
});

test("failed or deferred recovery retains startup marker evidence", () => {
  assert.match(recovery, /fn recovery_pending\(report: &StartupRecoveryReport\)/);
  assert.match(recovery, /if recovery_pending\(&report\) \{ return true; \}/);
  assert.match(recovery, /if stale_found && report\.cleanup_ok && report\.cleanup_attempted/);
  assert.match(recovery, /inspection must retain recovery evidence/);
});
