// Generated from the finstack-quant-valuations JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  AblBalanceUpdate,
  AblCollateralCategory,
  AblReserve,
  ActiveBindingNamespace,
  ActiveMarketBinding,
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
  Attributes,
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
  BorrowingBaseRules,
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
  CaptureRequest,
  CapturedCashflow,
  CapturedPath,
  CardPortfolioSpec,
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
  CoveragePlacement,
  CoverageRules,
  CoverageTestAction,
  CoverageTestSpec,
  CoverageTestType,
  CoverageTrigger,
  CreditDefaultSwap,
  CreditDerivativeValuationDetails,
  CreditParams,
  CreditRating,
  CreditSpreadProcessSpec,
  CreditStateVariable,
  CsaSpec,
  Currency,
  CustomCashflowSpec,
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
  Deposit,
  Diagnostic,
  DigitalPayoutType,
  DilutionEvent,
  DilutionSecurity,
  DiscountObligationRule,
  DiscountedCashFlow,
  DistributionSummary,
  DividendAdjustment,
  DividendEvent,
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
  ErrorKind,
  ExcessSpreadObservation,
  ExcessSpreadSpec,
  ExerciseStyle,
  ExplanationTrace,
  Expr,
  ExprNode,
  FactorDescriptor,
  FactorVintage,
  FeeStep,
  FeeTier,
  FiIndexTotalReturnSwap,
  FinalPayoffType,
  FinancingLegSpec,
  FixedCompoundingBasis,
  FixedCouponSpec,
  FixedLegSpec,
  FlatCarryPolicy,
  FloatLegSpec,
  FloatingCouponSpec,
  FloatingLegCompounding,
  FloatingRateSpec,
  ForecastTiming,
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
  FxSpot,
  FxSpotBasis,
  FxSwap,
  FxTouchOption,
  FxValuationDetails,
  FxVarianceSwap,
  GenericPoolAssumptions,
  GridMode,
  HedgeSwap,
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
  LevelPaymentResetPolicy,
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
  LookbackOption,
  LookbackType,
  LossAllocationPolicy,
  LossRecognition,
  MakeWholeSpec,
  ManagementFeeType,
  MarginStep,
  MarginTenor,
  MarketConditions,
  MarketDependencies,
  MarketQuoteOverrides,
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
  ModelConfig,
  ModelKey,
  ModificationSpec,
  Money,
  MoneyEstimate,
  Monitoring,
  MonteCarloValuationDetails,
  MonthlyControls,
  MtMFxResetSpec,
  Ndf,
  NdfFixingSource,
  NdfQuoteConvention,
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
  PacCollar,
  PacPayment,
  PacSchedule,
  PathDataset,
  PathMode,
  PathRequest,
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
  PikMode,
  PikSchedule,
  PikToggle,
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
  PriceTrigger,
  PricingCapture,
  PricingEvent,
  PrimitiveAggregate,
  PrimitiveExposure,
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
  ResolvedCompositeLeg,
  ResultsMeta,
  ReturnFloorKind,
  ReturnFloorSpec,
  RevolverTermOutSpec,
  RevolvingCredit,
  RevolvingCreditFees,
  RevolvingCreditValuationDetails,
  RoughHestonControls,
  RoundingContext,
  RoundingConvention,
  RoundingMode,
  RunMetadata,
  SabrParameterData,
  SabrParameters,
  Sampling,
  ScalarTimeSeries,
  ScenarioPricingOverrides,
  ScheduleParams,
  ScheduledFee,
  SchemaVersion,
  SchwartzSmithParams,
  SeedWire,
  SensitivityBumps,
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
  ShortRateTreeModel,
  SifmaSettlementClass,
  SimmCreditClassification,
  SimmCreditSector,
  Snowball,
  SnowballState,
  SnowballVariant,
  SobolConstruction,
  SobolProfile,
  SpecialServicingSpec,
  StarterProfileProvenance,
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
  TailConfidenceF64Wire,
  TargetOcSpec,
  Tarn,
  TarnState,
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
  ThresholdToggle,
  ToggleExerciseModel,
  TouchType,
  TraceEntry,
  Tranche,
  TrancheClaim,
  TrancheClaimKind,
  TrancheClaims,
  TrancheCopula,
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
  TreeWindow,
  TriggerConsequence,
  TrsDividendSettlement,
  TrsScheduleSpec,
  UnaryOp,
  UpfrontFee,
  UtilizationProcess,
  ValidationReport,
  ValuationDetails,
  ValuationDiscounts,
  ValuationProvenance,
  ValuationResult,
  VarConfig,
  VarMethod,
  VariancePayment,
  VariancePhase,
  VariancePublication,
  VarianceSwap,
  VarianceWingPolicy,
  VmParameters,
  VolSurfaceExtrapolation,
  VolatilityDependency,
  VolatilityIndexFuture,
  VolatilityIndexFutureOption,
  VolatilityModel,
  Waterfall,
  WaterfallRules,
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
 * How the holder leaves the bond on a [`BondWorkoutRow`]'s date.
 */
export type WorkoutExitKind = "call" | "put" | "maturity";
/**
 * Simplified funding leg specification for [`CmsSwap::from_schedule`].
 */
export type FundingLegSpec =
  | {
      /**
       * Day count convention.
       */
      day_count: _common.DayCount;
      /**
       * Fixed coupon rate as a decimal annual rate (0.03 = 3%).
       */
      rate: _common.DecimalWire;
      type: "fixed";
    }
  | {
      /**
       * Day count convention.
       */
      day_count: _common.DayCount;
      /**
       * Forward curve for floating rate projection.
       */
      forward_curve_id: _common.Id;
      /**
       * Additive spread over the floating index in basis points (10 = 10bp).
       */
      spread_bp: _common.DecimalWire;
      type: "floating";
    };
/**
 * Which of bond or stock drives a convertible's value at a share price.
 *
 * Classified by [`ConvertibleSpotRow::hedge_ratio`] on the market bands of 40 and
 * 80 delta. Managers do not agree on the cutoffs: these are the bands Putnam and
 * Lord Abbett publish, and MSCI uses thirds. See
 * `docs/REFERENCES.md#convertible-delta-bands`.
 */
export type ConvertibleRegime = "busted" | "balanced" | "equity_sensitive";
/**
 * Where cash paid to a tranche outside the waterfall came from.
 */
export type NonWaterfallSource =
  | "reserve_interest"
  | "redemption"
  | "spread_account_release"
  | "principal_account_release"
  | "reserve_account_release"
  | "recovery_release"
  | "legal_final_liquidation";
/**
 * Rule for deriving an interest-rate future's reference period from its expiry.
 */
export type IrFutureReferencePeriod =
  "forward_starting" | "imm_quarter_in_arrears" | "calendar_month_in_arrears" | "business_month_in_arrears";
/**
 * High-level asset class of a listed product family.
 */
export type ListedAssetClass =
  "rates" | "fixed_income" | "equity" | "fx" | "commodity" | "volatility" | "digital_assets" | "cross_asset";
/**
 * Readiness of the mapped valuation route.
 */
export type ListedCoverageStatus = "native" | "composed" | "partial";
/**
 * Supported exchange catalog.
 */
export type ListedExchange = "cme" | "eurex" | "montreal" | "sgx";
/**
 * High-level listed product form.
 */
export type ListedProductKind = "future" | "option_on_future" | "option";
/**
 * Risk factor categories for VaR calculation.
 *
 * Each risk factor represents a market variable that can shift and impact
 * portfolio valuations. Rate changes carry exact source-year coordinates.
 */
export type RiskFactorType =
  | {
      /**
       * Curve identifier
       */
      curve_id: _common.Id;
      /**
       * Strictly increasing positive source-year grid containing this center exactly.
       */
      grid_years: number[];
      /**
       * Tenor in years (e.g., 1.0, 5.0, 10.0)
       */
      tenor_years: number;
      type: "discount_rate";
    }
  | {
      /**
       * Curve identifier
       */
      curve_id: _common.Id;
      /**
       * Strictly increasing positive source-year grid containing this center exactly.
       */
      grid_years: number[];
      /**
       * Tenor in years
       */
      tenor_years: number;
      type: "forward_rate";
    }
  | {
      /**
       * Curve identifier
       */
      curve_id: _common.Id;
      /**
       * Tenor in years
       */
      tenor_years: number;
      type: "credit_spread";
    }
  | {
      /**
       * Equity ticker or identifier
       */
      ticker: string;
      type: "equity_spot";
    }
  | {
      /**
       * Base currency of the FX pair.
       */
      base: _common.Currency;
      /**
       * Quote currency of the FX pair.
       */
      quote: _common.Currency;
      type: "fx_spot";
    }
  | {
      /**
       * Expiry in years
       */
      expiry_years: number;
      /**
       * Strike level (absolute or moneyness)
       */
      strike: number;
      type: "implied_vol";
      /**
       * Volatility surface identifier
       */
      vol_surface_id: _common.Id;
    };
/**
 * Treatment of a hazard source whose calibration discount curve moves.
 */
export type UnshiftedHazardPolicy = "frozen_intensity" | "refit_original_quotes";
/**
 * Type of rate index for convention determination.
 *
 * Distinguishes between overnight risk-free rate (RFR) indices and term indices, which have
 * different conventions for compounding, payment frequencies, and reset lags.
 */
export type RateIndexKind = "overnight_rfr" | "term";

/**
 * Option type, notional, strike, underlying swap dates, exercise schedule and curves of a co-terminal Bermudan swaption.
 */
export interface BermudanSwaptionParams {
  /**
   * Discount curve for both legs.
   */
  discount_curve_id: _common.Id;
  /**
   * Exercise dates.
   */
  exercise_schedule: _common.BermudanSchedule;
  /**
   * Projection curve of the floating leg.
   */
  forward_curve_id: _common.Id;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Swap notional; its currency is the payment currency.
   */
  notional: _common.Money;
  /**
   * `call` for a payer (right to pay fixed), `put` for a receiver (right
   * to receive fixed).
   */
  option_type: _common.OptionType;
  /**
   * Fixed rate of the underlying swap as a decimal (0.03 = 3%).
   */
  strike: number;
  /**
   * Maturity of the underlying swap (co-terminal for every exercise).
   */
  underlying_maturity: _common.DateWire;
  /**
   * Effective date of the underlying swap.
   */
  underlying_start_date: _common.DateWire;
  /**
   * Swaption volatility cube.
   */
  vol_surface_id: _common.Id;
}
/**
 * Carry, sensitivity, and signed breakeven across the requested bond horizons.
 */
export interface BondBreakevenLadder {
  /**
   * Valuation date anchoring the horizons.
   */
  as_of: _common.DateWire;
  /**
   * Target and solve mode used for each row.
   */
  config: _common.BreakevenConfig;
  /**
   * Native currency of carry and sensitivity.
   */
  currency: _common.Currency;
  /**
   * Identifier of the priced bond.
   */
  instrument_id: string;
  /**
   * Rows in the requested horizon order.
   */
  rows: BondBreakevenRow[];
}
/**
 * One carry horizon with its sensitivity and solved signed shift.
 */
export interface BondBreakevenRow {
  /**
   * Signed basis points of movement that offset carry under the selected calculation.
   */
  breakeven_bp: number;
  /**
   * Net carry and roll-down in the bond currency over the allowed horizon.
   */
  carry: number;
  /**
   * Requested calendar tenor measured from the valuation date.
   */
  horizon: _common.Tenor;
  /**
   * Signed price change per basis point used by the breakeven calculation:
   * the matched horizon slope `m_H` when linear mode uses one, otherwise
   * the starting-date sensitivity of the selected risk factor.
   */
  sensitivity: number;
}
/**
 * Basis, carry and implied repo rate of every deliverable of a bond future, with the cheapest marked.
 */
export interface BondFutureBasis {
  /**
   * Valuation date.
   */
  as_of: _common.DateWire;
  /**
   * Identifier of the cheapest bond to deliver.
   */
  ctd_bond_id: string;
  /**
   * Delivery date every row is carried to: the first delivery date, or
   * `as_of` once the delivery window is open.
   */
  delivery_date: _common.DateWire;
  /**
   * Futures price the rows are measured at, in points per 100 face: the
   * quoted or official settlement price, or the model price without one.
   */
  futures_price: number;
  /**
   * Identifier of the future.
   */
  instrument_id: string;
  /**
   * One row per deliverable, in basket order.
   */
  rows: BondFutureBasisRow[];
}
/**
 * Delivery economics of one deliverable bond: a row of a [`BondFutureBasis`].
 *
 * Every price is in points per 100 face of the bond.
 */
export interface BondFutureBasisRow {
  /**
   * Identifier of the deliverable bond.
   */
  bond_id: string;
  /**
   * Coupon income less financing cost of holding the bond to delivery, on
   * the future's financing curve: `clean_price` less the forward clean price.
   */
  carry: number;
  /**
   * Clean price on the bond's settlement date: its quote, or the model price
   * without one.
   */
  clean_price: number;
  /**
   * Conversion factor of the bond for the contract.
   */
  conversion_factor: number;
  /**
   * `clean_price` plus accrued interest on the settlement date.
   */
  dirty_price: number;
  /**
   * `clean_price` less futures price times `conversion_factor`.
   */
  gross_basis: number;
  /**
   * Implied repo rate: the simple annual rate, as a decimal on the
   * contract's repo day count, at which buying the bond at `dirty_price` and
   * delivering it for `invoice_price` breaks even. `None` when delivery is
   * not after the bond's settlement date.
   */
  implied_repo?: number | null;
  /**
   * Cash the seller receives for delivering the bond: futures price times
   * `conversion_factor`, plus accrued interest on the delivery date.
   */
  invoice_price: number;
  /**
   * Whether this is the cheapest bond to deliver.
   */
  is_ctd: boolean;
  /**
   * `gross_basis` less `carry`, valued on the delivery date: what delivering
   * this bond costs after financing. Zero for the cheapest bond at the
   * model futures price.
   */
  net_basis: number;
}
/**
 * Every price, yield and spread quote of a bond, solved from any one of them.
 */
export interface BondQuoteSet {
  /**
   * Par-par asset swap spread at the quoted price (decimal), as on a
   * Bloomberg ASW screen. `None` under the same rule as
   * `asw_par`, including on a plain floating-rate note, which the `asw_market`
   * metric alone would still value.
   */
  asw_market?: number | null;
  /**
   * Asset swap spread at a price of par (decimal): the coupon less the par
   * swap rate, independent of the quote. `None` unless the bond has a fixed
   * coupon and no custom cashflows, or custom cashflows with a floating
   * specification. Also `None` on an amortizing or PIK bond, which a swap
   * with a constant notional does not hedge.
   */
  asw_par?: number | null;
  /**
   * Clean price in the bond's currency, for the whole position.
   */
  clean_price_currency: number;
  /**
   * Clean price as percentage of the principal outstanding at the quote date
   * (`99.5` = 99.5%): the unpaid balance of an amortizing bond, the accreted
   * balance of a PIK bond.
   */
  clean_price_pct: number;
  /**
   * Dirty price at the quote date in the bond's currency, for the whole
   * position: clean price plus accrued interest to the quote date.
   */
  dirty_price_currency: number;
  /**
   * Discount margin (decimal). `None` unless the bond has floating coupons.
   */
  discount_margin?: number | null;
  /**
   * I-spread (decimal): the yield less the swap par rate. On a bond with
   * exercise rights the yield and horizon are the worst exit's.
   */
  i_spread?: number | null;
  /**
   * Japanese simple yield (単利, decimal). `None` unless the coupon is fixed.
   */
  japanese_simple_yield?: number | null;
  /**
   * Moosmüller yield to maturity (decimal): simple interest to the next
   * coupon, then periodic compounding.
   */
  moosmuller_ytm?: number | null;
  /**
   * Option-adjusted spread (decimal), from the bond's tree model.
   */
  oas?: number | null;
  /**
   * Street yield to maturity (decimal), compounded at the coupon frequency.
   */
  ytm?: number | null;
  /**
   * Yield to worst across every call, put and maturity exit (decimal).
   */
  ytw?: number | null;
  /**
   * Z-spread over the discount curve (decimal). On a bond with exercise
   * rights it discounts the worst exit's flows.
   */
  z_spread?: number | null;
}
/**
 * Settlement lag, ex-coupon period and ex-coupon calendar of a bond; its keys sit beside the bond's own.
 */
export interface BondSettlementConvention {
  /**
   * Whether the offset denotes the last settlement carrying the coupon. For gilts,
   * settlement goes ex on the next eligible business day after this record date.
   */
  ex_coupon_after_record?: boolean;
  /**
   * Calendar identifier for ex-coupon day counting.
   */
  ex_coupon_calendar_id?: _common.Id | null;
  /**
   * Number of ex-coupon days before coupon date.
   */
  ex_coupon_days?: number;
  /**
   * Calendar for counting the regular-way secondary-market settlement lag.
   * When omitted, settlement uses the coupon schedule's calendar.
   */
  settlement_calendar_id?: _common.Id | null;
  /**
   * Number of settlement days after trade date (e.g., 2 for T+2).
   */
  settlement_days?: number;
}
/**
 * Yield and I-spread to every call, put and maturity exit of a bond, with the worst marked.
 */
export interface BondWorkoutLadder {
  /**
   * Valuation date.
   */
  as_of: _common.DateWire;
  /**
   * Clean price every row is solved at, as percent of the principal
   * outstanding at the quote date: the quoted clean price, or for a bond with no
   * exercise rights and no quote the model price at the quote date.
   */
  clean_price_pct: number;
  /**
   * `clean_price_pct` plus accrued interest at the quote date, in the bond's
   * currency. Exits are alternatives for one price, so the rows share it.
   */
  dirty_price: _common.Money;
  /**
   * Identifier of the bond.
   */
  instrument_id: string;
  /**
   * Settlement date of the quote; every yield is timed from it.
   */
  quote_date: _common.DateWire;
  /**
   * One row per candidate exit, in date order. Adjacent call windows that share
   * a boundary date each keep a row; a put and a call on one date each keep
   * theirs. A bond with no exercise rights has one maturity row.
   */
  rows: BondWorkoutRow[];
}
/**
 * One admissible exit of a bond: a row of a [`BondWorkoutLadder`].
 */
export interface BondWorkoutRow {
  /**
   * Exit date. A maturity row carries the business-day-adjusted final payment
   * date when that is later than the contractual maturity.
   */
  date: _common.DateWire;
  /**
   * `yield_rate` less the swap par rate from the quote date, as a decimal, the
   * convention of the `i_spread` metric. The par rate runs to `date` when the
   * bond has an exit other than maturity, and to contractual maturity when it
   * has none, which differs from `date` if the final payment rolls. `None` when
   * `yield_rate` is `None`.
   */
  i_spread?: number | null;
  /**
   * Whether this is a worst issuer-controlled exit matching the `ytw` metric.
   * Every issuer-controlled exit sharing the exact minimum yield is marked;
   * none is when no exit has a yield and each pays at least the price at once.
   */
  is_worst: boolean;
  /**
   * Whether the exit is a call, a put or maturity.
   */
  kind: WorkoutExitKind;
  /**
   * Whether the redemption is a make-whole price off a reference curve.
   */
  make_whole: boolean;
  /**
   * Clean cash the exit redeems, in the bond's currency; accrued interest is
   * paid on top.
   */
  redemption_amount: _common.Money;
  /**
   * Clean redemption as percent of the principal outstanding at the exit
   * (`103.0` = 103%). A make-whole call shows its make-whole price, which can
   * exceed the contractual strike.
   */
  redemption_price_pct: number;
  /**
   * Street yield to this exit as a decimal, compounded at the coupon
   * frequency, timed from the quote date. `None` when the path has no finite
   * yield: an exit on the quote date, or same-day cash at or above the price. A
   * worst row can be `None`, where the `ytw` metric is negative infinity.
   */
  yield_rate?: number | null;
}
/**
 * Asset-backed facility borrowing base, availability and advance-rate test.
 */
export interface BorrowingBaseReport {
  /**
   * Advance-rate-weighted eligible collateral after the limits.
   */
  borrowing_base: _common.Money;
  /**
   * Eligible balance excluded by the concentration limits.
   */
  concentration_excess: _common.Money;
  /**
   * Collateral balance that meets the eligibility criteria, before
   * concentration limits.
   */
  eligible_collateral: _common.Money;
}
/**
 * Explicit loss threshold, CDR bracket, tolerance and iteration budget for structured-credit tranche break-even CDR.
 */
export interface BreakevenCdrConfig {
  /**
   * Native-currency incremental post-cut principal credit-loss threshold.
   * Breach occurs when incremental writedown is strictly greater than this
   * amount.
   */
  loss_threshold: _common.Money;
  /**
   * Upper bound of the searched annual decimal CDR interval (in `(min_cdr, 1]`).
   */
  max_cdr: number;
  /**
   * Maximum number of bisection steps permitted.
   */
  max_iterations: number;
  /**
   * Lower bound of the searched annual decimal CDR interval (in `[0, 1]`).
   */
  min_cdr: number;
  /**
   * Positive stopping width on the annual decimal CDR bracket (`hi - lo <= tolerance`).
   */
  tolerance: number;
}
/**
 * Calendar-year non-principal / principal / PV totals for one reporting year.
 */
export interface CalendarYearLadderRow {
  /**
   * Sum of amounts that are not [`CFKind::is_principal_like`] in that year,
   * in the flow's native units (interest, fees, recovery, and unknown-kind
   * flows are not mixed in: unknown labels are rejected).
   */
  non_principal: number;
  /**
   * Sum of [`CFKind::is_principal_like`] amounts in that year.
   */
  principal: number;
  /**
   * Sum of present values in that year, in the same units as `non_principal`.
   */
  pv: number;
  /**
   * Calendar year of the grouped cashflows (Gregorian, as on `Date::year`).
   */
  year: number;
}
/**
 * Option type, notional, strike, schedule and curves of a standard cap, floor, caplet or floorlet.
 */
export interface CapFloorParams {
  /**
   * Accrual day count of each period.
   */
  day_count: _common.DayCount;
  /**
   * Discount curve for payments.
   */
  discount_curve_id: _common.Id;
  /**
   * Projection curve of the underlying rate index.
   */
  forward_curve_id: _common.Id;
  /**
   * Payment frequency generating the period schedule. `None` requests one
   * period with the exact calendar-day span from start to maturity. Supply
   * the contractual tenor for accrual conventions requiring a nominal frequency.
   */
  frequency?: _common.Tenor | null;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
   * When omitted the projection curve identifier is also the contractual index.
   */
  index_id?: _common.Id | null;
  /**
   * Final payment date.
   */
  maturity: _common.DateWire;
  /**
   * Notional; its currency is the payment currency.
   */
  notional: _common.Money;
  /**
   * `cap`, `floor`, `caplet` or `floorlet`.
   */
  rate_option_type: _common.RateOptionType;
  /**
   * Accrual start of the first period.
   */
  start_date: _common.DateWire;
  /**
   * Strike as a decimal rate (0.03 = 3%).
   */
  strike: number;
  /**
   * Cap/floor volatility surface.
   */
  vol_surface_id: _common.Id;
}
/**
 * Exact `Money` reconciliation of an exported total against its pricing target.
 */
export interface CashflowReconciliation {
  /**
   * Non-negative tolerance bound applied in the reporting currency.
   */
  applied_bound: _common.Money;
  /**
   * Target price in the reporting currency.
   */
  reference: _common.Money;
  /**
   * Exact signed difference `total - reference`.
   */
  signed_residual: _common.Money;
  /**
   * Sum of attributed row and recovery PVs in the reporting currency.
   */
  total: _common.Money;
}
/**
 * Single-row enriched cashflow view.
 */
export interface CashflowRow {
  /**
   * Day-count convention that turns the accrual period into `accrual_factor`.
   */
  accrual_day_count?: _common.DayCount | null;
  /**
   * Contractual accrual-period end behind `accrual_factor`.
   */
  accrual_end?: _common.DateWire | null;
  /**
   * Accrual factor stored on the `CashFlow`.
   */
  accrual_factor: number;
  /**
   * Outstanding principal at `accrual_start`, in row currency, after any
   * principal effective on that date. This is the opening balance, not an
   * average: a draw or repayment later in the period does not change it, and
   * the coupon then differs from `accrual_notional * rate * accrual_factor`.
   * Absent without an accrual period or a tracked close covering its start.
   */
  accrual_notional?: number | null;
  /**
   * Contractual accrual-period start behind `accrual_factor`. Absent for
   * flows that carry no accrual metadata (principal, fees, exchanges).
   */
  accrual_start?: _common.DateWire | null;
  /**
   * Floating-point display of the original signed cashflow in row currency.
   */
  amount: number;
  /**
   * Producer-supplied pool balance at the start of an agency MBS period.
   */
  beginning_balance?: number | null;
  /**
   * Tracked closing principal at `principal_date` or, without a principal
   * movement, at the payment date. Absent outside the stock coverage interval.
   */
  closing_outstanding?: _common.Money | null;
  /**
   * Row currency (matters for instruments whose legs settle in several currencies).
   */
  currency: _common.Currency;
  /**
   * Payment date.
   */
  date: _common.DateWire;
  /**
   * Discount curve used for this row; absent for undiscounted rows (such as
   * variation-margin futures with no discount curve).
   */
  discount_curve_id?: _common.Id | null;
  /**
   * `df(as_of, date)`.
   * `None` for excluded rows; `Some(1.0)` for cash due on the valuation date.
   */
  discount_factor?: number | null;
  /**
   * Producer-supplied pool balance at the end of an agency MBS period.
   */
  ending_balance?: number | null;
  /**
   * FX rate (reporting currency per unit of row currency) applied to
   * `native_pv`. Absent when the row is already in the reporting currency.
   */
  fx_rate?: number | null;
  /**
   * Index rate (annualized decimal) before spread, gearing, caps and
   * floors, for floating coupons. `rate` is the all-in rate after them.
   */
  index_rate?: number | null;
  /**
   * Inflation index ratio (populated for index-linked flows).
   */
  inflation_index_ratio?: number | null;
  /**
   * `CFKind` discriminator (serde rename: `fixed`, `notional`, …).
   */
  kind: _common.CFKind;
  /**
   * Exact signed amount from the source row, before any model attribution.
   */
  native_amount: _common.Money;
  /**
   * Present value in row currency, before FX conversion and before any
   * scenario price shock. Absent when the pricer excludes this source row.
   */
  native_pv?: _common.Money | null;
  /**
   * Single Monthly Mortality for the period (populated for agency MBS).
   */
  prepayment_smm?: number | null;
  /**
   * Date on which this flow's principal change takes balance effect, which
   * may differ from the payment `date`. Absent for a row that moves no
   * principal (record CORE-CONVENTIONS-015 #6, #11).
   */
  principal_date?: _common.DateWire | null;
  /**
   * Exact signed principal change in row currency. An explicit zero
   * differs from the absence of a principal instruction.
   */
  principal_delta?: _common.Money | null;
  /**
   * Per-flow present value in the envelope reporting currency, after FX
   * conversion and any scenario price shock. Model recovery is attributed separately.
   */
  pv: number;
  /**
   * Projected / contractual rate when present (floats, real-coupon rates, etc.).
   */
  rate?: number | null;
  /**
   * Reset date when the flow is a floating-rate fixing.
   */
  reset_date?: _common.DateWire | null;
  /**
   * Contract and fixing authority behind a settled derivative payoff, if supplied.
   */
  settlement_source?: _common.SettlementSource | null;
  /**
   * Owner-supplied survival conditional on the effective valuation date.
   */
  survival_probability?: number | null;
  /**
   * Year fraction from `as_of` to `date` under the discount curve's day count.
   * `None` for excluded rows with no discount horizon.
   */
  year_fraction?: number | null;
}
/**
 * Market conventions of one CDS currency and documentation clause.
 */
export interface CdsConventionSpec {
  /**
   * The business day convention.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * The calendar used for business day adjustments.
   */
  calendar_id: string;
  /**
   * The day count convention for the premium leg.
   */
  day_count: _common.DayCount;
  /**
   * Regional schedule family represented by this registry row.
   */
  family: _common.CdsConvention;
  /**
   * The payment frequency of the premium leg.
   */
  frequency: _common.Tenor;
  /**
   * Regional registry settlement lag in business days. The standard CDS
   * model prices protection at default and settles spot cash at T+3.
   */
  settlement_days: number;
  /**
   * Stub convention used when constructing the premium schedule.
   */
  stub: _common.StubKind;
}
/**
 * Preset identity, coupon and convention of a standard CDS index series.
 */
export interface CdsIndexParams {
  /**
   * Regional ISDA convention. Bundled into the preset because each
   * well-known index has a fixed convention (CDX uses `IsdaNa`, iTraxx
   * uses `IsdaEu`).
   */
  convention: _common.CdsConvention;
  /**
   * Running fixed coupon in basis points (e.g. 100bp for CDX.NA.IG).
   */
  coupon_bp: number;
  /**
   * Index name (e.g., "CDX.NA.IG", "iTraxx Europe").
   */
  index_name: string;
  /**
   * Number of reference entities in this series, when known.
   *
   * Membership counts vary by series (e.g. iTraxx Crossover has been 75
   * names only since Series 9; CDX.NA.HY membership varies), so this is
   * part of the per-series preset rather than inferred from the name.
   * `None` for custom presets where the count is unknown — callers must
   * then attach an explicit count via `CdsIndex::with_num_constituents`.
   */
  num_constituents?: number | null;
  /**
   * Index series number (e.g., 42).
   */
  series: number;
  /**
   * Index version number within the series.
   */
  version: number;
}
/**
 * Trade terms (id, notional, side, dates, recovery, curves) of a standard-convention CDS or CDS index trade.
 */
export interface CdsTradeParams {
  /**
   * Hazard (credit) curve identifier for the protection leg.
   */
  credit_curve_id: _common.Id;
  /**
   * Discount curve identifier for both legs.
   */
  discount_curve_id: _common.Id;
  /**
   * Scheduled maturity date.
   */
  end: _common.DateWire;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Whether scheduled premium and actual upfront dated as of valuation are still due.
   */
  include_valuation_date_cashflows: boolean;
  /**
   * Contract notional; its currency is the premium and protection currency.
   */
  notional: _common.Money;
  /**
   * Assumed recovery as a decimal fraction of par in `[0, 1]` (0.40 = 40%).
   */
  recovery_rate: number;
  /**
   * Protection direction: `pay` buys protection (pays premium), `receive` sells it.
   */
  side: _common.PayReceive;
  /**
   * Premium accrual start (effective) date.
   */
  start: _common.DateWire;
}
/**
 * Attachment, detachment, notional and coupon of a CDS index tranche.
 */
export interface CdsTrancheParams {
  /**
   * Attachment in percentage points of original pool notional (0.5 for 0.5%).
   */
  attach_pct: number;
  /**
   * Explicit copula election for valuation and all risk measures.
   */
  copula: _common.TrancheCopula;
  /**
   * Running coupon in basis points
   */
  coupon_bp: number;
  /**
   * Dated loss and recovered principal on the original pool basis. An empty vector means pristine.
   */
  credit_events: _common.TrancheCreditEvent[];
  /**
   * Detachment in percentage points of original pool notional (3.0 for 3%).
   */
  detach_pct: number;
  /**
   * Index name (e.g., "CDX.NA.IG", "iTraxx Europe")
   */
  index_name: string;
  /**
   * Published version of this index series, starting at one.
   */
  index_version: number;
  /**
   * Maturity date
   */
  maturity: _common.DateWire;
  /**
   * Notional amount
   */
  notional: _common.Money;
  /**
   * Index series
   */
  series: number;
}
/**
 * Schedule, CMS terms, funding leg, notional and curves of a CMS swap built from its schedule.
 */
export interface CmsSwapScheduleParams {
  /**
   * Optional explicit CMS benchmark fixing identifier used for historical fixings.
   */
  cms_fixing_index_id?: _common.Id | null;
  /**
   * Payment and fixing frequency of both the CMS and funding schedules.
   */
  cms_frequency: _common.Tenor;
  /**
   * Additive spread on the CMS rate in basis points (10 = 10bp).
   */
  cms_spread_bp: _common.DecimalWire;
  /**
   * Reference swap tenor of the CMS rate (e.g. 10Y); month- or year-based.
   */
  cms_tenor: _common.Tenor;
  /**
   * Day count of the CMS-leg accrual fractions.
   */
  day_count: _common.DayCount;
  /**
   * Discount curve for present values.
   */
  discount_curve_id: _common.Id;
  /**
   * Forward curve projecting the reference swap's floating rates.
   */
  forward_curve_id: _common.Id;
  /**
   * Fixed or floating funding leg; its schedule is generated from the same
   * start, maturity and CMS frequency.
   */
  funding_leg: FundingLegSpec;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Rate-index convention-registry key (e.g. `USD-SOFR-OIS`) supplying the
   * calendar and reset lag; stored as the reference-swap index.
   */
  index_id: _common.Id;
  /**
   * Final payment date.
   */
  maturity: _common.DateWire;
  /**
   * Notional; its currency is the payment currency.
   */
  notional: _common.Money;
  /**
   * `pay` or `receive` the CMS leg.
   */
  side: _common.PayReceive;
  /**
   * Inclusive schedule start date.
   */
  start_date: _common.DateWire;
  /**
   * Swaption volatility surface for the CMS convexity adjustment.
   */
  vol_surface_id: _common.Id;
}
/**
 * Commodity class, symbol, unit and currency of a commodity contract; its keys sit beside the instrument's own.
 */
export interface CommodityUnderlyingParams {
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: _common.Currency;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
}
/**
 * One dated composite holdings state and its accumulated trades.
 */
export interface CompositeHistoryRow {
  /**
   * Signed primitive cashflows on `(previous_date, date]`; zero on the first row.
   */
  cashflows: _common.Money;
  /**
   * Market observation date of this close.
   */
  date: _common.DateWire;
  /**
   * Primitive path, net, and gross exposures under the held (pre-rebalance) state.
   */
  exposures: _common.CompositeExposureReport;
  /**
   * External financing transfer required at the close (`post_trade_value - pre_trade_value`).
   */
  financing_transfer: _common.Money;
  /**
   * Effective date of quantities held into this close.
   */
  held_state_effective_date: _common.DateWire;
  /**
   * New state date made effective for the next interval, when rebalanced.
   */
  next_state_effective_date?: _common.DateWire | null;
  /**
   * `pnl / capital` for one composite unit; zero on the first row.
   */
  period_return: number;
  /**
   * `Δvalue + cashflows` versus the prior interval's financed opening value;
   * zero on the first row.
   */
  pnl: _common.Money;
  /**
   * Portfolio mark immediately after close-of-period rebalance trades.
   */
  post_trade_value: _common.Money;
  /**
   * Portfolio mark immediately before close-of-period rebalance trades.
   */
  pre_trade_value: _common.Money;
  /**
   * Primitive quantity deltas emitted by a close-of-period rebalance.
   */
  rebalance_trades: CompositeTrade[];
  /**
   * Chained total-return index, initialized to `100` on the first row.
   */
  return_index: number;
  /**
   * Composite value before any close-of-period rebalance, in reporting currency.
   */
  value: _common.Money;
}
/**
 * Primitive execution delta produced by initialization or rebalance.
 */
export interface CompositeTrade {
  /**
   * Primitive instrument identifier.
   */
  instrument_id: _common.Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Signed change in primitive quantity.
   */
  quantity_delta: number;
}
/**
 * Result of resolving a new composite holdings state.
 */
export interface CompositeRebalanceResult {
  /**
   * Newly resolved, immutable, priceable composite, serialized as its
   * canonical instrument envelope.
   */
  instrument: _common.InstrumentEnvelope;
  /**
   * Net primitive execution deltas required to reach the new state.
   */
  trades: CompositeTrade[];
}
/**
 * Identifier, notional, side, fixed rate, dates, rate index and curves of a vanilla swap built from market conventions.
 */
export interface ConventionSwapParams {
  /**
   * Discount curve identifier.
   */
  discount_curve_id: _common.Id;
  /**
   * Fixed coupon rate (as a decimal, e.g. 0.03 = 3%).
   */
  fixed_rate: number;
  /**
   * Forward projection curve identifier.
   */
  forward_curve_id: _common.Id;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Rate index identifier used to resolve conventions (e.g. `"USD-SOFR"`).
   */
  index_id: _common.Id;
  /**
   * Maturity (end) date.
   */
  maturity: _common.DateWire;
  /**
   * Notional principal amount; its currency is the payment currency.
   */
  notional: _common.Money;
  /**
   * `pay` or `receive` the fixed leg.
   */
  side: _common.PayReceive;
  /**
   * Effective (start) date.
   */
  start_date: _common.DateWire;
}
/**
 * Tree price and Greeks of a convertible bond.
 */
export interface ConvertibleGreeks {
  /**
   * Delta (spot sensitivity per unit spot move)
   */
  delta: number;
  /**
   * Gamma (curvature, second derivative w.r.t. spot)
   */
  gamma: number;
  /**
   * Instrument price
   */
  price: number;
  /**
   * Rho (interest rate sensitivity per 1bp rate move)
   */
  rho: number;
  /**
   * Theta (time decay per day)
   */
  theta: number;
  /**
   * Vega (volatility sensitivity per 1% vol move)
   */
  vega: number;
}
/**
 * Explicit volatility bracket, solver tolerance, iteration limit and dirty-price residual gate for convertible implied-volatility inversion.
 */
export interface ConvertibleIvControls {
  /**
   * Explicit lower volatility bound (annual ACT/365F decimal), strictly above
   * `max_i |b_i| / sqrt(h_i)`.
   */
  lower: number;
  /**
   * Positive maximum Brent solver iterations.
   */
  max_iters: number;
  /**
   * Positive absolute dirty-price residual tolerance in native bond currency.
   */
  residual_tol: number;
  /**
   * Positive root-finder coordinate tolerance in decimal annual volatility.
   */
  solver_tol: number;
  /**
   * Explicit upper volatility bound (annual ACT/365F decimal), strictly
   * greater than `lower`.
   */
  upper: number;
}
/**
 * Price, delta, parity, conversion premium, regime and bond floor of a convertible at a ladder of share prices.
 */
export interface ConvertibleSpotLadder {
  /**
   * Valuation date.
   */
  as_of: _common.DateWire;
  /**
   * Currency of the bond, which every money field is in.
   */
  currency: _common.Currency;
  /**
   * Identifier of the bond.
   */
  instrument_id: string;
  /**
   * Share price the market holds.
   */
  market_spot: number;
  /**
   * One row per share price, in ascending order.
   */
  rows: ConvertibleSpotRow[];
}
/**
 * A convertible at one share price: a row of a [`ConvertibleSpotLadder`].
 */
export interface ConvertibleSpotRow {
  /**
   * Value of the coupons and principal with no conversion or exercise rights, the
   * `bond_floor` metric in currency. It does not depend on the share price, so every
   * row holds the same number.
   */
  bond_floor: number;
  /**
   * [`price`](Self::price) over conversion value, less one, as a decimal; the
   * `conversion_premium` metric. `null` when conversion value is not positive or the
   * ratio is not finite.
   */
  conversion_premium?: number | null;
  /**
   * Immediate conversion value of the position in currency, the `conversion_value` metric.
   */
  conversion_value: number;
  /**
   * Change in [`price`](Self::price) per unit of share price, by central difference
   * with the bond's spot bump, the `delta` metric's definition. `null` if not finite.
   */
  delta?: number | null;
  /**
   * Gain or loss, in currency, of a short of the market-spot delta in shares
   * over the same move: `-delta(market_spot) * (spot - market_spot)`. `null`
   * when the market-spot delta is.
   */
  hedge_pnl?: number | null;
  /**
   * [`delta`](Self::delta) as a share of the effective conversion ratio, the decimal
   * the regime bands read. `null` on a mandatory-variable bond, whose share count
   * moves with the stock, if the ratio is not positive, or if the delta is `null`.
   */
  hedge_ratio?: number | null;
  /**
   * [`pnl`](Self::pnl) plus [`hedge_pnl`](Self::hedge_pnl): the delta-hedged
   * position's gain or loss over the move, what gamma earns. `null` when the
   * market-spot delta is.
   */
  hedged_pnl?: number | null;
  /**
   * Whether [`spot`](Self::spot) is the share price the market holds.
   */
  is_market_spot: boolean;
  /**
   * Conversion value over notional, the `parity` metric (`1.0` is par, not one dollar).
   */
  parity: number;
  /**
   * Change in [`price`](Self::price) from the price at the market share price,
   * in currency: the convertible's gain or loss if the stock moves from
   * [`market_spot`](ConvertibleSpotLadder::market_spot) to this row's spot with
   * everything else held. Zero on the market row.
   */
  pnl: number;
  /**
   * Tree value of the whole position in [`currency`](ConvertibleSpotLadder::currency),
   * the PV of the bond priced on this share price.
   */
  price: number;
  /**
   * Regime of this row; `null` where [`hedge_ratio`](Self::hedge_ratio) is.
   */
  regime?: ConvertibleRegime | null;
  /**
   * Share price of this row, in the bond's currency.
   */
  spot: number;
}
/**
 * When one coverage test first failed over a simulation.
 */
export interface CoverageTestBreach {
  /**
   * First payment date this simulation found the test failing; a later cure
   * does not clear it. `None` when it never failed.
   */
  first_breach?: _common.DateWire | null;
  /**
   * Id of the test: `CoverageTestDiagnostic::test_id` for a test the
   * waterfall carries (`OC_<tranche>`), or `OC_<tranche>_trigger` /
   * `IC_<tranche>_trigger` for a tranche's own `oc_trigger` / `ic_trigger`.
   */
  test_id: string;
  [k: string]: unknown;
}
/**
 * One coverage test as the waterfall executor evaluated it in a period.
 */
export interface CoverageTestDiagnostic {
  /**
   * `ratio − trigger_level`; negative while the test fails. `None` when `ratio`
   * is, for the same reason.
   */
  cushion?: number | null;
  /**
   * Whether the test passed in this period.
   */
  passing: boolean;
  /**
   * Ratio the executor computed (OC: collateral ÷ notes; IC: interest ÷ due).
   * `None` when the test has no claim outstanding: the notes it covers are
   * retired (OC) or owe no interest (IC), so the denominator is zero and no
   * ratio exists. Such a test passes.
   */
  ratio?: number | null;
  /**
   * `CoverageTestSpec::id` of the test.
   */
  test_id: string;
  /**
   * Trigger level the ratio was tested against.
   */
  trigger_level: number;
  [k: string]: unknown;
}
/**
 * Prepayment, default, recovery and optional stochastic, delinquency and card models of a securitized pool; its keys sit beside the instrument's own.
 */
export interface CreditModelConfig {
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: _common.CardPortfolioSpec | null;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: _common.CorrelationStructure | null;
  /**
   * Required deterministic default model specification.
   */
  default_spec: _common.DefaultModelSpec;
  /**
   * Optional roll-rate delinquency model with servicer advancing and loan
   * modification. Asset and rep-line pools only: the default model then
   * feeds the first delinquency bucket and only the roll out of the last
   * bucket charges off. See [`DelinquencyModel`].
   */
  delinquency?: _common.DelinquencyModel | null;
  /**
   * Explicit annual mean-reversion speed `κ >= 0` for the systematic
   * stochastic factor (`0.0` = persistent single-draw factor across the
   * horizon). Required when running stochastic rate/default/recovery models
   * whose specification does not itself carry a mean-reversion speed
   * (Record 15 item 3).
   */
  factor_mean_reversion?: number | null;
  /**
   * Required deterministic prepayment model specification.
   */
  prepayment_spec: _common.PrepaymentModelSpec;
  /**
   * Required deterministic recovery model specification.
   */
  recovery_spec: _common.RecoveryModelSpec;
  /**
   * Optional stochastic default model specification.
   */
  stochastic_default_spec?: _common.StochasticDefaultSpec | null;
  /**
   * Optional stochastic prepayment model specification.
   */
  stochastic_prepay_spec?: _common.StochasticPrepaySpec | null;
  /**
   * Optional stochastic recovery model for `price_stochastic`:
   * `LogisticNormal` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at the supplied flat recovery.
   */
  stochastic_recovery_spec?: _common.RecoverySpec | null;
}
/**
 * One row currency's calendar-year non-principal, principal and native PV ladder.
 */
export interface CurrencyLadder {
  /**
   * Row currency every figure of `rows` is stated in.
   */
  currency: _common.Currency;
  /**
   * Calendar-year non-principal, principal and native PV totals, by ascending year.
   */
  rows: CalendarYearLadderRow[];
}
/**
 * Record of a diverted payment from one tier to another recipient.
 */
export interface DiversionRecord {
  /**
   * Cash diverted, in the deal currency.
   */
  amount: _common.Money;
  /**
   * Failing coverage tests that caused the diversion, for display.
   */
  reason: string;
  /**
   * `WaterfallTier::id` of the coverage-test tier that diverted the cash.
   */
  source_tier: string;
  /**
   * `Recipient::id` that received the cash, or `principal_account` when a
   * `Reinvest` test retained it as principal proceeds.
   */
  target_tranche: string;
}
/**
 * Equity-tranche return metrics: IRR, MOIC, NAV and cash-on-cash.
 */
export interface EquityMetrics {
  /**
   * Each eligible signed net cashflow as a decimal fraction of `invested`,
   * by payment date and not annualized; the fractions sum to `moic`. The
   * share is `None` when nothing is invested.
   */
  cash_on_cash: [string, number | null][];
  /**
   * ISO-4217 code of the currency the amounts are denominated in.
   */
  currency: _common.Currency;
  /**
   * Cash invested on the valuation date: current balance × purchase price.
   */
  invested: number;
  /**
   * Annualized IRR of `−invested` on the valuation date against every
   * eligible projected distribution (XIRR, ACT/365F), as a decimal; `None`
   * when no rate solves, as when nothing is invested or no distribution is
   * projected.
   */
  irr?: number | null;
  /**
   * Multiple on invested capital: total signed net distributions ÷
   * `invested`, interest and principal together. `None` when nothing is
   * invested; a class that receives nothing on a positive investment has a
   * true `0.0`.
   */
  moic?: number | null;
  /**
   * Present value at the valuation date of eligible distributions on the
   * deal's discount curve, in the tranche's native currency.
   */
  nav: _common.Money;
  /**
   * Present value at the valuation date of eligible distributions on the
   * deal's discount curve, as a percent of the equity's current balance
   * (`62.5` = 62.5%); `None` when current balance is not positive.
   */
  nav_pct?: number | null;
  /**
   * Identifier of the selected residual/equity tranche.
   */
  tranche_id: string;
}
/**
 * The display units of an equity tranche's invested amount, IRR, MOIC, NAV and cash-on-cash.
 */
export interface EquityMetricsFieldUnits {
  /**
   * Unit of each `EquityMetrics::cash_on_cash` value.
   */
  cash_on_cash: MetricFieldUnit;
  /**
   * Unit of `EquityMetrics::invested`.
   */
  invested: MetricFieldUnit;
  /**
   * Unit of `EquityMetrics::irr`.
   */
  irr: MetricFieldUnit;
  /**
   * Unit of `EquityMetrics::moic`.
   */
  moic: MetricFieldUnit;
  /**
   * Unit of `EquityMetrics::nav`.
   */
  nav: MetricFieldUnit;
  /**
   * Unit of `EquityMetrics::nav_pct`.
   */
  nav_pct: MetricFieldUnit;
  /**
   * Unit of the `purchase_price_pct` argument of `StructuredCredit::equity_metrics`,
   * and what omitting it means.
   */
  purchase_price: MetricFieldUnit;
}
/**
 * The display unit of one scalar field of a result struct.
 */
export interface MetricFieldUnit {
  /**
   * Wire name of the field.
   */
  field: string;
  /**
   * Unit text as the field documents it, such as `USD per bp` or `years`.
   */
  label: string;
  /**
   * Canonical Rust field the unit is documented on.
   */
  source: string;
}
/**
 * Identifier, ticker, strike, expiry, quantity, currency, call/put and discount curve of a cash-settled European equity option.
 */
export interface EquityOptionParams {
  /**
   * Currency of the strike, premium and present value.
   */
  currency: _common.Currency;
  /**
   * Exact identifier of the discount curve in `currency`. No curve id is
   * inferred from the currency code.
   */
  discount_curve_id: _common.Id;
  /**
   * Option expiry date.
   */
  expiry: _common.DateWire;
  /**
   * Trade identifier stored on the option and used in results and serialization.
   */
  id: _common.Id;
  /**
   * `call` (pays on the underlying finishing above the strike) or `put`.
   */
  option_type: _common.OptionType;
  /**
   * Number of underlying units; PV scales linearly with it.
   */
  quantity: number;
  /**
   * Option strike in `currency` per underlying unit.
   */
  strike: number;
  /**
   * Underlying equity ticker; the spot id is `{ticker}-SPOT` and the
   * volatility surface id is `{ticker}-VOL`.
   */
  ticker: string;
}
/**
 * Projected cashflows of an asset-backed facility and its residual.
 */
export interface FacilityProjection {
  /**
   * Commitment fee accrued on `commitment − opening facility balance` per
   * accrual period while the line revolves, paid on the period's payment
   * date.
   */
  commitment_fees: [_common.DateWire, _common.Money][];
  /**
   * Per-period deal record of the synthetic deal.
   */
  diagnostics: SimulationDiagnostics;
  /**
   * Lender draws applied (scheduled draws and re-advances) per payment
   * date: cash the lender advances, an outflow in the lender's IRR.
   */
  draws?: [_common.DateWire, _common.Money][];
  /**
   * Interest and principal paid to the facility note.
   */
  facility: TrancheCashflows;
  /**
   * Cash paid to the residual class.
   */
  residual: TrancheCashflows;
}
/**
 * Deal-level accounting produced alongside the tranche cashflows.
 */
export interface SimulationDiagnostics {
  /**
   * Collateral draws funded from principal collections over the simulation.
   */
  draws_from_principal: _common.Money;
  /**
   * Collateral draws funded from the reserve account over the simulation.
   */
  draws_from_reserve: _common.Money;
  /**
   * Payment date on which an early-amortization event (or a coverage-test
   * acceleration) ended the revolving period, when one fired or was restored
   * from seasoned deal state.
   */
  early_amortization_date?: _common.DateWire | null;
  /**
   * Reason recorded when early amortization fired or was restored from
   * seasoned deal state (Record 13 item 5).
   */
  early_amortization_reason?: string | null;
  /**
   * First failure of each coverage test, one entry per test sorted by
   * `test_id`. Covers every test the waterfall carries (each also on
   * `periods[i].coverage_tests`) and every tranche `oc_trigger` /
   * `ic_trigger`, whatever its consequence (only a breached `DivertCashFlow`
   * trigger is on `coverage_tests`, for the periods it is in breach). A deal
   * with no coverage test has no entries, and a test the waterfall carries is
   * listed only if a period evaluated it, so a settlement with no waterfall run
   * lists none of those.
   */
  first_breaches: CoverageTestBreach[];
  /**
   * Per-period deal accounting, in payment order. A deal with no payment
   * period left that still settles cash (a fully defaulted pool with
   * recoveries pending, or a funded reserve) has one record, holding that
   * settlement in `non_waterfall_payments`.
   */
  periods?: PeriodDiagnostics[];
  /**
   * Reserve-account balance at the end of each simulated period.
   */
  reserve_balance_path: [_common.DateWire, _common.Money][];
  /**
   * Reserve interest earned each period, before routing to its destination.
   */
  reserve_interest_paid: [_common.DateWire, _common.Money][];
  /**
   * Revolver repayments diverted to replenish the reserve over the simulation.
   */
  reserve_replenished: _common.Money;
  /**
   * Lender draws applied to notes, as `(tranche id, payment date, amount)`.
   */
  tranche_draws?: [string, _common.DateWire, _common.Money][];
  /**
   * Collateral draws that could not be funded over the simulation.
   */
  unfunded_draws: _common.Money;
  [k: string]: unknown;
}
/**
 * Deal accounting for one payment period, recorded after the waterfall.
 *
 * Balances are end-of-period; collections, defaults, recoveries and fees are
 * the period's amounts; composition statistics are balance-weighted over the
 * performing pool at period end.
 */
export interface PeriodDiagnostics {
  /**
   * Every coverage test the executor evaluated this period.
   */
  coverage_tests: CoverageTestDiagnostic[];
  /**
   * Every tranche's credit enhancement on this period's end-of-period
   * balances, in `TrancheStructure` order. The step-down trigger
   * `MinCreditEnhancement` reads the senior tranche's value from the same
   * function on the next payment date, before that date's principal is paid,
   * so with no losses or draws in between it tests this period's number.
   */
  credit_enhancement: TrancheCreditEnhancement[];
  /**
   * Par that defaulted (charged off) this period.
   */
  defaults: _common.Money;
  /**
   * Delinquent collateral balance at period end (delinquency model).
   */
  delinquent_balance: _common.Money;
  /**
   * Excess spread realized this period, annualized, as a decimal of the
   * opening pool balance (`0.02` is 2% a year): `(I − D − F − L) ÷ P × 12 ÷ m`.
   * `I` is `interest_collections`, `D` the debt coupons due this period, `F`
   * the service-provider and manager fees paid through the waterfall (not
   * special-servicing fees, already out of `I`), `L` the period's defaults less
   * pool recoveries, floored at zero, `P` the pool balance before this period's
   * flows and `m` the months in the period. The early-amortization excess-spread
   * test reads this number. Zero when `P` is zero and on a settlement record,
   * where no waterfall ran.
   */
  excess_spread: number;
  /**
   * Fees paid through the waterfall this period.
   */
  fees_paid: _common.Money;
  /**
   * Controlled-accumulation funding account at period end.
   */
  funding_account: _common.Money;
  /**
   * Interest collected from the pool (including servicer advances).
   */
  interest_collections: _common.Money;
  /**
   * Cash paid to tranches outside the waterfall: reserve interest routed to
   * a tranche, and, on the deal's last period, its redemption and terminal
   * releases. Together with `waterfall.payment_records` this is every
   * tranche's cash: per tranche and date, the two sum to the tranche's
   * `cashflows`, and to its `interest_flows` plus `principal_flows`.
   */
  non_waterfall_payments: NonWaterfallPayment[];
  /**
   * NPL workout carry costs deducted from gross proceeds (Record 05 item 5).
   */
  npl_carry_costs?: _common.Money | null;
  /**
   * Gross NPL liquidation proceeds before carry costs (Record 05 item 5).
   */
  npl_gross_proceeds?: _common.Money | null;
  /**
   * Net NPL principal shortfall (`liquidated - net_recovery`, Record 05 item 5).
   */
  npl_net_shortfall?: _common.Money | null;
  /**
   * Payment date of the period.
   */
  payment_date: _common.DateWire;
  /**
   * Collateral balance at period end.
   */
  pool_balance: _common.Money;
  /**
   * `pool_balance` divided by the original (cut-off) pool balance
   * (`AssetPool::original_balance_or_reconstructed`).
   */
  pool_factor: number;
  /**
   * Scheduled and prepaid principal collected from the pool.
   */
  principal_collections: _common.Money;
  /**
   * Recovery cash released to the waterfall this period.
   */
  recoveries: _common.Money;
  /**
   * Principal recycled into replacement collateral this period.
   */
  reinvested_par: _common.Money;
  /**
   * Reserve account balance at period end.
   */
  reserve_balance: _common.Money;
  /**
   * Servicer advances of missed principal and interest outstanding at
   * period end (not yet repaid by cures or liquidations). Advances exist
   * only under `credit_model.delinquency` with
   * `AdvancingPolicy::PrincipalAndInterest`; without a delinquency model
   * no payment is missed, so this is zero. A CMBS appraisal reduction
   * (`SpecialServicingSpec`) cuts the interest collected, it does not
   * create advances.
   */
  servicer_advances_outstanding: _common.Money;
  /**
   * Excess-spread account balance at period end.
   */
  spread_account: _common.Money;
  /**
   * Unpaid non-recoverable servicer advance residual kept separate from
   * borrower arrears and reimbursable advance claims (Record 04 item 5).
   */
  unpaid_advance_residual?: _common.Money | null;
  /**
   * Weighted-average coupon (annual decimal) of the performing fixed-rate
   * collateral at period end: the same population as `AssetPool::wac`. `None`
   * when no performing fixed-rate balance remains.
   */
  wac?: number | null;
  /**
   * Dimensionless WARF on positive performing balances. Unavailable without
   * positive performing par and a selected table covering all those ratings.
   */
  warf?: number | null;
  /**
   * How this period's waterfall ran: who was paid, how much, and what was
   * left. Its recipient-keyed totals are not serialized; `payment_records`
   * carries the same cash.
   */
  waterfall: WaterfallDistribution;
  /**
   * Balance-weighted spread of the performing floating-rate collateral (basis
   * points). `None` when no performing floating-rate balance remains.
   */
  weighted_avg_spread_bp?: number | null;
  [k: string]: unknown;
}
/**
 * One tranche's credit enhancement at a period's end.
 */
export interface TrancheCreditEnhancement {
  /**
   * Share of the collateral beneath this tranche, as a decimal (`0.30` is
   * 30%): `(C − N) ÷ C`, where `C` is the collateral balance plus the
   * controlled-accumulation funding account and `N` the balances of this
   * tranche and every tranche paid ahead of it (`payment_priority` at or
   * below its own). Deferred interest is not in `N`. Negative when the notes
   * exceed the collateral, and zero when there is no collateral. Pari-passu
   * classes rank by `payment_priority`, so each is enhanced only by those
   * ranked after it; an equity class's value is the collateral left above
   * the whole structure.
   */
  credit_enhancement: number;
  /**
   * Id of the tranche (`Tranche::id`).
   */
  tranche_id: string;
  [k: string]: unknown;
}
/**
 * Cash paid to one tranche outside the waterfall.
 */
export interface NonWaterfallPayment {
  /**
   * Manager incentive fee withheld from the cash before it reached an
   * equity class; zero otherwise. Already counted in the period's
   * `fees_paid`, and not part of what the tranche received.
   */
  incentive_fee: _common.Money;
  /**
   * Part booked to the tranche's interest flows.
   */
  interest: _common.Money;
  /**
   * Date the tranche received the cash. A recovery settling after the last
   * period carries its own later date here.
   */
  payment_date: _common.DateWire;
  /**
   * Part booked to the tranche's principal flows, net of `incentive_fee`.
   */
  principal: _common.Money;
  /**
   * Where the cash came from.
   */
  source: NonWaterfallSource;
  /**
   * Id of the tranche paid (`Tranche::id`), equity classes included.
   */
  tranche_id: string;
  [k: string]: unknown;
}
/**
 * Result of waterfall distribution
 */
export interface WaterfallDistribution {
  /**
   * Coverage test results as `(test id, ratio, passed)`. The ratio is
   * `None` when the test has no claim outstanding (a zero denominator);
   * such a test passes.
   */
  coverage_tests: [string, number | null, boolean][];
  /**
   * Detailed diverted payment records.
   */
  diverted_amounts?: DiversionRecord[];
  /**
   * Total diverted cash
   */
  diverted_cash: _common.Money;
  /**
   * Whether any diversions occurred
   */
  had_diversions: boolean;
  /**
   * Payment date
   */
  payment_date: _common.DateWire;
  /**
   * Detailed payment records
   */
  payment_records: PaymentRecord[];
  /**
   * Principal proceeds spent on fee or interest tiers whose
   * [`FundingSource`] is `InterestThenPrincipal`. Already netted out of
   * `remaining_principal`; reported so the principal account's use is
   * visible.
   */
  principal_used_for_interest: _common.Money;
  /**
   * Recovery proceeds included in this period's available cash.
   * Tracked separately from principal collections for trustee report reconciliation.
   */
  recovery_proceeds?: _common.Money;
  /**
   * Remaining undistributed cash
   */
  remaining_cash: _common.Money;
  /**
   * Undistributed interest retained for subsequent interest-waterfall periods.
   */
  remaining_interest: _common.Money;
  /**
   * Undistributed principal retained for reinvestment or debt repayment.
   */
  remaining_principal: _common.Money;
  /**
   * Tier-level allocations
   */
  tier_allocations: [string, _common.Money][];
  /**
   * Total available cash at start
   */
  total_available: _common.Money;
}
/**
 * One recipient's payment as the waterfall executor made it.
 */
export interface PaymentRecord {
  /**
   * Whether a failing coverage test diverted this payment here.
   */
  diverted: boolean;
  /**
   * Whether this payment is capital: it retires the tranche's balance and
   * books to its principal flows rather than its interest flows.
   */
  is_principal: boolean;
  /**
   * Cash actually paid, in the deal currency.
   */
  paid_amount: _common.Money;
  /**
   * `WaterfallTier::priority` of that tier (lower runs first).
   */
  priority: number;
  /**
   * Who was paid. An equity class is paid as `RecipientType::Equity`, every
   * other class as `RecipientType::Tranche` with its id.
   */
  recipient: _common.RecipientType;
  /**
   * `Recipient::id` within the tier.
   */
  recipient_id: string;
  /**
   * Amount the recipient's calculation asked for, in the deal currency.
   */
  requested_amount: _common.Money;
  /**
   * `requested_amount` less `paid_amount`.
   */
  shortfall: _common.Money;
  /**
   * `WaterfallTier::id` of the tier that made the payment.
   */
  tier_id: string;
}
/**
 * Result containing tranche-specific cashflows and metadata.
 */
export interface TrancheCashflows {
  /**
   * Contractual coupon periods with balances before projected principal events.
   */
  accrual_periods: TrancheAccrualPeriod[];
  /**
   * Cashflow schedule for this tranche (simple dated flows).
   */
  cashflows: [_common.DateWire, _common.Money][];
  /**
   * Interest DEFERRED to future periods on a non-PIK tranche.
   *
   * Non-PIK shortfalls used to be recorded in `pik_flows`. PIK means
   * the unpaid interest is CAPITALIZED into the tranche balance and accrues
   * thereafter; a non-PIK deferral is a separate senior claim that does not
   * touch notional. Conflating them misleads any consumer reading
   * `total_pik` as capitalized balance — the two have different effects on
   * notional, on later interest due, and on OC denominators.
   */
  deferred_flows?: [_common.DateWire, _common.Money][];
  /**
   * Detailed cashflows with proper classification using CFKind.
   */
  detailed_flows: _common.CashFlow[];
  /**
   * Final tranche balance after all payments.
   */
  final_balance: _common.Money;
  /**
   * Interest cashflows (component of total).
   */
  interest_flows: [_common.DateWire, _common.Money][];
  /**
   * PIK capitalization flows.
   */
  pik_flows: [_common.DateWire, _common.Money][];
  /**
   * Principal cashflows (component of total).
   */
  principal_flows: [_common.DateWire, _common.Money][];
  /**
   * Total interest deferred on a non-PIK tranche.
   */
  total_deferred: _common.Money;
  /**
   * Total interest received.
   */
  total_interest: _common.Money;
  /**
   * Total PIK capitalized.
   */
  total_pik: _common.Money;
  /**
   * Total principal received.
   */
  total_principal: _common.Money;
  /**
   * Total write-down (loss allocation).
   */
  total_writedown: _common.Money;
  /**
   * Tranche identifier.
   */
  tranche_id: string;
  /**
   * Write-down flows (loss allocation reducing tranche balance).
   */
  writedown_flows: [_common.DateWire, _common.Money][];
}
/**
 * Contractual coupon accrual retained independently of paid or deferred cash.
 */
export interface TrancheAccrualPeriod {
  /**
   * Annual decimal coupon after any contractual available-funds cap.
   */
  coupon_rate: number;
  /**
   * Contractual convention used to accrue this note's coupon.
   */
  day_count: _common.DayCount;
  /**
   * Unadjusted exclusive contractual accrual boundary.
   */
  end: _common.DateWire;
  /**
   * Outstanding note balance at the start of the period, in note currency.
   */
  opening_balance: _common.Money;
  /**
   * Adjusted date on which the coupon is payable.
   */
  payment_date: _common.DateWire;
  /**
   * Unadjusted inclusive contractual accrual boundary.
   */
  start: _common.DateWire;
}
/**
 * Identifier, notional, index, spread, dates, frequency, day count and curve of a floating-rate note.
 */
export interface FloatingBondParams {
  /**
   * Accrual day count of the floating coupons, e.g. `act_360`.
   */
  day_count: _common.DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: _common.Id;
  /**
   * Forward (projection) curve and rate index of the coupon: a term index
   * such as `USD-SOFR-3M`, or an overnight index such as `USD-SOFR`. A
   * registered overnight index accrues daily with the registry's method, day
   * count and fixing calendar (compounded in arrears, no lookback).
   */
  forward_curve_id: _common.Id;
  /**
   * Coupon payment and reset frequency, e.g. `3M`.
   */
  frequency: _common.Tenor;
  /**
   * Unique identifier for the bond.
   */
  id: _common.Id;
  /**
   * Issue date: start of the first coupon period.
   */
  issue_date: _common.DateWire;
  /**
   * Maturity date: end of the last coupon period and redemption date.
   */
  maturity: _common.DateWire;
  /**
   * Principal amount; its currency is the coupon and redemption currency.
   */
  notional: _common.Money;
  /**
   * Quote compounding of the z-spread, stated independently of
   * `frequency` (O6); the regional convention does not supply it.
   */
  quote_compounding: _common.Compounding;
  /**
   * Exact spread over the index in basis points (200 = 2%).
   */
  spread_bp: _common.DecimalWire;
}
/**
 * Trade-date, tenor and spot-roll inputs of an FX forward built from its trade date.
 */
export interface FxForwardTradeDateParams {
  /**
   * Base-currency holiday calendar id (may itself be a composite such as
   * `"target2+usny"` when the convention needs a USD gate).
   */
  base_calendar_id: string;
  /**
   * Base (foreign) currency: the numerator of the quote and the notional currency.
   */
  base_currency: _common.Currency;
  /**
   * Business-day convention rolling the maturity once on the joint
   * calendar.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Booked contract forward rate (quote per base, strictly positive finite).
   */
  contract_rate: number;
  /**
   * Quote-currency (domestic) discount curve identifier.
   */
  domestic_discount_curve_id: _common.Id;
  /**
   * Base-currency (foreign) discount curve identifier.
   */
  foreign_discount_curve_id: _common.Id;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Notional in `base_currency`.
   */
  notional: _common.Money;
  /**
   * Holder position direction (`long` receives base / pays quote; `short` pays base / receives quote).
   */
  position?: _common.Position;
  /**
   * Keep a business month-end spot on the business month-end of the
   * maturity month; month and year tenors only.
   */
  preserve_business_eom: boolean;
  /**
   * Quote-currency holiday calendar id.
   */
  quote_calendar_id: string;
  /**
   * Quote (domestic) currency: the denominator of the quote and the PV currency.
   */
  quote_currency: _common.Currency;
  /**
   * Spot lag: business days from trade date to spot on the joint
   * base/quote calendar. Stated by the trade's convention; no pair table
   * supplies it.
   */
  settlement_days: number;
  /**
   * Calendar tenor from spot to maturity, e.g. `3M`.
   */
  tenor: _common.Tenor;
  /**
   * Trade date from which the spot date is rolled.
   */
  trade_date: _common.DateWire;
}
/**
 * Pair, strike, expiry, notional, volatility surface, call/put and delta convention of a European FX option.
 */
export interface FxOptionParams {
  /**
   * Base (foreign) currency: the notional currency.
   */
  base_currency: _common.Currency;
  /**
   * Booked payoff and settlement profile.
   */
  delivery: _common.FxOptionDelivery;
  /**
   * Premium-currency convention: the base or quote currency the premium is paid in.
   */
  delta_convention: _common.FxDeltaConvention;
  /**
   * Exact identifier of the quote-currency (domestic) discount curve.
   */
  domestic_discount_curve_id: _common.Id;
  /**
   * Date anchoring expiry and the option volatility clock.
   */
  expiry: _common.DateWire;
  /**
   * Exact identifier of the base-currency (foreign) discount curve.
   */
  foreign_discount_curve_id: _common.Id;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Notional in `base_currency`.
   */
  notional: _common.Money;
  /**
   * `call` or `put` on the base currency.
   */
  option_type: _common.OptionType;
  /**
   * Quote (domestic) currency: the strike and PV currency.
   */
  quote_currency: _common.Currency;
  /**
   * Selected spot quote's fixed value-date basis.
   */
  spot_basis: _common.FxSpotBasis;
  /**
   * Strike exchange rate, quote currency per unit of base currency.
   */
  strike: number;
  /**
   * FX volatility surface identifier.
   */
  vol_surface_id: _common.Id;
}
/**
 * Trade-date, far tenor and spot-roll inputs of an FX swap built from its trade date.
 */
export interface FxSwapTradeDateParams {
  /**
   * Base-currency holiday calendar id (may itself be a composite).
   */
  base_calendar_id: string;
  /**
   * Base (foreign) currency: the numerator of the quote and the notional currency.
   */
  base_currency: _common.Currency;
  /**
   * Business-day convention rolling the far date once on the joint calendar.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Quote-currency (domestic) discount curve identifier.
   */
  domestic_discount_curve_id: _common.Id;
  /**
   * Booked far leg FX rate (quote per base, strictly positive finite).
   */
  far_rate: number;
  /**
   * Calendar tenor from the near date to the far date, e.g. `6M`.
   */
  far_tenor: _common.Tenor;
  /**
   * Base-currency (foreign) discount curve identifier.
   */
  foreign_discount_curve_id: _common.Id;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Booked near leg FX rate (quote per base, strictly positive finite).
   */
  near_rate: number;
  /**
   * Notional in `base_currency`, exchanged on both legs.
   */
  notional: _common.Money;
  /**
   * Holder position direction (`long` receives base on near / pays base on far).
   */
  position?: _common.Position;
  /**
   * Keep a business month-end near date on the business month-end of the
   * far month; month and year tenors only.
   */
  preserve_business_eom: boolean;
  /**
   * Quote-currency holiday calendar id.
   */
  quote_calendar_id: string;
  /**
   * Quote (domestic) currency: the denominator of the quote.
   */
  quote_currency: _common.Currency;
  /**
   * Spot lag: business days from trade date to the near date on the joint
   * base/quote calendar, stated by the trade's convention.
   */
  settlement_days: number;
  /**
   * Trade date from which the near (spot) date is rolled.
   */
  trade_date: _common.DateWire;
}
/**
 * Explicit additive hazard-shift bracket, solver tolerance, iteration limit and dirty-price residual gate for convertible implied hazard spread.
 */
export interface HazardSpreadControls {
  /**
   * Lower bound of the signed annual intensity shift (decimal, on the hazard
   * curve's native clock). Must keep all shifted intensities non-negative.
   */
  lower_shift: number;
  /**
   * Maximum Brent solver iterations.
   */
  max_iters: number;
  /**
   * Positive dirty-price residual tolerance in native bond currency.
   */
  residual_tol: number;
  /**
   * Positive root-finder coordinate tolerance in decimal annual intensity.
   */
  solver_tol: number;
  /**
   * Upper bound of the signed annual intensity shift (decimal, on the hazard
   * curve's native clock). Must exceed `lower_shift`.
   */
  upper_shift: number;
}
/**
 * Market conventions of one inflation-swap market.
 */
export interface InflationSwapConventions {
  /**
   * Business day convention.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Calendar for payment/fixing.
   */
  calendar_id: string;
  /**
   * Day count for the fixed leg.
   */
  day_count: _common.DayCount;
  /**
   * Inflation lag (observation lag) in months/period.
   */
  inflation_lag: _common.Tenor;
  /**
   * Monthly reference CPI rule: interpolated daily for USD, monthly step for EUR/UK.
   */
  interpolation: _common.SeriesInterpolation;
  /**
   * Settlement lag in business days.
   */
  settlement_days: number;
}
/**
 * Native cashflow rows, reporting-currency PV and reconciliation status.
 */
export interface InstrumentCashflowEnvelope {
  /**
   * Exact `Money` reconciliation of the scenario-adjusted decomposition against
   * the scenario-adjusted price.
   */
  adjusted_reconciliation?: CashflowReconciliation | null;
  /**
   * Valuation date.
   */
  as_of: _common.DateWire;
  /**
   * Hazard curve ID (`credit_curve_id`) used (omitted for `discounting` model).
   */
  credit_curve_id?: _common.Id | null;
  /**
   * Reporting currency used for row PVs and `total_pv`.
   */
  currency: _common.Currency;
  /**
   * Primary discount curve assigned to a native leg in the reporting currency.
   * Absent when both legs settle in other currencies. Each row names its actual curve.
   */
  discount_curve_id?: _common.Id | null;
  /**
   * Per-row enriched cashflows.
   */
  flows: CashflowRow[];
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Model key used (`"discounting"` or `"hazard_rate"`).
   */
  model: string;
  /**
   * Owner-declared pre-event principal, opening date and inclusive
   * coverage for a tracked schedule. Absent for untracked native events.
   */
  opening?: _common.Opening | null;
  /**
   * `true` when both unadjusted and adjusted totals agree with canonical
   * pricing. The exporter and restore validator reject non-reconciling envelopes.
   */
  reconciles_with_base_value: boolean;
  /**
   * Separately attributed default-time recovery, excluded from contractual cash.
   */
  recovery?: RecoveryContribution[];
  /**
   * Recovery fraction declared by the credit valuation owner, when applicable.
   */
  recovery_rate?: number | null;
  /**
   * Scenario price shock applied to every row `pv` and to `total_pv`, as a
   * decimal (`-0.10` = multiplied by 0.90). Absent when rows are unshocked.
   */
  scenario_price_shock_decimal?: number | null;
  /**
   * Total reporting-currency PV of promised cash and model recovery.
   */
  total_pv: number;
  /**
   * Exact `Money` reconciliation of the unadjusted decomposition against the
   * unshocked base price before applying any scenario multiplier.
   */
  unadjusted_reconciliation?: CashflowReconciliation | null;
}
/**
 * A model recovery PV attributed to defaults in the interval ending on `date`.
 */
export interface RecoveryContribution {
  /**
   * Last day of the default interval, independent of contractual settlements.
   */
  date: _common.DateWire;
  /**
   * Model PV at valuation in the recoverable claim's own currency, before scenario shocks.
   */
  native_pv: _common.Money;
  /**
   * Scenario-adjusted PV in the envelope reporting currency.
   */
  pv: number;
}
/**
 * Contract conventions of one interest-rate future.
 */
export interface IrFutureConventions {
  /**
   * Calendar for business day adjustments.
   */
  calendar_id: string;
  /**
   * Exchange-defined averaging or fixing method for final settlement.
   */
  compounding: _common.FloatingLegCompounding;
  /**
   * Optional convexity adjustment in rate terms.
   */
  convexity_adjustment?: number | null;
  /**
   * Number of delivery months for the underlying rate period.
   */
  delivery_months: number;
  /**
   * Face value of the contract.
   */
  face_value: number;
  /**
   * Underlying rate index identifier.
   */
  index_id: _common.Id;
  /**
   * Rule used to derive the rate reference period from the quoted expiry.
   */
  reference_period: IrFutureReferencePeriod;
  /**
   * Business-day lag from expiry to period start for forward-starting contracts.
   *
   * This must be zero for in-arrears reference-period rules.
   */
  settlement_days: number;
  /**
   * Tick size in price points.
   */
  tick_size: number;
  /**
   * Tick value in currency units.
   */
  tick_value: number;
}
/**
 * Listed-product catalog coverage for one exchange product.
 */
export interface ListedProductCoverage {
  /**
   * Asset class of the listed product family.
   */
  asset_class: ListedAssetClass;
  /**
   * Exchange venue.
   */
  exchange: ListedExchange;
  /**
   * Exchange features exercised by this mapping.
   */
  features: string[];
  /**
   * Canonical valuation type selected by the library.
   */
  instrument_type: _common.InstrumentType;
  /**
   * Human-readable exchange product family.
   */
  name: string;
  /**
   * Future, option on future, or direct option.
   */
  product_kind: ListedProductKind;
  /**
   * Residual feature not included in the canonical valuation, if any.
   */
  residual_gap?: string | null;
  /**
   * Current official exchange page used to verify the family.
   */
  source_url: string;
  /**
   * Native, composed, or partial coverage.
   */
  status: ListedCoverageStatus;
  /**
   * Exchange root symbols, comma-separated where one row covers a close family.
   */
  symbols: string;
}
/**
 * Historical market scenarios for historical VaR and expected shortfall.
 */
export interface MarketHistory {
  /**
   * Base date (current market state reference point)
   */
  base_date: _common.DateWire;
  /**
   * Historical scenarios (one per day in lookback window)
   * Ordered chronologically from oldest to newest
   */
  scenarios: MarketScenario[];
}
/**
 * Collection of all risk factor shifts for a single historical date.
 *
 * Represents a complete market scenario that can be applied to revalue
 * a portfolio. Each scenario contains shifts for all relevant risk factors.
 */
export interface MarketScenario {
  /**
   * Historical date this scenario represents
   */
  date: _common.DateWire;
  /**
   * Optional unique identifier for this scenario within a `MarketHistory`.
   */
  id?: string | null;
  /**
   * Optional observation interval end date (must be paired with `interval_start` and satisfy `<= date` and `<= as_of`).
   */
  interval_end?: _common.DateWire | null;
  /**
   * Optional observation interval start date (must be paired with `interval_end`).
   */
  interval_start?: _common.DateWire | null;
  /**
   * Optional valuation/publication phase label for the observed movement.
   */
  phase?: string | null;
  /**
   * Optional provenance label describing the source of the observed movement.
   */
  provenance?: string | null;
  /**
   * All risk factor shifts on this date (relative to base date)
   */
  shifts: RiskFactorShift[];
  /**
   * Required treatments for unshifted calibrated hazards whose discount dependencies move.
   */
  unshifted_hazard_policies?: {
    [k: string]: UnshiftedHazardPolicy;
  };
}
/**
 * Historical shift for a single risk factor on a single date.
 *
 * Represents the change in a market variable from its base value.
 * For example, a +15bp shift in 5Y USD rates.
 */
export interface RiskFactorShift {
  /**
   * Risk factor being shifted
   */
  factor: RiskFactorType;
  /**
   * Absolute change in the factor
   * - For rates/spreads: change in basis points as decimal (e.g., 0.0015 = 15bp)
   * - For equity/FX spot: relative change (e.g., -0.025 = -2.5%)
   * - For volatility: absolute vol change (e.g., 0.02 = +2 vol points)
   */
  shift: number;
}
/**
 * Explicit bracket, coordinate tolerance, iteration limit and repricing residual gate for MBS OAS and frozen-strip Z-spread root finding.
 */
export interface McOasSolverControls {
  /**
   * Strictly ordered finite spread search bracket `(lower, upper)` in annual
   * decimal units. Must bracket zero (`PV(lower) >= target >= PV(upper)`);
   * no hidden bracket widening is performed.
   *
   * @minItems 2
   * @maxItems 2
   */
  bracket: [number, number];
  /**
   * Positive maximum Brent iteration limit.
   */
  max_iterations: number;
  /**
   * Positive finite absolute settlement-currency repricing residual tolerance.
   */
  price_residual_tolerance: number;
  /**
   * Positive finite Brent coordinate tolerance in annual decimal spread units.
   */
  spread_tolerance: number;
}
/**
 * Merton Monte Carlo price of a PIK or toggle bond with path statistics.
 */
export interface MertonMcResult {
  /**
   * Average PIK fraction across all coupon dates and paths.
   */
  average_pik_fraction: number;
  /**
   * Requested physical-path diagnostics. PVs are dirty amounts in bond currency.
   */
  capture?: _common.PricingCapture | null;
  /**
   * Clean price as percentage of par when a qualified same-day
   * settlement quote bridge applies (`settlement_date == as_of`), or
   * `None` when valuing a holder claim without a qualified settlement
   * clean/accrued bridge (VALUATIONS-BONDS-08 §8).
   */
  clean_price_pct?: number | null;
  /**
   * Dirty price as percentage of par: the mean simulated present value at
   * the valuation date, including the full next coupon.
   */
  dirty_price_pct: number;
  /**
   * Effective spread in basis points against the same no-default payments,
   * in the bond's `quote_compounding`.
   * Null when the benchmark is unavailable.
   */
  effective_spread_bp?: number | null;
  /**
   * Signed relative PV shortfall, `1 - mean(PV) / benchmark_PV`, as a
   * decimal fraction. Null without a positive no-default benchmark PV.
   */
  expected_loss?: number | null;
  /**
   * Mean signed loss `(benchmark_PV - PV) / initial_face` over the worst
   * 5% of physical legs by exact mass. A decimal fraction, negative for
   * gains and null without a positive no-default benchmark PV.
   */
  expected_shortfall_95?: number | null;
  /**
   * Number of independent estimators used (antithetic pairs count once).
   */
  num_paths: number;
  /**
   * Number of physical trajectories, including a reflected leg for each antithetic pair.
   */
  num_simulated_paths: number;
  /**
   * Physical-leg PV sample standard deviation (L−1) divided by initial face.
   */
  path_pv_dispersion_fraction: number;
  /**
   * Path-level statistics.
   */
  path_statistics: PathStatistics;
  /**
   * Standard error of the dirty price estimate (percentage of par).
   */
  standard_error: number;
}
/**
 * Path-level statistics from the Monte Carlo simulation.
 */
export interface PathStatistics {
  /**
   * Average default time (in years) among defaulted paths, or `None` when no path defaulted.
   */
  avg_default_time?: number | null;
  /**
   * Average recovery rate (decimal fraction) among defaulted paths, or `None` when no path defaulted.
   */
  avg_recovery_rate?: number | null;
  /**
   * Average terminal notional (reflects PIK accrual) among surviving paths, or `None` when none survived.
   */
  avg_terminal_notional?: number | null;
  /**
   * Fraction of physical paths that defaulted.
   */
  default_rate: number;
  /**
   * Number of physical paths that defaulted (denominator of `avg_default_time` and `avg_recovery_rate`).
   */
  defaulted_paths: number;
  /**
   * Total eligible coupon-parent events reached prior to default across all physical paths.
   */
  eligible_coupon_event_count: number;
  /**
   * Number of eligible coupon-parent events with positive PIK capitalization.
   */
  pik_event_count: number;
  /**
   * Fraction of eligible coupon-parent events where positive PIK capitalization occurred.
   */
  pik_exercise_rate: number;
  /**
   * Number of physical paths that survived to maturity (denominator of `avg_terminal_notional`).
   */
  surviving_paths: number;
}
/**
 * Where one coordinate label sits on its axis.
 *
 * A host sorts by `group` and then by `value`, so maturity and strike order
 * is not recovered by parsing label text.
 */
export interface MetricCoordinate {
  /**
   * Text the value is scoped by: the `{surface}::` of a vega row, empty for
   * a bare tenor or strike, and the whole label when it carries no number.
   */
  group: string;
  /**
   * Tenor in years (`3m` is 0.25, per [`parse_key_rate_label`]) or the
   * decimal strike; `None` when the label carries no number.
   */
  value?: number | null;
}
/**
 * Canonical per-key metric interpretation for host presentation.
 */
export interface MetricMetadata {
  /**
   * Whether this is a DV01/CS01 bucket with nonempty identifier and bucket coordinates.
   */
  bucketed: boolean;
  /**
   * Producer-specific conventions keyed by canonical instrument type.
   */
  by_instrument?: {
    [k: string]: _common.MetricConvention;
  };
  /**
   * Decoded coordinate labels in original order; empty for scalar metrics.
   */
  components: string[];
  /**
   * How each entry of `components` orders along its axis, aligned with it.
   */
  coordinates: MetricCoordinate[];
  /**
   * Reference quantity for the quote, ratio or sensitivity.
   */
  denominator?: _common.MetricDenominator | null;
  /**
   * Native display group, the same name [`metrics_for_instrument`] lists the
   * base metric under; absent for a base metric the standard registry does
   * not hold.
   */
  group?: string | null;
  /**
   * Original canonical wire key, retained without renaming.
   */
  key: string;
  /**
   * Base metric name without composite coordinates.
   */
  metric: string;
  /**
   * Scale applied to the economic denominator, when one is declared.
   */
  normalization?: _common.MetricNormalization | null;
  /**
   * Native unit family; undeclared custom and calculator-dependent units are unknown.
   */
  unit: _common.MetricUnit;
}
/**
 * Metric-time overrides derived from an instrument's pricing metadata.
 */
export interface MetricPricingOverridesPatch {
  /**
   * Breakeven configuration: which parameter to solve for and solve mode.
   */
  breakeven_config?: _common.BreakevenConfig | null;
  /**
   * Bump sizes for finite-difference sensitivities.
   */
  bump_config?: _common.BumpConfig;
  /**
   * Explicit signed opening funding amount `B` used by carry decomposition
   * (`F = B * (1 / D_f(open, H) - 1)`). Absent means unfunded (zero funding
   * cost); never inferred from `base_value` or repo-curve presence.
   */
  carry_funding_amount?: _common.Money | null;
  /**
   * Explicit implied-volatility inversion controls (`max_vol`, `vol_tol`,
   * `max_iterations`, `price_abs_tol`, `price_rel_tol`) required by
   * registered `MetricId::ImpliedVol` on European equity options.
   */
  iv_controls?: _common.IvControls | null;
  /**
   * Day basis for the per-day analytic option theta (`calendar_365` or
   * `trading_252`). `None` uses calendar-day theta (annual theta / 365).
   */
  theta_day_basis?: _common.ThetaDayBasis | null;
  /**
   * Theta / carry horizon over which time decay is measured (for example
   * 1D, 1W, 1M, 3M; wire form `{"count": 1, "unit": "weeks"}`). Day and
   * week tenors roll a fixed number of days, month and year tenors roll
   * calendar months (EOM-aware). `None` uses one day.
   */
  theta_period?: _common.Tenor | null;
  /**
   * Historical VaR / Expected Shortfall configuration override.
   */
  var_config?: _common.VarConfig | null;
}
/**
 * Trade-date, tenor, contract rate and fixing inputs of an NDF built from its trade date.
 */
export interface NdfTradeDateParams {
  /**
   * Base-currency holiday calendar id (may itself be a composite).
   */
  base_calendar_id: string;
  /**
   * Restricted (non-deliverable) currency: the numerator and notional currency.
   */
  base_currency: _common.Currency;
  /**
   * Business-day convention rolling the maturity once on the joint
   * calendar.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Contract forward rate expressed in `quote_convention` units.
   */
  contract_rate: number;
  /**
   * Settlement-currency discount curve identifier.
   */
  domestic_discount_curve_id: _common.Id;
  /**
   * Joint business days from fixing to maturity (typically 2); must be
   * non-negative (negative values are rejected by validation).
   */
  fixing_offset_days: number;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Notional in `base_currency`.
   */
  notional: _common.Money;
  /**
   * Keep a business month-end spot on the business month-end of the
   * maturity month; month and year tenors only.
   */
  preserve_business_eom: boolean;
  /**
   * Explicit quote orientation for `contract_rate` and subsequent fixings.
   */
  quote_convention: _common.NdfQuoteConvention;
  /**
   * Settlement-currency holiday calendar id.
   */
  settlement_calendar_id: string;
  /**
   * Convertible settlement currency (typically USD): the denominator.
   */
  settlement_currency: _common.Currency;
  /**
   * Spot lag: business days from trade date to spot on the joint
   * base/settlement calendar, stated by the trade's convention.
   */
  settlement_days: number;
  /**
   * Calendar tenor from spot to maturity, e.g. `3M`.
   */
  tenor: _common.Tenor;
  /**
   * Trade date from which the spot date is rolled.
   */
  trade_date: _common.DateWire;
}
/**
 * Structured-credit OAS solver configuration: paths, stochastic dimensions and seed.
 */
export interface OasConfig {
  /**
   * Pair each independent group with its antithetic mirror (`2 × num_paths`
   * physical trajectories when stochastic). Defaults to `true`.
   */
  antithetic?: boolean;
  /**
   * Explicit upper bound of the finite spread bracket (annual decimal).
   */
  bracket_high?: number;
  /**
   * Explicit lower bound of the finite spread bracket (annual decimal).
   */
  bracket_low?: number;
  /**
   * Credit factor loading for the lognormal default/prepayment shocks.
   */
  credit_loading: number;
  /**
   * Hull-White 1F mean reversion `κ >= 0`, per year.
   */
  hw1f_mean_reversion: number;
  /**
   * Hull-White 1F short-rate volatility `σ >= 0`, absolute annual decimal
   * (`0.01` = 100 bp).
   */
  hw1f_sigma: number;
  /**
   * Maximum Brent solver iterations (positive).
   */
  max_iterations?: number;
  /**
   * Number of independent Monte-Carlo estimator groups (must be at least 2
   * when `stochastic_rates` or `stochastic_credit` is enabled; forced to 1
   * when neither dimension is stochastic).
   */
  num_paths: number;
  /**
   * Rate-dependent prepayment sensitivity `β >= 0`.
   */
  prepay_beta: number;
  /**
   * RNG seed (deterministic, reproducible results).
   */
  seed: _common.SeedWire;
  /**
   * Couple a systematic stochastic-credit factor (correlated default/prepay stress).
   */
  stochastic_credit: boolean;
  /**
   * Couple an exact fitted Hull-White 1-factor short-rate path (joint
   * `(x(t), ∫x)` discounting + rate-dependent prepayment).
   */
  stochastic_rates: boolean;
  /**
   * Brent solver coordinate tolerance (positive finite decimal).
   */
  tolerance: number;
}
/**
 * Structured-credit option-adjusted spread and its solver diagnostics.
 */
export interface OasResult {
  /**
   * Whether antithetic pairing was active on stochastic trajectories.
   */
  antithetic?: boolean;
  /**
   * Effective spread compounding basis applied in the OAS fit.
   */
  compounding: _common.Compounding;
  /**
   * Target clean settlement price (% of current balance).
   */
  market_price: number;
  /**
   * Model clean settlement price (% of the tranche's CURRENT balance, the
   * factor-adjusted quote basis) at the solved OAS.
   */
  model_price: number;
  /**
   * Number of independent estimator groups used (`1` for deterministic).
   */
  num_paths: number;
  /**
   * Option-adjusted spread (decimal; `0.01` = 100 bp) on the deal's
   * `quote_compounding`, unless `model_config.oas_quote_compounding` is set.
   */
  oas: number;
  /**
   * Total physical waterfall trajectories simulated (`2 × num_paths` when
   * stochastic and antithetic, `num_paths` otherwise).
   */
  physical_paths?: number;
  /**
   * Monte-Carlo standard error of the mean price (% of current balance)
   * over independent estimator groups (averaging paired legs first), or
   * `None` for deterministic runs or zero notional.
   */
  price_std_error?: number | null;
  /**
   * Native settlement-currency signed pricing residual (`model_dirty_pv − target_dirty_pv`).
   */
  residual?: number;
}
/**
 * Explicit contractual inputs for an overnight repurchase agreement.
 */
export interface OvernightRepoParams {
  /**
   * Business-day convention for adjusting `start_date`.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Settlement calendar identifier (e.g., `"usny"`, `"target2"`).
   */
  calendar_id: _common.Id;
  /**
   * Cash amount being lent/borrowed.
   */
  cash_amount: _common.Money;
  /**
   * Collateral specification.
   */
  collateral: _common.CollateralSpec;
  /**
   * Day-count convention for repo interest accrual.
   */
  day_count: _common.DayCount;
  /**
   * Discount curve identifier for valuation.
   */
  discount_curve_id: _common.Id;
  /**
   * Haircut percentage as a decimal in `[0, 1)` (e.g., `0.02` = 2%).
   */
  haircut: number;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Annual simple repo rate as a decimal (e.g., `0.05` = 5%).
   */
  repo_rate: number;
  /**
   * Nominal start date (adjusted on `calendar_id` using `business_day_convention`).
   */
  start_date: _common.DateWire;
}
/**
 * Account balances and performance tallies of a seasoned structured-credit pool.
 */
export interface PoolAccounts {
  /**
   * Collection account balance
   * ([`AssetPool::collection_account`](super::AssetPool::collection_account)).
   */
  collection_account?: _common.Money | null;
  /**
   * Cumulative defaults to date
   * ([`AssetPool::cumulative_defaults`](super::AssetPool::cumulative_defaults)).
   */
  cumulative_defaults?: _common.Money | null;
  /**
   * Cumulative voluntary prepayments
   * ([`AssetPool::cumulative_prepayments`](super::AssetPool::cumulative_prepayments)).
   */
  cumulative_prepayments?: _common.Money | null;
  /**
   * Cumulative recoveries on defaulted assets
   * ([`AssetPool::cumulative_recoveries`](super::AssetPool::cumulative_recoveries)).
   */
  cumulative_recoveries?: _common.Money | null;
  /**
   * Cumulative scheduled amortization
   * ([`AssetPool::cumulative_scheduled_amortization`](super::AssetPool::cumulative_scheduled_amortization)).
   */
  cumulative_scheduled_amortization?: _common.Money | null;
  /**
   * Excess spread account balance
   * ([`AssetPool::excess_spread_account`](super::AssetPool::excess_spread_account)).
   */
  excess_spread_account?: _common.Money | null;
  /**
   * Original (cut-off) pool balance
   * ([`AssetPool::original_balance`](super::AssetPool::original_balance)).
   */
  original_balance?: _common.Money | null;
}
/**
 * Balance held by one obligor, industry or rating, as a row of a [`PoolReport`]
 * concentration table.
 */
export interface PoolConcentrationEntry {
  /**
   * Number of asset rows grouped, zero-balance rows included.
   */
  asset_count: number;
  /**
   * Current balance of the row's assets, defaulted assets included, in the
   * pool's base currency.
   */
  balance: _common.Money;
  /**
   * `balance` in percent points of [`PoolReport::total_balance`] (`20.0` =
   * 20%), the convention of `ConcentrationLimit::max_pct` and
   * `PoolStats::defaulted_balance_pct`, so a share compares to a limit
   * directly. The rows of one table sum to `100.0`; `0.0` when the pool
   * balance is not positive.
   */
  balance_pct: number;
  /**
   * Obligor id, industry or rating wire form (`"BB+"`) this row groups, or
   * `null` for the assets that carry no value on the dimension. A null key
   * cannot collide with a real name.
   */
  key?: string | null;
}
/**
 * Loss levels of a finite homogeneous credit pool and their probabilities.
 */
export interface PoolLossDistribution {
  /**
   * Pool loss after 0, 1, … N defaults, in increasing order, as fractions of pool notional.
   */
  losses: number[];
  /**
   * Probability of each loss, as decimals in the order of `losses`.
   */
  probabilities: number[];
}
/**
 * Size, default probability, recovery, correlation and copula of a finite homogeneous credit pool.
 */
export interface PoolLossParams {
  /**
   * Dependence model of the defaults. It has no default value.
   */
  copula: _common.CopulaSpec;
  /**
   * Effective pairwise latent correlation, as a decimal in [0, 1).
   */
  correlation: number;
  /**
   * Default probability of each name over the horizon, as a decimal in [0, 1].
   */
  default_probability: number;
  /**
   * Number of names in the pool, at least one. Each carries an equal share of pool notional.
   */
  num_constituents: number;
  /**
   * Recovery on each defaulted name, as a decimal in [0, 1] of its notional.
   */
  recovery_rate: number;
}
/**
 * Collateral-pool statistics, WARF and concentration by obligor, industry and rating.
 */
export interface PoolReport {
  /**
   * Balance per `PoolAsset::industry`.
   */
  by_industry: PoolConcentrationEntry[];
  /**
   * Balance per `PoolAsset::obligor_id`.
   */
  by_obligor: PoolConcentrationEntry[];
  /**
   * Balance per `PoolAsset::rating` wire form. An asset with no rating is in
   * the null-key row, separate from an explicit `"NR"` row.
   */
  by_rating: PoolConcentrationEntry[];
  /**
   * [`calculate_pool_stats`] of the same rows. Its fields mix units: `wac` is
   * a decimal, `weighted_avg_spread_bp` basis points and
   * `defaulted_balance_pct` percent points.
   */
  stats: PoolStats;
  /**
   * Current balance of every asset row, defaulted assets included, in the
   * pool's base currency: the denominator of each `balance_pct`.
   */
  total_balance: _common.Money;
  /**
   * Dimensionless WARF on positive performing par, using the selected
   * pool rating-factor snapshot. Unavailable without a selection, a positive
   * performing balance and complete coverage of its ratings.
   */
  warf?: number | null;
}
/**
 * AssetPool-level performance statistics
 */
export interface PoolStats {
  /**
   * Balance of assets currently carried as defaulted, in percent points
   * of the current total pool balance (defaulted assets included in the
   * denominator; `10.0` = 10%).
   */
  defaulted_balance_pct: number;
  /**
   * Effective obligor count (inverse HHI) of the assets that name an
   * obligor; `None` when none does. See [`AssetPool::diversity_score`](super::AssetPool::diversity_score).
   */
  diversity_score?: number | null;
  /**
   * Fraction of current pool balance carrying an explicit `obligor_id`
   * (`[0, 1]`), qualifying [`Self::diversity_score`] (Record 02 item 5).
   */
  identified_obligor_par_fraction?: number;
  /**
   * Number of distinct `PoolAsset::industry` values. Assets naming no industry
   * are not counted.
   */
  num_industries: number;
  /**
   * Number of distinct `PoolAsset::obligor_id` values. Assets naming no obligor
   * are not counted.
   */
  num_obligors: number;
  /**
   * Undrawn commitment across revolving and delayed-draw collateral
   * (`commitment − balance`, performing assets only).
   */
  undrawn_commitment?: number;
  /**
   * Weighted-average coupon (annual decimal) of the performing fixed-rate
   * collateral; `None` when there is none. See [`AssetPool::wac`](super::AssetPool::wac).
   */
  wac?: number | null;
  /**
   * Weighted average maturity (WAM) in years; `None` when the pool balance is
   * zero.
   *
   * For weighted average life, which weights principal cashflows rather
   * than maturities, use the `wal` metric.
   */
  weighted_avg_maturity?: number | null;
  /**
   * Weighted-average spread in basis points of the performing collateral
   * that carries an explicit `spread_bp`; `None` when there is none. See
   * [`AssetPool::weighted_avg_spread_bp`](super::AssetPool::weighted_avg_spread_bp).
   */
  weighted_avg_spread_bp?: number | null;
}
/**
 * The display units of the collateral-pool report fields.
 */
export interface PoolReportFieldUnits {
  /**
   * Unit of the numeric fields of each `by_obligor`, `by_industry` and
   * `by_rating` row, in the order `PoolConcentrationEntry` declares them.
   */
  concentration: MetricFieldUnit[];
  /**
   * Unit of every `PoolReport::stats` field, in the order `PoolStats`
   * declares them.
   */
  stats: MetricFieldUnit[];
  /**
   * Unit of `PoolReport::total_balance`.
   */
  total_balance: MetricFieldUnit;
  /**
   * Unit of `PoolReport::warf`.
   */
  warf: MetricFieldUnit;
}
/**
 * Metric-pricing override patch, market history and step-trace flag of one price call.
 */
export interface PriceExtras {
  /**
   * Diagnostic paths or lattice levels to retain in [`ValuationResult::capture`].
   * Applies to the base valuation only, independently of `explain`.
   */
  capture?: _common.CaptureRequest | null;
  /**
   * Per-request configuration for metric settings and monetary conventions.
   */
  config?: {
    [k: string]: unknown;
  } | null;
  /**
   * When `true`, attaches a step trace to the result as `explanation`.
   * Defaults to `false` (no trace).
   */
  explain?: boolean;
  /**
   * Call-time JSON object patch for instrument-owned market quotes and model
   * controls. Only supplied fields replace stored values. Setting a nullable
   * leaf to null clears it, while omitted leaves keep their original values.
   */
  instrument_pricing_overrides?: _common.InstrumentPricingOverrides | null;
  /**
   * Historical market scenarios for the historical risk metrics (`hvar`,
   * `expected_shortfall`). `None` prices without history; requesting
   * those metrics then fails.
   */
  market_history?: MarketHistory | null;
  /**
   * JSON object patch merged into the instrument’s stored metric controls
   * before validation, in the shape of [`MetricPricingOverrides`]. Only the
   * keys present replace stored controls (an explicit `null` clears an
   * optional control) and `bump_config` keys merge into the stored bump
   * configuration. The raw object preserves field presence. `None` keeps
   * the instrument's stored overrides.
   */
  metric_pricing_overrides?: MetricPricingOverridesPatch | null;
}
/**
 * Market conventions of one interest-rate index.
 */
export interface RateIndexConventions {
  /**
   * Operating currency of the index.
   */
  currency: _common.Currency;
  /**
   * Market standard day count convention.
   */
  day_count: _common.DayCount;
  /**
   * Market-standard fixed leg day count.
   */
  default_fixed_leg_day_count: _common.DayCount;
  /**
   * Market-standard fixed leg frequency.
   */
  default_fixed_leg_frequency: _common.Tenor;
  /**
   * Typical payment frequency for swaps referencing this index.
   */
  default_payment_frequency: _common.Tenor;
  /**
   * Business days between accrual end and payment.
   */
  default_payment_lag_days: number;
  /**
   * Business days between fixing and accrual start.
   */
  default_reset_lag_days: number;
  /**
   * Calendar of published benchmark observations and historical fixing lags.
   */
  fixing_calendar_id: string;
  /**
   * Whether the underlying term benchmark preserves business month-end rolls.
   */
  index_business_eom: boolean;
  /**
   * Calendar of the underlying term benchmark deposit (falls back to `market_calendar_id` in cashflows when omitted).
   */
  index_calendar_id?: string | null;
  /**
   * Spot settlement lag of the underlying term benchmark deposit (business days).
   */
  index_settlement_days?: number | null;
  /**
   * Index category (Overnight vs Term).
   */
  kind: RateIndexKind;
  /**
   * Market-standard business day convention.
   */
  market_business_day_convention: _common.BusinessDayConvention;
  /**
   * Market-standard calendar identifier.
   */
  market_calendar_id: string;
  /**
   * Market-standard spot settlement lag (business days).
   */
  market_settlement_days: number;
  /**
   * Methodology for compounding overnight rates (OIS only).
   */
  ois_compounding?: _common.FloatingLegCompounding | null;
  /**
   * Calendar governing benchmark publication dates (falls back to `market_calendar_id` in cashflows when omitted).
   */
  publication_calendar_id?: string | null;
  /**
   * Business-day lag between observation value date and publication date.
   */
  publication_lag_days: number;
  /**
   * Whether a spot-start month/year tenor preserves the last business day of the month.
   */
  swap_end_of_month: boolean;
  /**
   * Stub rule for the fixed and floating coupon grids of a benchmark swap.
   */
  swap_stub: _common.StubKind;
  /**
   * Index tenor (None for overnight indices).
   */
  tenor?: _common.Tenor | null;
}
/**
 * Position values, P&L and local sensitivities on an ordered shock grid.
 */
export interface RiskLadder {
  /**
   * Valuation date shared by all shocks.
   */
  as_of: _common.DateWire;
  /**
   * Reporting currency of position values and changes.
   */
  currency: _common.Currency;
  /**
   * Signed local slope per spot unit or per basis point.
   */
  delta: number[];
  /**
   * Full curvature per squared spot unit or squared basis point.
   */
  gamma: number[];
  /**
   * Identifier shared by all valuations.
   */
  instrument_id: string;
  /**
   * Changes from the unshocked position value in reporting currency.
   */
  pnl: number[];
  /**
   * Position values in reporting currency.
   */
  pv: number[];
  /**
   * Distinct signed shocks measured from the original market.
   */
  shock: number[];
  /**
   * Grid and step units, `percent` for relative spot shocks or `bp` for additive shifts.
   */
  shock_unit: string;
  /**
   * Shifted underlying levels, all absent for additive shocks.
   */
  spot: (number | null)[];
  /**
   * Half-width of each central difference in shock units.
   */
  step: number;
}
/**
 * One evaluated cell of the scenario table.
 */
export interface ScenarioCell {
  /**
   * Annual CDR (decimal) for this cell.
   */
  cdr: number;
  /**
   * Annual CPR (decimal) for this cell.
   */
  cpr: number;
  /**
   * Clean settlement price as a percentage of the tranche's CURRENT
   * balance (the factor-adjusted quote basis): the model dirty value at
   * buyer settlement less accrued, the same figure as
   * `TrancheMetrics::clean_price_pct`.
   */
  price: number;
  /**
   * Loss severity (decimal) for this cell.
   */
  severity: number;
  /**
   * ACT/365F years to payment weighted by retired par, absent without qualifying repayments.
   */
  wal?: number | null;
  /**
   * Total principal writedown, in units of [`ScenarioTable::currency`].
   */
  writedown: number;
}
/**
 * Fraction of current pool balance governed by each deal-level scenario axis
 * (versus asset-level overrides or instrument hazard curves), per Record 21
 * item 7. A `0.0` fraction indicates that axis is completely overridden by
 * asset-level assumptions.
 */
export interface ScenarioExposureSummary {
  /**
   * Fraction of pool balance affected by scenario CDR (`[0, 1]`).
   */
  cdr_affected_fraction: number;
  /**
   * Fraction of pool balance affected by scenario CPR (`[0, 1]`).
   */
  cpr_affected_fraction: number;
  /**
   * Fraction of pool balance affected by scenario severity (`[0, 1]`).
   */
  severity_affected_fraction: number;
  /**
   * Total normalized current pool balance evaluated (in [`ScenarioTable::currency`]).
   */
  total_pool_balance: number;
}
/**
 * Structured-credit CPR x CDR x severity grid swept by the tranche scenario table.
 */
export interface ScenarioGrid {
  /**
   * Annual CDR values (decimal) to sweep.
   */
  cdrs: number[];
  /**
   * Annual CPR values (decimal) to sweep.
   */
  cprs: number[];
  /**
   * Recovery lag (months) applied in every scenario. When `None`, the deal's
   * own recovery lag is used; set it to override (e.g. `Some(0)` for
   * immediate recoveries).
   */
  recovery_lag?: number | null;
  /**
   * Loss severities (decimal); recovery = `1 - severity`.
   */
  severities: number[];
}
/**
 * Structured-credit scenario grid results for one tranche.
 */
export interface ScenarioTable {
  /**
   * Pool exposure share affected by each deal-fallback scenario axis.
   */
  affected_exposure: ScenarioExposureSummary;
  /**
   * Evaluated cells, in CPR-major, then CDR, then severity order.
   */
  cells: ScenarioCell[];
  /**
   * Currency of the tranche, which each cell's `writedown` is denominated in.
   */
  currency: _common.Currency;
  /**
   * Identifier of the tranche evaluated.
   */
  tranche_id: string;
}
/**
 * The display units of a scenario table's axes and measures.
 */
export interface ScenarioTableFieldUnits {
  /**
   * Unit of each swept `ScenarioCell` input, in the order the struct declares them.
   */
  axes: MetricFieldUnit[];
  /**
   * Unit of each measure `ScenarioCell` reports, in the order the struct declares them.
   */
  measures: MetricFieldUnit[];
}
/**
 * The display units of a simulation's coverage, diversion, enhancement and excess-spread series.
 */
export interface SimulationFieldUnits {
  /**
   * Unit of each numeric `CoverageTestDiagnostic` field, in the order the
   * struct declares them.
   */
  coverage_tests: MetricFieldUnit[];
  /**
   * Unit of `TrancheCreditEnhancement::credit_enhancement`.
   */
  credit_enhancement: MetricFieldUnit;
  /**
   * Unit of `WaterfallDistribution::diverted_cash` and of each diversion's amount.
   */
  diverted_cash: MetricFieldUnit;
  /**
   * Unit of `PeriodDiagnostics::excess_spread`.
   */
  excess_spread: MetricFieldUnit;
}
/**
 * Tranche cashflows and deal accounting from one deterministic simulation.
 */
export interface SimulationRun {
  /**
   * Reserve, draw-funding and reserve-interest accounting.
   */
  diagnostics: SimulationDiagnostics;
  /**
   * Detailed cashflow results per tranche id.
   */
  tranches: {
    [k: string]: TrancheCashflows;
  };
  [k: string]: unknown;
}
/**
 * One deal family the standard structured-credit constructor accepts, with its registry profile and an example of its inputs.
 */
export interface StandardDealFamily {
  /**
   * The `deal_type` argument of [`StructuredCredit::new_standard`].
   */
  deal_type: _common.DealType;
  /**
   * Complete [`StandardDealParams`] that `new_standard` accepts for this family,
   * with its `id`, tranche ids and `pool.deal_type` naming the family.
   */
  example: StandardDealParams;
  /**
   * Registry profile that family's deal takes its assumptions from.
   */
  profile_id: string;
}
/**
 * Inputs for the standard structured-credit registry constructor.
 */
export interface StandardDealParams {
  /**
   * Optional holiday calendar for payment-date adjustment. Construction accepts
   * `None`; simulation requires a calendar before generating payment dates.
   */
  calendar_id?: _common.Id | null;
  /**
   * Contractual deal inception; the first accrual boundary is one registry
   * payment period later (capped at maturity).
   */
  closing_date: _common.DateWire;
  /**
   * Market-context discount curve used for tranche PV.
   */
  discount_curve_id: _common.Id;
  /**
   * Stable deal identifier used for pricing results and risk labels.
   */
  id: _common.Id;
  /**
   * Legal final date, strictly after closing.
   */
  maturity: _common.DateWire;
  /**
   * Current collateral balances and contractual asset terms, in the pool currency.
   */
  pool: _common.AssetPool;
  /**
   * Capital structure, current note balances and coupon terms.
   */
  tranches: _common.TrancheStructure;
}
/**
 * Market conventions of one swaption market.
 */
export interface SwaptionConventions {
  /**
   * Business day convention for dates.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Calendar for exercise and settlement.
   */
  calendar_id: string;
  /**
   * Fixed leg day count.
   */
  fixed_leg_day_count: _common.DayCount;
  /**
   * Fixed leg payment frequency.
   */
  fixed_leg_frequency: _common.Tenor;
  /**
   * Floating leg index (implies float leg conventions).
   */
  float_leg_index: string;
  /**
   * Settlement lag in business days.
   */
  settlement_days: number;
}
/**
 * Explicit contractual inputs for a term repurchase agreement.
 */
export interface TermRepoParams {
  /**
   * Business-day convention for adjusting start and maturity dates.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Settlement calendar identifier (e.g., `"usny"`, `"target2"`).
   */
  calendar_id: _common.Id;
  /**
   * Cash amount being lent/borrowed.
   */
  cash_amount: _common.Money;
  /**
   * Collateral specification.
   */
  collateral: _common.CollateralSpec;
  /**
   * Day-count convention for repo interest accrual.
   */
  day_count: _common.DayCount;
  /**
   * Discount curve identifier for valuation.
   */
  discount_curve_id: _common.Id;
  /**
   * Haircut percentage as a decimal in `[0, 1)` (e.g., `0.02` = 2%).
   */
  haircut: number;
  /**
   * Unique instrument identifier.
   */
  id: _common.Id;
  /**
   * Maturity date of the repo.
   */
  maturity: _common.DateWire;
  /**
   * Annual simple repo rate as a decimal (e.g., `0.05` = 5%).
   */
  repo_rate: number;
  /**
   * Start date of the repo.
   */
  start_date: _common.DateWire;
}
/**
 * Per-tranche risk and spread metrics from the tranche's own projected cashflows.
 */
export interface TrancheMetrics {
  /**
   * Accrued coupon at buyer settlement (currency units).
   */
  accrued: number;
  /**
   * Model clean settlement price as a percentage of the face the buyer
   * receives at settlement (`current_balance` moved by the principal
   * settled on or before settlement), unavailable when there is no
   * positive face.
   */
  clean_price_pct?: number | null;
  /**
   * Credit-spread DV01 — currency change for a +1 bp z-spread shock. Negative
   * for a long tranche (wider spreads reduce PV).
   */
  cs01: number;
  /**
   * ISO-4217 code of the currency `pv`, `accrued` and `cs01` are denominated in.
   */
  currency: _common.Currency;
  /**
   * Model dirty settlement price (clean plus accrued) as a percentage of
   * the face at settlement, unavailable without positive face.
   */
  dirty_price_pct?: number | null;
  /**
   * Discount margin to maturity at `target_price_pct` (basis points): the
   * constant spread over the deal discount curve that reprices the
   * floater's projected cashflows; `None` for fixed-rate tranches.
   */
  dm_bp?: number | null;
  /**
   * Discount margin to the assumed call (basis points); floating-rate
   * tranches only.
   */
  dm_to_call_bp?: number | null;
  /**
   * Effective convexity (years²) from the same re-projection stencil; `None`
   * when base dirty value is not positive.
   */
  effective_convexity?: number | null;
  /**
   * Effective (rate) duration (years): the tranche is re-projected with
   * active discount and forward curves from `deal.market_dependencies()`
   * bumped by the configured up/down widths and differenced via the
   * base-centered three-point stencil. `None` when base dirty value is not
   * positive.
   */
  effective_duration?: number | null;
  /**
   * Pool factor of the note at settlement: face at settlement over
   * `original_balance`, so a price on original face is
   * `clean_price_pct * factor`.
   */
  factor: number;
  /**
   * Registry metrics requested by the caller, valued on this note: every
   * reprice (DV01, theta, Default01, Prepayment01, Recovery01,
   * Severity01, …) values the tranche, not the deal, so the senior and
   * the equity carry their own sensitivities that sum to the deal's.
   * Units follow each metric's registry definition.
   */
  metrics?: {
    [k: string]: number;
  };
  /**
   * Present value of the tranche at valuation (currency units).
   */
  pv: number;
  /**
   * Spread convexity (years²): second-order z-spread sensitivity of the
   * projected cashflows at the solved z-spread, on the same kernel as
   * `spread_duration`.
   */
  spread_convexity: number;
  /**
   * Spread duration (years): `-CS01 / (dirty settlement target · 1bp)`.
   */
  spread_duration: number;
  /**
   * Price the yield, z-spread and CS01 were solved against (% of current
   * balance) — the supplied market price, else the deal's quote override,
   * else the model price. Unavailable when no solve was performed.
   */
  target_price_pct?: number | null;
  /**
   * Identifier of the tranche.
   */
  tranche_id: string;
  /**
   * ACT/365F years to payment weighted by retired par, absent without qualifying repayments.
   */
  wal?: number | null;
  /**
   * Weighted-average life to the deal's assumed call (years); `None`
   * without a `call_assumption` covering this tranche.
   */
  wal_to_call?: number | null;
  /**
   * Decimal yield reproducing the `target_price_pct` dirty settlement
   * value, compounded at the note's coupon frequency with time in the
   * note's day count (a par note yields its coupon); `None` for an
   * impaired note.
   */
  ytm?: number | null;
  /**
   * Z-spread to `target_price_pct` (basis points): the constant spread over the
   * discount curve equating the tranche's PV to that price. Zero when solved
   * against the tranche's own model price (no spread to its curve-discounted value).
   */
  z_spread_bp: number;
  /**
   * Z-spread to the assumed call at `target_price_pct` (basis points).
   */
  z_spread_to_call_bp?: number | null;
}
/**
 * The display units of the tranche break-even CDR, discount margin and OAS results.
 */
export interface TrancheSolveFieldUnits {
  /**
   * Unit of the value `tranche_breakeven_cdr` returns.
   */
  breakeven_cdr: MetricFieldUnit;
  /**
   * Unit of the value `tranche_discount_margin` returns.
   */
  discount_margin: MetricFieldUnit;
  /**
   * Unit of every `OasResult` field, in the order the struct declares them.
   */
  oas: MetricFieldUnit[];
}
/**
 * Request provenance recorded on a [`VarResult`].
 */
export interface VarRequestProvenance {
  /**
   * Whether the opt-in cubic Newton forward volatility-edge stencil was permitted.
   */
  allow_vol_edge_stencil?: boolean;
  /**
   * Valuation date applied consistently to baseline and all scenario repricings.
   */
  as_of: _common.DateWire;
  /**
   * VaR calculation method executed.
   */
  method: _common.VarMethod;
  /**
   * Reporting currency in which scenario P&Ls, VaR, and ES are expressed.
   */
  reporting_currency: _common.Currency;
  /**
   * Explicit dimensionless Taylor step amplitude when `method` is `TaylorApproximation`.
   */
  taylor_step?: number | null;
}
/**
 * Historical-simulation portfolio VaR, expected shortfall and P&L distribution.
 */
export interface VarResult {
  /**
   * Confidence level used, strictly in `(0.5, 1)`
   */
  confidence_level: number;
  /**
   * Expected Shortfall (CVaR) at specified confidence level (`None` when the
   * scenario distribution is empty).
   *
   * Same signed P&L convention as [`Self::var`], computed as the mean of
   * exactly the lowest `1 - confidence_level` empirical mass without zero
   * clipping. By construction `expected_shortfall <= var`.
   */
  expected_shortfall?: number | null;
  /**
   * Number of scenarios used in calculation
   */
  num_scenarios: number;
  /**
   * Full P&L distribution from historical simulation (sorted ascending, worst first)
   */
  pnl_distribution: number[];
  /**
   * Request provenance (as-of date, reporting currency, method, stencil controls).
   */
  provenance?: VarRequestProvenance | null;
  /**
   * Scenario P&Ls in original chronological input order.
   */
  scenario_pnls?: VarScenarioPnl[];
  /**
   * Tail mass `(1 - confidence_level) * num_scenarios` in observation units
   */
  tail_mass: number;
  /**
   * Value-at-Risk at specified confidence level (`None` when the scenario
   * distribution is empty).
   *
   * Follows the signed P&L convention without zero clipping: negative
   * values represent losses, and positive values are preserved on all-gain
   * distributions.
   */
  var?: number | null;
}
/**
 * One scenario's reporting-currency P&L in original chronological input order.
 */
export interface VarScenarioPnl {
  /**
   * Historical observation date copied from the input scenario.
   */
  date: _common.DateWire;
  /**
   * Optional unique scenario identifier copied from the input scenario.
   */
  id?: string | null;
  /**
   * Zero-based position in the supplied `MarketHistory::scenarios`.
   */
  index: number;
  /**
   * Signed reporting-currency P&L for this scenario.
   */
  pnl: number;
}
/**
 * Market conventions of one cross-currency swap pair.
 */
export interface XccyConventions {
  /**
   * Base-currency calendar identifier for business day adjustments.
   */
  base_calendar_id: string;
  /**
   * Base (foreign) currency of the pair.
   */
  base_currency: _common.Currency;
  /**
   * Rate index identifier for the base-currency floating leg.
   */
  base_index_id: _common.Id;
  /**
   * Business day convention for schedule and settlement dates.
   */
  business_day_convention: _common.BusinessDayConvention;
  /**
   * Accrual day count convention.
   */
  day_count: _common.DayCount;
  /**
   * Notional-exchange behaviour for this currency pair.
   *
   * For G10 pairs quoted against USD (where `quote_currency = USD`, such as
   * `EUR/USD`), the embedded registry uses `MtmResetting { resetting_side: Leg2 }`:
   * the quote-currency leg (`Leg2`) has its notional re-marked each period against
   * the base-currency leg (`Leg1`) in current FX. Pair conventions registered with
   * USD as `base_currency` must invert this to `Leg1`. Registry entries must state
   * this field explicitly.
   */
  notional_exchange: _common.NotionalExchange;
  /**
   * Coupon payment frequency for both legs.
   */
  payment_frequency: _common.Tenor;
  /**
   * Business days from each period end to the interest payment, for both
   * legs. Counted on the joint calendar of `base_calendar_id` and
   * `quote_calendar_id`, so both currencies pay interest on one date. It
   * replaces the payment lag of each leg's own index.
   */
  payment_lag_days: number;
  /**
   * Quote-currency calendar identifier for business day adjustments.
   */
  quote_calendar_id: string;
  /**
   * Quote (domestic) currency of the pair.
   */
  quote_currency: _common.Currency;
  /**
   * Rate index identifier for the quote-currency floating leg.
   */
  quote_index_id: _common.Id;
  /**
   * Standard T+N spot settlement lag in business days.
   */
  settlement_days: number;
}
