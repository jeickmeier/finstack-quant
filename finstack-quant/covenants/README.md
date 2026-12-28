# finstack-quant-covenants

Loan covenant definition, point-in-time evaluation, chronological breach and
cure tracking, conflict-aware consequence execution, and forward compliance
projection with separate coverage, breach alerts, and headroom analytics.

The crate is metric-agnostic: it evaluates typed values supplied through a
`CovenantMetricSource` (`Scalar`, exact `Decimal`, or currency-tagged `Money`)
and never computes EBITDA, leverage, or DSCR itself.

## Where it sits

[`finstack-quant-core`](../core/README.md) (dates, tenors, `Money`, `Result`,
`ResultsMeta`, contract JSON admission, canonical JSON) is the only workspace
crate it depends on; the rest are `indexmap`, `rust_decimal`, `serde`,
`serde_json`, `schemars`, `time`, and `tracing`. Every fallible entry point
returns `finstack_quant_core::Result`.

Consumed by [`finstack-quant-statements`](../statements/README.md) (closed-loop
maintenance covenant evaluation and enforcement in the capital-structure
waterfall) and by
[`finstack-quant-statements-analytics`](../statements-analytics/README.md),
which adapts a verified `StatementResult` into `ModelTimeSeries` for
provenance-checked assessments, forecasts, and cushion/equity-cure sizing.

## Layout

```text
covenants/
├── engine/
│   ├── covenant_engine.rs  CovenantEngine, CovenantAssessment, tracking, consequences
│   ├── consequences.rs     CovenantConsequence, CureRule/Record, ConsequenceConflictPolicy
│   ├── evaluation.rs       Ratio validity, exact comparison, rounding, headroom
│   ├── types.rs            Covenant, CovenantSpec, CovenantType, CovenantWaiver, CovenantWindow
│   └── value.rs            CovenantValue, ComparisonRounding, CovenantOutcome, ThresholdSource
├── forward/
│   ├── mod.rs              ModelTimeSeries, generic single/batch forecasting
│   ├── sim.rs              Stable analytic lognormal and shared-grid Monte Carlo kernels
│   └── types.rs            ForecastMode, CovenantForecastConfig, CovenantForecast, BatchCovenantForecast
├── metric.rs               CovenantMetricId, CovenantMetricSource, HashMapMetricSource
├── report.rs               CovenantReport, ReportCureStatus, reports_table
├── schedule.rs             ThresholdSchedule (typed, domain-checked step-downs)
├── schema.rs               Compiled-in JSON Schema registry (10 roots)
├── series.rs               DatedMetrics, DatedMetricSeries, DatedCovenantReports, series wrappers
├── templates.rs            Explicit-terms LBO, cov-lite, real-estate, and project-finance packages
└── wire.rs                 Strict duplicate-key-rejecting JSON admission & canonical emission
```

Only `schema` and `templates` are public module paths; the rest are
`pub(crate)` and reach callers through crate-root re-exports. Import from
`finstack_quant_covenants::` directly.

## Evaluation

```rust
use finstack_quant_core::dates::{create_date, Tenor};
use time::Month;
use finstack_quant_covenants::{
    Covenant, CovenantEngine, CovenantOutcome, CovenantScope, CovenantSpec, CovenantType,
    CovenantValue, HashMapMetricSource,
};

fn main() -> finstack_quant_core::Result<()> {
    let covenant = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_total_leverage",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    let engine = CovenantEngine::new(vec![
        CovenantSpec::with_metric(covenant, "debt_to_ebitda").with_denominator_metric("ebitda"),
    ]);

    let metrics = HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.25), ("ebitda", 100.0)])?;
    let test_date = create_date(2025, Month::March, 31)?;
    let reports = engine.evaluate(&metrics, test_date, CovenantScope::Maintenance)?;

    let report = &reports["max_total_leverage"];
    assert_eq!(report.outcome, CovenantOutcome::Passed);
    assert_eq!(report.passed(), Some(true));
    assert_eq!(report.threshold, Some(CovenantValue::Scalar(4.5)));
    assert_eq!(report.headroom_raw, Some(CovenantValue::Scalar(1.25)));
    Ok(())
}
```

## Explicit contract terms and outcomes

- `Covenant::new(covenant_type, label, scope, test_frequency, is_active, cure_period_days)`
  requires every operative term explicitly; no 30-day cure or maintenance scope default exists.
- `CovenantSpec::with_metric(covenant, metric_id)` requires an explicit `metric_id` for numeric
  tests; all 10 built-in leverage and coverage ratios require `.with_denominator_metric(...)`.
  Use `CovenantSpec::qualitative(covenant)` for `Negative` and `Affirmative`.
- `MaxCapex` and `MinLiquidity` require exact `CovenantValue::Decimal` or `CovenantValue::Money`.
- `CovenantOutcome` distinguishes `Passed`, `Breached`, `Indeterminate`, `Inactive`, `Waived`,
  `Untriggered`, `Incomplete`, and `RequiresExternalAssessment`. Invalid ratios produce
  `Indeterminate` (no modeled breach probability) unless the agreement sets
  `IndeterminatePolicy::ContractualBreach`.
- `CovenantReport::meta` is `None` unless `CovenantEngine::with_config` is supplied.
- `CovenantEngine::evaluate_and_track` takes `TrackingScope::Maintenance` or
  `TrackingScope::Incurrence(IncurrenceAction { action_id, occurrence_date })`, rejects
  backdated mutations and conflicting repeats, treats identical replays as no-ops, records
  dated `CureRecord`s, and checks numerical recovery against the **captured** breach threshold.
- `CovenantEngine::apply_consequences` orders eligible episodes oldest-first with `episode_id`
  tie-breaking, enforces `ConsequenceConflictPolicy` before mutating, preserves prior commits
  on partial failure, and returns `ConsequenceExecutionReport`.

## Forward projection

`ForecastMode` selects `Deterministic`, `Analytic { volatility, reference_date }`, or
`MonteCarlo { volatility, reference_date, num_paths, seed, antithetic }`. No default seed or
implicit stochastic reference date exists.

- `forecast_covenant` returns `CovenantForecast` with aligned `outcomes`, `threshold_sources`,
  `effective_descriptions`, separate `min_headroom_*` (relative) and `min_headroom_raw_*`
  (absolute) summaries, and `Option<f64>` probabilities (`None` outside the valid positive domain).
- `forecast_breaches` / `forecast_breaches_generic` return `BatchCovenantForecast`, separating
  complete `coverage` (including qualitative `CovLite` restrictions) from sorted `breaches`
  alerts carrying `inclusion_reasons` and Monte Carlo standard error. Stochastic alerts admit
  only `p > 0.0 && p >= cutoff`.
- Monte Carlo shares one chronological Brownian grid per exact `metric_id` across waivers and
  windows, requires even `num_paths >= 4` when antithetic, reports `MonteCarloSamplingMeta`
  and `SamplingEndpointFlag` (`Interior`, `ZeroHit`, `AllHit`), and raises `Error::Computation`
  on unresolved numerical failure.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-covenants
DOCTEST_PACKAGES=finstack-quant-covenants mise run rust-test --doctest
mise run rust-lint-crate -- finstack-quant-covenants
```
