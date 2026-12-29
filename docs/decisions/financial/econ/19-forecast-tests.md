# ECON-019 · Named forecast calibration and predictive accuracy

**Decision status** — Accepted 2026-12-29. The owner approved the record as
built, including tests at one verified reporting depth and suppression of
unknown or mixed depths.

**Implementation** — [Forecast evaluation](../../../../finstack-quant/econ/src/evaluation/forecast.rs),
[scoring](../../../../finstack-quant/econ/src/evaluation/scoring.rs) and
[calendar lag products](../../../../finstack-quant/econ/src/series/correlogram.rs).

## Common sample

Declare two or more distinct model names in comparison order. Join each
attempt to a [scheduled comparison](23-forecast-replay.md) by `schedule_id`.
Each comparison has one decision day and one information cutoff. Original
issue days can differ. Restrict scoring to decisions through `as_of`.
Within each issuer, target, horizon, scenario, slot, cohort and post-close
flag, use the latest complete decision and cutoff for each target period.
An incomplete update leaves the previous complete set eligible. Never
assemble a complete set from different decisions.

Apply one release policy to every model. `first` selects the initial
publication and `latest` (default) the last revision visible on the inclusive
scoring day. Both use the original forecast. Preserve the initial and
selected release IDs, source positions and reasons for exclusion. Keep
conditional paths separate from the accuracy assessment of the base case.

Report bias as forecast minus actual, MAE and RMSE in target units, and empirical
interval coverage on the subset with bounds. For each ordered pair i < j report
mean loss of i minus loss of j. Negative values favor i. Relative improvement
is its negative divided by the mean loss of j, absent for a zero denominator.
The default loss is absolute error. Squared error comparisons use squared units.

## Fiscal timing and reporting depth

For each issuer, origin and target ordinals must agree with strictly increasing
physical fiscal ends. The decision follows the preceding known period end.
For a forward forecast it falls on or before `origin_end`. A post-close
nowcast retains the closed period as its origin. Use
`issued ≤ cutoff < decision` and score only against unpublished targets
at the decision. This applies across any consecutive integer fiscal ordinal grid.

Keep fiscal horizon `h = period − origin` separate from observable reporting
depth `d = period − base_period`. The caller selects the most recent
published target period at issue and retains its release ID. For a Q4
forecast issued during Q3 with Q2 just reported, h is one and d is two.
The January budget in the borrower example has d equal to five at the
September review. Use the original issue day of external guidance, the
cutoff for fitted models and seasonal rules, and retain the seasonal
input's publication date separately. A blend takes the largest depth
of its positive-weight components, or unknown if any lacks support.

An external forecast supplies `steps`, `base_period` and `base_id` to
establish depth. Check the arithmetic and the release's issuer, target,
period and publication day against the frozen issue. A count alone
does not verify depth. The provider remains responsible for reporting
the available information set faithfully. These checks cannot establish
whether the history is complete or how a proprietary forecast was made.
Changing the scoring vintage never updates frozen evidence.

## Inference

Require positive fiscal horizon, one common verified depth across
all matched forecasts in the test and more matched origins than d.
Report that depth as `tested_depth`. Unknown or mixed depth, nowcasts
and post-close decisions retain descriptive results and a reason for
suppression. Apply the same depth and timing rules to each
[cohort and quantile comparison](28-forecast-distributions.md), with
balanced, compatible fiscal dates and blocks covering at least d periods.

Regress actual on an intercept and the forecast for each model. Test intercept
zero and slope one jointly using a two-degree-of-freedom Wald test. Center
the restrictions for numerical stability. Use the Newey–West sandwich without
prewhitening or finite-sample adjustment. Compare paired loss differences using
a two-sided Diebold–Mariano test. Both calculations use Bartlett weights
`1 − lag/d` through lag d − 1. Measure lags in consecutive integer fiscal ordinals. Sum exact calendar pairs with
the full sample divisor, reporting lag support. Gaps stay on the calendar.
Using reporting depth to bound overlap is a modeling assumption.
Longer serial dependence may invalidate these tests.

For consecutive dates multiply the paired statistic by
`sqrt((n − d)(n − d + 1))/n` and use Student t with n − 1 degrees of freedom.
For gaps report the uncorrected asymptotic normal test. The calendar rule
assumes the supplied dates adequately represent the forecast process.
The reported tests are individual comparisons without multiplicity correction.
For nested forecast models a different reference law may be appropriate.

Keep scores when a test lacks support. Examples include a constant forecast,
no residual variation, a singular calibration covariance, n ≤ d or zero
long-run variance of paired losses. Inspect the per-test reason.

## Validation

The [R cases](../../../../finstack-quant/econ/tests/golden/forecast_inference.R)
use the [published reference conventions](../../../REFERENCES.md#econ-forecast-tests)
for consecutive origins and a separate dense calendar kernel for gapped dates.
Direct numerical tests preserve the depth-one reference independently of
issue-time eligibility. [Dated comparisons](../../../../finstack-quant/econ/tests/forecast/forecast_inference.rs)
use next-day releases with depth two or three. The
[monthly simulation](../../../../finstack-quant/econ/tests/applied_coverage.rs)
checks equal expected loss and calibration with overlapping innovations.
