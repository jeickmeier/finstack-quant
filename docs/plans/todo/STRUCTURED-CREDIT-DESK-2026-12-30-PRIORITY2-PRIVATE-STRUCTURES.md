# Priority 2 (`S2`) · Private structures: NAV, warehouses, whole loans and SRT

30 December 2026 · **Proposed** · [Roadmap and shared contracts](STRUCTURED-CREDIT-DESK-2026-12-30.md)
· [Immediate (`S0`): Economic fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md)
· [Priority 1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md)
· [Priority 3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md)
· [Priority 4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md)

## Objective

Extend the structured-credit stack to cover institutional private-credit
structures end to end: NAV lending and CFOs/rated feeders, multi-tranche
MTM/VAE warehouses with ramp-to-takeout analysis, whole-loan pool
stratification/compression/behavioral modeling/bid-tape pricing, bespoke
synthetic securitizations (SRT/CRT), and public BCBS CRE40–CRE44 securitization
capital (`SEC-IRBA`, `SEC-SA`, `SEC-ERBA`).

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Fund/LP collateral & pacing | `FundCollateralAsset`, `FundPacingSpec` | `FundCollateralAsset`, `FundPacingSpec` | `FundCollateralAsset`, `FundPacingSpec` |
| Umbrella fund bridge | `valuations::adapters::fund_collateral_from_pmf` | `valuations.fund_collateral_from_pmf` | `valuations.fundCollateralFromPmf` |
| Multi-tranche warehouse | `FacilityTrancheSpec`, `CollateralValuationBasis`, `MarginCallSpec` | Matching snake_case structs | Matching camelCase / schema types |
| Warehouse takeout analysis | `warehouse_takeout_analysis` | `structured_credit.warehouse_takeout_analysis` | `structured_credit.warehouseTakeoutAnalysis` |
| Whole-loan tape tools | `stratify_pool`, `compress_to_rep_lines`, `price_whole_loan_tape` | `structured_credit.{stratify_pool, compress_to_rep_lines, price_whole_loan_tape}` | `structured_credit.{stratifyPool, compressToRepLines, priceWholeLoanTape}` |
| Bespoke SRT/CRT | `SyntheticSecuritization` | `SyntheticSecuritization` | `SyntheticSecuritization` |
| Basel securitization RWA | `margin::regulatory::securitization::{sec_irba_risk_weight, sec_sa_risk_weight, sec_erba_risk_weight, srt_capital_relief}` | `margin.regulatory.securitization.*` | `margin.regulatory.securitization.*` |

All names above are proposals. Inbound wire structs carry
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## S2.1 · NAV lending, LP fund collateral & CFO / rated feeder mechanics

### Gap

[`PrivateMarketsFund`](../../../finstack-quant/valuations/equity/src/private_markets_fund/types.rs)
is a standalone equity instrument that cannot sit inside `AssetPool` or
`AssetBackedFacility` and rejects combining `unrealized_nav` with projected
future realizations.

### Specification

1. **Dependency-clean collateral type in `valuations/structured-credit`:**
   Because `valuations/structured-credit` must not depend on
   `valuations/equity`, define `FundCollateralAsset` inside
   `valuations/structured-credit`:
   - Metadata: `id`, `gp_id`, `vintage_year`, `strategy`, `geography`,
     `currency`, `stale_mark_months`, `look_through_exposures: Vec<LookThroughExposure>`.
   - Balances: `opening_nav: Money`, `unfunded_commitment: Money`.
   - Pacing (`FundPacingSpec`):
     - `TakahashiAlexander { rate_of_contribution, bow_factor, life_years, yield_growth_rate }`
       generating dated capital calls, distributions and evolving NAV.
     - `ExplicitSchedule { calls, distributions, nav_path }` for caller-supplied
       cashflow projections.
   - Add an umbrella bridge `fund_collateral_from_pmf` in `valuations`
     (mirroring `sculpt_term_loan_from_real_estate` in
     [`levered.rs`](../../../finstack-quant/valuations/src/instruments/levered_real_estate/levered.rs))
     to convert a `PrivateMarketsFund` + `FundPacingSpec` into a
     `FundCollateralAsset`.
2. **NAV facility and CFO mechanics:**
   - **LTV borrowing base:** Live `debt / eligible_nav` after stale-mark
     haircuts and GP / strategy / vintage / underlying-company look-through
     concentration limits.
   - **Stepped LTV cash-sweep ladder** (reusing `S1.2` `DiversionLadder`):
     configurable bands sweeping 0% / 50% / 100% of excess distributions to
     principal paydown, plus an upper breach triggering a margin call and
     optional equity-cure window.
   - **PIK toggle (`PikToggleSpec`):** `{ spread_step_up_bp, max_ltv_for_pik, auto_when_cash_short }`
     capitalizing unpaid coupon when period distributions fall below interest
     due (bounded by `max_ltv_for_pik`).
   - **Capital-call delayed-draw tranche:** Explicitly funded to cover LP
     capital calls, integrated with `S1.4` Unfunded Exposure Account.
3. **NAV stress operations in `scenarios`:**
   - `NavDrawdownShock { pct: f64 }` (instantaneous mark haircut on `opening_nav`
     and forward NAV levels).
   - `DistributionDelayShock { months: u32 }` (shifts exit distributions later
     while extending carry and LTV breach duration).

### Worked reference pin

Fund NAV `USD 200M`, facility drawn `USD 45M` (LTV `22.5%`). Sweep ladder:
`< 20%` → `0%`; `[20%, 25%)` → `50%`; `[25%, 30%)` → `100%`; `>= 30%` → margin
call curing LTV to `25%`.

- **Distribution period:** `USD 10M` distribution received, `USD 2M` interest
  due → excess `USD 8M`. At `22.5%` LTV (`50%` sweep): `USD 4M` pays down
  facility (new balance `USD 41M`), post-distribution NAV is `USD 190M`, new
  LTV = `41 / 190 = 21.578947%`; `USD 4M` releases to LP.
- **Drawdown shock:** `-25%` NAV shock reduces NAV to `USD 150M` (LTV `30.0%`)
  → margin call cure to `25%` = `45 - 0.25 × 150 = USD 7.50M`.

## S2.2 · Multi-tranche, MTM/VAE & ramp-takeout warehouses

### Gap

[`AssetBackedFacility`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/types.rs)
synthesizes a rigid two-class deal (`FACILITY` + `RESIDUAL`), evaluates
borrowing base at par on `AssetType` wire name only
([`borrowing_base.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/borrowing_base.rs)),
omits MTM/Assigned Value/VAE margin calls, lets missing grouping metadata
escape concentration limits silently, blocks draws/reinvestment on
`InstrumentCollateral`, lacks ramp/takeout links, and is skipped by
[`scenarios/src/adapters/structured_credit.rs`](../../../finstack-quant/scenarios/src/adapters/structured_credit.rs).

### Decision needed first

Items 1 to 3 change
[VALUATIONS-STRUCTURED-CREDIT-19](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md),
which the owner accepted on 15 November 2026. Do not start them until a
decision that amends the record is approved.

| Accepted in record 19 | Proposed here |
| --- | --- |
| Item #1: one senior lender claim and a residual | Several lender tranches |
| Item #2: exact asset-class advance rule, then an authored wildcard | Advance rules chosen by rating, leverage, lien and other attributes |
| Item #3: reduce each group cap proportionally, in the authored order. Other methods need a qualified calculation and contract terms. | Exclude assets by lowest or highest advance rate |

First reconcile the current code with record 19 as it stands, starting with
`S0.0` and `S0.1`. Item 5 (scenarios) needs no new decision. Item 4's ramp on
instrument collateral is also blocked by records 08 and 10, as `S3.2` explains.

### Specification

1. **Multi-tranche (A/B) & syndicated facility stack:**
   - Support `tranches: Vec<FacilityTrancheSpec>` (Senior + Mezz A/B warehouses
     with distinct advance rates, coupons, tiered undrawn fee bands by
     utilization, **minimum utilization / make-whole fees**, upfront/exit fees,
     and breach/term-out step-up margins). Keep a concise single-tranche
     constructor for simple lines.
   - All fees settle through the waterfall per `S0.1`.
2. **Attribute-matrix advance rates & MTM / Assigned Value / VAE:**
   - Replace `AssetType`-only matching with
     `AdvanceRateRule { predicates: Vec<AssetPredicate>, rate: f64, eligibility: EligibilityRule }`
     supporting asset class, rating bucket, leverage/LTV band, lien seniority,
     fixed vs. floating, jurisdiction and BSL vs. middle-market tags.
   - Add `CollateralValuationBasis`: `Par`, `LowerOfParAndPurchase`,
     `AssignedValue { vae_triggers, use_market_price }`.
   - Add `MarginCallSpec { cure_days, max_equity_cure_pct, failure_action }` for
     MTM/VAE deficiencies (BSL CLO warehouses and CRE loan-on-loan repo).
3. **Expanded concentration scopes & deterministic excess exclusion:**
   - Extend `ConcentrationScope` with `Geography`, `Rating`, `FixedRate`,
     `Currency`, `SecondLien` and `TopNObligors { n }`.
   - Add `ExcessExclusionOrder::{ProRata, LowestAdvanceRateFirst, HighestAdvanceRateFirst}`
     and `MissingKeyPolicy::{Error, TreatAsIneligible, GroupAsUnclassified}`.
4. **Ramp-up schedule & Warehouse-to-Takeout workflow:**
   - Support `AssetRampSchedule` (dated purchases and forward-flow monthly
     additions, including on `InstrumentCollateral` per `S3.2`).
   - Add
     `warehouse_takeout_analysis(facility, target_deal, takeout_date, market, as_of)`
     returning warehouse carry, takeout proceeds net of fees, retained
     residual and warehouse equity IRR across spread shocks.
5. **Scenarios & stochastic pricing integration:**
   - Extend
     [`scenarios/src/adapters/structured_credit.rs`](../../../finstack-quant/scenarios/src/adapters/structured_credit.rs)
     to shock `AssetBackedFacility` directly (rate, spread, credit, collateral
     assumptions and NAV/MTM haircuts).

### Worked reference pin

Two eligible assets sharing one obligor:

- Asset 1 (FirstLien, BB): par `60M`, MV `98%` → assigned `58.8M`, AR `75%`.
- Asset 2 (FirstLien, B): par `40M`, MV `85%` (VAE) → assigned `34.0M`, AR `65%`.
- Total eligible assigned = `92.8M`; `50%` obligor cap = `46.4M` (excess `46.4M`).
- `LowestAdvanceRateFirst`: exclude Asset 2 (`34.0M`) + `12.4M` of Asset 1 →
  borrowing base = `46.4 × 0.75 = USD 34.80M`.
- `HighestAdvanceRateFirst`: exclude `46.4M` of Asset 1 → borrowing base =
  `12.4 × 0.75 + 34.0 × 0.65 = USD 31.40M`.

## S2.3 · Whole-loan pools: stratification, compression, behavior & bid-tape

### Gap

[`PoolAsset`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/asset.rs)
and
[`RepLine`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/config.rs)
lack borrower credit attributes (FICO, DTI, CLTV, geography, ARM terms),
dynamic curve-linked behavioral models, tape stratification/compression,
forward-flow vintage origination, and bid-tape pricing.

### Specification

1. **Loan attributes:** Optional `BorrowerProfile { credit_score, dti, ltv,
   cltv, geography, vintage, channel, original_balance }` and
   `ArmTerms { initial_fixed_months, periodic_cap_bp, periodic_floor_bp,
   lifetime_cap_bp, lifetime_floor_bp, reset_frequency }`.
2. **Stratification & deterministic rep-line compression:**
   - `stratify_pool(pool, spec) -> PoolStratification` producing 1D/2D bucket
     tables (balance, count, WAC, WAM, WALA, weighted FICO/LTV) with
     `to_table()`.
   - `compress_to_rep_lines(pool, spec) -> CompressedPoolReport` returning
     weighted `RepLine`s plus balance, WAC, WAM and WALA reconciliation deltas
     checked against caller tolerances.
3. **Behavioral prepayment & forward-flow vintages:**
   - `BehavioralPrepaySpec`: per-loan coupon vs. live forward rate + refi
     spread, burnout state, 12-month seasonality multipliers and loan-age ramp.
   - `ForwardFlowSchedule`: recurring monthly origination cohorts aging
     independently on vintage CNL and prepayment curves.
4. **Bid-tape pricing:**
   - `price_whole_loan_tape(pool, market, as_of, spec)` solving maximum bid
     price (% of UPB) for a target unlevered yield/IRR or levered ROE (coupled
     to warehouse/takeout financing), plus excess-servicing/MSR IO strip PV.

### Worked reference pin

Whole-loan pool UPB `USD 1,000,000.00`, net annual cashflows `USD 560,000.00`
(Year 1) and `USD 540,000.00` (Year 2), target annual yield `8.0%`:

- PV = `560,000 / 1.08 + 540,000 / 1.08^2 = USD 981,481.48`.
- Maximum bid price = `98.148148%` of UPB.

## S2.4 · Bespoke synthetic securitizations (SRT / CRT)

### Gap

[`CdsTranche`](../../../finstack-quant/valuations/credit/src/cds_tranche/types.rs)
only models standardized homogeneous index tranches.

### Specification

Add `SyntheticSecuritization` in `valuations/structured-credit` (reusing
`AssetPool`, `TrancheStructure` and `models::correlation` heterogeneous copula
/ per-name Monte Carlo):

- Heterogeneous reference portfolio (per-name PD/hazard curve, LGD, maturity,
  sector, notional).
- Optional replenishment period with eligibility criteria.
- **Pro-rata-to-sequential amortization triggers** (cumulative loss,
  delinquency, credit-event count, reusing `S1.3` `TriggerThreshold`).
- **Synthetic Excess Spread (SES):** `UseItOrLoseIt` (annual reset) versus
  `Trapped` (cumulative reserve).
- Collateralized CLN cash account yield and time / clean-up / regulatory call
  options.
- Release evidence: a homogeneous flat-PD/LGD pool with zero replenishment and
  no SES reproduces `CdsTranche` expected loss within Monte Carlo tolerance.

## S2.5 · Basel securitization regulatory capital (`SEC-IRBA`, `SEC-SA`, `SEC-ERBA`)

### Gap

[`margin/src/regulatory/`](../../../finstack-quant/margin/src/regulatory/mod.rs)
implements `frtb` and `sa_ccr` only; no securitization RWA engine exists.

### Specification

Implement one versioned Basel rule set at a time. Before coding, record
the framework, jurisdiction, publication and effective dates, exposure
date, approach hierarchy, pool and tranche eligibility, seniority and
required supervisory approvals. Return those inputs, rule references and
eligibility decisions with every result. Require evidence for preferential
treatment. Do not infer Basel STC eligibility from a local STS designation.
Treat jurisdiction-specific overlays as separate methodology decisions.

1. `sec_irba_risk_weight(params)` follows
   [CRE44](https://www.bis.org/committees/bcbs/basel-framework/standard/cre/44/inforce/2022-01-01/published/2019-12-15).
   Compute supervisory `p` from the applicable pool, seniority, maturity,
   capital and eligibility inputs. Validate `0 <= A < D <= 1`. Use 1250%
   when `D <= K_IRB`. For the portion above `K_IRB` use
   `a = -1 / (p * K_IRB)`, `u = D - K_IRB`, `l = max(A - K_IRB, 0)`
   and `K_SSFA = (exp(a*u) - exp(a*l)) / (a*(u-l))` with stable `expm1`
   evaluation. Weight the portions for a straddling tranche. Specify all
   zero-denominator cases in the decision before admitting them.
2. `sec_sa_risk_weight(params)` follows
   [CRE41](https://www.bis.org/committees/bcbs/basel-framework/standard/cre/41/inforce/2019-12-15/published/2019-12-15).
   For eligible ordinary securitizations use delinquency-adjusted
   `K_A = (1 - W) * K_SA + 0.5 * W` and `p = 1`, or `p = 0.5` for
   qualifying STC. Apply the prescribed attachment and detachment branches.
   Exclude unsupported pool types and incomplete delinquency inputs.
3. For both formula approaches use the ordinary 15% floor. For qualifying
   STC, apply 10% to senior tranches and 15% to non-senior tranches
   (CRE41.22 and CRE44.29). Report the pre-floor weight, applied floor
   and any separately justified cap. `sec_erba_risk_weight(params)` follows
   [CRE42](https://www.bis.org/committees/bcbs/basel-framework/standard/cre/42/inforce/2023-01-01/published/2023-01-01)
   rating eligibility, tables, maturity, thickness and seniority rules.
4. `srt_capital_relief(pre_pool, retained_tranches, sold_tranches, framework)`:
   returns pre-SRT RWA, post-SRT RWA, RWA reduction %, capital freed and
   annual cost-of-capital savings (including protection cost deduction).

   Require a documented transfer assessment and all necessary approvals
   before recognizing relief. Otherwise report unavailable relief and the
   reason. Distinguish regulatory capital from economic costs.

### Worked reference pin

`SEC-IRBA` ordinary non-STC tranche with `k_irb = 0.06`, `p = 0.50`, `A = 0.06`,
`D = 0.14`:

- `a = -1 / (0.50 × 0.06) = -33.3333333333`
- `u = 0.08`, `l = 0.0`
- `k_ssfa = (exp(-2.6666666667) - 1) / (-2.6666666667) = 0.3489437058`
- Risk weight = `max(15%, 12.5 × 0.3489437058) = 436.179632%`.

This arithmetic case isolates the formula. Also freeze complete cases
that derive `p` from pool inputs, bind both STC floors, cross `K_IRB`,
exercise equality at each boundary and reject unsupported relief. Pin
the regulatory edition and source paragraph with each external reference.

## Binding, schema and verification checklist

- Regenerate schemas and contract types via `mise run gen-write && mise run gen-check`.
- Update PyO3 wrappers, `.pyi` stub fragments, WASM exports, JS facades and
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml).
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-lint-crate -- finstack-quant-valuations`
  - `mise run rust-lint-crate -- finstack-quant-margin`
  - `mise run rust-lint-crate -- finstack-quant-scenarios`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-test-crate -- finstack-quant-margin`
  - `mise run rust-test-crate -- finstack-quant-scenarios`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
