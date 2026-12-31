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
- Assembly-boundary feature gating: [`FEATURE-FLAGS-2026-12-31.md`](FEATURE-FLAGS-2026-12-31.md)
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

In the [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md), **`BT1`**
runs in **Wave 2** (after `FEATURE-FLAGS` sets assembly-boundary gating rules),
and **`BT2` → `BT3`** run in **Wave 3** once `PM1.1`/`PM1.2` convex optimizers
are available for `Size::Optimize`.

Propose a new top-level crate **`finstack-quant/backtest`** (package
`finstack-quant-backtest`), re-exported as `finstack_quant::backtest`, Python
`finstack_quant.backtest`, and WASM `finstack.backtest`.

It sits at the top of the workspace DAG and depends on `portfolio`,
`scenarios`, `valuations`, `analytics`, `margin`, `models`, `features`,
`cashflows`, and `core`. Placing it outside `portfolio` avoids inflating
`portfolio` further and keeps `portfolio` free of dependencies on `analytics`
and `features`. No dependency cycles are introduced.

All financial logic delegates to existing canonical owners:

| Backtest concern | Existing `finstack-quant` owner |
| --- | --- |
| Market timeline (`(Date, MarketContext)`) | [`portfolio/src/replay.rs`](../../../finstack-quant/portfolio/src/replay.rs) (`ReplayTimeline`) adapted to a new streaming `MarketFeed` trait |
| Holdings, books, tags, positions | [`portfolio/src/position.rs`](../../../finstack-quant/portfolio/src/position.rs) (`Position`, `PositionUnit`) and [`portfolio/src/book.rs`](../../../finstack-quant/portfolio/src/book.rs) (`Book`, `BookId`) |
| Valuation & selective repricing | [`portfolio/src/valuation.rs`](../../../finstack-quant/portfolio/src/valuation.rs) (`PortfolioValuation`, `PortfolioValuationOptions`, `RequestedMetrics`), [`portfolio/src/evaluation/`](../../../finstack-quant/portfolio/src/evaluation), and [`portfolio/src/dependencies.rs`](../../../finstack-quant/portfolio/src/dependencies.rs) (`DependencyIndex`) |
| Contractual coupons, dividends, maturities | [`portfolio/src/cashflows.rs`](../../../finstack-quant/portfolio/src/cashflows.rs) (`aggregate_full_cashflows`) |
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
| Instruments & lifecycle | Abstract asset tickers; no pricing or cashflow schedules | Full `valuations` universe; coupons, dividends, maturities, rolls, expiry |
| Multi-currency cash | Single reporting currency return-space accounting | Native multi-currency `Decimal` `CashLedger` + explicit `FxSweepPolicy` |
| Stress testing & margin | Out of scope (return-panel only) | First-class in-loop `ScenarioSpec` stress gates/monitors & `portfolio_margin` |
| Speed & best use | Ultra-fast vectorized sweeps (`PM3.2` `capacity_curve`, equity/factor alpha research) | Multi-asset desk strategies, rates/credit/FX/options books, risk-gated rebalancing |
| PM skill attribution | Feeds `PM3.3` (`attribute_pm_skill`) directly | Emits compatible NAV/return/blotter tables consumable by `analytics::Performance`, `PM3.2`, and `PM3.3` |

### Shared contracts (zero duplication)

- **Cost and financing schedule semantics**: both engines use the same decimal
  conventions (`0.0010` = 10 bps half-spread, `AlmgrenChrissModel` impact
  parameters, annualized decimal short-borrow fee, cash yield, and margin
  financing spread).
- **Compatible result tables**: `BacktestResult` exposes `NavStep`,
  `FillRecord`, and `TableEnvelope` views aligned with
  `StrategySimulationResult` so `analytics::Performance`,
  `portfolio::performance::twrr_linked`, `PM3.2` (`capacity_curve`), and
  `PM3.3` (`attribute_pm_skill`) work uniformly on outputs from either engine.
- **Optimizer reuse**: `Size::Optimize` delegates to
  `portfolio::optimization::optimize` (and `PM1.1`/`PM1.2` convex optimizers
  once implemented) rather than embedding solver logic inside `backtest`.

---

## Two-layer architecture specification

### Layer 1 — Steppable deterministic kernel (`BacktestSession`)

Control is **inverted (pull-based)** rather than callback-based so Rust,
Python, and WASM/TypeScript strategies drive the exact same engine with zero
FFI callback re-entrancy or GIL overhead:

```text
for each snapshot in feed:
  1. state = session.advance(snapshot)
       ├── Settle contractual cashflows in (prev_date, date] -> Decimal CashLedger
       ├── Retire matured / expired instruments -> LifecycleEvent[]
       ├── Accrue cash interest / short borrow / financing / optional VM
       ├── Apply FxSweepPolicy (HoldNative | SweepToBaseAtSpot | FundDeficitFromBase)
       ├── Fill any queued NextOpen intents from prior step using current snapshot
       └── Mark portfolio via portfolio::valuation (reusing DependencyIndex)
  2. stress = session.evaluate_stress(scenarios, options)   // optional / cadenced
  3. intents = decide(state, stress)                        // pure pipeline OR user code
  4. report = session.execute(intents, snapshot)
       ├── ExecutionTiming::NextOpen (default): validate & queue intents for next snapshot
       └── ExecutionTiming::SameClose (opt-in): fill now via FillModel & update ledger
  5. result = session.finish()                              // NAV/TWRR, blotter, analytics
```

#### Core kernel components

1. **`MarketFeed` trait & `MarketSnapshot`**
   - Single-method streaming trait:
     `fn next_snapshot(&mut self) -> Result<Option<MarketSnapshot>>;`
   - `MarketSnapshot` carries `date: Date`, `market: MarketContext`, and
     optional `execution_quotes: IndexMap<String, ExecutionQuote>` (bid/ask or
     observed print overrides) and `liquidity: IndexMap<String, AssetLiquidity>`
     (ADV, realized vol, borrow rate).
   - Built-in adapter over `ReplayTimeline` so existing in-memory histories
     work out of the box without forcing multi-year multi-curve histories into
     RAM simultaneously.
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
   - On `advance(snapshot)`, calls `aggregate_full_cashflows` for the open-closed
     window `(prev_date, date]` and posts cash-settlement events to `CashLedger`
     (non-cash events such as PIK capitalization or default write-downs are
     recorded as `LifecycleEvent`s, not cash postings).
   - Instruments whose maturity/expiry falls on or before `date` are retired
     from `Portfolio` after their final settlement cashflows post, emitting
     `LifecycleEvent::Matured` or `LifecycleEvent::Expired`.

4. **`ExecutionTiming` and `FillModel`**
   - `ExecutionTiming`:
     - `NextOpen` (default): prevents lookahead by queueing intents emitted on
       `t` and executing them against snapshot `t+1`'s market data.
     - `SameClose`: explicit opt-in filling intents immediately against
       snapshot `t` (useful for stylized end-of-day rebalancing studies).
   - `FillModel`:
     - `Mid`: fill at `instrument.value(market, date)` with zero slippage.
     - `FixedBps { half_spread_bps, commission_bps }`: linear cost in decimal
       bps of gross traded notional.
     - `QuoteSpread`: fill buy/sell orders at ask/bid from
       `MarketSnapshot::execution_quotes`, falling back explicitly (or erroring)
       per policy when quotes are missing.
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
     `schemars::JsonSchema`: `FillRecord`, `CashEvent`, `LifecycleEvent`,
     `StressSnapshot`, `StepRecord`, and `BacktestResult`.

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
| **4. Post-trade analytics** | `BacktestResult` exports canonical `NavStep`, `FillRecord`, `CashEvent` tables | Export Nautilus fills/account snapshots into the same `FillRecord` / `NavStep` schema to reuse `analytics::Performance`, attribution, and `PM3.3` |

### Boundary invariants preserving portability

1. Strategies **never** mutate `Portfolio` or `CashLedger` directly — only via
   `OrderIntent`.
2. Valuation, risk, margin, and stress helpers accept read-only
   `(&Portfolio, &MarketContext)` and never depend on `BacktestSession`.
3. `OrderIntent` and `FillRecord` remain execution-standard (client order ID,
   instrument ID, side, quantity, order type, timestamp, fill price, commission,
   slippage, currency).

---

## Phased delivery roadmap (`BT1`–`BT3`)

| Phase | Scope | Key deliverables |
| --- | --- | --- |
| **`BT1` · Core kernel & ledger** | Minimal end-to-end multi-instrument backtest | `finstack-quant/backtest` crate; `MarketFeed` + `ReplayTimeline` adapter; `Decimal` `CashLedger` + `FxSweepPolicy`; cashflow/maturity settlement; `ExecutionTiming` (`NextOpen` / `SameClose`); `FillModel` (`Mid`, `FixedBps`); `BacktestSession` (`advance`, `evaluate_stress`, `execute`, `finish`); `BacktestResult` with NAV/TWRR, `FillRecord`, `CashEvent`, `TableEnvelope`; Rust/Python/WASM bindings |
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
| Fill record wire type | `backtest::FillRecord` | `backtest.FillRecord` | `FillRecord` (TS type) |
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

- Opening state (`t0`): `CashLedger = {USD: 100,000.00}`, zero positions, zero
  costs. Equity `EQ_A` spot = `100.00` (`t0`), `125.00` (`t1`), `150.00` (`t2`).
- Signal emitted at `t0`: `TargetWeight { weight: 1.0 }` on `EQ_A`.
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
4. Confirm `ExecutionTiming::NextOpen` default, `FillModel` cost-deduction
   timing, and `StressGate` nonlinear re-evaluation rule.
5. Confirm `OrderIntent` / `FillRecord` wire schema stability for the
   NautilusTrader adapter seam and shared table alignment with `PM3.1`–`PM3.3`.

### Schema, binding and gate checklist

- Add `finstack-quant/backtest` to root `Cargo.toml` (`members` and
  `default-members`), umbrella `finstack-quant/Cargo.toml` / `src/lib.rs`, and
  `ARCHITECTURE.md`, gated under the assembly-boundary Cargo features from
  [`FEATURE-FLAGS-2026-12-31.md`](FEATURE-FLAGS-2026-12-31.md) without adding
  features to leaf domain crates.
- Register all new wire structs in `finstack-quant/backtest/src/bin/gen_schemas.rs`;
  run `mise run gen-write && mise run gen-check`.
- Update [`finstack-quant-py/parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers / `.pyi` stubs, and WASM exports / JS facade in the same slice.
- Scoped verification during implementation:
  - `mise run rust-lint-crate -- finstack-quant-backtest`
  - `mise run rust-test-crate -- finstack-quant-backtest`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
- Pre-PR full gate: `mise run all`.
