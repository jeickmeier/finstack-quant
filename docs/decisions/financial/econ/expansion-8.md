# Econ expansion 8 · Conditional risk and Bayesian forecasts

**Decision status** — Draft. Numerical checks use synthetic data. Business
use requires separate held-out evidence at the intended sampling frequency.

## Conditional covariance

Supply aligned, consecutive simple decimal returns. Each forecast matrix
covers one future period in squared return units, without annualization.
For example, the third monthly matrix describes month three alone.

The [marginal fit](../../../../finstack-quant/econ/src/volatility.rs)
uses a fixed initial variance from the training second moment about zero
or the sample mean. In [GJR-GARCH](https://doi.org/10.1111/j.1540-6261.1993.tb05128.x)
the next variance is
`ω + βh + (α + γ I[e < 0])e²`, where e is the current residual.
Both sign-specific loadings must be nonnegative. Symmetric, unit-variance
Gaussian or Student t shocks give persistence `β + α + γ/2 < 1`.

The [correlation fit](../../../../finstack-quant/econ/src/correlation.rs)
uses [Engle's scalar DCC](https://doi.org/10.1198/073500102288618487).
With standardized innovations z, initialize Q at the training average M of
`zz′`. Update `Q(next) = (1 − a − b)M + a zz′ + b Q`, with nonnegative
weights and `a + b < 1`. Constant correlation fixes both coefficients at zero.
Normalize Q to unit diagonal and scale by the marginal standard deviations.
The second stage uses Gaussian quasi-likelihood. Fits use deterministic
starts and can reach local optima. Reject numerically singular matrices.

### Feasible likelihood checks

For GJR, fit both deterministic starts on the interior and on each face
where a subset of the two shock slopes and the variance lag are zero.
For DCC, compare the interior with the zero-lag fit and constant correlation.
Accept a candidate only after independently probing its physical weights.
GJR uses half of each sign-specific slope and the full lag coefficient.
DCC uses its two correlation weights. Check each weight against unused
stationarity slack and transfer mass between pairs at fixed persistence.
Probe the variance intercept additively in units of the initial variance.
Reject gains above 2 × 10⁻¹² in average log likelihood for feasible moves
of up to 10⁻⁶. Withhold Hessian uncertainty at active constraints.
These local checks cannot establish global optimality.

The first covariance is analytic. Later periods average simulated conditional
covariances with parameters held fixed and require Gaussian margins.
Each path uses its own PCG stream so extending the horizon preserves earlier draws.
Core `path_stream` selects the stream. Streams numbered directly by path are
correlated and make the average less precise than independent paths.
For a trailing holdout, score each one-step forecast before updating the
state. Compare average marginal QLIKE and joint Gaussian negative log
scores against rolling historical, EWMA and Ledoit–Wolf covariance.
Lower scores are better. The joint score assumes a Gaussian reference
density even when individual 95% coverage checks use Student t margins.

## Bayesian VAR

Use the [VAR](06-var.md) lag order and consecutive series conventions.
The [Bayesian estimator](../../../../finstack-quant/econ/src/bayesian.rs)
uses a [conjugate matrix-normal inverse-Wishart prior](https://bank-of-england.github.io/bvar/methods/bvar_framework/).
With k series, innovation covariance Σ has prior degrees of freedom k + 2
and scale `diag(s²)`. Supply s in series units or estimate it from each
training AR(1) with intercept using residual RMS. Specify each first own-lag
prior mean explicitly. Other means are zero. Conditional on Σ, lag l of
series j has coefficient covariance `Σ × (λ / (s[j] × l^decay))²`.
The intercept uses `10000 × Σ`. Choose λ by training log evidence.

An augmented QR update gives posterior parameters. Each path draws Σ,
coefficients conditional on Σ and subsequent innovations. Parameters
come from one stream and each path's innovations from its own, selected
by `path_stream` as for DCC. Report unstable draws and include
them in all summaries. Long-horizon averages can be sensitive to explosive
paths. P10 and P90 are pointwise bounds conditional on the selected prior.
The optional joint holdout log score subtracts training log evidence from
combined log evidence with scales and λ frozen. Higher scores are better.

### Which means are supported

Let d be posterior inverse-Wishart degrees of freedom minus k plus one.
Each diagonal innovation variance has an inverse-chi-square marginal
with d degrees of freedom. Integrating it out gives each coefficient
and innovation a shifted or scaled Student t marginal. An absolute
[moment of order h exists only for h below d](https://www.stat.umn.edu/geyer/f14/5101/notes/n1.pdf#page=209).
The h-step path is a polynomial of degree at most h in coefficients
and shocks. Hölder's inequality bounds each product by marginal moments
of its degree, including when factors share the same variance draw.
Thus h below d is sufficient for the predictive mean.

For a scalar AR(1) through the origin with a nonzero last observation,
the conditional mean contains the slope to power h times that observation.
When h reaches d the predictive mean cannot be finite. For general systems
the same cutoff is conservative. Return null mean cells for those horizons
with one reason per horizon in `forecast_unavailable`, distinguishing
nonexistence from lack of verification. Retain quantiles, simulated paths,
stability counts, coverage and log scores.

## Reproduction

Run the independent R scripts from the repository root with
`Rscript --vanilla`. [correlation.R](../../../../finstack-quant/econ/tests/reference/correlation.R)
uses simplex optimization and a bivariate density check at absolute
tolerance 1e−5. [bayesian.R](../../../../finstack-quant/econ/tests/reference/bayesian.R)
uses sequential Student t scores and rank-one updates at 2e−10.
The Bayesian simulation check compares 2,048 seeded draws with analytical
posterior moments and first-period interval coverage within five Monte
Carlo standard errors. Changing holdout values must leave forecasts intact.
Two more checks repeat simulations of 100,000 paths over 20 (Bayesian VAR)
and 40 (DCC) seeds and count how many 95% intervals miss the analytic value.

The [GJR reference](../../../../finstack-quant/econ/tests/golden/volatility.py)
uses SciPy SLSQP on 24 decimal returns and checks the old improving
positive-slope move. The constrained result has log likelihood 89.501180265
and next variance 0.000050690667, with zero variance lag and negative-shock
slope. The Rust and host checks allow absolute errors of 10⁻⁹ and 10⁻¹⁰,
respectively, for the two quantities.

The Bayesian reference integrates inverse-scale moments independently.
For one series and posterior df 4, seeds 1 and 2 each retain three means
over six projected periods. For two series and posterior df 10, the first
eight periods retain both means. The longer four-market rotation history
supports both one- and two-step forecasts depending on release timing.
