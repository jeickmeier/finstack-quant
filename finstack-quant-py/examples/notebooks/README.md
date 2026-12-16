# finstack-quant-py notebook examples

Layered Jupyter notebooks covering the `finstack_quant` Python API, from core
types through pricing, analytics, statement modeling, portfolio and scenario
workflows, advanced quant methods, and reporting. They double as the executable
regression suite for the Python surface: `mise run python-examples` runs every
one of them.

## Prerequisites

- Python 3.12+ (`pyproject.toml`; `mise.toml` pins the development interpreter)
- `finstack_quant` built and installed (`mise run python-build` from the
  repository root; add `-- --release` before running the heavier levels)
- Dev dependencies synced (`mise run python-sync`), which brings in `jupyter`
  (and therefore `nbclient`/`nbformat`), Matplotlib, `pyarrow`, and `polars`; `numpy` and
  `pandas` are runtime dependencies of the package itself

## Running

Interactive:

```bash
uv run jupyter lab finstack-quant-py/examples/notebooks
```

Batch, from the repository root:

```bash
mise run python-examples
```

The task is a stage of the pre-PR gate (`mise run all`) and a step of the Test
Python job in CI. It copies this directory to `target/python-examples/notebooks`
and executes the copy, four notebooks at a time, so the reports and charts the
notebooks export beside themselves are written to the copy and the checkout
stays as it was. It runs against the extension that is already installed: run
`mise run python-build` first after a Rust change.

To execute the notebooks where they are, call the runner:

```bash
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py
```

`run_all_notebooks.py` executes each notebook with `nbclient` over an IPC
kernel transport, with the notebook's own directory as the working directory,
and prints a per-notebook PASS/FAIL summary. It exits non-zero if any notebook
fails.

| Flag | Effect |
|------|--------|
| `--directory PATH` | Restrict to one subdirectory (recursively) or a single `.ipynb` file, resolved relative to the notebooks root |
| `--notebook-root PATH` | Execute another copy of the tree (default: this directory); `_shared` and the notebooks another notebook reads are taken from it |
| `--jobs N` | Notebooks to execute at once, each in its own process (default 1) |
| `--timeout N` | Per-notebook timeout in seconds (default 300) |
| `--fail-fast` | Stop after the first failure |
| `--save-outputs` | Write each *successful* notebook back with fresh outputs; failed notebooks are never written |
| `--verbose` | Dump full per-notebook output at the end |

```bash
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --directory 05_portfolio
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py \
    --directory 02_pricing/pricing_fundamentals.ipynb --verbose
```

The runner prepends the notebooks root, `finstack-quant-py/`, and the
repository root to `PYTHONPATH` so `_shared` resolves without any per-notebook
setup. `mise run python-sync` and `mise run python-build` write the same
notebooks root into the virtualenv as `finstack_notebooks.pth`, so an
interactive kernel can `from _shared import ...` from any notebook directory.
Restart the kernel after installing or moving the checkout. A relative
`sys.path` insert (`".."` from a level directory, `"../.."` from a deep-dive
subdirectory) still works and is unnecessary once that path file is present.

## Curriculum structure

Two tiers:

- **Overview notebooks** sit directly in each numbered level directory and are
  meant to be read in order.
- **Deep-dive notebooks** sit in subdirectories and can be read on demand. They
  repeat enough setup to open standalone.

Prerequisites are stated inside each notebook as paths
(`01_foundations/core_types_and_money.ipynb`), not global numbers. The numbered
directories are the reading order.

## Shared helpers and data

A notebook's inputs are on the page: quotes, contracts and specs are typed into
the cell that uses them, as a literal, a DataFrame or a typed object. There is
no `data/` folder beside the notebooks, and the style test fails if one appears
(rule `input-file` below). The JSON, CSV and image files in the tree are
outputs that notebooks write, tracked so a change in them shows in review.

Reuse across notebooks goes through the example-only `_shared` package, which sits
deliberately outside the public `finstack_quant` API. A lesson cell loads from it
what an earlier lesson built in view; a cell outside a lesson does not use it
(see the style rules below).

| Module | What notebooks load from it |
|--------|-----------------------------|
| `_shared.analyst_book` | The staged book and market of the core lessons: `instruments(stage)`, `build_book(stage)`, `build_market(stage, as_of)`, `ois_quotes()`, `calibration_envelope(stage, as_of)`, `single_name_calibration_envelope(as_of)`, `expected_metrics(stage)` |
| `_shared.analyst_tracks` | The credit and volatility tracks: `build_book`, `build_market`, `build_structured_market`, the track contracts (`credit_extension`, `vol_extension`, `complex_bond`, `clo_deal`, `clo_bbb_holding`) and inputs (`credit_index_inputs`, `structured_index_inputs`, `credit_calibration_envelope`, `futures_inputs`, `variance_inputs`, `commodity_inputs`, `ohlc_observations`) |
| `_shared.analyst_history` | The dated history: `history_quotes`, `history_events`, `history_market`, `history_spec`, `performance_history`, `risk_panel` |
| `_shared.analyst_liquidity` | `liquidity_panel()`, `position_factor_panel()` |
| `_shared.borrower_model` | `borrower_model()`, `borrower_vintage(vintage)`, `borrower_data()`, built on the quarterly P&L of `_shared.synthetic` |
| `_shared.instrument_fixtures` | Seventeen typed instrument factories and `INSTRUMENT_FACTORIES`, for `multi_asset_portfolio_at_scale` |
| `_shared.market` | `build_demo_market()`, the cross-asset market of the at-scale notebook |
| `_shared.paths` | `REPOSITORY_ROOT`, for the foundations notebooks that read repository example files |

Import a helper from the module that defines it, for example
`from _shared.analyst_book import build_market`. The package root re-exports only
`REPOSITORY_ROOT` and `DEMO_AS_OF`.

`finstack-quant-py/tests/test_notebook_instrument_fixtures.py` calls every
instrument factory in `_shared.instrument_fixtures` and round-trips a book
holding its instrument through `to_json()` / `from_json()`, so a factory the
library no longer accepts fails in CI rather than in a notebook.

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

Use `tables.show(frame)` from `finstack_quant.reporting` wherever a notebook
displays a pandas DataFrame. It renders the [house style](../../finstack_quant/reporting/README.md#styled-dataframes)
in Jupyter and writes a text table when the same lesson runs as a script.
Use `index=False` for a redundant row counter and `float_format="{:.2%}".format`
when every floating-point value is a decimal rate. For a custom report or
matrix, use `tables.style` or `tables.heatmap` and supply a distinct stable
`table_uuid` to `to_html` so the output is reproducible.

Notebook cells are copied into the curriculum lessons, so they are formatted and
held to a short style. `mise run python-fmt` formats every code cell and sorts
its imports under [`ruff.toml`](ruff.toml); `mise run python-lint` checks them.

`finstack-quant-py/tests/test_notebook_style.py` adds the rules a formatter
cannot apply:

| Rule | What it asks |
|------|--------------|
| `layout` | A paragraph (lines with no blank line between them) holds at most 8 top-level statements. Put a blank line between the steps of a cell: inputs, build, compute, check, show. Imports are not counted. |
| `load` | A lesson cell builds the instrument, book, market or model it teaches with the typed API. It calls `_shared` only for plain data (quotes, history, panels), which the test lists in `PLAIN_DATA`. |
| `reference-load` | A cell outside a lesson uses nothing from `_shared`, plain data included, so it runs from the installed library alone. Not held to it: `multi_asset_portfolio_at_scale`, which loads the instrument factories, and a check cell, whose id ends in `-parity` or `-check` and which asserts that what a lesson builds equals what a helper returns. |
| `input-file` | No file in a `data` folder beside the notebooks: type the input into the cell. |
| `exec` | No `exec(...)` of another notebook's code: call the library, or load what an earlier lesson built. |
| `json-round-trip` | No `T.from_json(json.dumps(d))`: build the object with its typed constructor or builder. |
| `first-of-list` | No `.to_list()[0]`: look the value up by its label, or take the row from `to_pandas()`. |
| `quote-bump` | No `+=` on a quote dict's `rate` or `spread_bp`: use `CalibrationEnvelope.bump_quotes_bp`. |
| `override-write` | No write to `instrument_pricing_overrides` in a spec dict: use `price_instrument(..., extras=...)`. |
| `knot-exp` | No `(t, math.exp(-...))` knot tuples: use `DiscountCurve.from_zero_rates`. |
| `markdown-name` | A call a markdown cell writes in backticks, such as `` `Performance.get_returns()` ``, names a function, method or class of the library or of `_shared`, or a name the notebook's code uses. Maths notation and expression-language names are listed in `PROSE_NAMES`. |

Cells that do not meet a rule yet are named in
`finstack-quant-py/tests/notebook_style_sites.toml`, one entry per notebook,
cell id and rule. The test fails for a site that is not listed and for an entry
that no longer matches, so the list only shrinks: fix the cell, then delete its
entry or lower its `count`.

A lesson page shows a lesson cell without its `assert` statements, so whatever
only an `assert` used would be left on the page with no reader. The lesson
site's own test, `test_lesson_page_residue.py`, fails on a `pass`, an import or
a name that no block of the page reads. In the notebook cell, print the hand
figure beside the library's number, write a value used once inside its
`assert`, or turn a branch that only asserts into one conditional `assert`.
A lesson page runs its lesson cells alone, so an `assert` they need stays in a
lesson cell.

## Level 1 — Foundations (`01_foundations/`)

| Path | Topics |
|------|--------|
| `core_types_and_money.ipynb` | `Currency`, `Money`, `Rate`, `Bps`, `CreditRating` |
| `dates_calendars_schedules.ipynb` | `DayCount`, `Tenor`, `PeriodId`, `HolidayCalendar`, `ScheduleBuilder` |
| `market_data_and_curves.ipynb` | `DiscountCurve`, `ForwardCurve`, `HazardCurve`, `FxMatrix`, `MarketContext` |
| `math_toolkit.ipynb` | Linear algebra, statistics, special functions, compensated summation |
| `registry_defaults_and_overrides.ipynb` | `FinstackConfig` extension sections the engine reads (risk-metric bump sizes and bucket grids, rating scales), patching, JSON round-tripping |
| `market_bootstrap_tour.ipynb` | Building a `MarketContext` from raw quotes: calibration envelopes, `calibrate`, diagnostics |

Deep dives:

- `dates/` (3): day-count conventions, holiday calendars and business-day
  adjustment, schedule building.
- `market_data/` (10): discount, forward, hazard, inflation, price and
  volatility-index curves; FX matrix; volatility surfaces; SABR smiles and
  calibration; dynamic term structure (`models.rates.dtsm`).

## Level 2 — Instrument pricing (`02_pricing/`)

| Path | Topics |
|------|--------|
| `pricing_fundamentals.ipynb` | A typed instrument and its JSON document, `MarketContext`, `ValuationResult`, model keys, metrics, result tables |
| `pricing_across_asset_classes.ipynb` | A deposit, a swap, a CDS, an equity option, an FX option and a commodity forward through one pricing call |
| `pnl_attribution.ipynb` | Decomposing daily MTM changes by risk factor |
| [Instrument metrics](02_pricing/instrument_metrics.ipynb) | Compare clean and dirty prices, carry, Greeks, two-factor repricing grids and calendar futures strips |
| [Breakeven targets](02_pricing/breakeven_targets.ipynb) | Find the move that offsets carry in a price, FX rate, volatility index, WACC, property discount rate, NAV or basket |
| [Composite risk](02_pricing/composite_risk.ipynb) | Change a bond hedge and compare net carry, theta, breakeven and the tail of the combined P&L distribution |
| [Financing and delivery](02_pricing/financing_and_delivery.ipynb) | Explain a TBA or bond future’s pre-delivery mark and reprice a facility against collateral hazard curves |
| [Option time decay and model risk](02_pricing/derivative_diagnostics.ipynb) | Reconcile cap and CDS option theta, then examine vanna and volga on a range accrual |
| [Spot and rate shock ladders](02_pricing/risk_ladders.ipynb) | Reprice an equity option and a bond across shocks and inspect P&L, delta and gamma |
| [Credit spread risk](02_pricing/credit_spread_risk.ipynb) | Compare parallel CS01 and tenor buckets for cash bonds, credit-index TRS, structured deals and notes |
| [Callable bond OAS](02_pricing/bond_oas_tree.ipynb) | Solve the option-adjusted spread, recover the clean quote and inspect exercise on the pricing tree |
| [Payment schedules](02_pricing/payment_diagnostics.ipynb) | Inspect principal, fees, resets, accrued interest and gross versus net payments |
| [Option trees and exercise](02_pricing/option_diagnostics.ipynb) | Trace American exercise, node values, conditional probabilities, callable bonds, FX smiles and discounted outcomes |
| [Model dynamics](02_pricing/model_dynamics.ipynb) | Follow joint Heston states, mean reversion, observation counts and early exercise along pricing paths |
| [Bonds, loans and convertibles](02_pricing/fixed_income_diagnostics.ipynb) | Inspect price versus yield or spread, relative value, callable exits, carry breakevens and the conversion floor |
| [Rates, inflation and FX](02_pricing/rates_diagnostics.ipynb) | Reconcile payment PVs by leg and currency, inspect indexation, swaption smiles and SABR parameters |
| [Credit derivatives](02_pricing/credit_derivative_diagnostics.ipynb) | Compare premium and protection legs, par spreads, tranche losses and option smiles |
| [Mortgages and facilities](02_pricing/securitized_diagnostics.ipynb) | Explore prepayments, seasoning, defaults and recoveries, excess spread, drawdowns and revolver utilization |
| [Funds, property and baskets](02_pricing/private_market_diagnostics.ipynb) | Inspect LP returns, multiples, settlements, NOI, financing coverage and constituent risk |

Deep dives — `instruments/` (22): complex cashflows, bonds and fixed income,
bond risk with curve buckets and spread measures, rates derivatives (deposits /
FRA / IRS), FX spot and forwards, equity options, credit derivatives (CDS),
credit events and restructuring, credit index, tranches and index options,
structured-products and correlation foundations, structured credit, loan-pool
tranching, inflation-linked bonds, loans and credit facilities, repo and
secured financing, convertible bonds, Fourier pricing, exotic rates,
total-return and variance swaps, futures delivery and listed options, variance
replication and VIX, commodity curves and spread options.

## Level 3 — Performance and risk analytics (`03_analytics/`)

| Path | Topics |
|------|--------|
| `performance_analytics.ipynb` | `Performance`, CAGR, Sharpe, drawdowns, rolling metrics |
| [Ad hoc diagnostics](03_analytics/diagnostic_plots.ipynb) | Combine `reporting.plots` charts on shared axes, inspect a fund shock, diagnose an OIS calibration, compare rate sensitivities and overlay option payoffs |
| `risk_and_factor_analytics.ipynb` | VaR, factor regression, capture ratios, ruin estimation |
| `factor_sensitivity.ipynb` | Factor sensitivities and risk decomposition for portfolio positions |
| `feature_transforms.ipynb` | Cross-sectional ranking, time-series transforms, grouped normalization |
| `curve_fitting.ipynb` | `curve_fit`: a spline and a sector effect per cohort, Huber loss, cohort outcomes, publishing and serving a fitted curve |
| `breakeven_analysis.ipynb` | Spread and carry breakevens from `cs01`, `dv01`, and carry metrics |
| `return_contribution.ipynb` | Single-period return contribution, group/factor decomposition, Brinson-Fachler, weighting modes |
| `portfolio_returns_and_attribution.ipynb` | TWRR/MWRR, multi-period Brinson-Fachler, Carino linking |

Use [performance and benchmark](09_reporting/performance_and_benchmark.ipynb) for rolling and relative diagnostics.

## Level 4 — Financial statement modeling (`04_statement_modeling/`)

| Path | Topics |
|------|--------|
| `statement_modeling.ipynb` | `ModelBuilder`, `Evaluator`, DSL formulas, DataFrame export |
| `statement_analytics.ipynb` | Sensitivity, tornado, variance, goal-seek, dependency tracing |
| `source_to_standard.ipynb` | A borrower's parsed report to standard line items: `SourceTable`, `Taxonomy.suggest`, `SourceMapping`, coverage, credit analysis with no node map, a buyout on the latest published accounts, next-year diff |

Deep dives — `models/` (11): three-statement linked model, DCF from statement
UFCF, debt waterfall and cash sweep, LBO sources and uses, credit ratios,
covenant monitoring, IFRS 9 / CECL ECL, credit scoring and PD calibration,
normalization and adjusted EBITDA, real-estate and roll-forward templates,
comparable-company analysis.

## Level 5 — Portfolio (`05_portfolio/`)

| Path | Topics |
|------|--------|
| `portfolio_construction_and_valuation.ipynb` | Portfolio spec, valuation, aggregation, cashflow ladder |
| `portfolio_optimization.ipynb` | JSON and typed optimization specs, objectives, constraints, trade universes |
| `horizon_total_return.ipynb` | Carry plus scenario P&L composition, factor-decomposed total return |
| `historical_replay.ipynb` | Replay a portfolio through dated market snapshots; P&L and attribution |
| `liquidity_risk.ipynb` | Roll spread, Amihud illiquidity, days-to-liquidate, Bangia LVaR, Almgren-Chriss impact |
| `portfolio_risk_decomposition.ipynb` | Euler VaR/ES decomposition, risk budgeting, capital allocation, factor engines |
| `credit_factor_hierarchy.ipynb` | Credit factor levels, hierarchy assignments, period decomposition |
| `multi_asset_portfolio_at_scale.ipynb` | One mixed book of seventeen instrument types at 40, 120 and 3,000 positions (25,000 opt-in): valuation, risk metrics, attribution, scenarios |
| `json_workflows.ipynb` | The JSON route end to end: a calibration envelope, an instrument document, a portfolio spec, a scenario spec and an attribution envelope, each checked against its schema, loaded and run; what a wrong document raises |

## Level 6 — Scenarios (`06_scenarios/`)

Scenarios are a first-class layer: build market shocks once, then apply them to
markets, portfolios, reporting, or the capstone workflow.

| Path | Topics |
|------|--------|
| `scenarios_and_stress_testing.ipynb` | Templates, composition, market application, portfolio revaluation |
| `rate_scenarios.ipynb` | Rate-curve parallel, node, and composed shocks |
| `credit_scenarios.ipynb` | Credit-spread, hazard, and default-stress examples |
| `composite_stress_tests.ipynb` | Multi-factor macro and market stress packages |
| `scenario_impact_analysis.ipynb` | Impact analysis and ranking across scenario outputs |

## Level 7 — Advanced quantitative methods (`07_advanced_quant/`)

| Path | Topics |
|------|--------|
| `monte_carlo_simulation.ipynb` | Canonical Monte Carlo pricers and Black-Scholes benchmarks |
| `correlation_and_credit_models.ipynb` | Copulas, recovery models, factor models, correlated Bernoulli |
| `margin_collateral_and_xva.ipynb` | CSA specs, VM/IM, XVA, collateral analytics |
| `regulatory_capital.ipynb` | FRTB SA, SA-CCR, initial-margin methodologies |
| [Policy studies](07_advanced_quant/policy_studies.ipynb) | Pooled and panel IV, GMM, residual dependence, staggered adoption, cutoff effects and validation of saved estimates |
| [Econometric diagnostics](07_advanced_quant/econometric_diagnostics.ipynb) | Growth shocks, survey releases, forecast errors, sector demand, principal components and volatility |
| [Financial research](07_advanced_quant/finance_research.ipynb) | Simultaneous strategy tests, frozen credit hedges, signal decay and one-period VaR and ES backtesting |
| [Forecast vintages](07_advanced_quant/vintage_forecast.ipynb) | Forecast revisions, survey news and a common holdout for ARIMA, VAR and Kalman models |
| [Quarterly borrower forecasts](07_advanced_quant/quarterly_borrower.ipynb) | Replay dated filings and guidance, compare downside cash flows, and explain changes and misses for Juniper Packaging |

Deep dives:

- The [Econ notebook guide](07_advanced_quant/econ/README.md) maps all public
  operations to worked examples. Follow the borrower, investment or economic
  research path, or search for a Python function by name.
- [Pricing paths and exercise decisions](07_advanced_quant/monte_carlo/pricing_capture.ipynb)
  charts spot, variance, discounted payoffs, early exercise, utilization, dated cashflows
  and a three-step put lattice from live pricing runs.
- The other four notebooks in `monte_carlo/` cover Black-Scholes benchmarks, stochastic
  processes for equity and rates, discretization schemes (Euler, Milstein,
  exact GBM), exotic payoffs (European, Asian, American via LSMC).
- `correlation/` (4): portfolio default simulation, recovery modeling and tail
  risk, CLO tranche modeling, structural credit models (Merton equity ↔
  credit).

## Level 8 — Capstone (`08_capstone/`)

| Path | Topics |
|------|--------|
| [Credit review](08_capstone/credit_review.ipynb) | A dated borrower review from financial statements and cash conversion through a covenant test, a recovery waterfall and competing portfolio tickets |
| `end_to_end_credit_portfolio_workflow.ipynb` | The credit-track reference submission, in eight stages: market construction, pricing, risk, stress, margin, borrower credit, three-period attribution and a PM decision view, on the common book with the credit-track positions and a CLO note |
| `end_to_end_volatility_portfolio_workflow.ipynb` | The volatility-track reference submission, the same eight stages on the common book with a bond future, a variance swap and a commodity spread option |

## Level 9 — Reporting (`09_reporting/`)

Use the [chart guide](../../finstack_quant/reporting/README.md) to find the function for a result. The notebooks below pair independent panels with the underlying tables. Run the setup once, then change the axes, add a reference line or compare a different result.

| Notebook | What to inspect |
|---|---|
| [Performance and benchmark](09_reporting/performance_and_benchmark.ipynb) | Calendar returns, drawdown episodes, relative performance, factor exposure and capture |
| [Instrument and attribution](09_reporting/instrument_and_attribution.ipynb) | Valuation metrics, schedules, credit curves, bucket risk, P&L drivers and residuals |
| [Portfolio and risk](09_reporting/portfolio_and_risk.ipynb) | Holdings, allocation, tenor buckets, cashflows, VaR and ES, risk budgets, linked attribution |
| [Statements and credit](09_reporting/statements_and_credit.ipynb) | Income statement, cash flow, debt service, maturity dates and covenants |
| [DCF and scenarios](09_reporting/dcf_and_scenarios.ipynb) | Equity bridge, terminal assumptions, scenario comparison, forecast fan and variance |
| [PM decisions](09_reporting/pm_decisions.ipynb) | Position reconciliation, dated returns, stress, model risk and a six-metric decision view |

## Further chart examples

- [Derivatives and simulation](02_pricing/derivative_diagnostics.ipynb) and [structured credit](02_pricing/structured_credit_diagnostics.ipynb)
- [Curves and panel features](03_analytics/curves_and_features.ipynb)
- [Credit losses, recovery and capital](04_statement_modeling/capital_diagnostics.ipynb)
- [Econometrics](07_advanced_quant/econometric_diagnostics.ipynb) and [margin, XVA and regulatory risk](07_advanced_quant/margin_and_exposure.ipynb)

## Related

- [`../README.md`](../README.md) — the rest of `examples/`: standalone scripts
  and their output files
- [`../../README.md`](../../README.md) — `finstack-quant-py` package overview,
  namespaces, and conventions
- [`../../DOCS_STYLE.md`](../../DOCS_STYLE.md) — docstring and stub standards
