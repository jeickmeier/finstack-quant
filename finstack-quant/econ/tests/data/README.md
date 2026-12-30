# Econometrics test data

These files are inputs and saved results for the crate's own tests. Values produced
outside this repository belong to the [golden harness](../../../../goldens/README.md),
and the worksheets behind constants written in a test are in
[tests/reference](../reference/EVIDENCE.md).

## Quarterly panels

The quarterly panels use the dated observations in [the Juniper archive](../../examples/quarterly_borrower.json). Fiscal periods are quarter indices. The September 2025 review admits releases through day 20360, inclusive. Macro columns give output growth, cost growth and the rate as decimals, in that order. Free cash flow is in USD.

## How the controls are used

The JSON fixtures preserve inputs and independently prepared expected values.
Tests call the production estimators and compare results in their reported units.
The Rust support files load fixed controls or construct model inputs.

| Control group | Consumers |
| --- | --- |
| Borrower inputs and forecasts | [Forecast kernels](../forecast/kernels.rs) feed the September inputs to the estimators and compare scenario moments and forecasts with `quarterly_forecasts.json`. |
| Factor releases | [Nowcast workflows](../forecast/nowcast_workflows.rs) compare release selection and factor estimates. |
| Lag archive | [Calibration tests](../../src/calibration/tests.rs) check forecast eligibility and interval recalibration. |
| Mixed panel | [Hierarchical model tests](../../src/hierarchical.rs) compare fitted effects and forecasts for known and new issuers. |
| Investment credit and downside | The [trace checker](investment/investment.py) compares exported credit paths with the two reference panels. |
| Investment fit controls | [Python investment tests](../../../../finstack-quant-py/tests/test_econ_investment.py) check the small fit examples against fixed references. |
| [Bootstrap](bootstrap.json) and [variants](bootstrap_variants.json) | [Regression tests](../regression/bootstrap_profile.rs) and [benchmarks](../../benches/econ.rs) share the [fixture loader](bootstrap_controls.rs). See [construction and draw order](bootstrap.md) for the unsampled first row and repeated zero-based indices. |
| [Structural model inputs](structural_controls.rs) | [Policy tests](../structural/policy.rs) and [structural benchmarks](../../benches/econ/structural.rs) share explicit equations and variable declarations. See [structural references](../reference/2026-12-30-structural.md) for the independent comparisons. |

## Other inputs

| File | Consumers |
| --- | --- |
| `model_search.json`, `penalty_path.json` | [Model search](../model_search.rs) |
| `moments.csv` | [Moment estimation](../moments.rs) and the Python and WASM callback tests |
| `panel_var.json` | [Panel VAR](../panel_var.rs). `panel_var_study.json` is the two-lag input of the benchmarks. |
| `roots.csv`, `panel_roots.csv` | [Unit root](../roots.rs) and [panel unit root](../panel_roots.rs) simulations |
| `stability_null.json` | [Stability](../stability.rs) null distribution inputs |
| `static_panel_grunfeld.json` | [Static panel](../static_panel.rs) and [panel error](../panel_errors.rs) models of the Grunfeld data |
| `adoption_coverage.txt` | [Adoption](../adoption.rs) Bernoulli panels |
| `conditional_covariance.json`, `conditional_variance_returns.txt` | [Covariance](../conditional_covariance.rs) and [variance](../conditional_variance.rs) recursions |
| `archive_inputs.json` | [Archive](../shared/archive.rs) round trips |
| `io_reader*` | [Input-output reader](../macro_econ/io_reader.rs) source files, written by [io_reader.py](../reference/io_reader.py) |
| `host_rejections.json` | Python and WASM error mapping |
| `investment/` | The Juniper [investment study](../../examples/investment/README.md): its writers, the replay cases and the method list |
| `julia_shared_hosts.tsv` | The Rust, Python and WASM test behind each case of the Julia comparison |

## Panel construction

| File | Reference method |
| --- | --- |
| `quarterly_borrower_inputs.json` | Inputs only: first releases for quarters 8040 through 8101, free cash flow, VAR innovations and the two driver paths through 8103. The [golden generator](../../../../goldens/data/econ/quarterly_borrower.py) derives the history, innovations and paths independently, and the golden suites compare the nowcast and the conditional VAR with it. |
| `quarterly_forecasts.json` | NumPy SVD for the September and December histories. A five-quarter block Gaussian solve gives the joint covariance and means through 8106. The downside case fixes two output observations, one cost observation and one rate. The news and realized panels keep revisions separate from changes in the fitted parameters. |
| `quarterly_factor_releases.json` | Orders and inputs use the same month of the preceding quarter as the base, dated when both observations were available. Eleven quarter closes from 8092 through 8102 have first-release outcomes, R QR bridge estimates and forecasts from the [dense Gaussian factor model](../reference/factors.R). |
| `quarterly_lag_archive.json` | NumPy SVD fits of output on an intercept and its first or second lag using expanding first-release samples. The delayed case withholds the prior quarter at the current decision. The [calibration worksheet](../reference/calibration.R) specifies the holdout and type-7 quantiles. Width and the two pinball losses are averages over the eleven holdout decisions. |
| `quarterly_mixed_panel.json` | Eleven active issuers with 62 observations each. The independent R `nlme::lme` fit uses REML with an issuer intercept and fixed effects for output, sector, their interaction, cost and rate. Spruce is the unseen issuer. |
| `investment_credit.json`, `investment_credit_downside.json` | Independent Newton solutions for competing risks and ordered probit, followed by exposure and transition paths. The second file holds the expanded panel's downside paths; the first holds all fits and remaining paths. The [investment study](../../examples/investment/README.md) documents the two populations, row layout, risk conventions and numerical budgets. |
| `investment_fit_controls.json` | The file records the enumeration, conjugate Bayesian update and count-based likelihood references for the small investment examples. |
