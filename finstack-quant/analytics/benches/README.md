# finstack-quant-analytics benchmarks

Three Criterion targets and a `memory` target, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets `autobenches = false`, so a new file here is
inert until it is added as a `[[bench]]` target.

| Target | Measures | Sizes |
| --- | --- | --- |
| `analytics_hot_paths` | Absolute cost of the most used calls | 2,500 daily returns, two price paths of 750 days, and 50 tickers over 1,000 days for the correlation matrix |
| `analytics_scaling` | Growth with history length or matrix dimension | See below |
| `analytics_coverage` | The other `Performance` metrics at 2,500 daily returns, and ten more sweeps | Histories of 252, 1,260 and 2,520 days |

```sh
mise run rust-bench-crate -- finstack-quant-analytics analytics_hot_paths
```

Most cases go through [`Performance`](../src/performance/mod.rs), the public
entry point of the crate. Every input is built in the bench. The results are
checked in the crate's tests and in [`goldens/`](../../../goldens/README.md).

## `analytics_scaling`

| Group | Sizes |
| --- | --- |
| `scaling_value_at_risk`, `scaling_expected_shortfall`, `scaling_from_returns`, `scaling_cumulative_returns`, `scaling_rolling_greeks`, `scaling_drawdown_details`, `scaling_period_stats`, `scaling_multi_factor_greeks` | 252, 1,260 and 2,520 days: one, five and ten years |
| `scaling_rolling_risk` | Sharpe and volatility over windows of 21, 63 and 252 days, on each history longer than the window |
| `scaling_rolling_cash_fund` | The same two metrics over 63 days on a cash fund with one 2% loss a year |
| `scaling_correlation_matrix` | 10, 25, 50 and 100 tickers over 1,000 days |
| `scaling_nearest_correlation` | 20, 40, 60 and 80 factors, on a matrix that is not positive definite |
| `scaling_constrained_least_squares` | 50 assets by 4 factors up to 2,000 by 8 |

Read the time per element across sizes. Flat is linear, and rising means a
super-linear term. Value at risk and expected shortfall sort, so they may rise
as `n log n`.

The cash fund costs many times an ordinary history of the same length. Its
volatility is far below 1%, where the rolling kernels often fall back to exact
arithmetic.

## Memory

The `memory` target reports the peak heap bytes and the number of allocations of
one call, for five large cases of `analytics_scaling`. Each line has the id of
the timed case.

```sh
mise run rust-bench-memory -- finstack-quant-analytics
```

| Case | Measured call |
| --- | --- |
| `scaling_from_returns/2520` | `Performance::new`, one ticker over ten years |
| `scaling_rolling_risk/sharpe_w252/2520` | `rolling_sharpe` over one-year windows |
| `scaling_rolling_greeks/2520` | `rolling_greeks` over 63-day windows |
| `scaling_correlation_matrix/100` | `correlation_matrix` of 100 tickers over 1,000 days |
| `scaling_constrained_least_squares/2000x8` | `constrained_least_squares`, 2,000 assets by 8 factors |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-analytics > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-analytics > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Fixtures

| File | Contents |
| --- | --- |
| [`support/fixtures.rs`](support/fixtures.rs) | Seeded daily returns between -2% and 2%, consecutive calendar dates from 2020-01-01, and the panels built from them |
| [`support/exposures.rs`](support/exposures.rs) | Exposures, returns and weights for constrained least squares |
| [`support/histories.rs`](support/histories.rs) | The three history lengths |
| [`support/prices.rs`](support/prices.rs) | Price paths compounded from the seeded returns |

The columns of a panel are independent, so their correlations are near zero.

## Adding a case

- Put a case with one size in `analytics_hot_paths` or `analytics_coverage`, and
  a sweep of a call whose cost can grow faster than its input in
  `analytics_scaling`.
- Build the panel outside `b.iter`, from a seed. Give a sweep at least three
  sizes, each one a desk would meet, and set its throughput.

Benches are measurements, not gates. No gate stage compiles them, so lint them
after a change:

```sh
mise run rust-lint-crate -- finstack-quant-analytics --benches
```
