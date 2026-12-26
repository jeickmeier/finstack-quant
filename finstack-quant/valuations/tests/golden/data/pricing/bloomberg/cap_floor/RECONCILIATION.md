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

SWPM reports **market-normal-volatility vega of USD 2,659.46 per basis point**. Reproducing that measure requires bumped market quotes and the mapping from quotes into model parameters. The native curve DV01 is USD 2,165.73 against the screen magnitude of USD 2,158.57. The 0.05% comparison fails; the [discrepancy ledger](../../../../known_benchmark_discrepancies.json) bounds the gap while the bump conventions are reconciled. [SWPM risk](screenshots/usd_cap_5y_atm_black__main.png)

## Native model checks

The [HW1F reconciliation CSV](../../../../fixtures/usd_cap_5y_atm_black__hw1f.csv) records the Curve 490 analytical HW1F caplet breakdown as a regression pin alongside the separate [SWPM observations](usd_cap_5y_atm_black__cashflows.csv) (which remain the authoritative Bloomberg market comparison). The Curve 490 analytical HW1F calculation follows these steps:

1. For each Treasury repo fixing interval of ACT/365F length `h`, use the discount factor ratio `R` from fixing to next business day. For each use of that fixing, weight the interval by actual accrual days divided by fixing interval days, `w`. Multiply the daily factors `g = 1 + w (R − 1)` to obtain growth `G`. Group all uses of the cutoff fixing and sum their log growth loadings `w R (1 − exp(−κh)) / (κ g)`.
2. Work backward from the last fixing to valuation, starting with zero exposure and variance. Add each fixing's loading to exposure `E`. Over the preceding ACT/365F interval `t`, add `E² (1 − exp(−2κt)) / (2κ)` to variance, then multiply exposure by `exp(−κt)`.
3. Set `b = G √variance`, `m = G − 1 − strike × days / 360` and `z = m / (σ b)`. Use the payment discount factor relative to valuation `D` and face `N`. The normal growth payoff is `N D (m Φ(z) + σ b φ(z))`. Its derivative per 0.01 of short-rate sigma is `0.01 N D b φ(z)`.

The totals are **USD 257,834.9977767918** and **USD 251,594.68382787 per 0.01 sigma**. The USD 0.000001 PV allowance covers floating-point accumulation. The USD 0.05 vega allowance covers truncation from the production ±1 bp difference.

Run `uv run pytest scripts/tests/test_bloomberg_rates_fixtures.py -k swpm_cap` to compare the native cap and each caplet with the stored HW1F values, check each payment's recorded difference from SWPM and print the payments outside the NPV tolerance (add `-s` to see them). The [discrepancy ledger](../../../../known_benchmark_discrepancies.json) bounds the aggregate NPV gap. With `GOLDEN_IGNORE_NON_EXECUTABLE=1`, or once aggregate PV meets the existing tolerance, every caplet must also meet that tolerance against its own observed PV. The last column is the signed difference between each offline HW1F reference and the corresponding transcribed SWPM observation, in USD. The [test](../../../../../../../../scripts/tests/test_bloomberg_rates_fixtures.py) checks the native prices against the independent HW1F references; outside strict mode it does not require the scalar-HW1F prices to match SWPM, because the captured material omits the calibration inputs needed to reproduce Bloomberg's optionlet strip. A missing, non-finite or changed payment date or accrual period fails independently.

The early and later caplets require different changes to volatility. Solving separately for the scalar sigma consistent with each screen observation in the offline calculation gives 82.02–84.11 bp for the first four and 106.01–107.45 bp for the next four. These are diagnostics only. The test inputs retain the archived parameter.

## Independent follow-up

The [conditional Gaussian calculation](../../../../../../../../docs/vendor-reconciliation/cap.md) quantifies nonlinear compounding and delayed payment at the recorded calibration. Both effects together move the price farther from SWPM. C1 and all 20 payment comparisons remain open.
