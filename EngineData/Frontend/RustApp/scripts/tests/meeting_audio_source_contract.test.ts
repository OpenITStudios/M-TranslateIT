import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

const projectRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (path: string) => readFileSync(resolve(projectRoot, path), "utf8");

test("Meeting source uses one native selector and existing audio owners", () => {
  const meeting = read("src/pages/Meeting.svelte");
  const header = read("src/components/layout/AppHeader.svelte");
  const bridge = read("src/app/bridge/runtimeApi.ts");
  const registry = read("src-tauri/src/commands/registry.rs");
  const labels = read("src/components/ui/meetingSourceLabels.ts");
  assert.match(labels, /original: "Original Microphone"/);
  assert.match(labels, /translateit: "TranslateIT Audio"/);
  assert.match(header, /<option value="original">\{MEETING_SOURCE_LABELS\.original\}/);
  assert.match(header, /<option value="translateit">\{MEETING_SOURCE_LABELS\.translateit\}/);
  assert.match(header, /runtimeApi\.selectMeetingAudioSource\(source\)/);
  assert.match(bridge, /set_meeting_audio_source/);
  assert.match(registry, /meeting_session::set_meeting_audio_source/);
});

test("stale translation and playback are gated by source epoch", () => {
  const producer = read("src-tauri/src/commands/meeting_session/outbound_pipeline.rs");
  const player = read("src-tauri/src/commands/meeting_session/playback_runtime.rs");
  const native = read("src-tauri/src/engine/audio/meeting_output_runtime.rs");
  const capture = read("src-tauri/src/engine/audio/live_capture.rs");
  assert.match(producer, /translated_epoch_matches\(generation, source_epoch\)/);
  assert.match(player, /job\.source_epoch/);
  assert.match(native, /source_epoch\.is_some_and/);
  assert.match(native, /original_voice_pcm::translated_epoch_matches/);
  assert.match(capture, /original_voice_pcm::try_push_mono/);
});

test("dequeued outbound PCM cannot acquire a replacement translated source epoch", () => {
  const producer = read("src-tauri/src/engine/audio/finalized_utterance.rs");
  const consumer = read("src-tauri/src/commands/meeting_session/consumer_runtime.rs");
  const facade = read("src-tauri/src/commands/meeting_session.rs");
  const pipeline = read("src-tauri/src/commands/meeting_session/outbound_pipeline.rs");
  const dequeue = producer.slice(producer.indexOf("pub fn wait_take_finalized_outbound_utterance("), producer.indexOf("pub(crate) fn wake_incoming_consumer"));
  const lock = dequeue.indexOf("sync.state.lock()");
  const epoch = dequeue.indexOf("translated_epoch(generation)");
  const pop = dequeue.indexOf("state.pending.pop_front()");
  const result = dequeue.indexOf("return Some((utterance, source_epoch))");
  assert.ok(lock >= 0 && epoch > lock && pop > epoch && result > pop);
  assert.match(consumer, /while let Some\(\(utterance, source_epoch\)\) = wait_take_finalized_outbound_utterance\(generation\)/);
  assert.match(consumer, /!original_voice_pcm::translated_epoch_matches\(generation, source_epoch\)/);
  assert.match(facade, /process_outbound_pcm\(utterance, source_epoch, noise_suppression_enabled, timing\)/);
  const admission = pipeline.slice(pipeline.indexOf("pub(super) fn process_outbound_pcm("), pipeline.indexOf("fn process_outbound_transcript("));
  assert.doesNotMatch(admission, /translated_epoch\(generation\)/);
  assert.match(admission, /OutboundTransaction::new\(turn, source_epoch, utterance\.finalized_at\)/);
});

test("unknown bridge state preserves a safe literal translated-mode fallback", () => {
  const fallback = read("src/app/runtime/meetingBridgeFallback.ts");
  assert.match(fallback, /audio_source: "translateit" as const/);
});


test("Original mode starts under existing Meeting ownership without AI", () => {
  const lifecycle = read("src-tauri/src/commands/meeting_session/lifecycle.rs");
  const intents = read("src-tauri/src/commands/application_runtime/intents.rs");
  const facade = read("src/app/bridge/runtimeProductFacade.ts");
  const meeting = read("src/pages/Meeting.svelte");
  const header = read("src/components/layout/AppHeader.svelte");
  const sources = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  assert.match(lifecycle, /start_meeting_original_impl/);
  assert.match(lifecycle, /if original_requested \{/);
  assert.match(lifecycle, /start_original_voice_output\(output_device, generation, 2\)/);
  assert.match(intents, /"start_original_meeting"/);
  assert.match(facade, /source === "original" \? "start_original_meeting"/);
  assert.match(header, /selectMeetingPreferredAudioSource\(source\)/);
  assert.match(meeting, /currentSource === "original" && originalAvailable \? "Start Meeting"/);
  assert.match(sources, /prepare_required_outbound_ai_runtime\(generation\)/);
});


test("cold Original source activation reuses lifecycle without public restart or model loading", () => {
  const helper = read("src-tauri/src/commands/helper_bridge.rs");
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const cold = helper.slice(helper.indexOf("pub(super) fn initialize_helper_for_original_meeting("), helper.indexOf("fn start_helper_bridge_internal("));
  const scope = helper.slice(helper.indexOf("fn live_original_meeting_scope("), helper.indexOf("fn cold_helper_is_unowned("));
  const empty = helper.slice(helper.indexOf("fn cold_helper_is_unowned("), helper.indexOf("pub(super) fn initialize_helper_for_original_meeting("));
  assert.match(scope, /runtime_generation_matches_epoch\(generation\)/);
  assert.match(scope, /snapshot\.generation == generation && snapshot\.session_id == session_id/);
  assert.match(scope, /snapshot\.authority_active && snapshot\.phase == "live"/);
  assert.match(scope, /live_source_matches\(generation, true\)/);
  assert.match(empty, /host\.native_inference\.is_some\(\)/);
  assert.match(empty, /!host\.has_meeting_resources\(\)/);
  assert.match(empty, /host\.active_request_id\.is_none\(\)/);
  assert.match(cold, /admit_app_runtime_operation\(\)\?/);
  assert.match(cold, /local_translated_meeting_route_admitted\(\)/);
  const lock = cold.indexOf("runtime().try_lock()");
  const check = cold.indexOf("!admitted() || !cold_helper_is_unowned(&host)");
  const init = cold.indexOf("initialize_native_helper_lifecycle(&mut host)");
  const recheck = cold.indexOf("if !admitted()", init);
  assert.ok(lock >= 0 && check > lock && init > check && recheck > init);
  assert.match(cold.slice(recheck), /host\.state = "stopped"/);
  assert.doesNotMatch(cold, /stop_child\(|clear_any_meeting_outbound_pipeline\(|open_voice_candidate\(|start_helper_bridge_internal\(/);
  const switcher = source.slice(source.indexOf('if requested == "translateit" {'), source.indexOf("let Ok(epoch)"));
  const activate = switcher.indexOf("initialize_helper_for_original_meeting(generation, &session_id)");
  const probe = switcher.indexOf("prepare_required_outbound_ai_runtime(generation)");
  const preflight = switcher.indexOf("build_preflight().ready_for_start");
  const cutover = switcher.indexOf("stop_original_voice_output(generation)");
  assert.ok(activate >= 0 && probe > activate && preflight > probe && cutover > preflight);
  assert.match(switcher, /matches!\(helper\.state\.as_str\(\), "stopped" \| "not_started"\)/);
  assert.match(switcher.slice(preflight, cutover), /original_voice_output_healthy\(generation\) != Some\(true\)/);
  assert.doesNotMatch(switcher, /\bstart_helper_bridge\(/);
});

test("AI preparation does not hold the Mute and lifecycle cutover gate", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const facade = read("src-tauri/src/commands/meeting_session.rs");
  const mute = source.slice(source.indexOf("pub(super) fn set_muted("), source.indexOf("fn finish_source_switch("));
  assert.match(mute, /lifecycle::try_settings_mutation_guard\(\)/);
  assert.doesNotMatch(mute, /SOURCE_CHANGE_LOCK/);
  const switching = source.slice(source.indexOf("pub(super) fn set_source("));
  const reserve = switching.indexOf("SOURCE_CHANGE_LOCK.get_or_init");
  const expected = switching.indexOf("Some(generation) != expected_generation");
  const probe = switching.indexOf("prepare_required_outbound_ai_runtime(generation)");
  const cutover = switching.indexOf("let Ok(_cutover) = super::lifecycle::try_settings_mutation_guard()", probe);
  assert.ok(reserve >= 0 && expected > reserve && probe > expected && cutover > probe);
  assert.match(switching, /SOURCE_CHANGE_LOCK\.get_or_init[\s\S]*?\.try_lock\(\)/);
  assert.match(facade, /fn current_live_control_generation\(\)[\s\S]*?observe_runtime_session[\s\S]*?session\.authority_active && session\.phase == "live"/);
  assert.match(facade, /pub async fn set_meeting_audio_source\([\s\S]*?let expected_generation = current_live_control_generation\(\)[\s\S]*?spawn_blocking\(move \|\|[\s\S]*?set_source\(&source, expected_generation\)/);
  assert.match(facade, /pub async fn set_meeting_output_muted\([\s\S]*?let expected_generation = current_live_control_generation\(\)[\s\S]*?spawn_blocking\(move \|\|[\s\S]*?set_muted\(muted, expected_generation\)/);
  assert.ok(mute.indexOf("Some(generation) != expected_generation") >= 0
    && mute.indexOf("Some(generation) != expected_generation") < mute.indexOf("set_output_muted(generation, true)"));
});

test("source cutover checks destination owners before closing or reopening the gate", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const translated = source.slice(source.indexOf("if ensure_meeting_playback_runtime"), source.indexOf("stop_original_voice_output(generation)"));
  assert.match(translated, /required_resource_failure\(generation, &session_id, false, true\)/);
  const finish = source.slice(source.indexOf("fn finish_source_switch("), source.indexOf("pub(super) fn set_source("));
  assert.match(finish, /required_resource_failure\(generation, session_id, requested == "original", false\)[\s\S]*?set_output_muted\(generation, false\)/);
  assert.match(source, /meeting_capture_owner_healthy\(&session_id\) != Some\(true\)[\s\S]*?get_bound_virtual_mic_output_device\(generation\)/);
  const lifecycle = read("src-tauri/src/commands/meeting_session/lifecycle.rs");
  const preflight = read("src-tauri/src/commands/meeting_session/preflight.rs");
  assert.match(lifecycle, /if !helper_start_recoverable\(&helper.state, helper.last_error.as_deref\(\)\)/);
  assert.match(preflight, /helper_start_recoverable[\s\S]*?"helper_bridge:meeting_session_hard_cancelled"[\s\S]*?"helper_bridge:cleanup_completed"[\s\S]*?"helper_bridge:orphan_meeting_cleanup_verified"/);
});

test("Original callback reports errors without allocating an owned blocker", () => {
  const original = read("src-tauri/src/engine/audio/meeting_output_runtime/original.rs");
  assert.match(original, /sync_channel::<Result<\(\), &'static str>>\(1\)/);
  const callback = original.slice(original.indexOf("let error_cb ="), original.indexOf("let stream = match format"));
  assert.match(callback, /failure_state\.store\(true, Ordering::Release\)/);
  assert.match(callback, /failure_tx\.try_send\(Err\("original_voice:stream_callback_failed"\)\)/);
  assert.doesNotMatch(callback, /\.to_string\(\)|\.to_owned\(\)|format!\(/);
  assert.match(original, /Ok\(Err\(blocker\)\) => Err\(blocker\.to_string\(\)\)/);
});

test("failed live controls publish exact-generation recovery through the existing event", () => {
  const facade = read("src-tauri/src/commands/meeting_session.rs");
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const refresh = facade.slice(facade.indexOf("fn live_control_requires_refresh("), facade.indexOf("pub async fn set_meeting_audio_source("));
  assert.match(refresh, /ok \|\| expected_generation\.is_some_and[\s\S]*?session\.generation == generation[\s\S]*?session\.owner_id == APPLICATION_MEETING_OWNER_ID[\s\S]*?session\.phase == "cleanup_incomplete"[\s\S]*?!session\.authority_active/);
  assert.equal((facade.match(/if live_control_requires_refresh\(result\.ok, expected_generation\)/g) ?? []).length, 2);
  assert.match(source, /if let Err\(error\) = original_voice_pcm::set_output_muted\(generation, false\) \{\s*let _ = mark_runtime_session_cleanup_incomplete\(generation, true, error\);\s*super::wake_playback_waiters\(\);\s*return reply\(false/);
});

test("Both source cutovers retain Mute until verified destination and reset", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const toTranslated = source.slice(source.indexOf('if requested == "translateit" {'), source.indexOf('return finish_source_switch(generation, &session_id, "translateit", was_muted)'));
  const close = toTranslated.indexOf("set_output_muted(generation, true)");
  const stop = toTranslated.indexOf("stop_original_voice_output(generation)");
  const reset = toTranslated.indexOf("reset_finalized_outbound_speech_boundary(&session_id, generation)");
  assert.ok(close >= 0 && stop > close && reset > stop);
  const toOriginal = source.slice(source.indexOf('let output_device = match get_bound_virtual_mic_output_device'));
  const rawClose = toOriginal.indexOf("set_output_muted(generation, true)");
  const epoch = toOriginal.indexOf("next_original_epoch(generation)");
  const begin = toOriginal.indexOf("original_voice_pcm::begin(generation, epoch)");
  const rawReset = toOriginal.indexOf("reset_finalized_outbound_speech_boundary(&session_id, generation)");
  const start = toOriginal.indexOf("start_original_voice_output(");
  assert.ok(rawClose >= 0 && epoch > rawClose && begin > epoch && rawReset > begin && start > rawReset);
  const finish = source.slice(source.indexOf("fn finish_source_switch("), source.indexOf("pub(super) fn set_source("));
  assert.match(finish, /still_live\(generation, session_id\)[\s\S]*?live_source_matches\(generation, requested == "original"\)[\s\S]*?!was_muted && original_voice_pcm::set_output_muted\(generation, false\)/);
});

test("One session uses bounded cleanup, no silent raw speech fallback", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const output = read("src-tauri/src/engine/audio/original_voice_pcm.rs");
  const lifecycle = read("src-tauri/src/commands/meeting_session/lifecycle.rs");
  assert.match(source, /reset_finalized_outbound_speech_boundary/);
  assert.match(source, /original_voice_pcm::begin\(generation, epoch\)/);
  assert.match(output, /translated_epoch_matches/);
  assert.match(lifecycle, /original_voice_pcm::stop\(generation\)/);
});

test("unsafe output mode transitions require canonical Stop rather than fallback", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  assert.match(source, /fn require_stop\(generation: u64, reason: &str\)/);
  assert.match(source, /mark_runtime_session_cleanup_incomplete\(generation, true, reason\)/);
  assert.match(source, /Translated output cancellation was not confirmed/);
  assert.match(source, /Original output cleanup failed during source switching/);
  assert.match(source, /fn still_live\(generation: u64, session_id: &str\)/);
});

test("Original cutover waits for native translated stream release and rejects late admission", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const output = read("src-tauri/src/engine/audio/meeting_output_runtime.rs");
  const cutover = source.slice(source.indexOf("let Ok(epoch) = original_voice_pcm::next_original_epoch"));
  const revoke = cutover.indexOf("original_voice_pcm::begin(generation, epoch)");
  const cancel = cutover.indexOf("cancel_meeting_output_for_generation(generation)");
  const confirm = cutover.indexOf("confirm_translated_output_released_for_source_switch(generation)");
  const start = cutover.indexOf("start_original_voice_output(");
  assert.ok(revoke >= 0 && cancel > revoke && confirm > cancel && start > confirm);
  assert.match(output, /fn install_cancel_control\([\s\S]*?cancel_control\(\)[\s\S]*?original_voice_pcm::is_original_active\(generation\)[\s\S]*?translated_epoch_matches\(generation, epoch\)[\s\S]*?delivery_already_active/);
  assert.match(output, /drop\(stream\);\s*clear_cancel_control\(generation\)/);
  assert.match(output, /fn clear_cancel_control[\s\S]*?\*guard = None;\s*MEETING_OUTPUT_RELEASED\.notify_all\(\)/);
  assert.match(output, /MEETING_OUTPUT_RELEASED\.wait_timeout\(guard, remaining\)/);
  assert.match(output, /wait_for_output_release\(generation, AUDIO_THREAD_STOP_WAIT_BUDGET\)/);
});

test("late consumer or playback thread cannot bypass Meeting Stop ownership", () => {
  const playback = read("src-tauri/src/commands/meeting_session/playback_runtime.rs");
  const outbound = read("src-tauri/src/commands/meeting_session/consumer_runtime.rs");
  assert.match(playback, /runtime_generation_is_authoritative\(generation\)/);
  assert.match(outbound, /runtime_generation_is_authoritative\(generation\)/);
  assert.match(playback, /canonical Stop cleanup can release and join it/);
  assert.match(outbound, /retain ownership for canonical Stop teardown/);
});

test("Original Live is not mislabeled as active translation in product readiness", () => {
  const ready = read("src/app/bridge/productReadinessState.ts");
  const lifecycle = read("src-tauri/src/commands/meeting_session/lifecycle.rs");
  assert.match(ready, /const originalLive = productMeeting\.live/);
  assert.match(ready, /Original Microphone is live\./);
  assert.match(ready, /input\.meetingSession\?\.audio_source === "original"/);
  assert.match(lifecycle, /Original Microphone needs a working physical microphone/);
  assert.match(lifecycle, /Original Microphone needs the configured virtual audio route/);
});


test("Native mute gates both raw callback and translated TTS without mixing the source", () => {
  const pcm = read("src-tauri/src/engine/audio/original_voice_pcm.rs");
  const output = read("src-tauri/src/engine/audio/meeting_output_runtime.rs");
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  assert.match(pcm, /static MUTED: AtomicBool/);
  assert.match(pcm, /fn set_output_muted\(generation: u64, muted: bool\)/);
  assert.match(pcm, /MUTED\.load\(Ordering::Acquire\)/);
  assert.match(pcm, /state\.clear\(\)/);
  assert.match(output, /original_voice_pcm::is_output_muted\(self\.generation\)/);
  assert.match(source, /set_meeting_output_muted|pub\(super\) fn set_muted/);
  assert.match(source, /cancel_meeting_output_for_generation\(generation\)/);
});


test("Mute blocks new VAD speech in all supported capture formats", () => {
  const capture = read("src-tauri/src/engine/audio/live_capture.rs");
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  assert.equal(
    (capture.match(/let source = if finalized_outbound_enabled/g) ?? []).length, 3,
  );
  assert.equal((capture.match(/generation, source,/g) ?? []).length, 4);
  assert.equal((capture.match(/original_voice_pcm::capture_source\(generation\)/g) ?? []).length, 3);
  assert.match(capture, /CaptureSource::Translated\(epoch\)[\s\S]*?observe_finalized_outbound_mono_f32_samples\(samples_mono, sample_rate_hz, generation, epoch\)/);
  const finalizer = read("src-tauri/src/engine/audio/finalized_utterance.rs");
  const reset = finalizer.slice(finalizer.indexOf("pub fn reset_finalized_outbound_speech_boundary("), finalizer.indexOf("pub fn reset_finalized_incoming_speech_boundary("));
  assert.ok(reset.indexOf("sync.ingress.write()") >= 0 && reset.indexOf("sync.ingress.write()") < reset.indexOf("sync.state.lock()"));
  const ingress = finalizer.slice(finalizer.indexOf("fn observe_finalized_mono_samples("), finalizer.indexOf("fn observe_energy_fixture("));
  assert.match(ingress, /sync\.ingress\.try_read\(\)[\s\S]*?runtime_generation_matches_epoch\(generation\)[\s\S]*?translated_epoch_matches\(generation, source_epoch\)[\s\S]*?cpu\.generation != Some\(generation\)[\s\S]*?cpu\.push\(samples, sample_rate_hz\)/);
  assert.match(source, /reset_finalized_outbound_speech_boundary\(&session\.session_id, generation\)/);
});


test("Original capture retains its revision across conversion without reopening the stream", () => {
  const capture = read("src-tauri/src/engine/audio/live_capture.rs");
  const pcm = read("src-tauri/src/engine/audio/original_voice_pcm.rs");
  assert.match(capture, /CaptureSource::Original\(revision\)[\s\S]*?try_push_mono\(samples_mono, sample_rate_hz, generation, revision\)/);
  const source = pcm.slice(pcm.indexOf("pub(super) fn capture_source("), pcm.indexOf("pub(crate) fn original_capture_revision("));
  assert.match(source, /runtime_generation_matches_epoch\(generation\)[\s\S]*?if ACTIVE\.load\(Ordering::Acquire\) \{\s*original_capture_revision\(generation\)\.map\(CaptureSource::Original\)\s*\} else \{\s*translated_epoch\(generation\)\.map\(CaptureSource::Translated\)/);
  assert.doesNotMatch(capture, /let (translated_epoch|original_revision) = if finalized_outbound_enabled/);
  assert.match(capture, /try_push_mono\(samples_mono, sample_rate_hz, generation, revision\)/);
  const push = pcm.slice(pcm.indexOf("pub fn try_push_mono("), pcm.indexOf("pub fn try_render_native"));
  assert.match(push, /queue\.try_lock\(\)[\s\S]*?original_capture_revision\(generation\) == Some\(revision\)[\s\S]*?state\.push/);
  const mute = pcm.slice(pcm.indexOf("pub fn set_output_muted("), pcm.indexOf("pub fn is_original_active("));
  assert.match(mute, /buffer\(\)\.lock\(\)[\s\S]*?GENERATION\.load[\s\S]*?MUTED\.swap\(true,[\s\S]*?advance_original_capture_revision\(\)/);
  assert.match(pcm, /fn original_capture_rejects_old_revision_and_foreign_generation_after_mute/);
});

test("Unmute keeps the output closed until translated speech reset is confirmed", () => {
  const source = read("src-tauri/src/commands/meeting_session/audio_source.rs");
  const mute = source.slice(source.indexOf("pub(super) fn set_muted("), source.indexOf("pub(super) fn set_source("));
  const close = mute.indexOf("set_output_muted(generation, true)");
  const repeated = mute.indexOf("else if !original_voice_pcm::is_output_muted(generation)");
  const reset = mute.indexOf("let boundary_reset = reset_finalized_outbound_speech_boundary");
  const cancel = mute.indexOf("let cancelled = !muted || cancel_meeting_output_for_generation(generation)");
  const failure = mute.indexOf("if (!original && !boundary_reset) || !cancelled");
  const live = mute.indexOf("if !still_live(generation, &session.session_id)");
  const reopen = mute.indexOf("set_output_muted(generation, false)");
  assert.ok(close >= 0 && repeated > close && reset > repeated && cancel > reset
    && failure > cancel && live > failure && reopen > live);
  assert.match(mute.slice(repeated, reset), /return reply\(still_live/);
  assert.match(mute.slice(failure, live), /mark_runtime_session_cleanup_incomplete[\s\S]*?return reply\(false/);
  assert.equal((mute.match(/reset_finalized_outbound_speech_boundary\(/g) ?? []).length, 1);
});

test("capture, consumers and playback use the same bounded thread-exit observation", () => {
  const audio = read("src-tauri/src/engine/audio/mod.rs");
  assert.match(audio, /AUDIO_THREAD_STOP_WAIT_BUDGET: Duration = Duration::from_millis\(500\)/);
  assert.match(audio, /AUDIO_THREAD_STOP_POLL: Duration = Duration::from_millis\(10\)/);
  assert.match(audio, /while !thread\.is_finished\(\)/);
  for (const path of [
    "engine/audio/live_capture.rs", "engine/audio/meeting_sound_capture.rs",
    "commands/meeting_session/consumer_runtime.rs", "commands/meeting_session/playback_runtime.rs",
  ]) {
    const source = read("src-tauri/src/" + path);
    assert.match(source, /audio_thread_finished_within\([^,]+, AUDIO_THREAD_STOP_WAIT_BUDGET\)/);
    assert.doesNotMatch(source, /fn (?:capture|consumer_thread|playback)_finished_within/);
  }
});

test("source switching reuses only a matching running consumer or playback owner", () => {
  for (const [path, owner] of [
    ["consumer_runtime.rs", "outbound_consumer"],
    ["playback_runtime.rs", "playback_runtime"],
  ]) {
    const source = read("src-tauri/src/commands/meeting_session/" + path);
    assert.ok(source.includes("start_or_reuse_meeting_" + owner + "(generation, session_id, true)"));
    assert.ok(source.includes("start_or_reuse_meeting_" + owner + "(generation, session_id, false)"));
    const start = source.indexOf("fn start_or_reuse_meeting_" + owner + "(");
    const spawn = source.indexOf(".spawn(move ||", start);
    assert.ok(start >= 0 && spawn > start);
    const admission = source.slice(start, spawn);
    assert.equal((admission.match(/local_translated_meeting_route_admitted\(\)/g) ?? []).length, 1);
    assert.equal((admission.match(/\.lock\(\)/g) ?? []).length, 1);
    assert.match(admission, /active\.generation != generation \|\| active\.session_id != session_id/);
    assert.match(admission, /active\.join_failed[\s\S]*?active\.thread\.as_ref\(\)\.is_none_or\(\|thread\| thread\.is_finished\(\)\)/);
    assert.match(admission, /runtime_generation_is_authoritative\(generation\)/);
    if (owner === "playback_runtime") assert.match(admission, /active\.sender\.is_none\(\)/);
  }
});

test("microphone Stop retains failed join and verifies producer before owner release", () => {
  const capture = read("src-tauri/src/engine/audio/live_capture.rs");
  const stop = capture.slice(capture.indexOf("pub fn stop_live_capture_runtime("), capture.indexOf("fn publish_runtime_mono"));
  const join = stop.indexOf("active.capture_thread.take()");
  const producer = stop.indexOf("if !clear_finalized_outbound_utterance_producer()", join);
  const release = stop.indexOf("guard.take()", producer);
  assert.ok(join >= 0 && producer > join && release > producer);
  assert.match(stop.slice(0, join), /if active\.join_failed/);
  assert.match(stop.slice(join, producer), /active\.join_failed = true/);
  assert.doesNotMatch(stop.slice(release), /clear_finalized_outbound_utterance_producer/);
  const rollback = capture.slice(capture.indexOf("fn finish_failed_live_capture_start("), capture.indexOf("fn blocked_start("));
  assert.match(rollback, /runtime\.join_failed \|= !joined/);
  assert.match(rollback, /if !joined \|\| !clear_finalized_outbound_utterance_producer\(\)/);
  assert.match(rollback, /runtime\.cleanup_pending = true;\s*\*store = Some\(runtime\)/);
  assert.match(capture, /fn failed_capture_join_retains_owner_across_start_rollback_and_retry_stop/);
});


test("Original output writes each normal sample once and preserves fail-closed silence", () => {
  const pcm = read("src-tauri/src/engine/audio/original_voice_pcm.rs");
  const render = pcm.slice(pcm.indexOf("fn render_native<T: Copy>("), pcm.indexOf("#[cfg(test)]"));
  assert.match(render, /frame\.fill\(convert\(mono\)\)/);
  assert.match(render, /written \+= channel_count/);
  assert.match(render, /dest\[written\.\.\]\.fill\(silence\)/);
  const callback = pcm.slice(pcm.indexOf("pub fn try_render_native<T: Copy>("), pcm.lastIndexOf("#[cfg(test)]"));
  assert.match(callback, /queue\.try_lock\(\)/);
  assert.match(callback, /Err\(TryLockError::WouldBlock \| TryLockError::Poisoned\(_\)\) => dest\.fill\(silence\)/);
  assert.match(callback, /state\.render_native\([\s\S]*?if !ACTIVE\.load\(Ordering::Acquire\)[\s\S]*?SOURCE_EPOCH\.load\(Ordering::Acquire\) != source_epoch[\s\S]*?dest\.fill\(silence\)/);
  assert.doesNotMatch(callback, /\{\s*dest\.fill\(silence\);\s*if !ACTIVE/);
  const original = read("src-tauri/src/engine/audio/meeting_output_runtime/original.rs");
  const translated = read("src-tauri/src/engine/audio/meeting_output_runtime.rs");
  for (const name of ["output_i16", "output_u16"]) {
    assert.ok(original.includes(name) && translated.includes(name));
  }
});
