# finstack-quant-py notebook examples

Layered Jupyter notebooks covering the `finstack_quant` Python API, from core
types through pricing, analytics, statement modeling, portfolio and scenario
workflows, advanced quant methods, and reporting. `mise run python-examples` runs every one of them and fails on
an error, a warning or `stderr` output. The notebooks show results; they do not
check them.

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

## Reading order

[`index.toml`](index.toml) lists every notebook once, by level and in reading
order. Two tiers:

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
deliberately outside the public `finstack_quant` API. It is being removed: new cells build what
they need from the library.

| Module | What notebooks load from it |
|--------|-----------------------------|
| `_shared.analyst_book` | The staged book and market of the core lessons: `instruments(stage)`, `build_book(stage)`, `build_market(stage, as_of)`, `ois_quotes()`, `calibration_envelope(stage, as_of)`, `single_name_calibration_envelope(as_of)`, `expected_metrics(stage)` |
| `_shared.analyst_tracks` | The credit and volatility tracks: `build_book`, `build_market`, `build_structured_market`, the track contracts (`credit_extension`, `vol_extension`, `complex_bond`, `clo_deal`, `clo_bbb_holding`) and inputs (`credit_index_inputs`, `structured_index_inputs`, `credit_calibration_envelope`, `futures_inputs`, `variance_inputs`, `commodity_inputs`, `ohlc_observations`) |
| `_shared.analyst_history` | The dated history: `history_quotes`, `history_events`, `history_market`, `history_spec`, `performance_history`, `risk_panel` |
| `_shared.analyst_liquidity` | `liquidity_panel()`, `position_factor_panel()` |
| `_shared.borrower_model` | `borrower_model()`, `borrower_vintage(vintage)`, `borrower_data()`, built on the quarterly P&L of `_shared.synthetic` |
| `_shared.instrument_fixtures` | Seventeen typed instrument factories and `INSTRUMENT_FACTORIES`; no notebook reads them |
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

Each notebook is published as a page with its results, so its cells are formatted
and held to a short style. Write inline maths as `$...$` and amounts as `USD 1m`:
a dollar sign starts maths. `mise run python-fmt` formats every code cell and sorts
its imports under [`ruff.toml`](ruff.toml); `mise run python-lint` checks them.

`finstack-quant-py/tests/test_notebook_style.py` adds the rules a formatter
cannot apply:

| Rule | What it asks |
|------|--------------|
| `layout` | A paragraph (lines with no blank line between them) holds at most 8 top-level statements. Put a blank line between the steps of a cell: inputs, build, compute, check, show. Imports are not counted. |
| `shared-read` | A cell uses nothing from `_shared`, so it runs from the installed library alone. |
| `no-check` | No `assert`, `np.testing`, `pd.testing` or `raise AssertionError`: show the result, and put a check on it in the test suite. |
| `maths` | Inline maths is `$...$`. JupyterLab shows the backslash form as plain text. |
| `input-file` | No file in a `data` folder beside the notebooks: type the input into the cell. |
| `exec` | No `exec(...)` of another notebook's code: call the library, or build the object in the cell. |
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

## Level 1 — Foundations (`01_foundations/`)

| Path | Topics |
|------|--------|
| `core_types_and_money.ipynb` | `Money`, `Currency`, `Rate`, `Bps`, FX conversion, rounding, `CreditRating` |
| `dates_calendars_schedules.ipynb` | Day counts, `Tenor`, `adjust`, `Schedule`, fiscal periods |
| `market_data_and_curves.ipynb` | Discount, forward, hazard and price curves in one `MarketContext`, and a bond priced on it |
| `market_bootstrap_tour.ipynb` | Fitting USD-OIS to quotes, residuals, moving and removing a quote, interpolation, SR3 futures |
| `calibration_plans.ipynb` | Saving and reloading an envelope, `dry_run`, the step dependency graph, load and fit errors |
| `math_toolkit.ipynb` | Correlated draws, statistics, the normal distribution, compensated summation |
| `registry_defaults_and_overrides.ipynb` | `FinstackConfig` sections for risk bump sizes and buckets, and rating scales |

Deep dives:

- `dates/` (3): day-count conventions, holiday calendars and business-day
  adjustment, schedules and stubs.
- `market_data/` (9): discount, forward, hazard, inflation, commodity and VIX
  curves; FX matrix; volatility surfaces; SABR smiles; dynamic term structure
  (`models.rates.dtsm`).

## Level 2 — Instrument pricing (`02_pricing/`)

| Path | Topics |
|------|--------|
| `pricing_fundamentals.ipynb` | A typed instrument and its JSON document, `MarketContext`, `ValuationResult`, model keys, metrics, result tables |
| `pricing_across_asset_classes.ipynb` | A deposit, a swap, a CDS, an equity option, an FX option and a commodity forward through one pricing call |
| `pnl_attribution.ipynb` | Decomposing daily MTM changes by risk factor |
| [Instrument metrics](02_pricing/instrument_metrics.ipynb) | Compare clean and dirty prices, carry, Greeks, two-factor repricing grids and calendar futures strips |
| [Composite risk](02_pricing/composite_risk.ipynb) | Change a bond hedge and compare net carry, theta, breakeven and the tail of the combined P&L distribution |
| [Breakeven](02_pricing/breakeven.ipynb) | Find the spread, rate, FX, NAV or discount-rate move that offsets a position's carry |
| [Option time decay and model risk](02_pricing/derivative_diagnostics.ipynb) | Reconcile cap and CDS option theta, then examine vanna and volga on a range accrual |
| [Spot and rate shock ladders](02_pricing/risk_ladders.ipynb) | Reprice an equity option and a bond across shocks and inspect P&L, delta and gamma |
| [Option trees and exercise](02_pricing/option_diagnostics.ipynb) | Trace American exercise, node values, conditional probabilities, callable bonds, FX smiles and discounted outcomes |
| [Model dynamics](02_pricing/model_dynamics.ipynb) | Follow joint Heston states, mean reversion, observation counts and early exercise along pricing paths |

Deep dives:

- `fixed_income/` (7): bonds and yield, bond risk, credit and PIK bonds,
  complex cashflows, callable bonds and OAS, inflation-linked bonds, repo and
  financing.
- `rates/` (4): swaps, caps and swaptions, exotic rates, bond futures.
- `fx_commodity/` (3): FX instruments, commodity curves, commodity options.
- `credit/` (5): credit default swaps, credit events and restructuring, credit
  index and options, term loans, revolvers.
- `structured/` (6): CLO, CLO fees and reinvestment, seasoned CLO and CMBS, ABS
  and RMBS, loan pool tranching, agency MBS.
- `equity/` (7): equity options, listed options, Fourier pricing, convertible
  bonds, equity-linked notes, variance and VIX, total return swaps.
- `private/` (1): private markets.

## Level 3 — Performance and risk analytics (`03_analytics/`)

| Path | Topics |
|------|--------|
| [Holdings to returns](03_analytics/holdings_to_returns.ipynb) | Value a book on each dated market, separate flows from performance, link TWR, Modified Dietz and the investor's XIRR |
| [Performance analytics](03_analytics/performance_analytics.ipynb) | `Performance`: returns, CAGR, volatility, Sharpe, Sortino, Calmar, drawdowns, rolling metrics, correlations |
| [Risk and factor analytics](03_analytics/risk_and_factor_analytics.ipynb) | Factor regressions and diagnostics, parametric and historical VaR and ES, horizon scaling, a VaR backtest |
| [Portfolio returns and attribution](03_analytics/portfolio_returns_and_attribution.ipynb) | Brinson allocation and selection, Carino linking, Campisi bond attribution |
| [Return contribution](03_analytics/return_contribution.ipynb) | Single-period return contribution by instrument, sector and factor, and weighting modes |
| [Factor sensitivity](03_analytics/factor_sensitivity.ipynb) | Key-rate factor sensitivities, P&L profiles and risk decomposition of a DV01-flat book |
| [Feature transforms](03_analytics/feature_transforms.ipynb) | Cross-sectional and time-series transforms on a noisy spread panel, neutralization and long-short weights |
| [Curve fitting](03_analytics/curve_fitting.ipynb) | `curve_fit`: a spline and a sector effect per rating cohort, predictions, constraints and publishing a curve |

Use [performance and benchmark](09_reporting/performance_and_benchmark.ipynb) for rolling and relative diagnostics.

## Level 4 — Financial statement modeling (`04_statement_modeling/`)

| Path | Topics |
|------|--------|
| [Statement modeling](04_statement_modeling/statement_modeling.ipynb) | `ModelBuilder`, values, forecasts and formulas, precedence, `explain_formula` |
| [Borrower model](04_statement_modeling/models/borrower_model.ipynb) | A borrower's quarterly statements, articulation, the balance corkscrew, statement checks, a vintage revision |
| [Source to standard](04_statement_modeling/source_to_standard.ipynb) | A parsed report to standard line items: `SourceTable`, `Taxonomy.suggest`, `SourceMapping`, coverage, credit inputs, next-year diff |
| [Statement analytics](04_statement_modeling/statement_analytics.ipynb) | Tornado, plan-versus-actual backtest, scenario fan, goal seek, formula checks |

Deep dives — `models/`: three-statement linked model, normalization and
adjusted EBITDA, real-estate and roll-forward templates, DCF and terminal value,
LBO sources and uses, comparable-company relative value, debt waterfall and
shortfall, credit analysis, covenant monitoring, credit scoring and PD, IFRS 9 /
CECL ECL, migration, LGD and Merton.

## Level 5 — Portfolio (`05_portfolio/`)

| Path | Topics |
|------|--------|
| [Construction and valuation](05_portfolio/portfolio_construction_and_valuation.ipynb) | A two-entity book, valuation with entity subtotals, FX direction, storing a book |
| [Risk and cashflows](05_portfolio/portfolio_risk_and_cashflows.ipynb) | A desk book's risk by position and by key, DV01 ladders, the cashflow ladder by currency |
| [Optimization](05_portfolio/portfolio_optimization.ipynb) | Linear-program weights: objectives, constraints, filters and trades |
| [Risk decomposition](05_portfolio/portfolio_risk_decomposition.ipynb) | Euler VaR and ES contributions, risk budgets, weights, a factor what-if |
| [Credit factor hierarchy](05_portfolio/credit_factor_hierarchy.ipynb) | Rating and region factors calibrated from a spread panel, one issuer's attribution |
| [Liquidity risk](05_portfolio/liquidity_risk.ipynb) | Roll spread, Amihud, Kyle, days to liquidate, liquidity VaR, Almgren–Chriss cost |
| [Portfolio liquidity](05_portfolio/portfolio_liquidity.ipynb) | Days to exit a desk book, bond LVaR on value, ranking positions for a liquidation |
| [Portfolio at scale](05_portfolio/portfolio_at_scale.ipynb) | A mixed book typed as a table: value, risk by basis, a one-day attribution, 2,000 bonds |
| [Historical replay](05_portfolio/historical_replay.ipynb) | Replay a book through dated markets: daily and cumulative P&L |
| [JSON workflows](05_portfolio/json_workflows.ipynb) | The JSON route end to end: calibration, instrument, portfolio, scenario and attribution documents |

## Level 6 — Scenarios (`06_scenarios/`)

Scenarios are a first-class layer: build market shocks once, then apply them to
markets, portfolios, reporting, or the capstone workflow.

| Path | Topics |
|------|--------|
| `scenarios_and_stress_testing.ipynb` | Templates, composition, market application, portfolio revaluation |
| `rate_scenarios.ipynb` | Rate-curve parallel, node, and composed shocks |
| `credit_scenarios.ipynb` | Credit-spread widening by quote refit, survival curves and CDS repricing |
| `composite_stress_tests.ipynb` | Compose rate, credit and FX shocks, the order rule, and the P&L of each part |
| `scenario_impact_analysis.ipynb` | Attribute a combined stress's P&L to its factors and reconcile the waterfall |
| `historical_stress.ipynb` | Replay the 2008, 2020 and 2022 templates on a mixed book: P&L by scenario, position and factor |
| `horizon_total_return.ipynb` | A bond's total return over a holding horizon: carry, rates and spread views, breakeven widening |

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

- [Derivatives and simulation](02_pricing/derivative_diagnostics.ipynb) and [CLO](02_pricing/structured/clo.ipynb)
- [Curve fitting](03_analytics/curve_fitting.ipynb) and [feature transforms](03_analytics/feature_transforms.ipynb)
- [ECL](04_statement_modeling/models/ecl_ifrs9_and_cecl.ipynb) and [debt waterfall](04_statement_modeling/models/debt_waterfall.ipynb)
- [Econometrics](07_advanced_quant/econometric_diagnostics.ipynb) and [margin, XVA and regulatory risk](07_advanced_quant/margin_and_exposure.ipynb)

## Related

- [`../README.md`](../README.md) — the rest of `examples/`: standalone scripts
  and their output files
- [`../../README.md`](../../README.md) — `finstack-quant-py` package overview,
  namespaces, and conventions
- [`../../DOCS_STYLE.md`](../../DOCS_STYLE.md) — docstring and stub standards
