---
trigger: model_decision
description: When python code standards are needed
globs:
---

# Finstack Quant Python Bindings — Code Standards

Standards for the `finstack-quant-py` Python bindings (PyO3-based).

## Goals

- No new business logic in bindings. Bindings are thin wrappers over Rust crates.
- Deterministic behavior; no hidden non‑determinism or global state leaks.
- Currency‑safety: never perform cross‑currency arithmetic in the bindings.
- Deny `unsafe`; match core error semantics via idiomatic Python exceptions.

## Canonical API Rule

Rust is the single source of truth for all API topology and naming:

- The binding module tree under `src/bindings/` mirrors the Rust umbrella crate structure exactly.
- Type and function names in Python match their Rust names exactly (e.g. Rust `sharpe` stays `sharpe`, not `sharpe_ratio`; Rust `Date` stays `Date`, not a host-specific alias).
- No convenience re‑exports at `finstack_quant.*` unless the Rust umbrella root exports them.
- No legacy aliases or compatibility paths.

Two documented deviations from strict crate-mirroring, both recorded in
`parity_contract.toml`:

- Correlation is split by ownership in Rust but bound in one place. The
  matrix/statistical helpers (`validate_correlation_matrix`,
  `nearest_correlation`) live in `finstack_quant_core::math::linalg`;
  copulas, recovery and portfolio-loss models live in
  `finstack_quant_models::correlation` (Rust does not re-export the core
  helpers there; each has one path in `core`). Both are bound under `finstack_quant.models.correlation` (the core helpers as
  `validate_correlation_matrix` and `nearest_correlation`); `finstack_quant.analytics`
  exposes only `Performance`, its result types and the scalar free functions.
  There is no `valuations.correlation` namespace.
- `reporting` is a pure-Python presentation layer (tear sheets, tables, charts) with
  no Rust crate; it is explicitly exempt from crate-mirroring and has no WASM parity.

See `finstack-quant-py/parity_contract.toml` for the living binding-parity
contract, including these documented deviations.

## Module Layout and Registration

### Source Tree

All binding Rust code lives under `finstack-quant-py/src/bindings/`:

```
finstack-quant-py/src/
  lib.rs            # thin entrypoint: mod bindings; delegates to bindings::register_root
  bindings/
    mod.rs          # register_root() — registers all crate domains
    core/           # finstack_quant::core bindings
    analytics/      # finstack_quant::analytics bindings
    attribution/
    calibration/
    cashflows/
    covenants/
    features/
    margin/         # finstack_quant::margin bindings
    models/         # finstack_quant::models bindings (monte_carlo, factor, ... submodules)
    valuations/     # finstack_quant::valuations bindings
    statements/     # finstack_quant::statements bindings
    statements_analytics/
    portfolio/
    scenarios/
  errors.rs         # centralized error mapping
```

### Registration Pattern

Each crate domain has a `register(py, parent)` function:

```rust
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};
use pyo3::Bound;

use crate::bindings::module_utils::{attach_submodule, new_submodule, Exposure};

pub(crate) fn register<'py>(py: Python<'py>, parent: &Bound<'py, PyModule>) -> PyResult<()> {
    // Named by its public path (`finstack_quant.analytics`) from creation, so the
    // functions added below report that `__module__`.
    let module = new_submodule(parent, "analytics")?;
    module.add_function(wrap_pyfunction!(sharpe, &module)?)?;
    module.add_function(wrap_pyfunction!(max_drawdown, &module)?)?;
    module.setattr("__all__", PyList::new(py, ["sharpe", "max_drawdown"])?)?;
    // `Python`: `finstack_quant/analytics/__init__.py` re-exports it and owns the
    // import path. Use `Exposure::Compiled` when no Python file exists there.
    attach_submodule(parent, &module, Exposure::Python)
}
```

Rules:

- Set `__all__` via `PyList` directly in registration; do not return export lists.
- Keep `__all__` exhaustive and sorted; expose only public APIs.
- Every module sets `__doc__`.
- Create compiled modules with `module_utils::new_submodule` and finish with
  `module_utils::attach_submodule`; never `PyModule::new`, and never set
  `__name__`, `__package__` or `__module__` afterwards. Every compiled module is
  named by its public path (`finstack_quant.models.credit.lgd`), never the
  extension-internal `finstack_quant.finstack_quant.…`;
  `finstack-quant-py/tests/test_module_names.py` enforces it.

### Python Package Root

`finstack-quant-py/finstack_quant/__init__.py` exposes the 14 Rust domains plus
the pure-Python `reporting` namespace, the workspace-wide `schema` registry
(`schema.py`, re-exporting the umbrella crate's compiled module) and
`__version__`:

```python
__all__ = [
    "__version__",
    "analytics",
    "attribution",
    "calibration",
    "cashflows",
    "core",
    "covenants",
    "features",
    "margin",
    "models",
    "portfolio",
    "reporting",
    "scenarios",
    "schema",
    "statements",
    "statements_analytics",
    "valuations",
]
```

No leaf types at `finstack_quant.*`.

## Type Wrapping Pattern

```rust
#[pyclass(module = "finstack_quant.core.currency", name = "Currency", frozen)]
#[derive(Clone)]
pub struct PyCurrency {
    pub(crate) inner: finstack_quant_core::currency::Currency,
}

#[pymethods]
impl PyCurrency {
    #[new]
    #[pyo3(text_signature = "(code)")]
    fn new(code: &str) -> PyResult<Self> {
        let inner = code.parse().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    fn __str__(&self) -> String { self.inner.to_string() }
}
```

## Error Mapping

Convert core errors via `errors.rs`:

- Missing id → `KeyError`
- Validation/argument errors → `ValueError`
- Calibration/operational failures → `RuntimeError`
- Never `unwrap()` on user inputs; use `?` with `core_to_py`.

## API Design

- Names: snake_case for functions; PascalCase for classes/enums.
- Constructors: use `#[new]` for primary constructor.
- Builders: expose `Type.builder(...)` as the single entry point.
- Prefer immutable containers; expose builders (`*Builder`) for fluent mutation.
- Avoid surprising coercions. Be explicit about accepted types.

## Docstrings

- Always provide `#[pyo3(text_signature = "...")]` on public functions and constructors.
- Add module `__doc__` and class/method docstrings with NumPy-style sections.
- Include at least one example for nontrivial APIs; keep outputs realistic and stable.

## Performance and Safety

- Do not add heavy computation in bindings; delegate to Rust crates.
- Release the GIL only inside core (already handled in Rust).
- Avoid unnecessary clones; clone only when semantically needed.

## Tests and Stubs

- Call the public Python binding and compare its unmodified result or error with the fixed reference. [ADR 0039](../../../docs/decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code) forbids shortcuts, extra pricing or business logic, and methodology overrides in tests, helpers and fixture runners. Never recreate Rust calculations or adjust host results to match a target.

- Structural parity tests under `finstack-quant-py/tests/parity/` validate namespace topology against `finstack-quant-py/parity_contract.toml`; behavioral parity cases live alongside runtime tests such as `finstack-quant-py/tests/test_core_parity.py`.
- Build locally: `uv run maturin develop --release`.
- `.pyi` stubs in `finstack-quant-py/finstack_quant/` are derived from the contract and binding code.

## Review Checklist

- [ ] Public APIs have `text_signature` and docstrings.
- [ ] Errors mapped via `core_to_py`; no `unwrap` on user inputs.
- [ ] No cross‑currency math; no business logic in bindings.
- [ ] `__all__` set in registration; module registered under correct parent.
- [ ] Type and function names match Rust exactly.
- [ ] `cargo fmt`/`cargo clippy` clean; `uv run maturin develop` succeeds.
