# CURVE-FIT-006: Tabulation at the knots and range ends, the node-merge tolerance, and serving by the fit's own interpolant

**Decision status:** Accepted 2026-12-13 — tabulation at the knots and range ends, the node-merge tolerance, serving by the fit's own interpolant, and the published contract. The owner confirmed notes N6 and N9 and open decision D7 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built; kept the merge tolerance at `1e-6` with the cost measured below, where the specification says the tabulation error is at rounding level; kept the type error a WASM query gives for an `x` that is not finite; and decided that no prepared or batch read is built. Two fields were added to the contract the same day, on the owner's decisions, and are in item 4: each cohort's summary lists its knots ([CURVE-FIT-010](10-support-based-knots.md)), and the curve lists what each comparison came to ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)). The original evidence was synthetic.

**Implementation status:** Implemented for identity, the only accepted transform exposed by the specification. Shared effects are copied into each fitted cohort's curve. Public reads remain single-point. The fit now evaluates comparison violations from the tabulated curves.

**Validation status:** The 2026-12-13 serving, contract, reference and host checks included a synthetic R interpolation. The [historical market cases](real-data.md) now exercise distant knots, node merging and support changes. See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** Reviewed 2026-12-13. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

## Accepted decision for tabulation, the node merge and serving

1. A converged cohort is published as the values of its base curve at **nodes**: every knot of the spline, plus each end of the cohort's supported range that is farther than `1e-6` of the node span from a node already present. A cohort that did not converge is listed with its summary and no curve.
2. The categorical effects are published as one value per level the cohort saw, in the term order of the spec and then ascending level order. They are the coding's level effects, so they sum to zero under the cohort's level shares ([CURVE-FIT-002](02-categorical-sum-to-zero-coding.md)).
3. A served value is the natural cubic interpolant through the nodes at `x` clamped to the supported range, on the fitting scale, plus the effect of each level the query names, taken back through the inverse transform. The interpolation is the fit's own basis with the nodes as its knots. There is no second interpolation routine.
4. The published curve embeds its spec and is served on its own. It is a persisted contract with the marker `finstack_quant.curve_fit_published_curve/1` and a strict loader that returns the value alone. Beside the spec and each cohort's summary and curve it holds the shared degrees of freedom of a joint fit ([CURVE-FIT-007](07-joint-fits-and-shared-terms.md)), in each summary the knots of the cohort's spline, and for each comparison of the spec whether it was enforced or why it was skipped, with its largest violation. The marker was not changed for the two fields added on 2026-12-13: the crate is unreleased, and the stored curves in this repository's test data were written again. The two row tables are views for stores that keep rows; the curve is not rebuilt from them.
5. Each converged cohort's summary reports two numbers measured at fit time on a check grid: the smallest served value of the base curve, and the largest difference between the served and the fitted base curve.

## Scope and actual selection

Every converged cohort is tabulated this way. The merge tolerance (`1e-6`) and the check grid (each node interval in 8 equal steps) are constants of the crate, not fields of the spec. The date a curve is published under is a label the caller supplies; nothing is computed from it.

## Ordered computation

**Tabulation, once per converged cohort, at fit time.**

1. Take the spline's knots and the cohort's supported range `[x_min, x_max]`, the smallest and largest training `x` ([CURVE-FIT-001](01-natural-cubic-spline-and-curvature-penalty.md)).
2. The node span runs from the smaller of the first knot and `x_min` to the larger of the last knot and `x_max`. Add `x_min`, then `x_max`, as a node when it is farther than `1e-6` of that span from every node already present. Sort ascending.
3. At each node evaluate the fitted spline without clamping, so a knot beyond the cohort's data carries the spline's own value there. Store the value on the response's scale.
4. Expand each categorical term's free coefficients to one effect per level.
5. Build the interpolant of step 3's values and, over every node interval in 8 equal steps with the end points included, evaluate the served and the fitted base curve, both clamped. Record the smallest served value and the largest absolute difference.

**Serving one point.**

1. A non-finite `x` is a validation error. A cohort the curve does not list is not found. A listed cohort without a curve is a validation error carrying its outcome.
2. Build the natural cubic basis on the cohort's nodes and evaluate it at `x` clamped to `[x_min, x_max]`. The base value is its inner product with the node values on the fitting scale.
3. For each term the query names: a name that is not a categorical term of the embedded spec is not found. A level with a published effect adds it. A level without one adds nothing when the term's `unseen` policy is `zero` and is not found when it is `error`.
4. Apply the inverse transform.

A term the query omits contributes zero. Because the effects sum to zero under the level shares, that is the value at the cohort's weighted-average mix of the term's levels.

## Why the interpolant is the fitted curve

The fitted base curve is a natural cubic spline on the knots and linear beyond the boundary knots. The nodes contain every knot. Each outermost node is either a boundary knot or a range end on a linear tail. On the node set the fitted curve is therefore a cubic between adjacent nodes, twice continuously differentiable, with zero second derivative at both outermost nodes: it meets every condition of the natural cubic interpolant of its own node values, and that interpolant is unique. This holds wherever the range ends fall, and it is why a knot outside a cohort's data is kept as a node although the clamp means the curve is never served there.

A range end merged into a knot costs nothing: the exact end stays in `x_min` or `x_max`, the clamp is applied to it, and the interpolant on the remaining nodes is still the fitted curve. A test with the end half a tolerance from a knot holds served and predicted values within `1e-11` of the curve's size.

## The merge tolerance, measured

Two nodes a small distance apart put entries of the order of the reciprocal distance into the basis, so the interpolation loses digits as the distance shrinks, and a coincident pair divides by zero. The original table uses one synthetic fit of four knots whose range ends a given fraction of the node span beyond the last knot. The error is the largest difference between served and predicted values over a grid past the range on both sides, as a fraction of the curve's size. Below the tolerance the node is put in by the test to show what the rule avoids.

| Gap as a fraction of the node span | Relative error | Node kept by the rule |
| ---: | ---: | --- |
| 1e-1 | 2.8e-16 | yes |
| 1e-2 | 1.1e-15 | yes |
| 1e-3 | 1.5e-14 | yes |
| 1e-4 | 1.6e-13 | yes |
| 1e-5 | 1.8e-12 | yes |
| 1e-6 | 1.5e-11 | no, merged |
| 1e-7 | 1.9e-10 | no, merged |
| 1e-8 | 3.1e-9 | no, merged |
| 1e-9 | 2.4e-8 | no, merged |
| 1e-10 | 1.1e-7 | no, merged |
| 1e-11 | 1.6e-6 | no, merged |
| 1e-12 | 2.4e-5 | no, merged |

The relative error is about a tenth of machine epsilon divided by the gap fraction. Consequences:

- With the tolerance at `1e-6` the worst relative error a published curve can carry from this cause is about `2e-11`, at a range end just outside the tolerance. That is five digits above rounding and far below anything a served value is read to.
- The specification's statement that the tabulation error is at rounding level is true for a range end at a knot, inside the tolerance, or a hundredth of the span or more away. It is not true in between.
- The reported tabulation error is the diagnostic for this: a cohort near the tolerance shows it.
- A larger tolerance would hold more digits. It would not move any served value, since merging is exact. `1e-6` is the specification's value, which the owner kept on 2026-12-13 with this table; it has not been compared with alternatives beyond it.

## Cost of a served value

Every call rebuilds the basis on the cohort's nodes, which factors a dense matrix of the node count. Measured on the machine of the [benchmark notes](../../../../finstack-quant/curve_fit/benches/README.md): 0.34 µs at 6 nodes, 1.1 µs at 10, 4.8 µs at 18, 23 µs at 34 and 113 µs at 66. The published curve is plain data with no prepared state, which is what makes it equal to its stored form. A reader that prepares each cohort once, or a batch read, was not built: at ten nodes a hundred thousand reads take about a tenth of a second.

## Rationale and alternatives

- **Nodes at the knots and the range ends, not a fine grid.** A grid of the curve's values would be an approximation with a spacing to choose. The knots and range ends are the smallest set through which the natural interpolant is the fitted curve.
- **The fit's basis, not core's interpolators.** `core::math::interp` has no natural cubic in value space, and using the same code for fitting and serving is what makes the two agree to rounding.
- **Interpolating on the fitting scale.** Under a transform other than identity the natural cubic through the published values is not the fitted curve. The node values are stored on the response's scale for readers and taken to the fitting scale before interpolating.
- **The spec embedded, the tables as views.** The row tables do not hold the supported range, the transform or the `unseen` policies. A consumer that interpolates the curve rows with a natural cubic and holds the curve flat outside them gets the values of `value` only when every knot lies inside the supported range, the transform is identity and no query names an unseen level. Knots chosen by support always lie inside the range ([CURVE-FIT-010](10-support-based-knots.md)); fixed knots need not.
- **The loader returns the value alone.** The contract defines no warning, so a report would always be empty.

## Limitations and failure behavior

- A served value is the fit's value. Nothing here says the fit is right; a cohort that converged to a poor curve is published as it is.
- The check grid has 8 steps per node interval. The smallest served value is the smallest on that grid, not a proven minimum of the curve.
- The loader checks structure and the rules a curve must meet to be served (cohorts in declared order, a curve exactly for converged cohorts, a finite ascending range, at least three finite strictly ascending nodes, effects of declared categorical terms in order, finite strictly ascending knots in each summary that for a converged cohort number at least three and are each a node, and a list of comparisons equal to the spec's, in order, with a largest violation exactly for those enforced). It does not check that the node values came from a fit of the embedded spec: a hand-edited curve that meets the rules loads and is served.
- Nodes closer than the merge tolerance are accepted by the loader. Only the tabulation applies the tolerance.
- `value` reads one point per call. A missing cohort, term or level is reported as not found and never defaulted, apart from the `zero` policy the spec declares.
- The hosts do not report a non-finite `x` alike. Rust and Python report the validation error of step 1. The WASM binding reads a query through its strict JSON path, where a number that is not finite is rejected before the query exists, as a `TypeError` of kind `invalid_type`. JSON text cannot hold such a number in any host. Every other error of `value` has the same kind and message in the three hosts.

## Implementation and evidence, 2027-01-01

The [fit](../../../../finstack-quant/curve_fit/src/fit.rs) tabulates each
converged cohort before reporting its comparisons. The [comparison
diagnostic](../../../../finstack-quant/curve_fit/src/constraint/rows.rs)
uses the very same [interpolant](../../../../finstack-quant/curve_fit/src/publish.rs)
as the tabulation check grid, with the published offsets in query order.
This addresses a discrepancy near the node merge threshold. Evaluating
the original coefficient vector can give a different last digit from the
value a consumer reads. The solver still checks feasibility and reports
row slack in coefficient space. `max_violation` describes the served
curve, at the pin points for equality and on the finer grid for order.

The [public regressions](../../../../finstack-quant/curve_fit/tests/curve_fit/served_violation.rs)
check a 15 bp peak between two cap points and a 0.03125 bp miss at an
equality pin. They check each numerical value as well as its agreement
with the published comparison. This internal reuse adds no prepared or
batch reading API. The [historical index reference](../../../../goldens/data/curve_fit/real_cohorts.md)
compares node positions and served values with mgcv and R's natural
interpolator at 18 queries per converged cohort. On the fixed grid the
node span is 441 sessions. A gap of 0.0002 merges and a gap of 0.001
admits the endpoint, while both exterior knots retain their unclamped
values. A transform other than identity would require a separate decision
and qualification.

## Historical evidence

- Owning [publish module](../../../../finstack-quant/curve_fit/src/publish.rs): `tabulate`, `node_positions`, `Interpolant`, `PublishedCurve::value`, `PublishedCurve::validate`, `PublishedCurve::from_slice_strict`. `FittedModel::publish` and the fit-time call are in [fit](../../../../finstack-quant/curve_fit/src/fit.rs).
- [Serving tests](../../../../finstack-quant/curve_fit/tests/curve_fit/serving.rs), executed: `value` equals `predict` on a grid two units past the range on both sides, for seen and unseen levels; the curve is flat outside the range; range ends beyond, at and inside the knots; a range end half a tolerance from a knot is not a node and costs nothing; one twice the tolerance away is a node and its reported error lies between `1e-13` and `1e-10` of the curve's size; the sweep of the table above, bounded by machine epsilon over the gap fraction; the reported smallest value equals a recomputation through `value`; an unconverged cohort reports neither number; every error of `value`.
- [Contract tests](../../../../finstack-quant/curve_fit/tests/curve_fit/contracts.rs), executed: every declared cohort is listed; serialize and load give equal bytes; equal inputs give equal bytes, also when the rows are regrouped across cohorts; a wrong, malformed or missing marker, an unknown field at each level, malformed and oversize input, and twelve broken rules are each rejected with their finding; the published schema example loads; the table views agree with the value.
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `serving_curve.json`, executed: base R's `splinefun(method = "natural")`, an interpolation this crate did not write, through node values from an R fit. A stored curve holding R's node values is loaded through the strict loader and served within `1e-12` relative of R at 61 points two units past the range, with and without a level; the crate's own fit of the same rows reproduces R's nodes, effects and served values at `1e-8`.
- Host tests, executed: the [Python tests](../../../../finstack-quant-py/tests/test_curve_fit_publish.py) and the [facade tests](../../../../finstack-quant-wasm/tests/facade/curve_fit.test.mjs) serve the same fixture through each binding. That is one reference calculation reached from three hosts, not three.
- [Cross-host golden](../../../../finstack-quant-py/tests/data/curve_fit_wasm_parity.json), executed: the Python outputs of one synthetic fit of four declared cohorts (two converged under the Huber loss, one with a single distinct `x`, one with no rows) are stored with their inputs: the diagnostics, the published curve, six predictions, 110 queries and seven errors. The [Python test](../../../../finstack-quant-py/tests/test_curve_fit_wasm_parity.py) and the [facade test](../../../../finstack-quant-wasm/tests/facade/curve_fit_parity.test.mjs) each recompute them from the stored inputs and compare at `1e-12` relative, with structure, order, strings and error kinds exact. On the machine that wrote the file the two hosts agree in every bit. The golden shows that the hosts agree; it is not evidence that the fit is right.
- [Green and Silverman 1994](../../../REFERENCES.md#green-silverman-1994), chapter 2, for the natural cubic spline, its value-second-derivative form and the uniqueness of the natural interpolant.
