// Generated from the finstack-quant-factor JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AdderVolSource,
  AttributeFilter,
  BetaShrinkage,
  BetaSource,
  BucketSizeThresholds,
  BucketWeighting,
  BumpSizeConfig,
  BumpUnits,
  CorrelationRepairConfig,
  CovarianceCalibrationDiagnostics,
  CovarianceStrategy,
  CreditCalibrationConfig,
  CreditCalibrationDiagnostics,
  CreditCalibrationInputs,
  CreditFactorModel,
  CreditFactorModelSchema,
  CreditHierarchicalConfig,
  CreditHierarchySpec,
  CreditModelSource,
  Currency,
  CurveType,
  DateRange,
  DateWire,
  DependencyFilter,
  DependencyType,
  FactorBasis,
  FactorContribution,
  FactorCoordinate,
  FactorCorrelationMatrix,
  FactorCovarianceMatrix,
  FactorCovarianceOrigin,
  FactorDefinition,
  FactorHistories,
  FactorModelConfig,
  FactorNode,
  FactorType,
  FitQuality,
  FoldUpRecord,
  GenericFactorSeries,
  GenericFactorSpec,
  HierarchicalConfig,
  HierarchyDimension,
  HistoryPanel,
  Id,
  IssuerBetaMode,
  IssuerBetaOverride,
  IssuerBetaPolicy,
  IssuerBetaRow,
  IssuerBetas,
  IssuerProxy,
  IssuerTagPanel,
  IssuerTags,
  LevelAnchor,
  LevelsAtAnchor,
  LoadingDecision,
  MappingRule,
  MarketDependency,
  MarketMapping,
  MatchingConfig,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  NonNegativeF64Wire,
  PanelFrequency,
  PanelSpace,
  PositionFactorContribution,
  PositionResidualContribution,
  ResidualContributionSource,
  ResidualSource,
  ResidualUnavailable,
  RiskDecomposition,
  RiskMeasure,
  UnmatchedPolicy,
  UnmodelledReason,
  UnmodelledRisk,
  VarianceAmount,
  VolModel,
  VolModelChoice,
  VolState,
} from '../_common.js';

/**
 * Method used for position-level VaR/ES decomposition.
 */
export type DecompositionMethod = "parametric" | "historical";
/**
 * Exact schema marker accepted by [`FactorModelConfigEnvelope`].
 */
export type FactorModelConfigSchema = "finstack_quant.factor_model_config/1";
/**
 * Allocation rule for signed position VaR components.
 */
export type VarAllocation = "euler" | "es_proportional";
/**
 * Where a position VaR/ES decomposition comes from.
 */
export type PositionRiskSource =
  | {
      /**
       * Also compute leave-one-out incremental VaR (one repricing per
       * position); omitted is `false`.
       */
      compute_incremental?: boolean;
      /**
       * Position-return covariance: `n x n` rows in position order,
       * symmetric positive semidefinite.
       */
      covariance: number[][];
      kind: "parametric";
      /**
       * Position weights or exposures in portfolio currency, one per
       * position id.
       */
      weights: number[];
    }
  | {
      kind: "historical";
      /**
       * Position-major scenario P&L: one row per position, one column per
       * scenario, losses negative.
       */
      pnls: number[][];
      /**
       * Optional label for each scenario column, such as its date, in the
       * column order of `pnls`. Carried onto the tail scenarios of the
       * stress attribution; omitted leaves them unlabeled.
       */
      scenario_ids?: string[] | null;
    };

/**
 * Versioned factor-model configuration with typed factors, covariance, matching, pricing, and risk settings.
 */
export interface FactorModelConfigEnvelope {
  /**
   * Bare configuration used by in-process analysis APIs.
   */
  config: _common.FactorModelConfig;
  /**
   * Exact factor-model configuration contract marker.
   */
  schema: FactorModelConfigSchema;
}
/**
 * Per-level bucket values produced by a single decomposition.
 *
 * The `values` map is keyed by the dotted bucket path (e.g. `"IG.EU.FIN"`),
 * matching the convention used elsewhere in the credit hierarchy artifact.
 */
export interface LevelValuesAtDate {
  /**
   * Dimension identifier for this level, copied from the hierarchy spec.
   */
  dimension: _common.HierarchyDimension;
  /**
   * Zero-based index of this level inside [`crate::credit::hierarchy::CreditHierarchySpec::levels`].
   */
  level_index: number;
  /**
   * Bucket → mean residual at this level, computed across all issuers
   * in the input spread set whose tags placed them in that bucket.
   */
  values: {
    [k: string]: number;
  };
}
/**
 * Per-level bucket-value deltas produced by [`decompose_period`].
 */
export interface LevelValuesDelta {
  /**
   * Continuing buckets with a change in contributing issuers.
   */
  changed_membership: string[];
  /**
   * Bucket → `(to.values[bucket] - from.values[bucket])`. Only buckets
   * present in **both** snapshots are included.
   */
  deltas: {
    [k: string]: number;
  };
  /**
   * Dimension for this level.
   */
  dimension: _common.HierarchyDimension;
  /**
   * Buckets present only at the end of the period.
   */
  entered_buckets: string[];
  /**
   * Buckets present only at the start of the period.
   */
  exited_buckets: string[];
  /**
   * Zero-based level index, mirroring [`LevelValuesAtDate::level_index`].
   */
  level_index: number;
}
/**
 * Snapshot of all hierarchy-level factor values at a single date, produced from observed issuer spreads.
 */
export interface LevelsAtDate {
  /**
   * Per-issuer residual after peeling generic + every level.
   */
  adder: {
    [k: string]: number;
  };
  /**
   * Content identity of the frozen credit model.
   */
  basis: string;
  /**
   * Per-level bucket values, in hierarchy spec order.
   */
  by_level: LevelValuesAtDate[];
  /**
   * Date the spreads were observed.
   */
  date: _common.DateWire;
  /**
   * Generic (PC) factor value at `date`. Equal to the input
   * `observed_generic` and propagated unchanged.
   */
  generic: number;
  /**
   * Resolved assignments of observed issuers, including admitted proxies.
   */
  issuers: {
    [k: string]: SnapshotIssuer;
  };
}
/**
 * Frozen issuer metadata needed to identify each level's contributors.
 */
export interface SnapshotIssuer {
  /**
   * Applied generic and per-level loadings.
   */
  betas: _common.IssuerBetas;
  /**
   * Structural exclusions in model order, independent of estimated zeros.
   */
  folded: boolean[];
  /**
   * Authorization source for an issuer outside the calibrated universe.
   */
  proxy_source?: string | null;
  /**
   * Sourced spread duration in years for DTS weighting.
   */
  spread_duration?: number | null;
  /**
   * Model or explicitly authorized taxonomy.
   */
  tags: _common.IssuerTags;
}
/**
 * Difference between two `LevelsAtDate` snapshots.
 */
export interface PeriodDecomposition {
  /**
   * Per-level bucket deltas. Same length and same `level_index` /
   * `dimension` ordering as [`LevelsAtDate::by_level`].
   */
  by_level: LevelValuesDelta[];
  /**
   * Per-issuer adder deltas (`to - from`), restricted to issuers present
   * in both snapshots.
   */
  d_adder: {
    [k: string]: number;
  };
  /**
   * `to.generic - from.generic`.
   */
  d_generic: number;
  /**
   * Issuers appearing only at the end of the period.
   */
  entered_issuers: _common.Id[];
  /**
   * Issuers appearing only at the start of the period.
   */
  exited_issuers: _common.Id[];
  /**
   * Earlier snapshot date.
   */
  from: _common.DateWire;
  /**
   * Later snapshot date.
   */
  to: _common.DateWire;
}
/**
 * Budget comparison for a single position.
 */
export interface PositionBudgetEntry {
  /**
   * Actual component VaR from the decomposition, signed as reported by
   * the engine (loss convention: negative for risk consumers when the
   * portfolio VaR is negative).
   */
  actual_component_var: number;
  /**
   * Whether utilization strictly exceeds the threshold used to evaluate
   * this budget. A position can be over target without breaching.
   */
  breach: boolean;
  /**
   * Over/under-budget amount on the consuming side: consuming component
   * VaR minus the target level. Negative when under budget, and always
   * negative for diversifiers.
   */
  excess: number;
  /**
   * Position identifier.
   */
  position_id: string;
  /**
   * Target component VaR level: target fraction times |portfolio VaR|.
   */
  target_component_var: number;
  /**
   * Applied fraction of portfolio VaR for this exact position ID.
   */
  target_var_share: number;
  /**
   * Utilization ratio: consuming-side component VaR over the target level.
   *
   * The component is measured on the consuming side (positive when it has
   * the same sign as portfolio VaR). Values > 1.0 indicate the position
   * uses more risk than budgeted; values in (0, 1) indicate unused
   * budget; **negative values indicate a diversifier** whose component
   * VaR offsets portfolio risk — a diversifier can never breach.
   * At zero target, `inf` indicates consumption, `-inf` a hedge and
   * `nan` undefined utilization for zero use. Only consumption breaches.
   */
  utilization: _common.NonFiniteF64Wire;
}
/**
 * Expected Shortfall decomposition result for a single portfolio position.
 */
export interface PositionEsContribution {
  /**
   * Component ES: position's contribution to portfolio Expected Shortfall.
   *
   * Parametric: analytical formula using truncated normal moments.
   * ```text
   * CES_i = -w_i * (Sigma * w)_i / sigma_p * phi(z_alpha) / (1 - alpha)
   * ```
   *
   * Historical: probability-weighted position P&L over the exact loss-tail
   * mass. Boundary ties share their tail weight equally.
   * ```text
   * CES_i = E[L_i | L_portfolio > VaR_portfolio]
   * ```
   */
  component_es: number;
  /**
   * Marginal ES: per-unit sensitivity of portfolio ES to this position.
   *
   * `None` when the engine cannot produce a true gradient (e.g.
   * historical mode without finite-difference repricing).
   */
  marginal_es?: number | null;
  /**
   * Position identifier.
   */
  position_id: string;
  /**
   * Component ES as a fraction of total portfolio ES, or `None` when
   * `portfolio_es` is zero.
   */
  relative_es?: number | null;
}
/**
 * Target shares of portfolio VaR checked against the decomposition.
 */
export interface PositionRiskBudget {
  /**
   * Decimal shares by exact ID. The shares of a nonempty book sum to one.
   */
  targets: {
    [k: string]: number;
  };
  /**
   * Explicit positive actual-to-target ratio above which a breach is flagged.
   */
  utilization_threshold: number;
}
/**
 * Complete position-level risk decomposition of a portfolio.
 */
export interface PositionRiskDecomposition {
  /**
   * Confidence level used for both VaR and ES.
   */
  confidence: number;
  /**
   * Per-position ES decomposition.
   */
  es_contributions: PositionEsContribution[];
  /**
   * Residual from Euler decomposition (should be near zero).
   *
   * `residual = portfolio_var - sum(component_var_i)`.
   * Only meaningful for the parametric engine, where a non-zero residual
   * signals a numerical issue (ill-conditioned covariance, floating-point
   * accumulation error).
   *
   * `None` in historical mode. ES-proportional allocation makes the
   * residual algebraically zero by construction, so it carries no
   * diagnostic information.
   */
  euler_residual?: number | null;
  /**
   * Method used for decomposition.
   */
  method: DecompositionMethod;
  /**
   * Number of positions in the portfolio.
   */
  n_positions: number;
  /**
   * Total portfolio Expected Shortfall (loss-clipped at zero for historical tails).
   *
   * Same loss convention as [`Self::portfolio_var`]; ES lies at or
   * beyond VaR in the loss tail (`portfolio_es <= portfolio_var`).
   */
  portfolio_es: number;
  /**
   * Total portfolio VaR (loss-clipped at zero for historical tails).
   *
   * Loss convention (workspace-wide): VaR follows the P&L sign, so
   * losses are reported as **negative** numbers, matching the
   * factor-level engines and `analytics::value_at_risk`.
   */
  portfolio_var: number;
  /**
   * Unclipped signed tail mean ES P&L before loss clamping (`min(raw, 0)`).
   *
   * Equals [`Self::portfolio_es`] in parametric mode. Preserves positive
   * signed gain tails in historical mode when [`Self::portfolio_es`] is `0.0`.
   */
  raw_portfolio_es: number;
  /**
   * Unclipped signed boundary VaR P&L before loss clamping (`min(raw, 0)`).
   *
   * Equals [`Self::portfolio_var`] in parametric mode. Preserves positive
   * signed gain tails in historical mode when [`Self::portfolio_var`] is `0.0`.
   */
  raw_portfolio_var: number;
  /**
   * Empirical tail mass `(1 - confidence) * n_scenarios` in observation
   * equivalents (`None` in parametric mode). Confidence uses its shortest
   * round-trip decimal spelling. Only the published mass is rounded to
   * binary64. Two observations qualify a calculation without establishing
   * statistical adequacy.
   */
  tail_mass?: number | null;
  /**
   * Rule used to allocate signed VaR to positions.
   */
  var_allocation: VarAllocation;
  /**
   * Per-position VaR decomposition.
   */
  var_contributions: PositionVarContribution[];
}
/**
 * Risk decomposition result for a single portfolio position.
 *
 * All monetary fields are in the same units as the portfolio VaR
 * (typically the portfolio's base currency).
 */
export interface PositionVarContribution {
  /**
   * Component VaR: position's allocated share of portfolio VaR.
   *
   * Sum of all component VaRs reconciles to total portfolio VaR.
   *
   * Formula (parametric, loss-signed):
   * ```text
   * CVaR_i = -w_i * (Sigma * w)_i / sigma_p * z_alpha
   * ```
   */
  component_var: number;
  /**
   * Incremental VaR: change in portfolio VaR from removing this position.
   *
   * ```text
   * IVaR_i = VaR(portfolio) - VaR(portfolio \ {i})
   * ```
   *
   * Uses the original remaining weights. `None` for historical risk or
   * if incremental VaR was not requested.
   */
  incremental_var?: number | null;
  /**
   * Marginal VaR: per-unit sensitivity of portfolio VaR to this position.
   *
   * Formula (parametric, loss-signed):
   * ```text
   * MVaR_i = -(Sigma * w)_i / sigma_p * z_alpha
   * ```
   *
   * Used as gradient input for mean-variance optimization and
   * risk-budgeting rebalancing.
   *
   * `None` when the engine cannot produce a true gradient (e.g.
   * historical mode without finite-difference repricing); callers that
   * need a marginal must choose a fallback or skip rebalancing.
   */
  marginal_var?: number | null;
  /**
   * Position identifier.
   */
  position_id: string;
  /**
   * Component VaR as a fraction of total portfolio VaR, or `None` when
   * `portfolio_var` is zero.
   *
   * `relative_var = component_var / portfolio_var`. Sums to 1.0 when defined.
   * A negative value indicates the position is a diversifier.
   */
  relative_var?: number | null;
}
/**
 * Position VaR/ES decomposition with its optional risk budget and tail stress attribution.
 */
export interface PositionRiskReport {
  /**
   * Budget evaluation of the decomposition; `None` without a budget.
   */
  budget?: RiskBudgetResult | null;
  /**
   * Portfolio and per-position VaR/ES (losses negative).
   */
  decomposition: PositionRiskDecomposition;
  /**
   * Declared horizon in years of the covariance or historical P&L.
   */
  horizon_years: number;
  /**
   * Tail stress attribution of a historical source's P&L; `None` for a
   * parametric source.
   */
  stress?: StressAttribution | null;
  /**
   * ISO reporting currency or `returns` for a dimensionless normal allocation.
   */
  units: string;
}
/**
 * Comparison of a signed portfolio VaR allocation to an explicit budget.
 *
 * Exposure that offsets the portfolio loss earns hedge credit and never
 * contributes to the sum of positive exceedances.
 */
export interface RiskBudgetResult {
  /**
   * Whether any position exceeds its utilization threshold.
   */
  has_breach: boolean;
  /**
   * Signed portfolio VaR on which the targets are based. Keep this
   * amount because the individually rounded allocations need not sum
   * to its exact last bit.
   */
  portfolio_var: number;
  /**
   * Per-position comparison in source order, with unique nonblank IDs.
   */
  positions: PositionBudgetEntry[];
  /**
   * Sum of positive consuming-side excesses, in the portfolio VaR units.
   */
  total_overbudget: number;
  /**
   * Positive utilization ratio above which a position breaches.
   */
  utilization_threshold: number;
}
/**
 * Per-position attribution of portfolio losses in tail scenarios.
 *
 * For each scenario that breaches the VaR threshold, reports which
 * positions contributed the most to the portfolio loss.
 */
export interface StressAttribution {
  /**
   * Decimal confidence used to reconstruct exact fractional tail weights.
   */
  confidence: number;
  /**
   * Full panel scenario count before selecting tail observations.
   */
  n_scenarios: number;
  /**
   * Number of tail scenarios analyzed: every scenario carrying tail
   * weight. The tail holds exactly `(1 − confidence)·n` of probability
   * mass, as historical expected shortfall does, so scenarios tied at the
   * boundary P&L share a fractional weight.
   */
  n_tail_scenarios: number;
  /**
   * Raw probability-weighted portfolio P&L in the selected tail,
   * retaining gains even when reported historical ES is zero.
   */
  portfolio_tail_mean: number;
  /**
   * Per-position average contribution to tail losses.
   *
   * Sorted by absolute contribution (largest risk driver first).
   */
  position_contributions: StressPositionEntry[];
  /**
   * Canonical position ordering shared by every [`tail_scenarios`] entry.
   *
   * `tail_scenarios[k].position_pnls[i]` is the P&L for `position_ids[i]`.
   * Storing the id list once here (rather than re-attaching it to every tail
   * scenario) avoids duplicating it `n_tail_scenarios` times.
   *
   * [`tail_scenarios`]: Self::tail_scenarios
   */
  position_ids: string[];
  /**
   * Sum of the scenario weights, in observation equivalents.
   */
  tail_mass: number;
  /**
   * Individual tail scenario breakdowns.
   *
   * Contains `n_tail_scenarios` entries, each with per-position P&L
   * index-aligned to [`position_ids`](Self::position_ids).
   * Sorted by ascending portfolio P&L, then label or source index.
   */
  tail_scenarios: TailScenarioBreakdown[];
  /**
   * Portfolio VaR threshold (scenarios with P&L at or below this are
   * "tail events"). Loss convention: reported as a negative number.
   */
  var_threshold: number;
}
/**
 * Single position's contribution to tail stress.
 */
export interface StressPositionEntry {
  /**
   * Raw position mean under the tail weights. Equals its historical ES
   * component when the portfolio tail mean is negative.
   */
  avg_tail_pnl: number;
  /**
   * Position identifier.
   */
  position_id: string;
  /**
   * Signed fraction of portfolio tail loss. Undefined for a flat or gain tail.
   */
  tail_loss_share?: number | null;
  /**
   * Worst single-scenario P&L for this position.
   */
  worst_scenario_pnl: number;
}
/**
 * Breakdown of a single tail scenario.
 */
export interface TailScenarioBreakdown {
  /**
   * Total portfolio P&L for this scenario.
   */
  portfolio_pnl: number;
  /**
   * Optional position order aligned with the per-position P&L. Standalone
   * breakdowns preserve it when it was supplied or attached by the parent.
   */
  position_ids?: string[] | null;
  /**
   * Per-position P&L contributions, index-aligned to
   * [`StressAttribution::position_ids`]. Entry `i` is the P&L for
   * `StressAttribution::position_ids[i]`.
   */
  position_pnls: number[];
  /**
   * Label of the scenario in the original history (for example its date),
   * when the historical source carried scenario labels.
   */
  scenario_id?: string | null;
  /**
   * Scenario index in the original history.
   */
  scenario_index: number;
  /**
   * Observation weight in `(0, 1]`. Ties at the boundary share the remaining mass.
   */
  weight: number;
}
/**
 * One position risk report request: position ids, confidence, a parametric or historical source and an optional budget.
 */
export interface PositionRiskRequest {
  /**
   * Risk budget to evaluate against the decomposition; omitted skips it.
   */
  budget?: PositionRiskBudget | null;
  /**
   * Required tail confidence as a decimal strictly inside `(0.5, 1)`.
   */
  confidence: number;
  /**
   * Horizon of the supplied covariance or P&L in years. No scaling is applied.
   */
  horizon_years: number;
  /**
   * Unique nonblank position identifiers in the order of the source's rows.
   */
  position_ids: string[];
  /**
   * Parametric covariance or historical scenario P&L.
   */
  source: PositionRiskSource;
  /**
   * ISO reporting currency or `returns` for a dimensionless normal allocation.
   */
  units: string;
}
/**
 * Canonical wire form of a factor-sensitivity matrix, shared by both hosts.
 */
export interface SensitivityMatrixJson {
  /**
   * Reporting currency of every monetary sensitivity.
   */
  base_currency: _common.Currency;
  /**
   * Sensitivities as nested rows, `data[position][factor]`.
   */
  data: number[][];
  /**
   * Ordered, unique, nonblank factor identifiers, one per column of `data`.
   */
  factor_ids: string[];
  /**
   * Ordered, unique, nonblank position identifiers, one per row of `data`.
   */
  position_ids: string[];
  /**
   * Coordinate of each delta in factor order. Engine outputs always carry
   * this field. For external rows it may be supplied in the risk basis.
   */
  sensitivity_units?: _common.FactorCoordinate[];
}
