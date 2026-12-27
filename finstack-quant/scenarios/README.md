# finstack-quant-scenarios

Deterministic shocks and time rolls applied to market data, financial-statement
models, and instrument collections. Scenarios are serde-stable data (`ScenarioSpec`
+ `OperationSpec`), not a parsed text DSL, and are executed by a single
phase-ordered engine.

## Where it sits

Depends on `finstack-quant-core` (market data, dates, hierarchy),
`finstack-quant-cashflows` (fixing materialization),
`finstack-quant-calibration` (hazard curve recalibration),
`finstack-quant-models` (structured-credit correlation),
`finstack-quant-statements` (forecast nodes), `finstack-quant-valuations`
(pricing-aware time rolls, instrument shocks), and `finstack-quant-attribution`
(horizon P&L decomposition). `finstack-quant-portfolio` consumes it for
`scenario_pnl` / `apply_and_revalue`; the umbrella crate and both binding crates
re-export it. No cargo features.

Statement-*local* named scenario sets — scalar model overrides with no market or
instrument effects — live in `finstack-quant-statements-analytics` instead.

## Public surface

| Item | Role |
|------|------|
| `ScenarioSpec` | `id`, optional `name`/`description`, ordered `operations`, `priority`, `resolution_mode` |
| `OperationSpec` | One shock or roll; 27 variants across market, instrument, statement, and time families |
| `ScenarioEngine` | `default` / `with_config`, `apply` |
| `ExecutionContext<'a>` | `&mut MarketContext`, optional `&mut FinancialModelSpec`, optional instruments, optional calendar, `as_of` |
| `ApplicationReport` | Operation counters, `ScenarioChangeManifest`, `Warning`s, `ResultsMeta` stamp, optional `RollForwardReport` |
| `ApplicationEnvelope` | JSON envelope of the mutated market/model plus the report (used by bindings) |
| `RateBindingSpec` | Links a statement `NodeId` to a curve tenor, used by `OperationSpec::RateBinding` |
| `compute_horizon_return` / `HorizonResult` / `horizon_breakeven` / `HorizonBreakeven` | Scenario + attribution for one instrument's decomposed total return and parallel-shift breakeven |
| `templates` | `TemplateMetadata`, `list_builtin_template_metadata`, `build_from_template`, `build_template_component` |
| `Warning`, `Error`, `Result` | Structured non-fatal warnings and the crate error type |

Supporting types at the crate root: `CurveKind` (`Discount`, `Forward`,
`ParCDS`, `Inflation`, `Commodity`), `TimeRollMode` (`BusinessDays`,
`CalendarDays`) and `TenorMatchMode` (`Exact`, `Interpolate`).
Operation fields also use types this crate does not re-export; import them from
their owning crate: `Compounding` from `finstack_quant_core::math`,
`HierarchyTarget` from `finstack_quant_core::market_data::hierarchy`,
`InstrumentType` from `finstack_quant_valuations::pricer`, and `NodeId` from
`finstack_quant_statements::types`.

`ScenarioSpec::resolution_mode` is a
`finstack_quant_core::market_data::hierarchy::ResolutionMode`
(`MostSpecificWins` by default, `Cumulative` the other variant). It is *not*
re-exported here — import it from `finstack-quant-core`.

The `adapters`, `engine`, `spec`, `horizon`, and `templates` modules are
private; public items are re-exported at the crate root, and scenario
application goes through `ScenarioEngine::apply` (or `apply_scenario`).

## Operation families

+ **Market data.** `MarketFxPct`, `EquityPricePct`, `CurveParallelBp`,
  `CurveNodeBp`, `CommodityCurveParallelPct`, `CommodityCurveNodePct`,
  `VolIndexParallelPts`, `VolIndexNodePts`, `VolSurfaceParallelPct`,
  `VolSurfaceBucketPct`, `BaseCorrParallelPts`, `BaseCorrBucketPts`.
+ **Instruments.** `InstrumentPricePctByType` / `ByAttr`,
  `InstrumentSpreadBpByType` / `ByAttr`, `AssetCorrelationPts`, and
  `StructuredCreditAssumptions`. The `ByAttr` variants match against the
  instrument's own metadata map (`Attributes::meta`; tag sets are ignored) with
  AND semantics over case-insensitive key/value pairs. There is no glob or
  pattern syntax, and an empty attribute map is rejected at validation — use the
  `ByType` variant with an explicit instrument-type list for a broad shock.
+ **Statements.** `StmtForecastPercent`, `StmtForecastAssign`, `RateBinding`.
+ **Hierarchy-targeted.** `HierarchyCurveParallelBp`,
  `HierarchyCommodityCurveParallelPct`, `HierarchyVolSurfaceParallelPct`, `HierarchyEquityPricePct`,
  `HierarchyBaseCorrParallelPts`.
+ **Time.** `TimeRollForward` (period, `apply_shocks`, `roll_mode`).

## Units

+ `Pct` fields are percentage points: `5.0` means +5%.
+ `Bp` fields are additive rate basis points: 1 bp = 1e-4.
+ Commodity `Pct` shocks scale forward prices (`5.0` = +5%) and use
  `CommodityCurveParallelPct` or `CommodityCurveNodePct`.
+ Vol-index `Pts` are index points (`1.0` on 18.5 → 19.5).
+ Correlation / base-corr `Pts` are decimal correlation (`0.02` = +0.02).
+ Vol-surface shocks are sticky-strike multiplicative grid moves. The
  calendar-spread check is fixed-strike and is not a no-arbitrage
  certificate.

## Execution order

`ScenarioEngine::apply` validates the spec, then runs fixed phases:

| Phase | Work |
|-------|------|
| −1 | Expand hierarchy-targeted operations into exact typed market identifiers using the opening hierarchy snapshot. Missing paths, zero matching targets, and missing or wrong-kind active targets return `Err` without partial market mutation. |
| 0 | `TimeRollForward`, if present. With `apply_shocks = false` (must be the sole operation in the scenario), the engine returns immediately after this phase. |
| 1 | Market data. `MarketBump` effects are queued in a `Vec<MarketBump>` per operation and flushed before the next operation. |
| 2 | Statement operations in operation order: forecast adjustments and `RateBinding` updates. The engine does not re-evaluate the statement model. |

Phase 1 queues bumps in a `Vec<MarketBump>` (`pending_bumps`) and flushes them
unconditionally before every Phase 1 operation's effects are generated and once
more at the end of Phase 1, so every adapter reads a fully applied prior state
— which is what sequential cross-curve calibration and compounding
(`pre × (1+a) × (1+b)`) depend on. Each flush rebuilds `MarketContext` through
`bump`, so a scenario with N market operations performs up to N rebuilds, not
one.

`validate()` enforces a non-empty `id`, at most one `TimeRollForward`, the
sole-operation rule for `apply_shocks = false`, and each operation's own
invariants (including unique `instrument_types` and equity IDs). Statement
operations against a `None` model return a typed error rather than silently
no-op'ing.

**A failed application changes nothing.** Phases −1 to 1 run on private copies
of the market, the date and, when an operation shocks instruments, the
instrument inventory; `ctx` receives all three together once phase 1 succeeds.
Phase 2 cannot fail the application: a statement operation without a model, or
naming a missing node, is rejected before phase −1, and one whose calculation
fails leaves its node unchanged and is reported as a warning.

## Composition

`compose_scenarios` merges specs with a stable sort on `priority`
(lower runs first), concatenates their operations, joins ids with `+`, and
returns a validation error if the merge would produce more than one
`TimeRollForward` or combine `apply_shocks = false` with any other operation.
`resolution_mode` is preserved when all inputs agree and returns
`Err(Error::Validation(...))` when they disagree.

## Change manifest and invalidation

`ApplicationReport::changes` is a `ScenarioChangeManifest` (re-exported at the
crate root) recording exactly what moved:

+ `market_targets` — resolved `ScenarioMarketTarget` values (curve, vol index,
  base correlation, vol surface, equity price, FX pair). These are post-expansion
  identifiers, never unresolved hierarchy paths.
+ `changed_instrument_indices` — zero-based indices of mutated instruments.
+ `as_of_changed`, `all_dirty`.

`all_dirty` is set for an effective time roll, because date-sensitive values can
move without any explicit market target changing. Downstream selective
repricing (`finstack_quant_portfolio::valuation::revalue_affected`) reads this
manifest rather than guessing.

Counters distinguish `user_operations` (what the caller wrote),
`expanded_operations` (direct operations remaining after hierarchy expansion
and resolution-mode dedup), and `operations_applied` (low-level effects that
landed). These counts are not directly comparable: one operation may produce
zero, one, or many effects. Inspect `changes` and `warnings` for coverage.

## Templates

Five historical stress templates are embedded as JSON from
[`data/templates/`](data/templates): `gfc_2008`, `covid_2020`,
`rate_shock_2022`, `svb_2023`, `ltcm_1998`. Each carries `TemplateMetadata`
(event date, asset classes, tags, `TemplateSeverity`) and named components, so a caller
can take the whole scenario or just one leg.

```rust
use finstack_quant_scenarios::{build_template_component, list_builtin_template_metadata};

fn rates_leg() -> finstack_quant_scenarios::Result<()> {
    for metadata in list_builtin_template_metadata()? {
        println!("{} — {}", metadata.id, metadata.name);
    }

    let rates_only = build_template_component("gfc_2008", "gfc_2008_rates")?;
    println!("{} operations", rates_only.operations.len());
    Ok(())
}
```

Template market-data identifiers (`USD-SOFR`, `USD-IG`, `SPX_VOL`, …) are modern
placeholders, not historical instruments. Bind them to your market's identifiers
with `ScenarioSpec::retarget` (Python `ScenarioSpec.retarget`, WASM
`scenarioSpecRetarget`) before applying. Every par-CDS shock names the
`USD-SOFR` discount placeholder, so bind it to the discount curve its CDS
reprice on. An identifier left unbound is applied as written and, when the market
does not hold it, fails with a missing-market-data error.

## Quick start

```rust
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec,
};
use time::macros::date;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = date!(2025 - 01 - 01);
    let mut market = MarketContext::new().insert(
        DiscountCurve::builder("USD_SOFR")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .build()?,
    )?;

    let scenario = ScenarioSpec {
        id: "stress_test".into(),
        name: Some("Q1 Stress Test".into()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };

    let report = ScenarioEngine::default().apply(&scenario, &mut ctx)?;
    println!("Applied {} effects", report.operations_applied);
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}
```

## Bindings

+ **Python:** `finstack_quant.scenarios` — `ScenarioSpec`, `TemplateMetadata`,
  `OperationSpec`, `CurveKind`, `TimeRollMode`, `TenorMatchMode`, `RateBindingSpec`,
  `apply_scenario`, `parallel_bp_many`, `compose_scenarios`,
  `validate_scenario_spec_json` (build a spec with `ScenarioSpec(...)` or
  `ScenarioSpec.from_json(...)`),
  `compute_horizon_return`, the template helpers, and
  `finstack_quant.scenarios.schema`.
+ **WASM:** the `scenarios` namespace from `finstack-quant-wasm/index.js`
  (`exports/scenarios.js`) — `parseScenarioSpec`, `parallelBpMany`,
  `composeScenarios`, `validateScenarioSpecJson`, `applyScenario`,
  `computeHorizonReturn`, and the template helpers.
  The validation functions return structural diagnostics and instrument
  requirements. Scenario parsing and application reject invalid specs.
  Unsuffixed builders, composers, and template helpers return structured specs;
  JSON remains explicit through Python `to_json`/`from_json` or JSON-named inputs.

Python `ApplicationResult.instruments` returns shocked copies as canonical
instrument-envelope dicts in input order. WASM accepts the optional
`instrumentsJson` array and returns the same envelopes as objects in
`result.instruments`. Both hosts require an inventory for instrument shocks;
input objects remain unchanged. JSON and Python pickle round trips retain the
returned inventory.

Sequential percentage price shocks compound; spread shocks add in basis points.
Forecast operations and rate bindings preserve actual periods. Rate-binding day
count changes the output quote basis while retaining the curve-implied
accumulation factor at the same dates. Returns on zero or negative initial value
are undefined (`NaN`); annualized return is absent.

A combined time-roll and solve-to-par credit scenario derives new horizon-date
par quotes from conditional survival and calibrates a fresh replay recipe using
surviving contractual maturities. Later rate and credit shocks validate against
the appropriate source dependency snapshot. Carry excludes instruments whose
endpoint valuation or period cash fails and reports the reason.

## Schemas

This crate owns [`schemas/scenarios/1/scenario.schema.json`](schemas/scenarios/1), the
bare `ScenarioSpec` every host ingests, listed in [`schemas/index.json`](schemas/index.json).

```bash
cargo run -p finstack-quant-scenarios --bin gen_scenario_schemas -- --write
mise run gen-check
```

## Verification

```bash
mise run rust-test                                    # whole workspace, cargo-nextest
mise run rust-test-crate -- finstack-quant-scenarios  # this crate only
mise run rust-test-integration -- finstack-quant-scenarios scenarios
mise run rust-lint-crate -- finstack-quant-scenarios
```

Do not invoke `cargo test` directly in this workspace — it pulls in doc tests.
Integration suites live under [`tests/`](tests) and compile as one `scenarios`
integration binary rooted at `tests/scenarios/main.rs` (which includes
`canonical_contract`, `horizon_theta_parity`, `par_cds_bump`,
`production_historical_roll_audit`, `report_serialization`,
`schema_contract`, `senior_review_market_regressions`, `spec_validation_test`,
`templates`, and `scenario_modules.rs` covering `engine/`,
`hierarchy_targeting/`, `integration/`, and `shocks/`). Contract tests
`canonical_contract.rs` and `schema_contract.rs` run against
[`tests/data/canonical/`](tests/data/canonical).
Benchmarks are documented in [`benches/README.md`](benches/README.md).

## References

Day-count and business-day conventions, period notation, and stress-test
sources: [`docs/REFERENCES.md`](../../docs/REFERENCES.md). Workspace-wide
guarantees: [INVARIANTS.md](../../INVARIANTS.md).

## License

MIT OR Apache-2.0

### Realized-forward fixing and credit contracts

Historical VaR credit-spread scenarios require the existing quote recalibration
provider and replay the source hazard calibration recipe against the shifted
dependency market. Valuations does not parse calibration-owned recipe schemas.
`par_cds` shocks always refit the hazard curve to the shifted CDS quotes; a
hand-built hazard curve without a calibration recipe is rejected rather than
shifted by a spread-to-intensity approximation.

Time rolls materialize index observations whose publication date is not yet
published at `old_date` and becomes released by `new_date`
(`publication < old_date || (publication == old_date && published)` false on
opening, true at `new_date`; see `cashflows/src/fixings.rs`) from the pre-roll
canonical cashflow schedules before moving curve dates. Rate fixings exclude
coupon spread, gearing, caps and floors; overnight coupons retain each raw daily
observation, and FX resets retain their contractual orientation. Existing
exact-date observations take precedence. Missing or conflicting required
projections fail before market/date mutation. Repeated rolls preserve fixings.
