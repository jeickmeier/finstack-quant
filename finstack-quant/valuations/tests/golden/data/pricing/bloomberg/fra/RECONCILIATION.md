# Bloomberg SWPM regular FRAs

All six tickets receive fixed on 10 million and pay one net amount on the
adjusted accrual start. The curve and valuation dates differ. May 2 quotes
are valued on May 5, 2026. December 16 quotes are valued on December 18, 2026.

## What the trades isolate

| Capture | Reset | Accrual | Days | Strike (%) | Screen payment | Screen NPV | Reconstructed NPV |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| May USD 2×5 | Jul 1 | Jul 6 – Oct 6 | 92 | 3.643704 | −0.01 | −0.01 | −0.0083 |
| December USD 2×5, initial solve | Feb 16 | Feb 18 – May 18 | 89 | 4.526182 | 0.00 | 0.00 | 0.0485¹ |
| December USD 2×5, repriced | Feb 16 | Feb 18 – May 18 | 89 | 4.526182 | −19.48 | −19.34 | −19.3362 |
| December USD 2×5, higher strike | Feb 16 | Feb 18 – May 18 | 89 | 5.000000 | 11,564.71 | 11,480.23 | 11,480.2347 |
| December USD 3×6 | Mar 16 | Mar 18 – Jun 21 | 95 | 4.526182 | −2,122.45 | −2,099.75 | −2,099.7749 |
| December EUR 2×5 | Feb 16 | Feb 18 – May 18 | 89 | 3.008377 | 0.00 | 0.00 | 0.0934 |

May accrues in 2026 and December trades accrue in 2027. The historical
[May fixture](usd_fra_3x6.json) has a 3×6 filename but the ticket is 2×5.
Its old flat projection made the rounded strike and forward identical.
Preserving the six-place percent strike and rebuilding the forward restores
the small negative payment.

¹ The initial USD par solve has no contemporaneous curve strips. Its
[conditional check](usd_fra_2x5_par_20261216.json) uses the displayed market rate
(4.52618%) and discount (0.99269) independently of the 4.526182% strike.
The subsequent cashflow tab has the same strike and a refreshed reset of
4.52698%. Combining those two captures
would erase the −19.34 reprice. All three refreshed USD tickets use one
market snapshot. Increasing the strike changes the payment by 11,584.19 and
NPV by 11,499.57. The 3×6 tests the June 18 holiday roll to June 21.

## Market and settlement

Each complete market stores the displayed mid quotes as dated ACT/360
periods in the projection curve's `short_rate_quotes`. The
[calibration provider](../../../../../../../calibration/src/recalibration/rates/short_rate.rs)
rebuilds the primary strip on an ACT/365F clock. It checks that the unshifted
discount and projection factors reproduce the supplied snapshot before
shifting any quotes. The [strip solver](../../../../../../../calibration/src/recalibration/rates/short_strip.rs)
fits the smooth forward spline jointly, including overlapping serial forwards.
The short-end construction is inferred from the captures. The full Bloomberg
bootstrap is unknown.

The tests load the snapshots and call the valuation API directly.
[Cashflow references](cashflows.csv) include the ACT/360 fractions for
the displayed accrual days and the settlement factors from the tickets.
The 5% reprice shares its factor with the simultaneous USD 2×5 capture.

- Both USD markets use 15 visible weekly and monthly 490 quotes through a year.
- USD projection uses the 559 three-month cash quote and the six-month
  zero-basis swap against 490. The standard basis-swap pricer values the
  overnight leg with two business days of payment delay and the term
  coupons with no delay. The swap has two regular unadjusted quarters.
  A constant spread applies over 490 at each projection knot within a quarter.
  The second spread extends through the June roll. Projection factors are
  log-linear between knots.
- The EUR ticket selects 201 on both legs. Its cash and overlapping futures
  quotes reproduce the 0.994972 discount factor. The 514 tab is auxiliary.

For receive-fixed, payment is `N a (K − F) / (1 + F a)`, where `a` is
days/360. PV multiplies this by `D(start) / D(valuation)`. The projection
curve supplies `1 + F a = P(start) / P(end)` before fixing. The exported
cashflow is the net settlement with no principal exchange. The advance
settlement formula can be checked against [Strata's ISDA calculation](https://github.com/OpenGamma/Strata/blob/main/modules/pricer/src/main/java/com/opengamma/strata/pricer/fra/DiscountingFraProductPricer.java)
and [QuantLib's FRA implementation](https://github.com/lballabio/QuantLib/blob/master/ql/instruments/forwardrateagreement.cpp).

## Quote risk and direct curve risk

The runners request the existing metric keys through `price_instrument`.
Only metric names enter the request. The tests replace reference numbers
with NaN in memory and compare both runners with the public API. Cashflow
checks use `instrument_cashflows`.

[SWPM's risk definitions](https://pdfcoffee.com/bloomberg-swpm-pdf-free.html)
describe symmetric bumps. The complete fixtures select the 10 bp half-width
with `metric_pricing_overrides.bump_config.rate_bump_bp`. The first derivatives
use down minus up divided by the full width. Gamma is the second difference
divided by the squared half-width, in currency per bp squared.

| Capture | BR01 (`pv01`) | `dv01` | `gamma` | Direct `forward_pv01` |
| --- | ---: | ---: | ---: | ---: |
| May USD 2×5 | 251.51 | 337.37 | 0.04 | −250.48 |
| December USD 2×5, repriced | 242.47 | 326.89 | 0.04 | −242.05 |
| December USD 2×5, higher strike | 242.75 | 327.47 | 0.04 | −242.33 |
| December USD 3×6 | 257.72 | 506.97 | 0.08 | −257.44 |
| December EUR 2×5 | — | 244.12 | 0.02 | −242.61 |

- For a distinct basis curve, `pv01` shifts term cash and basis spreads
  together at fixed overnight rates. It measures BR01. With no independent
  term basis, `pv01` remains the direct projection sensitivity.
- With a short strip, `dv01` and `gamma` move the primary quotes. For USD,
  the overnight curve moves and the term curve refits at unchanged cash
  and basis quotes. For EUR the same 201 strip drives both roles. The
  different responses of the second term coupon to the two shifts explain
  why the USD 3×6 shows the widest gap.
- The initial USD solve displayed BR01 242.47, DV01 326.89 and gamma 0.04.
  Its contemporary quotes are unavailable, so the fixture checks only
  prices and signed direct sensitivities. Without a short strip, DV01
  measures the gain on a parallel rise in both curves. Direct projection
  and bucketed risk always retain the rising-rate convention. The declared
  shock bases distinguish these from quote risk in portfolio totals.
- Direct projection references use the displayed rate and settlement
  discount, with a continuous shift on ACT/365F. A published fixing leaves
  only discount risk. A settled FRA has no curve risk.

## Precision and checks

All limits are absolute. Displayed quote risks allow 0.005 currency units,
half a display tick. Direct factor risks allow 0.00014 for rounded
discounts and rates or 0.000001 for the conditional input check. Rates
allow 0.00000005 in decimal units. Payments and PV use half a cent except
where input precision limits the comparison.

- The initial USD solve allows five cents. The displayed market rate is
  0.000002 percentage points below the strike. Using the strike as the
  projection input would force zero value.
- USD 3×6 has a three-cent regression limit. A half tick of the six-month
  OIS alone moves payment by about 24 cents.
- EUR 2×5 has a 14-cent limit. Moving each displayed cash and futures
  quote by half a tick (0.000005 percentage points) and summing absolute
  payment effects gives about 0.1343 before display rounding.

The screenshot links in each JSON identify the exact source for that ticket.

```sh
GOLDEN_IGNORE_NON_EXECUTABLE=1 GOLDEN_FIXTURE_FILTER=bloomberg/fra/ mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_from_existing_json_files --integration valuations --slow
mise run python-build
GOLDEN_IGNORE_NON_EXECUTABLE=1 uv run --no-sync pytest finstack-quant-py/tests/golden/test_pricing.py scripts/tests/test_bloomberg_rates_fixtures.py -k fra
```
