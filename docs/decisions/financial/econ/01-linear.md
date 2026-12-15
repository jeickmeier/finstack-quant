# ECON-001 · Linear estimation, covariance and deletion influence

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`linear`](../../../../finstack-quant/econ/src/regression/linear.rs)
and Core’s [`LeastSquares`](../../../../finstack-quant/core/src/math/stats/ols.rs).

**Validation status** — Evidence located in [linear tests](../../../../finstack-quant/econ/tests/regression/linear.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#empirical-estimation).

## Scope and proposed rationale

Use one full-rank solve for point estimates and their sensitivity to the
outcome. The same sensitivity supports [several error models](../../../REFERENCES.md#econ-linear)
without forming an inverse of the normal equations. A ridge penalty would
change the estimand. The caller selects the error model and must justify
independence across rows or clusters as appropriate.

## Fit and inference

1. Align finite predictor rows and outcomes. An explicit intercept flag adds
   the first coefficient. With only an intercept, pass zero slope columns.
   Optional positive weights represent relative precision. Each row counts
   once, even when its weight is large.
2. Minimize `sum(w_i e_i²)`. Core centers with weighted means for an
   intercept, scales columns and whitens the solve. It rejects a slope
   singular value at or below `8 ε N σ_max` on that design. Coefficients and
   residuals return to input units. Reported `rss` sums **unweighted**
   squared residuals. Require positive residual degrees of freedom `N − K`,
   where K counts every fitted parameter including any absorbed rank.
3. Let `B_i` be column i of the coefficient derivative with respect to the
   original outcomes. For classical errors, use
   `s² sum(B_i B_i′ / w_i)`, with `s² = sum(w_i e_i²)/(N − K)`.
   This assumes common variance after whitening.
4. HC0 sums outer products of `B_i e_i`. HC1 multiplies HC0 by `N/(N − K)`.
   HC2 and HC3 divide each outer product by `1 − h_i` and `(1 − h_i)²`
   respectively, with h the whitened hat diagonal. CR0 instead sums the
   scores within each cluster before forming the outer products. CR1 scales
   CR0 by `G/(G − 1) × (N − 1)/(N − K)`.
5. Report two-sided coefficient tests against zero and pointwise Student-t
   intervals at the supplied coverage. Use `G − 1` reference degrees of
   freedom for G clusters, taking the smaller marginal count for
   [two-way inference](20-dependence.md), and `N − K` without clustering.
   A zero or unresolved standard error leaves the statistic, probability
   and both interval bounds absent with a term-specific warning. The raw
   covariance, its diagonal standard errors and the estimates remain available.

## Numerical support for inference

Let `r = 8 ε N` for the floating-point epsilon ε. The response scale is
the largest absolute distance from zero, or from the point of the sample
range nearest zero for a centered solve. Set the residual resolution to
`r` times that scale. An entire residual vector within this tolerance
is indistinguishable from an exact fit. Classical inference uses a pooled
residual scale, so a locally exact subset alone does not invalidate it.

For robust inference, check the support of each coefficient separately.
For the sensitivity b of a given term to one outcome, take `db` as
`r` times the largest absolute sensitivity of that term. For multiplier m,
apply the same HC leverage adjustment to the residual and its resolution
`dm`. Use `|b| dm + db (|m| + dm)` as the numerical allowance for score
`s = b m`. This allowance measures numerical resolution.

For clustered scores sum the allowances in each group, adding
`r sum(|s|)` for cancellation. For a score or cluster sum s with allowance
d, the squared contribution can move by up to `d (2 |s| + d)`. Sum these
amounts with the covariance's finite-sample correction. For non-nested
two-way estimates add the three component allowances and `r` times the
largest absolute component variance. For nested partitions use only the
coarser estimate and its allowance. Require the reported variance to exceed
the resulting allowance before issuing the test or interval.

## Diagnostics and limits

Only ordinary and weighted linear fits report leverage and Cook’s distance,
`w_i e_i² h_i / (K s² (1 − h_i)²)`. The diagnostic uses the classical scale
regardless of the requested covariance. If `1 − h_i ≤ 16 ε N`, HC2 and HC3
fail and other fits omit that row’s distance. Zero residual scale or an
unrepresentable distance also leaves it unavailable. No row is discarded
because of its influence.

CR0 and CR1 take one grouping vector. Their two-way variants take two.
Each dimension requires at least two groups. All clustered fits
warn below 30. The warning threshold is a local convention. It provides
no guarantee about small-sample coverage.

## Prediction and tabular output

For a new row x in slope order, append a leading one only for the
intercept design. [Prediction](../../../../finstack-quant/econ/src/regression/report.rs)
uses x′β and the square root of x′Vx with the full fitted covariance V.
The Student-t reference law, degrees of freedom and probability are
inherited from the model. The interval covers a conditional mean. A new
individual response would also require an observation variance. Absorbed
and instrumental designs are excluded from this operation.

The calculation validates the covariance and rescales the row by marginal
standard errors before evaluating the correlation quadratic form. When
all contributions vanish the standard error is zero. Otherwise a quadratic
form no greater than √ε times the sum of absolute terms is unresolved.
This can arise after rounding the covariance for a large predictor offset.
Center those predictors before fitting to preserve precision.

The coefficient table retains the fitted term order, level, nullable bounds
and nullable tests. The same export applies to nested within
and instrumental fits without refitting or display rounding.

## Evidence

In the orthogonal support check, the first regressor is one for 200
exactly fitted outcomes and zero for 200 noisy outcomes. The second
regressor alternates between +1 and −1 inside the first block and equals
one in the second block. With no intercept the first slope's HC scores
vanish even though the residual sum of squares is 200. Pairing the noisy
rows also cancels the second slope's cluster scores. Opposite perturbations
of 10⁻⁶ in two different pairs restore support for the first slope.

The hand HC0 case has slope 1.3 and squared-error sum 1.1. A provisional
[R fixture](../../../../finstack-quant/econ/tests/golden/linear.json)
uses [weighted QR refits](../../../../finstack-quant/econ/tests/golden/linear.R)
to compute the coefficient map independently of Core. The test compares
all seven covariance choices, coefficients, lower bounds, probabilities,
leverage and Cook’s distances within `1e-11` absolute error on this small
example. The robust corrections are written out in R. This checks their
evaluation on one sample and leaves broader coverage studies open.

The [optional package check](../../../../finstack-quant/econ/tests/golden/panel_check.R)
also compares the six robust covariance matrices with sandwich 3.1-3.
The largest absolute difference on this fixture was below 1.8 × 10⁻¹⁵.
