import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const guard = readFileSync(new URL("../../src-tauri/src/commands/device_loss_guard.rs", import.meta.url), "utf8");

test("device-loss guard never changes device selection or starts recovery automatically", () => {
  assert.doesNotMatch(guard, /save_runtime_settings|select_audio_device|start_live_capture_runtime|start_meeting_translation/);
  assert.match(guard, /will not silently switch/i);
});

test("device health ignores transitional authority, foreign capture and temporary Original contention", () => {
  const read = guard.slice(guard.indexOf("pub(super) fn device_loss_guard_for_observation("));
  const transition = read.indexOf('if meeting.lifecycle != "live" || !meeting.authority_active');
  const enumerate = read.indexOf("let settings = load_settings()");
  assert.ok(transition >= 0 && transition < enumerate);
  const foreign = read.indexOf("live.session_id != meeting.session_id");
  assert.ok(foreign >= 0 && foreign < read.indexOf("if !live.stream_active"));
  assert.match(read, /None => return status\(\s*"unverified", false, false, false, false,\s*"virtual_microphone", "device_loss:original_output_unverified"/);
  assert.match(read, /incoming\.stream_active\s*&& incoming\.session_id == meeting\.session_id\s*&& meeting\.session_id\.is_some\(\)/);
});

test("required and optional audio losses remain semantically separate", () => {
  assert.match(guard, /required_device_lost/);
  assert.match(guard, /optional_device_lost/);
  assert.match(guard, /required outbound translation remains authoritative/);
});

test("explicit device selection requires exact continued presence while Windows Default remains flexible", () => {
  assert.match(guard, /settings\.audio\.input_device_id\.is_some\(\)/);
  assert.match(guard, /settings\.audio\.output_device_id\.is_some\(\)/);
  assert.match(guard, /selected_device_present/);
});

test("Original virtual output native failures enter existing device-loss diagnostics", () => {
  const original = readFileSync(
    new URL("../../src-tauri/src/engine/audio/meeting_output_runtime/original.rs", import.meta.url),
    "utf8",
  );
  assert.match(original, /callback_failed: Arc<AtomicBool>/);
  assert.match(original, /failure_state\.store\(true, Ordering::Release\)/);
  assert.match(original, /fn original_voice_output_healthy\(generation: u64\)/);
  assert.match(guard, /meeting\.audio_source == "original"/);
  assert.match(guard, /device_loss:original_output_callback_failed/);
  assert.match(guard, /device_loss:original_output_unverified/);
  assert.doesNotMatch(guard, /start_original_voice_output|start_helper_bridge/);
});


test("Original output retains failed join ownership through startup rollback and Retry Stop", () => {
  const original = readFileSync(new URL("../../src-tauri/src/engine/audio/meeting_output_runtime/original.rs", import.meta.url), "utf8");
  assert.match(original, /join_failed: bool/);
  assert.match(original, /if self\.join_failed \{ return false; \}/);
  assert.match(original, /audio_thread_finished_within\(thread, budget\)/);
  assert.match(original, /self\.thread\.take\(\)\.is_some_and\(\|thread\| thread\.join\(\)\.is_ok\(\)\)/);
  assert.match(original, /self\.join_failed = true/);
  assert.match(original, /if !owner\.join_within\(Duration::ZERO\) \{\s*\*guard = Some\(owner\)/);
  assert.match(original, /if !runtime\.join_within\(STOP_TIMEOUT\) \{\s*return false;\s*\}\s*guard\.take\(\)/);
  assert.match(original, /fn original_output_panicked_join_remains_unverified_across_retry_stop/);
});
