# Progress — Survey Explorer 2 (`models` performance audit)

- Last visited: 2026-12-07T00:28:30Z
- Status: **COMPLETE** — Audit finished, 5-component report written to `handoff.md`, ready to notify parent `0a1477b8c460a3daa8a6b8c66c6174b6`.

## Completed Waves
1. Mapped `models/src/`, `models/benches/`, `INVARIANTS.md`, and `benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md`.
2. Audited MC engine (`simulation.rs`, `traits.rs`, `philox.rs`), discretizations (`exact`, `qe_heston`, `qe_common`, `qe_cir`, `exact_hw1f`, `lmm_predictor_corrector`, `rough_heston`, `rough_bergomi`, `cheyette_rough`), processes (`gbm`, `ou`, `lmm`), noise generators (`volterra`, `fbm`), payoffs (`vanilla`, `asian`), pricers (`lsq`, `basis`, `lsmc`, `european`, `path_dependent`, `sobol_bridge`).
3. Audited Fourier/COS (`fourier/{cos,law}`), Heston closed-form & CF (`closed_form/heston/*`, `volatility/heston.rs`), Rough Heston Fourier (`volatility/rough_heston.rs`), 1D/2D PDE (`pde/*`), trees (`binomial_tree`, `tree_framework`, `hull_white_tree`, `short_rate_tree`, `two_factor_rates_credit`), credit migration (`credit/migration/simulation.rs`), portfolio loss (`correlation/portfolio_loss.rs`, `student_t.rs`), liquidity (`liquidity/estimators.rs`), HW1F rates (`rates/hw1f/{mc,lsmc}.rs`).
4. Cross-checked `tests/performance/{lmm,lmm_extreme,heston_probabilities}.rs`, `pde/solver.rs` bit-pins, `trees/binomial_tree.rs` bit-pins, and `core/src/decimal.rs` (`Money::from_model_value` / `decimal_to_f64_nearest`).
5. Wrote `handoff.md` and updated `BRIEFING.md`.
