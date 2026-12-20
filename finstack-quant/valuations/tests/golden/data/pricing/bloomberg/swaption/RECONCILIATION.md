# Bloomberg SWPM USD SOFR swaptions

The [21:44 receiver](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__main.png)
has the same 4.410123% strike as the earlier ATM receiver. Its forward moved
to 4.419721%. Replaying its own curve and volatility reproduces all 28 visible
key rates, their total and the underlying swap DV01 to the displayed cent.

## What the risk screen measures

The [Risk settings](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__risk.png)
show **Crv Instr.**, **10.00 bp**, **Constant IBOR Fixing** and no IMM adjustment.
These options have no historical resets. The normal USD overnight swaption
default now uses a central 10 bp shift for rate risk. On a calibrated market
Finstack shocks the input quotes and rebuilds the shared SOFR discount and
projection curve. A curve snapshot without calibration inputs only supports
direct curve shifts. Configuration and explicit trade bumps take precedence.

- Finstack reports USD per **1 bp increase**, using the difference between
  the up and down valuations divided by 20. SWPM shows the opposite sign.
  The fixtures store the screen sign in `screen_dv01` and the native sign in
  `expected`. The runners compare native results directly.
- Parallel DV01 shifts all quotes together. Full Key Rate Risk shifts each
  quote independently and reports the sum. The two finite shifts need not
  give identical results for an option. The inferred replay holds the strike
  and normal volatility fixed. The fixing setting alone does not establish
  the volatility convention.

The previous 1 bp continuous zero-rate calculation gave −2,260.48 on the
earlier ATM receiver and +1,219.93 on the 5% payer. The following runs
isolate the choice of shift size on the same calibrated market. Both columns
are Finstack USD per bp up. The 10 bp setting reduces the largest absolute
DV01 difference across all six tickets from 1.018 to 0.0223 USD per bp.

| Ticket | ±1 bp quotes | ±10 bp quotes | SWPM in native sign |
| --- | ---: | ---: | ---: |
| Dec ATM receiver | −2,190.8410 | −2,191.1733 | −2,191.17 |
| Dec ATM payer | +2,057.9093 | +2,057.6193 | +2,057.62 |
| Dec 5% payer | +1,181.9323 | +1,182.9277 | +1,182.95 |
| Dec later receiver | −2,173.6185 | −2,173.9750 | −2,173.97 |

### Later receiver at 21:44

The [short end](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__curve_490.png)
and the [long end](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__curve_490_long.png)
agree from 5M through 10Y and show the same valuation. The curve has 32 quotes
through 50Y. The [key-rate table](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__key_rates.png)
shows 28 rows through 20Y. Only displayed rows have individual targets.
Adding the long end moved native 10Y risk from −0.00410 to −0.00556,
which rounds to the displayed cent after sign conversion.

| Sensitivity | SWPM USD/bp | Finstack USD/bp up |
| --- | ---: | ---: |
| Parallel DV01 | +2,173.97 | −2,173.975022 |
| Key-rate total | +2,173.77 | −2,173.767493 |
| 12M | −482.34 | +482.335991 |
| 6Y | +2,612.82 | −2,612.817030 |
| 10Y | +0.01 | −0.005560 |
| Underlying receiver swap | +4,245.99 | −4,245.992802 |

The ratio of the two native parallel DV01s is 0.5120063. It rounds to the
screen's hedge delta of 0.51201. This is a diagnostic comparison only.

## Six European options on USD 10 million

The December 16, 2026 prices are gross option NPVs with collateralized cash
settlement. Premium at expiry is selected. The May 2 ticket shows Price
(Cash) and retains its ISDA par-par mapping. Its source shows a 1Y×5Y ATM
receiver despite the previous 5Y×5Y OTM filename. Its Saturday valuation
uses the preceding Friday as the curve base.

| Ticket | Strike % | Normal bp | SWPM NPV | Native NPV | SWPM DV01 | Native DV01 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [May 1Y×5Y receiver](usd_swaption_1y_into_5y_receiver_atm_20260502.json) | 3.766225 | 88.80 | 155,363.65 | 155,360.30 | +2,250.50 | −2,250.4937 |
| [Dec 1Y×5Y ATM receiver](usd_swaption_1y_into_5y_receiver_atm_20261216.json) | 4.410123 | 102.73 | 174,347.95 | 174,346.53 | +2,191.17 | −2,191.1733 |
| [Dec 1Y×5Y ATM payer](usd_swaption_1y_into_5y_payer_atm_20261216.json) | 4.410123 | 102.73 | 174,348.07 | 174,346.74 | −2,057.62 | +2,057.6193 |
| [Dec 1Y×5Y 5% payer](usd_swaption_1y_into_5y_payer_5pct_20261216.json) | 5.000000 | 103.97 | 78,647.40 | 78,642.72 | −1,182.95 | +1,182.9277 |
| [Dec 2Y×5Y receiver](usd_swaption_2y_into_5y_receiver_atm_20261216.json) | 4.411965 | 98.94 | 227,481.57 | 227,479.28 | +2,140.27 | −2,140.2618 |
| [Dec 1Y×5Y later receiver](usd_swaption_1y_into_5y_receiver_20261216_2144.json) | 4.410123 | 102.77 | 172,323.03 | 172,325.56 | +2,173.97 | −2,173.9750 |

### Market and schedule assumptions

- The first four December tickets share [Curve 490](screenshots/usd_swaption_20261216__curve_490.png)
  through 10Y. The May curve extends through 12Y. Piecewise quadratic
  forwards approximate Smooth Forward (Cont). The inputs are quoted mid
  rates. Single-payment OIS through 12M use equivalent simple deposit
  quotes at accrual maturity since both legs have the same payment factor.
  The longer swaps use delayed payments. This mapping is inferred from the
  source curve and key rates.
- The [fixed](screenshots/usd_swaption_1y_into_5y_payer_5pct_20261216__leg1_pay_fixed.png)
  and [floating](screenshots/usd_swaption_1y_into_5y_payer_5pct_20261216__leg2_receive_float.png)
  legs are annual ACT/360 with modified following for accruals and payments
  and a two-business-day payment delay. December 20, 2031 rolls to December 22,
  giving final periods of 367 and 364 days. The other December trades assume
  the same conventions. FD maps to `usny` and GT to `sofr`. The [option](screenshots/usd_swaption_1y_into_5y_payer_5pct_20261216__option_detail.png)
  expires December 16, 2027 and settles December 20.
- The SOFR input uses zero lookback and ordinary daily compounding in arrears.
  We interpret the displayed one-day cutoff as using the final fixing once.
  Repeating the previous fixing worsened the cashflow and key-rate matches.
  The [5% underlying payer swap](screenshots/usd_swaption_1y_into_5y_payer_5pct_20261216__cashflows.png)
  has SWPM NPV −250,938.59 and native NPV −250,938.52. Principal exchanges
  offset. All five fixed coupons match to cents. The largest floating coupon
  difference is USD 2.08 on December 24, 2031.
- The [2Y receiver](screenshots/usd_swaption_2y_into_5y_receiver_atm_20261216__main.png)
  displays a yield value of 55.899 bp at 98.94 bp normal volatility. The
  ATM normal formula gives 55.8988 bp on [ACT/ACT ISDA](https://strata.opengamma.io/day_counts/#actualactual-isda)
  and 55.9355 bp on
  ACT/365F. This supports the inferred ACT/ACT default for normal USD
  overnight quotes without an explicit clock. Dated surfaces retain their
  stated clock and dated SABR cubes retain their ACT/365F calibration basis.
- The fixtures use SWPM normal volatility at the contractual strike. The
  [later absolute smile](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__vol_smile.png)
  shows 102.76 bp ATM and 103.94 bp at 5%. The earlier 5% ticket shows
  103.97 bp. Mixing these snapshots would change both the price and DV01.
  The [Black Vol vega matrix](screenshots/usd_swaption_1y_into_5y_receiver_20261216_2144__vega_matrix.png)
  total of 7,438.67 uses a different shock from the main ticket's normal
  vega of 1,696.52 per bp. The matrix, hedge delta, gamma and theta are
  recorded as observations only.

## DV01 tolerances and remaining vega difference

All six NPVs and all six parallel DV01s pass. The four revised absolute DV01
tolerances retain the previous discrepancy limits.
The May, later December and 2Y receivers allow USD 0.01 per bp. The 5% payer
allows USD 0.03 per bp. The December 1Y ATM pair, underlying swap, key-rate
total and all individual key rates retain USD 0.005 per bp.

In separate calibration runs, moving a single swap quote by ±0.000005
percentage points moved DV01 by about USD 0.0126 per bp for the May receiver
(6Y quote), 0.0107 for the 21:44 receiver (6Y) and 0.0092 for the 2Y
receiver (7Y). Each range includes the corresponding screen value.

The largest absolute DV01 difference is USD 0.02227 per bp on the 5% payer.
Moving its normal quote between the rounding endpoints of 103.965 and
103.975 bp gives native DV01s of +1,182.8913 and +1,182.9642. The screen
value lies inside this range. The fixtures retain the printed inputs.

The same endpoints move analytic normal vega only from 1,444.82 to
1,444.86 USD per bp. SWPM shows 1,445.08. The fixture stores 144,508
in the native unit of USD per 0.01 normal volatility.

A separate offline Bachelier calculation using the displayed forward,
underlying NPV and option NPV implies 103.97331 bp. At that volatility the
analytic sensitivity is USD 1,444.851 per bp. A one-sided 0.1% relative
volatility increase, normalized to one bp, gives USD 1,445.083 per bp.
This is a candidate explanation only. The screen does not establish the
shock size, direction or normalization. The test retains the observed quote
and requests the standard analytic vega.

To distinguish input rounding from the risk method, use one frozen market
for the 1Y×5Y 5% payer and keep the contractual strike unchanged.

1. Capture the base, +10 bp and −10 bp parallel Curve 490 instrument
   scenarios with constant fixing. Include NPV, ATM rate and implied normal
   volatility at the highest available precision. A change in implied
   volatility would test the fixed-volatility assumption.
2. Capture the definition or tooltip for **Vega (1bp)** on the normal
   ticket, including the shift direction and size if shown.

The [discrepancy ledger](../../../../known_non_executable.json) retains
only the 5% payer's vega for swaptions. Set `GOLDEN_IGNORE_NON_EXECUTABLE=1`
on either runner to report that comparison as a failure.
The [companion tests](../../../../../../../../scripts/tests/test_bloomberg_swaption.py)
call calibration, swaption forward, IRS valuation and cashflow methods
directly. Neither golden runner computes a price, rebuilds a Greek or
changes the result for these trades.

```sh
GOLDEN_FIXTURE_FILTER=bloomberg/swaption mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_bloomberg --integration valuations --slow
uv run --no-sync pytest -q scripts/tests/test_bloomberg_swaption.py finstack-quant-py/tests/golden/test_pricing.py -k swaption
```

## Independent follow-up

The [Curve 490 rebuild](../../../../../../../../docs/vendor-reconciliation/swaption.md) independently verifies the analytic vega and reprices fixed normal-volatility shifts. S1 remains open because the printed vega does not identify the shock and normalization.
