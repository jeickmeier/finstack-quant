# Group 6 · Leveraged credit, covenant capacity, Chapter 11 and cycle econometrics

31 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 1: Valuation and forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md)
· [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md)
· [Group 3: Notching and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)
· [Group 4: Structured and CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)
· [Group 5: Portfolio and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)

## Objective

Extend `statements`, `statements-analytics`, `econ` and `models` with the
remaining quantitative gaps from Michael A. Gatto, *The Credit
Investor's Handbook: Leveraged Loans, High Yield Bonds, and Distressed Debt*
(Wiley Finance, 2023): dynamic ABL borrowing bases and many-to-many refinancing
(`C1`), incurrence covenants and leakage DAGs (`C2`), liquidation floors,
Chapter 11 restructuring timelines and distressed returns (`C3`), general
transaction Sources & Uses, EBITDA add-back quality and liquidity runway (`C4`),
and recovery regression, credit-cycle dating, $K$-state regimes and PD–LGD
coupling (`C5`).

Cross-references:

- **`M2.1`** ([Mauboussin Phase 2](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md)):
  `C1.3` reuses `M2.1`'s `maintenance_capex`, `growth_capex`,
  `stock_based_compensation` and `lease_liabilities` IDs in `corporate.json`.
- **`G3.4`** ([Group 3](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)):
  `C3.1`–`C3.2` extend `recovery_waterfall` and compose directly with `G3.4`'s
  `reorg_plan` and `recovery_waterfall_with_lme`.
- **`G3.5`** ([Group 3](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)):
  `C5` complements point-in-time `credit_cycle_diagnostics` with time-series
  turning-point dating, $K$-state Markov switching, fractional/ZOIB recovery
  regression and PD–LGD cycle coupling.
- **C1.2** supplies the only refinancing contract to
  [statement roll-forward](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md)
  R3, so it runs first, in Wave 1 of the
  [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md). C1.3 follows in
  Wave 2, C1.1 in Wave 3 and C2–C5 in Wave 4. C5 goes into the existing
  [`econ` crate](ECON-CRATE-SPLIT-2026-12-31.md), except the Frye–Jacobs
  formula in C5.4.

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
| AIC and BIC on $K$-state Markov switching | fields on the existing `econ::markov_switching` result | same | same |
| Frye–Jacobs LGD *(deferred)* | `models::credit::lgd::frye_jacobs_lgd` | `models.credit.lgd.frye_jacobs_lgd` | `models.credit.lgd.fryeJacobsLgd` |
| PD–LGD probit regression *(deferred)* | `econ::pd_lgd_cycle` | `econ.pd_lgd_cycle` | `econ.pdLgdCycle` |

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

- Require a unique group ID and one effective refinancing date. Validate
  that every replacement issue date matches it. Reject conflicting dates,
  duplicate retirements across groups and reused replacement IDs. Migrate
  all builders, validators, schemas, bindings and examples together.
- Record a single group outcome and its effective date, including failure
  or non-execution. R3 must consume that result atomically. A forecast
  crossing the cutoff alone gives no evidence that the group executed.
- `retires`: non-empty list of unique existing facility/bond IDs retired on the
  refinancing date. The new debt pays their principal and contractual
  call/make-whole premium.
- Keep today's rule for accrued interest: the company pays it from its own
  cash. It is not part of the amount refinanced, so it does not change the size
  of a residual tranche. Report it per retired tranche.
- Keep the existing `new_money`: an optional amount raised above principal and
  premium that joins the period's cash pool. Add it to the uses when sizing the
  residual tranche.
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
- With accrued interest of `USD 2.00` on the TLB, the New 2L is still
  `USD 33.40`, and the company pays the `USD 2.00` from its own cash.
- With `new_money = USD 5.00`, uses are `USD 156.00`, the New 2L is
  `USD 38.40` and `USD 5.00` joins the cash pool.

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
  - Stacked incremental 1L capacity depends on the draw order:
    - Ratio basket first, then free-and-clear: `120.00 + 100.00 = USD 220.00`.
      The ratio test runs before the free-and-clear debt exists.
    - Free-and-clear first: net 1L debt becomes `USD 430.00`, which leaves
      `4.5 * 100.00 - 430.00 = USD 20.00` of ratio capacity, so the total is
      `USD 120.00`.
  - The caller states the order, and the report shows it beside the result.
- Builder basket: `starter = USD 25.00`, `cni_fraction = 0.50`, positive CNI
  sum `USD 40.00 + USD 30.00 = USD 70.00` (contribution `USD 35.00`), prior
  usage `USD 10.00` → remaining builder capacity = `USD 50.00`.
- Stacked with `USD 30.00` general investment basket (disjoint ID) →
  `total_leakage_capacity = USD 80.00`.

### C2.2 · `test_incurrence_action(model, results, capacity_spec, action)`

- Accepts `IncurrenceAction` (`IssueDebt`, `RestrictedPayment`, or
  `AssetTransfer`) with currency-checked amount, target scope, and explicit
  basket draw order. Require the order, with no automatic default, because it
  changes the answer. Use the same order as the `C2.1` report it is compared
  with.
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

### C5.3 · AIC and BIC for `markov_switching`

- The model already exists.
  [`econ::markov_switching`](../../../finstack-quant/econ/src/markov/mod.rs)
  has $K$ states, switching variances and AR terms, a `train_rows` cutoff,
  states sorted by mean, expected durations, filtered and smoothed
  probabilities and the log-likelihood, in Rust, Python and WASM. Do not build
  a second one.
- Add AIC and BIC to its result, so that a caller can choose the number of
  states. State the parameter count, including transition probabilities, and
  the number of observations used.
- Warn in the documentation that the usual likelihood-ratio test between
  different numbers of states does not apply.

**Reference.** Compare with `statsmodels` `MarkovRegression` or R `MSwM` on a
fixed series, after matching their parameter counts.

### C5.4 · PD–LGD coupling

**Deferred** until a caller asks for it.

- Two separate functions, because one is a closed-form credit formula and the
  other is an estimator:
  - **Frye–Jacobs (2012) in `models`:** add it beside the other methods in
    [`downturn.rs`](../../../finstack-quant/models/src/credit/lgd/downturn.rs),
    whose documentation says the model is not implemented. Take the asset
    correlation `rho` as a required input and calibrate
    `k = (Phi^-1(PD_base) - Phi^-1(PD_base * ELGD_base)) / sqrt(1 - rho)`.
    Map any stressed conditional default rate `cDR` in `(0, 1)` to
    `cLGD(cDR) = Phi(Phi^-1(cDR) - k) / cDR`. The `sqrt(1 - rho)` term was
    derived for this plan. Check it against the paper before coding.
  - **Probit regression in `econ` (`pd_lgd_cycle`):** regress probit-transformed period-average
    `LGD_t` on probit `DR_t` and optional macro cycle factors using Core OLS,
    returning estimated correlation/sensitivity and stress-grid predictions.
- Reject non-positive/unit PDs or LGDs outside `(0, 1)` in probit transforms.

**Worked reference pin (Frye–Jacobs):**

- `PD_base = 0.02`, `ELGD_base = 0.45`, stressed `cDR = 0.10`:
  - `Phi^-1(0.02) = -2.0537489106`
  - `Phi^-1(0.009) = -2.3656181269`
  - `Phi^-1(0.10) = -1.2815515655`

| `rho` | `k` | `cLGD` at `cDR = 0.10` |
| ---: | ---: | ---: |
| 0.00 | 0.3118692162 | 0.5553291335 |
| 0.15 | 0.3382696593 | 0.5263534277 |

The `rho = 0.15` row depends on the formula above. Replace both rows with
published values if the paper gives any.

## Binding, schema and verification checklist

Review order (Gate 6), shared cross-cutting contracts, delivery sequence
(`C1.1`–`C5.4`), common acceptance criteria and method references live in
[PRACTITIONER-CREDIT-2026-12-30.md](PRACTITIONER-CREDIT-2026-12-30.md).

- Register every new wire type in the owning crate's schema registry
  (`statements`, `statements-analytics`, `econ` and `models`), run
  `mise run gen-write && mise run gen-check`, and update
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml), PyO3
  wrappers / `.pyi` stubs and WASM exports / JS facades in the same slice.
- Scoped verification: `mise run rust-lint-crate` and `mise run rust-test-crate`
  for touched packages, plus `mise run python-build`, focused pytest,
  `mise run python-lint`, `mise run wasm-test` and `mise run wasm-lint`.
- Run `mise run slice-gate` before committing each slice and `mise run all`
  once at the end of the batch.
