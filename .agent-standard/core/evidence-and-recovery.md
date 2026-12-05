# Evidence, Quality and Recovery Contract

## Proof taxonomy
| Label | Allowed claim | Not allowed |
| --- | --- | --- |
| `SOURCE_REVIEWED` | Exact files/commit inspected; source-level invariant checked | Runtime working |
| `SOURCE_COMMITTED` | Change committed; exact resulting SHA known | Tests passed |
| `TEST_AUTHORED_NOT_RUN` | Test cases or scripts prepared | Test successful |
| `EXECUTED_TEST_PASS` / `EXECUTED_TEST_FAIL` | Executed test and its actual result with runner, inputs and revision | Unexecuted host or native acceptance |
| `LIVE_TARGET_VERIFIED` | Actual connected target tested and observed; target identity and revision recorded | Transfer proof to a different host/version |
| `NOT_EXECUTED` | Evidence unavailable, tool absent, or testing held | PASS, CERTIFIED or READY |

Never invent an execution receipt, approval, performance number or claim of observed behavior. Source at one SHA and tests at another SHA are not a matched proof unless the equivalence is established. For evidence dependent on external state, identify the relevant environment, dependency/version, configuration or observation time; invalidate affected claims when those conditions change or cannot be established.

## Surface and phase labels — never confused with test PASS

- `SOURCE_IN_PROGRESS` / `SOURCE_READY_FOR_LOCAL` are **architecture/source phase statuses**, not proof that an application was built or executed.
- Report deferred local checks when the target environment or authorization is unavailable.
- `LOCAL_VALIDATION` requires an observed user-PC agent host, actual local tool context and user-selected transition. `LOCALLY_VERIFIED` requires matched actual executed evidence.
- A source-only review gives source evidence. A runtime or native claim requires an observed result from a matching, permitted executor.

## Minimum evidence receipt
`taskId; repository; branch/ref; headSHA; actor/host; changedOwners; action; testCommandOrObservation; outcome; evidencePointer; limitations; unresolved; timestamp(if actually observed)`.
The receipt is a reporting schema, not a command to create a separate status database for every task.

## Quality gates
1. **Standards adherence:** authorization, selected branch and core invariant preserved.
2. **Specification fit:** changed behavior satisfies the actual user goal, not a proxy metric.
3. **Preservation:** impacted consumers, interfaces, data safety and expected negative behavior checked.
4. **Proof fit:** test tier matches the claim and target context.
5. **Efficiency:** no redundant rounds or newly invented scaffolding with no decision value.

A completed source change may be `SOURCE_COMMITTED + NOT_EXECUTED`; that is a legitimate bounded result when execution is unavailable. Mark remaining evidence explicitly.

## Evidence integrity: observations, inferences and meaningful checks

For a **material source claim** retain the smallest decisive facts: `CLAIM | OBSERVED_SOURCE/RECEIPT | REVISION | COVERAGE | LIMIT`. Distinguish `OBSERVED` (actual GitHub/tool result), `INFERRED` (a plausible but not uniquely established explanation) and `UNKNOWN` (source/evidence unavailable). An assistant's assertion, commit message, passing text search or created test is not independent proof that the user's outcome works. Bounded known-owner fixes do not need a new report, database or ceremony.

For non-obvious causes, use `engineering-and-review-methods.md` to compare competing explanations and obtain discriminating evidence. A proven source defect does not establish its causal contribution to a runtime outcome. After mutation verify exact HEAD/commit and changed owner before claiming `SOURCE_REVIEWED`; invalidate affected old evidence.

For material verification, derive expected behavior from the authoritative contract and user acceptance, not solely from the implementation under review. Choose a discriminating counterexample or independent observation where feasible; tests sharing the implementation's unverified assumption cannot establish that assumption. Verify relevant postconditions and preservation, and distinguish a source-level check from unavailable runtime evidence. Do not require another reviewer or repeated review when existing independent evidence is sufficient.

**Validation of validation:** checking `includes("STOP")`, required headings or counts verifies structural presence **only**, not policy direction or model behavior. For an existing material static gate, author a *small negative control* that keeps the label but removes or inverts the operative prohibition; a useful validator should reject it **when executed**. Include the unchanged positive case where relevant. Avoid duplicate checks with no additional decision value. Never use text/regex checks as a security enforcement boundary.

Under a test hold, an authored negative test is `TEST_AUTHORED_NOT_RUN`, not `EXECUTED_TEST_PASS`. Static source inspection can establish that the check was written; only a permitted actual execution can show it rejects the fixture. Host Skill selection, native behavior and prompt-injection resistance require separate observed evidence.

## Research coverage, source quality and sufficiency

For a material research-backed recommendation, capture the smallest useful coverage summary: `QUESTION | ORIGINAL_SOURCE/REF | SOURCE_FAMILIES | ALTERNATIVES | COUNTEREVIDENCE | RECOMMENDATION | GAPS`. Broad research means **independent relevant approaches**, not a quota of URLs.

**Breadth and depth are separate.** Breadth should cover the current project's source, relevant original upstream publishers, competing implementations, and independent standards/empirical/community findings when useful. Depth should inspect the decisive original files, versions, implementation assumptions, dependencies and failure reports. Mirrors, snippets and community rewordings are weaker evidence than a verified original file. Follow references and related implementations to uncover materially different approaches when appropriate.

**Do not stop after the first favorable or convenient source.** Compare credible alternatives and seek counterevidence rather than only support for the first hypothesis. Continue while another relevant source could materially change architecture, acceptance, risk or cost. End when coverage of the relevant source families and major alternatives is sufficient to make a defensible choice and further search brings little new decision value. This is an **adaptive saturation judgment**, not proof of exhaustive global coverage.

Source quantity alone is not a quality metric. Distinguish `OBSERVED`, `INFERRED`, `UNKNOWN` and `RESEARCH_INCOMPLETE`. State exact publisher/path/commit when relevant and accessible, privacy and licensing limits, and missing evidence without invented confidence. No original Skill installation, PC runtime behavior, full repository coverage or user acceptance can be inferred from source research.

**Applicability and authority are separate.** For a decision that materially depends on a source, establish what concern it owns, its active or historical status, and the relevant version, environment, scope or effective period. A newer reference, polished derivative, draft, ranking or example cannot silently supersede an applicable authoritative requirement. Treat documentation links, static references and dependency projections as navigation witnesses with stated coverage; they do not prove a runtime call or consumption. Missing or unresolved paths are not proof of absence. Resolve conflicts against the current applicable owner; leave unresolved claims unknown. Preserve measurement origin, units, observation period and freshness when relevant; distinguish measured values from modeled estimates, stale observations and unavailable values. Do not aggregate incompatible evidence or turn an estimate into a measurement.

### Material conservation across transformations

When a material requirement set, finding set or artifact is filtered, condensed, translated, migrated, rendered or handed off, compare the result against the applicable input obligations. Each material item must remain represented, be explicitly resolved or superseded with a valid reason, be legitimately excluded, or remain visible as unresolved. Deduplicate equivalent items without dropping distinct conditions or evidence; retain identity and provenance where necessary to reconcile the result. Check the meaning, not just the number of records or matched links. Do not let presentation filtering, a compact checkpoint, or a successful downstream conversion hide an unmet obligation. Use the existing acceptance/receipt, not a new ledger or per-item report for trivial work.

## Standalone review and documentation

For substantive research, use the source coverage rules above; recommendations must follow stated criteria and unresolved decisive evidence may require a conditional or withheld conclusion.

For a requested standalone review, inspect the actual artifact/revision and authoritative requirements, intended consumers and applicable domain acceptance. Record each material finding once with location, expected/observed behavior, consequence, evidence and likely owner. Separate confirmed defect, hypothesis, missing evidence and optional polish. Report satisfied, failed and unverified criteria; a review can finish without accepting the artifact. Do not repair without authorization.

For technical guides, design specifications or other documentation, establish reader task, authoritative facts/accepted decisions, exact identifiers/units/versions, expected outcomes, prerequisites, failure behavior and authorized format/destination. Keep established, observed and proposed behavior distinct. Check actual document navigation, consistency, durable source links/anchors, commands/options, examples and requested format/export; session-only citations are not durable. Use existing owner and domain templates; do not change implementation to make a document true. Report missing facts and unobserved execution, not invented proof.

## Goal acceptance before STOP

Check **two independent axes** against the user's scoped result: **Specification** (the requested behavior/output and affected consumers are complete) and **Standards** (branch/permissions, safety, compatibility, absence of material regressions and truthful proof). A clean diff, passing formatting check, large number of files changed, or apparent progress cannot substitute for the actual requested result.

Use the **smallest sufficient evidence**: current authorized source owner, affected interfaces and changed-path reconciliation; relevant positive/negative cases if they change a decision; actual execution evidence only when the permitted host has really run it. Mark an unsupported runtime claim `NOT_EXECUTED`, not `PASS`, and do not repeatedly inspect unrelated sources to fill that gap.

Pass the verified criteria, unmet required evidence and preservation results to the SOP's `Goal lock, scope guard and terminal STOP` section. **DONE → STOP** is justified only for the actual scoped result supported by sufficient matching evidence. A completed source phase cannot establish explicitly required native/runtime acceptance. The SOP is the sole owner of STOP, CONTINUE, BLOCKED and PROPOSED decisions; do not apply a second completion decision or infer new authorization from findings.


## Context and recovery checkpoint

Use `context-and-session-continuity.md` for the sole checkpoint contract and `tool-contracts-and-reliability.md` for unknown effects. Apply the SOP completion decision to affected claims/actions blocked by permission, holds or evidence; continue independent feasible authorized work.
