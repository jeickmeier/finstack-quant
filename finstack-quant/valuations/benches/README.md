# Valuations Benchmarks

Criterion benchmarks for valuation pricing, cashflows, risk and schema validation.
The six umbrella targets are declared in [`Cargo.toml`](../Cargo.toml),
while family-specific targets (32) live in their owning family crate's
`benches/` directory and `Cargo.toml` (`rates`, `fixed-income`, `credit`,
`equity`, `fx`, `exotics`, `structured-credit`). Calibrated credit CS01
benchmarks live in [`finstack-quant-calibration`](../../calibration/Cargo.toml)
(`credit_cs01_pricing`). Shared benchmark helpers (`support/{mod,record}.rs`)
remain here and are path-included by family and calibration benches. With
`autobenches = false`, adding a source file does not register a benchmark
target.

## Run

Run commands from the repository root. Prefer the scoped task while iterating:

```bash
# Measure one target
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing

# Compare fresh compilation with a warmed bond validator
mise run rust-bench-crate -- finstack-quant-valuations validator_cache

# Select case IDs with a regular expression
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/5Y$'

# Exercise selected cases in Criterion correctness/smoke mode
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/' --test

# Save and compare measurements for the same selected cases
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/' --save-baseline before
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/' --baseline before

# Measure every registered benchmark across the workspace
mise run rust-bench
```

`--filter` matches Criterion case IDs, including the group name; it does not
select Cargo targets. `--test` checks execution and assertions without collecting
a timing baseline. It cannot be combined with either baseline flag, and
`--save-baseline` and `--baseline` are mutually exclusive. Save and compare with
the same selection, fixtures, settings, and machine conditions. Criterion reports
statistical changes; these tasks do not enforce a percentage regression gate.

Both tasks pass these reduced timing defaults to Criterion:

| Environment variable | Default | Meaning |
| --- | --- | --- |
| `FQ_BENCH_SAMPLE_SIZE` | `10` | Number of measurement samples; Criterion requires at least 10 |
| `FQ_BENCH_WARM_UP_TIME` | `1` | Warm-up duration in seconds |
| `FQ_BENCH_MEASUREMENT_TIME` | `1` | Target measurement duration in seconds; costly cases can take longer |
| `FQ_BENCH_NRESAMPLES` | `1000` | Bootstrap resamples for statistical estimates |

For a longer measurement:

```bash
FQ_BENCH_SAMPLE_SIZE=100 FQ_BENCH_WARM_UP_TIME=3 FQ_BENCH_MEASUREMENT_TIME=5 FQ_BENCH_NRESAMPLES=100000 \
  mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/'
```

The valuation targets inherit these task settings without group-level timing
overrides. Other packages included by `rust-bench` may override Criterion
defaults in their benchmark sources. Environment variables above are interpreted
by the mise tasks, not directly by Criterion.

When running a copied or prebuilt Criterion 0.8 binary directly, pass `--bench`
to collect timings. `cargo bench` supplies this flag automatically. Without it,
the binary defaults to correctness/test mode even when timing or baseline
options are present. Supply the timing arguments explicitly as well; a direct
binary invocation does not interpret the `FQ_BENCH_*` task variables.

## Suite

This table inventories registered targets and their operations; it is not a
claim that every fixture already passes validation. Model and fixture repairs
are tracked separately from performance measurements.

| Target | Crate (`finstack-quant-valuations*`) | Coverage and model |
| --- | --- | --- |
| `bond_pricing` | `fixed-income` | Bond PV, yield, duration, DV01 and spreads; callable tree/OAS, call windows, and stochastic-hazard LSMC |
| `bond_rates_credit` | `fixed-income` | Callable bond PV and OAS through explicit `RatesCredit` dispatch with nonzero rate volatility; joint rates-credit LSMC |
| `bond_future_bench` | `fixed-income` | Conversion factor, model price, instrument value, DV01, bucketed DV01, and metric package |
| `swap_pricing` | `rates` | IRS/OIS discounted cashflows, compensated summation stress, DV01, par rate, and standard metrics |
| `option_pricing` | `equity` | Black-Scholes equity PV/Greeks and bucketed equity vega |
| `cms_pricing` | `rates` | Default Black-76/Hagan CMS cap and swap pricing; an explicit static-replication cap uses smile quadrature |
| `cds_pricing` | `credit` | Single-name CDS PV, prepared reuse, and par spread (calibrated CS01 lives in `calibration`'s `credit_cs01_pricing`) |
| `cds_option_pricing` | `credit` | Single-name and index CDS option PV, Greeks, and implied volatility |
| `cds_tranche_pricing` | `credit` | Gaussian and Student-t copula tranche pricing, heterogeneous baskets, correlation delta, jump-to-default, par spread, and prepared reuse (calibrated CS01 lives in `calibration`'s `credit_cs01_pricing`) |
| `cds_index_pricing` | `credit` | Single-curve and constituent-curve index PV, par spread, and risky PV01 (calibrated CS01/metrics live in `calibration`'s `credit_cs01_pricing`) |
| `structured_credit_pricing` | `structured-credit` | Deterministic pool/waterfall valuation, cashflows, tranche/pool metrics, and pool-size scaling |
| `cmo_pricing` | `structured-credit` | Agency CMO sequential, PAC/support, and IO/PO waterfall allocation |
| `swaption_pricing` | `rates` | Black-76 PV, SABR-implied volatility, Greeks, forward swap rate, and annuity |
| `fourier_var_pricing` | umbrella | Taylor historical VaR for a bond with 250/1,000 single-tenor scenarios and 1,000 three-tenor scenarios with alternating rate grids and rotating factor order |
| `cashflow_generation` | umbrella | Bond/swap cashflows, fixed schedule construction, and compensated summation |
| `validator_cache` | umbrella | Compile and validate the published bond example on each call, then measure the warmed public lookup and validation on the same payload. Both cases render the schema and check the verdict outside the timing loop. |
| `linear_rates` | `rates` | Deposit, FRA, basis swap, cap/floor PV and Greeks, repo, and interest-rate future |
| `mc_pricing` | `rates` | Hull-White Bermudan swaption LSMC and tree pricing, with per-price preparation versus a prepared tree |
| `mc_exotics_pricing` | `exotics` | Explicit GBM Asian MC, lookback MC, continuous/quarterly barriers with GBM/Heston/PDE, and analytical barrier FD Greeks |
| `equity_exotics_pricing` | `equity` | Autocallable and cliquet Monte Carlo pricing |
| `merton_mc_pricing` | `fixed-income` | Merton structural-credit MC: path count, tenor, antithetics, PIK, and terminal versus first-passage barriers |
| `fi_misc_pricing` | `fixed-income` | Term loans and callable trees, deterministic/MC revolvers, agency MBS/TBA and OAS, fixed-income TRS, and dollar rolls |
| `private_markets_fund_pricing` | `equity` | PE waterfall event/complexity scaling, European/American styles, and full pricing |
| `equity_pricing` | `equity` | Spot, TRS, futures, variance swaps, volatility-index futures, and Black-76 future options |
| `convertible_pricing` | `fixed-income` | Binomial convertible PV, contract features, Greeks, metric packages, parity, and step convergence |
| `inflation_pricing` | `rates` | Inflation swaps and inflation cap/floor PV |
| `inflation_linked_bond_pricing` | `fixed-income` | Inflation-linked bond (TIPS) PV, real yield/duration, and metrics |
| `commodity_pricing` | `exotics` | Forwards/swaps, Black-76 options/swaptions, arithmetic moment-matching and geometric Asian pricing, and Kirk spread approximation |
| `bucketed_risk` | umbrella | Bond/swap parallel and bucketed DV01, CDS parallel and bucketed CS01, historical credit quote replay (`10bp` cached/fresh), and combined metrics |
| `metrics` | `fixed-income` | Bond metric packages, requested-metric scaling, and sequential metrics across five bonds |
| `fx_pricing` | `fx` | FX spot, forward, swap, NDF, vanilla option PV, and option Greeks |
| `fx_exotics_pricing` | `fx` | Analytical barriers/touch/digital/quanto options and variance-swap replication |
| `composite_pricing` | umbrella | Flat value and primitive exposures over 2/8/32/64 legs, validation and detailed PV/delta for nine equities at depths 1/2/4/8, and direct value with a repeated equity at depths 2/5/8 |
| `future_option_pricing` | `rates` | European Black-76 PV; American future-delivery lattice PV and cash delta at 201/401 steps; raw terms at 401 steps with an untimed 801-step convergence check; American cash-settled closed-form control |
| `rate_exotics_pricing` | `exotics` | Analytical and quanto range accrual, explicit quanto GBM MC, Hull-White callable range-accrual LSMC, snowball, and TARN |
| `xccy_pricing` | `rates` | Cross-currency swap tenor and notional-exchange variants |
| `fd_greeks` | umbrella | Delta/gamma/vega/vanna/volga packages for equity and barrier options; Asian Greeks explicitly select `MonteCarloGBM` with 200 paths and 12 monthly fixings |
| `structured_credit_stochastic` | `structured-credit` | Deterministic waterfall control and stochastic MC over 100/1,000 paths with antithetics on/off |

The table describes the current source configuration, not a runtime validation
result. Smoke-check each case before saving a successful-pricing baseline and
repair any failures first. Error timings are not pricing measurements.

See each `benches/*.rs` file for case IDs, fixture sizes, requested metrics, and
timing boundaries. In particular, preparing a model outside the timer and
preparing it on every price are different operations.

Calibration targets (`calibration`, `credit_calibration`, `credit_cs01_pricing`,
`global_calibration`, `df_bootstrap`, `fwd_curve`, `sabr_slice`) belong to
[`finstack-quant-calibration`](../../calibration/Cargo.toml). Fourier/COS model
benchmarks belong to [`finstack-quant-models`](../../models/benches/README.md).
Portfolio-scale risk benchmarks live in
[`../../portfolio/benches/`](../../portfolio/benches/).

## Variance swap controls

Run both targets in smoke mode:

```bash
mise run rust-bench-crate -- finstack-quant-valuations-equity equity_pricing --filter '^variance_swap_pv/' --test
mise run rust-bench-crate -- finstack-quant-valuations-fx fx_exotics_pricing --filter '^fx_variance_swap/tenor/' --test
```

Each selected case emits one JSON line containing its ID and actual preflight
result. Setup and assertions run outside the timing loop.

The [USNY](support/usny-2025-h1.txt) and [EUR/USD](support/eurusd-2024-26.txt)
lists were enumerated outside the pricing engine from weekdays and the
Federal Reserve and TARGET holiday dates. With valuation on 2025-01-01,
the short and delayed one-day returns open on January 2 and July 1. The
six-month cases run January 2 through July 1. Good Friday, Easter Monday
and May 1 reduce the joint grid from 125 to 122 dates. Do not compare these
cases to a historical executable that failed fixture construction.

The fixed USD references use independent normal-CDF (`erfc`) option premiums
on the quoted strike grid split at the forward and refined around it (an
eighth of an ATM standard deviation over ±8 standard deviations), with 64
trapezoids per wing. Discount factors interpolate log-linearly
on ACT/365F. Each projected second moment includes integrated variance and
squared log drift, including any move from the last official fixing to spot.
The flat equity override instead uses deterministic 28% volatility directly.
Fixed cash uses the published squared log returns. The one-year signed DV01
controls use central ±1 bp zero-rate shocks to the payment discount factor.

The two SPX forward boundaries require at most 270 option calls and the
six-month case at most 16,875 (each expiry prices at most its quoted strikes
plus 130). Both families test exactly one million calls and
reject 101 expiries of 9,901 calls before pricing. One-sided grids enter the
first integral and fail before the first option price. The Models
`variance_replication` tests also cover a Black premium failure at the
last quoted strike and isolation across nested and concurrent requests.

## Output and execution

Criterion prints a terminal summary and writes measurement data below its output
root. By default this is the workspace Cargo target directory's `criterion/`
subdirectory, normally `target/criterion/` from the repository root. Criterion
honors `CRITERION_HOME` first, then `CARGO_TARGET_DIR`, then Cargo metadata's target
directory.

Paths follow the Criterion group/case ID, not the target filename. For example,
`bond_pricing` writes the five-year PV case under `bond_pv/5Y/`. Current estimates
and samples are under `new/`; a named saved baseline uses its own directory such
as `before/`; comparisons write under `change/`.

Both mise tasks pass `--noplot`, which disables plots and HTML reports. A direct
Criterion run with plotting enabled writes reports under
`<criterion-root>/<group>/<case>/report/index.html`. Smoke mode does not produce
fresh timing data; old files may still be present.

- Cargo's built-in `bench` profile inherits the workspace `release` profile:
  optimization level 3, fat LTO, and one codegen unit. Smoke runs through the same
  benchmark build profile.
- Rust lint/fix and normal test tasks omit benchmark targets. Use the scoped
  benchmark task to compile and smoke-check or measure a changed target.
- Benchmarks are not run by CI or `mise run all`. They are explicit local runs;
  see [the workflow documentation](../../../.github/workflows/README.md).
- Retain machine, revision, fixture/model, sample settings, and raw output when
  reporting timings. Historical latency tables do not establish current
  performance.
