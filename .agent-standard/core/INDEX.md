# Core Policy Index — Single Ownership Map

This index is a **selector**, not a new agent/router. Shared root `AGENTS.md` defines entry and current profile defines restrictions. Open only the module needed for a material decision. All modules are canonical **1:1 distribution files**.

## Find the responsible policy

Use this table directly; no category selection or extra routing step is required.

| Question | Owner |
| --- | --- |
| How do I work? | `execution-sop.md` |
| What is the goal or correct Skill? | `decision-routing-and-ownership.md` |
| How do I author a Skill? | `skill-authoring.md` |
| How do I change source safely? | `engineering-and-review-methods.md` + method registry |
| May I perform this action? | `permission-and-security.md` |
| What can this environment execute or prove? | `work-surfaces-and-phase-gates.md`, `host-identification.md` |
| Which tool or recovery action is appropriate? | `tool-contracts-and-reliability.md` |
| Which source context should I load or preserve? | `context-and-session-continuity.md` |
| How do I commit or recover history? | `commit-continuity-and-recovery.md` — select **Commit message: choose the smallest sufficient tier** or **Verify real GitHub source identity before claiming commit coverage** for ordinary commits; history recovery only when needed |
| How do owners exchange results? | `handoff-and-state.md` |
| What does the evidence prove? | `evidence-and-recovery.md` |
| How do I measure agent improvement? | `evaluation-and-improvement.md` |
| How do I present results? | `user-facing-communication.md` |
| May I release or adopt the standard? | `GITHUB_RULES.md`, local profile; central `docs/adoption.md` |

**Always-loaded gates:** root rules, actual selected branch and target profile determine authority. Execution and evidence rules apply in every environment. The communication contract applies to every answer. Do not preload unrelated owners.

**Preservation rule:** Existing project Skills and agents—including any installed Karpathy/Ponytail Skills—remain owned by their original project. A portable `method` reference is not a replacement for an installed Skill. Inventory and preserve actual assets before any authorized change to a target repository.

**Registry location:** `registry/methods.json` in canonical AgentSkill maps to `.agent-standard/methods.json` in adopted repositories; use the applicable source, not a duplicate registry.

**Upstream rule:** The method registry records **reviewed, pinned source**. When a selected method requires current guidance, inspect that method's publisher and relevant file on the live upstream ref if accessible, compare with the pinned revision, and review changes before any adaptation. Do not fetch all eight sources for every task or claim stale references are current.

## Authority

- Root: actual execution surface, authorized effects, basic safety and user scope.
- Local profile: currently permitted branch, CI/test holds and protected data; not copied with core.
- This index: **where** to find the answer.
- One owner module: **what** contract governs that question.
- Domain Skill: **how** the chosen product work is done.
- Source/test/native evidence: **whether** the observed result meets acceptance.

Keep detailed rules at their owner; other files reference them rather than create a second procedure. SOP owns sequence and completion; routing owns intent/owner; security owns action authorization; engineering owns causal diagnosis and method choice; evidence owns research sufficiency and claims; context owns checkpoint contents/events; handoff owns cross-owner transfer and save-state interpretation; commit continuity owns history; tools own transport recovery; evaluation owns measured improvement.

Static parity proves **file identity** only. Agent hosts must actually load the correct instruction set; Codex/OpenCode behavioral parity remains separately evaluated.
