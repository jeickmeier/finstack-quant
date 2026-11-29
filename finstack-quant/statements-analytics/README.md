# finstack-quant-statements-analytics

Analysis, reporting, templates, and runtime extensions layered on top of the
[`finstack-quant-statements`](../statements/README.md) evaluation engine.
Nothing here re-implements evaluation: every workflow builds or evaluates a
`FinancialModelSpec` through the statements crate and then interprets the
resulting `StatementResult`.

## Where it sits

Depends on [`finstack-quant-statements`](../statements/README.md) (models and
evaluation), [`finstack-quant-covenants`](../covenants/README.md) (covenant
forecasting), [`finstack-quant-valuations`](../valuations/README.md) (the DCF
instrument, terminal-value specs, market context), and
[`finstack-quant-core`](../core/README.md). `rayon` is a dependency only on
non-`wasm32` targets.

It is a leaf of the domain stack: no other domain crate depends on it. Only the
umbrella crate `finstack-quant` (which re-exports it as
`finstack_quant::statements_analytics`) and the `finstack-quant-py` /
`finstack-quant-wasm` binding crates consume it.

It defines no error type of its own: most of the crate returns
`finstack_quant_statements::Result`, and the ECL staging and covenant-forecast
paths return `finstack_quant_core::Result`.

| Need | Crate |
|------|-------|
| Build and evaluate statement models, formula DSL, checks | `finstack-quant-statements` |
| Scenarios, sensitivity, DCF, LBO, ECL, comps, reports, templates | `finstack-quant-statements-analytics` |
| Covenant specs, engine, breach tracking | `finstack-quant-covenants` |
| Instrument pricing and risk | `finstack-quant-valuations` |
| Dates, money, curves, core types | `finstack-quant-core` |

## Quick start

`CorporateAnalysisBuilder` evaluates a model once and optionally adds DCF equity
valuation and per-instrument credit context:

```rust
use finstack_quant_core::{currency::Currency, dates::PeriodId, money::Money};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{builtins::NonFiniteCheck, CheckSuite};
use finstack_quant_statements_analytics::analysis::CorporateAnalysisBuilder;
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = ModelBuilder::new("lbo-demo");
    builder.periods("2025Q1..Q4", None)?;
    builder.value_money(
            "revenue",
            &[
                (PeriodId::quarter(2025, 1)?, Money::new(10_000_000.0, Currency::USD)?),
                (PeriodId::quarter(2025, 2)?, Money::new(10_500_000.0, Currency::USD)?),
                (PeriodId::quarter(2025, 3)?, Money::new(11_000_000.0, Currency::USD)?),
                (PeriodId::quarter(2025, 4)?, Money::new(11_500_000.0, Currency::USD)?),
            ],
        );
    builder.compute("ebitda", "revenue * 0.25")?;
    builder.compute("ufcf", "ebitda * 0.6")?;
    builder.with_meta("currency", serde_json::json!("USD"));
    let model = builder.build()?;

    let checks = CheckSuite::builder("corporate")
        .add_check(NonFiniteCheck { nodes: finstack_quant_statements::checks::builtins::NodeSelection::all() })
        .build()?;

    let analysis = CorporateAnalysisBuilder::new(model)
        .dcf(0.10, TerminalValueSpec::GordonGrowth { stable_growth_rate: 0.02 })
        .net_debt_override(20_000_000.0)
        .checks(checks)
        .analyze()?;

    if let Some(equity) = &analysis.equity {
        println!("Equity value: {}", equity.equity_value);
    }

    Ok(())
}
```

`dcf()` reads a monetary free-cash-flow series from `ufcf`; its currency must
match `model.meta["currency"]`. Valuation and credit analysis require a
`CheckSuite` containing `NonFiniteCheck`; production three-statement models
should use `three_statement_checks`. Credit analysis also requires explicit
`.cfads_node(...)` and `.interest_coverage_node(...)` mappings. `.as_of(date)`
is the DCF valuation date and, with `.market(ctx)`, the statement visibility and
curve date. DCF discounting remains WACC-only. `.ltv_value_node(...)` supplies a
same-date collateral denominator for LTV.

## Module layout

Three public modules: `analysis`, `extensions`, `templates`. Inside `analysis`,
only `checks`, `backtesting`, `goal_seek`, `introspection`, and `reports` are
public module paths; everything else is `pub(crate)` and reaches callers through
re-exports at `analysis::*`. Import from `analysis` directly rather than naming
a submodule.

| Area | Key exports |
|------|-------------|
| Valuation | `CorporateAnalysisBuilder`, `CorporateAnalysis`, `CorporateValuationResult`, `DcfPeriodRow`, `evaluate_dcf`, `DcfOptions`, `dcf_sensitivity`, `DcfSensitivityResult`, `ExitMultipleBump`, `wacc` |
| LBO | `evaluate_lbo`, `LboRequest`, `LboResult`, `LboFunding`, `LboDebtFunding`, `LboAcquisition`, `LboEarnings`, `LboEarningsBasis`, `LboQualification`, `LboCheckSuite`, `LboCheckMappings`, `LboFundingResult`, `LboExitBridge` |
| Scenarios | `ScenarioSet`, `ScenarioDefinition`, `ScenarioResults`, `ScenarioDiff` |
| Sensitivity | `run_sensitivity`, `SensitivityConfig`, `SensitivityMode`, `SensitivityResult`, `ParameterSpec`, `TornadoEntry`, `generate_tornado_entries` |
| Variance | `run_variance`, `variance_bridge`, `VarianceConfig`, `VarianceReport`, `VarianceRow`, `BridgeChart`, `BridgeStep` |
| Credit | `capital_structure_summary`, `CapitalStructureSummary`, `CapitalStructureSummaryConfig`, `CapitalStructureTranche`, `DebtInstrumentKind`, `MaturityWallBucket`, `compute_credit_context`, `CreditContextMetrics`, `evaluate_covenants`, `forecast_breaches`, `StatementsAdapter` |
| Checks | `three_statement_checks`, `credit_underwriting_checks`, `lbo_model_checks`, `ThreeStatementMapping`, `CreditMapping`, `FormulaCheckSpec`, `render_check_report_text`, `render_check_report_html`, plus reconciliation / consistency / credit check types |
| ECL | `EclConfig`, `EclConfigBuilder`, `CeclEngine`, `CeclConfig`, `classify_stage`, `compute_ecl`, `compute_ecl_weighted`, `classify_stage_from_curves`, `compute_ecl_from_curve`, `compute_ecl_weighted_from_curves`, `StagingConfig`, `PdTermStructure` |
| Comps | `PeerSet`, `PeerFilter`, `PeerStats`, `compute_peer_multiples`, `compute_multiple`, `regression_fair_value`, `score_relative_value`, `percentile_rank`, `z_score`, `relative_value_report`, `RelativeValueReport`, `RelativeValueReportConfig`, `RelativeValueCompany`, `RelativeValueMultiple`, `RelativeValueDimension`, `RelativeValuePoint`, `DimensionExclusion`, `CompositeExclusion` |
| Goal seek | `goal_seek` |
| Backtesting | `backtest_forecast`, `ForecastMetrics` |
| Introspection | `DependencyTracer`, `DependencyTree`, `explain_formula`, `Explanation`, `render_tree_ascii`, `render_tree_detailed` |
| Reports | `PLSummaryReport`, `CreditAssessmentReport`, `CreditAssessment` |
| `extensions` | `CorkscrewExtension` + `CorkscrewConfig`/`CorkscrewReport`/`CorkscrewAccount`/`AccountType`/`CorkscrewStatus`; `CreditScorecardExtension` + `ScorecardConfig`/`ScorecardMetric`/`ScorecardReport`/`ScorecardStatus` |
| `templates` | the `roll_forward`, `vintage`, and `real_estate` modules (free functions over `ModelBuilder`) |

Item-level detail is in the rustdoc:
`cargo doc -p finstack-quant-statements-analytics --open`.

## Workflows

**Scenarios and variance.** `ScenarioSet` is an ordered map of named
`ScenarioDefinition`s, each with an optional `parent`, typed
`AmountOrScalar` node overrides and `forecast_overrides` that replace a node's
whole `ForecastSpec` (method, curves, seeds, volatilities, bounds). Child
overrides win over ancestors, and `trace` shows the resolution chain.
`evaluate_all(&model)` runs every case, with a fixed-rate capital structure
evaluated from an empty market; `evaluate_all_with_market(&model, &market,
as_of, observation_cutoff)` prices market-dependent instruments and reads
observations according to the explicit cutoff;
`diff(&results, baseline, comparison, metrics, periods)` returns a
`ScenarioDiff`;
`to_comparison_table` renders the set as a `TableEnvelope`.
`run_variance(&baseline, &comparison, &config)` yields a
`VarianceReport`, and `variance_bridge(...)` a `BridgeChart`.
`run_sensitivity(&model, &config)` sweeps `ParameterSpec`s and
`generate_tornado_entries` ranks the result. Statement-model Monte Carlo lives in
`finstack-quant-statements`, not here.

**Credit and covenants.** `capital_structure_summary` reports the debt stack by
waterfall payment class at one period: balances, leverage and coverage through
each class on LTM EBITDA and interest, and the maturity wall. A window short of a
year gives null ratios, never an annualised one. `compute_credit_context` derives coverage, leverage,
and LTV metrics from a `StatementResult` plus capital-structure cashflows.
`CreditNumeratorNodes` separates CFADS for DSCR from EBITDA/EBIT for interest
coverage. Instrument cashflows must already be in the reporting currency;
mixed-currency ratios fail. LTV is debt face divided by same-date collateral value. Metrics include cash DSCR, total (PIK) DSCR, and
fee-inclusive DSCR. `StatementsAdapter` implements the covenants crate's
`ModelTimeSeries` bridge, so covenant forecasts do not make that crate depend
on statements. `evaluate_covenants(&engine, &results)` tests compliance
at the end of every period in `results.periods` and `forecast_breaches` projects breaches over the
same periods; each period uses the covenants applicable on its end date (a
covenant window replaces the top-level set), and a metric is read only when an
applicable covenant needs it, so a missing or non-finite node fails only where
it is tested. For a single covenant pass `StatementsAdapter::new(&results)` to
`finstack_quant_covenants::forecast_covenant_generic`.

**Comps.** `relative_value_report(&subject, &universe, &config)` filters the
universe and returns what a comps screen draws, so a host computes nothing: one
row per company with one value per configured multiple, peer statistics,
percentile and z-score per multiple, and per dimension the same figures, the
regression with a fitted Y per scatter point, the signal it adds to the composite
or why it is excluded. It runs `score_relative_value` for the composite and
reports `None` with a reason when no dimension is usable, so the table still
renders. Metrics carry no currency: normalizing them is the caller's job.

**Checks.** `analysis::checks` extends the structural checks in
`finstack_quant_statements::checks::builtins` with cross-statement
reconciliation (`CapexReconciliation`, `DepreciationReconciliation`,
`DividendReconciliation`, `InterestExpenseReconciliation`), internal consistency
(`EffectiveTaxRateCheck`, `GrowthRateConsistency`, `WorkingCapitalConsistency`),
and credit reasonableness (`CoverageFloorCheck`, `LeverageRangeCheck`,
`LiquidityRunwayCheck`, `FcfSignCheck`, `TrendCheck`). The pre-built suites take
typed node-id mappings rather than hard-coded names, so they work against any
chart of accounts: `three_statement_checks(ThreeStatementMapping)`,
`credit_underwriting_checks(CreditMapping)`, and
`lbo_model_checks(ThreeStatementMapping, CreditMapping)`. All three return a
`finstack_quant_statements::checks::CheckSuite`, ready for
`Evaluator::with_checks`.

**ECL.** IFRS 9 staging (`classify_stage` from scalar PDs, `classify_stage_from_curves` from PD term structures, `StagingConfig`, `StagingTrigger`), measurement (`compute_ecl` / `compute_ecl_weighted` from cumulative-PD schedules, `compute_ecl_from_curve` / `compute_ecl_weighted_from_curves` with an `EclConfig`)
and CECL (`CeclEngine`, `CeclMethodology`), with single-exposure and weighted
paths. Stage 2/3 DPD
backstops fire at `days_past_due >= 30` / `>= 90` (bank / CECL alignment);
the display contract is `dpd_stage2 (dpd=30 >= 30)` /
`dpd_stage3 (dpd=90 >= 90)`. `Exposure` priced EAD is
`drawn + undrawn × ccf` via models `EadCalculator::new` (`undrawn` default `0.0`,
`ccf` default `0.75` / `DEFAULT_REVOLVER_CCF`). `RatingPdMap` is a
rating-keyed map of `RawPdCurve` values; a supplied rating missing from its PD source is an error. If either exposure
rating is `None`, the PD-delta test is explicitly skipped. `EclConfig`, `StagingConfig` and
`CeclConfig` defaults come from the embedded `ecl_policy.v1.json` registry.
`classify_stage_from_curves(exposure, current_pd_source, origination_pd_source, elapsed_years, config)`
compares reporting-date risk with the initial-recognition conditional PD over
the same remaining window, given survival to finite non-negative
`elapsed_years`, even when the rating label is unchanged; supply each exposure's own
initial-recognition snapshot as `origination_pd_source`. Weighted
IFRS 9 and CECL calculations define scenario IDs, weights, and LGD overrides
only in the `MacroScenario` values paired with `pd_sources`; configuration
objects contain calculation policy and no duplicate scenario list.
`StagingConfig.pd_delta_relative` defaults to `Some(2.0)`; `None` disables
relative PD staging and serializes as JSON `null`. Enabled thresholds must
be finite and non-negative.

**Templates.** Build-time free functions over `ModelBuilder`:
`roll_forward::add_roll_forward` (beginning + increases − decreases =
ending), `vintage::add_vintage_buildup` (cohort convolution;
`decay_curve[k]` is in **model periods**, not calendar years), and
`real_estate` (`add_rent_roll`, `add_noi_buildup`, `add_ncf_buildup`,
`add_property_operating_statement`, the last driven by `LeaseSpec`,
`ManagementFeeSpec`, and friends). `LeaseGrowthConvention` defaults to
`AnnualEscalator` (Argus/NCREIF anniversary bumps); `PerPeriod` must be set
explicitly. Templates only add nodes; they add no runtime behavior.
Real-estate amounts are per model period, not annualized, unless a field
says otherwise.

**Runtime extensions.** `CorkscrewExtension` validates roll-forward articulation
after evaluation (`expected = prev + Σ changes − Σ decreases`); pair
`add_roll_forward` increase/disposal nodes with `CorkscrewAccount.changes` /
`decreases`. `CreditScorecardExtension` applies weighted metric scoring on a
scale from a caller-supplied `RatingScaleRegistry` (no embedded or default
scale); the selected entry is snapshotted at construction and threshold and
minimum-rating labels are checked against it. Both are plain structs —
`CorkscrewExtension::new(cfg)` and `CreditScorecardExtension::new(cfg, &registry)?`,
then `execute(&model, &results)` — not trait objects.

## Conventions

- Ratios (DSCR, coverage, leverage, valuation multiples) are plain scalars:
  `2.0` means `2.0x`.
- Percentage-style inputs (WACC, growth rates, discounts) use decimal form:
  `0.10` means `10%`.
- `ScenarioDefinition.overrides` preserve scalar/monetary type and currency and
  are broadcast across **forecast** periods only, so historical actuals survive.
  Incompatible target-node units fail before evaluation. Overrides use the
  statements crate's `Value > Forecast > Formula` precedence.
- Monetary outputs (`equity_value`, `enterprise_value`, `net_debt`,
  `terminal_value_pv`) are `Money` in the evaluated model's currency; coverage
  and leverage metrics are unitless scalars.
- `.ltv_value_node` elects a same-date collateral valuation path for LTV.
  `evaluate_credit_context` separately admits explicit debt-to-enterprise-value
  observations and gives coverage for requested dates.
- `SensitivityMode::Diagonal` runs in parallel on rayon on native targets and
  serially on `wasm32`. `FullGrid` and `Tornado` are always serial. Every mode
  drives `Evaluator::prepare` / `evaluate_prepared`, so the model's formulas are
  compiled once per sweep.

Workspace-wide invariants (Decimal vs f64, currency safety, serde strictness)
are in [INVARIANTS.md](../../INVARIANTS.md).

## Bindings

- **Python** — `finstack_quant.statements_analytics`: sensitivity, variance,
  scenario sets, backtesting, goal seek, introspection, DCF and corporate
  analysis, the check runners and report renderers, comps, ECL, the corkscrew and
  scorecard extensions, and the roll-forward / vintage / real-estate templates.
- **WASM** — `statements_analytics` namespace in
  `finstack-quant-wasm/exports/statements_analytics.js`: `runSensitivity`,
  `runVariance`, `evaluateScenarioSet`, `evaluateScenarioSetWithMarket`,
  `backtestForecast`,
  `generateTornadoEntries`, `goalSeek`, `evaluateDcf`, `dcfSensitivity`,
  `evaluateLbo`, `runCorporateAnalysis`, `wacc`, `scenarioDiff`,
  `varianceBridge`, `explainFormula`, the `DependencyTracer`,
  `CorkscrewExtension` and `CreditScorecardExtension` classes, the ECL entry
  points (`classifyStage`, `computeEcl`, `computeEclWeighted`), the `add*`
  model templates, the report renderers, the check runners, and the comps
  helpers.

## Verification

```bash
cargo nextest run -p finstack-quant-statements-analytics --lib --test '*'
cargo test -p finstack-quant-statements-analytics --doc
cargo clippy -p finstack-quant-statements-analytics --lib --bins --tests --examples -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc -p finstack-quant-statements-analytics --no-deps
```

Integration tests live in `tests/`: `analysis_corporate.rs`,
`analysis_orchestrator.rs`, `analysis_scenario_set.rs`, `analysis_ecl.rs`,
`analysis_goal_seek.rs`, `analysis_monte_carlo.rs`, and
`extensions_scorecards.rs` are standalone targets; `checks_all.rs`,
`extensions_all.rs`, `forecast_all.rs`, and `integration_all.rs` are harness
entry points for the `checks/`, `extensions/`, `forecast/`, and `integration/`
module directories.

## See also

- [`../statements/README.md`](../statements/README.md)
- [`../covenants/README.md`](../covenants/README.md)
- [`../valuations/README.md`](../valuations/README.md)
- [`../core/README.md`](../core/README.md)
- [`../../docs/REFERENCES.md`](../../docs/REFERENCES.md) — DCF, coverage, and
  leverage source references
