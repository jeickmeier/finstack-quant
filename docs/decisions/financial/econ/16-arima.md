# ECON-016 · Conditional nonseasonal ARIMA

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`arima`](../../../../finstack-quant/econ/src/series/arima.rs).

**Validation status** — Evidence located in [ARIMA tests](../../../../finstack-quant/econ/tests/series/arima.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

Fit one regularly spaced finite series using [conditional sums of
squares](../../../REFERENCES.md#econ-arima). The initial observations and
shock convention define a reproducible objective without an initial state
distribution. Short-sample estimates can differ from exact likelihood.
The user chooses orders p, d, q, the constant, optional AR selection and
a positive forecast horizon.

## Estimation

1. Apply d ordinary differences, d in `0..=2`, to obtain x. Use
   `x(t) = c + Σ φ_j x(t−j) + e(t) + Σ θ_j e(t−j)`. The optional c is
   the equation intercept. With d equal to one, the long-run drift is
   `c / (1 − Σ φ_j)`. Set earlier shocks to zero and score residuals from
   original row `d + requested_p` using zero-based indexing.
2. For q zero, use linear least squares or the zero prediction with no
   terms. Optional AR selection compares orders zero through requested p
   on common response rows. Report all candidate BICs and choose the
   smallest BIC among stationary fits, retaining the lower order on ties.
3. For q positive, fix p. Start from an AR fit and try three deterministic
   initializations of a damped [Levenberg–Marquardt solve](../core-numerics/levenberg-marquardt.md)
   with reflection parameters for the MA polynomial. Allow up to 200
   steps per start. Require a full-rank residual Jacobian and projected
   residual norm at most `1e-6` times the residual norm. Retain the best
   admissible local solution. Global minimization is not guaranteed.
4. Require AR stationarity after differencing and MA invertibility, with
   inverse root moduli below `1 − 64 ε`. Use residual sum of squares
   divided by the number of scored observations for innovation variance.
   Before taking logarithms, reject a candidate if every absolute
   innovation is at most `8 ε n s`. Use only the n scored responses after
   differencing and the common AR burn-in. With an intercept, s is their
   maximum absolute distance from the point in their range nearest zero.
   Otherwise s is their maximum absolute value. A failed candidate
   invalidates the grid so each reported score retains its lag index.
   Conditional Gaussian AIC and BIC count the variance parameter. Compare
   these scores only with matching differencing and response dates.

## Forecasts and limits

Set future shocks to zero while retaining past innovations, then
[undo differencing](10-transforms.md) using the last observed levels.
Integrate the impulse weights with zero anchors. Forecast variance is
innovation variance times their cumulative sum of squares, conditional
on the fitted parameters. A deficient candidate, zero variance or failure
to find an admissible solution prevents returning a fit.

## Evidence

An AR(1) example with coefficient one half and variance two checks level
forecast variances `[2, 2.5, 2.625]` at scaled tolerance `1e-13`. Separate
tests use a known MA impulse, R conditional fitting for a mixed model
with a scaled `1e-6` coefficient tolerance, and R linear fits for BIC.
