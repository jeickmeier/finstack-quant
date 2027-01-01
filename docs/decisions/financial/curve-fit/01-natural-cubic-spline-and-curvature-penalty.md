# CURVE-FIT-001: Natural cubic knot-value spline, curvature penalty and the flat range rule

**Decision status:** Accepted 2026-12-13 — the natural cubic knot-value basis, its exact curvature penalty and the flat range rule. The owner confirmed note N5 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built: every evaluation holds `x` to the range of the cohort's training rows. The original evidence was synthetic.

**Implementation status:** Implemented for fixed and support-selected knots. All evaluation paths clamp to the cohort's own observation range. Tabulation retains the underlying spline values at exterior knots for interpolation.

**Validation status:** The 2026-12-12 unit tests and mgcv comparison passed. The [historical index panel](real-data.md) extends the comparison to real observations and distant knots. See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** First reviewed 2026-12-12. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

## Accepted decision for the natural cubic spline, its curvature penalty and the flat range rule

1. The base curve of a cohort is a natural cubic spline on the cohort's knots, written in knot-value form: its coefficients are its values at the knots.
2. Its roughness penalty is the exact integral of the squared second derivative over the knot span, `lambda * g' K g`, with no rescaling of `K`.
3. A cohort's supported range is the smallest and largest `x` among its training rows. Every evaluation clamps `x` to that range first, so the fitted curve is flat outside it. This is the crate's only extrapolation rule, and fitting and prediction share it.

## Scope and actual selection

`Basis::NaturalCubic` is the only basis a spec can name. Fixed knots are finite, strictly increasing and at least three; `ModelSpec::validate` rejects anything else before any data is read. A spec has exactly one spline term. Under `Knots::Fixed` the same knots serve every cohort; under `Knots::Support` each cohort's knots are chosen by CURVE-FIT-010. The supported range is per cohort.

The scope is a generic numeric curve. `x` and the response carry no unit the crate interprets.

## Ordered computation

With knots `t_1 < ... < t_K`, spacings `h_i = t_{i+1} - t_i` and knot values `g`:

1. Build the banded matrices of Green and Silverman (1994, section 2.1.2). `Q` is `K` by `K - 2` with, in the column of interior knot `j`, the entries `1/h_{j-1}`, `-(1/h_{j-1} + 1/h_j)` and `1/h_j` in rows `j - 1`, `j` and `j + 1`. `R` is `K - 2` square, symmetric and tridiagonal, with diagonal `(h_{j-1} + h_j) / 3` and off-diagonal `h_j / 6`.
2. Factor `R` once with core's Cholesky routine and store `R^-1 Q'`. Row `j` gives the second derivative at interior knot `j` as a linear function of `g`. The second derivative at both boundary knots is zero.
3. Evaluate at `x` inside `[t_i, t_{i+1}]` from the two knot values and the two second derivatives of that interval, by the standard cubic formula. Beyond a boundary knot the curve continues as the straight line through that knot with the slope the spline has there.
4. The penalty matrix is `K = Q R^-1 Q'`, assembled from the stored `R^-1 Q'` and symmetric by construction. Its null space is the constants and the straight lines, so its rank is `K - 2`.
5. Preparing a cohort records the smallest and largest training `x`. A design row is the basis row at `x` clamped to that range.

The basis row sums to one at every `x`, tails included, so the spline carries the level of the curve and a categorical term needs no intercept of its own.

## Rationale and alternatives

A knot-value basis makes each coefficient a curve value, which is what a published curve tabulates, and it is the `cr` basis of `mgcv`, so an independent implementation exists to compare with. A B-spline basis with a difference penalty (a P-spline) is the common alternative; it was not implemented, and its penalty is not the integral above. The penalty is left unscaled so that `lambda` has a stated meaning. That meaning is not scale-free: `lambda` depends on the units of `x` and on the weight scheme.

The clamp is note N5 of the specification, which the owner confirmed on 2026-12-13. The alternative is the linear extension the natural spline itself has beyond its boundary knots. A linear extension follows a slope estimated from the last few rows of a cohort; the clamp does not. Where the range ends inside the knot span, the clamp also keeps the curve from being read where no row informed it.

## Limitations and failure behavior

- Knot spacings so unequal that `R` cannot be factored are a validation error at `fit`. No spacing floor is applied beyond that.
- The clamp makes the curve continuous but not differentiable at the two range ends.
- A knot outside a cohort's range has no observation at the knot itself. Its basis function can still be nonzero inside the range, so both observations and the penalty can inform its coefficient. Whether that coefficient is identified is decided by the solve ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), not here.
- The supported range moves with the training rows: one more row at a larger `x` extends the range of every later prediction.

## Implementation and evidence, 2027-01-01

The [USD spread specification](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
uses the owner's ten duration candidates from 0.5 to 30 years and requires five
observations per retained cell under [CURVE-FIT-010](10-support-based-knots.md).
The basis and unscaled penalty are the same for either knot policy. In the
[two corporate bond samples](bond-sample.md) the BBB curve uses 2, 5 and
7 years. The [index references](../../../../goldens/data/curve_fit/real_cohorts.md)
also test a change from four to five supported knots and a fixed basis with
two knots far outside the data. They compare the published node values
and the clamped curve with an independent QR fit and natural interpolant.
These examples leave extreme knot spacings near the factorization limit
uncharacterized.

## Historical evidence

- Owning [spline](../../../../finstack-quant/curve_fit/src/terms/spline.rs): `NaturalCubic::new`, `row`, `penalty`, `SplineState`. The knots are checked by core's `validate_knots`, and `R` is factored and solved by core's Cholesky routines. Design rows are built in [design](../../../../finstack-quant/curve_fit/src/design.rs).
- Unit tests in the same file, executed: the basis is one at its own knot and zero at the others; it sums to one, tails included; a straight line is reproduced; the curve is twice continuously differentiable with zero second derivative at the boundary knots; it is linear beyond a boundary knot; the penalty equals numerical quadrature of the squared second derivative; the penalty is symmetric, spares constants and lines and has rank `K - 2`; the state clamps to the supported range.
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `spline_fit.json`, executed: a penalized weighted fit equals `mgcv` 1.9.4 on its own `cr` basis and penalty at 1e-8 relative, in the fitted values on a grid, the knot values and the effective degrees of freedom. `mgcv` solves by pivoted QR; the crate by Cholesky.
- [Fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs), executed: predictions are flat outside the range the cohort was fitted on; a heavy penalty gives the weighted least-squares line.
- [Green and Silverman 1994](../../../REFERENCES.md#green-silverman-1994) for `Q`, `R` and the penalty; [Wood 2017](../../../REFERENCES.md#wood-2017-generalized-additive-models) for the `cr` basis.

The 2026-12-12 comparison covered fixed knots only.
