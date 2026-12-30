# Architecture

Finstack Quant is a deterministic financial computation engine: a Rust
workspace with Python (PyO3) and WebAssembly (wasm-bindgen) bindings. All
financial logic lives in Rust. The bindings convert types, build wrappers and
map errors; the WASM package adds a namespaced JavaScript facade.

The numerical, determinism, sign, date and error rules every crate follows are
in [`INVARIANTS.md`](INVARIANTS.md). This document says where code lives,
which way dependencies point, and the invariants that cut across crates.

## Crate map

Paths are under `finstack-quant/` unless absolute. Packages are named
`finstack-quant-<name>`; the umbrella crate `finstack-quant` re-exports every
domain crate as a module (`finstack_quant::core`, `finstack_quant::valuations`,
…) and mounts `factor` at `finstack_quant::models::factor`.

| Crate | Owns | Depends on (normal dependencies) |
| --- | --- | --- |
| [`core`](finstack-quant/core/README.md) | `Money`, `Currency`, `Rate`; FX (`FxProvider`, `FxMatrix`); dates, calendars, day counts, schedules; market data (curves, surfaces, `MarketContext`); math (solvers, interpolation, statistics, linear algebra, RNG); expression engine; config and rounding; errors; `table` columnar envelope; persisted-contract and schema primitives | — |
| [`analytics`](finstack-quant/analytics/README.md) | Performance and risk statistics (`Performance`, `beta`, regression) | core |
| [`econ`](finstack-quant/econ/README.md) | Econometric estimators and statistical inference | core |
| [`cashflows`](finstack-quant/cashflows/README.md) | Schedule construction, accrual, currency-safe dated flows | core |
| [`covenants`](finstack-quant/covenants/README.md) | Covenant definitions, evaluation, breach forecasting | core |
| [`curve_fit`](finstack-quant/curve_fit/README.md) | Penalized additive curve fits from a declarative model spec | core |
| [`features`](finstack-quant/features/README.md) | Vectorized panel feature transforms | core |
| [`margin`](finstack-quant/margin/README.md) | CSA specs, VM/IM (SIMM, schedule, CCP), FRTB-SBA, SA-CCR, XVA. Exposure generation is out of scope; the `Marginable` trait is the seam `valuations` implements | core |
| [`arrow-interchange`](finstack-quant/arrow-interchange/README.md) (package `finstack-quant-arrow`) | `TableEnvelope` → Arrow `RecordBatch`; not re-exported by the umbrella | core |
| [`models`](finstack-quant/models/README.md) | Model kernels: closed form, Monte Carlo (`models::monte_carlo`), PDE, trees, Fourier, volatility, short rate, credit, copulas and correlation, liquidity | core, cashflows |
| [`factor`](finstack-quant/factor/README.md) | Multi-asset factor models: definitions, matching, covariance, risk decomposition, credit-factor calibration | core |
| [`valuations/macros`](finstack-quant/valuations/macros/README.md) | `FinancialBuilder` derive | — |
| [`valuations/core`](finstack-quant/valuations/core/README.md) | Pricing framework: `Instrument` trait, `Pricer` / `PricerRegistry`, `Family`, `MetricId` and metric registry, `ValuationResult`, market conventions. No instrument types | core, cashflows, margin, models, valuations/macros |
| [`valuations/rates`](finstack-quant/valuations/rates/README.md) | Rates and inflation instruments | valuations/core, core, cashflows, margin, models, valuations/macros |
| [`valuations/fixed-income`](finstack-quant/valuations/fixed-income/README.md) | Bonds, loans, agency MBS/TBA, dollar rolls, FI TRS, bond futures | valuations/core, core, cashflows, margin, models, valuations/macros |
| [`valuations/credit`](finstack-quant/valuations/credit/README.md) | CDS, CDS indices, tranches, CDS options | valuations/core, core, cashflows, margin, models, valuations/macros |
| [`valuations/equity`](finstack-quant/valuations/equity/README.md) | Equity spot, options, futures, TRS, variance, DCF, PE funds | valuations/core, core, cashflows, margin, models, valuations/macros |
| [`valuations/fx`](finstack-quant/valuations/fx/README.md) | FX spot, forwards, swaps, NDFs, futures, vanilla and exotic options | valuations/core, core, cashflows, models, valuations/macros |
| [`valuations/exotics`](finstack-quant/valuations/exotics/README.md) | Asian, barrier, lookback, range accrual, TARN, snowball, commodities | valuations/core, core, cashflows, models, valuations/macros |
| [`valuations/structured-credit`](finstack-quant/valuations/structured-credit/README.md) | Structured credit deals, agency CMOs, asset-backed facilities | valuations/core, valuations/fixed-income, valuations/rates, core, cashflows, models, valuations/macros |
| [`valuations`](finstack-quant/valuations/README.md) | Umbrella over the framework and the seven family crates under one path tree; instruments that hold other families' legs (basket, composite, levered real estate); the `STANDARD` registry; the JSON loader (the closed world of instrument types); schemas | valuations/core, the seven family crates, core, cashflows, models, valuations/macros |
| [`calibration`](finstack-quant/calibration/README.md) | Curve, hazard, inflation and vol bootstraps; SABR fits; base correlation; global calibration | valuations/core, valuations/rates, valuations/credit, core, cashflows, models |
| [`attribution`](finstack-quant/attribution/README.md) | Multi-period P&L attribution (waterfall, Taylor, metrics-based) | calibration, valuations, factor, models, core, cashflows |
| [`statements`](finstack-quant/statements/README.md) | Statement model graph and period evaluation (Value > Forecast > Formula) | valuations, covenants, core, cashflows |
| [`statements-analytics`](finstack-quant/statements-analytics/README.md) | DCF, scenario sets, sensitivity, ECL, backtesting, covenant forecasting | statements, valuations, covenants, models, core |
| [`scenarios`](finstack-quant/scenarios/README.md) | Deterministic shock and roll DSL and engine | attribution, calibration, statements, valuations, models, core, cashflows |
| [`portfolio`](finstack-quant/portfolio/README.md) | Positions and books, base-currency rollups | attribution, calibration, factor, margin, scenarios, valuations, core, cashflows |
| [`valuations/test-support`](finstack-quant/valuations/test-support/README.md) | Dev-only market builders, fixtures, tolerances | core, test-utils |
| [`test-utils`](finstack-quant/test-utils/README.md) | Golden-test framework (dev-dependency only) | — |
| [`goldens/rust`](goldens/README.md) at the repository root (package `finstack-quant-goldens`) | Public API results compared with external reference values; not published, not a default member | — |

Bindings: `finstack-quant-py` depends on every domain crate plus
`arrow-interchange`; `finstack-quant-wasm` on every domain crate, the
umbrella and its proc-macro crate `finstack-quant-wasm/macros` (package
`finstack-quant-wasm-macros`). No Rust crate depends on a binding.

## Dependency direction

```text
core → analytics, arrow-interchange, cashflows, covenants, curve_fit, econ, factor, features, margin
core + cashflows → models
core + cashflows + margin + models + macros → valuations/core
valuations/core (+ core, cashflows, models, macros) → rates, fixed-income, credit, equity, fx, exotics
fixed-income + rates → structured-credit
valuations/core + the seven family crates → valuations
valuations/{core, rates, credit} → calibration
calibration + valuations + factor + models → attribution
valuations + covenants → statements → statements-analytics
attribution + calibration + statements + valuations + models → scenarios
attribution + calibration + factor + margin + scenarios + valuations → portfolio
```

Rules the manifests keep:

- The six family crates depend on `valuations/core` and never on each other;
  only `structured-credit` builds on two of them.
- `models` never depends on `factor`. Every valuations crate depends on
  `models`, so a factor edit would otherwise rebuild the pricing stack. Factor's
  consumers (attribution, portfolio, the bindings) depend on it directly.
- No valuations crate depends on `calibration`; `valuations` uses it only as a
  dev-dependency for its tests.
- `margin` depends only on `core`.
- Platform differences are gated on the target, not on features: Rayon is
  compiled out for `wasm32` with `cfg(not(target_arch = "wasm32"))`. The only
  feature is `finstack-quant-py`'s `extension-module` (see
  [`.agents/rules/rust/code-standards.md`](.agents/rules/rust/code-standards.md)).

One rule the manifests cannot keep, because the dependency is inverted through
a trait:

- Calibration prices instruments to fit curves, and the quote-bump risk
  metrics in the valuations crates re-fit curves through
  `RecalibrationProvider`. The trait is declared in
  `valuations/core/src/recalibration.rs` and implemented only by
  `CachedRecalibrationProvider` in `calibration/src/recalibration/provider.rs`.
  The order is plain price → calibration → quote-bump risk. A metric that
  needs a provider fails with `recalibration_provider_missing` when none is
  attached, and inside `calibration` only `recalibration/provider.rs` and its
  re-export name the provider, so a fit cannot attach one;
  `scripts/checks/check_recalibration_boundary.py` enforces that.

One rule outside the Cargo workspace:

- The docs site (`docs-site/`) reads the engine: crate schemas, example
  inputs and the built packages. Nothing under `finstack-quant/`,
  `finstack-quant-py/` or `finstack-quant-wasm/` reads it back, so the engine
  builds and tests without it ([ADR 0017](docs/decisions/project/0017-library-first-product.md)).
  Input that an engine test and the docs site both need lives in the engine
  tree. `scripts/checks/check_docs_boundary.py` enforces that.

## Cross-cutting invariants

- **Determinism**: Decimal mode; stable ordering; parallel ≡ serial.
- **Currency safety**: arithmetic on `Money` requires one currency; FX
  conversion is always explicit.
- **Rounding and scale**: one global policy; the active `RoundingContext` is
  stamped into result metadata.
- **FX policy visibility**: the applied conversion strategy is recorded per
  layer (valuations, statements, portfolio).
- **Serde stability**: strict field names; inbound types deny unknown fields.
- **Columnar data**: `core::table` is the serializable columnar surface. There
  is no Polars dependency; `valuations::results::dataframe` emits flat JSON for
  pandas or Polars consumers.

## How a price is computed

A `MarketContext` (core) holds curves and surfaces. An instrument type in a
family crate implements `Instrument` (valuations/core). Its family's
`Family` static (`<family>/src/family.rs`) registers pricers keyed by
`InstrumentType` and `ModelKey`, and metric calculators keyed by `MetricId`.
The umbrella's `STANDARD` registry (`valuations/src/pricer/mod.rs`) joins the
seven families. Pricing returns a `ValuationResult` carrying the value, the
requested metrics and policy metadata (rounding context, FX policy).

The JSON path the bindings use, parse → validate → price, is in
`valuations/src/pricer/json/`; the closed list of instrument types with their
wire tags and examples is `with_instrument_json_registry!` in
`valuations/src/instruments/json_loader.rs`.

## Bindings and generated artifacts

- Python: Rust wrappers in `finstack-quant-py/src/bindings/` (one directory per
  crate); types and docstrings in the `.pyi` stubs under
  `finstack-quant-py/finstack_quant/`, compiled into the runtime `__doc__`.
- WASM: Rust exports in `finstack-quant-wasm/src/api/`; the published facade is
  `index.js` plus `exports/**/*.js`. The exports' `#[wasm_bindgen]` attributes
  and Rustdoc are the TypeScript types and JSDoc wasm-bindgen writes to
  `pkg/finstack_quant_wasm.d.ts`; the facade's `index.d.ts` is generated over it.
- Python ↔ WASM parity is tracked per namespace in
  `finstack-quant-py/parity_contract.toml`.
- JSON Schemas (`finstack-quant/*/schemas/`), the TypeScript contract types
  (`finstack-quant-wasm/types/generated/`), the WASM
  facade surface and the registry snapshot are generated from the Rust types.
  `mise run gen-write` regenerates all of them; `mise run gen-check` fails when
  one is stale.

## Where to start

- [`finstack-quant/valuations/core/src/pricer/README.md`](finstack-quant/valuations/core/src/pricer/README.md):
  instrument types, model keys, registries, the pricing pipeline.
- [`finstack-quant/valuations/core/src/instruments/README.md`](finstack-quant/valuations/core/src/instruments/README.md):
  the `Instrument` trait.
- [`finstack-quant/valuations/core/src/metrics/README.md`](finstack-quant/valuations/core/src/metrics/README.md)
  and [`results/README.md`](finstack-quant/valuations/core/src/results/README.md):
  metrics and `ValuationResult`.
- [`finstack-quant/valuations/ADDING_AN_INSTRUMENT.md`](finstack-quant/valuations/ADDING_AN_INSTRUMENT.md):
  every site a new instrument touches.
- [`CONTRIBUTING.md`](CONTRIBUTING.md): setup, the one gate (`mise run all`),
  pull requests and releases.
- [`scripts/README.md`](scripts/README.md): every checker, which convention it
  enforces, and which task runs it.

## Calculation index

This index locates shared statistical, econometric, numerical and financial calculations. Implementations, schemas, and [`finstack-quant-py/parity_contract.toml`](finstack-quant-py/parity_contract.toml) remain authoritative.

| Searchable terms / aliases | Canonical Rust symbol & source | Consumers (and local policy boundaries) | Units & missing-data contract | Host paths (Python / WASM) | Decision record | Independent test |
| --- | --- | --- | --- | --- | --- | --- |
| Summation, compensated sum, Neumaier, Kahan, dot product, norm, RMS, L2 | `kahan_sum`, `neumaier_sum`, `NeumaierAccumulator`, `scaled_sum`, `scaled_dot`, `ScaledSumOfSquares`, `scaled_norm`, `scaled_rms`, `scaled_mean_square` in [`core/src/math/summation.rs`](finstack-quant/core/src/math/summation.rs); `solver_multi.rs` | Core stats/solvers, Analytics, Econ, Features, Factor, Calibration, Margin, Statements, Statements Analytics | Caller units; finite inputs required (error on NaN/Inf or count > `2^53`); `+0.0` on empty sum/norm | `core.math.summation.*` | [CORE-NUMERICS-09](docs/decisions/financial/core-numerics/sample-statistics.md) | [`core/src/math/stats/tests.rs`](finstack-quant/core/src/math/stats/tests.rs) |
| Mean, variance, standard deviation, skewness, kurtosis, covariance, correlation, moments, EWMA, centering, standardization, Sharpe, Sortino, downside deviation | `mean`, `variance`, `population_variance`, `std_dev`, `population_std`, `skewness`, `excess_kurtosis`, `covariance`, `correlation`, `CenterScale` and `CenterScale::sample_variance_scaled` in [`core/src/math/stats/moments.rs`](finstack-quant/core/src/math/stats/moments.rs); `ScaledRatioOutcome`, `scaled_mean_excess`, `excess_risk_ratio`, `downside_deviation_scaled`, `downside_deviation_and_ratio`, `downside_risk_ratio` in [`core/src/math/stats/risk_ratios.rs`](finstack-quant/core/src/math/stats/risk_ratios.rs); `EwmaMoments`, `EwmaCorrelation` in `online.rs`; `ExactCentralMoments`, `exact_central_moments` in `exact.rs` | Core OLS/online, Analytics (scalar & rolling return risk), Econ (`sharpe`, `selection`), Features (z-score, rolling Sharpe, EWMA), Factor, Models, Statements (`formula_ewm`, aggregates), Statements Analytics (`comps`), Valuations (`composite`) | Caller units; finite inputs (`Ok(None)` when count < minimum or degenerate correlation/initial EWMA); signed zero-dispersion outcomes preserved in `ScaledRatioOutcome`; `Err` on unrepresentable nonzero outputs | `core.math.stats.*`, `analytics.*`, `features.*`, `econ.*` | [CORE-NUMERICS-09](docs/decisions/financial/core-numerics/sample-statistics.md), [Features 08/10/13](docs/decisions/financial/features/README.md), [Analytics Rolling Risk](docs/decisions/financial/analytics/09-rolling-return-risk.md) | [`core/src/math/stats/tests.rs`](finstack-quant/core/src/math/stats/tests.rs) |
| Ranks, tie groups, quantile buckets, percentiles, quantiles, median, MAD, R-7, expected shortfall, VaR | `DyadicSplit`, `split_dyadic_product`, `quantile`, `quantile_copy`, `quantile_sorted`, `quantiles_sorted`, `quantile_bounds_sorted`, `quantile_and_tail_mean_sorted`, `median`, `ScaledMedianMad`, `scaled_median_mad_in_place`, `expected_shortfall`, `empirical_upper_tail_mean` in [`core/src/math/stats/quantile.rs`](finstack-quant/core/src/math/stats/quantile.rs); `RankedOrder`, `TieGroup`, `closed_rank`, `open_percentile`, `midrank`, `closed_rank_bucket`, `midrank_bucket`, `count_less_and_equal` in [`core/src/math/stats/ranks.rs`](finstack-quant/core/src/math/stats/ranks.rs) | Core, Features (ranks, buckets, Hampel, winsorize, robust z-score), Analytics (return tails via Core only), Econ (`study`, `events`, `risk::replay`), Factor (boundary VaR/fractional ES with raw/clipped separation), Models (`portfolio_loss` upper tail), Valuations (`VarResult` signed R-7 VaR & fractional ES), Statements (`monte_carlo`), Statements Analytics (`valuation`, `comps`) | Caller units; `-0.0` canonicalized; bounded bucket counts (`1..=2^53`); exact `u128` bucket edges; signed tails without zero clipping in Analytics/Valuations | `core.math.stats.quantile`, `features.*`, `econ.*`, `analytics.Performance.*`, `valuations.calculate_var`, `models.correlation.*`, `models.factor.risk.*` | [CORE-NUMERICS-09](docs/decisions/financial/core-numerics/sample-statistics.md), [Features 15](docs/decisions/financial/features/15-cross-sectional-ranks-and-normal-scores.md), [Analytics 07](docs/decisions/financial/analytics/07-historical-tail-risk.md), [Valuations Historical Risk](docs/decisions/financial/valuations-framework/historical-risk.md), [Factor Historical Risk](docs/decisions/financial/factor/position-historical-risk.md) | [`core/src/math/stats/tests.rs`](finstack-quant/core/src/math/stats/tests.rs) |
| Proportional change, log ratio, cross ratio, log return, compounding, wealth, TWRR, CAGR, annualization | `measure_scalar_proportional_diff` in [`core/src/market_data/diff.rs`](finstack-quant/core/src/market_data/diff.rs); `proportional_change`, `stable_positive_log_ratio`, `stable_signed_log_ratio`, `stable_log_cross_ratio`, `stable_second_growth_diff` in [`core/src/math/log_ratio.rs`](finstack-quant/core/src/math/log_ratio.rs); `CompoundedReturn`, `CompoundedGrowth`, `compound_total_with_status`, `compound_cumulative`, `annualize_log_growth`, `annualize_positive_ratio` in [`core/src/math/growth.rs`](finstack-quant/core/src/math/growth.rs); [`analytics/src/returns.rs`](finstack-quant/analytics/src/returns.rs) | Core, Analytics (investment histories, aggregation, CAGR), Features (panel returns/logs), Econ (transforms, forward returns), Portfolio (contiguous date-grid `twrr_linked`, ACT/365F from first anniversary), Attribution, Scenarios (`horizon` annualization), Statements (`formula_timeseries` growth) | Decimal simple/log returns; terminal `-1` wipeout distinct from `-1.0` rounded small survivors; domain crates own date/day-count/terminal rules | `analytics.*`, `features.*`, `portfolio.twrr_linked` | [Analytics Returns](docs/decisions/financial/analytics/README.md), [Portfolio Performance](docs/decisions/financial/portfolio-attribution/04-performance-returns.md) | [`core/src/math/growth.rs`](finstack-quant/core/src/math/growth.rs), [`portfolio/tests/`](finstack-quant/portfolio/tests/) |
| Least squares, OLS, SVD regression, beta, slope, centered prediction, PCA, neutralization, constrained regression, Jacobian conditioning, finite differences | `LeastSquares`, `ols`, `PreparedDesign`, `ProjectedResiduals`, `DesignRankPolicy` in [`core/src/math/stats/ols.rs`](finstack-quant/core/src/math/stats/ols.rs); `ScaledFloat`, `scaled_float_sum`, `scaled_float_dot` and `common_exponent_values` in [`core/src/math/scaled.rs`](finstack-quant/core/src/math/scaled.rs), `BoundedSvd`, `ColumnScaledDesign`, `whitened_derivative_solve`, `condition_svd`, `condition_weighted_matrix` in [`core/src/math/linalg/svd.rs`](finstack-quant/core/src/math/linalg/svd.rs); `finite_diff_column` in [`core/src/math/solver_multi.rs`](finstack-quant/core/src/math/solver_multi.rs); [`core/src/math/stats/pca.rs`](finstack-quant/core/src/math/stats/pca.rs) (`TwoPartCenter`, `centered_contrasts`, `orient_tied_subspaces`, `full_spectrum_variance_shares`); `SimpleLinearFit`, `simple_slope` in [`core/src/math/stats/moments.rs`](finstack-quant/core/src/math/stats/moments.rs); `normalized_svd_fit` in [`analytics/src/regression/svd.rs`](finstack-quant/analytics/src/regression/svd.rs); [`models/src/rates/dtsm/var.rs`](finstack-quant/models/src/rates/dtsm/var.rs) | Core, Econ (inference/VAR/VECM/quantile/GMM/dynamic panel/PCA/reversion), Analytics (`constrained_least_squares`, `beta`, `multi_factor_greeks`), Features (`neutralize`, `rolling_regression`, `rolling_slope`, `pairwise_value`), Factor (`peel_fit`), Statements (`LinearFit`), Statements Analytics (`regression_fair_value`), Models (`DieboldLi`, `YieldPca`), Calibration (`bootstrap`/`global` FD diagnostics and direct-SVD Jacobian conditioning) | Caller units; finite inputs; domains own minimum sample count, intercept, rank cutoff, weights, declared parameter bounds, and inference policy | `core.math.stats.ols`, `analytics.constrained_least_squares`, `econ.linear`, `econ.pca`, `features.neutralize`, `features.rolling_regression`, `models.rates.dtsm.YieldPca`, `calibration.*` | [Analytics 14](docs/decisions/financial/analytics/14-svd-and-constrained-regression.md), [Features 20](docs/decisions/financial/features/20-scaled-svd-neutralization.md), [Features 21](docs/decisions/financial/features/21-rolling-regression-residuals.md), [Econ PCA](docs/decisions/financial/econ/22-pca.md), [Yield PCA](docs/decisions/financial/models-analytic/yield-pca.md), [Factor Credit Peel](docs/decisions/financial/factor/credit-beta-peel.md), [Calibration 15](docs/decisions/financial/calibration-framework/15-sensitivity-diagnostics.md) | [`core/src/math/stats/tests.rs`](finstack-quant/core/src/math/stats/tests.rs), [`analytics/src/regression/tests.rs`](finstack-quant/analytics/src/regression/tests.rs), [`features/tests/features/audit_regressions.rs`](finstack-quant/features/tests/features/audit_regressions.rs), [`econ/tests/golden/`](finstack-quant/econ/tests/golden/), [`models/tests/models/dtsm_serde.rs`](finstack-quant/models/tests/models/dtsm_serde.rs), [`calibration/src/solver/global/tests.rs`](finstack-quant/calibration/src/solver/global/tests.rs) |
| Covariance, correlation matrix, PSD validation, Cholesky, nearest correlation, Ledoit–Wolf shrinkage, symmetric quadratic form, allocation weights, risk budgeting, capital apportionment | `sample_and_ledoit_wolf_covariance`, `ledoit_wolf_shrinkage`, `covariance_pair_correlation`, `covariance_to_correlation`, `pearson_correlation_matrix`, `validate_covariance_matrix`, `validate_correlation_matrix`, `cholesky_correlation`, `cholesky_decomposition`, `nearest_correlation`, `SymmetricQuadraticForm`, `symmetric_quadratic_form`, `symmetric_quadratic_form_excluding` in [`core/src/math/linalg/mod.rs`](finstack-quant/core/src/math/linalg/mod.rs), `factor.rs`, `nearest_correlation.rs`, `quad.rs`, `shrinkage.rs`; `allocate_weights` in [`portfolio/src/allocation/engine.rs`](finstack-quant/portfolio/src/allocation/engine.rs) | Core, Analytics (`correlation_matrix`), Econ (`correlation` / DCC), Factor (`FactorCovarianceMatrix`, `AlignedFactorChanges`, credit assembly, parametric factor & position risk), Models (`correlation`), Portfolio (`allocation`: `std_dev` inverse-vol, CCD active-PD risk budgeting, exact `BigRational` largest-remainder capital apportionment), Margin (FRTB/SIMM) | Complete aligned columns/panels; correlation `Option<f64>` in `[-1, 1]` (`None` on zero-variance axes in credit static correlation); finite symmetric matrices; explicit PSD vs strict active-block PD and bounded repair caps; checked quadratic conservation & `None` shares/transformed marginals at zero risk; exact `DecimalWire` fixed weights/budgets summing to `1` | `models.correlation.*`, `models.factor.credit.*`, `models.factor.risk.*`, `analytics.Performance.correlation_matrix`, `portfolio.allocate_weights`, `portfolio.allocateWeights` | [Credit Variance](docs/decisions/financial/factor/credit-variance.md), [Credit Covariance](docs/decisions/financial/factor/credit-covariance.md), [Factor Risk](docs/decisions/financial/factor/factor-risk.md), [Position Risk](docs/decisions/financial/factor/position-normal-risk.md), [Allocation Weights](docs/decisions/financial/portfolio-attribution/01-allocation-weights.md), [Risk Budgeting](docs/decisions/financial/portfolio-attribution/02-risk-budget-solver.md), [Capital Apportionment](docs/decisions/financial/portfolio-attribution/03-capital-apportionment.md) | [`core/src/math/linalg/tests.rs`](finstack-quant/core/src/math/linalg/tests.rs), [`factor/tests/factor/credit_calibration.rs`](finstack-quant/factor/tests/factor/credit_calibration.rs), [`factor/src/risk/parametric.rs`](finstack-quant/factor/src/risk/parametric.rs), [`portfolio/tests/portfolio/weight_allocation.rs`](finstack-quant/portfolio/tests/portfolio/weight_allocation.rs) |
| Panel ordering, time partition, period pairs, lag matching, HAC, bootstrap, AR(1) reversion, separation | [`features/src/index.rs`](finstack-quant/features/src/index.rs); `exact_period_pairs`, `sorted_periods`, `hac_weighted_sum` in [`econ/src/series/correlogram.rs`](finstack-quant/econ/src/series/correlogram.rs); `check_bootstrap_resolution`, `bootstrap_std_error`, `paired_bootstrap_error`, `exceedance_count_with_ties`, `inclusive_p_value`, `confidence_bounds` in [`econ/src/series/metric.rs`](finstack-quant/econ/src/series/metric.rs); `ar1_fit`, `Ar1Series` in [`econ/src/series/reversion.rs`](finstack-quant/econ/src/series/reversion.rs); `cusum_from_residuals` in [`econ/src/regression/inference.rs`](finstack-quant/econ/src/regression/inference.rs); `require_score_overlap` in [`econ/src/regression/mod.rs`](finstack-quant/econ/src/regression/mod.rs) | Features (nullable observation-index windows/lags), Econ (chronological integer dates, vintages, `panel::sample`, HAC, circular block bootstrap, `joint`, `diagnostic`, `persistence`, separation in `logit`/`migration`/`hazards`) | Features: `Option<f64>` (`None`/non-finite omitted); Econ: integer dates with explicit missing/cutoff provenance; residual-only separation projection > `0.5`; MLE `n_obs` AR(1) innovation RMS with `n_obs - 2` CUSUM df | `features.*`, `econ.*` | [Features 19](docs/decisions/financial/features/19-pairwise-rolling-statistics.md), [Econ 17](docs/decisions/financial/econ/17-correlogram.md), [Econ 18](docs/decisions/financial/econ/18-logit.md), [Econ 30](docs/decisions/financial/econ/30-performance-tests.md), [Econ 31](docs/decisions/financial/econ/31-persistence.md) | [`features/tests/features/audit_regressions.rs`](finstack-quant/features/tests/features/audit_regressions.rs), [`econ/tests/diagnostic.rs`](finstack-quant/econ/tests/diagnostic.rs), [`econ/tests/hac.rs`](finstack-quant/econ/tests/hac.rs), [`econ/tests/joint.rs`](finstack-quant/econ/tests/joint.rs) |
| Online moments, Philox RNG, MC estimator stats, thin QR, Hull–White transition, realized variance | `OnlineStats`, `OnlineCovariance` in [`core/src/math/stats/online.rs`](finstack-quant/core/src/math/stats/online.rs); [`core/src/math/stats/realized.rs`](finstack-quant/core/src/math/stats/realized.rs); `IndependentEstimatorAccumulator`, `independent_estimator_stats` in [`models/src/monte_carlo/estimate.rs`](finstack-quant/models/src/monte_carlo/estimate.rs); `reduce_thin_qr_in_place` in [`models/src/monte_carlo/pricer/lsq.rs`](finstack-quant/models/src/monte_carlo/pricer/lsq.rs); `PhiloxRng::with_stream` in [`models/src/monte_carlo/rng/philox.rs`](finstack-quant/models/src/monte_carlo/rng/philox.rs); `hw_b`, `ou_transition_std_dev` in [`models/src/rates/hull_white.rs`](finstack-quant/models/src/rates/hull_white.rs); `PreparedVarianceSchedule`, `load_close_history`, `load_ohlc_history`, `evaluate_realized_variance`, `check_replication_work_cap` in [`valuations/core/src/instruments/pricing/variance_observations/schedule.rs`](finstack-quant/valuations/core/src/instruments/pricing/variance_observations/schedule.rs) | Models (MC, HW1F, LSMC, Philox, `credit_line`, `exact_hw1f`), Valuations (Asian MC, revolving credit, Merton MC, structured credit OAS, equity/FX variance swaps), Covenants (`forward`) | Finite observations; complete `f64::midpoint` antithetic/independent group units with `simulated_paths` tracked separately; exact `expm1` / `hw_b(2κ, 0, Δt)` OU scale; discrete `Q + (g + c - Q/2)^2` pending variance with `Ok(None)` below estimator min or at completion | `models.*`, `valuations.*`, `covenants.*` | [Equity Variance Swap](docs/decisions/financial/valuations-equity-and-composition/15-variance-swap.md), [FX Variance](docs/decisions/financial/valuations-fx-and-exotics/fx-variance.md) | [`core/src/math/stats/tests.rs`](finstack-quant/core/src/math/stats/tests.rs), [`models/src/monte_carlo/estimate.rs`](finstack-quant/models/src/monte_carlo/estimate.rs), [`models/src/rates/hull_white.rs`](finstack-quant/models/src/rates/hull_white.rs), [`valuations/core/src/instruments/pricing/variance_observations/schedule.rs`](finstack-quant/valuations/core/src/instruments/pricing/variance_observations/schedule.rs) |
| Special functions, Student-t, logistic tail, hazard-to-PD survival | `student_t_log_normalizer`, `student_t_log_pdf`, `student_t_unit_variance_log_normalizer`, `student_t_unit_variance_abs_moment` in [`core/src/math/special_functions/student_t.rs`](finstack-quant/core/src/math/special_functions/student_t.rs); `logistic_tails`, `logistic`, `softplus` in [`core/src/math/special_functions/logistic.rs`](finstack-quant/core/src/math/special_functions/logistic.rs); `hazard_to_pd`, `pd_to_hazard`, `compose_conditional_pds` in [`core/src/math/probability.rs`](finstack-quant/core/src/math/probability.rs) | Core (`beta_gamma`, `hazard_curve`), Econ (`distribution`, `logit`, `volatility`, `regime`, `risk::replay`), Models (`ohlson`, `recovery`, `sabr`), Cashflows (`credit_rates`), Statements Analytics (ECL/CECL) | Dimensionless probabilities in `[0, 1]` with `1 - exp(-H)` / `(pd2 - pd1)/(1 - pd1)` tiny-PD preservation, hazards `>= 0`, Student-t `nu > 2` for unit variance | `core.math.special_functions.*`, `econ.*`, `statements_analytics.*` | [CORE-NUMERICS-12](docs/decisions/financial/core-numerics/distribution-functions.md) | [`core/src/math/special_functions/tests.rs`](finstack-quant/core/src/math/special_functions/tests.rs), [`statements-analytics/src/analysis/ecl/cecl.rs`](finstack-quant/statements-analytics/src/analysis/ecl/cecl.rs) |
| Performance reports, Brinson–Fachler attribution, Carino linking, XIRR, covenants, regulatory buckets | [`analytics/src/performance/`](finstack-quant/analytics/src/performance/); `brinson_fachler_exact`, `project_rational` in [`attribution/src/return_contribution.rs`](finstack-quant/attribution/src/return_contribution.rs); `carino_link_exact` in [`portfolio/src/carino.rs`](finstack-quant/portfolio/src/carino.rs); [`portfolio/src/brinson.rs`](finstack-quant/portfolio/src/brinson.rs); [`portfolio/src/fi_attribution.rs`](finstack-quant/portfolio/src/fi_attribution.rs); [`portfolio/src/grid_attribution.rs`](finstack-quant/portfolio/src/grid_attribution.rs); `correlated_norm`, `inter_bucket_pairwise` in [`margin/src/regulatory/frtb/aggregation.rs`](finstack-quant/margin/src/regulatory/frtb/aggregation.rs) | Analytics, Attribution, Portfolio (`brinson`, `fi_attribution`, `grid_attribution`), Margin (FRTB SBA, SIMM IR currencies & credit qualifying), Statements (covenants) | Exact `DecimalWire` weights summing to `1`, contiguous non-overlapping dated periods, scaled/compensated bucket quadratics with `NaN`-preserving regulatory floor | `analytics.*`, `attribution.*`, `portfolio.*`, `margin.*` | [Brinson–Fachler](docs/decisions/financial/portfolio-attribution/05-brinson-fachler.md), [Carino Linking](docs/decisions/financial/portfolio-attribution/17-carino-linking-and-reconciliation.md) | [`attribution/tests/`](finstack-quant/attribution/tests/), [`portfolio/tests/`](finstack-quant/portfolio/tests/), [`margin/src/regulatory/frtb/aggregation.rs`](finstack-quant/margin/src/regulatory/frtb/aggregation.rs) |

### Financial and panel contracts

See the [workspace statistics qualification matrix](docs/qualification/workspace-statistics/README.md) for numerical controls, host coverage and outstanding evidence.

| Calculation and aliases | Rust owner and consumers | Inputs and admission | Public path | Decision and reference cases |
| --- | --- | --- | --- | --- |
| Panel transforms, grouping, neutralization, ranks, signal weights, MAD | [`transform_panel`](finstack-quant/features/src/panel.rs) reuses [indices](finstack-quant/features/src/index.rs), [`assign_weights`](finstack-quant/features/src/cross_sectional.rs), [`combine_columns`, `neutralize` and `risk_scaled_weights`](finstack-quant/features/src/multi.rs). Core owns projection, sums, order statistics and [exact quotient centering](finstack-quant/core/src/math/stats/exact.rs). | Nullable cells stay row-aligned. Omit unused parameters. Explicit null parameters fail. Group and rank choices belong to Features. | `features.transform_panel`, `features.transform_cross_sectional`, `features.combine_columns`, `features.neutralize`, `features.risk_scaled_weights` | [Features decisions](docs/decisions/financial/features/README.md), [audit cases](finstack-quant/features/tests/features/audit_regressions.rs) |
| Peak-relative drawdowns and episode recovery | [Analytics](finstack-quant/analytics/src/drawdown.rs) accumulates compensated log wealth. [Core](finstack-quant/core/src/math/growth.rs) refines ambiguous recoveries from the original returns. | Chronological simple decimal returns. Zero increments preserve the previous drawdown. Only a final loss may wipe out wealth. | `analytics.Performance.get_drawdown_series` | [Recovery cases](finstack-quant/analytics/src/drawdown.rs) |
| Rolling Sharpe, risk-free rate, cancellation | [`rolling_sharpe_prevalidated`](finstack-quant/analytics/src/risk_metrics/rolling.rs) supplies Performance. [Features](finstack-quant/features/src/timeseries.rs) selects its own sample. | Decimal simple returns. Analytics labels by window end, rebuilds after 1,024 slides or earlier loss of precision and preserves undefined outcomes. | `analytics.Performance.rolling_sharpe` | [Rolling risk](docs/decisions/financial/analytics/09-rolling-return-risk.md), [window controls](finstack-quant/analytics/src/risk_metrics/rolling.rs) |
| Credit beta, peer residual, DTS, annual covariance and replay | [`CreditCalibrator`](finstack-quant/factor/src/credit/calibration/calibrator.rs) uses [shared peel](finstack-quant/factor/src/credit/peel.rs) and [credit estimators](finstack-quant/factor/src/credit/calibration/statistics.rs). [`CreditFactorModel::validate`](finstack-quant/factor/src/credit/hierarchy/model.rs) replays calibrated artifacts before forecasts, snapshots and attribution. Portfolio consumes validated matching rows. | Decimal spreads on input, bp and bp² in model. Supplied rows identify their source. Fitting failures require explicit proxy authority. Structural unavailability differs from measured zero. | `models.factor.credit` | [Artifacts](docs/decisions/financial/factor/credit-artifacts.md), [residual risk](docs/decisions/financial/factor/credit-residual-volatility.md), [credit cases](finstack-quant/factor/tests/factor/credit_calibration.rs) |
| Capital apportionment, inverse volatility, risk budgets | [`allocate_weights`, `WeightAllocationResult::validate`](finstack-quant/portfolio/src/allocation/engine.rs) own sample admission, solver checks and exact quotas. | Decimal capital and budget strings. Ordered return intervals or covariance provenance for estimated weights. Validation uses original inputs. | `portfolio.allocate_weights` | [Allocation](docs/decisions/financial/portfolio-attribution/01-allocation-weights.md), [allocation cases](finstack-quant/portfolio/tests/portfolio/weight_allocation.rs) |
| Time-weighted linking and terminal wealth | [`twrr_linked`, `twrr_modified_dietz`](finstack-quant/portfolio/src/performance.rs) use [`compound_total_with_status` and `CompoundedReturn::annualized_display`](finstack-quant/core/src/math/growth.rs). | Decimal returns. Only a true total loss terminates a linked path. Annualization uses accumulated log growth and Portfolio's calendar rules. | `portfolio.twrr_linked` | [Portfolio decisions](docs/decisions/financial/portfolio-attribution/), [performance cases](finstack-quant/portfolio/src/performance.rs) |
| Variance fixing, publication, projection and settlement | [`VariancePublication`](finstack-quant/valuations/core/src/instruments/pricing/variance_observations/publication.rs), [`PreparedVarianceSchedule`](finstack-quant/valuations/core/src/instruments/pricing/variance_observations/schedule.rs) and [`project_pending_close_to_close`, `blend_realized_and_pending_variance`](finstack-quant/valuations/core/src/instruments/pricing/variance_observations/projection.rs) serve Equity and FX. | Published history only. Each family owns quote conventions and replication. Pending log-return squares enter annualized variance before cash settlement. | `valuations` instrument pricing | [Equity](docs/decisions/financial/valuations-equity-and-composition/15-variance-swap.md), [FX](docs/decisions/financial/valuations-fx-and-exotics/fx-variance.md), [valuation cases](finstack-quant/valuations/equity/tests/variance_swap/valuation.rs) |

Existing cross-crate reuse anchors:
- Umbrella [`finstack-quant/src/lib.rs`](finstack-quant/src/lib.rs) mounts `finstack-quant-factor` at `finstack_quant::models::factor`.
- Core correlation validation, nearest-correlation projection, pivoted Cholesky factorization, Bernoulli coupling, and bounds appear under `models.correlation` in Python and WASM.
- Portfolio money-weighted return delegates to Core XIRR; verified statement covenant forecasts use `finstack-quant-covenants`.
- End-to-end research checks: [`finstack-quant/examples/finance_research.rs`](finstack-quant/examples/finance_research.rs), [`finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb`](finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb), and [`finstack-quant-wasm/examples/finance-research.ts`](finstack-quant-wasm/examples/finance-research.ts).
