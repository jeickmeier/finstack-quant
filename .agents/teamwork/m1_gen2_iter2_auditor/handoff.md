# Forensic Integrity Audit Handoff — Milestone M1 (Recovery Gen 2, Iteration 2)

**Auditor**: `m1_gen2_iter2_auditor` (Forensic Integrity Auditor — Binary Veto Authority)  
**Audit Scope**: Intermediate Milestone Audit — **Milestone M1 (`finstack-quant/models/src/monte_carlo/**`) — Recovery Gen 2, Iteration 2**  
**Parent Sub-Orchestrator**: `sub_orch_m1_mc_gen2` (`150348c5ee6d22d1f95237607ef88f98`)  
**Audit Window (UTC)**: `2026-12-07T07:29:34Z` .. `2026-12-07T07:36:54Z`  
**Audited Worker Deliverable**: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/m1_gen2_iter2_worker/handoff.md`

---

## BINARY VERDICT: `CLEAN`

All four mandatory forensic checks passed with **zero** write-boundary violations, **zero** anti-cheat or test-weakening defects, **zero** tampering with M0 baseline files or the frozen `pre-opt` Criterion archive, **zero** numeric discrepancies across all `75/75` benchmark rows (`450/450` cells) and all `172/172` `TEST_READY.md` rows (`516/516` cells), and **100%** independent reproduction of repository checkers, `rust-lint-crate`, and all targeted test suites.

---

## 1. Write-Boundary & File-System Forensics — `PASS`

### Git Working Tree & Scope Compliance
- `git diff --cached --name-only`: **`0`** staged files.
- `git diff --name-only`: **`59`** tracked modified files (`5,782 insertions(+), 1,244 deletions(-)`):
  - **`53`** M1 files strictly under `finstack-quant/models/src/monte_carlo/**` (`5,174 insertions(+), 1,176 deletions(-)`).
  - **`6`** preserved tracked M0 files (`608 insertions(+), 68 deletions(-)`): `finstack-quant/models/Cargo.toml`, `finstack-quant/models/README.md`, `finstack-quant/models/benches/README.md`, `finstack-quant/models/benches/fourier_pricing.rs`, `finstack-quant/models/benches/liquidity.rs`, `finstack-quant/models/benches/migration_matrix.rs`.
- `git ls-files --others --exclude-standard` (excluding `.agents/teamwork/`): **`6`** preserved untracked M0 benchmark files (`closed_form_and_rates.rs`, `correlation_and_credit.rs`, `mc_extended.rs`, `pde_solvers.rs`, `tree_pricing.rs`, `volatility_models.rs`).
- Edits under `finstack-quant/models/tests/**`: **`0`**.
- Edits under `finstack-quant/models/src/` outside `src/monte_carlo/**`: **`0`**.
- Edits in any other workspace crate: **`0`**.
- Non-`.md` files or symlinks under `.agents/teamwork/` (`find .agents/teamwork \( -type f ! -name "*.md" -o -type l \)`): **`0`** (empty output).

### Preserved M0 Baseline File Immutability (`12/12` OS Inode Proof)
Every M0 file retains microsecond-exact M0 freeze timestamps (`st_ctime == st_mtime <= 2026-12-07T02:26:31.508353Z`):
```text
M0 finstack-quant/models/Cargo.toml:                          mtime=2026-12-07T00:57:15.466974Z ctime=2026-12-07T00:57:15.466974Z <=cutoff:True
M0 finstack-quant/models/README.md:                           mtime=2026-12-07T00:57:45.685190Z ctime=2026-12-07T00:57:45.685190Z <=cutoff:True
M0 finstack-quant/models/benches/README.md:                   mtime=2026-12-07T02:20:50.747004Z ctime=2026-12-07T02:20:50.747004Z <=cutoff:True
M0 finstack-quant/models/benches/closed_form_and_rates.rs:    mtime=2026-12-07T02:26:31.508352Z ctime=2026-12-07T02:26:31.508352Z <=cutoff:True
M0 finstack-quant/models/benches/correlation_and_credit.rs:   mtime=2026-12-07T02:20:32.937674Z ctime=2026-12-07T02:20:32.937674Z <=cutoff:True
M0 finstack-quant/models/benches/fourier_pricing.rs:          mtime=2026-12-07T01:06:09.043855Z ctime=2026-12-07T01:06:09.043855Z <=cutoff:True
M0 finstack-quant/models/benches/liquidity.rs:                mtime=2026-12-07T02:20:49.446907Z ctime=2026-12-07T02:20:49.446907Z <=cutoff:True
M0 finstack-quant/models/benches/mc_extended.rs:              mtime=2026-12-07T02:21:15.092821Z ctime=2026-12-07T02:21:15.092821Z <=cutoff:True
M0 finstack-quant/models/benches/migration_matrix.rs:         mtime=2026-12-07T01:06:09.111859Z ctime=2026-12-07T01:06:09.111859Z <=cutoff:True
M0 finstack-quant/models/benches/pde_solvers.rs:              mtime=2026-12-07T01:06:09.127860Z ctime=2026-12-07T01:06:09.127860Z <=cutoff:True
M0 finstack-quant/models/benches/tree_pricing.rs:             mtime=2026-12-07T02:20:45.490611Z ctime=2026-12-07T02:20:45.490611Z <=cutoff:True
M0 finstack-quant/models/benches/volatility_models.rs:        mtime=2026-12-07T02:20:47.838787Z ctime=2026-12-07T02:20:47.838787Z <=cutoff:True
```

### Iteration 2 Edited Files (`7` Files, Latest Source Edit Verified)
```text
finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs:     mtime=2026-12-07T06:40:22.444215Z ctime=2026-12-07T06:40:22.444215Z
finstack-quant/models/src/monte_carlo/pricer/lsmc/tests.rs:      mtime=2026-12-07T06:40:27.936626Z ctime=2026-12-07T06:40:27.936626Z
finstack-quant/models/src/monte_carlo/process/gbm.rs:            mtime=2026-12-07T06:41:17.512329Z ctime=2026-12-07T06:41:17.512329Z
finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs: mtime=2026-12-07T06:42:32.585938Z ctime=2026-12-07T06:42:32.585938Z
finstack-quant/models/src/monte_carlo/traits.rs:                 mtime=2026-12-07T06:49:10.671709Z ctime=2026-12-07T06:49:10.671709Z
finstack-quant/models/src/monte_carlo/discretization/exact.rs:   mtime=2026-12-07T06:49:38.449788Z ctime=2026-12-07T06:49:38.449788Z
finstack-quant/models/src/monte_carlo/pricer/lsq.rs:             mtime=2026-12-07T07:08:00.700185Z (ns=1796627280700185669, rounds to 07:08:00.700186Z)
```
Confirmed `pricer/lsq.rs` is the strictly newest `.rs`/`.toml`/`.json` file anywhere under `finstack-quant/models/`.

---

## 2. Anti-Cheating, Test-Integrity & Full Diff Forensics — `PASS`

### Full 53-File Production Diff Scan (`git diff finstack-quant/models/src/monte_carlo/`)
```text
PRODUCTION ADDED-LINE PATTERN HITS:
  unsafe:          1  (doc comment only: rng/fbm.rs:39 `/// \`unsafe\` or \`-ffast-math\` ...`)
  allow_expect:    0
  ignore:          0
  todo_unimpl:     0  (todo!/unimplemented!/unreachable!/panic!)
  unwrap_expect:   0  (.unwrap()/.expect())
  serde_schemars:  0  (zero wire/schema annotations altered)
  transmute_raw:   0  (transmute/from_raw/as_ptr/as_mut_ptr/get_unchecked)
  black_box:       0
  bench_shortcuts: 0  (zero hardcoded benchmark-size equality branches)
```

### Complete `#[cfg(test)]` & Test-File Integrity Audit (All 53 Files)
- **Deleted `#[test]` functions**: **`0`**.
- **Added `#[test]` functions**: **`21`** (`15` from Iteration 1 + `6` from Iteration 2, exactly accounting for `2,115 -> 2,136` non-ignored tests).
- **Pre-existing test lines modified across all 53 files**: Only `5` test-code locations had any removed lines (`19` total deleted lines including helper declarations), and every single one was inspected verbatim:
  1. `discretization/qe_cir.rs:123`: duplicate `use ...::CirParams` removed after hoisting `CirParams` to module scope (zero assertions touched).
  2. `discretization/qe_common.rs:43-52, 212, 486`: `#[cfg(test)]` helper `qe_conditional_moments` updated to delegate to `QeStepConstants::new`; `quadratic_regime_preserves_conditional_moments` updated destructuring from `{ a, mean_square, .. }` to `{ sqrt_a, mean_square, .. }` with `let a = sqrt_a * sqrt_a;` — both `< 1e-16` assertions preserved untouched.
  3. `discretization/rough_bergomi.rs:174, 180, 184`: unit-struct literal `RoughBergomiEuler` updated to `RoughBergomiEuler::new()` after adding `prepared` field — all assertions preserved untouched.
  4. `rng/volterra.rs:337, 339`: field lookup `r#gen.far_weight[m]` updated to `r#gen.far_weight_rev[n - m]` — `< 1e-13` tolerance preserved untouched.
  5. `simulate/tests/core.rs:523`: `&ExactMultiGbm` updated to `&ExactMultiGbm::new()` — `assert_eq!` preserved untouched.
- **Verdict on Test Integrity**: **`0`** pre-existing assertions, tolerances, or `to_bits()` bit-pins were weakened, loosened, or deleted.

### Line-by-Line Genuineness Verification of All 4 Iteration 2 Blocker Fixes + Optional Polish
1. **Blocker 1 (`pricer/lsmc/engine.rs` + `pricer/lsmc/tests.rs`)**: `LsmcEngine::train_exercise_policy` now branches `if k == 0` outside the exercise loop to evaluate `continuation = 0.0` directly without calling `design.chunks_exact(0)`, preserving exact pre-M1 behavior and adding zero overhead for `k > 0`. Verified genuine regression test `lsmc_zero_basis_functions_exercises_immediately_without_panicking` tests `ZeroBasis` (`itm_paths > 10`) on both `price_internal(..., true)` and `price_unbiased`.
2. **Blocker 2 (`process/gbm.rs` + `traits.rs` + `discretization/exact.rs`)**: Single shared `static NEXT_GBM_PROCESS_ID: AtomicU64 = AtomicU64::new(1)` across `GbmProcess` (`new` + `with_drift_schedule`) and `MultiGbmProcess` (`new`) prevents any cross-type ID collision; strictly backward-compatible defaulted `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` protects external implementations; `ExactMultiGbm` validates `process.cache_instance_id() == Some(prep.process_id)` in both `step_at` and `work_size` and skips caching when `None`; `ExactGbm` stores `prepared_process_id: Option<u64>`, clears on empty grid, and validates `Some(process.instance_id())` in `step_at` without touching `ExactGbm::step`. Both new regression tests (`exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache`, `test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache`) genuinely verify bit-exact fallback and `work_size`.
3. **Blocker 3 (`discretization/qe_heston.rs`)**: `QeHeston::with_integrated_variance` clears `self.prepared_process_id = None; self.prepared_steps.clear();`; `QeHeston::prepare` computes `self.interval(process, t, t + dt, dt)` matching `QeHeston::step` for exact ULP bit-identity on non-uniform grids. Verified genuine regression test `prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change` exercises the 1-ULP grid `[0.0, 0.381887309488307, 0.8920253619671504, 1.5]`, both integrated-variance methods, `DriftSchedule`, process swap, `with_integrated_variance` switch, mismatched interval, and empty grid.
4. **Blocker 4 (`pricer/lsq.rs`)**: Branchless 4-way unrolled `max_abs_or_nonfinite` (`v.to_bits() & 0x7FFF_FFFF_FFFF_FFFF`) correctly orders all IEEE-754 finite magnitudes (`<= 0x7FEF_FFFF_FFFF_FFFF`) strictly below `±Inf` (`0x7FF0_0000_0000_0000`) and all `±NaN` (`> 0x7FF0_0000_0000_0000`). `y` finiteness is validated BEFORE `if k == 0 { return Ok(Vec::new()); }`; `design` finiteness and `x_max` are computed BEFORE the QR loop with exact zero-rounding `2^±512` pre-scaling whenever `needs_extreme_rescale(x_max)` (`> 1e140 || < 1e-140`), retaining the per-column scaled Householder cold fallback as defense-in-depth. Verified genuine regression test `chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation`.
5. **Optional Polish (`traits.rs`)**: `PathState::set_indexed_spots` short-circuits on `values.is_empty()` before calling `self.extras_mut()`, avoiding `Box<PathStateExtras>` allocation; verified by `path_state_set_indexed_spots_empty_slice_does_not_allocate_extras`.

---

## 3. Frozen `pre-opt` Immutability & 75-Case `new/estimates.json` Forensics — `PASS`

### Frozen `pre-opt` Archive Integrity (`172/172` Targets, `688/688` Files)
```text
PRE_OPT_DIRS                         = 172 / 172
PRE_OPT_FILES                        = 688 / 688  (['benchmark.json', 'estimates.json', 'sample.json', 'tukey.json'])
INODE_ST_CTIME_EQ_ST_MTIME           = 688 / 688  (0 mismatches)
MTIME_RANGE                          = 2026-12-07T01:47:33.749816Z .. 2026-12-07T02:39:22.227863Z (<= 02:39:22.227863Z: True)
PRE_OPT_SAMPLE_JSON_ANOMALIES        = 0 / 172    (all len >= 10, finite, > 0, raw median == estimates.json median)
TEST_READY_MD_EXACT_CELL_PARITY      = 516 / 516  (0 mismatches across 172 rows × [median, CI lo, CI hi])
PRE_AUDIT_688_SORTED_SHA256SUM       = f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c
POST_AUDIT_688_SORTED_SHA256SUM      = f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c  (EXACT MATCH)
PRE_AUDIT_516_JSON_SORTED_SHA256SUM  = dc586ab6b1a1e7c233624f06cb79aefe06f4b71fce99e0a87a00deb0ae64b8cd
POST_AUDIT_516_JSON_SORTED_SHA256SUM = dc586ab6b1a1e7c233624f06cb79aefe06f4b71fce99e0a87a00deb0ae64b8cd  (EXACT MATCH)
```
*(Forensic precision note on M0's `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00`: as documented in `m1_gen2_iter1_auditor/handoff.md`, M0's inline digest hashed `estimates/benchmark/sample` bytes + `st_mtime_ns` + byte sizes with an unrecorded delimiter; immutability since M0 freeze is conclusively proven at the OS kernel inode level (`688/688` `st_ctime_ns == st_mtime_ns <= 2026-12-07T02:39:22.227863Z`), `516/516` `TEST_READY.md` exact numeric parity, `0/172` `sample.json` anomalies, and byte-identical pre/post canonical sorted 688-file SHA-256 `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`.)*

### 75-Case `new/estimates.json` Reconciliation & Post-Edit Serial Proof
```text
WORKER_HANDOFF_ROWS_RECONCILED       = 75 / 75    (450 / 450 numeric cells: pre-opt median, new median, speedup, Δ%, CI lo, CI hi)
WORKER_TABLE_CELL_MISMATCHES         = 0 / 450
NEW_SAMPLE_JSON_ANOMALIES            = 0 / 75
POST_EDIT_NEW_DIRS                   = 75 / 75    (all strictly > lsq.rs 2026-12-07T07:08:00.700185669Z; 0 non-M1 dirs modified)
POST_EDIT_NEW_FILE_ANOMALIES         = 0          (all files in all 75 new/ dirs have st_ctime_ns == st_mtime_ns > latest .rs)
SERIAL_CAPTURE_WINDOWS:
  1. mc_hot_paths (13/13): 2026-12-07T07:20:26.475882Z .. 07:21:20.575927Z | geomean=1.586x min=1.077x max=4.384x
  2. mc_scaling   (38/38): 2026-12-07T07:21:23.988183Z .. 07:23:15.556526Z | geomean=1.980x min=0.995x max=10.472x  (gap +3.412 s)
  3. mc_extended  (24/24): 2026-12-07T07:23:22.249026Z .. 07:24:54.423921Z | geomean=1.404x min=0.992x max=4.423x   (gap +6.693 s)
WINDOW_OVERLAPS                      = 0
OVERALL_SUMMARY                      = 72/75 improved, geomean=1.707x, median=1.213x, min=0.992x (mc_simulate_paths/gbm_5000x100), max=10.472x (scaling_lmm_forwards_fixed_2y_8_steps/80)
NON_IMPROVED_CHANGE_CIS (all 3 span 0%):
  - scaling_exact_gbm_steps/126:      +0.48%  change 95% CI [-0.49%, +0.99%]
  - scaling_exact_gbm_steps/252:      +0.49%  change 95% CI [-0.86%, +1.23%]
  - mc_simulate_paths/gbm_5000x100:   +0.84%  change 95% CI [-4.75%, +4.77%]
```

---

## 4. Independent Target-Scoped Verification — `PASS`

All commands below were independently executed via canonical `mise run` / `uv run --no-sync python` tasks (zero raw `cargo test`/`cargo clippy`, zero Criterion timing runs):

| Check / Canonical Command | Exit | Verbatim Result |
|---|---:|---|
| `uv run --no-sync python scripts/check_lint_suppressions.py` | `0` | `No forbidden lint suppressions or test-file names in production Rust.` |
| `uv run --no-sync python scripts/check_loc.py` | `0` | `All 2657 Rust source files are within the 2000-line limit.` |
| `uv run --no-sync python scripts/check_ui_boundary.py` | `0` | `UI boundary check passed: no engine or binding file names the registry or the docs site.` |
| `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | `0` | `public input documentation: clean (1 packages)` |
| `mise run rust-lint-crate -- finstack-quant-models` | `0` | `0 warnings` (`Finished dev profile [optimized + debuginfo] target(s) in 0.78s`) |
| `mise run rust-test-filter -- finstack-quant-models lmm_extreme` | `0` | `Summary [   0.042s] 2 tests run: 2 passed, 2158 skipped` |
| `mise run rust-test-filter -- finstack-quant-models brownian_bridge` | `0` | `Summary [   0.947s] 5 tests run: 5 passed, 2155 skipped` |
| `mise run rust-test-filter -- finstack-quant-models prepared_hw1f` | `0` | `Summary [   0.035s] 2 tests run: 2 passed, 2158 skipped` |
| `mise run rust-test-filter -- finstack-quant-models lsq` | `0` | `Summary [   0.115s] 8 tests run: 8 passed, 2152 skipped` |
| `mise run rust-test-filter -- finstack-quant-models lsmc` | `0` | `Summary [   1.072s] 36 tests run: 36 passed, 2124 skipped` |
| `mise run rust-test-filter -- finstack-quant-models qe_` | `0` | `Summary [   2.869s] 44 tests run: 44 passed, 2116 skipped` |
| `mise run rust-test-filter -- finstack-quant-models exact` | `0` | `Summary [   1.486s] 76 tests run: 76 passed, 2084 skipped` |
| `mise run rust-test-filter -- finstack-quant-models philox` | `0` | `Summary [   0.218s] 12 tests run: 12 passed, 2148 skipped` |
| `mise run rust-test-filter -- finstack-quant-models model_schema_contract` | `0` | `Summary [   0.927s] 6 tests run: 6 passed, 2154 skipped` |
| `mise run rust-test-filter -- finstack-quant-models path_state_set_indexed_spots_empty_slice_does_not_allocate_extras` | `0` | `Summary [   0.054s] 1 test run: 1 passed, 2159 skipped` |

Every single one of the 6 newly added Iteration 2 regression tests was individually observed as `PASS` in the live nextest runs above, and all counts (`2`, `5`, `2`, `8`, `36`, `44`, `76`, `12`, `6`) match `m1_gen2_iter2_worker/handoff.md` verbatim.

### Post-Audit Repository Cleanliness Proof
- Auditor modified **zero** repository files (wrote only `progress.md` and `handoff.md` inside `.agents/teamwork/m1_gen2_iter2_auditor/`).
- Post-audit `git diff --name-only | wc -l` = `59` (unchanged); `git diff --cached --name-only | wc -l` = `0` (unchanged).
- Post-audit `pre-opt` canonical sorted 688-file `sha256sum` = `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (byte-identical pre/post audit).
