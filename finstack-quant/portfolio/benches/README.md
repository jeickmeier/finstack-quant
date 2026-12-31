# finstack-quant-portfolio benchmarks

Eleven Criterion targets and one heap target, `memory`, for
`finstack-quant-portfolio`. The [manifest](../Cargo.toml) declares them with
`harness = false` and turns off automatic benchmark discovery, so a new file needs a
`[[bench]]` entry.

By default the Criterion targets register 271 cases:

| Target | Cases | Measures | Sizes |
| --- | ---: | --- | --- |
| `portfolio_valuation` | 92 | Full valuation, entity and multi-currency totals, dependency queries, selective repricing, shared lots, each product class and risk menu by itself | Books of 63 to 3,000 positions |
| `portfolio_metrics` | 9 | `aggregate_metrics`, valuation with aggregation, table export | 63 to 3,000 positions |
| `portfolio_cashflows` | 4 | Full cashflow ladder, collapse to the base currency | 54, 55 and 231 positions |
| `portfolio_attribution` | 10 | Parallel, metrics-based, waterfall and Taylor P&L attribution | 40, 120 and 250 positions |
| `portfolio_workflows` | 10 | `scenario_pnl` one by one and in a batch, `replay_portfolio` | 1, 10 and 100 scenarios; 20, 60 and 250 daily snapshots |
| `portfolio_analytics` | 51 | Book rollup, primitive exposure, Brinson, Campisi, grid and factor attribution, excess return, linked returns | 64 to 3,000 positions; 126 and 252 days |
| `portfolio_margin` | 4 | Margin aggregation, SIMM curvature by expiry | 256 and 1,024 term repos; 16 and 64 factors |
| `portfolio_optimization` | 66 | `optimize` on a bond book, each step of a capital allocation | 32 and 64 bonds; 1 to 8 strategies |
| `sensitivity_simulation` | 18 | P&L profiles and factor sensitivities by repricing, factor stress, factor-model analysis, variance decomposition | 256 and 1,024 positions; 1, 24 and 64 factors |
| `parallel_thresholds` | 3 | Historical position risk report | 400, 500 and 600 positions by 4,000 scenarios |
| `materialization` | 4 | `Portfolio::from_materialization` cold and warm, `validate_materialization` | 5,000 positions |

List a Criterion target's case names with `cargo bench -p finstack-quant-portfolio --bench <target> -- --list`.

## Run

```sh
mise run rust-bench-crate -- finstack-quant-portfolio portfolio_valuation
mise run rust-bench-crate -- finstack-quant-portfolio portfolio_valuation --filter '^valuation_trace/'
mise run rust-bench-crate -- finstack-quant-portfolio portfolio_metrics --test
```

Two environment variables add large cases that take long to set up and measure:

| Variable | Adds |
| --- | --- |
| `FINSTACK_PORTFOLIO_BENCH_FULL=1` | `portfolio_workflows`: scenario P&L on 3,000 positions and replay of a 300-position book |
| `FINSTACK_PORTFOLIO_BENCH_XL=1` | `portfolio_valuation`: 25,000 positions; `portfolio_cashflows`: a book built with 3,000 |

## Inputs and checks

Every input is built in code and a bench reads no file. `bench_common.rs` holds the
market and the mixed book that six Criterion targets and `memory` share. `support/`
holds the other inputs that `memory` shares with a timed case. About 30% of the book
is deposits, bonds, swaps, equities, equity options and CDS in equal numbers. Two or
three positions of every other class follow: repos, FX spot and options, swaptions,
CDS options and tranches, variance swaps, inflation-linked bonds and swaps, CLOs and
convertibles. USD deposits fill the rest. Read the file before you quote a number.

Some targets leave out classes that their call does not support:

- `portfolio_cashflows` leaves out options, which have no cashflow schedule. Its
  ids give the number of positions that remain.
- `portfolio_attribution` and `portfolio_workflows` leave out credit, except in
  `portfolio_scenario_pnl_scale`. Spread risk needs a hazard curve with par quotes,
  and the one in the shared market has none.
- `metrics_attribution` in the replay group also leaves out the three convertibles.
  They take about 90% of an attribution step.

What a bench asserts before timing is that the case is set up as intended: a call
succeeds, a requested metric is present, a position is or is not degraded. It does
not check results. Those checks are in the crate's tests and in
[`goldens/`](../../../goldens/README.md) (see
[ADR 0051](../../../docs/decisions/project/0051-goldens-harness.md)).

## What the cases compare

- **Scheduling:** `portfolio_simple_pv` prices 15, 16 and 17 deposits, on both sides
  of the size at which pricing runs in parallel. The threshold counts distinct
  instruments that need a new price.
- **Selective repricing:** `portfolio_selective_repricing_3000_10_knots` reprices
  3,000 deposits after a curve shift that affects 3%, 25%, 50% or 100% of them, after
  an EUR/USD move, and after no change. `full_control` prices all of them.
- **Dependency lookup:** `portfolio_affected_positions_3000` times the lookup alone,
  on equities with a spot each, eight dividend yields and one curve.
- **Shared lots:** `portfolio_shared_lots_250` holds the same 50 instruments in five
  funds, priced in full and after an equity move.
- **Withheld risk:** `portfolio_metric_enrichment_10_knots` prices 16 deposits with
  DV01, and with a historical VaR request that fails and withholds the DV01.
- **Qualified keys:** `portfolio_metrics_qualified` aggregates one spread risk key
  for each bond of a book. Pricing is outside the timed loop.

`valuation_trace` splits the 250-position book by product class and by risk menu. Each
subset runs with a different amount of concurrency, so the differences are not shares
of CPU time. The bucketed cases use 11 tenors up to 10 years, and the `_default` cases
use the standard grid up to 30 years. To compare serial and parallel times, run the
group with `RAYON_NUM_THREADS=1` and with a higher count, and save a baseline under a
different name for each.

## Materialization

`materialization` also takes p95 samples before its Criterion groups, and fails if
cold fixture A takes 1,000 ms or more. The limits are in `materialization_gate.rs`.
Fixture A has 5,000 instruments in 5,000 positions. Fixture B has 50 instruments in
5,000 positions, so most lookups hit the cache.

| Variable | Effect |
| --- | --- |
| `FQ_MATERIALIZATION_P95_SAMPLES` | Number of p95 samples, at least 100 unless in smoke mode |
| `FQ_MATERIALIZATION_SMOKE=1` | Allows fewer samples |
| `FQ_MATERIALIZATION_RAW_OUTPUT` | Writes the raw samples and phase counters to this JSON path |
| `FQ_MATERIALIZATION_CRITERION_DIR` | Criterion output directory, by default `target/materialization-criterion/criterion` |

```sh
scripts/benchmarks/materialization_bench.sh fixtures        # write the fixtures
scripts/benchmarks/materialization_bench.sh rust-compare    # compare with the recorded baseline
scripts/benchmarks/materialization_bench.sh rust-baseline   # record a new baseline
scripts/benchmarks/materialization_bench.sh doc-check       # check the recorded digests
```

[`benchmarks/MATERIALIZATION_BENCHMARKS.md`](../../../benchmarks/MATERIALIZATION_BENCHMARKS.md)
holds the recorded results. Changing `materialization_fixtures.rs` changes its digests.

## Memory

`memory` reports the peak heap bytes and the number of allocations of five large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `portfolio_pv_scaling/3000pos` | `value_portfolio`, prices of the mixed book of 3,000 positions |
| `portfolio_metrics_qualified/3000pos` | `aggregate_metrics`, one spread risk key for each of 3,000 bonds |
| `portfolio_cashflows_full/231pos` | `aggregate_full_cashflows`, 231 positions |
| `full_repricing_pnl_profiles/compute_pnl_profiles/1024p_x_24f` | `compute_pnl_profiles`, 1,024 positions by 24 factors |
| `portfolio_optimization/64bonds` | `optimize`, 64 bonds |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-portfolio > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-portfolio > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Timings

Apart from materialization, the repository holds no timings of these targets.
Criterion writes them to `target/criterion/`. Use `--save-baseline <name>` and
`--baseline <name>` to compare two revisions.
