# Priority 3 (`S3`) · Asset-class depth, multi-currency and deal hedges

30 December 2026 · **Proposed** · [Roadmap and shared contracts](STRUCTURED-CREDIT-DESK-2026-12-30.md)
· [Immediate (`S0`): Economic fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md)
· [Priority 1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md)
· [Priority 2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md)
· [Priority 4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md)

## Objective

Close the remaining on-the-run CLO, CMBS and ABS modeling gaps and unlock
multi-currency deals with full interest-rate cap/floor and cross-currency swap
hedging using instruments already built in `valuations/rates`.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Generalized deal hedges | `DealHedge::{Swap, CapFloor, XccySwap}` | `DealHedge` | `DealHedge` |
| Multi-currency FX policy | `PoolFxPolicy` | `PoolFxPolicy` | `PoolFxPolicy` |
| CLO CQTs & post-reinvest | `CollateralQualityTests`, `PostReinvestmentPolicy` | Matching snake_case structs | Matching camelCase / schema types |
| Caller-table industry diversity | `AssetPool::industry_diversity_score` | `AssetPool.industry_diversity_score` | `structured_credit.industryDiversityScore` |
| Industry diversity lookup table | `IndustryDiversityTable` | `IndustryDiversityTable` | `IndustryDiversityTable` |
| Refi / reset / endogenous call | `RefiResetSpec`, `EndogenousCallSpec` | `RefiResetSpec`, `EndogenousCallSpec` | `RefiResetSpec`, `EndogenousCallSpec` |
| CLO collateral haircut rules | `LongDatedObligationRule`, `CurrentPayRule`, `DeferringObligationRule` | Matching snake_case structs | Matching camelCase / schema types |
| CMBS property balloon / splits / defeasance | `PropertyBalloonModel`, `SplitLoanSpec`, `PrepaymentPenalty::Defeasance` | Matching snake_case structs | Matching camelCase / schema types |
| Umbrella RE balloon bridge | `valuations::adapters::property_balloon_from_re` | `valuations.property_balloon_from_re` | `valuations.propertyBalloonFromRe` |
| ABS YSOA & card curves | `YsoaSpec`, `ReserveTarget::TriggerStepped`, `RateCurveSpec` | Matching snake_case structs | Matching camelCase / schema types |

All names above are proposals. Inbound wire structs carry
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## S3.1 · Multi-currency pools, liabilities and expanded deal hedges

### Gap

[`AssetPool`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset_pool.rs),
[`TrancheStructure`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/tranches.rs)
and
[`HedgeSwap`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/hedges.rs)
strictly enforce a single deal currency, and `HedgeSwap` only wraps
`InterestRateSwap` — even though `valuations/rates` already ships `CapFloor`
([`cap_floor/types.rs`](../../../finstack-quant/valuations/rates/src/cap_floor/types.rs))
and `XccySwap`
([`xccy_swap/types.rs`](../../../finstack-quant/valuations/rates/src/xccy_swap/types.rs)).

### Specification

1. Replace `HedgeSwap` with `DealHedge` (`StructuredCredit::hedges: Vec<DealHedge>`):
   - `Swap { swap: InterestRateSwap, notional: SwapNotional, priority: SwapPriority }`
     (existing contract).
   - `CapFloor { cap_floor: CapFloor, notional: SwapNotional, premium_funding: PremiumFunding, priority: SwapPriority }`:
     settles net period payoffs into interest proceeds (essential for CRE CLOs,
     SASB CMBS, ABS and warehouses).
   - `XccySwap { swap: XccySwap, scope: XccyHedgeScope, priority: SwapPriority }`:
     supports `AssetLevel { asset_ids }` (perfect asset swaps converting
     non-base collateral flows into deal currency) and
     `LiabilityLevel { tranche_id }` (hedging foreign-currency tranches).
2. Opt-in multi-currency collateral and liabilities via `PoolFxPolicy`:
   - `AssetPool::base_currency` stays authoritative for reporting and cash
     conservation; non-base assets convert explicitly using `MarketContext`'s
     `FxMatrix` (never implicit FX).
   - Support `unhedged_fx_haircuts: IndexMap<Currency, f64>` applied inside OC
     and borrowing-base numerators for unhedged non-base buckets.
   - Foreign-currency tranches settle coupon/principal through a paired
     `LiabilityLevel` `XccySwap` or fail validation if unhedged without an
     explicit conversion policy.

### Worked reference pin

Interest-rate cap on `USD 100M` notional, strike `4.50%`, SOFR fixing `5.25%`,
90-day ACT/360:

- Period cap receipt entering waterfall interest proceeds =
  `100,000,000 × (0.0525 - 0.0450) × 90 / 360 = USD 187,500.00`.

## S3.2 · CLO CQTs, post-reinvestment trading, refi/reset & endogenous calls

### Gap

1. [`ReinvestmentCriteria`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/config.rs)
   checks only `max_price_pct` and `min_yield`.
2. Reinvestment stops hard at `reinvestment_period.end` with no
   post-reinvestment trading of unscheduled prepayments or credit-risk sales.
3. [`CallAssumption`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/call.rs)
   supports only static liquidation or single-tranche metric truncation — no
   partial refi, full reset or endogenous call inside `tranche_oas` /
   `price_stochastic`.
4. [`CoverageRules`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/coverage.rs)
   lacks long-dated, current-pay and deferring-obligation haircuts.
5. `AssetPool::instruments` rejects reinvestment and warehouse draws
   ([`asset_pool.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset_pool.rs),
   [`asset_backed_facility/types.rs`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/types.rs)).

### Specification

1. **Collateral Quality Tests (`CollateralQualityTests`):**
   - `max_warf`, `min_was_bp`, `wal_step_down_schedule: TriggerThreshold`,
     `min_diversity_score` (using the caller-configured
     `IndustryDiversityTable` in item 6), `min_warr`, `max_fixed_rate_pct`,
     `max_second_lien_pct`, `maintain_or_improve: bool`.
   - Checked before booking replacement collateral; failures either block the
     purchase (leaving cash in principal proceeds) or admit only under
     `maintain_or_improve`.
2. **Post-reinvestment trading (`PostReinvestmentPolicy`):** needs its own new
   decision, because no accepted record covers buying after the window ends.
   - Permits reinvesting `unscheduled_prepayments` and `credit_risk_sale_proceeds`
     after `reinvestment_period.end` subject to maturity-no-later-than and
     rating/WAL preservation tests.
3. **Refi, Reset & Endogenous Call:**
   - `RefiResetSpec::PartialRefi { date, repriced_tranches, refi_cost }`
     re-prices selected debt coupons post non-call while keeping junior notes
     and equity live.
   - `RefiResetSpec::FullReset { date, new_reinvestment_end, new_maturity,
     new_tranche_coupons, par_flush_to_equity, reset_cost }` extends deal life
     and resets spreads.
   - `EndogenousCallSpec::EquityNavCall { non_call_date, min_nav_over_par_pct,
     call_cost }` and `SpreadRefiCall { non_call_date, spread_tightening_bp }`
     evaluated pathwise inside `tranche_oas` (`S4.2`) and `price_stochastic` so
     OAS captures embedded call optionality.
4. **Additional CLO OC rules:**
   - `LongDatedObligationRule { haircut_pct }` (assets maturing past deal legal
     final), `CurrentPayRule` and `DeferringObligationRule` integrated into
     `S0.2`'s single-lowest-carrying-value slice valuation.
5. **Unified `InstrumentCollateral`:**
   - Preserve rating, industry, obligor, market price, purchase price and CMBS
     metadata through `InstrumentCollateral::materialize`.
   - **Blocked by accepted decisions.** Reinvestment purchases and warehouse
     draws on instrument-backed pools conflict with
     [record 10](../../decisions/financial/valuations-structured-credit/10-reinvestment-reserves-and-hedges.md)
     item #2, which keeps the restriction on generic reinvestment, and
     [record 08](../../decisions/financial/valuations-structured-credit/08-instrument-collateral.md)
     item #7. Do not build this part unless the owner first approves a decision
     that replaces both. The metadata work above does not depend on it.
6. **Industry diversity:** add `IndustryDiversityTable`: a strictly
   caller-supplied monotone concave piecewise-linear table of `(equivalent_units, score)` knots (validated:
   starts at `(0.0, 0.0)`, strictly ascending `equivalent_units`, non-decreasing
   `score`, non-increasing slopes for concavity). **Zero proprietary agency
   tables are bundled.**
7. Add
   `AssetPool::industry_diversity_score(&self, table: &IndustryDiversityTable, missing_policy: MissingMetadataPolicy) -> Result<Option<IndustryDiversityReport>>`:
   - Over positive performing assets with both `obligor_id` and `industry`,
     aggregate obligor balances `B_o`, total identified par `P`, obligor count
     `N_o` and average obligor par `B_bar = P / N_o`.
   - Compute each obligor's equivalent unit score `EU_o = min(1.0, B_o / B_bar)`.
   - Sum `EU_s = sum_{o in s} EU_o` per industry `s` in `BTreeMap` key order.
   - Linearly interpolate each `EU_s` on `table` (holding the final knot score
     above the maximum knot) and sum across industries.
   - Return `{ score, industry_scores, equivalent_units_by_industry,
     identified_par_fraction, unclassified_par_fraction }`.
   - `MissingMetadataPolicy::{ExcludeAndReport, Error}` controls assets missing
     `obligor_id` or `industry`.
8. Keep this measure separate from
   [`S0.3`](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md)'s
   `effective_obligor_count` and from
   [`G4.1`](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)'s
   PD-weighted `risk_weighted_diversity`.

### Worked reference pins for industry diversity

Synthetic illustrative caller table: `[(0.0, 0.0), (1.0, 1.0), (2.0, 1.5),
(3.0, 2.0)]`.

1. **Equal balances, concentrated industries:** 4 obligors of `25` par each
   (`B_bar = 25`, each `EU = 1.0`): Industry A has 3 obligors (`EU = 3.0`,
   score `2.0`), Industry B has 1 obligor (`EU = 1.0`, score `1.0`).
   - `industry_diversity_score = 3.000000` (versus `effective_obligor_count = 4.000000`).
2. **Unequal balances:** Industry A has `O1 = 40`, `O2 = 20`; Industry B has
   `O3 = 20`, `O4 = 20` (total `100`, `B_bar = 25`).
   - `EU(O1) = min(1, 40/25) = 1.0`, `EU(O2) = 0.8` → Industry A `EU = 1.8`,
     interpolated score `1.0 + 0.8 × 0.5 = 1.400000`.
   - `EU(O3) = 0.8`, `EU(O4) = 0.8` → Industry B `EU = 1.6`, interpolated score
     `1.0 + 0.6 × 0.5 = 1.300000`.
   - Total `industry_diversity_score = 2.700000`.

Also cover a missing industry, partial identification, one obligor with two
industries and an empty eligible population.

## S3.3 · CMBS property-linked balloons, A/B splits, rake bonds & defeasance

### Gap

[`BalloonSpec` and `SpecialServicingSpec`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/cmbs.rs)
use static probabilities decoupled from property NOI/value. A/B companion
notes, loan-specific rake bonds and defeasance are absent.

### Specification

1. **`PropertyBalloonModel` on CMBS `PoolAsset`:**
   - Fields: `noi_growth_schedule`, `exit_cap_rate`, `refi_max_ltv`,
     `refi_min_debt_yield`, `refi_min_dscr`, `refi_rate_spread_bp`,
     `selling_cost_pct`, `ara_appraisal_haircut_pct`.
   - At maturity, compute `exit_value = noi_t / exit_cap_rate` and
     `max_refi = min(refi_max_ltv * exit_value, noi_t / refi_min_debt_yield,
     dscr_cap)`. Any `shortfall = max(0, balloon - max_refi)` drives endogenous
     extension versus default/liquidation severity and dynamic ARA/ASER.
   - Add an umbrella bridge `property_balloon_from_re` in `valuations` sourcing
     `NOI - CapEx` and cap rate from `RealEstateAsset`
     ([`real_estate/types.rs`](../../../finstack-quant/valuations/equity/src/real_estate/types.rs)),
     complementing `G4.4` and `G4.5`.
2. **`SplitLoanSpec` & loan-specific rake bonds:**
   - `{ senior_a_share: f64, junior_b_balance: Money, rake_tranche_id: Option<String> }`:
     routes subordinate loan cashflows and first-loss exposure directly to the
     named rake tranche (outside the pooled stack).
3. **`PrepaymentPenalty::Defeasance`:**
   - `{ treasury_curve_id: CurveId, open_period_months: u32, defeasance_prob: f64 }`:
     replaces borrower default risk with matched risk-free scheduled P&I
     through the open period (zero post-defeasance default/loss).

### Worked reference pin

Balloon balance `USD 60M`, stressed exit NOI `USD 5.1M`, exit cap rate `8.5%`,
refi max LTV `70%`, min Debt Yield `9.0%`, selling cost `5%`:

- Exit value = `5.1 / 0.085 = USD 60.00M` (LTV `100%`, DY `8.5%`).
- Max refi proceeds = `min(0.70 × 60, 5.1 / 0.09) = min(42.0, 56.6667) = USD 42.00M`.
- Refi shortfall = `USD 18.00M` (`30.0%` of balloon).
- Net liquidation proceeds = `60.0 × (1 - 0.05) = USD 57.00M` → loss severity
  = `5.000000%`.

## S3.4 · ABS YSOA, trigger-stepped reserves & card curves

### Gap

Subvented prime auto/equipment ABS require a Yield Supplement
Overcollateralization Account (YSOA); reserves cannot step up on triggers; and
`CardPortfolioSpec` accepts only flat scalar MPR/yield/charge-off rates.

### Specification

1. **`YsoaSpec`:** `{ required_discount_rate: f64, apply_to_oc: bool }`
   computing period-by-period PV of scheduled P&I on loans with
   `coupon < required_discount_rate`, setting `ysoa_t = max(0, par_t - pv_t)`
   and `adjusted_pool_balance_t = par_t - ysoa_t` for `TargetOcSpec` and OC
   coverage tests.
2. **`ReserveTarget::TriggerStepped`:**
   `{ base: Box<ReserveTarget>, breached: Box<ReserveTarget>, trigger: StepDownTrigger }`
   (reusing `S1.3` schedules and `S1.2` conditions).
3. **`RateCurveSpec` on `CardPortfolioSpec`:** Replace scalar MPR, portfolio
   yield and charge-off fields with `RateCurveSpec::{Flat(f64), Seasonal12([f64; 12]), Vector(Vec<f64>)}`
   (validated in `[0, 1]`).

### Worked reference pin

`USD 10,000.00` 0%-APR auto loan with two annual principal payments of
`USD 5,000.00`, required YSOA discount rate `6.0%` annual:

- PV = `5,000 / 1.06 + 5,000 / 1.06^2 = USD 9,166.963332`.
- Opening YSOA = `10,000.00 - 9,166.963332 = USD 833.036668`.
- Adjusted pool balance = `USD 9,166.963332`.

## Binding, schema and verification checklist

- Regenerate schemas and contract types via `mise run gen-write && mise run gen-check`.
- Update PyO3 wrappers, `.pyi` stub fragments, WASM exports, JS facades and
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml).
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-lint-crate -- finstack-quant-valuations`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
