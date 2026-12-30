# Persisted Contracts

Rust serde types are the source of truth for every JSON contract in this
workspace. Checked-in JSON Schemas are deterministic publication artifacts:

```text
runtime Serialize + Deserialize type
    -> JsonSchema derive
    -> crate registry
    -> deterministic emitter
    -> checked-in *.schema.json
```

Schema files, examples, bindings, and documentation never define a second
contract. The pre-release policy is documented in
[`SERDE_STABILITY.md`](SERDE_STABILITY.md).

## Contract rules

- Namespaced roots require an exact `schema: "finstack_quant.<contract>/1"`
  marker represented by a typed Rust enum.
- Numeric roots require `schema_version: 1`, represented by
  `finstack_quant_core::wire::SchemaVersion`.
- Missing, string-encoded, zero, and unsupported numeric markers fail.
- Persisted enums and tags use snake_case. External standards such as ISO
  currencies retain their prescribed spelling.
- Configuration and input objects deny unknown fields unless a field is an
  explicitly documented extension map.
- Dates are `YYYY-MM-DD` strings with JSON Schema `format: date`.
- Exact decimals are JSON strings matching
  `^-?\d+(\.\d+)?([eE][+-]?\d+)?$`; JSON numbers are rejected where a
  decimal is required.
- Rust and Python use identical snake_case contract names. WASM uses the
  corresponding camelCase API name and serializes the canonical Rust JSON.
- There are no aliases, alternate spellings, missing-marker fallbacks, or
  migration branches in the v1 contract.

## Root contract matrix

| Contract | Required marker | Runtime type / ingress | Published schema |
|---|---|---|---|
| Instrument | `finstack_quant.instrument/1` | `InstrumentEnvelope::from_slice_strict` | [instrument union and per-instrument schemas](../finstack-quant/valuations/schemas/instruments/1/) |
| Calibration request | `finstack_quant.calibration/1` | `CalibrationEnvelope::from_slice_strict` | [calibration](../finstack-quant/calibration/schemas/calibration/1/calibration.schema.json) |
| Calibration result | `finstack_quant.calibration/1` | `CalibrationResultEnvelope::from_slice_strict` | embedded in the calibration registry graph |
| Market context state | numeric `schema_version: 1` | `MarketContext::from_state_slice` | derived wherever the state is embedded |
| Financial model | numeric `schema_version: 1` | `FinancialModelSpec::from_slice_strict` | [financial model](../finstack-quant/statements/schemas/statements/1/financial_model_spec.schema.json) |
| Scenario | bare `ScenarioSpec`, no marker | `ScenarioSpec::from_json` | [scenario](../finstack-quant/scenarios/schemas/scenarios/1/scenario.schema.json) |
| Factor-model configuration | `finstack_quant.factor_model_config/1` | `FactorModelConfigEnvelope` serde, then `FactorModelConfig::validate` | [factor-model configuration](../finstack-quant/factor/schemas/factor_model/1/factor_model_config.schema.json) |
| Credit factor model | `finstack_quant.credit_factor_model/1` | `CreditFactorModel::from_json` | [credit factor model](../finstack-quant/factor/schemas/factor_model/1/credit_factor_model.schema.json) |
| Attribution request | `finstack_quant.attribution/1` | `AttributionEnvelope` serde | [attribution request](../finstack-quant/attribution/schemas/attribution/1/attribution.schema.json) |
| Attribution result | `finstack_quant.attribution/1` | `AttributionResultEnvelope` serde | [attribution result](../finstack-quant/attribution/schemas/attribution/1/attribution_result.schema.json) |
| Margin | `finstack_quant.margin/1` | `MarginEnvelope::from_slice` | [margin](../finstack-quant/margin/schemas/margin/1/margin.schema.json) |
| Curve-fit model spec | `finstack_quant.curve_fit_spec/1` | `ModelSpec::from_slice_strict` | [model spec](../finstack-quant/curve_fit/schemas/curve_fit/1/model_spec.schema.json) |
| Curve-fit published curve | `finstack_quant.curve_fit_published_curve/1` | `PublishedCurve::from_slice_strict` | [published curve](../finstack-quant/curve_fit/schemas/curve_fit/1/published_curve.schema.json) |
| Portfolio materialization | `finstack_quant.portfolio_materialization/1` | `Portfolio::from_materialization` | [portfolio materialization](../finstack-quant/portfolio/schemas/portfolio/1/portfolio_materialization.schema.json) |
| Valuation result | numeric `schema_version: 1` | `ValuationResult` serde | [valuation result](../finstack-quant/valuations/schemas/results/1/valuation_result.schema.json) |
| Statement result | numeric `schema_version: 1` | `StatementResult` serde | [statement result](../finstack-quant/statements/schemas/statements/1/statement_result.schema.json) |
| Portfolio result | numeric `schema_version: 1` | `PortfolioResult` serde | derived where embedded |
| Portfolio optimization result | numeric `schema_version: 1` | `PortfolioOptimizationResult` serde | [portfolio optimization result](../finstack-quant/portfolio/schemas/portfolio/1/portfolio_optimization_result.schema.json) |

`MarginEnvelope` preserves three closed root shapes:
`otc_margin_spec`, `csa_spec`, and `margin_call`. Portfolio materialization
contains a typed `InstrumentEnvelope`; implementations may retain raw bytes
only after typed validation succeeds.

The optional `capture` field on `ValuationResult` uses the same
[`PricingCapture`](../finstack-quant/models/src/capture/mod.rs) as direct
model pricing. An in-memory result embeds the selected datasets. A
successful streamed export records the delivered count and leaves the path
dataset absent. Preserve the individual chunks separately to replay the
export. See [pricing paths and lattice windows](PRICING_CAPTURE.md).

## Generated component schemas

The registries also publish reusable, runtime-backed components:

- cashflow schedule, coupon, fee, amortization, prepayment, recovery, and
  default-model contracts under
  [`cashflow/1`](../finstack-quant/cashflows/schemas/cashflow/1/);
- rate, credit, inflation, volatility, and cross-currency market quotes under
  [`market/1`](../finstack-quant/calibration/schemas/market/1/);
- `Date`, `Decimal`, `Currency`, `Money`, IDs, tenors, day counts, business-day
  conventions, diagnostics, and closed pricing-override maps under
  [`common/1`](../finstack-quant/valuations/schemas/common/1/);
- credit calibration inputs and configuration, credit level and period
  decompositions, and factor and position risk results under
  [`factor_model/1`](../finstack-quant/factor/schemas/factor_model/1/);
- econometric specifications, estimates and test results under
  [`econ/1`](../finstack-quant/econ/schemas/econ/1/), listed in the
  [Econ registry](../finstack-quant/econ/src/schema/registry.rs);
- the financial-statement normalization sidecar/configuration contract
  (add-back and deduction adjustments, caps, and self-referential cap base
  mode) — not a root envelope — in
  [`normalization_config.schema.json`](../finstack-quant/statements/schemas/statements/1/normalization_config.schema.json);
- the tagged instrument payload `InstrumentJson` (the envelope's `instrument`
  field, embedded by portfolio positions and candidates) in
  [`instrument_json.schema.json`](../finstack-quant/valuations/schemas/common/1/instrument_json.schema.json);
- every other serde type the bindings exchange with a host (analytics results,
  covenant engines and reports, margin and XVA results, model parameters and
  results, portfolio analytics results and specs, statements-analytics
  configurations and reports, and valuation side results), under
  `analytics/1`, `covenants/1`, `margin/1`, `models/1`, `portfolio/1`,
  `statements_analytics/1`, `scenarios/1` and `results/1`. Each crate's
  `schemas/index.json` lists them; the WASM package generates its TypeScript
  declarations from them.

Every instrument artifact is generated from the same registry that owns its
serde tag, example provider, binding exposure, and single-variant envelope.

### Econometric inputs and results

Econ publishes components without a persisted model envelope. The `1` in
`econ/1` versions the schema path. A specification such as `LinearSpec`
has no `schema` or `schema_version` field. Observations passed separately
to the estimator stay separate from the specification. To reproduce a fit,
retain those inputs, their order and units, and the specification together.

The Python results that own econometric charts expose native fields as
attributes. Pass a saved `LinearFit` back to prediction with
`econ.LinearFit.from_json(payload)`. Its `to_json()` output uses the same
fields as the WASM record. The chart guide lists the
[result types](../finstack-quant-py/finstack_quant/reporting/README.md#econometrics).
Specifications and the remaining wire records still use schema fields directly.

The [Rust estimators](../finstack-quant/econ/src/lib.rs) check relationships
between fields and arrays at calculation time. Names define coefficient,
series or sector order. Flat matrices use row-major order. Original row
indices are zero-based. When a test statistic or probability is unavailable,
preserve its absence and the accompanying warning or reason. A probability
of zero is a distinct result. See the [methodology inventory](decisions/financial/econ/README.md)
for sample selection, axis conventions and inference assumptions.

#### Performance tests and persistence

All observations are chronological, finite, equally spaced and paired by
position when two series are supplied. Align dates before calling. The
[examples](../finstack-quant/econ/README.md#test-a-performance-metric)
show the expected units and distinguish a unit-root test from a fitted
half-life.

| Rust and Python | WebAssembly | Specification | Result |
| --- | --- | --- | --- |
| `metric_test` | `metricTest` | `metric_spec` | `metric_test` |
| `joint_metric_test` | `jointMetricTest` | `joint_metric_spec` | `joint_metric_test` |
| `adjust_p_values` | `adjustPValues` | Adjustment name | Probabilities in input order |
| `sharpe_test` | `sharpeTest` | `sharpe_spec` | `sharpe_test` |
| `deflated_sharpe` | `deflatedSharpe` | `deflated_sharpe_spec` | `deflated_sharpe` |
| `reality_check`, `spa_test` | `realityCheck`, `spaTest` | `selection_spec` | `selection_test` |
| `wald_test` | `waldTest` | `linear_fit`, `wald_spec` | `wald_test` |
| `rolling_linear` | `rollingLinear` | `rolling_spec` | `rolling_fit` |
| `chow_test` | `chowTest` | Split and `linear_spec` | `chow_test` |
| `cusum_test` | `cusumTest` | `linear_fit` | `cusum_test` |
| `adf` | `adf` | `adf_spec` | `adf_test` |
| `kpss` | `kpss` | `kpss_spec` | `kpss_test` |
| `variance_ratio` | `varianceRatio` | Integer horizons | `variance_ratio_test` |
| `hurst` | `hurst` | Integer maximum lag | `hurst_fit` |
| `mean_reversion` | `meanReversion` | Levels alone | `mean_reversion` |
| `half_life_interval` | `halfLifeInterval` | `half_life_spec` | `half_life_interval` |
| `ou_fit` | `ouFit` | Sampling time step | `ou_fit` |
| `engle_granger` | `engleGranger` | `engle_granger_spec` | `engle_granger_test` |
| `johansen` | `johansen` | `johansen_spec` | `johansen_test` |
| `reversion_report` | `reversionReport` | `reversion_spec` | `reversion_report` |
| `spread_study` | `spreadStudy` | `spread_study_spec` | `spread_study` |

For `metric_test`, keep the metric function and its parameters alongside
the inputs for reproducibility. Only the resampling options and numerical
outputs travel over the wire. The synchronous callback receives a borrowed
slice in Rust, a fresh list in Python or a fresh `Float64Array` in JS.
An absent second series requests a one-sample test. Its wire
`estimate_b` is null. Unstable AR(1) fits similarly return null for
`equilibrium` and `half_life`.

For `joint_metric_test` the callback receives the entire sample in row-major
order, flat in Rust, a list of rows in Python or an array of Float64Array
rows in JS. A scalar result uses the label `value`. A named result uses
stable labels on every draw. Both covariance axes follow the output
metric order. An absent endpoint denotes an unbounded side. In a half-life
interval consult `unbounded` to distinguish this from a failed calculation.

#### Investment signals and risk

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `forward_returns` | `forwardReturns` | `forward_spec` | `forward_returns` |
| `signal_study` | `signalStudy` | `forward_returns`, `signal_spec` | `signal_study` |
| `fama_macbeth` | `famaMacbeth` | `forward_returns`, `fama_mac_beth_spec` | `fama_mac_beth_fit` |
| `arch_lm` | `archLm` | `arch_lm_spec` | `arch_lm_test` |
| `distribution_fit` | `distributionFit` | `distribution_spec` | `distribution_fit` |
| `regime` | `regime` | `regime_spec` | `regime_fit` |
| `garch` | `garch` | `garch_spec` | `garch_fit` |
| `volatility_forecast` | `volatilityForecast` | `garch_fit`, `volatility_spec` | `volatility_forecast` |
| `risk_backtest` | `riskBacktest` | `risk_spec` | `risk_backtest` |
| `risk_replay` | `riskReplay` | `risk_replay_spec` | `risk_replay` |

Use one integer period grid for release dates, decision dates and returns
within each signal study. Keep missing outcomes in the prepared panel
to preserve the original portfolio assignments. Replay targets use
nonoverlapping one-period outcomes with signed lower-tail VaR and ES.
See [ECON-032](decisions/financial/econ/32-finance.md) for eligibility
rules and the difference between filtered and retrospective estimates.

#### Time series, structural shocks and forecast accuracy

The [time-series registry](../finstack-quant/econ/src/schema/time_series.rs)
defines the input and result for each call. The following schema names omit
the `.schema.json` suffix. Both hosts accept one specification and preserve
snake case in nested fields. See the [case map](../finstack-quant/econ/tests/reference/2026-12-29-stage9.md)
for the independent controls and supported variants.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `calendar_sample` | `calendarSample` | `calendar_spec` | `calendar_fit` |
| `hamilton` | `hamilton` | `hamilton_spec` | `hamilton_fit` |
| `baxter_king` | `baxterKing` | `baxter_king_spec` | `baxter_king_fit` |
| `beveridge_nelson` | `beveridgeNelson` | `beveridge_nelson_spec` | `beveridge_nelson_fit` |
| `correlated_components` | `correlatedComponents` | `correlated_components_spec` | `correlated_components_fit` |
| `boosted_hp` | `boostedHp` | `boosted_hp_spec` | `boosted_hp_fit` |
| `transfer` | `transfer` | `transfer_spec` | `transfer_fit` |
| `ar_spectrum` | `arSpectrum` | `ar_spectrum_spec` | `ar_spectrum_fit` |
| `fourier_filter` | `fourierFilter` | `fourier_filter_spec` | `fourier_filter_fit` |
| `periodogram_test` | `periodogramTest` | `periodogram_test_spec` | `periodogram_test_fit` |
| `long_run_covariance` | `longRunCovariance` | `long_run_spec` | `long_run_fit` |
| `filter_response` | `filterResponse` | `filter_response_spec` | `filter_response_fit` |
| `burg_spectrum` | `burgSpectrum` | `burg_spectrum_spec` | `burg_spectrum_fit` |
| `unit_root` | `unitRoot` | `root_spec` | `root_fit` |
| `panel_roots` | `panelRoots` | `panel_root_spec` | `panel_root_fit` |
| `bubble_scan` | `bubbleScan` | `bubble_spec` | `bubble_fit` |
| `variance_tests` | `varianceTests` | `variance_tests_spec` | `variance_tests_fit` |
| `stability` | `stability` | `stability_spec` | `stability_fit` |
| `cointegrating_regression` | `cointegratingRegression` | `cointegrating_spec` | `cointegrating_fit` |
| `residual_cointegration` | `residualCointegration` | `residual_coint_spec` | `residual_coint_fit` |
| `panel_cointegration` | `panelCointegration` | `panel_coint_spec` | `panel_coint_fit` |
| `ardl_bounds` | `ardlBounds` | `ardl_bounds_spec` | `ardl_bounds_fit` |
| `midas` | `midas` | `midas_spec` | `midas_fit` |
| `var_analysis` | `varAnalysis` | `var_analysis_spec` | `var_analysis_fit` |
| `vecm_system` | `vecmSystem` | `vecm_system_spec` | `vecm_system_fit` |
| `svec` | `svec` | `svec_spec` | `svec_fit` |
| `identify` | `identify` | `identification_spec` | `identification_fit` |
| `summarize_shocks` | `summarizeShocks` | `shock_summary_spec` | `shock_summary_fit` |
| `shocks` | `shocks` | `shock_spec` | `shock_fit` |
| `separate` | `separate` | `separation_spec` | `separation_fit` |
| `variance_shifts` | `varianceShifts` | `variance_shift_spec` | `variance_shift_fit` |
| `shock_tests` | `shockTests` | `shock_tests_spec` | `shock_tests_fit` |
| `svarma` | `svarma` | `svarma_spec` | `svarma_fit` |
| `fundamentalness` | `fundamentalness` | `fundamentalness_spec` | `fundamentalness_fit` |
| `projections` | `projections` | `projection_study_spec` | `projection_study_fit` |
| `structural_projection` | `structuralProjection` | `structural_projection_spec` | `structural_projection_fit` |
| `panel_var` | `panelVar` | `panel_var_spec` | `panel_var_fit` |
| `panel_causality` | `panelCausality` | `panel_causality_spec` | `panel_causality_fit` |
| `quantile_var` | `quantileVar` | `quantile_var_spec` | `quantile_var_fit` |
| `forecast_accuracy` | `forecastAccuracy` | `accuracy_spec` | `accuracy_fit` |

Supply consecutive rows in chronological order for undated dense estimators.
For explicitly dated input, preserve the original release days and period
ordinals. A missing value, an unavailable horizon and a numerical zero
carry different information. Read each result in its declared axis order.
In `shocks`, response indices start at impact and variance shares start
at step one. Resampling takes seeds and declarative restrictions.

#### Latent states, volatility and nowcasting

The [latent model registry](../finstack-quant/econ/src/schema/latent.rs)
publishes the following contracts. Each call accepts one specification.
The table omits the `.schema.json` suffix. Nested keys use snake case on
both hosts. The [case index](../finstack-quant/econ/tests/reference/2026-12-29-stage10.md)
records which options have independent checks.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `linear_states` | `linearStates` | `linear_state_spec` | `linear_state_fit` |
| `riccati` | `riccati` | `riccati_spec` | `riccati_fit` |
| `components` | `components` | `components_spec` | `components_fit` |
| `sarima` | `sarima` | `sarima_spec` | `sarima_fit` |
| `arfima` | `arfima` | `arfima_spec` | `arfima_fit` |
| `memory_test` | `memoryTest` | `memory_test_spec` | `memory_test_fit` |
| `seasonal_adjustment` | `seasonalAdjustment` | `seasonal_spec` | `seasonal_fit` |
| `seasonal_reconstruction` | `seasonalReconstruction` | `seasonal_reconstruction_spec` | `seasonal_components` |
| `threshold_test` | `thresholdTest` | `threshold_test_spec` | `threshold_test_fit` |
| `smooth_transition` | `smoothTransition` | `smooth_transition_spec` | `smooth_transition_fit` |
| `markov_switching` | `markovSwitching` | `switching_spec` | `switching_fit` |
| `conditional_variance` | `conditionalVariance` | `conditional_variance_spec` | `conditional_variance_fit` |
| `garch_midas` | `garchMidas` | `garch_midas_spec` | `garch_midas_fit` |
| `bekk` | `bekk` | `bekk_spec` | `bekk_fit` |
| `simulation_smoother` | `simulationSmoother` | `simulation_smoother_spec` | `simulation_smoother_fit` |
| `stochastic_volatility` | `stochasticVolatility` | `stochastic_volatility_spec` | `stochastic_volatility_fit` |
| `bayesian_var` | `bayesianVar` | `bayesian_var_spec` | `bayesian_var_fit` |
| `tvp_var` | `tvpVar` | `tvp_var_spec` | `tvp_var_fit` |
| `mixed_var` | `mixedVar` | `mixed_var_spec` | `mixed_var_fit` |
| `static_factors` | `staticFactors` | `static_factor_spec` | `static_factor_fit` |
| `factor_system` | `factorSystem` | `factor_system_spec` | `factor_system_fit` |
| `generalized_factors` | `generalizedFactors` | `generalized_factors_spec` | `generalized_factors_fit` |
| `quantile_factors` | `quantileFactors` | `quantile_factors_spec` | `quantile_factors_fit` |
| `factor_var` | `factorVar` | `factor_var_spec` | `factor_var_fit` |
| `vintage_bridge` | `vintageBridge` | `vintage_bridge_spec` | `vintage_bridge_fit` |
| `grouped_news` | `groupedNews` | `grouped_news_spec` | `grouped_news_fit` |

Use `observed` to mark available measurements in `linear_states`. A missing
date still advances the transition. Keep one-step predictions separate
from the full-sample smoother. In the publication archive, `month` is the
observation ordinal and `available` is the first publication day since
1970-01-01. Supply revisions as distinct releases. A missing source ID
remains missing when a bridge interpolates or carries an indicator.
Forecasts and impacts retain the target unit. Conditional variances use
squared units. The [worked example](../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/latent_states.ipynb)
compares the forecasts against the first published growth rate.

Several options change the information used in a fit or forecast.

- In `sarima` and `seasonal_adjustment`, `differencing` turns the common
  differencing orders into upper bounds. The result records seasonal and
  ordinary tests. The optional `x11` settings control endpoint treatment,
  span selection and extreme-value weights. Inspect the actual method
  and diagnostic before using seasonal components.
- In `threshold_test` and `smooth_transition`, supply a `future_driver`
  value per forecast period for an external trigger. Threshold regressions
  take `future_x` in period order, then training column order. The intervals
  condition on those future values.
- In `simulation_smoother`, a diffuse initial coordinate needs enough
  observed information to identify it. An unresolved direction fails
  validation before drawing sample paths.
- In `factor_system`, positive `transition_lags` selects full monthly VAR
  transitions. Forecast covariance conditions on fitted parameters.
  In `generalized_factors`, zero bandwidth selects the Bartlett lag count.
  Use `auto_window` for a rolling validation period, `cointegration` for
  common-level Johansen estimates and `block_lags` for singular block
  dynamics. Shock ordering follows the panel columns.

#### Regional accounts and production networks

The [production studies](../finstack-quant/econ/tests/reference/2026-12-29-production.md)
link fixed inputs to the [versioned contracts](../finstack-quant/econ/schemas/econ/1/).
Each call takes one specification. The schema names omit `.schema.json`.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `leontief` | `leontief` | `io_spec` | `io_fit` |
| `balance` | `balance` | `balance_spec` | `balance_fit` |
| `decompose` | `decompose` | `decomposition_spec` | `decomposition_fit` |
| `regional` | `regional` | `regional_spec` | `regional_fit` |
| `footprint` | `footprint` | `footprint_spec` | `footprint_fit` |
| `sparse_io` | `sparseIo` | `sparse_io_spec` | `sparse_io_fit` |
| `value_chain` | `valueChain` | `value_chain_spec` | `value_chain_fit` |
| `io_catalogue` | `ioCatalogue` | `io_catalogue_spec` | `io_catalogue_fit` |
| `read_io` | `readIo` | `io_read_spec` | `io_read_fit` |
| `inspect_io` | `inspectIo` | `io_read_spec` | `io_inspection` |
| `network_equilibrium` | `networkEquilibrium` | `network_spec` | `network_fit` |
| `incidence` | `incidence` | `incidence_spec` | `incidence_fit` |

Intermediate rows identify suppliers and columns identify buyers. Each
final-use column has a destination and a category. The regional identifier
is a pair. Its national label escapes `~` as `~0` and `/` as `~1` in each
component before joining with `/`. Demand shocks use the table's currency
units. Productivity, factor supply and markup shocks are log changes.
The caller supplies original bytes and retains the file and manifest.
Inspection preserves negative entries, separate reported output margins and
unreconciled discrepancies before any grouping. The strict reader requires
nonnegative balanced accounts. With fixed account margins, `balance` returns
the adjusted transactions in `table` for validation by the national solver.

#### Shared econometric workflows

The [replication study](../finstack-quant/econ/tests/reference/2026-12-30-shared.md)
links the public schema components below to fixed controls. Preserve the
source row and release axes when preparing a vintage. Use the stored
anchors to invert a forecast. Each table adapter consumes a validated fit.
Table cells retain full precision independently of display settings.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `prepare_sample` | `prepareSample` | `preparation_spec` | `preparation_fit` |
| `restore_sample` | `restoreSample` | `restoration_spec` | `restoration_fit` |
| `prepared_table` | `preparedTable` | `preparation_fit` | Core table |
| `report` | `report` | `report_spec` | `report_fit` |
| `ReportFit::to_table` / `ReportFit.to_arrow` | `reportTable` | `report_fit` | Core table |
| `ReportFit::to_prediction_table` / `ReportFit.to_prediction_table` | `reportPredictionTable` | `report_fit` | Core table |
| `matrix_diagnostics` | `matrixDiagnostics` | `matrix_diagnostics_spec` | `matrix_diagnostics_fit` |
| `bounded_regression` | `boundedRegression` | `bounded_regression_spec` | `bounded_regression_fit` |
| `expectation` | `expectation` | `expectation_spec` | `expectation_fit` |
| `generate_sample` | `generateSample` | `generator_spec` | `generator_fit` |
| `generate_batch` | `generateBatch` | `generator_batch_spec` | `generator_batch_fit` |
| `dataset` | `dataset` | `dataset_spec` | `dataset_fit` |
| `citations` | `citations` | `citation_spec` | `citation_fit` |
| `study_archive` | `studyArchive` | `study_archive_spec` | `study_archive_fit` |
| `exhibit` | `exhibit` | `exhibit_spec` | `exhibit_fit` |

A dataset catalogue lookup performs no network I/O. Supply normalized
bytes explicitly for an import. Keep large generator seeds as decimal
strings across JSON boundaries. A batch uses consecutive replicate indices
starting at `sample.source.replicate`. Each index selects its own stream,
so changing the chunk size preserves both order and draw identity. Retain
each failed outcome when analyzing the simulations. Pairs bootstrap results expose
`successful` in draw order, including failed replicates. Percentiles
require at least two usable draws and at most 5% failures.
The [archive format](../finstack-quant/econ/tests/reference/archive.md)
uses a bounded directory and typed records. The host owns storage.

In Python, `econ.report(spec)` returns an immutable `ReportFit`. Pass a saved
JSON document to `ReportFit.from_json` to restore it. Both table exports
check the full report and supply Core column roles and long-table metadata.
`print(report)` shows the text summary. `report.plot` reads the stored
numerical values. Render saved HTML and LaTeX only from trusted sources.
The Python `ExhibitFit.plot` accessor draws grouped layouts. Rust and
JavaScript can send the same labelled data to the [publication consumer](../finstack-quant/econ/tests/reference/publication.md).

#### Structural models

The [monetary study](../finstack-quant/econ/tests/reference/2026-12-30-structural.md)
traces one specification through equilibrium, estimation and policy analysis.
All hosts use the same declared equation and shock order. Component names
below omit `.schema.json`. A specification can be saved as data. Compile
and validate it again on load. A fitted policy carries its solution status,
so inspect existence and uniqueness before interpreting responses.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `steady_state` | `steadyState` | `model_spec` | `steady_state_fit` |
| `solve_policy` | `solvePolicy` | `policy_spec` | `policy_fit` |
| `dynamics` | `dynamics` | `dynamics_spec` | `dynamics_fit` |
| `recoverability` | `recoverability` | `recovery_spec` | `recovery_fit` |
| `perturbation` | `perturbation` | `perturbation_spec` | `perturbation_fit` |
| `recursive_utility` | `recursiveUtility` | `utility_spec` | `utility_fit` |
| `transition_path` | `transitionPath` | `transition_spec` | `transition_fit` |
| `constrained_minimum` | `constrainedMinimum` | `minimum_spec` | `minimum_fit` |
| `sovereign_default` | `sovereignDefault` | `default_spec` | `default_fit` |
| `collocation` | `collocation` | `collocation_spec` | `collocation_fit` |
| `estimate_model` | `estimateModel` | `estimation_spec` | `estimation_fit` |
| `match_model` | `matchModel` | `match_spec` | `match_fit` |
| `dsge_var` | `dsgeVar` | `dsge_var_spec` | `dsge_var_fit` |
| `particle_filter` | `particleFilter` | `particle_spec` | `particle_fit` |
| `household` | `household` | `household_spec` | `household_fit` |
| `cohorts` | `cohorts` | `cohort_spec` | `cohort_fit` |
| `continuous_economy` | `continuousEconomy` | `continuous_spec` | `continuous_fit` |
| `information` | `information` | `information_spec` | `information_fit` |
| `counterfactual` | `counterfactual` | `counterfactual_spec` | `counterfactual_fit` |
| `smc_squared` | `smcSquared` | `particle_spec` | `particle_fit` |
| `tempered_smc` | `temperedSmc` | `particle_spec` | `particle_fit` |
| `aggregate_law` | `aggregateLaw` | `aggregate_law_spec` | `aggregate_law_fit` |
| `realize` | `realize` | `realization_spec` | `realization_fit` |
| `household_choices` | `householdChoices` | `household_choice_spec` | `household_choice_fit` |
| `hank` | `hank` | `hank_spec` | `hank_fit` |

A shock is measured in the units of its equation loading. The impact date
comes first. State and control deviations, model levels and observed values
have distinct axes. For counterfactuals supply the information vintage and
instrument units explicitly. A policy innovation leaves the rule fixed.
Changing its coefficients requires a new solution.

#### Dated forecasts

The [Econ registry](../finstack-quant/econ/src/schema/registry.rs) exposes
eight pairs of input and result components. Names below omit the
`.schema.json` suffix. Wire fields retain snake case in every host.

| Rust and Python | WebAssembly | Input | Result |
| --- | --- | --- | --- |
| `ardl` | `ardl` | `ardl_spec` | `ardl_fit` |
| `predict_ardl` | `predictArdl` | `ardl_prediction_spec` | `ardl_prediction` |
| `nowcast` | `nowcast` | `nowcast_spec` | `nowcast_fit` |
| `conditional_var` | `conditionalVar` | `conditional_var_spec` | `conditional_var_fit` |
| `combine_forecasts` | `combineForecasts` | `combination_spec` | `combination_result` |
| `simulate_ardl` | `simulateArdl` | `ardl_simulation_spec` | `ardl_simulation` |
| `evaluate_forecasts` | `evaluateForecasts` | `forecast_evaluation_spec` | `forecast_evaluation` |
| `explain_forecast` | `explainForecast` | `explanation_spec` | `forecast_explanation` |

Use consecutive fiscal ordinals for `origin` and `period`. In a quarterly
study, fiscal Q1 has an ordinal divisible by four. The evaluator also
accepts a monthly grid. Keep `origin_end`, `period_end`, `available`, `issued`, `cutoff`,
`decision` and `as_of` in whole days since 1970-01-01. Inputs to each
forecast must be visible by the inclusive information cutoff, which
strictly precedes the decision. Each forecast must precede first publication.
The scoring cutoff can be later. Keep the release history, peer membership,
prior forecast archive, kernel options and seeds with the workflow. Build each
kernel input directly from dated releases, fiscal calendars, and optional
simulated or conditioned paths.

Record both fiscal closes (`origin_end` and `period_end`) on each schedule
row. Decisions follow the last known earlier close. A forward decision
must occur by the close of its origin period.
For scoring, collect each candidate forecast point from `predict_ardl`,
`nowcast`, `simulate_ardl`, `combine_forecasts`, or an external benchmark.
Supply those points as `forecasts` linked to `schedule` by `schedule_id`, with at most
one submission per model and schedule row. A failed attempt has a missing
`value` and a reason. An omitted submission remains missing. A genuine zero
is a usable value. Match `actuals` by issuer, target and period, retaining
each release ID and publication day. Preserve one unit and reporting basis
per series. Model names must be distinct. Evaluation reserves `__proto__`
for JavaScript transport.

For inference, retain the historical releases used as forecast bases in
`actuals`. A point's `base_id` identifies the corresponding release for its
issuer, target and `base_period`, published by the issue day. The base period
precedes the origin. Set `steps` to target period minus base period. A
one-quarter forecast can require two steps when the origin quarter has
yet to report. Only a common verified depth supports forward comparisons
with inference. Mixed or unverified depths still yield descriptive scores.

The [quarterly example](../finstack-quant/econ/README.md#quarterly-borrower-forecasts)
shows how to select a comparison and change the release policy. A later
revision can affect a subsequent decision under `latest`. Keep the original
model and weights frozen when rescoring it. Use realized-driver reruns
only in the explanation input.

## Canonical naming

The wire vocabulary uses full concept names:

- `frequency`, `day_count`, and `business_day_convention`;
- `*_currency` for currency-valued identifiers and `*_bp` for basis-point
  values;
- `as_of_spreads`;
- `vol_surface_id` for volatility-surface dependencies;
- `credit_curve_id` for every hazard-curve reference (instrument
  dependencies, function inputs and outputs); it always names a
  `HazardCurve`.

Day-count values are exactly `act_360`, `act_365f`, `act_365l`, `nl_365`,
`30_360`, `30e_360`, `30e_360_isda`, `act_act`, `act_act_isma`, and
`bus_252`.

Pricing configuration exposes three independent closed maps:
`instrument_pricing_overrides`, `metric_pricing_overrides`, and
`scenario_pricing_overrides`. Each defaults to empty when omitted, is omitted
when empty, and rejects `null`.

## Strict loading and canonical identity

Database or network ingress should use a bounded strict loader when one is
available. Strict loaders apply `LoadLimits`, verify the required marker,
deserialize the typed root, and run semantic validation. A JSON Schema check
does not replace semantic validation.

Canonical bytes are produced by `finstack_quant_core::canonical`:

- object keys are recursively sorted by UTF-8 bytes;
- array order is preserved;
- finite numbers use serde_json/Ryu's shortest representation;
- decimal strings, dates, enum labels, and extension-map values are preserved;
- output is compact UTF-8 JSON with no insignificant whitespace.

`content_hash(value)` hashes the domain-separated preimage
`b"finstack-canon/c1\0" || canonical_json_bytes` and returns
`sha256:<lowercase hex>`.

## Canonical fixtures

Each persisted root with a canonical fixture has matching canonical bytes,
content hash, and an owning test:

- [instrument](../finstack-quant/valuations/tests/data/canonical/instrument.json)
- [calibration](../finstack-quant/valuations/tests/data/canonical/calibration.json)
- [market context state](../finstack-quant/core/tests/data/canonical/market_context_state.json)
- [financial model](../finstack-quant/statements/tests/data/canonical/financial_model.json)
- [scenario](../finstack-quant/scenarios/tests/data/canonical/scenario.json)
- [factor-model configuration](../finstack-quant/factor/tests/data/canonical/factor_model_config.json)
- [credit factor model](../finstack-quant/factor/tests/data/canonical/credit_factor_model.json)
- [portfolio materialization](../finstack-quant/portfolio/tests/data/canonical/portfolio_materialization.json)

The adjacent `.sha256` files contain the domain-separated identity, not a raw
file digest.

## Generation and verification

`mise run gen-write` is the one write path for every generated artifact: the
schemas, the core reference tables, the WASM contract types, the facade
declaration and surface, and the pinned
registry snapshot. Every schema generator supports `--write`, `--check`,
`--list`, and `--output-root`; `gen-write` builds only the generator binaries
and runs them from `target/debug` through
`scripts/codegen/check_schema_generation.py` (gen-check reuses the local `rust-test`
build). The registry snapshot comes from the `gen_registry_snapshot` binary
(`--write` / `--check`), and the cross-host schema parity fixture from the WASM
facade test.

`mise run gen-check` is non-mutating. For the schemas it verifies registry inventory,
checked-in bytes, unique `$id` values, resolvable references, and v1-only
paths, and fails on generator-owned files that no registry lists.
`scripts/codegen/check_schema_generation.py` generates into two independent temporary
trees and requires identical bytes. The emitters sort
registry paths and JSON object keys and never include timestamps, absolute
paths, environment values, or randomness.

`scripts/codegen/check_schema_residue.py` rejects handwritten `JsonSchema`
implementations, schema macros and patchers, serde aliases, schema-only value
projections, obsolete generators, abbreviated persisted names, and malformed
replacement spellings.
