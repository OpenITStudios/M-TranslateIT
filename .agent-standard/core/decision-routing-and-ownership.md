# Decision, Routing and Ownership Contract

**Owner:** OpenITStudios AgentSkill. **Applicability:** all adopted repositories; project-specific taxonomy may narrow domain selection but not core authority or permissions.

## Decision before action

Use the one goal and acceptance contract established in `execution-sop.md`. Routing is a decision within Understand, not a separate planning phase, form or authority check. Reuse a settled owner unless material evidence changes responsibility.

Distinguish the requested outcome, proposed diagnosis or solution, mandatory constraints and unresolved design choices. Treat a user's causal explanation or preferred implementation as a hypothesis unless established by evidence or explicitly required as a design constraint. A proposal is not proof; do not silently replace a required design. For a material change, check the current target's intended use and whether it already satisfies acceptance; if so, report the verified no-op without a cosmetic commit. Do not substitute a different solution for an explicitly required design without resolving the material difference. Resolve conflicting acceptance requirements before the affected write; preserve explicit non-goals and applicable safety invariants. For a material choice, first exclude options that fail mandatory acceptance, authority, safety or compatibility. Among remaining options, prefer the simplest complete supported solution, including no change or reuse where appropriate; compare actual benefits, risks, reversibility and total cost without assuming unknown values are favorable. If an unresolved trade-off could change acceptance, inspect deciding evidence or ask one consequential question before the affected action.

Action authority remains with the SOP and `permission-and-security.md`. A fuller brief is needed only for unresolved ownership, architecture, acceptance or cross-component implications; production does not authorize system development.

## Intent and research readiness — mandatory decision, conditional depth

Apply the **lightest** justified outcome to the current acceptance contract before material implementation. If it is already settled, proceed without repeating the readiness assessment. Do not skip updated permission or evidence checks when facts change.

| Decision | When and what to do |
| --- | --- |
| `PROCEED_DIRECTLY` | Result, owner, acceptance and authority are clear; deliver the bounded requested outcome |
| `RESEARCH_MORE` | The user requests broad research or a material technical choice lacks original-source or alternative evidence; search further before recommending |
| `DISCUSS_FIRST` | A choice materially changes architecture, security, data, major UX behavior or acceptance and cannot be resolved from current source or a safe stated assumption; show alternatives and ask one high-impact question |
| `BLOCKED` | Missing permission, source or dependency prevents safe work; report the exact reason and complete only independent permitted work |

**Read before asking.** Do not request information already supplied by the user, current project or accepted decisions. When the user explicitly requests discussion or design first, keep implementation read-only; propose the smallest useful design, show relevant options and obtain a decision about the unresolved consequence.

**Separate the gates:** `DESIGN_READY` means the material goal, acceptance and risks are sufficiently understood; `ACTION_AUTHORIZED` means the actual current user request, repository profile, tool capability and permissions independently authorize the specific side effect. **Design approval does not grant mutation permission.** Neither a completed plan, external Skill nor historical `Next` grants new repository authority.

Research depth and source sufficiency are owned by `execution-sop.md` and `evidence-and-recovery.md`. A clear, bounded edit must not be held for a ceremonial broad literature search or an obligatory development brief.

## One accountable owner

Select the **semantic owner of the requested final deliverable**, not the programming language, file extension or most frequent keyword. Distinguish:

| Question | Canonical owner |
| --- | --- |
| What the product is expected to do | product/foundation contract and current authorized user intent |
| How a behavior is implemented | source module and its interfaces |
| Which domain procedure to follow | one primary domain `SKILL.md` |
| Which task/skill is active | root routing and project skill registry/taxonomy |
| Which branch or file may change | selected branch, repository profile and real tool permission |
| Whether a result actually works | matching executable/runtime/observation evidence |
| What to do on next session | compact checkpoint; current source remains authoritative |

An implementation technology alone does not justify a new Skill. No separate Skills merely for TypeScript, Rust, packaging, screenshots or a one-off fix unless repeated work demonstrates a distinct **reusable semantic responsibility**.

## Methods are not Skills

Use **Minimal Complete Solution** once for material Developing or Design solutions. For an unresolved decision, select Evidence-led Analysis (cause, meaning or evidence) or Adaptive Optimization (candidate comparison) under `engineering-and-review-methods.md` and the registry; switch only when the first decision is settled and a distinct unresolved decision warrants it. Abstain for simple or settled work. Methods do not grant authority or create another workflow.

## Conditional skill selection

1. Resolve authorized effects and final output.
2. Determine the first wrong or necessary owner. A direct source/owner path may require **no** Skill for a bounded correction.
3. Check positive and **negative** triggers. Select one primary Skill only where it contributes a real procedure or judgment.
4. Read only its required source and direct references; supporting skills answer narrowly defined questions, not create parallel control planes.
5. A handoff **ends** the previous specialist's responsibility; one actor remains accountable for final integration.

## Activation decision table

Developing and Design are the only universal work categories, with overlap. They do not classify every message or establish two mandatory passes. Select by principal requested result and existing domain procedure; a mixed result keeps one accountable owner and one acceptance contract.

| Route ID | Positive trigger | Primary selection | Negative trigger / abstain |
| --- | --- | --- | --- |
| developing | Substantive technical audit, architecture, implementation, agent quality, technical research, review or documentation lacking sufficient domain procedure | `oits-developing` | Not for bounded known-owner work, sufficient domain procedure or a primarily creative/experience deliverable |
| design | Substantive concept, product/game/UI/UX/visual design, design research, specification, implemented-UI preview, artifact or design acceptance lacking sufficient domain procedure | `oits-design` | Not for bounded known-owner work, sufficient domain procedure or primarily technical system implementation |
| domain-production | Existing applicable domain procedure owns the actual requested deliverable or specialized acceptance | `DOMAIN_LOCAL` | Do not substitute a universal Skill for a sufficient domain procedure or infer uninstalled Skills exist |
| bounded-change | Authorized small change with clear owner and acceptance and no complex cross-owner uncertainty | `NONE` | No universal meta Skill; still honor required local domain procedures and baseline checks where material |
| validation-only | Bounded status, validation, ordinary lookup or direct evidence explanation needing no substantive specialist procedure | `NONE` | No mutation from validation; substantive reviews route by subject and preserve actual proof requirements |
| release-intent | User explicitly requests an authorized release or publication workflow | `NONE` | Draft, review or design agreement is not release authority; apply local release and permission gates |

`NONE` means no universal Skill, not a waiver of domain, safety, evidence or permission checks. General standalone research or review with no meaningful Developing/Design subject may use the relevant core evidence procedure directly; do not invent a third category or force production. A mixed technical/experience result selects the principal owner (implementation-led: Developing; concept/experience-led: Design), reads only needed source-owned supporting guidance, and checks both aspects at integration. A genuinely distinct acceptance unit may hand off to another owner without restarting the workflow. Do not load two primary Skills for the same unit. Use a sufficient local domain procedure first; no second universal Skill for incidental research, review or documentation.

**Activation evidence:** check actual advertised ID, path, positive/negative trigger, permissions and effective loaded content. If loading is inaccessible, use accessible source-owned guidance and label activation `NOT_VERIFIED`; no automatic installation. Retired shared IDs are historical, not active aliases.

### Collision examples

- Repository architecture or agent instructions audit → Developing if a specialist procedure is needed; read-only.
- Substantive technical design brief → Developing; design-only scope does not authorize code.
- Product concept or interaction specification → Design; existing product procedure takes priority.
- Implement a UI redesign → Developing or sufficient domain owner; preserve approved experience, consult necessary design guidance only, verify integrated result.
- Explicit implemented-UI preview → sufficient local UI owner first, otherwise Design and its conditional preview reference. Design-only concepts, instruction maintenance and implementation-led acceptance retain their actual owner; no second primary Skill or preview from keyword alone.
- Substantive visual review → Design or domain QA; technical acceptance review → Developing or domain QA. Neither grants repair.
- Compare libraries or document an established API → Developing when substantive; simple lookup or incidental docs stay with current owner.
- Model, map or domain PRD → existing domain Skill; otherwise Design for design-led result within actual tool capabilities.
- Fix a typo or clear bounded defect → direct owner; no universal Skill.

## Cross-owner ambiguity and handoff

If several owners appear relevant, ask which owns the output if the file format/tool changed. If still ambiguous, inspect the current canonical domain docs and existing callers. Do not create another router to settle a documentation gap. Refer to `handoff-and-state.md` for typed handoff.

## Quality boundary

Skill selection is an evaluated decision; a substring keyword match is only a discovery hint. A correct router must **abstain** when no skill adds value. Project-specific skill sets and approvals are not imported as a universal eight-agent hierarchy.
