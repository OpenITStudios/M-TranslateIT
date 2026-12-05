# Skill Authoring and Routing Standard

**Format:** Agent Skills open specification. A portable skill is a folder with `SKILL.md` and YAML frontmatter. The required `name` is lowercase kebab-case, matches the folder, and has at most 64 characters. A concrete `description` is required and should identify positive/negative triggers. Keep detailed procedures in the body and references only as needed.

## Ownership and naming
- Universally reusable skills are owned by AgentSkill and prefixed `oits-`. Their source lives under `skills/core/<name>/SKILL.md` and is distributed **byte-identically** to `.agents/skills/<name>/SKILL.md`.
- Domain skills remain local to product repositories and are **not** synchronized 1:1 across unrelated domains.
- A skill is a procedure, not a permission authority or new runtime/agent. The root rules and local project profile own routing and safety boundaries.
- Keep one canonical owner per behavior. Do not add a second conductor/router, duplicate core skill name or shadowing `.opencode/skills` / `.claude/skills` ID.

## Preservation during categorization and upstream research

**Non-destructive by default:** categorizing Agent Rules, consolidating general methods, refreshing external references or packaging an AgentSkill bundle must **not remove, rename, disable, replace or silently shadow** existing project Skills, agents, their activation rules or native/domain procedures. This includes independently installed Karpathy, Ponytail and similarly named assets. Enumerate actual project Skills/agent directories and nested instructions before any separately authorized target migration; make a lossless owner/conflict mapping. A reference method in the central registry is **not** proof that a project's installed Skill was migrated.

When original project Skill and centralized method guidance overlap, keep the domain owner and preserve any stricter permissions or useful behavior. Treat the original maintainer's current source as research evidence to review, not automatically executable code. Verify provenance, exact ref and relevant path, license, negative triggers and host compatibility before proposing a change. When in doubt, preserve the existing asset and mark the conflict unresolved.

## Original Skill identity and actual-use proof

Do not claim an upstream Skill is "original and active" because `AGENTS.md`, a method registry or a remote `SKILL.md` refers to it. Follow `engineering-and-review-methods.md` provenance levels: first verify publisher-owned repository, exact source commit/path/blob and bundled dependencies; **separately** verify the actual target-host installed content, effective instruction loading, relevant tool capability and task execution. Preserve license/attribution obligations for any permitted copies.

Original source `SKILL.md` alone may be incomplete: required reference files, datasets, Python scripts or MCP servers are distinct assets. A legitimate host-specific install from an official publisher may transform file paths; inspect its real output rather than guessing equivalence. Reworded internal instructions are an **adaptation**, not the unmodified publisher Skill. Do not assert an official install when a community mirror or similarly named repository is all that was inspected.

If host filesystem or instruction traces are inaccessible in the current environment, report `SOURCE_ONLY` and `HOST_INSTALL_NOT_VERIFIED` honestly; follow the project profile for any additional checks and preserve existing project Skills.

## Discoverability and activation reliability

The **frontmatter description is the first-stage routing contract**. State one concrete user goal and activation condition early; add a concise negative condition to prevent collisions. Distinguish shared Skills by their requested **deliverable** in the existing activation table, not vague words like “review”. Add a Skill only for a recurring standalone responsibility with useful procedural guidance not already supplied by the active owner. Full procedures and references belong in the body; descriptions must not promise unavailable tools.

Use the existing `decision-routing-and-ownership.md` table. A target repository's domain production Skill stays its owner; central methods support rather than replace it. **Do not force a Skill for a bounded known-owner fix.** Discovered files, host-advertised Skills and actually loaded Skills are different evidence levels.

For material changes to activation rules, author relevant **positive, negative, collision and unavailable-host** cases in the central corpus indexed by `evals/cases.json`. Static checks cover metadata and route structure, not real model selection. Correct L1 routing requires later authorized host traces for both activation and abstention; preserve original Skills, agents, permissions and holds.

## Minimal skill contract
1. YAML `name` and `description` with explicit scope.
2. Positive trigger (when to load) and negative trigger (when **not** to load).
3. Input/source ownership and prerequisites.
4. Procedure with smallest context and capability/permission preflight.
5. Required outputs, falsifiable acceptance and STOP.
6. Evidence ceiling and failure/recovery behavior.
7. References/scripts only if actually needed; scripts undergo provenance and security review.

## Skill development loop
Baseline a real failure or missing capability → identify first owner → write the smallest skill update → prepare positive, negative, collision, hold and pressure cases → run permitted deterministic checks and host-level repeated evaluations when available → compare to baseline → publish with version/provenance. If model testing is unavailable, mark the change `SOURCE_REVIEWED` and behavioral efficacy `NOT_EXECUTED`.

## Context economy and modular Skill structure

Root instructions expose mandatory gates and route to owners. A primary `SKILL.md` owns activation, procedure, permission/evidence boundaries, acceptance and STOP for a deliverable family. Keep Developing and Design; do not create separate research, review or documentation Skills. Preserve domain Skills and reuse core procedures. Load the primary and decision-relevant references only; references grant no authority.

- Reuse existing core and domain owners first. Extract a substantial specialized procedure into `references/<name>.md` only when it has a distinct trigger and useful independent detail. Do not split a short procedure merely to create a hierarchy.
- Use a direct relative Markdown link `[Label](references/name.md)` in the owning `SKILL.md` with an explicit when-to-read condition. Keep shared reference files flat, Markdown-only, with lowercase kebab-case names and no nested `SKILL.md`, reference-to-reference loading chain or recursive preload. Mandatory safety, acceptance and STOP stay in the primary/core contract.
- Register each shared reference in the existing manifest as `skill_reference`, with the same relative path in the adopted Skill folder. The package and lock must include its exact bytes. Missing required reference content blocks the affected decision; continue independent supported work and disclose the gap. A link alone is not loaded evidence.
- `assets/` and `scripts/` are optional Agent Skills conventions, not current shared bundle features. Add them only for a demonstrated need after reviewing packaging, provenance, security and actual consumers; do not create empty folders or add an executor now. Existing project-local structures remain untouched.

For AI-facing Markdown, use descriptive headings, active verbs, consistent terms and one decision or condition per rule. Put critical scope and constraints early. Use numbered steps only for required order, bullets for independent rules, tables for genuine comparisons and fenced blocks for exact syntax. State trigger → action → limit when relevant. Keep one owner per rule; repeat a short critical gate only when needed before conditional loading. Preserve exact identifiers, headings used by consumers, prerequisites, negative cases and evidence gates. Do not impose fixed word counts, forced templates or lossy compression. Compare accepted results and measured context/tool cost before claiming efficiency; smaller files alone prove neither token savings nor activation quality.

Writing references (adaptations, not behavioral proof): [Google Technical Writing](https://developers.google.com/tech-writing/course-summaries/one), [Anthropic context engineering](https://www.anthropic.com/research/effective-context-engineering-for-ai-agents), [Agent Skills specification](https://agentskills.io/specification).

## Curate reusable knowledge by decision

For substantial reference enrichment, start from a real recurring decision, failure or coverage gap. Prefer one discriminating example and exception over a larger collection of equivalent examples. Extend the existing rule owner or its conditional reference; do not make an example a second policy or create a catalog merely to store it. Keep only the useful question, applicability and negative trigger, preferred action or distinction, original source/revision and relevant license, example/counterexample, and proof boundary as needed. Separate authoritative facts from advisory techniques, candidate hypotheses and historical examples; use synthetic or publishable examples in shared guidance. A candidate example is not a validated result.

Check that the actual consumer can find the guidance from its existing owner and that it can change a relevant choice without being loaded on unrelated tasks. For consequential enrichment, use the existing evaluation owner's transfer and application checks. Do not require a new knowledge-card format, retrieval tool or an always-loaded reference list.

## External methods
Research from Superpowers, Spec Kit, OpenSpec and public prompt corpora is **method evidence**, not automatically installed skill authority. Do not vendor copyrighted/proprietary content or execute untrusted scripts by default. Track source, commit SHA, license and adaptations when material.
