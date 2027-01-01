# finstack-quant-test-utils

Numerical assertions shared by the finstack-quant test suites, and the heap
measurement of the `memory` benches.

Directory: `finstack-quant/test-utils`. Package / import name:
`finstack-quant-test-utils` / `finstack_quant_test_utils`.

This is a dev-only supporting crate, not one of the 14 domain crates. The
`finstack-quant` umbrella crate does not re-export it, and it depends on no
finstack crate, so `core` can use it in its own tests. Add it as a
**`[dev-dependencies]`** entry only:

```toml
[dev-dependencies]
finstack-quant-test-utils = { path = "../test-utils", version = "0.11.0" }
```

Tests that compare public results with external reference values belong to the
[goldens harness](../../goldens/README.md), which has its own fixture loader.

## Public surface

`finstack_quant_test_utils::assert`:

| Item | Role |
|------|------|
| `approx_eq` | Panic unless two values are within an absolute tolerance |
| `relative_eq` | Panic unless two values are within a relative tolerance, given as a fraction. A zero reference always fails. |
| `in_range` | Panic unless a value is within inclusive bounds |
| `contains`, `contains_eps` | Whether a computed interval holds an exact decimal interval |
| `matches_risk`, `matches_risk_abs`, `matches_risk_rel` | Whether a Sharpe ratio or volatility is within exact decimal limits, for checks across Rust, Python and WASM |

Every helper rejects a nonfinite value.

`finstack_quant_test_utils::memory`:

| Item | Role |
|------|------|
| `Alloc` | The recording allocator of [`dhat`](https://docs.rs/dhat). A target that measures declares it as its global allocator. |
| `measure` | Peak bytes and allocation count of one call, without its input |
| `report` | The same, printed as one line that `diff` can compare |

`mise run rust-bench-memory -- <package>` runs the `memory` bench of a crate.

`data/five_period_lags.json` holds the lag patterns that the panel tests of all
three hosts share, and `tests/data/` the comparison vectors of the risk
predicates.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-test-utils
mise run rust-lint-crate -- finstack-quant-test-utils
```

## License

Dual-licensed under MIT or Apache-2.0.
