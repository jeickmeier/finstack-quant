# Reviewer 2 Handoff — Milestone M1 (Recovery Gen 2, Iteration 2)

- **Reviewer**: `m1_gen2_iter2_reviewer_2` (Secondary Wave Verifier — Deep Code, API, Invariant & Remediation Review)
- **Parent Sub-Orchestrator**: `150348c5ee6d22d1f95237607ef88f98` (`sub_orch_m1_mc_gen2`)
- **Timestamp (UTC)**: `2026-12-07T07:34:30Z`
- **Repo Write Audit**: **UNTOUCHED** — `git diff --stat` before and after review is byte-for-byte identical (`59 files changed, 5782 insertions(+), 1244 deletions(-)`; strictly `53` modified files under `finstack-quant/models/src/monte_carlo/**` [`5174 insertions(+), 1176 deletions(-)`], `0` files under `src/` outside `src/monte_carlo/**`, `0` edits to `tests/**` or `schemas/**`).
- **Explicit Verdict**: **`APPROVE`**

---

## Executive Verdict Summary

Line-by-line audit of all **7 Iteration 2 modified files**, full cache-invalidation audit across **all 9 M1 cached/prepared discretizations and their paired processes**, cumulative diff hygiene verification across all **53 modified files under `src/monte_carlo/**`**, execution of all **4 repository hygiene checker scripts** (`PASS`), and execution of all **12 target-scoped bit-pin & domain test filters** (`12/12 PASS`, `268/268` test invocations green, including all `6` new Iteration 2 regression tests) confirm that **all 4 Iteration 1 blockers and optional polish items are completely, cleanly, and soundly resolved** with zero regressions and zero new defects.

---

## 1. Line-by-Line Verification of All 4 Blocker Fixes + Polish

### Blocker 1 (`pricer/lsmc/engine.rs`, `pricer/lsmc/tests.rs`) — **CLOSED / PASS**
- **Guard & Hot-Path Cost (`pricer/lsmc/engine.rs:559-584`)**:
  - `if k == 0` is placed strictly **outside** the inner `O(itm_count)` exercise loop (evaluated once per exercise date, zero per-path overhead for `k > 0`).
  - When `k == 0`, evaluates `if immediate > 0.0` (exact pre-M1 `continuation = 0.0` semantics) without calling `design.chunks_exact(0)`.
  - Verified all public `LsmcEngine` entry points (`price`, `fit_exercise_policy`, `price_with_policy`, `price_unbiased`) and internal helpers (`price_internal`, `fit_exercise_policy_internal`, `price_unbiased_internal`, `train_exercise_policy`, `apply_policy_to_paths`):
    - `train_exercise_policy` (`L488-555`): `basis_vals = vec![0.0; 0]`, `design` stays length `0` matching `expected_len = itm_count * 0`; `solve_least_squares_with_scratch` validates `regression_y` finiteness and returns `Ok(Vec::new())`.
    - Diagnostics (`L585-600`, `types.rs:110-155` `critical_spot`): empty `coefficients` + empty `basis_vals` yields `continuation = 0.0` via empty zip sum, so `gap(spot) = exercise_value(spot) > 0.0` across all ITM spots (no sign change -> cleanly returns `None`, zero division-by-zero, zero panic); `continuation_coeffs` is `Vec::new()`.
    - Forward replay (`apply_policy_to_paths`, `L648-709`): `basis_vals = vec![0.0; 0]`, `coeffs` is empty -> `continuation = 0.0`, exercises immediately on first interior step with `immediate > 0.0`, zero panics or div-by-zero. `price_with_policy` (`L336`) validates `policy.num_basis == basis.num_basis()` (`0 == 0`).
- **Regression Test (`pricer/lsmc/tests.rs:906-955`)**: `lsmc_zero_basis_functions_exercises_immediately_without_panicking` exercises `ZeroBasis` (`num_basis() == 0`, 64 paths, asserting `itm_paths > 10`) through both `price_internal(..., true)` and `price_unbiased`, verifying `exercised_paths == itm_paths` and `continuation_coeffs.is_empty()`. **PASS**.

### Blocker 2 (`process/gbm.rs`, `traits.rs`, `discretization/exact.rs`) — **CLOSED / PASS**
- **Shared Monotonic Process Identity (`process/gbm.rs:138, 290-325, 381-386, 400-433, 514-519`)**:
  - Single shared `static NEXT_GBM_PROCESS_ID: AtomicU64 = AtomicU64::new(1);` feeds BOTH `GbmProcess` and `MultiGbmProcess`, making cross-type 1D `MultiGbmProcess` ↔ `GbmProcess` ID collisions impossible.
  - `GbmProcess::new` initializes `id`; `GbmProcess::with_drift_schedule` refreshes `self.id = NEXT_GBM_PROCESS_ID.fetch_add(1, Ordering::Relaxed);`; `pub(crate) fn instance_id(&self) -> u64` exposes it to `ExactGbm`. All `GbmProcess` and `MultiGbmProcess` fields are private with no other mutating methods, and neither derives `Deserialize`.
  - Both `GbmProcess` and `MultiGbmProcess` implement `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { Some(self.id) }`.
- **Backward-Compatible Trait Method & Parity Compliance (`traits.rs:656-666`)**:
  - `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` is strictly backward-compatible (defaulted) with complete rustdoc (`check_public_api_input_docs.py` clean).
  - Verified via workspace-wide grep that `ProportionalDiffusion` is Rust-only (`0` occurrences in `finstack-quant-py/` or `finstack-quant-wasm/`), preserving cross-language parity contract cleanly.
- **`ExactMultiGbm` & `ExactGbm` Guards (`discretization/exact.rs:30-131, 147-363`)**:
  - `ExactMultiGbm::prepare`: clears `self.prepared = None` up front; immediately returns without caching if `process.cache_instance_id()` returns `None` (so external custom `ProportionalDiffusion` types never cache stale tables), if `dim == 0 || num_steps == 0`, or if `diffusion` errors / probes non-finite. Stores `process_id` in `PreparedMultiGbm`.
  - `ExactMultiGbm::step_at` and `ExactMultiGbm::work_size`: both guard on `process.cache_instance_id() == Some(prep.process_id)` (plus `prep.dim == process.dim()`, slice lengths, and exact `(t_bits, dt_bits)` in `step_at`), returning `5 * process.dim()` on mismatch and delegating safely to `step` (with fallback scratch allocation when `work.len() < 5 * dim`).
  - `ExactGbm`: stores `prepared_process_id: Option<u64>`, clears both `prepared` and `prepared_process_id` on empty grid, guards `step_at` with `self.prepared_process_id == Some(process.instance_id())`, and leaves `ExactGbm::step` completely untouched.
- **Regression Tests (`discretization/exact.rs:597-641, 782-915`)**: Both `exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache` and `test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache` (same-dim swap + `work_size`, 1D cross-type `MultiGbmProcess → GbmProcess`, custom `ProportionalDiffusion` with default `None`, and empty-grid cache clear) **PASS**.

### Blocker 3 (`discretization/qe_heston.rs` + All 9 Cached Discretizations Audit) — **CLOSED / PASS**
- **`QeHeston` Fixes (`discretization/qe_heston.rs:165-170, 421-439`)**:
  - `QeHeston::with_integrated_variance` clears BOTH `self.prepared_process_id = None;` AND `self.prepared_steps.clear();` whenever `int_var_method` changes.
  - `QeHeston::prepare` calls `self.interval(process, t, t + dt, dt)`, matching `QeHeston::step` (`L399`) bit-for-bit on all uniform and non-uniform grids (including the 1-ULP endpoint rounding case `t = 0.381887309488307, t_next = 0.8920253619671504`).
  - Regression test `prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change` (`L915-1040`) covers non-uniform 1-ULP grid bit-identity across both `IntegratedVarianceMethod` variants with and without `DriftSchedule`, `HestonProcess` swap, `with_drift_schedule` invalidation, `with_integrated_variance` cache clear + bit-identity vs `QeHeston::exact_variance()`, mismatched interval fallback, and empty-grid cache clear. **PASS**.
- **Exhaustive Builder/Setter Cache-Invalidation Audit Across All 9 Cached Discretizations & Paired Processes**:

| # | Discretization | Cache Key | Setters / Mutators on Discretization | Paired Process(es) & Mutators | Status |
|---|---|---|---|---|---|
| 1 | `ExactGbm` | `prepared_process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)` | None (`new`, `Default` only) | `GbmProcess`: `with_drift_schedule` refreshes `id` | **CLEAN** |
| 2 | `ExactMultiGbm` | `cache_instance_id()` (`AtomicU64`, skips `None`) + `(dim, index, t_bits, dt_bits)` | None (`new`, `Default` only) | `MultiGbmProcess` (immutable), `GbmProcess` (`with_drift_schedule` refreshes shared `id`) | **CLEAN** |
| 3 | `QeHeston` | `prepared_process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)` | `with_integrated_variance` clears BOTH `prepared_process_id` & `prepared_steps` (`with_psi_c` is a constructor) | `HestonProcess`: `with_drift_schedule` refreshes `id` | **CLEAN** |
| 4 | `QeCir` | Live parameter bits (`kappa`, `theta`, `sigma`) + `(index, t_bits, dt_bits)` | None (`with_psi_c` is a constructor) | `CirProcess`, `CirPlusPlusProcess` (live param bits checked) | **CLEAN** |
| 5 | `ExactHullWhite1F` | `prepared_grid.process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)`; `prepared` checks live `(kappa, sigma, dt)` bits | None (`new`, `Default`, assoc `prepare_grid`) | `HullWhite1FProcess` (immutable after `new`) | **CLEAN** |
| 6 | `ExactSchwartzSmith` | Live 6-field `params_fingerprint` (all 6 fields of `SchwartzSmithParams`) + `(index, dt_bits)` | None (`new`, `Default` only) | `SchwartzSmithProcess` (live 6-param fingerprint checked) | **CLEAN** |
| 7 | `CreditLineDiscretization` | `process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)` + `work.len()` | None (`new`, test `from_process`) | `CreditLineProcess` (immutable after `new`) | **CLEAN** |
| 8 | `RoughBergomiEuler` | `process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)` | None (`new`, `Default` only) | `RoughBergomiProcess` (immutable after `new`) | **CLEAN** |
| 9 | `CheyetteRoughEuler` | `process_id` (`AtomicU64`) + `(index, t_bits, dt_bits)` | None (`new`, `Default` only) | `CheyetteRoughVolProcess` (immutable after `new`) | **CLEAN** |

*(Note: `process/piecewise_gbm.rs::PiecewiseExactGbm` is pre-existing on `HEAD` and untouched by M1.)*

### Blocker 4 (`pricer/lsq.rs`) — **CLOSED / PASS**
- **`max_abs_or_nonfinite(&[f64]) -> f64` (`pricer/lsq.rs:36-55`)**:
  - Uses `v.to_bits() & 0x7FFF_FFFF_FFFF_FFFF` in a 4-way unrolled `chunks_exact(4)` + remainder loop (constant chunk size 4, zero panic risk, zero `unsafe`).
  - Verified IEEE-754 binary64 ordering: empty slice -> `+0.0` (finite); `±0.0 -> 0`; subnormals (`1..=0x000F_FFFF_FFFF_FFFF`) and normals (`0x0010_0000_0000_0000..=0x7FEF_FFFF_FFFF_FFFF`) strictly preserve `|v|` order; `±Inf` (`0x7FF0_0000_0000_0000`) and all `±NaN` payloads (`> 0x7FF0_0000_0000_0000`) sort strictly above `f64::MAX`, so `.is_finite()` reliably rejects any `NaN` (including `-NaN` alongside `f64::MAX`) or `±Inf`.
- **`k == 0` Finiteness Validation Order (`pricer/lsq.rs:252-262`)**:
  - Checks `max_abs_or_nonfinite(y).is_finite()` **strictly before** `if k == 0 { return Ok(Vec::new()); }`, restoring exact compliance with the public `# Errors` contract.
  - Checks `max_abs_or_nonfinite(design).is_finite()` immediately afterward before workspace allocation and transpose.
- **Pre-QR Column-Order-Invariant Scaling, Threshold & Unscaling Sign (`pricer/lsq.rs:9-12, 23-25, 62-97, 130-155, 195-220, 270-368`)**:
  - Threshold `needs_extreme_rescale`: `max_abs > 1e140 || (max_abs > 0.0 && max_abs < 1e-140)` guarantees that after `2^±512` (or `2^±1024`) zero-rounding power-of-2 pre-scaling, `max(|X'|) <= 1e140` and `max(|y'|) <= 1e140`. Thus orthogonal Householder column 2-norms satisfy `||col||_2^2 <= n * 1e280 << f64::MAX` for any physically addressable 64-bit `n`, and `|dot| <= sqrt(2n) * 1e140 << f64::MAX`, eliminating column-order overflow completely.
  - Per-column scaled Householder cold fallback (`L323-356`) remains live defense-in-depth for mixed-magnitude columns whose residual column norm falls below `1e-100` (`norm_sq <= 1e-200`) while `x_max ∈ [1e-140, 1e140]` — zero dead code.
  - Exact unscaling exponent algebra verified from first principles:
    - $X' = X \cdot (2^{512})^{x\_pow512}$, $y' = y \cdot (2^{512})^{y\_pow512}$, $R'' = R' \cdot (2^{512})^{r\_pow512}$, $c_1'' = c_1' \cdot (2^{512})^{c1\_pow512}$.
    - Solving $R'' \beta'' \approx c_1''$ gives $\beta = \beta'' \cdot (2^{512})^{(x\_pow512 + r\_pow512) - (y\_pow512 + c1\_pow512)}$, matching lines `147` and `212` exactly, followed by `out.iter().all(|v| v.is_finite())` to reject true solution overflow cleanly.
- **Regression Test (`pricer/lsq.rs:672-715`)**: `chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation` covers `k == 0` with `NaN`/`-NaN` alongside `f64::MAX`/`±Inf`, column-order symmetry at `(n=3, k=2, 1e308)` and `(n=400, k=2, 1e307)`, and `O(1)` `X` with `y = 1e308`. **PASS**.

### Optional Polish (`traits.rs`) — **CLOSED / PASS**
- `PathState::set_indexed_spots` (`traits.rs:374-385`) returns early on `values.is_empty()` without allocating `Box<PathStateExtras>`, while preserving identical semantics on already-allocated `PathState`.
- Verified by new unit test `path_state_set_indexed_spots_empty_slice_does_not_allocate_extras` (`traits.rs:1096-1100`). **PASS**.

---

## 2. Full 53-File Diff Hygiene & Repo Checker Audit

| Check | Command / Method | Result |
|---|---|---|
| Weakened or deleted pre-existing tests across all 53 files | `git diff -U0 finstack-quant/models/src/monte_carlo/ \| grep -E '^-.*(#\[test\]\|assert\|expect\()'` | **PASS (`0` weakened/deleted tests; sole hit is replaced `debug_assert!` in `finite_diff.rs` now handled gracefully by `if initial_states.is_empty()`)** |
| Forbidden `#[allow]` / `#[expect]` outside `#[cfg(test)]` | `git diff` scan + `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS (`0` added attributes; checker clean)** |
| `unsafe` introduced | `git diff` scan | **PASS (`0` code occurrences; sole hit is doc comment in `rng/fbm.rs`)** |
| Wire / JSON schema edits | `git status --short finstack-quant/models/schemas/` + `find ... -name '*.json' \| wc -l` | **PASS (`0` schema edits; all `117` schema JSONs intact; `model_schema_contract` `6/6` PASS)** |
| Rust LOC limit (`<= 2,000`) | `uv run --no-sync python scripts/check_loc.py` | **PASS (`All 2657 Rust source files are within the 2000-line limit.`)** |
| UI boundary check | `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS (`UI boundary check passed`)** |
| Public API input docs | `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | **PASS (`public input documentation: clean (1 packages)`)** |

---

## 3. Target-Scoped Bit-Pin & Domain Test Filter Results

Executed sequentially via canonical `mise run rust-test-filter -- finstack-quant-models <filter>` (`2026-12-07T07:33:44Z .. 07:34:00Z`):

| Filter | Result | Count | Duration |
|---|---|---:|---:|
| `lmm_extreme` | **PASS** | `2 passed, 2158 skipped` | `0.016s` |
| `lmm` | **PASS** | `26 passed, 2134 skipped` | `0.268s` |
| `brownian_bridge` | **PASS** | `5 passed, 2155 skipped` | `0.464s` |
| `prepared_hw1f` | **PASS** | `2 passed, 2158 skipped` | `0.017s` |
| `philox` | **PASS** | `12 passed, 2148 skipped` | `0.100s` |
| `engine` | **PASS** | `50 passed, 2110 skipped` | `1.613s` |
| `model_schema_contract` | **PASS** | `6 passed, 2154 skipped` | `0.441s` |
| `lsq` | **PASS** | `8 passed, 2152 skipped` | `0.053s` |
| `lsmc` | **PASS** | `36 passed, 2124 skipped` | `0.502s` |
| `qe_` | **PASS** | `44 passed, 2116 skipped` | `1.500s` |
| `exact` | **PASS** | `76 passed, 2084 skipped` | `0.785s` |
| `path_state_set_indexed_spots` | **PASS** | `1 passed, 2159 skipped` | `0.017s` |

Confirmed all **6 new Iteration 2 regression tests** ran and passed:
1. `monte_carlo::pricer::lsmc::tests::lsmc_zero_basis_functions_exercises_immediately_without_panicking`
2. `monte_carlo::discretization::exact::tests::exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache`
3. `monte_carlo::discretization::exact::tests::test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache`
4. `monte_carlo::discretization::qe_heston::tests::prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change`
5. `monte_carlo::pricer::lsq::tests::chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation`
6. `monte_carlo::traits::tests::path_state_set_indexed_spots_empty_slice_does_not_allocate_extras`

---

## Final Verdict

**`APPROVE`** — All 4 Iteration 1 blockers and polish items are cleanly resolved, all 9 cached discretizations and paired processes have airtight cache invalidation, all 4 hygiene checkers pass, and all 12 targeted bit-pin/domain test filters pass (`268/268`, `0` failures). Ready to close Milestone M1.
