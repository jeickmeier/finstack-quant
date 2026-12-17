# USD SOFR cap reconciliation

SWPM shows a USD 10 million, five-year cap struck at 3.66561%, with a May 2, 2026 trade and curve date and a May 5 valuation date. The screen NPV is **USD 258,327.94**. Finstack prices the recorded scalar Hull–White model at **USD 257,835.00**, a difference of USD 492.94. [SWPM](screenshots/usd_cap_5y_atm_black__main.png)

The cap fixes daily on the Treasury repo calendar (GT), accrues and pays on Federal Reserve days (FD), applies a one-day cutoff, and pays two business days after the adjusted accrual end. Curve 490 uses the preceding business day's 26 market quotes and piecewise quadratic instantaneous forwards. Its first payment discount factor is 0.99024751 against the displayed 0.990248. All 20 payment discount factors agree within 0.00000059. [Contract terms](screenshots/usd_cap_5y_atm_black__contract_detail_1.png) · [Curve 490](screenshots/usd_cap_5y_atm_black__curve.png) · [SWDF interpolation settings](https://documents1.worldbank.org/curated/en/945201650291497342/pdf/Romania-Advisory-Services-for-the-Establishment-of-a-Framework-for-the-Use-of-Derivatives-and-the-Execution-of-Swap-Transactions-in-Romania-Derivatives-Execution-Guidelines.pdf#page=21)

The [20 observations](usd_cap_5y_atm_black__cashflows.csv) transcribe the payment dates, accrual days, intrinsic values, time values and total PVs from the [SWPM cashflow screen](screenshots/usd_cap_5y_atm_black__cashflows.png). The first four caplets contribute **+USD 4,870.08** of error and the other sixteen contribute **−USD 5,363.02**. The absolute PV differences sum to USD 10,233.11. Of the USD 492.94 net shortfall, USD 3.43 comes from intrinsic value and USD 489.51 comes from time value. The first four caplets appear below. Advancing only the discount normalization to May 5 and keeping the option clock at May 2 gives USD 258,473.77.

| Payment | SWPM PV (USD) | Finstack PV (USD) |
|---|---:|---:|
| Aug 10, 2026 | 2,302.52 | 2,827.01 |
| Nov 10, 2026 | 4,454.17 | 5,608.41 |
| Feb 10, 2027 | 6,462.48 | 7,974.10 |
| May 10, 2027 | 7,482.39 | 9,162.12 |

The captured VCUB grid quotes ATM normal swaption volatilities by expiry and underlying swap tenor. The capture omits Bloomberg's stripped overnight optionlet quotes and fitted Hull–White parameters. The fixture supplies historical mean reversion 0.0342, scalar volatility 0.0102198114667328, and a separate derived normal optionlet strip. Calibrating scalar volatility solely to the aggregate Bachelier premium of that retained strip at the native option fixing dates gives 0.00981234920418 and USD 247,584.02. [VCUB](screenshots/usd_cap_5y_atm_black__vol_cube.png)

**Additional Bloomberg data required.** Obtain the same snapshot's calibration instruments, stripped overnight optionlet quotes or fitted mean reversion and volatility schedule, model clock, and treatment of compounding and payment lag. Finstack uses a first-order Normal approximation for the compounded coupon. The screen identifies the model and Normal convexity setting but omits the numerical method. The [term-index calibrator](../../../../../../../calibration/src/hull_white/cap_floor.rs) excludes compounded overnight coupons. Using the displayed market value to fit sigma would invalidate the price comparison and leave large errors along the schedule.

SWPM reports **market-normal-volatility vega of USD 2,659.46 per basis point**. Reproducing that measure requires bumped market quotes and the mapping from quotes into model parameters. The native curve DV01 is USD 2,165.73 against the screen magnitude of USD 2,158.57. [SWPM risk](screenshots/usd_cap_5y_atm_black__main.png)

## Native model checks

The [cashflow test](../../../../../../../../scripts/tests/test_bloomberg_rates_fixtures.py) independently computes compounded daily growth from the calibrated discount factors and fixing calendar. It combines all uses of a cutoff fixing, then propagates exposures backward through independent Hull–White state innovations. For growth payoff mean `m`, growth standard deviation `σ b`, payment discount factor `D` and face `N`, the derivative per 0.01 of short-rate sigma is `0.01 N D b φ(m / (σ b))`. Summing gives **USD 251,594.68382787**. Rust and Python compare against this analytical reference. The USD 0.05 absolute allowance covers truncation from the production ±1 bp difference. Extrapolating separate ±0.25 and ±0.5 bp differences checks the derivative independently.

Run `uv run pytest -s scripts/tests/test_bloomberg_rates_fixtures.py -k swpm_cap` to recompute the reference and print each payment's discrepancy. The native caplet and total checks run unconditionally. The external NPV remains unresolved. With `GOLDEN_IGNORE_NON_EXECUTABLE=1` or once aggregate PV meets the existing tolerance, every individual caplet must also meet that tolerance against its own observed PV.
