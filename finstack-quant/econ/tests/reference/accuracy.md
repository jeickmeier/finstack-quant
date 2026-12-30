# Forecast evaluation and combination · 29 December 2026

Stage 9.9 covers D078–D081 and E120. Run
`Rscript --vanilla finstack-quant/econ/tests/reference/accuracy.R` for the
independent base R 4.6.1 controls used in [accuracy.rs](../accuracy.rs).
The forecast archive freezes model attempts, cutoffs, release IDs and
revisions. The score direction is forecast minus actual.

## Scores and inference

- Use the [existing R comparisons](../../../../goldens/rust/tests/econ/forecast_inference.rs) for
  matched point errors, calendar-aware Diebold–Mariano statistics, the
  Harvey–Leybourne–Newbold adjustment and the two-parameter calibration
  Wald statistic. The [encompassing tests](../../src/calibration/tests.rs)
  also cover exclusions, directional tests and multiplicity.
- Report MAPE in percent only when all actuals are nonzero. Use twice the
  absolute error over the sum of absolute levels for sMAPE in percent.
  A pair of zeros contributes zero. For [MASE](https://p5g.robjhyndman.com/publications/another-look-at-measures-of-forecast-accuracy/),
  divide MAE by the mean absolute difference between exact seasonal pairs
  available at the earliest group cutoff, applying the selected first or
  latest vintage policy. Return both release IDs per pair. A constant
  training series or no eligible pairs leaves MASE unavailable.
- U1 divides RMSE by the sum of the two root mean squares. U2 here uses the
  no-change benchmark in levels based on each forecast's named release
  visible at issue. Missing base IDs or a zero benchmark error withhold U2.
  Divide squared mean bias, squared population standard deviation difference
  and the covariance remainder by MSE. A perfect forecast has no proportions.
- For explicitly nested models use the [Clark–West adjusted loss](https://www.nber.org/papers/t0326)
  and a one-sided normal upper tail. The R calculation uses the original
  difference of squares plus the squared forecast difference and a dense
  Bartlett matrix. Rust uses the factored product and exact origin lags
  through verified reporting depth minus one. Unsupported depth, post-close
  origins and constant differences withhold inference. Six matched origins,
  depth two and one prior seasonal difference give scale 2, MASE 2/3,
  statistic 9.04534033733291 and upper tail 7.459983198493408e−20.
  Absolute tolerance is 2e−12 for scores and statistics and 1e−30 for this
  small tail. The probability is a normal approximation.

## Weights

The matched training errors (1, 2) and (1, −2) have diagonal mean
cross-product matrix diag(1, 4). Both inverse MSE and nonnegative
least squares subject to a unit sum select (0.8, 0.2). For proportional
errors (1, 2) and (−1, −2) the constrained optimum lies at (1, 0).
The tests allow 1e−9 absolute solver error in weights and 1e−8 for the
combined level. A missing actual excludes the row. Changing the current
forecasts leaves the fitted weights unchanged. The caller supplies only
matured history at the decision date. No holdout outcome is an input to
the weight fit. For singular objectives the optimum need not be unique.
