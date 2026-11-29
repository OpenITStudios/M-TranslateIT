# TranslateIT

**Local-first Windows desktop translation for Indonesian ↔ English meetings.**

> **Local-only repository model:** `Local` is the sole active source, development, governance, CI, proof, and continuation authority. Source/CI presence is not proof of target-Windows runtime, GPU, audio-route, installer, or clean-machine behavior.

## Product

```text
Meeting
My Voice
Settings
```

### Meeting

Required outbound:

```text
Indonesian speech
→ final Indonesian transcript
→ English translation
→ selected Meeting voice
   ├─ Built-in Male/Female
   └─ approved My Voice
→ TranslateIT Meeting Microphone
→ meeting application
```

**Current route versus product target:** the only admitted Meeting output path on `Local` uses the standard **VB-CABLE** pair: TranslateIT renders to `CABLE Input`, and the receiving meeting application selects `CABLE Output` (VB-Audio Virtual Cable) as its microphone. The branded **TranslateIT Meeting Microphone** is a capture-only native driver *source candidate*, not installed, selected, or validated as a Windows endpoint. A source-level route match or a Live label cannot prove that Zoom/Teams received audio. See [native audio candidate](EngineData/Frontend/RustApp/src-tauri/windows/virtual-audio/README.md) and [approved provider boundary](EngineData/Backend/RuntimeAssets/AudioProvider/VBCABLE/README.md).

Optional incoming assistance:

```text
English Meeting Sound
→ final English transcript
→ Indonesian translated text
```

Normal lifecycle:

```text
Ready → Starting → Live → Stopping → Ended
```

Meeting also supports **Original Microphone** passthrough over the same selected virtual device, with source switching between Original and TranslateIT audio, one native output Mute control, and Quick Access controls. These do not introduce a second capture/Meeting owner. Live only proves this app's session state, never external meeting-app reception.

Meeting translation uses the current finalized utterance only; prior translated examples are not used as prompt context. Incoming remains context-free. Recognized Meeting turns are automatically retained in separate local session archives (not raw audio) until explicit saved-transcript deletion. A manual offline HTML export is a separate file and remains after source-archive Delete. The separate confirmed Data → Manage Meetings action includes recognized app-owned exports; external copies remain. Meeting Start fails closed if its required archive writer cannot start.

### Internal translation verification

Direct Indonesian ↔ English text requests are internal worker/developer fixtures for isolating translation from speech recognition. The application exposes no standalone Text workspace.

### My Voice

Meeting works on day one with two built-in English voice references. My Voice is an optional high-fidelity upgrade created from the user's authorized recordings:

```text
guided recording
→ replay / accept / retry
→ native reference selection and synthesis
→ held-out evaluation
→ user approval
→ approved reusable My Voice
```

Settings → Data provides source-authored selective management of local Meeting archives and verified unused native voice versions. Active/referenced/uncertain versions, recordings, datasets and backups are protected. Voice & Audio can request a local synthesized preview of the selected approved native personal voice. Cache clearing remains unavailable until disposable data ownership is verified. These are source capabilities, not Windows validation.

### Current exclusions

General History beyond the Meeting-specific Saved Transcripts surface, Document Translation, Audio Studio, Push to Talk, Pause/Resume, user-facing Realtime/Quality modes, Auto/Casual translation styles, additional languages, imported-audio/quick-clone My Voice modes, multiple normal voice engines, partial translated subtitles, incoming Indonesian TTS, and automatic mid-session Meeting Sound rebind are outside the current product boundary. Translation follows one natural baseline behavior; user-facing style modes are retired.

## Architecture

```text
Tauri 2
├─ Svelte 5 + Vite + TypeScript
└─ Rust desktop/runtime backend
   ├─ one native CUDA inference owner
   │  ├─ Qwen3-ASR
   │  ├─ Hy-MT2 Indonesian ↔ English translation
   │  └─ ZONOS3-Mini selected voice synthesis
   └─ independent CPU ONNX speaker evaluation (My Voice)
```

Canonical roots:

```text
EngineData/Frontend/RustApp/
EngineData/Backend/LocalWorker/WorkerRuntime/
EngineData/Backend/RuntimeAssets/
UserData/
```

Historical development material is retained by Git history rather than exposed as a second current source tree.

## Start here and file ownership

For ChatGPT source work use GitHub branch `Local`: `AGENTS.md` → `GITHUB_RULES.md` → [Documentation](docs/README.md) → canonical owner → source review → STOP. **No cloud inference or hosted CI/builds. All nine GitHub Actions workflows are paused under the owner override of 2026-10-20; even manual dispatch is disabled.** Local Windows build and acceptance are one later integrated phase, not incremental PC tasks.

| Root path | Single responsibility | Detail |
|---|---|---|
| `README.md` | Human entry/navigation | Domain routers, not duplicated owner rules |
| `AGENTS.md` | Mode, context, specialist budget | [.agents/](.agents/README.md) |
| `GITHUB_RULES.md` | GitHub ref, mutation, evidence and retry | Existing root policy |
| `CONTEXT.md` | Stable product/architecture orientation | No active work state |
| `CONTRIBUTING.md`, `SECURITY.md` | Contribution and trust boundaries | Existing root contracts |
| `manage.cmd`, `tooling/windows/config/requirements.json` | Toolchain policy and optional thin launcher | [Tooling](tooling/README.md) |
| `docs/` | Durable product/system/developer knowledge | [Documentation](docs/README.md) |
| `planning/` | Current development intent/next action | [Development](planning/README.md) |
| `EngineData/` | Tauri frontend, Rust/native AI runtime, model assets and developer acquisition |
| `.workspace/` | Ignored development caches, downloads, tools and staging | [Workspace ownership](docs/system/windows-workspace-boundaries.md) | [Source owners](docs/knowledge/source-ownership.md) |
| `UserData/` | Private runtime/user storage placeholders only | [Storage](UserData/README.md) |
| `tools/` | Repository/quality validation and source-derived planning | [Tools](tools/README.md) |
| `.agents/`, `.github/` | Skill/permission registry and GitHub configuration | [Agents](.agents/README.md) |

Naming and update/move rules: [Canonical Naming](docs/system/canonical-naming.md). Source is one owner per behavior; Git history carries revisions. The ignored `.workspace/` is generated development data, not another source tree or a place for private recordings; see [workspace boundaries](docs/system/windows-workspace-boundaries.md).

## Repository operating model

Read [documentation routing](docs/README.md) first for source/owner questions. Stable document identities and explicit Markdown links power a derived, bounded catalog; `python tools/repository_knowledge.py --summary` shows its current surface. Existing runtime validators remain authoritative for their respective wire contracts.

```text
AGENTS.md
→ execution context / work mode / semantic routing

GITHUB_RULES.md
→ Local-only authority / GitHub-first partition / atomic delivery / CI / security / retry / STOP

CONTEXT.md
→ current orientation

docs/foundation/
→ current product/system law

planning/development.md
→ current continuation + exactly one next step

docs/knowledge/current-validation.md
→ proof interpretation

docs/knowledge/source-ownership.md
→ responsibility → current owner

docs/knowledge/decisions/
→ durable decisions and reasons
```

Normal GitHub work follows:

```text
PIN
→ EXECUTION CONTEXT
→ EXHAUST REMOTE_GITHUB PARTITION
→ READ MINIMUM
→ DIAGNOSE
→ TOOL + TRANSFER GATE
→ WRITE ONCE
→ VERIFY + FAILURE POLICY
→ STOP
```

## GitHub Actions policy

All nine GitHub Actions workflows are currently **inactive**: their jobs are disabled, and the previously automatic `Local` push trigger was removed on 2026-10-20. Do not dispatch or re-enable them without explicit owner approval. Earlier successful runs are historical, SHA-scoped evidence, **not** test results for the current code. GitHub source inspection supplies `STATIC_SOURCE` evidence only; installed-app, GPU/audio-route, driver, and clean-machine claims require separately authorized target-Windows acceptance. `main` remains final-only; publication and promotion need explicit approval.

## Branch model

**Local-only development; `main` reserved for final results.**

```text
Local  = current development, source, governance, validation and continuation
main   = GitHub default branch; accepted final/release result only
```

Routine work lands directly on `Local` as one logical delivery. Do not create task/promotion branches or promote work to `main` until acceptance and explicit user authorization. The GitHub default branch does not determine which branch owns in-progress development.

## Development entrypoints

Canonical Windows developer surface:

```text
manage.cmd status
manage.cmd prepare
manage.cmd verify
manage.cmd build
manage.cmd test
manage.cmd package
```

`manage.cmd` is an optional developer convenience, not a step ChatGPT assigns to the user's PC during development. Existing npm/Cargo/uv/release owners remain authoritative; it does not create a second build system. Supported toolchain policy is recorded in `tooling/windows/config/requirements.json`.

Direct subsystem commands belong to an explicitly available local execution environment; GitHub source review alone never proves a build or Windows acceptance.

## Release boundary

Current controlled offline distribution uses:

```text
TranslateIT-Setup.exe
TranslateIT-Payload.7z
```

Release-source validation is performed from `Local`. Setup owns validating and installing its colocated payload, reviewed native runtime/model assets, and supported Meeting audio provider inputs. Normal users are not asked to run pip, manually extract runtime assets, or download core models.

Publishing a tag/GitHub Release is a separate explicit action and does not change repository branch authority.

## Security / contribution

See `SECURITY.md` and `CONTRIBUTING.md`. Public repository visibility does not itself grant reuse or redistribution rights; license policy remains an explicit owner decision.
