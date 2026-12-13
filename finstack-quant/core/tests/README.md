# finstack-quant-core integration tests

These tests exercise the public API as a downstream caller would. Tests
that need private implementation details stay in test-gated modules under
`src/`.

## Layout

Cargo discovers [`tests/core.rs`](core.rs) as the single `core` integration
target. Domain suites live in subdirectories so they share one linked test
binary. Most domains use a `mod.rs` that declares their test modules.
The canonical API tests live in [contract/canonical_api.rs](contract/canonical_api.rs).

```
tests/
├── core.rs                  integration test entry point
├── cashflow/                discounting, IRR, cashflow primitives
├── contract/                canonical APIs and bytes, descriptors, diagnostics, load limits
├── dates/                   calendars, adjustments, day counts, schedules, DateExt
├── e2e_perf_invariants/     cross-module workflows and workload invariants
├── expr/                    AST, context, evaluation, functions, serialization
├── golden/                  reference fixtures and tests (see golden/README.md)
├── infrastructure/          config, explain, ResultsMeta
├── market_data/             curves, surfaces, context, bumps, FX, indices, hierarchy
├── math/                    compounding, solvers, interpolation, integration, statistics
├── money/                   FX conversion and rounding contexts
├── performance/             market context bump regressions
├── serde/                   wire-format goldens and round trips
├── table/                   table envelopes and exports
├── types/                   rates and basis points
└── data/                    shared fixture data (see data/README_sobol.md)
    ├── canonical/           MarketContextState canonical bytes and SHA-256 pin
    └── sobol_joe_kuo_d2_40.txt
```

## Helpers

Keep shared setup within the domain that uses it. This keeps each domain's
fixtures and tolerances independent.

| Location | Provides |
|----------|----------|
| `dates/common.rs` | `make_date(y, m, d)`, `TestCal` (in-memory holiday calendar), `DAYCOUNT_TOLERANCE = 1e-12` |
| `math/common.rs` | `approx_eq(a, b, tol)`, `standard_knots`/`standard_dfs`, `two_point_knots`/`two_point_dfs` |
| `market_data/test_helpers.rs` | `sample_base_date()` (2024-01-01) and `sample_*_curve(id)` / `sample_vol_surface()` builders |

Tolerances that are not shared live next to their assertions, for example
`XIRR_TOLERANCE = 1e-6` in `cashflow/irr.rs` (Excel-compatible XIRR precision)
and `financial_tolerance(notional)` in `cashflow/discounting.rs`, which scales
with the amount rather than fixing an absolute epsilon.

## Running

```bash
# Everything in the crate (lib unit tests + all integration targets)
mise run rust-test-crate -- finstack-quant-core

# One target
mise run rust-test-integration -- finstack-quant-core core

# One test, by substring
mise run rust-test-filter -- finstack-quant-core npv_100_cashflows
```

Use `mise run rust-test` for the workspace and `mise run rust-test --doctest`
for documentation examples.

## Adding a test

1. Put the file inside its domain directory, such as `tests/math/solver.rs`.
   A new top-level `tests/*.rs` or `tests/<name>/main.rs` creates another binary.
2. Register the file in that directory’s `mod.rs` with `mod solver;` or the
   corresponding module name.
3. Give the file a `//!` doc comment stating its scope.
4. Reuse the domain helper module for fixtures and tolerances rather than
   inventing new ones.

Name tests after the scenario and the expected outcome — existing examples are
`npv_100_cashflows_maintains_precision`, `npv_negative_rate_inflates_value`,
`market_context_state_rejects_unknown_top_level_fields`. Each test builds its own
fixtures; nothing may depend on execution order, wall-clock time, locale, or the
network. See
[`.agents/rules/rust/testing-standards.md`](../../../.agents/rules/rust/testing-standards.md)
for the workspace policy, and [INVARIANTS.md](../../../INVARIANTS.md) for the
determinism and currency-safety contracts these tests defend.

Reference-value fixtures go through the golden harness instead — see
[`golden/README.md`](golden/README.md).
