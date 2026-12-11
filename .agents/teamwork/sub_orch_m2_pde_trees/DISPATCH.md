# Dispatch Record — Milestone M2 (`sub_orch_m2_pde_trees`)

- **Role**: DISPATCH-ONLY Sub-Orchestrator for Milestone M2 (PDE & Tree Solvers Optimization)
- **Conversation ID**: `b85f3e02f2d60ae7c1c0521a9a2a2aa6`
- **Parent Orchestrator Conversation ID**: `82430e8d30335f2772ecb0fb0d62640f`
- **Working Directory**: `/home/antigravity/jeickmeier/finstack-quant`
- **State Folder**: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/sub_orch_m2_pde_trees`
- **Started At (UTC)**: `2026-12-07T07:50:29Z`

## Exclusive Write Ownership (Features #14–#15)
- **Allowed**: `finstack-quant/models/src/pde/**` and `finstack-quant/models/src/trees/**` ONLY.
- **Strictly Forbidden**: M0 files (`Cargo.toml`, `README.md`, `benches/**`), M1 files (`src/monte_carlo/**`, 53 verified files), `finstack-quant/models/tests/**`, `finstack-quant/models/schemas/**`, and any `src/` module outside `src/pde/**` and `src/trees/**`.

## Mandatory Reference Files (Pass `ORIGINAL_REQUEST.md` Verbatim to Every Subagent)
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/ORIGINAL_REQUEST.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/PROJECT.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/TEST_INFRA.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/TEST_READY.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_2/handoff.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_3/handoff.md`
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/sub_orch_m1_mc_gen2/handoff.md`

## Frozen `pre-opt` Baseline Contract
- `172/172` dirs, `688/688` files under `target/criterion/**/pre-opt/`.
- Canonical sorted 688-file `sha256sum`: `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`.
- OS kernel `st_ctime_ns == st_mtime_ns <= 2026-12-07T02:39:22.227863Z`, `516/516` `TEST_READY.md` parity.
- NEVER run `--save-baseline pre-opt`; ALWAYS run `--baseline pre-opt` strictly serially.

## Target Benchmarks (21 Cases Across 2 Targets)
1. `pde_solvers` (8 cases):
   - `pde_1d_bs_american/{100x100,200x200}` (`468.26 µs`, `1.70 ms`)
   - `pde_1d_bs_european/{100x100,200x200}` (`262.49 µs`, `909.89 µs`)
   - `pde_1d_thomas_kernel/{200,1000}` (`7.38 µs`, `36.75 µs`)
   - `pde_2d_heston_adi/{51x25x50,101x41x100}` (`7.07 ms`, `46.46 ms`)
2. `tree_pricing` (13 cases):
   - `binomial_american_put/{200,500,1000}` (`329.73 µs`, `1.97 ms`, `8.34 ms`)
   - `hw1f_trinomial_calibrate_and_price/{50,100}` (`289.84 µs`, `1.12 ms`)
   - `rates_credit_2f_tree/{calibrate_50,price_50,price_50_node_coupons,price_100,sample_paths_2048x50}` (`383.10 µs`, `1.70 ms`, `2.55 ms`, `13.18 ms`, `5.69 ms`)
   - `short_rate_tree/{ho_lee_100,bdt_100,bk_100}` (`901.37 µs`, `2.73 ms`, `4.22 ms`)

## Hard Guardrails
- Public traits (`PdeProblem1D`, `PdeProblem2D`, `TreeValuator`) & all 112 model JSON schemas backward-compatible and byte-identical (`#[serde(skip)]` + `#[schemars(skip)]` on any cached runtime field, rebuilt cleanly on deserialize/`TryFrom`).
- Zero `unsafe`, zero `unwrap`/`expect`/`panic`/`unreachable` outside `#[cfg(test)]`, zero forbidden `#[allow]`/`#[expect]`, `-D warnings`, `-D missing_docs`, `# Arguments` on every public function/method with inputs (`check_public_api_input_docs.py -p finstack-quant-models`), hard LOC limit `<= 2,000` prod LOC (`check_loc.py` — watch `trees/two_factor_rates_credit/pricing.rs`).
- Exact bit-pin preservation: `stepper_bit_pin` (`STEPPER_PIN`/`LINUX_STEPPER_PIN`), `binomial_tree_prices_are_bit_pinned`, `kink_smoothing` non-crossing `to_bits()`, and all `rates_credit_tree` / `pde::bridge2d` / tree tests.
- Revert any optimization causing a regression or zero measurable Criterion gain.
