# Constrained minimum qualification

This supplement to [CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md)
and [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md) separates
the reference calculations, the library study and the decision to adopt a
setting. The cases have no valuation date. The raw weights and `x` are
dimensionless. Responses and slacks are in basis points.

## Public fits

The [external controls](../../../../goldens/data/curve_fit/qp_reference.md)
cover a published eleven-point isotonic regression, a fit with a scaled
pivot of about `2.42e-10` against a threshold of `1e-10`, 17 equalities
on three coefficients and two infeasible programs. The reflected conflict
distinguishes the last qualifying equality from the heaviest one. A threshold
of 0.1 names the floor, 0.5 names the pin at 1 and 1.0 names the pin at 0.75.
This comparison qualifies the diagnostic rule only. The public contract
does not promise a unique culprit.

## Distinct rows and rounding

The [shared inputs](../../../../finstack-quant/curve_fit/tests/data/distinct_rows.json)
are two equally weighted series, A and B, at 0, 1 and 2. The mean follows
`10000 + 10000 x`, A is 10000 below it and B is 10000 above. This is an
exact fit without penalties. The probes at 0.5 for A and 1.5 for B are
therefore 5000 and 35000. In the first three cases, step `2^-40` or a
shift of `2^-41` from A to B gives an increase of
`9.094947017729282e-9`, greater than the required `5e-9`. A fourth case
compares two explicit mixes differing by `2^-52` in each share, giving an
increase of `4.440892098500626e-12` against a gap of `2e-12` and tolerance
`1e-13`. The inputs are chosen to distinguish rounding in a mix compared
with the average from a real difference between two explicit mixes.

At the previous `1e-12` whole-row cutoff all four gave a validation error
from the public fit because their coefficient differences were set to zero.
The [Rust](../../../../finstack-quant/curve_fit/tests/curve_fit/distinct_rows.rs),
[Python](../../../../finstack-quant-py/tests/test_curve_fit_distinct_rows.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/curve_fit_distinct_rows.test.mjs)
checks compare each predicted value within `1e-9` on a 40000 scale.
The difference row is formed before multiplication, so its slack uses a
separate absolute allowance of `1e-19`. The shares and grid increments
are binary fractions. In the spline row, rounding the central entry to
one loses a term of order `(2^-40)^2` times the curve scale, below
`4e-20`. The declared allowance covers that term and rounding in the
small remaining products. The earlier
[own-mix control](../../../../finstack-quant/curve_fit/tests/curve_fit/constraints.rs)
still checks that a mix equivalent to the average cannot support a
positive gap.

## Solver sensitivity

The [study](../../../../goldens/data/curve_fit/qp_reference_study.py) calls
the Clarabel 0.11.1 Python wheel directly on mathematical programs. It
measures stopping behavior of that library separately from the integrated
Rust checks. It writes no expectations. Run
`uv run goldens/data/curve_fit/qp_reference_study.py`. The run on
2027-01-01 used CPython 3.14.9 on macOS arm64, NumPy 2.5.5 and SciPy
1.18.1 in the worktree based on `54cce58c9851d1eb25a100d695e210ac7b4084ae`.
The script is deterministic, with no random sampling. Last-digit changes in
trigonometric functions or solver builds may change individual stop counts.

The first family rotates the two equalities `d1 = 0` and
`d1 + delta d2 = 1` through 1 to 30 radians at integer steps. Each is
feasible, with shortest step of length `1/delta`. The second normal's
remaining share in length is `delta / sqrt(1 + delta²)`. Ten log-spaced
deltas per decade, including its low end and excluding its high end, give
300 problems per decade. The study passes every pair to the library,
including those the production reduction screens out. It counts an answer
only when the original row errors are within `1e-9`. The nominal library
target is `1e-13` with a reduced target ten times as large.

| Step length | [1e-7, 1e-6) | [1e-6, 1e-5) | [1e-5, 1e-4) | [1e-4, 1e-3) |
| ---: | ---: | ---: | ---: | ---: |
| 10 | 3 | 88 | 291 | 300 |
| 30 | 17 | 232 | 299 | 300 |
| 100 | 101 | 298 | 300 | 300 |
| 200 | 166 | 300 | 300 | 300 |
| 300 | 208 | 300 | 300 | 300 |
| 1000 | 271 | 300 | 300 | 300 |

At length 100, one of the 300 results in the third band needs the
reduced target. With no reduced allowance it stops. At a target of
`1e-14` with a tenfold allowance, 7 in that band and 1 in the fourth
stop. At `1e-13` with a hundredfold allowance the two upper bands gain
no additional answers. In the lowest band, 23 answers then fail the
original-unit check. These bands describe delta, so the lowest point of
the third band is just below the actual cutoff in remaining share.

The second family perturbs the published response at zero-based index
`i` by `0.25 sin(i j)`, for integer `j` from 1 to 100. Each series has
three feasibility tolerances, `1e-8`, `1e-9` and `1e-10`. SciPy PAVA
gives the optimum and equal neighbors give the binding set. At length 100,
factor `1e-4`, floor `1e-13` and tenfold allowance, all 300 runs solve
and agree on the binding set. Raising the floor to `1e-12` changes one
binding set. Factors `1e-3` and `1e-5` also solve all 300 with the
original floor. This family alone cannot determine the best factor.

The study supports retaining the `1e-5` screen and distinguishing an
unresolved equality from a proof of inconsistency. It also supports
keeping the original-unit check, the `1e-13` floor and the tenfold
allowance. It does not determine a unique target length. The 2026-12-22
measurements in record 008 include false refusals on other designs at
lengths of 200 and above and multiplier or stopping problems at both
adjacent tolerance factors. Together those results favor 100 and `1e-4`.
These are qualification cases for the solver, not a calibration to a
population of production curves.

## Setup failures

For the pinned [Clarabel 0.11.1 constructor](https://docs.rs/clarabel/0.11.1/src/clarabel/solver/implementations/default/solver.rs.html)
the fallible setup checks are dimensions and settings. The
[production caller](../../../../finstack-quant/curve_fit/src/solve/qp.rs)
takes the identity size, linear term size and column count from the same
width. The bounds, row count and combined cone lengths all use the same
selected row order. The
[settings checks](https://docs.rs/clarabel/0.11.1/src/clarabel/solver/implementations/default/settings.rs.html)
validate the direct solver and implementation-specific options. The caller
retains the valid default direct solver and `auto` method. It sets iteration,
verbosity and numerical tolerances only. Thus no public input can select a
rejected dimension or solver setting in this construction. The mapping of
setup errors remains defensive and unexecuted. Forcing it would require a
different program or settings than the public fit supplies.
