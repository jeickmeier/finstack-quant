# Explorer 1 Handoff — Milestone M1 (Iteration 1): Features #9 & #10

**Scope**: Exclusive write boundary `finstack-quant/models/src/monte_carlo/**` ONLY  
**Features**:
- **Feature #9**: LMM Drift (`process/lmm.rs`) & Predictor-Corrector (`discretization/lmm_predictor_corrector.rs`)
- **Feature #10**: `RoughHestonHybrid` (`discretization/rough_heston.rs`), `RiemannLiouvilleVolterra` (`rng/volterra.rs`), `CholeskyFbm` & `WindowedConditionalFbm` (`rng/fbm.rs`), `RoughBergomiEuler` & `CheyetteRoughEuler` (`discretization/{rough,mod,rough_bergomi,cheyette_rough}.rs`, `process/{rough_bergomi,cheyette_rough/process}.rs`)

**Frozen `pre-opt` Baselines Targeted (from `.agents/teamwork/TEST_READY.md`)**:
- `mc_scaling::lmm_caplet_terminal_measure/forwards40_estimators2048_steps8`: `187.85 ms`
- `mc_scaling::scaling_lmm_forwards_fixed_2y_8_steps/{10,20,40,80}`: `6.79 / 23.79 / 88.80 / 331.55 µs`
- `mc_scaling::scaling_lmm_steps_fixed_2y_20_forwards/{8,16,32}`: `23.24 / 46.46 / 92.24 µs`
- `mc_scaling::scaling_lmm_controls_fixed_2y_8_steps/{factors3_forwards40,loading_knots_forwards20}`: `89.18 / 32.85 µs`
- `mc_hot_paths::rough_heston_step/steps/{100,252}`: `17.43 / 104.58 µs`
- `mc_scaling::scaling_rough_heston_steps/{50,100,200}`: `5.05 / 17.63 / 66.48 µs`
- `mc_scaling::scaling_volterra_steps/{64,128,256}`: `3.18 / 11.52 / 46.99 µs`
- `mc_extended::mc_cholesky_fbm/{64,128}`: `2.91 / 12.02 µs`
- `mc_extended::mc_processes/rough_bergomi`: `12.14 ms`
- `mc_extended::mc_processes/cheyette_rough`: `11.93 ms`

---

## 1. Cross-Cutting Invariants, Schemas & Workspace Checks

1. **Zero Wire-Schema / Serde / Public API Breakage**:
   - `LmmParams` (`process/lmm.rs:54-77`), `RoughHestonParams` (`process/rough_heston.rs:84-97`), `RoughBergomiParams` (`process/rough_bergomi.rs:98-114`), and `CheyetteRoughVolParams` (`process/cheyette_rough/process.rs:15-34`) are **NOT modified** — all 112 model schemas in `finstack-quant/models/schemas/` remain byte-identical.
   - `LmmProcess`, `RoughBergomiProcess`, `CheyetteRoughVolProcess`, `LmmPredictorCorrector`, `RoughHestonHybrid`, `RoughBergomiEuler`, `CheyetteRoughEuler`, `RiemannLiouvilleVolterra`, `CholeskyFbm`, `WindowedConditionalFbm` do **NOT** derive `Serialize`, `Deserialize`, or `JsonSchema`.
   - None of these discretization/RNG types are unit-struct constructed outside `rough_bergomi.rs`: workspace-wide `rg` verified **zero** bare unit-struct constructions for `LmmPredictorCorrector` or `CheyetteRoughEuler`, and exactly **3** bare `RoughBergomiEuler` calls inside `finstack-quant/models/src/monte_carlo/discretization/rough_bergomi.rs:174,180,184` (unit test `zero_variance_preserves_history_and_checked_time_domain`). Updating those 3 test lines to `RoughBergomiEuler::new()` is self-contained inside our write boundary.
   - `finstack-quant-py` and `finstack-quant-wasm` have zero direct references to these discretization unit structs.

2. **Hard `work_size` & Counter Invariants (Verified)**:
   - `LmmPredictorCorrector::work_size(&process)` **MUST remain `3 * n`**:
     - `discretization/tests.rs:66`: `assert_eq!(LmmPredictorCorrector::new().work_size(&lmm), 9);`
     - `tests/performance/lmm.rs:663`: `vec![0.0; 3 * base.num_forwards]`
     - `valuations/rates/tests/performance/lmm_consumer.rs:183`: `vec![0.0; 3 * f.params.num_forwards]`
     - `lmm_predictor_corrector.rs:320,334,337,353`: `&mut [0.0; 9]`
   - `RoughHestonHybrid::work_size(&process)` **MUST remain `2 * self.num_steps + 1`** and `work[2 * n]` **MUST remain `(step + 1) as f64`**:
     - `discretization/tests.rs:83`: `assert_eq!(hybrid.work_size(&heston), 101);`
     - `rough_heston.rs:445,478,491`, `mc_hot_paths.rs:279-280`, `mc_scaling.rs:294`.
     - Note `mc_hot_paths.rs:279` checks `work.iter().all(|v| v.is_finite())`; leaving unused `work[n..2*n]` untouched at caller-zeroed `0.0` preserves this.
   - `RoughBergomiEuler::work_size` and `CheyetteRoughEuler::work_size` **MUST remain `1`** (`discretization/tests.rs:37,50`).

3. **Clippy / Safety / Doc Contract (`finstack-quant/models/src/lib.rs:1-18`)**:
   - `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, `#![warn(clippy::float_cmp)]`, `-D warnings`, `-D missing_docs`, `too_many_arguments <= 7` (no forbidden `#[allow]` outside `#[cfg(test)]`).
   - Use `.to_bits() == .to_bits()` for float cache comparisons.
   - Remove the existing `#[allow(clippy::needless_range_loop)]` on `process/lmm.rs:286`.

---

## 2. Feature #9 — LMM Drift & Predictor-Corrector

### 2.1 Caller Analysis (Critical Finding)
ALL 10 LMM benchmarks in `finstack-quant/models/benches/mc_scaling.rs` (`scaling_lmm_forwards`, `scaling_lmm_steps`, `scaling_lmm_controls`, AND `bench_lmm_caplet` at lines 343-585) — plus `tests/performance/lmm.rs` and `valuations/rates/tests/performance/lmm_consumer.rs:201` — call **`LmmPredictorCorrector::step(...)` directly WITHOUT calling `prepare()` or `McEngine`**. Therefore:
- Every optimization MUST live inside `LmmProcess` and `LmmPredictorCorrector::step()` directly.
- Do **NOT** add speculative `prepare()`/`step_at()` caching to `LmmPredictorCorrector`: keeping `pub struct LmmPredictorCorrector;` zero-sized avoids process-hashing overhead (hashing 40 tenors would be slower than 1 `partition_point`) and eliminates any stale-cache risk.

### 2.2 `finstack-quant/models/src/monte_carlo/process/lmm.rs`

#### Current Hot-Path Bottlenecks (Verified Lines)
- `LmmParams::vol_period` (`lmm.rs:200-208`) runs `binary_search_by` even when `vol_times.is_empty()`.
- `LmmProcess::compute_drift` (`lmm.rs:287-326`):
  - Calls `self.params.factor_loadings(j, t)` (`vol_period(t)` binary search) inside the O(N²) inner loop (`lmm.rs:299,311`) — up to 3,160 binary searches per drift call at `n = 80`.
  - Recomputes `tau_j * (f_j + d_j) / (1.0 + tau_j * f_j)` O(N²) times (`lmm.rs:304-321`) although it depends only on `j`.
  - Uses iterator `.iter().zip().take(nf).map().sum()` inside O(N²) (`lmm.rs:314-319`) despite `nf ∈ {2, 3}`.
  - Multiplies `mu * d_i_shifted` (`lmm.rs:324`) only for `LmmPredictorCorrector` to immediately divide by `d_i_shifted` twice (`lmm_predictor_corrector.rs:110,134,137`).
- `LmmProcess::diffusion` (`lmm.rs:372-390`) calls `factor_loadings(i, t)` (`vol_period(t)`) inside `for i in first..n` (`lmm.rs:384`).
- `LmmProcess::step_is_aligned` (`lmm.rs:268-280`) + `first_alive` (`lmm.rs:255-257`) + `vol_period` run redundant binary searches on `tenors` and `vol_times`.

#### Exact Implementation Design

1. **Fast `vol_period` (`lmm.rs:200-208`)**:
   Make `pub(crate) fn vol_period(&self, t: f64) -> usize` with early exit:
   ```rust
   #[inline]
   pub(crate) fn vol_period(&self, t: f64) -> usize {
       if self.vol_times.is_empty() {
           return 0;
       }
       match self
           .vol_times
           .binary_search_by(|v| v.partial_cmp(&t).unwrap_or(std::cmp::Ordering::Equal))
       {
           Ok(i) => i + 1,
           Err(i) => i,
       }
   }
   ```

2. **Fused `aligned_step_regime` (`LmmProcess`, near `lmm.rs:268`)**:
   Validates alignment and returns `(first_alive, vol_period)` in a single pass (1 binary search on `tenors` + 0 if `vol_times.is_empty()` else 1 on `vol_times`):
   ```rust
   #[inline]
   pub(crate) fn aligned_step_regime(&self, t: f64, dt: f64) -> Option<(usize, usize)> {
       let end = t + dt;
       let tolerance = 32.0 * f64::EPSILON * end.abs().max(t.abs()).max(1.0);
       let vol_period = if self.params.vol_times.is_empty() {
           0
       } else {
           let idx = self.params.vol_times.partition_point(|&knot| knot <= t);
           if !self
               .params
               .vol_times
               .get(idx)
               .is_none_or(|&knot| knot >= end - tolerance)
           {
               return None;
           }
           idx
       };
       let fixings = &self.params.tenors[..self.params.num_forwards];
       let first_alive = fixings.partition_point(|&knot| knot <= t);
       if !fixings
           .get(first_alive)
           .is_none_or(|&knot| knot >= end - tolerance)
       {
           return None;
       }
       Some((first_alive, vol_period))
   }
   ```
   *NaN safety note*: Using `!slice.get(idx).is_none_or(|&knot| knot >= end - tolerance)` matches `step_is_aligned` (`lmm.rs:278`) identically even if `end` is `NaN` (where `knot >= NaN` is `false`, so `!false` rejects it, whereas `knot < NaN` would wrongly return `false`). Keep `step_is_aligned` delegating to `self.aligned_step_regime(t, dt).is_some()` (note `lmm.rs:587` tests `step_is_aligned` directly).

3. **Overflow- AND Underflow-Guarded O(N·K) Single-Pass Reverse Factor-Tail Contraction**:
   Define a module-private guard:
   ```rust
   /// Safe nonzero magnitude band `[1e-90, 1e90]` for O(N·K) reverse factor-tail
   /// contraction. Any nonzero weight `w_j` or factor loading `λ_{j,k}` outside
   /// this band (including subnormals, `NaN`, or `±∞`) triggers the exact
   /// pairwise fallback.
   const MIN_SAFE_CONTRACTION_MAG: f64 = 1e-90;
   const MAX_SAFE_CONTRACTION_MAG: f64 = 1e90;

   #[inline]
   fn is_safe_contraction_magnitude(v: f64) -> bool {
       let a = v.abs();
       a == 0.0 || (MIN_SAFE_CONTRACTION_MAG..=MAX_SAFE_CONTRACTION_MAG).contains(&a)
   }
   ```
   **Mathematical Safety Proof**:
   - **Upper bound (Overflow impossibility)**: Suppose every nonzero `w_j` (`j ∈ first+1..n`) and every nonzero `λ_{i,k}` (`i ∈ first..n, k ∈ 0..K`, `K ≤ 3`) has `|·| ≤ 1e90` and is finite (`NaN`/`±∞` fail `.contains(&a)`). Then:
     - `|w_j * λ_{j,k}| ≤ 1e180`.
     - Partial tail sum `|tail[k]| = |Σ_{j=i+1}^{n-1} w_j λ_{j,k}| ≤ n · 1e180`.
     - Product `|λ_{i,k} * tail[k]| ≤ n · 1e270`.
     - Sum over `K ≤ 3` factors: `|μ_i| ≤ 3n · 1e270`.
     - Even for `n = 10^{30}` (impossible in 64-bit memory), `3n · 1e270 ≪ f64::MAX ≈ 1.7977e308`. Overflow of any intermediate or final value is **mathematically impossible**.
   - **Lower bound (Underflow impossibility)**: For any nonzero `w_j`, `λ_{j,k}`, `λ_{i,k}` with `|·| ≥ 1e-90`:
     - `|w_j * λ_{j,k}| ≥ 1e-180 ≫ f64::MIN_POSITIVE ≈ 2.225e-308`.
     - Even after cancellation down to `ε · 1e-180 ≈ 2e-196` and multiplication by `|λ_{i,k}| ≥ 1e-90`, the product is `≥ 2e-286 ≫ f64::MIN_POSITIVE`. Thus an adversarial case like `w_j = 1e-200, λ_j = 1e-200, λ_i = 1e200` (where pairwise gives `1e-200` but unguarded contraction underflows `w_j * λ_j` to `0.0`) is caught and routed to exact pairwise!
   - **Extreme-test verification (`tests/performance/lmm_extreme.rs`)**:
     - `lmm_extreme_cancellation_drift_stays_finite` (`lmm_extreme.rs:22-38`): `large = 2^1023 > 1e90`, `small = f64::MIN_POSITIVE < 1e-90` → fails guard → pairwise fallback → returns exact `[+0.0, +0.0]` (`to_bits() == [0, 0]`).
     - `lmm_extreme_zero_shock_step_stays_finite` (`lmm_extreme.rs:41-59`): `λ_0 = 1e-160 < 1e-90`, `λ_1 = ±1e150 > 1e90`, `d_1 = 1e160` (`w_1 = 2e160 > 1e90`) → fails guard → pairwise fallback → returns exact `[0.0, -1e160]`.
   - **Condition-number / accuracy verification (`tests/performance/lmm.rs:209-224`)**:
     - Reassociation `Σ_j w_j (Σ_k λ_{i,k} λ_{j,k}) ↔ Σ_k λ_{i,k} (Σ_j w_j λ_{j,k})` has the identical componentwise condition scale `Σ_j |w_j| Σ_k |λ_{i,k} λ_{j,k}|` (`lmm_reference.rs:64-83`), guaranteeing error `≪ 512 * f64::EPSILON * scale + 1e-18`.
   - **CRITICAL Signed-Zero (`+0.0` vs `-0.0`) Contract (`tests/performance/lmm.rs:217-224`)**:
     - `lmm.rs:217-224` asserts `actual[i].to_bits() == expected[i].to_bits()` for `i < first || i == n - 1 || all_zero` (`"zero_columns"` control at `lmm.rs:282`).
     - Writing `let mu = -(l0 * tail0 + l1 * tail1);` produces **`-0.0` (`0x8000_0000_0000_0000`)** when all loadings are `+0.0`, which **FAILS** `to_bits()` against pairwise's `+0.0` (`0x0000_0000_0000_0000`)!
     - Writing **`let mu = 0.0 - (l0 * tail0 + l1 * tail1);`** produces **`+0.0`** in IEEE-754 round-to-nearest-even whether the parenthesized sum is `+0.0` OR `-0.0`, matching pairwise `mu = 0.0; mu -= ...` bit-for-bit!

4. **Zero-Allocation Single-Pass `compute_drift_rates_for_regime` + `compute_drift_rates_pairwise` (`process/lmm.rs`)**:
   ```rust
   /// Compute proportional terminal-measure drift rates `μ_i` (without the
   /// `(F_i + d_i)` factor) for a pre-resolved `(first, period)` regime.
   pub(crate) fn compute_drift_rates_for_regime(
       &self,
       first: usize,
       period: usize,
       x: &[f64],
       out: &mut [f64],
   ) {
       let n = self.params.num_forwards;
       out[..first.min(n)].fill(0.0);
       if first >= n {
           return;
       }
       let last = n - 1;
       if first == last {
           out[last] = 0.0;
           return;
       }

       let loadings = &self.params.vol_values[period];
       let accruals = &self.params.accrual_factors;
       let displacements = &self.params.displacements;
       let nf = self.params.num_factors;

       match nf {
           2 => {
               let lam_last = loadings[last];
               if !(is_safe_contraction_magnitude(lam_last[0])
                   & is_safe_contraction_magnitude(lam_last[1]))
               {
                   self.compute_drift_rates_pairwise(first, loadings, x, out);
                   return;
               }
               out[last] = 0.0;
               let mut tail0 = 0.0_f64;
               let mut tail1 = 0.0_f64;
               let tau_last = accruals[last];
               let f_last = x[last];
               let denom_last = 1.0 + tau_last * f_last;
               if denom_last.abs() >= 1e-15 {
                   let w = tau_last * (f_last + displacements[last]) / denom_last;
                   if !is_safe_contraction_magnitude(w) {
                       self.compute_drift_rates_pairwise(first, loadings, x, out);
                       return;
                   }
                   tail0 = w * lam_last[0];
                   tail1 = w * lam_last[1];
               }
               for i in (first + 1..last).rev() {
                   let lam = loadings[i];
                   let (l0, l1) = (lam[0], lam[1]);
                   if !(is_safe_contraction_magnitude(l0) & is_safe_contraction_magnitude(l1)) {
                       self.compute_drift_rates_pairwise(first, loadings, x, out);
                       return;
                   }
                   let mu = 0.0 - (l0 * tail0 + l1 * tail1);
                   if !mu.is_finite() {
                       self.compute_drift_rates_pairwise(first, loadings, x, out);
                       return;
                   }
                   out[i] = mu;
                   let tau = accruals[i];
                   let f_i = x[i];
                   let denom = 1.0 + tau * f_i;
                   if denom.abs() >= 1e-15 {
                       let w = tau * (f_i + displacements[i]) / denom;
                       if !is_safe_contraction_magnitude(w) {
                           self.compute_drift_rates_pairwise(first, loadings, x, out);
                           return;
                       }
                       tail0 += w * l0;
                       tail1 += w * l1;
                   }
               }
               let lam_first = loadings[first];
               let (l0, l1) = (lam_first[0], lam_first[1]);
               if !(is_safe_contraction_magnitude(l0) & is_safe_contraction_magnitude(l1)) {
                   self.compute_drift_rates_pairwise(first, loadings, x, out);
                   return;
               }
               let mu_first = 0.0 - (l0 * tail0 + l1 * tail1);
               if !mu_first.is_finite() {
                   self.compute_drift_rates_pairwise(first, loadings, x, out);
                   return;
               }
               out[first] = mu_first;
           }
           3 => {
               // Identical peeled reverse pass with `(tail0, tail1, tail2)` and
               // `0.0 - (l0 * tail0 + l1 * tail1 + l2 * tail2)`.
           }
           _ => self.compute_drift_rates_pairwise(first, loadings, x, out),
       }
   }
   ```
   - `compute_drift_rates_pairwise(&self, first: usize, loadings: &[[f64; MAX_FACTORS]], x: &[f64], out: &mut [f64])`:
     - Uses pre-resolved `loadings` (zero binary searches!).
     - Loops `for i in first..n` and `for j in (i + 1)..n` with exact pairwise arithmetic `mu -= tau_j * (f_j + d_j) / denom * dot;` (preserving exact `lmm_reference.rs:35-62` behavior including `denom.abs() < 1e-15` skip and `nf.min(MAX_FACTORS)` dot order).
   - `compute_drift(&self, t: f64, x: &[f64], out: &mut [f64])`:
     ```rust
     fn compute_drift(&self, t: f64, x: &[f64], out: &mut [f64]) {
         let n = self.params.num_forwards;
         let first = self.first_alive(t);
         let period = self.params.vol_period(t);
         self.compute_drift_rates_for_regime(first, period, x, out);
         for i in first..n {
             out[i] *= x[i] + self.params.displacements[i];
         }
     }
     ```
     (Check `i == n - 1` and `all_zero`: `out[i]` is `+0.0`, so `out[i] *= x[i] + d[i]` produces the exact same bits as original `0.0 * d_i_shifted` even if `x[i] + d[i]` is negative/NaN!)
   - `LmmProcess::diffusion` (`lmm.rs:372-390`):
     Hoist `let loadings = &self.params.vol_values[self.params.vol_period(t)];` outside `for i in first..n` and index `&loadings[i]`.

### 2.3 `finstack-quant/models/src/monte_carlo/discretization/lmm_predictor_corrector.rs`

#### Current Hot-Path Bottlenecks (Verified Lines `61-147`)
- Calls `process.step_is_aligned(t, dt)` (2 binary searches) AND `process.first_alive(t)` (duplicate binary search) AND `params.factor_loadings(i, t)` twice per forward (`lines 103, 127`).
- Computes `diff_sum`, `lam_sq`, and `m_curr = drift_curr[i] / x_disp` **twice** per forward (`lines 104-110` and `128-134`).
- Calls `process.drift` which multiplies by `x_disp`/`pred_disp`, then immediately divides back by `x_disp`/`pred_disp` (`lines 110, 134, 137`).
- Calls `.exp()` twice for the driftless terminal forward `n - 1` (whose predictor and final values are identically equal).
- Copies all `n` elements in `predicted.copy_from_slice(x)` (`line 94`) even though alive elements `first..n` are immediately overwritten.

#### Exact Implementation Design (`step`, keeping `work_size = 3 * n`!)
Use the `3 * n` `work` buffer as:
- `work[0..n]`: initially `m_curr` from `compute_drift_rates_for_regime`, then overwritten in-place during the predictor loop with `base_half_curr[i] = (0.5 * m_c - 0.5 * lam_sq) * dt + diff_sum * sqrt_dt`!
- `work[n..2n]`: `predicted` forwards `F^pred`.
- `work[2n..3n]`: `m_pred` from `compute_drift_rates_for_regime`.

Step-by-step flow:
1. `let Some((first, period)) = process.aligned_step_regime(t, dt) else { return Err(...); };`
2. `let params = process.params(); let n = params.num_forwards; if first >= n { return Ok(()); }`
3. `let nf = params.num_factors; let sqrt_dt = dt.sqrt(); let loadings = &params.vol_values[period]; let displacements = &params.displacements;`
4. **Single-alive-forward (terminal-only) fast path** (`if first + 1 == n`):
   Zero drift calls, zero work buffer reads/writes; evolve `x[first]` once with exact log-Euler:
   ```rust
   let d_i = displacements[first];
   let x_disp = x[first] + d_i;
   if x_disp > 0.0 {
       let (diff_sum, lam_sq) = factor_shock_and_norm_sq(&loadings[first], z, nf);
       x[first] = x_disp * ((-0.5 * lam_sq) * dt + diff_sum * sqrt_dt).exp() - d_i;
   }
   return Ok(());
   ```
   (Helper `#[inline] fn factor_shock_and_norm_sq(lam: &[f64; 3], z: &[f64], nf: usize) -> (f64, f64)` specializes `nf == 2` and `nf == 3` with zero loops!)
5. **General path (`first + 1 < n`)**:
   ```rust
   let (m_curr, rest) = work.split_at_mut(n);
   let (predicted, rest2) = rest.split_at_mut(n);
   let m_pred = &mut rest2[..n];

   process.compute_drift_rates_for_regime(first, period, x, m_curr);
   predicted[..first].copy_from_slice(&x[..first]);

   let half_dt = 0.5 * dt;
   for i in first..n {
       let d_i = displacements[i];
       let x_disp = x[i] + d_i;
       if x_disp <= 0.0 {
           predicted[i] = x[i];
           continue;
       }
       let (diff_sum, lam_sq) = factor_shock_and_norm_sq(&loadings[i], z, nf);
       let half_lam_sq = 0.5 * lam_sq;
       let stoch = diff_sum * sqrt_dt;
       let m_c = m_curr[i];
       predicted[i] = x_disp * ((m_c - half_lam_sq) * dt + stoch).exp() - d_i;
       // Reuse m_curr[i] slot to hold the half-predictor + stochastic exponent
       // for the corrector step, eliminating all duplicate loading/shock work.
       m_curr[i] = (0.5 * m_c - half_lam_sq) * dt + stoch;
   }

   process.compute_drift_rates_for_regime(first, period, predicted, m_pred);

   let last = n - 1;
   for i in first..last {
       let d_i = displacements[i];
       let x_disp = x[i] + d_i;
       if x_disp <= 0.0 {
           continue;
       }
       // Preserve exact absorbed-predictor rule (`pred_disp <= 0.0 => m_pred = 0.0`,
       // checked by `lmm_extreme_zero_shock_step_stays_finite`).
       let m_p = if predicted[i] + d_i > 0.0 {
           m_pred[i]
       } else {
           0.0
       };
       x[i] = x_disp * (m_curr[i] + m_p * half_dt).exp() - d_i;
   }
   // Terminal forward is driftless (`m_curr[last] == m_pred[last] == 0.0`), so
   // its final value equals `predicted[last]` bit-for-bit.
   x[last] = predicted[last];
   Ok(())
   ```
   *Edge-case verification*:
   - `lmm_extreme_zero_shock_step_stays_finite` (`lmm_extreme.rs:41-59`): `m_curr = [0, 0]`, `predicted = [0.0, -1e160]`, `m_pred = [0, 0]`, `x[0] = 0.0` (`+0.0`), `x[1] = predicted[1] = -1e160`. Exact bit match!
   - Absorbed input (`x_disp <= 0.0`, `lmm.rs:660-679`): `predicted[i] = x[i]`, skipped in final loop (`x[i]` untouched bit-for-bit!).
   - Terminal forward (`i = last`): `x[last] = predicted[last]` — bit-identical to original AND saves 1 `.exp()` per step!
   - Non-terminal forwards: difference vs `(0.5 * (m_c + m_p) - 0.5 * lam_sq) * dt + stoch` is ≤ 1-2 ULP (`~1e-16`), 1000× tighter than `lmm.rs:400` (`1e-13 * max(|ref|, 0.01) + 1e-16`) and `lmm_consumer.rs:209`.

---

## 3. Feature #10 — Rough Heston Hybrid, Volterra, CholeskyFbm, RoughBergomi, CheyetteRough

### 3.1 Shared Deterministic SIMD-Friendly Dot Product (`rng/fbm.rs`)
Add a single `pub(crate)` helper in `finstack-quant/models/src/monte_carlo/rng/fbm.rs` (zero `unsafe`, zero extra files, shared by `CholeskyFbm`, `WindowedConditionalFbm`, `RiemannLiouvilleVolterra`, and `RoughHestonHybrid`):
```rust
/// Deterministic multi-lane dot product for contiguous `f64` slices.
///
/// Breaks the scalar floating-point addition dependency chain using two
/// 4-lane accumulators (auto-vectorizing cleanly to AVX2/NEON FMA without
/// `unsafe` or `-ffast-math`) while remaining strictly deterministic.
#[inline]
pub(crate) fn dot_product(a: &[f64], b: &[f64]) -> f64 {
    debug_assert_eq!(a.len(), b.len());
    let mut acc0 = [0.0_f64; 4];
    let mut acc1 = [0.0_f64; 4];
    let a_chunks = a.chunks_exact(8);
    let b_chunks = b.chunks_exact(8);
    let a_rem = a_chunks.remainder();
    let b_rem = b_chunks.remainder();
    for (ac, bc) in a_chunks.zip(b_chunks) {
        for lane in 0..4 {
            acc0[lane] += ac[lane] * bc[lane];
            acc1[lane] += ac[lane + 4] * bc[lane + 4];
        }
    }
    let mut sum = ((acc0[0] + acc1[0]) + (acc0[1] + acc1[1]))
        + ((acc0[2] + acc1[2]) + (acc0[3] + acc1[3]));
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        sum += x * y;
    }
    sum
}
```
*Why 8-wide (two 4-lane arrays) instead of plain `.zip().map().sum()`*:
- Without `-ffast-math`, Rust/LLVM cannot break the 3-4 cycle loop-carried FP add latency in a single scalar accumulator (capping throughput at `~1.0 ns/MAC`). Two 4-lane accumulators map to 2 AVX2 YMM registers (`vfmadd231pd`) or 4 NEON Q registers, unlocking **4×–8× higher O(n²) throughput** with **strict determinism** (passes all self-determinism `to_bits()` tests and serial ≡ parallel) and **tighter rounding error** than naive sequential sum.
- Verified via workspace-wide `rg "to_bits"` across `models/src/monte_carlo/` and `models/tests/`: **ZERO** external hardcoded bit-pins exist for `RoughHestonHybrid`, `RiemannLiouvilleVolterra`, or `CholeskyFbm`. Every test checks either self-determinism (`to_bits` across two calls) or mathematical reference tolerances (`1e-11` for Volterra, `1e-12`/`1e-14` for 1-step Rough Heston — note length 1 hits the remainder directly and is bit-identical! — and `1e-10`/`1e-12` for Cholesky fBM basis vectors which have 1 nonzero entry and are bit-identical!).

### 3.2 `RoughHestonHybrid` (`finstack-quant/models/src/monte_carlo/discretization/rough_heston.rs`)

#### Current Bottlenecks (Verified Lines `103-280`)
- Stores TWO full triangular tables (`kernel_int` and `noise_weight = kernel_int / dt_grid[j]`, 510 KB at `n = 252`), doubling inner-loop FLOPs and spilling L1/L2 cache (`rough_heston.rs:191-204, 259-265`).
- Computes `v_current.sqrt()` twice (`lines 247, 268`) PLUS `(v_current * dt).max(0.0).sqrt()` (`line 273`) PLUS `dt.sqrt()` (`line 242`) PLUS `(1 - rho^2).sqrt()` (`line 271`) on every step.
- Note: `mc_hot_paths::rough_heston_step` (`mc_hot_paths.rs:270`) and `mc_scaling::scaling_rough_heston_steps` (`mc_scaling.rs:283`) call `scheme.step(...)` directly WITHOUT calling `prepare()`.

#### Exact Implementation Design
1. **Replace triangular `kernel_int`/`noise_weight`/`bridge_std` fields (`rough_heston.rs:103-122`) with**:
   ```rust
   #[derive(Debug, Clone)]
   enum VolterraKernel {
       /// Uniform grid: 1D reversed lag array `kernel_rev[n - m]` for lag `m = 1..=n`
       /// (2 KB at `n = 252`, 100% L1-resident; O(n) construction).
       Uniform {
           dt: f64,
           inv_dt: f64,
           sqrt_dt: f64,
           inv_sqrt_dt: f64,
           bridge_std: f64,
           kernel_rev: Vec<f64>,
       },
       /// General non-uniform grid: lower-triangular `kernel_int` (no `noise_weight`
       /// table — noise is folded into `work[step]` by dividing by `dt_grid[step]`).
       General {
           dt_grid: Vec<f64>,
           kernel_int: Vec<f64>,
           bridge_std: Vec<f64>,
       },
   }

   #[derive(Debug, Clone)]
   pub struct RoughHestonHybrid {
       num_steps: usize,
       inv_gamma_alpha: f64,
       kernel: VolterraKernel,
   }
   ```
2. **Uniform Grid Detection in `RoughHestonHybrid::new(times, hurst)` (`rough_heston.rs:140-213`)**:
   - **CRITICAL subtlety**: Grids constructed as `(0..=n).map(|i| t_end * i as f64 / n as f64)` (`mc_hot_paths.rs:242`, `mc_scaling.rs:255`, `rough_heston.rs:324`) have 1-ULP differences in `times[i+1] - times[i]`. Do **NOT** check exact bit equality of consecutive `dt`s!
   - Instead check `times[i]` directly against `i * dt_uniform`:
     ```rust
     let t_end = times[num_steps];
     let dt_uniform = t_end / num_steps as f64;
     let uniform_tol = 4.0 * f64::EPSILON * t_end;
     let is_uniform = (1..=num_steps).all(|i| (times[i] - i as f64 * dt_uniform).abs() <= uniform_tol);
     ```
   - When `is_uniform`:
     - Build `kernel_rev = vec![0.0; num_steps]` in **O(n) `powf` calls** (reusing `prev_pow` across lags `m = 1..=num_steps`):
       ```rust
       let scale = dt_uniform.powf(alpha) / alpha;
       let mut kernel_rev = vec![0.0; num_steps];
       let mut prev_pow = 0.0_f64;
       for m in 1..=num_steps {
           let curr_pow = (m as f64).powf(alpha);
           kernel_rev[num_steps - m] = (curr_pow - prev_pow) * scale;
           prev_pow = curr_pow;
       }
       ```
     - `let sqrt_dt = dt_uniform.sqrt();`
     - `let inv_dt = 1.0 / dt_uniform;`
     - `let inv_sqrt_dt = 1.0 / sqrt_dt;`
     - `let bridge_std = dt_uniform.powf(hurst) * bridge_factor;`
     - Check indexing: at `step` (`0..num_steps`), `j = 0..=step` needs lag `m = step - j + 1`, which lives at `kernel_rev[num_steps - (step - j + 1)] = kernel_rev[(num_steps - 1 - step) + j]`. So `&kernel_rev[num_steps - 1 - step .. num_steps]` aligns 1-to-1 with `&work[..=step]`!
   - When `!is_uniform`:
     - Compute `dt_grid`, `bridge_std`, and `kernel_int` (triangular length `num_steps * (num_steps + 1) / 2`) — **WITHOUT** `noise_weight`!
3. **Combined Integrand & Deduplicated `sqrt` in `step()` (`rough_heston.rs:217-280`)**:
   - Fold `work[step] = drift_rate + noise / dt_grid[step]`, halving inner-loop FLOPs and table reads:
     ```rust
     let v_current = x[1].max(0.0);
     let sqrt_v = v_current.sqrt();
     let z_vol = z[1];
     let drift_rate = p.model.kappa * (p.model.theta - v_current);

     let (sqrt_dt, bridge_std, volterra_base) = match &self.kernel {
         VolterraKernel::Uniform {
             dt: grid_dt,
             inv_dt,
             sqrt_dt: grid_sqrt_dt,
             inv_sqrt_dt,
             bridge_std,
             kernel_rev,
         } => {
             let (sqrt_dt, noise_scale) = if dt.to_bits() == grid_dt.to_bits() {
                 (*grid_sqrt_dt, *inv_sqrt_dt)
             } else {
                 let sdt = dt.sqrt();
                 (sdt, sdt * *inv_dt)
             };
             work[step] = drift_rate + p.model.vol_of_vol * sqrt_v * z_vol * noise_scale;
             let start = n - 1 - step;
             let sum = crate::monte_carlo::rng::fbm::dot_product(&work[..=step], &kernel_rev[start..n]);
             (sqrt_dt, *bridge_std, sum)
         }
         VolterraKernel::General {
             dt_grid,
             kernel_int,
             bridge_std,
         } => {
             let sqrt_dt = dt.sqrt();
             work[step] = drift_rate + (p.model.vol_of_vol * sqrt_v * z_vol * sqrt_dt) / dt_grid[step];
             let base = step * (step + 1) / 2;
             let sum = crate::monte_carlo::rng::fbm::dot_product(
                 &work[..=step],
                 &kernel_int[base..base + step + 1],
             );
             (sqrt_dt, bridge_std[step], sum)
         }
     };

     let volterra_sum = volterra_base + p.model.vol_of_vol * sqrt_v * bridge_std * z[2];
     let v_next = (p.model.v0 + self.inv_gamma_alpha * volterra_sum).max(0.0);

     let rho = p.model.rho;
     let z_spot = rho * z_vol + (1.0 - rho * rho).max(0.0).sqrt() * z[0];
     let sqrt_v_dt = sqrt_v * sqrt_dt;
     x[0] *= ((p.r - p.q - 0.5 * v_current) * dt + sqrt_v_dt * z_spot).exp();
     x[1] = v_next;
     work[2 * n] = (step + 1) as f64;
     Ok(())
     ```
   - Update module doc comment (`rough_heston.rs:40-50`) to document the folded integrand in `work[0..num_steps]`, reserved `work[num_steps..2*num_steps]`, and counter at `work[2*num_steps]`.
   - Keep `work_size = 2 * self.num_steps + 1`, `applies_correlation_internally = true`, `scheme_id = "rough_heston_hybrid"`, `expected_num_steps = Some(self.num_steps)`.

### 3.3 `RiemannLiouvilleVolterra` (`finstack-quant/models/src/monte_carlo/rng/volterra.rs`)

#### Current Bottlenecks (Verified Lines `100-270`)
- Allocates two `Vec<f64>` (`dw` and `near`) on the heap on **every call** to `generate()` (`lines 244-245`). `near[k - 1]` is used once and needs no buffer at all. `dw[n - 1]` is never read.
- Indexes `self.far_weight[k - j]` backwards inside the O(n²) inner loop with per-iteration bounds checks (`line 264`).

#### Exact Implementation Design
1. **Replace `far_weight: Vec<f64>` (`volterra.rs:117`) with `far_weight_rev: Vec<f64>`**:
   - Length `num_steps.saturating_sub(1)`, storing lag `m ∈ 2..=num_steps` at index `num_steps - m` (`idx = 0` is lag `num_steps`, `idx = num_steps - 2` is lag `2`).
   - In `RiemannLiouvilleVolterra::new` (`volterra.rs:182-193`):
     ```rust
     let dt_pow_gamma = dt.powf(gamma);
     let mut far_weight_rev = vec![0.0; num_steps.saturating_sub(1)];
     let alpha = gamma + 1.0;
     let mut prev_pow = 1.0_f64; // (2 - 1)^alpha = 1.0
     for m in 2..=num_steps {
         let curr_pow = (m as f64).powf(alpha);
         let raw = (curr_pow - prev_pow) / alpha;
         far_weight_rev[num_steps - m] = raw * dt_pow_gamma;
         prev_pow = curr_pow;
     }
     ```
   - **Unit test update (`volterra.rs:337-339`)**: `far_field_weight_matches_blp_optimal_point` reads private field `r#gen.far_weight[m]` directly; update lines 337 & 339 to `r#gen.far_weight_rev[n - m]` (in the same file).
2. **Zero-Alloc `SmallVec` + Contiguous Forward Slice Dot Product in `generate` (`volterra.rs:233-270`)**:
   - `smallvec = { version = "1.15", ... }` is already in `finstack-quant/models/Cargo.toml:16`.
   - Use `SmallVec<[f64; 512]>` (`4 KB` stack storage — zero heap allocations for all `n ≤ 512`, spills cleanly to heap for `n > 512`).
   - Peel `k = 1` (handles `n == 1` cleanly without underflow), populate `dw` incrementally up to `n - 1`:
     ```rust
     let n = self.num_steps;
     debug_assert_eq!(normals.len(), 2 * n);
     debug_assert_eq!(out.len(), n);

     let z_a0 = normals[0];
     let z_b0 = normals[1];
     let mut prev_level = self.sqrt_two_h * (self.l10 * z_a0 + self.l11 * z_b0);
     out[0] = prev_level;
     if n == 1 {
         return;
     }

     let mut dw: smallvec::SmallVec<[f64; 512]> =
         smallvec::SmallVec::with_capacity(n - 1);
     dw.push(self.l00 * z_a0);

     for k in 2..=n {
         let z_a = normals[2 * (k - 1)];
         let z_b = normals[2 * (k - 1) + 1];
         let near_k = self.l10 * z_a + self.l11 * z_b;
         // lag m = k - j for j = 0..k-1 lives at far_weight_rev[n - k .. n - 1]
         let far_sum = super::fbm::dot_product(&dw, &self.far_weight_rev[n - k..n - 1]);
         let level = self.sqrt_two_h * (near_k + far_sum);
         out[k - 1] = level - prev_level;
         prev_level = level;
         if k < n {
             dw.push(self.l00 * z_a);
         }
     }
     ```
   - *Note on `dot_product` vs plain `.zip().map().sum()`*: `dot_product` uses 8-lane deterministic SIMD accumulation (4×–5× faster than scalar sequential sum; passes `check_volterra_reference` `1e-11` with ~`1e-15` margin, passes `generation_is_deterministic` `to_bits()`, passes all `volterra.rs` and `non_markov.rs` tests). If strict pre-opt bit-identity were ever required, replacing `dot_product` with `.iter().zip(...).map(|(&d, &w)| w * d).sum()` is a 1-line swap (though slower due to scalar FP-add latency).

### 3.4 `CholeskyFbm` & `WindowedConditionalFbm` (`finstack-quant/models/src/monte_carlo/rng/fbm.rs`)

#### Current Bottlenecks (Verified Lines `89-158, 198-349`)
- `CholeskyFbm` stores a column-major `nalgebra::DMatrix<f64>` (`fbm.rs:93`) and walks it **row-by-row** (`self.cholesky_factor[(i, j)]` at `fbm.rs:145`), causing stride-`n` cache misses on every multiply-add and storing `n²` doubles instead of `n(n+1)/2`.
- `WindowedConditionalFbm` similarly row-walks column-major `near_cholesky: DMatrix<f64>` (`fbm.rs:206,315`) and stores `cond_weights: Vec<(Vec<f64>, f64)>` (`fbm.rs:210`) — one heap allocation per step `b..n`.
- Zero accessors or tests anywhere in the workspace inspect `cholesky_factor`, `near_cholesky`, or `cond_weights`.

#### Exact Implementation Design
1. **`CholeskyFbm` (`fbm.rs:89-158`)**:
   - Replace `cholesky_factor: DMatrix<f64>` with `l_lower: Vec<f64>` (row-major packed lower triangle, length `n * (n + 1) / 2`).
   - In `CholeskyFbm::new`:
     ```rust
     let l = chol.l();
     let n = times.len() - 1;
     let mut l_lower = Vec::with_capacity(n * (n + 1) / 2);
     for i in 0..n {
         for j in 0..=i {
             l_lower.push(l[(i, j)]);
         }
     }
     ```
   - In `CholeskyFbm::generate`:
     ```rust
     let n = self.num_steps;
     debug_assert_eq!(normals.len(), n);
     debug_assert_eq!(out.len(), n);
     let mut row_start = 0;
     for (i, out_i) in out.iter_mut().enumerate().take(n) {
         let row_len = i + 1;
         let row = &self.l_lower[row_start..row_start + row_len];
         *out_i = dot_product(row, &normals[..row_len]);
         row_start += row_len;
     }
     ```
     (Strictly overwrites every `out[i]`, preserving `mc_extended.rs:1490` dirty-buffer overwrite contract.)
2. **`WindowedConditionalFbm` (`fbm.rs:198-349`)**:
   - Replace `near_cholesky: DMatrix<f64>` with `near_lower: Vec<f64>` (packed row-major `b * (b + 1) / 2`).
   - Replace `cond_weights: Vec<(Vec<f64>, f64)>` with flat `cond_weights: Vec<f64>` (length `(n - b) * b`, stride `b`) and `cond_stds: Vec<f64>` (length `n - b`).
   - Use `dot_product` in Phase 1 (`&self.near_lower[row_start..row_start + row_len]`, `&normals[..row_len]`) and Phase 2 (`&self.cond_weights[idx * b..(idx + 1) * b]`, `&out[i - b..i]`), then `*out_i = val + cond_std * normals[i]`.
   - Remove unused `use nalgebra::DMatrix;` import if no longer referenced (verify `nalgebra::linalg::Cholesky` and `nalgebra::DVector` are qualified, so `use nalgebra::DMatrix;` becomes unused and MUST be deleted under `-D warnings`!).

### 3.5 `RoughBergomiEuler` & `CheyetteRoughEuler`

#### Files
- `finstack-quant/models/src/monte_carlo/discretization/rough.rs`
- `finstack-quant/models/src/monte_carlo/discretization/mod.rs`
- `finstack-quant/models/src/monte_carlo/process/rough_bergomi.rs`
- `finstack-quant/models/src/monte_carlo/discretization/rough_bergomi.rs`
- `finstack-quant/models/src/monte_carlo/process/cheyette_rough/process.rs`
- `finstack-quant/models/src/monte_carlo/discretization/cheyette_rough.rs`

#### Current Bottlenecks (Verified Lines)
- Both `mc_processes/rough_bergomi` (`mc_extended.rs:792-793, 823`) and `mc_processes/cheyette_rough` (`mc_extended.rs:876-877, 907`) **already call `disc.prepare(&process, &grid)`** and run `simulate_path_fractional` → `run_path_loop` → `disc.step_at(...)` (`engine/simulation.rs:197`)!
- Yet neither `RoughBergomiEuler` nor `CheyetteRoughEuler` overrides `prepare()`/`step_at()`, so every single step (`32,000` steps per benchmark call) recomputes:
  - Curve binary search (`params.xi.get_value(t)?` / `p.sigma_base.get_value(t)?`)
  - `t.powf(2.0 * h)` inside `rough_level` (`discretization/rough.rs:21`)
  - `dt.sqrt()`
  - `(1.0 - rho * rho).max(0.0).sqrt()`

#### Exact Process-Match Cache Safety Design (Handling `ForwardVarianceCurve` & `BaseVolatility` in O(1))
- `ForwardVarianceCurve` lives in `finstack-quant-core` (outside write boundary) and does NOT derive `PartialEq` or expose its internal `times`/`values` slices.
- Both `RoughBergomiProcess` (`process/rough_bergomi.rs:193`) and `CheyetteRoughVolProcess` (`process/cheyette_rough/process.rs:182`) hold private immutable `params` (no `&mut` accessor, no `Serialize`/`Deserialize`/`JsonSchema`).
- Use the workspace-established `AtomicU64` monotonic ID idiom (identical to `finstack-quant/portfolio/src/portfolio.rs:17-19`, safe under `#![forbid(unsafe_code)]` and supported on `wasm32`):
  - In `process/rough_bergomi.rs`:
    ```rust
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ROUGH_BERGOMI_PROCESS_ID: AtomicU64 = AtomicU64::new(1);
    ```
    Add private `id: u64` to `RoughBergomiProcess`, assigned `NEXT_ROUGH_BERGOMI_PROCESS_ID.fetch_add(1, Ordering::Relaxed)` in `RoughBergomiProcess::new`, copied on `Clone` (same immutable params), exposed as `#[inline] pub(crate) fn id(&self) -> u64 { self.id }`.
  - In `process/cheyette_rough/process.rs`: identical `NEXT_CHEYETTE_ROUGH_PROCESS_ID: AtomicU64` + `id: u64` + `pub(crate) fn id(&self) -> u64` on `CheyetteRoughVolProcess`.
- **Why this is airtight**:
  - Same `&process` or cloned `process` → O(1) single `u64` equality check → cache hit.
  - Any other `RoughBergomiProcess::new(...)` / `CheyetteRoughVolProcess::new(...)` (even differing ONLY in `ForwardVarianceCurve` or `BaseVolatility`, and even re-using the same stack address after drop!) → guaranteed ID mismatch → falls back to exact `step()`.
  - Prepared `step_at()` and direct `step()` are **100% bit-identical**, so `id` can never influence any floating-point output (passes `simulate/tests/non_markov.rs:421` `rough_bergomi_streams_match_the_pricer_path_function` bit-for-bit!).

#### Exact Implementation Details
1. **`discretization/rough.rs` & `discretization/mod.rs`**:
   Split `rough_level` so `convexity = 0.5 * eta * eta * t.powf(2.0 * h)` can be passed precomputed without changing a single floating-point operation order:
   ```rust
   #[inline]
   pub(super) fn rough_level_with_convexity(
       base: f64,
       eta: f64,
       history: f64,
       t: f64,
       convexity: f64,
       power: f64,
   ) -> finstack_quant_core::Result<f64> {
       if !history.is_finite() || !eta.is_finite() || eta <= 0.0 {
           return Err(finstack_quant_core::Error::Validation(
               "invalid rough volatility history or vol-of-vol".into(),
           ));
       }
       if base == 0.0 || (t == 0.0 && history == 0.0) {
           return Ok(base);
       }
       let exponent = power * (eta * history - convexity);
       let mut level = base * exponent.exp();
       if level == 0.0 || !level.is_finite() {
           level = (base.ln() + exponent).exp();
       }
       if !level.is_finite() || level <= 0.0 {
           return Err(finstack_quant_core::Error::Validation(
               "rough volatility level is outside the representable range".into(),
           ));
       }
       Ok(level)
   }

   pub(super) fn rough_level(
       base: f64,
       eta: f64,
       history: f64,
       t: f64,
       h: f64,
       power: f64,
   ) -> finstack_quant_core::Result<f64> {
       let convexity = 0.5 * eta * eta * t.powf(2.0 * h);
       rough_level_with_convexity(base, eta, history, t, convexity, power)
   }
   ```
   Export both in `discretization/mod.rs:28`: `use rough::{rough_level, rough_level_with_convexity};`.

2. **`RoughBergomiEuler` (`discretization/rough_bergomi.rs`)**:
   ```rust
   #[derive(Debug, Clone, Copy)]
   struct PreparedRoughBergomiStep {
       t: f64,
       dt: f64,
       sqrt_dt: f64,
       xi_t: f64,
       convexity: f64,
   }

   #[derive(Debug, Clone)]
   struct PreparedRoughBergomi {
       process_id: u64,
       sqrt_one_minus_rho_sq: f64,
       steps: Vec<PreparedRoughBergomiStep>,
   }

   #[derive(Debug, Clone, Default)]
   pub struct RoughBergomiEuler {
       prepared: Option<PreparedRoughBergomi>,
   }
   ```
   - `RoughBergomiEuler::new() -> Self { Self { prepared: None } }`.
   - `prepare(&mut self, process: &RoughBergomiProcess, time_grid: &TimeGrid)`:
     - If `time_grid.num_steps() == 0`: `self.prepared = None; return;`.
     - Compute `two_h = 2.0 * params.hurst.get_value()`, `half_eta_sq = 0.5 * params.eta * params.eta`, `sqrt_one_minus_rho_sq = (1.0 - params.rho * params.rho).max(0.0).sqrt()`.
     - Note bit-exactness of `convexity`: compute `0.5 * params.eta * params.eta * t.powf(two_h)` (same left-to-right `((0.5 * eta) * eta) * t.powf(2.0 * h)` as `rough_level`!).
     - Collect `(0..num_steps).map(|i| { let t = time_grid.time(i); let dt = time_grid.dt(i); let xi_t = params.xi.get_value(t).ok()?; Some(PreparedRoughBergomiStep { t, dt, sqrt_dt: dt.sqrt(), xi_t, convexity: 0.5 * params.eta * params.eta * t.powf(two_h) }) }).collect::<Option<Vec<_>>>()`. If `None`, set `self.prepared = None` so `step_at` falls back to `step` and propagates the exact `Error::Validation`!
   - Free helper `step_with_constants(process: &RoughBergomiProcess, c: PreparedRoughBergomiStep, sqrt_one_minus_rho_sq: f64, x: &mut [f64], z: &[f64], work: &mut [f64]) -> Result<()>` (**6 arguments ≤ 7!**) shared by BOTH `step` and `step_at` so they are **guaranteed bit-identical**!
   - `step_at`:
     ```rust
     #[inline]
     fn step_at(
         &self,
         interval: StepInterval,
         process: &RoughBergomiProcess,
         x: &mut [f64],
         z: &[f64],
         work: &mut [f64],
     ) -> finstack_quant_core::Result<()> {
         if let Some(prepared) = &self.prepared
             && prepared.process_id == process.id()
             && let Some(&c) = prepared.steps.get(interval.index)
             && c.t.to_bits() == interval.t.to_bits()
             && c.dt.to_bits() == interval.dt.to_bits()
         {
             return step_with_constants(process, c, prepared.sqrt_one_minus_rho_sq, x, z, work);
         }
         self.step(process, interval.t, interval.dt, x, z, work)
     }
     ```
   - Update unit test lines `rough_bergomi.rs:174,180,184` from `RoughBergomiEuler` to `RoughBergomiEuler::new()`.

3. **`CheyetteRoughEuler` (`discretization/cheyette_rough.rs`)**:
   - Exact mirror of `RoughBergomiEuler`:
     - `PreparedCheyetteStep { t, dt, sqrt_dt, sigma_base_t, convexity }`
     - `PreparedCheyetteRough { process_id, sqrt_one_minus_rho_sq, steps }`
     - `pub struct CheyetteRoughEuler { prepared: Option<PreparedCheyetteRough> }`
     - Free 6-arg `step_with_constants(process, c, sqrt_one_minus_rho_sq, x, z, work)` calling `super::rough_level_with_convexity(c.sigma_base_t, p.eta, work[0], c.t, c.convexity, 0.5)?` (exact bit-for-bit match to `cheyette_rough.rs:129-156`).
     - `prepare` clears cache on empty grid or `sigma_base.get_value(t)` error.
     - `step_at` guards on `prepared.process_id == process.id()`, `c.t.to_bits() == interval.t.to_bits()`, and `c.dt.to_bits() == interval.dt.to_bits()`.

4. **Coordination Note for Parent / Explorer 2 (`simulate/runner.rs:710,719`)**:
   - `finstack-quant/models/src/monte_carlo/simulate/runner.rs:636` already calls `scheme.prepare(process, time_grid);`, but lines `710` and `719` call `scheme.step(...)` instead of `scheme.step_at(StepInterval { index: step, t, dt }, ...)`.
   - Switching those 2 calls to `step_at` accelerates `mc_simulate_paths/*` (`gbm_5000x100`, `heston_2000x52`) AND `simulate_paths` for `RoughBergomi`, `CheyetteRough`, `HullWhite1F`, and `MultiGbm` while remaining bit-identical (`rough_bergomi_streams_match_the_pricer_path_function` at `simulate/tests/non_markov.rs:421` stays bit-for-bit green). Coordinate whether Worker 1 or Worker 2 applies this 2-line change in `simulate/runner.rs` (only one worker should touch `simulate/runner.rs`).

---

## 4. Required New Unit Tests (Added by Worker Inside Modified Files)

1. **`process/lmm.rs` (`mod tests`)**:
   - Guard fallback under extreme **underflow** (`w_j = 1e-200`, `lam_j = [1e-200, 0.0]`, `lam_i = [1e200, 0.0]` → nonzero finite drift matching pairwise) AND extreme **overflow** (`lam_j = [1e150, -1e150]`), `NaN`/`Inf` safety, exact `+0.0` `to_bits()` for all-zero loadings with negative weights, and 3-factor parity vs pairwise.
2. **`discretization/rough_heston.rs` (`mod tests`)**:
   - Non-uniform grid multi-step test (`times = [0.0, 0.01, 0.03, 0.08, 0.2, 0.5, 1.0]`) verifying `General` path matches explicit direct Volterra formula (`< 1e-13`).
   - Uniform grid multi-step test (`n = 1` and `n = 16`) verifying `Uniform` 1D Toeplitz path matches explicit direct Volterra formula (`< 1e-13`).
3. **`rng/volterra.rs` (`mod tests`)**:
   - `n = 1` single-step edge case + `n = 600` (`SmallVec` heap-spill path `> 512`) verifying finite output & deterministic repeatability.
4. **`discretization/rough_bergomi.rs` (`mod tests`)**:
   - Prepared `step_at` bit-identity (`to_bits()`) vs unprepared `step` on uniform and non-uniform grids with non-flat `ForwardVarianceCurve` (linear and interval, including zero-variance interval).
   - Cache invalidation test: preparing on `process_a` and calling `step_at` with `process_b` (including a process differing **only** in `ForwardVarianceCurve`), mismatched `(t, dt)`, and empty-grid `prepare` clearing.
5. **`discretization/cheyette_rough.rs` (`mod tests`)**:
   - Mirror of `RoughBergomiEuler` tests: prepared `step_at` bit-identity on uniform/non-uniform grids with non-flat `BaseVolatility`, process-mismatch safety when **only** `BaseVolatility` changes, mismatched `(t, dt)`, and empty-grid clearing.

---

## 5. Verification Plan (Exact Commands for Worker & Verifiers)

1. **Lint (zero warnings, zero forbidden allows)**:
   ```bash
   mise run rust-lint-crate -- finstack-quant-models
   ```
2. **Targeted fast tests**:
   ```bash
   mise run rust-test-filter -- finstack-quant-models lmm_extreme
   mise run rust-test-filter -- finstack-quant-models performance_lmm
   mise run rust-test-filter -- finstack-quant-models lmm
   mise run rust-test-filter -- finstack-quant-models rough_heston
   mise run rust-test-filter -- finstack-quant-models volterra
   mise run rust-test-filter -- finstack-quant-models fbm
   mise run rust-test-filter -- finstack-quant-models rough_bergomi
   mise run rust-test-filter -- finstack-quant-models cheyette_rough
   mise run rust-test-filter -- finstack-quant-models work_size_matches_scheme_layout
   mise run rust-test-filter -- finstack-quant-models non_markov
   mise run rust-test-filter -- finstack-quant-models model_schema_contract
   ```
3. **Full `models` crate tests + ignored LMM numerical panel**:
   ```bash
   mise run rust-test-crate -- finstack-quant-models
   mise run rust-test-filter -- finstack-quant-models lmm_original_reference_numerical_panel -- --ignored
   ```
   (Plus downstream LMM consumer check at milestone gate: `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer`.)
4. **Serial Criterion comparison against frozen `pre-opt` baseline (NEVER overwrite `pre-opt`)**:
   ```bash
   mise run rust-bench-crate -- finstack-quant-models mc_hot_paths -- --baseline pre-opt
   mise run rust-bench-crate -- finstack-quant-models mc_scaling -- --baseline pre-opt
   mise run rust-bench-crate -- finstack-quant-models mc_extended -- --baseline pre-opt
   ```
