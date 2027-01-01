# Consolidated practitioner and credit-methodology roadmap

30 December 2026 · **Proposed** · Implementation and qualification open ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)

| Group | Specification and implementation plan | Owning crates | Sources synthesized | First deliverable |
| --- | --- | --- | --- | --- |
| Group 1 | [Fundamental valuation, accounting reformulation and forensic quality](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md) | `statements`, `statements-analytics`, `valuations/equity`, `models` | Damodaran, Penman, Beneish, Montier, Piotroski, Sloan, Novy-Marx, Greenwald | Bottom-up beta, synthetic cost of debt, implied ERP and CRP |
| Group 2 | [Generalized credit scorecard engine and multi-stage pipelines](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md) | `core`, `statements`, `statements-analytics` | Corporate, bank and reinsurer rating-methodology archetypes | Piecewise-linear band interpolation and open-ended outer clamps |
| Group 3 | [Credit support, instrument notching and distressed restructuring](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) | `models`, `statements-analytics` | JDA, LGF, LGD notching, Moyer, Altman, Marks, catastrophe AEP | Closed-form JDA probabilistic support uplift calculator |
| Group 4 | [Structured-credit rating grid and CRE/CMBS proceeds sizing](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md) | `valuations/structured-credit`, `statements-analytics`, `models` | CLO/CBO/RRL and CMBS SASB/large-loan methodology archetypes | Risk-weighted log-HHI diversity and rating-target multipliers |
| Group 5 | [Systematic research, active portfolio construction and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) | `core`, `econ`, `features`, `portfolio`, `analytics`, `valuations/equity` | López de Prado, Grinold–Kahn, Black–Litterman, Meucci, Ilmanen, Dalio, Thorp, Taleb, Sinclair | Marcenko–Pastur covariance denoising and HRP/HERC |
| Group 6 | [Leveraged credit, covenant capacity, Chapter 11 and cycle econometrics](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md) | `statements`, `statements-analytics`, `econ` | Gatto (2023) — *The Credit Investor's Handbook* | `StatementBorrowingBaseSpec` on `RevolverLiquiditySpec` |

All new names, defaults, tolerances and policies below are proposals. Existing
[financial decisions](../../decisions/financial/README.md) retain their
status until updated through review. Approval, implementation and independent
qualification are separate milestones; track delivery outside these dated
plans.

## Relationship to the Mauboussin roadmap

These six specifications complement — and do not duplicate — the
[Mauboussin roadmap](MAUBOUSSIN-2026-12-30.md). Shared extension points align
as follows:

| Mauboussin slice | Companion slice here | Relationship |
| --- | --- | --- |
| `M1.1` `DcfOptions::dilution_securities` | `G1.2` `OptionValueDilution` | Alternative fair-value SBC deduction alongside treasury-stock dilution |
| `M1.2` `expectations_decomposition` | `G1.4` `epv_reproduction_check` | Pairs SSV/PVGO with Greenwald's reproduction-value three-way check |
| `M2.1` `corporate.json` and `fin.*` metrics | `G1.3`, `G1.4`, `G1.5`, `C1.3` | Adds Penman, Sloan, Novy-Marx and corporate-credit `fin.*` ratios (`C1.3` reuses `M2.1`'s `maintenance_capex`, `growth_capex`, `stock_based_compensation` and `lease_liabilities`) |
| `M3.4` `market_concentration` (HHI) | `G4.1` and `G4.5` | Shares HHI conventions with log-HHI diversity and CMBS inverse-HHI |
| `M3.4` `power_law` (CSN tail fitting) | `G5.5` `pot_gpd_fit` | Pairs continuous Pareto power-law MLE with Peaks-Over-Threshold GPD EVT |

The [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md#practitioner-credit-batches)
puts C1.2 in Wave 1, then G5.1, C1.3 with G1.5, and G2.1–G2.2 in Wave 2. The
rest follow in Waves 3 and 4. G2.4, G2.5, G3.1, G3.2, G4.3, G5.2 and C5.4 are
deferred until a caller asks. Gate numbers identify the owning decisions.
Review them in delivery order.

- [STRUCTURED-CREDIT-DESK-2026-12-30.md](STRUCTURED-CREDIT-DESK-2026-12-30.md):
  coordinate `G4.1` with `S0.3` and `S3.2` (`pool/analytics.rs`), `G4.2` with `S4.2`
  (`metrics/scenario.rs`), `G4.3` as an optional input to `S3.2`/`S4.1`, and
  `G4.4`–`G4.5` with `S3.3` (CMBS and shared `RealEstatePropertyType`).
- [PORTFOLIO-MANAGEMENT-2026-12-31.md](PORTFOLIO-MANAGEMENT-2026-12-31.md):
  `G5.1` unblocks `PM2.2`, while `PM1.1` unblocks `G5.5` (`fractional_kelly`).
- `core` and `econ` each stay [one](CORE-CRATE-SPLIT-2026-12-31.md)
  [crate](ECON-CRATE-SPLIT-2026-12-31.md). `G5.1` extends Core math. `G5.2`,
  `G5.4`, `G5.5` and `C5` extend `econ`.
- [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md): every new
  `econ` method names an R or Python reference before coding and ships its own
  comparison and decision record.

## Strict non-proprietary methodology policy

Per
[credit scorecards ADR 14](../../decisions/financial/statements-analytics-valuation/14-credit-scorecards.md)
and [`rating_scales.rs`](../../../finstack-quant/core/src/rating_scales.rs),
Finstack ships **zero** proprietary rating-agency grids, thresholds, rating
multipliers, idealized default/loss tables, LTV schedules or methodology prose.
Every credit-rating, synthetic-rating, JDA, LGF, CLO and CMBS specification
builds strictly **generic, caller-configured methodology engines**. Worked
reference pins use clearly labeled synthetic illustrative tables prepared
outside test execution.

## Architectural boundaries and existing launchpads

Follow the [crate map](../../../ARCHITECTURE.md) and its dependency direction.
Extend existing crates rather than introducing parallel calculators or
cross-layer shortcuts.

- `core` owns caller-supplied `ScorecardScale` and `RatingScaleRegistry` in
  [`rating_scales.rs`](../../../finstack-quant/core/src/rating_scales.rs) and
  `ledoit_wolf_shrinkage` in
  [`linalg/shrinkage.rs`](../../../finstack-quant/core/src/math/linalg/shrinkage.rs).
- `statements` owns
  [`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json),
  bundled `fin.*` metrics
  ([`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json),
  [`fin_leverage.json`](../../../finstack-quant/statements/data/metrics/fin_leverage.json),
  [`fin_returns.json`](../../../finstack-quant/statements/data/metrics/fin_returns.json)),
  single-target bridges in
  [`adjustments/types.rs`](../../../finstack-quant/statements/src/adjustments/types.rs)
  and [`adjustments/`](../../../finstack-quant/statements/src/adjustments/),
  capital-structure waterfall, refinancing and maintenance covenants in
  [`waterfall_spec.rs`](../../../finstack-quant/statements/src/capital_structure/waterfall_spec.rs),
  [`refinancing.rs`](../../../finstack-quant/statements/src/capital_structure/refinancing.rs)
  and
  [`covenants.rs`](../../../finstack-quant/statements/src/capital_structure/covenants.rs),
  and DSL conditionals/windows (`if`, `coalesce`, `ttm`, `rolling_*`) in
  [`dsl/mod.rs`](../../../finstack-quant/statements/src/dsl/mod.rs).
- `covenants` owns `CovenantScope`, `CovenantType::Basket` and
  `SpringingCondition` in
  [`engine/types.rs`](../../../finstack-quant/covenants/src/engine/types.rs).
- `statements-analytics` owns WACC and corporate DCF in
  [`wacc.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/wacc.rs),
  [`types.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/types.rs)
  and
  [`dcf.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/dcf.rs);
  recovery waterfalls (already computing `is_fulcrum`, `fulcrum_tranche_ids`,
  `attachment_multiple`, `detachment_multiple`, `implied_creation_multiple`
  and `structure: Option<RecoveryStructure>`) in
  [`recovery_waterfall.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/recovery_waterfall.rs);
  statement statistical scoring in
  [`scoring_bridge.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/scoring_bridge.rs);
  scorecards in
  [`scorecards/template.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/template.rs),
  [`scorecards/extension.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/extension.rs)
  and
  [`scorecards/report.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/report.rs);
  and gross-lease NOI/NCF builders in
  [`templates/real_estate/mod.rs`](../../../finstack-quant/statements-analytics/src/templates/real_estate/mod.rs);
  and LBO funding and exit bridges in
  [`lbo.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/lbo.rs).
- `models` owns Altman/Zmijewski/Ohlson scoring in
  [`credit/scoring/mod.rs`](../../../finstack-quant/models/src/credit/scoring/mod.rs),
  multi-entity recovery in
  [`entity_recovery.rs`](../../../finstack-quant/models/src/credit/entity_recovery.rs),
  LME recovery (`DropDown`, `Uptier`, `NewDebt`, `DoubleDip`) in
  [`lme_recovery.rs`](../../../finstack-quant/models/src/credit/lme_recovery.rs),
  exchange-offer economics in
  [`liability_management.rs`](../../../finstack-quant/models/src/credit/liability_management.rs),
  `RatingFactorTable` in
  [`rating_factors.rs`](../../../finstack-quant/models/src/credit/rating_factors.rs),
  `MasterScale` in
  [`pd/master_scale.rs`](../../../finstack-quant/models/src/credit/pd/master_scale.rs)
  and LGD primitives in
  [`credit/lgd/mod.rs`](../../../finstack-quant/models/src/credit/lgd/mod.rs).
- `valuations/equity` owns standalone DCF in
  [`dcf_equity/types.rs`](../../../finstack-quant/valuations/equity/src/dcf_equity/types.rs)
  and `RealEstatePropertyType` / `RealEstateAsset` in
  [`real_estate/types.rs`](../../../finstack-quant/valuations/equity/src/real_estate/types.rs).
- `valuations/structured-credit` owns single-level inverse-HHI
  `AssetPool::diversity_score` in
  [`pool/analytics.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/analytics.rs),
  `pool_report` in
  [`pool_report.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool_report.rs),
  `tranche_scenario_table` in
  [`metrics/scenario.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/scenario.rs)
  and CMBS loan mechanics in
  [`types/cmbs.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/cmbs.rs).
- `econ` owns purged/embargoed `folds` in
  [`regularization.rs`](../../../finstack-quant/econ/src/regularization.rs),
  `deflated_sharpe` / `reality_check` / `spa_test` in
  [`selection.rs`](../../../finstack-quant/econ/src/selection.rs),
  marginal distribution fitting in
  [`fit/distribution.rs`](../../../finstack-quant/econ/src/fit/distribution.rs),
  `signal_study` / `fama_macbeth` in
  [`signals/study.rs`](../../../finstack-quant/econ/src/signals/study.rs),
  censored/count/Heckman models in
  [`limited/mod.rs`](../../../finstack-quant/econ/src/limited/mod.rs),
  trend/cycle filters in
  [`filters.rs`](../../../finstack-quant/econ/src/filters.rs),
  two-state regime switching in
  [`switching/regime.rs`](../../../finstack-quant/econ/src/switching/regime.rs),
  $K$-state Markov switching in
  [`markov/mod.rs`](../../../finstack-quant/econ/src/markov/mod.rs),
  and regime models in [`regimes/mod.rs`](../../../finstack-quant/econ/src/regimes/mod.rs).
- `features` owns cross-sectional and time-series labeling/transform pipelines
  in [`features/src/lib.rs`](../../../finstack-quant/features/src/lib.rs).
- `portfolio` owns allocation schemes in
  [`allocation/engine.rs`](../../../finstack-quant/portfolio/src/allocation/engine.rs),
  optimization specs in
  [`optimization/spec.rs`](../../../finstack-quant/portfolio/src/optimization/spec.rs)
  and Carino/Brinson attribution in
  [`brinson.rs`](../../../finstack-quant/portfolio/src/brinson.rs).
- `analytics` owns scalar `kelly_risk_fraction` in
  [`aggregation.rs`](../../../finstack-quant/analytics/src/aggregation.rs) and
  return-based tail risk in
  [`risk_metrics/tail_risk.rs`](../../../finstack-quant/analytics/src/risk_metrics/tail_risk.rs).

## Review order

Review one methodology choice at a time and record decisions in the owning
financial ADR before implementing each slice.

1. **Cost of capital, Penman clean surplus and forensic conventions.** Confirm
   Hamada vs. debt-beta relevering, option-value SBC vs. treasury-stock
   mutual exclusivity, Penman reformulation signs, Beneish/Piotroski/Montier
   period-window rules and multi-statement adjustment pack atomicity.
2. **Non-proprietary scorecard policy, interpolation and DAG semantics.** Confirm
   mapping of continuous interpolation onto `ScorecardScale` intervals, DSL
   override predicate typing, within-group vs. global redistribution, and DAG
   rounding/weak-link/asymmetric-overlay ordering.
3. **JDA/LGF support, notching and post-reorg dilution rules.** Confirm
   PD calibration and horizon, geometric-mean threshold ties, LGF perimeter runoff conventions, corporate
   LGD recovery-band notching, and rights-offering/backstop/MIP dilution order.
4. **Structured-credit EL/TL and CMBS proceeds-sizing contracts.** Confirm
   log-HHI floor/ceiling clamping, WAL interpolation for idealized loss
   surfaces, deterministic stress-pool solver tie-breaking, floating-rate
   DSCR caps and concave pooling CE interpolation.
5. **Denoising, CPCV/PBO, posterior views and EVT conventions.** Confirm MP
   eigenvalue replacement vs. shrinkage, HRP/HERC linkage options, CPCV path
   reconstruction, Idzorek vs. He–Litterman view variance, Entropy Pooling
   dual tolerances, constrained Kelly objective and shrinkage and GPD threshold diagnostics.
6. **Leveraged credit, incurrence covenants, Chapter 11 and cycle
   econometrics (`C1`–`C5`).** Confirm ABL overadvance-cure priority and
   multi-tranche refinancing allocation/fee ordering (`corporate.json` alias
   uniqueness with `M2.1`), gross vs. net cash offsets and DAG-validated basket
   stacking, liquidation line hierarchy / DIP roll-up deduplication / § 506(b)
   collateral-cushion cap / ACT/365F XIRR, pro-forma EBITDA/synergy caps and
   minimum-cash breach semantics, and fractional/ZOIB convergence,
   Harding–Pagan phase defaults, the basket draw order, who pays accrued
   interest in a refinancing, and the Frye–Jacobs correlation input.
7. **Cross-language wire contracts and parity.** Approve exact Rust / Python /
   WASM triplets, single-struct parameter shapes, JSON schemas, table columns
   and [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   entries before freezing public exports.

## Shared cross-cutting contracts

- **Units and signs.** Rates, yields, WACC, ROIC, CRP, ERP, margins, PDs,
  LGDs, haircuts and loss severities are decimals (`0.10` = 10%). Multiples,
  turns, HHI scores and counts are unitless scalars. Monetary values use exact
  `Money` under the
  [money policy](../../decisions/financial/core-conventions/012-money-decimal-precision.md).
  Currencies are always explicit; never silently default to USD.
- **Missing data.** Absent or undefined observations remain unavailable with an
  explicit status and reason. Never substitute zero or `NaN` for missing cells,
  incomplete trailing windows or out-of-domain ratios (scorecard overrides
  handle sign-flip rules explicitly without falsifying `value`).
- **Caller-supplied methodology tables.** Every agency-style grid, scale,
  multiplier surface, default-timing vector, LTV matrix and synthetic rating
  table is validated strictly at construction and deserialization with zero
  embedded proprietary fallbacks.
- **Point-in-time provenance.** Statement valuations, scorecards, stress
  deltas, CPCV folds, PBO trials, meta-labels and macro-quadrant attributions
  enforce explicit `as_of` / cutoff provenance following the
  [dated replay convention](../../decisions/financial/econ/23-forecast-replay.md).
- **Naming and parameter shape.** Rust `snake_case`, identical Python
  `snake_case` and WASM `camelCase` triplets. Entry points with more than six
  inputs take one params struct (respecting the `too_many_arguments` limit of
  7). All inbound wire structs carry `#[serde(deny_unknown_fields)]` and
  `schemars::JsonSchema`.
- **Typed results and tabular exits.** Computation entry points return typed
  structs or handles, never raw JSON strings (except paired `_json` twins).
  Tabular outputs expose `to_table()` returning `TableEnvelope` in Rust and
  `to_arrow()`, `to_pandas()`, `to_polars()` and `to_pyarrow()` in Python. WASM
  uses `crate::utils::to_js_value`, never raw `serde_wasm_bindgen::to_value`.
- **No backward-compatibility layers.** Remove obsolete internal paths when
  replacing them rather than carrying compatibility shims or silent fallbacks.

## Delivery sequence

Start with these, in order: `C1.2`, `G5.1`, `C1.3` with `G1.5`, then `G2.1` and
`G2.2`. Rows marked *(deferred)* wait until a caller asks for them. They keep
their specifications but should not be reviewed or built yet. The other rows
follow in the [roadmap's order](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md#practitioner-credit-batches).

| Slice | Scope | Depends on | Owning crate(s) | Release evidence |
| --- | --- | --- | --- | --- |
| G1.1 | `unlever_beta`, `relever_beta`, `synthetic_cost_of_debt`, `implied_erp`, `country_risk_premium` | Review gate 1 | `statements-analytics` | Hamada, CRP and Gordon implied-ERP pins |
| G1.2 | `distress_adjusted_dcf`, `OptionValueDilution`, `sotp_valuation` | G1.1, `M1.1` | `valuations/equity`, `statements-analytics` | Blended distress EV, fair-value SBC and SOTP bridge pins |
| G1.3 | Penman reformulation `fin.*` metrics, `residual_income_valuation`, `abnormal_earnings_growth_valuation`, `reverse_residual_income` | Review gate 1, `M2.1` | `statements`, `statements-analytics` | Exact `ROE = RNOA + FLEV(RNOA - NBC)`, EBO and AEG pins |
| G1.4 | Beneish M, Montier C, Piotroski F, Sloan accruals, Novy-Marx gross profitability, `epv_reproduction_check` | Review gate 1, `M2.1` | `models`, `statements`, `statements-analytics` | Exact M8/M5, F-score, accruals and Greenwald EPV pins |
| G1.5 | `StatementAdjustmentPack` (leases, pensions, hybrids, CSM, proportional JV) and corporate credit `fin.*` ratios | Review gate 1, `M2.1` | `statements` | Multi-statement bridge reconciliation and `rcf_*`/`rota` pins |
| G2.1 | `BandMode::LinearInterpolated`, open-ended outer bounds and extreme clamps on `FactorScoring::Metric` | Review gate 2 | `statements-analytics` | Exact midpoint/boundary/clamp interpolation pins |
| G2.2 | `FactorOverride` conditional/sign-flip rules and `MissingWeightPolicy::{WithinGroup, Global}` | G2.1 | `statements-analytics` | Raw `value` preservation and within-group vs. global pins |
| G2.3 | Template `variants`, `RatingConstraint::{Ceiling, Floor}`, indicative ranges, `execute_periods`, `scorecard_stress_delta` | G2.2 | `statements-analytics` | Variant routing, ceiling cap and stress-delta notch pins |
| G2.4 *(deferred)* | Composable multi-stage DAG `ScorecardPipeline` (exposure-weighted, matrix, asymmetric overlay, weak-link cap) | G2.3 | `statements-analytics` | Topological multi-stage bank/insurer synthetic DAG pin |
| G2.5 *(deferred)* | Opt-in `banking.json` and `insurance.json` statement taxonomies | G2.4 | `statements` | Schema/identity checks and non-overlap with `corporate.json` |
| G3.1 *(deferred)* | `models::credit::jda` probabilistic support uplift and sequential chaining | Review gate 3 | `models` | Exact `P(L∩H)`, `supported_pd` and geometric-mean notch pins |
| G3.2 *(deferred)* | `models::credit::lgf` liability-waterfall notching, regime blends and hybrid triggers | G3.1 | `models` | Runoff perimeter, 2D table and `de jure`/`de facto` blend pins |
| G3.3 | `scorecard_instrument_notching` bridge from `ScorecardReport` and `RecoveryWaterfallReport` | G2.3 | `statements-analytics` | Tranche recovery-band offset and cap pins |
| G3.4 | `reorg_plan` (post-reorg equity, rights offering, backstop, MIP) and `recovery_waterfall_with_lme` | Review gate 3 | `statements-analytics`, `models` | Exact dilution ownership shares and post-LME delta pins |
| G3.5 | `credit_cycle_diagnostics` (distressed ratio, OAS decomposition) and `aggregate_exceedance_curve` | Review gate 3 | `models`, `statements-analytics` | Exact EDL/LRP split and discrete AEP convolution pins |
| G4.1 | `risk_weighted_diversity` (log-HHI `pDiv`/`sDiv`, effective tenor, rating multipliers) | Review gate 4 (coordinate with `S0.3`, `M3.4`) | `valuations/structured-credit` | Exact log-HHI, tenor and multiplier haircut pins |
| G4.2 | `tranche_rating_scenario_grid` (timing × rate vectors, EL vs. TL, EL cushion) | G4.1 and `SC-S4.2` | `valuations/structured-credit` | Exact mean/worst EL, WAL-interpolated TL and passing grade |
| G4.3 *(deferred)* | `synthesize_stress_pool` deterministic covenant-compliant worst-case pool builder | G4.1 | `valuations/structured-credit` | All covenant constraints satisfied and reproducible output |
| G4.4 | `add_cre_underwriting_metrics` / `cre_underwriting_summary` (UW NCF, value, LTV, DY, Term/Maturity DSCR) | Review gate 4, ST-R1 for templates | `statements-analytics` | Exact direct-cap, floating-cap Term DSCR and balloon DSCR |
| G4.5 | `cmbs_proceeds_sizing` (LTV grid, adjustments, DSCR curtailment, pooling CE credit) | G4.4 (coordinate with `S3.3`) | `valuations/structured-credit` | SASB adjustment stack and 2-loan pooling CE pins |
| G5.1 | `denoise_covariance`, `detone_covariance` and `AllocationScheme::{HierarchicalRiskParity, HierarchicalEqualRiskContribution}` | Review gate 5 | `core`, `portfolio` | MP upper-edge pin, trace preservation and 3-asset HRP pin |
| G5.2 *(deferred)* | `cpcv_folds`, `probability_of_backtest_overfitting`, `triple_barrier_labels`, `meta_label` | Review gate 5 | `econ`, `features` | `C(6,2)=15` splits / 5 paths, PBO logit and barrier tie pins |
| G5.3 | `fundamental_law_diagnostics`, `black_litterman`, `entropy_pooling` | Review gate 5 | `portfolio` | Active Share, 1D closed-form BL and 2-state EP pins |
| G5.4 | `cma_expected_returns` and `macro_quadrant_attribution` | Review gate 5 | `portfolio`, `econ` | Exact equity/credit/rates component sums and quadrant stats |
| G5.5 | `fractional_kelly`, `pot_gpd_fit`, `evt_tail_risk` | Review gate 5, `M3.4`, `PM1.1` | `portfolio`, `econ`, `analytics` | Diagonal 2-asset Kelly and closed-form GPD VaR/ES pins |
| G5.6 | `delta_hedge_pnl_sim` and `variance_risk_premium` | Review gate 5 | `valuations/equity`, `analytics` | Seeded hedge-slippage summary and exact IV² − RV² VRP pins |
| C1.1 | `StatementBorrowingBaseSpec` + `cs.borrowing_base` / `cs.excess_availability` | Review gate 6 | `statements` | ABL pin (`USD 76.20` base, `USD 3.80` overadvance cure) |
| C1.2 | `RefinancingGroupSpec` many-to-many refinancing | Review gate 6 | `statements` | Refi pin (`USD 151.00` uses, `USD 33.40` residual 2L), with accrued interest and `new_money` cases |
| C1.3 | `corporate.json` + `fin_credit.json` credit items & metrics | Review gate 6, `M2.1` | `statements` | Alias uniqueness and `fin.cfads` / `ebitdar` pins |
| C2.1 | `covenant_capacity` (grower, ratio debt, builder, leakage DAG) | Review gate 6 | `statements-analytics` | `USD 220.00` (ratio first) and `USD 120.00` (free-and-clear first) 1L capacity and `USD 80.00` leakage pins |
| C2.2 | `test_incurrence_action` pro-forma tester | `C2.1` | `statements-analytics` | Basket draw order, pass/fail and headroom pins |
| C3.1 | `liquidation_valuation` + `ValuationInput::Liquidation` | Review gate 6 | `statements-analytics` | Liquidation pin (`USD 123.00` gross, `USD 110.00` net) |
| C3.2 | `distressed_return_analysis` (DIP, § 506(b), `G3.4` exit XIRR) | `C3.1`, `G3.4` | `statements-analytics` | MOIC `1.40x`, ACT/365F IRR `25.17%` (547d) pin |
| C4.1 | `transaction_sources_uses` + pro-forma cap table | Review gate 6 | `statements-analytics` | Refi S&U pin (`USD 214.00` balanced, `USD 0.00` gap) |
| C4.2 | `ebitda_quality_report` add-back load & persistence flags | Review gate 6 | `statements-analytics` | `25.0%` add-back load and recurring flag pin |
| C4.3 | `liquidity_runway` cash/revolver burn bridge | Review gate 6, `C1.1` (optional) | `statements-analytics` | Q3 min-cash breach, Q4 zero-liquidity pin |
| C5.1 | `fractional_response` and `beta_regression` / ZOIB | Review gate 6 | `econ` | Constant-only `beta_0 = 0.0` and ZOIB `E[y] = 0.55` pins |
| C5.2 | `cycle_dating` (BBQ/BB turning points & concordance) | Review gate 6 | `econ` | Triangular wave peaks/troughs and concordance pins |
| C5.3 | AIC and BIC on the existing `markov_switching` | Review gate 6 | `econ` | Match `statsmodels` or `MSwM` on a fixed series |
| C5.4 *(deferred)* | `frye_jacobs_lgd` and the `pd_lgd_cycle` probit regression | Review gate 6 | `models`, `econ` | `cLGD` at `cDR = 0.10` for `rho = 0` and `0.15`, checked against the paper |

## Common acceptance criteria for every public slice

1. Follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md),
   [ADR 0014](../../decisions/project/0014-financial-reference-evidence.md),
   [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
   and
   [ADR 0021](../../decisions/standards/0021-reproducibility-guarantees.md).
   Prepare fixed reference values independently outside test execution. Call
   real production code and assert unmodified outputs and errors against
   declared tolerances. Keep stochastic seeds reproducible across native and
   WASM targets.
2. Register every new wire type in the owning crate's schema registry, enforce
   strict JSON deserialization and replay checks, add Rustdoc `# Arguments`
   and [`REFERENCES.md`](../../REFERENCES.md) citations, and update PyO3
   wrappers, `.pyi` stub fragments, WASM exports, JS facades and
   [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   in the same slice.
3. Run scoped checks during implementation:
   - `mise run rust-lint-crate -- <package>`
   - `mise run rust-test-crate -- <package>`
   - `mise run gen-write && mise run gen-check` after schema or binding edits
   - `mise run python-build`, focused `mise run python-test-file -- <target>`
     and `mise run python-lint`
   - `mise run wasm-test` and `mise run wasm-lint`
4. Run `mise run slice-gate` before committing each slice, and `mise run all`
   once at the end of an uncommitted batch. Record skipped checks and
   blockers separately from passed gates.

## Method references

- Altman, E. I. (1968). "Financial Ratios, Discriminant Analysis and the
  Prediction of Corporate Bankruptcy." *Journal of Finance*, 23(4), 589–609.
- Bailey, D. H., Borwein, J. M., López de Prado, M., and Zhu, Q. J. (2017).
  "The Probability of Backtest Overfitting." *Journal of Computational Finance*,
  20(4), 39–69.
- Balkema, A. A., and de Haan, L. (1974); Pickands, J. (1975). Peaks-over-threshold
  Generalized Pareto limit theory.
- Beneish, M. D. (1999). "The Detection of Earnings Manipulation." *Financial
  Analysts Journal*, 55(5), 24–36.
- Black, F., and Litterman, R. (1992). "Global Portfolio Optimization."
  *Financial Analysts Journal*, 48(5), 28–43; He, G., and Litterman, R. (1999).
  "The Intuition Behind Black-Litterman Model Portfolios."
- Cremers, K. J. M., and Petajisto, A. (2009). "How Active Is Your Fund
  Manager?" *Review of Financial Studies*, 22(9), 3329–3365.
- Damodaran, A. (2012). *Investment Valuation* (3rd ed.); *The Dark Side of
  Valuation* (2nd ed.). Wiley.
- Greenwald, B. C. N., Kahn, J., Sonkin, P. D., and van Biema, M. (2020).
  *Value Investing: From Graham to Buffett and Beyond* (2nd ed.). Wiley.
- Grinold, R. C., and Kahn, R. N. (2000). *Active Portfolio Management*
  (2nd ed.). McGraw-Hill.
- Ilmanen, A. (2011). *Expected Returns*; (2022). *Investing Amid Low Expected
  Returns*. Wiley.
- López de Prado, M. (2016). "Building Diversified Portfolios that Outperform
  Out-of-Sample." *Journal of Portfolio Management*, 42(4), 59–69; (2018).
  *Advances in Financial Machine Learning*; (2020). *Machine Learning for Asset
  Managers*. Wiley / Cambridge.
- Marks, H. (2018). *Mastering the Market Cycle*. Houghton Mifflin Harcourt.
- McNeil, A. J., Frey, R., and Embrechts, P. (2015). *Quantitative Risk
  Management* (rev. ed.). Princeton University Press.
- Meucci, A. (2008). "Fully Flexible Views: Theory and Practice." *Risk*,
  21(10), 97–102.
- Montier, J. (2009). *Value Investing*. Wiley.
- Moyer, S. G. (2005). *Distressed Debt Analysis*. J. Ross Publishing.
- Novy-Marx, R. (2013). "The Other Side of Value: The Gross Profitability
  Premium." *Journal of Financial Economics*, 108(1), 1–28.
- Ohlson, J. A., and Juettner-Nauroth, B. E. (2005). "Expected EPS and EPS
  Growth as Determinants of Value." *Review of Accounting Studies*, 10, 349–365.
- Penman, S. H. (2013). *Financial Statement Analysis and Security Valuation*
  (5th ed.). McGraw-Hill.
- Piotroski, J. D. (2000). "Value Investing: The Use of Historical Financial
  Statement Information to Separate Winners from Losers." *Journal of
  Accounting Research*, 38, 1–41.
- Sinclair, E. (2020). *Positional Option Trading*. Wiley.
- Sloan, R. G. (1996). "Do Stock Prices Fully Reflect Information in Accruals
  and Cash Flows about Future Earnings?" *Accounting Review*, 71(3), 289–315.
- Thorp, E. O. (2006). "The Kelly Criterion in Blackjack Sports Betting, and
  the Stock Market." In *Handbook of Asset and Liability Management*, Vol. 1.
- Public credit-rating methodology archetypes reviewed solely for generic
  structural requirements (no proprietary scales, grids or thresholds adopted):
  corporate sector scorecards (Mining, Steel, Shipping, Gaming, Media),
  financial-institution scorecards (Banks with JDA/LGF, Reinsurers with stress
  and AEP analysis), structured-credit CLO/CBO/RRL cashflow grids, and
  CMBS single-borrower/large-loan proceeds-sizing templates.
- Gatto, M. A. (2023). *The Credit Investor's Handbook: Leveraged Loans, High
  Yield Bonds, and Distressed Debt*. Wiley Finance.
- Papke, L. E., and Wooldridge, J. M. (1996). "Econometric Methods for
  Fractional Response Variables with an Application to 401(k) Plan
  Participation Rates." *Journal of Applied Econometrics*, 11(6), 619–632.
- Ferrari, S. L. P., and Cribari-Neto, F. (2004). "Beta Regression for
  Modelling Rates and Proportions." *Journal of Applied Statistics*, 31(7),
  799–815.
- Harding, D., and Pagan, A. (2002). "Dissecting the Cycle: A Methodological
  Investigation." *Journal of Monetary Economics*, 49(2), 365–381.
- Hamilton, J. D. (1989). "A New Approach to the Economic Analysis of
  Nonstationary Time Series and the Business Cycle." *Econometrica*, 57(2),
  357–384.
- Frye, J., and Jacobs, M., Jr. (2012). "Credit Loss and Systematic Loss Given
  Default." *Journal of Credit Risk*, 8(1), 109–140.
- Altman, E. I., Brady, B., Resti, A., and Sironi, A. (2005). "The Link
  between Default and Recovery Rates: Theory, Empirical Evidence, and
  Implications." *Journal of Business*, 78(6), 2203–2228.
