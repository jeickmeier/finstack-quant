# Priority 4 (`S4`) · Desk workflows: sizing, yield matrix and look-through risk

30 December 2026 · **Proposed** · [Roadmap and shared contracts](STRUCTURED-CREDIT-DESK-2026-12-30.md)
· [Immediate (`S0`): Economic fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md)
· [Priority 1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md)
· [Priority 2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md)
· [Priority 3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md)

## Objective

Equip structuring and secondary-trading desks with fast, deterministic daily
workflows: capital-structure sizing and arbitrage optimization, a parallel
single-pass multi-tranche yield matrix with spread-to-price quoting,
generalized stress-curve breakevens, shared-deal portfolio valuation with
cross-book look-through Jump-to-Default (JTD), and seasoned trustee-report
reconciliation.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Capital structure sizing | `size_capital_structure` | `structured_credit.size_capital_structure` | `structured_credit.sizeCapitalStructure` |
| Multi-tranche yield matrix | `deal_scenario_matrix` | `structured_credit.deal_scenario_matrix` | `structured_credit.dealScenarioMatrix` |
| Spread-to-price quoting | `tranche_price_from_{z_spread, dm, yield}` | Matching snake_case functions | `structured_credit.tranchePriceFrom{ZSpread, Dm, Yield}` |
| I-spread / G-spread | `TrancheMetrics::{i_spread_bp, g_spread_bp}` | `TrancheMetrics.{i_spread_bp, g_spread_bp}` | `TrancheMetrics.{iSpreadBp, gSpreadBp}` |
| Generalized breakeven | `tranche_breakeven` | `structured_credit.tranche_breakeven` | `structured_credit.trancheBreakeven` |
| Book look-through & JTD | `portfolio::structured_lookthrough`, `portfolio::book_jtd` | `portfolio.{structured_lookthrough, book_jtd}` | `portfolio.{structuredLookthrough, bookJtd}` |
| Index basis sensitivity | `MetricId::BasisDv01` | `MetricId.BASIS_DV01` | `"basis_dv01"` |
| Trustee & tape I/O | `reconcile_trustee_snapshot`, `AssetPool::{from_table, to_table}` | Matching snake_case functions | Matching camelCase exports |

All names above are proposals. Inbound wire structs carry
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## S4.1 · Capital structure sizing and arbitrage optimizer

### Gap

No tranche-sizing or arbitrage optimizer exists in
`valuations/structured-credit` (unlike real-estate sculpting in
[`levered.rs`](../../../finstack-quant/valuations/src/instruments/levered_real_estate/levered.rs)
and static CMBS proceeds sizing in `G4.5`).

### Specification

Add
`size_capital_structure(params: &CapitalStructureSizingParams, market, as_of) -> Result<CapitalStructureSizingResult>`:

- **Inputs:** collateral `AssetPool` (optionally from `G4.3`
  `synthesize_stress_pool`), deal template/waterfall (or `S1.1` patches),
  ordered debt/equity tranche specs with target spreads/coupons, per-tranche
  constraints (`MinBreakevenMultiple`, `ZeroLossUnderStressScenarios`,
  `MinInitialOcCushion`, `TargetWalRange`) and objective
  (`MaximizeEquityIrr`, `MinimizeWacc`, `MaximizeSeniorProceeds`).
- **Solver:** Deterministic top-down bisection with optional multi-class
  refinement pass; verifies every constraint on the final sized
  `StructuredCredit` before returning (returning `Error::Validation` when
  constraints are infeasible).
- **Output:** sized `StructuredCredit`, per-tranche balances and
  attachment/detachment points, WACC, collateral WAS/WAC arbitrage spread,
  Year-1 cash-on-cash, base/stress equity IRR and MOIC, and `to_table()`.

## S4.2 · Parallel multi-tranche yield matrix, spread-to-price & parallel OAS

### Gap

[`tranche_scenario_table`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/scenario.rs)
sweeps only flat `CPR × CDR × Severity`, re-simulates the entire deal once per
tranche serially, and reports only `price`, `wal` and `writedown`.
[`tranche_oas`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/oas.rs)
runs its scenario loop serially. No direct spread-to-price inverse helpers
exist alongside the price-to-spread solvers in
[`summary.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/summary.rs)
and
[`spreads.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/spreads.rs).

### Specification

1. **`deal_scenario_matrix(deal, tranche_ids, market, as_of, grid: &TradingScenarioGrid)`:**
   - Share the bounded ordered executor with
     [PC-G4.2](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md).
     Keep trading and rating measures separate. Apply the request work
     budget before allocation and benchmark time and memory by grid size.
   - **Single-pass per cell:** Simulate each scenario cell once and extract
     metrics for every requested tranche simultaneously.
   - **Deterministic Rayon parallelism:** Gate parallel iteration with
     `#[cfg(not(target_arch = "wasm32"))]` and reduce into pre-allocated
     index-ordered vectors so `parallel ≡ serial` across native and `wasm32`.
   - **Axes:** `prepay_speeds` (CPR / PSA / ABS multipliers), `default_speeds`
     (CDR / SDA / base-curve CNL multipliers), `severities`, `recovery_lags`,
     `rate_shifts_bp`, `reinvestment_spreads_bp`, `call_assumptions`,
     `liquidation_prices_pct` (with a hard cell cap matching `scenario.rs`).
   - **Per cell × tranche outputs:** clean/dirty price, **DM, Z-spread,
     I-spread, G-spread, YTM**, WAL, payment window (`first_principal_date`,
     `last_principal_date`), principal loss %, interest shortfall, peak PIK
     balance, first OC/IC breach date, and (for equity) IRR, MOIC and
     annualized cash-on-cash. Exported via `to_table()`.
2. **Parallel `tranche_oas`:** Parallelize the path loop in
   [`oas.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/oas.rs)
   using Rayon (each path already uses its own disjoint `PhiloxRng::substream`),
   collecting into an ordered `Vec` so Monte Carlo sums stay deterministic.
3. **Direct spread-to-price quoting & I/G-spreads:**
   - Add `tranche_price_from_z_spread`, `tranche_price_from_dm` and
     `tranche_price_from_yield` returning clean and dirty settlement prices
     (% of current face) on `deal.quote_compounding`.
   - Add optional `i_spread_bp` (versus swap curve at WAL) and `g_spread_bp`
     (versus benchmark sovereign curve at WAL) on `TrancheMetrics` when
     reference curve IDs are supplied.

### Worked reference pin

Single bullet tranche cashflow `USD 105.00` at `t = 1.0` year (ACT/365F), flat
continuous zero curve `r = 4.0%` (`df = exp(-0.04)`, annual equivalent zero
rate `z_curve = exp(0.04) - 1 = 0.040810774192`), annual-compounding Z-spread
`150 bp` (`0.015`):

- `tranche_price_from_z_spread` PV = `105 / (1 + 0.040810774192 + 0.015)` =
  `USD 99.44963867`.

## S4.3 · Generalized stress-curve multiplier and multi-event breakevens

### Gap

[`tranche_breakeven_cdr`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/risk/breakeven_cdr.rs)
solves only flat `ConstantCdr` to first dollar of principal writedown.

### Specification

Add `tranche_breakeven(deal, tranche_id, market, as_of, spec: &BreakevenSpec)`:

- **`BreakevenAxis`:** `ConstantCdr`, `DefaultCurveMultiplier` (scales SDA,
  vector, cumulative-loss or timing curve by `m >= 0`), `Severity`,
  `LiquidationPricePct`, `NavDrawdownPct`.
- **`BreakevenTarget`:** `FirstPrincipalLoss`, `FirstInterestShortfallOrPik`,
  `FirstCoverageBreach { test_id }`, `TargetYield { yield_rate }`,
  `TargetIrr { irr }`.
- **Non-monotone guard:** Perform a coarse bracket scan before bisection and
  report `crossing_count` / `is_monotone` on `BreakevenResult` so turbo
  deals never disguise multiple crossings as a unique root.

## S4.4 · Shared-deal cache, cross-book look-through JTD and index basis risk

### Gap

Each
[`StructuredCreditTranche`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/tranche_view.rs)
clones the whole `StructuredCredit` deal and re-simulates independently.
[`portfolio`](../../../finstack-quant/portfolio/src/lib.rs) has no cross-book
look-through exposure or single-name JTD, and
[`metrics/register.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/register.rs)
lacks collateral-vs-liability index basis risk (e.g., 1M vs. 3M SOFR).

### Specification

1. **Shared-deal simulation cache inside `portfolio`:** Group
   `StructuredCreditTranche` positions sharing an identical deal state key per
   valuation/bump pass and execute `run_simulation` once per unique deal.
2. **Cross-book look-through & single-name JTD:**
   - `portfolio::structured_lookthrough(portfolio, market, as_of)`: aggregates
     par and tranche-delta-weighted exposures by `obligor_id`, `industry`,
     `geography`, `gp_id` and `property_id` across all `StructuredCredit`,
     `StructuredCreditTranche`, `AssetBackedFacility` and standalone
     loan/bond holdings.
   - `portfolio::book_jtd(portfolio, obligor_id, recovery_rate, market, as_of)`:
     forces the named obligor into immediate default at `recovery_rate` across
     every pool holding it, re-simulates each affected deal once, and sums
     `position_weight * (PV_defaulted - PV_base)` with per-deal attribution.
3. **Index basis sensitivity (`MetricId::BasisDv01`):** Registered curve-pair
   bump shifting one forward index curve (e.g., `SOFR-1M`) by `+1 bp` while
   holding other forward curves (`SOFR-3M`) and discount curves fixed.

### Worked reference pin

The existing `USD 5M` exposure with 30% recovery establishes a
`USD 3.50M` collateral loss only. Freeze a separate, independently
reproducible case for `book_jtd` before implementing the cache.

Proposed arithmetic control in USD millions, subject to terminal settlement
approval. Use a single remaining payment, zero discount rate, immediate
recovery, no coupons, fees or other losses, and a pool of 100 with senior
debt of 90, Class B of 8 and residual equity of 2. Apply losses to equity
first and then B. Independently fixed terminal cash amounts equal PV here.

| Claim | Holding | Base claim PV | Default claim PV | Held PV change |
| --- | ---: | ---: | ---: | ---: |
| Equity | 100% | 2.00 | 0.00 | −2.00 |
| Class B | 50% | 8.00 | 6.50 | −0.75 |

The held portfolio moves from 6.00 to 3.25, a signed JTD of −2.75.
Confirm these terms can be represented by a validated production deal.
Require a separate discounted, multi-period external case before release.
Assert returned base, shock, allocation and total fields directly. Verify
one simulation per distinct state and invalidate on changed deal, market,
cutoff, shock, model or randomness settings.

## S4.5 · Trustee-report snapshot reconciliation and loan-tape I/O

### Gap

Onboarding seasoned deals requires manually assembling `PoolAsset`,
`PoolAccounts`, `Tranche::current_balance` and `deferred_interest` without an
automated tie-out against trustee reports or Arrow loan-tape loaders.

### Specification

1. **`TrusteeSnapshot` wire contract:** cut-off date, payment date, period
   interest/principal collections, realized defaults/recoveries, per-tranche
   beginning/ending balances, pool factor, deferred interest, account balances
   and reported OC/IC ratios.
2. **`reconcile_trustee_snapshot(deal, snapshot, market, tolerances)`:**
   reports factor/balance ties, OC/IC model-vs-trustee variance (bp), and
   optionally rolls a `StructuredCredit` forward to the reconciled seasoned
   state.
3. **`AssetPool::from_table(table, schema_map)` / `to_table()`:** typed
   `TableEnvelope` ingestion and export for Python (`pandas`/`polars`/`pyarrow`)
   and WASM tape workflows, rejecting unknown required columns and currency
   mismatches.

## Binding, schema and verification checklist

- Regenerate schemas and contract types via `mise run gen-write && mise run gen-check`.
- Update PyO3 wrappers, `.pyi` stub fragments, WASM exports, JS facades and
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml).
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-test-crate -- finstack-quant-portfolio`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
