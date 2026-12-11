# BRIEFING — 2026-12-07T00:28:30Z

## Mission
Conduct a deep line-by-line performance audit of the compute-intensive numerical engines in `finstack-quant/models/src/` (MC, processes, PDE/FD, trees, Fourier, copulas, migration, liquidity, etc.) to identify concrete, high-impact optimization opportunities with exact file/line evidence while respecting determinism and numerical invariants.

## 🔒 My Identity
- Archetype: Explorer (Survey Explorer 2)
- Roles: Read-only performance auditor & synthesizer
- Working directory: `/home/antigravity/jeickmeier/finstack-quant`
- State folder: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_2`
- Original parent: `0a1477b8c460a3daa8a6b8c66c6174b6`
- Milestone: Survey / Performance Audit of `finstack-quant/models/src/`

## 🔒 Key Constraints
- Read-only investigation — do NOT edit any source code or benchmark files
- Write files ONLY in state folder `.agents/teamwork/teamwork_preview_explorer_survey_2/`
- Maintain `progress.md` and write complete 5-component report to `handoff.md`
- Explicitly document candidate optimizations that would BREAK determinism, invariants, or API contracts
- Send completion message to `0a1477b8c460a3daa8a6b8c66c6174b6` referencing `handoff.md`

## Current Parent
- Conversation ID: `0a1477b8c460a3daa8a6b8c66c6174b6`
- Updated: 2026-12-07T00:28:30Z

## Investigation State
- **Explored paths**:
  - `benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md`, `INVARIANTS.md`, `models/benches/*`
  - `models/src/monte_carlo/` (`engine/simulation.rs`, `traits.rs`, `rng/{philox,volterra,fbm}.rs`, `discretization/{exact,qe_heston,qe_common,qe_cir,exact_hw1f,lmm_predictor_corrector,rough_heston,rough_bergomi,cheyette_rough}.rs`, `process/{gbm,ou,lmm}.rs`, `payoff/{vanilla,asian}.rs`, `pricer/{lsq,basis,european,lsmc/{engine,pricer},path_dependent/{pricer,sobol_bridge}}.rs`)
  - `models/src/fourier/{cos,law}.rs`, `models/src/closed_form/heston/{fourier_prices,strip_pricer,params}.rs`, `models/src/volatility/{heston,rough_heston,sabr/calibration/fit}.rs`
  - `models/src/pde/{solver,stepper,operator,operator2d,adi,exercise,solver2d}.rs`
  - `models/src/trees/{binomial_tree,tree_framework,hull_white_tree,short_rate_tree/tree,two_factor_rates_credit/{tree,pricing,calibration}}.rs`
  - `models/src/credit/migration/simulation.rs`, `models/src/correlation/{portfolio_loss,copula/student_t}.rs`, `models/src/liquidity/estimators.rs`, `models/src/rates/hw1f/{mc,lsmc}.rs`
  - `models/tests/performance/{lmm,lmm_extreme,heston_probabilities}.rs`, `core/src/{decimal.rs,money/types.rs,math/random/pcg.rs,math/stats/quantile.rs}`
- **Key findings**: 18 ranked, evidence-backed opportunities across Tier 1 (8), Tier 2 (6), Tier 3 (4) documented in `handoff.md`, plus explicit guardrails for bit-pins and prior rejected I5/closed I4 & I6.
- **Unexplored areas**: Runtime profiling (`perf`/Criterion), line-by-line audit of `sabr/calibration/calibrator.rs`, `local_vol_calibration.rs`, `svi.rs`, `credit/merton/*` (noted in Caveats).

## Key Decisions Made
- Checked `benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md` and `tests/performance/{lmm_extreme,heston_probabilities}.rs` so proposals respect all frozen pins and solve the exact overflow failure that rejected I5.
- Verified `Money::from_model_value` + `decimal_to_f64_nearest` in `core/src/decimal.rs` to prove double float↔ASCII round-trip on every ITM MC path.

## Artifact Index
- `.agents/teamwork/teamwork_preview_explorer_survey_2/DISPATCH.md` — Dispatch log
- `.agents/teamwork/teamwork_preview_explorer_survey_2/BRIEFING.md` — Working memory
- `.agents/teamwork/teamwork_preview_explorer_survey_2/progress.md` — Heartbeat log
- `.agents/teamwork/teamwork_preview_explorer_survey_2/handoff.md` — Final 5-component performance audit report
