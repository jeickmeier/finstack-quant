# Notebook plots

Install `finstack-quant-py[plots]` in an existing kernel, or use the `notebooks`
extra for Jupyter and Matplotlib together. Importing the package leaves Matplotlib
and the compiled extension unloaded until they are needed.

**One object draws itself.** `curve.plot()` draws the main chart of a curve and
`curve.plot.discount_factors()` another one. Press Tab after `curve.plot.` to
list them. Market data, cashflows, pricing and risk results, `Performance`,
portfolio, margin and XVA results, financial statements, covenants and company
valuations all have a `plot`.

**Compare independent results with a function** in
`finstack_quant.reporting.plots`, such as `plots.cs01(marks)`.

For a single-panel chart, pass `ax=` to reuse a subplot, or omit it for a new
figure. The return value is the Matplotlib `Axes`. Use it for annotations,
comparison series and reference lines. The charts preserve existing artists and
custom titles. You control the layout, display, and export.

An Econ `ExhibitFit` stores a complete panel layout. Its `plot()` returns
a Matplotlib `Figure` with all selected panels, their shared axes and
stored uncertainty bands. In Jupyter, put `exhibit.plot()` last in a cell or
use `display(exhibit.plot())` to show the standalone figure beside other output.
For a pyplot-managed figure, pass your own axes. The [publication example](../../examples/scripts/publication.py)
shows how to export the figure or offer offline response and shock choices.
Choose `kind="line"`, `"step"`, `"scatter"` or `"bar"`. For aligned series without
bands, `kind="heatmap"` uses a color scale in the panel's units. Use
`exhibit.plot.panel("Output", ax=ax)` to draw just one panel on your own axes.

For [regression scenarios](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb),
`tables.predictions(fit, cases)` keeps the DataFrame index as case labels.
Logit gives event probabilities, OLS and Huber report point estimates, and
quantile fits label columns by probability. For multivariate paths, use
`tables.forecast_grid(fit)` to select a forecast by horizon and series name.
The [credit example](../../examples/notebooks/08_econometrics/credit_analysts/borrower_credit.ipynb)
uses `credit.survival_path` and `credit.grade_transitions` to put horizon,
exit cause and grade labels on the fitted probabilities.

An Econ `ReportFit` keeps estimates at their original precision. Call
`report.plot()` for all coefficients or select terms and equations by name.
For example, after [fitting the shipment model](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb),
compare the fitted path with the residuals on the same figure.

```python
import matplotlib.pyplot as plt

fig, (left, right) = plt.subplots(1, 2, figsize=(10, 3), layout="constrained")
summary.plot.fitted(ax=left)
summary.plot.residuals(against="fitted", ax=right)
fig.savefig("shipments.svg")
```

For a multi-equation model, pass `equation=` to select the outcome for
predictions, fitted values and residuals. Unavailable diagnostics raise
`ValueError`. The plots use the saved estimates and interval endpoints.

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

prices = pd.DataFrame(
    {"Fund": [100, 103, 96, 102, 104], "Market": [100, 101, 98, 99, 103]},
    index=pd.date_range("2025-01-06", periods=5),
)
perf = Performance(prices)
fig, (top, bottom) = plt.subplots(2, 1, sharex=True, layout="constrained")
perf.plot(ax=top)
for name in prices:
    perf.plot.drawdown(ticker=name, ax=bottom)
bottom.axhline(-0.05, color="gray", linestyle=":", label="Review at −5%")
bottom.legend()
plt.show()
```

Decimal returns stay in decimal coordinates. A line at −0.05 appears at −5%.
For a large matrix, use `fig.colorbar(ax.images[-1], ax=ax)` to show the scale.
For publication, use the figure’s `savefig` method. For further analysis, use the
underlying result’s table exports. For example, use `report.to_findings_table().to_pandas()`
beside `report.plot()` for a statement check suite.

## Repricing sweeps and contract terms

Import `reporting` from `finstack_quant`. For a single instrument use
`profile = reporting.PriceProfile.sweep(levels, reprice)`. The callback
takes one level and returns its valuation. For a grid pass pairs of coordinates
to `reporting.MetricGrid.sweep`. The result keeps observations in input order.
Draw `profile.plot(xlabel="Rate (bp)")` or export `profile.to_pandas()`.
Metric columns use the prefix `metric::` and retain native values. If you
already have a mapping, pass it to the constructor directly.

For credit curves pass ordered (contract, mark) pairs. For futures pass
expiry dates mapped to marks. FX forwards capture market rates when the
curve is built. Each curve keeps the terms needed by its own chart and table.

## Chart index

Every chart is listed once and links a notebook that draws it. In Jupyter, use
`curve.plot.discount_factors?` or `MetricGrid.plot?` for conventions, arguments
and an independent example.

### Charts of one object

Find the class of the object you hold. `obj.plot()` draws the main chart and
`obj.plot.<name>()` each of the others. A dash means the class has named charts only.

#### Market data and calibration

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `DiscountCurve` | [Zero yields and the forwards between pillars](../../examples/notebooks/01_foundations/market_data/discount_curves.ipynb) | [`discount_factors`](../../examples/notebooks/01_foundations/market_bootstrap_tour.ipynb) |
| `ForwardCurve` | [Projection forwards by date](../../examples/notebooks/01_foundations/market_data/forward_curves.ipynb) |  |
| `HazardCurve` | [Default intensity in each interval](../../examples/notebooks/01_foundations/market_data/hazard_curves.ipynb) | [`survival`](../../examples/notebooks/01_foundations/market_data/hazard_curves.ipynb) |
| `InflationCurve` | [Annualized inflation to each maturity](../../examples/notebooks/01_foundations/market_data/inflation_curves.ipynb) |  |
| `PriceCurve` | [Forward strip of a commodity or volatility index](../../examples/notebooks/01_foundations/market_data/price_and_vix_curves.ipynb) |  |
| `BaseCorrelationCurve` | [Base correlation by detachment](../../examples/notebooks/02_pricing/credit/index_tranches_and_base_correlation.ipynb) |  |
| `VolSurface` | [Volatility by expiry and strike or tenor](../../examples/notebooks/01_foundations/market_data/vol_surfaces.ipynb) | [`smile`](../../examples/notebooks/01_foundations/market_data/vol_surfaces.ipynb) |
| `FxDeltaVolSurface` | [FX smiles at the market delta pillars](../../examples/notebooks/01_foundations/market_data/vol_surfaces.ipynb) |  |
| `VolCube` | [A SABR parameter or the forward rate across the cube](../../examples/notebooks/02_pricing/rates/caps_and_swaptions.ipynb) |  |
| `VolCubeExpirySlice` | [Swaption smiles by tenor at one expiry](../../examples/notebooks/02_pricing/rates/caps_and_swaptions.ipynb) |  |
| `SabrSmile` | [Fitted smile with its market quotes](../../examples/notebooks/01_foundations/market_data/sabr_volatility.ipynb) |  |
| `CalibrationReport` | [Calibration errors against the acceptance limit](../../examples/notebooks/01_foundations/market_bootstrap_tour.ipynb) | [`jacobian`](../../examples/notebooks/01_foundations/market_bootstrap_tour.ipynb) |
| `PublishedCurve` | [Fitted base curves by cohort](../../examples/notebooks/03_analytics/curve_fitting.ipynb) |  |
| `Diagnostics` | [Rows and effective sample size behind each fitted curve](../../examples/notebooks/03_analytics/curve_fitting.ipynb) |  |
| `YieldForecast` | [Diebold-Li forecast with its 95% band](../../examples/notebooks/01_foundations/market_data/dynamic_term_structure.ipynb) |  |
| `YieldPca` | [Yield change along each principal component](../../examples/notebooks/01_foundations/market_data/dynamic_term_structure.ipynb) |  |

#### Cashflows and payment terms

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `InstrumentCashflowEnvelope` | [Dated settlements of a priced instrument](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb) | [`buckets`](../../examples/notebooks/02_pricing/rates/swaps.ipynb), [`outstanding_balance`](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb), [`coupon_rates`](../../examples/notebooks/02_pricing/credit/term_loans.ipynb), [`ladder`](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb), [`leg_pv`](../../examples/notebooks/02_pricing/rates/swaps.ipynb), [`pv_bridge`](../../examples/notebooks/02_pricing/fixed_income/inflation_linked.ipynb), [`inflation_index_ratio`](../../examples/notebooks/02_pricing/fixed_income/inflation_linked.ipynb), [`prepayment_speed`](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) |
| `CashFlowSchedule` | [Dated settlements of a contractual schedule](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb) | [`buckets`](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb), [`outstanding_balance`](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb), [`coupon_rates`](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb), [`projected_fixings`](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb) |
| `AccrualIndex` | [Accrued interest by settlement date](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb) |  |
| `SculptedDebtResult` | [Debt service against available cash, or DSCR](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb) |  |
| `DefaultModelSpec` | [Default rates by seasoning month](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) |  |

#### Pricing results and instruments

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `RiskLadder` | [P&L at each shock](../../examples/notebooks/02_pricing/risk_ladders.ipynb) | [`delta`](../../examples/notebooks/02_pricing/risk_ladders.ipynb), [`gamma`](../../examples/notebooks/02_pricing/risk_ladders.ipynb) |
| `ValuationResult` | — | [`key_rate_dv01`](../../examples/notebooks/02_pricing/fixed_income/bond_risk.ipynb), [`cs01`](../../examples/notebooks/02_pricing/fixed_income/credit_and_pik_bonds.ipynb), [`bucketed_cs01`](../../examples/notebooks/02_pricing/fixed_income/credit_and_pik_bonds.ipynb), [`vega_heatmap`](../../examples/notebooks/02_pricing/equity/equity_options.ipynb), [`metric_buckets`](../../examples/notebooks/02_pricing/instrument_metrics.ipynb), [`theta_bridge`](../../examples/notebooks/02_pricing/composite_risk.ipynb), [`carry_bridge`](../../examples/notebooks/02_pricing/composite_risk.ipynb) |
| `VarResult` | [P&L by historical scenario with VaR and ES](../../examples/notebooks/02_pricing/composite_risk.ipynb) |  |
| `BondBreakevenLadder` | [Yield or spread move that offsets carry](../../examples/notebooks/02_pricing/breakeven.ipynb) |  |
| `BondWorkoutLadder` | [Yield or I-spread to each exit, worst marked](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb) |  |
| `ConvertibleSpotLadder` | [Price, conversion value and bond floor by stock price](../../examples/notebooks/02_pricing/equity/convertible_bonds.ipynb) |  |
| `EquityOption` | — | [`expiry_payoff`](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) |
| `Basket` | — | [`weights`](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) |
| `PrivateMarketsFund` | — | [`cashflows`](../../examples/notebooks/02_pricing/private/private_markets.ipynb) |
| `RealEstateAsset` | — | [`cashflows`](../../examples/notebooks/02_pricing/private/private_markets.ipynb) |

#### Structured credit

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `SimulationDiagnostics` | — | [`pool_balances`](../../examples/notebooks/02_pricing/structured/loan_pool_tranching.ipynb), [`pool_factor`](../../examples/notebooks/02_pricing/structured/clo.ipynb), [`pool_credit_flows`](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb), [`excess_spread`](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb), [`coverage_cushion`](../../examples/notebooks/02_pricing/structured/clo.ipynb), [`credit_enhancement`](../../examples/notebooks/02_pricing/structured/clo.ipynb), [`payment_waterfall`](../../examples/notebooks/02_pricing/structured/clo.ipynb) |
| `TrancheCashflows` | [Interest and principal paid on each date](../../examples/notebooks/02_pricing/structured/clo.ipynb) |  |
| `ScenarioTable` | [Tranche result by prepayment and default rate](../../examples/notebooks/02_pricing/structured/clo.ipynb) |  |
| `PoolReport` | [Largest exposures as a share of the pool](../../examples/notebooks/02_pricing/structured/clo.ipynb) |  |
| `FacilityProjection` | [Advances, collections and net cash to the lender](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb) |  |

#### Models and simulation

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `OptionMarketParams` | — | [`profile`](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) |
| `DeltaHedgeLedger` | [Daily hedged P&L against its gamma-theta estimate](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) |  |
| `TreeDataset` | [Pricing lattice with branches and exercise decisions](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb) | [`exercise_values`](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb) |
| `PathDataset` | [Paths captured from a pricing run](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb) | [`terminal_distribution`](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb), [`state_distribution`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb), [`state_phase`](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb), [`payoffs`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb), [`events`](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb), [`payoff_distribution`](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb), [`revolver_utilization`](../../examples/notebooks/02_pricing/credit/revolvers.ipynb) |
| `PathSummary` | [Paths from `simulate_paths`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb) | [`terminal_distribution`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb), [`state_distribution`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb), [`state_phase`](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb) |
| `SimulatedPaths` | [Asset-value paths of a structural credit model](../../examples/notebooks/07_advanced_quant/correlation/structural_credit_models.ipynb) |  |
| `LsmcResult` | [Exercise boundary fitted by least-squares Monte Carlo](../../examples/notebooks/07_advanced_quant/monte_carlo/american_options.ipynb) |  |
| `PortfolioLossResult` | [Loss distribution with VaR and ES](../../examples/notebooks/07_advanced_quant/correlation/portfolio_default_simulation.ipynb) |  |

#### Performance and signals

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `Performance` | [Compounded returns by ticker](../../examples/notebooks/03_analytics/performance_analytics.ipynb) | [`drawdown`](../../examples/notebooks/03_analytics/performance_analytics.ipynb), [`monthly_returns`](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb), [`period_returns`](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb), [`return_distribution`](../../examples/notebooks/03_analytics/performance_analytics.ipynb), [`risk_return`](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb), [`relative_performance`](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb), [`capture_ratios`](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb) |
| `DatedSeries` | [A rolling return, volatility, Sharpe or Sortino](../../examples/notebooks/03_analytics/performance_analytics.ipynb) |  |
| `LookbackReturns` | [Month, quarter and year-to-date returns](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb) |  |
| `RollingGreeks` | [Rolling alpha or beta](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) |  |
| `MultiFactorResult` | [Factor betas of a fitted portfolio](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) |  |
| `CorrelationResult` | [Correlation matrix of the common sample](../../examples/notebooks/03_analytics/performance_analytics.ipynb) |  |
| `PanelTransformResult` | [A transformed signal through time by entity](../../examples/notebooks/03_analytics/feature_transforms.ipynb) | [`heatmap`](../../examples/notebooks/03_analytics/feature_transforms.ipynb) |

#### Portfolio, risk and attribution

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `PortfolioValuation` | [Positions ranked by absolute value](../../examples/notebooks/05_portfolio/portfolio_construction_and_valuation.ipynb) |  |
| `PortfolioMetrics` | [One sensitivity by entity or risk coordinate](../../examples/notebooks/05_portfolio/portfolio_risk_and_cashflows.ipynb) |  |
| `PortfolioCashflows` | [Net cash by date in one currency](../../examples/notebooks/05_portfolio/portfolio_risk_and_cashflows.ipynb) |  |
| `PortfolioOptimizationResult` | [Current and optimized weights](../../examples/notebooks/05_portfolio/portfolio_optimization.ipynb) |  |
| `WeightAllocationResult` | [Capital weight of each strategy](../../examples/notebooks/05_portfolio/portfolio_risk_decomposition.ipynb) |  |
| `ReplayResult` | [Marks or P&L through a historical replay](../../examples/notebooks/05_portfolio/historical_replay.ipynb) |  |
| `RiskBudgetResult` | [VaR used against each position's budget](../../examples/notebooks/05_portfolio/portfolio_risk_decomposition.ipynb) |  |
| `PositionRiskDecomposition` | [Component VaR and ES by position](../../examples/notebooks/05_portfolio/portfolio_risk_decomposition.ipynb) |  |
| `RiskDecomposition` | [Risk contributions by factor, with the residual](../../examples/notebooks/03_analytics/factor_sensitivity.ipynb) |  |
| `SensitivityMatrix` | [Position sensitivities by factor](../../examples/notebooks/03_analytics/factor_sensitivity.ipynb) |  |
| `FactorPnlProfile` | [Repriced P&L across one factor's shocks](../../examples/notebooks/03_analytics/factor_sensitivity.ipynb) |  |
| `StressAttribution` | [Position P&L in the tail scenarios](../../examples/notebooks/09_reporting/portfolio_and_risk.ipynb) |  |
| `PnlAttribution` | [One instrument's P&L by factor](../../examples/notebooks/02_pricing/pnl_attribution.ipynb) | [`detail`](../../examples/notebooks/02_pricing/pnl_attribution.ipynb) |
| `PortfolioAttribution` | [The book's P&L by factor](../../examples/notebooks/05_portfolio/portfolio_at_scale.ipynb) |  |
| `ReturnContributionResult` | [Return contribution by instrument, group or factor](../../examples/notebooks/03_analytics/return_contribution.ipynb) |  |
| `BrinsonPeriodResult` | [Allocation, selection and interaction in one period](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) |  |
| `CarinoLinkedAttribution` | [The same effects linked across periods](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) |  |
| `FiAttributionResult` | [Active bond return through the Campisi effects](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) |  |
| `FiCarinoLinkedResult` | [The Campisi effects linked across periods](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) |  |
| `ScenarioPnl` | [One scenario's P&L by position](../../examples/notebooks/06_scenarios/scenarios_and_stress_testing.ipynb) |  |
| `HorizonResult` | [Holding-period return by source](../../examples/notebooks/06_scenarios/horizon_total_return.ipynb) |  |

#### Margin, XVA and capital

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `ExposureProfile` | [Expected positive and negative exposure with marks](../../examples/notebooks/07_advanced_quant/xva.ipynb) |  |
| `XvaResult` | [Credit and funding adjustments up to the total](../../examples/notebooks/07_advanced_quant/xva.ipynb) | [`buckets`](../../examples/notebooks/07_advanced_quant/margin_and_exposure.ipynb), [`effective_exposure`](../../examples/notebooks/07_advanced_quant/xva.ipynb) |
| `ImProfile` | [Expected posted initial margin over the horizon](../../examples/notebooks/07_advanced_quant/xva.ipynb) |  |
| `MarginCallSchedule` | [Variation margin by settlement date](../../examples/notebooks/07_advanced_quant/margin_and_exposure.ipynb) |  |
| `ImResult` | [Initial margin by component](../../examples/notebooks/07_advanced_quant/collateral_and_initial_margin.ipynb) |  |
| `PortfolioMarginResult` | [Initial and variation margin by netting set](../../examples/notebooks/07_advanced_quant/margin_and_exposure.ipynb) |  |
| `FrtbSbaResult` | [Sensitivity, default and residual risk charges](../../examples/notebooks/07_advanced_quant/frtb_from_quotes.ipynb) | [`scenarios`](../../examples/notebooks/07_advanced_quant/regulatory_capital.ipynb) |
| `FrtbSensitivities` | [One risk class's sensitivities before weighting](../../examples/notebooks/07_advanced_quant/frtb_from_quotes.ipynb) |  |
| `EadResult` | [SA-CCR add-on by asset class](../../examples/notebooks/07_advanced_quant/regulatory_capital.ipynb) |  |

#### Statements and credit

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `StatementResult` | [Chosen lines by fiscal period](../../examples/notebooks/04_statement_modeling/statement_modeling.ipynb) |  |
| `SensitivityResult` | — | [`tornado`](../../examples/notebooks/04_statement_modeling/statement_analytics.ipynb) |
| `VarianceReport` | [Comparison case less its baseline](../../examples/notebooks/04_statement_modeling/statement_analytics.ipynb) |  |
| `BridgeChart` | [Baseline to comparison value, driver by driver](../../examples/notebooks/09_reporting/dcf_and_scenarios.ipynb) |  |
| `CheckReport` | [Check outcomes, with missing evidence kept apart](../../examples/notebooks/04_statement_modeling/models/borrower_model.ipynb) |  |
| `NormalizationResult` | [Reported to adjusted value through each add-back](../../examples/notebooks/04_statement_modeling/models/normalization_and_adjustments.ipynb) |  |
| `ArdlSimulation` | [Forecast median and P10 to P90 band](../../examples/notebooks/08_econometrics/financial_analysts/quarterly_borrower.ipynb) |  |
| `MonteCarloResults` | [Median forecast with its simulated band](../../examples/notebooks/04_statement_modeling/statement_analytics.ipynb) |  |
| `CapitalStructureCashflows` | [Interest, principal and equity distributions by period](../../examples/notebooks/04_statement_modeling/models/debt_waterfall.ipynb) |  |
| `CapitalStructureSummary` | [Debt outstanding by maturity year](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) |  |
| `ScoreSeries` | [Credit scores and risk zones](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) |  |
| `CreditAssessment` | [Leverage and interest coverage through time](../../examples/notebooks/04_statement_modeling/models/credit_analysis.ipynb) |  |
| `CreditContextReport` | [One borrowing's debt service, coverage or collateral ratio](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) |  |
| `CovenantForecast` | [Projected metric against its limit at each test](../../examples/notebooks/09_reporting/pm_decisions.ipynb) | [`headroom`](../../examples/notebooks/04_statement_modeling/models/covenant_monitoring.ipynb), [`breach_probability`](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) |
| `StatementCovenantAssessment` | [A covenant's cushion through time](../../examples/notebooks/04_statement_modeling/models/covenant_monitoring.ipynb) |  |
| `MonteCarloBreachResult` | [Simulated breach probability by period](../../examples/notebooks/09_reporting/dcf_and_scenarios.ipynb) |  |
| `WeightedEclResult` | [Expected loss by scenario and its weighted share](../../examples/notebooks/04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) | [`profile`](../../examples/notebooks/04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) |
| `RecoveryWaterfallReport` | [Recovery and shortfall by tranche](../../examples/notebooks/04_statement_modeling/models/debt_waterfall.ipynb) |  |
| `EntityRecovery` | [Recovery and shortfall by claim](../../examples/notebooks/02_pricing/credit/credit_events_and_restructuring.ipynb) |  |

#### Company valuation

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `CorporateValuationResult` | [Enterprise value to equity value](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) | [`cashflows`](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) |
| `DcfSensitivityGridResult` | [Enterprise value by WACC and terminal assumption](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) |  |
| `DcfDistributionResult` | [Company value across simulated forecasts](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) |  |
| `DcfShockReport` | [Enterprise value change for each low and high input](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) |  |
| `LboResult` | [Exit enterprise value to the sponsor's equity](../../examples/notebooks/04_statement_modeling/models/lbo_analysis.ipynb) |  |
| `RelativeValueDimension` | [The subject against its peers and the fitted line](../../examples/notebooks/04_statement_modeling/models/comparable_company_analysis.ipynb) |  |
| `RelativeValueReport` | [The subject's multiple against the peer range](../../examples/notebooks/04_statement_modeling/models/comparable_company_analysis.ipynb) |  |

#### Econometrics

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `EvaluateSignalsFit` | [Mean premia by holding horizon](../../examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb) | — |
| `ExhibitFit` | [Ordered panels with labelled axes and intervals](../../examples/notebooks/08_econometrics/macro_strategists/latent_states.ipynb) | [`panel`](../../examples/notebooks/08_econometrics/macro_strategists/monetary_policy.ipynb) |
| `FeFit` | [Within-panel coefficient intervals](../../examples/notebooks/08_econometrics/quantitative_researchers/instrumental_variables.ipynb) | [`residuals`](../../examples/notebooks/08_econometrics/quantitative_researchers/instrumental_variables.ipynb) |
| `ForecastEvaluation` | [Forecast errors by scheduled period](../../examples/notebooks/08_econometrics/financial_analysts/forecast_selection.ipynb) | [`paths`](../../examples/notebooks/08_econometrics/financial_analysts/forecast_selection.ipynb) |
| `IvFit` | [Instrumental variable estimates and intervals](../../examples/notebooks/08_econometrics/quantitative_researchers/instrumental_variables.ipynb) | — |
| `ReportFit` | [Coefficients by equation](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb) | [`coefficients`](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb), [`predictions`](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb), [`fitted`](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb), [`residuals`](../../examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb) |
| `SignalHorizon` | [Dated signal premia](../../examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb) | — |
| `LinearFit` | [Coefficients with confidence intervals](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb) | [`residuals`](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb), [`influence`](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb) |
| `LogitFit` | [Log-odds coefficients with available standard errors](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb) | — |
| `QuantileFit` | [Coefficients across quantiles with optional bootstrap intervals](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb) | — |
| `RobustFit` | [Huber coefficients with optional bootstrap intervals](../../examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb) | — |
| `RollingFit` | [One coefficient through time with its band](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) | — |
| `CorrelogramFit` | [Autocorrelation by lag](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) | — |
| `DidFit` | [Effect before and after adoption](../../examples/notebooks/08_econometrics/quantitative_researchers/policy_effects.ipynb) | — |
| `GarchFit` | [Fitted variance with its forecast](../../examples/notebooks/08_econometrics/risk_analysts/changing_exposures.ipynb) | — |
| `RegimeFit` | [Probability of one regime](../../examples/notebooks/08_econometrics/risk_analysts/changing_exposures.ipynb) | — |
| `PcaFit` | [Variance share of each component](../../examples/notebooks/08_econometrics/financial_analysts/revenue_drivers.ipynb) | [`pca_loadings`](../../examples/notebooks/08_econometrics/financial_analysts/revenue_drivers.ipynb) |
| `KalmanFit` | [State before and after each update](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) | — |
| `ArimaFit` | [Conditional mean with forecast error bands](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) | — |
| `VarFit` | [Conditional mean with forecast error bands](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) | [`impulse_response`](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb), [`variance_decomposition`](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) |
| `ForecastSummary` | [Bias, MAE and RMSE by model](../../examples/notebooks/08_econometrics/financial_analysts/forecast_selection.ipynb) | [`quantile_calibration`](../../examples/notebooks/08_econometrics/financial_analysts/forecast_selection.ipynb) |
| `ForecastExplanation` | [What changed between two forecasts](../../examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) | [`error_breakdown`](../../examples/notebooks/08_econometrics/financial_analysts/quarterly_borrower.ipynb) |
| `DecompositionFit` | [Technology and demand effects by sector](../../examples/notebooks/08_econometrics/risk_analysts/sector_scenarios.ipynb) | — |
| `SignalStudy` | [Information coefficient by date](../../examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb) | [`quantile_returns`](../../examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb), [`signal_decay`](../../examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb) |
| `SpreadStudy` | [Spread in training and holdout](../../examples/notebooks/08_econometrics/portfolio_managers/credit_relative_value.ipynb) | [`spread_zscore`](../../examples/notebooks/08_econometrics/portfolio_managers/credit_relative_value.ipynb) |
| `RiskReplay` | [Outcomes against forecast VaR and ES](../../examples/notebooks/08_econometrics/risk_analysts/changing_exposures.ipynb) | — |

#### Scenario sweeps and contract curves

| Object | `obj.plot()` | `obj.plot.<name>()` |
|---|---|---|
| `PriceProfile` | [Value or a measure along one input](../../examples/notebooks/02_pricing/pricing_fundamentals.ipynb) | — |
| `MetricGrid` | [Value or a measure across two inputs](../../examples/notebooks/02_pricing/instrument_metrics.ipynb) | — |
| `PriceYield` | [Clean price by yield](../../examples/notebooks/02_pricing/fixed_income/bonds_and_yield.ipynb) | — |
| `PriceSpread` | [Clean price by spread](../../examples/notebooks/02_pricing/fixed_income/bonds_and_yield.ipynb) | — |
| `HorizonSweep` | [Holding-period return along a scenario shock](../../examples/notebooks/06_scenarios/horizon_total_return.ipynb) | — |
| `PikToggle` | [PIK election and default rates of a toggle bond](../../examples/notebooks/02_pricing/fixed_income/credit_and_pik_bonds.ipynb) | — |
| `PrepaymentSensitivity` | [Mortgage value or measure by prepayment speed](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) | — |
| `McConvergence` | [Price estimate as paths are added](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb) | — |
| `EstimateProfile` | [Estimates with 95% confidence intervals](../../examples/notebooks/07_advanced_quant/monte_carlo/option_greeks_by_method.ipynb) | — |
| `ExecutionCost` | [Expected impact cost against timing risk](../../examples/notebooks/05_portfolio/liquidity_risk.ipynb) | — |
| `CdsSpreadCurve` | [Par spread by maturity](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb) | — |
| `CdsOptionSmile` | [Implied volatility by strike](../../examples/notebooks/02_pricing/credit/credit_index_and_options.ipynb) | — |
| `TrancheLosses` | [Expected loss by tranche](../../examples/notebooks/02_pricing/credit/credit_index_and_options.ipynb) | — |
| `FuturesCurve` | [Futures price by expiry](../../examples/notebooks/02_pricing/equity/listed_options.ipynb) | — |
| `FxForwardCurve` | [Outright forward by maturity](../../examples/notebooks/02_pricing/fx_commodity/fx_instruments.ipynb) | — |

### Comparisons of independent results

Import these with `from finstack_quant.reporting import plots`. A mark is the
`ValuationResult` of `price_instrument`. For the ARDL simulation fan,
use `sim.plot()` on the result of `econ.simulate_ardl`.

| Function | Takes | Shows |
|---|---|---|
| [`plots.coefficients`](../../examples/notebooks/08_econometrics/quantitative_researchers/instrumental_variables.ipynb) | Labelled linear fits | One term across models |
| [`plots.forecast_fan`](../../examples/notebooks/08_econometrics/financial_analysts/quarterly_borrower.ipynb) | Forecasts with marginal variances or paired bounds | Shaded ranges by period, with whiskers for isolated intervals |
| [`plots.metric_comparison`](../../examples/notebooks/02_pricing/pricing_across_asset_classes.ipynb) | Marks of several instruments | One reported measure by instrument |
| [`plots.metric_history`](../../examples/notebooks/02_pricing/instrument_metrics.ipynb) | Marks of one instrument by date | One measure through time |
| [`plots.scenario_comparison`](../../examples/notebooks/06_scenarios/scenarios_and_stress_testing.ipynb) | Levels or P&L by scenario | One value for each named scenario |
| [`plots.spread_duration`](../../examples/notebooks/02_pricing/fixed_income/bonds_and_yield.ipynb) | Marks of several bonds | Spread against duration or average life |
| [`plots.cds_legs`](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb) | CDS marks | Premium and protection legs with the net value |
| [`plots.cs01`](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb) | Marks of several instruments | Value change for 1 bp wider spreads |
| [`plots.fund_multiples`](../../examples/notebooks/02_pricing/private/private_markets.ipynb) | Fund marks by date | DPI and TVPI |
| [`plots.property_coverage`](../../examples/notebooks/02_pricing/private/private_markets.ipynb) | Levered property marks | Minimum DSCR by financing case |
| [`plots.metric_tests`](../../examples/notebooks/08_econometrics/portfolio_managers/manager_selection.ipynb) | `econ.metric_test` by label | Estimates with bootstrap intervals |

## Instrument diagnostics

The [instrument coverage table](INSTRUMENTS.md) lists the results available
for each of the 79 reference cases. Use the following entry points when
building an analysis in a notebook.

- **Metrics.** Check `result.metrics` and `result.metric_units()`. Use an exact
  key in `plots.metric_history`, `plots.metric_comparison`, `PriceProfile.plot` or
  `MetricGrid.plot`.
  Use `result.plot.metric_buckets` for all coordinates under a base such as `delta`.
  A single unknown unit is marked explicitly. Supply a common `unit=` to
  compare unknowns after confirming the contract conventions. This changes
  the label only. A clean quote per 100 and a decimal yield use different
  coordinates even when both axes show percent signs.
- **Cashflows.** Start from `flows = instrument_cashflows(...)`. For payment
  timing use `flows.plot()`. For period netting use `flows.plot.buckets` with an
  explicit calendar. Keep currency legs separate. To reconcile to the reporting
  currency use `flows.plot.pv_bridge` and `flows.plot.leg_pv`. Noncash principal
  movements belong on `flows.plot.outstanding_balance`. A `CashFlowSchedule`
  draws its payments, buckets, balance and coupon rates the same way.
  Use `schedule.plot.projected_fixings(rate=True)` to inspect the underlying
  rate before coupon adjustments. Omit `rate=True` for raw FX quotes.
- **Shock ladders.** Pass a one-factor repricing function to
  `valuations.instruments.risk_ladder`. Apply each shock independently to the
  original market. Set `spot=` for percentage shocks or omit it for additive
  basis points. Draw P&L with `ladder.plot()` and sensitivities with
  `ladder.plot.delta()` and `ladder.plot.gamma()`. Use `ladder.to_arrow()` or
  `ladder.to_pandas()` for a table. The chart units distinguish curvature per unit of the
  underlying squared from curvature per bp squared. Check the factor, bump
  size and sampling noise before interpreting a small gamma.
- **Credit spreads.** Request `cs01` for a parallel widening and use
  `plots.cs01` to compare signed exposures. Request `bucketed_cs01` separately
  for tenor bars when the valuation provides them. A cash bond with a single
  Z-spread has no independent tenor quotes. An index TRS requires the
  underlying’s explicit `spread_duration_id` and a unitless market observation.
- **Option trees.** Start from `tree = result.capture.tree`. Use `tree.plot()`
  for the lattice and `tree.plot.exercise_values(step=...)` for one decision
  date. Select a compact capture window to read conditional
  probabilities and propagated values. The date of the last retained level
  can precede expiry. The tree uses the kernel's units before position sizing.
- **Model dynamics.** Start from `paths = result.capture.paths`. Use
  `paths.plot()` and `paths.plot.state_phase` to track the same physical paths.
  Overlay `paths.plot.events` to see when paths stop. Read sample counts on
  `paths.plot.state_distribution` before comparing dates.
  `paths.plot.payoff_distribution` describes retained outcomes. For estimator
  uncertainty use `McConvergence.plot`. The result of `simulate_paths` has the
  state charts too.
  The [pricing capture guide](../../../docs/PRICING_CAPTURE.md) describes
  state retention, truncation and sampling.

For examples of contract conventions, see CME Group’s
[futures curve explanation](https://www.cmegroup.com/education/courses/introduction-to-ferrous-metals/what-is-contango-and-backwardation)
and [option calculator](https://www.cmegroup.com/tools-information/quikstrike/options-calculator.html).

## Compose an analyst view

The ten former HTML layouts are now examples of combinations you can change
in a cell. Start with one result, choose the relevant panels and keep numerical
detail in native tables or DataFrames. The [chart index](#chart-index) links a
notebook for each panel named below.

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

- `DiscountCurve.plot()` shows continuously compounded zero rates and **interval** forwards
  between adjacent curve pillars. The [ECB yield curve overview](https://www.ecb.europa.eu/stats/financial_markets_and_interest_rates/euro_area_yield_curves/html/index.en.html)
  describes the related instantaneous forward convention.
- `CalibrationReport.plot()` uses signed step residuals in the displayed units and
  absolute tolerance ratios for a whole plan. It labels thresholds outside the
  visible range. Pass `max_quotes=None` to inspect every quote.
- `RiskReplay.plot` compares the realized outcome to the pre-issued VaR and ES,
  following the [market risk disclosure comparison](https://www.bis.org/committees/bcbs/basel-framework/standard/dis/50/inforce/2023-01-01/published/2020-03-27).
  Use `currency="USD"` for signed dollar P&L. Failed forecasts leave gaps and
  the Rust replay supplies breach flags. A tie does not count as a breach.
- `LinearFit.plot.influence` sizes points by Cook's distance and labels the most influential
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

First choose where the chart belongs. A chart of one engine object is a method on
that object's `plot`. A comparison of independent results is a function in `plots`. No chart is offered both ways
([ADR 0050](../../../docs/decisions/standards/0050-charts-on-the-objects-they-draw.md)).

**For a chart of one object**, add a method to the helper class of its engine class,
such as `DiscountCurvePlots` in `plots/_markets.py`:

- `__call__` is the main chart, the one that answers "show me this object". Leave it
  out when the class has no such chart.
- Every other chart is a named method. Leave out what the object already says:
  `payoffs`, not `path_payoffs`.
- Take only the options that apply to this class.

An engine class that has no helper yet also needs four things:

1. A `<Class>Plots` helper class, exported from `accessors.py`.
2. A `plot_accessor!` call beside the class's `#[pymethods]` in the binding.
3. A `plot` property in the class's stub.
4. A rebuilt extension: `mise run python-build`.

**For a function**, define it in the module of its subject under `plots/` and export
it from `plots/__init__.py`.

Both kinds follow the same rules:

- Read engine results and calculate nothing. A missing number belongs in the Rust
  engine first.
- Draw into one axes, accept `ax=` and return the axes. Use the axis, date, interval
  and waterfall helpers in `plots/_style.py`.
- Import Matplotlib inside the function, so reading `obj.plot` does not load it.
- List a new helper class or function in both places of
  [`parity_contract.toml`](../../parity_contract.toml).

Then give the chart its evidence:

- A runnable example. The main chart's example belongs on the helper class, any other
  chart's on its method.
- A test that compares the drawn numbers with the native result.
- A call in an example notebook, and an entry in the [chart index](#chart-index) that
  links it.

The test suite checks the public surface, the examples and the index. A full run of the
notebook runner fails if no notebook draws a public chart, or if the notebook linked in
the index does not draw it.
