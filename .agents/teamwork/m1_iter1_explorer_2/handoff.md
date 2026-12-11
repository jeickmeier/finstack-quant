# M1 Iteration 1 — Explorer 2 Implementation Blueprint (Features #11 & #12)

**Scope**: Exclusive write boundary `finstack-quant/models/src/monte_carlo/**`
- **Feature #11**: Shared SVD LSQ (`pricer/lsq.rs`) & LSMC Engine (`pricer/lsmc/{engine,pricer,types}.rs`)
- **Feature #12**: `QeHeston`, `QeCir`, `ExactHullWhite1F` (`discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`, `process/{ou,heston}.rs`) + 2-line `step_at` wiring note in `simulate/runner.rs`

All file paths, line numbers, invariants, tests, lints, and pre-opt baselines below were verified verbatim against the repository and `.agents/teamwork/{ORIGINAL_REQUEST,PROJECT,TEST_READY}.md`.

---

## 1. Frozen `pre-opt` Benchmark Targets Affected

| Benchmark Target & ID | `pre-opt` Median | 95% CI | Feature | Primary Bottleneck |
|---|---:|---|---|---|
| `mc_hot_paths` / `hw1f_pricer/paths/20000` | **587.74 ms** | [581.39, 590.66] ms | #12 | `ExactHullWhite1F` lacks `step_at` → 5.04M calls to `theta_mean_contribution` (`exp` + `exp_m1` + `partition_point`) |
| `mc_hot_paths` / `heston_qe_pricer/paths/5000` | **327.99 ms** | [325.20, 330.76] ms | #12 | 1.26M steps × (3× `exp_m1`, 4 redundant `sqrt`, 2× `/kappa`, `a_times_sigma`, `1 - rho^2`) |
| `mc_extended` / `mc_parallel_scaling/heston_20000_serial` | **264.05 ms** | [263.60, 266.36] ms | #12 | 1.04M Heston QE steps (same per-step redundancy) |
| `mc_extended` / `mc_parallel_scaling/heston_20000_parallel` | **135.72 ms** | [135.02, 137.11] ms | #12 | 1.04M Heston QE steps (Rayon parallel) |
| `mc_scaling` / `scaling_heston_paths/{1000,4000,8000}` | **13.61 / 54.38 / 108.89 ms** | — | #12 | 52K / 208K / 416K Heston QE steps |
| `mc_extended` / `mc_processes/cir_qe` | **38.12 ms** | [37.95, 38.27] ms | #12 | `QeCir` lacks `prepare`/`step_at` → 260K × (`exp` + 3× `exp_m1` + 2× `sqrt` + 2× `/kappa`) |
| `mc_hot_paths` / `lsmc_pricer/estimators/5000_physical_paths_10000` | **10.52 ms** | [10.48, 10.58] ms | #11 | Full `n×k` SVD (~2.15 ms) + 65K `exp()` discounts (~1.2 ms) + unprepared `ExactGbm` + 2× `basis.evaluate` + unused `OnlineStats` |
| `mc_scaling` / `scaling_lsmc_estimators/{1000,2500,5000}_*` | **2.07 / 5.25 / 10.91 ms** | — | #11 | Same LSMC pipeline scaling across 2K / 5K / 10K physical paths |
| `mc_hot_paths` / `lsq_regression/observations/500` | **23.84 µs** | [23.76, 24.84] µs | #11 | Full `500×3` `nalgebra::DMatrix::svd(true, true)` allocating & accumulating `500×3` `U` |
| `mc_scaling` / `scaling_lsq_observations/{100,500,2000}` | **6.73 / 23.41 / 78.09 µs** | — | #11 | Full `n×3` `nalgebra` SVD scaling linearly with `n` |
| `mc_extended` / `mc_simulate_paths/{gbm_5000x100,heston_2000x52}` | **21.04 / 14.66 ms** | — | #12 (bonus) | `simulate/runner.rs:710,719` calls `scheme.prepare` then `scheme.step` instead of `step_at` |

---

## 2. Feature #11 — Shared SVD LSQ & LSMC Engine

### 2.1 `finstack-quant/models/src/monte_carlo/pricer/lsq.rs`

#### Verified Current State & Callers
- **Public signature** (`lsq.rs:37`): `pub fn solve_least_squares(design: &[f64], y: &[f64], n: usize, k: usize) -> Result<Vec<f64>>` (signature immutable).
- **Crate-internal helper** (`lsq.rs:96`): `pub(crate) fn regression_coefficients_with_basis<B>(x: &[f64], y: &[f64], basis: &B) -> Result<Vec<f64>>`.
- **Every caller across the entire workspace (verified via `rg`)**:
  1. `models/src/monte_carlo/pricer/lsmc/engine.rs:544` (via `regression_coefficients_with_basis`)
  2. `models/src/monte_carlo/pricer/polynomial.rs:96` (`StandardizedPolynomialPolicy::fit`, `k = 1..20`, guarantees `n >= k` and finite inputs before calling)
  3. `valuations/rates/src/swaption/pricing/lmm_bermudan.rs:298` (`n > k + 10`, `k = 5`)
  4. `valuations/rates/src/swaption/pricing/monte_carlo_lsmc.rs:100`
  5. `valuations/rates/src/swaption/pricing/tests/numeraire.rs:541`
  6. `valuations/rates/tests/performance/lmm_consumer.rs:299` (`k = 5`)
  7. `models/benches/{mc_hot_paths.rs:170, mc_scaling.rs:235,238}` (`k = 3, n = 100/500/2000`)
  8. Not exposed directly in `finstack-quant-py` or `finstack-quant-wasm` (verified via `rg`).

#### Edge-Case Contract (Verified Against `lsq.rs:40-68`)
1. **`n < k`** (`lsq.rs:40-44`): Current implementation explicitly **rejects** `n < k` with:
   ```rust
   Err(finstack_quant_core::Error::Internal(
       "LSMC regression requires at least as many observations as basis functions".into(),
   ))
   ```
   (Underdetermined minimum-norm is NOT used; keep this exact error.)
2. **`n == 0` with `k > 0`**: Caught by `n < k` → `Err(Error::Internal(...))`.
3. **`k == 0` (with `n >= 0`)**: After validating `design.len() == 0` and `y.len() == n`, return `Ok(Vec::new())` (matches `DMatrix::from_row_slice(n, 0, &[])` SVD solve).
4. **Dimension mismatch (`design.len() != n.checked_mul(k)` or `y.len() != n`)**: Return `Err(Error::Validation(...))` (never panic; no test expects panic; update `# Errors` / remove `# Panics` in rustdoc).
5. **Relative singular-value cutoff (`lsq.rs:56-57`)**: MUST remain:
   ```rust
   let sigma_max = svd.singular_values.iter().copied().fold(0.0_f64, f64::max);
   let eps = sigma_max * f64::EPSILON * n.max(k) as f64;
   ```
   **CRITICAL**: Use the original observation count `n.max(k)` (NOT `k.max(k)`!), preserving the exact singular-value truncation criterion of the full `n × k` SVD.
6. **Rank-deficient / collinear / zero columns / all-zero matrix**:
   - Orthogonal Householder reduction $Q^T X = \begin{bmatrix} R \\ 0 \end{bmatrix}$ preserves exact singular values $\Sigma(R) = \Sigma(X)$, right singular vectors $V(R) = V(X)$, and projected RHS $\tilde{U}^T c_1 = (Q_1 \tilde{U})^T y = U^T y$.
   - When column $j$ has zero tail below diagonal (`tail_sq == 0.0` / `tail_max == 0.0`), skip the reflection (`R[j, j]` stays untouched).
   - The `k × k` SVD on `R` produces the exact same truncated minimum-norm solution as `n × k` SVD (tested by `test_solve_least_squares_singular` at `lsq.rs:136-144` with `n = 3, k = 3`, rank 2).
   - If `R = 0`, `sigma_max = 0.0`, `eps = 0.0`, `svd.solve(&c1, 0.0)` zeroes all singular values and returns `Ok(vec![0.0; k])`.
7. **Huge (`1e200`), tiny (`1e-200`), subnormal (`1e-315`), and non-finite (`NaN`/`Inf`) inputs**:
   - Fast path (`norm_sq.is_finite() && norm_sq > 1.0e-200`) computes `norm = norm_sq.sqrt()` in one SIMD pass with zero scaling divisions.
   - Cold fallback (`!norm_sq.is_finite() || norm_sq <= 1.0e-200`):
     - Rejects non-finite `alpha` or any non-finite entry in `tail` with `Err(Error::Internal("LSMC regression SVD solve failed for the design matrix".into()))`.
     - If `tail_max == 0.0`, skips reflector.
     - Otherwise scales by dividing by `max_abs` (`v / max_abs`, NOT `v * (1.0 / max_abs)` — avoiding `1.0 / subnormal = inf`!). Computes `s_norm`, `beta = s_beta * max_abs` (checking `beta.is_finite()`), `s_v0 = s_alpha - s_beta`, `u_i = (v / max_abs) / s_v0`, `tau = -s_v0 / s_beta ∈ [1, 2]`.
   - Before calling SVD, verify every upper-triangular entry of `R` and every entry of `c1` is finite; after `svd.solve`, verify `beta.iter().all(|v| v.is_finite())`.

#### Concrete Implementation Blueprint (`pricer/lsq.rs`)
1. Add `pub(crate) fn solve_least_squares_with_scratch(design: &[f64], y: &[f64], n: usize, k: usize, scratch: &mut Vec<f64>) -> Result<Vec<f64>>`:
   - `solve_least_squares` delegates to `solve_least_squares_with_scratch` with a local `let mut scratch = Vec::new();`.
   - Single contiguous workspace allocation `scratch.resize(n * (k + 1), 0.0)`: columns `0..k` hold column-major `X`, column `k` holds `y` (`scratch[k * n .. (k + 1) * n].copy_from_slice(y)`).
   - Bounds-check-hoisted row-major → column-major transpose:
     ```rust
     let (cols_buf, rhs_buf) = scratch.split_at_mut(expected_len);
     rhs_buf.copy_from_slice(y);
     for (col_idx, col) in cols_buf.chunks_exact_mut(n).enumerate() {
         for (dst, row) in col.iter_mut().zip(design.chunks_exact(k)) {
             *dst = row[col_idx];
         }
     }
     ```
   - In-place thin Householder QR (`j = 0..k`) using `remaining.split_at_mut(n)`:
     - Reflector $H_j = I - \tau u u^T$ with $u_0 = 1$, $u_i = x_i / v_0$ ($|u_i| \le 1$), $v_0 = \alpha - \beta$, $\beta = -\operatorname{sign}(\alpha)\|x\|_2$, $\tau = -v_0 / \beta \in [1, 2]$.
     - Applies $H_j$ to ALL remaining columns `remaining.chunks_exact_mut(n)` (columns `j+1..k` AND column `k` = `y`) via contiguous 1-stride slice zips (`tail.iter().zip(&c_sub[1..])` for dot product and `tail.iter().zip(&mut c_sub[1..])` for AXPY) — 100% SIMD auto-vectorizable, zero `Q` materialization, zero `unsafe`.
   - `k × k` SVD solve on upper-triangular `R` (`scratch[c * n + r]` for `0 <= r <= c < k`) and `c1` (`scratch[k * n .. k * n + k]`):
     - Stack-allocated `nalgebra::SMatrix<f64, K, K>` + `SVector<f64, K>` helper `solve_small_r_svd<const K: usize>` dispatched for `k ∈ 1..=6` (covers 100% of `lsq` benchmarks, `LsmcEngine`, `LsmcPricer`, and Bermudan swaption `k = 5` with **zero heap allocations** in the SVD!), and `nalgebra::DMatrix` / `DVector` fallback for `k > 6`.
     - Run Chan's QR-SVD for ALL `n >= k` (single code path so every unit test exercises it; `j == n - 1` naturally has empty `tail` and skips reflection).
2. **Dead-code lint guardrail**: Once `lsmc/engine.rs` calls `solve_least_squares_with_scratch` directly, `regression_coefficients_with_basis` (`lsq.rs:96`) has only test callers (`lsq.rs:169, 212`). Gate it with `#[cfg(test)]` (forbidden to use `#[allow(dead_code)]` outside tests!).
3. **New unit tests to add in `lsq.rs`**:
   - Match Chan's QR-SVD against a test-only reference `DMatrix::from_row_slice(n, k, design).svd(true, true)` across: tall well-conditioned (`n = 500, k = 3` and `n = 2000, k = 5`), rank-deficient tall (`n = 200, k = 4`, rank 2), zero column (`col 1 == 0`), all-zero matrix (`X = 0` → `beta = vec![0.0; k]`), `k = 0` (`n = 0` and `n = 5`), `k = 1`, `k = 8` (exercises dynamic `k > 6` path), `n < k` error, dimension-mismatch error, extreme scales (`1e160` and `1e-160` and `1e-315` subnormal), and non-finite `NaN`/`Inf` rejection in both `design` and `y`.

---

### 2.2 `LsmcEngine` & `LsmcPricer` (`pricer/lsmc/{engine.rs, pricer.rs, types.rs}`)

#### Full Execution Trace of `lsmc_pricer` (10.52 ms) & `scaling_lsmc_estimators` (2.07 / 5.25 / 10.91 ms)
Benchmark (`mc_hot_paths.rs:108-152`, `mc_scaling.rs:179-220`):
- `5,000` estimators × antithetic = `10,000` physical paths, `num_steps = 12`, `exercise_dates = 1..=12`, `PolynomialBasis(2)` (`k = 3`), `use_parallel = false`, `GbmProcess(r=0.05, q=0.02, sigma=0.20)`.
- Validity checks: `check_estimate`, `check_repeat` (bit-exact repeatability), `check_against_reference(..., monthly_bermudan_put_reference(), 0.05)`.
- Unit test bit/tight-tolerance guardrails:
  - `gbm_american_prices_match_independent_lsmc` (`lsmc/tests.rs:781-877`): checks 4 seeded `LsmcPricer` cases (`price_american` & `price_american_unbiased`, `laguerre(3)` & `polynomial(2)`) to **`1e-12` on mean** and **`1e-13` on stderr**!
  - `test_lsmc_insufficient_itm_paths_preserves_continuation` (`lsmc/tests.rs:289-325`): checks diagnostics & exact `30.0 * (-0.05).exp()` within `1e-12`.
  - `test_lsmc_tiny_positive_intrinsic_values_are_treated_as_itm` (`lsmc/tests.rs:498-532`): checks `immediate > 0.0` threshold.
  - `frozen_policy_replays_time_zero_decision_on_independent_paths` (`lsmc/tests.rs:409-455`): checks exact `exercise_at_start`.
  - `lsmc_only_applies_immediate_exercise_when_scheduled_in_both_pricing_modes` (`tests/model_audit_regressions.rs:122-174`).

#### Concrete Optimizations

1. **Prepared GBM step table + batched `fill_std_normals` + shared antithetic `exp` (`engine.rs:165-194`, `pricer.rs:15-65`)**:
   - Currently `engine.rs:166` constructs `let disc = ExactGbm::new();` and NEVER calls `disc.prepare(...)`; `fill_gbm_row` / `fill_gbm_antithetic_pair` (`pricer.rs:15-65`) call 1-element `path_rng.fill_std_normals(&mut z)` and unprepared `disc.step(...)` (`dt.sqrt()`, `(r-q)*dt`, `0.5*sigma^2*dt`) 120,000 times!
   - Precompute once per `generate_paths_with_seed` call a small `Vec<LsmcGbmStep>` (length `num_steps`, e.g., 12 elements):
     ```rust
     #[derive(Debug, Clone, Copy)]
     pub(super) struct LsmcGbmStep {
         pub(super) drift: f64,
         pub(super) vol_sqrt_dt: f64,
         pub(super) exp_drift: f64,
     }
     ```
     using the exact same logic as `ExactGbm::prepare` (`exact.rs:52-71`), including `process.drift_schedule()` support!
   - Refactor `fill_gbm_row` and `fill_gbm_antithetic_pair` (`pricer.rs:15-65`, both `pub(super)`) to take `(steps: &[LsmcGbmStep], initial_spot: f64, path_rng: &mut PhiloxRng, row_or_pair)` — reduces argument count from **7** (at the `too_many_arguments` limit!) down to **4**.
   - Batch normals into a stack buffer `let mut z_buf = [0.0_f64; 64];` in chunks of `chunk_len = (steps.len() - offset).min(64)`:
     - **RNG Draw-Order Proof**: In `PhiloxRng::fill_std_normals` (`rng/philox.rs:222-247`), Box-Muller generates pairs `(z1, z2)` and caches `z2` in `spare_normal` for odd calls. Filling a slice of length `chunk_len` consumes the **exact same `(u1, u2)` stream** and writes the **100% bit-identical** normal sequence as `chunk_len` 1-element calls, while eliminating per-step `spare_normal` branching and loop overhead, with zero heap allocation and preserving exact serial ≡ parallel substream determinism!
   - In `fill_gbm_antithetic_pair`, share one `exp()` across primary and antithetic legs when safely away from overflow/underflow:
     ```rust
     let shock = step.vol_sqrt_dt * z;
     if step.drift.abs() < 350.0 && shock.abs() < 350.0 {
         let exp_shock = shock.exp();
         spot_p *= step.exp_drift * exp_shock;
         spot_a *= step.exp_drift / exp_shock;
     } else {
         spot_p *= (step.drift + shock).exp();
         spot_a *= (step.drift - shock).exp();
     }
     ```
     - **Verification Gate**: Test `gbm_american_prices_match_independent_lsmc` (`1e-12`/`1e-13` tolerance). Because `exp(drift) * exp(shock)` differs from `exp(drift + shock)` by ≤ 2 ULP, verify all 4 seeded reference prices stay within `1e-12`/`1e-13`. If any single boundary path flips an exercise decision in that test, immediately revert ONLY those 5 lines to `(step.drift + shock).exp()` / `(step.drift - shock).exp()` (which is 100% bit-identical and still keeps prepared steps + batched normals!).

2. **Precomputed `step_dfs` LUT replacing ~65,000 `exp()` calls (`engine.rs:483-596` & `636-676`)**:
   - Replace `exercise_times: Vec<f64>` (`engine.rs:486`) with `exercise_steps: Vec<usize>` (initialized to `vec![num_steps; num_paths]`).
   - Precompute once before backward induction:
     ```rust
     let mut step_dfs: Vec<f64> = (0..=num_steps)
         .map(|s| (-discount_rate * (s as f64 * dt)).exp())
         .collect();
     step_dfs[num_steps] = (-discount_rate * time_to_maturity).exp();
     ```
   - At interior exercise date `exercise_step` (`engine.rs:519`):
     `let discounted_cf = cashflows[i] * step_dfs[exercise_steps[i] - exercise_step];`
     (Eliminates ~55,000 `exp()` calls!)
   - At terminal PV step (`engine.rs:592-596`): mutate `cashflows` **in-place** (`for (cf, &step) in cashflows.iter_mut().zip(&exercise_steps) { *cf *= step_dfs[step]; }`) — eliminates 10,000 `exp()` calls AND eliminates the second `present_values` `Vec<f64>` allocation!
   - Also in `apply_policy_to_paths` (`engine.rs:636-682`): precompute the same `step_dfs` (length `timing.num_steps + 1`) and use `step_dfs[s]` / `step_dfs[timing.num_steps]` — eliminates 10,000 `exp()` calls in two-pass pricing (`price_with_policy` / `price_unbiased`) with **100% bit-identity**!

3. **Single-pass `design` + reusable buffers across exercise dates (`engine.rs:496-587`)**:
   - Hoist reusable scratch buffers outside `for &exercise_step in &sorted_exercise_dates`:
     - `let k = basis.num_basis();`
     - `let mut design: Vec<f64> = Vec::with_capacity((num_paths / 2) * k);`
     - `let mut regression_y: Vec<f64> = Vec::with_capacity(num_paths / 2);`
     - `let mut regression_indices: Vec<usize> = Vec::with_capacity(num_paths / 2);`
     - `let mut regression_immediate: Vec<f64> = Vec::with_capacity(num_paths / 2);`
     - `let mut regression_spots: Vec<f64> = Vec::with_capacity(if diagnostics { num_paths / 2 } else { 0 });`
     - `let mut basis_vals = vec![0.0; k];`
     - `let mut lsq_scratch: Vec<f64> = Vec::new();`
   - In the ITM scan (`for i in 0..num_paths`), evaluate `basis.evaluate(spot, &mut basis_vals)` ONCE and append `design.extend_from_slice(&basis_vals)`, saving `immediate` in `regression_immediate` (and pushing `spot` to `regression_spots` ONLY when `diagnostics == true`).
   - Call `solve_least_squares_with_scratch(&design, &regression_y, itm_count, k, &mut lsq_scratch)` (zero `design` or `scratch` allocations after date 1!).
   - In the exercise decision update loop (`engine.rs:548-561`), compute continuation directly from the already-populated `design.chunks_exact(k)` paired with `&regression_indices` and `&regression_immediate`:
     - **ZERO** second `PathMatrix` random-stride reads!
     - **ZERO** second `basis.evaluate(spot)` calls!
     - **ZERO** second `exercise.exercise_value(spot)` calls!

4. **Skip wasted `OnlineStats` loop when step `0` is not in `exercise_dates` (`engine.rs:597-604`)**:
   - Currently runs 10,000 Welford `continuation.update(value)?` divisions even when `self.config.exercise_dates.contains(&0)` is `false` (true for BOTH `lsmc_pricer` and `scaling_lsmc_estimators`, where `exercise_dates = 1..=12`!).
   - Guard with `let exercise_at_start = if self.config.exercise_dates.contains(&0) { ... } else { false };` — **100% bit-identical**, zero wasted work!

5. **`PathMatrix` Layout Decision (`lsmc/types.rs:203-232`)**:
   - **Keep row-major** (`pub(super) struct PathMatrix`).
   - Rationale: (a) `generate_paths_with_seed` writes rows in parallel via `data.par_chunks_mut(chunk)` (`engine.rs:199`) with zero contention/false sharing; (b) `apply_policy_to_paths` walks row-by-row (`engine.rs:641-679`); (c) after optimization #3 eliminates the second backward read pass, `PathMatrix` is read only once per exercise date with constant 104-byte stride (~110K sequential strided loads ≈ 0.15 ms), much cheaper than allocating/transposing a second buffer.

---

## 3. Feature #12 — `QeHeston`, `QeCir`, `ExactHullWhite1F`

### 3.1 `QeStepConstants` & `QeRegime` (`discretization/qe_common.rs`)

#### Verified Current Waste (`qe_common.rs:67-306`)
On every step of `QeHeston` and `QeCir`, `qe_regime_with_exp` executes:
1. `qe_common.rs:76`: `-(-kappa_dt).exp_m1()` + `one_minus_exp / kappa` (loop-invariant!)
2. `qe_common.rs:280`: `-(-kappa * dt).exp_m1()` — **2nd identical `exp_m1`**!
3. `qe_common.rs:284`: `-(-kappa * dt).exp_m1() / kappa` — **3rd identical `exp_m1` + 2nd `/kappa`**!
4. `qe_common.rs:286`: `integrated_decay.sqrt()` (loop-invariant!)
5. `qe_common.rs:291, 132, 172, 176-177`: computes `sigma * sqrt_a_per_sigma`, squares it to `a`, then takes `a.sqrt()` in `sample` AND twice in `normalized_leverage`, plus takes `mean_square.sqrt()` in BOTH `sample` AND `normalized_leverage`!

#### Exact `QeStepConstants` Design (`qe_common.rs`)
```rust
/// Precomputed step-invariant constants for one CIR/Heston QE interval.
#[derive(Debug, Clone, Copy)]
pub(crate) struct QeStepConstants {
    /// `exp(-kappa * dt)`.
    pub(crate) exp_kappa_dt: f64,
    /// `theta * (1 - exp(-kappa * dt))` via `-(-kappa * dt).exp_m1()`.
    pub(crate) immigration: f64,
    /// `0.5 * immigration`.
    pub(crate) half_immigration: f64,
    /// `sigma^2 * integrated_decay`, where `integrated_decay = (1 - exp(-kappa * dt)) / kappa`
    /// (or `dt` when `kappa * dt == 0.0`).
    pub(crate) sigma_sq_integrated_decay: f64,
    /// `integrated_decay.sqrt()`.
    pub(crate) sqrt_integrated_decay: f64,
}

impl QeStepConstants {
    #[inline]
    pub(crate) fn new(kappa: f64, theta: f64, sigma: f64, dt: f64) -> Self {
        let kappa_dt = kappa * dt;
        let exp_kappa_dt = (-kappa_dt).exp();
        let one_minus_exp = -(-kappa_dt).exp_m1();
        let integrated_decay = if kappa_dt == 0.0 {
            dt
        } else {
            one_minus_exp / kappa
        };
        let immigration = theta * one_minus_exp;
        Self {
            exp_kappa_dt,
            immigration,
            half_immigration: 0.5 * immigration,
            sigma_sq_integrated_decay: sigma * sigma * integrated_decay,
            sqrt_integrated_decay: integrated_decay.sqrt(),
        }
    }
}
```
- **Bit-identity & limit verification**:
  - `kappa == 0.0`: `kappa_dt == 0.0` → `exp_kappa_dt = 1.0`, `one_minus_exp = 0.0`, `integrated_decay = dt`, `immigration = 0.0`, `sigma_sq_integrated_decay = sigma * sigma * dt` (`zero_mean_reversion_has_exact_square_root_diffusion_moments`, `qe_common.rs:390-397`).
  - Tiny positive `kappa` (`1e-9`): `-(-kappa_dt).exp_m1()` preserves exact immigration mean and variance (`small_positive_mean_reversion_retains_immigration_variance`, `qe_common.rs:364-387`).
  - Tiny `sigma` (`1e-80`, `1e-100`, `1e-160`): `sqrt_a_per_sigma` is computed from `half_weighted / m` (NOT `s2 / sigma^2`), remaining `O(1)`, and `sqrt_a = sigma * sqrt_a_per_sigma` stays non-zero even when `a = sqrt_a * sqrt_a` underflows at `sigma = 1e-160` (`nearly_deterministic_quadratic_regime_retains_its_mean_and_exp_moment` at `qe_common.rs:469-481`, `centered_leverage_survives_underflow_and_vanishing_variance_noise` at `qe_heston.rs:855-870`, `one_step_qe_prices_recover_forward_for_zero_and_tiny_vol_of_vol` at `pricer/heston.rs:196-233`).

#### Exact `QeRegime` Refactor (`qe_common.rs`)
1. Change `QeRegime::Quadratic` (`qe_common.rs:103-110`) from `{ a, mean_square, sqrt_a_per_sigma }` to:
   ```rust
   Quadratic {
       /// Positive square root of scale `a = m / (1 + b²)`: `σ · sqrt_a_per_sigma`.
       sqrt_a: f64,
       /// Squared deterministic component `a·b² = (m - a).max(0.0)`.
       mean_square: f64,
       /// Square root of the scale divided by vol-of-vol before rounding.
       sqrt_a_per_sigma: f64,
   }
   ```
   - **Dead-code guardrail**: Do NOT retain an unused `a: f64` field (it is only read in `#[cfg(test)] exp_moment` at `qe_common.rs:212` and `#[cfg(test)] quadratic_regime_preserves_conditional_moments` at `qe_common.rs:486`, which would fail `-D warnings` with `dead_code` in `--lib` builds!). In those two `#[cfg(test)]` sites, compute `let a = sqrt_a * sqrt_a;`. Also shrinks `QeRegime` from 40 B to 32 B.
2. In `qe_regime_from_constants(v_t: f64, sigma: f64, dt: f64, psi_c: f64, c: QeStepConstants) -> QeRegime`:
   - Computes `surviving_state = v_t * c.exp_kappa_dt`, `m = surviving_state + c.immigration`, `half_weighted = surviving_state + c.half_immigration`, `s2 = c.sigma_sq_integrated_decay * half_weighted`.
   - Checks `if m == 0.0 || sigma == 0.0 || dt == 0.0 { return QeRegime::Deterministic { value: m }; }`.
   - Computes `let s2_over_m = s2 / m; let psi = s2_over_m / m;` (reused in Case B as `beta = 2.0 / (s2_over_m + m)`).
   - Case A (`psi <= psi_c`): `sqrt_a_per_sigma = c.sqrt_integrated_decay * (half_weighted / m / (2.0 * (1.0 + (1.0 - 0.5 * psi).sqrt()))).sqrt()`, `sqrt_a = sigma * sqrt_a_per_sigma`, `a = sqrt_a * sqrt_a`, `mean_square = (m - a).max(0.0)`.
3. In `QeRegime::sample(&self, z: f64)` (`qe_common.rs:123-148`):
   - `Quadratic` arm becomes `let base = mean_square.sqrt() + sqrt_a * z; base * base` (eliminates `a.sqrt()`!).
4. Replace `QeRegime::normalized_leverage` (ONLY caller is `qe_heston.rs:341`!) with fused `pub(crate) fn sample_and_leverage(self, z: f64, a_times_sigma: f64, sigma: f64) -> Result<(f64, f64)>`:
   - Checks `!z.is_finite()` once.
   - Single `match self` branch: in `Quadratic`, computes `sqrt_mean_square = mean_square.sqrt()` **ONCE**, computes `base = sqrt_mean_square + sqrt_a * z; value = base * base` (checks `!value.is_finite()` BEFORE `if g >= 1.0` to preserve exact error precedence!), computes `scaled = a_times_sigma * sqrt_a_per_sigma`, `scaled_sqrt_a = scaled * sqrt_a`, `g = 2.0 * scaled_sqrt_a`, `if g >= 1.0 { return Err(pole()); }`, `loading = scaled * sqrt_mean_square`, `innovation = scaled_sqrt_a * (z * z - 1.0) + 2.0 * loading * z`, `centered_moment = 2.0 * loading * loading / (1.0 - g) - 0.5 * ((-g).ln_1p() + g)`, `leverage = innovation - centered_moment`.
   - `Exponential` arm preserves exact `positive_mass.ln() - log_norm_cdf(-z)?`, `value = log_tail_ratio.max(0.0) / beta`, `!value.is_finite()` check, `g = (a_times_sigma / beta) / sigma`, `g >= 1.0` pole error, and `g * (beta * value) - (positive_mass * (g / (1.0 - g))).ln_1p()`.
   - Remove obsolete `normalized_leverage`, `qe_regime_with_exp`, and `qe_conditional_moments_with_exp` (no dead code!).
5. Keep `pub(crate) fn qe_step_variance(...)` alive — **it has a production caller at `discretization/credit_line.rs:219`**! Delegate it to `qe_regime_from_constants(v_t, sigma, dt, psi_c, QeStepConstants::new(kappa, theta, sigma, dt)).sample(z)` (which also speeds up `credit_line` by removing 2× `exp_m1` + `a.sqrt()`!).
6. Keep `#[cfg(test)] qe_conditional_moments` and `#[cfg(test)] qe_regime` delegating through `QeStepConstants::new(...)`.

---

### 3.2 `QeHeston` (`discretization/qe_heston.rs` & `process/heston.rs`)

1. **`HestonProcess` O(1) process identity (`process/heston.rs:246-283`)**:
   - `HestonProcess` only derives `Debug, Clone`, has private fields `params` & `drift_schedule`, and has no `&mut self` methods (no serde/schema impact).
   - Add private `id: u64` assigned via `static NEXT_HESTON_PROCESS_ID: AtomicU64 = AtomicU64::new(1);` in BOTH `HestonProcess::new` and `HestonProcess::with_drift_schedule` (fresh ID when attaching a schedule!), plus `pub(crate) fn instance_id(&self) -> u64`.
2. **Expanded `QeHestonStepConstants` (`qe_heston.rs:99-107`)**:
   ```rust
   #[derive(Debug, Clone, Copy)]
   struct QeHestonStepConstants {
       t: f64,
       dt: f64,
       qe: QeStepConstants,
       log_drift_increment: f64,
       c0: f64,
       c1: f64,
       c2: f64,
       a_times_sigma: f64,
       one_minus_rho_sq: f64,
   }
   ```
   - On `QeHeston` (`qe_heston.rs:88-95`): add `prepared_process_id: Option<u64>`.
   - In `QeHeston::interval` (`qe_heston.rs:274-292`):
     - Compute `qe = QeStepConstants::new(model.kappa, model.theta, model.vol_of_vol, dt)`.
     - Compute `(c0, c1, c2)` reusing `qe.exp_kappa_dt` for `MeanReversionAdjusted` (`c1 = (1.0 - qe.exp_kappa_dt) / (2.0 * model.kappa)`).
     - Precompute `a_times_sigma = rho * (1.0 + model.kappa * c2) - 0.5 * rho * rho * c2 * model.vol_of_vol` and `one_minus_rho_sq = (1.0 - rho) * (1.0 + rho)`.
   - In `QeHeston::prepare` (`qe_heston.rs:400-408`): if `grid.num_steps() == 0`, clear `prepared_steps` and set `prepared_process_id = None`; otherwise populate `prepared_steps` and set `prepared_process_id = Some(process.instance_id())`.
   - In `QeHeston::step_at` (`qe_heston.rs:383-398`): verify `self.prepared_process_id == Some(process.instance_id())` alongside `c.t.to_bits() == interval.t.to_bits() && c.dt.to_bits() == interval.dt.to_bits()`.
   - In `QeHeston::advance` (`qe_heston.rs:294-361`):
     - Keep `if !(rho > -1.0 && rho < 1.0)` check (tested by `test_qe_heston_rejects_invalid_correlation`, `qe_heston.rs:834-852`).
     - `vol_of_vol == 0.0` arm (`qe_heston.rs:322-327`): `let v_next = v * c.qe.exp_kappa_dt + c.qe.immigration;` (reuses `c.qe.immigration`, zero `exp_m1`!).
     - `vol_of_vol != 0.0` arm (`qe_heston.rs:328-344`):
       ```rust
       let regime = qe_regime_from_constants(v, m.vol_of_vol, c.dt, self.psi_c, c.qe);
       let (v_next, leverage) =
           regime.sample_and_leverage(z[1], c.a_times_sigma, m.vol_of_vol)?;
       let integrated = c.c0 + c.c1 * v + c.c2 * v_next;
       (v_next, leverage, c.one_minus_rho_sq * integrated)
       ```
   - **Bit-identity across `step` and `step_at`**: Both `step` and `step_at` call `self.advance(...)` with identically computed `QeHestonStepConstants` → preserves `simulate/tests/core.rs:533-536` (`simulate_paths == engine_states`) bit-for-bit!
   - **State/work audit**: `HestonProcess::populate_path_state` uses default `StochasticProcess::populate_path_state` (`traits.rs:560-570`: two O(1) fixed-array `set_key` writes, zero allocs); `QeHeston::work_size` is `0`. No hidden overhead.

---

### 3.3 `QeCir` (`discretization/qe_cir.rs`)

1. Add prepared step cache to `QeCir` (`qe_cir.rs:25-29`):
   ```rust
   #[derive(Debug, Clone, Copy)]
   struct PreparedCirParams {
       kappa: f64,
       theta: f64,
       sigma: f64,
   }

   impl PreparedCirParams {
       #[inline]
       fn matches(self, params: &CirParams) -> bool {
           self.kappa.to_bits() == params.kappa.to_bits()
               && self.theta.to_bits() == params.theta.to_bits()
               && self.sigma.to_bits() == params.sigma.to_bits()
       }
   }

   #[derive(Debug, Clone, Copy)]
   struct PreparedCirStep {
       t: f64,
       dt: f64,
       qe: QeStepConstants,
   }

   #[derive(Debug, Clone)]
   pub struct QeCir {
       psi_c: f64,
       prepared_params: Option<PreparedCirParams>,
       prepared_steps: Vec<PreparedCirStep>,
   }
   ```
2. Implement `prepare` and `step_at` on BOTH `Discretization<CirProcess> for QeCir` (`qe_cir.rs:76-98`) AND `Discretization<CirPlusPlusProcess> for QeCir` (`qe_cir.rs:102-119`, delegating to `process.cir()`):
   - `prepare`: if `grid.num_steps() == 0`, clear `prepared_steps` and set `prepared_params = None`; otherwise store `PreparedCirParams` and `Vec<PreparedCirStep>` with `QeStepConstants::new(params.kappa, params.theta, params.sigma, dt)`.
   - `step_at`: check `prepared_params.is_some_and(|p| p.matches(params))` and `prepared_steps.get(interval.index)` matching `t.to_bits()` and `dt.to_bits()`, then run `qe_regime_from_constants(x[0], params.sigma, interval.dt, self.psi_c, c.qe).sample(z[0])?`; otherwise fall back to `self.step(...)`.
   - `step`: builds `QeStepConstants::new(params.kappa, params.theta, params.sigma, dt)` and calls `qe_regime_from_constants(x[0], params.sigma, dt, self.psi_c, c).sample(z[0])?` — **100% bit-identical** to `step_at`! (Remove unused private `step_variance` helper to avoid `dead_code`.)
   - **State/work audit**: `CirProcess::populate_path_state` (`process/cir.rs:168-173`) does two O(1) `set_key` writes; `QeCir::work_size` is `0`.
   - **New unit tests in `qe_cir.rs`**: verify `step_at` after `prepare` matches direct `step` bit-for-bit across both `CirProcess` and `CirPlusPlusProcess`, verify process-change invalidation (`kappa`/`theta`/`sigma` mutation falls back accurately), and verify empty-grid `prepare` clears cache.

---

### 3.4 `ExactHullWhite1F` (`discretization/exact_hw1f.rs` & `process/ou.rs`)

#### Complete Root-Cause Profile of `hw1f_pricer/paths/20000` (587.74 ms — #1 Slowest Benchmark!)
Traced from `benches/mc_hot_paths.rs:288-325` → `McEngine::price` (`engine/pricing.rs:411-443`) → `prepare_run` (`pricing.rs:751-764`) → `run_path_loop` (`engine/simulation.rs:153-212`) → `ExactHullWhite1F::step_at` (default trait impl calling `step`, `exact_hw1f.rs:244-256`) → `HullWhiteStep::compute` (`exact_hw1f.rs:112-154`) → `HullWhite1FParams::theta_mean_contribution` (`process/ou.rs:238-256`):
- Over `20,000` paths × `252` steps = **5,040,000 steps**:
  - `ExactHullWhite1F::prepare` (`exact_hw1f.rs:258-269`) ONLY caches a single `Hw1fStepConstants { exp_kappa_dt, std_dev }` and NEVER caches `theta_contribution` or implements `step_at`.
  - Every single one of the **5,040,000 steps** therefore calls `HullWhiteStep::compute`, which calls `params.theta_mean_contribution(t, dt)` (`process/ou.rs:238-256`), executing:
    1. `(-kappa * 0.0).exp()` (5.04M `exp` calls!)
    2. `-(-kappa * dt).exp_m1()` (5.04M `expm1` calls!)
    3. `self.theta_at_time(start)` → `partition_point` binary search (5.04M calls!)
    4. 8 float validation/finiteness branches + `c.matches(...)` + `get_times().len() == 1` check!
  - Meanwhile, the actual transition `interval.apply(x[0], z[0])` is literally **two FMAs** (`r * exp_kappa_dt + theta_contribution + std_dev * z`)!
  - `HullWhite1FProcess::populate_path_state` (`process/ou.rs:338-343`) does two O(1) `set_key` writes; `European::on_event` (`payoff/vanilla.rs:81-86`) does 1 `state.step == self.maturity_step` integer compare; `work_size` is `0`. (The per-path `Money::from_model_value` round-trip on the ~10K ITM terminal paths is handled separately by Feature #13.)

#### Critical Test Constraints (`exact_hw1f.rs:451-673`)
1. **`direct_hw1f_cache_checks_process_and_clears_empty_preparation` (`exact_hw1f.rs:617-673`)**:
   - **READ CAREFULLY**: Lines **624, 660, 662, 672** directly assert on the private field `disc.prepared: Option<Hw1fStepConstants>`:
     - Line 624: `assert!(disc.prepared.is_some());` (constant sigma, 4-step grid)
     - Line 660: `assert!(disc.prepared.is_none());` (empty 0-step grid)
     - Line 662: `assert!(disc.prepared.is_some());` (constant sigma, 4-step grid)
     - **Line 671–672**: `disc.prepare(&processes[3], &grid); assert!(disc.prepared.is_none());` (`processes[3]` has piecewise sigma!)
   - **Solution**: **KEEP** `prepared: Option<Hw1fStepConstants>` with its EXACT current semantics (untouched!), and add a second private field `prepared_grid: Option<PreparedHw1fGrid>` used by `step_at`! Every existing assertion at lines 624, 660, 662, 672 passes unmodified AND piecewise-sigma/piecewise-theta processes ALSO get full O(1) `step_at` acceleration!
2. **`prepared_hw1f_coefficients_and_paths_preserve_direct_bits` (`exact_hw1f.rs:528-563`)**:
   - Asserts `to_bits()` identity of `[exp_kappa_dt, theta_contribution, std_dev]` and simulated rates against `reference_coefficients`.
   - Because `prepared_grid` populates its entries with `HullWhiteStep::compute(params, t, dt, self.prepared)`, every coefficient and rate is **100% bit-identical**!
3. **`positive_unrepresentable_scheduled_variance_reaches_the_step_caller` (`exact_hw1f.rs:451-467`)**:
   - If `HullWhiteStep::compute` returns `Err(...)` during `prepare`, `self.prepared_grid` becomes `None`, so `step_at` delegates to `step`, surfacing the exact `Error::Internal`.

#### Exact O(1) Process-Match Validation Design
1. **`finstack-quant/models/src/monte_carlo/process/ou.rs`**:
   - `HullWhite1FProcess` (`ou.rs:280-282`) derives ONLY `Debug, Clone` (NOT `Serialize`/`Deserialize`/`JsonSchema`/`PartialEq`), has private `params`, and NO `&mut self` methods (strictly immutable after construction!).
   - Follow the workspace idiom (`finstack-quant/portfolio/src/portfolio.rs:17-19`, verified WASM-safe on Rust 1.97.1):
     ```rust
     use std::sync::atomic::{AtomicU64, Ordering};

     static NEXT_HW1F_PROCESS_ID: AtomicU64 = AtomicU64::new(1);
     ```
   - Add private `id: u64` field to `HullWhite1FProcess`, initialized in `HullWhite1FProcess::new` with `NEXT_HW1F_PROCESS_ID.fetch_add(1, Ordering::Relaxed)`, copied by `#[derive(Clone)]` (safe because `params` is immutable), and exposed internally via `#[inline] pub(crate) fn instance_id(&self) -> u64 { self.id }`.
   - Also micro-cleanup in `HullWhite1FParams::theta_mean_contribution` (`ou.rs:247-248`): when `segment_end == end`, skip `(-kappa * 0.0).exp()` (`1.0` exact in IEEE-754) — bit-identical for direct `step()` callers too!
2. **`finstack-quant/models/src/monte_carlo/discretization/exact_hw1f.rs`**:
   - Import `StepInterval` from `super::super::traits`.
   - Add:
     ```rust
     #[derive(Debug, Clone, Copy)]
     struct PreparedHw1fInterval {
         t: f64,
         dt: f64,
         step: HullWhiteStep,
     }

     #[derive(Debug, Clone)]
     struct PreparedHw1fGrid {
         process_id: u64,
         intervals: Vec<PreparedHw1fInterval>,
     }
     ```
   - Add private field `prepared_grid: Option<PreparedHw1fGrid>` to `ExactHullWhite1F` (initialize to `None` in `new()` and `Default`).
   - Extract private helper `constant_sigma_cache(params: &HullWhite1FParams, grid: &TimeGrid) -> Option<Hw1fStepConstants>` so `prepare_grid` (`exact_hw1f.rs:223-240`) does NOT build `prepared_grid` twice!
   - In `Discretization<HullWhite1FProcess>::prepare(&mut self, process, time_grid)`:
     - Set `self.prepared = constant_sigma_cache(params, time_grid);` (exact existing behavior!).
     - If `time_grid.num_steps() == 0`, set `self.prepared_grid = None; return;`.
     - Otherwise compute `intervals: Result<Vec<PreparedHw1fInterval>>` via `HullWhiteStep::compute(params, t, dt, self.prepared)` and set:
       ```rust
       self.prepared_grid = intervals.ok().map(|intervals| PreparedHw1fGrid {
           process_id: process.instance_id(),
           intervals,
       });
       ```
   - Implement `Discretization<HullWhite1FProcess>::step_at`:
     ```rust
     #[inline]
     fn step_at(
         &self,
         interval: StepInterval,
         process: &HullWhite1FProcess,
         x: &mut [f64],
         z: &[f64],
         work: &mut [f64],
     ) -> finstack_quant_core::Result<()> {
         if let Some(cache) = &self.prepared_grid
             && cache.process_id == process.instance_id()
             && let Some(entry) = cache.intervals.get(interval.index)
             && entry.t.to_bits() == interval.t.to_bits()
             && entry.dt.to_bits() == interval.dt.to_bits()
         {
             x[0] = entry.step.apply(x[0], z[0]);
             return Ok(());
         }
         self.step(process, interval.t, interval.dt, x, z, work)
     }
     ```
   - **Performance**: O(1) process check (1 `u64` compare) + O(1) L1-resident table lookup (252 × 40 B = 10 KB) + 2 FMAs (`~1-2 ns` per step vs `~60-70 ns` before!). Works identically for constant AND piecewise sigma/theta schedules!
   - **New unit test in `exact_hw1f.rs`**: Verify `disc.step_at(...)` matches `ExactHullWhite1F::new().step(...)` **bit-for-bit** on both constant and piecewise sigma/theta processes, verify passing a different `HullWhite1FProcess` (changed `kappa`, changed `sigma`, changed `theta` curve, or mismatched `t`/`dt`/out-of-bounds `index`) bypasses the cache and returns bit-identical direct results, and verify empty-grid `prepare` clears `prepared_grid`.

---

### 3.5 Bonus Cross-Cutting Discovery: `simulate/runner.rs:710, 719`
- **Verified at `finstack-quant/models/src/monte_carlo/simulate/runner.rs:636, 710, 719`**:
  - Line 636 calls `scheme.prepare(process, time_grid);`
  - Lines 710 & 719 call `scheme.step(process, t, dt, ...)` instead of `scheme.step_at(StepInterval { index: step, t, dt }, process, ...)`!
- **Impact**: Switching lines 710 & 719 to `scheme.step_at(StepInterval { index: step, t, dt }, ...)` immediately activates `prepare()`/`step_at()` for `mc_extended` benchmarks `mc_simulate_paths/gbm_5000x100` (21.04 ms) and `mc_simulate_paths/heston_2000x52` (14.66 ms), plus HW1F and CIR `simulate_paths`, while keeping `simulate/tests/core.rs:511-537` (`simulate_paths == engine_states`) 100% bit-identical! (Coordinate with Explorer 3's plan in case they also note `simulate/runner.rs`.)

---

## 4. Schema, Clippy, Doc & LOC Compliance Checklist

- **Wire / JSON Schemas**: ZERO serialized types modified! `HullWhite1FProcess`, `HestonProcess`, `QeHeston`, `QeCir`, `ExactHullWhite1F`, `LsmcEngine`, `PathMatrix` do NOT derive `Serialize`/`Deserialize`/`JsonSchema`. All 112 model schemas remain byte-identical.
- **Public Trait Signatures**: ZERO changes to any of the 15 public traits (`Discretization`, `StochasticProcess`, `BasisFunctions`, etc.).
- **Clippy & Safety (`models/src/lib.rs:1-18` & workspace `Cargo.toml:182-234`)**:
  - `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, `#![warn(clippy::float_cmp)]` (with `-D warnings`).
  - `clippy::too_many_arguments` (`<= 7`, zero suppressions): `fill_gbm_row` & `fill_gbm_antithetic_pair` drop from 7 args to 4; `qe_regime_from_constants` has 5 args; `solve_least_squares_with_scratch` has 5 args.
  - Zero `dead_code` / `unused_imports`: `#[cfg(test)]` gate `regression_coefficients_with_basis`; drop unused `a` field from `QeRegime::Quadratic`; drop `normalized_leverage`, `qe_regime_with_exp`, `qe_conditional_moments_with_exp`, `QeCir::step_variance`; keep `qe_step_variance` (used by `credit_line.rs:219`).
  - `-D missing_docs` & `# Arguments` contract: every modified/kept public function/method retains full `# Arguments` docs (no new public symbols needed).
  - LOC check: max file size among touched files is `qe_heston.rs` (~883 LOC), far below the 2,000 LOC hard limit.

---

## 5. Exact Verification Commands & Test Filters

1. **Scoped lint & compile**:
   ```bash
   mise run rust-lint-crate -- finstack-quant-models
   ```
2. **Targeted unit & regression tests**:
   ```bash
   mise run rust-test-filter -- finstack-quant-models lsq
   mise run rust-test-filter -- finstack-quant-models lsmc
   mise run rust-test-filter -- finstack-quant-models qe_
   mise run rust-test-filter -- finstack-quant-models heston
   mise run rust-test-filter -- finstack-quant-models hw1f
   mise run rust-test-filter -- finstack-quant-models exact_hw1f
   mise run rust-test-filter -- finstack-quant-models simulate_paths
   ```
   Key named guardrails that MUST pass:
   - `pricer::lsq::tests::*` (`simple`, `singular`, `ill_conditioned`, `polynomial`, `quadratic`, `stability` + new edge-case tests)
   - `pricer::lsmc::tests::gbm_american_prices_match_independent_lsmc` (`1e-12` mean / `1e-13` stderr!)
   - `pricer::lsmc::tests::test_lsmc_insufficient_itm_paths_preserves_continuation`
   - `pricer::lsmc::tests::test_lsmc_tiny_positive_intrinsic_values_are_treated_as_itm`
   - `pricer::lsmc::tests::frozen_policy_replays_time_zero_decision_on_independent_paths`
   - `model_audit_regressions::lsmc_only_applies_immediate_exercise_when_scheduled_in_both_pricing_modes`
   - `discretization::qe_common::tests::*` (including `heston_and_cir_variance_paths_agree_exactly`, `nearly_deterministic_quadratic_regime_retains_its_mean_and_exp_moment`, `small_positive_mean_reversion_retains_immigration_variance`)
   - `discretization::qe_heston::tests::*` (including `k0_star_one_step_martingale`, `k0_star_multi_step_martingale_at_high_vol_of_vol`, `centered_leverage_survives_underflow_and_vanishing_variance_noise`, `divergent_stock_moment_is_a_pricing_error`, `test_qe_heston_rejects_invalid_correlation`)
   - `pricer::heston::tests::one_step_qe_prices_recover_forward_for_zero_and_tiny_vol_of_vol`
   - `discretization::qe_cir::tests::*`
   - `discretization::exact_hw1f::tests::prepared_hw1f_coefficients_and_paths_preserve_direct_bits`
   - `discretization::exact_hw1f::tests::direct_hw1f_cache_checks_process_and_clears_empty_preparation`
   - `discretization::exact_hw1f::tests::positive_unrepresentable_scheduled_variance_reaches_the_step_caller`
   - `simulate::tests::core::*` (specifically `simulate_paths == engine_states` for Heston & MultiGBM)
   - `engine::tests::*` (serial ≡ parallel determinism, `euler_matches_qe_heston_at_zero_rho`, `hull_white_capture_uses_metadata_for_rate_slot_zero`)
3. **Full crate test suite**:
   ```bash
   mise run rust-test-crate -- finstack-quant-models
   ```
4. **Serial Criterion comparison against frozen `pre-opt` baseline** (NEVER `--save-baseline pre-opt`!):
   ```bash
   mise run rust-bench-crate -- finstack-quant-models mc_hot_paths -- --baseline pre-opt
   mise run rust-bench-crate -- finstack-quant-models mc_scaling -- --baseline pre-opt
   mise run rust-bench-crate -- finstack-quant-models mc_extended -- --baseline pre-opt
   ```
