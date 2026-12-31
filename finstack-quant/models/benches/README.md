# finstack-quant-models benchmarks

The package is `finstack-quant-models`. Its [manifest](../Cargo.toml) declares eleven
Criterion targets with `harness = false` and disables automatic benchmark discovery.
All numerical modules, including Monte Carlo, are available by default. There is no
models `mc` feature, and the crate has no Cargo features.

| Target | Cases | Measured work |
| --- | ---: | --- |
| `mc_hot_paths` | 19 | Full serial pricing, least squares, direct rough-Heston stepping and supported Sobol/bridge prices |
| `mc_scaling` | 39 | Path, step, asset, regression and LMM tenor axes, raw forward simulations and a displaced Black unit call |
| `fourier_pricing` | 13 | COS scalar batches (Black-Scholes, Merton jump, Variance Gamma) and repeated independent scalar Heston calls |
| `migration_matrix` | 8 | Recorded paths, empirical transition matrices, generator extraction and matrix-exponential projection |
| `liquidity` | 5 | Roll spread, Amihud illiquidity, Kyle volume proxy and Almgren-Chriss optimal execution trajectories |
| `pde_solvers` | 8 | 1D Black-Scholes European and projected American PDEs, 2D Heston ADI PDE and 1D implicit Thomas kernel |
| `tree_pricing` | 13 | Leisen–Reimer American put, HW1F trinomial, short-rate trees (Ho-Lee/BDT/BK) and 2F rates-credit tree |
| `volatility_models` | 17 | SABR smile/calibration, SVI calibration, Black/Bachelier IV, LocalVol extract/calibrate, Rough Heston Fourier, arbitrage suite, FX delta surface and Carr-Madan variance replication |
| `closed_form_and_rates` | 16 | BS/Black-76/Bachelier batches, Asian/Barrier/Lookback/Quanto exotics, analytic HW1F bond options & 20Y cap, HW1F MC/LSMC engines and DTSM Diebold-Li/PCA |
| `correlation_and_credit` | 17 | Copula conditional PD quadrature, serial/parallel portfolio loss MC, Merton calibration/PD/simulation, credit pool default/prepay, nested-MC toggle, workout LGD and recovery waterfall |
| `mc_extended` | 24 | Parallel Rayon MC scaling, path-dependent payoffs, additional stochastic processes, LRM/CRN Greeks, `simulate_paths`, path capture and `CholeskyFbm` |
| Total | 179 | Checked selected-case workloads |

## Validity and timing boundaries

Fixture construction and numerical preflight run inside the selected Criterion
closure, before `b.iter`. A filter excludes unrelated fixtures and their preflight.
Each case checks meaningful finite content, bit-exact deterministic repetition, and
an analytic, independently derived, or explicitly labeled convergence reference.
Valid-case errors remain fatal in the timer. Complete results are consumed through
`std::hint::black_box`.

`support/validity.rs` checks currencies, confidence intervals, estimator/physical
counts, deterministic repeats and known regression coefficients. Monte Carlo
preflight uses fixed budgets prepared from external moments or independent
simulation. Where uncertainty is checked, its ceiling is independent of the
observed price error. See [fixture sources](support/README.md) for the
reference grids and calibration conventions.

The full-price cases retain engine preparation, allocations and result destruction.
EuropeanPricer also retains consumed `TimeGrid` construction inside the timer.
Direct scheme cases exclude grid/kernel construction and RNG generation; they retain
state/work reset, stepping and result consumption. The LMM cases retain the initial
state-vector clone. These synthetic paths use fixed innovations and do not estimate a
price. The HW case is a call on the short rate with a scalar discount multiplier,
not a pathwise-discounted caplet or bond option.

All path-pricing cases use seed 42 (with serial execution unless explicitly testing
parallel Rayon scaling). LSMC explicitly enables antithetic pairing; each configured
estimator uses two physical paths. Other generic engine cases explicitly disable
antithetic and capture, retaining adaptive deterministic chunking.
EuropeanPricer exposes seed/parallel settings only; its observed independent/physical
counts and absent capture diagnostics are checked. Migration recreates seed 42 for
recorded paths and seed 7 for empirical matrices. Volterra normals and increments are fixed NumPy PCG64 seed 42 panels for each grid. No seed applies to fixed direct innovations, least
squares, PDEs, trees, volatility calibration, Fourier, closed-form, DTSM or liquidity.

## Cases and work units

`mc_hot_paths` registers:

| Group / IDs | Workload | Throughput unit |
| --- | --- | --- |
| `european_pricer/paths/10000` | GBM/ExactGbm call, 10,000 physical paths x252 steps | Physical paths |
| `lsmc_pricer/estimators/5000_per_stage_physical_paths_20000` | 5,000 training and 5,000 pricing pairs, monthly Bermudan put on indices 1..=12, quadratic basis | Physical paths |
| `lsq_regression/observations/500` | 500x3 full-rank SVD, expected beta [1,7,3] | Rows |
| `mc_remediation/{exact,scaled,singular,invalid,mixed,held_out}` | Four-row two-column regressions. Each public solve creates its own QR workspace. | Solve attempts |
| `heston_qe_pricer/paths/5000` | 5,000 physical Heston/QE paths x252 steps | Physical paths |
| `rough_heston_step/steps/{100,252}` | Full [spot,variance] synthetic path, z=[.5,-.3,.2] | Triangular history terms |
| `hw1f_pricer/paths/20000` | 20,000 physical exact-HW paths x252, short-rate strike .03 | Physical paths |

### Fixed simulation controls

The three original statistics cases use
[`mc_reference.json`](support/mc_reference.json), SHA-256
`3054c47312c0f82ec330cd1b7db0ab8003957d82fd90e56a52322114ad72e831`.
The following references were prepared outside the benchmark in NumPy 2.5.5
and R. Both prices are in USD for spot and strike 100, a one-year maturity,
a continuously compounded rate of 5%, dividend yield of 2% and volatility of
20%. The separate Black and 1,200-step CRR checks still apply.

- Philox4x32-10 used the key (42, 0) and counters (block, 0, stream, 0)
  beginning at block zero. Pair successive words little-endian, take the
  upper 52 bits at bin midpoints and apply reflected Box–Muller to obtain
  cosine then sine shocks. For the European call, sum all 252 shocks before
  exponentiating terminal log spot once on each stream 0 through 9,999.
- For the monthly put, accumulate 12 shocks and their negatives per stream.
  The first 5,000 streams train the policy. The other 5,000 independently
  price it. From month 11 down to month 1, NumPy `Polynomial.fit` used spot
  and the discounted-to-origin settlement on in-the-money training legs.
  Compare the discounted exercise proceeds to this quadratic on each leg.
  The reference records month, eligible legs, eligible independent pairs
  and exercised training legs. The reported sample uses pricing pair means.
- The arrays give mean, sample standard deviation, standard error and
  two-sided 95% Student-t endpoints (R `qt`, 9,999 and 4,999 degrees of
  freedom). The absolute USD bounds of 1e-10 on mean and deviation allow
  binary64 accumulation over 252 multiplicative steps and differing
  polynomial bases. The smaller standard error has a 1e-11 budget. The
  1e-9 interval budget includes inverse-distribution rounding. All counts
  and exercise decisions by month must match exactly.

The archived [500-row quadratic input](support/quadratic500.json), SHA-256
`9f9063a6cd71e87f05311aa2b5d15e34579d03656fff8586b01508cb2b40001d`,
stores row-major [1, x, x²] and response 1 + 2x + 3x² + 0.01i,
with x = i/500 and i = 0 through 499. Thus the linear loading is 7.
For the additional small regressions, the exact line has intercept 2
and slope 3. Scaling both arrays by 1e300 preserves the fit. Duplicate
columns give equal minimum-norm loadings of 2. A short response must fail
dimension validation before any factorization. The five-call `mixed` batch
runs exact twice, scaled, singular and invalid in that order. The held-out
batch runs invalid, tiny, singular, exact and tiny. Tiny uses different
predictors and a line with intercept 5 and slope -4 in 1e-300 units.
Each call consumes and drops the full result or error inside the timer.

Run `mc_hot_paths` with
`--filter 'lsq_regression/|european_pricer/|lsmc_pricer/|mc_remediation/' --test`
to verify the fixed simulation controls and regression cases.

`mc_scaling` registers:

| Group / IDs | Fixed dimensions | Throughput unit |
| --- | --- | --- |
| `scaling_european_paths/{2500,10000,40000}` | 52 steps | Physical paths |
| `scaling_european_steps/{52,126,252}` | 2,000 physical paths | Physical path-steps |
| `scaling_heston_paths/{1000,4000,8000}` | 52 steps | Physical paths |
| `scaling_lsmc_estimators/{1000_per_stage_4000_physical_paths,2500_per_stage_10000_physical_paths,5000_per_stage_20000_physical_paths}` | 12 monthly exercise dates, quadratic basis | Physical paths |
| `scaling_lsq_observations/{100,500,2000}` | Three basis columns; expected beta [1,2,3] | Rows |
| `scaling_rough_heston_steps/{50,100,200}` | One synthetic H=.1 path | Triangular history terms |
| `scaling_lmm_forwards_fixed_2y_8_steps/{10,20,40,80}` | Two years, eight steps, two factors | Forwards |
| `scaling_lmm_controls_fixed_2y_8_steps/{factors3_forwards40,loading_knots_forwards20}` | Two years, eight steps, 3-factor / piecewise-loading controls | Forwards |
| `scaling_lmm_steps_fixed_2y_20_forwards/{8,16,32}` | Two years, 20 forwards, two factors | Steps |
| `scaling_multi_gbm_assets/{2,5,10}` | 2,000 physical paths x52, call on first marginal, correlation .3 | Assets |
| `scaling_volterra_steps/{64,128,256}` | RL Volterra H=.1, T=1, two pregenerated normals per step | Triangular kernel terms |
| `scaling_exact_gbm_steps/{52,126,252,504}` | One synthetic exact-GBM path, z=.5 | Steps |
| `lmm_terminal_measure/forwards40_estimators2048_steps8` | 40-forward LMM, 2,048 terminal-measure paths | Physical paths |
| `lmm_terminal_measure/displaced_black_unit_call` | Displaced Black call on a unit notional | Prices |

The LMM forward axis holds horizon/steps fixed; at eight steps its alive-forward-step
counts are 68/148/308 for 10/20/40 forwards; the step axis has counts 148/296/592.
Forwards/steps throughput is not a claim of linear complexity. Preflight checks all
states, frozen F0, nonterminal homogeneous-state drift and the analytic driftless
terminal-forward path.

`fourier_pricing` registers:

- `cos_batch/{16,64,256}`: Black-Scholes scalar COS batches with `CosConfig(64, 10.0, 1e-8)`,
  linear strikes 70..130. Checks use a fixed QuantLib grid, `bs_price` and bit-exact repeat.
- `cos_merton_jump/{16,64,256}`: Merton jump-diffusion scalar COS batches (`CosConfig(64, 10.0, 1e-8)`),
  checked against no-arbitrage bounds, published reference, Black-Scholes limits and repeat.
- `cos_vg/{16,64,256}`: Variance Gamma scalar COS batches (`CosConfig(64, 10.0, 1e-8)`),
  checked against no-arbitrage bounds, exact analytical reference, Black-Scholes limit and repeat.
- `heston_fourier_scalar_batch/{1,16,64,256}`: N independent checked scalar calls;
  each includes CF/grid construction and adaptive refinement.

`migration_matrix` registers:

- `migration/simulate_1000_physical_paths/{5,10}`: 1,000 recorded physical paths
  from state zero over five years. Throughput is physical paths.
- `migration/empirical_matrix_500_per_state_2500_physical_paths/5` and
  `migration/empirical_matrix_500_per_state_5000_physical_paths/10`: 500 paths per
  initial state, including the absorbing state.
- `generator_from_transition/{5,10}`: Matrix logarithm + Kreinin-Sidenius generator extraction
  from 1Y transition matrix, verified via `exp(Q*1) ≈ P` and generator invariants.
- `projection_exp_qt/{5,10}`: Padé matrix-exponential projection `exp(Q*5)` verified
  entrywise against the analytical CTMC transition law within `1e-11`.

`liquidity` registers:

- `models_liquidity_estimators/{roll_effective_spread_16384,amihud_illiquidity_16384,kyle_lambda_16384}`:
  16,384 observations, alternating +/- .01 returns and positive volumes. Throughput is observations.
- `almgren_chriss_trajectory/{20_steps,252_steps}`: Optimal execution trajectory under linear
  temporary impact (`delta = 1.0`), verified for quantity conservation and risk-averse front-loading.

`pde_solvers` registers:

- `pde_1d_bs_european/{100x100,200x200}`: Damped Crank–Nicolson 1D sinh-concentrated Black-Scholes European call.
- `pde_1d_bs_american/{100x100,200x200}`: Three-grid American projection with 7N theta steps, a put verified against QuantLib and Leisen–Reimer with 1,201 steps.
- `pde_2d_heston_adi/{51x25x50,101x41x100}`: 2D Heston MCS-ADI with damping halfsteps verified against QuantLib and Heston Fourier.
- `pde_1d_thomas_kernel/{200,1000}`: 1D implicit `ThetaStepper` heat step verified against a precomputed discrete sine eigenmode.

`tree_pricing` registers:

- `binomial_american_put/{201,501,1001}`: Leisen–Reimer American put verified against QuantLib and a 2,001-step tree.
- `hw1f_trinomial_calibrate_and_price/{50,100}`: Hull-White 1F trinomial calibration + callable bond backward induction with kink smoothing.
- `short_rate_tree/{ho_lee_100,bdt_100,bk_100}`: Ho-Lee, BDT and Black-Karasinski calibration + callable bond pricing.
- `rates_credit_2f_tree/{calibrate_50,price_50,price_100,price_50_node_coupons,sample_paths_2048x50}`: Two-factor rates-credit lattice calibration, explicit scheduled claims with production exercise caps, floating node-coupon folding and 2,048-path sampling. The full callable bond PV and OAS benchmarks run in `valuations/fixed-income/benches/bond_rates_credit.rs`.

`volatility_models` registers:

- `sabr_smile_eval/{16,64,256}` and `sabr_calibration/{7_strikes,15_strikes}`
- `svi_calibration/{11_strikes,25_strikes}`
- `implied_vol_batch/{black_64,bachelier_64}`
- `local_vol_extract/10x25` (pointwise Dupire on arbitrage-free SSVI) and `local_vol_calibration/2x5` (PDE-calibrated nonzero-carry SSVI, sample size 20)
- `rough_heston_fourier/atm_1y` (sample size 10)
- `vol_surface_arbitrage/10x25` (full 4-check arbitrage suite)
- `fx_delta_surface/{materialize_8x5,eval_batch_64}`
- `variance_replication/{64_strikes,256_strikes}` (Carr-Madan forward variance)

`closed_form_and_rates` registers:

- `closed_form_batch/{bs_price_many_256,bs_greeks_many_256,bs_implied_vol_64,black76_64,bachelier_64}`
- `closed_form_exotics/{asian_geom_252,asian_tw_252,barrier_64,lookback_64,quanto_64}`
- `rates_hull_white_analytic/{bond_option_64,cap_floor_20y_80q}`
- `rates_hw1f_engines/{mc_forwards_2048_20q,lsmc_fixed_cash_2048_12q}` measures
  quarterly forward observation and issuer exercise on a fixed cash schedule.
  The schedule supplies USD 100 at 3.25 years and a USD 100 call amount at
  each preceding quarter. The engine discounts all payments. The integrated
  TARN and callable range accrual cases run in
  `valuations/exotics/benches/rate_exotics_pricing.rs`.
- `rates_dtsm/{diebold_li_fit_250x10,pca_fit_250x10}`

The independent HW1F PV of USD 90.605943 uses backward induction under each
quarterly forward measure, linear interpolation on 14,001 centered OU states
from −0.21 to 0.21 and 128-point Gauss–Hermite integration. The curve is flat
at 3% continuously compounded, mean reversion is 0.05 and volatility is 0.015.
The 64- and 192-point checks agree within USD 0.00005. The USD 0.41 allowance
covers finite policy fitting and sampling. An offline NumPy PCG64 run with
seed 12030, 80,000 training and 240,000 independent valuation paths, exact
joint OU state and integral draws and a quadratic policy gave USD 90.60148
with unpaired path standard deviation 4.128.

`correlation_and_credit` registers:

- `copula_conditional_pd/{gaussian_125,student_t_125,rfl_125,two_factor_gaussian_125}`
- `portfolio_loss_mc/{125x5000_gaussian_serial,125x5000_gaussian_parallel,125x5000_student_t_parallel,125x5000_corr_recovery_parallel}`
- `merton_credit/{calibrate_from_equity_64,default_prob_term_20,simulate_2000x52}`
- `credit_pool/{per_name_100_60m,copula_based_60m,richard_roll_prepay_60m}`
- `credit_toggle_lgd_waterfall/{nested_mc_toggle_1000,workout_lgd_100,recovery_waterfall_50}`

`mc_extended` registers:

- `mc_parallel_scaling/{gbm_40000_serial,gbm_40000_parallel,heston_20000_serial,heston_20000_parallel}` (preflight pins serial ≡ parallel bitwise)
- `mc_payoffs/{asian_arith,barrier_cont,lookback_cont,autocallable_12q,cliquet_12m,range_accrual_252}`
- `mc_processes/{rough_bergomi,cheyette_rough,schwartz_smith,cir_qe,local_vol,credit_line}`
- `mc_greeks/{lrm_delta_vega,finite_diff_delta_crn,finite_diff_gamma_crn}`
- `mc_simulate_paths/{gbm_5000x100,heston_2000x52,path_capture_500_of_5000}`
- `mc_cholesky_fbm/{64,128}` (each column checked against independent NumPy factors)

The two rough process cases time `simulate_paths` over 500 independent
one-year paths of 64 steps. Before timing, both check terminal factor means
and sample standard deviations. Separate production `McEngine` runs check
the mean and standard error of undiscounted European calls on spot and on
the terminal short rate. The earlier NumPy sampling bands and analytic
forward check remain in force. A separate NumPy PCG64 sample of 100,000
paths (seed 12030) gave call means of 8.61310 and 0.00183053 with standard
errors 0.02927 and 0.00000845, consistent with the historical 8.62391 and
0.00182931 targets. The respective 500-path allowances of 2.07 and 0.00059
are about five sampling errors. With zero Cheyette amplitude, the rate
controls use the one-year shift and exact OU decay.

Independent V8 references use Random123 Philox4x32-10 with key 42, streams
0 through 499 and 52-bit midpoint Box–Muller normal triples. Direct
Riemann–Liouville kernel integration on each cell, an independent newest-cell
residual and the discrete row variance give the compensated volatility
driver. The reference evolves log spot by left-point integration and applies
the frozen Gaussian transition to both Cheyette factors. The absolute replay
bounds allow for floating-point differences in elementary functions and
summation.

## Pre-C0 B3 additions

These bounded additions establish workloads and independent numerical contracts;
they do not optimize production code or establish a timing improvement.

- `sobol_bridge_price/{arithmetic_uniform8_points4096,arithmetic_uniform32_points4096,arithmetic_uniform40_points4096,arithmetic_uniform32_points16384,arithmetic_irregular17_points4096,arithmetic_uniform32_points4096_no_bridge}`
  prices arithmetic Asian fixtures through the supported single-factor Sobol
  path. Complete TimeGrid/run preparation remains timed. Runs are serial with
  dependent Sobol points, 16 replicates, no antithetic sampling or capture; use the
  separate convergence panel rather than IID standard errors for these points.
- `scaling_lmm_forwards_fixed_2y_8_steps/80` extends the fixed-work tenor axis.
  `scaling_lmm_controls_fixed_2y_8_steps/{factors3_forwards40,loading_knots_forwards20}`
  adds two controls. The loading knots are exactly .75/1.25; the three-factor
  innovation is [.4,-.2,.1]. One-factor LMM is an expected validation failure,
  since the current supported dimension is two or three factors.
- `lmm_terminal_measure/forwards40_estimators2048_steps8` times model and grid
  validation, RNG and workspace setup, 2,048 ordinary physical paths and
  production statistics on the raw last forward. Its fixed tolerance uses
  the driftless forward's lognormal variance. The separate
  `lmm_terminal_measure/displaced_black_unit_call` checks a two-year unit
  option against an independent QuantLib price. Product settlement and
  discounting belong to valuations.
- `heston_fourier_scalar_batch/1` times one scalar public call at the ATM
  strike of 100. The 16/64/256 batches consume each scalar price individually.
- Two additive full public-pricer LMM consumer rows live in the existing
  valuations `mc_pricing` target, under
  `mc_lmm_consumer/{single_exercise_20f_2048_estimators,two_exercise_20f_2048_estimators}`.
  They preserve all previously accepted valuation rows. Each uses matching
  single-curve semiannual schedules, 20 forwards, 2,048 estimators/4,096 physical
  paths, and includes schedule/parameter/grid construction inside pricing.

The [LMM panel](../tests/performance/lmm.rs) uses independent NumPy
covariance, drift, step and fixing controls. The Heston panel records
inversion controls, tail bounds and errors. Model and consumer records use
`CCM_MODEL_NUMERICS_OUTPUT`, `CCM_HESTON_NUMERICS_OUTPUT` and
`CCM_LMM_CONSUMER_NUMERICS_OUTPUT` separately from benchmark timings.

## Running checks and measurements

Use the scoped mise task; for example:

```sh
mise run rust-bench-crate -- finstack-quant-models pde_solvers --test
mise run rust-bench-crate -- finstack-quant-models tree_pricing --test
mise run rust-bench-crate -- finstack-quant-models volatility_models --test
mise run rust-bench-crate -- finstack-quant-models closed_form_and_rates --test
mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --test
mise run rust-bench-crate -- finstack-quant-models mc_extended --test
mise run rust-bench-crate -- finstack-quant-models fourier_pricing --save-baseline pre-opt
mise run rust-bench-crate -- finstack-quant-models fourier_pricing --baseline pre-opt
```

`--test` is Criterion correctness/smoke mode and records no timing baseline. The task
supports `--filter`, `--test`, `--save-baseline` and `--baseline`; baseline flags are
mutually exclusive and cannot accompany `--test`. It does not forward arbitrary
feature/no-run flags. Run every declared target serially for clean, contention-free
baselines. Benchmark sampling is configured by `FQ_BENCH_SAMPLE_SIZE`,
`FQ_BENCH_WARM_UP_TIME`, `FQ_BENCH_MEASUREMENT_TIME` and `FQ_BENCH_NRESAMPLES`.
Archive raw results before Criterion overwrites them, and keep source/toolchain/thread
policy matched.

`mise run rust-test` and the ordinary `mise run all` gate do not execute Criterion
targets. Rust lint tasks omit benches. Explicit checked benchmark execution is
therefore required in addition to appropriate owner tests. No performance gain is
established by a passing smoke run, and repaired workload boundaries need a fresh
baseline. See the [performance review](../../../benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE_REVIEW.md).
