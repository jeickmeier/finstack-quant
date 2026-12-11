# RESUME — `finstack-quant-models` performance plan

This file is the single entry point for continuing the plan on a new machine.
Read it first, then [`PROJECT.md`](PROJECT.md) (plan, feature inventory, hard
guardrails) and [`TEST_INFRA.md`](TEST_INFRA.md) (canonical commands, bench map).

Original request ([`ORIGINAL_REQUEST.md`](ORIGINAL_REQUEST.md)):
> Optimize the models crate performance against bench. Add additional benchmarks as necessary.

Branch: `perf/models-bench` (based on `master` @ `c30d620e`).

---

## 1. Where it stopped (2026-12-07 ~10:00 UTC)

| Milestone | Scope | Status |
|---|---|---|
| M0 | 6 new + 3 expanded Criterion targets (11 targets / 172 IDs), README fixes | **DONE** — 5/5 review gate passed |
| M1 | `src/monte_carlo/**` (Features #9–#13) | **DONE** — 5/5 review gate passed (Iter 2); 72/75 faster, 1.707× geomean, 0 regressions |
| M2 | `src/pde/**`, `src/trees/**` (Features #14–#15) | **IMPLEMENTED, NOT VERIFIED** — worker reports 21/21 faster, all tests green; the review wave was interrupted before any verdict |
| M3 | `src/volatility/**`, `src/closed_form/**`, `src/fourier/**` (Features #16–#19) | NOT STARTED |
| M4 | `src/rates/**`, `src/correlation/**`, `src/credit/**`, `src/liquidity/**` (Features #20–#23) | NOT STARTED |
| M5 | Final bench pass, adversarial hardening, `mise run all` (Feature #24) | NOT STARTED |

Useful prior outputs:
- M2 worker handoff (changed files, per-case timings, design notes): [`m2_iter1_worker/handoff.md`](m2_iter1_worker/handoff.md)
- M2 bit-pin constraints found by explorers: [`sub_orch_m2_pde_trees/progress.md`](sub_orch_m2_pde_trees/progress.md) (08:10Z entry)
- M3/M4 optimization targets (file-level ideas per feature): `PROJECT.md` Feature Inventory rows #16–#23, plus the
  survey handoffs in `teamwork_preview_explorer_survey_{2,3}/`
- M1 final handoff (patterns that worked, e.g. keep `PathState` stack-local for SROA, outline cold Philox helpers): [`m1_gen2_iter2_worker/handoff.md`](m1_gen2_iter2_worker/handoff.md)

The `m*_iter*_*` and `sub_orch_*` folders are logs from the remote run. The
conversation IDs inside them are dead; use them as reference only.

---

## 2. One-time local setup: re-capture the `pre-opt` baseline

The frozen `pre-opt` Criterion baseline lived in `target/criterion/` on the
remote VM and is **not** in git. Timings from different machines can't be compared,
so capture a fresh baseline on your machine before comparing anything.

M0 made **zero** `src/` edits, so the baseline = `master`'s `src/` + this
branch's benches and `Cargo.toml`. On a clean `perf/models-bench` checkout:

```bash
# 1. Temporarily restore unoptimized sources (benches/Cargo.toml stay from this branch)
git checkout master -- finstack-quant/models/src

# 2. Smoke-check, then save the baseline SERIALLY, one target at a time, machine otherwise idle
for b in mc_hot_paths mc_scaling mc_extended pde_solvers tree_pricing fourier_pricing \
         volatility_models closed_form_and_rates correlation_and_credit migration_matrix liquidity; do
  mise run rust-bench-crate -- finstack-quant-models "$b" --test || break
  mise run rust-bench-crate -- finstack-quant-models "$b" --save-baseline pre-opt || break
done

# 3. Put the optimized sources back and confirm the tree is clean
git checkout perf/models-bench -- finstack-quant/models/src
git status --short   # must be empty
```

From now on: **never** pass `--save-baseline pre-opt` again. Compare with
`--baseline pre-opt`; save milestone snapshots under other names (`post-m2`, ...).

Optional sanity check: run `mc_hot_paths` and `mc_scaling` with `--baseline pre-opt`.
The speedups should roughly match M1's (e.g. `lmm_caplet` ≈ −80%, `rough_heston_step/252` ≈ −75%).

> [!NOTE]
> `pde::solver::stepper_bit_pin` has separate `STEPPER_PIN` / `LINUX_STEPPER_PIN`
> values. If you are not on Linux x86_64 and a bit-pin test fails, first check it on
> `master`. If it also fails there, the cause is the platform, not this branch.

---

## 3. Next steps, in order

Each milestone runs the same loop:

1. **Explore**: read the milestone's feature rows in `PROJECT.md` and the relevant code/tests; note every bit-pin and tolerance you must not move.
2. **Implement**: edit only files inside the milestone's scope.
3. **Validate (scoped)**:
   - `mise run rust-fmt`
   - `mise run rust-lint-crate -- finstack-quant-models`
   - `uv run --no-sync python scripts/check_lint_suppressions.py && uv run --no-sync python scripts/check_loc.py && uv run --no-sync python scripts/check_ui_boundary.py && uv run --no-sync python scripts/check_public_api_input_docs.py`
   - `mise run rust-test-crate -- finstack-quant-models` and `... --slow`
   - each milestone bench: `--test`, then `--baseline pre-opt` (serially)
4. **Review**: independent review of the diff (correctness, edge cases, cache invalidation, bit-pins, no weakened tests, no regressions). Fix and repeat until clean.
5. **Commit** the milestone (`mise run slice-gate` before committing) and update the Status column in `PROJECT.md`.

### Step 1 — Finish M2 (verification only)
- Re-run the step 3 validation for M2, plus:
  - `mise run rust-test-filter -- finstack-quant-models stepper_bit_pin`
  - `mise run rust-test-filter -- finstack-quant-models binomial_tree_prices_are_bit_pinned`
  - `mise run rust-test-filter -- finstack-quant-models short_rate_tree_prices_are_bit_pinned`
  - `mise run rust-test-filter -- finstack-quant-models kink_smoothing`
  - downstream: `mise run rust-test-filter -- finstack-quant-valuations-exotics barrier_pde_stepper_bit_pin`
  - benches: `pde_solvers`, `tree_pricing` vs `pre-opt`
- Review the M2 diff: `git diff master -- finstack-quant/models/src/pde finstack-quant/models/src/trees`.
  Things to check: the 2D `HomogeneousCache2D` stays scoped to a single `Solver2D::solve` call; the alpha
  factor cache keys on `dt.to_bits()`; `HullWhiteTreeConfig`/`ShortRateTreeConfig` struct literals stay
  source-compatible; `RecombiningLattice` `#[cfg(test)]` gating is correct; `hull_white_tree.rs` stays under 1,000 prod LOC.
- Commit: `perf(models): PDE and tree solver optimizations (M2)`.

### Step 2 — M3: Volatility, Closed-Form & Fourier (Features #16–#19)
- Scope: `src/volatility/**`, `src/closed_form/**`, `src/fourier/**`.
- Benches: `fourier_pricing`, `volatility_models`, `closed_form_and_rates` (closed-form cases).
- Must stay green: `tests/performance/heston_probabilities.rs` **including `#[ignore]` bit-pins** (`--slow`),
  `vol_models_quantlib_tests`, `sabr_golden`.

### Step 3 — M4: Rates, Correlation, Credit & Liquidity (Features #20–#23)
- Scope: `src/rates/**`, `src/correlation/**`, `src/credit/**`, `src/liquidity/**`.
- Benches: `closed_form_and_rates` (rates cases), `correlation_and_credit`, `migration_matrix`, `liquidity`.
- Must stay green: `tests/portfolio_loss.rs` (exact Philox draw order, serial ≡ parallel),
  `model_schema_contract` (any new cached field: `#[serde(skip)]` + `#[schemars(skip)]`, rebuilt on deserialize),
  `merton_reference_tests`, `--slow`.

### Step 4 — M5: Final pass & gate (Feature #24)
1. Re-run all 11 targets vs `pre-opt`; record a before/after table (all 172 IDs, geomean, regressions = 0).
   Revert any optimization that doesn't clearly improve its bench (see `PROJECT.md` guardrails).
2. Spot-check downstream consumer benches in `valuations` / `calibration` for regressions.
3. Adversarial review of all modified code: numerical edge cases, overflow, NaN, cache staleness, determinism. Add regression tests for anything found.
4. `mise run gen-write` (should be a no-op, since no wire/binding changes) → `mise run all-fmt` → `mise run all`.
5. Delete `.agents/teamwork/` (planning state, not product code), commit, open the PR with the before/after table.

---

## 4. Hard rules (summary — full list in `PROJECT.md` §Interface Contracts)

- No public API, trait signature, or JSON schema changes. Optimizations stay internal.
- Never weaken, delete, or loosen existing tests, tolerances, bit-pins, or bench preflights.
- Use `mise run ...` tasks only; never raw `cargo test` / `cargo clippy`.
- Run Criterion comparisons serially on an otherwise idle machine.
- Never overwrite `pre-opt` after the one-time capture in section 2.
- Keep it simple: no speculative abstractions; every change must show a measurable bench win.

---

## 5. Prompt to hand a local agent

```text
Continue the finstack-quant-models performance plan on branch perf/models-bench.
Read .agents/teamwork/RESUME.md first and follow it exactly. Then read PROJECT.md and TEST_INFRA.md.
If target/criterion/**/pre-opt does not exist, do RESUME.md section 2 first.
Then do section 3 in order: finish verifying M2, then M3, M4, M5.
After each milestone: commit and update the Status column in PROJECT.md.
Obey the hard rules in section 4 and AGENTS.md.
```
