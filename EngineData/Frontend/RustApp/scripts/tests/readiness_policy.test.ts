import assert from "node:assert/strict";
import test from "node:test";

import { resolveMeetingVoiceGate } from "../../src/app/runtime/meetingVoiceGate.ts";
import { mapProductReadiness } from "../../src/app/bridge/productReadinessState.ts";
import type { HelperBridgeStatus, HelperBridgeWorkerResponse } from "../../src/app/shared/types.ts";
import { parseWorkerCapabilities } from "../../src/app/bridge/workerCapabilities.ts";
import { mapProductMeetingState } from "../../src/app/bridge/productMeetingState.ts";
test("busy helper lock is Checking, not a fabricated Ready or worker failure", () => {
  const pending = mapProductReadiness({
    helper: {
      state: "checking",
      runtime_claim: "helper_bridge:status_lock_busy",
      message: "Worker status could not be read during an owned task.",
      generation_token: 0,
      provider_ready: false,
      cuda_ready: false,
      functional_outbound_ready: false,
      last_error: null,
    } as HelperBridgeStatus,
    inputStatus: null,
    meetingSession: null,
    approvedVoiceReady: null,
  });
  assert.equal(pending.level, "checking");
  assert.equal(pending.meetingReady, false);
  assert.equal(pending.asrReady, false);
  assert.equal(pending.translationIdEnReady, false);
  assert.equal(pending.translationEnIdReady, false);
  assert.equal(pending.ttsReady, false);
  assert.equal(pending.helperStatus, "Checking local AI worker");
  assert.match(pending.summary, /not yet verified/);
  assert.match(pending.nextAction, /must be confirmed/);
  assert.equal(pending.blockers.some((entry) => entry.includes("lock_poisoned")), false);
});

test("preflight-ready Meeting stays Setup Needed until a Meeting voice is selected", () => {
  const result = resolveMeetingVoiceGate({
    live: false,
    preflightReady: true,
    selectedVoiceReady: false,
  });
  assert.equal(result.meetingReady, false);
  assert.equal(result.status, "Setup Needed");
  assert.equal(result.blocker, "meeting_voice:not_selected");
  assert.match(result.nextAction ?? "", /Choose a Meeting voice/);
  assert.doesNotMatch(result.summary ?? "", /My Voice isn't ready/);
});

test("unknown Meeting voice readiness remains Checking instead of claiming Ready", () => {
  const result = resolveMeetingVoiceGate({
    live: false,
    preflightReady: true,
    selectedVoiceReady: null,
  });
  assert.equal(result.meetingReady, false);
  assert.equal(result.status, "Checking");
  assert.equal(result.blocker, null);
  assert.match(result.nextAction ?? "", /Checking the selected Meeting voice/);
});

test("selected Meeting voice completes preflight readiness", () => {
  const result = resolveMeetingVoiceGate({
    live: false,
    preflightReady: true,
    selectedVoiceReady: true,
  });
  assert.equal(result.meetingReady, true);
  assert.equal(result.status, "Ready");
  assert.equal(result.blocker, null);
});

test("an authoritative live Meeting remains ready if a later voice probe is unavailable", () => {
  const result = resolveMeetingVoiceGate({
    live: true,
    preflightReady: true,
    selectedVoiceReady: null,
  });
  assert.equal(result.meetingReady, true);
  assert.equal(result.blocker, null);
});

test("voice state does not hide or duplicate an unmet preflight owner", () => {
  const result = resolveMeetingVoiceGate({
    live: false,
    preflightReady: false,
    selectedVoiceReady: false,
  });
  assert.equal(result.meetingReady, false);
  assert.equal(result.status, "Setup Needed");
  assert.equal(result.blocker, null);
  assert.equal(result.nextAction, null);
});

test("exact worker receipt projection is independent and does not leak into missing or changed status", () => {
  const status = (payload: string, generation = 1) => ({
    worker_response_json: payload, generation_token: generation,
  }) as HelperBridgeWorkerResponse;
  const raw = JSON.stringify({
    stage: "local_realtime_worker_preflight",
    readiness: { asr: true, translation_id_en: true, voice_actor_tts: true },
  });
  const first = parseWorkerCapabilities(status(raw));
  assert.equal(first.asrReady, true);
  first.asrReady = false;
  const repeated = parseWorkerCapabilities(status(raw, 2));
  assert.equal(repeated.asrReady, true);
  assert.notEqual(first, repeated);
  const changed = parseWorkerCapabilities(status(raw.replace('"asr":true', '"asr":false')));
  assert.equal(changed.asrReady, false);
  assert.equal(parseWorkerCapabilities(null).responseAvailable, false);
  assert.equal(parseWorkerCapabilities(null).ttsReady, false);
  const invalid = parseWorkerCapabilities(status("not JSON"));
  assert.equal(invalid.responseAvailable, false);
  assert.equal(invalid.blocker, "helper_bridge:invalid_worker_status_response");
  assert.equal(parseWorkerCapabilities(status(raw)).asrReady, true);
});

test("readiness reuses the Meeting projection without changing its result", () => {
  const input = { helper: null, inputStatus: null, meetingSession: null };
  const meeting = mapProductMeetingState(input.meetingSession);
  assert.deepEqual(mapProductReadiness(input, meeting), mapProductReadiness(input));
});
