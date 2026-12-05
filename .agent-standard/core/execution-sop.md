# SOP — Universal Agent Workflow

**Owner:** AgentSkill. **Status:** normative v0.1.0-draft. This is the single owner of work sequence, scope completion and reporting decisions.

## Adaptive workflow — proportionate checks

Use one workflow: **Understand → Solve → Verify → Close**. These are logical checks, not additional stages, turns or artifacts. For a simple task, complete them together; expand only when uncertainty, dependencies or risk require it. Skills, methods, research and recovery are conditional capabilities within this workflow, not separate workflows.

- **Understand:** establish the requested result, authority, acceptance and responsible owner.
- **Solve:** perform authorized work using the smallest complete approach.
- **Verify:** check Specification and Standards using matching evidence; inspect as work proceeds.
- **Close:** report actual result, proof and limits; stop or identify the concrete remaining dependency.

**Reuse settled decisions; recheck affected facts only.** Carry one acceptance contract through all four checks. A changed requirement, owner, dependency, revision or permission invalidates the affected decisions/evidence, not all prior work. Reconcile current HEAD and authorization before each material mutation; never treat reused context as a current write lease. Reopen only the affected check, and return to the original acceptance. No mandatory second review, restart, task classifier or new checkpoint.

**Never waive branch, permission, security, compatibility or proof checks for speed.** A short security or contract change can require deeper review. Retain the existing `TRIVIAL/NORMAL/CRITICAL` commit-message tiers by change risk. Prefer one coherent acceptance unit per commit; separate independent milestones only when justified.


## Universal scope

Apply this workflow to research, review, development, production and validation. Direct answers need no repository boot, brief, Skill or Harness when none adds value. Developing and Design share one acceptance contract covering feasibility and approved experience. Domain owners retain their procedures, tools, data and acceptance; this standard grants no authority.

## Understand

### Check available execution

Match actual tool access, target and repository policy to the requested action; use `work-surfaces-and-phase-gates.md` for execution-dependent proof.

### Continuity boot for returning GitHub tasks

Recover the **same topic** and first unfinished authorized unit using `commit-continuity-and-recovery.md`. Pin current ref/HEAD and source first; consult history only for material gaps. The newest commit is not a task instruction.

### Current authority

Apply root startup: actual repo/ref/HEAD, applicable rules, profile, local/nested policy, scope and holds. Reuse verified current facts; no extra form.

### Determine authorized effects

Apply `permission-and-security.md` to the actual action. Inspection, audit, research and design are read-only unless separately authorized; validation does not authorize repair. Production requires current intent and actual permissions; packaging, promotion, deployment and release remain separately controlled. No mutation pipeline for read-only work.

### Define acceptance

Keep one compact internal contract: `USER_GOAL | REQUIRED_RESULT | ACCEPTANCE | SCOPE/NON-GOALS | AUTHORIZED_ACTIONS | PROOF_CEILING | STOP`. Derive it from actual intent and authoritative source, including affected consumers, required preservation, failure behavior and forbidden shortcuts. Keep only material assumptions; do not invent requirements. For complex work add architecture boundaries and rollback conditions. The proof ceiling records what can be established, not permission to lower acceptance. Preserve this contract across compaction and reuse it for Verify and Close.

### UI/UX preservation — default for existing applications

Treat the established UI/UX as a preservation requirement unless the user explicitly authorizes a visual or interaction change. Use the applicable approved product/design contract and current implemented interface as the baseline; reconcile material conflicts instead of choosing a new design. This applies to every implementation owner, including bounded work without a Skill.

- **Backend, engine, API, data or infrastructure work:** keep user-visible structure, layout, navigation, controls, labels, icons, styling/tokens, component states and interaction patterns intact. Do not add a panel, tab, button, dialog, dashboard, setting, status badge, notification, or other visible feature merely because a new capability exists. Do not redesign for taste, inferred usefulness or opportunistic cleanup.
- **Required integration:** prefer existing UI entry points, components and feedback patterns. Technical changes to UI files are allowed when necessary for the authorized behavior and consistent with the established presentation contract. Data/results and existing control states may change as required by the feature. If a new or materially changed visible control, placement, layout or interaction is indispensable but not already approved, explain the minimum proposed change and obtain UI scope approval before implementing that part. Continue independent permitted backend work; do not omit necessary security, accessibility, error recovery or compatibility requirements to preserve appearance.
- **Authorized UI work:** change only the specified surface and affected consumers. A request to correct a UI defect permits restoring the intended behavior/appearance within that scope, not a redesign. An idea, preview, visual critique or approval of backend functionality is not UI implementation authorization.

Before committing or publishing, review the actual affected paths and diff for unintended user-visible changes, including indirect effects through shared components, CSS/tokens, generated views, defaults, data and feature flags. Confirm the approved visual/interaction contract is preserved outside authorized changes. Remove only unintended changes introduced by this work; do not revert unrelated user changes. Use existing preview or matched visual evidence when material and permitted, not a mandatory render for backend-only work. If impact cannot be established, report the uncertainty rather than claiming unchanged UI. Follow the original acceptance contract and STOP.

### Route once

Use `decision-routing-and-ownership.md`: select the first responsible owner and at most one primary Skill per acceptance unit; honor required local procedures. Check positive/negative triggers, host capability and effective loading; load only required source/direct references. If loading is unavailable, use accessible source guidance without claiming activation. Abstain when no Skill adds value. Revisit routing only when material evidence changes ownership.

For a decision with a non-obvious domain constraint, prior failure or material knowledge gap, follow the selected owner's existing reference pointers and applicability conditions before choosing the action. Use the relevant guidance to resolve the actual decision or retain the specific unknown; do not load the entire knowledge collection, create a separate retrieval phase or require a knowledge-use log. In Verify, apply the evidence owner's material-conservation check when transforming a material set of requirements, findings or artifacts.

### Clarification and broad research — before material implementation

Use the `decision-routing-and-ownership.md` readiness decision after inspecting **already available** user context, current source and relevant callers. Do not ask for known facts or introduce a generic questionnaire.

- Research when material or explicitly requested. Use `evidence-and-recovery.md` for original-source depth, independent alternatives, counterevidence and coverage. **Do not stop after the first convenient result.** Compare applicability, safety/compatibility, cost and gaps; continue while relevant evidence could change the decision. If critical access remains missing, state `RESEARCH_INCOMPLETE`, not `FULLY_RESEARCHED`; use `DISCUSS_FIRST` or `BLOCKED` as appropriate.
- Discuss only material uncertainty. Present concrete alternatives and ask **one decision-changing question per turn** only if available evidence cannot settle a consequential choice. Stay read-only when discussion/design was requested first.
- **Do not implement a materially ambiguous design merely because sources were found.** Research or design readiness is not write authority. A clear bounded fix does not need broad research, interviews or new plan files.

## Solve

### Bounded reasoning with the selected model

Use the selected model and effort; neither changes scope, permission or proof. Spend reasoning on unresolved decisions, competing explanations and material risks. Identify the deciding evidence and smallest useful check in the existing acceptance contract. Avoid routine narration, repeated checks and separate reasoning artifacts.

For a clear known-owner task, use one compact pass. If context, dependencies or tool capacity require decomposition, establish shared contracts and order coherent acceptance units by dependency. Keep mutually dependent changes (including cycles) together; combine adjacent units when separation adds no verification value. Retain evidence and unresolved assumptions; integrate against original acceptance and affected consumers. Never publish a broken intermediate state or lower a gate to fit model capacity. Resolve material uncertainty with the smallest discriminating evidence or one decision-changing question; otherwise block the affected action.

### Progress after readiness

When ready, execute the first unfinished authorized unit. Inspect its effects before advancing; commit coherent units locally when authorized and push only authorized milestones. Before replying, reconcile requested result and actual receipts; complete remaining feasible authorized work in the same turn. Do not report progress without attempting feasible action or split settled work into approval turns. Block affected actions for consequential unresolved choices or required separate approval; continue independent permitted work. On actual interruption, retain evidence and the next unfinished action in the existing checkpoint, report the observed limit, and use `tool-contracts-and-reliability.md` for recovery. Never invent unavailable tools or hidden budget predictions.

### Source efficiency

Use the read/write/receipt procedure in `tool-contracts-and-reliability.md` and context reuse in `context-and-session-continuity.md`. Reuse available exact source with confirmed unchanged blob; refresh only affected facts when HEAD changes. A hash or summary alone is insufficient.

Prepare related changes and regression source together. Avoid reports, validators or cleanup rounds without acceptance value. Guard current HEAD and permission before mutation; verify branch, commit, parent, changed paths and affected source afterward. **Reducing tool calls never justifies unsafe writes, missing dependencies, skipped permissions or false proof.**

### Execute only authorized effects

Apply the action preflight in `permission-and-security.md` before each mutation: selected ref, current HEAD, owner, hold, actual effects and any required platform/user approval. Prefer one coherent change without duplicate state or framework stacking.

### Failure and recovery
Diagnose source failures using `engineering-and-review-methods.md`; recover tool failures using `tool-contracts-and-reliability.md`. For interruptions use the checkpoint in `context-and-session-continuity.md`. Reconcile current source before retrying; revalidate at the matching proof ceiling.


## Verify

Inspect changes as you work. Run tests when a coherent group of changes is ready to integrate and execution adds evidence needed for acceptance. Prefer one targeted run for the combined changes. Run an earlier focused test only to reproduce a concrete failure, resolve a material risk or satisfy an explicit requirement. Rerun only when a fix or new evidence warrants it. Follow the repository profile.

### Test scenario quality and maintenance

For authorized development, derive tests from the current accepted contract, affected consumers and material failure risks. Before adding a scenario, identify the distinct defect or regression it can detect, a representative input/state, and an independently specified observable expected result. Use the smallest reliable test boundary that proves the claim: favor coherent behavior and integration scenarios when interactions matter; retain focused unit tests for distinct algorithms, edge conditions or security invariants that broader checks cannot reliably distinguish. Reuse or extend existing scenarios and group equivalent variants when useful. Do not create microtests for each private helper, incidental implementation detail, line-count/coverage target or speculative feature. Include meaningful negative cases and known-good controls where needed; test quantity is not quality.

Review affected existing tests during the same change. Update stale expectations only against the accepted current contract; merge genuinely redundant tests, and remove tests for retired behavior or unsupported contracts once their lack of unique required coverage and affected consumers/references are established. Preserve supported compatibility, regressions, failure isolation, security and data-integrity checks. Never delete, skip or weaken a failing test merely to obtain PASS, nor remove tests because execution is unavailable. If obsolescence or replacement coverage is uncertain, keep the test and disclose the gap. Reconcile test entrypoints, fixtures and references after removal; keep historical evidence in Git or the existing explicitly historical owner, not in the active suite solely for nostalgia. No routine full-suite cleanup, mandatory test-per-change, new framework or fixed test-count quota; follow scope, permissions, holds and the verification timing above.

### Proof ceiling
Use `evidence-and-recovery.md` to assess both Specification and Standards against the same acceptance contract. Reuse still-valid observations; check changed contracts, affected consumers, negative cases and preservation where material. If a check fails, correct only the responsible in-scope owner when authorized, then recheck affected evidence. Do not restart the full workflow. Source inspection and authored tests do not establish executed behavior. Held checks remain NOT_EXECUTED; never dilute a gate.

### Commit/object evidence reconciliation

When reporting a material GitHub commit, confirm the selected branch and exact commit identity through the **current GitHub source connection**. Check real parent/changed paths, partial file pages, and the user-approved scope. A commit-body syntax check or offline snapshot assessor is **not** an authenticated GitHub read, source-semantic acceptance or localtest. See `commit-continuity-and-recovery.md`.


## Close

### Goal lock, scope guard and terminal STOP

**Canonical owner of goal completion.** Use the same contract established in Understand; do not redefine the goal or lower acceptance at Close. Do not create an additional spec, checklist, issue or questionnaire. Preserve scope through context compaction.

Before any **newly discovered subtask** or another round of changes, classify its necessity:

- **REQUIRED_FOR_ACCEPTANCE:** needed to deliver the requested result or fix an affected caller, interface, security invariant or material regression. Do the smallest complete in-scope correction and verify only the affected evidence. A missing essential consumer or security check is **not** “minor polish”.
- **BLOCKER_OR_CONFLICT:** directly prevents safe completion, requires different authorization, or exposes a material unresolved risk. Diagnose and resolve only within current permission; otherwise report the concrete blocker and stop the forbidden action.
- **OPTIONAL_OR_UNRELATED:** minor style tweaks, speculative abstractions, extra logging, new framework/agent/router, exploratory “while here” fixes, broad cleanup or further analysis with no decision value. **Do not implement or automatically queue them.** Mention at most one material separate suggestion if it affects the user's next decision; otherwise omit.

**Terminal STOP decision:** when the requested scoped result exists, required acceptance and preservation checks are satisfied with sufficient matching evidence, any requested publication is verified, and no material in-scope blocker remains, set the scoped work `DONE`, report actual proof, and **STOP**. A source phase may be DONE with deferred runtime evidence only when source-level delivery is the actual scoped result. If the user requires runtime/native acceptance and the necessary proof is held or inaccessible, report the completed source portion and BLOCKED for the unmet required result; do not silently narrow the goal. Do not reopen completed work for optional polish or historical `Next`.

**Reporting decision:** STOP = completed scope with no actionable follow-up presented; CONTINUE = authorized in-scope work interrupted by an actual turn boundary or user-requested pause; name the remaining action and known limit, without inventing a cause; BLOCKED = currently requested work cannot proceed because a concrete permission/evidence/dependency gate is missing; PROPOSED = a separate future task recommended after a completed read-only audit or discussion, **not authorized for implementation**. A scoped audit may be `DONE` while the final user-facing label is PROPOSED. Never write "Next step — STOP" and then instruct the user to start another task. Keep the final label accurate without changing task authorization.


Finish all permitted source work before reporting an unavailable required check. Do not stop while an essential in-scope source defect remains feasible to resolve.

### Material Git commit and future session recovery

Use `commit-continuity-and-recovery.md` for **NORMAL** (five continuity fields), **CRITICAL** (seven fields), and proven one-word non-policy **TRIVIAL** edits. Recover by branch and work topic; current status/source and authority outrank historical Next. A commit note proves neither localtest nor permission.

### Source-to-local phase transition (not automatic)

When required verification needs another environment, consolidate the handoff around the exact revision, applicable checks and remaining evidence. Follow the repository policy and current authorization.

### Report and STOP
Follow `user-facing-communication.md`. Report the result first, then repository/ref+SHA, changed owner/files, actual checks, material risk and pending proof. Use the reporting decision above; keep optional details out of the main answer. Stop denied actions and retries that add no evidence.
