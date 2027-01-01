# Finstack Quant Econ

`finstack-quant-econ` owns econometric estimators and statistical inference in
the Finstack Quant workspace. It builds on Core's checked numerical primitives
and shared result contracts while keeping econometric design and model
assumptions within this crate. Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

Import `finstack_quant_econ` directly in Rust, or use `finstack_quant::econ`
if you already depend on the umbrella crate. In Python use
`from finstack_quant import econ`. In JavaScript import the `econ` namespace
from `finstack-quant-wasm`.
Specifications and results share the `econ` schema namespace. Rust and
Python use snake case. JavaScript function names use camel case and
specification fields retain their Rust names.

To choose an estimator or pass a real fit between the three languages,
follow the [installation and replay guide](examples/README.md).
For a dated forecast, follow the [replication notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb).
It keeps repaired cells, initial levels, source observations and reporting
choices alongside the fit. The [workflow contracts](../../docs/CONTRACTS.md#shared-econometric-workflows)
and [replay evidence](tests/reference/2026-12-30-replay.md) describe the supported
archive members and how to check a study in another host.
The [stages 8–10 comparisons](tests/reference/2026-12-29-stage8-10.md)
give the R and Julia commands, host replay results and known differences.
The [Econ notebook guide](../../finstack-quant-py/examples/notebooks/08_econometrics/README.md)
maps every public operation to a runnable Jupyter example. Start with
[borrower credit](../../finstack-quant-py/examples/notebooks/08_econometrics/credit_analysts/borrower_credit.ipynb)
for loan exits and rating changes or
[selection and rotation](../../finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb)
for investable returns.
For a quarterly comparison of recursive and direct forecasts, see
[time series and structural shocks](../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/time_series.ipynb).
The [case map](tests/reference/2026-12-29-stage9.md) gives independent checks,
sample restrictions and interpretation by family. See the
[contract table](../../docs/CONTRACTS.md#time-series-structural-shocks-and-forecast-accuracy)
for the corresponding Python, Rust and WASM calls.
To explain quarterly growth revisions, follow the
[latent states notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/latent_states.ipynb).
Use `vintage_bridge` to see which indicators were carried forward, `grouped_news`
to attribute revisions and new releases, and `forecast_accuracy` to score frozen
forecasts. The [latent model evidence](tests/reference/2026-12-29-stage10.md)
and [API table](../../docs/CONTRACTS.md#latent-states-volatility-and-nowcasting)
cover the supported estimation, simulation and nowcasting options.

For an economic scenario and its effect on an issuer, start with
[quarterly borrower forecasts](#quarterly-borrower-forecasts).
The [credit review notebook](../../finstack-quant-py/examples/notebooks/10_capstone/credit_review.ipynb)
combines dated samples, forecast comparisons and watchlist evaluation with
borrower statements, recovery and portfolio sizing. The
[capstone guide](../../finstack-quant-py/examples/notebooks/10_capstone/README.md)
shows how to reconcile the case across hosts.

## First fit

For a standalone Rust binary, add these entries under `[dependencies]` in
`Cargo.toml`. Replace `/path/to/checkout` with the workspace root. The
example calls Econ directly and names Core's result type in `main`.

```toml
finstack-quant-econ = { path = "/path/to/checkout/finstack-quant/econ" }
finstack-quant-core = { path = "/path/to/checkout/finstack-quant/core" }
```

Save the following as `src/main.rs` and run `cargo run` in the binary project.
Rows are observations. Supply finite predictors in the order of the slope
labels and let the model add the constant. The following regression has an
intercept of 2 and slope of 1.3. At x = 2, the fitted mean is 4.6.

```rust
use finstack_quant_econ::{Covariance, LinearSpec, coefficient_table, linear, predict};

fn main() -> finstack_quant_core::Result<()> {
    let spec = LinearSpec {
        periods: None,
        names: vec!["x".into()],
        intercept: true,
        covariance: Covariance::Hc0,
        level: 0.95,
        weights: None,
        clusters: None,
        other_clusters: None,
    };
    let fit = linear(&[-2., -1., 0., 1., 2.], &[0., 0., 2., 3., 5.], &spec)?;
    let estimates = coefficient_table(&fit)?;
    let forecast = predict(&fit, &[2.], &spec.names)?;
    assert_eq!(estimates.get_row_count(), 2);
    assert!((forecast.mean[0] - 4.6).abs() < 1e-12);
    Ok(())
}
```

The confidence interval here describes uncertainty in the conditional mean.
It excludes future observation noise. The coefficient table preserves the
fitted confidence level, full precision and nulls for the statistic, p-value and both
confidence bounds of each unsupported term.

## Report and plot a fit

Use the original estimation sample and a response label alongside the fitted
model. The prediction rows here contain a single predictor each. Install
`finstack-quant-py[plots]` for Matplotlib.

```python
import matplotlib.pyplot as plt
from finstack_quant import econ

x = [-2.0, -1.0, 0.0, 1.0, 2.0]
y = [0.0, 0.0, 2.0, 3.0, 5.0]
spec = {"names": ["orders"], "intercept": True, "covariance": "hc0", "level": 0.95}
fit = econ.linear([[v] for v in x], y, spec)
report = econ.report({
    "model": {
        "kind": "linear",
        "fit": fit,
        "x": x,
        "y": y,
        "response": "Shipments",
        "predict": [1.5, 2.0, 2.5],
    },
    "options": {"level": 0.90, "digits": 3},
})

print(report)
coefficients = report.to_arrow()
predictions = report.to_prediction_table()
fig, axes = plt.subplots(2, 2, figsize=(11, 7), layout="constrained")
report.plot(ax=axes[0, 0])
report.plot.predictions(ax=axes[0, 1])
report.plot.fitted(ax=axes[1, 0])
report.plot.residuals(against="fitted", ax=axes[1, 1])
plt.show()
```

Display digits affect `text`, `html` and `latex`. The two CSV strings, tables
and charts use the full-precision estimates. Coefficients also export directly
with `to_pandas()`, `to_polars()` or `to_pyarrow()`. To focus on a single slope,
call `report.plot.coefficients(terms="orders")`. For several equations, select
one by name with `equation=` when drawing predictions or sample diagnostics.

For a fixed-loading state-space report, `n_obs` counts calendar dates,
including gaps. Check the measurement count separately. Its fitted signal
uses the full sample for smoothing and can change when later observations
arrive. For a historical decision, use the information available on that date.

See [report families and reuse](tests/reference/reporting_contract.md) for the
available diagnostics, [exhibits](tests/reference/exhibits.md) for grouped views
and [publication examples](tests/reference/publication.md) for offline HTML and
image exports.

## Test a performance metric

Use `metric_test` for a scalar statistic you can recompute on each sample.
Compare two strategies on matched dates or supply one series and a target.
For example, these synthetic monthly decimal returns compare annualized
volatilities and test the first strategy against 10% volatility.

```python
from finstack_quant import analytics, econ

a = [0.04, 0.03, 0.02, 0.08, -0.02, 0.01, 0.06, 0.05, 0.01, 0.07, -0.03, 0.04]
b = [0.02, 0.01, 0.04, 0.00, -0.02, -0.03, 0.02, 0.03, -0.04, 0.06, 0.02, 0.00]


def volatility(monthly):
    return analytics.volatility(monthly, 12)


settings = {"seed": 42, "block_length": 2}
paired = econ.metric_test(a, b, volatility, settings)
single = econ.metric_test(a, None, volatility, {**settings, "null_value": 0.10})
print(paired["estimate"], paired["lower"], paired["upper"], paired["p_value"])
print(single["estimate"], single["p_value"])
```

The volatility difference is **1.66 percentage points** (A minus B). Its
95% interval runs from −3.65 to 6.96 percentage points and includes zero.
The one-sample estimate is 11.72%. Twelve months illustrate the API and
give little precision for inference.

Replace `volatility` with any deterministic function returning one finite
number. It receives each original series and each resampled series separately.
The default is 999 draws, 95% coverage and a zero null value. A circular
block bootstrap keeps consecutive observations together within each block
and uses the same dates for both strategies. Choose the block length in
periods to reflect dependence. Length one resamples individual dates.
An undefined draw stops the test. Check that resampling is appropriate for
the chosen statistic, particularly for extremes or path-dependent losses.

For a dedicated test of equal Sharpe ratios, pass **excess returns** after
subtracting the matching cash return each period. With zero cash returns
the same example uses `econ.sharpe_test(a, b, {"periods_per_year": 12,
"bandwidth": 2, "level": 0.95})`. This uses a paired normal approximation
with a Bartlett HAC standard error. The bandwidth is the largest included
lag. The [method note](../../docs/decisions/financial/econ/30-performance-tests.md)
describes both tests and their assumptions.

## Check mean reversion

Supply equally spaced consecutive **levels** such as this observed spread in
basis points. Choose the deterministic terms and lag order before interpreting
the test. Setting `lags` to zero gives ordinary Dickey–Fuller.

```python
from finstack_quant import econ

spread = [
    10,
    12,
    13,
    17,
    15,
    19,
    22,
    21,
    24,
    22,
    20,
    23,
    17,
    19,
    15,
    16,
    18,
    14,
    12,
    16,
    19,
    17,
    12,
    13,
    15,
    14,
    17,
    15,
    18,
    21,
    16,
    14,
]
test = econ.adf(spread, {"lags": 1, "regression": "constant"})
reject_unit_root = test["statistic"] < test["critical_5pct"]
fit = econ.mean_reversion(spread)
scaling = econ.hurst(spread, max_lag=5)
print(reject_unit_root, fit["half_life"], scaling["exponent"])
```

Here the AR(1) fit estimates a **1.30-period half-life** and an equilibrium
of 17.15 bp. The ADF statistic of −2.54 is above the 5% cutoff of −2.96,
so this test does **not** establish reversion to a fixed mean. The Hurst
estimate of 0.29 describes how the dispersion of changes grows over lags
one through five. It is sensitive to that choice of lags.

Half-life is in sampling periods. Negative AR coefficients imply alternating
shocks, so the calculation uses their magnitude. Equilibrium and half-life
are absent for absolute coefficients of one or more. See the
[persistence diagnostics](../../docs/decisions/financial/econ/31-persistence.md)
for the unit-root alternatives and interpretation limits.

To check how well the data pin down that half-life, run the combined
report on the same spread. It pairs ADF with KPSS, which tests the
opposite null of stationarity, and estimates a bootstrap interval.

```python
report = econ.reversion_report(
    spread,
    {
        "lags": 1,
        "regression": "constant",
        "bandwidth": 3,
        "max_lag": 5,
        "horizons": [2, 4],
        "interval": {"seed": 42},
    },
)
print(report["evidence"], report["half_life_interval"])
```

Here neither test rejects at 5%, so the evidence is `inconclusive`.
The 95% interval starts at 0.65 periods and has **no finite upper bound**.
The point estimate of 1.30 periods alone would hide that uncertainty.

## Investment research

The [Juniper investment study](examples/investment/README.md) starts with
dated filings and economic releases, compares cash-flow forecasts and
follows the same issuers through rating changes, facility exits and market
returns. Run `cargo run -p finstack-quant-econ --example investment` from the
workspace root for the compact study. The guide covers the 240-issuer
variant and replay in Python and WebAssembly. The
[verification record](tests/reference/INVESTMENT.md) lists numerical references,
unsupported cases, host checks and measured costs.

The September 30, 2025 review freezes every input on September 29.
The last observed credit close is Q2, so the first risk interval is Q3.
For October rotation the last released monthly return is August. Use the
second forecast step. Keep realized exits and investment returns on the
scoring side of the replay.

| Research question | Methods | Interpretation |
| --- | --- | --- |
| Does a challenger add information? | [Ordered validation and forecast tests](../../docs/decisions/financial/econ/expansion-1.md) · `folds`, `penalized`, `predict_penalized`, `encompassing`, `model_confidence_set`, `recalibrate` | Use only matured labels for training. Compare forecast errors at a common verified depth. |
| Does a signal predict subsequent returns? | [Investment signals](../../docs/decisions/financial/econ/expansion-2.md) · `evaluate_signals`, `event_study`, `predictive` | Use dated membership, benchmark total returns and terminal proceeds. Keep persistent-predictor tests separate from live forecasts. |
| How much can a borrower learn from peers? | [Fundamentals](../../docs/decisions/financial/econ/expansion-3.md) · `mixed_effects`, `predict_mixed`, `breaks`, `nardl`, `dynamic_panel` | Use `mixed_effects` and `predict_mixed` for partial pooling and `nardl` for asymmetric changes. Track detection dates separately from break dates. |
| What happens after refinancing? | [Credit](../../docs/decisions/financial/econ/expansion-4.md) · `survival`, `competing_risks`, `predict_survival`, `facility_path`, `evaluate_survival`, `migration`, `predict_migration`, `evaluate_migration` | Feed the borrower default path to both rating and loan projections. For an open loan, estimate prepayment and refinancing conditional on borrower survival. Follow the borrower after refinancing. |
| How does a shock propagate? | [Local projections](../../docs/decisions/financial/econ/expansion-5.md) · `local_projection`, `panel_projection` | Define the shock and the pre-shock state. A causal interpretation requires defensible identification. |
| Which releases changed the outlook? | [Real-time factors](../../docs/decisions/financial/econ/expansion-6.md) · `dynamic_factor`, `factor_nowcast`, `news` | Preserve release and revision dates. Attribute joint news at frozen parameters before refitting. |
| Are exposures changing? | [Regimes and relative value](../../docs/decisions/financial/econ/expansion-7.md) · `regime`, `threshold`, `dynamic_regression`, `ecm`, `vecm` | Use filtered states and estimation windows ending at each decision. Require support for long-run relations. |
| What is the joint outlook? | [Conditional risk](../../docs/decisions/financial/econ/expansion-8.md) · `garch` with `gjr_garch`, `dcc`, `bvar` | Covariances are per forecast period. Check `forecast_unavailable` before ranking on Bayesian means. Quantiles remain available outside the supported moment range. |

For a single-specification call such as `folds`, load a runnable input
from the Econ schema registry. Some calls also take observations. For
example, `garch(y, spec)` takes a return series separately from the
specification that selects the volatility model.

```python
import json
from finstack_quant import econ

spec = json.loads(econ.schema.get("folds_spec.schema.json"))["examples"][0]
result = econ.folds(spec)
print(result["folds"][0]["purged"])
```

The corresponding JavaScript call is
`econ.folds(econ.schema.get('folds_spec.schema.json').examples[0])`.
Keep the inputs, parameter choices, information cutoff and training rows
with each result. The synthetic study checks calculations and timing.
Real held-out observations are required to assess investment usefulness.

### Performance and spread studies

The [Python notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/selection_and_rotation.ipynb),
[Rust example](../examples/finance_research.rs) and
[TypeScript example](../../finstack-quant-wasm/examples/finance-research.ts)
run the same four studies with [synthetic data](examples/finance_research.json).
From the workspace root, run the native example and the TypeScript example
against a local WASM build.

```sh
cargo run -p finstack-quant --example finance_research
node finstack-quant-wasm/examples/run-finance-research.mjs
```

### Test a family of custom metrics

Use `joint_metric_test` when the calculation needs several series at once.
Each row below contains a portfolio and benchmark return for the same month.
The function computes two estimates in one pass, in monthly decimal units.

```python
from finstack_quant import econ

returns = [
    [0.04, 0.02],
    [0.03, 0.01],
    [0.02, 0.04],
    [0.08, 0.00],
    [-0.02, -0.02],
    [0.01, -0.03],
    [0.06, 0.02],
    [0.05, 0.03],
    [0.01, 0.01],
    [0.07, 0.04],
    [-0.03, -0.02],
    [0.04, 0.00],
]


def compare(rows):
    return {
        "active": sum(r - b for r, b in rows) / len(rows),
        "downside": sum(min(r - b, 0) for r, b in rows) / len(rows),
    }


result = econ.joint_metric_test(
    returns,
    compare,
    {
        "names": ["fund", "benchmark"],
        "seed": 42,
        "block_length": 2,
        "replications": 9999,
        "null_values": {"active": 0.0, "downside": -0.01},
    },
)
for test in result["metrics"]:
    print(test["name"], test["estimate"], test["p_value"], test["adjusted_p_value"])
```

The callback receives whole rows in the original column order, including
on each resample. A scalar return uses the key `value`. A named return
must have the same keys on every draw. Include the full set of hypotheses
you examined. The default Romano–Wolf correction uses the dependence
between estimates. Use `adjust_p_values` for an existing list of probabilities.
The short history above illustrates the interface and gives little precision.

For a strategy search, `reality_check` and `spa_test` compare every column
of losses against a benchmark loss. Negate returns if greater returns
are better. For `deflated_sharpe`, supply per-period excess returns,
the effective number of independent trials and the cross-trial standard
deviation of per-period Sharpes.

### Pairs and baskets

Screen formation paths with `pair_distances`. For integrated levels use
`engle_granger` or `johansen` and inspect the evidence before choosing a hedge.
For stationary inputs, `least_predictable_basket` returns the unconstrained
direction with the smallest one-step VAR(1) fitted variance share. Check
exposures and out-of-sample stationarity separately.

Use `constrained_basket` to minimize the same fitted share on a finite grid.
In this example each unit represents a quarter of gross weight. Two portfolios
satisfy the limits. The winner changes two units from the previous holdings.
The unannualized dispersion limits apply to the last 11 training levels.

```python
from finstack_quant import econ

panel = [
    [1, 2, 4],
    [2, 4, 3],
    [3, 5, 6],
    [5, 2, 2],
    [2, 7, 8],
    [6, 8, 4],
    [9, 2, 1],
    [4, 8, 7],
    [3, 9, 6],
    [7, 3, 4],
    [8, 7, 3],
    [2, 8, 2],
]
fit = econ.constrained_basket(
    panel,
    {
        "names": ["a", "b", "c"],
        "grid": [-2, -1, 0, 1, 2],
        "gross_units": 4,
        "max_net_units": 0,
        "max_legs": 3,
        "min_std": 1.5,
        "max_std": 2.0,
        "exposures": [{"loadings": [1, 2, -1], "lower": 0, "upper": 1}],
        "turnover": {"previous_units": [2, 0, -2], "max_units": 2},
    },
)
# Keep the selected [0.5, -0.25, -0.25] fixed on later observations.
held_out = econ.basket_spread([[6, 3, 5], [8, 2, 6]], fit["weights"])
```

Run the next two blocks in the same Python session to reuse `panel` and
the import above. The first block also defines `names` for the second. For
each comparison below the sample ends before the observations being scored.
Choose parameters on an earlier validation window in a real study.

```python
names = ["a", "b", "c"]
partial = econ.partial_cointegration(
    [4, 3, 6, 2, 8, 4, 1, 7, 6, 4, 3, 2],
    [1, 2, 3, 5, 2, 6, 9, 4, 3, 7, 8, 2],
    training=10,
    persistence=[-0.5, 0, 0.5, 0.8],
    shares=[0, 0.25, 0.5, 0.75, 1],
)
later_transient = partial["transient"][10:]
percentiles = econ.vine_scores(panel, names, training=8)["probabilities"]
groups = econ.pair_clusters(panel[:8], names, cutoff=0.5)
continuous = econ.sparse_basket(panel[:8], {"names": names, "max_legs": 3, "search": "exhaustive"})
errors = econ.kernel_residuals(panel, names, training=8, bandwidth=1, penalty=0.1)
```

The last column is the target for the vine and kernel models. The groups
and continuous weights above are independent screens. Use the exact grid
method when exposure or turnover constraints must hold.

For tail-sensitive conditional probabilities, use `mixed_vine`. The first
row assigns the pairs A–B and A–C. The second assigns B–C given A.
With four columns the rows have lengths three, two and one. Alternatively,
let training AIC choose each edge from a specified list.

```python
manual = econ.mixed_vine(
    panel,
    {
        "names": names,
        "training": 8,
        "student_df": 5,
        "selection": {
            "mode": "per_edge",
            "families": [["student_t", "clayton90"], ["gumbel"]],
        },
    },
)
automatic = econ.mixed_vine(
    panel,
    {
        "names": names,
        "training": 8,
        "student_df": 5,
        "selection": {
            "mode": "automatic",
            "families": ["independence", "gaussian", "student_t", "clayton90", "gumbel", "frank"],
        },
    },
)
```

The [four-leg example](../../finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/credit_relative_value.ipynb)
compares both vine modes and both sparse search methods. For continuous
weights, `search="exhaustive"` compares all subsets at every requested size.
Choose `"forward"` for greedy expansion of the best pair. An excessive search
returns a validation error. Check `supports`, `evaluated` and `path` together.

For an OU spread, use `ou_fit` to estimate equilibrium, speed and diffusion
on formation data, or supply those coefficients directly. This example uses
unit speed and diffusion. The cycle assumes continuous observation and a
fixed round-trip cost of 0.5 spread units.

```python
from finstack_quant import econ

duration = econ.ou_passage(start=-0.5, target=1, mean=0, speed=1, diffusion=1)
cycle = econ.ou_thresholds(mean=0, speed=1, diffusion=1, cost=0.5)
# Enter long at about -0.779 and liquidate at about +0.779.
```

This small example illustrates the timing of a prespecified two-leg spread.
The thresholds are illustrative. Both windows use the same signed hedge.

```python
from finstack_quant import econ

formation = [[10, 10], [12, 10], [10, 10], [12, 10]]
later = [[11, 10], [13, 10], [12, 10], [11, 10], [9, 10]]
weights = [1, -1]
history = econ.basket_spread(formation, weights)
observed = econ.basket_spread(later, weights)
scores = econ.spread_scores(history, observed)
targets = econ.band_positions(scores, entry=2, exit=0)
# scores [0, 2, 1, 0, -2] and targets [0, -1, -1, 0, 1]
```

For an adaptive baseline, `rolling_spread_scores(y, window)` uses only
the preceding window. The first output belongs to zero-based row `window`.
Targets start flat, close without a same-row reversal and remain open at
the end if no exit occurred. They are available **after** observing the
score. Fills, sizing, borrow and costs require separate assumptions.
See the [method comparison and validation guide](PAIRS_AND_BASKETS.md).

### Choose a study

| Research question | Call sequence | Interpretation |
| --- | --- | --- |
| Has a manager earned alpha with market beta equal to one? | `linear` with `{"hac": {"kernel": "bartlett", "bandwidth": 3}}` as covariance, then `wald_test` | For an intercept and one market column, use identity restrictions and targets [0, 1]. `rolling_linear` tracks individual windows. |
| Does an observed spread revert? | `reversion_report` combines `adf`, `kpss`, `hurst`, `variance_ratio`, `mean_reversion`, `half_life_interval` and stability diagnostics | Read the stationarity evidence alongside the estimated half-life. An unbounded upper endpoint means the data still admit a unit root. Use `ou_fit` for continuous-time parameters. |
| Does a fitted hedge persist? | `spread_study` fits `engle_granger` for two legs or `johansen` for a basket | Training weights and moments stay fixed. The holdout report describes the later sample. Check the training test or rank before interpreting the candidate. |
| Does a ranking predict returns? | `forward_returns` → `signal_study` and `fama_macbeth` | Compare Pearson and rank IC, quantile returns and premia at different entry delays. Inspect the kernel, bandwidth, number of disjoint holding windows and any reason for unavailable inference. |
| Are exposures or volatility changing? | `chow_test` for a prespecified split, `cusum_test` for stability, `regime` for two Gaussian regimes | Smoothed probabilities use all supplied rows, including any holdout tail. Refit or truncate via `train_rows` and read `filtered` for real-time decisions. |
| Do forecasts capture tail risk? | `distribution_fit`, `arch_lm`, `garch`, `volatility_forecast`, then `risk_replay` or `risk_backtest` | Use signed outcomes and signed lower-tail forecasts in the same units. A breach occurs strictly below VaR. ES must be at or below VaR. |

See the [method notes](../../docs/decisions/financial/econ/32-finance.md)
for assumptions, failure conditions and independent numerical comparisons.

## Estimate an event probability

Use `logit` for a binary outcome over a fixed horizon. Supply training
outcomes known at the cutoff. In this example one of four rows with a
zero signal and three of four rows with a positive signal had the event.

```python
from finstack_quant import econ

fit = econ.logit(
    [[0], [0], [0], [0], [1], [1], [1], [1]],
    [0, 0, 0, 1, 0, 1, 1, 1],
    {"names": ["signal"], "intercept": True},
)
scores = econ.predict_logit(fit, [[0], [1]], ["signal"])
assert [round(p, 2) for p in scores] == [0.25, 0.75]
```

The model pools all rows. Ordinary standard errors assume independent
observations. For separation, an explicitly positive `ridge` penalizes
slopes in their original units and omits ordinary standard errors.
The [method note](../../docs/decisions/financial/econ/18-logit.md)
specifies the penalty and convergence checks. The
[held-out evaluation](tests/regression/logit.rs) passes predictions to `evaluate_events`
and scores them only once the outcomes are available.

## Applied research

Run the same three studies in each host with the [synthetic inputs](examples/applied_research.json).
Use matching Python and WASM builds from this checkout.

```sh
cargo run -p finstack-quant-econ --example applied_research
uv run --no-sync python finstack-quant-py/examples/scripts/applied_research.py
node finstack-quant-wasm/examples/applied-research.mjs
```

| Question | Econ methods | Check on these inputs |
| --- | --- | --- |
| Which model predicts downgrades better? | `logit`, `predict_logit`, `evaluate_events` | Brier score 0.0625 against 0.25 on three matured observations |
| How uncertain is a spread exposure? | `fixed_effects` with entity and period clustering, `panel_dependence` | 30 basis points per leverage turn, two-way standard error 3.99 |
| How low could cash flow be at −1% sales growth? | `quantile` and `predict_quantile` with issuer bootstrap | Conditional tenth percentile $6m and median $10m |
| Does the challenger improve on the baseline? | `robust`, `predict_robust`, `linear` and `evaluate_forecasts` | Median forecast MAE $1.67m versus management $3.67m. Six origins give a paired test p-value of 0.244. Each one-quarter forecast spans two steps because the origin quarter has yet to report. |
| How much variation do spread changes share? | `pca`, `project_pca` and `reconstruct_pca` | PC1 explains 94.2% of training variance. Holdout return MAE is 1.17 bp versus 2.83 bp for the flat forecast. |

The cash-flow study holds each fitted model fixed. Changing the supplied
growth path to flat growth raises the median model's MAE from $1.67m to
$4.00m. Use a dated replay to check performance with the predictors
actually available at each decision.

Use `cr0_two_way` or `cr1_two_way` with `clusters` and `other_clusters`
for a pooled regression. In fixed effects the retained entity and period
keys supply the groups. Pass the fixed-effects fit directly to
[`panel_dependence`](../../docs/decisions/financial/econ/20-dependence.md).

For a single coefficient in unweighted OLS, use `wild_cluster` (WASM
`wildCluster`) with one cluster ID per observation. With four clusters
the restricted test below enumerates 16 sign patterns. Two reach the
observed absolute t statistic for a zero slope, giving p = 0.125.

```python
from finstack_quant import econ

test = econ.wild_cluster(
    [[1], [2], [3], [4], [5], [6], [7], [8]],
    [1, 4, 3, 8, 9, 8, 10, 13],
    {
        "names": ["x"],
        "intercept": True,
        "term": "x",
        "clusters": [4, -1, 4, 3, 0, -1, 3, 0],
        "nulls": [0, 1, 1.5, 1.7, 2],
        "level": 0.75,
        "restricted": True,
        "weights": "exact",
        "draws": [],
    },
)
print(test["p_values"])  # [0.125, 0.125, 0.875, 0.5, 0.125]
```

The 75% confidence set on this grid contains 1.5 and 1.7. `accepted`
makes no claim about untested values. Set `restricted` to false for an
unrestricted residual pilot. For fixed draws supply one row per draw
in ascending cluster-ID order (−1, 0, 3, 4 here). Use ±1 for
`rademacher`. For `webb`, codes ±1, ±2 and ±3 represent the signed
square roots of 0.5, 1 and 1.5. To simulate either schedule, leave
`draws` empty and pass an unsigned 32-bit `seed` and at least two
`replications`. Each replication draws one multiplier per cluster
with replacement. All nulls use the same schedule. Both variants use
CR1 standard errors and count absolute ties. An undefined draw fails
the test. With very few clusters the attainable p-values can be coarse.

For multiple endogenous regressors use `k_class` (WASM `kClass`).
Pass flat observation-major `controls`, `treatments` and excluded
`instruments` with separate name lists. The controls enter every first
stage. Set `method` to `{"fixed": {"kappa": 1}}` for 2SLS, use zero
for OLS, or choose `"liml"` or `{"fuller": {"alpha": 1}}`. Inspect
the joint first-stage rank and each partial R². Under classical errors
the [Cragg–Donald and Sargan diagnostics](tests/reference/instruments.md)
address weak identification and overidentification respectively.
Use design-specific critical values for the Cragg–Donald statistic.

For a single endogenous regressor, `anderson_rubin_set` (WASM
`andersonRubinSet`) inverts the test without requiring a strong first
stage. Supply the scalar IV design in `model`. Omit `grid` to solve
the classical quadratic inequality. A missing endpoint denotes an
infinite tail. Supply increasing candidate slopes for HC1 or
entity-clustered panel inference. A truncated component stops at the
grid boundary. The set may be empty or disconnected.

For [quantile and Huber estimates](../../docs/decisions/financial/econ/21-resistant-regression.md)
request `bootstrap: {"seed": 42}` for 999 independent-row draws at 95%
coverage. Include `clusters` inside the bootstrap object to draw whole
issuers. A failed draw excludes all its terms. More than 5% failures
suppresses intervals and standard errors. For [PCA](../../docs/decisions/financial/econ/22-pca.md)
fit on training rows alone. Use the saved fit for projection and reconstruction.

## Quarterly borrower forecasts

At the 30 September 2025 review, what could Juniper Packaging expect for Q4
free cash flow (FCF)? The latest filing covers Q2. A recursive model
must forecast Q3 to reach Q4, even though the target is only one fiscal
quarter ahead. Run the [Rust](examples/quarterly_borrower.rs),
[Python](../../finstack-quant-py/examples/scripts/quarterly_borrower.py) or
[JavaScript](../../finstack-quant-wasm/examples/quarterly-borrower.mjs)
example from the workspace root with matching local builds.

```sh
cargo run -p finstack-quant-econ --example quarterly_borrower
uv run --no-sync python finstack-quant-py/examples/scripts/quarterly_borrower.py
node finstack-quant-wasm/examples/quarterly-borrower.mjs
```

Each example forecasts FCF at every scheduled decision from 2023 onward
with 49 simulations, and carries the issued forecasts forward as the
history for later combination weights. An attempt that cannot be made keeps
a null value and its reason. Pass `--full` (after `--` for Cargo) for all 35
decisions of the [synthetic case](examples/quarterly_borrower.json) from
2018 with 199 simulations. In Rust and Python, `--json` writes the target
`schedule`, all `forecasts` and the comparison `scores`. Join each attempt's
`schedule_id` to the schedule's `id`. Count issued forecasts by non-null
`value`, including zero. An attempt with no value retains its `reason`.
The score counts cover only the models included in the comparison. In the
short run there are 51 scheduled targets and 408 attempts, of which 357
belong to the seven scored models. JSON cash flows are in USD.

The [generator](tests/data/investment/quarterly_borrower.py)
supplies 12 issuers, monthly indicators, dated guidance and staggered
releases. A shorter schedule can change the history available for
combination weights.

Follow the workflow in the
[Python notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/financial_analysts/quarterly_borrower.ipynb).
For the [browser example](../../finstack-quant-wasm/tests/browser/quarterly-borrower.html),
serve the workspace root over loopback after building the WASM package.
The page runs the example in a worker. Append `?full` to its URL for the
complete replay.

### Read the decision

Compose the forecasting kernels over your fiscal calendar, dated
releases, monthly indicators and scheduled decisions:

- [`nowcast`](src/forecast/nowcast/bridge.rs) estimates pending quarterly macro
  series from monthly releases (`means`, joint `covariance`, optional fitted
  `factor` state, per-row `rows` equations and `update`, historical `attempts`,
  plus `error_periods`, `excluded_error_periods` and `reason`).
- [`conditional_var`](src/forecast/scenarios.rs) (`conditionalVar` in
  JavaScript) fits a quarterly VAR by BIC and conditions `"base"` and named
  restriction `paths` jointly with optional `initial` bridge moments.
- [`ardl`](src/forecast/ardl.rs) selects a stationary borrower equation by
  common-sample BIC, and [`predict_ardl`](src/forecast/ardl.rs)
  (`predictArdl` in JavaScript) projects conditional mean levels over future
  fiscal quarters.
- [`simulate_ardl`](src/forecast/simulation.rs) (`simulateArdl` in
  JavaScript) simulates joint Gaussian macro paths and block-bootstrapped
  borrower innovations, returning per-step `p10`, `p50`, `p90` and
  `distribution` diagnostics.
- [`combine_forecasts`](src/forecast/combination.rs) (`combineForecasts` in
  JavaScript) estimates equal, inverse-MSE or constrained Granger–Ramanathan
  weights over matched decisions
  and evaluates combined `point` or empirical mixture quantiles.

Keep one series name per measure, unit and accounting basis. The example
uses unscaled USD for amounts, positive cash interest expense and
working-capital use, signed FCF, and decimals for margins, quarterly
growth and annual rates. A 200 bp rate increase adds 0.02. FCF is modeled
directly.

For the full case, use `growth` for quarter-on-quarter revenue growth and
read projected revenue levels only when every intervening growth rate is
present. Keep zero-valued forecasts in the comparison.

Bridge covariance uses past cutoffs with the same contributing equations,
available months and target lags. Inspect `nowcast` `error_periods`,
`excluded_error_periods`, `attempts` and `reason`. Insufficient support keeps the
bridge point visible and withholds `covariance` for paths that require its
uncertainty. For a factor nowcast (supply `factor` with empty `rules`), inspect
`attempts` for each historical cutoff: a failed comparable refit prevents
covariance estimation even when enough other dates succeeded. With `previous_cutoff`,
use each target row's `update` or `update_reason` to explain changes.

| Question | Where to look in the kernel outputs |
| --- | --- |
| Which inputs were known? | Read them with [`releases_as_of`](src/forecast/nowcast/releases.rs) (`releasesAsOf` in JavaScript), which returns values, source IDs and publication days per quarter at a cutoff before the decision. Then inspect `nowcast` `rows` (`observed_id`, `equations` `source_ids`) and `conditional_var` `paths`. |
| What is the issuer forecast? | Read `predict_ardl` (`periods`, `mean`) or `simulate_ardl` `steps` (`p50`), and compare with management guidance and the base path. |
| What changes under weaker demand? | Compare `conditional_var` `paths` and resulting `predict_ardl` or `simulate_ardl` runs under `"base"` and `"downside"`. The downside case lowers output growth by two percentage points in quarters +1 and +2 and raises cost growth by one point and rates by 200 bp in +1. It has no assigned probability. |
| How are models combined? | Inspect `combine_forecasts` (`fit.models`, `fit.weights`, `fit.mse`, `fit.decisions`, `fit.excluded`, `point`, and optional mixture quantiles). |
| How far might FCF fall? | Read `simulate_ardl` step `p10`, `p50` and `p90` and `distribution` (`successful`, `failures`, `negative_frequency`, optional retained `draws`), or `combine_forecasts` empirical mixture quantiles. |

Only [`conditional_var`](src/forecast/scenarios.rs) and the downstream
[`predict_ardl`](src/forecast/ardl.rs) and [`simulate_ardl`](src/forecast/simulation.rs)
kernels consume conditional driver paths. See
[compose the forecasting kernels](examples/README.md#compose-the-forecasting-kernels)
for a runnable Python walkthrough and the
[method inventory](../../docs/decisions/financial/econ/README.md#quarterly-borrower-forecasts)
for assumptions and verification checks.

### Score and explain the forecast

Use `evaluate_forecasts` (`evaluateForecasts` in JavaScript). Build
`schedule` rows (`schedule_id`, `origin`, `period`, `origin_end`,
`period_end`) and matching candidate points in `forecasts` keyed by
`schedule_id` and `model`, then pass them with the dated `actuals`
archive. Supply two model names for a pair. With three or more, every pair
uses the same matched point sample. Keep baseline and scenario comparisons
separate. Including a model that cannot forecast the requested scenario
would exclude the whole comparison. Issue dates can differ while sharing one
information cutoff. Use `policy` of `first` or `latest` (default) to choose
the actual visible through `as_of`. Errors are forecast minus actual.

Keep each origin close (`origin_end`) and the historical releases in
`actuals`. The point's `base_id` and `base_period` identify a target
release known at issue. Its `steps` count runs from that period to the
forecast period. Forward comparisons use the common verified depth
(`tested_depth`) to account for overlapping forecasts. Samples with mixed
or unverified depths receive descriptive scores and a reason.

| Q4 2025 FCF, USD millions | Forecast | Error vs 10 Feb 2026 first release of 4 | Error vs 6 Mar 2026 revision to 3 |
| --- | ---: | ---: | ---: |
| September management guidance | 10 | +6 | +7 |
| September seasonal benchmark | 12 | +8 | +9 |
| September supplied challenger | 6 | +2 | +3 |
| October management update | 8 | +4 | +5 |

The September review illustrates why the issue day matters. The dynamic
ARDL model starts from Q2 2025, two steps before Q4. Management issued its
guidance when Q3 2024 was the latest filing, five steps before the same
target. The rolling comparison therefore reports errors and withholds
inference across these mixed depths.

The supplied challenger is an external estimate. The 2 October guidance
update enters the 3 October nowcast of the same quarter. Keep the January
post-close estimate separate too. Check `counts` for missing attempts,
failures and pending outcomes. In `summaries`, negative paired mean loss
differences favor the first model. Paired `cohorts` comparisons give each
issuer equal weight. Read [inference limits](../../docs/decisions/financial/econ/19-forecast-tests.md)
before interpreting a test statistic.

Use `explain_forecast` (`explainForecast` in JavaScript) to reconcile
changes or misses. Sequential forecast revisions are grouped under
`update` (`change`, `revisions`, `news`, `assumptions`, `refit`,
`reweight`, `membership`), and realized outcome decompositions live under
`error` (`first_error`, `latest_error`, `driver_error`, `residual_error`,
`unattributed`, `revision`) alongside per-model rows in `contributions`.
The example's prescribed 80/20 mix of management and the supplied
challenger gives $9.2m. Keep realized drivers for
[attribution](../../docs/decisions/financial/econ/29-forecast-attribution.md)
only. See the [wire contracts](../../docs/CONTRACTS.md#dated-forecasts).

### Measuring workflow coverage

These synthetic examples illustrate mechanics. They cannot establish
forecast quality or the share of analyst work covered. Record recurring
Econ forecasting tasks and baseline analyst minutes for four quarters.
Use three for development, then independently replay the fourth and
shadow one live cycle. For each evaluation period divide baseline minutes
for accepted tasks by baseline minutes for all sampled tasks, including
failed and abandoned work. Count shared tasks once. Require at least 80%
in both periods and report economic and borrower tasks separately with
at least one accepted case in each. Acceptance requires reproducible inputs
and results in the required host, explained exclusions, no look-ahead and
no unplanned spreadsheet corrections. Report time saved, availability,
prediction errors and downside calibration separately.

## Trace a production shock

The [production networks notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/risk_analysts/production_networks.ipynb)
starts with a two-region CSV. Use `read_io` to validate labels and recover
the accounts. Pass `table` to `regional`, `value_chain` or `footprint` for
trade and physical flows. Pass `national` to `leontief` for a fixed-coefficient
demand experiment or to `network_equilibrium` and `incidence` to study
productivity, substitution and markups.

In this example an extra 7.8 million of final demand increases production
by 10 million and 2 million in the two sectors. Direct household emissions
stay fixed. The [independent calculations](tests/reference/2026-12-29-production.md)
explain the 1.4-unit emissions increase and a separate productivity shock.
For selected requirements on large sparse systems use `sparse_io`.
When a file includes inventory drawdowns or rounding differences, start with
`inspect_io`. Compare `sales_rounding` and `purchase_rounding` before deciding
what to repair. With fixed margins, `balance` returns the adjusted table in
addition to the iteration diagnostics. Signed repairs still need review
before a nonnegative demand model can use them.
The [import guide](tests/reference/providers.md) lists supported layouts and
size limits for caller-supplied files.

## Estimate a monetary policy rule

The [monetary policy notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/monetary_policy.ipynb)
starts with four dated equations. Use `steady_state` to check the equilibrium,
`solve_policy` to diagnose determinacy and `dynamics` to trace a demand shock.
Compare measurements with `recoverability` before estimating the inflation
coefficient with `estimate_model`. To study a new rule, change the coefficient
and solve again. To constrain the interest rate on individual dates,
use `transition_path` and inspect the binding dates.

The [structural methods notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/structural_methods.ipynb)
covers additional solvers from perturbation and sovereign borrowing through
generations and information choice. The [evidence ledger](tests/reference/2026-12-30-structural.md)
records the independent controls and model restrictions for each method.

## Implemented scope

The [external comparisons](../../goldens/data/econ/julia/README.md) show where results
agree with the pinned MacroEconometricModels.jl v2.1.0 on tested inputs and
where conventions differ. The [coverage inventory](tests/reference/INVENTORY.md)
tracks the evidence for each family. The [empirical methods notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/empirical_methods.ipynb)
walks through the estimation choices using the installed schema examples.
The [empirical checks](tests/reference/2026-12-29-empirical.md) link each
method to independent controls, applicable options and known limitations.

| Area | Available in Rust, Python and WebAssembly | Scope and limits |
| --- | --- | --- |
| Regression | `linear` with analytic weights, classical, HC0–HC3, HAC and one-way or two-way CR0/CR1 covariance, leverage and Cook's distance. Binary logit, quantile and Huber regression | Linear fits require full rank and positive residual degrees of freedom |
| Inference and search | `model_search`, `sandwich`, `custom_covariance`, `regression_diagnostic`, `normality`, `goodness_of_fit`, `compare_groups` | Use fixed search for pivoted omission. Supply grouping dimensions or a distance kernel. Indefinite covariance fails unless spatial or multiway projection is requested. |
| Equation systems and moments | `systems`, `nonlinear_gmm`, `smm`, `autocovariances` | Systems use common rows. Synchronous callbacks receive fresh parameters and fixed innovations for simulation. |
| Panel estimation | `static_panel`, `panel_test`, `panel_iv`, `panel_errors`, `system_gmm`, `panel_ardl` | Inspect retained rows, pair counts, instrument rank and adjustment before interpreting uncertainty. |
| Discrete and limited outcomes | `choice`, `panel_choice`, `attention`, `attention_logit`, `censored`, `count_regression`, `heckman` | Model-specific supports and normalization. Conditional fixed-effects logit omits constant-response groups. |
| Robust and penalized fits | `quantile_inference`, `penalty_path`, `resistant` | Specify the loss, inference rule or training folds. Post-selection inference is conditional on the chosen model. |
| Nonparametric and policy extensions | `binscatter`, `density`, `local_smooth`, `spline`, `density_jump`, `discontinuity`, `adoption`, `bacon` | Separate density screens from cutoff inference. Check clean control support at each horizon. |
| [Investment research](#investment-research) | Forecast selection, credit outcomes, return prediction, shock responses, regimes, spread diagnostics and conditional covariance | Dated signals use one period grid. Risk backtests score one period at a time. |
| Few-cluster tests | `wild_cluster` with restricted or unrestricted residuals and exact, fixed or seeded multipliers | One-way unweighted OLS, a single coefficient and discrete grid inversion |
| Panels | `sample` with dated revisions and exact lags; `fixed_effects` with entity and optional time effects, singleton pruning, two-way clustering and residual dependence checks | Unweighted fixed-effect fits, no leverage correction after absorption |
| Instruments and moments | `iv`, `k_class` with multiple endogenous columns, `anderson_rubin`, `anderson_rubin_set` and `gmm` for linear moments | Anderson–Rubin inversion takes one treatment. Robust and panel inversion requires a grid. Linear GMM assumes independent observations |
| Policy and cutoffs | `did` with group-time, event and treated-cell estimates and joint covariance; `rd` with sharp and fuzzy local-linear estimates and bias correction | DiD uses balanced absorbing adoption, never-treated comparisons and a common pre-adoption baseline per cohort. For RD, supply both bandwidths. |
| [Trend and spectrum](tests/reference/2026-12-29-time-series.md) | `hp` for ordinary or fixed-pass boosted smoothing, `spectrum` for tapered periodograms, Welch segments, Daniell smoothing and cross spectra | Both require consecutive rows. HP uses the full history. Power is per frequency bin. |
| Series | `correlogram`, VAR order selection, forecasts, recursive shocks, variance shares and Granger tests; Kalman filtering and smoothing with missing measurements, nonseasonal ARIMA by conditional sums of squares, static PCA and seven series transformations | `var` orders recursive Cholesky shocks by series name position. `kalman` takes a specified system. |
| Structural identification | [`identify`](src/identification/estimate.rs) with [long-run, system, rotation, proxy and maximum-share methods](src/identification/types.rs) | Only the target column is identified for proxy and maximum-share fits. Other columns complete the factor for variance accounting. |
| Dated samples | [`prepare_sample`](src/preparation/prepare.rs), [`prepared_table`](src/preparation/views.rs) and `releases_as_of` | The table includes rows excluded from estimation. `available` dates a source observation. Prepare the as-of vintage and check transformed cells against `usable`, `uses_future` and the row mask `retained`. |
| Mixed frequencies | [`mixed_var`](src/mixed_frequency/model.rs) maps monthly responses to reporting frequencies | Horizon zero is the first month after the sample. The grid follows reference months. Apply publication delays separately. |
| Reporting and replay | [`report`](src/reporting/estimates.rs), [`exhibit`](src/exhibits/layout.rs) and [`study_archive`](src/archive/bundle.rs) | Keep the original axes, model specification and source vintage with a fit. Native Rust supports additional file and HDF5 operations. |
| Borrower forecasting | `nowcast`, `conditional_var`, `ardl`, `predict_ardl`, `simulate_ardl`, `combine_forecasts` and `explain_forecast` | Compose over dated releases, fiscal calendars and scheduled decisions |
| Evaluation | `evaluate_forecasts` on common dated support and `evaluate_events` for binary probabilities and review capacity | Forecast comparison requires at least two named models; event scoring requires known outcomes |
| Economic systems | `leontief` sector accounts and shocks, `balance` by RAS or GRAS, `decompose` across two periods, `equilibrium` and `bellman` | Supplied backward-looking systems and finite discounted decisions |
| [Structural models](#estimate-a-monetary-policy-rule) | Declared forward-looking equations, estimation, household distributions, information and policy analysis | [Method-specific assumptions and limits](tests/reference/2026-12-30-structural.md) |

### Source map

The public Rust API is re-exported from [the crate root](src/lib.rs), which
declares the estimator modules. [The generator](src/bin/gen_schemas.rs)
publishes the request and result schemas.

| Domain / layer | Modules under `src/` | Tests | Responsibility |
| --- | --- | --- | --- |
| Shared infrastructure | [`checks.rs`](src/checks.rs), [`scale.rs`](src/scale.rs), [`optimize.rs`](src/optimize.rs), [`tables.rs`](src/tables.rs) | inline unit tests | Work/workspace bounds, name and finiteness checks, scaling, BFGS optimization, and shared table adapters |
| Dated inputs and transformations | [`datasets/`](src/datasets/), [`preparation/`](src/preparation/), [`views.rs`](src/preparation/views.rs) | [Dataset tests](tests/shared/datasets.rs), [sample tests](tests/shared/preparation.rs) | Source labels, cell availability, retained rows and prepared tables |
| Tables, reports and exhibits | [`regression/report.rs`](src/regression/report.rs), [`reporting/tables.rs`](src/reporting/tables.rs), [`exhibits/`](src/exhibits/) | [Report tests](tests/shared/reporting.rs), [exhibit tests](tests/shared/exhibits.rs) | Linear coefficients, labelled report and prediction tables, plotting coordinates and intervals |
| Study replay | [`archive/`](src/archive/) | [Archive tests](tests/shared/archive.rs) | Checked study members, version matching and native file operations |
| Regression | [`regression/`](src/regression/) | [Regression tests](tests/regression/), [HAC tests](tests/hac.rs) | OLS/WLS, HC/HAC/CR covariance, logit, quantile, Huber, bootstrap, overlap, design, and prediction |
| Panel and hierarchical | [`panel/`](src/panel/), [`dynamic_panel.rs`](src/dynamic_panel.rs), [`hierarchical.rs`](src/hierarchical.rs) | [Panel tests](tests/panel/), inline unit tests | Dated sample selection, fixed effects, dependence checks, Arellano–Bond dynamic panels, and REML mixed effects |
| Causal | [`causal/`](src/causal/) | [Causal tests](tests/causal/), [coverage](tests/coverage.rs) | IV, Anderson–Rubin, GMM, DiD, and RD |
| Series and cointegration | [`series/`](src/series/), [`persistence/`](src/persistence/), [`cointegration.rs`](src/cointegration.rs), [`correction.rs`](src/correction.rs), [`diagnostic.rs`](src/diagnostic.rs), [`structural_change/`](src/structural_change/) | [Series tests](tests/series/), [persistence](tests/persistence.rs), [cointegration](tests/cointegration.rs), [diagnostic](tests/diagnostic.rs) | Transforms, ADF/KPSS/VR/Hurst/OU, ARIMA, correlogram, HP, spectra, VAR, Kalman, PCA, Sharpe/metric tests, Johansen, VECM/ECM, NARDL, and structural breaks |
| Shock identification | [`identification/`](src/identification/), [`shocks/`](src/shocks/), [`projections/`](src/projections/) | [Identification tests](tests/identification.rs), [shock tests](tests/shocks.rs), [projections](tests/projections.rs) | Restrictions, impulse paths and scenario projections |
| Latent states and mixed frequencies | [`linear_states/`](src/linear_states/), [`mixed_frequency/`](src/mixed_frequency/), [`factor_models/`](src/factor_models/) | [State tests](tests/linear_states.rs), [mixed-frequency tests](tests/mixed_frequency.rs), [factors](tests/factor_models.rs) | Filtering, smoothing, monthly mapping and factor estimation |
| Pairs and baskets | [`baskets/`](src/baskets/), [`fractional/`](src/fractional/), [`regimes/`](src/regimes/) | [Relative value](tests/relative_value.rs), [fractional models](tests/fractional.rs), [regimes](tests/regimes.rs) | Spread formation, persistence, switching and target signals |
| Forecasting and nowcasting | [`forecast/`](src/forecast/) (incl. [`nowcast/tests.rs`](src/forecast/nowcast/tests.rs)), [`factors/`](src/factors/), [`projection.rs`](src/projection.rs), [`bayesian.rs`](src/bayesian.rs) | [Forecast tests](tests/forecast/), inline unit tests | ARDL, scenarios, simulation, attribution, combination, bridge/factor nowcasts, DFM EM/news, local projections, and BVAR |
| Evaluation and calibration | [`evaluation/`](src/evaluation/) (incl. [`types.rs`](src/evaluation/types.rs), [`tests.rs`](src/evaluation/tests.rs)), [`calibration/`](src/calibration/), [`regularization.rs`](src/regularization.rs), [`selection.rs`](src/selection.rs), [`joint.rs`](src/joint.rs), [`signal_evaluation.rs`](src/signal_evaluation.rs) | [Forecast scoring](../../goldens/rust/tests/econ/forecast_inference.rs), [event scoring](tests/regression/logit.rs), [selection](tests/selection.rs), [joint](tests/joint.rs), [applied coverage](tests/applied_coverage.rs) | Forecast alignment/scoring/cohorts/events, recalibration, MCS, encompassing, elastic net, RC/SPA/DSR, joint bootstrap, and signal evaluation |
| Finance, volatility and credit | [`signals/`](src/signals/), [`returns/`](src/returns/), [`risk/`](src/risk/), [`fit/`](src/fit/), [`volatility.rs`](src/volatility.rs), [`correlation.rs`](src/correlation.rs), [`switching/`](src/switching/), [`migration/`](src/migration/), [`survival/`](src/survival/) | [Signals](tests/signals.rs), [risk](tests/risk.rs), [fit](tests/fit.rs), [volatility](tests/volatility.rs), [qualification](tests/qualification.rs) | Forward returns, signal/event studies, predictive regression, VaR backtest/replay, ARCH/distribution/regime fits, GARCH/EGARCH/GJR, DCC, switching/TAR, rating migration, and competing-risks survival |
| Economic systems | [`macro_econ/`](src/macro_econ/) | [Economic systems tests](tests/macro_econ/) | National and regional accounts, balancing, decomposition, value chains, emissions, CES networks, incidence, linear equilibrium and Bellman DP |
| Structural models | [`structural/`](src/structural/) | [Equation, solver and policy tests](tests/structural/) | [Model register](tests/reference/structural_presets.md) and [numerical controls](tests/reference/2026-12-30-structural.md) |
| Schemas and wire examples | [`schema/`](src/schema/) and [registry](src/schema/registry.rs) | [Schema registry tests](src/schema/finance.rs) | Published JSON schemas and canonical wire examples |

### Finding the method behind a result

Open the public function in rustdoc for the method's original references,
then check its input and fit types for the conventions used here. For example,
the [matrix diagnostics](src/numerics/diagnostics.rs) cite Penrose's inverse
identities and explain how the rank cutoff changes the matrix being checked.
The [method decisions](../../docs/decisions/financial/econ/README.md) explain
estimator choices and the [reference cases](tests/reference/EVIDENCE.md) describe
the numerical comparisons.

For the families listed in [CitationMethod](src/citations/types.rs),
[`citations`](src/citations/resolve.rs) can also produce a bibliography.
Pass a fitted source to include supported options such as a covariance
estimator. Supply dataset credits separately and check the returned `unknown`
keys before publishing. The bibliography covers a subset of the methods
documented in rustdoc.

## Policy studies

Run `cargo run -p finstack-quant-econ --example policy_studies` at the
workspace root. The [Rust example](examples/policy_studies.rs) compares
within OLS (4) with IV (3), reports event effects of 6, 8 and 6 with a
treated-cell mean of 6.8, and recovers sharp and fuzzy cutoff effects of
5 and 4. Companion examples are the [Python notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/policy_effects.ipynb)
and the [TypeScript study](../../finstack-quant-wasm/examples/econ-policy-studies.ts).
The notebook plots event effects and cohort support. Each group in this example
has one entity, so Econ withholds estimated intervals and reports the reason
in `unavailable`. The normalized reference retains known zero bounds. The notebook creates
SVG, PNG and PDF figures in memory, reloads a validated panel IV fit and
exports its coefficient table as CSV. To run the TypeScript example against
a built WASM package, use `node finstack-quant-wasm/examples/run-econ-policy-studies.mjs`.

These synthetic designs supply the identifying assumptions. Researchers
must justify those assumptions for their own data.

## Forecasting as releases arrive

Run `cargo run -p finstack-quant-econ --example vintage_forecast`.
The [Rust example](examples/vintage_forecast.rs) uses 35 months of
[synthetic monthly data](examples/vintage_forecast.json) to forecast December
growth. It selects the VAR order by BIC, reconstructs the observed history
from shocks and compares the initial forecast with AR(1) and Kalman estimates.

| Information available | Estimated growth | Change in percentage points |
| --- | ---: | ---: |
| Dec 3 · Original history | 0.4920% | — |
| Dec 17 · Revised November output | 0.5493% | +0.0573 |
| Dec 29 · December survey | 0.4230% | −0.1263 |

The survey changes the estimate by its surprise multiplied by the Kalman
gain. December output of 0.4030% arrives on January 9 and is kept out of
the fits. One observation illustrates how to score forecasts from a common
date. It provides little evidence about which model will forecast best.
The [Python notebook](../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb) plots
the changes and distinguishes uncertainty about the latent state from
uncertainty about the next release.

## Reproducing the numerical checks

From the workspace root, run `mise run rust-test-crate -- finstack-quant-econ`.
`mise run goldens --filter econ` compares the public API with
[external references](../../goldens/data/econ/). Neither command requires an
additional statistics runtime. Fixture metadata record sources, options,
generation commands or tolerances, and the R and Python generators sit beside
the fixtures. The [evidence record](tests/reference/EVIDENCE.md) maps methods to
their reference cases and documents the normalized baseline convention for DiD.
Cargo packages include the [test inputs](tests/data/) and omit the reference
scripts.

To see the [simulation](tests/coverage.rs) output, run
`NEXTEST_SUCCESS_OUTPUT=immediate mise run rust-test-filter -- finstack-quant-econ causal_intervals`.
Each design uses 1,000 draws of 1,200 observations and 95% pointwise
intervals. The following results are from the initial native run.

| Design | Bias | Empirical SD | Mean SE | Coverage |
| --- | ---: | ---: | ---: | ---: |
| Staggered adoption | −0.00407 | 0.11683 | 0.11949 | 95.0% |
| Panel IV, CR0 | 0.00026 | 0.03209 | 0.03131 | 95.4% |
| Panel IV, CR1 | 0.00026 | 0.03209 | 0.03628 | 97.0% |
| Sharp cutoff | −0.01007 | 0.17862 | 0.18097 | 95.3% |
| Fuzzy cutoff | −0.01530 | 0.26135 | 0.26265 | 95.3% |

The two panel rows use identical draws. CR1 counts absorbed effects in
the full rank of 304. With 300 clusters its standard errors exceed CR0 by
the exact theoretical factor `sqrt((300 / 299) × (1199 / 896)) = 1.1587256476890972`
(+15.87%, pinned as `PANEL_IV_CR1_SCALE` in [`tests/coverage.rs`](tests/coverage.rs)).
Coverage is specific to these data-generating processes.

For the [Criterion benchmark](benches/econ.rs), run
`mise run rust-bench-crate -- finstack-quant-econ econ`. The first local
run took about 45 ms for 100,000 observations with ten slopes, 5,000
entities and 20 periods, and 127 ms after dropping about one row in
eleven. The balanced panel took one sweep of the fixed effects. The
90,909-row unbalanced panel took nine. Both retained rank 5,029.

The [bench README](benches/README.md) describes the heap target, which reports the
peak heap of the large cases.

There is currently no Python `econ` benchmark class in
`finstack-quant-py/benchmarks/bench_bindings.py`.

With the optimized web build, run
`node finstack-quant-wasm/benchmarks/econ.mjs balanced_fe` and repeat
with `unbalanced_fe` in a fresh process. On macOS arm64 with Node 26.7,
the medians across ten samples were 152 and 323 ms respectively. WASM
linear memory reached 60,686,336 and 54,853,632 bytes. Each call copied
the predictors and outcome once into WASM, totaling 8,800,000 and
7,999,992 bytes respectively before panel metadata and results. These
measurements use different runtimes and build profiles. A portable
performance budget remains open.

## Applied study validation

[Seeded simulation tests](tests/applied_coverage.rs) use planted slopes and
known null hypotheses. For 800 samples at a nominal 5% rejection rate, the
observed rejection rates were 5.25% for calibration and residual dependence
and 5.75% for equal accuracy. Two-way CR1 intervals covered the planted
slope in 95.375% of samples at a 95% target. These checks apply to the
specified designs. The slower tests draw 250 samples with 99 bootstrap
replications per sample and report 90% pointwise interval coverage.

| Resampling unit | Huber slope | First-quartile slope |
| --- | ---: | ---: |
| Independent row | 88.4% | 89.2% |
| Issuer, three rows per issuer | 89.6% | 91.6% |

```sh
NEXTEST_SUCCESS_OUTPUT=immediate mise run rust-test-filter -- finstack-quant-econ applied_coverage --slow
```

The following local measurements used ten Criterion samples for native
estimates and ten measured calls per Node process for WASM medians on
macOS arm64. Memory growth is the change in linear memory from before
preflight. It excludes host allocations. Timings depend on the build and machine.

| Workload | Rust estimate | Node 24 WASM median | WASM memory growth |
| --- | ---: | ---: | ---: |
| Two-way fixed effects, 100,000 rows | 68.7 ms | 165.3 ms | 53.6 MiB |
| Quantile bootstrap, 99 draws | 68.9 ms | 89.3 ms | 0.25 MiB |
| Huber issuer bootstrap, 99 draws | 7.72 ms | 16.46 ms | 0.063 MiB |
| PCA, 120 rows by 512 series | 5.73 ms | 19.25 ms | 2.06 MiB |
