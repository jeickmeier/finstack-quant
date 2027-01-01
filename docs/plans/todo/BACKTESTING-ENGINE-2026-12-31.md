# Multi-instrument backtesting engine

31 December 2026 · **Proposed** · Implementation and qualification open

Architectural specification and phased implementation plan for a simple,
deterministic, multi-asset backtesting engine that fits `finstack-quant`'s
existing pricing, cashflow, scenario, margin, and portfolio crates while
leaving a clean, low-friction migration path to
[NautilusTrader](https://nautilustrader.io/) when intraday or live-execution
complexity is required.

Cross-references:

- Workspace crate map and dependency direction: [`ARCHITECTURE.md`](../../../ARCHITECTURE.md)
- Master execution order: [`MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md`](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)
- Monetary, FX, rounding, and determinism contracts: [`INVARIANTS.md`](../../../INVARIANTS.md)
- Companion return-panel simulator & PM attribution plan:
  [`PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md`](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md)
- Test methodology contract:
  [`ADR 0039`](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code)

---

## Objective and design philosophy

Combine two proven, minimal designs:

1. **Classic synchronous event-driven bar loop** (Zipline / Backtrader /
   QuantStart lineage): four explicit stages per dated snapshot — settle &
   mark, evaluate risk/stress, decide declarative intents, execute fills — on a
   single deterministic clock with clean seams between **Data**, **Strategy**,
   **Execution**, and **Ledger**.
2. **`bt`-style composable strategy pipeline**: a sequential stack of small,
   reusable steps (`Trigger → Roll → Select → Size → Gate → Rebalance`)
   operating on a per-step scratchpad where any step can short-circuit the rest
   of the stack, plus hierarchical multi-strategy allocation mapped onto
   `Portfolio`'s existing `Book` tree.

Unlike equity-only backtesters, `finstack-quant`'s market state at date `t` is
a full **`MarketContext`** (curves, vol surfaces, hazard curves, FX matrix,
spots, fixings), and instruments are contractual and stateful over time (bonds
pay coupons and mature, options expire/exercise, swaps reset and roll, CDS
accrue, futures settle variation margin). Strategies routinely trade **risk
metrics and stress tests**, not just price momentum.

### Explicit non-goals

The following are deliberately out of scope and define the exact boundary where
a user should graduate to NautilusTrader (see
[Migration pathway to NautilusTrader](#migration-pathway-to-nautilustrader)):

- No async message bus or actor runtime
- No nanosecond tick replay or L2/L3 order-book matching engine
- No venue-specific order-state machine, partial-fill queues, or smart order
  routing
- No live broker/exchange connectivity or real-time market-data adapters

---

## Crate placement and reuse map

**Engine decided on 1 January 2027.** This engine replaces the earlier proposal
to run NautilusTrader itself as the backtest engine. That proposal is closed.

The [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) puts `BT0` in
Wave 2, `BT1` for the approved subset in Wave 3, and `BT2` then `BT3` in Wave 4.
Optimizer sizing in `BT2` requires `PM1.1` and `PM1.2`.

Propose a new top-level crate **`finstack-quant/backtest`** (package
`finstack-quant-backtest`), re-exported as `finstack_quant::backtest`, Python
`finstack_quant.backtest`, and WASM `finstack.backtest`.

It sits at the top of the workspace DAG and depends on `portfolio`,
`scenarios`, `valuations`, `analytics`, `margin`, `models`, `features`,
`cashflows`, and `core`. Placing it outside `portfolio` avoids inflating
`portfolio` further and keeps `portfolio` free of dependencies on `analytics`
and `features`. No dependency cycles are introduced. The owner decides the
placement in step 1 of the [review order](#methodology-review-order-record-in-financial-adr-before-coding).

All financial logic delegates to existing canonical owners:

| Backtest concern | Existing `finstack-quant` owner |
| --- | --- |
| Market timeline (`(Date, MarketContext)`) | [`portfolio/src/replay.rs`](../../../finstack-quant/portfolio/src/replay.rs) (`ReplayTimeline`) adapted to a new streaming `MarketFeed` trait |
| Holdings, books, tags, positions | [`portfolio/src/position.rs`](../../../finstack-quant/portfolio/src/position.rs) (`Position`, `PositionUnit`) and [`portfolio/src/book.rs`](../../../finstack-quant/portfolio/src/book.rs) (`Book`, `BookId`) |
| Valuation & selective repricing | [`portfolio/src/valuation.rs`](../../../finstack-quant/portfolio/src/valuation.rs) (`PortfolioValuation`, `PortfolioValuationOptions`, `RequestedMetrics`), [`portfolio/src/evaluation/`](../../../finstack-quant/portfolio/src/evaluation), and [`portfolio/src/dependencies.rs`](../../../finstack-quant/portfolio/src/dependencies.rs) (`DependencyIndex`) |
| Scaled contractual cash settlements | [`aggregate_full_cashflows`](../../../finstack-quant/portfolio/src/cashflows.rs#L298) with the BT0 eligibility and window checks |
| In-loop stress tests & time rolls | [`portfolio/src/scenarios.rs`](../../../finstack-quant/portfolio/src/scenarios.rs) (`apply_scenario_and_revalue`, `scenario_pnl`, `ScenarioPnl`, `ScenarioPnlBatchItem`) and [`scenarios/src/lib.rs`](../../../finstack-quant/scenarios/src/lib.rs) (`ScenarioSpec`, `build_from_template`) |
| Margin & collateral constraints | [`portfolio/src/margin/mod.rs`](../../../finstack-quant/portfolio/src/margin/mod.rs) (`portfolio_margin`) |
| Weight allocation & LP/QP optimization | [`portfolio/src/allocation/engine.rs`](../../../finstack-quant/portfolio/src/allocation/engine.rs) (`allocate_weights`), [`portfolio/src/optimization/mod.rs`](../../../finstack-quant/portfolio/src/optimization/mod.rs) (`optimize`, `PortfolioOptimizationProblem`, `TradeSpec`, `rebalance`), and future `PM1.1`/`PM1.2` convex optimizers |
| Slippage & market impact | [`models/src/liquidity/mod.rs`](../../../finstack-quant/models/src/liquidity/mod.rs), [`models/src/liquidity/almgren_chriss.rs`](../../../finstack-quant/models/src/liquidity/almgren_chriss.rs) (`AlmgrenChrissModel`), and [`models/src/liquidity/kyle.rs`](../../../finstack-quant/models/src/liquidity/kyle.rs) (`KyleLambdaModel`) |
| Return linking & performance analytics | [`portfolio/src/performance.rs`](../../../finstack-quant/portfolio/src/performance.rs) (`twrr_linked`), [`analytics/src/lib.rs`](../../../finstack-quant/analytics/src/lib.rs) (`Performance`), and [`portfolio/src/attribution/`](../../../finstack-quant/portfolio/src/attribution) |
| Columnar / Arrow export | [`core/src/table.rs`](../../../finstack-quant/core/src/table.rs) (`TableEnvelope`) and [`arrow-interchange`](../../../finstack-quant/arrow-interchange) |

---

## Relationship to Phase 3 Portfolio Management plan (`PM3.1`–`PM3.3`)

This engine and the Phase 3 PM simulator
([`PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md`](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md))
are complementary layers with a strict non-overlapping boundary:

| Dimension | `portfolio::simulate_strategy` (`PM3.1`) | `finstack-quant-backtest` (`BT1`–`BT3`) |
| --- | --- | --- |
| Primary input | Dated asset **return panel** + weight matrix | Dated **`MarketContext`** snapshots + `Instrument`s |
| Instruments & lifecycle | Abstract tickers without pricing or schedules | BT0-approved subset with explicit event sources |
| Multi-currency cash | Single reporting currency return-space accounting | Native multi-currency `Decimal` `CashLedger` + explicit `FxSweepPolicy` |
| Stress testing & margin | Out of scope (return-panel only) | First-class in-loop `ScenarioSpec` stress gates/monitors & `portfolio_margin` |
| Speed & best use | Ultra-fast vectorized sweeps (`PM3.2` `capacity_curve`, equity/factor alpha research) | Multi-asset desk strategies, rates/credit/FX/options books, risk-gated rebalancing |
| Attribution and capacity | Return-panel replay with explicit factors and liquidity | Require the same supplementary inputs and compatible event timing |

### Shared contracts (zero duplication)

- **Trading costs and financing.** Reuse `models::liquidity` with `PM1.2`
  and `PM3.1`. Convert basis points once (10 bps becomes 0.0010). Specify
  execution notional, fees, participation, impact horizon and rounding.
  Use annual decimal rates with explicit accrual bases for borrow, cash
  and margin. Review fully invested sizing including costs. Freeze common
  trade and financing examples and reconcile estimates, fills and ledger.
- **Compatible results.** Share dated NAV, external flows, fills, returns
  and `TableEnvelope` views for performance. Define `NavStep` and
  `FillRecord` in `portfolio`, where `PM3.1` can also use them, and import
  them here. `PM3.2` additionally requires
  replayable inputs or a fixed trade schedule plus liquidity and costs.
  `PM3.3` requires holdings, returns, factor histories and counterfactual
  weights. Reject insufficient data for the requested analysis.
- **Optimizer reuse**: `Size::Optimize` delegates to
  `portfolio::optimization::optimize` (and `PM1.1`/`PM1.2` convex optimizers
  once implemented) rather than embedding solver logic inside `backtest`.

---

## BT0 · Eligibility, timing and settlement decisions

Proposed starting scope for review. Record eligible instrument, event
source, publication time, entitlement, settlement, balance change and
retirement rule for each case before publishing the session API.

| Case | Evidence required before admission |
| --- | --- |
| Fixed coupon and principal | Contractual dated schedule, entitled quantity, payment currency, final redemption and ex-coupon treatment |
| Spot equity | Explicit event-free interval or dated ex, record and pay events known as of each decision. [Spot schedules](../../../finstack-quant/valuations/equity/src/spot/types.rs#L444) are empty. Prevent double counting adjusted marks and dividends. |
| Floating, projected or contingent amounts | Require dated fixings or realized event evidence. Preserve [schedule meaning](../../../finstack-quant/cashflows/src/builder/schedule/types.rs#L32) before aggregation. A projection never establishes a receipt. |
| PIK, write-down, exercise, default or margin | Require a distinct lifecycle source with effective time, balance change and any separate cash leg. The cash ladder omits noncash events. |

Start BT1 with fixed cash bonds and event-free spot equity. Reject unknown
coverage, missing fixings, late or conflicting events and unsupported
instruments before changing state. Use stable event identities to prevent
duplicate posting. Freeze ledger and event histories for boundary dates,
a sale after entitlement, skipped dates, final redemption, missing opening
marks and rejected replay. Record any unfilled orders at the end of the feed.

## Two-layer architecture specification

### Layer 1 — Steppable deterministic kernel (`BacktestSession`)

Control is **inverted (pull-based)** rather than callback-based so Rust,
Python, and WASM/TypeScript strategies drive the exact same engine with zero
FFI callback re-entrancy or GIL overhead:

```text
for each snapshot in feed:
  1. state = session.advance(snapshot)
       ├── Walk dated events in order, accruing on balances held between events
       ├── Apply entitlements, settlements and retirements at their effective times
       ├── At the open fill prior NextOpen intents with opening inputs only
       ├── Apply FX policy to settlements and fills at the applicable timestamp
       └── Mark at close via portfolio::valuation (reusing DependencyIndex)
  2. stress = session.evaluate_stress(scenarios, options)   // optional / cadenced
  3. intents = decide(state, stress)                        // pure pipeline OR user code
  4. report = session.execute(intents, snapshot)
       ├── ExecutionTiming::NextOpen (default): validate & queue intents for next snapshot
       └── ExecutionTiming::SameClose (opt-in): fill, settle, apply FX and remark
  5. Record final step balances, costs and NAV
result = session.finish()                                   // once after the loop
```

#### Core kernel components

1. **`MarketFeed` trait & `MarketSnapshot`**
   - Single-method streaming trait:
     `fn next_snapshot(&mut self) -> Result<Option<MarketSnapshot>>;`
   - `MarketSnapshot` carries one date, closing `MarketContext`, dated
     liquidity inputs and distinct timestamped opening inputs for
     `NextOpen`. Supply opening marks, FX and execution quotes as required
     by the order. No decision at the open may read a closing value.
   - `ReplayTimeline` holds one closing market per date and has no opening
     prices. The adapter therefore requires opening inputs from another
     source for `NextOpen`. Reject missing data and never infer an open from
     a close. `BT0` decides who supplies opening prices for each eligible
     instrument. An instrument without a source cannot use the default.
   - Strict invariant: dates must be strictly ascending (duplicate or
     out-of-order dates return `Error::InvalidInput`).

2. **Multi-currency `Decimal` `CashLedger` (`INVARIANTS.md` §1.1)**
   - Stores balances as `IndexMap<Currency, Money>` using exact `Decimal`
     arithmetic — no intermediate `f64` round-trips for posted cash, coupons,
     dividends, trade proceeds, commissions, or financing accruals.
   - Explicit `FxSweepPolicy`:
     - `HoldNative` (default): keep every cashflow and trade settlement in its
       native currency; base-currency NAV translates balances at snapshot spot
       FX.
     - `SweepToBaseAtSpot`: emit explicit `FxConvert` events converting
       non-base cash balances into the portfolio base currency at each step's
       spot `FxMatrix` rate.
     - `FundDeficitFromBase`: only convert base currency to cover a negative
       native-currency balance.

3. **Lifecycle & cashflow settlement**
   - For eligible contractual cash, anchor `portfolio.as_of` and market
     inputs before crossing settlement. Use `aggregate_full_cashflows`
     with `cutoff = prev_date`, `include_cutoff = false` and partial
     aggregation disabled. Enforce the upper bound `payment_date <= date`
     in the backtest. Use entitled holdings and apply scaling once.
   - Split the window at changes in entitlement. Retain outstanding
     receivables after sale. Apply noncash events separately and retire
     positions only after final settlement. Specify same-time ordering,
     including openings, payments and accrued balances, in BT0.

4. **`ExecutionTiming` and `FillModel`**
   - `ExecutionTiming`:
     - `NextOpen` (proposed default) queues the intent at the close
       and sizes and fills using the following session's opening inputs.
     - `SameClose` is an explicit stylized assumption. Flag reports using
       the decision close as the execution price.
   - `FillModel`:
     - `Mid` uses the instrument value at the selected execution timestamp.
     - `FixedBps { half_spread_bps, commission_bps }` charges basis points
       on gross traded notional.
     - `QuoteSpread` fills buys at ask and sells at bid. Require an
       execution-time quote for the requested side.
     - `AlmgrenChriss`: linear half-spread plus temporary/permanent impact
       parameterized by `finstack_quant_models::liquidity::AlmgrenChrissModel`.

5. **Declarative `OrderIntent` & canonical wire records**
   - Strategies **never** mutate `Portfolio` or `CashLedger` directly. They
     only emit immutable `OrderIntent` values:
     - `AdjustQuantity { client_order_id, position_id, delta_quantity, order_type }`
     - `TargetWeight { client_order_id, position_id, target_weight, order_type }`
     - `TargetNotional { client_order_id, position_id, target_notional, order_type }`
     - `OpenInstrument { client_order_id, instrument_spec: InstrumentJson, quantity, unit, book_id, entity_id, tags, order_type }`
     - `ClosePosition { client_order_id, position_id, order_type }`
     - `HedgeMetric { client_order_id, metric: MetricId, target_value, hedge_instrument_spec: InstrumentJson }`
     - `FxConvert { client_order_id, from_currency, to_currency, amount }`
   - All inbound/outbound wire structs carry `#[serde(deny_unknown_fields)]` and
     `schemars::JsonSchema`: `CashEvent`, `LifecycleEvent`, `StressSnapshot`,
     `StepRecord`, and `BacktestResult` here, and the shared `FillRecord` and
     `NavStep` in `portfolio`.

---

### Layer 2 — `bt`-style composable strategy pipeline (`BacktestSpec`)

On top of `BacktestSession`, a declarative `BacktestSpec` drives
`run_backtest(spec, feed)` 100% inside Rust (full JSON serializability, zero
Python/JS loop overhead, identical behavior across Rust/Python/WASM).

Each step implements a single uniform contract over a mutable `StepContext`
scratchpad (candidate universe, target weights/notionals, pending intents,
latest valuation/margin/stress reports), returning `StepOutcome::Continue` or
`StepOutcome::SkipStep`:

- **`Trigger`**: `EveryStep`, `MonthlyEnd`, `QuarterlyEnd`,
  `CalendarSchedule(Vec<Date>)`, `OnDrift { max_weight_drift }`,
  `OnMetricBreach { metric, min, max }`,
  `OnStressBreach { scenario_id, max_loss_nav_pct }`.
- **`Roll`**: parametric `InstrumentRollRule` (e.g., roll maturing bonds,
  on-the-run par swaps, IMM CDS/CDX, or constant-maturity options into fresh
  contracts).
- **`Select`**: `All`, `ByTag { key, value }`, `ByBook { book_id }`,
  `WhereMetric { metric, op, threshold }`, `TopN { metric, n, direction }`.
- **`Size`**: `FixedWeights`, `EqualWeight`, `InverseVol`, `RiskBudget`,
  `Optimize { problem: PortfolioOptimizationProblem }` (and `PM1.1`/`PM1.2`
  convex problems), `HedgeMetric { metric, target }`.
- **`Gate`**:
  - `StressGate { scenarios: Vec<ScenarioSpec>, cadence, max_loss_nav_pct, action }`:
    evaluates the **candidate post-trade portfolio** using
    `portfolio::scenarios`'s `DependencyIndex` selective repricing (parallelized
    with Rayon on native targets); supports `ScaleDown`,
    `RejectRiskIncreasing`, or `TriggerHedgeOverlay`.
  - `MarginGate { max_im_nav_pct, action }`: calls `portfolio_margin`.
  - `MetricLimit { metric, min, max, action }`.
- **`Rebalance`**: translates resolved targets into `OrderIntent`s respecting
  `min_trade_threshold` and lot rounding.

Hierarchical **"strategy of strategies"** composition maps directly onto
`Portfolio`'s existing `Book` hierarchy (`BookId`): each sub-strategy owns a
book, and a parent allocation step rebalances capital weights across books.

### Performance strategy for in-loop stress testing

Naive daily stress testing (10 scenarios × 200 instruments × 2,500 days = 5M
valuations) is avoided through three mechanisms already present or trivial to
add:

1. **Cadenced evaluation**: separate `monitor_cadence` (record stressed P&L
   time series) from pre-trade gate checks (only on rebalance / triggered
   steps).
2. **Selective repricing**: reuse `portfolio::scenarios`'s `DependencyIndex` so
   each scenario only reprices instruments exposed to its shocked curves or
   surfaces.
3. **Target-aware parallelism**: evaluate independent scenarios in parallel via
   Rayon on native builds (`cfg(not(target_arch = "wasm32"))`), preserving
   deterministic output order.

---

## Migration pathway to NautilusTrader

Four explicit seams keep a strategy portable from `finstack-quant-backtest` to
NautilusTrader without rewriting domain logic:

| Seam | In `finstack-quant-backtest` | After migrating to NautilusTrader |
| --- | --- | --- |
| **1. Strategy decision** | Pure function / pipeline: `(StateView, MarketContext, Risk/Stress)` → `Vec<OrderIntent>` | Call the exact same function inside Nautilus `Strategy.on_bar()` / `on_timer()` |
| **2. Pricing, risk & stress** | Direct Rust calls to `valuations`, `portfolio::scenarios`, `portfolio::margin` | Keep calling `finstack-quant` (Python bindings or Rust crate) as the read-only pricing/risk/stress engine |
| **3. Execution & OMS** | Synchronous `FillModel` turning `OrderIntent` → `FillRecord` | Replace `session.execute(intents)` with a thin adapter mapping `OrderIntent` → Nautilus `MarketOrder` / `LimitOrder` via `self.submit_order(...)` |
| **4. Post-trade analytics** | `BacktestResult` exports canonical `NavStep`, `FillRecord`, `CashEvent` tables | Export Nautilus fills/account snapshots into the same `FillRecord` / `NavStep` schema for `analytics::Performance`. Supply factor and holdings histories for `PM3.3` |

### Boundary invariants preserving portability

1. Strategies **never** mutate `Portfolio` or `CashLedger` directly — only via
   `OrderIntent`.
2. Valuation, risk, margin, and stress helpers accept read-only
   `(&Portfolio, &MarketContext)` and never depend on `BacktestSession`.
3. `OrderIntent` and `FillRecord` remain execution-standard (client order ID,
   instrument ID, side, quantity, order type, timestamp, fill price, commission,
   slippage, currency).

---

## Phased delivery roadmap (`BT0`–`BT3`)

| Phase | Scope | Key deliverables |
| --- | --- | --- |
| **`BT0` · Eligibility** | Approve the first instrument and event matrix and the source of opening prices | Dated event sources, ownership, settlement and failure rules, fixed examples and shared PM cost conventions |
| **`BT1` · Core kernel & ledger** | Fixed cash bonds and event-free spot equity | `finstack-quant/backtest` crate; `MarketFeed` + `ReplayTimeline` adapter; `Decimal` `CashLedger` + `FxSweepPolicy`; cashflow/maturity settlement; `ExecutionTiming` (`NextOpen` / `SameClose`); `FillModel` (`Mid`, `FixedBps`); `BacktestSession` (`advance`, `evaluate_stress`, `execute`, `finish`); `FillRecord` and `NavStep` in `portfolio`; `BacktestResult` with NAV/TWRR, fills, `CashEvent`, `TableEnvelope`; Rust/Python/WASM bindings |
| **`BT2` · `bt`-style pipeline & stress gates** | Declarative strategy execution & risk gating | `BacktestSpec`, `run_backtest`, `Step` stack (`Trigger`, `Select`, `Size`, `Rebalance`); `StressGate` (with `ScaleDown` / `RejectRiskIncreasing` / `TriggerHedgeOverlay`) + cadenced stress monitoring; `MarginGate`; `MetricLimit`; JSON schemas & full binding parity |
| **`BT3` · Rolling, impact, books & Nautilus bridge** | Production multi-asset ergonomics | `InstrumentRollRule` parametric templates (bonds, par swaps, IMM CDS/CDX, constant-maturity options); `QuoteSpread` & `AlmgrenChriss` fill models; cash yield / short-borrow / VM accrual; multi-book strategy-of-strategies allocation; Python cookbook showing `OrderIntent` → NautilusTrader `Strategy` adapter |

---

## Proposed public surface

Follows the workspace triplet convention (`snake_case` Rust/Python, `camelCase`
WASM) and single params struct rule (`too_many_arguments` limit is 7).

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Run declarative backtest | `backtest::run_backtest` | `backtest.run_backtest` | `backtest.runBacktest` |
| Steppable session | `backtest::BacktestSession` | `backtest.BacktestSession` | `backtest.BacktestSession` |
| Backtest specification | `backtest::BacktestSpec` | `backtest.BacktestSpec` | `BacktestSpec` (TS type) |
| Order intent wire type | `backtest::OrderIntent` | `backtest.OrderIntent` | `OrderIntent` (TS type) |
| Fill record wire type | `portfolio::FillRecord` | `portfolio.FillRecord` | `FillRecord` (TS type) |
| Backtest result | `backtest::BacktestResult` | `backtest.BacktestResult` | `backtest.BacktestResult` |
| Market snapshot feed | `backtest::MarketFeed` / `MarketSnapshot` | `backtest.MarketSnapshot` | `MarketSnapshot` (TS type) |
| Result table exits | `to_table()` | `to_table()`, `to_arrow()`, `to_pandas()`, `to_polars()` | `toTable()` |

---

## Worked reference pins

All pins follow [`ADR 0039`](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code):
explicit inputs, production code only, exact independently derived outputs.

### Pin 1 — Single coupon-paying bond with cash settlement and bps cost

- Opening state (`t0 = 2026-01-02`): `CashLedger = {USD: 1,000,000.00}`, zero
  positions, `FxSweepPolicy::HoldNative`, `ExecutionTiming::SameClose`,
  `FillModel::FixedBps { half_spread_bps: 10.0, commission_bps: 0.0 }`.
- At `t0`, execute `OpenInstrument` for 1 bond lot valued at
  `USD 100,000.00`:
  - Execution cost = `100,000.00 × 0.0010 = USD 100.00`.
  - Cash outflow = `USD 100,100.00` → post-trade cash = `USD 899,900.00`.
  - Post-trade total NAV = `899,900.00 + 100,000.00 = USD 999,900.00`.
- At `t1 = 2026-07-02`, bond pays contractual coupon `USD 2,500.00` (in
  `(t0, t1]`), post-coupon dirty mark = `USD 100,200.00`, zero trades, zero cash
  yield:
  - Ending cash = `899,900.00 + 2,500.00 = USD 902,400.00` (exact `Decimal`).
  - Ending total NAV = `902,400.00 + 100,200.00 = USD 1,002,600.00`.
  - Inception-to-date P&L = `+2,600.00` (`+200.00` MTM `+2,500.00` coupon
    `-100.00` cost); inception-to-date net return = `0.002600`.
  - Step `t0 → t1` net return (from post-trade `999,900.00`) =
    `2,700.00 / 999,900.00 = 0.002700270027...`.

### Pin 2 — Anti-lookahead execution timing (`NextOpen` vs. `SameClose`)

- At `t0` register tradable `EQ_A` with zero shares and USD 100,000
  cash. Costs are zero. The `t0` close is 100, the `t1` open and close
  are both 125 and the `t2` close is 150.
- Submit `TargetWeight { client_order_id: "A1", position_id: "EQ_A", target_weight: 1.0, order_type: Market }`
  at the `t0` close. Allow registered flat instruments. Reject unknown IDs.
- Add a second case where `t1` opens at 125 and closes at 130. The queued
  order still buys 800 shares and closes at USD 104,000 NAV. Missing
  opening data must fail with no fill. The original path follows.
- **`NextOpen` (default):**
  - `t0`: 0 shares, cash `USD 100,000.00`, NAV `USD 100,000.00`.
  - `t1`: fills at `125.00` → buys `800` shares (`USD 100,000.00`), cash `0.00`,
    NAV `USD 100,000.00` (`0.00%` of the `t0 → t1` move captured).
  - `t2`: `800 × 150.00 = USD 120,000.00` (`+20.00%` total return).
- **`SameClose`:**
  - `t0`: fills at `100.00` → buys `1,000` shares (`USD 100,000.00`), cash
    `0.00`, NAV `USD 100,000.00`.
  - `t1`: `1,000 × 125.00 = USD 125,000.00` (`+25.00%`).
  - `t2`: `1,000 × 150.00 = USD 150,000.00` (`+50.00%` total return).

### Pin 3 — Pre-trade `StressGate` deterministic `ScaleDown`

- Opening state: `CashLedger = {USD: 1,000,000.00}`, zero positions, zero cost.
- Candidate trade opens a linear rate-sensitive position of `USD 1,000,000.00`
  whose `+100 bp` parallel `ScenarioSpec` (`rates_up_100`) produces
  `ScenarioPnl.total = -USD 80,000.00` (`-8.00%` of NAV).
- Gate: `max_loss_nav_pct = 0.05` (`-USD 50,000.00` cap),
  `action = ScaleDown`.
- Resulting scale factor = `50,000.00 / 80,000.00 = 0.625000`.
- Executed position notional = `USD 625,000.00`, remaining cash =
  `USD 375,000.00`, post-gate stressed loss = `-USD 50,000.00` (for nonlinear
  instruments, the gate re-evaluates the scaled candidate and tightens the scale
  factor if residual loss still exceeds the cap).

### Pin 4 — Multi-currency cash policy (`HoldNative` vs. `SweepToBaseAtSpot`)

- Base currency `USD`; opening cash `USD 100,000.00`, `EUR 0.00`.
- At `t1`, matured/ex-coupon EUR cashflow posts `EUR 1,000.00` at
  `EUR/USD = 1.10`; at `t2`, `EUR/USD = 1.20` (no further cashflows or MV).
- **`HoldNative`:**
  - `t1`: `{USD: 100,000.00, EUR: 1,000.00}`, base NAV = `USD 101,100.00`.
  - `t2`: `{USD: 100,000.00, EUR: 1,000.00}`, base NAV = `USD 101,200.00`
    (`+USD 100.00` FX translation gain).
- **`SweepToBaseAtSpot` (zero FX spread):**
  - `t1`: emits `FxConvert` (`EUR 1,000.00 → USD 1,100.00` at `1.10`); ledger
    `{USD: 101,100.00, EUR: 0.00}`, base NAV = `USD 101,100.00`.
  - `t2`: `{USD: 101,100.00, EUR: 0.00}`, base NAV = `USD 101,100.00`
    (`USD 0.00` FX translation gain).

---

## Review order, schema and verification checklist

### Methodology review order (record in financial ADR before coding)

1. Confirm crate placement (`finstack-quant/backtest`) and workspace umbrella
   export (`finstack_quant::backtest`).
2. Confirm `CashLedger` `Decimal` precision, rounding boundary, and
   `FxSweepPolicy` behavior (`INVARIANTS.md` §1.1 & §1.3).
3. Confirm cashflow window semantics `(prev_date, date]`, same-day maturity
   ordering, and non-cash lifecycle event treatment.
4. Choose the source of opening prices for each eligible instrument, then
   confirm the `ExecutionTiming::NextOpen` default. If no source covers the
   first instruments, decide whether `SameClose` is acceptable as a labelled
   assumption for `BT1`. Confirm `FillModel` cost-deduction timing and the
   `StressGate` nonlinear re-evaluation rule.
5. Confirm `OrderIntent` / `FillRecord` wire schema stability for the
   NautilusTrader adapter seam and shared table alignment with `PM3.1`–`PM3.3`.

### Schema, binding and gate checklist

- Add `finstack-quant/backtest` to root `Cargo.toml` (`members` and
  `default-members`), umbrella `finstack-quant/Cargo.toml` / `src/lib.rs`, and
  `ARCHITECTURE.md`. Add no Cargo feature for it. The
  [feature-flag plan](FEATURE-FLAGS-2026-12-31.md) is parked.
- Register the backtest wire structs in
  `finstack-quant/backtest/src/bin/gen_schemas.rs`, and `FillRecord` and
  `NavStep` in the `portfolio` generator. Then run `mise run gen-write && mise run gen-check`.
- Update [`finstack-quant-py/parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers / `.pyi` stubs, and WASM exports / JS facade in the same slice.
- Scoped verification during implementation:
  - `mise run rust-lint-crate -- finstack-quant-backtest`
  - `mise run rust-test-crate -- finstack-quant-backtest`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
- Pre-PR full gate: `mise run all`.
