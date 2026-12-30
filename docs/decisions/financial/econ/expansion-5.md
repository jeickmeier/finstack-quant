# Econ expansion 5 · Local projections

**Decision status** — Draft, acceptance pending.

## Estimand

[`local_projection` and `panel_projection`](../../../../finstack-quant/econ/src/projection.rs)
fit a [Jordà projection](https://doi.org/10.1257/0002828053828518) at each
requested horizon h. Regress y(t+h) on the shock at t, predetermined
controls, and the requested number of lags of both y and the shock.
For cumulative effects, supply increments. The dependent variable becomes
their sum from t through t+h inclusive. A slope measures outcome units per
shock unit. For rates supplied as decimals, multiply the slope by 0.01 to
express the response to a 100 bp surprise.

The caller must freeze inputs at their historical availability dates.
If states are supplied, fit separate equations by the state at t−1,
including separate intercepts, control slopes and issuer effects. A missing
lag, endpoint or required intermediate increment excludes that origin.
The panel absorbs issuer effects on each retained sample, pruning singleton
issuers. Short panels with lagged outcomes can have substantial within bias.
The reported sample contains the original zero-based shock-row indices.

## Identification and uncertainty

Treat responses as conditional associations unless the shock design
justifies a causal interpretation. The identification field records the
caller's assumption. An optional single excluded instrument requests
[2SLS](03-instruments.md). Validity requires exogeneity, relevance and
exclusion. The HAC Anderson–Rubin test of zero uses the instrument slope in
the reduced form for y. A first-stage Wald statistic below 10 or unavailable
suppresses conventional IV bands, except for a perfect first-stage fit.
This heuristic cannot certify strong identification.

Check identification again after deleting each shock date from the
retained regression. This [cluster influence diagnostic](https://arxiv.org/abs/2205.03288)
preserves the original lag, state and lead construction. For panels, delete
the date across all issuers, prune new singletons and reabsorb issuer
effects. Require conditional rank and a resolved instrument moment in every
deletion. For a scalar regression with only an intercept, the centered
cross product after deleting i is the full cross product less
n/(n−1) × (xᵢ−x̄)(zᵢ−z̄), where z = x in OLS. This identity avoids a
quadratic loop. For the other designs, withhold inference above one billion
date × row × squared design-width units of deletion work per response.

Keep the original slope and row IDs when deleting one date destroys
identification. Withhold the Wald and Anderson–Rubin tests, standard error
and bands with an explanation. Before reporting a joint band, require
the same support on the intersection of issuer-date origins across horizons
within each state. Failure on the intersection alone leaves marginal
inference intact.

For issuer panels, [sum influence scores by date](https://doi.org/10.1162/003465398557825)
before computing [Bartlett HAC](17-correlogram.md) with lag max(h, bandwidth).
The IV influence uses the reduced-form coefficient weights divided by the
first-stage instrument slope and multiplied by structural residuals. Use
a normal critical value for pointwise intervals. Inference requires a long,
weakly dependent history and a suitable bandwidth. Unresolved variation
leaves the point estimate visible without an interval.
Bound the numerical error of each product of coefficient weight and
residual using the same source scales as [linear regression](../../../../finstack-quant/econ/src/regression/covariance.rs).
Accumulate these bounds by date before applying the Bartlett variance
bound. This catches zero slope scores even when other residuals vary.

Optional simultaneous bands use the same [circular date blocks](30-performance-tests.md)
for every horizon and state. Missing origin dates contribute zero influence.
Resample standardized influence scores, sum within each draw, then take
the maximum absolute statistic across the family. Use rank ceil(level ×
(draws + 1)) for the common critical value. A block must exceed the largest
horizon and span at most half the retained calendar. Any unsupported member
withholds the family band.

## Evidence

The [base R 4.6.1 reference](../../../../finstack-quant/econ/tests/reference/projection.R)
uses QR, explicit issuer dummies and a dense calendar kernel. At impact,
the single-series slope is −0.48601187 with HAC standard error 0.28839892.
With two issuers the slope is −0.36833225 with standard error 0.29348979.
The Rust tests compare unrounded results within 1e−10 times max(1, |reference|)
and cover cumulative responses, weak instruments, gaps and state timing.
A 128-stream simulation checks responses of 1.25, −0.5 and zero over 240
dates per stream. The 95% pointwise and joint coverage checks allow four
Monte Carlo standard errors under this synthetic design.

The slow qualification fixes 2,000 independent histories of 1,200 dates
per design, PCG seeds 904040 (OLS) and 904041 (IV), and streams 0–1999.
Generate independent standard normal innovations z, v and e. The shock x
is z for OLS and 0.8z + 0.6v for IV with instrument z. Set the outcome
to 1.25x(t) − 0.5x(t−1) + e(t). Use an intercept and no lags, horizons
0, 1 and 2, minimum bandwidth 1 and 399 joint draws of length-four blocks
with seed 61100 + stream. Require inference in every trial. For each of
the six marginal and two family coverage counts, the exact binomial
acceptance range is 1,867–1,930 inclusive at 95% nominal coverage and 99%
simultaneous confidence using Bonferroni tails.

| Synthetic design | Available | Impact covered | One period | Two periods | All three in joint band |
| --- | ---: | ---: | ---: | ---: | ---: |
| OLS | 2,000 | 1,887 | 1,900 | 1,903 | 1,908 |
| IV | 2,000 | 1,914 | 1,896 | 1,896 | 1,910 |

These checks cover the prespecified synthetic designs. Real exposure
histories still need independent validation of support and identification.

Both specifications return `ProjectionFit`. The shared
`projection_fit.schema.json` publishes the local result first and the
panel result second. The [IV solve](../../../../finstack-quant/econ/src/causal/iv.rs)
shares rank checks, first-stage fit and structural errors with ordinary
IV. Projections compute their own date-based covariance.
