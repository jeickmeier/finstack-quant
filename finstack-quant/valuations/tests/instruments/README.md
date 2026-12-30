# Instrument test suite

Per-instrument construction, cashflow, pricing, metrics, and validation tests for
`finstack-quant-valuations`, plus the cross-cutting contract tests that hold the
instrument registry, its generated JSON fixtures, and its serde surface together.

[tests/instruments/mod.rs](mod.rs) declares the product modules for the
[valuations integration target](../valuations/main.rs). These tests exercise
the public API and run with the rest of the integration suite.

## Layout

```
instruments/
├── common/                 # Parameter and registry contract tests (see common/README.md)
├── <instrument>/           # Cross-family and calibration-dependent tests
├── json_examples/          # Generated canonical instrument fixtures (do not hand-edit)
├── coverage_manifest.toml  # registry tag -> persistence policy (fixture: json_examples/<tag>.json)
│
├── registry_coverage.rs    # Every registry tag has a manifest entry, fixture, schema, and strict round-trip
├── serde_skip_guard.rs     # #[serde(skip)] is limited to documented derived-artifact caches
├── override_wire_shape.rs  # Focused pricing-override bags use the three canonical keys
├── dividend_yield_dependency.rs # Dividend-yield IDs are market scalars, not series
├── curve_dependency_completeness.rs # Instruments declare every discount curve they read
├── forward_curve_dependency_completeness.rs
├── forward_dependency_completeness.rs
├── equity_dependency_completeness.rs
├── fx_dependency_completeness.rs
├── market_edge_tests.rs    # Upfront conventions, accrual-on-default, ex-coupon, stub periods
└── test_option_bounds.rs   # Arbitrage-free option bounds (property tests)
```

Instrument directories are flat by default (`mod.rs` plus topic files). The
larger ones split into subdirectories:

| Directory | Subdirectories |
|-----------|----------------|
| `bond` | `metrics/` (calibration-pinned credit-risk metrics; the single-family bond suite lives in `../../fixed-income/tests/bond/`) |
| `structured_credit` | `unit/`, `integration/` (the JSON round-trip and `price_instrument` tests; the rest of the suite is in `../../structured-credit/tests/`) |
| `term_loan` | `metrics/` (calibration-pinned credit-risk metrics; the single-family suite lives in `../../fixed-income/tests/term_loan/`) |
| `equity` | `real_estate/` |

Split only when a directory outgrows a flat layout. The authoritative module
list is `mod.rs` in each directory, not this README.

## Generated fixtures

`json_examples/` is **generated output**, not hand-written test data. Each file
is the single canonical `finstack_quant.instrument/1` envelope for one registry
tag, serialized from that instrument's own `example()` provider:

```bash
# Rewrite schemas, the schema index, and every canonical fixture
mise run gen-write

# Fail on drift instead of rewriting
mise run gen-check
```

The generator deletes fixtures whose tag no longer exists, so a stale file is a
build-output problem, not a merge conflict to resolve by hand.

`coverage_manifest.toml` maps each registry tag to its persistence policy; the
tag's fixture is `json_examples/<tag>.json`. A tag with
`no_market_dependencies = true` carries a `rationale`; round trips are compared
on canonical bytes. `registry_coverage.rs` asserts the manifest, the registry,
and the directory agree exactly in both directions — a new instrument that is
registered but not manifested, or manifested but not on disk, fails there.
`scripts/codegen/check_generated_instrument_fixtures.py` (run by `mise run gen-check`)
enforces the same invariant outside cargo.

## Shared helpers

Import fixtures and tolerances from the dev-only crate
[`finstack-quant-valuations-test-support`](../../test-support/README.md).

```rust
use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::dates;
use finstack_quant_valuations_test_support::tolerances;

#[test]
fn bond_prices_near_par_at_coupon_rate() {
    let as_of = dates::TODAY;
    let curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    // ...
    assert!((pv - par).abs() < notional * tolerances::CURVE_PRICING);
}
```

Instrument builders shared with the non-instrument test binaries live in
[`../support/`](../support/) and are reachable here as
`crate::instruments::test_support::*` (`rates`, `credit`, `equity_fx_options`,
`calibration`). One-line curve and surface constructors (`date`,
`discount_forward_curves`, `volatility`, `commodity_curves`) come from the
test-support crate.

## Coverage expectations

A new instrument directory should cover, at minimum:

1. **Construction** — builder happy path, field validation, rejected inputs.
2. **Cashflows** — schedule generation, amortization, product-specific features
   (PIK, floating resets, step-ups).
3. **Pricing** — par, discount, and premium cases against the pricing engine.
4. **Metrics** — one or two tests per metric the instrument registers.
5. **Validation** — zero and extreme inputs, very short and very long maturities,
   negative rates, boundary conditions.

Beyond that, the instrument must appear in `coverage_manifest.toml` with a
generated fixture, or `registry_coverage.rs` fails.

## Expected-value provenance

Every expected number needs documented provenance. Without it a test can pass by
matching incorrect library behavior, and a later fix looks like a regression.

Follow [ADR 0039](../../../../docs/decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
Build the case, call the production API and compare its unmodified output
with a fixed reference in the same units. Never add pricing or business logic
to tests or helpers, take shortcuts or override the production methodology.

For a zero-coupon bond, record the independently derived yield and its
compounding convention in the case. Request the production YTM metric and
assert it directly. For put–call parity, store the reference difference
instead of discounting spot and strike in the test. A calibration round trip
checks consistency only. Keep an independent pricing case for accuracy.

External vendor references (QuantLib, Bloomberg, ISDA) belong in
[`goldens/`](../../../../goldens/data/pricing/README.md), where the fixture schema forces a `source`,
`source_detail`, capture date, and reviewer alongside the number. Do not paste a
bare vendor value into a `#[test]` here.

What not to do: an unexplained constant, a tolerance widened until the test
passes, or an "expected" value computed from the result under test.

When Finstack and a reference genuinely disagree, record the root cause and the
convention difference in a comment next to the assertion, and keep the
Finstack-side value labelled as a regression baseline rather than a parity
target.

## Running

```bash
# Instrument tests in the umbrella crate
mise run rust-test-filter -- finstack-quant-valuations instruments:: --integration valuations

# One instrument
mise run rust-test-filter -- finstack-quant-valuations instruments::bond:: --integration valuations
mise run rust-test-filter -- finstack-quant-valuations-rates irs:: --integration rates
mise run rust-test-filter -- finstack-quant-valuations instruments::structured_credit:: --integration valuations

# One file or one metric
mise run rust-test-filter -- finstack-quant-valuations-fixed-income bond::pricing:: --integration fixed-income
mise run rust-test-filter -- finstack-quant-valuations-fixed-income bond::metrics::ytm:: --integration fixed-income

# Contract tests only
mise run rust-test-filter -- finstack-quant-valuations instruments::registry_coverage:: --integration valuations
```

### Slow tests

Long-running cases carry `#[ignore = "slow: covered by mise run rust-test --slow"]`
and are skipped by default. They currently live in `cds`, `cds_index`,
`cds_option`, `cds_tranche`, `structured_credit`, plus family-crate slow suites
(equity options, exotic harness, and rates swaption/cap-floor Monte Carlo paths).
Mark a test slow when it is a large property run, a
multi-scenario loop, a Monte Carlo convergence check, or a calibration
round-trip.

```bash
mise run rust-test --slow   # workspace-wide, ignored tests only
mise run rust-test-filter -- finstack-quant-valuations instruments:: --integration valuations --slow
```

## Contributing

1. Follow the flat-by-default directory shape; add subdirectories only when the
   file count justifies it.
2. Reuse `finstack_quant_valuations_test_support::test_helpers` for market
   fixtures and `crate::instruments::test_support` for instrument builders.
3. Register the instrument in `coverage_manifest.toml` and regenerate its
   fixture with `mise run gen-write`.
4. Give every expected value a provenance comment.
5. Run `mise run rust-lint` and the targeted `mise run rust-test-filter` command before
   committing.
