---
id: document.system.canonical-naming
class: DOCUMENT
domain: system
role: CONTRACT
authority: CANONICAL
lifecycle: ACTIVE
---

# Canonical Naming

## One responsibility, one canonical name

Source implementations have one current owner/path. Git history records revisions; do not create `-new`, `-final`, `-latest`, `-v2`, `backup`, or mirrored source files to preserve earlier work. Preserve explicit version suffixes for **actual external protocol/schema, model, artifact, release or package contracts**, not internal iterations. A public compatibility alias needs a known consumer, lifecycle and retirement criterion.

A rename is a migration: identify its semantic owner and external/internal consumers; update imports, tests, validators, documentation links, graph bindings and package entrypoints together; review affected proof. Never rename purely to emulate another project's folder names.

## Repository vocabulary

| Path | Single responsibility |
|---|---|
| `EngineData/Frontend/RustApp/` | Svelte/Tauri product UI and Rust application/runtime |
| `EngineData/Backend/NativeCuda/` | canonical production Rust/C++ CUDA inference source and controlled build inputs |
| `EngineData/Backend/LocalWorker/WorkerRuntime/` | model inventory, developer-only asset acquisition and retained historical dependency lock; not a production Python worker |
| `EngineData/Backend/RuntimeAssets/` | controlled runtime asset descriptions and tracked references |
| `UserData/` | ignored user/runtime data; repository holds documentation structure only |
| `docs/foundation/` | product requirements and acceptance law |
| `docs/knowledge/` | established development procedures, proof/owners, decisions, skills, operations |
| `docs/system/` | distinct durable repository/application system architecture |
| `planning/` | active/future development intent, not proof or implementation |
| `tools/` | repository/quality Python validators and existing contract tooling |
| `tooling/` | Windows developer routing under `tooling/windows/`; one `manage.cmd` entrypoint |
| `.workspace/` | ignored/generated developer outputs, distinct from user-owned data |
| `.agents/` | existing bounded skills, one registry, one permission policy, evaluation corpora |
| `.github/` | GitHub service metadata and optional manual verification workflows |

`Local` is the **GitHub branch** for development, not a user-PC directory. `main` is final-only until separately authorized. `My Voice` is the product/UI name; `VoiceLab` persists only where source protocol/storage compatibility requires it.

## Native inference naming

Use **Inference Runtime**, **Inference Scheduler**, **Native CUDA** and **selected voice** in active documentation and new internal code. `helper_bridge`, existing `worker_*` task/receipt fields and `VoiceLab` identifiers are retained source/public compatibility names with current callers; they do not denote a Python process or a second runtime. Do not introduce duplicate modules or aliases to rename them. A future source rename must migrate its actual Rust, Tauri, TypeScript, test and tooling consumers together; keep persisted/external keys until compatibility retirement is explicitly established.

`EngineData/Backend/NativeCuda/` is source; `EngineData/Backend/RuntimeAssets/NativeCuda/` is the controlled DLL asset location. No installed path or crate/DLL identifier changes from source relocation.

## Audio naming and boundaries

Use **Microphone Capture**, **Meeting Sound Capture**, **PCM**, **Speech Ingress**, **Finalized Utterance**, **Audio Diagnostics**, and **Meeting Output** for their distinct owners. Device-format conversion belongs at the capture boundary; production speech and diagnostic consumers receive mono PCM. Test-only conversion adapters must not be called just to keep unused production functions alive.

The existing `live_audio_buffer.rs` name identifies the diagnostic rolling window, not a second ASR input. `live_segment_writer.rs` writes explicit WAV recordings/fixtures and cleans historical session artifacts, not live ASR. Retain those file names and external blocker keys while their consumers remain mapped only partially. `native_capture_*` is the held virtual-device candidate, not an alternative admitted route.

## Document and knowledge terms

`id` is durable document identity; path is navigation. Metadata `class`, `domain`, `role`, `authority`, `lifecycle` classify the document, not the truth of an executed test.

- `CANONICAL` — current rule only for the concern it owns
- `REFERENCE` — useful context, not current requirement
- `HISTORICAL` — old evidence/rationale, never current source proof
- `DERIVED` — reconstructible index/graph/retrieval output, not independent state

`ROUTER` links to owners; `GUIDE` provides navigation; `CONTRACT` defines an invariant; `ARCHITECTURE` explains distinct structure. Stable IDs may survive physical moves. Route through [documentation](../README.md), not broad file scans or name guesses.

## File and module decisions

Use size and dependency counts only as signals for focused review, never automatic blockers or targets. Split by independent feature responsibility, state/lifecycle ownership, or a proven reuse boundary. Keep simple presentation next to its existing owner when extracting it would only increase props, imports, and tests. Rejoining an artificial wrapper is a maintenance correction, not a naming migration.

Use precise names identifying the thing owned; avoid `common`, `utils`, `manager`, `service` or alias-only wrappers unless consumers establish a genuinely shared boundary. Extend an existing semantic owner before adding a new file. For Rust/TS/Python bridge contracts, [source ownership](../knowledge/source-ownership.md) identifies the owner; [verification](../knowledge/current-validation.md) identifies the claim-specific proof.

A generated artifact, test fixture, external license/reference, signed package and runtime user data each retain their own identity and lifecycle. Never confuse them with canonical source.
