# Reviewer 2 Handoff — Milestone M1 (Recovery Gen 2, Iteration 1)

- **Reviewer**: `m1_gen2_iter1_reviewer_2` (Secondary Wave Verifier — Deep Code, API, Invariant & Bit-Pin Review)
- **Parent Sub-Orchestrator**: `150348c5ee6d22d1f95237607ef88f98`
- **Timestamp (UTC)**: `2026-12-07T06:20:30Z`
- **Repo Write Audit**: **UNTOUCHED** — `git diff --stat` before and after review is identical (`58 files changed, 5295 insertions(+), 1235 deletions(-)`, strictly 52 files under `finstack-quant/models/src/monte_carlo/**`, 0 files under `src/` outside `monte_carlo/`).
- **Explicit Verdict**: **`REQUEST_CHANGES`**

---

## Executive Verdict Summary

Line-by-line audit of all **52 modified files** across Features #9–#13 plus full execution of all **7 mandatory bit-pin/domain test filters** (`103/103 PASS`), **10 supplementary feature filters** (`98/98 PASS`), and all **4 repository hygiene checkers** (`PASS`) shows exceptionally high engineering quality across Features #9, #10, #12, #13, and `pricer/lsq.rs`.

However, deep code review uncovered **1 blocking defect** — a concrete, reproducible **public-API runtime panic regression** introduced in Feature #11 (`finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs:562`):

### Blocking Finding (Must Fix)

1. **`pricer/lsmc/engine.rs:559-563` — Unconditional `design.chunks_exact(k)` panic when `BasisFunctions::num_basis() == 0` (Public-API Panic Regression)**
   - **Location**: `finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs:488, 549-563`
   - **Root Cause**:
     - `BasisFunctions` is one of the 15 public traits, and `LsmcEngine::{fit_exercise_policy, price, price_unbiased, price_with_diagnostics}` are public entry points accepting any caller-supplied `B: BasisFunctions + ?Sized`.
     - `train_exercise_policy` computes `let k = basis.num_basis();` (L488) without guarding `k == 0`, then invokes `solve_least_squares_with_scratch(&design, &regression_y, itm_count, k, &mut lsq_scratch)` (L549), which explicitly **accepts** `k == 0` and returns `Ok(Vec::new())` (`pricer/lsq.rs:222`).
     - Immediately afterward at L562:
       ```rust
       for ((&i, &immediate), basis_row) in regression_indices
           .iter()
           .zip(&regression_immediate)
           .zip(design.chunks_exact(k))
       ```
       Calling `design.chunks_exact(0)` **panics unconditionally** (`chunk size must be non-zero`) whenever a custom `BasisFunctions` returns `num_basis() == 0` and `itm_count > 10`.
     - **Regression vs pre-M1**: Before M1, the update loop iterated `for &i in &regression_indices { ... for k in 0..coeffs.len() { ... } }`, which completed cleanly with `continuation = 0.0` and never panicked. Note that `pricer/lsq.rs:222` guarded `k == 0` before its own `design.chunks_exact(k)` (L248), whereas `pricer/lsmc/engine.rs:562` omitted that guard.
   - **Required Fix** (zero hot-path cost; preserves pre-M1 behavior):
     - Handle `k == 0` cleanly before `design.chunks_exact(k)` (e.g., `if k == 0 { for (&i, &immediate) in regression_indices.iter().zip(&regression_immediate) { if immediate > 0.0 { cashflows[i] = immediate; exercise_steps[i] = exercise_step; exercised_paths += 1; } } } else { ... }`), OR explicitly reject `k == 0` with `Error::Validation` at the start of `train_exercise_policy` (preserving pre-M1 non-panicking behavior via the `if k == 0` branch is strictly backward-compatible with `lsq.rs`'s `k == 0` contract and avoids breaking any custom basis).
     - Add a compact unit test in `pricer/lsmc/tests.rs` (or `engine.rs`) exercising a zero-basis `BasisFunctions` implementation to pin non-panicking behavior.

### Non-Blocking Observations (Optional Polish — Not Blocking)

1. **`traits.rs:374` (`PathState::set_indexed_spots`)**: Calling `set_indexed_spots(&[])` eagerly allocates `Box<PathStateExtras>` via `self.extras_mut()` even for an empty slice (Explorer 3's spec included `if values.is_empty() { return; }`). Currently only called from `MultiGbmProcess::populate_path_state` (`dim >= 1`), so it cannot trigger today, but adding the 3-line early return makes the helper strictly zero-alloc on empty slices.
2. **`discretization/exact.rs:653` (`ExactMultiGbm` test & generic cache note)**:
   - Generic `ExactMultiGbm<P: StochasticProcess + ProportionalDiffusion>` matches pre-existing `ExactGbm` in keying `step_at` on `(dim, index, t.to_bits(), dt.to_bits())` rather than a process ID (since `StochasticProcess` has no instance-ID method and `McEngine::prepare_run` prepares a private clone per run). Its `prepare()` properly clears `self.prepared = None` on empty grid / error / non-finite probe, and `step()` safely allocates fallback workspace when `work.len() < 5 * dim`. Adding a 3-line empty-grid `prepare` assertion to `test_exact_multi_gbm_prepared_step_at_and_fallback` would match the other 6 prepared-scheme tests.

---

## Detailed Per-Feature Line-by-Line Review

### Feature #9 — LMM Drift & Predictor-Corrector (**PASS**)
Files audited: `process/lmm.rs`, `discretization/lmm_predictor_corrector.rs`
- **Overflow / underflow guard (`process/lmm.rs:49-60`)**: `MIN_SAFE_CONTRACTION_MAG = 1e-90`, `MAX_SAFE_CONTRACTION_MAG = 1e90`; `is_safe_contraction_magnitude(v)` returns `true` iff `v == 0.0` or `|v| ∈ [1e-90, 1e90]`, cleanly rejecting `NaN`, `±∞`, and subnormals into `#[cold] #[inline(never)] compute_drift_rates_pairwise`. Mathematical bounds hold: `|w_j λ_{j,k}| ≤ 1e180`, `|λ_{i,k} tail_k| ≤ n·1e270 ≪ f64::MAX`, and nonzero products `≥ 1e-180 ≫ f64::MIN_POSITIVE`.
- **`NaN`-denominator parity (`process/lmm.rs:406, 431, 470, 499`)**: All 4 denominator guards use `denom.is_nan() || denom.abs() >= 1e-15`, matching pairwise's `if denom.abs() < 1e-15 { continue; }` (which does NOT skip `NaN` denominators) and routing `NaN`/`Inf` forwards cleanly into pairwise fallback. Covered by nonzero-loading `NaN`/`Inf` unit test assertions (`process/lmm.rs:918-952`).
- **Signed-zero preservation (`process/lmm.rs:422, 447, 490, 519`)**: Uses `0.0 - (l0 * tail0 + ...)` across both 2-factor and 3-factor peeled loops, guaranteeing `+0.0` (`0x0000_0000_0000_0000`) in IEEE-754 round-to-nearest-even even when products yield `-0.0`.
- **`aligned_step_regime` NaN safety (`process/lmm.rs:287-313`)**: Uses `!slice.get(idx).is_none_or(|&knot| knot >= end - tolerance)` matching original `step_is_aligned` identically under `NaN` `t` or `dt`; `step_is_aligned` (`#[cfg(test)]`) delegates to it.
- **`LmmPredictorCorrector` (`discretization/lmm_predictor_corrector.rs`)**:
  - `work_size = 3 * n` preserved (`work_size` contract intact).
  - Early exit `first >= n` and terminal-only fast path `first + 1 == n` are mathematically exact.
  - `m_curr[i]` safely reused for `(0.5 * m_c - half_lam_sq) * dt + stoch`; absorbed-predictor rule (`if predicted[i] + d_i > 0.0 { m_pred[i] } else { 0.0 }`) and absorbed-input rule (`x_disp <= 0.0 => predicted[i] = x[i]`, skipped in final loop) preserved verbatim.
  - Terminal forward `x[last] = predicted[last]` is bit-identical and eliminates redundant `.exp()`.
  - Pre-existing `#[allow(clippy::needless_range_loop)]` cleanly removed.

### Feature #10 — Rough Volatility & Fractional Brownian Motion (**PASS**)
Files audited: `rng/{fbm,volterra}.rs`, `discretization/{rough,mod,rough_heston,rough_bergomi,cheyette_rough}.rs`, `process/{rough_bergomi,cheyette_rough/process}.rs`
- **`dot_product` (`rng/fbm.rs:41-61`)**: Pure safe Rust (zero `unsafe`), fixed 2×4-lane reduction tree + remainder loop, strictly deterministic, auto-vectorizes cleanly.
- **`CholeskyFbm` & `WindowedConditionalFbm` (`rng/fbm.rs`)**: Packed row-major lower-triangular `l_lower` (`n(n+1)/2`) and flat `near_lower` + `cond_weights` + `cond_stds`; all slice bounds verified exact; unused `nalgebra::DMatrix` import cleanly removed.
- **`RiemannLiouvilleVolterra` (`rng/volterra.rs`)**: `far_weight_rev` length `n.saturating_sub(1)` with lag `m ∈ 2..=n` at `n - m`; `k = 1` peeled (`n == 1` safe without underflow); for `k ∈ 2..=n`, slice `far_weight_rev[n - k .. n - 1]` has exact length `k - 1 == dw.len()` matching lag `m = k - j`; `SmallVec<[f64; 512]>` stack scratch spills cleanly (`n = 600` tested).
- **`RoughHestonHybrid` (`discretization/rough_heston.rs`)**:
  - `VolterraKernel::Uniform` detection `(times[i] - i * dt_uniform).abs() <= 4 * EPS * t_end` properly handles 1-ULP grid jitter; `kernel_rev[num_steps - m]` aligns 1-to-1 with `&work[..=step]` via `&kernel_rev[n - 1 - step .. n]`; falls back to `sdt * inv_dt` when step `dt` differs from `grid_dt` by 1 ULP.
  - `VolterraKernel::General` folds `/ dt_grid[step]` into `work[step]` and eliminates the duplicate `noise_weight` triangular table.
  - `work_size = 2 * self.num_steps + 1` and step counter at `work[2 * n] = (step + 1) as f64` preserved verbatim; `work[n..2*n]` remains caller-zeroed finite `0.0`.
- **`RoughBergomiEuler` & `CheyetteRoughEuler` (`discretization/{rough,mod,rough_bergomi,cheyette_rough}.rs`, `process/{rough_bergomi,cheyette_rough/process}.rs`)**:
  - Shared `rough_level_with_convexity` preserves exact operation order `0.5 * eta * eta * t.powf(2.0 * h)` and underflow/overflow log-space fallback.
  - Monotonic `AtomicU64` process IDs (`NEXT_ROUGH_BERGOMI_PROCESS_ID`, `NEXT_CHEYETTE_ROUGH_PROCESS_ID`) initialized at `1`, assigned via `fetch_add(1, Ordering::Relaxed)` in `new`, preserved on `Clone` (immutable params).
  - `step_at` guards on `process_id == process.id()`, `steps.get(interval.index)`, `c.t.to_bits() == interval.t.to_bits()`, and `c.dt.to_bits() == interval.dt.to_bits()`, sharing `step_with_constants` (6 args ≤ 7) with `step()` for guaranteed bit-identity. Empty grid and curve lookup errors clear `self.prepared = None`.

### Feature #11 — Shared SVD LSQ & LSMC Engine (**REQUEST_CHANGES — 1 Blocking Defect**)
Files audited: `pricer/lsq.rs`, `pricer/lsmc/{engine,pricer}.rs`
- **`pricer/lsq.rs` (PASS)**:
  - Exact IEEE-754 power-of-2 constants `POW2_512` (`2^512`) and `POW2_NEG_512` (`2^-512`) perform zero-mantissa-rounding cold-path normalization (`needs_extreme_rescale` outside `[1e-150, 1e150]`, 2-step `2^±1024` outside `[1e-280, 1e280]`).
  - Unscaling sign verified algebraically: `beta_orig = beta_scaled * (2^512)^((x_pow512 + r_pow512) - (y_pow512 + c1_pow512))`, applied step-by-step in `apply_pow512_scale` and followed by finiteness check (`out.iter().all(|v| v.is_finite())`).
  - Original relative singular-value cutoff `sigma_max * f64::EPSILON * n.max(k) as f64` preserved in both `solve_small_r_svd!` (`SMatrix<f64, K, K>`, `K ∈ 1..=6`) and `solve_dynamic_r_svd` (`DMatrix`, `k > 6`).
  - `n < k` exact `Error::Internal` contract, dimension-mismatch `Error::Validation`, `k == 0 -> Ok(Vec::new())` (guarded before `chunks_exact`), non-finite `X`/`y` rejection, and `1e300`/`1e160`/`1e-160`/`1e-315`/mixed-scale/`1×1` subnormal accuracy (`< 1e-12`) all verified sound.
- **`pricer/lsmc/pricer.rs` (PASS)**:
  - `prepare_gbm_steps` mirrors `ExactGbm::prepare` including `drift_schedule` support.
  - `fill_gbm_row` and `fill_gbm_antithetic_pair` (4 args each) batch `fill_std_normals` into `[0.0; 64]` preserving exact Box-Muller draw order; antithetic `exp` reuse safely guarded by `step.drift.abs() < 350.0 && shock.abs() < 350.0`.
- **`pricer/lsmc/engine.rs` (FAIL — Blocking Finding #1)**:
  - `step_dfs` LUT (`step_dfs[num_steps] = (-discount_rate * time_to_maturity).exp()`), single-pass `design` + `regression_immediate` + conditional `regression_spots`, in-place `cashflows` discounting, and skipping `OnlineStats` when `!exercise_dates.contains(&0)` are all sound.
  - **DEFECT at L562**: `design.chunks_exact(k)` panics when `basis.num_basis() == 0` and `itm_count > 10` (see Blocking Finding #1 above).

### Feature #12 — `QeHeston`, `QeCir`, `ExactHullWhite1F` (**PASS**)
Files audited: `discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`, `process/{heston,ou}.rs`
- **`QeStepConstants` & `QeRegime` (`discretization/qe_common.rs`)**:
  - Limit behaviors verified: `kappa == 0.0` sets `integrated_decay = dt`, `immigration = 0.0`; tiny `kappa` uses `-(-kappa_dt).exp_m1()`; tiny `sigma` preserves `sqrt_a_per_sigma` and `sqrt_a = sigma * sqrt_a_per_sigma` without underflowing `sqrt_a` when `a` underflows.
  - `QeRegime::sample_and_leverage` checks `!z.is_finite()` first, computes `value` and validates `!value.is_finite()` **strictly before** pole check `if g >= 1.0 { return Err(pole()); }`, preserving exact error precedence while eliminating duplicate `mean_square.sqrt()`.
- **`QeHeston` & `HestonProcess` (`discretization/qe_heston.rs`, `process/heston.rs`)**:
  - `HestonProcess` assigns monotonic `AtomicU64` `id` in both `new` and `with_drift_schedule`; `QeHeston::step_at` guards on `prepared_process_id == Some(process.instance_id())`, `t.to_bits()`, and `dt.to_bits()`; empty grid clears both `prepared_steps` and `prepared_process_id`.
- **`QeCir` (`discretization/qe_cir.rs`)**:
  - `PreparedCirParams` checks `kappa`/`theta`/`sigma` bits + per-step `(t, dt)` bits across both `CirProcess` and `CirPlusPlusProcess`; empty grid clears cache.
- **`ExactHullWhite1F` & `HullWhite1FProcess` (`discretization/exact_hw1f.rs`, `process/ou.rs`)**:
  - Existing `prepared: Option<Hw1fStepConstants>` retained untouched alongside `prepared_grid: Option<PreparedHw1fGrid>` (all existing field assertions pass unmodified).
  - `HullWhite1FProcess` monotonic `AtomicU64` `instance_id()` guards `step_at` alongside `index`, `t.to_bits()`, and `dt.to_bits()`; empty grid clears both caches; `HullWhite1FParams::theta_mean_contribution` skips `(-kappa * 0.0).exp()` bit-identically.

### Feature #13 — Engine Loop, `Payoff::value_amount`, `PhiloxRng`, Multi-Asset/CreditLine/Schwartz-Smith, Streaming LRM & CRN Greeks (**PASS**)
Files audited: `traits.rs`, `rng/philox.rs`, `engine/{mod,path_capture,pricing,simulation}.rs`, `payoff/{mod,state_check,vanilla,asian,barrier,lookback,autocallable,cliquet,range_accrual}.rs`, `discretization/{exact,euler,schwartz_smith,credit_line}.rs`, `process/{cir,credit_line,gbm,local_vol,schwartz_smith}.rs`, `pricer/{european.rs,path_dependent/{pricer,sobol_bridge,tests}.rs}`, `greeks/finite_diff.rs`, `captured_path_stats.rs`, `simulate/{runner,tests/core}.rs`
- **`Payoff::value_amount` (`traits.rs`, `payoff/*`)**:
  - Default trait impl delegates to `Ok(self.value(currency)?.amount())` with complete `# Arguments` and `# Errors` rustdoc (`check_public_api_input_docs.py` clean).
  - `model_value_amount` and `strict_money_amount` bypass Decimal round-trip strictly on `{0.0} ∪ [1e-12, 1e28]` (`-0.0 -> +0.0`, `NaN`/`±inf` excluded by `.contains(&abs)`) with `#[cold] #[inline(never)]` delegation outside the band; verified bit-for-bit across special values + 10,000 PRNG draws.
  - All 11 `impl Payoff` in `payoff/` verified exact: `Digital` and `AutocallablePayoff` use `strict_money_amount` (matching `Money::new`); `European`, `Forward`, `Asian`, `AsianPair`, `BarrierOptionPayoff`, `Lookback`, `FloatingStrikeLookback`, `CliquetCallPayoff`, `RangeAccrualPayoff` use `model_value_amount` (matching `Money::from_model_value`).
- **`PathState::reset` & `set_indexed_spots` (`traits.rs`)**:
  - Both have live production callers (`greeks/finite_diff.rs:155`, `pricer/path_dependent/pricer.rs:865`, `process/gbm.rs:461`) — zero dead code.
  - `reset` clears `step`, `time`, `fixed_set = 0`, `uniform_random = 0.0`, and all 3 `PathStateExtras` collections (`indexed_spots`, `dynamic`, `cashflows`) with zero stale-state leaks.
- **`PhiloxRng` (`rng/philox.rs`)**:
  - Lazy `new`/`with_stream` (`idx: 4`) avoids eager block generation on unused streams while `with_stream_u01_offset` remains intact.
  - Outlined `next_u64_refill`, `next_u64_odd`, `next_u01_pair_unaligned`, `next_normal_pair`, and `fill_std_normals_slice` verified bit-identical across all alignment states `idx ∈ {0, 1, 2, 3, 4}`, Random123 KAT, and odd-length Box-Muller `spare_normal` reuse.
- **Engine & Simulation (`engine/*`, `simulate/runner.rs`)**:
  - `fill_shocks` fast-paths `NoiseHook::Correlation(None)` cleanly; `TimeGrid` slices (`dts`, `times`) and `needs_uniform` hoisted safely; `simulate/runner.rs` activates `scheme.step_at` and updates `&ExactMultiGbm::new()`.
  - `finalize_captured_result` and `price_with_optional_capture` safely avoid `process.metadata()` when capture is disabled and return `Error::Internal` if capture is enabled without metadata.
- **Streaming LRM (`pricer/path_dependent/pricer.rs`, `captured_path_stats.rs`)**:
  - Preserves `self.config.validate()?` (including `chunk_size > 0`), `require_lrm_capture_fits(num_steps)?`, uniform-grid/positive-param/non-antithetic/non-Sobol validations, exact quantiles via `apply_captured_path_statistics_from_values`, and serial ≡ parallel bit-identity via `parallel_path_chunks`.
- **CRN Greeks (`greeks/finite_diff.rs`)**:
  - `paired_stencil_stats` + `replay_single_leg` records each path's shocks and uniforms once in exact `McEngine` draw order and replays across all stencil legs with zero panics/unwraps, bit-identical across plain, antithetic, and continuous-barrier (`1.0 - u`) payoffs.
- **`ExactMultiGbm`, `ExactSchwartzSmith`, `CreditLineDiscretization`**:
  - `ExactSchwartzSmith` caches per-step `Vec<SsPreparedStep>` keyed by 6-parameter `params_fingerprint` + `dt_bits`.
  - `CreditLineDiscretization` caches per-step OU/rate/CIR-QE constants keyed by monotonic `CreditLineProcess::instance_id()` + `(t_bits, dt_bits)`, checks `work.len() >= self.work_size(process)` before fast path so empty/short `work` falls back to exact `InputError::DimensionMismatch`, and `CreditLineProcess::populate_path_state` uses O(1) `StateKey` slots.
  - `ExactMultiGbm` sets `work_size = 0` when prepared and falls back cleanly in `step()` with local `vec![0.0; 5 * dim]` when `work.len() < 5 * dim` (zero panics).

---

## Test, Hygiene & Bit-Pin Execution Results

### Repository Hygiene & Contract Checks
- **Pre-existing tests / assertions / tolerances weakened or deleted**: **0** (verified via full `git diff finstack-quant/models/src/monte_carlo/` audit).
- **Forbidden `#[allow]`/`#[expect]` outside `#[cfg(test)]`**: **0** (`scripts/check_lint_suppressions.py` -> PASS).
- **`unsafe` introduced**: **0** (only doc comment mentioning `` `unsafe` `` in `rng/fbm.rs`).
- **Wire / JSON schema changes**: **0** (`git status --short finstack-quant/models/schemas/` empty; 117 JSONs intact; `model_schema_contract` 6/6 PASS).
- **LOC limit (`<= 2,000`)**: **PASS** (`scripts/check_loc.py`: all 2,657 files within 2,000 lines; largest modified production file `engine/pricing.rs` at 1,253 lines; largest modified file overall `pricer/path_dependent/tests.rs` at 1,771 lines).
- **UI boundary check**: **PASS** (`scripts/check_ui_boundary.py`).
- **Public API input docs check**: **PASS** (`scripts/check_public_api_input_docs.py -p finstack-quant-models`: `public input documentation: clean (1 packages)`).

### Target-Scoped Bit-Pin & Domain Filters (`mise run rust-test-filter -- finstack-quant-models <filter>`)

| Filter | Result | Count | Time |
|---|---|---:|---:|
| `lmm_extreme` | **PASS** | 2 passed, 2152 skipped | 0.054s |
| `lmm` | **PASS** | 26 passed, 2128 skipped | 0.905s |
| `brownian_bridge` | **PASS** | 5 passed, 2149 skipped | 1.320s |
| `prepared_hw1f` | **PASS** | 2 passed, 2152 skipped | 0.048s |
| `philox` | **PASS** | 12 passed, 2142 skipped | 0.269s |
| `engine` | **PASS** | 50 passed, 2104 skipped | 4.500s |
| `model_schema_contract` | **PASS** | 6 passed, 2148 skipped | 1.270s |
| *(Supplementary)* `lsq` | **PASS** | 7 passed, 2147 skipped | 0.121s |
| *(Supplementary)* `lsmc` | **PASS** | 35 passed, 2119 skipped | 1.173s |
| *(Supplementary)* `qe_` | **PASS** | 43 passed, 2111 skipped | 3.328s |
| *(Supplementary)* `value_amount` | **PASS** | 1 passed, 2153 skipped | 0.100s |
| *(Supplementary)* `streaming_lrm` | **PASS** | 1 passed, 2153 skipped | 0.024s |
| *(Supplementary)* `path_state_reset` | **PASS** | 1 passed, 2153 skipped | 0.033s |
| *(Supplementary)* `test_exact_multi_gbm_prepared` | **PASS** | 1 passed, 2153 skipped | 0.032s |
| *(Supplementary)* `prepared_step_at` | **PASS** | 7 passed, 2147 skipped | 0.118s |
| *(Supplementary)* `uniform_and_non_uniform_kernels` | **PASS** | 1 passed, 2153 skipped | 0.034s |
| *(Supplementary)* `single_step_and_heap_spill` | **PASS** | 1 passed, 2153 skipped | 0.035s |

---

## Actionable Path to `APPROVE`

1. Guard `k == 0` in `finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs:559-563` so `LsmcEngine::train_exercise_policy` never panics in `design.chunks_exact(k)` when a caller-supplied `BasisFunctions` returns `num_basis() == 0`, and add a regression unit test covering `num_basis() == 0`.
2. *(Optional non-blocking cleanup)*: Add `if values.is_empty() { return; }` to `PathState::set_indexed_spots` (`traits.rs:374`) and an empty-grid `prepare` check to `test_exact_multi_gbm_prepared_step_at_and_fallback` (`discretization/exact.rs:653`).
