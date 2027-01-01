# Callable bond controls and remaining gaps

The [original BHCCN case](../data/pricing/bloomberg/bond/bhccn_10_2032_callable_bloomberg.json)
still has two unresolved metrics. The [independent Rust controls](../rust/tests/valuations/vendor_bond.rs)
separate settlement and street yield inversion from the short-rate model.
All numerical references below were prepared outside test execution.

## B2 · Independent settlement and yield

QuantLib 1.44.1 `BondFunctions` priced the unadjusted 10% strip on USD
1 million face, with an April 15, 2025 start and April 15, 2032 maturity.
The schedule runs backward in six-month intervals on a null calendar,
30/360 Bond Basis, semiannual compounded yield. The May 1, 2026 trade plus
two business days settles May 5. There are twelve remaining payments, with
160/180 of the first coupon period remaining. Accrued is USD 5,555.55555556.
The independent yield root used a 1e−13 accuracy request.

| Clean per 100 | Dirty USD | Annual street yield | Input basis |
| ---: | ---: | ---: | --- |
| 103.3975 | 1,039,530.55555556 | 9.24190321708349% | Observed callable clean quote, conventional maturity yield |
| 105.3775 | 1,059,330.55555556 | 8.81603807033538% | Straight clean price implied by the displayed option midpoint |
| 105.38238467304127 | 1,059,379.40228597 | 8.81500000000000% | Independent clean price at the displayed option-free yield |

The separate quote controls use a flat discount curve and the authored
prices. Neither an OAS solve nor a stochastic exercise model supplies
these prices. Absolute tolerances of 1e−7 USD for invoice arithmetic and
1e−10 decimal yield cover binary conversion and inversion error well
inside the vendor quote resolutions.

The [OAS1 display](../data/pricing/bloomberg/bond/screenshots/bhccn_10_2032_callable__oas.png)
has a USD 50 half-tick on option value. Even the endpoints of the
displayed 8.815% yield's rounding interval imply holder values from
−USD 19,872.38 to −USD 19,825.32 on this settlement basis.
Both miss the −USD 19,800 ± 10 band. Treat the two displays as rounded
observations. No unrounded Bloomberg straight price has been established.

## B1 and B2 · Common exact grid control

The [shared case](../data/valuations/vendor_bond.json)
uses annual log-rate volatility 1%, BDT simple node discounting, zero
OAS, 5% continuous ACT/365F discounting and one unconditional par call.
Days 181 and 365 from January 7, 2025 align with both the 365- and
730-step grids. Coupons of USD 50,000 survive the July 7 decision and
are paid at maturity on the uncalled leg. The last coupon on the
called leg is the July payment.

The issuer calls at every July node on either grid. For a flat curve,
each level's one-step forward discount is a weighted average of the
node discounts, so the smallest node rate is no larger than the
simple forward. Even across the widest level of the finer grid,
the ratio of largest to smallest rate is below
`exp(2 × 0.01 × sqrt(730))`. This bounds every node rate below 8.6%.
The continuation value of USD 1,050,000 discounted for 184 days
at that bound exceeds USD 1,000,000 before adding the July coupon.

Independent Decimal arithmetic at 60 digits gave the following results.

| Quantity | Reference | Derivation |
| --- | ---: | --- |
| Callable value in USD | 1,024,285.855704008887575 | July par plus coupon, discounted for 181 days |
| Straight value in USD | 1,047,566.4126640358 | Discount July coupon and January par plus coupon separately |
| Holder value in USD | −23,280.55696002696 | Callable less straight |
| Option-free decimal yield | 0.05062019881076124 | Positive discount root of the two-period semiannual equation |

The independent clean quote 102.42858557040088876 has zero accrued and
implies zero OAS. The numerical controls allow USD 0.00001 and 1e−10
decimal yield or spread for numerical solve and lattice accumulation.
An annual rate error of 1e−12 over one year on this face is about
USD 0.000001. The money allowance covers the two-leg difference and
discount arithmetic. Public requests include each metric separately,
both orderings, a quoted-price solve and the outright straight claim.

## Residual numerical risks & Owner Decisions

### Exercise boundary (Decision #7 Option B — Accepted)

An additional stress case used the same one-year cashflows, a 102.5
clean call and annual BDT volatility 15%. Both sides of the exercise
boundary carry material state price.

An independent Decimal enumeration at 32 and 56 digits used equal
branches. At each level it solved the scale of the log rates with
Newton iteration against the flat curve, propagated discounted state
prices forward and separately rolled the final payment to the call
date. The strict issuer value is the sum of each positive excess of
continuation above USD 1,025,000 times its state price. A second
calculation isolated the expected contribution of the
[exercise kink correction](../../finstack-quant/models/src/trees/kink_smoothing.rs)
by weighting the two boundary cells with the same state prices.

| Steps | Strict holder USD | Kink contribution USD | Production holder USD |
| ---: | ---: | ---: | ---: |
| 365 | −575.1917474260 | −1.4716102347 | −576.6633576613 |
| 730 | −576.9296597743 | +0.4056352968 | −576.5240244773 |

**Owner Decision #7 (Option B — Accepted):** Retain smooth exercise kink
correction (`kink_smoothing.rs`) in production tree rollback to damp
sawtooth lattice oscillation (`−576.66` at 365 steps vs `−576.52` at 730
steps, a `0.14` USD spread vs `1.74` USD under strict unsmoothed nodes).
Both the strict unsmoothed enumeration and the kink-corrected production
value are tracked above against independent 56-digit Decimal controls.

### BHCCN 2032 B1/B2 reconciliation status

- **B2 (Settlement & Street yield):** QuantLib 1.44.1 `BondFunctions`
  independent controls match production settlement, accrued (`USD 5,555.55555556`),
  and Street yield (`9.24190321708349%` / `8.81603807033538%`) within
  `1e-7` USD and `1e-10` decimal yield. The remaining `−USD 19,872.38` to
  `−USD 19,825.32` vs `−USD 19,800 ± 10` discrepancy against the Bloomberg
  OAS1 screenshot is attributable to Bloomberg's `USD 50` half-tick display
  rounding on the `8.815%` option-free yield and unverified S23 discount
  factor reconstruction (no unrounded Bloomberg straight price exists).
- **B1 (Tree alignment & independent positive-vol controls):** The
  original May 1 holder value is `−USD 19,533.71342310` vs May 5 diagnostic
  `−USD 19,538.38773876` on 200 steps (non-exact uniform grid over a
  2,172-day horizon where exact placement requires `N × 163` divisible by
  `2,172`). Independent 50- and 60-digit Python Decimal and exact-grid controls
  are verified in
  `finstack-quant/valuations/fixed-income/tests/bond/validation/wave12_benchmarks.rs`:
  - **Interior-boundary positive-vol Black–Karasinski (`#28a`):** 1Y 5.25%
    semiannual 30/360 USD 1,000 bond on flat 5% ACT/365F discount, callable at
    par on day 181 (`bk_sigma = 0.25`, `bk_mean_reversion = 0.05`, `N = 365`).
    Independent 50-digit Decimal Hull–White (1994) trinomial tree confirms an
    interior exercise boundary (`183 / 363` nodes exercised, PV-weighted
    exercise probability `57.84%`, straight PV `1001.806343286458`, all-called
    PV `1001.117485158323`, callable PV `999.734736354079`, option value
    `USD 2.071607`).
  - **Interior-boundary positive-vol `RatesCredit` LSMC (`#28b`):** 1Y 4.50%
    semiannual 30/360 USD 100 bond on flat 3% ACT/365F discount and flat 2%
    ACT/365F hazard (`R = 40%`), `hw1f_sigma = 0.02`, `a_r = 0.05`,
    `hazard_sigma = 0.03`, `a_h = 0.03`, `rho = -0.25`, callable at par on day
    181. Independent exact 2-factor OU lattice backward induction confirms
    `13,595 / 33,124` (`41.0%`) interior `(r, λ)` nodes exercise (straight PV
    `100.2354643084`, all-called PV `100.1373438014`, exact callable PV
    `99.8948587236`, option value `USD 0.340606`), verified against production
    LSMC (`4,000` antithetic estimators, `PRICING_BASE_ID_OFFSET = 20_000_000`).
  - **Standalone multi-curve amortizing ASW golden (`#28c`):**
    [usd_amortizing_multicurve_asw_ref.json](../data/pricing/published/bond/usd_amortizing_multicurve_asw_ref.json)
    generated by pure-Python 60-digit Decimal script
    [bond_asw_multicurve_reference.py](../generators/academic/bond_asw_multicurve_reference.py)
    verifies Par (`0.030466178254110642`) and Market (`0.031230198833289972`)
    multi-curve amortizing ASW spreads (USD-OIS 3.5% discount vs USD-SOFR-3M
    4.2% quarterly ACT/360 forward projection) and valuation-origin Periodic(2)
    OAS DV01 (`-0.14313465578325768`) to `1e-10` / `1e-7`.
  - **Merton buyer-claim calibration across intervening & ex-coupon settlement (`#4`):**
    Verified in `wave12_benchmarks.rs` on both an intervening coupon in
    `(as_of, quote_date]` (`J(140) = 98.834265774480` vs `H(140) = 102.800954332735`)
    and ex-coupon detachment (`ex_coupon_days = 5`, `J(140) = 98.743768587341`
    vs `H(140) = 102.708718704270`) solving `J(θ) - F·Q = 0` with mandatory
    `calibration_validation_tolerance_pv`.

### Owner Decisions #29 & #30 (Vendor screen grid & ASW conventions)

- **Decision #29:** Default uniform lognormal tree admission is exact
  integer placement `N × d = j × D` (`TreeGridPolicy::ExactNodes`) with no
  implicit `tree_steps` default; legacy fixed-step vendor screens (`bhccn`,
  `ibm`) opt into `TreeGridPolicy::SnappedSteps` in fixture wire config.
  Protected bond/bond-future fixtures carry explicit `settlement_calendar_id`
  on wire. Valuation-origin OAS (`J(s) - F·Q = 0`) applies whenever the
  discount curve covers `as_of` (`base_date <= as_of`), retaining
  settlement-origin OAS only for vendor curves anchored at settlement
  (`base_date > as_of`).
- **Decision #30:** The `4x`/1000 `lognormal_steps` heuristic is completely
  retired from Rust; unobserved `model_config.tree_steps` is set explicitly
  in vendor fixture wire (`bhccn`: `241`, `ibm`: `709`). The pre-existing
  `bhccn_10_2032_callable_bloomberg.json::asw_par` scheduled-maturity
  (`0.055491`, VALUATIONS-BONDS-13 §3) vs Bloomberg 2030-call-date (`0.053340`)
  convention difference (`max_abs_diff: 0.0022`) is documented in
  `goldens/known_discrepancies.json`. All Bloomberg `expected` values,
  `tolerances`, and existing discrepancy ceilings remain untouched.

The reconstructed S23 discount factors, spread and exercise conventions
remain unverified. The [existing reconciliation](../data/pricing/bloomberg/bond/RECONCILIATION.md)
records the pricing and evidence limitations. Neither the source
observations nor the USD 10 and 0.000005 acceptance thresholds change.
