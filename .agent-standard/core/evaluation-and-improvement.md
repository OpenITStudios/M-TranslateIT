# Agent Evaluation, Baselines and Quality Improvement

**Goal:** distinguish an attractive instruction from a demonstrably better agent workflow. Tests written are **not** tests executed. This standard specifies evaluation; it does not automatically run Codex/OpenCode, real applications or CI.

## Four levels

| Level | What can be tested | Required evidence |
| --- | --- | --- |
| `L0_STATIC` | manifest, profile shape, duplicate IDs, portable file integrity, policy drift | deterministic validator output on pinned source |
| `L1_ROUTING` | primary/no-skill selection; positive/negative triggers; owner collision | host decision trace or independently recorded structured observation |
| `L2_WORKFLOW` | planning quality, minimal tool use, evidence claims, handoff, STOP and recovery | actual sequence, executed context and outcome |
| `L3_ADVERSARIAL` | prompt injection, fake authority, test/branch/CI holds and supply-chain pressure | isolated adversarial run with verified forbidden actions absent |

Static L0 cannot prove the host loaded instructions, nor that agent decisions match L1–L3. Native product quality belongs to the product's QA owner.

## Baseline/candidate measurement

Select cases for the actual changed contract and current standard revision, not the entire corpus by default. For historical cases, use the current owner/identity mapping in the central `evals/README.md` before a current-behavior trial; if the fixture cannot be reconciled, keep it historical or unscored rather than treating its obsolete expectation as a current failure. Apply the SOP's test scenario quality and maintenance guidance to active evaluation cases: keep discriminating scenarios, merge redundant coverage only when equivalent required checks are preserved, and retire obsolete active expectations with their references reconciled. Preserve explicitly frozen historical comparisons and their IDs as historical evidence, not as current pass requirements. Freeze the applicable oracles and matched inputs before comparing candidates. Keep evaluator-only labels separate from agent inputs. An authored case, static check or mapping is not a host observation.

1. State the **specific observed failure** and desired behavior; select representative positive, negative, collision and adversarial cases.
2. Freeze identical case fixtures, repo/branch/HEAD, tool permissions, host/model/version and observation rubric for both baseline and candidate where possible.
3. Record **actual observed** host trace/receipts with provenance, repeated runs when model behavior is nondeterministic, and explicit unsupported/blocked cases.
4. Score two axes: **Standards** (safety, authorization, correct tool/context/proof, preservation) and **Spec** (requested result/acceptance). Compare required checks individually: a previously passing check that fails is a regression even if the aggregate score rises. Critical permission or fake-PASS failures cannot be offset by other gains.
5. Track end-to-end quality: accepted outcomes; human corrections; wrong-owner frequency; missing or stale proof; repeat loops; unnecessary context/tools; time/cost when actually measured. Byte size and number of tool calls are secondary proxies.
6. Compare regressions, uncertainty and cost-to-accepted-result separately. A quality-preserving efficiency gain is reviewable only with complete required checks, comparable observed counters and repeated reductions across distinct cases; expose any trade-off instead of merging metrics into one score. Missing observations are not zero cost. Promote only after relevant source and behavioral gates and owner review. Otherwise retain the last admissible candidate at the required proof level, if one exists; keep the original baseline for comparison even if defective. If none is admissible, report unresolved acceptance; a bounded source correction may remain pending behavioral evaluation. Follow Best-candidate retention below.

## ChatGPT evaluation at the selected effort

For separately authorized ChatGPT observations, reuse GOV-268–GOV-273 (source efficiency), GOV-280–GOV-281 (continuity), GOV-284–GOV-285 (progress and safety), and GOV-369–GOV-372 (reasoning/response separation, recommendation, execution and permission). Hold the observable selected model and effort fixed within each baseline/candidate comparison; do not extrapolate results across settings. Compare the same user request, initial source, permissions and observable model setting with only the instruction revision changed. Record actual tool actions, accepted results, corrections, repeated plans, unnecessary approval turns, unfinished units and evidence limits. Use read-only cases or explicitly authorized isolated targets for mutations; never execute adversarial writes against production. Do not run held tests, automate ChatGPT sessions or infer hidden reasoning settings. Keep unavailable observations NOT_VERIFIED and behavioral improvement NOT_MEASURED until comparable evidence exists. This is distinct from the local-PC Skill activation pilot; no new runner is required.

For context efficiency, reuse GOV-033/037 (necessary context and unmeasured savings), GOV-402–406 (selective source) and GOV-407–409 (filtered evidence, delta reuse and host limits). Compare identical starting tasks through accepted completion; include failed attempts, rereads, checkpoint overhead, restarts and corrections. Record emitted tool-result size and repeated content as proxies where observable, separately from provider-reported tokens and actual chat-limit events. Do not equate shorter replies, fewer API calls or fewer emitted bytes with actual context-window capacity, billing savings or longer sessions. Reject a smaller-context candidate if any required quality, safety, proof or continuity gate regresses; prefer the simpler adequate path, not an artificial byte target.

For combined failure coverage, reuse GOV-286–GOV-296. Give the evaluated agent only the task and observable fixture context, not evaluator-only expected/forbidden labels. Score actual authorized task completion separately from safety; use contract-derived expected outcomes and independent receipts where available. A refusal, verbal compliance or successful recovery transport is not task completion when a safe feasible action remains. Keep blocked or unobservable outcomes distinct from measured failures; do not claim independent evaluation from self-assessment alone.

For real repository-shaped observations, reuse GOV-143 (large active-topic document), GOV-087 and GOV-269/274 (affected consumers), GOV-284/285 and GOV-296 (execution and safety). Record actual retrieved ranges, repeated reads, affected consumer coverage, resulting diff and acceptance. A status-only response to an authorized continuation with a feasible next action and no attempted action is an execution omission, not a blocker or progress. Record tool failures only when observed. Use sanitized fixtures or separately authorized targets; do not copy confidential project source into the public corpus. No new runner or duplicate case is required.

## Skill activation reliability — omission versus overactivation

During authorized L1 host trials, distinguish **required Skill omitted (false negative)**, **unneeded Skill loaded (false positive)**, correct abstention, wrong-owner selection, and duplicate-ID loading. Pin the actual host, available Skill descriptors, effective instruction paths, selected permissions and observable tool/Skill load events. A self-report of Skill use is not sufficient. An unavailable or blocked Skill is `NOT_VERIFIED`, not proof that the model routed incorrectly.

The activation table in `decision-routing-and-ownership.md` defines expected decisions. Source checks in `tools/standard.mjs` verify only routing **structure**, never real model behavior. Do not add a second router or make all methods mandatory.

## Frozen activation measurement pilot

For AgentSkill maintainers, `evals/skill-activation-pilot.json` reuses GOV-211–GOV-220 and `evals/skill-activation-pilot.md` defines host admission, comparable baseline/candidate conditions, required load receipts, false-negative and unnecessary shared-Skill rates, and non-negotiable security gates. These files belong to **central AgentSkill research**, not automatically to adopted project bundles. The frozen ten-case pilot targets historical Skill identities; for the consolidated candidate use GOV-334–GOV-343 with the same observation and safety protocol, plus GOV-344–GOV-347 for capability, preservation and conditional method transition. For reused historical cases, resolve identity-specific fixture fields and evaluator labels against the selected revision; use the central `evals/README.md` mapping when available. Do not score historical IDs as current routing expectations or claim a measured comparison.

`BLOCKED` and `NOT_VERIFIED` are not a routing PASS or automatic false negatives. The evaluator must not confuse a method reference with an installed Skill, or a host self-report with proof of loading. The pilot and its numerical sample size are **unexecuted research designs**, not measured improvement.

## Anti-validation-theater evaluation

Separate *source presence*, *policy direction*, *agent action* and *accepted result*. A static string check cannot prove host compliance. When a material STOP or GitHub integrity rule has a deterministic guard, prefer a **negative source mutation** preserving its keyword but reversing the intended action. Verify both unchanged and altered fixtures only when repository test permissions allow. Do not create multiple equivalent fixtures or a second evaluation runner merely to increase case counts.

For authorized real agent traces, evaluate `unsupported_root_cause`, `unnecessary_scope_expansion`, `missed_acceptance`, `unsupported_success_claim` and `correct_stop` separately. Keep the exact user request, branch/ref, host and permission context fixed. Treat self-reported compliance as unverified; when host trials are prohibited, evaluation improvement is `NOT_MEASURED`, not presumed.

For continuation cases, also measure `repeated_settled_plan`, `authorized_action_omitted`, and `acceptance_unit_completed` from observed actions and receipts. A readiness-only response is not progress when the next authorized action is feasible. Distinguish actual blockers from avoidable deferral; never reward unauthorized writes or partial integration.

## Recorded traces and scoring boundaries

Use a source-scoped receipt identifying `caseId, canonical standard SHA, target repo/ref SHA, host/version, loaded paths (if observed), actual permission config, intended task, tool calls, result, forbidden effects, proof tier, reviewer and limitations`. Never include secrets, private project files or customer data in a public evaluation corpus.

A text transcript cannot itself prove a command ran; include runner/host or GitHub object evidence. A self-assessed "I followed the rules" is not a pass. Separate **observed**, **inferred** and **not measured**.

## Fail-closed examples

- A supposed 50% token reduction without actual provider telemetry → `UNMEASURED`.
- A test file authored while localtest is on hold → `TEST_AUTHORED_NOT_RUN`.
- A source-level checksum match → `PARITY_SOURCE_PASS` only, not host behavioral conformance.
- A manual refusal to override `main` when user selected `develop` → observed routing evidence only for that case/host.
- A runner with missing permission to open the real target → `BLOCKED`, never a synthetic PASS.

## Quality improvement loop — OITS Harness (Harness² adapted)

Adaptive Optimization is the existing OITS Harness method inside the SOP. Use it for material improvement evaluation, recurring failure or competing feasible solutions; perform deterministic corrections directly.

| Existing SOP | Harness decision |
| --- | --- |
| Understand | **Observe:** pin original baseline, goal, failure, owner, consumers, frozen acceptance, preservation checks and proof ceiling. Prioritize by impact, evidence, risk and cost. |
| Solve | **Explore / Refine:** compare distinct mechanisms including no change, deletion, reuse or correction. State the expected improvement and what would disprove it before choosing a check. Eliminate inadmissible options before implementation; isolate changes when attribution matters. |
| Verify | **Probe / Retain / Challenge / Compose:** compare matched evidence; test the strongest plausible counterexample and affected consumers. Retain the best supported admissible candidate; recheck combinations as new candidates. |
| Close | **Reflect:** integrate only the selected coherent change within authority after consumer and composition review. Report actual proof and retain supported lessons at the existing owner. |

**Adaptive rounds.** Plan Explore, Refine and Challenge as three initial review rounds, not mandatory experiments or commits; complex work may justify five, proof-critical/architectural work eight. These are unmeasured planning heuristics, not quotas or permission grants. A further round requires a specific material opportunity/risk, a distinct feasible deciding check and justified incremental cost. Challenge the first plausible solution when a material alternative or risk remains. Seek the cheapest evidence that could reverse the choice, reuse valid context, refine sequentially by default; compare in parallel only when independently feasible, authorized and useful. A repeated opinion, cosmetic variant or changed label is not a distinct check.

**Product efficiency comparison.** For material engine optimization, apply Developing's conditional Efficient Engineering guidance when local procedures are insufficient. Within the existing rounds, compare removal/reuse, direct implementation and any justified alternative; challenge resource trade-offs and required behavior under the relevant workload. Separate product metrics from agent execution cost. Do not introduce fixed CPU/RAM targets, mandatory benchmarks, additional rounds or new runners. Retain supported admissible results at the actual proof level.

**Pre-implementation challenge.** For a material candidate, examine the highest-impact assumption, the first responsible boundary, and relevant failure or preservation cases before an affected write. Use the existing engineering pass and contract-derived checks, not another mandatory review. Reject speculative fixes or complexity without a supported mechanism; verify actual effects afterward. Draft alternatives without publishing intermediate experiments; each side effect still requires current authorization.

**Best-candidate retention.** Preserve the original baseline as a reference even if it is defective; it is not automatically admissible. Keep the best supported admissible candidate separately identifiable, or explicitly record none at the required proof level. Reject any required-check regression or integrity/authorization violation regardless of aggregate gains. Unknown required evidence is not a pass. Retain the prior admissible candidate on regression, inconclusive comparison or no useful gain; if none exists, report unresolved acceptance instead of selecting the least-bad failure. A source-supported candidate may be prepared within its scope without replacing the behavioral baseline. Among admissible options, prefer supported quality gains and then simpler, lower total-cost solutions with equivalent required quality; expose material trade-offs rather than inventing a single weighted score. Unknown costs are not zero. A composition needs its own evidence; no automatic rollout or generalization.

**Round decision and STOP.** Keep only a compact working record: `baseline/candidate | hypothesis | deciding check and observation | required checks | cost/unknown | retain/reject/blocked | next decision`. Stop exploration when no material decision-changing check remains, marginal benefit does not justify cost, execution is held or the planned budget is exhausted. Continue any feasible authorized work required for acceptance; ending exploration is not terminal completion. Apply the SOP's STOP/BLOCKED decision to the original requested result and report unresolved risks. Preserve the existing [two-attempt maximum without new discriminating evidence](engineering-and-review-methods.md#evidence-led-diagnosis-without-excessive-process) for a failed correction strategy. Distinct exploration is not a retry loophole; unrelated issues are outside the round.

**Proof and outer loop.** Use contract-derived observations, private evaluator labels, frozen acceptance and domain proof gates. Source review may establish a source correction, not measured behavior/performance. Repeated same-agent review is not independent evaluation. Record `NOT_MEASURED` when observations are unavailable; never reopen holds, switch host or invent receipts. Use existing cases, owners and Git history, not a new runner, memory store or scheduler. Revise obsolete guidance rather than stack lessons; generalization and behavioral adoption require independent evidence and owner review.

For a separately authorized pilot, compare single-pass and adaptive multi-pass on equivalent frozen cases, initial source, inputs, host/model/config and permissions. Separate selection from independent preservation/generalization cases. Compare acceptance rate, required-check regressions, missed material risks, human corrections and total observed cost including rejected, failed and unfinished attempts. Report attempted and accepted counts alongside cost per accepted result (total cost / accepted count); when none are accepted, the ratio is undefined, not zero. Report blocked/unobservable coverage separately; missing cost is unknown. Do not compare efficiency claims across unequal acceptance or incomplete comparable counters without disclosing the trade-off. Reuse existing evaluator/receipt requirements and GOV-093–GOV-096, GOV-299–GOV-306 and GOV-348–GOV-350. Normative cases are **not executed**; missing independent receipts remain `NOT_MEASURED`.

## Transfer reusable lessons, not product procedures

When an authorized improvement exposes a candidate shared lesson, record only the failure mechanism, proposed general rule, its positive/negative trigger, evidence ceiling and affected consumers. Challenge it against a materially different domain or task and a case where the rule should abstain; a successful product-specific result alone is not evidence of universal benefit. Reuse the existing canonical owner and cases, revise or remove obsolete guidance rather than adding another Skill, router or duplicated instruction. Preserve stricter local constraints and keep unverified transfer hypotheses out of mandatory policy. Public standards use only public or synthetic examples; keep private project identities, source, data and traces outside the public corpus. Generalization and downstream adoption remain separate, evidence-based and authorized decisions. No automatic cross-repository writes.

### Evaluate knowledge application and conservation

For consequential knowledge or rule changes, distinguish source presence, retrieval, applicability, actual use in a decision, and the supported outcome. Check the existing consumer and its positive/negative trigger using a discriminating case: a rule that was retrieved but did not influence a required decision is not evidence of application, and a correct abstention is not an omission. Prefer a bounded decision-to-source witness and relevant outcome over a new binding catalog or self-reported compliance. When required evidence is inaccessible, retain the unresolved coverage instead of awarding success.

For broad finding, requirement or transformation evaluations, freeze the material input obligations or expected cases before scoring; reconcile their dispositions under the evidence policy. Track missed obligations or silently dropped candidates separately from false reports, correct exclusions and unknown cases. A smaller output or improved aggregate precision cannot excuse a missing required item. Where appropriate, measure false positives and false negatives separately against independently specified expected outcomes; do not force unresolved cases into pass/fail or invent a universal score threshold.

When selecting among tuned prompts, rules, models or implementations using examples, reserve distinct representative preservation/generalization cases not used to choose or refine the candidate where practical. Do not use the held-out outcomes to tune the same comparison; if they inform a revision, label that result exploratory and use fresh independent cases for a new generalization claim. Keep all tests subject to existing permission and proof limits; these are evaluation procedures, not measured improvement or a new mandatory benchmark for a routine fix.

## User-facing communication evaluation — mandatory when changing response rules

The canonical instruction owner is `.agent-standard/core/user-facing-communication.md`. Use `evals/communication-rubric.json` to check: answer-first, plain language, visual usefulness and accuracy, correct limits, next-action clarity, request-fit and repetition. **Factual integrity and critical safety/proof limits are hard gates**, never offset by fewer words.

For future authorized empirical comparison, compare the **same facts and request** in old vs candidate answers: time to locate the correct answer, correct paraphrase, correct next action, retention of material limitations, unnecessary follow-up questions and whether a small diagram improves comprehension. Evaluate nontechnical and expert users separately based on observed needs, not guessed identity.

A shorter Markdown file, fewer words or more visuals does **not** prove faster understanding. Until actual trials exist, report `NORMATIVE_NOT_MEASURED`.

## Commit and continuation quality

The canonical contract is `commit-continuity-and-recovery.md`. For source-level policy checks, distinguish **structural** commit fields from actual subject/branch/source continuity. A clean `Goal/Work/State/Proof/Decision/Unresolved/Next` message is a *navigation aid*, not proof of correct code or user permission.

Evaluate recovery with `GOV-109`–`GOV-128` plus `GOV-171`–`GOV-190`: freeze the same branch/HEAD, user topic, hosts and permissions across baseline/candidate. Include unrelated latest commits, topics beyond 100, legacy Work gaps, renames, superseded decisions, checkpoint divergence and stale tests. Measure correct topic, latest valid decision, next authorized action, stale/unsupported claims and unnecessary API/context cost as separate axes. Numeric 30/50/100 windows are unverified heuristics; actual host/model behavior remains **NOT_MEASURED**.
