# Credit Analytics Deferred Backlog (Non-80/20 Items)

**Date:** 2026-12-03
**Scope:** `finstack-quant-statements`, `finstack-quant-statements-analytics`,
and their seam with `finstack-quant-valuations` and `finstack-quant-covenants`.
**Status:** Deferred for future consideration (intentionally excluded from the
80/20 credit-analyst remediation pass to preserve engine simplicity and avoid
speculative state-machine complexity).

These items represent real leveraged-finance, private-credit, and distressed
credit workflows that are valuable in specialized deals, but require
substantially higher architectural complexity than the 80/20 core improvements
(dynamic revolver plug, mixed loan/bond/hedge waterfalls, EV recovery
waterfalls, complete cap-table reporting, and market-aware downside stress
testing).

**Checked 2026-12-27:** none of the four items has started, and the 80/20
baseline they assume is in the code:
- the PIK toggle and the posting/schedule rebuild (`settle_postings` in
  `statements/src/evaluator/capital_structure_runtime.rs`);
- the `recovery_waterfall` and downside paths in
  `statements-analytics::analysis::credit`;
- the amortization-aware maturity wall with `near_term_maturities_12m`/`_24m`
  on `CapitalStructureSummary`.

The `WaterfallSpec` docs still state that prepayments are at par with no
premium or OID.

---

## 1. Automated Mid-Forecast Refinancing, Call Premiums, Make-Whole & OID Accretion

### Problem

- Today, a debt instrument maturing inside a multi-year forecast horizon
  generates a full bullet `scheduled_principal_due` outflow in its maturity
  period. Without a modeled refinancing, the waterfall exhausts available cash
  and records a permanent `PrincipalShortfall` / payment default.
- Prepayments (sweep, mandatory, voluntary) are executed strictly at par
  (`CapitalStructureSpec` validation in
  `statements/src/types/model/capital_structure.rs` rejects sweeping or
  prepaying a `TermLoan` whose `call_schedule` is set). Call premiums (e.g., 101 soft call, NC2 / 104 / 102 / par
  step-downs), Treasury make-whole calculations, and OID / deferred financing
  cost (DFC) effective-interest accretion on the P&L are not modeled inside the
  statements waterfall.

### Why Deferred

- Automated refinancing introduces a multi-period instrument lifecycle state
  machine inside `Evaluator` (spawning new `Bond`/`TermLoan` instruments
  mid-run, market-spread / leverage-gated refinancing eligibility, breakage
  costs, financing fees, and debt extinguishment accounting).
- Call premiums and make-whole pricing require coupling waterfall cash
  allocation directly to instrument pricing curves on every prepayment step,
  turning par principal reductions into coupled cash-vs-face allocations.
- **80/20 workaround in the interim:** The amortization-aware maturity wall and
  near-term maturity concentration flags (`<12m` / `<24m`) in
  `CapitalStructureSummary`, combined with explicit refinancing-rate scenarios
  or forward-dated replacement instruments authored in `CapitalStructureSpec`,
  cover ~80% of underwriting needs without lifecycle engine complexity.

### Future Design Notes & Prerequisites

- **Prerequisites:** Completed mixed loan/bond/hedge waterfall eligibility and
  amortization-aware maturity wall.
- **Candidate shape:**
  - `RefinancingRule` attached to `CapitalStructureSpec` naming target maturing
    tranche(s), replacement instrument template (tenor, spread over forward
    curve, upfront fee %, amortization), and an optional incurrence gate (e.g.,
    `net_leverage <= max_refi_leverage`).
  - A prepayment payoff step that reads the instrument's own call terms so
    `PrepaymentOutcome` separates `principal_retired` from
    `prepayment_premium` (an extra cash claim in the waterfall). Neither
    `TermLoan` nor `Bond` has a `call_price` method. The terms already exist
    as data: `LoanCallSchedule` (`LoanCall { date, price_pct_of_par,
    call_type }`) on `TermLoan`, and `CallPutSchedule` with `MakeWholeSpec` on
    `Bond`. Reuse that data and its pricing rules; do not add a second set of
    premium rules in statements.
  - Optional EIR/OID non-cash interest accretion component (`cs.oid_accretion`)
    driven by `loan_terms::OidEirSpec`, which `TermLoan` and `RevolvingCredit`
    already carry (`term_loan/cashflows.rs` already builds an OID/EIR schedule
    for the instrument).

---

## 2. Dynamic Statement-Driven Pricing Grids (Margin Ratchets) & Default-Rate Step-Ups

### Problem

- Leveraged loans and revolving credit facilities frequently tie coupon margins
  and commitment fees to trailing leverage or credit ratings (e.g., SOFR + 400
  bps if Net Leverage > 4.5x, +350 bps if 3.5x–4.5x, +300 bps if ≤ 3.5x) and
  impose a +200 bps default-rate step-up upon payment arrears or an Event of
  Default.
- Currently `TermLoan` and `RevolvingCredit` support static dated `MarginStep`
  and `FeeStep` arrays (`valuations/fixed-income/src/loan_terms.rs`), not
  dynamic statement-driven margin elections during `Evaluator` runs.

### Why Deferred

- Dynamic margin grids add another mutable schedule-recompilation ledger
  (`MarginElection`, analogous to `CouponElection` for PIK toggles) across both
  `TermLoan` and `RevolvingCredit`, plus notice-day and compliance-certificate
  lag rules.
- In most underwriting cases, the economic delta of a 25–50 bps pricing ratchet
  is second-order relative to base-rate (+200 bps SOFR) shocks and EBITDA
  downside stress, and analysts already model known step-ups via static
  `MarginStep`s or rate-shock scenarios.

### Future Design Notes & Prerequisites

- **Prerequisites:** Statement-driven covenant evaluation. The dynamic schedule
  rebuild (`settle_postings`, driving `cashflow_schedule_with_adjustments`
  with `CouponElection`/`PrincipalPosting` ledgers) has landed.
- **Candidate shape:**
  - Extend `loan_terms` with `MarginElection { effective_date, delta_bp }`
    accepted by `TermLoan::cashflow_schedule_with_adjustments` and
    `RevolvingCredit::cashflow_schedule_with_adjustments`.
  - Add `PricingGridSpec` on `WaterfallSpec` (mirroring `PikToggleSpec`, reading
    a lagged leverage/rating metric with `notice_days` and applying the tier's
    `delta_bp` at the next coupon period start to avoid same-period circularity).
  - Optional automatic default-rate step-up (`default_rate_step_bp`) triggered
    on periods closing with positive `interest_arrears` or `principal_arrears`.

---

## 3. Multi-Entity Structural Subordination & Liability Management (LME) Graphs

### Problem

- Complex corporate groups (OpCo / HoldCo, restricted vs. unrestricted
  subsidiaries, domestic guarantors vs. foreign non-guarantors, IP HoldCos, and
  double-dip / uptier / drop-down LME structures) cannot be modeled accurately
  with a single flat seniority rank alone.
- Real distressed recovery analysis in large-cap credit often requires valuing
  assets at multiple legal entities, applying collateral liens to specific asset
  pools, flowing residual equity value up from subsidiaries to parent guarantors
  (structural subordination), and checking intercompany claims / guarantee caps.

### Why Deferred

- Requires a directed entity-ownership and collateral-claim graph on top of
  `FinancialModelSpec` (entity-level EBITDA/asset valuation, intercompany loans,
  upstream guarantees, deficiency claims sharing pari passu with unsecured
  claims, and basket leakage tracking).
- Attempting this before single-entity APR recovery waterfalls and debt-like
  claims are battle-tested would introduce heavy schema surface area that 80% of
  single-borrower corporate and middle-market deals do not need.

### Future Design Notes & Prerequisites

- **Prerequisites:** Single-entity `recovery_waterfall` and `CapitalStructureSummary`
  debt-like / HoldCo claim support.
- **Candidate shape:**
  - Separate `EntityRecoveryGraph` spec in `statements-analytics::analysis::credit`
    mapping legal entities (EV, cash, ownership links to parents) and debt
    claims (issuer entity, guarantor entities, collateral pool liens,
    super-priority / pari-passu / unsecured rank).
  - Two-pass waterfall solver: secured collateral satisfaction first, then
    deficiency claims + unsecured claims pari passu at each entity, propagating
    residual equity value upward through the ownership DAG.

---

## 4. Built-In Rating-Agency Industry Methodology Replicas

### Problem

- Credit analysts sometimes want out-of-the-box reproductions of Moody's
  industry scorecards (e.g., Manufacturing, Software, Retail, Energy) or S&P
  Corporate Methodology financial-risk / business-risk anchor matrices.

### Why Deferred

- Agency methodologies are proprietary, industry-specific (40+ sector
  scorecards), frequently revised, and mix quantitative ratios with subjective
  qualitative sub-factors (e.g., "Competitive Position", "Financial Policy").
- `CreditScorecardExtension` paired with a caller-supplied `RatingScaleRegistry`
  already provides the exact general-purpose rating engine required by
  `CORE-CONVENTIONS-019` without baking brittle, unmaintained agency weights
  into the core library.

### Future Design Notes & Prerequisites

- **Prerequisites:** `fin.fcf_to_debt`, `fin.net_debt_to_ebitda` and
  `fin.cash_interest_coverage` exist, and scorecard formulas can use
  `ttm(...)`. Still missing: `ffo_to_debt` (needs a defined FFO) and any
  agency-specific adjustments.
- **Candidate shape:**
  - If user demand emerges, ship versioned, explicitly sourced JSON scorecard
    templates as optional data examples (outside the core engine contract)
    rather than hardcoded Rust enums.
