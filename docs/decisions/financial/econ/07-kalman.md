# ECON-007 · Linear Gaussian filtering, smoothing and forecasting

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`kalman`](../../../../finstack-quant/econ/src/series/state_space.rs).

**Validation status** — Evidence located in [state-space tests](../../../../finstack-quant/econ/tests/series/state_space.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

The caller supplies time-invariant parameters and finite initial moments.
The system is `x(t+1) = c + T x(t) + w(t)` and `y(t) = d + Z x(t) + v(t)`.
The Gaussian vectors w and v are independent of each other and across dates,
with within-vector covariances Q and R respectively. The [Kalman filter
and backward smoother](../../../REFERENCES.md#econ-kalman) distinguish
real-time estimates from retrospective estimates that use later data.
Filtering observed coordinates directly avoids imputing missing readings.

## Ordered updates

1. Use the prior at the **first observation date**. Input blocks contain
   all m observation coordinates, with missing cells explicitly absent.
   At each date select observed rows of Z and d and the matching principal
   submatrix of R. With no observations, keep the prediction as the filter
   result and add zero to log likelihood.
2. For prior mean a and covariance P, compute innovation `e = y − d − Za`
   and covariance `F = ZPZ′ + R` on that subset. Solve for
   `K = PZ′F⁻¹` using scaled pivoted Cholesky. The Gaussian contribution
   includes the observed dimension, log determinant and `e′F⁻¹e`.
   Use mean `a + Ke` and Joseph covariance
   `(I − KZ)P(I − KZ)′ + KRK′`.
3. Advance the mean and covariance by T, c and Q once per calendar step,
   including completely missing dates. Smooth backward by conditioning
   the filtered state on the next smoothed state using the stored
   one-step predictions. Deterministic state coordinates only require
   solving on the independent subspace.
4. Forecast observation means and covariances from the last filtered
   state, starting one step ahead. Observation variance includes R.
   Horizon zero gives empty forecast arrays.

## Limits and evidence

Covariance inputs must be symmetric positive semidefinite. A singular
observed innovation covariance fails because the requested density is
undefined in the full observed dimension. This path evaluates the likelihood
at supplied parameters. It has no parameter fitting or diffuse initialization.

Joint Gaussian conditioning supplies a small missing-middle-date comparison.
Other cases check correlated measurements, an all-missing sample and
deterministic states with a tolerance of `1e-12 × (1 + |expected|)`.
