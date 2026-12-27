# Charts on the objects they draw: implementation plan

**Status:** Complete. Slices 1 to 9 landed together in #254 (`94c7f584fa`).
Checked again on 27 December 2026:

- `reporting.plots` exports 56 functions, all listed in
  [Appendix B](#appendix-b-functions-that-stay).
- 102 classes have a `.plot`, and `reporting.accessors` exports their helper
  classes.
- The `plot = "pure-python"` parity exclusion (D2) and
  [ADR 0050](../../decisions/standards/0050-charts-on-the-objects-they-draw.md)
  are both in place, and the ADR is accepted.
- The doc lint and the API site treat `__call__` as public.
- The notebook runner fails when a public chart has no example. The five
  missing examples were added.
- The [chart index](../../../finstack-quant-py/finstack_quant/reporting/README.md#chart-index)
  lists charts by object.
- `changelog/unreleased.md` maps the 137 removed functions to their new names.

The open question in D4, whether the `econ` dictionaries should become classes
that can carry a `.plot`, is reopened as D1 of
[the pythonic refactors draft](../todo/2026-12-27-pythonic-refactors.md). That
draft is the next step for the functions left in `plots`. Everything below is
the original plan, kept as a record of the decisions and the old and new names.

**27 December 2026 · Original plan · Baseline `master` at `3802a4f1`**

Move every chart that draws one engine object from a `plots.*` function onto
that object, and rewrite the notebooks to match:

```python
# before
plots.yield_curve(curve, ax=left)
plots.discount_factors(curve, ax=right)

# after
curve.plot(ax=left)
curve.plot.discount_factors(ax=right)
```

**The rule for users: one object, use `obj.plot`. Several objects, a plain dict
or a generic table, use `plots.*`.** Each input has one route; the old
functions are deleted, not kept as aliases.

| | Today | After |
| --- | ---: | ---: |
| Functions in `reporting.plots` | 193 | 56 |
| Classes with a `.plot` | 0 | 102 |
| Notebook chart calls on `obj.plot` | 0 | 349 of 481 |
| Notebooks rewritten | | 104 of 144 |

The owner agreed to D1 to D5 before slice 1. Slice 1 ended with a review stop,
and the remaining slices followed it.

## Decisions needed

| # | Question | Pick |
| --- | --- | --- |
| D1 | Are the new names in [Appendix A](#appendix-a-old-and-new-names) approved? [ADR 0003](../../decisions/standards/0003-canonical-public-names.md) protects public names, so each rename needs agreement. | Approve the table |
| D2 | May `plot` join `python_rule_excluded_members` in the parity contract, as `pure-python`? [ADR 0005](../../decisions/standards/0005-python-wasm-parity.md) asks for agreement before an exclusion rule widens. | Yes: one entry, instead of one per class |
| D3 | Seven classes would have no main chart, so `obj.plot()` raises `TypeError` on them: `ValuationResult`, `SimulationDiagnostics`, `EquityOption`, `PrivateMarketsFund`, `RealEstateAsset`, `Basket`, `OptionMarketParams`. | Yes: no single chart answers "show me this object" |
| D4 | The 24 econometrics charts stay functions, because `econ` returns plain dicts, which cannot have a `.plot`. | Yes: turning those results into classes is a separate API change |
| D5 | `option_profile` also accepts a dict of market parameters. Drop that form? | Yes: build `OptionMarketParams`. No notebook passes a dict |

## Design

### What the user sees

- `obj.plot` returns a small helper that lists only the charts this object can
  draw, so tab completion becomes the chart menu.
- `obj.plot(...)` draws the main chart. 83 classes have one chart, and for 78
  of them this is it.
- `obj.plot.<name>(...)` draws the others.
- Every chart still takes `ax=` and returns the Matplotlib `Axes`, so overlays
  read `a.plot(ax=ax); b.plot(ax=ax)`.

### Naming rules used in Appendix A

1. The main chart is the call itself and has no second name.
2. Drop words the object already says: `path_payoffs` on a `PathDataset`
   becomes `payoffs`.
3. Otherwise keep today's name.
4. A helper method takes only the options that apply to its class. `case` leaves
   the `RecoveryWaterfallResult` form, for example.

### How it is built

| Part | Where | What |
| --- | --- | --- |
| Getter | `finstack-quant-py/src/bindings/macros.rs` | `plot_accessor!(PyDiscountCurve, "DiscountCurve", module = "...")`, one line per class. It imports `finstack_quant.reporting.accessors` on first use and returns `DiscountCurvePlots(self)` |
| Stub | the class's `.pyi` fragment | A documented `plot` property typed as its helper. `pydoc!` turns it into the runtime docstring |
| Helper classes | `reporting/plots/_*.py`, in the file that holds the chart today | One class per engine class. The function bodies become its methods, so no drawing code changes file |
| Public path | `reporting/accessors.py` | Exports the 102 helper classes, so `plots.` completion lists only functions |

Drawing code used by several classes (15 charts) lives once, in a shared base
class or private function. The Rust calculation crates do not change, and no
calculation moves.

### Evidence

A throwaway prototype added `.plot` to `DiscountCurve`, `Performance` and
`ValuationResult` on this baseline, in a dev build.

| Question | Result |
| --- | --- |
| Does the getter work from a macro? | Yes. The drawn lines equal those of `plots.yield_curve` |
| Does Matplotlib load early? | No. `.plot` loads the reporting package only (about 0.1 s once, then under 1 µs) |
| Do type checkers see it? | Yes. `ty` resolves `DiscountCurvePlots` and rejects an unknown chart name |
| What breaks in the suite? | Of 1,428 parity, runtime-doc and module tests, 3 failed, all for the missing D2 entry. With it, the parity ledger and contract tests pass |
| Which class does each notebook call pass? | Recorded by running all 144 notebooks. All 481 call sites ran, and none receives more than one class |
| Can charts be compared before and after? | Yes. Two runs of the same two notebooks gave byte-identical PNGs |

It also found two gaps, both fixed in slice 1. The docs-site generator and the
Python doc lint skip every name that starts with an underscore except
`__init__`. The main chart is a `__call__` method, so it would be missing from
the API reference and nothing would check its documentation.

## Slices

Each slice moves whole classes together with their tests, notebooks and guide
rows, and deletes the old functions in the same commit. The tree works after
every slice. No chart is split across slices.

| Slice | Classes | Charts | Notebook calls | Notebooks |
| --- | ---: | ---: | ---: | ---: |
| 1 · Groundwork and pilot | 3 | 17 | 45 | 25 |
| 2 · Market data, calibration, curve fitting | 12 | 15 | 36 | 21 |
| 3 · Cashflows and instruments | 18 | 35 | 71 | 24 |
| 4 · Models and factor risk | 16 | 27 | 60 | 21 |
| 5 · Analytics, attribution, portfolio, scenarios | 22 | 24 | 59 | 25 |
| 6 · Margin and XVA | 8 | 11 | 26 | 5 |
| 7 · Statements, covenants, corporate valuation | 23 | 27 | 52 | 18 |
| 8 · Notebook reading pass | | | | 104 |
| 9 · Guides and final gate | | | | |

Slices 2 to 7 are independent once slice 1 lands. A notebook that uses several
domains is touched by several slices, so its column does not add up to 104.
Charts are counted once per class that has them: 156 in all.

### Slice 1 · Groundwork and pilot

The three pilot classes cover a class with a main chart, one with many charts
and one with no main chart.

1. **Record the baseline.** Run every notebook twice on a copy with
   `--save-outputs`, and keep the executed copies outside the repository. Later
   slices compare against them. The prototype proved identical images for two
   notebooks only, so list any chart that differs between the two runs and
   compare those by eye.
2. Add `plot_accessor!`, the shared helper base class, `reporting/accessors.py`
   and the three helper classes. Delete their 17 functions, except the
   list form of `cs01`.
3. Update `parity_contract.toml`: the D2 entry, the `accessors` module and its
   symbols, and the removed `plots` names in both lists.
4. Count `__call__` as public in `scripts/checks/check_python_api_input_docs.py`
   and `docs-site/gen/build_api_docs.py`, and show it as `plot(...)` on the
   site. No other public class defines `__call__` today. Change
   `docs-site/tests/test_api_docs.py`, which looks for `yield_curve` in `plots`.
5. **Replace the notebook coverage check.** `test_every_plot_has_a_notebook_call`
   reads `plots.<name>` from the source and cannot tell whose `.plot()` a call
   is. `run_all_notebooks.py` already runs a guard in each kernel. Extend it to
   record which helper methods and functions ran, and fail a full run if a
   public chart never did. Until slice 8 it reports the five known gaps.
6. Add one test over all helper classes: each belongs to exactly one engine
   class, that class's `.plot` returns it, and the stub names it. Extend the
   existing lazy-import test to `.plot`.
7. Draft ADR 0050 with the rule, the naming rules and D2 to D4.
8. Rewrite the pilot's 45 calls in 25 notebooks.

**Stop here for the owner's review** of the pilot notebooks, the published API
page of the three classes and the names.

### Slices 2 to 7 · Move the remaining classes

For each slice in the table:

1. Add the getter and the stub property to its classes.
2. Turn the functions into helper methods. Keep each docstring's content,
   reworded for a method, and give the class a runnable example.
3. Convert the tests. They build real engine objects, so expectations stay as
   they are; only the call changes. 383 test calls move over the whole plan,
   plus those of the 17 `cs01`, `tornado` and `scenario_comparison` calls that
   pass one object.
4. Rewrite the notebooks as described below.
5. Delete the functions and update `parity_contract.toml` and the README rows.

`cs01`, `tornado` and `scenario_comparison` keep their list or dict form in
`plots.*`; the single-object form becomes a method.

## Rewriting the notebooks

144 notebooks: 104 change, 24 keep only `plots.*` calls and 16 have no chart.
They are committed without outputs, so only source cells change.

| Level | Notebooks changed | Calls moved | Calls that stay | `plots` import removed |
| --- | ---: | ---: | ---: | ---: |
| Foundations (`01_foundations`) | 11 | 30 | 0 | 11 |
| Pricing (`02_pricing`) | 34 | 109 | 63 | 13 |
| Analytics (`03_analytics`) | 7 | 23 | 5 | 6 |
| Statement modeling (`04_statement_modeling`) | 14 | 31 | 1 | 13 |
| Portfolio (`05_portfolio`) | 8 | 18 | 1 | 8 |
| Scenarios (`06_scenarios`) | 6 | 11 | 4 | 3 |
| Advanced quant (`07_advanced_quant`) | 15 | 60 | 13 | 10 |
| Econometrics (`08_econometrics`) | 0 | 0 | 27 | 0 |
| Reporting (`09_reporting`) | 6 | 63 | 6 | 2 |
| Capstones (`10_capstone`) | 3 | 4 | 12 | 0 |
| **Total** | **104** | **349** | **132** | **66** |

### Pass 1: calls, in slices 1 to 7

A one-off script rewrites each call from its position in the syntax tree, using
the class recorded for that call. It lives outside the repository.

- `plots.f(x, ...)` becomes `x.plot(...)` or `x.plot.<name>(...)`, and later
  arguments keep their order and spelling.
- The class matters for the name in two cases (`breach_probability` and
  `covenant_headroom`) and for the route in three (`cs01`, `tornado` and
  `scenario_comparison`).
- The `plots` import goes from every cell that no longer uses it. 66 notebooks
  lose it completely.
- `mise run python-fmt` formats the result.

**Check:** run the changed notebooks on a copy and compare their PNG outputs
with the slice 1 baseline, cell by cell. They must be byte-identical, apart from
charts listed there as varying between runs. Any other difference is a defect in
the slice, not a new baseline.

### Pass 2: reading, in slice 8

The script leaves correct code, but not always code a reader learns from. Go
through all 104 notebooks in reading order:

1. **Teach the rule once, where charts first appear.**
   `01_foundations/market_data_and_curves.ipynb` draws four curves and is the
   first notebook with a chart: say there that a curve or result draws itself
   with `.plot`. `02_pricing/pricing_fundamentals.ipynb` is the first to
   compare several results: say there when to use `plots.*`. Later notebooks
   do not repeat it.
2. **Name long receivers.** In 15 calls the object is itself a long call. Give
   it a name first. This also stops
   `02_pricing/structured/clo_fees_and_reinvestment.ipynb` from running the same
   simulation twice:

   ```python
   # the cell that draws the waterfall
   amortizing = with_fees.run_simulation(market, AS_OF).diagnostics

   ax = amortizing.plot.payment_waterfall(period=0)
   plt.show()

   # the later cell that compares the two deals reuses it
   extended = reinvesting.run_simulation(market, AS_OF).diagnostics

   ax = amortizing.plot.pool_factor(label="Amortizing")
   extended.plot.pool_factor(label="Reinvesting to 2027", ax=ax)
   plt.show()
   ```

3. **Correct the prose.** 18 notebooks have a chart name in backticks. Edit
   these by hand: `cs01` and `bucketed_cs01` are also metric keys, and those
   mentions must stay.
4. **Add the five missing examples.** Five forms have no notebook call today:
   `ValuationResult.plot.cs01()`, `CashFlowSchedule.plot.buckets()`,
   `FiCarinoLinkedResult.plot()`, `PathDataset.plot.state_phase()` and
   `PathSummary.plot.terminal_distribution()`. Put each in a notebook that
   already builds the object. `02_pricing/structured/clo.ipynb` passes `cs01` a
   list holding one result, so the first is a simplification there.
5. **Keep the house rules** in the
   [notebooks README](../../../finstack-quant-py/examples/notebooks/README.md):
   paragraph length, setup cells, no asserts.

**Check:** every notebook passes, the coverage check from slice 1 reports no
gap, and the only image differences from the baseline are the added charts.

## Slice 9 · Guides and final gate

- Rebuild the chart index in the
  [reporting README](../../../finstack-quant-py/finstack_quant/reporting/README.md)
  by object, with the 56 functions in a second table. Rewrite its "Adding a
  chart" section.
- Update `INSTRUMENTS.md`, `finstack-quant-py/README.md` and the two example
  scripts, whose four calls all move.
- Add the breaking change to `changelog/unreleased.md` with a link to the name
  table.
- Run `mise run all --full` and the docs-site build. Check a published notebook
  page and a helper class page.

## Validation for every slice

1. `mise run python-build`: the stubs feed the compiled docstrings, so a stub
   change needs a rebuild.
2. `mise run python-test-file -- <changed test files>`, then
   `mise run rust-lint-crate -- finstack-quant-py`.
3. The PNG comparison for the changed notebooks.
4. `mise run slice-gate`, then commit. Doctests stay in the final gate.

## Risks

| Risk | Handling |
| --- | --- |
| Other work edits the same notebooks | Take the other version and run the script again. Do not merge notebook JSON by hand |
| A chart changes while its code moves | The byte comparison, plus the existing numerical tests |
| Two places to look for a chart | The one-line rule in the ADR, the first notebooks and the module docstring. `plots.<old name>` raises `AttributeError` |
| The compiled bindings now name a Python package | One macro, imported on use. A test keeps `finstack_quant` importable without Matplotlib |

## Out of scope

- Classes for the econometrics results (D4).
- New charts, restyling, or renaming the 56 functions that stay.
- WASM: it has no charts.

## Appendix A: old and new names

Required arguments are shown; optional ones are unchanged.

### Slice 1 · Groundwork and pilot

| Class | Today | New |
| --- | --- | --- |
| `DiscountCurve` | `yield_curve` | `.plot()` |
| | `discount_factors` | `.plot.discount_factors()` |
| `Performance` | `cumulative_returns` | `.plot()` |
| | `drawdown` | `.plot.drawdown()` |
| | `monthly_returns` | `.plot.monthly_returns()` |
| | `period_returns` | `.plot.period_returns()` |
| | `return_distribution` | `.plot.return_distribution()` |
| | `risk_return` | `.plot.risk_return()` |
| | `relative_performance` | `.plot.relative_performance()` |
| | `capture_ratios` | `.plot.capture_ratios()` |
| `ValuationResult` | `key_rate_dv01` | `.plot.key_rate_dv01()` |
| | `cs01` | `.plot.cs01()` |
| | `bucketed_cs01` | `.plot.bucketed_cs01()` |
| | `vega_heatmap` | `.plot.vega_heatmap()` |
| | `metric_buckets` | `.plot.metric_buckets(metric)` |
| | `theta_bridge` | `.plot.theta_bridge()` |
| | `carry_bridge` | `.plot.carry_bridge()` |

### Slice 2 · Market data, calibration, curve fitting

| Class | Today | New |
| --- | --- | --- |
| `ForwardCurve` | `forward_curve` | `.plot()` |
| `HazardCurve` | `hazard_rates` | `.plot()` |
| | `survival_curve` | `.plot.survival()` |
| `InflationCurve` | `inflation_curve` | `.plot()` |
| `PriceCurve` | `price_curve` | `.plot()` |
| `BaseCorrelationCurve` | `base_correlation` | `.plot()` |
| `VolSurface` | `volatility_surface` | `.plot()` |
| | `volatility_smile` | `.plot.smile()` |
| `FxDeltaVolSurface` | `fx_delta_smile` | `.plot()` |
| `VolCube` | `sabr_grid` | `.plot(field)` |
| `VolCubeExpirySlice` | `swaption_smile` | `.plot()` |
| `CalibrationReport` | `calibration_residuals` | `.plot()` |
| | `calibration_jacobian` | `.plot.jacobian()` |
| `PublishedCurve` | `fitted_curves` | `.plot()` |
| `Diagnostics` | `cohort_support` | `.plot()` |

### Slice 3 · Cashflows and instruments

| Class | Today | New |
| --- | --- | --- |
| `InstrumentCashflowEnvelope` | `cashflow_profile` | `.plot()` |
| | `cashflow_ladder` | `.plot.ladder()` |
| | `cashflow_buckets` | `.plot.buckets(periods)` |
| | `outstanding_balance` | `.plot.outstanding_balance()` |
| | `coupon_rates` | `.plot.coupon_rates()` |
| | `leg_pv` | `.plot.leg_pv()` |
| | `cashflow_pv_bridge` | `.plot.pv_bridge()` |
| | `inflation_index_ratio` | `.plot.inflation_index_ratio()` |
| | `prepayment_speed` | `.plot.prepayment_speed()` |
| `CashFlowSchedule` | `cashflow_profile` | `.plot()` |
| | `cashflow_buckets` | `.plot.buckets(periods)` |
| | `outstanding_balance` | `.plot.outstanding_balance()` |
| | `coupon_rates` | `.plot.coupon_rates()` |
| `AccrualIndex` | `accrued_interest` | `.plot(dates)` |
| `SculptedDebtResult` | `debt_service` | `.plot()` |
| `DefaultModelSpec` | `default_curve` | `.plot(months)` |
| `VarResult` | `pnl_distribution` | `.plot()` |
| `BondWorkoutLadder` | `workout_ladder` | `.plot()` |
| `BondBreakevenLadder` | `breakeven_ladder` | `.plot()` |
| `ConvertibleSpotLadder` | `convertible_ladder` | `.plot()` |
| `EquityOption` | `expiry_payoff` | `.plot.expiry_payoff()` |
| `PrivateMarketsFund` | `fund_cashflows` | `.plot.cashflows()` |
| `RealEstateAsset` | `property_cashflows` | `.plot.cashflows()` |
| `Basket` | `basket_weights` | `.plot.weights()` |
| `SimulationDiagnostics` | `pool_balances` | `.plot.pool_balances()` |
| | `pool_factor` | `.plot.pool_factor()` |
| | `pool_credit_flows` | `.plot.pool_credit_flows()` |
| | `excess_spread` | `.plot.excess_spread()` |
| | `coverage_cushion` | `.plot.coverage_cushion()` |
| | `credit_enhancement` | `.plot.credit_enhancement()` |
| | `payment_waterfall` | `.plot.payment_waterfall()` |
| `PoolReport` | `pool_concentration` | `.plot()` |
| `TrancheCashflows` | `tranche_cashflows` | `.plot()` |
| `ScenarioTable` | `tranche_scenarios` | `.plot()` |
| `FacilityProjection` | `facility_cashflows` | `.plot()` |

### Slice 4 · Models and factor risk

| Class | Today | New |
| --- | --- | --- |
| `PathDataset` | `simulated_paths` | `.plot()` |
| | `terminal_distribution` | `.plot.terminal_distribution()` |
| | `state_distribution` | `.plot.state_distribution()` |
| | `state_phase` | `.plot.state_phase(x, y)` |
| | `path_payoffs` | `.plot.payoffs()` |
| | `path_events` | `.plot.events()` |
| | `payoff_distribution` | `.plot.payoff_distribution()` |
| | `revolver_utilization` | `.plot.revolver_utilization()` |
| `PathSummary` | `simulated_paths` | `.plot()` |
| | `terminal_distribution` | `.plot.terminal_distribution()` |
| | `state_distribution` | `.plot.state_distribution()` |
| | `state_phase` | `.plot.state_phase(x, y)` |
| `SimulatedPaths` | `simulated_paths` | `.plot()` |
| `TreeDataset` | `pricing_tree` | `.plot()` |
| | `exercise_values` | `.plot.exercise_values()` |
| `LsmcResult` | `exercise_boundary` | `.plot()` |
| `OptionMarketParams` | `option_profile` | `.plot.profile(spots)` |
| `DeltaHedgeLedger` | `hedge_pnl` | `.plot()` |
| `SabrSmile` | `sabr_smile` | `.plot(strikes)` |
| `YieldForecast` | `yield_forecast` | `.plot()` |
| `YieldPca` | `yield_components` | `.plot()` |
| `PortfolioLossResult` | `portfolio_loss` | `.plot()` |
| `RiskBudgetResult` | `risk_budget` | `.plot()` |
| `RiskDecomposition` | `factor_contributions` | `.plot()` |
| `SensitivityMatrix` | `factor_sensitivities` | `.plot()` |
| `PositionRiskDecomposition` | `risk_contributions` | `.plot()` |
| `StressAttribution` | `stress_heatmap` | `.plot()` |

### Slice 5 · Analytics, attribution, portfolio, scenarios

| Class | Today | New |
| --- | --- | --- |
| `LookbackReturns` | `lookback_returns` | `.plot()` |
| `DatedSeries` | `rolling_metric` | `.plot()` |
| `RollingGreeks` | `rolling_greeks` | `.plot()` |
| `MultiFactorResult` | `factor_betas` | `.plot()` |
| `CorrelationResult` | `correlation_heatmap` | `.plot()` |
| `PanelTransformResult` | `signal_history` | `.plot(column)` |
| | `signal_heatmap` | `.plot.heatmap(column)` |
| `PnlAttribution` | `pnl_waterfall` | `.plot()` |
| | `pnl_detail` | `.plot.detail()` |
| `PortfolioAttribution` | `pnl_waterfall` | `.plot()` |
| `ReturnContributionResult` | `return_contributions` | `.plot()` |
| `PortfolioValuation` | `holdings` | `.plot()` |
| `PortfolioMetrics` | `portfolio_sensitivity` | `.plot(metric)` |
| `PortfolioCashflows` | `portfolio_cashflows` | `.plot(currency)` |
| `ReplayResult` | `portfolio_replay` | `.plot()` |
| `WeightAllocationResult` | `portfolio_weights` | `.plot()` |
| `PortfolioOptimizationResult` | `portfolio_weights` | `.plot()` |
| `BrinsonPeriodResult` | `brinson_attribution` | `.plot()` |
| `CarinoLinkedAttribution` | `brinson_attribution` | `.plot()` |
| `FiAttributionResult` | `campisi_attribution` | `.plot()` |
| `FiCarinoLinkedResult` | `campisi_attribution` | `.plot()` |
| `FactorPnlProfile` | `factor_pnl` | `.plot()` |
| `ScenarioPnl` | `scenario_comparison` | `.plot()` |
| `HorizonResult` | `horizon_returns` | `.plot()` |

### Slice 6 · Margin and XVA

| Class | Today | New |
| --- | --- | --- |
| `XvaResult` | `xva_breakdown` | `.plot()` |
| | `xva_buckets` | `.plot.buckets()` |
| | `effective_exposure` | `.plot.effective_exposure()` |
| `ExposureProfile` | `exposure_profile` | `.plot()` |
| `ImProfile` | `im_profile` | `.plot()` |
| `ImResult` | `im_breakdown` | `.plot()` |
| `EadResult` | `saccr_addons` | `.plot()` |
| `FrtbSbaResult` | `frtb_charges` | `.plot()` |
| | `frtb_scenarios` | `.plot.scenarios()` |
| `FrtbSensitivities` | `frtb_sensitivities` | `.plot(risk_class)` |
| `PortfolioMarginResult` | `margin_by_netting_set` | `.plot()` |

### Slice 7 · Statements, covenants, corporate valuation

| Class | Today | New |
| --- | --- | --- |
| `StatementResult` | `statement_trend` | `.plot(nodes)` |
| `CheckReport` | `check_summary` | `.plot()` |
| `NormalizationResult` | `normalization_walk` | `.plot()` |
| `CapitalStructureCashflows` | `capital_structure_cashflows` | `.plot()` |
| `MonteCarloResults` | `forecast_fan` | `.plot(metric)` |
| `MonteCarloBreachResult` | `breach_probability` | `.plot()` |
| `CovenantForecast` | `covenant_test` | `.plot()` |
| | `covenant_headroom` | `.plot.headroom()` |
| | `breach_probability` | `.plot.breach_probability()` |
| `StatementCovenantAssessment` | `covenant_headroom` | `.plot()` |
| `LboResult` | `lbo_exit_bridge` | `.plot()` |
| `RelativeValueDimension` | `relative_value` | `.plot()` |
| `RelativeValueReport` | `peer_multiples` | `.plot(multiple)` |
| `CorporateValuationResult` | `equity_bridge` | `.plot()` |
| | `dcf_cashflows` | `.plot.cashflows()` |
| `DcfSensitivityGridResult` | `dcf_grid` | `.plot()` |
| `DcfDistributionResult` | `dcf_distribution` | `.plot()` |
| `DcfShockReport` | `tornado` | `.plot()` |
| `VarianceReport` | `statement_variance` | `.plot(metric)` |
| `BridgeChart` | `variance_bridge` | `.plot()` |
| `CreditAssessment` | `credit_ratios` | `.plot()` |
| `CreditContextReport` | `borrowing_coverage` | `.plot(measure)` |
| `CapitalStructureSummary` | `maturity_wall` | `.plot()` |
| `WeightedEclResult` | `ecl_scenarios` | `.plot()` |
| | `ecl_profile` | `.plot.profile()` |
| `RecoveryWaterfallReport` | `recovery_waterfall` | `.plot(case)` |
| `RecoveryWaterfallResult` | `recovery_waterfall` | `.plot()` |

## Appendix B: functions that stay

| Input | Count | Functions |
| --- | ---: | --- |
| Several objects, or values without one owner | 25 | `cds_legs`, `cds_option_smile`, `cds_spread_curve`, `credit_scores`, `estimate_profile`, `execution_cost`, `fund_multiples`, `futures_curve`, `fx_forward_curve`, `horizon_sweep`, `mc_convergence`, `metric_comparison`, `metric_grid`, `metric_history`, `metric_tests`, `pik_toggle`, `prepayment_sensitivity`, `price_profile`, `price_spread`, `price_yield`, `projected_fixings`, `property_coverage`, `quantile_fan`, `spread_duration`, `tranche_losses` |
| Econometrics results, which are plain dicts | 24 | `coefficients`, `conditional_variance`, `correlogram`, `event_study`, `forecast_errors`, `forecast_path`, `forecast_revision`, `impulse_response`, `influence`, `information_coefficient`, `kalman_state`, `output_decomposition`, `pca_loadings`, `pca_scree`, `quantile_calibration`, `quantile_returns`, `regime_probability`, `residuals`, `rolling_coefficient`, `signal_decay`, `spread_history`, `spread_zscore`, `var_backtest`, `variance_decomposition` |
| `ArrowTable`, which every tabular result returns | 4 | `delta_ladder`, `gamma_ladder`, `pnl_ladder`, `vm_calls` |
| List or dict form only; the single-object form moves | 3 | `cs01`, `scenario_comparison`, `tornado` |
