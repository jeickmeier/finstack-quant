# Adversarial Challenger 1 Handoff (`m1_gen2_iter2_challenger_1`)

- **Verdict**: **`APPROVE`**
- **Scope**: Adversarial numerical, edge-case, cache-safety & determinism challenge for **Milestone M1 Gen 2 Iteration 2** (all 4 Iteration 2 blocker fixes + optional polish + full M1 discretization/process audit under `finstack-quant/models/src/monte_carlo/**`).
- **Completed Timestamp (UTC)**: `2026-12-07T07:46:33Z`
- **Repository Integrity**: Zero repository files modified (`git status --short | wc -l == 66` identical before and after); isolated temp probe directory `/tmp/teamwork_probe.C6dqg3` (`chmod 700`) removed (`NO_TEMP_PROBES`).

---

## 1. Executive Summary

All 4 Iteration 2 blockers (including all 3 blocking findings from Iteration 1 Challenger 1 and Blocker 1 from Reviewer 2) plus the optional `PathState::set_indexed_spots` polish have been ruthlessly challenged via source audit, standalone debug and `-O3` adversarial Rust probes, and 15 targeted `mise run rust-test-filter` sweeps. **Zero blocking defects, numerical regressions, cache-staleness paths, panics, or determinism divergences were found.**

---

## 2. Adversarial Probe Results by Blocker Fix

### Challenge 1 — Blocker 4 (`pricer/lsq.rs`: `max_abs_or_nonfinite` & Pre-QR Rescaling): **PASS**
- **`max_abs_or_nonfinite` exhaustive bit-pattern & lane audit**:
  - Verified mathematically and empirically across lengths `0..=17` via `solve_least_squares` (and `0..=33` compiled directly under `rustc -C opt-level=3` with `std::hint::black_box` to test LLVM SIMD codegen) with every finite edge value (`+0.0`, `-0.0`, `f64::from_bits(1)`, `-f64::from_bits(1)`, largest subnormal `0x000F_FFFF_FFFF_FFFF`, `±f64::MIN_POSITIVE`, `±f64::MAX`) and 8 non-finite poisons (`qNaN`, `-qNaN`, min `sNaN` `0x7FF0_0000_0000_0001`, `-sNaN`, max `sNaN` `0x7FF7_FFFF_FFFF_FFFF`, all-1s `-qNaN` `0xFFFF_FFFF_FFFF_FFFF`, `+Inf`, `-Inf`) placed in **every lane `0..4` and every remainder slot** alongside `±f64::MAX`, in both `y` (`k == 0`) and `design` (`k == 1, 2`).
  - Confirmed `n == 0, k == 0` returns `Ok([])`; `k == 0` with finite `y` returns `Ok([])`; `k == 0` with any non-finite `y` returns `Err`; overflowing `n * k` / `n * (k + 1)` returns `Err` cleanly; `-0.0` normalizes to `+0.0` bits; smallest subnormal beats `-0.0`.
- **Extreme-scale column-order symmetry**:
  - Verified column-order invariance (`col0 = O(1), col1 = 1e308` vs reversed at `n = 3` and `n = 400`, plus `1e307` at `n = 400`; `1e141` vs `1e-141`; `1e-141` vs `1e-315`; `1e307` vs `1e-300`; all **6 permutations** of 3 extreme columns `[1.0, 1e-315, 1e308]`; and active two-singular-value extreme pairs `1e307/1e299`, `1e-300/1e-308`, `1e141/1e133`, `1e-141/1e-149`).
- **Threshold boundary & ill-conditioning assault**:
  - Swept `1e140.next_down()`, `1e140`, `1e140.next_up()`, `1e-140.next_down()`, `1e-140`, `1e-140.next_up()`, `1e280.{next_down,self,next_up}`, `1e-280.{next_down,self,next_up}`, `1e±126` across `k ∈ {2, 4, 6, 7}` and condition numbers `cond ∈ {1, 1e4, 1e8, 1e12, 1e14}` against unscaled/exact `nalgebra` reference SVD. Zero failures or accuracy loss (`rel <= 1e-9` at `cond <= 1e4`, within `cond * eps` up to `cond = 1e12`, residual exact through `cond = 1e14`).
  - Confirmed `x_max = 1e140` at `n = 1_000` and `n = 100_000` (triggering post-QR `r_pow512 = -1`) recovers `[2.0, 3.0]` and `[2e-140, 3e-140]` accurately.
  - Confirmed borderline mixed `1e-140 / 1e-160` (triggering scaled Householder fallback since `norm_sq <= 1e-200`) and `1e140 / 1e-100`, 1×1 `f64::MAX` / `f64::from_bits(1)`, all `-0.0` design/rhs, and square `n == k` for `k = 1..=8` at `1e307` and `1e-315`.
- **Extreme `y` vs `X` & post-QR `c1_pow512 = ±1` rescaling**:
  - Verified finite extreme combinations (`X=1, y=1e307`; `X=1, y=1e-315`; `X=1e-160, y=1e140`; `X=1e-160, y=1e-315`; `X=1e160, y=1e308`; `X=1e160, y=1e-315`; `X=1e-315, y=1e-10`; `X=1e-145, y=1e155`) match exact `2^(512*p)`-scaled SVD to `< 1e-12` relative error (accounting for subnormal input quantization on `1e-315`).
  - Verified overflowing true `beta` (`X=0.1, y=1e308`; `X=1e-160, y=1e308`; `X=1e-315, y=1e308`; and `k = 1..=8` covering both `solve_small_r_svd!` and `solve_dynamic_r_svd`) ALWAYS returns `Err`, never `Ok([Inf])` or `Ok([NaN])`.
  - Verified post-QR `c1_pow512 = +1` (`y_max = 1.0`, orthogonal rows `y = ±1.0`, active `c1 ~ 1e-150`, across `k ∈ {1, 2, 6, 7}`) and `c1_pow512 = -1` (`y_max = 1e140`, `n = 1000`, `||X|| = 1`) reconstruct exact `beta` to `< 1e-11`.

### Challenge 2 — Blocker 1 (`pricer/lsmc/engine.rs`: `k == 0` Custom `BasisFunctions`): **PASS**
- Probed a strict `StrictZeroBasis` (`num_basis() == 0`, asserting `out.is_empty()` in `evaluate`) across all public `LsmcEngine` entry points (`fit_exercise_policy`, `price`, `price_with_policy`, `price_unbiased`) and verified the `pub(super)` diagnostics path via `lsmc_zero_basis_functions_exercises_immediately_without_panicking` (`price_internal(..., true)` — note: `LsmcEngine` does not expose a public `price_with_diagnostics` method; diagnostics are returned by `LsmcPricer::price_american` / `price_american_unbiased` which use `BasisKind` with degree >= 1).
- Tested `itm_count == 0`, `5`, `10` (exact skip boundary: `coefficients_by_date` empty), `11` (exact regression entry boundary: `coefficients_by_date` populated with empty `Vec`), `64`, and `128`, with `exercise_dates` both containing `0` and omitting `0`, `antithetic ∈ {false, true}`, `use_parallel ∈ {false, true}`, calls and puts, and manually constructed `ExercisePolicy` with empty `continuation_coeffs` (`exercise_at_start ∈ {false, true}`).
- Confirmed bit-exact equality between `price` and same-seed `price_with_policy` when `0` is omitted, bit-exact equality between `fit_exercise_policy + price_with_policy` and `price_unbiased`, and bit-exact serial ≡ parallel equality at `k == 0`.
- Audited every `chunks_exact` / `chunks_mut` / `par_chunks` call across all of `finstack-quant/models/src/monte_carlo/**`; zero remaining zero-chunk-size panic risks exist.

### Challenge 3 — Blocker 2 (`discretization/exact.rs`, `process/gbm.rs`, `traits.rs`): **PASS**
- **`ExactMultiGbm` cache invalidation**:
  - Reproduced Iter 1 Finding 1 (`MultiGbmProcess` same-`dim` swap `sigma = 0.10 → 0.80`): `work_size` drops to `0` on prepared process and cloned process, returns `5 * dim` on swapped or freshly constructed process, and `step_at` matches direct `step` bit-for-bit (`0` ULP) even with `&mut []` work.
  - Verified cross-type 1D `MultiGbmProcess ↔ GbmProcess` in **both** directions (`prepare(MultiGbm1D) → step_at(Gbm)` and `prepare(Gbm) → step_at(MultiGbm1D)`), plus `GbmProcess::with_drift_schedule` refreshing `id` (shared monotonic `NEXT_GBM_PROCESS_ID`).
  - Verified custom external `ProportionalDiffusion` inheriting default `cache_instance_id() == None` never caches, clears any prior cache when passed to `prepare`, reports `work_size == 5 * dim`, and falls back cleanly with 0-length `work`.
  - Verified mid-grid `prepare` failure (injected `diffusion` `Err` or `NaN` drift) clears any prior valid cache (`self.prepared = None` set before loop).
  - Verified empty-grid `prepare` clears cache, mismatched `(index, t, dt, -0.0 vs +0.0)` falls back bit-for-bit with `&mut []` work, subnormal `f64::from_bits(1)` and `-0.0` states match direct `step` bit-for-bit, and `dim == 0` / `sigma == 0.0` work cleanly.
- **`ExactGbm` cache invalidation**:
  - Verified same-process and cloned-process cache hit bit-identity, different `GbmProcess` swap invalidation, `with_drift_schedule` invalidation, empty-grid cache clearing, and mismatched `(index, t, dt)` fallback bit-identity.

### Challenge 4 — Blocker 3 (`discretization/qe_heston.rs` & Complete Cached-Discretization Audit): **PASS**
- **Iter 1 Finding 2 exact reproduction**:
  - `HestonProcessParams::new(0.05, 0.0, 8.0, 0.04, 0.6, -0.7, 0.12)`, `TimeGrid::uniform(1.0, 2)`: `prepare` (`Trapezoidal`) → `.with_integrated_variance(MeanReversionAdjusted)` → `step_at` matches fresh `QeHeston::exact_variance().step(...)` with **0 ULP (`to_bits()` exact equality)** (down from `$5.594` error in Iter 1!).
  - Verified reverse switch (`MeanReversionAdjusted → Trapezoidal`) and re-prepare after `with_integrated_variance` — both 0 ULP.
  - Verified `QeHeston::with_psi_c(1.0)` and `QeHeston::with_psi_c(2.0)` prepared bit-identity plus invalid state/innovation/dimension error propagation on prepared `step_at`.
- **Non-uniform grid 1-ULP endpoint audit**:
  - Swept 100 geometrically-spaced non-uniform grids containing **46 intervals where `(t + dt).to_bits() != t_next.to_bits()`** across `Trapezoidal` & `MeanReversionAdjusted`, constant drift & `DriftSchedule`, and `vol_of_vol == 0.0` & `vol_of_vol > 0.0`: **0 bit differences** across all steps.
- **Exhaustive mutator/builder audit across ALL 9 M1-touched cached discretizations & their processes**:
  - Audited every `pub fn` on `ExactGbm`, `ExactMultiGbm`, `QeHeston`, `QeCir`, `ExactHullWhite1F`, `ExactSchwartzSmith`, `CreditLineDiscretization`, `RoughBergomiEuler`, `CheyetteRoughEuler` and their processes (`GbmProcess`, `MultiGbmProcess`, `HestonProcess`, `CirProcess`, `CirPlusPlusProcess`, `HullWhite1FProcess`, `SchwartzSmithProcess`, `CreditLineProcess`, `RoughBergomiProcess`, `CheyetteRoughVolProcess`).
  - Confirmed `QeHeston::with_integrated_variance` is the ONLY `self`-taking mutator on any M1 discretization, and `GbmProcess::with_drift_schedule` and `HestonProcess::with_drift_schedule` are the ONLY `self`-taking mutators on any M1 process — all three now invalidate/refresh IDs cleanly.

### Optional Polish (`traits.rs`: `PathState::set_indexed_spots`): **PASS**
- Confirmed `if values.is_empty() { return; }` skips `Box<PathStateExtras>` allocation while preserving overwrite semantics on non-empty slices (`path_state_set_indexed_spots_empty_slice_does_not_allocate_extras` passes).

---

## 3. Canonical `mise run rust-test-filter` Verification Results

All 15 targeted filters executed via `mise run rust-test-filter -- finstack-quant-models <filter>` passed with **0 failures**:

| Filter | Result | Exact Summary |
|---|---|---|
| `lsq` | **PASS** | `8 passed, 2152 skipped` (`0.050s`) |
| `lsmc` | **PASS** | `36 passed, 2124 skipped` (`0.549s`) |
| `qe_` | **PASS** | `44 passed, 2116 skipped` (`1.552s`) |
| `exact` | **PASS** | `76 passed, 2084 skipped` (`0.781s`) |
| `lmm_extreme` | **PASS** | `2 passed, 2158 skipped` (`0.016s`) |
| `lmm` | **PASS** | `26 passed, 2134 skipped` (`0.258s`) |
| `philox` | **PASS** | `12 passed, 2148 skipped` (`0.096s`) |
| `state_check` | **PASS** | `1 passed, 2159 skipped` (`0.040s`) |
| `finite_diff` | **PASS** | `15 passed, 2145 skipped` (`0.122s`) |
| `path_dependent` | **PASS** | `33 passed, 2127 skipped` (`1.325s`) |
| `exact_hw1f` | **PASS** | `11 passed, 2149 skipped` (`0.069s`) |
| `rough_heston` | **PASS** | `53 passed, 2107 skipped` (`15.498s`) |
| `volterra` | **PASS** | `14 passed, 2146 skipped` (`0.156s`) |
| `fbm` | **PASS** | `17 passed, 2143 skipped` (`0.247s`) |
| `path_state` | **PASS** | `10 passed, 2150 skipped` (`0.064s`) |

---

## 4. Non-Blocking / Pre-Existing Observations

1. **Pre-existing `PiecewiseExactGbm` (`process/piecewise_gbm.rs`, NOT modified in M1)**: `PiecewiseGbmProcess` exposes `pub` fields (`times`, `rs`, `qs`, `sigmas`) and `PiecewiseExactGbm::step_at` checks only `(t_bits, dt_bits)` without a process-parameter fingerprint. Because `process/piecewise_gbm.rs` is 100% untouched by M1 (`git diff HEAD` empty), this is pre-existing and non-blocking for M1.

---

## 5. Unchallenged Areas

- **Ignored `--slow` Monte Carlo convergence tests** (`--slow`) were not re-executed by Challenger 1 (already covered in Iter 2 Worker's validation matrix and outside Challenger 1's fast targeted filter scope).
- **WASM (`wasm32`) and Python PyO3 binding layers** (`finstack-quant-wasm`, `finstack-quant-py`) were not rebuilt or executed; `#[cfg(target_arch = "wasm32")]` branches in `src/monte_carlo/**` were audited by inspection only.
- **Criterion benchmark JSON regression & baseline integrity audits** were intentionally excluded from Challenger 1's scope (owned by Challenger 2 / Verifier).
