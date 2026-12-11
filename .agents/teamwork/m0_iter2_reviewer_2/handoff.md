# Milestone M0 (Iteration 2) — Reviewer 2 (Secondary) Handoff

## Final Verdict: `APPROVE`

All **4 / 4** Iteration 1 Reviewer 2 findings (**Blocking #1, #2, #3** and **Minor #4**) are cleanly resolved, all **64 / 64** pre-existing Criterion IDs are preserved 100% verbatim (**172 / 172** total with valid, post-edit `pre-opt` baselines and 100% `benches/README.md` parity), every `b.iter` closure across all 6 modified bench files passes every benchmark-hygiene check (**0** timed assertions, `std::hint::black_box` on inputs and outputs of all **77 / 77** `b.iter` sites / **92 / 92** cases — 90 new + 2 preserved, accurate `Throughput::Elements` including `{"Elements": 1}` on `asian_geom_252`, **0** unconditional preflights or heavy fixtures outside selected `|b|` closures, **0** forbidden `#[allow]`/`#[expect]` suppressions), and all **5 / 5** targeted invariant/bit-pin test filters plus **6 / 6** modified Criterion `--test` targets (**92 / 92 `Success`**, 0 warnings) pass cleanly via canonical `mise run` tasks.

---

## 1. Resolution Audit of All 4 Iteration 1 Reviewer 2 Findings (`4 / 4 RESOLVED`)

| Iter 1 Finding | Severity | Location Verified | Independent Verification | Status |
|---|---|---|---|---|
| **Blocking #1**: Unconditional `bs_greeks(...)` outside `\|b\|` in `bench_mc_greeks` | BLOCKING | `finstack-quant/models/benches/mc_extended.rs:139-154, 1182-1299` | Extracted `fn bs_greeks_ref() -> BsGreeks` (`:139-154`). `bench_mc_greeks` (`:1182-1185`) performs only `benchmark_group` and `throughput` before closures; `bs_greeks_ref()` is invoked exclusively inside the 3 selected `\|b\|` closures (`lrm_delta_vega` `:1188`, `finite_diff_delta_crn` `:1234`, `finite_diff_gamma_crn` `:1267`). | **RESOLVED** |
| **Blocking #2**: Missing `black_box` on inputs inside `b.iter` for `rates_hw1f_engines` | BLOCKING | `finstack-quant/models/benches/closed_form_and_rates.rs:1159-1165, 1238-1244` | `mc_tarn_2048_20q` (`:1159-1165`): `black_box(black_box(&pricer).price(\|\| TarnPayoff::new(Arc::clone(black_box(&coeffs)))).expect(...))`. `lsmc_callable_2048_12q` (`:1238-1244`): `black_box(black_box(&pricer).price(CallableNotePayoff::new).expect(...))`. Both inputs and outputs wrapped in `std::hint::black_box`. | **RESOLVED** |
| **Blocking #3**: Timed `assert!` inside `b.iter` & `black_box(&out)` in `mc_cholesky_fbm` | BLOCKING | `finstack-quant/models/benches/mc_extended.rs:1476-1492, 1520-1524` | Timed `assert!(out[n - 1].is_finite())` removed from `b.iter`. `b.iter` (`:1521-1524`) is now solely `generator.generate(black_box(&normals), &mut out); black_box(out.as_slice());`. Untimed preflight (`:1476-1491`) verifies bitwise overwrite of dirty buffer `vec![999.0_f64; n]` against `out1`. | **RESOLVED** |
| **Minor #4**: Unconditional `pds`/`avg_pd` fixture allocation outside `\|b\|` in `bench_copula_conditional_pd` | MINOR | `finstack-quant/models/benches/correlation_and_credit.rs:78-84, 86-223` | Extracted `fn copula_pds_fixture() -> (Vec<f64>, f64, f64)` (`:78-84`). `bench_copula_conditional_pd` (`:86-88`) sets only group + throughput; `copula_pds_fixture()` is called exclusively inside each of the 4 selected `\|b\|` closures (`gaussian_125` `:91`, `student_t_125` `:124`, `rfl_125` `:157`, `multi_factor_125` `:190`). | **RESOLVED** |

---

## 2. Full Hygiene Audit Across All 6 Modified Bench Files (`PASS`)

Line-by-line inspection plus programmatic balanced-paren `b.iter` scan and Criterion `pre-opt` JSON audit across all 6 modified files:

| File | LOC | Groups / Runtime Cases (`b.iter` sites) | `black_box` Inputs & Outputs | Timed Asserts Inside `b.iter` | Unconditional Preflight Outside `\|b\|` | `Throughput::Elements` (Source & `pre-opt/benchmark.json`) | `#[allow]` / `#[expect]` | `pre-opt` Freshness (`mtime > .rs`) | Status |
|---|---:|---:|---|---:|---:|---|---:|---|---|
| `mc_extended.rs` | 1,541 | 6 / 24 (21 sites) | **PASS** (24/24) | 0 | 0 | **PASS** (24/24) | 0 | **YES** (24/24) | **PASS** |
| `closed_form_and_rates.rs` | 1,350 | 5 / 16 (16 sites) | **PASS** (16/16) | 0 | 0 | **PASS** (16/16; `asian_geom_252 = Elements(1)`) | 0 | **YES** (16/16) | **PASS** |
| `correlation_and_credit.rs` | 832 | 5 / 17 (17 sites) | **PASS** (17/17) | 0 | 0 | **PASS** (17/17) | 0 | **YES** (17/17) | **PASS** |
| `tree_pricing.rs` | 757 | 4 / 13 (7 sites) | **PASS** (13/13) | 0 | 0 | **PASS** (13/13) | 0 | **YES** (13/13) | **PASS** |
| `volatility_models.rs` | 843 | 10 / 17 (12 sites) | **PASS** (17/17) | 0 | 0 | **PASS** (17/17) | 0 | **YES** (17/17) | **PASS** |
| `liquidity.rs` | 167 | 2 / 5 (4 sites; 2 preserved + 3 new) | **PASS** (5/5) | 0 | 0 | **PASS** (5/5) | 0 | **YES** (5/5) | **PASS** |
| **Total (6 Modified Targets)** | — | **32 / 92** (90 new + 2 preserved; 77 `b.iter` sites) | **92 / 92 PASS** | **0** | **0** | **92 / 92 PASS** | **0** | **92 / 92 YES** | **PASS** |

Additional inventory & repository-rule checks:
- **Preservation of ALL 64 pre-existing Criterion IDs**: **64 / 64** verified present verbatim in `target/criterion/**/pre-opt/estimates.json` (`0` missing, `0` renamed): `mc_hot_paths` (13), `mc_scaling` (38), `fourier_pricing` (7), `migration_matrix` (4), `liquidity` (2).
- **Total `pre-opt` baseline completeness**: **172 / 172** `target/criterion/**/pre-opt/estimates.json` files present; **0** NaN/non-positive medians; **0** `None` throughputs in `pre-opt/benchmark.json`; `closed_form_exotics/asian_geom_252` confirmed `{"Elements": 1}`; **0** stale `pre-opt` timestamps relative to `.rs` mtimes.
- **Documentation parity**: `finstack-quant/models/benches/README.md` matches **172 / 172** Criterion IDs (`0` missing), including the `(PDE-calibrated nonzero-carry SSVI, sample size 20)` clarification at `benches/README.md:143`.
- **Write-boundary & repo rules**: **0** files touched under `finstack-quant/models/src/` or `finstack-quant/models/tests/`; `RatesCreditConfig::default()` used for zero-vol control in `tree_pricing.rs:642-645` independently verified deterministic zero-vol in `src/trees/two_factor_rates_credit/tree.rs:188-203`; `uv run --no-sync python scripts/check_lint_suppressions.py` exit 0 (`No forbidden lint suppressions or test-file names in production Rust.`); `uv run --no-sync python scripts/check_loc.py` exit 0 (`All 2657 Rust source files are within the 2000-line limit.`).

---

## 3. Executed Targeted Tests & Scoped Criterion `--test` Runs (`PASS`)

All commands executed canonically via `mise run` (zero direct `cargo test` / `cargo clippy`, zero `--save-baseline pre-opt`, Criterion targets run serially):

| # | Command | Exit | Result |
|---|---|---:|---|
| 1 | `mise run rust-test-filter -- finstack-quant-models lmm_extreme` | 0 | **2 passed**, 0 failed |
| 2 | `mise run rust-test-filter -- finstack-quant-models stepper_bit_pin` | 0 | **1 passed**, 0 failed |
| 3 | `mise run rust-test-filter -- finstack-quant-models binomial_tree_prices_are_bit_pinned` | 0 | **1 passed**, 0 failed |
| 4 | `mise run rust-test-filter -- finstack-quant-models model_schema_contract` | 0 | **6 passed**, 0 failed |
| 5 | `mise run rust-test-filter -- finstack-quant-models portfolio_loss` | 0 | **19 passed**, 0 failed |
| 6 | `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | 0 | **24 / 24 `Success`**, 0 warnings |
| 7 | `mise run rust-bench-crate -- finstack-quant-models closed_form_and_rates --test` | 0 | **16 / 16 `Success`**, 0 warnings |
| 8 | `mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --test` | 0 | **17 / 17 `Success`**, 0 warnings |
| 9 | `mise run rust-bench-crate -- finstack-quant-models tree_pricing --test` *(extra verification)* | 0 | **13 / 13 `Success`**, 0 warnings |
| 10 | `mise run rust-bench-crate -- finstack-quant-models volatility_models --test` *(extra verification)* | 0 | **17 / 17 `Success`**, 0 warnings |
| 11 | `mise run rust-bench-crate -- finstack-quant-models liquidity --test` *(extra verification)* | 0 | **5 / 5 `Success`**, 0 warnings |
| 12 | `uv run --no-sync python scripts/check_lint_suppressions.py` | 0 | Clean (0 forbidden suppressions) |
| 13 | `uv run --no-sync python scripts/check_loc.py` | 0 | Clean (all 2,657 files <= 2,000 LOC) |

Repository working tree (`git status --short`, `git diff --stat`) and `target/criterion/**/pre-opt` baselines (`172` files, latest mtime `2026-12-07T02:39:22Z`) were left 100% untouched.
