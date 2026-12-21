# Notebook plots

Install `finstack-quant-py[plots]` in an existing kernel, or use the `notebooks`
extra for Jupyter and Matplotlib together. Importing the package leaves Matplotlib
and the compiled extension unloaded until they are needed.

Each function in `finstack_quant.reporting.plots` draws one panel. Pass `ax=` to
reuse a subplot, or omit it for a new figure. The return value is the Matplotlib
`Axes`. Use it for annotations, comparison series and reference lines. The
functions preserve existing artists and custom titles. You control the layout,
display, and export.

## House theme

Every chart uses the Finstack cobalt theme automatically on a new panel.
Navy marks totals, cobalt highlights the primary series, and cyan distinguishes
comparisons. A downward step or negative exposure uses slate. Gold highlights
losses, shortfalls and breaches. On a signed heatmap, gold and blue indicate
negative and positive values around zero, regardless of whether a value is
favourable. Level heatmaps use a single blue scale.

Charts use IBM Plex Sans and IBM Plex Mono when Matplotlib can find them.
Otherwise they use Matplotlib's bundled DejaVu fonts. The theme is local to
the axes. Adding a series to a populated panel keeps its existing color cycle,
and unrelated Matplotlib charts retain their own defaults.

## Styled DataFrames

Install `finstack-quant-py[tables]` in an existing kernel or use the `notebooks`
extra. For a quick view of any DataFrame, use `tables.show(frame)`. It displays
a styled table in Jupyter and writes plain text in a script. In HTML, small
nonzero magnitudes below 0.0001 use scientific notation so calibration
residuals stay visible. Supply `float_format` for floating-point cells or
`formatters` for individual columns.

For a view you can customize and export, `tables.style` and `tables.heatmap` return
a [pandas Styler](https://pandas.pydata.org/docs/user_guide/style.html).
All three helpers leave data, dtypes and global display settings intact.

```python
import pandas as pd
from finstack_quant.reporting import tables

holdings = pd.DataFrame({
    "Issuer": ["North", "East", "West"],
    "Weight": [0.50, 0.35, 0.15],
    "Return": [0.012, -0.006, None],
})
tables.show(holdings, index=False, float_format="{:.2%}".format)

report = tables.style(
    holdings,
    caption="Portfolio holdings",
    formats={"Weight": "{:.1%}", "Return": "{:+.2%}"},
    bars=["Weight"],
    signed=["Return"],
).hide(axis="index")
report
```

The bars start at zero and scale separately for each column. Use `signed`
when the sign matters. Positive values appear in cobalt, negative values in
dark gold and zero in navy. Missing values display as an em dash. The format
strings above assume decimal weights and returns. For values already in
percentage points, use a literal percent sign after the number, as in `"{:.1f}%"`.

```python
assets = ["Bonds", "Equities"]
corr = pd.DataFrame([[1.0, -0.28], [-0.28, 1.0]], index=assets, columns=assets)
tables.heatmap(corr, caption="Return correlations", formats="{:.2f}", limit=1)
```

Use `limit=1` to compare correlations on a fixed scale from −1 to +1, with
zero in the middle. Omit `limit` for levels such as exposures. All cells then
use one blue scale across the entire matrix. Cell styles need unique row and
column labels.

See [portfolio optimization](../../examples/notebooks/05_portfolio/portfolio_optimization.ipynb)
for signed weight changes and [performance analytics](../../examples/notebooks/03_analytics/performance_analytics.ipynb)
for a correlation matrix built from `Performance`.

Display the Styler as the last expression in a notebook cell, or export a
standalone HTML file with `report.to_html("holdings.html", doctype_html=True)`.
The house CSS targets HTML and Jupyter. Excel export does not carry over the
table stylesheet or HTML number formats.

## Composing charts

```python
import matplotlib.pyplot as plt
import pandas as pd

from finstack_quant.analytics import Performance
from finstack_quant.reporting import plots

prices = pd.DataFrame(
    {"Fund": [100, 103, 96, 102, 104], "Market": [100, 101, 98, 99, 103]},
    index=pd.date_range("2025-01-06", periods=5),
)
perf = Performance(prices)
fig, (top, bottom) = plt.subplots(2, 1, sharex=True, layout="constrained")
plots.cumulative_returns(perf, ax=top)
for name in prices:
    plots.drawdown(perf, ticker=name, ax=bottom)
bottom.axhline(-0.05, color="gray", linestyle=":", label="Review at −5%")
bottom.legend()
plt.show()
```

Decimal returns stay in decimal coordinates. A line at −0.05 appears at −5%.
For a large matrix, use `fig.colorbar(ax.images[-1], ax=ax)` to show the scale.
For publication, use the figure’s `savefig` method. For further analysis, use the
underlying result’s table exports. For example, use `report.to_findings_table().to_pandas()`
beside `plots.check_summary(report)` for a statement check suite.

## Chart index

Follow a notebook link to see how to build each input and combine the panels.
In Jupyter, use `plots.yield_curve?` or `help(plots.yield_curve)` for conventions,
arguments and an independent example.

| Notebook | Functions demonstrated |
|---|---|
| [Work out collateral calls and initial margin](../../examples/notebooks/07_advanced_quant/collateral_and_initial_margin.ipynb) | `im_breakdown` |
| [Read default risk from a firm's balance sheet](../../examples/notebooks/07_advanced_quant/correlation/structural_credit_models.ipynb) | `simulated_paths`, `survival_curve` |
| [Measure FRTB deltas from the quotes you trade](../../examples/notebooks/07_advanced_quant/frtb_from_quotes.ipynb) | `frtb_charges`, `frtb_sensitivities`, `key_rate_dv01` |
| [Read a derivatives book's exposure, margin and capital](../../examples/notebooks/07_advanced_quant/margin_and_exposure.ipynb) | `effective_exposure`, `exposure_profile`, `frtb_charges`, `frtb_scenarios`, `im_breakdown`, `im_profile`, `margin_by_netting_set`, `saccr_addons`, `vm_calls`, `xva_breakdown`, `xva_buckets` |
| [Price an American put by least-squares Monte Carlo and test its exercise rule](../../examples/notebooks/07_advanced_quant/monte_carlo/american_options.ipynb) | `exercise_boundary`, `mc_convergence`, `option_profile`, `price_profile` |
| [Choose a time-stepping scheme and measure its error](../../examples/notebooks/07_advanced_quant/monte_carlo/discretization_schemes.ipynb) | `state_distribution` |
| [Price Asian, barrier and lookback options and see what their observation dates do](../../examples/notebooks/07_advanced_quant/monte_carlo/path_dependent_options.ipynb) | `metric_comparison`, `path_events`, `price_profile`, `simulated_paths` |
| [Look inside a pricing run: paths, exercise decisions and the tree](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb) | `path_events`, `payoff_distribution`, `pricing_tree`, `simulated_paths` |
| [Price a quanto option: a euro index paid in dollars](../../examples/notebooks/07_advanced_quant/monte_carlo/quanto_options.ipynb) | `price_profile` |
| [Simulate the processes behind the pricers and read their paths](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb) | `path_events`, `path_payoffs`, `simulated_paths`, `state_distribution`, `state_phase` |
| [Price an option by simulation and read its error bar](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb) | `exercise_boundary`, `mc_convergence`, `payoff_distribution`, `simulated_paths`, `terminal_distribution` |
| [Size the capital and margin a trading book needs](../../examples/notebooks/07_advanced_quant/regulatory_capital.ipynb) | `frtb_charges`, `frtb_scenarios`, `im_breakdown`, `saccr_addons` |
| [Price counterparty credit and funding into a trade](../../examples/notebooks/07_advanced_quant/xva.ipynb) | `effective_exposure`, `exposure_profile`, `im_profile`, `xva_breakdown` |
| [Estimate a borrower's default risk and its downside cash flow](../../examples/notebooks/08_econometrics/borrower_regression.ipynb) | `coefficients`, `influence` |
| [Measure the equity risk inside a credit portfolio](../../examples/notebooks/08_econometrics/changing_exposures.ipynb) | `conditional_variance`, `regime_probability`, `var_backtest` |
| [Decide whether an issuer's spread gap to its sector will close](../../examples/notebooks/08_econometrics/credit_relative_value.ipynb) | `spread_history`, `spread_zscore` |
| [Choose a cash-flow forecast for a borrower, and know when you cannot](../../examples/notebooks/08_econometrics/forecast_selection.ipynb) | `forecast_errors`, `quantile_calibration` |
| [Tell skill from luck after screening eight managers](../../examples/notebooks/08_econometrics/manager_selection.ipynb) | `pca_loadings`, `pca_scree` |
| [Measure a policy's effect when it starts at different times or at a cutoff](../../examples/notebooks/08_econometrics/policy_effects.ipynb) | `event_study` |
| [Separate a borrower's revenue miss from its sector's slowdown](../../examples/notebooks/08_econometrics/revenue_drivers.ipynb) | `pca_loadings`, `pca_scree` |
| [Trace a demand shock through a supply chain to one borrower's decision](../../examples/notebooks/08_econometrics/sector_scenarios.ipynb) | `output_decomposition` |
| [Test whether a ranking could have been traded](../../examples/notebooks/08_econometrics/selection_and_rotation.ipynb) | `information_coefficient`, `quantile_returns`, `signal_decay` |
| [Nowcast a monthly figure as the releases arrive](../../examples/notebooks/08_econometrics/vintage_forecast.ipynb) | `forecast_path`, `forecast_revision`, `impulse_response`, `kalman_state`, `variance_decomposition` |
| [Fit base correlation to index tranche quotes](../../examples/notebooks/02_pricing/credit/index_tranches_and_base_correlation.ipynb) | `base_correlation`, `portfolio_loss` |
| [Price a revolving credit facility and its undrawn exposure](../../examples/notebooks/02_pricing/credit/revolvers.ipynb) | `cashflow_buckets`, `outstanding_balance`, `payoff_distribution`, `revolver_utilization` |
| [Model a borrower's three statements and prove they tie](../../examples/notebooks/04_statement_modeling/models/borrower_model.ipynb) | `check_summary`, `statement_trend` |
| [Judge whether a bond is rich or cheap against its peers](../../examples/notebooks/04_statement_modeling/models/comparable_company_analysis.ipynb) | `peer_multiples`, `relative_value` |
| [Test a borrower's covenants on reported and forecast quarters](../../examples/notebooks/04_statement_modeling/models/covenant_monitoring.ipynb) | `covenant_headroom` |
| [Read a borrower's credit ratios and test its covenants](../../examples/notebooks/04_statement_modeling/models/credit_analysis.ipynb) | `credit_ratios` |
| [Value a borrower from its free cash flow](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) | `dcf_cashflows`, `dcf_distribution`, `dcf_grid`, `equity_bridge`, `tornado` |
| [Pay a borrower's debt in order, and split its value in a default](../../examples/notebooks/04_statement_modeling/models/debt_waterfall.ipynb) | `capital_structure_cashflows`, `recovery_waterfall` |
| [Measure a loan-loss allowance under IFRS 9 and CECL](../../examples/notebooks/04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) | `ecl_profile`, `ecl_scenarios` |
| [Size a buyout's equity and read the sponsor's return](../../examples/notebooks/04_statement_modeling/models/lbo_analysis.ipynb) | `lbo_exit_bridge` |
| [Build a property's cash flow from its leases](../../examples/notebooks/04_statement_modeling/models/real_estate_and_roll_forward_templates.ipynb) | `statement_trend` |
| [Link the income statement, balance sheet and cash flow](../../examples/notebooks/04_statement_modeling/models/three_statement_model.ipynb) | `statement_trend` |
| [Turn a borrower's annual report into standard line items](../../examples/notebooks/04_statement_modeling/source_to_standard.ipynb) | `credit_ratios` |
| [Stress, test and check a forecast](../../examples/notebooks/04_statement_modeling/statement_analytics.ipynb) | `check_summary`, `forecast_fan`, `statement_variance`, `tornado` |
| [Build a quarterly P&L you can audit line by line](../../examples/notebooks/04_statement_modeling/statement_modeling.ipynb) | `statement_trend` |
| [Split credit spread moves into market, rating, region and issuer parts](../../examples/notebooks/05_portfolio/credit_factor_hierarchy.ipynb) | `pnl_detail`, `pnl_waterfall` |
| [Replay a book through a week of market history](../../examples/notebooks/05_portfolio/historical_replay.ipynb) | `portfolio_replay` |
| [Run a calibration, a price, a book and a stress from JSON documents](../../examples/notebooks/05_portfolio/json_workflows.ipynb) | `pnl_waterfall` |
| [Value, risk and one-day P&L for a multi-asset book](../../examples/notebooks/05_portfolio/portfolio_at_scale.ipynb) | `pnl_waterfall`, `portfolio_sensitivity` |
| [Build a book and roll it up to USD](../../examples/notebooks/05_portfolio/portfolio_construction_and_valuation.ipynb) | `holdings` |
| [Reweight a bond book for yield under rating limits](../../examples/notebooks/05_portfolio/portfolio_optimization.ipynb) | `portfolio_weights` |
| [Add up a book's risk and its cashflows](../../examples/notebooks/05_portfolio/portfolio_risk_and_cashflows.ipynb) | `portfolio_cashflows`, `portfolio_sensitivity` |
| [Split a book's VaR by position and check its risk budget](../../examples/notebooks/05_portfolio/portfolio_risk_decomposition.ipynb) | `portfolio_weights`, `risk_budget`, `risk_contributions` |
| [Replay historical crises on a book](../../examples/notebooks/06_scenarios/historical_stress.ipynb) | `pnl_waterfall`, `scenario_comparison` |
| [Project a bond's total return over a holding period](../../examples/notebooks/06_scenarios/horizon_total_return.ipynb) | `horizon_returns`, `horizon_sweep` |
| [Performance analytics](../../examples/notebooks/03_analytics/performance_analytics.ipynb) | `correlation_heatmap`, `cumulative_returns`, `drawdown`, `return_distribution`, `rolling_metric` |
| [Risk and factor analytics](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) | `correlogram`, `factor_betas`, `influence`, `residuals`, `rolling_coefficient`, `rolling_greeks`, `var_backtest` |
| [Portfolio returns and attribution](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) | `brinson_attribution`, `campisi_attribution` |
| [Return contribution](../../examples/notebooks/03_analytics/return_contribution.ipynb) | `return_contributions` |
| [Factor sensitivity](../../examples/notebooks/03_analytics/factor_sensitivity.ipynb) | `factor_contributions`, `factor_pnl`, `factor_sensitivities` |
| [Feature transforms](../../examples/notebooks/03_analytics/feature_transforms.ipynb) | `signal_heatmap`, `signal_history` |
| [Curve fitting](../../examples/notebooks/03_analytics/curve_fitting.ipynb) | `cohort_support`, `fitted_curves` |
| [Scenarios and stress testing](../../examples/notebooks/06_scenarios/scenarios_and_stress_testing.ipynb) | `scenario_comparison`, `yield_curve` |
| [Rate scenarios](../../examples/notebooks/06_scenarios/rate_scenarios.ipynb) | `forward_curve`, `yield_curve` |
| [Credit scenarios](../../examples/notebooks/06_scenarios/credit_scenarios.ipynb) | `survival_curve` |
| [Composite stress tests](../../examples/notebooks/06_scenarios/composite_stress_tests.ipynb) | `scenario_comparison` |
| [Scenario impact analysis](../../examples/notebooks/06_scenarios/scenario_impact_analysis.ipynb) | `pnl_waterfall` |
| [Instrument metrics](../../examples/notebooks/02_pricing/instrument_metrics.ipynb) | `futures_curve`, `metric_buckets`, `metric_comparison`, `metric_grid`, `metric_history` |
| [Breakeven](../../examples/notebooks/02_pricing/breakeven.ipynb) | `breakeven_ladder` |
| [Bonds and yield](../../examples/notebooks/02_pricing/fixed_income/bonds_and_yield.ipynb) | `breakeven_ladder`, `price_spread`, `price_yield`, `spread_duration` |
| [Bond risk](../../examples/notebooks/02_pricing/fixed_income/bond_risk.ipynb) | `key_rate_dv01`, `pnl_ladder`, `price_spread` |
| [Credit and PIK bonds](../../examples/notebooks/02_pricing/fixed_income/credit_and_pik_bonds.ipynb) | `bucketed_cs01`, `pik_toggle`, `price_profile` |
| [Complex cashflows](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb) | `accrued_interest`, `cashflow_buckets`, `coupon_rates`, `outstanding_balance`, `projected_fixings` |
| [Callable bonds and OAS](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb) | `exercise_values`, `pricing_tree`, `workout_ladder` |
| [Inflation-linked bonds](../../examples/notebooks/02_pricing/fixed_income/inflation_linked.ipynb) | `cashflow_pv_bridge`, `inflation_curve`, `inflation_index_ratio`, `leg_pv`, `price_profile` |
| [Repo and financing](../../examples/notebooks/02_pricing/fixed_income/repo_and_financing.ipynb) | `price_profile` |
| [Swaps](../../examples/notebooks/02_pricing/rates/swaps.ipynb) | `cashflow_buckets`, `forward_curve`, `key_rate_dv01`, `leg_pv` |
| [Caps and swaptions](../../examples/notebooks/02_pricing/rates/caps_and_swaptions.ipynb) | `metric_comparison`, `sabr_grid`, `swaption_smile`, `theta_bridge` |
| [Exotic rates](../../examples/notebooks/02_pricing/rates/exotic_rates.ipynb) | `price_profile` |
| [Bond futures](../../examples/notebooks/02_pricing/rates/bond_futures.ipynb) | `carry_bridge`, `price_profile` |
| [FX instruments](../../examples/notebooks/02_pricing/fx_commodity/fx_instruments.ipynb) | `cashflow_pv_bridge`, `fx_delta_smile`, `fx_forward_curve` |
| [Commodity curves](../../examples/notebooks/02_pricing/fx_commodity/commodity_curves.ipynb) | `price_curve` |
| [Commodity options](../../examples/notebooks/02_pricing/fx_commodity/commodity_options.ipynb) | `price_profile` |
| [Credit default swaps](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb) | `bucketed_cs01`, `cds_legs`, `cds_spread_curve`, `cs01`, `metric_comparison` |
| [Credit index and options](../../examples/notebooks/02_pricing/credit/credit_index_and_options.ipynb) | `cds_option_smile`, `price_profile`, `theta_bridge`, `tranche_losses` |
| [Term loans](../../examples/notebooks/02_pricing/credit/term_loans.ipynb) | `coupon_rates`, `outstanding_balance`, `price_spread` |
| [CLO](../../examples/notebooks/02_pricing/structured/clo.ipynb) | `bucketed_cs01`, `coverage_cushion`, `credit_enhancement`, `cs01`, `payment_waterfall`, `pool_concentration`, `pool_factor`, `tranche_cashflows`, `tranche_scenarios` |
| [CLO fees and reinvestment](../../examples/notebooks/02_pricing/structured/clo_fees_and_reinvestment.ipynb) | `coverage_cushion`, `payment_waterfall`, `pool_factor` |
| [Seasoned CLO and CMBS](../../examples/notebooks/02_pricing/structured/seasoned_clo_and_cmbs.ipynb) | `pool_factor`, `tranche_cashflows` |
| [ABS and RMBS](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb) | `credit_enhancement`, `excess_spread`, `facility_cashflows`, `pool_credit_flows`, `pool_factor`, `tranche_cashflows` |
| [Agency MBS](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) | `carry_bridge`, `default_curve`, `metric_comparison`, `prepayment_sensitivity`, `prepayment_speed` |
| [Equity options](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) | `basket_weights`, `exercise_values`, `expiry_payoff`, `metric_buckets`, `option_profile`, `price_profile`, `pricing_tree`, `vega_heatmap`, `volatility_smile` |
| [Listed options](../../examples/notebooks/02_pricing/equity/listed_options.ipynb) | `futures_curve` |
| [Fourier pricing](../../examples/notebooks/02_pricing/equity/fourier_pricing.ipynb) | `volatility_smile` |
| [Convertible bonds](../../examples/notebooks/02_pricing/equity/convertible_bonds.ipynb) | `convertible_ladder` |
| [Equity-linked notes](../../examples/notebooks/02_pricing/equity/equity_linked_notes.ipynb) | `price_profile` |
| [Variance and VIX](../../examples/notebooks/02_pricing/equity/variance_and_vix.ipynb) | `price_curve`, `price_profile`, `volatility_smile` |
| [Total return swaps](../../examples/notebooks/02_pricing/equity/total_return_swaps.ipynb) | `cashflow_pv_bridge`, `price_profile` |
| [Private markets](../../examples/notebooks/02_pricing/private/private_markets.ipynb) | `carry_bridge`, `cashflow_profile`, `fund_cashflows`, `fund_multiples`, `metric_comparison`, `metric_history`, `property_cashflows`, `property_coverage`, `theta_bridge` |
| [Composite risk](../../examples/notebooks/02_pricing/composite_risk.ipynb) | `carry_bridge`, `pnl_distribution`, `theta_bridge` |
| [Spot and rate shock ladders](../../examples/notebooks/02_pricing/risk_ladders.ipynb) | `delta_ladder`, `gamma_ladder`, `pnl_ladder` |
| [Performance and benchmark](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb) | `capture_ratios`, `cumulative_returns`, `drawdown`, `factor_betas`, `lookback_returns`, `monthly_returns`, `period_returns`, `relative_performance`, `return_distribution`, `risk_return`, `rolling_greeks`, `rolling_metric` |
| [Instrument and attribution](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb) | `cashflow_ladder`, `cashflow_profile`, `debt_service`, `key_rate_dv01`, `metric_comparison`, `outstanding_balance`, `pnl_detail`, `pnl_distribution`, `pnl_waterfall` |
| [Portfolio and risk](../../examples/notebooks/09_reporting/portfolio_and_risk.ipynb) | `factor_contributions`, `factor_pnl`, `factor_sensitivities`, `holdings`, `portfolio_cashflows`, `portfolio_replay`, `portfolio_sensitivity`, `risk_budget`, `risk_contributions`, `stress_heatmap` |
| [Statements and credit](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) | `borrowing_coverage`, `breach_probability`, `covenant_headroom`, `covenant_test`, `credit_ratios`, `credit_scores`, `maturity_wall`, `statement_trend`, `statement_variance` |
| [DCF and scenarios](../../examples/notebooks/09_reporting/dcf_and_scenarios.ipynb) | `breach_probability`, `dcf_cashflows`, `dcf_distribution`, `dcf_grid`, `equity_bridge`, `forecast_fan`, `horizon_returns`, `scenario_comparison`, `statement_variance`, `tornado`, `variance_bridge` |
| [Fit a curve to market quotes and see what moves it](../../examples/notebooks/01_foundations/market_bootstrap_tour.ipynb) | `calibration_jacobian`, `calibration_residuals`, `discount_factors`, `yield_curve` |
| [Turn a quoted rate into a present value](../../examples/notebooks/01_foundations/market_data/discount_curves.ipynb) | `yield_curve` |
| [Project a floating rate](../../examples/notebooks/01_foundations/market_data/forward_curves.ipynb) | `forward_curve` |
| [Read default risk from credit spreads](../../examples/notebooks/01_foundations/market_data/hazard_curves.ipynb) | `hazard_rates`, `survival_curve` |
| [Fit an inflation curve to swap quotes](../../examples/notebooks/01_foundations/market_data/inflation_curves.ipynb) | `inflation_curve` |
| [Read commodity and volatility-index forward curves](../../examples/notebooks/01_foundations/market_data/price_and_vix_curves.ipynb) | `price_curve` |
| [Read an option volatility surface](../../examples/notebooks/01_foundations/market_data/vol_surfaces.ipynb) | `fx_delta_smile`, `volatility_smile`, `volatility_surface` |
| [Put one day's market in one place](../../examples/notebooks/01_foundations/market_data_and_curves.ipynb) | `forward_curve`, `price_curve`, `survival_curve`, `yield_curve` |
| [Change a library default without changing code](../../examples/notebooks/01_foundations/registry_defaults_and_overrides.ipynb) | `metric_buckets` |
| [Split a distressed company's value and judge an exchange offer](../../examples/notebooks/02_pricing/credit/credit_events_and_restructuring.ipynb) | `recovery_waterfall` |
| [Explain a day's P&L factor by factor](../../examples/notebooks/02_pricing/pnl_attribution.ipynb) | `pnl_detail`, `pnl_waterfall` |
| [Price a swap, a CDS, two options and a commodity forward with one call](../../examples/notebooks/02_pricing/pricing_across_asset_classes.ipynb) | `cds_legs`, `metric_comparison` |
| [Price a trade and read its result](../../examples/notebooks/02_pricing/pricing_fundamentals.ipynb) | `metric_buckets`, `price_profile` |
| [Price the draw option of a revolver inside a securitization](../../examples/notebooks/02_pricing/structured/loan_pool_tranching.ipynb) | `payoff_distribution`, `pool_balances` |
| [Walk from reported to adjusted EBITDA](../../examples/notebooks/04_statement_modeling/models/normalization_and_adjustments.ipynb) | `normalization_walk` |
| [Measure how fast a stock position can be sold, and at what cost](../../examples/notebooks/05_portfolio/liquidity_risk.ipynb) | `execution_cost` |
| [Read tranche losses from a simulated loan pool](../../examples/notebooks/07_advanced_quant/correlation/clo_tranche_modeling.ipynb) | `portfolio_loss` |
| [Simulate default losses on a loan book and read its tail](../../examples/notebooks/07_advanced_quant/correlation/portfolio_default_simulation.ipynb) | `portfolio_loss` |
| [Check a borrower's cash-flow budget against an independent forecast](../../examples/notebooks/08_econometrics/quarterly_borrower.ipynb) | `quantile_fan` |
| [Write a one-page risk brief for the PM](../../examples/notebooks/09_reporting/pm_decisions.ipynb) | `covenant_test`, `cumulative_returns`, `holdings`, `risk_contributions`, `scenario_comparison` |
| [Stress a credit sleeve: a CLO note, a revolver and a convertible](../../examples/notebooks/10_capstone/credit_extension.ipynb) | `scenario_comparison`, `tranche_scenarios` |
| [Review a borrower and size a loan: Juniper Packaging](../../examples/notebooks/10_capstone/credit_review.ipynb) | `forecast_errors`, `scenario_comparison` |
| [Take a book from market inputs to a PM recommendation](../../examples/notebooks/10_capstone/portfolio_workflow.ipynb) | `holdings`, `pnl_distribution`, `scenario_comparison` |
| [Stress a volatility book: a variance swap, Treasury futures and an oil spread](../../examples/notebooks/10_capstone/volatility_extension.ipynb) | `metric_history`, `scenario_comparison`, `volatility_smile` |

## Instrument diagnostics

The [instrument coverage table](INSTRUMENTS.md) lists the results available
for each of the 79 reference cases. Use the following entry points when
building an analysis in a notebook.

- **Metrics.** Check `result.metrics` and `result.metric_units()`. Use an exact
  key in `metric_history`, `metric_comparison`, `price_profile` or `metric_grid`.
  Use `metric_buckets` for all coordinates under a base such as `delta`.
  A single unknown unit is marked explicitly. Supply a common `unit=` to
  compare unknowns after confirming the contract conventions. This changes
  the label only. A clean quote per 100 and a decimal yield use different
  coordinates even when both axes show percent signs.
- **Cashflows.** For payment timing use `cashflow_profile`. For period netting
  use `cashflow_buckets` with an explicit calendar. Keep currency legs separate.
  To reconcile to the reporting currency use `cashflow_pv_bridge` and `leg_pv`.
  Noncash principal movements belong on `outstanding_balance`.
- **Shock ladders.** Pass a one-factor repricing function to
  `valuations.instruments.risk_ladder`. Apply each shock independently to the
  original market. Set `spot=` for percentage shocks or omit it for additive
  basis points. Reuse the resulting table for `pnl_ladder`, `delta_ladder`
  and `gamma_ladder`. The chart units distinguish curvature per unit of the
  underlying squared from curvature per bp squared. Check the factor, bump
  size and sampling noise before interpreting a small gamma.
- **Credit spreads.** Request `cs01` for a parallel widening and use
  `plots.cs01` to compare signed exposures. Request `bucketed_cs01` separately
  for tenor bars when the valuation provides them. A cash bond with a single
  Z-spread has no independent tenor quotes. An index TRS requires the
  underlying’s explicit `spread_duration_id` and a unitless market observation.
- **Option trees.** Pass `result.capture.tree` to `pricing_tree` and
  `exercise_values`. Select a compact capture window to read conditional
  probabilities and propagated values. The date of the last retained level
  can precede expiry. The tree uses the kernel's units before position sizing.
- **Model dynamics.** Use `simulated_paths` and `state_phase` to track the same
  physical paths. Overlay `path_events` to see when paths stop. Read sample
  counts on `state_distribution` before comparing dates. Payoff histograms
  describe retained outcomes. For estimator uncertainty use `mc_convergence`.
  The [pricing capture guide](../../../docs/PRICING_CAPTURE.md) describes
  state retention, truncation and sampling.

For examples of contract conventions, see CME Group’s
[futures curve explanation](https://www.cmegroup.com/education/courses/introduction-to-ferrous-metals/what-is-contango-and-backwardation)
and [option calculator](https://www.cmegroup.com/tools-information/quikstrike/options-calculator.html).

## Compose an analyst view

The ten former HTML layouts are now examples of combinations you can change
in a cell. Start with one result, choose the relevant panels and keep numerical
detail in native tables or DataFrames. Each row below uses a notebook in the
index above.

| Analysis | Suggested panels | Evidence to keep alongside |
|---|---|---|
| Performance | Cumulative return, drawdown, monthly heatmap and rolling risk | Statistics and drawdown episodes |
| Benchmark | Relative performance, capture ratios, rolling Greeks and factor betas | Benchmark definition, alpha, beta and model fit |
| Instrument | Price and risk comparisons, cashflows, tenor risk and credit curves | Terms, valuation metrics and payment schedule |
| Attribution | Signed P&L waterfall, carry and credit detail, return contributions | Total, period, currency and reconciliation flags |
| Portfolio | Holdings, exposures by entity, sensitivities and cashflows | Position marks, failed risk calculations and currency partitions |
| Portfolio risk | Component VaR and ES, budget utilization, stress heatmap | Full position contributions and scenario IDs |
| Statement | Fiscal trends, margins and variance | P&L lines, historical cutoff and forecast assumptions |
| Credit | Borrowing coverage, maturity wall, leverage and covenant headroom | EBITDA build, tests by date, missing evidence and breaches |
| DCF | Equity bridge, cashflows, sensitivity grid and outcome distribution | Valuation date, terminal method and forecast table |
| Scenario | Tornado, scenario comparison, forecast fan and variance bridge | Input shocks, application warnings and unexplained changes |

The [PM decision example](../../examples/notebooks/09_reporting/pm_decisions.ipynb)
combines a six-metric table with holdings, liquidity, repriced VaR, a covenant test
and named stresses.
For a deeper attribution example, inspect the
[credit hierarchy](../../examples/notebooks/05_portfolio/credit_factor_hierarchy.ipynb).

## Reading the charts

- `yield_curve` plots continuously compounded zero rates and **interval** forwards
  between adjacent curve pillars. The [ECB yield curve overview](https://www.ecb.europa.eu/stats/financial_markets_and_interest_rates/euro_area_yield_curves/html/index.en.html)
  describes the related instantaneous forward convention.
- `calibration_residuals` uses signed step residuals in the displayed units and
  absolute tolerance ratios for a whole plan. It labels thresholds outside the
  visible range. Pass `max_quotes=None` to inspect every quote.
- `var_backtest` compares the realized outcome to the pre-issued VaR and ES,
  following the [market risk disclosure comparison](https://www.bis.org/committees/bcbs/basel-framework/standard/dis/50/inforce/2023-01-01/published/2020-03-27).
  Use `currency="USD"` for signed dollar P&L. Failed forecasts leave gaps and
  the Rust replay supplies breach flags. A tie does not count as a breach.
- `influence` sizes points by Cook's distance and labels the most influential
  row. Residuals retain outcome units. Inspect the underlying fit for warnings
  and unavailable statistics. For background, see the
  [regression diagnostics examples](https://www.statsmodels.org/stable/examples/notebooks/generated/regression_diagnostics.html).

- Separate signed P&L from positive loss measures. Respect the units on the
  result and supply currency labels where the engine has no currency field.
  Use separate axes for unrelated units or incompatible bump conventions.
- Forecast intervals and distributions require native evidence. Missing forecasts,
  unavailable confidence intervals and unassessed covenants have explicit markers
  or gaps. Consult the original diagnostics before interpreting a gap.
- A plotted comparison does not change the financial model. For example, an
  interval forward is sampled from the curve, a VaR breach comes from the
  replay, and a waterfall ends at the engine’s reported total.

## Coverage by workspace crate

Paths below follow the [workspace manifest](../../../Cargo.toml). Some crates
produce results through a shared binding. For a scalar such as one instrument’s
price, use a table or compare a set of prices across shocks. The chart layer
does not create paths or quantiles from a scalar.

| Workspace member | Result and notebook coverage |
|---|---|
| `finstack-quant/core` | Discount, forward, price, inflation, hazard and volatility objects feed curve, surface and survival plots. |
| `finstack-quant/calibration` | Step and plan residuals, success thresholds and the global Jacobian. Sequential fits without a Jacobian use residuals. |
| `finstack-quant/curve_fit` | Published cohort curves, convergence and effective sample support. Supply observed points separately when comparing the fit. |
| `finstack-quant/features` | Transformed panel columns by date and entity. Supply the original keys alongside the values. |
| `finstack-quant/analytics` | Performance, benchmark-relative results, correlation matrices, rolling statistics and risk. |
| `finstack-quant/econ` | Regression, time series, vintage forecasts, event studies, signal sorts, spreads and risk replay. |
| `finstack-quant/models` | Option profiles, pricing lattices, exercise decisions, joint stochastic states, distributions, convergence and credit scoring. |
| `finstack-quant/factor` | Factor sensitivities, Euler risk, budget utilization, scenario P&L and tail attribution. |
| `finstack-quant/portfolio` | Valuation, exposures, optimization, replay, currency-specific cashflows and linked Brinson and Campisi effects. |
| `finstack-quant/attribution` | Instrument and portfolio waterfall, bucket detail and return contributions. |
| `finstack-quant/cashflows` | Gross and net payments, resets, projected fixings, accrued interest, outstanding balances and sculpted debt service. |
| `finstack-quant/scenarios` | Portfolio revaluation, application warnings and holding-period return components. |
| `finstack-quant/margin` | Exposure profiles, XVA legs, initial and variation margin, netting sets, FRTB and SA-CCR. Expected exposures alone do not supply PFE quantiles. |
| `finstack-quant/statements` | Line items, scenario variance, forecast percentiles, breach probabilities and check results. |
| `finstack-quant/statements-analytics` | DCF, debt, credit ratios, checks, expected loss, recovery, buyout and relative value results. |
| `finstack-quant/covenants` | Dated tests against limits, signed headroom, breach probabilities and inactive tests. |
| `finstack-quant/valuations` | Cross-instrument metric comparisons, cashflow envelopes, scenario P&L distribution and visible risk coordinates. |
| `finstack-quant/valuations/core` | Common valuation results, metric units, risk series and Monte Carlo capture used by the pricing plots. |
| `finstack-quant/valuations/fixed-income` | Bond and loan schedules, price and spread curves, workout ladders, convertible values, DV01 and credit sensitivity. |
| `finstack-quant/valuations/rates` | Rate-sensitive PVs, bucketed DV01, coupon schedules and discounting. |
| `finstack-quant/valuations/credit` | Survival, hazard, base correlation, CS01 buckets and factor attribution. |
| `finstack-quant/valuations/equity` | Option payoff, model Greeks, volatility nodes and residual vega. |
| `finstack-quant/valuations/exotics` | Repricing profiles, exercise boundaries and sampled simulation outcomes. |
| `finstack-quant/valuations/fx` | Outright forwards, near and far settlement PVs and delta smiles. |
| `finstack-quant/valuations/structured-credit` | Pool runoff, concentration, waterfall allocations, coverage cushions, enhancement, tranche cashflows and scenario grids. |
| `finstack-quant/arrow-interchange` | Supplies result tables used for inspection, including findings and margin calls. |
| `finstack-quant` | Umbrella re-exports the domain results above. |
| `finstack-quant-py` | Hosts the optional notebook presentation code and exposes engine results. |
| `finstack-quant-wasm`, `finstack-quant-wasm/macros` | Other host and binding macros. No independent Python financial results. |
| `finstack-quant/valuations/macros` | Generates instrument and valuation plumbing. Plots use the resulting public values. |
| `finstack-quant/test-utils`, `finstack-quant/valuations/test-support` | Test fixtures and helpers, with no independent production results. |

## Adding a chart

Keep financial calculations in the Rust engine. Use the existing axes, date,
interval and waterfall helpers in `plots/_style.py`. Import Matplotlib locally
so that ordinary engine use has no plotting dependency. Add the function to
`plots/__init__.py` and both plot inventories in
[`parity_contract.toml`](../../parity_contract.toml). Include a runnable example,
a numerical test against the native result, and an executable `plots.name(...)`
cell in the linked notebook. The suite checks the public surface and the
examples. The notebook runner checks the cells end to end.
