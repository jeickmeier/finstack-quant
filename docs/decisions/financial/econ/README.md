# Econometrics methodology inventory

**Audit date and source revision** — 2026-12-13 for the estimator inventory,
2026-12-14 for borrower forecasting. Both use the working tree based on
`d7dd2bd6edf08c017a87ffff64dd4aa8576b40e3`, including the
[Econ Rust sources](../../../../finstack-quant/econ/src/). Each record
links its owning entry points. Shared numerical primitives remain in
[Core](../../../../finstack-quant/core/src/math/).

**Decision status** — These records are drafts under
[ADR 0026](../governance/0026-methodology-decisions-and-inventory.md).
Each gives the proposed rationale for the specified scope. Acceptance is
pending, except for [004](04-adoption.md), [019](19-forecast-tests.md) and
[025](25-bridge-nowcasts.md), which the owner accepted on 2026-12-29.

**Implementation status** — Observed in the public Rust paths below.
The [component contracts](../../../CONTRACTS.md#econometric-inputs-and-results)
describe data exchange. The records describe the calculation selected by
each call. The [time-series case map](../../../../finstack-quant/econ/tests/reference/2026-12-29-stage9.md)
adds method notes for the December 29 extensions. Their numerical controls
do not imply approval of a methodology decision.

**Validation status** — Evidence located. The table distinguishes hand
examples and algebraic checks from fixtures based on other implementations.
The records describe test inputs and tolerances. They do not certify an
executed suite, cross-host agreement, general statistical coverage or
agreement with another package. See the [open comparisons](FOLLOW_UPS.md)
and [method references](../../../REFERENCES.md#econometrics).

## Algorithm inventory

| Entry point | Choice and scope | Decision | Evidence located |
|---|---|---|---|
| `linear` | OLS or positive analytic weights, explicit intercept, classical, HC0–HC3 or one-way and two-way CR0/CR1 | [ECON-001](01-linear.md) | [Hand HC0 and provisional R weighted QR](../../../../finstack-quant/econ/tests/regression/linear.rs) |
| `linear` diagnostics | Whitened leverage and Cook’s distance | [ECON-001](01-linear.md) | [Deletion and R diagnostics](../../../../finstack-quant/econ/tests/regression/linear.rs) |
| `logit`, `predict_logit` | Pooled binary logit, optional ridge on slopes and held-out probabilities | [ECON-018](18-logit.md) | [Grouped odds, inverse information and independent R fits](../../../../finstack-quant/econ/tests/regression/logit.rs) |
| `evaluate_forecasts` | Scheduled common-sample calibration and pairwise loss tests | [ECON-019](19-forecast-tests.md) | [R regressions and forecast tests](../../../../finstack-quant/econ/tests/forecast/forecast_inference.rs) |
| `linear`, `fixed_effects`, `panel_dependence` | Two-way clustered errors and cross-sectional residual dependence | [ECON-020](20-dependence.md) | [R sandwich](../../../../finstack-quant/econ/tests/golden/two_way.R) and [plm comparisons](../../../../finstack-quant/econ/tests/panel/dependence.rs) |
| `quantile`, `predict_quantile`, `robust`, `predict_robust` | Conditional quantiles, Huber regression and shared pairs bootstrap | [ECON-021](21-resistant-regression.md) | [R quantreg](../../../../finstack-quant/econ/tests/golden/quantile.R), [MASS](../../../../finstack-quant/econ/tests/golden/robust.R) and [simulations](../../../../finstack-quant/econ/tests/applied_coverage.rs) |
| `pca`, `project_pca`, `reconstruct_pca` | Static factors and training-scale projection | [ECON-022](22-pca.md) | [R prcomp](../../../../finstack-quant/econ/tests/golden/pca.R) |
| `predict`, `coefficient_table` | Conditional means with pointwise intervals for ordinary or weighted fits, coefficient tables for any supported linear fit | [ECON-001](01-linear.md) | [R prediction, HC0 quadratic form and nullable exports](../../../../finstack-quant/econ/tests/regression/linear.rs) |
| `fixed_effects` | Entity or entity and date effects, recursive singleton removal, classical, entity-clustered or two-way errors | [ECON-002](02-panel.md) | [Explicit indicators and R comparison](../../../../finstack-quant/econ/tests/panel/panel.rs) |
| `iv` | Cross-sectional or `spec.panel` two-stage least squares with one endogenous treatment, projected regressors, structural residuals and first-stage relevance | [ECON-003](03-instruments.md) | [Orthogonal contrasts and panel examples](../../../../finstack-quant/econ/tests/causal/iv.rs) |
| `anderson_rubin` | One imposed effect, classical F or robust Wald chi-square | [ECON-003](03-instruments.md) | [Weak and unidentified first stage](../../../../finstack-quant/econ/tests/causal/iv.rs) |
| `gmm` | Linear moments, identity, two-stage or two-step weighting, robust covariance | [ECON-011](11-gmm.md) | [Exact identification and R overidentification example](../../../../finstack-quant/econ/tests/causal/gmm.rs) |
| `did` | Never-treated comparison, cohort-time and event-time contrasts, joint entity covariance | [ECON-004](04-adoption.md) | [Hand paths and R case-weight derivatives](../../../../finstack-quant/econ/tests/causal/did.rs) |
| `rd` | Sharp or fuzzy local line, quadratic pilot, conventional and bias-corrected inference | [ECON-005](05-discontinuity.md) | [R and Python comparisons](../../../../finstack-quant/econ/tests/causal/rd.rs) |
| `select_lags` | Common-window VAR scores for AIC, Hannan–Quinn and BIC | [ECON-012](12-lag-selection.md) | [Hand variances and determinant](../../../../finstack-quant/econ/tests/series/var.rs) |
| `var` | Common lags, recursive forecasts, ordered responses, variance shares, historical contributions and exclusion tests | [ECON-006](06-var.md) | [Constructed lag systems](../../../../finstack-quant/econ/tests/series/var.rs) |
| `arima` | Nonseasonal conditional sum of squares, optional AR order selection, forecasts in levels | [ECON-016](16-arima.md) | [Hand forecasts and R fits](../../../../finstack-quant/econ/tests/series/arima.rs) |
| `correlogram` | Exact lag moments, partial correlations, Ljung–Box and HAC | [ECON-017](17-correlogram.md) | [R lag comparisons and direct kernel matrices](../../../../finstack-quant/econ/tests/series/correlogram.rs) |
| `metric_test`, `sharpe_test` | Custom statistic with paired circular blocks, paired Sharpe contrast with HAC | [ECON-030](30-performance-tests.md) | [Seeded samples](../../../../finstack-quant/econ/tests/series/metric.rs) and [dense moment covariance](../../../../finstack-quant/econ/tests/series/sharpe.rs) |
| Financial research | Joint metric tests, strategy selection, HAC and Wald tests, frozen hedge studies, signal decay, volatility and tail-risk calibration | [ECON-032](32-finance.md) | [Qualification designs](../../../../finstack-quant/econ/tests/golden/finance.md), [reference comparisons and simulations](../../../../finstack-quant/econ/tests/qualification.rs) |
| `adf`, `hurst`, `mean_reversion` | Fixed-lag unit-root test, increment scaling and AR(1) half-life | [ECON-031](31-persistence.md) | [statsmodels comparisons](../../../../finstack-quant/econ/tests/series/adf.rs) and [exact AR coefficients](../../../../finstack-quant/econ/tests/series/reversion.rs) |
| `kalman` | Supplied parameters, missing observations, filtering, smoothing and forecasting | [ECON-007](07-kalman.md) | [Joint conditioning](../../../../finstack-quant/econ/tests/series/state_space.rs) |
| `leontief` | National accounts, demand, price, household closure, extraction and sector linkages | [ECON-008](08-accounts.md) | [Analytic sector tables](../../../../finstack-quant/econ/tests/macro_econ/input_output.rs) |
| `balance` | Nonnegative RAS or sign-preserving GRAS with fixed margins | [ECON-014](14-balance.md) | [Constructed signed and rectangular tables](../../../../finstack-quant/econ/tests/macro_econ/balance.rs) |
| `decompose` | Additive or multiplicative polar paths on two national tables | [ECON-015](15-decomposition.md) | [Hand changes and reordered sectors](../../../../finstack-quant/econ/tests/macro_econ/balance.rs) |
| `equilibrium` | Stable linear system with current and lagged levels, supplied shocks | [ECON-009](09-equilibrium.md) | [Hand solutions and R matrix solves](../../../../finstack-quant/econ/tests/macro_econ/structural.rs) |
| `bellman` | Stationary finite states and actions, discounted value or policy iteration | [ECON-013](13-bellman.md) | [Exhaustive policies and R values](../../../../finstack-quant/econ/tests/macro_econ/bellman.rs) |
| `transform`, `inverse_transform` | Single-series codes 1–7 and level anchors | [ECON-010](10-transforms.md) | [Definitions and round trips](../../../../finstack-quant/econ/tests/series/transform.rs) |

The [repeated-sample study](../../../../finstack-quant/econ/tests/coverage.rs)
checks bias, reported standard errors and interval coverage on synthetic
panel IV, adoption and discontinuity designs. These examples address
sampling behavior on the specified populations. They cannot establish
the identifying assumptions for a research dataset.

## Quarterly borrower forecasts

The [quarterly case](../../../../finstack-quant/econ/README.md#quarterly-borrower-forecasts)
uses a single fiscal calendar. The table maps the promoted forecasting kernels and
related methods to the Rust modules behind the [eight public calls](../../../CONTRACTS.md#dated-forecasts).
Each record is a draft. The evidence column locates comparisons, without
implying that a gate passed or a business acceptance threshold was met.

| Entry point or selection | Choice and scope | Decision | Evidence located |
| --- | --- | --- | --- |
| Vintage workflow | Dated release snapshots, named guidance and seasonal benchmark | [ECON-023](23-forecast-replay.md) | [Juniper kernel tests](../../../../finstack-quant/econ/tests/forecast/kernels.rs) and [synthetic fixture](../../../../finstack-quant/econ/examples/quarterly_borrower.json) |
| `ardl`, `predict_ardl` | Distributed lags, common-sample BIC and recursive predictions | [ECON-024](24-dynamic-regression.md) | [ARDL regression](../../../../finstack-quant/econ/src/forecast/ardl.rs) and [R lagged regressions](../../../../finstack-quant/econ/tests/reference/ardl.R) |
| `nowcast` | Quarterly bridges with monthly release masks and aligned errors | [ECON-025](25-bridge-nowcasts.md) | [Monthly aggregation, news and covariance](../../../../finstack-quant/econ/src/forecast/nowcast/bridge.rs) |
| `conditional_var` | Joint quarterly path and hard or noisy driver restrictions | [ECON-026](26-conditional-paths.md) | [Scenario conditioning](../../../../finstack-quant/econ/src/forecast/scenarios.rs) and [dense R conditioning](../../../../finstack-quant/econ/tests/golden/conditional.R) |
| Historical `pooled`, `within` | Sector interactions, retained issuer intercepts and peer comparisons | [ECON-027](27-panel-forecasts.md) | Historical explicit indicators, entry and exit |
| `simulate_ardl`, `evaluate_forecasts` | Shared-innovation predictive paths, pinball and interval scores, cohort comparisons | [ECON-028](28-forecast-distributions.md) | [Gaussian variance and narrow-interval control](../../../../finstack-quant/econ/src/forecast/simulation.rs) and [kernel tests](../../../../finstack-quant/econ/tests/forecast/kernels.rs) |
| `combine_forecasts`, `explain_forecast` | Equal, inverse-MSE and constrained least-squares combinations, empirical mixtures and frozen reruns | [ECON-029](29-forecast-attribution.md) | [Matched losses](../../../../finstack-quant/econ/src/forecast/combination.rs) and [signed changes](../../../../finstack-quant/econ/src/forecast/attribution.rs) |

## Investment research expansion

The [Juniper study](../../../../finstack-quant/econ/examples/investment/README.md)
joins forecasts to subsequent credit and investment outcomes. These method
records describe the estimator conventions and their numerical checks.
The [verification record](../../../../finstack-quant/econ/tests/reference/INVESTMENT.md)
links each review item to its controls and reports measured costs.
Business qualification requires independent held-out data.

1. [Ordered validation, regularization, model comparison and recalibration](expansion-1.md)
2. [Investment signals, announcement studies and return predictability](expansion-2.md)
3. [Issuer forecasts, structural breaks and panel dynamics](expansion-3.md)
4. [Borrower migration and competing facility exits](expansion-4.md)
5. [Local projections and shock transmission](expansion-5.md)
6. [Mixed-frequency factors and release attribution](expansion-6.md)
7. [Regime estimation, dynamic exposures and error correction](expansion-7.md)
8. [Conditional covariance and Bayesian forecasts](expansion-8.md)

## Shared conventions

Observations follow the supplied row order unless a method constructs a
time index. Row indices are zero-based input positions. Stable source
identifiers can also link observations across reordered archives. Confidence
levels are fractions strictly between zero and one. Intervals are
pointwise unless labelled simultaneous. In numerical thresholds ε denotes binary64 machine epsilon.
All methods require finite present values. State-space measurements and
dated sample cells accept explicit missing observations. A missing forecast
and a failed model attempt have separate diagnostics. A rejected calculation
has no implicit alternative estimator.
