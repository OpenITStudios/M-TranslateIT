# TranslateIT Context

## Repository authority

**Local-only repository model**

```text
Local = sole active working/development/governance/CI/proof authority
```

Routine repository work is performed on `Local` only. Other branches are outside the current development lifecycle and are not fallback source, proof, continuation, or promotion targets unless the user explicitly changes this policy.

## Product

TranslateIT is a local-first Windows desktop application for simple Indonesian ↔ English translation, primarily for online meetings.

Current normal navigation:

```text
Meeting
Settings
  General
  Voice & Audio
  Data
  Setup / My Voice
```

Required outbound Meeting flow:

```text
Indonesian speech
→ finalized Indonesian utterance
→ Indonesian → English translation
→ selected Meeting voice
   ├─ Built-in Male/Female by default
   └─ approved My Voice when the user chooses it
→ TranslateIT Meeting Microphone
→ meeting application
```

Optional incoming assistance:

```text
English Meeting Sound
→ finalized English utterance
→ English → Indonesian translation
→ local text only
```

Incoming failure must not block otherwise healthy outbound translation.

Alternate Meeting source: **Original Microphone** passes the selected physical microphone through the same virtual output without requiring AI. Original and TranslateIT can switch within one Meeting generation; Mute gates the shared virtual output. Quick Access provides contextual Meeting actions and caption visibility, not a second engine or a second audio owner.

## Current product locks

- Windows only for the current product boundary.
- Indonesian ↔ English only.
- One canonical translation pipeline with natural baseline wording; no user-facing Realtime/Quality or translation-style modes.
- Meeting translation currently uses only the finalized source utterance; prior model translations are not prompt context.
- Incoming translation remains context-free.
- Direct text translation is internal worker/developer verification only; no Text application workspace or standalone native command.
- Full English UI copy.
- Session Listening is the normal Meeting translation capture mode; Original Microphone passthrough and source switching share the same session. Push to Talk and Pause/Resume are outside current scope.
- Two built-in English reference voices require no personal voice training; native runtime readiness is verified before Meeting.
- My Voice is an optional native reference-based voice created from authorized recordings, reviewed and explicitly selected for Meeting. Legacy personal model training is retired; existing recordings and saved history are preserved.
- No silent cloud fallback or parallel normal AI engine. Direct Codex Voice Gateway is retired; an old saved Codex preference requires explicit Local recovery. The separate planned Dictate Text/MCP handoff does not authorize direct cloud audio or a second inference engine.
- App updates use a signed one-shot startup check: no updater daemon, polling timer, tray service, or forced restart. Release signing and GitHub Release publication remain explicit release operations.

## Current architecture

```text
Tauri 2 desktop application
├─ Svelte 5 + Vite + TypeScript frontend
└─ Rust desktop/runtime backend
   ├─ one native CUDA owner (Qwen3-ASR + Hy-MT2 ID ↔ EN + ZONOS3-Mini)
   └─ independent CPU ONNX speaker evaluation for My Voice
```

Current source roots:

```text
EngineData/Frontend/RustApp/
EngineData/Backend/NativeCuda/
EngineData/Backend/LocalWorker/WorkerRuntime/
EngineData/Backend/RuntimeAssets/
UserData/
```

The Svelte frontend is current architecture, not a future migration target.

## Storage

```text
UserData/CacheData/             temporary runtime/build data
UserData/LogData/               minimal/redacted diagnostics
UserData/SavedProject/VoiceLab/             approved persistent My Voice actor
UserData/SavedProject/Transcripts/Sessions/ recognized local Meeting transcript archives
UserData/SavedProject/Transcripts/Exports/  manually exported offline HTML files
```

`VoiceLab` in storage/protocol identifiers is a retained compatibility name; product/UI terminology is **My Voice**. Saved Transcripts is a Meeting-specific local text archive, not a general History service or automatic model context. Archive Delete does not remove previously exported HTML.

## Release shape

Current packaging direction is one user-facing offline Setup plus one colocated controlled payload:

```text
TranslateIT-Setup.exe
TranslateIT-Payload.7z
```

Release-source validation runs from current `Local`. Normal users do not install Python, run pip, download core models manually, or operate GPT-SoVITS tooling.

## Proof boundary

```text
REMOTE_GITHUB
→ GitHub source/version history and static inspection; hosted CI/build/inference remains disabled

LOCAL_CODE
→ exact Local checkout/toolchain/build/generator/filesystem proof

TARGET_WINDOWS
→ installed app + real GPU/audio/devices/VB-CABLE/meeting/latency/clean-machine proof
```

Source presence never upgrades itself into compiler/runtime proof. ChatGPT manages source on GitHub `Local` without cloud execution; the Windows PC is reserved for one integrated build/package/acceptance stage, not per-change testing.

## Canonical navigation

- Documentation root and scoped retrieval: `docs/README.md` → `tools/repository_knowledge.py`
- Cross-language contract/verifier navigation: `tools/interop-contracts.json` (non-authoritative index to existing Rust/TypeScript/Python owners)

- GitHub mechanics: `GITHUB_RULES.md`
- Agent modes/routing: `AGENTS.md`
- Current product law: `docs/foundation/`
- Durable system/naming authority: `docs/system/`
- Current development intent: `planning/development.md`
- Continuation: `planning/development.md`
- Proof interpretation: `docs/knowledge/current-validation.md`
- Ownership: `docs/knowledge/source-ownership.md`
- Decisions: `docs/knowledge/decisions/`
- Flow: `docs/knowledge/flow.md`
- Skills: `docs/knowledge/skills/`
