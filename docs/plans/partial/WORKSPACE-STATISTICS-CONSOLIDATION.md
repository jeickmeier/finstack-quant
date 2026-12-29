# Workspace statistics and econometrics consolidation plan

**Historical plan.** See the [delivered cuts](../complete/WORKSPACE-STATISTICS-DELIVERED-CUTS.md)
and [qualification review](../complete/WORKSPACE-STATISTICS-QUALIFICATION.md).

**Proposed · 2026-12-15 · Reviewed on `master` at `5b77a55109` · Implementation has not started.**

Give every repeated calculation one Rust owner. Extend the strongest implementation that meets the required contract, move it down the dependency graph when several domains need it, and remove the other implementations and obsolete entry points. Fix the numerical failures identified in the review. Preserve distinctions that determine which observations enter an estimate, which quantity is estimated and how a user may interpret it.

[Ownership](#ownership-and-discovery) · [Execution](#execution-rules) · [Evidence and low-risk work](#evidence-and-low-risk-work) · [Statistics](#shared-statistics) · [Tails](#quantiles-and-tail-risk) · [Returns](#returns-and-performance) · [Regression](#linear-algebra-regression-and-pca) · [Covariance](#covariance-and-risk) · [Econ](#econometric-methods) · [Simulation and finance](#probability-simulation-and-financial-methods) · [API changes](#public-api-consolidation) · [Verification](#verification-and-closure)

**Recommended decision.** Keep the crate boundaries. Start with the calculations that silently change observations, rankings, risk or monetary amounts. Move a calculation into Core only where multiple owners need the same mathematical operation. Keep each domain responsible for selecting its sample and publishing an estimate. The proposed user-facing convenience API removals are listed in 38 and 47. Other slices call out changes to results, inputs and serialized evidence.

| Review question | Action before implementation is accepted |
| --- | --- |
| Could the same code be extended? | Reuse the Core moment, quantile, projection and matrix implementations first. Move the proven arithmetic from Analytics, Features or Models when Core lacks it. A new shared operation must replace a real second implementation. |
| Which splits are essential? | Test the differing observations, denominator, order statistic, units, rank rule or inference policy on the same small input. Examples include feature versus calendar lags, tie ranks, risk tails, regression versus projection, and PSD reporting versus active-set optimization. |
| Which changes affect past outputs? | Track the original and corrected examples beside each slice. Review masks (05), precision loss (06–13, 18–28), monetary ES (16), credit panels and risk (30–32), state order (38), tiny PDs (40), simulation (41–43) and variance forecasts (44) as explicit behavior changes where applicable. |
| What is outside this plan? | New estimators, new product coverage, a new crate, and unrelated remediation. This plan does not authorize implementation or approve a change to an unsettled financial convention. |

## Ownership and discovery

Keep the existing crates. The reviewed [workspace](../../../Cargo.toml) has 33 packages, including bindings, macros and support packages. Keep Analytics, Econ and Features as peers depending on Core. Remove the Factor → Analytics dependency in 09. Keep model-specific code in Models, instrument-family sharing in Valuations Core, and Brinson effect arithmetic in Attribution. Portfolio already consumes Attribution. No new crate, dependency cycle, statistics framework, interchangeable estimator registry or persistent cache.

Paths such as `analytics/risk_metrics/tail_risk.rs` below mean `finstack-quant/analytics/src/risk_metrics/tail_risk.rs`. For nested crates, `valuations/equity` means [the equity crate](../../../finstack-quant/valuations/equity/). Tests, benches and examples start at the relevant crate root. `Py` and `Wasm` mean [finstack-quant-py](../../../finstack-quant-py/) and [finstack-quant-wasm](../../../finstack-quant-wasm/). Numbers identify work in this plan only.

| Capability | Canonical implementation to extend or extract | Consumers and decisions that stay local | Work |
| --- | --- | --- | --- |
| Reductions, moments, centering and normalization | [Core statistics](../../../finstack-quant/core/src/math/stats/mod.rs), [summation](../../../finstack-quant/core/src/math/summation.rs) and [scaled norms](../../../finstack-quant/core/src/math/solver_multi.rs) | All numeric consumers. Each caller selects observations, weights, divisor and published units | 06–12 |
| Ranks, quantiles, robust scale and empirical tails | [Core quantile implementation](../../../finstack-quant/core/src/math/stats/quantile.rs) plus tie groups and absolute deviations | Features, Econ, Analytics, Statements, Factor, Models and Valuations select the rank definition, confidence interpretation, tail and sign | 12–17 |
| Relative changes, compounded growth and annualization arithmetic | [Core market differences](../../../finstack-quant/core/src/market_data/diff.rs), [log ratios](../../../finstack-quant/core/src/math/log_ratio.rs) and [Analytics returns](../../../finstack-quant/analytics/src/returns.rs) → Core math | Analytics owns investment histories. Portfolio owns cash-flow classification and reporting dates. Econ owns release, exit and maturity decisions | 18–21 |
| Factorization, projection, slope and PCA | [Core least squares](../../../finstack-quant/core/src/math/stats/ols.rs) over Core linear algebra, using [Analytics](../../../finstack-quant/analytics/src/regression/svd.rs) and [Models](../../../finstack-quant/models/src/rates/dtsm/var.rs) as donors | Econ owns inference, Analytics financial interpretation and equality constraints, Features alignment, Models tenor and exercise policies, Calibration parameter diagnostics | 09, 22–28 |
| Covariance estimation, validation, factorization and products | [Core linear algebra](../../../finstack-quant/core/src/math/linalg/mod.rs) and scaled paired statistics | Factor owns calibration and decomposition, Portfolio optimization, Margin regulatory aggregation, Econ dynamic models | 29–32, 46 |
| Panel ordering, lag matching and validation | Features [panel index](../../../finstack-quant/features/src/index.rs) for ordered keys. Econ [date pairs](../../../finstack-quant/econ/src/series/correlogram.rs) for chronological integers | Features retains nullable row alignment. Econ retains actual dates, revisions, information cutoffs and reasons for missing values | 02, 04, 33–34, 47 |
| Econometric fits, inference and resampling | Existing Econ modules, with shared private helpers at their nearest common parent | Retain estimator-specific assumptions, target samples, model identification and uncertainty | 26, 33–38 |
| Probability, random streams, simulation and realized variation | Core distributions and online statistics, [Models estimation](../../../finstack-quant/models/src/monte_carlo/estimate.rs), [Valuations Core observations](../../../finstack-quant/valuations/core/src/instruments/pricing/variance_observations.rs) | Cashflows owns frequency conventions, Covenants breach policy, Statements Analytics loss regimes and Models the stochastic process | 39–44 |
| Reporting and attribution | Analytics for performance reports, Attribution for group effects, Portfolio for linking, Margin for bucket policies | Preserve money, dates, membership, loss orientation, eligibility and reconciliation | 03, 20–21, 45–46 |
| Host input, schema and discovery | Rust domain owners and shared host converters | Python and WASM convert data and expose one public path per operation | 01, 05, 38, 47–48 |

**Discovery deliverable.** In 01 start a permanent calculation index in [ARCHITECTURE.md](../../../ARCHITECTURE.md). For each row, list searchable terms including alternate names, the canonical Rust symbol and source, existing consumers, units and missing-data contract, host paths where available, decision and independent test. Link to that index from the affected crate READMEs. Update it as each implementation changes. Include Econ in the Core dependency diagram and update the Factor edge only after 09. Keep the index navigational. The implementations, schemas and [parity ledger](../../../finstack-quant-py/parity_contract.toml) remain authoritative.

Record existing reuse so the next search finds it. The [umbrella](../../../finstack-quant/src/lib.rs) mounts the Factor crate at `models::factor`. Core's correlation validation, nearest-correlation projection, pivoted factorization, Bernoulli coupling and bounds appear under `models.correlation` in both hosts. Portfolio money-weighted return already delegates to Core XIRR. Verified statement covenant forecasts already use Covenants. Use the existing [Rust](../../../finstack-quant/examples/finance_research.rs), [Python](../../../finstack-quant-py/examples/notebooks/08_econometrics/selection_and_rotation.ipynb) and [TypeScript](../../../finstack-quant-wasm/examples/finance-research.ts) research examples as an end-to-end check. Features computes the time-partitioned signal. Econ evaluates it against release dates and subsequent outcomes. Leave Arrow interchange, macro crates, umbrella re-exports, test support and unrelated pricing families free of new statistical implementations.

## Execution rules

1. **Recheck before changing.** Re-run `cargo metadata --no-deps --format-version 1 --offline --locked` and record the revision and relevant working-tree changes. Search declarations, private helpers, callers, re-exports, tests, benchmarks, examples, host bindings, generated contracts and decision records. Search formulas too, including `sum()/n`, `variance.sqrt()`, `ln(a)-ln(b)`, naive products, `XᵀX` and raw squared residuals. Record each occurrence as already shared, move, extend, replace, retire or deliberately separate. Inventory coverage is broader than the set of paths executed during review.
2. **Respect evidence status.** Follow [INVARIANTS.md](../../../INVARIANTS.md), [accepted financial decisions](../../decisions/financial/) and [open follow-ups](../../decisions/financial/FOLLOW_UPS.md). Some records describe both accepted and historical behavior. Use the accepted section. The [Econ records](../../decisions/financial/econ/README.md) include drafts. Protect documented behavior and independent references where policy is still open. Identify a proposed method change explicitly before qualifying it.
3. **Coordinate existing work.** Check current source and status against [Econ remediation](../todo/ECON-CREDIT-AND-FORECAST-REMAINDER.md), [investment research](../complete/ECON-INVESTMENT-RESEARCH-REMEDIATION.md) items 05, 07–10, 12, 17, 24–28 and 30–31, [Calibration closeout](../complete/CALIBRATION-AUDIT-REMAINDER.md), [Models](../complete/MODELS-REMEDIATION-REMAINDER.md), [Statements](../complete/STATEMENTS-RECONCILIATION-REMAINDER.md), [Statements Analytics](../todo/STATEMENTS-ANALYTICS-REMAINDER.md) and [Valuations bindings](../complete/VALUATIONS-BINDINGS-REMAINDER.md). Reuse completed changes, fixtures and open work items. A referenced fix belongs to its original owner once. This plan covers the common implementation and additional consumers. Do not edit those plans or duplicate their checklists.
4. **Change one observable contract at a time.** First reproduce the old behavior, record an independent expected answer and a neighboring valid case, then land the test and correction together. Separate a mechanical move from an estimator change in review. Delete the old path when the last caller switches. Use `mv` for whole-file moves. Keep a working end-to-end product after each slice. No aliases, dual execution in production, obsolete payload readers or generated-file hand edits.
5. **Control numerical failure.** Distinguish invalid input, a missing observation, an unavailable estimate, a valid zero and a failed calculation. Do not silently change the sample, impute zero, clamp an invalid result, change the estimator or widen tolerances. Preserve existing explicit sentinel contracts where selected. Require representability only for requested outputs and quantities essential to their calculation. Use compensated scaled arithmetic, then the existing bounded exact machinery where cancellation needs certification. Bound dimensions, work, allocations and iterations before allocating, including on wasm32.
6. **Keep sharing narrow.** Prefer an existing function, then extend an existing type, then extract one proven operation. Keep implementation details private. Any public signature, serialized result, binding or schema change automatically requires W, even if the original estimate shows R or H. Make only the minimum cross-crate Rust API public. Avoid domain switches in Core. Define numerical quantities, inputs and failures there. Keep model and reporting policy in callers. Do not add a host function for an internal numerical building block without an independent user-facing operation.

### How to read and sequence the slices

The numbered order works serially. **After** lists hard dependencies. Work with disjoint owners can run concurrently. Serialize edits in the same source files, parity ledger and registries. Each slice includes the files named, direct callers, owner tests, affected fixtures and the checks under [verification](#verification-and-closure). Split a large conversion by caller after the owner works with its first real consumer. Keep a breaking API change atomic across languages.

- **T2** means internal consolidation, **T3** changes a public entry point, **T4** touches numerical results, data eligibility, serialization or financial invariants. The audit found no standalone deletion safe to do before its caller moves. Retirements are part of their owning slices.
- **XS / S / M / L** estimate absolute net handwritten production-line changes under 25, 25–75, 76–175 and over 175. They are sizing estimates. Report actual deletions and additions separately. Split L by the identified substeps where needed.
- **R** means scoped Rust checks. **H** adds affected host behavior tests on fresh builds. **W** adds the entire wire, documentation and parity contract. **B** adds before/after measurements. All higher checks include R, and W includes H. Each slice inherits the rollback rule in 48.

| Delivery priority | First independently useful outcomes |
| --- | --- |
| Evidence and silent wrong answers | Begin 01. Prioritize 05 for hidden observations, 06 → 07 for scale loss, 06 → 08 → 29 → 31 for risk cancellation, 14 → 16 for monetary tails, 08 → 22 → 25 for false signals and 06 → 40 for small credit losses. Include all listed prerequisites. |
| Common engines | Complete moments, ordering, growth, rank-aware projection, covariance and distribution primitives with real callers. Remove redundant work within Analytics and Econ. |
| Domain adoption | Migrate the remaining model, attribution, simulation, credit and valuation consumers. Keep policy-sensitive corrections independently reviewable. |
| Public cuts and closure | Land 38 and 47 when their numerical prerequisites pass. Recheck all consumers and finish 48. |

## Evidence and low-risk work

### 01 · Establish the baseline and calculation index

**After** none · T2 · XS · H+B

Capture the index above and reproduce the smallest failing examples against the baseline. Add passing characterization tests to existing owner test trees. Land each new expected answer with its correction. Use [Features regressions](../../../finstack-quant/features/tests/features/audit_regressions.rs), [Core statistics tests](../../../finstack-quant/core/src/math/stats/tests.rs), [Econ references](../../../finstack-quant/econ/tests/golden/), Analytics and Factor unit tests and the host fixtures listed below. Store inputs, units, order, seeds, expected answers, source of truth and tolerances. Use exact arithmetic, high-precision calculations or independently specified external references. A second call into the same Rust implementation is a parity check only.

**Accept when** each later correction has a reproducible case or an explicit source-only hypothesis to check before changing behavior. Record baseline time, peak memory, sample size, sort and factorization counts for representative workloads. The review included checks using existing Python and WASM builds. The numeric examples below mix observations, manually derived targets and existing test expectations. Re-establish results on a single revision before claiming a regression or improvement.

### 02 · Prepare each Features panel once

**After** 01 · T2 · S · R+B

In `features/index.rs`, `panel.rs`, `timeseries/ops.rs`, `cross_sectional.rs` and `multi.rs` replace the two trailing-window visitors with one iterator. Use contiguous entity runs. Compute the entity/order/input-index permutation and relevant time partitions once per pipeline invocation. Reuse `ResolvedCrossSectionalOp::apply_partitions` and the prepared time-series operation. Recompute finite membership for each source column. Remove repeated grouping in rank weighting and neutralization. Preserve output order, exact labels and input-index tie breaks.

**Accept when** a branched pipeline that reads raw, preceding and named columns produces the same results as independent transforms, including missing values. One panel ordering is built per required key set. Windows still span original rows. Benchmark the existing `features_hot_paths` pipeline.

### 03 · Remove repeated work inside Analytics

**After** 01 · T2 · M · R+B

Unify the scans in `analytics/drawdown.rs` for dated and endpoint views. Carry the actual opening baseline, valley, recovery and open episodes. Stream maximum duration directly. In `performance/scalar.rs`, `aggregation.rs` and `benchmark/regression.rs` reuse within a single `summary` call the active histories, benchmark differences, CAGR, downside and drawdown statistics. Reuse the sorted tail sample in 15. Do not cache across different ranges, tickers, cash choices or user calls.

**Accept when** all 22 summary metrics agree with scalar calls under their own minimum-history rules, including open episodes, exact recoveries and active-range boundaries. Duration needs no full episode sort. Keep wealth drawdowns separate from positive-level Features drawdowns and Portfolio's independently dated monetary and percentage extrema.

### 04 · Share forecast validation and vintage lookup

**After** 01 · T2 · S · H

Extend `econ/evaluation/forecast.rs` and `forecast/replay.rs` beside `validate_point` and `eligible_slot`. Extract the common nonblank labels, schedule ID, seven-field uniqueness key and origin ordering. Reuse latest-available lookup from `forecast/nowcast/bridge.rs` in `forecast/nowcast/factor.rs` with explicit cutoff and revision boundary. Keep replay's 40-quarter bound, target-wide units and pre-first-decision archive restrictions. Evaluation retains issuer-target units, calendar checks, matched depth and inference eligibility.

**Accept when** duplicate IDs and composite keys fail in both workflows. Later corrections cannot enter earlier decisions. Forecast comparisons keep common samples, and nowcast uncertainty still requires comparable month and lag coverage.

### 05 · Protect input samples at the host boundary

**After** 01 · T4 · M · H

Move mask detection from `Py/src/bindings/econ/input.rs` into shared `dataframe_utils.rs` before NumPy buffer access, casts and nested row conversion. Reuse it for vectors, matrices, exposures and serialized inputs. Reject active masks in dense statistics and estimators. Map explicitly nullable Features observations to missing in place, including nested exposures. Keep Econ's rejection of masks buried inside specifications. Respect all-false masks, single-use iterators and existing table adapters. Use `integer`, `real` and `optional_real` from `Py/src/bindings/dataframe_utils.rs` in `Py/src/bindings/analytics/{performance,regression}.rs` for counts, rates, periods per year and thresholds. Reject boolean factor counts and boolean entries in constrained regression exposures, returns and weights before numeric conversion. Retain genuine boolean switches.

**Accept when** changing only the masked fourth observation of `[.01,.02,.04,x]` from `.05` to `.99` cannot change any computed result. Previously Core's mean moved from .030 to .265. Dense calls must reject both, nullable Features must rank only the first three and leave row four missing. Test float and integer arrays, noncontiguous views, nested masks and unmasked controls. Python and WASM reject booleans as financial parameters. Reuse `test_econ_masks.py` and add cross-domain tests. No host-side statistical calculations.

## Shared statistics

Use [Core sample statistics](../../decisions/financial/core-numerics/sample-statistics.md), the [Features decisions](../../decisions/financial/features/README.md) and the [Analytics decisions](../../decisions/financial/analytics/README.md) as the first reference for conventions. Extend the existing files before creating new modules.

### 06 · Scaled sums, dot products and norms

**After** 01 · T4 · M · H+B

In `core/math/summation.rs`, `math/stats/{moments,exact,numerics}.rs` and `math/solver_multi.rs` share compensated sums, product accumulation and a scaled sum of squares across slices, columns and iterators. Retain exponents until the requested quantity is formed. Use the existing exact dyadic/rational machinery when scaling or cancellation can erase a surviving term. Draw on `analytics/regression/svd.rs` for rebasing after cancellation. Give norm, root mean square and mean square separate finalization so intermediate overflow cannot invalidate a finite requested output.

Replace `features/timeseries/ops.rs` rolling `sum()`, the two solver norm loops and equivalent Analytics norms. Preserve solver termination and error semantics. Do not implement sum as rounded mean times count.

**Accept when** `[1e16,1,-1e16]` sums to 1 under permutation, `[MAX,MAX,-MAX]` sums to MAX, and a true overflow fails. Test tiny terms surviving cancellation, exact zeros, mixed exponent products and a representable norm with unrepresentable squared norm. Retain deterministic reduction order where required.

### 07 · Forecast, fit and calibration errors

**After** 06 · T4 · M · H+B

Reuse the scaling in `econ/evaluation/scoring.rs` for stable signed bias, MAE and RMSE. Consume the common reductions from `statements-analytics/analysis/backtesting.rs`, `econ/forecast/combination.rs`, `switching/dynamic.rs`, `calibration/report.rs` and `solver/global/optimize.rs`. Compute each calibration residual summary once. Rank feasible starts with scaled norms and reprice the final bounded parameters. Keep error direction, forecast eligibility, matched coverage and near-zero MAPE/sMAPE exclusions local. Follow [calibration reporting](../../decisions/financial/calibration-framework/14-fit-reports.md) for per-quote tolerances. Exclude synthetic penalties from financial fit metrics and avoid pooling raw errors in incompatible units.

**Accept when** a single error of magnitude `1e−240`, `1e−200`, `1e200` or `1e240` has that MAE and RMSE. Both zero and perfect forecasts remain valid. Starts with norms `1e−240` and `2e−240` remain ordered. Check equal norms, all-zero actuals, signed bias, omitted intervals, impossible final repricing and counts against `econ/evaluation/forecast.rs` and `calibration/tests/report.rs`.

### 08 · One fitted center and scale

**After** 06 · T4 · M · H+B

Extend `ScaledSliceMoments` in `core/math/stats/moments.rs` and reuse `ColumnScaling` concepts in `stats/ols.rs`. Store origin, displacement and power-of-two scale separately. Support centered differences, sample and population spread, normalized values, inverse transformation and a checked standardized difference against a supplied reference without first rounding the physical mean. Preserve the weighted path where weights are supplied. Avoid forcing raw variance when only SD or a ratio is needed.

Reuse in `econ/fit/standardize.rs`, `series/sharpe.rs`, `diagnostic.rs`, `switching/regime.rs`, `series/pca.rs` and `models/monte_carlo/pricer/polynomial.rs`. Use the same fitted transform on training and unseen rows. Preserve training-only estimation, likelihood Jacobians, inactive basis handling and extrapolation checks. Carry any required new fitted state through validated wire restoration in the owning slice.

**Accept when** `[1e16,1e16+2]` produces centered values `[-1,1]`, population scores `[-1,1]` and sample variance 2. Test opposite extremes, subnormals, constants, singleton rules and translation invariance. Reapplying a transform to training rows must reproduce their original coordinates. Changing a holdout cannot affect training moments.

### 09 · Batch slope, centered prediction and deletion of Factor → Analytics

**After** 08 · T4 · M · H+B

Extend Core's `paired_scaled_moments` with intercept-model slope in scaled coordinates, restoring the response/predictor exponent difference only at the end. Use `exact_pair` for unresolved cancellation. Reuse the checks from `analytics/benchmark/regression.rs`. Allow two pairs. A constant predictor makes the slope unavailable. A constant response with varying predictor gives zero. Provide centered prediction without requiring a physical intercept when only a fitted value is requested.

Replace `features/multi.rs::pairwise_value`, `timeseries/advanced.rs::rolling_slope`, `econ/series/reversion.rs::slope`, `statements/forecast/timeseries.rs` trends, `statements-analytics/analysis/comps/stats.rs` peer regressions and the common part of Analytics beta. Preserve row positions across gaps, calendar slots, AR unit-root checks and Analytics uncertainty. Keep streaming `OnlineCovariance` for data that cannot be replayed.

In `factor/credit/calibration/peel_fit.rs` call the new slope directly. Remove the sole Analytics dependency from `finstack-quant/factor/Cargo.toml`, update dependency documentation and check lockfile changes. Follow the [credit peel decision](../../decisions/financial/factor/credit-beta-peel.md). Require three aligned observations for an estimated loading, distinguish fitted, elected and authorized proxy loadings, and scale identifiability checks. Keep leave-one-out estimation, inclusive application, subtraction of βx only and potentially negative application R².

**Accept when** `x=[−1e−100,0,1e−100]` and `y=[1e220,−2e220,1e220]` give exactly zero slope. With the last y changed to `1.0000000000000002e220` retain the finite slope near `1.25411412752828e304`. For `x=y=[0,1e200,2e200]` recover a slope of 1 and finite in-range prediction. Protect the Analytics cancellation case `x=[0,1,−1], y=[1e308,0,1]` with slope −0.5 even when R² underflows. Metadata must show Factor's sole production workspace dependency is Core.

### 10 · Standardized features and unavailable estimates

**After** 08, 09 · T4 · M · H

In `features/cross_sectional.rs`, `timeseries/{ops,advanced}.rs` and `multi.rs` replace hand centering, the standalone mean clamp, unsafe ranges, sigma cutoffs and zero substitutions. Follow the accepted [pairwise](../../decisions/financial/features/19-pairwise-rolling-statistics.md), [shape](../../decisions/financial/features/08-rolling-shape-moments.md) and [Sharpe](../../decisions/financial/features/10-rolling-period-sharpe.md) decisions. Replace unconditional correlation clamping with Core's checked rounding policy. Compute sigma clipping with population spread in scaled coordinates. A cutoff beyond the range leaves that side unchanged, and a zero multiple clips to the mean. Use Core spread directly in `statements/evaluator/formula_aggregates.rs`, `statements-analytics/analysis/comps/stats.rs` and `valuations/instruments/composite/spec_support.rs`. Remove absolute scale floors that discard valid small dispersion. Reuse Core adjusted skew and excess kurtosis. Share exact standardized moment sums with `analytics/risk_metrics/tail_risk.rs` while keeping the selected bias corrections and Cornish–Fisher validity checks.

| Input or window | Required outcome |
| --- | --- |
| Fewer than required eligible rows | Missing. Require at least 2 for SD, slope, paired statistics and Sharpe, 3 for adjusted skew, 4 for adjusted excess kurtosis, in addition to the requested minimum |
| Constant eligible cross-section or constant rolling z-score sample | Zero for eligible scores. Rolling z-score uses sample SD, cross-sectional uses population SD. A missing current observation has no score |
| Constant side of a pair | Covariance zero, correlation missing. Beta missing for constant predictor, zero for constant response with varying predictor |
| Constant return window | Skew, excess kurtosis and rolling Sharpe missing. A varying sample with mean equal to cash has zero Sharpe |
| Missing current value in a qualifying aggregate | Emit if permitted by the operation, including paired aggregates. Keep complete-pair selection and original window positions |
| `[0,1e−18,2e−18]` | Peer z-score at the last value remains defined. Test the caller's specified divisor |

**Accept when** numeric overflow is distinguishable from unavailable data, constant partitions remain distinguishable from varying zero-MAD samples, and all rows remain aligned. For `x=[1,2,4,5]` and `y=[2,4,8,missing]` the final four-row window at minimum three pairs gives sample covariance 14/3, correlation 1 and beta 2. For `[1,2,3,4]` require adjusted skew 0 and excess kurtosis −6/5. Check extrema near ±MAX, tiny ranges and `[1e200,−1e200]` with sample SD `√2 × 1e200`.

### 11 · Exponential weighting

**After** 08 · T4 · S · H

Extract the centered `hypot` update from `features/timeseries/ops.rs::EwmaState` into Core with effective prior and observation weights. Use it in `statements/evaluator/formula_ewm.rs`. Preserve Statements' calendar aging, carry and optional squared-weight correction. Features skips missing observations, uses span-based updated state and biased volatility. First score and volatility are missing. After maturity a genuinely constant score is zero. Use the safe standardized difference in 08. Replace repeated powers in `features/timeseries/advanced.rs` with checked finite counts and stable geometric normalization including the limits 1 and 1/n.

**Accept when** span 19 on `[MAX,−MAX]` gives second score −3 and no first score. Span 3 on `[10,missing,20]` yields means `[10,missing,15]` while Statements with corresponding gap aging yields `[10,10,16⅔]`. Update `ewma_distinguishes_initialization_from_zero_volatility` in `features/tests/features/audit_regressions.rs` and the matching Rust and host fixtures to expect a missing initial score under [the accepted EWMA rule](../../decisions/financial/features/13-ewma-mean-volatility-and-scores.md). Keep the mature span-one zero. Verify current-row weights `[1,missing,2/3,2/3]` at half-life 1 and window 3 on `[10,missing,20,30]`. Test `±1e200` and `±1e−200` for Statements biased volatility, half-life 1 with gaps and extreme half-lives. Preserve Factor's zero-mean normalized second moment and Econ's initialized covariance process as distinct estimators.

### 12 · Robust transforms and signal weights

**After** 08 · T4 · M · H

Start with Core's existing quantiles. Use a shared scaled median and absolute-deviation calculation for `features/cross_sectional.rs` and `timeseries/advanced.rs`. Preserve the original-unit median for Hampel replacement. Compare the absolute deviation strictly against `threshold × 1.482602218505602 × MAD` in scaled coordinates using the original window. Equality keeps the observation. Use `0.6744897501960817` for the cross-sectional robust score. Share quantile-bound evaluation for rolling and cross-sectional winsorization. Reuse absolute deviations and Huber weight arithmetic in `econ/regression/robust.rs` and `curve_fit/solve/{scale,irls}.rs` only where equivalent. Econ takes Type-7 median absolute residual about zero on every iteration. Curve Fit uses a weighted lower median about the weighted median and frozen cohort thresholds. Keep the penalized, constrained, spline and QP solvers separate.

Build `risk_scaled_weights` in `features/multi.rs` and long-short/capped weights from stable centered deviations and a checked gross sum. Reject finite negative volatility even on a missing signal. Zero or missing volatility excludes that row. Scale inverse-risk ratios jointly before demeaning. On capped allocations preserve centered signs, assign half the gross per side and redistribute excess proportionally within that side. Recheck net, gross, signs and cap feasibility.

**Accept when** `[0,0,1]` gives missing robust scores, an all-equal sample gives zeros and Hampel replaces a strict zero-MAD spike. Unit-weight `[1,2,3,4]` gives lower median 2 versus Type-7 2.5. Reapplication of 25th/75th percentile winsorization on `[0,4,8]` gives `[2,4,6]` then `[3,4,5]`, while fixed clipping is idempotent. Two MAX signals with volatility `[.5,.25]` give `[−.5,.5]`. Cap .30 on `[−10,−1,1,10]` gives `[−.30,−.20,.20,.30]`. Cap .20 fails.

### 13 · Ties, ranks and integer bucket boundaries

**After** 01 · T4 · M · H+B

Extract sorted finite index groups and tied intervals `[a,b)` to Core statistics. Follow [the rank decision](../../decisions/financial/features/15-cross-sectional-ranks-and-normal-scores.md) for default ten buckets, a portable count bound and exactly representable output labels. Normalize signed zero, retain source indices and use checked wide integer products before conversion to labels. A single rolling query can count strictly lower and equal values without sorting. Use `features/cross_sectional.rs`, `timeseries/advanced.rs`, `econ/signals/study.rs` and `evaluation/events.rs`. Apply the same counting rule to `statements-analytics/analysis/comps/stats.rs` and `statements/evaluator/formula_aggregates.rs` where possible without converting Money or Decimal to floats.

| Consumer | Projection for n eligible observations and q buckets |
| --- | --- |
| Features closed rank, rolling rank and bucket | `a/(n−1)` and `min(q−1, floor(aq/(n−1)))`. Singleton rank and bucket zero |
| Features open percentile and normal score | `(a+b+1)/(2(n+1))` then Core inverse normal for scores |
| Econ portfolio assignment and rank correlation | `floor((a+b)q/(2n))` for assignments before outcomes. Recompute midranks `(a+b−1)/2` on matched pairs for rank correlation |
| Event AUC and peer ranks | AUC retains doubled integer concordance credits. Peer percentile counts `≤ query` over n. Statements' ascending/descending ranks remain one-based |

**Accept when** zero-based position 15 of 23 distinct values with 22 buckets yields 15, previously 14. For `[1,2,2,3]` and two buckets preserve Features counts `[3,1]` and Econ `[1,3]`. Replay the review's 461 cases over sorted vectors of length 2–8 from `{0,1,2}` and q from 2 through min(n,4). The two mappings differ in 312 cases. Keep event-capacity identity tie breaks and survival risk sets separate.

## Quantiles and tail risk

### 14 · Consolidate Core order statistics

**After** 01 · T4 · S · H+B

Recheck the robust transforms from 12 when switching the underlying implementation. In `core/math/stats/quantile.rs` share exact binary probability splitting, R-7 endpoint interpolation and fractional mass reduction. Keep unsorted selection, sorted lookup and upper versus lower traversal efficient. Validate a sorted sample once for multiple requested probabilities. Reuse in Statements Monte Carlo, Statements Analytics valuation paths and peer statistics. Retain the checked exact path for ties, tiny fractions and cancellation. Reuse selection primitives for order-statistic callers. Do not substitute sample quantiles for quantile regression.

**Accept when** sorted, unsorted, median, multiple-probability and reflected upper/lower results match independent rationals at endpoints, ties, next floats around count boundaries, mixed signs, subnormals and overflow-prone samples. Test empty inputs and admission separately. Never require VaR to be representable to return a requested ES alone.

### 15 · Delete Analytics' second quantile engine

**After** 03, 14 · T4 · L · H+B

Move any demonstrably useful prefix selection in `analytics/risk_metrics/tail_risk.rs` under Core's selection path. Delete Analytics' private `split_mass_dyadic`, duplicated compensated interpolation and certified tail-mean code. Reuse one sorted active sample for VaR, ES and tail ratio in `analytics/performance/scalar.rs`. Keep single-output calls cheap. Reuse the same numeric pair in `econ/risk/replay.rs`. Preserve Analytics history admission, CDaR rules, empty-history sentinels and signed return units. Econ accepts its own P&L samples and owns backtests.

**Accept when** direct, joint and report estimates agree for the same eligible observations. ES alone must survive when VaR underflows. Test gain-only histories, confidence neighbors, terminal losses, extreme cancellation and single-ticker sort counts. Follow [Analytics historical risk](../../decisions/financial/analytics/0033-value-at-risk-method-selection.md).

### 16 · Correct historical book VaR and expected shortfall

**After** 14 · T4 · M · W

In `valuations/metrics/risk/var_calculator/engine.rs` retire `tail_quantile_mean`, zero clipping, the fabricated zero distribution and the universal 20-scenario warning. Follow [historical risk, items 8–9](../../decisions/financial/valuations-framework/historical-risk.md). Validate confidence in (0.5,1), history, scenario identity and reporting currency before shortcuts. For signed sorted book P&Ls use R-7 at `p=1−c` and the mean of exactly the lowest p empirical mass. Check ES ≤ VaR. Report scenario count and mass. Nonempty holdings require admitted history. Unavailable tails on an empty distribution differ from zeros produced by an empty book over validated scenarios. Update result types, restoration, consumers and host docs together.

**Accept when** the eight-scenario test in `valuations/metrics/risk/var_calculator/tests.rs` keeps VaR −182.50 and changes ES from −191.25 to −200. Replace contradictory assertions in `valuations/tests/metrics/var_quantile.rs`. Replay the [two-shock bond](../../../finstack-quant-py/finstack_quant/valuations/_var.pyi) at 95% in both hosts. P&Ls near `[−4310.40,2163.16]` give ES −4310.40, previously −4148.57. Gains `[2163.16,4331.65]` retain positive signed ES. Also check singletons and rejected missing histories.

### 17 · Preserve distinct tail estimators and attribution

**After** 13, 14 · T4 · M · W

Reuse tie groups and arithmetic in `factor/risk/kernel.rs` and `risk/position/engine.rs`. Pin the current decimal confidence conversion with adjacent-float fixtures. The accepted record requires unsnapped mass and leaves the numeric representation open. Require explicit inputs, at least two scenario-equivalents of tail mass for a nonempty book, empirical boundary VaR at `ceil((1−c)N)` and equal sharing of the remaining mass across exact boundary ties. Reuse the portfolio weights for each position and stress allocation. Retain raw signed tails separately from clipped loss reports. Verify ES-proportional VaR closure and missing shares at zero. See [Factor historical risk](../../decisions/financial/factor/position-historical-risk.md).

In `models/correlation/portfolio_loss.rs` retain exact represented binary confidence and upper positive-loss nearest rank `ceil(Nc)`. Reuse the exact split where semantics agree. Preserve tranche payoffs, structured-credit upper tails and Merton's selected physical-loss mass. Avoid a common public VaR switch.

**Accept when** Models losses `[0,0,10,20]` at .75 give VaR 10 and ES 20. Include `0.9 × 10` and neighboring representable levels. Factor's worst `[−100,−50,−10]` at mass 2.5 give raw VaR −10 and ES −62. For `[−.03,−.02]` followed by 38 gains of .05 at .95, preserve Analytics VaR .0465 versus Factor −.02 under their respective conventions. Verify tied position reconciliation, zero loss and cancellation.

## Returns and performance

### 18 · Stable changes and log ratios

**After** 01 · T4 · S · H

Extract the scale-safe signed proportional calculation in `core/market_data/diff.rs::proportional_f64_change` beside `core/math/log_ratio.rs`. Reuse `stable_positive_log_ratio` for close and extreme ratios and provide a validated route to `checked_log_cross_ratio`. Use the latter for Econ code 6, `log(x₂x₀/x₁²)`, without forming the raw products. Replace cancellation-prone code 5, code 7 growth steps and inverse-transform anchor differences in `econ/series/transform.rs`. Use stable second differences and restore levels with checked scaling when ordinary intermediate logs or products lose representable changes.

Apply the common math in `features/timeseries/{ops,advanced}.rs`, `analytics/returns.rs`, `portfolio/excess_return/engine.rs`, `attribution/pnl_support/carry.rs` and `metrics_based/shifts.rs`. Preserve signed same-sign Features logs, positive-only Econ transforms, terminal-zero investment handling and exact Money differences. Drawdown from a positive peak uses the relative change directly. Keep observed level selection separate.

**Accept when** `1e15 → 1e15+1` gives log change near `1e−15` and the next equal increment gives second log change near `−1e−30`. Cover equal inputs, signed negatives, zero baselines, enormous ratios, near-peak declines, inverse round trips and legitimate terminal losses. Use high precision on the actual binary inputs.

### 19 · Compound once, with explicit terminal state

**After** 06, 18 · T4 · M · H+B

Extract the compensated log-growth state and precise near-zero product evaluation from `analytics/returns.rs` into Core math. Retain explicit wipeout status separately from a rounded return of −1. Offer an incremental calculation and scalar completion over the same state. Use checked `log1p` and `expm1`, with a qualified high-precision path for opposing increments. Avoid forcing an intermediate cumulative wealth path on total-only calls.

Use it in Analytics `aggregation.rs`, `performance/aggregation.rs` and `risk_metrics/rolling.rs`, and in `econ/signals/forward.rs` after the horizon, release and cash-after-exit rules select each row. Keep `econ/signal_evaluation.rs`'s existing per-horizon benchmark reuse. Maintain incremental rolling cost and rebuild from the actual window when required. A window cannot divide by a previous zero wealth endpoint.

**Accept when** `[1e−17,1e−17]` preserves `2e−17`, `[1e−8,−1e−8]` is near `−1e−16`, and `[−.1,.11111111111111112]` compounds to a positive value near `7.70988211545e−19` for the represented inputs. Cumulative, bucket, full-window, win/loss classification and eligible forward returns must agree. Test intermediate wealth overflow followed by recovery, exact final loss, loss before exit, and missing or unreleased returns.

### 20 · Volatility, Sharpe, downside and inference

**After** 08, 10, 19 · T4 · M · H+B

Extract the scaled excess numerator, dispersion and ratio completion from `analytics/risk_metrics/return_based.rs` into Core's moment operations. Support an explicit per-observation reference, chosen divisor and multiplier before rounding. Preserve the numerator's sign at zero dispersion. Use it from Analytics scalar and rolling paths, `features/timeseries/advanced.rs` and `econ/series/sharpe.rs`. Share downside squared deviations between Sortino and downside deviation, preserving the all-observation denominator. Retain the optimized `analytics/risk_metrics/rolling.rs` traversal, its 1,024-slide refresh and the earlier [rebuild conditions](../../decisions/financial/analytics/09-rolling-return-risk.md).

- Features uses per-period cash and sample SD without annualization. A varying zero-excess sample gives zero. Zero SD gives missing.
- Analytics converts annual effective cash to the period first, applies frequency scaling, and keeps its signed-infinity and undefined conventions. One-row rolling risk measures stay undefined.
- Econ receives appropriately defined returns. Paired inference uses population standardization, a sample conversion factor and HAC influence scores. Deflated Sharpe in `selection.rs` uses its own sample ratio and population standardized moments. Preserve trial adjustment, statistical nulls and identification.

**Accept when** `[.01,nextUp(.01)]` with period cash .01 gives `1/√2`, previously `√2` in Features. Also test `[1e16,1e16+2]` with cash `1e16`, true zero excess, constant positive/negative excess and a missing current observation. At 252 periods per year `[0,minimum positive subnormal]` has annualized sample volatility of 11 subnormal units after rounding, previously 16 in the rolling path. Compare scalar and rolling with an independent oracle before and after long slides and outlier eviction.

### 21 · Apply growth consistently across financial domains

**After** 19 · T4 · M · W

Use the growth state in `portfolio/performance.rs::twrr_linked`. Separate the arithmetic conversion from the [dated reporting decision](../../decisions/financial/portfolio-attribution/04-performance-returns.md). Replace ambiguous horizon-only eligibility with the contiguous valuation grid and explicit terminal status. Admit −1 only at the final interval. Publish annualized TWRR from the first calendar anniversary using ACT/365F. Keep Portfolio's money-weighted XIRR delegation and Analytics' independently requested short-window CAGR.

Use the appropriate stable annualization operation in `scenarios/horizon.rs` and `statements/evaluator/formula_timeseries.rs`. Classify wipeout and excess loss in Money before conversion for scenarios. Preserve the scenario rule for arithmetic returns below −1, no-roll dates, fiscal slots and zero endings. Never use an economic default day count across these domains.

**Accept when** one `1e−17` return survives Portfolio linking. 2023-03-01 through 2024-02-29 is before the first anniversary despite 365 elapsed days. A two-year statement growth calculation from `1e−200` to `1e200` yields a finite CAGR near `1e200`. Replace tests that require rejecting every terminal loss. Check one-day, anniversary, overflow, nonterminal loss and mixed-currency cases.

## Linear algebra, regression and PCA

### 22 · Separate factorization from response solving

**After** 06, 08 · T4 · L · H+B

Split `core/math/stats/ols.rs::Factors::solve` into prepared design, bounded decomposition and response operations. Put shared matrix mechanics under `core/math/linalg`. Keep least-squares centering, row weights and coefficient transformations in statistics. Reuse [Diebold–Li's design](../../../finstack-quant/models/src/rates/dtsm/var.rs) for independently scaled right-hand sides and [Analytics projection checks](../../../finstack-quant/analytics/src/regression/svd.rs) for extreme scales. Use nalgebra's existing bounded SVD. Retain only needed factors and avoid observation-sized projectors. A rank-only request requires no dummy response.

Expose separate operations for scaled residual projection, coefficient reconstruction, fit summary, leverage and coefficient weights. A residual-only projection must work when a raw coefficient or sensitivity would overflow. Permit `n=p` for supported full-rank projections. Distinguish rank deficiency from bad input, nonconvergence and unrepresentable outputs without parsing error strings. Share only within a fit when rows, column transformations, intercept, weights and rank rule coincide.

| Caller | Design and rank rule to exercise explicitly |
| --- | --- |
| Core descriptive OLS and Econ linear | Centered scaled slopes, analytical intercept, relative analytic weights, existing `8ε n σmax` cutoff on the slope design. Positive residual degrees of freedom for reports |
| Features | Centered max-deviation scaling with intercept when elected, explicit intercept in the rank design, `ε max(n,p) σmax`. Preserve exactly determined fits |
| Analytics | Column-L2-normalized full design including any supplied intercept, bounded `5ε` convergence and 1,000 iterations, `ε max(n,p) σmax` |
| Diebold–Li | Column-L2 scaling, existing full-rank check, multiple independently scaled responses. Keep the model's observation and parameter gates |
| GMM, PCA, calibration, LSMC | Reuse lower matrix operations only. Preserve whitening, physical column units, tied spaces, singular-value-only diagnostics or authorized truncation as applicable |

**Accept when** a solve with `x=[1,2], y=[2,1]` and intercept gives zero projection residuals while inference is unavailable. For `x=±1e−310, y=±1`, residuals remain available although raw slopes overflow. Test near-collinearity with eight rows, `x=[−1,−1,1,1]` and `d=[−1,1,−1,1]` each repeated twice, second column `x+2⁻ᵏd` and k from 44 through 49. Compare each decision with its own normalized singular spectrum. The review observed different admission at 46 and 47. Test zero columns, permutations, weights, intercept only and independent response rescaling.

### 23 · Share ordinary fits and fit summaries

**After** 22 · T4 · M · H

Extend `LeastSquares` for scaled total, explained and residual norms and normalized row weights. Consolidate `core/math/stats/ols.rs`, `econ/regression/linear.rs` and `fit/arch.rs` around these quantities. Use explained variation for small R², residual fractions near perfect fits and appropriate degrees of freedom for adjusted R² and standard error. Reuse where the summary has the same definition. Retain structural residuals for IV, absorbed rank for fixed effects and the distinction between weighted and raw RSS.

Keep `core.math.stats.ols` as a descriptive result and `econ.linear` as the named inferential result. Preserve constant-response and intercept-only distinctions, row labels, covariance choices and coefficient order. A finite descriptive fit must survive an unrequested unrepresentable covariance. A required raw RSS that cannot be represented still fails explicitly.

**Accept when** `x=[−1,0,1], y=[1,−2,1+1e−9]` retains R² near `8.33333471e−20`. For `y=[0,3e160,0]` the descriptive summary survives. Check weighted rescaling, through-origin R², coefficient sensitivities, transformed and structural residuals and cluster, HAC and robust covariance against existing references.

### 24 · Replace redundant Analytics regression paths

**After** 09, 23 · T4 · L · H+B

Reconcile `analytics/regression/{fast,svd,mod}.rs` with [the normalized SVD decision](../../decisions/financial/analytics/14-svd-and-constrained-regression.md). Remove shortcuts that solve normal equations or bypass the required rank check. Keep useful specialized packing and accumulation only behind the same qualified solve. Delete duplicated summary formation in `analytics/multi_factor.rs`. Apply shifted solve coordinates where useful **after** checking rank in the prescribed design. Retain scaled refinement and final optimality checks. Profile three-factor and generic cases.

Keep the signed-holdings equality `wᵀXβ=wᵀy` as a separate Analytics step over ordinary loss. Zero-holding rows still participate. Check redundant versus infeasible equality. Weighted regression changes the loss and cannot substitute for this constraint. Preserve return-kind, cash, scaling and annualization conventions from [multifactor regression](../../decisions/financial/analytics/13-multifactor-regression.md).

**Accept when** `y=[−.01,0,.01]` and `x=1+[−2⁻¹⁸,0,2⁻¹⁸]` yield β=2621.44 and a resolved exact fit. The installed Analytics build rejected final optimality. Cover signed, zero and rescaled holdings, rank boundaries, unresolved directions and independent benchmark regression tests.

### 25 · Eliminate Features' private solver

**After** 02, 10, 22 · T4 · M · H+B

Keep complete-row collection and mapping to original indices in `features/multi.rs`. Replace `OlsFit`, `fit_ols` and `residual_for_idx` with Core projection. Drop Features' direct nalgebra dependency after confirming no remaining caller. Preserve representable raw residuals. Remove per-row thresholding. For standardized output only, use a qualified whole-vector error bound in centered scaled coordinates. Do not let a large common level set the bound. Preserve the full vector if any material variation is resolved.

Follow [neutralization](../../decisions/financial/features/20-scaled-svd-neutralization.md) and [rolling residuals](../../decisions/financial/features/21-rolling-regression-residuals.md). Singular cross-sections fail with the time key. Singular or incomplete rolling estimates yield missing. Reject a zero-width design. Allow an intercept-only fit. Propagate numerical failures. Econ rolling inference still requires complete chronological windows, positive residual degrees of freedom and its own HAC report.

**Accept when** `x=[−1,0,1], y=1e15+[0,3,0]` returns `[−1,2,−1]`. For `x=[.984375,1,1.015625], y=[−.01,0,.01]` standardized residuals are zero, previously approximately `[.7071,−1.4142,.7071]`. Check orthogonality, near-perfect but real signals, scaled exposures and exact fits from 22.

### 26 · Reuse designs across targets and estimator checks

**After** 22 · T4 · M · H+B

Use one preparation and decomposition per common design in `econ/series/var.rs` and `econ/correction.rs`, one coefficient map when requested, and a separate response scale per equation. Share the scaled innovation cross-product divided by N. Preserve each singularity, stability and identification check. Reuse the decomposition in `models/rates/dtsm/{var,diebold_li}.rs`. Retain that model's degrees-of-freedom divisor, potentially singular QR covariance root and three-state stability check.

Use a design-only check in `econ/regression/quantile.rs`. Share the whitened derivative solve in `econ/causal/gmm.rs` and `dynamic_panel.rs` with explicit rank cutoffs and no automatic column normalization. Never reuse a decomposition when rolling membership, bootstrap rows, IRLS weights or training cutoffs change.

**Accept when** K simultaneous equations need one factorization per identical design. Verify equation and target permutation, mixed magnitudes, innovation covariance, forecasts, Granger tests, quantile design rank and GMM derivatives. Preserve the six-row rank-one Diebold–Li example and Econ VAR rejection of an unsupported innovation covariance.

### 27 · PCA with restorable fitted coordinates

**After** 08, 22 · T4 · L · W+B

Share centering, bounded SVD, full-spectrum variance fractions, score projection and sign orientation between `econ/series/pca.rs` and `models/rates/dtsm/pca.rs`. Persist and validate the two-part center, scale and fitted axes for training, projection, reconstruction and restoration. Retain a compressed representation for wide Econ data. Use the centered contrast strategy from Models where appropriate. Never reconstruct a tiny score by first collapsing the center to one float.

Preserve Econ's [thin PCA](../../decisions/financial/econ/22-pca.md), optional sample standardization, `8ε max(n,p)` relative cutoff, deterministic tied subspaces and rejection of split ties. Follow [yield PCA](../../decisions/financial/models-analytic/yield-pca.md) for actual maturities, cadence, complete tenor basis, `ε max(n,p)` relative cutoff and same-fit tie behavior. Eliminate invented maturities in the affected input contract. Preserve null directions and original axes on reload. Compare projectors for tied subspaces.

**Accept when** first-column yields .001 and its next float, with a second zero column, survive full reconstruction exactly after wire round trip. Previously both rows became .001. For rows `[1e16,0]` and `[1e16+2,1]` recover leading sample variance 2.5. Check ordinary cross-implementation data, wide and tied panels, constant standardized columns, altered holdouts and malformed restored state.

### 28 · Calibration conditioning and finite differences

**After** 06, 22 · T4 · M · W

In `calibration/solver/global/diagnostics.rs` replace the normal-equation eigenvalue ratio with bounded singular values of the directly weighted Jacobian over positive-weight rows and free columns. Use a common scale, explicit relative rank cutoff and report `σmax/σmin` only for a resolved complete basis. Preserve each parameter's physical scaling. Share actual represented probe spans with `core/math/solver_multi.rs` and `calibration/solver/bootstrap.rs`. Use a one-sided estimate only at a prequalified boundary. Retire blanket zero sensitivity on failed probes. Report signed estimates with typed reasons for missing derivatives, incomplete probes, deficient rank or numerical failure. Keep the final repriced artifact distinct from the optimizer residual function.

**Accept when** weighted diagonal `(2,6)` gives 3, previously 9 in `calibration/solver/global/tests.rs`. Include `(1,2⁻³⁰)`, both perturbation directions, collapsed steps, failed repricing, underdetermination and common-scale invariance. Follow [calibration diagnostics](../../decisions/financial/calibration-framework/15-sensitivity-diagnostics.md). Preserve the distinct LM, likelihood optimization and constrained QP algorithms.

## Covariance and risk

### 29 · Share covariance construction and matrix admission

**After** 06, 08 · T4 · M · H+B

Extract the unshrunk centered products in `core/math/linalg/shrinkage.rs` and the safe diagonal scaling in `linalg/factor.rs`. Reuse scaled column moments, symmetric products, covariance-to-correlation conversion and `validate_covariance_matrix`. Validate dimensions and work budgets before allocation. Check finite symmetric entries, nonnegative diagonals and exact zero coupling on deterministic axes. Normalize positive axes without forming a variance product. Reuse Core pivoted Cholesky for PSD admission, strict factors where inversion requires them, nearest correlation only by explicit policy, and existing Ledoit–Wolf for shrinkage. A zero-variance axis has no Pearson correlation. Keep any identity padding used for computation internal.

- In `analytics/correlation.rs` select the common date span once, retain ordered labels, enforce aligned histories and compute the blocked Pearson matrix from that panel. Remove repeated pair extraction and any invented zero correlation for a failed estimate. Preserve explicit pair statistics on an explicitly selected pair. No implicit repair.
- In `econ/correlation.rs` share historical moments on identical training prefixes across evaluations. Reuse safe diagonal normalization for DCC. Keep the initialized dynamic recursion, conditional forecast, strict factor for scoring and horizon-specific targets separate. Later rows must have no influence on an earlier forecast.
- In `factor/covariance.rs` and credit assembly delegate admission and conversion to Core. Keep asset and factor IDs, units, provenance and horizon validation at the boundary.

**Accept when** scaled products agree with a high-precision matrix reference, tiny and huge diagonal scales produce the same correlations, and a singular PSD block passes PSD admission but fails a required strict solve. Test nonzero coupling to a zero axis, asymmetric triangles, constant columns, reordered labels, unequal overlapping histories, sparse inputs and exact evaluation prefixes. Measure blocked memory and prefix work.

### 30 · Reconcile Factor credit estimates with the elected strategy

**After** 11, 29 · T4 · L · W

Apply [credit variance](../../decisions/financial/factor/credit-variance.md) and [credit covariance](../../decisions/financial/factor/credit-covariance.md) in `factor/credit/calibration/{panel,statistics,config,assemble,tests}.rs` and the stored forecast and diagnostics. Remove the internal pairwise-overlap estimator even where public admission already excludes missing histories. Reject incomplete required panels at admission. Construct one ordered panel of aligned bp changes with at least two rows. Difference peeled levels once and consume peeled changes directly. Keep peel-space histories, observation span, count, estimator, decay and frequency. Annualize once by 252, 12 or 4. Fail on unavailable active factors. Preserve unavailable residuals for the issuer source policy.

| Explicit choice | Result to store |
| --- | --- |
| Diagonal | Selected marginal variances, zero off-diagonals |
| FullSampleRepaired | Selected marginal scales and defined common-sample Pearson correlations between positive-variance axes |
| Ridge | Same construction plus declared finite nonnegative annual bp² on each diagonal |
| LedoitWolf | Entire annualized Core identity-target shrinkage estimate. Residual variance still follows its own election |

Keep demeaned sample variance with divisor `n−1` and normalized zero-mean finite EWMA with `0 < λ < 1`. Stabilize the recency weights near both limits. Only FullSampleRepaired and Ridge may project on PSD failure, with explicit controls, a declared maximum distance, recorded actual distance and final validation. Fail above the cap. Use the final covariance for forecasts and published variances and correlations, including after ridge. Label any standalone or pre-ridge measures as diagnostics.

**Accept when** two monthly changes of +2 bp yield annual variance 0 for sample and 48 bp² for EWMA. Reproduce shrinkage intensity 17/18, covariance `[[30,−1],[−1,30]]` and correlation −1/30. Replace pairwise-success fixtures with common-panel tests. Test near-one decay, exact zero, unavailable residuals, undefined Pearson on constant changes with positive EWMA, post-ridge correlation, repair rejection and restored forecasts in `factor/tests/factor/credit_calibration.rs` and both hosts.

### 31 · Prevent false zero risk and enforce conservation

**After** 06, 29 · T4 · L · W+B

Replace the independent reductions in `factor/risk/kernel.rs::matvec_square`, `risk/parametric.rs`, `risk/position/engine.rs` and `portfolio/allocation.rs` with a checked Core symmetric matrix product and quadratic form using 06. Carry the scale of the exposure sums, `q = Σw` and `v = wᵀq` through finalization. Refine ambiguous cancellation from the original inputs. Compute volatility directly at the retained scale. Remove the absolute variance clamp and the small-total cutoff. Fail unresolved negative variance or unrepresentable required outputs. Reuse the same calculation for reduced books without renormalizing holdings.

Keep [factor](../../decisions/financial/factor/factor-risk.md) and [position](../../decisions/financial/factor/position-normal-risk.md) reporting in Factor. Aggregate already-weighted sensitivities once. Use explicit confidence in (0.5,1), signed lower P&L VaR and ES, signed allocations `wᵢqᵢ`, variance derivative `2qᵢ` and the chosen measure's common scaling. Reconcile position-to-factor and factor-to-total amounts for both tail measures with cancellation-aware checks. Verified zero gives zero components, undefined shares and transformed marginals, and a defined variance derivative. Preserve unit and basis metadata through restoration.

**Accept when** all six permutations of `[1e16,1,−1e16]` with all-ones covariance yield unit risk. Four orderings lost it in review. At .95 expect VaR ≈ −1.6448536269514724 and ES ≈ −2.062712807507425. Recover volatility 1e−200 where requested alone. Verify signed contributions +2.4 and −0.6 sum to 1.8 for `[2,−1]` and unit variances with .8 correlation. On a fully hedged rank-one pair, removal has positive signed benefit and full risk is exactly zero. Test repeated IDs, rescaling, permutation and conservation of tiny positive totals.

### 32 · Correct allocation weights and the risk-budget solver

**After** 08, 31 · T4 · L · W+B

Deliver two separately qualified changes in `portfolio/allocation.rs`, allocation inputs, reports and host constructors.

1. Follow [allocation weights](../../decisions/financial/portfolio-attribution/01-allocation-weights.md). Require unique ordered IDs and scheme-specific fields. Use equal quota scores, exact nonnegative fixed decimal shares summing to one, and one source for effective shares and capital quotas. For inverse volatility require common actual dates, provenance, two or more aligned simple-return intervals and positive directly scaled sample SD even for a singleton. Validate final-only total loss. Normalize `min(SD)/SDᵢ` without an absolute floor or overflowing reciprocal. Preserve representable shares and report a range failure on lost positive weights.
2. Follow [risk budgeting](../../decisions/financial/portfolio-attribution/02-risk-budget-solver.md). Use exact decimal budgets totaling one. Exclude zero budgets with exactly zero weights and shares. Check all ordered axes, exact symmetry, the entire positive-variance block for PSD at zero pivot tolerance and the active principal block for strict positive definiteness. Allow singular inactive blocks. Use the supplied matrix unchanged. Replace fixed-point updates with deterministic cyclic coordinate descent on the active correlation matrix. Start `yᵢ = √bᵢ`. For off-diagonal row dot `c` use `h=c/2`, `d=hypot(h,√bᵢ)` and positive root `bᵢ/(d+h)` for h ≥ 0 or `d−h` otherwise. Allow negative intermediate contributions. Normalize `yᵢ/σᵢ` with scale retained.

Recompute final risk with 31. Require positive active weights and shares, both sums within 8ε of one and maximum relative share error within caller tolerance in (0,1). Permit initial convergence. Bound sweeps to 1–10,000. Distinguish invalid input, range and exhaustion. Report controls, actual sweeps, source data, achieved shares and residuals. Use unrounded shares for [capital apportionment](../../decisions/financial/portfolio-attribution/03-capital-apportionment.md), including signed and zero capital. Revalidate restored results.

**Accept when** `[0,s]` and `[0,2s]` give weights 2/3 and 1/3 across `s = 1e−10, 1e10, 1e160` and the symmetric ±1e−310 example passes. Reject fixed shares (.5000000004,.5). With equal budgets, `[[1,−1.5],[−1.5,4]]` and its 1e−20 multiple both give weights 2/3 and 1/3. Replace contradictory singular-active success expectations in `portfolio/tests/portfolio/weight_allocation.rs`. Cover singular inactive, near-singular exhaustion, initial convergence and zero capital.

## Econometric methods

### 33 · Reuse exact period pairs inside Econ

**After** 02, 04 · T2 · M · H+B

Within `econ/series/correlogram.rs` extend `pairs` to accept each entity's sorted, unique chronological slice using checked integer offsets. Reuse it in `panel/sample.rs` after vintage selection for exact lags, leads and changes, and in `panel/dependence.rs` where matching rules agree. Reuse the ordered-row validation in `panel/fixed_effects.rs` where appropriate. Keep a flat series free of invented entity IDs. Preserve explicit missing-period, missing-value and excluded-row reasons, original row provenance, both inclusive cutoffs, revision order and entity boundaries. Reuse selected row indices across columns.

Keep Features' ordered finite-observation lag in `timeseries/ops.rs`. Extend the same per-entity traversal for related window operations. A missing value neither advances that clock nor receives a lagged output.

**Accept when** on three consecutive dates `[10,null,20]` Features lag one gives `[null,null,10]` and Econ gives `[missing period,10,missing value]`. Reproduce the five-date absent/null/present enumeration for lags 1 and 2, 484 nonempty cases with 247 differing outcomes under the reviewed comparison. Include overflow at ordinal limits, interleaved entities, duplicates, omitted periods and revision-to-null. Preserve both definitions in the discovery index.

### 34 · Share the HAC weighted sum

**After** 06, 33 · T4 · S · H+B

In `econ/series/correlogram.rs` use one symmetric lag reduction for `long_run` and `hac`. Take lag zero once, add each positive lag and its transpose with the existing kernel at `h/(bandwidth+1)`, divide by the same observation count and restore the original scales safely. Keep cached lag products for published correlograms and stream upper-triangle entries for many score columns. Preserve actual pair counts for reporting, configured demeaning, caller bandwidth, regression score construction, finite-sample adjustments and workspace bounds. Retain exact-zero score columns where allowed. Do not substitute autocorrelation denominators or dense row offsets.

**Accept when** scalar, paired and multivariate forms match an independent explicit sum on a gapped calendar. Check bandwidth zero, an empty positive lag, a zero column, multiple kernels, asymmetric lag products, extreme scales and unchanged `econ/tests/hac.rs` inference. Demonstrate no extra full lag tensor.

### 35 · Share bootstrap inference without changing the draws

**After** 06, 08, 14 · T4 · M · H+B

`econ/series/metric.rs` and `joint.rs` already share `check_blocks`, `draw_rows` and `critical_value`. Extend that code for paired differences, resolved variation, standard error, finite-draw exceedance counts with ties, and confidence limits. Track scales of both components on the original and resampled data before subtraction. Apply the existing resolution check consistently and document the tolerance. Preserve row sequence, PCG stream, seed, block wrap, last-block truncation, sample size and inclusive plus-one p-values. Retain the closure evaluator and typed joint metrics. Joint alternatives, common draws across columns, stepdown and multiplicity stay in `joint.rs`.

Reuse row draws in other Econ callers only with the same sampling law and RNG order. Keep stationary random-length blocks, moving blocks, calibration draws, regression residual resampling and forecast cohorts with gaps separate. Keep eligibility and failure reporting at the evaluation boundary.

**Accept when** the seed 42, nine-draw two-sided sum fixture (data 0 through 4, block length 2, null 7, level .75) in `econ/tests/{series/metric,joint}.rs` gives p = .6 and interval [4,16] with one metric. Compare paired and unpaired results, nearly cancelling large components, no resolved variation, ties and one-sided bounds. Retain simultaneous adjustment fixtures and check draw indices before comparing output.

### 36 · Fit AR(1) once for reversion diagnostics

**After** 09, 23 · T4 · M · H+B

Use `econ/series/reversion.rs` as the single fit for `diagnostic.rs::reversion_report` and the original sample in `persistence/{statistics,interval}.rs` where specifications match. Carry the slope, offset, transition count and scaled residuals. Retain the exact refinement near |φ| = 1, average the one-step differences for drift and compute half-life with a stable log near unity. Remove the second general linear fit and redundant original fit. Refit actual bootstrap samples. Extract the residual-only CUSUM step from `regression/inference.rs` with transitions minus two residual degrees of freedom. Use MLE innovation variance over transitions for stationary dispersion, divided by `(1−|φ|)(1+|φ|)` before taking the root, with scale preserved.

Keep trend exclusions, ADF, KPSS, Hurst, variance ratio and break rules independent. Negative stationary φ means oscillatory decay, φ = 0 has zero half-life, and |φ| ≥ 1 has no stationary equilibrium. Continuous-time OU identification requires 0 < φ < 1.

**Accept when** `econ/tests/diagnostic.rs` retains φ ≈ .5856684672518563, stationary SD ≈ 3.22534538352705, CUSUM ≈ 1.038606485992609 and half-life ≈ 1.295598804. Test both unit boundaries, adjacent values, translated levels, constant predictors, a trend, tiny residuals, insufficient degrees of freedom and unchanged seeded interval draws. Count one original fit.

### 37 · Share the separation check

**After** 22 · T4 · S · H

In `econ/regression/logit.rs`, `migration/ordered.rs` and `survival/hazards.rs` replace three projections with one private Econ operation. Project a vector of ones on the supplied score columns without adding an intercept. Require every finite residual strictly greater than .5. Use residual-only projection from 22. Keep the binary, ordered and competing-risk row scores, penalty exemptions, sample checks and model-specific error messages. Preserve rank and identification failures. Propagate resource and arithmetic errors directly.

**Accept when** all three owners distinguish overlap, separation, rank deficiency and an unresolved computation. Include a residual equal to .5 and each neighboring float, a supported penalized case and invariant decisions after column rescaling.

### 38 · One public Gaussian regime fit

**After** 08, 22 · T4 · L · W+B

Use `econ/switching/regime.rs::regime` for the intercept-only case `{y, names: [], x: [], lags: 0, train_rows: len(y)}`. Remove `markov_switching`, `MarkovFit` and their public schema. Confirm admission for 8–100,000 training outcomes. Retain the intercept-only optimizer from `fit/regime.rs` as a private specialization returning a chain and iterations. Keep its three deterministic starts, EM and BFGS, stationary initialization and collapse tests independent of output ordering. Retain regression starts, lag support and state-design checks for nonzero slopes. Never use zero-width chunks.

Standardize training data once. Run one final filter over the full path, capturing likelihood at the training cutoff and restoring its units using modeled training rows only. Smooth once. Restore all terms and moments safely. Order the two states by increasing conditional mean at training-average predictors, then variance. Apply the permutation consistently to coefficients, both transition axes, variances and predicted, filtered and smoothed columns. Publish expected durations from reciprocal exit probabilities in `RegimeFit` with checked positive exits. Use `first` and the filtered length for the modeled axis. Document when smoothing sees holdout rows.

Remove obsolete exports and consumers together in `econ/{lib.rs,fit/mod.rs,schema/finance.rs,schema/registry.rs}`, `Py/src/bindings/econ/{risk,mod}.rs`, `Py/finstack_quant/econ/{_risk,__init__}.pyi`, `Wasm/src/api/econ/risk.rs`, `Wasm/exports/econ.js` and `Wasm/src/prelude.d.ts`. Update the ledger, generated schemas and indexes, README examples, `08_econometrics/vintage_forecast.ipynb` and `Py/finstack_quant/reporting/plots/_models.py`. Select the high-variance state by value for the plot. On equal variances label by state without claiming a high-variance state. Adjust titles and the lagged time axis.

**Accept when** `y = [−3,−1.4,−1.8,−2.1,1.8,1.9,2.1,2,−2.5,−1.5,−1.6,−1.9,2.1,1.8,1.95,2]` gives training log likelihood ≈ −7.86205963976438 with opposite mean and variance ordering. Compare the old independent reference after permutation. Retain state-sequence enumeration, row sums, durations, collapse and nonzero-slope tests. Appending holdout data cannot change the fit or earlier filtered rows. Migrate `econ/tests/fit.rs`, `switching/tests.rs`, `test_econ_finance.py`, `test_plots_models.py` and `tests/facade/econ_finance.mjs`. Verify removal from all published surfaces.

## Probability, simulation and financial methods

### 39 · Stable distribution primitives

**After** 06 · T4 · M · H+B

1. Extend `core/math/special_functions/student_t.rs` with the log normalizer from `beta.rs::ln_beta_half`. Use `−ln B(ν/2,½) − ½ ln ν` for the ordinary scale. For unit variance require ν > 2 and use `ν−2` in the scale term and squared-residual denominator. Reuse the gamma ratio for the EGARCH absolute moment with the correct scale. Replace independent large log-gamma subtractions in `econ/fit/distribution.rs`, `risk/replay.rs` and `volatility.rs`. Evaluate log tails without first overflowing a standardized square. Keep fitting limits, likelihood recursion and forecast scoring in Econ.
2. Extract the stable logistic tail evaluation from `core/math/distributions/beta_gamma.rs`. Compute `t = exp(−|x|)`, the small side `t/(1+t)` and the large side from the small one. Return the requested sign or both tails directly. Use stable softplus for log probabilities and the product of the two tails for derivatives. Share with `econ/regression/logit.rs`, `fit/regime.rs`, `volatility.rs`, `models/credit/scoring/ohlson.rs`, `correlation/recovery/correlated.rs`, `volatility/sabr/calibration/multi_start.rs` and matching Calibration bounded transforms. Keep each owner's open bounds, caps and invalid-input policy. Do not round a surviving small probability to zero by subtracting the large one.

**Accept when** ν = 1 gives the ordinary Cauchy constant, large ν approaches the normal density and unit-variance fits near 2 stay qualified only on their admitted domain. Compare EGARCH moments and log scores to independent high-precision values. Check ±0, ±37, ±710 and the subnormal boundary. At +37 the large probability is the last float below one. At −710 the small probability remains positive. Preserve beta draw sequence, optimizer identification and regime labels.

### 40 · Keep small default probabilities visible

**After** 06 · T4 · M · H

Consolidate integrated hazard to conditional probability and its inverse around the existing `core/market_data/term_structures/hazard_curve/curve.rs` and `cashflows/builder/credit_rates.rs` arithmetic. Use `−expm1(−H)` and `−log1p(−p)`. Share only the dimensionless conversions. Keep day counts, rate frequency, contractual endpoints, probability source and discounting local.

In `statements-analytics/analysis/ecl/{types,engine,cecl}.rs` validate original cumulative probabilities before arithmetic. For ordered cumulative values F₁ and F₂ compute incremental unconditional mass `F₂−F₁` and, when survivors remain, conditional PD `(F₂−F₁)/(1−F₁)`. Preserve the absorbing-state convention. Apply survival once. Replace the straddling-bucket subtraction with `p + (1−p)q` using stable evaluation. Reuse the conversions for the forecast boundary, historical and blended hazards. Handle exact zero width, exact 0 and 1 probabilities, zero blend weights and an infinite limiting intensity explicitly. Retain forecast cutoffs. Keep IFRS staging, CECL reversion, WARM and the exposure and recovery policies distinct.

**Accept when** a one-year constant exposure of 1e18, PD 1e−18, LGD 1 and zero discount rate gives loss 1 in both comparable PD-based calculations. CECL's rounded survival difference produced zero. Check decreasing tiny PDs, an absorbing state, a split bucket, endpoints, a near-certain event, monotone cumulative mass and no use of future forecast inputs beyond the boundary.

### 41 · Remove the second Philox and paired-moment implementations

**After** 06, 08 · T4 · M · H+B

Replace the private Philox rounds, uniform conversion and normal filling in `valuations/exotics/src/exotics/asian_option/pricer/mc.rs` with `models/monte_carlo/rng/philox.rs::with_stream` and its normal fill. Extend the Models fill path if needed for throughput. Preserve key, counter, stream, odd-length consumption, common draws across bumps, seed schedule and path cache. Retain Asian payoff and control variate policy.

Replace `McCovAccum` with the existing `OnlineCovariance` from `core/math/stats/online.rs`, including its merge, means, variances and covariance. Extend that owner only if the control calculation needs a directly scaled quotient. Preserve the chosen divisor. Do not recover variance by subtracting two raw second moments or turn a failed moment into zero. Test the control coefficient, residual variance and chosen behavior for a constant control.

**Accept when** the 36 bit-for-bit normal sequence cases in `inline_philox_normals_match_models_rng_bit_for_bit` survive as fixed regression vectors after removal. Include a stream boundary and an odd tail. For `[0,6e153,6e153,6e153]` require sample variance 9e306 across sequential and split updates. Compare price, standard error, Greek bump pairing, allocations and throughput under identical paths.

### 42 · Use independent simulation units and share thin QR

**After** 06, 08, 22, 41 · T4 · L · H+B

- Extend `models/monte_carlo/estimate.rs::independent_estimator_stats` to accept streamed group observations. Reuse it in `engine/pricing.rs`, `models/rates/hw1f/mc.rs`, `valuations/fixed-income/src/revolving_credit/pricing/stochastic.rs` and `bond/pricing/merton_mc/engine.rs`. Use `f64::midpoint` for each antithetic pair. Require complete pairs and at least two independent observations for uncertainty. Compute sample SD and standard error on independent units, preserve simulated path count separately, and distinguish means, physical path losses and tail weights. Leave normal versus Student intervals, control training, independent evaluation, path capture and stopping rules with their owners.
- In `covenants/forward.rs` retain the existing pairing of breach indicators. Use the same Core online moments for those observations. Preserve analytical zero estimator error and separate dated probabilities. Covenants needs no dependency on Models.
- Consolidate the thin Householder reduction of `[X | y]` and small triangular SVD in `models/monte_carlo/pricer/lsq.rs` and `rates/hw1f/lsmc.rs`. Reuse 06 for norms, dot products and means, and 22 for matching rank operations. Preserve scratch reuse, column-major layout, width caps, full-rank identification where required and minimum-norm behavior where selected. Keep exercise eligibility, continuation bases and held-out valuation separate.

**Accept when** adjacent path values `[0,2,2,4]` yield two independent means 1 and 3, overall mean 2 and standard error 1. A pair of MAX values averages to MAX. Test an incomplete pair, single group, identical pair means, schedule-invariant streams, physical loss counts, matched control runs and no in-sample leakage. Compare QR results with direct SVD on tall, thin, rank-deficient and extreme designs and rerun early-exercise reference cases.

### 43 · One stable mean-reverting transition scale

**After** 06 · T4 · S · H

Reuse `models/rates/hull_white.rs::hw_b` for integrated exponential decay. In `models/monte_carlo/discretization/{credit_line,exact_hw1f}.rs` and `valuations/structured-credit/src/structured_credit/metrics/risk/oas.rs` replace duplicate cancellation-prone formulas with the shared transition scale `σ√B(2κ,0,Δt)` where the model agrees. Use the duration limit when the decay product vanishes. Guard doubled speed and product range. Use stable `expm1` for the drift increment. Preserve exact integrated-rate covariance, calibration, curve shifts, spread dynamics and discretization choices.

**Accept when** Δt = 1/12, κ = 1e−17 and σ = .01 give innovation SD ≈ .00288675134595, previously zero. Check κ = 0 where admitted, zero time, zero volatility, ordinary decay, long intervals and common-path price convergence. Match native and WASM step results within the documented arithmetic bound.

### 44 · Share realized samples and pending variance intervals

**After** 06, 18 · T4 · L · W+B

Extend `valuations/core/src/instruments/pricing/variance_observations.rs`, which already owns schedule, annualization and progress helpers. Reuse `core/math/stats/realized.rs` for close-to-close and OHLC estimators. Apply the accepted [equity](../../decisions/financial/valuations-equity-and-composition/15-variance-swap.md) and [FX](../../decisions/financial/valuations-fx-and-exotics/fx-variance.md) decisions in two stages.

1. Prepare the contractual dates, qualified endpoints, publication status, first close, completed count m and total count n once. Preserve missing versus pending observations and exact adjacency. A first close can be present with zero completed returns. Report unavailable estimates below the method minimum. Yang–Zhang needs a qualified preceding close and at least two target bars. Require complete OHLC history for settlement. Keep each instrument's calendar, price basis, fixing authority, adjustment and actual payment dates.
2. Lift the common pending close-to-close interval calculation from `valuations/fx/src/fx_variance_swap/pricer/{engine,replication}.rs`. Replace the elapsed blend in `valuations/equity/src/variance_swap/pricer.rs`. Use integrated variation Q on the unelapsed part, qualified opening-to-live log move g when begun, and same-basis remaining log carry c. Project `Q+(g+c−Q/2)²`. Multiply completed plus projected squares by `A/n`. Use `A/(n−m)` for an elected remaining diagnostic only before completion. Preserve exact zero Q, reject negative or unresolved endpoint differences, remove short-tenor shortcuts and evaluate each dated strip once under the work cap. Preserve quote-clock total variance. Keep equity flat/strip and dividend inputs distinct from FX pair, smile, forward and value-date inputs.

**Accept when** Q = 0 with nonzero carry still contributes a square, Q = .04 with g = c = 0 contributes .0404, and wholly completed contracts require no live quote or volatility. Cover a partial first interval, a forward start, unpublished endpoint, missing eligible fixing, near-equal large closes, holiday rolls, OHLC minimum, known unpaid cash and separate settlement. Verify completed, remaining and total numerators independently with matched equity and FX data.

### 45 · Brinson effects and Carino linking

**After** 06, 18, 19 · T4 · L · W

Extract one [Brinson–Fachler](../../decisions/financial/portfolio-attribution/05-brinson-fachler.md) group calculation in `attribution/return_contribution.rs` for `portfolio/brinson.rs` and applicable grid callers. For difference in weights Δw and effective return difference Δr use allocation `Δw(rB−RB)`, selection `wB·Δr` and interaction `Δw·Δr`. Validate complete exact weights before projection. Remove approximate absence and weight-sum tests. Portfolio-only uses the total benchmark return as comparator, benchmark-only uses that sector's benchmark return for both sides, and two absent sides give zero. Keep position aggregation, zero-net warnings, currency P&L and each grid's own comparator rules separate. Verify the centered effects across the partition independently of raw contributions.

Extract checked [Carino linking](../../decisions/financial/portfolio-attribution/17-carino-linking-and-reconciliation.md) from `portfolio/fi_attribution.rs` for Campisi, Brinson and grid totals. Verify contiguous dates, methods, ordered taxonomies where required, currency and source evidence. Link unrounded effects using positive growth and stable log secants, exact equal-growth limit `1/a`, and retained precision through the ratio of period to horizon coefficients. Remove fixed near-equality shortcuts. Compute compounded active return independently. Preserve offsetting effects. Keep method-specific rows and restoration. Single-period arithmetic can accept a rate ≤ −1. Linking always rejects nonpositive growth.

**Accept when** the reference −110 bp decomposes into −10, −160 and +60 bp. Reject a single weight 1.0000005. Verify absent and signed sectors, equal-growth effects ±ln 2, active −2⁻¹⁰⁶ despite identical displayed side returns, rejected gaps and no balancing adjustment.

### 46 · Share regulatory bucket arithmetic within Margin

**After** 06 · T4 · S · H+B

Extend `margin/regulatory/frtb/aggregation.rs::inter_bucket_pairwise` and its signed quadratic helper to consume SIMM interest-rate buckets in `calculators/im/simm/calculator.rs::aggregate_ir_currencies`. Supply `γᵢⱼ·min(CRᵢ,CRⱼ)/max(CRᵢ,CRⱼ)` from SIMM. Keep the existing correlated tenor norm and other shared callers. Use checked scaled reductions for diagonal and signed cross terms. Retain canonical order, concentration, distinct K and S, capping, the FRTB alternate calculation and the prescribed final floor at the correct stage. A regulatory floor must never conceal nonfinite arithmetic. Keep this operation within Margin.

**Accept when** an independent ordered double sum matches empty, singleton, unequal-concentration, opposing and nearly cancelling buckets. Verify scale homogeneity, negative pre-floor cases, FRTB alternate behavior, SIMM detail-to-total reconciliation and unchanged version-specific results.

## Public API consolidation

### 47 · Retire three redundant Features entry points

**After** 02, 05, 10, 12, 13, 25, 33 · T4 · L · W+B

These are proposed breaking cuts. Make each row an end-to-end change. The first two retirements are T3 once their prerequisites are complete. The third and the validation changes are T4. Retain the direct single-operation functions and the named panel pipeline. The pipeline specifies a sequence and intermediate outputs and has its own purpose.

| Retire in all languages | Canonical operation | Conditions |
| --- | --- | --- |
| `transform_cross_sectional_grouped` | `transform_cross_sectional(values, time_key, op, params, groups)` | Rust takes an optional fifth slice. Python adds keyword-only `groups=None`. WASM adds an optional nullable final array. Use a single key for ungrouped data or an exact tuple (time, group). Validate every supplied length, even for empty arrays. Never concatenate labels. |
| `rank_to_weights` | `transform_panel` with `rank` then `long_short_weights` on the preceding output | Use one prepared time partition. Preserve the first tied position used by closed rank, missing rows, degenerate behavior, net zero and gross convention. Examples select the named weights column. Do not add a new fused operation. |
| `neutralize_and_zscore` | `neutralize` with `params.output` equal to `"zscore"` | Default `"residual"` retains raw output and the existing intercept election. Require an intercept for standardized residuals. Reject explicit `fit_intercept=false` with that output. Use the same eligible rows and partitions for fit and standardization. Apply the whole-fit roundoff rule from 25. |

In `features/{lib,multi,cross_sectional,panel,index,types,schema}.rs` update every Rust call, including internal calls that formerly supplied four arguments. Keep multicolumn exposure fitting and pairwise rolling outside the single-column operation enum. Check supplied entity, order, time and exposure lengths even when the operations list is empty or a column goes unused. Preserve lexical ordering, unique nonblank output names, reserved `values` and backward-only references. Validate restored result column names, equal lengths and finite present cells before lookup or projection. Reject unknown keys and invalid output values. Apply [parameter admission](../../decisions/financial/features/02-parameters-missing-and-failure.md) and [pipeline restoration](../../decisions/financial/features/03-pipeline-and-wire-contract.md) uniformly. Permit omitted parameters. Reject explicit JSON `"params": null` and null parameter values in a supplied object before optional decoding erases the distinction. Keep the optional grouping argument independent. Use the same positive integer bounds for windows, periods, minimum counts and buckets across native Rust and wasm32. Enforce `min_periods ≤ window`. Normalize signed zero, treat absent and nonfinite observations as missing at input and emit JSON null only for missing results. Preserve the distinction between an unavailable statistic and a numerical failure of the whole call.

Update `Py/src/bindings/features/{mod,transforms}.rs`, `Py/finstack_quant/features/{__init__,_transforms}.pyi`, `Wasm/src/api/features/transforms.rs`, `Wasm/exports/features.js` and the parity ledger. Update the Rust README, transforms and audit tests, `features_hot_paths` and `features_scaling` benches, their README, the two `03_analytics` notebooks `feature_transforms.ipynb` and `risk_and_factor_analytics.ipynb`, Python dataframe and feature tests, `Wasm/tests/{wasm/wasm_features.rs,facade/features_audit.test.mjs,typescript/es2020.ts}` and generated declarations and snapshots.

**Accept when** a reproducible matrix covers 1,536 grouped cases and 256 rank compositions against independent calculations. Enumerate the 256 four-row vectors over `{missing,−1,0,1}` with interleaved group keys. Check closed rank, open percentile, demean, z-score, min-max and two-bucket assignment for each, then check rank to long-short weights with a common time key. Require no output, label or null-placement changes beyond the listed numerical fixes. Include separator collisions, blank labels where allowed, absent versus empty arrays, unaligned unused columns, invalid restored data, malformed parameter values, singular partitions, exact fits and small real residuals. Confirm the three old names are absent and each canonical operation has one runnable host example.

## Verification and closure

### 48 · Qualify the workspace and remove obsolete paths

**After** 01–47 · T4 · S · W+B

The commands below are for implementation. This document records proposed work and acceptance criteria. No implementation gate is claimed by the plan.

| Scope | Required evidence |
| --- | --- |
| R · each owner and direct consumers | Run `mise run rust-lint-crate -- finstack-quant-core` and `mise run rust-test-crate -- finstack-quant-core`, substituting the real package for every affected crate. Use `mise run rust-test-filter -- finstack-quant-econ reversion` or the relevant integration binary for iteration. Get exact names from Cargo metadata, including `finstack-quant-curve_fit` and the nested valuation packages. Include umbrella imports and feature-gated paths in final validation. |
| H · changed outputs | Use `mise run python-sync` when needed, then `mise run python-build`. Run `mise run python-test-file -- finstack-quant-py/tests/test_econ_masks.py` and substitute each affected file. Include Core, Analytics, Features, Econ, Factor via Models, Portfolio, Statements, Margin and Valuations behavioral cases as applicable. Use `mise run wasm-test` for a fresh WASM build and tests. Use `mise run wasm-test-built` only for unchanged artifacts. Check equal inputs, outputs, missing values and typed failures in both hosts. |
| W · public surface and restoration | Update Rust documentation and argument names, schema registration, PyO3 and `__all__`, docstring stubs, WASM annotations and facade JSDoc, parity ledger, examples and generated surfaces in the same change. Run `mise run gen-write` **before** generated checks after any wire, generator, binding or facade change. Inspect the entire generated diff. Run `mise run rust-doc`, `mise run python-lint`, `mise run wasm-doc`, `mise run wasm-test --doctest` and the affected H checks. Include `finstack-quant-py/tests/test_runtime_docs.py`, `tests/parity/test_parity_ledger.py`, affected behavioral parity tests, facade and schema round trips, rejected malformed payloads and changed notebooks. |
| B · performance | Use `mise run rust-bench-crate -- finstack-quant-features features_hot_paths --save-baseline before` on the baseline and `--baseline before` on the candidate. Repeat for relevant existing pairs in the table below. Match hardware, profile, sizes, seeds, thread count and sample settings. Report dispersion, peak memory and algorithmic counts alongside timing. Investigate material regressions against the same workload before accepting the change. |

| Package suffix | Existing benchmark targets and focus |
| --- | --- |
| `core` | `stats_operations`, `linalg_operations`, `solver_operations` for ordinary and extreme cases, fallback frequency and allocation |
| `features` | `features_hot_paths`, `features_scaling` for grouping, missing data, regression and branching |
| `analytics` | `analytics_hot_paths` for reports, drawdowns, percentiles, rolling and factor fits |
| `econ` | `econ` for multiple responses, diagnostic reuse, filtering and bootstrap |
| `factor` | `factor_model` for exposure reductions and repeated covariance calculations |
| `models` | `mc_hot_paths` for paired simulation, QR and path generation |

Add a narrow owner case where the named benchmark does not exercise the changed calculation. For timing-sensitive host paths build Python in release mode and compare the same WASM profile. Never trade away the independent numerical acceptance case for throughput. Record inconclusive measurements as such.

**Test policy.** Check exact masks, row identities, order, counts, zero versus unavailable, branches, seeds and specified bitwise vectors. For numerical outputs use an independent value and documented absolute, relative or ULP bounds appropriate to the conditioning and units. Include adjacent floats, subnormals, ties, constant inputs, signed values, permutations, rescaling, cancellation, rank cutoffs and a genuinely unrepresentable request. Check identities before rounding. Compare serialized and live behavior and protect historical cutoffs by perturbing future observations. Record any intended output change against its witness and decision. Never regenerate an expected value solely from the changed implementation.

**Removal check.** Re-run the calculation search from 01 across all workspace packages and both host trees. Review each surviving local implementation against the ownership table. Confirm the removed Factor dependency, the Features solver dependency if no other uses remain, old fast regression paths, duplicated tails and QR loops, Asian private RNG, obsolete methods, schemas, declarations and examples are gone. Search snake_case and camelCase and inspect generated surfaces. Keep historical decisions and review plans as historical evidence. Update the index, dependency map and affected references. Report actual file and line deltas, remaining specialized implementations and their reasons.

**Delivery and rollback.** Before committing an implementation slice run `mise run slice-gate` after regeneration when applicable. Resume a failed stage with `mise run slice-gate --from <stage>` after correction. For an uncommitted batch use scoped checks, then `mise run all` once at the end. Use `mise run all --full` when the nightly tier is required. If a comparison fails, narrow it to the first changed operation and correct or withdraw that slice and any dependent change in reverse order. Keep Rust, host APIs, generated files and tests together. Preserve unrelated work. No compatibility shim or silent fallback.

**Accept when** every capability has a searchable owner, every elimination has a verified replacement, retained variants have explicit distinguishing tests, all identified numerical cases have independent evidence, and public cuts pass restoration, parity and example checks. Record the final revision, packages and commands run, benchmark comparison, outstanding limitations and any unqualified policy changes. Do not mark a source-only finding or an unrun check as verified.
