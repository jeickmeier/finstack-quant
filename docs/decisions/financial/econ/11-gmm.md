# ECON-011 · Linear generalized method of moments

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`gmm`](../../../../finstack-quant/econ/src/causal/gmm.rs).

**Validation status** — Evidence located in [GMM tests](../../../../finstack-quant/econ/tests/causal/gmm.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#empirical-estimation).

## Scope and proposed rationale

Fit structural coefficients using [linear instrument moments](../../../REFERENCES.md#econ-gmm).
The user supplies all structural regressors X and all instruments Z,
including controls used as their own instruments. The intercept option
adds a constant to both. Require finite aligned rows and
`0 < k ≤ q < N` for k coefficients, q moments and N observations.
Inference permits heteroskedasticity and assumes independent observations.

## Selection and computation

Minimize `g′Wg` for `g = Z′(y − Xβ)/N`. The choice of W changes the
relative influence of overidentifying moments.

- `Identity` uses the identity in original instrument units. Changing
  those units can change the result.
- `TwoStage` uses `(Z′Z/N)⁻¹`, giving the two-stage least-squares estimate.
- `TwoStep` begins with the two-stage estimate. Use its structural
  residuals u to form `S = sum(z_i z_i′ u_i²)/N`. Refit once using
  `W = S⁻¹`. The products are uncentered.

With an intercept, subtract the midpoint of the observed outcome range
for both solves and restore it in the final intercept. This keeps level
shifts out of the residual support test and the objective.

Scale each instrument column by its original maximum absolute value to
obtain Z*. For two-step weighting let s be the larger of the maximum
absolute centered outcome and the sum of absolute first-stage coefficients
on unit-maximum regressor columns. Check the singular values of
`diag(u/s) Z*` against `8 ε N max(1, σ_max)`. The common scale includes the
size of the terms that formed the residuals. Independently rescaling the
weighted columns could turn rounding error on an exactly fitted singleton
into an apparently supported moment. Undo the common factor in the
weighting map so the objective and J use the original moment convention.

Thin singular value decompositions check rank and solve the weighted
moment equations. With the final weight held fixed, multiply each column
of the coefficient map by its **final** structural residual. Sum the
outer products for HC0 covariance. The objective is reported before
multiplication by N.

## Limits and evidence

Only an overidentified two-step fit reports Hansen’s `J = N g′Wg` and
the asymptotic chi-square upper tail with `q − k` degrees of freedom.
Other fits return a reason for its absence. Rank loss, singular weights
and a two-step initial fit without sufficient residual variation fail.
A small J cannot establish instrument validity or strong identification.

The tests use an exactly identified mean, compare two-stage estimates with
[`iv`](03-instruments.md) after aligning HC0 and HC1, and record a separate
R calculation for overidentified weights and J. The comparison tolerance
is `1e-10 × (1 + |expected|)`. A singleton indicator included on both
sides makes one weighted moment singular. Tests also mix that indicator
with another instrument, shift the outcome, and verify that a valid
translated design retains its slopes, objective and J.

Three [linearmodels 7.0 cases](../../../../finstack-quant/econ/tests/golden/gmm.json)
cover identity, two-stage and robust two-step weighting with the same
sample and moment scaling. The two-step overidentification statistic
is approximately 4.18107, with an upper-tail probability of 0.040878.
