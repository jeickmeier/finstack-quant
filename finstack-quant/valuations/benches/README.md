# Valuations benchmarks

Criterion benches for pricing, cashflows, risk and schema validation. The six umbrella
targets are declared in [`Cargo.toml`](../Cargo.toml). The other 32 are in the
`benches/` directory of the family crate that owns the product. Four family crates
also have a heap target, `memory` (see [Memory](#memory)). All crates set
`autobenches = false`, so a new file needs a `[[bench]]` entry.

Related targets elsewhere:

- [`finstack-quant-calibration`](../../calibration/Cargo.toml) times curve and credit
  calibration, and the credit CS01 of calibrated markets (`credit_cs01_pricing`).
- [`finstack-quant-models`](../../models/benches/README.md) times the numerical engines
  on their own.
- [`finstack-quant-portfolio`](../../portfolio/benches/README.md) times whole books.

## Run

```bash
# One target
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing

# Cases that match a regular expression
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/5Y$'

# Run each selected case once, without recording timings
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --filter '^bond_pv/' --test

# Compare with a saved baseline
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --save-baseline before
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing --baseline before
```

`--filter` matches case ids, which start with the group name. It does not select targets.
`--test` cannot be combined with a baseline flag.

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

The valuation targets use these settings for every group. The mise tasks read the
variables, not Criterion.

To time a prebuilt binary directly, pass `--bench` and the timing arguments. Without
`--bench` it only runs each case once.

## Suite

The crate column omits the prefix `finstack-quant-valuations-`.

| Target | Crate | Cases | Measures and sizes |
| --- | --- | ---: | --- |
| `fourier_var_pricing` | umbrella | 3 | Taylor historical VaR of a bond: 250 and 1,000 single-tenor scenarios, and 1,000 three-tenor scenarios |
| `cashflow_generation` | umbrella | 4 | Cashflows of a 5-year bond and swap, a fixed schedule, and a compensated sum of 50 flows |
| `bucketed_risk` | umbrella | 33 | Parallel and 11-bucket DV01 of bonds and swaps, and CS01 of CDS, from 2 to 30 years; schedule reuse; one historical credit scenario with a cached and a fresh recalibration |
| `composite_pricing` | umbrella | 23 | Composite value and exposures over 2, 8, 32 and 64 legs, and nested composites of depth 1 to 8 |
| `fd_greeks` | umbrella | 5 | Greek packages of equity, barrier and Asian options (Asian: 200 paths, 12 fixings); equity vanna with 64 and 1,024 curves in the market |
| `validator_cache` | umbrella | 2 | Schema validation of the bond example, with a new and a warm validator |
| `cds_index_pricing` | credit | 13 | Index PV, par spread and risky PV01 from 1 to 10 years, and PV over 50 constituent curves |
| `cds_option_pricing` | credit | 12 | CDS option PV, vega, theta and implied volatility, and an index option PV |
| `cds_pricing` | credit | 11 | CDS PV and par spread from 1 to 10 years, and the reuse of a prepared contract |
| `cds_tranche_pricing` | credit | 35 | Gaussian and Student-t copula tranche PV, par spread, DV01, correlation delta, jump to default and prepared reuse; pools of up to 125 names |
| `equity_exotics_pricing` | equity | 2 | Autocallable and cliquet Monte Carlo prices |
| `equity_pricing` | equity | 28 | Spot, total return swap, futures and future options; variance swaps of up to 1,000,000 option values, and the two requests that exceed the limit |
| `option_pricing` | equity | 26 | Black-Scholes PV and Greeks from 3 to 24 months, Greek menus of American and European options, and a 4x5 vega ladder |
| `private_markets_fund_pricing` | equity | 7 | Fund waterfall of 30 events, by terms and by European or American style, and full pricing |
| `commodity_pricing` | exotics | 23 | Forwards, swaps, options, swaptions and spread options; arithmetic and geometric Asian options with 12 to 1,260 fixings |
| `mc_exotics_pricing` | exotics | 15 | Asian and lookback Monte Carlo; barriers monitored continuously and quarterly under GBM, Heston and a PDE; barrier Greeks |
| `rate_exotics_pricing` | exotics | 6 | Range accrual, quanto range accrual, callable range accrual, snowball and TARN |
| `bond_pricing` | fixed-income | 42 | Bond PV, yield, duration, DV01 and spreads from 2 to 30 years; callable trees, OAS and daily call windows; stochastic-hazard LSMC with 64 paths |
| `bond_rates_credit` | fixed-income | 5 | Callable bond PV and OAS under the joint rates-credit model, and bucketed DV01 of a quoted bond |
| `bond_future_bench` | fixed-income | 6 | Conversion factor, model price, value and DV01 of a 10-year Treasury future |
| `convertible_pricing` | fixed-income | 11 | Binomial convertible PV, contract features, Greeks, metrics and parity at 100 steps |
| `fi_misc_pricing` | fixed-income | 27 | Term loans, revolvers, agency MBS and TBA, bond index total return swaps and dollar rolls; MBS OAS with 512 to 8,192 paths over 60 to 360 months |
| `inflation_linked_bond_pricing` | fixed-income | 4 | TIPS PV, real yield, real duration and metrics |
| `merton_mc_pricing` | fixed-income | 9 | Merton credit Monte Carlo with 10,000 paths: antithetic pairs, PIK terms and barrier types |
| `metrics` | fixed-income | 7 | Bond metric packages of 3, 5 and 9 measures, three measures over five bonds, and yield risk of monthly bonds with 12, 60 and 360 coupons |
| `fx_pricing` | fx | 14 | FX spot, forward, swap, NDF, and option PV and Greeks |
| `fx_exotics_pricing` | fx | 31 | Barrier, touch, digital and quanto options; variance swaps of up to 493 expiries and 1,000,000 option values, and the request that exceeds the limit |
| `cms_pricing` | rates | 4 | CMS caps and swaps under the Hagan convexity adjustment, and a cap by static replication |
| `future_option_pricing` | rates | 7 | European and cash-settled closed forms; American lattice PV and delta at 201 and 401 steps |
| `inflation_pricing` | rates | 3 | Inflation swap, cap and floor PV |
| `linear_rates` | rates | 7 | Deposit, FRA, basis swap, cap and floor, repo and rate future |
| `mc_pricing` | rates | 10 | Bermudan swaptions by LSMC with 5,000 to 50,000 paths, by a new and a prepared Hull-White tree, and by an LMM |
| `swap_pricing` | rates | 39 | Term and overnight swap PV, DV01, par rate and metrics; overnight conventions; cross gamma; monthly swaps of up to 1,200 periods |
| `swaption_pricing` | rates | 24 | Black and SABR swaption PV, Greeks, metric reuse, forward rate and annuity |
| `xccy_pricing` | rates | 4 | Cross-currency swaps with each notional exchange |
| `cmo_pricing` | structured-credit | 3 | Agency CMO waterfalls: sequential, and IO and PO |
| `structured_credit_pricing` | structured-credit | 14 | Pool and waterfall value, cashflows and metrics of ABS, CLO, CMBS and RMBS deals of 50 and 100 assets |
| `structured_credit_stochastic` | structured-credit | 5 | Deterministic waterfall, and Monte Carlo with 100 and 1,000 paths, with and without antithetic pairs |

List the ids of a target with
`cargo bench -p <package> --bench <target> -- --list`.

## Inputs and checks

Every input is built in code. A bench reads no file. `support/` holds what several
crates share: the untimed first run (`mod.rs`), a ten-knot discount curve
(`discount.rs`), the Monte Carlo market (`equity_mc.rs`) and the CPI history
(`inflation.rs`). The `benches/support/` of a family crate holds the builders that its
Criterion targets share with its `memory` target.

Before timing, a case runs once and checks its shape: the currency, a finite value, the
requested metrics, the number of rows. It does not check results. Those checks are in the
crates' tests and in [`goldens/`](../../../goldens/README.md) (see
[ADR 0051](../../../docs/decisions/project/0051-goldens-harness.md)).

A name with `prepare` times the preparation alone, and `reuse` times pricing with a
prepared model. Other cases prepare the model on every call. The cases named `reject`,
`missing` or `one_sided` time how fast an invalid request fails.

## Memory

`memory` reports the peak heap bytes and the number of allocations of large cases. Each
has the id and the input of the timed case. The rates and fixed-income crates hold the
family's largest heaps, in their LSMC cases. The structured-credit target covers pool
waterfalls, and the equity target long strips and path simulations.

| Case | Crate | Measured call |
| --- | --- | --- |
| `mc_bermudan_lsmc/50000` | rates | `price_dyn`, Bermudan swaption, LSMC with 50,000 paths on the exercise dates |
| `mc_bermudan_lsmc_axes/paths_50000/base_128` | rates | The same with 128 base time steps |
| `structured_credit_cashflows/50assets` | structured-credit | `get_settlements`, CLO of 50 assets |
| `structured_credit_scaling/100assets` | structured-credit | `value`, CLO of 100 assets |
| `structured_credit_wal/Rmbs` | structured-credit | `price_with_metrics`, weighted average life of an RMBS deal of 20 assets |
| `cmo_waterfall_pv/5t` | structured-credit | `value`, sequential CMO of five tranches over 360 months |
| `agency_mbs_oas_scaling_10_knots/paths_8192_months_360` | fixed-income | `price_with_metrics`, MBS OAS with 8,192 paths over 360 months |
| `bond_stochastic_hazard_lsmc_10_knots/fixed_daily_call_10Y_64paths` | fixed-income | `value`, 10-year bond with daily calls, LSMC with 64 paths |
| `convertible_greeks_10_knots/100steps` | fixed-income | `calculate_convertible_greeks`, binomial tree |
| `merton_mc_antithetic/antithetic_off` | fixed-income | `MertonMcEngine::price`, 10,000 paths |
| `revolving_credit_mc/3Y_512_paths` | fixed-income | `value`, 3-year revolver with 512 paths |
| `variance_swap_pv/cap_1000000` | equity | `value`, variance swap of 1,000,000 option values |
| `pe_fund_waterfall_complexity/full_clawback` | equity | `run_waterfall`, fund of 30 events with a clawback |
| `autocallable_mc_10_knots/2500` | equity | `value`, autocallable with 2,500 paths |
| `cliquet_option_mc/12resets` | equity | `value`, cliquet with 12 resets |

To compare two revisions, save the output of each and compare the files:

```bash
mise run rust-bench-memory -- finstack-quant-valuations-fixed-income > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-valuations-fixed-income > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's allocator
is slow, so it measures no time.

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
`<criterion-root>/<group>/<case>/report/index.html`. A `--test` run writes no timings.

- Cargo's built-in `bench` profile inherits the workspace `release` profile:
  optimization level 3, fat LTO, and one codegen unit. A `--test` run uses it too.
- `mise run all` does not run or lint the benches. After changing one, run it with
  `--test`, and lint its crate with
  `mise run rust-lint-crate -- <package> --benches`.
- Report the machine, the revision and the sample settings with any timing.
