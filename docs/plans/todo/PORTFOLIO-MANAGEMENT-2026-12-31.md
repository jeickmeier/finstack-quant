# Institutional, active and quantitative portfolio management roadmap

31 December 2026 · **Proposed** · Implementation and qualification open ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)

Synthesizes the remaining quantitative gaps from five reference texts across
`portfolio`, `factor`, `econ`, `features`, `analytics`, `core`, and the Python
and WASM bindings:

- Richard C. Grinold & Ronald N. Kahn, *Active Portfolio Management: A
  Quantitative Approach for Producing Superior Returns and Controlling Risk*
  (2nd ed., McGraw-Hill, 2000)
- Giuseppe A. Paleologo, *Advanced Portfolio Management: A Quant's Guide for
  Fundamental Investors* (Wiley, 2021)
- Michael Isichenko, *Quantitative Portfolio Management: The Art and Science
  of Statistical Arbitrage* (Wiley, 2021)
- David F. Swensen, *Pioneering Portfolio Management: An Unconventional Approach
  to Institutional Investment* (Fully Revised & Updated, Free Press, 2009)
- Redouane Elkamhi & Jacky S. H. Lee, *Total Portfolio Management: An
  Introduction to Institutional Investing and Asset Allocation* (Springer /
  Palgrave Macmillan)

| Phase | Specification and implementation plan | Owning crates | Books covered | First deliverable |
| --- | --- | --- | --- | --- |
| Phase 1 | [Convex QP/SOCP optimization, trading costs and hedging](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md) | `portfolio` | Grinold–Kahn (Ch. 2, 7, 14–16), Isichenko (Ch. 5–6), Paleologo (Ch. 6–7), Lee–Elkamhi (Ch. 6–7) | `clarabel`-backed factor-model `optimize_quadratic` |
| Phase 2 | [Factor risk model estimation, alpha engineering and PM risk controls](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md) | `factor`, `features`, `econ`, `portfolio` | Paleologo (Ch. 4–6, 9–10), Isichenko (Ch. 2–4), Grinold–Kahn (Ch. 3, 10–13) | Cross-sectional (Barra-style) `estimate_cross_sectional_model` |
| Phase 3 | [Dynamic strategy simulation, capacity and PM skill attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md) | `portfolio` | Isichenko (Ch. 7), Paleologo (Ch. 8), Grinold–Kahn (Ch. 15, 17) | Multi-period net-of-cost `simulate_strategy` |
| Phase 4 | [Total Portfolio Approach (TPA), endowment modeling and balance-sheet risk](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md) | `econ`, `portfolio` | Swensen (Ch. 3, 5–8), Lee–Elkamhi (Ch. 1–2, 6–7, 11) | `unsmooth_returns`, `pace_commitments`, `surplus_optimize` |

All new names, defaults, tolerances and policies below are proposals. Existing
[financial decisions](../../decisions/financial/README.md) retain their
status until updated through review. Approval, implementation and independent
qualification are separate milestones; track delivery outside these dated
plans.

## Relationship to existing roadmaps

The [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) puts `PM1.1`
and `PM1.2` in Wave 2. Agree on cost units, execution timing and financing
with `BT0`. Release the constrained solver before its consumers
`PM1.2–PM1.4`, `PM3.1`, `PM4.4`, boxed `PM4.6`, `BT2` and `PC-G5.5`. Wave 3
covers `PM1.3–PM1.4` and Phase 2, with `PC-G5.1` and `PM2.1` before `PM2.2`
and M3.6 before `PM2.5`. Wave 4 covers Phases 3 and 4. Deliver simulation before capacity, attribution and dynamic rebalancing, and
pacing before liquidity stress and dynamic rebalancing.

These four phases complement — and do not duplicate — the
[practitioner credit roadmap (Group 5)](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
and the
[Mauboussin roadmap (Phase 3)](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md). Shared
extension points align as follows:

| Companion roadmap slice | Companion slice here | Relationship |
| --- | --- | --- |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) (`G5.1`) | `PM2.2` | `G5.1` adds Marcenko–Pastur `denoise_covariance` / `detone_covariance` and `HRP`/`HERC`. `PM2.2` reuses MP denoising for statistical PCA factor-count selection and covariance cleaning. |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) (`G5.3`) | `PM1.1`, `PM2.3` | `G5.3` adds `fundamental_law_diagnostics` (TC, Effective Breadth, implied alphas, Active Share), `black_litterman` and `entropy_pooling`. `PM1.1` provides the factor-model QP/SOCP engine that consumes BL/EP expected returns; `PM2.3` adds score-to-alpha conversion and multi-horizon IC decay. |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) (`G5.4`) | `PM4.4`, `PM4.7` | `G5.4` adds `cma_expected_returns` and `macro_quadrant_attribution`. `PM4.4` and `PM4.7` consume CMA inputs for surplus/TPA optimization and macro-factor rebalancing analysis. |
| [`PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) (`G5.5`) | `PM1.1` | `G5.5` adds `portfolio::fractional_kelly` as its own entry point, because its weights need not sum to one. Its box- and leverage-constrained QP reuses the `clarabel` solver kernel introduced in `PM1.1`. |
| [`MAUBOUSSIN-2026-12-30-PHASE3-ECON.md`](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md) (`M3.6`) | `PM2.5` | `M3.6` adds historical panel `drawdown_base_rates`; `PM2.5` adds stop-loss/de-risking ladder policy evaluation and sustainable leverage sizing under drawdown ceilings. |
| [Backtesting](BACKTESTING-ENGINE-2026-12-31.md) (`BT0–BT3`) | `PM1.1–PM1.2`, `PM3.1–PM3.3` | BT0 defines eligible events and shared execution assumptions. BT2 reuses the optimizers. PM3.1 uses return panels. PM3.2 needs replay and liquidity inputs, and PM3.3 needs holdings, factor histories and counterfactual weights. |

## Architectural boundaries and existing launchpads

Follow the [crate map](../../../ARCHITECTURE.md) and its dependency direction.
**No new crates are required** — every slice extends an existing crate without
introducing dependency cycles.

### Conic solver dependency note

`clarabel = "0.11"` is **already vetted in the workspace** (used by
[`curve_fit/Cargo.toml`](../../../finstack-quant/curve_fit/Cargo.toml) and
[`econ/Cargo.toml`](../../../finstack-quant/econ/Cargo.toml), with transitive
version policy already documented in [`deny.toml`](../../../deny.toml)). It is
pure Rust, WASM-compatible, Apache-2.0, and handles LP, QP, SOCP, and 3D power
cones (for $|\Delta h|^{1+\delta}$ market impact) in a single interior-point
engine. Adding `clarabel = "0.11"` to
[`portfolio/Cargo.toml`](../../../finstack-quant/portfolio/Cargo.toml) adds zero
new transitive dependencies to `Cargo.lock` while preserving
`#![forbid(unsafe_code)]` across workspace crates. The existing `good_lp` /
`microlp` LP engine remains in place for pure linear problems.

### Existing launchpads

- `core` owns Ledoit–Wolf shrinkage in
  [`linalg/shrinkage.rs`](../../../finstack-quant/core/src/math/linalg/shrinkage.rs),
  nearest-correlation projection in
  [`linalg/nearest_correlation.rs`](../../../finstack-quant/core/src/math/linalg/nearest_correlation.rs)
  and shared PCA centering/contrast utilities in
  [`stats/pca.rs`](../../../finstack-quant/core/src/math/stats/pca.rs).
- `econ` owns point-in-time signal evaluation in
  [`signal_evaluation.rs`](../../../finstack-quant/econ/src/signal_evaluation.rs),
  `signal_study` / `fama_macbeth` in
  [`signals/study.rs`](../../../finstack-quant/econ/src/signals/study.rs),
  forecast combination in
  [`forecast/combination.rs`](../../../finstack-quant/econ/src/forecast/combination.rs),
  PCA in [`series/pca.rs`](../../../finstack-quant/econ/src/series/pca.rs),
  static/dynamic factor models in
  [`factor_models/mod.rs`](../../../finstack-quant/econ/src/factor_models/mod.rs)
  and regime models in
  [`regimes/mod.rs`](../../../finstack-quant/econ/src/regimes/mod.rs).
  `PM2.3`, `PM2.4` and `PM4.1` add `econ` methods. Each follows the
  [econ validation rules](ECON-2026-12-31-VALIDATION.md#rules): it names an R or
  Python reference before coding, or the published example that rule 5 allows.
- `features` owns `combine_columns`, `neutralize`, `risk_scaled_weights` and
  `rolling_regression` in
  [`multi.rs`](../../../finstack-quant/features/src/multi.rs).
- `factor` owns generic factor primitives and `FactorCovarianceMatrix` in
  [`lib.rs`](../../../finstack-quant/factor/src/lib.rs), Euler risk
  decomposition in [`risk/mod.rs`](../../../finstack-quant/factor/src/risk/mod.rs),
  residual overlays in
  [`risk/residual.rs`](../../../finstack-quant/factor/src/risk/residual.rs),
  stress attribution in
  [`risk/stress.rs`](../../../finstack-quant/factor/src/risk/stress.rs) and the
  hierarchical credit calibrator in
  [`credit/calibration/calibrator.rs`](../../../finstack-quant/factor/src/credit/calibration/calibrator.rs).
- `models` owns `AlmgrenChrissModel`, Kyle lambda, Amihud, Roll spread,
  Bangia LVaR and `liquidation_table` in
  [`liquidity/mod.rs`](../../../finstack-quant/models/src/liquidity/mod.rs),
  [`liquidity/almgren_chriss.rs`](../../../finstack-quant/models/src/liquidity/almgren_chriss.rs)
  and [`liquidity/types.rs`](../../../finstack-quant/models/src/liquidity/types.rs).
- `valuations/equity` owns GP/LP waterfall modeling and fund metrics in
  [`private_markets_fund/mod.rs`](../../../finstack-quant/valuations/equity/src/private_markets_fund/mod.rs).
- `analytics` owns single-series `DrawdownEpisode` extraction in
  [`drawdown.rs`](../../../finstack-quant/analytics/src/drawdown.rs) and return
  analytics in [`lib.rs`](../../../finstack-quant/analytics/src/lib.rs).
- `portfolio` owns LP-only optimization in
  [`optimization/mod.rs`](../../../finstack-quant/portfolio/src/optimization/mod.rs)
  and [`optimization/lp_solver.rs`](../../../finstack-quant/portfolio/src/optimization/lp_solver.rs),
  strategy-level allocation in
  [`allocation/engine.rs`](../../../finstack-quant/portfolio/src/allocation/engine.rs),
  static historical replay in
  [`replay.rs`](../../../finstack-quant/portfolio/src/replay.rs),
  single-ticket funded credit sizing in
  [`credit_decision/mod.rs`](../../../finstack-quant/portfolio/src/credit_decision/mod.rs),
  Jeet–Partani attribution in
  [`factor_brinson.rs`](../../../finstack-quant/portfolio/src/factor_brinson.rs),
  margin aggregation in
  [`margin/mod.rs`](../../../finstack-quant/portfolio/src/margin/mod.rs) and
  TWRR/MWRR linking in
  [`performance.rs`](../../../finstack-quant/portfolio/src/performance.rs).

## Review order

Review one methodology choice at a time and record decisions in the owning
financial ADR before implementing each slice.

1. **Conic solver and factor-model QP / impact conventions.** Confirm
   `clarabel` feasibility/optimality tolerances, sparse auxiliary factor-variable
   lowering, power-cone exponent bounds ($\delta \in (0, 1]$), post-solve
   primal/dual verification, and the required weight on trading cost in the
   variance and tracking-error objectives.
2. **Cross-sectional and statistical factor risk model estimation and
   crowding.** Confirm WLS regression weights ($\sqrt{\text{mcap}}$ vs.
   equal/custom), weighted sum-to-zero industry identifiability constraints,
   Newey–West lag defaults, eigenfactor risk adjustment, and Bai–Ng / MP
   factor-count selection rules.
3. **Score-to-alpha, decay breadth and Paleologo sizing / leverage policies.**
   Confirm cross-sectional z-score-to-alpha scaling, orthogonal factor
   neutralization, AR(1) breadth decay adjustments, stop-loss ladder tie
   breaking, and Brownian vs. bootstrap drawdown ceilings.
4. **Dynamic backtest execution, financing and PM behavioral attribution.**
   Confirm point-in-time trade execution lags, spread/impact/borrow/cash
   accrual ordering, corporate-action handling, capacity-curve bracketing, and
   selection/sizing/timing baselines and the proposed contribution-weighted
   definition of slugging. Agree on the funding rule for a fully invested trade
   and the two tolerances that decide when repeated eigenvalues are an error.
5. **Institutional TPA, unsmoothing, PE pacing, spending and LCR
   conventions.** Confirm Geltner vs. GLM MA($q$) smoothing-weight constraints,
   Takahashi–Alexander bow-factor/contribution schedules, Yale hybrid spending
   floor/cap precedence, surplus-risk $L/A$ scaling, stress-horizon LCR
   haircuts, and denominator-effect rebalancing rules.
6. **Cross-language wire contracts and parity.** Approve exact Rust / Python /
   WASM triplets, single-struct parameter shapes, JSON schemas, table columns
   and [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   entries before freezing public exports.

## Shared cross-cutting contracts

- **Units and signs.** Returns, alphas, yields, spreads, volatilities and
  spending rates are simple decimals (`0.05` means 5%). Covariance entries
  match the squared units of their return/factor series. Transaction costs and
  borrow fees are decimals (`0.0010` means 10 bps); basis-point diagnostic
  columns are explicitly labeled `*_bps`. Currency conversions are explicit.
- **Missing data.** Absent or undefined observations stay unavailable
  (`Option::None` / explicit status) rather than silently becoming zero or
  `NaN`. Degenerate denominators (zero variance, zero turnover, zero gross
  Sharpe) emit `None` with explicit diagnostic metadata.
- **Determinism.** Monte Carlo and bootstrap simulations (stop-loss ladders,
  spending rules, drawdown quantiles) use explicit caller-supplied seeds and
  cross-target deterministic RNG streams. Parallel evaluation must match
  serial output.
- **Naming and parameter shape.** Rust `snake_case`, identical Python
  `snake_case`, and WASM `camelCase` triplets. Public entry points take one
  params struct when exceeding six inputs (`too_many_arguments` limit is 7).
  All inbound wire structs carry `#[serde(deny_unknown_fields)]` and
  `schemars::JsonSchema`.
- **Typed results and tabular exits.** Computation entry points return typed
  structs or wrapper objects with `to_json` / `from_json` (never raw JSON
  strings). Tabular results expose `to_table()` returning `TableEnvelope` in
  Rust and `to_arrow()`, `to_pandas()`, `to_polars()` and `to_pyarrow()` in
  Python. WASM exports use `crate::utils::to_js_value`, never raw
  `serde_wasm_bindgen::to_value`.
- **Testing policy (ADR 0039).** Tests arrange explicit inputs, call real
  production code, and assert unmodified outputs against independently derived
  fixed reference pins without duplicating pricing or optimization math inside
  assertions.

## Delivery sequence

| Slice | Scope | Depends on | Owning crate(s) | Release evidence |
| --- | --- | --- | --- | --- |
| PM1.1 | `clarabel` factor-structured QP/SOCP optimizer (`optimize_quadratic`) | Review gate 1 | `portfolio` | 2-asset factor-model QP pin, KKT feasibility checks, active-risk SOCP cap |
| PM1.2 | Power-cone TC & multi-period alpha-decay optimizer (`optimize_multi_period`) | PM1.1 | `portfolio` | Linear-TC no-trade zone pin and Gârleanu–Pedersen scalar Riccati pin |
| PM1.3 | Factor-hedging completion basket solver (`hedge_factors`) | PM1.1 | `portfolio` | Exact 2-factor identity hedge and band-constrained minimum-cost hedge |
| PM1.4 | Characteristic & factor-mimicking portfolios (`characteristic_portfolio`) | PM1.1 | `portfolio` | Closed-form diagonal variance pin and constrained orthogonal-factor check |
| PM2.1 | Cross-sectional (Barra-style) risk model calibrator (`estimate_cross_sectional_model`) | Review gate 2 | `factor` | 3-asset market + 2-industry WLS weighted-constraint exact pin |
| PM2.2 | Statistical PCA risk model & crowding diagnostics (`estimate_statistical_model`, `crowding_diagnostics`) | PM2.1, `G5.1` | `factor` | Rank-1 exact synthetic panel pin ($\lambda_1 = 14.0$, $D = 0$) |
| PM2.3 | Score-to-alpha conversion & IC decay breadth (`scores_to_alphas`, `signal_decay_study`) | Review gate 3 | `features`, `econ` | $\alpha = \text{vol} \cdot IC \cdot z$ pin and AR(1) effective-breadth pin |
| PM2.4 | Multivariate signal combining (`pls_regression`, `cca`, `combine_alpha_signals`) | Review gate 3 | `econ` | Recover synthetic latent component and MV-optimal signal weights |
| PM2.5 | Paleologo sizing, stop-loss analysis & sustainable leverage | Review gate 3, M3.6 | `portfolio` | Idiosyncratic sizing pin, probability of loss from the start, and a separate maximum-drawdown pin over a stated horizon |
| PM3.1 | Dynamic multi-period strategy simulator (`simulate_strategy`) | PM1.1, PM1.2, Review gate 4 | `portfolio` | 1-period net-of-cost TWRR and implementation shortfall closure pin |
| PM3.2 | Strategy capacity curve sweep (`capacity_curve`) | PM3.1 | `portfolio` | Square-root impact half-Sharpe and breakeven AUM pins |
| PM3.3 | PM skill attribution & Effective Number of Bets (`attribute_pm_skill`, `effective_number_of_bets`) | PM3.1, Review gate 4 | `portfolio` | Zero-residual selection/sizing/timing closure, hit/slugging and ENB pins |
| PM4.1 | Illiquid/appraisal return unsmoothing (`unsmooth_returns`) | Review gate 5 | `econ` | Geltner AR(1) recovery and $\sqrt{3}$ volatility-inflation pins |
| PM4.2 | PE commitment pacing & J-curve engine (`pace_commitments`) | Review gate 5 | `portfolio` | Takahashi–Alexander Year-1 call/unfunded/distribution/NAV pin |
| PM4.3 | Endowment spending rules & corpus simulation (`simulate_spending`) | Review gate 5 | `portfolio` | Yale hybrid Year-1 spending pin and seeded real-corpus quantiles |
| PM4.4 | Surplus/ALM optimization & TPA capital competition (`surplus_optimize`, `tpa_evaluate_allocation`) | PM1.1, Review gate 5 | `portfolio` | Surplus variance/vol pin and reference-portfolio active-risk decomposition |
| PM4.5 | Whole-balance-sheet liquidity & collateral stress (`balance_sheet_liquidity`) | PM4.2, Review gate 5 | `portfolio` | Stressed LCR and surplus-headroom pin integrating `margin` + haircuts |
| PM4.6 | FX overlay & optimal currency hedge ratio (`fx_hedge_ratio`) | PM1.1 (boxed mode), Review gate 5 | `portfolio` | Single-currency MV hedge ratio pin ($h_{\text{MV}}^* = 0.550000$) |
| PM4.7 | Dynamic rebalancing engine & denominator effect (`simulate_rebalancing`) | PM3.1, PM4.2, PM4.4, Review gate 5 | `portfolio` | Corridor trigger, illiquid lockup drift and bonus-vs-cost attribution |
