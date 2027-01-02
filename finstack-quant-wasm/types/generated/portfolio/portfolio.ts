// Generated from the finstack-quant-portfolio JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  ActionPhase,
  ActionReport,
  ActiveBindingNamespace,
  ActiveMarketBinding,
  Adjustment,
  AdjustmentBasketCap,
  AdjustmentCap,
  AdjustmentValue,
  AdvanceRate,
  AdvancingPolicy,
  AfcSpec,
  AgencyCmo,
  AgencyMbsPassthrough,
  AgencyProgram,
  AgencyTba,
  AllNodes,
  AllocationMode,
  AmortizationEvent,
  AmortizationSpec,
  AmountOrScalar,
  AntiDilutionPolicy,
  ApplicationReport,
  AppliedShock,
  AppliedShockTarget,
  AsianMcEstimator,
  AsianOption,
  AssetBackedFacility,
  AssetDynamics,
  AssetPool,
  AssetType,
  AtHitPayment,
  Attributes,
  AttributionFactor,
  AttributionMeta,
  AttributionMethod,
  AutocallRow,
  Autocallable,
  AveragingMethod,
  BalanceSheetArticulation,
  BalloonSpec,
  BarrierCrossing,
  BarrierDirection,
  BarrierOption,
  BarrierPdeConfig,
  BarrierType,
  BaseVolatility,
  BasisSwap,
  Basket,
  BasketAssetType,
  BasketConstituent,
  BasketExpense,
  BasketPricingConfig,
  BasketSelector,
  BermudanCallProvision,
  BermudanSchedule,
  BermudanSwaption,
  BinOp,
  Bond,
  BondFuture,
  BondQuoteInput,
  BorrowingBaseRules,
  BoundKind,
  BoundsType,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BuiltinCheckSpec,
  BumpConfig,
  BumpUnits,
  BusinessDayConvention,
  CFKind,
  CalibrationOutcome,
  CalibrationParameter,
  CalibrationSnapshot,
  CallAssumption,
  CallExercisePolicy,
  CallPut,
  CallPutSchedule,
  CallRateModel,
  CallScope,
  CallableRangeAccrual,
  CapBaseMode,
  CapFloor,
  CapFloorVolType,
  CapitalStructureCashflows,
  CapitalStructureWarning,
  CapturedCashflow,
  CapturedPath,
  CardPortfolioSpec,
  CarryCoverage,
  CarryDetail,
  CarryPosition,
  CarryRow,
  CarryStage,
  CarryStatus,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashReconciliation,
  CashSettlementMethod,
  CashSweepEvent,
  CashflowBreakdown,
  CashflowRepresentation,
  CashflowSpec,
  CatchUpMode,
  CccBucketRule,
  CdsConvention,
  CdsDateRegime,
  CdsDocClause,
  CdsIndex,
  CdsIndexConstituent,
  CdsIndexSettlement,
  CdsOption,
  CdsOptionOutcome,
  CdsOptionSpreadModel,
  CdsOptionStrike,
  CdsTranche,
  CdsValuationConvention,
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
  CirParams,
  ClawbackSpec,
  ClearingStatus,
  CliquetOption,
  CliquetPayoffType,
  ClosedUnitIntervalF64Wire,
  CmoTranche,
  CmoTrancheType,
  CmoWaterfall,
  CmsOption,
  CmsSpreadOption,
  CmsSwap,
  CollateralAssetClass,
  CollateralChange,
  CollateralEligibility,
  CollateralModels,
  CollateralSpec,
  CollateralType,
  CommitmentFeeBase,
  CommitmentStep,
  CommodityAsianOption,
  CommodityConvention,
  CommodityForward,
  CommodityFuture,
  CommodityFutureFixing,
  CommodityFutureMarkBasis,
  CommodityFutureOption,
  CommodityMcParams,
  CommoditySpotOption,
  CommoditySpotOptionExercise,
  CommoditySpreadObservedFixing,
  CommoditySpreadOption,
  CommoditySwap,
  CommoditySwaption,
  CommoditySwaptionExercise,
  CommoditySwaptionSettlement,
  ComparisonRounding,
  CompositeExposureReport,
  CompositeInstrument,
  CompositeLegSpec,
  CompositeLegValuation,
  CompositeSpec,
  CompositeState,
  CompositeValuationDetails,
  Compounding,
  ConcentrationLimit,
  ConcentrationScope,
  ConsequenceApplication,
  ConsequenceApplicationOutcome,
  ConstituentReference,
  ConstituentSizing,
  ControlledAccumulationSpec,
  ConversionEvent,
  ConversionPolicy,
  ConversionSpec,
  ConvertibleBond,
  ConvertibleSettlement,
  CopulaSpec,
  CorporateBorrowingBaseSpec,
  CorrelationStructure,
  CorrelationWire,
  CouponCalculation,
  CouponContribution,
  CouponDeferral,
  CouponType,
  CovenantBreach,
  CovenantConsequence,
  CovenantScope,
  CovenantValue,
  CoveragePlacement,
  CoverageRules,
  CoverageTestAction,
  CoverageTestSpec,
  CoverageTestType,
  CoverageTrigger,
  CreditCarryByLevel,
  CreditCarryDecomposition,
  CreditDefaultSwap,
  CreditDerivativeValuationDetails,
  CreditFactorAttribution,
  CreditParams,
  CreditRating,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CrossFactorDetail,
  CsaSpec,
  CureBasis,
  CureRecord,
  CureRule,
  Currency,
  CurrencyPair,
  CurveAdjustmentSegment,
  CurveDelivery,
  CurveKind,
  CurveState,
  CurveType,
  CustomCashflowSpec,
  DateWire,
  DatedOpening,
  DayCount,
  DayCountContextState,
  DdtlSpec,
  DealFees,
  DealType,
  DecimalWire,
  DefaultCurve,
  DefaultModelSpec,
  DefaultedValuation,
  DeflationProtection,
  DelinquencyModel,
  DeliverableBond,
  Deposit,
  DetachmentChange,
  Diagnostic,
  DigitalPayoutType,
  DilutionEvent,
  DilutionSecurity,
  DiscountCurveTransform,
  DiscountObligationRule,
  DiscountedCashFlow,
  DistressCashflow,
  DistributionSummary,
  Dividend,
  DividendAdjustment,
  DividendEvent,
  DollarRoll,
  DrawEvent,
  DrawRepayEvent,
  DrawRepaySpec,
  DrcPosition,
  DrcSector,
  DrcSeniority,
  DupireInputs,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EarlyAmortizationSpec,
  EligibilityRule,
  EligibleCollateralSchedule,
  EndogenousHazardSpec,
  Equity,
  EquityBridge,
  EquityComparison,
  EquityFuture,
  EquityFutureOption,
  EquityOption,
  EquityOptionExercise,
  EquityTotalReturnFuture,
  EquityTotalReturnSwap,
  EquityUnderlyingParams,
  ErrorKind,
  EvalWarning,
  ExcessSpreadObservation,
  ExcessSpreadSpec,
  ExecutionPolicy,
  ExerciseStyle,
  ExplanationTrace,
  Expr,
  ExprNode,
  ExtrapolationPolicy,
  FactorBasis,
  FactorContribution,
  FactorCoordinate,
  FactorDescriptor,
  FactorVintage,
  FeeStep,
  FeeTier,
  FiIndexTotalReturnSwap,
  FinalPayoffType,
  FinancingLegSpec,
  FiscalConfig,
  FixedCompoundingBasis,
  FixedCouponSpec,
  FixedLegSpec,
  FlatCarryPolicy,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForecastStream,
  ForecastTiming,
  FormulaCheckMode,
  FormulaCheckSpec,
  ForwardCurveTransform,
  ForwardRateAgreement,
  ForwardVarianceCurve,
  FrtbSensitivities,
  Function,
  FundEvent,
  FundEventKind,
  FundingLeg,
  FundingPeriod,
  FundingSource,
  FutureContractSpecs,
  FutureOptionExercise,
  FutureOptionModel,
  FutureOptionPremiumStyle,
  FutureOptionSettlement,
  FutureOptionTerms,
  FxBarrierObservation,
  FxBarrierOption,
  FxConfig,
  FxConversionPolicy,
  FxConversionRecord,
  FxCrossComparison,
  FxCrossOutcome,
  FxDeltaConvention,
  FxDeltaVolSurface,
  FxDigitalOption,
  FxForward,
  FxFuture,
  FxFutureMarkSource,
  FxFutureOption,
  FxMatrixState,
  FxOption,
  FxOptionDelivery,
  FxOptionPosition,
  FxOptionPremium,
  FxPair,
  FxPolicyMeta,
  FxSpot,
  FxSpotBasis,
  FxSwap,
  FxTouchOption,
  FxValuationDetails,
  FxVarianceSwap,
  GbmParams,
  GeneratedFxQuote,
  GenericPoolAssumptions,
  GridMode,
  HazardAction,
  HazardCalibrationInput,
  HazardCalibrationOrigin,
  HazardCalibrationRecipe,
  HazardConditionSource,
  HazardCurve,
  HazardRoll,
  HazardRollEvidence,
  HedgeSwap,
  HierarchySelection,
  HierarchyTarget,
  HullWhite1FParams,
  HurstExponent,
  Id,
  ImCollateralResult,
  ImMethodology,
  ImParameters,
  ImpliedWingPolicy,
  IncentiveFeeSpec,
  IndeterminateReason,
  IndexEvent,
  IndexEventCash,
  IndexPricing,
  IndexUnderlyingParams,
  IndexationMethod,
  InflationCapFloor,
  InflationLag,
  InflationLinkedBond,
  InflationSeries,
  InflationSwap,
  InflationVolatilityExpiry,
  InstrumentCollateral,
  InstrumentCurves,
  InstrumentEnvelope,
  InstrumentExerciseOverride,
  InstrumentJson,
  InstrumentOverrideEffect,
  InstrumentParameter,
  InstrumentPricingOverrides,
  InstrumentSchema,
  InstrumentType,
  IntegralFeeKind,
  InterestRateFuture,
  InterestRateFutureOption,
  InterestRateProcessSpec,
  InterestRateSwap,
  InterpStyle,
  Interpolation,
  IssuePrice,
  IssuerCallState,
  IvControls,
  LatticeMethod,
  LcEvent,
  LetterOfCreditSpec,
  LevelCarry,
  LevelChange,
  LevelPaymentResetPolicy,
  LevelPnl,
  LeverageHazardMap,
  LeveredRealEstateEquity,
  LiquidationSpec,
  ListedFutureSettlement,
  ListedFutureTerms,
  LmmBermudanConfig,
  LmmLoadingProfile,
  LoadPhase,
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  LoanPricingChange,
  LoanPricingSource,
  LocalVolGridKind,
  LocalVolSurface,
  LookbackOption,
  LookbackType,
  LossAllocationPolicy,
  LossRecognition,
  MakeWholeSpec,
  ManagementFeeType,
  MarginStep,
  MarginTenor,
  MarketConditions,
  MarketDataTarget,
  MarketDependencies,
  MarketDependency,
  MarketQuoteOverrides,
  MarketScalar,
  Materiality,
  MaturityConstraints,
  MbsPaymentRule,
  McConfig,
  MertonBarrierType,
  MertonMcCalibrationSpec,
  MertonMcConfig,
  MertonModel,
  Metadata,
  MetricAggregation,
  MetricBasis,
  MetricConvention,
  MetricDenominator,
  MetricFailure,
  MetricId,
  MetricNormalization,
  MetricPricingOverrides,
  MetricUnit,
  MissingValueCheck,
  ModelConfig,
  ModelKey,
  ModificationSpec,
  Money,
  MoneyEstimate,
  Monitoring,
  MonteCarloValuationDetails,
  MonthlyControls,
  MoveUnit,
  MtMFxResetSpec,
  Ndf,
  NdfFixingSource,
  NdfQuoteConvention,
  NelsonSiegelModel,
  NettingSetId,
  NodeSelection,
  NodeValueType,
  NonFiniteCheck,
  NonFiniteF64Wire,
  NonFiniteSentinel,
  NormalizationConfig,
  NotionalExchange,
  NplResolutionAnchor,
  ObservationCutoff,
  ObservedCouponFixing,
  OidEirSpec,
  OidPolicy,
  OpenUnitIntervalF64Wire,
  Opening,
  OperationSpec,
  OptionType,
  OtcMarginSpec,
  OveradvancePolicy,
  OvernightCoupon,
  OvernightCouponConvention,
  OvernightFixing,
  OvernightIndexConstraintApplication,
  OvernightSpreadCompounding,
  PacCollar,
  PacPayment,
  PacSchedule,
  ParSpreadChange,
  PathDataset,
  PathMode,
  PathRequest,
  PayReceive,
  PaymentCalculation,
  PaymentDayRule,
  PaymentDisposition,
  PaymentPriority,
  PaymentType,
  PayoutTiming,
  PeFundWaterfallSpec,
  PeFundWaterfallTranche,
  PenaltyStep,
  PendingDistribution,
  PendingDistributionStatus,
  PendingNoteCoupon,
  Period,
  PeriodCalendar,
  PeriodId,
  PeriodKind,
  PeriodPlan,
  PeriodScope,
  PiecewiseConstantCurve,
  PiecewiseLinearAdjustment,
  PikMode,
  PikSchedule,
  PikToggle,
  PnlAttribution,
  PoolAsset,
  PoolGranularity,
  PoolType,
  Position,
  PositionFactorContribution,
  PositionResidualContribution,
  PositiveF64Wire,
  PremiumLegSpec,
  PrepaymentApplicationOrder,
  PrepaymentCurve,
  PrepaymentModelSpec,
  PrepaymentOutcome,
  PrepaymentPenalty,
  PrepaymentResponseSpec,
  PriceCurveKind,
  PriceTrigger,
  PricingCapture,
  PricingEvent,
  PrimitiveAggregate,
  PrimitiveExposure,
  PrivateMarketsFund,
  ProceedsEvent,
  ProceedsSource,
  ProceedsSweepRule,
  ProcessSpec,
  ProjectedFixing,
  ProtectionLegSpec,
  ProtectionSettlement,
  ProtectionStartConvention,
  ProtectionWindow,
  PutExercisePolicy,
  QuantoOption,
  QuantoSpec,
  RangeAccrual,
  RangeAccrualTerms,
  RateBindingSpec,
  RateCalibrationCurveRole,
  RateCalibrationExecution,
  RateCalibrationMethod,
  RateCalibrationOisCompounding,
  RateCalibrationOrigin,
  RateCalibrationPillar,
  RateCalibrationQuote,
  RateCalibrationRecipe,
  RateNotePeriod,
  RateOptionType,
  RateQuoteBinding,
  RateSource,
  RateSpec,
  RatingFactorRow,
  RatingFactorTable,
  RealEstateAsset,
  RealEstateFinancing,
  RealEstatePropertyType,
  RealEstateValuationMethod,
  RealYieldConvention,
  RealYieldSolverControls,
  RealizedVarMethod,
  RebalanceRule,
  Recipient,
  RecipientType,
  RecoveryCurve,
  RecoveryModelSpec,
  RecoverySpec,
  RefinancingOutcome,
  RefinancingStatus,
  RegimeInitialization,
  ReinvestmentAssumptions,
  ReinvestmentCriteria,
  ReinvestmentPeriod,
  RepLine,
  ReplicationSupport,
  Repo,
  RepoDayCountWire,
  RepriceReason,
  ReserveAccountSpec,
  ReserveInterestDestination,
  ReserveTarget,
  ResettingSide,
  ResidualContributionSource,
  ResidualSource,
  ResolvedCompositeLeg,
  ResultCell,
  ResultsMeta,
  RetainedEarningsReconciliation,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RevolvingCreditValuationDetails,
  RiskDecomposition,
  RiskMeasure,
  RollFixings,
  RollForwardReport,
  RollVolatility,
  RollupMethod,
  RollupProvenance,
  RoughHestonControls,
  RoundingContext,
  RoundingConvention,
  RoundingMode,
  RraoPosition,
  RunMetadata,
  RunProvenance,
  SabrParameterData,
  SabrParameters,
  Sampling,
  ScalarTimeSeries,
  ScenarioChangeManifest,
  ScenarioMarketTarget,
  ScenarioPricingOverrides,
  ScenarioTemplateSchema,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  SchemeSpec,
  SchwartzSmithParams,
  SeedWire,
  Seniority,
  SensitivityBucket,
  SensitivityBumps,
  SensitivityStep,
  SeriesAuthority,
  SeriesExtrapolation,
  SeriesInterpolation,
  SettledCashHistory,
  SettledCashflow,
  SettlementSource,
  SettlementType,
  Severity,
  ShiftMode,
  ShiftingInterestSpec,
  ShiftingInterestStep,
  ShockBasis,
  ShockMagnitude,
  ShockNode,
  ShockUnit,
  ShortRatePeriod,
  ShortRateQuotes,
  ShortRateTreeModel,
  SifmaSettlementClass,
  SignConventionCheck,
  SignConventionPolicy,
  SimmCreditClassification,
  SimmCreditIdentity,
  SimmCreditSector,
  SimmCurvatureSensitivity,
  SimmRiskClass,
  SimmSensitivitiesJson,
  Snowball,
  SnowballState,
  SnowballVariant,
  SobolConstruction,
  SobolProfile,
  SourceLine,
  SpecialServicingSpec,
  StarterProfileProvenance,
  StatementAction,
  StatementConfig,
  StatementEffect,
  StatementEvalStats,
  StatementReport,
  StatementRequest,
  StatementResult,
  StepDownSpec,
  StepDownTrigger,
  StepUpCouponSpec,
  StochasticDefaultSpec,
  StochasticDiscountingBasis,
  StochasticPrepaySpec,
  StochasticPricingResult,
  StochasticProjectionMeasure,
  StochasticToggle,
  StochasticUtilizationSpec,
  StructuredCredit,
  StructuredCreditPricingMode,
  StructuredCreditTranche,
  StubKind,
  SwapNotional,
  SwapPriority,
  Swaption,
  TagFilter,
  TagPredicate,
  TailConfidenceF64Wire,
  TargetOcSpec,
  Tarn,
  TarnState,
  TaylorAttributionConfig,
  TbaAllocatedPool,
  TbaDeliveryLot,
  TbaDeliveryState,
  TbaTerm,
  TemplateClassification,
  TemplateLineage,
  Tenor,
  TenorMatchMode,
  TenorUnit,
  TermBasisQuotes,
  TermLoan,
  TermLoanCovenantEvents,
  TermObservation,
  TermOutSpec,
  TerminalPrincipalRule,
  TerminalValueSpec,
  ThetaDayBasis,
  ThresholdDirection,
  ThresholdSource,
  ThresholdToggle,
  TimeRollMode,
  TimeRollPolicy,
  ToggleExerciseModel,
  TouchType,
  TraceEntry,
  Tranche,
  TrancheClaim,
  TrancheClaimKind,
  TrancheClaims,
  TrancheCopula,
  TrancheCorrelationBinding,
  TrancheCreditEvent,
  TrancheDraw,
  TrancheLimits,
  TranchePayment,
  TranchePricingResult,
  TrancheQuoteBasis,
  TrancheReadvance,
  TrancheSchedule,
  TrancheSeniority,
  TrancheSettlement,
  TrancheSlice,
  TrancheStructure,
  TreeDataset,
  TreeEdge,
  TreeGridPolicy,
  TreeNode,
  TriggerConsequence,
  TrsDividendSettlement,
  TrsScheduleSpec,
  UnaryOp,
  UnavailableReason,
  UnmodelledReason,
  UnmodelledRisk,
  UpfrontFee,
  UtilizationProcess,
  ValidationReport,
  ValuationDetails,
  ValuationDiscounts,
  ValuationProvenance,
  ValuationResult,
  VarConfig,
  VarMethod,
  VarianceAmount,
  VariancePayment,
  VariancePhase,
  VariancePublication,
  VarianceSwap,
  VarianceWingPolicy,
  VmParameters,
  VolBoundary,
  VolCellChange,
  VolConstruction,
  VolCube,
  VolInterpolationMode,
  VolQuoteType,
  VolSurface,
  VolSurfaceAxis,
  VolSurfaceExtrapolation,
  VolSurfaceFilter,
  VolatilityClock,
  VolatilityDependency,
  VolatilityIndexFuture,
  VolatilityIndexFutureOption,
  VolatilityModel,
  Warning,
  Waterfall,
  WaterfallRules,
  WaterfallStep,
  WaterfallStyle,
  WaterfallTier,
  WeightingMethod,
  XccySwap,
  XccySwapLeg,
  YieldBasis,
  YieldCompounding,
  YoYInflationSwap,
  ZeroCouponSpec,
} from '../_common.js';

/**
 * Rule that sets the closing balances.
 */
export type AllocationPolicy = "no_trade" | "equal" | "incumbent" | "recommended";
/**
 * Strategy allocation scheme.
 */
export type AllocationScheme = "equal" | "fixed" | "inverse_volatility" | "risk_budget";
/**
 * Comparison operator for attribute-based filtering.
 *
 * For [`AttributeValue::Text`] attributes, only [`ComparisonOp::Eq`] and
 * [`ComparisonOp::Ne`] are meaningful; ordering comparisons on text return
 * `false`.  For [`AttributeValue::Number`] attributes, all six operators
 * apply.
 */
export type ComparisonOp = "eq" | "ne" | "lt" | "le" | "gt" | "ge";
/**
 * Value stored in a position or candidate attribute.
 *
 * Positions carry key/value attributes for grouping, filtering, and
 * optimization constraints.  Text values represent categorical data
 * (rating, sector), while numeric values represent continuous data
 * (credit score, ESG score) usable in metric expressions.
 */
export type AttributeValue = string | number;
/**
 * Unit of position measurement.
 *
 * The unit describes how the `quantity` on a [`Position`] should be interpreted.
 * Callers should treat it as part of the valuation contract, not display-only
 * metadata.
 *
 * # Scaling contract
 *
 * Position value is ``scale_factor(unit) * instrument.value()``. The instrument
 * is already built with its deal notional (or face, or one share). Each variant
 * defines the scale factor explicitly:
 *
 * | Variant       | Scale factor              | Quantity interpretation              |
 * |---------------|---------------------------|--------------------------------------|
 * | `Units`       | `quantity`                | Number of instrument units/shares    |
 * | `Notional(_)` | `quantity`                | Lot multiplier (`1` = one deal)      |
 * | `FaceValue`   | `quantity`                | Held face-value multiplier           |
 * | `Percentage`  | `quantity / 100`          | Percentage points of the instrument  |
 *
 * ## `Notional` semantics
 *
 * `Notional(ccy)` means the instrument stores the deal notional and
 * `quantity` is a lot multiplier: `1` is one deal, `2` is two deals.
 * Position PV is ``quantity × instrument.value()``. Do not build the
 * instrument with unit notional of 1 and put the dollar notional in
 * `quantity`.
 *
 * Optional `Notional(Some(ccy))` validates currency against the
 * instrument's native PV currency. It does not change the scale factor.
 * [`Position::scale_value`] returns a currency-mismatch error when it
 * disagrees with the monetary amount's currency.
 */
export type PositionUnit =
  | "units"
  | {
      notional: _common.Currency | null;
    }
  | "face_value"
  | "percentage";
/**
 * How [`PortfolioCashflows::collapse_to_base_by_date_kind`] converts
 * foreign-currency flows into the reporting currency.
 *
 * This is not [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`]:
 * that policy names a spot-equivalent provider lookup on the payment date.
 * Collapse uses spot at `as_of` for due-or-past flows and CIP forwards for
 * later dates.
 */
export type CashflowFxPolicy = "cip_forward";
/**
 * Declarative constraint specification.
 */
export type Constraint =
  | {
      metric_bound: {
        /**
         * Name the bound's slack is reported under. Unlabeled bounds report
         * as `metric_bound[<index>]` (their index in the constraint list);
         * two constraints reporting under one name (including `budget` and
         * the turnover cap's name) are rejected.
         */
        label?: string | null;
        /**
         * Metric expression on the left‑hand side.
         */
        metric: MetricExpr;
        /**
         * Operator (<=, >=, ==).
         */
        op: Inequality;
        /**
         * Right‑hand side constant.
         */
        rhs: number;
      };
    }
  | {
      weight_bounds: {
        /**
         * Filter to select positions for this constraint.
         */
        filter: PositionFilter;
        /**
         * Human‑readable label for debugging/diagnostics.
         */
        label?: string | null;
        /**
         * Inclusive maximum weight.
         */
        max: number;
        /**
         * Inclusive minimum weight.
         */
        min: number;
      };
    }
  | {
      max_turnover: {
        /**
         * Human‑readable label for debugging/diagnostics.
         */
        label?: string | null;
        /**
         * Maximum allowed turnover (sum of absolute weight changes).
         */
        max_turnover: number;
      };
    }
  | {
      budget: {
        /**
         * Right‑hand side constant (typically 1.0 for normalization).
         */
        rhs: number;
      };
    };
/**
 * Portfolio‑level scalar metric expressed in terms of position metrics + weights.
 *
 * These expressions are intentionally restricted to linear or linearized forms
 * so they can be represented by the LP-based optimizer.
 */
export type MetricExpr =
  | {
      weighted_sum: {
        /**
         * Optional filter restricting which positions contribute.
         */
        filter?: PositionFilter | null;
        /**
         * Per‑position metric to aggregate.
         */
        metric: PerPositionMetric;
      };
    }
  | {
      value_weighted_average: {
        /**
         * Optional filter restricting which positions contribute.
         */
        filter?: PositionFilter | null;
        /**
         * Per‑position metric to average.
         */
        metric: PerPositionMetric;
      };
    };
/**
 * Filters for selecting which positions are included in a rule.
 */
export type PositionFilter =
  | "all"
  | {
      by_entity_id: _common.Id;
    }
  | {
      by_attribute: AttributeTest;
    }
  | {
      by_position_ids: _common.Id[];
    }
  | {
      not: PositionFilter;
    }
  | {
      and: PositionFilter[];
    }
  | {
      or: PositionFilter[];
    };
/**
 * Where a per‑position scalar metric comes from.
 */
export type PerPositionMetric =
  | {
      metric: _common.MetricId;
    }
  | {
      custom_key: string;
    }
  | "pv_base"
  | {
      attribute: string;
    }
  | {
      attribute_indicator: AttributeTest;
    }
  | {
      constant: number;
    };
/**
 * Inequality/equality operator.
 */
export type Inequality = "le" | "ge" | "eq";
/**
 * Direction of a single cash-funded decision.
 */
export type CreditAction = "buy" | "hold" | "trim" | "pass";
/**
 * Mapping from an admitted simulation state component to an exact market target.
 */
export type ExposureFactor =
  | {
      /**
       * Exact market curve identifier.
       */
      curve_id: _common.Id;
      /**
       * Discount or forward curve selected for the parallel move.
       */
      curve_kind: _common.CurveKind;
      /**
       * Explicit discount dependency when the curve's shock recipe requires it.
       */
      discount_curve_id?: _common.Id | null;
      kind: "rate";
      /**
       * Index into the selected process state vector.
       */
      state: number;
    }
  | {
      /**
       * Base currency in the simulation quote.
       */
      base: _common.Currency;
      kind: "fx";
      /**
       * Quote currency in the simulation quote.
       */
      quote: _common.Currency;
      /**
       * Index into the selected process state vector.
       */
      state: number;
    }
  | {
      kind: "equity";
      /**
       * Exact market price identifier.
       */
      price_id: _common.Id;
      /**
       * Index into the selected process state vector.
       */
      state: number;
    };
/**
 * Evidence retained for a single winning matcher.
 */
export type MatchSelection =
  | {
      mapping_table: {
        /**
         * Later matching rule indices shadowed by the winning rule.
         */
        overlaps: number[];
        /**
         * Zero-based index of the first matching rule.
         */
        rule: number;
      };
    }
  | {
      hierarchical: {
        /**
         * Zero-based child indices from the root. Empty selects the root.
         */
        path: number[];
      };
    }
  | {
      credit: {
        /**
         * Zero-based hierarchy indices skipped by a structural fold.
         */
        folded_levels: number[];
        /**
         * Exact issuer metadata key value.
         */
        issuer_id: string;
        /**
         * Proxy authorization source, absent for a known issuer row.
         */
        proxy_source?: string | null;
        /**
         * Zero-based hierarchy indices omitted because of a zero loading.
         */
        zero_levels: number[];
      };
    };
/**
 * Availability reason for a position that contributes no supported ordinary quote rows.
 */
export type OrdinaryDeltaStatus = "unsupported_instrument" | "zero_quantity" | "missing_csr_bridge";
/**
 * The held and rebuilt views of an ordinary GIRR yield curve.
 */
export type GirrQuoteSource =
  | {
      /**
       * Exact discount-curve identifier.
       */
      curve_id: _common.Id;
      kind: "discount";
    }
  | {
      /**
       * Exact term projection-curve identifier.
       */
      curve_id: _common.Id;
      kind: "projection";
    }
  | {
      /**
       * Discount representation of the OIS curve.
       */
      discount_curve_id: _common.Id;
      /**
       * Projection representation of the same OIS curve.
       */
      forward_curve_id: _common.Id;
      kind: "linked_ois";
    };
/**
 * Normalized market factor key for portfolio-level dependency tracking.
 */
export type MarketFactorKey =
  | {
      curve: {
        /**
         * Curve identifier matching [`CurveId`] in market data.
         */
        id: _common.Id;
        /**
         * Curve kind (discount, forward, credit, or inflation).
         */
        kind: RatesCurveKind;
      };
    }
  | {
      base_correlation: _common.Id;
    }
  | {
      credit_index: _common.Id;
    }
  | {
      spot: string;
    }
  | {
      vol_surface: string;
    }
  | {
      fx: {
        /**
         * Base currency.
         */
        base: _common.Currency;
        /**
         * Quote currency.
         */
        quote: _common.Currency;
      };
    }
  | {
      series: string;
    };
/**
 * Identifies a rate curve's market role for risk calculations.
 */
export type RatesCurveKind = "discount" | "forward" | "credit" | "inflation";
/**
 * Lightweight position referencing a unique instrument artifact.
 */
export type MaterializedPosition = PercentageMaterializedPositionWire | NonPercentageMaterializedPositionWire;
/**
 * Finite percentage-position quantity in the closed interval `[-100, 100]`.
 */
export type PercentageQuantityWire = number;
export type PercentagePositionUnitWire = "percentage";
export type NonPercentagePositionUnitWire =
  | NonPercentagePositionUnitName
  | {
      notional: _common.Currency | null;
    };
export type NonPercentagePositionUnitName = "units" | "face_value";
/**
 * How to handle missing metrics for a position.
 */
export type MissingMetricPolicy = "zero" | "exclude" | "strict";
/**
 * Optimization direction and target.
 */
export type Objective =
  | {
      maximize: MetricExpr;
    }
  | {
      minimize: MetricExpr;
    };
/**
 * Status of an optimization run.
 */
export type OptimizationStatus =
  | "optimal"
  | "infeasible"
  | "unbounded"
  | {
      error: {
        /**
         * Error message describing what went wrong.
         */
        message: string;
      };
    };
/**
 * Sole supported portfolio-materialization contract marker.
 */
export type PortfolioMaterializationSchema = "finstack_quant.portfolio_materialization/1";
/**
 * Direction of a trade.
 */
export type TradeDirection = "buy" | "sell" | "hold";
/**
 * Whether a trade is for an existing position or a new candidate.
 */
export type TradeType = "existing" | "new_position" | "close_out";
/**
 * How optimization weights are defined.
 *
 * # Conventions
 *
 * `ValueWeight` and `NotionalWeight` are normalized portfolio shares, whereas
 * `UnitScaling` is a direct multiplier on current quantity for existing
 * positions.
 */
export type WeightingScheme = "value_weight" | "notional_weight" | "unit_scaling";
/**
 * Which metric set to offer every position in the portfolio.
 *
 * # A portfolio metric list is a menu
 *
 * Whichever variant is used, the resulting list is a **menu**, not a request
 * made of each position individually. It is chosen once for a book whose
 * positions have different instrument types, and there is no way to say
 * "`delta` for the options, `cs01` for the credit" — so a mixed book is only
 * valuable at all if each position takes the part of the list that applies to
 * it. Each position is therefore asked for exactly the entries its own
 * instrument type has a calculator for.
 *
 * Narrowing is confined to structural inapplicability, and it is reported,
 * not silent:
 *
 * - The entries skipped for a position are listed on
 *   [`PositionValue::inapplicable_metrics`].
 * - An identifier the standard metric registry does not know is still
 *   rejected when the request is parsed, by [`Self::try_from_metric_names`],
 *   so a typo fails loudly instead of narrowing away everywhere.
 * - A composite position is asked for the additive entries at least one of
 *   its legs supports (see `Instrument::applicable_metrics`).
 * - A metric an instrument type *does* support but fails to compute is
 *   governed by
 *   [`PortfolioValuationOptions::strict_risk`](PortfolioValuationOptions::strict_risk),
 *   which determines whether the valuation aborts or retains the admitted
 *   mark and model measures. [`PortfolioValuation::degraded_positions`]
 *   lists positions whose enrichment batch was withheld.
 *
 * Single-instrument pricing keeps the opposite contract: it rejects any
 * requested metric its instrument type has no calculator for, because there
 * the caller chose the list against that one instrument.
 *
 * Deserialization resolves every listed name against the standard metric
 * registry, exactly as [`Self::try_from_metric_names`] does, so a misspelled
 * metric in serialized options fails to parse instead of becoming a custom
 * metric that no instrument computes.
 */
export type RequestedMetrics =
  | {
      mode: "standard";
    }
  | {
      metrics: _common.MetricId[];
      mode: "standard_plus";
    }
  | {
      metrics: _common.MetricId[];
      mode: "only";
    };
/**
 * Position edits supported by `FactorModel::position_what_if`.
 */
export type PositionChange =
  | {
      kind: "remove";
      /**
       * Position identifier to remove from the scenario.
       */
      position_id: _common.Id;
    }
  | {
      kind: "resize";
      /**
       * Replacement quantity for the position.
       */
      new_quantity: number;
      /**
       * Position identifier to resize.
       */
      position_id: _common.Id;
    };
/**
 * What to compute at each replay step.
 */
export type ReplayMode = "pv_only" | "pv_and_pnl" | "full_attribution";
/**
 * What to do when a single snapshot fails to revalue.
 */
export type ReplayErrorPolicy = "strict" | "best_effort";

/**
 * One ordered sum of compatible contributions to a named metric.
 * Native money is translated at valuation FX. Named factor quantities
 * retain their original units. Incompatible risk experiments and horizons
 * are reported separately in [`PortfolioMetrics::subtotals`].
 */
export interface AggregatedMetric {
  /**
   * Owner-declared unit family and economic shock for this group.
   */
  basis: _common.MetricBasis;
  /**
   * Aggregated values by entity
   */
  by_entity: {
    [k: string]: number;
  };
  /**
   * Reporting currency for money measures. Factor quantities have no currency.
   */
  currency?: _common.Currency | null;
  /**
   * Metric identifier
   */
  metric_id: string;
  /**
   * Applicable holdings without qualified contributions. Empty for a complete group.
   */
  missing_positions?: _common.Id[];
  /**
   * Realized calendar-day horizon for a theta total.
   */
  theta_period_days?: number | null;
  /**
   * Signed sum for this basis and horizon, subject to the stated coverage.
   */
  total: number;
}
/**
 * Ordered covariance matrix and provenance required by `risk_budget`.
 */
export interface AllocationCovarianceProvenance {
  /**
   * Ordered column identifiers, required to match the row axis exactly.
   */
  column_ids: string[];
  /**
   * Currency or cross-currency treatment of the covariance inputs.
   */
  currency: string;
  /**
   * Last date of information admitted to the covariance estimate.
   */
  cutoff: _common.DateWire;
  /**
   * Covariance horizon/frequency label (for example `"annual"` or `"daily_252"`).
   */
  horizon: string;
  /**
   * Total-return convention underlying the covariance estimate.
   */
  return_basis: string;
  /**
   * Covariance estimation provenance label (for example `"sample"` or `"shrinkage"`).
   */
  source: string;
  /**
   * Strategy identifiers matching the request `strategies` in exact length and order.
   */
  strategy_ids: string[];
  /**
   * Symmetric `n × n` covariance matrix values in row-major nested-list form.
   */
  values: number[][];
}
/**
 * Portfolio-level allocation diagnostics.
 */
export interface AllocationDiagnostics {
  /**
   * Decimal places applied to capital apportionment.
   */
  capital_decimal_places: number;
  /**
   * Gross leverage, equal to sum of absolute weights.
   */
  leverage: number;
  /**
   * Exact caller-requested total capital before precision rounding.
   */
  requested_total_capital: _common.DecimalWire;
  /**
   * Risk-budget solver summary when `scheme == risk_budget`.
   */
  risk_budget?: RiskBudgetDiagnostics | null;
  /**
   * Exact total capital rounded to `capital_decimal_places` (half-to-even).
   */
  rounded_total_capital: _common.DecimalWire;
  /**
   * Canonical rounding and largest-remainder apportionment rule identifier.
   */
  rounding_rule: string;
  /**
   * Aligned return sample metadata when `scheme == inverse_volatility`.
   */
  sample?: AllocationSampleSummary | null;
  /**
   * Sum of allocation weights.
   */
  weights_sum: number;
}
/**
 * Risk-budget solver and convergence diagnostics published on `risk_budget` results.
 */
export interface RiskBudgetDiagnostics {
  /**
   * Number of active sleeves with strictly positive risk budget.
   */
  active_count: number;
  /**
   * Covariance horizon/frequency label from the input provenance.
   */
  horizon: string;
  /**
   * Maximum achieved relative risk-share error `max_i |rc_i / b_i - 1|` across active sleeves.
   */
  max_relative_error: number;
  /**
   * Configured maximum sweep count.
   */
  max_sweeps: number;
  /**
   * Portfolio volatility `sqrt(wᵀ Σ w)` when representable as finite binary64.
   */
  portfolio_volatility?: number | null;
  /**
   * Sum of achieved Euler risk contributions across all sleeves.
   */
  risk_contributions_sum: number;
  /**
   * Covariance source label from the input provenance.
   */
  source: string;
  /**
   * Actual cyclic coordinate-descent sweeps performed (`0` when initial point converges).
   */
  sweeps: number;
  /**
   * Requested relative risk-share convergence tolerance.
   */
  tolerance: number;
}
/**
 * Summary of the aligned return sample published on `inverse_volatility` results.
 */
export interface AllocationSampleSummary {
  /**
   * Reporting or return currency label.
   */
  currency: string;
  /**
   * Final valuation date in the aligned sample.
   */
  end_date: _common.DateWire;
  /**
   * Number of aligned return intervals (`dates.len() - 1`).
   */
  observation_count: number;
  /**
   * Return convention and data source label.
   */
  return_basis: string;
  /**
   * First valuation date in the aligned sample.
   */
  start_date: _common.DateWire;
}
/**
 * Ordered return sample provenance required by `inverse_volatility`.
 */
export interface AllocationSampleProvenance {
  /**
   * Reporting or return currency label (for example `"USD"`).
   */
  currency: string;
  /**
   * Information cutoff, on or after the final valuation date.
   */
  cutoff: _common.DateWire;
  /**
   * Strictly increasing actual valuation dates aligned across every sleeve
   * (`len >= 3`, defining `len - 1 >= 2` return intervals).
   */
  dates: _common.DateWire[];
  /**
   * Fee treatment applied to the supplied returns.
   */
  fees: string;
  /**
   * External flow treatment applied to the supplied returns.
   */
  flows: string;
  /**
   * Return convention and data source label (for example `"daily_simple_total_return"`).
   */
  return_basis: string;
  /**
   * Observation rule on the actual grid, for example "daily".
   */
  sampling: string;
}
/**
 * One asset's contribution to the specific (selection) effect.
 */
export interface AssetSpecificContribution {
  /**
   * Active weight `h_p,i − h_b,i`.
   */
  active_weight: number;
  /**
   * Asset identifier (mirrors [`FactorBrinsonInput::asset_ids`]).
   */
  asset: string;
  /**
   * Contribution `(h_p,i − h_b,i) * ε_b,i`.
   */
  contribution: number;
  /**
   * Specific return implied by the supplied factor returns,
   * `ε_b,i = r_i − (X f_b)_i`.
   */
  specific_return: number;
}
/**
 * Predicate that tests a single position attribute against a value.
 *
 * Reusable building block for [`crate::optimization::PositionFilter::ByAttribute`]
 * and [`crate::optimization::PerPositionMetric::AttributeIndicator`].
 */
export interface AttributeTest {
  /**
   * Attribute key to test.
   */
  key: string;
  /**
   * Comparison operator.
   */
  op: ComparisonOp;
  /**
   * Value to compare against.
   */
  value: AttributeValue;
}
/**
 * Period dates, reporting currency, and basis for single-period Brinson-Fachler and grid attribution.
 */
export interface AttributionPeriodConfig {
  /**
   * Declared common observation, valuation, FX, and fee basis.
   */
  basis: ReportingBasis;
  /**
   * Reporting currency for returns and weights.
   */
  currency: _common.Currency;
  /**
   * Closing valuation date strictly after [`start`](Self::start).
   */
  end: _common.DateWire;
  /**
   * Opening valuation date of the period.
   */
  start: _common.DateWire;
}
/**
 * The common return, valuation, FX and fee conventions for both sides of an
 * attribution comparison.
 */
export interface ReportingBasis {
  /**
   * Identifier of the benchmark realized return series.
   */
  benchmark_series_id: string;
  /**
   * Identifier of the common fee treatment.
   */
  fees: string;
  /**
   * Identifier of the common FX conversion policy.
   */
  fx: string;
  /**
   * Identifier of the portfolio realized return series.
   */
  portfolio_series_id: string;
  /**
   * Identifier of the common total-return policy, including reinvestment.
   */
  return_policy: string;
  /**
   * Identifier of the common valuation clock, settlement and price basis.
   */
  valuation: string;
}
/**
 * A book represents a folder-like organizational unit within a portfolio.
 *
 * Books can contain positions and/or child books, forming a hierarchical tree.
 * This allows multi-level aggregation (e.g., Americas > Credit > Investment Grade).
 *
 * # Design
 *
 * - Flat position list is default; books are optional
 * - Parent-child relationships tracked via `parent_id` field
 * - Positions reference books via optional `book_id` field
 * - Positions without `book_id` are not in any book
 * - Book hierarchies are expected to be acyclic trees or forests; aggregation
 *   helpers reject cycles and excessively deep nesting instead of recursing
 *   indefinitely. A portfolio supports at most 100,000 books and 512 levels
 *   of ancestry, including the root.
 * - [`Book::child_book_ids`] drives rollup in [`crate::grouping::aggregate_by_book`];
 *   [`crate::Portfolio::validate`] checks parent/child consistency
 *   between child lists and [`Book::parent_id`]
 */
export interface Book {
  /**
   * Child book IDs (for hierarchical organization)
   */
  child_book_ids: _common.Id[];
  /**
   * Unique identifier for this book
   */
  id: _common.Id;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name?: string | null;
  /**
   * Parent book identifier (None for root books)
   */
  parent_id?: _common.Id | null;
  /**
   * Position IDs directly assigned to this book (non-recursive)
   */
  position_ids: _common.Id[];
  /**
   * Book-level tags for grouping and filtering
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Period config and sector weights/returns for Brinson-Fachler attribution.
 */
export interface BrinsonAttributionSource {
  /**
   * Reporting window, currency, and methodology basis.
   */
  config: AttributionPeriodConfig;
  /**
   * Ordered sector partition inputs.
   */
  sectors: SectorPeriod[];
}
/**
 * Per-sector portfolio and benchmark weights and returns for a single period.
 */
export interface SectorPeriod {
  /**
   * Realized benchmark return for the sector; required when `benchmark_weight != 0`
   * and omitted (`None`) when `benchmark_weight == 0`.
   */
  benchmark_return?: number | null;
  /**
   * Exact opening benchmark weight summing to `1` across the partition.
   */
  benchmark_weight: _common.DecimalWire;
  /**
   * Realized portfolio return for the sector; required when `portfolio_weight != 0`
   * and omitted (`None`) when `portfolio_weight == 0`.
   */
  portfolio_return?: number | null;
  /**
   * Exact opening portfolio weight summing to `1` across the partition.
   */
  portfolio_weight: _common.DecimalWire;
  /**
   * Unique, nonblank sector identifier (text and order preserved).
   */
  sector: string;
}
/**
 * Single-period Brinson-Fachler result.
 *
 * Replays [`source`](Self::source) during deserialization and rejects tampered
 * or inconsistent results.
 */
export interface BrinsonPeriodResult {
  /**
   * Benchmark total return for the period, `Σ_i w_b,i · r_b,i`.
   */
  benchmark_return: number;
  /**
   * Portfolio total return for the period, `Σ_i w_p,i · r_p,i`.
   */
  portfolio_return: number;
  /**
   * Per-sector effects, in the order supplied.
   */
  sectors: SectorEffect[];
  /**
   * Validated configuration and raw sector observations for replay checks.
   */
  source: BrinsonAttributionSource;
  /**
   * Sum of allocation effects across sectors.
   */
  total_allocation: number;
  /**
   * Active return, `portfolio_return − benchmark_return`.
   */
  total_excess_return: number;
  /**
   * Sum of interaction effects across sectors.
   */
  total_interaction: number;
  /**
   * Sum of selection effects across sectors.
   */
  total_selection: number;
}
/**
 * Per-sector attribution effects (Brinson-Fachler three-way split).
 */
export interface SectorEffect {
  /**
   * Allocation effect `(w_p − w_b) · (r_b,i − r_b)`.
   */
  allocation: number;
  /**
   * Interaction effect `(w_p − w_b) · (r_p,i − r_b,i)`.
   */
  interaction: number;
  /**
   * Sector identifier (mirrors [`SectorPeriod::sector`]).
   */
  sector: string;
  /**
   * Selection effect `w_b · (r_p,i − r_b,i)`.
   */
  selection: number;
  /**
   * Sum of the three effects — equal to the sector's contribution to active return.
   */
  total: number;
}
/**
 * An exact resolved market quote in a recorded calibration recipe.
 */
export interface CalibrationQuoteCoordinate {
  /**
   * Contractual pillar of the original execution, after holiday adjustments.
   */
  pillar_date: _common.DateWire;
  /**
   * Identifier of the authored market quote, without tenor normalization.
   */
  quote_id: string;
}
/**
 * A candidate instrument that could be added to the portfolio.
 *
 * This represents an instrument not currently held but available for trading.
 * The optimizer can allocate weight to candidates (up to `max_weight`).
 */
export interface CandidatePosition {
  attributes?: {
    [k: string]: AttributeValue;
  };
  entity_id: _common.Id;
  id: _common.Id;
  instrument_spec: _common.InstrumentJson;
  max_weight: number;
  min_weight: number;
  unit: PositionUnit;
}
/**
 * Compounded portfolio vs. benchmark return and Carino-linked effects across multiple periods.
 */
export interface CarinoLinkedAttribution {
  /**
   * Independently compounded active return `G_p − G_b`.
   */
  active_return_compounded: number;
  /**
   * Geometrically compounded benchmark return `∏_t (1 + r_b,t) − 1`.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of per-sector linked allocation effects.
   */
  linked_allocation: number;
  /**
   * Sum of per-sector linked interaction effects.
   */
  linked_interaction: number;
  /**
   * Per-sector Carino-smoothed effects summed across periods.
   */
  linked_sectors: SectorEffect[];
  /**
   * Sum of per-sector linked selection effects.
   */
  linked_selection: number;
  /**
   * Per-period decompositions in chronological order.
   */
  periods: BrinsonPeriodResult[];
  /**
   * Geometrically compounded portfolio return `∏_t (1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
}
/**
 * Options for `aggregate_full_cashflows`.
 */
export interface CashflowAggregationOptions {
  /**
   * When `false` (default), a non-empty [`PortfolioCashflows::issues`]
   * list fails the call. When `true`, remaining positions still
   * contribute to the ladder and issues are returned on the result.
   */
  allow_partial: boolean;
}
/**
 * A position whose instrument could not build its contractual cashflow
 * schedule, so it contributed no classified cashflows to the ladder.
 */
export interface CashflowExtractionIssue {
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: _common.InstrumentType;
  /**
   * Human-readable failure detail.
   */
  message: string;
  /**
   * Position whose cashflow extraction was attempted.
   */
  position_id: _common.Id;
}
/**
 * Configuration for `cell_returns_from_reference`.
 */
export interface CellConfig {
  /**
   * Width of each duration cell, in years. Must be finite and positive.
   */
  width: number;
}
/**
 * One duration cell's base return, observed or filled.
 *
 * This type is *input-reachable*: later stages of duration-matched excess
 * return attribution consume [`DurationCellTable`] values, and the
 * Python/WASM bindings deserialize them from JSON. It therefore denies
 * unknown fields like the other inbound types in this crate, so a
 * misspelled or stale key fails closed instead of being silently dropped.
 */
export interface CellReturn {
  /**
   * Cell base return: simple average of member reference returns, or
   * interpolated/extrapolated when the cell has no members.
   */
  base_return: number;
  /**
   * Human-readable duration-cell label, e.g. `"5.0-5.5"`.
   * In an inbound [`DurationCellTable`] consumed
   * by [`excess_returns`], labels must be non-empty and unique.
   */
  label: string;
  /**
   * Cell lower bound (inclusive), in years.
   */
  lower: number;
  /**
   * `true` if at least one reference instrument fell in this cell,
   * `false` if the value was filled by interpolation or flat
   * extrapolation.
   */
  observed: boolean;
  /**
   * Cell upper bound (exclusive), in years.
   *
   * One exception: the *top* cell (the cell containing the largest
   * reference duration) folds a reference instrument whose duration is
   * numerically equal to `upper` into this cell instead of raising `upper`
   * to start a new, empty cell. This only happens for the single top cell
   * of the table, and only when the largest reference duration is an
   * exact multiple of the configured cell width (e.g. a duration of
   * `2.0` with `width = 0.5` is folded into the `1.5-2.0` cell rather
   * than opening an empty `2.0-2.5` cell). Every other cell boundary is
   * strictly half-open.
   */
  upper: number;
}
/**
 * Single credit ticket and independently checked post-trade balances.
 */
export interface CreditAllocation {
  /**
   * Selected action. No trade wins ties with zero incremental profit.
   */
  action: CreditAction;
  /**
   * Independently reconstructed balances and risk under the selected action.
   */
  after: CreditBook;
  /**
   * Other standalone opportunities in descending incremental profit order.
   */
  alternatives: CreditTicket[];
  /**
   * Absolute funded principal traded in base currency.
   */
  amount: number;
  /**
   * Common decision and input date.
   */
  as_of: _common.DateWire;
  /**
   * Currency used for every amount.
   */
  base_currency: _common.Currency;
  /**
   * Opening balances and the no-trade profit benchmark.
   */
  before: CreditBook;
  /**
   * Limits determining capacity or blocking the trade.
   */
  binding_limits: string[];
  /**
   * Continuous size in the evaluated direction before the minimum ticket.
   */
  capacity: number;
  /**
   * Funded capital including cash in base currency.
   */
  capital: number;
  /**
   * Common return horizon in months.
   */
  horizon_months: number;
  /**
   * Expected net profit improvement in base currency relative to no trade.
   */
  incremental_return: number;
  /**
   * Highest-ranked facility, including the evaluated name for a pass or hold.
   */
  position_id: string;
}
/**
 * Reconciled book totals with fixed horizon economics and the cash leg.
 */
export interface CreditBook {
  /**
   * Uninvested base-currency capital before horizon P&L, negative when a
   * compared policy funds more than the capital.
   */
  cash: number;
  /**
   * Total committed credit including undrawn balances in base currency.
   */
  committed: number;
  /**
   * Expected net credit profit excluding cash, divided by committed capital when positive.
   */
  committed_return?: number | null;
  /**
   * Weighted duration of total capital, in years.
   */
  duration: number;
  /**
   * Expected credit loss in base currency.
   */
  expected_loss: number;
  /**
   * Capital invested in credit, in base currency.
   */
  funded: number;
  /**
   * Expected net credit profit excluding cash, divided by funded principal when positive.
   */
  funded_return?: number | null;
  /**
   * Expected net profit in base currency including cash earnings.
   */
  net_return: number;
  /**
   * Per-facility contributions and remaining group limits in input order.
   */
  positions: CreditContribution[];
  /**
   * Downside scenario loss in base currency.
   */
  stress_loss: number;
  /**
   * Single transaction cost in base currency.
   */
  trade_cost: number;
  /**
   * One-way traded principal divided by capital, excluding the cash leg.
   */
  turnover: number;
}
/**
 * One facility's exposure and additive loss contributions to a book.
 */
export interface CreditContribution {
  /**
   * Total commitment including the undrawn component in base currency.
   */
  committed: number;
  /**
   * Expected loss contribution in base currency.
   */
  expected_loss: number;
  /**
   * Funded principal in base currency.
   */
  funded: number;
  /**
   * Facility identifier from the frozen opportunity set.
   */
  id: string;
  /**
   * Remaining aggregate funded capacity at the ultimate parent in base currency.
   */
  parent_room: number;
  /**
   * Remaining aggregate funded capacity in this grade in base currency.
   */
  rating_room: number;
  /**
   * Remaining aggregate funded capacity in this sector in base currency.
   */
  sector_room: number;
  /**
   * Downside loss contribution in base currency.
   */
  stress_loss: number;
  /**
   * Fraction of funded capital invested in the facility.
   */
  weight: number;
}
/**
 * Standalone alternative to the best ticket, measured against no trade.
 */
export interface CreditTicket {
  /**
   * Recommended trade direction for this facility in isolation.
   */
  action: CreditAction;
  /**
   * Absolute change in funded principal in base currency, zero for no trade.
   */
  amount: number;
  /**
   * Limiting mandate or facility fields, including a blocking minimum ticket.
   */
  binding_limits: string[];
  /**
   * Continuous capacity in the evaluated direction before the minimum ticket.
   */
  capacity: number;
  /**
   * Additional expected net profit versus no trade, in base currency.
   */
  incremental_return: number;
  /**
   * Facility being evaluated.
   */
  position_id: string;
}
/**
 * Dated funded credit book, eligible facilities and hard allocation limits.
 */
export interface CreditAllocationSpec {
  /**
   * Decision date. Every input row must come from this date.
   */
  as_of: _common.DateWire;
  /**
   * Currency of all balances, limits expressed as amounts and decision P&L.
   */
  base_currency: _common.Currency;
  /**
   * Positive funded capital including available cash, in base currency.
   */
  capital: number;
  /**
   * Simple return on cash over the holding period, as a decimal fraction.
   */
  cash_return: number;
  /**
   * Common positive holding period in months for all returns and loss rates.
   */
  horizon_months: number;
  /**
   * Hard limits for both the opening book and the proposed book.
   */
  limits: CreditMandate;
  /**
   * Unique facilities, including eligible candidates at zero funded balance.
   */
  positions: CreditOpportunity[];
}
/**
 * Hard limits applied uniformly to each named group and to the whole book.
 */
export interface CreditMandate {
  /**
   * Minimum uninvested cash in base currency.
   */
  cash_floor: number;
  /**
   * Maximum sum of commitments including undrawn balances, in base currency.
   */
  committed_limit: number;
  /**
   * Maximum capital-weighted duration in years, with zero duration on cash.
   */
  duration_limit: number;
  /**
   * Maximum total expected loss in base currency over the horizon.
   */
  loss_limit: number;
  /**
   * Maximum aggregate funded fraction of capital for any one ultimate parent.
   */
  parent_cap: number;
  /**
   * Maximum aggregate funded fraction of capital for any one rating grade.
   */
  rating_cap: number;
  /**
   * Maximum aggregate funded fraction of capital for any one sector.
   */
  sector_cap: number;
  /**
   * Maximum total loss in the supplied downside scenario, in base currency.
   */
  stress_limit: number;
  /**
   * Maximum one-way funded change divided by capital, excluding the cash leg.
   */
  turnover_cap: number;
}
/**
 * Frozen per-facility economics. Rates are decimal fractions of funded
 * principal over the common horizon. Exposure and loss scale linearly with size.
 */
export interface CreditOpportunity {
  /**
   * Valuation and forecast input date, which must match the book date.
   */
  as_of: _common.DateWire;
  /**
   * Committed amount per unit funded, at least one. Applies before and after a trade.
   */
  commitment_ratio: number;
  /**
   * Nonnegative effective duration in years.
   */
  duration: number;
  /**
   * Expected credit loss per unit funded, deducted once from return.
   */
  expected_loss: number;
  /**
   * Current funded balance in base currency. Zero designates a candidate.
   */
  funded: number;
  /**
   * Unique facility identifier, also used to break ties deterministically.
   */
  id: string;
  /**
   * Largest permitted closing funded balance, allowing for availability and settlement.
   */
  max_funded: number;
  /**
   * Smallest permitted closing funded balance. Set equal to funded to prevent sales.
   */
  min_funded: number;
  /**
   * Minimum absolute amount for a nonzero buy or trim in base currency.
   */
  minimum_ticket: number;
  /**
   * Ultimate parent obligor identifier, independent of the owning account.
   */
  parent: string;
  /**
   * Grade label used for the funded concentration limit.
   */
  rating: string;
  /**
   * Holding-period carry, fees and roll net of funding and hedging, before
   * expected credit loss and trade costs. Exclude embedded default losses.
   */
  return_before_loss: number;
  /**
   * Sector label used for the funded concentration limit.
   */
  sector: string;
  /**
   * Standalone downside loss per unit funded, separate from expected loss.
   */
  stress_loss: number;
  /**
   * One-way implementation cost per absolute unit traded, charged to horizon P&L.
   */
  trade_cost: number;
}
/**
 * One limit that a book breaks.
 */
export interface CreditBreach {
  /**
   * Amount in the book, in the units of the limit. Group caps use base currency.
   */
  actual: number;
  /**
   * Limit that applies, a floor for `cash_floor`, `min_funded` and `minimum_ticket`.
   */
  allowed: number;
  /**
   * Facility, parent, sector or grade concerned, absent for a whole-book limit.
   */
  key?: string | null;
  /**
   * Mandate or facility field, for example `parent_cap` or `minimum_ticket`.
   */
  limit: string;
}
/**
 * The recommended credit ticket beside no trade, equal amounts and the incumbent policy.
 */
export interface CreditPolicies {
  /**
   * Common decision and input date.
   */
  as_of: _common.DateWire;
  /**
   * Currency used for every amount.
   */
  base_currency: _common.Currency;
  /**
   * Funded capital including cash in base currency.
   */
  capital: number;
  /**
   * Common return horizon in months.
   */
  horizon_months: number;
  /**
   * No trade, equal, incumbent (when supplied) and recommended, in that order.
   */
  policies: CreditPolicyResult[];
}
/**
 * One policy's book, the limits it breaks and its outcome.
 */
export interface CreditPolicyResult {
  /**
   * Closing book, with expected profit after costs in `net_return`.
   */
  book: CreditBook;
  /**
   * Every limit the book breaks.
   */
  breaches: CreditBreach[];
  /**
   * True when `breaches` is empty.
   */
  feasible: boolean;
  /**
   * Rule that produced the book.
   */
  policy: AllocationPolicy;
  /**
   * Realized profit after trade cost in base currency, including cash
   * earnings. Absent unless every funded facility has a realized return.
   */
  realized_return?: number | null;
}
/**
 * One credit opportunity set with an optional incumbent policy and realized returns.
 */
export interface CreditPoliciesSpec {
  /**
   * Opening book, candidates and mandate shared by every policy.
   */
  allocation: CreditAllocationSpec;
  /**
   * Closing funded balance by facility ID under the policy in use today, in
   * base currency. Facilities left out keep their opening balance. Omit the
   * map when there is no such policy.
   */
  incumbent?: {
    [k: string]: number;
  } | null;
  /**
   * Realized return by facility ID as a decimal fraction of closing funded
   * principal over the horizon. Include income, exit proceeds and credit
   * losses, net of funding and hedging, but exclude trade cost.
   */
  realized?: {
    [k: string]: number;
  } | null;
}
/**
 * Aggregated credit risk grouped by hierarchy level.
 */
export interface CreditVolReport {
  /**
   * Per-hierarchy-level rollups.
   */
  by_level: LevelVolContribution[];
  /**
   * Position-level breakdown; `None` unless requested.
   */
  by_position?: PositionVolContribution[] | null;
  /**
   * Contribution from the generic credit factor.
   */
  generic: number;
  /**
   * Common covariance and residual forecast horizon, in years.
   */
  horizon_years: number;
  /**
   * Portfolio idiosyncratic contribution.
   */
  idiosyncratic_total: number;
  /**
   * Risk measure used by the underlying decomposition.
   */
  measure: _common.RiskMeasure;
  /**
   * Currency of the monetary risk, squared for variance.
   */
  reporting_currency: _common.Currency;
  /**
   * Total risk under the selected measure.
   */
  total: number;
}
/**
 * Aggregated risk contribution for one hierarchy level.
 */
export interface LevelVolContribution {
  /**
   * Contributions keyed by canonical bucket path.
   */
  by_bucket: {
    [k: string]: number;
  };
  /**
   * Hierarchy level name: the level's dimension key (`"rating"`,
   * `"region"`, `"sector"` or a custom dimension's own key), matching
   * `CreditFactorModel::level_names` and the issuer-tag keys.
   */
  level_name: string;
  /**
   * Total contribution across the level's buckets.
   */
  total: number;
}
/**
 * Position-level credit risk breakdown.
 */
export interface PositionVolContribution {
  /**
   * Systematic factor contribution.
   */
  factor_total: number;
  /**
   * Idiosyncratic contribution.
   */
  idiosyncratic: number;
  /**
   * Portfolio position identifier.
   */
  position_id: _common.Id;
  /**
   * Sum of systematic and idiosyncratic contributions.
   */
  total: number;
}
/**
 * Dated issuer identity and approved ordinary CSR risk bucket.
 */
export interface CsrQuoteClassification {
  /**
   * Information cut of the supplied issuer, bucket and seniority assignment.
   */
  as_of: _common.DateWire;
  /**
   * One-based prescribed non-securitisation CSR bucket.
   */
  bucket: number;
  /**
   * Payment currency of the CDS spread and contractual claims.
   */
  currency: _common.Currency;
  /**
   * Authoritative issuer identifier matching the executed calibration quotes.
   */
  issuer: string;
  /**
   * Seniority of the funded reference claim.
   */
  seniority: _common.Seniority;
  /**
   * Identifier of the classification evidence admitted for this date.
   */
  source_id: string;
}
/**
 * Ordinary non-securitisation CSR sensitivities and signed issuer CDS quote reprices.
 */
export interface CsrQuoteDelta {
  /**
   * Portfolio valuation date for the classification and pricing.
   */
  as_of: _common.DateWire;
  /**
   * Immutable original market fingerprint, before center or quote replay.
   */
  market_hash: string;
  /**
   * Trading book to which all positions and reporting FX belong.
   */
  portfolio_id: string;
  /**
   * Fingerprint of the configuration shared by every center and shocked price.
   */
  pricing_hash: string;
  /**
   * Signed position-level changes before summing by regulated CSR factor.
   */
  quote_risk: CsrQuoteRisk[];
  /**
   * Ordinary non-securitisation credit spread aggregation inputs.
   */
  sensitivities: _common.FrtbSensitivities;
  /**
   * Qualified issuer, currency, seniority, curve and exact quote evidence.
   */
  sources: CsrQuoteSource[];
}
/**
 * Position reprices at an exact issuer credit spread vertex.
 */
export interface CsrQuoteRisk {
  /**
   * Issuer spread curve that was rebuilt on the selected quote.
   */
  curve_id: _common.Id;
  /**
   * Position changes with the held reporting FX evidence.
   */
  positions: RegulatoryQuoteReprice[];
  /**
   * Exact admitted CSR non-securitisation vertex.
   */
  vertex: string;
}
/**
 * One signed position-level repricing difference for an exact regulatory quote vertex.
 */
export interface RegulatoryQuoteReprice {
  /**
   * Baseline value on the held valuation basis in the instrument's currency.
   */
  center_native: _common.Money;
  /**
   * Owner of the position within the trading book.
   */
  entity_id: _common.Id;
  /**
   * Held reporting FX rate in units of reporting currency per native unit.
   * Absent when the currencies match.
   */
  fx_rate?: number | null;
  /**
   * Whether the held FX rate was triangulated through the market pivot.
   * Absent when the currencies match.
   */
  fx_triangulated?: boolean | null;
  /**
   * Signed upward reprice difference in portfolio currency per one percentage point.
   */
  pnl_base_per_pp: number;
  /**
   * Signed upward reprice difference in instrument currency per basis point.
   */
  pnl_native_per_bp: _common.Money;
  /**
   * Position whose risk is represented, after applying its signed quantity.
   */
  position_id: _common.Id;
  /**
   * Signed scaling from the instrument price to the held position.
   */
  position_scale: number;
  /**
   * Value on the same basis after an upward one-basis-point quote replay.
   */
  shocked_native: _common.Money;
}
/**
 * Exact market source and quote grid for one classified issuer CDS curve.
 */
export interface CsrQuoteSource {
  /**
   * Authoritative, dated identity and CSR bucket for the source.
   */
  classification: CsrQuoteClassification;
  /**
   * Exact hazard curve in the issuer market.
   */
  curve_id: _common.Id;
  /**
   * One executed coordinate per prescribed CSR vertex.
   */
  vertices: {
    [k: string]: CalibrationQuoteCoordinate;
  };
}
/**
 * A dated cashflow amount for money-weighted return calculations.
 */
export interface DatedCashflow {
  /**
   * Signed amount from the investor's cash account: contributions are
   * negative; terminal value or distributions back to the investor are
   * positive. Opposite of [`DietzFlow::amount`].
   */
  amount: number;
  /**
   * Cashflow date.
   */
  date: _common.DateWire;
}
export interface DegradedPosition {
  message: string;
  position_id: string;
}
/**
 * A single dated external cashflow within a TWRR sub-period.
 */
export interface DietzFlow {
  /**
   * Signed flow amount from the portfolio's books: positive = contribution
   * into the portfolio; negative = withdrawal. Opposite of
   * [`DatedCashflow::amount`].
   */
  amount: number;
  /**
   * Date the flow enters or leaves the portfolio, within the period.
   */
  date: _common.DateWire;
}
/**
 * A full duration-cell base-return curve built from a reference universe.
 */
export interface DurationCellTable {
  /**
   * Label identifying the reference universe this curve was built from
   * (e.g. `"UST"`, `"SWAP"`).
   */
  base_label: string;
  /**
   * Cells in ascending duration order, spanning
   * `[0, ceil(max_duration / width) * width)` for tables generated by this
   * module. Inbound tables consumed by [`excess_returns`] may contain gaps,
   * but must remain sorted and non-overlapping.
   */
  cells: CellReturn[];
}
/**
 * An entity that can hold positions.
 *
 * Entities represent companies, funds, or other legal entities that
 * own instruments. For standalone instruments (derivatives, FX), use
 * the dummy entity.
 */
export interface Entity {
  /**
   * Unique identifier for the entity
   */
  id: _common.Id;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name?: string | null;
  /**
   * Entity-level tags for grouping and filtering
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * One position's beginning-of-period duration, weight and realized total return, the input to `excess_returns`.
 */
export interface ExcessReturnPosition {
  /**
   * Beginning-of-period duration in years, used to look up the
   * duration-matched cell in the [`DurationCellTable`]. Must be finite,
   * non-negative, and fall inside one of the table's cells; durations in a
   * valid gap are rejected like any other unmatched duration.
   */
  duration: number;
  /**
   * Position identifier, used to name the position in any validation
   * error and echoed onto the matching [`PositionExcess::id`].
   */
  id: string;
  /**
   * Realized period total return (decimal, e.g. `0.0225` = 2.25%). Must
   * be finite.
   */
  total_return: number;
  /**
   * Exact portfolio weight (decimal string on the wire, e.g. `"0.2"` = 20%).
   * Across all positions passed to [`excess_returns`] these must sum
   * exactly to `1`.
   */
  weight: _common.DecimalWire;
}
/**
 * Per-position and portfolio-level duration-matched credit excess return result, produced by `excess_returns`.
 */
export interface ExcessReturnResult {
  /**
   * Label of the base curve the excess returns were measured against
   * (mirrors [`DurationCellTable::base_label`]).
   */
  base_label: string;
  /**
   * Weight-weighted portfolio base return `Σ w_i · base_return_i`.
   */
  portfolio_base_return: number;
  /**
   * Weight-weighted portfolio excess return `Σ w_i · excess_return_i`,
   * accumulated independently from `portfolio_total_return` and
   * `portfolio_base_return` — not computed as their difference. The
   * identity `portfolio_excess_return == portfolio_total_return −
   * portfolio_base_return` holds algebraically for any correct
   * implementation of [`excess_returns`], but computing
   * `portfolio_excess_return` *as* that difference would subtract two
   * large, nearly-equal weighted sums whenever positions' total and base
   * returns share a large common component — exactly the shape of
   * catastrophic cancellation. Accumulating the already-small
   * per-position excesses directly avoids that precision loss; see
   * [`excess_returns`]'s
   * `portfolio_excess_return_avoids_catastrophic_cancellation` test,
   * which constructs such a case and shows the two computations
   * measurably diverge (~3e-9 absolute, against sums of order 1e8).
   */
  portfolio_excess_return: number;
  /**
   * Weight-weighted portfolio total return `Σ w_i · total_return_i`.
   */
  portfolio_total_return: number;
  /**
   * Per-position results, in input order.
   */
  positions: PositionExcess[];
}
/**
 * One position's duration-matched credit excess return.
 *
 * This type is *input-reachable*: the Python/WASM bindings deserialize
 * [`ExcessReturnResult`] (which embeds a `Vec` of these) from JSON, so it
 * denies unknown fields like the other inbound types in this module.
 */
export interface PositionExcess {
  /**
   * The matched cell's base return.
   */
  base_return: number;
  /**
   * Label of the duration cell the position was matched to (mirrors
   * [`CellReturn::label`]).
   */
  cell: string;
  /**
   * `total_return − base_return` for this position.
   */
  excess_return: number;
  /**
   * Position identifier (mirrors [`ExcessReturnPosition::id`]).
   */
  id: string;
}
/**
 * Cash variation margin terms and signed settled balance at exposure valuation.
 */
export interface ExposureCashVm {
  /**
   * Settled cash at the valuation cut before the first modeled call.
   * Positive means held and negative means posted.
   */
  opening_settled: _common.Money;
  /**
   * Terms of the named bilateral agreement in the reporting currency.
   */
  terms: _common.CsaSpec;
}
/**
 * Process, random streams and starting state of an exposure simulation.
 *
 * The time grid is not authored: the exposure engine simulates on its
 * observation dates, as ACT/365 Fixed year fractions from the first date.
 */
export interface ExposurePathSpec {
  /**
   * Emit an antithetic partner after each path, driven by the negated
   * normal draws of the same stream.
   */
  antithetic: boolean;
  /**
   * State at the valuation date, in the layout documented on the
   * [`ProcessSpec`] variant. Mapped spot components must equal the
   * opening market levels.
   */
  initial_state: number[];
  /**
   * Number of independent random streams, in `1..=100_000`. Each stream
   * yields one path, or two when `antithetic` is set.
   */
  num_paths: number;
  /**
   * Process and parameters.
   */
  process: _common.ProcessSpec;
  /**
   * Explicit transition admitted by the process.
   */
  scheme: _common.SchemeSpec;
  /**
   * Root seed of the Philox generator. The same spec always reproduces the
   * same paths bit for bit.
   */
  seed: _common.SeedWire;
  /**
   * Run independent groups on native workers. Must be false on WASM.
   */
  use_parallel: boolean;
}
/**
 * Dated simulated market states, factor mappings, legal scope and optional cash collateral.
 */
export interface ExposureSimulationConfig {
  /**
   * Elected cash variation margin with scheduled calls, settlements and
   * collateral interest. Omit for an uncollateralized calculation.
   */
  cash_vm?: ExposureCashVm | null;
  /**
   * Observation calendar dates, including the portfolio valuation date.
   */
  dates: _common.DateWire[];
  /**
   * Explicit selection and units of each market factor to simulate.
   */
  factors: ExposureFactor[];
  /**
   * Structural counterparty and agreement scope for the supplied positions.
   */
  netting_set: _common.NettingSetId;
  /**
   * Identifier of the authoritative record admitting the supplied book.
   */
  netting_source_id: string;
  /**
   * Exact position IDs in that netting record, qualified as one eligible set.
   */
  position_ids: string[];
  /**
   * Process initialized against the held market. It runs on the
   * observation dates, as ACT/365 Fixed year fractions from the first date.
   * Unmapped state channels remain internal to the process, such as
   * variance driving the equity spot.
   */
  simulation: ExposurePathSpec;
}
/**
 * Assignment results for a portfolio-level factor mapping pass.
 */
export interface FactorAssignmentReport {
  /**
   * Per-position matched dependencies and factor identifiers.
   */
  assignments: PositionAssignment[];
  /**
   * Dependencies that did not match any configured factor.
   */
  unmatched: UnmatchedEntry[];
}
/**
 * Matched factor assignments for a single portfolio position.
 *
 * Every factor matched for a dependency is recorded — hierarchical matchers
 * (e.g. the credit matcher) emit one `(dependency, factor_id, beta)` triple
 * per level, so a single dependency may appear in several mappings.
 */
export interface PositionAssignment {
  /**
   * Selected rule, hierarchy path or issuer authorization per matched dependency.
   */
  evidence: [_common.MarketDependency, MatchEvidence][];
  /**
   * Matched `(dependency, factor_id, beta)` triples for this position.
   */
  mappings: [_common.MarketDependency, _common.Id, number][];
  /**
   * Portfolio position identifier.
   */
  position_id: _common.Id;
}
/**
 * Authored matcher positions for one dependency and instrument.
 */
export interface MatchEvidence {
  /**
   * Zero-based matcher indices, outermost cascade first.
   */
  cascade: number[];
  /**
   * Winner within the selected matcher.
   */
  selection: MatchSelection;
}
/**
 * Single unmatched dependency surfaced during assignment.
 */
export interface UnmatchedEntry {
  /**
   * Dependency that could not be matched.
   */
  dependency: _common.MarketDependency;
  /**
   * Portfolio position identifier.
   */
  position_id: _common.Id;
}
/**
 * One factor's contribution to the factor (allocation) effect.
 */
export interface FactorBrinsonContribution {
  /**
   * Active factor loading `w_k = Σ_i X_ik (h_p,i − h_b,i)`.
   */
  active_loading: number;
  /**
   * Contribution `w_k * f_k` (undemeaned; see module docs).
   */
  contribution: number;
  /**
   * Factor name (mirrors [`FactorBrinsonInput::factor_names`]).
   */
  factor: string;
  /**
   * Benchmark factor return `f_k` supplied by the caller.
   */
  factor_return: number;
}
/**
 * Inputs to `factor_brinson_attribution`: per-asset returns, a factor exposure matrix, and portfolio/benchmark weights.
 */
export interface FactorBrinsonInput {
  /**
   * Asset identifiers, length `n_assets`.
   */
  asset_ids: string[];
  /**
   * Realized asset returns (decimal, e.g. `0.02` = 2%), length `n_assets`.
   */
  asset_returns: number[];
  /**
   * Exact benchmark weight per asset (decimal string on the wire), length
   * `n_assets`. Must sum to `1`.
   */
  benchmark_weights: _common.DecimalWire[];
  /**
   * Row-major factor exposure matrix, `n_assets x n_factors`: asset `i`'s
   * exposure to factor `j` is `exposures[i * n_factors + j]`.
   */
  exposures: number[];
  /**
   * Factor names, length `n_factors` (defines `n_factors`).
   */
  factor_names: string[];
  /**
   * Exact portfolio weight per asset (decimal string on the wire), length
   * `n_assets`. Must sum to `1`.
   */
  portfolio_weights: _common.DecimalWire[];
}
/**
 * Factor-Brinson unified attribution result.
 */
export interface FactorBrinsonResult {
  /**
   * Active return, `portfolio_return − benchmark_return`.
   */
  active_return: number;
  /**
   * Factor (allocation) contribution, `FC = w'f_b` where
   * `w = X'(h_p − h_b)`.
   */
  allocation: number;
  /**
   * Per-asset breakdown of `selection`, in `asset_ids` order.
   */
  asset_contributions: AssetSpecificContribution[];
  /**
   * Benchmark total return, `h_b'r`.
   */
  benchmark_return: number;
  /**
   * Per-factor breakdown of `allocation`, in `factor_names` order.
   */
  factor_contributions: FactorBrinsonContribution[];
  /**
   * Portfolio total return, `h_p'r`.
   */
  portfolio_return: number;
  /**
   * Specific (selection) contribution, `SC = (h_p − h_b)'ε_b`.
   */
  selection: number;
}
/**
 * Base/after delta for a single factor contribution.
 */
export interface FactorContributionDelta {
  /**
   * Absolute change in the reported risk contribution.
   */
  absolute_change: number;
  /**
   * Factor identifier whose contribution changed.
   */
  factor_id: _common.Id;
  /**
   * Relative change in the reported risk contribution (`None` when either baseline or scenario share is undefined).
   */
  relative_change?: number | null;
}
/**
 * P&L profile for one factor across a scenario grid.
 */
export interface FactorPnlProfile {
  /**
   * Reporting currency of all per-position P&L amounts.
   */
  base_currency: _common.Currency;
  /**
   * Size of one shift unit in `bump_units`: the factor's bump from the
   * `BumpSizeConfig` (for example `25.0` for a 25 bp rates bump). The
   * market move at a grid point is `shift * bump_size` in `bump_units`.
   */
  bump_size: number;
  /**
   * Conversion unit of `bump_size` and every move, checked against `coordinate`.
   * One percent denotes 0.01 additive sigma for `vol_points`, or a relative
   * 1% for equity, commodity and FX spot.
   */
  bump_units: _common.BumpUnits;
  /**
   * Financial operation, including relative spot moves and absolute sigma points.
   */
  coordinate: _common.FactorCoordinate;
  /**
   * Identifier of the shocked factor.
   */
  factor_id: _common.Id;
  /**
   * Ordered position identifiers indexing the inner `position_pnls` axis.
   */
  position_ids: string[];
  /**
   * Per-shift P&L vectors indexed as `[shift_idx][position_idx]`.
   */
  position_pnls: number[][];
  /**
   * Scenario shift coordinates in bump-size units.
   */
  shifts: number[];
}
/**
 * Configuration for `campisi_attribution`.
 */
export interface FiAttributionConfig {
  /**
   * Declared common observation, price, FX and fee basis.
   */
  basis: ReportingBasis;
  /**
   * Reporting currency of returns, opening marks and annual cash coupon income.
   */
  currency: _common.Currency;
  /**
   * Closing valuation date strictly after the opening date.
   */
  end: _common.DateWire;
  /**
   * Unique, explicitly ordered sector labels. Include any cash and financing buckets.
   */
  sectors: string[];
  /**
   * Opening valuation date whose observable holdings and rates set the attribution basis.
   */
  start: _common.DateWire;
}
/**
 * Single-period Campisi benchmark-relative attribution result.
 *
 * Replays the recorded position inputs when restored through serde, rejecting
 * any change to dates, basis or computed output that fails native reconciliation.
 */
export interface FiAttributionResult {
  /**
   * Active return `portfolio_return − benchmark_return`.
   */
  active_return: number;
  /**
   * Benchmark-side absolute Campisi split.
   */
  benchmark_components: FiComponents;
  /**
   * Benchmark total return `Σ w_b,j r_b,j`.
   */
  benchmark_return: number;
  /**
   * Portfolio-side absolute Campisi split.
   */
  portfolio_components: FiComponents;
  /**
   * Portfolio total return `Σ w_p,j r_p,j`.
   */
  portfolio_return: number;
  /**
   * Per-sector effects in the declared sector order.
   */
  sectors: FiSectorEffect[];
  /**
   * Source observations and reporting basis used to produce the result.
   */
  source: FiAttributionSource;
  /**
   * Sum of sector active carry effects.
   */
  total_active_carry: number;
  /**
   * Sum of sector active spread effects.
   */
  total_active_spread: number;
  /**
   * Sum of sector active treasury effects.
   */
  total_active_treasury: number;
  /**
   * Sum of sector allocation effects.
   */
  total_allocation: number;
  /**
   * Sum of sector residual effects.
   */
  total_residual: number;
}
/**
 * Absolute Campisi component contributions for one side (portfolio or
 * benchmark), each `Σ_j w_j × component_j`.
 */
export interface FiComponents {
  /**
   * Coupon income effect `Σ w · (coupon / opening mark) · elapsed days / 365`.
   */
  carry: number;
  /**
   * Unexplained return `Σ w · (r − explained)`.
   */
  residual: number;
  /**
   * Spread effect `Σ w · (−SD · Δs)`.
   */
  spread: number;
  /**
   * Sum of the four components — equals the side's total return.
   */
  total: number;
  /**
   * Treasury/duration effect `Σ w · (−MD · Δy)`.
   */
  treasury: number;
}
/**
 * Per-sector benchmark-relative effects.
 */
export interface FiSectorEffect {
  /**
   * Active income effect `w_p (carry_p,i − carry_b,i)`.
   */
  active_carry: number;
  /**
   * Active spread positioning `w_p (spread_p,i − spread_b,i)`.
   */
  active_spread: number;
  /**
   * Active duration positioning `w_p (treasury_p,i − treasury_b,i)`.
   */
  active_treasury: number;
  /**
   * Brinson-Fachler allocation `(w_p − w_b)(r_b,i − r_b)`.
   */
  allocation: number;
  /**
   * Benchmark sector comparator or whole-benchmark return for an off-benchmark sector.
   */
  benchmark_comparator: number;
  /**
   * Observed benchmark sector return per unit of signed sector weight, when held.
   */
  benchmark_return?: number | null;
  /**
   * Benchmark weight in the sector.
   */
  benchmark_weight: number;
  /**
   * Observed portfolio sector return per unit of signed sector weight, when held.
   */
  portfolio_return?: number | null;
  /**
   * Portfolio weight in the sector.
   */
  portfolio_weight: number;
  /**
   * Unexplained active return `w_p (residual_p,i − residual_b,i)`.
   */
  residual: number;
  /**
   * Sector label (mirrors [`FiPositionSnapshot::sector`]).
   */
  sector: string;
  /**
   * Sum of the five effects — the sector's contribution to active return.
   */
  total_active: number;
}
/**
 * Dated source observations retained to check a persisted single-period result.
 */
export interface FiAttributionSource {
  /**
   * Benchmark holdings and observed realized returns.
   */
  benchmark: FiPositionSnapshot[];
  /**
   * Common dated reporting basis and sector axis.
   */
  config: FiAttributionConfig;
  /**
   * Portfolio holdings and observed realized returns.
   */
  portfolio: FiPositionSnapshot[];
}
/**
 * Opening holding and realized period return for one position.
 */
export interface FiPositionSnapshot {
  /**
   * Opening annual cash coupon income in the same currency as the positive mark.
   */
  annual_coupon: _common.Money;
  /**
   * Position identifier unique on its side of the report.
   */
  id: string;
  /**
   * Positive magnitude of the opening market value in reporting currency.
   */
  opening_market_value: _common.Money;
  /**
   * Sector label on the declared sector axis.
   */
  sector: string;
  /**
   * Qualified settlement Z-spread experiment. Omit for an inapplicable leg.
   */
  spread?: FiQuoteLeg | null;
  /**
   * Realized total return over the request interval on the declared basis, in decimals.
   */
  total_return: number;
  /**
   * Opening-selected Treasury or government tenor experiment. Omit for an inapplicable leg.
   */
  treasury?: FiQuoteLeg | null;
  /**
   * Exact signed fraction of net opening capital, summing to one per side.
   */
  weight: _common.DecimalWire;
}
/**
 * Matched observations and opening normalized price sensitivity for one Campisi leg.
 */
export interface FiQuoteLeg {
  /**
   * Closing level under the opening experiment's unchanged definition.
   */
  closing: FiQuote;
  /**
   * Opening normalized sensitivity per decimal annual yield or spread change, in years.
   */
  duration: number;
  /**
   * Opening level of the relevant yield or spread experiment.
   */
  opening: FiQuote;
  /**
   * Stable matching basis of the shock used to measure opening duration.
   */
  sensitivity_basis: string;
}
/**
 * Observation used to identify an opening or closing yield or spread quote.
 */
export interface FiQuote {
  /**
   * Identifier of the quote experiment including the qualified curve, tenor or claim,
   * clock, compounding, and settlement convention.
   */
  basis: string;
  /**
   * Absolute annual decimal yield or spread observed on the request's endpoint date.
   */
  rate: number;
}
/**
 * Multi-period Carino-linked Campisi attribution.
 */
export interface FiCarinoLinkedResult {
  /**
   * Independently compounded active return, computed before projecting the two side returns.
   */
  active_return_compounded: number;
  /**
   * Geometrically compounded benchmark return.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of linked active carry effects.
   */
  linked_active_carry: number;
  /**
   * Sum of linked active spread effects.
   */
  linked_active_spread: number;
  /**
   * Sum of linked active treasury effects.
   */
  linked_active_treasury: number;
  /**
   * Sum of linked allocation effects.
   */
  linked_allocation: number;
  /**
   * Sum of linked residual effects.
   */
  linked_residual: number;
  /**
   * Per-sector linked effects; their grand total reconstructs the
   * compounded active return exactly.
   */
  linked_sectors: FiLinkedSectorEffect[];
  /**
   * Per-period single-period results, in chronological order.
   */
  periods: FiAttributionResult[];
  /**
   * Geometrically compounded portfolio return `∏(1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
}
/**
 * Carino-linked per-sector FI effects summed across periods.
 */
export interface FiLinkedSectorEffect {
  /**
   * Linked active carry effect.
   */
  active_carry: number;
  /**
   * Linked active spread effect.
   */
  active_spread: number;
  /**
   * Linked active treasury effect.
   */
  active_treasury: number;
  /**
   * Linked allocation effect.
   */
  allocation: number;
  /**
   * Linked residual effect.
   */
  residual: number;
  /**
   * Sector label.
   */
  sector: string;
  /**
   * Sum of the five linked effects.
   */
  total_active: number;
}
/**
 * Position reported outside the admitted ordinary delta grids.
 */
export interface FrtbUnmappedPosition {
  /**
   * Original position identifier in the portfolio.
   */
  position_id: _common.Id;
  /**
   * Classification of why this position supplies no rows.
   */
  reason: OrdinaryDeltaStatus;
}
/**
 * Ordinary GIRR regulatory inputs and their signed position-level quote reprices.
 */
export interface GirrQuoteDelta {
  /**
   * Valuation date held fixed across all reprices.
   */
  as_of: _common.DateWire;
  /**
   * Content fingerprint of the center market, including its calibration evidence.
   */
  market_hash: string;
  /**
   * Identifier of the trading book whose positions and sign were priced.
   */
  portfolio_id: string;
  /**
   * Content fingerprint of the chosen pricing configuration.
   */
  pricing_hash: string;
  /**
   * Position-level signed differences in input target order.
   */
  quote_risk: GirrQuoteRisk[];
  /**
   * Aggregation inputs for the ordinary yield-curve component of GIRR.
   */
  sensitivities: _common.FrtbSensitivities;
}
/**
 * Signed FRTB GIRR contributions for one qualified quote and their position reprices.
 */
export interface GirrQuoteRisk {
  /**
   * Position basis and signed contributions before aggregation.
   */
  positions: RegulatoryQuoteReprice[];
  /**
   * Exact regulatory target and source binding for every included reprice.
   */
  target: GirrQuoteTarget;
}
/**
 * Source and grouping for one qualified ordinary GIRR delta vertex.
 */
export interface GirrQuoteTarget {
  /**
   * Recorded quote ID and exact contractual pillar of the target source.
   */
  quote: CalibrationQuoteCoordinate;
  /**
   * Risk currency used to bucket the factor, independent of PV currency.
   */
  risk_currency: _common.Currency;
  /**
   * Exact grouping ID for this yield curve, preserving the regulated subcurve.
   */
  risk_curve_id: _common.Id;
  /**
   * Curve representation, roles, and dependency replay basis.
   */
  source: GirrQuoteSource;
  /**
   * Qualified regulatory vertex, matching an admitted ordinary GIRR label.
   */
  vertex: string;
}
/**
 * Single-period hierarchical grid attribution result.
 *
 * Replays [`source`](Self::source) during deserialization and rejects tampered
 * or inconsistent results.
 */
export interface GridAttributionResult {
  /**
   * Active return `r^P − r^B`.
   */
  active_return: number;
  /**
   * Benchmark total return `r^B = Σ_t x_t^B r_t^B`.
   */
  benchmark_return: number;
  /**
   * Per-cell curve effects, in first-appearance order.
   */
  curve_effects: GridCellEffect[];
  /**
   * Portfolio total return `r^P = Σ_t x_t^P r_t^P`.
   */
  portfolio_return: number;
  /**
   * Per-(cell, sector) allocation and selection effects, in first-appearance order
   * (cells, then sectors within each cell).
   */
  sector_effects: GridSectorEffect[];
  /**
   * Validated configuration and raw side positions for replay checks.
   */
  source: GridAttributionSource;
  /**
   * Sum of the curve effects.
   */
  total_curve: number;
  /**
   * Sum of the sector allocation effects.
   */
  total_sector: number;
  /**
   * Sum of the selection effects.
   */
  total_selection: number;
}
/**
 * Per-cell curve (duration-cell positioning) effect.
 */
export interface GridCellEffect {
  /**
   * Benchmark cell return, `r_t^B`. For a cell absent from the benchmark
   * this is the out-of-benchmark fallback (`r_t^P`); see the module docs.
   */
  benchmark_cell_return: number;
  /**
   * Benchmark net weight in the cell, `x_t^B`.
   */
  benchmark_weight: number;
  /**
   * Duration-cell label.
   */
  cell: string;
  /**
   * Curve effect `(x_t^P − x_t^B)(r_t^B − r^B)`.
   */
  curve_effect: number;
  /**
   * Portfolio net weight in the cell, `x_t^P`.
   */
  portfolio_weight: number;
}
/**
 * Allocation and selection effects for one (cell, sector).
 */
export interface GridSectorEffect {
  /**
   * Allocation effect `x_t^P (z_st^P − z_st^B)(r_st^B − r_t^B)`.
   */
  allocation_effect: number;
  /**
   * Duration-cell label.
   */
  cell: string;
  /**
   * Sector label within the cell.
   */
  sector: string;
  /**
   * Selection effect `y_st^P (r_st^P − r_st^B)`.
   */
  selection_effect: number;
}
/**
 * Period config and portfolio/benchmark positions for hierarchical grid attribution.
 */
export interface GridAttributionSource {
  /**
   * Benchmark positions/buckets.
   */
  benchmark: GridPosition[];
  /**
   * Reporting window, currency, and methodology basis.
   */
  config: AttributionPeriodConfig;
  /**
   * Portfolio positions/buckets.
   */
  portfolio: GridPosition[];
}
/**
 * One position (or pre-aggregated bucket) in a duration-cell x sector grid,
 * for one period and one side (portfolio or benchmark).
 *
 * Exact opening decimal weights must sum to `1` across all positions on each
 * side. Returns are decimals (`0.02` = 2%).
 */
export interface GridPosition {
  /**
   * Duration-cell label, such as `"5.0-5.5"` for a duration bucket.
   * Any string key is accepted independently of how cells were built.
   */
  cell: string;
  /**
   * Sector bucket label within the cell.
   */
  sector: string;
  /**
   * Realized total return for the period (decimal).
   */
  total_return: number;
  /**
   * Exact opening weight as a fraction of the whole side at period start.
   */
  weight: _common.DecimalWire;
}
/**
 * Multi-period Carino-linked hierarchical grid attribution.
 */
export interface GridCarinoLinkedResult {
  /**
   * Independently compounded active return `G_p − G_b`.
   */
  active_return_compounded: number;
  /**
   * Geometrically compounded benchmark return, `∏_t (1 + r_b,t) − 1`.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of per-period Carino-scaled curve effects.
   */
  linked_curve: number;
  /**
   * Sum of per-period Carino-scaled sector allocation effects.
   */
  linked_sector: number;
  /**
   * Sum of per-period Carino-scaled selection effects.
   */
  linked_selection: number;
  /**
   * Per-period single-period grid attribution results, in chronological order.
   */
  periods: GridAttributionResult[];
  /**
   * Geometrically compounded portfolio return, `∏_t (1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
}
/**
 * One unique, content-addressed instrument artifact.
 */
export interface InstrumentArtifact {
  /**
   * Immutable producer revision ID or content-addressed artifact ID.
   */
  artifact_id: string;
  /**
   * Optional claimed canonical digest, verified before decoding.
   */
  content_hash?: string | null;
  /**
   * Optional producer dependency claim, checked against runtime extraction.
   */
  dependencies?: _common.MarketDependencies | null;
  /**
   * Full typed, strict instrument envelope.
   */
  envelope: _common.InstrumentEnvelope;
}
/**
 * Result of geometrically linking sub-period returns.
 */
export interface LinkedReturn {
  /**
   * Annualised return under ACT/365F when `end` is on or after the first
   * calendar anniversary of `start`; `None` for shorter horizons per GIPS 2020.
   */
  annualised?: number | null;
  /**
   * Cumulative return over `[start, end]`: `Π(1 + r_i) − 1`.
   */
  cumulative: number;
  /**
   * Closing valuation date of the linked return sequence.
   */
  end: _common.DateWire;
  /**
   * Whether `annualised` is populated (`end >= start.add_months(12)`).
   */
  is_annualised: boolean;
  /**
   * Number of sub-periods linked.
   */
  num_periods: number;
  /**
   * Opening valuation date of the linked return sequence.
   */
  start: _common.DateWire;
  /**
   * Whether the final sub-period terminated with an exact `-100%` loss.
   * A displayed return of `-1.0` can also arise by rounding positive wealth.
   */
  terminal_loss: boolean;
}
/**
 * Nanoseconds spent in each sequential materialization phase.
 *
 * Native values retain `std::time::Instant` precision. On WASM, values are
 * derived from the host's monotonic `performance.now()` clock and rounded to
 * nanoseconds, so their effective precision remains host-defined and a phase
 * shorter than the host clock resolution may legitimately report zero.
 */
export interface MaterializationPhases {
  /**
   * Ordered runtime position construction time.
   */
  build_positions: number;
  /**
   * Unique instrument decoding and dependency extraction time.
   */
  decode_instruments: number;
  /**
   * Portfolio index rebuilding and final invariant validation time.
   */
  index_build: number;
  /**
   * Outer bundle parsing time.
   */
  parse: number;
  /**
   * Post-parse count-limit, contract, reference, dependency-shape, and
   * content-hash validation time.
   */
  validate_versions: number;
}
/**
 * Outcome metadata for one successful portfolio materialization.
 */
export interface MaterializationReport {
  /**
   * Number of unique artifacts served from the shared decode cache.
   */
  cache_hits: number;
  /**
   * Sum of normalized market-dependency keys over unique artifacts.
   */
  dependencies: number;
  /**
   * Number of encoded bytes in the input bundle.
   */
  input_bytes: number;
  /**
   * Sequential phase timings in nanoseconds.
   */
  phase_nanos: MaterializationPhases;
  /**
   * Number of ordered positions materialized.
   */
  positions: number;
  /**
   * Bounded non-fatal diagnostics retained during loading.
   */
  report: _common.ValidationReport;
  /**
   * Whether the host supplied a monotonic clock for every phase.
   *
   * When false, unavailable phase values are represented as zero in
   * `phase_nanos` and must not be interpreted as measured durations.
   */
  timing_available: boolean;
  /**
   * Number of unique instrument artifacts in the input bundle.
   */
  unique_instruments: number;
}
export interface PercentageMaterializedPositionWire {
  /**
   * Identifier of the compiled artifact the instrument was resolved from.
   */
  artifact_id: string;
  /**
   * Typed classification tags used for grouping and scenario selection.
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Legal entity or book the position belongs to, used for rollups.
   */
  entity_id: string;
  /**
   * Position identifier, unique within the materialized portfolio.
   */
  id: string;
  /**
   * Identifier of the instrument this position holds.
   */
  instrument_id: string;
  /**
   * Free-form metadata carried through unchanged; not interpreted here.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Holding size expressed as a percentage of the referenced notional.
   */
  quantity: PercentageQuantityWire;
  /**
   * Unit discriminator; always `percentage` for this variant.
   */
  unit: PercentagePositionUnitWire;
}
export interface NonPercentageMaterializedPositionWire {
  /**
   * Identifier of the compiled artifact the instrument was resolved from.
   */
  artifact_id: string;
  /**
   * Typed classification tags used for grouping and scenario selection.
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Legal entity or book the position belongs to, used for rollups.
   */
  entity_id: string;
  /**
   * Position identifier, unique within the materialized portfolio.
   */
  id: string;
  /**
   * Identifier of the instrument this position holds.
   */
  instrument_id: string;
  /**
   * Free-form metadata carried through unchanged; not interpreted here.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Holding size in the unit named by `unit`. Negative values are short
   * positions.
   */
  quantity: number;
  /**
   * Unit `quantity` is expressed in, such as notional, shares, or contracts.
   */
  unit: NonPercentagePositionUnitWire;
}
/**
 * One decoded portfolio risk coordinate with basis, coverage and per-entity totals.
 */
export interface MetricSeriesEntry {
  /**
   * Owner-declared financial basis of the contributions.
   */
  basis: _common.MetricBasis;
  /**
   * Per-entity sums on the same financial basis, in ascending position-id
   * first-appearance order.
   */
  by_entity: {
    [k: string]: number;
  };
  /**
   * True when the full metric key has one complete, unambiguous total.
   */
  complete: boolean;
  /**
   * Decoded key components after the base metric, e.g. `["USD-OIS", "10y"]`
   * for `bucketed_dv01::USD-OIS::10y`.
   */
  components: string[];
  /**
   * Reporting currency for monetary values, absent for factor quantities.
   */
  currency?: _common.Currency | null;
  /**
   * Holdings whose missing contributions prevent complete coverage.
   */
  missing_positions: _common.Id[];
  /**
   * Calendar-day horizon for theta, absent for non-period measures.
   */
  theta_period_days?: number | null;
  /**
   * Signed portfolio sum on this series point's reported basis.
   */
  total: number;
}
/**
 * Margin results for a single netting set.
 */
export interface NettingSetMargin {
  as_of: _common.DateWire;
  csa_id?: string | null;
  degraded_position_ids?: _common.Id[];
  im_breakdown: {
    [k: string]: _common.Money;
  };
  im_methodology: _common.ImMethodology;
  initial_margin: _common.Money;
  is_approximate: boolean;
  netting_set_id: _common.NettingSetId;
  position_count: number;
  sensitivities?: _common.SimmSensitivitiesJson | null;
  total_margin: _common.Money;
  variation_margin: _common.Money;
}
/**
 * Portfolio-level P&L attribution result.
 *
 * Aggregates P&L attribution across all positions with currency conversion
 * to portfolio base currency.
 *
 * # FX Translation Effects
 *
 * For positions denominated in currencies other than the portfolio's base currency,
 * the attribution includes FX translation effects. The `total_pnl` field represents
 * the **all-in P&L** including both:
 *
 * 1. **Instrument-level P&L** converted to base currency at T₁ FX rates
 * 2. **FX translation P&L** from the revaluation of opening principal
 *
 * The decomposition is:
 *
 * ```text
 * total_pnl = sum(factor_pnl_at_T1_FX) + fx_translation_pnl + residual
 * ```
 *
 * Where each factor bucket (carry, rates, credit, vol, etc.) is converted to
 * base currency using the T₁ FX rate. This means the implicit FX translation
 * of the P&L *flow* (i.e., `PnL_native × (FX_T1 - FX_T0)`) is absorbed into
 * each factor bucket rather than isolated in `fx_translation_pnl`.
 *
 * `fx_translation_pnl` captures **only** the revaluation of the opening
 * principal:
 *
 * ```text
 * fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
 * ```
 *
 * This convention is consistent with systems that convert factor P&L at
 * closing rates and report principal revaluation separately.
 *
 * # Note on by_position Attribution
 *
 * The `by_position` map contains instrument-currency attribution before FX
 * translation effects are applied. To reconcile with `total_pnl`, apply the
 * FX rates and add the principal revaluation effect.
 *
 * # Conventions
 *
 * The portfolio-level aggregates are reported in portfolio base currency,
 * while `by_position` remains in each instrument's native currency so callers
 * can inspect raw instrument attribution before FX translation.
 */
export interface PortfolioAttribution {
  /**
   * Attribution by position in instrument-native currency.
   *
   * Note: These values are in each instrument's native currency and do not
   * include FX translation effects. Use the portfolio-level aggregates for
   * base-currency totals.
   */
  by_position: {
    [k: string]: _common.PnlAttribution;
  };
  /**
   * Carry P&L (theta + accruals) in base currency.
   */
  carry: _common.Money;
  /**
   * Base correlation curves P&L in base currency.
   */
  correlations_pnl: _common.Money;
  /**
   * Credit hazard curves P&L in base currency.
   */
  credit_curves_pnl: _common.Money;
  /**
   * Cross-factor interaction P&L in base currency.
   *
   * Aggregated from each position's native-currency `cross_factor_pnl`
   * after conversion to portfolio base currency.
   */
  cross_factor_pnl: _common.Money;
  /**
   * FX rate changes P&L in base currency.
   *
   * This captures FX exposure within instruments (e.g., cross-currency swaps),
   * not the translation effect from converting instrument P&L to base currency.
   */
  fx_pnl: _common.Money;
  /**
   * FX policy applied translating positions into the base currency
   * (factors at T1 FX, opening principal's FX move in
   * `fx_translation_pnl`). `None` when every position is in the base
   * currency.
   */
  fx_policy?: _common.FxPolicyMeta | null;
  /**
   * FX translation P&L from revaluing opening principal to base currency.
   *
   * For cross-currency positions, this captures the effect of FX rate changes
   * on the T₀ position value:
   *
   * ```text
   * fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
   * ```
   *
   * Note: The implicit FX translation of each factor's P&L flow
   * (converting native-currency factor P&L at T₁ FX rather than T₀ FX) is
   * absorbed into the respective factor buckets (carry, rates, etc.) and is
   * **not** included here.
   *
   * This is separate from `fx_pnl` which captures FX exposure within instruments.
   */
  fx_translation_pnl: _common.Money;
  /**
   * Inflation curves P&L in base currency.
   */
  inflation_curves_pnl: _common.Money;
  /**
   * Market scalars P&L in base currency.
   */
  market_scalars_pnl: _common.Money;
  /**
   * Model parameters P&L in base currency.
   */
  model_params_pnl: _common.Money;
  /**
   * Diagnostic notes merged from the position attributions.
   */
  notes?: string[];
  /**
   * Interest rate curves P&L in base currency.
   */
  rates_curves_pnl: _common.Money;
  /**
   * Residual P&L (unexplained) in base currency.
   */
  residual: _common.Money;
  /**
   * True if any constituent position's attribution was flagged invalid
   * (for example, a non-finite factor sensitivity — see
   * [`PnlAttribution::result_invalid`]). When `true`, the portfolio
   * aggregates and [`PortfolioAttribution::reconciliation_check`] are not
   * trustworthy and must not be relied on for reporting.
   */
  result_invalid: boolean;
  /**
   * Total portfolio P&L in base currency.
   *
   * This is the **all-in P&L** that includes:
   * - All factor attributions converted to base currency at T₁ rates
   * - FX translation effects from opening principal revaluation
   *
   * Note: This differs from a simple sum of factor attributions because
   * cross-currency positions include FX translation P&L on the principal.
   */
  total_pnl: _common.Money;
  /**
   * Implied volatility changes P&L in base currency.
   */
  vol_pnl: _common.Money;
}
/**
 * One scaled portfolio cash settlement derived from an instrument schedule.
 *
 * The ladder is a cash view: only cash-settlement rows become events, so PIK
 * capitalization and default write-downs (noncash balance events) are not
 * exported as amounts (record CORE-CONVENTIONS-015 #11).
 */
export interface PortfolioCashflowEvent {
  /**
   * Accrual factor used to compute the event when available.
   */
  accrual_factor: number;
  /**
   * Position-scaled amount.
   */
  amount: _common.Money;
  /**
   * Payment date.
   */
  date: _common.DateWire;
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: _common.InstrumentType;
  /**
   * Cashflow classification preserved from the instrument schedule.
   */
  kind: _common.CFKind;
  /**
   * Position contributing the event.
   */
  position_id: _common.Id;
  /**
   * Effective rate used to compute the event when available.
   */
  rate?: number | null;
  /**
   * Optional reset date for floating coupons.
   */
  reset_date?: _common.DateWire | null;
}
/**
 * Per-position cashflow summary, including empty-schedule intent metadata.
 */
export interface PortfolioCashflowPositionSummary {
  /**
   * Number of emitted cash-settlement events after schedule construction.
   */
  event_count: number;
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: _common.InstrumentType;
  /**
   * Position identifier.
   */
  position_id: _common.Id;
  /**
   * Schedule representation carried by the instrument.
   */
  representation: _common.CashflowRepresentation;
}
/**
 * Rich portfolio cashflow ladder preserving event classifications.
 */
export interface PortfolioCashflows {
  /**
   * Aggregated totals by date, currency, and `CFKind`.
   */
  by_date: {
    /**
     * This interface was referenced by `undefined`'s JSON-Schema definition
     * via the `patternProperty` "^(?:[0-9]{4}|-(?:[1-9][0-9]{3}|0[1-9][0-9]{2}|00[1-9][0-9]|000[1-9]))-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])$".
     */
    [k: string]: {
      [k: string]: {
        [k: string]: _common.Money;
      };
    };
  };
  /**
   * Per-position event drill-down keyed by position ID.
   */
  by_position: {
    [k: string]: PortfolioCashflowEvent[];
  };
  /**
   * Scaled cashflow events for all supported positions, sorted by payment date.
   */
  events: PortfolioCashflowEvent[];
  /**
   * FX policy applied by [`Self::collapse_to_base_by_date_kind`].
   *
   * Stamped so callers do not infer a spot-on-payment-date conversion from
   * [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`].
   */
  fx_collapse_policy: CashflowFxPolicy;
  /**
   * Extraction issues for unsupported instruments and provider failures.
   */
  issues: CashflowExtractionIssue[];
  /**
   * Metadata for represented positions, including explicit no-residual schedules.
   */
  position_summaries: {
    [k: string]: PortfolioCashflowPositionSummary;
  };
}
/**
 * Exact sources for ordinary portfolio GIRR yield and single-name CDS CSR delta.
 */
export interface PortfolioFrtbConfig {
  /**
   * Admitted single-name CDS issuer classifications and their original spread quotes.
   */
  csr_sources: CsrQuoteSource[];
  /**
   * One admitted rate quote coordinate per required ordinary GIRR vertex and curve role.
   */
  girr_targets: GirrQuoteTarget[];
}
/**
 * Qualified ordinary portfolio delta grids, evidence and position coverage.
 */
export interface PortfolioFrtbSensitivitiesResult {
  /**
   * Exact single-name spread reprices and the dated issuer classification.
   */
  csr: CsrQuoteDelta;
  /**
   * Exact rate reprices and the unchanged pricing and FX basis.
   */
  girr: GirrQuoteDelta;
  /**
   * Active positions considered for at least one supported ordinary delta family.
   */
  positions_mapped: number;
  /**
   * Positions with a delta family missing from this result, in portfolio
   * order: positions outside the workflow entirely, and admitted bonds whose
   * CSR delta has no source ([`OrdinaryDeltaStatus::MissingCsrBridge`];
   * these are also counted in `positions_mapped` for GIRR).
   */
  positions_unmapped: FrtbUnmappedPosition[];
  /**
   * Ordinary GIRR and non-securitisation CSR deltas in reporting currency per percentage point.
   */
  sensitivities: _common.FrtbSensitivities;
}
/**
 * Portfolio fields shared by every materialized position.
 */
export interface PortfolioHeader {
  /**
   * Valuation date for the materialized portfolio.
   */
  as_of: _common.DateWire;
  /**
   * Reporting currency used for portfolio aggregation.
   */
  base_currency: _common.Currency;
  /**
   * Optional book hierarchy keyed by stable book IDs.
   */
  books?: {
    [k: string]: Book;
  };
  /**
   * Entities keyed by their stable IDs in deterministic order.
   */
  entities: {
    [k: string]: Entity;
  };
  /**
   * Stable portfolio identifier.
   */
  id: string;
  /**
   * Extension metadata retained as part of the persisted bundle.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Optional human-readable portfolio name.
   */
  name?: string | null;
  /**
   * Portfolio-level grouping and classification tags.
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Portfolio-wide margin calculation results.
 */
export interface PortfolioMarginResult {
  as_of: _common.DateWire;
  base_currency: _common.Currency;
  by_csa: {
    [k: string]: _common.ImCollateralResult;
  };
  degraded_positions: DegradedPosition[];
  netting_sets: NettingSetMargin[];
  notes?: DegradedPosition[];
  positions_without_margin: number;
  total_im_transfer: _common.Money;
  total_initial_margin: _common.Money;
  total_margin: _common.Money;
  total_positions: number;
  total_required_im_collateral: _common.Money;
  total_segregated_im: _common.Money;
  total_variation_margin: _common.Money;
}
/**
 * Strict, versioned, content-addressed portfolio materialization bundle.
 */
export interface PortfolioMaterializationEnvelope {
  /**
   * Unique strict instrument envelopes referenced by positions.
   */
  instruments: InstrumentArtifact[];
  /**
   * Portfolio fields that do not contain runtime instrument trait objects.
   */
  portfolio: PortfolioHeader;
  /**
   * Positions in the order required by the reconstructed portfolio.
   */
  positions: MaterializedPosition[];
  /**
   * Exact materialization contract marker.
   */
  schema: PortfolioMaterializationSchema;
}
/**
 * Complete portfolio metrics results.
 *
 * Holds both aggregated metrics and per-position values returned
 * by `aggregate_metrics`.
 *
 * Only complete, unambiguous totals are exposed through the key-only
 * accessors. Inspect [`Self::subtotals`] for separate shock bases, theta
 * horizons and incomplete groups. A position with no applicable measure
 * does not contribute a zero or prevent a complete total.
 */
export interface PortfolioMetrics {
  /**
   * Aggregated metrics (summable only)
   */
  aggregated: {
    [k: string]: AggregatedMetric;
  };
  /**
   * Metrics by position with signed sizing and native currency context.
   *
   * Size-linear measures (sensitivities and the unqualified Greeks
   * `delta`, `gamma`, `vega`, ...) are position-sized: multiplied by the
   * position's signed quantity scale. Ratios and levels (`ytm`,
   * `duration`, prices) stay per unit.
   */
  by_position: {
    [k: string]: PositionMetrics;
  };
  /**
   * Positions with an admitted PV but a failed risk batch. Affected
   * sums are labeled with the actual missing positions in [`Self::subtotals`].
   */
  degraded_positions?: _common.Id[];
  /**
   * Positions each requested metric was not computed for, because their
   * instrument type has no calculator for it, keyed by metric.
   *
   * Mirrored from every
   * [`PositionValue::inapplicable_metrics`](crate::valuation::PositionValue::inapplicable_metrics).
   * Such a position contributes nothing to that metric's total. That is
   * complete when the instrument truly has no such exposure, but not when it
   * does and simply lacks a calculator (a basket of bonds asked for `dv01`),
   * so a total should be read together with this list.
   */
  inapplicable_positions?: {
    [k: string]: _common.Id[];
  };
  /**
   * Distinct financial bases or incomplete sums grouped by the original key.
   * A key appears here or in [`Self::aggregated`], never both. A group
   * requires at least one successful contribution, including an actual zero.
   */
  subtotals?: {
    [k: string]: AggregatedMetric[];
  };
  /**
   * Metric identifiers present in [`by_position`](Self::by_position) that
   * were not aggregated into a portfolio total because they are not
   * summable across positions (for example `ytm`, `duration`, or any
   * measure lacking a compatible owner declaration).
   *
   * Sorted and de-duplicated. The per-position values remain available in
   * `by_position` in their native currency.
   */
  unaggregated_metrics?: string[];
}
/**
 * Position-level metrics with explicit native currency context.
 */
export interface PositionMetrics {
  /**
   * Native currency for this position's valuation and non-summable metrics.
   */
  currency: _common.Currency;
  /**
   * Producer metadata keyed by the complete factor coordinate.
   */
  metric_bases?: {
    [k: string]: _common.MetricBasis;
  };
  /**
   * Original quote units and economic denominators declared by the producer.
   */
  metric_conventions?: {
    [k: string]: _common.MetricConvention;
  };
  /**
   * Failed calculator or dependency and the requested keys withheld with it.
   * Present even if this position published no measures.
   */
  metric_failure?: _common.MetricFailure | null;
  /**
   * Metric values for the position: size-linear measures position-sized,
   * ratios and levels per unit.
   */
  metrics: {
    [k: string]: number;
  };
  /**
   * Measures whose signed native value is outside binary64 range.
   * Their converted value may still be representable in a monetary total.
   */
  unrepresentable_metrics?: _common.MetricId[];
}
/**
 * Canonical typed v1 output from portfolio optimization.
 */
export interface PortfolioOptimizationResult {
  /**
   * Names of the approximately binding constraints (slack within the row's
   * scale-aware feasibility tolerance of zero, stored as canonical `0.0` in
   * `constraint_slacks`), in slack order, including any position held at a
   * declared weight bound (`position_limits[BBB].max`); empty for an
   * infeasible solve.
   */
  binding_constraints: string[];
  /**
   * Constraint slack values (positive = slack, zero ≈ binding); undefined
   * averages use the `"nan"` sentinel.
   *
   * Keyed by the constraint's label; an unlabeled metric bound reports as
   * `metric_bound[<index>]` (its index in the problem's constraint list),
   * the budget as `budget` and an unlabeled turnover cap as `turnover`.
   * Each declared weight bound of a traded position reports per side as
   * `<label>[<position_id>].min` (slack `w - min`) or `.max` (slack
   * `max - w`): `<label>` is the `WeightBounds` label (`weight_bounds`
   * when unlabeled) or `candidate_bounds` for a candidate's own bounds.
   * Default boxes and held positions report none.
   */
  constraint_slacks: {
    [k: string]: _common.NonFiniteF64Wire;
  };
  /**
   * Pre‑trade weights (current portfolio state).
   */
  current_weights: {
    [k: string]: number;
  };
  /**
   * Positions whose pricing failed, so that their PV came from the PV-only
   * fallback and they reported no metrics: any metric the problem reads
   * entered as missing (see [`Self::missing_metric_positions`]). Only under
   * the `Zero` and `Exclude` policies; `Strict` fails instead.
   */
  degraded_positions?: _common.Id[];
  /**
   * Implied target quantities for each position (units / face / notional).
   *
   * Reconstruction depends on the weighting scheme and is always written
   * in `Position::quantity` units (lots, shares, face multiplier, or
   * percentage points):
   * - `ValueWeight`: convert the target PV share through `pv_per_unit`
   *   (base PV per 1.0 of `scale_factor()`) and map scale back to quantity
   * - `NotionalWeight`: convert the target notional share through
   *   `|instrument.notional().amount()|` and map scale back to quantity
   * - `UnitScaling`: treat the optimized weight as a quantity multiplier of
   *   the existing position (the scheme admits no candidates)
   *
   * Held existing positions retain their exact current quantity under every
   * scheme, including positions with zero or negligible present value.
   */
  implied_quantities: {
    [k: string]: number;
  };
  /**
   * Optional user-supplied problem label.
   */
  label?: string | null;
  /**
   * Configuration and numerical provenance from the solve.
   */
  meta: _common.ResultsMeta;
  /**
   * Positions missing an input the objective or a metric bound reads, in
   * decision order: under `Zero` the coefficient was filled with 0, under
   * `Exclude` the position was frozen at its current weight. A position on
   * [`Self::degraded_positions`] is listed here when it lacks such an input.
   */
  missing_metric_positions?: _common.Id[];
  /**
   * Objective value at the solution.
   *
   * `NaN` when the solve is not feasible; non-finite values travel as the
   * string sentinels `"nan"`, `"inf"` and `"-inf"` so the result round-trips.
   */
  objective_value: _common.NonFiniteF64Wire;
  /**
   * Optimal weights per position (for positions in the universe).
   * Non‑universe positions implicitly keep weight = current_weight.
   */
  optimal_weights: {
    [k: string]: number;
  };
  /**
   * Required numeric v1 marker.
   */
  schema_version: _common.SchemaVersion;
  /**
   * Solver outcome; see [`OptimizationStatus::is_feasible`].
   */
  status: OptimizationStatus;
  /**
   * Executable trade list, largest absolute quantity change first.
   *
   * Covers existing positions and candidate additions whose weight change
   * is materially non-zero. Empty for an infeasible solve, which is not the
   * same as "nothing to trade"; check [`Self::is_feasible`] first.
   */
  trades: TradeSpec[];
  /**
   * Gross turnover (sum of absolute weight changes).
   *
   * `NaN` when the solve is not feasible — there is no solution, so "no
   * turnover" would be indistinguishable from "already optimal"; encoded
   * like `objective_value`.
   */
  turnover: _common.NonFiniteF64Wire;
  /**
   * Weight changes (`optimal - current`).
   */
  weight_deltas: {
    [k: string]: number;
  };
}
/**
 * Trade specification for a single position.
 */
export interface TradeSpec {
  /**
   * Pre‑trade quantity.
   */
  current_quantity: number;
  /**
   * Pre‑trade weight.
   */
  current_weight: number;
  /**
   * Quantity change (`target - current`).
   */
  delta_quantity: number;
  /**
   * Buy / Sell / Hold classification from the sign of `delta_quantity`.
   */
  direction: TradeDirection;
  /**
   * Underlying instrument identifier (or candidate id).
   */
  instrument_id: string;
  /**
   * Position identifier in the optimized portfolio.
   */
  position_id: _common.Id;
  /**
   * Post‑trade quantity.
   */
  target_quantity: number;
  /**
   * Post‑trade weight.
   */
  target_weight: number;
  /**
   * Trade type (existing, new position, close‑out).
   */
  trade_type: TradeType;
}
/**
 * JSON-serializable specification for a portfolio optimization problem.
 */
export interface PortfolioOptimizationSpec {
  /**
   * Constraints on the optimized portfolio. Without an explicit budget the
   * optimizer applies a sum-of-weights budget of one, except under
   * `unit_scaling` weighting, which requires an explicit budget; duplicate
   * explicit budgets are rejected.
   */
  constraints?: Constraint[];
  /**
   * Optional label for auditability.
   */
  label?: string | null;
  /**
   * Policy for handling positions missing required metrics.
   */
  missing_metric_policy?: MissingMetricPolicy;
  /**
   * Optimization objective.
   */
  objective: Objective;
  /**
   * Portfolio specification (same format as `value_portfolio`).
   */
  portfolio: PortfolioSpec;
  /**
   * Optional trade universe (tradeable/held filters and candidate
   * additions). `None` means every existing position is tradeable and no
   * candidates are considered.
   */
  trade_universe?: TradeUniverse | null;
  /**
   * How weights are defined.
   */
  weighting?: WeightingScheme;
}
/**
 * Serializable portfolio specification.
 *
 * This struct allows portfolios to be serialized and deserialized by storing
 * positions as `PositionSpec` rather than `Position` (which contains non-serializable
 * `Arc<dyn Instrument>`).
 */
export interface PortfolioSpec {
  /**
   * Valuation date
   */
  as_of: _common.DateWire;
  /**
   * Base currency for aggregation
   */
  base_currency: _common.Currency;
  /**
   * Optional hierarchical book organization
   */
  books?: {
    [k: string]: Book;
  };
  /**
   * Entities that own positions
   */
  entities: {
    [k: string]: Entity;
  };
  /**
   * Portfolio identifier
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
  name?: string | null;
  /**
   * Positions as serializable specs
   */
  positions: PositionSpec[];
  /**
   * Portfolio-level tags
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Serializable position specification (without `Arc<dyn Instrument>`).
 *
 * This struct allows positions to be serialized and deserialized by storing
 * the instrument definition as JSON rather than a trait object.
 */
export interface PositionSpec {
  /**
   * Position-level attributes for grouping, filtering, and constraints
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Optional book identifier
   */
  book_id?: _common.Id | null;
  /**
   * Entity identifier
   */
  entity_id: _common.Id;
  /**
   * Instrument identifier (for reference/lookup)
   */
  instrument_id: string;
  /**
   * Instrument definition for full serialization (optional)
   *
   * If `None`, the position can still be serialized but cannot be
   * reconstructed without an external instrument registry.
   */
  instrument_spec?: _common.InstrumentJson | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Position identifier
   */
  position_id: _common.Id;
  /**
   * Signed quantity. For [`PositionUnit::Notional`], a lot multiplier.
   */
  quantity: number;
  /**
   * Unit of measurement
   */
  unit: PositionUnit;
}
/**
 * Defines which instruments the optimizer can trade.
 *
 * The trade universe consists of:
 *
 * 1. **Tradeable positions**: existing portfolio positions that can be adjusted
 * 2. **Held positions**: existing positions locked at current weight and exact quantity
 * 3. **Candidate positions**: new instruments that could be added
 *
 * Serializes with serde; candidate instruments travel as their canonical
 * tagged JSON payload (see [`CandidatePosition`]).
 */
export interface TradeUniverse {
  /**
   * Whether candidates can receive negative weights (short selling).
   * Default: false (long‑only for new positions).
   */
  allow_short_candidates?: boolean;
  /**
   * Candidate instruments not currently in the portfolio.
   * These start with weight 0 and can be added by the optimizer. Their IDs
   * must be unique among candidates and absent from existing positions.
   */
  candidates?: CandidatePosition[];
  /**
   * Filter for existing positions that are held constant.
   * Positions matching this filter keep their current weight and exact
   * quantity under every weighting scheme, including zero-PV holdings.
   * Takes precedence over `tradeable_filter` if both match.
   */
  held_filter?: PositionFilter | null;
  /**
   * Filter for existing positions that can be traded.
   * Positions matching this filter have their weights optimized.
   * Default: all positions are tradeable.
   */
  tradeable_filter?: PositionFilter;
}
/**
 * Portfolio primitive decomposition retaining both path and concentration views.
 */
export interface PortfolioPrimitiveExposureReport {
  /**
   * Net and gross aggregates ordered by primitive identifier.
   */
  aggregates: _common.PrimitiveAggregate[];
  /**
   * Reporting currency for PV and monetary risk. Quantities retain their factor units.
   */
  base_currency: _common.Currency;
  /**
   * Position-aware primitive paths before overlap netting.
   */
  paths: PortfolioPrimitivePath[];
}
/**
 * One primitive exposure path traced back to its owning portfolio position.
 */
export interface PortfolioPrimitivePath {
  /**
   * Primitive instrument identifier.
   */
  instrument_id: _common.Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Additive measures, with money in base currency and quantities in factor units.
   */
  measures: {
    [k: string]: number;
  };
  /**
   * Composite and leg identifiers ending at the primitive instrument.
   */
  path: string[];
  /**
   * Portfolio position containing the direct instrument or root composite.
   */
  position_id: _common.Id;
  /**
   * Signed primitive quantity after position and nested-leg scaling.
   */
  quantity: number;
  /**
   * Signed primitive value in portfolio base currency.
   */
  value: _common.Money;
}
/**
 * Complete results from portfolio evaluation.
 */
export interface PortfolioResult {
  /**
   * Metadata about the calculation
   */
  meta: _common.ResultsMeta;
  /**
   * Aggregated metrics
   */
  metrics: PortfolioMetrics;
  /**
   * Required wire-format schema version. Only numeric `1` is accepted.
   */
  schema_version: _common.SchemaVersion;
  /**
   * Portfolio valuation results
   */
  valuation: PortfolioValuation;
}
/**
 * Complete portfolio valuation results.
 *
 * Provides per-position valuations, totals by entity, and the grand total.
 */
export interface PortfolioValuation {
  /**
   * Valuation date carried through from the portfolio.
   */
  as_of: _common.DateWire;
  /**
   * Aggregated values by entity
   */
  by_entity: {
    [k: string]: _common.Money;
  };
  /**
   * Positions with an admitted PV but an incomplete risk batch.
   */
  degraded_positions?: _common.Id[];
  /**
   * FX policy applied when collapsing position values to the base currency.
   *
   * Base-currency rollups use an explicit spot-equivalent conversion at
   * [`as_of`](Self::as_of) through the market FX matrix; this records the
   * applied [`FxConversionPolicy`] so the result envelope satisfies the
   * policy-visibility invariant (the FX strategy is stamped, not implied).
   */
  fx_collapse_policy: _common.FxConversionPolicy;
  /**
   * Values for each position
   */
  position_values: {
    [k: string]: PositionValue;
  };
  /**
   * Total portfolio value in base currency
   */
  total_base_currency: _common.Money;
}
/**
 * Result of valuing a single position.
 *
 * Holds both native-currency and base-currency valuations along with
 * the underlying [`ValuationResult`].
 */
export interface PositionValue {
  /**
   * Entity that owns this position
   */
  entity_id: _common.Id;
  /**
   * Spot FX rate applied to collapse [`value_native`](Self::value_native)
   * into [`value_base`](Self::value_base): units of the portfolio base
   * currency per one unit of the native currency, observed at the
   * valuation date, so `value_native × fx_rate = value_base` (up to the
   * base currency's `Money` rounding).
   *
   * Absent when the native currency is the base currency (no FX lookup is
   * made).
   */
  fx_rate?: number | null;
  /**
   * Whether [`fx_rate`](Self::fx_rate) was built by triangulating through
   * the FX matrix's pivot currency (`true`) or read from a direct or
   * inverse quote (`false`).
   *
   * Absent exactly when `fx_rate` is absent.
   */
  fx_triangulated?: boolean | null;
  /**
   * Metrics on the portfolio menu that this position's instrument type has
   * no calculator for, and which were therefore never requested of it.
   *
   * A portfolio metric list is a menu offered to a heterogeneous book (see
   * [`RequestedMetrics`]), so this records the per-position narrowing that
   * makes such a list usable. The position contributes nothing to the
   * portfolio total for an inapplicable metric.
   *
   * Listed in menu order. Empty for a position that supports the whole menu.
   */
  inapplicable_metrics?: _common.MetricId[];
  /**
   * Owner-declared scaling, units and shock basis for each emitted measure.
   * Monetary contributions use the valuation's frozen FX rate, while factor
   * quantities retain their units. Undeclared values stay per holding.
   */
  metric_bases?: {
    [k: string]: _common.MetricBasis;
  };
  /**
   * Linear scaling factor to apply to summable risk measures.
   *
   * This mirrors the economic position size and sign used for PV scaling,
   * but is kept separate so ratios and levels such as YTM remain unscaled
   * at the position drill-down level. Size-linear measures, including the
   * unqualified Greeks, are multiplied by it.
   */
  metric_scale: number;
  /**
   * Position identifier
   */
  position_id: _common.Id;
  /**
   * Original failure message for an incomplete risk batch.
   */
  risk_error?: string | null;
  /**
   * Whether every risk metric requested *of this position* was computed
   * successfully.
   *
   * The requested set is the portfolio metric menu narrowed to what this
   * position's instrument type supports, so structural narrowing does not
   * clear this flag; the narrowed-away entries are listed on
   * [`inapplicable_metrics`](Self::inapplicable_metrics). `false` means a
   * supported metric failed and the canonical PV was retained.
   */
  risk_metrics_complete: boolean;
  /**
   * Full valuation result with metrics (including computed risk measures).
   */
  valuation_result?: _common.ValuationResult | null;
  /**
   * Value converted to portfolio base currency
   */
  value_base: _common.Money;
  /**
   * Value in the instrument's native currency
   */
  value_native: _common.Money;
}
/**
 * Options controlling portfolio valuation behaviour.
 *
 * The default is a risk run: [`strict_risk`](Self::strict_risk) is `true`
 * and [`metrics`](Self::metrics) is [`RequestedMetrics::Standard`]. A
 * failed requested risk metric aborts the valuation. Set `strict_risk` to
 * `false` to retain admitted base results after isolated metric failures.
 */
export interface PortfolioValuationOptions {
  /**
   * Which metric set to request. See [`RequestedMetrics`].
   */
  metrics?: RequestedMetrics;
  /**
   * When `true` (default), any failure to compute the risk metrics
   * requested of a position causes the entire portfolio valuation to fail.
   *
   * When `false`, an isolated metric failure retains the admitted base PV
   * and model details and withholds the failed enrichment batch. Inspect
   * [`ValuationResult::metric_failure`] on the affected positions listed in
   * [`PortfolioValuation::degraded_positions`]. Either policy aborts on
   * failures in base pricing, required details, sizing or FX conversion.
   *
   * This governs computation failures only. A metric the position's
   * instrument type has no calculator for is never requested of it in the
   * first place (see [`RequestedMetrics`]) and so fails neither mode; it is
   * reported on [`PositionValue::inapplicable_metrics`].
   */
  strict_risk?: boolean;
}
/**
 * Report from reconciling an attribution's effect buckets against its total.
 */
export interface ReconciliationReport {
  /**
   * Closure error, total minus the sum of its effect buckets:
   * `total_pnl - (factor buckets + residual + fx_translation_pnl)` for P&L
   * attribution, `active_return - (allocation + carry + treasury + spread +
   * selection)` for Campisi attribution. The sum includes the attribution's
   * own unexplained `residual` (or Campisi selection) bucket, so this is not
   * that residual: a consistent attribution closes to zero here however
   * large its residual bucket is.
   *
   * `NaN` when the buckets cannot be summed (a currency mismatch or an
   * overflowing bucket total); non-finite values travel as the string
   * sentinels `"nan"`, `"inf"` and `"-inf"` so the report round-trips.
   */
  closure_error: _common.NonFiniteF64Wire;
  /**
   * Whether the reconciliation passes within tolerance.
   */
  is_reconciled: boolean;
  /**
   * Tolerance used for the check.
   */
  tolerance: number;
}
/**
 * One reference instrument's duration and period total return for duration-cell base-return construction.
 */
export interface ReferenceReturn {
  /**
   * Duration in years at period start. Must be finite and non-negative.
   */
  duration: number;
  /**
   * Realized total return for the period (decimal, e.g. `0.01` = 1%).
   * Must be finite.
   */
  total_return: number;
}
/**
 * Configuration for a replay run.
 */
export interface ReplayConfig {
  /**
   * Attribution method (only used in `FullAttribution` mode).
   */
  attribution_method?: _common.AttributionMethod;
  /**
   * What to compute at each step.
   */
  mode: ReplayMode;
  /**
   * Strict-vs-best-effort handling of per-snapshot failures.
   */
  on_error?: ReplayErrorPolicy;
  /**
   * Valuation options compiled into each replay evaluation profile.
   */
  valuation_options?: PortfolioValuationOptions;
}
/**
 * Full output of a replay run.
 */
export interface ReplayResult {
  /**
   * Steps that valued but whose step-over-step attribution failed, with
   * the failure, under [`ReplayErrorPolicy::BestEffort`]. Each such step
   * keeps its valuation and P&L with `attribution: None`. Empty in strict
   * mode (the run would have aborted instead).
   */
  skipped_attributions?: [_common.DateWire, string][];
  /**
   * Snapshots that were skipped because their valuation failed and the
   * run was configured for [`ReplayErrorPolicy::BestEffort`]. Empty in
   * strict mode (the run would have aborted instead).
   */
  skipped_dates?: [_common.DateWire, string][];
  /**
   * Per-step output.
   */
  steps: ReplayStep[];
  /**
   * Aggregate statistics.
   */
  summary: ReplaySummary;
}
/**
 * Output for a single replay step.
 */
export interface ReplayStep {
  /**
   * Factor attribution between prior step and this step. `None` at step 0
   * and in non-attribution modes.
   */
  attribution?: PortfolioAttribution | null;
  /**
   * Cumulative mark-to-market P&L, excluding paid cashflows (this PV minus initial PV). `None` at step 0.
   */
  cumulative_mtm_pnl?: _common.Money | null;
  /**
   * Daily mark-to-market P&L, excluding paid cashflows (this PV minus prior PV). `None` at step 0.
   */
  daily_mtm_pnl?: _common.Money | null;
  /**
   * Valuation date.
   */
  date: _common.DateWire;
  /**
   * Full portfolio valuation at this date.
   */
  valuation: PortfolioValuation;
}
/**
 * Aggregate statistics across the full replay.
 */
export interface ReplaySummary {
  /**
   * Last date in the timeline.
   */
  end_date: _common.DateWire;
  /**
   * Portfolio value at the last step.
   */
  end_value: _common.Money;
  /**
   * Maximum mark-to-market drawdown from peak to trough, selected on the largest
   * base-currency (dollar) decline from a running high-water mark.
   */
  max_mtm_drawdown: _common.Money;
  /**
   * Maximum percentage mark-to-market drawdown, selected independently of
   * [`max_mtm_drawdown`](Self::max_mtm_drawdown) as the largest `decline / peak`
   * ratio over positive peaks. The dollar-largest and percentage-largest
   * drawdowns can come from different peak/trough pairs (a small early
   * peak can host the deepest relative loss). `0.0` when no positive peak
   * ever existed: a percentage decline from a non-positive portfolio value
   * is not meaningful.
   */
  max_mtm_drawdown_fraction: number;
  /**
   * Date of the peak before the maximum percentage-selected drawdown.
   * `None` when no positive peak ever produced a decline.
   */
  max_mtm_drawdown_fraction_peak_date?: _common.DateWire | null;
  /**
   * Date of the trough of the maximum percentage-selected drawdown.
   * `None` when no positive peak ever produced a decline.
   */
  max_mtm_drawdown_fraction_trough_date?: _common.DateWire | null;
  /**
   * Date of the peak before the maximum (dollar-selected) drawdown.
   */
  max_mtm_drawdown_peak_date: _common.DateWire;
  /**
   * Date of the trough of the maximum (dollar-selected) drawdown.
   */
  max_mtm_drawdown_trough_date: _common.DateWire;
  /**
   * Number of steps (including step 0).
   */
  num_steps: number;
  /**
   * First date in the timeline.
   */
  start_date: _common.DateWire;
  /**
   * Portfolio value at step 0.
   */
  start_value: _common.Money;
  /**
   * Total mark-to-market P&L (end PV minus start PV), excluding paid cashflows.
   */
  total_mtm_pnl: _common.Money;
}
/**
 * Explicit convergence controls required by `risk_budget`.
 */
export interface RiskBudgetControls {
  /**
   * Maximum number of cyclic coordinate descent sweeps, in `1..=10_000`.
   */
  max_sweeps: number;
  /**
   * Maximum allowed relative risk-share error `max_i |rc_i / b_i - 1|`, strictly in `(0, 1)`.
   */
  tolerance: number;
}
/**
 * Ordered portfolio scenario attribution and stressed revaluation.
 */
export interface ScenarioAttributionView {
  /**
   * Incremental mark from changes to the positions or contracts, measured on the stressed market.
   */
  contract_pnl: ScenarioPnl;
  /**
   * Change in marked PV from opening to the fully stressed portfolio.
   */
  mark_pnl: ScenarioPnl;
  /**
   * Factor attribution of the original contracts on the stressed market and date.
   */
  market_attribution: PortfolioAttribution;
  /**
   * Stressed portfolio valuation and complete scenario application report.
   */
  revaluation: ScenarioRevalueView;
  /**
   * Economic attribution including the selected market method's carry and the contract change.
   */
  total_pnl: _common.Money;
}
/**
 * Scenario-attributable profit and loss, in the portfolio base currency.
 *
 * Produced by [`scenario_pnl`] as the difference between the stressed and the
 * unstressed [`PortfolioValuation`](crate::valuation::PortfolioValuation).
 * Every amount is a [`Money`] in the portfolio's base currency — the
 * computation never leaves `Money`, so the Decimal rounding contract of
 * [`crate::valuation::value_portfolio`] carries through to the P&L unchanged.
 *
 * # Reconciliation
 *
 * The headline is the change in checked NAV. A batch carries the ordered
 * holding subtotal, its arithmetic difference from the headline, and the
 * endpoint marks in [`ScenarioPnlBatchItem::reconciliation`]. Small
 * differences can arise when Money rounds a sub-minor amount at NAV scale.
 * A standalone ladder carries only a common currency, without endpoint proof.
 */
export interface ScenarioPnl {
  /**
   * Unstressed portfolio value in the base currency
   * (`base.total_base_currency`), the denominator of
   * [`ScenarioPnl::total_return`].
   */
  base_value: _common.Money;
  /**
   * Per-position scenario P&L in the portfolio base currency.
   */
  by_position: {
    [k: string]: _common.Money;
  };
  /**
   * Total scenario P&L in the portfolio base currency
   * (`stressed.total_base_currency - base.total_base_currency`).
   */
  total: _common.Money;
}
/**
 * Stressed portfolio valuation paired with its scenario application report.
 */
export interface ScenarioRevalueView {
  /**
   * Scenario application report.
   */
  report: _common.ApplicationReport;
  /**
   * Stressed portfolio valuation.
   */
  valuation: PortfolioValuation;
}
/**
 * The same holding occurrence and normalized signed quantity at both endpoints.
 */
export interface ScenarioHoldingMarks {
  /**
   * Embedded instrument identifier. Multiple holdings can use the same instrument.
   */
  instrument_id: string;
  /**
   * Opening mark, before applying this scenario.
   */
  opening: ScenarioHoldingValue;
  /**
   * Unique portfolio position identifier.
   */
  position_id: _common.Id;
  /**
   * Exact signed number of deals after percentage normalization.
   */
  scale: _common.DecimalWire;
  /**
   * Repriced mark after all actions, excluding any separately reported cash.
   */
  stressed: ScenarioHoldingValue;
}
/**
 * Monetary evidence for one position at a single valuation cut.
 */
export interface ScenarioHoldingValue {
  /**
   * Base units per native unit at this endpoint. Absent for a domestic holding.
   */
  fx_rate?: number | null;
  /**
   * Published instrument mark in the native currency before position sizing.
   */
  unit_value: _common.Money;
  /**
   * Signed translated mark contributing to the portfolio NAV.
   */
  value_base: _common.Money;
  /**
   * Signed native mark after applying the position scale.
   */
  value_native: _common.Money;
}
/**
 * One scenario's P&L with its provenance: one entry of `scenario_pnl`.
 */
export interface ScenarioPnlBatchItem {
  /**
   * Scenario-attributable portfolio P&L.
   */
  pnl: ScenarioPnl;
  /**
   * Signed position marks supporting the reported headline and ladder.
   */
  reconciliation: ScenarioPnlReconciliation;
  /**
   * Application provenance and warnings for this scenario.
   */
  report: _common.ApplicationReport;
  /**
   * Identifier copied from the input scenario.
   */
  scenario_id: string;
  /**
   * Display name copied from the input scenario, when it has one.
   */
  scenario_name?: string | null;
}
/**
 * Checked change in NAV and holding-level reconciliation for a scenario.
 */
export interface ScenarioPnlReconciliation {
  /**
   * Headline NAV change less the holding subtotal, including Money rounding.
   */
  difference: _common.Money;
  /**
   * Checked sum of the signed position changes in portfolio base currency.
   */
  holding_subtotal: _common.Money;
  /**
   * Complete position axis in opening portfolio order.
   */
  holdings: ScenarioHoldingMarks[];
  /**
   * Shared portfolio opening cut.
   */
  opening_date: _common.DateWire;
  /**
   * Final valuation cut after applying the scenario roll, if any.
   */
  stressed_date: _common.DateWire;
  /**
   * Final NAV in portfolio base currency.
   */
  stressed_value: _common.Money;
}
/**
 * Per-strategy allocation output row.
 */
export interface StrategyAllocation {
  /**
   * Exact apportioned capital rounded at `capital_decimal_places`.
   */
  capital: _common.DecimalWire;
  /**
   * Binary64 presentation view of `capital`.
   */
  capital_f64: number;
  /**
   * Exact decimal allocation weight when supplied under the `fixed` scheme.
   */
  exact_weight?: _common.DecimalWire | null;
  /**
   * Strategy identifier.
   */
  id: string;
  /**
   * Whether the sleeve carries positive risk budget under `risk_budget`.
   */
  is_active?: boolean | null;
  /**
   * Relative risk-contribution error `rc_i / b_i - 1` for active `risk_budget` sleeves.
   */
  relative_risk_error?: number | null;
  /**
   * Achieved Euler risk-contribution share under `risk_budget`.
   */
  risk_contribution?: number | null;
  /**
   * Signed risk-contribution residual `rc_i - b_i` under `risk_budget`.
   */
  risk_contribution_residual?: number | null;
  /**
   * Exact target risk-budget fraction under `risk_budget`.
   */
  target_risk_budget?: _common.DecimalWire | null;
  /**
   * Sample return standard deviation under `inverse_volatility`.
   */
  volatility?: number | null;
  /**
   * Normalized portfolio allocation weight as finite binary64.
   */
  weight: number;
}
/**
 * Per-strategy allocation input row.
 */
export interface StrategyAllocationInput {
  /**
   * Exact nonnegative fixed weight for the `fixed` scheme; forbidden for other schemes.
   */
  fixed_weight?: _common.DecimalWire | null;
  /**
   * Stable strategy identifier.
   */
  id: string;
  /**
   * Simple total decimal returns matching `sample.dates` intervals for `inverse_volatility`.
   */
  returns?: number[];
  /**
   * Exact nonnegative target risk-budget fraction for `risk_budget`; forbidden otherwise.
   */
  risk_budget?: _common.DecimalWire | null;
}
/**
 * P&L-only result of a factor-stress scenario.
 */
export interface StressPnl {
  /**
   * Per-position P&L contributions.
   */
  position_pnl: [_common.Id, number][];
  /**
   * Total portfolio P&L under the stressed market.
   */
  total_pnl: number;
}
/**
 * Result of a factor-stress scenario.
 */
export interface StressResult {
  /**
   * Per-position P&L contributions.
   */
  position_pnl: [_common.Id, number][];
  /**
   * Risk decomposition recomputed under the stressed market.
   */
  stressed_decomposition: _common.RiskDecomposition;
  /**
   * Total portfolio P&L under the stressed market.
   */
  total_pnl: number;
}
/**
 * A single sub-period of a portfolio, with the information needed to compute a Modified-Dietz return.
 */
export interface TwrrPeriod {
  /**
   * PV at period start.
   */
  beginning_market_value: number;
  /**
   * External cashflows during the period, each dated within `(start, end]`.
   *
   * Sign convention: **positive** = contribution into the portfolio
   * (capital added by the client); **negative** = withdrawal. This
   * matches `ReplaySummary.total_mtm_pnl` conventions already in use in
   * `portfolio::replay` and is the **opposite** of [`DatedCashflow`] /
   * [`mwr_xirr`]. See the module-level Dietz vs XIRR table. Empty (the
   * wire default when omitted) for a period with no external flows.
   */
  cashflows?: DietzFlow[];
  /**
   * Closing valuation date of the period, strictly after `start`.
   */
  end: _common.DateWire;
  /**
   * PV at period end.
   */
  ending_market_value: number;
  /**
   * Opening valuation date of the period.
   */
  start: _common.DateWire;
}
/**
 * Strategy allocation result.
 */
export interface WeightAllocationResult {
  /**
   * Per-strategy allocation rows in input order.
   */
  allocations: StrategyAllocation[];
  /**
   * Portfolio-level allocation, rounding, and solver diagnostics.
   */
  diagnostics: AllocationDiagnostics;
  /**
   * Allocation scheme applied.
   */
  scheme: AllocationScheme;
  /**
   * Admitted specification, including histories or ordered covariance, for checked replay.
   */
  source: WeightAllocationSpec;
}
/**
 * JSON specification for strategy-level allocation.
 */
export interface WeightAllocationSpec {
  /**
   * Explicit decimal scale for capital apportionment (`0..=12`).
   */
  capital_decimal_places: number;
  /**
   * Ordered covariance matrix and provenance required for `risk_budget`.
   */
  covariance?: AllocationCovarianceProvenance | null;
  /**
   * Explicit solver convergence controls required for `risk_budget`.
   */
  risk_budget_controls?: RiskBudgetControls | null;
  /**
   * Aligned return dates and provenance required for `inverse_volatility`.
   */
  sample?: AllocationSampleProvenance | null;
  /**
   * Allocation scheme to apply.
   */
  scheme: AllocationScheme;
  /**
   * Ordered strategy input rows (unique non-empty IDs).
   */
  strategies: StrategyAllocationInput[];
  /**
   * Exact signed total capital to apportion across strategies.
   */
  total_capital: _common.DecimalWire;
}
/**
 * Result of a position what-if scenario.
 */
export interface WhatIfResult {
  /**
   * Decomposition after applying the requested position changes.
   */
  after: _common.RiskDecomposition;
  /**
   * Baseline decomposition used as the comparison point.
   */
  before: _common.RiskDecomposition;
  /**
   * Per-factor changes between `before` and `after`.
   */
  delta: FactorContributionDelta[];
}
