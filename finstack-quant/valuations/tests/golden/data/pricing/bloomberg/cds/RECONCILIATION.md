# IBM senior CDS on May 2, 2026

The [CDSW trade](screenshots/cds_5y_par_spread__main.png) buys USD 10 million
of protection at 60.5000 bp with a 100 bp coupon, 40% recovery and June 20,
2031 maturity. The ISDA Standard Upfront Model (I) uses the deal's single
conventional spread. The separate [CDSD curve](screenshots/cds_5y_par_spread__credit_curve.png)
shows 57.00 bp at five years. It provides context only.

## Price and dates

The [S531 Mid curve](screenshots/cds_5y_par_spread__swap_curve.png) uses
`USD-ISDA-OIS` with four deposits, fifteen swaps and log-linear discount
factors. The screenshot tooltip hides the three-year rate. The fixture
retains its previous 3.6810% input for that point.

Protection pays at modeled default. Counting three business days from
Saturday, May 2 gives Wednesday, May 6, the CDSW **Cash Calculated On**
date. The screen separately reports **Cash Settled On** May 7. The price
conversion uses May 6. See the [ISDA converter specification, pp. 3–4](https://cdsmodel.com/assets/cds-model/docs/ISDA%20Standard%20CDS%20Contract%20Converter%20Specification%20-%20Sept%204%2C%202009.pdf#page=3).

- The price of 101.81992197 gives buyer principal
  `P = 10,000,000 × (1 − price / 100) = −181,992.197` USD.
- March 20 through May 2 includes 44 coupon days. Accrued premium is
  `−100,000 × 44 / 360` USD. The invoice rounds to −194,214 USD.
- The first deposit spans May 5 to June 5. The four-day discount factor
  is `D = (1 + 0.03644 × 31 / 360)^(−4/31)`. The clean mark is `D × P`
  because both the invoice and accrued rebate use the same cash date.
- The native default exposure is `6,000,000 − D × P`. The screen displays
  `6,000,000 − P`. Jump to default is a separate check of the payout
  less the 43 days of accrued premium preceding trade day.

## Risk references

An independent reference run used Finstack to bootstrap S531 and
QuantLib 1.43 to fit a flat hazard at Saturday close for each shock.
The ISDA engine used the half-day bias and piecewise forwards. The
JSON stores the central changes in valuation-date PV rounded to USD cents.
The settlement measures below explain the screen differences.

| Shock | Native target (USD) | CDSW check (USD) |
| --- | ---: | --- |
| Spread ±1 bp | 4,680.92 | +1 bp change in principal, 4,680.88 |
| All S531 quotes ±1 bp | 46.10 | Central change in principal, 45.91 |
| Recovery ±1 percentage point | 76.03 | Central change in PV, 76.03 |

## Reproduce

The Rust and Python runners compare the seven JSON targets directly with
the native price and metrics. The Python check also prices an unlabelled
trade built with `CreditDefaultSwap.from_convention`. Screen cash amounts
are archived observations. Neither runner derives a cash measure from PV.

Run from the repository root with the Python extension built.

```sh
GOLDEN_IGNORE_NON_EXECUTABLE=1 GOLDEN_FIXTURE_FILTER=bloomberg/cds/ mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_from_existing_json_files --integration valuations --slow
GOLDEN_IGNORE_NON_EXECUTABLE=1 PYTEST_ADDOPTS='-k cds_5y_par_spread' mise run python-test-file -- finstack-quant-py/tests/golden/test_pricing.py
```
