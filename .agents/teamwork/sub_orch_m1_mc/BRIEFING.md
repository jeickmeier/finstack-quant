# BRIEFING — Milestone M1 Sub-Orchestrator (`sub_orch_m1_mc`)

## Identity & Hierarchy
- **Role**: DISPATCH-ONLY Sub-Orchestrator for Milestone M1 (Monte Carlo & Linear Algebra Optimization)
- **Conversation ID**: `5847474fd193f749e8861e9cd374c533`
- **Parent Orchestrator ID**: `0a1477b8c460a3daa8a6b8c66c6174b6`
- **State Folder**: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/sub_orch_m1_mc`
- **Workspace**: `/home/antigravity/jeickmeier/finstack-quant`

## Mission & Scope (Features #9–#13)
Optimize `finstack-quant/models/src/monte_carlo/**` against frozen `pre-opt` Criterion baselines (`mc_hot_paths`, `mc_scaling`, `mc_extended` — 75 cases total) with 100% preservation of accuracy, bit-pins, serial ≡ parallel determinism, lint/doc/LOC rules, and wire/public-API stability:
- **Feature #9**: LMM Drift & Predictor-Corrector (`process/lmm.rs`, `discretization/lmm_predictor_corrector.rs`)
- **Feature #10**: Rough Heston Hybrid, Volterra, CholeskyFbm, RoughBergomi, CheyetteRough (`discretization/{rough_heston,rough_bergomi,cheyette_rough}.rs`, `rng/{volterra,fbm}.rs`)
- **Feature #11**: Shared SVD LSQ & LSMC Engine (`pricer/lsq.rs`, `pricer/lsmc/{engine,pricer}.rs`)
- **Feature #12**: `QeHeston`, `QeCir`, `ExactHullWhite1F` (`discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`)
- **Feature #13**: MC Engine `PathState` Reuse, `ExactMultiGbm`, `Payoff` Round-Trip, Sobol Aux RNG & Additional `mc_extended` Hotspots (`engine/{simulation,pricing}.rs`, `traits.rs`, `discretization/{exact,schwartz_smith,credit_line}.rs`, `process/local_vol.rs`, `pricer/path_dependent/pricer.rs`, `rng/philox.rs`, `payoff/*`, `greeks/*`, `simulate`)

## Hard Boundaries
- **Exclusive write ownership**: `finstack-quant/models/src/monte_carlo/**` ONLY.
- **No edits** to `benches/**`, `Cargo.toml`, `tests/**`, or outside `src/monte_carlo/**`.
- **Immutable `pre-opt` baseline**: SHA-256 `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00`. Never run `--save-baseline pre-opt`.

## Reference Artifacts
- Original Request: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/ORIGINAL_REQUEST.md`
- Project Spec: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/PROJECT.md`
- Frozen Baseline: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/TEST_READY.md`
- Survey 2: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_2/handoff.md`
- Survey 3: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_3/handoff.md`

## Team Roster (Iteration 1)
- Explorer 1 (`m1_iter1_explorer_1`, conv `6ff7b15075c6034f0a6f52f7acc9552d`): COMPLETE — Features #9 & #10
- Explorer 2 (`m1_iter1_explorer_2`, conv `6bc0df669354f7bfc063683ca272d807`): COMPLETE — Features #11 & #12
- Explorer 3 (`m1_iter1_explorer_3`, conv `611fb252505f67fa469a11f963fb6402`): COMPLETE — Feature #13
- Worker (`m1_iter1_worker`, conv `9e04db4571b3b261a5a6092219fa68f6`): IN_PROGRESS — Features #9–#13 implementation & verification
