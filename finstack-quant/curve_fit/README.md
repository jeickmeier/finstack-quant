# finstack-quant-curve_fit

Penalized additive curve fits for Finstack Quant. A model is a declarative
`ModelSpec`: a smooth base curve per cohort plus characteristic effects, a
weight scheme, a loss and its penalties. Alternative methodologies are
configurations of one fit path, not separate implementations.

## Position in the stack

A bindings-facing leaf. Depends on `finstack-quant-core` (errors, the table
envelope, the Cholesky factor and solve, the persisted-contract loader, the
schema registry) plus `serde` / `serde_json` / `schemars`; no other domain
crate depends on it. Its consumers are the
umbrella crate, which re-exports it as `finstack_quant::curve_fit`, and the
two binding crates `finstack-quant-py` and `finstack-quant-wasm`.

There is no financial-domain type here: no `Money`, no currency, no day
count. The spec names the columns it reads and carries the response's unit
label to the outputs unchanged; the toolkit never converts units. A published
curve carries one date as a label, and nothing is computed from it. Errors are
`finstack_quant_core::Error`, and the strict loaders return
`finstack_quant_core::contract::ContractError`.

## Public API

| Item | Role |
|------|------|
| `ModelSpec` | The model, as data: cohorts, response, weights, terms, loss, hyperparameters, solve controls |
| `ModelSpec::from_slice_strict` | Load a persisted spec under resource limits, rejecting unknown fields and a wrong marker, then validate it |
| `ModelSpec::validate` | Check every rule of a spec built in memory that does not depend on the data |
| `ModelSpec::get_columns` | The table columns the spec reads, for a host that builds the table from a wider data frame |
| `fit` | Fit a spec to a `TableEnvelope`: one cohort at a time, or every cohort in one problem under the `joint` mode |
| `FittedModel::predict` | One predicted value per row, from the row's own cohort |
| `FittedModel::get_diagnostics` | `Diagnostics`: one `CohortSummary` per declared cohort, with its `Outcome`, and the part of a joint fit's degrees of freedom that lies on shared terms |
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
      "knots": { "kind": "fixed", "values": [1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0] },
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
  "control": { "tolerance": 1e-8, "max_iterations": 400, "min_pivot": 1e-10 }
}
```

The column names and numbers above are illustrative, not a calibrated model.

| Field | Meaning |
|-------|---------|
| `schema` | Contract marker; exactly `"finstack_quant.curve_fit_spec/1"` |
| `cohort` | `independent`: one fit per declared level of a string column, in the declared order. `joint`: the same cohorts fitted in one problem, so that a term can be `shared`. `pooled`: one fit over every row, named by `label` |
| `response` | The numeric response column, its transform to the fitting scale (`identity`), and a unit label carried to the outputs |
| `weights` | `raw`: the weight column as given. `effective_sample_size`: rescaled per cohort to sum to the Kish effective sample size |
| `terms` | Exactly one `spline` (natural cubic, knot-value coefficients, carries the level) and any number of `categorical` effects. Each states its `scope`: `per_cohort` for coefficients of the cohort's own, `shared` for one set every cohort of a joint fit uses |
| `loss` | `squared`, or `huber` with threshold `max(floor, multiple * scale)` and the scale frozen after `burn_in` reweighted solves |
| `search` | `fixed`: the value of every hyperparameter a penalty names, as one `scalar` or one value `per_cohort` |
| `control` | Convergence `tolerance`, `max_iterations`, and the smallest scaled Cholesky pivot `min_pivot` |

Rules checked before any data is read:

- Every name, column and label is nonempty; cohort levels and term names are
  unique.
- Exactly one term is a spline.
- Fixed knots are finite, strictly increasing, and at least three.
- A spline takes only `curvature` penalties; a categorical takes only `ridge`.
- Every hyperparameter a penalty names is supplied, and no other. Each value
  is finite and not negative; zero switches the penalty off. A `per_cohort`
  value has exactly the declared cohorts as keys.
- A `shared` term needs the `joint` cohort mode, and a hyperparameter that
  weights one of its penalties is a `scalar`.
- Huber `multiple` and `floor` are finite and positive; `burn_in` is below
  `max_iterations`.
- `tolerance` and `min_pivot` lie strictly between 0 and 1; `max_iterations`
  is at least 1.

No field has a default, and an unknown field is rejected at every level. Maps
are ordered by key, so equal specs serialize to equal bytes.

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
  `unidentified` (fewer than two distinct `x`, or a scaled Cholesky pivot
  below `min_pivot`) or `no_data`. The other cohorts are fitted as usual.
  Only a converged cohort is predicted.
- **Range.** `predict` clamps `x` to the range of `x` the row's cohort was
  fitted on, so the curve is flat outside it. This is the crate's only
  extrapolation rule.
- **Unseen levels.** A level the cohort's training rows did not hold
  contributes zero under `unseen: "zero"` and is an error under
  `unseen: "error"`.
- **Units.** A penalty weight is not scale-free: it depends on the weight
  scheme and on the units of `x`. The response is fitted in the unit it is
  given in.

### Joint fits

Under `"mode": "joint"` the cohorts are fitted in one problem. With every
term `per_cohort` the result is the independent fits again, to rounding
under squared loss and within a small multiple of `tolerance` under the
Huber loss; the mode exists for the terms the cohorts share.

- **A shared categorical** is one set of effects for every cohort. Its
  levels are those any fitted cohort holds, and the effects sum to zero over
  the fitting weights of all the fitted cohorts together. Each cohort
  publishes the same effects, so a level one cohort never held is served in
  it at the value the others gave it. `unseen` then refers to a level no
  fitted cohort held.
- **A shared spline** is one curve for every cohort. Each cohort is still
  served on the range of its own `x`, flat beyond it.
- **A cohort without enough data is left out.** A cohort with no rows, or
  with fewer than two distinct `x`, gets its outcome and takes no part in
  the problem: its rows do not move a shared term, and the other cohorts are
  fitted as if those rows were not in the table.
- **The fitted cohorts share one outcome.** One matrix is factored and one
  stop test is applied. A pivot below `min_pivot` makes every fitted cohort
  `unidentified`, and an exhausted budget makes every one `not_converged`,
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
  its time grew five- to sixfold when the coefficients doubled: about 34 ms
  for 20 cohorts and 163 coefficients under the Huber loss, and 168 ms for
  40 cohorts and 323, against 7 ms and 15 ms for the independent fits
  ([`benches/README.md`](benches/README.md)).
- **The pivot threshold** was calibrated on single cohorts. It carries over
  to a joint fit with no shared term and has not been calibrated for one
  with a shared term.

These rules rest on a proposal the owner has not confirmed; see
[the record](../../docs/decisions/financial/curve-fit/07-joint-fits-and-shared-terms.md).

### Diagnostics

The diagnostics of a cohort give its row count, weight sum, Kish effective
sample size, reweighted solves, effective degrees of freedom, Huber scale
and threshold, and the smallest scaled pivot met. A converged cohort also
reports the smallest value of its published base curve and its tabulation
error, both described under Publishing and serving.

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

The calibration covers synthetic designs of up to sixty coefficients. It has
not been checked on real data.

## Publishing and serving

`FittedModel::publish` gives a `PublishedCurve`: every declared cohort in
declared order with its summary, and for each cohort that converged its
tabulated base curve and its categorical effects. It embeds the spec, so it
is stored and served on its own, without the training data. Its JSON carries
the marker `"finstack_quant.curve_fit_published_curve/1"`, and equal fits
published under equal dates give equal bytes.

- **Nodes.** The base curve is stored as its values at every knot plus the
  two ends of the cohort's supported range. A range end closer to a knot than
  `1e-6` of the node span is not added; the exact end stays in `x_min` or
  `x_max`.
- **Serving.** `value` clamps `x` to `[x_min, x_max]`, evaluates the natural
  cubic interpolant through the nodes with the same basis code the fit uses,
  adds the effect of each level the query names, and returns the result in
  the response's unit. That interpolant is the fitted curve, not an
  approximation of it, so `value` equals `predict` for a row of a converged
  cohort.
- **Levels.** A term the query omits contributes zero: the effects of a term
  sum to zero under the cohort's level shares, so that is the value at the
  cohort's weighted-average mix. An empty map asks for the base curve. A
  level the cohort did not see follows the term's `unseen` policy.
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
  "control": { "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10 }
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
| A row whose cohort has no converged fit, or a level its cohort did not see under `unseen: "error"` | `FittedModel::predict` returns `Error::Validation` naming the row |
| A query for a cohort the curve does not list, a term that is not a categorical term of the spec, or a level its cohort did not see under `unseen: "error"` | `PublishedCurve::value` returns `InputError::NotFound` naming it |
| A query with a non-finite `x`, or for a cohort listed without a curve | `PublishedCurve::value` returns `Error::Validation`, with the cohort's outcome in the message |
| A cohort with no rows, one the data cannot identify, or one that runs out of iterations | Not an error: an `Outcome` in the diagnostics, and a published cohort with no curve |

## Schemas

`cargo run -p finstack-quant-curve_fit --bin gen_curve_fit_schemas` writes the
checked-in JSON Schemas under `schemas/`; `mise run gen-write` runs it with
every other generator.

## Methodology

The choices behind this crate are recorded under
[`docs/decisions/financial/curve-fit`](../../docs/decisions/financial/curve-fit/README.md):
the spline basis, penalty and range rule; the categorical coding; the weight
schemes; the Huber loop with its measured burn-in behavior; the checked
solve with the calibration of `min_pivot`; and the tabulation and serving of
a published curve with the measured cost of the merge tolerance. Every record
there is a draft built on a proposal that has not been confirmed.

Reference fits from R are described in
[`tests/data/reference`](tests/data/reference/README.md), and timings and
iteration counts in [`benches`](benches/README.md).
