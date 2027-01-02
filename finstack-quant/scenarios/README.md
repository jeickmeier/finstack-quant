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
`scenario_pnl` / `apply_scenario_and_revalue`; the umbrella crate and both
binding crates re-export it. No cargo features.

Statement-*local* named scenario sets — scalar model overrides with no market or
instrument effects — live in `finstack-quant-statements-analytics` instead.

## Public surface

| Item | Role |
|------|------|
| `ScenarioSpec` | `id`, optional `name`/`description`, ordered `operations`, `priority`, `resolution_mode` |
| `OperationSpec` | One shock or roll; 28 variants across market, instrument, statement, and time families |
| `ScenarioEngine` | `default` / `with_config`, `apply` |
| `ExecutionContext<'a>` | `&mut MarketContext`, optional `&mut FinancialModelSpec`, optional instruments, optional calendar, `as_of` |
| `ApplicationReport` | Operation counters, `ScenarioChangeManifest`, `Warning`s, `ResultsMeta` stamp, optional `RollForwardReport` |
| `ApplicationEnvelope` | Validated output snapshot, with optional executable opening inputs |
| `RateBindingSpec` | Links stored nonactual scalar inputs to a resolved discount or index-projection interval and explicit annual quote convention |
| `compute_horizon_return` / `HorizonResult` / `horizon_breakeven` / `HorizonBreakeven` | Scenario + attribution for one instrument's decomposed total return and parallel-shift breakeven |
| `templates` | `TemplateMetadata`, `list_builtin_template_metadata`, `build_from_template`, `build_template_component` |
| `Warning`, `Error`, `Result` | Structured non-fatal warnings and the crate error type |

Supporting types at the crate root: `CurveKind` (`Discount`, `Forward`,
`ParCDS`, `Inflation`, `Commodity`), `TimeRollMode`, `TimeRollPolicy` and `TenorMatchMode` (`Exact`, `Interpolate`).
Operation fields also use types this crate does not re-export; import them from
their owning crate: `Compounding` from `finstack_quant_core::math`,
`HierarchyTarget` from `finstack_quant_core::market_data::hierarchy`,
`InstrumentType` from `finstack_quant_valuations::pricer`, and `NodeId` from
`finstack_quant_statements::types`.

`ScenarioSpec::resolution_mode` is a
`finstack_quant_core::market_data::hierarchy::ResolutionMode`
(`MostSpecificWins` by default, `Cumulative` the other variant). It is *not*
re-exported here — import it from `finstack-quant-core`.

Every hierarchy selector resolves once on the opening tree. A filter matches
the tags of one node and includes its subtree. The deepest matching ancestor
determines a candidate's specificity. `MostSpecificWins` keeps every tie at
the maximum depth per exact typed source, while `Cumulative` keeps one action
per compatible source per selector. Direct actions keep their slots.
`ApplicationReport::hierarchy_selections` records the zero-based authored
position, selector, exact source, matched path and depth, and whether the
engine retained the candidate. Only retained targets bind to the market at
execution, after any roll and previous effects.

The `adapters`, `engine`, `spec`, `horizon`, and `templates` modules are
private; public items are re-exported at the crate root, and scenario
application goes through `ScenarioEngine::apply` (or `apply_scenario`).

## Operation families

+ **Market data.** `MarketFxPct`, `EquityPricePct`, `CurveParallelBp`,
  `CurveNodeBp`, `CommodityCurveParallelPct`, `CommodityCurveNodePct`,
  `VolIndexParallelPts`, `VolIndexNodePts`, `VolSurfaceParallelPct`,
  `VolSurfaceBucketPct`, `BaseCorrParallelPts`, `BaseCorrBucketPts`.
  A base-correlation shock requires a dated, model-qualified credit index
  binding. Integer 700 bp selects 7 percent of pool notional. The report
  retains each selected knot, its native levels and the affected bindings.
+ **Instruments.** `InstrumentPricePctByType` / `ByAttr`,
  `InstrumentSpreadBpByType` / `ByAttr`, `AssetCorrelationPts`, and
  `StructuredCreditAssumptions`. `AssetCorrelationPts` takes an ordered,
  nonempty list of unique top-level deal IDs. It shifts the active stochastic
  default copula coefficient. Missing deals, deterministic-only notes and
  unsupported dependence structures fail, including on zero shifts. The `ByAttr` variants match against the
  instrument's own metadata map (`Attributes::meta`; tag sets are ignored) with
  AND semantics over exact, case-sensitive keys and values. There is no glob or
  pattern syntax, and an empty attribute map is rejected at validation — use the
  `ByType` variant with an explicit instrument-type list for a broad shock.
+ **Statements.** `StmtForecastPercent`, `StmtForecastAssign`, `RateBinding`.
+ **Hierarchy-targeted.** `HierarchyCurveParallelBp`,
  `HierarchyCommodityCurveParallelPct`, `HierarchyVolSurfaceParallelPct`, `HierarchyEquityPricePct`,
  `HierarchyBaseCorrParallelPts`.
+ **Time.** `TimeRollForward` requires a period, `apply_shocks`, `roll_mode` and
  `policy`. Use `exact_date` with YYYY-MM-DD or a positive calendar tenor
  such as `1M` with `calendar_days`, `weekends_only_modified_following`,
  `following`, `modified_following`, `preceding` or `modified_preceding`.
  The last four require a calendar. A same-date roll requires preserved
  information and no hazard requotes. An advancing roll measures elapsed
  calendar days and captures FX quotes before projecting or pricing.

## Units

+ `Pct` fields are percentage points: `5.0` means +5%.
+ `Bp` fields are additive rate basis points: 1 bp = 1e-4.
+ Commodity `Pct` shocks scale forward prices (`5.0` = +5%) and use
  `CommodityCurveParallelPct` or `CommodityCurveNodePct`.
+ Vol-index `Pts` are index points (`1.0` on 18.5 → 19.5).
+ Correlation / base-corr `Pts` are decimal correlation (`0.02` = +0.02).
+ Vol-surface shocks multiply selected annual sigma quotes by
  `(100 + pct) / 100`. A bucket's `expiries` are exact native years
  (`time:0.25`), ISO dates or unadjusted tenors (`3M`, `2025-01-31+3M`).
  Dates and tenors require the source clock. A bare tenor starts at the
  execution date, which must match that clock's origin. Supply `secondary`
  as `{"axis":"tenor","values":[5.0]}` for underlying tenor years or
  `{"axis":"strike","values":[100.0]}` for absolute strikes. Omit either
  filter to select that whole axis. An empty list selects no cells.
  The report gives each selected sigma before and after the shock. To
  check the delivered Black strike grid at matched forward moneyness,
  call `finstack_quant_models::volatility::arbitrage::check_surface`
  separately with matching forwards and a total variance tolerance.

## Execution order

`ScenarioEngine::apply` validates the spec, then runs fixed phases:

| Phase | Work |
|-------|------|
| −1 | Expand hierarchy-targeted operations into exact typed market identifiers using the opening hierarchy snapshot. Missing paths, zero matching targets, and missing or wrong-kind active targets return `Err` without partial market mutation. |
| 0 | `TimeRollForward`, if present. With `apply_shocks = false` (must be the sole operation in the scenario), the engine returns immediately after this phase. |
| 1 | Market data. `MarketBump` effects are queued in a `Vec<MarketBump>` per operation and flushed before the next operation. |
| 2 | Apply configured rate bindings to the shocked market, then inline bindings and forecast edits in authored order. Evaluate the candidate once and retain its typed result and checks. |

Each market action reads the completed state of its predecessors.
The engine flushes each action's pending bumps before it binds the next
target. Instrument and market actions share this serial order across hosts.

`validate()` enforces a nonblank `id`, at most one `TimeRollForward`, the
sole-operation rule for `apply_shocks = false`, and each operation's own
invariants. Node instructions require an explicit `match_mode`. The engine
checks all selected targets, including for zero shocks. Statement operations
require a model.

**A failed application changes nothing.** All required phases run against
private candidates. Publication includes the admitted market, date, affected
inventory and model together.

An active statement phase requires an explicit observation cutoff. In Rust
use `ScenarioEngine::with_statements`. The owned API takes
`ScenarioOptions.statements`. A full snapshot reads all observations.
A dated cutoff includes observations released on the cutoff day. Bindings
require resolved start and end dates. Each source supplies its native factors
on those dates. The output day count and compounding preserve accumulation.
Only existing nonactual observations are eligible. Assignments must match
the series' scalar or exact monetary unit. A missing target, empty selection,
unrepresentable edit or failed evaluation aborts the transaction.
`ApplicationReport.statements` separates per-period stored input effects
from evaluated cells, provenance and completed check outcomes.

## Composition

`compose_scenarios(result_id, scenarios)` uses the exact caller-supplied
nonblank ID. The stable sort places lower priorities first and keeps each
input block intact. A previously composed block retains its lowest priority.
An empty composition has priority zero. All inputs must have the same
effective `resolution_mode`. The combined instructions must also pass roll
and template validation.

## Change manifest and invalidation

`ApplicationReport.actions` keeps execution order and each authored operation
index. `user_operations` counts authored instructions. `expanded_operations`
counts active actions after hierarchy resolution. The latter equals
`changed_actions` plus `unchanged_actions`. `changed_effects` counts the
individual native changes. `operations_applied` counts emitted effects,
which may include an identity. Configured bindings have a separate ledger.

`ApplicationReport.changes` records net market targets, inventory indices,
statement nodes and any change of effective date. A canceled change can
disappear here while both actions remain in the report. An effective date
change, uncertain FX routing or unindexed volatility-index exposure requires
full repricing. `full_reprice_reason` explains the scope and
`refresh_reporting_fx` identifies reporting conversion work.

## Application snapshots and replay

The owned `apply_scenario` entry point admits a complete versioned snapshot
before returning. Archive `result.to_envelope()` as JSON in Rust, call
`result.to_json()` in Python or save the object returned by WASM
`scenarios.applyScenario`. Pass the original JSON text to
`ApplicationResult::from_json`, Python `ApplicationResult.from_json` or WASM
`scenarios.parseApplicationResult` to retain duplicate-key diagnostics.
In Rust, changes to the working market or inventory leave the archived
snapshot unchanged. An omitted inventory and an empty array are distinct.

The c2 `specification_id` identifies the authored instructions. Read it
with `spec.specification_id()` in Rust or Python, or
`scenarios.scenarioSpecSpecificationIdText(spec)` in WASM. The
`application_id` also binds the dates, final market, statement model, ordered
inventory and report. To retain the separate `replay_id` and opening inputs,
set `ScenarioOptions.replay_build_id` to the immutable deployment identity
provided by your build system. Include the binary, dependencies, features
execution settings and data editions in that identity. A mutable release
label cannot identify a specific build. Store the archive under appropriate
access controls for its market data, positions and statements.

Pass the current deployment identity from that same trusted source to
`result.replay(build_id)` in Rust or Python, or
`scenarios.applicationResultReplay(snapshot, buildId)` in WASM. A content
digest cannot authenticate a claimed build. Replay requires the same
package version, target architecture and operating system, built-in
recalibration provider and applicable calendar editions. It compares the
financial output exactly using c2, excluding only statement evaluation
time. Missing opening inputs or a build mismatch prevent replay. The
admitted snapshot remains available for inspection.

## Templates

Five stylized event-inspired stresses are embedded as JSON from
[`data/templates/`](data/templates): `gfc_2008`, `covid_2020`,
`rate_shock_2022`, `svb_2023`, `ltcm_1998`. Each carries `TemplateMetadata`
(event date, asset classes, tags, `TemplateSeverity`) and named components, so a caller
can take the whole scenario or select components by exact ID. Each has
classification `stylized_event_inspired`. Event dates and severity aid
discovery. The shocks express hypothetical scenarios without an empirical
frequency estimate or historical observation window.

`ScenarioSpec.template_lineage` records the source document digest,
canonical version, ordered component IDs, original operation offset and
effective target bindings for each selected block. Compose components
with a distinct scenario ID. A bound block must match the catalogue after
applying its identifier substitutions. Changing a shock amount invalidates
that provenance. To author different magnitudes, construct a new scenario
under its own ID.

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
        template_lineage: Vec::new(),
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

Sequential percentage price shocks compound on signed marks. Spread shocks
add in basis points to an explicit settlement Z-spread on Discounting bonds.
An empty match or an unsupported selected occurrence fails the application.
A matched composite stops descent on that branch. The report records each
selected root index, root ID, leg path and override before and after the action,
including valid zero requests. The inventory invalidation list counts roots once.
Forecast operations and rate bindings preserve actual periods. Rate-binding day
count changes the output quote basis while retaining the curve-implied
accumulation factor at the same dates.

Horizon P&L includes settlement cash. Zero or negative opening capital leaves
total, annualized and factor returns unavailable. Python accessors return
`None`. WASM accessors, JSON and Arrow use `null`. An
ACT/365F annual equivalent requires positive elapsed days and a loss of at
most 100%. Larger losses retain their full signed total return on positive
opening capital. Both hosts verify the underlying dates, marks, cash and
attribution when restoring reports, then recompute the displayed summary.

An ordinary roll conditions intensity on the original source clock. Each
explicit `policy.hazard_rolls` entry names the hazard and discount curves,
inclusive end date, integrated-hazard error tolerance and civil-date work
limit. Only elected hazards derive new horizon-date par quotes from conditional survival and calibrate a fresh replay recipe using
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
integration binary rooted at `tests/scenarios/main.rs`, which mounts one module
per subject beside the `engine/`, `hierarchy_targeting/`, `integration/`,
`shocks/` and `templates/` directories. Contract tests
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

`policy.carry` elects native inventory measurement before subsequent shocks.
An advancing measured roll needs explicit inventory. An empty array requests
zero measurements. In `time_roll.coverage`, check `status`, `requested`,
`successful` and `failed` before using `total_carry`. Only `complete` covers
all requested slots. `incomplete` gives subtotals that exclude each failed
slot from every currency. `identity` and `skipped` run no carry pricing.
Each row gives the slot and instrument ID, signed opening and closing
holder marks, detached claims included in closing value, nominal settlement
cash by currency and the first failure stage. Portfolio carry also retains
the position ID and signed multiplier. The amount in each currency combines
its nominal settlements with the mark change if it is the mark currency.
The report makes no funding, reinvestment or currency-conversion assumption.

The volatility election
`preserve` retains calibration origins. The alternative `constant_tenor`
moves clocks anchored at the opening date to the horizon before carry and
later pricing. It keeps quotes, numeric axes, day count and context fixed. `policy.fixings = "preserve"` retains
the selected opening information cutoff, release markers and series. With `"project"`, time rolls
materialize index observations whose publication date is not yet
published at `old_date` and becomes released by `new_date`
(`publication < old_date || (publication == old_date && published)` false on
opening, true at `new_date`; see `cashflows/src/fixings.rs`) from the pre-roll
instrument observation dependencies before moving curve dates. Rate fixings exclude
coupon spread, gearing, caps and floors; overnight coupons retain each raw daily
observation, and FX resets retain their contractual orientation. A crossing key with unpublished actual data fails.
Prior model observations retain their provenance. Missing or conflicting required
projections fail before market/date mutation. Repeated rolls preserve fixings.
