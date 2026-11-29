import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

// Source contracts only. Execution, CUDA and receiver latency require the
// exact-revision Windows meeting baseline, not these assertions.
const source = (relative: string) =>
  readFileSync(new URL(`../../${relative}`, import.meta.url), "utf8");

const scheduler = source("src-tauri/src/commands/helper_bridge_runtime/scheduler.rs");
const transport = source("src-tauri/src/commands/helper_bridge/transport.rs");
const outbound = source("src-tauri/src/commands/meeting_session/outbound_pipeline.rs");
const timing = source("src-tauri/src/commands/meeting_session/session_state.rs");
const output = source("src-tauri/src/engine/audio/meeting_output_runtime.rs");
const playback = source("src-tauri/src/commands/meeting_session/playback_runtime.rs");
const diagnostics = source("src-tauri/src/commands/diagnostic_support.rs");
const vad = source("src-tauri/src/engine/audio/vad.rs");
const nativeVoice = source("src-tauri/src/commands/helper_bridge/transport/native.rs");

test("only one inference job is admitted; wait timing is measured by Rust scheduler", () => {
  assert.match(scheduler, /active: bool/);
  assert.match(scheduler, /if state\.active \{/);
  assert.match(scheduler, /pub fn scheduler_wait_ms\(&self\) -> u64/);
  assert.match(scheduler, /scheduler_wait_ms: wait_started\.elapsed\(\)/);
  assert.match(transport, /json!\(scheduler_wait_ms\)/);
  for (const key of ["asr_scheduler_wait_ms", "translation_scheduler_wait_ms", "tts_scheduler_wait_ms"]) {
    assert.match(outbound, new RegExp(key));
  }
});

test("audio-boundary latency estimates are labeled, numeric, and do not change VAD thresholds", () => {
  assert.match(timing, /estimated_end_to_first_audio_ms/);
  assert.match(timing, /estimated_onset_to_first_audio_ms/);
  assert.match(timing, /saturating_add\(timing\.metrics\.captured_speech_span_ms\)/);
  assert.match(vad, /minimum_speech_duration_ms: 140/);
});

test("CPAL build timing is isolated from worker processing; no persistent stream behavior was introduced", () => {
  assert.match(output, /let stream_build_started_at = Instant::now\(\)/);
  assert.match(output, /stream_build_ms: Some\(stream_build_ms\)/);
  assert.match(output, /fn stream_start_to_first_audio_ms\(/);
  assert.match(playback, /timing\.metrics\.output_stream_build_ms = route\.stream_build_ms/);
  assert.match(output, /drop\(stream\)/);
  assert.match(nativeVoice, /InferenceOutput::Voice\(/);
});

test("owned mono output uses existing capacity for bounded multichannel expansion", () => {
  const format = source("src-tauri/src/engine/audio/meeting_output_runtime/audio_format.rs");
  const owned = format.slice(format.indexOf("pub(super) fn prepare_owned_output_samples("), format.indexOf("pub(super) fn delivery_deadline_ms("));
  assert.match(output, /prepare_owned_output_samples\(source, config\.sample_rate, config\.channels\)/);
  assert.match(owned, /source\.channels == 1 && target_channels >= 2[\s\S]*?target_rate_hz >= source\.sample_rate_hz/);
  assert.match(owned, /prepared_output_shape\([\s\S]*?output_samples <= source\.samples\.capacity\(\)[\s\S]*?source\.samples\.capacity\(\) <= output_samples\.saturating_mul\(2\)[\s\S]*?source\.samples\.resize[\s\S]*?\(0\.\.target_frames\)\.rev\(\)/);
  assert.match(format, /fn short_output_does_not_retain_large_native_reservation/);
  assert.match(owned, /prepare_output_samples\(&source, target_rate_hz, target_channels\)/);
  assert.doesNotMatch(owned, /unsafe\s*\{|\.clone\(|try_reserve/);
  assert.match(format, /fn prepared_output_shape[\s\S]*?output_samples > MAX_PREPARED_OUTPUT_SAMPLES/);
});

test("support bundle contains only numeric derived timing, no audio or transcript", () => {
  for (const field of ["estimated_speech_onset_to_first_audio", "asr_scheduler_wait",
    "translation_scheduler_wait", "tts_scheduler_wait", "output_stream_build"]) {
    assert.match(diagnostics, new RegExp(`"${field}": timing\\.`), field);
  }
  assert.doesNotMatch(diagnostics, /"source_text"\s*:|"translated_text"\s*:|"session_id"\s*:/);
  assert.doesNotMatch(diagnostics, /"finalized_unix_ms"\s*:|"first_playback_unix_ms"\s*:/);
});

test("Meeting worker attempt attribution keeps recovery distinct and old archives readable", () => {
  const meeting = source("src-tauri/src/commands/meeting_session.rs");
  const dto = source("src/app/bridge/runtimeApi.ts");
  const ui = source("src/components/settings/MeetingPerformanceDiagnostics.svelte");
  assert.match(transport, /"worker_attempt_timing"\.to_string\(\)/);
  assert.match(transport, /"scheduler_wait_total_ms": wait/);
  assert.doesNotMatch(transport, /struct WorkerAttemptObservation|checked_add\(self\.retry_scheduler_wait_ms/);
  assert.match(meeting, /pub struct MeetingWorkerAttemptTiming/);
  assert.match(meeting, /#\[serde\(default\)\]\s+pub asr_worker_attempt_timing/);
  assert.match(meeting, /get\("scheduler_wait_total_ms"\)/);
  const observation = meeting.slice(meeting.indexOf("fn worker_attempt_observation("), meeting.indexOf("fn generation_in_phase("));
  assert.equal([...observation.matchAll(/get\("worker_attempt_timing"\)/g)].length, 1);
  assert.match(observation, /Some\(attempt\) => attempt\.scheduler_wait_total_ms/);
  assert.match(outbound, /\(timing\.metrics\.asr_scheduler_wait_ms, timing\.metrics\.asr_worker_attempt_timing\)\s*=\s*super::worker_attempt_observation\(&asr\)/);
  assert.match(outbound, /\(timing\.metrics\.translation_scheduler_wait_ms, timing\.metrics\.translation_worker_attempt_timing\)\s*=\s*super::worker_attempt_observation\(&translation\)/);
  assert.match(outbound, /\(timing\.metrics\.tts_scheduler_wait_ms, timing\.metrics\.tts_worker_attempt_timing\)\s*=\s*super::worker_attempt_observation\(&tts\)/);
  assert.match(dto, /export type MeetingWorkerAttemptTiming/);
  for (const field of ["asr_worker_attempt", "translation_worker_attempt", "tts_worker_attempt"]) {
    assert.match(diagnostics, new RegExp(`"${field}": timing\\.`));
  }
  assert.match(ui, /stageMs - admissionWaitMs - recovery/);
  assert.match(ui, /inclusive initial\/retry totals are not ranked twice/);
});

test("Meeting native-only transport never clones or replays a request", () => {
  const send = transport.slice(transport.indexOf("fn send_worker_task_with_input("),
    transport.indexOf("#[cfg(test)]\nmod scheduler_failure_receipt_tests"));
  assert.equal([...send.matchAll(/send_worker_task_inner\(/g)].length, 1);
  assert.doesNotMatch(send, /payload\.clone\(|retry_payload|recover_live_meeting_helper_transport/);
  assert.match(transport, /"recovery_ms": null/);
  assert.match(transport, /"retry_attempt_ms": null/);
  assert.match(send, /add_worker_attempt_observation\(&mut response, initial_attempt_ms\)/);
  assert.match(send, /clear_meeting_outbound_pipeline\(generation\)/);
});

test("finalized Meeting PCM enters the existing scheduler and only native inference", () => {
  const consumers = source("src-tauri/src/commands/meeting_session/consumer_runtime.rs");
  const queue = source("src-tauri/src/commands/meeting_session/incoming_deferred.rs");
  const incoming = source("src-tauri/src/commands/meeting_session/incoming_pipeline.rs");
  assert.doesNotMatch(consumers, /write_finalized_.*_wav/);
  assert.match(queue, /utterance: FinalizedMeetingUtterance/);
  assert.doesNotMatch(queue, /audio_path: String|retain_failed_wav_cleanup/);
  assert.match(incoming, /let \(asr, deferred_utterance\) = send_helper_worker_pcm_task\(/);
  assert.match(outbound, /let \(asr, _\) = send_helper_worker_pcm_task\(/);
  assert.match(transport, /utterance\.into_inner\(\)\.and_then\(\|owned\| retain_deferred_pcm\(&response, owned\)\)/);
  assert.match(incoming, /let Some\(utterance\) = deferred_utterance else/);
  assert.doesNotMatch(incoming, /utterance\.clone\(|drop\(utterance\.frame\)/);
  assert.doesNotMatch(outbound, /utterance\.clone\(|drop\(utterance\.frame\)/);
  const inner = transport.indexOf("fn send_worker_task_inner(");
  const permit = transport.indexOf("acquire_scoped_helper_task_permit(priority, wait_generation, admission_deadline, source_epoch)", inner);
  const defer = transport.indexOf("return incoming_deferred_response", permit);
  const nativeDispatch = transport.indexOf("return native::dispatch(", defer);
  const metadata = transport.indexOf("return native::control(", nativeDispatch);
  assert.ok(inner >= 0 && permit > inner && defer > permit && nativeDispatch > defer && metadata > nativeDispatch);
  assert.doesNotMatch(transport, /TemporaryAsrWav|write_finalized_.*_wav/);
  assert.match(transport.slice(nativeDispatch, metadata), /"native_inference:platform_unsupported"/);
  assert.doesNotMatch(transport, /begin_worker_stdin_write|begin_worker_stdout_read/);
  assert.doesNotMatch(transport, /dispatch_if_owned|retain_payload_for_live_retry|recover_live_meeting_helper_transport/);
  const native = source("src-tauri/src/commands/helper_bridge/transport/native.rs");
  assert.match(native, /permit: &HelperTaskPermit/);
  assert.doesNotMatch(native, /acquire_helper_task_permit\(|\.samples\.clone\(|write_finalized_.*_wav/);
  assert.match(native, /pcm\.utterance\.borrow_mut\(\)\.take\(\)/);
  assert.match(native, /condition_asr_pcm\(&mut samples, pcm\.noise_suppression_enabled\)/);
  assert.match(native, /drop\(host\);[\s\S]*?let result = if source_epoch\.is_some\(\) \{[\s\S]*?pending\.wait_output_with_cancel\(&source_revoked\)[\s\S]*?pending\.wait_output_with_cancel\(&incoming_revoked\)[\s\S]*?else \{\s*pending\.wait_output\(\)/);
  assert.match(native, /host\.generation_token != bridge_generation/);
  assert.match(outbound, /asr_wall_ms\.saturating_sub\(timing\.metrics\.audio_prepare_ms\)/);
});

test("deferred incoming uses producer notification and age deadline, not retry polling", () => {
  const consumer = source("src-tauri/src/commands/meeting_session/consumer_runtime.rs");
  const producer = source("src-tauri/src/engine/audio/finalized_utterance.rs");
  const policy = source("src-tauri/src/commands/helper_bridge/request_policy.rs");
  const deferred = source("src-tauri/src/commands/meeting_session/incoming_deferred.rs");
  assert.match(consumer, /wait_for_incoming_work\(/);
  assert.doesNotMatch(consumer, /DEFERRED_INCOMING_RETRY_WAIT/);
  assert.match(policy, /compare_exchange\([\s\S]*?wake_incoming_consumer\(\)/);
  assert.match(producer, /fn wake_incoming_consumer\([\s\S]*?sync\.state\.lock\(\)[\s\S]*?sync\.ready\.notify_all\(\)/);
  assert.match(deferred, /MAX_DEFERRED_INCOMING_AGE: Duration = Duration::from_secs\(20\)/);
  assert.match(deferred, /front\.expires_at\.saturating_duration_since\(now\)/);
  assert.match(deferred, /now >= front\.expires_at/);
  assert.match(consumer, /deferred_incoming_wait_budget\(Instant::now\(\)\)/);
  assert.match(deferred, /if outbound_idle \{ guard\.pop_front\(\) \} else \{ None \}/);
});

test("scoped incoming waiters yield before a permit when outbound claims the pipeline", () => {
  const scheduler = source("src-tauri/src/commands/helper_bridge_runtime/scheduler.rs");
  const policy = source("src-tauri/src/commands/helper_bridge/request_policy.rs");
  assert.match(scheduler, /let incoming_must_yield = \|\| priority == HelperTaskPriority::MeetingIncoming[\s\S]*?generation\.is_some\(\)[\s\S]*?meeting_outbound_pipeline_active\(\)/);
  assert.match(scheduler, /if incoming_must_yield\(\) \{\s*if registered \{\s*scheduler_waiting_decrement\(&mut state, priority\);\s*wake\.notify_all\(\);\s*\}\s*return Err\(SCHEDULER_INCOMING_DEFERRED\.to_string\(\)\)/);
  assert.match(policy, /previous\.is_ok_and\(\|current\| current != generation\)[\s\S]*?wake_revoked_scheduler_waiters\(\)/);
  assert.match(transport, /Err\(error\) if error == SCHEDULER_INCOMING_DEFERRED => \{\s*return incoming_deferred_response/);
  assert.match(scheduler, /fn incoming_waiter_yields_on_outbound_claim_before_active_permit_releases\(/);
});

test("optional native stages yield at their last safe input ownership boundary", () => {
  const native = source("src-tauri/src/commands/helper_bridge/transport/native.rs");
  const dispatch = native.slice(native.indexOf("pub(super) fn dispatch("), native.indexOf("#[cfg(test)]", native.indexOf("pub(super) fn dispatch(")));
  const typedPcm = dispatch.indexOf("} else if let Some(pcm) = pcm {");
  const claim = dispatch.indexOf("if priority == HelperTaskPriority::MeetingIncoming && meeting_outbound_pipeline_active()", typedPcm);
  const take = dispatch.indexOf("pcm.utterance.borrow_mut().take()", claim);
  const conditioned = dispatch.indexOf("condition_asr_pcm(&mut samples", take);
  const mtYield = dispatch.indexOf("if translation.is_some() && priority == HelperTaskPriority::MeetingIncoming", conditioned);
  const begin = dispatch.indexOf("let pending_result = {", mtYield);
  assert.ok(typedPcm >= 0 && claim > typedPcm && take > claim && conditioned > take && mtYield > conditioned && begin > mtYield);
  assert.match(dispatch.slice(claim, take), /return incoming_deferred_response\(task, request_id\)/);
  assert.match(dispatch.slice(mtYield, begin), /meeting_outbound_pipeline_active\(\)[\s\S]*?return incoming_deferred_response\(task, request_id\)/);
  assert.equal((dispatch.slice(take, begin).match(/return incoming_deferred_response\(/g) ?? []).length, 1,
    "after PCM transfer only borrowed MT may yield; conditioned PCM must not be replayed");
  assert.doesNotMatch(dispatch.slice(begin), /return incoming_deferred_response\(/);
});

test("playback capacity waits for receiver and cancellation notifications", () => {
  assert.match(playback, /mpsc::sync_channel::<PreparedPlaybackJob>\(PLAYBACK_QUEUE_CAPACITY\)/);
  assert.doesNotMatch(playback, /ENQUEUE_RETRY_DELAY/);
  assert.match(playback, /while let Ok\(mut job\) = receiver\.recv\(\) \{\s*wake_playback_waiters\(\)/);
  assert.match(playback, /wake\.1\.wait_timeout\(guard, remaining\)/);
  assert.match(playback, /runtime_generation_matches_epoch\(generation\)/);
  const state = source("src-tauri/src/engine/runtime_state.rs");
  assert.match(state, /crate::commands::meeting_session::wake_playback_waiters\(\)/);
});

test("prepared playback shares one absolute admission age until delivery begins", () => {
  assert.match(playback, /fn prepared_playback_deadline\(prepared_at: Instant\) -> Instant \{[\s\S]*?prepared_at\.checked_add\(Duration::from_millis\(MAX_DELIVERY_DEADLINE_MS\)\)/);
  const enqueue = playback.slice(playback.indexOf("fn enqueue_with_deadline"), playback.indexOf("pub(super) fn stop_meeting_playback_runtime"));
  assert.match(enqueue, /if Instant::now\(\) >= deadline[\s\S]*?sender\.try_send\(value\)/);
  assert.match(enqueue, /deadline\.saturating_duration_since\(Instant::now\(\)\)/);
  assert.match(enqueue, /let deadline = prepared_playback_deadline\(job\.prepared_at\)/);
  const process = playback.slice(playback.indexOf("fn process_playback_job("), playback.indexOf("pub(super) fn ensure_meeting_playback_runtime("));
  assert.match(process, /let deadline = prepared_playback_deadline\(job\.prepared_at\)/);
  assert.ok(process.lastIndexOf("expire_prepared_playback(&mut job)") < process.indexOf("let delivery_started_at"));
  assert.match(playback, /fn expire_prepared_playback[\s\S]*?"output_failed"[\s\S]*?"meeting_playback:prepared_audio_expired"/);
  assert.match(playback, /fn prepared_queue_budget_is_absolute_and_does_not_renew_after_enqueue/);
});

test("disabled incoming shares Meeting admission and cancels only revoked native work", () => {
  const facade = source("src-tauri/src/commands/meeting_session.rs");
  const policy = source("src-tauri/src/commands/helper_bridge/request_policy.rs");
  const native = source("src-tauri/src/commands/helper_bridge/transport/native.rs");
  assert.match(facade, /fn incoming_session_generation\(session_id: &str\) -> Option<u64> \{\s*if !incoming_lane_enabled\(session_id\)/);
  assert.match(policy, /fn incoming_session_generation\(session_id: &str\) -> Option<u64> \{\s*super::super::meeting_session::incoming_session_generation\(session_id\)/);
  assert.match(native, /let incoming_revoked = \|\| priority == HelperTaskPriority::MeetingIncoming[\s\S]*?incoming_session_generation\(session_id\) == wait_generation/);
  assert.match(native, /if incoming_revoked\(\) \{\s*return StaleMeetingScope::Session.response/);
  assert.match(native, /pending.wait_output_with_cancel\(&incoming_revoked\)/);
  assert.match(native, /if stale_source_receipt\(incoming_revoked\(\), &result\) \{[\s\S]*?StaleMeetingScope::Session.response/);
});

test("incoming suppression closes admission before boundary reset and uses canonical capture teardown", () => {
  const suppression = source("src-tauri/src/commands/meeting_session/suppression.rs");
  const begin = suppression.slice(suppression.indexOf("pub(super) fn begin_self_output_suppression("), suppression.indexOf("pub(super) fn disable_optional_incoming_for_outbound("));
  assert.match(begin, /active\.compare_exchange\(open_epoch, closed_epoch, Ordering::AcqRel, Ordering::Acquire\)\.ok\(\)\?;\s*if reset_finalized_incoming_speech_boundary\(session_id\)\.is_err\(\)/);
  const drop = suppression.slice(suppression.indexOf("impl Drop for SelfOutputSuppressionGuard"), suppression.indexOf("static MEETING_SELF_OUTPUT_SUPPRESSION"));
  assert.match(drop, /if reset_finalized_incoming_speech_boundary\(&self\.session_id\)\.is_err\(\)[\s\S]*?disable_optional_incoming_for_outbound\(&self\.session_id\)[\s\S]*?return;[\s\S]*?self\.active\.compare_exchange\(\s*self\.closed_epoch, self\.closed_epoch \+ 1/);
  const capture = source("src-tauri/src/engine/audio/meeting_sound_capture.rs");
  const finalizer = source("src-tauri/src/engine/audio/finalized_utterance.rs");
  assert.equal((capture.match(/let suppression_epoch = suppression_flag\.load\(Ordering::Acquire\)/g) ?? []).length, 2);
  assert.equal((capture.match(/observe_scoped_incoming_mono_f32_samples\(/g) ?? []).length, 3);
  const reset = finalizer.slice(finalizer.indexOf("pub fn reset_finalized_incoming_speech_boundary("), finalizer.indexOf("fn bind_capture_error_signal("));
  assert.ok(reset.indexOf("sync.ingress.write()") >= 0 && reset.indexOf("sync.ingress.write()") < reset.indexOf("sync.state.lock()"));
  assert.match(reset, /state\.pending\.clear\(\)/);
  assert.match(reset, /if ingress\.is_none\(\) \{ Ok\(None\) \} else \{ Err/);
  const admit = finalizer.slice(finalizer.indexOf("fn observe_finalized_mono_samples("), finalizer.indexOf("fn observe_energy_fixture("));
  assert.match(admit, /sync\.ingress\.try_read\(\)[\s\S]*?if let Some\(\(session_id, suppression, epoch\)\) = incoming_scope[\s\S]*?epoch & 1 != 0 \|\| suppression\.load\(Ordering::Acquire\) != epoch[\s\S]*?cpu\.session == session_id && cpu\.lane == LANE_INCOMING[\s\S]*?cpu\.push\(samples, sample_rate_hz\)/);
  const disable = suppression.slice(suppression.indexOf("pub(super) fn disable_optional_incoming_for_outbound("), suppression.indexOf("pub(super) fn clear_self_output_suppression_for_session("));
  assert.match(disable, /"disabled"[\s\S]*?stop_meeting_sound_capture_runtime_for_session\(session_id\)[\s\S]*?clear_deferred_incoming_queue_for_session\(session_id\)/);
  assert.doesNotMatch(disable, /clear_finalized_incoming_utterance_producer/);
  assert.match(disable, /if !capture_stop\.ok/);
});

test("native output cancellation wakes the existing completion channel", () => {
  assert.match(output, /control\.cancel_requested\.store\(true, Ordering::Release\);\s*\/\/[^\n]*\n\s*let _ = control\.completion_tx\.try_send\(Duration::ZERO\)/);
  assert.match(output, /wait_for_output_tail\(&completion_rx, tail,/);
  assert.match(output, /!runtime_generation_matches_epoch\(self\.generation\)/);
  assert.match(output, /release_output_stream\(stream, generation\)/);
  const legacy = output.slice(output.indexOf("pub fn deliver_meeting_output_wav("), output.indexOf("fn deliver_meeting_output_inner("));
  assert.match(legacy, /let Some\(epoch\) = original_voice_pcm::translated_epoch\(generation\) else/);
  assert.match(legacy, /MeetingAudioInput::Path\(source_audio_path\), selected_output_device, generation, Some\(epoch\)/);
});

test("outbound source revocation wakes scheduler admission without releasing another owner", () => {
  const scheduler = source("src-tauri/src/commands/helper_bridge_runtime/scheduler.rs");
  const pcm = source("src-tauri/src/engine/audio/original_voice_pcm.rs");
  const wait = scheduler.slice(scheduler.indexOf("fn acquire_scoped_permit_with_deadline("), scheduler.indexOf("pub(crate) fn try_acquire_idle_diagnostic_permit("));
  assert.match(wait, /let scope_revoked = \|\| generation\.is_some_and[\s\S]*?runtime_generation_matches_epoch\(generation\)[\s\S]*?source_epoch\.is_some_and[\s\S]*?translated_epoch_matches\(generation, epoch\)/);
  assert.equal((wait.match(/if scope_revoked\(\)/g) ?? []).length, 2);
  assert.match(wait, /if scope_revoked\(\) \{\s*if registered \{\s*scheduler_waiting_decrement[\s\S]*?wake\.notify_all\(\)[\s\S]*?return Err\(SCHEDULER_SCOPE_REVOKED/);
  const mute = pcm.slice(pcm.indexOf("pub fn set_output_muted("), pcm.indexOf("fn advance_original_capture_revision("));
  assert.match(mute, /SOURCE_EPOCH\.fetch_update[\s\S]*?drop\(state\);[\s\S]*?if translated_revoked \{\s*crate::commands::helper_bridge_runtime::wake_revoked_scheduler_waiters\(\)/);
  assert.match(scheduler, /fn muted_source_waiter_releases_priority_without_releasing_active_permit/);
});

test("outbound admission age includes finalized queue time without changing stage deadlines", () => {
  const scheduler = source("src-tauri/src/commands/helper_bridge_runtime/scheduler.rs");
  const readiness = source("src-tauri/src/commands/helper_bridge/functional_readiness.rs");
  assert.match(transport, /finalized_at\.checked_add\(budget\)/);
  assert.match(transport, /\.filter\(\|transaction\| transaction\.next_stage == 0\)[\s\S]*?\.map\(\|transaction\| transaction\.admission_deadline\)/);
  assert.match(transport, /outbound_admission_deadline\.or\(deferred_deadline\)/);
  assert.match(transport, /if outbound_admission_deadline\.is_some_and\([\s\S]*?expired_outbound_admission_response/);
  assert.match(transport, /return native::dispatch\([^;]*source_epoch, outbound_admission_deadline\)/);
  const native = source("src-tauri/src/commands/helper_bridge/transport/native.rs");
  const dispatch = native.slice(native.indexOf("pub(super) fn dispatch("), native.indexOf("#[cfg(test)]", native.indexOf("pub(super) fn dispatch(")));
  const firstAgeCheck = dispatch.indexOf("if deferred_deadline_elapsed(outbound_admission_deadline)");
  const lastAgeCheck = dispatch.lastIndexOf("if deferred_deadline_elapsed(outbound_admission_deadline)");
  const pcmTake = dispatch.indexOf("pcm.utterance.borrow_mut().take()");
  const begin = dispatch.indexOf("let pending_result = {");
  assert.ok(firstAgeCheck > dispatch.indexOf("runtime().lock()") && pcmTake > firstAgeCheck
    && lastAgeCheck > pcmTake && begin > lastAgeCheck);
  assert.equal((dispatch.match(/return expired_outbound_admission_response\(task, request_id, priority\)/g) ?? []).length, 2);
  assert.match(scheduler, /age_remaining\.map_or\(remaining, \|budget\| remaining\.min\(budget\)\)/);
  assert.match(scheduler, /fn outbound_admission_age_expires_without_claiming_a_permit/);
  assert.match(readiness, /priority == HelperTaskPriority::MeetingOutbound\s*&& task == "transcribe"\s*&& blocker == crate::commands::helper_bridge_runtime::SCHEDULER_OUTBOUND_EXPIRED/);
});

test("outbound transaction retains one admission across stages and releases before playback", () => {
  assert.match(transport, /struct OutboundTransaction[\s\S]*?permit: Option<HelperTaskPermit>/);
  assert.match(transport, /slot\.as_mut\(\)\.expect\("existing transaction permit"\)\.advance_stage\(\)/);
  assert.match(transport, /transaction\.matches_stage\(\*turn, task\)/);
  assert.match(transport, /\(RequestPayload::Meeting\(turn\), None\) => turn\.generation\.is_none\(\)/);
  assert.match(transport, /transaction\.complete_stage\(response\.ok\)/);
  assert.match(transport, /self\.next_stage = usize::MAX;\s*drop\(self\.permit\.take\(\)\)/);
  assert.match(outbound, /OutboundTransaction::new\(turn, source_epoch, utterance\.finalized_at\)/);
  assert.equal([...outbound.matchAll(/Some\(&mut transaction\)/g)].length, 2);
  const tts = outbound.indexOf("let (tts, native_pcm) = synthesize_meeting_voice(");
  const release = outbound.indexOf("drop(transaction);", tts);
  const playback = outbound.indexOf("enqueue_meeting_playback(playback_job)", release);
  assert.ok(tts >= 0 && release > tts && playback > release);
});

test("outbound priority cannot survive an early utterance return", () => {
  const policy = source("src-tauri/src/commands/helper_bridge/request_policy.rs");
  const scope = outbound.slice(outbound.indexOf("pub(super) fn process_outbound_pcm("));
  assert.ok(scope.indexOf("OutboundPipelineRelease::new(generation)") >= 0);
  assert.ok(scope.indexOf("OutboundPipelineRelease::new(generation)") < scope.indexOf("send_helper_worker_pcm_task("));
  assert.match(policy, /impl Drop for OutboundPipelineRelease \{[\s\S]*?clear_meeting_outbound_pipeline\(self\.0\)/);
  assert.match(policy, /current <= generation && runtime_generation_matches_epoch\(generation\)/);
});

test("deferred deadline survives dequeue and scheduler admission without changing inference deadline", () => {
  const deferred = source("src-tauri/src/commands/meeting_session/incoming_deferred.rs");
  const incoming = source("src-tauri/src/commands/meeting_session/incoming_pipeline.rs");
  const scheduler = source("src-tauri/src/commands/helper_bridge_runtime/scheduler.rs");
  const native = source("src-tauri/src/commands/helper_bridge/transport/native.rs");
  assert.match(deferred, /first_deadline\.unwrap_or_else\(\|\| now \+ MAX_DEFERRED_INCOMING_AGE\)/);
  assert.match(incoming, /deferred_deadline: Option<Instant>/);
  assert.match(incoming, /transcript\.as_ref\(\), &source_language, &target_language, deferred_deadline/);
  assert.equal((incoming.match(/Some\(expires_at\)/g) ?? []).length, 2);
  assert.match(scheduler, /remaining\.min\(budget\)/);
  assert.match(scheduler, /SCHEDULER_DEFERRED_EXPIRED/);
  const afterPermit = transport.indexOf("let response = (|| -> HelperBridgeWorkerResponse");
  const afterExpiry = transport.indexOf("if deferred_deadline_elapsed(deferred_deadline)", afterPermit);
  const nativeDispatch = transport.indexOf("return native::dispatch(", afterExpiry);
  assert.ok(afterPermit >= 0 && afterPermit < afterExpiry && afterExpiry < nativeDispatch);
  const lastExpiry = native.lastIndexOf("if deferred_deadline_elapsed(deferred_deadline)");
  const begin = native.indexOf("let pending_result = {", lastExpiry);
  assert.ok(lastExpiry >= 0 && lastExpiry < begin);
  assert.match(native, /owner\.owner\.begin\(input\.expect\("checked text or speech input"\), deadline\)/);
  assert.match(incoming, /record_deferred_expiration\(&translation\)[\s\S]*?finish_meeting_turn_translation\(/);
});

test("incoming translation owns initial and repeated deferral without renewing age or cloning queued text", () => {
  const incoming = source("src-tauri/src/commands/meeting_session/incoming_pipeline.rs");
  const mt = incoming.slice(incoming.indexOf("fn translate_and_commit_incoming_transcript("), incoming.indexOf("pub(super) fn drain_due_deferred_incoming("));
  assert.equal((incoming.match(/stage: DeferredIncomingStage::NeedsTranslation \{/g) ?? []).length, 1);
  assert.match(mt, /transcript: transcript\.into_owned\(\)/);
  assert.match(mt, /expires_at: deferred_expiration\(deferred_deadline, Instant::now\(\)\)/);
  assert.match(mt, /if deferred_deadline\.is_some\(\) \{\s*requeue_deferred_incoming_front\(job\)\s*\} else \{\s*enqueue_deferred_incoming\(job\)/);
  assert.match(incoming, /Cow::Borrowed\(transcript\)/);
  assert.match(incoming, /Cow::Owned\(transcript\)/);
  assert.doesNotMatch(incoming, /allow_defer/);
  assert.match(mt, /if !super::local_translated_meeting_route_admitted\(\) \{[\s\S]*?finish_meeting_turn_translation\([\s\S]*?"incoming", None/);
});

test("finalization checks only the required signal and clipping evidence before PCM handoff", () => {
  const producer = source("src-tauri/src/engine/audio/finalized_utterance.rs");
  const evidence = source("src-tauri/src/engine/audio/evidence.rs");
  const finalize = producer.slice(producer.indexOf("fn finalize_current_utterance("), producer.indexOf("fn adaptive_end_silence_ms("));
  const gate = finalize.indexOf("finalized_speech_rejected(&state.current_samples[..speech_end], state.profile.gate.max_clipping_ratio)");
  const transfer = finalize.indexOf("std::mem::take(&mut state.current_samples)");
  assert.ok(gate >= 0 && gate < transfer);
  assert.match(finalize, /if state\.sample_rate_hz == TARGET_SAMPLE_RATE_HZ \{[\s\S]*?std::mem::take\(&mut state\.current_samples\)/);
  assert.match(finalize, /resampler\.process\(&state\.current_samples\)/);
  assert.match(finalize, /if state\.current_samples\.capacity\(\) > retention_capacity \{[\s\S]*?state\.current_samples = Vec::new\(\);[\s\S]*?else \{[\s\S]*?state\.current_samples\.clear\(\)/);
  assert.doesNotMatch(finalize, /AudioEvidenceReport::from_samples/);
  const check = evidence.slice(evidence.indexOf("pub(super) fn finalized_speech_rejected("), evidence.indexOf("pub(super) fn noise_suppression_threshold("));
  assert.match(check, /safe_sample\(sample\)\.abs\(\)/);
  assert.match(check, /level >= 0\.98/);
  assert.match(check, /!has_signal \|\| safe_ratio\(clipping_count, samples\.len\(\)\) > max_clipping_ratio/);
  assert.doesNotMatch(check, /frame_metrics\(|AudioEvidenceReport::from_samples/);
});

test("revoked incoming and terminal outbound retire pending translations", () => {
  const incoming = source("src-tauri/src/commands/meeting_session/incoming_pipeline.rs");
  const mt = incoming.slice(incoming.indexOf("fn translate_and_commit_incoming_transcript("), incoming.indexOf("pub(super) fn drain_due_deferred_incoming("));
  const checks = [...mt.matchAll(/if !incoming_session_is_eligible\(session_id\) \{[\s\S]*?finish_meeting_turn_translation\(\s*session_id, event_sequence, None, utterance_id, "incoming", None,\s*\);\s*return false;\s*\}/g)];
  assert.equal(checks.length, 2);
  const call = mt.indexOf("let translation = send_helper_meeting_translation(");
  assert.ok(checks[0].index < call && checks[1].index > call);
  const turns = source("src-tauri/src/commands/meeting_session/committed_turns.rs");
  const delivery = turns.slice(turns.indexOf("fn update_delivery_state_at("), turns.indexOf("fn begin_playback_at("));
  assert.match(delivery, /if terminal_delivery_state\(Some\(delivery_state\)\) && turn.translation_state == "pending" \{\s*turn.translation_state = "failed".into\(\)/);
  assert.match(turns, /fn terminal_outbound_delivery_retires_pending_translation_without_losing_source/);
});

test("terminal translation shares one validated promotion and preserves lane-specific deferral", () => {
  const turns = source("src-tauri/src/commands/meeting_session/committed_turns.rs");
  const incoming = source("src-tauri/src/commands/meeting_session/incoming_pipeline.rs");
  const promotion = turns.slice(turns.indexOf("pub(super) fn commit_meeting_translation_response<"), turns.indexOf("pub(super) fn finish_meeting_turn_translation("));
  assert.match(promotion, /classify_meeting_translation_response\(response, source_language, target_language\)/);
  assert.equal([...promotion.matchAll(/finish_meeting_turn_translation\(/g)].length, 1);
  assert.match(promotion, /turn\.lane\(\), outcome\.as_ref\(\)\.ok\(\)\.copied\(\)/);
  assert.match(promotion, /outcome\.map\(\|text\| committed\.then_some\(text\)\)/);
  const mt = incoming.slice(incoming.indexOf("fn translate_and_commit_incoming_transcript("));
  assert.ok(mt.indexOf("commit_meeting_translation_response(") > mt.indexOf("incoming_deferred_for_required_outbound(&translation)"));
  assert.match(mt, /Ok\(text\) => text\.is_some\(\)/);
  assert.match(outbound, /commit_meeting_translation_response\(turn, &translation, "id", "en"\)[\s\S]*?Ok\(Some\(text\)\) => text,[\s\S]*?Ok\(None\) => \{/);
  assert.doesNotMatch(incoming + outbound, /classify_meeting_translation_response\(/);
});

test("Meeting critical path borrows session authority without building diagnostic reports", () => {
  const meeting = source("src-tauri/src/commands/meeting_session.rs");
  const phase = meeting.slice(meeting.indexOf("fn generation_in_phase("), meeting.indexOf("fn process_authoritative_finalized_outbound_pcm("));
  assert.doesNotMatch(phase, /latest_runtime_session_state\(|runtime_generation_is_authoritative\(/);
  assert.match(phase, /runtime_generation_matches_epoch\(generation\)\s*&& observe_runtime_session/);
  assert.match(phase, /snapshot\.generation == generation\s*&& snapshot\.authority_active && snapshot\.phase == phase/);
  assert.match(phase, /generation_in_phase\(generation, "live"\)/);
  assert.match(phase, /generation_in_phase\(generation, "starting"\)/);
  assert.match(phase, /snapshot\.owner_id == APPLICATION_MEETING_OWNER_ID[\s\S]*?snapshot\.session_id == session_id[\s\S]*?snapshot\.authority_active[\s\S]*?snapshot\.phase == "live"/);
  const turns = source("src-tauri/src/commands/meeting_session/committed_turns.rs");
  const mutation = turns.slice(turns.indexOf("pub(super) fn commit_meeting_turn("), turns.indexOf("pub(super) fn interrupt_committed_turns_for_generation("));
  assert.doesNotMatch(mutation, /latest_runtime_session_state\(/);
  assert.equal((mutation.match(/observe_runtime_session\(\|snapshot\| live_turn_owner_matches/g) ?? []).length, 5);
  assert.match(mutation, /if delivery_state != "interrupted" \{\s*if !observe_runtime_session/);
  assert.match(mutation, /transcript_archive::queue_turn/);
  const status = source("src-tauri/src/commands/meeting_session/session_state.rs");
  assert.doesNotMatch(status, /latest_runtime_session_state\(/);
  assert.match(status, /observe_runtime_session\(\|snapshot\| outbound_status_update_allowed/);
  assert.match(status, /observe_runtime_session\(\|snapshot\| incoming_status_update_allowed/);
  assert.match(status, /status\.timing\.take\(\)/);
});


test("Silero hot path reads only required PCM authority atomics", () => {
  const ingress = source("src-tauri/src/engine/audio/speech_ingress.rs");
  const handoff = source("src-tauri/src/engine/audio/pcm_handoff.rs");
  const run = ingress.slice(ingress.indexOf("let mut run ="), ingress.indexOf("if let Err(error) = run()"));
  assert.equal((run.match(/for_worker\.is_stopped\(\)/g) ?? []).length, 2);
  assert.match(run, /for_worker\.discontinuity_epoch\(\) != loss_epoch/);
  assert.doesNotMatch(run, /for_worker\.metrics\(\)/);
  assert.match(handoff, /fn is_stopped\(&self\) -> bool \{\s*self\.stopped\.load\(Ordering::Acquire\)/);
  assert.match(handoff, /fn discontinuity_epoch\(&self\) -> u64 \{\s*self\.loss_epoch\.load\(Ordering::Acquire\)/);
  assert.match(handoff, /fn dropped_callbacks\(&self\) -> u64 \{\s*self\.lost_callbacks\.load\(Ordering::Relaxed\)/);
  assert.match(handoff, /fn metrics\(&self\)[\s\S]*?dropped_callbacks: self\.dropped_callbacks\(\)[\s\S]*?discontinuity_epoch: self\.discontinuity_epoch\(\)[\s\S]*?stopped: self\.is_stopped\(\)/);
});

test("production Silero windows compute only clipping and adaptive-boundary levels", () => {
  const producer = source("src-tauri/src/engine/audio/finalized_utterance.rs");
  const ingress = source("src-tauri/src/engine/audio/speech_ingress.rs");
  const evidence = source("src-tauri/src/engine/audio/evidence.rs");
  const levels = evidence.slice(evidence.indexOf("pub(super) fn speech_window_levels("), evidence.indexOf("// Finalization needs only nonzero peak"));
  assert.equal((levels.match(/for &sample in samples/g) ?? []).length, 1);
  assert.match(levels, /sum_square \+= value \* value/);
  assert.match(levels, /level >= 0\.98/);
  assert.doesNotMatch(levels, /frame_metrics|AudioEvidenceReport|noise_like_impulse/);
  assert.match(ingress, /let levels = speech_window_levels\(&native\)/);
  assert.match(ingress, /#\[cfg\(test\)\]\s*if let Ok\(mut observations\)[\s\S]*?evidence: AudioEvidenceReport::from_samples\(&native\)/);
  assert.match(ingress, /ingest_speech_window\(state, &native, observation, levels\.rms, levels\.peak\)/);
  assert.match(producer, /if clipping \{ Self::Uncertain \}[\s\S]*?probability >= if in_utterance \{ 0\.35 \} else \{ 0\.5 \}/);
  assert.match(producer, /adaptive_end_silence_ms\(&state\.profile, rms, peak\)/);
});

test("suppression release owns resume on every exit without rewinding incoming work", () => {
  const suppression = source("src-tauri/src/commands/meeting_session/suppression.rs");
  const state = source("src-tauri/src/commands/meeting_session/session_state.rs");
  const playback = source("src-tauri/src/commands/meeting_session/playback_runtime.rs");
  assert.match(suppression, /compare_exchange\([\s\S]*?\.is_ok\(\) \{\s*resume_suppressed_incoming\(&self\.session_id\)/);
  assert.match(state, /capture_open && status\.stage == "suppressed"/);
  assert.doesNotMatch(playback, /update_incoming_status\(/);
});
