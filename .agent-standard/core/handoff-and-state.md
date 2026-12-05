# Canonical State, Bounded Handoff and Convergence

**One fact, one owner.** Documentation, Skills, source, observations, permissions and recovery packets each have a distinct job. Never create a second authoritative state machine merely for easier prompting.

## Ownership table

| State or claim | Canonical producer |
| --- | --- |
| Current user goal / permission | the actual user and host authorization |
| Product semantics | approved product owner and canonical domain contract |
| Code behavior | current selected source/ref plus matching execution evidence |
| Skill procedure | one canonical `SKILL.md` selected by root/taxonomy |
| Skill identity and classification | registry/taxonomy, not independently duplicated prompts |
| Runtime outcome | real connected target / test / persisted artifact witness |
| Git history | current commit graph and original blob authority |
| Continuation | small, versioned checkpoint, **advisory only** |

A summary, handoff note or stale issue cannot supersede actual source/permission. For recovered tasks, trace CURRENT/SUPERSEDED/CONFLICTED/UNKNOWN decisions back to current owner and evidence; a handoff packet is advisory, not a second state authority.

## Typed handoff (only on real cross-owner work)

Each transfer should carry:

`CONSUMER | PRODUCER | QUESTION/REQUIRED_RESULT | SAFE_SOURCE_POINTER+REVISION | CONFIRMED_FACTS | UNKNOWNS/CONFLICTS | CHANGED_CONTRACTS | PROOF_CEILING | NEXT_OWNER | STOP`

- A supporting specialist returns the **smallest decision-changing result**, not a full copy of project data or prior prompt.
- The previous specialist stops after handoff. A single primary owner integrates and validates the final deliverable.
- Passing a pointer, issuing a tool command or finishing a stage is not automatically user approval or end-to-end acceptance.
- For sensitive/private sources, the recipient gets only information and access explicitly authorized; do not copy documents or proofs into a public Git repository.

## Transition gates

Every stage must name its input identity, accepted output, required proof and outstanding unknowns. Product-specific stage naming remains local. A quality or readiness label is valid only for the stage and revision actually observed; a geometry stage may pass without texturing/animation being ready.

**Mutation invalidation:** if a source/target revision changes, invalidate affected downstream evidence. Do not retain an earlier visual/native ACCEPTED label for a materially changed artifact. Prefer targeted revalidation over repeating every historical check. When a shared contract changes, reconcile all affected unit assumptions and dependent receipts before final integration; individually accepted stages do not establish end-to-end acceptance.

**Correction convergence:** `Observed mismatch → owning stage → bounded correction → necessary dependent checks → updated receipt`. Count only verified changes toward progress; tool calls or reported completion alone do not prove convergence.

## Scoped history for durable handoff

Use `commit-continuity-and-recovery.md` for branch-scoped history and commit tiers; historical Next grants no authority.

## Persisted checkpoints and unsaved handoffs

The context owner (`context-and-session-continuity.md`) defines the packet, event triggers, authorization and destination. The handoff carries only its advisory pointer and relevant state:

| Save state | What is actually known | Permitted recovery action |
| --- | --- | --- |
| `PERSISTED` | Authorized write acknowledged and destination read back at an identified revision | Re-pin current HEAD and reconcile changes |
| `UNSAVED` | Copyable handoff only; no durable receipt | Treat as clue; verify source and material decisions |
| `UNKNOWN_OUTCOME` | Possible effect, unconfirmed acknowledgment/state | Inspect actual destination before retry |
| `STALE` | Later relevant changes conflict with recorded revision/claims | Prefer current source/owner; resolve without rewriting history |

**For a lost acknowledgment or concurrent update, reread the actual remote state before any retry; do not force-push or blindly overwrite.** Use the existing `SAVE_STATE` and evidence pointer, not another status owner. A checkpoint is not new authority; do not duplicate sensitive content.

## Interrupted or ambiguous side effects

For `UNKNOWN_OUTCOME`, apply `tool-contracts-and-reliability.md` to the actual destination and idempotency key/ref when supported. Never duplicate a PR, message, report, file or payment to resolve uncertainty. Complete independent permitted work and report concrete missing proof. No new worker, service, status database or unattended automation is implied.
