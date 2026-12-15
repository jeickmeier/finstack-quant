# ECON-028 · Predictive distributions and downside accuracy

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Direct and simulated forecasts

Select `quantile` for [direct predictions](../../../../finstack-quant/econ/src/forecast/direct.rs)
for one issuer at each decision offset and horizon. Fit the 0.1, 0.5 and 0.9
[conditional quantiles](21-resistant-regression.md) against observed
predictors. Match their current release lags at historical cutoffs. When
the cutoff is the prior quarter's first filing, align past cutoffs to
each prior filing. Otherwise preserve the day offset from fiscal close.
Keep the decision delay relative to each cutoff and require mature labels
that were unknown at those decisions. A crossed
prediction keeps the median and suppresses the interval endpoints.
The fitter's scale-aware tolerance defines a crossing. A smaller inversion
is reported as a tie at the median. Each forecast row has one scoreable
`point`. Set `point.crossed` before dropping both crossed endpoints, and
carry that record unchanged into archives and evaluation. The separate
`distribution` contains simulation diagnostics only.
The optional pairs bootstrap concerns coefficients. Group codes, when
supplied, follow the fiscal calendar before row selection.

Use `simulation` for `dynamic` and `pooled` to propagate uncertainty in
future drivers and borrower innovations with fixed coefficients. The
[path sampler](../../../../finstack-quant/econ/src/forecast/simulation.rs)
uses separate seeded PCG streams for Gaussian draws from the
[joint macro path](26-conditional-paths.md) and for residual dates.
Use the symmetric square root of the correlation matrix and rescale the
output by each driver's standard deviation. This keeps the seeded shocks
in calendar and driver order when two conditional variances are nearly
tied. Coordinates fixed by an exact restriction receive zero shock.
This assumes future macro and borrower shocks are independent. Historical
correlations can flag concern but cannot establish independence.

Center residuals on the union of dates in complete four-quarter blocks.
Sample overlapping contiguous blocks with replacement, using the same
dates across aligned columns and trimming the final block as needed.
Propagate through the missing quarters. Require at least two draws.
Keep failed draws in the counts and suppress incomplete simulation
summaries. Report type 7 interpolated percentiles and the fraction
strictly below zero. Set `retain_draws` to keep simulated outcomes in
replication order. These percentiles describe future outcomes. The
[ordinary regression intervals](01-linear.md) describe conditional means.

The sampler's Gaussian check uses `X ~ N(0,4)`, `Y = 0.5X + e` with
independent unit-variance normal e. The variance of `0.5X + Y` is 5.
The check compares P10 and central coverage to 10% and 80% over 120
replications, with a deliberately narrow interval as a negative control.
The Monte Carlo bounds apply to that synthetic design only.

## Scoring

On the [matched point sample](19-forecast-tests.md),
[score](../../../../finstack-quant/econ/src/evaluation/scoring.rs) only the levels
each model supplies. With observation y, quantile q and probability
τ, let `u = y − q`. Pinball loss is `u × (τ − 1[u < 0])`. A P10 of $6m
against $4m has loss $1.8m and one strict breach. Report the count below,
ties and the fraction at or below. For a noncrossing central 80% interval
`[l,h]` report inclusive coverage, width and the mean of
`h − l + 10 × max(l − y, 0) + 10 × max(y − h, 0)`. Preserve denominators
and crossing counts. A raw external inversion counts once per matched
row even when two adjacent pairs invert or the marker is also present.
External marginal scores use every supplied level. Omitted endpoints make
no contribution. A separately supplied `lower` and `upper` pair determines
point interval coverage independently of the decile score. See [scoring references](../../../REFERENCES.md#econ-forecast).

## Comparing borrowers

Per-model cohort coverage pools observations where supplied. For
[paired cohort comparisons](../../../../finstack-quant/econ/src/evaluation/cohorts.rs)
retain common dates for the models offering the same probability. A
point-only comparator contributes no percentile. Average paired losses
within issuer, then give each issuer equal weight. Group only comparable
targets and scales. The optional 95% percentile interval resamples
contiguous fiscal periods with all issuers together. Require a positive
ordinary horizon, balanced support, aligned fiscal closing dates, a
single verified depth across the matched predictions and block length at
least as large as that depth. At least two blocks' worth of dates must be available and every
date must belong to a valid block. Otherwise keep descriptive results
and the reason. A short holdout cannot establish tail calibration.
