import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const rust = new URL("../../src-tauri/src/", import.meta.url);
const frontend = new URL("../../src/", import.meta.url);
const rustSource = (path: string): string => readFileSync(new URL(path, rust), "utf8");
const uiSource = (path: string): string => readFileSync(new URL(path, frontend), "utf8");

const settings = rustSource("engine/settings.rs");
const settingsRuntime = rustSource("engine/runtime_settings.rs");
const engineModule = rustSource("engine/mod.rs");
const persistence = rustSource("commands/settings.rs");
const mutations = rustSource("commands/application_runtime/mutations.rs");
const tauriRegistry = rustSource("commands/registry.rs");
const meeting = rustSource("commands/meeting_session.rs");
const nativeMeetingStart = rustSource("commands/runtime.rs");
const nativeIntents = rustSource("commands/application_runtime/intents.rs");
const incoming = rustSource("commands/meeting_session/incoming_pipeline.rs");
const preflight = rustSource("commands/meeting_session/preflight.rs");
const consumer = rustSource("commands/meeting_session/consumer_runtime.rs");
const outbound = rustSource("commands/meeting_session/outbound_pipeline.rs");
const committed = rustSource("commands/meeting_session/committed_turns.rs");
const playback = rustSource("commands/meeting_session/playback_runtime.rs");
const lifecycle = rustSource("commands/meeting_session/lifecycle.rs");
const switching = rustSource("commands/meeting_session/audio_source.rs");
const types = uiSource("app/shared/types.ts");
const state = uiSource("app/shared/state.ts");
const selector = uiSource("components/settings/MeetingTranslationEngine.svelte");
const page = uiSource("pages/Settings.svelte");
const meetingPage = uiSource("pages/Meeting.svelte");
const quickAccess = uiSource("pages/QuickAccess.svelte");
const boot = uiSource("App.svelte");
const facade = uiSource("app/bridge/runtimeProductFacade.ts");
const readiness = uiSource("app/bridge/productReadinessState.ts");
const setupFacade = uiSource("app/bridge/productSetupFacade.ts");
const runtimeBridge = uiSource("app/bridge/runtimeApi.ts");
const firstSetup = uiSource("pages/FirstSetup.svelte");

test("engine selection is one strict, persisted Rust and TypeScript preference", () => {
  assert.match(settings, /CURRENT_SCHEMA_VERSION: u32 = 14/);
  assert.match(settings, /pub translation_engine: String/);
  assert.match(settings, /translation_engine: default_translation_engine\(\)/);
  assert.match(settings, /sanitize_translation_engine\(&self\.translation_engine\)/);
  assert.match(settings, /"codex" => "codex"\.to_string\(\)/);
  assert.match(settings, /_ => "local"\.to_string\(\)/);
  assert.match(types, /translation_engine: "local" \| "codex"/);
  assert.match(state, /translation_engine: "local"/);
  assert.match(state, /translation_engine: value\.translation_engine/);
});

test("engine cannot change during an owned Meeting or pending Retry Stop", () => {
  assert.match(persistence, /fn engine_preference_changed/);
  assert.match(persistence, /else if engine_preference_changed\(&current, &candidate\)/);
  const selection = persistence.slice(
    persistence.indexOf("pub fn select_translation_engine("),
    persistence.indexOf("pub fn select_audio_device("),
  );
  assert.match(selection, /if runtime_session_owns_audio_resources\(\)/);
  assert.match(selection, /audio_resource_lock_message\("changing the translation engine"\)/);
});

test("Codex preflight has no fake Local readiness or local helper probe", () => {
  const guard = preflight.indexOf('!super::local_translated_route_for_admission(admission)');
  const probe = preflight.indexOf("fresh_helper = get_helper_bridge_status();");
  assert.ok(guard >= 0 && probe > guard, "Codex branch must precede the Local worker probe");
  assert.match(preflight, /meeting_session:codex_voice_not_admitted/);
  assert.match(preflight, /meeting_session:settings_unverified/);
  assert.match(preflight, /start_eligible: false/);
  assert.match(preflight, /ready_for_start: false/);
  assert.match(preflight, /provider_ready: false/);
  assert.match(preflight, /models_ready: false/);
});

test("all Start and Original-to-TranslateIT paths reject unverified Codex before local models", () => {
  const start = lifecycle.slice(lifecycle.indexOf("fn start_meeting_impl("));
  const guard = start.indexOf('!super::local_translated_route_for_admission(admission)');
  const helperRecovery = start.indexOf('recover_helper_after_meeting_stop_if_needed()');
  assert.ok(guard >= 0 && helperRecovery > guard, "must block before local helper recovery");
  assert.match(start, /codex_voice_not_admitted/);

  const source = switching.slice(switching.indexOf("pub(super) fn set_source("));
  const switchGuard = source.indexOf('!super::local_translated_meeting_route_admitted()');
  const helperStatus = source.indexOf("let mut helper = get_helper_bridge_status();");
  assert.ok(switchGuard >= 0 && helperStatus > switchGuard, "source switch must block before loading MiLMMT");
  assert.match(source, /Original Microphone stays active/);
  assert.doesNotMatch(tauriRegistry, /codex_gateway::/);
});

test("P11 uses one Meeting-local engine admission gate, never a Codex diagnostic flag", () => {
  assert.match(meeting, /fn local_translated_route_for_admission\(/);
  assert.match(meeting, /admission == crate::engine::settings::MeetingEngineAdmission::Local/);
  assert.match(meeting, /fn local_translated_meeting_route_admitted\(\) -> bool/);
  assert.match(meeting, /crate::engine::meeting_engine_admission\(\)/);
  assert.match(meeting, /fn only_the_installed_local_translation_route_can_run_existing_ai_pipeline/);
  assert.match(preflight, /super::local_translated_route_for_admission\(admission\)/);
  assert.doesNotMatch(preflight, /codex_gateway::|connect_codex_gateway\(/);
  assert.match(lifecycle, /super::local_translated_route_for_admission\(admission\)/);
  assert.doesNotMatch(lifecycle, /codex_gateway::|connect_codex_gateway\(/);
  for (const owner of [switching, consumer, outbound, committed, playback]) {
    assert.match(owner, /super::local_translated_meeting_route_admitted\(\)/);
    assert.doesNotMatch(owner, /codex_gateway::|connect_codex_gateway\(/);
  }
  assert.match(lifecycle, /if !original_requested \{[\s\S]*?let admission = crate::engine::meeting_engine_admission\(\);\s*if !super::local_translated_route_for_admission\(admission\)/);
  assert.match(preflight, /meeting_session:codex_voice_not_admitted/);
  assert.match(switching, /Original Microphone stays active/);
});

test("P11 protects worker, final transcript and native playback without a second TTS owner", () => {
  const consumerGuard = consumer.indexOf("fn start_or_reuse_meeting_outbound_consumer(");
  const consumerSpawn = consumer.indexOf('.name("translateit-meeting-outbound"', consumerGuard);
  const admission = consumer.indexOf("!super::local_translated_meeting_route_admitted()", consumerGuard);
  assert.ok(consumerGuard >= 0 && admission > consumerGuard && consumerSpawn > admission);
  assert.match(consumer, /meeting_outbound:codex_voice_not_admitted/);

  const pcmStart = outbound.indexOf("pub(super) fn process_outbound_pcm(");
  const transcriptStart = outbound.indexOf("fn process_outbound_transcript(", pcmStart);
  assert.ok(pcmStart >= 0 && transcriptStart > pcmStart);
  const pcm = outbound.slice(pcmStart, transcriptStart);
  const asrGuard = pcm.indexOf("!super::local_translated_meeting_route_admitted()");
  const asr = pcm.indexOf("send_helper_worker_pcm_task(");
  assert.ok(asrGuard >= 0 && asr > asrGuard);
  const pipeline = outbound.slice(transcriptStart);
  for (const dispatch of ["let translation = send_helper_meeting_translation(", "let (tts, native_pcm) = synthesize_meeting_voice("]) {
    const call = pipeline.indexOf(dispatch);
    const guard = pipeline.lastIndexOf("!super::local_translated_meeting_route_admitted()", call);
    assert.ok(call >= 0 && guard >= 0 && call > guard, dispatch);
  }
  assert.ok(pipeline.indexOf("let (tts, native_pcm) = synthesize_meeting_voice(") >
    pipeline.indexOf("let translation = send_helper_meeting_translation("));
  assert.match(outbound, /state: "engine_not_admitted"/);
  assert.match(outbound, /"meeting_outbound:codex_voice_not_admitted"/);

  for (const mutation of [
    "pub(super) fn commit_meeting_turn(",
    "pub(super) fn finish_meeting_turn_translation(",
    "pub(super) fn begin_committed_playback(",
    "pub(super) fn update_committed_turn_delivery_state(",
  ]) {
    const start = committed.indexOf(mutation);
    assert.ok(start >= 0, mutation);
    assert.match(committed.slice(start, start + 950), /!super::local_translated_meeting_route_admitted\(\)/);
  }
  assert.match(committed, /delivery_state != "interrupted" && !super::local_translated_meeting_route_admitted\(\)/);
  assert.match(playback, /"meeting_playback:codex_voice_not_admitted"/);
  const delivery = playback.indexOf("let route = deliver_meeting_output_native_pcm_for_source(");
  const playbackGuard = playback.lastIndexOf("!super::local_translated_meeting_route_admitted()", delivery);
  const claim = playback.indexOf("if !begin_committed_playback(");
  assert.ok(claim >= 0 && playbackGuard > claim && delivery > playbackGuard);
  assert.match(playback, /std::mem::take\(&mut job\.audio\)/);
  assert.doesNotMatch(consumer, /codex_gateway::/);
});

test("startup does not warm the local AI worker for a selected Codex engine", () => {
  const policy = facade.slice(facade.indexOf("export function shouldBootstrapLocalRuntime("), facade.indexOf("export async function prepareLocalRuntime("));
  assert.match(policy, /snapshot\?\.settings\.translation_engine === "local"\s*&& snapshot\.settings\.meeting_setup_state !== "new"\s*&& snapshot\.helper\?\.state === "not_started"/);
  assert.match(boot, /shouldBootstrapLocalRuntime\(initialSnapshot\)\s*&& shouldBootstrapLocalRuntime\(applicationController\.read\(\)\.snapshot\)/);
  assert.match(boot, /await prepareLocalRuntime\(applicationController\.read\(\)\.applicationRevision\)/);
  assert.match(facade, /if \(shouldBootstrapLocalRuntime\(application\)\) \{\s*application = \(await prepareLocalRuntime\(application\.revision\)\)\.snapshot;/);
  assert.match(readiness, /meeting_session:codex_voice_not_admitted/);
  assert.match(readiness, /meeting_session:settings_unverified/);
  assert.match(readiness, /Select Local in Settings to start offline translation/);
});

test("Settings offers only explicit Local recovery for retired Codex or unverified preferences", () => {
  assert.match(page, /<MeetingTranslationEngine/);
  assert.doesNotMatch(selector, /<select|<option/);
  assert.match(selector, /needsReconfirmation \|\| settings\.translation_engine === "codex"/);
  assert.match(selector, /Switch to Local/);
  assert.match(selector, /runtimeApi\.selectTranslationEngine\(engine, settings\.translation_engine\)/);
  assert.match(selector, /runtimeApi\.loadSettings\(\)/);
  assert.match(selector, /disabled=\{locked \|\| saving\}/);
  assert.match(persistence, /fn retired_engine_cannot_be_selected_or_confirmed/);
  for (const owner of ["confirm_unverified_translation_engine_inner", "select_translation_engine_inner"]) {
    const body = persistence.slice(persistence.indexOf("fn " + owner + "("));
    const reject = body.indexOf('if engine != "local"');
    const lock = body.indexOf("try_settings_mutation_guard()");
    assert.ok(reject >= 0 && lock > reject);
  }
});

test("P12 checks the persisted engine within canonical Start before binding a native route", () => {
  assert.match(meeting, /pub\(super\) fn local_translated_meeting_route_admitted\(\) -> bool/);
  const start = lifecycle.slice(lifecycle.indexOf("fn start_meeting_impl("), lifecycle.indexOf("pub(super) fn stop_meeting_translation_impl("));
  const guard = start.indexOf("!super::local_translated_route_for_admission(admission)");
  const route = start.indexOf("build_preflight_with_route()");
  const claim = start.indexOf("begin_application_meeting_session()");
  const bind = start.indexOf("bind_observed_virtual_mic_route_to_generation(generation, &prepared_route)");
  assert.ok(guard >= 0 && route > guard && claim > route && bind > claim);
  assert.match(start.slice(guard, route), /return blocked_result\(/);
  assert.doesNotMatch(nativeMeetingStart, /prepare_current_virtual_mic_route_for_meeting|clear_prepared_virtual_mic_route_selection/);
});

test("P12 guards alternate native setup intents from hidden Local worker bootstrap", () => {
  assert.match(nativeIntents, /fn require_local_outbound_setup\(\) -> Result<\(\), IntentOutcome>/);
  assert.match(nativeIntents, /meeting_session::local_translated_route_for_admission\(admission\)/);
  assert.match(nativeIntents, /"engine_not_admitted"/);
  const check = nativeIntents.slice(
    nativeIntents.indexOf('"check_readiness" => {'),
    nativeIntents.indexOf('"ensure_runtime_ready" =>'),
  );
  assert.ok(check.indexOf("require_local_outbound_setup()") >= 0);
  assert.ok(check.indexOf("require_local_outbound_setup()") < check.indexOf("runtime::verify_required_outbound_ai_readiness()"));
  const ensure = nativeIntents.slice(
    nativeIntents.indexOf("fn ensure_runtime_ready()"),
    nativeIntents.indexOf("fn retry_blocked_worker()"),
  );
  assert.ok(ensure.indexOf("require_local_outbound_setup()") >= 0);
  assert.ok(ensure.indexOf("require_local_outbound_setup()") < ensure.indexOf("helper_bridge::start_helper_bridge()"));
  const repair = nativeIntents.slice(nativeIntents.indexOf("fn fix_setup()"));
  assert.ok(repair.indexOf("require_local_outbound_setup()") >= 0);
  assert.ok(repair.indexOf("require_local_outbound_setup()") < repair.indexOf("runtime::verify_required_outbound_ai_readiness()"));
  assert.doesNotMatch(repair, /helper_bridge::get_helper_bridge_status\(\)|helper_bridge::start_helper_bridge\(\)/);
  const readiness = nativeMeetingStart.slice(
    nativeMeetingStart.indexOf("pub fn verify_required_outbound_ai_readiness()"),
    nativeMeetingStart.indexOf("fn admit_meeting_start()"),
  );
  assert.ok(readiness.indexOf("runtime_state.has_active_session") < readiness.indexOf("helper_bridge::start_helper_bridge()"));
  assert.match(readiness, /functional_readiness_check_helper_not_ready/);
  assert.match(repair, /readiness\.runtime_claim == "functional_readiness_check_helper_not_ready"/);
  assert.match(repair, /"helper_unavailable"/);
  // Explicit worker recovery remains a distinct user action; it is not a
  // Codex Meeting fallback or an automatic bootstrap.
  assert.match(nativeIntents, /"retry_blocked_worker" => retry_blocked_worker\(\)/);
});

test("P12 preserves Original Microphone and limits incoming AI to the admitted Local engine", () => {
  assert.match(lifecycle, /if !original_requested \{[\s\S]*?let admission = crate::engine::meeting_engine_admission\(\);\s*if !super::local_translated_route_for_admission\(admission\)/);
  assert.match(lifecycle, /let eligible = if original_requested \{\s*preflight\.microphone_ready && preflight\.meeting_route_ready\s*&& !transient_stop_cleanup_pending\(\)\s*\} else \{\s*preflight\.start_eligible\s*\}/);
  assert.match(meetingPage, /currentSource === "original" && !meeting.hasSession/);
  assert.match(quickAccess, /choice === "original" \|\| meeting.preflight.start_eligible/);
  for (const [owner, dispatchName] of [
    ["process_incoming_pcm_with_direction", "send_helper_worker_pcm_task("],
    ["translate_and_commit_incoming_transcript", "send_helper_meeting_translation("],
  ]) {
    const start = incoming.indexOf(`fn ${owner}(`);
    const guard = incoming.indexOf("!super::local_translated_meeting_route_admitted()", start);
    const dispatch = incoming.indexOf(dispatchName, start);
    assert.ok(start >= 0 && guard > start && dispatch > guard, `${dispatchName} requires Local admission`);
  }
  // First ASR checks one combined settings/admission receipt; deferred
  // ASR retains its captured direction and separately rechecks admission.
  const asr = incoming.slice(incoming.indexOf("fn process_incoming_pcm_with_direction("), incoming.indexOf("let (asr, deferred_utterance) = send_helper_worker_pcm_task("));
  assert.match(asr, /let \(settings, admission\) = load_settings_with_admission\(\);\s*if !super::local_translated_route_for_admission\(admission\)/);
  assert.match(asr, /Some\(direction\) => \{\s*if !super::local_translated_meeting_route_admitted\(\)/);
  assert.match(committed, /if lane == "you" && !super::local_translated_meeting_route_admitted\(\)/);
  assert.match(incoming, /session_id, event_sequence, None, utterance_id, "incoming"/);
});

test("P13 preserves the native Codex blocker through First Setup readiness notices", () => {
  const source = setupFacade.slice(
    setupFacade.indexOf('if (action === "check-readiness")'),
    setupFacade.indexOf('const result = await runtimeApi.verifyModels()'),
  );
  assert.match(source, /dispatchIntent\("check_readiness"\)/);
  assert.match(source, /result\?\.ok/);
  assert.match(source, /compact\(\s*result\?\.message,/);
  const refresh = firstSetup.slice(
    firstSetup.indexOf("async function refreshReadiness()"),
    firstSetup.indexOf("async function selectBuiltin("),
  );
  assert.match(refresh, /const readinessMessage = step === 4/);
  assert.match(refresh, /readinessMessage && readinessMessage !== "TranslateIT is ready\."/);
  assert.match(refresh, /meetingVoiceReady && snapshot\?\.readiness\.meetingReady/);
});

test("P14 admits Local only from verified persisted settings or a clean first install", () => {
  assert.match(settings, /pub enum MeetingEngineAdmission/);
  assert.match(settings, /pub fn meeting_engine_admission\(path: &Path\)/);
  assert.match(settings, /MAX_SETTINGS_FILE_BYTES/);
  assert.match(settings, /file\.take\(MAX_SETTINGS_FILE_BYTES as u64 \+ 1\)/);
  assert.match(settings, /read_to_end\(&mut bytes\)/);
  assert.match(settings, /let legacy_without_engine/);
  assert.match(settings, /None if legacy_without_engine =>/);
  assert.match(settings, /backup\.as_path\(\), temporary\.as_path\(\)/);
  assert.match(settings, /\.all\(\|path\| is_verified_missing\(path\)\)/);
  assert.match(settings, /fn meeting_admission_distinguishes_fresh_install_and_damaged_saved_engine/);
  assert.match(settingsRuntime, /RuntimeSettings::meeting_engine_admission\(&settings_path\(\)\)/);
  assert.match(engineModule, /meeting_engine_admission/);
  assert.doesNotMatch(meeting, /load_settings\(\)\.translation_engine/);
});

test("P14 serialized settings saves cannot race canonical Meeting Start or silently reset Codex", () => {
  assert.match(settings, /static SETTINGS_IO_GATE/);
  assert.match(settings, /pub fn save_pretty\(&self, path: &Path\)[\s\S]*settings_io_gate\(\)\.lock\(\)/);
  assert.match(lifecycle, /pub\(super\) fn try_settings_mutation_guard\(/);
  assert.match(meeting, /lifecycle::try_settings_mutation_guard\(\)/);
  const save = persistence.slice(persistence.indexOf("pub fn save_runtime_settings("));
  const guardIndex = save.indexOf("super::meeting_session::try_settings_mutation_guard()");
  const settingsRead = save.indexOf("let (current, admission) = engine::runtime_settings::load_settings_with_admission();");
  assert.ok(guardIndex >= 0 && guardIndex < settingsRead);
  assert.match(save, /let unverified_engine = admission == MeetingEngineAdmission::Unverified/);
  assert.match(save, /let result = if unverified_engine/);
  const device = persistence.slice(persistence.indexOf("pub fn select_audio_device("));
  assert.match(device, /settings_engine_unverified/);
  assert.match(device, /let _meeting_transition = match super::meeting_session::try_settings_mutation_guard\(\)/);
  assert.match(device, /let \(current, admission\) = engine::runtime_settings::load_settings_with_admission\(\);\s*if admission == MeetingEngineAdmission::Unverified/);
  assert.match(device, /if runtime_session_owns_audio_resources\(\)/);
  const startup = lifecycle.slice(lifecycle.indexOf("fn start_meeting_impl("), lifecycle.indexOf("pub(super) fn stop_meeting_translation_impl("));
  const guard = startup.slice(startup.indexOf("if !original_requested {"), startup.indexOf("recover_helper_after_meeting_stop_if_needed()"));
  const setup = nativeIntents.slice(nativeIntents.indexOf("fn require_local_outbound_setup("), nativeIntents.indexOf("pub fn dispatch("));
  for (const decision of [guard, setup]) {
    assert.equal((decision.match(/crate::engine::meeting_engine_admission\(\)/g) ?? []).length, 1);
    assert.match(decision, /admission == crate::engine::settings::MeetingEngineAdmission::Unverified/);
  }
  assert.doesNotMatch(meeting + lifecycle + nativeIntents, /translated_route_settings_unverified/);
  assert.match(preflight, /meeting_session:settings_unverified/);
  assert.match(lifecycle, /"settings_unverified"/);
  assert.match(nativeIntents, /"settings_unverified"/);
  assert.match(readiness, /settingsUnverified/);
  assert.match(selector, /needsReconfirmation = false/);
  assert.match(selector, /settings\.translation_engine === engine && !needsReconfirmation/);
  assert.match(selector, /Reconfirm Local engine/);
  assert.match(selector, /chooseEngine\("local"\)/);
  assert.match(page, /needsReconfirmation=\{snapshot\.meetingSession\?\.preflight\?\.blockers\?\.includes\("meeting_session:settings_unverified"\) === true\}/);
});

test("P15 prevents First Setup from persisting tolerant Local defaults before engine recovery", () => {
  assert.match(boot, /\{:else if setupRequired\}[\s\S]*<FirstSetup/);
  const init = firstSetup.slice(
    firstSetup.indexOf("async function initialize()"),
    firstSetup.indexOf("async function confirmEngineSelection("),
  );
  const snapshotRead = init.indexOf("await refreshSnapshot()");
  const laterStep = init.indexOf("if (step > 1)");
  assert.ok(snapshotRead >= 0 && laterStep > snapshotRead,
    "first setup must read native engine truth on Step 1 before enabling navigation");
  assert.match(init, /if \(checkingSetup\) return/);

  const persist = firstSetup.slice(
    firstSetup.indexOf("async function persistSetupFact("),
    firstSetup.indexOf("async function advance("),
  );
  const guard = persist.indexOf("if (snapshot === null || engineRecoveryRequired)");
  const expected = persist.indexOf("const expected = cloneSettings(settings)");
  const write = persist.indexOf("await runtimeApi.saveSettings(candidate, expected)");
  assert.ok(guard >= 0 && expected > guard && write > expected,
    "ordinary Continue/Defer must not silently overwrite an unverified persisted engine");

  assert.match(firstSetup, /snapshot\?\.meetingSession\?\.preflight\?\.blockers\?\.includes\("meeting_session:settings_unverified"\)/);
  assert.match(firstSetup, /\{:else if engineRecoveryRequired\}[\s\S]*<MeetingTranslationEngine/);
  assert.match(firstSetup, /needsReconfirmation=\{engineSettingsUnverified\}/);
  assert.match(firstSetup, /onSettingsChange=\{confirmEngineSelection\}/);
  assert.match(firstSetup, /async function confirmEngineSelection\([\s\S]*await refreshSnapshot\(\)/);
  assert.match(firstSetup, /Check setup status/);
  assert.match(firstSetup, /disabled=\{busy \|\| checkingSetup\}/);
  assert.match(firstSetup, /<SetupNavigation/);
});

test("P16 generic Settings saves cannot silently recover an Unverified engine", () => {
  const save = persistence.slice(
    persistence.indexOf("pub fn save_runtime_settings("),
    persistence.indexOf("pub fn confirm_unverified_translation_engine("),
  );
  const admission = save.indexOf("let unverified_engine = admission == MeetingEngineAdmission::Unverified");
  const stop = save.indexOf("let result = if unverified_engine");
  const persist = save.indexOf("persist_runtime_settings(candidate)");
  assert.ok(admission >= 0 && stop > admission && persist > stop,
    "ordinary full-settings save must reject unknown engine admission before the writer");
  assert.match(save, /Confirm Local explicitly before saving other Settings/);
  assert.doesNotMatch(save, /confirm_unverified_translation_engine_inner/);
});

test("P16 explicit engine confirmation is narrow, native and reuses one Settings owner", () => {
  const native = persistence.slice(
    persistence.indexOf("pub fn confirm_unverified_translation_engine("),
    persistence.indexOf("pub fn select_translation_engine("),
  );
  assert.match(persistence, /fn explicit_engine_choice\(engine: &str\)/);
  assert.match(persistence, /"local" => Some\(MeetingEngineAdmission::Local\)/);
  assert.match(persistence, /"codex" => Some\(MeetingEngineAdmission::Codex\)/);
  assert.match(persistence, /fn persisted_engine_identity_accepts_only_literal_local_or_codex/);
  assert.match(native, /super::meeting_session::try_settings_mutation_guard\(\)/);
  assert.match(native, /if runtime_session_owns_audio_resources\(\)/);
  const verifyBeforeSave = native.indexOf("engine::meeting_engine_admission() != MeetingEngineAdmission::Unverified");
  const write = native.indexOf("RuntimeSettings::recover_unverified_engine(&settings_path, expected)");
  assert.ok(verifyBeforeSave >= 0 && write > verifyBeforeSave);
  assert.match(settings, /pub fn recover_unverified_engine\(/);
  assert.match(settings, /if meeting_engine_admission_locked\(path, &mut guard\) != MeetingEngineAdmission::Unverified/);
  assert.match(settings, /save_settings_locked\(&settings, path\)\?/);
  assert.match(settings, /if read_settings_file\(path\)\.map\(\|settings\| persisted_engine\(&settings\)\) != Some\(chosen\)/);
  assert.doesNotMatch(native, /save_runtime_settings\(settings\)/);
  assert.match(mutations, /#\[tauri::command\]\s*pub fn confirm_unverified_translation_engine\(/);
  assert.match(mutations, /settings::confirm_unverified_translation_engine\(engine\)/);
  assert.match(tauriRegistry, /application_runtime::mutations::confirm_unverified_translation_engine/);
});

test("P16 Settings and First Setup share explicit native recovery without broad settings payload", () => {
  assert.match(runtimeBridge, /async confirmUnverifiedTranslationEngine\(engine: "local"\)/);
  assert.match(runtimeBridge, /"confirm_unverified_translation_engine",\s*\{ engine \}/);
  const choose = selector.slice(
    selector.indexOf("async function chooseEngine("),
    selector.indexOf("</script>"),
  );
  assert.match(choose, /const saved = needsReconfirmation\s*\? await runtimeApi.confirmUnverifiedTranslationEngine\(engine\)/);
  assert.match(choose, /: await runtimeApi.selectTranslationEngine\(engine, settings\.translation_engine\)/);
  assert.match(choose, /const confirmed = await runtimeApi.loadSettings\(\)/);
  assert.match(firstSetup, /<MeetingTranslationEngine[\s\S]*needsReconfirmation=\{engineSettingsUnverified\}/);
  assert.match(page, /<MeetingTranslationEngine[\s\S]*needsReconfirmation=\{snapshot.meetingSession/);
  assert.doesNotMatch(runtimeBridge.slice(runtimeBridge.indexOf("async confirmUnverifiedTranslationEngine")), /\{ settings, engine \}/);
});

test("P17 recovery preserves validated non-engine settings under the same IO lock", () => {
  const recover = settings.slice(
    settings.indexOf("pub fn recover_unverified_engine("),
    settings.indexOf("pub fn save_pretty(", settings.indexOf("pub fn recover_unverified_engine(")),
  );
  assert.match(recover, /let mut guard = settings_io_gate\(\)\.lock\(\)/);
  const verify = recover.indexOf("meeting_engine_admission_locked(path, &mut guard) != MeetingEngineAdmission::Unverified");
  const salvage = recover.indexOf("recoverable_settings_with_engine(path, engine)");
  const saved = recover.indexOf("save_settings_locked(&settings, path)?");
  const verified = recover.indexOf("read_settings_file(path).map(|settings| persisted_engine(&settings))");
  assert.ok(verify >= 0 && salvage > verify && saved > salvage && verified > saved);
  assert.match(settings, /fn read_settings_value\(path: &Path\)/);
  assert.match(settings, /fn recoverable_settings_with_engine\(path: &Path, engine: &str\)/);
  assert.match(settings, /serde_json::from_value::<RuntimeSettings>\(serde_json::Value::Object\(object\)\)/);
  assert.match(settings, /fn explicit_recovery_keeps_valid_preferences_when_only_engine_is_invalid/);
  assert.match(settings, /fn explicit_recovery_uses_recoverable_backup_then_requires_primary_receipt/);
  assert.match(settings, /fn replace_previous_settings_backup\(primary: &Path, backup: &Path\)/);
  assert.match(settings, /if path.exists\(\) && replace_previous_settings_backup\(path, &backup_path\)/);
  assert.match(settings, /fn atomic_settings_backup_keeps_parseable_recovery_on_invalid_primary/);
  assert.doesNotMatch(recover, /fs::read_to_string/);
});

test("P17 engine changes are compare-and-set, not stale full-settings overwrite", () => {
  const generic = persistence.slice(
    persistence.indexOf("pub fn save_runtime_settings("),
    persistence.indexOf("pub fn confirm_unverified_translation_engine("),
  );
  assert.match(generic, /else if engine_preference_changed\(&current, &candidate\)/);
  assert.match(generic, /Use the explicit translation engine selection control/);
  const native = persistence.slice(
    persistence.indexOf("pub fn select_translation_engine("),
    persistence.indexOf("pub fn select_audio_device("),
  );
  assert.match(native, /fn select_translation_engine_inner\(engine: &str, expected_current_engine: &str\)/);
  assert.match(native, /super::meeting_session::try_settings_mutation_guard\(\)/);
  assert.match(native, /if runtime_session_owns_audio_resources\(\)/);
  assert.match(native, /if engine::meeting_engine_admission\(\) != expected/);
  assert.match(native, /if current.translation_engine != expected_current_engine/);
  assert.match(native, /current.translation_engine = engine.to_string\(\)/);
  assert.match(native, /persist_runtime_settings\(current\)/);
  assert.match(native, /engine::meeting_engine_admission\(\) != chosen/);
  assert.match(mutations, /pub fn select_translation_engine\(/);
  assert.match(mutations, /settings::select_translation_engine\(engine, expected_current_engine\)/);
  assert.match(tauriRegistry, /application_runtime::mutations::select_translation_engine/);
  assert.match(runtimeBridge, /async selectTranslationEngine\(/);
  assert.match(runtimeBridge, /"select_translation_engine",\s*\{ engine, expectedCurrentEngine \}/);
  assert.match(selector, /runtimeApi\.selectTranslationEngine\(engine, settings.translation_engine\)/);
  assert.doesNotMatch(selector, /await runtimeApi.saveSettings\(candidate\)/);
});

test("P18 recovery returns to the saved setup state after native verification", () => {
  const confirm = firstSetup.slice(
    firstSetup.indexOf("async function confirmEngineSelection("),
    firstSetup.indexOf("async function persistSetupFact("),
  );
  const read = confirm.indexOf("await refreshSnapshot()");
  const verified = confirm.indexOf('snapshot.meetingSession.preflight.blockers.includes("meeting_session:settings_unverified")');
  const restored = confirm.indexOf("const restored = cloneSettings(snapshot.settings)");
  const leave = confirm.indexOf('if (restored.meeting_setup_state !== "new")');
  const exit = confirm.indexOf("await onComplete(restored)");
  const resume = confirm.indexOf("step = setupCheckpoint(restored.meeting_setup_checkpoint)");
  assert.ok(read >= 0 && verified > read && restored > verified && leave > restored);
  assert.ok(exit > leave && resume > exit,
    "completed or deferred setup must resume the existing app without another wizard save");
  assert.match(confirm, /safeSetupResumeStep\(step,/);
  assert.match(confirm, /if \(step === 2\) await refreshDevices\(\)/);
  assert.doesNotMatch(confirm, /runtimeApi.saveSettings\(/);
  assert.match(boot, /async function finishFirstSetup\(/);
});

test("P18 broad Settings saves cannot silently rebind devices or mutate Live Meeting state", () => {
  const generic = persistence.slice(
    persistence.indexOf("pub fn save_runtime_settings("),
    persistence.indexOf("pub fn confirm_unverified_translation_engine("),
  );
  const admission = generic.indexOf("let result = if unverified_engine");
  const deviceGuard = generic.indexOf("else if audio_preferences_changed(&current, &candidate)");
  const engineGuard = generic.indexOf("else if engine_preference_changed(&current, &candidate)");
  const meetingGuard = generic.indexOf("else if resources_owned && meeting_sensitive_settings_changed(&current, &candidate)");
  const write = generic.indexOf("persist_runtime_settings(candidate)");
  assert.ok(admission >= 0 && deviceGuard > admission && engineGuard > deviceGuard);
  assert.ok(meetingGuard > engineGuard && write > meetingGuard);
  assert.match(generic, /Use the dedicated microphone or Meeting Sound device selection/);
  assert.match(generic, /audio_resource_lock_message\("changing Meeting preferences"\)/);
  assert.match(persistence, /fn meeting_sensitive_settings_changed\(/);
  for (const field of [
    "meeting_listen_source_language",
    "meeting_listen_target_language",
    "meeting_setup_state",
    "meeting_setup_checkpoint",
    "audio.noise_suppression",
  ]) {
    assert.ok(persistence.includes("current." + field + " != candidate." + field), field);
  }
  assert.match(persistence, /fn meeting_sensitive_preferences_are_separate_from_device_and_engine_mutations/);
});

test("P18 atomic backup policy refuses a parseable but invalid-engine primary", () => {
  const policy = settings.slice(
    settings.indexOf("fn replace_previous_settings_backup("),
    settings.indexOf("fn write_atomic("),
  );
  assert.match(policy, /read_settings_file\(primary\)\.is_some\(\)/);
  assert.match(policy, /read_settings_value\(backup\)\.is_none\(\)/);
  assert.match(settings, /if path.exists\(\) && replace_previous_settings_backup\(path, &backup_path\)/);
  assert.match(settings, /fn atomic_settings_backup_keeps_parseable_recovery_on_invalid_primary/);
  assert.match(settings, /"translation_engine":"apikey"/);
});

test("preferences and route admission share strict parsing only after a fresh exact primary read", () => {
  const owner = settings.slice(settings.indexOf("fn read_primary_settings"), settings.indexOf("fn meeting_engine_admission_locked("));
  const fresh = owner.indexOf("read_settings_bytes_into(path, &mut memo.scratch)");
  const clear = owner.indexOf("memo.verified = None;");
  const equal = owner.indexOf("verified == &memo.scratch");
  const parse = owner.indexOf("and_then(strict_settings_from_value)");
  const borrow = owner.indexOf("memo.verified.as_ref().map");
  assert.ok(fresh >= 0 && clear > fresh && equal > clear && parse > equal && borrow > parse);
  assert.match(owner, /let previous = memo\.verified\.take\(\);[\s\S]*?if let Some\(settings\) = parsed \{[\s\S]*?memo\.verified = Some\(\(bytes, settings\)\)/);
  assert.match(settings, /fn read_settings_bytes_into[\s\S]*?file\.take\(MAX_SETTINGS_FILE_BYTES as u64 \+ 1\)[\s\S]*?read_to_end\(bytes\)/);
  assert.match(owner, /memo\.scratch\.clear\(\)/);
  const admission = settings.slice(settings.indexOf("fn meeting_engine_admission_locked("), settings.indexOf("fn missing_settings_admission("));
  assert.match(admission, /if let Some\(settings\) = read_primary_settings\(path, memo\) \{\s*return persisted_engine\(settings\);\s*\}/);
  assert.ok(admission.indexOf("read_settings_file(&backup)") > admission.indexOf("read_primary_settings(path, memo)"));
  const combined = settings.slice(settings.indexOf("fn load_with_admission("), settings.indexOf("pub fn meeting_engine_admission("));
  assert.match(combined, /if let Some\(settings\) = read_primary_settings\(path, &mut guard\)/);
  assert.match(combined, /return \(settings\.clone\(\), persisted_engine\(settings\)\)/);
  assert.match(settings, /fn admission_memo_requires_fresh_exact_bytes_and_never_caches_fallback/);
});

test("installed settings path is borrowed from the initialized path owner", () => {
  const paths = readFileSync(new URL("../../src-tauri/src/engine/paths.rs", import.meta.url), "utf8");
  const runtime = readFileSync(new URL("../../src-tauri/src/engine/runtime_settings.rs", import.meta.url), "utf8");
  assert.match(paths, /TAURI_PATH_CONTEXT\.get\(\)\.map\(\|context\| context\.settings_path\.as_path\(\)\)/);
  assert.match(runtime, /if let Some\(path\) = packaged_settings_path\(\) \{\s*return Cow::Borrowed\(path\);\s*\}[\s\S]*?ProjectPaths::discover\(\)/);
});
