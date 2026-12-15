# ECON-019 · Named forecast calibration and predictive accuracy

**Decision status** — Draft, acceptance pending.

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

## Inference

Regress actual on an intercept and the forecast for each model. Test intercept
zero and slope one jointly using a two-degree-of-freedom Wald test. Center
the restrictions for numerical stability. Use the Newey–West sandwich without
prewhitening or finite-sample adjustment. Compare paired loss differences using
a two-sided Diebold–Mariano test. Both calculations use Bartlett weights
`1 − lag/h` through lag h − 1 for horizon h. Sum exact calendar pairs with
the full sample divisor, reporting lag support. Gaps stay on the calendar.

Measure lags in fiscal ordinals, quarterly by default or monthly for a
monthly study. A zero horizon or post-close slot permits descriptive
scores only. Suppress ordinary horizon-based inference when reported
forecast depth exceeds h, or when depth is missing and first publication
follows period end. Two recursions from Q2 to Q4 at a Q3 review have
depth two and fiscal horizon one. See the separate [cohort and quantile
comparisons](28-forecast-distributions.md) for block inference.

For consecutive dates multiply the paired statistic by
`sqrt((n − h)(n − h + 1))/n` and use Student t with n − 1 degrees of freedom.
For gaps report the uncorrected asymptotic normal test. The calendar rule
assumes the supplied dates adequately represent the forecast process.
The reported tests are individual comparisons without multiplicity correction.
For nested forecast models a different reference law may be appropriate.

Keep scores when a test lacks support. Examples include a constant forecast,
no residual variation, a singular calibration covariance, n ≤ h or zero
long-run variance of paired losses. Inspect the per-test reason.

## Validation

The [R cases](../../../../finstack-quant/econ/tests/golden/forecast_inference.R)
use the [published reference conventions](../../../REFERENCES.md#econ-forecast-tests)
for consecutive origins and a separate dense calendar kernel for gapped dates.
Tests cover direction reversal, holdout releases and common-sample selection.
