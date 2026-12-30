# Econ expansion 2 · Investment signals, announcements and predictability

**Decision status** — Draft. Synthetic checks qualify the calculations.
Investment use requires a separate replay on held-out market data.

## Security selection and asset rotation

[`evaluate_signals`](../../../../finstack-quant/econ/src/signal_evaluation.rs)
uses a common integer period grid. Supply the investable universe and
characteristics as they were observed at decision t. Choose a comparable
index for security selection or cash for asset rotation. For delay d and
horizon h, compound simple decimal total returns separately for each asset
and the benchmark over t+d+1 through t+d+h. Subtract the benchmark return
from the asset return. This difference can be below −1.

Use returns and terminal events published by the scoring cutoff. Include
recovery or delisting proceeds in the terminal return, then reinvest in cash
for the rest of the window. A total loss exhausts the position. A missing
terminal observation leaves the outcome unresolved. Report exits before
entry separately from realized losses.

Use the [existing signal conventions](32-finance.md#regression-and-signal-research)
for tie-preserving buckets, matched correlations and equal-date
[Fama–MacBeth](https://www.journals.uchicago.edu/doi/10.1086/260061) estimates.
Supply controls as additional numeric columns and omit one reference level
per categorical control. A common benchmark shifts the intercept but leaves
same-date slopes unchanged on identical rows. Compound the benchmark
once per horizon, delay and decision. Retain the missing reason on that
same key. Each security still follows its own exit and reinvestment path.
On the original expanded panel, each issuer study has 10,060 security
windows and 48 distinct benchmark calculations.

### Calendar inference for overlapping returns

A Bartlett window ending at h−1 gives the smallest weights to the longest
overlapping lags. The [seed-7 audit](../../../../finstack-quant/econ/tests/reference/signal_audit.py)
simulates four assets with independent 1% monthly Gaussian returns, fixed
ranks, two buckets, 240 decisions and a zero benchmark. At a nominal 5%,
the h−1 rule rejected 26 and 76 of 512 null spreads over 1 and 12 months.
An AR(1) plug-in Bartlett bandwidth gave 26 and 67. A studentized
moving-block bootstrap with 399 draws on the common-date spreads gave
21 and 19. The selected Parzen method rejected 17 and 18. This
deterministic, positive semidefinite estimate handles calendar gaps and joint coefficient covariance without
Monte Carlo noise. The small audit is separate from the held-out checks.

For D distinct eligible decision dates and holding length h, set the kernel
width to max(4h, 2⌈D^(1/3)⌉). The reported bandwidth is width minus one.
Use the existing [Parzen kernel](../../../../finstack-quant/econ/src/series/correlogram.rs)
on absolute calendar distance divided by width. For each statistic and
delay retain n usable dates, with weight matrix W. Set d to the mean
of all n² entries of W. With centered rows X the covariance of the mean
is X′WX / (n²(1−d)). The denominator corrects the mean removal under
independence. Use the approximate Student reference with 1/d − 1 degrees of
freedom. This finite-sample rule is an empirical calibration. Its reference
law is approximate under serial dependence.

Report disjoint holding windows by greedily accepting the first available
start after each retained holding interval. Require at least 16 such windows,
more retained observations than the bandwidth, and at least six effective
date blocks (1/d) for automatic inference. Sparse Juniper samples therefore
keep descriptive means and an explicit withholding reason. Direct
`signal_study` and `fama_macbeth` retain the requested Bartlett bandwidth and
normal reference with the same window-count and bandwidth support checks.
Samples can differ by horizon, control availability and delay. Account for
multiple comparisons separately before interpreting the strongest signal.

The [independent R checks](../../../../finstack-quant/econ/tests/reference/signal_evaluation.R)
use 240 dates and verify the mean, standard error and Student probability
against dense matrix calculations. Run the script with `--slow` for 2,000
trials per design, seeds 75001–75005. Across 64 null checks (four horizons,
four statistics, independent shocks, date gaps, two-period delays and
AR(1) shocks with persistence 0.35), every trial returned inference.
Rejections ranged from 71 to 117 per 2,000 within the simultaneous 99%
Bonferroni binomial envelope [65,139]. A planted 0.0015 monthly return
slope gave 1,959–1,996 rejections. The Rust slow test uses separate PCG
streams from seed 75006. Use held-out data for other dependence patterns,
changing ranks and trading effects.

## Financial announcements

[`event_study`](../../../../finstack-quant/econ/src/returns/events.rs) follows the
[market model](https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html).
Map each announcement to its first affected trading session, moving
after-close news to the following session. Fit the issuer's daily return
on a constant and the market return using the specified number of sessions
before the event window and gap. Sum observed minus fitted returns over
the inclusive window. Each complete event receives equal weight.

The mean uses two-way CR1 by issuer and announcement session, with
Student t degrees of freedom equal to the smaller cluster count minus one.
Carry the absolute scales of training and event returns through market-model
coefficient sensitivities and the daily cumulative abnormal return sum.
Withhold the mean test when the clustered error cannot be distinguished
from numerical error. Sparse covariance can leave only the point estimate. Overlaps
within an issuer are flagged and retained. Distinct announcements may
share market shocks even on different dates. Other concurrent news limits
causal interpretation.

## Persistent predictors

[`predictive`](../../../../finstack-quant/econ/src/returns/predictive.rs)
pairs N additive one-period returns with N+1 frozen predictor snapshots.
Use consecutive periods, with each return known at the next close. Supply
log returns when the sum should represent cumulative log growth.

For the [IVX joint test](https://doi.org/10.1016/j.jeconom.2022.10.009)
start z at zero and update z(t) = (1 − N^−0.95) z(t−1) + Δx(t).
Instrument the centered h-period sums of lagged predictors with z at
the origin. The covariance uses h-period instrument sums, one-step OLS
errors, through-origin predictor AR(1) residuals and a Bartlett correction
through floor(N^(1/3)). The joint chi-squared test assumes homoskedastic
return innovations. Strong endogeneity can distort size in small samples.

The multi-period IVX regressor includes levels observed after the origin.
For live forecasts, fit direct OLS of forward sums on origin levels,
using only outcomes complete by each decision. Compare against the expanding
mean of those same outcomes. Out-of-sample R² is one minus the ratio of
squared error sums. Recenter training outcomes on the first sum before
averaging. For benchmark residual e with absolute error bound d, propagate
d(2|e| + d) to the squared loss. A perfect or numerically unresolved
benchmark leaves the ratio undefined. Preserve the dated forecasts.

The [independent return checks](../../../../finstack-quant/econ/tests/reference/returns.R)
use [ivx 2.0.0](https://kvasilopoulos.r-universe.dev/ivx/doc/ivx.html)
at horizons 1, 3, 6 and 12 and base R for the event and forecasting examples.
