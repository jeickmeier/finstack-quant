# CURVE-FIT-008: The constrained minimum of a solved problem, and the choice of its solver

**Decision status:** Draft. Built on the proposal of open decision D4 of the [toolkit specification](../../../plans/todo/CURVE-FITTING-TOOLKIT-SPEC.md), which the owner has not confirmed: the solver is chosen by a prototype, and a library is kept if it builds for wasm32, passes the dependency audit and gives the same results on both targets. The prototype was run and its results are below. Five rules the specification leaves open are proposed here: items 3 to 7.

**Implementation status:** Observed for one private function, `constrain`. Every fit of a spec that names a constraint reaches it through the fit under rows of [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md), with the spec's `control.feasibility_tolerance`. When this record was first written the function had no caller; the measurements below are of the function alone.

**Validation status:** Checks executed on 2026-12-13: the function's fourteen unit tests pass, and its results on 31 problems are identical to the bit on the native target and on wasm32. That comparison was taken before item 7 and the last sentence of item 6 were added; neither changes a program that has no empty row and is not made of equalities alone, and none of the 31 is either. On 2026-12-13 four fits whose rows come from a spec were compared with an outside quadratic programming routine, R's `mgcv::pcls`, through [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md). See Evidence for what the tests are independent of.

**Audit date / revision:** 2026-12-13, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Proposed decision

1. A solved problem is the minimizer `theta0` of `1/2 theta' G theta - b' theta`, with `G` the penalized matrix its solve factored ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)). Under rows `a' theta >= c` and `a' theta = c` the constrained minimizer is found by the interior point method of the `clarabel` library ([Goulart and Chen 2024](../../../REFERENCES.md#goulart-chen-2024-clarabel)). The in-crate dual active set of [Goldfarb and Idnani (1983)](../../../REFERENCES.md#goldfarb-idnani-1983-dual-quadratic-programming), the other candidate, was built, measured and deleted.
2. The unconstrained minimizer is tried first. When it satisfies every row within the feasibility tolerance it is returned unchanged, to the bit, and the library is not called (the specification's rule).
3. The equalities are taken in the order given. One that depends on those before it is not handed to the library: it must agree with them within the tolerance, and the first that does not is reported as inconsistent. A row depends on those before it when what is left of its whitened normal, once theirs are projected out, is shorter than `sqrt(f64::EPSILON)` times the normal itself. The specification names pivoted QR for this step; see Rationale.
4. The library's gap and feasibility tolerances are `1e-3` times the feasibility tolerance and no less than `1e-13`. Its iteration limit is its default, 200.
5. The library's answer is checked in original units. A row left outside the tolerance, or a stop without a solution or a certificate of infeasibility, is a computation error. A status the library calls "almost" solved or "almost" infeasible is such a stop.
6. An infeasible program names the inequality with the largest weight in the library's certificate of infeasibility, the first in the order given on a tie. A program of equalities alone that the library calls infeasible has no row to name and is a computation error: the equalities handed over are independent, so a point satisfies them.
7. An inequality whose coefficients are all zero is decided by its bound alone and is not handed to the library. The first one its bound leaves outside the tolerance is reported as infeasible, before the equalities are looked at; the others keep a multiplier of zero.

## Scope and actual selection

One function in the solve module, called by the fit under rows (CURVE-FIT-009) and by its own tests. The implementation plan adds the feasibility tolerance to the spec with the solver; it was added with the constraints, its first reader. The rows are plain coefficient vectors over the problem's coefficients with a bound on the fitting scale; what a comparison, a ladder or a grid puts in a row is decided in CURVE-FIT-009, not here. A fit of a spec with no constraint does not reach this function.

## Ordered computation

1. Compute each row's slack at `theta0`: `a' theta0 - c`. An inequality is satisfied when its slack is no less than minus the tolerance, an equality when its slack is within the tolerance of zero. If every row is satisfied, return `theta0`, the slacks, zero multipliers and an iteration count of zero.
2. Find the first inequality with no coefficients whose slack, which is minus its bound, is below minus the tolerance. If there is one, report it as infeasible. Every other inequality with no coefficients is left out of what follows.
3. Whiten each row. With `G = D^-1 L L' D^-1` in elimination order (`D` the scaling and `L` the Cholesky factor of CURVE-FIT-005), the coordinates `v = L' D^-1 theta` turn the objective into `1/2 |v - v0|^2` plus a constant, and a row into its normal `n = L^-1 D a`. In the displacement `d = v - v0` the program is

   ```text
   minimize    1/2 |d|^2
   subject to  n' d  = -s0     for an equality
               n' d >= -s0     for an inequality
   ```

   with `s0` the slack of step 1. The quadratic term is the identity whatever the conditioning of `G`.
4. Take the equalities in the order given, keeping an orthonormal basis of the normals kept so far and the shortest displacement that satisfies them. Project the basis out of the next normal, twice. If what is left is shorter than `sqrt(f64::EPSILON)` times the normal, the row depends on those kept: report it as inconsistent when its slack at that displacement is farther from zero than the tolerance, and otherwise leave it out. If not, keep the row.
5. Hand the kept equalities and the inequalities that have coefficients to the library as dense rows, with its gap and feasibility tolerances at `max(1e-3 * tolerance, 1e-13)`.
6. On a solution `d`, return `theta0 + D L^-T d`, each row's slack recomputed from those coefficients, and the library's multipliers, signed so that `G theta - b` is the sum of each row's coefficients times its multiplier. A row outside the tolerance is a computation error that names the row and its slack.
7. On a certificate of infeasibility, name the inequality with the largest weight; with no inequality in the program, return a computation error. On any other stop, return a computation error with the library's status and iteration count.

## Rationale and alternatives

**The rule that chose the solver.** The specification weighs an in-crate dual active set against `clarabel` and defers to a prototype: the library wins if it builds for wasm32 and meets the parity tolerance of the cross-host tests, `1e-12` relative; the implementation plan adds the dependency audit. All three hold (see Measurements), so the library is kept. The rule is the owner's proposal and so is this outcome. The measurements that are not in the rule are recorded so that the choice can be revisited: the library is slower on small programs and faster on large ones, it adds seventeen entries to the lock file, and it has a floor under the tolerance it can serve.

**Why the library does not run at its default tolerances.** An interior point never reaches a bound: at its stop a binding row has a slack of about the gap over the row's multiplier. At the library's defaults of `1e-8` and a feasibility tolerance of `1e-9`, no row of the test grid reads as binding where seventeen do. The specification defines a binding row by the feasibility tolerance, so the library has to run closer than that tolerance. The factor `1e-3` is the smallest tested, not a calibrated value: at it, the rows that bind at `1e-9` are the same for both candidates on all 27 feasible problems of the set.

**Why there is a floor.** Asked for `1e-14`, the library stops with insufficient progress on one small problem with an equality, after nine iterations. Asked for `1e-13` it solves all 27. The floor keeps a small feasibility tolerance from asking for what double precision does not give; the check of step 6 then decides whether the tolerance was met.

**Why the equalities are not reduced by pivoted QR.** The specification names pivoted QR and leaves open which row an inconsistent set reports. Column pivoting chooses among dependent rows by the size of their normals, and exact repeats, which a grid produces as a matter of course, tie to the last bit: which repeat is kept, and so which is reported, would hang on rounding. Taking the rows in order gives a rule that can be stated: the first equality that depends on those before it and contradicts them. Both accept and reject the same sets up to the threshold. This departs from the specification's wording and needs the owner's confirmation with the rest.

**Why the certificate names the row.** The library does not say which rows conflict; its certificate is a set of weights on the rows whose weighted normals cancel while the weighted bounds do not. The largest weight is one fixed function of it. The weights depend on how the rows are scaled, which is stated under Limitations. The active set named the row it was taking when the conflict showed, a rule tied to its own order of work. On the four infeasible small problems it named rows 1, 2, 2 and 4 and the library rows 2, 3, 4 and 6; each list is sorted and the pairing was not kept, so the two rules differ on at least two of the four. On three programs worked by hand they differ on one.

**Why a row with no coefficients is decided first.** Such rows are not an oddity: a comparison of two curves that are both served flat past the end of their ranges, or of a curve with itself at one point, has no coefficients left. Handed to the library, one that sits at its bound came back with a multiplier of 1.6 that means nothing, and one outside its bound by twice the tolerance stopped the library after 191 iterations with a status short of infeasible, which is a computation error where the program is plainly infeasible. The bound alone decides the row exactly.

**Why whitened coordinates.** The Cholesky factor already exists, and with it the library receives an identity for the quadratic term and one dense row per constraint. Handing it `G` would repeat a factorization and expose it to the conditioning of `G`, which the pivot gate allows up to about `1e10`.

Alternatives not implemented: a solve in the original coordinates; the `quadprog` crate, whose first release is listed under a license the dependency policy does not allow; and warm starts between the solves of a reweighting loop.

## Measurements

One run on 2026-12-13 on a loaded machine. Times are a record, not a threshold; neither solver was profiled.

**Build and audit.** With `default-features = false` the library does not compile on any target: version 0.11.1 names `serde_json::Error` in its error type without the feature that brings `serde_json` in. With its default feature `serde`, which adds `serde-big-array`, the development build of the WASM package compiles for wasm32 and both packages generate. The dependency audit passes: advisories, bans, licenses and sources are clean and the vulnerability scan finds nothing. It prints four duplicate-version warnings for the older versions the library brings (`syn` 1, `thiserror` 1, `thiserror-impl` 1, `web-time` 0.2), which the policy sets to warn. The lock file goes from 313 entries to 330: twelve crates new to the workspace and one more version of five already in it (`itertools`, `syn`, `thiserror`, `thiserror-impl`, `web-time`).

**Results across targets.** Every coefficient of every solved problem has the same bits on the native target (aarch64) and on wasm32 under Node, and every refused problem names the same row: 30 of 30 problems for each candidate in the comparison run, and 31 of 31 for the library as kept. The difference is zero, so the parity tolerance is met.

**The test set at a feasibility tolerance of `1e-9`.** Thirty problems: 24 small ones with two to six coefficients and one to eight rows, of which 20 are feasible; and two grids of thirty points on a five-knot spline, each in three row orders.

| Check | Active set | Library at `1e-12` | Library at its defaults |
| --- | ---: | ---: | ---: |
| Stationarity, worst, relative to the right-hand side | 3.2e-15 | 2.2e-14 | 2.2e-10 |
| Multiplier times slack, worst, same scale | 3.8e-15 | 9.4e-13 | 9.4e-9 |
| Violation of a row, worst | 2.8e-14 | 7.2e-16 | 1.9e-13 |
| Distance from the enumeration of active sets, worst of 20 | 1.4e-14 | 4.6e-12 | 4.6e-8 |
| Difference between row orders, worst | 0 | 1.1e-15 | 7.9e-16 |
| Rows that bind, of 29, on the grid that holds the spline level | 17 | 17 | 0 |
| Rows that bind, of 30, on the grid with a cap | 3 | 3 | 0 |
| Time for one problem, mean over the set | 1.4 us | 34 us | 32 us |

**A problem near the pivot threshold.** Four coefficients, two of whose columns differ by three parts in a hundred thousand, responses of a few hundred, five rows on fitted values. The smallest scaled pivot is 5.2e-10 and the largest coefficient 1.2e7. Both candidates hold the same two rows and leave the same residue: stationarity 1.2e-11 and 6.8e-12, worst violation 4.3e-10 and 4.1e-10. Coefficients of ten million behind fitted values of a few hundred resolve a slack to about `1e7 * f64::EPSILON`, so neither can do better, and below a tolerance of `1e-9` the rows either candidate reports as binding on this problem are rounding.

**Feasibility tolerances from `1e-6` to `1e-12`.** On the 27 feasible problems, the near-threshold one included, with the library at `1e-3` times the tolerance:

| Tolerance | Library returns | Binding rows differ from the active set's |
| ---: | ---: | ---: |
| 1e-6, 1e-8, 1e-9 | 27 | 0 |
| 1e-10 | 27 | 1, the near-threshold problem |
| 1e-11, 1e-12, no floor | 26; one stop with insufficient progress | 0 |
| 1e-11, floor of 1e-13 | 27 | 0 |
| 1e-12, floor of 1e-13 | 27 | 2 |

The active set returned on all 27 at every tolerance. This table was taken before the check of step 6 was added; with it, the near-threshold problem at `1e-12` is a computation error, which a test asserts.

**Two programs of the size of a joint fit**, dense, with random rows that cut off the unconstrained minimizer. At 100 coefficients and 200 rows both find the program infeasible, in 0.018 s and 0.011 s. At 300 coefficients and 600 rows, of which 297 bind:

| | Active set | Library |
| --- | ---: | ---: |
| Time | 3.2 s | 0.36 s |
| Steps or iterations | 613 | 16 |
| Stationarity | 1.5e-13 | 3.5e-13 |

The active set as built formed its basis of held rows again each time it let a row go; an update in place would have cost less. That was not built or measured.

## Limitations and failure behavior

- The computation error is a `RuntimeError` in Python and an error of kind `computation` in WASM. A test in each host raises it through two pins a ten-millionth apart ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)). The error of a tolerance below what the arithmetic resolves is asserted in Rust only, by a unit test that accepts either the error or a fit.
- The library's tolerances are relative to the size of the program, while the feasibility tolerance is absolute on the fitting scale. No factor makes one imply the other; the check of step 6 is what holds the contract. A tolerance below what the arithmetic of the problem resolves is a computation error, not a looser answer.
- The factor `1e-3`, the floor `1e-13` and the dependence threshold `sqrt(f64::EPSILON)` are each the one value tested. None was calibrated beyond the 31 problems.
- The multipliers are not unique when rows that bind depend on one another, and the library returns one set of them. The minimizer and the slacks are unique.
- Equalities that are close to dependent are not solved. Two rows independent by one part in `1e5`, with right-hand sides one apart, gave a solution with a coefficient of `1e5`. By one part in `1e6` and less, down to the dependence threshold of about one part in `7e7`, the library called them infeasible, which is a computation error and names no row. With the right-hand sides a thousandth apart it solved them down to one part in `1e7` and failed the same way below that. Whether the threshold should rise to cover that range, so that such a pair is dropped or reported as inconsistent, was not decided.
- An iteration count of zero does not mean the library was not called: for a program of equalities alone its starting point is already the solution.
- The row an infeasible program names depends on the scaling of the rows: of two rows that ask for opposite things, the one with the shorter whitened normal is named. Multiplying a row and its bound by a constant can change the row named, though never whether the program is infeasible.
- Which rows are reported as binding depends on the tolerance where a slack is close to it. On the two grids of the test set the rows are the same from `1e-6` to `1e-11`.
- Each row is whitened by a triangular solve of the width of the problem, and the rows are handed to the library as a dense matrix. The cost for a joint fit with many rows was measured once, above, on random rows.
- The library reads a clock on every solve, through `web-time` on wasm32. A constrained fit on a wasm32 host with no JavaScript clock was not tried.
- The library compiles only with its `serde` feature, which brings code for reading and writing problems as JSON that the crate does not use.

## Evidence

- Owning [function](../../../../finstack-quant/curve_fit/src/solve/qp.rs): `constrain`, `constrain_within`, `remainder`. The whitening maps in the [system](../../../../finstack-quant/curve_fit/src/solve/system.rs): `Solution::whiten`, `Solution::unwhiten`.
- Unit tests of the function, executed: the conditions of optimality at every solved problem of the set, checked against `G` and `b` assembled apart from the solve; the 24 small problems against an enumeration of every active set by a dense solve of each set's stationarity system, with the four the enumeration finds infeasible refused; rows the unconstrained minimizer satisfies, some inside the tolerance on the wrong side of the bound, return it to the bit with an iteration count of zero; the two grids give one solution and one set of slacks in three row orders to `1e-12`, and the same binding rows from `1e-6` to `1e-11`; equalities that repeat one another give the bits of the program without the repeats; an equality that contradicts those before it is named, a zero row with a bound included; two infeasible programs name the row worked out by hand from the certificate; an inequality with no coefficients leaves the program's solution unchanged to the bit when its bound is met, with a multiplier of zero, and is the row reported when it is not, by twice the tolerance or by a quarter; a pair of nearly dependent equalities is a computation error and a pair a hundred times farther apart is solved; the nearest point of two rows worked by hand; the near-threshold problem at `1e-9` and its refusal at `1e-12`; and an iteration limit of one as a computation error.
- The tests were written after the first candidate, not before both as the implementation plan asks, and were then run over both without a difference in what they assert beyond each candidate's own rule for the row an infeasible program names.
- The comparison of the two candidates and of the two targets was run from temporary code that this record's commit does not contain: a second solver behind the same signature, the same tests run over both, and a report of every coefficient's bits compared between a native test and a wasm32 test. The numbers above are copied from those runs.
- The enumeration and the conditions of optimality are independent of the library and of the whitening. They share the unconstrained solve and the test's own assembly of `G`.
- An outside solver, executed through `fit`: the [reference fixture](../../../../finstack-quant/curve_fit/tests/data/reference/README.md) `constrained_fit.json` holds four fits whose programs are solved by `mgcv::pcls`, an active-set method that shares nothing with this function: 5 to 12 coefficients and 18 to 40 rows, with inequalities, a constant on either side, one equality, and in one program rows at their bound that depend on one another. The function's coefficients, slacks and binding rows agree with it to a few parts in `1e13`, and its multipliers to three parts in `1e11` where they are unique. The numbers are in CURVE-FIT-009.

Not shown: real data; a published example; an outside solver's answer for a program of more than 12 coefficients, for an infeasible program or for one near the pivot threshold; any tolerance factor or floor but the ones chosen; and a wasm32 host other than Node. Programs whose rows come from a spec's constraints, constrained robust fits and joint fits with constraints between cohorts are in CURVE-FIT-009.

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
