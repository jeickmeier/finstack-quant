# Notebook plots

Install `finstack-quant-py[plots]` in an existing kernel, or use the `notebooks`
extra for Jupyter and Matplotlib together. Importing the package leaves Matplotlib
and the compiled extension unloaded until they are needed.

**One object draws itself.** `curve.plot()` draws the main chart of a curve and
`curve.plot.discount_factors()` another one. Press Tab after `curve.plot.` to
list them. Market data, cashflows, pricing and risk results, `Performance`,
portfolio, margin and XVA results, financial statements, covenants and company
valuations all have a `plot`.

**Several objects, a plain dictionary or a generic table use a function** in
`finstack_quant.reporting.plots`, such as `plots.cs01(marks)`.

Each chart draws one panel. Pass `ax=` to reuse a subplot, or omit it for a new
figure. The return value is the Matplotlib `Axes`. Use it for annotations,
comparison series and reference lines. The charts preserve existing artists and
custom titles. You control the layout, display, and export.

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

## Chart index

Follow a notebook link to see how to build each input and combine the panels.
In Jupyter, use `curve.plot.discount_factors?` or `plots.metric_grid?` for
conventions, arguments and an independent example.

| Notebook | Charts demonstrated |
|---|---|
| [Put one day's market in one place](../../examples/notebooks/01_foundations/market_data_and_curves.ipynb) | `DiscountCurve.plot()`, `ForwardCurve.plot()`, `HazardCurve.plot.survival`, `PriceCurve.plot()` |
| [Turn a quoted rate into a present value](../../examples/notebooks/01_foundations/market_data/discount_curves.ipynb) | `DiscountCurve.plot()` |
| [Project a floating rate](../../examples/notebooks/01_foundations/market_data/forward_curves.ipynb) | `ForwardCurve.plot()` |
| [Read default risk from credit spreads](../../examples/notebooks/01_foundations/market_data/hazard_curves.ipynb) | `HazardCurve.plot()`, `HazardCurve.plot.survival` |
| [Fit an inflation curve to swap quotes](../../examples/notebooks/01_foundations/market_data/inflation_curves.ipynb) | `InflationCurve.plot()` |
| [Read commodity and volatility-index forward curves](../../examples/notebooks/01_foundations/market_data/price_and_vix_curves.ipynb) | `PriceCurve.plot()` |
| [Read an option volatility surface](../../examples/notebooks/01_foundations/market_data/vol_surfaces.ipynb) | `FxDeltaVolSurface.plot()`, `VolSurface.plot()`, `VolSurface.plot.smile` |
| [Fit a SABR smile to option quotes](../../examples/notebooks/01_foundations/market_data/sabr_volatility.ipynb) | `SabrSmile.plot()` |
| [Forecast a yield curve and build curve scenarios](../../examples/notebooks/01_foundations/market_data/dynamic_term_structure.ipynb) | `YieldForecast.plot()`, `YieldPca.plot()` |
| [Fit a curve to market quotes and see what moves it](../../examples/notebooks/01_foundations/market_bootstrap_tour.ipynb) | `CalibrationReport.plot()`, `CalibrationReport.plot.jacobian`, `DiscountCurve.plot()`, `DiscountCurve.plot.discount_factors` |
| [Change a library default without changing code](../../examples/notebooks/01_foundations/registry_defaults_and_overrides.ipynb) | `ValuationResult.plot.metric_buckets` |
| [Price a trade and read its result](../../examples/notebooks/02_pricing/pricing_fundamentals.ipynb) | `ValuationResult.plot.metric_buckets`, `price_profile` |
| [Price a swap, a CDS, two options and a commodity forward with one call](../../examples/notebooks/02_pricing/pricing_across_asset_classes.ipynb) | `cds_legs`, `metric_comparison` |
| [Read a measure across dates and market moves](../../examples/notebooks/02_pricing/instrument_metrics.ipynb) | `ValuationResult.plot.metric_buckets`, `futures_curve`, `metric_comparison`, `metric_grid`, `metric_history` |
| [Shock spot and rates step by step and read the risk at each step](../../examples/notebooks/02_pricing/risk_ladders.ipynb) | `delta_ladder`, `gamma_ladder`, `pnl_ladder` |
| [Explain a day's P&L factor by factor](../../examples/notebooks/02_pricing/pnl_attribution.ipynb) | `PnlAttribution.plot()`, `PnlAttribution.plot.detail` |
| [Size a bond hedge and see what it does to carry and tail risk](../../examples/notebooks/02_pricing/composite_risk.ipynb) | `ValuationResult.plot.carry_bridge`, `ValuationResult.plot.theta_bridge`, `VarResult.plot()` |
| [Find how far the market can move before carry is gone](../../examples/notebooks/02_pricing/breakeven.ipynb) | `BondBreakevenLadder.plot()` |
| [Read a bond quote: what you pay and what you earn](../../examples/notebooks/02_pricing/fixed_income/bonds_and_yield.ipynb) | `BondBreakevenLadder.plot()`, `price_spread`, `price_yield`, `spread_duration` |
| [Estimate a bond's loss when rates move](../../examples/notebooks/02_pricing/fixed_income/bond_risk.ipynb) | `ValuationResult.plot.key_rate_dv01`, `pnl_ladder`, `price_spread` |
| [Price a bond that can default, be called or pay in kind](../../examples/notebooks/02_pricing/fixed_income/credit_and_pik_bonds.ipynb) | `ValuationResult.plot.bucketed_cs01`, `ValuationResult.plot.cs01`, `pik_toggle`, `price_profile` |
| [Build the cashflows of a bond with PIK, a step-up, amortization and calls](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb) | `AccrualIndex.plot()`, `CashFlowSchedule.plot.buckets`, `CashFlowSchedule.plot.coupon_rates`, `CashFlowSchedule.plot.outstanding_balance`, `InstrumentCashflowEnvelope.plot.buckets`, `InstrumentCashflowEnvelope.plot.outstanding_balance`, `projected_fixings` |
| [Price a callable bond and find where the issuer calls](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb) | `BondWorkoutLadder.plot()`, `TreeDataset.plot()`, `TreeDataset.plot.exercise_values`, `price_profile` |
| [Price an inflation-linked bond and read the inflation priced in](../../examples/notebooks/02_pricing/fixed_income/inflation_linked.ipynb) | `InflationCurve.plot()`, `InstrumentCashflowEnvelope.plot.inflation_index_ratio`, `InstrumentCashflowEnvelope.plot.leg_pv`, `InstrumentCashflowEnvelope.plot.pv_bridge`, `price_profile` |
| [Finance a bond position with a term repo](../../examples/notebooks/02_pricing/fixed_income/repo_and_financing.ipynb) | `price_profile` |
| [Price an interest rate swap and hedge a bond sleeve with it](../../examples/notebooks/02_pricing/rates/swaps.ipynb) | `ForwardCurve.plot()`, `InstrumentCashflowEnvelope.plot.buckets`, `InstrumentCashflowEnvelope.plot.leg_pv`, `ValuationResult.plot.key_rate_dv01` |
| [Price caps, floors and swaptions](../../examples/notebooks/02_pricing/rates/caps_and_swaptions.ipynb) | `ValuationResult.plot.theta_bridge`, `VolCube.plot()`, `VolCubeExpirySlice.plot()`, `metric_comparison`, `price_profile` |
| [Price structured rate notes and a Bermudan swaption](../../examples/notebooks/02_pricing/rates/exotic_rates.ipynb) | `price_profile` |
| [Price a Treasury future and hedge a bond with it](../../examples/notebooks/02_pricing/rates/bond_futures.ipynb) | `ValuationResult.plot.carry_bridge`, `price_profile` |
| [Price FX forwards, swaps and options on one market](../../examples/notebooks/02_pricing/fx_commodity/fx_instruments.ipynb) | `FxDeltaVolSurface.plot()`, `InstrumentCashflowEnvelope.plot.pv_bridge`, `fx_forward_curve` |
| [Read commodity forward curves and value linear contracts](../../examples/notebooks/02_pricing/fx_commodity/commodity_curves.ipynb) | `InstrumentCashflowEnvelope.plot()`, `PriceCurve.plot()` |
| [Price commodity options: vanilla, average and spread](../../examples/notebooks/02_pricing/fx_commodity/commodity_options.ipynb) | `price_profile` |
| [Price a credit default swap and hedge a bond with it](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb) | `ValuationResult.plot.bucketed_cs01`, `cds_legs`, `cds_spread_curve`, `cs01`, `metric_comparison` |
| [Split a distressed company's value and judge an exchange offer](../../examples/notebooks/02_pricing/credit/credit_events_and_restructuring.ipynb) | `RecoveryWaterfallResult.plot()` |
| [Price a credit index, its options and tranches, and hedge a CLO note with them](../../examples/notebooks/02_pricing/credit/credit_index_and_options.ipynb) | `ValuationResult.plot.theta_bridge`, `cds_option_smile`, `price_profile`, `tranche_losses` |
| [Price a leveraged term loan, its quotes, covenant events and delayed draws](../../examples/notebooks/02_pricing/credit/term_loans.ipynb) | `InstrumentCashflowEnvelope.plot.coupon_rates`, `InstrumentCashflowEnvelope.plot.outstanding_balance`, `price_spread` |
| [Price a revolving credit facility and its undrawn exposure](../../examples/notebooks/02_pricing/credit/revolvers.ipynb) | `InstrumentCashflowEnvelope.plot.buckets`, `InstrumentCashflowEnvelope.plot.outstanding_balance`, `PathDataset.plot.payoff_distribution`, `PathDataset.plot.revolver_utilization` |
| [Fit base correlation to index tranche quotes](../../examples/notebooks/02_pricing/credit/index_tranches_and_base_correlation.ipynb) | `BaseCorrelationCurve.plot()`, `PortfolioLossResult.plot()`, `metric_comparison` |
| [Price a CLO tranche through its waterfall](../../examples/notebooks/02_pricing/structured/clo.ipynb) | `PoolReport.plot()`, `ScenarioTable.plot()`, `SimulationDiagnostics.plot.coverage_cushion`, `SimulationDiagnostics.plot.credit_enhancement`, `SimulationDiagnostics.plot.payment_waterfall`, `SimulationDiagnostics.plot.pool_factor`, `TrancheCashflows.plot()`, `ValuationResult.plot.bucketed_cs01`, `cs01` |
| [Charge CLO fees, reinvest principal and read collateral quality](../../examples/notebooks/02_pricing/structured/clo_fees_and_reinvestment.ipynb) | `SimulationDiagnostics.plot.coverage_cushion`, `SimulationDiagnostics.plot.payment_waterfall`, `SimulationDiagnostics.plot.pool_factor` |
| [Price a seasoned CLO note and a conduit CMBS](../../examples/notebooks/02_pricing/structured/seasoned_clo_and_cmbs.ipynb) | `SimulationDiagnostics.plot.pool_factor`, `TrancheCashflows.plot()` |
| [Read the principal rules of auto ABS, RMBS and a warehouse facility](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb) | `FacilityProjection.plot()`, `SimulationDiagnostics.plot.credit_enhancement`, `SimulationDiagnostics.plot.excess_spread`, `SimulationDiagnostics.plot.pool_credit_flows`, `SimulationDiagnostics.plot.pool_factor`, `TrancheCashflows.plot()` |
| [Price the draw option of a revolver inside a securitization](../../examples/notebooks/02_pricing/structured/loan_pool_tranching.ipynb) | `PathDataset.plot.payoff_distribution`, `SimulationDiagnostics.plot.pool_balances` |
| [Price an agency mortgage pool and a TBA forward](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) | `DefaultModelSpec.plot()`, `InstrumentCashflowEnvelope.plot.prepayment_speed`, `ValuationResult.plot.carry_bridge`, `metric_comparison`, `prepayment_sensitivity` |
| [Price an equity option, read its Greeks and hedge it](../../examples/notebooks/02_pricing/equity/equity_options.ipynb) | `Basket.plot.weights`, `DeltaHedgeLedger.plot()`, `EquityOption.plot.expiry_payoff`, `OptionMarketParams.plot.profile`, `TreeDataset.plot()`, `TreeDataset.plot.exercise_values`, `ValuationResult.plot.metric_buckets`, `ValuationResult.plot.vega_heatmap`, `VolSurface.plot.smile`, `price_profile` |
| [Price index futures and the options listed on them](../../examples/notebooks/02_pricing/equity/listed_options.ipynb) | `futures_curve` |
| [Price options under jumps and fat tails with Fourier methods](../../examples/notebooks/02_pricing/equity/fourier_pricing.ipynb) | `VolSurface.plot.smile` |
| [Price a convertible bond and size its equity hedge](../../examples/notebooks/02_pricing/equity/convertible_bonds.ipynb) | `ConvertibleSpotLadder.plot()` |
| [Read what an equity-linked note pays and what it is worth](../../examples/notebooks/02_pricing/equity/equity_linked_notes.ipynb) | `price_profile` |
| [Trade volatility: price a variance swap and read the VIX curve](../../examples/notebooks/02_pricing/equity/variance_and_vix.ipynb) | `PriceCurve.plot()`, `VolSurface.plot.smile`, `price_profile` |
| [Price an equity total return swap and read its financing spread](../../examples/notebooks/02_pricing/equity/total_return_swaps.ipynb) | `InstrumentCashflowEnvelope.plot.pv_bridge`, `price_profile` |
| [Value a fund stake and a levered property](../../examples/notebooks/02_pricing/private/private_markets.ipynb) | `InstrumentCashflowEnvelope.plot()`, `PrivateMarketsFund.plot.cashflows`, `RealEstateAsset.plot.cashflows`, `ValuationResult.plot.carry_bridge`, `ValuationResult.plot.theta_bridge`, `fund_multiples`, `metric_comparison`, `metric_history`, `property_coverage` |
| [Measure a fund's performance from its daily returns](../../examples/notebooks/03_analytics/performance_analytics.ipynb) | `CorrelationResult.plot()`, `DatedSeries.plot()`, `Performance.plot()`, `Performance.plot.drawdown`, `Performance.plot.return_distribution` |
| [Measure a fund's market exposure, its style factors and its tail risk](../../examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb) | `MultiFactorResult.plot()`, `RollingGreeks.plot()`, `correlogram`, `influence`, `residuals`, `rolling_coefficient`, `var_backtest` |
| [Explain active return: sector bets, stock picks and bond carry](../../examples/notebooks/03_analytics/portfolio_returns_and_attribution.ipynb) | `BrinsonPeriodResult.plot()`, `CarinoLinkedAttribution.plot()`, `FiAttributionResult.plot()`, `FiCarinoLinkedResult.plot()` |
| [Break a month's return into names, sectors and styles](../../examples/notebooks/03_analytics/return_contribution.ipynb) | `ReturnContributionResult.plot()` |
| [Find the rate risk a DV01-flat book still carries](../../examples/notebooks/03_analytics/factor_sensitivity.ipynb) | `FactorPnlProfile.plot()`, `RiskDecomposition.plot()`, `SensitivityMatrix.plot()` |
| [Turn a panel of credit spreads into comparable signals](../../examples/notebooks/03_analytics/feature_transforms.ipynb) | `PanelTransformResult.plot()`, `PanelTransformResult.plot.heatmap` |
| [Fit a spread curve for each rating from a table of bonds](../../examples/notebooks/03_analytics/curve_fitting.ipynb) | `Diagnostics.plot()`, `PublishedCurve.plot()` |
| [Build a quarterly P&L you can audit line by line](../../examples/notebooks/04_statement_modeling/statement_modeling.ipynb) | `StatementResult.plot()` |
| [Model a borrower's three statements and prove they tie](../../examples/notebooks/04_statement_modeling/models/borrower_model.ipynb) | `CheckReport.plot()`, `StatementResult.plot()` |
| [Turn a borrower's annual report into standard line items](../../examples/notebooks/04_statement_modeling/source_to_standard.ipynb) | `CreditAssessment.plot()` |
| [Stress, test and check a forecast](../../examples/notebooks/04_statement_modeling/statement_analytics.ipynb) | `CheckReport.plot()`, `MonteCarloResults.plot()`, `VarianceReport.plot()`, `tornado` |
| [Link the income statement, balance sheet and cash flow](../../examples/notebooks/04_statement_modeling/models/three_statement_model.ipynb) | `StatementResult.plot()` |
| [Walk from reported to adjusted EBITDA](../../examples/notebooks/04_statement_modeling/models/normalization_and_adjustments.ipynb) | `NormalizationResult.plot()` |
| [Build a property's cash flow from its leases](../../examples/notebooks/04_statement_modeling/models/real_estate_and_roll_forward_templates.ipynb) | `StatementResult.plot()` |
| [Value a borrower from its free cash flow](../../examples/notebooks/04_statement_modeling/models/dcf_valuation.ipynb) | `CorporateValuationResult.plot()`, `CorporateValuationResult.plot.cashflows`, `DcfDistributionResult.plot()`, `DcfSensitivityGridResult.plot()`, `DcfShockReport.plot()` |
| [Judge whether a bond is rich or cheap against its peers](../../examples/notebooks/04_statement_modeling/models/comparable_company_analysis.ipynb) | `RelativeValueDimension.plot()`, `RelativeValueReport.plot()` |
| [Size a buyout's equity and read the sponsor's return](../../examples/notebooks/04_statement_modeling/models/lbo_analysis.ipynb) | `LboResult.plot()` |
| [Read a borrower's credit ratios and test its covenants](../../examples/notebooks/04_statement_modeling/models/credit_analysis.ipynb) | `CreditAssessment.plot()` |
| [Test a borrower's covenants on reported and forecast quarters](../../examples/notebooks/04_statement_modeling/models/covenant_monitoring.ipynb) | `CovenantForecast.plot.headroom`, `StatementCovenantAssessment.plot()` |
| [Pay a borrower's debt in order, and split its value in a default](../../examples/notebooks/04_statement_modeling/models/debt_waterfall.ipynb) | `CapitalStructureCashflows.plot()`, `RecoveryWaterfallReport.plot()` |
| [Measure a loan-loss allowance under IFRS 9 and CECL](../../examples/notebooks/04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) | `WeightedEclResult.plot()`, `WeightedEclResult.plot.profile` |
| [Build a book and roll it up to USD](../../examples/notebooks/05_portfolio/portfolio_construction_and_valuation.ipynb) | `PortfolioValuation.plot()` |
| [Add up a book's risk and its cashflows](../../examples/notebooks/05_portfolio/portfolio_risk_and_cashflows.ipynb) | `PortfolioCashflows.plot()`, `PortfolioMetrics.plot()` |
| [Split a book's VaR by position and check its risk budget](../../examples/notebooks/05_portfolio/portfolio_risk_decomposition.ipynb) | `PositionRiskDecomposition.plot()`, `RiskBudgetResult.plot()`, `WeightAllocationResult.plot()` |
| [Reweight a bond book for yield under rating limits](../../examples/notebooks/05_portfolio/portfolio_optimization.ipynb) | `PortfolioOptimizationResult.plot()` |
| [Measure how fast a stock position can be sold, and at what cost](../../examples/notebooks/05_portfolio/liquidity_risk.ipynb) | `execution_cost` |
| [Split credit spread moves into market, rating, region and issuer parts](../../examples/notebooks/05_portfolio/credit_factor_hierarchy.ipynb) | `PnlAttribution.plot()`, `PnlAttribution.plot.detail` |
| [Replay a book through a week of market history](../../examples/notebooks/05_portfolio/historical_replay.ipynb) | `ReplayResult.plot()` |
| [Run a calibration, a price, a book and a stress from JSON documents](../../examples/notebooks/05_portfolio/json_workflows.ipynb) | `PortfolioAttribution.plot()` |
| [Value, risk and one-day P&L for a multi-asset book](../../examples/notebooks/05_portfolio/portfolio_at_scale.ipynb) | `PortfolioAttribution.plot()`, `PortfolioMetrics.plot()` |
| [Write a stress scenario and reprice a book under it](../../examples/notebooks/06_scenarios/scenarios_and_stress_testing.ipynb) | `DiscountCurve.plot()`, `ScenarioPnl.plot()`, `scenario_comparison` |
| [Shape a rate shock: parallel shifts, steepeners and inversions](../../examples/notebooks/06_scenarios/rate_scenarios.ipynb) | `DiscountCurve.plot()`, `ForwardCurve.plot()` |
| [Stress credit spreads and read the effect on default risk and protection](../../examples/notebooks/06_scenarios/credit_scenarios.ipynb) | `HazardCurve.plot.survival` |
| [Combine rates, credit and FX shocks into one stress](../../examples/notebooks/06_scenarios/composite_stress_tests.ipynb) | `scenario_comparison` |
| [Explain a stress P&L by risk factor](../../examples/notebooks/06_scenarios/scenario_impact_analysis.ipynb) | `PortfolioAttribution.plot()` |
| [Replay historical crises on a book](../../examples/notebooks/06_scenarios/historical_stress.ipynb) | `PortfolioAttribution.plot()`, `ScenarioPnl.plot()`, `scenario_comparison` |
| [Project a bond's total return over a holding period](../../examples/notebooks/06_scenarios/horizon_total_return.ipynb) | `HorizonResult.plot()`, `horizon_sweep` |
| [Price an option by simulation and read its error bar](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb) | `LsmcResult.plot()`, `PathDataset.plot()`, `PathDataset.plot.payoff_distribution`, `PathDataset.plot.terminal_distribution`, `mc_convergence` |
| [Simulate the processes behind the pricers and read their paths](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb) | `PathDataset.plot()`, `PathDataset.plot.events`, `PathDataset.plot.payoffs`, `PathDataset.plot.state_distribution`, `PathSummary.plot()`, `PathSummary.plot.state_distribution`, `PathSummary.plot.state_phase`, `PathSummary.plot.terminal_distribution` |
| [Choose a time-stepping scheme and measure its error](../../examples/notebooks/07_advanced_quant/monte_carlo/discretization_schemes.ipynb) | `PathSummary.plot.state_distribution` |
| [Compute option Greeks three ways: formula, bump and simulation](../../examples/notebooks/07_advanced_quant/monte_carlo/option_greeks_by_method.ipynb) | `estimate_profile` |
| [Price Asian, barrier and lookback options and see what their observation dates do](../../examples/notebooks/07_advanced_quant/monte_carlo/path_dependent_options.ipynb) | `PathDataset.plot()`, `PathDataset.plot.events`, `metric_comparison`, `price_profile` |
| [Price an American put by least-squares Monte Carlo and test its exercise rule](../../examples/notebooks/07_advanced_quant/monte_carlo/american_options.ipynb) | `LsmcResult.plot()`, `OptionMarketParams.plot.profile`, `estimate_profile`, `mc_convergence`, `price_profile` |
| [Price a quanto option: a euro index paid in dollars](../../examples/notebooks/07_advanced_quant/monte_carlo/quanto_options.ipynb) | `price_profile` |
| [Look inside a pricing run: paths, exercise decisions and the tree](../../examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb) | `PathDataset.plot()`, `PathDataset.plot.events`, `PathDataset.plot.payoff_distribution`, `PathDataset.plot.state_phase`, `TreeDataset.plot()` |
| [Simulate default losses on a loan book and read its tail](../../examples/notebooks/07_advanced_quant/correlation/portfolio_default_simulation.ipynb) | `PortfolioLossResult.plot()` |
| [Stress a loan book when recoveries fall with defaults](../../examples/notebooks/07_advanced_quant/correlation/recovery_modeling.ipynb) | `PortfolioLossResult.plot()` |
| [Read tranche losses from a simulated loan pool](../../examples/notebooks/07_advanced_quant/correlation/clo_tranche_modeling.ipynb) | `PortfolioLossResult.plot()` |
| [Read default risk from a firm's balance sheet](../../examples/notebooks/07_advanced_quant/correlation/structural_credit_models.ipynb) | `HazardCurve.plot.survival`, `SimulatedPaths.plot()` |
| [Read a derivatives book's exposure, margin and capital](../../examples/notebooks/07_advanced_quant/margin_and_exposure.ipynb) | `EadResult.plot()`, `ExposureProfile.plot()`, `FrtbSbaResult.plot()`, `FrtbSbaResult.plot.scenarios`, `ImProfile.plot()`, `ImResult.plot()`, `PortfolioMarginResult.plot()`, `XvaResult.plot()`, `XvaResult.plot.buckets`, `XvaResult.plot.effective_exposure`, `vm_calls` |
| [Work out collateral calls and initial margin](../../examples/notebooks/07_advanced_quant/collateral_and_initial_margin.ipynb) | `ImResult.plot()`, `scenario_comparison` |
| [Price counterparty credit and funding into a trade](../../examples/notebooks/07_advanced_quant/xva.ipynb) | `ExposureProfile.plot()`, `ImProfile.plot()`, `XvaResult.plot()`, `XvaResult.plot.effective_exposure` |
| [Size the capital and margin a trading book needs](../../examples/notebooks/07_advanced_quant/regulatory_capital.ipynb) | `EadResult.plot()`, `FrtbSbaResult.plot()`, `FrtbSbaResult.plot.scenarios`, `ImResult.plot()` |
| [Measure FRTB deltas from the quotes you trade](../../examples/notebooks/07_advanced_quant/frtb_from_quotes.ipynb) | `FrtbSbaResult.plot()`, `FrtbSensitivities.plot()`, `ValuationResult.plot.key_rate_dv01` |
| [Separate a borrower's revenue miss from its sector's slowdown](../../examples/notebooks/08_econometrics/revenue_drivers.ipynb) | `pca_loadings`, `pca_scree` |
| [Estimate a borrower's default risk and its downside cash flow](../../examples/notebooks/08_econometrics/borrower_regression.ipynb) | `coefficients`, `influence` |
| [Check a borrower's cash-flow budget against an independent forecast](../../examples/notebooks/08_econometrics/quarterly_borrower.ipynb) | `quantile_fan` |
| [Choose a cash-flow forecast for a borrower, and know when you cannot](../../examples/notebooks/08_econometrics/forecast_selection.ipynb) | `forecast_errors`, `quantile_calibration` |
| [Decide whether an issuer's spread gap to its sector will close](../../examples/notebooks/08_econometrics/credit_relative_value.ipynb) | `spread_history`, `spread_zscore` |
| [Measure the equity risk inside a credit portfolio](../../examples/notebooks/08_econometrics/changing_exposures.ipynb) | `conditional_variance`, `regime_probability`, `var_backtest` |
| [Tell skill from luck after screening eight managers](../../examples/notebooks/08_econometrics/manager_selection.ipynb) | `metric_tests`, `pca_loadings`, `pca_scree` |
| [Test whether a ranking could have been traded](../../examples/notebooks/08_econometrics/selection_and_rotation.ipynb) | `information_coefficient`, `quantile_returns`, `signal_decay` |
| [Nowcast a monthly figure as the releases arrive](../../examples/notebooks/08_econometrics/vintage_forecast.ipynb) | `forecast_path`, `forecast_revision`, `impulse_response`, `kalman_state`, `variance_decomposition` |
| [Separate the effect of credit from the borrower's prospects](../../examples/notebooks/08_econometrics/instrumental_variables.ipynb) | `coefficients` |
| [Measure a policy's effect when it starts at different times or at a cutoff](../../examples/notebooks/08_econometrics/policy_effects.ipynb) | `event_study` |
| [Trace a demand shock through a supply chain to one borrower's decision](../../examples/notebooks/08_econometrics/sector_scenarios.ipynb) | `output_decomposition` |
| [Report a fund's performance against its benchmark](../../examples/notebooks/09_reporting/performance_and_benchmark.ipynb) | `DatedSeries.plot()`, `LookbackReturns.plot()`, `MultiFactorResult.plot()`, `Performance.plot()`, `Performance.plot.capture_ratios`, `Performance.plot.drawdown`, `Performance.plot.monthly_returns`, `Performance.plot.period_returns`, `Performance.plot.relative_performance`, `Performance.plot.return_distribution`, `Performance.plot.risk_return`, `RollingGreeks.plot()` |
| [Report where a book's value and rate risk sit](../../examples/notebooks/09_reporting/portfolio_and_risk.ipynb) | `FactorPnlProfile.plot()`, `PortfolioCashflows.plot()`, `PortfolioMetrics.plot()`, `PortfolioValuation.plot()`, `PositionRiskDecomposition.plot()`, `ReplayResult.plot()`, `RiskBudgetResult.plot()`, `RiskDecomposition.plot()`, `SensitivityMatrix.plot()`, `StressAttribution.plot()` |
| [Review three notes' rate risk and explain a month's P&L](../../examples/notebooks/09_reporting/instrument_and_attribution.ipynb) | `CashFlowSchedule.plot()`, `CashFlowSchedule.plot.outstanding_balance`, `InstrumentCashflowEnvelope.plot()`, `InstrumentCashflowEnvelope.plot.ladder`, `PnlAttribution.plot()`, `PnlAttribution.plot.detail`, `SculptedDebtResult.plot()`, `ValuationResult.plot.key_rate_dv01`, `VarResult.plot()`, `metric_comparison` |
| [Report a borrower's earnings, debt service and covenant room](../../examples/notebooks/09_reporting/statements_and_credit.ipynb) | `CapitalStructureSummary.plot()`, `CovenantForecast.plot()`, `CovenantForecast.plot.breach_probability`, `CreditAssessment.plot()`, `CreditContextReport.plot()`, `StatementCovenantAssessment.plot()`, `StatementResult.plot()`, `VarianceReport.plot()`, `credit_scores` |
| [Value a company by DCF, stress its plan and shock a bond](../../examples/notebooks/09_reporting/dcf_and_scenarios.ipynb) | `BridgeChart.plot()`, `CorporateValuationResult.plot()`, `CorporateValuationResult.plot.cashflows`, `DcfDistributionResult.plot()`, `DcfSensitivityGridResult.plot()`, `DcfShockReport.plot()`, `HorizonResult.plot()`, `MonteCarloBreachResult.plot()`, `MonteCarloResults.plot()`, `VarianceReport.plot()`, `scenario_comparison`, `tornado` |
| [Write a one-page risk brief for the PM](../../examples/notebooks/09_reporting/pm_decisions.ipynb) | `CovenantForecast.plot()`, `Performance.plot()`, `PortfolioValuation.plot()`, `PositionRiskDecomposition.plot()`, `scenario_comparison` |
| [Take a book from market inputs to a PM recommendation](../../examples/notebooks/10_capstone/portfolio_workflow.ipynb) | `PortfolioValuation.plot()`, `VarResult.plot()`, `scenario_comparison` |
| [Stress a credit sleeve: a CLO note, a revolver and a convertible](../../examples/notebooks/10_capstone/credit_extension.ipynb) | `ScenarioTable.plot()`, `scenario_comparison` |
| [Stress a volatility book: a variance swap, Treasury futures and an oil spread](../../examples/notebooks/10_capstone/volatility_extension.ipynb) | `VolSurface.plot.smile`, `metric_history`, `scenario_comparison` |
| [Review a borrower and size a loan: Juniper Packaging](../../examples/notebooks/10_capstone/credit_review.ipynb) | `forecast_errors`, `scenario_comparison` |

## Instrument diagnostics

The [instrument coverage table](INSTRUMENTS.md) lists the results available
for each of the 79 reference cases. Use the following entry points when
building an analysis in a notebook.

- **Metrics.** Check `result.metrics` and `result.metric_units()`. Use an exact
  key in `metric_history`, `metric_comparison`, `price_profile` or `metric_grid`.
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
  uncertainty use `plots.mc_convergence`. The result of `simulate_paths` has the
  state charts too.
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

- `DiscountCurve.plot()` shows continuously compounded zero rates and **interval** forwards
  between adjacent curve pillars. The [ECB yield curve overview](https://www.ecb.europa.eu/stats/financial_markets_and_interest_rates/euro_area_yield_curves/html/index.en.html)
  describes the related instantaneous forward convention.
- `CalibrationReport.plot()` uses signed step residuals in the displayed units and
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
so that ordinary engine use has no plotting dependency.

- **A chart of one object** is a method of that class's helper, such as
  `DiscountCurvePlots`. `__call__` is the main chart. A class without a helper
  also needs `plot_accessor!` beside its `#[pymethods]`, a `plot` property in
  its stub and an export in `accessors.py`.
- **A chart of several objects, a dictionary or a table** is a function
  exported from `plots/__init__.py`.

List a new helper class or function in both places of
[`parity_contract.toml`](../../parity_contract.toml). Include a runnable example,
a numerical test against the native result, and a call in the linked notebook.
The main chart's example belongs on the helper class, any other chart's on its
method.
The suite checks the public surface and the examples. A full run of the notebook
runner fails if no notebook draws a public chart.
