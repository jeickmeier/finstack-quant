# Progress Log — `m1_gen2_iter2_worker`

- **Started (UTC)**: `2026-12-07T06:36:55Z`
- **Role**: Iteration 2 Surgical Remediation Worker for Milestone M1 (`finstack-quant/models/src/monte_carlo/**`)
- **Write Ownership**: Strictly `finstack-quant/models/src/monte_carlo/**` ONLY (+ `.agents/teamwork/m1_gen2_iter2_worker/{progress,handoff}.md`).

## Plan of Surgical Fixes
1. **Blocker 1** (`pricer/lsmc/engine.rs` + `pricer/lsmc/tests.rs`): Guard `k == 0` before `design.chunks_exact(k)` in `train_exercise_policy` so `BasisFunctions::num_basis() == 0` evaluates `continuation = 0.0` cleanly without panicking; add unit test covering `num_basis() == 0` with `itm_count > 10` (both `price` and `price_with_diagnostics` / `price_unbiased`).
2. **Blocker 2** (`process/gbm.rs` + `traits.rs` + `discretization/exact.rs`):
   - Add shared `NEXT_GBM_PROCESS_ID: AtomicU64` in `process/gbm.rs` with private `id: u64` on `GbmProcess` (initialized in `new`, refreshed in `with_drift_schedule`) and `MultiGbmProcess` (initialized in `new`).
   - Add backward-compatible defaulted `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` in `traits.rs`, implemented on `GbmProcess` and `MultiGbmProcess`.
   - Guard `ExactMultiGbm` (`prepare`, `step_at`, `work_size`) with `process_id: u64` (skipping caching when `cache_instance_id()` is `None`); guard `ExactGbm` (`prepare`, `step_at`) with `prepared_process_id: Option<u64>` (leaving `ExactGbm::step` untouched).
   - Add tests for same-`dim` `MultiGbmProcess` swap, cross-type 1D `MultiGbmProcess` → `GbmProcess` swap, empty-grid `prepare` cache clear, and `ExactGbm` swap (including `with_drift_schedule`).
3. **Blocker 3** (`discretization/qe_heston.rs`):
   - Clear `self.prepared_process_id = None; self.prepared_steps.clear();` in `QeHeston::with_integrated_variance`.
   - Use `t + dt` in `QeHeston::prepare` (`self.interval(process, t, t + dt, dt)`) for exact bit-identity with `QeHeston::step` on all grids.
   - Add comprehensive unit test covering prepared `step_at` bit-identity vs `step` (including non-uniform grids where `t + dt != t_next`), `HestonProcess` swap, `with_drift_schedule` invalidation, `with_integrated_variance` invalidation, mismatched interval fallback, and empty-grid cache clearing.
4. **Blocker 4** (`pricer/lsq.rs`):
   - Validate `y` finiteness and compute `y_max` BEFORE `if k == 0 { return Ok(Vec::new()); }`.
   - Track `all_x_finite` and `x_max` in the existing row→column transpose loop (zero extra memory passes) and rescale `cols_buf` once before the QR loop whenever `needs_extreme_rescale(x_max)`. Keep the per-column cold fallback in the QR loop as defense-in-depth.
   - Add unit tests for column-order symmetry (`n=3, k=2` with `1e308`; `n=400, k=2` with `1e307`), `X = O(1)` with extreme `y = 1e308`, and `k == 0` with non-finite `y` (`NaN` and `+Inf`).
5. **Polish** (`traits.rs`): Add `if values.is_empty() { return; }` to `PathState::set_indexed_spots`.

## Execution Log
- `2026-12-07T06:36:55Z` — Completed mandatory reading (`ORIGINAL_REQUEST.md`, `PROJECT.md`, `TEST_INFRA.md`, `TEST_READY.md`, Reviewer 2, Challenger 1, Challenger 2, Iter 1 Worker handoffs) and inspected all 6 target files. Designing exact surgical edits now.
- `2026-12-07T06:42:18Z` — Applied all 4 blocker fixes + 2 polish items across 7 files in `finstack-quant/models/src/monte_carlo/**`. Starting `mise run rust-fmt`, `mise run rust-lint-crate -- finstack-quant-models`, and repository checkers (`check_lint_suppressions.py`, `check_loc.py`, `check_ui_boundary.py`, `check_public_api_input_docs.py`).
- `2026-12-07T06:44:35Z` — `rust-fmt`, `rust-lint-crate` (0 warnings), `check_lint_suppressions.py`, `check_loc.py`, `check_ui_boundary.py`, and `check_public_api_input_docs.py` ALL PASSED!
- `2026-12-07T06:44:35Z` — Starting full `mise run rust-test-crate -- finstack-quant-models` + targeted filters + slow filters + downstream `lmm_consumer`.
- `2026-12-07T06:47:55Z` — Initial full `rust-test-crate` passed (`2,132 passed, 0 failed, 24 skipped`). Split the new assertions into 6 dedicated named `#[test]` functions (`2,136` total).
- `2026-12-07T06:49:20Z` — Running post-edit `rust-fmt`, `rust-lint-crate`, all 4 repo Python checkers, and full `rust-test-crate -- finstack-quant-models`.
- `2026-12-07T06:53:06Z` — `rust-fmt`, `rust-lint-crate` (0 warnings), all 4 Python checkers, and `rust-test-crate -- finstack-quant-models` (`2136 passed, 0 failed, 24 skipped`, `46.496s`) PASSED!
- `2026-12-07T06:53:13Z` — Running all required targeted filters, slow filters, and downstream `finstack-quant-valuations-rates lmm_consumer` (normal + `--slow`).
- `2026-12-07T06:57:20Z` — All 11 targeted filters, 2 slow filters, and 2 downstream `finstack-quant-valuations-rates` `lmm_consumer` checks PASSED!
- `2026-12-07T06:57:27Z` — Starting strictly serial bench `--test` preflights for `mc_hot_paths`, `mc_scaling`, `mc_extended`.
- `2026-12-07T07:01:39Z` — Serial bench `--test` preflights PASSED (75 / 75 `Success`, 0 warnings).
- `2026-12-07T07:01:53Z` — Starting strictly SERIAL Criterion `--baseline pre-opt` runs on `mc_hot_paths`, `mc_scaling`, and `mc_extended` (NEVER `--save-baseline pre-opt`).
- `2026-12-07T07:06:36Z` — First 75-case serial Criterion run succeeded (`72/75` improved, `1.694x` geomean, 0 regressions vs `pre-opt`), but `lsq_regression/observations/500` slowed from `7.45 µs` (Iter 1) to `8.44 µs` due to scalar dependency chain in strided transpose scan. Replaced with branchless 4-way unrolled IEEE-754 monotonic magnitude bit-max (`max_abs_or_nonfinite`) over contiguous `y` and `design`.
- `2026-12-07T07:08:11Z` — Starting final post-edit validation: `rust-fmt`, `rust-lint-crate`, all 4 Python repo checkers, and full `rust-test-crate -- finstack-quant-models`.
- `2026-12-07T07:11:57Z` — Final `rust-fmt`, `rust-lint-crate` (0 warnings), all 4 Python checkers, and `rust-test-crate -- finstack-quant-models` (`2136 passed, 0 failed, 24 skipped`, `47.824s`) PASSED!
- `2026-12-07T07:12:04Z` — Running final post-edit targeted filters, slow filters, and downstream `lmm_consumer` checks.
- `2026-12-07T07:15:54Z` — All 11 targeted filters, 2 slow filters, and 2 downstream `lmm_consumer` checks PASSED strictly post-final-edit.
- `2026-12-07T07:16:04Z` — Starting final strictly serial bench `--test` preflights and strictly serial Criterion `--baseline pre-opt` runs on `mc_hot_paths`, `mc_scaling`, and `mc_extended`.
- `2026-12-07T07:24:54Z` — Final strictly serial bench `--test` preflights (`75/75 Success`, `0` warnings) and strictly serial Criterion `--baseline pre-opt` runs COMPLETED: **`72/75` improved, `1.707×` geometric mean speedup** (up from Iter 1's `1.704×`), **`0` regressions** (all 3 non-improved cases have 95% CIs cleanly crossing `0%`, min `0.992×`), `lsq_regression/observations/500` improved to **`3.39×` (`7.04 µs`, `-70.50%`)**, `scaling_lsq_observations/2000` improved to **`3.12×` (`25.00 µs`, `-67.99%`)**, `lsmc_pricer` improved to **`1.68×` (`6.27 ms`, `-40.37%`)**.
- `2026-12-07T07:26:11Z` — Verified frozen `pre-opt` immutability (`172/172` dirs, `688/688` files, `ctime_ns == mtime_ns <= 2026-12-07T02:39:22.227863Z`, sorted 688-file `sha256sum` `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`), strict post-edit capture ordering (`75/75`), and strict write-boundary compliance (`src/monte_carlo/**` ONLY). Writing `handoff.md` and notifying parent sub-orchestrator.
