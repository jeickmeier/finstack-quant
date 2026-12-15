# ECON-006 · Reduced-form VAR and recursively identified shocks

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`var`](../../../../finstack-quant/econ/src/series/var.rs).

**Validation status** — Evidence located in [VAR tests](../../../../finstack-quant/econ/tests/series/var.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

Fit an unrestricted [vector autoregression](../../../REFERENCES.md#econ-var)
with a common lag order p and optional intercept. The regressors are
identical across equations, so separate least-squares solves estimate the
system. A lower-triangular impact matrix gives a reproducible recursive
identification conditional on series order. The equations alone cannot
justify that ordering as a causal identification.

## Calculation and selection

1. Supply finite observations of k named series, oldest first on an
   evenly spaced grid. Form one row from lags 1 through p and estimate
   each response with [Core least squares](../../../../finstack-quant/core/src/math/stats/ols.rs).
   Coefficient rows contain the optional constant then lag blocks in
   series order. Require at least k residual degrees of freedom.
2. With `n = T − p`, use innovation covariance `Σ = U′U/n`, the conditional
   Gaussian maximum-likelihood divisor. Recover the lower Cholesky factor L
   in series order. Rank loss, numerically singular innovations or an
   unrepresentable calculation fail the fit.
3. Classify the VAR as stable only when the companion spectral radius is
   strictly below `1 − 64 ε`, with ε the machine epsilon of a binary64
   number. Report the unrounded radius and stability flag even for
   unstable dynamics when the finite-horizon outputs exist.
   Iterate from the final p observations with zero future innovations
   to get conditional means for steps 1 through H.
4. Responses to mutually orthogonal unit-variance shocks start at
   `R(0) = L`. For h from 1 through H, compute the sum of
   `A_j R(h − j)` for j from 1 through `min(p, h)`. Each step-h forecast
   variance share is the shock’s accumulated squared response over
   `0,…,h − 1` divided by the corresponding total across shocks.
   The last axis is shock, preceded by response and then horizon.
   Summing `R(j) R(j)′` over that same range gives step-h forecast
   covariance with the estimated coefficients held fixed.
5. Recover standardized historical shocks by solving `L ε(t) = u(t)`.
   Propagate initial lags, constant terms and each shock stream separately.
   For each observation from row p onward, adding those contributions
   reconstructs the series in its original units.
6. For each distinct ordered pair, jointly test exclusion of the candidate
   predictor’s p lags in the response equation, conditional on other lags.
   Divide the homoskedastic Wald statistic by p and use an F reference
   with p and unrestricted equation residual degrees of freedom. This
   tests predictive content. Unstable dynamics can invalidate the usual
   reference approximation.

## Limits and evidence

The caller selects p and H. [Lag selection](12-lag-selection.md) is a
separate call. The tests use orthogonal centered lags, a second case whose lag
matrices do not commute, and a finite unstable path. For the well-scaled
fixture the tolerance is `2e-12 × max(1, |expected|)`. External comparisons
must match the covariance divisor, impact period and shock ordering.
