# Joint spline and treatment references

[The R program](joint_reference.R) produces [two cases](joint_reference.json)
from all 84 observations in R 4.6.1 `datasets::CO2`, in source order.
[Potvin, Lechowicz and Tardif (1990)](https://doi.org/10.2307/1938276)
measured twelve plants at seven concentrations. We use the concentration
numbers as stored, uptake in µmol/m²/s and unit observation weights. No
valuation date enters this regression. These are controls for
[CURVE-FIT-007](../../../docs/decisions/financial/curve-fit/07-joint-fits-and-shared-terms.md),
with no claim about settings for a production financial dataset.

Run `Rscript --vanilla goldens/data/curve_fit/joint_reference.R` from the
repository root. The source pins the versions of mgcv, MASS, Matrix and
jsonlite. R used LAPACK 3.12.1. The generation timestamp records each run.
Only the checked-in JSON is consumed by the [Rust](../../rust/tests/curve_fit/joint_reference.rs),
[Python](../../python/test_curve_fit_joint.py) and [WASM](../../wasm/curve_fit_joint.test.mjs)
tests. To run all three after building the hosts, use
`mise run goldens --filter curve_fit`.

## Four groups with a shared spline

The groups are Quebec nonchilled, Quebec chilled, Mississippi nonchilled
and Mississippi chilled, in that order. Each has three plants measured at
the same seven concentrations. The five-knot natural spline is shared.
Each group has its own centered plant effects. The full-effect ridge is
0.5 and the unscaled curvature matrix receives a multiplier of 1,000,000.
The public probes are one per plant at concentrations 150, 375 or 800,
all distinct from the observation grid.

The R calculation uses `mgcv::smoothCon` with `bs = "cr"`, orthonormal
Helmert contrasts and [`mgcv::magic`](https://stat.ethz.ch/R-manual/R-devel/library/mgcv/html/magic.html) with the complete fixed penalty.
`magic.post.proc` gives the diagonal contributions to effective degrees of
freedom. Summing by term gives four local traces and one shared trace.
For squared loss each local trace is also exactly `2 × 7 / (7 + 0.5)`.

For Huber loss each group has 21 equally weighted residuals. The lower
weighted median coincides with the ordinary median for both steps of
[`stats::mad`](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/mad.html). The first scales are 1.3442, 2.6094, 1.4145 and 2.2613.
After **one** adapting solve with `MASS::psi.huber` and mgcv they freeze
at 1.7004, 3.1534, 1.2497 and 3.6250. These differences detect freezing
one solve too early. All four thresholds exceed the 0.01 floor with the
chosen multiple of 1.345. The external controls test the specified
adaptation on an odd, equal-weight sample. They do not cover floating-point
ties of unequal weights.

After that step R uses BFGS to minimize the squared norm of the penalized
Huber score. The generator checks every score entry within `1e-10` of zero.
Convexity makes a zero of the score a global optimum. The residual nearest
a clipping boundary is over 0.02 uptake units away and the local curvature
matrix has condition number about 22. Trace calculations use the mgcv
smoother at the weights of this optimum.

Absolute tolerances are `1e-10` for the squared-loss outputs and the
one-step Huber scales and thresholds, and `1e-8` for the final Huber probes
and traces. The first allowance covers rounding in different linear solves
and contrasts at responses below 50. The second covers the remaining
iteration error on a relative coefficient step of `1e-12` at this scale
and its propagation through the final weights. Traces and pivots are
dimensionless.

## Twelve plant splines with one shared treatment

The second case uses one unpenalized spline per plant with knots at all
seven observed concentrations. The 84 local columns form the identity.
A shared two-level treatment effect has one contrast column of 84 signs,
42 of each sign. A ridge of `r` on the two level effects adds `2r` to
the contrast diagonal. The unit-diagonal matrix therefore has the form

```text
[ I   u ]     u = signs / sqrt(84 + 2r)
[ u'  1 ]
```

Its smallest eigenvalue is `1 − sqrt(42 / (42 + r))`. After the first
local pivot, every untouched local diagonal is one and the contrast's
diagonal is smaller. The last pivot is `1 − u'u = r / (42 + r)`.
R independently computes eigenvalues and, for positive ridge, pivoted
Cholesky. The exact null direction supplies the zero-ridge reference.

| Ridge | Smallest eigenvalue (analytic) | Last pivot (analytic) | Outcome at 1e-10 |
|---:|---:|---:|---|
| 0 | 0 | 0 | Unidentified |
| 1e-9 | 1.19048e-11 | 2.38095e-11 | Unidentified |
| 6e-9 | 7.14286e-11 | 1.42857e-10 | Converged |
| 1e-8 | 1.19048e-10 | 2.38095e-10 | Converged |
| 1 | 0.0116963 | 0.0232558 | Converged |

At `6e-9` the smallest eigenvalue is below the gate while the pivot
passes. This case distinguishes two different identification decisions.

The `1e-13` absolute pivot allowance covers accumulated binary64 rounding
over 84 updates of an initial unit diagonal. It is much smaller than the
distance to the threshold on either side. Every plant must report the
same decision. At positive ridge the exact minimizer interpolates every
measurement with a zero shared offset. Each admitted fit is tested at
concentration 375 against R `splinefun(method = "natural")` within
`1e-10` uptake units. The shared offset cancels from each predicted
value, so these probes test interpolation and leave the accuracy of the
near-singular coefficient split unqualified.

Each plant contributes exactly seven degrees of freedom. For every local
column, the penalized normal matrix times the corresponding unit vector
gives the same column of the unpenalized matrix. The 84 local columns
already interpolate all observations, so the shared contrast contributes
exactly zero to the trace for any positive ridge. The checks allow
`1e-10` with ridge 1. For the two admitted near-singular cases a separate
`2e-4` absolute trace budget covers the first-order rounding scale of 85
binary64 operations divided by a pivot of `1e-10`. Rounding can give
either sign to a trace contribution that vanishes analytically. The
off-sample predictions retain the same `1e-10` tolerance in all cases.

## Separate numerical check

On 2027-01-01, NumPy 2.5.5 and SciPy 1.18.1 reproduced both cases outside
the test runners. The check used natural `CubicSpline` cardinal functions,
two Gauss points per interval for the curvature integral, all twelve plant
coefficients and four explicit zero-sum constraints. It solved the
augmented linear systems with Lagrange multipliers, used
`median_abs_deviation` for each group and `optimize.root` on the clipped
score with the four equality rows. Diagonal sums of the constrained
influence matrix checked the five traces. The second case used the closed
forms above and SciPy interpolation of each plant's observations.
SciPy and R differed by at most `1.43e-13` on predictions, `4e-14` on
scales and `4.7e-15` on the five trace contributions. The R pivots
differed from the closed form by at most `1.06e-15`. This independent
reconciliation took place outside the automated suites.
