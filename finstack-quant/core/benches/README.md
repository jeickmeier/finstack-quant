# finstack-quant-core benchmarks

Criterion suites for `finstack-quant-core`. The benchmark sources are the ground
truth; this file says what each suite measures and how to run it. It carries no
latency, allocation, or "target met" numbers — those belong in current Criterion
output, not in a document that cannot be re-run.

The crate sets `autobenches = false`, so a new file under `benches/` does nothing
until it is added as a `[[bench]]` target in `Cargo.toml`. That is deliberate: it
keeps benchmark runtime an explicit decision.

## Suites

The 22 targets register 509 cases in source. Each is `harness = false`
(Criterion owns `main`). Registration counts do not establish successful
execution or a timing baseline.

| Target                   | Cases | Measures                                                                                                                                                                                                                                           |
| ------------------------ | ----: | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `calendar_lookup`        |    10 | Warm year-cache holiday and business-day classification over the same 2025 dates; calendar rule counts are descriptive, not a rule-scan axis.                                                                                                      |
| `dates_extended`         |    54 | Uncached 2151 rule scans (`nyse`/`gblo`/`target2`/`usny`), joint-calendar resolution and 1y/10y business-day counts, `adjust`, `DateExt::add_business_days`, remaining 7 `DayCount`s + multi-year/joint `Bus252`, `Tenor`, `PeriodId`/`build_periods`/`ltm_window`, and `VolatilityClock::expiry_time`. |
| `daycount_operations`    |    26 | Year fractions across day-count conventions; the `ActActIsma` and `Bus252` paths that need a `DayCountContext`; batch date-period calculation.                                                                                                     |
| `schedule_generation`    |    34 | Complete schedule construction across frequencies, genuine irregular stubs, tenors and EOM; IMM/CDS-IMM, business-day adjustment, clone-plus-date-visitation and clone-plus-collection.                                                            |
| `money_operations`       |    34 | `Money` construction (`new`, `from_model_value`, `from_decimal_str`), `decimal::{parse_decimal, f64_to_decimal}`, `Money::amount()` across scales 0/2/6/18, checked arithmetic & 1,000-element sum, rounding (`Bankers`/`MidpointAwayFromZero`), FX conversion, `format_with`/`Display`, `Currency::from_str`, and `BTreeMap<Currency, _>` lookup. |
| `fx_matrix`              |     5 | Separate direct, reciprocal, pinned and warm-cache FX paths, plus an explicitly cold cross-currency workflow.                                                                                                                                      |
| `cashflow_operations`    |    16 | Curve-based `npv` (`Money`) and `npv_amounts` (`f64`) across 10/60/360 cashflows on flat and shaped curves, plus shifted `as_of != base_date` and duplicate-date edge paths.                                                                      |
| `interpolation`          |    17 | Linear, log-linear, cubic Hermite, monotone convex, and piecewise-quadratic-forward interpolation; per-strategy comparison; extrapolation.                                                                                                         |
| `curve_operations`       |    45 | `DiscountCurve` `df`/`zero`/`forward` and date queries, parallel/key-rate bumped `df`, `ForwardCurve`, `HazardCurve` survival/default intervals, `ParametricCurve` (NS/NSS), `InflationCurve`, `PriceCurve`, `BaseCorrelationCurve`, `ScalarTimeSeries`, interpolation-style comparison, and curve construction across linear and non-linear styles. |
| `context_bump`           |    22 | Fresh +1bp curve bumps at 8/64/256 curves; mixed-store bumps up to 1024 unrelated curves; in-place scratch bump + revert; `condition`; typed lookups; `MarketContextState` snapshot and JSON roundtrip; `MarketDataHierarchy` unfiltered and tag-filtered resolution. |
| `rate_conversions`       |    40 | Simple / periodic / continuous compounding conversions, round trips, fixed 100-rate allocated batches, market-quote aliases, negative rates, `rate_from_df`, `df_from_rate`, and `z_spread_discount_factor`.                                       |
| `solver_operations`      |    17 | Brent (`solve` and `solve_in_bracket`), periodic IRR, sorted/unsorted XIRR up to 120 flows, finite-difference and analytical-Jacobian full-rank nonlinear LM fits (`10x4`, `20x15`, `100x50`), and a degenerate termination control.                |
| `expr_eval`              |    13 | `CompiledExpr::new` compilation plus compile-excluded evaluation of arithmetic chains, `IfThenElse`/`Div`/comparisons, scalar functions (`Abs`, `Sqrt`, `Exp`, `Ln`, `Clamp`, `Round` 0dp/2dp), and 10%-NaN columns; separate from the statements evaluator. |
| `brownian_bridge`        |     8 | Allocation-excluded whole-path construction on uniform grids of 1/8/16/32/40/64/256 steps and an irregular 17-step grid, including per-call validation and coefficient arithmetic.                                                                 |
| `sobol`                  |    12 | Advancing-state seeded Sobol uniform/normal generation; 1,024 points per call, with scalar count proportional to dimension.                                                                                                                        |
| `correlation_apply`      |     8 | Allocation-excluded triangular and pivoted-dense covariance-factor application; factorization is untimed.                                                                                                                                          |
| `binomial_pmf`           |     5 | Allocation-excluded dense binomial PMF evaluation into a reusable output buffer across ordinary and extreme-tail probabilities.                                                                                                                    |
| `special_functions`      |    35 | Scalar and 1024-element normal `cdf`/`cdf_unchecked`/`pdf`/`log_norm_cdf`/`inv_cdf`, `erf`, `ln_gamma`, Student-t CDF/inv-CDF, chi-squared quantiles, lower/upper-tail Poisson inverse CDF, and `PiecewiseConstantCurve::integrate`.               |
| `stats_operations`       |    48 | Compensated summation (`neumaier_sum`, `NeumaierAccumulator`, `kahan_sum`), batch moments and exact-fallback correlations, `OnlineStats` stream/merge, quantiles/ES/tail mean, `log_returns` + 5 OHLC realized-variance estimators, and dense OLS. |
| `linalg_operations`      |    18 | Dense Cholesky factorization and solve, dense/rank-deficient pivoted `cholesky_correlation`, `symmetric_eigen`, Higham `nearest_correlation` on PSD-defective matrices, and `ledoit_wolf_shrinkage`.                                               |
| `quadrature`             |    20 | `GaussHermiteQuadrature::new`/`integrate` (orders 7/15/20), Gauss-Legendre grid/composite/adaptive (orders 8/16), and scalar/pair `adaptive_simpson` on smooth Runge and damped oscillatory integrands.                                            |
| `canonical_and_contract` |    22 | `to_canonical_bytes` and `content_hash` on small structs and 16/128-curve `MarketContextState` payloads, `check_json_limits`/`parse_json_value`, `CurveId::from` + `FxHashMap` lookup, `Rate::from_str`, and `wire` enum `Display`/`FromStr`/`serde_label`/`serde_parse`. |

Every selected case runs a checked, untimed preflight before its measurement
loop. Fixture construction and preflight are inside Criterion's selected-case
closure, so a case filter excludes unrelated fixtures. Valid-case errors fail
the process; meaningful outputs are opaque to the optimizer. Numerical,
dimension, currency, date and branch checks are tailored to each operation.

The existing batch cases include result allocation/destruction. Curve-building
cases include cloning the prepared knot input. Setup excluded from a kernel
case is not an end-to-end performance claim. Sobol intentionally advances the
same RNG through timed calls; preflight uses separate RNG state.

The 1024-curve mixed context is a large-context stress case. Its target stores
stay fixed as unrelated curves grow. Brownian bridge kernels at 64/256 steps
are core-math stress cases; the production single-factor Sobol pricing route
supports at most 40 dimensions. Setup-inclusive QMC pricing rows live in the
models suite and include grid and run preparation.

## Running

```bash
# One suite
mise run rust-bench-crate -- finstack-quant-core curve_operations

# Checked smoke execution without recording Criterion timings
mise run rust-bench-crate -- finstack-quant-core curve_operations --test

# Select only one case (the regex matches the complete Criterion case name)
mise run rust-bench-crate -- finstack-quant-core context_bump --filter '^context_bump/64_curves$'

# Save and compare Criterion baselines
mise run rust-bench-crate -- finstack-quant-core curve_operations --save-baseline before
mise run rust-bench-crate -- finstack-quant-core curve_operations --baseline before
```

Workspace tasks run every crate's benches, not just core's, with reduced
Criterion timing:

```bash
mise run rust-bench
```

Both tasks accept `FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`,
`FQ_BENCH_MEASUREMENT_TIME` and `FQ_BENCH_NRESAMPLES`. The scoped task supports
`--filter`, `--test`, `--save-baseline` and `--baseline`; it does not forward
arbitrary Cargo options. Smoke mode cannot be combined with baseline options.
Named Criterion comparisons do not apply an automatic acceptance threshold.

Ordinary Rust lint/test gates omit Criterion execution. Run the scoped smoke
task for every changed target. The models crate has no `mc` feature; related
model consumer checks use its declared targets and supported features.

## Reading results

Criterion writes under `CRITERION_HOME` when set, otherwise under
`target/criterion/`:

- terminal summaries with confidence intervals,
- HTML reports at `target/criterion/*/report/index.html` (suppressed when
  `--noplot` is passed, as the `mise` tasks do),
- raw measurements under each benchmark directory.

## Evidence standard

Make performance claims from current output, never from this file.

1. Run checked smoke execution of every touched target.
2. Run the relevant suites on source-pinned, fully built revisions.
3. Save a baseline before a change you expect to matter.
4. Compare against that baseline afterwards.
5. Only then write a number into a release note or a README.

Results vary with hardware, toolchain, thermal state, and background load.
`std::hint::black_box` is used to limit optimizer distortion. When you add a
suite, add a row to the table above describing what it measures — not a number.
Archive raw observations and source/binary identity before reruns overwrite
Criterion's directories. Keep within-process intervals separate from variation
between independent processes.
