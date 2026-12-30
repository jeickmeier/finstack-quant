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

## Indexed batches

`generate_batch` takes a seeded `sample`, a positive `replications` count
and a `chunk_size` in the range one through that count. The source
replicate is the first index. Each subsequent path takes the next unsigned
32-bit index, with no wrap and no shared random state. Each path runs the
same generator as `generate_sample`. The structural generator solves its
common policy once and starts a new state for every path. Native Rayon
jobs and serial WASM collect in ascending index order. A request must pass
the full design work and memory checks multiplied by the number of paths,
including scratch, burn-in, masks and latent variables. Smaller chunks
bound concurrent scheduling while the complete result stays in memory.

The outcome at each index has either a complete sample or a numerical
error. No invalid path is silently skipped, replaced or retried. The
failure count covers every missing sample. Invalid inputs, shared design
errors and aggregate resource violations invalidate the entire request.
There is no statistical aggregation or automatic inference on the survivors.

For seed 18446744073709551615, the independent NumPy PCG64 calculation
above gives these first normal pairs using the indicated SplitMix64
selectors. Use a 1e−13 absolute tolerance. The last two exercise the
upper end of the allowed index range.

| Replicate | Selector | First | Second |
| ---: | ---: | ---: | ---: |
| 1234567 | 6457827717110365317 | −2.544124294232863 | −0.36245517382735193 |
| 1234568 | 15093210361607215122 | −1.0881197815209869 | 1.5417047569067535 |
| 1234569 | 5098216270453709442 | 1.1188575611885438 | 0.041180715488093586 |
| 4294967294 | 1121634878891211298 | 1.5136716465530204 | −0.5623636877815633 |
| 4294967295 | 8336509955162079680 | −0.00953344528803417 | −0.4216051823934165 |

The first three paths with one horizon, zero mean and a policy-effect
standard deviation of 1e308 overflow only on index 1234567. The remaining
two outputs are finite. This control tests retention and ordering when
the first observation fails.

### Prespecified interval coverage experiment

Use 2,000 independent indexed paths at seed 20261230, starting with
replicate zero, in chunks of 64. Each path has 32 independent standard
normal regressors and 32 independent standard normal disturbances.
Generate the OLS outcome with intercept 1 and slope 0.5. Fit the regular
linear estimator with an intercept, classical covariance and 95%
pointwise intervals. Require every replicate and every interval to be
available. A failed fit or missing bound fails the experiment.

The Gaussian regression t pivot has 30 residual degrees of freedom
conditional on the design. For each coefficient the exact binomial
coverage count must lie in [1872, 1926], inclusive. The two-sided
Bonferroni family error budget is 1% across both coefficients. R 4.6.1
gives these integer endpoints from
`qbinom(c(0.0025, 0.9975), 2000, 0.95)`. Nominal Monte Carlo standard
error of the coverage proportion is approximately 0.00487.

### Wild cluster randomization controls

Use a separate family of 2,000 indexed Gaussian samples, seed 20261231
and five independent observations per path from the HAC generator with
zero serial correlation. Assign each observation a distinct cluster and
use a constant-only restricted pilot at zero. All 32 sign vectors have
equal probability under the null. Conditional on absolute observations
the largest absolute studentized mean occurs when all signs agree.
It has multiplicity two, apart from zero-probability ties. The inclusive
p-value is then 2/32. At a pointwise level of 0.9375 these are exactly the
two rejected configurations. Require every draw to succeed. The single
99% central acceptance range from
`qbinom(c(0.005, 0.995), 2000, 0.9375)` is [1846, 1902].

For the [eight-observation control](2026-12-29-inference.md) the same
offline NumPy 2.5.5 PCG64 and R 4.6.1 offset regressions with 8,000 raw
words in four-column row order give the following counts. Store the 8,000
integer codes one per line and read them with `scan` before reshaping to
avoid R's command-line length limit. Seed 42 applies to each 2,000-draw
schedule. Every null reuses the same schedule.

| Pilot | Multipliers | 0 | 1 | 1.5 | 1.7 | 2 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Restricted | Signs | 250 | 250 | 1751 | 958 | 250 |
| Unrestricted | Signs | 0 | 215 | 1501 | 1219 | 215 |
| Restricted | Webb | 88 | 70 | 1686 | 954 | 110 |
| Unrestricted | Webb | 51 | 243 | 1611 | 1061 | 256 |

For a restricted constant-only test at zero with responses (−1, 1, 1)
in distinct ascending groups, zero-based draw 1 uses signs (+1, −1, −1).
The resulting constant pseudo-response has no resolved CR1 error.
The test fails with the draw index and omits no observations or draws.

### Independent fixed-seed counts

For a separate stream and inference check, NumPy 2.5.5 generated each
study's normal coordinates offline. At each integer path index from zero
through 1999 the SplitMix64 selector comes from these unsigned 64-bit
operations, with additions and products reduced modulo 2⁶⁴.

```text
z = index + 0x9e3779b97f4a7c15
z = (z XOR (z >> 30)) * 0xbf58476d1ce4e5b9
z = (z XOR (z >> 27)) * 0x94d049bb133111eb
selector = z XOR (z >> 31)
```

The NumPy initialization above uses the study seed in place of 2⁶⁴−1.
For each regression, 32 complex pairs supply the predictors in the real
coordinates and independent disturbances in the imaginary coordinates.
R 4.6.1 applied `confint(lm(y ~ x), level=0.95)` to the corresponding
Gaussian outcomes. Its intervals included 1 for the intercept 1,880 times
and 0.5 for the slope 1,924 times. For each sign experiment, take the
first five real and imaginary coordinates in interleaved order. Exactly
1,864 paths contained both signs. The Rust checks require these exact
counts in addition to the prespecified binomial ranges.
