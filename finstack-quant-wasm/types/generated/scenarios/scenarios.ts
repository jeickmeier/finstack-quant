// Generated from the finstack-quant-scenarios JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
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
  BootstrapParams,
  BorrowingBaseRules,
  BoundKind,
  BoundsParams,
  BoundsType,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BuiltinCheckSpec,
  BumpConfig,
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
  CapFloorHullWhiteKey,
  CapFloorHullWhiteModel,
  CapFloorHullWhiteVolatility,
  CapFloorVolType,
  CapitalFxPolicy,
  CapitalStructureCashflows,
  CapitalStructureCovenantsSpec,
  CapitalStructureSpec,
  CapitalStructureWarning,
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
  CashTrapSpec,
  CashTrapTrigger,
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
  CompositeInstrument,
  CompositeLegSpec,
  CompositeSpec,
  CompositeState,
  Compounding,
  ConcentrationLimit,
  ConcentrationScope,
  ConfigExtensions,
  ConsequenceApplication,
  ConsequenceApplicationOutcome,
  ConsequenceConflictPolicy,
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
  CoveragePlacement,
  CoverageRules,
  CoverageTestAction,
  CoverageTestSpec,
  CoverageTestType,
  CoverageTrigger,
  CreditCarryByLevel,
  CreditCarryDecomposition,
  CreditCompositionState,
  CreditDefaultSwap,
  CreditFactorAttribution,
  CreditIndexState,
  CreditMemberState,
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
  CurrencyScalePolicy,
  CurveAdjustmentSegment,
  CurveDelivery,
  CurveKind,
  CurvePctParams,
  CurveState,
  CustomCashflowSpec,
  DateWire,
  DatedOpening,
  DayCount,
  DayCountContextState,
  DdtlSpec,
  DealFees,
  DealType,
  DebtInstrumentSpec,
  DecimalWire,
  DefaultCurve,
  DefaultModelSpec,
  DefaultRateSpec,
  DefaultedValuation,
  DeflationProtection,
  DelinquencyModel,
  DeliverableBond,
  Deposit,
  DetachmentChange,
  DigitalPayoutType,
  DilutionEvent,
  DilutionSecurity,
  DiscountCurveTransform,
  DiscountObligationRule,
  DiscountedCashFlow,
  DistressCashflow,
  DistributionGateSpec,
  DistributionParams,
  DividendAdjustment,
  DividendEvent,
  DividendSchedule,
  DollarRoll,
  DrawEvent,
  DrawRepayEvent,
  DrawRepaySpec,
  DynamicRecoveryModel,
  DynamicRecoverySpec,
  EarlyAmortizationSpec,
  EcfStepDownSpec,
  EcfSweepSpec,
  EcfSweepTier,
  EcfTerm,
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
  EvalWarning,
  ExcessSpreadObservation,
  ExcessSpreadSpec,
  ExecutionPolicy,
  ExerciseStyle,
  Expr,
  ExprNode,
  ExtrapolationPolicy,
  FacilitySelection,
  FactorVintage,
  FadeToTargetParams,
  FeeStep,
  FeeTier,
  FiIndexTotalReturnSwap,
  FinalPayoffType,
  FinancialModelSpec,
  FinancialStatementInstrument,
  FinancingLegSpec,
  FinstackConfig,
  FiscalConfig,
  FixedCompoundingBasis,
  FixedCouponSpec,
  FixedLegSpec,
  FlatCarryPolicy,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForecastBootstrapMode,
  ForecastFadeShape,
  ForecastSpec,
  ForecastStream,
  ForecastTiming,
  ForecastTrendMethod,
  FormulaCheckMode,
  FormulaCheckSpec,
  ForwardCurveTransform,
  ForwardRateAgreement,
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
  FxVarianceSwap,
  GeneratedFxQuote,
  GenericPoolAssumptions,
  GridMode,
  GrowthPctParams,
  HazardAction,
  HazardCalibrationInput,
  HazardCalibrationOrigin,
  HazardCalibrationRecipe,
  HazardConditionSource,
  HazardCurve,
  HazardRoll,
  HazardRollEvidence,
  HedgeSwap,
  HierarchyNode,
  HierarchyNodeEntry,
  HierarchySelection,
  HierarchyTarget,
  Id,
  ImMethodology,
  ImParameters,
  IncentiveFeeSpec,
  IndeterminatePolicy,
  IndeterminateReason,
  IndexEvent,
  IndexEventCash,
  IndexPricing,
  IndexUnderlyingParams,
  IndexationMethod,
  InflationCapFloor,
  InflationExpectedRelease,
  InflationIndex,
  InflationLag,
  InflationLinkedBond,
  InflationObservation,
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
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  LoanPricingChange,
  LoanPricingSource,
  LookbackOption,
  LookbackType,
  LossAllocationPolicy,
  LossRecognition,
  MakeWholeSpec,
  ManagementFeeType,
  MarginStep,
  MarginTenor,
  MarketConditions,
  MarketContextState,
  MarketDataHierarchy,
  MarketDataTarget,
  MarketDependencies,
  MarketQuoteOverrides,
  MarketScalar,
  Materiality,
  MaturityConflictRule,
  MaturityConstraints,
  MbsPaymentRule,
  McConfig,
  MeanRevertingParams,
  MertonBarrierType,
  MertonMcCalibrationSpec,
  MertonMcConfig,
  MertonModel,
  Metadata,
  MetricId,
  MetricPricingOverrides,
  MissingMetric,
  MissingValueCheck,
  ModelConfig,
  ModelKey,
  ModificationSpec,
  Money,
  Monitoring,
  MonthlyControls,
  MoveUnit,
  MtMFxResetSpec,
  Ndf,
  NdfFixingSource,
  NdfQuoteConvention,
  NelsonSiegelModel,
  NodeSelection,
  NodeSpec,
  NodeType,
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
  OvernightProjection,
  OvernightSpreadCompounding,
  OverrideParams,
  PacCollar,
  PacPayment,
  PacSchedule,
  ParSpreadChange,
  PayReceive,
  PaymentCalculation,
  PaymentClassSpec,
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
  PikElectionSpec,
  PikMode,
  PikSchedule,
  PikToggle,
  PikToggleSpec,
  PnlAttribution,
  PoolAsset,
  PoolGranularity,
  PoolType,
  Position,
  PositiveF64Wire,
  PreSweepLeverageSpec,
  PremiumLegSpec,
  PrepaymentApplicationOrder,
  PrepaymentCurve,
  PrepaymentModelSpec,
  PrepaymentOutcome,
  PrepaymentPenalty,
  PrepaymentPrice,
  PrepaymentResponseSpec,
  PrepaymentSpec,
  PriceCurveKind,
  PriceTrigger,
  PricingGridSpec,
  PricingTier,
  PrivateMarketsFund,
  ProceedsEvent,
  ProceedsSource,
  ProceedsSweepRule,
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
  RateConflictRule,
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
  RefinancingGate,
  RefinancingLimit,
  RefinancingOutcome,
  RefinancingSpec,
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
  ReserveSpec,
  ReserveTarget,
  ReserveTargetSpec,
  ResettingSide,
  ResolvedCompositeLeg,
  ResultCell,
  ResultsMeta,
  RetainedEarningsReconciliation,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverLiquiditySpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RollFixings,
  RollForwardReport,
  RollVolatility,
  RollupMethod,
  RollupProvenance,
  RoughHestonControls,
  RoundingContext,
  RoundingConvention,
  RoundingMode,
  RoundingPolicy,
  RunProvenance,
  SabrParameterData,
  SabrParameters,
  ScalarTimeSeries,
  ScenarioChangeManifest,
  ScenarioMarketTarget,
  ScenarioPricingOverrides,
  ScenarioTemplateSchema,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  SchwartzSmithParams,
  SeasonalMode,
  SeasonalParams,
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
  ShiftMode,
  ShiftingInterestSpec,
  ShiftingInterestStep,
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
  SimmCreditSector,
  Snowball,
  SnowballState,
  SnowballVariant,
  SourceLine,
  SpecialServicingSpec,
  SpringingCondition,
  StarterProfileProvenance,
  StatementAction,
  StatementConfig,
  StatementEffect,
  StatementEvalStats,
  StatementProceedsSweepSpec,
  StatementReport,
  StatementRequest,
  StatementResult,
  StepDownSpec,
  StepDownTrigger,
  StepUpCouponSpec,
  StochasticDefaultSpec,
  StochasticPrepaySpec,
  StochasticToggle,
  StochasticUtilizationSpec,
  StochasticVolModel,
  StochasticVolParameters,
  StructuredCredit,
  StructuredCreditTranche,
  StubKind,
  StudentTFit,
  SwapNotional,
  SwapPriority,
  Swaption,
  SwaptionHullWhiteModel,
  SweepConflictRule,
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
  ThresholdSchedule,
  ThresholdSource,
  ThresholdTest,
  ThresholdToggle,
  TimeRollMode,
  TimeRollPolicy,
  TimeSeriesParams,
  ToggleExerciseModel,
  TouchType,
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
  TrancheQuoteBasis,
  TrancheReadvance,
  TrancheSchedule,
  TrancheSeniority,
  TrancheSettlement,
  TrancheSlice,
  TrancheStructure,
  TreeGridPolicy,
  TriggerConsequence,
  TrsDividendSettlement,
  TrsScheduleSpec,
  UnaryOp,
  UnavailableReason,
  UpfrontFee,
  UtilizationProcess,
  ValuationDiscounts,
  ValuationProvenance,
  VarConfig,
  VarMethod,
  VariancePayment,
  VariancePhase,
  VariancePublication,
  VarianceSwap,
  VarianceWingPolicy,
  VmParameters,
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
  WaterfallSpec,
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

export type ReplayGuarantee = "same_build_exact_c2";
/**
 * Controls how shocks at multiple hierarchy levels combine for a single market target.
 */
export type ResolutionMode = "most_specific_wins" | "cumulative";
/**
 * Asset class categories affected by a stress template.
 *
 * These values describe the primary risk buckets touched by a historical
 * scenario so registries can expose coarse filtering and search.
 */
export type AssetClass = "rates" | "credit" | "equity" | "fx" | "volatility" | "commodity";
/**
 * Severity classification for stress scenarios.
 *
 * This label is intended for discovery and filtering rather than for pricing
 * logic. Registries and UIs can use it to group historical events by the
 * magnitude of the modeled dislocation.
 */
export type TemplateSeverity = "mild" | "moderate" | "severe";

/**
 * Scenario application result: mutated market, model and instruments with the report.
 */
export interface ApplicationEnvelope {
  application_id: string;
  canonical_version: "c2";
  effective_as_of: _common.DateWire;
  instruments?: _common.InstrumentEnvelope[];
  market: _common.MarketContextState;
  model?: _common.FinancialModelSpec;
  replay?: ReplayInputs;
  replay_id?: string;
  report: _common.ApplicationReport;
  requested_as_of: _common.DateWire;
  scenario: ScenarioSpec;
  schema_version: _common.SchemaVersion;
  specification_id: string;
}
export interface ReplayInputs {
  calendar_editions: string[];
  config: _common.FinstackConfig;
  guarantee: ReplayGuarantee;
  instruments?: _common.InstrumentEnvelope[];
  market: _common.MarketContextState;
  model?: _common.FinancialModelSpec;
  options: ScenarioOptions;
  package_version: string;
  provider: string;
  target: string;
}
/**
 * Request-local elections for applying an owned scenario.
 */
export interface ScenarioOptions {
  /**
   * Exact calendar registry identifier when calendar adjustment is elected.
   */
  calendar_id?: string | null;
  /**
   * Elect executable replay capture with a caller-attested immutable build ID.
   * The ID must identify the archived executable, dependency versions,
   * features, execution settings and data editions. A mutable label
   * cannot identify these inputs. Replay requires independent attestation.
   * Omit it for an applied snapshot without the opening inputs.
   */
  replay_build_id?: string | null;
  /**
   * Required for inline statement actions or configured bindings.
   */
  statements?: _common.StatementConfig | null;
}
/**
 * A complete scenario specification with metadata and ordered operations.
 *
 * # Fields
 * - `id`: Stable identifier used for persistence and reporting.
 * - `name`: Optional display name for UI or logs.
 * - `description`: Optional text describing the intent of the scenario.
 * - `operations`: Ordered list of [`OperationSpec`] values to execute.
 * - `priority`: Used by [`compose_scenarios`] to order concatenation
 *   (lower numbers run first); it does not override operations.
 * - `template_lineage`: Source documents and bindings for any selected template blocks.
 * - `resolution_mode`: Controls how hierarchy-targeted shocks at multiple tree
 *   levels combine for a single curve. Defaults to [`ResolutionMode::MostSpecificWins`].
 */
export interface ScenarioSpec {
  /**
   * Optional description.
   */
  description?: string | null;
  /**
   * Unique identifier for this scenario.
   */
  id: string;
  /**
   * Optional human-readable name.
   */
  name?: string | null;
  /**
   * List of operations to apply.
   */
  operations: _common.OperationSpec[];
  /**
   * Composition order for [`compose_scenarios`]: lower values are
   * concatenated first (ties keep input order). It only orders operations;
   * it does not let one scenario override another.
   */
  priority?: number;
  /**
   * Resolution mode for hierarchy-targeted operations.
   *
   * Only relevant when operations use hierarchy targeting.
   * Default: [`ResolutionMode::MostSpecificWins`]. Under it, every
   * expansion at the deepest matched depth of a target survives, so two
   * operations that reach a curve at the same depth (e.g. two composed
   * scenarios each shocking `Rates/USD` by +25bp) both apply and stack.
   */
  resolution_mode?: ResolutionMode;
  /**
   * Validated event-inspired template blocks in authored operation order.
   * Empty when the scenario makes no template provenance claim.
   */
  template_lineage?: _common.TemplateLineage[];
}
/**
 * Parallel curve move, in basis points, at which a horizon P&L is zero, with the result there.
 */
export interface HorizonBreakeven {
  /**
   * The horizon result at the breakeven move (the shift is solved to
   * `1e-6 bp` x-tolerance, not a currency P&L residual tolerance).
   */
  result: HorizonResult;
  /**
   * Size of the parallel move, in basis points, at which the horizon P&L is
   * zero: the carry over the horizon exactly offsets the move.
   */
  shift_bp: number;
}
/**
 * Result of a horizon total return computation.
 *
 * Wraps a [`PnlAttribution`] with scenario context and convenience
 * accessors for total return percentage and annualized return.
 */
export interface HorizonResult {
  /**
   * Full factor-decomposed P&L from the attribution framework.
   */
  attribution: _common.PnlAttribution;
  /**
   * Attribution, scheduling and residual elections used for this result.
   */
  controls: HorizonControls;
  /**
   * Number of calendar days in the horizon (`None` if no time-roll in spec).
   */
  horizon_days?: number | null;
  /**
   * Initial instrument value at (market_t0, as_of_t0).
   */
  initial_value: _common.Money;
  /**
   * Report from scenario engine application.
   */
  scenario_report: _common.ApplicationReport;
  /**
   * Signed product period cash including principal in native mark currency.
   */
  settlement_cash: _common.Money;
  /**
   * Closing instrument value at the simulated market and valuation date.
   */
  terminal_value: _common.Money;
}
/**
 * Financial and execution elections for a single-instrument horizon.
 *
 * Supply the method, scheduling policy, pairwise attribution flag and both
 * residual limits explicitly. Only the model and calendar are optional.
 */
export interface HorizonControls {
  /**
   * Exact built-in calendar identifier for a named adjustment, absent otherwise.
   */
  calendar_id?: string | null;
  /**
   * Schedule independent factor repricings. Waterfall always executes serially.
   */
  execution_policy: _common.ExecutionPolicy;
  /**
   * Include all pairwise interactions in Parallel attribution. False for other methods.
   */
  full_cross_attribution: boolean;
  /**
   * Factor algorithm, with the ordered factors or Taylor controls when applicable.
   */
  method: _common.AttributionMethod;
  /**
   * Registered model for both endpoints and factor repricings.
   * Omission uses the authored instrument's default pricing model.
   */
  model?: _common.ModelKey | null;
  /**
   * Inclusive nonnegative absolute residual budget in native mark currency units.
   */
  residual_abs: number;
  /**
   * Inclusive nonnegative fractional budget on absolute headline P&L (0.01 = 1%).
   */
  residual_fraction: number;
}
/**
 * Holding and annualized decimal returns on positive opening capital.
 */
export interface HorizonReturns {
  /**
   * Annual decimal return, unavailable without positive elapsed days,
   * positive opening capital or when losses exceed opening capital.
   */
  annualized_return: number | null;
  /**
   * Signed P&L divided by positive opening capital, or `None` without a positive base.
   */
  total_return: number | null;
}
/**
 * Derived total, annualized and per-factor returns of a horizon result.
 */
export interface HorizonSummary {
  /**
   * Annualized total return as a decimal fraction; `None` without a time
   * roll or when the total return is undefined.
   */
  annualized_return?: number | null;
  /**
   * Cross-factor interaction P&L divided by positive opening capital.
   */
  cross_factor_contribution?: number | null;
  /**
   * ISO-4217 currency of the initial and terminal values.
   */
  currency: _common.Currency;
  /**
   * Each attribution factor's P&L as a fraction of the initial value, keyed
   * by the factor's serde name in the default waterfall order; `None` when
   * undefined.
   */
  factor_contributions: {
    [k: string]: number | null;
  };
  /**
   * Whether a reporting currency translation was elected.
   */
  fx_translation_active: boolean;
  /**
   * Reporting FX contribution, inactive on the native horizon basis.
   * Pricing FX exposure remains in the `fx` factor.
   */
  fx_translation_contribution?: number | null;
  /**
   * Unexplained P&L divided by positive opening capital.
   */
  residual_contribution?: number | null;
  /**
   * Total return as a decimal fraction (`0.05` = +5%); `None` when undefined.
   */
  total_return?: number | null;
}
/**
 * Structural validation diagnostics without scenario application.
 */
export interface ScenarioValidationReport {
  /**
   * Failures in specification and operation order.
   */
  errors: string[];
  /**
   * Whether applying the scenario can modify instrument state.
   */
  mutates_instruments: boolean;
  /**
   * Number of operations in the submitted specification.
   */
  operation_count: number;
  /**
   * Whether at least one operation needs an instrument inventory.
   */
  requires_instruments: boolean;
  /**
   * Whether the specification passed all structural checks.
   */
  valid: boolean;
}
/**
 * Descriptive metadata of a built-in scenario template.
 */
export interface TemplateMetadata {
  /**
   * Asset classes materially affected by the scenario.
   */
  asset_classes: AssetClass[];
  /**
   * Evidence basis of these shock magnitudes and labels.
   */
  classification: _common.TemplateClassification;
  /**
   * IDs of composable sub-component templates.
   *
   * Empty when the template is atomic rather than a composite built from
   * multiple reusable scenario fragments.
   */
  components: string[];
  /**
   * Description of the historical event and modeled effects.
   */
  description: string;
  /**
   * Primary date associated with the historical event.
   *
   * This is typically the date of the market dislocation rather than the
   * valuation date used when the template is later executed.
   */
  event_date: _common.DateWire;
  /**
   * Stable identifier for the template.
   */
  id: string;
  /**
   * Human-readable template name.
   */
  name: string;
  /**
   * Severity classification for the template.
   */
  severity: TemplateSeverity;
  /**
   * Freeform tags used for filtering and discovery.
   */
  tags: string[];
}
