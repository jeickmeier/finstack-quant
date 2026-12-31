# The Credit Investor's Handbook: leveraged credit, covenant capacity and distressed analytics

31 December 2026 · **Proposed** · Implementation and qualification open ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)

Synthesizes the remaining quantitative gaps from Michael A. Gatto, *The Credit
Investor's Handbook: Leveraged Loans, High Yield Bonds, and Distressed Debt*
(Wiley Finance, 2023) across `statements`, `statements-analytics`, `econ`, and
the Python and WASM bindings.

| Slice | Specification scope | Owning crates | Handbook coverage | First deliverable |
| --- | --- | --- | --- | --- |
| C1 | Dynamic ABL borrowing base, multi-tranche refinancing and credit taxonomy | `statements` | Ch. 5, 7–10 | `StatementBorrowingBaseSpec` on `RevolverLiquiditySpec` |
| C2 | Incurrence covenant and basket capacity / leakage engine | `statements-analytics` | Ch. 12, Ch. 18 (LMEs) | `covenant_capacity` (grower, ratio debt, builder basket, drop-down leakage) |
| C3 | Liquidation floor, Chapter 11 restructuring timeline and distressed returns | `statements-analytics` | Ch. 11, 14–19, Quinn Case Study | `ValuationInput::Liquidation` and `distressed_return_analysis` |
| C4 | General transaction Sources & Uses, EBITDA add-back quality and liquidity runway | `statements-analytics` | Ch. 5, 7–9 | `transaction_sources_uses`, `ebitda_quality_report`, `liquidity_runway` |
| C5 | Recovery regression, credit-cycle dating, $K$-state regimes and PD–LGD coupling | `econ` | Ch. 2, Part Three | `fractional_response` and `beta_regression` in `econ::limited` |

All new names, defaults, tolerances and policies below are proposals. Existing
[financial decisions](../../decisions/financial/README.md) retain their
status until updated through review. Approval, implementation and independent
qualification are separate milestones; track delivery outside these dated
plans.

## Relationship to existing roadmaps

In the [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md), `C1.1`–`C1.2`
run in **Wave 2** alongside `M2.1`, while `C1.3`, `C2`–`C4`, and `C5` run in
**Wave 3** (`C5` targets post-split `econ/*` family crates after
[ECON-CRATE-SPLIT-2026-12-31.md](ECON-CRATE-SPLIT-2026-12-31.md)).

These five slices complement — and do not duplicate — the
[Mauboussin roadmap](MAUBOUSSIN-2026-12-30.md) and the
[practitioner credit roadmap](PRACTITIONER-CREDIT-2026-12-30.md). Shared
extension points align as follows:

| Companion roadmap slice | This plan | Relationship |
| --- | --- | --- |
| [`MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md`](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md) (`M2.1`) | `C1.3` | `M2.1` adds `maintenance_capex`, `growth_capex`, `stock_based_compensation` and `lease_liabilities` to `corporate.json`. `C1.3` reuses those exact item IDs and adds only credit-specific items (`restricted_cash`, `restructuring_charges`, `rent_expense`, `ebitdar`) plus `fin.*` credit coverage/leverage metrics. |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) (`G3.4`) | `C3.1`–`C3.2` | `G3.4` specifies `reorg_plan` (rights offering, backstop fee, MIP dilution, exit debt/equity split) and `recovery_waterfall_with_lme`. `C3` extends `recovery_waterfall` and composes directly with `reorg_plan` by adding `ValuationInput::Liquidation`, DIP roll-up/priming, 11 U.S.C. § 506(b) post-petition interest accrual, adequate-protection payments and multi-horizon distressed XIRR/MOIC from secondary purchase prices. |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) (`G3.5`) | `C5.1`–`C5.4` | `G3.5` specifies point-in-time `credit_cycle_diagnostics` (distressed ratio and OAS/EDL decomposition). `C5` complements it with time-series turning-point dating (`cycle_dating`), $K$-state Markov switching (`markov_switching`), `[0, 1]` fractional/ZOIB recovery regression and Frye–Jacobs / empirical PD–LGD cycle coupling. |

## Architectural boundaries and existing launchpads

Follow the [crate map](../../../ARCHITECTURE.md) and its dependency direction.
Extend existing crates rather than introducing parallel calculators or
cross-layer shortcuts.

- `statements` owns `WaterfallSpec`, `RevolverLiquiditySpec`, `EcfSweepSpec`,
  `PikToggleSpec` and `StatementProceedsSweepSpec` in
  [`waterfall_spec.rs`](../../../finstack-quant/statements/src/capital_structure/waterfall_spec.rs),
  one-to-one `RefinancingSpec` in
  [`refinancing.rs`](../../../finstack-quant/statements/src/capital_structure/refinancing.rs),
  closed-loop maintenance covenants in
  [`covenants.rs`](../../../finstack-quant/statements/src/capital_structure/covenants.rs),
  EBITDA normalization bridges in
  [`adjustments/`](../../../finstack-quant/statements/src/adjustments/),
  the standard taxonomy in
  [`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json)
  and bundled credit metrics in
  [`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json).
- `statements-analytics` owns debt-stack summaries in
  [`capital_structure.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/capital_structure.rs),
  multi-entity APR recovery waterfalls (already providing `RecoveryGroup`,
  fulcrum detection, attachment/detachment multiples and implied creation
  multiples) in
  [`recovery_waterfall.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/recovery_waterfall.rs),
  three-path downside stress and reverse leverage boundaries in
  [`downside/paths.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/downside/paths.rs),
  point-in-time covenant evaluation in
  [`verified_covenants.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/verified_covenants.rs),
  covenant ratio attribution in
  [`covenant_bridge.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/covenant_bridge.rs),
  borrower triage in
  [`watchlist.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/watchlist.rs),
  point-in-time spreads in
  [`financial_review/`](../../../finstack-quant/statements-analytics/src/analysis/financial_review/),
  LBO funding and exit bridges in
  [`lbo.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/lbo.rs),
  and `SpreadPerTurn` / `YieldPerCoverage` comps in
  [`comps/types.rs`](../../../finstack-quant/statements-analytics/src/analysis/comps/types.rs).
- `models` owns legal-entity recovery in
  [`entity_recovery.rs`](../../../finstack-quant/models/src/credit/entity_recovery.rs),
  LME structural transforms (`DropDown`, `Uptier`, `NewDebt`, `DoubleDip`) in
  [`lme_recovery.rs`](../../../finstack-quant/models/src/credit/lme_recovery.rs)
  and exchange-offer / issuer LME math in
  [`liability_management.rs`](../../../finstack-quant/models/src/credit/liability_management.rs).
- `covenants` owns `CovenantScope`, `CovenantType::Basket` and
  `SpringingCondition` in
  [`engine/types.rs`](../../../finstack-quant/covenants/src/engine/types.rs).
- `econ` owns `censored`, `count_regression` and `heckman` in
  [`limited/mod.rs`](../../../finstack-quant/econ/src/limited/mod.rs),
  trend/cycle filters (`hamilton`, `hp`, `baxter_king`, `beveridge_nelson`) in
  [`filters.rs`](../../../finstack-quant/econ/src/filters.rs),
  two-state Gaussian regime switching in
  [`switching/regime.rs`](../../../finstack-quant/econ/src/switching/regime.rs),
  discrete survival/competing risks in
  [`survival/mod.rs`](../../../finstack-quant/econ/src/survival/mod.rs)
  and ordered rating migration in
  [`migration/mod.rs`](../../../finstack-quant/econ/src/migration/mod.rs).

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Dynamic ABL borrowing base | `capital_structure::StatementBorrowingBaseSpec` | wire field on `CapitalStructureSpec` / `WaterfallSpec` | wire field on `CapitalStructureSpec` / `WaterfallSpec` |
| Multi-tranche refinancing | `capital_structure::RefinancingGroupSpec` | wire field on `CapitalStructureSpec` | wire field on `CapitalStructureSpec` |
| Covenant & basket capacity | `analysis::covenant_capacity` | `statements_analytics.covenant_capacity` | `statements_analytics.covenantCapacity` |
| Pro-forma incurrence test | `analysis::test_incurrence_action` | `statements_analytics.test_incurrence_action` | `statements_analytics.testIncurrenceAction` |
| Liquidation floor valuation | `analysis::liquidation_valuation` | `statements_analytics.liquidation_valuation` | `statements_analytics.liquidationValuation` |
| Distressed return & horizon IRR | `analysis::distressed_return_analysis` | `statements_analytics.distressed_return_analysis` | `statements_analytics.distressedReturnAnalysis` |
| General transaction S&U | `analysis::transaction_sources_uses` | `statements_analytics.transaction_sources_uses` | `statements_analytics.transactionSourcesUses` |
| EBITDA add-back quality | `analysis::ebitda_quality_report` | `statements_analytics.ebitda_quality_report` | `statements_analytics.ebitdaQualityReport` |
| Liquidity runway bridge | `analysis::liquidity_runway` | `statements_analytics.liquidity_runway` | `statements_analytics.liquidityRunway` |
| Fractional-response QMLE | `econ::fractional_response` | `econ.fractional_response` | `econ.fractionalResponse` |
| Beta / ZOIB regression | `econ::beta_regression` | `econ.beta_regression` | `econ.betaRegression` |
| Turning-point cycle dating | `econ::cycle_dating` | `econ.cycle_dating` | `econ.cycleDating` |
| $K$-state Markov switching | `econ::markov_switching` | `econ.markov_switching` | `econ.markovSwitching` |
| PD–LGD cycle coupling | `econ::pd_lgd_cycle` | `econ.pd_lgd_cycle` | `econ.pdLgdCycle` |

All names above are proposals. Every inbound wire struct carries
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## C1 · Dynamic ABL borrowing base, multi-tranche refinancing and credit taxonomy

### Objective

Close statement-level capital-structure modeling gaps needed for Step 1
(Sources & Uses), Step 3(a–c) (adjusted earnings, liquidity, debt stack) and
Step 4 (downside stress forecasting) when borrower liquidity contracts alongside
working capital or multiple tranches refinance together.

### C1.1 · `StatementBorrowingBaseSpec`

Extend [`RevolverLiquiditySpec`](../../../finstack-quant/statements/src/capital_structure/waterfall_spec.rs)
with an optional statement-driven borrowing-base definition per revolving
facility:

- `facility_id`: target revolving credit facility ID (must exist and be a
  revolver).
- `components`: non-empty list of collateral rows, each specifying `node_id`
  (balance-sheet asset node in the facility currency), `ineligible_fraction` in
  `[0, 1)`, `advance_rate` in `(0, 1]`, and optional `cap` (`Money`).
- `reserves_node`: optional non-negative reserve deduction node (rent,
  dilution, landlord waivers, or availability blocks); optional `fixed_reserves`
  (`Money`).
- Period formula:
  `borrowing_base = max(0, sum_i min(cap_i, node_i * (1 - ineligible_i) * advance_rate_i) - reserves)`
  and `effective_limit = min(commitment, borrowing_base)`.
- **Overadvance cure:** when `drawn + lc_outstanding > effective_limit`, emit a
  mandatory paydown request equal to `drawn + lc_outstanding - effective_limit`
  in the mandatory-prepayment / overadvance-cure rung, recording any unpaid
  shortfall as an arrears / cure-deficit observation. Never silently exceed the
  borrowing base.
- **Exposed `cs.*` components:** `cs.borrowing_base.<id>` and
  `cs.excess_availability.<id>` (`max(0, effective_limit - drawn - lc_outstanding)`)
  so `covenants::SpringingCondition` (springing FCCR / cash dominion) binds
  directly to live excess availability.
- **Validation & missing data:** reject mismatched currencies, blank node IDs,
  out-of-range advance rates or ineligible fractions, and same-period `cs.*`
  dependence in collateral or reserve nodes. Missing collateral cells leave
  the period borrowing base unavailable rather than assuming zero.

**Worked reference pin:**

- Commitment `USD 100.00`, AR `USD 80.00` (`ineligible = 0.10`,
  `advance_rate = 0.85` → `USD 61.20`), Inventory `USD 50.00`
  (`ineligible = 0.20`, `advance_rate = 0.50` → `USD 20.00`), reserves
  `USD 5.00`:
  - `borrowing_base = 61.20 + 20.00 - 5.00 = USD 76.20`
  - `effective_limit = min(100.00, 76.20) = USD 76.20`
- With `drawn = USD 70.00` and `lc_outstanding = USD 10.00` (total `USD 80.00`):
  - mandatory overadvance cure = `80.00 - 76.20 = USD 3.80`
  - `excess_availability = USD 0.00`

### C1.2 · `RefinancingGroupSpec`

Generalize one-to-one
[`RefinancingSpec`](../../../finstack-quant/statements/src/capital_structure/refinancing.rs)
to a many-to-many refinancing group without adding backward-compatibility
layers:

- `retires`: non-empty list of unique existing facility/bond IDs retired on the
  refinancing date (principal + contractual call/make-whole premium + accrued
  interest).
- `replacements`: ordered list of `RefinancingAllocationSpec` entries, each
  naming a replacement instrument ID, OID/issue price fraction, upfront fee
  fraction, and sizing mode (`Fixed { amount }` or `Residual { max_amount }`).
- `cash_plug`: explicit policy (`None`, `BalanceSheetCash { max_amount }`, or
  `RevolverDraw { facility_id, max_amount }`) funding any shortfall after
  replacement net proceeds.
- `gate`: optional `RefinancingGate` read at the previous period close (same
  semantics as today: failed gate leaves retired debt due and in arrears).
- Record per-retired-tranche payoffs, per-replacement issued face/net proceeds/
  fees, cash plug used, and any `uncovered` shortfall in one reconciled outcome
  struct. Reject duplicate IDs across `retires` and `replacements`, currency
  mismatches, and negative premiums/fees.

**Worked reference pin:**

- Retire TLB `USD 100.00` at 101 call (`USD 101.00`) + Notes `USD 50.00` at par
  (`USD 50.00`) → total refinancing uses = `USD 151.00`.
- Funded by New 1L `USD 120.00` fixed (`1%` OID → `USD 118.80` proceeds,
  `USD 1.20` upfront fee → `USD 117.60` net) + New 2L sized as residual up to
  `USD 40.00` max at par with zero fees:
  - New 2L issued = `151.00 - 117.60 = USD 33.40`
  - `uncovered = USD 0.00`

### C1.3 · Credit taxonomy and `fin.*` metrics

Extend [`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json)
and [`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json).
None of the items below exist in `corporate.json` today. Reuse `M2.1`'s exact
IDs (`maintenance_capex`, `growth_capex`, `stock_based_compensation`,
`lease_liabilities`) rather than introducing synonyms:

| Item ID | Statement | Kind | Normal sign | Derivation |
| --- | --- | --- | --- | --- |
| `restricted_cash` | `balance` | `stock` | `positive` | — |
| `restructuring_charges` | `income` | `flow` | `positive` | — |
| `rent_expense` | `income` | `flow` | `positive` | — |
| `ebitdar` | `income` | `flow` | `either` | `ebitda + rent_expense` |

Add to `fin_credit.json` (verifying alias uniqueness and `Taxonomy::validate`):

| Metric ID | Formula | Rollup | Notes |
| --- | --- | --- | --- |
| `fin.maintenance_capex_coverage` | `ratio(ttm(ebitda - maintenance_capex), ttm(cash_interest))` | `formula` | Credit coverage excluding discretionary growth capex |
| `fin.rent_adjusted_leverage` | `ratio(total_debt + lease_liabilities, ttm(ebitdar))` | `formula` | Lease-adjusted gross leverage in turns |
| `fin.cfads` | `ebitda - maintenance_capex - cash_taxes + change_in_working_capital` | `sum` | Cash flow available for debt service (uses statement sign convention where working-capital build is negative) |

## C2 · Incurrence covenant and basket capacity / leakage engine

### Objective

Quantify agreement-permitted debt incurrence, restricted payments and
asset-transfer leakage directly from evaluated statements — closing the gap
between Step 6 (documentation & covenants) and `lme_recovery` (Part Three LMEs).

### C2.1 · `covenant_capacity(model, results, spec)`

Add a new module under `statements-analytics/src/analysis/credit/`:

- **Debt baskets (`DebtBasketSpec`):**
  - `FixedBasket { id, amount, prior_usage }`
  - `GrowerBasket { id, fixed_floor, ebitda_fraction, prior_usage }` →
    `max(fixed_floor, ebitda_fraction * max(0, ltm_ebitda)) - prior_usage`
  - `RatioDebtBasket { id, scope, leverage_cap, fccr_floor, assumed_coupon, net_cash_offset, net_new_proceeds, prior_usage }`,
    where `scope` is `SeniorSecured | Secured | Total | Unsecured`:
    - Leverage constraint (when `leverage_cap = Some(L_max)` and
      `ltm_ebitda > 0`):
      `D_inc_lev = max(0, L_max * ltm_ebitda - current_scope_debt)` (applying
      `unrestricted_cash` offset only when `net_cash_offset == true`; never
      netting new debt proceeds unless `net_new_proceeds == true`).
    - FCCR constraint (when `fccr_floor = Some(F_min)` and
      `assumed_coupon = Some(r)` with `r > 0`):
      `D_inc_fccr = max(0, (ltm_cfads / F_min - ltm_fixed_charges) / r)`.
    - Effective ratio capacity = minimum of active constraints, or
      `unavailable` if `ltm_ebitda <= 0` or required inputs are missing.
- **Builder / Available Amount basket (`BuilderBasketSpec`):**
  - Cumulative corkscrew from `start_period` through `as_of`:
    `starter + cni_fraction * cumulative_cni_contribution + retained_ecf + equity_proceeds - prior_usage`.
  - Explicit `CniDeficitPolicy`: `FloorAtZero` (negative CNI contributes zero)
    or `OffsetOneHundredPct` (negative CNI reduces the basket at 100%, positive
    at `cni_fraction`).
- **Basket stacking and leakage (`LeakageGraphSpec`):**
  - Typed nodes across `RestrictedPayment`, `PermittedInvestment`, and
    `UnrestrictedSubTransfer` categories plus directed `reclassification_edges`
    defining permitted stacking flows.
  - Validate the stacking graph as a DAG (reject cycles) and track allocation
    by source basket ID so no shared basket is ever double-counted.
  - Emit `total_leakage_capacity` ready to bound or size `LmeStep::DropDown` in
    [`lme_recovery`](../../../finstack-quant/models/src/credit/lme_recovery.rs).
- Return `CovenantCapacityReport` with `to_table()` listing basket ID, category,
  gross capacity, prior usage, remaining capacity, binding constraint and
  availability status.

**Worked reference pin:**

- `ltm_ebitda = USD 100.00`, existing 1L debt = `USD 350.00`, unrestricted cash
  = `USD 20.00` (net basis → net 1L debt = `USD 330.00`):
  - Free-and-clear grower `max(USD 75.00, 1.0 * USD 100.00)` = `USD 100.00`.
  - Ratio 1L net leverage cap `4.5x`: `4.5 * 100.00 - 330.00 = USD 120.00`.
  - Stacked incremental 1L capacity (free-and-clear tested independently of
    ratio prong) = `USD 220.00`.
- Builder basket: `starter = USD 25.00`, `cni_fraction = 0.50`, positive CNI
  sum `USD 40.00 + USD 30.00 = USD 70.00` (contribution `USD 35.00`), prior
  usage `USD 10.00` → remaining builder capacity = `USD 50.00`.
- Stacked with `USD 30.00` general investment basket (disjoint ID) →
  `total_leakage_capacity = USD 80.00`.

### C2.2 · `test_incurrence_action(model, results, capacity_spec, action)`

- Accepts `IncurrenceAction` (`IssueDebt`, `RestrictedPayment`, or
  `AssetTransfer`) with currency-checked amount, target scope, and explicit
  basket draw order (optional auto-order: free-and-clear before ratio, or
  caller-specified order).
- Returns `IncurrenceTestResult` with `passed: bool`, pro-forma leverage/FCCR,
  exact per-basket draw breakdown, remaining headroom, and reason when
  indeterminate or rejected.

## C3 · Liquidation floor, Chapter 11 timeline and distressed returns

### Objective

Turn static point-in-time APR recovery in
[`recovery_waterfall.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/recovery_waterfall.rs)
into a complete distressed-investing engine covering the "Best Interests of
Creditors" liquidation floor, DIP priming, 11 U.S.C. § 506(b) post-petition
interest and multi-horizon emergence IRRs — composing directly with `G3.4`'s
`reorg_plan`.

### C3.1 · `liquidation_valuation(results, spec)` and `ValuationInput::Liquidation`

- Maps caller-named balance-sheet asset nodes at `period` to
  `(low, base, high)` realization fractions in `[0, 1]` (zero hardcoded agency
  or asset-class haircuts).
- Deducts explicit wind-down expenses (`wind_down_costs`) and statutory/priority
  claims (`admin_claims`, `tax_priority_claims`), floored at zero.
- Returns `LiquidationValuationReport` (`gross_book_value`,
  `gross_realizable_value`, `net_liquidation_value`, per-line `to_table()`).
- Add `ValuationInput::Liquidation { case: LiquidationCase, spec }` on
  `RecoveryWaterfallSpec` so liquidation sits directly alongside going-concern
  EV multiples inside one waterfall report.

**Worked reference pin:**

- Cash `USD 20.00 @ 100%` = `USD 20.00`, AR `USD 60.00 @ 80%` = `USD 48.00`,
  Inventory `USD 50.00 @ 50%` = `USD 25.00`, PP&E `USD 100.00 @ 30%` =
  `USD 30.00` → gross realizable value = `USD 123.00`.
- Less `wind_down_costs = USD 8.00` and `tax_priority_claims = USD 5.00` →
  `net_liquidation_value = USD 110.00`.

### C3.2 · `distressed_return_analysis(recovery_report, spec)`

- **DIP financing (`DipFacilitySpec`):** explicit `new_money`, optional
  `roll_up_from_tranche` and `roll_up_amount`, contractual `rate` (decimal),
  and `exit_fee_fraction`, primed at rank `0` ahead of pre-petition claims
  (reducing the rolled-up pre-petition tranche dollar for dollar so no claim is
  counted twice).
- **Post-petition interest (11 U.S.C. § 506(b)):** over each emergence horizon
  (dated `petition_date` → `emergence_date`), oversecured tranches accrue
  contractual/default interest capped by their collateral-value cushion above
  principal and pre-petition accrued claims; undersecured and unsecured
  tranches accrue zero post-petition interest.
- **Adequate protection:** optional dated cash payments per tranche with an
  explicit policy enum (`PrincipalReduction` vs. `RetainedCashReturn`).
- **Secondary prices & `G3.4` composition:** consumes `market_prices_pct` and
  optional `ReorgPlanSpec` (`G3.4` exit debt, rights offering, backstop fee,
  MIP dilution) to compute, per tranche × case × emergence horizon: allowed
  claim at emergence, cash + exit-debt + post-reorg-equity proceeds, MOIC, and
  annualized ACT/365F XIRR (reusing Core XIRR). Exports a long `TableEnvelope`.

**Worked reference pin:**

- Secondary purchase at `60.0%` of `USD 100.00` par (`cost = USD 60.00`), no
  interim cash, total emergence recovery `USD 84.00`:
  - `MOIC = 84.00 / 60.00 = 1.4000000000x`
  - Exact `1.5`-year exponent: `(84 / 60)^(1 / 1.5) - 1 = 0.2514649491`
    (`25.15%`)
  - Exact ACT/365F dated pin (`2026-01-01` → `2027-07-02`, `547` days):
    `(84 / 60)^(365 / 547) - 1 = 0.2517215770` (`25.17%`)

## C4 · General transaction Sources & Uses, EBITDA add-back quality and liquidity runway

### Objective

Complete Step 1 (non-LBO transactions) and Step 3(a–b) (earnings quality and
liquidity runway diagnostics) by generalizing
[`LboFunding`](../../../finstack-quant/statements-analytics/src/analysis/valuation/lbo.rs)
and extending
[`adjustments/`](../../../finstack-quant/statements/src/adjustments/).

### C4.1 · `transaction_sources_uses(model, results, spec)`

- `TransactionKind`: `Refinancing`, `DividendRecap`, `BoltOnAcquisition`,
  `RescueFinancing`, or `Buyout`.
- Reconciles explicit cash uses (retired debt payoff, accrued interest,
  call/make-whole premiums, acquisition consideration, equity distribution,
  transaction/financing fees, minimum cash build) against cash sources (new debt
  cash proceeds net of OID, revolver draws, balance-sheet cash, new equity).
  Never hides or rounds away a non-zero `funding_gap`.
- Accepts optional `ProFormaAdjustments` (acquired LTM EBITDA and capped
  run-rate synergies) and returns both pre-deal and pro-forma
  `CapitalStructureSummary` snapshots alongside `sources_uses_table()` and
  `pro_forma_cap_table()`.

**Worked reference pin:**

- Refinancing old `USD 200.00` bond at `102` call (`USD 204.00`) + `USD 4.00`
  accrued + `USD 6.00` fees → total uses = `USD 214.00`.
- New TLB `USD 180.00` face at `98` OID (`USD 176.40` cash proceeds) +
  balance-sheet cash `USD 37.60` → total sources = `USD 214.00`,
  `funding_gap = USD 0.00`, pro-forma opening debt face = `USD 180.00`.

### C4.2 · `ebitda_quality_report(results, normalization_config, spec)`

- Pairs each adjustment ID in `NormalizationConfig` with a caller-assigned
  `AdjustmentCategory`: `OneTime`, `RunRateSynergy`, `NonCash`,
  `ProFormaAcquisition`, or `Other`.
- Computes per-period and LTM add-back load (`(adjusted - reported) / reported`
  and `adjusted / reported`, unavailable when `reported <= 0`) plus category
  shares.
- Emits `recurring_non_recurring` flags whenever an `OneTime` adjustment ID is
  non-zero for `>= min_consecutive_periods` consecutive quarters.
- Optionally compares prior-period `RunRateSynergy` add-backs against realized
  subsequent margin/cost improvements over a caller-selected lookforward window
  (when actuals exist).

**Worked reference pin:**

- Reported EBITDA = `USD 80.00`, `OneTime` restructuring = `USD 12.00`
  (present for 4 consecutive quarters; threshold = `3` → flagged
  `recurring_non_recurring`), `NonCash` SBC = `USD 8.00`:
  - Adjusted EBITDA = `USD 100.00`
  - Add-back load = `20.00 / 80.00 = 0.2500` (`25.0%`, `1.25x` reported)

### C4.3 · `liquidity_runway(model, results, spec)`

- Period-by-period bridge starting from opening cash and effective revolver
  availability (consuming `cs.excess_availability.<id>` when present):
  `opening_cash`, `revolver_availability`, `operating_cash_flow`, `capex`,
  `cash_interest`, `scheduled_principal`, `other_uses`,
  `minimum_operating_cash` → `ending_liquidity`, `liquidity_cushion`
  (`ending_liquidity - minimum_operating_cash`).
- Summary metrics: `min_liquidity`, `min_liquidity_period`,
  `min_cash_breach_period`, `zero_liquidity_period` and `runway_periods`,
  exported via `to_table()`.

**Worked reference pin:**

- Opening liquidity `USD 50.00` (`USD 20.00` cash + `USD 30.00` revolver
  availability), `minimum_operating_cash = USD 10.00`, quarterly net burn
  `USD 15.00`:
  - Q1 ending `USD 35.00`, cushion `USD 25.00`
  - Q2 ending `USD 20.00`, cushion `USD 10.00`
  - Q3 ending `USD 5.00`, cushion `-USD 5.00` (`min_cash_breach_period = Q3`)
  - Q4 ending `-USD 10.00`, cushion `-USD 20.00` (`zero_liquidity_period = Q4`)

## C5 · Recovery regression, credit-cycle dating, $K$-state regimes and PD–LGD coupling

### Objective

Provide the empirical econometrics underpinning Chapter 2 (Credit Cycles) and
Part Three (distressed recovery distributions) inside `finstack-quant-econ`.

### C5.1 · `fractional_response` and `beta_regression` (`econ::limited`)

- **`fractional_response(x, y, spec)`:** Papke–Wooldridge (1996) Bernoulli
  QMLE for outcomes in the closed interval `[0, 1]`, supporting `logit` and
  `probit` links, HC0/HC1/clustered sandwich covariance, and average partial
  effects (APEs). Reject values outside `[0, 1]`.
- **`beta_regression(x, y, spec)`:** Ferrari–Cribari-Neto (2004) Beta MLE on
  `(0, 1)` with mean and precision links; optional zero-one-inflated (`zoib`)
  three-part model combining `P(y = 0)`, `P(y = 1 | y > 0)` and conditional
  Beta mean `mu` on `(0, 1)`, predicting
  `E[y | x] = p_1 + (1 - p_0 - p_1) * mu`.
- Report separation/boundary warnings explicitly and never silently clamp `0` or
  `1` into `(0, 1)` for pure Beta MLE.

**Worked reference pins:**

- Fractional logit, constant-only sample `[0.0, 0.25, 0.50, 0.75, 1.0]`
  (`mean = 0.50`): `beta_0 = 0.0000000000`, fitted mean = `0.5000000000`.
- ZOIB with `p_0 = 0.20`, `p_1 = 0.30`, conditional interior mean `mu = 0.50`:
  `E[y] = 0.30 + (1 - 0.20 - 0.30) * 0.50 = 0.5500000000`.

### C5.2 · `cycle_dating(y, spec)`

- Non-parametric Harding–Pagan (2002) / Bry–Boschan quarterly (`BBQ`) and
  monthly (`BB`) turning-point detector on complete evenly spaced series.
- Explicit parameters: `window_half_width`, `min_phase_periods` (e.g., `2` for
  quarters), `min_cycle_periods` (e.g., `5` for quarters), optional reference
  series for pairwise **concordance index** `I_xy` (fraction of periods both
  series occupy the same phase state).
- Enforce strict peak-trough alternation and output dated peaks, troughs, binary
  phase indicator, phase table (start, end, duration, amplitude, cumulative
  excess) and concordance matrix.

**Worked reference pin:**

- Triangular wave with peaks at `t = 4, 12` and troughs at `t = 0, 8, 16`:
  alternating interior peaks `[4, 12]`, trough `[8]`, expansion duration `4`,
  contraction duration `4`, self-concordance `1.000000`, negated-series
  concordance `0.000000`.

### C5.3 · `markov_switching(y, spec)`

- General $K$-state ($K \ge 2$) Gaussian Markov-switching model extending
  two-state [`switching::regime`](../../../finstack-quant/econ/src/switching/regime.rs)
  with state-specific means/variances and optional switching AR terms.
- EM estimation via Hamilton filter and Kim smoother; canonical state ordering
  (sorted ascending by state mean to avoid label switching); explicit
  `train_rows` cutoff keeping filtered probabilities strictly real-time.
- Report transition matrix `P`, implied expected phase durations
  `1 / (1 - P_kk)`, filtered and smoothed state probabilities, log-likelihood,
  and AIC/BIC.

**Worked reference pin:**

- 3-state transition diagonal `P_kk = [0.90, 0.80, 0.75]` → expected durations
  `[10.0, 5.0, 4.0]` periods.

### C5.4 · `pd_lgd_cycle(spec)`

- Supports two explicit modes:
  - **Frye–Jacobs (2012) analytical:** calibrate `k = Phi^-1(PD_base) - Phi^-1(PD_base * ELGD_base)`
    and map any stressed conditional default rate `cDR` in `(0, 1)` to
    `cLGD(cDR) = Phi(Phi^-1(cDR) - k) / cDR`.
  - **Empirical probit regression:** regress probit-transformed period-average
    `LGD_t` on probit `DR_t` and optional macro cycle factors using Core OLS,
    returning estimated correlation/sensitivity and stress-grid predictions.
- Reject non-positive/unit PDs or LGDs outside `(0, 1)` in probit transforms.

**Worked reference pin (Frye–Jacobs):**

- `PD_base = 0.02`, `ELGD_base = 0.45`:
  - `Phi^-1(0.02) = -2.0537489106`
  - `Phi^-1(0.009) = -2.3656181269`
  - `k = 0.3118692162`
- At stressed `cDR = 0.10` (`Phi^-1(0.10) = -1.2815515655`):
  - `Phi(-1.5934207818) = 0.0555329133`
  - `cLGD = 0.5553291335` (`55.53%`)

## Review order

Settle each methodology choice in its owning financial decision record before
implementing the slice:

1. **C1 — ABL & refinancing mechanics:** confirm overadvance-cure waterfall
   priority and arrears handling, multi-tranche refinancing allocation/fee
   ordering, and `corporate.json` alias uniqueness with `M2.1`.
2. **C2 — Incurrence & leakage rules:** confirm gross vs. net cash offsets,
   never netting new debt proceeds by default, `CniDeficitPolicy`, and
   DAG-validated basket stacking without double-counting.
3. **C3 — Liquidation, § 506(b) & distressed IRR:** confirm liquidation line
   hierarchy, DIP roll-up claim deduplication, collateral-cushion cap for
   post-petition interest, adequate-protection accounting and ACT/365F XIRR
   conventions.
4. **C4 — General S&U, add-backs & runway:** confirm pro-forma EBITDA/synergy
   caps, `AdjustmentCategory` labels, consecutive-period flag defaults and
   minimum-cash breach semantics.
5. **C5 — Recovery & cycle econometrics:** confirm fractional/ZOIB convergence
   and separation guards, Harding–Pagan minimum phase/cycle defaults, $K$-state
   canonical ordering with `train_rows` cutoffs, and Frye–Jacobs vs. empirical
   PD–LGD modes.

## Shared cross-cutting contracts

- **Units and signs.** Rates, spreads, margins, advance rates, ineligible
  fractions, haircuts, PDs and LGDs are decimals (`0.10` = 10%). Leverage,
  coverage and MOIC are unitless scalars (`4.5` = 4.5x). Monetary values use
  exact `Money` under the
  [money policy](../../decisions/financial/core-conventions/012-money-decimal-precision.md).
  Currencies are explicit everywhere; never default to USD.
- **Missing data.** Absent or undefined observations remain unavailable with an
  explicit status and reason. Never substitute zero or `NaN` for missing cells,
  incomplete trailing windows or out-of-domain ratios.
- **Zero embedded proprietary or market defaults.** Advance rates, liquidation
  haircuts, basket sizes, agency grids and cycle thresholds are strictly
  caller-supplied and validated on construction and deserialization.
- **Point-in-time provenance.** Statement analyses, incurrence tests,
  restructuring runs, add-back flags and `markov_switching` filtered paths
  enforce explicit `as_of` / `observed_through` / `train_rows` cutoffs
  following the
  [dated replay convention](../../decisions/financial/econ/23-forecast-replay.md).
- **Naming and parameter shape.** Rust `snake_case`, identical Python
  `snake_case` and WASM `camelCase` triplets. Entry points with more than six
  inputs take one params struct (respecting the `too_many_arguments` limit of
  7). All inbound wire structs carry `#[serde(deny_unknown_fields)]` and
  `schemars::JsonSchema`.
- **Typed results and tabular exits.** Computation entry points return typed
  structs or handles, never raw JSON strings (except paired `_json` twins).
  Tabular outputs expose `to_table()` returning `TableEnvelope` in Rust and
  `to_arrow()`, `to_pandas()`, `to_polars()` and `to_pyarrow()` in Python. WASM
  uses `crate::utils::to_js_value`, never raw `serde_wasm_bindgen::to_value`.
- **No backward-compatibility layers.** Replace superseded internal paths
  directly rather than keeping shims or silent fallbacks.

## Delivery sequence

| Slice | Scope | Depends on | Owning crate(s) | Release evidence |
| --- | --- | --- | --- | --- |
| C1.1 | `StatementBorrowingBaseSpec` + `cs.borrowing_base` / `cs.excess_availability` | Review gate 1 | `statements` | ABL pin (`USD 76.20` base, `USD 3.80` overadvance cure) |
| C1.2 | `RefinancingGroupSpec` many-to-many refinancing | Review gate 1 | `statements` | Refi pin (`USD 151.00` uses, `USD 33.40` residual 2L) |
| C1.3 | `corporate.json` + `fin_credit.json` credit items & metrics | Review gate 1, `M2.1` | `statements` | Alias uniqueness and `fin.cfads` / `ebitdar` pins |
| C2.1 | `covenant_capacity` (grower, ratio debt, builder, leakage DAG) | Review gate 2 | `statements-analytics` | `USD 220.00` 1L capacity and `USD 80.00` leakage pins |
| C2.2 | `test_incurrence_action` pro-forma tester | C2.1 | `statements-analytics` | Basket draw order, pass/fail and headroom pins |
| C3.1 | `liquidation_valuation` + `ValuationInput::Liquidation` | Review gate 3 | `statements-analytics` | Liquidation pin (`USD 123.00` gross, `USD 110.00` net) |
| C3.2 | `distressed_return_analysis` (DIP, § 506(b), `G3.4` exit XIRR) | C3.1, `G3.4` | `statements-analytics` | MOIC `1.40x`, ACT/365F IRR `25.17%` (547d) pin |
| C4.1 | `transaction_sources_uses` + pro-forma cap table | Review gate 4 | `statements-analytics` | Refi S&U pin (`USD 214.00` balanced, `USD 0.00` gap) |
| C4.2 | `ebitda_quality_report` add-back load & persistence flags | Review gate 4 | `statements-analytics` | `25.0%` add-back load and recurring flag pin |
| C4.3 | `liquidity_runway` cash/revolver burn bridge | Review gate 4, C1.1 (optional) | `statements-analytics` | Q3 min-cash breach, Q4 zero-liquidity pin |
| C5.1 | `fractional_response` and `beta_regression` / ZOIB | Review gate 5 | `econ` | Constant-only `beta_0 = 0.0` and ZOIB `E[y] = 0.55` pins |
| C5.2 | `cycle_dating` (BBQ/BB turning points & concordance) | Review gate 5 | `econ` | Triangular wave peaks/troughs and concordance pins |
| C5.3 | `markov_switching` ($K$-state Gaussian + `train_rows`) | Review gate 5 | `econ` | 3-state expected durations `[10.0, 5.0, 4.0]` pin |
| C5.4 | `pd_lgd_cycle` (Frye–Jacobs & empirical probit) | Review gate 5 | `econ` | Frye–Jacobs `cLGD = 0.5553291335` at `cDR = 0.10` pin |

## Common acceptance criteria for every public slice

1. Follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md),
   [ADR 0014](../../decisions/project/0014-financial-reference-evidence.md),
   [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
   and
   [ADR 0021](../../decisions/standards/0021-reproducibility-guarantees.md).
   Prepare fixed reference values independently outside test execution. Call
   real production code and assert unmodified outputs and errors against
   declared tolerances.
2. Register every new wire type in the owning crate's schema registry, enforce
   strict JSON deserialization and replay checks, add Rustdoc `# Arguments`
   and [`REFERENCES.md`](../../REFERENCES.md) citations, and update PyO3
   wrappers, `.pyi` stub fragments, WASM exports, JS facades and
   [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   in the same slice.
3. Run scoped checks during implementation:
   - `mise run rust-lint-crate -- <package>`
   - `mise run rust-test-crate -- <package>`
   - `mise run gen-write && mise run gen-check` after schema or binding edits
   - `mise run python-build`, focused `mise run python-test-file -- <target>`
     and `mise run python-lint`
   - `mise run wasm-test` and `mise run wasm-lint`
4. Run `mise run slice-gate` before committing each slice, and `mise run all`
   once at the end of an uncommitted batch. Record skipped checks and
   blockers separately from passed gates.

## Method references

- Gatto, M. A. (2023). *The Credit Investor's Handbook: Leveraged Loans, High
  Yield Bonds, and Distressed Debt*. Wiley Finance.
- Moyer, S. G. (2005). *Distressed Debt Analysis: Strategies for Speculative
  Investors*. J. Ross Publishing.
- Papke, L. E., and Wooldridge, J. M. (1996). "Econometric Methods for
  Fractional Response Variables with an Application to 401(k) Plan
  Participation Rates." *Journal of Applied Econometrics*, 11(6), 619–632.
- Ferrari, S. L. P., and Cribari-Neto, F. (2004). "Beta Regression for
  Modelling Rates and Proportions." *Journal of Applied Statistics*, 31(7),
  799–815.
- Harding, D., and Pagan, A. (2002). "Dissecting the Cycle: A Methodological
  Investigation." *Journal of Monetary Economics*, 49(2), 365–381.
- Hamilton, J. D. (1989). "A New Approach to the Economic Analysis of
  Nonstationary Time Series and the Business Cycle." *Econometrica*, 57(2),
  357–384.
- Frye, J., and Jacobs, M., Jr. (2012). "Credit Loss and Systematic Loss Given
  Default." *Journal of Credit Risk*, 8(1), 109–140.
- Altman, E. I., Brady, B., Resti, A., and Sironi, A. (2005). "The Link
  between Default and Recovery Rates: Theory, Empirical Evidence, and
  Implications." *Journal of Business*, 78(6), 2203–2228.
