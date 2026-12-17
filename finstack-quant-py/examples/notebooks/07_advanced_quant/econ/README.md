# Econ in Jupyter

Start with a research question below, or search for a Python function by name.
The 18 notebooks cover all 107 operations in `finstack_quant.econ` and the three
`econ.schema` helpers. Each notebook runs independently. Function names in the
tables omit the `econ.` prefix.

For a first credit review, start with [Juniper's quarterly forecast](../quarterly_borrower.ipynb),
then [compare the forecasts](forecast_selection.ipynb) and
[follow a loan through refinancing](borrower_credit.ipynb). For allocation,
start with [selection and rotation](selection_and_rotation.ipynb) and
[check for selection bias](manager_selection.ipynb).

The examples use synthetic data. The two Juniper forecasting notebooks share
the same dated filings. Other studies define their own samples, event dates
and assumptions. Check the units in each notebook before combining results.

## Borrower credit and financial statements

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Quarterly borrower forecasts](../quarterly_borrower.ipynb) | Freeze the September 29 information set, compare downside cash flows and reconcile a forecast miss. | `nowcast`, `conditional_var`, `ardl`, `predict_ardl`, `simulate_ardl`, `combine_forecasts`, `evaluate_forecasts`, `explain_forecast` |
| [Forecast selection](forecast_selection.ipynb) | Train on matured labels and compare challengers on the same twelve dates and forecast depth. | `folds`, `penalized`, `nowcast`, `conditional_var`, `ardl`, `predict_ardl`, `predict_penalized`, `recalibrate`, `evaluate_forecasts`, `encompassing`, `adjust_p_values`, `model_confidence_set` |
| [Revenue drivers](revenue_drivers.ipynb) | Reuse a frozen sector model on later filings and convert the residual back to dollars. | `transform`, `inverse_transform`, `pca`, `project_pca`, `reconstruct_pca`, `schema.index`, `schema.get`, `schema.validate` |
| [Borrower regression](borrower_regression.ipynb) | Estimate default risk and downside free cash flow. Compare uncertainty across rows and issuers. | `logit`, `predict_logit`, `linear`, `predict`, `wald_test`, `robust`, `predict_robust`, `quantile`, `predict_quantile` |
| [Issuer fundamentals](issuer_fundamentals.ipynb) | Pool thin histories, estimate coverage persistence and separate a contract break from its detection date. | `mixed_effects`, `predict_mixed`, `dynamic_panel`, `linear`, `breaks`, `chow_test`, `cusum_test`, `nardl` |
| [Borrower credit](borrower_credit.ipynb) | Reconcile rating migration, borrower default and mutually exclusive loan exits. Score only observed outcomes. | `survival`, `competing_risks`, `predict_survival`, `facility_path`, `evaluate_survival`, `migration`, `predict_migration`, `evaluate_migration` |
| [Credit review](../../08_capstone/credit_review.ipynb) | Connect dated evidence to the watchlist and a portfolio decision. | `sample`, `evaluate_forecasts`, `evaluate_events` |

## Markets and allocation

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Selection and rotation](selection_and_rotation.ipynb) | Compare bond selection with a credit benchmark and asset rotation with cash. Trace a delayed release to the first tradable month. | `evaluate_signals`, `bvar`, `predictive`, `event_study` |
| [Manager selection](manager_selection.ipynb) | Compare a single test with tests that account for searching across eight strategies. | `metric_test`, `adjust_p_values`, `sharpe_test`, `deflated_sharpe`, `reality_check`, `spa_test` |
| [Credit relative value](credit_relative_value.ipynb) | Fit a hedge, evaluate spread persistence on later dates and test sensitivity to the hedge ratio. | `adf`, `kpss`, `engle_granger`, `johansen`, `ecm`, `vecm`, `mean_reversion`, `ou_fit`, `half_life_interval`, `hurst`, `variance_ratio`, `reversion_report` |
| [Changing exposures](changing_exposures.ipynb) | Compare filtered equity exposures, conditional covariance and held-out breaches of a daily risk limit. | `regime`, `threshold`, `dynamic_regression`, `arch_lm`, `garch`, `dcc`, `distribution_fit`, `risk_backtest` |
| [Financial research](../finance_research.ipynb) | Follow common bootstrap draws, a frozen hedge, dated signals and risk forecasts. | `linear`, `joint_metric_test`, `correlogram`, `spread_study`, `forward_returns`, `signal_study`, `fama_macbeth`, `risk_replay` |
| [Diagnostic plots](../../03_analytics/diagnostic_plots.ipynb) | Compare rolling exposures, autocorrelation and tail forecasts with their underlying tables. | `linear`, `rolling_linear`, `correlogram`, `risk_replay` |

## Macroeconomics and policy

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Macro releases](macro_releases.ipynb) | Attribute changes to revisions, news and refitting. Check how many independent dates support a shock response. | `dynamic_factor`, `factor_nowcast`, `news`, `local_projection`, `panel_projection` |
| [Forecast vintages](../vintage_forecast.ipynb) | Compare the same holdout under different time-series models. | `arima`, `select_lags`, `var`, `kalman`, `evaluate_forecasts` |
| [Policy studies](../policy_studies.ipynb) | Check identification, correlated residuals, event-time support and assignment at a cutoff. | `fixed_effects`, `anderson_rubin`, `iv`, `gmm`, `panel_dependence`, `did`, `rd`, `coefficient_table`, `predict`, `schema.get`, `schema.validate` |
| [Sector scenarios](sector_scenarios.ipynb) | Reconcile supply and demand, propagate a shock and compare operating decisions under alternative restart costs. | `balance`, `leontief`, `equilibrium`, `bellman` |
| [Econometric diagnostics](../econometric_diagnostics.ipynb) | Follow a monthly investment review from growth shocks through sector demand and portfolio volatility. | `select_lags`, `var`, `kalman`, `evaluate_forecasts`, `explain_forecast`, `decompose`, `pca`, `garch`, `volatility_forecast`, `markov_switching`, `linear`, `did` |

## Run and verify

Follow the [notebook setup](../../README.md#prerequisites) from the checkout
root. Launch Jupyter or run just the eleven focused tutorials in this folder.

```sh
uv run jupyter lab finstack-quant-py/examples/notebooks
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --directory 07_advanced_quant/econ
```

The [coverage test](../../../../tests/test_econ_notebooks.py) checks this index
against direct calls in code cells and the installed Python exports. The
notebook runner executes the examples in fresh kernels and checks that every
assertion runs. Use both commands to include the seven companion notebooks.

```sh
mise run python-test-file -- finstack-quant-py/tests/test_econ_notebooks.py
mise run python-examples
```

Coverage here counts public functions. Individual options, estimator
variants and economic assumptions have their own [method records](../../../../../docs/decisions/financial/econ/README.md)
and [numerical checks](../../../../../finstack-quant/econ/tests/golden/EVIDENCE.md).
