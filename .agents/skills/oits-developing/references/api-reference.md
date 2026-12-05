# API and Interface Reference

Read only for substantial documentation of an established API, CLI, tool interface, data exchange or module contract. Use the primary Developing Skill for common procedure, permission, evidence and acceptance. This reference does not design an unapproved API or authorize implementation.

## Establish the contract

- Pin the actual owner and version/revision. Inspect the public interface, schema/types, implementation and relevant callers; distinguish public contract from private implementation. Prefer the authoritative accepted contract when checking intended behavior. If implementation differs, describe the discrepancy, not an invented resolution.
- Identify the operation, availability and prerequisites. Document exact names, signatures, required/optional inputs, units, valid ranges, defaults and the meaning of omitted, empty or null inputs where they differ. Do not infer a default from a single example.
- Describe actual output shape, success/failure states, error codes or exceptions and the relevant recovery action. Include side effects, permission boundaries, state/order dependencies, idempotency or retry behavior only when material and supported.
- Identify compatibility and version limits. Do not present unsupported combinations or deprecated paths as supported. Separate intended contract, source-observed behavior and runtime-observed behavior.

## Build the reader's reference

Organize by the consumer's task or operation, not the repository's internal file layout. Include a minimal valid usage example and, where necessary, one meaningful failure example. Derive examples from actual schemas and existing usage; label unexecuted illustrations as examples. Link to the authoritative schema or source instead of maintaining a second copy of a large volatile contract. Preserve exact identifiers and accepted terminology.

## Check before delivery

Trace each material claim to its owner. Check examples against the actual signature, required fields, authorization and expected result. Verify durable links and relevant version notes. If a contract or behavior is unknown, state the gap. A source-consistent example is not an executed test. Do not call a live mutation, run held tests or change the implementation merely to complete documentation.

Return the requested reference at the primary Skill's proof ceiling. Do not activate another Skill for this reference.
