// Generated from the finstack-quant-attribution JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  ActiveBindingNamespace,
  ActiveMarketBinding,
  AdderVolSource,
  AdvanceRate,
  AdvancingPolicy,
  AfcSpec,
  AgencyCmo,
  AgencyMbsPassthrough,
  AgencyProgram,
  AgencyTba,
  AllocationMode,
  AmortizationEvent,
  AmortizationSpec,
  AntiDilutionPolicy,
  AsianMcEstimator,
  AsianOption,
  AssetBackedFacility,
  AssetDynamics,
  AssetPool,
  AssetType,
  AtHitPayment,
  AttributeFilter,
  Attributes,
  AttributionFactor,
  AttributionMeta,
  AttributionMethod,
  AutocallRow,
  Autocallable,
  AveragingMethod,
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
  BermudanCallProvision,
  BermudanSchedule,
  BermudanSwaption,
  BetaShrinkage,
  BetaSource,
  BinOp,
  Bond,
  BondFuture,
  BondQuoteInput,
  BorrowingBaseRules,
  BoundsType,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BucketSizeThresholds,
  BucketWeighting,
  BumpConfig,
  BumpSizeConfig,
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
  CapFloor,
  CapFloorHullWhiteKey,
  CapFloorHullWhiteModel,
  CapFloorHullWhiteVolatility,
  CapFloorVolType,
  CardPortfolioSpec,
  CarryDetail,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashSettlementMethod,
  CashSweepEvent,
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
  CollateralEligibility,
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
  CompositeInstrument,
  CompositeLegSpec,
  CompositeSpec,
  CompositeState,
  Compounding,
  ConcentrationLimit,
  ConcentrationScope,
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
  CorrelationRepairConfig,
  CorrelationStructure,
  CorrelationWire,
  CouponCalculation,
  CouponContribution,
  CouponDeferral,
  CouponType,
  CovarianceCalibrationDiagnostics,
  CovarianceStrategy,
  CoveragePlacement,
  CoverageRules,
  CoverageTestAction,
  CoverageTestSpec,
  CoverageTestType,
  CoverageTrigger,
  CreditCalibrationConfig,
  CreditCalibrationDiagnostics,
  CreditCalibrationInputs,
  CreditCarryByLevel,
  CreditCarryDecomposition,
  CreditCompositionState,
  CreditDefaultSwap,
  CreditFactorAttribution,
  CreditFactorModel,
  CreditFactorModelSchema,
  CreditHierarchicalConfig,
  CreditHierarchySpec,
  CreditIndexState,
  CreditMemberState,
  CreditModelSource,
  CreditParams,
  CreditRating,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CrossFactorDetail,
  CsaSpec,
  Currency,
  CurrencyPair,
  CurveAdjustmentSegment,
  CurveState,
  CurveType,
  CustomCashflowSpec,
  DateRange,
  DateWire,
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
  DependencyFilter,
  DependencyType,
  Deposit,
  DigitalPayoutType,
  DilutionEvent,
  DilutionSecurity,
  DiscountCurveTransform,
  DiscountObligationRule,
  DiscountedCashFlow,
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
  ExcessSpreadObservation,
  ExcessSpreadSpec,
  ExecutionPolicy,
  ExerciseStyle,
  Expr,
  ExprNode,
  ExtrapolationPolicy,
  FactorCoordinate,
  FactorCorrelationMatrix,
  FactorCovarianceMatrix,
  FactorCovarianceOrigin,
  FactorDefinition,
  FactorHistories,
  FactorModelConfig,
  FactorNode,
  FactorType,
  FactorVintage,
  FeeStep,
  FeeTier,
  FiIndexTotalReturnSwap,
  FinalPayoffType,
  FinancingLegSpec,
  FitQuality,
  FixedCompoundingBasis,
  FixedCouponSpec,
  FixedLegSpec,
  FlatCarryPolicy,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  FoldUpRecord,
  ForecastTiming,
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
  GenericFactorSeries,
  GenericFactorSpec,
  GenericPoolAssumptions,
  GridMode,
  HazardCalibrationInput,
  HazardCalibrationOrigin,
  HazardCalibrationRecipe,
  HazardConditionSource,
  HedgeSwap,
  HierarchicalConfig,
  HierarchyDimension,
  HierarchyNode,
  HierarchyNodeEntry,
  HistoryPanel,
  Id,
  ImMethodology,
  ImParameters,
  IncentiveFeeSpec,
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
  InstrumentExerciseOverride,
  InstrumentJson,
  InstrumentPricingOverrides,
  IntegralFeeKind,
  InterestRateFuture,
  InterestRateFutureOption,
  InterestRateProcessSpec,
  InterestRateSwap,
  InterpStyle,
  IssuePrice,
  IssuerBetaMode,
  IssuerBetaOverride,
  IssuerBetaPolicy,
  IssuerBetaRow,
  IssuerBetas,
  IssuerCallState,
  IssuerProxy,
  IssuerTagPanel,
  IssuerTags,
  IvControls,
  LatticeMethod,
  LcEvent,
  LetterOfCreditSpec,
  LevelAnchor,
  LevelCarry,
  LevelPaymentResetPolicy,
  LevelPnl,
  LevelsAtAnchor,
  LeverageHazardMap,
  LeveredRealEstateEquity,
  LiquidationSpec,
  ListedFutureSettlement,
  ListedFutureTerms,
  LmmBermudanConfig,
  LmmLoadingProfile,
  LoadingDecision,
  LoanCall,
  LoanCallSchedule,
  LoanCallType,
  LookbackOption,
  LookbackType,
  LossAllocationPolicy,
  LossRecognition,
  MakeWholeSpec,
  ManagementFeeType,
  MappingRule,
  MarginStep,
  MarginTenor,
  MarketConditions,
  MarketContextState,
  MarketDataHierarchy,
  MarketDataTarget,
  MarketDependencies,
  MarketMapping,
  MarketQuoteOverrides,
  MarketScalar,
  MatchingConfig,
  MaturityConstraints,
  MbsPaymentRule,
  McConfig,
  MertonBarrierType,
  MertonMcCalibrationSpec,
  MertonMcConfig,
  MertonModel,
  Metadata,
  MetricId,
  MetricPricingOverrides,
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
  NonNegativeF64Wire,
  NotionalExchange,
  NplResolutionAnchor,
  ObservedCouponFixing,
  OidEirSpec,
  OidPolicy,
  OpenUnitIntervalF64Wire,
  Opening,
  OptionType,
  OtcMarginSpec,
  OveradvancePolicy,
  OvernightCoupon,
  OvernightCouponConvention,
  OvernightFixing,
  OvernightIndexConstraintApplication,
  OvernightProjection,
  OvernightSpreadCompounding,
  PacCollar,
  PacPayment,
  PacSchedule,
  PanelFrequency,
  PanelSpace,
  PayReceive,
  PaymentCalculation,
  PaymentDayRule,
  PaymentDisposition,
  PaymentType,
  PayoutTiming,
  PeFundWaterfallSpec,
  PeFundWaterfallTranche,
  PenaltyStep,
  PendingDistribution,
  PendingDistributionStatus,
  PendingNoteCoupon,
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
  PositiveF64Wire,
  PremiumLegSpec,
  PrepaymentApplicationOrder,
  PrepaymentCurve,
  PrepaymentModelSpec,
  PrepaymentPenalty,
  PrepaymentResponseSpec,
  PriceCurveKind,
  PriceTrigger,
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
  RegimeInitialization,
  ReinvestmentAssumptions,
  ReinvestmentCriteria,
  ReinvestmentPeriod,
  RepLine,
  ReplicationSupport,
  Repo,
  RepoDayCountWire,
  ReserveAccountSpec,
  ReserveInterestDestination,
  ReserveTarget,
  ResettingSide,
  ResidualUnavailable,
  ResolvedCompositeLeg,
  ResultsMeta,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RiskMeasure,
  RoughHestonControls,
  RoundingContext,
  RoundingConvention,
  RoundingMode,
  SabrParameterData,
  SabrParameters,
  ScalarTimeSeries,
  ScenarioPricingOverrides,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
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
  ShiftMode,
  ShiftingInterestSpec,
  ShiftingInterestStep,
  ShortRatePeriod,
  ShortRateQuotes,
  ShortRateTreeModel,
  SifmaSettlementClass,
  SimmCreditClassification,
  SimmCreditSector,
  Snowball,
  SnowballState,
  SnowballVariant,
  SourceLine,
  SpecialServicingSpec,
  StarterProfileProvenance,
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
  TailConfidenceF64Wire,
  TargetOcSpec,
  Tarn,
  TarnState,
  TaylorAttributionConfig,
  TbaAllocatedPool,
  TbaDeliveryLot,
  TbaDeliveryState,
  TbaTerm,
  Tenor,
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
  ThresholdToggle,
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
  UnmatchedPolicy,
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
  VolConstruction,
  VolCube,
  VolInterpolationMode,
  VolModel,
  VolModelChoice,
  VolQuoteType,
  VolState,
  VolSurface,
  VolSurfaceAxis,
  VolSurfaceExtrapolation,
  VolatilityClock,
  VolatilityDependency,
  VolatilityIndexFuture,
  VolatilityIndexFutureOption,
  VolatilityModel,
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
 * Snapshot of extractable model parameters from an instrument.
 *
 * Different instrument types have different model parameters that affect
 * pricing. This enum captures the relevant parameters for each type.
 */
export type ModelParamsSnapshot =
  | {
      structured_credit: {
        /**
         * Default model specification.
         */
        default_spec: _common.DefaultModelSpec;
        /**
         * Prepayment model specification.
         */
        prepayment_spec: _common.PrepaymentModelSpec;
        /**
         * Recovery model specification.
         */
        recovery_spec: _common.RecoveryModelSpec;
      };
    }
  | {
      convertible: {
        /**
         * Conversion specification for convertible bonds.
         */
        conversion_spec: _common.ConversionSpec;
      };
    }
  | "none";
/**
 * Exact schema marker accepted by attribution envelopes.
 */
export type AttributionSchema = "finstack_quant.attribution/1";
/**
 * A money bucket of an attribution result, named by the result field holding
 * it; the instrument and portfolio results use the same fields.
 */
export type PnlBucket =
  | "carry"
  | "rates_curves_pnl"
  | "credit_curves_pnl"
  | "inflation_curves_pnl"
  | "correlations_pnl"
  | "fx_pnl"
  | "fx_translation_pnl"
  | "vol_pnl"
  | "cross_factor_pnl"
  | "model_params_pnl"
  | "market_scalars_pnl"
  | "residual";
/**
 * Input weighting mode for market-value positions.
 */
export type ReturnContributionWeighting = "net_market_value" | "gross";

/**
 * Complete specification for P&L attribution runs with instrument and market snapshots
 */
export interface AttributionEnvelope {
  /**
   * The attribution specification
   */
  attribution: AttributionSpec;
  /**
   * Schema version identifier (currently "finstack_quant.attribution/1")
   */
  schema: AttributionSchema;
}
/**
 * Attribution specification for a single P&L attribution run.
 *
 * Contains all data needed to perform attribution: instrument, market snapshots,
 * dates, and methodology.
 */
export interface AttributionSpec {
  /**
   * Valuation date at T₀
   */
  as_of_t0: _common.DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: _common.DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: _common.CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: _common.ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Instrument payload to attribute, without its instrument envelope.
   */
  instrument: _common.InstrumentJson;
  /**
   * Market context at T₀
   */
  market_t0: _common.MarketContextState;
  /**
   * Market context at T₁
   */
  market_t1: _common.MarketContextState;
  /**
   * Attribution methodology
   */
  method: _common.AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: _common.Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Optional residual tolerance in percent of absolute total P&L (0.1 for 0.1%).
   */
  tolerance_pct?: number | null;
}
/**
 * Options controlling the credit-factor detail emitted by attribution.
 *
 * Defaults: per-issuer adder breakdown OFF (large-portfolio payload control);
 * per-bucket breakdown ON.
 */
export interface CreditFactorDetailOptions {
  /**
   * When true, populate `LevelPnl.by_bucket` for every level. When false,
   * only `LevelPnl.total` is populated. Defaults to `true`.
   */
  include_per_bucket_breakdown?: boolean;
  /**
   * When true, populate `CreditFactorAttribution.adder_pnl_by_issuer`.
   * Defaults to `false` to keep payload small for big portfolios.
   */
  include_per_issuer_adder?: boolean;
}
/**
 * Shared market snapshots, dates, method and options for a batch of instruments
 */
export interface AttributionInputs {
  /**
   * Valuation date at T₀
   */
  as_of_t0: _common.DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: _common.DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: _common.CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: _common.ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Market context at T₀
   */
  market_t0: _common.MarketContextState;
  /**
   * Market context at T₁
   */
  market_t1: _common.MarketContextState;
  /**
   * Attribution methodology
   */
  method: _common.AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: _common.Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Optional residual tolerance in percent of absolute total P&L (0.1 for 0.1%).
   */
  tolerance_pct?: number | null;
}
/**
 * Shared valuation dates, attribution method and options when native markets are supplied separately
 */
export interface AttributionOptions {
  /**
   * Valuation date at T₀
   */
  as_of_t0: _common.DateWire;
  /**
   * Valuation date at T₁
   */
  as_of_t1: _common.DateWire;
  /**
   * Detail/payload options for `credit_factor_detail`. Inert when
   * `credit_factor_model` is `None`.
   */
  credit_factor_detail_options?: CreditFactorDetailOptions;
  /**
   * Optional calibrated credit factor model. When present (and the
   * instrument has a recognizable issuer + credit-curve exposure), the
   * returned `PnlAttribution` carries a `credit_factor_detail` field with
   * generic / per-level / adder P&L additively decomposing
   * `credit_curves_pnl`. Parallel and waterfall populate the detail via
   * the reprice cascade; metrics-based and Taylor back-solve it after
   * the linear decomposition.
   */
  credit_factor_model?: _common.CreditFactorModel | null;
  /**
   * Controls whether attribution's per-factor repricings run in parallel.
   *
   * Defaults to [`ExecutionPolicy::Serial`] when omitted. Opt into
   * [`ExecutionPolicy::Parallel`] only when the caller is not already
   * parallelizing an outer portfolio or batch loop.
   */
  execution_policy?: _common.ExecutionPolicy | null;
  /**
   * Option to compute all 36 cross-factor pairs when enabled
   */
  full_cross_attribution?: boolean;
  /**
   * Attribution methodology
   */
  method: _common.AttributionMethod;
  /**
   * Metrics to compute for metrics-based attribution (optional).
   * If not provided, a default set will be used.
   */
  metrics?: string[] | null;
  /**
   * Optional model parameters at T₀ (for attributing parameter changes)
   */
  model_params_t0?: ModelParamsSnapshot | null;
  /**
   * Rate bump size in basis points for sensitivities
   */
  rate_bump_bp?: number | null;
  /**
   * Rounding scale override (number of decimal places) for the pricing
   * currency and, when set, `target_currency`.
   */
  rounding_scale?: number | null;
  /**
   * Strict validation mode, for every method. When omitted, official
   * spec/execution reports default to `true`: an attribution flagged
   * invalid (a factor that could not be priced or measured) is returned as
   * an error instead of a result whose residual absorbed the failure. Set
   * to `false` only for diagnostic runs that must complete with a
   * soft-failed factor.
   */
  strict_validation?: boolean | null;
  /**
   * Optional reporting currency for the attribution output.
   *
   * When supplied and different from the instrument's native pricing
   * currency, the per-instrument attribution is computed in native
   * currency and then translated to `target_currency` via
   * [`crate::translate_to_target_currency`]. The translation:
   *
   * - converts every aggregate factor amount at `market_t1`'s FX,
   * - emits a new `fx_translation_pnl` field that captures the FX move
   *   applied to the opening position (`val_t0 × ΔFX`),
   * - stamps `meta.fx_policy.target_currency` so downstream consumers know the
   *   report is in a non-native currency.
   *
   * When `None` (the default), the attribution stays in
   * `val_t1.currency()`.
   */
  target_currency?: _common.Currency | null;
  /**
   * Absolute tolerance for residual validation (optional)
   */
  tolerance_abs?: number | null;
  /**
   * Optional residual tolerance in percent of absolute total P&L (0.1 for 0.1%).
   */
  tolerance_pct?: number | null;
}
/**
 * Complete attribution result with P&L attribution and metadata.
 */
export interface AttributionResult {
  /**
   * P&L attribution with factor decomposition
   */
  attribution: _common.PnlAttribution;
  /**
   * Results metadata (timestamp, version, rounding context, etc.)
   */
  results_meta: _common.ResultsMeta;
}
/**
 * Complete result of a P&L attribution run including factor decomposition and metadata
 */
export interface AttributionResultEnvelope {
  /**
   * The attribution result
   */
  result: AttributionResult;
  /**
   * Schema version identifier.
   *
   * Deserialization rejects unknown versions instead of silently
   * re-interpreting them as the current result contract.
   */
  schema: AttributionSchema;
}
/**
 * Benchmark-relative return attribution.
 */
export interface BenchmarkRelativeContribution {
  /**
   * Portfolio return minus benchmark return.
   */
  active_return: number;
  /**
   * Brinson-Fachler allocation effect.
   */
  allocation_effect: number;
  /**
   * Benchmark total return.
   */
  benchmark_return: number;
  /**
   * Group dimension the Brinson decomposition collapsed to.
   *
   * Multi-dimensional inputs pick one dimension (`sector` when present,
   * else the first dimension name alphabetically); `None` when positions
   * carry no groups at all (a single `all` bucket).
   */
  group_dimension?: string | null;
  /**
   * Brinson-Fachler interaction effect.
   */
  interaction_effect: number;
  /**
   * Difference between active return and reconstructed Brinson effects.
   */
  residual: number;
  /**
   * Brinson-Fachler selection effect.
   */
  selection_effect: number;
  [k: string]: unknown;
}
/**
 * Factor contribution output row.
 */
export interface FactorReturnContribution {
  /**
   * Exposure times factor return.
   */
  contribution: number;
  /**
   * Portfolio exposure to the factor.
   */
  exposure: number;
  /**
   * Factor identifier.
   */
  factor: string;
  /**
   * Factor return over the attribution period.
   */
  factor_return: number;
  [k: string]: unknown;
}
/**
 * Group-level contribution row.
 */
export interface GroupContribution {
  /**
   * Sum of instrument contributions in the bucket.
   */
  contribution: number;
  /**
   * Group bucket key.
   */
  key: string;
  [k: string]: unknown;
}
/**
 * Per-instrument contribution output row.
 */
export interface InstrumentContribution {
  /**
   * Active contribution versus benchmark contribution, when benchmark is supplied.
   */
  active_contribution?: number | null;
  /**
   * Weight times return.
   */
  contribution: number;
  /**
   * Stable instrument identifier.
   */
  id: string;
  /**
   * Period arithmetic return.
   */
  return: number;
  /**
   * Portfolio weight used for contribution.
   */
  weight: number;
  [k: string]: unknown;
}
/**
 * One money bucket of a P&L attribution with its share of total P&L
 */
export interface PnlBucketShare {
  /**
   * The bucket's P&L as attributed, in the `total_pnl` currency.
   */
  amount: _common.Money;
  /**
   * Result field holding this bucket (`carry`, `rates_curves_pnl`, ...,
   * `residual`); the instrument and portfolio results use the same names.
   */
  field: PnlBucket;
  /**
   * Signed share of total P&L in percentage points (`25.0` = 25%); `None`
   * when `total_pnl` is exactly zero and the share is undefined.
   */
  pct_of_total?: number | null;
}
/**
 * Factor exposure input row.
 */
export interface ReturnContributionFactor {
  /**
   * Portfolio exposure to the factor.
   */
  exposure: number;
  /**
   * Factor identifier.
   */
  factor: string;
  /**
   * Factor return over the attribution period.
   */
  factor_return: number;
}
/**
 * Position input row for return contribution attribution.
 */
export interface ReturnContributionPosition {
  /**
   * Optional benchmark return for Brinson-Fachler output.
   */
  benchmark_return?: number | null;
  /**
   * Optional benchmark weight for Brinson-Fachler output.
   */
  benchmark_weight?: number | null;
  /**
   * Arbitrary grouping labels.
   */
  groups?: {
    [k: string]: string;
  };
  /**
   * Stable instrument identifier.
   */
  id: string;
  /**
   * Position market value. Mutually exclusive with `weight`.
   */
  market_value?: number | null;
  /**
   * Period arithmetic return.
   */
  return: number;
  /**
   * Position weight. Mutually exclusive with `market_value`.
   */
  weight?: number | null;
}
/**
 * Return contribution by instrument, group and factor, with the benchmark-relative Brinson split when a benchmark is supplied
 */
export interface ReturnContributionResult {
  /**
   * Benchmark-relative attribution, when benchmark fields are supplied.
   */
  benchmark_relative?: BenchmarkRelativeContribution | null;
  /**
   * Factor contribution rows.
   */
  factor_contribution: FactorReturnContribution[];
  /**
   * Contributions by arbitrary group dimension.
   */
  group_contribution: {
    [k: string]: GroupContribution[];
  };
  /**
   * Per-instrument contribution rows.
   */
  instrument_contribution: InstrumentContribution[];
  /**
   * Total portfolio return, equal to summed instrument contribution.
   */
  portfolio_return: number;
  /**
   * Idiosyncratic residual when factor rows are supplied:
   * `portfolio_return − Σ factor contributions`. `None` (and omitted from
   * JSON — additive schema) when the spec carries no factors.
   */
  specific_return?: number | null;
  /**
   * Diagnostic warnings (e.g. leveraged weights from a near-flat net-MV
   * book, explicit weights not summing to 1, or Brinson degenerate-group
   * return substitutions). Omitted from JSON when empty (additive schema).
   */
  warnings?: string[];
  [k: string]: unknown;
}
/**
 * Single-period return contribution: positions with weights or market values, groups, factors and an optional benchmark
 */
export interface ReturnContributionSpec {
  /**
   * Optional factor exposure rows.
   */
  factors?: ReturnContributionFactor[];
  /**
   * Position rows to attribute.
   */
  positions: ReturnContributionPosition[];
  /**
   * Weighting mode for positions that carry market values; `None` is
   * gross weighting. Positions that carry explicit weights take no
   * weighting mode: supplying one with them is an error, since it would
   * have no effect.
   */
  weighting?: ReturnContributionWeighting | null;
}
