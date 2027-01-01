# finstack-quant-curve_fit

Penalized additive curve fits for Finstack Quant. A model is a declarative
`ModelSpec`: a smooth base curve per cohort plus characteristic effects, a
weight scheme, a loss and its penalties, and the orders, bounds and pins the
fitted curves are held to. Alternative methodologies are configurations of
one fit path, not separate implementations.

## USD spread profile

Load [usd_spreads.json](examples/usd_spreads.json) as a `ModelSpec` for the
approved USD comparison. Supply `duration` in years, `spread` in basis
points, a positive `weight`, and text `currency` and `rating` columns.
The joint fit orders adjacent ratings at USD on their overlapping ranges
every half year, including knots and endpoints, with zero gap. A step
without USD observations on both sides is skipped. Inspect the comparison
outcomes before relying on the order.

The duration candidates are 0.5, 1, 2, 3, 5, 7, 10, 15, 20 and 30 years,
with five rows required in a candidate's cell. Huber uses 20 adapting
solves, a multiple of 1.345, a 2 bp floor, relative tolerance `1e-8` and
400 reweighted solves in total. Inspect the scale and threshold directly.
There is no automatic contamination alarm. The penalty amounts illustrate
how to specify strengths and have no portfolio calibration. The generic
API requires explicit choices. The introductory example below illustrates
a separate model.

## Position in the stack

A bindings-facing leaf. Depends on `finstack-quant-core` plus `serde` /
`serde_json` / `schemars`, on `clarabel` for the constrained solve and on
`js-sys` on wasm32 for the clock check. No
other domain crate depends on it. Its consumers are the umbrella crate, which
re-exports it as `finstack_quant::curve_fit`, and the two binding crates
`finstack-quant-py` and `finstack-quant-wasm`.

What comes from core, so that it is not written twice:

- **Linear algebra** (`math::linalg`): the pivoted Cholesky factor of the
  normal equations with its elimination order and pivots, the solve
  against it, the solve for several right-hand sides at once that gives
  the degrees of freedom, the factor and solve of the spline's banded
  system, and the two triangular solves that take a constraint row to
  whitened coordinates and a step back. The pivoted factor is the elimination core already had
  for correlation matrices, which now also returns its work in elimination
  order.
- **The spline's knot check** (`math::interp::validate_knots`): the basis
  takes knots that are finite and strictly increasing by the rule the
  market curves use. The spec, a constraint's grid and a published curve
  check their own axes, because they name the value at fault and allow
  fewer than two points.
- **The Huber weight** (`math::scaled::huber_weight`): the weight of one
  residual at a threshold.
- **Tables** (`table`): the envelope a fit reads, its borrowed typed column
  readers and the row tables a published curve returns. The fit checks the
  layout before reading required, finite cells in row order.
- **Persisted contracts** (`contract`): the marker, the strict loader and
  its limits, for the spec and the published curve.
- **Schemas** (`schema`), **dates** (`dates`, `wire`), **errors** and the
  small `validation` helpers.

What stays here, because core and the `features` crate have no equivalent:

- The natural cubic basis in knot values and its curvature penalty. Core's
  natural cubic is an interpolant of log discount factors; a fit needs the
  basis as a matrix, and the published curve is served by the same code.
- The symmetric scaling of the normal equations and the pivot gate: what
  a pivot below the threshold, or an elimination that ends early, means
  for a cohort.
- The weighted median and the scale from it, the Kish effective sample
  size, the loop that reweights and solves again under the Huber loss, and
  the constrained program. The median is
  found by selection, with the standard library's `select_nth_unstable_by`
  for the split. Core's median is unweighted and interpolates; `features` computes an unweighted median
  absolute deviation with the exact factor `1.482602...`, where the scale
  here uses `1.4826` by its accepted rule.

There is no financial-domain type here: no `Money`, no currency, no day
count. The spec names the columns it reads and carries the response's unit
label to the outputs unchanged; the toolkit never converts units. A published
curve carries one date as a label, and nothing is computed from it. Errors are
`finstack_quant_core::Error`, and the strict loaders return
`finstack_quant_core::contract::ContractError`.

## Public API

| Item | Role |
|------|------|
| `ModelSpec` | The model, as data: cohorts, response, weights, terms, loss, hyperparameters, solve controls, constraints |
| `ConstraintSpec` | One constraint of a spec: a `Comparison` of two `Side`s over a `Grid`, or an `OrderedLadder` that stands for several |
| `ModelSpec::from_slice_strict` | Load a persisted spec under resource limits, rejecting unknown fields and a wrong marker, then validate it |
| `ModelSpec::validate` | Check every rule of a spec built in memory that does not depend on the data |
| `ModelSpec::get_columns` | The table columns a fit reads, for a host that builds the table from a wider data frame |
| `ModelSpec::get_prediction_columns` | The table columns a prediction reads: those of a fit less the response and the weights |
| `fit` | Fit a spec to a `TableEnvelope`: one cohort at a time, or every cohort in one problem under the `joint` mode |
| `FittedModel::predict` | One predicted value per row, from the row's own cohort |
| `FittedModel::get_diagnostics` | `Diagnostics`: one `CohortSummary` per declared cohort, with its `Outcome`; the part of a joint fit's degrees of freedom that lies on shared terms; and one `ConstraintSummary` per comparison, with each grid row's slack |
| `FittedModel::get_spec` | The spec the model was fitted from |
| `FittedModel::publish` | `PublishedCurve`: the form that is stored and served, under a date label |
| `PublishedCurve::value` | The curve at one `CurveQuery`: a cohort, an `x` and the levels to add |
| `PublishedCurve::from_slice_strict` | Load a persisted curve under resource limits, rejecting unknown fields and a wrong marker, then validate it |
| `PublishedCurve::validate` | Check the rules a curve built in memory must meet to be served |
| `PublishedCurve::get_curve_rows`, `get_effect_rows` | The nodes and the effects as row tables, for stores that keep rows |
| `schema::ARTIFACTS` | The JSON Schemas this crate publishes |

## The spec

```json
{
  "schema": "finstack_quant.curve_fit_spec/1",
  "cohort": { "mode": "independent", "column": "rating", "levels": ["AAA", "AA", "A", "BBB", "BB", "B"] },
  "response": { "column": "spread", "transform": "identity", "unit": "bp" },
  "weights": { "kind": "effective_sample_size", "column": "weight" },
  "terms": [
    { "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
      "knots": { "kind": "support",
                 "candidates": [0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0],
                 "min_count": 5 },
      "scope": "per_cohort",
      "penalties": [{ "kind": "curvature", "weight": "lambda_s" }] },
    { "kind": "categorical", "name": "currency", "column": "currency", "unseen": "error",
      "scope": "per_cohort",
      "penalties": [{ "kind": "ridge", "weight": "lambda_a" }] }
  ],
  "loss": { "kind": "huber", "multiple": 1.345, "floor": 2.0, "burn_in": 5 },
  "search": { "kind": "fixed", "values": {
    "lambda_a": { "scalar": 5.0 },
    "lambda_s": { "per_cohort": { "A": 5.0, "AA": 10.0, "AAA": 10.0, "B": 2.0, "BB": 2.0, "BBB": 5.0 } }
  } },
  "control": { "tolerance": 1e-8, "max_iterations": 400, "min_pivot": 1e-10,
               "feasibility_tolerance": 1e-9 },
  "constraints": [
    { "kind": "compare", "name": "aaa_not_negative",
      "high": { "kind": "row", "cohort": "AAA",
                "effects": [{ "kind": "average", "term": "currency" }] },
      "low": { "kind": "constant", "value": 0.0 },
      "grid": { "column": "duration",
                "points": { "kind": "stepped", "over": "overlap", "step": 0.5 },
                "pairing": "same" },
      "relation": "ge", "gap": 0.0 }
  ]
}
```

The column names and numbers above are illustrative, not a calibrated model.

| Field | Meaning |
|-------|---------|
| `schema` | Contract marker; exactly `"finstack_quant.curve_fit_spec/1"` |
| `cohort` | `independent`: one fit per declared level of a string column, in the declared order. `joint`: the same cohorts fitted in one problem, so that a term can be `shared`. `pooled`: one fit over every row, named by `label` |
| `response` | The numeric response column, its transform to the fitting scale (`identity`), and a unit label carried to the outputs |
| `weights` | `raw`: the weight column as given. `effective_sample_size`: rescaled per cohort to sum to the Kish effective sample size |
| `terms` | Exactly one `spline` (natural cubic, knot-value coefficients, carries the level) and any number of `categorical` effects. The spline's `knots` are `fixed`, or chosen for each cohort by `support`; see Knots below. Each states its `scope`: `per_cohort` for coefficients of the cohort's own, `shared` for one set every cohort of a joint fit uses |
| `loss` | `squared`, or `huber` with threshold `max(floor, multiple * scale)` and the scale frozen after `burn_in` reweighted solves |
| `search` | `fixed`: the value of every hyperparameter a penalty names, as one `scalar` or one value `per_cohort` |
| `control` | Convergence `tolerance`, `max_iterations`, the smallest scaled Cholesky pivot `min_pivot`, and the `feasibility_tolerance` within which a constraint row counts as satisfied and as binding |
| `constraints` | Orders, bounds and pins on the fitted curves, each a `compare` or an `ordered_ladder`; empty for none. See Constraints below |

Rules checked before any data is read:

- Every name, column and label is nonempty; cohort levels and term names are
  unique.
- Exactly one term is a spline.
- Fixed knots and candidate knots are finite, strictly increasing, and at
  least three. `min_count` is at least one. Knots chosen by `support` need
  the `per_cohort` scope.
- A spline takes only `curvature` penalties; a categorical takes only `ridge`.
- Every hyperparameter a penalty names is supplied, and no other. Each value
  is finite and not negative; zero switches the penalty off. A `per_cohort`
  value has exactly the declared cohorts as keys.
- A `shared` term needs the `joint` cohort mode, and a hyperparameter that
  weights one of its penalties is a `scalar`.
- Huber `multiple` and `floor` are finite and positive; `burn_in` is below
  `max_iterations`.
- `tolerance` and `min_pivot` lie strictly between 0 and 1; `max_iterations`
  is at least 1; `feasibility_tolerance` is finite and positive.
- Constraint names are nonempty and unique. A side names a declared cohort
  and states every categorical term exactly once; two different cohorts in
  one constraint need the `joint` cohort mode. A grid names the spline's `x`
  column. The rest are listed under Constraints.

No field has a default, and an unknown field is rejected at every level. A
ladder's `within` is the one field that takes `null`, and it must still be
written. Maps are ordered by key, so equal specs serialize to equal bytes.

## Fitting

`fit` checks the spec and the whole table, then fits the cohorts serially in
the order the spec declares them, or all at once under the `joint` mode. The result is a deterministic function of
the table as given, row order included.

- **Columns.** The response, the weights and the spline's `x` are `Float64`
  or `NullableFloat64` columns; the cohort column and each categorical's
  column are `String` or `NullableString`. Other columns are ignored.
- **Nothing is dropped.** A null, a non-finite number, a weight that is not
  positive, an empty level or an undeclared cohort value is an error naming
  the column and the first offending row, counted from zero. Clean the data
  before fitting.
- **A thin cohort is an outcome, not an error.** Each declared cohort ends
  as `converged`, `not_converged` (the iteration budget ran out),
  `unidentified` (fewer than two distinct `x`, fewer than three supported
  knots, or a scaled Cholesky pivot below `min_pivot`), `no_data` or
  `solve_failed` (the solve under the spec's constraints gave no fit that
  holds them; see Constraints). The other cohorts are fitted as usual.
  Only a converged cohort is predicted.
- **Range.** `predict` clamps `x` to the range of `x` the row's cohort was
  fitted on, so the curve is flat outside it. This is the crate's only
  extrapolation rule.
- **Unseen levels.** Prediction and serving use the term's training levels,
  pooled across fitted cohorts for a shared term. An absent level contributes
  zero under `unseen: "zero"` and raises an error under `unseen: "error"`.
  Constraint templates require local support even for shared terms.
- **Units.** A penalty weight is not scale-free: it depends on the weight
  scheme and on the units of `x`. The response is fitted in the unit it is
  given in.

### Knots

The spline's `knots` are the same for every cohort, or chosen for each
cohort from where its own rows lie.

- **`fixed`** lists the knots in `values`. Every cohort is fitted on them,
  wherever its rows lie.
- **`support`** lists `candidates` and a `min_count`. Each candidate owns a
  cell of `x`: from the midpoint with the candidate below it up to, but not
  including, the midpoint with the candidate above. The first cell has no
  lower end and the last has no upper end. A cohort keeps a candidate that
  lies inside the range of `x` of the cohort's rows, ends included, and
  whose cell holds at least `min_count` of those rows.
- **Rows are counted, not weighted.** A row counts once whatever its weight.
- **Rounded boundaries.** A tie at a binary64 midpoint goes to the higher
  candidate. If the midpoint rounded onto the lower candidate, advance it
  to the next representable coordinate so the lower candidate keeps its
  own observations.
- **The cells do not move.** They are cut once from the whole candidate
  list. The rows in a dropped candidate's cell are not handed to a
  neighbor: they are fitted, and they support no knot.
- **Fewer than three kept knots is an outcome.** The cohort ends as
  `unidentified` with the check `knots`, and the other cohorts are fitted as
  usual.
- **Support knots are per cohort.** Each cohort then has its own number of
  spline coefficients. A `shared` spline has one set of knots and takes
  `fixed` knots only.
- **The kept knots are listed.** Each cohort's summary has `knots`, in the
  diagnostics and on the published curve: the candidates its rows support,
  or the `fixed` values. A cohort refused for fewer than three lists the
  ones it kept, and a cohort with no rows lists none.

The introductory example uses illustrative choices. The USD profile
above fixes the production candidates and count for that use case. See
[the record](../../docs/decisions/financial/curve-fit/10-support-based-knots.md).

### Joint fits

Under `"mode": "joint"` the cohorts are fitted in one problem. Without
shared terms or linking constraints the squared-loss objective separates.
Under Huber the independent and joint loops can stop on different steps.
If all subsequent coefficient changes contract by at most a fixed
`rho < 1`, the remaining movement is bounded by `rho / (1 - rho)` times
the last step at the earlier stop. The iteration count alone provides no
such guarantee.

- **A shared categorical** is one set of effects for every cohort. Its
  levels are those any fitted cohort holds, and the effects sum to zero over
  the fitting weights of all the fitted cohorts together. Each cohort
  publishes the same effects, so a level one cohort never held is served in
  it at the value the others gave it. `unseen` then refers to a level no
  fitted cohort held.
- **A shared spline** is one curve for every cohort. Each cohort is still
  served on the range of its own `x`, flat beyond it.
- **A cohort without enough data is left out.** A cohort with no rows, with
  fewer than two distinct `x`, or with fewer than three supported knots gets
  its outcome and takes no part in the problem: its rows do not move a shared term, and the other cohorts are
  fitted as if those rows were not in the table.
- **The fitted cohorts share one outcome.** One matrix is factored and one
  stop test is applied. A pivot below `min_pivot` makes every fitted cohort
  `unidentified`, an exhausted budget makes every one `not_converged`, and
  a failed solve under the constraints makes every one `solve_failed`,
  whichever cohort caused it. Each reports the one count of reweighted
  solves and the one smallest pivot. With no shared term this is stricter
  than `independent`, which loses only the cohort at fault.
- **The Huber scale stays per cohort.** Each cohort's threshold comes from
  its own residuals, so one cohort's dispersion does not set another's.
- **Degrees of freedom are split.** A cohort's `degrees_of_freedom` counts
  its own coefficients. The coefficients of shared terms are counted once,
  in `shared_degrees_of_freedom` on the diagnostics and on the published
  curve. That field is absent unless the fit is joint and converged, and
  zero when no term is shared.
- **Cost.** A joint fit solves one dense system over every coefficient, and
  its time grew three- to fourfold when the coefficients doubled: about
  9 ms for 20 cohorts and 163 coefficients under the Huber loss, and 25 ms
  for 40 cohorts and 323, against 4 ms and 7 ms for the independent fits
  ([`benches/README.md`](benches/README.md)).
- **The pivot threshold** applies to the full matrix. See the
  [joint study](../../docs/decisions/financial/curve-fit/joint-evidence.md)
  for evidence on shared terms and sensitivity to conditioning.

The owner confirmed these rules on 2026-12-13; see
[the record](../../docs/decisions/financial/curve-fit/07-joint-fits-and-shared-terms.md).

### Constraints

A constraint compares two hypothetical observations on the fitting scale,
never coefficients. `compare` asks that `high - low` be at least `gap`
(`"relation": "ge"`) or equal to it (`"eq"`) at every point of its grid.

```json
{ "kind": "ordered_ladder", "name": "rating_order",
  "across": ["AAA", "AA", "A", "BBB", "BB", "B"], "within": null,
  "others": [{ "kind": "level", "term": "currency", "level": "USD" }],
  "grid": { "column": "duration",
            "points": { "kind": "stepped", "over": "union", "step": 0.5 },
            "pairing": "same" },
  "gap": 0.0 }
```

- **Sides.** A `row` side is a cohort and the way each categorical term
  enters: `average` (zero effect, the weighted mix of the term's training
  rows, pooled for a shared term), `level` (one named level) or `mix` (shares of
  levels, not negative, summing to one within `1e-9`). A `constant` side is
  a number. Every categorical term is stated; none is defaulted.
- **Like for like.** At `average` a per-cohort term uses each cohort's own
  mix. When the mixes differ, cohorts that are in order observation for
  observation can have base curves in the other order, and forcing those
  apart moves both. A `level` or a `mix` puts the same hypothetical
  observation on both sides. A `shared` term at the same level on both
  sides cancels out of the row.
- **Grids.** `fixed` uses the listed points. `stepped` builds the points
  from the data, over the `overlap` or the `union` of the two sides'
  supported ranges: both ends of the span; each end of a side's range and
  each knot of either side's cohort strictly inside it, where a served curve
  changes its form; and
  a point every `step` from the lower end. A point closer than `1e-6` of
  the span to one already taken is not added. The stepped grid may contain up
  to 10,000 distinct points after merging, including knots and endpoints.
- **Pairing.** `same` reads both sides at each point. `consecutive` reads
  the high side at each point and the low side at the point before it; with
  one template on both sides and a gap of zero that is a curve that does not
  fall.
- **Served values.** A side is read as `predict` and `value` read it, flat
  beyond its cohort's supported range. Only a `union` grid therefore orders
  two curves past the end of the shorter range.
- **Ladders.** `ordered_ladder` stands for the `ge` comparisons of an order
  across the cohorts in `across` and, inside each cohort, across the levels
  of one categorical term (`within`, or `null` for cohorts alone), both
  lists lowest first: each level against the level before it, and the first
  level of each cohort against the last level of the cohort before it.
  `others` states every other categorical term for both sides. Each
  comparison carries the ladder's name, grid and gap.
- **One mechanism.** A rating order, a monotone curve (`consecutive`, one
  template twice), a curve at or above zero (a `constant` low side) and a
  pin to a known value (`eq` against a `constant`, on a fixed point) are all
  comparisons.

What a fit does with them:

- **The unconstrained fit comes first.** When it satisfies every row within
  `feasibility_tolerance` it is the result, to the last bit, and the solver
  is not called.
- **Otherwise the fit is the minimizer among the coefficients the rows
  allow**, found by `clarabel` as a convex quadratic program in the
  coordinates in which the penalized matrix is the identity, and checked in
  original units before it is returned. The program is scaled first, so
  neither the scale of the weights nor the unit of the response decides
  whether it is solved.
- **Huber loss.** The scale and threshold are the ones the unconstrained fit
  froze. The weights are recomputed at the constrained coefficients and the
  constrained solve repeated until the coefficients stop moving by more than
  `tolerance`. The reweighted solves of both stages count against the one
  `max_iterations`, and `iterations` reports their total.
- **A problem that does not converge without its rows is not tried with
  them.** Its cohorts keep their outcome, and comparisons that name them are
  skipped.
- **Skipped comparisons.** The reasons are `cohort_not_fitted`,
  `unseen_level` and `empty_grid`. Every named level, including a zero-share
  entry in a mix, must have observations in the named cohort even when
  the term is shared. A grid can have no overlap or too few points for
  consecutive pairing. No step bridges a skipped rating or level.
- **Cancellation.** Distinct grid points and explicit mixes retain their
  differences. When comparing a mix with its own average, the block is
  zero if every free coordinate cancels within four machine epsilons
  times the sum of the magnitudes of its two contributions.
- **Proved contradictions** cause `Error::Validation`. A solver certificate
  names the heaviest inequality if its weight reaches half the largest
  absolute weight, taking the first on ties. Otherwise it names the last
  selected equality reaching half. Other rows can also be involved.
- **The equality cutoff is a conditioning check, not proof of contradiction.**
  The solver chooses well-separated equality rows, each with more than one
  part in 100,000 of its whitened normal left after projecting out the
  chosen rows. Omitted rows must agree within `feasibility_tolerance`.
  If one does not, an impossible zero row or conflicting exactly proportional
  rows are a validation error. A conflict the reduction cannot prove is
  `solve_failed` with reason `stopped`. Dense equality grids can still be
  held by a few well-separated rows.
- **A solve the constraints defeat is an outcome.** When the solver stops
  without a fit and without a proof that none exists, or returns a fit that
  leaves a row outside `feasibility_tolerance`, the cohorts of that problem
  end as `solve_failed` with the failure (`stopped` or
  `row_outside_tolerance`). They are not predicted or published, and
  comparisons that name them are skipped. The other problems of an
  `independent` fit are not affected.
- **Between grid points nothing is held.** For every enforced comparison
  the diagnostics give each row's slack (`high - low - gap`), whether it
  binds and its multiplier at the solved coefficients. They also report
  `max_violation` on the served interpolants and effects. For a `ge` comparison
  that is the largest miss on a finer grid made of the comparison's points
  and both ends of each side's range, with every interval cut into 8 equal
  steps. For an `eq` comparison it is the largest miss at the comparison's
  own points: an equality says nothing about the curve away from them, and
  nothing is measured there.
- **Multipliers are not unique** when binding rows depend on one another,
  which is the normal case on a grid denser than the spline. The solution
  and the slacks are. A row that does not bind reports a multiplier of zero.
- **Degrees of freedom ignore binding rows**, so they overstate the freedom
  of a constrained fit. Each cohort's `binding_rows` gives the count for its
  problem.

Limits, measured:

- **`feasibility_tolerance` is an absolute amount** on the fitting scale. It
  cannot sit below the rounding of the fitted values. On a synthetic design
  close to the pivot threshold (smallest pivot `5.6e-10`, coefficients near
  `3.7e5`) a tolerance of `1e-9` left a row at `-1.1e-9`, and the cohort
  ended as `solve_failed`.
- **Close pins can stop a solve even when a curve could meet both.** In
  the regression case, pins `1e-7` apart in `x` stop the solve for equal
  and unequal targets. The unequal targets fit when the pins are `0.001`
  apart. The separation needed to resolve the pins depends on the spline
  and data, not on a fixed distance in `x`.
- **Close to the pivot threshold the reweighting can be slow.** The same
  design under binding rows met `tolerance` `1e-6` in 46 reweighted solves
  and `1e-8` in 79, and needed 7,745 for `1e-10`. A well-conditioned design
  took 19, 26, 33 and 40 for `1e-6` to `1e-12`.
- **Cost.** One constrained solve took about 3.6 ms at 43 coefficients and
  112 rows and about 99 ms at 163 coefficients and 532 rows; under the Huber
  loss there is one for each reweighting after the unconstrained fit
  ([`benches/README.md`](benches/README.md)).
- **A published curve carries the spec, and so its constraints,** and for
  each comparison whether it was enforced or why it was skipped, with its
  `max_violation`. Which grid rows bind is read from the fit's diagnostics.

The owner confirmed these rules on 2026-12-13; see the records
of the [solver](../../docs/decisions/financial/curve-fit/08-constrained-minimum-and-solver-choice.md)
and of the [constraints](../../docs/decisions/financial/curve-fit/09-comparisons-ladders-and-constrained-fits.md).

### Diagnostics

The diagnostics of a cohort give its row count, weight sum, Kish effective
sample size, knots, reweighted solves, effective degrees of freedom, binding
constraint rows, Huber scale and threshold, and the smallest scaled pivot
met. A converged cohort also reports the smallest value of its published
base curve and its tabulation error, both described under Publishing and
serving. The diagnostics of a constraint are described under Constraints.

**The iteration budget.** The Huber loop converges linearly, so the number
of reweighted solves grows with the logarithm of `tolerance` and with how
contaminated a small cohort is. The example above sets `max_iterations` to
400: at its loss settings the slowest of the small synthetic cohorts in
[`benches/README.md`](benches/README.md) needed 169 solves, and the budget
is kept at no less than twice the largest count seen there.

**The pivot threshold.** `min_pivot` is compared with the smallest pivot met
when a cohort's penalized matrix is factored, after each coefficient is
scaled so that the matrix has a unit diagonal. It has no unit and does not
depend on how any one column of the design is scaled. The examples use
`1e-10`. In the
[calibration](../../docs/decisions/financial/curve-fit/05-penalized-solve-and-identifiability.md)
every synthetic design that should fit reported a pivot of `1.6e-2` or more
and every singular one a pivot at rounding level, so `1e-10` has at least
five decades on either side of it. What the threshold decides are the
designs in between:

- A curvature penalty beyond about `1e10` times the data term is reported
  `unidentified`, although its limit, a straight line, is well defined. Use
  fewer knots, not an extreme penalty.
- A coefficient that no row reaches is identified only through its penalty,
  so a cohort can move from `converged` to `unidentified` as the penalty
  fades, with no change in the data.
- A cohort that passes close to the threshold is solved with few accurate
  digits. Each cohort's diagnostics report the smallest pivot it met: read
  it before moving the threshold. A higher threshold turns more of those
  cohorts into `unidentified`; a lower one accepts solves that keep fewer
  digits.

The original calibration covers synthetic designs of up to sixty coefficients.
See the [market panel](../../docs/decisions/financial/curve-fit/real-data.md)
and [bond samples](../../docs/decisions/financial/curve-fit/bond-sample.md)
for checks on observed data.

## Publishing and serving

`FittedModel::publish` gives a `PublishedCurve`: every declared cohort in
declared order with its summary, and for each cohort that converged its
tabulated base curve and its categorical effects. It embeds the spec, so it
is stored and served on its own, without the training data. Its JSON carries
the marker `"finstack_quant.curve_fit_published_curve/1"`, and equal fits
published under equal dates give equal bytes.

- **Nodes.** The base curve is stored as its values at every knot of the
  cohort plus the two ends of the cohort's supported range. A range end closer to a knot than
  `1e-6` of the node span is not added; the exact end stays in `x_min` or
  `x_max`.
- **Serving.** `value` clamps `x` to `[x_min, x_max]`, evaluates the natural
  cubic interpolant through the nodes with the same basis code the fit uses,
  adds the effect of each level the query names, and returns the result in
  the response's unit. Tabulation can introduce rounding error,
  especially near a merged node. The check grid samples the difference
  from `predict` and does not bound it at every point.
- **Levels.** A term the query omits contributes zero: the mix uses
  the term's training shares, pooled for shared effects. An empty map asks for the base curve. A
  level outside the term's training vocabulary follows the term's `unseen` policy.
- **Constraints.** `constraints` lists every comparison of the spec in
  declared order, each ladder replaced by its comparisons, with its outcome
  (`enforced`, or `skipped` with the reason) and its `max_violation`: the
  entry of the fit's diagnostics without its grid rows. A reader of the
  stored curve sees which comparisons the curves were held to. Serving does
  not use it.
- **Check grid.** At fit time every node interval is cut into 8 equal steps.
  `min_curve_value` is the smallest served base value on that grid, which
  flags a curve that goes below zero. `tabulation_error` is the largest
  difference there between the served and the fitted base curve. It is at
  rounding level unless a range end lies just outside the merge tolerance,
  where it reaches about `2e-11` of the curve's size.
- **Row tables.** `get_curve_rows` (`cohort`, `x`, `value`) and
  `get_effect_rows` (`cohort`, `term`, `level`, `value`, `unit`) are views.
  They do not hold the supported range, the transform or the `unseen`
  policies, and a curve is not rebuilt from them.
- **Cost.** `value` reads one point and rebuilds the cohort's interpolation
  on each call: about a microsecond at ten nodes and a tenth of a millisecond
  at sixty-six. There is no batch read.

## Example

```rust
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_curve_fit::{CurveQuery, ModelSpec, Outcome, PublishedCurve, Term, fit};

let json = r#"{
  "schema": "finstack_quant.curve_fit_spec/1",
  "cohort": { "mode": "pooled", "label": "ALL" },
  "response": { "column": "spread", "transform": "identity", "unit": "bp" },
  "weights": { "kind": "raw", "column": "weight" },
  "terms": [{
    "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
    "knots": { "kind": "fixed", "values": [1.0, 5.0, 10.0] },
    "scope": "per_cohort",
    "penalties": [{ "kind": "curvature", "weight": "lambda" }]
  }],
  "loss": { "kind": "squared" },
  "search": { "kind": "fixed", "values": { "lambda": { "scalar": 1.0 } } },
  "control": { "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10,
               "feasibility_tolerance": 1e-9 },
  "constraints": []
}"#;

let spec = ModelSpec::from_slice_strict(json.as_bytes(), &LoadLimits::default())?;
assert!(matches!(spec.terms[0], Term::Spline { .. }));

// Loading and serializing again gives the same bytes.
let bytes = serde_json::to_vec(&spec)?;
let again = ModelSpec::from_slice_strict(&bytes, &LoadLimits::default())?;
assert_eq!(bytes, serde_json::to_vec(&again)?);

// Rows on the line 50 + 2 x, which the curvature penalty leaves alone.
let duration = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0];
let column = |name: &str, values: Vec<f64>| TableColumn::new(name, TableColumnData::Float64(values));
let training = TableEnvelope::new(
    vec![
        column("duration", duration.to_vec()),
        column("spread", duration.iter().map(|x| 50.0 + 2.0 * x).collect()),
        column("weight", vec![1.0; 6]),
    ],
    Default::default(),
)?;
let model = fit(&spec, &training)?;
assert_eq!(model.get_diagnostics().cohorts[0].outcome, Outcome::Converged {});

// Beyond the fitted range the curve is flat: 12 is predicted as 10.
let rows = TableEnvelope::new(vec![column("duration", vec![4.0, 12.0])], Default::default())?;
let predicted = model.predict(&rows)?;
assert!((predicted[0] - 58.0).abs() < 1e-9 && (predicted[1] - 70.0).abs() < 1e-9);

// The published curve serves the same values with no training data, and
// loads back from its JSON unchanged.
let published = model.publish(finstack_quant_core::dates::parse_iso_date("2026-06-30")?);
let query = CurveQuery { cohort: "ALL".to_string(), x: 12.0, levels: Default::default() };
assert!((published.value(&query)? - 70.0).abs() < 1e-9);
let stored = serde_json::to_vec(&published)?;
assert_eq!(PublishedCurve::from_slice_strict(&stored, &LoadLimits::default())?, published);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Errors

| Failure | Result |
|---------|--------|
| A spec built in memory breaks a rule | `ModelSpec::validate` returns `Error::Validation` naming the rule |
| Malformed JSON, a wrong or missing marker, an unknown field, or a broken rule in a persisted spec or published curve | `ModelSpec::from_slice_strict` or `PublishedCurve::from_slice_strict` returns `ContractError::Report` with one finding |
| Input longer or more deeply nested than the limits allow | `ContractError::LimitExceeded` |
| A column the spec names is absent or has another type; a null, a non-finite number, a non-positive weight, an empty level or an undeclared cohort | `fit` returns `Error::Validation` naming the column and the first offending row |
| A stepped grid exceeding 10,000 distinct points | `Error::Validation` naming the constraint and cap |
| A WASM solve needs Clarabel but the host lacks `performance.now()` | Computation error before solver construction |
| A proved contradiction | `fit` returns `Error::Validation` naming the constraint, its two sides and the grid point |
| The raw weight sum overflows or a positive Kish weight cannot be represented | `fit` returns `Error::Computation` |
| The constrained solve does not finish, or leaves a row outside `feasibility_tolerance` | Not an error: the outcome `solve_failed` for the cohorts of that problem, with the failure |
| The solver's library rejects the program it is handed, which no input is known to cause | `fit` returns `Error::Calibration` with the category `curve_fit_constrained_solve` |
| A comparison that names a cohort with no converged fit or a locally absent level, or whose grid is empty | Not an error: a `ConstraintSummary` with the outcome `skipped` and its reason |
| A row whose cohort has no converged fit, or a level outside the term's training vocabulary under `unseen: "error"` | `FittedModel::predict` returns `Error::Validation` naming the row |
| A query for a cohort the curve does not list, a term that is not a categorical term of the spec, or a level outside the term's training vocabulary under `unseen: "error"` | `PublishedCurve::value` returns `InputError::NotFound` naming it |
| A query with a non-finite `x`, or for a cohort listed without a curve | `PublishedCurve::value` returns `Error::Validation`, with the cohort's outcome in the message |
| A cohort with no rows, one the data cannot identify, one that runs out of iterations, or one whose constrained solve fails | Not an error: an `Outcome` in the diagnostics, and a published cohort with no curve |

## Schemas

`cargo run -p finstack-quant-curve_fit --bin gen_curve_fit_schemas` writes the
checked-in JSON Schemas under `schemas/`; `mise run gen-write` runs it with
every other generator.

## Methodology

The choices behind this crate are recorded under
[`docs/decisions/financial/curve-fit`](../../docs/decisions/financial/curve-fit/README.md):
the spline basis, penalty and range rule; the categorical coding; the weight
schemes; the Huber loop with its measured burn-in behavior; the checked
solve with the calibration of `min_pivot`; the tabulation and serving of
a published curve with the measured cost of the merge tolerance; joint fits
and shared terms; the constrained minimum and the choice of its solver;
comparisons, ladders and the constrained fit; and knots chosen by support.
The [qualification report](../../docs/decisions/financial/curve-fit/qualification.md)
records the 2027-01-01 decisions, independent controls and limits of the data.

Reference fits from R and Python are described in
[`goldens/data/curve_fit`](../../goldens/data/curve_fit/README.md), and timings and
iteration counts in [`benches`](benches/README.md).
