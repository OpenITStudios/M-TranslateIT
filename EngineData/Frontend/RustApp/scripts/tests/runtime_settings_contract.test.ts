import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const rust = readFileSync(
  new URL("../../src-tauri/src/engine/settings.rs", import.meta.url),
  "utf8",
);
const types = readFileSync(
  new URL("../../src/app/shared/types.ts", import.meta.url),
  "utf8",
);
const state = readFileSync(
  new URL("../../src/app/shared/state.ts", import.meta.url),
  "utf8",
);

function rustRuntimeSettingsFields(): string[] {
  const match = rust.match(/pub struct RuntimeSettings \{([\s\S]*?)\n\}/);
  assert.ok(match, "Rust RuntimeSettings struct must exist");
  return [...match[1].matchAll(/pub\s+([a-z_][a-z_0-9]*)\s*:/g)]
    .map((item) => item[1])
    .sort();
}

function tsRuntimeSettingsFields(): string[] {
  const match = types.match(/export type RuntimeSettings = \{([\s\S]*?)\n\};/);
  assert.ok(match, "TypeScript RuntimeSettings type must exist");
  return [...match[1].matchAll(/^\s{2}([a-z_][a-z_0-9]*)\s*:/gm)]
    .map((item) => item[1])
    .sort();
}

test("RuntimeSettings top-level fields stay aligned across Rust and TypeScript", () => {
  assert.deepEqual(tsRuntimeSettingsFields(), rustRuntimeSettingsFields());
});

test("RuntimeSettings schema version stays aligned with frontend defaults", () => {
  const rustVersion = rust.match(/const CURRENT_SCHEMA_VERSION: u32 = (\d+);/);
  const frontendVersion = state.match(/schema_version:\s*(\d+)/);
  assert.ok(rustVersion);
  assert.ok(frontendVersion);
  assert.equal(frontendVersion[1], rustVersion[1]);
});

test("core RuntimeSettings defaults remain aligned", () => {
  for (const [field, value] of [
    ["meeting_listen_source_language", "en"],
    ["meeting_listen_target_language", "id"],
    ["meeting_setup_state", "new"],
  ]) {
    assert.match(state, new RegExp(`${field}: "${value}"`));
  }
  assert.match(state, /meeting_setup_checkpoint:\s*1/);
  assert.match(state, /translation_engine:\s*"local"/);
  assert.match(rust, /sanitize_translation_engine\(&self\.translation_engine\)/);
  assert.match(state, /noise_suppression:\s*"auto"/);
  assert.match(state, /input_device_id:\s*null/);
  assert.match(state, /output_device_id:\s*null/);
});

test("device preference mutations distinguish native save from an uncertain display refresh", () => {
  const settings = readFileSync(new URL("../../src/pages/Settings.svelte", import.meta.url), "utf8");
  const audio = readFileSync(new URL("../../src/app/bridge/productAudioFacade.ts", import.meta.url), "utf8");
  const native = readFileSync(new URL("../../src-tauri/src/commands/settings.rs", import.meta.url), "utf8");
  const change = settings.slice(settings.indexOf("async function changeDevice("),
    settings.indexOf("async function runSetupRepair("));
  assert.match(change, /let savedByNative = false/);
  assert.match(change, /if \(!result\.ok\) return;\s*savedByNative = true;/);
  assert.match(change, /deviceMessage = savedByNative/);
  assert.match(change, /Device preference was saved, but the display could not be refreshed/);
  assert.match(change, /Could not verify whether the device preference changed/);
  assert.doesNotMatch(change, /The device wasn't changed\. Try again/);
  assert.match(audio, /if \(!result\) \{/);
  assert.match(audio, /Audio settings could not be verified/);
  assert.doesNotMatch(audio, /The previous device preference was kept/);
  assert.match(native, /if !save\.ok \{/);
  assert.match(native, /let saved = engine::load_settings\(\)/);
});

test("Settings and ApplicationRuntime block device rebind during no-session Meeting Retry Stop", () => {
  const settings = readFileSync(new URL("../../src-tauri/src/commands/settings.rs", import.meta.url), "utf8");
  const meeting = readFileSync(new URL("../../src-tauri/src/commands/meeting_session.rs", import.meta.url), "utf8");
  const resources = readFileSync(new URL("../../src-tauri/src/commands/application_runtime/resources.rs", import.meta.url), "utf8");
  const ui = readFileSync(new URL("../../src/pages/Settings.svelte", import.meta.url), "utf8");
  assert.match(meeting, /fn meeting_stop_cleanup_pending\(\) -> bool/);
  assert.match(meeting, /lifecycle::transient_stop_cleanup_pending\(\)/);
  assert.match(settings, /fn runtime_session_owns_audio_resources\(\) -> bool \{[\s\S]*super::meeting_session::meeting_stop_cleanup_pending\(\)/);
  assert.match(settings, /if runtime_session_owns_audio_resources\(\) \{/);
  assert.match(resources, /let orphan_cleanup = !meeting\.has_session && meeting\.lifecycle == "cleanup_incomplete"/);
  assert.match(resources, /let audio_locked = meeting\.has_session \|\| orphan_cleanup/);
  assert.match(resources, /resource:meeting_cleanup_incomplete/);
  assert.match(ui, /const meetingResourcesLocked = \$derived\(snapshot\.resources\.audio_locked\)/);
});

test("Voice & Audio groups device controls and keeps required engine recovery visible", () => {
  const ui = readFileSync(new URL("../../src/pages/Settings.svelte", import.meta.url), "utf8");
  const devices = ui.indexOf('aria-label="Microphone input and incoming meeting sound device selection"');
  const routing = ui.indexOf('aria-label="Virtual microphone and calling app routing"');
  const recovery = ui.indexOf("<MeetingTranslationEngine");
  const devicePanelEnd = ui.indexOf("</section>", devices);
  const noise = ui.indexOf('aria-labelledby="noise-suppression-heading"', recovery);
  assert.ok(recovery > 0 && devices > recovery && routing > devices && devicePanelEnd > routing && noise > devicePanelEnd);
  assert.doesNotMatch(ui.slice(devices, noise), /Call Setup/);
  assert.doesNotMatch(ui.slice(noise, ui.indexOf('{:else if tab === "translation"}', noise)), /<details/);
  assert.match(ui, /class="ti-settings-device-grid"/);
  assert.match(ui, /class="ti-settings-group-separator/);
  assert.match(ui, /showLabel=\{false\}/);
  assert.match(ui, /showIcon=\{true\}/);
  assert.match(ui, /"Test microphone"/);
  assert.match(ui, /"Check device"/);
  assert.match(ui, /\{#if engineNeedsReconfirmation \|\| settings\.translation_engine === "codex"\}/);
  assert.match(ui, /for="settings-microphone"[^>]*>Microphone<\/label>/);
  assert.match(ui, /for="settings-incoming-audio"[^>]*>Meeting Audio<\/label>/);
  assert.match(ui, /Ready in Windows/);
  assert.match(ui, /App selection is not verified/);
  assert.match(ui, /aria-label="Check virtual microphone"/);
  assert.match(ui, /aria-describedby="meeting-audio-hint"/);
  assert.equal((ui.match(/onclick=\{\(\) => void onMicTest\(\)\}/g) ?? []).length, 1);
  assert.ok(ui.indexOf("onclick={() => void onMicTest()}") > devices && ui.indexOf("onclick={() => void onMicTest()}") < ui.indexOf('for="settings-incoming-audio"'));
  assert.equal((ui.match(/disabled=\{meetingResourcesLocked \|\| devicesLoading \|\| deviceSaving \|\| !devices\?\.ok\}/g) ?? []).length, 2);
  assert.match(ui, /needsReconfirmation=\{engineNeedsReconfirmation\}/);
  assert.match(ui, /locked=\{meetingResourcesLocked\}/);
  assert.match(ui, /disabled=\{meetingResourcesLocked \|\| setupBusy \|\| deviceSaving\}/);
});

test("settings sanitizers keep product enum-like values bounded", () => {
  assert.match(rust, /"off" => "off"/);
  assert.match(rust, /"deferred" => "deferred"/);
  assert.match(rust, /"completed" => "completed"/);
});

test("P19 Settings optimistic concurrency blocks stale non-engine DTOs before the native writer", () => {
  const native = readFileSync(new URL("../../src-tauri/src/commands/settings.rs", import.meta.url), "utf8");
  const mutations = readFileSync(new URL("../../src-tauri/src/commands/application_runtime/mutations.rs", import.meta.url), "utf8");
  const bridge = readFileSync(new URL("../../src/app/bridge/runtimeApi.ts", import.meta.url), "utf8");
  const first = readFileSync(new URL("../../src/pages/FirstSetup.svelte", import.meta.url), "utf8");
  const noise = readFileSync(new URL("../../src/components/settings/MeetingNoiseSuppression.svelte", import.meta.url), "utf8");
  const meeting = readFileSync(new URL("../../src/pages/Meeting.svelte", import.meta.url), "utf8");

  assert.match(rust, /pub struct RuntimeSettings \{/);
  assert.match(rust, /#\[derive\(Debug, Clone, Serialize, Deserialize, PartialEq, Eq\)\]/);
  assert.match(native, /pub fn save_runtime_settings\(\s*settings: RuntimeSettings,\s*expected_settings: RuntimeSettings,/);
  const fn = native.slice(native.indexOf("pub fn save_runtime_settings("), native.indexOf("pub fn confirm_unverified_translation_engine("));
  const nativeRead = fn.indexOf("let (current, admission) = engine::runtime_settings::load_settings_with_admission()");
  const staleGuard = fn.indexOf("else if current != expected");
  const actualSave = fn.indexOf("persist_runtime_settings(candidate)");
  assert.ok(nativeRead >= 0 && staleGuard > nativeRead && actualSave > staleGuard);
  assert.match(native, /fn stale_full_settings_snapshots_are_detected_across_non_engine_fields/);
  assert.match(mutations, /expected_settings: crate::engine::settings::RuntimeSettings/);
  assert.match(mutations, /settings::save_runtime_settings\(settings, expected_settings\)/);
  assert.match(bridge, /async saveSettings\(settings: RuntimeSettings, expectedSettings: RuntimeSettings\)/);
  assert.match(bridge, /"save_product_settings",\s*\{ settings, expectedSettings \}/);
  assert.match(first, /const expected = cloneSettings\(settings\)/);
  assert.match(first, /await runtimeApi.saveSettings\(candidate, expected\)/);
  assert.match(noise, /const expected = cloneSettings\(settings\)/);
  assert.match(noise, /await runtimeApi.saveSettings\(candidate, expected\)/);
  assert.match(meeting, /const expected = \{[\s\S]*?\.\.\.snapshot\.settings/);
  assert.match(meeting, /await runtimeApi.saveSettings\(settings, expected\)/);
});

test("settings admission and preferences come from the same fresh locked observation", () => {
  const snapshot = readFileSync(new URL("../../src-tauri/src/commands/application_runtime/snapshot.rs", import.meta.url), "utf8");
  const preflight = readFileSync(new URL("../../src-tauri/src/commands/meeting_session/preflight.rs", import.meta.url), "utf8");
  const audio = readFileSync(new URL("../../src-tauri/src/commands/audio.rs", import.meta.url), "utf8");
  assert.match(rust, /fn load_with_admission\(path: &Path\)[\s\S]*?settings_io_gate\(\)\.lock\(\)/);
  assert.match(rust, /return \(Self::default\(\), MeetingEngineAdmission::Unverified\)/);
  assert.match(rust, /\(Self::default\(\), missing_settings_admission\(path\)\)/);
  assert.match(rust, /fn combined_settings_observation_preserves_strict_admission_and_recovery/);
  assert.equal((snapshot.match(/load_settings_with_admission\(\)/g) ?? []).length, 1);
  assert.equal((snapshot.match(/get_helper_bridge_status\(\)/g) ?? []).length, 1);
  assert.equal((snapshot.match(/get_input_status\(&settings\)/g) ?? []).length, 1);
  assert.match(snapshot, /get_meeting_session_status_from_observations\(\s*&native_input, admission, &helper,/);
  assert.match(preflight, /build_preflight_from_observations\(input, admission, Some\(helper\), get_virtual_mic_route_selection\(\)\)/);
  assert.match(preflight, /Some\(helper\) => helper/);
  assert.match(preflight, /preflight_for_report\(&report, build_preflight\)/);
  assert.match(audio, /get_input_status\(settings: &engine::settings::RuntimeSettings\)/);
  assert.match(audio, /inspect_input_device\(settings.audio.input_device_id.as_deref\(\)\)/);
});

test("noise suppression does not substitute a requested setting for missing native readback", () => {
  const noise = readFileSync(new URL("../../src/components/settings/MeetingNoiseSuppression.svelte", import.meta.url), "utf8");
  assert.doesNotMatch(noise, /loadSettings\(\)\)\s*\?\?\s*candidate/);
  assert.match(noise, /const saved = await runtimeApi\.loadSettings\(\);\s*if \(!saved\)/);
  assert.match(noise, /disabled=\{locked \|\| saving \|\| unverified\}/);
  assert.match(noise, /Check setting/);
});
