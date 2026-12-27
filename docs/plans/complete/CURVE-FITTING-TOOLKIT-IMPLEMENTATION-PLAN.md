# Curve-fitting toolkit implementation plan

**Status:** Complete — implementation slices 1–9 landed. The layer gates are
recorded in `11d261a032` and `5bcf6b394a`; `b068a04f50` added support-based
knots and `0c47e657ef` recorded owner acceptance of the delivered design.
The [crate README](../../../finstack-quant/curve_fit/README.md#example) has
the runnable example; the [methodology records](../../decisions/financial/curve-fit/README.md)
describe the remaining production decisions.

**2026-12-10 · Original plan for [the spec](../partial/CURVE-FITTING-TOOLKIT-SPEC.md)**

**Re-checked 2026-12-12 against `master` at `f2bea7482b`.** Every path, link,
`mise` task and precedent cited here was read again, and the steps that had
gone stale in two days were corrected.

The original sequence below details slices 1 to 5, gates slice 6 on a
support-knot rule, and outlines slices 7 to 9 (layer 2). It does not cover
layer 3.

| Phase | Slices | Exit evidence |
| --- | --- | --- |
| Layer 1: one fit per cohort, table to served curve | 1 to 5 | A multi-cohort fit runs from `fit` to `PublishedCurve::value` in Rust, Python and WASM against confirmed N-items; `mise run all` passes |
| Support-based knots | 6 | The spec's example becomes the source's configuration |
| Layer 2: joint fits and order constraints | 7 to 9 | A joint fit with a ladder serves curves whose order holds at every grid point |

## Baseline

- **Start from a clean branch off `master`.** Record the starting SHA in the
  first commit message, and re-read every path this plan cites at the start
  of each slice. The tree moves quickly: two days after this plan was
  written, a cargo feature it named was gone, the loader it copied had been
  deleted, and the schema index it treated as optional had become a required
  site.
- **Unused public API gets deleted.** The dead-code passes of December 2026
  removed Rust API that no binding reaches. Every public Rust item this plan
  adds is reached from Python and WASM in the slice that adds it.
- **Template.** `finstack-quant/features` is the nearest crate in shape (a
  bindings-facing leaf on `core` plus `nalgebra`). Every registration step
  below copies what that crate does today.

## Dependency order

"Needs" copies the spec's "Blocks" columns (sections 11 and 12). A slice may
start on a proposal, but it is not finished until the item is confirmed,
because the proposal fixes published numbers.

| Slice | Work | Depends on | Needs |
| --- | --- | --- | --- |
| 1 | Crate skeleton, `ModelSpec` contract, registration in three hosts | A clean branch | D2 spelling, D3, D7 |
| 2 | Spline and categorical terms (Rust only) | 1 | N5, N8 |
| 3 | Weights, solve, identifiability, Huber loop, `fit`, `predict`, diagnostics | 2 | D5, D6, D8, N2, N3, N4 |
| 4 | `publish`, `PublishedCurve`, serving | 3 | D7, N6 tolerance, N9 |
| 5 | Cross-host golden, notebook, READMEs, layer gate | 4 | Every layer-1 item confirmed |
| 6 | `Knots::Support` | 3 | N1 |
| 7 | `joint` mode, `scope`, coefficient index | 5 | N12 |
| 8 | Quadratic program | 7 | D4, decided by this slice's prototype |
| 9 | Comparisons, ordered ladder, grids, diagnostics | 8 | D9, N10, N13, N14 |

Slice 6 is independent of slices 4 and 5 and can land whenever N1 arrives.
Slices 2 and 3 land in one commit (departure 7). Slice 1 proceeds on the
recorded spelling `finstack-quant/curve_fit` and `finstack-quant-curve_fit`;
renaming later touches every site in slice 1.

## Validation for every slice

1. While iterating, run `mise run rust-lint-crate -- finstack-quant-curve_fit`
   and `mise run rust-test-filter -- finstack-quant-curve_fit <filter>`. Finish
   the Rust side with `mise run rust-test-crate -- finstack-quant-curve_fit`.
2. Write the failing tests first. Each slice lists them under **Red**.
3. Run `mise run gen-write` whenever a wire type, schema, binding or facade
   changed, and commit what it rewrites in the same slice. It rewrites the
   schemas, both sets of wire types, `index.d.ts`, the facade surface
   snapshot and the schema parity golden. It does not rewrite
   `finstack-quant-py/wire_host_types.toml`: when a slice adds a Python wire
   class, build the extension, run
   `uv run --no-sync python scripts/prove_python_wire_host_types.py --write`,
   then `mise run gen-write` again, the order `tests/test_wire_host_types.py`
   prescribes.
4. For a slice that changes bindings: `mise run python-build`, then
   `mise run python-test-file -- <file>` for the files the slice adds, then
   `mise run python-lint`; `mise run wasm-test`, then `mise run wasm-doc`. Use
   `mise run wasm-test-built` to rerun Node tests without rebuilding.
5. Every test finishes inside the 60-second runner limit. Doctests run in the
   nightly tier only (`mise run all --full`), not in a slice gate.
6. Every public Rust item carries the `# Arguments` documentation the
   contract in `AGENTS.md` requires; every stub and WASM export carries
   parameters, returns, errors (spec section 5.10) and a runnable example.
7. Run `mise run slice-gate` before committing a slice. One commit per slice,
   except that slices 2 and 3 share one. Run `mise run all` once at the end of
   each layer.
8. Write the methodology record for each choice in the slice that implements
   it, and update the coverage ledger in the same commit.

## Public surface

Rust names are canonical; Python matches them and WASM is their camelCase
form. The ledger column says how `finstack-quant-py/parity_contract.toml`
pairs each Python name with its WASM twin, following the `features` entries
there.

| Rust | Python `finstack_quant.curve_fit` | WASM `curve_fit` | Ledger | Slice |
| --- | --- | --- | --- | --- |
| `ModelSpec` and its nested types | `ModelSpec` class | Generated `ModelSpec` type | `types` map | 1 |
| `ModelSpec::from_slice_strict` | `ModelSpec.from_json` | `modelSpecNew`, given a JSON string | Data exit, paired by rule | 1 |
| `ModelSpec::validate` | The `ModelSpec(...)` constructor | `modelSpecNew`, given an object | `constructors` map | 1 |
| `fit` | `fit(spec, data)` | `fit(spec, data)` | Function | 3 |
| `FittedModel` | `FittedModel` class | `FittedModel` class | Class | 3 |
| `FittedModel::predict` | `predict(data)` | `predict(data)` | Method | 3 |
| `FittedModel::get_diagnostics` | `get_diagnostics()` | `getDiagnostics()` | Method | 3 |
| `Diagnostics` | `Diagnostics` class | Generated `Diagnostics` type | `types` map | 3 |
| `FittedModel::publish` | `publish(as_of)` | `publish(asOf)` | Method | 4 |
| `PublishedCurve` | `PublishedCurve` class | `PublishedCurve` class | Class | 4 |
| `PublishedCurve::from_slice_strict` | `PublishedCurve.from_json` | `PublishedCurve.fromJson` | Method | 4 |
| `PublishedCurve::value` | `value(query)` | `value(query)` | Method | 4 |
| `PublishedCurve::get_curve_rows` | `get_curve_rows()` | `getCurveRows()` | Method | 4 |
| `PublishedCurve::get_effect_rows` | `get_effect_rows()` | `getEffectRows()` | Method | 4 |
| `CurveQuery` | `CurveQuery` class | Generated `CurveQuery` type | `types` map | 4 |

- **`FittedModel` is a class in both hosts.** It is stateful and not
  serializable. `covenants.CovenantEngine`
  (`finstack-quant-wasm/src/api/covenants/engine.rs`) is the WASM precedent.
- **`PublishedCurve` is a class in WASM too**, not a plain value with free
  functions as `features` results are. A curve is loaded once and queried many
  times, so it is parsed and validated once. `CreditFactorModel` is the
  precedent for a WASM class that is also a schema type: `json_round_trip!`
  in `finstack-quant-wasm/src/api/macros.rs` supplies its `fromJson` and
  `toJson`, and `src/prelude.d.ts` does not import the generated type under
  the class's name. That model loads through its Rust `from_json`.
  `PublishedCurve.fromJson` must run the strict loader and map with
  `contract_to_js_err`, as `MarketContext.fromJson` does in
  `src/api/core/market_context.rs`; write it by hand if no arm of the macro
  takes that loader.
- **`ModelSpec`, `Diagnostics` and `CurveQuery` are plain values in WASM**,
  typed by the generated TypeScript and recorded in the ledger's `types` map.
  Their Python `to_json`, `from_json`, `to_dict` and `from_dict` are data
  exits the ledger pairs by rule.
- **`modelSpecNew` is the spec's checked factory.** The Python constructor
  validates in Rust, so the generated type alone is not its WASM twin: the
  ledger keeps `literal` for a member that only rebuilds a plain value.
  `modelSpecNew` runs the strict loader on a JSON string and
  `ModelSpec::validate` on an object, returns the spec, and is recorded under
  `constructors`, as `core.toleranceConfigNew` is. `CurveQuery`'s constructor
  is passive and needs no function; the test that demands an entry for every
  constructible data class covers `finstack_quant.models` only.
- **Table input.** Python takes a pandas or polars DataFrame, as spec
  section 7 says. WASM takes the generated `TableEnvelope`. Table outputs are
  `ArrowTable` in Python and `TableEnvelope` in WASM.

## Departures from the spec

Found while tracing the registration sites. The spec was patched for the two
renames, and on 2026-12-12 for its statements about the repo that had gone
stale; the rest is recorded here.

1. **Bindings grow with each slice.** The spec's slice 5 held all binding
   work. The house rule is that a public change ships through Rust, Python and
   WASM in its own slice, and both type generators already discover a crate
   from its `schemas/index.json`, so generated Python and TypeScript wire
   types appear as soon as slice 1 registers a schema. Slices 1, 3 and 4 each
   ship their own surface. Slice 5 becomes cross-host qualification and
   documentation. Slice numbers and their "Needs" are unchanged.
2. **`Constraint` becomes `Comparison`.** `Constraint` is already a schema
   definition in `portfolio` and a key in
   `finstack-quant-py/wire_host_types.toml`.
   `scripts/prove_python_wire_host_types.py` validates a host instance against
   the definition in every crate that defines the name, so a second
   `Constraint` would drop portfolio's entry. The enclosing enum stays
   `ConstraintSpec`.
3. **`Response` becomes `ResponseSpec`.** Generated types are re-exported at
   the package root under their Rust names, and `Response` is a TypeScript
   global that wasm-bindgen's own `InitInput` declaration uses. A wire type of
   that name shadows the global in every file that imports it by name,
   starting with `finstack-quant-wasm/src/prelude.d.ts`.
4. **Wire type names are global.** The two cases above are the only
   collisions among the planned names, checked on 2026-12-12 against all
   1,683 schema definition names and against TypeScript's `lib.dom.d.ts` and
   `lib.es5.d.ts`. Slice 1 repeats the check before freezing names.
   `ModelSpec`, `Term`, `Loss`, `Search` and `Weights` are unique but generic
   at the package root; the owner may prefer a prefix, and after slice 1 a
   rename costs three hosts.
5. **Registration sites the spec's section 9 does not list:**
   `finstack-quant-py/wire_host_types.toml`;
   `finstack-quant-wasm/src/prelude.d.ts`; the `[pyi_top_level]` names in the
   parity contract with `finstack_quant/finstack_quant.pyi`; the
   `[crates.curve_fit.modules]` entry for the Rust `schema` module; the
   namespace tables in four binding READMEs; and a shared cross-host golden
   with its two tests.
6. **Paths.** The generator source is `src/bin/gen_schemas.rs` with the binary
   named `gen_curve_fit_schemas` in `Cargo.toml`, and schemas are written to
   `schemas/curve_fit/1/`, as `features` does.
7. **Slices 2 and 3 share a commit.** Terms and the solver are crate-private,
   as every module of `features` but `schema` is. Private code with no caller
   fails `dead_code` under `-D warnings`, which may not be suppressed outside
   tests, so slice 2 is lint-clean only once slice 3 calls it. For the same
   reason the tests of private pieces are unit tests beside the code:
   the integration binary under `tests/` sees only the public API.
8. **The strict loaders have no live precedent to copy.** The spec first
   cited `CreditFactorModel::from_slice_strict`. A dead-code pass deleted it
   (`abddad85b2`), and that model now loads through `from_json`. The strict
   loaders left are the instrument and calibration envelopes, which return a
   report, and `FinancialModelSpec`, which returns the value alone. None
   calls `ContractDescriptor::decode` or `semantic_error`: both are public in
   `core`, but `decode` is called by one test and `semantic_error` by
   nothing. Slice 1 builds on those two functions and gives them a caller.
   D7 now also settles the return shape: these loaders define no warning, so
   a report would always be empty, the kind of inert API that pass removed.

## Slice 1 — Skeleton, spec contract, registration

The smallest product that works end to end: one spec loads and validates
identically in three hosts.

**Owners (new)** — `finstack-quant/curve_fit/{Cargo.toml,README.md}`,
`src/{lib.rs,spec.rs,schema.rs,bin/gen_schemas.rs}`, `tests/{main.rs,spec.rs}`;
`finstack-quant-py/src/bindings/curve_fit/{mod.rs,spec.rs}`,
`finstack_quant/curve_fit/{__init__.pyi,_spec.pyi}`,
`tests/test_curve_fit_spec.py`;
`finstack-quant-wasm/src/api/curve_fit/{mod.rs,spec.rs}`,
`exports/curve_fit.js`, `tests/wasm_curve_fit.rs`,
`tests/facade/curve_fit.test.mjs`.

**Owners (edited)** — root `Cargo.toml`; `finstack-quant/Cargo.toml`,
`finstack-quant/src/{lib.rs,schema.rs}`; `scripts/check_schema_generation.py`;
`finstack-quant-py/{Cargo.toml,README.md,parity_contract.toml,wire_host_types.toml}`,
`src/bindings/{mod.rs,README.md}`,
`finstack_quant/{__init__.py,finstack_quant.pyi}`,
`tests/parity/test_rust_names.py`;
`finstack-quant-wasm/{Cargo.toml,README.md,index.js}`,
`src/api/{mod.rs,README.md}`, `src/prelude.d.ts`; `ARCHITECTURE.md`,
`README.md`, `docs/CONTRACTS.md`, `.agents/rules/selective-test-running.mdc`.

**Red**

- The spec's section 5.3 example loads through `from_slice_strict`; loading
  then serializing twice gives equal bytes.
- A wrong marker, a missing marker, an unknown field and oversize input each
  give the matching `ContractError`.
- One case per item of the first row of spec section 5.10, each asserting
  `ErrorKind::Validation`.
- Python: `ModelSpec.from_json` and the constructor on a wire dict give
  equal specs; invalid input raises `ValueError`; a bad marker raises the
  contract exception.
- WASM: `modelSpecNew` accepts the example as an object and as a JSON
  string, returns the same spec for both, and throws a `validation` error
  for the same invalid cases.

**Steps**

1. Run the name check: every new wire type name is absent from the `$defs`
   and titles of every `schemas/**/*.schema.json` in the workspace and is not
   a TypeScript global. Freeze the names.
2. Create the crate from the `features` manifest: `autotests = false` with
   one `[[test]]` named `curve_fit` at `tests/main.rs`, `autobenches = false`,
   workspace lints, `schemars` as a plain workspace dependency, and a
   `[[bin]]` `gen_curve_fit_schemas` with `test = false`. No crate has a
   `json-schema` feature any more: derive `schemars::JsonSchema` directly.
3. Write the layer-1 wire types in `src/spec.rs` only: no `joint` mode, no
   `constraints`, no `Knots::Support`. Closed serde enums with
   `deny_unknown_fields`, snake_case tags and `BTreeMap` for every map.
4. Add the typed marker and loader. The marker is a one-variant enum, as
   `CalibrationSchema` is in
   `finstack-quant/calibration/src/api/schema/envelope.rs`. The loader holds
   a `ContractDescriptor`: `decode` applies `LoadLimits`, checks the marker
   and deserializes; `ModelSpec::validate` follows; a failure maps through
   `semantic_error`. Both functions are in
   `finstack-quant/core/src/contract/descriptor.rs`. Neither has a production
   caller today (departure 8), so a later dead-code pass may remove them. If
   they are gone at slice start, parse under `LoadLimits` and check the
   marker as the calibration loader does, or with the descriptor's
   `parse_schema` as `finstack-quant/models/src/monte_carlo/registry.rs`
   does.
5. Register the root in `src/schema.rs` as an `Input` artifact, and add
   `Generator(Path("finstack-quant/curve_fit"), "gen_curve_fit_schemas")` to
   `GENERATORS`.
6. Register the crate: `members` and `default-members` in the root manifest;
   the dependency in the umbrella manifest, which has no feature lists; the
   module table and `pub use ... as curve_fit` in the umbrella `lib.rs`. Add
   the `curve_fit` domain to `domain_registries()` in the umbrella
   `schema.rs`, which lists every schema-publishing crate: raise the array
   length to fifteen and extend the two literal domain lists in that file's
   tests. One of them, `index_covers_all_fourteen_domains`, runs only in the
   slow tier and takes a new name with its list. Correct the count in the
   comment of the parity contract's `[pyi_top_level]` table, which still
   says eleven. The Python schema tests read the domain list from the index
   and the regenerated golden, so they need no edit.
7. Python: the dependency; `pub mod`, the `register` call and the name list
   in `src/bindings/mod.rs`; a `ModelSpec` class with `pub(crate) inner` and
   `from_inner()`. `from_json` calls `from_slice_strict` and maps with
   `contract_to_py`, as `src/bindings/calibration/result.rs` does; the
   constructor ends in `ModelSpec::validate`. Add the stubs, both lists in
   `__init__.py`, the top-level stub name, the `curve_fit` row of
   `CRATES_BY_DOMAIN` in `tests/parity/test_rust_names.py`, and the ledger
   entries: `[crates.curve_fit]`, its `modules` entry recording the Rust
   `schema` module as not bound, `[pyi_top_level]`, and
   `[parity.modules."finstack_quant.curve_fit"]` with its `types` and
   `constructors` maps.
8. WASM: the dependency; `pub mod` in `src/api/mod.rs`; `modelSpecNew`,
   which runs the strict loader on a JSON string and `validate` on an object
   and returns the spec, mapping errors with `contract_to_js_err` and
   `to_js_err`; the namespace object with its JSDoc and example in
   `exports/curve_fit.js`; the export in `index.js`; the type import and
   re-export in `src/prelude.d.ts`.
9. Regenerate in the order validation step 3 gives: `mise run gen-write`,
   build the extension, re-derive the host types, `mise run gen-write`.
10. Documentation: the crate map and dependency line in `ARCHITECTURE.md`; the
    workspace tree and crate list in `README.md`; the namespace tables in
    `finstack-quant-py/README.md`, `finstack-quant-py/src/bindings/README.md`,
    `finstack-quant-wasm/README.md` and `finstack-quant-wasm/src/api/README.md`;
    the path-to-package row in
    the selective-test rule; the spec's row in `docs/CONTRACTS.md`; a new area
    directory `docs/decisions/financial/curve-fit/` holding a `README.md` and
    a `coverage.json` with no records yet, as the `features` area is laid
    out, added to `docs/decisions/financial/README.md` and to
    `AUDIT_BOUNDARY.md`.

**Exit** — `mise run slice-gate` passes. `git status` shows no generated file
left unstaged. No checker needs a per-crate entry beyond `GENERATORS`: a
search of `scripts/`, `mise.toml` and the workflow files for another crate's
name on 2026-12-12 found no other list.

## Slice 2 — Terms

Rust only, and committed with slice 3 (departure 7): terms are crate-private
and add no public name. Work this slice to green tests with
`mise run rust-test-filter`, then continue into slice 3. `rust-lint-crate`
reports the terms as dead code until slice 3 calls them.

**Owners (new)** — `src/terms/{mod.rs,spline.rs,categorical.rs}`, each with
its unit tests; methodology records for the spline basis with its curvature
penalty and for categorical coding; the `INVARIANTS.md` clause for the clamp
with its `INVARIANT_MAP.md` row; the Green and Silverman entry in
`docs/REFERENCES.md`.

**Red** — the spec's section 8 rows "Spline basis", "Curvature penalty" and
"Categorical", as unit tests beside the code. The invariance of fitted
effects to the dependent level is checked here with a least-squares solve
built in the test, so it does not wait for slice 3.

**Steps**

1. Natural cubic knot-value basis: validate fixed knots; build the banded
   `Q` and `R` of Green and Silverman once in `prepare`; evaluate a row from
   the knot values and their second derivatives `R^-1 Q' theta`; extend
   linearly beyond the boundary knots.
2. Record the supported range in `prepare` and clamp `x` to it in `design`
   (N5). The clamp is the only extrapolation rule in the crate.
3. Curvature penalty `K = Q R^-1 Q'`, symmetric by construction.
4. Categorical coding: sorted levels, weighted shares, the dependent level by
   largest share with the lexicographic tie-break, the matrix `Z`, the ridge
   `Z'Z`, `expand` to every level, and the `unseen` policy (N8).
5. Keep each `mod.rs` to declarations and re-exports; read the rule in
   `scripts/check_mod_rs_purity.py` before adding one.

**Exit** — the three test rows pass. Lint and the gate belong to slice 3.

## Slice 3 — Fit, predict, diagnostics

**Owners (new)** — `src/{data.rs,weights.rs,fit.rs}`,
`src/solve/{mod.rs,system.rs,scale.rs,irls.rs}` with unit tests for the
weighted median, the scale and the pivot gate;
`tests/{fit.rs,identifiability.rs,robust.rs,errors.rs,reference.rs}`, which
reach the crate only through `fit` and `predict`;
`tests/data/`, `benches/{curve_fit_fit.rs,README.md}`; Python
`src/bindings/curve_fit/fit.rs`, `finstack_quant/curve_fit/_fit.pyi`,
`tests/test_curve_fit_fit.py`; WASM `src/api/curve_fit/fit.rs`; methodology
records for weights, the Huber scale and threshold, and identifiability; the
Wood, Huber and Kish entries in `docs/REFERENCES.md`.

**Owners (edited)** — `finstack-quant/curve_fit/Cargo.toml`;
`finstack-quant-py/src/bindings/dataframe_utils.rs`,
`finstack-quant-py/tests/test_dataframe_polars_arrow_inputs.py`; the schema
registry, ledger, host-type table, exports, stubs and prelude from slice 1.

**Red** — section 8 rows "Solve", "Identifiability", "Weights", "Robust loss"
and the result-order half of "Determinism"; section 5.10 rows for columns,
values and `predict`; the fit fixtures of "Reference evidence".

**Steps**

1. `src/data.rs`: resolve the columns the spec names, accept the nullable
   variants, reject nulls, and validate the whole table before any fit
   (spec section 5.2).
2. `src/weights.rs`: raw and effective-sample-size schemes, per cohort (N2).
3. `src/solve/system.rs`: assemble the penalized matrix, scale it once by its
   diagonal at unit robustness weights, factor it with core's
   `cholesky_decomposition`, which takes and returns flat row-major storage,
   read the smallest pivot from the returned factor and apply
   `control.min_pivot`. Compute the degrees of freedom with core's
   `cholesky_solve` against that factor, never by forming an inverse.
4. `src/solve/scale.rs`: the weighted median and the scale exactly as N3
   writes them, private to the crate.
5. `src/solve/irls.rs`: the loop of spec section 5.6 line for line, including
   the freeze after `burn_in` and the stop test only after it (N4).
6. `src/fit.rs`: `fit` runs cohorts serially in declared order, applies the
   `prepare` checks, records one outcome per cohort and never fails the run
   for a thin cohort. `FittedModel::predict` and `get_diagnostics`. The two
   check-grid diagnostics arrive in slice 4 with the nodes.
7. **Calibrate `min_pivot`.** Generate three classes of synthetic cohort:
   well identified, exactly singular, and nearly singular. Record the
   smallest scaled pivot of each class in the identifiability record. The
   threshold must sit at least two decades above every exactly singular case
   and two decades below every well-identified one. If the classes do not
   separate by four decades, stop and add a structural check for the
   offending case; do not tune the threshold around it. A nearly singular
   case may land on either side: the record lists each with its pivot and
   outcome, so the owner sees what the threshold admits.
8. **Benches.** Add `criterion` as a dev-dependency and register
   `curve_fit_fit` as a `[[bench]]` with `harness = false`; with
   `autobenches = false` an unregistered file is inert. The bench sweeps
   coefficient count and row count and reports a 20-cohort fit;
   `benches/README.md` records the numbers. The
   same run records the iteration counts of small synthetic cohorts, and the
   example budget in the crate README must be at least twice the largest
   count seen. Parallel cohort fitting is proposed to the owner only if the
   serial 20-cohort fit exceeds 250 ms, a proposed threshold.
9. **Reference fixtures** from the implementation D8 names, stored under
   `tests/data/` with source, version, inputs and tolerance per
   [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md).
   Expected values come from the source artifact and are never edited to
   match this crate's output.
10. Bindings. No binding builds a `TableEnvelope` from a DataFrame today.
    Add one shared helper to `dataframe_utils.rs`, built on
    `table_column_names`, `table_column_to_pylist` and
    `extract_numeric_table_column`, that builds an envelope from named
    columns; it is not specific to this crate. Add this crate's pandas and
    polars case to `test_dataframe_polars_arrow_inputs.py`. Python `fit`
    releases the GIL around the Rust call. WASM `fit` returns the
    `FittedModel` class. Register `Diagnostics` as an `Output` schema
    artifact and regenerate.

**Exit** — a fit runs and predicts in three hosts, from pandas and polars
input in Python; the calibration table and bench numbers are recorded; the
gate passes.

## Slice 4 — Publish and serve

**Owners (new)** — `src/publish.rs`, `tests/{serving.rs,contracts.rs}`; Python
`src/bindings/curve_fit/publish.rs`, `finstack_quant/curve_fit/_publish.pyi`,
`tests/test_curve_fit_publish.py`; WASM `src/api/curve_fit/publish.rs`; the
methodology record for tabulation and serving; the `INVARIANTS.md` clause for
exact tabulation.

**Owners (edited)** — `src/fit.rs` (the two check-grid diagnostics),
`docs/CONTRACTS.md` (the published curve's row),
`finstack-quant-wasm/tests/facade/contract_types.test.mjs`, and the slice 1
registries.

**Red** — section 8 rows "Serving" and "Contracts", the published-bytes half
of "Determinism", the serving fixtures of "Reference evidence", and the three
`value` rows of section 5.10.

**Steps**

1. Nodes: every knot plus the two range ends, merging an end that lies
   within the N6 tolerance of a knot. Test range ends beyond, at and inside
   the knots, and on each side of the tolerance.
2. `PublishedCurve` and its parts as the spec's section 5.7 sketches them,
   with the typed marker, the embedded spec, the `as_of` date and the strict
   loader. Every declared cohort is present, with a curve only when it
   converged.
3. `value`: find the cohort, clamp, interpolate on the fitting scale with
   the slice 2 basis using the nodes as knots, add the named effects, apply
   the inverse transform. No second interpolation routine is written.
4. Table views `get_curve_rows` and `get_effect_rows`.
5. The check grid, the smallest curve value and the tabulation error in
   `Diagnostics`.
6. Bindings: `publish(as_of)` on `FittedModel`; `PublishedCurve` as a class
   in both hosts with `from_json`, `to_json`, `value` and the two views;
   `CurveQuery` as a Python class, which `value` accepts beside a wire dict.
   Both hosts load a curve through `from_slice_strict`. Register
   `PublishedCurve` as an `Output` artifact and `CurveQuery` as an `Input`
   artifact, then regenerate. Add a `curve_fit` section to the namespace
   test in `contract_types.test.mjs`, so the diagnostics and the published
   curve compile against their generated types.

**Exit** — `value` equals `predict` on a grid running past the supported
range on both sides, in three hosts; the gate passes.

## Slice 5 — Cross-host qualification and documentation

**Owners (new)** — `finstack-quant-py/tests/data/curve_fit_wasm_parity.json`,
`tests/test_curve_fit_wasm_parity.py`,
`finstack-quant-wasm/tests/facade/curve_fit_parity.test.mjs`; one example
notebook under `finstack-quant-py/examples/notebooks/`.

**Steps**

1. One golden holds the Python outputs of a fixed synthetic fit: diagnostics,
   the published curve and a set of queries. The Python test pins Python to
   it and the facade test pins WASM to the same file with an explicit
   tolerance, as `features_wasm_parity.json` is used today. Structure, order
   and error kinds match exactly.
2. The notebook builds a synthetic universe, fits, publishes and queries. No
   real market data and no employer-specific column names.
3. Complete the crate README (purpose, the example spec, outcomes, how to
   choose the budget and `min_pivot`) and the binding READMEs.
4. Close the methodology area: every record has its implementation and
   validation status, and `coverage.json` holds the final source hashes.
5. Confirm every layer-1 N-item is recorded as confirmed or replaced, then
   run `mise run all`.

**Exit** — the layer-1 "done when" of spec section 10.

## Slice 6 — Support-based knots

**Entry** — the N1 rule: what is counted, over what neighborhood, whether
boundary knots must lie inside the data, and the minimum knot count.

Add `Knots::Support` to the wire type, implement the rule in the spline's
`prepare`, give a cohort that keeps fewer than three knots the outcome
`unidentified`, and ship the changed schema through the three hosts. Then
restore the spec's example to the source's configuration and add the
methodology record. Tests: the rule on hand-built cohorts, and that every
selected knot lies inside the supported range, which makes the row tables
alone sufficient for serving.

## Layer 2 outline

Detailed slice plans are written when layer 1 is done and the entry
conditions hold.

### Slice 7 — Joint mode

**Entry** — layer 1 done; N12 decided. Adds `Cohort::Joint`, `scope` on
terms, the `CoefficientIndex`, per-block design storage and one scale per
cohort. **Exit** — the section 8 row "Joint mode".

### Slice 8 — Quadratic program

**Entry** — slice 7. This slice decides D4 by prototype:

1. Write the section 8 "QP" tests against a private solver signature first.
2. Implement both candidates behind it: the in-crate dual active set, and
   `clarabel` as a dependency on the slice branch.
3. Run `mise run wasm-build-dev` and `mise run all-audit` with `clarabel`
   present, and compare native and wasm32 results on the test set.
4. Record build results, test results and the cross-target difference in the
   solver's methodology record. The library is kept if it builds for wasm32,
   passes the audit and meets the parity tolerance; otherwise the in-crate
   solver is kept. The losing candidate is deleted in the same slice.

Adds `control.feasibility_tolerance` and the Goldfarb and Idnani entry in
`docs/REFERENCES.md`. **Exit** — the "QP" row and the solver-failure row of
section 5.10.

### Slice 9 — Comparisons and ladders

**Entry** — slice 8; D9, N10, N13 and N14 decided. Adds `ConstraintSpec`,
`Comparison`, `OrderedLadder`, grids, the guard that tries the unconstrained
fit first, the frozen scale for constrained robust fits and the constraint
diagnostics. **Exit** — the rows "Constraints" and "Constrained robust fit"
and the infeasibility row of section 5.10.

## Coverage of the spec

Every test row of spec section 8 and every row of section 5.10 has one owning
slice; a row that spans two contracts is split and says so.

| Spec section 8 row | Slice |
| --- | --- |
| Spline basis; Curvature penalty; Categorical | 2 |
| Solve; Identifiability; Weights; Robust loss | 3 |
| Serving | 4 |
| Contracts | 1 for `ModelSpec`, 4 for `PublishedCurve` |
| Errors | By row, below |
| Determinism | 3 for result order, 4 for published bytes |
| Reference evidence | 3 for fits, 4 for serving |
| Bindings | 1, 3 and 4 for docs and ledger; 5 for the cross-host golden |
| Joint mode | 7 |
| QP | 8 |
| Constraints; Constrained robust fit | 9 |

| Spec section 5.10 row | Slice |
| --- | --- |
| Spec fails validation | 1 |
| Column absent, mistyped or null; bad value | 3 |
| `predict` failures, including a non-finite `x` | 3 |
| `value`: unknown cohort, term or level; unpublished cohort; non-finite `x` | 4 |
| The quadratic program fails to finish | 8 |
| Constraints infeasible or equalities inconsistent | 9 |
| Per-cohort outcomes | 3 |
| Strict loader | 1 for `ModelSpec`, 4 for `PublishedCurve` |

| Spec section 9 site | Slice |
| --- | --- |
| Workspace and umbrella manifests; the crate directory; the schema generator list; the merged schema index | 1 |
| Python and WASM registration; the parity contract's crate and module entries; `CRATES_BY_DOMAIN` | 1 |
| Generated files | Every slice that changes a wire type, by `mise run gen-write` |
| The selective-test rule; `ARCHITECTURE.md`; the root `README.md` | 1 |
| `docs/CONTRACTS.md` | 1 for `ModelSpec`, 4 for `PublishedCurve` |
| `docs/REFERENCES.md` | 2, 3 and 8, each entry where it is first cited |
| The methodology area and its two index entries | 1 |
| Methodology records and `coverage.json` | 2, 3, 4, 6 and 8, with the code they describe |
| `INVARIANTS.md` clauses | 2 for the clamp, 4 for exact tabulation |
| Checkers | None needs a per-crate entry; confirmed at the slice 1 exit |

## Completion

Layer 1 is complete when slices 1 to 5 have each passed `mise run slice-gate`
and `mise run all` passes on the final tree. Record the gate result, the
starting and final SHAs, the calibration table and the bench numbers in the
final commit message. Layer 2 repeats the same closing gate after slice 9.
