# M2 gen3 iter1 — Integrity Auditor Handoff

**Verdict: CLEAN**
Audited 2026-12-07T22:49Z–22:54Z. Read-only: no edits to the working tree, no Criterion runs.

## Check 1 — Write boundary: PASS
- `git status --short`: the modified non-agent files are `models/Cargo.toml`, `models/README.md`, `benches/{README.md,fourier_pricing.rs,liquidity.rs,migration_matrix.rs}`, untracked benches `{closed_form_and_rates,correlation_and_credit,mc_extended,pde_solvers,tree_pricing,volatility_models}.rs` (M0), `src/monte_carlo/**` (M1), and 8 `src/pde/*.rs` + 16 `src/trees/**` files (M2). Nothing changed under `models/tests`, `schemas`, `valuations`, `mise.toml` or `scripts` (`git diff --stat -- finstack-quant/models/tests finstack-quant/valuations` is empty).
- mtime timeline (`ls --time-style=full-iso`):
  - benches, Cargo.toml and README: all ≤ 02:26:31Z. That is before the pre-opt freeze at 02:39Z and well before M2 started at 07:50Z.
  - modified `src/monte_carlo/**`: latest 07:08:00Z, also before M2 started.
  - modified `src/pde/**` and `src/trees/**`: 08:25Z–09:28Z, inside the M2 window.
- `find finstack-quant -newer benches/closed_form_and_rates.rs -type f` (excluding target, monte_carlo, pde, trees) returns nothing. So M2 wrote nothing outside its boundary.
- Small mismatch: the worker reports "21 files", but git shows 24 modified pde+trees files. The difference may be test files (`short_rate_tree/tests.rs`, `two_factor_rates_credit/tests.rs`) counted separately. Either way, all 24 are inside the allowed boundary.

## Check 2 — Anti-cheat: PASS
- **Tests.** Searched the pde/trees diff for removed `#[test]`, `#[ignore]`, `assert` or pin lines: none.
  - The only existing test edit is `short_rate_tree/tests.rs:431`, which changes the accessor `lattice.probs[step][j]` to `lattice.probs_at(j_signed)` because the storage layout changed. The assertion is the same.
  - `two_factor_rates_credit/tests.rs` only adds lines (+58).
  - No hex pin constants changed in the diff. `STEPPER_PIN`/`LINUX_STEPPER_PIN` (`pde/solver.rs:607-673`) are untouched.
  - No tolerances were loosened. The tolerance lines added are in new tests only.
- **Removed functions.** 13 function names were deleted without a same-name replacement, e.g. `apply_x_operator`, `implicit_x_sweep`, `compute_cross_derivative`, `induct`, `branch_probabilities`. All are internal helpers whose work moved into fused or SoA paths; none is a test.
- **Special-casing and caching.**
  - No bench-size or "bench" literals, and no statics, `OnceLock`, `HashMap` or `Mutex` used as result caches.
  - The one `thread_local!` (`pde/stepper.rs:22`) is a scratch buffer of at most 16,384 f64s. It falls back to a local buffer if already borrowed and holds no results between calls.
  - The `alpha.to_bits()` factor caches are local to one solve: `pde/solver.rs:265` lives inside `march_theta`, and `adi.rs:135-230` (`StepCache2D`) is built per solve. They sit behind the `is_time_homogeneous()` branch, which already existed at HEAD (`solver.rs:257`, `adi.rs:372`).
- **Brent tail pruning** (`short_rate_tree/bdt.rs:80-102`, same in BK). Brent skips the outer nodes whose state prices sum to at most `1e-22*target_df` on each side.
  - The rate is clamped to ≥ `alpha_lb`, so `tree_df` ≤ 1 and the dropped part of the objective is ≤ 1e-22 of `target_df`. That is about 1e-6 ulp, far below Brent's 1e-12 tolerance. The rule is general and does not depend on bench inputs.
  - Note: the worker calls this "bit-identical". Summation order can in principle move the last bit, so that holds only for the pinned cases tested. The pin tests do pass. This is a minor overclaim, not a violation.
- **`#[cfg(test)]` on `price_recombining_tree`, `RecombiningLattice`, `RecombiningInputs`** (`trees/tree_framework.rs:405-452`). All three are `pub(crate)`, so the public API does not change. After the switch to direct engines they have no production callers, and `cfg(test)` is the AGENTS.md-approved alternative to `allow(dead_code)`. They remain the test oracle.
  - Minor doc drift: `src/trees/README.md:34,81,361-370` still describes them as the shared engine and extension path. This is documentation only.
- **`black_box` removal** (`two_factor_rates_credit/sampling.rs`). The two removed `std::hint::black_box(table.get(step+1,...))` calls only warmed the next row into cache, as their comment said. Removing them does not change results.
  - I checked the rewritten `sampled_moves` against the old one case by case; they give the same results.
  - The new zero-vol lookup uses `vol==0.0` where the old code used `row.shift==0.0`. Even if the two disagreed, the band-table miss falls back to `rate_node_terms` on the same value. `joint_probabilities` is now `#[cfg(test)]` and checked by `sampled_states_match_direct_node_terms_bit_for_bit`.
- **Suppressions and safety.**
  - `uv run --no-sync python scripts/check_lint_suppressions.py` → "No forbidden lint suppressions…", exit 0.
  - `uv run --no-sync python scripts/check_loc.py` → exit 0, all 2657 files ≤ 2000 lines.
  - No `#[allow]`, `#[expect]` or `unsafe` added. The added `.expect`/`panic!` lines are all in new test code.

## Check 3 — Pre-opt baseline immutability: PASS
Checked at the start (22:49Z) and again at the end (22:54Z):
- `find target/criterion -type d -name pre-opt | wc -l` = 172
- `find target/criterion -path '*/pre-opt/*' -type f | wc -l` = 688
- `find target/criterion -path '*/pre-opt/*.json' -type f | LC_ALL=C sort | xargs sha256sum | sha256sum` = `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (matches)

## Check 4 — Spot-verify claimed results: PASS
- `mise run rust-test-filter -- finstack-quant-models bit_pin` → 4/4 passed: `stepper_bit_pin`, `binomial_tree_prices_are_bit_pinned`, `short_rate_tree_prices_are_bit_pinned`, `barrier_price_bit_pin`.
- `mise run rust-test-filter -- finstack-quant-models two_factor_rates_credit` → 37/37 passed.
- `mise run rust-test-filter -- finstack-quant-models pde::` → 74/74 passed.
- `mise run rust-test-filter -- finstack-quant-valuations-exotics barrier_pde_stepper_bit_pin` → 1/1 passed.
- Not re-run: the Criterion speedups (not my role) and the full crate suite.

## Non-blocking notes for the orchestrator
1. Worker overclaims: "bit-identical" for the Brent pruning, and "21 files" against 24 actually modified.
2. `src/trees/README.md` still points to the now test-only `price_recombining_tree` as the extension path.
