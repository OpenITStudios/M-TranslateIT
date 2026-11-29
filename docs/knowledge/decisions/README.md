---
id: document.knowledge.decisions.router
class: DOCUMENT
domain: knowledge
role: ROUTER
authority: CANONICAL
lifecycle: ACTIVE
---

# TranslateIT Decision Register

Durable decisions store **why a current rule exists**. Current product law belongs in `docs/foundation/`; active status belongs in `planning/development.md`; proof belongs in `current-validation.md`; historical detail belongs in Git history or `history-legacy.md`.

Historical rationale is retained as [historical evidence](./history-legacy.md), not current product authority.

## Current decisions

### D-001 — Local-only repository authority

`Local` is the sole active repository authority for development, governance, CI, proof, continuation, and release-source validation.

Other branches are outside the current development lifecycle and are not fallback source, proof, continuation, PR, or promotion targets unless the user explicitly changes this policy.

Reason: the team explicitly works only from `Local`; repository mechanics must not create a second active authority or silently promote state elsewhere.

### D-002 — One desktop product and one canonical native inference runtime

Keep one Tauri/Rust desktop application, one scheduler and one native CUDA owner for Qwen3-ASR, Hy-MT2 and ZONOS3-Mini. The approved native cutover supersedes the Python worker implementation. Parallel normal engines/fallback stacks require a new explicit product decision. Source: `EngineData/Backend/NativeCuda/`; native acceptance remains held.

### D-003 — Reliable translation before feature breadth

Meeting/Text reliability, completeness, understandable translation, and safe delivery outrank additional modes/workspaces/automation.

### D-004 — One Meeting lifecycle authority

The Rust Meeting session/runtime owner controls Ready → Starting → Live → Stopping → Ended, stale-work rejection, and safe Stop/Close behavior.

### D-011 — Svelte 5 desktop architecture is current

The active frontend is Svelte 5 + Vite + TypeScript inside Tauri 2, with Tailwind CSS 4, semantic CSS tokens, selective Bits UI, and Lucide Svelte. This is current architecture, not a pending migration.

### D-019 — Native CUDA inference; capability failures remain truthful

The normal AI pipeline requires admitted native CUDA. Missing device/model/closure or backend failure blocks inference, not automatic CPU/cloud fallback. CPU audio preprocessing, Silero and independent ONNX speaker evaluation remain distinct owners; application startup and Original Microphone do not require AI inference.

### D-020 — My Voice is one approved native reference-based upgrade

My Voice uses authorized guided recordings, native reference selection, independent speaker evaluation, held-out samples and explicit approval. The current ZONOS3 route replaces personal GPT-SoVITS training, not the user's saved recordings/versions/checkpoints. Preserve historical data without activating a legacy engine.

### D-021 — Standard VB-CABLE is the initial Meeting audio-provider direction

Provider delivery is a release boundary; detection/configuration/use remains Windows-audio runtime ownership.

### D-022 — Shared GitHub operating discipline

TranslateIT follows the same reusable governance discipline as PRD-Creator/BuildIT, adapted to its Local-only branch model:

```text
PIN
→ EXECUTION CONTEXT
→ GitHub-first partition
→ READ MINIMUM
→ DIAGNOSE first wrong owner
→ TOOL + TRANSFER GATE
→ WRITE ONCE
→ VERIFY + FAILURE POLICY
→ STOP
```

Domain-specific proof contexts are `REMOTE_GITHUB | LOCAL_CODE | TARGET_WINDOWS`.

### D-023 — Offline Setup + colocated payload

Controlled distribution uses one user-facing Setup plus colocated payload files. Users do not manually operate Python/pip/core-model setup.

### D-033 — Meeting utterance-scoped context

**Current decision:** Outbound Meeting translation uses the current finalized Indonesian utterance only; incoming Meeting translation uses the current finalized English utterance only. Previously committed translated pairs are **not** injected as prompt examples in either lane. Text remains independent of Meeting context.

**Authority:** [PR-045](../../foundation/02-product-requirements.md) and the current canonical worker/Meeting source. The earlier three-pair outbound-context proposal is retained in [historical decisions](./history-legacy.md) as superseded rationale, not a live feature requirement. Future incremental processing may use source fragments from the **same** current utterance only after its separate semantic/audio acceptance gates.

### D-034 — Current product direction locks

- one canonical translation pipeline;
- no Realtime/Quality user modes;
- internal text verification only; no document translation;
- Indonesian ↔ English only;
- full English UI;
- personal/owned-machine distribution;
- Built-in Male/Female Meeting voices available without training;
- My Voice optional after explicit approval.

### D-035 — Built-in voice source provenance

Built-in references are LibriSpeech/OpenSLR-derived CC-BY-4.0 material with exact source/utterance/hash metadata. They are **not** described as public-domain material.

### D-036 — Stability-first realtime latency architecture

**Native cutover qualification:** The earlier full-WAV/Python/GPT-SoVITS implementation references below are historical rationale only. Current Phase A uses complete owned native PCM; Phase B/C remain evidence-gated and Phase D streaming remains held under the current [latency architecture](../../foundation/04-realtime-latency-architecture.md). No legacy fragment mode is authorized.

**Context:** current outbound correctness is strong, but synchronous playback can make later utterances wait behind earlier audio, repeated native output setup may add jitter, repeated Start proof may cost warm-start time, and GPT-SoVITS supports fragment return that could reduce first-audio delay.

**Decision:** keep one canonical worker and one Meeting lifecycle owner. Optimize in isolated, evidence-gated phases: (A) one-ahead bounded AI→playback decoupling while retaining full-WAV delivery, (B) persistent per-generation native output stream only if delivery remains material, (C) functional AI proof rebinding only under exact runtime/model/actor identity plus invalidation epoch, and (D) GPT-SoVITS `return_fragment=True` only after safer phases when TTS remains dominant and target quality parity is proven. `docs/foundation/04-realtime-latency-architecture.md` owns the detailed architecture contract.

**Why:** this removes avoidable waiting while keeping translation/TTS quality, output ordering, at-most-once delivery, bounded memory, Stop semantics, and truthful readiness intact.

**Tradeoffs / not chosen:** reject unbounded pipelines, parallel TTS engines, a second worker, automatic uncertain replay, broad mid-session output recovery, `streaming_mode=True`, lower-quality fixed chunks, user-facing Realtime/Quality modes, and weakening Start checks to file presence.

**Evidence / proof boundary:** REMOTE_GITHUB can prove source bounds/order/identity/cleanup contracts. TARGET_WINDOWS is still required for real latency, native callback/device stability, meeting-app reception, resource pressure, and voice-quality claims.

**Follow-up owner:** `meeting_session.rs` for lifecycle/handoff, `engine/audio/meeting_output.rs` for playback/output ownership, `helper_bridge.rs` for proof identity/rebinding, and the canonical WorkerRuntime voice owner only if fragment delivery becomes evidence-justified.

### D-037 — Manual-only CI with Local as repository authority

**Context:** automatic push/PR verification repeatedly interrupted GitHub-first source development, while the GitHub default branch remained `main` although the source authority is `Local`.

**Decision (current, subject to D-046):** all eight workflow definitions remain `workflow_dispatch` only, but **hosted CI is inactive and not used**. `Local` owns development; GitHub default `main` is final-only. Do not change default branch, copy unfinished files, create trigger branches or run hosted execution. Keep workflow definitions as historical/source contracts only.

**Why:** prevent CI queues and repeated runs from becoming a completion prerequisite. Avoid duplicate workflows, trigger-only commits, and parallel branch authority.

**Tradeoffs:** no automatic or manual hosted CI is performed. The absence of an executable result remains UNKNOWN; source-only checks never prove compilation or installed behavior. A later single local build/package/native acceptance phase supplies those higher proof levels.

**Owner:** `GITHUB_RULES.md`, `.github/workflows/`, and the repository CI verifier; GitHub settings are external administration.

### D-038 — Source-grounded, commit-based work continuity

**Context:** source development crosses short ChatGPT/Codex sessions, while plain chat history and a mutable active-next-action document cannot safely reconstruct every prior decision.

**Decision:** material logical commits record `Work`, `State`, and actual `Proof`, with `Decision`, `Unresolved`, and `Next` only when applicable. Cold start is read-only, recovers relevant topic commits, and verifies their meaning against current canonical source before resuming. Current active continuation remains owned by `planning/development.md`; Git history owns older revision-scoped evidence.

**Why:** recover development accurately without extra state databases, heartbeat commits, duplicate TODO documents, or reliance on inaccessible chat context.

**Tradeoffs:** commit metadata is not an executable test, automatic issue tracker, or permission to resume another lane. Legacy commits without trailers are interpreted only from their source diff and actual evidence.

**Owner:** `GITHUB_RULES.md`, `AGENTS.md`, and existing continuation documentation.

### D-039 — Evaluate existing agent routing without inventing new skills

**Context:** TranslateIT already has six canonical project skills and a path/action permission corpus; a skill registry alone does not prove correct model behavior on bilingual, negative or cross-owner requests.

**Decision:** retain the six current skills. Add provider-neutral routing expectations and a read-only scorer for external observed decisions, while preserving permission evaluation as a separate canonical owner. Neither synthetic scoring nor registry presence is model execution evidence.

**Why:** improve misrouting detection without spawning an extra router, general-purpose agent, state database or duplicated specialist policy.

**Tradeoffs:** actual routing accuracy remains unmeasured until real provider-run receipts are supplied; source/corpus verification has a lower proof ceiling.

**Owner:** `AGENTS.md`, `.agents/evals/`, `tools/repository_agent_evals.py`.

### D-040 — Ephemeral source dependency graph, not a second runtime owner

**Context:** the bounded impact planner knew only four explicit interop contracts and literal test references, so normal Rust/TypeScript/Python import consumers were not visible during affected verification.

**Decision:** derive a bounded, in-memory source-import graph from current source only, and integrate it with the existing `tools/repository_impact.py` and canonical `tools/interop-contracts.json`. Do not persist a graph, create a second source registry, or infer runtime/type semantics from static imports.

**Why:** surface transitive consumers for targeted tests while preserving immutable canonical source and the one-owner boundary.

**Tradeoffs:** unknown/dynamic imports, macro-generated dependencies and protocol semantics remain partial evidence requiring conservative review or broader verification; result is never executable proof.

**Owner:** `tools/repository_dependencies.py` parses source; `tools/repository_impact.py` owns affected verification planning.

### D-041 — Explicit affected execution with exact-SHA source evidence

**Context:** the source-dependency graph and existing cross-language impact planner recommend affected tests, but prior work only inspected source and could not run matching executable regression evidence in GitHub-only contexts.

**Decision:** add one opt-in, bounded affected-check executor `tools/repository_verification.py`. Select existing canonical Node validators, repository Python tests, targeted TypeScript/pytest regressions and optional offline Cargo checks without arbitrary shell commands or new CI triggers. Execute only against a clean, exact-SHA `Local` checkout when the user explicitly requests `--execute`.

**Why:** reduce redundant full-suite execution while preserving a truthful source-test proof boundary, permission preflight, and fail-fast diagnosis.

**Tradeoffs:** targeted PASS is not a complete transitive dependency, native Windows, installer, or release PASS. Missing tools, partial import edges, omitted tests and altered worktrees keep the overall result incomplete. Offline flags do not sandbox repository-authored test code; actual execution still requires informed operator authorization.

**Owner:** `tools/repository_verification.py` executes selected checks. `tools/repository_impact.py` remains the read-only plan owner; `GITHUB_RULES.md` owns policy and CI boundaries.

### D-042 — Data-only Skill admission and evidence-gated procedure evaluation

**Context:** the six existing TranslateIT Skills had routing expectations but lacked nested package safety checks, distinct procedure collision/pressure cases, and externally scored procedure receipts.

**Decision:** keep Skill identity/classification in `.agents/skill-registry.json`, procedures in each existing `SKILL.md`, routing expectations in the current evaluation corpus, and permission authority in the current policy. Add `tools/repository_skill_admission.py` as a static data-only supply-chain gate. Extend the existing `tools/repository_agent_evals.py` with linked procedure cases and external receipt-consistency scoring; add no seventh skill or execution framework.

**Tradeoffs:** static scans cannot exclude all prompt injection or prove model obedience. User approval, release authority, actual target evidence and external network/code execution remain separate gates; receipts cannot be promoted to behavior proof.

**Owner:** existing Skill/registry/permission owners, `.agents/evals/skill-procedure.json`, and the two canonical repository verification helpers.

### D-043 — GitHub source work and bundled Windows acceptance (execution superseded by D-046)

**Context:** TranslateIT is eventually installed on a Windows PC, but incremental development and proof of source changes do not require the user's device.

**Decision (updated by D-046):** perform ChatGPT-owned source review and repository edits through GitHub `Local` only, without hosted/cloud compute. Never make per-change PC testing, tool installation or artifact upload a routine handoff. Keep genuinely native-only claims `UNKNOWN / NOT EXECUTED` until an integrated test-ready candidate has reviewed product coverage, resolved known blockers, matching feasible source/integration proof, controlled installable inputs, and one grouped acceptance plan. Actual device, audio, GPU, meeting-app and clean-install outcomes remain native acceptance, not source PASS.

**Tradeoffs:** no invented test success or premature "ready to test" while critical execution evidence is missing; inability to run one proof does not block independent source-verifiable work. Final Windows acceptance is still required before accepting the finished product.

**Owners:** root `GITHUB_RULES.md` owns ChatGPT execution/transfer; `docs/knowledge/development-discipline.md` owns proof escalation; `docs/knowledge/operations/target-windows-performance.md` owns candidate admission and grouped native procedure. Existing skills inherit the root policy.

### D-044 — Semantic documentation routing and planning separation

**Context:** TranslateIT had stable product documents, skill rules and verification contracts, but an oversized workflow document mixed application architecture into execution rules, and active continuation lived under durable documentation.

**Decision:** keep `docs/foundation/` as product law, `docs/knowledge/` as established development/proof/decision/runbook ownership, and `docs/system/` for distinct durable repository/application architecture. Route through stable frontmatter IDs and explicit links. Move the one active next step to `planning/development.md`, outside the document Catalog; extract ApplicationRuntime architecture from the work-flow document into one actual system owner. Preserve the current `EngineData/`, `UserData/`, `tools/` and `tooling/` responsibilities rather than copying Minecraft-specific folder names.

**Reason:** same one-owner, minimum-context, zero-waste and recoverable-GitHub governance standard as Lazy-Developer, with product-specific paths and fewer duplicate authorities.

**Tradeoffs:** source reviewers must update all affected docs and tooling references together. No automatic model/workspace/release success follows from a documentation reorganization; persistent `workspace/` and `experiments/` are not created without real tracked content. Git history retains the superseded path.

**Owners:** [System router](../../system/README.md), [Documentation router](../../README.md), `planning/development.md`, `tools/repository_knowledge.py` and `tools/verify_repository.py`.

### D-045 — Reuse declared cases for zero-waste conformance

**Context:** Batch 5 required measurable routing/context/affected-review discipline without duplicate model-evaluation fixtures, agents, benchmark state, automatic CI, or user-PC tests.

**Decision:** `tools/repository_benchmark.py` consumes the existing agent routing/permission/procedure corpora, read-only context/document planners and conservative impact planner. It reports actual counts of selected contexts, conformance with *declared* cases and explicit unknown proof. Source-import graph inspection is opt-in, and benchmark output is ephemeral JSON on stdout rather than a persisted status database.

**Tradeoffs:** a synthetic/declarative replay cannot prove that ChatGPT selected a skill correctly on a real task, obeyed a procedure, improved token/runtime cost, or exercised a Windows meeting. Actual external model-run receipts, executable regression suites and native acceptance remain independent proof requirements.

**Owners:** [Zero-Waste Execution](../../system/zero-waste-execution.md), `tools/repository_benchmark.py`, `tools/tests/test_repository_benchmark.py` and the existing independent evaluation/impact owners.

### D-046 — No-cloud execution; GitHub is source control only

**Context:** The user explicitly ruled out cloud usage for TranslateIT. Earlier repository-policy wording incorrectly implied hosted test runners and cloud computing, even though the product is a Windows-local AI application.

**Decision:** GitHub `Local` is used only for source/version management, review and commit history. The product's ASR, translation, TTS and My Voice inference run in its installed local runtime; no cloud AI service, hosted build runner or GitHub Actions dispatch is part of the current workflow. Keep existing workflow definitions manual-only but **inactive**. Advisory permission preflight denies `ci-dispatch`, `hosted-compute` and `cloud-inference`. A new explicit user decision is needed to change this policy.

**Acceptance:** source changes may receive only honest GitHub source/static evidence. No user-PC build or device test per commit. After complete source integration, resolve known source blockers and prepare locked inputs; then carry out one coordinated **local build → package → install → native acceptance** phase. Before its build step actually succeeds, call the result a source-integrated candidate, not an installable/release-ready artifact.

**Tradeoffs:** without cloud and before the local integrated phase, compiler, dependency, performance, model and installed-app PASS are unavailable. Do not fabricate executable evidence or block unrelated source improvements. GitHub publication/updater release remains a separate explicitly approved action, not cloud inference.

**Owners:** `GITHUB_RULES.md` (repository policy), `AGENTS.md` (routing), `.agents/permissions/permission-policy.json` (advisory action denial), `docs/knowledge/current-validation.md` (proof), and `docs/knowledge/operations/target-windows-performance.md` (grouped local admission).

### D-047 — One native local speech detector before finalization

**Context:** energy-only admission accepted synthetic noise and missed quiet speech. ASR no-speech confidence did not separate the reproduced noise from legitimate quiet speech. A developer-only 130-control local comparison supported neural speech presence, and the owner explicitly approved canonical Silero integration on 2026-10-26.

**Decision:** the Rust audio owner uses one CPU Silero detector before its existing finalizer, via bounded callback-to-CPU PCM transport. Per-lane recurrent/context state resets on source discontinuity, format loss and Stop; failure is explicit. Already-finalized WAVs still enter ASR with worker VAD disabled. No second Python process, parallel detector or energy-only runtime fallback is authorized. Model/DLL sizes/hashes are pinned; runtime downloads are disabled.

**Why / tradeoffs:** speech likelihood replaces loudness as admission; clipping, minimum speech and bounded overflow/finalization remain separate responsibilities. Native ONNX Runtime adds a Rust binding and relies on pinned assets already present in the private worker package set. A tone is rejected as non-speech and can no longer stand in for classified-utterance overflow proof. Separate overflow fixtures retain that safety contract.

**Evidence boundary / follow-up:** Current Validation owns exact executed receipts. Synthetic/model/source results do not prove installed delivery, physical microphones, music/fan rejection, endpoint timing or receiving-app behavior. Audio owns inference/transport/lifecycle; release packaging must validate private-runtime assets and notices before installed acceptance.

## Recording policy

Record a durable decision only when architecture/workflow/reasoning must survive sessions, multiple owners depend on it, a meaningful tradeoff exists, or an old method is explicitly superseded.

Minimum shape for substantial new entries:

```text
Context
Decision
Why
Tradeoffs / not chosen
Evidence / proof boundary
Follow-up owner
```

Do not create a decision entry for ordinary wording changes, straightforward bug fixes, or generated artifacts.

## Historical register

`history-legacy.md` preserves the former monolithic decision log. It is historical evidence and may contain superseded branch/product language.
