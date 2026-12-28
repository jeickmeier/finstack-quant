// Generated from the finstack-quant-covenants JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  BoundKind,
  BreachInclusionReason,
  ComparisonRounding,
  ConsequenceApplication,
  ConsequenceApplicationOutcome,
  ConsequenceConflictPolicy,
  Covenant,
  CovenantBreach,
  CovenantConsequence,
  CovenantForecastConfig,
  CovenantOutcome,
  CovenantReport,
  CovenantScope,
  CovenantSpec,
  CovenantType,
  CovenantValue,
  CovenantWaiver,
  CureBasis,
  CureRecord,
  CureRule,
  Currency,
  DateWire,
  DecimalWire,
  ForecastMode,
  FutureBreach,
  HeadroomOverflow,
  Id,
  IndeterminatePolicy,
  IndeterminateReason,
  MaturityConflictRule,
  Money,
  MonteCarloSamplingMeta,
  PositiveF64Wire,
  RateConflictRule,
  ReportCureStatus,
  ResultsMeta,
  RoundingContext,
  RoundingMode,
  SamplingEndpointFlag,
  SeedWire,
  SpringingCondition,
  SweepConflictRule,
  Tenor,
  TenorUnit,
  ThresholdSchedule,
  ThresholdSource,
  ThresholdTest,
  ToleranceConfig,
} from '../_common.js';

/**
 * Scope and completed-action evidence for `evaluate_and_track`.
 */
export type TrackingScope =
  | {
      kind: "maintenance";
    }
  | {
      /**
       * Stable, non-blank identifier of the completed transaction/action.
       */
      action_id: string;
      kind: "incurrence";
      /**
       * Date on which the completed action occurred (must be on or before `test_date`).
       */
      occurrence_date: _common.DateWire;
    };
/**
 * Named covenant package assembled solely from explicit agreement terms.
 */
export type CovenantTemplate =
  | {
      /**
       * Explicit agreement conflict policy for competing actions.
       */
      conflict_policy: _common.ConsequenceConflictPolicy;
      /**
       * Maximum debt-to-EBITDA covenant.
       */
      debt_to_ebitda: RatioTemplateTerm;
      /**
       * Minimum fixed-charge-coverage covenant.
       */
      fixed_charge_coverage: RatioTemplateTerm;
      /**
       * Minimum interest-coverage covenant.
       */
      interest_coverage: RatioTemplateTerm;
      kind: "lbo_standard";
      /**
       * Maximum capital-expenditure covenant (exact `Money`/`Decimal`).
       */
      max_capex: MonetaryTemplateTerm;
    }
  | {
      /**
       * Explicit agreement conflict policy for competing actions.
       */
      conflict_policy: _common.ConsequenceConflictPolicy;
      kind: "cov_lite";
      /**
       * Qualitative restriction requiring external assessment.
       */
      negative_restriction: QualitativeTemplateTerm;
      /**
       * Maximum senior leverage covenant.
       */
      senior_leverage: RatioTemplateTerm;
      /**
       * Maximum total leverage covenant.
       */
      total_leverage: RatioTemplateTerm;
    }
  | {
      /**
       * Explicit agreement conflict policy governing competing sweeps/actions.
       */
      conflict_policy: _common.ConsequenceConflictPolicy;
      kind: "real_estate";
      /**
       * Maximum LTV covenant.
       */
      max_ltv: RatioTemplateTerm;
      /**
       * Minimum debt-yield covenant.
       */
      min_debt_yield: RatioTemplateTerm;
      /**
       * Minimum DSCR covenant.
       */
      min_dscr: RatioTemplateTerm;
    }
  | {
      /**
       * Explicit agreement conflict policy for competing actions.
       */
      conflict_policy: _common.ConsequenceConflictPolicy;
      /**
       * Shared DSCR default and strictly higher lock-up tiers.
       */
      dscr_tiers: ProjectFinanceDscrTiers;
      kind: "project_finance";
      /**
       * Maximum net debt-to-EBITDA covenant.
       */
      max_net_leverage: RatioTemplateTerm;
      /**
       * Minimum liquidity reserve covenant (exact `Money`/`Decimal`).
       */
      min_liquidity: MonetaryTemplateTerm;
    };

/**
 * Batch covenant forecast separating coverage, base-case breaches, and probability alerts.
 */
export interface BatchCovenantForecast {
  /**
   * Sorted base-case breaches and stochastic probability alerts.
   */
  breaches: _common.FutureBreach[];
  /**
   * Resolved configuration used for this batch forecast.
   */
  config: _common.CovenantForecastConfig;
  /**
   * Full coverage across every selected `(test_date, covenant_id)` pair.
   */
  coverage: ForecastCoverageEntry[];
  /**
   * Monte Carlo sampling metadata when run in Monte Carlo mode.
   */
  sampling_meta?: _common.MonteCarloSamplingMeta | null;
  /**
   * Strictly increasing forecast dates.
   */
  test_dates: _common.DateWire[];
}
/**
 * Coverage record for every selected `(test_date, covenant_id)` in a batch forecast.
 */
export interface ForecastCoverageEntry {
  /**
   * Modeled marginal breach probability when defined.
   */
  breach_probability?: number | null;
  /**
   * Standard error aligned with `breach_probability`.
   */
  breach_probability_stderr?: number | null;
  /**
   * Effective-threshold-aligned description on `test_date`.
   */
  covenant_description: string;
  /**
   * Covenant instance label.
   */
  covenant_id: string;
  /**
   * Missing metric ID when `outcome` is `Incomplete`.
   */
  missing_metric?: string | null;
  /**
   * Explicit evaluation outcome (`Passed`, `Breached`, `Indeterminate`, `Inactive`,
   * `Waived`, `Untriggered`, `Incomplete`, or `RequiresExternalAssessment`).
   */
  outcome: _common.CovenantOutcome;
  /**
   * Monte Carlo endpoint flag when applicable.
   */
  sampling_endpoint_flag?: _common.SamplingEndpointFlag | null;
  /**
   * Test date covered.
   */
  test_date: _common.DateWire;
  /**
   * Effective threshold when applicable.
   */
  threshold?: _common.CovenantValue | null;
  /**
   * Source of `threshold`.
   */
  threshold_source?: _common.ThresholdSource | null;
}
/**
 * Result of executing covenant breach consequences with partial-commit visibility.
 */
export interface ConsequenceExecutionReport {
  /**
   * Actions committed during this execution call, in execution order.
   */
  committed: _common.ConsequenceApplication[];
  /**
   * Failure that stopped execution after `committed`, if any.
   */
  failure?: ConsequenceFailure | null;
}
/**
 * Details of the action that halted consequence execution.
 */
export interface ConsequenceFailure {
  /**
   * Zero-based position of the failed action in `CovenantBreach::consequences`.
   */
  action_index: number;
  /**
   * Date on which execution was attempted.
   */
  attempted_date: _common.DateWire;
  /**
   * Consequence action that failed or lacked typed inputs.
   */
  consequence: _common.CovenantConsequence;
  /**
   * Stable breach episode identifier.
   */
  episode_id: string;
  /**
   * Target instrument or facility identifier.
   */
  instrument_id: string;
  /**
   * Non-applied failure outcome (`DeferredMissingInput` or `Failed`).
   */
  outcome: _common.ConsequenceApplicationOutcome;
  /**
   * Non-blank diagnostic explanation.
   */
  reason: string;
}
/**
 * Covenant engine for evaluation, chronological breach tracking, and consequence execution.
 */
export interface CovenantEngine {
  /**
   * Immutable historical breach episodes with cure evidence and consequence progress.
   */
  breach_history?: _common.CovenantBreach[];
  /**
   * Top-level covenant specifications active outside replacement windows.
   */
  specs: _common.CovenantSpec[];
  /**
   * Chronological tracking log supporting replay safety and conflict rejection.
   */
  tracking_log?: TrackingRecord[];
  /**
   * Active lender waivers and threshold amendments.
   */
  waivers?: _common.CovenantWaiver[];
  /**
   * Inclusive, non-overlapping replacement windows (selection is order-independent).
   */
  windows?: CovenantWindow[];
}
/**
 * Immutable record of one `evaluate_and_track` invocation for chronology and replay safety.
 */
export interface TrackingRecord {
  /**
   * Ordered snapshots for all applicable covenants in the tracked scope.
   */
  snapshots: TrackedCovenantSnapshot[];
  /**
   * Tracked test date.
   */
  test_date: _common.DateWire;
  /**
   * Scope and optional completed incurrence action.
   */
  tracking: TrackingScope;
}
/**
 * Snapshot of one covenant's outcome recorded in [`TrackingRecord`] for replay verification.
 */
export interface TrackedCovenantSnapshot {
  /**
   * Actual value when assessed.
   */
  actual_value?: _common.CovenantValue | null;
  /**
   * Covenant instance label.
   */
  covenant_id: string;
  /**
   * Indeterminate reason when applicable.
   */
  indeterminate_reason?: _common.IndeterminateReason | null;
  /**
   * Missing metric ID when outcome is `Incomplete`.
   */
  missing_metric?: string | null;
  /**
   * Recorded outcome on the tracked date.
   */
  outcome: _common.CovenantOutcome;
  /**
   * Effective threshold when applicable.
   */
  threshold?: _common.CovenantValue | null;
  /**
   * Source of the effective threshold.
   */
  threshold_source?: _common.ThresholdSource | null;
}
/**
 * Inclusive replacement window overriding the top-level specification set.
 */
export interface CovenantWindow {
  /**
   * Complete replacement covenant specifications active during `[start, end]`.
   */
  covenants: _common.CovenantSpec[];
  /**
   * Inclusive end date of the window.
   */
  end: _common.DateWire;
  /**
   * Inclusive start date of the window.
   */
  start: _common.DateWire;
}
/**
 * Single-covenant forecast output with effective terms, provenance, and separate headroom summaries.
 */
export interface CovenantForecast {
  /**
   * Modeled marginal breach probability (`None` when deterministic-only,
   * non-positive base under stochastic mode, indeterminate, or unassessed).
   */
  breach_probability: (number | null)[];
  /**
   * Monte Carlo standard error aligned with `breach_probability` (`Some(0.0)`
   * for analytic/deterministic-point probabilities; `None` when probability is `None`).
   */
  breach_probability_stderr: (number | null)[];
  /**
   * Comparison direction (`None` for qualitative covenants).
   */
  comparator?: _common.BoundKind | null;
  /**
   * Static covenant description (or default description for non-assessed dates).
   */
  covenant_description: string;
  /**
   * Stable covenant instance identifier (`Covenant::label`).
   */
  covenant_id: string;
  /**
   * Per-date descriptions aligned with the effective threshold on each date.
   */
  effective_descriptions: string[];
  /**
   * Earliest date with `outcome == CovenantOutcome::Breached` in base projections.
   */
  first_breach_date?: _common.DateWire | null;
  /**
   * Relative headroom divided by `|threshold|`.
   */
  headroom: (number | null)[];
  /**
   * Overflow indicator when headroom arithmetic exceeded representable bounds.
   */
  headroom_overflow: (_common.HeadroomOverflow | null)[];
  /**
   * Signed absolute headroom in native metric units and precision.
   */
  headroom_raw: (_common.CovenantValue | null)[];
  /**
   * Invalid ratio reason when applicable.
   */
  indeterminate_reasons: (_common.IndeterminateReason | null)[];
  /**
   * Earliest date achieving minimum comparable relative headroom.
   */
  min_headroom_date?: _common.DateWire | null;
  /**
   * Earliest date achieving minimum comparable absolute headroom.
   */
  min_headroom_raw_date?: _common.DateWire | null;
  /**
   * Minimum comparable absolute headroom value.
   */
  min_headroom_raw_value?: _common.CovenantValue | null;
  /**
   * Minimum finite relative headroom value.
   */
  min_headroom_value?: number | null;
  /**
   * Missing metric ID when `outcome` is `Incomplete`.
   */
  missing_metrics: (string | null)[];
  /**
   * Explicit evaluation outcome at each test date.
   */
  outcomes: _common.CovenantOutcome[];
  /**
   * Projected metric values when numerically assessed.
   */
  projected_values: (_common.CovenantValue | null)[];
  /**
   * Resolved configuration used to generate this forecast.
   */
  resolved_config: _common.CovenantForecastConfig;
  /**
   * Endpoint sampling flag for Monte Carlo probability estimates.
   */
  sampling_endpoint_flags: (_common.SamplingEndpointFlag | null)[];
  /**
   * Monte Carlo sampling counts when generated in Monte Carlo mode.
   */
  sampling_meta?: _common.MonteCarloSamplingMeta | null;
  /**
   * Strictly increasing forecast test dates.
   */
  test_dates: _common.DateWire[];
  /**
   * Source of each effective threshold.
   */
  threshold_sources: (_common.ThresholdSource | null)[];
  /**
   * Effective thresholds at each test date (`None` for unassessed/qualitative dates).
   */
  thresholds: (_common.CovenantValue | null)[];
}
/**
 * Explicit agreement inputs for a built-in ratio covenant inside a template.
 */
export interface RatioTemplateTerm {
  /**
   * Exact metric identifier supplying the same-period denominator.
   */
  denominator_metric_id: string;
  /**
   * Exact metric identifier supplying the ratio.
   */
  metric_id: string;
  /**
   * Operative covenant terms (label, scope, cadence, activation, cure, consequences).
   */
  terms: TemplateCovenantTerms;
  /**
   * Finite non-negative ratio threshold (turns or decimal fraction per variant).
   */
  threshold: number;
}
/**
 * Shared operative terms explicitly supplied by the credit agreement for one template entry.
 */
export interface TemplateCovenantTerms {
  /**
   * Optional comparison rounding rule specified by the agreement.
   */
  comparison_rounding?: _common.ComparisonRounding | null;
  /**
   * Explicit ordered breach consequences (may be empty `[]`).
   */
  consequences: _common.CovenantConsequence[];
  /**
   * Explicit calendar-day cure period, or `None` for no cure period.
   */
  cure_period_days?: number | null;
  /**
   * Policy for invalid ratio domains.
   */
  indeterminate_policy?: _common.IndeterminatePolicy;
  /**
   * Whether the covenant is active in the agreement.
   */
  is_active: boolean;
  /**
   * Exact non-blank instance label used in reports, history, and waivers.
   */
  label: string;
  /**
   * Maintenance or incurrence scope.
   */
  scope: _common.CovenantScope;
  /**
   * Optional springing activation trigger.
   */
  springing_condition?: _common.SpringingCondition | null;
  /**
   * Nominal agreement testing frequency (caller owns actual test dates).
   */
  test_frequency: _common.Tenor;
}
/**
 * Explicit agreement inputs for a monetary covenant (`MaxCapex` / `MinLiquidity`).
 */
export interface MonetaryTemplateTerm {
  /**
   * Exact metric identifier supplying the monetary observation.
   */
  metric_id: string;
  /**
   * Operative covenant terms.
   */
  terms: TemplateCovenantTerms;
  /**
   * Exact non-negative `Money` or `Decimal` threshold.
   */
  threshold: _common.CovenantValue;
}
/**
 * Explicit agreement inputs for a qualitative (`Negative` / `Affirmative`) covenant.
 */
export interface QualitativeTemplateTerm {
  /**
   * Non-blank description of the restriction or requirement.
   */
  description: string;
  /**
   * Operative covenant terms.
   */
  terms: TemplateCovenantTerms;
}
/**
 * Paired project-finance DSCR tiers sharing one explicit DSCR definition.
 */
export interface ProjectFinanceDscrTiers {
  /**
   * Minimum default DSCR floor in turns.
   */
  default_dscr: number;
  /**
   * Operative terms for the default DSCR test.
   */
  default_terms: TemplateCovenantTerms;
  /**
   * Exact denominator metric identifier shared by both tests.
   */
  denominator_metric_id: string;
  /**
   * Strictly higher DSCR threshold in turns triggering distribution lock-up.
   */
  lockup_dscr: number;
  /**
   * Operative terms for the distribution lock-up DSCR test.
   */
  lockup_terms: TemplateCovenantTerms;
  /**
   * Exact metric identifier shared by both default and lock-up DSCR tests.
   */
  metric_id: string;
}
/**
 * Covenant reports produced for one test date of a series evaluation.
 */
export interface DatedCovenantReports {
  /**
   * Test date the covenants were evaluated on.
   */
  as_of: _common.DateWire;
  /**
   * Source actual/projected classification carried forward from the observation row.
   */
  is_actual?: boolean | null;
  /**
   * Reports keyed by stable covenant instance key, in engine order.
   */
  reports: {
    [k: string]: _common.CovenantReport;
  };
}
/**
 * Typed covenant metric values observed or projected on one date.
 */
export interface DatedMetrics {
  /**
   * Covenant test date the metric values belong to.
   */
  date: _common.DateWire;
  /**
   * Optional actual/projected classification supplied by the source.
   */
  is_actual?: boolean | null;
  /**
   * Typed metric values keyed by exact non-blank metric identifier.
   */
  metrics: {
    [k: string]: _common.CovenantValue;
  };
}
