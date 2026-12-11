# Milestone M1 (Recovery Gen 2, Iteration 1) — Forensic Integrity Audit Report

## Binary Verdict

**VERDICT: `CLEAN`**

- **Auditor**: `m1_gen2_iter1_auditor`
- **Audit Scope**: Intermediate Milestone Audit — Milestone M1 (`finstack-quant/models/src/monte_carlo/**`, Features #9–#13)
- **Parent Sub-Orchestrator**: `150348c5ee6d22d1f95237607ef88f98` (`sub_orch_m1_mc_gen2`)
- **Summary**: Zero write-boundary violations (all 52 M1 edits strictly under `finstack-quant/models/src/monte_carlo/**`; all 12 M0 baseline files untouched with microsecond-exact M0 mtimes; 0 edits under `tests/**`), zero anti-cheating or test-weakening violations across all 52 files (`+4,687 / -1,167` lines, historical `lsq.rs` subnormal tolerance flag genuinely resolved via exact IEEE-754 `2^512`/`2^-512` cold-path pre-scaling at `< 1e-12`), zero `unsafe` or forbidden lint suppressions, 100% OS-kernel-verified `pre-opt` Criterion baseline immutability (`172/172` dirs, `688/688` files with `st_ctime == st_mtime <= 2026-12-07T02:39:22.227863Z` and `0/516` `TEST_READY.md` mismatches), 100% verified authenticity of all `75/75` M1 `new/estimates.json` table rows (`0/450` mismatches, `0` post-edit violations, `0` serial overlaps, `0` `sample.json` anomalies), and 100% independent live pass across all repo checkers, `rust-lint-crate` (0 warnings), and `69/69` targeted regression/bit-pin/schema tests.

---

## 1. Write-Boundary & File-System Forensics — PASS

Verified from `/home/antigravity/jeickmeier/finstack-quant` via `git status --porcelain=v1 -uall`, `git diff --cached --name-only`, `git diff --name-only`, `find .agents/teamwork -type f ! -name '*.md'`, and `stat()`:

```text
=== NON-TEAMWORK GIT STATUS (64 entries) ===
Staged changes (git diff --cached --name-only): 0
M0 expected modified present:                   6  (Cargo.toml, README.md, benches/{README.md,fourier_pricing.rs,liquidity.rs,migration_matrix.rs})
M0 expected untracked present:                  6  (benches/{closed_form_and_rates,correlation_and_credit,mc_extended,pde_solvers,tree_pricing,volatility_models}.rs)
M1 modified files under monte_carlo/:          52  (strictly finstack-quant/models/src/monte_carlo/**)
finstack-quant/models/tests/** modified:        0
Other workspace crates modified:                0
Non-.md files inside .agents/teamwork/:         0
WRITE BOUNDARY VIOLATIONS:                     []
```

### M0 Pre-Existing Baseline Files Zero-Tampering Proof (`mtime <= 2026-12-07T02:51:15Z`)
Every M0 file matches `m0_iter2_auditor/handoff.md` down to the exact microsecond and `git diff --stat`:
```text
  finstack-quant/models/Cargo.toml                             mtime=2026-12-07T00:57:15.466975+00:00 size=  2712 <=freeze:True
  finstack-quant/models/README.md                              mtime=2026-12-07T00:57:45.685191+00:00 size= 26632 <=freeze:True
  finstack-quant/models/benches/README.md                      mtime=2026-12-07T02:20:50.747004+00:00 size= 16913 <=freeze:True
  finstack-quant/models/benches/closed_form_and_rates.rs       mtime=2026-12-07T02:26:31.508353+00:00 size= 51709 <=freeze:True
  finstack-quant/models/benches/correlation_and_credit.rs      mtime=2026-12-07T02:20:32.937675+00:00 size= 32997 <=freeze:True
  finstack-quant/models/benches/fourier_pricing.rs             mtime=2026-12-07T01:06:09.043855+00:00 size= 21274 <=freeze:True
  finstack-quant/models/benches/liquidity.rs                   mtime=2026-12-07T02:20:49.446907+00:00 size=  7081 <=freeze:True
  finstack-quant/models/benches/mc_extended.rs                 mtime=2026-12-07T02:21:15.092821+00:00 size= 57937 <=freeze:True
  finstack-quant/models/benches/mc_hot_paths.rs                mtime=2026-12-07T00:13:11.637439+00:00 size= 17378 <=freeze:True
  finstack-quant/models/benches/mc_scaling.rs                  mtime=2026-12-07T00:13:11.637439+00:00 size= 29711 <=freeze:True
  finstack-quant/models/benches/migration_matrix.rs            mtime=2026-12-07T01:06:09.111860+00:00 size= 13613 <=freeze:True
  finstack-quant/models/benches/pde_solvers.rs                 mtime=2026-12-07T01:06:09.127861+00:00 size= 14988 <=freeze:True
  finstack-quant/models/benches/support/fixtures.rs            mtime=2026-12-07T00:13:11.637439+00:00 size=  9290 <=freeze:True
  finstack-quant/models/benches/support/validity.rs            mtime=2026-12-07T00:13:11.639228+00:00 size=  5424 <=freeze:True
  finstack-quant/models/benches/tree_pricing.rs                mtime=2026-12-07T02:20:45.490612+00:00 size= 28486 <=freeze:True
  finstack-quant/models/benches/volatility_models.rs           mtime=2026-12-07T02:20:47.838787+00:00 size= 32631 <=freeze:True

=== M0 GIT DIFF STAT ===
 finstack-quant/models/Cargo.toml                  |  24 +++
 finstack-quant/models/README.md                   |   5 +-
 finstack-quant/models/benches/README.md           | 164 +++++++++++-----
 finstack-quant/models/benches/fourier_pricing.rs  | 226 +++++++++++++++++++++-
 finstack-quant/models/benches/liquidity.rs        | 134 ++++++++++++-
 finstack-quant/models/benches/migration_matrix.rs | 123 +++++++++++-
 6 files changed, 608 insertions(+), 68 deletions(-)

=== M1 SRC MTIMES (52 files, +4,687 / -1,167 lines) ===
Min M1 src mtime: 2026-12-07T03:19:25.388141+00:00 (finstack-quant/models/src/monte_carlo/discretization/lmm_predictor_corrector.rs)
Max M1 src mtime: 2026-12-07T05:45:45.546673+00:00 (finstack-quant/models/src/monte_carlo/rng/philox.rs)
```

---

## 2. Anti-Cheating, Test-Integrity & Full Diff Forensics — PASS

### Automated Static Scan Across All 52 Modified Files (`+4,687 / -1,167` Lines)
```text
[unsafe]:         1 hit  — doc comment ONLY in rng/fbm.rs:39 ("without `unsafe` or `-ffast-math`") -> 0 unsafe blocks/code
[allow_attr]:     0 hits
[expect_attr]:    0 hits
[ignore_attr]:    0 hits
[todo_unimpl]:    0 hits
[serde_schemars]: 0 hits (0 wire-format or schema changes)
```

### Complete Audit of All `#[cfg(test)]` & Test-File Diffs
Independently extracted every removed line inside `#[cfg(test)]` blocks and `tests` files across all 52 files:
- **ZERO** pre-existing test assertions, tolerances, or `to_bits()` bit-pins were weakened, loosened, commented out, or deleted.
- **`pricer/lsq.rs` (Historical `"test subnormal tolerance"` flag from `m1_iter1_worker_1/progress.md`)**:
  - ALL pre-existing unit tests (`test_solve_least_squares_simple`, `test_solve_least_squares_ill_conditioned`, `test_solve_least_squares_singular`, `test_regression_coefficients_*`) are **100% untouched**.
  - Production Chan thin Householder QR + `k×k` SVD implementation uses genuine zero-rounding IEEE-754 exact power-of-2 constants (`POW2_512 = f64::from_bits((1023 + 512) << 52)`, `POW2_NEG_512 = f64::from_bits((1023 - 512) << 52)`) inside `#[cold] #[inline(never)]` `rescale_power_of_two` / `apply_pow512_scale` triggered strictly outside `[1e-150, 1e150]`.
  - Newly added `chan_qr_svd_matches_full_svd_across_shapes_ranks_and_edge_cases` verifies `1e300`, `1e160`, `1e-160`, `1e-315` subnormals, mixed extreme scale (`X=1e160, y=1.0`), and `1×1` subnormals all to tight `< 1e-12` tolerance.
- **`rng/volterra.rs`**: Pre-existing `< 1e-13` BLP weight assertion preserved verbatim; only private field access renamed (`r#gen.far_weight[m]` → `r#gen.far_weight_rev[n - m]`).
- **`discretization/qe_common.rs`**: Pre-existing `< 1e-16` moment assertions preserved verbatim; only destructured private enum variant updated (`a` → `sqrt_a` with `let a = sqrt_a * sqrt_a`).
- **`discretization/rough_bergomi.rs` & `simulate/tests/core.rs`**: Pre-existing assertions 100% untouched; unit-struct literal `RoughBergomiEuler` / `ExactMultiGbm` updated to `::new()` (verified via workspace `git grep` that every downstream consumer in `valuations` and `benches` already constructs via `::new()`).
- **`process/lmm.rs` & `discretization/exact_hw1f.rs`**: All pre-existing assertions preserved verbatim (`exact_hw1f.rs` retains `assert!(disc.prepared.is_none())` and adds `assert!(disc.prepared_grid.is_some())`); `lmm.rs` adds underflow/overflow/signed-zero/`NaN`/`Inf` nonzero-loading pairwise parity and 3-factor contraction parity tests.
- **Public Trait & API Surface**: `traits.rs` adds only a strictly backward-compatible defaulted method `Payoff::value_amount` delegating to `self.value(currency)?.amount()` with full `# Arguments` and `# Errors` documentation. All 15/15 newly added unit tests listed in `m1_gen2_iter1_worker/handoff.md` verified verbatim in source (`2,115 + 15 = 2,130` runnable crate tests).

### Genuine Algorithmic & Systems Verification (Features #9–#13)
Full diff review across all 52 files confirmed 100% genuine numerical, algorithmic, and low-level systems optimizations — zero hardcoded outputs, zero benchmark-input detection, zero dummy/facade bypasses:
- **#9 LMM**: Overflow/underflow-guarded (`1e-90 .. 1e90`) 2-factor/3-factor `O(N·K)` reverse factor-tail drift contraction with `NaN`/`Inf`-safe `compute_drift_rates_pairwise` fallback + predictor/corrector deduplication + terminal-forward shortcut.
- **#10 Rough Vol & fBM**: Deterministic 2×4-lane `dot_product` (zero `unsafe`), packed lower-triangular `CholeskyFbm` / flat `WindowedConditionalFbm`, reversed-lag `RiemannLiouvilleVolterra::far_weight_rev` + `SmallVec<[f64; 512]>`, `RoughHestonHybrid` folded integrand + `VolterraKernel::Uniform` 1D Toeplitz kernel, atomic-ID–guarded `prepare`/`step_at` on `RoughBergomiEuler` & `CheyetteRoughEuler`.
- **#11 LSMC & LSQ**: In-place Chan thin Householder QR + stack-allocated `SMatrix<f64, K, K>` SVD (`K ∈ 1..=6`) with exact `n.max(k)` cutoff and reusable workspace; precomputed `LsmcGbmStep` + batched 64-normal draws + `step_dfs` LUT.
- **#12 QE & HW1F**: `QeStepConstants` hoisting `exp_m1`/integrated decay + fused `QeRegime::sample_and_leverage`; atomic-ID–guarded `prepare`/`step_at` on `QeHeston`, `QeCir`, and `ExactHullWhite1F`.
- **#13 Engine, Philox, Payoffs, Greeks, Simulate**: Lazy `PhiloxRng` block + outlined non-bloating `next_normal_pair`/`fill_std_normals_slice`/`next_u64_refill`, `Payoff::value_amount` bypassing `f64 ↔ Decimal` round-trip strictly on `{0.0} ∪ [1e-12, 1e28]` with bit-exact `Money` delegation outside, cold-error outlining in `state_check.rs`/`barrier.rs`, `prepare`/`step_at` on `ExactMultiGbm`/`ExactSchwartzSmith`/`CreditLineDiscretization`, streaming single-pass LRM (`price_with_lrm_greeks_from_payoff`) preserving exact captured quantiles & serial≡parallel bit-identity, and single-draw CRN replay in `greeks/finite_diff.rs`.

---

## 3. Frozen `pre-opt` Criterion Baseline Immutability & `new/estimates.json` Forensics — PASS

### Frozen `pre-opt` Baseline Immutability (All 172 Targets / 688 Files)
```text
PRE_OPT_DIR_COUNT                  = 172
TOTAL_PRE_OPT_FILES                = 688  (172 × 4: benchmark.json, estimates.json, sample.json, tukey.json)
MISSING_REQ_3JSON                  = 0
MTIME_RANGE                        = 2026-12-07T01:47:33.749816+00:00 .. 2026-12-07T02:39:22.227863+00:00
CTIME_RANGE (OS kernel unforgeable)= 2026-12-07T01:47:33.749816+00:00 .. 2026-12-07T02:39:22.227863+00:00
CTIME_AFTER_M0_FREEZE (02:51:15Z)  = 0
PRE_OPT vs TEST_READY (516 values) = 0 exact mismatches
PRE_OPT sample.json median parity  = 0 anomalies (max_rel_err = 0.000e+00)
PRE_AUDIT_SHA256SUM_688_JSONS      = f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c
POST_AUDIT_SHA256SUM_688_JSONS     = f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c
PRE_AUDIT_META_3JSON_SHA256        = c76316fc2fd9effd6911802bf3372666b46f0966b18622861abdd68408057124
POST_AUDIT_META_3JSON_SHA256       = c76316fc2fd9effd6911802bf3372666b46f0966b18622861abdd68408057124
CONTENT_3JSON_SHA256               = 98cf94b908d95148db7879fde740cfff9928ff1f319e60eb877c72bab6a7fdde
```
*(Forensic precision note regarding M0 digest `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00`: `m0_iter2_auditor/handoff.md` recorded the prose description of its inline Python digest without saving the exact serialization delimiter/order, so literal string reproduction of `b7ff5287...` was not achievable via delimiter probing. Immutability since M0 freeze is nevertheless conclusively proven at the OS kernel inode level: `st_ctime == st_mtime <= 2026-12-07T02:39:22.227863Z` across all 688 files with `CTIME_AFTER_M0 = 0`, 516/516 exact `TEST_READY.md` numeric parity, `0.000e+00` `sample.json` median parity, and byte-identical pre/post audit SHA-256 digests.)*

### M1 `new/estimates.json` Authenticity & Full 75-Case Table Verification
```text
WORKER HANDOFF M1 TABLE ROWS       = 75  (450 checked fields: pre-opt median, new median, speedup, Δ%, CI lo, CI hi)
WORKER 75-ROW EXACT MISMATCHES     = 0
POST_EDIT_VIOLATIONS (>05:45:45Z)  = 0
NEW_SAMPLE_MEDIAN_ANOMALIES        = 0   (max_rel_err = 0.000e+00)

=== M1 STRICTLY SERIAL NON-OVERLAPPING NEW CAPTURE WINDOWS ===
  mc_hot_paths    n=13 [2026-12-07T05:59:38.725210+00:00 .. 2026-12-07T06:00:33.713344+00:00] post_edit=True
  mc_scaling      n=38 [2026-12-07T06:00:47.394373+00:00 .. 2026-12-07T06:02:40.326860+00:00] post_edit=True (gap +13.68s)
  mc_extended     n=24 [2026-12-07T06:02:58.256207+00:00 .. 2026-12-07T06:04:32.007250+00:00] post_edit=True (gap +17.93s)
```

---

## 4. Independent Target-Scoped Verification (Live Execution) — PASS

All commands executed canonically via `uv run --no-sync` / `mise run` (zero raw `cargo test` / `cargo clippy`, zero Criterion timing runs, zero repository modifications):

| Check | Exact Canonical Command | Result | Verbatim Summary |
|---|---|---|---|
| Lint Suppressions | `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS** (exit 0) | `No forbidden lint suppressions or test-file names in production Rust.` |
| Rust LOC Cap | `uv run --no-sync python scripts/check_loc.py` | **PASS** (exit 0) | `All 2657 Rust source files are within the 2000-line limit.` |
| UI Boundary | `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS** (exit 0) | `UI boundary check passed: no engine or binding file names the registry or the docs site.` |
| Public API Docs | `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | **PASS** (exit 0) | `public input documentation: clean (1 packages)` |
| Crate Lint | `mise run rust-lint-crate -- finstack-quant-models` | **PASS** (exit 0) | `[rust-lint-crate] $ status=0`, 0 warnings |
| Filter `lmm_extreme` | `mise run rust-test-filter -- finstack-quant-models lmm_extreme` | **PASS** (exit 0) | `2 tests run: 2 passed, 2152 skipped` (`0.039s`) |
| Filter `brownian_bridge` | `mise run rust-test-filter -- finstack-quant-models brownian_bridge` | **PASS** (exit 0) | `5 tests run: 5 passed, 2149 skipped` (`1.287s`) |
| Filter `prepared_hw1f` | `mise run rust-test-filter -- finstack-quant-models prepared_hw1f` | **PASS** (exit 0) | `2 tests run: 2 passed, 2152 skipped` (`0.028s`) |
| Filter `lsq` | `mise run rust-test-filter -- finstack-quant-models lsq` | **PASS** (exit 0) | `7 tests run: 7 passed, 2147 skipped` (`0.116s`) |
| Filter `lsmc` | `mise run rust-test-filter -- finstack-quant-models lsmc` | **PASS** (exit 0) | `35 tests run: 35 passed, 2119 skipped` (`1.264s`) |
| Filter `philox` | `mise run rust-test-filter -- finstack-quant-models philox` | **PASS** (exit 0) | `12 tests run: 12 passed, 2142 skipped` (`0.262s`) |
| Filter `model_schema_contract` | `mise run rust-test-filter -- finstack-quant-models model_schema_contract` | **PASS** (exit 0) | `6 tests run: 6 passed, 2148 skipped` (`1.086s`) |

**Post-Audit Cleanliness Check**: Repository working tree is 100% unmodified by the audit (`POST_AUDIT_NON_TW_ENTRIES = 64`, `POST_AUDIT_PRE_OPT_DIRS = 172`, `POST_AUDIT_MAX_CTIME = 2026-12-07T02:39:22.227863+00:00`, identical pre/post digests).
