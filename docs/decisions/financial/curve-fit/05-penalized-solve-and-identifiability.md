# CURVE-FIT-005: Penalized normal equations, symmetric scaling and the diagonal-pivoting identifiability gate

**Decision status:** Accepted 2026-12-13 — the scaled penalized solve and the identifiability gate. The owner confirmed open decisions D5 and D6 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built, and with them the elimination in diagonal-pivoting order, which departs from the specification's unpivoted Cholesky pivot for the reason measured in this record. The threshold stays a required field of the spec with no default; `1e-10` is the value the documentation's examples use, and where it cuts is in the calibration below. The original evidence was synthetic. On 2026-12-13, after the acceptance, the owner had the elimination moved into core: the crate's own pivot loop is gone and the order, the pivots and the factor come from one pass of core's `cholesky_pivoted`. The rule is the same; steps 4 to 7 of the ordered computation, the pivots of singular designs and the last digits of every fit changed, as measured under "The move to core's pivoted factorization". Also on 2026-12-13 the owner had the measured costs of a fit removed: the scaling of step 2 is read from a diagonal accumulated on its own, where the whole matrix had been assembled to read it, and the solves of rule 6 are taken together by core's `cholesky_solve_many`. The rule is the same and so is every bit of the scaling; the degrees of freedom moved in their last digits. See "Changes for cost".

**Implementation status:** Implemented for single cohorts and [joint systems](07-joint-fits-and-shared-terms.md). The gate applies before [constrained minimization](08-constrained-minimum-and-solver-choice.md), including both equality and inequality programs. A constraint cannot rescue an unidentified coefficient.

**Validation status:** Unit, calibration, identifiability and mgcv checks passed on 2026-12-12 and 2026-12-13. Later checks include [market observations](real-data.md) and [85-column joint systems](joint-evidence.md). See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** Reviewed 2026-12-13. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

## Accepted decision for the penalized solve and the identifiability gate

1. Each cohort is solved densely from its penalized normal equations `(H' W Omega H + P) theta = H' W Omega z`, with `H` the design, `W` the fitting weights, `Omega` the robustness weights and `P` the penalty with its hyperparameters applied. Cohorts are fitted serially.
2. The matrix is scaled symmetrically by the diagonal it has at unit robustness weights, once per system: per cohort, or once for the fitted cohorts of a joint fit.
3. The scaled matrix is factored by Cholesky with the coefficients eliminated in the order of diagonal pivoting: at each step the largest remaining diagonal, the lowest index winning a tie.
4. A cohort is `unidentified` when its rows hold fewer than two distinct `x`, when a coefficient has neither data nor penalty behind it, when the elimination ends before the last coefficient, or when the smallest pivot of the scaled matrix is below `control.min_pivot`. Nothing is repaired: no jitter, no pseudo-inverse, no dropped column. A cohort whose rows support fewer than three candidate knots is also `unidentified`, by a check added later and made before any solve ([CURVE-FIT-010](10-support-based-knots.md)).
5. What the data cannot identify is an outcome of that cohort. It does not fail the fit, and the other cohorts are fitted as usual.
6. The effective degrees of freedom are `trace((H' W~ H + P)^-1 H' W~ H)` at the final weights `W~ = W Omega`, by one triangular solve per coefficient against the factor.

## Scope and actual selection

Every solve of the crate: the single solve under squared loss and each reweighted solve under the Huber loss ([CURVE-FIT-004](04-huber-scale-threshold-and-reweighting.md)). The diagnostics report, per cohort, the smallest scaled pivot met over its solves, or the pivot that failed.

`control.min_pivot` is required and has no default. The crate's examples and the calibration below use `1e-10`.

## Ordered computation

1. Count the distinct `x` among the cohort's rows. Fewer than two: `unidentified`, check `distinct_x`, and nothing is assembled.
2. Accumulate the diagonal of `H' W H` on its own at unit robustness weights in the same row and block order as step 3, retaining the exponent separately. Take `d_j = 1 / sqrt(A_jj)` from the diagonal of `A = H' W H + P`. A diagonal entry that is zero means a coefficient with neither data nor penalty: `unidentified`, check `pivot`. A non-finite entry is an error.
3. For each solve, accumulate `H' W Omega H` and `H' W Omega z` in row order (for a joint system, block by block as [CURVE-FIT-007](07-joint-fits-and-shared-terms.md) describes) and form `D (H' W Omega H + P) D` with the scaling fixed in step 2. At unit robustness weights its diagonal is one.
4. Factor the scaled matrix with core's `cholesky_pivoted`: Cholesky with complete diagonal pivoting ([Higham 2002](../../../REFERENCES.md#higham-accuracy-and-stability), Algorithm 10.2). It returns the factor in elimination order, that order, the diagonal met at each step and a rank.
5. The solver passes a relative pivot tolerance of `min(2 * width * f64::EPSILON, min_pivot.next_down())` to core. Elimination stops when the largest remaining diagonal and the whole residual block are within that tolerance relative to the largest original diagonal magnitude. A rank shortfall gives `unidentified`, check `pivot`, with the stopped diagonal. If the residual exceeds the bound at a stopped pivot, core reports `NotPositiveDefinite` and the solver reports the corresponding negative diagnostic.
6. At full rank the reported pivot is the smallest diagonal met. Below `min_pivot`: `unidentified`, check `pivot`.
7. Solve with core's `cholesky_solve` on the factor in elimination order, undo the permutation and the scaling, and return the coefficients in original units.

The scaling makes the gate independent of the units of each column: a test rescales a column and finds its coefficient rescaled and nothing else changed. It is fixed at unit robustness weights so that the pivots of successive reweighted solves are on one scale.

## Why the elimination order is not the declared order

The specification proposes the smallest pivot of an unpivoted Cholesky factorization as the identifiability measure. That measure was implemented first and then compared with the smallest eigenvalue of the scaled matrix, computed independently of the crate. It is not rank-revealing:

- Singular designs reported pivots far from zero and of either sign: `-4.4e-8` (8 knots), `-8.2e-4` and `-1.9e-4` (24 knots on 20 distinct `x`), `-1.5e-6` and `+9.2e-11` (40 knots), `+4.6e-11` (60 knots). A small pivot met early amplifies the rounding in every later one.
- A definite design reported `1.3e-6` where the smallest eigenvalue was `5.4e-11`, a factor of 24,000.
- A penalty of `1e12` on 40 rows was admitted at a pivot of `2.4e-10` although the solve kept only 5.3 significant digits against a singular-value reference.

No threshold separates those singular pivots from the identified ones on that measure. With diagonal pivoting the pivots do not increase, a singular matrix ends at rounding level, and over the calibration set the reported pivot is between 1.2 and 4.1 times the smallest eigenvalue (1.16 for twelve levels with no ridge, 4.13 for ten rows on 24 knots); the original calibration test asserted a ratio of at least 1 and below 100. The threshold and its meaning are unchanged; only the elimination order differs. The order, the pivots and the factor are one pass of core's `cholesky_pivoted`, and the solve is core's `cholesky_solve`.

A structural check (counting rows, distinct `x` or levels against coefficients) was considered as a replacement and is not sufficient: identifiability here depends on the penalty weights and on the spacing of the data continuously, as the next section shows. The `distinct_x` check is kept because it names the commonest cause in the outcome.

## Calibration of the threshold at 1e-10

The 2026-12-13 calibration used synthetic designs. Its eigenvalues came from the symmetric eigenvalue routine of `nalgebra` on a separately built scaled penalized matrix. Its pivots came from the crate.

**Designs that should fit.** All fifteen end `converged`.

| Design | Coefficients | Eigenvalue | Pivot |
| --- | ---: | ---: | ---: |
| 12 rows, 3 knots, penalty 1 | 3 | 6.6e-1 | 8.7e-1 |
| 40 rows, 4 knots, no penalty | 4 | 7.7e-1 | 9.4e-1 |
| 40 rows, 4 knots, penalty 0.5 | 4 | 7.8e-1 | 9.5e-1 |
| 40 rows, 4 knots, weights 1e6, penalty 5e5 | 4 | 7.8e-1 | 9.5e-1 |
| 40 rows, 4 knots, weights over six decades, penalty 0.5 | 4 | 1.1e-2 | 1.8e-2 |
| 200 rows, 8 knots, no penalty | 8 | 7.5e-1 | 9.3e-1 |
| 200 rows, 8 knots, penalty 1 | 8 | 3.1e-1 | 4.8e-1 |
| 400 rows, 24 knots, no penalty | 24 | 1.1e-1 | 1.9e-1 |
| 400 rows, 24 knots, penalty 1 | 24 | 1.7e-2 | 6.6e-2 |
| 6 rows, 8 knots, penalty 0.1 | 8 | 2.9e-2 | 5.7e-2 |
| 10 rows, 24 knots, penalty 0.1 | 24 | 4.0e-3 | 1.6e-2 |
| 3 levels, ridge 0.5 | 6 | 4.5e-1 | 7.0e-1 |
| 3 levels, no ridge | 6 | 4.5e-1 | 7.0e-1 |
| 12 levels, no ridge | 15 | 4.6e-1 | 5.4e-1 |
| 12 levels in each of two terms, ridge 0.5 | 26 | 2.4e-2 | 5.1e-2 |

**Designs that are singular.** With no penalty: rows that reach only some of the knots, fewer distinct `x` than knots, each with even weights and with weights over six decades; two categorical terms on one column with no ridge; and a sweep of 100 designs of 8 to 60 knots on 2 to 50 distinct `x`. Over those 114 designs every reported pivot lies between `-5.5e-15` and `+4.7e-16`, every eigenvalue within `1.5e-14` of zero, and all end `unidentified`. The test asserts both within `1e-12` of zero. The smallest identified pivot above is `1.6e-2`. The threshold sits between the two groups with more than four decades on either side.

**Designs in between.** Three families move continuously from identified to singular. The threshold cuts each of them at a point; that point is a choice, not a fact about the data.

| Family | Setting | Eigenvalue | Pivot | Outcome |
| --- | --- | ---: | ---: | --- |
| Heavy penalty, 40 rows, 4 knots | penalty 1e4 | 2.4e-3 | 3.8e-3 | converged |
| | 1e6 | 2.4e-5 | 3.9e-5 | converged |
| | 1e8 | 2.4e-7 | 3.9e-7 | converged |
| | 1e10 | 2.4e-9 | 3.9e-9 | converged |
| | 1e12 | 2.4e-11 | 3.9e-11 | unidentified |
| | 1e14 | 2.4e-13 | 3.9e-13 | unidentified |
| Twelve rows on two `x` values a gap apart, 3 knots, penalty 1 | gap 1e-3 | 1.7e-6 | 3.5e-6 | converged |
| | 1e-5 | 1.8e-10 | 3.5e-10 | converged |
| | 1e-7 | 1.8e-14 | 3.4e-14 | unidentified |
| | 1e-9 | 0 | -5.6e-16 | unidentified |
| Fading penalty, 30 rows left of knot 2 of 4 | penalty 1e-6 | 6.8e-6 | 1.4e-5 | converged |
| | 1e-9 | 6.8e-9 | 1.4e-8 | converged |
| | 1e-12 | 6.8e-12 | 1.4e-11 | unidentified |
| Fading penalty, 20 distinct `x`, 24 knots | penalty 1e-5 | 7.4e-3 | 1.8e-2 | converged |
| | 1e-8 | 7.5e-6 | 1.8e-5 | converged |
| | 1e-11 | 7.5e-9 | 1.8e-8 | converged |
| | 1e-13 | 7.5e-11 | 2.3e-10 | converged |
| | 1e-15 | 7.5e-13 | 2.3e-12 | unidentified |

Consequences a user of the threshold should know:

- A very heavy curvature penalty makes the matrix nearly singular along the two directions it does not penalize relative to the ones it does. At `1e-10` a penalty beyond about `1e10` times the data term is reported `unidentified`, although the limit, the weighted least-squares line, is well defined. A spec that wants the line should use fewer knots, not an extreme penalty.
- A coefficient the data do not reach is identified only through the penalty. As the penalty fades the cohort moves from `converged` to `unidentified` with no change in the data.
- A cohort that passes close to the threshold is solved with few accurate digits. The reported pivot is the measure of that, and it is in the diagnostics for every cohort.

## The move to core's pivoted factorization (2026-12-13)

Until 2026-12-13 the crate chose the elimination order in a loop of its own, permuted the matrix and factored it a second time with core's `cholesky_decomposition`. Core already held that elimination for correlation matrices, where the factor is returned in the order of the input. Core's loop now also returns the factor in elimination order with the order, the pivots and the rank (`cholesky_pivoted`), and the crate's loop is deleted. `cholesky_correlation` returns the same bits as before: its factors and its errors were compared with those of the code before the move on 132 matrices of 1 to 48 variables (full rank, half rank, rank one, a repeated variable and indefinite), each at four pairs of tolerances, and all 528 results were identical. That comparison was run once and is not a test in the tree. The test in core holds the two public routines to each other, bit for bit, over nine matrices that include rank-deficient ones.

Measured against the build before, on aarch64, with the calibration set of this record (147 designs):

- No outcome changed. The pivots of the 33 designs that are not singular moved by at most `6.2e-16`, the rounding of a matrix with a unit diagonal. That is `3e-7` of the smallest pivot that still converges, `2.3e-10`, and it changes two printed entries of the table of designs in between, both `unidentified` at rounding level: `3.5e-14` to `3.4e-14` and `-3.3e-16` to `-5.6e-16`.
- The pivot reported for a singular design is rounding, and it changed: before, between `-3.1e-15` and `+2.2e-16` with 52 of the 114 exactly zero; now between `-5.5e-15` and `+4.7e-16` with 7 exactly zero. The eigenvalues, which the test computes without the crate, are the same.
- A test that pinned a failing pivot of exactly zero now bounds it, and a test of a program near the pivot threshold now states what its arithmetic resolves in place of one sign of a rounding error ([CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md)).

A system whose pivot is positive but below the floor of core's solve is still an outcome and not a failed call: core's routine lowers the rank there, by a test in core, and the crate reports it by the rank, by a test at the lowest threshold a spec may set.

## Changes for cost (2026-12-13)

These measurements describe the implementation on that date.

The crate's [bench notes](../../../../finstack-quant/curve_fit/benches/README.md) record where the time of a fit went on 2026-12-13. The owner had the costs it measured removed. The rule of this record is the same; what changed in its steps is below.

**The scaling is read from a diagonal accumulated on its own.** Step 2 assembled the whole matrix at unit robustness weights to read its diagonal, and each solve then assembled it again: under squared loss half of the assembly was for the scaling. The diagonal is now accumulated alone, from the products the assembly puts on the diagonal and in the assembly's order. A unit test holds the scaling to the diagonal of the assembled matrix bit for bit, on a system with a coefficient that two blocks reach. For 47 fits of the calibration tests, 27 that converge and 20 that do not, the diagnostics and the predicted values were recorded before and after this change and the block sums of [CURVE-FIT-007](07-joint-fits-and-shared-terms.md), which a system of one cohort does not feel: every number is the same to the last digit.

**The solves for the degrees of freedom are taken together.** Rule 6 is one solve per coefficient against the factor. Each was a call of core's `cholesky_solve` on a copied column, and at 323 coefficients they took 12.5 ms against 1.2 ms for the factorization. Core's `cholesky_solve_many` now makes the same solves in one call: the factor is checked once, each substitution step is taken across every column, and a step is skipped where the factor holds a zero, which is most of the factor of a joint system of separate cohorts. No inverse is formed. At 323 coefficients the solves now take 2.7 ms. A forward step subtracts one product at a time where the single solve subtracts their sum, so the degrees of freedom moved in their last digits.

The 27 fits of the calibration tests that converge were measured against `trace(A^-1 H)` computed in exact rational arithmetic from the scaled matrices the solver itself held, so that only the solves are compared. Relative to the exact trace:

| Smallest scaled pivot | Fits | Largest move | Largest error before | Largest error after |
| --- | ---: | ---: | ---: | ---: |
| `1e-3` and above | 17 | `9.1e-16` | `1.6e-14` | `1.6e-14` |
| `1e-6` to `1e-3` | 4 | `1.4e-12` | `1.7e-11` | `1.7e-11` |
| below `1e-6` | 6 | `1.1e-7` | `3.9e-8` | `7.4e-8` |

Near the threshold either route knows the trace to about seven digits, which is what a system with a scaled pivot of `2e-10` allows, and neither is the nearer throughout: at a pivot of `1.8e-8` the single solves were within `1.5e-12` and the solves taken together within `1.0e-9`; at `3.5e-10` both are within `3.9e-8`; at `2.3e-10` they are `3.5e-8` and `7.4e-8` away on opposite sides. In the cross-host golden eight degrees of freedom moved, each by one unit in its last place. The `mgcv` reference fixture agrees at `1e-8` relative as before.

An explicit inverse of the factor, a third of the arithmetic of the solves, was measured as well and not kept: rule 6 names solves, and at the smallest pivot it was the farthest of the three from the exact trace, `1.2e-7`.

## Rationale and alternatives

The normal equations square the condition number of the design; a QR factorization of the augmented design, which `mgcv` uses, does not. The dense normal equations were chosen because core already provides a checked Cholesky factor and solve, the systems have tens of coefficients, and the gate reports the conditioning that the squaring costs. A sparse or banded solver was not used: with a categorical term the matrix is not banded, and at the measured sizes a cohort solves in tens to hundreds of microseconds ([bench notes](../../../../finstack-quant/curve_fit/benches/README.md)), so parallel cohort fitting is not proposed either.

Repairing a singular system, by a ridge the spec did not ask for or by a pseudo-inverse, returns a curve the data did not determine and hides that from the reader. Reporting was chosen over repairing.

## Limitations and failure behavior

- The original calibration used synthetic designs of up to sixty coefficients. The new market and joint controls cover specific designs. They do not establish a universal threshold.
- `unidentified` does not say which coefficient is at fault. The check name and the pivot are all that is reported.
- The degrees of freedom are those of the final weighted solve. Under the Huber loss they treat the final robustness weights as fixed. For a fit whose smallest scaled pivot is near the threshold they are known to about seven digits (see "Changes for cost").
- A non-finite entry in the matrix, which validated input can produce only by overflow, is an error for the whole fit and not an outcome.

## Implementation and evidence, 2027-01-01

The [solver](../../../../finstack-quant/curve_fit/src/solve/system.rs)
forms the diagonal in row and block order using `ScaledFloat` to retain
the exponent. For an extreme diagonal scale `D_j` it takes out an exact
power of two `u_j` before assembling products. The design column uses
`u_j H_j`, the penalty entry uses `u_i P_ij u_j`, and the remaining
scale is `D_j / u_j`. This computes the same scaled normal equations and
right-hand side while avoiding an overflowing pair of scale factors or a
response lost when a tiny weight is applied first. The penalty, pivot
threshold and coefficient units are unchanged.

The [raw and Kish regressions](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs)
check the natural spline through 1, 4 and 3 at knots 0, 1 and 2, which
gives 2.875 and 3.875 at the midpoints. With the smallest positive
binary64 weight at the first knot the separate straight-line example
must still give 0.15 and 0.25. [CURVE-FIT-003](03-observation-weights.md)
describes the computation errors for unreportable weights.

The [market panel](real-data.md) compares the scaled pivots with LAPACK
on support-selected knots. With the same five knots, raising the penalty
from `1e13` to `1e14` changes the pivot from about `2.54e-10` to
`2.54e-11`, crossing the `1e-10` gate. The [joint study](joint-evidence.md)
includes a case with an eigenvalue below the threshold and a pivot above
it. The pivot governs admission. [Two bond samples](bond-sample.md)
measure pivots and solve counts with the USD spread settings. The current
[calibration tests](../../../../finstack-quant/curve_fit/tests/curve_fit/calibration.rs)
use fixed [external pivot ranges](../../../../finstack-quant/curve_fit/tests/data/checks/pivots.json).
The December timing and test descriptions below refer to the earlier
implementation. The [current cost study](joint-evidence.md) documents
the column-by-column checked substitutions inside `cholesky_solve_many`.

## Historical evidence

On 2026-12-30 the [solver](../../../../finstack-quant/curve_fit/src/solve/system.rs)
began setting the unit-weight diagonal to exactly one so reciprocal rounding
cannot break a pivot tie. The separate BBB fit's minimum pivot changed from
`0.8224616996085359` to `0.8125756195473136` in both diagnostics and the
published summary. Python and WASM agreed exactly. The fitted predictions
passed the unchanged [SciPy checks](../../../../goldens/data/curve_fit/sector_ladder.json).

- Owning [system](../../../../finstack-quant/curve_fit/src/solve/system.rs): `System::new`, `System::solve`, `Solution::degrees_of_freedom`; the elimination is `cholesky_pivoted` in core's [factor](../../../../finstack-quant/core/src/math/linalg/factor.rs), and the solves for the degrees of freedom are `cholesky_solve_many` in core's [cholesky](../../../../finstack-quant/core/src/math/linalg/cholesky.rs). The `distinct_x` check and the assembly of outcomes are in [fit](../../../../finstack-quant/curve_fit/src/fit.rs).
- Unit tests in the system file, executed: an exact line is recovered with two degrees of freedom; a penalty lowers the degrees of freedom; the penalized weighted solve equals ordinary least squares on stacked rows, solved in the test by the singular value decomposition of `nalgebra`; rescaling a column rescales its coefficient and nothing else; duplicate columns fall below the threshold; a column with no data and no penalty cannot be scaled; a singular matrix behind small pivots is still reported at rounding level; at the lowest threshold a spec may set a singular system is still an outcome; robustness weights enter the data term only; the scaling is read from the diagonal the assembled matrix has, bit for bit, on a system with a coefficient two blocks reach.
- Core's [linear algebra tests](../../../../finstack-quant/core/src/math/linalg/tests.rs), executed: the pivoted factor put back in input order is `cholesky_correlation` bit for bit; elimination takes the largest remaining diagonal and the lowest index on a tie; the pivots do not increase and the factor reconstructs the reordered matrix; a factor of full rank is one the solve accepts; a singular matrix is reported by its rank and an indefinite one by an error; the solve for several right-hand sides agrees with one solve per column to `1e-13` relative, on a matrix of separate blocks as well, and reports the errors the single solve does.
- [Calibration tests](../../../../finstack-quant/curve_fit/tests/curve_fit/calibration.rs), executed: the cases of the tables above, each with its eigenvalue measured as described, the outcome asserted to be what the threshold says of the pivot, the pivot-to-eigenvalue ratio bounded, and the singular designs held at rounding level.
- [Identifiability tests](../../../../finstack-quant/curve_fit/tests/curve_fit/identifiability.rs), executed: one distinct `x`; two nearly coincident `x`; a coefficient with neither data nor penalty; the threshold separating the outcomes as it says; a declared cohort with no rows reported while the others are fitted; a fit in which no cohort converges still returning.
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `spline_fit.json`, executed: coefficients and effective degrees of freedom equal `mgcv` 1.9.4 at 1e-8 relative. `mgcv` reaches them by pivoted QR.
- [Higham 2002](../../../REFERENCES.md#higham-accuracy-and-stability), chapter 10, for Cholesky with complete pivoting and its rank-revealing property; [Golub and Van Loan](../../../REFERENCES.md#golub-van-loan-matrix-computations) for the normal equations and their conditioning.
