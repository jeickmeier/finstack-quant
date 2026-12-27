# finstack-quant-features benchmarks

Criterion benchmarks for the `finstack-quant-features` hot paths. The crate sets
`autobenches = false` in [`../Cargo.toml`](../Cargo.toml), so a new file here is inert
until it is added as a `[[bench]]` target. Two targets are registered, both
`harness = false`:

| Target | Scope |
|--------|-------|
| `features_hot_paths` | Absolute cost of each public entry point at one representative panel |
| `features_scaling` | How cost grows with row count, window, cross-section width, and factor count |

The split matches the analytics / cashflows suites. `features_hot_paths` answers
"how expensive is this call"; only `features_scaling` can catch a super-linear
term coming back, and it does so by reporting `Throughput::Elements` so
ns-per-row is comparable across sizes. Flat ns-per-row is linear; rising
ns-per-row is the regression signal.

Every public transform is on a measured path. Ops that share a kernel
(`rolling_sum` with `rolling_mean`, `rolling_max` with `rolling_min`,
`ewma_vol` with `ewma_zscore`) are represented by one case.

## `features_hot_paths` cases

The default panel is 100 names × 252 days (25,200 rows), date-major, ~5%
missing. Rolling windows default to 63; neutralize uses 3 factors.

| Criterion fn | Benchmark ids |
|--------------|---------------|
| `bench_timeseries_linear` | `returns`, `log_returns`, `lag`, `drawdown`, `ewma_mean`, `ewma_zscore` |
| `bench_timeseries_rolling` | `rolling_mean` at w=21 and w=63, `rolling_std`, `rolling_zscore`, `rolling_min` |
| `bench_timeseries_advanced` | `rolling_rank`, `rolling_quantile`, `rolling_skew`, `rolling_sharpe`, `rolling_winsorize`, `rolling_robust_zscore`, `hampel_filter`, `exp_decay_weights` |
| `bench_cross_sectional` | `zscore`, `rank`, `winsorize`, `robust_zscore`, `long_short_weights`, `normal_score` |
| `cross_section::weights_from_rank` | Long-short weighting of fixed rounded ranks, measured separately from ranking and the full panel |
| `panel_transport` | Native and tie-heavy host fixtures, 252 and 504 dates, typed and JSON end to end |
| `bench_multi` | `rolling_corr`, `ewma_corr`, `rolling_beta`, `grouped zscore`, `combine_columns`, `neutralize`, `neutralize::groups+weights`, `neutralize::zscore`, `rolling_regression`, `panel::rank_to_weights`, `risk_scaled_weights`, `cross_sectional winsorize`, `cross_sectional zscore` |
| `bench_panel_pipeline` | typed `transform_panel` and JSON `transform_panel_json` for returns + rolling std + rank |

`lag` is the cheap O(n) baseline after the shared entity/order sort. Compare it
to `rolling_*` to isolate window work from grouping.

## `features_scaling` groups

| Group | Sizes | Measures |
|-------|-------|----------|
| `scaling_returns` | 50 / 100 / 200 / 400 names × 252 days | Sort + O(n) shift must stay linear in rows |
| `scaling_rolling_mean_rows` | 50 / 100 / 200 names × 252, w=63 | Per-row cost of the naive window collect |
| `scaling_rolling_mean_window` | w = 21 / 63 / 126 / 252 at 100 × 252 | Must stay O(n·w) today; incremental mean should flatten this |
| `scaling_rolling_rank_window` | w = 21 / 63 / 126 at 100 × 252 | Sort-per-window; ns/row should grow ~w log w |
| `scaling_hampel_window` | w = 21 / 63 / 126 at 100 × 252 | One in-place sort and a merge of distances in reusable window storage |
| `scaling_zscore_names` | 50 / 100 / 200 / 400 names × 252 | Cross-section width |
| `scaling_grouped_zscore` | 50 / 100 / 200 names × 252 | Composite-key grouping and per-group normalization |
| `scaling_combine_columns` | 2 / 4 / 8 columns at 100 × 252 | Per-cell cost must stay flat |
| `scaling_neutralize_factors` | k = 1 / 2 / 3 / 5 at 100 × 252 | Per-date SVD |
| `scaling_neutralize_groups` | 50 / 100 / 200 names × 252, 10 groups, weighted | Nine 0/1 columns beside three exposures |
| `scaling_pairwise_corr_window` | w = 21 / 63 / 126 at 100 × 252 | Two Vecs collected per row |
| `scaling_ewma_corr_rows` | 50 / 100 / 200 names × 252 | Sort + one state update per row |
| `scaling_rolling_regression_window` | w = 21 / 63 at 50 × 126 | Refit OLS and project the residual every row |
| `scaling_exp_decay_window` | w = 21 / 63 / 126 / 252 at 100 × 252 | Geometric sum rebuilt per row |
| `scaling_partition` | 1 / 2 / 95 / 100 / 1,000 / 10,000 rows per group, 1 to 10,000 groups | Rank, robust z-score, ordinary and risk-scaled normalization |
| `scaling_partition/*/sparse_ties` | 384 groups of 100 with 100, 1 or 0 observations | Alternate constant and sparse groups with exact zero and null controls |
| `scaling_mixed_partitions` | 1 or 1,024 repetitions of five unequal groups | Ordinary, rounded ties, proportional, missing and translated inputs |
| `risk_scaled_weights/reject_precision` | 1,467 reciprocal odd integers | Rejection at the rational precision cap |

## Fixtures

Panel inputs live in [`support/fixtures.rs`](support/fixtures.rs) and are
deterministic — no RNG crate, no clock:

- `synthetic_returns(n, seed)` — splitmix64-style iteration mapped into
  `(-0.02, 0.02)`.
- `iso_dates(n)` — consecutive calendar days from 2020-01-01 as ISO-8601
  strings (the crate's lexicographic clock).
- `feature_panel(n_entities, n_obs, n_factors, seed)` — date-major panel
  (`values`, `levels`, `other`, `volatility`, `entity`, `order`, `time_key`,
  `groups`, `exposures`) with ~5% missing rows so pandas-`skipna` paths run.
- `hot_panel()` — 100 × 252 × 3 factors.

Keep new fixtures deterministic. A seeded generator is a hard requirement here:
benchmark inputs feed the same code paths the correctness tests pin.

## Independent panel controls

The full 100 × 252 hot panel has fixed references in [support/controls](support/controls).
The input streams use SplitMix64 with seeds 42 for signals and 45 for
volatility. Every twentieth observation is absent, leaving 95 distinct
signals per date. The controls were prepared offline with Python rational
arithmetic on the binary64 inputs. Each row in the three panel files is
one date with 100 cells. A dash denotes missing data. Floating-point
references use 16 hexadecimal digits for the binary64 bits.

- `order.txt` gives the zero-based position in the sorted observed sample.
  Each line of `ranks.txt` gives a position, its rounded rank (position
  divided by 94) and its unit-gross centered weight. Centering the exact
  values of the rounded ranks leaves a positive middle weight of
  2.3586152524246062e−20.
- `robust.txt` uses the Type 7 median and median absolute deviation, with
  normal consistency constant 0.6744897501960817.
- `risk.txt` centers the exact signal-to-volatility ratios and divides by
  the sum of absolute centered values.

The preflight checks every cell before timing. Missing cells, ranks, zeros
and signs must match exactly. Nonzero values use a relative tolerance of
8e−15 for scaling and accumulation. The risk weights also allow absolute
error up to 4e−17 (roughly 16 machine epsilons divided by 95) for
cancellation near zero, while still requiring a nonzero result of the
correct sign.

The [host-matched preflights](support/panel_controls.rs) reuse all original
dates and extend the same streams for another 252 observations. The
`*-extra.txt` files hold the additional reference rows. The six
`native-*.txt` input parts each contain 84 dates with fields
`date|signals|volatilities`. Both numerical fields are comma-separated
binary64 round-trip JSON scalars or nulls. Check the decoded inputs against
the seeded Rust panel before timing. The tie-heavy controls repeat the
[transport fixture](../tests/data/panel_transport.json) with independent
time keys. The typed path measures evaluation and result construction.
The JSON path includes decoding and encoding. Both perform complete
result checks outside timing.

The [partition sweeps](support/partition_sweep.rs) use analytical controls.
Pairs at −1 and +1 have median zero and MAD one. With odd width 95,
47 copies of each sign flank a single zero. All nonzero weights have
equal magnitude and the upper rank is 48/94. The rejection case uses
successive odd denominators below 2⁵². An offline exact fraction sum
requires 65,555 denominator bits after 1,466 terms, exceeding the
65,536-bit ceiling before the next addition.

Run the numerical preflights separately from timing:

```sh
mise run rust-bench-crate -- finstack-quant-features features_hot_paths --filter 'rank|robust|risk_scaled_weights|panel_transport|hampel|cap_weights' --test
mise run rust-bench-crate -- finstack-quant-features features_scaling --filter 'scaling_partition|scaling_mixed_partitions|reject_precision' --test
```

## Run

```bash
cargo bench -p finstack-quant-features --bench features_hot_paths
cargo bench -p finstack-quant-features --bench features_scaling
cargo bench -p finstack-quant-features --bench features_hot_paths --bench features_scaling -- --quick
cargo bench -p finstack-quant-features --bench features_hot_paths -- rolling_mean
cargo bench -p finstack-quant-features --bench features_hot_paths --bench features_scaling -- --save-baseline before
cargo bench -p finstack-quant-features --bench features_hot_paths --bench features_scaling -- --baseline before
```

Pass `--bench` explicitly. `cargo bench -p finstack-quant-features -- --sample-size 10`
also launches the lib test harness, which rejects Criterion flags.

Benchmarks are measurement tasks, not gates: they are not run by `mise run rust-test`
(nextest), not by `mise run all`, and not by CI. `mise run rust-lint` and
`mise run rust-fix` do not compile Criterion targets. Workspace-wide measurement goes through `mise run rust-bench` (reduced
sampling, tunable via `FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`,
`FQ_BENCH_MEASUREMENT_TIME`, `FQ_BENCH_NRESAMPLES`), with
`mise run rust-bench-baseline` and `mise run rust-bench-compare` for regression gating
(the compare task fails above a 10% median regression).

Criterion writes to `target/criterion/<id>/report/index.html`; the `mise run rust-bench*`
tasks pass `--noplot`, so run `cargo bench` directly if you want the HTML.

## Conventions when adding a case

- Put a fixed-size case in `features_hot_paths` and a size sweep in
  `features_scaling` when the algorithm can go super-linear (window collect,
  per-row sort, OLS refit, string-key regroup).
- Any sweep must set `group.throughput(Throughput::Elements(n_rows))`.
- Build the panel outside `b.iter`; `black_box` the result so the call is not
  hoisted.
- Both targets set `#![allow(clippy::unwrap_used)]` and `#![allow(clippy::expect_used)]`
  at file scope. Those lints are denied by an inner attribute in
  [`../src/lib.rs`](../src/lib.rs), which covers the library crate only.

## See also

- [`../README.md`](../README.md) — crate overview, public surface, and the
  correctness tests under [`../tests/`](../tests)
- [`../../analytics/benches/README.md`](../../analytics/benches/README.md) —
  the hot-path / scaling split this suite follows
