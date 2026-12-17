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
| OAS | 476.9354 bp | 477.1 bp |
| Holder option value in USD | −19,504.69 as of May 1 | −19,800 at May 5 settlement |
| Option-free yield | 8.82219% | 8.815% |

The table rounds for readability. The comparisons use the native results
at full precision. The holder value and option-free yield remain outside
the original USD 10 and 0.000005 decimal yield tolerances respectively.
The holder value compares different dates, so the residual includes the
effect of settlement. The [fixture check](../../../../../../../../scripts/tests/test_bloomberg_rates_fixtures.py)
pins the screen references and checks the callable YTM and OAS directly.

## Additional Bloomberg data needed

Even at a fixed 477.1 bp spread, the straight clean price is 105.34079.
The discrepancy therefore survives removal of the call rights. Obtain the
dated S23 discount factors, pillar quote type, interpolation, compounding
and coupon payment adjustments. The reconstruction currently interprets
the displayed yields as semiannual zeros and interpolates log discount
factors linearly.

The [call terms](screenshots/bhccn_10_2032_callable__call_schedule.png)
allow partial calls and require at least ten days' notice. The current
tree contract models the exercise windows and strikes. Confirm the OAS1
notice, partial exercise and lattice settings before attributing the
remaining difference to exercise modeling. Both screen comparisons remain
unresolved.
