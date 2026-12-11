# Performance Audit Handoff — `finstack-quant/models/src/`

**Executive Summary:** A line-by-line read-only audit of the compute-intensive numerical engines in `finstack-quant-models` identified **18 high-confidence optimization opportunities** spanning Monte Carlo simulation & discretizations, LSMC & SVD least-squares regression, LMM drift, rough volatility (Rough Heston & Volterra), Fourier/COS & Heston characteristic functions, 1D/2D PDE solvers, credit migration & portfolio loss simulation, interest-rate/credit lattices, and liquidity estimators. Every finding below cites verified file paths, line numbers, affected benchmarks/consumers, precision/determinism invariants (`INVARIANTS.md`, `tests/performance/*`, bit-pin tests), and explicit warnings for previously rejected or bit-pinned paths.

---

## 1. Observation

All observations below were verified directly via `view_file` and `rg` against the current workspace under `/home/antigravity/jeickmeier/finstack-quant`.

### 1.1 Monte Carlo Core Engine & Discretizations

1. **Per-path `Money` double float↔ASCII round-trip on every ITM path (`McEngine`):**
   - `finstack-quant/models/src/monte_carlo/engine/simulation.rs:211, 427-428` evaluates every path via `payoff.value(*currency)?.amount()`.
   - Built-in payoffs (`payoff/vanilla.rs:94`, `payoff/asian.rs:418`, etc.) call `Money::from_model_value(amount, currency)`.
   - `finstack-quant/core/src/money/types.rs:342-347` calls `f64_to_decimal_model_value` (`core/src/decimal.rs:370-430`), which for any non-integer float formats `value.abs()` via `write!(buf, "{:e}", ...)` and parses ASCII digits into `Decimal`.
   - Calling `.amount()` immediately invokes `decimal_to_f64_nearest` (`core/src/decimal.rs:301-336`), whose Clinger fast path only applies when `|mantissa| <= 2^53` (`~9e15`). Random 16–17 digit MC payoffs spill into `decimal_to_f64_nearest_slow` (`decimal.rs:323-336`), which executes a **second** `write!(buf, "{}e-{}", ...)` + `text.parse::<f64>()`.
   - Every ITM path in `McEngine` (and `Hw1fMcPricer` at `rates/hw1f/mc.rs:109`) therefore pays **two float-to-ASCII formats and two ASCII-to-float/Decimal parses** just to round-trip an `f64` back to `f64`.

2. **Per-path heap allocation (`Box<PathStateExtras>` + `SmallVec` spill) in `McEngine`:**
   - `engine/simulation.rs:187, 255, 369, 385` constructs a fresh `let mut path_state = PathState::new(0, 0.0);` on every single path (and twice per antithetic pair).
   - `traits.rs:344-350` (`PathState::set_indexed_spot`) and `set()` allocate `Box::new(PathStateExtras::default())` on first use. `indexed_spots` is `SmallVec<[Option<f64>; 4]>`, so any process with `> 4` assets/forwards (`MultiGbmProcess` in `process/gbm.rs:456-463`, `LmmProcess` in `process/lmm.rs:392-414` which also inserts `"lmm_numeraire"` and `"lmm_first_alive"` into `FxHashMap`) performs 2–3 heap allocations and frees **per path**.

3. **`QeHeston` & `QeCir`: 3 redundant `exp_m1()` calls + redundant `sqrt()` per step:**
   - `discretization/qe_heston.rs:289` precomputes `exp_kappa_dt = (-model.kappa * dt).exp()` in `QeHestonStepConstants`.
   - However, `qe_heston.rs:329` calls `qe_regime_with_exp` (`discretization/qe_common.rs:256-306`), which calls:
     - `qe_common.rs:76`: `let one_minus_exp = -(-kappa_dt).exp_m1();` (inside `qe_conditional_moments_with_exp`)
     - `qe_common.rs:280`: `let immigration = theta * -(-kappa * dt).exp_m1();` (Case A — the ~99% common Heston path)
     - `qe_common.rs:284`: `-(-kappa * dt).exp_m1() / kappa` (third `exp_m1` of the exact same constant!)
     - `qe_common.rs:286`: `integrated_decay.sqrt()` (loop-invariant across all paths/steps)
     - `qe_common.rs:291, 132, 172, 176-177`: computes `sqrt_a_per_sigma`, squares `a = (sigma * sqrt_a_per_sigma).powi(2)`, then calls `a.sqrt()` and `mean_square.sqrt()` again in both `sample()` and `normalized_leverage()`.
     - `qe_heston.rs:340, 343`: recomputes step-invariant `a_times_sigma` and `(1.0 - rho) * (1.0 + rho)` on every step.
   - `discretization/qe_cir.rs:76-119` does not implement `prepare()` or `step_at()` at all, recomputing `exp(-kappa * dt)` plus all three `exp_m1()` calls on every step.

4. **`ExactHullWhite1F` never overrides `step_at()` — recomputes `exp()`, `exp_m1()`, and binary search on every step:**
   - `discretization/exact_hw1f.rs:243-274` only caches a single `Hw1fStepConstants { exp_kappa_dt, std_dev }` in `prepare()` and does NOT override `step_at()`, even though `ExactHullWhite1F::prepare_grid` (`exact_hw1f.rs:223-240`) already constructs `Vec<HullWhiteStep>` containing `(exp_kappa_dt, theta_contribution, std_dev)` per grid interval.
   - Consequently, every single step of `hw1f_pricer/paths/20000` (5,040,000 steps) calls `HullWhiteStep::compute` -> `params.theta_mean_contribution(t, dt)` (`process/ou.rs:238-256`), which runs `(-kappa * 0.0).exp()`, `(-kappa * dt).exp_m1()`, and `self.theta_at_time(start)` (`partition_point` binary search), plus finiteness checks on all 5M steps.
   - Constraint observed: `exact_hw1f.rs:617-673` (`direct_hw1f_cache_checks_process_and_clears_empty_preparation`) verifies calling `disc.step()` with a different `HullWhite1FProcess` does not use stale cached constants.

5. **`ExactMultiGbm` lacks `prepare()`/`step_at()`, multiplies by `x[i]` then immediately divides by `x[i]` twice per asset per step:**
   - `discretization/exact.rs:186-240` calls `process.drift(t, x, drift_vec)` (computing `(r_i - q_i) * x[i]`), `process.diffusion(t, x, diff_vec)` (computing `sigma_i * x[i]`), then `recover_rate_coefficients` which performs **two `f64` divisions** (`drift_vec[i] / x[i]`, `diff_vec[i] / x[i]`) plus `dt.sqrt()` per asset per step, and requests `work_size = 5 * dim` (zeroed at the start of every path by `simulation.rs:185`).
   - Verified via `rg`: the only `ProportionalDiffusion` implementors in the crate are `GbmProcess` (`process/gbm.rs:367`) and `MultiGbmProcess` (`process/gbm.rs:494`).

6. **`RoughHestonHybrid::step` (O(n²) Volterra kernel) doubles FLOPs & memory and blows L1 cache on uniform grids:**
   - `discretization/rough_heston.rs:199-203` defines `noise_weight[step, j] = kernel_int[step, j] / dt_grid[j]`. Because `dt_grid[j]` depends ONLY on `j` (not `step`), the inner O(n²) loop (`rough_heston.rs:259-265`):
     ```rust
     volterra_sum += work[j] * self.kernel_int[w];
     volterra_sum += work[n + j] * self.noise_weight[w];
     ```
     computes `work[j] * K[step, j] + (work[n + j] / dt[j]) * K[step, j] = (work[j] + work[n + j] / dt[j]) * K[step, j]`.
   - Storing the combined integrand in `work[step]` eliminates `noise_weight` completely (halving FLOPs and table memory) while keeping `work_size = 2 * n + 1` and `work[2 * n]` as the step counter (checked by `mc_hot_paths.rs:280`, `mc_scaling.rs:294`, and `rough_heston.rs:445, 478, 491`; no external code reads `work[n + j]`).
   - Furthermore, on uniform grids (`mc_hot_paths`, `mc_scaling`, `mc_atm_price_matches_fourier_pricer`), `kernel_int[step, j]` depends solely on lag `step - j`: a 1D reversed lag array of length `n` reduces the table at `n = 252` from **510 KB** (two triangular matrices, L2/L3-resident) to **2 KB** (100% L1-resident) and cuts `RoughHestonHybrid::new` from O(n²) to O(n) `powf` calls.
   - Also inside `step`: 4 bounds-checked slice accesses in the O(n²) inner loop, `v_current.sqrt()` computed twice + `(v_current * dt).sqrt()`, `(1 - rho^2).sqrt()` and `dt.sqrt()` recomputed per step (`rough_heston.rs:242, 247, 268, 271, 273`).

7. **`RiemannLiouvilleVolterra::generate`: 2 per-path heap allocations + backward-stride bounds-checked convolution:**
   - `rng/volterra.rs:244-269` allocates `dw = vec![0.0; n]` and `near = vec![0.0; n]` on every call (once per path). `near[k - 1]` is read exactly once and does not need a buffer at all.
   - Line 264 indexes `self.far_weight[k - j]` backwards inside the O(n²) inner loop with per-iteration bounds checks. Storing a reversed `far_weight_rev` slice turns the inner loop into a contiguous forward slice zip `&far_weight_rev[n - k..n - 1]` × `&dw[..k - 1]` with identical `j = 0..k-1` summation order (bit-identical) and zero bounds checks.

8. **`LmmProcess::compute_drift` & `LmmPredictorCorrector::step`:**
   - `process/lmm.rs:287-326`:
     - Calls `self.params.factor_loadings(j, t)` -> `vol_period(t)` (`binary_search_by` on `vol_times`) **inside the O(n²) inner loop** (up to 3,160 binary searches per drift call at `n = 80`, all for the same `t`).
     - Recomputes `tau_j * (f_j + d_j) / (1.0 + tau_j * f_j)` (an `f64` division) **O(n²) times** even though it depends only on `j`.
     - Uses `.iter().zip().take(nf).map().sum()` inside the O(n²) loop although `validate()` guarantees `nf ∈ {2, 3}`.
   - Historical context from `benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md:89-101` & `tests/performance/lmm_extreme.rs:21-59`:
     - Campaign candidate I5 replaced the O(n²·K) pairwise loop with an O(n·K) reverse weighted factor-tail contraction, delivering **82.5% reduction on LMM caplet (37.4→6.6 ms)**, **51% on Bermudan swaption (196.5→95.3 ms)**, and **45–91% on 10–80-forward sweeps**, and passed the entire 15,046-component `tests/performance/lmm.rs` panel.
     - It was rejected ONLY because extreme-magnitude signed loadings (`~1e150`–`1e308` in `tests/performance/lmm_extreme.rs:23, 42`) overflowed `weight[j] * lam_j[k]` before pairwise cancellation produced `0.0`.
     - An explicit magnitude guard (`max_weight <= 1e100 && max_loading <= 1e100`) guarantees `n * max_weight * max_loading^2 <= 1e304 << f64::MAX` (mathematically impossible to overflow on any ordinary input) while falling back to the exact pairwise loop on extreme inputs like `lmm_extreme.rs`.
   - `discretization/lmm_predictor_corrector.rs:61-147`:
     - Calls `step_is_aligned(t, dt)` (2 binary searches) on every step even after `McEngine` validated the grid.
     - Calls `factor_loadings(i, t)` + recomputes `diff_sum`, `lam_sq`, and `m_curr = drift_curr[i] / x_disp` **twice** per alive forward per step.
     - `compute_drift` multiplies by `x_disp` (`lmm.rs:324`) and `LmmPredictorCorrector` immediately divides by `x_disp` (`lmm_predictor_corrector.rs:110, 134, 137`) twice per step.

9. **`PathDependentPricer` Sobol loop eagerly runs 10-round Philox block on every path for unused auxiliary RNG:**
   - `pricer/path_dependent/pricer.rs:280-286` constructs `PhiloxRng::with_stream(...)` inside `SobolPathStream` on every Sobol path (`4,096`–`16,384` paths).
   - `rng/philox.rs:107-118` eagerly executes `generate_block()` (10 rounds of Philox4x32-10) in `with_stream()`, even though `SobolPathStream::aux` is ONLY read when `payoff.needs_uniform_random()` is `true` (false for Asian/European/lookback payoffs).
   - `pricer.rs:158, 234, 674` also builds `process.metadata()` (allocating `String`s and maps) even when path capture is disabled, and twice inside `price_with_sobol`.

10. **LSMC & Shared Least-Squares Solver (`lsq.rs`, `lsmc/engine.rs`, `lsmc/pricer.rs`, `rates/hw1f/lsmc.rs`):**
    - `monte_carlo/pricer/lsq.rs:37-68` (`solve_least_squares`): used by `LsmcEngine`, `polynomial.rs:96`, `valuations/rates/src/swaption/pricing/{lmm_bermudan,monte_carlo_lsmc}.rs`, and benchmarked directly in `mc_hot_paths` (`lsq_regression`) & `mc_scaling` (`scaling_lsq_observations/{100,500,2000}`).
      - Copies row-major `design` into column-major `DMatrix`, copies `y` into `DVector`, then runs full `n × k` `x_matrix.svd(true, true)` (allocating and accumulating an `n × k` left singular matrix `U` via Golub-Kahan bidiagonalization on `n = 500..5,000, k = 3..5`).
      - Chan's R-SVD (thin Householder QR applying reflectors directly to `y` without forming `Q`, followed by `k × k` SVD on `R`) has identical singular values and condition number (`κ(R) = κ(X)`, never forming `X^T X`) with O(k²) instead of O(n·k) SVD work and memory.
    - `pricer/lsmc/engine.rs:166` + `pricer/lsmc/pricer.rs:15-65`: creates `ExactGbm::new()` and **never calls `disc.prepare(process, &time_grid)`**, calling unprepared `disc.step()` (`dt.sqrt()`, `(r-q)*dt`, `0.5*sigma^2*dt`) and 1-element `path_rng.fill_std_normals(&mut z)` on every step of both primary and antithetic paths.
    - `pricer/lsmc/engine.rs:513-596`: computes `(-discount_rate * time_to_cashflow).exp()` inside `for i in 0..num_paths` (~65,000 `exp()` calls per run when only `num_steps` discrete time offsets exist); calls `regression_coefficients_with_basis` which allocates `design` (`n * k`) and `basis_vals` per exercise date, then discards `design` and **re-evaluates `basis.evaluate(spot)` and `exercise.exercise_value(spot)` a second time** for every ITM path (`engine.rs:548-561`); accesses row-major `PathMatrix` with stride `num_steps + 1` (104B > 64B cache line) during backward induction.
    - `rates/hw1f/lsmc.rs:99-118, 204-242`: same full `n × k` SVD in `Policy::fit`, plus `snapshots: Vec<Snapshot>` stores `basis: Vec<f64>` per snapshot (`n_paths * n_ex` individual heap allocations — e.g. 400K tiny `Vec`s) and allocates a separate `retained = vec![0.0; count]` only to copy it into `snapshots`.
    - `rates/hw1f/mc.rs:160-206`: `Hw1fPaths::simulate` runs strictly serially and replays `base_rng.substream(path_id)` + Philox + Box-Muller **twice** per antithetic pair instead of evolving both legs from one normal draw.

### 1.2 Fourier & Heston Closed-Form Pricers

11. **COS Pricer (`fourier/cos.rs` & `fourier/law.rs`) — 50% dead iterations for Gaussian + loop-invariant transcendentals:**
    - `fourier/law.rs:199` returns `phase = 0.0` for `Law::Gaussian`. In `fourier/cos.rs:284-322`, every odd `i` (`i % 2 == 1`) yields `phase_component = ±sin(0.0) = 0.0`, `term = 0.0`, and `radial * 0.0 = 0.0` — **50% of all loop iterations in `bs_cos_price` (`cos_batch/{16,64,256}`) are completely dead work**.
    - Inside `for i in 0..n` (`cos.rs:284-322`), for ALL laws (Gaussian, Merton, VG):
      - `(-ell).exp_m1()` (`cos.rs:303`) is loop-invariant yet called `n - 1` times per strike.
      - `gap.exp()` (`cos.rs:305`) is loop-invariant yet called `n` times per strike.
      - `log_modulus.exp()` is computed **twice** per iteration (`cos.rs:317, 320`).
      - `z.sin()` and `(0.5 * z).sin()` (`cos.rs:298`) execute two trig calls where `(0.5 * z).sin_cos()` gives both `sin(z) = 2*s*c` and `1 - cos(z) = 2*s*s` in one call.
      - `Law::Gaussian` still calls `0.0_f64.cos()`/`sin()` on every iteration.
      - `Law::Merton` (`law.rs:216-217`) computes `a.exp_m1()` twice and `a.exp()` twice (`a.exp() = a.exp_m1() + 1.0`).

12. **Heston Fourier Pricer (`volatility/heston.rs`, `closed_form/heston/{strip_pricer,fourier_prices}.rs`):**
    - `volatility/heston.rs:366-463` (`heston_pj_characteristic_function`) is evaluated `2 × 16 × (200 + 800) = 32,000` times per scalar `heston_call_price_fourier` call (grid iter 0 + 4× panel refinement iter 1):
      - Executes **5 calls to `Complex::norm()` (`libm::hypot`)** per CF eval (`heston.rs:409, 410, 426, 438`: `bm.norm()`, `d.norm()`, `g_denom.norm()`, `(d*t).norm() < 1e-4`, `w.norm() < 1e-4`), all replaceable with `norm_sqr()` or `L1`/`L∞` fast-path guards with exact `hypot` fallback only near the threshold.
      - Executes **5 `Complex::div` calls** per CF eval, dividing by `g_denom` **three separate times** (`heston.rs:415, 416, 436`): `scaled_g = scaled_difference / g_denom` can be computed once and reused for both `g = sigma_sq * scaled_g` and `scaled_w = scaled_g * one_minus_exp / (one - g)`.
      - `strip_pricer.rs:95, 125-126` computes `psi / (i * phi)` via general `Complex::div` instead of `Complex::new(psi.im * inv_phi, -psi.re * inv_phi)` and calls `psi.norm()` (`hypot`) inside the tail window (`strip_pricer.rs:123`) instead of tracking `max_norm_sqr` and taking one `sqrt()` at the end.
      - `strip_pricer.rs:169-179` (`probability`): calls `(-i * *phi * log_strike).exp()` (which runs `0.0_f64.exp()` + `sin_cos()`) twice per node (once for P1, once for P2) and **even on underflowed zero nodes** (`cached == 0`, which is >60% of the 12,800-node refined grid!). Skipping `cached == 0` and using `(-phi * log_strike).sin_cos()` once for both P1/P2 eliminates all redundant `exp(0)` and `sin_cos` calls.
      - `fourier_prices.rs:41, 143` (`call_strike`): allocates `grid`, `psi1_over_iphi`, `psi2_over_iphi` (~600 KB across 12,800 nodes) + 1-element `Vec<f64>` twice per scalar price, even though single-strike pricing can stream Gauss-Legendre panels on the stack with zero heap allocations.
      - `strip_pricer.rs:235-236` recomputes `(-q*t).exp()` and `(-r*t).exp()` already computed at lines 213–214.
    - Note on `tests/performance/heston_probabilities.rs`: ignored panel asserts `to_bits()` equality between `HestonStripPricer::probability` and `original_probability` (and between `heston_call_price_fourier` and `original_public_call` calling `HestonStripPricer::new`).

13. **Rough Heston Fourier Pricer (`volatility/rough_heston.rs:221-298`):**
    - `FractionalRiccatiSolver::solve_d` allocates two `Vec<Complex64>` (`d`, `f_vals`) per frequency `u`, indexes `self.history_weights[step - j - 1]` backwards inside the O(n²) inner loop, recomputes loop-invariant `minus_linear * minus_linear` and two `Complex::div`s (`4*quadratic / minus_linear^2`, `2 / minus_linear`) inside `for step in 0..n` (`lines 271, 277`), and invokes **5 `Complex::norm()` (`hypot`)** calls per step (`lines 281-282`).

### 1.3 Credit Migration, Portfolio Loss & Liquidity

14. **Credit Migration Gillespie Simulator (`credit/migration/simulation.rs:459-605`):**
    - `next_jump` (`simulation.rs:543-583`) reads row `state` of a **column-major** `nalgebra::DMatrix` (`r#gen.data[(state, j)]`) twice per jump to recompute the static exit intensity `lambda` and static categorical jump CDF `q_sj / lambda` from scratch on every single jump of every path (`migration_matrix` benchmark).
    - `empirical_matrix` (`simulation.rs:475-480`) loops `n_paths_per_state` times for absorbing states (`lambda < 1e-15`), scanning the full row each time.
    - `simulate_path` (`simulation.rs:593`) allocates `Vec::with_capacity(8)` (128B) per path even when average transition count is ~0.5–1.5.

15. **Portfolio Loss Simulation (`correlation/portfolio_loss.rs:637-715`):**
    - Allocates `factors = Vec::new()` + `try_reserve_exact` **per path** (up to `MAX_PORTFOLIO_LOSS_PATHS = 1,000,000` heap allocations under Rayon!).
    - Inside the innermost `(path, exposure)` loop (up to 125M iterations):
      - Divides `dot / rho.sqrt()` (`line 679`), then passes `systematic` into dynamic-dispatched `Box<dyn Copula>::latent_variable` (`line 683`, e.g. `student_t.rs:472`), which **immediately multiplies back by `rho.sqrt()`** and also recomputes `(1.0 - rho).sqrt()` and `w.sqrt()` on every exposure!
      - Uses `NeumaierAccumulator` + `Result` check even for 1-factor portfolios.
      - Draws 1 normal at a time via `rng.next_std_normal()?`.
    - `from_losses` (`portfolio_loss.rs:328`) performs a full O(N log N) sort of up to 1M losses to extract one quantile and upper tail mean (note: `core::math::stats::empirical_upper_tail_mean` at `core/src/math/stats/quantile.rs:602-629` validates the full slice is sorted, so O(N) `select_nth_unstable_by` requires a core helper or tail-only API).

16. **Liquidity Estimators (`liquidity/estimators.rs:38-138`):**
    - `mean_return_per_volume` (`amihud_illiquidity`, lines 83–138) calls `libm::frexp` twice and `libm::ldexp` 1–2 times on **every single element** (16,384 elements in `liquidity` benchmark) to guard against extreme exponents (`1e±308`), blocking SIMD and paying ~50–80 cycles/element on ordinary financial inputs (`1e-100..1e100`).
    - `roll_effective_spread` (`lines 38-61`) scans `returns` in 3 separate passes (`any(!is_finite)`, `sum`, indexed `for i in 1..n` covariance) instead of 2 passes (fused finiteness+sum, then slice-zipped covariance).

### 1.4 PDE Solvers & Lattice Trees

17. **1D & 2D PDE Solvers (`pde/{solver,stepper,exercise,adi,operator}.rs`):**
    - **2D ADI (`pde/adi.rs:372-659`):**
      - Time-homogeneous 2D solves (e.g., Heston PDE) execute 2 identical x-sweeps and 2 identical y-sweeps with constant `alpha = theta * dt` per time step (~200 identical tridiagonal solves per line for 100 steps), re-factoring every tridiagonal matrix from scratch (2 `f64` divisions + pivot check per node) on every sweep! Pre-factoring `(d, w, inv_d)` once per `alpha` in `AdiWorkBuffers` removes ~99% of divisions.
      - On damping halfsteps (`adi.rs:372-422`), `apply_x_operator` and `apply_y_operator` sweep the entire 2D grid only to be immediately overwritten with `ax_u.fill(0.0); ay_u.fill(0.0)` at lines 420–421!
      - `apply_y_operator` (`adi.rs:565-573`) and `implicit_y_sweep` (`adi.rs:643-657`) copy contiguous y-rows into/out of scratch buffers `y_line`/`line_out` unnecessarily.
    - **1D Solver (`pde/stepper.rs:254, 272`, `solver.rs:307-345`, `exercise.rs:188-196`):**
      - `theta_step` allocates 3 `Vec<f64>`s per step (`apply_explicit` + `solve_thomas`).
      - `march_american` + `EarlyExercise::penalized_solve` allocates **7–8 `Vec`s per step** (`rhs`, `current`, `active`, `shift`, `penalized_rhs`, `scratch`, `previous`, `boundaries`).
      - Constraint observed: `pde/solver.rs:529-598` (`stepper_bit_pin`) pins exact `to_bits()` for 1D European solves (both macOS and Linux libm pins).

18. **Lattice Trees (`trees/two_factor_rates_credit/pricing.rs`, `trees/binomial_tree.rs`, `trees/tree_framework.rs`, `rng/fbm.rs`, `discretization/{rough_bergomi,cheyette_rough}.rs`):**
    - **`RatesCreditTree` (`trees/two_factor_rates_credit/pricing.rs:65-95, 226-285`):**
      - Line 263 computes `let df = (-(r_t + oas_decimal) * dt).exp();` **inside `for j in 0..=k`** even though `r_t` depends only on `(k, i)` — **O(N³) `exp()` calls instead of O(N²)** (34× redundant at 100 steps!).
      - Line 247 recomputes `p_h = mean_reverting_up_prob(h_t, ...)` (`dt.sqrt()` + division) inside `for i { for j }` (**O(N³) instead of O(N²)**).
      - In `folded_increment_values` (`pricing.rs:78-90`), `p_surv = (-effective_hazard(h) * dt).exp()` and `p_h` are recomputed inside `for i { for j }` (**O(N³) instead of O(N²)**), and 3 `(steps+1)^2` buffers are allocated per coupon.
    - **`BinomialTree` (`trees/binomial_tree.rs:49-50, 98, 104`) + `tree_framework.rs:151-187`:**
      - `OptionValuator::value_at_node` performs **two `FxHashSet<usize>::contains(&state.step)` lookups per node** across all `N*(N+1)/2` nodes instead of indexing a `Vec<bool>` / `Vec<u8>`.
      - `resolve_level` (`tree_framework.rs:151-187`) allocates up to 4 `Vec`s per step on callable/putable lattices and runs 4 passes even when all `floor`/`cap` are `None`.
      - Constraint observed: `binomial_tree.rs:502-552` (`binomial_tree_prices_are_bit_pinned`) pins exact `to_bits()`.
    - **`CholeskyFbm::generate` (`rng/fbm.rs:141-148`)**: traverses a column-major `nalgebra::DMatrix` row-by-row (stride-`n` cache misses) instead of packed lower-triangular row-major `Vec<f64>`.
    - **`RoughBergomiEuler` (`discretization/rough_bergomi.rs:111-121`) & `CheyetteRoughEuler` (`discretization/cheyette_rough.rs:129-140`)**: lack `prepare()`/`step_at()`, recomputing `t.powf(2*h)`, curve lookup, `dt.sqrt()`, and `(1 - rho^2).sqrt()` on every step.

---

## 2. Logic Chain

### Prioritization & Ranking Framework
Candidates are ranked by **(a) measured/structural hot-path weight in `models/benches/*` and `valuations/*`**, **(b) algorithmic/transcendental/allocation reduction magnitude**, and **(c) invariant & bit-identity safety** (preferring zero-API-break, bit-identical or strictly-bounded-error wins over risky reassociations).

### Tier 1 — Highest Impact (Benchmark-Backed, Largest Speedups, Cleanest Scope)

| Rank | Target & Files | Root Bottleneck | Proposed Minimal Fix | Expected Impact & Benchmarks Hit | Numerical / Determinism Safety |
|---:|---|---|---|---|---|
| **1** | **LMM Drift & Predictor-Corrector** `process/lmm.rs:287-326`, `discretization/lmm_predictor_corrector.rs:61-147` | O(N²·K) pairwise loop with O(N²) binary searches (`vol_period`) & O(N²) divisions; PC recomputes `lam`, `diff_sum`, `lam_sq`, `m_curr` twice + multiplies/divides by `x_disp`. | (1) Hoist `vol_period(t)` once; precompute `weight[j]` in O(N). (2) Use O(N·K) reverse factor-tail sum **guarded by `max_weight <= 1e100 && max_loading <= 1e100`** (exact pairwise fallback for extreme values in `lmm_extreme.rs`). (3) In `LmmPredictorCorrector`: cache `vol_period` + `diff_sum` + `lam_sq` + `m_curr` across predictor/corrector and skip `step_is_aligned` in prepared `step_at`. | **50–90% latency drop** (I5 already proved **82.5% on LMM caplet**, **51% on Bermudan swaption**, **45–91% on 10–80-forward sweep**). Hits `mc_scaling::scaling_lmm_*`, `lmm_caplet_terminal_measure`, `valuations` Bermudan swaption. | Passes `tests/performance/lmm.rs` (15,046-component panel, previously proven by C5) **AND** passes `tests/performance/lmm_extreme.rs` via magnitude guard. Step (1)+(3) alone (without O(N·K)) is 100% bit-identical if zero reassociation is mandated. |
| **2** | **`RoughHestonHybrid` Volterra Kernel** `discretization/rough_heston.rs:115-280` | Separate `kernel_int` and `noise_weight = kernel_int / dt[j]` doubles O(n²) inner-loop FLOPs & memory; 510 KB triangular tables spill L1 on uniform grids; 4 bounds checks/iter + redundant `sqrt`s. | Fold `work[step] = drift_rate + noise / dt` (drop `noise_weight`, keep `work[2*n]` counter); detect uniform grid in `new()` and store 1D reversed lag array (`n` `f64`s = 2 KB); slice-zip inner loop; hoist `sqrt_dt` & `sqrt_one_minus_rho_sq` and deduplicate `v.sqrt()`. | **2×–4× speedup** on `mc_hot_paths::rough_heston_step/{100,252}` and `mc_scaling::scaling_rough_heston_steps/{50,100,200}`, plus `mc_atm_price_matches_fourier_pricer`. | Mathematically identical factorization (`(a + b/dt)*K`), within `1e-15` (all tests use `1e-12`/`1e-10` tolerances and self-determinism `to_bits`). Preserves `work_size = 2*n+1` and `work[2*n]`. |
| **3** | **`solve_least_squares` & `LsmcEngine`** `pricer/lsq.rs:37-117`, `pricer/lsmc/{engine.rs:166,449-616, pricer.rs:15-65}` | Full `n × k` `nalgebra` SVD on tall-skinny matrices; `ExactGbm` never calls `prepare()`; ~65K redundant `exp()` in backward induction; duplicate `basis.evaluate` + `exercise_value` + per-date `design` allocs. | (1) Replace `x_matrix.svd(true, true)` with Chan's thin Householder QR (applying reflectors directly to `y` without forming `Q`) + `k × k` SVD on `R` (same relative `eps`). (2) Call `disc.prepare()` + `step_at()` + batch `fill_std_normals` in `LsmcEngine`. (3) Cache per-step discount factors (`num_steps+1` entries), reuse design/immediate buffers across exercise dates, avoid re-evaluating basis/payoff. | **3×–8× on `lsq_regression` & `scaling_lsq_observations`**; **30–60% on `lsmc_pricer` & `scaling_lsmc_estimators`**; also accelerates `valuations/rates` Bermudan swaption LSMC. | Chan's QR-SVD preserves exact mathematical singular values & `κ(R) = κ(X)` without forming `X^T X`; `ExactGbm::prepare` & cached discount factors are bit-identical. Benchmarks check `1e-9` (`lsq`) / `0.05` (`lsmc`) + self-determinism. |
| **4** | **`QeHeston` & `QeCir` Precomputed Step Constants** `discretization/qe_common.rs:67-306`, `qe_heston.rs:99-361`, `qe_cir.rs:76-119` | 3 calls to `(-kappa*dt).exp_m1()` + `integrated_decay.sqrt()` per step despite `prepare()`; redundant `a.sqrt()`/`mean_square.sqrt()`; `QeCir` has no `prepare()`/`step_at()`. | Precompute `QeStepConstants { exp_kappa_dt, one_minus_exp, immigration, integrated_decay, sqrt_integrated_decay, sigma_sq_integrated_decay }` in `QeHeston::prepare` & `QeCir::prepare`; also hoist `a_times_sigma` and `one_minus_rho_sq` in `QeHestonStepConstants`; avoid re-taking `sqrt(a)` when `sqrt_a = sigma * sqrt_a_per_sigma` is already computed. | **25–45% speedup** on `heston_qe_pricer/paths/5000`, `scaling_heston_paths/{1000,4000,8000}`, and all `QeCir` MC simulations. | **100% bit-identical** for all hoisted step constants (`one_minus_exp`, `immigration`, `integrated_decay`, `sqrt_integrated_decay`). Verify `sqrt_a` vs `a.sqrt()` against unit tests. |
| **5** | **`ExactHullWhite1F::step_at` Full Grid Preparation** `discretization/exact_hw1f.rs:49-274` | `prepare()` skips `theta_contribution`; `step_at` falls back to `step`, running `exp()` + `exp_m1()` + `partition_point()` + 8 validations on all 5.04M steps of `hw1f_pricer`. | Populate per-step `Vec<(f64, f64, HullWhiteStep)>` (already built by `ExactHullWhite1F::prepare_grid`) in `prepare()` and implement `step_at()` (with lightweight process-match guard). | **40–65% speedup** on `mc_hot_paths::hw1f_pricer/paths/20000`. | **100% bit-identical** (`prepared_hw1f_coefficients_and_paths_preserve_direct_bits` already verifies bit-identity!). Keeps `direct_hw1f_cache_checks_process_and_clears_empty_preparation` green. |
| **6** | **COS Fourier Pricer Loop** `fourier/cos.rs:284-322`, `fourier/law.rs:197-236` | 50% dead odd iterations for `Law::Gaussian` (`phase == 0`); loop-invariant `(-ell).exp_m1()` and `gap.exp()` inside `for i in 0..n`; duplicate `log_modulus.exp()`; two `sin` calls instead of one `sin_cos`; redundant `exp`/`exp_m1` in Merton. | Hoist `neg_ell_expm1`, `gap_exp`, `du = PI / width`; compute `exp_lm = log_modulus.exp()` once; replace `z.sin()` + `(0.5*z).sin()` with `(0.5*z).sin_cos()`; skip odd `i` (and `cos(0)`) for `Law::Gaussian`; deduplicate `a.exp_m1()`/`a.exp()` in `Law::Merton`. | **3×–5× speedup** on `fourier_pricing::cos_batch/{16,64,256}` (and Merton/VG COS pricing). | Exact algebraic identities (`phase == 0` -> odd terms strictly `0.0`); passes all `cos.rs` tests (`1e-8` / `1e-12` tolerances) and `fourier_pricing` reference checks (`1e-7`). |
| **7** | **MC Engine `PathState` Reuse + `ExactMultiGbm::prepare` + `Payoff::value_amount`** `engine/simulation.rs:187,211,255,369,385,427`, `traits.rs:344-350,869`, `discretization/exact.rs:186-240` | (a) `PathState::new` allocates `Box<PathStateExtras>` + spills `SmallVec` per path for `MultiGbm`/`Lmm`. (b) `ExactMultiGbm` does 2 divisions + `dt.sqrt()` per asset per step without `prepare()`. (c) `payoff.value(ccy)?.amount()` executes double float↔ASCII round-trip on every ITM path. | (a) Move `path_state` (+ `path_state_anti`) into `PathScratch` with capacity-preserving `reset(step, time)`. (b) Implement `prepare()`/`step_at()` on `ExactMultiGbm` (probing `x = 1.0` per grid interval, `work_size = 0` when prepared). (c) Add provided `Payoff::value_amount(&self, currency)` (or fast-path `f64_to_decimal_model_value` round-trip check) for built-in payoffs so `McEngine` avoids float→ASCII→Decimal→ASCII→float on normal-range payoffs while preserving domain/overflow/tiny-rounding contract! | **40–70% speedup** on `scaling_multi_gbm_assets/{2,5,10}`; **5–35% speedup** on low/medium-step MC (`scaling_european_paths`, `sobol_bridge_price`, 1-step European). | (a) **100% bit-identical**. (b) Probing `x = 1.0` removes `(r-q)*x / x` 1-ULP rounding (all tests check statistical convergence / self-determinism; verify no bit-pin on `ExactMultiGbm`). (c) Exact bit-identity for `x == 0.0` or `1e-12 <= |x| <= 1e28` (fallback to `Money::from_model_value` outside that band to preserve exact sub-`5e-29` zeroing and `> Decimal::MAX` error!). |
| **8** | **`RiemannLiouvilleVolterra::generate`** `rng/volterra.rs:233-270` | 2 per-call heap allocations (`dw`, `near`); `near` is unused buffer; backward-stride bounds-checked `far_weight[k - j]` blocks auto-vectorization. | Drop `near` completely; use stack/SmallVec buffer for `dw` (no heap alloc for `n <= 512`); store `far_weight_rev` and zip forward contiguous slices `&far_weight_rev[n - k..n - 1]` × `&dw[..k - 1]`. | **2×–3× speedup** on `mc_scaling::scaling_volterra_steps/{64,128,256}` and rough Bergomi / rough Cheyette MC. | **100% bit-identical** (identical `j = 0..k-1` summation order). |

### Tier 2 — High Impact (Targeted Model & Engine Hot Paths)

| Rank | Target & Files | Root Bottleneck | Proposed Minimal Fix | Expected Impact & Benchmarks Hit | Numerical / Determinism Safety |
|---:|---|---|---|---|---|
| **9** | **Credit Migration Simulator** `credit/migration/simulation.rs:396-605` | Re-scans column-major `DMatrix` row twice per jump to recompute static `lambda` & jump CDF; scans absorbing rows `n_paths_per_state` times; over-allocates `Vec::with_capacity(8)`. | Precompute `lambda`, `abs_diag`, and compact sparse row CDF `Vec<(f64, usize)>` in `MigrationSimulator::new` (`#[serde(skip)]`); O(1) absorbing-state shortcut in `empirical_matrix`; `Vec::with_capacity(4)` in `simulate_path`. | **2×–4× speedup** on `migration_matrix` (`simulate_1000_physical_paths`, `empirical_matrix`). | **100% bit-identical** (keep `/ lambda[state]` division and exact cumulative sum order skipping only `q <= 0`). |
| **10** | **Liquidity Estimators (`amihud` & `roll`)** `liquidity/estimators.rs:38-138` | `amihud_illiquidity` runs 2 `libm::frexp` + 1–2 `libm::ldexp` per element on normal data; `roll_effective_spread` runs 3 passes with bounds-checked indexing. | Add SIMD-friendly direct `r.abs() / v` fast path when all elements lie in `[1e-100, 1e100]` (with exact `frexp`/`ldexp` fallback on any extreme value); fuse `roll` finiteness + mean into 1 pass and use slice `zip` for covariance. | **5×–10× on `amihud_illiquidity_16384`**; **25–40% on `roll_effective_spread_16384`**. | Direct `r.abs() / v` matches `expected` within `1e-15` (benchmark checks `1e-12`) while preserving 100% extreme-exponent overflow/underflow safety via fallback. |
| **11** | **Heston Fourier CF & Scalar Streaming** `volatility/heston.rs:366-463`, `closed_form/heston/{strip_pricer,fourier_prices}.rs` | 5 `hypot` + 5 `Complex::div` (3 by `g_denom`) per CF × 32K evals/price; `probability()` runs `exp(0)`+`sin_cos` twice and on >60% underflowed zero nodes; scalar path allocates ~600 KB twice. | (1) Replace `norm()` thresholds with `norm_sqr()` / `L∞` fast guards (exact `hypot` fallback); compute `scaled_g = scaled_difference / g_denom` once; divide by `i*phi` without `Complex::div`. (2) Skip `cached == 0` in `probability()`, replace `(-i*phi*k).exp()` with `sin_cos()` shared across P1/P2, reuse `discounted_spot`/`strike`. (3) Stream single-strike panels in `call_strike` without allocating 3 `Vec`s. | **2×–3× speedup** on `fourier_pricing::heston_fourier_scalar_batch/{1,16,64,256}` (directly addresses the CF bottleneck that caused I6 phase-only sharing to stall!). | **Caveat:** `tests/performance/heston_probabilities.rs` (ignored panel) checks `to_bits()` against `original_probability` on `HestonStripPricer`. Skipping zero nodes & reusing `discounted_spot` is bit-identical; changing CF division order or `(-i*phi*k).exp()` -> `sin_cos()` may shift 1 ULP — verify policy before changing CF arithmetic! |
| **12** | **2D ADI & 1D PDE Solvers** `pde/{adi.rs:372-659, operator.rs:357-417, stepper.rs:254-274, solver.rs:249-347, exercise.rs:174-226}` | 2D time-homogeneous ADI re-factors identical tridiagonals ~200×; wastes full x/y operator sweeps on damping halfsteps; copies contiguous y-rows; 1D allocates 3–8 `Vec`s per time step. | Pre-factor tridiagonal LU `(d, w, inv_d)` per `alpha` in `AdiWorkBuffers`; skip `apply_x`/`apply_y` when `damping`; pass contiguous y-slices directly; reuse scratch `Vec`s across steps in `march_theta` and `march_american`/`penalized_solve`. | **40–60% speedup** on 2D Heston PDE (`Solver2D`); **20–40% speedup** on 1D American/European PDE (`Solver1D`). | 1D scratch reuse is **100% bit-identical** (preserves `STEPPER_PIN`/`LINUX_STEPPER_PIN` at `solver.rs:529-598`). 2D has no bit-pin (only `1e-9`–`1e-12` accuracy tests). |
| **13** | **`RatesCreditTree` Two-Factor Lattice** `trees/two_factor_rates_credit/pricing.rs:65-95, 226-285` | `df = (-(r_t + oas)*dt).exp()` and `p_h` inside `for i { for j }` (**O(N³) instead of O(N²)**); `p_surv` `exp()` also O(N³) in `folded_increment_values`; 3 `N²` buffers allocated per coupon. | Hoist `df` out of `for j` (`line 263`); precompute `p_h[j]` (and `p_surv[j]`) once per step `k` in O(k) scratch; hoist `sqrt(p_r*(1-p_r))` and `sqrt(p_h*(1-p_h))` out of `joint_probabilities`; reuse fold buffers across coupons. | **3×–6× speedup** on callable credit-risky bond / term-loan pricing & OAS solving in `valuations`. | Hoisting `df`, `p_h`, `p_surv` is **100% bit-identical**! |
| **14** | **Portfolio Credit-Loss Simulation** `correlation/portfolio_loss.rs:637-715`, `copula/student_t.rs:450-474` | Per-path `Vec` alloc (up to 1M); divides by `sqrt(rho)` then re-multiplies by `sqrt(rho)` + `(1-rho).sqrt()` + `w.sqrt()` + vtable dispatch on every `(path, exposure)` (125M iters). | Move `factors` scratch into Rayon `par_chunks_mut` worker; precompute `sqrt(1 - rho)` per exposure and `inv_sqrt_w = 1/w.sqrt()` once per path; specialize Gaussian/MultiFactor/StudentT statically without dividing/re-multiplying by `sqrt(rho)`; batch normal draws. | **3×–6× speedup** on `simulate_portfolio_loss` (credit portfolio VaR/ES & tranche loss). | Preserves exact path-indexed Philox stream & RNG draw order (serial ≡ parallel). Watch 1-ULP difference between `(dot / sqrt(rho)) * sqrt(rho)` vs `dot` on threshold boundary if any test bit-pins losses. |

### Tier 3 — Medium Impact (Targeted Cleanups & Secondary Engines)

| Rank | Target & Files | Root Bottleneck | Proposed Minimal Fix | Expected Impact |
|---:|---|---|---|---|
| **15** | **Sobol Auxiliary Philox Eager Block** `pricer/path_dependent/pricer.rs:280-286`, `rng/philox.rs:107-118` | `PhiloxRng::with_stream` runs 10-round block eagerly on every Sobol path even when `aux` is never used; duplicate `process.metadata()` calls. | Make `SobolPathStream::aux` lazy (or set `idx = 4` lazily in `PhiloxRng::with_stream`, bit-identical!); skip `process.metadata()` when capture is disabled. | Eliminates ~4K–16K wasted Philox blocks in `sobol_bridge_price/*` (100% bit-identical). |
| **16** | **Binomial & Short-Rate Trees** `trees/binomial_tree.rs:49-50,98,104`, `trees/tree_framework.rs:151-187` | Two `FxHashSet::contains` hash lookups per lattice node (`O(N²)`); `resolve_level` allocates up to 4 `Vec`s per step and does 4 passes on plain trees. | Replace `FxHashSet<usize>` with `Vec<u8>` flags in `OptionValuator`; fast-path `resolve_level` when no floors/caps exist and reuse scratch buffers. | 20–40% speedup on deep binomial/callable trees; **100% bit-identical** (`binomial_tree_prices_are_bit_pinned`). |
| **17** | **HW1F Exotic/LSMC Pricer** `rates/hw1f/mc.rs:160-206`, `rates/hw1f/lsmc.rs:99-118,204-242` | Serial path loop + runs Philox/Box-Muller twice per antithetic pair; full `n × k` SVD + `n_paths * n_ex` tiny `Vec<f64>` allocs in `Snapshot`. | Evolve antithetic pair from single RNG pass (and optionally chunked Rayon matching `McEngine` determinism); flatten `Snapshot::basis` + Chan's QR-SVD in `Policy::fit`. | 2×–8× on HW1F callable rate exotics (`valuations`). |
| **18** | **Rough Heston Fourier, `CholeskyFbm`, `RoughBergomi`/`CheyetteRough`** `volatility/rough_heston.rs:221-298`, `rng/fbm.rs:141-148`, `discretization/{rough_bergomi,cheyette_rough}.rs` | `solve_d` allocs/backward-stride/5 `hypot`s/loop-invariant complex divs; `CholeskyFbm` row-walks column-major `DMatrix`; `RoughBergomi`/`CheyetteRough` lack `prepare()`. | Reuse `d`/`f_vals` + reversed `history_weights` + hoist loop-invariant complex divs in `solve_d`; store row-major lower triangle in `CholeskyFbm`; implement `prepare()`/`step_at()` for `RoughBergomiEuler` & `CheyetteRoughEuler`. | 2×–3× on rough-Heston Fourier pricing, `CholeskyFbm`, and rough Bergomi / Cheyette MC. |

---

## 3. Caveats & Explicitly Rejected / Guarded Directions

1. **Already-closed or rejected directions from prior campaign (`benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md`):**
   - **I5 (unguarded LMM reverse-tail contraction):** Do **NOT** re-introduce an unguarded reverse factor-tail sum — `tests/performance/lmm_extreme.rs` specifically catches finite-to-NaN overflow regressions at loadings `~1e150–1e308`. Any O(N·K) contraction MUST carry an explicit finite-product overflow guard falling back to pairwise.
   - **I4 (Sobol bridge preparation API):** Already profiled and closed — `SobolBridge::new` is already called once outside the path loop (`pricer.rs:254-257`), and `sobol.fill_std_normals` (in `core`) dominates QMC normal generation.
   - **I6 (Heston phase-only sharing):** Already profiled and closed because CF evaluation (`heston_pj_characteristic_function`) dominates `HestonStripPricer::new`; phase sharing alone won't clear a 10% gate without optimizing the CF + streaming scalar path together.
2. **Hard bit-pin tests that MUST NOT be broken silently:**
   - `pde/solver.rs:529-598`: `STEPPER_PIN` / `LINUX_STEPPER_PIN` — forbids changing `f64` rounding order in 1D European theta steps (e.g., do NOT replace `/ d[i]` with `* inv_d[i]` in 1D `solve_thomas_into`).
   - `trees/binomial_tree.rs:502-552`: `binomial_tree_prices_are_bit_pinned` — forbids perturbing `spot * down_factor.powi(step)` or multiplication order in `price_recombining_tree`.
   - `tests/performance/heston_probabilities.rs` (ignored): checks `to_bits()` on `HestonStripPricer::probability` and `heston_call_price_fourier` against frozen `original_probability` / `original_public_call`.
   - `discretization/exact_hw1f.rs:488-673`: checks bit-exactness of prepared vs direct HW1F transitions and checks `disc.step(other_process, ...)` cache invalidation.
   - `INVARIANTS.md` serial ≡ parallel determinism: every MC/portfolio-loss optimization MUST preserve exact per-path Philox substream assignment, draw order, and deterministic chunk reduction order.
   - `roll_effective_spread`: do **NOT** collapse to a one-pass `sum(r_t * r_{t-1}) - n*mean^2` formula (catastrophic cancellation risk when mean is nonzero).
3. **Unexplored areas / assumptions:**
   - No runtime profiling (`perf` / Criterion timing) was executed in this read-only audit; expected speedup ranges are analytical estimates from exact operation/allocation counts and prior campaign numbers (`CORE_CASHFLOW_MODEL_PERFORMANCE.md`).
   - Cross-crate `core` internals (`SobolRng::fill_std_normals`, `box_muller`, `OnlineStats::update`, `empirical_upper_tail_mean`, `gauss_legendre_grid`) were inspected only at boundaries and are out of scope for `models`-only changes unless explicitly coordinated.
   - `volatility/sabr/calibration/calibrator.rs`, `volatility/local_vol_calibration.rs`, `volatility/svi.rs`, and `credit/merton/*` were only skimmed via `rg` (they delegate to `core`'s `LevenbergMarquardtSolver` and already use `PreparedSabrStrike` in `sabr/calibration/fit.rs:124`); they were not audited line-by-line.

---

## 4. Conclusion

`finstack-quant-models` has **substantial, clean, non-speculative optimization headroom** across almost every benchmarked engine, with zero architectural rewrites required:

- **Immediate highest-ROI batch (Monte Carlo & Linear Algebra — all benchmarked in `mc_hot_paths` and `mc_scaling`):**
  1. Overflow-guarded O(N·K) LMM drift + `LmmPredictorCorrector` deduplication (**50–90%** on LMM)
  2. `RoughHestonHybrid` factored kernel + uniform 1D Toeplitz table (**2×–4×**)
  3. Chan's thin-QR + `k × k` SVD in `lsq.rs` + `LsmcEngine` (`ExactGbm::prepare`, cached discount factors, buffer reuse) (**3×–8×** LSQ, **30–60%** LSMC)
  4. `QeHeston` / `QeCir` hoisted `exp_m1` & `sqrt` constants (**25–45%**)
  5. `ExactHullWhite1F::step_at` using `PreparedHullWhiteSteps` (**40–65%**)
  6. `PathScratch`-owned `PathState` + `ExactMultiGbm::prepare` + `Payoff::value_amount` eliminating per-path `Money` float↔ASCII round-trips (**40–70%** MultiGBM, **5–35%** low-step MC)
  7. `RiemannLiouvilleVolterra::generate` zero-alloc + reversed contiguous weights (**2×–3×**)
- **Immediate second batch (Fourier, Credit, Liquidity, PDE, Trees):**
  8. `fourier/cos.rs` Gaussian odd-term skip + hoisted `exp_m1`/`exp` + `sin_cos` (**3×–5×** on `cos_batch`)
  9. `credit/migration/simulation.rs` precomputed sparse jump table (**2×–4×** on `migration_matrix`)
  10. `liquidity/estimators.rs` normal-range SIMD fast path for Amihud + 2-pass Roll (**5×–10×** Amihud, **25–40%** Roll)
  11. `closed_form/heston` + `volatility/heston.rs` CF `hypot`/`div` elimination + zero-node skip + streaming scalar path (**2×–3×** on `heston_fourier_scalar_batch`, subject to `heston_probabilities.rs` bit-pin policy)
  12. `pde/` 2D ADI cached LU + damping skip + 1D scratch reuse (**40–60%** 2D, **20–40%** 1D)
  13. `trees/two_factor_rates_credit` hoist O(N³) `exp()`/`p_h`/`p_surv` to O(N²) + `binomial_tree` `Vec<u8>` rights (**3×–6×** rates-credit, **20–40%** binomial)
  14. `correlation/portfolio_loss.rs` eliminate per-path `Vec` alloc + redundant `sqrt(rho)` divide/multiply + vtable (**3×–6×**)

---

## 5. Verification Method

To independently verify every observation and validate any implemented optimization batch:

1. **Scoped Rust unit & integration tests (models):**
   ```bash
   mise run rust-lint-crate -- finstack-quant-models
   mise run rust-test-crate -- finstack-quant-models
   ```
2. **Frozen numerical / extreme-value regression tests:**
   ```bash
   mise run rust-test-filter -- finstack-quant-models lmm_extreme
   mise run rust-test-filter -- finstack-quant-models stepper_bit_pin
   mise run rust-test-filter -- finstack-quant-models binomial_tree_prices_are_bit_pinned
   mise run rust-test-filter -- finstack-quant-models prepared_hw1f
   ```
   And for ignored numerical gates (`tests/performance/lmm.rs`, `tests/performance/heston_probabilities.rs`), run the targeted test with `-- --ignored` via nextest/mise when touching LMM or Heston Fourier.
3. **Scoped benchmarks (before & after per target):**
   ```bash
   mise run rust-bench-crate -- finstack-quant-models mc_hot_paths
   mise run rust-bench-crate -- finstack-quant-models mc_scaling
   mise run rust-bench-crate -- finstack-quant-models fourier_pricing
   mise run rust-bench-crate -- finstack-quant-models migration_matrix
   mise run rust-bench-crate -- finstack-quant-models liquidity
   ```
4. **Invalidation conditions:**
   - Any candidate that alters serial-vs-parallel bit-identity in MC/portfolio-loss, fails `lmm_extreme.rs`, breaks `stepper_bit_pin` or `binomial_tree_prices_are_bit_pinned`, or regresses any accuracy bound in `benches/common/validity.rs` or `tests/performance/*` must be rejected or guarded.
   - Any candidate claiming material latency reduction should be confirmed via Criterion paired baseline comparison on the matching benchmark target.
