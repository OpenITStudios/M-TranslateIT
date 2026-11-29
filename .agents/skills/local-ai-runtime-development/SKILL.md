---
name: local-ai-runtime-development
description: TranslateIT specialist for the canonical local Rust/CUDA inference runtime, ASR, Indonesian↔English translation, selected ZONOS3 voice, My Voice reference evaluation, model lifecycle and CUDA capability truth. Do not use for microphone/device routing, desktop presentation or packaging delivery.
---

# Local AI Runtime Development

## Current contract

```text
one Rust lifecycle and scheduler
→ one native CUDA inference owner (ABI v7)
→ Qwen3-ASR → Hy-MT2 (ID ↔ EN) → selected ZONOS3-Mini voice
```

Production implementation: `EngineData/Backend/NativeCuda/` (Rust owner/loader, C ABI, C++ inference and reviewed patch). The existing application `helper_bridge` modules own lifecycle, scope, scheduling and public receipt projection. `LocalWorker/WorkerRuntime` retains model inventory/developer acquisition only. Quality tools remain under `tools/`. No production Python worker or personal training remains.

Meeting context:

```text
outbound → current finalized Indonesian utterance only
incoming → current finalized English utterance only
internal text verification → standalone, no Meeting-context reuse
```

Built-in Male/Female and explicitly approved My Voice references share one selected-voice synthesis contract. My Voice evaluates authorized recordings and native held-out samples with independent CPU ONNX speaker evaluation; it does not train personal weights.

## Owns

- native request/response contract, resource lifecycle, admission and readiness;
- ASR, bidirectional translation and selected voice synthesis;
- current-utterance-only model content;
- authorized My Voice reference evaluation/inference;
- CUDA placement/capability truth and stage performance evidence.

## Does not own

Physical mic/VAD/device routing; Meeting output endpoint; desktop navigation/readiness copy; installer/runtime asset delivery.

## Rules

- Keep one native runtime, owner thread and scheduler; do not add alternate engines, normal CPU inference fallback or cloud inference.
- Keep exact model/DLL identity, narrow ABI, owned buffers, scope/deadline/cancellation checks and fail-closed cleanup. Never substitute file presence for functional readiness.
- Translation must be complete or explicitly fail; no silent truncation. No previous pairs, saved terminology, style instructions, hotwords or user-provided ASR prompt/context. Model-required language/template tokens remain fixed.
- Session IDs and timing metadata establish ownership/scheduling only, never model content.
- My Voice creation/evaluation/preview is bounded and mutually exclusive with active Meeting inference. Require authorization, native evaluation and explicit approval; preserve legacy recordings, versions and checkpoint recovery without training/resume or silent selection.
- Preserve current models and quality contracts; GPU tuning, cache changes or parallelism require discriminating matching native evidence and authorization.

## Tooling gate

Developer asset acquisition and offline quality/export tooling are not user runtime dependencies. Use existing tools only when they directly improve the authorized source or later local proof; no new skill, runtime dependency or second proof owner.

## Procedure

1. Pin current native source and expected ASR/translation/TTS or My Voice product contract.
2. Trace the first incorrect lifecycle, native ABI/model or request owner and the exact caller/receipt.
3. Preserve current-source-only inference, selected-voice authorization and compatibility fields; retired settings must not reactivate another engine.
4. Repair the smallest correct owner without duplicate scheduler, unsafe cleanup or fallback.
5. Check affected Rust/C++/frontend callers, protocol fixtures and model/package identity without widening unrelated layers.
6. Distinguish source contract, model load, CUDA/CPU performance and perceptual quality proof.
7. Report unavailable evidence and STOP at the authorized proof ceiling.

## Proof

Root `GITHUB_RULES.md` limits GitHub to **source/version control only**: no cloud compute, hosted CI, remote build or cloud inference. Keep build/model/device proof `UNKNOWN / NOT EXECUTED` until the separately authorized grouped local build/native acceptance phase; never request per-commit tests on the user's PC.

GitHub source can establish wiring/contracts/model identity. Actual model load, CUDA behavior, translation/generated speech quality, speaker similarity and latency require matching runtime/hardware evidence.
