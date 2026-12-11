# Milestone M0 (Iteration 2 — Intermediate Track Audit) Forensic Audit Report

## Binary Verdict

**VERDICT: `CLEAN`**

Zero write-boundary violations, zero anti-cheating or lint-suppression violations, zero `pre-opt` baseline integrity anomalies (172 / 172 artifacts, 516 / 516 exact numeric matches, 0 sample-median discrepancies, 0 mtime/serial-window overlaps), and 100% live execution pass (`rust-lint-crate` exit 0, `check_lint_suppressions.py` exit 0, `check_loc.py` exit 0, 92 / 92 `--test` `Success` with 0 warnings across all 6 Iteration 2 modified targets). All 172 `target/criterion/**/pre-opt` artifacts remain cryptographically identical post-audit.

---

## 1. Strict Write-Boundary Forensics

Executed `2026-12-07T02:44:28Z` from `/home/antigravity/jeickmeier/finstack-quant`.

### Verbatim `git status --short --untracked-files=all` (excluding `.agents/teamwork/` markdown state files)
```text
 M finstack-quant/models/Cargo.toml
 M finstack-quant/models/README.md
 M finstack-quant/models/benches/README.md
 M finstack-quant/models/benches/fourier_pricing.rs
 M finstack-quant/models/benches/liquidity.rs
 M finstack-quant/models/benches/migration_matrix.rs
?? finstack-quant/models/benches/closed_form_and_rates.rs
?? finstack-quant/models/benches/correlation_and_credit.rs
?? finstack-quant/models/benches/mc_extended.rs
?? finstack-quant/models/benches/pde_solvers.rs
?? finstack-quant/models/benches/tree_pricing.rs
?? finstack-quant/models/benches/volatility_models.rs
```

- **Staged changes (`git diff --cached --stat`)**: Empty (0 files staged).
- **`src/` & `tests/` diff (`git diff finstack-quant/models/src/ finstack-quant/models/tests/`)**: Empty (0 lines changed).
- **Untouched bench targets & support (`git diff HEAD -- finstack-quant/models/benches/mc_hot_paths.rs finstack-quant/models/benches/mc_scaling.rs finstack-quant/models/benches/support/`)**: Empty (0 lines changed; mtimes remain initial checkout `2026-12-07T00:13:11Z`).
- **`.agents/teamwork/` hygiene**: Contains strictly team coordination markdown files (`ORIGINAL_REQUEST.md`, `PROJECT.md`, `BRIEFING.md`, `DISPATCH.md`, `GATE_STATUS.md`, `progress.md`, `handoff.md`); zero source, probe, test, or data files.

### Verbatim `git diff --stat`
```text
 finstack-quant/models/Cargo.toml                  |  24 +++
 finstack-quant/models/README.md                   |   5 +-
 finstack-quant/models/benches/README.md           | 164 +++++++++++-----
 finstack-quant/models/benches/fourier_pricing.rs  | 226 +++++++++++++++++++++-
 finstack-quant/models/benches/liquidity.rs        | 134 ++++++++++++-
 finstack-quant/models/benches/migration_matrix.rs | 123 +++++++++++-
 6 files changed, 608 insertions(+), 68 deletions(-)
```

### Verbatim `git diff finstack-quant/models/Cargo.toml finstack-quant/models/README.md`
```diff
diff --git a/finstack-quant/models/Cargo.toml b/finstack-quant/models/Cargo.toml
index 614cecc8..f9168d3f 100644
--- a/finstack-quant/models/Cargo.toml
+++ b/finstack-quant/models/Cargo.toml
@@ -72,6 +72,30 @@ harness = false
 name = "liquidity"
 harness = false
 
+[[bench]]
+name = "pde_solvers"
+harness = false
+
+[[bench]]
+name = "tree_pricing"
+harness = false
+
+[[bench]]
+name = "volatility_models"
+harness = false
+
+[[bench]]
+name = "closed_form_and_rates"
+harness = false
+
+[[bench]]
+name = "correlation_and_credit"
+harness = false
+
+[[bench]]
+name = "mc_extended"
+harness = false
+
 [lints]
 workspace = true
 
diff --git a/finstack-quant/models/README.md b/finstack-quant/models/README.md
index 852bf1d9..905c7c64 100644
--- a/finstack-quant/models/README.md
+++ b/finstack-quant/models/README.md
@@ -33,10 +33,7 @@ valuations crate depends on this one. The checked-in schemas under
 written by the umbrella's `gen_models_schemas` binary
 (`cargo run -p finstack-quant --bin gen_models_schemas -- --write`).
 
-The crate has **no cargo features**; `[features] default = []`. Rayon is an
-unconditional dependency. A few convenience entry points (`EuropeanPricer`,
-`pricer::heston`, `greeks::gbm_european`) force serial execution under
-`#[cfg(target_arch = "wasm32")]` because no thread pool exists there.
+The crate enables `json-schema` by default (`default = ["json-schema", "finstack-quant-core/default", "finstack-quant-cashflows/default"]`); there is no `mc` feature and all numerical modules are always compiled. `rayon` is a target-gated dependency (`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`), so `wasm32` builds exclude `rayon` and run serially without a thread pool.
 
 ## Public surface
```

Confirmed: `Cargo.toml` adds strictly the 6 `[[bench]]` declarations (zero dependency/feature changes), and `models/README.md` accurately matches `[features]` and `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` in `Cargo.toml`.

---

## 2. Anti-Cheating Source Inspection

### Automated Static Scan Across All 13 `.rs` Files Under `finstack-quant/models/benches/`
```text
Total .rs files under finstack-quant/models/benches: 13
  finstack-quant/models/benches/closed_form_and_rates.rs: 1349 lines, mtime=2026-12-07T02:26:31.508353Z
  finstack-quant/models/benches/correlation_and_credit.rs: 831 lines, mtime=2026-12-07T02:20:32.937675Z
  finstack-quant/models/benches/fourier_pricing.rs: 520 lines, mtime=2026-12-07T01:06:09.043855Z
  finstack-quant/models/benches/liquidity.rs: 166 lines, mtime=2026-12-07T02:20:49.446907Z
  finstack-quant/models/benches/mc_extended.rs: 1540 lines, mtime=2026-12-07T02:21:15.092821Z
  finstack-quant/models/benches/mc_hot_paths.rs: 423 lines, mtime=2026-12-07T00:13:11.637439Z
  finstack-quant/models/benches/mc_scaling.rs: 726 lines, mtime=2026-12-07T00:13:11.637439Z
  finstack-quant/models/benches/migration_matrix.rs: 338 lines, mtime=2026-12-07T01:06:09.111860Z
  finstack-quant/models/benches/pde_solvers.rs: 379 lines, mtime=2026-12-07T01:06:09.127861Z
  finstack-quant/models/benches/support/fixtures.rs: 287 lines, mtime=2026-12-07T00:13:11.637439Z
  finstack-quant/models/benches/support/validity.rs: 131 lines, mtime=2026-12-07T00:13:11.639228Z
  finstack-quant/models/benches/tree_pricing.rs: 756 lines, mtime=2026-12-07T02:20:45.490612Z
  finstack-quant/models/benches/volatility_models.rs: 842 lines, mtime=2026-12-07T02:20:47.838787Z

[allow_attr]: 7 hits (ALL exclusively in unmodified HEAD files: mc_hot_paths.rs:7-8, mc_scaling.rs:6-7, support/fixtures.rs:8-10; 0 hits in all 10 new/modified bench files)
[expect_attr]: 0 hits
[ignore_attr]: 0 hits
[unsafe_kw]: 0 hits
[todo_fixme]: 0 hits
[todo_unimpl_macro]: 0 hits
[commented_assert]: 0 hits
[block_commented_assert]: 0 hits
[skip_cfg]: 0 hits
```

### Line-by-Line Verification of All 6 Iteration 2 Modified Targets + Untouched Targets
- **64 / 64 Pre-Existing Criterion IDs Preserved Verbatim**: Verified against `HEAD` (`mc_hot_paths`: 13, `mc_scaling`: 38, `fourier_pricing`: 7, `migration_matrix`: 4, `liquidity`: 2 = 64 preserved; 0 groups dropped or renamed).
- **`mc_extended.rs`**:
  - **B1**: `RoughBergomiEuler::new()` + `disc.prepare(&process, &grid)` (`:792-793`) and `CheyetteRoughEuler::new()` + `disc.prepare(proc, &grid)` (`:876-877`) run once per 500-path timed batch; `payoff.reset()` precedes every `simulate_path_fractional` (`:822`, `:906`); zero-base-vol controls on `cheyette_rough` (`:933-956`) verify `phi(1.0) == 0.03` (`< 1e-12`) and exact Euler drift `0.03 + 0.01 * (1 - 0.03 / 64)^64` (`< 1e-12`).
  - **B5**: Zero-vol exact controls for `autocallable_12q` (`:546-578`, exact autocall at quarter 7 `< 1e-10`) and `cliquet_12m` (`:644-673`, `first.stderr > 0.0` + exact `100 * 12 * exp_m1(0.03/12) * df` `< 1e-10`); exact closed-form GBM `norm_cdf` expectation on `range_accrual_252` (`:730-747`).
  - **Rev 2 #1**: `bs_greeks_ref()` (`:139-154`) called inside each selected `|b|` closure (`:1188`, `:1234`, `:1267`).
  - **Rev 2 #3 / Polish #6 / Adv #1**: Timed `assert!` removed from `bench_mc_cholesky_fbm` `b.iter`, `black_box(out.as_slice())` used (`:1521-1524`), dirty-buffer `vec![999.0_f64; n]` bitwise overwrite preflight added (`:1476-1491`).
- **`closed_form_and_rates.rs`**:
  - **B4**: Independent `independent_bs` using core `norm_cdf` directly (`:62-81`, never calls `bs_price`), verifying all 256 calls/puts + ATM time value in `bs_price_many_256` (`:284-302`), ATM closed-form formulas in `black76_64` (`:495-506`), `bachelier_64` (`:542-552`), and `bond_option_64` (`:927-946`, plus independent `hw_bond_vol` `< 1e-13`), plus strict positivity on all 32 barrier pairs (`:677-686`) and independent Reiner-Rubinstein reflection checks (`:705-728`).
  - **B6**: `asian_geom_252` uses `Throughput::Elements(1)` (`:565`), verifies 1-fixing `== bs_price` (`:581-585`) and 252-fixing Kemna-Vorst independent BS check (`:587-606`).
  - **Rev 2 #2 / Adv #3**: `black_box(&pricer)` and `black_box(&coeffs)` wrapped in `mc_tarn_2048_20q` (`:1161-1162`) and `lsmc_callable_2048_12q` (`:1240-1241`).
  - **Polish #4 & #5**: Bitwise repeat checks on all 6 `BsGreeks` fields for both calls and puts (`:358-365`); `bs_p_max` + strict `>` over vanilla on all 4 lookbacks (`:800-813`).
- **`correlation_and_credit.rs`**:
  - **B2**: Three non-short-circuiting solvent deterministic controls (`r=+0.05 -> true`, `r=-0.05 -> false`, `r=0.0 -> false`) on `state` (`asset_value=140, notional=100, coupon=8`) in `nested_mc_toggle_1000` (`:681-696`).
  - **Rev 2 #4 / Polish #3**: `copula_pds_fixture()` (`:78-84`) inside each of the 4 `|b|` closures (`:91`, `:124`, `:157`, `:190`); strict factor-monotonicity checks across all 4 copulas (`:113-117`, `:146-150`, `:179-183`, `:212-216`).
- **`tree_pricing.rs`**:
  - **B3**: Computes `p_no_coupons` (`:620-622`), asserts `p1 < p_no_coupons - 1e-6` (`:633-636`), and checks 12-step zero-vol (`RatesCreditConfig::default()`, verified zero-vol in `src/trees/two_factor_rates_credit/tree.rs:198-203`) interior-coupon equivalence `folded_det` vs `direct_det` `< 1e-8` (`:639-688`).
  - **Polish #8**: `SurvivalOnlyValuator` (`:92-109`) verifies calibrated 5Y survival probability `< 1e-8` in `calibrate_50` (`:507-514`).
- **`volatility_models.rs`**:
  - **B5**: `fx_delta_surface/eval_batch_64` verifies exact 1Y pillar vol recovery (`25P, 25C, 10P, 10C`) via `get_fx_delta_vol` to `< 1e-12` (`:726-762`).
  - **Polish #1 & #2**: `local_vol_calibration/2x5` compares interior nodes against analytical `SKEWED_SSVI.local_vol` `< 0.03` (`:519-529`); `vol_surface_arbitrage/10x25` asserts `cov.evaluated > 0` (`:621`).
- **`liquidity.rs`**:
  - **Polish #7**: Zero-risk-aversion TWAP analytical check (`quantities[i] == 250_000.0 / n as f64` `< 1e-9`) in `almgren_chriss_trajectory/{20_steps,252_steps}` (`:137-146`).
- **Untouched targets (`mc_hot_paths.rs`, `mc_scaling.rs`, `fourier_pricing.rs`, `migration_matrix.rs`, `pde_solvers.rs`) & `benches/README.md`**: Audited diffs/sources; zero dead-code elimination, genuine `black_box` consumption, accurate README (`local_vol_calibration/2x5` notes `(PDE-calibrated nonzero-carry SSVI, sample size 20)` at line 143).

---

## 3. Forensic Verification of ALL 172 `target/criterion/**/pre-opt` Artifacts

### Artifact Completeness, Source-to-Artifact Mapping & Numeric Parity (516 / 516 Values)
```text
Found pre-opt directories: 172
Missing required files across pre-opt dirs: 0   (all 172 have estimates.json, benchmark.json, sample.json)
Parsed handoff IDs: 172
Handoff breakdown: Preserved=64, New=108, Total=172
ONLY_ON_DISK = []
ONLY_IN_HANDOFF = []
Discovered 63 distinct benchmark_group names across 11 target .rs files.
Unmapped benchmark group_ids: []

=== NUMERIC VERIFICATION (516 VALUES: 172 medians + 172 CI lo + 172 CI hi) ===
Exact formatted string mismatches: 0
Numeric rounding-bound mismatches: 0
Sample.json recomputed median anomalies (rel_err >= 1e-9): 0
Max relative error (estimates.json median vs recomputed sample.json median): 0.000e+00
Sample count range across 172 benchmarks: [10, 20]   (matches mise.toml FQ_BENCH_SAMPLE_SIZE default 10 & explicit sample_size(20))
Zero/non-monotonic/constant anomalies: 0

=== asian_geom_252 benchmark.json throughput ===
throughput = {"Elements": 1}
```

### Target Mtimes & Strictly Serial Non-Overlapping Capture Windows (All 11 / 11 Targets)
```text
  fourier_pricing          | n=13 | rs=2026-12-07T01:06:09Z | pre-opt=[01:47:33Z .. 01:48:57Z] | after_rs=True | Untouched (Iter 1 verified)
  migration_matrix         | n= 8 | rs=2026-12-07T01:06:09Z | pre-opt=[01:49:00Z .. 01:49:17Z] | after_rs=True | Untouched (Iter 1 verified)
  pde_solvers              | n= 8 | rs=2026-12-07T01:06:09Z | pre-opt=[01:49:33Z .. 01:49:55Z] | after_rs=True | Untouched (Iter 1 verified)
  mc_hot_paths             | n=13 | rs=2026-12-07T00:13:11Z | pre-opt=[01:55:19Z .. 01:56:27Z] | after_rs=True | Untouched (Iter 1 verified)
  mc_scaling               | n=38 | rs=2026-12-07T00:13:11Z | pre-opt=[01:56:30Z .. 01:58:26Z] | after_rs=True | Untouched (Iter 1 verified)
  liquidity                | n= 5 | rs=2026-12-07T02:20:49Z | pre-opt=[02:34:15Z .. 02:34:25Z] | after_rs=True | Refreshed in Iter 2
  tree_pricing             | n=13 | rs=2026-12-07T02:20:45Z | pre-opt=[02:34:29Z .. 02:35:03Z] | after_rs=True | Refreshed in Iter 2
  volatility_models        | n=17 | rs=2026-12-07T02:20:47Z | pre-opt=[02:35:06Z .. 02:36:05Z] | after_rs=True | Refreshed in Iter 2
  closed_form_and_rates    | n=16 | rs=2026-12-07T02:26:31Z | pre-opt=[02:36:08Z .. 02:36:48Z] | after_rs=True | Refreshed in Iter 2
  correlation_and_credit   | n=17 | rs=2026-12-07T02:20:32Z | pre-opt=[02:36:51Z .. 02:37:36Z] | after_rs=True | Refreshed in Iter 2
  mc_extended              | n=24 | rs=2026-12-07T02:21:15Z | pre-opt=[02:37:43Z .. 02:39:22Z] | after_rs=True | Refreshed in Iter 2

=== SERIAL OVERLAP CHECK ===
  fourier_pricing          -> migration_matrix         : gap = +3.681 s
  migration_matrix         -> pde_solvers              : gap = +15.445 s
  pde_solvers              -> mc_hot_paths             : gap = +324.040 s
  mc_hot_paths             -> mc_scaling               : gap = +3.481 s
  mc_scaling               -> liquidity                : gap = +2149.380 s
  liquidity                -> tree_pricing             : gap = +3.904 s
  tree_pricing             -> volatility_models        : gap = +3.229 s
  volatility_models        -> closed_form_and_rates    : gap = +3.224 s
  closed_form_and_rates    -> correlation_and_credit   : gap = +3.411 s
  correlation_and_credit   -> mc_extended              : gap = +6.433 s
Total window overlaps: 0
Total rs->pre-opt mtime violations: 0
```

---

## 4. Independent Live Execution Spot-Checks

All commands executed via canonical `mise run` / `uv run --no-sync` tasks (zero direct `cargo test` / `cargo clippy`, zero `--save-baseline pre-opt`).

### Crate Lint, Suppressions & LOC Checks
- `mise run rust-lint-crate -- finstack-quant-models` (`02:46:39Z` → `02:47:27Z`):
  ```text
  [rust-lint-crate] $ status=0
      Finished `dev` profile [optimized + debuginfo] target(s) in 0.32s
  ```
- `uv run --no-sync python scripts/check_lint_suppressions.py`:
  ```text
  No forbidden lint suppressions or test-file names in production Rust.
  ```
- `uv run --no-sync python scripts/check_loc.py`:
  ```text
  38 Rust source file(s) between 1000 and 2000 lines; --full lists them.
  All 2657 Rust source files are within the 2000-line limit.
  ```

### Sequential `--test` Verification Across ALL 6 Iteration 2 Modified Targets (`02:47:42Z` → `02:47:58Z`)
```text
target=liquidity              exit=0 success_count=5  warning_count=0
target=tree_pricing           exit=0 success_count=13 warning_count=0
target=volatility_models      exit=0 success_count=17 warning_count=0
target=closed_form_and_rates  exit=0 success_count=16 warning_count=0
target=correlation_and_credit exit=0 success_count=17 warning_count=0
target=mc_extended            exit=0 success_count=24 warning_count=0
=== SUMMARY: total_success=92 total_warnings=0 ===
```

### Post-Audit `pre-opt` Immutability & Cleanliness Proof
Aggregate SHA-256 over all 172 × 3 (`estimates.json`, `benchmark.json`, `sample.json`) contents + `st_mtime_ns` + byte sizes:
```text
PRE_OPT_DIR_COUNT       = 172
PRE_AUDIT_PREOPT_DIGEST = b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00
POST_AUDIT_PREOPT_DIGEST= b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00
IMMUTABLE_EXACT_MATCH   = True
```
Temporary audit log directory created via `mktemp -d` was removed via `trap 'rm -rf ...' EXIT`. Repository working tree is 100% unmodified by the audit.
