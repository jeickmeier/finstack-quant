# Econometrics

Start with a research question below, or search for a Python function by name.
The notebooks in this folder cover the operations in `finstack_quant.econ` and the
three `econ.schema` helpers. Each notebook runs independently. Function names in
the tables omit the `econ.` prefix. In the quarterly borrower example,
`simulate_ardl` returns an `ArdlSimulation`. Use `sim.to_pandas()` for a row per
forecast quarter and `sim.plot()` for the median and P10 to P90 interval.

For OLS, logit, Huber and quantile regressions, read `fit.coefficients`,
draw `fit.plot()` and export the terms with `fit.to_pandas()`. Pass a
DataFrame of scenarios to `tables.predictions(fit, cases)` to keep case labels.
The [regression notebook](borrower_regression.ipynb) also shows how to use the
array functions for confidence intervals and crossing counts. IV and fixed
effects have direct coefficient tables and keep their OLS diagnostics under `fit`.
Save fitted objects with `to_json()` and restore them with the class's `from_json()`.

Import `tables` and `credit` from `finstack_quant.reporting` for labelled views.
Use `tables.forecast_grid(fit)` for one row per future horizon. A VAR's default
`fit.to_pandas()` shows its variance decomposition. Use `credit.survival_path(fit)`
for cumulative incidence and `credit.grade_transitions(fit)` for rating paths.
For forecast evaluation, compare model scores with `evaluation.summaries[0].plot()`,
inspect forecasts and the selected releases with `evaluation.plot.paths(summary=0)`
and export the individual attempts with `evaluation.to_errors_table().to_pandas()`.

For a [model report](replication.ipynb), use `summary = econ.report(spec)`.
Call `summary.to_arrow()` for coefficient rows and `summary.to_prediction_table()`
for forecasts. Draw the estimates with `summary.plot()` or reuse your own axes
with `summary.plot.residuals(against="fitted", ax=ax)`. Both `iv` and
`fixed_effects` results also have their own `plot()` method.

For a first credit review, start with [Juniper's quarterly forecast](quarterly_borrower.ipynb),
then [compare the forecasts](forecast_selection.ipynb) and
[follow a loan through refinancing](borrower_credit.ipynb). For allocation,
start with [selection and rotation](selection_and_rotation.ipynb) and
[check for selection bias](manager_selection.ipynb).

The examples use synthetic data typed or generated in each notebook. The two Juniper
forecasting notebooks share the same quarterly history. Check the units in each
notebook before combining results.

## Borrower credit and financial statements

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Quarterly borrower](quarterly_borrower.ipynb) | Freeze the 29 September information set, set the budget against a forecast range and explain the miss. | `releases_as_of`, `nowcast`, `nowcast_table`, `conditional_var`, `ardl`, `splice_drivers`, `predict_ardl`, `simulate_ardl`, `combine_forecasts`, `evaluate_forecasts`, `explain_forecast`, `conditional_var_table` |
| [Forecast selection](forecast_selection.ipynb) | Tune a challenger on published results, give it ranges, and test whether any method can be retired. | `folds`, `penalized`, `predict_penalized`, `recalibrate`, `evaluate_forecasts`, `penalized_table`, `encompassing`, `encompassing_table`, `model_confidence_set`, `model_confidence_set_table` |
| [Choosing an estimator](empirical_methods.ipynb) | Compare inference on shared observations, inspect panel support and match estimators to observation rules. | `adoption`, `anderson_rubin_set`, `attention`, `attention_logit`, `autocovariances`, `bacon`, `binscatter`, `censored`, `choice`, `compare_groups`, `count_regression`, `custom_covariance`, `density`, `density_jump`, `discontinuity`, `goodness_of_fit`, `heckman`, `k_class`, `local_smooth`, `model_search`, `nonlinear_gmm`, `normality`, `panel_ardl`, `panel_choice`, `panel_errors`, `panel_iv`, `panel_test`, `penalty_path`, `quantile_inference`, `regression_diagnostic`, `resistant`, `sandwich`, `schema.get`, `smm`, `spline`, `static_panel`, `system_gmm`, `systems`, `wild_cluster`, `exhibit` |
| [Time series and shocks](time_series.ipynb) | Reconstruct two quarterly systems and compare their held-out forecasts with direct projections. | `ar_spectrum`, `ardl_bounds`, `baxter_king`, `beveridge_nelson`, `boosted_hp`, `bubble_scan`, `burg_spectrum`, `calendar_sample`, `cointegrating_regression`, `correlated_components`, `filter_response`, `forecast_accuracy`, `fourier_filter`, `fundamentalness`, `hamilton`, `identify`, `long_run_covariance`, `midas`, `panel_causality`, `panel_cointegration`, `panel_roots`, `panel_var`, `periodogram_test`, `projections`, `quantile_var`, `residual_cointegration`, `schema.get`, `select_lags`, `separate`, `shock_tests`, `shocks`, `stability`, `structural_projection`, `summarize_shocks`, `svarma`, `svec`, `transfer`, `unit_root`, `var_analysis`, `variance_shifts`, `variance_tests`, `vecm_system`, `exhibit` |
| [Growth nowcasts and latent states](latent_states.ipynb) | Attribute releases, score quarterly growth forecasts and compare conditional risk. | `arfima`, `band_positions`, `basket_spread`, `bayesian_var`, `bekk`, `components`, `conditional_variance`, `constrained_basket`, `factor_system`, `factor_var`, `forecast_accuracy`, `garch_midas`, `generalized_factors`, `grouped_news`, `least_predictable_basket`, `linear_states`, `markov_switching`, `memory_test`, `mixed_var`, `pair_distances`, `quantile_factors`, `riccati`, `rolling_spread_scores`, `sarima`, `schema.get`, `seasonal_adjustment`, `seasonal_reconstruction`, `simulation_smoother`, `smooth_transition`, `spread_scores`, `static_factors`, `stochastic_volatility`, `threshold_test`, `tvp_var`, `vintage_bridge`, `exhibit` |
| [Revenue drivers](revenue_drivers.ipynb) | Separate a borrower's revenue miss from the sector's common driver and put it in dollars. | `transform`, `inverse_transform`, `pca`, `project_pca`, `reconstruct_pca`, `schema.index`, `schema.get`, `schema.validate` |
| [Borrower regression](borrower_regression.ipynb) | Estimate default risk and downside free cash flow; find and downweight an exceptional charge. | `logit`, `predict_logit`, `linear`, `predict`, `wald_test`, `robust`, `predict_robust`, `quantile`, `predict_quantile` |
| [Issuer fundamentals](issuer_fundamentals.ipynb) | Pool thin histories, estimate coverage persistence, date a break by its alarm and measure cost pass-through. | `mixed_effects`, `mixed_effects_table`, `predict_mixed`, `dynamic_panel`, `linear`, `chow_test`, `cusum_test`, `breaks`, `nardl` |
| [Borrower credit](borrower_credit.ipynb) | Reconcile borrower default, loan exits and rating migration; score only matured outcomes. | `survival`, `competing_risks`, `migration`, `predict_survival`, `facility_path`, `predict_migration`, `evaluate_survival`, `evaluate_migration` |
| [Credit review](../10_capstone/credit_review.ipynb) | Connect dated evidence to the watchlist and a portfolio decision. | `evaluate_events`, `evaluate_forecasts`, `sample`, `event_reviews_table` |
| [Credit pilot](../10_capstone/credit_pilot.ipynb) | Inspect the forecast score in a complete credit workflow. | `evaluate_forecasts` |

## Markets and allocation

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Selection and rotation](selection_and_rotation.ipynb) | Score bond and asset rankings on dated data with and without a delay, measure signal decay, test a predictor and price reactions to filings. | `evaluate_signals`, `forward_returns`, `signal_study`, `fama_macbeth`, `bvar`, `predictive`, `event_study`, `event_study_table`, `fama_macbeth_table`, `predictive_table` |
| [Manager selection](manager_selection.ipynb) | Compare a single test with tests that account for screening eight managers, count independent bets and follow the winner on held-back months. | `metric_test`, `adjust_p_values`, `pca`, `sharpe_test`, `deflated_sharpe`, `trial_std_dev`, `reality_check`, `spa_test`, `joint_metric_test`, `joint_metric_table` |
| [Credit relative value](credit_relative_value.ipynb) | Fit and freeze a spread hedge, judge the gap on later data and stress the hedge ratio. | `adf`, `kpss`, `engle_granger`, `johansen`, `correlogram`, `hp`, `spectrum`, `ecm`, `vecm`, `spread_study`, `mean_reversion`, `ou_fit`, `half_life_interval`, `hurst`, `variance_ratio`, `reversion_report`, `reversion_table`, `transform`, `variance_ratio_table`, `vecm_table`, `partial_cointegration`, `ou_thresholds`, `ou_passage`, `pair_clusters`, `sparse_basket`, `vine_scores`, `mixed_vine`, `kernel_residuals`, `exhibit` |
| [Changing exposures](changing_exposures.ipynb) | Estimate a credit beta that rises in stress, check volatility clustering, score covariance forecasts and backtest fixed and daily loss limits. | `threshold`, `regime`, `dynamic_regression`, `arch_lm`, `garch`, `volatility_forecast`, `distribution_fit`, `dcc`, `dcc_scores_table`, `risk_backtest`, `risk_replay` |
| [Risk and factor analytics](../03_analytics/risk_and_factor_analytics.ipynb) | Compare rolling exposures, autocorrelation and tail forecasts with their underlying tables. | `correlogram`, `linear`, `risk_replay`, `rolling_linear` |

## Macroeconomics and policy

| Notebook | What to check | Direct calls |
| --- | --- | --- |
| [Forecast vintages](vintage_forecast.ipynb) | Forecast from one vintage, follow a Kalman nowcast through a revision and a new release, and score every forecast against the published figure. | `arima`, `select_lags`, `var`, `kalman`, `explain_forecast`, `evaluate_forecasts` |
| [Macro releases](macro_releases.ipynb) | Build a dated release calendar, nowcast a quarter, split the change into revisions and news, and count the dates behind a spread response. | `dynamic_factor`, `dynamic_factor_table`, `factor_nowcast`, `news`, `news_table`, `local_projection`, `panel_projection`, `exhibit` |
| [Instrumental variables](instrumental_variables.ipynb) | Compare a biased regression with IV, spot a weak instrument, test extra instruments and check residual dependence across firms. | `fixed_effects`, `iv`, `anderson_rubin`, `gmm`, `panel_dependence` |
| [Policy effects](policy_effects.ipynb) | Read an event study, see why two-way fixed effects misleads under staggered adoption, and estimate sharp and fuzzy cutoff effects. | `did`, `fixed_effects`, `rd` |
| [Sector scenarios](sector_scenarios.ipynb) | Balance sector accounts, trace an order loss through the supply chain, project a recovery, choose to run or idle a line, and split a realised change into demand and technology. | `balance`, `balance_table`, `leontief`, `equilibrium`, `equilibrium_table`, `bellman`, `decompose` |
| [Production networks](production_networks.ipynb) | Read verified CSV bytes, trace trade and emissions across two regions, and compare a productivity gain with its linear approximation. | `io_catalogue`, `inspect_io`, `read_io`, `regional`, `value_chain`, `leontief`, `sparse_io`, `footprint`, `network_equilibrium`, `incidence`, `exhibit` |
| [Monetary policy](monetary_policy.ipynb) | Estimate a rule and compare a demand contraction with and without a rate floor. | `steady_state`, `solve_policy`, `dynamics`, `recoverability`, `estimate_model`, `counterfactual`, `transition_path`, `household`, `schema.get`, `hank`, `exhibit` |
| [Structural methods](structural_methods.ipynb) | Recover persistence from a shock, update beliefs after a missing release, compare saving decisions and audit a capital forecast. | `perturbation`, `realize`, `match_model`, `dsge_var`, `particle_filter`, `smc_squared`, `tempered_smc`, `information`, `constrained_minimum`, `collocation`, `household_choices`, `cohorts`, `continuous_economy`, `recursive_utility`, `sovereign_default`, `aggregate_law`, `exhibit` |
| [Replication](replication.ipynb) | Simulate indexed paths, report a regression and replay a shipment forecast. | `prepare_sample`, `prepared_table`, `restore_sample`, `generate_sample`, `generate_batch`, `linear`, `report`, `matrix_diagnostics`, `bounded_regression`, `expectation`, `dataset`, `citations`, `exhibit`, `study_archive` |

## Run and verify

Follow the [notebook setup](../README.md#prerequisites) from the checkout root.

```sh
uv run jupyter lab finstack-quant-py/examples/notebooks
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --directory 08_econometrics
```

The [coverage test](../../../tests/test_econ_notebooks.py) checks this index against
direct calls in code cells and the installed Python exports.

```sh
mise run python-test-file -- finstack-quant-py/tests/test_econ_notebooks.py
mise run python-examples
```

Coverage here counts public functions. Individual options, estimator variants and
economic assumptions have their own [method records](../../../../docs/decisions/financial/econ/README.md)
and [numerical checks](../../../../finstack-quant/econ/tests/golden/EVIDENCE.md).
