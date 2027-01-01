# Reference fixtures for the fit

## Independent panels

Each panel below runs through public Rust, Python and WASM APIs. The offline
generators use external libraries and fixed inputs. They never run in the
test harness. See the [qualification report](../../../docs/decisions/financial/curve-fit/qualification.md)
for decisions, review evidence and limits.

| Fixture | Independent control |
| --- | --- |
| [robust_scale.json](robust_scale.md) | SciPy effective sample size and smoothing, robust regression and replicated-frequency MAD |
| [real_cohorts.json](real_cohorts.md) | Observed index series, support changes, pivot and serving checks including distant knots |
| [joint_reference.json](joint_reference.md) | Shared spline and trace split on measured CO₂ data, larger joint pivot cases |
| [qp_reference.json](qp_reference.md) | Published isotonic example, contradictory pins, conditioning and dense grids |
| [ladder_reference.json](../../../docs/decisions/financial/curve-fit/ladder-evidence.md) | [R generator](ladder_reference.R) for stepped ladders, shared effects and dense pins on observed air-quality data |

## Original R controls

`sector_ladder.json` comes from SciPy and has its own section below.
The following six original fixtures are written by [`generate.R`](generate.R) with R 4.6.1 and
`mgcv` 1.9.4. They give the fit, and the serving of a published curve, an
expected result that this crate did not compute.
[`goldens/rust/tests/curve_fit/reference.rs`](../../rust/tests/curve_fit/reference.rs) reads the inputs from each
fixture, runs them through `fit`, `predict` and `PublishedCurve::value`, and
compares at the tolerance the fixture states.

Provenance follows
[ADR 0048](../../../docs/decisions/project/0048-reference-provenance-and-version-pinning.md):
each file carries its generator, the R and `mgcv` versions, the method, its
inputs, its tolerance with the reason for it, and its units. There is no
valuation date and no market convention: the numbers are synthetic and
unitless, and every input is a closed-form sequence, so no random generator
and no seed is involved.

| Fixture | Reference method | Evidence for | Tolerance |
| --- | --- | --- | --- |
| `spline_fit.json` | `mgcv::gam` on the `cr` basis and penalty of `mgcv::smoothCon`, with prior weights and a fixed smoothing parameter | The natural cubic basis, the curvature penalty, the penalized weighted solve and the effective degrees of freedom | 1e-8 relative |
| `categorical_fit.json` | A direct solve of the Karush-Kuhn-Tucker system in base R, with the sum-to-zero constraint carried by a Lagrange multiplier | The weighted sum-to-zero coding, the ridge on level effects and the base curve of a fit with a categorical term | 1e-8 relative |
| `huber_fit.json` | The reweighting loop written again in R, and `stats::optim` (BFGS with an analytic gradient) minimizing the Huber objective at the frozen threshold | The scale, the threshold and the fixed point of the Huber loop | 1e-7 relative for the loop, 1e-4 for the minimizer |
| `joint_fit.json` | A direct solve of the Karush-Kuhn-Tucker system of two cohorts with a spline each and one shared level effect, the degrees of freedom by block through a null-space basis, and the reweighting loop written again in R with one scale per cohort, checked by `stats::optim` at the frozen thresholds | The layout of a joint fit, the shared coding on the pooled fitting weights, the single entry of the shared penalty, the split of the degrees of freedom and the per-cohort Huber scale | 1e-8 relative under squared loss, 1e-7 for the loop |
| `constrained_fit.json` | `mgcv::pcls`, a quadratic programming routine, on rows written from R's own served curves; each answer checked in the generator by a direct solve on the rows left at their bound and by `stats::constrOptim`. Under the Huber loss, the reweighting loop written again in R with `pcls` under the rows, and `stats::constrOptim` minimizing the Huber objective under the rows at the frozen threshold | The rows a comparison gives, the flat range rule inside a row, the minimum under rows, each row's slack, which rows bind and their multipliers, and the fixed point of a Huber fit under rows | 1e-8 relative under squared loss, 1e-6 of the largest multiplier, 1e-7 relative for the loop, 1e-4 for the minimizer |
| `serving_curve.json` | The constrained solve of `categorical_fit.json`, then base R `stats::splinefun(method = "natural")` through the fitted curve's values at the nodes, clamped to the range | The natural cubic interpolation that serves a published curve, the flat range rule in serving, and the tabulation at the knots and range ends | 1e-12 relative for the interpolation of stored node values; 1e-8 relative for the crate's own fit served |

## What each comparison shows, and what it does not

- **Spline fit.** `mgcv` builds its own basis and penalty and solves by
  pivoted QR of the augmented system; the crate solves the scaled normal
  equations by Cholesky. Agreement is evidence for the basis, the penalty,
  the solve and the degrees of freedom together. The generator checks the two
  routes against each other at 1e-9 before it writes the file.
- **Categorical fit.** The reference never forms the crate's contrast matrix.
  It keeps one effect per level and enforces the weighted constraint with a
  multiplier, so agreement is evidence that the coding spans the constrained
  space and that the ridge acts on the level effects.
- **Served curve.** `serving_curve.json` holds the rows of the categorical
  fixture, the same constrained solve in R, the fitted base curve's values at
  the nodes (the knots and the two range ends), and what base R's
  `splinefun(method = "natural")` gives through those node values at 61
  points two units past the range on both sides, held flat outside the range,
  with and without each level's effect. Two comparisons are made. A stored
  curve holding R's node values and effects is loaded through the strict
  loader and served within 1e-12 relative of R: that is evidence for the
  interpolation, the clamp and the adding of effects, and it does not depend
  on the crate's fit. The crate's own fit of the same rows is then published
  and reproduces R's nodes, effects and served values at 1e-8, which adds the
  tabulation. `splinefun` solves the tridiagonal system of the interpolating
  spline; the crate evaluates its knot-value basis on the nodes. The fixture
  is one pooled cohort of five knots under the identity transform.
- **Joint fit.** Cohorts `A` and `B` each have a `cr` spline with its own
  smoothing parameter and share one level effect; the level `GBP` occurs in
  `B` only. The reference keeps one effect per level and one multiplier for
  the constraint that the effects sum to zero over the pooled fitting
  weights, and solves the whole system at once. It never forms the crate's
  coefficient layout, its row blocks or its contrast matrix, so agreement is
  evidence for all three, for the shared penalty being entered once, and for
  `GBP` being served in `A` at the shared value. The degrees of freedom are
  the diagonal of the influence matrix in a basis of the constraint's null
  space, summed over each cohort's spline and over the shared effects; a
  sum over a term's block does not depend on the basis chosen inside it.
  Under the Huber loss the R loop keeps one scale per cohort, as the crate
  does, and the same qualification applies as for the Huber fit below: it is
  a second implementation of one written procedure, and the minimizer is
  evidence for the fixed point at the frozen thresholds, not for the scales.
  The fixture is two cohorts; it says nothing about many.
- **Huber fit.** The loop in R follows the same written procedure as the
  crate (the scale as 1.4826 times the weighted median absolute deviation,
  re-estimated for the first `burn_in` solves and frozen after), so on its
  own it shows two implementations of one procedure agree; it is not
  independent evidence that the procedure is right. The minimizer is the
  independent part: it never reweights, and it reaches the same fixed point
  from the Huber objective. It takes the frozen threshold from the loop, so
  it is evidence for the fixed point, not for the scale.

- **Fits under constraint rows.** `constrained_fit.json` holds four cases.
  `order` is a joint fit of three cohorts, a spline each, with the second
  held at or above the first and the third at least three above the second
  at nine listed points, two of which lie outside one cohort's range.
  `shape` is one curve held from falling between twenty listed points, held
  at or below a cap at its long end and pinned to a value at its short end.
  `dense` is the same on nine knots and a grid twice as fine, where the rows
  left at their bound depend on one another. `huber` is one curve under the
  Huber loss held from falling. The reference writes each row from `mgcv`'s
  own basis at `x` held to the range of the cohort's rows, and never forms
  the crate's coefficient layout, its grids, its whitening or its solver's
  problem. `pcls` is an active-set method on the least squares problem;
  the crate's solver is an interior-point method on the whitened normal
  equations. Agreement is evidence for the rows, the minimum, the slacks
  and which rows bind, and in `order` and `shape`, where the rows at their
  bound are independent, for the multipliers. `dense` has no multipliers in
  the file because they are not unique there. The tolerances were written
  into the generator before the crate was run against the file. For `huber`
  the same qualification applies as for the Huber fit below: the loop is a
  second implementation of one written procedure, the scale kept from the
  fit without rows included, and the barrier minimizer is evidence for the
  fixed point at the frozen threshold, not for the scale. Every grid in the
  file is a fixed list of points and no template names a level: the stepped
  grid, the expansion of a ladder, templates with a level or a mix, and a
  shared term under rows are not covered.

The iteration counts in `huber_fit.json` and `constrained_fit.json` are
recorded for information and are not asserted: the stop test compares a rounded quantity with the tolerance,
so two implementations may differ by one solve.

The [Python](../../python/test_curve_fit.py) and
[WASM](../../wasm/curve_fit.test.mjs) goldens fit `categorical_fit.json` and
`joint_fit.json` and serve `serving_curve.json` through each binding. That shows the hosts reach the
Rust fit and the Rust serving unchanged. It is one reference calculation run
from three hosts, not three.

## Sector ladder

`sector_ladder.json` holds one table of synthetic spreads by rating and sector,
and four Huber specs on it: separate curves, support-based knots, a shared
sector effect, and that joint fit under a rating ladder, a rising curve and a
sector premium. [`generate_sector_ladder.py`](generate_sector_ladder.py) finds
each Huber minimum with SciPy at the frozen thresholds and checks the binding
rows and the signs of their multipliers. As for the Huber fit above, the scale
comes from a second implementation of the written procedure, so the minimum is
the independent part. Only the [Python golden](../../python/test_curve_fit.py)
reads this file. Tolerances and units are in its `meta`.

## Regenerating

```sh
Rscript generate.R
```

Run it from this directory. It needs `mgcv` and `jsonlite`. It writes the six
R fixtures, and a run that changes none of them leaves the files as they are
to the byte. The script stops if one of its own cross-checks fails. Expected values come from the script
alone: a difference from the crate is a finding to investigate, never a
reason to edit a fixture.
