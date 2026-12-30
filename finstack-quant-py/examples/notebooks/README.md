# finstack-quant-py notebook examples

Jupyter notebooks for the `finstack_quant` Python API. Each one opens with a
desk question and answers it with the library. The notebooks show results; they
do not check them. `mise run python-examples` runs every one of them and fails
on an error, a warning or `stderr` output.

## Prerequisites

- Python 3.12+ (`pyproject.toml`; `mise.toml` pins the development interpreter)
- `finstack_quant` built and installed (`mise run python-build` from the
  repository root; add `-- --release` before running the heavier notebooks)
- Dev dependencies synced (`mise run python-sync`), which brings in `jupyter`
  (and therefore `nbclient`/`nbformat`), Matplotlib, `pyarrow` and `polars`;
  `numpy` and `pandas` are runtime dependencies of the package itself

## Running

Interactive:

```bash
uv run --no-sync jupyter lab finstack-quant-py/examples/notebooks
```

Batch, from the repository root:

```bash
mise run python-examples
```

The task is a stage of the pre-PR gate (`mise run all`) and a step of the Test
Python job in CI. It copies this directory to `target/python-examples/notebooks`
and executes the copy, so the files the notebooks write beside themselves go
to the copy. It runs against the extension that is
already installed: run `mise run python-build` first after a Rust change.

To execute the notebooks where they are, call the runner:

```bash
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py
```

`run_all_notebooks.py` executes each notebook with `nbclient`, with the
notebook's own directory as the working directory, prints a PASS/FAIL line per
notebook and exits non-zero if any fails.

| Flag | Effect |
|------|--------|
| `--directory PATH` | Restrict to one subdirectory (recursively) or a single `.ipynb` file, relative to the notebooks root |
| `--notebook-root PATH` | Execute another copy of the tree (default: this directory), so `--save-outputs` leaves the authored notebooks unchanged |
| `--jobs N` | Notebooks to execute at once, each in its own process (default: `FQ_NOTEBOOK_JOBS`, else the available CPUs) |
| `--timeout N` | Per-notebook timeout in seconds (default 300) |
| `--fail-fast` | Stop after the first failure |
| `--save-outputs` | Write each *successful* notebook back with fresh outputs; failed notebooks are never written |
| `--verbose` | Dump full per-notebook output at the end |

```bash
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --directory 05_portfolio
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py \
    --directory 02_pricing/pricing_fundamentals.ipynb --verbose
```

A notebook imports only `finstack_quant` and third-party packages, so it runs
from any working directory once the extension is built.

## Reading order

[`index.toml`](index.toml) lists every notebook once, by level and group.
[Notebooks](#notebooks) follows the same order. Each notebook lists any
suggested background reading under **Before this**. For econometrics, use the
[role guide](08_econometrics/README.md) to pick a starting point by the
decision you need to make.

## Inputs and setup cells

A notebook's inputs are on the page: quotes, contracts and specs are typed into
the cell that uses them, as a literal, a DataFrame or a typed object. There is
no `data/` folder beside the notebooks (rule `input-file`) and no helper package
to import (rule `shared-import`). The JSON, CSV and image files in the tree are
outputs that notebooks write.

What a notebook needs but does not teach, such as the USD-OIS curve under a bond
lesson, is built in a **setup cell**:

- The cell is tagged `setup` and its code is collapsed
  (`jupyter.source_hidden`). It sits under a `## Setup` heading, after the
  notebook's introduction.
- It opens with a comment saying what it builds, such as
  `# Setup: the USD-OIS discount curve, fitted to two deposits and four swaps.`
- Setup hides code, never inputs: the cell ends by showing the quotes or
  parameters it used, and the output stays visible when the code is collapsed.
- A setup cell's id names what it builds (`setup-usd-ois`, `setup-acme-credit`,
  `setup-spx-options`), and every notebook that builds the same thing uses the
  same id with the same source. A later setup cell may use what an earlier one
  built: `setup-acme-credit` adds to the plan and market of `setup-usd-ois`.

Rules `setup` and `setup-copy` below enforce this.

## Notebook hygiene rules

`finstack-quant-py/tests/test_notebook_hygiene.py` parses every code cell and
fails the build on constructs that hide API breakage. It also validates
nbformat and compiles every code cell.

| Rule | What it rejects |
|------|-----------------|
| `broad-catch` | `except:` / `except Exception:` / `except BaseException:` (including `except*`). Catch the exact documented exception instead. |
| `first-party-import-soft-fail` | `try: import finstack_quant / except ImportError: ...`. First-party imports must fail visibly. |
| `public-api-probe` | `hasattr(<finstack object>, ...)` or 3-argument `getattr(<finstack object>, ..., default)`. Call the API directly. |

The scanner tracks name bindings across cells, so aliasing (`CatchAll =
Exception`) does not evade it. The only exemption is a deliberately failing
teaching cell tagged `intentional-negative`, recorded in the test's
`ALLOWLIST`, which is currently empty.

## Notebook style rules

Each notebook is published as a page with its results, so its cells are
formatted and held to a short style. `mise run python-fmt` formats every code
cell and sorts its imports under [`ruff.toml`](ruff.toml); `mise run
python-lint` checks them.

Show a pandas DataFrame with `tables.show(frame)` from
`finstack_quant.reporting`. It renders the
[house style](../../finstack_quant/reporting/README.md#styled-dataframes) in
Jupyter and a text table when the code runs as a script. Use `index=False` for a
redundant row counter and `float_format="{:.2%}".format` when every value is a
decimal rate. Write inline maths as `$...$` and amounts as `USD 1m`: a dollar
sign starts maths.

`finstack-quant-py/tests/test_notebook_style.py` adds the rules a formatter
cannot apply:

| Rule | What it asks |
|------|--------------|
| `layout` | A paragraph (lines with no blank line between them) holds at most 8 top-level statements. Put a blank line between the steps of a cell: inputs, build, compute, show. Imports are not counted. |
| `shared-import` | A cell imports no `_shared` helper package and leaves `sys.path` alone, so it runs from the installed library alone. |
| `no-check` | No `assert`, `np.testing`, `pd.testing` or `raise AssertionError`: show the result, and put a check on it in the test suite. |
| `setup` | A code cell tagged `setup` is collapsed, sits under a `## Setup` heading, opens with a comment saying what it builds and ends by showing its inputs. |
| `setup-copy` | A setup cell has the same source in every notebook that uses its id. |
| `maths` | Inline maths is `$...$`. JupyterLab shows the backslash form as plain text. |
| `input-file` | No file in a `data` folder beside the notebooks: type the input into the cell. |
| `exec` | No `exec(...)` of another notebook's code: call the library, or build the object in the cell. |
| `json-round-trip` | No `T.from_json(json.dumps(d))`: build the object with its typed constructor or builder. |
| `first-of-list` | No `.to_list()[0]`: look the value up by its label, or take the row from `to_pandas()`. |
| `quote-bump` | No `+=` on a quote dict's `rate` or `spread_bp`: use `CalibrationEnvelope.bump_quotes_bp`. |
| `override-write` | No write to `instrument_pricing_overrides` in a spec dict: use `price_instrument(..., extras=...)`. |
| `knot-exp` | No `(t, math.exp(-...))` knot tuples: use `DiscountCurve.from_zero_rates`. |
| `markdown-name` | A call a markdown cell writes in backticks, such as `` `Performance.get_returns()` ``, names a function, method or class of the library, or a name the notebook's code uses. Maths notation and expression-language names are listed in `PROSE_NAMES`. |

Cells that do not meet a rule yet are named in
`finstack-quant-py/tests/notebook_style_sites.toml`, one entry per notebook,
cell id and rule. The test fails for a site that is not listed and for an entry
that no longer matches, so the list only shrinks: fix the cell, then delete its
entry or lower its `count`.

## Notebooks

Every notebook in [`index.toml`](index.toml) order. The description is the
notebook's title, the question it answers.

### Foundations

Money, dates, rates and curves, and the conventions behind every calculation.

#### Start here

| Notebook | What it answers |
|---|---|
| [`01_foundations/core_types_and_money`](01_foundations/core_types_and_money.ipynb) | Keep amounts, currencies and rates straight |
| [`01_foundations/dates_calendars_schedules`](01_foundations/dates_calendars_schedules.ipynb) | Turn contract terms into payment dates and amounts |
| [`01_foundations/market_data_and_curves`](01_foundations/market_data_and_curves.ipynb) | Put one day's market in one place |

#### Dates and schedules

| Notebook | What it answers |
|---|---|
| [`01_foundations/dates/day_count_conventions`](01_foundations/dates/day_count_conventions.ipynb) | Choose and check a day-count convention |
| [`01_foundations/dates/holiday_calendars`](01_foundations/dates/holiday_calendars.ipynb) | Move a payment date off a holiday |
| [`01_foundations/dates/schedule_building`](01_foundations/dates/schedule_building.ipynb) | Build a payment schedule, including the odd period |

#### Market data

| Notebook | What it answers |
|---|---|
| [`01_foundations/market_data/discount_curves`](01_foundations/market_data/discount_curves.ipynb) | Turn a quoted rate into a present value |
| [`01_foundations/market_data/forward_curves`](01_foundations/market_data/forward_curves.ipynb) | Project a floating rate |
| [`01_foundations/market_data/hazard_curves`](01_foundations/market_data/hazard_curves.ipynb) | Read default risk from credit spreads |
| [`01_foundations/market_data/inflation_curves`](01_foundations/market_data/inflation_curves.ipynb) | Fit an inflation curve to swap quotes |
| [`01_foundations/market_data/price_and_vix_curves`](01_foundations/market_data/price_and_vix_curves.ipynb) | Read commodity and volatility-index forward curves |
| [`01_foundations/market_data/fx_matrix`](01_foundations/market_data/fx_matrix.ipynb) | Get a cross rate without dividing by hand |
| [`01_foundations/market_data/vol_surfaces`](01_foundations/market_data/vol_surfaces.ipynb) | Read an option volatility surface |
| [`01_foundations/market_data/sabr_volatility`](01_foundations/market_data/sabr_volatility.ipynb) | Fit a SABR smile to option quotes |
| [`01_foundations/market_data/dynamic_term_structure`](01_foundations/market_data/dynamic_term_structure.ipynb) | Forecast a yield curve and build curve scenarios |

#### Calibration and settings

| Notebook | What it answers |
|---|---|
| [`01_foundations/market_bootstrap_tour`](01_foundations/market_bootstrap_tour.ipynb) | Fit a curve to market quotes and see what moves it |
| [`01_foundations/calibration_plans`](01_foundations/calibration_plans.ipynb) | Save, check and fix a calibration plan |
| [`01_foundations/math_toolkit`](01_foundations/math_toolkit.ipynb) | Use the numerical building blocks |
| [`01_foundations/registry_defaults_and_overrides`](01_foundations/registry_defaults_and_overrides.ipynb) | Change a library default without changing code |

### Pricing and risk

Price an instrument, read its risk and explain its profit and loss.

#### Overview

| Notebook | What it answers |
|---|---|
| [`02_pricing/pricing_fundamentals`](02_pricing/pricing_fundamentals.ipynb) | Price a trade and read its result |
| [`02_pricing/pricing_across_asset_classes`](02_pricing/pricing_across_asset_classes.ipynb) | Price a swap, a CDS, two options and a commodity forward with one call |
| [`02_pricing/instrument_metrics`](02_pricing/instrument_metrics.ipynb) | Read a measure across dates and market moves |
| [`02_pricing/risk_ladders`](02_pricing/risk_ladders.ipynb) | Shock spot and rates step by step and read the risk at each step |
| [`02_pricing/pnl_attribution`](02_pricing/pnl_attribution.ipynb) | Explain a day's P&L factor by factor |
| [`02_pricing/composite_risk`](02_pricing/composite_risk.ipynb) | Size a bond hedge and see what it does to carry and tail risk |
| [`02_pricing/breakeven`](02_pricing/breakeven.ipynb) | How far can the market move before carry is gone? |

#### Fixed income

| Notebook | What it answers |
|---|---|
| [`02_pricing/fixed_income/bonds_and_yield`](02_pricing/fixed_income/bonds_and_yield.ipynb) | Read a bond quote: what you pay and what you earn |
| [`02_pricing/fixed_income/bond_risk`](02_pricing/fixed_income/bond_risk.ipynb) | Estimate a bond's loss when rates move |
| [`02_pricing/fixed_income/credit_and_pik_bonds`](02_pricing/fixed_income/credit_and_pik_bonds.ipynb) | Price a bond that can default, be called or pay in kind |
| [`02_pricing/fixed_income/complex_cashflows`](02_pricing/fixed_income/complex_cashflows.ipynb) | Build the cashflows of a bond with PIK, a step-up, amortization and calls |
| [`02_pricing/fixed_income/callable_bonds_and_oas`](02_pricing/fixed_income/callable_bonds_and_oas.ipynb) | Price a callable bond and find where the issuer calls |
| [`02_pricing/fixed_income/inflation_linked`](02_pricing/fixed_income/inflation_linked.ipynb) | Price an inflation-linked bond and read the inflation priced in |
| [`02_pricing/fixed_income/repo_and_financing`](02_pricing/fixed_income/repo_and_financing.ipynb) | Finance a bond position with a term repo |

#### Rates

| Notebook | What it answers |
|---|---|
| [`02_pricing/rates/swaps`](02_pricing/rates/swaps.ipynb) | Price an interest rate swap and hedge a bond sleeve with it |
| [`02_pricing/rates/caps_and_swaptions`](02_pricing/rates/caps_and_swaptions.ipynb) | Price caps, floors and swaptions |
| [`02_pricing/rates/exotic_rates`](02_pricing/rates/exotic_rates.ipynb) | Price structured rate notes and a Bermudan swaption |
| [`02_pricing/rates/bond_futures`](02_pricing/rates/bond_futures.ipynb) | Price a Treasury future and hedge a bond with it |

#### FX and commodities

| Notebook | What it answers |
|---|---|
| [`02_pricing/fx_commodity/fx_instruments`](02_pricing/fx_commodity/fx_instruments.ipynb) | Price FX forwards, swaps and options on one market |
| [`02_pricing/fx_commodity/commodity_curves`](02_pricing/fx_commodity/commodity_curves.ipynb) | Read commodity forward curves and value linear contracts |
| [`02_pricing/fx_commodity/commodity_options`](02_pricing/fx_commodity/commodity_options.ipynb) | Price commodity options: vanilla, average and spread |

#### Credit

| Notebook | What it answers |
|---|---|
| [`02_pricing/credit/credit_default_swaps`](02_pricing/credit/credit_default_swaps.ipynb) | Price a credit default swap and hedge a bond with it |
| [`02_pricing/credit/credit_events_and_restructuring`](02_pricing/credit/credit_events_and_restructuring.ipynb) | Split a distressed company's value and judge an exchange offer |
| [`02_pricing/credit/credit_index_and_options`](02_pricing/credit/credit_index_and_options.ipynb) | Price a credit index, its options and tranches, and hedge a CLO note with them |
| [`02_pricing/credit/term_loans`](02_pricing/credit/term_loans.ipynb) | Price a leveraged term loan, its quotes, covenant events and delayed draws |
| [`02_pricing/credit/revolvers`](02_pricing/credit/revolvers.ipynb) | Price a revolving credit facility and its undrawn exposure |
| [`02_pricing/credit/index_tranches_and_base_correlation`](02_pricing/credit/index_tranches_and_base_correlation.ipynb) | Fit base correlation to index tranche quotes |

#### Structured credit

| Notebook | What it answers |
|---|---|
| [`02_pricing/structured/clo`](02_pricing/structured/clo.ipynb) | Price a CLO tranche through its waterfall |
| [`02_pricing/structured/clo_fees_and_reinvestment`](02_pricing/structured/clo_fees_and_reinvestment.ipynb) | Charge CLO fees, reinvest principal and read collateral quality |
| [`02_pricing/structured/seasoned_clo_and_cmbs`](02_pricing/structured/seasoned_clo_and_cmbs.ipynb) | Price a seasoned CLO note and a conduit CMBS |
| [`02_pricing/structured/abs_and_rmbs`](02_pricing/structured/abs_and_rmbs.ipynb) | Read the principal rules of auto ABS, RMBS and a warehouse facility |
| [`02_pricing/structured/loan_pool_tranching`](02_pricing/structured/loan_pool_tranching.ipynb) | Price the draw option of a revolver inside a securitization |
| [`02_pricing/structured/agency_mbs`](02_pricing/structured/agency_mbs.ipynb) | Price an agency mortgage pool and a TBA forward |

#### Equity and volatility

| Notebook | What it answers |
|---|---|
| [`02_pricing/equity/equity_options`](02_pricing/equity/equity_options.ipynb) | Price an equity option, read its Greeks and hedge it |
| [`02_pricing/equity/listed_options`](02_pricing/equity/listed_options.ipynb) | Price index futures and the options listed on them |
| [`02_pricing/equity/fourier_pricing`](02_pricing/equity/fourier_pricing.ipynb) | Price options under jumps and fat tails with Fourier methods |
| [`02_pricing/equity/convertible_bonds`](02_pricing/equity/convertible_bonds.ipynb) | Price a convertible bond and size its equity hedge |
| [`02_pricing/equity/equity_linked_notes`](02_pricing/equity/equity_linked_notes.ipynb) | Read what an equity-linked note pays and what it is worth |
| [`02_pricing/equity/variance_and_vix`](02_pricing/equity/variance_and_vix.ipynb) | Trade volatility: price a variance swap and read the VIX curve |
| [`02_pricing/equity/total_return_swaps`](02_pricing/equity/total_return_swaps.ipynb) | Price an equity total return swap and read its financing spread |

#### Private markets

| Notebook | What it answers |
|---|---|
| [`02_pricing/private/private_markets`](02_pricing/private/private_markets.ipynb) | Value a fund stake and a levered property |

### Performance and analytics

Measure returns, find what drove them and study signals.

#### Returns and risk

| Notebook | What it answers |
|---|---|
| [`03_analytics/holdings_to_returns`](03_analytics/holdings_to_returns.ipynb) | Turn dated holdings and cash flows into a return |
| [`03_analytics/performance_analytics`](03_analytics/performance_analytics.ipynb) | Measure a fund's performance from its daily returns |
| [`03_analytics/risk_and_factor_analytics`](03_analytics/risk_and_factor_analytics.ipynb) | Measure a fund's market exposure, its style factors and its tail risk |
| [`03_analytics/portfolio_returns_and_attribution`](03_analytics/portfolio_returns_and_attribution.ipynb) | Explain active return: sector bets, stock picks and bond carry |
| [`03_analytics/return_contribution`](03_analytics/return_contribution.ipynb) | Break a month's return into names, sectors and styles |
| [`03_analytics/factor_sensitivity`](03_analytics/factor_sensitivity.ipynb) | Find the rate risk a DV01-flat book still carries |

#### Signals and curves

| Notebook | What it answers |
|---|---|
| [`03_analytics/feature_transforms`](03_analytics/feature_transforms.ipynb) | Turn a panel of credit spreads into comparable signals |
| [`03_analytics/curve_fitting`](03_analytics/curve_fitting.ipynb) | Fit a spread curve for each rating from a table of bonds |

### Financial statements

Model a company, test its covenants and value it.

#### Modeling

| Notebook | What it answers |
|---|---|
| [`04_statement_modeling/statement_modeling`](04_statement_modeling/statement_modeling.ipynb) | Build a quarterly P&L you can audit line by line |
| [`04_statement_modeling/models/borrower_model`](04_statement_modeling/models/borrower_model.ipynb) | Model a borrower's three statements and prove they tie |
| [`04_statement_modeling/source_to_standard`](04_statement_modeling/source_to_standard.ipynb) | Turn a borrower's annual report into standard line items |
| [`04_statement_modeling/statement_analytics`](04_statement_modeling/statement_analytics.ipynb) | Stress, test and check a forecast |

#### Company models

| Notebook | What it answers |
|---|---|
| [`04_statement_modeling/models/three_statement_model`](04_statement_modeling/models/three_statement_model.ipynb) | Link the income statement, balance sheet and cash flow |
| [`04_statement_modeling/models/normalization_and_adjustments`](04_statement_modeling/models/normalization_and_adjustments.ipynb) | Walk from reported to adjusted EBITDA |
| [`04_statement_modeling/models/real_estate_and_roll_forward_templates`](04_statement_modeling/models/real_estate_and_roll_forward_templates.ipynb) | Build a property's cash flow from its leases |
| [`04_statement_modeling/models/dcf_valuation`](04_statement_modeling/models/dcf_valuation.ipynb) | Value a borrower from its free cash flow |
| [`04_statement_modeling/models/comparable_company_analysis`](04_statement_modeling/models/comparable_company_analysis.ipynb) | Judge whether a bond is rich or cheap against its peers |
| [`04_statement_modeling/models/lbo_analysis`](04_statement_modeling/models/lbo_analysis.ipynb) | Size a buyout's equity and read the sponsor's return |

#### Credit models

| Notebook | What it answers |
|---|---|
| [`04_statement_modeling/models/credit_analysis`](04_statement_modeling/models/credit_analysis.ipynb) | Read a borrower's credit ratios and test its covenants |
| [`04_statement_modeling/models/covenant_monitoring`](04_statement_modeling/models/covenant_monitoring.ipynb) | Test a borrower's covenants on reported and forecast quarters |
| [`04_statement_modeling/models/debt_waterfall`](04_statement_modeling/models/debt_waterfall.ipynb) | Pay a borrower's debt in order, and split its value in a default |
| [`04_statement_modeling/models/credit_scoring_and_pd`](04_statement_modeling/models/credit_scoring_and_pd.ipynb) | Score a borrower's accounts and move a long-run PD to today |
| [`04_statement_modeling/models/ecl_ifrs9_and_cecl`](04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) | Measure a loan-loss allowance under IFRS 9 and CECL |
| [`04_statement_modeling/models/migration_lgd_and_merton`](04_statement_modeling/models/migration_lgd_and_merton.ipynb) | Project rating migration, recovery and a structural default probability |

### Portfolios

Build a book, value it and manage its risk.

#### Portfolio workflows

| Notebook | What it answers |
|---|---|
| [`05_portfolio/portfolio_construction_and_valuation`](05_portfolio/portfolio_construction_and_valuation.ipynb) | Build a book and roll it up to USD |
| [`05_portfolio/portfolio_risk_and_cashflows`](05_portfolio/portfolio_risk_and_cashflows.ipynb) | Add up a book's risk and its cashflows |
| [`05_portfolio/portfolio_risk_decomposition`](05_portfolio/portfolio_risk_decomposition.ipynb) | Split a book's VaR by position and check its risk budget |
| [`05_portfolio/portfolio_optimization`](05_portfolio/portfolio_optimization.ipynb) | Reweight a bond book for yield under rating limits |
| [`05_portfolio/liquidity_risk`](05_portfolio/liquidity_risk.ipynb) | Measure how fast a stock position can be sold, and at what cost |
| [`05_portfolio/portfolio_liquidity`](05_portfolio/portfolio_liquidity.ipynb) | Plan the exit from a desk book |
| [`05_portfolio/credit_factor_hierarchy`](05_portfolio/credit_factor_hierarchy.ipynb) | Split credit spread moves into market, rating, region and issuer parts |
| [`05_portfolio/historical_replay`](05_portfolio/historical_replay.ipynb) | Replay a book through a week of market history |
| [`05_portfolio/json_workflows`](05_portfolio/json_workflows.ipynb) | Run a calibration, a price, a book and a stress from JSON documents |
| [`05_portfolio/portfolio_at_scale`](05_portfolio/portfolio_at_scale.ipynb) | Value, risk and one-day P&L for a multi-asset book |

### Scenarios

Describe a market move once, then see what it does.

#### Scenarios and stress

| Notebook | What it answers |
|---|---|
| [`06_scenarios/scenarios_and_stress_testing`](06_scenarios/scenarios_and_stress_testing.ipynb) | Write a stress scenario and reprice a book under it |
| [`06_scenarios/rate_scenarios`](06_scenarios/rate_scenarios.ipynb) | Shape a rate shock: parallel shifts, steepeners and inversions |
| [`06_scenarios/credit_scenarios`](06_scenarios/credit_scenarios.ipynb) | Stress credit spreads and read the effect on default risk and protection |
| [`06_scenarios/tagged_curve_scenarios`](06_scenarios/tagged_curve_scenarios.ipynb) | Shock every curve that carries a tag, such as all IG credit or all USD rates |
| [`06_scenarios/composite_stress_tests`](06_scenarios/composite_stress_tests.ipynb) | Combine rates, credit and FX shocks into one stress |
| [`06_scenarios/scenario_impact_analysis`](06_scenarios/scenario_impact_analysis.ipynb) | Explain a stress P&L by risk factor |
| [`06_scenarios/historical_stress`](06_scenarios/historical_stress.ipynb) | Replay historical crises on a book |
| [`06_scenarios/horizon_total_return`](06_scenarios/horizon_total_return.ipynb) | Project a bond's total return over a holding period |

### Advanced methods

Simulation, correlation, margin and capital.

#### Monte Carlo

| Notebook | What it answers |
|---|---|
| [`07_advanced_quant/monte_carlo_simulation`](07_advanced_quant/monte_carlo_simulation.ipynb) | Price an option by simulation and read its error bar |

#### Monte Carlo in depth

| Notebook | What it answers |
|---|---|
| [`07_advanced_quant/monte_carlo/stochastic_processes`](07_advanced_quant/monte_carlo/stochastic_processes.ipynb) | Simulate the processes behind the pricers and read their paths |
| [`07_advanced_quant/monte_carlo/discretization_schemes`](07_advanced_quant/monte_carlo/discretization_schemes.ipynb) | Choose a time-stepping scheme and measure its error |
| [`07_advanced_quant/monte_carlo/option_greeks_by_method`](07_advanced_quant/monte_carlo/option_greeks_by_method.ipynb) | Compute option Greeks three ways: formula, bump and simulation |
| [`07_advanced_quant/monte_carlo/path_dependent_options`](07_advanced_quant/monte_carlo/path_dependent_options.ipynb) | Price Asian, barrier and lookback options and see what their observation dates do |
| [`07_advanced_quant/monte_carlo/american_options`](07_advanced_quant/monte_carlo/american_options.ipynb) | Price an American put by least-squares Monte Carlo and test its exercise rule |
| [`07_advanced_quant/monte_carlo/quanto_options`](07_advanced_quant/monte_carlo/quanto_options.ipynb) | Price a quanto option: a euro index paid in dollars |
| [`07_advanced_quant/monte_carlo/pricing_capture`](07_advanced_quant/monte_carlo/pricing_capture.ipynb) | Look inside a pricing run: paths, exercise decisions and the tree |

#### Correlation and credit models

| Notebook | What it answers |
|---|---|
| [`07_advanced_quant/correlation_and_credit_models`](07_advanced_quant/correlation_and_credit_models.ipynb) | Model how defaults move together |

#### Correlation in depth

| Notebook | What it answers |
|---|---|
| [`07_advanced_quant/correlation/portfolio_default_simulation`](07_advanced_quant/correlation/portfolio_default_simulation.ipynb) | Simulate default losses on a loan book and read its tail |
| [`07_advanced_quant/correlation/recovery_modeling`](07_advanced_quant/correlation/recovery_modeling.ipynb) | Stress a loan book when recoveries fall with defaults |
| [`07_advanced_quant/correlation/clo_tranche_modeling`](07_advanced_quant/correlation/clo_tranche_modeling.ipynb) | Read tranche losses from a simulated loan pool |
| [`07_advanced_quant/correlation/structural_credit_models`](07_advanced_quant/correlation/structural_credit_models.ipynb) | Read default risk from a firm's balance sheet |

#### Margin and capital

| Notebook | What it answers |
|---|---|
| [`07_advanced_quant/margin_and_exposure`](07_advanced_quant/margin_and_exposure.ipynb) | Read a derivatives book's exposure, margin and capital |
| [`07_advanced_quant/collateral_and_initial_margin`](07_advanced_quant/collateral_and_initial_margin.ipynb) | Work out collateral calls and initial margin |
| [`07_advanced_quant/xva`](07_advanced_quant/xva.ipynb) | Price counterparty credit and funding into a trade |
| [`07_advanced_quant/regulatory_capital`](07_advanced_quant/regulatory_capital.ipynb) | Size the capital and margin a trading book needs |
| [`07_advanced_quant/frtb_from_quotes`](07_advanced_quant/frtb_from_quotes.ipynb) | Measure FRTB deltas from the quotes you trade |

### Econometrics

The [econometrics guide](08_econometrics/README.md) suggests a first notebook
for each role and shows which Python functions each example calls.

#### Financial analysts

| Notebook | What it answers |
|---|---|
| [`08_econometrics/financial_analysts/revenue_drivers`](08_econometrics/financial_analysts/revenue_drivers.ipynb) | Separate a borrower's revenue miss from its sector's slowdown |
| [`08_econometrics/financial_analysts/borrower_regression`](08_econometrics/financial_analysts/borrower_regression.ipynb) | Estimate a borrower's default risk and its downside cash flow |
| [`08_econometrics/financial_analysts/quarterly_borrower`](08_econometrics/financial_analysts/quarterly_borrower.ipynb) | Check a borrower's cash-flow budget against an independent forecast |
| [`08_econometrics/financial_analysts/forecast_selection`](08_econometrics/financial_analysts/forecast_selection.ipynb) | Choose a cash-flow forecast for a borrower, and know when you cannot |

#### Credit analysts

| Notebook | What it answers |
|---|---|
| [`08_econometrics/credit_analysts/issuer_fundamentals`](08_econometrics/credit_analysts/issuer_fundamentals.ipynb) | Read a thin borrower history against its sector |
| [`08_econometrics/credit_analysts/borrower_credit`](08_econometrics/credit_analysts/borrower_credit.ipynb) | Follow a loan and its borrower through refinancing and default |

#### Portfolio managers

| Notebook | What it answers |
|---|---|
| [`08_econometrics/portfolio_managers/manager_selection`](08_econometrics/portfolio_managers/manager_selection.ipynb) | Tell skill from luck after screening eight managers |
| [`08_econometrics/portfolio_managers/selection_and_rotation`](08_econometrics/portfolio_managers/selection_and_rotation.ipynb) | Test whether a ranking could have been traded |
| [`08_econometrics/portfolio_managers/credit_relative_value`](08_econometrics/portfolio_managers/credit_relative_value.ipynb) | Decide whether an issuer's spread gap to its sector will close |

#### Macro strategists

| Notebook | What it answers |
|---|---|
| [`08_econometrics/macro_strategists/vintage_forecast`](08_econometrics/macro_strategists/vintage_forecast.ipynb) | Nowcast a monthly figure as the releases arrive |
| [`08_econometrics/macro_strategists/macro_releases`](08_econometrics/macro_strategists/macro_releases.ipynb) | Read the economy from early releases, and its effect on spreads |
| [`08_econometrics/macro_strategists/latent_states`](08_econometrics/macro_strategists/latent_states.ipynb) | Explain a change in the quarterly growth nowcast |
| [`08_econometrics/macro_strategists/monetary_policy`](08_econometrics/macro_strategists/monetary_policy.ipynb) | Estimate a policy rule, impose a rate floor and study household saving |
| [`08_econometrics/macro_strategists/structural_methods`](08_econometrics/macro_strategists/structural_methods.ipynb) | Infer persistence from a shock and assess household saving and capital forecasts |

#### Risk analysts

| Notebook | What it answers |
|---|---|
| [`08_econometrics/risk_analysts/changing_exposures`](08_econometrics/risk_analysts/changing_exposures.ipynb) | Measure the equity risk inside a credit portfolio |
| [`08_econometrics/risk_analysts/sector_scenarios`](08_econometrics/risk_analysts/sector_scenarios.ipynb) | Trace a demand shock through a supply chain to one borrower's decision |
| [`08_econometrics/risk_analysts/production_networks`](08_econometrics/risk_analysts/production_networks.ipynb) | Follow an order across borders and measure the extra emissions |

#### Quantitative researchers

| Notebook | What it answers |
|---|---|
| [`08_econometrics/quantitative_researchers/empirical_methods`](08_econometrics/quantitative_researchers/empirical_methods.ipynb) | Choose an estimator for empirical research |
| [`08_econometrics/quantitative_researchers/time_series`](08_econometrics/quantitative_researchers/time_series.ipynb) | Compare a direct forecast with a structural system |
| [`08_econometrics/quantitative_researchers/instrumental_variables`](08_econometrics/quantitative_researchers/instrumental_variables.ipynb) | Separate the effect of credit from the borrower's prospects |
| [`08_econometrics/quantitative_researchers/policy_effects`](08_econometrics/quantitative_researchers/policy_effects.ipynb) | Measure a policy's effect when it starts at different times or at a cutoff |
| [`08_econometrics/quantitative_researchers/replication`](08_econometrics/quantitative_researchers/replication.ipynb) | Reproduce a shipment forecast and inspect the inputs behind it |

### Reporting

Turn results into charts and tables a portfolio manager can use.

#### Reports

The [chart guide](../../finstack_quant/reporting/README.md#chart-index) lists every
chart by the object that draws it, with an example notebook.

| Notebook | What it answers |
|---|---|
| [`09_reporting/performance_and_benchmark`](09_reporting/performance_and_benchmark.ipynb) | Report a fund's performance against its benchmark |
| [`09_reporting/portfolio_and_risk`](09_reporting/portfolio_and_risk.ipynb) | Report where a book's value and rate risk sit |
| [`09_reporting/instrument_and_attribution`](09_reporting/instrument_and_attribution.ipynb) | Review three notes' rate risk and explain a month's P&L |
| [`09_reporting/statements_and_credit`](09_reporting/statements_and_credit.ipynb) | Report a borrower's earnings, debt service and covenant room |
| [`09_reporting/dcf_and_scenarios`](09_reporting/dcf_and_scenarios.ipynb) | Value a company by DCF, stress its plan and shock a bond |
| [`09_reporting/pm_decisions`](09_reporting/pm_decisions.ipynb) | Write a one-page risk brief for the PM |

### Capstones

Complete workflows from market inputs to a decision.

#### Capstones

| Notebook | What it answers |
|---|---|
| [`10_capstone/portfolio_workflow`](10_capstone/portfolio_workflow.ipynb) | Take a book from market inputs to a PM recommendation |
| [`10_capstone/credit_extension`](10_capstone/credit_extension.ipynb) | Stress a credit sleeve: a CLO note, a revolver and a convertible |
| [`10_capstone/volatility_extension`](10_capstone/volatility_extension.ipynb) | Stress a volatility book: a variance swap, Treasury futures and an oil spread |
| [`10_capstone/credit_review`](10_capstone/credit_review.ipynb) | Review a borrower and size a loan: Juniper Packaging |
| [`10_capstone/credit_pilot`](10_capstone/credit_pilot.ipynb) | Pilot a credit workflow before relying on it |

See the [credit capstone guide](10_capstone/README.md) for cross-host
reconciliation and the coverage reporter.

## Related

- [`../README.md`](../README.md): the rest of `examples/`, standalone scripts
  and their output files
- [`../../README.md`](../../README.md): `finstack-quant-py` package overview,
  namespaces and conventions
- [`../../DOCS_STYLE.md`](../../DOCS_STYLE.md): docstring and stub standards
