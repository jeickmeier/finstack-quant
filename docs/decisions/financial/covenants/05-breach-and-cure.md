# COVENANTS-05: Breach episodes, cure deadlines and historical state

**Decision status:** Accepted 2026-11-17 for captured breach terms, chronological tracking and evidence-based cure.

**Implementation status:** Implemented and reconciled on 2026-12-28. Chronological replay-safe breach tracking with completed-action episode identity, backdated mutation rejection, captured cure rules (`cure_period_days: Option<u32>` with `0` vs `None` distinction), and dated `CureRecord` evidence (`numerical_recovery` / `documented_cure`) are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Capture the first confirmed breach assessment, its effective terms, cure rule and ordered consequences. Keep one open episode per continuing maintenance obligation. Repeated failures leave captured terms intact. Key incurrence episodes by obligation and completed-action ID so distinct transactions on the same date can be tracked independently. Apply the [indeterminate-result election](03-comparison-and-headroom.md) and [completed-action requirement](04-activation-and-scope.md).
2. Process new history mutations in date order. An identical replay leaves history unchanged. Reject a conflicting repeat of the same maintenance test or incurrence action, and reject new backdated history mutations. Read-only historical assessment remains available. Validate the resulting history before committing it.
3. Derive any cure deadline using checked addition of the agreed calendar days to the breach date. The deadline is inclusive. Zero days protects the breach date itself. An explicit choice of no cure period makes consequences eligible on the breach date and disables automatic numerical cure.
4. Record the cure date, basis and evidence permitted by the captured rule. A passing reassessment cures only when the rule permits numerical recovery and its conditions are satisfied through the deadline. A later waiver or amendment alone leaves the episode open. Preserve completed consequences in history.

## Observed state transition

`evaluate_and_track(context, date, tracking)` validates the engine and computes every selected report before staging mutations against history. Chronological history mutations are checked against `history_watermark()` (the latest date across `tracking_log`, breach dates, cure dates, and consequence application dates): exact idempotent replays leave history unchanged, conflicting repeats of the same maintenance test or incurrence action fail, and backdated mutations earlier than the watermark are rejected. Read-only `evaluate` remains available for historical dates.

Episode identity is collision-free: maintenance episodes use `maintenance:{covenant_id}:{breach_date}`, incurrence episodes with a completed action use length-prefixed `incurrence:{len}:{covenant_id}:{action}:{breach_date}`, and unkeyed incurrence episodes use `incurrence:none:{covenant_id}:{breach_date}`. Each new `CovenantBreach` captures the first failing report's `actual_value` (`None` for indeterminate contractual breaches), `threshold`, `threshold_source`, `indeterminate_reason`, `bound_kind`, `spec.covenant.comparison_rounding` as `applied_rounding` (preserving rounding even when the initial breach was an indeterminate contractual breach), `cure_rule`, and the selected spec's ordered `consequences`. Continuing failures do not refresh captured values, reset deadlines, or append duplicate episodes.

For `Some(days)`, `CureRule::NumericalRecovery { cure_period_days, deadline }` derives `deadline` via checked calendar-day addition to `breach_date`; overflow fails before staged history is committed, and `Some(0)` still protects the breach date itself from consequence execution. `None` produces `CureRule::NoCurePeriod`, making consequences immediately eligible on `breach_date` and disabling automatic numerical recovery.

After staging breaches, a passing maintenance reassessment with a finite `actual_value` cures the active uncured episode only when `cure_rule` is `NumericalRecovery` with `test_date <= deadline` and the value satisfies the captured `bound_kind` and `threshold` after applying the episode's captured `applied_rounding`. Inactive, waived, untriggered, incomplete, and qualitative passes carry no `actual_value` and cannot cure history. `record_cure` records a dated `CureRecord` (`cured_date`, `basis`: `NumericalRecovery` or `DocumentedCure`, `observed_value`, and `evidence`); numerical cures validate observation domain, `applied_rounding`, comparator, and inclusive deadline. Post-cure consequence recording is rejected in both `record_applied_consequence` and `CovenantBreach::validate()`. Later waivers or amendments alone leave existing episodes open, and completed consequences remain in history.

`CovenantBreach::validate()` enforces non-blank identifiers, finite numeric fields, valid `applied_rounding` and `cure_rule` dates (`deadline >= breach_date`), `cured_date >= breach_date`, valid `CureBasis::NumericalRecovery` observation domain/rounding/bound satisfaction, single-target `instrument_id` consistency, non-decreasing `consequence_applications` dates, `applied_date <= cured_date`, and `consequence_applications` matching a contractual prefix of `consequences`.

## Rationale, alternatives and limitations

Capturing effective terms and `applied_rounding` protects an episode from later window, amendment, or rounding changes—including contractual breaches that begin as indeterminate ratios and later recover numerically. Length-prefixed incurrence episode IDs eliminate delimiter collisions between `covenant_id` and `action_id`. Chronological watermark enforcement and dated `CureRecord` evidence give unambiguous replay and as-of auditability. Sponsor-equity contribution caps, cure-use counters, consent workflows, and automatic reversal of already-executed consequences remain outside this crate.

## Evidence

Owning [tracking, active-breach selection and validation](../../../../finstack-quant/covenants/src/engine/covenant_engine.rs), [episode IDs, cure validation and consequence records](../../../../finstack-quant/covenants/src/engine/consequences.rs), and [historical contract](../../../../finstack-quant/covenants/src/engine/types.rs). [Contract qualification tests](../../../../finstack-quant/covenants/tests/covenants/contract_qualification.rs) cover chronology replay, incurrence actions, captured threshold and rounding cure rules (including `indeterminate_contractual_breach_retains_rounding_for_cure`), watermark checks, post-cure rejection, and length-prefixed episode IDs. [Serialization tests](../../../../finstack-quant/covenants/tests/covenants/serialization.rs) validate strict round-trips and rejection of post-cure or non-monotonic application dates. [Audit regressions](../../../../finstack-quant/covenants/tests/covenants/audit_regressions.rs) and [engine conventions](../../../../finstack-quant/covenants/tests/covenants/engine_conventions.rs) cover retained window terms, non-testing reports, checked deadline overflow, and persistent episodes.

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
