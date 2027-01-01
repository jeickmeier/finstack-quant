# Quadratic programs for constrained curve fits

The raw weights and `x` are dimensionless. Responses and slacks use basis points. These synthetic examples have no valuation date.

The [generator](qp_reference.py) uses
NumPy 2.5.5, SciPy 1.18.1 and OSQP 1.1.3. Run
`uv run goldens/data/curve_fit/qp_reference.py` to reproduce the
[fixture](qp_reference.json).
The [Rust](../../rust/tests/curve_fit/qp_reference.rs),
[Python](../../python/test_curve_fit_qp.py) and
[WASM](../../wasm/curve_fit_qp.test.mjs) controls invoke
the public fit and prediction APIs. Run `mise run goldens --filter curve_fit`
after building both hosts.

All five problems use squared loss, an unpenalized natural spline and
absolute feasibility tolerance `1e-9`. They have no categorical effects.
The design at the knots is the identity. Away from them the reference
uses SciPy's natural CubicSpline. OSQP solves the full quadratic on the
knot ordinates with absolute and relative stopping tolerances `1e-12`,
primal infeasibility tolerance `1e-10` and polishing enabled.

- **Published order.** [SciPy's isotonic example](https://docs.scipy.org/doc/scipy-1.18.0/reference/generated/scipy.optimize.isotonic_regression.html)
  places eleven responses on an increasing grid. At one observation per
  knot with equal weights, imposing consecutive order there gives exactly
  the problem solved by pool-adjacent-violators. The pooled blocks are
  positions 1–2, 4–6, 8–9 and 10–11, numbering from one. All eleven values
  and ten binding flags are checked. There is no order guarantee between
  those points.
- **Near the pivot gate.** The knots are 0, 1 and 2. The middle observation
  at 1.5 has design `(-3, 22, 13) / 32`. The endpoint at 2 has weight
  `4e-11`. LAPACK DPSTRF on the unit-diagonal Gram matrix gives a smallest
  squared factor diagonal of `2.42366793301585e-10` against a rejection
  threshold of `1e-10`. Pinning the endpoint to 8 removes the weak
  direction. The remaining rows at 0 and 1.5 can both fit exactly, so the
  solution is `(2, 63/11, 8)`. An absolute pivot tolerance of `4e-15`
  allows about 18 binary64 rounding units at one for forming and subtracting
  the products in the last Schur complement.
- **Dense equality.** All 17 pins at eighth steps from 0 to 2 enter OSQP.
  The three knots themselves are pinned to 5, so a constant 5 is the unique
  feasible spline. Every row binds. Multipliers on this grid are nonunique.
- **Conflict and its mirror.** Pin the spline to 5 at 0, 1 and 1.25 and
  require at least 6 at 2. The row at 1.25 is `(-21, 234, 43) / 256`.
  The floor's normal is the combination `(21, -234, 256) / 43` of the
  pin normals, so these pins force the value 5 at the floor. OSQP reports
  primal infeasibility. Reflecting the points about 1 gives the other case
  with pins at 0.75, 1 and 2 and the floor at 0. This leaves the conflict
  unchanged.

The floor's certificate weight relative to the heaviest pin is `43/256`.
A threshold of 0.1 would name the floor. At half weight, the qualifying
pins have weights proportional to 234 and 256. In the first case the
pivot order is 0, 1, 1.25, so the last qualifying equality is at 1.25.
In the mirror the first pin at 0.75 is less correlated with 2 than with
1, so the pivot order is 0.75, 2, 1. The last qualifying equality is at
1 even though the heaviest is at 0.75. A threshold of 1 would name 0.75.
The named row is a reproducible way to locate the conflict under this
rule. No one pin by itself proves it.

The dense case checks the values at the feasibility tolerance. In the
other feasible cases the absolute allowance is ten such units (`1e-8` bp)
for propagation through the solve. That is small relative to the smallest
positive pooled-block separation, and the near-pivot pin itself eliminates
the poorly identified direction. Binding flags and the infeasibility
outcomes are exact checks.
