import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const rust = readFileSync(
  new URL("../../src-tauri/src/commands/helper_bridge_runtime.rs", import.meta.url),
  "utf8",
);
const frontend = readFileSync(
  new URL("../../src/app/bridge/workerCapabilities.ts", import.meta.url),
  "utf8",
);

const readinessKeys = [
  "asr",
  "translation_id_en",
  "translation_en_id",
  "voice_actor_tts",
] as const;

test("Rust owns all native ASR, MT and voice capability status", () => {
  for (const key of readinessKeys) {
    assert.match(frontend, new RegExp(`readiness\\["${key}"\\]`), `TypeScript missing ${key}`);
  }

  for (const key of readinessKeys) {
    assert.match(rust, new RegExp(`"${key}"\\s*:`), `Rust missing ${key}`);
  }
  assert.match(rust, /fn candidate_status_payload\(/);
  assert.match(rust, /"voice_actor_tts": voice_ready/);
  assert.doesNotMatch(rust, /fn meeting_compute_preflight_admitted\(/);
});

test("worker projection reuses only an exact current receipt and never supplies missing status", () => {
  assert.match(frontend, /let lastParsed: \{ payload: string; capabilities: WorkerCapabilitySnapshot \} \| null = null/);
  assert.match(frontend, /if \(!payload\) \{\s*lastParsed = null;\s*return parseCapabilityPayload\(null\)/);
  assert.match(frontend, /if \(lastParsed\?\.payload === payload\) return \{ \.\.\.lastParsed\.capabilities \}/);
  assert.equal((frontend.match(/JSON\.parse\(/g) ?? []).length, 1);
  assert.match(frontend, /const capabilities = parseCapabilityPayload\(payload\);\s*lastParsed = \{ payload, capabilities \}/);
});

test("worker preflight stage remains the capability response discriminator", () => {
  assert.match(frontend, /payload\["stage"\] === "local_realtime_worker_preflight"/);
  assert.match(rust, /"stage": "local_realtime_worker_preflight"/);
});

test("frontend diagnostic loaded-state fields exist in Rust projected status", () => {
  for (const key of [
    "asr",
    "asr_device",
    "asr_compute_type",
    "asr_model_id",
    "translation_directions",
    "voice_actor",
    "voice_actor_device",
  ]) {
    assert.match(rust, new RegExp(`"${key}"\\s*:`), `Rust loaded status missing ${key}`);
  }
});

const diagnosticsView = readFileSync(
  new URL("../../src/components/settings/SettingsDiagnostics.svelte", import.meta.url),
  "utf8",
);

test("GPU diagnostics use existing worker status and do not alter readiness", () => {
  assert.match(frontend, /gpu\["torch_allocator"\]/);
  assert.match(frontend, /payload\["stage"\] === "local_realtime_worker_preflight"/);
  assert.match(frontend, /Number\.isSafeInteger/);
  assert.match(frontend, /allocated > reserved/);
  assert.match(frontend, /peakAllocated < allocated/);
  assert.match(frontend, /free > total/);
  assert.match(diagnosticsView, /workerDiagnostics\.torchMemoryDisplay/);
  assert.match(diagnosticsView, /workerDiagnostics\.deviceMemoryDisplay/);
  assert.match(diagnosticsView, /Read-only snapshot from Check Again/);
  assert.doesNotMatch(diagnosticsView, /setInterval|setTimeout/);
});

const productFacade = readFileSync(
  new URL("../../src/app/bridge/runtimeProductFacade.ts", import.meta.url),
  "utf8",
);
const applicationController = readFileSync(
  new URL("../../src/app/runtime/applicationController.ts", import.meta.url),
  "utf8",
);
const rustBridge = readFileSync(
  new URL("../../src-tauri/src/commands/helper_bridge/transport.rs", import.meta.url),
  "utf8",
);

test("worker status and GPU diagnostics are scoped to the same helper generation", () => {
  assert.match(rustBridge, /generation_token: runtime\.generation_token/);
  assert.match(productFacade, /observedWorkerStatus\?\.task === "status"/);
  assert.match(productFacade, /helper\.state === "ready"/);
  assert.match(
    productFacade,
    /observedWorkerStatus\.generation_token === helper\.generation_token/,
  );
  assert.match(
    productFacade,
    /const workerStatus = [\s\S]*?\? observedWorkerStatus\s*:\s*null;/,
  );
  assert.match(
    productFacade,
    /mapProductReadiness\(\{[\s\S]*?helper,[\s\S]*?workerStatus,[\s\S]*?inputStatus,/,
  );
  assert.match(productFacade, /return \{[\s\S]*?workerStatus,[\s\S]*?inputStatus,/);
});

test("explicit diagnostics refresh is not served from the event-reuse cache", () => {
  // A manual status refresh uses the standalone snapshot path (no previous/reason);
  // event-only reuse is conditional and cannot make it an unconditional cache.
  assert.match(productFacade, /const refreshWorker = !previous/);
  assert.match(productFacade, /!WORKER_REUSE_SAFE_REASONS\.has\(reason \?\? ""\)/);
  assert.match(
    productFacade,
    /refreshWorker\s*\?\s*\(helper\.state === "ready"\s*\? await runtimeApi\.helperBridgeWorkerStatus\(\)/,
  );
  assert.match(
    productFacade,
    /export async function loadProductRuntimeSnapshot\([\s\S]*?return mapApplicationSnapshotToProduct\(application\);/,
  );
  assert.match(
    applicationController,
    /async refresh\(initialApplication\?: ApplicationSnapshot\)[\s\S]*?loadProductRuntimeSnapshot\(initialApplication\)/,
  );
});

test("candidate readiness updates runtime directly and emits JSON only for explicit status", () => {
  const project = rust.slice(rust.indexOf("pub(super) fn project_candidate_status("), rust.indexOf("pub(super) fn apply_inference_result("));
  assert.equal((project.match(/ProjectPaths::discover\(\)/g) ?? []).length, 1);
  assert.match(project, /if admitted \{\s*let paths = .*ProjectPaths::discover\(\)/);
  assert.match(project, /NativeInferenceOwner::assets_present_at\(&paths\)/);
  assert.match(project, /selected_native_identity\(&paths\)/);
  assert.match(project, /include_payload\.then\(\|\| candidate_status_payload/);
  assert.match(project, /runtime\.provider_ready = readiness\.ready/);
  assert.doesNotMatch(project, /worker_bool\(&projected|worker_text\(&projected/);
  const startup = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge.rs", import.meta.url), "utf8");
  const native = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
  assert.match(startup, /project_candidate_status\(runtime, false\)/);
  assert.match(startup, /initialize_native_helper_lifecycle\(&mut runtime\)/);
  assert.match(startup, /initialize_native_helper_lifecycle\(&mut host\)/);
  assert.match(native, /project_candidate_status\(&mut host, true\)/);
});

test("idle release and Stop share only the bounded native cleanup procedure", () => {
  const idle = rust.slice(rust.indexOf("pub(super) fn release_idle_native_inference("),
    rust.indexOf("fn close_native_inference_with_budget("));
  const close = rust.slice(rust.indexOf("fn close_native_inference_with_budget("),
    rust.indexOf("fn try_close_native_inference("));
  const stop = rust.slice(rust.indexOf("pub fn stop_child("), rust.indexOf("mod readiness_contract_tests"));
  assert.match(idle, /native_meeting_session_id\(\)\.is_some\(\) \|\| self\.active_request_id\.is_some\(\)/);
  assert.match(idle, /if !self\.close_native_inference_with_budget\(\) \{ return false; \}/);
  assert.match(close, /while !self\.try_close_native_inference\(\)[\s\S]*?HELPER_CLEANUP_BUDGET[\s\S]*?Duration::from_millis\(10\)/);
  assert.match(stop, /pending_meeting_cleanup_session_id = runtime\.active_meeting_session_id\.clone\(\)[\s\S]*?runtime\.close_native_inference_with_budget\(\)/);
  assert.doesNotMatch(idle + stop, /thread::sleep|HELPER_CLEANUP_BUDGET/);
});

test("functional preparation refreshes capability inside the bind permit without a separate status task", () => {
  const native = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
  const probe = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/functional_probe.rs", import.meta.url), "utf8");
  const bind = native.slice(native.indexOf("let reference = if is_bind {"), native.indexOf("if host.native_inference.is_none()"));
  const refresh = bind.indexOf("project_candidate_status(&mut host, false)");
  const gate = bind.indexOf("if !host.provider_ready");
  const previous = bind.indexOf("let previous_device");
  const close = bind.indexOf("host.release_idle_native_inference()");
  const reference = bind.indexOf("selected_native_reference(&paths)");
  const initialScope = bind.indexOf("!scope_is_current(&request_scope)");
  const meetingOwner = bind.indexOf("host.native_meeting_session_id().is_some()");
  const scopeBeforeRelease = bind.indexOf("!scope_is_current(&request_scope)", reference);
  const scopeAfterRelease = bind.indexOf("!scope_is_current(&request_scope)", close);
  const open = bind.indexOf("NativeInferenceOwner::open_voice_candidate(");
  const compare = bind.indexOf("observed != owner.owner.device_id()");
  const retain = bind.indexOf("host.native_inference = Some(owner)");
  const reject = bind.indexOf("if device_changed");
  assert.ok(refresh >= 0 && refresh < gate && gate < initialScope
    && initialScope < meetingOwner && meetingOwner < reference
    && reference < scopeBeforeRelease && scopeBeforeRelease < previous && previous < close
    && close < scopeAfterRelease && scopeAfterRelease < open && open < compare
    && compare < retain && retain < reject);
  assert.match(bind.slice(reference, scopeBeforeRelease), /Err\(blocker\) => return fail\(blocker,/);
  assert.match(bind.slice(close, scopeAfterRelease), /return fail\("native_voice:owner_busy"/);
  assert.match(bind.slice(reject), /mark_native_unavailable\(&mut host, "native_inference:cuda_device_changed"\);[\s\S]*return fail\("native_inference:cuda_device_changed"/);
  const fault = native.slice(native.indexOf("fn mark_native_unavailable("), native.indexOf("pub(super) fn control("));
  assert.match(fault, /host\.provider_ready = false;[\s\S]*host\.cuda_ready = false;[\s\S]*host\.last_error = Some\(blocker\.to_owned\(\)\);[\s\S]*invalidate_required_outbound_ai_readiness\(\)/);
  assert.match(fault, /fn retire_faulted_owner[\s\S]*mark_native_unavailable\(host, blocker\);[\s\S]*owner\.try_close\(\)/);
  assert.doesNotMatch(fault, /native_inference = None|release_closed_native_meeting_owner/);
  assert.doesNotMatch(probe, /send_worker_task\(\s*"status"/);
  assert.match(probe, /response\.state == "ready" && response\.generation_token != 0/);
  assert.match(probe, /let generation_token = preparation\.generation_token/);
  for (const stage of ["translation", "voice", "asr_inference"]) {
    assert.match(probe, new RegExp("same_probe_inference\\(&" + stage + ", generation_token, native_device\\)"));
  }
  assert.match(probe, /current\.generation_token != generation_token/);
});


test("native inference completion updates runtime from typed outcome, not its JSON projection", () => {
  const native = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
  const completion = native.slice(native.indexOf("let (mut body, outcome, note) = match completion"), native.indexOf("#[cfg(test)]"));
  assert.match(completion, /apply_inference_result\(&mut host, task, outcome, note\)/);
  assert.match(completion, /response_with_runtime\(ok, task, request_id, priority, note\.to_owned\(\), body,/);
  assert.doesNotMatch(completion, /apply_worker_response|worker_message\(task, &body\)/);
  const apply = rust.slice(rust.indexOf("pub(super) fn apply_inference_result("), rust.indexOf("const HELPER_CLEANUP_BUDGET"));
  assert.match(apply, /result: Result<\(\), &str>/);
  assert.doesNotMatch(apply, /Value|worker_bool|worker_text|\.get\(/);
});


test("native dispatch keeps binding output typed and retires fatal owners through one path", () => {
  const native = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
  const completion = native.slice(native.indexOf("let completion = match result"), native.indexOf("#[cfg(test)]"));
  assert.match(completion, /Ok\(InferenceOutput::VoiceBound\(binding\)\) if is_bind/);
  assert.match(completion, /finish_selected_voice\([\s\S]*?request_id, binding\)/);
  assert.match(completion, /Ok\(_\) => Err\(Error::InvalidReceipt\)/);
  assert.doesNotMatch(completion, /map\(InferenceOutput::Text\)/);
  assert.match(rust, /request_id: &str, binding: translateit_native_cuda::VoiceBinding/);
  assert.equal((native.match(/retire_faulted_owner\(&mut host, blocker\)/g) ?? []).length, 2);
  assert.match(rust, /fn native_lifecycle_ready[\s\S]*?pending_meeting_cleanup_session_id\.is_none\(\)[\s\S]*?last_error\.as_deref\(\) != Some\("helper_bridge:cleanup_incomplete"\)/);
});


test("native host and request owner share stage-aware fault classification", () => {
  const native = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport/native.rs", import.meta.url), "utf8");
  const owner = readFileSync(new URL("../../../../Backend/NativeCuda/src/owner.rs", import.meta.url), "utf8");
  const abi = readFileSync(new URL("../../../../Backend/NativeCuda/src/lib.rs", import.meta.url), "utf8");
  assert.match(native, /error\.invalidates_owner\(task == "translate"\)/);
  assert.match(owner, /matches!\(&input, InferenceInput::Translation \{ \.\. \}\)/);
  assert.match(owner, /state\.record_result\(&result, is_translation\);/);
  assert.match(abi, /Self::Native\(MT_TOKEN_LIMIT\) => !is_translation/);
  assert.match(owner, /fn wrong_stage_status_and_missing_receipt_revoke_owner_before_thread_exit/);
});

test("failed Meeting requests invalidate only their matching proof before releasing the transaction", () => {
  const transport = readFileSync(new URL("../../src-tauri/src/commands/helper_bridge/transport.rs", import.meta.url), "utf8");
  assert.match(transport, /let live_outbound = transaction\.is_some\(\) && outbound_generation\.is_some\(\)/);
  assert.match(transport, /invalidate_failed_request_readiness\(wait_generation, response\.generation_token\);[\s\S]*?transaction\.complete_stage\(response\.ok\)/);
  assert.match(transport, /!\(live_outbound && live_text_failure_preserves_readiness\(task, &response\)\)/);
});
