# ECON-025 · Monthly releases and quarterly nowcasts

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

Supply `nowcast` in [the quarterly specification](../../../../finstack-quant/econ/src/forecast/engine.rs)
to estimate pending economic observations. Each [bridge equation](../../../../finstack-quant/econ/src/forecast/nowcast.rs)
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

Rebuild forecasts at prior cutoffs. Match first publications known at
the present cutoff across all pending components. Estimate their joint
sample covariance from these aligned errors. Observed cells have zero
variance. Below `min_errors` (minimum two), retain available point
estimates and report unavailable uncertainty. The [conditional path](26-conditional-paths.md)
requires both means and covariance for its pending quarters.
