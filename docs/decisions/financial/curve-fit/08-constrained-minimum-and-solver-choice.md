# CURVE-FIT-008: The constrained minimum of a solved problem, and the choice of its solver

**Decision status:** Accepted 2026-12-13 — the constrained minimum by the `clarabel` library and the rules around it. The owner confirmed open decision D4 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) with the outcome of its prototype, and the five rules this record adds where the specification is silent or says otherwise (items 3 to 7), and decided two changes the same day: a failed solve is a result and not an error (item 5), and the dependence threshold rises so that nearly repeated equalities are refused by a rule and named (item 3). On 2026-12-22 the owner requested scaling after reviews showed that weight size and response units could decide whether a fit was solved. The 2026-12-28 correction distinguishes unresolved equalities from contradictions. On 2027-01-01 the owner approved the pivot order and cutoff (item 3), program scaling and reduced tolerances (items 4 and 5) and certificate attribution (item 6). Those details had been selected during implementation.

**Implementation status:** Observed in `constrain`, which the fit under rows of [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md) calls with `control.feasibility_tolerance`. The 2026-12-28 correction separates unresolved equalities from proved contradictions (item 3). It does not change the cutoff, pivot order, library tolerances, or certificate attribution. The wasm32 setup now checks for the JavaScript clock before constructing the solver.

**Validation status:** See the [2027-01-01 qualification record](qualification.md) for current evidence and limits.

**Audit date / revision:** Initial audit 2026-12-13. Reviewed 2027-01-01 against the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for the constrained minimum and its solver

1. A solved problem is the minimizer `theta0` of `1/2 theta' G theta - b' theta`, with `G` the penalized matrix its solve factored ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)). Under rows `a' theta >= c` and `a' theta = c` the constrained minimizer is found by the interior point method of the `clarabel` library ([Goulart and Chen 2024](../../../REFERENCES.md#goulart-chen-2024-clarabel)). The in-crate dual active set of [Goldfarb and Idnani (1983)](../../../REFERENCES.md#goldfarb-idnani-1983-dual-quadratic-programming), the other candidate, was built, measured and deleted.
2. The unconstrained minimizer is tried first. When it satisfies every row within the feasibility tolerance it is returned unchanged, to the bit, and the library is not called (the specification's rule).
3. Choose the equality with the largest share of its whitened normal left after projecting out those already chosen (first in declared order on a tie), until none has more than `1e-5` of its normal's length left. The shortest step satisfying the selected rows must leave each omitted row within tolerance. The cutoff was raised from `sqrt(f64::EPSILON)` on 2026-12-13; pivoting by largest share was added while building that change and was confirmed on 2027-01-01. **2026-12-28 correction:** A miss proves a contradiction only for an impossible zero row or an exactly proportional conflict with a selected row. The second row of such a pair is named. Any other miss ends the solve as `stopped` without a feasibility verdict.
4. The program is scaled before the library sees it. The displacement is divided by one hundredth of the step the broken rows ask for, and every row, with its bound, by the largest slack to make up. Multiplying the weights and the penalty by a constant, or stating the response in another unit, then leaves the library's program unchanged. Its gap and feasibility tolerances are `1e-4` times the feasibility tolerance over that largest slack, and no less than `1e-13`; its iteration limit is its default, 200. An `AlmostSolved` answer within ten times those targets is eligible only if every original-unit feasibility check passes, as for `Solved`. Until 2026-12-22 the program was not scaled, the tolerances were `1e-3` times the feasibility tolerance, and such an answer was a failed solve.
5. The library's answer is checked in original units. A row left outside the tolerance, or a stop without a solution or a certificate of infeasibility, is a failed solve: the function returns it as a result that says which of the two it was, and the fit reports it as the outcome `solve_failed` of the cohorts of that problem ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)). A status the library calls "almost" infeasible is such a stop. Until 2026-12-22 an “almost” solved answer was also a stop (item 4). A missing host clock on wasm32 or a library setup rejection is a computation error. Until the owner's decision of 2026-12-13 a failed solve was a computation error that failed the whole call.
6. For a library certificate of infeasibility, use absolute certificate weights. Name the heaviest inequality, first in declared order on a tie, if its weight reaches half the maximum across all rows. Otherwise name the last selected equality reaching that threshold, in pivot order. Before the December change an inequality was named regardless of weight, and a program of equalities alone that the library called infeasible was a computation error.
7. An inequality whose coefficients are all zero is decided by its bound alone and is not handed to the library. The first one its bound leaves outside the tolerance is reported as infeasible, before the equalities are looked at; the others keep a multiplier of zero.

## Scope and actual selection

One function in the solve module, called by the fit under rows (CURVE-FIT-009) and by its own tests. The implementation plan adds the feasibility tolerance to the spec with the solver; it was added with the constraints, its first reader. The rows are plain coefficient vectors over the problem's coefficients with a bound on the fitting scale; what a comparison, a ladder or a grid puts in a row is decided in CURVE-FIT-009, not here. A fit of a spec with no constraint does not reach this function.

## Ordered computation

1. Compute each row's slack at `theta0`: `a' theta0 - c`. An inequality is satisfied when its slack is no less than minus the tolerance, an equality when its slack is within the tolerance of zero. If every row is satisfied, return `theta0`, the slacks, zero multipliers and an iteration count of zero.
2. Find the first inequality with no coefficients whose slack, which is minus its bound, is below minus the tolerance. If there is one, report it as infeasible. Every other inequality with no coefficients is left out of what follows.
3. Whiten each row, by core's forward substitution `solve_lower_triangular`. With `G = D^-1 L L' D^-1` in elimination order (`D` the scaling and `L` the Cholesky factor of CURVE-FIT-005), the coordinates `v = L' D^-1 theta` turn the objective into `1/2 |v - v0|^2` plus a constant, and a row into its normal `n = L^-1 D a`. In the displacement `d = v - v0` the program is

   ```text
   minimize    1/2 |d|^2
   subject to  n' d  = -s0     for an equality
               n' d >= -s0     for an inequality
   ```

   with `s0` the slack of step 1. The quadratic term is the identity whatever the conditioning of `G`.
4. Choose the equalities. Keep for each one what is left of its normal after projecting out the selected unit vectors, and keep the shortest displacement satisfying the selected rows. Choose the largest remaining squared length relative to the row's own, breaking ties in declared order. Reproject it before accepting it; stop when none exceeds `1e-10` (a relative length of `1e-5`). Decide a zero row by its original bound, even when the displacement is nonfinite. For an omitted nonzero row with finite projected slack outside the tolerance, check for a conflicting proportional selected row. Proportionality and bound agreement are tested with exact cross-products of the original coefficients and bounds, not the whitened normals. If no contradiction is established, a nonfinite displacement, nonfinite slack, or unresolved miss stops the solve without calling the library.
5. Scale the program. `miss` is the largest `|s0|` of a row that is not satisfied, of any kind. `reach` is the largest of the length of the displacement of step 4 and, over the inequalities that are not satisfied, `|s0| / |n|`, the shortest step to that row alone. With `length = reach / 100`, write `d = length x`: the library is handed the chosen equalities, in the order chosen, and the inequalities that have coefficients, as dense rows `(length / miss) n` with the bounds `-s0 / miss`, and the identity for the quadratic term. Its gap and feasibility tolerances are `max(1e-4 * tolerance / miss, 1e-13)`, and its reduced ones, at which it reports an answer it cannot improve as almost solved, ten times those. Both `miss` and `reach` are positive here: a row is not satisfied, and were it an equality with every chosen one met exactly, step 4 would have reported it.
6. On a solution `x`, or one almost solved, return `theta0 + D L^-T (length x)`, each row's slack recomputed from those coefficients, and the library's multipliers times `length^2 / miss`, signed so that `G theta - b` is the sum of each row's coefficients times its multiplier. A row outside the tolerance is a failed solve, `row_outside_tolerance`.
7. On a certificate of infeasibility, name the row by item 6. On any other stop, return a failed solve, `stopped`.

## Rationale and alternatives

**The rule that chose the solver.** The specification weighs an in-crate dual active set against `clarabel` and defers to a prototype: the library wins if it builds for wasm32 and meets the parity tolerance of the cross-host tests, `1e-12` relative; the implementation plan adds the dependency audit. All three hold (see Measurements), so the library is kept. The rule is the specification's, and the owner confirmed its outcome on 2026-12-13. The measurements that are not in the rule are recorded so that the choice can be revisited: the library is slower on small programs and faster on large ones, it adds seventeen entries to the lock file, and it has a floor under the tolerance it can serve.

**Why the library does not run at its default tolerances.** An interior point never reaches a bound: at its stop a binding row has a slack of about the gap over the row's multiplier. At the library's defaults of `1e-8` and a feasibility tolerance of `1e-9`, no row of the test grid reads as binding where seventeen do. The specification defines a binding row by the feasibility tolerance, so the library has to run closer than that tolerance. The factor was `1e-3` until 2026-12-22: at it, on programs that were not scaled, the rows that bind at `1e-9` were the same for both candidates on all 27 feasible problems of the set. On scaled programs `1e-3` left a row with a slack of `9.4e-4` a multiplier of `1.3e-8`, which a test holds to `1e-9`; at `1e-4` the test passes. At `1e-5` programs barely outside their rows begin to stop short at a feasibility tolerance of `1e-10`.

**Why an answer just short of the target is accepted.** The target is close to what the library's arithmetic resolves. On one sample its residual stopped at `1.2e-13` against a target of `1e-13`, and the answer, which met the feasibility tolerance in every row, was thrown away as a failed solve. The scaling had made that more frequent on data like it (see Measurements). A higher floor would have stopped every solve earlier and brought back the multipliers of rows with room. The alternative that keeps such an answer a failed solve is a target length of 200: it solves that sample and every other but two pins close together, of which it refuses 2 of 600 falsely and leaves 11 failed solves, where the rule built leaves 7 and refuses none.

**Why the program is scaled.** The solution does not depend on the scale of the weights: multiplied by `c`, with the penalty, they leave the constrained minimizer where it was. The library's program did. The displacement `d` grows with the square root of `c` and the normals shrink by it, and `d` and the bounds grow with the unit of the response, while the library's tests hold absolute amounts. It calls a program infeasible when the weighted normals of a certificate cancel to `1e-8`, which very short normals do on their own; and it calls one solved when the gap is below its tolerance, which a very small program is before a binding row has reached its bound. So weights near `1e8`, which are amounts in a currency, gave false reports that the constraints cannot all hold, weights near `1e-6` gave rows that bind and were not reported as binding, and a spread stated as a decimal gave failed solves (see Measurements).

Two scalars are needed because there are two units. Dividing the displacement alone removes the weights and leaves the bounds in the unit of the response: on the same samples stated as decimals, a few programs still stopped short. The step to the broken rows is used, and not the longest row or the largest bound, because it is what the library has to travel: a row that is met with much room says nothing about it. For equalities it is the step to all of them together, since two that nearly repeat one another ask for a step far longer than either alone. A row met within the tolerance is left out, because a row whose coefficients nearly cancel would otherwise set the scale.

**Why there is a floor.** Asked for `1e-14`, the library stops with insufficient progress on one small problem with an equality, after nine iterations. Asked for `1e-13` it solves all 27. The floor keeps a small feasibility tolerance from asking for what double precision does not give; the check of step 6 then decides whether the tolerance was met.

**Why the equalities are chosen by the largest share left.** Until 2026-12-13 they were taken in the order given, each kept unless what was left of it was shorter than `sqrt(f64::EPSILON)` times itself, on the argument that a rule in the order given can be stated while pivoting among exact repeats hangs on rounding. That rule was wrong on a grid. A comparison held with equality on a stepped grid gives many more rows than the curve has coefficients, in order of `x`, and its first rows are neighbors. Each is independent of those before it by far more than the old threshold, so they were kept, and together they fixed the coefficients through differences of nearly equal rows. The rows after them then missed by more than the tolerance and were reported as contradicting, although one curve meets every row. Measured on the hosts' test design before the change, for a curve held equal to a constant: refused at a feasibility tolerance of `1e-9` on a grid of step 0.5; refused at `1e-4` as well on a grid of step 0.05; and at step 0.5 and `1e-8` handed to the library, which left a row outside the tolerance. Choosing the largest share keeps the chosen rows as far apart as the grid allows, and the same grids are then held to `1e-9` at every step tried (see Measurements). This is the pivoted reduction the specification names, done by Gram–Schmidt in place of QR.

Exact repeats still have a stated rule: if a proportional pair has conflicting bounds and one of its rows is selected, the later of the two is named, regardless of which was selected.

**Why keep the `1e-5` conditioning threshold.** The library called a pair whose normals differed by one part in `1e7` infeasible, but solved it with a coefficient of `1e7` when a nonbinding inequality was added. A difference of one part in `1e5` was the first for which the library solved the pair alone on that design. The cutoff retains that conditioning protection; it does not make distinct rows equivalent.

**Why the certificate names the row.** The library does not say which rows conflict; its certificate is a set of weights on the rows whose weighted normals cancel while the weighted bounds do not. The largest absolute weight supplies a common scale for attribution. The weights depend on how the rows are scaled, which is stated under Limitations. The active set named the row it was taking when the conflict showed, a rule tied to its own order of work. On the four infeasible small problems it named rows 1, 2, 2 and 4 and the library rows 2, 3, 4 and 6; each list is sorted and the pairing was not kept, so the two rules differ on at least two of the four. On three programs worked by hand they differ on one. A certificate may put its weight on equalities: when every inequality carries less than half the largest absolute weight, the last qualifying equality in pivot order is named. The December check used weights written by hand. A reflected conflict now exercises this branch through a public fit (see Evidence).

**Why a row with no coefficients is decided first.** Such rows are not an oddity: a comparison of two curves that are both served flat past the end of their ranges, or of a curve with itself at one point, has no coefficients left. Handed to the library, one that sits at its bound came back with a multiplier of 1.6 that means nothing, and one outside its bound by twice the tolerance stopped the library after 191 iterations with a status short of infeasible, which at the time gave a computation error despite the impossible bound. The bound alone decides the row exactly.

**Why whitened coordinates.** The Cholesky factor already exists, and with it the library receives an identity for the quadratic term and one dense row per constraint. Handing it `G` would repeat a factorization and expose it to the conditioning of `G`, which the pivot gate allows up to about `1e10`.

Alternatives not implemented: a scale for each row, in place of one for all; a solve in the original coordinates; the `quadprog` crate, whose first release is listed under a license the dependency policy does not allow; and warm starts between the solves of a reweighting loop.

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

The active set returned on all 27 at every tolerance. This table was taken before the check of step 6 was added; with it, the near-threshold problem at `1e-12` is a failed solve, which a test asserts.

**Two programs of the size of a joint fit**, dense, with random rows that cut off the unconstrained minimizer. At 100 coefficients and 200 rows both find the program infeasible, in 0.018 s and 0.011 s. At 300 coefficients and 600 rows, of which 297 bind:

| | Active set | Library |
| --- | ---: | ---: |
| Time | 3.2 s | 0.36 s |
| Steps or iterations | 613 | 16 |
| Stationarity | 1.5e-13 | 3.5e-13 |

The active set as built formed its basis of held rows again each time it let a row go; an update in place would have cost less. That was not built or measured.

**Equalities after the changes of 2026-12-13**, at a feasibility tolerance of `1e-9`. The grids are those of the crate's integration test, on a spline of five knots through sixty synthetic rows; the pins are on the hosts' test design, one curve with knots at 1, 3, 5 and 10 and a categorical term.

| Program | Result |
| --- | --- |
| The curve equal to a constant on a stepped grid, steps 2, 0.5, 0.05 and 0.01 | Held; no slack beyond `1e-9`; the fitted values constant within `1e-7` |
| The curve equal to itself at the grid point before, same steps | Held, the same |
| Two pins to values one apart, `1e-9` to `1e-5` apart in `x` | Validation error naming the second |
| Two pins to the same value, `1e-9` to `1e-5` apart in `x` | Validation error naming the second, although a curve meets both |
| Either pair `3e-5` or more apart, up to a hundredth | Fitted; worst slack `1.6e-13` |
| A pin to zero and a pin to `1e9` a thousandth apart | Failed solve, `row_outside_tolerance` |

On the hosts' design a curve held equal to a constant at steps 0.5 and 0.05 is held as well; before the changes both were refused (see Rationale).

**Both targets after the changes.** Eleven programs with equalities, fitted through the Python host on aarch64 and through the WASM host on wasm32 under Node: dense and consecutive equality grids, two and three pins, pins with a floor, a cap and a monotone order. The eight that fit give the same bits for every fitted value, slack, multiplier and largest violation, 1,640 numbers in all; the two refused name the same row in the same words; the failed solve reports the same failure.

**The move to core's triangular solves (2026-12-13).** `Solution::whiten` and `Solution::unwhiten` were loops of the crate's own. They now call core's two triangular solves, which add the products in another order. Against the build before, on aarch64:

- The three cases of the cross-host golden without constraints are unchanged in every bit.
- In its constrained case and in the eleven equality programs above, no outcome, binding flag, refusal or failure changed.
- Fitted values moved by at most `9e-13` relative, slacks by at most `3e-13`, and multipliers by at most `4e-13` relative where the binding rows do not depend on one another.
- In the golden's ladder five adjacent binding rows lie on one knot interval and nearly depend on one another. Their multipliers moved by up to `6e-5` relative while their sum moved by `3e-13`: the multipliers are not unique there, as the limitations say.
- The pin distances of the table above were measured again and the bands are the same.
- Both targets again give the same bits for the eight programs that fit, 1,640 numbers, the same two refusals and the same failure.

**The move to core's pivoted factorization (2026-12-13).** The elimination order, the pivots and the factor now come from one pass of core's `cholesky_pivoted` ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), which adds its products in another order than the crate's loop followed by core's unpivoted factorization. Against the build before, on aarch64:

- In the golden's constrained case and in the eleven equality programs, no outcome, binding flag, refusal or failure changed.
- Fitted values moved by at most `1e-12` relative, slacks by at most `2e-13`, and multipliers by at most `4e-13` relative where the binding rows do not depend on one another.
- The five multipliers of the golden's ladder moved by up to `3e-5` relative while their sum moved by `3e-13`, as at the move before.
- Both targets again give the same bits for the eight programs that fit, the same two refusals and the same failure.
- The unit test of a program near the pivot threshold (two columns that differ by three parts in a hundred thousand, coefficients of ten million) held one sign of a rounding error in two places. A row that holds a multiplier there has a slack of the size of a coefficient times the rounding unit, `2.6e-9`, of either sign; the test compared it with the tolerance of `1e-9` and it fell on the other side (`-8.0e-10` and `4.6e-10` before, `-3.6e-10` and `1.2e-9` now). At a tolerance of `1e-12` the same program was a failed solve with a row left outside the tolerance and is now solved with both slacks inside it. The test now asserts what holds on either side: no row is violated beyond the tolerance, the same two rows hold the multipliers, and a solved program holds no row outside its tolerance.
- Core's solves check the factor on every call. Timed in one session against the loops before, the benchmark's ordered joint fits took 3 percent more at 5 cohorts (4.29 ms against 4.16 ms) and the same at 20 (102 ms).

**The block sums of the joint assembly (2026-12-13).** A joint system now sums each cohort's block on its own before placing it ([CURVE-FIT-007](07-joint-fits-and-shared-terms.md)), which adds the products of a shared coefficient in another order. Against the build before, on aarch64:

- In the golden's constrained case no outcome, binding flag or refusal changed. The eleven equality programs, each of one cohort, give the same bits as before.
- In the golden, fitted values moved by at most `5e-15` relative and slacks by at most `2.2e-13`. The multiplier of the one binding row that depends on no other moved by `1.4e-13` relative.
- The five multipliers of the golden's ladder moved by up to `7.3e-5` relative while their sum moved by `1.2e-12`, as at the two moves before: the multipliers are not unique there.

**The scale of the program (2026-12-22).** One curve of seven knots through 20 to 160 synthetic rows, half of the fits under squared and half under Huber loss: held not to fall, capped, or held by equalities: one or two pins, with and without an order, a cap or a floor, or the curve equal to itself at the grid point before; and joint Huber fits of six cohorts held in order by a ladder. A curve meets the constraints of every one by construction, except for one sample with two pins beyond the data, where the curve is flat, which is refused as contradictory in every column. The last row is 500 programs no curve meets. Counts are fits that ended as a false refusal or a failed solve; for the last row, programs not refused.

| Constraint, fits | Before | Before, weights times `2^30` | Before, response times `2^-14` | After, all three |
| --- | ---: | ---: | ---: | ---: |
| Not falling, 500 | 1 | 356 | 338 | 0 |
| Capped, 500 | 0 | 233 | 319 | 0 |
| Equalities, 500 | 0 | 45 | 1 | 0 |
| Ladder of six cohorts, 200 | 2 | 12 | 61 | 0 |
| Not falling or capped, 4,000 more | 6 | Not run | Not run | 0, at weights as given |
| No curve meets it, 500 | 0 | 0 | 2 | 1 |

- The feasibility tolerance is `1e-9`, multiplied with the response. After the change every number a fit reports is the same to the last digit, up to the factor, for weights times `2^-40` to `2^40` and responses times `2^-14` and `2^13`. At an odd power of two the root of the weights rounds, and values move at rounding level.
- The one program that is not refused ends as `stopped`: two pins `2e-4` apart in value with an order that asks for the reverse. Before the change it was refused at the weights as given.
- A cap set `3e-9` to `3e-2` below the highest value of an unconstrained fit at twelve points, 1,200 fits: 445 failed solves before, none after.
- Two pins `1e-4` to `0.3` apart in `x`, 600 fits: 14 false refusals and 6 failed solves before, 7 failed solves after.
- One sample of 30 rows held from falling, its responses moved by random amounts of `1e-6` to 1, 1,000 fits: 102 failed solves before, 641 with the program scaled and an answer short of the target still refused, none after. The fitted values agree to `5e-11` with those of a target length of 200, at which every one of them reaches the target.
- The target length: at 10 and 30, 6 and 2 of the 500 capped fits and 151 and 13 of the 1,000 fits above stop short; at 100 none; at 300 and 1,000, 5 and 14 of the 600 fits with two close pins are refused falsely.
- The time of the 200 ladder fits and of the 500 fits held from falling did not change beyond the noise of three runs each.

The samples were drawn, and the code before was run, by temporary scripts that this record's commit does not contain.

## Limitations and failure behavior

- An omitted equality is checked against the selected rows, not solved separately. Close pins may still yield `stopped` even when a curve meets them. A general dependence among several rows is not certified by the proportional-pair check; if the reduction cannot resolve it, the fit carries no feasibility verdict.
- No legal public input selects invalid Clarabel dimensions or solver settings. The constructor rejection mapping remains unexercised (see [setup analysis](solver-evidence.md)). Rust, Python and WASM assert `row_outside_tolerance` from pins to zero and `1e9` a thousandth apart, and `stopped` from an unresolved close pair ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)).
- The library's tolerances are relative to the size of the program, while the feasibility tolerance is absolute on the fitting scale. Scaling the program brings them close and does not make one imply the other; the check of step 6 is what holds the contract. A tolerance below what the arithmetic of the problem resolves is a failed solve, not a looser answer.
- The December samples explored a few target lengths, factors and reduced allowances with one floor, dependence cutoff and certificate threshold. The [sensitivity study](solver-evidence.md) extends the comparison. These cases do not establish optimal settings for every design.
- One scale serves every row. A program whose broken rows ask for steps of very different lengths is scaled for the longest.
- The multipliers are not unique when rows that bind depend on one another, and the library returns one set of them. The minimizer and the slacks are unique.
- Equalities just above the threshold are solved with large coefficients: a pair independent by one part in `1e4` whose bounds differ by one gives a coefficient of `1e4`. When the bounds differ by so much that the coefficients cannot place a slack within the tolerance, the solve fails: a pair one part in `1e4` apart with bounds a million apart puts a coefficient at `1e10`.
- An iteration count of zero does not mean the library was not called: for a program of equalities alone its starting point is already the solution.
- Scaling affects which row a certificate names. With two opposing inequalities the shorter whitened normal requires more weight to cancel the other. On a weight tie the first inequality is named. With both kinds of rows the half-weight rule in item 6 applies. Positive scaling preserves mathematical feasibility, but numerical stops and attribution can change.
- Which rows are reported as binding depends on the tolerance where a slack is close to it. On the two grids of the test set the rows are the same from `1e-6` to `1e-11`.
- Each row is whitened by a triangular solve of the width of the problem, and the rows are handed to the library as a dense matrix. The timings above describe the sampled random rows and the implementation then in use.
- Clarabel reads a clock through `web-time` on wasm32. A host that reaches solver setup must provide a working `performance.now()` throughout. A missing clock at entry gives a computation error. Node is the measured host.
- The library compiles only with its `serde` feature, which brings code for reading and writing problems as JSON that the crate does not use.

## Evidence

### 2027-01-01 review

The [Clarabel 0.11.1 study](solver-evidence.md) isolates stopping behavior from the eligibility screen. At length 100, 101, 298, 300 and 300 of 300 rotated equality pairs per decade met the original-unit checks for `delta` from `1e-7` to below `1e-3`. The remaining fraction is `delta / sqrt(1 + delta²)`. One answer in the third band required the tenfold allowance. The selected settings matched all 300 independent SciPy isotonic binding sets. Raising the floor to `1e-12` lost one match.

The [independent public controls](../../../../goldens/data/curve_fit/qp_reference.md) include the published eleven-point isotonic example, a near-threshold design, 17 equalities on three coefficients and two infeasible problems. In the reflected conflict the approved half-maximum rule names the pin at 1, while thresholds of 0.1 and 1 name the floor and the pin at 0.75 respectively. The [stepped-grid study](ladder-evidence.md) adds a 26-coefficient fit against R on measured ozone data.

The [native and WASM comparison](host-evidence.md) repeated the 31-program exercise on the current cases. Across 27 solutions, all 119 coefficients, 264 slacks and 264 multipliers matched bitwise, and all four refusals named the same rows. A missing clock previously caused a trap in Node. The guard reports a setup error only when a solve would require Clarabel. The constructor's own rejection path is distinct from this guard.

### December 2026 evidence

Checks executed on 2026-12-13: the function's fifteen unit tests pass. Its results on 31 problems were identical to the bit on the native target and on wasm32; that comparison was taken before item 7, the last sentence of item 6 and the changes of items 3, 5 and 6, and its harness is gone. The changes of item 3 alter no program with fewer than two equalities; how many of the 31 have two or more was not recorded. After the changes, eleven programs with equalities were run through `fit` in both hosts: eight fits identical to the bit, two refusals naming the same row and one failed solve (see Measurements). Four fits whose rows come from a spec are compared with an outside quadratic programming routine, R's `mgcv::pcls`, through [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md), and pass at unchanged tolerances after the changes. After the change of 2026-12-22 the function's sixteen unit tests and the comparisons with `mgcv::pcls` pass at unchanged tolerances; the two hosts were compared after it through the cross-host golden only. See Evidence for what the tests are independent of.

On 2026-12-30 Python and WASM agreed exactly on the constrained fit's
diagnostics, predictions and published curve. The [transport snapshot](../../../../finstack-quant-py/tests/data/curve_fit_wasm_parity.json)
records the new split of the five non-unique ladder multipliers at
`1.5, 1.6, 2.1, 2.6, 3.0`. The [Python](../../../../goldens/python/test_curve_fit.py)
and [WASM](../../../../goldens/wasm/curve_fit.test.mjs) tests independently
check predictions, the active grid points and the sector premium multiplier
against the same [SciPy reference](../../../../goldens/data/curve_fit/sector_ladder.json).

- Owning [function](../../../../finstack-quant/curve_fit/src/solve/qp.rs): `constrain`, `constrain_within`, `choose_equalities`, `named`, `remainder`. The whitening maps in the [system](../../../../finstack-quant/curve_fit/src/solve/system.rs): `Solution::whiten`, `Solution::unwhiten`, which call core's `solve_lower_triangular` and `solve_lower_triangular_transpose`, the two halves of its `cholesky_solve`.
- Unit tests of the function, executed: the conditions of optimality at every solved problem of the set, checked against `G` and `b` assembled apart from the solve; the 24 small problems against an enumeration of every active set by a dense solve of each set's stationarity system, with the four the enumeration finds infeasible refused; rows the unconstrained minimizer satisfies, some inside the tolerance on the wrong side of the bound, return it to the bit with an iteration count of zero; the two grids give one solution and one set of slacks in three row orders to `1e-12`, and the same binding rows from `1e-6` to `1e-11`; equalities that repeat one another give the bits of the program without the repeats; an equality that contradicts the others is named, a zero row with a bound included; two infeasible programs name the row worked out by hand from the certificate, and the naming rule on weights written by hand, equalities among them; the 24 small problems with weights times `2^-40` to `2^40` and responses times `2^-13` and `2^13` give the verdicts, coefficients, slacks, multipliers and iteration counts of the problems as given, to the bit; a fit of 30 rows held from falling converges at 20 multiples of its weights, at most of which the library stops short of its target (an integration test); an inequality with no coefficients leaves the program's solution unchanged to the bit when its bound is met, with a multiplier of zero, and is the row reported when it is not, by twice the tolerance or by a quarter; a pair of equalities independent by one part in ten million stops the solve when the retained row does not hold the omitted one, is accepted with a multiplier of zero when it agrees, and is solved when independent by one part in ten thousand; the nearest point of two rows worked by hand; the near-threshold problem at `1e-9` and its failed solve at `1e-12`; an iteration limit of one as a failed solve; and a pair of equalities whose bounds put a coefficient at ten billion as a failed solve.
- The tests were written after the first candidate, not before both as the implementation plan asks, and were then run over both without a difference in what they assert beyond each candidate's own rule for the row an infeasible program names.
- The comparison of the two candidates and of the two targets was run from temporary code that this record's commit does not contain: a second solver behind the same signature, the same tests run over both, and a report of every coefficient's bits compared between a native test and a wasm32 test. The numbers above are copied from those runs. The comparison of eleven equality programs after the changes was run from temporary scripts through the two hosts and is not in the repository either; the cross-host golden, which is, compares a constrained joint fit at `1e-12` relative.
- The active-set enumeration is independent of the library and of the whitening. It shares the unconstrained solve and the separate assembly of `G`.
- For the 2026-12-28 regression, a constant curve meets both close equal-target pins, including when the response is expressed in decimal units. An increasing straight line meets both close distinct-target pins and the order. The conditioning gate stops those solves without asserting infeasibility. A point pinned to two distinct values and an exactly proportional conflicting pair still produce a validated refusal.
- In the overflow regression, `1e-150 x = 1e12` has a finite solution. The original calculation overflowed in the displacement. As of 2027-01-01 the solver preserves the exponent through that operation, but the required dual of `1e312` exceeds binary64 range. The reduction reports `stopped` with `0 = 0` alongside it, and names `0 = 1` as contradictory when that row is also present.
- An outside solver, executed through `fit`: the [reference fixture](../../../../goldens/data/curve_fit/README.md) `constrained_fit.json` holds four fits whose programs are solved by `mgcv::pcls`, an active-set method that shares nothing with this function: 5 to 12 coefficients and 18 to 40 rows, with inequalities, a constant on either side, one equality, and in one program rows at their bound that depend on one another. The function's coefficients, slacks and binding rows agree with it to a few parts in `1e13`, and its multipliers to three parts in `1e11` where they are unique. The numbers are in CURVE-FIT-009.

Outside the December checks: real data; a published example; an outside solver's answer for a program of more than 12 coefficients, for an infeasible program or for one near the pivot threshold; any tolerance factor, floor or dependence threshold but the ones chosen; a program built through the library whose certificate names an equality; an equality grid on a design other than the hosts' test design and the crate's own; and a wasm32 host other than Node. Programs whose rows come from a spec's constraints, constrained robust fits and joint fits with constraints between cohorts are in CURVE-FIT-009.

## Follow-up tracking

See the [qualification record](qualification.md) for the evidence by item and the [follow-up register](../FOLLOW_UPS.md) for current counts.
