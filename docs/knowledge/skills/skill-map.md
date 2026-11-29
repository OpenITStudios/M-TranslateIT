---
id: document.knowledge.skills.skill-map
class: DOCUMENT
domain: knowledge
role: GUIDE
authority: CANONICAL
lifecycle: ACTIVE
---

# TranslateIT Skill Map

Canonical project skill root:

Machine-readable skill **identity and classification** is owned by [the registry](../../../.agents/skill-registry.json). This document remains the explanatory routing map. Permission decisions are tested using [the policy](../../../.agents/permissions/permission-policy.json) and [evaluation cases](../../../.agents/evals/permission-cases.json). These do not add project skills or new runtime owners.

```text
.agents/skills/
```

Approved baseline is intentionally small:

```text
development-brief
desktop-runtime-development
desktop-ui-design-development
local-ai-runtime-development
windows-audio-runtime-development
release-packaging-development
```

## Evaluation and actual proof

Routing expectations are retained in [agent routing cases](../../../.agents/evals/skill-routing.json) and validated by `tools/repository_agent_evals.py --check`. Actual model-level routing accuracy requires external observed agent-run receipts scored with `--score`; the presence of golden cases and synthetic tests alone is not a PASS. Permission decisions continue using the separate existing permission evaluator/corpus. Preserve the six-skill baseline and the zero/one-specialist budget.

## Skill admission and procedure evaluation

Current `.agents/skills/` packages are repository-owned **instructions/data**, not executable plugins. Validate package identity, safe file types, nested references, non-executable permissions, symlinks, bounded sizes and unsafe command/priority-override patterns through `python tools/repository_skill_admission.py --check`. Do not import arbitrary Skill scripts or execute downloaded references; legitimate future code dependencies require explicit security and provenance review. This is a static gate, not proof against all prompt injection.

Procedure expectations live in [skill procedure cases](../../../.agents/evals/skill-procedure.json), linked by existing routing-case IDs. They do not replace the procedures owned by each SKILL.md. `python tools/repository_agent_evals.py --check` validates routing and procedure structures; `--score-procedures <observed-agent-runs.json>` checks externally provided disposition, owner, milestones, forbidden actions, handoff and evidence references. It cannot independently verify the underlying agent behavior. Synthetic scorer-unit tests are never external-model accuracy evidence.

## Roles

### development-brief

Complex/ambiguous development front door. Defines goal, success metric, forbidden proxy, first evidence, semantic owner, execution partition, scope, acceptance, proof and STOP condition before implementation.

### desktop-runtime-development

Current Tauri 2 + Svelte 5 desktop product/runtime shell, navigation, readiness/state mapping, settings integration and frontend↔Rust runtime facade.

### desktop-ui-design-development

Current Svelte/Tailwind/tokens/Bits UI/Lucide visual hierarchy, layout, component states, accessibility, motion and rendered visual acceptance.

### local-ai-runtime-development

Canonical Rust/CUDA inference (`EngineData/Backend/NativeCuda/`), ASR, Indonesian↔English current-source-only translation, selected ZONOS3 voice, authorized My Voice reference evaluation and native lifecycle/capability truth.

### windows-audio-runtime-development

Continuous Session Listening capture, finalized utterances, VAD/segmentation, Windows devices, Meeting Sound, virtual route and TranslateIT Meeting Microphone delivery.

### release-packaging-development

Offline Setup/payload, native CUDA/ORT DLL closure, controlled models/voice assets, provider delivery, notices/provenance, installed layout and clean-machine proof. Production Python is retired.

## Engineering methods, separate from project skills

See [the source-pinned method overlay](../../../.agents/methods/README.md) for Matt Pocock's 39 upstream SKILL.md definitions and their 114 support/skill files. These remain inert, read-on-demand patterns; no upstream method is a new agent, registered specialist, hosted executor, issue tracker or branch authority. The existing six identities, routing evals and zero/one specialist budget remain unchanged. `tools/repository_upstream_skills.py --check` validates the vendor integrity/catalog; it does **not** measure live model compliance.

## Frozen baseline rule

Do not add/rename/split/duplicate a project skill because a new framework/library/model/tool appears. A new skill requires evidence of a genuinely distinct reusable semantic capability that existing owners cannot represent without overlap.

Do not create generic `rust-expert`, `python-expert`, `svelte-expert`, `researcher`, `tester`, `profiler`, `anti-slop` or similar project skills.

## Technical helpers

Official Svelte documentation/autofixers, current primary-source library documentation, Ruff/pytest/profilers and other development tools may be used when the current semantic owner proves a need. They do not consume the one-specialist budget and do not become product authority.

## Current architecture guard

The active frontend already uses Svelte 5. The product already removed Realtime/Quality user modes, Push to Talk and Document Translation. Skill text that describes those as current architecture/product behavior is stale and must be fixed before using it as execution authority.
