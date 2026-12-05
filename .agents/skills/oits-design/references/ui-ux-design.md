# UI/UX — Product Judgment and Visual Craft

Read for substantial UI design, implementation or critique when local procedures are insufficient. Apply the SOP's UI/UX preservation gate first: this guidance does not authorize unrequested additions, restyling or changes to an established interface, including during technical implementation. Work only within authorized UI scope; propose any necessary unapproved visible change rather than implementing it. Use the same acceptance contract and methods; this is Design-owned guidance, not a second Skill, prescribed style, installer or workflow. Do not load it for backend work, unrelated game/asset design or a settled bounded change. Consult relevant sections; no separate artifact or repeated full critique for small corrections.

## Choose the appropriate interface

Inspect actual users, principal task, frequency, input/space constraints, mistake cost, existing screens, content, tokens, components and behavior. Trace the task: entry/context → target → action → visible result → recovery. Identify what must stay visible during work, what can move out of sight and what must not change. Preserve approved identity, behavior and factual copy; distinguish refinement from authorized redesign. Resolve consequential uncertainty through the existing readiness rule.

| Context | Design emphasis |
| --- | --- |
| Desktop tool, editor, IDE, operational app | Workspace first, legible density, stable placement, selection, keyboard, shortcuts, resizing and frequent actions. |
| Web product or mobile workflow | Clear task path, responsive priority, touch/keyboard access, predictable navigation and recovery. |
| Landing page, portfolio or editorial | Message and reading order; expressive typography, imagery and whitespace that reinforce the subject and action. |

Choose per surface for hybrids. Do not impose a marketing hero on a tool or desktop density on a phone. Familiar interaction can beat novelty. A single-view app may need no navigation shell.

## Decide the layout and visual language

Before styling, group real content by task order and importance. Allocate the dominant region first. Use these patterns conditionally.

| User need | Prefer | Avoid |
| --- | --- | --- |
| Browse comparable records | Aligned list/table, detail on selection if useful | Repeated cards that obstruct comparison |
| Edit an object while seeing it | Canvas/editor with contextual inspector and scoped toolbar | Separate page for frequent edits, duplicated global controls |
| Move among peer tasks/views | Existing tabs/navigation with clear active state | Nested navigation without distinct destinations |
| Make a temporary decision | Inline control or focused dialog according to scope | Nested dialogs, modal interruption for ordinary actions |
| Monitor work | Contextual status, progress or relevant log | Dashboard or decorative metrics without a monitoring task |

Choose command scope (application, view, selection or item); keep frequent actions near their target and secondary actions keyboard-discoverable. Allocate workspace before chrome; compare usable area when material, never at the expense of required controls or hit areas.

Define scroll ownership, minimum useful region size, wrapping/truncation with access to full content, and overflow. Keep actions needed for the active task visible or predictably reachable during scrolling, resizing and state changes; critical time-sensitive commands must remain readily accessible. Long forms may need a separate scrolling content region and stable action bar if justified; do not use sticky/fixed chrome that covers fields, focus or error messages. Contextual approval belongs next to the relevant target, consequence and decision, not buried below unrelated activity. Check narrow/wide windows, zoom/scaling, long labels and realistic empty/dense data when permitted. Collapse, resize or relocate secondary regions instead of shrinking all text. Reuse layout primitives; no pane merely to fill space.

### Establish visual direction and references

Preserve the existing design system in refinement. For new or authorized replacement work, derive a specific character from product, audience and subject; inspect suitable original product/platform or user-provided references when direction is uncertain. Identify useful hierarchy, proportions, grouping and interaction; transfer the useful relationship, not the entire appearance. Compare unlike references only for equivalent tasks. Do not invent unseen references, import another product's identity/assets or transfer private material externally without authority. An explicitly requested fidelity target differs from inspiration: preserve approved visual decisions or resolve conflicts.

Settle dominant/secondary regions and emphasis using real content. Compare low-detail compositions before expensive styling when alternatives matter; a specimen is optional. Translate direction into existing tokens, components and platform conventions. For new work without tokens, choose a coherent small starting scale (e.g., 4/8/12/16/24/32 CSS px spacing), adjust to task, scaling and accessible targets; no universal scale. Record accepted decisions at their owner; optional DESIGN.md may explain intent and refer to normative tokens, not duplicate them.

- **Typography:** assign roles before sizes; use distinct size, weight and contrast. Reduce secondary emphasis before enlarging everything. Retain labels and semantic headings. Check actual fonts, line height, prose measure, truncation, baselines and aligned numeric values/units; avoid tiny/faint text, unnecessary uppercase and gratuitous font mixing.
- **Spacing and proportion:** distinguish control padding, related-item gaps and section separation. Align edges, baselines, controls and columns across the whole view. Correct optical imbalances (icon shapes, apparent centers, asymmetric text) without arbitrary one-offs. Density follows task and input; preserve legibility and hit areas.
- **Color and depth:** choose tokens by semantic role, not coincidentally matching values. Distinguish surfaces, text, accent, selection, status and danger. Reserve strong emphasis for important content/actions; prefer the least distracting useful boundary (space, surface, separator or elevation). Preserve non-color state cues and contrast across themes/states.
- **Controls, icons and imagery:** related controls share geometry, alignment and interaction grammar; distinguish primary/secondary/destructive roles by treatment. Use familiar existing icons with consistent apparent size and stroke; label unfamiliar/important commands. Separate decoration from actions; use relevant authorized imagery at intended scale, no invented data, claims or filler.
- **Motion:** explain transition, feedback or spatial continuity; respect reduced motion and actual platform/resource limits. Avoid perpetual effects, layout churn and expensive treatments without benefit.

## Design the interaction, not just the happy path

Walk real task/content/state: discoverability, target, consequence, feedback, recovery. Remove needless steps, repeated entry and memory burden without dropping safeguards. Use precise labels, native/existing accessible controls and consistent terminology/state. Progressive disclosure hides secondary detail, not required actions/context. For expert work, preserve context, use existing shortcuts and visible equivalents; do not rely on hidden gestures.

Cover applicable empty/no results, loading, ready, focus/hover/selected, disabled, error, success, partial failure, cancellation and recovery. Explain unavailable actions when relevant; distinguish no data, no matches and failure. Keep valid content/layout stable when updating. Do not fake progress, present stale data as current or report success before confirmation. Scope pending actions to targets; prevent duplicate effects and handle late/stale responses. Give actionable errors near controls, preserve valid input, use error summary/focus guidance when useful. Show destructive scope with appropriate confirmation or undo. Keep visible keyboard focus distinct from selection; restore focus logically after removal/dialog closure. Support predictable tab order, composite keyboard conventions, accessible names/labels, non-color cues, screen-reader semantics and reduced motion. For web UI subject to WCAG 2.2 AA apply relevant criteria, including ordinary text contrast 4.5:1, large text 3:1, applicable non-text contrast 3:1 and target-size rules with exceptions; do not claim compliance from these checks or source review alone.

For AI/automation, set realistic capability expectations; show mode, target, permission, progress, result and uncertainty where relevant. Distinguish proposed, running, persisted and verified effects; never fabricated stats or certainty. Make correction, dismissal, cancellation and recovery available where supported; cancellation does not imply reversal of a completed action. Preserve confirmation and security boundaries.

## Diagnose generic design before polishing

Inspect whole-view composition and normal working size. Do not apply a style blacklist.

| Observed symptom | First useful correction |
| --- | --- |
| Every panel/button competes | Quiet secondary surfaces/actions; preserve readable labels and state cues. |
| Excess borders, nested cards, badges, glow or gradients | Remove redundant containers/decorations; keep meaningful boundaries, groups and states. |
| Crowded workspace or awkward empty regions | Reallocate task space, align related regions, consolidate redundant chrome; preserve usable controls and justified breathing room. |
| Uneven controls, awkward icons, noisy type | Normalize related geometry/semantic text roles; inspect optical alignment and actual font/icon rendering. |
| Generic despite consistent styling | Improve composition and subject-specific emphasis within scope, not just palette/radius. |
| Important action clipped or buried | Inspect clipping ancestors, scroll ownership and task priority; fix layout before compressing text, and verify action visibility/reachability again. |

Use cards, heroes, imagery and accents when justified. Restraint is not blandness; novelty is not a reason to break usability.

## Carry intent into implementation

Developing or the local owner retains one primary Skill. Reuse actual components, tokens, content, events/state and platform capabilities; preserve approved behavior and layout. For Rust/Tauri/Svelte when applicable, respect window/webview and native boundaries, existing reactive state, semantics, IPC permissions, cancellation, errors and resource limits. Separate visual state from backend effects; map real asynchronous outcomes to feedback. Address relevant accessibility/reactivity warnings rather than suppress them. Use existing CSS and semantic primitives; avoid unnecessary polling, re-renders, expensive motion and speculative performance abstractions. Profile bottlenecks before claiming gains. Do not mandate this stack, install a library, introduce a design-system framework or change backend architecture for aesthetics alone. Resolve missing assets/unsupported behavior rather than fake parity.

## Visual feedback within Adaptive Optimization

Inspect material visual results using the project's permitted render/preview/native procedure. Do not infer runner authority, bypass holds, use cloud as user-PC proof or construct a lookalike and claim source parity. A synthetic concept or mockup supports concept observations only, not implementation proof.

Use Adaptive Optimization within the SOP for material alternatives or defects, not another Method, mandatory review or fixed quota.

1. **Pin and observe:** identify baseline/candidate, task, revision/artifact, fixture, viewport/theme/scale and applicable acceptance. Reuse a matching observation; capture only affected views/states needed for a decision. Keep the initial baseline identifiable.
2. **Inspect:** examine whole-view focal order, proportions, alignment, groups and control consistency at useful reading size. Check actual geometry for layout defects: visible region versus content/clip bounds, scroll access, overlapping/sticky elements, focus visibility and critical action placement. Compare actual task workspace dimensions when material. A rectangle inside the viewport alone does not prove visibility, reachability or operability; disabled, covered, clipped and offscreen-but-scrollable controls are distinct conditions. A screenshot supports appearance, not keyboard/scroll behavior or backend effects.
3. **Correct:** identify defect, location/state, impact and smallest owner correction. Preserve required fields and Save/Cancel access; do not hide them to clean up a screenshot. Prioritize required failures over friction or polish. If read-only, report without mutation.
4. **Reobserve and retain:** after a material correction, inspect the affected actual render/state under comparable conditions and check impacted consumers, reachable actions and preservation. Use permitted interaction evidence for keyboard, scrolling, errors and effects when required. Compare distinct alternatives, including no change, with equivalent content, viewport, assets and task; preserve the best admissible candidate or report none. A visually preferred result cannot offset required regression. Reuse unaffected evidence; do not rerender unchanged work or retry unavailable tools without new deciding evidence.

Continue only for an in-scope material defect/alternative with a feasible deciding check worth its cost. Apply Harness retry/retention and SOP completion; finish feasible required integration after exploration. If evidence is unavailable, identify missing proof, complete independent permitted work and mark affected acceptance unverified or BLOCKED. No unrequested redesign, forced localtest, cloud substitute or new evaluation infrastructure.

## Critique and acceptance

Derive applicable criteria before judging; use the existing acceptance pass, not a second mandatory review or numerical beauty score.

| Lens | Check against actual result |
| --- | --- |
| Task fit | Main task discoverable and efficient; no invented features or redundant steps. |
| Hierarchy and craft | Primary content/action reads first; proportions, typography, grouping, spacing, density, contrast and layering support it. |
| Identity and consistency | Approved style, components, language and states agree across affected surfaces. |
| Interaction and access | Required actions, keyboard/focus, labels, navigation, resizing, errors and recovery remain usable. |
| Preservation and feasibility | Controls, data/behavior contracts, platform and performance constraints preserved. |

Trace claims to observations or source. Appearance does not establish usability, nor vice versa. Walk task/recovery; distinguish heuristic judgment from observed user behavior. Report completion/errors/steps/time only when observed. Automated accessibility checks, screenshot diffs and source review do not establish human usability or native acceptance. Report findings once (location/state, expected, observed, impact, correction); separate observation, inference and missing proof. Follow SOP completion.
