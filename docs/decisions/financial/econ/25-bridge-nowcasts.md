# ECON-025 · Monthly releases and quarterly nowcasts

**Decision status** — Accepted 2026-12-29. The owner approved the method as
built. Acceptance does not cover calibration: in the replay below the nominal
80% bands covered between 6 and 10 of 11 outcomes, fewest when no current
month was available. [Inventory and evidence scope](README.md).

## Choice and scope

Use [`nowcast`](../../../../finstack-quant/econ/src/forecast/nowcast/bridge.rs)
to estimate pending economic observations. Each bridge equation
uses one monthly indicator. This exposes which releases moved an estimate,
at the cost of fitting separate small regressions. A released quarterly
value takes precedence. See [bridge equations](../../../REFERENCES.md#econ-forecast).

## Inputs and estimation

Assign each observation to a fiscal quarter and month 1, 2 or 3 before
submission. Reconstruct the latest visible values by publication day.
Aggregate visible months as a flow sum, last available level, or weighted
average with positive weights normalized over those months (equal by
default). For levels 3, 6 and 9 these give 18, 9 and 6. A partial subtotal
is a predictor of a full quarter. If growth is requested, compare aggregates
for the same month positions in adjacent quarters, using `current/prior − 1`
with a positive prior.

Use the first available lag of the quarterly target from lags one and two.
Regress the quarterly target on a constant, that lag and the indicator.
With no visible month the equation uses only the constant and lag. Match
historical quarters by the same cutoff offset in days from fiscal close,
lag and month positions. Keep labels published by the training cutoff
that were unknown at the simulated historical cutoff. Require at least
`min_history` eligible rows (minimum four). Take the median of available
equation forecasts. Retain the observation masks, input IDs and reasons
when an equation cannot contribute.

## Updates and uncertainty

With `previous_cutoff`, compare the earlier estimate with levels after
revisions, new observations and refitting in that order. Hold the old
training cutoff through the news step. A changed month mask can change
which historical equation applies. Adjacent differences telescope to
the total change. Missing intermediate values leave a reason.

Condition uncertainty on the information used by today's point estimate.
For each pending component, keep the equations with a value in
`rows[].equations`, together with each equation's month mask and target
lag. Refit them at the same offset from each historical close. Ignore
extra historical months and fresher target lags. Use only values available
by that historical cutoff. A growth predictor needs the corresponding
prior-quarter positions too. If any contributing equation cannot be
reconstructed, exclude that entire historical block.

Score each pending estimate against the first publication if it was unknown
at the simulated cutoff and available by today's cutoff. Keep all the
components aligned across one or two pending quarters. Estimate their
joint sample covariance from these errors with divisor `errors − 1`.
Observed cells have zero variance and covariance. The last quarter of each
candidate block appears in `error_periods` or `excluded_error_periods`.
Each entry in `attempts` identifies the quarter, reconstructed cutoff,
collected first-release IDs, status and reason. Historical cutoff, outcome,
mask, lag and insufficient-history exclusions count against support.
A numerical failure or a factor fit that reaches its iteration limit
withholds covariance even if the remaining dates meet the minimum.
Dependent simulated paths require identified covariance.
Below `min_errors` (minimum two), retain the point estimates, report the
support shortfall and withhold the covariance. The
[conditional path](26-conditional-paths.md) requires both means and
covariance for its pending quarters.

## Synthetic replay

The [independent R calculation](../../../../finstack-quant/econ/tests/reference/bridge.R)
uses Juniper output at horizon zero. The first 52 quarters through 2022
supply development history. At each subsequent close through 2025 Q3,
vary which current feeds arrive. The lag-two case also delays the most
recent quarterly release and measures only the current output equation.
A joint two-quarter forecast would also need support for the prior quarter.
Fit with expanding history and score
the first release using a diagnostic band of point ± 1.28155 standard
deviations. The comparison holds the point forecast fixed and estimates
calendar-slot uncertainty using whichever predictors were available on
each historical date. Widths are in percentage points of quarterly growth.

| Visible months | Target lag | Replay | Prior errors | Covered | Below | Above | Mean width |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1, 2 | 1 | Both | 39–49 | 10/11 | 1 | 0 | 1.37 |
| 1 | 1 | Matched | 39–49 | 10/11 | 0 | 1 | 1.49 |
| 1 | 1 | Calendar | 39–49 | 10/11 | 0 | 1 | 1.37 |
| None | 1 | Matched | 39–49 | 7/11 | 1 | 3 | 4.19 |
| None | 1 | Calendar | 39–49 | 3/11 | 3 | 5 | 1.37 |
| None | 2 | Matched | 37–47 | 6/11 | 2 | 3 | 4.22 |
| None | 2 | Calendar | 38–48 | 2/11 | 2 | 7 | 1.38 |

Each row uses the same 11 distinct decision dates. With six prior errors
required, each row withheld 0/11 bands. The expanding fits share history
and independence across dates is unverified. These synthetic results show
sensitivity to missing information. Coverage in both lag-only cases falls
below the nominal 80%, so this example cannot establish calibration.
