# finstack-quant-statements-analytics

Analysis, reporting, templates, and runtime extensions layered on top of the
[`finstack-quant-statements`](../statements/README.md) evaluation engine.
Nothing here re-implements evaluation: every workflow builds or evaluates a
`FinancialModelSpec` through the statements crate and then interprets the
resulting `StatementResult`.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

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
use finstack_quant_statements::checks::{
    CheckSuite,
    builtins::{NodeSelection, NonFiniteCheck},
};
use finstack_quant_statements_analytics::analysis::{
    CorporateAnalysisBuilder, CorporateDcfRequest, DcfInputs, DcfOptions, DcfProjection,
    StatementValuationCut, TerminalFcffBasis,
};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = ModelBuilder::new("dcf-demo");
    builder.source_snapshot("authored-forecast-2025-01-01");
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
        .add_check(NonFiniteCheck {
            nodes: NodeSelection::all(),
        })
        .build()?;

    let as_of = time::macros::date!(2025 - 01 - 01);
    let request = CorporateDcfRequest {
        cut: StatementValuationCut {
            as_of,
            observed_through: as_of,
            currency: Currency::USD,
        },
        inputs: DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth { stable_growth_rate: 0.02 },
            ufcf_node: "ufcf".to_owned(),
            net_debt_override: Some(20_000_000.0),
        },
        projection: DcfProjection {
            terminal_date: time::macros::date!(2025 - 12 - 31),
            normalized_annual_fcff: Some(TerminalFcffBasis::TrailingAdditive),
            forward_remainder_node: None,
            stable_growth_ceiling: Some(0.05),
        },
        options: DcfOptions::default(),
    };
    let analysis = CorporateAnalysisBuilder::new(model)
        .dcf(request)
        .checks(checks)
        .analyze()?;

    let valuation = analysis.equity.expect("requested DCF valuation");
    assert_eq!(valuation.periods.len(), 4);
    assert_eq!(valuation.net_debt, Money::new(20_000_000.0, Currency::USD)?);
    // Quarter-end ACT/365.25 schedule and 6.45m annual FCFF at 2% perpetual growth.
    assert!((valuation.enterprise_value.amount() - 80_859_691.98580113).abs() < 0.01);
    assert!((valuation.equity_value.amount() - 60_859_691.98580113).abs() < 0.01);

    Ok(())
}
```

The DCF reads monetary free cash flow from the request's `ufcf_node`, in the
currency identified by both the cut and `model.meta["currency"]`. The cut sets
the valuation date and separately limits observations to those published
through `observed_through`. Use `.market(ctx)` when instrument pricing needs
market data. The DCF discounts cash flows using the requested WACC.

Valuation and credit analysis require a `CheckSuite` containing
`NonFiniteCheck`. For production three-statement models, use
`three_statement_checks`. To include credit analysis, pass an explicit
borrowing-scoped `CorporateCreditRequest` to `.credit(request)`.

## Module layout

Three public modules: `analysis`, `extensions`, `templates`. Inside `analysis`,
only `checks`, `backtesting`, `goal_seek`, `introspection`, and `reports` are
public module paths; everything else is `pub(crate)` and reaches callers through
re-exports at `analysis::*`. Import from `analysis` directly rather than naming
a submodule.

| Area | Key exports |
|------|-------------|
| Valuation | `CorporateAnalysisBuilder`, `CorporateAnalysis`, `CorporateValuationResult`, `DcfPeriodRow`, `evaluate_dcf`, `CorporateDcfRequest`, `DcfOptions`, `dcf_sensitivity_on_results`, `DcfShockReport`, `wacc` |
| LBO | `evaluate_lbo`, `LboRequest`, `LboResult`, `LboFunding`, `LboDebtFunding`, `LboAcquisition`, `LboEarnings`, `LboEarningsBasis`, `LboQualification`, `LboCheckSuite`, `LboCheckPolicies`, `LboFundingResult`, `LboExitBridge` |
| Scenarios | `ScenarioSet`, `ScenarioDefinition`, `ScenarioResults`, `ScenarioDiff` |
| Sensitivity | `run_sensitivity`, `SensitivityConfig`, `SensitivityMode`, `SensitivityResult`, `ParameterSpec`, `TornadoEntry`, `generate_tornado_entries` |
| Variance | `run_variance`, `variance_bridge`, `VarianceConfig`, `VarianceReport`, `VarianceRow`, `BridgeChart`, `BridgeStep` |
| Credit | `capital_structure_summary`, `CapitalStructureSummary`, `CapitalStructureSummaryConfig`, `CapitalStructureTranche`, `DebtInstrumentKind`, `MaturityWallBucket`, `evaluate_credit_context`, `CreditContextReport`, `assess_statement_covenants`, `forecast_statement_covenants` |
| Checks | `three_statement_checks`, `credit_underwriting_checks`, `lbo_model_checks`, `ThreeStatementPolicy`, `CreditPolicy`, `STANDARD_ITEMS`, `FormulaCheckSpec`, `render_check_report_text`, plus reconciliation / consistency / credit check types |
| ECL | `EclConfig`, `CeclEngine`, `CeclConfig`, `classify_stage`, `compute_ecl`, `compute_ecl_weighted`, `compute_cecl`, `compute_ecl_from_curve`, `StagingConfig`, `PdTermStructure` |
| Comps | `PeerSet`, `PeerFilter`, `PeerStats`, `compute_multiple`, `regression_fair_value`, `score_relative_value`, `percentile_rank`, `z_score`, `relative_value_report`, `RelativeValueReport`, `RelativeValueReportConfig`, `RelativeValueCompany`, `RelativeValueMultiple`, `RelativeValueDimension`, `RelativeValuePoint`, `DimensionExclusion`, `CompositeExclusion` |
| Goal seek | `goal_seek`; `dcf_goal_seek` solves the terminal growth, WACC or exit multiple of a DCF |
| Backtesting | `backtest_forecast`, `ForecastMetrics` |
| Introspection | `DependencyTracer`, `DependencyTree`, `explain_formula`, `Explanation`, `render_tree_ascii`, `render_tree_detailed` |
| Reports | `PLSummaryReport`, `CreditAssessment`, `CreditAssessment::to_text` |
| `extensions` | `CorkscrewExtension` + `CorkscrewConfig`/`ArticulationCheck`/`CorkscrewReport`/`CorkscrewAccount`/`AccountType`/`CorkscrewStatus`; `CreditScorecardExtension` + `ScorecardTemplate`/`ScorecardConfig`/`ScorecardReport` and `internal_scorecard_template` |
| `templates` | the `roll_forward`, `vintage`, and `real_estate` modules (free functions over `ModelBuilder`) |

Item-level detail is in the rustdoc:
`cargo doc -p finstack-quant-statements-analytics --open`.

## Workflows

**Scenarios and variance.** `ScenarioSet` is an ordered map of named
`ScenarioDefinition`s, each with an optional `parent`, typed
`AmountOrScalar` node overrides and `forecast_overrides` that replace a node's
whole `ForecastSpec` (method, curves, seeds, volatilities, bounds). Child
overrides win over ancestors, and `trace` shows the resolution chain.
`evaluate_scenario_set(&model, &scenarios, None, None, None)` runs each case against the full
snapshot with an empty market. Supply the market, pricing date, and observation
cutoff together to price market-dependent instruments on the authored basis.
`scenario_diff(&results, baseline, comparison, metrics, periods)` returns a
`ScenarioDiff`. `to_comparison_table` renders the set as a `TableEnvelope`.
`run_variance(&baseline, &comparison, &config)` yields a
`VarianceReport`, and `variance_bridge(...)` a `BridgeChart`.
`run_sensitivity(&model, &config)` sweeps `ParameterSpec`s and
`generate_tornado_entries` ranks the result. Statement-model Monte Carlo lives in
`finstack-quant-statements`, not here.

**Credit and covenants.** `capital_structure_summary` reports the debt stack by
waterfall payment class at one period: balances, leverage and coverage through
each class on LTM EBITDA and interest, and the maturity wall. A window short of a
year gives null ratios when history is incomplete. `evaluate_credit_context`
measures selected credit ratios by borrowing and period on an identified
statement run. Collateral or enterprise values must match the borrowing,
currency, and closing date and identify their source. The report retains
unavailable rows, zero-service observations, and path coverage.

`assess_statement_covenants` tests selected reporting periods against a sourced
statement run at the elected observation cutoff. The request identifies the
covenant scope, test IDs, and the statement nodes and units that supply the
observations. The assessment retains active terms, missing evidence and
pass/fail reports. `forecast_statement_covenants` accepts projected test periods
after an explicit reference date and retains their assessment and breach
probabilities.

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
`LiquidityRunwayCheck`, `FcfSignCheck`, `TrendCheck`). The pre-built suites read
standard taxonomy items from the model by id (`total_assets`, `net_income`,
`total_debt`, ...), so a borrower's statements reach them through a source
mapping rather than a per-analysis node map:
`three_statement_checks(&model, ThreeStatementPolicy)`,
`credit_underwriting_checks(&model, CreditPolicy)`, and
`lbo_model_checks(&model, ThreeStatementPolicy, CreditPolicy)`. A policy holds
dated openings, warning thresholds and the comparison `CheckConfig`; it names
no node. Every check of a suite is always listed. The balance sheet identity,
the retained-earnings and cash roll-forwards, leverage and coverage are core:
one whose items the model lacks, or whose opening the policy does not state,
reports `incomplete`, and so does the suite. Any other check that cannot run
reports `unevaluated` with an informational finding that says why, and does
not change the suite's verdict. `credit_assessment`,
`score_statement` and the LBO exit bridge (`total_debt`, `cash`) read the same
ids. `STANDARD_ITEMS` lists every id these consumers read. All three suites
return a `finstack_quant_statements::checks::CheckSuite`, ready for
`Evaluator::with_checks`.

**ECL.** IFRS 9 staging (`classify_stage` from current and origination lifetime PDs, `StagingConfig`, `StagingTrigger`), measurement (`compute_ecl` / `compute_ecl_weighted` from cumulative-PD schedules under an `EclConfig` bucket width and LGD methodology, `compute_ecl_from_curve` over a PD term structure)
and CECL (`compute_cecl` from cumulative-PD schedules over `CeclEngine`, `CeclMethodology`), with single-exposure and weighted
paths. Stage 2/3 DPD
backstops fire at `days_past_due >= 30` / `>= 90` (bank / CECL alignment);
the display contract is `dpd_stage2 (dpd=30 >= 30)` /
`dpd_stage3 (dpd=90 >= 90)`. `Exposure` priced EAD is
`drawn + undrawn × ccf` via models `EadCalculator::new`. `undrawn` defaults
to `0.0`; a positive undrawn commitment requires an explicit `ccf`.
`EclConfig`, `StagingConfig` and
`CeclConfig` defaults come from the embedded `ecl_policy.v1.json` registry.
A supplied `CeclConfig` must give all required policy settings; omitting the
whole policy in Python or WASM selects the embedded policy.
`classify_stage(exposure, current_pd, origination_pd, config)` compares the
reporting-date lifetime PD with the initial-recognition PD over the same
remaining window, even when the rating label is unchanged. Weighted
IFRS 9 and CECL calculations define scenario IDs, weights, and LGD overrides
only in the `MacroScenario` values paired with `pd_sources`; configuration
objects contain calculation policy and no duplicate scenario list.
`StagingConfig.pd_delta_relative` defaults to `Some(2.0)`; `None` disables
relative PD staging and serializes as JSON `null`. An exact zero origination
PD also makes the relative trigger inapplicable; it does not disable the
absolute trigger. Enabled thresholds must be finite and non-negative.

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
`decreases`. `CreditScorecardExtension` gives an internal credit score from a versioned
`ScorecardTemplate`: factor groups graded by bands on formulas or by the analyst,
joined by weights or a two-way matrix, then moved by capped, dated notches. The run
must come from the model and name a source snapshot. With evidence missing there is no
grade, unless the template elects a smaller share for an advisory one.
`internal_scorecard_template` is an example of our own; no agency's grid is included.
Both are plain structs — `CorkscrewExtension::new(cfg)` and
`CreditScorecardExtension::new(cfg)?`, then `execute(&model, &results)` — not trait
objects.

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
  `runVariance`, `evaluateScenarioSet`, `backtestForecast`,
  `generateTornadoEntries`, `goalSeek`, `evaluateDcf`, `dcfGoalSeek`, `dcfSensitivityOnResults`,
  `evaluateLbo`, `runCorporateAnalysis`, `wacc`, `scenarioDiff`,
  `varianceBridge`, `explainFormula`, the `DependencyTracer`,
  `CorkscrewExtension` and `CreditScorecardExtension` classes, the ECL entry
  points (`classifyStage`, `computeEcl`, `computeEclWeighted`, `computeCecl`), the `add*`
  model templates, the report renderers, the check runners, and the comps
  helpers.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-statements-analytics
DOCTEST_PACKAGES=finstack-quant-statements-analytics mise run rust-test --doctest
mise run rust-lint-crate -- finstack-quant-statements-analytics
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
