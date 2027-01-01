// Generated from the finstack-quant-scenarios JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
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
  BinOp,
  Bond,
  BondFuture,
  BondQuoteInput,
  BootstrapParams,
  BorrowingBaseRules,
  BoundsParams,
  BoundsType,
  BreakevenConfig,
  BreakevenMode,
  BreakevenTarget,
  BumpConfig,
  BusinessDayConvention,
  CFKind,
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
  CapFloorVolType,
  CapitalFxPolicy,
  CapitalStructureCovenantsSpec,
  CapitalStructureSpec,
  CardPortfolioSpec,
  CarryDetail,
  CashFlow,
  CashFlowAccrual,
  CashFlowMeta,
  CashFlowSchedule,
  CashSettlementMethod,
  CashSweepEvent,
  CashTrapSpec,
  CashTrapTrigger,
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
  ComparisonRounding,
  CompositeInstrument,
  CompositeLegSpec,
  CompositeSpec,
  CompositeState,
  Compounding,
  ConcentrationLimit,
  ConcentrationScope,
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
  CreditDefaultSwap,
  CreditFactorAttribution,
  CreditParams,
  CreditRating,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CrossFactorDetail,
  CsaSpec,
  Currency,
  CurveKind,
  CurvePctParams,
  CustomCashflowSpec,
  DateWire,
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
  DigitalPayoutType,
  DilutionEvent,
  DilutionSecurity,
  DiscountObligationRule,
  DiscountedCashFlow,
  DistributionGateSpec,
  DistributionParams,
  DividendAdjustment,
  DividendEvent,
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
  ExcessSpreadObservation,
  ExcessSpreadSpec,
  ExecutionPolicy,
  ExerciseStyle,
  Expr,
  ExprNode,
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
  ForecastTiming,
  ForecastTrendMethod,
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
  FxConversionPolicy,
  FxDeltaConvention,
  FxDigitalOption,
  FxForward,
  FxFuture,
  FxFutureMarkSource,
  FxFutureOption,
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
  GenericPoolAssumptions,
  GridMode,
  GrowthPctParams,
  HedgeSwap,
  Id,
  ImMethodology,
  ImParameters,
  IncentiveFeeSpec,
  IndeterminatePolicy,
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
  InstrumentEnvelope,
  InstrumentExerciseOverride,
  InstrumentJson,
  InstrumentPricingOverrides,
  InstrumentSchema,
  InstrumentType,
  IntegralFeeKind,
  InterestRateFuture,
  InterestRateFutureOption,
  InterestRateProcessSpec,
  InterestRateSwap,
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
  LookbackOption,
  LookbackType,
  LossAllocationPolicy,
  LossRecognition,
  MakeWholeSpec,
  ManagementFeeType,
  MarginStep,
  MarginTenor,
  MarketConditions,
  MarketQuoteOverrides,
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
  ModelConfig,
  ModificationSpec,
  Money,
  Monitoring,
  MonthlyControls,
  MoveUnit,
  MtMFxResetSpec,
  Ndf,
  NdfFixingSource,
  NdfQuoteConvention,
  NodeSpec,
  NodeType,
  NodeValueType,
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
  OvernightSpreadCompounding,
  OverrideParams,
  PacCollar,
  PacPayment,
  PacSchedule,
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
  PeriodPlan,
  PiecewiseConstantCurve,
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
  PrepaymentPenalty,
  PrepaymentPrice,
  PrepaymentResponseSpec,
  PrepaymentSpec,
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
  RateConflictRule,
  RateNotePeriod,
  RateOptionType,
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
  RefinancingSpec,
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
  ReserveSpec,
  ReserveTarget,
  ReserveTargetSpec,
  ResettingSide,
  ResolvedCompositeLeg,
  ResultsMeta,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverLiquiditySpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RollForwardReport,
  RollupMethod,
  RoughHestonControls,
  RoundingContext,
  RoundingConvention,
  RoundingMode,
  SabrParameterData,
  SabrParameters,
  ScalarTimeSeries,
  ScenarioChangeManifest,
  ScenarioMarketTarget,
  ScenarioPricingOverrides,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  SchwartzSmithParams,
  SeasonalMode,
  SeasonalParams,
  SeedWire,
  SensitivityBucket,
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
  ShortRateTreeModel,
  SifmaSettlementClass,
  SimmCreditClassification,
  SimmCreditSector,
  Snowball,
  SnowballState,
  SnowballVariant,
  SourceLine,
  SpecialServicingSpec,
  SpringingCondition,
  StarterProfileProvenance,
  StatementProceedsSweepSpec,
  StepDownSpec,
  StepDownTrigger,
  StepUpCouponSpec,
  StochasticDefaultSpec,
  StochasticPrepaySpec,
  StochasticToggle,
  StochasticUtilizationSpec,
  StructuredCredit,
  StructuredCreditTranche,
  StubKind,
  SwapNotional,
  SwapPriority,
  Swaption,
  SweepConflictRule,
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
  TermLoan,
  TermLoanCovenantEvents,
  TermObservation,
  TermOutSpec,
  TerminalPrincipalRule,
  TerminalValueSpec,
  ThetaDayBasis,
  ThresholdDirection,
  ThresholdSchedule,
  ThresholdTest,
  ThresholdToggle,
  TimeSeriesParams,
  ToggleExerciseModel,
  TouchType,
  Tranche,
  TrancheClaim,
  TrancheClaimKind,
  TrancheClaims,
  TrancheCopula,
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
  UnresolvedTargetKind,
  UpfrontFee,
  UtilizationProcess,
  ValuationDiscounts,
  VarConfig,
  VarMethod,
  VariancePayment,
  VariancePhase,
  VariancePublication,
  VarianceSwap,
  VarianceWingPolicy,
  VmParameters,
  VolSurfaceExtrapolation,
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

/**
 * Asset class categories affected by a stress template.
 *
 * These values describe the primary risk buckets touched by a historical
 * scenario so registries can expose coarse filtering and search.
 */
export type AssetClass = "rates" | "credit" | "equity" | "fx" | "volatility" | "commodity";
/**
 * A predicate for filtering nodes by their tags.
 */
export type TagPredicate =
  | {
      equals: {
        /**
         * Non-blank tag key to match.
         */
        key: string;
        /**
         * Expected tag value.
         */
        value: string;
      };
    }
  | {
      in: {
        /**
         * Non-blank tag key to match.
         */
        key: string;
        /**
         * Accepted tag values.
         */
        values: string[];
      };
    }
  | {
      exists: {
        /**
         * Non-blank tag key that must be present.
         */
        key: string;
      };
    };
/**
 * Individual operation within a scenario.
 *
 * Each variant represents a specific type of shock or adjustment that can be
 * applied to market data, instruments, statements, or the valuation horizon.
 * Units are encoded in the variant name and field docs:
 * - `Pct` fields use percentage points (`5.0 = +5%`)
 * - `Bp` fields use additive rate basis points (1 bp = 1e-4)
 * - Vol-index `Pts` are **index points** (`1.0` on 18.5 → 19.5)
 * - Correlation / base-corr `Pts` are **decimal correlation** (`0.02` = +0.02)
 *
 * Hierarchy-targeted variants are resolved into direct identifiers during
 * [`crate::ScenarioEngine::apply`] using the market hierarchy attached
 * to the execution context.
 */
export type OperationSpec =
  | {
      /**
       * Base currency in the FX pair.
       */
      base: _common.Currency;
      kind: "market_fx_pct";
      /**
       * Percentage change (positive means base strengthens).
       */
      pct: number;
      /**
       * Quote currency in the FX pair.
       */
      quote: _common.Currency;
    }
  | {
      /**
       * Equity identifiers to shock, each listed once. Historical fixings
       * (`FIXING:` identifiers) cannot be shocked.
       */
      ids: string[];
      kind: "equity_price_pct";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Attributes to match. Matching uses AND semantics with
       * case-insensitive key/value comparison.
       */
      attrs: {
        [k: string]: string;
      };
      kind: "instrument_price_pct_by_attr";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Additive rate shift in basis points.
       */
      bp: number;
      /**
       * Curve identifier.
       */
      curve_id: _common.Id;
      /**
       * Rate curve family (Discount, Forward, ParCDS or Inflation).
       */
      curve_kind: _common.CurveKind;
      /**
       * Discount curve a par-CDS bump re-bootstraps the hazard curve against.
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; no discount curve is inferred from the market or a currency.
       */
      discount_curve_id?: _common.Id | null;
      kind: "curve_parallel_bp";
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: _common.Id;
      /**
       * Rate curve family (Discount, Forward, ParCDS or Inflation).
       */
      curve_kind: _common.CurveKind;
      /**
       * Discount curve a par-CDS bump re-bootstraps the hazard curve against.
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; no discount curve is inferred from the market or a currency.
       */
      discount_curve_id?: _common.Id | null;
      kind: "curve_node_bp";
      /**
       * How requested tenors map to curve pillars: one pillar per node
       * (`Exact`), or a shock curve evaluated at every pillar
       * (`Interpolate`, the default).
       */
      match_mode?: TenorMatchMode;
      /**
       * Vector of `(tenor, shift)` pairs where shift is in rate basis points.
       * Two tenors resolving to the same curve time must carry the same
       * shift (it is then applied once); different shifts are an error.
       */
      nodes: [string, number][];
    }
  | {
      /**
       * Identifier of the commodity price curve.
       */
      curve_id: _common.Id;
      kind: "commodity_curve_parallel_pct";
      /**
       * Percentage change, such that `5.0` raises prices by five percent.
       */
      pct: number;
    }
  | {
      /**
       * Identifier of the commodity price curve.
       */
      curve_id: _common.Id;
      kind: "commodity_curve_node_pct";
      /**
       * Policy for requested tenors between curve pillars.
       */
      match_mode?: TenorMatchMode;
      /**
       * Pairs of tenor and percentage price change; `5.0` raises price by five percent.
       */
      nodes: [string, number][];
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: _common.Id;
      kind: "vol_index_parallel_pts";
      /**
       * Absolute index-point shift.
       */
      points: number;
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: _common.Id;
      kind: "vol_index_node_pts";
      /**
       * How to handle tenors not in the curve.
       */
      match_mode?: TenorMatchMode;
      /**
       * Vector of (tenor, points) pairs in absolute vol-index points.
       */
      nodes: [string, number][];
    }
  | {
      kind: "base_corr_parallel_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Surface identifier.
       */
      surface_id: _common.Id;
    }
  | {
      /**
       * Unique original-pool detachments in whole basis points from 0 through
       * 10,000, e.g. 700 for 7%. Each must identify an exact curve knot.
       * Omitting the filter selects all knots and an empty list selects none.
       */
      detachment_bp?: number[] | null;
      kind: "base_corr_bucket_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Surface identifier.
       */
      surface_id: _common.Id;
    }
  | {
      kind: "vol_surface_parallel_pct";
      /**
       * Percentage change in volatility.
       */
      pct: number;
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: _common.Id;
    }
  | {
      kind: "vol_surface_bucket_pct";
      /**
       * Percentage change in volatility.
       */
      pct: number;
      /**
       * Optional strike levels.
       */
      strikes?: number[] | null;
      /**
       * Optional tenor strings (e.g., "1M", "3M"). Each must fall exactly on
       * a stored expiry on the surface's clock; there is no snapping.
       */
      tenors?: string[] | null;
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: _common.Id;
    }
  | {
      kind: "stmt_forecast_percent";
      /**
       * Statement node identifier.
       */
      node_id: _common.Id;
      /**
       * Percentage change to apply.
       */
      pct: number;
    }
  | {
      kind: "stmt_forecast_assign";
      /**
       * Statement node identifier.
       */
      node_id: _common.Id;
      /**
       * Finite absolute value in the node's units; monetary nodes retain
       * their currency and interpret this as major currency units.
       */
      value: number;
    }
  | {
      /**
       * The rate binding specification to apply.
       */
      binding: RateBindingSpec;
      kind: "rate_binding";
    }
  | {
      /**
       * Attributes to match. Matching uses AND semantics with
       * case-insensitive key/value comparison.
       */
      attrs: {
        [k: string]: string;
      };
      /**
       * Basis point shift to apply.
       */
      bp: number;
      kind: "instrument_spread_bp_by_attr";
    }
  | {
      /**
       * Instrument types to shock; at least one.
       */
      instrument_types: _common.InstrumentType[];
      kind: "instrument_price_pct_by_type";
      /**
       * Percentage price change.
       */
      pct: number;
    }
  | {
      /**
       * Basis point shift to apply.
       */
      bp: number;
      /**
       * Instrument types to shock; at least one.
       */
      instrument_types: _common.InstrumentType[];
      kind: "instrument_spread_bp_by_type";
    }
  | {
      /**
       * Additive shock in decimal correlation (`0.02` = +0.02).
       */
      delta_pts: number;
      kind: "asset_correlation_pts";
    }
  | {
      /**
       * Replacement default model (annual CDR or SDA curve).
       */
      default_spec?: _common.DefaultModelSpec | null;
      kind: "structured_credit_assumptions";
      /**
       * Replacement prepayment model (annual CPR or PSA curve).
       */
      prepayment_spec?: _common.PrepaymentModelSpec | null;
      /**
       * Replacement recovery rate and recovery lag.
       */
      recovery_spec?: _common.RecoveryModelSpec | null;
    }
  | {
      /**
       * Additive rate shift in basis points.
       */
      bp: number;
      /**
       * Rate curve family (Discount, Forward, ParCDS or Inflation).
       */
      curve_kind: _common.CurveKind;
      /**
       * Discount curve for par-CDS hazard-curve recalibration.
       *
       * Required when `curve_kind` is `ParCDS` and rejected for every other
       * kind; propagated to each expanded [`OperationSpec::CurveParallelBp`].
       */
      discount_curve_id?: _common.Id | null;
      kind: "hierarchy_curve_parallel_bp";
      /**
       * Hierarchy target to resolve to curves.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_commodity_curve_parallel_pct";
      /**
       * Percentage change, such that `5.0` raises prices by five percent.
       */
      pct: number;
      /**
       * Predicate identifying the target commodity curves.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_vol_surface_parallel_pct";
      /**
       * Percentage change in volatility.
       */
      pct: number;
      /**
       * Hierarchy target to resolve to surfaces.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_equity_price_pct";
      /**
       * Percentage price change.
       */
      pct: number;
      /**
       * Hierarchy target to resolve to equity IDs.
       */
      target: HierarchyTarget;
    }
  | {
      kind: "hierarchy_base_corr_parallel_pts";
      /**
       * Absolute shift in decimal correlation (`0.02` = +0.02).
       */
      points: number;
      /**
       * Hierarchy target to resolve to surfaces.
       */
      target: HierarchyTarget;
    }
  | {
      /**
       * Whether to continue applying scenario shocks after the roll.
       *
       * When `false`, this operation must be the sole operation in the
       * scenario and [`crate::ScenarioEngine::apply`] returns immediately
       * after the roll-forward step.
       */
      apply_shocks?: boolean;
      kind: "time_roll_forward";
      /**
       * Period to roll forward (e.g., "1D", "1W", "1M", "1Y")
       */
      period: string;
      /**
       * Roll mode controlling calendar vs business-day behaviour.
       *
       * Defaults to `BusinessDays`, which respects calendars when provided.
       */
      roll_mode?: TimeRollMode;
    };
/**
 * Strategy for aligning requested tenor bumps with curve pillars.
 *
 * [`TenorMatchMode::Exact`] requires each requested tenor to coincide with an
 * existing pillar and moves only that pillar by the node's size.
 *
 * [`TenorMatchMode::Interpolate`] reads the nodes as a **shock curve in
 * time**: linear in time between adjacent requested tenors, flat before the
 * first and after the last. Every native pillar of the target curve moves by
 * the shock curve's value at that pillar's time, in the coordinate each kind
 * shocks (continuous zero rate for discount and forward curves, annual CPI
 * growth for inflation, par spread quotes for par-CDS, relative price for
 * commodity, absolute points for volatility index). A pillar exactly at a
 * requested tenor moves by that node's size; a pillar between two requested
 * tenors `t₁ < t < t₂` moves by `s₁ + (s₂ − s₁)(t − t₁)/(t₂ − t₁)`. A single
 * node is therefore a parallel shift, and any steepener, flattener or twist
 * applies as written. Between pillars the curve follows its own
 * interpolation of the moved pillars, so a requested tenor that is not a
 * pillar is not guaranteed to move by exactly its size where the shock
 * curve has a kink between two pillars. A requested tenor outside the
 * pillar range emits [`Warning::TenorExtrapolated`](crate::warning::Warning::TenorExtrapolated).
 * An inflation curve's base CPI and a par-CDS curve's origin have no pillar
 * to move.
 */
export type TenorMatchMode = "exact" | "interpolate";
/**
 * Controls how time roll-forward periods are interpreted.
 *
 * Use [`TimeRollMode::BusinessDays`] when the scenario should respect holiday
 * calendars and business-day adjustment rules. Use
 * [`TimeRollMode::CalendarDays`] when the tenor should be added without a
 * business-day adjustment.
 *
 * # Reported day counts are always calendar days
 *
 * Every mode reports `RollForwardReport::days` (and `HorizonResult::horizon_days`)
 * as the *calendar-day* span between the old and new as-of dates. `BusinessDays`
 * adjusts the **target date**, not the unit of the count: a `1M` business-day
 * roll whose target is carried from a Saturday to the following Monday reports
 * 33 calendar days, not 31 and not a business-day tally. Downstream ACT/365F
 * annualization depends on this.
 */
export type TimeRollMode = "business_days" | "calendar_days";
/**
 * Controls how shocks at multiple hierarchy levels combine for a single market target.
 */
export type ResolutionMode = "most_specific_wins" | "cumulative";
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
  /**
   * Mutated instruments in input order, encoded as canonical envelopes.
   * Absent when no inventory was supplied; an empty inventory stays empty.
   */
  instruments?: _common.InstrumentEnvelope[] | null;
  /**
   * Mutated market context.
   */
  market: {
    [k: string]: unknown;
  };
  /**
   * Mutated financial model in declaration order, when a model was supplied.
   */
  model?: _common.FinancialModelSpec | null;
  /**
   * Canonical application counters, change manifest, warnings and policy stamp.
   */
  report: _common.ApplicationReport;
}
/**
 * A target specifying a hierarchy path with an optional tag filter.
 */
export interface HierarchyTarget {
  /**
   * Non-empty path through the hierarchy (e.g., `["Credit", "US", "IG"]`).
   */
  path: string[];
  /**
   * Optional tag filter applied to nodes in the subtree; an empty filter
   * canonicalizes to `None`.
   */
  tag_filter?: TagFilter | null;
}
/**
 * A filter combining multiple tag predicates (AND semantics).
 */
export interface TagFilter {
  /**
   * All predicates must match (AND semantics).
   */
  predicates: TagPredicate[];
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
   * Final instrument value at (market_t1, as_of_t1).
   */
  terminal_value: _common.Money;
  [k: string]: unknown;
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
   * Total return as a decimal fraction (`0.05` = +5%); `None` when undefined.
   */
  total_return?: number | null;
}
/**
 * Configuration for rate binding between curves and statement nodes.
 *
 * Specifies how to extract a rate from a market curve and link it to a
 * statement forecast node. This enables automatic propagation of market
 * rate shocks to financial statement projections.
 *
 * The extracted rate is written into the statement model as a decimal scalar
 * (for example `0.0525` for 5.25%). `compounding` controls the output quote
 * convention, while `day_count` optionally overrides the curve's native day
 * count when converting `tenor` into a year fraction. Monetary target nodes
 * are rejected during application because a rate is dimensionless.
 *
 * Persisted `day_count` override values are the canonical snake_case
 * [`DayCount`] labels: `act_360`, `act_365f`, `act_365l`, `nl_365`, `30_360`,
 * `30e_360`, `30e_360_isda`, `act_act`, `act_act_isma`, and `bus_252`.
 */
export interface RateBindingSpec {
  /**
   * Compounding convention for rate conversion.
   */
  compounding?: _common.Compounding;
  /**
   * Curve ID to extract rate from.
   */
  curve_id: _common.Id;
  /**
   * Output quote day-count convention. If `None`, uses the curve's convention.
   * Changes the annualized rate while preserving maturity dates and the
   * curve-implied accumulation factor; native curve query times are unchanged.
   */
  day_count?: _common.DayCount | null;
  /**
   * Statement node ID to receive the rate.
   */
  node_id: _common.Id;
  /**
   * Tenor for rate extraction (e.g., "3M", "1Y").
   */
  tenor: string;
}
/**
 * Scenario specification with typed market, instrument, statement, and time-roll operations, as every host ingests it.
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
  operations: OperationSpec[];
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
