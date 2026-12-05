# Execution and verification

Use the same workflow in every agent and environment. Select tools by their observed capabilities, the target, user authorization and the repository profile.

- Confirm the workspace or repository, selected revision and tool destination when they matter to the action. A provider or host label alone proves no access.
- Follow the [SOP](execution-sop.md#verify) for when to run tests. Use an executor that can exercise the relevant behavior and that the profile permits. Match runtime, device, data and revision to the claim. Do not automatically enable or dispatch CI, and never substitute cloud, CI or a remote sandbox for required user-PC/native evidence.
- Source reads establish source facts. Report an executed check only with an observed result tied to its target and revision. If checks are held or unavailable, report the limit and finish feasible authorized source work.
- When acceptance needs another environment, provide one handoff with the revision, outstanding checks and expected results. Follow any repository-specific transition or approval requirements.

## Source development and later local validation

In `CHATGPT_GITHUB` (source connector only), finish authorized source architecture, integration, fixture authoring and source review without demanding incremental user localtest or treating deferred runtime proof as a source blocker. No GitHub Actions or cloud runner workaround. A Git branch named `Local`, a local-looking UI or a transcript proves no user-PC execution. `LOCAL_PC_AGENT` requires actual verified execution against the user's selected PC workspace and an authorized transition. Apply these boundaries even when the optional legacy `workflowPolicy` is absent; where present, preserve all its stricter restrictions. Other explicitly permitted executors can supply only their own matching evidence, never user-PC proof. Do not relabel source-only work as native validation.
