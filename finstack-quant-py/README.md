# finstack-quant-py

`finstack-quant-py` is the PyO3 crate that builds the Python package
`finstack_quant`: thin wrappers over the Rust Finstack Quant workspace. All
pricing, analytics, and modeling logic lives in Rust; the bindings only
translate types, map errors, and hand results back as typed Python objects.

## Where this sits

The crate depends on the domain crates plus the umbrella crate
`finstack-quant` (for `finstack_quant::schema`) and the supporting crate
`finstack-quant-arrow` (for `core.table`). Nothing in the Rust workspace
depends on the bindings. Build artifacts land as a single compiled extension
module, `finstack_quant.finstack_quant`, which registers each compiled domain
under its public `finstack_quant.*` import path.

`pyproject.toml` at the repository root is the maturin project file. It sets
`module-name` to `finstack_quant.finstack_quant`, `python-source` to
`finstack-quant-py`, and builds with the `extension-module` feature. Requires
Python 3.12+.

## Namespaces

`import finstack_quant` installs a lazy importer. The first compiled domain
import or `__version__` access loads the extension and registers its domains.
`finstack_quant.reporting` is importable before the extension loads.

| Python namespace | Rust crate |
|------------------|------------|
| `finstack_quant.analytics` | `finstack-quant-analytics` |
| `finstack_quant.attribution` | `finstack-quant-attribution` |
| `finstack_quant.calibration` | `finstack-quant-calibration` |
| `finstack_quant.cashflows` | `finstack-quant-cashflows` |
| `finstack_quant.core` | `finstack-quant-core` |
| `finstack_quant.covenants` | `finstack-quant-covenants` |
| `finstack_quant.curve_fit` | `finstack-quant-curve_fit` |
| `finstack_quant.econ` | `finstack-quant-econ` |
| `finstack_quant.features` | `finstack-quant-features` |
| `finstack_quant.margin` | `finstack-quant-margin` |
| `finstack_quant.models` (including `.factor`) | `finstack-quant-models`, `finstack-quant-factor` |
| `finstack_quant.portfolio` | `finstack-quant-portfolio` |
| `finstack_quant.scenarios` | `finstack-quant-scenarios` |
| `finstack_quant.statements` | `finstack-quant-statements` |
| `finstack_quant.statements_analytics` | `finstack-quant-statements-analytics` |
| `finstack_quant.valuations` | `finstack-quant-valuations` |

Two more names are exported from the package root and are not domain crates:

- `finstack_quant.schema` — a compiled submodule bound from the umbrella
  crate's own `schema` module. `index()`, `get(selector, profile=...)`,
  `validate(selector, payload)`, `domains()`. It merges the per-domain registries
  (`domains()` lists the ten that publish schemas) into one domain-labelled
  index, so a caller does not have to hard-code the domain list.
- `finstack_quant.reporting` — a **pure-Python** presentation layer for notebook charts and styled pandas tables. It is explicitly
  exempt from crate mirroring and has no WASM twin.

`finstack_quant.__version__` mirrors the workspace version. It is also lazy;
reading it is what first loads the compiled extension. Record it next to
results so a notebook stays reproducible.

### Nested namespaces

Domains that mirror a nested Rust module tree expose it as nested packages:

- `finstack_quant.core.{config, currency, dates, market_data, math,
  money, rating_scales, schema, table, types}`, with
  `core.market_data.{arbitrage, context, curves, fx, scalars}`,
  and `core.math.{linalg, special_functions, stats,
  summation}`.
- `finstack_quant.models.{credit, correlation, factor, liquidity, monte_carlo,
  rates, volatility}`, with `models.credit.{scoring, pd, lgd, migration,
  entity_recovery, liability_management,
  lme_recovery}` and `models.rates.dtsm`.
- `finstack_quant.valuations.{instruments, composite,
  market, envelope, schema}`.
- `finstack_quant.cashflows.{accrual, aggregation, builder, primitives,
  schema}`.
- `finstack_quant.models.factor.{credit, risk, schema}`.

Each of the ten schema-publishing registry domains also has a Python schema
namespace. The factor registry lives at `finstack_quant.models.factor.schema`;
the others use the corresponding domain's `.schema` module.
`finstack_quant.schema` is the merged view over all ten.

## Build and install

From the repository root:

```bash
mise run python-sync              # uv sync --group dev
mise run python-build             # uv run maturin develop  (dev profile)
mise run python-build -- --release
```

`python-sync` still installs the union `dev` group (the default). Split
groups are available when you want a slimmer environment:

```bash
uv sync --group test              # pytest, hypothesis, jsonschema
uv sync --group lint              # ruff, ty, bandit, pre-commit
uv sync --group goldens           # QuantLib, for golden regeneration only
uv sync --group notebooks         # IPython / Jupyter / Matplotlib
uv sync --group arrow             # pyarrow / polars interchange tests
```

Pip extras mirror the same sets: `pip install .[test]`, `.[goldens]`,
`.[notebooks]`, `.[arrow]`, `.[lint]`, `.[build]`. In an existing notebook kernel,
use `.[plots]` for Matplotlib charts or `.[tables]` for [styled pandas DataFrames](finstack_quant/reporting/README.md#styled-dataframes).

The dev profile compiles fast and runs slowly; use `--release` for large
portfolios, Monte Carlo work, and batch notebook runs. `mise run wheel-local`
builds a release wheel for the current interpreter into `target/wheels`;
`mise run wheel-all` does the same for every locally discoverable interpreter.

The Python test tasks rebuild the extension with the dev profile first, so
`mise run python-test` is safe to run directly after a Rust change.

## Notebook plots

Start with [instrument diagnostics](finstack_quant/reporting/README.md#instrument-diagnostics)
for cashflows, valuation metrics, option trees and model paths. The
[coverage table](finstack_quant/reporting/INSTRUMENTS.md) distinguishes priced
cashflows from net schedules for each reference instrument.

A curve, a volatility surface, a performance history or a valuation draws
itself. `curve.plot()` is its main chart. Press Tab after `curve.plot.` for the others.

```python
from datetime import date

import matplotlib.pyplot as plt

from finstack_quant.core.market_data import DiscountCurve

curve = DiscountCurve(
    "USD-OIS",
    date(2025, 1, 15),
    [(0.0, 1.0), (1.0, 0.958), (2.0, 0.921), (5.0, 0.818), (10.0, 0.655)],
    day_count="act_365f",
    interp="monotone_convex",
    extrapolation="extend",
)

fig, (left, right) = plt.subplots(1, 2, figsize=(11, 4), layout="constrained")
curve.plot(ax=left)
curve.plot.discount_factors(ax=right)
plt.show()
```

Single-panel charts return a Matplotlib Axes. Omit `ax` to get a new figure, or
pass a panel to build your own layout. Keep working with the returned axes
to add reference lines, annotations or another series. An Econ exhibit
returns its complete figure by default.

Compare independent results with `reporting.plots`. For repricing, use
`reporting.PriceProfile.sweep(levels, reprice)` and draw the resulting profile. The
[chart index](finstack_quant/reporting/README.md#chart-index) lists every chart of
both kinds with an example notebook.

```python
import matplotlib.pyplot as plt

from finstack_quant import econ

fit = econ.linear(
    [[-2], [-1], [0], [1], [2]],
    [0, 0, 2, 3, 5],
    {"names": ["market"], "intercept": True, "covariance": "hc1", "level": 0.95},
)
fig, (left, right) = plt.subplots(1, 2, figsize=(11, 4), layout="constrained")
fit.plot(ax=left)
fit.plot.influence(ax=right)
plt.show()
```

For linear, logistic, Huber and quantile regressions, `fit.to_pandas()`
gives a labelled coefficient table. Use a DataFrame to keep the case names
when predicting. For example:

```python
import pandas as pd

from finstack_quant import econ
from finstack_quant.reporting import tables

fit = econ.linear(
    [[-2], [-1], [0], [1], [2]],
    [0, 0, 2, 3, 5],
    {"names": ["market"], "intercept": True, "covariance": "hc1", "level": 0.95},
)
cases = pd.DataFrame({"market": [-1.5, 0.5]}, index=["Stress", "Base"])
tables.show(tables.predictions(fit, cases))
```

The [econometrics guide](examples/notebooks/08_econometrics/README.md)
groups worked examples by role and lists the functions each one calls.
Financial analysts can [compare cash-flow forecasts](examples/notebooks/08_econometrics/financial_analysts/forecast_selection.ipynb).
Credit analysts can [estimate default risk](examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb).
Run [performance analytics](examples/notebooks/03_analytics/performance_analytics.ipynb)
and [risk and factor analytics](examples/notebooks/03_analytics/risk_and_factor_analytics.ipynb)
for performance, regression and risk examples.
Use [selection and rotation](examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb)
for signal decay and [changing exposures](examples/notebooks/08_econometrics/risk_analysts/changing_exposures.ipynb)
for historical and GARCH risk forecasts.

## Quick start

```python
from datetime import date

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import BusinessDayConvention, HolidayCalendar, adjust
from finstack_quant.core.money import Money

usd = Currency("USD")
amount = Money(1_000_000, usd)

settle = adjust(
    date(2025, 1, 4),
    BusinessDayConvention.FOLLOWING,
    HolidayCalendar("usny"),
)

print(amount.format_with())  # 'USD 1000000.00'
print(settle)  # 2025-01-06
```

Pricing an instrument against a market context:

```python
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import Bond, price_instrument

as_of = "2024-01-01"
bond = (
    Bond
    .builder()
    .id("B")
    .notional(Money(1000, "USD"))
    .issue_date(as_of)
    .maturity("2026-01-01")
    .cashflow_spec({
        "fixed": {
            "coupon_type": "cash",
            "rate": "0.05",
            "schedule": {
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "modified_following",
                "calendar_id": "usny",
                "stub": "none",
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": False,
            },
        }
    })
    .quote_compounding("semi_annual")
    .settlement_convention({"settlement_days": 1})
    .discount_curve_id("USD-OIS")
    .build()
)
market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))

result = price_instrument(bond, market, as_of, metrics=["dv01"])
print(result.instrument_id, round(result.price, 2), result.currency)  # B 1018.05 USD
frame = result.to_pandas()
```

## Input forms

A `str` argument is a value: a label (`"USD"`, `"act_365f"`), a date
(`"2025-01-15"`), a tenor, an id. It is never read as a JSON document. JSON
text enters through a named loader, and the loaded value is what a function
takes:

| You hold | Pass |
|----------|------|
| JSON text of a class (`MarketContext`, `ScenarioSpec`, `FinancialModelSpec`, a result, …) | `T.from_json(text)` |
| JSON text of a portfolio spec | `Portfolio.from_json(text)` |
| JSON text of an instrument envelope | the typed instrument (`Bond.from_json(text)`) or the envelope `dict` (`json.loads(text)`) |
| JSON text of a parameter that takes a `dict` (a nested spec on a builder, a `CalibrationStep` `params` object, …) | `json.loads(text)` |

A string passed where a typed object is expected raises `TypeError`. The
functions whose subject is the text itself keep it: `from_json`
and the validators (`validate_*`). `scripts/checks/check_python_input_forms.py` and
`tests/test_json_text_inputs.py` enforce the rule.

## Result-return contract

Computation entry points return **typed results**, never JSON strings. The
contract, pinned by `tests/parity/test_return_shapes.py` and mirrored by
`finstack-quant-wasm/tests/wasm/return_shapes.rs`:

| Shape | Meaning |
|-------|---------|
| `wrapper` | A typed `Py*` class (`ValuationResult`, `PeriodStats`, …) |
| `frame` | `pandas.DataFrame` / `polars.DataFrame` / `ArrowTable` |
| `series` | `LabeledSeries` |
| `json` | A JSON `str` — legal **only** on a `*_json`-suffixed wire surface, and every such surface must have a typed twin |
| `scalar` / `list` / `dict` | Plain Python values |

The text of a result comes from `to_json()`. A `*_json` name exists only
where `scripts/checks/check_python_input_forms.py` lists it with its reason (the
validators and a few members). The check fails on any other.

Every result wrapper carries:

- typed getters for its headline fields (a class whose only accessor is
  `to_json` is rejected),
- `to_json()` and `from_json(...)`, where `from_json` is a `@staticmethod`,
- `__reduce__` via that same JSON path, so results pickle and therefore survive
  `multiprocessing` / `joblib` / `dask` fan-out,
- `to_arrow()`, `to_pandas()`, `to_polars()`, and `to_pyarrow()` where the result
  is tabular (backed by Apache Arrow and implementing `__arrow_c_stream__` /
  `__arrow_c_schema__`), plus `to_series()` returning a `LabeledSeries` for
  1-D labeled vectors. Orientation is a parameter (`to_pandas(orient=...)`),
  not a separate method name.

Non-finite metrics (`+inf` profit factor, `NaN` placeholders) round-trip
through JSON and pickle intact; `serde_json`'s null-for-non-finite behavior is
handled inside the bindings.

## Conventions that bite

### Decimal vs float

Per [`INVARIANTS.md`](../INVARIANTS.md) §1, `Money` stores a Rust `Decimal`
plus a `Currency`. Python construction accepts `decimal.Decimal`, `float`, or
`int`. `Decimal` inputs keep full precision; `float`/`int` inputs are limited
to what the float held. `amount_decimal` is the lossless view; `amount` is the
interoperable `float` view.

```python
from decimal import Decimal
from finstack_quant.core.money import Money

m = Money.from_decimal(Decimal("123.4500000000000000001"), "USD")
m.amount_decimal  # Decimal('123.4500000000000000001')
m.amount  # 123.45000000000002
```

Curves, rates, vols, correlations, greeks, and Monte Carlo paths are `f64` on
both sides of the boundary.

### Currency safety

There is no implicit cross-currency arithmetic anywhere, including in the
bindings. Cross-currency work goes through an explicit FX provider or matrix,
and the applied policy is stamped into the result envelope.

### Rate units

Rates are decimals (`Rate(0.05)` is 5%). Basis-point inputs are named with a
`_bp` / `Bps` suffix and are never mixed into a plain rate argument. Curve IDs
(`"USD-OIS"`) are required by name in `MarketContext`; a missing ID raises
rather than falling back.

### Builders mutate in place and return `self`

Python builders match Rust's fluent chaining by returning the same instance
from every setter — they are not copy-on-write unless the method is explicitly
named `with_*`.

```python
from datetime import date
from finstack_quant.core.dates import GridMode, Schedule, StubKind

schedule = (
    Schedule
    .builder(date(2025, 1, 15), date(2030, 1, 15))
    .frequency("3M")
    .stub_rule(StubKind.SHORT_FRONT)
    .grid(GridMode.NATURAL)
    .unadjusted()
    .build()
)
```

### Errors

Fallible bindings raise through `src/errors.rs`. Every Rust error reports its
own kind, and the exception class follows it: a missing id, node, entity or
market datum raises `KeyError`, invalid input raises `ValueError`, and a failed
computation (a dependency cycle, a solver that does not converge) raises
`RuntimeError`. The WASM bindings report the same kind as `error.kind`. The
Rust error chain is preserved in the message. Named exceptions inherit
`FinstackError`, which inherits `ValueError`. Calibration envelope failures
raise `CalibrationEnvelopeError` with the execution category and diagnostics.

| Exception | Module | Base |
|-----------|--------|------|
| `FinstackError` | `finstack_quant.core` | `ValueError` |
| `AnalyticsError` | `finstack_quant.analytics` | `FinstackError` |
| `CholeskyError` | `finstack_quant.core.math.linalg` | `FinstackError` |
| `PortfolioError` | `finstack_quant.portfolio` | `FinstackError` |
| `ContractValidationError` | `finstack_quant.portfolio` | `FinstackError` |
| `ContractLimitExceededError` | `finstack_quant.portfolio` | `ContractValidationError` |
| `MalformedContractSchemaError` | `finstack_quant.portfolio` | `ContractValidationError` |
| `MissingContractVersionError` | `finstack_quant.portfolio` | `ContractValidationError` |
| `UnsupportedContractVersionError` | `finstack_quant.portfolio` | `ContractValidationError` |
| `CalibrationEnvelopeError` | `finstack_quant.calibration` | `FinstackError` |

### Determinism and the GIL

Stochastic APIs take an explicit seed; none of them read a thread-local RNG.
The reproducibility tier is per-API and is documented on the Rust side — see
[`INVARIANTS.md`](../INVARIANTS.md) §2, which distinguishes bit-reproducible
(identical bits across serial/parallel modes and thread counts) from
seed-reproducible and statistically reproducible. Do not assume the strongest
tier without checking the API's own docs.

CPU-heavy entry points release the GIL inside Rust, so they parallelize under
`concurrent.futures` threads; `tests/test_portfolio_gil_release.py` pins that
for the portfolio surface.

### Serde strictness

Input and configuration structs carry `#[serde(deny_unknown_fields)]`, so a
payload with a typo'd key fails loudly rather than silently dropping the
field — the same behavior as the Rust surface. See
[`docs/SERDE_STABILITY.md`](../docs/SERDE_STABILITY.md).

## Naming and parity

Rust is the source of truth for topology and naming: the binding module tree
under `src/bindings/` mirrors the Rust umbrella crate, and Python names match
Rust names character for character (`sharpe` stays `sharpe`, `Date` stays
`Date`). No convenience re-exports at `finstack_quant.*`, no legacy aliases. If
a symbol seems missing from the stubs, search the Rust crate — the name is
almost always identical.

`parity_contract.toml` (in this directory) is the authoritative Rust↔Python↔WASM
map. It records per-crate module status (`exists` / `flattened` / `missing`,
each `missing` entry with a reason), symbol-level pins, the exact top-level
names the compiled stub may declare, and the WASM namespace subsets. Three
documented deviations from strict crate mirroring live there:

- `finstack_quant.models.correlation` is a **merged** namespace. Most of it
  mirrors `finstack_quant_models::correlation` (copulas, `CreditExposure`,
  portfolio-loss simulation); the shared correlation-matrix helpers
  (`validate_correlation_matrix`, `nearest_correlation`, and
  `cholesky_psd`) are owned by
  `finstack_quant_core::math::linalg` and the joint-probability helpers by
  `finstack_quant_core::math::probability`; the bindings call core directly.
  `nearest_correlation` uses the same canonical name in Rust and Python (WASM:
  `nearestCorrelation`).
- `reporting` is pure Python with no Rust crate and no WASM parity.
- `core.table` is a binding-level host-interop surface backed by
  `finstack-quant-arrow`, which the umbrella crate does not re-export. It has no
  WASM twin because arrow-rs is not built for wasm32.

When you add or rename anything in the parity-tested surface, update
`parity_contract.toml` in the same change.

See [`.agents/rules/python/code-standards.md`](../.agents/rules/python/code-standards.md)
for the binding-authoring rules (registration pattern, `__all__` handling, type
wrapping, error mapping).

## Type discovery

`.pyi` stubs live beside the shim packages under `finstack_quant/` and are the
primary IntelliSense surface; `py.typed` marks the package as typed. Runtime
`help()` text comes from the PyO3 `///` comments in `src/bindings/`.

| Area | Module | Entry points |
|------|--------|--------------|
| Money / currency | `core.money`, `core.currency` | `Money`, `Currency` |
| Rates and ratings | `core.types` | `Rate`, `Bps`, `CreditRating` |
| Dates | `core.dates` | `Tenor`, `DayCount`, `PeriodId`, `Schedule`, `ScheduleBuilder`, `HolidayCalendar`, `BusinessDayConvention`, `StubKind`, `adjust` |
| Config | `core.config` | `FinstackConfig`, `RoundingMode` |
| Curves / context | `core.market_data` | `DiscountCurve`, `ForwardCurve`, `HazardCurve`, `FxMatrix`, `ScalarTimeSeries`, `MarketContext` |
| Credit models | `models.credit` | Structural-credit models, rating factor tables, and nested `scoring`, `pd`, `lgd`, `migration`, `entity_recovery`, `lme_recovery`, and `liability_management` modules |
| Arrow interchange | `core.table` | `ArrowTable` and `LabeledSeries`. Instances come from result wrappers elsewhere — `StatementResult.to_arrow(orient=...)`, `PortfolioValuation.to_arrow()`, `Performance.to_arrow()`; consume via `.to_pandas()`, `.to_polars()`, `.to_pyarrow()`, or the `__arrow_c_stream__` PyCapsule protocol |
| Cashflow schedules | `cashflows.builder` | `CashFlowBuilder`, `ScheduleParams`, `FixedCouponSpec`, `FloatingCouponSpec`, `AmortizationSpec`, … |
| Pricing | `valuations.instruments` | `price_instrument`, `Bond`, `TermLoan`, `InterestRateSwap`, `Swaption`, `CapFloor`, `CreditDefaultSwap`, `FxForward`, `FxOption`, `EquityOption`, `StructuredCredit`, … |
| Valuation envelope | `valuations` | `ValuationResult`, `CalibrationEnvelope`, `calibrate` |
| Performance / risk | `analytics` | `Performance`, `PeriodStats`, `BetaResult`, `DrawdownEpisode`, `RollingGreeks` |
| Portfolio | `portfolio` | `Portfolio`, `value_portfolio`, `optimize_portfolio`, `brinson_fachler`, `replay_portfolio`, … |
| Schemas | `schema` | `index`, `get`, `validate`, `domains` |
| Notebook charts | `reporting.plots` | [Chart guide and example notebooks](finstack_quant/reporting/README.md) |
| Styled DataFrames | `reporting.tables` | [Style reports and heatmaps for Jupyter and HTML](finstack_quant/reporting/README.md#styled-dataframes) |

Full surface: `finstack_quant/**/*.pyi`.

## Layout

| Path | Role |
|------|------|
| `finstack_quant/` | Python package: lazy `__init__.py`, per-domain shims, `.pyi` stubs, `py.typed` |
| `src/lib.rs` | Entry point; delegates to `bindings::register_root` |
| `src/bindings/` | PyO3 registration, one directory per crate domain |
| `src/errors.rs` | Centralized Rust→Python error mapping |
| `parity_contract.toml` | Authoritative Rust↔Python↔WASM API map |
| `tests/` | Runtime and behavioral tests |
| `tests/parity/` | Contract topology, return shapes, covenant bindings |
| [`../goldens/python/`](../goldens/README.md) | Comparisons with QuantLib, Bloomberg and published values |
| `benchmarks/` | `pytest-benchmark` suites (marked `perf`) |
| `examples/notebooks/` | Example notebooks, in reading order ([index](examples/notebooks/README.md)) |
| `DOCS_STYLE.md` | Docstring/stub requirements for contributors |

## Verification

Run from the repository root.

| Check | Command |
|-------|---------|
| Fast tests (rebuilds dev extension) | `mise run python-test` |
| Slow tests only | `mise run python-test --slow` |
| Full suite | `mise run python-test --all` |
| Coverage (HTML into `target/python-cov`; combine with the flags above) | `mise run python-test --all --coverage` |
| Parity only | `uv run pytest finstack-quant-py/tests/parity` |
| Lint (ruff + doc checkers) | `mise run python-lint` |
| Format / autofix | `mise run python-fmt` |
| Type check (`ty`) | `mise run python-typecheck` |
| Stub doctests | `mise run python-test --doctest` |
| Notebooks | `mise run python-examples` |
| Benchmarks (release build) | `mise run python-bench` |

Structural parity in `tests/parity/test_contract_topology.py` asserts that
every contract entry imports, that `exists`/`flattened` modules resolve while
`missing` ones stay absent, that the compiled stub declares exactly the
contracted top-level names, and that the WASM facade exports match the same
contract. Behavioral parity (for example `tests/test_core_parity.py`) compares
Rust-backed results directly.

## Related

- [`../README.md`](../README.md) — workspace overview
- [`../INVARIANTS.md`](../INVARIANTS.md) — cross-crate numerical and financial
  contracts
- [`../docs/CONTRACTS.md`](../docs/CONTRACTS.md) and
  [`../docs/SERDE_STABILITY.md`](../docs/SERDE_STABILITY.md) — wire-format policy
- [`../finstack-quant-wasm/README.md`](../finstack-quant-wasm/README.md) —
  browser/Node bindings, a contracted subset of this surface

## License

MIT OR Apache-2.0
