# Portfolio benchmarks

Criterion benchmarks for the maintained portfolio hot paths: valuation,
selective repricing, cashflows, metrics, attribution, scenario/replay
workflows, sensitivity engines, Rayon thresholds, materialization, book
rollup, reporting analytics, margin aggregation, and LP optimization.

The suite is manifest-driven (`autobenches = false` in
[`../Cargo.toml`](../Cargo.toml)), so a new file under `benches/` does not
expand benchmark runtime unless a matching `[[bench]]` entry is added.

## Layout

| File | Registered bench? | Contents |
|------|-------------------|----------|
| `portfolio_valuation.rs` | yes | Full valuation, entity/multicurrency aggregation, filtering, PV scaling, dependency queries, selective-repricing shapes, `revalue_affected` |
| `portfolio_cashflows.rs` | yes | `aggregate_full_cashflows` ladder (63 / 64 / 250; 3,000 with `FINSTACK_PORTFOLIO_BENCH_XL`) plus `collapse_to_base_by_date_kind` |
| `portfolio_metrics.rs` | yes | `aggregate_metrics` scaling (63 / 64 / 250 / 3,000), distinct qualified CS01 keys (250 / 3,000), combined valuation, and table export |
| `portfolio_attribution.rs` | yes | Parallel, metrics-based, and method-owned attribution controls |
| `portfolio_workflows.rs` | yes | `scenario_pnl` base-valuation reuse and `replay_portfolio` |
| `portfolio_analytics.rs` | yes | Book rollup, primitive exposure, Brinson / Campisi / grid / factor-Brinson / excess-return |
| `portfolio_margin.rs` | yes | `margin::portfolio_margin` over 256 / 1,024 mocked-marginable positions |
| `portfolio_optimization.rs` | yes | `optimization::optimize` on 32 / 64-bond books |
| `sensitivity_simulation.rs` | yes | Full-repricing grids, delta-based sensitivities, `FactorModel::analyze` / `factor_stress`, parametric and Monte Carlo decomposition |
| `parallel_thresholds.rs` | yes | Historical position risk report (tail decomposition and stress attribution) at 400 / 500 / 600 positions |
| `materialization.rs` | yes | `Portfolio::from_materialization` / `validate_materialization` plus absolute latency gates |
| `bench_common.rs` | no | Shared fixture builders, pulled in with `#[path = "bench_common.rs"] mod bench_common;` |
| `materialization_fixtures.rs`, `materialization_gate.rs` | no | Fixture builders and percentile/gate logic used only by `materialization.rs` |
| `support/rates.rs` | no | IRS fixture helper |
| `support/validity.rs` | no | Untimed output assertions for valuation and metrics benchmarks |

## Run

```bash
mise run rust-bench                                   # whole workspace, reduced timing
cargo bench -p finstack-quant-portfolio               # this crate, full Criterion timing
cargo bench -p finstack-quant-portfolio --bench portfolio_valuation
cargo bench -p finstack-quant-portfolio -- --quick
cargo bench -p finstack-quant-portfolio -- --save-baseline my_baseline
cargo bench -p finstack-quant-portfolio -- --baseline my_baseline
```

`mise run rust-bench` overrides Criterion sample size and timing via
`FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`, `FQ_BENCH_MEASUREMENT_TIME`,
and `FQ_BENCH_NRESAMPLES`.

## Default matrix and opt-in extensions

The default matrix keeps the large workflows bounded. The shared market supplies
synthetic published CPI history separately from its projection curve. Its TIPS
use an unlagged, linearly interpolated index; inflation swaps elect their own
three-month lag and step interpolation.

- `portfolio_valuation` PV scaling: 63 / 64 / 250 / 3,000 positions. The 63/64
  pair tracks the former parallel threshold. The current automatic pricing
  threshold counts distinct instruments that need a new price.
- `portfolio_selective_repricing_3000` compares a full PV control with
  repricing 3,000 deposits after no change, discount curve shifts affecting
  3% / 25% / 50% / 100% of positions, or an EUR/USD move from 1.10 to 1.15
  that changes only the 1,500 EUR conversions. `dirty_03pct_dv01` includes
  DV01 on the 3% curve shift. Before timing, each selective case verifies
  the exact affected indices and which PVs moved from the prior, then checks
  native and base PVs, FX rates, metrics and totals against a full reprice.
- `portfolio_shared_lots_250` prices 50 instruments held in different quantities
  across five funds, both in full and after an AAPL spot move from $150 to $155.
  The control reprices each lot with its own copy of the instrument.
- `portfolio_affected_positions_3000` measures dependency lookup separately
  from pricing. The equity book has one spot per position, interleaved dividend
  groups and a shared discount curve. Each query checks the exact ordered rows.
- `portfolio_metrics_qualified` injects one unit of synthetic CS01 per instrument
  after a successful PV valuation. It measures aggregation across distinct keys,
  including quantity scaling and FX conversion. It does not time credit pricing.
- `portfolio_book_rollup` covers both the entire hierarchy and one desk from
  a 3,000-position valuation. The grid attribution cases cover 20 occupied
  cell/sector pairs in a 10 × 20 grid and all 220 pairs in an 11 × 20 grid.
- `portfolio_attribution`: 40 / 120 / 250 positions (40 / 120 for the
  method-owned controls).
- `portfolio_workflows` scenario P&L: 120 positions, 1 / 10 / 100 scenarios.
- `portfolio_workflows` replay: 40-position book, 20 and 250 snapshots.

Two environment flags widen it:

```bash
FINSTACK_PORTFOLIO_BENCH_FULL=1 \
FINSTACK_PORTFOLIO_BENCH_XL=1 \
cargo bench -p finstack-quant-portfolio
```

- `FINSTACK_PORTFOLIO_BENCH_FULL=1` (read by `portfolio_workflows.rs`) adds the
  3,000-position scenario-P&L case and the 300-position replay book.
- `FINSTACK_PORTFOLIO_BENCH_XL=1` (read by `portfolio_valuation.rs`) adds the
  25,000-position PV control, which materially increases Criterion setup and
  measurement time.

`bench_common::create_institutional_portfolio` builds the multi-entity fixture
used by most groups: deposits, bonds, interest-rate swaps, inflation-linked
bonds and inflation swaps, convertibles, repos, swaptions, equities and equity
options, variance swaps, FX spot and options, CDS, CDS options, CDS tranches,
and structured credit (CLO). Read
`bench_common.rs` for the exact composition before quoting a number from these
benchmarks.

`portfolio_valuation` and `portfolio_metrics` require successful canonical
pricing, including their PV-only controls. The standard-risk cases request the
standard menu (`dv01` where supported) with `strict_risk = true`. Each selected
case has an untimed preflight checking position counts, finite PVs and requested
metrics, currencies, `risk_metrics_complete`, and the absence of `risk_error`
and `degraded_positions`. Metric aggregation additionally rejects skipped
non-finite values; table exports check their expected row counts. Errors remain
fatal during measured calls, so PV-only fallback cannot produce a successful
risk timing. Fixture construction and preflight occur only inside selected
Criterion cases and remain outside the measured operation.

The `portfolio_metric_enrichment` group prices the same 16 deposits with
`strict_risk = false`. The `complete_dv01` case requires a nonzero DV01 at
every position. The `withheld_no_history` case adds historical VaR without
the required history. It checks that every position reports the failed VaR
and withheld DV01 and retains its independently measured canonical mark.

## Valuation trace

The `valuation_trace` group in `portfolio_valuation` measures the 250-position
book, the same book with the two tranches moved apart, the other 248 positions,
standalone product groups and targeted risk menus. It also times aggregation
on a precomputed result. The checks in [trace.rs](support/trace.rs) require
17 product types, 164 deposits, 247 DV01-bearing positions and the same marks
and measures after reordering. The full and subset timings use different
amounts of concurrency. Their differences measure elapsed time for those
workloads and cannot be added to obtain CPU shares.

The bond and tranche cases exercise two grids. The unsuffixed bucketed cases
use 11 tenors ending at 10Y. The `_default` cases use the standard grid
through 30Y. The market has explicit positive 30Y factors so the whole
triangular shock is defined. Before timing, each qualified key is checked
against two independent PV-only valuations at ±1 bp. A test in the core
discount curve suite separately covers invalid linear extrapolation.

`portfolio_selective_evidence` compares reused results with fresh portfolio
valuation after a linked curve change, a grid change or no change.
`portfolio_metric_enrichment` separates normal DV01 from an intentionally
withheld risk batch. The latter checks that the original base mark survives.

```sh
RAYON_NUM_THREADS=4 mise run rust-bench-crate -- finstack-quant-portfolio portfolio_valuation --filter '^valuation_trace/' --test
RAYON_NUM_THREADS=4 mise run rust-bench-crate -- finstack-quant-portfolio portfolio_valuation --filter '^valuation_trace/' --save-baseline trace-t4
# Repeat against the candidate using the same compiler, profile and fixtures.
RAYON_NUM_THREADS=4 mise run rust-bench-crate -- finstack-quant-portfolio portfolio_valuation --filter '^valuation_trace/' --baseline trace-t4
```

Repeat with one worker and a distinct baseline name for the serial comparison.

## Materialization bench

`materialization.rs` is not a pure Criterion bench: before the Criterion groups
run, it takes p95 acceptance samples and **asserts** that cold fixture A stays
under a 1,000 ms hard gate (`COLD_HARD_LIMIT_MILLIS` in
`materialization_gate.rs`, alongside the 500 ms cold and 250 ms warm
engineering targets). Fixture A is 5,000 unique instrument artifacts over 5,000
positions; fixture B is 5,000 positions sharing 50 artifacts, which is the
cache-hit case.

Environment variables it reads:

| Variable | Effect |
|----------|--------|
| `FQ_MATERIALIZATION_P95_SAMPLES` | Acceptance sample count (minimum 100 unless smoke mode) |
| `FQ_MATERIALIZATION_SMOKE=1` | Permit a sample count below the acceptance minimum |
| `FQ_MATERIALIZATION_RAW_OUTPUT` | Write raw per-sample timings and phase counters to this JSON path |
| `FQ_MATERIALIZATION_CRITERION_DIR` | Criterion output directory (default `target/materialization-criterion/criterion`) |

The release workflow drives it through mise rather than by hand:

```bash
scripts/benchmarks/materialization_bench.sh fixtures        # regenerate deterministic fixtures
scripts/benchmarks/materialization_bench.sh rust-compare    # compare against the checked-in baseline
scripts/benchmarks/materialization_bench.sh rust-baseline   # re-establish the baseline (guarded)
scripts/benchmarks/materialization_bench.sh doc-check       # verify tracked digests and baselines
```

The tracked record lives in
[`benchmarks/MATERIALIZATION_BENCHMARKS.md`](../../../benchmarks/MATERIALIZATION_BENCHMARKS.md).

## Results

HTML reports: `target/criterion/<group>/report/index.html`.

```bash
open target/criterion/portfolio_pv_scaling/report/index.html
```

`materialization` is the exception — it writes to
`target/materialization-criterion/criterion` unless
`FQ_MATERIALIZATION_CRITERION_DIR` says otherwise.

Release builds only; timings vary by hardware. Use `--quick` while iterating.
