# Milestone M0 (Iteration 1) — Reviewer 2 (Secondary) Handoff

## Final Verdict: `REQUEST_CHANGES`

All **64 / 64** pre-existing Criterion IDs are preserved 100% verbatim, all **172 / 172** `pre-opt` baseline JSON files exist with finite positive medians, all **8 / 8** required test and `--test` verification commands pass, `fourier_pricing.rs` / `benches/README.md` / `models/README.md` documentation drift is cleanly fixed, and 6 of the 9 edited/created bench files (`fourier_pricing.rs`, `migration_matrix.rs`, `liquidity.rs`, `pde_solvers.rs`, `tree_pricing.rs`, `volatility_models.rs`) pass every hygiene rule without defect.

However, the exhaustive line-by-line hygiene audit uncovered **4 concrete benchmark-hygiene violations** (3 blocking, 1 minor) across `mc_extended.rs`, `closed_form_and_rates.rs`, and `correlation_and_credit.rs` that should be fixed (and the affected targets' `pre-opt` baselines re-captured) before freezing M0 and starting M1.

---

## 1. Required Changes (Exact `file:line` Citations)

### Blocking #1 — Preflight Model Call Executed Unconditionally for Filtered-Out Cases
- **Location**: `finstack-quant/models/benches/mc_extended.rs:1046-1059` (`bench_mc_greeks`)
- **Finding**:
  ```rust
  let bs = bs_greeks(
      &OptionMarketParams { ... },
      365.0,
  )
  .expect("BS greeks")
  .expect("regular domain");
  ```
  This reference model evaluation is placed **outside** the `group.bench_function(..., |b| { ... })` closures. Criterion invokes every registered group function unconditionally before applying `--filter`, so `bs_greeks(...)` runs (and would panic on failure) even when filtering to an unrelated case (e.g., `--filter mc_cholesky_fbm`).
- **Violated Rule**: *"Untimed numerical & determinism (`to_bits()`) preflight placed INSIDE each selected case closure (never timed inside `b.iter`, never executed unconditionally for filtered-out cases)"*, `mc_extended.rs:4-5`, and `benches/README.md:25-26`.
- **Required Fix**: Move the reference computation into a small helper `fn bs_greeks_ref() -> OptionGreeks` (matching `fn bs_call_ref()` at `mc_extended.rs:125`) and call it inside each of the three `|b|` closures (`lrm_delta_vega`, `finite_diff_delta_crn`, `finite_diff_gamma_crn`).

### Blocking #2 — Missing `std::hint::black_box` on Inputs Inside `b.iter`
- **Locations**:
  - `finstack-quant/models/benches/closed_form_and_rates.rs:996-1002` (`rates_hw1f_engines/mc_tarn_2048_20q`)
  - `finstack-quant/models/benches/closed_form_and_rates.rs:1075-1081` (`rates_hw1f_engines/lsmc_callable_2048_12q`)
- **Finding**: Both `b.iter` closures wrap only the return value in `black_box(...)` and apply `black_box` to **zero** inputs:
  ```rust
  // line 996-1002:
  b.iter(|| {
      black_box(
          pricer
              .price(|| TarnPayoff::new(Arc::clone(&coeffs)))
              .expect("bench: HW1F MC TARN"),
      )
  });

  // line 1075-1081:
  b.iter(|| {
      black_box(
          pricer
              .price(CallableNotePayoff::new)
              .expect("bench: HW1F LSMC callable"),
      )
  });
  ```
- **Violated Rule**: *"`std::hint::black_box` on inputs AND outputs inside every `b.iter`"*.
- **Required Fix**: Wrap the receiver/input references with `black_box`:
  - Line 998: `black_box(&pricer).price(|| TarnPayoff::new(Arc::clone(black_box(&coeffs))))`
  - Line 1077: `black_box(&pricer).price(CallableNotePayoff::new)`

### Blocking #3 — Preflight Assertion Timed Inside `b.iter` (Micro-Benchmark)
- **Location**: `finstack-quant/models/benches/mc_extended.rs:1385-1389` (`mc_cholesky_fbm/{64,128}`)
- **Finding**:
  ```rust
  b.iter(|| {
      generator.generate(black_box(&normals), &mut out);
      assert!(out[n - 1].is_finite());
      black_box(&out);
  });
  ```
  `assert!(out[n - 1].is_finite());` at line 1387 runs on every timed iteration of a `2.88 µs` (`n=64`) micro-benchmark, despite full-vector finiteness already being checked in the untimed preflight at line 1350 (`assert!(out1.iter().all(|v| v.is_finite()));`). Additionally, `black_box(out.as_slice())` (matching `pde_solvers.rs:364`) is clearer than `black_box(&out)`.
- **Violated Rule**: *"Untimed numerical & determinism (`to_bits()`) preflight placed INSIDE each selected case closure (never timed inside `b.iter`)"* and `mc_extended.rs:4-5`.
- **Required Fix**: Remove `assert!(out[n - 1].is_finite());` from `b.iter` and change line 1388 to `black_box(out.as_slice());`.

### Minor #4 — Fixture Allocation/Computation Executed Unconditionally for Filtered-Out Cases
- **Location**: `finstack-quant/models/benches/correlation_and_credit.rs:82-86` (`bench_copula_conditional_pd`)
- **Finding**:
  ```rust
  let pds: Vec<f64> = (0..PORTFOLIO_NAMES)
      .map(|i| 0.01 + 0.0008 * i as f64)
      .collect();
  let avg_pd = pds.iter().sum::<f64>() / pds.len() as f64;
  let rho = 0.30_f64;
  ```
  Allocates `pds` and computes `avg_pd` unconditionally before Criterion filters `copula_conditional_pd/*` cases, contradicting `benches/README.md:25-26` (*"Fixture construction and numerical preflight run inside the selected Criterion closure, before `b.iter`. A filter excludes unrelated fixtures and their preflight."*).
- **Recommended Fix**: Move `pds`/`avg_pd` into a helper `fn copula_pds_fixture() -> (Vec<f64>, f64)` invoked inside each of the four selected `|b|` closures.

### Baseline Refresh Note After Fixing #1–#4
Because Blocking #2 and #3 alter timed `b.iter` bodies in `closed_form_and_rates` and `mc_extended` (and #4 edits `correlation_and_credit`), after applying the fixes the worker should re-run `--test` and serially re-capture `--save-baseline pre-opt` for the touched targets (`mc_extended`, `closed_form_and_rates`, and `correlation_and_credit`) so `target/criterion/**/pre-opt` matches the final M0 code 1:1.

---

## 2. Verification Area 1 — Preservation of ALL 64 Existing Criterion IDs (`PASS`)

Verified via `git diff`, source inspection of all 5 pre-existing files, and direct scan of `target/criterion/**/pre-opt/estimates.json`:

| Target | Git Status | Preserved IDs | Verification |
|---|---|---:|---|
| `mc_hot_paths.rs` | Untouched | **13 / 13** | Exact match (`european_pricer/paths/10000`, `lsmc_pricer/estimators/5000_physical_paths_10000`, `lsq_regression/observations/500`, `heston_qe_pricer/paths/5000`, `rough_heston_step/steps/{100,252}`, `hw1f_pricer/paths/20000`, `sobol_bridge_price/*` [6]) |
| `mc_scaling.rs` | Untouched | **38 / 38** | Exact match across all 13 groups (`scaling_*` [37] + `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` [1]) |
| `fourier_pricing.rs` | Edited (additive + polish) | **7 / 7** | Exact match (`cos_batch/{16,64,256}` + `heston_fourier_scalar_batch/{1,16,64,256}`); added `Throughput::Elements` and `to_bits()` repeat checks without changing timed boundaries |
| `migration_matrix.rs` | Edited (additive only) | **4 / 4** | `benchmark_migration` completely untouched (`migration/simulate_1000_physical_paths/{5,10}`, `migration/empirical_matrix_500_per_state_{2500_physical_paths/5,5000_physical_paths/10}`) |
| `liquidity.rs` | Edited (additive + polish) | **2 / 2** | Exact match (`models_liquidity_estimators/{roll_effective_spread_16384,amihud_illiquidity_16384}`); added output `black_box` and `to_bits()` repeat checks |
| **Total** | — | **64 / 64** | **0 missing, 0 renamed, 0 regressions** |

Additional inventory checks:
- **Total `target/criterion/**/pre-opt/estimates.json` files**: **172 / 172** present, **0** invalid or non-positive medians.
- **Documentation parity (`benches/README.md`)**: **172 / 172** benchmark IDs accurately documented (0 missing); `fourier_pricing.rs:6-8` fixed stale `cos_strip` / 128-term comment to `bs_cos_price`, `merton_jump_cos_price`, `vg_cos_price` with `CosConfig::new(64, 10.0, 1e-8)`; `models/README.md:36` fixed stale Cargo feature / `rayon` note to match `Cargo.toml:33-46`.
- **Write-boundary integrity**: **0** files touched under `finstack-quant/models/src/` or `finstack-quant/models/tests/`; `finstack-quant/models/Cargo.toml` added only the 6 `[[bench]]` stanzas (`harness = false`).

---

## 3. Verification Area 2 — Per-File Code Quality & Hygiene Matrix (All 9 Files)

| File | Groups / Cases | `Throughput::Elements` | `black_box` (Inputs & Outputs) | Preflight Scoping (Inside `\|b\|`, Outside `b.iter`) | `to_bits()` / Exact Repeat & Fixed Seeds | Zero `#[allow]` / `#[expect]` | Status |
|---|---:|---|---|---|---|---|---|
| `fourier_pricing.rs` | 4 / 13 | 4/4 groups | PASS (all 13) | PASS | PASS (deterministic) | PASS (0) | **PASS** |
| `migration_matrix.rs` | 3 / 8 | 3/3 groups | PASS (all 8) | PASS | PASS (seeds `42`, `7`) | PASS (0) | **PASS** |
| `liquidity.rs` | 2 / 5 | 2/2 groups | PASS (all 5) | PASS | PASS (deterministic) | PASS (0) | **PASS** |
| `pde_solvers.rs` | 4 / 8 | 4/4 groups | PASS (all 8) | PASS | PASS (deterministic) | PASS (0) | **PASS** |
| `tree_pricing.rs` | 4 / 13 | 4/4 groups | PASS (all 13) | PASS | PASS (seed `42`) | PASS (0) | **PASS** |
| `volatility_models.rs` | 10 / 17 | 10/10 groups | PASS (all 17) | PASS | PASS (deterministic) | PASS (0) | **PASS** |
| `closed_form_and_rates.rs` | 5 / 16 | 5/5 groups | **FAIL** (`:996-1002`, `:1075-1081` missing input `black_box`) | PASS | PASS (seed `42`) | PASS (0) | **CHANGES** |
| `correlation_and_credit.rs` | 5 / 17 | 5/5 groups | PASS (all 17) | **MINOR** (`:82-86` fixture `pds`/`avg_pd` outside `\|b\|`) | PASS (seeds `42`, `100`, `777`, `888`, `0.42`) | PASS (0) | **CHANGES** |
| `mc_extended.rs` | 6 / 24 | 6/6 groups | PASS (all 24; recommend `out.as_slice()` at `:1388`) | **FAIL** (`:1046-1059` `bs_greeks` outside `\|b\|`; `:1387` `assert!` inside `b.iter`) | PASS (seed `42`) | PASS (0) | **CHANGES** |

Other quality checks:
- Zero forbidden `#![allow(...)]` / `#[allow(...)]` / `#[expect(...)]` attributes in any of the 9 files (confirmed via grep and `scripts/check_lint_suppressions.py`).
- No dead code, no speculative abstractions, clean readability, all file LOC well under the 2,000-line limit (largest is `mc_extended.rs` at 1,406 LOC).
- Note: `ToggleExerciseModel::optimal` (`correlation_and_credit.rs:639`) verified deterministic via `uniform_to_seed(0.42_f64.to_bits())` SplitMix64 in `src/credit/toggle_exercise.rs:329`.

---

## 4. Verification Area 3 — Executed Tests & Scoped Bench `--test` Runs (`PASS`)

All commands run canonically via `mise run` (zero direct `cargo test` / `cargo clippy`, zero `--save-baseline pre-opt`):

| # | Command | Exit | Result |
|---|---|---:|---|
| 1 | `mise run rust-test-filter -- finstack-quant-models lmm_extreme` | 0 | **2 passed**, 0 failed |
| 2 | `mise run rust-test-filter -- finstack-quant-models stepper_bit_pin` | 0 | **1 passed**, 0 failed |
| 3 | `mise run rust-test-filter -- finstack-quant-models binomial_tree_prices_are_bit_pinned` | 0 | **1 passed**, 0 failed |
| 4 | `mise run rust-test-filter -- finstack-quant-models model_schema_contract` | 0 | **6 passed**, 0 failed |
| 5 | `mise run rust-test-filter -- finstack-quant-models portfolio_loss` | 0 | **19 passed**, 0 failed |
| 6 | `mise run rust-bench-crate -- finstack-quant-models fourier_pricing --test` | 0 | **13 / 13 `Success`** |
| 7 | `mise run rust-bench-crate -- finstack-quant-models migration_matrix --test` | 0 | **8 / 8 `Success`** |
| 8 | `mise run rust-bench-crate -- finstack-quant-models liquidity --test` | 0 | **5 / 5 `Success`** |
| 9 | `uv run --no-sync python scripts/check_lint_suppressions.py` | 0 | Clean (0 forbidden suppressions) |

Repository working tree (`git status --short`) and `target/criterion/**/pre-opt` baselines were left 100% untouched.
