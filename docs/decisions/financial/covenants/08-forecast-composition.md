# COVENANTS-08: Deterministic forecasts, effective-term grouping and breach selection

**Decision status:** Accepted 2026-11-17 for explicit forecast modes, effective-term coverage and breach alert selection.

**Implementation status:** Implemented and reconciled on 2026-12-28. Explicit forecast mode (`deterministic`, `analytic`, `monte_carlo`) and stochastic reference date, full per-test outcome coverage, distinct `base_case_breach` and `probability_alert` inclusion reasons with positive-probability cutoff filtering, separate comparable headroom minima, and deterministic single/batch parity are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Elect deterministic, analytic or Monte Carlo mode explicitly. Stochastic modes require a supplied reference date and volatility. Deterministic mode reports the base-case assessment without a stochastic reference date.
2. Resolve batch forecasts by selected date, applicable window, explicit scope, waiver and effective threshold. Standalone forecasts use the supplied spec and schedule. Report effective terms and outcomes for every selected test, including incomplete and unassessed tests. Forecasting is read-only. [Effective terms](02-effective-terms.md) · [Period eligibility](07-dated-series.md).
3. Calculate first projected breach and minimum base-case headroom from unshocked projections. Keep absolute and relative summaries separate and compare only comparable values, using the earliest date for ties. A stochastic probability is marginal to one test date. First-passage, default and portfolio risk are outside this model.
4. Include every base-case breach in the alert list. Add stochastic alerts for a positive marginal probability at or above the caller's explicit cutoff. A zero cutoff includes all positive probabilities. Sort by test date and exact covenant label, identify each reason for inclusion and carry Monte Carlo standard error where applicable.

## Observed single-spec forecast

Callers select `ForecastMode` explicitly (`Deterministic`, `Analytic`, or `MonteCarlo`) in `CovenantForecastConfig` alongside `scope`. Both stochastic modes require an explicit `reference_date` (on or before all test dates), finite non-negative annualized `volatility`, and `Some(cutoff)` with finite `breach_probability_cutoff` in `[0, 1]`; deterministic mode requires `breach_probability_cutoff: None` (rejecting any `Some(_)`). Period validation enforces nonempty periods, `start <= end`, strictly increasing `end` dates, and `end >= reference_date` when a reference date is present.

At each test date, effective threshold resolution, active/waiver/springing gates, metric/denominator lookups, and contractual `ComparisonRounding` produce an explicit `CovenantOutcome`, optional `projected_values`, `thresholds`, `threshold_sources`, `indeterminate_reasons`, `missing_metrics`, separate `headroom` (relative) and `headroom_raw` (absolute, with `headroom_overflow` when out of range), `breach_probability`, `breach_probability_stderr`, and `sampling_endpoint_flags`.

Headroom summaries always use unshocked base projections, keeping relative (`min_headroom_date`/`min_headroom_value`) and absolute (`min_headroom_raw_date`/`min_headroom_raw_value`) minima separate and breaking ties by the earliest date. `first_breach_date` is the earliest date with `CovenantOutcome::Breached` in the base projection. Deterministic and analytic entries report `Some(0.0)` standard error whenever probability is present (`None` when probability is `None`).

## Observed batch method

`forecast_breaches` validates configuration, the engine, and all periods upfront. When a covenant selection map is supplied, unknown covenant IDs within the elected scope are rejected before forecasting. Applicable windows and the elected scope are resolved per period; selected window-only covenants falling outside their active window emit explicit `CovenantOutcome::Inactive` rows in `ForecastCoverageEntry` instead of disappearing silently. Active specifications are grouped by specification object identity so replacement windows form distinct groups while disjoint spans of a base spec remain grouped together.

Every test produces a coverage entry carrying `covenant_id`, `test_date`, `covenant_description`, `outcome`, `threshold`, `threshold_source`, `missing_metric`, `breach_probability`, `breach_probability_stderr`, and `sampling_endpoint_flag`. The `breaches` alert list includes every `BaseCaseBreach` regardless of cutoff and, in stochastic modes, every `ProbabilityAlert` where `p > 0.0 && p >= breach_probability_cutoff`, recording all matching `BreachInclusionReason` values, retaining Monte Carlo standard error, and sorting by `(breach_date, covenant_id)`. Forecasting is strictly read-only and never executes consequences or mutates breach history.

## Rationale and alternatives

Explicit `ForecastMode`, full per-test `ForecastCoverageEntry` coverage (including `Inactive` selected window-only covenants), separate comparable headroom summaries, and distinct `BaseCaseBreach` / `ProbabilityAlert` inclusion reasons prevent silent omissions or conflation of base-case breaches with marginal risk alerts. First-passage, default-intensity, and portfolio joint risk require separate models.

## Evidence

Owning [forecast composition](../../../../finstack-quant/covenants/src/forward/forecast.rs), [forecast contracts](../../../../finstack-quant/covenants/src/forward/types.rs), [effective term selection](../../../../finstack-quant/covenants/src/engine/covenant_engine.rs), and [dated wrappers](../../../../finstack-quant/covenants/src/series.rs). [Probability qualification tests](../../../../finstack-quant/covenants/tests/covenants/probability_qualification.rs) cover deterministic `Date::MIN`, earliest-date headroom ties, rounding-aware stochastic boundaries, near-unity `ProbabilityAlert` cutoff precision, selected window-only `Inactive` coverage, and unknown selected ID rejection. [Contract qualification tests](../../../../finstack-quant/covenants/tests/covenants/contract_qualification.rs) and [audit regressions](../../../../finstack-quant/covenants/tests/covenants/audit_regressions.rs) cover series membership, empty-assessment coverage, scope/windows/amendments, and `stochastic_cutoff_never_hides_base_case_breaches`.

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
