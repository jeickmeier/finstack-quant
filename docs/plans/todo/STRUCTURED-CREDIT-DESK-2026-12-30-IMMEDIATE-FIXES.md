# Immediate (`S0`) · Economic and indenture fixes

30 December 2026 · **Proposed** · [Roadmap and shared contracts](STRUCTURED-CREDIT-DESK-2026-12-30.md)
· [Priority 1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md)
· [Priority 2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md)
· [Priority 3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md)
· [Priority 4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md)

## Objective

Reconcile four concrete economic discrepancies already present in
`valuations/structured-credit` against accepted financial records
[VALUATIONS-STRUCTURED-CREDIT-19](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md),
[VALUATIONS-STRUCTURED-CREDIT-12](../../decisions/financial/valuations-structured-credit/12-coverage-and-cures.md)
and
[VALUATIONS-STRUCTURED-CREDIT-02](../../decisions/financial/valuations-structured-credit/02-pool-normalization-and-statistics.md)
before layering new structuring and trading features on top.

## Wave 0 release conditions

Reproduce each discrepancy on the production path before changing it.
Record independent expected values and tolerances before running regressions.
Separate existing accepted rules from proposed elections on draws above
capacity, fee priority and missing data. Confirm each open election with the owner.
Require all three hosts to agree on cash, coverage and missing-data status.
Keep unrelated S1–S4 features out of these corrections. Ship `S0.0` first and
on its own, because the code as read lets a facility lend more than its
borrowing base.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Commitment-fee waterfall calculation | `PaymentCalculation::CommitmentFee` | `PaymentCalculation.commitment_fee(...)` | `kind: "commitment_fee"` |
| Commitment-fee payer policy | `CommitmentFeePayer` | `CommitmentFeePayer` | `"waterfall_senior"` / `"waterfall_pari_passu_with_interest"` / `"external"` |
| CCC missing-price policy | `CccBucketRule::missing_price_policy` | `CccBucketRule(..., missing_price_policy=...)` | `missing_price_policy` |
| Effective obligor count | `AssetPool::effective_obligor_count` | `AssetPool.effective_obligor_count` | `structured_credit.effectiveObligorCount` |

All names above are proposals. Inbound wire structs carry
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`. Existing obsolete
paths are replaced in place with no compatibility aliases.

## S0.0 · Facility draws above the borrowing base

### Gap

In one period
[`apply_tranche_draws`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/simulate_period/step.rs)
queues the scheduled draws and then sizes the re-advance from the tranche
balance **before** those draws are added:

`headroom = min(commitment, borrowing base) − balance`

Both are then funded, so the same capacity is used twice. Scheduled draws also
have no cap of their own.
[`AssetBackedFacility::validate`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/types.rs)
does not check them against the commitment. This conflicts with
[VALUATIONS-STRUCTURED-CREDIT-19](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md)
item #4, which limits capacity to `max(0, min(B, C) − D)` and requires it to be
recalculated before each further draw.

### Specification

1. Fund draws one at a time in a fixed order: scheduled draws by date, then the
   re-advance. Recalculate capacity from the updated balance before each one.
2. Never fund a draw above capacity. Proposed for review: fund up to capacity
   and report the unfunded amount with its reason. The alternative is to
   reject the facility.
3. Reject at construction any single scheduled draw larger than the
   commitment. Every other case depends on repayments or the base, so the
   simulation decides it.
4. Report requested, funded and unfunded amounts per draw in
   `FacilityProjection`.

### Worked reference pins

| Case | Drawn | Base | Commitment | Scheduled draw | Today | Required |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| Shared capacity | 65 | 85 | 90 | 10 | 95 drawn (10 + re-advance 20) | 85 drawn (10 + re-advance 10) |
| Above commitment | 65 | 85 | 70 | 30 | 100 drawn (30 + re-advance 5) | 70 drawn, 25 reported as unfunded |

Both cases are inside the revolving period. The "Today" column comes from
reading the code. Reproduce both cases on the
production path before changing anything.

## S0.1 · Asset-backed facility commitment fees inside the waterfall

### Gap

In
[`asset_backed_facility/pricing.rs`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/pricing.rs),
`AssetBackedFacility::project` runs `deal.run_simulation()` first and computes
`commitment_fees` *post-hoc* outside the waterfall. Those fees enter
`FacilityProjection::lender_cashflows()` but are never deducted from trust
interest proceeds, overstating residual equity distributions, realized excess
spread and coverage headroom.

Three companion gaps conflict with
[VALUATIONS-STRUCTURED-CREDIT-19](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md)
items #1, #4 and #6:

- [`AssetBackedFacility::validate`](../../../finstack-quant/valuations/structured-credit/src/asset_backed_facility/types.rs)
  rejects `drawn == 0` even when `commitment > 0` (preventing day-one undrawn
  warehouse pricing).
- The same check rejects a facility whose drawn balance is at or above its
  collateral balance. Item #1 says to remove that rule. Deleting the check is
  not enough: `synthesized_deal` sizes the residual as collateral less drawn,
  and a tranche balance must be positive.
- [`apply_tranche_draws`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/simulate_period/step.rs)
  suppresses re-advances below a hardcoded `headroom > 1.0` threshold rather
  than the currency minor unit.

### Specification

1. Add `PaymentCalculation::CommitmentFee` on
   [`waterfall/spec.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/waterfall/spec.rs):

   ```rust
   CommitmentFee {
       tranche_id: String,
       commitment: Money,
       fee_bp: Decimal,
       day_count: DayCount,
       stop_date: Option<Date>,
   }
   ```

2. Add `CommitmentFeePayer` on `AssetBackedFacility`:
   - `WaterfallSenior` (proposed default subject to authorized terms): placed in the senior fee tier, drawing from
     `InterestThenPrincipal` ahead of the residual.
   - `WaterfallPariPassuWithInterest`: shares the facility note's interest tier
     (pro-rata on shortfall).
   - `External`: explicitly records the fee as paid by an outside borrower
     account without debiting trust proceeds or altering residual cashflows.
3. Split commitment-fee accrual on every intra-period balance change (scheduled
   draw, re-advance or repayment date) so undrawn capacity
   `max(0, commitment - drawn(t))` is piecewise constant on `[start, end)`.
   Stop accrual at `min(effective_revolving_end, early_amortization_date)`.
   This needs each scheduled draw to post on its own date. The engine now posts
   every draw in a period on the payment date, so pin 2 below cannot pass until
   that changes. Accrue interest on the drawn balance from the same dates.
4. Record `commitment_fee_due`, `commitment_fee_paid` and
   `commitment_fee_shortfall` in `WaterfallDistribution` and
   `FacilityProjection`. Ensure `assert_cash_conserved`
   ([`conservation.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/conservation.rs))
   holds exactly when settled inside the waterfall, and that unpaid fees
   carry forward cleanly or surface as shortfalls.
5. Admit `drawn == 0` with `commitment > 0` in `AssetBackedFacility::validate`
   (ensuring `synthesized_deal` handles zero-drawn opening principal and
   `facility_irr` requires positive capital before solving).
6. Accept a drawn balance at or above the collateral balance. Record 19 already
   decides this. Proposed for review in Gate 1: model the residual as a named
   right to the cash left after the note, with no par of its own, and stop sizing
   it as collateral less drawn. That changes three things in the shared engine:
   the positive-balance check on tranches, attachment points derived from
   balances, and par-preserving loss allocation. Add it as the first
   `TrancheKind` beside `Principal`. [S1.5](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md)
   then adds its interest-only and fee-strip kinds to the same type. Report the base deficiency
   `max(0, D − B)` at closing, where `D` is the drawn balance and `B`
   the borrowing base. Pay the residual nothing until the deficiency is cured.
   Report a residual IRR only when the caller supplies the capital invested.
7. Replace `headroom > 1.0` in `apply_tranche_draws` with a strictly positive
   check rounded to the currency minor unit (`10^(-decimals)`).

### Worked reference pins

1. **Waterfall deduction:** USD 100M collateral at 8.0% ACT/360 (90-day interest
   `USD 2,000,000.00`), USD 80M commitment, USD 70M drawn at 6.0% ACT/360
   (90-day interest `USD 1,050,000.00`), 50 bp commitment fee on USD 10M
   undrawn:
   - Commitment fee = `10,000,000 × 0.005 × 90 / 360 = USD 12,500.00`.
   - Under `WaterfallSenior`, residual interest =
     `2,000,000 - 1,050,000 - 12,500 = USD 937,500.00` (previously overstated
     at `USD 950,000.00`).
   - Lender receipts (interest + fee) = `USD 1,062,500.00`; total distributed
     equals `USD 2,000,000.00` exactly.
2. **Intra-period draw split:** Commitment USD 100M, drawn USD 60M for 15 days
   then USD 80M for 15 days at 120 bp ACT/360:
   - Fee = `(40,000,000 × 15 / 360 + 20,000,000 × 15 / 360) × 0.012` =
     `USD 30,000.00` (versus `USD 40,000.00` using opening balance only).
3. **Drawn above collateral:** collateral USD 65M, 85% advance rate, commitment
   USD 90M, drawn USD 70M. All collateral is eligible, with no concentration
   limits, reserves or cash credits:
   - The facility is accepted. Borrowing base = `USD 55,250,000.00`, drawable
     capacity = `USD 0.00` and base deficiency = `USD 14,750,000.00`.
   - The residual receives nothing until the deficiency is cured.

## S0.2 · CLO Excess-CCC lowest-MV ordering and non-double-haircut OC

### Gap

In
[`pricing/coverage/evaluator.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/coverage/evaluator.rs),
`collateral_value` computes `carried = min(par, rating_haircut_par,
discount_price_par)` per asset, then separately subtracts
`excess_ccc * (1 - weighted_avg_ccc_market_price)` from the pool total. That
diverges from
[VALUATIONS-STRUCTURED-CREDIT-12](../../decisions/financial/valuations-structured-credit/12-coverage-and-cures.md)
item #3 in two ways:

1. It uses the balance-weighted *average* market price across all CCC assets
   instead of assigning the excess bucket to the **lowest-market-value CCC
   assets first** (which produces a strictly larger haircut when CCC prices
   differ).
2. An asset that is both a `DiscountObligation` (or rating-haircutted) and in
   the Excess-CCC slice is haircut *twice* instead of carried at the single
   lowest applicable value.

In addition, CCC assets lacking `market_price_pct` silently default to `100.0`
when `carry_at_market_value` is `true`, and absent `rating` falls back to
`CreditRating::NR` without distinguishing missing data from an explicit `NR`.

### Specification

Replace the `excess_ccc` deduction in `collateral_value` in place:

1. Over performing assets (`!defaulted && balance > 0`), compute
   `performing_par` and `allowed_ccc = performing_par * ccc.threshold_pct / 100.0`.
2. For each asset `i`, compute its baseline non-CCC carrying factor
   `base_factor_i = min(1.0, 1.0 - rating_haircut_i, discount_factor_i)`.
   Distinguish `rating: None` from `rating: Some(CreditRating::NR)`.
3. Proposed for review. Use `MissingPricePolicy::Error` on `CccBucketRule`
   when `carry_at_market_value == true`
   and a CCC asset has `market_price_pct == None`.
4. Collect CCC-and-below assets (`is_ccc_or_below`) and sort ascending by
   `(effective_ccc_factor_i, asset.id.as_str())` for deterministic tie-breaking,
   where `effective_ccc_factor_i = market_price_pct / 100.0` if
   `carry_at_market_value`, else `0.0`.
5. Assign `excess_remaining = (ccc_par - allowed_ccc).max(0.0)` slice by slice
   from the front of the sorted list (allowing a fractional final slice):
   - Excess slice `s_excess_i` carries at
     `min(base_factor_i, effective_ccc_factor_i)`.
   - Non-excess slice `balance_i - s_excess_i` carries at `base_factor_i`.
6. Apply the same single-lowest-carrying-value slice model to future haircuts
   added in `S3.2` (long-dated, current-pay, deferring obligations).

### Worked reference pins

Matches
[VALUATIONS-STRUCTURED-CREDIT-12](../../decisions/financial/valuations-structured-credit/12-coverage-and-cures.md):

1. **Lowest-MV ordering:** Performing par `1,000`, CCC threshold `7.5%`
   (allowed `75`). Regular par `750` at `100%`. `CCC-1`: par `100`, rating
   haircut `5%` (`95%`), discount purchase price `60%`, market price `50%`.
   `CCC-2`: par `150`, rating haircut `5%` (`95%`), purchase price `100%`,
   market price `90%`.
   - Total CCC par = `250`, excess = `175`.
   - `CCC-1` takes `100` excess: `100 × min(0.95, 0.60, 0.50) = 50.00`.
   - `CCC-2` takes `75` excess (`75 × min(0.95, 1.00, 0.90) = 67.50`) and `75`
     non-excess (`75 × 0.95 = 71.25`), total `138.75`.
   - Collateral value = `750 + 50.00 + 138.75 = 938.75`.
   - With principal cash `20`, restricted cash `10` and pending recovery claim
     `15`, OC numerator = `983.75`; on tested debt `850`, OC = `1.15735294`.
2. **No double-haircut when discount price is below market value:** Same pool
   except `CCC-1` discount purchase price is `45%` (`< 50%` MV):
   - `CCC-1` excess slice carries at `min(0.95, 0.45, 0.50) = 0.45` (`45.00`).
   - Collateral value = `750 + 45.00 + 138.75 = 933.75`.

## S0.3 · Effective obligor count

### Gap

[`AssetPool::diversity_score`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/analytics.rs)
computes pure obligor inverse-HHI `(\sum b_i)^2 / \sum b_i^2`, yet its docs
label it Moody's diversity score. It ignores `industry` entirely (so 50 equal
obligors in 2 industries score `50` instead of a concentrated industry score)
and omits the identified-par coverage fraction required by
[VALUATIONS-STRUCTURED-CREDIT-02](../../decisions/financial/valuations-structured-credit/02-pool-normalization-and-statistics.md)
item #5.

This slice corrects the label and adds the coverage fraction. Industry
diversity is a new measure, and only the collateral quality tests use it, so
it is specified in
[`S3.2`](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md).

### Specification

1. Replace the mislabeled pure inverse-HHI helper in place with
   `AssetPool::effective_obligor_count(&self) -> Result<Option<EffectiveObligorReport>>`:
   - `effective_count: f64` (`1 / sum(w_o^2)` over identified positive
     outstanding obligor par, summed in `BTreeMap` key order for cross-target
     determinism).
   - `identified_par_fraction: f64` (identified par divided by total
     outstanding par).
   - Update `PoolStats` and `pool_report` in lockstep (no alias retained).
2. Keep `G4.1`
   ([`risk_weighted_diversity`](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md))
   separate as the PD-weighted two-tier log-HHI measure.

### Worked reference pins

1. **Equal balances:** 4 obligors of `25` par each gives an effective count of
   `4.000000` and an identified fraction of `1.0`.
2. **Unequal balances:** obligors of `40`, `20`, `20` and `20` give
   `1 / (0.16 + 3 × 0.04) = 3.571429`.
3. **Partial identification:** the same pool with one `20` asset lacking an
   obligor gives `1 / (0.25 + 2 × 0.0625) = 2.666667` over the identified par,
   with an identified fraction of `0.80`.

### Boundary cases

- S0.0 covers capacity of exactly zero, several scheduled draws in one
  period, a base that falls below the drawn amount, and a draw in the same
  period as a repayment.
- S0.1 covers a live undrawn facility, a facility drawn above its collateral,
  a mid-period draw, shortfall,
  outside payment and a positive sub-unit draw. Report paid cash and
  unpaid claims separately and verify the production conservation report.
- S0.2 covers overlapping discounts, tied prices, missing versus explicit
  NR, a missing required price and a fractional last bucket. A missing
  price cannot imply par without an approved contractual treatment.
- S0.3 covers partial identification and an empty eligible population. Record
  the denominator and the approved failure behavior.

## Binding, schema and verification checklist

- Regenerate JSON Schemas and TypeScript contract types via
  `mise run gen-write && mise run gen-check` after updating
  `PaymentCalculation`, `CccBucketRule`, `PoolStats` and `AssetBackedFacility`.
- Update PyO3 wrappers, `.pyi` stub fragments, WASM exports, JS facades and
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml) in
  the same change.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run python-build && mise run python-lint`
  - `mise run wasm-test && mise run wasm-lint`
