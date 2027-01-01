# CURVE-FIT-004: Huber loss by iterative reweighting, with a weighted-MAD scale frozen after a burn-in

**Decision status:** Accepted 2026-12-13 — the Huber loss by iterative reweighting, its weighted-MAD scale and the freeze after a burn-in. The owner confirmed notes N3 and N4 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built. The owner selected the USD spread settings on 2027-01-01. The generic API has no defaults. The original evidence was synthetic. On 2026-12-13, after the acceptance, the owner had the measured costs of a fit removed, the two sorts of each scale call among them. The weighted median of item 3 is now found by selection, and its weights are added in row order where they had been added in ascending order of value. Where the weight on the two sides of a value is equal to rounding, the order of the sums decides the median. That is a change to item 3 and not only to its cost: it moved the scale of fits whose weights tie, in one case from 51 to 36. The owner was shown the measurements under "The median by selection" and three courses (the rule as built, the sort restored, a rule that does not depend on the order of the sums) and on 2026-12-13 answered "Keep as built". Item 3 as it now stands is accepted, with what it brings: at a tie of the weights the median depends on the order of the rows.

**Implementation status:** Implemented in [`solve/irls.rs`](../../../../finstack-quant/curve_fit/src/solve/irls.rs). A [joint fit](07-joint-fits-and-shared-terms.md) has one stop test and a separate scale per cohort. A [constrained Huber fit](09-comparisons-ladders-and-constrained-fits.md) keeps the thresholds frozen by the unconstrained fit and draws on the same iteration budget.

**Validation status:** The 2026-12-12 and 2026-12-13 checks included a second loop and an independent minimizer at its frozen threshold. The [external controls](scale-evidence.md) now check the scale itself. See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** Reviewed 2026-12-13. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

## Accepted decision for the Huber loss by iterative reweighting

1. Under `Loss::Huber` a cohort is fitted by penalized iteratively reweighted least squares, started from its squared-loss fit.
2. The residual scale is 1.4826 times the weighted median of `|r - m|`, with `m` the weighted median of the residuals. Both medians use the cohort's observation weights, never the robustness weights.
3. The weighted median is the smallest value at which the weight of the rows at or below it reaches half the total weight. The total, and the weight at or below a value, are each summed over their rows in row order. Until 2026-12-13 the weights were added in ascending order of value, ties in row order.
4. The threshold is `max(floor, multiple * scale)`, on the fitting scale. The spec supplies `multiple` and `floor`; neither has a default.
5. The scale is re-estimated after each of the first `burn_in` reweighted solves and frozen from then on. The stop test runs only after the freeze.
6. The loop stops when the largest absolute coefficient change is at most `tolerance` times the largest absolute coefficient of the new solution, in original units. A cohort that reaches `max_iterations` without passing is reported as `not_converged`, with no coefficients.

The 2027-01-01 implementation preserves item 3 even for an odd subnormal total. When halving rounds down, the first representable mass at or above half is the next binary64 value. The five equal minimum-weight observations in the [public regression](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs) require three observations to reach half. Ordinary ties retain the accepted row order.

## Scope and actual selection

`Loss::Squared` is one solve and involves none of this. Under `Loss::Huber` the loop below runs for each cohort separately in the `independent` and `pooled` modes. A joint fit runs it once, with `sigma` and the threshold held per cohort. The diagnostics report the scale and threshold last used, the number of reweighted solves and the outcome.

## Ordered computation

```text
theta  = solve(omega = 1)                      # squared-loss start
sigma  = scale(z - H theta)

for k = 1 .. max_iterations:
    r      = z - H theta
    delta  = max(floor, multiple * sigma)
    omega  = min(1, delta / |r|)
    theta' = solve(omega)
    if k <= burn_in:
        sigma = scale(z - H theta')            # still adapting
    else if change(theta, theta') <= tolerance:
        stop: converged
    theta = theta'
```

`solve(omega)` is the penalized weighted solve of [CURVE-FIT-005](05-penalized-solve-and-identifiability.md) with the data weights multiplied by `omega`. The robustness weights enter the data term only; the penalty is not reweighted. A solve the data cannot identify ends the loop with the cohort `unidentified`.

With the scale fixed, each step minimizes a quadratic that lies above the convex Huber objective and touches it at the current coefficients, so the objective cannot rise and the fixed point satisfies the Huber estimating equation `sum_i w_i * psi(r_i) * h_i = P theta`. Re-estimating the scale at every step is not a descent method; that is why the scale is frozen before the stop test is allowed to pass.

## Rationale and alternatives

The median absolute deviation with the factor 1.4826 estimates the standard deviation of a normal sample and has a breakdown point of one half; with `multiple` 1.345 the Huber estimate keeps 95 percent efficiency at the normal ([Huber and Ronchetti 2009](../../../REFERENCES.md#huber-ronchetti-2009-robust-statistics)). Observation weights are used for the scale so that it does not shrink as outliers are downweighted. Alternatives not implemented: Huber's joint estimate of location and scale ("proposal 2"), a scale fixed by the caller, and redescending losses.

## Measurements for the burn-in decision (N4)

**A short burn-in freezes a contaminated scale.** Fifty rows on a smooth curve with noise within 2, four of them moved up by `outlier`; `multiple` 1.345, penalty 1.5, tolerance 1e-10. "Moved" is the largest distance between the fitted curve and the fit of the same rows without the outliers. Under squared loss the curve moves 10.5, 1,054 and 105,443 for outliers of 60, 6,000 and 600,000.

| `burn_in` | Outlier | Reweighted solves | Scale | Threshold | Moved |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 60 | 7 | 5.05 | 6.80 | 1.83 |
| 0 | 6,000 | 8 | 283.8 | 381.7 | 80.2 |
| 0 | 600,000 | 8 | 28,539 | 38,385 | 8,030 |
| 0 | 60,000,000 | 8 | 2.85e6 | 3.84e6 | 8.03e5 |
| 3 | 60 | 11 | 1.6458 | 2.2136 | 0.9570 |
| 3 | 6,000 | 8 | 2.4760 | 3.3302 | 1.1029 |
| 3 | 600,000 | 8 | 149.43 | 200.99 | 42.45 |
| 3 | 60,000,000 | 8 | 14,708 | 19,782 | 4,138.5 |
| 8 | 60 | 11 | 1.6707 | 2.2470 | 0.9601 |
| 8 | 6,000 | 13 | 1.6706 | 2.2470 | 0.9601 |
| 8 | 600,000 | 16 | 1.6414 | 2.2077 | 0.9565 |
| 8 | 60,000,000 | 12 | 2.4904 | 3.3496 | 1.1069 |
| 20 | any of the four | 21 | 1.6707 | 2.2470 | 0.9601 |

The starting scale comes from the squared-loss residuals, which gross outliers inflate in proportion to their size. Each adapting solve shrinks it by a bounded factor. Frozen too early, the scale is still inflated, the threshold clips almost nothing, and the result is close to the squared-loss fit while the cohort reports `converged`. In this data a burn-in of 3 is enough for outliers of 6,000 and not for 600,000; a burn-in of 8 is enough for 600,000 and not quite for 60,000,000. The number of adapting solves needed grows with the logarithm of the contamination. A burn-in is therefore a choice about how large an outlier the fit is expected to absorb, and a reported scale far above the spread of the data is the sign that it was too short.

**The loop converges linearly, and slowly on a small contaminated cohort.** The crate's [bench report](../../../../finstack-quant/curve_fit/benches/README.md) counts the reweighted solves of thirty small synthetic cohorts at `burn_in` 5 and tolerance 1e-8. Twenty-eight take between 6 and 46. Eight rows with two outliers take 84 on eight knots and 169 on four. For the slowest the count is 65 at a tolerance of 1e-4, 117 at 1e-6, 221 at 1e-10 and 273 at 1e-12, about 26 solves for each two decades. For that cohort the count also depends on the burn-in: 9 solves at `burn_in` 0 (at a scale of 40.4, still contaminated), 417 at 1, 306 at 3, 169 at 5, 111 at 10, 78 at 20.

## The median by selection (2026-12-13)

The scale is called once before the loop and once after each solve of the burn-in, and each call took two weighted medians by sorting the cohort's rows: 18 to 39 percent of a Huber fit in the crate's [bench notes](../../../../finstack-quant/curve_fit/benches/README.md). The median is now found by selection. A copy of the rows is split around its middle value until one value is left; one pass over the rows, in row order, sums the weight below that value and the weight at or below it, and either confirms it or steps to the neighbour; after three passes the distinct values are sorted and searched by bisection, so the worst case is the sort the rule used to make. Timed in turn against the build before, a Huber fit of 16,000 rows takes seven tenths of the time it took (5.3 ms to 3.6 ms) and one of 250 rows nine tenths.

**The sums changed their order, and a tie is decided by the order.** A sum in ascending order of value needs the sort. The weight at or below a value is now summed in row order. The two orders give the same median unless the weight at or below a value equals half the total to rounding. That is not rare when the weights are whole multiples of one number: twelve rows with weights 1, 2 and 3 in turn have a total of 24, and six of them can hold exactly 12. The effective-sample-size rescaling multiplies each weight by one factor, the sums then round, and the rounding decides whether the value that holds half the weight is the median or the next one is. Where every weight is a whole multiple of one unit, a tie needs the total to be an even number of units: weights 2, 3 and 5 tie at 5. A total that is an odd number of units cannot tie, and neither can weights with no common unit.

Every median call was recorded along three sets of fits as they ran before the change. A tie is a call in which some value's weight at or below it, in exact arithmetic on the stored weights, is within `1e-12` of half the total.

| Fits | Median calls | With a tie | Where the two orders differ | Exact arithmetic gives the row-order value | Exact arithmetic gives the sorted value |
| --- | ---: | ---: | ---: | ---: | ---: |
| The bench report's thirty small cohorts, weights 1, 2, 3 in turn | 360 | 36 | 9 | 8 | 1 |
| The six fits of the cross-host golden | 120 | 18 | 4 | 0 | 4 |
| The joint Huber fit with a shared level of the joint-fit tests | 72 | 6 | 1 | 0 | 1 |

All 36 ties of the first row are in its six cohorts of twelve rows, half of their calls; its cohorts of 8, 20, 40 and 80 rows have an odd total and none. Neither order is the one exact arithmetic sides with: eight calls against six. Either decides a tie by rounding.

**What moved.** The scale moves by the gap between two neighbouring residuals, and the fit with it:

| Fit | Scale before | Scale after | Solves before | Solves after |
| --- | ---: | ---: | ---: | ---: |
| 12 rows, 4 knots, 1 outlier | 3.57246 | 3.57040 | 8 | 8 |
| 12 rows, 4 knots, 3 outliers | 51.37 | 36.08 | 17 | 34 |
| 12 rows, 8 knots, 1 outlier | 2.90255 | 2.90254 | 14 | 14 |
| 12 rows, 8 knots, 3 outliers | 33.80 | 33.77 | 9 | 9 |
| Golden, knots by support, cohort `A`: 48 rows, weights in the ratio 2 : 5 : 8 : 11 | 1.58656 | 1.59490 | 11 | 12 |

In the golden's cohort the predicted values moved by up to `8.0e-5` relative. The joint fit of the third row moved its scale by `5.6e-4` relative and its predicted values by `3.7e-6`. The other 26 small cohorts and the golden's other fits print the same scale to fifteen digits, and the robust-loss tests and both R reference fixtures pass as before. The R loop adds the weights in ascending order of value, as the crate did; the fixtures still agree at `1e-7`, so they hold no tie the two orders decide differently.

**The median of distinct values now depends on the order of the rows at a tie.** A fit was already a function of the rows as given, row order included: the order of the rows is the order of every floating-point sum. Until this change that moved a fit in its last digits only. In ascending order of value the median's sums did not depend on how the rows were ordered. In row order they do, and at a tie the difference is the gap between two residuals: of the 60 tying calls above, 46 give two different medians over 200 random orders of their rows (36 of 36, 4 of 18 and 6 of 6). A unit test pins one recorded call of twelve rows, which gives one residual as its median and the next when its first row is moved to the end.

**What was not built.** A rule that does not depend on the order of the sums would compare with half the total less an allowance for rounding (the row count times the rounding unit times the total bounds the error of the two sums), or carry the sums exactly. With that allowance the 552 recorded calls give the row-order value except in seven: the four of the golden, where it gives the value the sort gave, and three of the joint fit. Either is a further change to item 3, with a constant or an exact summation the accepted rule does not have. Both were put to the owner beside the rule as built and the sort restored; the owner kept the rule as built (2026-12-13), and neither is planned.

## Limitations and failure behavior

- A cohort that exhausts `max_iterations` is `not_converged` and is not predicted. Its last scale and threshold are reported.
- `converged` means the stop test passed at the frozen scale. It does not mean the scale had settled; see the first table.
- When more than half of a cohort's weight fits exactly, the scale is zero and the threshold is the floor. The floor is on the fitting scale and is the caller's statement of the smallest residual worth clipping.
- The weighted median is the lower one where the sums are exact, and depends on row order when values tie. When the weight at or below a value equals half the total to rounding, which needs weights that are multiples of one number, rounding decides between that value and the next, and the order of the rows decides the rounding (see "The median by selection"). The fit is a deterministic function of the rows as given.
- No acceleration is applied, and no second-order step. The count of solves is a property of the method.

## Implementation and evidence, 2027-01-01

The owner approved the following [USD spread settings](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
on 2027-01-01. They apply to spreads expressed in basis points. Generic
models still specify all controls explicitly.

| Control | USD spread profile |
| --- | --- |
| `burn_in` | 20 reweighted solves before freezing each scale |
| `multiple` | 1.345 |
| `floor` | 2 bp minimum threshold |
| `max_iterations` | 400 reweighted solves in total, including burn-in and any constrained continuation |
| `tolerance` | `1e-8` relative coefficient change |
| Scale alarm | None. The diagnostics expose the scale and threshold. |

The initial squared-loss solve is outside the 400 updates. The [profile
regression](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs)
checks the stated settings and an active order with a binding 2 bp
threshold floor. The [bond observations](bond-sample.md) reached the
stop test after 21 updates on both dates, with scales of 19.386331 and 15.865853 bp.
Only BBB had sufficient knot support. These dates give no evidence for
the speed of a binding ladder. The [index panel](real-data.md) varies
burn-in separately on four markets in index points.

The [statsmodels and R controls](../../../../goldens/data/curve_fit/robust_scale.md)
give scales of 6.8129130214, 2.5487834962 and 1.7013952072 bp at freezes
0, 1 and 5 on an integer-weighted panel. The two middle residuals differ,
so these cases distinguish lower from interpolated medians. The [feature
scales](scale-evidence.md) retain their own normal quantile and median
contracts. Replacing 1.4826 here would move the first control to
6.8129232159 bp.

## Historical evidence

- Owning [scale](../../../../finstack-quant/curve_fit/src/solve/scale.rs): `weighted_median`, `residual_scale`. Owning [loop](../../../../finstack-quant/curve_fit/src/solve/irls.rs): `solve_problem`, `change`.
- Unit tests in those files, executed: unit weights give the lower median; the weighted median follows the cumulative weight; row order does not change a median whose sums are exact; row order decides a tie of the weights, on a recorded call of twelve rows; the selection returns the value the rule names on 690 generated inputs, tied values and five kinds of weight among them; it equals the median by sorting on 552 generated inputs, those of the four kinds of weight whose sums do not depend on their order; the search ends at the same value from any start, through the sorted search as well; the order of the sums decides a tie to rounding, on four rows; the scale equals a hand-computed weighted MAD; the scale is zero when most of the weight fits exactly; the Huber fixed point solves its estimating equation at the frozen scale; a zero burn-in takes the scale from the squared-loss residuals; the floor bounds the threshold when the fit is exact; a budget that runs out is an outcome without coefficients; the change is relative to the largest coefficient.
- [Robust-loss tests](../../../../finstack-quant/curve_fit/tests/curve_fit/robust.rs), executed: the scale against a weighted median written in the test; the estimating equation at the fixed point; gross outliers move the robust curve by less than the threshold while the squared-loss curve moves with the outlier; a scale frozen before it settles keeps the contamination (the first table's limitation, pinned); clean data inside the threshold gives the squared-loss fit; moderately contaminated cohorts converge in tens of solves; a small heavily contaminated cohort needs a budget in the hundreds.
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `huber_fit.json`, executed: the scale, threshold and knot values equal the same loop written in R at 1e-7 relative, and the fixed point equals a BFGS minimization of the Huber objective at the frozen threshold at 1e-4. The R loop follows this record, so it is not independent evidence for the procedure; the minimizer is independent evidence for the fixed point and not for the scale.
- [Huber 1964](../../../REFERENCES.md#huber-1964-robust-estimation) and [Huber and Ronchetti 2009](../../../REFERENCES.md#huber-ronchetti-2009-robust-statistics).

The 2026-12-13 evidence did not determine a production setting.
