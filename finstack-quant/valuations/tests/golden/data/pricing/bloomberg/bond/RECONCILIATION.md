# BHCCN callable bond on OAS1

The [Bloomberg screen](screenshots/bhccn_10_2032_callable__oas.png) quotes
103.3975 clean on USD 1 million for May 5, 2026 settlement. It shows a
holder option value of −1.98 per 100, option-free yield of 8.815%, OAS of
477.1 bp over S23 and lognormal volatility of 22.23%.

## Native pricing comparison

The [fixture](bhccn_10_2032_callable_bloomberg.json) uses May 1 as the
valuation date and a two-business-day lag to May 5. Both runners pass the
original instrument, model and date to the standard pricer. Its `ytm`
uses the callable price. Its `option_free_ytm` uses the street yield solver
on the straight bond's settlement price at the same fitted OAS.

| Measure | Finstack | Bloomberg |
| --- | ---: | ---: |
| OAS | 476.8273 bp | 477.1 bp |
| Holder option value in USD | −19,533.71 as of May 1 | −19,800 at May 5 settlement |
| Option-free yield | 8.82160% | 8.815% |

The table rounds for readability. The comparisons use the native results
at full precision. The holder value and option-free yield remain outside
the original USD 10 and 0.000005 decimal yield tolerances respectively.
The [discrepancy ledger](../../../../known_benchmark_discrepancies.json) bounds both
gaps and the OAS difference. OAS is compared at half the 0.1 bp display
increment; the wider warning bound is not a passing tolerance. A larger
gap fails, and so does any ledger entry whose comparison now passes.
The holder value compares different dates, so the residual includes the
effect of settlement. The [fixture check](../../../../../../../../scripts/tests/test_bloomberg_rates_fixtures.py)
pins the screen references and checks the callable YTM directly. The shared
golden harness compares OAS and reports the bounded discrepancy.

## Payment dates and display precision

The [YAS payment schedule](screenshots/bhccn_10_2032_callable__cashflows.png),
[YAS present values](screenshots/bhccn_10_2032_callable__present_values.png)
and [ASW cashflows](screenshots/bhccn_10_2032_callable__asw_cashflows.png)
all show April 15 and October 15, 2028 and April 15, 2029. These weekend
payments require unadjusted dates. Using Following had produced a
May 1 holder value of −USD 19,504.69 and an option-free yield of 8.82219%.

The option display has 0.01 price-point resolution, or USD 100 on this face.
Half a tick exceeds the USD 10 acceptance tolerance. As a separate check,
discounting twelve semiannual coupons of 5 per 100 and par at the rounding
endpoints of 8.815% (8.8145% and 8.8155%) with 160/180 of the first period
remaining gives straight clean prices of 105.38474 and 105.38003. Compared
with 103.3975, the implied settlement holder value lies between −USD 19,872.38
and −USD 19,825.32. Even at settlement, that interval misses the narrow
−USD 19,800 ± 10 test band. The screen can display both rounded values.

## Additional Bloomberg data needed

Obtain the full-precision straight price and option value on the same date,
dated S23 discount factors, pillar quote type, interpolation and spread
compounding. The reconstruction treats the displayed yields as semiannual
zeros and interpolates log discount factors linearly. The unadjusted
payments are visible on YAS and ASW. Confirm the corresponding OAS1 setting.

The [call terms](screenshots/bhccn_10_2032_callable__call_schedule.png)
allow partial calls and require at least ten days' notice. The current
tree contract models the exercise windows and strikes. Confirm the OAS1
notice, partial exercise and lattice settings before attributing the
remaining differences to exercise modeling.

## Independent follow-up

The [bond controls](../../../../../../../../docs/vendor-reconciliation/bond.md) separate the settlement yield inversion from the option-free price. The [grid experiment](../../../../../../../../docs/vendor-reconciliation/bond-grid.md) records why exact event placement and strict exercise could not be deployed against this snapshot. B1 and B2 retain their original observations and limits.
