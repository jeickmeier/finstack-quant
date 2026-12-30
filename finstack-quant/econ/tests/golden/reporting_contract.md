# Report families and shared result contracts

The 19 model tags in [ReportModel](../../src/reporting/types.rs) describe
which evidence a report needs. A level is a fraction of one. The selected
level does not imply that each term has an interval. Inspect the band type,
endpoints and warnings. Term ordering changes the displayed columns of a
retained design along with its coefficient rows.

| Family | Required evidence and interpretation |
| --- | --- |
| [Linear and logit](reporting.md) | Supply the fit, the original outcome and predictors, and any linear weights. The report verifies the sample and can evaluate conditional means on new predictor rows. |
| [IV and fixed effects](reporting.md#fixed-effects-and-structural-iv) | Supply the original estimation request. Instruments, observed treatment and absorbed effects have different roles. No extrapolation to new panels. |
| [Count, censored and choice](reporting.md#additional-model-reports) | Supply the full estimation specification. The report invokes the estimator with that specification. |
| [Robust and quantile](reporting.md#additional-model-reports) | Use a fitted model and optional new rows. A stored percentile interval retains its original coverage. |
| [ARIMA and GARCH](reporting.md#additional-model-reports) | Distinguish forecast levels, conditional variance and innovation units. |
| [ARDL and SARIMA](reporting_series.md) | Distributed lags condition on the selected order and supplied drivers. Recursive means have no bands. Seasonal prediction limits condition on fitted parameters. |
| [Kalman and linear state](reporting_states.md) | Fixed measurement equations give forecasts in measurement units. Retain the calendar positions of missing observations. |
| [Regime and PCA](reporting_states.md) | State-specific estimates and component loadings are point estimates. No coefficient uncertainty is inferred from the scores. |
| [VAR and BVAR](reporting.md#classical-var) | Use the original ordered variables. A new credible level requires adequate posterior draws. |

## Consistency review

| Boundary | Production owner and checks |
| --- | --- |
| Failures | Econ uses [Core Result and Error](../../../core/src/error/types.rs). The [report dispatcher](../../src/reporting/estimates.rs) preserves typed failures when adding context. Forecast exclusion reasons and unavailable nowcasts stay local to their scheduling logic. |
| Metadata | [Core ResultsMeta](../../../core/src/config.rs) records valuation settings such as money rounding and FX policy. A statistical fit has no such policy. Its replication settings record the estimator, sample and uncertainty choices. |
| Least squares | [Linear estimation](../../src/regression/linear.rs) and [sample checks](../../src/reporting/regressions.rs) use the same [Core solver](../../../core/src/math/stats/ols.rs). The [small-signal and weight controls](reporting.md#weak-signal-and-extreme-analytic-weights) guard against cancellation and overflow. |
| Covariance | [Regression prediction](../../src/regression/report.rs) and [forecast paths](../../src/forecast/simulation.rs) consume the normalized covariance used by [Core validation](../../../core/src/math/linalg/factor.rs). Deterministic axes have zero rows and columns. The innovation condition number requires a positive-definite block. |
| Tables | [Both exports](../../src/reporting/tables.rs) validate the full report. [Core TableEnvelope](../../../core/src/table.rs) carries the long layout, source and roles. Equation and term identify dimensions, step identifies the index and level, band and simultaneous describe coverage. Counts must fit signed 64-bit columns. |
| Hosts | Python uses the common Arrow protocol, DataFrame conversions and plot accessor. WASM consumes the same validated records through `reportTable` and `reportPredictionTable`. The [format controls](report_presentation.md) distinguish display rounding from the numeric cells used by charts. |

### Shared numerical routines

- [Count](../../src/limited/counts.rs) and [censored](../../src/limited/censor.rs)
  likelihoods use [Core softplus](../../../core/src/math/special_functions/logistic.rs).
  The [optimizer](../../src/optimize.rs) propagates checked errors from the
  initial evaluation, finite differences and line searches. A trial outside
  the model domain returns infinite cost so the search can shorten the step.
- [Regression design](../../src/regression/design.rs), [projections](../../src/projections/common.rs)
  and [seasonal filters](../../src/seasonal_arima/filter.rs) use
  [Core scaled_dot](../../../core/src/math/summation.rs). Callers select the
  exact coefficient block or active lag window before evaluation. The
  [seasonal forecast](../seasonal_arima.rs) and [simulation smoother](../posterior.rs)
  controls include finite predictions whose individual products overflow.
- [VAR](../../src/series/var.rs), [ARIMA](../../src/series/arima.rs),
  [error correction](../../src/correction.rs) and
  [scenario forecasts](../../src/forecast/scenarios.rs) use `scaled_dot_pairs`
  to include intercepts, trends and shocks in the same sum as lag products.
  The [nowcast bridge](../../src/forecast/nowcast/bridge.rs) pairs the fitted
  coefficients with the intercept and exactly the predictors available at
  the decision date.
- [Markov transitions](../../src/markov/filter.rs),
  [panel choice](../../src/panel_choice/estimation.rs) and
  [model evidence](../../src/structural/estimation/evidence.rs) share
  [Core log sums](../../../core/src/math/summation.rs) with the
  [two-factor tree](../../../models/src/trees/two_factor_rates_credit/calibration.rs).
  Negative infinity represents zero mass. A NaN propagates. Estimators that
  require finite evidence still reject an all-zero likelihood.
- [Kalman gains](../../src/series/state_space.rs) and the
  [innovation condition number](../../src/linear_states/inference.rs) use
  [Core covariance normalization](../../../core/src/math/linalg/factor.rs).
  The smoother can condition on an independent subset of state coordinates.
  A proper observation update still requires full rank on the observed axes.
  See the [sensor controls](linear_states.md).

## Verification on 2026-12-30

This check extends the earlier [archive and release study](2026-12-30-replay.md).
The earlier study's hashes refer to the files at that revision.
The counts below describe the local reporting build.

- The Econ crate ran 1,613 tests successfully with five skipped by the
  standard test profile. Core's table checks and the deterministic-axis
  covariance test passed.
- The Python Econ, chart, runtime documentation, wire proof and parity
  selection passed 1,801 tests. All 22 Econ notebooks ran successfully.
  The [chart index](../../../../finstack-quant-py/finstack_quant/reporting/README.md#chart-index)
  links the corresponding charts to the notebooks that draw them.
- The Econ facade passed 387 Node tests. Replaying the full facade export
  through [Python](host_check.py) matched 2,305 calls over 279 operations
  under the existing comparison rules. The largest absolute difference
  across those calls was 6.70552e-8.
- [Archive exchange](archive_exchange.py) reproduced all 15 records
  across all six directed pairs of Rust, Python and WASM with and without
  compression. The maximum absolute difference was zero. The three
  [publication producers](publication.md) yielded identical PNG bytes for
  both the interval figure and the difference figure through the common
  Python renderer.

These checks exercise Quant's own hosts. The upstream Julia view inventory
in [exhibits](exhibits.md) also includes methods that need explicit labelled
series or a different renderer.
