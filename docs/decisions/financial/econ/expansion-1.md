# Econ expansion 1 · Dated validation and forecast comparison

**Decision status** — Draft, acceptance pending. The interval adjustment below
also supplies the stage 3 borrower study.

## Validate before refitting

[`folds`](../../../../finstack-quant/econ/src/regularization.rs) partitions
frozen predictors by [rolling forecast origin](https://otexts.com/fpp3/tscv.html).
For origin t the last eligible training release is t − 1 − gap. Keep
expanding history or the last requested number of calendar periods ending
there. Each outcome must end by its release date. This excludes overlapping
or late outcomes even if the row began inside the training window.
Use one row per issuer and origin. Reserve whole issuers before fitting or
tuning. Validation scores use outcomes visible by `as_of`, with pending rows
identified separately. Repeat the complete selection at each historical
cutoff to evaluate an adaptive model. The final refit can use outcomes
that matured after earlier validation dates.

[`penalized`](../../../../finstack-quant/econ/src/regularization.rs) follows
[Friedman, Hastie and Tibshirani](https://doi.org/10.18637/jss.v033.i01).
For each training window, optionally fill missing predictors with column
means, then center and scale by population standard deviations. Assign
constant columns zero slope. Minimize

    MSE / 2 + λ [ α ‖β‖₁ + (1 − α) ‖β‖₂² / 2 ]

on standardized slopes with a free intercept and unscaled response. The
endpoints α = 0 and 1 give ridge and lasso. Select the smallest equal-date
average validation MSE, choosing larger λ on ties. A single penalty may
skip validation. Retain convergence and optimality diagnostics. Predictions
use the final training means and original-unit slopes. No post-selection
coefficient inference is supplied.

Subtract a training anchor before centering. Treat a predictor as constant
when the rounding intervals for its extrema overlap. For every penalty
and training fold, replay the original-unit model on the training rows
with that fold's imputation means. Check the free intercept score (mean
residual), the standardized slope optimality conditions and each replayed
residual against the centered solve. The tolerance is 10⁻¹⁰ times the
maximum absolute centered response. Reject fits that cannot be expressed
in the published units. With four copies each of 0.1 + 0.2 and 0.3 as a
predictor, labels zero then one and λ = 0.01, every prediction is 0.5.
A resolved signal of order 10⁻²⁰ retains its variation. The [R reference](../../../../finstack-quant/econ/tests/reference/regularization.R)
checks active sets and matches the penalty convention to glmnet.

## Compare the same forecasts

Use the [existing matching rules](19-forecast-tests.md) for every model
in the requested family. A positive fiscal horizon, verified common
reporting depth d and more than d matched dates are required for inference.
The [rolling regression, HAC and multiplicity conventions](32-finance.md)
also apply here. Choose the comparison family before inspecting results.

The comparison methods share one alignment and depth check. They consume
the matched submissions and releases directly, without running unrelated
cohort bootstraps or scoring predictive intervals. A missing model
excludes that date from the entire comparison family.

For each operand x, use an absolute rounding radius of machine epsilon
times |x| plus one subnormal step. Add radii through subtraction. When
errors have the same sign, the shared actual cancels exactly from the
absolute loss difference. When forecasts straddle the actual, compute
their sum less twice the actual with compensated arithmetic. For squared
loss multiply the difference by the sum of absolute errors and propagate
both factors' radii through the product. Count contrasts unresolved at
zero as ties before normalizing. If all rounding intervals for a predictor
or loss contrast overlap, a constant is compatible with the sample.
Withhold tests that require variation in that contrast. The independent
rational checks in [calibration.py](../../../../finstack-quant/econ/tests/reference/calibration.py)
verify one-cent ties and small resolved differences across unit changes.

- [Encompassing](../../../../finstack-quant/econ/src/calibration/comparison.rs) estimates
  actual − A = constant + slope × (B − A) + error in both directions for
  each pair. The unrestricted slope tests incremental information after
  allowing a constant bias. Use a Bartlett HAC bandwidth of d − 1 and
  a two-sided Student t reference with N − 2 degrees of freedom. This is a
  regression test in the [forecast encompassing literature](https://doi.org/10.1080/07350015.1998.10524759).
  Its small-sample reference is approximate. Adjust each group's available slope
  tests with Holm step-down in `adjusted_p_value`.
- [Confidence sets](../../../../finstack-quant/econ/src/calibration/range.rs)
  use the [Hansen–Lunde–Nason](https://doi.org/10.3982/ECTA5771) studentized
  range of absolute or squared loss differences. Resample contiguous moving
  blocks jointly over models. Require consecutive origins, block length at
  least d and two blocks of support. Divide each mean difference by the root
  mean squared deviation of resampled means around it. Compare the maximum
  absolute ratio with its centered bootstrap distribution. Count ties in the
  upper tail and add one to numerator and denominator. On rejection remove
  the model with the largest standardized excess loss. Stop on nonrejection
  or a single survivor. Identical loss paths tie. Unresolved nonzero
  contrasts suppress the set. Results depend on approximately stationary
  loss differences and the block length. Retention does not establish equal skill.

## Recalibrate downside intervals

[`recalibrate`](../../../../finstack-quant/econ/src/calibration/interval.rs)
takes one model at its current cutoff. Use the most recent matured errors
matching issuer, target, units, cohort, horizon, scenario, update slot,
close status, verified depth, indicator month masks and target lags. Add
the empirical type-7 quantile of actual minus forecast at each tail to
the submitted P10 or P90. For point-only archives use the point at both
tails. Preserve the original forecast and withhold adjusted intervals
on sparse support or crossing.

The [Juniper lag-only replay](25-bridge-nowcasts.md) compares nominal
80% bands on 11 synthetic quarter closes. Width and mean of the two
pinball losses are in percentage points of quarterly output growth.

| Target lag | Coverage before → after | Width before → after | Mean pinball before → after |
| --- | --- | --- | --- |
| 1 quarter | 7/11 → 6/11 | 4.1864 → 4.0953 | 0.29234 → 0.29860 |
| 2 quarters | 6/11 → 6/11 | 4.2181 → 4.3106 | 0.30762 → 0.30796 |

Neither case improved coverage or pinball loss. Keep recalibration opt-in.
Shared training histories and a small evaluation sample preclude a general
coverage claim. [R](../../../../finstack-quant/econ/tests/reference/calibration.R)
reproduces the dense HAC regression and expanding-window QR replay.
[Python](../../../../finstack-quant/econ/tests/reference/calibration.py) independently
computes the moving-block example from the shared seed. The [Rust checks](../../../../finstack-quant/econ/src/calibration/tests.rs)
compare the resulting estimates and exercise unavailable cases.
