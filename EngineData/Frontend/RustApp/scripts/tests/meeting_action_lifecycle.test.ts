import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { mapProductMeetingState, meetingControlState } from "../../src/app/bridge/productMeetingState.ts";
import { meetingSessionStatusFallback } from "../../src/app/runtime/meetingBridgeFallback.ts";
import type { MeetingSessionStatus } from "../../src/app/bridge/runtimeApi.ts";
import { APPLICATION_MEETING_OWNER_ID } from "../../src/app/shared/types.ts";

const initial = meetingSessionStatusFallback("status unavailable");
const ready: MeetingSessionStatus = {
  ...initial,
  lifecycle: "idle",
  has_session: false,
  runtime_claim: "application_meeting_session_source_contract_not_windows_runtime_proof",
  blocker: "",
  preflight: {
    ...initial.preflight,
    ready_for_start: true,
    start_eligible: true,
    functional_outbound_ready: true,
    blockers: [],
  },
};

function state(overrides: Partial<MeetingSessionStatus> = {}) {
  return mapProductMeetingState({ ...ready, ...overrides });
}

const control = (m: ReturnType<typeof state>, voice: boolean | null = true, setup = "completed") =>
  meetingControlState(m, voice, setup);

test("Ready offers Start only when voice and Meeting setup are known", () => {
  const m = state();
  assert.equal(m.canStart, true);
  assert.deepEqual(control(m), { action: "start", label: "Start Translation", enabled: true });
  assert.equal(control(m, null).enabled, false);
  assert.equal(control(m, false).label, "Choose Voice");
  assert.equal(control(m, true, "deferred").action, null);
});

test("Live, Starting, Stopping and cleanup all use the same authoritative action", () => {
  const owned = {
    has_session: true, owner_id: APPLICATION_MEETING_OWNER_ID,
    session_id: "meeting-1", authority_active: true,
  };
  const live = state({ ...owned, lifecycle: "live" });
  assert.equal(live.live, true);
  assert.deepEqual(control(live, null), { action: "stop", label: "Stop Translation", enabled: true });

  const starting = state({ ...owned, lifecycle: "starting" });
  assert.deepEqual(control(starting), { action: null, label: "Starting...", enabled: false });
  const stopping = state({ ...owned, lifecycle: "stopping" });
  assert.deepEqual(control(stopping), { action: null, label: "Stopping...", enabled: false });

  const cleanup = state({ ...owned, lifecycle: "cleanup_incomplete", authority_active: false });
  assert.equal(cleanup.canStop, true);
  assert.deepEqual(control(cleanup, null, "deferred"), { action: "stop", label: "Retry Stop", enabled: true });

  const orphanCleanup = state({ lifecycle: "cleanup_incomplete", has_session: false });
  assert.equal(orphanCleanup.hasSession, false);
  assert.equal(orphanCleanup.canStart, false);
  assert.equal(orphanCleanup.canStop, true);
  assert.deepEqual(control(orphanCleanup), { action: "stop", label: "Retry Stop", enabled: true });
});

test("confirmed required resource failure retains Stop without claiming healthy Live", () => {
  for (const audio_source of ["original", "translateit"] as const) {
    const failed = state({
      has_session: true, owner_id: APPLICATION_MEETING_OWNER_ID, authority_active: true,
      session_id: "meeting-1", lifecycle: "live", audio_source,
      blocker: "meeting_session:required_resource_failed",
    });
    assert.equal(failed.live, false);
    assert.equal(failed.label, "Stop Needed");
    assert.equal(failed.canStart, false);
    assert.deepEqual(control(failed), { action: "stop", label: "Stop Translation", enabled: true });
  }
});

test("Unknown and foreign-owned sessions cannot issue Start or Stop", () => {
  const unavailable = mapProductMeetingState(initial);
  assert.equal(unavailable.canStart, false);
  assert.equal(unavailable.canStop, false);
  assert.equal(control(unavailable).action, null);
  const unknownOwner = state({ has_session: true, lifecycle: "live", owner_id: null });
  assert.equal(unknownOwner.label, "Check Status");
  assert.equal(control(unknownOwner).enabled, false);
  const foreign = state({ has_session: true, owner_id: "translateit_mic_test", lifecycle: "live" });
  assert.equal(foreign.canStop, false);
  assert.equal(control(foreign).action, null);
});

const rustLifecycle = readFileSync(new URL("../../src-tauri/src/commands/meeting_session/lifecycle.rs", import.meta.url), "utf8");
const rustPreflight = readFileSync(new URL("../../src-tauri/src/commands/meeting_session/preflight.rs", import.meta.url), "utf8");
const app = readFileSync(new URL("../../src/App.svelte", import.meta.url), "utf8");
const page = readFileSync(new URL("../../src/pages/Meeting.svelte", import.meta.url), "utf8");
const header = readFileSync(new URL("../../src/components/layout/AppHeader.svelte", import.meta.url), "utf8");
const quickAccess = readFileSync(new URL("../../src/pages/QuickAccess.svelte", import.meta.url), "utf8");

test("Quick Access distinguishes first Stop from recovery without changing native ownership", () => {
  assert.match(quickAccess, /\{needsStop \? "Retry Stop" : "Stop"\}/);
  assert.match(quickAccess, /\{needsStop \? "Confirm Retry Stop" : "Confirm Stop"\}/);
  assert.match(quickAccess, /if \(stop && !confirmingStop\)/);
  assert.match(quickAccess, /stop_meeting/);
});

test("required owner checks guard both Live commits and duplicate Start", () => {
  assert.match(rustPreflight, /fn required_resource_failure\([\s\S]*?require_verified && health\.is_none\(\)/);
  assert.match(rustPreflight, /required_resource_failure\(snapshot\.generation, &snapshot\.session_id,[\s\S]*?false\)/);
  assert.match(rustLifecycle, /required_resource_failure\(generation, &session_id, true, true\)[\s\S]*?rollback_starting_meeting_resources[\s\S]*?commit_application_meeting_session_live/);
  assert.match(rustLifecycle, /required_resource_failure\(generation, &session_id, false, true\)[\s\S]*?rollback_starting_meeting_resources[\s\S]*?commit_application_meeting_session_live/);
  assert.match(rustLifecycle, /required_resource_failure\(\s*snapshot\.generation, &snapshot\.session_id, original_requested, false,[\s\S]*?ok: false, state: "required_resource_failed"/);
  assert.match(rustLifecycle, /let suppression_ok = sound\.ok && clear_self_output_suppression_for_session/);
  assert.match(rustLifecycle, /let suppression_cleanup_ok = incoming_capture_stop\.ok\s*&& clear_self_output_suppression_for_session/);
});

test("verified Stop permits an explicit Start without falsely claiming functional readiness", () => {
  const m = state({
    preflight: {
      ...ready.preflight,
      start_eligible: true, ready_for_start: false, models_ready: false,
      helper_ready: false, provider_ready: false, functional_outbound_ready: false,
      blockers: ["meeting_session:functional_outbound_not_verified"],
    },
  });
  assert.equal(m.canStart, true);
  assert.equal(m.label, "Check on Start");
  assert.match(m.message, /verify the local runtime/);
  assert.deepEqual(control(m), { action: "start", label: "Start Translation", enabled: true });
  assert.match(rustPreflight, /let recoverable = !cleanup_pending\s*&& helper_start_recoverable\(&helper.state, helper.last_error.as_deref\(\)\)\s*&& verified_idle_for_orphan_cleanup\(\)/);
  assert.match(rustPreflight, /if !models_ready && !recoverable/);
  assert.match(rustPreflight, /let ready_for_start = start_eligible && models_ready && functional_outbound_ready/);
  assert.match(quickAccess, /meeting.preflight.start_eligible/);
  const blocked = state({ lifecycle: "cleanup_incomplete",
    preflight: { ...ready.preflight, start_eligible: false, ready_for_start: false } });
  assert.equal(blocked.canStart, false);
  assert.equal(blocked.canStop, true);
});

test("Rust preserves no-session cleanup until Stop succeeds and blocks Start meanwhile", () => {
  assert.match(rustLifecycle, /STOP_CLEANUP_PENDING\.store\(true, Ordering::Release\)/);
  assert.match(rustLifecycle, /STOP_CLEANUP_PENDING\.store\(false, Ordering::Release\)/);
  assert.match(rustLifecycle, /if transient_stop_cleanup_pending\(\)/);
  assert.match(rustPreflight, /transient_stop_cleanup_pending\(\)/);
  assert.match(rustPreflight, /"cleanup_incomplete"\.to_string\(\)/);
});

test("native recovery status cannot publish cached Start readiness", () => {
  const projection = rustPreflight.slice(rustPreflight.indexOf("fn constrain_recovery_preflight("), rustPreflight.indexOf("fn preflight_for_report("));
  assert.match(projection, /"cleanup_incomplete" => \([\s\S]*?"meeting_session:cleanup_incomplete"/);
  assert.match(projection, /"ownership_unknown" => \([\s\S]*?"runtime_session:state_lock_failed"/);
  assert.match(projection, /preflight\.ready_for_start = false;\s*preflight\.start_eligible = false;/);
  assert.match(projection, /report\.has_active_session \|\| report\.blocker == "runtime_session:state_lock_failed"[\s\S]*?"ownership_unknown"\.to_string\(\)/);
  assert.match(projection, /constrain_recovery_preflight\(&mut preflight, &lifecycle\);[\s\S]*?MeetingSessionStatus \{/);
  const recovery = projection.slice(0, projection.indexOf("fn required_live_resource_failure("));
  assert.doesNotMatch(recovery, /functional_outbound_ready = false/);
});

test("live readiness uses current helper observations and exact resident voice authority", () => {
  assert.match(rustPreflight, /if let Some\(mut cached\) = current_start_preflight\(snapshot.generation\)[\s\S]*?refresh_cached_helper\(&mut cached, helper\)/);
  assert.match(rustPreflight, /preflight_for_report\(&report, Some\(helper\)/);
  assert.match(rustPreflight, /preflight.functional_outbound_ready = preflight.models_ready && helper.functional_outbound_ready/);
  assert.match(rustPreflight, /if failed\(super::super::helper_bridge::meeting_helper_healthy\(generation, session_id\)\)/);
  assert.match(rustPreflight, /if original \{[\s\S]*?return failed\(crate::engine::audio::meeting_output::original_voice_output_healthy/);
  const bridge = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge.rs", import.meta.url), "utf8");
  const health = bridge.slice(bridge.indexOf("pub(super) fn meeting_helper_healthy("), bridge.indexOf("pub fn get_helper_bridge_status("));
  assert.match(health, /Err\(TryLockError::WouldBlock\) => return None/);
  assert.match(health, /meeting_voice_actor_token\(generation, session_id\)[\s\S]*?meeting_functional_binding_matches\(host.generation_token, generation, token\)/);
  assert.doesNotMatch(health, /run_required_outbound_ai_probe|start_helper_bridge/);
});

test("source changes are disabled during cleanup and unknown Meeting ownership", () => {
  assert.ok(page.includes('const sourceChangeAllowed = $derived(meeting.live || (!meeting.hasSession && meeting.lifecycle === "idle"))'));
  assert.ok(page.includes('currentSource === source || !sourceChangeAllowed) return'));
  assert.ok(page.includes('{#if sourceChangeAllowed && meetingStatus}'));
  assert.ok(page.includes('disabled={sourceChanging || actionBusy || !sourceChangeAllowed}'));
  assert.ok(quickAccess.includes('const canSelectSource = $derived(Boolean(meeting'));
  assert.ok(quickAccess.includes('if (busy || !canSelectSource || !meeting || choice === requested) return'));
  assert.equal(quickAccess.split('disabled={busy || !canSelectSource || !snapshot || snapshot.revision <= 0}').length - 1, 2);
});

test("Quick Access Retry Stop belongs only to Meeting and requires an available bridge", () => {
  assert.ok(quickAccess.includes('const needsStop = $derived(Boolean(meeting?.lifecycle === "cleanup_incomplete"'));
  assert.ok(quickAccess.includes('&& (!meeting?.has_session || owned)'));
  assert.ok(quickAccess.includes('const canStop = $derived(Boolean(meeting && !stopping && !foreignOwner'));
  assert.ok(quickAccess.includes('meeting.runtime_claim !== "frontend_bridge_unavailable"'));
});

test("Meeting page and Quick Access use the same native Meeting actions", () => {
  assert.match(page, /const primaryControl = \$derived\(meetingControlState\(/);
  assert.match(page, /disabled=\{!actionEnabled\}/);
  assert.match(page, /needsSetup \? "Finish Setup"/);
  assert.match(page, /meeting_setup_state: "new"/);
  assert.match(page, /onclick=\{handlePrimary\}/);
  assert.match(app, /const control = meetingControlState\(/);
  assert.match(app, /const action = startOriginal \? "start" : control\.action/);
  assert.match(header, /toggleQuickAccess/);
  assert.match(quickAccess, /runtimeApi\.selectMeetingAudioSource/);
  assert.match(quickAccess, /applicationRuntimeApi\.dispatchIntent/);
  assert.match(quickAccess, /stop_meeting/);
});
