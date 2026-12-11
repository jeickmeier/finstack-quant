# Adversarial Challenger 1 Handoff (`m1_gen2_iter1_challenger_1`)

- **Verdict**: **`REJECT`**
- **Scope**: Adversarial numerical, edge-case, cache-safety & determinism challenge for M1 Gen2 Iter1 (Features #9–#13, `finstack-quant/models/src/monte_carlo/**`).
- **Repository Integrity**: Zero repository files modified (`git status --short | wc -l == 65` unchanged before/after); isolated temp probe directory `/tmp/teamwork_probe.lGDJnA` removed (`NO_TEMP_PROBES`).

---

## Blocking Findings (3 Concrete, Empirically Reproduced Defects in M1 Code)

### Finding 1 [HIGH / BLOCKER]: `ExactMultiGbm::step_at` silently serves stale cached drifts/vols across different processes (NEW in M1 Feature #13)
- **Location**: [`finstack-quant/models/src/monte_carlo/discretization/exact.rs`](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/discretization/exact.rs#L138-L146) and [`ExactMultiGbm::step_at`](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/discretization/exact.rs#L250-L319)
- **Defect**: `PreparedMultiGbm` stores only `(dim, intervals, drift_terms, vol_sqrt_dts)` and `step_at` checks only `prep.dim == process.dim()` plus `(t_bits, dt_bits)`. There is **no process-identity or parameter-fingerprint check**. Every other M1 prepared discretization (`ExactHullWhite1F`, `QeHeston`, `QeCir`, `ExactSchwartzSmith`, `CreditLineDiscretization`, `RoughBergomiEuler`, `CheyetteRoughEuler`) checks process identity or parameter bits, and `test_exact_multi_gbm_prepared_step_at_and_fallback` omitted testing a changed process.
- **Empirical Reproduction**:
  1. Prepare `ExactMultiGbm` on a 2D `MultiGbmProcess` with `(r=0.02, q=0.0, sigma=0.10)` on `TimeGrid::uniform(1.0, 4)`, then call `step_at(iv, &p_high, &mut x, &[1.5, -1.2], &mut [])` with `(r=0.15, q=0.0, sigma=0.80)`:
     - `step_at` returned `[108.19338048058643, 94.53027806520595]` (stale `sigma=0.10`!)
     - Direct `step` returned `[174.63012853407292, 59.30361029297179]`
     - **Silent error**: `$66.44` / `$35.23` on a `$100` spot in a single step.
  2. Cross-type pollution: prepare `ExactMultiGbm` on a 1D `MultiGbmProcess` (`sigma=0.05`), then call `Discretization::<GbmProcess>::step_at` with `GbmProcess` (`sigma=0.60`):
     - `step_at` returned `[102.7560452286836]` vs direct `[135.6625003006224]`.
- **Recommended Fix**:
  - Add a monotonic `AtomicU64` `id` field (from a shared counter so IDs are unique even across types) to `MultiGbmProcess` and `GbmProcess` (refreshing `id` in `GbmProcess::with_drift_schedule`).
  - Add a strictly backward-compatible defaulted method on `ProportionalDiffusion` (e.g., `fn cache_id(&self) -> Option<u64> { None }`), returning `Some(self.id)` on `MultiGbmProcess` and `GbmProcess`.
  - Store `process_id: u64` in `PreparedMultiGbm` (skipping caching if `process.cache_id()` is `None`, so external custom `ProportionalDiffusion` types safely fall back to `step`) and check `prep.process_id == id` in `step_at` and `work_size`.
  - Add regression tests covering both same-dim `MultiGbmProcess` swap and cross-type `MultiGbmProcess` → `GbmProcess` swap.
  - *(Note: pre-existing `ExactGbm::step_at` in the same file has the identical missing process-identity check — verified `105.26` vs `140.32` when stepping a prepared `ExactGbm` on a second `GbmProcess`. Storing `process_id` on `ExactGbm` at the same time closes both cleanly.)*

### Finding 2 [HIGH / BLOCKER]: `QeHeston::with_integrated_variance` mutates `int_var_method` without invalidating the prepared cache (M1 Feature #13)
- **Location**: [`QeHeston::with_integrated_variance`](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs#L165-L168) and [`QeHeston::step_at`](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs#L401-L433)
- **Defect**: M1 expanded `QeHestonStepConstants` to cache `c0`, `c1`, `c2`, `a_times_sigma` (which all depend on `self.int_var_method`) and added `prepared_process_id`, but `with_integrated_variance(mut self, method)` updates `self.int_var_method` without clearing `self.prepared_process_id` and `self.prepared_steps`. Additionally, `qe_heston.rs` has **zero** unit tests for prepared `step_at` or cache invalidation.
- **Empirical Reproduction**:
  - `HestonProcessParams::new(0.05, 0.0, 8.0, 0.04, 0.6, -0.7, 0.12)`, `TimeGrid::uniform(1.0, 2)`:
  - Call `qe.prepare(&proc, &grid)` (`Trapezoidal`), then `let qe2 = qe.with_integrated_variance(IntegratedVarianceMethod::MeanReversionAdjusted);`, then `qe2.step_at(iv, &proc, &mut [100.0, 0.12], &[0.8, -0.5], &mut [])`:
    - `qe2.step_at` returned spot `120.61997004090348` (stale `Trapezoidal`!)
    - Fresh `QeHeston::exact_variance().step(...)` returned spot `115.02591686543482`
    - **Silent error**: `$5.594` on a `$100` spot in a single step.
- **Recommended Fix**:
  - Clear `self.prepared_process_id = None; self.prepared_steps.clear();` inside `QeHeston::with_integrated_variance`.
  - Add unit tests in `qe_heston.rs` verifying prepared `step_at` bit-identity, `HestonProcess` swap, `with_drift_schedule` invalidation, `with_integrated_variance` invalidation, mismatched interval fallback, and empty-grid cache clearing.

### Finding 3 [HIGH]: `pricer/lsq.rs` asymmetric column-order overflow on extreme columns `j > 0` AND `k == 0` non-finite `y` contract bypass (NEW in M1 Feature #13)
- **Location**: [`solve_least_squares_with_scratch`](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/pricer/lsq.rs#L222-L231) and [`pricer/lsq.rs` QR loop](file:///home/antigravity/jeickmeier/finstack-quant/finstack-quant/models/src/monte_carlo/pricer/lsq.rs#L247-L305)
- **Defect 3a (Column-order asymmetric overflow)**: `solve_least_squares_with_scratch` defers scanning `x_max` and calling `rescale_power_of_two` until column `j` itself fails `fast_ok`. When column `0` is O(1) (`fast_ok == true`) and a later column `j > 0` has extreme magnitude (`1e308` at `n = 3`, or `1e307` at `n = 400`), reflection `H_0` is applied to column `j` *before* `X` is rescaled, overflowing `dot = c0[0] + dot_product(tail, c_tail)` to `+Inf` and causing a spurious `Err` — whereas the identical matrix with swapped columns rescales at `j = 0` and succeeds with full accuracy.
  - **Empirical Reproduction**:
    - `n = 3, k = 2`, `y = [1e308, 1e308, 1.5e308]`:
      - `col 0 = [1e308, 1e308, 1.5e308], col 1 = [1.0, 1.0, 1.0]` → `Ok([1.0, 1.2246e-16])`
      - `col 0 = [1.0, 1.0, 1.0], col 1 = [1e308, 1e308, 1.5e308]` → `Err(Internal("LSMC regression SVD solve failed for the design matrix"))`
    - `n = 400, k = 2`, `v_i = 1e307 * (1 + 1e-4 * i)`, `y_i = v_i`:
      - `col 0 = v, col 1 = 1.0` → `Ok([1.0, 1.2246e-16])`
      - `col 0 = 1.0, col 1 = v` → `Err(Internal("LSMC regression SVD solve failed for the design matrix"))`
- **Defect 3b (`k == 0` skips non-finite `y` check)**: Line 222 returns `Ok(Vec::new())` before validating `y` for finiteness, contradicting the public `# Errors` contract on `solve_least_squares` ("Returns an error if ... any entry is non-finite").
  - **Empirical Reproduction**: `solve_least_squares(&[], &[1.0, 2.0, f64::NAN], 3, 0)` and `solve_least_squares(&[], &[1.0, 2.0, f64::INFINITY], 3, 0)` both return `Ok([])`.
- **Recommended Fix**:
  - Validate `y` finiteness before `if k == 0 { return Ok(Vec::new()); }`.
  - Track `x_max` (or check finiteness + max abs) during the existing row-to-column transpose loop (`lines 247-251`, zero extra memory reads!) and rescale `cols_buf` once before the QR loop whenever `!x_max.is_finite()` (return `Err`) or `needs_extreme_rescale(x_max)`. This makes extreme-scale handling column-order invariant with negligible hot-path cost.

---

## Non-Blocking / Pre-Existing Observations

1. **`QeHeston::prepare` vs `QeHeston::step` endpoint rounding (pre-existing on HEAD)**: `prepare` (`qe_heston.rs:430`) passes `end = grid.time(i + 1)` to `log_drift_increment(t, end)`, whereas `step` (`qe_heston.rs:397`) passes `end = t + dt`. On ~6.16% of random positive `(t, t_next)` pairs (e.g. `t = 0.381887309488307, t_next = 0.8920253619671504`), `t + (t_next - t) != t_next` by 1 ULP, which can create a 1-ULP bit difference between prepared `step_at` and direct `step`. Changing `prepare` to pass `t + dt` (matching `ExactGbm::prepare`) would guarantee exact bit-identity on all grids.
2. **`LmmProcess::aligned_step_regime` when all forwards are dead (preserves pre-existing `step_is_aligned` semantics)**: When `t >= T_{n-1}` (`first_alive == num_forwards`) and `vol_times` is empty/exhausted, `aligned_step_regime(t, f64::NAN)` and `aligned_step_regime(t, -1.0)` return `Some((n, 0))` and `LmmPredictorCorrector::step` returns `Ok(())`. Not a regression from HEAD, just noting boundary behavior.
3. **`RoughHestonHybrid::new` uniform-grid tolerance (`4.0 * f64::EPSILON * t_end`)**: Scales with `t_end` rather than `dt_uniform`. At `n = 1600`, relative `dt` tolerance is `~1.4e-12` (benign for `O(n²)` grids; empirically verified `rel_err <= 1.6e-13` at `n = 513` and `3*eps` / `5*eps` perturbations).

---

## Areas Challenged & Verified Clean

| Area | Probes & Tests Executed | Result |
|---|---|---|
| **Feature #9: LMM (`process/lmm.rs`, `lmm_predictor_corrector.rs`)** | `n = 1000` proportional drift at `1e-90.next_down()`, `1e-90`, `1e-89`, `1e89`, `1e90`, `1e90.next_up()` (2F & 3F); `denom ≈ ±1e-15`, `±0.0`, `NaN`; signed-zero `+0.0` bits with `0.0` and `-0.0` loadings; `mise run rust-test-filter` `lmm` (26/26) | **PASS** (`rel_err <= 1.8e-14`, 0 mismatches) |
| **Feature #13: `Money` / `Payoff::value_amount` (`payoff/state_check.rs`, all 11 built-in payoffs)** | Mathematical proof against `core/src/decimal.rs` (`shortest_parts` ≤ 17 sig digits, `Decimal::MAX_SCALE = 28`, Clinger + exact parse); ~320,000 boundary + random float sweep around `1e-12`, `1e28`, `1e-6`, `2^53`, `1e16`, `1e22`, `±0.0`; built-in payoff parity across all payoffs; `state_check` (1/1) | **PASS** (0 bit diffs across all ~320k floats and payoffs) |
| **Feature #13: `PhiloxRng` (`rng/philox.rs`)** | 8 interleaving patterns × 1,000 steps (all `idx ∈ {0..=4}`, empty slices, odd/even normal slices, continuous-barrier normal+u01) vs independent Random123 Philox 4x32-10 reference; `philox` (12/12) | **PASS** (0 bit diffs) |
| **Feature #13: Prepared Discretizations (other 6 of 8)** | `ExactHullWhite1F`, `QeCir` (`CirProcess` + `CirPlusPlusProcess`), `ExactSchwartzSmith` (all 6 params individually mutated), `CreditLineDiscretization` (`time_offset` change + empty `work` rejection when correlated), `RoughBergomiEuler`, `CheyetteRoughEuler`; `exact_hw1f` (11/11), `qe_` (43/43), `schwartz_smith` (14/14), `credit_line` (23/23), `rough_bergomi` (24/24), `cheyette_rough` (34/34) | **PASS** (bit-identical & cleanly invalidated) |
| **Feature #13: `pricer/lsq.rs` (normal, ill-conditioned, uniform extreme/subnormal)** | Uniform scales `5e-324..1e305`, `cond = 1e12` (`k = 4, 6, 7`, `scale = 1e-305..1e300`), rank-deficient subnormal `1e-315` vs `2^1024`-scaled exact SVD (`err = 2.4e-15`), all 12 positions × `{NaN, +Inf, -Inf}`, square `n == k` (`k = 1, 6, 7`); `lsq` (7/7) | **PASS** (except Findings 3a & 3b above) |
| **Feature #13: LSMC Antithetic `< 350.0` Guard & Workspace Reuse** | Analytical overflow/underflow proof (`350 + 350 = 700 < 708.39`); empirical serial==parallel bit-identity at `vol = 0.25, 25.0, 100.0`; `lsmc` (35/35) | **PASS** |
| **Feature #13: `RoughHestonHybrid`, `RiemannLiouvilleVolterra`, `fbm::dot_product`** | `RoughHestonHybrid` at `n = 1, 100 (0/3/5 eps), 513` vs direct Volterra (`rel_err <= 1.6e-13`); `Volterra` at `n = 1, 2, 512, 513` & `H ∈ {0.1, 0.12, 0.499999, 0.5, 0.500001}` (`max_abs_err <= 1.9e-15`); `rough_heston` (53/53), `volterra` (14/14), `fbm` (17/17) | **PASS** |
| **Feature #10/#11/#13: CRN Finite Diff & Streaming LRM** | Multi-chunk (`num_paths = 1024, chunk_size = 64`, 16 chunks) LRM serial==parallel bit-identity; `finite_diff` (15/15), `path_dependent` (33/33) | **PASS** |

---

## Unchallenged Areas

- **Ignored `--slow` MC convergence tests** (e.g. `rbergomi_spot_is_a_martingale`, `stochastic_increment_sum_has_zero_mean`, `mc_atm_price_matches_fourier_pricer`) were not run to stay fast and avoid noisy long-running suites.
- **WASM (`wasm32`) and Python PyO3 binding layers** (`finstack-quant-wasm`, `finstack-quant-py`) were not rebuilt or executed (all M1 code edits live inside `finstack-quant/models/src/monte_carlo/**`; non-`wasm32` Rayon path was tested, `#[cfg(target_arch = "wasm32")]` branches were audited by inspection only).
- **Criterion benchmark timings / JSON regression audits** were outside Challenger 1's assigned scope (owned by Challenger 2 / Verifier).
