# M2 Iteration 1 Implementation Worker Handoff

**Scope**: Milestone M2 — Feature #14 (`finstack-quant/models/src/pde/**`) and Feature #15 (`finstack-quant/models/src/trees/**`)  
**Status**: **COMPLETE — 21/21 Target Benchmarks Improved (`p = 0.00 < 0.05`), Zero Regressions, All Bit-Pins Preserved**  
**Write Boundary**: Strictly confined to `finstack-quant/models/src/pde/**` (8 files), `finstack-quant/models/src/trees/**` (13 files), and `.agents/teamwork/m2_iter1_worker/*.md`. Zero files touched outside scope.

---

## 1. Executive Summary of Results (Post-Final-Edit, Strictly Serial vs Frozen `pre-opt`)

### Target 6: `pde_solvers` (8/8 Cases Improved, Up to **4.43×** Faster)

| Benchmark ID | `pre-opt` Median | New Median | New 95% CI | Delta (%) | Speedup |
|---|---:|---:|---|---:|---:|
| `pde_1d_bs_european/100x100` | 262.49 µs | 133.20 µs | [132.91 µs, 133.29 µs] | -49.26% | **1.97×** |
| `pde_1d_bs_european/200x200` | 909.89 µs | 524.87 µs | [523.97 µs, 525.43 µs] | -42.31% | **1.73×** |
| `pde_1d_bs_american/100x100` | 468.26 µs | 275.63 µs | [275.02 µs, 277.06 µs] | -41.14% | **1.70×** |
| `pde_1d_bs_american/200x200` | 1.70 ms | 1.09 ms | [1.08 ms, 1.09 ms] | -36.19% | **1.57×** |
| `pde_2d_heston_adi/51x25x50` | 7.07 ms | 1.69 ms | [1.68 ms, 1.69 ms] | -76.12% | **4.19×** |
| `pde_2d_heston_adi/101x41x100` | 46.46 ms | 10.48 ms | [10.44 ms, 10.54 ms] | -77.44% | **4.43×** |
| `pde_1d_thomas_kernel/200` | 7.38 µs | 4.28 µs | [4.27 µs, 4.30 µs] | -42.03% | **1.73×** |
| `pde_1d_thomas_kernel/1000` | 36.75 µs | 22.48 µs | [22.43 µs, 22.51 µs] | -38.81% | **1.63×** |

### Target 7: `tree_pricing` (13/13 Cases Improved, Up to **5.19×** Faster)

| Benchmark ID | `pre-opt` Median | New Median | New 95% CI | Delta (%) | Speedup |
|---|---:|---:|---|---:|---:|
| `binomial_american_put/200` | 329.73 µs | 71.83 µs | [71.29 µs, 72.19 µs] | -78.22% | **4.59×** |
| `binomial_american_put/500` | 1.97 ms | 415.39 µs | [414.61 µs, 416.39 µs] | -78.93% | **4.75×** |
| `binomial_american_put/1000` | 8.34 ms | 1.61 ms | [1.60 ms, 1.63 ms] | -80.74% | **5.19×** |
| `hw1f_trinomial_calibrate_and_price/50` | 289.84 µs | 163.41 µs | [159.50 µs, 172.11 µs] | -43.62% | **1.77×** |
| `hw1f_trinomial_calibrate_and_price/100` | 1.12 ms | 609.24 µs | [604.86 µs, 611.38 µs] | -45.62% | **1.84×** |
| `short_rate_tree/ho_lee_100` | 901.37 µs | 346.15 µs | [344.37 µs, 348.80 µs] | -61.60% | **2.60×** |
| `short_rate_tree/bdt_100` | 2.73 ms | 1.17 ms | [1.16 ms, 1.20 ms] | -57.25% | **2.34×** |
| `short_rate_tree/bk_100` | 4.22 ms | 2.39 ms | [2.38 ms, 2.41 ms] | -43.25% | **1.76×** |
| `rates_credit_2f_tree/calibrate_50` | 383.10 µs | 150.27 µs | [149.92 µs, 150.80 µs] | -60.78% | **2.55×** |
| `rates_credit_2f_tree/price_50` | 1.70 ms | 1.18 ms | [1.16 ms, 1.22 ms] | -30.68% | **1.44×** |
| `rates_credit_2f_tree/price_100` | 13.18 ms | 8.95 ms | [8.87 ms, 9.04 ms] | -32.05% | **1.47×** |
| `rates_credit_2f_tree/price_50_node_coupons` | 2.55 ms | 1.13 ms | [1.11 ms, 1.14 ms] | -55.76% | **2.26×** |
| `rates_credit_2f_tree/sample_paths_2048x50` | 5.69 ms | 4.97 ms | [4.96 ms, 5.01 ms] | -12.57% | **1.14×** |

---

## 2. Modified Files & Key Architectural Changes

### Part A — Feature #14: PDE Solvers (`finstack-quant/models/src/pde/**`, 8 files)
1. `finstack-quant/models/src/pde/bridge.rs`
   - Replaced `to.exp() - from.exp()` with `from.exp() * width.exp_m1()` (`width = to - from`) in `vanilla_payoff_cell_average` (halving `exp()` calls without losing precision).
2. `finstack-quant/models/src/pde/operator.rs`
   - Added bit-exact reusable `ThomasFactor` (exact-division back-substitution matching `solve_thomas_into` bit-for-bit across all boundary conditions, preserving `stepper_bit_pin` and `barrier_pde_stepper_bit_pin`).
   - Added `TridiagOperator::empty()`, `assemble_into<P: PdeProblem1D + ?Sized>`, `has_source` fast skip flag, and `solve_penalized_into` with `PenalizedSolveParams` (fused penalty shift + RHS, unchanged-prefix `start_row` Thomas forward-elimination reuse, hoisted `inv_d` reciprocals).
   - Widened `TridiagOperator::assemble` to `<P: PdeProblem1D + ?Sized>` and shared `apply_lower_boundary_row` / `apply_upper_boundary_row` / `check_pivot` helpers.
   - Added unit tests for `ThomasFactor` bit-exactness across all 16 BC pairs and degenerate pivot rejection.
3. `finstack-quant/models/src/pde/operator2d.rs`
   - Replaced `Vec<TridiagOperator>` (`x_ops`, `y_ops`) with flat SoA storage in `Operators2D` (`x_lo/x_mi/x_up/x_rhs`, `y_lo/y_mi/y_up/y_rhs`, `y_upper2`, `has_source`, `y_has_lower_edge_coupling`) with zero-alloc `assemble_into`, `set_boundary_rhs`, and precomputed `GridRatios2D` / `AxisBoundaryRatios` (hoisting `LinearInExp` `exp()` ratios once per solve).
   - Added `Factor2D` pre-factored directional Thomas solver (row-major `nx_int × ny_int` layout) with:
     - `solve_x` processing 4 contiguous `y`-columns simultaneously (auto-vectorizable SIMD lanes over `u[ii * ny + jj..jj+4]` with scalar tail and zero transpose!),
     - `solve_y` over contiguous `y`-rows with `inv_d` reciprocals and lower-edge coupling (`y_upper2`) support for Heston Feller-violation `Degenerate` boundary,
     - fused `add_x_correction`, `add_y_correction`, and `add_cross_correction` directly into `y0` (eliminating `ax_y2`, `ay_y2`, `cross_y2` buffers and 2 full-grid passes per MCS step).
4. `finstack-quant/models/src/pde/adi.rs`
   - Added solve-scoped `StepCache2D` (`Homogeneous(Box<HomogeneousCache2D>)` with bounded 6-slot FIFO `Factor2D` cache keyed by `alpha.to_bits()`, and `Inhomogeneous(Box<InhomogeneousCache2D>)` carrying `ops_to -> next ops_from`).
   - Slimmed `AdiWorkBuffers` to 6 grid buffers + reusable fallback scratch (eliminating 3 full-grid buffers and all per-step allocations; lazy `ensure_len` supports `AdiWorkBuffers::default()`).
   - Added unit tests verifying 6-slot cache boundedness under >6 varying `dt`s, all small/tail grid sizes `nx_int ∈ {1,2,3,4,5,7} × ny_int ∈ {1,2,3,5}`, and `AdiWorkBuffers::default()`.
5. `finstack-quant/models/src/pde/solver2d.rs`
   - Widened `Solver2D::solve` to `<P: PdeProblem2D + ?Sized>`, precomputed `GridRatios2D` and `StepCache2D::for_solve` once per solve, and zero-alloc `fill_boundaries_with_ratios`.
6. `finstack-quant/models/src/pde/stepper.rs`
   - Widened `ThetaStepper::step` to `<P: PdeProblem1D + ?Sized>` (preserving `&dyn PdeProblem1D` callers).
   - Added capped TLS scratch (`STEP_TLS_SCRATCH_CAP = 16_384`, `try_borrow_mut` + local fallback) and bit-exact `fused_implicit_step` for standalone fully-implicit (`theta = 1.0`) steps (`pde_1d_thomas_kernel` + barrier pricer), leaving `u` untouched on degenerate pivot error.
   - Added unit tests verifying `fused_implicit_step` bit-exactness across `n ∈ {1, 2, 17, 200}`, non-zero source, all 16 BC pairs, and untouched `u` on pivot error.
7. `finstack-quant/models/src/pde/exercise.rs`
   - Added `PenaltyScratch`, `penalized_solve_with_scratch` (unchanged-prefix `start_row` tracking, single-pass active-set diff, division-free convergence test), and zero-alloc `record_boundaries`.
   - Added unit test verifying prefix reuse parity against `solve_thomas_shifted_into`.
8. `finstack-quant/models/src/pde/solver.rs`
   - Widened `Solver1D::solve` to `<P: PdeProblem1D + ?Sized>`.
   - Optimized `march_theta` with zero per-step allocations, bounded 6-slot `ThomasFactor` cache (exact division preserving `stepper_bit_pin`), and `op_to -> op_from` reuse for time-inhomogeneous problems.
   - Optimized `march_american` with hoisted BDF2 weights (`inv_one_plus_w`, `inv_c0`), zero per-step allocations, and `PenaltyScratch`.

### Part B — Feature #15: Lattice Trees (`finstack-quant/models/src/trees/**`, 13 files)
1. `finstack-quant/models/src/trees/kink_smoothing.rs`
   - Replaced per-exercise-level heap `Vec<f64>` temporaries with stack-backed `SmallVec<[f64; 256]>` across `kink_corrections`, `step_corrections`, `smoothed_max`, `smoothed_min`, and `smoothed_call` (100% bit-identical).
2. `finstack-quant/models/src/trees/tree_framework.rs`
   - Added `Compounding::Continuous` fast path in `tree_df` (preserving exact domain/edge semantics and bit-identity).
   - Added reusable `LevelResolveScratch` + `resolve_level_with_scratch` and optimized `resolve_level` with single-pass classification, fast no-exercise path (`hold + cashflow`), and `SmallVec<[f64; 128]>` for smoothed floors/caps.
   - `#[cfg(test)]`-gated `RecombiningLattice`, `RecombiningInputs`, and `price_recombining_tree` (now superseded by direct engines in prod while keeping framework tests intact).
3. `finstack-quant/models/src/trees/binomial_tree.rs`
   - Replaced `FxHashSet` + `OptionValuator` + `price_recombining_tree` indirection with compact per-step `u8` rights bitmask (`EX_RIGHT`/`CUM_RIGHT`), zero-dividend fast path, and direct bit-pinned `induct_vanilla` (auto-vectorizable continuation loop + early-exit Put/Call intrinsic loops; 100% bit-identical on `binomial_tree_prices_are_bit_pinned`).
4. `finstack-quant/models/src/trees/hull_white_tree.rs`
   - Flat-packed `branches`, precomputed `node_dfs` (`tree_df(comp, r_j, dt_i)`), and `state_prices` with offset tables (`branch_offsets`, `state_offsets`), eliminating ~300 per-step `Vec` allocations and all `exp()` calls from `backward_induction`.
   - Added 16-node re-anchored geometric `exp` recurrence in `Continuous` alpha calibration, exact `e2 = e1 * (e1 + 2.0)` identity in scalar `affine_moments`, and division-free `sum == 1.0` fast path / single `inv_sum` in `normalize_probabilities`.
   - Added unit test covering flat accessors, out-of-bounds defaults, and both `Continuous` and `Periodic(2)` compounding.
5. `finstack-quant/models/src/trees/short_rate_tree/{tree,pricing,ho_lee,bdt,black_karasinski,tests}.rs`
   - `tree.rs`: Precompute validated `target_dfs: Vec<f64>` once in `ShortRateTree::calibrate` and pass slice to all three calibrators.
   - `ho_lee.rs`: Single-pass state-price roll + calibration error + pathological DF guard + `Continuous` single-`exp()` theta solve + ping-pong `curr_q`/`next_q` buffers (bit-identical on `short_rate_tree_prices_are_bit_pinned`).
   - `bdt.rs`: Precomputed `u_powers` once per step (eliminating ~95% of `powf()` calls inside Brent), ping-pong state-price buffers, fused model-DF + state roll, and sub-`1e-22 * target_df` tail pruning inside Brent (bit-identical).
   - `black_karasinski.rs`: Single compact `probs_by_j` table indexed by `j_signed + cap` (replaces `Vec<Vec<_>>` per step), hoisted `BrentSolver`, ping-pong state prices, reused `rates[step][j]` in state roll, and sub-`1e-22 * target_df` tail pruning inside Brent (bit-identical).
   - `pricing.rs`: Direct `price_binomial` (eliminates `discount_rates`/`node_oas_bp` `Vec<Vec<f64>>` allocations and `price_recombining_tree` indirection), `Continuous` OAS fast path in `price_bk_trinomial` (eliminating redundant `tree_to_continuous` `exp+ln` calls), interior unrolled trinomial branch fast path, and `LevelResolveScratch`.
   - `tests.rs`: Updated BK trinomial internal field test (`lattice.probs[step][j]` → `lattice.probs_at(j_signed)`).
6. `finstack-quant/models/src/trees/two_factor_rates_credit/{band_table,tree,calibration,pricing,sampling,tests}.rs`
   - `band_table.rs`: Packed row metadata into single `Vec<BandRow>` (`{ start, low, len }`) with single unsigned `wrapping_sub` bounds check.
   - `tree.rs`: Cached `rate_prob_scale`/`hazard_prob_scale` on `RatesCreditTree` and `sqrt_var` on `NodeTerms`.
   - `calibration.rs`: Precomputed `prob_scale`/`up_prob_from_scale`, ping-pong state-price buffers, 16-node re-anchored geometric `exp`, O(1) `max_base`, and closed-form unfloored fast path + tight upper bracket in `solve_floored_theta`.
   - `pricing.rs`: Hoisted `df`, `p_r`, `rho_sqrt_r`, `Option<folded>`, and per-step `p_h`/`sqrt_var_h`/`h_eff`/`p_surv` arrays out of the `O(N³)` inner `j` loops; tight `(m+1)` / `(n+1)` stride in `folded_increment_values`.
   - `sampling.rs`: Removed `std::hint::black_box` barriers, added 64-step batched `PhiloxRng::fill_u01` outer chunk loop with hoisted terminal step and zero-vol flags, cached `sqrt_var` (zero `sqrt()` per step), branchless `sampled_moves`, and ping-pong `conditional_discount_factors`.
   - `tests.rs`: Added `BandTable` edge-lookup tests and `>64`-step multi-batch Philox segment-resume bit-exactness tests.

---

## 3. Post-Final-Edit Verification Ledger

All commands below were executed **AFTER the final edit** (last edited files: `pde/operator.rs`, `two_factor_rates_credit/calibration.rs`):

| Check | Exact Command | Result |
|---|---|---|
| Format | `mise run rust-fmt` | **PASS** (exit 0) |
| Crate Lint (`-D warnings`, `-D missing_docs`) | `mise run rust-lint-crate -- finstack-quant-models` | **PASS** (exit 0, 0 warnings) |
| Lint Suppressions | `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS** (exit 0, 0 findings) |
| LOC Limit (`<= 2,000` prod LOC) | `uv run --no-sync python scripts/check_loc.py` | **PASS** (exit 0; max modified file `1,605` total lines for prod files, `1,831` for test file) |
| UI Boundary | `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS** (exit 0) |
| Public API Input Docs | `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | **PASS** (exit 0, clean; 0 rustdoc warnings in any modified file) |
| Safety Scan (`unsafe`/panics in prod) | Python AST/regex scan over non-test code in `src/pde/**` and `src/trees/**` | **PASS** (`prod_safety_hits=0`) |
| Fast Unit + Integration Tests | `mise run rust-test-crate -- finstack-quant-models` | **PASS** (`2,144 passed, 0 failed, 24 skipped` in `47.008s`; incl. `stepper_bit_pin`, `binomial_tree_prices_are_bit_pinned`, `short_rate_tree_prices_are_bit_pinned`, `sampled_states_match_direct_node_terms_bit_for_bit`, and all new unit tests) |
| Slow Tests | `mise run rust-test-crate -- finstack-quant-models --slow` | **23/24 PASSED** (all 4 slow `heston_pde` tests passed in `0.308s`–`3.880s`; the 1 failure is pre-existing `#[ignore]` reference exporter `performance_brownian_bridge::export_brownian_bridge_reference` which requires env var `CCM_MODELS_EXPORT_DIR`) |
| Cross-Crate Barrier Bit-Pin | `mise run rust-test-filter -- finstack-quant-valuations-exotics barrier_pde_stepper_bit_pin` | **PASS** (`1/1 passed` in `0.027s`; all downstream valuations crates also compiled cleanly against widened generic `PdeProblem1D`/`PdeProblem2D` bounds) |
| Benchmark Preflight (`pde_solvers`) | `mise run rust-bench-crate -- finstack-quant-models pde_solvers --test` | **PASS** (8/8 `Success`) |
| Benchmark Preflight (`tree_pricing`) | `mise run rust-bench-crate -- finstack-quant-models tree_pricing --test` | **PASS** (13/13 `Success`) |
| Criterion Comparison (`pde_solvers`) | `mise run rust-bench-crate -- finstack-quant-models pde_solvers --baseline pre-opt` | **PASS** (8/8 improved, `-36.2%` to `-77.4%`, `p = 0.00`) |
| Criterion Comparison (`tree_pricing`) | `mise run rust-bench-crate -- finstack-quant-models tree_pricing --baseline pre-opt` | **PASS** (13/13 improved, `-12.6%` to `-80.7%`, `p = 0.00`) |

---

## 4. Frozen `pre-opt` Baseline Immutability Verification

- Never ran `--save-baseline pre-opt`.
- Verified all `688` files under `target/criterion/**/pre-opt/*`:
  - `count = 688`
  - `max_mtime = 2026-12-07T02:39:22.227863+00:00`
  - `max_ctime = 2026-12-07T02:39:22.227863+00:00`
  - Canonical sorted JSON SHA-256 (`find target/criterion -path '*/pre-opt/*.json' -type f | LC_ALL=C sort | xargs sha256sum | sha256sum`):
    `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (byte-identical to M1 Auditor / Challenger 2 verified frozen archive).
