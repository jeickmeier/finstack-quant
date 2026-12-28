# COVENANTS-06: Consequence conversion, ordering and retry semantics

**Decision status:** Accepted 2026-11-17 for consequence ordering, per-action commits and retry reporting.

**Implementation status:** Implemented and reconciled on 2026-12-28. Stable episode ordering, agreement-based `ConsequenceConflictPolicy` resolution, per-action transactional commit isolation, dated `ConsequenceApplication` records, structured partial-failure results, and typed TermLoan/cash-sweep/collateral boundaries are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Resolve stable episode IDs against recorded history and preserve each episode's captured action order. Skip cured episodes, execution before breach and dates through the inclusive cure deadline. Process independent episodes oldest first with a stable episode ID tie-breaker. Require an agreement-specified resolution rule for competing terms before mutating the instrument.
2. Commit each instrument action together with its application record. Record the episode ID, action position, instrument ID, application date and outcome. On partial failure, return the actions already committed and identify the failed action. Resume at the first outstanding action on retry. Keep external side effects outside this instrument mutation path.
3. Preserve fractional basis points and pass sweep fractions in `[0,1]`. Acceleration must move maturity earlier and take effect on or after the execution date. A sweep, collateral requirement or default action that lacks required typed target inputs stays outstanding. Preserve contractual conversion precision under [ADR 0020](../conventions/0020-numerical-representation-and-rounding.md).

## Observed execution

`apply_consequences` validates the engine and target ID (rejecting blank IDs), resolves every supplied `episode_id` upfront against current `breach_history`, rejects duplicates or unknown episodes, and skips cured episodes, execution before `breach_date`, and dates on or before an inclusive cure deadline. Eligible episodes are ordered oldest-first by `breach_date` with `episode_id` tie-breaking. Before any target or history mutation, the engine enforces single-target `instrument_id` consistency per episode, checks `execution_date >= history_watermark()` whenever pending actions remain (preserving completed-replay no-ops), and checks `ConsequenceConflictPolicy` across competing actions. Current windows, waivers, and later amendments do not cancel captured historical consequences.

For each eligible episode, execution resumes at `breach.consequence_applications.len()`. The target is cloned, the next action runs on the clone, and only on success does the engine replace the target and append a dated `ConsequenceApplication` (`episode_id`, `action_index`, `instrument_id`, `applied_date`, `consequence`, `outcome`) to `breach.consequence_applications`. Execution returns `ConsequenceExecutionReport { committed, failure }`: target errors or missing typed inputs populate `failure` while preserving every prior committed action and its dated record in both the target and engine history. Retrying resumes cleanly at the first outstanding action.

`record_applied_consequence` validates the engine, consequence, and non-blank `instrument_id`, rejects new applications on cured episodes or `applied_date < history_watermark()`, enforces single-target consistency, advances duplicate consequence entries strictly in prefix order (`breach.consequences.get(applied_len)`), and returns `Ok(false)` only for idempotent replays of an already-recorded prefix. `CovenantBreach::validate()` enforces non-decreasing `consequence_applications` dates, single-target consistency, prefix ordering, and `applied_date <= cured_date`.

Conversions pass exact `Decimal` basis points and sweep/trap fractions in `[0, 1]`. Acceleration validates that the target maturity moves strictly earlier and is on or after `execution_date` (with the statements runtime also rejecting `*new_maturity < period.get_end()`). Cash-sweep amounts, default recoveries, and actual collateral transfers remain target responsibilities.

## Dependency and failure boundary

`ConsequenceTarget + Clone` supplies transactional isolation when cloning isolates mutable state and target methods avoid external side effects. Rollback of network or accounting effects is not implemented. On partial failure, `ConsequenceExecutionReport` preserves all committed `ConsequenceApplication` entries alongside the structured `ConsequenceFailure`, and engine history retains both the applied consequence prefix and each entry's `applied_date`. Consumers must inspect `failure` rather than treating a partial execution as whole-call rollback.

The [TermLoan adapter](../../../../finstack-quant/valuations/fixed-income/src/term_loan/types.rs) enforces typed inputs for rate changes (preserving fractional basis points), distribution blocks, maturity acceleration, sweeps, collateral requirements, and default status. Actions lacking required typed target inputs remain outstanding with `DeferredMissingInput` rather than fabricating effects.

## Rationale, alternatives and evidence

The committed prefix and dated `ConsequenceApplication` records support deterministic action-level retries and post-failure auditing. Upfront single-target, watermark, and `ConsequenceConflictPolicy` checks ensure competing setter-style sweeps, rate step-ups, or maturity dates never partially mutate an instrument inconsistently.

Owning [consequence records, validation and episode helpers](../../../../finstack-quant/covenants/src/engine/consequences.rs), [execution implementation](../../../../finstack-quant/covenants/src/engine/covenant_engine.rs), [evaluation helpers](../../../../finstack-quant/covenants/src/engine/evaluation.rs), and [consequence/history contracts](../../../../finstack-quant/covenants/src/engine/types.rs). Evidence includes `record_applied_consequence_handles_duplicate_sequence_entries` in [engine tests](../../../../finstack-quant/covenants/src/engine/tests.rs), [contract qualification tests](../../../../finstack-quant/covenants/tests/covenants/contract_qualification.rs) (episode ordering, conflict policy, partial commit and retry, single-target enforcement, watermark, and post-cure rejection), [serialization tests](../../../../finstack-quant/covenants/tests/covenants/serialization.rs), and [audit regressions](../../../../finstack-quant/covenants/tests/covenants/audit_regressions.rs).

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
