# ECON-029 · Combining forecasts and explaining changes

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Combining comparable forecasts

Specify at least two distinct models in each [combination](../../../../finstack-quant/econ/src/forecast/combination.rs).
Require a complete set of current values. `equal` gives every model the
same weight without needing past outcomes. `inverse_mse` uses only the
latest complete matched history of earlier decisions with outcomes
published by the present cutoff under the chosen release policy.
Require the entire window (eight decisions by default). For component j
with mean squared error Lⱼ, normalize `1/Lⱼ` to sum to one. If any losses
are exactly zero, split all mass evenly across those components.
The resulting weights reflect marginal past performance and omit
cross-model error covariance.

`granger_ramanathan` takes the same window and jointly minimizes the
mean squared error of the blend over nonnegative weights that sum to
one. This variant has no intercept. The unit sum allows fitting directly
to the paired component errors. A zero error matrix gives equal weights.
Multiple solutions can attain the same objective with collinear errors.
The [independent controls](../../../../finstack-quant/econ/tests/reference/accuracy.md)
include an interior optimum and a binding nonnegativity constraint.

Combination matching groups
archived and newly issued forecasts by issuer, target, unit, scenario,
update slot, fiscal horizon and whether the decision followed period close.
Within that group, retain all attempts for a target period until selecting
the blend's history. A decision after the current cutoff is ineligible.
Prefer the latest complete attempt for the blend's own components, breaking
same-day ties by later cutoff. An incomplete update cannot displace a
complete earlier forecast. If every attempt is incomplete, record the
latest eligible attempt as excluded. Resolve each outcome again at the
current cutoff, including only revisions permitted by the release policy.
Order these period representatives by decision day before applying the
window. Keep immature and older decisions in the exclusion record.

Combine points as `F = Σⱼ wⱼ fⱼ`. A distributional combination requires
simulated `draws` for every component. Assign each of component j's nⱼ
draws mass `wⱼ/nⱼ`. Take the smallest outcome whose cumulative mass
reaches the requested probability. This handles disjoint support without
averaging percentile endpoints. Sum the mass below zero separately.

## Explaining an update

Call [`explain_forecast`](../../../../finstack-quant/econ/src/forecast/attribution.rs)
with the original weighted components and a later decision for the same
target, before first publication. Supply intermediate forecast levels
or [distributed lag projections](24-dynamic-regression.md). For an
internal rerun supply the original `ArdlFit` and its projection inputs.
The original projection must reproduce
the supplied point. A new fit must keep the driver names and order.
Apply revisions, new observations, changes to assumptions or guidance,
then refitting.
Each step contributes the change in level times the original weight.
For continuing members the identity is

`ΔF = Σ w_old (f_new − f_old) + Σ (w_new − w_old) f_new`.

Add entrants' new weighted levels and subtract exits' old weighted levels.
Sequential contributions depend on the stated order. A management update
from $10m to $8m at weight one contributes −$2m to the change.

## Explaining a miss

Keep the original fit, borrower history and weights fixed. Let G be the
rerun using realized drivers, A the first publication and B the revision.
For a fully rerunnable forecast the identity is

`F − B = (F − G) + (G − A) + (A − B)`.

These terms measure driver error, remaining borrower error and revision.
Where G is unavailable, report the weighted first-release error as
unattributed. Keep hindsight calculations out of training and selection.
See [forecasting with realized predictors](../../../REFERENCES.md#econ-explain-forecast).

In the [synthetic fixture](../../../../finstack-quant/econ/examples/quarterly_borrower.json)
prescribed MSEs of 1 and 4 imply shares of 0.8 and 0.2. Applied to $10m
and $6m they give $9.2m, with errors of +$5.2m against $4m and +$6.2m
against $3m. These prescribed weights check the arithmetic only.
