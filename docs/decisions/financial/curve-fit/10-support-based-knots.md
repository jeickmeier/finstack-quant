# CURVE-FIT-010: Knots chosen for each cohort by the support of its rows

**Decision status:** Accepted 2026-12-13 — knots chosen for each cohort by the support of its rows. The owner stated the four points of note N1 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) (items 1 to 4), confirmed the rules marked *Added here* (items 5 to 12), and decided one change, all on that day: each cohort's summary lists the knots it kept (item 13). The production candidate list and count are not chosen: the crate has no default, and the values in its example are illustrative. Acceptance is of the rule as built; the evidence is synthetic and its limits are below.

**Implementation status:** Observed. A spline term may state `support` knots, `fit` chooses each cohort's knots before the cohort enters a problem, and a cohort that keeps fewer than three is reported, in Rust, Python and WASM.

**Validation status:** Checks executed on 2026-12-13: the crate's 219 tests, the Python and WASM host tests, and a cross-host golden that holds a fit on chosen knots and one where no cohort keeps three. The rule is checked against counts made by hand; it has no outside reference. See Evidence.

**Audit date / revision:** 2026-12-13, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for knots chosen by support

A spline term states `knots` as `fixed`, which is [CURVE-FIT-001](01-natural-cubic-spline-and-curvature-penalty.md), or as `support` with a list of `candidates` and a `min_count`. Both fields are required and neither has a default. Under `support` each cohort is fitted on the candidates its own training rows support.

Decided by the owner:

1. **Rows are counted.** The measure of support is the number of the cohort's training rows, whatever their weights.
2. **A candidate's neighborhood runs from midpoint to midpoint.** Each candidate owns the interval of `x` from the midpoint with the candidate below it to the midpoint with the candidate above it.
3. **Every knot lies inside the data.** A candidate outside the smallest-to-largest `x` of the cohort's rows is dropped.
4. **A candidate is kept when its interval holds at least `min_count` rows, and a cohort needs three.** A cohort that keeps fewer than three knots is reported as `unidentified`.

Added here, where the four points leave a choice, and confirmed by the owner on 2026-12-13:

5. *Added here:* **the intervals are cut once, from the whole candidate list.** A candidate that is dropped keeps its interval. The rows in it are not counted for a neighbor, and no candidate is reconsidered after another is dropped.
6. *Added here:* **the first interval has no lower end and the last has no upper end.** A row below the first midpoint counts for the first candidate and a row from the last midpoint up counts for the last.
7. *Added here:* **a row exactly on a midpoint counts for the candidate above.** Each interval holds its lower end and not its upper end.
8. *Added here:* **a candidate equal to the smallest or the largest `x` is inside the data.** Item 3 drops a candidate that is outside; one on the end is kept if its interval holds enough rows.
9. *Added here:* **the candidates are finite, strictly increasing and at least three, and `min_count` is at least one.** A spec that breaks one of these is refused before any data is read.
10. *Added here:* **support knots belong to a spline of scope `per_cohort`.** A `shared` spline is one curve on one set of knots, so a spec that gives it support knots is refused.
11. *Added here:* **the outcome of item 4 has its own check, `knots`.** It is decided after the `distinct_x` check of [CURVE-FIT-005](05-penalized-solve-and-identifiability.md) and before any solve. Such a cohort takes no part in a joint problem, as a cohort with no rows or one distinct `x` takes none ([CURVE-FIT-007](07-joint-fits-and-shared-terms.md)).
12. *Added here:* **a stepped constraint grid holds the knots of both sides' cohorts.** [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md) asks for every knot strictly inside the span; with knots per cohort those are the knots of the high side's cohort and of the low side's, each once.
13. **The kept knots are listed** (the owner's decision of 2026-12-13). Each cohort's summary has `knots`, ascending, in the diagnostics and on the published curve: the candidates its rows support, or the spec's fixed knots as they are. A cohort refused by the `knots` check lists the fewer than three it kept, and a cohort with no rows lists none. On load, a converged cohort's knots number at least three and each is one of its curve's nodes ([CURVE-FIT-006](06-tabulation-node-merge-and-serving.md)).

## Scope and actual selection

Every fit whose spline states `support` knots, under the `independent`, `joint` and `pooled` cohort modes. A pooled fit has one cohort, so its knots are chosen from every row.

The candidate list and the count are the spec author's. The crate recommends none. The example spec in the crate's README, its fixture and its schema states ten candidates from 0.5 to 30 and a count of five. Those numbers are illustrative: they were written for the example and come from no methodology. The source note this toolkit was specified from says only that its configuration uses support-based knots.

The specification's own example still shows fixed knots. The implementation plan asks for that example to be restored when this work lands; the specification document was not edited, and the crate's example was changed instead.

## Ordered computation

The code and the host documentation call a candidate's interval its cell. For each declared cohort, after the `no_data` and `distinct_x` checks and before its weights are scaled:

1. Compute the midpoints of neighboring candidates as `0.5 * a + 0.5 * b`.
2. For each training row of the cohort, find the number of midpoints at or below its `x`. That number is the index of the candidate the row counts for. Track the smallest and the largest `x`.
3. Keep each candidate that is at least the smallest `x`, at most the largest, and counted for by at least `min_count` rows.
4. With fewer than three kept, report the cohort as `unidentified` with the check `knots` and leave it out. Otherwise build the natural cubic basis of CURVE-FIT-001 on the kept candidates.

From there the cohort is fitted as a fixed-knot cohort on those knots. Its spline has one coefficient per kept knot, so the cohorts of one fit can differ in their coefficient counts. Its nodes ([CURVE-FIT-006](06-tabulation-node-merge-and-serving.md)) are the kept knots and the two ends of its range.

Under `fixed` knots step 4's basis is the same for every cohort and steps 1 to 3 do not run.

## Rationale and alternatives

**Why the choice is made before the terms are prepared.** The implementation plan places the rule in the spline's `prepare`. A cohort that keeps fewer than three knots must be an outcome, and in a joint fit it must be left out of the problem with its rows, which is decided where cohorts are admitted. The rule therefore runs there, and `prepare` receives the basis.

**Why the intervals are cut once.** Recutting after a drop would hand a dropped candidate's rows to its neighbors, and whether a candidate is kept would then depend on the order in which others are dropped. One pass has one answer. Its cost is the first limitation below.

**Why a midpoint row goes up.** A row must count once. Either side would do; the upper side makes every interval closed below and open above, the same way round as the first interval's open lower end. A unit test pins the side. The golden has rows of one cohort exactly on two midpoints, but both of its fits keep the same knots whichever side those rows count for, so it does not.

**Why `knots` is a separate check.** `distinct_x` says the rows cannot fix a line. `knots` says the rows could carry a curve and the spec's candidates and count leave none: the remedy is in the spec, not in the data. A reader of the diagnostics needs to tell them apart.

**Why a shared spline is refused.** Each cohort would choose different knots for one curve. A rule for combining them (the candidates any cohort supports, or all of them) is a different rule from the one approved, and nothing asked for it.

**Why both sides' knots enter a constraint grid.** The difference of two served curves changes form at a knot of either. A grid built from one side's knots would miss the points where the other side's curve can turn.

Alternatives not implemented: counting weight in place of rows; intervals of a fixed width; recutting the intervals after a drop; a minimum count per candidate or per cohort; keeping the candidate nearest outside each end of the data; knots at quantiles of the data; a shared spline on the union of its cohorts' choices; and the kept knots as a field of the diagnostics.

## Measurements

Synthetic data: the rows of the cross-host golden, on which `A` holds 48 rows from 0.6 to 11.4 and `BBB` holds 36 from 1.5 to 8.5, with the candidates 1, 2, 3, 5, 7, 9 and 11. The rows per interval are 4, 5, 6, 9, 9, 8 and 7 for `A` and 0, 5, 8, 10, 10, 3 and 0 for `BBB`, whose rows end below the candidate 9. Degrees of freedom include the sector effect; solves are reweighted solves under the Huber loss.

| `min_count` | `A`: kept knots | Degrees of freedom | Solves | `BBB`: kept knots | Degrees of freedom | Solves |
| ---: | --- | ---: | ---: | --- | ---: | ---: |
| 1 to 4 | 1, 2, 3, 5, 7, 9, 11 | 6.79 | 11 | 2, 3, 5, 7 | 4.58 | 6 |
| 5 | 2, 3, 5, 7, 9, 11 | 6.62 | 11 | 2, 3, 5, 7 | 4.58 | 6 |
| 6 | 3, 5, 7, 9, 11 | 6.20 | 11 | 3, 5, 7 | 3.93 | 6 |
| 7 | 5, 7, 9, 11 | 5.56 | 16 | 3, 5, 7 | 3.93 | 6 |
| 8 | 5, 7, 9 | 4.88 | 15 | 3, 5, 7 | 3.93 | 6 |
| 9 to 12 | `unidentified` | | | `unidentified` | | |

On the golden's fixed knots (1, 3, 5, 7 and 10 for both cohorts) the same rows give 6.19 and 5.09 degrees of freedom in 11 and 6 solves. `BBB` is there fitted on two knots outside its rows.

The table is one data set. It shows the rule's steps, and that one more or one fewer required row changes the number of coefficients; it measures nothing about the quality of the resulting curves.

**One row left out.** Each row of a cohort is removed in turn, the cohort is fitted again, and its base curve is compared with the full fit's at 61 points over the full fit's range. The response runs from 84 to 196 in `A` and from 159 to 229 in `BBB`. "Moves" are the largest absolute difference over the 61 points, in the response's units.

| Knots | Cohort | Data sets | Kept knots unchanged: median and largest move | Kept knots changed | Median and largest move | No curve |
| --- | --- | ---: | --- | ---: | --- | ---: |
| Fixed | `A` | 48 | 0.17, 2.42 | 0 | | 0 |
| Fixed | `BBB` | 36 | 0.28, 2.46 | 0 | | 0 |
| Count of 4 | `A` | 48 | 0.13, 1.28 | 4 | 1.69, 3.02 | 0 |
| Count of 4 | `BBB` | 36 | 0.28, 2.37 | 0 | | 0 |
| Count of 5 | `A` | 48 | 0.19, 2.17 | 5 | 2.04, 2.32 | 0 |
| Count of 5 | `BBB` | 36 | 0.27, 0.98 | 5 | 2.11, 3.77 | 0 |
| Count of 6 | `A` | 48 | 0.17, 1.89 | 6 | 2.51, 2.75 | 0 |
| Count of 6 | `BBB` | 36 | 0.29, 2.24 | 0 | | 0 |
| Count of 7 | `A` | 48 | 0.20, 1.68 | 7 | 0.87, 1.79 | 0 |
| Count of 7 | `BBB` | 36 | 0.29, 2.24 | 0 | | 0 |
| Count of 8 | `A` | 48 | 0.22, 1.59 | 0 | | 8 |
| Count of 8 | `BBB` | 36 | 0.29, 2.24 | 0 | | 8 |

On this table the kept knots change exactly when the removed row lies in an interval that holds the count and no more: the number of such data sets is that interval's row count. The median move of a changed set is four to fifteen times that of an unchanged one, and its largest move is of the size of the largest move of an unchanged one. At a count of eight each cohort keeps three knots with one interval at the count, so removing any of that interval's eight rows leaves the cohort with no curve. This is one synthetic table and one row at a time; it is not a measure on real cohorts or of a day's change of many rows.

## Limitations and failure behavior

- **Rows in a dropped candidate's interval support no knot.** With `A` at a count of eight, the 15 rows below 4 and the 7 rows from 10 are fitted by the curve's straight ends beyond the knots 5 and 9. The fit is defined, and the penalty leaves a line free, but the curve cannot bend where those rows are.
- **A candidate just outside the rows is dropped whatever its interval holds.** Rows that run from 1.2 to 9, three of them in the interval of the candidate 1 and three in that of the candidate 10, keep neither at a count of three. A unit test pins this.
- **The choice is not continuous in the data.** One row added or removed can keep or drop a knot, which changes the number of coefficients and the fitted curve at once, and a cohort that keeps exactly three knots loses its curve when a row leaves an interval that sits at the count. On the golden's rows, leaving one row out changed the kept knots in up to 7 of a cohort's 48 data sets and removed the curve in 8 at a count of eight (Measurements). How much a curve moves from one day's rows to the next on real cohorts was not measured.
- **`min_count` is one number.** It is the same for every candidate and cohort, and does not scale with a cohort's size.
- **Counting rows ignores weight.** A cohort with many rows of small weight passes where one with few heavy rows does not. This is the decision of item 1.
- **The count says nothing of where the rows lie in an interval.** All of them may share one `x`. The pivot gate of CURVE-FIT-005 remains the check of whether the kept knots are identified, and its threshold was calibrated on fixed-knot designs.
- **The intervals depend on the whole list.** Adding a candidate narrows its neighbors' intervals and can drop them.
- **The summary lists the knots kept, not why the others fell short.** A cohort reports the candidates it kept; it does not report how many rows each dropped candidate's interval held, or whether the candidate lay outside the rows.
- **A published curve embeds the spec, whose `knots` are the candidates.** A reader who takes the knots from the embedded spec gets the candidates, not the knots of any cohort.
- **A cohort that keeps fewer than three is not fitted at all.** It is not fitted on fewer knots, on a line, or on the nearest three candidates.
- **A spec that orders cohorts fitted on different knots** compares curves that can turn at different places. The grid holds both sides' knots; between grid points nothing holds the order, as before.
- **The example's candidates and count are illustrative** and have no evidence behind them.
- **No outside reference.** No other implementation of this rule was available to compare with.

## Evidence

- Owning code: the [rule](../../../../finstack-quant/curve_fit/src/terms/knots.rs) (`KnotPolicy`, `supported`); the [wire type and its rules](../../../../finstack-quant/curve_fit/src/spec.rs) (`Knots`); the [admission of a cohort](../../../../finstack-quant/curve_fit/src/fit.rs) (`admit`); the [check](../../../../finstack-quant/curve_fit/src/diagnostics.rs) (`IdentifiabilityCheck::Knots`); and the [constraint grid](../../../../finstack-quant/curve_fit/src/constraint/rows.rs).
- Unit tests of the rule on hand-built rows, executed: a candidate kept at the count and dropped one below it; a row on a midpoint; a candidate outside the rows with a full interval; a candidate on an end of the range; row order; no rows; fewer than three kept, which are returned with no basis; and fixed knots unchanged by the rows.
- Integration tests on synthetic cohorts, executed: two cohorts keep different candidates, read from the `knots` of their summaries in the diagnostics and on the published curve, at two counts; a refused cohort that kept no candidate lists none, and its published curve loads; a cohort with four rows is `unidentified` by the `knots` check while the others fit, and is not predicted; a fit on chosen knots equals, to the bit and in every summary field, the fit of the same rows on those knots stated as fixed; every node lies inside the served range and its first and last are the range ends, and `value` equals `predict` on a grid past both ends; a cohort without three knots takes no part in a joint fit, which then equals the fit of the table without its rows; a stepped grid holds the knots of both sides; the spec's rules and wire shape; and a spec and a published curve stored and reloaded.
- The fixed-knot path, executed unchanged: every earlier fit test of the crate passes with its expected values unedited, the R reference fixtures among them, and every earlier block of the cross-host golden is identical after regeneration. The spec tests that edit the example's knots were pointed at a fixed variant, because the example now states support knots.
- Hosts, executed: Python and WASM tests of the rule's outcome on three cohorts and of the spec's rules; the cross-host golden's fit on chosen knots and its fit where no cohort keeps three, compared at `1e-12` relative.
- The leave-one-out table was produced by a script run through the Python host on the cross-host golden's rows; the script is not in the repository, and no test asserts its numbers.
- The bit-equality test ties a fit on chosen knots to the fixed-knot path, which carries the reference evidence of CURVE-FIT-001 to CURVE-FIT-007. The choice of knots itself is checked only against counts made by hand in the tests and in the table above.

Not shown: real data; an outside implementation of the rule; the stability of the chosen knots on real cohorts or when more than one row changes; a calibration of the pivot threshold on chosen knots; support knots in a fit of more than three cohorts; and a recommended candidate list or count.

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
