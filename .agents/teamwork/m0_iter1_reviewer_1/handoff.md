# Milestone M0 (Iteration 1) — Reviewer 1 (Primary) Handoff

## Final Verdict: `APPROVE`

All five primary verification gates for Milestone M0 (Features #1–#7 + clean `pre-opt` baseline capture for Feature #8) passed independently with zero blocking issues, zero compiler warnings, zero test/preflight failures, zero write-boundary violations, and 100% disk-to-handoff accuracy across all 172 Criterion benchmark IDs.

---

## 1. Exclusive Write-Boundary Verification — PASS

Independently ran `git status --short`, `git diff --stat`, and `git diff finstack-quant/models/Cargo.toml`:

- **Modified tracked files (6)**:
  - `finstack-quant/models/Cargo.toml` (`+24 / -0` lines: ONLY the 6 new `[[bench]]` entries with `harness = false`; zero dependency, feature, or lint changes)
  - `finstack-quant/models/README.md` (`+1 / -4` lines: line 36 updated)
  - `finstack-quant/models/benches/README.md` (`+122 / -42` lines)
  - `finstack-quant/models/benches/fourier_pricing.rs` (`+219 / -7` lines)
  - `finstack-quant/models/benches/liquidity.rs` (`+118 / -6` lines)
  - `finstack-quant/models/benches/migration_matrix.rs` (`+120 / -3` lines)
- **Newly created repository files (6)**:
  - `finstack-quant/models/benches/pde_solvers.rs` (379 LOC)
  - `finstack-quant/models/benches/tree_pricing.rs` (671 LOC)
  - `finstack-quant/models/benches/volatility_models.rs` (794 LOC)
  - `finstack-quant/models/benches/closed_form_and_rates.rs` (1,186 LOC)
  - `finstack-quant/models/benches/correlation_and_credit.rs` (788 LOC)
  - `finstack-quant/models/benches/mc_extended.rs` (1,405 LOC)
- **Untouched protected areas**:
  - **ZERO** changes under `finstack-quant/models/src/`
  - **ZERO** changes under `finstack-quant/models/tests/`
  - **ZERO** changes to `mc_hot_paths.rs`, `mc_scaling.rs`, `support/fixtures.rs`, `support/validity.rs`

---

## 2. Full Crate Lint, Suppression, Repo Checks & Test Gate — PASS

All checks invoked via canonical `mise run` / `uv run --no-sync` commands (zero raw `cargo test` / `cargo clippy`):

| Check | Exact Command | Result |
|---|---|---|
| Crate fmt + clippy | `mise run rust-lint-crate -- finstack-quant-models` | **PASS** (exit 0, `Finished dev profile`, 0 warnings) |
| Lint suppressions | `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS** (exit 0: `No forbidden lint suppressions or test-file names in production Rust.`) |
| File LOC limit | `uv run --no-sync python scripts/check_loc.py` | **PASS** (exit 0: `All 2657 Rust source files are within the 2000-line limit.`) |
| UI boundary check | `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS** (exit 0) |
| Unit + integration tests | `mise run rust-test-crate -- finstack-quant-models` | **PASS** (exit 0: `Summary [  64.819s] 2115 tests run: 2115 passed, 24 skipped`) |

---

## 3. Full 11-Target `--test` Validity Sweep — PASS

Executed `mise run rust-bench-crate -- finstack-quant-models <bench> --test` serially across all 11 declared targets:

| # | Target | `--test` Cases Passed | Compiler Warnings |
|---|---|---:|---:|
| 1 | `mc_hot_paths` | 13 / 13 `Success` | 0 |
| 2 | `mc_scaling` | 38 / 38 `Success` | 0 |
| 3 | `fourier_pricing` | 13 / 13 `Success` | 0 |
| 4 | `migration_matrix` | 8 / 8 `Success` | 0 |
| 5 | `liquidity` | 5 / 5 `Success` | 0 |
| 6 | `pde_solvers` | 8 / 8 `Success` | 0 |
| 7 | `tree_pricing` | 13 / 13 `Success` | 0 |
| 8 | `volatility_models` | 17 / 17 `Success` | 0 |
| 9 | `closed_form_and_rates` | 16 / 16 `Success` | 0 |
| 10 | `correlation_and_credit` | 17 / 17 `Success` | 0 |
| 11 | `mc_extended` | 24 / 24 `Success` | 0 |
| | **Grand Total** | **172 / 172 `Success`** | **0** |

---

## 4. `pre-opt` Baseline Completeness & Accuracy Verification — PASS

Verified programmatically via inline `python3 -c` over `target/criterion/**/pre-opt/{estimates.json,benchmark.json,sample.json}` (never overwriting `pre-opt`):

- **On-disk completeness**: **172 / 172** unique `full_id`s present on disk (`64` preserved verbatim from `HEAD` + `108` newly added).
- **Exact preservation of 64 existing IDs**: Independently checked `git show HEAD` on `fourier_pricing.rs` (7 IDs), `migration_matrix.rs` (4 IDs), `liquidity.rs` (2 IDs), plus untouched `mc_hot_paths.rs` (13 IDs) and `mc_scaling.rs` (38 IDs) — all 64 original IDs preserved verbatim without altering measured work.
- **Disk vs `m0_iter1_worker/handoff.md` cross-check**:
  - Parsed handoff entries: `172` (`64` Preserved, `108` New)
  - Missing from handoff: `0`
  - Extra in handoff: `0`
  - Median point estimate & 95% CI formatting/value mismatches across all 172 IDs: **0**
- **Numerical & capture integrity**:
  - Anomalies in `mean`/`median`/`std_dev` finiteness, positivity, or CI ordering (`lo <= pt <= hi`): **0**
  - Observed sample sizes: `[10, 20]` (`20` on `local_vol_calibration/2x5` due to explicit `group.sample_size(20)` in `volatility_models.rs:492`; `10` on all remaining 171 IDs)
  - Capture window: `2026-12-07T01:47:33Z` (`cos_batch/16`) → `2026-12-07T01:58:26Z` (`scaling_exact_gbm_steps/504`), strictly after the latest bench source edit (`2026-12-07T01:34:17Z`, `mc_extended.rs`).
  - Confirmed `target/criterion/**/pre-opt` remained untouched after review (`count=172`, `latest_mtime=2026-12-07T01:58:26.148422+00:00`).

---

## 5. Documentation, Benchmark Hygiene & Repo Standards Review — PASS

- **`finstack-quant/models/README.md` (lines 30–50)**:
  - Line 36 accurately reflects `Cargo.toml`: `default = ["json-schema", "finstack-quant-core/default", "finstack-quant-cashflows/default"]`, no `mc` feature, and `rayon` target-gated under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`.
- **`finstack-quant/models/benches/README.md`**:
  - Accurately lists all 11 targets matching `Cargo.toml`, exact per-target and total case counts (`172`), updated `fourier_pricing` description (`cos_batch`, 64 terms + Merton/VG), and canonical `mise run rust-bench-crate` commands.
  - Programmatically expanded all brace expressions in `benches/README.md` against the 172 disk `full_id`s: **0 of 172 IDs missing**.
- **Benchmark hygiene & `AGENTS.md` / `INVARIANTS.md` compliance**:
  - Inspected all 3 modified and 6 new bench files: every case wraps timed outputs/inputs in `std::hint::black_box`, sets `Throughput::Elements`, runs fixture construction + independent/analytic + bit-exact repeat preflights inside the Criterion closure outside `b.iter` (so `--filter` skips unrelated fixtures), and keeps runtime sizing reasonable (`95.9 ns` – `412.95 ms/iter`).
  - Scanned all 9 new/modified bench files: **0** `#[allow(...)]`, **0** `#[expect(...)]`, **0** `unsafe`, **0** `todo!`/`unimplemented!`.
  - Feature #3/#5 API check: verified `BinomialTree::price_american` exercises the `FxHashSet` early-exercise path in `price_at_nodes` (directly targeting M2 Feature #15), and `rates/hull_white.rs` exposes `hw_bond_vol`, `hw1f_zcb_option_price`, and `hw1f_cap_floor_price` (all benchmarked in `closed_form_and_rates.rs`; no Jamshidian swaption helper lives in `models`).

### Non-Blocking Minor Notes (No Changes Required for M0 Approval)
1. `finstack-quant/models/benches/README.md:143`: Does not explicitly note `(sample size 20)` for `local_vol_calibration/2x5` (configured via `group.sample_size(20)` at `finstack-quant/models/benches/volatility_models.rs:492`), whereas line 144 notes `(sample size 10)` for `rough_heston_fourier/atm_1y`.
2. `finstack-quant/models/benches/mc_extended.rs:1387-1388`: Executes `assert!(out[n - 1].is_finite())` and `black_box(&out)` inside `b.iter` (negligible overhead vs 2.88 µs; `black_box(out.as_slice())` without the inner assert would match `pde_solvers.rs:364`).
3. Pre-existing doc drift outside M0 diff: `finstack-quant/models/README.md:526-528` summarizes only 6 groups of `mc_hot_paths.rs`, and `finstack-quant/models/README.md:547` (`src/README.md`) / `finstack-quant/models/benches/README.md:241` (`../../../.plans/CORE-CASHFLOW-MODEL-PERFORMANCE-PLAN.md`) reference nonexistent files.
4. Feature #8 process note: `.agents/teamwork/TEST_INFRA.md` and `.agents/teamwork/TEST_READY.md` are not yet present on disk (expected to be published by the M0 sub-orchestrator upon verification wave approval).
