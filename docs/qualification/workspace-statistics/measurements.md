# Measurement record

**Exploratory.** The [case comparison](comparisons.csv) pairs identical Criterion IDs. A ratio is later time divided by earlier time, in nanoseconds per invocation. Blank cells indicate no observation. Matching a label alone cannot establish identical work or numerical validity. In particular the oldest implementations did not uniformly preflight outputs. There is no approved regression disposition.

## Reproduction

- Same arm64 macOS 27.0 machine, build 26A428, rustc 1.100.1 (20ddd0171 2026-11-25). Independent source archives and build directories. Older archived toolchain pins were set to the common installed compiler. No production changes were applied to historical trees. Default package features, Cargo bench profile, no allocator override, `RAYON_NUM_THREADS=1`.
- `mise run rust-bench-crate -- finstack-quant-<package> <target> --filter <expression> --save-baseline <revision>` in each archive. Set `FQ_BENCH_SAMPLE_SIZE=10`, `FQ_BENCH_WARM_UP_TIME=1`, `FQ_BENCH_MEASUREMENT_TIME=1`, `FQ_BENCH_NRESAMPLES=1000`. Group overrides and slow samples may change sample size or duration. [Raw observations](criterion.csv) preserve actual counts, iterations, total nanoseconds in sample order, estimator, mean, median, throughput units and 95% confidence intervals. Each sample's iteration count applies to the total in the same position.
- [Target ledger](targets.csv) records all requested package targets with main and supplemental counts. A failed preflight or no match in the main run does not exclude independently sampled filters. [Manifest](manifest.json) includes exact filter expressions, lock hashes, per-target harness hashes, references, dev artifacts and changed source paths. Benchmark tree hash uses sorted relative paths, each encoded as its SHA-256, two spaces, path and LF. Archived historical Analytics harness hashes include the standalone drawdown probe added after the initial hot path runs.
- The four comparisons are the original consolidation (2c9163ca83 → ccbfeac671), incremental since review (4c17dc0f90 → candidate), cumulative (2c9163ca83 → candidate) and local changes (4e893ebba9 → candidate). Git tracked deltas before including new files were 477 files (+39,640/−15,821), 5,052 (+610,093/−263,040), 6,247 (+943,052/−388,634) and 22 (+419/−74) respectively. These include unrelated intervening work. Newly added benchmark scripts and this evidence directory are separate.
- Builds and other benchmarks overlapped. CPU utilization, clock and scheduling were uncontrolled. No absolute regression threshold was registered before observing timings. There is no basis for a speed guarantee. Native `time -l` could not obtain the system clock rate. No native Criterion RSS, allocation counts, operation profiles or quiet-machine repeats are inferred. Where a revision lacks a workload, adding two unmatched rows would not resolve the missing comparison.

### Comparability limits

- The original three FX harnesses supplied a USD/USD identity quote that the archived API rejected. Removing that quote from the isolated setup allowed the two-year benchmark to run. Its opening spot convention still differs from today's released observation. Those results do not form a speed comparison.
- The first three trees have no equivalent allocation or linked-return benchmark groups. The `ccbfeac671` Portfolio analytics harness also failed compilation with nine type errors. The `4c17dc0f90` harness stopped at an unrelated ROOT valuation check at line 128. No expected valuation was changed.
- Measurements span implementation steps. The candidate Features runs were repeated after the final quotient optimization. Initial Core and Analytics samples predate some edits to separate exact quotient paths. The [six additional rounds](repeats.csv) use the final source for the selected candidate controls. No claim is made that the first pass used one final binary across all packages.
- The [intermediate samples](before-power-of-two.csv) capture the cost of resolving all uncertain centers with rational arithmetic. If every volatility is a power of two and the aligned values are normal or exactly zero, division only shifts exponents. The existing dyadic center then suffices. Underflow on alignment still requires the full calculation.

## Results on repeated work

The first pass has 658 observations for 253 distinct labels. Across the four comparisons in order, 52, 52, 51 and 248 labels could be paired. All 16 candidate targets produced samples. The [target ledger](targets.csv) retains the three failed historical targets and missing matches. The final Features pass used the updated arithmetic.

The [180 repeat observations](repeats.csv) cover alternating orders on three trees. Odd rounds started with the reviewed revision and ended with the candidate, even rounds reversed that order. The Features subset only ran on the starting checkout and candidate. The first three rounds overlapped workspace and web builds. Rounds 4–6 began after those builds and overlapped Python wheel compilation. The table gives **medians of the three Criterion point estimates for rounds 4–6**, in µs per call. The contrast between groups quantifies the risk of drawing conclusions from the initial run. For example, candidate drawdown took 236–337 µs in rounds 1–3 and 103–108 µs in rounds 4–6.

| Public operation | Reviewed 4c17dc0f90 | Checkout 4e893ebba9 | Candidate |
| --- | ---: | ---: | ---: |
| Scalar annual volatility, 2,500 | 1.531 | 14.304 | 13.871 |
| Scalar Sharpe, 2,500 | 1.536 | 70.585 | 71.100 |
| Drawdown from 10,000 returns | 22.449 | 102.513 | 102.972 |
| Three-factor sensitivities, 2,500 | 1,148.239 | 2,031.404 | 2,027.158 |
| Inverse risk 100×252 | — | 497.850 | 526.364 |
| Inverse risk 100×504 | — | 1,068.725 | 1,119.331 |
| Odd symmetric partitions 95×128 | — | 239.554 | 269.197 |
| Even symmetric partitions 100×128 | — | 229.899 | 226.689 |
| Sparse and tied partitions | — | 357.660 | 307.997 |
| Ratios tied after rounding | — | 12.547 | 10.270 |
| One-ULP signal difference | — | 0.151 | 0.155 |
| Subnormal control | — | 0.183 | 0.181 |
| Capped weights | — | 0.249 | 0.251 |

The cost increases for scalar volatility, Sharpe, drawdown and multi-factor fits predate this change. They persist on the candidate. The inverse-risk check also adds work on ordinary and odd panels. For 100×252 the starting range was 488–506 µs and the final range was 523–537 µs. The 95×128 case no longer rebuilds rational quotients for a power-of-two divisor but still checks the divisors. Its median is above the checkout. The mixed evidence does not establish an overall speedup. No threshold, numerical relaxation or cost increase was approved.

## Semantics and interpretation

| Family | Inputs and work included | What can be concluded |
| --- | --- | --- |
| Scalar Analytics | [Seed 7](../../../finstack-quant/analytics/benches/support/analytics_hot_paths/README.md), 2,500 simple daily returns, annual sample volatility and annual effective cash .02 for Sharpe. Performance construction is outside the loop. | The first three trees show much lower scalar costs than the starting checkout and candidate. The old kernel was removed in `fc81f9048d`. Restoring a second less accurate kernel would change the result contract. Scalar and summary regression remains unresolved. |
| Drawdown | Seed 11, 10,000 daily returns. All five trees call public `max_drawdown` on the same history and check −0.9549462716478364 within 1e−12 before timing. Historical drawdown harnesses added only this fixed check and dispatch. | Observed estimates were 41.67, 36.51, 44.33, 204.38 and 179.88 µs in chronological tree order. The earlier per-step refinement prototype took 517.63 µs. The final design defers refinement until a possible recovery. This comparison includes the log-wealth change in `d56c4f3afe`. The Performance getter only copies stored values. |
| Rolling risk | Seed 17, 2,500, 10,000 and 40,000 observations with width 63. [V2](../../../finstack-quant/analytics/tests/data/RISK_V2.md) overlays 4,173 changed Sharpe references on the full seed, including 264 and 1,076 in the two prefixes. | First, sliding, cancellation and rebuilt-window checks are distinct from work-count evidence. Instrumented counts of early and scheduled rebuilds are unavailable. |
| Features | 100×252 and 100×504 panels, grouped and sparse controls, rank → weights, individual [exact and cap cases](../../../finstack-quant/features/tests/data/signal_numerics.json). | The starting revision failed the `reject_precision` benchmark preflight. It returned weights on 1,467 distinct denominators. There is no comparable successful rejection time on that revision. The fixed arithmetic and optimization are distinguished below. |
| Allocation | [Eight cases](../../../finstack-quant/portfolio/tests/fixtures/allocation_cases.json) fix authored capital, exact budgets, response ordering, volatility and solver diagnostics. Solve and checked JSON replay are separate. | Capacity probes below include source decoding. Replay can detect inconsistent retained fields, not externally falsified inputs. Shape checks cover the matrix bound alone. |
| Credit, simulations, Econ, Core and variance | Filters and exact harness versions are in the manifest. Old FX spot substitution, forward starts and released opening cases have different market requirements. | Unmatched cases, incomplete algorithm counters and differences in public validation prevent a general before/after conclusion. No vendor pricing agreement follows from a benchmark. |

## Host and replay observations

The [host record](hosts.json) includes development controls as well as final `python-release` and `wasm-candidate` measurements. CPython 3.14.9 loaded the isolated release wheel. The selection was `pytest --import-mode=importlib finstack-quant-py/benchmarks/bench_bindings.py -k 'StatisticsTransport or rolling_daily' --benchmark-only`. It used the pytest-benchmark timer and settings recorded per case. Summary statistics are in seconds. The full 1,793,587 rounds are local in `target/stats-qualification/wheel-bench.json` with their SHA-256 in the manifest. Node 26.13.0 used the optimized web facade with two warm-up calls and ten timed calls per input. WASM sample units are milliseconds.

The table shows solve and checked JSON restoration in µs per call. Native figures are Criterion point estimates. Host entries are medians. Solve starts from a typed native request or a host object. Restoration starts from the serialized result and includes replay validation. Different conversions and result materialization preclude interpreting the columns as engine speed ratios. No matched historical release hosts were established.

| Case | Rust solve / restore | Python solve / restore | WASM solve / restore |
| --- | ---: | ---: | ---: |
| Equal, large capital | 2.23 / 3.81 | 4.62 / 3.21 | 43.44 / 33.35 |
| Fixed, sub-ULP target | 4.39 / 6.36 | 6.21 / 4.75 | 59.08 / 47.27 |
| Inverse, subnormal history | 1.95 / 6.20 | 6.62 / 3.79 | 71.27 / 34.52 |
| Risk budget, initial solution | 26.74 / 28.53 | 22.25 / 18.67 | 162.27 / 130.12 |
| Risk budget, 67 sweeps | 90.90 / 91.37 | 69.04 / 65.50 | 369.21 / 322.15 |

The 252- and 504-day panels took 2.50 and 5.06 ms in Python and 13.63 and 26.65 ms in WASM. Python seed-17 rolling Sharpe at 2,500, 10,000 and 40,000 observations took 128, 399 and 1,358 µs. Results include host transport. They do not count internal recalculations.

## Resource observations

The [Python probe](../../../finstack-quant-py/benchmarks/allocation_limits.py) and [WASM probe](../../../finstack-quant-wasm/benchmarks/allocation-limits.mjs) each start in a fresh process. The same compact request has 120,000 equal sleeves, whole-unit capital 120000 and IDs s0 through s119999. Every row must have weight 8.333333333333334e−6 and exact capital string `1`. The same checks apply after JSON restoration. A separate 125,001-sleeve request must fail validation. Even 125,000 is only a row-count bound because ID bytes also count.

The [host observations](hosts.json) record cumulative process high-water marks at each stage, module capacity before and after, input size and single-run elapsed time. The checks between calls may increase later high-water marks. Module capacity can remain allocated after objects are freed. This is a stress check, with no per-call live memory or retained-heap inference. The JSON payloads have equal request sizes and slightly different result sizes due to number formatting.

The release wheel solved the 120,000-sleeve request in 28.73 ms and restored it in 48.50 ms. Its process reached 225,378,304 bytes through restoration. Optimized WASM took 197.51 and 229.40 ms. Linear memory grew from 6,029,312 to 67,239,936 and then 101,449,728 bytes. Process high-water through restoration was 497,827,840 bytes. The oversized call returned the workspace validation error in both hosts without further linear memory growth in WASM.

The [native shape test](../../../finstack-quant/portfolio/tests/portfolio/weight_allocation.rs) and [wasm32 shape test](../../../finstack-quant-wasm/tests/wasm/wasm_portfolio.rs) cover 511,983,200 versus 512,432,128 reserved bytes against 512,000,000. These are accounting estimates. Full-size covariance factorization and profiling still need separate measurements.

## Precision rejection

The [raw samples](precision.json) compare three local iterations of the corrected check, on the same 1,467-row sample. At row 1,466 the exact reduced denominator has 65,555 bits. This exceeds the existing 65,536-bit budget. All three iterations checked the same validation error before timing. The first used general-purpose rational addition and took 16.375 s per call (95% interval 13.942–18.659 s). The first reduced-sum implementation took 49.225 ms (45.519–52.863 ms). The intermediate record also contains this observation. The final Features run took 42.199 ms (38.879–46.205 ms).

The running sum is already reduced. Only factors common to the two denominators can cancel when adding the next reduced term. Remainders keep both greatest-common-divisor operations bounded by the incoming denominator’s width. The implementation uses `num-integer`, already in the workspace lockfile. Final conversion uses the unreduced positive-denominator ratio because only rounding follows. The running sum still has a canonical numerator and denominator at every budget check. Neither the bit ceiling nor the total work limit changed.

The 4e893ebba9 `features_scaling` harness panicked in its rejection preflight because the old engine accepted the sample. The independent partition cases were selected separately on that revision. Rejection time is never divided by a successful portfolio time.
