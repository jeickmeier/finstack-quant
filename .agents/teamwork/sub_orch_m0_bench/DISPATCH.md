# Milestone M0 Dispatch Log

## Initial Dispatch — 2026-12-07T00:42:51Z
- **From**: Project Orchestrator (`0a1477b8c460a3daa8a6b8c66c6174b6`)
- **To**: Sub-orchestrator M0 (`91d35df910f5a07e3297818f8efe2705`)
- **Milestone**: M0 — E2E Benchmark Suite & Pre-Opt Baseline Freeze (E2E Benchmark & Verification Track Orchestrator)
- **Objective**:
  - Preserve all 64 existing Criterion benchmark IDs across `mc_hot_paths`, `mc_scaling`, `fourier_pricing`, `migration_matrix`, and `liquidity`.
  - Apply targeted additive expansions & doc polish to `fourier_pricing.rs`, `migration_matrix.rs`, `liquidity.rs`, `benches/README.md`, and `models/README.md:36`.
  - Add 6 new Criterion targets in `finstack-quant/models/Cargo.toml` (`[[bench]]` only, `harness = false`) and `finstack-quant/models/benches/`: `pde_solvers`, `tree_pricing`, `volatility_models`, `closed_form_and_rates`, `correlation_and_credit`, `mc_extended`.
  - Verify `mise run rust-lint-crate -- finstack-quant-models`, `mise run rust-test-crate -- finstack-quant-models`, and `mise run rust-bench-crate -- finstack-quant-models <bench> --test` across all 11 targets.
  - Capture clean `--save-baseline pre-opt` serially across all 11 targets with ZERO edits under `finstack-quant/models/src/` or `finstack-quant/models/tests/`.
  - Publish `.agents/teamwork/TEST_INFRA.md`, `.agents/teamwork/TEST_READY.md`, and `.agents/teamwork/sub_orch_m0_bench/handoff.md`.
- **Write Boundaries**:
  - Allowed repo files: `finstack-quant/models/Cargo.toml` (`[[bench]]` ONLY), `finstack-quant/models/benches/**`, `finstack-quant/models/README.md`.
  - Allowed teamwork files: `.agents/teamwork/TEST_INFRA.md`, `.agents/teamwork/TEST_READY.md`, `.agents/teamwork/sub_orch_m0_bench/**`.
  - Forbidden: ANY edit under `finstack-quant/models/src/` or `finstack-quant/models/tests/`, ANY Cargo dependency or feature changes.
