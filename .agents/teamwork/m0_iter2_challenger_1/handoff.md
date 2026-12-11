# Milestone M0 (Iteration 2) — Challenger 1 Handoff (Empirical Preflight & Hot-Path Rigor)

## Final Verdict: **APPROVE**

All **6 Iteration 1 blocking findings (B1–B6)**, all **8 polish recommendations (Polish #1–#8)**, and **Reviewer 2 #1–#4** have been genuinely, mathematically, and empirically resolved with **zero new preflight loopholes, zero regressions, zero production source edits, and zero baseline anomalies**.

---

## 1. Direct Source & Production Cross-Verification (B1–B6)

Every remediation was inspected directly in the modified benchmark source AND cross-verified against the corresponding production implementation under `finstack-quant/models/src/`.

### B1 (`mc_extended.rs` — `mc_processes/rough_bergomi` & `mc_processes/cheyette_rough`): **RESOLVED**
- **Verified lines**: `mc_extended.rs:791-850` (`rough_bergomi`), `mc_extended.rs:871-966` (`cheyette_rough`), cross-checked with `engine/fractional.rs:86-180`, `engine/simulation.rs:197-203`, `discretization/{rough_bergomi,cheyette_rough}.rs`, `process/cheyette_rough/process.rs:163-238`, and `traits.rs:693-725`.
- **Hot-path coverage**: Both `run_paths` (`:792-793`) and `run_paths_for` (`:876-877`) construct `let mut disc = RoughBergomiEuler::new()` / `CheyetteRoughEuler::new()` and call `disc.prepare(&process, &grid)` / `disc.prepare(proc, &grid)` **once per 500-path batch inside the timed closure** before entering the path loop. `simulate_path_fractional` delegates to `run_path_loop` (`simulation.rs:197-203`), which dispatches `disc.step_at(StepInterval { index: step, t, dt }, ...)`, guaranteeing M1 Feature #10's `prepare()`/`step_at()` fast path is genuinely exercised and measured.
- **Precondition compliance**: `payoff.reset()` is called before every `simulate_path_fractional(...)` invocation (`:822`, `:906`), satisfying `fractional.rs:75`.
- **Non-tautological zero-vol controls on `cheyette_rough` (`:933-956`)**:
  1. `init_state = &[0.0, 0.0]`, `sigma_base = 0.0` verifies terminal short rate `r(1.0) == phi(1.0) == 0.03` (`< 1e-12`) and `stderr < 1e-15`.
  2. `init_state = &[0.01, 0.0]`, `sigma_base = 0.0` verifies exact 64-step Euler drift integration `r(1.0) == 0.03 + 0.01 * (1 - 0.03 / 64)^64` (`< 1e-12`, `stderr < 1e-15`). A no-op `step`, sign-flipped `kappa`, or wrong step count fails by `>= 4.5e-6 >> 1e-12`.
  3. Stochastic ATM call (`strike = 0.03 == phi(1.0)`) asserts `m1 > 0.0 && m1 < 0.05 && se1 > 0.0` + bitwise repeat, rejecting a zero-diffusion stub.

### B2 (`correlation_and_credit.rs` — `credit_toggle_lgd_waterfall/nested_mc_toggle_1000`): **RESOLVED**
- **Verified lines**: `correlation_and_credit.rs:664-705`, cross-checked with `credit/toggle_exercise.rs:270-314`.
- **Non-short-circuit proof**: `state` has `v = 140.0`, `n = 100.0`, `coupon = 8.0`, so `v_cash_start = 132.0 > 100.0` and `v_pik_start = 140.0 > 108.0` — passing all early-exit guards (`:280, :285, :295, :298`) and unconditionally entering BOTH `nested_equity_mc` calls (`:308-313`).
- **Adversarial stub rejection**:
  - `det_pos` (`vol = 0.0, r = +0.05`): `equity_pik - equity_cash = 8 * (e^{0.05} - 1) > 0` → asserts `should_pik == true`. Rejects `nested_equity_mc -> Ok(0.0)`, always-false stub, and flipped comparator `<`.
  - `det_neg` (`vol = 0.0, r = -0.05`): both paths stay strictly solvent (`132 * e^{-0.05} ≈ 125.56 > 100`, `140 * e^{-0.05} ≈ 133.17 > 108`) with `equity_pik - equity_cash = 8 * (e^{-0.05} - 1) < 0` → asserts `should_pik == false`. Rejects always-true stub.
  - `det_zero` (`vol = 0.0, r = 0.0`): exact tie `32.0 == 32.0` → asserts `should_pik == false`. Rejects `>` → `>=` regression.

### B3 (`tree_pricing.rs` — `rates_credit_2f_tree/price_50_node_coupons`): **RESOLVED**
- **Verified lines**: `tree_pricing.rs:620-696`, cross-checked with `two_factor_rates_credit/{pricing.rs:30-129,177-289, tree.rs:188-208, tests.rs:1037-1119}`.
- **Wrong-way covariance assertion (`:620-637`)**: Computes `p_no_coupons = tree.price_with_node_coupons(50.0, &valuator, &[])` and asserts `p1 < p_no_coupons - 1e-6` + `to_bits()` repeat. Zeroed or wrong-sign `folded_increment_values` fails immediately.
- **12-step zero-vol interior-coupon equivalence (`:640-688`)**: Confirmed `RatesCreditConfig::default()` sets `rate_vol = 0.0, hazard_vol = 0.0, correlation = 0.0` (`tree.rs:198-207`). Folds an interior coupon `(reset_step=2, pay_step=7 < 12)` under positive hazard and `oas_bp = 50.0` on zero base cashflows and asserts `(folded_det - direct_det).abs() < 1e-8 && folded_det > 0.0`. Catches zeroed fold, wrong sign, missing OAS, missing survival, off-by-one double survival at payment slice `m = 7`, and M2 Feature #15 buffer-reuse bugs.

### B4 (`closed_form_and_rates.rs` — `bs_price_many_256`, `black76_64`, `bachelier_64`, `bond_option_64`, `barrier_64`): **RESOLVED**
- **Verified lines**: `closed_form_and_rates.rs:62-81, 280-306, 495-507, 542-553, 675-729, 926-947`, cross-checked with `closed_form/{vanilla.rs:280-356, barrier/pricing.rs:191-290}`.
- **`independent_bs` (`:62-81`)**: Independently implements Black-Scholes-Merton directly from `finstack_quant_core::math::special_functions::norm_cdf` (never calls `models::closed_form::bs_price`).
- **`bs_price_many_256` (`:280-306`)**: Checks all 128 call strikes and all 128 put strikes against `independent_bs` to `< 1e-10` plus ATM strictly positive time value (`atm_c > call_intrinsic + 5.0 && atm_p > 5.0`). Any intrinsic-only stub or broken M3 Feature #19 put-branch `norm_cdf` fails immediately.
- **`black76_64` (`:495-507`)**: Checks ATM call & put against exact `df * F * (2 * norm_cdf(0.5 * vol * sqrt(t)) - 1)` (`> 5.0`) to `< 1e-10`.
- **`bachelier_64` (`:542-553`)**: Checks ATM call & put against exact `vol_n * sqrt(t / (2*PI))` (`> 1e-3`) to `< 1e-12`.
- **`bond_option_64` (`:927-947`)**: Independently verifies `hw_bond_vol` (`< 1e-13`) and ATM bond call & put against `P(0, T) * (2 * norm_cdf(0.5 * vol_ind) - 1)` (`> 1e-4`) to `< 1e-12`.
- **`barrier_64` (`:675-729`)**: All 32 KO/KI pairs enforce strict `pair[0] > 0.0 && pair[1] > 0.0` (eliminating zero-returning `barrier_helper` or wrong-branch `a` stubs) + in-out parity `< 1e-11`, AND independent Reiner-Rubinstein reflection checks (`(H/S)^{2\mu} \cdot \mathrm{BS}(H^2/S, K)`) verify Down-and-In/Out Call (`H=80`) and Up-and-In/Out Put (`H=125`) to `< 1e-10` with strict non-triviality bounds (`DI/UI > 0.01`, `DO/UO > 5.0`).

### B5 (`mc_extended.rs` payoffs + `volatility_models.rs` FX delta): **RESOLVED**
- **`autocallable_12q` (`mc_extended.rs:495-578`)**: Zero-vol control (`S_t = 100 e^{0.03 t}`) stays below `105` at q=6 (`104.6028`) and crosses `105` at q=7 (`t = 1.75`, `105.3903`), checking exact PV `100 e^{-0.05 \cdot 1.75} + \sum_{q=1}^7 2 e^{-0.05 \cdot 0.25 q}` to `< 1e-10` with `stderr < 1e-12`. Simultaneously verifies ratio barrier scaling, discrete observation alignment, early autocall termination, coupon accrual, and `payment_df_ratios`.
- **`cliquet_12m` (`mc_extended.rs:644-674`)**: Asserts `first.stderr > 0.0` plus zero-vol control verifying exact `100 * 12 * (exp(0.03 / 12) - 1) * df` to `< 1e-10` (`stderr < 1e-12`), proving all 12 monthly reset dates fire.
- **`range_accrual_252` (`mc_extended.rs:730-748`)**: Asserts `first.stderr > 0.0` plus exact closed-form GBM expectation `df * 0.08 * 100 / 252 * \sum_{i=1}^{252} [\Phi(d_{\text{hi}}(t_i)) - \Phi(d_{\text{lo}}(t_i))]` checked via `check_against_reference(..., 1e-8)`.
- **`fx_delta_surface/eval_batch_64` (`volatility_models.rs:726-764`)**: Recovers all 4 distinct 1Y delta pillar vols (`25P, 25C, 10P, 10C`) via `get_fx_delta_vol` against `get_fx_delta_pillar_vols` to `< 1e-12`. Rejects any constant-vol stub.

### B6 (`closed_form_and_rates.rs` — `closed_form_exotics/asian_geom_252`): **RESOLVED**
- **Source (`:565`)**: `group.throughput(Throughput::Elements(1));` (matching O(1) Kemna-Vorst complexity).
- **Disk artifact (`target/criterion/closed_form_exotics/asian_geom_252/pre-opt/benchmark.json`)**: Verified `"throughput": {"Elements": 1}` (median `95.80 ns`).
- **Preflight (`:581-607`)**: Checks `geometric_asian_price(&market, 1) == bs_call` (`< 1e-12`), independent discrete Kemna-Vorst adjusted-BS formula via `independent_bs` (`< 1e-10`), and bitwise repeat.

---

## 2. Polish #1–#8 & Reviewer 2 #1–#4 Verification

| Item | Location | Verified Behavior | Status |
|---|---|---|---|
| **Polish #1** | `volatility_models.rs:519-529` | Compares PDE-calibrated `local_vol_calibration/2x5` at both bucket midpoints (`t = 0.25, 0.75`) and 3 interior strikes (`92.5, 100.0, 107.5`) against analytical `SKEWED_SSVI.local_vol` (`< 0.03`). | **PASS** |
| **Polish #2** | `volatility_models.rs:621` | `cov.status == ArbitrageStatus::Passed && cov.evaluated > 0` with `!r1.coverage.is_empty()`. | **PASS** |
| **Polish #3** | `correlation_and_credit.rs:114-118,147-151,180-184,213-217` | Strict factor monotonicity across all 4 copulas (`gaussian`, `student_t [z,w]`, `rfl [z,eta]`, `multi_factor [z1,z2]`), factor index order confirmed in `student_t.rs:310-314` & `random_factor_loading.rs:317-320`. | **PASS** |
| **Polish #4** | `closed_form_and_rates.rs:346-365` | Bitwise `.to_bits()` repeat on both `cg` and `pg` across all 6 `BsGreeks` fields (`delta, gamma, vega, theta, rho_r, rho_q`). | **PASS** |
| **Polish #5** | `closed_form_and_rates.rs:768-814` | Strict `>` over vanilla for all 4 lookback types including `chunk[3] > bs_p_max` (floating-strike lookback put). | **PASS** |
| **Polish #6 / Rev 2 #3** | `mc_extended.rs:1476-1492,1521-1524` | Removed timed `assert!` from `b.iter`, consumes `black_box(out.as_slice())`, added untimed dirty-buffer (`999.0`) bitwise overwrite check. | **PASS** |
| **Polish #7** | `liquidity.rs:137-146` | Added `risk_aversion = 0.0` TWAP check (`quantities[i] == 250_000 / n` within `1e-9`), confirmed TWAP branch in `almgren_chriss.rs:257-258`. | **PASS** |
| **Polish #8** | `tree_pricing.rs:92-109,507-514` | `SurvivalOnlyValuator` cancels `state.df` (confirmed exact in `pricing.rs:263-281`) and verifies marginal 5Y survival probability `< 1e-8`. | **PASS** |
| **Rev 2 #1** | `mc_extended.rs:139-154,1188,1234,1267` | `bs_greeks_ref()` moved inside each selected `|b|` closure. | **PASS** |
| **Rev 2 #2** | `closed_form_and_rates.rs:1160-1164,1239-1243` | `black_box(&pricer)` and `black_box(&coeffs)` prevent constant folding in HW1F MC/LSMC timers. | **PASS** |
| **Rev 2 #4** | `correlation_and_credit.rs:78-84,91,124,157,190` | `copula_pds_fixture()` moved inside each selected `|b|` closure. | **PASS** |

---

## 3. Empirical Baseline Integrity & `--test --filter` Isolation Verification

### 3.1 All 172 `target/criterion/**/pre-opt/{estimates,benchmark}.json` Files
Parsed directly from disk using an isolated script in `mktemp -d` (deleted immediately after exit; confirmed `NO_TEMP_PROBES_LEFT`):
- **Total `pre-opt` baselines on disk**: **172 / 172** (exact 1:1 set match with Worker Iter 2 `handoff.md`; 0 missing, 0 extra).
- **Handoff table vs disk median discrepancies (`> 1%`)**: **0 / 172**.
- **NaN / Inf / `<= 0` / `< 1 ns` DCE / `> 15%` CI / broken-CI anomalies**: **0 / 172**.
  - Fastest: `closed_form_exotics/asian_geom_252` = `95.80 ns` (`Throughput::Elements(1)` verified in `benchmark.json`).
  - Slowest: `heston_fourier_scalar_batch/256` = `1475.93 ms`.
  - Widest 95% CI: `generator_from_transition/5` = `12.41%` (`< 15%`).
- **Per-target freshness & serial capture**: **11 / 11 targets strictly fresh** (every target's minimum `pre-opt` mtime is strictly after its `.rs` mtime), and the 6 refreshed targets ran strictly serially with zero timestamp overlap (`02:34:15Z` → `02:39:22Z`).
- **All 20 algorithmic scaling & parallelism laws**: **20 / 20 PASS** (including `rates_credit_2f_tree` `7.732×` `O(N³)` and `1.499×` node-coupon fold overhead, `mc_cholesky_fbm` `4.128×` `O(N²)`, `portfolio_loss_mc` `1.980×` parallel speedup, `mc_parallel_scaling/gbm_40000` `2.025×` parallel speedup, `heston_20000` `1.946×` parallel speedup).

### 3.2 `--test --filter` Isolation & Remediated-Case Execution Probes (6 Modified Targets)
Executed via canonical `mise run rust-bench-crate -- finstack-quant-models <target> --test --filter "<regex>"` (never invoking `--save-baseline`):

| Probe | Target | Matched Cases (`Success`) | Wall Time | Result |
|---|---|---:|---:|---|
| `iso:mc_cholesky_fbm/64` | `mc_extended` | 1 / 1 | 917 ms | PASS (isolated) |
| `iso:asian_geom_252` | `closed_form_and_rates` | 1 / 1 | 860 ms | PASS (isolated) |
| `iso:nested_mc_toggle_1000` | `correlation_and_credit` | 1 / 1 | 917 ms | PASS (isolated) |
| `iso:price_50_node_coupons` | `tree_pricing` | 1 / 1 | 913 ms | PASS (isolated) |
| `iso:fx_delta_eval_64` | `volatility_models` | 1 / 1 | 931 ms | PASS (isolated) |
| `iso:almgren_chriss_20` | `liquidity` | 1 / 1 | 918 ms | PASS (isolated) |
| `remed:mc_extended_9` (B1, B5, Rev2#1, Polish#6) | `mc_extended` | 9 / 9 | 1682 ms | PASS |
| `remed:closed_form_9` (B4, Rev2#2, Polish#4–#5) | `closed_form_and_rates` | 9 / 9 | 1081 ms | PASS |
| `remed:copulas_4` (Rev2#4, Polish#3) | `correlation_and_credit` | 4 / 4 | 870 ms | PASS |
| `remed:tree_calibrate_50` (Polish#8) | `tree_pricing` | 1 / 1 | 1064 ms | PASS |
| `remed:vol_models_2` (Polish#1–#2) | `volatility_models` | 2 / 2 | 1340 ms | PASS |
| `remed:almgren_chriss_252` (Polish#7) | `liquidity` | 1 / 1 | 813 ms | PASS |

- **Write-boundary check**: `git status --short` confirms zero edits under `finstack-quant/models/src/` or `finstack-quant/models/tests/` and zero modifications by Challenger 1.

---

## 4. Sign-Off

**APPROVE** — Milestone M0 now provides a rigorous, non-vacuous, filter-isolated, 172-case benchmark suite with verified `pre-opt` Criterion baselines ready for M1–M4 optimization work.
