# finstack-quant-analytics benchmarks

Criterion benchmarks for the `finstack-quant-analytics` hot paths. The crate sets
`autobenches = false` in [`../Cargo.toml`](../Cargo.toml), so a new file here is inert
until it is added as a `[[bench]]` target. Three targets are registered
(`harness = false`, Criterion owns `main`): `analytics_hot_paths` (absolute
cost at one size), `analytics_scaling` (how cost grows with series length
or matrix dimension) and `analytics_coverage` (the remaining `Performance`
metrics, at one size and across sizes).

Most cases are driven through [`Performance`](../src/performance/mod.rs), the crate's
canonical public entry point. The scaling target also directly benchmarks
`regression::constrained_least_squares` and core's
`math::linalg::nearest_correlation` repair helper, which
`Performance::correlation_matrix` calls. Almost every per-metric building block remains
`pub(crate)` and is not a benchmark surface.

## Cases

`analytics_hot_paths.rs` uses top-level `c.bench_function` calls rather than
`benchmark_group`, so each id below is its own Criterion directory.

| Criterion fn | Benchmark ids |
|--------------|---------------|
| `bench_tail_risk` | `Performance::value_at_risk 2.5k`, `Performance::expected_shortfall 2.5k`, `Performance::value_at_risk 100k`, `Performance::expected_shortfall 100k` |
| `bench_return_based` | `Performance::volatility 2.5k`, `Performance::sharpe 2.5k` |
| `bench_drawdown` | `Performance::get_drawdown_series 10k` copies the cached path. `max_drawdown 10k` validates and reduces the same seed-11 history from returns. |
| `bench_performance` | `Performance::new 750x2 daily` (construction from price levels), `Performance::sharpe 750x2`, `Performance::value_at_risk 750x2` |
| `bench_rolling_greeks` | `Performance::rolling_greeks 2.5k window=63` |
| `bench_multi_factor_greeks` | `Performance::multi_factor_greeks 2.5k k=3` — OLS against three factor columns |
| `bench_correlation_matrix` | `Performance::correlation_matrix 1k x 50` |
| `bench_period_stats` | `Performance::period_stats 2.5k monthly` |

The 2.5k / 100k pair in `bench_tail_risk` is this target's only size sweep; it exists because
the tail metrics sort, so per-observation cost is expected to grow with `n log n`.

`analytics_coverage.rs` times the other metrics under `Performance::*` ids and
sweeps ten of them under `scaling_*` groups. Before any timing it compares
seeded results with fixed values calculated separately in NumPy.

## Fixtures

The benchmark targets share deterministic inputs from
[`support/fixtures.rs`](support/fixtures.rs) — no RNG crate, no clock:

- `synthetic_returns(n, seed)` — a splitmix64-style iteration mapped into
  `(-0.02, 0.02)`.
- `synthetic_dates(n)` — consecutive calendar days from 2020-01-01 via
  `Date::next_day`.
- `perf_from_returns(n, seed)` — single-ticker return panel through
  `Performance::new` at `PeriodKind::Daily`.
- `perf_panel(n_obs, n_tickers, seed)` — multi-ticker panel where column 0 (`T0`) is the
  benchmark ticker; used by the rolling-greeks, multi-factor, and correlation cases.
- `near_correlation_needs_repair(n)` — an indefinite correlation-shaped matrix used by
  the scaling target's repair benchmark.
- `constrained_ls_inputs(n_assets, n_factors)` — full-rank exposures, returns, and
  weights used by the scaling target's constrained-regression benchmark.

Keep new fixtures deterministic. A seeded generator is a hard requirement here, not a
style preference: benchmark inputs feed the same code paths the correctness tests pin.

## Independent rolling controls

The [rolling harness](support/rolling.rs) compares every generated seed-17 input
to its frozen word in [part 1](support/seed17_1.hex) or [part 2](support/seed17_2.hex).
Each part contains 20,000 values. The four `support/daily_w63_*.csv` files contain all 39,938 daily
Sharpe and annualized sample volatility pairs for seed 17, W63. Read them
in numeric order. The first three files contain 10,000 pairs each. Shorter
histories use the same prefix. The exact binary64 input words, rendered as
16 lowercase hex digits plus LF each, have SHA-256
`97e906c70234961b5ada1dbf626576971acb7480bd649ac770a1d14d25c38dc7`.
The concatenated CSV digest is
`9b36877e4844c3658d1c48460b8f5e8ee9d8768e3f20ed97213dfb4d8451106c`.

Offline Python Decimal calculations at 90 significant digits used the
exact binary64 inputs, arithmetic mean, sample SD with divisor W−1 and
the geometric daily equivalent of the binary64 annual cash rate 0.02.
Each window was evaluated independently with a second pass over deviations.
Sharpe uses mean excess over sample SD. Both outputs use √252 annualization.
The CSV stores the nearest binary64 values. Daily labels start at 2020-03-04.
Existing checks at the 21 selected dates retain their tighter cancellation
bounds. Full-series controls use an absolute 1e−12 bound for ordinary values,
3e−14 below 0.01 and a relative 4e−15 for tiny cancellation witnesses and
large outlier volatility. Exact zero checks include the sign. Every preflight
also checks the three-return tiny daily witness through
both the scalar and the rolling API against a fixed value of
5.291502622129181e−18 with an absolute error at most 2e−32.

The `scaling_rolling_risk` cases use [periodic_risk.csv](support/periodic_risk.csv)
with the same offline method, zero cash and the explicit eight-return pattern
in the benchmark. Each of the eight widths has eight rows giving the width, Sharpe and
volatility for each possible starting offset. The controls repeat over
2,500, 40,000 and 250,000 observations. Other 126-row outlier cycles use
the same method with the ordinary and contaminated reference pairs
embedded in the harness. Each periodic control declares its period, phase and
final partial period. Complete controls require an exact row count.

The [transition worksheet](support/eviction.csv) records daily inputs, annual
cash, opening date, complete dated outputs and both metric columns in 68
requests. The pipe-delimited arrays are in chronological order. Each row uses
consecutive days, one active ticker and 252 observations per year. The W4
and W63 paired cases start on 2023-12-31, with the return 1.1 on 2024-01-01.
The isolated windows keep their original labels. Prefix cases end their
last outlier on the same date. Other cases cover one-ULP spreads, a squared
scale ratio below the binary64 range, cancellation, signs and constant risk.
NaN requires an undefined result, infinity requires its original sign, and
subnormal targets require exact bits. For the new translated samples above
1e16, the spacing already exceeds 1e−12 so the relative bound is 4e−15.

The [reset worksheet](support/reset_risk.csv) contains eight complete records
with 12,291 outputs each. Input symbols `0`, `1` and `2` denote zero,
0.00006103515625 and 1.1. Each output letter indexes a stored pair of
references, starting at A. Every position has its own letter. The original
shock positions are zero-based return indices 1,022, 4,094, 7,167, 10,238,
10,239, 10,241 and 10,242. They exercise evictions around the reset schedule
and repeated transitions after long ordinary runs. The separate overlong
case checks empty values and dates for both metrics.

For the new controls an offline Decimal worksheet with 800 significant
digits used the original binary64 observations and cash rate. It converted
annual cash by geometric compounding, calculated each window's centered
sample variance and mean excess independently, then rounded the annualized
outputs to binary64. Identical multisets in the reset worksheet share a pair.
No statistical result is computed by the fixture loader.

All rolling throughput uses completed windows per second. Scalar throughput
uses input returns per second. The empty cases report latency per call only.
The historical seed-17 Sharpe benchmark used input returns per second.

Run the rolling controls through the same public calls as the timed cases.

```sh
mise run rust-bench-crate -- finstack-quant-analytics analytics_scaling --filter 'scaling_rolling_(risk|sharpe|volatility|transition|reset|empty)' --test
```

## Run

```bash
cargo bench -p finstack-quant-analytics --bench analytics_hot_paths
cargo bench -p finstack-quant-analytics --bench analytics_scaling
cargo bench -p finstack-quant-analytics --bench analytics_coverage
cargo bench -p finstack-quant-analytics --bench analytics_hot_paths -- --quick
cargo bench -p finstack-quant-analytics -- value_at_risk        # filter by id substring
cargo bench -p finstack-quant-analytics -- --save-baseline before
cargo bench -p finstack-quant-analytics -- --baseline before
```

Benchmarks are measurement tasks, not gates: they are not run by `mise run rust-test`
(nextest), not by `mise run all`, and not by CI. `mise run rust-lint` and
`mise run rust-fix` do not compile Criterion targets. Workspace-wide measurement goes through `mise run rust-bench` (reduced
sampling, tunable via `FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`,
`FQ_BENCH_MEASUREMENT_TIME`, `FQ_BENCH_NRESAMPLES`), with
`mise run rust-bench-baseline` and `mise run rust-bench-compare` for regression gating
(the compare task fails above a 10% median regression).

Criterion writes to `target/criterion/<id>/report/index.html`; the `mise run rust-bench*`
tasks pass `--noplot`, so run `cargo bench` directly if you want the HTML.

## See also

- [`../README.md`](../README.md) — crate overview, public surface, and the correctness
  tests under [`../tests/`](../tests)
- [`../../core/benches/README.md`](../../core/benches/README.md) — core numerics
  benchmarks. Note that the core primitives analytics actually calls
  (`math::stats::quantile`, `math::summation`, `math::special_functions`,
  `math::linalg`) have no dedicated core bench target, so their cost surfaces here
  through `Performance` rather than there.
