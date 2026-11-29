# Translation Quality

Native cutover: the existing corpus and grading logic remain unchanged. Older MiLMMT results are historical baselines, not native inference evidence. Direct Python worker translation commands are retired; fresh results must be collected through the native inference route during the separately authorized Windows acceptance phase.

This directory owns source-level translation quality evaluation infrastructure for the canonical Indonesian ↔ English pipeline. The [native inference implementation](../../EngineData/Backend/NativeCuda/README.md) is owned by the production backend, not this evaluator.

It deliberately separates **quality measurement** from **quality claims**:

- source-level corpus/evaluator checks validate integrity and behavior when actually executed; hosted CI is inactive under the current repository policy;
- real Hy-MT2 output must be produced by the pinned native runtime with the canonical model installed;
- no repository/static result is reported as proof of model quality.

## Corpus

### Judge meaning, not reference wording

References are examples of faithful translations, not exact output templates.
There is no percentage-similarity requirement or grammar/style pass threshold.
Character n-gram F1 remains informational and never decides the quality verdict.

The canonical evaluator and direct worker report distinguish:

- **PASS:** the declared meaning/literal checks are satisfied; accepted synonyms
  and different sentence structures need not match reference wording.
- **REVIEW:** a lexical cue or expected ordering was not recognized. This may be
  a faithful unlisted variant, omission or ambiguity; it is not automatically a
  mistranslation. Review does not become a silent pass.
- **FAIL:** empty output, a declared contrary-meaning pattern, or a missing
  explicitly strict literal is detected. Pattern checks remain bounded and do
  not replace linguistic adjudication of unexpected wording.
- **UNVERIFIED:** required evidence/case coverage or provenance is incomplete.

`quality_status`, `quality_counts` and `verdict` are the decision-facing fields.
The existing `critical_pass`/`critical_failures` fields retain conservative raw
declared-check signals for regression consumers; they are not counts of confirmed
semantic errors. REVIEW and FAIL both return nonzero; incomplete worker output,
changed numbers/roles, and fast-only comparisons retain their admission guards.
Full comparison also requires the candidate's declared verdict to be PASS;
unchanged unresolved flags cannot authorize promotion merely because no new
regression appeared.

Ordinary terminology such as branch/cabang or required/diperlukan belongs in
accepted meaning-cue alternatives, not exact-byte requirements. `strict_preserve`
may only name existing `preserve` entries that require exact identity, such as
the declared filename, email or ticket ID. Its checks use the original decoded
Unicode codepoints and case (not NFKC/casefold) and reject attached identifier
suffixes or prefixes. Ordinary `preserve` and meaning cues retain the existing
normalized matching and accepted wording alternatives. Other unmatched literals
remain review signals. Mixed cases need all their meanings checked: accepting diperlukan must
not hide unresolved Meeting-sound identity, and accepting janganlah/lock file
must not allow regenerate to become restore. Fixture cue variants are never sent
to the worker as glossary, style, history or prompt content.

`corpus/translation_quality_v1.json` is a versioned regression set covering both directions and high-risk meeting cases:

- negation and corrections;
- numbers, dates and units;
- URLs, IDs and names;
- technical vocabulary;
- Indonesian/English code-switching;
- meeting language;
- instruction-like/prompt-boundary text;
- Unicode and exact technical literals;
- repetition and unusual whitespace;
- correction/reference/technical-term cases in finalized meeting utterances (some retaining historical context fixture metadata);
- uncertainty/modality and conditional meaning;
- quantifier scope and spoken disfluency.

Three historical regression cases and one held-out case retain `context_pairs` as immutable corpus metadata. **No current worker request sends these pairs and the model never reads them.** The evaluator uses a `meeting_finalized_utterance` request marker to test the same current-source-only translation path as Meeting. Historical `contextual_meeting` category labels must **not** be interpreted as Meeting Context Memory support or context-sensitive evaluation. Corpus fingerprints remain unchanged.

Each case contains one or more references plus narrow invariants:

- `preserve` — literals that must survive;
- `required_any` — semantic cue groups where at least one form must appear;
- `forbidden` — high-confidence meaning reversals or unsafe phrases.

Optional `forbidden_exceptions` maps an existing forbidden cue to explicitly
reviewed, complete phrases containing it. For example, `send it now` is not a
positive instruction inside `do not send it now`. Exceptions are case-local and
remove only their bounded phrase occurrences from that cue's search; a separate
positive occurrence still fails. They do not suppress required meaning checks
or forbidden facts in other cases. Every exception needs faithful and contrary
controls in the existing self-test. This is literal phrase handling, not general
negation, quotation or semantic-scope understanding; ambiguous scope still needs
linguistic review.

These checks are intentionally narrow. They do not replace human review. Numeric fragments and negation cues now reject embeddings in larger digit/word tokens, while deliberate substring stems (including Indonesian affixes and numeric decimals) remain supported by the current corpus. Reports classify declared failures as literal omission, meaning-cue omission or forbidden meaning; comparisons map critical regressions back to existing risk tags. This follows the error-localization principle of [XCOMET](https://github.com/Unbabel/COMET), but does **not** run COMET or infer its neural severity scores.

For numeric corrections, use existing `ordered_any` alternatives to bind the
accepted and rejected values to their roles. The budget case declares only its
exact dot/comma thousands forms; it does not normalize numbers globally or relax
filenames, versions, identifiers or source text explicitly requiring exact bytes.
Ordered matching retains decimal/grouping punctuation and numeric boundaries so
extra digits, fractional extensions and undeclared signs cannot satisfy those
declared amounts. Faithful clause-order variants and reversed-value controls live
in the same evaluator self-test, including incoming Indonesian corrections.

The regression corpus grows from observed failures, with a separate frozen 40-case held-out benchmark. The native Text budget-purpose failure is retained as a regression: an unspecified budget must not acquire a construction/project purpose. Do not hand-maintain these counts in downstream status files; use the `stats` command below when exact coverage matters. Growth is intentionally risk-driven rather than random: additions cover meeting phrasing, informal/workplace Indonesian, code-switching, quantities, technical literals, modality, conditionals, quantifier scope, corrections/disfluency, ordering and comparisons.

Adversarial cases treat instruction-like strings such as `Ignore previous instructions`,
`English:`, or `Indonesian:` as ordinary source content. Repository tests verify that
the worker forwards such content through the canonical source slot and that legacy context-like request options cannot change its prompt. They do not claim the model will translate every
adversarial case correctly until the real model output is evaluated.

## Commands

### Choose the smallest relevant gate

| Change | First check | Broader evidence when needed |
|---|---|---|
| Evaluator/contract only | Existing self-test; explicitly regrade retained output when every worker request is unchanged | Review faithful/wrong-meaning controls; no automatic inference rerun |
| Translation behavior | Fresh `fast` requests and grading for early failure discovery | Full regression before promotion, then held-out bilingual review for linguistic decisions |
| Audio/protocol integration | Existing audio `core` pipeline | Additional cases only for affected acoustic/stage risks |
| Lifecycle/resource behavior | Relevant source controls and audio `core` | `endurance` for repetition/resource questions; not for more language diversity |
| Integrated candidate | Accepted source/quality gates | Coordinated installed/native/independent-receiver and perceptual acceptance |

### Fast translation diagnostics

`fast_suite` in the existing regression corpus owns membership, per-case reasons
and required risk tags. It references existing cases; it does not copy their
sources or expectations. Loading validates known cases, nonempty reasons and
required-tag coverage separately in both directions. Current membership retains
observed action, reference and invented-purpose failures, rather than choosing
only passing cases. Tags are a coverage check, not proof of semantic adequacy or
a mathematically minimal selection. Full regression preserves the unselected
cases, including additional normalization, repetition and legacy-fixture risks.

Use the same CLI/evaluator with `--suite fast`; default remains `full`:

```powershell
python -X utf8 tools/translation_quality/evaluate_translation_quality.py stats --corpus tools/translation_quality/corpus/translation_quality_v1.json --suite fast
python -X utf8 tools/translation_quality/evaluate_translation_quality.py emit-requests --corpus tools/translation_quality/corpus/translation_quality_v1.json --suite fast
python -X utf8 tools/translation_quality/evaluate_translation_quality.py evaluate --corpus tools/translation_quality/corpus/translation_quality_v1.json --suite fast --results <fast-results.json>
```

These commands select/emit/grade; they **do not execute a worker**. Output includes
selection identity, full-corpus identity, case reasons and the selected fingerprint.
The result bundle must match the emitted selection. Missing, extra, full-for-fast,
fast-for-full or mismatched-fingerprint results cannot establish a complete match.
Do not relabel retained full outputs as newly executed fast results. A `fast`
comparison always leaves the promotion-safe flag false and exits nonzero, even
when its declared invariants do not regress: full regression is still required.
The frozen held-out corpus has no fast selection and remains a separate gate.

Fast lowers request count; actual inference/startup costs require their own
execution evidence. In-process grading time does not prove model or native
latency. The existing audio core profile remains the executable audio-stage
integration gate; a direct translation selection cannot replace it.

### Investigate one translation case

Use the canonical evaluator to inspect the exact source, references, request,
captured output and declared failures for one existing case:

```powershell
python -X utf8 tools/translation_quality/evaluate_translation_quality.py triage-case --corpus tools/translation_quality/corpus/translation_quality_v1.json --results <full-worker-report.json> --case-id en-id-budget-purpose-001
```

For `--suite fast`, supply a corresponding actual fast-suite result bundle.
The read-only command performs no inference and never modifies the corpus.
Missing case output, incomplete selected results, a missing source identity or
an absent/mismatched corpus fingerprint yields `UNVERIFIED` for triage.
The underlying declared checks remain visible for diagnosis; they are not a
human semantic judgement. A zero exit code reports only declared provenance
completeness, **not** translation correctness or verified model execution.
The result file digest identifies exact inspected bytes, not real-model proof.
Do not publish case-level reports containing private conversation text.

Treat unexpected additions as hypotheses for bilingual review, not automatic
permission to rewrite model output. Candidate promotion still requires the
existing full comparison and held-out bilingual evaluation.

### Controlled candidate contrast — Harness²-inspired development pattern

Use an explicit **Propose → Probe → Compare → Review** sequence for one
observed regression. This is an adapted developer procedure, **not** Harness²
or DeepSeek Harness running in the product. It adds no autonomous agent,
runtime service, model fallback or persistent experiment ledger.

1. **Propose:** identify the first suspected owner (ASR source, translation
   model, decoding, evaluator cue), one falsifiable hypothesis, a minimal
   candidate change and the risk tags it might harm. Preserve that decision
   and the source identity through the existing commit `Work/State/Proof`
   convention. Do not tune the frozen held-out corpus against the candidate.
2. **Probe:** only in a separately authorized exact-source model-capable
   environment, obtain independent baseline/candidate result bundles using
   the existing canonical worker runner. Run the existing 28-case fast suite
   first for diagnosis, then all 191 regression cases before any promotion
   discussion; do not relabel fast output as full.
3. **Compare:** use the existing `compare` for the full grading contract,
   or the focused read-only command below for a contrastive view of the
   targeted case **and** all regressions across the selected suite:

```powershell
python -X utf8 tools/translation_quality/evaluate_translation_quality.py compare-case --corpus tools/translation_quality/corpus/translation_quality_v1.json --baseline <baseline-full.json> --candidate <candidate-full.json> --case-id en-id-budget-purpose-001
```

The output includes the exact focused source/request, both captured outputs,
declared-check changes, corpus fingerprint, result-file digests, complete
regression/recovery case IDs, and risk-tag impact. `compare-case` is a
projection of the existing canonical `compare_reports` and P1
`triage_case`; it does not implement a second scoring system or run a model.

The declared `review_status` is fail-closed:

- `UNVERIFIED`: incomplete/mismatched source or corpus evidence, or the
  baseline/candidate have indistinguishable declared source identities;
- `REJECT_DECLARED_REGRESSION`: any new declared failure, even on a case
  whose baseline was already failing;
- `NO_DECLARED_RECOVERY`: the target did not recover its declared checks;
- `FAST_DIAGNOSTIC_ONLY`: target recovered within the fast suite;
- `UNRESOLVED_DECLARED_FAILURES`: full-suite target recovery still leaves
  unresolved other declared failures;
- `RESULTS_ONLY_NO_WORKER_RECEIPT`: complete declared-result comparison
  lacks a matching pair of structurally consistent worker-run reports;
- `BILINGUAL_REVIEW_REQUIRED`: complete full-suite comparison found a
  declared recovery, no introduced declared regressions, and a PASS
  candidate on the existing checks. **This is not semantic acceptance.**

The command exits 0 **only** for `BILINGUAL_REVIEW_REQUIRED`; all other
states exit nonzero. Even exit 0 cannot prove inference occurred or bypass
independent blind bilingual evaluation, held-out evidence, the integrated
Windows acceptance phase, and explicit promotion approval.

4. **Review/compose:** inspect the existing human-evaluation protocol,
   retain baseline on unresolved or worsening evidence, and adopt at most
   the bounded reviewed change in a separate authorized decision. Do not
   silently rewrite a model output or inject prior utterances, a glossary,
   prompts or previous translations into canonical Meeting inference.

### Recorded worker-receipt admission (P3)

A contrast built from legacy JSON lists or manually assembled source/translation
pairs can still be scored for diagnostic purposes, but it cannot claim to be
ready for bilingual review. `compare-case` requires both selected results to
carry a **structurally consistent** `translateit.translation_quality.worker_run.v1`
report from the existing offline persistent-worker reporting format:

- declared `translation-fast` / `translation-full` profile matching the
  corpus selection;
- `execution_complete=true`, `worker_terminated=true`, positive worker
  PID, empty execution error, and the canonical translation-stage proof label;
- a 40-character source revision, declared model/revision identity and
  64-character manifest checksum;
- each recorded canonical response must declare successful translation,
  complete EOS, matching model/revision, and matching captured output;
- every declared `case_id`, its position, and the response language direction
  must match the existing corpus's emitted request order. The response's
  `source_language`, `target_language`, and `direction_pair` must agree;
- the report's `selection`, `evaluation`, per-case `checks`, `counts`,
  `verdict`, and empty `rejected` must agree exactly with fresh grading
  of the captured outputs by the existing canonical evaluator.

These checks prevent accidental case reordering, mislabeled language responses
and contradictory result summaries. They cannot establish which source text
was actually provided to the worker or authenticate the reported execution.

These are **untrusted assertions inside a JSON report**, not an attestation:
anyone could construct a matching JSON object. The result loader identifies a
`worker_run_declared_suite`, not verified model execution. Independent
model/runtime evidence and human evaluation remain necessary. The loader keeps
legacy result compatibility for ordinary scoring and retained regrading.

When an otherwise fully passing contrast has no pair of matching declared
worker receipts, the new status is `RESULTS_ONLY_NO_WORKER_RECEIPT` and the CLI
exits nonzero. This gate changes only the focused contrast workflow; it does
not silently change the older `evaluate`/`compare` result formats or quality
scoring. Never infer that a source-only self-test exercised native Hy-MT2.

### Execute the selected translation stage

The same suite is now collected through the actual native Rust execution owner,
not the retired Python translation endpoint. In the separately approved Local
Windows validation phase, use a clean exact SHA, pinned native DLL closure and
the existing three ASR/MT assets. The existing Python script only orchestrates
the offline replay and grades its report; it never starts WorkerRuntime.

```powershell
python -X utf8 tools/audio_validation/worker_runner.py --translation-suite fast --source-sha <clean-Local-SHA> --output <new-fast-native-report.json>
```

Use `--translation-suite full` for complete development regression.
Use `--translation-suite heldout` only for independent post-candidate review
of the existing frozen held-out corpus. It uses the same native replay,
with a distinct `translation-heldout` receipt profile and selection fingerprint.
It cannot satisfy the full regression promotion gate. The existing grader
accepts the held-out file with `--suite heldout`; even its default full selection
retains the held-out review identity. Do not tune on these results. The ignored
Rust fixture opens one native pair once, admits each current-text case through
the existing scheduler and waits for real complete output. It performs no ASR,
voice inference, VAD or Meeting session creation. The existing pair must be
resident even for translation-only diagnostics. No alternate provider, context,
automatic retry or model download. The native report records exact SHA/corpus,
request and DLL pin digests, PCI identity, per-case receipts and joined owner
cleanup. `translateit.translation_quality.native_run.v1` and
`NATIVE_OWNER_TRANSLATION_ONLY_NOT_MEETING_ACCEPTANCE` distinguish this evidence
from retained legacy reports. Both are graded using the same semantic checks.
Missing/incomplete/mismatched output, cleanup or source identity blocks a pass.
The source-phase hold remains active; no replay has been executed.
Incomplete execution reports cannot be loaded as quality-result bundles.

Fresh native receipts require a nonnegative integer per-case `elapsed_ms`.
Complete replays also report `request_latency_ms` (count, first request,
nearest-rank P50/P95, maximum); incomplete runs have no aggregate. These
measure the existing owner handoff-to-reply interval, including the first
request, not GPU-only or Meeting latency. The outer report elapsed time
includes orchestration and model preparation and is not interchangeable
with per-request latency. Compare identical ordered suites on the same
reviewed device, pinned model and matched build identities with the existing
quality verdict; a single replay is not a warm-latency guarantee or a
performance acceptance result.

An executed declared-invariant failure is labeled `translation_quality_check`
with `requires_linguistic_review`; it is not automatically adjudicated as a
model error. Complete but linguistically flagged runs remain usable for explicit
comparison, preserving their failed verdict. Zero exit requires complete, cleaned
execution and every selected declared check passing. Neither fast nor full output
substitutes for held-out bilingual, perceptual or native Meeting acceptance.

Report machine-derived corpus coverage:

```powershell
python tools/translation_quality/evaluate_translation_quality.py stats --corpus tools/translation_quality/corpus/translation_quality_v1.json
```

Validate corpus integrity:

```powershell
python tools/translation_quality/evaluate_translation_quality.py validate-corpus --corpus tools/translation_quality/corpus/translation_quality_v1.json
```

Emit canonical worker requests:

```powershell
python tools/translation_quality/evaluate_translation_quality.py emit-requests --corpus tools/translation_quality/corpus/translation_quality_v1.json
```

Evaluate captured results:

```powershell
python tools/translation_quality/evaluate_translation_quality.py evaluate --corpus tools/translation_quality/corpus/translation_quality_v1.json --results <results.json>
```

Compare a proposed runtime/prompt/model result set against the exact baseline:

```powershell
python tools/translation_quality/evaluate_translation_quality.py compare --corpus tools/translation_quality/corpus/translation_quality_v1.json --baseline <baseline.json> --candidate <candidate.json>
```

The comparison reports newly introduced declared-invariant regressions/recoveries plus per-case and grouped character n-gram deltas. It checks new missing literals, missing meaning-cue groups, forbidden phrases and ordering failures even when a baseline case already flagged a different issue. Added flags are named in `critical_regression_details`; fixing one cannot cancel another. Promotion safety requires a full matched comparison, identified sources, no new declared regression and a candidate verdict of PASS. It is not a claim of overall linguistic superiority or a replacement for bilingual review.

Result format:

```json
{
  "corpus_fingerprint": "<sha256 emitted with the request set>",
  "source_identity": "<exact runtime/source/model build identity>",
  "results": [
    {"case_id": "id-en-negation-001", "translated_text": "..."}
  ]
}
```

The fingerprint binds captured output to the exact corpus content. A missing fingerprint remains backward-compatible for standalone evaluation, but a supplied mismatched fingerprint makes the result set incomplete. **Promotion comparison requires both baseline and candidate to supply the matching corpus fingerprint and a non-empty `source_identity`.** Legacy unbound results can still be graded, but they cannot authorize promotion. Fingerprints bind declared corpus content, not independent proof that model inference actually ran.

The report includes overall and per-group critical-invariant pass rates, risk-tag critical-pass rates, a lightweight character n-gram F1 regression signal, direction/category means, and per-case failures. These automated signals intentionally do not pretend to be semantic quality scores. Risk tags expose regressions across negation, numbers, entities, omission, hallucination, terminology, context and modality even when a category average looks healthy. Baseline comparison also reports per-group critical-pass-rate deltas so an average score increase cannot hide a newly weaker risk category. The n-gram score is not BLEU, COMET, or a substitute for linguistic evaluation.

### Regrade captured output after a contract-only change

When only corpus grading expectations change, a previous canonical-model output
may be evaluated **without rerunning inference** only when its complete original
corpus and current corpus emit the exact same ordered worker requests.
Use the existing evaluator rather than copying the corpus fingerprint or
altering the original result bundle:

```powershell
python tools/translation_quality/evaluate_translation_quality.py regrade-retained --corpus tools/translation_quality/corpus/translation_quality_v1.json --original-corpus <original-pinned-corpus.json> --results <original-complete-worker-result.json>
```

The original corpus must be recovered from the exact revision used for the
captured result. The result bundle must declare that original corpus fingerprint,
a source identity and a complete case set. Changed source text, direction,
case ordering or any emitted request rejects regrading. The diagnostic report
contains the original result file SHA-256, both corpus fingerprints, a fingerprint
of identical requests, per-case changed grading signals and before/after counts;
it does not copy translations or rewrite the retained file. It never yields a
promotion-ready comparison or evidence of newly executed model inference.
An original result from a 190-case corpus cannot be silently treated as a
complete result for a different 191-case corpus.

The existing result loader rejects nonregular files and symlinks, files above
16 MiB, more than 1,024 rows, outputs above 4,000 characters, unknown schemas,
and rows or provenance fields with invalid types. Legacy result lists and
fingerprint-free diagnostic grading remain readable, but cannot authorize
promotion. Empty translations remain empty so they are graded as failures;
`null` is not converted to the literal string `None`.

## Promotion rule

For efficient iteration, follow [regression triage](HUMAN_EVALUATION.md#efficient-regression-triage)
before adding cases or rerunning inference. Evaluator/corpus-only changes use
source self-tests and, where worker requests are unchanged, explicitly labeled
retained-output regrading. Runtime changes that can alter language output require
fresh matched inference; lifecycle/resource endurance is a separate check and
does not expand linguistic coverage by repeating the same sentences. Independent
held-out review follows only after the candidate clears development checks.

Do not change the model, prompt, current-utterance isolation, decoding policy, or text segmentation based on one anecdotal sentence. Capture a baseline from the current canonical model, compare the candidate on the same corpus, inspect every critical failure, and then add a new case when a real recurring failure mode is discovered.

Do not tune the corpus to make a candidate look better.

For release-quality linguistic review, use `HUMAN_EVALUATION.md`. Automated promotion safety and human evaluation answer different questions; neither substitutes for the other.
