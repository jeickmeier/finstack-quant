# CURVE-FIT-009: Comparisons, ladders and grids, and the fit under their rows

**Decision status:** Accepted 2026-12-13 — comparisons, ladders and grids, the fit under their rows, and what is reported, as built. The owner confirmed the design of open decision D9 of the [toolkit specification](../../../plans/todo/CURVE-FITTING-TOOLKIT-SPEC.md) (each template and grid states what an order compares and where, and nothing is defaulted), notes N10, N13 and N14, and the rules marked *Added here* below, which the specification leaves open or states differently. The owner decided three changes the same day, stated below as changed: a failed constrained solve is the outcome of its cohorts and not an error (item 15), the largest violation of an equality is measured at its own points (item 12), and a published curve carries what each comparison came to (item 16). The production ladder's template and grid are not chosen: D9 leaves both to the owner, and the crate has no default for either. Acceptance is of the rules; the evidence is synthetic and its limits are below.

**Implementation status:** Observed. A model spec names constraints, `fit` holds every problem to the rows they give, the diagnostics report each comparison, and the published curve lists each comparison's outcome, in Rust, Python and WASM. The constrained minimum of [CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md) is reached by fits. Items 10, 12, 15 and 16 are as changed on 2026-12-13.

**Validation status:** Checks executed on 2026-12-13: the crate's 219 tests, the Python and WASM host tests, and a cross-host golden that holds a constrained joint fit and a refused one. Four constrained fits on fixed grids are compared with an outside quadratic programming routine, R's `mgcv::pcls`, and pass at unchanged tolerances after the changes of that day; see Measurements and Evidence.

**Audit date / revision:** 2026-12-13, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for comparisons, ladders and the fit under their rows

1. **A constraint compares two hypothetical observations on the fitting scale, never coefficients** (the specification's rule). A comparison has a high side, a low side, a grid, a relation (`ge` or `eq`) and a gap, and asks that `high - low` be at least the gap, or equal to it, at every point of the grid. A side is a row template, which is a cohort and the way each categorical term enters, or a constant. A ladder stands for several comparisons.
2. **Every categorical term is stated in every template** (D9). It enters as `average`, which contributes zero and is the cohort's own weighted-average mix; as one `level`; or as a `mix` of shares (N10). *Added here:* shares are finite and not negative and sum to one within `1e-9`.
3. **A level the term did not see for the template's cohort** follows the term's `unseen` policy. *Added here:* under `zero` it contributes zero and the comparison is enforced; under `error` the comparison has no rows and is reported as skipped with the reason `unseen_level`. The specification does not say.
4. **A fixed grid is the listed points. A stepped grid is built from the data** over the overlap or the union of the two sides' supported ranges: both ends of the span, every knot strictly inside it and a point every `step` from the lower end (the specification's rule). The knots are those of both sides' cohorts, which differ when knots are chosen by support ([CURVE-FIT-010](10-support-based-knots.md)). *Added here:* it also holds each end of a side's range that lies strictly inside the span; a point closer than `1e-6` of the span to one already taken is not added, taking the span's ends first, then the range ends, then the knots, then the steps; and a grid of more than 10,000 points is a validation error raised by the fit.
5. **Pairing.** `same` reads both sides at each grid point. `consecutive` reads the high side at each point and the low side at the point before it. A grid that gives no pair has no rows, and the comparison is reported as skipped with the reason `empty_grid`.
6. **A ladder** names cohorts in order and, optionally, one categorical term with its levels in order. It stands for the `ge` comparisons of each level against the one before it inside each cohort, and of the first level of each cohort against the last level of the cohort before it, each with the ladder's name, grid and gap (the specification's rule). *Added here:* the `within` field is written in every ladder and takes `null` for an order across cohorts alone. *Added here:* a step of the ladder that is skipped does not link the two cohorts around it (the proposal of note N12, which the specification leaves open).
7. **Rows are built after the terms are prepared.** Each grid row is the high side's design row at its point minus the low side's at its point, each read through the design's own clamp to its cohort's range, so a row compares the values that are served. A constant side moves to the bound.
8. **The fit under rows** (N13). A problem is fitted without its rows first. If that fit satisfies every row within the feasibility tolerance it is the result, unchanged to the bit. Otherwise the rows are applied to its last solve by the constrained minimum of CURVE-FIT-008. Under the Huber loss the scale and threshold stay those the unconstrained fit froze; the robustness weights are recomputed at the constrained coefficients, the weighted system is solved and constrained again, and this repeats until the largest relative coefficient change is no more than `control.tolerance`. *Added here:* the reweighted solves of both stages count against the one `control.max_iterations`, `iterations` reports their total, and a fit that runs out reports `not_converged` and no coefficients.
9. **A problem that does not converge without its rows is not tried with them.** *Added here:* comparisons that name one of its cohorts are reported as skipped with the reason `cohort_not_fitted`, the reason also given for a cohort that was left out of the problem.
10. **Rows no coefficients satisfy are a validation error** that names the constraint, its two sides and the grid point of the row CURVE-FIT-008 names. *Added here:* a refusal under new robustness weights, of rows the solve before it satisfied, is not a validation error but the failed solve of item 15, with the failure `stopped`: the points the rows allow do not depend on the weights.
11. **The diagnostics report every comparison** in declared order, each ladder replaced by its comparisons: the comparison itself, whether it was enforced or why it was skipped, and for each grid row where the two sides are read, the slack `high - low - gap`, whether the row binds and its multiplier. A row binds when its slack is within the feasibility tolerance of zero. *Added here:* a row that holds no coefficient never binds, and a row that does not bind reports a multiplier of zero.
12. **The largest violation** is reported for every enforced comparison. For an order (`ge`) it is measured on a finer grid over the union of the two ranges (the specification's rule). *Added here:* the finer grid is the comparison's own points and both ends of each side's range, with every interval cut into eight equal steps; under `consecutive` its neighboring points are compared with an eighth of the gap. For an equality it is measured at the comparison's own points, where it is the largest absolute slack of its rows read from the served curves (the owner's decision of 2026-12-13; the specification asks for the finer grid for every constraint).
13. **Degrees of freedom are those of the unconstrained formula, with the count of binding rows beside them** (N14). *Added here:* the count is the field `binding_rows` of each cohort's summary and is the count of the cohort's problem, so the cohorts of a joint fit report one number.
14. **`control.feasibility_tolerance`** is a required field: finite, positive, an absolute amount on the fitting scale (the specification's rule).
15. **A failed constrained solve is an outcome** (the owner's decision of 2026-12-13). When CURVE-FIT-008 returns a failed solve, at the first application of the rows or at a later reweighting, the cohorts of the problem end as `solve_failed` with the failure, `stopped` or `row_outside_tolerance`. They report no coefficients, degrees of freedom or binding rows, are not predicted or published, and comparisons that name them are reported as skipped with the reason `cohort_not_fitted`. The other problems of the fit are not affected; the cohorts of a joint fit share the outcome. Until that decision it was a computation error that failed the whole call.
16. **A published curve carries what each comparison came to** (the owner's decision of 2026-12-13). Its `constraints` field lists every plain comparison in declared order, each ladder replaced by its comparisons: the comparison itself, whether it was enforced or why it was skipped, and its largest violation. Each entry is the comparison's entry in the diagnostics without its grid rows. The strict loader holds the list to the spec's comparisons, in order, and the largest violation to a finite number that is not negative for an enforced comparison and to none for a skipped one.

## Scope and actual selection

Every fit of a spec that names a constraint. Under the `independent` and `pooled` cohort modes a comparison may name one cohort: its curve against a constant, against itself at neighboring points, or at one mix against another. Under `joint` it may name two, and a ladder any number. The transform is the identity, the only one the crate has, so the fitting scale is the response's own.

The production ladder's template (each cohort's average mix or a like-for-like observation) and its grid (overlap or union) are the owner's choice under D9 and are not made here: the spec states both in every constraint, and the crate has no default for either.

A published curve embeds the spec and so the constraints it was fitted under, each cohort's summary carries `binding_rows`, and its `constraints` list says what each comparison came to (item 16). It does not carry the grid rows.

## Ordered computation

For each problem (one cohort, or the fitted cohorts of a joint fit) and each plain comparison whose cohorts are all in the problem, in declared order:

1. Resolve each side. A row template becomes one coefficient vector over the cohort's categorical columns: zeros for `average`, the level's coded row for `level`, the share-weighted sum of coded rows for `mix`. A level that cannot be served under the `error` policy ends the comparison as skipped.
2. Take the overlap and the union of the sides' supported ranges; a constant side has none, and both are then the other side's range.
3. Build the grid by item 4 and pair its points by item 5. No pair ends the comparison as skipped.
4. For each pair `(x_high, x_low)` append the row `h(high, x_high) - h(low, x_low)` with the bound `gap + constant(low) - constant(high)`, as an equality under `eq`. `h` is the spline's row at the point clamped to the cohort's range, with the template's categorical vector.

Then, for the problem:

5. Fit without rows ([CURVE-FIT-004](04-huber-scale-threshold-and-reweighting.md), [CURVE-FIT-005](05-penalized-solve-and-identifiability.md), [CURVE-FIT-007](07-joint-fits-and-shared-terms.md)). An outcome other than `converged` is the result.
6. Apply the rows to the last solve of that fit (CURVE-FIT-008). A refusal is the error of item 10, and a failed solve the outcome of item 15. If the solver was not called, or the loss is squared, the result is that minimum.
7. Otherwise repeat: stop as `not_converged` if the count of reweighted solves has reached `max_iterations`; add one to the count; compute the robustness weights at the constrained coefficients with the frozen thresholds; solve the weighted system; apply the rows, ending with the outcome of item 15 on a failed solve or a refusal; stop when the largest absolute change of a coefficient, over the largest absolute coefficient, is no more than `tolerance`.
8. Report each row's slack and multiplier from the last constrained minimum, with the multiplier set to zero unless the row binds. Report `max_violation` from the served values: `max(0, gap - difference)` on the finer grid under `ge`, and `|difference - gap|` at the comparison's own points under `eq`.

A comparison no converged problem reported is listed as skipped.

## Rationale and alternatives

**Why the range ends are grid points.** A served curve is the spline inside its cohort's range and flat outside it, so over the union of two ranges the difference of two served curves changes form at the inner range ends as it does at a knot. The specification asks for the knots because an order can hold on a coarse grid and fail between its points; the same holds at a range end. Over the overlap the inner ends are the span's ends and nothing changes.

**Why near-equal points are merged.** A step from the lower end can land a rounding error from a knot or from the upper end: `0.5 + 7 * 0.1` is one unit in the last place above `1.2`. Under the `consecutive` pairing two such points make a row whose coefficients are rounding noise, which reads as binding or, with a positive gap, as infeasible. The tolerance is the one [CURVE-FIT-006](06-tabulation-node-merge-and-serving.md) uses for nodes, by the same argument. It is not calibrated for grids.

**Why the unconstrained fit is not skipped when rows are present.** The specification freezes the scale from the unconstrained robust fit and wants a fit whose rows do not bind to be that fit exactly. Both need it.

**Why one budget.** A spec states one `max_iterations`. Two budgets would let a constrained fit run twice the count its spec states, and `iterations` would need two numbers.

**Why a non-binding row reports a multiplier of zero.** The interior point method leaves a small positive weight on a row with slack: up to `1.6e-11` on the test problems. Reported as it stands, it reads as a row that pushes on the fit.

**Why `unseen_level` is a skip under `error` and a zero under `zero`.** The template row is built by the code that predicts. Under `zero` a prediction for that level is the cohort's average, and the comparison is of that value. Under `error` a prediction is an error, and there is no value to compare; raising would fail every cohort's fit for one template, where the specification makes what one cohort cannot support an outcome.

**Why an equality is measured at its own points.** The specification asks for the largest violation "on a finer grid over the union of the two ranges" for every constraint. For an order that is what the grid misses. For an equality it measured something the constraint never asked for: the distance of the curve from the pinned value everywhere else, a large number for a pin that is met exactly. The specification's wording was kept and the number documented until the owner decided, on 2026-12-13, that an equality is measured at its own points. The number is now at rounding level for an equality that is held, and says nothing about the curve between the points of an equality's grid, where nothing holds it.

**Why a failed solve is an outcome.** Everything else one cohort cannot support is an outcome of that cohort: no rows, too few distinct `x`, too few knots, a rejected pivot, an exhausted budget. A solve the constraints defeat was the one exception, and under the `independent` mode it lost every cohort's fit for one cohort's arithmetic. The cohort converged without its rows; that fit is not served, because it does not hold the constraints the spec asks for.

**Why the published curve lists the comparisons.** A stored curve embeds its spec, so a reader sees the constraints it was fitted under, but could not tell an order that was enforced from one skipped because a cohort did not fit. The list answers that without the grid rows, whose number grows with the grid.

Alternatives not implemented: a default template or grid; a ladder step that links across a skipped cohort; rows at the mean response of a transformed fit (note N11, for a transform the crate does not have); a warm start of the solver between reweightings; a restricted definition of the degrees of freedom; and the grid rows of each comparison on the published curve.

## Measurements

Synthetic data; one machine (Apple M5 Max), 2026-12-13.

**Reweighted solves of a constrained Huber fit.** A spline of five knots through sixty rows that dip in the middle, three of them far off the curve, held not to fall between thirty grid points (29 rows), at a feasibility tolerance of `1e-9`. The total count includes the unconstrained fit's.

| `tolerance` | Unconstrained | Constrained, total |
| ---: | ---: | ---: |
| `1e-6` | 10 | 19 |
| `1e-8` | 14 | 26 |
| `1e-10` | 17 | 33 |
| `1e-12` | 21 | 40 |

At each tolerance no row was left below `-1e-9`, at least one was within `1e-9` of zero, and reweighting once more at the result moved no coefficient by more than the tolerance.

**The same close to the pivot threshold.** A design with two nearly collinear columns: smallest scaled pivot `5.6e-10` against a threshold of `1e-10`, coefficients near `3.7e5`, five rows.

| `tolerance` | Feasibility tolerance | Unconstrained | Constrained, total |
| ---: | ---: | ---: | --- |
| `1e-6` | `1e-6` | 16 | 46 |
| `1e-8` | `1e-6` | 38 | 79 |
| `1e-10` | `1e-6` | 193 | 7,745 |
| `1e-8`, `1e-10` | `1e-9` | 38, 193 | A failed solve, measured when it was still a computation error: one row left at `-1.1e-9` and `-1.3e-9` |
| `1e-12` | any | Not converged in 20,000 | Not tried |

**Cost** ([bench notes](../../../../finstack-quant/curve_fit/benches/README.md)). Joint fits of 5 and 20 cohorts held in order by a ladder on a union grid, 112 and 532 rows of which 15 and about 230 bind: 4.3 ms and 100 ms under squared loss against 0.26 ms and 1.6 ms without the ladder, and 11 ms and 461 ms under the Huber loss against 1.2 ms and 8.7 ms. One constrained solve is about 3.6 ms and 99 ms, nine tenths of it inside the library; the Huber fits make three and five. These were timed on 2026-12-13 after the grid took both ends of its range, after the rows were whitened by core's triangular solves ([CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md)), after the solve moved to core's pivoted factorization and after the cost changes of that day ([bench notes](../../../../finstack-quant/curve_fit/benches/README.md)); the last two shortened the fits without the ladder, which had read 0.50 ms and 4.4 ms and 1.9 ms and 13 ms, and left the constrained solves as they were.

**Against an outside solver** ([fixture notes](../../../../finstack-quant/curve_fit/tests/data/reference/README.md)). Four synthetic fits solved in R by `mgcv::pcls` on rows R writes from its own basis. The tolerances in the right-hand column were written into the generator before the crate was run against its file. Differences are the worst over the case, relative to the largest fitted value, or for multipliers to the largest multiplier. They were measured before the move to core's triangular solves on 2026-12-13, which moved constrained fits at rounding level; the three tests pass at the same tolerances after it.

| Case | Coefficients | Rows | Rows at their bound | Served and fitted values | Slacks | Multipliers | Tolerance |
| --- | ---: | ---: | --- | ---: | ---: | ---: | --- |
| `order`: three cohorts, joint, two comparisons | 12 | 18 | 2, independent | 2.0e-15 | 1.1e-15 | 1.7e-13 | 1e-8; 1e-6 |
| `shape`: one curve not falling, capped, pinned | 5 | 21 | 3, independent | 1.4e-14 | 6.5e-15 | 2.9e-11 | 1e-8; 1e-6 |
| `dense`: the same, nine knots, a finer grid | 9 | 40 | 8, of rank 7 | 1.2e-13 | 3.3e-14 | Not unique | 1e-8 |
| `huber`: one curve not falling, Huber loss | 5 | 19 | 1 | 1.2e-15 | 4.7e-16 | Not compared | 1e-7 |

The same rows read as binding in the crate and in the reference in every case. In `dense` the largest slack of a row that binds is `1.4e-13` and the smallest of a row that does not is `1.6e-4`, so the count does not hang on the feasibility tolerance of `1e-9`. In `order` two grid points lie outside one cohort's range, where the reference holds `x` to the range before it evaluates. In `huber` the reference loop is a second implementation of the written procedure, the scale kept from the fit without rows included, so the first number shows two implementations agree; the independent part is base R's barrier method minimizing the Huber objective under the rows at the frozen threshold, from which the crate's curve differs by `1.2e-9` against a tolerance of `1e-4`. Inside the generator `pcls` agrees with a direct solve on the rows it leaves at their bound to rounding, and with the barrier method to `1.1e-7`, `9.3e-9` and `6.4e-6` on the three squared-loss cases, the last being the one with dependent rows.

**The cross-host golden.** Two fitted cohorts, a shared categorical, Huber loss: 12 reweighted solves without constraints and 30 with three. The ladder gives 30 rows over the union of the two ranges, of which 5 bind; the gap inside the shared term binds at its one row; the monotone comparison does not bind.

## Limitations and failure behavior

- A constraint holds at its grid points. Between them, and for a fixed grid beyond them, nothing holds it; `max_violation` is the measure.
- `feasibility_tolerance` is absolute and cannot sit below the rounding of the fitted values. The second table shows it: `1e-9` against coefficients near `3.7e5` is about a dozen units in the last place, and the constrained minimum fails its own check. The cohort then ends as `solve_failed`, and under `joint` every fitted cohort does. Its fit without the rows converged and is not kept.
- Equalities at nearly one point are read as one equality. Two pins on the hosts' test design: up to `1e-5` apart in `x` the second is named in a validation error, whether the two values are one apart or the same, and from `3e-5` apart the curve passes through both. For two pins to the same value that refuses a pair a curve could meet; the rule and its cost are in CURVE-FIT-008. The band is that of one synthetic design.
- The failed solve is reached in tests by a pin to zero and a pin to a billion a thousandth apart, which no real spec would state, and by a unit test on the design close to the pivot threshold that accepts either a failed solve or a fit. The failure `stopped` is not reached through a fit by any test.
- Close to the pivot threshold the constrained reweighting contracts slowly: 7,745 solves for a tolerance of `1e-10` where the well-conditioned case takes 33. A budget set from unconstrained counts can run out.
- The outside solver covers four synthetic fits of at most three cohorts, each on a fixed list of points with no categorical term. The stepped grid and its merge rule, the expansion of a ladder, a template with a level or a mix, a shared term under rows and the `consecutive` pairing with a gap are checked against direct evaluation of the served curves and against the unconstrained fit, not against it.
- Under `consecutive` with a gap that is not zero, the finer grid asks every eighth of an interval for an eighth of the gap, which is the grid's requirement only on the grid's own intervals. Beyond a fixed grid's points, and on an interval a range end splits, the number is larger than any row asks for.
- `max_violation` of an equality is measured at its own points and says nothing between them.
- Multipliers are not unique when binding rows depend on one another, which a grid denser than the spline makes the normal case. They are those of the last solve, at its robustness weights.
- Which rows read as binding depends on the feasibility tolerance where a slack is close to it.
- The row an infeasible set names depends on how the rows are scaled (CURVE-FIT-008), so on the grid.
- A comparison under the `error` policy is skipped where the same comparison under `zero` is enforced at a different value. A spec that moves a term from one policy to the other changes which constraints hold.
- A skipped ladder step leaves the cohorts around it unordered with respect to each other.
- A published curve says which comparisons were enforced or skipped and their largest violation. It does not hold the grid rows, so not which rows bind.
- The solver is started from nothing at each reweighting. The cost grows faster than the coefficients and the rows together: 25 times for 3.8 times the coefficients and 4.8 times the rows.
- A stepped grid of more than 10,000 points is refused by the fit, not by the spec's validation, because the span is known only from the data.
- The mix tolerance `1e-9`, the merge tolerance `1e-6`, the cap of 10,000 and the eight steps of the finer grid are each the one value tried.

## Evidence

- Owning code: the [wire types, their rules and the ladder's expansion](../../../../finstack-quant/curve_fit/src/constraint/spec.rs); the [rows, the grids and the report](../../../../finstack-quant/curve_fit/src/constraint/rows.rs); the [fit under rows](../../../../finstack-quant/curve_fit/src/solve/irls.rs) (`solve_problem`, `constrained`); the [template rows](../../../../finstack-quant/curve_fit/src/design.rs) (`template`, `template_row`); and the [fit's use of them](../../../../finstack-quant/curve_fit/src/fit.rs).
- Unit tests, executed: the stepped grid's points, its range ends, its merge of a rounded step and its cap; a robust fit under rows at four tolerances; rows the fit satisfies leave it unchanged to the bit; squared loss under rows is one constrained solve; the two stages share one budget; the near-threshold design at a loose and a tight tolerance, and at a feasibility tolerance of `1e-9`, where the test accepts either a failed solve or a fit with no row outside the tolerance; rows no point satisfies; and a problem the data does not identify.
- Integration tests on synthetic cohorts, executed: an order across three cohorts holds at every grid row of the served curves, the shorter range's end and the knots among them, and binds where the shorter cohort is served flat; the reported violation equals a direct evaluation on the finer grid; an `average` template and a like-for-like template give different fits when the mixes differ; a ladder with `within`; a shared term cancels when both sides state it alike and moves every cohort when they do not; a curve held monotone, not negative and pinned; constraints that do not bind leave squared and Huber fits identical to the bit; a robust fit under binding rows converges inside its budget; independent cohorts each under their own constraints; the three skip reasons; infeasible rows, contradictory pins and a step too fine; two pins a billionth and a ten-millionth apart, which are a validation error naming the second with and without an order beside them, and a thousandth apart, which are a fit; an equality held on grids of four steps, at the same point and at consecutive points; a cohort whose constrained solve fails beside two that fit and are unchanged to the bit, and the same under `joint`, where every cohort has the outcome; an equality's largest violation at its own points; a published curve's list of comparisons, enforced and skipped, and its check on load; and a constrained fit published and reloaded.
- Spec tests, executed: the wire shape, unknown fields and tags, each structural rule, the joint-mode rule, and numbers that are not finite.
- Hosts, executed: Python and WASM tests of a binding constraint, a skipped comparison, the two refusals, the refusal of two pins a ten-millionth apart, an equality on a grid denser than the spline, a failed solve beside a cohort that fits, the published list of comparisons and the spec's rules; a cross-host golden of a constrained joint fit and of a refused one, compared at `1e-12` relative.
- Reference fixture, executed: three tests compare the four cases of `constrained_fit.json` with the crate at the tolerances the file states: the fitted and served values, each row's slack, which rows bind, the multipliers where the reference has them, and for the Huber case the scale, the threshold and the barrier minimizer's curve. The reference never forms the crate's coefficient layout, its grid, its whitening or its solver's problem; it shares the written rule that a served curve is flat outside its cohort's range, and under the Huber loss the written loop.
- The served-value checks are independent of the rows: they read the published curve through `value`. They share the fit. The golden shows that the hosts agree and adds no reference.

Not shown: real data; an outside solver's answer for a stepped grid, a ladder, a template with a level or a mix, a shared term under rows or more than three cohorts; a failed solve on data a real spec would state, or of the kind `stopped` through a fit; the computation error, which no input is known to cause; a transform other than the identity; a constrained fit of more than 20 cohorts; and the reweighting's rate of contraction, which was counted and not derived.

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
