# finstack-quant-models benchmarks

Criterion suites for `finstack-quant-models`. The [manifest](../Cargo.toml)
declares eleven Criterion targets and one heap target, [`memory`](#memory), with
`harness = false`. It turns off automatic benchmark discovery, so a new file needs a
`[[bench]]` entry. The crate has no Cargo features; Monte Carlo is always built.

The Criterion targets register 210 cases:

| Target | Cases | Measures | Sizes |
| --- | ---: | --- | --- |
| `closed_form_and_rates` | 30 | Black-Scholes, Black-76 and Bachelier batches; Asian, barrier, lookback and quanto options; analytic Hull-White 1F bond options and caps; Hull-White 1F MC and LSMC engines; Diebold-Li and PCA fits | 10, 25 and 50 strikes; 12, 52 and 252 fixings; 5, 10 and 20-year caps; 252, 1,260 and 2,520 days by 10 tenors |
| `correlation_and_credit` | 19 | Copula conditional default probabilities, portfolio loss MC, Merton calibration and simulation, pool default and prepayment, toggle exercise, workout LGD, entity recovery | 125 names, the size of a credit index; pools of 25, 50 and 100 names |
| `fourier_pricing` | 9 | COS prices under Black-Scholes, Merton jumps and Variance Gamma; independent Heston calls | 16 and 64 strikes, plus one Heston call |
| `liquidity` | 11 | Roll spread, Amihud illiquidity, Kyle volume proxy, Almgren-Chriss trajectories | 252, 1,260 and 2,520 days; 20 and 252 buckets |
| `mc_extended` | 24 | Serial and parallel pricing, path-dependent payoffs, further processes, LRM and common-random-number Greeks, path simulation and capture, Cholesky fractional noise | 2,000 to 40,000 paths, 500 for the rough models; 10-knot curves |
| `mc_hot_paths` | 21 | Full serial European, LSMC, Heston and Hull-White prices, least squares, rough-Heston steps, Sobol and Brownian-bridge Asian prices | 1,000 to 20,000 paths; 4,096 and 16,384 Sobol points |
| `mc_scaling` | 37 | Path, step, asset, regression and LMM forward axes; raw forward simulation; a displaced Black call | 1,000 to 40,000 paths; 50 to 256 steps; 10, 20 and 40 forwards; 2, 5 and 10 assets |
| `migration_matrix` | 12 | Recorded rating paths, simulated transition matrices, generator extraction, matrix-exponential projection | Scales of 5, 10 and 22 ratings |
| `pde_solvers` | 9 | 1D Black-Scholes European and American solves, 2D Heston ADI, one implicit Thomas step | 100x100 and 200x200; 51x25x50 and 101x41x100; 100, 200 and 400 points |
| `tree_pricing` | 15 | Leisen-Reimer American put; Hull-White, Ho-Lee, BDT and Black-Karasinski calibration with a callable bond; two-factor rates-credit calibration, pricing and sampling | 201, 501 and 1,001 binomial steps; 50 to 200 steps on 10-knot curves |
| `volatility_models` | 23 | SABR smiles and fits, SVI fits, Black and Bachelier implied volatility, local volatility extraction and calibration, rough Heston Fourier, surface arbitrage checks, FX delta surfaces, variance replication | 10, 25 and 50 strikes a smile; surfaces of 5x10, 10x25 and 12x50 |

List a target's case names with `cargo bench -p finstack-quant-models --bench <target> -- --list`.

## Inputs and checks

Every input is built in code: by the bench itself, or by a file in `support/`.
`mc_extended` and `mc_scaling` share `support/fixtures.rs`. Each other file there
holds the input of a case that `memory` also runs. A bench reads no file. What it asserts
before timing is that the case is set up as intended: a call succeeds, a run has
the requested paths and steps, a value is finite. It does not check results. Those
checks are in the crate's tests and in [`goldens/`](../../../goldens/README.md) (see
[ADR 0051](../../../docs/decisions/project/0051-goldens-harness.md)).

Setup runs inside the selected case, before `b.iter`, so a case filter also skips
the setup of other cases.

## What the timers include

- Full prices include engine preparation, allocation and dropping the result.
  `EuropeanPricer` and `PathDependentPricer` consume their time grid, so building
  the grid is timed too.
- Stepping cases (`rough_heston_step`, `scaling_rough_heston_steps`,
  `scaling_exact_gbm_steps` and the `scaling_lmm_*` groups) use fixed shocks and do
  not estimate a price. They exclude the grid, the kernel and random numbers, and
  include resetting the state and work arrays.
- `scaling_volterra_steps` and `mc_cholesky_fbm` draw their normals once, before
  timing, and include allocating the generated path.
- `mc_processes/{rough_bergomi,cheyette_rough}_10_knots` time `simulate_paths`, which
  keeps every state. They price no payoff.
- `sabr_calibration` includes copying the quotes into the request, which owns them.
- `hw1f_trinomial_calibrate_and_price` and `short_rate_tree` time calibration and
  pricing together. In `rates_credit_2f_tree` only the `calibrate_*` cases time
  calibration.
- `lmm_terminal_measure/forwards40_estimators2048_steps8` includes validation, random
  numbers and statistics for the last forward. Settlement and discounting belong to
  the valuations benches.
- `mc_remediation/{invalid,mixed,held_out}` include a response one row short on
  purpose, to time the dimension error.

Throughput units are paths, path-steps, options, names or kernel terms, as set in
each group. They do not claim that a kernel scales linearly: rough-Heston and
Volterra steps cost a triangular number of history terms. At eight steps over two
years, 10, 20 and 40 LMM forwards take 68, 148 and 308 live forward-steps.

Monte Carlo cases use seed 42 and run serially, unless the name says `parallel` or
the case measures the parallel engine. `migration/simulated_transition_matrix_*` uses
seed 7. LSMC pairs antithetic paths, so each estimator simulates two paths. Sobol points
are dependent; sixteen scrambled replicates, not the points, are the independent samples.

Products that use these engines are timed in the
[valuations benches](../../valuations/benches/README.md).

## Running

```sh
# One target
mise run rust-bench-crate -- finstack-quant-models pde_solvers

# Run each case once, without recording timings
mise run rust-bench-crate -- finstack-quant-models pde_solvers --test

# Compare with a saved baseline
mise run rust-bench-crate -- finstack-quant-models fourier_pricing --save-baseline before
mise run rust-bench-crate -- finstack-quant-models fourier_pricing --baseline before
```

The task also takes `--filter`, and reads `FQ_BENCH_SAMPLE_SIZE`,
`FQ_BENCH_WARM_UP_TIME`, `FQ_BENCH_MEASUREMENT_TIME` and `FQ_BENCH_NRESAMPLES`.
Baseline flags cannot be combined with `--test`. Time targets one at a time on an
idle machine.

`mise run all` does not run the benches or lint them. After changing one, run it with
`--test` and run `mise run rust-lint-crate -- finstack-quant-models --benches`.
Make performance claims from a fresh baseline, not from this file.

## Memory

`memory` reports the peak heap bytes and the number of allocations of five large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `mc_simulate_paths/gbm_5000x100` | `simulate_paths`, every state of 5,000 paths of 100 steps |
| `scaling_lsmc_estimators/5000_per_stage_20000_physical_paths` | `price_american`, a one-year put with monthly exercise |
| `migration/simulate_1000_paths_from_middle/22` | `simulate`, 1,000 recorded rating paths |
| `rates_credit_2f_tree/calibrate_100_steps` | `calibrate`, a joint lattice of 100 steps |
| `portfolio_loss_mc/125x5000_gaussian_parallel` | `simulate_portfolio_loss`, 125 names and 5,000 paths |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-models > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-models > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.
