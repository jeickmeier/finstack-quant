# ECON-021 · Quantile regression, Huber fitting and pairs bootstrap

**Decision status** — Draft, acceptance pending.

## Conditional quantiles

For each strictly increasing probability τ in (0,1), minimize the sum of
`τ max(r,0) + (1−τ) max(−r,0)` with r equal to actual minus fitted response.
An intercept-only fit uses the empirical minimizer and the midpoint of
a minimizing interval. With slopes, [the estimator](../../../../finstack-quant/econ/src/regression/quantile.rs)
solves the sparse dual with bounds τ − 1 and τ and zero design moments.
Check the solver status, primal and dual objectives and feasibility. A
nonunique optimum can have different coefficients across solvers. Compare
objectives and optimality in those cases, and compare coefficients for the
[unique R reference fits](../../../../finstack-quant/econ/tests/golden/quantile.R).

Return predictions in quantile-major order. An adjacent inversion counts as
a crossing above a numerical tie threshold based on the middle fitted
quantile's median absolute residual and rounding at the predicted levels.
Do not reorder predictions. See the [estimator references](../../../REFERENCES.md#econ-quantile).

## Huber regression

Initialize [the Huber fit](../../../../finstack-quant/econ/src/regression/robust.rs) with
OLS. Let s be the median absolute residual divided by the standard normal
75th percentile. Refit with weights `min(1, k s / |r|)`, using one at zero.
Default k is 1.345. Require changes in fitted values and scale below the
relative tolerance (default 10⁻⁸) times the previous scale. Report final
weights and iterations. Reject zero scale, rank loss and nonconvergence
after the requested limit (default 100). Huber weights limit the influence
of large response residuals. High-leverage predictors can still dominate.
The [MASS comparison](../../../../finstack-quant/econ/tests/golden/robust.R)
aligns the [scale conventions](../../../REFERENCES.md#econ-robust).

## Uncertainty

Request [pairs resampling](../../../../finstack-quant/econ/src/regression/bootstrap.rs)
with an explicit 32-bit seed, default 999 draws and 95% pointwise coverage.
For independent rows sample N pairs with replacement. For issuer codes
draw G of the G independent groups with replacement, keeping each complete
history in input order. Group codes are sorted before sampling. Draw sizes
can vary in unbalanced panels. Neither design captures dependence between
different issuers exposed to an unmodeled common shock.

Use the same draw for all coefficients and quantiles. Omit failed draws from
every term without replacement attempts. Report the count and suppress all
intervals and standard errors above 5% failures or below two successes.
Compute sample standard deviations and interpolated central percentiles.
Flatten quantile then coefficient order. These are coefficient intervals,
not simultaneous bands or future observation intervals. See the
[cluster bootstrap reference](../../../REFERENCES.md#econ-bootstrap) and
[coverage experiments](../../../../finstack-quant/econ/tests/applied_coverage.rs).
