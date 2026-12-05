# USD SOFR cap reconciliation

SWPM shows a USD 10 million, five-year cap struck at 3.66561%, with a May 2, 2026 trade and curve date and a May 5 valuation date. The screen NPV is **USD 258,327.94**. Finstack prices the recorded scalar Hull–White model at **USD 257,835.00**, a difference of USD 492.94. [SWPM](screenshots/usd_cap_5y_atm_black__main.png)

The cap fixes daily on the Treasury repo calendar (GT), accrues and pays on Federal Reserve days (FD), applies a one-day cutoff, and pays two business days after the adjusted accrual end. Curve 490 uses the preceding business day's 26 market quotes and piecewise quadratic instantaneous forwards. Its first payment discount factor is 0.99024751 against the displayed 0.990248. All 20 payment discount factors agree within 0.00000059. [Contract terms](screenshots/usd_cap_5y_atm_black__contract_detail_1.png) · [Curve 490](screenshots/usd_cap_5y_atm_black__curve.png) · [SWDF interpolation settings](https://documents1.worldbank.org/curated/en/945201650291497342/pdf/Romania-Advisory-Services-for-the-Establishment-of-a-Framework-for-the-Use-of-Derivatives-and-the-Execution-of-Swap-Transactions-in-Romania-Derivatives-Execution-Guidelines.pdf#page=21)

Across all 20 caplets, the absolute PV differences sum to USD 10,233.11. The first four appear below. Advancing only the discount normalization to May 5 and keeping the option clock at May 2 gives USD 258,473.77. Finstack uses a first-order normal approximation to compounded overnight rates under Hull–White. SWPM identifies the model and normal convexity setting but omits its numerical treatment of the compounded payoff. [Cashflow screen](screenshots/usd_cap_5y_atm_black__cashflows.png)

| Payment | SWPM PV (USD) | Finstack PV (USD) |
|---|---:|---:|
| Aug 10, 2026 | 2,302.52 | 2,827.01 |
| Nov 10, 2026 | 4,454.17 | 5,608.41 |
| Feb 10, 2027 | 6,462.48 | 7,974.10 |
| May 10, 2027 | 7,482.39 | 9,162.12 |

The captured VCUB grid quotes ATM normal swaption volatilities by expiry and underlying swap tenor. The capture omits Bloomberg's stripped overnight optionlet quotes and fitted Hull–White parameters. The fixture supplies historical mean reversion 0.0342, scalar volatility 0.0102198114667328, and a separate derived normal optionlet strip. Calibrating scalar volatility solely to the aggregate Bachelier premium of that retained strip at the native option fixing dates gives 0.00981234920418 and USD 247,584.02. [VCUB](screenshots/usd_cap_5y_atm_black__vol_cube.png)

SWPM reports market-normal-volatility vega of USD 2,659.46 per basis point. The fixture's USD 252,165.81 reference measures a historical Finstack sensitivity per 0.01 of Hull–White short-rate volatility. The current value on that parameter axis is USD 251,594.65. Reproducing Bloomberg's market-vega axis requires its mapping from market quotes into model parameters. The native curve DV01 is USD 2,165.73 against the screen magnitude of USD 2,158.57. [SWPM risk](screenshots/usd_cap_5y_atm_black__main.png)
