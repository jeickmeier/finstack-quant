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
undefined in the full observed dimension. A second reading of a known
quantity therefore fails even if it agrees with the first. A gap advances
the system and restores uncertainty only where the dynamics supply it.

Let m count the columns of K and ε denote machine epsilon. In a joint
solve, treat a gain entry as unresolved when `|Kᵢⱼ| Fⱼⱼ` is at most
`4m ε (|K| |F|)ᵢⱼ`. In the Joseph update, terms in `I − KZ` within
`4m ε (|K| |Z|)` of zero are treated as cancellation. For a loading w
with n entries, a projected variance within `4n ε (Σ |wᵢ| √Pᵢᵢ)²` of
zero gives a deterministic coordinate.
Apply this check to each independent covariance contribution before adding
them and normalizing the innovation. A small independent measurement or
process variance therefore retains its own scale. For computed moments
only, bring a correlation exceeding unit magnitude by at most `8 ε` back
to the boundary before checking positive semidefiniteness. Pivots on the
correlation scale must exceed the matrix dimension times ε to supply a density.

The [batch R comparison](../../../../finstack-quant/econ/tests/golden/kalman.R)
checks ragged and partially exact systems against joint conditioning
within `1e-12 × (1 + |expected|)`. Separate tests check exact zero
variances, singular repeats, and positive noise of `1e-40` in scaled units.
This path evaluates supplied parameters without diffuse initialization.
