import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const build = readFileSync(
  new URL("../../src-tauri/src/commands/voice_lab_build.rs", import.meta.url),
  "utf8",
);
const runtimeEvents = readFileSync(
  new URL("../../src-tauri/src/engine/runtime_events.rs", import.meta.url),
  "utf8",
);
const api = readFileSync(
  new URL("../../src/app/bridge/applicationRuntimeApi.ts", import.meta.url),
  "utf8",
);

test("Voice build terminal state emits a global backend runtime event", () => {
  assert.match(build, /emit_voice_build_runtime_event\(event_reason, generation\)/);
  assert.match(build, /"voice_build_completed"/);
  assert.match(build, /"voice_build_cancelled"/);
  assert.match(build, /"voice_build_failed"/);
  assert.match(runtimeEvents, /VOICE_BUILD_RUNTIME_EVENT/);
  assert.match(runtimeEvents, /translateit:\/\/voice-build-runtime/);
});

test("application runtime subscription folds Voice build completion into canonical reconciliation", () => {
  assert.match(api, /myVoiceBuildApi\.subscribeRuntime\(/);
  assert.doesNotMatch(api, /listen<VoiceBuildRuntimeEvent>/);
  assert.match(api, /getApplicationSnapshot\(\)/);
  assert.match(api, /listener\(\{ reason: event\.reason, snapshot \}\)/);
});

test("partial combined subscription installation cleans up the first listener", () => {
  assert.match(api, /catch \(error\) \{\s*disposed = true;\s*applicationStop\(\);\s*throw error;/);
});

test("combined runtime subscription suppresses callbacks after unsubscribe", () => {
  assert.match(api, /let disposed = false;/);
  assert.match(api, /listen<ApplicationRuntimeEvent>[\s\S]*?if \(!disposed\) listener\(event\.payload\)/);
  assert.match(api, /getApplicationSnapshot\(\)\.then\(\(snapshot\) => \{\s*if \(disposed\) return;/);
  assert.match(api, /return \(\) => \{\s*disposed = true;\s*applicationStop\(\);\s*voiceBuildStop\(\);/);
});

test("My Voice polling and audio reads cannot resume after view disposal", () => {
  const build = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const page = readFileSync(new URL("../../src/pages/MyVoice.svelte", import.meta.url), "utf8");
  assert.ok(build.includes("if (disposed || !build.active) return;"));
  assert.match(build, /disposed = true;\s*if \(timer\) clearTimeout\(timer\);/);
  assert.match(build, /if \(disposed \|\| reviewId !== build\.evaluation_review_id \|\| requestVersion !== audioRequestVersion\) return;/);
  assert.ok(page.includes("if (disposed) return;"));
  assert.match(page, /disposed = true;\s*selectedVoiceReadVersion \+= 1;\s*recordingReadVersion \+= 1;\s*stopAllMyVoiceAudio\(\);/);
  assert.match(page, /function stopAllMyVoiceAudio\(\): void \{\s*stopReplay\(\);\s*buildPlaybackOwner\?\.stopPlayback\(\);/);
});

test("native save keeps the current Meeting actor unchanged and refreshes the library", () => {
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const page = readFileSync(new URL("../../src/pages/MyVoice.svelte", import.meta.url), "utf8");
  assert.match(build, /result\(true, "native_saved", message\)/);
  assert.match(ui, /result\.ok && \(result\.state === "native_saved" \|\| result\.state === "native_saved_name_attention"\)/);
  assert.match(ui, /await onSaved\(productMessage\(result\)\)/);
  assert.match(ui, /Voice saved\. Refresh Voice Library/);
  assert.match(page, /onSaved=\{async \(message\) => \{[\s\S]*?selectedWorkspace = "library";[\s\S]*?versionsRefreshRevision \+= 1/);
});

test("a verified My Voice action clears prior unavailable-bridge warning without erasing unknown state", () => {
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  assert.match(ui, /if \(result\.build\.phase === "unavailable"\) \{\s*await reconcileUncertainBuildAction\(/);
  assert.match(ui, /\/\/ A verified native response supersedes a previous bridge failure\.\s*statusCheckUnavailable = false;\s*applyStatus\(result\.build\);/);
});

test("saving My Voice requires a verified candidate and native resource guards", () => {
  const start = build.indexOf("pub fn approve_voice_lab_candidate(");
  const end = build.indexOf("pub fn get_voice_lab_evaluation_audio(", start);
  assert.ok(start >= 0 && end > start);
  const approval = build.slice(start, end);
  assert.ok((approval.match(/if meeting_blocks_voice_change\(\)/g) ?? []).length >= 2);
  assert.ok(approval.indexOf("voice_selection_guard()") < approval.indexOf("native_review::approved_payload"));
  assert.ok(approval.indexOf("native_review::approved_payload") < approval.indexOf("preserve_native_version"));
  assert.match(approval, /if !save_confirmed/);
  assert.match(approval, /voice_lab_recording_blocks_app_exit/);
  assert.match(approval, /voice_backup_active/);
  assert.doesNotMatch(approval, /promote_voice_actor_candidate|select_archived_personal_voice_version/);
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const parent = readFileSync(new URL("../../src/pages/MyVoice.svelte", import.meta.url), "utf8");
  assert.match(parent, /voiceChangesLocked=\{voiceChangesLocked \|\| recordingStatusUnknown \|\| isRecording \|\| pendingLineId !== null\}/);
  assert.match(ui, /const saveBlocked = \$derived\(previewReadOnly \|\| busy \|\| statusCheckUnavailable \|\| voiceChangesLocked/);
  assert.match(ui, /async function approve\(\): Promise<void> \{\s*if \(saveBlocked \|\| !build\.evaluation_review_id\)/);
  assert.match(ui, /disabled=\{saveBlocked\}/);
});

test("voice switching attempts validated single-backup recovery before declaring a permanent recovery block", () => {
  const voiceStorage = readFileSync(new URL("../../src-tauri/src/commands/voice_lab/storage.rs", import.meta.url), "utf8");
  const voiceOwner = readFileSync(new URL("../../src-tauri/src/commands/voice_lab.rs", import.meta.url), "utf8");
  assert.match(voiceOwner, /recover_selected_actor_if_missing/);
  assert.match(voiceStorage, /fn recover_selected_actor_if_missing\(/);
  assert.match(voiceStorage, /paths\.approved_actor_dir\.exists\(\) \|\| pending\.len\(\) != 1/);
  assert.match(voiceStorage, /metadata\.file_type\(\)\.is_symlink\(\) \|\| !metadata\.is_dir\(\)/);
  assert.match(voiceStorage, /validate_actor_package\(backup\)\?;/);
  assert.match(voiceStorage, /fs::rename\(backup, &paths\.approved_actor_dir\)/);

  for (const name of ["pub fn select_builtin_voice(", "pub fn select_stored_personal_voice()"]) {
    const start = build.indexOf(name);
    const end = build.indexOf("\n}", start);
    assert.ok(start >= 0 && end > start);
    const action = build.slice(start, end);
    assert.ok(action.indexOf("recover_selected_actor_if_missing(")
      < action.indexOf("voice_selection_recovery_pending("));
    assert.match(action, /if meeting_blocks_voice_change\(\)/);
    assert.match(action, /voice_selection_guard\(\)/);
  }
});

test("uncertain Create, Cancel and Approve reconcile before enabling further voice mutations", () => {
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const getAction = (name: string): string => {
    const start = ui.indexOf(`async function ${name}(`);
    assert.ok(start >= 0, `Missing action ${name}`);
    const end = ui.indexOf("\n  }", start);
    assert.ok(end > start, `Missing action boundary ${name}`);
    return ui.slice(start, end);
  };
  const reconcile = getAction("reconcileUncertainBuildAction");
  assert.match(reconcile, /statusCheckUnavailable = true/);
  assert.match(reconcile, /onBuildStatusUnavailable\?\.\(\)/);
  assert.match(reconcile, /await refresh\(\)/);

  for (const [name, operation] of [
    ["startBuild", "myVoiceBuildApi.start"],
    ["cancelBuild", "myVoiceBuildApi.cancel"],
    ["approve", "myVoiceBuildApi.approve"],
  ]) {
    const body = getAction(name);
    assert.ok(body.includes(operation), name);
    assert.match(body, /await applyResult\(/, name);
    assert.match(body, /catch \{\s*await reconcileUncertainBuildAction\(/, name);
  }
  assert.match(getAction("cancelBuild"), /statusCheckUnavailable/);
  assert.match(ui, /disabled=\{previewReadOnly \|\| busy \|\| statusCheckUnavailable \|\| build\.phase === "cancelling" \|\| build\.phase === "finalizing"\} onclick=\{\(\) => void cancelBuild\(\)\}/);
  assert.match(ui, /build\.phase === "finalizing" \? "Finalizing\.\.\."/);
  assert.match(ui, /build\.phase === "cancelling" \? "Stopping safely\.\.\."/);
  const approve = getAction("approve");
  assert.match(approve, /else if \(result\.build\.phase === "unavailable"\)/);
  assert.match(approve, /await refreshMeetingAfterUncertainApproval\(\)/);
  const meeting = getAction("refreshMeetingAfterUncertainApproval");
  assert.match(meeting, /onMeetingVoiceChanged\(/);
  assert.doesNotMatch(meeting, /myVoiceBuildApi\.approve|selectBuiltin|selectActorVersion/);
});

test("My Voice ignores stale polling success and failure after a newer status request or mutation", () => {
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const functionBody = (name: string): string => {
    const start = ui.indexOf(`function ${name}(`);
    assert.ok(start >= 0, `Missing build status function: ${name}`);
    const next = ui.indexOf("\n  }", start);
    assert.ok(next > start, `Missing build status function boundary: ${name}`);
    return ui.slice(start, next);
  };

  const refresh = functionBody("refresh");
  assert.match(ui, /let statusReadVersion = 0;/);
  assert.match(refresh, /const requestVersion = \+\+statusReadVersion;/);
  assert.equal((refresh.match(/disposed \|\| requestVersion !== statusReadVersion/g) ?? []).length, 2,
    "both late success and late rejection must be discarded");
  assert.ok(refresh.indexOf("requestVersion !== statusReadVersion") < refresh.indexOf("applyStatus(next)"),
    "a stale response cannot reset review identity, listening evidence or phase");
  const invalidate = functionBody("invalidatePendingStatusReads");
  assert.match(invalidate, /statusReadVersion \+= 1;/);
  assert.match(invalidate, /if \(timer\) clearTimeout\(timer\)/);
  for (const action of ["startBuild", "cancelBuild", "approve", "generateQuickPreview", "cancelQuickPreview"]) {
    const body = functionBody(action);
    assert.match(body, /invalidatePendingStatusReads\(\)/, action);
  }
  const apply = functionBody("applyResult");
  assert.ok(apply.indexOf("invalidatePendingStatusReads()") < apply.indexOf("applyStatus(result.build)"),
    "verified mutation must fence any earlier polling response");
  assert.match(functionBody("reconcileUncertainBuildAction"), /invalidatePendingStatusReads\(\)/);
  assert.match(ui, /disposed = true;\s*if \(timer\) clearTimeout\(timer\);\s*timer = null;\s*statusReadVersion \+= 1;/);
});

test("only the current voice playback may stop the active sample", () => {
  const ui = readFileSync(new URL("../../src/components/my-voice/MyVoiceBuild.svelte", import.meta.url), "utf8");
  const body = (name: string): string => {
    const start = ui.indexOf(`function ${name}(`);
    assert.ok(start >= 0, name);
    const end = ui.indexOf("\n  }", start);
    assert.ok(end > start, name);
    return ui.slice(start, end);
  };
  const stop = body("stopAudio");
  assert.match(ui, /let audioRequestVersion = 0;/);
  assert.match(stop, /audioRequestVersion \+= 1/);
  assert.match(stop, /previous\.onended = null/);
  assert.match(stop, /previous\.onerror = null/);
  assert.match(stop, /previous\.pause\(\)/);

  for (const name of ["playQuickPreview", "playEvaluation"]) {
    const method = body(name);
    assert.match(method, /const requestVersion = \+\+audioRequestVersion;/);
    assert.match(method, /requestVersion !== audioRequestVersion/);
    assert.match(method, /const playbackVersion = audioRequestVersion/);
    assert.match(method, /audio !== player \|\| playbackVersion !== audioRequestVersion/);
    assert.match(method, /await player\.play\(\)/);
    assert.match(method, /player\.onerror = \(\) => \{[\s\S]*?audio !== player/);
  }
  const evaluation = body("playEvaluation");
  const ended = evaluation.slice(evaluation.indexOf("player.onended ="), evaluation.indexOf("player.onerror ="));
  assert.match(ended, /reviewId !== build\.evaluation_review_id/);
  assert.ok(ended.indexOf("audio !== player") < ended.indexOf("stopAudio()"),
    "a stale onended callback must not stop a newer sample");
  assert.match(ui, /if \(build\.evaluation_review_id !== next\.evaluation_review_id\) \{[\s\S]*?stopAudio\(\)/);
});
