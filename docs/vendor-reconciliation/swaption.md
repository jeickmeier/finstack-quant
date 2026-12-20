# S1 · USD SOFR payer swaption vega

**Vendor comparison open.** On the [December 16, 2026 5% payer](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216.json), the [ticket](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/swaption/screenshots/usd_swaption_1y_into_5y_payer_5pct_20261216__main.png) shows USD 1,445.08 per bp. Its stored equivalent is USD 144,508 per 0.01 absolute normal volatility. The independently rebuilt analytic result is USD 144,483.74032971. The original USD 5 tolerance and USD 24.26 warning ceiling remain unchanged.

## Independent rebuild

The [offline worksheet](../../scripts/golden/quantlib/vendor_swaption.py) reads only the 25 original quote records. It has no engine dependency. Run `uv run --no-sync python scripts/golden/quantlib/vendor_swaption.py` outside test execution. The [fixed controls](../../finstack-quant/valuations/tests/fixtures/vendor_swaption.json) used QuantLib 1.44.1, NumPy 2.5.5 and CPython 3.14.9. The input conventions are those of the archived curve and ticket. The worksheet cannot establish Bloomberg's proprietary interpolation or risk settings.

1. Use December 16 as the curve origin and December 18 as spot. The 15 equivalent deposits through 12 months fix the log discount change from spot to each adjusted maturity using simple ACT/360 interest. For each of the ten swaps from 18 months to ten years, set the discounted floating leg minus fixed leg to zero. Use the last delayed payment as each swap knot.
2. Use a natural cubic spline in negative log discounts with zero at the origin. Solve all 25 equations jointly in these coordinates. Start with a 4% continuously compounded rate on ACT/365F. Eight Newton steps with a centered Jacobian increment of 0.000001 gave absolute equation residuals below 1e−15. An independent numerical sensitivity check using six iterations and an increment of 0.00001 changed the forward by less than 1e−16, annuity by less than 2e−15 and all three premiums by less than USD 0.000000002.
3. Generate annual dates backward from contractual maturity. Use Federal Reserve modified following for fixed accruals and two additional business days for payment. Apply SOFR modified following to overnight observation boundaries. The short front period of the 18-month calibration swap ends June 18, 2027 for fixed accrual and June 21 for SOFR. The distinction matters around Juneteenth. The coupon pays June 22. For these fully projected overnight periods, use the ratio of discount factors across the observation interval minus one as compounded growth.
4. Apply the resulting curve to the December 20, 2027 through December 20, 2032 swap. The fixed periods contain 366, 365, 365, 367 and 364 days. The collateralized cash annuity is the sum of the discounted ACT/360 weights. The forward is the discounted growth sum divided by that annuity. The worksheet gives **4.254085541829459** and **0.044101234761095204**, respectively.
5. December 16, 2027 expiry gives one year. Use the printed strike and quote without recentering the ATM pair. QuantLib's [BachelierCalculator](https://github.com/lballabio/QuantLib/blob/v1.44/ql/pricingengines/bacheliercalculator.cpp) supplies the price, forward delta and gamma, and analytic normal vega. Apply the USD 10 million notional and annuity once, with vega scaled to 0.01. Premium at expiry does not change the requested gross option NPV.

| Ticket | Strike | Normal volatility | NPV, USD | Analytic vega, USD per 0.01 |
| --- | ---: | ---: | ---: | ---: |
| Payer | 5% | 103.97 bp | 78,642.715368 | 144,483.740330 |
| ATM payer | 4.410123% | 102.73 bp | 174,346.737401 | 169,713.458708 |
| ATM receiver | 4.410123% | 102.73 bp | 174,346.534860 | 169,713.458708 |

The additional controls use absolute budgets of 2e−12 for the decimal forward and 2e−10 for the annuity to cover solver and schedule accumulation error. At these inputs the largest absolute delta is below 22 million, gamma below 1.7 billion and annuity above 4.25. Propagating those input budgets through the normal formula gives less than USD 0.0001 for premium or scaled vega, 0.01 for forward delta and 1 for forward gamma. The same budgets cover the four neighboring quote scenarios. These are additional controls on the quoted model, independent of the SWPM acceptance criteria.

## Sensitivity and remaining uncertainty

The [native tests](../../finstack-quant/valuations/tests/golden/vendor_swaption.rs) call the standard calibration and pricing routes, check each Greek individually and in both bundle orders, and reprice the 5% strike after independently specified positive and negative quote shifts. A 0.1% relative shift of the printed quote corresponds to 0.10397 bp. A separate pair of shocks moves the quote by one full basis point. Each result is checked as a raw NPV against QuantLib. The tests never compute a derivative from shocked prices.

The resulting offline differences use the printed 103.97 bp as the center. For each pair the forward and backward differences divide by the one-sided shift and the central difference divides by the full distance between the shifted quotes. All three are normalized to USD per bp.

| Normal quote shift | Forward | Backward | Central |
| --- | ---: | ---: | ---: |
| 0.10397 bp | 1,445.069735 | 1,444.604657 | 1,444.837196 |
| 1 bp | 1,447.054951 | 1,442.581446 | 1,444.818198 |

The [original reconciliation](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/swaption/RECONCILIATION.md#L137) also investigated a one-sided normalized shift at an inferred, unrounded volatility. That different experiment reproduced the displayed cents. It did not establish the actual shock direction, size, smile response or normalization. The independent analytic check supports keeping the [Rust quote Greek](../../finstack-quant/valuations/rates/src/swaption/metrics/cash_greeks.rs) unchanged. S1 remains unresolved pending same-snapshot risk evidence.
