# Econ expansion 6 · Mixed-frequency factors and release news

**Decision status** — Draft, acceptance pending.

## Information available at a decision

[`dynamic_factor`](../../../../finstack-quant/econ/src/factors/model.rs) selects
the latest publication of each series and month available by the inclusive
cutoff. Publication dates are days since 1970-01-01. Fiscal quarter q spans
monthly ordinals 3q, 3q + 1 and 3q + 2. Enter quarterly observations at
the closing month, regardless of publication day. Missing cells stay on
the grid. The returned source IDs identify the selected vintage.

Fit a separate model at each historical decision. Even the filtered path
uses loadings and scales estimated through the specified cutoff. The
smoothed path also conditions earlier states on later observations in that
vintage. Use the last filtered state for a live signal and the smoothed
states to estimate pending measurements within the vintage.

## Estimation

The [estimator](../../../../finstack-quant/econ/src/factors/em.rs) follows
[Bańbura and Modugno](https://doi.org/10.1002/jae.2306) for incomplete data
and joint release surprises. Independent Gaussian monthly factors have
AR(1) dynamics with unit innovation variance. Initial factors and presample
lags are independent standard normals. Each series loads on the factors
with independent white observation noise at its own frequency.

| Measurement | Monthly factor weights, newest first |
| --- | --- |
| Monthly or quarter-end stock | 1 |
| Quarterly flow | 1, 1, 1 |
| Quarterly average | (1, 1, 1) / 3 |
| Quarter-on-quarter log growth | (1, 2, 3, 2, 1) / 3 |

The growth row approximates a change in the log quarterly average from
monthly log changes. Supply decimal log growth without annualization.

Center and scale on each series' observed cells using the sample standard
deviation. Initialize slopes by monthly PCA with mean filling only for
this step. Quarterly slopes start at zero. EM uses [Kalman smoothing](07-kalman.md)
with lagged factors in the state. Update each loading and residual variance
from the expected regression moments at observed dates. Update each AR
coefficient from consecutive smoothed cross moments divided by lagged
second moments. Limit absolute persistence to 0.999 and set a floor of
1e-8 on standardized measurement variance. Exclude trailing unpublished months from estimation,
then propagate through them for prediction.

Require more monthly indicators than factors and at least two observations
beyond the factor count in every series. Reject rank failures and exhausted
iteration budgets. Convergence concerns the observed standardized likelihood,
with change scaled by one plus its prior magnitude. Report likelihood and
measurement parameters in original units. Different factor orientations
can yield comparable fitted measurements. Compare common components across
vintages before interpreting changes in individual factor scores.

## Nowcasts and attribution

`factor_nowcast` returns a known publication with zero variance. For a pending
measurement, project the smoothed state and add its observation noise to
the projected variance. This variance conditions on fitted parameters.
It excludes estimation error and requires separate checks of historical
coverage under comparable release masks and lags.

[`news`](../../../../finstack-quant/econ/src/factors/updates.rs) changes
previously published values first. Next, compare each new reading with
its conditional expectation after those revisions. Use the joint projection
weight of each surprise given the full new mask. Both steps freeze the
earlier parameters and scaling. Refitting accounts for the remaining
change. The target, series definitions and monthly grid stay fixed.

## Quarterly borrower integration

To supply factor estimates to [quarterly forecasting](23-forecast-replay.md),
set `nowcast.factor` and leave the list of bridge rules empty. List the
monthly indicators and the quarterly drivers with their measurement rules.
Supply the transformed observations directly, including any growth rates.
The replay reads its existing monthly and quarterly archives, using the
decision cutoff, fiscal ordinals and training window. A single fit produces
all pending driver values. Its source IDs and loadings appear in the
decision's `nowcast.factor` record.

With `previous_cutoff`, replay each target over a common monthly grid.
Use one earlier factor fit and the same revision and joint news filters
as `news`. The `update` records the prior, both intermediate levels,
the current value and the three changes in target units. If the prior fit
or attribution cannot be computed, `update_reason` explains why. The
current factor estimates remain independent of this request.

For the borrower path, uncertainty uses historical first-release errors.
Refit at the same offset from each prior close, matching the availability
of every monthly indicator and quarterly target over the pending quarters
and their preceding quarter. Require complete aligned error vectors.
Historical fits compute the necessary smoothed moments without building
the full publication and state report. Inspect `attempts` for the
reconstructed cutoff, first-release IDs and status of each candidate.
A missing release or insufficient prior history reduces support.
An otherwise comparable numerical or convergence failure could select
a biased sample of errors. Withhold joint covariance and dependent
simulation results on any such failure or below `min_errors`, keeping
the current estimates and an actionable reason. The standalone factor model's variance describes a
different quantity and does not replace that missing evidence.

## Numerical evidence

The [R 4.6.1 reference](../../../../finstack-quant/econ/tests/reference/factors.R)
conditions a stacked Gaussian system by dense matrix solves. The
[Rust checks](../../../../finstack-quant/econ/src/factors/tests.rs) compare
against it at absolute tolerance 1e-8. In the 18-month synthetic example,
25 EM updates give a quarterly output estimate of 12.270627716 with
variance 3.697220566. In a separate revision case, two simultaneous
readings contribute 0.037266217 and 0.070401258. Including the earlier
revision and refit moves the estimate from 12.182972401 to 12.269156046.

For Juniper at the 2025 Q3 close, the separate raw-level replay uses
monthly orders, inputs and fixings with quarterly averages of output,
cost and rate, one factor and tolerance 0.001. An 80-update budget supports
50 historical errors. With 24 updates, 19 of those fits reach their
iteration limit. Although the current means are unchanged, this sample
of 31 errors cannot support covariance. The corresponding Python and
WASM tests also check the earlier cutoff on day 20320.

The Juniper replay compares the same 11 quarter closes as the
[bridge benchmark](25-bridge-nowcasts.md), 2023 Q1 through 2025 Q3.
Both predict the first published quarterly output growth. The bridge
uses partial orders growth and lagged output. The factor model uses
orders and input levels converted to changes versus the same month of
the preceding quarter, with quarterly output measured as an average.
Mean absolute errors in percentage points are 0.2852 for the bridge and
0.3169 for the factor model. This small synthetic sample demonstrates a
comparison, with no claim of superiority. Business use requires real
held-out release histories and calibration evidence.
