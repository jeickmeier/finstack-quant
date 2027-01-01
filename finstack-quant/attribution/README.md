# finstack-quant-attribution

Multi-period P&L attribution for individual instruments. Decomposes mark-to-market
change between two dates (T₀ → T₁) into contributions from carry, rates curves,
credit curves, inflation, correlations, FX, volatility, model parameters, and
market scalars.

Attribution is layered by cost and fidelity. The lightest entry points reprice
once per date, the heaviest perform per-factor bump-and-reprice loops. Pick the
cheapest method that answers your question — every additional tier adds
repricing cost and operational moving parts.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Methodologies

| Tier         | Entry point                                                | Behavior                                                                                       |
|--------------|------------------------------------------------------------|------------------------------------------------------------------------------------------------|
| Minimal      | [`pnl_bridge`](src/lib.rs)                          | Scalar `value(T₁) − value(T₀)` in target currency. No decomposition.                          |
| Linear       | [`attribute_pnl_metrics_based`](src/metrics_based/)      | Linear (and optional second-order) approximation from precomputed metrics. No extra repricing. `attribute_pnl` + `AttributionMethod::MetricsBased` prices the two endpoints first. |
| Parallel     | [`attribute_pnl`](src/lib.rs) + `AttributionMethod::Parallel` | Isolate one factor at a time (T₀ for that factor, T₁ elsewhere). Residual carries cross-effects. |
| Waterfall    | [`attribute_pnl`](src/lib.rs) + `AttributionMethod::Waterfall` | Apply factors in order; per-factor P&Ls sum to total P&L up to tolerance. Order matters.       |
| Taylor       | [`attribute_pnl`](src/lib.rs) + `AttributionMethod::Taylor` | First- and optional second-order sensitivity expansion from bump-and-reprice Greeks (measured at the horizon, the opening market rolled to T1; credit moves are par spreads at the opening pillars); FX, inflation, correlations, scalars, and model parameters are isolated by restore-and-reprice. |

`AttributionMethod` selects among the four decomposition methods for
`attribute_pnl` and for a spec: `Parallel` (the `Default`),
`Waterfall(Vec<AttributionFactor>)`, `MetricsBased`, and
`Taylor(TaylorAttributionConfig)`.

Precomputed `Theta` and `CarryTotal` must use the attribution window's
`theta_period_days`; carry metrics are not rescaled across coupon payments.
Supplying net `CarryTotal` also requires `FundingCost` (explicit zero when
unfunded), so attribution can recover gross carry consistently with endpoint P&L.
The spec executor requests the matching horizon automatically. Direct callers
must recompute metrics for their window (an omitted stamp assumes one day).

Default waterfall order (from [`default_waterfall_order`](src/waterfall.rs)):

```text
Carry → RatesCurves → CreditCurves → InflationCurves → Correlations
      → Fx → Volatility → ModelParameters → MarketScalars
```

Separately, [`attribute_return_contribution`](src/return_contribution.rs)
performs single-period *return* contribution (weight × return roll-ups by
group, with optional factor exposures and a benchmark-relative view). It is a
weights-and-returns calculation on plain `f64` rows, not a repricing method —
it never touches instruments or market contexts.

## Factors

`AttributionFactor` in [`types/result.rs`](src/types/result.rs) enumerates the
nine factor families. Each populates a top-level field on `PnlAttribution` (`carry`,
`rates_curves_pnl`, …). Finer breakdowns come from `carry_detail`,
`cross_factor_detail`, the credit-factor detail structs, and the per-factor
`waterfall_steps` / `sensitivity_steps` rows:

- **Carry** — theta, accrual, pull-to-par, financing.
- **RatesCurves** — discount and forward curve moves; key-rate buckets appear
  in `sensitivity_steps`.
- **CreditCurves** — per-hazard-curve spread P&L, with optional generic /
  per-level / adder decomposition via a calibrated `CreditFactorModel`
  (`CreditFactorAttribution`).
- **InflationCurves** — CPI curve moves and published inflation index changes.
- **Correlations** — base correlation curve changes for structured credit.
- **Fx** — spot FX revaluation in the target reporting currency.
- **Volatility** — implied-vol surface moves; parallel and waterfall also
  classify declared scalar volatility quotes here.
- **ModelParameters** — prepayment, default, recovery, conversion-policy and
  other model inputs snapshotted via
  `finstack_quant_attribution::ModelParamsSnapshot`.
- **MarketScalars** — dividends and equity/commodity spots.

## Layout

```text
attribution/src/
├── lib.rs                  # Module docs, AttributionRequest, attribute_pnl, pnl_bridge
├── types.rs                # types module declaration
├── types/result.rs         # AttributionFactor, AttributionMethod, ExecutionPolicy,
│                           #   PnlAttribution, AttributionMeta
├── types/detail.rs         # Per-factor *Detail / *Attribution structs
├── factors.rs              # MarketSnapshot, restore flags, per-factor market mutation
├── helpers.rs              # compute_pnl, compute_pnl_with_fx, period validation
├── parallel.rs             # parallel method
├── waterfall.rs            # waterfall method, default_waterfall_order
├── metrics_based/          # attribute_pnl_metrics_based (linear from metrics)
├── taylor.rs               # Taylor method, TaylorAttributionConfig
├── model_params.rs         # extract/replace model params, measure_*_shift
├── credit_factor.rs        # Credit-factor detail options and model identifiers
├── credit_cascade.rs       # Waterfall credit-factor cascade
├── credit_decomposition.rs # Generic / per-level / adder decomposition
├── execution.rs            # AttributionSpec::execute dispatcher
├── return_contribution.rs  # Single-period weight × return contribution
├── long_rows.rs            # PnlAttribution → long-format and wide-row projections
├── target_currency.rs      # translate_to_target_currency (native → reporting currency)
├── schema.rs               # Published JSON Schema artifacts
├── spec.rs                 # JSON envelope, AttributionSpec, AttributionResult
└── bin/gen_schemas.rs      # gen_attribution_schemas generator binary
```

## Position in the stack

Depends on `finstack-quant-core`, `finstack-quant-calibration`,
`finstack-quant-cashflows`, `finstack-quant-factor`,
`finstack-quant-models`, and `finstack-quant-valuations`. Consumed by
`finstack-quant-portfolio`, which rolls per-instrument `PnlAttribution` values
into book-level views, and by `finstack-quant-scenarios`. Re-exported by the
umbrella crate as `finstack_quant::attribution`.

Import path uses underscores:

```rust
use finstack_quant_attribution::{
    attribute_pnl, default_waterfall_order, AttributionFactor, AttributionMethod,
    AttributionRequest, ExecutionPolicy, PnlAttribution,
};
```

## Quick start

A runnable parallel-attribution example, plus sign / carry / residual
conventions, lives in the crate rustdoc
(`cargo doc -p finstack-quant-attribution --open`).

Metrics-based attribution needs `ValuationResult`s priced at both dates with
the metrics in [`default_attribution_metrics`](src/spec.rs) (or a caller-chosen
subset).

## JSON specification

[`AttributionEnvelope`](src/spec.rs) / [`AttributionSpec`](src/spec.rs) define a
schema-versioned JSON contract used by bindings and batch pipelines. A spec
carries an `InstrumentJson` payload, two `MarketContextState` snapshots, both
`as_of` dates, the `AttributionMethod`, and optional `model_params_t0`, config,
and credit-factor-model overrides. Both types are
`#[serde(deny_unknown_fields)]`.

The version marker is the `AttributionSchema` enum, whose single variant
serializes as `"finstack_quant.attribution/1"`; an unrecognized marker is
rejected during deserialization.

The example below serializes a holding of ten shares. A USD 2 price increase
produces USD 20 of P&L after the request is read back and executed.

```rust
use finstack_quant_attribution::{
    attribute_pnl_envelope, AttributionEnvelope, AttributionInputs, AttributionMethod,
    AttributionOptions, AttributionSchema, AttributionSpec,
};
use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_core::market_data::{
    context::{MarketContext, MarketContextState},
    scalars::MarketScalar,
};
use finstack_quant_valuations::instruments::{equity::spot::Equity, json_loader::InstrumentJson};
use time::macros::date;

fn main() -> finstack_quant_core::Result<()> {
    let snapshot = |price: i64| {
        let spot = MarketScalar::price(Money::from((price, Currency::USD)));
        MarketContextState::try_from(&MarketContext::new().insert_price("ABC-SPOT", spot))
    };
    let equity = Equity::new("ABC", "ABC", Currency::USD, 1.0, "USD-OIS")
        .with_spot_id("ABC-SPOT")
        .with_quantity(10.0);
    let spec = AttributionSpec {
        instrument: InstrumentJson::Equity(equity),
        inputs: AttributionInputs {
            market_t0: snapshot(100)?,
            market_t1: snapshot(102)?,
            options: AttributionOptions::new(
                date!(2025-01-15), date!(2025-01-16), AttributionMethod::Parallel,
            ),
        },
    };
    let json = AttributionEnvelope::new(spec).to_json()?;
    let envelope = AttributionEnvelope::from_json(&json)?;
    assert_eq!(envelope.schema, AttributionSchema::Attribution);

    let output = attribute_pnl_envelope(&envelope)?;
    assert_eq!(output.schema, envelope.schema);
    assert_eq!(output.result.attribution.total_pnl, Money::from((20_i64, Currency::USD)));
    Ok(())
}
```

`AttributionEnvelope::from_json` parses the request and checks its schema
marker without executing it. Pricing and market-data checks run when you call
`attribute_pnl_envelope`.

Two schema artifacts are checked in under
[`schemas/attribution/1/`](schemas/attribution/1) — `attribution.schema.json`
(input) and `attribution_result.schema.json` (output) — indexed by
[`schemas/index.json`](schemas/index.json). Regenerate with
`mise run gen-write`; verify with `mise run gen-check`.

## Public API

| Item                                                                              | Module           | Notes                                       |
|-----------------------------------------------------------------------------------|------------------|---------------------------------------------|
| `pnl_bridge`                                                               | `lib`            | Total P&L, no decomposition                 |
| `attribute_pnl` + `AttributionMethod::Parallel`                                   | `parallel`       | Factor isolation, residual reports cross-effects |
| `attribute_pnl` + `AttributionMethod::Waterfall`, `default_waterfall_order`       | `waterfall`      | Sum-preserving ordered decomposition        |
| `attribute_pnl_metrics_based`                                                     | `metrics_based`  | Linear approximation from precomputed metrics |
| `attribute_pnl` + `AttributionMethod::Taylor`, `TaylorAttributionConfig`          | `taylor`         | Sensitivity-based expansion mapped to `PnlAttribution` |
| `PnlAttribution`, `AttributionFactor`, `AttributionMethod`, `AttributionMeta`     | `types`          | Result envelope and factor enums            |
| `CarryDetail`, `CreditFactorAttribution`, `CrossFactorDetail`, `CreditCarryDecomposition`, `CreditCarryByLevel`, `LevelCarry`, `LevelPnl`, `SourceLine` | `types` | Per-factor detail structs                   |
| `translate_to_target_currency`                                                         | `target_currency`     | Post-hoc translation of a native-currency `PnlAttribution` into a reporting currency, adding `fx_translation_pnl` |
| `attribute_pnl_many` | `spec` | Ordered instrument batch with shared `AttributionInputs` and one market reconstruction |
| `AttributionInputs` | `spec` | Shared markets, dates and options for instrument batches |
| `CreditFactorDetailOptions` | `credit_factor` | Controls optional per-issuer and per-bucket detail emitted by the canonical attribution methods |
| `AttributionEnvelope`, `AttributionSpec`, `AttributionInputs`, `AttributionOptions`, `AttributionSchema`, `AttributionResult`, `AttributionResultEnvelope`, `default_attribution_metrics` | `spec` | JSON contract |
| `attribute_return_contribution`, `ReturnContributionSpec`, `ReturnContributionResult`, `ReturnContributionPosition`, `ReturnContributionFactor`, `ReturnContributionWeighting`, `InstrumentContribution`, `GroupContribution`, `FactorContribution`, `BenchmarkRelativeContribution` | `return_contribution` | Single-period weight × return contribution |
| `ARTIFACTS` | `schema` | Published JSON Schema artifacts |

`schema` is the crate's only public submodule. Every other module in the
layout above is `pub(crate)`; the `Module` column names where an item is
defined, not an importable path — those items reach callers through the
crate-root re-exports in [`lib.rs`](src/lib.rs). The `schema` items are
imported from their module. The crate-private `long_rows` projections are
published as the `PnlAttribution::to_table`, `to_long_table`,
`to_carry_detail_table` and `to_credit_factor_table` exports.

Sign, carry, currency, and residual conventions are documented in the crate
rustdoc.

## Numerical behavior

- All four methodologies guard against missing curves/surfaces and report
  zero contribution rather than panicking when a factor is absent from both
  market snapshots.
- Per-factor bump-and-reprice paths in `parallel`, `waterfall`, and `taylor`
  reuse a single `MarketSnapshot` and apply targeted restore flags
  (`MarketRestoreFlags`) to avoid full-context cloning.
- `ExecutionPolicy::Serial` is the default for parallel and Taylor attribution.
  Opt into `ExecutionPolicy::Parallel` only when the caller is not already
  parallelizing an outer portfolio or batch loop, so the outer position loop
  owns Rayon and avoids nested thread-pool contention.
- Taylor attribution uses central differences by default. Set bump sizes
  through `TaylorAttributionConfig`. `vol_bump` is in the surface's own quote
  unit. When omitted it is 0.01 for Black quotes and 0.0001 (1 bp) for normal
  quotes, and at most half the lowest quote. A surface with one reference strike
  and expiry pairs vega with the move at that quote. For multiple strikes,
  such as the two bounds of a range accrual, the engine restores and
  reprices the surface once to capture changes in skew.
- Strict mode is the spec/execution default (`AttributionOptions::strict_validation`
  omitted or `true`): a result flagged `result_invalid` is returned as an
  error, so official reports fail closed. Set `strict_validation = false` only
  for diagnostic runs; those leave the failed factor in the residual and name
  it in `meta.notes`. Strict mode does not check the size of the residual.
- Metrics-based attribution flags the result invalid when a market source the
  instrument declares has moved and no supplied metric measures it, for
  example a SABR cube or a dividend yield.
- Total P&L includes every payment due inside the window. A payment fixed by a
  price observed inside the window is taken from the closing market. The
  difference from the amount projected at the opening goes to the factor that
  was observed, not to carry. A payment that cannot be determined is an error.
- A scenario horizon has no recorded closes. Set
  `AttributionRequest::simulated_closing` for one, so observed levels stay at
  their opening values.
- Output rounding follows `FinstackConfig::rounding`; `AttributionOptions::rounding_scale`
  overrides the per-currency scale for a single run.

## Extending

Adding a new factor requires coordinated updates to:

1. `AttributionFactor` and `PnlAttribution` in
   [`types/result.rs`](src/types/result.rs), plus any detail struct in
   [`types/detail.rs`](src/types/detail.rs).
2. The factor-isolation / restore logic in [`factors.rs`](src/factors.rs).
3. All four methodology modules (`parallel`, `waterfall`, `metrics_based`,
   `taylor`).
4. `default_waterfall_order` in [`waterfall.rs`](src/waterfall.rs).
5. The long-row projection in [`long_rows.rs`](src/long_rows.rs).
6. The regenerated schemas under [`schemas/attribution/1/`](schemas/attribution/1)
   and the contract tests under [`tests/attribution/`](tests/attribution).

Follow an existing factor (e.g. `Fx` or `Volatility`) end-to-end as a template.

## Bindings

Hosts reach attribution through string-dispatched and JSON entry points; the
large typed decomposition API is deliberately Rust-only.

- **Python** — `finstack_quant.attribution` binds `attribute_pnl`,
  `attribute_pnl_envelope` (typed `AttributionResultEnvelope`, with `.to_json()` for canonical wire JSON),
  `attribute_return_contribution`, the
  `default_waterfall_order` / `default_attribution_metrics` helpers, and the
  `PnlAttribution` / `ReturnContributionResult` wrappers. Detail structs are
  reachable as serde payloads on `PnlAttribution` detail getters.
  `finstack_quant.attribution.schema` exposes `index` / `get` / `validate`.
- **WASM** — [`exports/attribution.js`](../../finstack-quant-wasm/exports/attribution.js)
  exposes `attributePnl`, `attributePnlJson`, `attributePnlEnvelope`,
  `attributePnlEnvelopeJson`, `defaultWaterfallOrder`,
  `defaultAttributionMetrics`, `attributePnlMany`, schema validation and return contribution.
  Single calls take a canonical `AttributionSpec` object or JSON; batches take
  `AttributionInputs` without an instrument and an ordered envelope array.

The authoritative contract, including the full Rust-only inventory, is
[`parity_contract.toml`](../../finstack-quant-py/parity_contract.toml)
(`[crates.attribution]`, `[wasm_attribution_subset]`).

## Related

- [`finstack-quant-valuations`](../valuations/README.md) — instrument repricing used at T₀ and T₁.
- [`finstack-quant-cashflows`](../cashflows/README.md) — accrual and carry inputs.
- [`finstack-quant-factor`](../factor/README.md) — calibrated credit-factor models consumed via `models::factor::CreditFactorModel`.
- [`finstack-quant-portfolio`](../portfolio/README.md) — aggregates per-instrument `PnlAttribution`s into book-level views.

## Tests and benchmarks

| Path | Contents |
|------|----------|
| [`tests/attribution/`](tests/attribution) | One module per feature area: invariants, per-factor suites, QuantLib parity, schema and serialization contracts, rounding policy |
| [`tests/attribution/market_restore.rs`](tests/attribution/market_restore.rs) | `MarketSnapshot` / `MarketRestoreFlags` round-trip behavior |
| [`tests/attribution/cross_factor_attribution_tests.rs`](tests/attribution/cross_factor_attribution_tests.rs) | Cross-factor / interaction residual behavior |
| [`tests/attribution/credit_carry_split.rs`](tests/attribution/credit_carry_split.rs) | Credit carry decomposition split |
| [`benches/attribution.rs`](benches/attribution.rs) | Per-method cost against the `pnl_bridge` baseline |
| [`benches/attribution_scale.rs`](benches/attribution_scale.rs) | Scaling with factor and tenor count |

## References

Entries live in [`docs/REFERENCES.md`](../../docs/REFERENCES.md):

- Fixed-income sensitivity intuition —
  [`#tuckman-serrat-fixed-income`](../../docs/REFERENCES.md#tuckman-serrat-fixed-income)
- Risk decomposition and factor attribution —
  [`#meucci-risk-and-asset-allocation`](../../docs/REFERENCES.md#meucci-risk-and-asset-allocation)

## Verification

```bash
mise run rust-lint-crate -- finstack-quant-attribution --all-features
mise run rust-test-crate -- finstack-quant-attribution
cargo bench -p finstack-quant-attribution --bench attribution
```

Workspace gates (`mise run rust-lint`, `mise run rust-test`, `mise run rust-doc`
— the last one runs doctests) are what CI enforces. Use `cargo nextest`, not
`cargo test`, for crate-scoped runs; see
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).

Carry and endpoint P&L are gross of financing on every methodology. Metrics-based
attribution adds the reported `funding_cost` back to the net `carry_total` metric;
funding remains a separate detail. Supplied net carry metrics must include funding cost (zero when unfunded). Rates and credit source lines partition gross
carry. Scalar volatility dependencies belong to volatility P&L and are excluded
from generic market-scalar P&L.
