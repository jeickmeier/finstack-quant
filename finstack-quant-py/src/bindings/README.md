# Python binding tree

The PyO3 layer, ~87k lines across 15 domain directories plus a handful of shared
helpers. Every file here converts arguments, calls a workspace crate, and converts
the result back. Nothing computes: no pricing, no aggregation, no currency
arithmetic, no defaulting of financial parameters. When a Python caller gets a
wrong number the bug is in `../../../finstack-quant/`, not here.

The module tree mirrors the Rust umbrella crate one-for-one, and Python names match
Rust names exactly. That is the whole naming rule — no host-specific aliases, no
convenience re-exports, no legacy compatibility paths. See
[`../../../.agents/rules/python/code-standards.md`](../../../.agents/rules/python/code-standards.md).

Crate-level context (namespaces, result-return contract, conventions that bite
Python callers) is in [`../../README.md`](../../README.md). Per-item detail comes
from `help()` at the REPL and from the `.pyi` stubs; there is no published rustdoc
for this crate.

## Layout

`../lib.rs` is a thin `#[pymodule]` that delegates to `mod.rs::register_root`.
`../errors.rs` owns every Rust→Python error conversion. Everything else lives here.

| Path | Visibility | Role |
|------|-----------|------|
| `mod.rs` | private (`mod bindings;` in `../lib.rs`) | Declares every submodule; `register_root` sets `__package__`, `__version__` (from `CARGO_PKG_VERSION`), calls the 15 domain `register` functions plus `schema::register` in a fixed order, and sets the root `__all__` |
| `analytics/` | `pub` | `Performance`, the scalar `sharpe` / `sortino` / `volatility` / `max_drawdown`, and `constrained_least_squares` — `performance.rs`, `regression.rs`, `types.rs` |
| `attribution/` | `pub` | `entry.rs` (spec pipeline), `pnl_attribution.rs`, `return_contribution.rs`, `schema.rs` |
| `cashflows/` | `pub` | `builder/` (`orchestrator.rs`, `schedule.rs`, `specs.rs`), `accrual.rs`, `aggregation.rs`, `primitives.rs`, `schema.rs` |
| `core/` | `pub` | Most files (45), though `valuations/` is larger by line count: `dates/`, `market_data/` (with `curves/`), `math/`, `credit/`, plus `config.rs`, `currency.rs`, `money.rs`, `types.rs`, `rating_scales.rs`, `table.rs`, `schema.rs` |
| `calibration/` | `pub` | Calibration envelopes, diagnostics, schema registry, and explicit model-calibration helpers |
| `covenants/` | `pub` | `report.rs` (`PyCovenantReport`) plus JSON spec/report validators in `mod.rs` |
| `curve_fit/` | `pub` | `spec.rs` (`PyModelSpec`: the checked constructor and the strict JSON loader), `fit.rs` (`fit` over the DataFrame columns the spec names, `PyFittedModel`, `PyDiagnostics`) |
| `features/` | `pub` | Single file; all transforms are free functions on `mod.rs` |
| `margin/` | `pub` | `calculators.rs`, `im.rs`, `regulatory.rs`, `xva.rs`, `metrics.rs`, `types.rs`, `sensitivity_frame.rs`, `schema.rs` |
| `models/` | `pub` | Analytical, Fourier, SABR, credit, correlation, and factor bindings plus `monte_carlo/` (`engine.rs`, `pricers.rs`, `greeks.rs`, `analytical.rs`, `results.rs`, `time_grid.rs`) |
| `portfolio/` | `pub` | One file per Rust module (`container.rs` holds `portfolio` + `builder`): `factor_model/` and `optimization/` subtrees, `allocation.rs`, `attribution.rs`, `brinson.rs`, `cashflows.rs`, `excess_return.rs`, `factor_brinson.rs`, `fi_attribution.rs`, `grid_attribution.rs`, `margin.rs`, `materialization.rs`, `metrics.rs`, `performance.rs`, `primitive.rs`, `replay.rs`, `results.rs`, `scenarios.rs`, `schema.rs`, `sensitivity.rs`, `valuation.rs` |
| `scenarios/` | `pub` | `engine.rs`, `horizon.rs`, `operation_spec/` (typed authoring path), `schema.rs` |
| `statements/` | `pub` | `builder.rs`, `evaluator.rs`, `types.rs`, `capital_structure.rs`, `checks.rs`, `adjustments.rs`, `monte_carlo.rs`, `dsl.rs`, `schema.rs` |
| `statements_analytics/` | `pub` | `analysis.rs`, `typed.rs`, `covenants.rs`, `corkscrew.rs`, `ecl.rs`, `scorecards.rs`, `comps.rs`, and the `templates_*.rs` family |
| `valuations/` | `pub` | Instrument wrappers and pricing in `instruments/`, with shared conversion helpers in `convert.rs`, field metadata in `metadata.rs`, market catalogs and conventions in `market.rs`, and schema access in `schema.rs` |
| `schema.rs` | `pub` | The workspace-wide `finstack_quant.schema` registry labels each index row with its domain, including `models` |
| `schema_registry.rs` | `pub(crate)` | `schema_registry_functions!` macro that generates the identical `index` / `get` / `validate` trio for each `finstack_quant.<domain>.schema` |
| `module_utils.rs` | `pub(crate)` | Submodule registration (`ROOT_PACKAGE`, `register_submodule` and its two halves `new_submodule`, `attach_submodule`) |
| `extract.rs` | `pub(crate)` | Shared input extraction: `extract_instrument` (a typed instrument or a decoded envelope mapping), `extract_records` (list / dict / DataFrame records), `parse_label` / `label` / `tag`, exact-Decimal / rate / basis-point / scale / dated-flow coercers. A `str` argument is a value, never JSON text; a class with a typed wrapper is declared as `PyRef<'_, PyX>` / `&PyX` and needs no helper |
| `date_utils.rs` | `pub(crate)` | `py_to_date`, `opt_py_to_date`, `date_to_py`, `opt_date_to_py`, `extract_date_iso`, `dates_from_py`, `dates_to_pylist`, `dated_values_from_py`, `dated_values_to_py` — accept ISO strings or date-like Python objects and convert Rust dates cleanly |
| `dataframe_utils.rs` | `pub(crate)` | Polymorphic DataFrame/Series/Arrow PyCapsule extraction (`is_dataframe_like`, `extract_dataframe_panel`, Polars/pandas/Arrow helpers without eager optional imports) |
| `json_bridge.rs` | `pub(crate)` | GIL-releasing JSON helpers (`deserialize_json_with_context`, `serialize_json_with_context`), `serde_to_py`, `opt_serde_to_py`, `py_to_json_value`, `py_to_serde`, `extract_typed_or_serde`, `fields_from_py`, and `opt_py_to_serde` |
| `macros.rs` | `pub(crate)` | Declarative macros for wire methods (`wire_methods!`), tabular exits (`tabular_methods!`), serde reprs (`serde_repr!`), getter blocks (`py_getters!`), and label enums (`label_enum!`) |
| `matrix_input.rs` | `pub(crate)` | Shared matrix/vector input extraction for linear-algebra and correlation bindings |
| `table_builders.rs` | `pub(crate)` | Shared Arrow `RecordBatch` to pandas, dict, records, and HTML conversions (all domain schemas come from Rust `TableEnvelope`) |
| `pickle_support.rs` | `pub(crate)` | `reduce_via_json`: the shared `__reduce__` over `to_json`/`from_json`, with a guard that refuses payloads whose JSON does not round-trip |
| `pydoc.rs` | `pub(crate)` | `pydoc!(module, qualname)`: the stub docstring `build.rs` extracted, as `&str`, for `#[doc = ...]` and module `__doc__`; a missing key is a compile error |
| `repr_support.rs` | `pub(crate)` | `repr_from_serde`: renders `Name(field=value, …)` from a value's serde form, eliding past six fields |

The `pub` on the domain directories is documentation, not a boundary: the crate is
`crate-type = ["cdylib"]`, so nothing outside it can `use` anything. The distinction
that matters is `pub(crate)` on the twelve shared helper modules — those are
plumbing, and a domain module should reach for them rather than re-implementing the
same conversion.

## Registration

One `register(py, parent) -> PyResult<()>` per domain, called from `register_root`.
The pattern, from `models/rates/mod.rs`:

```rust
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "rates",
        pydoc!("finstack_quant.models.rates", "__module__"),
        &["dtsm", "hull_white"],
        |m| {
            dtsm::register(m)?;
            hull_white::register(m)?;
            Ok(())
        },
    )
}
```

Rules that are load-bearing:

- State `__all__` inside `register`; never return an export list for the parent to
  assemble. Keep it exhaustive.
- Every module sets `__doc__`.
- Create every compiled module with `module_utils::register_submodule`, or with
  `new_submodule(parent, name)` where a module is built in steps, never
  `PyModule::new`. It names the module by its **public** import path
  (`finstack_quant.models.credit.lgd`, not the extension-internal
  `finstack_quant.finstack_quant.…`), derived from `parent.__package__`, and sets
  `__name__` and `__package__` before anything is added — so child modules, and the
  `__module__` of every function added afterwards, inherit the public path. Do not
  patch `__name__`, `__package__` or `__module__` afterwards.
- A module built in steps finishes with `module_utils::attach_submodule(parent, &m)`,
  which `register_submodule` does itself. It registers the compiled module under its public path in `sys.modules` and sets its package
  spec. `tests/test_module_names.py` checks that imports resolve the same object
  across cold and warm paths.
- The Python package root loads the extension lazily for each compiled root
  import. A new root namespace belongs in Rust registration and in the root
  package's `__all__`, with its docs and public signatures in a stub.
- Docstrings come from the `.pyi` stubs: `build.rs` extracts them and an owner
  takes its text with `#[doc = pydoc!("<module>", "<qualname>")]` (see
  `pydoc.rs`). `tests/test_runtime_docs.py` discovers the native namespaces
  and compares runtime `__doc__` with the stub text.

## Wrapper conventions

```rust
#[pyclass(name = "Currency", module = "finstack_quant.core.currency", frozen)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PyCurrency {
    pub(crate) inner: Currency,
}
```

- Named struct, field `inner`, `pub(crate)` so sibling modules can borrow it. Prefix
  the Rust type `Py*`; the Python-visible name comes from `name = "..."` and must
  equal the Rust name.
- Set `module = "..."` to the namespace the class is actually registered under —
  it is what makes `repr()` and pickling resolve.
- `#[new]` for the primary constructor, `#[classmethod]` for alternates,
  `#[staticmethod]` for `from_json`. Prefer `frozen` where the Rust type is a value.
- Public functions and constructors take parameter guidance from the stub.
  `mise run python-lint` checks both the stub documentation and the binding's
  use of `pydoc!`.
- Result wrappers carry typed getters, `to_json`, a `#[staticmethod] from_json`, and
  the unified tabular quartet (`to_arrow`, `to_pandas`, `to_polars`, `to_pyarrow`)
  via `tabular_methods!`, whose `table = to_table` option also writes the conversion
  from the Rust type's own table (plus `to_series()` returning `LabeledSeries` for 1-D
  labeled vectors). Computation entry
  points return the typed wrapper, not a JSON string; only `*_json`-suffixed
  functions return JSON, and each must have a typed twin. See
  [`../../../.agents/skills/finstack-consistency-reviewer/conventions.md`](../../../.agents/skills/finstack-consistency-reviewer/conventions.md).
- Use the shared `reduce_via_json` and `repr_from_serde` helpers for the standard
  pickle and representation protocols. Domain crates project typed rows into
  `TableEnvelope` values. The binding converts those envelopes through
  `PyArrowTable::from_envelope` and exposes the dataframe APIs through
  `tabular_methods!`.
- Declare a model, market, portfolio, scenario or result parameter as its wrapper
  (`PyRef<'_, PyX>`). A Python `str` is a value (a label, a code, a date, an id) and
  is never parsed as a JSON document; JSON text enters through the class's
  `from_json`, and a parameter with no typed class takes
  its `dict` through `py_to_serde`. `scripts/checks/check_python_input_forms.py` and
  `tests/test_json_text_inputs.py` enforce this.

## Errors

Route everything through `../errors.rs`. Inline `PyValueError::new_err(e.to_string())`
bypasses the error-chain preservation the helpers provide and is a review reject.

| Helper | Use |
|--------|-----|
| `core_to_py` | `finstack_quant_core::Error` — by far the most common |
| `display_to_py` | Any `Display` error without a dedicated mapper |
| `portfolio_to_py`, `statements_to_py`, `scenarios_to_py`, `analytics_to_py` | Crate-specific root errors |
| `kinded_to_py` (factor decomposition), `correlation_to_py` | `models` / `factor` sub-errors |
| `kind_to_py` | Any error that exposes `kind()` but has no dedicated mapper |
| `contract_to_py`, `materialization_to_py`, `diagnostics_to_py` | Persisted-contract and materialization paths that attach structured diagnostics |
| `value_error`, `serde_json_to_py` | Constructing a new error in binding code |

The binding never chooses the exception class: every mapper dispatches on the Rust
error's `kind()` through `kind_to_py` (NotFound → `KeyError`, Validation →
`ValueError`, Computation → `RuntimeError`), so Python and WASM (`error.kind`)
classify a failure identically. A named domain exception (`PortfolioError`,
`AnalyticsError`, the `ContractValidationError` family, `CholeskyError`) is raised
for validation failures. Calibration envelope errors use
`CalibrationEnvelopeError` with a calibration-specific execution category and
diagnostics. Named exceptions descend from `FinstackError`, which extends
`ValueError`. The hierarchy is drawn in the `../errors.rs` module docs.

The crate root denies `unwrap`, `expect`, and `panic` outside `#[cfg(test)]`
(`../lib.rs`), and there are currently zero `.unwrap()` calls in non-test code here.

## Other invariants

- **No cross-currency math.** Conversions go through the Rust `FxProvider`; a
  binding never adds two `Money` values of different currencies or picks an FX rate.
- **No binding-invented defaults.** If Rust requires a parameter, so does Python.
  A default that exists only in the binding silently diverges from the canonical API.
- **Release the GIL around real work.** Wrap the Rust call in `py.detach(|| …)` for
  anything that can run long — pricing, calibration, simulation, portfolio
  aggregation. Never hold Python objects across the detach.
- **Determinism.** Seeded APIs take an explicit seed; a binding never generates one.
- **Serde strictness.** Inbound envelopes deny unknown fields — do not pre-filter or
  "clean" a payload before handing it to serde.

## Verification

The crate sets `[lib] test = false, doctest = false` and is excluded from
`mise run rust-test`:
building its test target links against libpython, which a plain `cargo` environment
does not have. It is still type-checked, because `mise run rust-lint` runs clippy
with `--workspace` and clippy does not link. Binding behavior is tested from Python
against the built extension.

```bash
mise run rust-lint          # fmt --check + clippy --workspace --lib --bins --tests --examples -D warnings
mise run python-build       # maturin develop; required before any pytest run
mise run python-lint        # ruff + the two PyO3/Python doc checkers
uv run pytest finstack-quant-py/tests/parity -q      # contract topology + return shapes
uv run pytest finstack-quant-py/tests -q -m 'not slow'
```

Never run `cargo test` directly in this workspace.

Every rename or addition on the parity-tested surface must land in
[`../../parity_contract.toml`](../../parity_contract.toml) in the same change;
`tests/parity/test_contract_topology.py` fails in both directions.

## Related

- [`../../README.md`](../../README.md) — package overview and caller-facing conventions
- [`../../tests/README.md`](../../tests/README.md) — suite layout, goldens, fixtures
- [`../../DOCS_STYLE.md`](../../DOCS_STYLE.md) — stub and rustdoc documentation bar
- [`../../finstack_quant/reporting/README.md`](../../finstack_quant/reporting/README.md)
  — the pure-Python presentation layer that consumes these results
- [`../../../finstack-quant-wasm/src/api/README.md`](../../../finstack-quant-wasm/src/api/README.md)
  — the WASM mirror of this tree
- [`../../../.agents/rules/python/code-standards.md`](../../../.agents/rules/python/code-standards.md)
