import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const meeting = readFileSync(new URL("../../src/pages/Meeting.svelte", import.meta.url), "utf8");
const diagnostics = readFileSync(new URL("../../src/components/settings/SettingsDiagnostics.svelte", import.meta.url), "utf8");
const runtimeApi = readFileSync(new URL("../../src/app/bridge/runtimeApi.ts", import.meta.url), "utf8");
const audioCommand = readFileSync(new URL("../../src-tauri/src/commands/audio.rs", import.meta.url), "utf8");

test("audio quality guard reuses the live rolling buffer instead of opening capture", () => {
  assert.match(audioCommand, /live_audio_buffer_status\(\)/);
  assert.doesNotMatch(audioCommand, /build_input_stream/);
  assert.doesNotMatch(audioCommand, /stream\.play/);
});

test("audio quality guard exposes bounded user-facing states", () => {
  for (const state of ["good", "too_quiet", "clipping", "noisy", "no_signal", "unavailable"]) {
    assert.match(audioCommand, new RegExp(state));
  }
  assert.match(runtimeApi, /getAudioQuality/);
});

test("Settings Diagnostics reads audio quality on explicit refresh without starting capture", () => {
  assert.match(diagnostics, /runtimeApi\.getAudioQuality\(\)/);
  assert.match(diagnostics, /const revision = refreshRevision/);
  assert.match(diagnostics, /active && revision === refreshRevision/);
  assert.match(diagnostics, /return \(\) => \{ active = false; \}/);
  assert.match(diagnostics, /audioQuality = null/);
  assert.match(diagnostics, /audioQualityLoading \? "Checking\.\.\."/);
  assert.match(diagnostics, /Microphone quality/);
  assert.doesNotMatch(diagnostics, /startCapture\(|setInterval\(/);
  assert.doesNotMatch(meeting, /getAudioQuality\(/);
  assert.doesNotMatch(meeting, /startCapture\(/);
});


test("diagnostics never hold capture behind quality evidence and reject discontinuous PCM", () => {
  const buffer = readFileSync(new URL("../../src-tauri/src/engine/audio/live_audio_buffer.rs", import.meta.url), "utf8");
  const append = buffer.slice(buffer.indexOf("fn append_mono_samples("), buffer.indexOf("fn build_status("));
  assert.match(append, /store\.try_lock\(\)/);
  assert.doesNotMatch(append, /store\.lock\(\)/);
  assert.match(append, /DIAGNOSTIC_GAP\.store\(true, Ordering::Release\)/);
  assert.match(append, /DIAGNOSTIC_GAP\.swap\(false, Ordering::AcqRel\)[\s\S]*?window\.samples_mono\.clear\(\)/);
  const status = buffer.slice(buffer.indexOf("pub fn live_audio_buffer_status("), buffer.indexOf("fn append_mono_samples("));
  assert.match(status, /guard\.as_ref\(\)\.cloned\(\)[\s\S]*?\};\s*build_status\(snapshot\.as_mut\(\)\)/);
  assert.match(audioCommand, /audio_quality:measurement_interrupted/);
});

test("guided recording status avoids the PCM lock and interrupted capture cannot be accepted", () => {
  const guided = readFileSync(new URL("../../src-tauri/src/engine/audio/guided_take.rs", import.meta.url), "utf8");
  const active = guided.slice(guided.indexOf("pub fn active_guided_take_line_id("), guided.indexOf("pub fn arm_guided_take("));
  assert.match(active, /GUIDED_TAKE_LINE\.load\(Ordering::Acquire\)/);
  assert.doesNotMatch(active, /store\(\)|\.lock\(/);
  const append = guided.slice(guided.indexOf("fn append_mono("), guided.indexOf("pub fn take_guided_audio("));
  assert.match(append, /store\(\)\.try_lock\(\)/);
  assert.match(append, /GUIDED_CAPTURE_LOST\.store\(true, Ordering::Release\)/);
  assert.match(guided, /GUIDED_CAPTURE_LOST\.load\(Ordering::Acquire\)[\s\S]*?voice_lab:recording_capture_interrupted/);
});


test("microphone and loopback share PCM math while guided takes keep complete frames", () => {
  const audio = (file: string) => readFileSync(new URL("../../src-tauri/src/engine/audio/" + file, import.meta.url), "utf8");
  const pcm = audio("pcm.rs");
  assert.match(pcm, /pub\(super\) fn convert_and_downmix<T: Copy>/);
  assert.match(pcm, /output\.reserve\(samples\.len\(\)\.div_ceil\(count\)\)/);
  assert.match(pcm, /samples\.chunks\(count\)/);
  for (const file of ["live_capture.rs", "meeting_sound_capture.rs", "finalized_utterance.rs", "live_audio_buffer.rs", "guided_take.rs", "pcm_handoff.rs", "evidence.rs"]) {
    const source = audio(file);
    assert.match(source, /use super::pcm::/);
    assert.doesNotMatch(source, /fn (safe_sample|safe_pcm|convert_and_downmix|downmix_f32_into|downmix_f32)\(/);
  }
  assert.match(audio("guided_take.rs"), /data\.chunks_exact\(usize::from\(channels\.max\(1\)\)\)\.map\(\|frame\| mono_frame/);
  assert.match(audio("live_capture.rs"), /if channels <= 1 \{[\s\S]*?publish_runtime_mono\(\s*data,\s*sample_rate_hz,\s*1,/);
});


test("production capture owns device conversion and the finalizer accepts mono PCM", () => {
  const audio = (file: string) => readFileSync(new URL("../../src-tauri/src/engine/audio/" + file, import.meta.url), "utf8");
  const mic = audio("live_capture.rs");
  const sound = audio("meeting_sound_capture.rs");
  const finalizer = audio("finalized_utterance.rs");
  const diagnostic = audio("live_audio_buffer.rs");
  assert.doesNotMatch(mic, /publish_runtime_native_f32_mono|observe_finalized_outbound_f32_samples|append_live_f32_samples/);
  assert.match(sound, /convert_and_downmix\(data, channels, &mut mono_scratch, \$convert\);\s*observe_finalized_incoming_mono_f32_samples/);
  assert.doesNotMatch(finalizer, /fn observe_finalized_incoming_(i16|i32|i64|u8)_samples/);
  assert.match(finalizer, /#\[cfg\(test\)\]\s*pub fn observe_finalized_outbound_f32_samples/);
  assert.match(finalizer, /#\[cfg\(test\)\]\s*pub fn observe_finalized_incoming_f32_samples/);
  assert.match(diagnostic, /#\[cfg\(test\)\]\s*pub fn append_live_f32_samples/);
  assert.match(diagnostic, /struct DiagnosticPcmWindow/);
});
