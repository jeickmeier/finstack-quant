# Econometrics reference panels

The quarterly panels use the dated observations in [the Juniper archive](../../examples/quarterly_borrower.json). Fiscal periods are quarter indices. The September 2025 review admits releases through day 20360, inclusive. Macro columns give output growth, cost growth and the rate as decimals, in that order. Free cash flow is in USD.

The following calculations were done offline. Tests read the panels and compare the production results in their reported units.

| File | Reference method |
| --- | --- |
| `quarterly_borrower_inputs.json` | First releases for quarters 8040 through 8101. NumPy least squares on the first two months of each bridge, 49 expanding forecast errors and a VAR with one lag and an intercept. The [bridge](../golden/bridge.R) and [conditional forecast](../golden/conditional.R) worksheets specify the timing and conditioning conventions. |
| `quarterly_forecasts.json` | NumPy SVD for the September and December histories. A five-quarter block Gaussian solve gives the joint covariance and means through 8106. The downside case fixes two output observations, one cost observation and one rate. The news and realized panels keep revisions separate from changes in the fitted parameters. |
| `quarterly_factor_releases.json` | Orders and inputs use the same month of the preceding quarter as the base, dated when both observations were available. Eleven quarter closes from 8092 through 8102 have first-release outcomes, R QR bridge estimates and forecasts from the [dense Gaussian factor model](../golden/factors.R). |
| `quarterly_lag_archive.json` | NumPy SVD fits of output on an intercept and its first or second lag using expanding first-release samples. The delayed case withholds the prior quarter at the current decision. The [calibration worksheet](../golden/calibration.R) specifies the holdout and type-7 quantiles. Width and the two pinball losses are averages over the eleven holdout decisions. |
| `quarterly_mixed_panel.json` | Eleven active issuers with 62 observations each. The independent R `nlme::lme` fit uses REML with an issuer intercept and fixed effects for output, sector, their interaction, cost and rate. Spruce is the unseen issuer. |
| `investment_credit.json`, `investment_credit_downside.json` | Independent Newton solutions for competing risks and ordered probit, followed by exposure and transition paths. The second file holds the expanded panel's downside paths; the first holds all fits and remaining paths. The [investment study](../../examples/investment/README.md) documents the two populations, row layout, risk conventions and numerical budgets. |
| `investment_fit_controls.json` | The file records the enumeration, conjugate Bayesian update and count-based likelihood references for the small investment examples. |
