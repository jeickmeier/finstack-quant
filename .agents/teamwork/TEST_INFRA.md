# Test & Benchmark Infrastructure (`finstack-quant-models`)

**Status**: VERIFIED & READY (`2026-12-07T02:51:15Z`, Milestone M0 Gate PASS — 5/5 unanimous)  
**Environment**: Linux x86_64, `rustc 1.97.1 (8bab26f4f 2026-07-14)`, 2 vCPUs, Cargo `bench` profile (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`), Criterion `0.8`.

---

## 1. Canonical Execution Commands (MANDATORY — Never Run Raw `cargo test` / `cargo clippy`)

All builds, lints, unit/integration tests, and Criterion benchmarks MUST be invoked via canonical `mise run` tasks from `/home/antigravity/jeickmeier/finstack-quant`:

| Purpose | Canonical Command | Notes |
|---|---|---|
| Format workspace | `mise run rust-fmt` | Runs `cargo fmt --all` |
| Crate fmt + clippy (`-D warnings`) | `mise run rust-lint-crate -- finstack-quant-models` | Lints lib/bins/tests/examples; add `--all-features` if touching feature-gated code |
| Forbidden lint suppression check | `uv run --no-sync python scripts/check_lint_suppressions.py` | Fails on forbidden `#[allow]`/`#[expect]` outside `#[cfg(test)]` |
| Rust file LOC cap (`<= 2,000`) | `uv run --no-sync python scripts/check_loc.py` | Soft 1,000 / hard 2,000 prod LOC |
| UI boundary check | `uv run --no-sync python scripts/check_ui_boundary.py` | Ensures engine never names UI/docs dirs |
| Full crate unit + integration tests | `mise run rust-test-crate -- finstack-quant-models` | Runs `2,115` tests (`24` slow/ignored skipped) via nextest |
| Slow / ignored crate tests | `mise run rust-test-crate -- finstack-quant-models --slow` | Includes `rough_heston`, `pde::bridge2d`, `heston_probabilities`, `lmm`, `student_t`, `per_name` |
| Targeted test filter | `mise run rust-test-filter -- finstack-quant-models <filter>` | Fast targeted bit-pin / regression check |
| Benchmark validity preflight (`--test`) | `mise run rust-bench-crate -- finstack-quant-models <bench> --test` | Runs untimed numerical + `to_bits()` preflights + 1 timed iter; never writes `pre-opt` |
| Filtered single-case preflight | `mise run rust-bench-crate -- finstack-quant-models <bench> --test --filter "^<id>$"` | Isolates a single benchmark ID (`<1 s` wall time once built) |
| Compare against frozen `pre-opt` baseline | `mise run rust-bench-crate -- finstack-quant-models <bench> --baseline pre-opt` | Non-destructive comparison; writes only to `new/` and NEVER modifies `pre-opt/` |
| Filtered comparison vs `pre-opt` | `mise run rust-bench-crate -- finstack-quant-models <bench> --baseline pre-opt --filter "<regex>"` | Fast targeted before/after regression check |
| Cross-language slice gate | `mise run slice-gate` | Selects minimal affected stages from uncommitted diff |
| Full pre-PR gate | `mise run all` | Exact CI parity (`--full` adds nightly docs/doctests/slow suites) |

### Criterion Default Settings in `mise run rust-bench-crate`
- Defaults: `--sample-size 10 --warm-up-time 1 --measurement-time 1 --nresamples 1000 --noplot` (overrideable via `FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`, `FQ_BENCH_MEASUREMENT_TIME`, `FQ_BENCH_NRESAMPLES`).
- Explicit per-group overrides in source: `local_vol_calibration/2x5` uses `group.sample_size(20)`; `rough_heston_fourier/atm_1y` uses `group.sample_size(10)`.

### Hard Rules for Downstream Optimization Milestones (M1–M5)
1. **NEVER overwrite `pre-opt`!** NEVER pass `--save-baseline pre-opt` during M1–M5. `target/criterion/**/pre-opt/` is the frozen, uncontaminated baseline captured on unmodified `src/` (`SHA-256` aggregate verified across all `172 × 3` JSON files). Use `--baseline pre-opt` to compare against it, or save milestone snapshots under distinct names (e.g. `--save-baseline post-m1`).
2. **Run Criterion timing comparisons SERIALLY** (one target at a time, zero concurrent builds/tests/benchmarks on the 2-vCPU host) so timing deltas and confidence intervals remain clean and noise-free.
3. **Never weaken or remove benchmark preflights or preserve-list IDs**: all 172 benchmark IDs (64 original + 108 M0 additions) and their numerical/`to_bits()` preflights are hard contracts.

---

## 2. Benchmark Suite Map (11 Targets, 63 Groups, 172 Benchmark IDs)

All 11 targets are registered in `finstack-quant/models/Cargo.toml` (`autobenches = false`, `harness = false`) and documented in `finstack-quant/models/benches/README.md`:

| # | Target (`benches/<name>.rs`) | Cases (Preserved / New) | Covered `src/` Modules | Primary Milestone(s) |
|---|---|---:|---|---|
| 1 | `mc_hot_paths` | 13 (13 / 0) | `monte_carlo::{pricer, discretization, engine}` (GBM, LSMC, LSQ, Heston QE, Rough Heston, HW1F, Sobol bridge) | **M1**, M5 |
| 2 | `mc_scaling` | 38 (38 / 0) | `monte_carlo::{process, discretization, pricer, rng}` (GBM, Heston, LSMC, LSQ, Rough Heston, LMM forwards/steps/caplet, MultiGBM, Volterra, ExactGbm) | **M1**, M5 |
| 3 | `mc_extended` *(New)* | 24 (0 / 24) | `monte_carlo::{engine [Rayon parallel], payoff/*, process/*, discretization/*, greeks/*, simulate/*, rng/fbm}` | **M1**, M5 |
| 4 | `pde_solvers` *(New)* | 8 (0 / 8) | `pde::{solver, solver2d, adi, stepper, exercise, operator, operator2d, bridge, bridge2d}` | **M2**, M5 |
| 5 | `tree_pricing` *(New)* | 13 (0 / 13) | `trees::{binomial_tree, tree_framework, kink_smoothing, hull_white_tree, short_rate_tree/*, two_factor_rates_credit/*}` | **M2**, M5 |
| 6 | `fourier_pricing` *(Expanded)* | 13 (7 / 6) | `fourier::{cos, law}` (BS, Merton jump, VG COS) & `closed_form::heston` / `volatility::heston` | **M3**, M5 |
| 7 | `volatility_models` *(New)* | 17 (0 / 17) | `volatility::{sabr/*, svi, implied, local_vol, local_vol_calibration, rough_heston, arbitrage/*, fx, variance_replication}` | **M3**, M5 |
| 8 | `closed_form_and_rates` *(New)* | 16 (0 / 16) | `closed_form::{vanilla, black, bachelier, asian, barrier, lookback, quanto, implied_vol}` & `rates::{hull_white, clock, hw1f/*, dtsm/*}` | **M3** (closed-form), **M4** (rates), M5 |
| 9 | `correlation_and_credit` *(New)* | 17 (0 / 17) | `correlation::{copula/*, latent_factor, portfolio_loss, recovery}` & `credit::{merton/*, pool/*, toggle_exercise, lgd/*, recovery_waterfall}` | **M4**, M5 |
| 10 | `migration_matrix` *(Expanded)* | 8 (4 / 4) | `credit::migration::{simulation, generator, projection}` | **M4**, M5 |
| 11 | `liquidity` *(Expanded)* | 5 (2 / 3) | `liquidity::{estimators, almgren_chriss, kyle}` | **M4**, M5 |
| | **Total** | **172 (64 / 108)** | **All 11 domain modules covered (100%)** | **M0–M5** |

---

## 3. Non-Negotiable Bit-Pin, Numerical & Schema Regression Filters

Every optimization milestone (M1–M4) MUST run `mise run rust-test-crate -- finstack-quant-models` plus its domain-specific bit-pin / slow filters:

| Milestone | Mandatory Scoped Test Filters | Mandatory Bench `--baseline pre-opt` Targets |
|---|---|---|
| **M1 (`monte_carlo`)** | `lmm_extreme`, `lmm`, `brownian_bridge`, `prepared_hw1f`, `philox`, `engine`, plus `--slow` for rough vol / lookback | `mc_hot_paths`, `mc_scaling`, `mc_extended` |
| **M2 (`pde`, `trees`)** | `stepper_bit_pin`, `binomial_tree_prices_are_bit_pinned`, `kink_smoothing`, `rates_credit_tree`, plus `--slow` for `pde::bridge2d` | `pde_solvers`, `tree_pricing` |
| **M3 (`volatility`, `closed_form`, `fourier`)** | `heston_probabilities` (incl. `--slow` / ignored bit-pin panel!), `vol_models_quantlib_tests`, `sabr_golden`, `fx_delta_vol_tests`, `vol_surface_tests`, plus `--slow` for `rough_heston` | `fourier_pricing`, `volatility_models`, `closed_form_and_rates` |
| **M4 (`rates`, `correlation`, `credit`, `liquidity`)** | `portfolio_loss`, `model_schema_contract`, `merton_reference_tests`, `recovery_waterfall`, `dtsm_serde`, plus `--slow` for `student_t` & `per_name` | `closed_form_and_rates`, `correlation_and_credit`, `migration_matrix`, `liquidity` |
| **M5 (Final Gate)** | Full `mise run rust-test-crate -- finstack-quant-models --slow`, `mise run all-fmt`, `mise run all`, `scripts/check_loc.py`, plus downstream consumer benches (`valuations`, `calibration`) | All 11 `models` targets vs `pre-opt` |

---

## 4. Verified Benchmark Hygiene Contract (All 172 Cases)
- **90 / 90** new & expanded `b.iter` closures consume BOTH primary inputs AND complete outputs through `std::hint::black_box(...)`.
- **0 / 90** closures contain timed assertions or multi-iteration mutable state contamination.
- **100%** of fixture setup and numerical/determinism (`to_bits()`) preflights run strictly inside each selected Criterion closure (`|b|`) before `b.iter`, so `--filter` cleanly skips unrelated workloads.
- **0** forbidden `#[allow]`/`#[expect]` suppressions across all new & modified benchmark files.
- **100%** exact parity (`172 / 172`) between `target/criterion/**/pre-opt/estimates.json`, `finstack-quant/models/benches/README.md`, and `.agents/teamwork/TEST_READY.md`.
