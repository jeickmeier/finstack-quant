# finstack-quant-curve_fit

Penalized additive curve fits for Finstack Quant. A model is a declarative
`ModelSpec`: a smooth base curve per cohort plus characteristic effects, a
weight scheme, a loss and its penalties. Alternative methodologies are
configurations of one fit path, not separate implementations.

## Position in the stack

A bindings-facing leaf. Depends on `finstack-quant-core` (errors, the
persisted-contract loader, the schema registry) plus `serde` / `serde_json` /
`schemars`; no other domain crate depends on it. Its consumers are the
umbrella crate, which re-exports it as `finstack_quant::curve_fit`, and the
two binding crates `finstack-quant-py` and `finstack-quant-wasm`.

There is no financial-domain type here: no `Money`, no currency, no day
count. The spec names the columns it reads and carries the response's unit
label to the outputs unchanged; the toolkit never converts units. Errors are
`finstack_quant_core::Error`, and the strict loader returns
`finstack_quant_core::contract::ContractError`.

## Public API

| Item | Role |
|------|------|
| `ModelSpec` | The model, as data: cohorts, response, weights, terms, loss, hyperparameters, solve controls |
| `ModelSpec::from_slice_strict` | Load a persisted spec under resource limits, rejecting unknown fields and a wrong marker, then validate it |
| `ModelSpec::validate` | Check every rule of a spec built in memory that does not depend on the data |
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
      "penalties": [{ "kind": "curvature", "weight": "lambda_s" }] },
    { "kind": "categorical", "name": "currency", "column": "currency", "unseen": "error",
      "penalties": [{ "kind": "ridge", "weight": "lambda_a" }] }
  ],
  "loss": { "kind": "huber", "multiple": 1.345, "floor": 2.0, "burn_in": 5 },
  "search": { "kind": "fixed", "values": {
    "lambda_a": { "scalar": 5.0 },
    "lambda_s": { "per_cohort": { "A": 5.0, "AA": 10.0, "AAA": 10.0, "B": 2.0, "BB": 2.0, "BBB": 5.0 } }
  } },
  "control": { "tolerance": 1e-8, "max_iterations": 100, "min_pivot": 1e-10 }
}
```

The column names and numbers above are illustrative, not a calibrated model.

| Field | Meaning |
|-------|---------|
| `schema` | Contract marker; exactly `"finstack_quant.curve_fit_spec/1"` |
| `cohort` | `independent`: one fit per declared level of a string column, in the declared order. `pooled`: one fit over every row, named by `label` |
| `response` | The numeric response column, its transform to the fitting scale (`identity`), and a unit label carried to the outputs |
| `weights` | `raw`: the weight column as given. `effective_sample_size`: rescaled per cohort to sum to the Kish effective sample size |
| `terms` | Exactly one `spline` (natural cubic, knot-value coefficients, carries the level) and any number of `categorical` effects |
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
- Huber `multiple` and `floor` are finite and positive; `burn_in` is below
  `max_iterations`.
- `tolerance` and `min_pivot` lie strictly between 0 and 1; `max_iterations`
  is at least 1.

No field has a default, and an unknown field is rejected at every level. Maps
are ordered by key, so equal specs serialize to equal bytes.

## Example

```rust
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_curve_fit::{ModelSpec, Term};

let json = r#"{
  "schema": "finstack_quant.curve_fit_spec/1",
  "cohort": { "mode": "pooled", "label": "ALL" },
  "response": { "column": "spread", "transform": "identity", "unit": "bp" },
  "weights": { "kind": "raw", "column": "weight" },
  "terms": [{
    "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
    "knots": { "kind": "fixed", "values": [1.0, 5.0, 10.0] },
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
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Errors

| Failure | Result |
|---------|--------|
| A spec built in memory breaks a rule | `ModelSpec::validate` returns `Error::Validation` naming the rule |
| Malformed JSON, a wrong or missing marker, an unknown field, or a broken rule in a persisted spec | `ModelSpec::from_slice_strict` returns `ContractError::Report` with one finding |
| Input longer or more deeply nested than the limits allow | `ContractError::LimitExceeded` |

## Schemas

`cargo run -p finstack-quant-curve_fit --bin gen_curve_fit_schemas` writes the
checked-in JSON Schemas under `schemas/`; `mise run gen-write` runs it with
every other generator.

## Methodology

The choices behind this crate are recorded under
[`docs/decisions/financial/curve-fit`](../../docs/decisions/financial/curve-fit/README.md).
