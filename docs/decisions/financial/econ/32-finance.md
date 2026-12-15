# ECON-032 · Financial research and backtesting

**Decision status** — Draft, acceptance pending.

**Implementation** — The [Econ API](../../../../finstack-quant/econ/src/lib.rs)
owns both estimators and dated studies. The [worked examples](../../../../finstack-quant/econ/README.md#investment-research)
combine the results with other domains. See the [references](../../../REFERENCES.md#econ-finance)
and the [qualification designs](../../../../finstack-quant/econ/tests/golden/finance.md)
for assumptions and reproducible numerical checks.

## Strategy evaluation

[`joint_metric_test`](../../../../finstack-quant/econ/src/joint.rs) extends the
[paired bootstrap](30-performance-tests.md) to an entire matrix of observations.
Each replication recomputes the full statistic on common circular blocks.
For output j, let s(j) be the sample standard deviation across its bootstrap
estimates. Standardize the estimate minus its null and the centered bootstrap
errors by the same s(j). Take absolute values for a two-sided test or orient
each score toward its alternative for a one-sided test.

The Romano–Wolf stepdown compares the strongest remaining observed score
to bootstrap maxima over that same remaining family. Enforce monotonic
adjusted probabilities in descending order of evidence. Every bootstrap
probability includes ties and adds one to the count and the draw total.
The simultaneous intervals use a common single-step maximum quantile.
They can be more conservative than the stepdown decisions. Changing the
p-value adjustment leaves these bounds unchanged. Holm and Bonferroni
control the family-wise error rate. Benjamini–Hochberg targets the false
discovery rate under independence or suitable positive dependence, and
Benjamini–Yekutieli allows arbitrary dependence.

For [strategy searches](../../../../finstack-quant/econ/src/selection.rs),
include the losing candidates. The deflated Sharpe probability uses a
zero-skill extreme-value threshold, the supplied effective independent
trial count and the dispersion of **per-period** trial Sharpe ratios.
The selected return path contributes its sample Sharpe, skewness and raw
kurtosis. This approximation assumes independent observations and finite
fourth moments. Its upper-tail p-value is the complement of the reported
probability.

White's Reality Check tests the maximum mean improvement in loss over a
benchmark, centering all candidates at zero. Hansen's SPA standardizes by
the stationary-bootstrap standard error, retains the negative means of
clearly inferior candidates and floors the maximum at zero. This scaling
applies to both the observed and resampled maxima. A test that uses the
standard errors only to choose which means to recenter can give different
results when the strategies have different volatilities. Both tests resample
the same periods across all columns, restarting a geometric block with
probability one divided by the specified mean length. Each result tests
the global null that no candidate improves expected loss. Use the joint
metric test for individual strategy claims with multiplicity control.

## Regression and signal research

[HAC](../../../../finstack-quant/econ/src/series/correlogram.rs) sums
contemporaneous coefficient influence products and both orientations
of each lag through the bandwidth. Use symmetric Bartlett or Parzen
weights at lag divided by bandwidth plus one. Only exact date pairs
contribute. Lag zero alone gives HC0. Use the existing Student t convention
for pointwise linear intervals. The [Wald test](../../../../finstack-quant/econ/src/regression/inference.rs)
uses the fitted coefficient order, including any intercept. Test the
quadratic form of Rβ − r with covariance RVR′. Classical fits divide by
the restriction count and use an F reference. Robust fits use an
asymptotic chi-squared reference. Redundant constraints do not identify
the requested test.

Rolling regression dates label the right end of each sample. Overlapping
confidence intervals are pointwise. Use Chow for one prespecified split
and OLS residual CUSUM for a stability diagnostic under independent,
homoskedastic errors. Searching many splits changes the null law.

[Forward returns](../../../../finstack-quant/econ/src/signals/forward.rs)
freeze membership and characteristics at decision t. For delay d and
horizon h compound the decimal total returns ending at t+d+1 through
t+d+h. Require each period to be available by the scoring cutoff.
Keep rows whose outcomes are unknown. Removing them before assigning
quantiles would let future data affect the initial portfolios.

[Signal studies](../../../../finstack-quant/econ/src/signals/study.rs) use the
midpoint of each tied group's percentile range to assign equal-weight
buckets. Missing outcomes invalidate the affected portfolio. Pearson
and average-rank Spearman correlations use matched pairs. Compare delays
at fixed horizon for decay. Fama–MacBeth averages the dated cross-sectional
slopes and intercept with equal weight per estimable date. Each fit needs
more complete securities than coefficients, including the intercept.
Direct studies require a Bartlett bandwidth of at least h − 1. Pointwise
normal inference requires at least 16 disjoint holding windows and more
usable dates than the bandwidth. For benchmark-relative signals,
[`evaluate_signals`](expansion-2.md#calendar-inference-for-overlapping-returns)
uses automatic calendar Parzen inference with a Student approximation. Review support counts
and exclusions before comparing signals or horizons.

## Persistent series and frozen hedges

The [reversion report](../../../../finstack-quant/econ/src/diagnostic.rs)
compares [ADF](31-persistence.md) and KPSS at 90%, 95% or 99% coverage.
Both use the same deterministic terms and their own critical values.
Only ADF rejecting supports stationarity. Only KPSS rejecting supports
nonstationarity. Both rejecting gives conflicting evidence and neither
rejecting is inconclusive. Trend mode omits a fixed equilibrium. Hurst
and overlapping, heteroskedasticity-robust variance ratios describe
increments. Apply Holm across the requested variance-ratio horizons.

The [grid bootstrap](../../../../finstack-quant/econ/src/persistence/interval.rs)
conditions on a nonexplosive AR(1), resamples centered innovations and
inverts equal-tail t tests over persistence between −1 and 1. Map the
accepted hull through the absolute persistence. A hull containing zero
has zero lower half-life. Either unit root makes the upper half-life
unbounded. On very short or discrete histories a resample can have zero
variance. The interval fails explicitly without dropping that resample.
Use this uncertainty alongside the fitted decay rate. For
positive persistence below one, [OU calibration](../../../../finstack-quant/econ/src/persistence/statistics.rs)
matches the exact conditional Gaussian transition. With time step Δ,
speed κ = −log(φ)/Δ and diffusion volatility equals the stationary
standard deviation times √(2κ).

[Engle–Granger](../../../../finstack-quant/econ/src/cointegration.rs)
uses the first security as the dependent series and residual-specific
critical values. Johansen tests accept 2 to 12 series and use a levels
VAR order p and p − 1 lagged differences. For baskets, the spread study
includes an unrestricted constant in the change equations and selects
the leading vector. Compare the estimated subspace when vectors are
identified only up to rotation. Check the reported rank and evidence
for cointegration before treating the proposed combination as stationary.
A spread study freezes training weights, mean and population standard
deviation. The resulting holdout Z-scores use no later estimates.
The holdout report also estimates its own retrospective AR parameters
and stationary standard deviation. Those estimates are conditional on
the selected hedge and do not account for the original search.

## Regimes, volatility and tail forecasts

The [two-state Gaussian model](../../../../finstack-quant/econ/src/fit/regime.rs)
uses deterministic EM starts and likelihood refinement. States are
ordered by variance. Filtered probabilities condition on observations
through each date given the fitted parameters. Smoothed probabilities
condition on the full path. Refit at each origin for a historical decision
because parameters estimated on the full history also use later data.

ARCH LM uses an auxiliary regression of squared residuals on a constant
and lagged squares. Multiply R² by the usable row count less the supplied
first-stage parameter count. The [distribution comparison](../../../../finstack-quant/econ/src/fit/distribution.rs)
fits Gaussian or Student-t margins, restricting t degrees of freedom to
2.01 through 200. It checks the endpoints and refines local maxima
bracketed by the grid. A narrow peak between grid points can be missed.
Each simulated path is refitted before the KS and
Anderson–Darling comparisons. These marginal tests assume independent
observations. For serial volatility, examine standardized residuals.

[GARCH and EGARCH](../../../../finstack-quant/econ/src/volatility.rs)
use a zero or fitted constant mean, with Gaussian or unit-variance t
innovations. The [likelihood optimizer](../../../../finstack-quant/econ/src/optimize.rs)
uses central differences and a bounded Armijo search in transformed
parameters. A fit reports the best converged local optimum from the supplied
deterministic starts. Unresolved information matrices leave standard
errors absent. Forecasts retain the observation frequency. GARCH uses
analytic variance recursion. Multi-step EGARCH simulates innovations
with the requested seed and rejects t shock loadings with divergent
variance expectations.

[Risk replay](../../../../finstack-quant/econ/src/risk/replay.rs) estimates
one-period forecasts from prior data or accepts earlier external issues.
Historical VaR uses R-7 interpolation and ES takes the exact fractional
lower-tail mass. Missing attempts remain visible. A comparison restricted
to successful forecasts can be selective.

[Backtests](../../../../finstack-quant/econ/src/risk/backtest.rs) take signed
outcomes y and quantile q, with ES ≤ q. For confidence c let α = 1 − c
and I = 1 if y < q, otherwise zero. Ties are counted separately.
Kupiec compares the observed hit rate to α. Christoffersen compares
independent hits to a first-order Markov alternative using adjacent dates
only. The joint coverage statistic sums the likelihood ratios when both
are identified. Joint VaR and ES calibration tests the mean of
(α − I, ES − q + I(q − y)/α) using its uncentered Bartlett long-run
second moment. The chi-squared approximations assume continuous outcomes
and enough tail observations. Sparse hits can leave inference unavailable.
