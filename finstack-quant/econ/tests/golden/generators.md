# Economic sample generators

Stage 13.4 · D166–D168 and E104 · [Rust integration tests](../shared/generators.rs)

## Request and replay

`generate_sample` accepts a design, a positive number of retained observations,
an optional burn-in, a source and an optional Boolean mask. Each row of fixed
input contains the independent standard-normal coordinates for one step. The
source is independent of subsequent economic shock transformations. Retaining
the design and the returned innovations is sufficient to replay the complete
path. Apply the same mask to reproduce the observed sample.

```json
{
  "design": {
    "family": "cross",
    "parameters": {"beta": [1, 0.5], "outcome": {"kind": "ols"}}
  },
  "observations": 2,
  "source": {"kind": "fixed", "innovations": [[2, 0], [-2, 1]]}
}
```

The columns are y and x1. The two rows are [2, 2] and [1, −2]. The first
coefficient is the intercept. Mask rows correspond to retained dates and
columns follow the returned names. False hides an entry. True cannot reveal
an intrinsically missing observation. Latent truth vectors precede trimming
and masking. Multicolumn paths are flattened by row.

A seeded request replaces the source with
`{"kind":"seeded","seed":"18446744073709551615","replicate":1234567}`.
The seed is a canonical unsigned decimal string. Core PCG64 takes the
SplitMix64 stream selector for the supplied replicate. Draws proceed in
row order including burn-in, using the cosine coordinate of a reflected
Box–Muller pair then the cached sine. The procedure uses one indexed
replicate per call, with no thinning or rejection sampling. Errors invalidate
that replicate. Neither thread count nor scheduling changes its stream.

For the maximum 64-bit seed, the following independent NumPy 2.5.5 calculation
uses the [published SplitMix64 control](../../../core/src/math/random/tests.rs)
for path 1234567. Setting the raw initial state bypasses NumPy's distinct
seed expansion. The first three coordinates are −2.544124294232863,
−0.36245517382735193 and 0.10599935216400727. The absolute tolerance of
1e−13 allows for elementary-function rounding.

```python
import numpy as np

rng = np.random.PCG64(0)
inc = 2 * 6457827717110365317 + 1
state = rng.state
state["state"] = {"state": 2**64 - 1 + inc, "inc": inc}
rng.state = state
rng.advance(1)
u = np.random.Generator(rng).random((2, 2))
pairs = np.sqrt(-2 * np.log1p(-u[:, 0])) * np.exp(2j * np.pi * u[:, 1])
print(pairs)
```

## Catalogue crosswalk

The [cross-section guide](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/data/dgp_cross_sectional.md)
uses fifteen microeconomic designs. Select `family: cross` and supply an
intercept-first coefficient vector and an outcome kind. With p slopes, the
first p draws give the predictors and draw p + 1 gives the outcome error.
Output columns start with y, x1 through xp. These designs have zero burn-in.

| Outcome kind | Additional draws, observations and truths |
| --- | --- |
| ols, hc, quantile | Unit Gaussian errors for OLS. HC and conditional quantiles use scale 0.5 + absolute x1. The latter subtracts the chosen Gaussian quantile before scaling. |
| cluster | Append a common normal. Each block uses its first row's common normal. The final column is the zero-based cluster. |
| iv | Append excluded instrument coordinates. The original x1 draw becomes the first-stage disturbance. Nonzero direct slopes deliberately violate exclusion. The same design supplies GMM studies and reports the population instrument moments. |
| logit, probit | Compare the error's normal CDF to the binary probability. The conditional sample average marginal effects (`ame`) and population averages (`population_ame`) include the intercept coordinate. |
| ordered, multinomial | Ordered uses the Gaussian latent level and finite cutpoints. Multinomial uses one Gaussian-to-Gumbel transform per alternative, starting at draw p + 1, with zero systematic utility for the baseline. Both use zero-based labels. |
| poisson, negative_binomial | Inverse count CDF at the normal probability. The negative binomial size is at least 0.5 and its mean is the exponential of the index. |
| tobit, truncated, heckman | Censoring replaces low values with the floor. Truncation hides low outcomes and preserves the latent frame. Selection appends an excluded predictor and a second error coordinate, and returns the exclusion and selection indicator. |
| discontinuity | The last column indicates whether x1 reaches the cutoff. The effect is additive and the untreated path is retained. |

| Family | Design and coordinate order |
| --- | --- |
| propensity | Predictors, assignment error, outcome disturbance. Assignment slopes control overlap. Truth includes both potential outcomes, propensity and the constant ATT. |
| hac | One innovation per date, zero initial error and exact long-run and stationary variance. |
| panel | Entity-major balanced rows, zero-based entities and one-based dates. The coordinates are x, unit effect, date effect and serial innovation. Each unit uses its first effect draw. Date effects come from the first unit. Lagged outcomes and errors start at zero. |
| staggered | Same coordinate order. Explicit one-based adoption dates, zero for never treated, path by entity and event date. A pretrend slope changes only pre-adoption outcomes. ATT averages over treated observations. |
| time | [ARIMA, trends, spectral and unit-root pairs, state space, ARDL, NARDL, PMG, MIDAS, volatility and regime switching](generators_time.md). |
| vector | [VAR, non-Gaussian and heteroskedastic shocks, nonfundamental SVARMA, VECM, cointegrating regression, panel VAR, local projection instruments and state dependence](generators_vector.md). |
| factors | Dynamic, mixed-frequency, quantile, factor-augmented and distributed-lag systems. Factor innovations precede series innovations. The transition and rectangular impact support companion forms, permanent shocks and persistent common components. |
| multivariate_garch | Standard normal coordinates in return order. A lower triangular factor imposes constant correlation, with own GARCH(1,1) variances initialized at their unconditional values. |
| structural | Standard policy shocks followed by one measurement coordinate per observable. The first date is a transition from supplied initial deviations. A linear trend starts at zero. |
| policy_effects | One response path per row. Independent normals in horizon order drive a Gaussian AR(1) about the supplied mean effects. The first horizon starts with the stated marginal standard deviation. |

The [time-series](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/data/dgp_time_series.md)
and [multivariate](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/data/dgp_multivariate.md)
catalogues are mapped by economic design. The fixed Rust, Python and WASM
contracts use the same coordinates. They do not reproduce Julia's random streams.

## Independent controls

Base R 4.6.1 gives the following distribution targets.

```r
dlogis(0)
dnorm(0)
integrate(function(x) dnorm(x)*dlogis(x), -Inf, Inf, rel.tol=1e-13)$value
dnorm(0)/sqrt(2)
integrate(function(x) 5*dnorm(x)*dlogis(1+5*x), -Inf, Inf, rel.tol=1e-13)$value
qlogis(pnorm(9,lower.tail=FALSE),lower.tail=FALSE)
plogis(15)
qpois(pnorm(1), lambda = 1)
qnbinom(pnorm(1), size = 2, mu = 1)
qt(pnorm(1), df = 5) * sqrt(3/5)
qt(0.95, df = 5) * sqrt(3/5)
```

The two binary derivatives at zero are 0.25 and 0.3989422804014327.
The respective population averages over Gaussian regressors are
0.20662096414190706 and 0.28209479177387814. With intercept one and slope
five, the logit population average is 0.36909568549197463. The quadrature
controls allow 1e−13 absolute error.
At nine standard deviations the normal probability corresponds to log odds
43.62814911333211. Scores 43 and 44 produce opposite binary outcomes even
when direct evaluation would round both probabilities to one.
A logit score of 15 gives propensity 0.999999694097773. Both count quantiles
are two. The unit-variance Student values are 0.8601946967691531 and
1.5608497583442285. The absolute tolerance is 2e−8 for inverse Student
tails and 1e−14 for normal and logistic controls.

The IV case has independent unit instruments. A direct coefficient of 0.5
on the second instrument gives moments [0, 0.5]. Its fitted first regressor
is four and the outcome is 4.5. For adoption at date two with pretrend
slope 0.5 and effects two and four, the first untreated value is −0.5
and the ATT is three. A serial coefficient of 0.5 and unit innovation
variance give long-run variance four.

The mixed-frequency case uses calendar months starting at one, counting
burn-in. Every third date after five complete monthly observations uses
weights [1, 2, 3, 2, 1]. Monthly values two through six yield 36 at the
sixth date. Both the complete monthly signal and the quarterly aggregate
remain available before masking. Quantile targets are conditional monthly
levels. Common-only quarterly aggregates use the same weights.

The structural benchmark has persistence 0.5 and unit impact. Innovations
two then zero give levels two then one. A trend of two and final measurement
noise −0.5 yield a final observation of 2.5. With adjacent correlation −1
the first policy draw alternates sign, giving [2, −1, 4] about [0, 1, 2].
