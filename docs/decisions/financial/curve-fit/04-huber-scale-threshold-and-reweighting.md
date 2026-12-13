# CURVE-FIT-004: Huber loss by iterative reweighting, with a weighted-MAD scale frozen after a burn-in

**Decision status:** Accepted 2026-12-13 — the Huber loss by iterative reweighting, its weighted-MAD scale and the freeze after a burn-in. The owner confirmed notes N3 and N4 of the [toolkit specification](../../../plans/todo/CURVE-FITTING-TOOLKIT-SPEC.md) as built. The values a production spec sets (`multiple`, `floor`, `burn_in`, `max_iterations`) are not chosen: the crate has no default for any of them, and the measurements below remain the input to that choice. Acceptance is of the rule as built; the evidence is synthetic and its limits are below.

**Implementation status:** Observed under `Loss::Huber`. In a joint fit the loop runs once over every fitted cohort, with one scale and threshold per cohort and one stop test; see [CURVE-FIT-007](07-joint-fits-and-shared-terms.md). Constrained robust fits (note N13) are not implemented.

**Validation status:** Checks executed on 2026-12-12: the crate's unit and robust-loss tests and the reference fixture pass. The reference loop is a second implementation of this procedure; only its minimizer is independent. See Evidence.

**Audit date / revision:** 2026-12-12, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for the Huber loss by iterative reweighting

1. Under `Loss::Huber` a cohort is fitted by penalized iteratively reweighted least squares, started from its squared-loss fit.
2. The residual scale is 1.4826 times the weighted median of `|r - m|`, with `m` the weighted median of the residuals. Both medians use the cohort's observation weights, never the robustness weights.
3. The weighted median is the smallest value at which the cumulative weight, in ascending order of value with ties in row order, reaches half the total weight.
4. The threshold is `max(floor, multiple * scale)`, on the fitting scale. The spec supplies `multiple` and `floor`; neither has a default.
5. The scale is re-estimated after each of the first `burn_in` reweighted solves and frozen from then on. The stop test runs only after the freeze.
6. The loop stops when the largest absolute coefficient change is at most `tolerance` times the largest absolute coefficient of the new solution, in original units. A cohort that reaches `max_iterations` without passing is reported as `not_converged`, with no coefficients.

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

## Limitations and failure behavior

- A cohort that exhausts `max_iterations` is `not_converged` and is not predicted. Its last scale and threshold are reported.
- `converged` means the stop test passed at the frozen scale. It does not mean the scale had settled; see the first table.
- When more than half of a cohort's weight fits exactly, the scale is zero and the threshold is the floor. The floor is on the fitting scale and is the caller's statement of the smallest residual worth clipping.
- The weighted median is the lower one and depends on row order when values tie. The fit is a deterministic function of the rows as given.
- No acceleration is applied, and no second-order step. The count of solves is a property of the method.

## Evidence

- Owning [scale](../../../../finstack-quant/curve_fit/src/solve/scale.rs): `weighted_median`, `residual_scale`. Owning [loop](../../../../finstack-quant/curve_fit/src/solve/irls.rs): `solve_problem`, `change`.
- Unit tests in those files, executed: unit weights give the lower median; the weighted median follows the cumulative weight; row order does not change a median of distinct values; the scale equals a hand-computed weighted MAD; the scale is zero when most of the weight fits exactly; the Huber fixed point solves its estimating equation at the frozen scale; a zero burn-in takes the scale from the squared-loss residuals; the floor bounds the threshold when the fit is exact; a budget that runs out is an outcome without coefficients; the change is relative to the largest coefficient.
- [Robust-loss tests](../../../../finstack-quant/curve_fit/tests/robust.rs), executed: the scale against a weighted median written in the test; the estimating equation at the fixed point; gross outliers move the robust curve by less than the threshold while the squared-loss curve moves with the outlier; a scale frozen before it settles keeps the contamination (the first table's limitation, pinned); clean data inside the threshold gives the squared-loss fit; moderately contaminated cohorts converge in tens of solves; a small heavily contaminated cohort needs a budget in the hundreds.
- [Reference fixture](../../../../finstack-quant/curve_fit/tests/data/reference/README.md) `huber_fit.json`, executed: the scale, threshold and knot values equal the same loop written in R at 1e-7 relative, and the fixed point equals a BFGS minimization of the Huber objective at the frozen threshold at 1e-4. The R loop follows this record, so it is not independent evidence for the procedure; the minimizer is independent evidence for the fixed point and not for the scale.
- [Huber 1964](../../../REFERENCES.md#huber-1964-robust-estimation) and [Huber and Ronchetti 2009](../../../REFERENCES.md#huber-ronchetti-2009-robust-statistics).

Not shown: real data, and any rule for choosing `burn_in`, `multiple` or `floor`.

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
