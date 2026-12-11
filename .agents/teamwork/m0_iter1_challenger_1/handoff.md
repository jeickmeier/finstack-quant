# Milestone M0 (Iteration 1) — Challenger 1 Handoff (Empirical Preflight & Workload Rigor)

## Final Verdict: **REQUEST_CHANGES**

The M0 benchmark suite is impressively well-engineered on infrastructure, scaling behavior, filter isolation, and baseline integrity (**172/172** `pre-opt/estimates.json` archived cleanly, **0** NaN/Inf/zero/sub-ns DCE anomalies, **100%** algorithmic scaling laws verified, **9/9** `--test --filter` isolation probes passed in `<0.9 s` each).

However, our adversarial code + empirical audit uncovered **1 critical M1 hot-path coverage blind spot** (where two benchmarks will silently miss M1's `prepare()`/`step_at()` optimization) and **6 concrete vacuous/tautological preflight defects** (including on explicit M2 and M3 optimization targets where a 1-line zero-returning or intrinsic-only broken implementation passes 100% of preflight assertions), plus **1 misleading throughput unit**. All fixes are surgical bench-only changes requiring zero edits to `src/`.

---

## 1. Blocking Findings (Must Fix Before M0 Sign-Off)

### Finding B1 [CRITICAL — M1 Hot-Path Blind Spot + Violated Precondition]: `mc_processes/rough_bergomi` & `mc_processes/cheyette_rough` never call `disc.prepare(&process, &grid)` or `payoff.reset()`
- **Files**:
  - `finstack-quant/models/benches/mc_extended.rs:688-737` (`mc_processes/rough_bergomi`)
  - `finstack-quant/models/benches/mc_extended.rs:766-817` (`mc_processes/cheyette_rough`)
- **Production Evidence**:
  - `PROJECT.md` Feature #10 explicitly targets: `prepare()/step_at() for RoughBergomiEuler/CheyetteRoughEuler`.
  - `finstack-quant/models/src/monte_carlo/engine/fractional.rs:46,86-180` takes `disc: &D` (immutable) and forwards to `run_path_loop` (`engine/simulation.rs:197`), which calls `disc.step_at(...)` — it **never** calls `disc.prepare(...)`.
  - Per `traits.rs:682-683`, an unprepared discretization **must** fall back to `Self::step(...)`.
  - Because `mc_extended.rs:688` and `:766` instantiate `let disc = RoughBergomiEuler::new();` / `CheyetteRoughEuler::new();` without ever calling `disc.prepare(&process, &grid)`, **both benchmarks will completely miss M1's `prepare()`/`step_at()` fast path** and measure only the unprepared fallback!
  - Additionally, neither path loop calls `payoff.reset()` before `simulate_path_fractional(...)`, violating the documented contract in `fractional.rs:75` (`payoff — payoff accumulator (must be pre-reset by caller)`).
  - Also, `mc_processes/cheyette_rough` (`mc_extended.rs:819-823`) only asserts `0.0 < m1 < 0.05 && se1 > 0.0` (no analytical/zero-vol control, unlike `rough_bergomi` which checks the zero-strike forward martingale).
- **Required Fix**:
  1. Inside `run_paths` for both `rough_bergomi` and `cheyette_rough`, create `let mut disc = ...::new(); disc.prepare(&process, &grid);` once per 500-path batch (matching `McEngine::price` preparing once per pricing call; currently a no-op so `pre-opt` behavior is identical, while guaranteeing M1's `prepare()`/`step_at()` executes!).
  2. Call `payoff.reset();` before each `simulate_path_fractional(...)` call.
  3. Add a deterministic/zero-vol or rate-mean control to `cheyette_rough`'s preflight (e.g., `sigma_base = 0` → `r(1.0) == phi(1.0) == 0.03` exactly).

---

### Finding B2 [CRITICAL — Completely Vacuous Preflight on Timed Path]: `credit_toggle_lgd_waterfall/nested_mc_toggle_1000`
- **File**: `finstack-quant/models/benches/correlation_and_credit.rs:638-662`
- **Production Evidence** (`finstack-quant/models/src/credit/toggle_exercise.rs:270-314`):
  - The timed `state` (`v = 140, n = 100, cpn = 8`) enters BOTH `nested_equity_mc` loops (`v_cash_start = 132 > 100`, `v_pik_start = 140 > 108`).
  - However, the preflight's ONLY two economic controls **never execute `nested_equity_mc`**:
    - `distressed` (`v = 105, n = 100, cpn = 8` → `v_cash_start = 97 <= 100`) **short-circuits at line 295** before MC!
    - `zero_cpn` (`cpn = 0`) **short-circuits at line 285** before MC!
  - On `state` (the ONLY input hitting `nested_equity_mc`), the sole assertion is `assert_eq!(d1, d2)`.
  - **Broken-implementation proof**: Replacing `nested_equity_mc`'s entire body with `Ok(0.0)` (or flipping `equity_pik > equity_cash` to `<`) passes 100% of `nested_mc_toggle_1000`'s preflight!
- **Required Fix**: Add two solvent deterministic controls (`v = 140, n = 100, cpn = 8`, `asset_vol = 0.0`) that **cannot short-circuit** and actually run `nested_equity_mc`:
  - `risk_free_rate = +0.05` → `equity_pik (39.178) > equity_cash (38.768)` → `assert!(should_pik == true)`
  - `risk_free_rate = -0.05` → `equity_cash (25.562) > equity_pik (25.172)` → `assert!(should_pik == false)`
  - (Optional) `risk_free_rate = 0.0` → exact tie → `assert!(should_pik == false)`.

---

### Finding B3 [CRITICAL — Vacuous Preflight on M2 Target]: `rates_credit_2f_tree/price_50_node_coupons`
- **File**: `finstack-quant/models/benches/tree_pricing.rs:560-611`
- **Production Evidence** (`finstack-quant/models/src/trees/two_factor_rates_credit/pricing.rs:30-129, 193-205` & `tests.rs:1043-1055`):
  - `PROJECT.md` Feature #15 (M2) explicitly optimizes `folded_increment_values` (hoist O(N³) terms + fold buffer reuse).
  - The benchmark preflight (`tree_pricing.rs:593-603`) ONLY asserts:
    ```rust
    assert!(p1.is_finite() && p1 > 0.5 && p1 < 1.2, "unexpected 2F FRN price: {p1}");
    assert_eq!(p1.to_bits(), p2.to_bits());
    ```
  - **Broken-implementation proof**: The base `SurvivalCashflowValuator` without any `node_coupons` already prices to `~0.85` (well inside `(0.5, 1.2)`). Therefore, a broken `folded_increment_values` returning all zeros, returning the wrong sign, or failing to add `folded[i * max_nodes + j]` to `cont` **passes 100% of the preflight**!
  - By `two_factor_rates_credit/tests.rs:1043-1055`, with positive rate-credit correlation (`correlation: 0.30` in `rates_credit_config(50)`), the folded floating-coupon increment carries strictly negative wrong-way covariance, so `price_with_node_coupons(50.0, &valuator, &coupons)` MUST be strictly less than `price_with_node_coupons(50.0, &valuator, &[])`.
- **Required Fix**: Compute `p_no_coupons = tree.price_with_node_coupons(50.0, &valuator, &[])` in preflight and assert the wrong-way covariance sign & non-triviality (`p1 < p_no_coupons - 1e-6`), and/or verify an exact zero-vol interior-coupon equivalence check (`folded == direct` within `1e-8`, as in `tests.rs:1064-1118`).

---

### Finding B4 [CRITICAL — Tautological Parity-Only Preflights on M3 Targets]: `closed_form_batch/{bs_price_many_256, black76_64, bachelier_64}`, `rates_hull_white_analytic/bond_option_64`, and `closed_form_exotics/barrier_64`
- **File**: `finstack-quant/models/benches/closed_form_and_rates.rs`:
  - `bs_price_many_256` (lines 250-264) — explicit **M3 Feature #19** target (`bs_price_unchecked` put-branch `norm_cdf` optimization)
  - `black76_64` (lines 436-444)
  - `bachelier_64` (lines 471-479)
  - `bond_option_64` (lines 776-784)
  - `barrier_64` (lines 572-597) — explicit **M3 Feature #19** target (`barrier_helper` unused-branch elimination)
- **Broken-implementation proof**:
  1. In `bs_price_many_256`, `black76_64`, `bachelier_64`, and `bond_option_64`, the preflight checks ONLY put-call parity (`c - p == forward_parity`) + finiteness/non-negativity/monotonicity. **A broken pricer returning discounted intrinsic value (`max(F-K, 0)*df` / `max(K-F, 0)*df`, zero time value, broken `norm_cdf`!) satisfies put-call parity identically (`max(x,0) - max(-x,0) == x`), monotonicity, non-negativity, and `to_bits()` determinism — passing all 4 preflights!**
  2. In `barrier_64`, the preflight checks only `pair[0] >= 0.0`, `pair[1] >= 0.0`, and `pair[0] + pair[1] == bs_vanilla`. **A broken `barrier_helper` returning `0.0` (knock-in = 0, knock-out = vanilla) passes 100% of the preflight!**
- **Required Fix**:
  - `bs_price_many_256`, `black76_64`: assert an ATM closed-form reference value (or `c_atm > intrinsic + 5.0` AND exact ATM check via `2 * F * df * (norm_cdf(0.5 * vol * sqrt(t)) - 0.5)` / independent known constant to `< 1e-10`).
  - `bachelier_64`: assert exact ATM closed-form `vol_n * (t / (2.0 * PI)).sqrt()` to `< 1e-12` (1 line!).
  - `bond_option_64`: assert strictly positive time value at ATM (or exact Black-76 formula `hw1f_zcb_option_price == p0_exp * black_call(p0_mat/p0_exp, strike, vol, 1.0)` to `< 1e-12`).
  - `barrier_64`: assert `pair[0] > 0.0 && pair[1] > 0.0` for all non-degenerate `(S=100, K∈[85,115], H∈{80,125})` pairs (every down-and-out/in and up-and-out/in pair has strictly positive knock-in and knock-out values) plus at least one known Reiner-Rubinstein reference value.

---

### Finding B5 [HIGH — Bounds-Only Preflights Missing Contractual/Analytical Checks]: `mc_payoffs/{autocallable_12q, cliquet_12m, range_accrual_252}` and `fx_delta_surface/eval_batch_64`
- **Files**:
  - `finstack-quant/models/benches/mc_extended.rs:522-649` (`autocallable_12q`, `cliquet_12m`, `range_accrual_252`)
  - `finstack-quant/models/benches/volatility_models.rs:711-719` (`fx_delta_surface/eval_batch_64`)
- **Weaknesses**:
  1. `range_accrual_252` (`mc_extended.rs:644-649`) only checks `0 < mean < 100 * 0.08 * df` — yet under GBM, a discrete range accrual has an **exact 6-line closed-form expectation** (`df * 0.08 * 100 / 252 * sum_{t_i} [Phi(d_hi(t_i)) - Phi(d_lo(t_i))]`)! Not checking it lets a broken payoff skipping half the fixings pass.
  2. `autocallable_12q` (`mc_extended.rs:522-527`) only checks `0 < mean < 124` and `stderr > 0`. If barriers were mis-scaled (e.g. `105` instead of `1.05` so barriers never trigger) or observation dates missed, it still passes! A 5-line deterministic (`vol = 0`) control (where `S_t = 100 * exp(0.03 * t)` crosses `1.05 * 100 = 105` at quarter 7, `t = 1.75`, giving exact `(100 + 7*2) * exp(-0.05 * 1.75)` to `1e-10`) verifies barrier ratio scaling, observation alignment, coupon accrual, early autocall redemption, AND `payment_df_ratios` simultaneously.
  3. `cliquet_12m` (`mc_extended.rs:588-592`) only checks `0 < mean < 23.78` (doesn't even assert `stderr > 0`). A 4-line zero-vol deterministic control gives exact `12 * (exp(0.03 / 12) - 1) * 100 * df` to `1e-10`, proving all 12 reset dates fire.
  4. `fx_delta_surface/eval_batch_64` (`volatility_models.rs:711-719`) only checks `0.05 < v < 0.30` and repeat — a constant `0.10` stub passes! Comparing `get_fx_delta_vol` at the 1Y pillar strikes against `get_fx_delta_pillar_vols` to `< 1e-12` (identical to `materialize_8x5` right above it) makes it non-vacuous.

---

### Finding B6 [MEDIUM — Misleading Throughput Metric]: `closed_form_exotics/asian_geom_252`
- **File**: `finstack-quant/models/benches/closed_form_and_rates.rs:491`
- **Evidence**: `geometric_asian_price` (`closed_form/asian.rs:207-272`) uses an **O(1)** closed-form Kemna-Vorst formula independent of `num_fixings` (empirically `95.90 ns/iter`). Declaring `Throughput::Elements(252)` produces a bogus `2.63 Gelem/s` throughput figure.
- **Required Fix**: Change `asian_geom_252` to `Throughput::Elements(1)` (and strengthen preflight from `0 < geom <= tw < bs_call` to verify `geometric_asian_price(&market, 1) == bs_price(&market)` within `1e-12` or exact Kemna-Vorst closed-form check).

---

## 2. Non-Blocking Polish Recommendations (Nice to Fix in Same Pass)

1. **`local_vol_calibration/2x5`** (`volatility_models.rs:511-524`): Compare calibrated local vols against the analytical `SKEWED_SSVI.local_vol` already defined in lines 80-86 of the same file (don't rely solely on `calibrate()`'s internal `premium_tol` error path + monotonicity).
2. **`vol_surface_arbitrage/10x25`** (`volatility_models.rs:605-611`): Add `cov.evaluated > 0` inside the `.all(...)` check so a no-op checker returning `Passed` with 0 evaluations cannot slip past.
3. **`copula_conditional_pd/*`** (`correlation_and_credit.rs:88-195`): Add a 1-line factor-monotonicity check (`cond_pd(th, low_z) > cond_pd(th, high_z)`) so a constant-PD stub ignoring `factors`/`rho` cannot pass the unconditional expectation check.
4. **`closed_form_batch/bs_greeks_many_256`** (`closed_form_and_rates.rs:302-315`): Extend `to_bits()` repeat checks to `pg` and all 6 fields (`delta, gamma, vega, theta, rho_r, rho_q`).
5. **`closed_form_exotics/lookback_64`** (`closed_form_and_rates.rs:636-671`): Also check `chunk[3] > bs_p_max` (floating-strike lookback put) and strict `>` over vanilla for positive vol.
6. **`mc_cholesky_fbm/{64,128}`** (`mc_extended.rs:1387`): Remove `assert!(out[n - 1].is_finite());` from inside `b.iter` (`black_box(out.as_slice())` suffices without a branch inside the timed loop).
7. **`almgren_chriss_trajectory/{20_steps,252_steps}`** (`liquidity.rs:111-136`): Add a 2-line zero-risk-aversion (`risk_aversion = 0.0`) TWAP analytical check (`quantities[i] == 250_000 / n` to `1e-9`).
8. **`rates_credit_2f_tree/calibrate_50`** (`tree_pricing.rs:477-495`): Also verify calibrated survival probability reproduction (not only risk-free ZCB).

---

## 3. Complete Hot-Path Coverage Audit Results (7 Prompted Targets + Bonus)

| # | Benchmark ID | Hot-Path Target (M1–M4) | Hot Path Actually Exercised? | Preflight Rigor |
|---|---|---|---|---|
| 1 | `local_vol_calibration/2x5` | M3 non-time-homogeneous `Bucket::convection` | **YES** (`local_vol_calibration.rs:30-32,50-52`; skewed SSVI + `carry=0.03` ⇒ `is_time_homogeneous()==false`; `119.69 ms`) | Moderate (relies on internal `premium_tol`, lacks analytic `SKEWED_SSVI.local_vol` assertion) |
| 2 | `rates_credit_2f_tree/price_50_node_coupons` | M2 `folded_increment_values` | **YES** (`pricing.rs:193-205`; 4 coupons; `2.534 ms` vs `1.852 ms` = `1.368×`) | **FAIL (B3)** — `0.5 < p1 < 1.2` passes even if `folded_increment_values` returns all zeros! |
| 3 | `credit_toggle_lgd_waterfall/nested_mc_toggle_1000` | M4 both nested MC loops | **YES** (`toggle_exercise.rs:289-313`; `v_cash_start=132>100`, `v_pik_start=140>108`; `1.01 ms`) | **FAIL (B2)** — `distressed` & `zero_cpn` short-circuit before MC; `nested_equity_mc -> Ok(0.0)` passes! |
| 4 | `copula_conditional_pd/rfl_125` | M4 avoid 50k Brent cache thrashing | **YES** (`random_factor_loading.rs:252-275`; constant `rho=0.30` hits `location_cache` on all 50k calls; `2.54 ms` = `50.8 ns/call`) | Good (minor: add factor-monotonicity check) |
| 5 | `closed_form_batch/bs_price_many_256` | M3 put-branch `norm_cdf` + dup `exp` | **YES** (`vanilla.rs:296-309,350-355`; 128 calls + 128 puts) | **FAIL (B4)** — parity+monotonicity passes zero-time-value intrinsic stub! |
| 6 | `mc_payoffs/autocallable_12q` | M1 payoff path-state & ratio barriers | **YES** (`autocallable.rs:268,327,340`; ratios `1.05/0.80/0.70` multiplied by `initial_spot=100`, grid-aligned `obs_dates`, correct `DF(t)/DF(T)`) | **FAIL (B5)** — bounds-only `0 < mean < 124` does not verify barriers/coupons actually triggered |
| 7 | `portfolio_loss_mc/125x5000_gaussian_{serial,parallel}` | M4 serial ≡ parallel `to_bits()` | **YES** (`correlation_and_credit.rs:217-279`; 1-thread Rayon pool vs default pool; `to_bits()` on `EL`, `VaR`, `ES`, and all 5,000 `losses`; `1.871×` speedup) | **PASS (Strong)** |
| 8 | *(Bonus)* `mc_processes/{rough_bergomi,cheyette_rough}` | M1 `prepare()`/`step_at()` | **NO (B1!)** — `disc.prepare(&process, &grid)` is NEVER called; `simulate_path_fractional` takes `&D` and falls back to unprepared `Self::step` | `rough_bergomi` strong; `cheyette_rough` bounds-only (`0 < m1 < 0.05`) |

---

## 4. Empirical Verification of `target/criterion/**/pre-opt/estimates.json` & `--test --filter` Isolation

### 4.1 Baseline Integrity & Anomaly Scan (All 172 Files)
Parsed all `target/criterion/**/pre-opt/estimates.json` and `benchmark.json` via an isolated script in `mktemp -d` (removed after run):
- **Total `pre-opt` baselines on disk**: **172 / 172** (exact 1:1 set match with `handoff.md`: 64 Preserved + 108 New; 0 missing, 0 extra).
- **Capture mtime window**: `2026-12-07T01:47:33Z` (`cos_batch/16`) → `2026-12-07T01:58:26Z` (`scaling_exact_gbm_steps/504`) — single clean serial run.
- **NaN / Inf / `<= 0` / `< 1 ns` DCE / `> 15%` CI anomalies**: **0 / 172**.
- **Fastest case**: `closed_form_exotics/asian_geom_252` = `95.90 ns` (`[95.39, 96.62] ns`) — valid O(1) formula (see Finding B6 for throughput label).
- **Slowest case**: `heston_fourier_scalar_batch/256` = `1475.93 ms` (preserved); slowest new case: `rough_heston_fourier/atm_1y` = `412.95 ms`.

### 4.2 Empirical Algorithmic Scaling & Parallelism Ratios

| Ratio | Measured | Expected | Status |
|---|---:|---|---|
| `rates_credit_2f_tree/price_100 / price_50` | **7.742×** (`14.34 ms / 1.85 ms`) | ~8× (`O(N³)`) | PASS |
| `rates_credit_2f_tree/price_50_node_coupons / price_50` | **1.368×** (`2.53 ms / 1.85 ms`) | >1× (4 folds) | PASS |
| `binomial_american_put/1000 / 500` | **4.162×** (`8.21 ms / 1.97 ms`) | ~4× (`O(N²)`) | PASS |
| `binomial_american_put/500 / 200` | **5.919×** (`1.97 ms / 333 µs`) | ~6.25× (`O(N²)`) | PASS |
| `hw1f_trinomial_calibrate_and_price/100 / 50` | **3.697×** (`1.10 ms / 298 µs`) | ~4× (`O(N²)`) | PASS |
| `pde_1d_bs_european/200x200 / 100x100` | **3.466×** (`910 µs / 262 µs`) | ~4× (`O(Nx·Nt)`) | PASS |
| `pde_1d_bs_american/200x200 / 100x100` | **3.634×** (`1.70 ms / 468 µs`) | ~4× (`O(Nx·Nt)`) | PASS |
| `pde_2d_heston_adi/101x41x100 / 51x25x50` | **6.574×** (`46.46 ms / 7.07 ms`) | ~6.5× (`O(Nx·Ny·Nt)`) | PASS |
| `pde_1d_thomas_kernel/1000 / 200` | **4.979×** (`36.75 µs / 7.38 µs`) | ~5× (`O(N)`) | PASS |
| `sabr_smile_eval/256 / 64` | **4.093×** (`43.36 µs / 10.59 µs`) | ~4× (`O(N)`) | PASS |
| `cos_batch/256 / 64` | **4.086×** (`7.20 ms / 1.76 ms`) | ~4× (`O(N)`) | PASS |
| `cos_merton_jump/256 / 64` | **3.956×** (`11.26 ms / 2.85 ms`) | ~4× (`O(N)`) | PASS |
| `cos_vg/256 / 64` | **3.963×** (`23.21 ms / 5.86 ms`) | ~4× (`O(N)`) | PASS |
| `heston_fourier_scalar_batch/256 / 64` | **4.001×** (`1.476 s / 368.9 ms`) | ~4× (`O(N)`) | PASS |
| `almgren_chriss_trajectory/252_steps / 20_steps` | **12.503×** (`26.10 µs / 2.09 µs`) | ~12.6× (`O(N)`) | PASS |
| `mc_cholesky_fbm/128 / 64` | **4.326×** (`12.47 µs / 2.88 µs`) | ~4× (`O(N²)`) | PASS |
| `variance_replication/256_strikes / 64_strikes` | **2.092×** (`58.50 µs / 27.97 µs`) | ~2.0× (`(256+128)/(64+128)` w/ 2×64 wing pts) | PASS |
| `portfolio_loss_mc/125x5000_gaussian_serial / parallel` | **1.871×** (`43.72 ms / 23.37 ms`) | >1.5× (2 vCPUs) | PASS |
| `mc_parallel_scaling/gbm_40000_serial / parallel` | **1.897×** (`147.97 ms / 77.99 ms`) | >1.5× (2 vCPUs) | PASS |
| `mc_parallel_scaling/heston_20000_serial / parallel` | **1.953×** (`268.68 ms / 137.58 ms`) | >1.5× (2 vCPUs) | PASS |

### 4.3 Empirical `--test --filter` Isolation Probes (9/9 Targets)
Ran `mise run rust-bench-crate -- finstack-quant-models <target> --test --filter "^<id>$"` across all 6 new + 3 expanded targets (never overwriting `pre-opt`):

| Target | Filter | Result | Wall Time | Proof of Isolation |
|---|---|---|---:|---|
| `pde_solvers` | `^pde_1d_thomas_kernel/200$` | 1/1 `Success` | `899 ms` | Skipped `pde_2d_heston_adi/101x41x100` |
| `tree_pricing` | `^binomial_american_put/200$` | 1/1 `Success` | `865 ms` | Skipped `rates_credit_2f_tree/price_100` |
| `volatility_models` | `^sabr_smile_eval/16$` | 1/1 `Success` | `869 ms` | Skipped `rough_heston_fourier/atm_1y` (~1 s) & `local_vol_calibration/2x5` |
| `closed_form_and_rates` | `^closed_form_exotics/asian_geom_252$` | 1/1 `Success` | `794 ms` | Skipped `rates_hw1f_engines/lsmc_callable_2048_12q` |
| `correlation_and_credit` | `^credit_toggle_lgd_waterfall/workout_lgd_100$` | 1/1 `Success` | `833 ms` | Skipped `portfolio_loss_mc/*` |
| `mc_extended` | `^mc_cholesky_fbm/64$` | 1/1 `Success` | `819 ms` | Skipped `mc_parallel_scaling/*` |
| `fourier_pricing` | `^cos_merton_jump/16$` | 1/1 `Success` | `792 ms` | Skipped `heston_fourier_scalar_batch/256` (~3 s) |
| `migration_matrix` | `^projection_exp_qt/5$` | 1/1 `Success` | `819 ms` | Skipped `migration/*` |
| `liquidity` | `^almgren_chriss_trajectory/20_steps$` | 1/1 `Success` | `855 ms` | Skipped `models_liquidity_estimators/*` |

---

## 5. Summary of Actionable Remediations for Iteration 2

1. **`mc_extended.rs`**:
   - Add `let mut disc = RoughBergomiEuler::new(); disc.prepare(&process, &grid);` and `payoff.reset();` in `mc_processes/rough_bergomi` and `CheyetteRoughEuler` + `payoff.reset();` + deterministic/zero-vol control in `mc_processes/cheyette_rough` (B1).
   - Add deterministic zero-vol controls to `mc_payoffs/autocallable_12q` and `cliquet_12m`, and exact closed-form `norm_cdf` expectation to `range_accrual_252` (B5).
   - *(Optional polish)* Remove `assert!` inside `b.iter` of `mc_cholesky_fbm`.
2. **`correlation_and_credit.rs`**:
   - Add two non-short-circuiting solvent deterministic controls (`r = +0.05 -> true`, `r = -0.05 -> false`, `sigma = 0`) to `credit_toggle_lgd_waterfall/nested_mc_toggle_1000` (B2).
   - *(Optional polish)* Add factor-monotonicity check to `copula_conditional_pd/*`.
3. **`tree_pricing.rs`**:
   - Strengthen `rates_credit_2f_tree/price_50_node_coupons` preflight to assert `p1 < p_no_coupons - 1e-6` (and/or zero-vol interior-coupon equivalence) so zeroed/wrong-sign `folded_increment_values` fails immediately (B3).
4. **`closed_form_and_rates.rs`**:
   - Add non-tautological ATM closed-form / strictly-positive time-value assertions to `bs_price_many_256`, `black76_64`, `bachelier_64`, `bond_option_64`, and strict `pair[0] > 0.0 && pair[1] > 0.0` (+ known RR reference) to `barrier_64` (B4).
   - Fix `asian_geom_252` to `Throughput::Elements(1)` + exact Kemna-Vorst / `n=1 == bs_price` preflight (B6).
5. **`volatility_models.rs`**:
   - Strengthen `fx_delta_surface/eval_batch_64` to assert 1Y pillar vol recovery `< 1e-12` against `get_fx_delta_pillar_vols` (B5).
   - *(Optional polish)* Add `SKEWED_SSVI.local_vol` check to `local_vol_calibration/2x5` and `cov.evaluated > 0` to `vol_surface_arbitrage/10x25`.
6. Re-run `--test` on all modified targets, and re-capture `--save-baseline pre-opt` serially on the targets whose timed body / throughput changed (`mc_extended`, `closed_form_and_rates`) so `pre-opt` remains 100% consistent.
