// Generated from the finstack-quant-statements JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  AllNodes,
  AmortizationSpec,
  AmountOrScalar,
  AntiDilutionPolicy,
  AssetDynamics,
  Attributes,
  BalanceSheetArticulation,
  BarrierCrossing,
  Bond,
  BondQuoteInput,
  BondRiskBasis,
  BootstrapParams,
  BoundKind,
  BoundsParams,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BuiltinCheckSpec,
  BumpConfig,
  BusinessDayConvention,
  CFKind,
  CalibrationParameter,
  CallPut,
  CallPutSchedule,
  CallRateModel,
  CapFloor,
  CapFloorVolType,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashReconciliation,
  CashSettlementMethod,
  CashSweepEvent,
  CashflowRepresentation,
  CashflowSpec,
  CellSource,
  CheckCategory,
  CheckComparison,
  CheckConfig,
  CheckFinding,
  CheckOutcome,
  CheckReport,
  CheckResult,
  CheckSeverity,
  CheckSuiteSpec,
  CheckSummary,
  ClearingStatus,
  CollateralAssetClass,
  CollateralEligibility,
  CommitmentFeeBase,
  CommitmentStep,
  ComparisonRounding,
  Compounding,
  ConsequenceApplication,
  ConsequenceApplicationOutcome,
  ConsequenceConflictPolicy,
  ConversionEvent,
  ConversionPolicy,
  ConversionSpec,
  ConvertibleBond,
  ConvertibleSettlement,
  CorporateBorrowingBaseSpec,
  CouponType,
  Covenant,
  CovenantBreach,
  CovenantConsequence,
  CovenantObservationBinding,
  CovenantScope,
  CovenantSpec,
  CovenantStatementUnit,
  CovenantType,
  CovenantValue,
  CovenantWaiver,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CsaSpec,
  CureBasis,
  CureRecord,
  CureRule,
  Currency,
  CurvePctParams,
  DateWire,
  DatedOpening,
  DayCount,
  DayCountContextState,
  DdtlSpec,
  DecimalWire,
  DilutionEvent,
  DistributionParams,
  DividendAdjustment,
  DrawEvent,
  DrawRepayEvent,
  DrawRepaySpec,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EligibleCollateralSchedule,
  EndogenousHazardSpec,
  EquityComparison,
  FadeToTargetParams,
  FeeStep,
  FeeTier,
  FiscalConfig,
  FixedCouponSpec,
  FixedLegSpec,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForecastBootstrapMode,
  ForecastFadeShape,
  ForecastSpec,
  ForecastStream,
  ForecastTrendMethod,
  FormulaCheckMode,
  FormulaCheckSpec,
  FxConversionRecord,
  GrowthPctParams,
  Id,
  ImMethodology,
  ImParameters,
  IndeterminatePolicy,
  IndeterminateReason,
  InstrumentPricingOverrides,
  InterestRateProcessSpec,
  InterestRateSwap,
  IssuePrice,
  LcEvent,
  LetterOfCreditSpec,
  LevelPaymentResetPolicy,
  LeverageHazardMap,
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  MakeWholeSpec,
  MarginStep,
  MarginTenor,
  MarketQuoteOverrides,
  Materiality,
  MaturityConflictRule,
  MaturityConstraints,
  McConfig,
  MeanRevertingParams,
  MertonBarrierType,
  MertonMcCalibrationSpec,
  MertonMcConfig,
  MertonModel,
  MetricPricingOverrides,
  MissingValueCheck,
  ModelConfig,
  Money,
  NodeSelection,
  NodeType,
  NonFiniteCheck,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  Notional,
  ObservationCutoff,
  OidEirSpec,
  OidPolicy,
  OptionType,
  OtcMarginSpec,
  OveradvancePolicy,
  OvernightCoupon,
  OvernightCouponConvention,
  OvernightIndexConstraintApplication,
  OvernightSpreadCompounding,
  OverrideParams,
  PayReceive,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodKind,
  PeriodPlan,
  PeriodScope,
  PiecewiseConstantCurve,
  PikMode,
  PikSchedule,
  PikToggle,
  PoolGranularity,
  PrepaymentApplicationOrder,
  PriceTrigger,
  ProceedsEvent,
  ProceedsSource,
  ProceedsSweepRule,
  ProjectedFixing,
  ProtectionWindow,
  RateConflictRule,
  RateOptionType,
  RateSpec,
  RetainedEarningsReconciliation,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RollRule,
  RoughHestonControls,
  RoundingMode,
  RunProvenance,
  SabrParameters,
  ScenarioPricingOverrides,
  ScheduledFee,
  SchemaVersion,
  SeasonalMode,
  SeasonalParams,
  SeedWire,
  SeriesAuthority,
  SettlementSource,
  SettlementType,
  ShortRateTreeModel,
  SignConventionCheck,
  SignConventionPolicy,
  SimmCreditClassification,
  SimmCreditSector,
  SpringingCondition,
  StepUpCouponSpec,
  StochasticToggle,
  StochasticUtilizationSpec,
  StubKind,
  Swaption,
  SweepConflictRule,
  TableColumn,
  TableColumnData,
  TableColumnRole,
  TableEnvelope,
  TailConfidenceF64Wire,
  Tenor,
  TenorUnit,
  TermLoan,
  TermLoanCovenantEvents,
  ThetaDayBasis,
  ThresholdDirection,
  ThresholdSchedule,
  ThresholdSource,
  ThresholdTest,
  ThresholdToggle,
  TimeSeriesParams,
  ToggleExerciseModel,
  UpfrontFee,
  UtilizationProcess,
  VarConfig,
  VarMethod,
  VmParameters,
  VolSurfaceExtrapolation,
  VolatilityModel,
  YieldBasis,
} from '../_common.js';

/**
 * A cap on the magnitude of one adjustment. The adjustment keeps its sign.
 * Each cap applies to its own adjustment only; it is not a shared basket.
 */
export type AdjustmentCap =
  | {
      /**
       * Non-negative limit: a scalar for a scalar target, money in the
       * target's currency for a monetary one.
       */
      amount: _common.AmountOrScalar;
      type: "absolute";
    }
  | {
      /**
       * When `base_node` is the target: size the cap against its reported
       * value (the default) or against the reported value plus every
       * earlier applied adjustment. Any other base node is always read at
       * its reported value.
       */
      base_mode?: CapBaseMode;
      /**
       * Node the cap is sized against; it must share the target's units.
       */
      base_node: string;
      /**
       * Non-negative decimal fraction of the base (0.30 for 30%). It may
       * exceed 1.
       */
      fraction: number;
      type: "reference";
    };
/**
 * How a self-referential cap base (where `base_node == target_node`) is
 * resolved each period.
 */
export type CapBaseMode = "reported" | "progressive";
/**
 * Defines how an adjustment value is derived.
 */
export type AdjustmentValue =
  | {
      /**
       * Map of period_id -> signed amount
       */
      amounts: {
        [k: string]: _common.AmountOrScalar;
      };
      type: "fixed";
    }
  | {
      /**
       * Signed decimal fraction to apply (0.05 for 5%)
       */
      fraction: number;
      /**
       * Node ID to reference (e.g., "revenue")
       */
      node_id: string;
      type: "fraction_of_node";
    };
/**
 * Selects which adjustments share an aggregate cap basket.
 */
export type BasketSelector =
  | {
      /**
       * Identifiers matching [`Adjustment::id`].
       */
      ids: string[];
      type: "adjustment_ids";
    }
  | {
      /**
       * Category labels matched against [`Adjustment::category`].
       */
      categories: string[];
      type: "categories";
    };
/**
 * Direction of a Monte Carlo threshold breach test.
 */
export type BreachDirection = "above" | "below";
/**
 * How capital-structure totals are converted into the reporting currency.
 *
 * Period-close conversion is the only supported policy. It must still be
 * chosen explicitly before instruments of more than one currency are
 * consolidated.
 */
export type CapitalFxPolicy = "period_end";
/**
 * Payment priority levels in the waterfall.
 */
export type PaymentPriority =
  | "fees"
  | "interest"
  | "amortization"
  | "reserve"
  | "mandatory_prepayment"
  | "voluntary_prepayment"
  | "sweep"
  | "equity";
/**
 * What moved a facility's pricing.
 */
export type LoanPricingSource = "pricing_grid" | "default_interest" | "covenant";
/**
 * Whether a refinancing happened, and why not.
 */
export type RefinancingStatus =
  "issued" | "gate_failed" | "gate_unavailable" | "maximum_too_small" | "not_callable" | "nothing_to_retire";
/**
 * The facilities a prepayment may repay.
 *
 * Eligibility is elected, never implied: either every eligible facility of
 * the structure (its term loans and revolvers), or the named ones.
 */
export type FacilitySelection =
  | "all_eligible"
  | {
      named: string[];
    };
/**
 * Instruments supported by company financial statement capital structures.
 *
 * This intentionally smaller union keeps the financial statement schema
 * focused on debt and its common interest-rate hedges. The payloads are
 * converted to the canonical valuations registry only when a model is
 * evaluated.
 */
export type FinancialStatementInstrument =
  | {
      spec: _common.Bond;
      type: "bond";
    }
  | {
      spec: _common.ConvertibleBond;
      type: "convertible_bond";
    }
  | {
      spec: _common.RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: _common.TermLoan;
      type: "term_loan";
    }
  | {
      spec: _common.InterestRateSwap;
      type: "interest_rate_swap";
    }
  | {
      spec: _common.CapFloor;
      type: "cap_floor";
    }
  | {
      spec: _common.Swaption;
      type: "swaption";
    };
/**
 * Pricing when the metric of a [`PricingGridSpec`] has no value.
 */
export type MissingMetric = "error" | "highest_tier";
/**
 * Limit of a [`RefinancingGate`]. A metric exactly on the limit passes.
 */
export type RefinancingLimit =
  | {
      at_most: number;
    }
  | {
      at_least: number;
    };
/**
 * What a prepayment costs the borrower.
 */
export type PrepaymentPrice = "at_par" | "call_schedule";
/**
 * One elected deduction from, or credit to, the excess-cash-flow measure.
 */
export type EcfTerm =
  | {
      /**
       * Node id or formula.
       */
      expression: string;
      type: "input";
    }
  | {
      type: "paid_cash_interest";
    }
  | {
      type: "paid_fees";
    }
  | {
      type: "paid_scheduled_principal";
    }
  | {
      type: "paid_voluntary_prepayment";
    };
/**
 * Trigger condition for an inline reserve cash trap.
 */
export type CashTrapTrigger =
  | {
      /**
       * Pre-waterfall CFADS/cash-measure node or formula in the waterfall currency.
       */
      cash_measure: string;
      /**
       * Minimum DSCR required to keep distributions open (positive finite turns).
       */
      threshold: number;
      type: "min_paid_dscr";
    }
  | {
      /**
       * Strict Boolean DSL expression (may not read same-period `cs.*`).
       */
      condition: string;
      type: "expression";
    };
/**
 * Target balance rule for a waterfall reserve account (such as a DSRA).
 */
export type ReserveTargetSpec =
  | {
      /**
       * Non-negative target amount.
       */
      amount: _common.Money;
      type: "fixed";
    }
  | {
      /**
       * Node id or formula evaluating to a non-negative amount in waterfall currency.
       */
      expression: string;
      type: "expression";
    }
  | {
      /**
       * Number of months of scheduled debt service to hold (e.g. `6` for a 6-month DSRA).
       */
      months: number;
      type: "months_of_debt_service";
    };
/**
 * Typed reason for a capital-structure evaluation warning.
 */
export type CapitalStructureWarning =
  | {
      /**
       * Negative amount that was floored, in the waterfall currency.
       */
      amount: number;
      kind: "negative_available_cash_floored";
      /**
       * Statement node supplying the available-cash amount.
       */
      node_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "interest_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "fee_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "principal_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Blocked cash amount in the waterfall currency (retained or swept).
       */
      amount: number;
      kind: "distribution_blocked";
      [k: string]: unknown;
    }
  | {
      kind: "revolver_exhausted";
      /**
       * Remaining uncovered cash deficit in the waterfall currency.
       */
      shortfall: number;
      [k: string]: unknown;
    };
/**
 * Whether a cell has a value, and if not, which kind of absence it is.
 */
export type CellStatus = "value" | "missing" | "masked" | "unavailable";
/**
 * What the figures of a period column cover.
 */
export type ColumnBasis = "period" | "ytd" | "ltm";
/**
 * What a text cell holding only a dash means.
 */
export type DashMeaning = "zero" | "missing";
/**
 * Why a cell has no value although its node and period are valid.
 *
 * An unavailable cell is not an error: the model is well formed and the run
 * continues. Invalid arithmetic, an invalid mask and unrepresentable money
 * are errors instead and fail the run.
 */
export type UnavailableReason =
  | "missing_mask"
  | "hidden_by_cutoff"
  | "missing_input"
  | "undefined_base"
  | "missing_forecast_base"
  | "missing_peer_shock"
  | "missing_fx_quote";
/**
 * Warning emitted during evaluation.
 */
export type EvalWarning =
  | {
      division_by_zero: {
        /**
         * Identifier of the node that triggered the warning.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        [k: string]: unknown;
      };
    }
  | {
      non_finite_value: {
        /**
         * Identifier of the node that produced the non-finite value.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        /**
         * The actual non-finite value, encoded as `"nan"`, `"inf"`, or `"-inf"`.
         */
        value: _common.NonFiniteF64Wire;
        [k: string]: unknown;
      };
    }
  | {
      capital_structure: {
        /**
         * Period in which the warning was raised.
         */
        period: string;
        /**
         * Typed reason and associated diagnostic values.
         */
        warning: CapitalStructureWarning;
        [k: string]: unknown;
      };
    }
  | {
      forecast_clipped: {
        /**
         * Identifier of the forecast node.
         */
        node_id: string;
        /**
         * Period whose published level was clipped.
         */
        period: string;
        /**
         * Level published after the bound, in the node's units.
         */
        published: number;
        /**
         * Level the forecast generated, in the node's units.
         */
        raw: number;
        [k: string]: unknown;
      };
    }
  | {
      gapped_sample: {
        /**
         * Name of the statistic.
         */
        function: string;
        /**
         * Identifier of the node whose statistic has gaps.
         */
        node_id: string;
        /**
         * Observations that had a value.
         */
        observations: number;
        /**
         * Period the statistic was computed for.
         */
        period: string;
        /**
         * Plan slots from the model start through the period.
         */
        slots: number;
        [k: string]: unknown;
      };
    };
/**
 * How one node's values combine over the source periods of a target period.
 */
export type RollupMethod = "sum" | "period_end" | "formula";
/**
 * Node value type classification.
 *
 * Determines whether a node represents monetary values (with a specific currency)
 * or scalar values (ratios, percentages, counts, etc.).
 */
export type NodeValueType =
  | {
      /**
       * Currency of the monetary value
       */
      currency: _common.Currency;
      type: "monetary";
      [k: string]: unknown;
    }
  | {
      type: "scalar";
      [k: string]: unknown;
    };
/**
 * Kind of a [`MappingFinding`].
 */
export type FindingCode = "negative_item" | "repeated_row" | "double_counted";
/**
 * What a positive amount of a statement node means at the pricing boundary.
 *
 * Serialized as `"inflow_positive"` / `"outflow_magnitude"`.
 */
export type FlowSign = "inflow_positive" | "outflow_magnitude";
/**
 * The method tag of a forecast specification.
 */
export type ForecastMethod =
  | "forward_fill"
  | "growth_pct"
  | "curve_pct"
  | "normal"
  | "log_normal"
  | "override"
  | "time_series"
  | "seasonal"
  | "fade_to_target"
  | "mean_reverting"
  | "bootstrap";
/**
 * Where a taxonomy item's figures come from.
 */
export type ItemStatus = "reported" | "derived" | "defined" | "no_data" | "missing";
/**
 * Whether a line item accumulates over a period or is a level at its end.
 */
export type ItemKind = "flow" | "stock";
/**
 * One row a total row is the total of: its label, or the label with an
 * occurrence or a sign.
 */
export type TotalChild = string | TotalChildRow;
/**
 * Unit of one row, where it differs from the mapping's.
 */
export type RowUnit = "scalar";
/**
 * Whether a metric can be computed.
 */
export type MetricStatus = "available" | "no_data" | "blocked";
/**
 * Unit type for metric values.
 */
export type UnitType = "percentage" | "currency" | "ratio" | "count" | "time_period";
/**
 * One named change to a financial model, applied atomically with the others in its batch.
 */
export type ModelEdit =
  | {
      edit: "add_node";
      /**
       * Complete node to add under its own `node_id`.
       */
      node: NodeSpec;
    }
  | {
      edit: "replace_node";
      /**
       * Complete replacement, stored in the original node's position.
       */
      node: NodeSpec;
    }
  | {
      edit: "remove_node";
      /**
       * Identifier of the node to remove.
       */
      node_id: _common.Id;
    }
  | {
      /**
       * Date the observation was published. `None` clears a stored date.
       */
      availability_date?: _common.DateWire | null;
      edit: "set_observation";
      /**
       * Node that takes the observation.
       */
      node_id: _common.Id;
      /**
       * Period of the model timeline the observation belongs to.
       */
      period: string;
      /**
       * Finite scalar, or `Money` in the node's currency.
       */
      value: _common.AmountOrScalar;
    }
  | {
      edit: "remove_observation";
      /**
       * Node that holds the observation.
       */
      node_id: _common.Id;
      /**
       * Period whose observation is removed.
       */
      period: string;
    }
  | {
      edit: "set_formula";
      /**
       * Statements DSL formula text.
       */
      formula: string;
      /**
       * Node that takes the formula.
       */
      node_id: _common.Id;
    }
  | {
      edit: "set_forecast";
      /**
       * Forecast method and parameters.
       */
      forecast: _common.ForecastSpec;
      /**
       * Node that takes the forecast.
       */
      node_id: _common.Id;
    }
  | {
      edit: "remove_forecast";
      /**
       * Node whose forecast is removed.
       */
      node_id: _common.Id;
    }
  | {
      edit: "set_where";
      /**
       * Node the predicate masks.
       */
      node_id: _common.Id;
      /**
       * Scalar DSL predicate.
       */
      predicate: string;
    }
  | {
      edit: "remove_where";
      /**
       * Node whose predicate is removed.
       */
      node_id: _common.Id;
    };
/**
 * Sign a line item normally carries.
 */
export type NormalSign = "positive" | "either";
/**
 * How a text cell writes a number: the thousands separator and the decimal
 * mark.
 */
export type NumberFormat = "comma_dot" | "dot_comma" | "space_comma";
/**
 * Which date of a half-open period `[start, end)` anchors its exported cell.
 *
 * Serialized and parsed as `"start"` / `"end"`. There is no default: every
 * dated export states its anchor.
 */
export type PeriodDateConvention = "start" | "end";
/**
 * How sure a [`RowSuggestion`] is.
 */
export type SuggestionStatus = "exact" | "repeated" | "ranked" | "none";
/**
 * One reported cell.
 */
export type SourceCell = number | string;
/**
 * Statement a line item is reported on.
 */
export type Statement = "income" | "balance" | "cash_flow" | "debt_service";

/**
 * Specification for a single adjustment (add-back or deduction).
 */
export interface Adjustment {
  /**
   * Optional cap on the adjustment amount
   */
  cap?: AdjustmentCap | null;
  /**
   * Category for grouping (optional)
   */
  category?: string | null;
  /**
   * Unique identifier for this adjustment
   */
  id: string;
  /**
   * Human-readable name (e.g., "Synergies", "Management Fees")
   */
  name: string;
  /**
   * How the adjustment value is calculated
   */
  value: AdjustmentValue;
}
/**
 * Shared aggregate cap across a group of adjustments.
 */
export interface AdjustmentBasketCap {
  /**
   * Aggregate limit on the summed magnitudes of member adjustments.
   */
  cap: AdjustmentCap;
  /**
   * Unique identifier for the shared basket.
   */
  id: string;
  /**
   * Human-readable label shown in the normalization bridge.
   */
  name: string;
  /**
   * Which adjustments share this basket's cap headroom.
   */
  selector: BasketSelector;
}
/**
 * One row of a normalization bridge.
 */
export interface AppliedAdjustment {
  /**
   * Target value through this adjustment: the period's `base_value` plus
   * the applied amounts of this and every earlier adjustment, in
   * declaration order. The last row's value equals the period's
   * `final_value`.
   */
  adjusted_value: _common.AmountOrScalar;
  /**
   * ID of the adjustment
   */
  adjustment_id: string;
  /**
   * The value the cap was sized against, for a reference cap.
   */
  cap_base?: _common.AmountOrScalar | null;
  /**
   * The non-negative limit on the adjustment's magnitude, when it has a
   * cap.
   */
  cap_limit?: _common.AmountOrScalar | null;
  /**
   * The signed amount applied after any cap
   */
  capped_amount: _common.AmountOrScalar;
  /**
   * Whether the cap reduced the amount
   */
  is_capped: boolean;
  /**
   * Name of the adjustment
   */
  name: string;
  /**
   * The signed amount before capping
   */
  raw_amount: _common.AmountOrScalar;
}
/**
 * Applied aggregate headroom and haircut summary for one shared cap basket in
 * a single reporting period.
 */
export interface AppliedBasketCap {
  /**
   * Signed sum of member applied amounts after individual and basket caps.
   */
  applied_total: _common.AmountOrScalar;
  /**
   * Identifier of the shared basket.
   */
  basket_id: string;
  /**
   * Value the basket cap was sized against, for a reference cap.
   */
  cap_base?: _common.AmountOrScalar | null;
  /**
   * Non-negative aggregate limit on member adjustment magnitudes.
   */
  cap_limit: _common.AmountOrScalar;
  /**
   * Non-negative magnitude haircut specifically imposed by this basket cap.
   */
  haircut: _common.AmountOrScalar;
  /**
   * Whether this basket cap reduced at least one member adjustment.
   */
  is_capped: boolean;
  /**
   * Display name of the shared basket.
   */
  name: string;
  /**
   * Signed sum of member raw amounts before individual or basket caps.
   */
  raw_total: _common.AmountOrScalar;
}
/**
 * Aggregated cashflows from capital structure instruments by period.
 *
 * Instances of this type are produced by the evaluator and exposed to the DSL
 * via the `cs.*` namespace. It keeps both per-instrument details and totals so
 * that downstream consumers can drill down or report aggregates.
 *
 * Monetary fields are stored as [`Money`] to preserve currency identity. The
 * component accessor returns raw `f64` amounts in the instrument's native
 * currency or the reporting currency for totals. Callers that need currency
 * metadata should inspect the underlying maps directly.
 */
export interface CapitalStructureCashflows {
  /**
   * Cash the waterfall had to allocate in each period: the value of
   * `WaterfallSpec.available_cash_node`, floored at zero (a negative pool
   * is reported as a `NegativeAvailableCashFloored` warning), in the
   * waterfall's currency.
   *
   * Only populated for periods in which a waterfall ran; empty for models
   * without a waterfall and for JSON written before this field existed.
   * Reconciles the period's uses:
   * `fees + cash interest + principal + prepayment premium + reserve funding +
   * equity_distribution + retained_cash == available_cash`.
   */
  available_cash?: {
    [k: string]: _common.Money;
  };
  /**
   * Map of instrument_id → (period_id → cashflow_type → amount)
   */
  by_instrument: {
    [k: string]: {
      [k: string]: CashflowBreakdown;
    };
  };
  /**
   * Why a period has no consolidated `totals`, when consolidation was
   * requested and could not be completed (for example a missing FX quote).
   * Per-instrument and native-currency values of the period are
   * unaffected.
   */
  consolidation_unavailable?: {
    [k: string]: string;
  };
  /**
   * Covenant breach snapshots recorded at the close of each evaluated period
   * when `CapitalStructureSpec::covenants` is configured.
   */
  covenant_breaches?: {
    [k: string]: _common.CovenantBreach[];
  };
  /**
   * Distress cash by period: recoveries, accrual paid on default and
   * protection payments, each with its instrument, native currency and
   * actual payment date, in schedule order.
   *
   * These amounts are outside scheduled debt service: they are no
   * interest, principal or fee amount and no waterfall claim, and they
   * change no principal. Their signed sum per instrument and period is the
   * breakdown's `distress_cash`, which the native-currency and reporting
   * totals carry. Only periods with a distress row have an entry.
   */
  distress_cash?: {
    [k: string]: DistressCashflow[];
  };
  /**
   * Residual cash distributed to equity per period: the cash left after
   * fees, interest and principal when `Equity` is the waterfall's terminal
   * priority, and zero when it is not.
   *
   * Only populated for periods in which a waterfall ran. With the
   * per-period allocations,
   * `fees + cash interest + principal + prepayment premium + reserve funding +
   * equity + retained == available cash` exactly.
   */
  equity_distribution?: {
    [k: string]: _common.Money;
  };
  /**
   * Every FX conversion applied to form the consolidated `totals`, by
   * period: the currency pair, the rate, the date it was read on and how
   * it was obtained. Empty when every instrument is in the reporting
   * currency.
   */
  fx_conversions?: {
    [k: string]: _common.FxConversionRecord[];
  };
  /**
   * What each configured prepayment requested, paid and left unpaid in
   * each period, in the waterfall's priority order.
   *
   * Only populated for periods in which a waterfall with a prepayment
   * priority ran. An unpaid amount is not carried forward: a prepayment
   * request is not a dated contractual obligation.
   */
  prepayments?: {
    [k: string]: PrepaymentOutcome[];
  };
  /**
   * Loan pricing changes decided at the close of each period: pricing-grid
   * tiers, default interest and covenant rate increases. Each takes effect
   * on its own later date. Only periods with a change have an entry.
   */
  pricing_changes?: {
    [k: string]: LoanPricingChange[];
  };
  /**
   * What became of each refinancing, in the period that contains its date.
   */
  refinancings?: {
    [k: string]: RefinancingOutcome[];
  };
  /**
   * Reporting currency used for `totals` (if populated)
   */
  reporting_currency?: _common.Currency | null;
  /**
   * Closing reserve account balances by reserve id and period (for example
   * `"dsra"`). Populated only when `WaterfallSpec::reserves` is non-empty.
   */
  reserve_balances?: {
    [k: string]: {
      [k: string]: _common.Money;
    };
  };
  /**
   * Total cash deposited into reserve accounts (replenishment plus trapped
   * cash retained in reserves) in each period, in the waterfall currency.
   */
  reserve_funding?: {
    [k: string]: _common.Money;
  };
  /**
   * Total cash released from reserve accounts (debt-service draws plus
   * excess releases) in each period, in the waterfall currency.
   */
  reserve_release?: {
    [k: string]: _common.Money;
  };
  /**
   * Residual cash the company retains per period: the cash left after the
   * payment stack when `Equity` is not a priority, and zero when it is.
   *
   * Only populated for periods in which a waterfall ran.
   */
  retained_cash?: {
    [k: string]: _common.Money;
  };
  /**
   * Total dynamic revolving-credit liquidity draws funded by the waterfall
   * in each period, in the waterfall currency.
   *
   * Populated only for periods in which a waterfall with
   * `revolver_liquidity` ran; zero when no draw was needed.
   */
  revolver_draws?: {
    [k: string]: _common.Money;
  };
  /**
   * Total cashflows across all instruments in the reporting currency (if available)
   */
  totals?: {
    [k: string]: CashflowBreakdown;
  };
  /**
   * Totals bucketed by native instrument currency
   */
  totals_by_currency?: {
    [k: string]: {
      [k: string]: CashflowBreakdown;
    };
  };
}
/**
 * Breakdown of cashflows by type for a single period.
 *
 * Outflow-like fields such as interest, fees, and principal payments are
 * stored as positive amounts representing debt service paid or accrued during
 * the period.
 *
 * Interest expense is split into cash and PIK components for visibility
 * into non-cash interest accrual. Use `interest_expense_total()` for the
 * combined value. All monetary fields use the Money type for currency safety.
 *
 * Interest *expense* and interest *income* are tracked separately rather than
 * as one signed field: a two-leg instrument (an interest-rate swap) can net to
 * a receipt in a period — a pay-fixed hedge is in the money whenever the
 * floating leg exceeds the fixed leg — and a receipt is not debt service. The
 * waterfall allocates cash against expense claims, so folding a receipt into
 * `interest_expense_cash` as a negative claim would corrupt pro-rata
 * allocation. See [`Self::net_interest_expense_cash`] for the combined view.
 */
export interface CashflowBreakdown {
  /**
   * Contractual cash interest earned through the period close and due
   * after it (liability), from the instrument's own earning terms. Interest
   * already due and unpaid is `interest_arrears`, not part of this amount.
   * Hedge-leg accrual valuation is outside the debt-service contract and is zero.
   */
  accrued_interest: _common.Money;
  /**
   * Revolving-credit facility commitment in force at the period close
   * (`0` before issue or on/after maturity). `Some` on evaluator-produced
   * breakdowns of a revolving credit facility.
   */
  commitment?: _common.Money | null;
  /**
   * Outstanding debt balance at period end
   */
  debt_balance: _common.Money;
  /**
   * Signed distress cash that settled in the period: recoveries, accrual
   * paid on default and protection payments, in the company's cash
   * perspective (a receipt positive, a payment negative). It is outside
   * scheduled debt service: it is no interest, principal or fee amount,
   * no waterfall claim, and changes no principal. The dated rows are in
   * [`CapitalStructureCashflows::distress_cash`]. `Some` on
   * evaluator-produced breakdowns.
   */
  distress_cash?: _common.Money | null;
  /**
   * Fee cash the company received in the period: a rebate of a fee it
   * paid. A receipt, reported apart from `fees` and never a waterfall
   * claim. Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  fee_rebates?: _common.Money | null;
  /**
   * Fees (commitment fees, etc.)
   */
  fees: _common.Money;
  /**
   * Principal established by funding that took effect in the period:
   * draws and issuance at their explicit principal effect, whatever cash
   * was received. `Some` on evaluator-produced breakdowns of a borrowing.
   */
  funding_principal?: _common.Money | null;
  /**
   * Signed company cash of the funding rows that settled in the period:
   * positive for proceeds received (net of any discount), negative for
   * cash paid. It is the cash, not the principal it establishes. `Some`
   * on evaluator-produced breakdowns of a borrowing.
   */
  funding_proceeds?: _common.Money | null;
  /**
   * Cash interest already due and still unpaid at the period close:
   * overdue arrears carried as a claim into the next period. It is separate
   * from `accrued_interest`, which is interest earned but not yet due.
   * Positive amount in the breakdown's currency. Always `Some` on
   * breakdowns produced by the evaluator or the waterfall; `None` on
   * hand-built breakdowns.
   */
  interest_arrears?: _common.Money | null;
  /**
   * Cash interest payments (coupons, floating resets)
   */
  interest_expense_cash: _common.Money;
  /**
   * PIK (payment-in-kind) interest accrued but not paid in cash
   */
  interest_expense_pik: _common.Money;
  /**
   * Net cash interest **received** during the period.
   *
   * Includes net hedge receipts and receipts from negative-rate debt coupons.
   * Stored as a positive amount, like the
   * outflow-oriented fields, and reported through the `cs.interest_income`
   * namespace.
   *
   * `None` means that no income leg applies. Read it via
   * [`Self::interest_income_cash_or_zero`] when a currency-preserving zero
   * is more convenient than an optional value.
   */
  interest_income_cash?: _common.Money | null;
  /**
   * Letters of credit outstanding at the period close on a revolving
   * credit facility. `Some` on evaluator-produced breakdowns of a
   * revolving credit facility.
   */
  lc_outstanding?: _common.Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `MandatoryPrepayment` priority (`WaterfallSpec.mandatory_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  mandatory_prepayment?: _common.Money | null;
  /**
   * Original issue discount and upfront fees amortized in the period, a
   * non-cash financing cost apart from `interest_expense_cash` and
   * `interest_expense_pik`. Term loans follow the effective-interest method;
   * a revolver spreads its upfront fee evenly over the commitment. Outside
   * the waterfall. `Some` on evaluator-produced breakdowns of a term loan or
   * revolver.
   */
  oid_amortization?: _common.Money | null;
  /**
   * Unamortized discount and upfront fees written off in the period because
   * a term loan was prepaid or either facility ended early. Non-cash. A part
   * prepayment writes off the share of principal it repaid. With
   * `prepayment_premium` it is the loss on extinguishment. `Some` as for
   * `oid_amortization`.
   */
  oid_write_off?: _common.Money | null;
  /**
   * Outstanding debt balance at period start, before this period's draws,
   * repayments and PIK capitalization. Positive amount in the breakdown's
   * currency. On `totals` it is the sum across instruments.
   *
   * Always `Some` on breakdowns produced by the evaluator. `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  opening_balance?: _common.Money | null;
  /**
   * Call premium paid in cash with the period's prepayments, above the
   * principal they repaid. It is part of neither `principal_payment` nor
   * interest expense. Zero when no premium was owed, and negative when a
   * refinancing called the debt below par. Same currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  prepayment_premium?: _common.Money | null;
  /**
   * Face already paid for whose reduction takes effect after the period
   * close. It is still part of `debt_balance` and is reserved from further
   * prepayment until then. Positive amount in the breakdown's currency;
   * `Some` on evaluator-produced breakdowns.
   */
  principal_advance_reserve?: _common.Money | null;
  /**
   * Scheduled principal cash due and still unpaid at the period close,
   * carried as a claim into the next period. It is a cash obligation
   * separate from `debt_balance`, which follows the contract's effective
   * dates whether or not the cash was paid. Positive amount in the
   * breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_arrears?: _common.Money | null;
  /**
   * Principal repayments (amortization, maturity)
   */
  principal_payment: _common.Money;
  /**
   * Scheduled principal cash whose face reduction is already effective
   * and whose payment falls due after the period close: owed, not yet
   * due. `debt_balance` is already net of that face. Positive amount in
   * the breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_pending?: _common.Money | null;
  /**
   * Principal cash the company received back in the period: a refund of a
   * repayment. A receipt, reported apart from `principal_payment`; the
   * balance moves only through the row's explicit principal effect.
   * Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  repayment_refunds?: _common.Money | null;
  /**
   * Dynamic liquidity draw funded by the waterfall on a revolving credit
   * facility in this period (`0` when no dynamic draw occurred). `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  revolver_draw?: _common.Money | null;
  /**
   * Scheduled cash interest that fell due in the period under the
   * borrowing's contractual schedule, recognized once on its due date
   * whether or not it was paid. It excludes PIK, fees, arrears settled
   * from an earlier period and hedge flows. Positive amount in the
   * breakdown's currency. `Some` on evaluator-produced breakdowns of a
   * borrowing; `None` for a hedge and on hand-built breakdowns.
   */
  scheduled_cash_interest_due?: _common.Money | null;
  /**
   * Part of `principal_payment` paid against the instrument's own
   * contractual schedule: amortization, maturity redemption,
   * schedule-embedded prepayments and revolver repayments, including
   * scheduled principal carried in arrears from an earlier period. Under a
   * waterfall this is the cash allocated at the `Amortization` priority.
   * Positive amount in the breakdown's currency.
   *
   * The four principal components
   * (`scheduled_principal`, `mandatory_prepayment`, `sweep_prepayment`,
   * `voluntary_prepayment`) sum to `principal_payment`. Always `Some` on
   * breakdowns produced by the evaluator or the waterfall; `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  scheduled_principal?: _common.Money | null;
  /**
   * Scheduled principal that fell due in the period under the borrowing's
   * contractual schedule (amortization and maturity), recognized once on
   * its due date whether or not it was paid. It excludes prepayments,
   * sweeps, arrears settled from an earlier period and advance payments.
   * Same sign, currency and absence rule as
   * [`Self::scheduled_cash_interest_due`].
   */
  scheduled_principal_due?: _common.Money | null;
  /**
   * Part of `principal_payment` paid by the excess-cash-flow sweep at the
   * waterfall's `Sweep` priority. Zero when no waterfall ran. Same sign,
   * currency and absence rule as [`Self::scheduled_principal`].
   */
  sweep_prepayment?: _common.Money | null;
  /**
   * Discount and upfront fees not yet amortized or written off at the period
   * close: the amount by which the carrying value of the debt is below
   * `debt_balance`. `Some` as for `oid_amortization`.
   */
  unamortized_oid?: _common.Money | null;
  /**
   * Undrawn borrowing capacity at the period close:
   * `max(commitment - debt_balance - lc_outstanding, 0)`. `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  undrawn_capacity?: _common.Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `VoluntaryPrepayment` priority (`WaterfallSpec.voluntary_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  voluntary_prepayment?: _common.Money | null;
}
/**
 * One distress cash amount of a capital-structure instrument.
 *
 * Distress cash is a recovery, an accrual paid on default or a protection
 * payment. It is reported separately from scheduled debt service.
 */
export interface DistressCashflow {
  /**
   * Signed cash in the company's perspective and the instrument's native
   * currency: a receipt is positive and a payment is negative.
   */
  amount: _common.Money;
  /**
   * Capital-structure identifier of the instrument.
   */
  instrument_id: string;
  /**
   * The cashflow kind: `recovery`, `accrued_on_default` or
   * `protection_payment`.
   */
  kind: _common.CFKind;
  /**
   * Actual payment date of the cash.
   */
  payment_date: _common.DateWire;
}
/**
 * What one prepayment priority requested and paid in a period.
 */
export interface PrepaymentOutcome {
  /**
   * The part of `unpaid` carried as arrears into the next period: all of
   * it for a sweep with a dated payment obligation, zero otherwise (an
   * unpaid amount without one is reported, not carried).
   */
  carried: _common.Money;
  /**
   * The prepayment priority: mandatory prepayment, voluntary prepayment
   * or sweep.
   */
  kind: PaymentPriority;
  /**
   * Elected loans with principal outstanding that were skipped because their
   * call schedule has no provision in force on the payment date.
   */
  not_callable?: string[];
  /**
   * Principal repaid: the request limited by the eligible principal net of
   * reserves and by the cash the earlier priorities left, which must also
   * pay `premium`.
   */
  paid: _common.Money;
  /**
   * Call premium paid in cash on top of `paid`, each loan's rounded to the
   * currency's minor unit. Zero for a prepayment at par.
   */
  premium: _common.Money;
  /**
   * Principal the priority requested: the mandatory or voluntary amount, or
   * the sweep fraction of positive excess cash flow.
   */
  requested: _common.Money;
  /**
   * `requested - paid`.
   */
  unpaid: _common.Money;
}
/**
 * Pricing one source sets on a facility from a date, until its next change.
 *
 * The amounts of different sources add up.
 */
export interface LoanPricingChange {
  /**
   * Commitment fee this source adds to a revolver's own, in basis points.
   */
  commitment_fee_delta_bp: _common.DecimalWire;
  /**
   * First day of the new pricing.
   */
  effective_date: _common.DateWire;
  /**
   * Capital-structure identifier of the facility.
   */
  instrument_id: string;
  /**
   * Margin this source adds to the loan's own, in basis points. Zero once the
   * source no longer applies.
   */
  margin_delta_bp: _common.DecimalWire;
  /**
   * What moved the pricing.
   */
  source: LoanPricingSource;
}
/**
 * What became of one refinancing on its date.
 *
 * The amounts are zero unless the status says that the replacement was issued.
 */
export interface RefinancingOutcome {
  /**
   * Refinancing date: the replacement's issue date.
   */
  date: _common.DateWire;
  /**
   * Upfront fees of the replacement, paid from the proceeds.
   */
  fees: _common.Money;
  /**
   * Gate metric at the previous close, when there is a gate and a value.
   */
  gate_value?: number | null;
  /**
   * Principal of the replacement.
   */
  issued: _common.Money;
  /**
   * Proceeds left for the company: the new money, and any part of a cent by
   * which the issue was rounded up.
   */
  new_money: _common.Money;
  /**
   * Call premium paid from the proceeds, negative for a call below par.
   */
  premium: _common.Money;
  /**
   * Principal of the retired debt paid from the proceeds.
   */
  principal_repaid: _common.Money;
  /**
   * Cash raised, after the replacement's discount and before its upfront fees.
   */
  proceeds: _common.Money;
  /**
   * Id of the replacement.
   */
  replacement: string;
  /**
   * Id of the retired debt.
   */
  retires: string;
  /**
   * Whether it happened.
   */
  status: RefinancingStatus;
  /**
   * Principal due on the date that the proceeds did not cover. It stays an
   * ordinary claim on the company's cash.
   */
  uncovered: _common.Money;
}
/**
 * Closed-loop maintenance covenant package attached to a [`CapitalStructureSpec`](crate::types::CapitalStructureSpec).
 *
 * Each period is evaluated in two DAG-safe passes (pre-waterfall, waterfall,
 * post-waterfall); after Pass 2 completes and all statement and `cs.*` metrics
 * are final, the engine evaluates maintenance covenants at period close.
 * Uncured breaches past their cure deadline apply their contractual
 * consequences starting in the next period without creating
 * any same-period circularity.
 */
export interface CapitalStructureCovenantsSpec {
  /**
   * Explicit statement node bindings for every metric, denominator, and
   * springing condition referenced by `specs`.
   */
  bindings: {
    [k: string]: _common.CovenantObservationBinding;
  };
  /**
   * Agreement-specified policy governing competing breach consequences.
   */
  conflict_policy: _common.ConsequenceConflictPolicy;
  /**
   * Eligible facilities (term loans and/or revolvers) that receive
   * instrument-level consequences (`RateIncrease`, `DrawStop`,
   * `AccelerateMaturity`, `Default`).
   */
  consequence_targets: FacilitySelection;
  /**
   * Whether uncured breaches automatically enforce their consequences on
   * subsequent periods. Defaults to `true`.
   */
  enforce_consequences?: boolean;
  /**
   * Financial and operational covenant specifications tested each period.
   */
  specs: _common.CovenantSpec[];
  /**
   * Optional lender waivers and threshold amendments.
   */
  waivers?: _common.CovenantWaiver[];
}
/**
 * Capital structure specification.
 */
export interface CapitalStructureSpec {
  /**
   * Optional closed-loop maintenance covenant package evaluated at period close
   */
  covenants?: CapitalStructureCovenantsSpec | null;
  /**
   * Debt instruments (bonds, loans, swaps)
   */
  debt_instruments?: DebtInstrumentSpec[];
  /**
   * Optional extra margin while a facility is in default.
   */
  default_rate?: DefaultRateSpec | null;
  /**
   * Optional FX conversion policy override.
   *
   * Required to consolidate instruments of more than one currency: there
   * is no default. `period_end` converts each period's native-currency
   * totals on the inclusive period-close date.
   */
  fx_policy?: CapitalFxPolicy | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Margin grids that reprice loans on a metric of the borrower, read at each
   * period close. A facility can be in one grid only.
   */
  pricing_grids?: PricingGridSpec[];
  /**
   * New debt that retires old debt on a date. The replacement is one of
   * `debt_instruments` and is issued only if its refinancing goes ahead.
   */
  refinancings?: RefinancingSpec[];
  /**
   * Optional reporting currency override for capital structure totals
   */
  reporting_currency?: _common.Currency | null;
  /**
   * Optional waterfall specification for dynamic cash flow allocation
   */
  waterfall?: WaterfallSpec | null;
}
/**
 * Debt instrument specification.
 *
 * An identifier paired with a supported financial-statement instrument.
 */
export interface DebtInstrumentSpec {
  /**
   * Instrument identifier (key within the capital structure).
   */
  id: string;
  /**
   * Tagged instrument payload: `{"type": "...", "spec": {...}}`.
   */
  spec: FinancialStatementInstrument;
}
/**
 * Extra margin while a facility is in default.
 *
 * A facility is in default at a period close when the waterfall leaves fees,
 * interest or principal of its own due and unpaid, or, if elected, when an
 * uncured covenant breach has the `default` consequence. The margin applies to
 * the whole principal from the next day and ends the day after a close at which
 * the default is cured. On a term loan each change waits for the next interest
 * period. It adds to a pricing grid and to a covenant's rate increase.
 */
export interface DefaultRateSpec {
  /**
   * Term loans and deterministic revolvers that charge default interest.
   */
  facilities: FacilitySelection;
  /**
   * Extra margin in basis points, positive (`200` is 2%).
   */
  margin_step_bp: _common.DecimalWire;
  /**
   * Whether an uncured breach with the `default` consequence also charges it.
   * Needs covenants that enforce their consequences on the facility.
   */
  on_covenant_default?: boolean;
}
/**
 * Margin and commitment fee that follow a metric of the borrower, such as its
 * leverage.
 *
 * The metric is read at each period close. The first tier with
 * `metric <= max_threshold` applies, so a metric exactly on a threshold gets
 * that threshold's tier. The new pricing starts with the first interest period
 * that begins after the close and at least `delivery_days` after it, and holds
 * until a later close selects another tier.
 *
 * A tier takes effect only on a date in the forecast. Interest of actual periods
 * follows the loan's own terms.
 */
export interface PricingGridSpec {
  /**
   * Calendar days from the last day of the period until the borrower delivers its
   * compliance certificate. The new tier cannot start earlier.
   */
  delivery_days?: number;
  /**
   * Term loans and deterministic revolvers the grid prices. A facility can be
   * in one grid only.
   */
  facilities: FacilitySelection;
  /**
   * Node or formula, in the units of the thresholds (for example `4.2` for 4.2x
   * leverage). It may read this period's `cs.*` amounts. A ratio written with
   * `ratio(...)` has no value for a non-positive denominator; one written with
   * `/` turns negative and selects the lowest tier.
   */
  metric: string;
  /**
   * What to do when the metric has no value at a close.
   */
  missing_metric?: MissingMetric;
  /**
   * Tiers in ascending order of `max_threshold`. The last tier has no
   * threshold and takes every higher value.
   *
   * @minItems 1
   */
  tiers: [PricingTier, ...PricingTier[]];
}
/**
 * One tier of a [`PricingGridSpec`].
 */
export interface PricingTier {
  /**
   * Change to a revolver's commitment fee on undrawn amounts, in basis points
   * per annum. The resulting fee is floored at zero. Term loans ignore it.
   */
  commitment_fee_delta_bp?: _common.DecimalWire;
  /**
   * Change to the margin the loan states, in basis points (`-25` is 0.25% less).
   * It is measured against the loan's own margin, not the previous tier.
   */
  margin_delta_bp: _common.DecimalWire;
  /**
   * Highest metric value of the tier, inclusive. `None` on the last tier only.
   */
  max_threshold?: number | null;
}
/**
 * New debt that retires one old debt in full, if the borrower qualifies.
 *
 * The replacement is an ordinary debt instrument of the capital structure,
 * written in full. Its issue date is the refinancing date and its principal is a
 * maximum: the engine issues only what is needed, and nothing before that date or
 * when the refinancing does not happen.
 *
 * On the retired debt's maturity the replacement pays the final principal. On an
 * earlier date the retired debt ends there: its remaining principal, its call
 * premium and the interest earned so far fall due. The replacement pays the
 * principal and the premium, and the company pays the interest from its own cash.
 */
export interface RefinancingSpec {
  /**
   * Test the borrower must pass. Without one the refinancing always goes ahead.
   */
  gate?: RefinancingGate | null;
  /**
   * Cash to raise on top of the refinancing, in the replacement's currency. It
   * joins the period's cash pool.
   */
  new_money?: _common.Money | null;
  /**
   * Id of the new debt: a bond, or a term loan funded in one draw. It is in the
   * currency of the retired debt.
   */
  replacement: string;
  /**
   * Id of the debt to repay: a term loan, a bond or a deterministic revolver.
   */
  retires: string;
}
/**
 * The test a borrower must pass to refinance.
 */
export interface RefinancingGate {
  /**
   * Limit in the units of `metric`.
   */
  limit: RefinancingLimit;
  /**
   * Node or formula read at the close of the period before the refinancing. It
   * may read that period's `cs.*` amounts.
   */
  metric: string;
}
/**
 * Waterfall specification for dynamic cash flow allocation.
 *
 * Defines the priority of payments and sweep mechanics for capital structure.
 *
 * Payment priorities and optional sweep / PIK controls model common leveraged
 * finance behavior where scheduled debt service, excess cash flow sweeps, and
 * equity leakage compete for the same cash pool.
 *
 * # Limitations
 *
 * - **Payment classes.** When `payment_classes` is empty, allocation within a
 *   category is single-class pro-rata (today's behavior). When classes are
 *   set, each category walks unique ranks and allocates pro-rata inside a
 *   class before the next class sees remaining cash.
 * - **Original issue discount (OID) accretion is not modeled.** A prepayment
 *   is made at par or at the loan's call price, as [`PrepaymentPrice`] elects.
 */
export interface WaterfallSpec {
  /**
   * Formula or node reference for the cash available to allocate.
   *
   * This is the cash pool **before debt service**: cash before the fees,
   * interest, amortization and prepayments this waterfall allocates. Point
   * it at a standalone cash or free-cash-flow node (`cash`,
   * `cash_available`, `free_cash_flow`). It may not depend on any
   * same-period `cs` component, directly or through the formulas and masks
   * of the nodes it names: every such component is an output of this
   * waterfall. A prior period read with `lag(...)` is allowed.
   *
   * A negative pool is a funding shortfall: it is reported and nothing is
   * allocated. The cash left after the payment stack is an equity
   * distribution when `Equity` is the terminal priority and retained cash
   * when `Equity` is absent.
   */
  available_cash_node: string;
  /**
   * Optional boolean gate controlling whether residual cash may be
   * distributed to equity. Requires `Equity` in `priority_of_payments`.
   */
  distribution_gate?: DistributionGateSpec | null;
  /**
   * Excess Cash Flow (ECF) sweep specification.
   * This specification and the `Sweep` payment priority must be supplied together.
   */
  ecf_sweep?: EcfSweepSpec | null;
  /**
   * The mandatory prepayment: its amount, eligible facilities and price.
   *
   * Supplied together with `MandatoryPrepayment` in
   * `priority_of_payments`: neither is valid without the other.
   */
  mandatory_prepayment?: PrepaymentSpec | null;
  /**
   * Optional minimum cash reserve held before prepayments, sweeps, and
   * equity distributions: a node ID or inline formula in the waterfall
   * currency. Must be finite and non-negative and may not depend on a
   * same-period `cs` component.
   */
  minimum_cash_node?: string | null;
  /**
   * Payment classes for intra-category seniority (e.g. 1L then 2L).
   *
   * Empty means one implicit class: today's single-class pro-rata. When
   * non-empty, every contractual instrument must appear in exactly one
   * class, ranks and ids must be unique, and allocation walks rank order.
   */
  payment_classes?: PaymentClassSpec[];
  /**
   * PIK toggle specification for switching between cash and PIK interest
   */
  pik_toggle?: PikToggleSpec | null;
  /**
   * Priority order of payments (default: Fees > Interest > Amortization > Equity).
   * Include each prepayment priority explicitly alongside its sizing configuration.
   */
  priority_of_payments?: PaymentPriority[];
  /**
   * Event-driven mandatory proceeds sweeps (asset sales, debt/equity
   * issuance, insurance/condemnation recoveries, extraordinary receipts)
   * executed at [`PaymentPriority::MandatoryPrepayment`] alongside (or
   * instead of) [`mandatory_prepayment`](Self::mandatory_prepayment).
   */
  proceeds_sweeps?: StatementProceedsSweepSpec[];
  /**
   * Reserve accounts (e.g. DSRA, cash-trap accounts) funded, drawn, or
   * released at the `Reserve` priority rung.
   *
   * Supplied together with `PaymentPriority::Reserve` in
   * `priority_of_payments`: neither is valid without the other.
   */
  reserves?: ReserveSpec[];
  /**
   * Optional dynamic revolving-credit liquidity plug that auto-draws to
   * cover cash shortfalls / minimum-cash deficits and auto-repays drawn
   * revolvers from excess cash above `minimum_cash_node`.
   */
  revolver_liquidity?: RevolverLiquiditySpec | null;
  /**
   * The voluntary prepayment: its amount, eligible facilities and price.
   *
   * Supplied together with `VoluntaryPrepayment` in
   * `priority_of_payments`: neither is valid without the other.
   */
  voluntary_prepayment?: PrepaymentSpec | null;
}
/**
 * Conditional gate controlling whether residual cash may be distributed to equity.
 *
 * In each period with residual cash after the payment stack, `condition` is
 * evaluated as a strict Boolean expression (truthiness is never inferred).
 * When `true`, residual cash flows to `Equity`; when `false`, distributions
 * are blocked and residual cash is either swept to `trap_sweep_facilities`
 * (if set) or retained on the balance sheet in `retained_cash`.
 */
export interface DistributionGateSpec {
  /**
   * Strict Boolean DSL expression (e.g., `"lag(dscr, 1) >= 1.25"`).
   * May not depend on a same-period `cs` component.
   */
  condition: string;
  /**
   * Optional facilities to sweep trapped cash into when the gate is closed.
   * When `None`, trapped cash stays in `retained_cash`.
   */
  trap_sweep_facilities?: FacilitySelection | null;
  /**
   * What a loan repaid from blocked cash costs. The premium comes out of the
   * blocked cash. Required when an elected term loan has a call schedule and
   * invalid without `trap_sweep_facilities`.
   */
  trap_sweep_price?: PrepaymentPrice | null;
}
/**
 * Excess Cash Flow (ECF) sweep specification.
 *
 * The agreement's formula is elected in full: a cash measure, each
 * deduction and each credit. Nothing is deducted automatically.
 *
 * ```text
 * ECF     = cash_measure - Σ deductions + Σ credits
 * request = sweep_fraction × ECF   when ECF is positive, otherwise zero
 * ```
 *
 * The request is principal, paid from the cash the earlier priorities left, up
 * to the eligible principal net of reserves. `price` elects whether a call
 * premium is paid on top. It is sized, paid and applied
 * to principal in the same reporting period.
 *
 * # References
 *
 * - Fixed-income and leverage context: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
 */
export interface EcfSweepSpec {
  /**
   * Formula or node for the agreement's cash measure before deductions
   * (for example `ebitda`), in the waterfall currency. Signed and finite.
   * It may not depend on a same-period `cs` component.
   */
  cash_measure: string;
  /**
   * Amounts added to the cash measure, each elected explicitly.
   */
  credits?: EcfTerm[];
  /**
   * Amounts subtracted from the cash measure, each elected explicitly.
   */
  deductions?: EcfTerm[];
  /**
   * The facilities the sweep may repay.
   */
  facilities: FacilitySelection;
  /**
   * Days from the close of the measured period to the date the sweep is
   * due. When set, the amount measured in a period is a dated obligation:
   * it is paid in the period that contains its due date, and what cash or
   * eligible principal cannot pay is carried as arrears and paid first at
   * the next sweep. `0` is due at the close of the measured period. When
   * omitted the sweep is paid in the period it is measured and an unpaid
   * amount is reported, not carried.
   */
  payment_lag_days?: number | null;
  /**
   * What a repaid loan costs. Required when an elected term loan has a call
   * schedule; a loan without one, and a revolver, is repaid at par either way.
   */
  price?: PrepaymentPrice | null;
  /**
   * Optional metric-driven step-down schedule (for example 50% sweep
   * stepping down to 25% at 4.0x leverage and 0% at 3.5x). When set, the
   * matching tier's fraction overrides `sweep_fraction`; values above
   * every tier keep `sweep_fraction`.
   */
  step_down?: EcfStepDownSpec | null;
  /**
   * Fraction of positive ECF to sweep: a decimal in `[0, 1]` (0.5 for 50%).
   */
  sweep_fraction: number;
}
/**
 * Metric-driven step-down schedule for an excess-cash-flow sweep.
 *
 * The step-down metric (either an explicit pre-waterfall `metric` expression
 * or the built-in DAG-safe `pre_sweep_leverage` ratio) is evaluated each
 * period and compared against `tiers` in ascending `max_threshold` order. The
 * first tier satisfying `metric <= tier.max_threshold` supplies the effective
 * sweep fraction; values strictly above the highest tier use
 * [`EcfSweepSpec::sweep_fraction`].
 */
export interface EcfStepDownSpec {
  /**
   * Node reference or formula (for example `"lag(first_lien_net_leverage, 1)"`).
   * Must evaluate to a finite number and may not depend on a same-period `cs`
   * component. Required unless `pre_sweep_leverage` is set; must be empty
   * when `pre_sweep_leverage` is set.
   */
  metric?: string;
  /**
   * Built-in DAG-safe pre-sweep leverage metric evaluated inline at the
   * `Sweep` rung. Mutually exclusive with `metric`.
   */
  pre_sweep_leverage?: PreSweepLeverageSpec | null;
  /**
   * Non-empty tiers ordered strictly ascending by `max_threshold`.
   *
   * @minItems 1
   */
  tiers: [EcfSweepTier, ...EcfSweepTier[]];
}
/**
 * Built-in DAG-safe pre-sweep leverage ratio (`pre_sweep_debt / eval(denominator)`).
 *
 * Evaluated inline at the `Sweep` rung from each selected facility's remaining
 * economic principal prior to the sweep divided by `denominator`, avoiding
 * same-period circularity in the statement graph.
 */
export interface PreSweepLeverageSpec {
  /**
   * Node reference or formula for the denominator (for example `"ebitda"` or
   * `"ltm_ebitda"`), in the waterfall currency. May not depend on a
   * same-period `cs` component.
   */
  denominator: string;
  /**
   * Facilities whose pre-sweep economic principal balance forms the numerator.
   */
  facilities: FacilitySelection;
}
/**
 * One threshold rung of an excess-cash-flow step-down schedule.
 */
export interface EcfSweepTier {
  /**
   * Inclusive upper bound on the step-down metric (e.g. `3.5` for 3.5x
   * leverage). Tiers must be strictly ascending.
   */
  max_threshold: number;
  /**
   * Fraction of positive ECF to sweep when this tier matches: a decimal
   * in `[0, 1]` (`0.25` for 25%).
   */
  sweep_fraction: number;
}
/**
 * A mandatory or voluntary prepayment.
 */
export interface PrepaymentSpec {
  /**
   * Formula or node for the principal requested in the period, in the
   * waterfall currency. It must be finite and non-negative: a negative
   * request is an error, not zero. It may not depend on a same-period
   * `cs` component. A call premium is paid on top of it.
   */
  amount: string;
  /**
   * The facilities the prepayment may repay.
   */
  facilities: FacilitySelection;
  /**
   * What a repaid loan costs. Required when an elected term loan has a call
   * schedule; a loan without one, and a revolver, is repaid at par either way.
   */
  price?: PrepaymentPrice | null;
}
/**
 * A seniority class for intra-category waterfall allocation.
 */
export interface PaymentClassSpec {
  /**
   * Class identifier (e.g. `"1L"`).
   */
  id: string;
  /**
   * Instrument ids that belong to this class. Each instrument may appear
   * in at most one class.
   */
  instrument_ids: string[];
  /**
   * Seniority rank; `0` is most senior. Ranks must be unique.
   */
  rank: number;
}
/**
 * PIK toggle: the modeled exercise of a borrower's PIK election.
 *
 * In each forecast period the liquidity metric is compared with the
 * threshold. A metric below the threshold requests PIK and a metric at or
 * above it requests the loan's base coupon terms. The request takes effect
 * at the start of each listed loan's next coupon period after the period
 * close, never on a coupon already running, and is applied through the
 * loan's own coupon terms: the elected share of each covered coupon is zero
 * cash and capitalizes once, on the coupon date. Overdue cash interest and
 * fees stay cash claims and are never capitalized by an election.
 *
 * Actual periods are not exercised: record a historical election on the
 * loan itself (`covenants.pik_toggles`).
 *
 * The threshold is in the units of `liquidity_metric`.
 */
export interface PikToggleSpec {
  /**
   * The loans authorized to elect PIK, one entry each. Must not be empty.
   *
   * @minItems 1
   */
  elections: [PikElectionSpec, ...PikElectionSpec[]];
  /**
   * Node reference or formula for the liquidity metric (for example
   * `"cash_balance"` or `"ebitda / interest_expense"`). It must evaluate to
   * a finite number in every forecast period.
   */
  liquidity_metric: string;
  /**
   * Finite threshold in the metric's units: a metric below it requests
   * PIK, a metric at or above it requests the base coupon terms.
   */
  threshold: number;
}
/**
 * One loan's PIK authorization under a [`PikToggleSpec`].
 */
export interface PikElectionSpec {
  /**
   * Term loan authorized to elect PIK.
   */
  instrument_id: string;
  /**
   * Minimum number of consecutive coupon periods a PIK election lasts,
   * counting the first elected period. With `0` a request for cash before
   * the election starts withdraws it; with `1` an election, once made,
   * covers its first coupon period.
   */
  min_coupon_periods?: number;
  /**
   * Days of notice an election needs: it takes effect at the first coupon
   * period that starts at least this many days after the close of the
   * period that observed the metric. `0` is the next coupon period.
   */
  notice_days?: number;
  /**
   * Share of each elected coupon that capitalizes, a decimal in `(0, 1]`
   * (`0.4` capitalizes 40% and pays 60% in cash; `1` is full PIK).
   */
  pik_fraction: _common.DecimalWire;
  /**
   * Optional interest-rate margin step-up in basis points applied while the
   * PIK election is active (for example `75` for +75 bp during PIK, stepped
   * back down when reverting to cash). Defaults to `0`.
   */
  pik_margin_step_bp?: _common.DecimalWire;
}
/**
 * Statement-level event-driven mandatory proceeds sweep specification.
 *
 * Evaluated at [`PaymentPriority::MandatoryPrepayment`] alongside (or instead
 * of) [`WaterfallSpec::mandatory_prepayment`]. Reads `proceeds_expression`
 * (and optional `reinvestment_expression`) per period and applies [`rule`](Self::rule)
 * (`de_minimis_threshold`, `sweep_fraction`, `reinvestment_window_days`).
 * When `rule.reinvestment_window_days` is set, un-reinvested proceeds become
 * dated obligations due `close + window_days`, paid in the period containing
 * their due date with unpaid arrears carried forward.
 */
export interface StatementProceedsSweepSpec {
  /**
   * Eligible borrowing facilities that receive the mandatory prepayment.
   */
  facilities: FacilitySelection;
  /**
   * What a repaid loan costs. Required when an elected term loan has a call
   * schedule; a loan without one, and a revolver, is repaid at par either way.
   */
  price?: PrepaymentPrice | null;
  /**
   * Pre-waterfall node or formula yielding non-negative net proceeds for
   * the period in the waterfall currency (zero in periods with no event).
   */
  proceeds_expression: string;
  /**
   * Optional pre-waterfall node or formula yielding the reinvested portion
   * of proceeds in the waterfall currency (`0 <= reinvested <= proceeds`).
   */
  reinvestment_expression?: string | null;
  /**
   * Contractual proceeds sweep rule (source, sweep fraction, optional
   * de-minimis threshold, optional reinvestment window, optional order).
   */
  rule: _common.ProceedsSweepRule;
}
/**
 * Multi-period waterfall reserve account (for example a DSRA or cash-trap account).
 */
export interface ReserveSpec {
  /**
   * Allow drawing this reserve to cover scheduled debt service (`Fees`,
   * `Interest`, `Amortization`) before shortfalls or revolver draws occur.
   * Defaults to `true`.
   */
  allow_debt_service_draw?: boolean;
  /**
   * Optional inline cash-trap trigger trapping excess cash into this account.
   */
  cash_trap?: CashTrapSpec | null;
  /**
   * Unique non-empty reserve account identifier (for example `"dsra"`).
   */
  id: string;
  /**
   * Opening balance carried into the first period of the model (non-negative).
   */
  opening_balance: _common.Money;
  /**
   * Release balance above `target` back into waterfall cash when no cash
   * trap is active. Defaults to `true`.
   */
  release_excess?: boolean;
  /**
   * What a loan repaid from trapped cash costs. The premium comes out of the
   * trapped cash. Required when an elected term loan has a call schedule and
   * invalid without `sweep_trapped_to`.
   */
  sweep_trapped_price?: PrepaymentPrice | null;
  /**
   * Optional facilities to sweep trapped cash into instead of retaining it
   * in the reserve balance.
   */
  sweep_trapped_to?: FacilitySelection | null;
  /**
   * Target balance rule evaluated each period at the `Reserve` rung.
   */
  target: ReserveTargetSpec;
}
/**
 * Cash-trap trigger attached to a waterfall reserve account.
 */
export interface CashTrapSpec {
  /**
   * Fraction of remaining excess cash to trap while triggered, in `(0, 1]`.
   * Defaults to `1.0`.
   */
  trap_fraction?: number;
  /**
   * Trigger condition that activates cash trapping.
   */
  trigger: CashTrapTrigger;
}
/**
 * Dynamic revolving-credit liquidity plug for the waterfall.
 *
 * In forecast periods, `auto_draw` draws listed revolvers (in order, up to
 * each facility's period-close undrawn commitment) whenever pre-debt-service
 * cash is below scheduled debt service plus `minimum_cash_node`. Excess cash
 * above `minimum_cash_node` automatically repays drawn balances on listed
 * revolvers ahead of other prepayments when `auto_repay` is enabled. Actual
 * periods are never modified.
 */
export interface RevolverLiquiditySpec {
  /**
   * Automatically draw available commitment to cover operating shortfalls,
   * scheduled debt service, and `minimum_cash_node`. Defaults to `true`.
   */
  auto_draw?: boolean;
  /**
   * Automatically repay drawn balances on `facility_ids` from excess cash
   * above `minimum_cash_node`. Defaults to `true`.
   */
  auto_repay?: boolean;
  /**
   * Non-empty, unique list of revolving-credit facility IDs in draw order.
   *
   * @minItems 1
   */
  facility_ids: [string, ...string[]];
}
/**
 * One period of a dated statement export: the anchor date, the period and its typed cell.
 */
export interface DatedCell {
  /**
   * The typed cell: an exact amount or scalar, or its missing, masked or
   * unavailable state.
   */
  cell: ResultCell;
  /**
   * Anchor date selected by the export's [`PeriodDateConvention`].
   */
  date: string;
  /**
   * Period the cell belongs to.
   */
  period_id: _common.PeriodId;
}
/**
 * One published cell: a node in a period.
 *
 * A `value` cell carries a finite scalar or an exact [`Money`]; every other
 * status carries no value. An `unavailable` cell carries its reason.
 */
export interface ResultCell {
  /**
   * Why an `unavailable` cell has no value. Absent otherwise.
   */
  reason?: UnavailableReason | null;
  /**
   * The value source selected for the cell. Absent for a masked cell, a
   * missing cell, a cell left unavailable before a source was selected,
   * and cells of hand-built results.
   */
  source?: _common.CellSource | null;
  /**
   * Whether the cell has a value.
   */
  status: CellStatus;
  /**
   * The value of a `value` cell: a finite number for a scalar node, or
   * exact tagged money for a monetary node. Absent otherwise.
   */
  value?: _common.AmountOrScalar | null;
}
/**
 * Versioned financial statement model specification.
 */
export interface FinancialModelSpec {
  /**
   * Capital structure specification (optional)
   */
  capital_structure?: CapitalStructureSpec | null;
  /**
   * Unique model identifier
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Map of node_id → NodeSpec
   */
  nodes: {
    [k: string]: NodeSpec;
  };
  /**
   * Period plan: the ordered periods (quarters, months, etc.) with the
   * calendar context they belong to, retained once (record
   * CORE-CONVENTIONS-014 #4).
   *
   * Evaluation follows this order end-to-end (dependency resolution and time-series
   * helpers assume a single coherent timeline).
   */
  periods: _common.PeriodPlan;
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: _common.SchemaVersion;
  /**
   * Identity of the source snapshot the explicit observations were taken
   * from, for example `"FY2025-10K-original"`.
   *
   * Required for an evaluation with an observation cutoff. Keep a revised
   * set of observations in a model with a different snapshot identity, so
   * a dated evaluation can replay the information set of its day.
   */
  source_snapshot?: string | null;
}
/**
 * Specification for a single node (metric/line item) in the financial model.
 *
 * A node can be:
 * - **Value**: Explicit values only
 * - **Calculated**: Formula-derived only
 * - **Mixed**: Value OR Forecast OR Formula (precedence: Value > Forecast > Formula)
 */
export interface NodeSpec {
  /**
   * Publication date of each explicit period value.
   *
   * An evaluation with an observation cutoff reads an observation only
   * when this date is on or before the cutoff, and needs a date for every
   * observation in an actual period. An explicit value in a forecast
   * period without a date is a forecast assumption, not a published
   * observation, and is always visible.
   */
  availability_dates?: {
    [k: string]: _common.DateWire;
  };
  /**
   * Forecast specification (for Mixed nodes)
   */
  forecast?: _common.ForecastSpec | null;
  /**
   * Formula text (for Calculated and Mixed nodes)
   */
  formula_text?: string | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name (optional)
   */
  name?: string | null;
  /**
   * Unique identifier for this node
   */
  node_id: _common.Id;
  /**
   * Node computation type
   */
  node_type: _common.NodeType;
  /**
   * How this line rolls up to a coarser reporting frequency. A rollup uses
   * its own per-line method first, then this; a line with neither fails
   * the rollup. Tags never choose a method.
   */
  rollup?: RollupMethod | null;
  /**
   * Tags for grouping/filtering
   */
  tags?: string[];
  /**
   * Value type (monetary with currency or scalar)
   */
  value_type?: NodeValueType | null;
  /**
   * Explicit values per period (for Value and Mixed nodes)
   */
  values?: {
    [k: string]: _common.AmountOrScalar;
  } | null;
  /**
   * Where clause for conditional evaluation (optional)
   */
  where_text?: string | null;
}
/**
 * Where the figures of one taxonomy item come from.
 */
export interface ItemCoverage {
  /**
   * For a `missing` item: the metrics that are blocked for want of it.
   */
  blocks?: string[];
  /**
   * Nodes holding the mapped rows' cumulative figures (`.ytd`, `.ltm`),
   * which the item does not read.
   */
  cumulative?: string[];
  /**
   * The derivation formula the item falls back to, when all its inputs
   * are defined.
   */
  derivation?: string | null;
  /**
   * Periods in which the item takes its derivation: no reported figure
   * and no forecast of its own applies. Whether the derivation has a
   * value there depends on its inputs in that period.
   */
  derived_periods?: string[];
  /**
   * Item identifier, which is also the node id.
   */
  id: string;
  /**
   * Item display name.
   */
  name: string;
  /**
   * For a `missing` item with a derivation: the undefined items the
   * derivation chain bottoms out in. Defining them, or the item itself,
   * makes the item resolve.
   */
  needs?: string[];
  /**
   * Periods in which every mapped row holds a reported figure.
   */
  reported_periods?: string[];
  /**
   * Source rows mapped to the item, in mapping order.
   */
  rows?: SourceRowRef[];
  /**
   * Where the item's figures come from.
   */
  status: ItemStatus;
}
/**
 * An imported source row and its position in the document.
 */
export interface SourceRowRef {
  /**
   * The row's label as reported.
   */
  label: string;
  /**
   * Node holding the row's figures (`src.<section>.<label>`).
   */
  node: string;
  /**
   * Position of the row in its section, counted from 1.
   */
  row: number;
  /**
   * Section the row is in, under the name the mapping gives it.
   */
  section: string;
}
/**
 * What one column of the table is: a period, or ignored with a reason.
 *
 * The column is named by `header`, or by `section` and `column` for a
 * header that is blank or repeats. A position entry may also state the
 * `header` it expects, so that a later document with another column at that
 * position is not read under this entry. Exactly one of `period` and
 * `ignore` is set.
 */
export interface MappedColumn {
  /**
   * Date this column's figures were published, in place of the mapping's
   * `available_on`: for a table assembled from several reports. Only with
   * `period`.
   */
  available_on?: _common.DateWire | null;
  /**
   * What the column's figures cover. Only with `period`.
   */
  basis?: ColumnBasis;
  /**
   * Position of the column among the section's value columns, counted
   * from 1. Needs `section`. Without `header` the position alone names
   * the column, whatever its header.
   */
  column?: number | null;
  /**
   * The column's header as reported, compared after [`fold_label`]
   * (`"Dec-24"` is `"Dec 24"`). Without `section` the entry applies to
   * that header in every section. With `column`, the header the column at
   * that position must carry: a column with another header does not
   * match the entry.
   */
  header?: string | null;
  /**
   * Why the column is not imported (`"% change"`, a budget column). Its
   * cells are not read.
   */
  ignore?: string | null;
  /**
   * Period identifier the column reports (`"2024"`, `"2025Q2"`). For a
   * cumulative column, the period it ends on.
   */
  period?: string | null;
  /**
   * Section the entry applies to. An entry with a section takes
   * precedence over one without, and a position over a header.
   */
  section?: string | null;
}
/**
 * What becomes of one source row: mapped to a standard item, kept as an
 * unmapped line, or ignored with a reason.
 *
 * Exactly one of `to`, `kind` and `ignore` is set.
 */
export interface MappedRow {
  /**
   * Why the row is not imported. An ignored row leaves no node and its
   * cells are not read.
   */
  ignore?: string | null;
  /**
   * Whether a row kept without a target is a flow or a balance. Required
   * for such a row, because it sets how the line rolls up; a mapped row
   * takes the kind of its item.
   */
  kind?: ItemKind | null;
  /**
   * Why the item this row is mapped to is not compared with its
   * derivation, for an adjusted figure or one that includes a line with
   * no standard item. Only with `to`. The exemption and its reason are
   * listed with the tie-outs.
   */
  no_tie_out?: string | null;
  /**
   * Which row of that label within the section, counted from 1 over
   * every row, for a label the section repeats (`"Other"`).
   */
  occurrence?: number;
  /**
   * Scale of this row, replacing the mapping's (`1` for a per-share row
   * in a document in thousands).
   */
  scale?: number | null;
  /**
   * Section the row is in: the section's id, or the name `sections`
   * gives it.
   */
  section: string;
  /**
   * `1` adds the reported figure to the item and `-1` subtracts it, for a
   * document that reports the row with the opposite sign to the item's.
   * Only with `to`.
   */
  sign?: number;
  /**
   * The borrower's label. Compared after [`fold_label`], so case and
   * footnote marks do not matter and punctuation is read as a space.
   */
  source: string;
  /**
   * Taxonomy item the row is part of. Several rows with one target sum
   * into it.
   */
  to?: string | null;
  /**
   * The rows of the same section this row is the reported total of. A
   * tie-out compares the row with their signed sum in every period.
   */
  total_of?: TotalChild[];
  /**
   * `scalar` imports this row as plain numbers although the mapping has a
   * currency, for a row that is not money (headcount, a share count, a
   * percentage). Absent, the row follows the mapping. A percentage cell
   * is accepted only on a `scalar` row. A scalar row is still multiplied
   * by the mapping's scale unless it states its own.
   */
  unit?: RowUnit | null;
}
/**
 * A child of a total row named with an occurrence or a sign.
 */
export interface TotalChildRow {
  /**
   * Which row of that label within the section, counted from 1.
   */
  occurrence?: number;
  /**
   * `1` adds the child to the sum and `-1` subtracts it.
   */
  sign?: number;
  /**
   * The child's label, compared after [`fold_label`].
   */
  source: string;
}
/**
 * How a newly reported table differs from a saved mapping: new and gone rows, columns and sections.
 */
export interface MappingDiff {
  /**
   * Mapping entries whose column the table does not have, in mapping
   * order.
   */
  gone_columns?: MappedColumn[];
  /**
   * Mapping entries whose row the table does not have, in mapping order.
   * Each carries what the row was: its item, its kind or its ignore
   * reason.
   */
  gone_rows?: MappedRow[];
  /**
   * Section ids the mapping gives a short name that the table does not
   * have, as the mapping writes them.
   */
  gone_sections?: string[];
  /**
   * Columns of the table that hold a cell and have no entry in the
   * mapping, in table order.
   */
  new_columns?: NewColumn[];
  /**
   * Rows of the table that hold a cell and have no entry in the mapping,
   * in table order.
   */
  new_rows?: NewRow[];
}
/**
 * A table column the mapping has no entry for.
 */
export interface NewColumn {
  /**
   * Position of the column among the section's value columns, counted
   * from 1.
   */
  column: number;
  /**
   * The column's header as reported. May be blank.
   */
  header: string;
  /**
   * Section the column is in, under the name the mapping gives it.
   */
  section: string;
}
/**
 * A table row the mapping has no entry for.
 *
 * `source`, `section` and `occurrence` are the fields a
 * [`MappedRow`] names the row by.
 */
export interface NewRow {
  /**
   * Which row of that label within the section, counted from 1.
   */
  occurrence: number;
  /**
   * Position of the row in its section, counted from 1.
   */
  row: number;
  /**
   * Section the row is in, under the name the mapping gives it.
   */
  section: string;
  /**
   * The row's label as reported.
   */
  source: string;
}
/**
 * A warning about imported rows.
 */
export interface MappingFinding {
  /**
   * What was found.
   */
  code: FindingCode;
  /**
   * Taxonomy item concerned, if any.
   */
  item?: string | null;
  /**
   * The finding in words.
   */
  message: string;
  /**
   * Source rows concerned.
   */
  rows: SourceRowRef[];
}
/**
 * What a model covers: each taxonomy item's source, each metric as available, blocked or without data, unmapped rows and warnings.
 */
export interface MappingReport {
  /**
   * Warnings about the imported rows. None changes a number.
   */
  findings: MappingFinding[];
  /**
   * Every item of the taxonomy, in taxonomy order.
   */
  items: ItemCoverage[];
  /**
   * Every metric of the registry, in registry order.
   */
  metrics: MetricCoverage[];
  /**
   * Identifier of the builder's taxonomy; absent when it has none, in
   * which case `items` is empty.
   */
  taxonomy?: string | null;
  /**
   * Imported source rows kept with no standard item, in import order.
   */
  unmapped: SourceRowRef[];
}
/**
 * Whether a registry metric can be computed on the model.
 */
export interface MetricCoverage {
  /**
   * Qualified metric identifier, such as `fin.gross_margin`.
   */
  id: string;
  /**
   * For a `blocked` metric: every input its formula reads that the model
   * does not define.
   */
  missing?: MissingInput[];
  /**
   * Metric display name.
   */
  name: string;
  /**
   * For a `no_data` metric: the items or nodes it reads, directly or
   * through other formulas, that hold no figure in any period.
   */
  no_data?: string[];
  /**
   * Whether the metric resolves and has figures to read.
   */
  status: MetricStatus;
}
/**
 * One undefined input of a blocked metric.
 */
export interface MissingInput {
  /**
   * The identifier the formula reads.
   */
  id: string;
  /**
   * When `id` is a taxonomy item with a derivation, or another blocked
   * metric: the undefined identifiers that chain bottoms out in. Empty
   * when `id` has no definition to fall back on and must be defined
   * itself.
   */
  needs?: string[];
}
/**
 * Individual metric definition.
 *
 * Each definition maps directly to a JSON object in a registry file and is
 * converted into a [`NodeSpec`](crate::types::NodeSpec) when registered.
 */
export interface MetricDefinition {
  /**
   * Category for grouping (e.g., "margins", "returns", "leverage")
   */
  category?: string | null;
  /**
   * Description of what this metric represents
   */
  description?: string | null;
  /**
   * Formula text (in statements DSL)
   */
  formula: string;
  /**
   * Unique identifier within the namespace
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name: string;
  /**
   * List of required node dependencies
   */
  requires?: string[];
  /**
   * How the metric combines over the source periods of a coarser period
   * when results are rolled up. A ratio or a multiple declares `formula`
   * so it is recomputed from the rolled-up inputs and a flow declares
   * `sum`; a metric that leaves this unset needs a method in the rollup
   * request.
   */
  rollup?: RollupMethod | null;
  /**
   * Tags for filtering/searching
   */
  tags?: string[];
  /**
   * Unit type (percentage, currency, ratio, count)
   */
  unit_type?: UnitType | null;
}
/**
 * Namespaced catalog of reusable metric definitions.
 */
export interface MetricRegistry {
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * List of metric definitions contained in the registry
   */
  metrics: MetricDefinition[];
  /**
   * Namespace for all metrics in this registry (e.g., "fin", "custom")
   */
  namespace: string;
  /**
   * Required schema version. Only numeric `1` is accepted.
   */
  schema_version: _common.SchemaVersion;
}
/**
 * Overall and per-period breach probabilities, breached path counts, and undefined-base counts from Monte Carlo evaluation.
 */
export interface MonteCarloBreachResult {
  /**
   * Number of distinct paths that breached in at least one forecast period.
   */
  breached_paths: number;
  /**
   * Per-forecast-period breach probability in timeline order.
   */
  by_period: {
    [k: string]: number;
  };
  /**
   * Simulated metric / node identifier tested.
   */
  metric: string;
  /**
   * Total number of simulated paths.
   */
  n_paths: number;
  /**
   * Fraction of simulated paths breaching in at least one forecast period.
   */
  overall_probability: number;
  /**
   * Number of distinct paths that produced an `UndefinedBase` observation in
   * at least one forecast period.
   */
  undefined_base_paths: number;
}
/**
 * Directional breach test (above or below threshold, optional step-downs and distressed-tail counting) over Monte Carlo paths.
 */
export interface MonteCarloBreachSpec {
  /**
   * When `true`, treat `Unavailable(UndefinedBase)` samples (such as
   * leverage when EBITDA turns zero or negative) as breaches.
   */
  count_undefined_base_as_breach?: boolean;
  /**
   * Breach comparison direction (`above` or `below`).
   */
  direction: BreachDirection;
  /**
   * Simulated metric / node identifier to test.
   */
  metric: string;
  /**
   * Optional per-period step-down or step-up thresholds overriding
   * `threshold` for specific forecast periods.
   */
  period_thresholds?: {
    [k: string]: _common.AmountOrScalar;
  };
  /**
   * Uniform threshold in the metric's units applied to every forecast period
   * not overridden in `period_thresholds`.
   */
  threshold: _common.AmountOrScalar;
}
/**
 * Path count, seed and reported percentiles of a Monte Carlo statement-model evaluation.
 */
export interface MonteCarloConfig {
  /**
   * Whether to include the long-format path table in serialized results.
   */
  include_path_data?: boolean;
  /**
   * Node identifiers to report. Required: at least one, each a node of
   * the model, none repeated. Only these are sampled and stored.
   */
  metrics: string[];
  /**
   * Number of Monte Carlo paths to simulate: at least one, and at most
   * `u32::MAX`, the path-identifier domain.
   */
  n_paths: number;
  /**
   * Probability levels to compute, each finite in `[0, 1]` and distinct.
   * Omitted or empty selects `0.05`, `0.5` and `0.95`.
   */
  percentiles?: number[];
  /**
   * Base random seed used to derive per-path streams: an exact unsigned
   * 64-bit integer, a canonical decimal string in JSON (`"42"`, never the
   * number `42`) so every host carries it exactly.
   */
  seed: _common.SeedWire;
  /**
   * Treat `Unavailable(UndefinedBase)` samples (for example `debt_to_ebitda`
   * when a severe recession path produces non-positive EBITDA) as distressed
   * tail observations rather than marking the entire run incomplete.
   *
   * Other unavailability reasons (`MissingInput`, `Masked`, etc.) still
   * produce `MonteCarloIncomplete`. Defaults to `false`.
   */
  undefined_base_as_tail?: boolean;
}
/**
 * Why a Monte Carlo run published no statistics.
 *
 * A run is complete only when every path has a value for every requested
 * metric in every forecast period.
 */
export interface MonteCarloIncomplete {
  /**
   * First metric, in the requested order, with a sample without a value.
   */
  metric: string;
  /**
   * Number of samples without a value across the run.
   */
  missing_samples: number;
  /**
   * Lowest path with such a sample for that metric and period.
   */
  path: number;
  /**
   * First forecast period of that metric with such a sample.
   */
  period: _common.PeriodId;
  /**
   * Why that cell had no value: `missing`, `masked`, or the reason an
   * unavailable cell gives (for example `missing_peer_shock`).
   */
  reason: string;
}
/**
 * Percentile summaries of a Monte Carlo statement-model evaluation.
 */
export interface MonteCarloResults {
  /**
   * Forecast (non-actual) periods included in the simulation.
   */
  forecast_periods: _common.PeriodId[];
  /**
   * Why no statistics were published, when a requested sample had no
   * value on some path. `None` for a complete run.
   */
  incomplete?: MonteCarloIncomplete | null;
  /**
   * The metrics requested, in order.
   */
  metrics: string[];
  /**
   * Number of Monte Carlo paths simulated.
   */
  n_paths: number;
  /**
   * Optional full path data in long-format table form.
   */
  path_data?: _common.TableEnvelope | null;
  /**
   * Aggregated percentile results: `metric → PercentileSeries`, in the
   * requested metric order. Empty when the run is incomplete.
   */
  percentile_results: {
    [k: string]: PercentileSeries;
  };
  /**
   * Percentiles computed for each metric/period.
   */
  percentiles: number[];
  /**
   * Identified model, observation cut and valuation date for every retained path.
   */
  provenance: _common.RunProvenance;
  /**
   * The run's exact base seed, a decimal string in JSON: an unsigned
   * 64-bit value does not fit a JavaScript number.
   */
  seed: _common.SeedWire;
  /**
   * Version of the mapping from the seed, path and node to a random
   * stream. With the seed it replays any path from the result alone.
   */
  stream_version: number;
  /**
   * Distinct warnings raised in the simulated forecast periods, each
   * reported once however many paths raised it, in a canonical sorted
   * order. Warnings in actual periods are omitted: those periods are not
   * simulated and every path repeats the deterministic evaluation's.
   */
  warnings?: EvalWarning[];
  [k: string]: unknown;
}
/**
 * Per-metric percentile time series.
 */
export interface PercentileSeries {
  /**
   * Metric / node identifier.
   */
  metric: string;
  /**
   * Number of samples behind each quantile: the path count.
   */
  sample_count: number;
  /**
   * Count of `Unavailable(UndefinedBase)` tail observations per forecast
   * period when `undefined_base_as_tail` is enabled. Omitted for periods
   * with zero undefined-base samples.
   */
  undefined_base_counts?: {
    [k: string]: number;
  };
  /**
   * Units of every value: scalar, or money in one currency.
   */
  value_type: NodeValueType;
  /**
   * Period → `(probability, value)` pairs in ascending probability. The
   * value is the R-7 sample quantile, in `value_type` units. When
   * `undefined_base_as_tail` is enabled, quantiles are computed over finite
   * observations and periods where all paths were `UndefinedBase` hold an
   * empty vector.
   */
  values: {
    [k: string]: [number, number][];
  };
  [k: string]: unknown;
}
/**
 * Financial statement normalization policy and adjustment catalog.
 */
export interface NormalizationConfig {
  /**
   * Adjustments, applied in this order
   */
  adjustments?: Adjustment[];
  /**
   * Optional shared aggregate cap baskets constraining groups of adjustments
   * (for example a combined 25% of EBITDA basket for synergies and
   * restructuring). Each adjustment may belong to at most one basket, and
   * basket headroom is consumed in adjustment declaration order after any
   * per-adjustment cap.
   */
  basket_caps?: AdjustmentBasketCap[];
  /**
   * The new node the adjusted metric is published under (e.g.,
   * "adjusted_ebitda"). It must differ from `target_node` and from every
   * node the result already holds.
   */
  output_node: string;
  /**
   * The reported node the bridge starts from (e.g., "ebitda"). It is never
   * modified.
   */
  target_node: string;
}
/**
 * Per-period normalization outcome: base value, applied adjustments and final value.
 */
export interface NormalizationResult {
  /**
   * Share of the adjusted metric attributable to applied adjustments
   * (`total_applied_adjustments / final_value`) as a decimal fraction when
   * `final_value > 0`. `None` when unavailable or when `final_value <= 0`.
   */
  addbacks_share_of_adjusted?: number | null;
  /**
   * The bridge rows in declaration order. Empty when the period is
   * unavailable.
   */
  adjustments?: AppliedAdjustment[];
  /**
   * The reported value of the target node. Absent when the period is
   * unavailable because the target itself has no value.
   */
  base_value?: _common.AmountOrScalar | null;
  /**
   * Per-basket cap utilization and haircut summaries, in basket declaration
   * order. Empty when no baskets are configured or the period is unavailable.
   */
  baskets?: AppliedBasketCap[];
  /**
   * The adjusted value. Absent when the period is unavailable.
   */
  final_value?: _common.AmountOrScalar | null;
  /**
   * The period this result applies to
   */
  period: _common.PeriodId;
  /**
   * Signed sum of all applied adjustment amounts after individual and
   * basket caps (`final_value - base_value`). Absent when unavailable.
   */
  total_applied_adjustments?: _common.AmountOrScalar | null;
  /**
   * Non-negative total magnitude removed by individual and shared basket
   * caps (`Σ (|raw_i| - |applied_i|)`). Absent when unavailable.
   */
  total_cap_haircut?: _common.AmountOrScalar | null;
  /**
   * Signed sum of all raw adjustment amounts before individual or basket
   * caps. Absent when the period is unavailable.
   */
  total_raw_adjustments?: _common.AmountOrScalar | null;
  /**
   * Why the period has no adjusted value: the target, a fraction
   * reference or a cap base is missing, masked or unavailable. Absent
   * when the period has a value.
   */
  unavailable?: UnavailableReason | null;
  /**
   * Unit and currency shared by the base, adjustments, and final value.
   */
  value_type: NodeValueType;
}
/**
 * The monetary node, expected currency, sign convention, required periods and anchor date a pricing caller reads.
 */
export interface PricingFlowSelection {
  /**
   * Currency every amount must carry. No FX is applied.
   */
  currency: _common.Currency;
  /**
   * Anchor date of each period.
   */
  date_convention: PeriodDateConvention;
  /**
   * Monetary node to read.
   */
  node_id: string;
  /**
   * Periods the schedule requires, in any order. Each must hold an amount.
   */
  periods: _common.PeriodId[];
  /**
   * Sign convention of the node's amounts.
   */
  sign: FlowSign;
}
/**
 * How a rolled-up result was produced.
 */
export interface RollupProvenance {
  /**
   * Target frequency of the rollup.
   */
  frequency: _common.PeriodKind;
  /**
   * The method used for every node, in model order: the request's entry
   * where it had one, the node's declaration otherwise.
   */
  methods: {
    [k: string]: RollupMethod;
  };
  /**
   * The source periods combined into each target period, in timeline
   * order.
   */
  source_periods: {
    [k: string]: _common.PeriodId[];
  };
  /**
   * The evaluation run the source result came from. Its diagnostics,
   * check report and capital-structure cashflows stay on that run, keyed
   * by the source periods.
   */
  source_run: _common.RunProvenance;
}
/**
 * Target frequency and per-node methods for rolling statement results up to coarser periods.
 */
export interface RollupSpec {
  /**
   * Target frequency: `quarterly`, `semi_annual` or `annual`. It must be
   * coarser than the model's periods and hold a whole number of them
   * (monthly into quarterly, semi-annual or annual; quarterly into
   * semi-annual or annual; semi-annual into annual).
   */
  frequency: _common.PeriodKind;
  /**
   * Rollup method per node id, overriding the node's own declaration. A
   * node not listed uses its declared [`NodeSpec::rollup`]; a node with
   * neither fails the rollup.
   *
   * [`NodeSpec::rollup`]: crate::types::NodeSpec::rollup
   */
  methods?: {
    [k: string]: RollupMethod;
  };
}
/**
 * An analyst's decision for every reported row with one label: its item, sign, scale, kind, unit, total or reason to ignore it.
 */
export interface RowDecision {
  /**
   * Why the row is not imported.
   */
  ignore?: string | null;
  /**
   * Flow or balance, for a row kept without a target.
   */
  kind?: ItemKind | null;
  /**
   * Why the row's item is not compared with its derivation.
   */
  no_tie_out?: string | null;
  /**
   * Scale of the row, replacing the mapping's.
   */
  scale?: number | null;
  /**
   * `1` or `-1`: the row's sign against its item, as [`MappedRow::sign`].
   */
  sign?: number | null;
  /**
   * Taxonomy item the row is part of, in place of the suggested one.
   */
  to?: string | null;
  /**
   * The rows of the same section the row is the reported total of.
   */
  total_of?: TotalChild[];
  /**
   * `scalar` for a row that is not money.
   */
  unit?: RowUnit | null;
}
/**
 * The standard item proposed for one reported row, or the ranked candidates when none is certain.
 */
export interface RowSuggestion {
  /**
   * Items the label could be, best first, at most
   * [`MAX_CANDIDATES`] with a score of [`CANDIDATE_THRESHOLD`] or more.
   * An item with the label as an alias as written comes first; equal
   * scores are in taxonomy order.
   */
  candidates?: SuggestedItem[];
  /**
   * Which row of that label within the section, counted from 1.
   */
  occurrence: number;
  /**
   * Position of the row in its section, counted from 1.
   */
  row: number;
  /**
   * Id of the section the row is in, as the table has it.
   */
  section: string;
  /**
   * The row's label as reported.
   */
  source: string;
  /**
   * How sure the proposal is.
   */
  status: SuggestionStatus;
  /**
   * The proposed item. Present only when `status` is `exact`.
   */
  to?: string | null;
}
/**
 * One item a label could be.
 */
export interface SuggestedItem {
  /**
   * The alias, name or id of the item that scored, as the taxonomy
   * writes it.
   */
  alias: string;
  /**
   * Taxonomy item id.
   */
  item: string;
  /**
   * Share of the distinct words of the label and of the item's closest
   * alias that both have, from [`CANDIDATE_THRESHOLD`] to `1`. `1` means
   * the two are the same words.
   */
  score: number;
}
/**
 * How one borrower's reported layout maps onto a taxonomy: column periods, row targets, scale and sign.
 */
export interface SourceMapping {
  /**
   * Date the document was published. Every imported figure takes it as
   * its availability date, so an evaluation with an observation cutoff
   * reads the figure only from this date on; a column's own
   * `available_on` replaces it for that column. A prior-period
   * comparative is dated here too: it is this document's figure. Absent,
   * the figures of a column without its own date are not dated, and an
   * evaluation with an observation cutoff rejects them in actual periods.
   */
  available_on?: _common.DateWire | null;
  /**
   * One entry per column: its period, or a reason to ignore it. Every
   * column that holds a cell must be covered.
   */
  columns: MappedColumn[];
  /**
   * Currency of the reported figures. When given, every imported
   * observation is money in this currency unless its row states
   * `"unit": "scalar"`, and the import sets it as the model's currency
   * (a model already in another currency rejects the import); when
   * absent, a plain number.
   */
  currency?: _common.Currency | null;
  /**
   * What a text cell holding only a dash means. There is no default: a
   * dash in an imported cell rejects the import until this is stated.
   */
  dash?: DashMeaning | null;
  /**
   * How a text cell writes a number. Numeric cells are not affected.
   */
  number_format?: NumberFormat;
  /**
   * One entry per source row. Every row that holds a cell must be listed.
   */
  rows: MappedRow[];
  /**
   * Factor that turns a reported figure into units: `1000` for a document
   * in thousands. Applies to every row without its own `scale`. A
   * percentage cell is never scaled.
   */
  scale?: number;
  /**
   * Short names for sections: section id as the table has it (compared
   * after [`fold_label`]) to the name the rest of the mapping and the
   * `src.*` node ids use (`"Consolidated Statements of Operations"` to
   * `"income"`). A section not listed keeps its id.
   */
  sections?: {
    [k: string]: string;
  };
  /**
   * Identifier of the taxonomy the `to` targets belong to (for example
   * `"corporate"`).
   */
  taxonomy: string;
  /**
   * How far a tie-out may be off, in units of the document as reported
   * (`1` in a document in thousands allows one thousand; a row's own
   * `scale` applies to its rows). Absent means `1`, which covers lines
   * rounded to the reported unit.
   */
  tie_out_tolerance?: number | null;
}
/**
 * One reported row.
 */
export interface SourceRow {
  /**
   * One cell per header, in header order, in the document's own units and
   * signs. `null` is an empty cell: a missing observation.
   */
  cells: (SourceCell | null)[];
  /**
   * The borrower's label, as reported. A parsed document may leave it
   * blank.
   */
  label: string;
}
/**
 * One reported table: column headers and labelled rows.
 */
export interface SourceSection {
  /**
   * Header of each value column, as reported (for example `"FY2024"`). A
   * parsed document may leave a header blank or repeat one; a mapping
   * addresses such a column by its position.
   */
  headers: string[];
  /**
   * Identifier of the table within the document (for example `"income"`,
   * or the heading above a markdown table). Part of a row's identity. A
   * mapping may give it a shorter name.
   */
  id: string;
  /**
   * Rows in reported order.
   */
  rows: SourceRow[];
}
/**
 * A borrower's statements as reported: sections of column headers and labelled rows of numbers.
 */
export interface SourceTable {
  /**
   * The tables of the document, in document order. Section ids are unique
   * after [`fold_label`].
   */
  sections: SourceSection[];
}
/**
 * Execution statistics for a statement-model evaluation.
 *
 * Distinct from [`finstack_quant_core::config::ResultsMeta`], which is the
 * workspace-wide *audit* stamp (numeric mode, rounding context, FX policy).
 * This type records how the evaluation *ran* — timing, graph size, warnings.
 */
export interface StatementEvalStats {
  /**
   * Evaluation time in milliseconds
   */
  eval_time_ms?: number | null;
  /**
   * Number of nodes evaluated
   */
  num_nodes: number;
  /**
   * Number of periods evaluated
   */
  num_periods: number;
  /**
   * Whether parallel evaluation was used
   */
  parallel?: boolean;
  /**
   * Warnings encountered during evaluation (division by zero, NaN propagation, etc.)
   */
  warnings?: EvalWarning[];
}
/**
 * Versioned financial statement evaluation result.
 */
export interface StatementResult {
  /**
   * Map of node_id → (period_id → [`ResultCell`]): the typed result.
   *
   * Every evaluated node has a cell for every period of the plan.
   */
  cells: {
    [k: string]: {
      [k: string]: ResultCell;
    };
  };
  /**
   * Check report from inline validation (None if no checks configured)
   */
  check_report?: _common.CheckReport | null;
  /**
   * Capital structure cashflows (populated when model has a capital_structure)
   */
  cs_cashflows?: CapitalStructureCashflows | null;
  /**
   * Metadata about the evaluation
   */
  meta: StatementEvalStats;
  /**
   * Units of each node: scalar, or monetary in one currency.
   */
  node_value_types?: {
    [k: string]: NodeValueType;
  };
  /**
   * The ordered configuration of every adjusted metric published into
   * this result, by its output node id
   * ([`merge_into_results`](crate::adjustments::merge_into_results)). The
   * source run is this result's own `provenance` or `rollup_provenance`.
   */
  normalizations?: {
    [k: string]: NormalizationConfig;
  };
  /**
   * The period plan `cells` is keyed by: the periods in timeline order,
   * with their dates and actual/forecast split, and their calendar context.
   *
   * [`Evaluator`](crate::evaluator::Evaluator) records the model's plan and
   * [`rollup`](Self::rollup) records its target periods in the model's
   * calendar, where a target is actual only when every source period is.
   * `None` only for hand-built results, such as [`new`](Self::new).
   */
  periods?: _common.PeriodPlan | null;
  /**
   * What was evaluated: the model, its source snapshot, the observation
   * cutoff and the run. `None` only for hand-built results.
   */
  provenance?: _common.RunProvenance | null;
  /**
   * How a rolled-up result was produced: the source run, the method used
   * for each node and the source periods of each target period. `None`
   * for every result that [`rollup`](Self::rollup) did not produce.
   */
  rollup_provenance?: RollupProvenance | null;
  /**
   * Required wire-format schema version. Only numeric `1` is accepted.
   */
  schema_version: _common.SchemaVersion;
}
/**
 * Standard line items of one statement layout: statement, flow or balance, aliases and derivations.
 */
export interface Taxonomy {
  /**
   * Variant identifier (for example `"corporate"`).
   */
  id: string;
  /**
   * Standard line items, in statement order.
   */
  items: TaxonomyItem[];
  /**
   * Required schema version. Only numeric `1` is accepted.
   */
  schema_version: _common.SchemaVersion;
}
/**
 * One standard line item.
 */
export interface TaxonomyItem {
  /**
   * Labels a borrower commonly reports the item under. Compared after
   * [`fold_label`], so case and punctuation do not matter.
   */
  aliases?: string[];
  /**
   * Statements DSL formula over other items of the same taxonomy that
   * equals this item by accounting identity. Absent when the item has no
   * exact identity; an approximation is never a derivation.
   */
  derivation?: string | null;
  /**
   * What the item measures, including its sign convention.
   */
  description?: string | null;
  /**
   * Node identifier the item has in a model. Unqualified: it has no
   * namespace prefix.
   */
  id: string;
  /**
   * Whether the item is a flow over the period or a balance at its end.
   */
  kind: ItemKind;
  /**
   * Human-readable name.
   */
  name: string;
  /**
   * Sign the item normally carries.
   */
  normal_sign: NormalSign;
  /**
   * Statement the item is reported on.
   */
  statement: Statement;
}
