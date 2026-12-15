# Reporting

Use `plots` for ad hoc notebook analysis and tear sheets for self-contained HTML exports.
This is the only public `finstack_quant.*` namespace with no Rust crate behind it:
it is pure Python, has no rustdoc, and has no WASM twin.

It is a **presentation layer only**. Every module reads values that an engine has
already computed and lays them out. Nothing here prices, aggregates, converts
currency, or derives a statistic. If a number is missing from a result, the fix is
to expose it from the Rust crate and its binding — not to compute it in a
`_section_*` helper. The exemption from crate-mirroring that lets this directory
exist is recorded in
[`../../../.agents/rules/python/code-standards.md`](../../../.agents/rules/python/code-standards.md)
and in `parity_contract.toml` under `[crates.reporting]`.

## Notebook plots

Install the `plots` extra for Matplotlib or `notebooks` for Matplotlib and Jupyter.
Importing `finstack_quant.reporting` loads neither Matplotlib nor the Rust extension.
Each function draws on one panel and returns it. Passing `ax=` keeps the caller's
figure, existing artists and custom titles. Omitting it creates a new figure.
The functions never call `show` or change global plotting settings.

```python
import matplotlib.pyplot as plt
from finstack_quant.reporting import plots

# perf is an analytics.Performance with Fund and Market columns
fig, (top, bottom) = plt.subplots(2, 1, sharex=True, layout="constrained")
plots.cumulative_returns(perf, tickers=["Fund", "Market"], ax=top)
plots.drawdown(perf, ticker="Fund", ax=bottom)
bottom.axhline(-0.10, color="gray", linestyle=":")
plt.show()
```

The axes use native decimal returns. A line at −0.10 therefore appears at −10%.
For a heatmap, use `fig.colorbar(ax.images[0], ax=ax)` to add a scale to your layout.
Hover and zoom depend on the notebook's Matplotlib backend.

| Result or input | Charts in `plots` |
|---|---|
| `Performance`, `CorrelationResult` | `cumulative_returns`, `drawdown`, `return_distribution`, `correlation_heatmap` |
| Position risk decomposition and stress attribution | `risk_contributions`, `stress_heatmap` |
| Discount curve and calibration report | `yield_curve`, `discount_factors`, `calibration_residuals` |
| Volatility surface | `volatility_smile`, `volatility_surface` |
| Priced instrument, cashflows, equity option, hazard curve and P&L attribution | `key_rate_dv01`, `cashflow_ladder`, `expiry_payoff`, `survival_curve`, `pnl_waterfall` |
| Linear, rolling, correlogram and difference-in-differences fits | `coefficients`, `residuals`, `influence`, `rolling_coefficient`, `correlogram`, `event_study` |
| Signal and spread studies | `information_coefficient`, `signal_decay`, `quantile_returns`, `spread_history`, `spread_zscore` |
| Risk replay, GARCH and Markov fits | `var_backtest`, `conditional_variance`, `regime_probability` |
| Principal components | `pca_scree`, `pca_loadings` |

The [diagnostics notebook](../../examples/notebooks/03_analytics/diagnostic_plots.ipynb)
walks through calibration, pricing and a simulated fund shock. The
[financial research notebook](../../examples/notebooks/07_advanced_quant/finance_research.ipynb)
shows the effect of delaying a trade and freezing a spread hedge.

### Reading the charts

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

### HTML exports

For option payoff analysis, use `plots.expiry_payoff(option)`. The HTML
instrument sheet no longer accepts a `payoff` section. The portfolio risk
sheet keeps the full contribution tables. Use `plots.risk_contributions(decomposition)`
to compare position-level VaR and ES in one panel.

## Layout

| File | Role |
|------|------|
| `__init__.py` | Public exports include `plots`, ten `*_tearsheet` functions, `Theme`, `INSTITUTIONAL`, `TearSheet`, `Section`, `KPI`, and `data_table` |
| `plots/` | Notebook charts grouped by domain with shared axes, scales and interval markers |
| `theme.py` | `Theme` (frozen dataclass of design tokens) and `Theme.to_css(scope)`; the `INSTITUTIONAL` house style instance |
| `document.py` | Composition layer: `TearSheet`, `Section`, `KPI`, the scope constant `_SCOPE = "fq-ts"`, the tooltip `<script>`, and `_resolve_sections` |
| `format.py` | Display formatters: `pct`, `ratio`, `money`, `sign_class`, `fmt_date`; the internal `_escape_html`, `_missing`, `_dates_of` |
| `charts.py` | Hand-built inline-SVG primitives: `line_chart`, `bar_chart`, `waterfall_chart`, `tornado_chart`, `fan_chart`, `cashflow_ladder`, plus `rgba`, `nice_ticks`, `color_scale` |
| `tables.py` | HTML table primitives: `kv_table`, `data_table`, `heatmap`, `scroll` |
| `statements_common.py` | Shared statement-result access: `StatementView`, `parse_statement`, `json_or_dict`, `pl_matrix_table`, `variance_table`, and the reusable `_section_variance` |
| `performance.py` | `performance_tearsheet` — cumulative, stats, drawdown, rolling, monthly heatmap, drawdown episodes |
| `benchmark.py` | `benchmark_tearsheet` — alpha/beta, capture, rolling greeks, relative series, optional multi-factor block |
| `attribution.py` | `attribution_tearsheet` — single-instrument T0→T1 P&L waterfall plus factor / carry / credit detail |
| `instrument.py` | `instrument_tearsheet` — definition terms, analytics, key-rate buckets, cashflows, schedule and survival |
| `portfolio.py` | `portfolio_tearsheet` — holdings, exposure, sensitivities, tenor buckets, cashflow ladder |
| `portfolio_risk.py` | `portfolio_risk_tearsheet` — Euler VaR/ES contributions and risk budget |
| `statement.py` | `statement_tearsheet` — P&L summary, trend, margins, variance |
| `credit.py` | `credit_tearsheet` — leverage/coverage trend, per-instrument coverage, covenant compliance, EBITDA build |
| `dcf.py` | `dcf_tearsheet` — EV→equity bridge, UFCF projection, sensitivity tornado, forecast summary |
| `scenario.py` | `scenario_tearsheet` — driver tornado, scenario comparison, Monte-Carlo percentile fan, variance vs baseline |

There are no `.pyi` stubs here. The `.py` files *are* the IntelliSense surface, so
they are held to the same docstring bar as the stubs elsewhere in the package (see
[`../../DOCS_STYLE.md`](../../DOCS_STYLE.md)).

## Public API vs internal

The package exports the following names through `__all__`.

```
INSTITUTIONAL  KPI  Section  TearSheet  Theme  data_table  plots
attribution_tearsheet  benchmark_tearsheet  credit_tearsheet  dcf_tearsheet
instrument_tearsheet   performance_tearsheet  portfolio_risk_tearsheet
portfolio_tearsheet    scenario_tearsheet     statement_tearsheet
```

The topology and ledger tests check the package and plot names against
`[crates.reporting]` and `[crates.reporting.module_symbols.plots]` in
[`../../parity_contract.toml`](../../parity_contract.toml). Adding a public name
without updating the contract fails the suite, and so does the reverse.

Everything else is a shared primitive for building tear sheets. `charts`, `tables`,
`format`, `document`, and `statements_common` each declare a module `__all__` and
are importable by their full path, but aside from `TearSheet`, `Section`, `KPI`,
and `data_table` they are not re-exported from the package
and are not covered by the parity contract — treat them as internal to this
directory. Names prefixed with `_` (`_escape_html`, `_resolve_sections`,
`_section_variance`, every `_section_*` builder) are private even within it.

`ALL_SECTIONS` is defined per tear-sheet module and is deliberately *not* in the
package `__all__`; import it as
`from finstack_quant.reporting.performance import ALL_SECTIONS` when you need the
valid section names.

## The tear-sheet contract

Every `*_tearsheet` returns a `TearSheet` and takes the same keyword-only tail:

| Keyword | Meaning |
|---------|---------|
| `sections` | Subset of that module's `ALL_SECTIONS`, in the order given. `None` renders all. An unknown name raises `ValueError` via `_resolve_sections` |
| `title`, `subtitle` | Heading overrides; `None` derives from the payload |
| `theme` | A `Theme`; defaults to `INSTITUTIONAL`. Build variants with `dataclasses.replace` |
| `generated` | The stamped generation date. Pass a fixed `datetime.date` for reproducible output; omit it and no stamp is rendered |

Positional inputs differ by sheet, and `scenario_tearsheet` has none — it is
entirely keyword-driven. Several accept either a typed binding object or its
canonical dict payload (normalized through `statements_common.json_or_dict` or
`parse_statement`); JSON text is loaded first with the class's `from_json` or
`json.loads`. Three do not:
`performance_tearsheet` and `benchmark_tearsheet` need a live
`analytics.Performance`, and `instrument_tearsheet` raises `TypeError` on a `str`
or `dict` rather than re-parsing a `ValuationResult`.

`TearSheet` renders three ways:

- `_repr_html_()` — scoped fragment for inline Jupyter display
- `to_html()` — standalone `<!DOCTYPE html>` document
- `save(path)` — writes `to_html()` as UTF-8

## Conventions a contributor must honor

- **No financial logic.** Sign flips for display direction (the DCF bridge's net-debt
  step), `x * 100.0` (or `x * 10000.0` for bp) to move a decimal the engine labelled
  as such into display units, magnitude sort keys for rows the engine returns
  unordered, and top-N selection are the whole permitted set. An engine-ordered
  result (the Rust tornado ranking) keeps its order. Each module's docstring states
  which of these it uses; keep that note accurate.
- **Units come from Rust.** A metric's unit family is read from the result
  (`ValuationResult.metric_units()`), never from a Python table; only display labels
  live here. Shares and rolling windows are likewise read from Rust
  (`PnlAttribution.pct_of_total`, `PeriodKind.annualization_factor`).
- **Provenance is read, never asserted.** A numeric-mode header line comes from the
  result's own stamp (`ValuationResult` meta); a sheet whose input carries no
  stamp prints none.
- **Typed results are inputs.** Every result argument is normalised through
  `statements_common.json_or_dict` (typed → `to_json()`), so a typed Rust result
  renders exactly like its dict form; an unsupported type raises `TypeError`
  rather than silently dropping its section.
- **Units at the boundary.** `format.pct` takes a value *already in percentage
  points* — `13.2` renders `13.2%`. Engine metrics that arrive as decimals are scaled
  by the caller at the call site, not inside `pct`. `charts.line_chart(..., y_pct=True)`
  only appends `%` to tick labels; it does not scale.
- **Missing renders as `·`.** `format._missing` catches `None`, non-finite
  floats/`Decimal`s (`NaN`, `±inf`), and pandas `NA`/`NaT`, and every formatter
  and table cell returns the `·` placeholder rather than `nan` or `inf`. Charts
  skip missing points instead of plotting zero.
- **Escape everything.** Text into HTML goes through `format._escape_html`; text into
  SVG attributes or `<title>` goes through `charts._xml_attr` (built on `html.escape`).
- **Determinism.** No wall clock, no RNG, no locale-dependent formatting anywhere in
  this directory — `generated` is the only date and the caller supplies it. The CSS
  scope class is the fixed constant `fq-ts`. Three tear sheets are pinned
  byte-for-byte against goldens, so any rendering change is a golden change.
- **HTML stays dependency-free.** The internal SVG helpers in `charts.py` use
  `viewBox` (`_W = 620`) with `width:100%; height:auto`. Keep Matplotlib imports
  inside the optional notebook plotting functions.
- **HTML tables use duck typing.** The tear sheets consume whatever
  `.to_pandas()` returned from the compiled bindings via `.index`, `.columns`,
  `.iloc`, `.tolist()` (and `Section.from_dataframe` / `credit_tearsheet` also
  accept `ArrowTable`, `polars.DataFrame`, or `pyarrow.Table`). This lets
  `format._dates_of` accept both a `DatetimeIndex` and a plain list. Notebook
  plots can use NumPy for array layout and missing points.
- **Compiled imports are deferred.** Importing `finstack_quant.reporting` leaves
  the Rust extension unloaded. Report builders import compiled types and
  helpers when they need to parse a typed payload or render its results.

## Adding a tear sheet

1. New module `finstack_quant/reporting/<name>.py` with `ALL_SECTIONS`, private
   `_section_*` builders returning `Section | None`, and one public
   `<name>_tearsheet(...) -> TearSheet` carrying the keyword tail above.
2. Route section selection through `document._resolve_sections` so unknown names
   raise consistently.
3. Import and re-export it from `__init__.py`, and add the name to `__all__`
   (sorted; ruff `RUF022` enforces the ordering).
4. Add the same name to `[crates.reporting].public` and the reporting parity ledger in
   `parity_contract.toml`.
5. Write NumPy-style docstrings with `Parameters` / `Returns` / `Raises` /
   `Examples` on every public callable — `scripts/check_python_api_input_docs.py`
   scans this directory and `mise run python-test --doctest` *executes* the examples.
6. Add `tests/test_reporting_<name>.py`.

## Tests

The `test_plots_*.py` tests check chart data against engine results and verify
that callers can reuse their own axes. Tear-sheet tests live alongside them in
[`../../tests/`](../../tests/README.md), one `test_reporting_<module>.py` per
module here — `theme`, `format`, `document`, `tables`, `charts`,
`statements_common`, and the ten tear sheets.
(`test_reporting_periodic_returns.py` is misnamed: it covers
`analytics.Performance.periodic_returns`, not this directory.)

`tests/data/{performance,attribution,instrument_bond}_tearsheet_golden.html` are
byte-exact renders from RNG-free, clock-free inputs with a pinned `generated` date.
There is no `--update-goldens` flag; regenerate by capturing what the test computes
and writing it back.

```bash
mise run python-build                                   # required: tests hit the extension
uv run --no-sync pytest finstack-quant-py/tests -k 'reporting or test_plots' -q
mise run python-lint                                    # ruff + the API-doc checkers
mise run python-test --doctest                          # executes the docstring examples
```

## Related

- [`../../README.md`](../../README.md) — the `finstack-quant-py` package
- [`../../tests/README.md`](../../tests/README.md) — suite layout and golden policy
- [`../../DOCS_STYLE.md`](../../DOCS_STYLE.md) — docstring requirements
- [`../../src/bindings/README.md`](../../src/bindings/README.md) — the PyO3 layer
  that produces every result this directory renders
