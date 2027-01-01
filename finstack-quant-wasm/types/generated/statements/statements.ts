// Generated from the finstack-quant-statements JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  Adjustment,
  AdjustmentBasketCap,
  AdjustmentCap,
  AdjustmentValue,
  AllNodes,
  AmortizationSpec,
  AmountOrScalar,
  AntiDilutionPolicy,
  AssetDynamics,
  Attributes,
  BalanceSheetArticulation,
  BarrierCrossing,
  BasketSelector,
  Bond,
  BondQuoteInput,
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
  CapBaseMode,
  CapFloor,
  CapFloorVolType,
  CapitalFxPolicy,
  CapitalStructureCashflows,
  CapitalStructureCovenantsSpec,
  CapitalStructureSpec,
  CapitalStructureWarning,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashReconciliation,
  CashSettlementMethod,
  CashSweepEvent,
  CashTrapSpec,
  CashTrapTrigger,
  CashflowBreakdown,
  CashflowRepresentation,
  CashflowSpec,
  CellSource,
  CellStatus,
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
  CouponCalculation,
  CouponContribution,
  CouponDeferral,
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
  CustomCashflowSpec,
  DateWire,
  DatedOpening,
  DayCount,
  DayCountContextState,
  DdtlSpec,
  DebtInstrumentSpec,
  DecimalWire,
  DefaultRateSpec,
  DilutionEvent,
  DistressCashflow,
  DistributionGateSpec,
  DistributionParams,
  DividendAdjustment,
  DrawEvent,
  DrawRepayEvent,
  DrawRepaySpec,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EcfStepDownSpec,
  EcfSweepSpec,
  EcfSweepTier,
  EcfTerm,
  EligibleCollateralSchedule,
  EndogenousHazardSpec,
  EquityComparison,
  EvalWarning,
  FacilitySelection,
  FadeToTargetParams,
  FeeStep,
  FeeTier,
  FinancialModelSpec,
  FinancialStatementInstrument,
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
  GridMode,
  GrowthPctParams,
  Id,
  ImMethodology,
  ImParameters,
  IndeterminatePolicy,
  IndeterminateReason,
  InstrumentPricingOverrides,
  IntegralFeeKind,
  InterestRateProcessSpec,
  InterestRateSwap,
  IssuePrice,
  IvControls,
  LatticeMethod,
  LcEvent,
  LetterOfCreditSpec,
  LevelPaymentResetPolicy,
  LeverageHazardMap,
  LmmBermudanConfig,
  LmmLoadingProfile,
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  LoanPricingChange,
  LoanPricingSource,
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
  MissingMetric,
  MissingValueCheck,
  ModelConfig,
  Money,
  NodeSelection,
  NodeSpec,
  NodeType,
  NodeValueType,
  NonFiniteCheck,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  NormalizationConfig,
  ObservationCutoff,
  OidEirSpec,
  OidPolicy,
  Opening,
  OptionType,
  OtcMarginSpec,
  OveradvancePolicy,
  OvernightCoupon,
  OvernightCouponConvention,
  OvernightFixing,
  OvernightIndexConstraintApplication,
  OvernightSpreadCompounding,
  OverrideParams,
  PayReceive,
  PaymentClassSpec,
  PaymentPriority,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodKind,
  PeriodPlan,
  PeriodScope,
  PiecewiseConstantCurve,
  PikElectionSpec,
  PikMode,
  PikSchedule,
  PikToggle,
  PikToggleSpec,
  PoolGranularity,
  PreSweepLeverageSpec,
  PrepaymentApplicationOrder,
  PrepaymentOutcome,
  PrepaymentPrice,
  PrepaymentSpec,
  PriceTrigger,
  PricingGridSpec,
  PricingTier,
  ProceedsEvent,
  ProceedsSource,
  ProceedsSweepRule,
  ProjectedFixing,
  ProtectionWindow,
  RateConflictRule,
  RateOptionType,
  RateSpec,
  RefinancingGate,
  RefinancingLimit,
  RefinancingOutcome,
  RefinancingSpec,
  RefinancingStatus,
  ReserveSpec,
  ReserveTargetSpec,
  ResultCell,
  RetainedEarningsReconciliation,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverLiquiditySpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RollupMethod,
  RollupProvenance,
  RoughHestonControls,
  RoundingMode,
  RunProvenance,
  SabrParameterData,
  SabrParameters,
  ScalarTimeSeries,
  ScenarioPricingOverrides,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  SeasonalMode,
  SeasonalParams,
  SeedWire,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  SettledCashHistory,
  SettledCashflow,
  SettlementSource,
  SettlementType,
  ShortRateTreeModel,
  SignConventionCheck,
  SignConventionPolicy,
  SimmCreditClassification,
  SimmCreditSector,
  SpringingCondition,
  StatementEvalStats,
  StatementProceedsSweepSpec,
  StatementResult,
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
  TermObservation,
  ThetaDayBasis,
  ThresholdDirection,
  ThresholdSchedule,
  ThresholdSource,
  ThresholdTest,
  ThresholdToggle,
  TimeSeriesParams,
  ToggleExerciseModel,
  TreeGridPolicy,
  UnavailableReason,
  UpfrontFee,
  UtilizationProcess,
  VarConfig,
  VarMethod,
  VmParameters,
  VolSurfaceExtrapolation,
  VolatilityModel,
  WaterfallSpec,
  YieldBasis,
  YieldCompounding,
  ZeroCouponSpec,
} from '../_common.js';

/**
 * Direction of a Monte Carlo threshold breach test.
 */
export type BreachDirection = "above" | "below";
/**
 * What the figures of a period column cover.
 */
export type ColumnBasis = "period" | "ytd" | "ltm";
/**
 * What a text cell holding only a dash means.
 */
export type DashMeaning = "zero" | "missing";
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
      node: _common.NodeSpec;
    }
  | {
      edit: "replace_node";
      /**
       * Complete replacement, stored in the original node's position.
       */
      node: _common.NodeSpec;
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
 * One period of a dated statement export: the anchor date, the period and its typed cell.
 */
export interface DatedCell {
  /**
   * The typed cell: an exact amount or scalar, or its missing, masked or
   * unavailable state.
   */
  cell: _common.ResultCell;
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
  rollup?: _common.RollupMethod | null;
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
  warnings?: _common.EvalWarning[];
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
  value_type: _common.NodeValueType;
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
  unavailable?: _common.UnavailableReason | null;
  /**
   * Unit and currency shared by the base, adjustments, and final value.
   */
  value_type: _common.NodeValueType;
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
    [k: string]: _common.RollupMethod;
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
