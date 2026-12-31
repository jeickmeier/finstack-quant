// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { AfcSpec, AgencyProgram, AllocationMode, AmountOrScalar, AssetPool, AtHitPayment, Attributes, AveragingMethod, BarrierDirection, BarrierType, BetaShrinkage, Bond, BorrowingBaseRules, BoundKind, BoundsType, BucketWeighting, BuiltinCheckSpec, BusinessDayConvention, CFKind, CallScope, CapFloorHullWhiteVolatility, CapFloorVolType, CapitalFxPolicy, CardPortfolioSpec, CashFlowSchedule, CashSettlementMethod, CashTrapTrigger, CatchUpMode, CdsConvention, CdsDateRegime, CdsDocClause, CdsOptionOutcome, CdsOptionSpreadModel, CdsOptionStrike, CdsValuationConvention, CheckCategory, CheckOutcome, CheckSeverity, ClearingStatus, CliquetPayoffType, ClosedUnitIntervalF64Wire, CollateralAssetClass, CollateralType, CommodityConvention, CommodityFutureFixing, Compounding, ConsequenceApplicationOutcome, CorrelationStructure, CorrelationWire, CovarianceStrategy, CovenantConsequence, CovenantOutcome, CovenantScope, CovenantStatementUnit, CovenantType, CovenantValue, CoveragePlacement, CoverageTestAction, CoverageTestType, CreditFactorModelSchema, CreditModelSource, CreditRating, CureBasis, CureRule, Currency, DateWire, DayCount, DayCountContextState, DealFees, DealType, DecimalWire, DefaultModelSpec, DefaultedValuation, DeflationProtection, DelinquencyModel, DigitalPayoutType, EcfTerm, ErrorKind, ExerciseStyle, ExprNode, FacilitySelection, FinancialStatementInstrument, FloatLegSpec, FloatingLegCompounding, ForecastBootstrapMode, ForecastMode, ForecastTiming, FormulaCheckMode, FundEventKind, FundingLeg, FundingSource, FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FxConversionPolicy, FxOptionDelivery, FxSpotBasis, HeadroomOverflow, HierarchyDimension, Id, ImMethodology, IndeterminatePolicy, IndeterminateReason, IndexEventCash, IndexPricing, IndexationMethod, InflationLag, InflationVolatilityExpiry, InstrumentJson, InstrumentPricingOverrides, IssuerBetaPolicy, ListedFutureSettlement, LoanPricingSource, LookbackType, LossAllocationPolicy, LossRecognition, MarginTenor, MaturityConflictRule, MetricAggregation, MetricDenominator, MetricId, MetricNormalization, MetricPricingOverrides, MetricUnit, MissingMetric, ModelKey, Money, Monitoring, NdfFixingSource, NdfQuoteConvention, NodeSelection, NotionalExchange, OptionType, OvernightSpreadCompounding, PanelFrequency, PanelSpace, PathMode, PayReceive, PaymentCalculation, PaymentDisposition, PaymentPriority, PaymentType, PayoutTiming, PeFundWaterfallTranche, PeriodScope, Position, PositiveF64Wire, PrepaymentModelSpec, PrepaymentPrice, ProceedsSweepRule, ProtectionSettlement, ProtectionStartConvention, RateConflictRule, RateOptionType, RateSpec, RealEstateFinancing, RealEstatePropertyType, RealEstateValuationMethod, RealizedVarMethod, RebalanceRule, RecipientType, RecoveryModelSpec, RecoverySourceKind, RecoverySpec, RefinancingLimit, RefinancingStatus, RepoDayCountWire, ReserveTarget, ReserveTargetSpec, ResultsMeta, RoundingMode, SabrParameters, Sampling, ScenarioPricingOverrides, ScheduleParams, SchemaVersion, SeedWire, SeriesInterpolation, SettlementType, ShiftMode, ShockBasis, SifmaSettlementClass, SignConventionPolicy, SimmCreditClassification, SnowballVariant, SobolConstruction, StepDownTrigger, StochasticDefaultSpec, StochasticPrepaySpec, StructuredCreditPricingMode, StubKind, SwapNotional, SwapPriority, SweepConflictRule, TbaTerm, Tenor, TerminalValueSpec, ThresholdSchedule, ThresholdSource, ThresholdTest, TouchType, TraceEntry, TrancheClaimKind, TrancheClaims, TrancheCopula, TranchePayment, TrancheQuoteBasis, TrancheSchedule, TrancheSeniority, TriggerConsequence, TrsDividendSettlement, ValuationDetails, VariancePayment, VariancePhase, VolModelChoice, VolatilityModel, WaterfallStyle, WeightingMethod } from './part-0.js';
import type { FactorHistories, FactorModelConfig, IssuerBetaRow, LevelAnchor, VolState } from './part-2.js';

/**
 * Inflation-Linked Bond instrument
 */
export interface InflationLinkedBond {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Base CPI/index value at issue
   */
  base_cpi: number;
  /**
   * Base date for index (may differ from issue date)
   */
  base_date: DateWire;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier
   */
  calendar_id?: Id | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Deflation protection
   */
  deflation_protection: DeflationProtection;
  /**
   * Discount curve identifier. This **must** be a NOMINAL curve (e.g.
   * "USD-OIS"): the cashflow schedule contains inflation-projected nominal
   * amounts (real amount × projected index ratio), so discounting on a real
   * curve would double-count inflation. The real curve is never used for PV;
   * it enters only through real-yield style metrics computed from real flows.
   */
  discount_curve_id: Id;
  /**
   * Black lognormal volatility of the contractual reference-CPI/base-CPI ratio.
   * The surface uses expiry in Act/365F years to the last required publication
   * and a Strike axis in ratio units (the par floor strikes at 1.0). The
   * supplied forward ratio and volatility are under the payment-date measure.
   * Required for a protected payment whose reference CPI is not yet known;
   * an explicitly supplied zero-volatility surface selects deterministic pricing.
   */
  floor_vol_surface_id?: Id | null;
  /**
   * Coupon frequency
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Indexation method
   */
  indexation_method: IndexationMethod;
  /**
   * Inflation index identifier
   */
  inflation_index_id: Id;
  /**
   * Contractual monthly publication, index base, seasonal basis, currency and release version.
   */
  inflation_series: InflationSeries;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date
   */
  issue_date: DateWire;
  /**
   * Inflation lag
   */
  lag: InflationLag;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount (in real terms)
   */
  notional: Money;
  /**
   * Real coupon rate (as decimal)
   */
  real_coupon: DecimalWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Stub convention
   */
  stub?: StubKind;
}
/**
 * Publication identity and units of an observed or projected inflation level.
 */
export interface InflationSeries {
  /**
   * Currency of contracts referencing this index.
   */
  currency: Currency;
  /**
   * Published reference period and index scale, for example `1982-84=100`.
   */
  reference_base: string;
  /**
   * True for seasonally adjusted levels and false for unadjusted levels.
   */
  seasonally_adjusted: boolean;
  /**
   * Publisher release or contract-frozen vintage required for this series.
   */
  selection: string;
  /**
   * Publisher-qualified identifier of the statistical series.
   */
  series_id: string;
}
/**
 * Dollar roll - simultaneous sale and purchase of TBAs for different months.
 *
 * A dollar roll involves:
 * 1. Selling TBA for near-month settlement
 * 2. Buying TBA for far-month settlement
 *
 * The price difference between the two legs represents the "drop" and
 * implies a financing rate.
 *
 * # Financing and Carry
 *
 * Dollar rolls are used for:
 * - **Financing**: Implied repo rate is often cheaper than repo
 * - **Carry trades**: Profit from drop vs. expected prepayment
 * - **Roll specialness**: When roll drops exceed fair value
 */
export interface DollarRoll {
  /**
   * Agency program.
   */
  agency: AgencyProgram;
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Back-month price (buy price).
   */
  back_price: number;
  /**
   * Explicit back-month settlement date override.
   *
   * When set, bypasses the SIFMA calendar lookup for the back leg.
   */
  back_settlement_date?: DateWire | null;
  /**
   * Back-month settlement month (1-12).
   */
  back_settlement_month: number;
  /**
   * Back-month settlement year.
   */
  back_settlement_year: number;
  /**
   * Pass-through coupon rate.
   */
  coupon: number;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Front-month price (sell price).
   */
  front_price: number;
  /**
   * Explicit front-month settlement date override.
   *
   * When set, bypasses the SIFMA calendar lookup for the front leg.
   */
  front_settlement_date?: DateWire | null;
  /**
   * Front-month settlement month (1-12).
   */
  front_settlement_month: number;
  /**
   * Front-month settlement year.
   */
  front_settlement_year: number;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Trade notional (par amount).
   */
  notional: Money;
  /**
   * Prepayment model of the generic pool both legs deliver.
   *
   * `None` uses the embedded generic PSA assumption of the TBA legs.
   */
  prepayment_spec?: PrepaymentModelSpec | null;
  /**
   * Optional repo/financing curve identifier (carry-only).
   *
   * Discount curve used by roll specialness to calculate the simple
   * financing rate `(DF(front)/DF(back) − 1)/τ` over the front/back
   * settlement interval, with `τ` on ACT/360.
   * The implied financing rate itself is determined by prices and carry.
   * See the carry calculations (see [`crate::dollar_roll::carry`]
   * module). Does **not** affect
   * the mark-to-market PV, which always discounts both legs at
   * `discount_curve_id`.
   *
   * When `None`, the discount curve rate is used as the reference
   * financing rate for carry analytics.
   */
  repo_curve_id?: Id | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * SIFMA settlement class of the deliverable pools (A/B/C/D), used for
   * both legs. Required: never inferred from agency or term.
   */
  settlement_class: SifmaSettlementClass;
  /**
   * Original loan term.
   */
  term: TbaTerm;
  /**
   * Trade date.
   */
  trade_date?: DateWire | null;
}
/**
 * Interest rate swap with fixed and floating legs.
 *
 * Represents a standard interest rate swap where one party pays
 * a fixed rate and the other pays a floating rate plus spread.
 *
 * # Market Standards & Citations
 *
 * ## ISDA Definitions
 *
 * Current RFR and term-rate contracts are represented under the **ISDA 2021
 * Interest Rate Derivatives Definitions**. Legacy transactions may retain
 * terms from the 2006 Definitions, including historical IBOR reset conventions.
 * Fixed/floating day counts, calendars, lags, compounding, and payment rules
 * are explicit leg terms or are resolved from the rate-index convention registry.
 *
 * ## USD Market Convention
 *
 * The canonical legacy USD term-index example uses:
 * - **Fixed Leg:** Semi-annual, 30/360, Modified Following
 * - **Floating Leg:** Quarterly, ACT/360, Modified Following
 * - **Reset Lag:** T-2 (2 business days before period start)
 * - **Discounting:** OIS curve under the collateral agreement
 *
 * ## Day-Count Convention Notes
 *
 * The USD standard uses different day-count conventions for different purposes:
 * - **Fixed leg accrual:** 30/360 (Bond Basis)
 * - **Floating leg accrual:** ACT/360 (Money Market)
 * - **Discount curve:** Typically ACT/365F or ACT/360 depending on construction
 *
 * This day-count mismatch between accrual and discounting is market-standard
 * and reflects the different conventions used in bond vs money markets.
 * The impact on par rates is typically < 0.5bp for USD swaps.
 *
 * ## Validation
 *
 * Use [`InterestRateSwap::validate()`] to check swaps constructed via
 * the builder pattern.
 *
 * ## References
 *
 * - ISDA 2021 Interest Rate Derivatives Definitions (current contract framework) `docs/REFERENCES.md#isda-2021-definitions`
 * - ISDA 2006 Definitions (legacy transactions) `docs/REFERENCES.md#isda-2006-definitions`
 * - Sadr, A. *Interest Rate Swaps and Their Derivatives*.
 *   `docs/REFERENCES.md#sadr-2009-irs`
 * - Bloomberg SWPM screen conventions.
 *   `docs/REFERENCES.md#bloomberg-swpm`
 */
export interface InterestRateSwap {
  /**
   * Adjust fixed coupon accrual boundaries using the fixed leg's calendar and
   * business-day convention. Defaults to false (contractual unadjusted accrual);
   * payment-date adjustment and payment lag are independent.
   */
  adjust_fixed_accrual_dates?: boolean;
  /**
   * Adjust floating coupon accrual boundaries using the floating leg's calendar
   * and business-day convention, for term and overnight coupons alike. Defaults
   * to false; reset lag is applied to the resulting accrual start.
   */
  adjust_float_accrual_dates?: boolean;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Fixed leg specification.
   */
  fixed_leg: FixedLegSpec;
  /**
   * Floating leg specification.
   */
  float_leg: FloatLegSpec;
  /**
   * Unique identifier for the swap.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * When present, enables margin calculation using SIMM or schedule-based
   * methodologies. For cleared swaps, specify clearing house in
   * `OtcMarginSpec::cleared()`.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for both legs.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the swap (Pay or Receive).
   */
  side: PayReceive;
}
/**
 * Specification for fixed rate legs in interest rate swaps.
 */
export interface FixedLegSpec {
  /**
   * Business day convention for payment dates.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * End date of the fixed leg.
   */
  end: DateWire;
  /**
   * End-of-month roll convention (default: false).
   */
  end_of_month?: boolean;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Payment lag in business days after period end (default: 0).
   */
  payment_lag_days?: number;
  /**
   * Fixed rate (e.g., 0.05 for 5%).
   */
  rate: DecimalWire;
  /**
   * Start date of the fixed leg.
   */
  start: DateWire;
  /**
   * Stub period handling rule.
   */
  stub?: StubKind;
}
/**
 * OTC derivative margin specification (ISDA CSA compliant).
 *
 * This is the standard margin specification for bilateral and cleared
 * OTC derivatives. It combines CSA terms with clearing-specific parameters.
 *
 * # Usage
 *
 * Attach this to any OTC derivative instrument that requires margining:
 * - Interest Rate Swaps (IRS)
 * - Credit Default Swaps (CDS)
 * - CDS Indices
 * - Total Return Swaps (TRS)
 */
export interface OtcMarginSpec {
  /**
   * Clearing status: bilateral or cleared through CCP
   */
  clearing_status: ClearingStatus;
  /**
   * Full CSA specification (for bilateral trades)
   *
   * For cleared trades, this represents the terms with the CCP.
   */
  csa: CsaSpec;
  /**
   * Explicit SIMM credit classification for credit-sensitive instruments.
   *
   * Required when a credit product uses `ImMethodology::Simm`; leave `None`
   * for non-credit instruments and non-SIMM margin methodologies.
   */
  simm_credit_classification?: SimmCreditClassification | null;
}
/**
 * Credit Support Annex specification (ISDA standard).
 *
 * The CSA governs the exchange of collateral between counterparties
 * for OTC derivatives. This specification captures all key commercial
 * terms needed for margin calculation and management.
 *
 * # ISDA Documentation
 *
 * This type represents terms from:
 * - ISDA 2016 Credit Support Annex for Variation Margin (VM CSA)
 * - ISDA 2018 Credit Support Annex for Initial Margin (IM CSA)
 *
 * # References
 *
 * - ISDA 2016 VM CSA: `docs/REFERENCES.md#isda-vm-csa-2016`
 * - ISDA 2018 IM CSA: `docs/REFERENCES.md#isda-im-csa-2018`
 * - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
 */
export interface CsaSpec {
  /**
   * Base currency for margin calculations.
   *
   * All exposures and collateral values are converted to this currency
   * for netting and comparison with thresholds.
   */
  base_currency: Currency;
  /**
   * Contractual business-day calendar for calls and settlements.
   */
  calendar_id: string;
  /**
   * Discount curve ID for collateral valuation.
   *
   * Cash collateral is typically discounted at OIS/RFR rates.
   * This curve should match the CSA's collateral interest rate.
   */
  collateral_curve_id: Id;
  /**
   * Eligible collateral schedule.
   *
   * Defines what collateral types are acceptable and associated haircuts.
   */
  eligible_collateral: EligibleCollateralSchedule;
  /**
   * CSA identifier (e.g., "USD-CSA-STANDARD", "COUNTERPARTY-XYZ-CSA")
   */
  id: string;
  /**
   * Initial margin parameters (optional).
   *
   * If None, no IM is exchanged (either not in scope for regulations
   * or trade is cleared).
   */
  im_params?: ImParameters | null;
  /**
   * Variation margin parameters.
   *
   * Governs daily mark-to-market collateral exchange.
   */
  vm_params: VmParameters;
}
/**
 * Eligible collateral schedule with haircuts.
 *
 * Defines the complete set of collateral types accepted under a CSA
 * or margin agreement, along with associated haircuts and constraints.
 */
export interface EligibleCollateralSchedule {
  /**
   * Default haircut for unlisted collateral (if accepted)
   *
   * If None, only explicitly listed collateral types are accepted.
   */
  default_haircut?: number | null;
  /**
   * List of eligible collateral types with haircuts
   */
  eligible: CollateralEligibility[];
}
/**
 * Single collateral eligibility entry.
 *
 * Defines eligibility criteria and haircut for a specific type of collateral.
 */
export interface CollateralEligibility {
  /**
   * Asset class
   */
  asset_class: CollateralAssetClass;
  /**
   * Concentration limit as fraction of total collateral (optional)
   *
   * E.g., 0.30 means max 30% of collateral can be this type.
   */
  concentration_limit?: number | null;
  /**
   * Additional FX haircut for currency mismatch (decimal)
   *
   * Applied when collateral currency differs from settlement currency.
   */
  fx_haircut_addon?: number;
  /**
   * Haircut as decimal (e.g., 0.02 = 2%)
   */
  haircut: number;
  /**
   * Remaining maturity constraints
   */
  maturity_constraints?: MaturityConstraints | null;
  /**
   * Minimum credit rating requirement (e.g., "A-", "BBB")
   *
   * If None, no rating constraint applies.
   */
  min_rating?: string | null;
}
/**
 * Maturity constraints for eligible collateral.
 *
 * Some CSAs restrict collateral based on remaining maturity to limit
 * duration risk in the collateral portfolio.
 */
export interface MaturityConstraints {
  /**
   * Maximum remaining years to maturity (if any)
   */
  max_remaining_years?: number | null;
  /**
   * Minimum remaining years to maturity (if any)
   */
  min_remaining_years?: number | null;
}
/**
 * Initial margin parameters.
 *
 * Initial margin is collateral posted to cover potential future exposure (PFE)
 * during the close-out period following a default. IM is required for
 * non-centrally cleared derivatives under BCBS-IOSCO rules.
 *
 * # Margin Period of Risk (MPOR)
 *
 * The MPOR determines the horizon over which PFE is calculated:
 * - Standard: 10 business days for bilateral derivatives
 * - Reduced: 5 days for certain liquid products
 */
export interface ImParameters {
  /**
   * IM calculation methodology.
   *
   * Options include SIMM, regulatory schedule, or CCP methodology.
   */
  methodology: ImMethodology;
  /**
   * Margin Period of Risk in business days.
   *
   * Standard is 10 days under BCBS-IOSCO. CCPs may use shorter periods.
   */
  mpor_days: number;
  /**
   * Minimum Transfer Amount for IM.
   *
   * Combined IM+VM MTA must not exceed €500,000 under BCBS-IOSCO.
   */
  mta: Money;
  /**
   * Whether IM must be held in a segregated account.
   *
   * Under BCBS-IOSCO, IM must be segregated with a third-party custodian
   * to protect it in case of the collecting party's insolvency.
   */
  segregated: boolean;
  /**
   * Group-level IM threshold allocated to this CSA by the caller.
   *
   * BCBS-IOSCO permits €50M aggregate threshold at group level.
   * Many large dealers operate with zero threshold by agreement.
   */
  threshold: Money;
}
/**
 * Variation margin parameters.
 *
 * These parameters govern the daily (or periodic) exchange of variation margin
 * under a CSA agreement. VM is exchanged to eliminate mark-to-market exposure.
 *
 * # ISDA CSA Standard Terms
 *
 * The 2016 VM CSA introduced standardized terms for variation margin:
 * - Zero threshold for in-scope entities
 * - Daily exchange with T+1 settlement
 * - Cash or highly liquid securities as collateral
 */
export interface VmParameters {
  /**
   * Margin call frequency.
   *
   * Under BCBS-IOSCO, daily margin exchange is required.
   */
  frequency: MarginTenor;
  /**
   * Independent Amount (IA) / Additional Margin.
   *
   * Fixed collateral amount required regardless of exposure.
   * Often used for credit enhancement or as a buffer.
   */
  independent_amount: Money;
  /**
   * Minimum Transfer Amount (MTA).
   *
   * Margin calls below MTA are not made. BCBS-IOSCO permits combined
   * IM+VM MTA up to €500,000 equivalent.
   */
  mta: Money;
  /**
   * Rounding increment for margin amounts.
   *
   * Margin calls are typically rounded to the nearest multiple of this amount.
   */
  rounding: Money;
  /**
   * Settlement lag in business days (T+n).
   *
   * Standard is T+1 for VM under 2016 VM CSA.
   */
  settlement_lag: number;
  /**
   * Threshold amount below which no margin is exchanged.
   *
   * Under BCBS-IOSCO rules for covered entities, VM threshold must be zero.
   * Legacy bilateral CSAs may have non-zero thresholds.
   */
  threshold: Money;
}
/**
 * Cross-currency floating-for-floating swap.
 *
 * Each leg owns its own dates, stub conventions, and calendar. The parent struct
 * only holds the instrument identity, notional exchange mode, and reporting currency.
 */
export interface XccySwap {
  /**
   * Allow a weekends-only calendar when either leg's `leg.calendar_id` is
   * missing or cannot be resolved.
   *
   * When `false` (default), missing calendars are treated as input errors.
   */
  allow_calendar_fallback?: boolean;
  /**
   * Attributes for instrument selection and tagging.
   */
  attributes: Attributes;
  /**
   * Unique identifier for this instrument.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * First leg.
   */
  leg1: XccySwapLeg;
  /**
   * Second leg.
   */
  leg2: XccySwapLeg;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Whether and when principal is exchanged.
   */
  notional_exchange?: NotionalExchange;
  /**
   * PV reporting currency (output currency of `value`/`npv`).
   */
  reporting_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * One floating leg of an XCCY swap.
 *
 * The leg's schedule, curves, spread, lags and compounding are a canonical
 * [`FloatLegSpec`]; the leg currency is `notional`'s currency. A reset lag of
 * `0` fixes on the business-day-adjusted accrual start; negative reset lags are rejected.
 */
export interface XccySwapLeg {
  /**
   * Floating-leg terms (curves, dates, frequency, spread in bp, lags,
   * calendars, compounding).
   */
  leg: FloatLegSpec;
  /**
   * Leg notional in the leg currency.
   */
  notional: Money;
  /**
   * Pay/receive direction for this leg.
   */
  side: PayReceive;
}
/**
 * Zero-coupon Inflation Swap instrument.
 *
 * Represents a zero-coupon inflation swap where one party pays a fixed real rate
 * and the other receives the cumulative inflation over the swap's life. At maturity:
 *
 * ```text
 * Inflation leg = Notional × [CPI(T_mat - Lag) / CPI(T_start - Lag) - 1]
 * Fixed leg     = Notional × [(1 + fixed_rate)^τ - 1]
 * ```
 *
 * # Market Conventions
 *
 * - **Lag**: Standard 3-month lag for US CPI/EUR HICP; 2-month for UK RPI
 * - **Day Count**: Standard fixed legs compound annually with 1/1 accrual per period
 * - **Business Day**: Payment dates adjusted per calendar; index observation typically unadjusted
 *
 * # Validation
 *
 * Call [`validate()`](Self::validate) to check structural invariants before pricing.
 */
export interface InflationSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Explicit Base CPI (reference index level at start with lag applied).
   * If not provided, it will be looked up/calculated from start date.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   * Defaults to `Following` if not specified.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier for payment date adjustment.
   * If not specified, payment dates are used unadjusted.
   */
  calendar_id?: Id | null;
  /**
   * Day count for accrual calculation (fixed leg compounding)
   */
  day_count: DayCount;
  /**
   * Discount curve identifier (quote currency)
   */
  discount_curve_id: Id;
  /**
   * Fixed real rate (as decimal)
   */
  fixed_rate: DecimalWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Inflation index identifier (e.g., US-CPI-U)
   */
  inflation_index_id: Id;
  /**
   * Contractual monthly publication, index base, seasonal basis, currency and release version.
   */
  inflation_series: InflationSeries;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly reference-index interpolation; no source default is used.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional in quote currency
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Trade side
   */
  side: PayReceive;
  /**
   * Start date of indexation
   */
  start_date: DateWire;
}
/**
 * Year-on-year (YoY) Inflation Swap instrument.
 *
 * Pays periodic inflation rates (CPI ratios over each period) versus a fixed rate.
 */
export interface YoYInflationSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Observed contractual reference CPI at start, with lag and interpolation
   * already applied. If absent, start CPI must resolve from market observations.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier for payment date adjustment.
   */
  calendar_id?: Id | null;
  /**
   * Day count for fixed leg accrual calculation
   */
  day_count: DayCount;
  /**
   * Discount curve identifier (quote currency)
   */
  discount_curve_id: Id;
  /**
   * Fixed rate (decimal)
   */
  fixed_rate: DecimalWire;
  /**
   * Payment frequency
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Inflation index identifier (e.g., US-CPI-U)
   */
  inflation_index_id: Id;
  /**
   * Contractual monthly publication, index base, seasonal basis, currency and release version.
   */
  inflation_series: InflationSeries;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly reference-index interpolation; no source default is used.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional in quote currency
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Trade side
   */
  side: PayReceive;
  /**
   * Start date of the first accrual period
   */
  start_date: DateWire;
}
/**
 * YoY inflation cap/floor instrument.
 */
export interface InflationCapFloor {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes: Attributes;
  /**
   * Business day convention for schedule and payments.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for accrual. Option quote time always uses ACT/365F.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Payment frequency (ignored for caplet/floorlet).
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Inflation index/curve identifier (e.g., US-CPI-U).
   */
  inflation_index_id: Id;
  /**
   * Contractual monthly publication, index base, seasonal basis, currency and release version.
   */
  inflation_series: InflationSeries;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit contractual monthly CPI interpolation; no source default is used.
   * Defaults to monthly step interpolation when neither source supplies it.
   */
  interpolation?: SeriesInterpolation | null;
  /**
   * Explicit contractual CPI observation lag; missing terms fail reference resolution.
   */
  lag?: InflationLag | null;
  /**
   * End date of the final inflation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in quote currency.
   */
  notional: Money;
  /**
   * Cap/floor type (cap, floor, caplet, floorlet). Caplet and floorlet price a
   * single period.
   */
  rate_option_type: RateOptionType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the first inflation period.
   */
  start_date: DateWire;
  /**
   * Strike (annualized, decimal).
   */
  strike: DecimalWire;
  /**
   * Schedule stub convention.
   */
  stub?: StubKind;
  /**
   * Volatility surface identifier.
   */
  vol_surface_id: Id;
  /**
   * Clock used by the volatility surface's annualized quotes. This is
   * independent of CPI publication policy; changing it requires matching
   * quotes, not merely relabelling the old surface.
   */
  volatility_expiry?: InflationVolatilityExpiry;
}
/**
 * Forward Rate Agreement instrument.
 *
 * A FRA is a forward contract on an interest rate. The holder receives
 * the difference between the realized rate and the fixed rate, paid at
 * the start of the interest period (FRA convention).
 *
 * # Direction Convention
 *
 * - `side = PayReceive::Receive`: Receive fixed rate, pay floating rate.
 *   When forward rate > fixed rate, PV is negative (you're paying more than receiving).
 * - `side = PayReceive::Pay`: Pay fixed rate, receive floating rate.
 *   When forward rate > fixed rate, PV is positive (you're receiving more than paying).
 *
 * # Side field
 *
 * Use `side` to indicate the fixed leg direction. If omitted in JSON,
 * deserialization defaults to `Pay`.
 */
export interface ForwardRateAgreement {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Day count convention for interest accrual
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Fixed rate (decimal, e.g., 0.05 for 5%)
   */
  fixed_rate: DecimalWire;
  /**
   * Optional business day convention for fixing date adjustment (default: ModifiedFollowing)
   */
  fixing_business_day_convention?: BusinessDayConvention | null;
  /**
   * Optional fixing calendar identifier for business day adjustment
   */
  fixing_calendar_id?: Id | null;
  /**
   * Rate fixing date. If `None`, inferred from `start_date - reset_lag_days` business days.
   */
  fixing_date?: DateWire | null;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Unique identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Business-day adjusted accrual end, exclusive.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Annual decimal fixing, eligible only once the benchmark has been published.
   */
  observed_fixing?: number | null;
  /**
   * Reset lag in business days (fixing to value date)
   */
  reset_lag_days: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the FRA: Pay means paying the fixed rate (receiving floating),
   * Receive means receiving the fixed rate (paying floating).
   */
  side?: PayReceive;
  /**
   * Business-day adjusted accrual start and upfront payment date.
   */
  start_date: DateWire;
}
/**
 * European swaption instrument
 *
 * # Exercise lifecycle boundary
 *
 * `Instrument::value` prices the option claim through expiry. At expiry it
 * returns model-free intrinsic value; after expiry it returns zero. For
 * physical settlement, trade lifecycle infrastructure must materialize the
 * delivered [`InterestRateSwap`] from `underlying_fixed_leg`,
 * `underlying_float_leg`, `notional`, and `option_type`. This instrument does
 * not retain an exercised swap position after expiry.
 */
export interface Swaption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Cash settlement annuity method (only used when settlement = Cash).
   *
   * - `CollateralizedCashPrice` (default): Actual collateral-discounted fixed-leg annuity
   * - `ParYield`: Legacy flat-yield cash annuity
   * - `IsdaParPar`: Legacy par-par annuity from the discount curve
   * - `ZeroCoupon`: Single discount to swap maturity
   */
  cash_settlement_method: CashSettlementMethod;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of underlying swap
   */
  notional: Money;
  /**
   * Option type (payer or receiver swaption)
   */
  option_type: OptionType;
  /**
   * Optional SABR volatility model parameters
   */
  sabr_params?: SabrParameters | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement method (physical or cash)
   */
  settlement: SettlementType;
  /**
   * Complete fixed leg of the underlying swap.
   */
  underlying_fixed_leg: FixedLegSpec;
  /**
   * Complete floating leg of the underlying swap.
   */
  underlying_float_leg: FloatLegSpec;
  /**
   * Explicit annual quote family. Shifted Black uses the active source displacement.
   */
  vol_model: VolatilityModel;
  /**
   * Volatility source ID for option pricing. A dated SABR cube needs an
   * ACT/365F expiry clock anchored at the valuation date.
   */
  vol_surface_id: Id;
}
/**
 * Data-only SABR parameters for one volatility-cube node.
 *
 * This type records calibrated market data. SABR evaluation, interpolation,
 * calibration, and convention conversion are owned by
 * `finstack-quant-models`.
 */
export interface SabrParameterData {
  /**
   * Initial volatility level, strictly positive.
   */
  alpha: number;
  /**
   * CEV exponent in the closed interval `[0, 1]`.
   */
  beta: number;
  /**
   * Volatility of volatility, nonnegative; zero is the deterministic-volatility limit.
   */
  nu: number;
  /**
   * Forward-volatility correlation in the open interval `(-1, 1)`.
   */
  rho: number;
  /**
   * Optional finite displacement applied to forward and strike.
   */
  shift?: number | null;
}
/**
 * Bermudan swaption with multiple exercise dates.
 *
 * A Bermudan swaption gives the holder the right to enter into an interest rate
 * swap at any of a set of predetermined exercise dates. This is the most common
 * type of exotic swaption in the market, used extensively for:
 *
 * - Callable bond hedging
 * - Mortgage prepayment risk management
 * - Structured product hedging
 *
 * # Pricing Methods
 *
 * Bermudan swaptions require numerical methods for pricing:
 * - **Hull-White Tree** (default): Industry standard, calibrated to swaption
 *   volatility. Official PV and risk use this path unless a caller selects
 *   [`finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F`].
 * - **LSMC**: Longstaff-Schwartz Monte Carlo, opt-in for path-dependent
 *   validation and model comparison.
 */
export interface BermudanSwaption {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Bermudan exercise schedule
   */
  exercise_schedule: BermudanSchedule;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of underlying swap
   */
  notional: Money;
  /**
   * Option type (payer = Call, receiver = Put)
   */
  option_type: OptionType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement method (physical or cash)
   */
  settlement: SettlementType;
  /**
   * Complete fixed leg of the underlying swap.
   */
  underlying_fixed_leg: FixedLegSpec;
  /**
   * Complete floating leg of the underlying swap.
   */
  underlying_float_leg: FloatLegSpec;
  /**
   * Volatility surface ID for calibration
   */
  vol_surface_id: Id;
}
/**
 * Bermudan exercise schedule specification.
 *
 * Defines the exercise dates and constraints for a Bermudan swaption.
 * Exercise dates are typically aligned with swap coupon dates.
 *
 * Each exercise date is the notification (decision) date on which the holder
 * elects to exercise, as in QuantLib's `BermudanExercise`; any contractual
 * notice period is already reflected in where the dates sit, so the schedule
 * carries no separate notice lag.
 */
export interface BermudanSchedule {
  /**
   * Exercise notification (decision) dates, sorted; typically one notice
   * period before the swap coupon dates they enter on.
   */
  exercise_dates: DateWire[];
  /**
   * Lockout period end (no exercise before this date)
   */
  lockout_end?: DateWire | null;
}
/**
 * Interest Rate Future instrument.
 *
 * Position size, multiplier, entry price and lifecycle dates live in the
 * shared [`ListedFutureTerms`]. `terms.multiplier` is the settlement-currency
 * value of one full price point per contract (`tick_value / tick_size`, e.g.
 * $2,500 for CME SR3), `terms.last_trading_date` is the last trading day and
 * `terms.settlement_date` is the date after which the position carries no
 * value (the last trading day for term-rate contracts, the reference-period
 * end for in-arrears overnight contracts).
 */
export interface InterestRateFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Reference-rate method defined by the exchange contract: `simple` (one
   * term fixing, e.g. EURIBOR / 3M Term), `simple_average` (calendar-day
   * weighted arithmetic average of overnight fixings, e.g. CME 1M SOFR /
   * Fed Funds) or `compounded_in_arrears` with zero lookback (daily
   * compounded overnight fixings, e.g. CME 3M SOFR). Other variants are
   * rejected by validation.
   */
  compounding: FloatingLegCompounding;
  /**
   * Contract specifications
   */
  contract_specs: FutureContractSpecs;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Optional overnight fixing calendar identifier.
   *
   * Required only when the contract currency has no registered standard
   * overnight calendar. Otherwise the currency standard is used.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Underlying rate fixing date.
   *
   * Defaults to `terms.last_trading_date` when omitted.
   */
  fixing_date?: DateWire | null;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Unique identifier
   */
  id: Id;
  /**
   * Optional rate-index identity keying the historical fixing series.
   *
   * When omitted, historical fixings use `forward_curve_id`. Fixing series
   * are looked up strictly as `FIXING:{id}` without alias fallback.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Rate period end date.
   *
   * Defaults to `period_start + contract_specs.delivery_months` months when omitted.
   */
  period_end?: DateWire | null;
  /**
   * Rate period start date.
   *
   * Defaults to 2 calendar days after fixing date when omitted.
   */
  period_start?: DateWire | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position, multiplier, price and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Normal-rate volatility surface for automatic term-rate convexity only.
   * Overnight automatic convexity instead requires explicit Hull-White
   * mean reversion and short-rate sigma in `instrument_pricing_overrides.model_config`.
   */
  vol_surface_id?: Id | null;
}
/**
 * Contract specifications for interest rate futures.
 *
 * Encapsulates exchange-defined contract parameters and optional convexity
 * adjustment for pricing.
 */
export interface FutureContractSpecs {
  /**
   * Optional pre-computed convexity adjustment (in rate terms).
   *
   * # Usage
   *
   * - `Some(0.0)`: Explicitly disable model-based adjustment (strict mode)
   * - `Some(x)`: Use fixed adjustment of `x` (e.g., from broker quote)
   * - `None`: Term futures use `vol_surface_id`; overnight futures use explicit
   *   `hw1f_mean_reversion` and `hw1f_sigma` in instrument model configuration.
   *
   * # Market Practice
   *
   * For calibration, use `Some(0.0)` and let the curve fitting process
   * implicitly absorb the convexity. For pricing with a pre-built curve,
   * either:
   * - Use a fixed adjustment from broker/vendor data
   * - Provide a volatility surface for model-based calculation
   */
  convexity_adjustment?: number | null;
  /**
   * Number of delivery months (e.g., 3 for quarterly contracts)
   */
  delivery_months: number;
  /**
   * Face value of one contract in currency units (e.g., $1,000,000 for
   * Eurodollar/SOFR futures)
   */
  face_value: number;
  /**
   * Tick size in price points (e.g., 0.0025 = 0.25bp for SOFR futures)
   */
  tick_size: number;
}
/**
 * Standardized position, multiplier, and lifecycle terms for a listed future.
 */
export interface ListedFutureTerms {
  /**
   * Number of exchange contracts. Fractional values are permitted for
   * portfolio aggregation but must be finite and strictly positive.
   */
  contracts: number;
  /**
   * Currency in which variation margin is paid.
   */
  currency: Currency;
  /**
   * Trade fill price in the same price-point units as the market mark.
   */
  entry_price: number;
  /**
   * Final date on which the contract trades.
   */
  last_trading_date: DateWire;
  /**
   * Settlement-currency value of one full price point per contract.
   */
  multiplier: number;
  /**
   * Long or short position direction.
   */
  position: Position;
  /**
   * Optional live exchange mark, in price points.
   */
  quoted_price?: number | null;
  /**
   * Cash or physical final settlement convention.
   */
  settlement?: ListedFutureSettlement;
  /**
   * Date on which final cash settlement is completed.
   */
  settlement_date: DateWire;
  /**
   * Optional official final settlement price, in price points.
   */
  settlement_price?: number | null;
}
/**
 * Option on an arbitrary interest-rate futures price.
 *
 * One instrument covers exchange-listed contracts and bilateral/OTC trades.
 * All economics are caller-supplied; no exchange symbol or contract definition
 * is embedded in the type.
 */
export interface InterestRateFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Shared contractual and pricing terms for an asset-owned option on a future.
 */
export interface FutureOptionTerms {
  /**
   * Number of option contracts.
   */
  contracts: number;
  /**
   * Premium, variation-margin, and settlement currency.
   */
  currency: Currency;
  /**
   * Day-count convention for option time and discount-rate inference.
   */
  day_count: DayCount;
  /**
   * Settlement-currency discount curve.
   */
  discount_curve_id: Id;
  /**
   * Recorded early-exercise or expiry observation. Required from expiry onward.
   */
  exercise?: FutureOptionExercise | null;
  /**
   * European or American exercise convention.
   */
  exercise_style: ExerciseStyle;
  /**
   * Contractual option expiry.
   */
  expiry: DateWire;
  /**
   * Current futures mark in the contract's price units.
   */
  futures_price: number;
  /**
   * Black-76 or normal quotation model.
   */
  model: FutureOptionModel;
  /**
   * Settlement-currency value of one underlying futures price point per contract.
   */
  multiplier: number;
  /**
   * Option trade or settlement reference price in option price points.
   *
   * Required for [`FutureOptionPremiumStyle::FuturesStyle`]. Set this to the
   * trade price for cumulative P&L since inception or to the preceding
   * official settlement price for one-day variation margin.
   */
  option_reference_price?: number | null;
  /**
   * Call or put payoff.
   */
  option_type: OptionType;
  /**
   * Long-holder or short-writer position.
   */
  position?: Position;
  /**
   * Up-front premium or futures-style variation-margin convention.
   */
  premium_style: FutureOptionPremiumStyle;
  /**
   * Cash payment or delivery of an underlying future.
   */
  settlement: FutureOptionSettlement;
  /**
   * Option strike in the same futures-price points.
   */
  strike: number;
  /**
   * Underlying futures identifier or descriptive label.
   */
  underlying: string;
  /**
   * Optional change in the underlying futures price, in price points, for
   * a one-basis-point increase in its mapped rate or yield risk factor.
   *
   * Rate-futures-option wrappers use this caller-supplied transform to
   * report DV01 without inferring economics from an exchange symbol.
   */
  underlying_price_change_per_bp?: number | null;
}
/**
 * Exercise or assignment observation for an option on a future.
 */
export interface FutureOptionExercise {
  /**
   * Exercise date. European options require this to equal contractual expiry.
   */
  date: DateWire;
  /**
   * Official underlying futures price used to determine exercise.
   */
  futures_price: number;
}
/**
 * Interest rate option instrument.
 *
 * Every caplet and floorlet is European and cash-settled; the contract has no
 * exercise-style or settlement election.
 *
 * # Pre-1.0 API evolution
 *
 * Compounded-RFR contractual terms and contractual spread are typed public
 * fields. Adding them is intentionally source-breaking for downstream exhaustive
 * struct literals; canonical constructors and the generated builder retain
 * backward-compatible defaults. Prefer those construction APIs for forward
 * compatibility.
 */
export interface CapFloor {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Schedule business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for schedule and roll conventions
   */
  calendar_id?: Id | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Forward curve identifier
   */
  forward_curve_id: Id;
  /**
   * Payment frequency for caps/floors
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Contractual index for coupon conventions, fixings and calibrated Hull-White parameters.
   * When omitted the projection curve identifier is also the contractual index.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * End date of underlying period
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Optional compounded-overnight coupon terms.
   *
   * `None` preserves the legacy term-index/simple-forward caplet contract.
   * Set this explicitly for caps on compounded SOFR, SONIA, €STR, or another
   * overnight RFR coupon.
   */
  overnight_coupon?: OvernightCouponConvention | null;
  /**
   * Optional dated premium paid by the cap/floor holder.
   *
   * A positive amount is an outflow from the holder and reduces NPV while
   * the payment date is strictly after `as_of`. The premium currency must
   * match the notional currency.
   *
   * @minItems 2
   * @maxItems 2
   */
  premium?: [DateWire, Money] | null;
  /**
   * Option type
   */
  rate_option_type: RateOptionType;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Contractual margin added to the referenced rate, in basis points (10 = 10bp).
   *
   * Term-index coupons add this spread after projecting the index. For
   * overnight coupons, [`OvernightSpreadCompounding`] determines whether it
   * is added after compounding or included in every daily factor.
   */
  spread_bp?: DecimalWire;
  /**
   * Start date of underlying period
   */
  start_date: DateWire;
  /**
   * Strike (as decimal, e.g., 0.05 for 5%)
   */
  strike: DecimalWire;
  /**
   * Schedule stub convention
   */
  stub?: StubKind;
  /**
   * Displacement shift for shifted-lognormal pricing (default: 0.0 = no shift).
   *
   * When `vol_type = ShiftedLognormal`, rates and strikes are shifted by this amount:
   * `F' = F + vol_shift`, `K' = K + vol_shift`.
   *
   * Typical values are 0.01–0.03 (1%–3%) to push rates into positive territory
   * in low-rate environments. A shift of 0.0 is equivalent to plain lognormal.
   *
   * **Validation**: Must be ≥ 0.0. The shifted forward `F + vol_shift` must be
   * positive for the Black model to be well-defined.
   */
  vol_shift?: number;
  /**
   * Volatility surface identifier
   */
  vol_surface_id: Id;
  /**
   * Volatility type convention (lognormal/Black or normal/Bachelier).
   *
   * **Critical**: This must match the convention of your vol surface data.
   * Using lognormal vol with a normal surface (or vice versa) will produce
   * incorrect prices.
   *
   * - `Auto` (default): follow source convention and displacement metadata.
   * - `Lognormal` requires unshifted Black quotes.
   * - `ShiftedLognormal` requires the exact configured displacement and
   *   positive shifted forward and strike.
   * - `Normal`: Bachelier model using normal quotes in decimal rate units;
   *   handles negative rates. Incompatible source conventions return errors.
   */
  vol_type?: CapFloorVolType;
}
/**
 * Contractual terms for an option on a compounded overnight RFR coupon.
 *
 * The shared [`FloatingLegCompounding`] type is reused so lookback,
 * observation-shift, and rate-cutoff semantics cannot drift from IRS pricing.
 * Payment and fixing calendars are separate because operational payment
 * delays need not use the index publication calendar.
 */
export interface OvernightCouponConvention {
  /**
   * Daily overnight compounding convention.
   */
  compounding: FloatingLegCompounding;
  /**
   * Calendar used for overnight observations and fixings.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Calendar used to apply the payment delay.
   */
  payment_calendar_id?: Id | null;
  /**
   * Payment lag in business days after the accrual end date.
   */
  payment_lag_days?: number;
  /**
   * Whether any contractual spread is compounded or added afterward.
   */
  spread_compounding?: OvernightSpreadCompounding;
}
/**
 * CMS (Constant Maturity Swap) swap instrument.
 *
 * One leg pays a CMS rate (the par swap rate for a reference tenor, e.g., 10Y)
 * observed on each fixing date, and the other leg pays a fixed or floating rate.
 *
 * The CMS rate requires a convexity adjustment because the CMS rate is not a
 * martingale under the payment measure. The adjustment depends on the correlation
 * between the CMS rate and the numeraire (annuity).
 *
 * # Reference
 *
 * Hagan, P. S. (2003). "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
 * *Wilmott Magazine*, March, 38-44. `docs/REFERENCES.md#hagan-2003-cms-convexity`
 */
export interface CmsSwap {
  /**
   * Accrual fractions for each CMS period.
   */
  accrual_fractions: number[];
  /**
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Optional cap on the CMS rate (decimal).
   */
  cms_cap?: number | null;
  /**
   * Explicit CMS benchmark fixing identifier used for historical fixings
   * (`FIXING:<cms_fixing_index_id>`), distinct from `forward_curve_id` and `index_id`.
   */
  cms_fixing_index_id?: Id | null;
  /**
   * Optional floor on the CMS rate (decimal).
   */
  cms_floor?: number | null;
  /**
   * Additive spread over the CMS rate in basis points (10 = 10bp).
   */
  cms_spread_bp?: DecimalWire;
  /**
   * Tenor of the CMS reference swap (e.g. 10Y); must be month- or year-based.
   */
  cms_tenor: Tenor;
  /**
   * Day count convention for CMS leg accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations.
   */
  discount_curve_id: Id;
  /**
   * Fixing dates for CMS rate observations.
   */
  fixing_dates: DateWire[];
  /**
   * Forward/projection curve ID for CMS rate projection.
   */
  forward_curve_id: Id;
  /**
   * Funding leg definition (fixed or floating).
   */
  funding_leg: FundingLeg;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying swap (e.g. `USD-SOFR-OIS`).
   * Required for USD CMS; legacy contracts must name their legacy index explicitly.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Payment dates for the CMS leg.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Pay direction: `Pay` means pay CMS leg, receive funding leg.
   */
  side: PayReceive;
  /**
   * Day count of the underlying swap fixed leg (overrides convention).
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying swap (overrides convention).
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Day count of the underlying swap floating leg (overrides convention).
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying swap (overrides convention).
   */
  swap_float_frequency?: Tenor | null;
  /**
   * Volatility surface ID for CMS convexity adjustment.
   */
  vol_surface_id: Id;
}
/**
 * Contractual dates and accrual fraction of one CMS funding coupon.
 */
export interface FundingPeriod {
  /**
   * Exclusive accrual end, independent of payment-date adjustment.
   */
  accrual_end: DateWire;
  /**
   * Inclusive accrual start, independent of the CMS observation date.
   */
  accrual_start: DateWire;
  /**
   * Positive year fraction measured using the funding leg day count.
   */
  accrual_year_fraction: number;
  /**
   * Contractual payment date after business-day adjustment.
   */
  payment_date: DateWire;
  /**
   * Floating index observation date; ignored for fixed funding.
   */
  reset_date: DateWire;
}
/**
 * CMS option instrument (cap/floor on CMS rates).
 */
export interface CmsOption {
  /**
   * Finite nonnegative accrual fractions for each period; zero gives a zero coupon.
   */
  accrual_fractions: number[];
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Explicit CMS benchmark fixing identifier used for historical fixings
   * (`FIXING:<cms_fixing_index_id>`), distinct from `forward_curve_id` and `index_id`.
   */
  cms_fixing_index_id?: Id | null;
  /**
   * Tenor of the CMS reference swap (e.g. 10Y); must be month- or year-based.
   */
  cms_tenor: Tenor;
  /**
   * Day count convention for the option accrual
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Observation/fixing dates for CMS rate
   */
  fixing_dates: DateWire[];
  /**
   * Forward/projection curve ID for CMS rate projection
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying swap (e.g. `USD-SOFR-OIS`).
   *
   * When set, provides default values for `swap_fixed_frequency`, `swap_float_frequency`,
   * `swap_fixed_day_count`, and `swap_float_day_count`. Individual fields still
   * override the convention when explicitly set. Required for USD CMS.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Option type (call or put on CMS rate)
   */
  option_type: OptionType;
  /**
   * Payment dates for each period (usually fixing date + lag or period end)
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike (fixed rate for CMS option)
   */
  strike: DecimalWire;
  /**
   * Day count convention of the underlying swap fixed leg (overrides convention if set)
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying swap (overrides convention if set)
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Optional day count convention of the underlying swap floating leg
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying swap (overrides convention if set)
   */
  swap_float_frequency?: Tenor | null;
  /**
   * Volatility surface ID for CMS rates
   */
  vol_surface_id: Id;
}
/**
 * Simple deposit instrument with optional quoted rate.
 *
 * Represents a single-period deposit where principal is exchanged
 * at start and principal plus interest at maturity.
 *
 * # Market Convention Fields
 *
 * The instrument supports optional settlement convention fields for proper
 * business-day adjusted cashflow generation:
 *
 * - `business_day_convention`: Business day convention for date adjustment (default: ModifiedFollowing)
 * - `calendar_id`: Holiday calendar identifier for business day logic (e.g., "nyse", "target")
 *
 * `start_date` is always the accrual start (spot) date. Callers holding a
 * trade date compute the spot date before building. When `calendar_id` is
 * set, `start_date` and `maturity` are adjusted by the business day
 * convention.
 */
export interface Deposit {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Business day convention for date adjustments.
   *
   * Used to adjust the effective start/end dates to valid business days.
   * Default: `ModifiedFollowing` (standard money market convention).
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for business day logic.
   *
   * Examples: "nyse", "target", "london", "tokyo".
   * When set, enables calendar-aware spot date and accrual date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention for interest accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve id used for valuation and par extraction.
   */
  discount_curve_id: Id;
  /**
   * Optional contractual simple rate r (annualised decimal, 0.045 = 4.5%) for the deposit.
   *
   * Note: `cashflow_schedule()` requires `fixed_rate` to be set. Leaving it as `None`
   * is only appropriate if the caller never requests cashflow generation/PV from
   * this instrument (e.g., constructing placeholders).
   */
  fixed_rate?: DecimalWire | null;
  /**
   * Unique identifier for the deposit.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity date of the deposit period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount of the deposit.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the deposit period.
   */
  start_date: DateWire;
}
/**
 * Repurchase Agreement instrument.
 */
export interface Repo {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Business day convention
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments
   */
  calendar_id?: Id | null;
  /**
   * Cash amount being lent/borrowed
   */
  cash_amount: Money;
  /**
   * Collateral specification
   */
  collateral: CollateralSpec;
  /**
   * Day count convention for interest calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for valuation
   */
  discount_curve_id: Id;
  /**
   * Haircut percentage (as decimal, e.g., 0.02 = 2%)
   */
  haircut: number;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity date of the repo
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Repo rate (annual, as decimal)
   */
  repo_rate: DecimalWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Start date of the repo
   */
  start_date: DateWire;
}
/**
 * Specification of collateral backing a repo.
 */
export interface CollateralSpec {
  /**
   * Type of collateral (general vs special)
   */
  collateral_type: CollateralType;
  /**
   * Identifier of the collateral security (for special collateral, the
   * special security itself).
   */
  instrument_id: Id;
  /**
   * Market value identifier in MarketContext (e.g., "BOND_ABC_PRICE")
   */
  market_value_id: Id;
  /**
   * Quantity/face value of collateral
   */
  quantity: number;
}
/**
 * Credit Default Swap instrument.
 *
 * # Market Standards & Citations (Week 5)
 *
 * ## ISDA Standards
 *
 * This implementation follows the **ISDA 2014 Credit Derivatives Definitions**:
 * - **Section 1.1:** General Terms and Credit Events
 * - **Section 3.2:** Fixed Payments (Premium Leg)
 * - **Section 3.3:** Floating Payments (Protection Leg)
 * - **Section 7.1:** Settlement Terms
 *
 * ## ISDA CDS Standard Model
 *
 * The pricing engine implements the **ISDA CDS Standard Model (2009)**:
 * - Quarterly premium payments (20th of Mar/Jun/Sep/Dec - IMM dates)
 * - ACT/360 day count
 * - Business-day rule and payment calendar from the region's record in the
 *   CDS convention registry (North America: Following on `usny`)
 * - Accrual-on-default included in premium leg
 * - Standard spot cash settles at T+3 business days and protection pays at default.
 *
 * ## Integration Method
 *
 * The standard clean model integrates default and accrual together over
 * civil days, splitting at intensity changes and interpolating log discount
 * factors. Explicit payment delays shift default-contingent cash flows
 * by the requested number of business days.
 *
 * ## References
 *
 * - ISDA 2014 Credit Derivatives Definitions `docs/REFERENCES.md#isda-2014-credit-definitions`
 * - "Modelling Single-name and Multi-name Credit Derivatives" by O'Kane (2008) `docs/REFERENCES.md#o-kane-2008`
 * - ISDA CDS Standard Model Implementation (Markit, 2009) `docs/REFERENCES.md#isda-cds-standard-model`
 * - Bloomberg CDSW / *The Bloomberg CDS Model* (DOCS 2057273)
 *   `docs/REFERENCES.md#bloomberg-cds-model`
 *
 * See unit tests and `examples/` for usage.
 */
export interface CreditDefaultSwap {
  /**
   * Additional attributes
   */
  attributes?: Attributes;
  /**
   * ISDA convention
   */
  convention: CdsConvention;
  /**
   * ISDA documentation clause for restructuring credit events.
   *
   * Controls which restructuring events trigger protection payments and
   * the maximum deliverable obligation maturity upon restructuring:
   *
   * - **Cr14** (Full Restructuring): All restructuring events trigger; no maturity cap.
   * - **Mr14** (Modified Restructuring): Restructuring triggers with 30-month maturity cap.
   * - **Mm14** (Modified-Modified Restructuring): Restructuring triggers with 60-month cap.
   * - **Xr14** (No Restructuring): Restructuring does not trigger protection.
   *
   * If `None`, the effective clause is derived from the CDS convention:
   * - `IsdaNa` / `IsdaAs` -> `Xr14` (no restructuring, North American / Asian standard)
   * - `IsdaEu` -> `Mm14` (modified-modified restructuring, European standard)
   *
   * See [`doc_clause_effective`](Self::doc_clause_effective) for resolution logic.
   */
  doc_clause?: CdsDocClause | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Whether scheduled premium and actual upfront payable on the valuation date
   * are still due. A booked trade must explicitly elect this boundary.
   */
  include_valuation_date_cashflows: boolean;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * For cleared CDS (e.g., via ICE Clear Credit), use
   * `OtcMarginSpec::cleared("ICE", Currency::USD, "USD-OIS")`. For bilateral
   * CDS, use `OtcMarginSpec::bilateral_simm(...)`; an explicit
   * `SimmCreditClassification` is required so CS01 is routed to the correct CQ sector
   * bucket or the credit non-qualifying risk class.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Premium leg specification
   */
  premium_leg: PremiumLegSpec;
  /**
   * Optional protection effective date for forward-starting CDS.
   *
   * When `Some(date)`, protection begins on the specified date rather than
   * the premium leg start date. This allows a CDS where premium accrues
   * from the original start date but credit protection only kicks in later.
   *
   * Must satisfy: `premium.start <= protection_effective_date <= premium.end`.
   *
   * When `None`, protection starts on the premium leg start date (standard CDS).
   */
  protection_effective_date?: DateWire | null;
  /**
   * Protection leg specification
   */
  protection_leg: ProtectionLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Buyer/seller perspective
   */
  side: PayReceive;
  /**
   * Upfront payment (Date, Money).
   *
   * The amount is defined as a payment from Protection Buyer to Protection Seller.
   * - If positive: Buyer pays Seller.
   * - If negative: Seller pays Buyer.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
  /**
   * Valuation presentation convention.
   *
   * Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
   * reproducing academic ISDA Standard Model literature.
   */
  valuation_convention?: CdsValuationConvention;
}
/**
 * Specification for CDS premium legs.
 */
export interface PremiumLegSpec {
  /**
   * Business day convention.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Holiday calendar identifier.
   */
  calendar_id?: Id | null;
  /**
   * Contractual running coupon in basis points (e.g., `100` = 1% per
   * annum, the standard CDX.NA.IG coupon; `500` for high yield).
   */
  coupon_bp: DecimalWire;
  /**
   * Contractual date regime of the premium schedule: `standard` CDS roll
   * dates or a `bespoke` schedule from `frequency` and `stub`.
   */
  date_regime: CdsDateRegime;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * End date of protection.
   */
  end: DateWire;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Start date of protection.
   */
  start: DateWire;
  /**
   * Stub convention of a bespoke schedule; the standard regime owns its
   * own stub.
   */
  stub?: StubKind;
}
/**
 * Specification for CDS protection legs.
 */
export interface ProtectionLegSpec {
  /**
   * Hazard curve identifier for default probabilities.
   */
  credit_curve_id: Id;
  /**
   * Recovery rate as a decimal fraction in `[0.0, 1.0)`.
   */
  recovery_rate: number;
  /**
   * Business days from default to protection payment. Standard CDS pay
   * at default (zero). A positive delay requires an explicit
   * `premium_leg.calendar_id` (use `"weekends_only"` for weekdays only).
   * Spot upfront and accrued cash settle independently.
   */
  settlement_delay: number;
}
/**
 * CDS Index instrument definition
 */
export interface CdsIndex {
  /**
   * Attributes for tagging and selection
   */
  attributes?: Attributes;
  /**
   * Optional list of constituents when using `IndexPricing::Constituents`
   */
  constituents?: CdsIndexConstituent[];
  /**
   * Regional ISDA convention
   */
  convention: CdsConvention;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Whether scheduled premium and actual upfront payable on the valuation date
   * are still due. A booked trade must explicitly elect this boundary.
   */
  include_valuation_date_cashflows: boolean;
  /**
   * Index factor (fraction of surviving notional since series inception)
   */
  index_factor: number;
  /**
   * Index name, e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx Europe"
   */
  index_name: string;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * CDS indices are typically cleared through ICE Clear Credit. Use
   * `OtcMarginSpec::cleared("ICE", Currency::USD, "USD-OIS")` for standard cleared
   * indices. Bilateral SIMM indices must attach an explicit
   * `SimmCreditClassification` rather than infer qualifying status from the
   * index name.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of the index
   */
  notional: Money;
  /**
   * Number of reference entities in the index pool.
   *
   * Required for portfolio-level analytics (e.g. jump-to-default) when
   * `constituents` is empty (`SingleCurve` mode), since each name is
   * `notional / N` of the original pool. Index pool sizes drift with
   * series — iTraxx Crossover has been 75 names only since Series 9,
   * and CDX.NA.HY membership varies — so this is supplied explicitly
   * rather than inferred from `index_name`. Standard presets populate
   * it via `CdsIndex::from_preset`; set it directly with
   * `with_num_constituents` for custom indices.
   */
  num_constituents?: number | null;
  /**
   * Premium leg specification (coupon schedule and discounting)
   */
  premium_leg: PremiumLegSpec;
  /**
   * Pricing aggregation mode
   */
  pricing: IndexPricing;
  /**
   * Protection leg specification (credit curve and settlement)
   */
  protection_leg: ProtectionLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Series number (e.g., 42)
   */
  series: number;
  /**
   * Confirmed exposure and cash state at valuation close for this series
   * and version. Required for valuation even at full exposure.
   */
  settlement?: CdsIndexSettlement | null;
  /**
   * Protection buyer/seller perspective
   */
  side: PayReceive;
  /**
   * Contractual upfront payment `(payment date, amount)` on the index
   * notional. A positive amount is paid by the protection buyer to the
   * seller; a negative amount by the seller to the buyer. It is
   * discounted from its payment date and dropped once that date is before
   * the valuation date.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
  /**
   * Valuation presentation convention.
   *
   * Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
   * reproducing academic ISDA Standard Model literature or dirty cash conservation.
   */
  valuation_convention?: CdsValuationConvention;
  /**
   * Version number within series
   */
  version: number;
}
/**
 * Constituent in a CDS index with weight and credit parameters.
 */
export interface CdsIndexConstituent {
  /**
   * Credit configuration for the issuer (includes hazard curve id and recovery)
   */
  credit: CreditParams;
  /**
   * A defaulted name has no future contingent exposure. Its confirmed
   * credit event belongs in the dated index settlement state.
   * Per O'Kane (2008) Ch. 7: "On default, the protection payment is settled and the
   * name is removed from the index. The index factor adjusts to reflect the reduced notional."
   */
  defaulted?: boolean;
  /**
   * Weight of the issuer in the index notional (e.g., 1/125.0 for CDX IG)
   */
  weight: number;
}
/**
 * Issuer/reference entity credit parameters.
 */
export interface CreditParams {
  /**
   * Credit curve identifier.
   */
  credit_curve_id: Id;
  /**
   * Recovery rate (`0.0` to `1.0`).
   */
  recovery_rate: number;
  /**
   * Reference entity (issuer being protected).
   */
  reference_entity: string;
}
/**
 * Resolved obligations and effective exposure on the attached series and version.
 */
export interface CdsIndexSettlement {
  /**
   * Valuation close for the instrument's factor, roster and obligations.
   */
  as_of: DateWire;
  /**
   * Eligible earned coupons as payment date and signed buyer cash.
   * Provide a zero amount to confirm no entitlement on an eligible date.
   */
  earned: [DateWire, Money][];
  /**
   * All named exits, or the confirmed events on an aggregate index.
   * An empty list explicitly confirms no exits or unpaid event cash.
   */
  events: IndexEvent[];
}
/**
 * One confirmed exit with its unique event identity.
 */
export interface IndexEvent {
  /**
   * Actual settlement state. All monetary amounts use buyer cash signs.
   */
  cash: IndexEventCash;
  /**
   * Effective exit date no later than valuation close.
   */
  effective: DateWire;
  /**
   * Stable nonempty credit-event identifier within this series.
   */
  id: string;
  /**
   * Exited original member, required for a named roster.
   */
  reference_entity?: string | null;
}
/**
 * Synthetic credit-index tranche with explicit coverage, coupon and settlement terms.
 */
export interface CdsTranche {
  /**
   * Attachment point in percent (e.g., 0.0 for equity)
   */
  attach_pct: number;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Contract's selected dependence law, used across valuation and risk.
   */
  copula: TrancheCopula;
  /**
   * Running coupon in basis points (e.g., 100 = 1.00%)
   */
  coupon_bp: number;
  /**
   * Original-pool loss and recovery increments by recognition date. An empty history is pristine.
   */
  credit_events: TrancheCreditEvent[];
  /**
   * Credit index identifier for pool composition, marginal defaults and base correlation.
   */
  credit_index_id: Id;
  /**
   * Detachment point in percent (e.g., 3.0 for 0-3% tranche)
   */
  detach_pct: number;
  /**
   * Discount curve identifier (by quote currency)
   */
  discount_curve_id: Id;
  /**
   * First civil day on which the contract covers loss.
   */
  first_covered_day: DateWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Index name (e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx EUR")
   */
  index_name: string;
  /**
   * Published version of this index series, starting at one.
   */
  index_version: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity date of the tranche
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount of the tranche
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Explicit premium schedule, including the original accrual anchor.
   */
  schedule: TrancheSchedule;
  /**
   * Series number (e.g., 37)
   */
  series: number;
  /**
   * Protection payment, quote, entitlement and numerical terms.
   */
  settlement: TrancheSettlement;
  /**
   * Tranche side, as on CDS and CdsIndex: `pay` buys protection (pays the
   * running premium), `receive` sells protection (receives the premium).
   */
  side: PayReceive;
  /**
   * Optional upfront payment (date, amount). Positive means paid by protection buyer.
   *
   * @minItems 2
   * @maxItems 2
   */
  upfront?: [DateWire, Money] | null;
}
/**
 * Recognized principal loss and recovery at the close of one credit event date.
 */
export interface TrancheCreditEvent {
  /**
   * Recognition date. The change affects opening outstanding the following day.
   */
  date: DateWire;
  /**
   * Original-roster issuer IDs exiting a named pool on this date. Empty for a homogeneous pool.
   */
  exited_issuers: string[];
  /**
   * Incremental recognized loss as a fraction of original pool principal.
   */
  loss: number;
  /**
   * Incremental recovered principal as a fraction of original pool principal.
   */
  recovered: number;
}
/**
 * One contractual coupon slice, retaining its original day-count inputs.
 */
export interface TrancheSlice {
  /**
   * Complete coupon day-count context, including original stub references.
   */
  context: DayCountContextState;
  /**
   * Convention for daily cumulative accrual.
   */
  day_count: DayCount;
  /**
   * Exclusive accrual endpoint.
   */
  end: DateWire;
  /**
   * Actual payment date, on or after the last accrual day.
   */
  payment: DateWire;
  /**
   * First accrual day, inclusive.
   */
  start: DateWire;
}
/**
 * Contractual settlement elections, confirmed claims and numerical limits.
 */
export interface TrancheSettlement {
  /**
   * Explicit earned and confirmed payment state.
   */
  claims: TrancheClaims;
  /**
   * Include eligible unpaid same-day cash at unit discount.
   */
  include_today: boolean;
  /**
   * Bounded projection controls.
   */
  limits: TrancheLimits;
  /**
   * Payment convention for modeled protection.
   */
  protection: ProtectionSettlement;
  /**
   * Basis of the residual running quote.
   */
  quote: TrancheQuoteBasis;
}
/**
 * Confirmed entitlement with an authenticated payment state.
 */
export interface TrancheClaim {
  /**
   * Exact full obligation, positive when received by the protection buyer.
   */
  amount: Money;
  /**
   * Actual due date, including any confirmed resolution of overdue cash.
   */
  due: DateWire;
  /**
   * Nonempty identifier unique among components and net settlements.
   */
  id: string;
  /**
   * Reference to the coupon, event, upfront or replaced components.
   */
  kind: TrancheClaimKind;
  /**
   * Payment state at the confirmed close.
   */
  payment: TranchePayment;
}
/**
 * Limits for one complete dated loss and recovery projection.
 */
export interface TrancheLimits {
  /**
   * Positive adjacent rounding step in original-pool fractions.
   */
  grid_step: number;
  /**
   * Positive adaptive bisection depth.
   */
  max_depth: number;
  /**
   * Aggregate number of factor evaluations across all dates and legs.
   */
  max_factor_evaluations: number;
  /**
   * Aggregate number of finite-pool visits across dates and legs.
   */
  max_state_visits: number;
  /**
   * Positive tolerance per loss or recovery fraction of original tranche notional.
   */
  normalized_tolerance: number;
}
/**
 * Credit option instrument (option on CDS spread or clean index price)
 *
 * The public pricing surface supports European options with cash or
 * physical settlement. Both use the same live cash-equivalent quadrature.
 * At expiry and later the holder must provide a confirmed outcome. The
 * physical exercise cash includes accrued and the delivered trade remains
 * in the option value until transfer. The pricer never infers a fixing.
 */
export interface CdsOption {
  /**
   * Additional attributes
   */
  attributes?: Attributes;
  /**
   * Contractual running coupon `c` of the underlying CDS, in basis points
   * (e.g., `100` for the standard CDX.NA.IG coupon, `500` for the
   * standard CDX.NA.HY coupon). When `None`, the synthetic underlying
   * CDS uses `strike` as its running coupon — the appropriate single-name
   * default when the trade is struck at the underlying spread. For
   * index options supply the coupon explicitly.
   */
  coupon_bp?: DecimalWire | null;
  /**
   * Credit curve identifier
   */
  credit_curve_id: Id;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Payment date of the exercise proceeds, defaulting to legal expiry.
   * Must be on or after expiry and before CDS maturity. Discounting uses
   * this date; spread variance ends at legal expiry.
   */
  exercise_settlement_date?: DateWire | null;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Current index factor `f` at valuation: the surviving fraction of the
   * original index notional, in `[0, 1]`. Zero requires a non-knockout index. Defaults to `1.0` (no settled
   * defaults) and scales the notional only when `underlying_is_index`.
   * See [`Self::strike_index_factor`] for the original factor at inception.
   */
  index_factor?: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Whether the option knocks out if the underlying defaults before
   * exercise. This is contract-specific; new instruments default to
   * no-knockout and legacy single-name books can opt in explicitly.
   */
  knockout?: boolean;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Number of names in the original index pool, for an index option only.
   * Each name is `1 / num_constituents` of the original notional.
   * `jump_to_default` needs it to default one name; pricing does not read
   * it. Omit for a single name.
   */
  num_constituents?: number | null;
  /**
   * Option type (Call = right to buy protection, Put = right to sell protection)
   */
  option_type: OptionType;
  /**
   * Confirmed exercise, delivery or earlier default replacing live pricing.
   */
  outcome?: CdsOptionOutcome | null;
  /**
   * Convention used to select the synthetic underlying CDS accrual start
   * when `underlying_start_date` is not explicitly supplied.
   */
  protection_start_convention?: ProtectionStartConvention;
  /**
   * Realized (settled) cumulative index loss from option inception to
   * valuation date, as a decimal fraction of the original index notional
   * in `[0, 1]`. Defaults to `0.0`.
   *
   * Exercise-entitled loss cannot exceed the decrease in the index
   * factor since inception. Single-name options must leave this at zero.
   */
  realized_loss?: number;
  /**
   * Recovery rate assumption
   */
  recovery_rate: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type
   */
  settlement: SettlementType;
  /**
   * Spread-to-cash mapping, variance clock and risk quotation convention.
   * Non-knockout indices default to CDX market quotes. Single names
   * and knockout contracts default to full dated CDS valuation.
   */
  spread_model?: CdsOptionSpreadModel | null;
  /**
   * Typed option strike: a decimal forward spread (`{"spread": "0.0325"}`)
   * or a clean price in percentage points (`{"clean_price_pct": "107.0"}`).
   */
  strike: CdsOptionStrike;
  /**
   * Original surviving fraction `f0` at strike inception, in
   * `[index_factor, 1]`. Required for both strike types on indices.
   * It scales contractual exercise cash and stays fixed after defaults.
   * Omit for a single name.
   */
  strike_index_factor?: number | null;
  /**
   * Convention used by the underlying CDS contract.
   *
   * This controls the CDS schedule, settlement lag, business day convention,
   * and other market-standard mechanics used when deriving forward spread and
   * risky annuity for the option's underlying.
   */
  underlying_convention?: CdsConvention;
  /**
   * If true, the underlying is a CDS index; else single-name CDS.
   *
   * A non-knockout index includes expected front-end loss in the
   * calibration target. For a single name, any protection on a default
   * before expiry is a separate contingent payment to the payer.
   */
  underlying_is_index?: boolean;
  /**
   * Underlying CDS maturity date
   */
  underlying_maturity: DateWire;
  /**
   * Underlying CDS accrual-effective date used for forward spread and risky
   * annuity. Bloomberg CDSO can quote a standard CDS effective date before
   * option expiry; in that case premium accrues from this date while
   * protection starts at expiry.
   */
  underlying_start_date?: DateWire | null;
  /**
   * Volatility surface identifier
   */
  vol_surface_id: Id;
}
/**
 * Simple equity (spot) instrument.
 *
 * Represents a spot equity position that can be priced using market data.
 * The price can come from direct market quotes or be computed from
 * underlying fundamentals.
 */
export interface Equity {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Currency in which the equity is quoted
   */
  currency: Currency;
  /**
   * Discount curve ID for pricing
   */
  discount_curve_id: Id;
  /**
   * Optional discrete cash dividends `(ex_date, amount)` for single-name forwards.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Market-scalar id of the unitless continuous dividend yield (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield.
   */
  div_yield_id?: Id | null;
  /**
   * Unique identifier for the equity
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Optional number of shares held (defaults to 1 if not specified).
   */
  quantity?: number | null;
  /**
   * Optional quoted spot price per share in `currency`. When set it wins
   * over the `spot_id` market lookup.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the spot price per
   * share. Required unless `quoted_spot` is set; no id is ever derived from
   * the ticker or instrument id.
   */
  spot_id?: Id | null;
  /**
   * Ticker symbol (e.g., "AAPL", "MSFT")
   */
  ticker: string;
}
/**
 * Equity option instrument
 */
export interface EquityOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Model year fraction for volatility, dividend carry and exercise times; defaults to ACT/365F. Discount factors retain the curve's own date convention.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional discrete dividend schedule for more accurate pricing.
   *
   * Positive per-share cash amounts in increasing ex-date order.
   * This dated pair represents payment on the ex date. Spot at the
   * valuation date and the expiry payoff both use the ex phase.
   *
   * European Black subtracts the present value of future cash through
   * expiry from spot and uses zero yield for that cash approximation.
   * American and Bermudan trees keep every supplied future amount in
   * the reserve, through the later of expiry and the final ex date.
   * Cash after expiry remains in terminal spot and reduces the
   * effective Leisen–Reimer strike. Yield is residual to these amounts.
   *
   * # Reference
   *
   * - Haug, Haug, Lewis (2003). "Back to Basics: a new approach to the
   *   discrete dividend problem"
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Optional continuous dividend yield identifier.
   *
   * The dividend yield should be a unitless scalar representing the annualized
   * continuous dividend yield (e.g., 0.02 for 2%). This is used in the BSM model
   * as the `q` parameter: `d1 = (ln(S/K) + (r - q + σ²/2)T) / (σ√T)`.
   *
   * # Semantics by value
   *
   * - **`Some(id)`** — the lookup MUST succeed. A missing market scalar
   *   (or a non-unitless type) returns a hard error rather than silently
   *   defaulting to zero, preventing market-data configuration errors
   *   from quietly distorting P&L.
   * - **`None`** — there is *no implicit default curve*. The pricer treats
   *   the underlying as having **zero continuous dividend yield**. This is
   *   correct for non-dividend-paying single stocks; for index options
   *   (typically ~2% yield) callers should set `div_yield_id` explicitly.
   *
   * With live cash distributions, American and Bermudan lattices require
   * this yield to exclude the scheduled cash. European Black pricing uses
   * the discounted-cash adjustment and sets the yield to zero.
   */
  div_yield_id?: Id | null;
  /**
   * Observed exercise or expiry state.
   *
   * Required from expiry onward. It fixes cash-settled intrinsic value or
   * identifies a physical-delivery obligation through its settlement date.
   */
  exercise?: EquityOptionExercise | null;
  /**
   * Exercise schedule for Bermudan options.
   *
   * Required when `exercise_style` is `Bermudan`. Each date represents a time
   * at which early exercise is permitted. Dates before as_of or after expiry
   * are filtered out automatically.
   * A date-only Bermudan opportunity is exercised on the ex-dividend stock when dates coincide.
   */
  exercise_dates?: DateWire[] | null;
  /**
   * Exercise style. American exercise includes both sides of an interior cash-dividend transfer.
   */
  exercise_style?: ExerciseStyle;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash)
   */
  settlement?: SettlementType;
  /**
   * Equity spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price
   */
  strike: number;
  /**
   * Underlying equity ticker symbol
   */
  underlying_ticker: string;
  /**
   * Strike-indexed Black volatility surface with an expiry clock anchored on the valuation date.
   */
  vol_surface_id: Id;
}
/**
 * Observed exercise or expiry state for an equity option.
 *
 * From `date` onward the option pricer uses this fixed lifecycle state rather
 * than re-running the live option model. Cash settlement fixes the intrinsic
 * payoff from `spot`; physical settlement retains the marked delivery
 * obligation until `settlement_date`.
 */
export interface EquityOptionExercise {
  /**
   * Exercise date, or the expiry observation date for an unexercised option.
   */
  date: DateWire;
  /**
   * Whether the option was exercised or automatically assigned.
   */
  exercised: boolean;
  /**
   * Contractual cash-payment or physical-delivery date.
   */
  settlement_date: DateWire;
  /**
   * Observed underlying level used to determine the fixed cash payoff.
   */
  spot: number;
}
/**
 * Lookback option instrument.
 *
 * # Monitoring Convention
 *
 * This instrument uses **continuous monitoring** for analytical pricing. Real-world
 * lookback options are typically monitored discretely (daily closes). The continuous
 * formulas provide an upper bound; for accurate discrete pricing, use Monte Carlo.
 *
 * See module-level documentation for details on discrete monitoring adjustments.
 *
 * # Observed Extrema
 *
 * For seasoned options (where some monitoring has already occurred), provide:
 * - `observed_min`: Minimum spot observed so far (for floating calls / fixed puts)
 * - `observed_max`: Maximum spot observed so far (for floating puts / fixed calls)
 *
 * Without elapsed history, continuous pricing requires `monitoring_start`
 * equal to the valuation date. Discrete eligibility comes from the schedule.
 */
export interface LookbackOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Terminal underlying fixing observed at expiry, in the same quote units
   * as `strike`.
   *
   * Required when valuing after expiry so the realized payoff cannot move
   * with a later market spot snapshot. At expiry itself, the current market
   * spot is treated as the terminal fixing when this field is absent.
   */
  expiry_fixing?: number | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Lookback type (fixed or floating strike)
   */
  lookback_type: LookbackType;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contractual monitoring of the path extremum.
   *
   * `continuous` (default) prices with the Goldman-Sosin-Gatto closed form.
   * `discrete` observes the extremum only on the strictly increasing
   * `observation_dates` (no later than expiry) and prices by Monte Carlo.
   */
  monitoring?: Monitoring;
  /**
   * Date of the first continuous observation. An absent date requires
   * an observed prior extremum. Discrete monitoring uses its own schedule.
   */
  monitoring_start?: DateWire | null;
  /**
   * Observed maximum underlying level since inception, in the same quote
   * units as `strike` (required for Floating Put / Fixed Call once seasoned).
   */
  observed_max?: number | null;
  /**
   * Observed minimum underlying level since inception, in the same quote
   * units as `strike` (required for Floating Call / Fixed Put once seasoned).
   */
  observed_min?: number | null;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price (None for floating strike lookbacks)
   */
  strike?: number | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Variance swap instrument.
 *
 * A variance swap is a forward contract on realized variance with payoff:
 * ```text
 * Payoff = Notional_variance × (σ²_realized - K²_variance)
 * ```
 *
 * # Notional Conventions
 *
 * Variance swaps use **variance notional** (in variance units), not vega notional.
 * The notional scales variance expressed in decimal-squared units.
 *
 * ## Variance Notional vs Vega Notional
 *
 * Traders often quote positions in **vega notional** (sensitivity to 1% vol change).
 * The conversion between notional types is:
 *
 * ```text
 * Notional_variance = Notional_vega / (2 × σ_strike × 0.01)
 * ```
 *
 * where `σ_strike` is the strike volatility (square root of strike variance).
 *
 * ### Example
 *
 * For a variance swap with strike vol of 20% (strike variance = 0.04):
 * - Vega notional of $100,000 → Variance notional = $100,000 / (2 × 0.20 × 0.01) = $25,000,000
 * - If realized variance is 0.05 (22.4% vol) vs strike 0.04:
 *   - Payoff = $25,000,000 × (0.05 - 0.04) = $250,000
 *
 * # Realized Variance Calculation
 *
 * Uses **log returns** (not simple returns) per market standard:
 * ```text
 * σ²_realized = (252/N) × Σ [ln(S_i / S_{i-1})]²
 * ```
 *
 * where 252 is the standard trading days per year for equity markets.
 *
 * # References
 *
 * - Demeterfi, K. et al. (1999). "More Than You Ever Wanted to Know About Volatility Swaps." `docs/REFERENCES.md#demeterfi-1999-volatility-swaps`
 * - Carr, P. & Madan, D. (1998). "Towards a Theory of Volatility Trading."
 */
export interface VarianceSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Series ID for close prices. Defaults to `spot_id` when absent.
   */
  close_series_id?: string | null;
  /**
   * Day count convention for time calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Optional unitless continuous dividend-yield scalar id (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield.
   */
  div_yield_id?: Id | null;
  /**
   * Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  high_series_id?: string | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  low_series_id?: string | null;
  /**
   * Contractual end of the observation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Amount in settlement currency per 1.0 of annualized decimal variance.
   */
  notional: Money;
  /**
   * Business-day convention applied to observation dates.
   */
  observation_business_day_convention?: BusinessDayConvention;
  /**
   * Exchange/fixing calendar used for every realized-variance observation.
   */
  observation_calendar_id: Id;
  /**
   * Preserve month-end rolls for month/year observation frequencies.
   */
  observation_end_of_month?: boolean;
  /**
   * Observation frequency
   */
  observation_frequency: Tenor;
  /**
   * Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  open_series_id?: string | null;
  /**
   * Evidence of payment or the remaining claim.
   */
  payment: VariancePayment;
  /**
   * Contractual closing fixing immediately before the first Yang–Zhang target bar.
   * Resolved exactly in the same close series as the target bars.
   */
  previous_close_date?: DateWire | null;
  /**
   * Official observation authority and dated publication phase. Live pricing
   * and simulated closes require raw levels. Adjusted histories support
   * realized statistics and settlement when their basis matches exactly.
   */
  publication: VariancePublication;
  /**
   * Contractual estimator for annualized realized variance.
   */
  realized_var_method: RealizedVarMethod;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Contractual payment date on or after the last adjusted observation.
   */
  settlement_date: DateWire;
  /**
   * Pay/receive variance
   */
  side: PayReceive;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the underlying spot
   * level. It is also the default close-price series id.
   */
  spot_id: Id;
  /**
   * Start date of observation period
   */
  start_date: DateWire;
  /**
   * Annualized strike variance in squared decimal units. A 20% volatility strike is 0.04.
   */
  strike_variance: number;
  /**
   * Trading days per year used to annualise daily realized variance.
   *
   * A contract term of the variance-swap confirmation: daily observations
   * are annualised by `trading_days_per_year / observation_frequency.count()`.
   * Must be finite and positive. Defaults to
   * [`finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR`] (252).
   */
  trading_days_per_year?: number;
  /**
   * Underlying symbol (equity/index). A label only; market data is read
   * through `spot_id`, `vol_surface_id` and `div_yield_id`.
   */
  underlying_ticker: string;
  /**
   * Volatility surface used to replicate the unobserved variance.
   */
  vol_surface_id: Id;
}
/**
 * Contractual fixing identity with the event state at the valuation cutoff.
 */
export interface VariancePublication {
  /**
   * Date for which the intraday release state is known.
   */
  as_of: DateWire;
  /**
   * Required level basis including adjustments.
   */
  basis: string;
  /**
   * Publication phase applicable only to observations dated `as_of`.
   */
  phase: VariancePhase;
  /**
   * Required administrator of the fixing series.
   */
  source: string;
  /**
   * Required revision of the publication.
   */
  version: string;
}
/**
 * Volatility Index Future instrument.
 *
 * Represents a futures contract on a volatility index such as VIX, VXN,
 * or VSTOXX. These contracts provide exposure to expected future volatility.
 * Position size, multiplier, entry price and lifecycle dates live in the
 * shared [`ListedFutureTerms`]; `terms.settlement_price` is the official
 * Special Opening Quotation (SOQ) in index points.
 */
export interface VolatilityIndexFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Unique identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.multiplier` is the
   * settlement-currency value of one index point ($1,000 for CBOE VIX),
   * `terms.entry_price` is the trade price in index points and
   * `terms.settlement_date` is the SOQ date on which the final settlement
   * price is fixed.
   */
  terms: ListedFutureTerms;
  /**
   * Volatility index forward curve identifier.
   */
  vol_index_curve_id: Id;
}
/**
 * Exchange-listed option on a volatility-index futures contract.
 */
export interface VolatilityIndexFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * FX Spot instrument (1 unit of `base` priced in `quote`).
 *
 * Represents the spot exchange rate between two currencies following
 * standard market quoting conventions (base/quote or CCY1/CCY2).
 *
 * # Quote Convention
 *
 * The rate is interpreted as: **1 unit of base = rate units of quote**
 *
 * For example, if `base = EUR`, `quote = USD`, and `quoted_spot = 1.10`:
 * - 1 EUR = 1.10 USD
 * - This is the "EUR/USD" rate
 *
 * # Settlement
 *
 * An explicit `settlement_date` is the actual value date, used as given.
 * Otherwise the settlement date is `as_of` plus `settlement_days` business
 * days on the joint base/quote calendar, and both the lag and both
 * calendars are required: there is no pair lag table, implicit `usny` or
 * weekends-only fallback (record CORE-CONVENTIONS-011 #5, #6).
 *
 * See module-level documentation for comprehensive FX quoting conventions.
 */
export interface FxSpot {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for joint calendar settlement adjustment.
   *
   * Per market convention, FX settlement uses the joint calendar of both currencies.
   * A date is a good business day only if it's valid in both calendars.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (the currency being priced)
   */
  base_currency: Currency;
  /**
   * Optional quote-currency discount curve for PV-ing the settlement
   * cashflow. When absent the settlement amount is reported undiscounted
   * (a 1–2 day effect for standard spot lags).
   */
  domestic_discount_curve_id?: Id | null;
  /**
   * Unique identifier for the FX pair
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Optional quote currency calendar for joint calendar settlement adjustment.
   *
   * Per market convention, FX settlement uses the joint calendar of both currencies.
   * A date is a good business day only if it's valid in both calendars.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (the currency used for pricing)
   */
  quote_currency: Currency;
  /**
   * Optional quoted FX spot rate (quote per base); `None` reads the FxMatrix.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Actual settlement (value) date, used as given; when set,
   * `settlement_days` is ignored.
   */
  settlement_date?: DateWire | null;
  /**
   * Contractual spot lag in business days on the joint calendar, required
   * when `settlement_date` is not provided.
   */
  settlement_days?: number | null;
}
/**
 * FX Swap instrument definition
 */
export interface FxSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for spot/settlement adjustment metadata.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (foreign)
   */
  base_currency: Currency;
  /**
   * Domestic discount curve id (quote currency)
   */
  domestic_discount_curve_id: Id;
  /**
   * Far leg settlement date (forward leg)
   */
  far_date: DateWire;
  /**
   * Optional far leg FX rate (quote per base). If absent, use the market
   * outright forward from the valuation date to far settlement.
   */
  far_rate?: number | null;
  /**
   * Foreign discount curve id (base currency)
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Near leg settlement date (spot leg)
   */
  near_date: DateWire;
  /**
   * Optional near leg FX rate (quote per base). If absent, use the market
   * outright forward from the valuation date to near settlement.
   */
  near_rate?: number | null;
  /**
   * Notional amount in base currency (exchanged on near, reversed on far)
   */
  notional: Money;
  /**
   * Optional quote currency calendar for spot/settlement adjustment metadata.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (domestic)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * FX forward (outright forward) instrument.
 *
 * Represents a commitment to exchange one currency for another at a specified
 * future date at a predetermined rate. The position is long base currency
 * (foreign) and short quote currency (domestic).
 *
 * # Pricing
 *
 * Forward value is calculated using covered interest rate parity:
 * ```text
 * F_market = S × DF_foreign(T) / DF_domestic(T)
 * PV = notional × (F_market - F_contract) × DF_domestic(T)
 * ```
 * where:
 * - S = spot FX rate (from FxMatrix or quoted_spot)
 * - DF_foreign(T) = discount factor in base currency to maturity
 * - DF_domestic(T) = discount factor in quote currency to maturity
 * - F_contract = contract_rate (if provided, else F_market for at-market forward)
 */
export interface FxForward {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar for business day adjustment.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (foreign currency, numerator of the pair).
   */
  base_currency: Currency;
  /**
   * Contract forward rate (quote per base). If None, valued at-market.
   */
  contract_rate?: number | null;
  /**
   * Domestic (quote currency) discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Foreign (base currency) discount curve ID.
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity/settlement date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Optional quote currency calendar for business day adjustment.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (domestic currency, denominator of the pair, PV currency).
   */
  quote_currency: Currency;
  /**
   * Optional spot rate override (quote per base). If None, source from FxMatrix.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Basis of the selected spot quote, held fixed across reprices.
   */
  spot_basis: FxSpotBasis;
}
/**
 * Non-Deliverable Forward (NDF) instrument.
 *
 * Represents a cash-settled forward contract on a restricted currency pair.
 * The position is long base currency (restricted) and short settlement currency.
 *
 * # Quote Convention
 *
 * NDFs support two quote conventions via the `quote_convention` field:
 *
 * - **BasePerSettlement** (default): Rate quoted as base per settlement (e.g., 7.25 CNY/USD)
 * - **SettlementPerBase**: Rate quoted as settlement per base (e.g., 0.138 USD/CNY)
 *
 * See [`NdfQuoteConvention`] for details on the settlement formulas.
 *
 * # Pricing
 *
 * ## Pre-Fixing (observed_fixing = None)
 * Forward rate uses the explicit override or covered interest rate parity
 * with both currency curves.
 *
 * ## Post-Fixing (observed_fixing = Some, valued on or after `fixing_date`)
 * Uses the observed fixing rate for settlement calculation.
 *
 * The settlement formula depends on `quote_convention`:
 *
 * **BasePerSettlement:**
 * ```text
 * Settlement = Notional_base × (1/F_fixing - 1/F_contract)
 * PV = Settlement × DF_settlement(T)
 * ```
 *
 * **SettlementPerBase:**
 * ```text
 * Settlement = Notional_base × (F_fixing - F_contract)
 * PV = Settlement × DF_settlement(T)
 * ```
 */
export interface Ndf {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional base currency calendar.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (restricted/non-deliverable currency, numerator).
   */
  base_currency: Currency;
  /**
   * Contract forward rate. Interpretation depends on `quote_convention`:
   * - BasePerSettlement: base per settlement (e.g., 7.25 CNY per USD)
   * - SettlementPerBase: settlement per base (e.g., 0.138 USD per CNY)
   *
   * `None` values the NDF at-market: the contract rate equals the market
   * forward, so the settlement amount and PV are zero.
   */
  contract_rate?: number | null;
  /**
   * Settlement currency discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Fixing date (rate observation date, typically T-2 before maturity).
   */
  fixing_date: DateWire;
  /**
   * Official fixing source/benchmark enum for type-safe specification.
   *
   * Use this field for validated fixing sources.
   * See [`NdfFixingSource`] for supported benchmarks and their typical currencies.
   */
  fixing_source?: NdfFixingSource | null;
  /**
   * Optional foreign (base) currency discount curve ID.
   * Required for pre-fixing forward estimation unless `quoted_forward`
   * is supplied.
   */
  foreign_discount_curve_id?: Id | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Maturity/settlement date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency.
   */
  notional: Money;
  /**
   * Observed fixing rate. Interpretation depends on `quote_convention`.
   * If Some, NDF is post-fixing.
   */
  observed_fixing?: number | null;
  /**
   * Quote convention for contract_rate and observed_fixing.
   */
  quote_convention: NdfQuoteConvention;
  /**
   * Explicit pre-fixing forward rate in `quote_convention` units.
   *
   * Use this for NDF market quotes or basis-adjusted forwards when a base
   * currency discount curve is unavailable.
   */
  quoted_forward?: number | null;
  /**
   * Optional spot rate override for forward rate calculation.
   * Interpretation depends on `quote_convention`.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional settlement currency calendar.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Settlement currency (freely convertible, typically USD, denominator and PV currency).
   */
  settlement_currency: Currency;
}
/**
 * European FX option with an explicit cash or physical settlement profile.
 */
export interface FxOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention
   */
  day_count?: DayCount;
  /**
   * Booked payoff and settlement profile.
   */
  delivery: FxOptionDelivery;
  /**
   * Premium-currency convention for the premium-adjusted delta metrics.
   */
  delta_convention: FxDeltaConvention;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency
   */
  notional: Money;
  /**
   * Option type (call or put on base currency)
   */
  option_type: OptionType;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Selected spot quote's fixed value-date basis.
   */
  spot_basis: FxSpotBasis;
  /**
   * Strike exchange rate (quote per base).
   *
   * **Note on ATM convention**: Professional FX markets define ATM as the
   * Delta-Neutral Straddle (DNS) strike, not the forward rate. See module
   * documentation for details. If constructing an "ATM" option, compute
   * the forward rate or DNS strike externally.
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Premium-currency convention for FX delta reporting.
 *
 * The premium currency decides whether premium-adjusted deltas apply; the
 * delta metrics report every quoting convention (spot, forward and their
 * premium-adjusted forms) as separate metrics.
 */
export interface FxDeltaConvention {
  /**
   * Currency in which the option premium is paid.
   */
  premium_currency: Currency;
}
/**
 * FX digital (binary) option instrument.
 *
 * Pays a fixed cash amount if the option expires in-the-money.
 * Two payout types:
 * - Cash-or-nothing: pays a fixed amount in the payout currency
 * - Asset-or-nothing: pays the spot rate (one unit of foreign currency)
 *
 * # Pricing
 *
 * Uses Garman-Kohlhagen adapted formulas:
 *
 * **Cash-or-nothing call**: `PV = e^{-r_d T} × N(d2) × payout_amount`
 * **Cash-or-nothing put**: `PV = e^{-r_d T} × N(-d2) × payout_amount`
 * **Asset-or-nothing call**: `PV = S × e^{-r_f T} × N(d1) × notional`
 * **Asset-or-nothing put**: `PV = S × e^{-r_f T} × N(-d1) × notional`
 *
 * # References
 *
 * - Reiner, E., & Rubinstein, M. (1991). "Unscrambling the Binary Code."
 *   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
 * - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
 */
export interface FxDigitalOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount in base currency
   */
  notional: Money;
  /**
   * Option type (call or put on base currency)
   */
  option_type: OptionType;
  /**
   * Fixed payout amount (used for cash-or-nothing; for asset-or-nothing this
   * is the notional of foreign currency delivered)
   */
  payout_amount: Money;
  /**
   * Payout type (cash-or-nothing or asset-or-nothing)
   */
  payout_type: DigitalPayoutType;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike exchange rate (quote per base)
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX touch option (American binary option).
 *
 * Touch options pay a fixed amount if the spot rate touches a barrier
 * level at any time before expiry:
 * - One-touch: pays if barrier is touched
 * - No-touch: pays if barrier is NOT touched
 *
 * # Pricing
 *
 * Uses closed-form pricing for continuous monitoring (Rubinstein & Reiner 1991):
 *
 * **Down-and-in one-touch (S > H, pay at expiry)**:
 * ```text
 * P = e^{-r_d T} × [(S/H)^{-(μ+λ)} × N(η·z) + (S/H)^{-(μ-λ)} × N(η·z')]
 * ```
 *
 * where:
 * - μ = (r_d - r_f - σ²/2) / σ²
 * - λ = sqrt(μ² + 2r_d/σ²)
 * - z = ln(H/S)/(σ√T) + λσ√T
 * - z' = ln(H/S)/(σ√T) - λσ√T
 * - η = +1 for down barrier, -1 for up barrier
 *
 * **No-touch**: P_no_touch = e^{-r_d T} × payout - P_one_touch
 *
 * # References
 *
 * - Rubinstein, M., & Reiner, E. (1991). "Unscrambling the Binary Code."
 *   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
 * - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
 */
export interface FxTouchOption {
  /**
   * Dated evidence for nonzero at-hit cash earned by an observed hit.
   */
  at_hit_payment?: AtHitPayment | null;
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Barrier level (exchange rate that triggers the touch)
   */
  barrier: number;
  /**
   * Barrier direction (up or down)
   */
  barrier_direction: BarrierDirection;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * First date on which barrier monitoring is active. When set, a live
   * valuation after this date requires `observed_barrier_breached`.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Processed breach history. A prior hit does not establish payment.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Fixed payout amount
   */
  payout_amount: Money;
  /**
   * Payout timing (at hit or at expiry)
   */
  payout_timing: PayoutTiming;
  /**
   * Quote currency (domestic currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Touch type (one-touch or no-touch)
   */
  touch_type: TouchType;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX barrier option instrument.
 */
export interface FxBarrierOption {
  /**
   * Dated evidence for nonzero at-hit cash earned by an observed hit.
   */
  at_hit_payment?: AtHitPayment | null;
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Barrier level (exchange rate that triggers knock-in/out, dimensionless)
   */
  barrier: number;
  /**
   * Barrier type (up/down, in/out)
   */
  barrier_type: BarrierType;
  /**
   * Base currency (the currency being priced, formerly foreign_currency)
   */
  base_currency: Currency;
  /**
   * Day count convention (defaults to ACT/365F, consistent with FxOption)
   */
  day_count?: DayCount;
  /**
   * Domestic discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Foreign discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX spot scalar identifier.
   *
   * If omitted, pricing falls back to `FxMatrix(base_currency, quote_currency)`.
   */
  fx_spot_id?: Id | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contractual barrier-monitoring convention.
   *
   * Continuous monitoring uses the analytical Reiner-Rubinstein pricer by
   * default. Discrete monitoring requires explicit observation dates and
   * uses Monte Carlo without interpolating barrier hits between those dates.
   */
  monitoring?: Monitoring;
  /**
   * First date on which barrier monitoring is active. When set, a live
   * valuation after this date requires `observed_barrier_breached`.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Notional amount in foreign currency
   */
  notional: Money;
  /**
   * Processed breach history. A prior hit does not establish payment.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Option type (call or put on foreign currency)
   */
  option_type: OptionType;
  /**
   * Quote currency (the pricing/settlement currency, formerly domestic_currency)
   */
  quote_currency: Currency;
  /**
   * Total contractual trade rebate, paid in the quote (settlement)
   * currency and independent of notional. Knock-outs pay on a hit according
   * to `rebate_timing`; knock-ins pay at expiry only if no hit occurred.
   */
  rebate?: Money | null;
  /**
   * Payment timing of the rebate. Required exactly when `rebate` is set.
   *
   * For a knock-out, `at_hit` pays the rebate at the first qualifying hit
   * and `at_expiry` defers it to expiry. A knock-in (no-hit) rebate is
   * only determined at expiry and must use `at_expiry`. The analytical
   * pricer discounts first-passage cash. Monte Carlo samples the payment
   * curve at simulation knots for the hit-time discount.
   */
  rebate_timing?: PayoutTiming | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike exchange rate (quote per base, dimensionless)
   */
  strike: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * FX variance swap instrument.
 *
 * Payoff: Notional * (Realized Variance - Strike Variance).
 *
 * Before the final observation, close-to-close pricing projects Gaussian
 * independent log-return increments using deterministic domestic/foreign
 * rates and smile-replicated cumulative quadratic variation. It includes
 * each return's conditional-mean square and applies the contractual
 * annualization factor divided by the full scheduled return count. This
 * projection is exact for deterministic instantaneous variance in the
 * limit of exact smile integration; it does not model general stochastic
 * volatility/rate joint dynamics. OHLC estimators support fully observed
 * settlement only, because their future path statistics need a separate
 * estimator-specific forecast model.
 */
export interface FxVarianceSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Base-currency calendar used in the joint observation calendar.
   */
  base_calendar_id: Id;
  /**
   * Base currency (foreign)
   */
  base_currency: Currency;
  /**
   * Series ID for close prices. Defaults to `spot_id` (or currency-pair string) when absent.
   */
  close_series_id?: string | null;
  /**
   * Day count convention for time calculations (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Domestic currency discount curve ID
   */
  domestic_discount_curve_id: Id;
  /**
   * Joint business days from fixing to FX value date for both benchmark and live quotes.
   * Zero denotes a same-day cash quote.
   */
  fixing_value_lag_days?: number;
  /**
   * Foreign currency discount curve ID
   */
  foreign_discount_curve_id: Id;
  /**
   * Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  high_series_id?: string | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  low_series_id?: string | null;
  /**
   * Contractual end of the observation period.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Amount in quote currency per 1.0 of annualized decimal variance.
   */
  notional: Money;
  /**
   * Business-day convention applied to observation dates.
   */
  observation_business_day_convention?: BusinessDayConvention;
  /**
   * Preserve month-end rolls for month/year observation frequencies.
   */
  observation_end_of_month?: boolean;
  /**
   * Observation frequency
   */
  observation_frequency: Tenor;
  /**
   * Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
   */
  open_series_id?: string | null;
  /**
   * Evidence for the outstanding signed claim or its discharge.
   */
  payment: VariancePayment;
  /**
   * Contractual closing fixing immediately before the first Yang–Zhang target bar.
   * Resolved exactly in the same close series as the target bars.
   */
  previous_close_date?: DateWire | null;
  /**
   * Official benchmark authority, adjustment basis and event phase at the cutoff.
   */
  publication: VariancePublication;
  /**
   * Quote-currency calendar used in the joint observation calendar.
   */
  quote_calendar_id: Id;
  /**
   * Quote currency (domestic)
   */
  quote_currency: Currency;
  /**
   * Contractual estimator for annualized realized variance.
   */
  realized_var_method: RealizedVarMethod;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Contractual quote-currency payment date, at or after the final adjusted fixing.
   */
  settlement_date: DateWire;
  /**
   * Pay/receive variance
   */
  side: PayReceive;
  /**
   * Closing series key unless overridden by `close_series_id`. The live
   * quote comes from the ordered FX matrix or, without a matrix, the
   * separate market scalar under this key. The pair name is the default.
   */
  spot_id?: Id | null;
  /**
   * Start date of observation period
   */
  start_date: DateWire;
  /**
   * Annualized strike variance in squared decimal units. A 20% volatility strike is 0.04.
   */
  strike_variance: number;
  /**
   * Trading days per year used to annualise daily realized variance.
   *
   * A contract term of the variance-swap confirmation: daily observations
   * are annualised by `trading_days_per_year / observation_frequency.count()`.
   * Must be finite and positive. Defaults to
   * [`finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR`] (252).
   */
  trading_days_per_year?: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Quanto option instrument.
 *
 * Quanto options have payoffs that depend on an underlying asset in one currency
 * but are settled in another currency, creating FX exposure.
 */
export interface QuantoOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Base currency (equity denomination)
   */
  base_currency: Currency;
  /**
   * Correlation between equity price and FX rate
   */
  correlation: number;
  /**
   * Day count convention (defaults to ACT/365F).
   */
  day_count?: DayCount;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Discount curve ID (domestic currency)
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date
   */
  expiry: DateWire;
  /**
   * Discount curve ID (foreign currency)
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX rate identifier.
   *
   * The referenced scalar must be quoted as **quote currency per unit of
   * base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071,
   * conventionally named `JPYUSD`). The pricer compounds it with
   * `exp((r_quote − r_base)·t)` to obtain the ATM forward for the FX vol
   * lookup, so an inverted quote (JPY-per-USD) silently mislocates the
   * smile. `validate()` rejects ids whose embedded pair name contradicts
   * this direction.
   */
  fx_spot_id?: Id | null;
  /**
   * Optional FX volatility surface ID.
   *
   * Must be calibrated in the same **quote-per-base** direction as
   * `fx_spot_id` so absolute-strike lookups at the CIRP forward land on
   * the correct smile. `validate()` rejects ids whose embedded pair name
   * contradicts this direction.
   */
  fx_vol_surface_id?: Id | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Strike-equivalent domestic reference notional.
   *
   * When `quantity` and `payoff_fx_rate` are supplied, this must
   * equal `quantity * payoff_fx_rate * strike`.
   */
  notional: Money;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Fixed payoff FX conversion rate from base-currency payoff into quote currency.
   *
   * Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD
   * conversion, `payoff_fx_rate` is `1.0 / 140.0` USD per JPY.
   */
  payoff_fx_rate?: number | null;
  /**
   * Number of underlying units covered by the option payoff.
   *
   * Quanto pricing is performed per unit of the underlying in the base currency.
   * This quantity converts the per-unit price into contract-level exposure.
   */
  quantity?: number | null;
  /**
   * Quote currency (payment/settlement currency)
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Equity spot price identifier
   */
  spot_id: Id;
  /**
   * Per-unit strike of the equity underlying, in `base_currency` price units.
   */
  strike: number;
  /**
   * Underlying equity ticker symbol
   */
  underlying_ticker: string;
  /**
   * Equity volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Option on spot commodity. Options on a specified futures contract use
 * [`crate::commodity::commodity_future_option::CommodityFutureOption`], including futures delivery.
 *
 * # Pricing
 *
 * - **European options**: Black-76 model using the forward price from the `PriceCurve`
 * - **American options**: Binomial tree (Leisen-Reimer) with cost-of-carry derived from
 *   the forward/spot relationship
 *
 * Analytical delta measures currency per unit change in the resolved forward,
 * holding discount factors and volatility fixed. The live Black-76 Greek
 * bundle is unavailable at zero volatility or zero time to expiry. The price
 * still reflects discounted intrinsic value. After an exercise or fixing is
 * observed, exposure follows the resulting cash or physical settlement.
 *
 * # American Option Assumptions
 *
 * For American exercise, the model requires a spot price to build the binomial tree.
 * `spot_id` must identify an observed spot for early exercise and Monte Carlo.
 * A numeric scalar is in the underlying currency; a Money scalar must carry
 * that same currency.
 * The commodity forward is never substituted for the spot underlying.
 * The convenience yield (cost-of-carry) is implied from the forward/spot ratio:
 * `q = r - ln(F/S)/T`
 *
 * Bermudan exercise uses the configured exercise schedule and a binomial
 * tree. The schedule must contain at least one strictly future date when the
 * option is priced before expiry.
 *
 * # Forward Price Retrieval
 *
 * Forward prices are retrieved from a `PriceCurve` (not a `ForwardCurve`).
 * The curve must be added via `MarketContext::insert_price_curve()`.
 * If `quoted_forward` is provided, it overrides the curve lookup.
 */
export interface CommoditySpotOption {
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Recorded exercise or expiry; required after expiry while settlement remains unpaid.
   */
  exercise?: CommoditySpotOptionExercise | null;
  /**
   * Optional Bermudan exercise schedule.
   *
   * Required when `exercise_style == ExerciseStyle::Bermudan`.
   */
  exercise_dates?: DateWire[] | null;
  /**
   * Exercise style (European or American).
   */
  exercise_style?: ExerciseStyle;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Forward/futures curve ID for price interpolation.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contract multiplier (typically 1.0 for OTC options).
   */
  multiplier: PositiveF64Wire;
  /**
   * Option type (call or put).
   */
  option_type: OptionType;
  /**
   * Contract quantity in units.
   */
  quantity: PositiveF64Wire;
  /**
   * Optional quoted forward price (overrides curve lookup).
   */
  quoted_forward?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash).
   *
   * Cash fixes the payoff on exercise; physical retains the marked delivery
   * claim until its recorded settlement date.
   */
  settlement: SettlementType;
  /**
   * Optional spot price ID (for spot-based pricing and American options).
   * Numeric prices use the underlying currency; Money prices must match it.
   */
  spot_id?: Id | null;
  /**
   * Strike price per unit.
   */
  strike: PositiveF64Wire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Recorded exercise or expiry of a spot commodity option.
 */
export interface CommoditySpotOptionExercise {
  /**
   * Exercise date, or expiry observation date for an unexercised option.
   */
  date: DateWire;
  /**
   * True for exercise/assignment; false records expiration without exercise.
   */
  exercised: boolean;
  /**
   * Actual cash-payment or physical-delivery date, on or after exercise.
   */
  settlement_date: DateWire;
  /**
   * Positive observed commodity spot price in strike units.
   */
  spot: number;
}
/**
 * Commodity Asian option: option on the arithmetic or geometric average of
 * commodity prices.
 *
 * This is the dominant option type in commodity markets. The average is
 * typically computed over commodity forward/futures prices for specific
 * delivery periods.
 *
 * # Pricing model
 *
 * The registered `AsianTurnbullWakeman` family uses the averaging method
 * selected on the contract. Arithmetic pricing fits a lognormal distribution
 * to the first two moments of the projected contribution, with the realized
 * contribution kept fixed. This is the Turnbull–Wakeman baseline. Geometric
 * pricing uses the exact discrete Kemna–Vorst law. Both assume a single
 * Brownian factor with constant annual volatility and a separate dated
 * forward for each pending fixing.
 *
 * The contractual average gives every scheduled date equal weight. Realized
 * arithmetic observations may be signed or zero. Geometric observations
 * and projected forward levels must be positive.
 */
export interface CommodityAsianOption {
  /**
   * Attributes for scenario selection and grouping.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Averaging method (arithmetic or geometric).
   */
  averaging_method: AveragingMethod;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value calculations.
   */
  discount_curve_id: Id;
  /**
   * Option expiry/settlement date for the payoff.
   */
  expiry: DateWire;
  /**
   * Dates on which the commodity price is observed for averaging.
   *
   * **Note**: These dates should be pre-adjusted for business day conventions.
   */
  fixing_dates: DateWire[];
  /**
   * Forward/futures price curve ID.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put).
   */
  option_type: OptionType;
  /**
   * Observed (fixing date, price per unit) pairs, including the valuation
   * date when scheduled. Arithmetic prices may be signed or zero.
   * Geometric prices must be strictly positive.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Contract quantity in commodity units.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Strike price per unit.
   */
  strike: PositiveF64Wire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Commodity forward or futures contract.
 *
 * Represents a commitment to buy or sell a commodity at a specified future
 * date at a predetermined price. Can be physically settled (delivery) or
 * cash settled (price difference).
 *
 * # Pricing
 *
 * Forward value is calculated as:
 * ```text
 * NPV = sign(position) × (F - K) × Q × M × DF(T)
 * ```
 * where:
 * - sign = +1.0 for Long, -1.0 for Short
 * - F = Forward price from price curve (or quoted_forward if provided)
 * - K = Contract price (entry price). If None, treated as at-market (K = F)
 * - Q = Quantity
 * - M = Contract multiplier
 * - DF(T_pay) = Discount factor to the payment date (see below)
 *
 * # Settlement
 *
 * The forward fixes on `maturity` (the last pricing date) and pays
 * [`CommodityForward::payment_date`]: `maturity` plus the effective settlement
 * lag in business days on the effective settlement calendar, adjusted by the
 * effective business-day convention (for example T+2 on the CME calendar for
 * WTI). The value is zero once the payment date is before `as_of`.
 *
 * # At-Market vs Off-Market
 *
 * - **At-market**: `contract_price = None` → NPV ≈ 0 (like entering a new futures position)
 * - **Off-market**: `contract_price = Some(K)` → NPV reflects mark-to-market vs K
 */
export interface CommodityForward {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Optional contract month (e.g., "2025M03" for March 2025).
   */
  contract_month?: string | null;
  /**
   * Contract price (entry/trade price K).
   *
   * If `None`, the forward is treated as **at-market** (K = F), meaning
   * NPV ≈ 0 at inception (like a newly opened futures position).
   *
   * If `Some(K)`, the forward is **off-market** and NPV reflects the
   * mark-to-market difference: sign × (F - K) × Q × M × DF.
   */
  contract_price?: number | null;
  /**
   * Optional market convention for this commodity.
   *
   * When set, provides default settlement days and calendar if not
   * explicitly specified. See `CommodityConvention` for available options.
   */
  convention?: CommodityConvention | null;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Optional exchange identifier (e.g., "NYMEX", "ICE").
   */
  exchange?: string | null;
  /**
   * Forward/futures price curve ID for price interpolation.
   *
   * Should reference a `PriceCurve` in the `MarketContext`.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Settlement/delivery date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Contract multiplier (typically 1.0 for OTC forwards, defaults to 1.0).
   */
  multiplier?: PositiveF64Wire;
  /**
   * Position direction (long or short).
   *
   * - Long: buyer of the commodity at settlement
   * - Short: seller of the commodity at settlement
   */
  position?: Position;
  /**
   * Contract quantity in units.
   */
  quantity: PositiveF64Wire;
  /**
   * Optional quoted forward price (overrides curve lookup for F).
   *
   * This is a market price override, not the contract entry price.
   * Use `contract_price` for the trade entry price K.
   */
  quoted_forward?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement type (physical or cash).
   *
   * Defaults to cash settlement when omitted in serialized payloads.
   */
  settlement?: SettlementType;
  /**
   * Business day convention for settlement date adjustment.
   *
   * Defaults to `Following` for energy commodities, `ModifiedFollowing`
   * for precious metals.
   */
  settlement_business_day_convention?: BusinessDayConvention | null;
  /**
   * The contract's settlement calendar ID.
   *
   * Required whenever the settlement (payment) date is calculated: no
   * calendar is inferred from `convention` or defaulted to weekends only.
   * A holiday-label calendar such as `nerc` cannot settle dates and is
   * rejected.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Settlement lag in business days (T+N).
   *
   * Defaults to 2 for most commodity markets (T+2). If `convention` is set,
   * uses the convention's default unless explicitly overridden here.
   *
   * # Market Standards
   *
   * | Market | Settlement |
   * |--------|------------|
   * | Energy (WTI, Brent, NG) | T+2 |
   * | Precious metals | T+2 |
   * | Base metals (LME) | T+2 |
   * | Power | T+1 |
   */
  settlement_days?: number | null;
  /**
   * Optional observed spot identifier. At maturity the scalar is the delivery
   * observation. After maturity use the exact delivery observation in the
   * corresponding `FIXING:{spot_id}` series. Before maturity an explicitly
   * identified spot can supply the cost-of-carry input if the forward curve is absent.
   */
  spot_id?: Id | null;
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
 * Commodity swap (fixed-for-floating commodity price exchange).
 *
 * One party pays a fixed price per unit, the other pays a floating price
 * determined by an index or average of spot prices over the period.
 *
 * # Pricing
 *
 * Fixed leg: ∑ Q × P_fixed × DF(t_i)
 * Floating leg: ∑ Q × E[P_float(t_i)] × DF(t_i)
 *
 * For a payer of fixed:
 * NPV = Floating leg PV - Fixed leg PV
 */
export interface CommoditySwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Business day convention for payment-schedule date adjustments.
   *
   * Only applied when `calendar_id` is set and resolves to a registered
   * holiday calendar; without a calendar the schedule dates are left
   * unadjusted.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar ID for date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Fixed price per commodity unit, in the notional currency (finite).
   */
  fixed_price: number;
  /**
   * Commodity forward `PriceCurve` that projects the floating-leg price observations.
   */
  forward_curve_id: Id;
  /**
   * Payment frequency as a Tenor.
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Optional index lag in **calendar days**: the floating-leg averaging
   * window is shifted back by exactly this many calendar days (no
   * business-day adjustment of the shifted window endpoints).
   */
  index_lag_days?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * End date of the swap.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Realized floating-index fixings as `(date, price)` pairs.
   *
   * Floating-leg observations with date strictly before the valuation date
   * read from this store; a missing past fixing is an error — no silent
   * substitution of today's spot . Observations on or
   * after the valuation date project from the price curve.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Notional quantity per period.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Direction of the swap: Pay means paying the fixed price leg,
   * Receive means receiving the fixed price leg.
   */
  side?: PayReceive;
  /**
   * Start date of the swap.
   */
  start_date: DateWire;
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
 * Commodity swaption (option on a fixed-for-floating commodity swap).
 *
 * The holder has the right to enter a commodity swap at expiry, paying
 * (or receiving) a fixed price in exchange for floating commodity prices.
 *
 * # Pricing
 *
 * Black-76 model on the forward swap rate:
 * - Forward swap rate is the weighted average of forward commodity prices
 *   over the swap period
 * - Annuity factor captures the present value of a unit payment stream
 *
 * Analytical delta measures currency per unit change in the annuity-weighted
 * forward price, holding rates and volatility fixed. The live Black-76 Greek
 * bundle is unavailable at zero volatility or zero time to expiry. The price
 * still reflects the intrinsic payoff scaled by the swap annuity.
 */
export interface CommoditySwaption {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Business day convention for date adjustments.
   */
  business_day_convention?: BusinessDayConvention;
  /**
   * Optional calendar ID for date adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Commodity type (e.g., "Energy", "Metal", "Agricultural")
   */
  commodity_type: string;
  /**
   * Base currency for pricing
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Fixed price (strike) of the underlying swap.
   */
  fixed_price: PositiveF64Wire;
  /**
   * Forward/futures curve ID for commodity price interpolation.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
   */
  option_type: OptionType;
  /**
   * Notional quantity per period.
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Underlying swap payment frequency.
   */
  swap_frequency: Tenor;
  /**
   * Underlying swap end date.
   */
  underlying_maturity: DateWire;
  /**
   * Underlying swap start date.
   */
  underlying_start_date: DateWire;
  /**
   * Commodity symbol label (e.g., "CL", "GC", "NG"); never a market-data key.
   */
  underlying_ticker: string;
  /**
   * Unit of measurement (e.g., "BBL", "OZ", "MT", "MMBTU")
   */
  unit: string;
  /**
   * Volatility surface ID for implied vol.
   */
  vol_surface_id: Id;
}
/**
 * Commodity spread option: option on the price difference between two commodities.
 *
 * Pays max(S1 - S2 - K, 0) for calls, max(K - (S1 - S2), 0) for puts.
 *
 * # Kirk's Approximation
 *
 * The spread option is priced using Kirk's approximation, which maps the
 * two-asset problem into a single-asset Black-76 framework:
 *
 * 1. Forward prices F1, F2 from respective price curves
 * 2. Adjusted strike: K_adj = F2 + K
 * 3. Kirk's volatility:
 *    sigma_kirk = sqrt(sigma1^2 - 2*rho*sigma1*sigma2*F2/(F2+K) + (sigma2*F2/(F2+K))^2)
 * 4. Price via Black-76 on F1 vs K_adj with sigma_kirk
 *
 * For puts, put-call parity is used: P = C - DF * (F1 - F2 - K)
 *
 * # Correlation
 *
 * The `correlation` parameter captures the co-movement between the two
 * commodity prices. Higher correlation reduces the effective spread volatility
 * and hence the option price. The correlation must be in [-1, 1].
 */
export interface CommoditySpreadOption {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Correlation between the two commodity prices, in [-1, 1].
   */
  correlation: CorrelationWire;
  /**
   * Settlement currency.
   */
  currency: Currency;
  /**
   * Day count convention for time to expiry.
   */
  day_count?: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Forward/price curve ID for leg 1 (the "long" commodity).
   */
  leg1_forward_curve_id: Id;
  /**
   * Volatility surface ID for leg 1.
   */
  leg1_vol_surface_id: Id;
  /**
   * Forward/price curve ID for leg 2 (the "short" commodity).
   */
  leg2_forward_curve_id: Id;
  /**
   * Volatility surface ID for leg 2.
   */
  leg2_vol_surface_id: Id;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put on the spread S1 - S2).
   */
  option_type: OptionType;
  /**
   * Notional quantity (number of units).
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spread strike price K in the payoff max(S1 - S2 - K, 0).
   */
  strike: number;
}
/**
 * Exchange-listed future whose settlement is one price or an average of prices.
 *
 * This covers linear commodity and price-index futures, including monthly
 * average-settled contracts such as iron ore, energy, and freight futures.
 */
export interface CommodityFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Final-settlement price fixing rule (single observation or average).
   */
  fixing: CommodityFutureFixing;
  /**
   * Commodity forward `PriceCurve` used for projected observations.
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Exchange symbol or underlying label.
   */
  underlying_ticker: string;
}
/**
 * Exchange-listed option on an arbitrary commodity futures contract.
 */
export interface CommodityFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed future on a deliverable currency pair.
 *
 * Prices are quote-currency units per one base-currency unit. The listed
 * multiplier is the base-currency contract size, so a one-unit price move is
 * worth `multiplier` units of the quote currency per contract.
 *
 * # Model limitation
 *
 * [`Self::fair_price`] is a deterministic-rate approximation: it equals the
 * covered-interest-parity forward. Use it only when forward/futures convexity
 * is immaterial or handled outside this instrument.
 */
export interface FxFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Base currency, the numerator of the quoted pair.
   */
  base_currency: Currency;
  /**
   * Quote-currency discount curve.
   */
  domestic_discount_curve_id: Id;
  /**
   * Base-currency discount curve.
   */
  foreign_discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Optional spot override in quote currency per base currency.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.currency` is the
   * quote currency of the pair and the variation-margin currency.
   */
  terms: ListedFutureTerms;
}
/**
 * Exchange-listed option on an arbitrary FX futures contract.
 */
export interface FxFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed future on an equity, equity index, or fixed-currency quanto index.
 */
export interface EquityFuture {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Settlement-currency discount curve. Without `quanto` the settlement and
   * underlying currencies match, so this curve also carries the equity.
   */
  discount_curve_id: Id;
  /**
   * Optional discrete dividends `(ex_date, amount)` in index points.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Optional continuous dividend-yield scalar in decimal annual units.
   */
  div_yield_id?: Id | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Required quanto adjustment when settlement and underlying currencies
   * differ. `quanto.asset_discount_curve_id` is the underlying-currency
   * carry curve and `quanto.asset_currency` must equal `underlying_currency`.
   */
  quanto?: QuantoSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Current equity or index level.
   */
  spot_id: Id;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Currency in which the underlying spot and dividends are quoted.
   */
  underlying_currency: Currency;
  /**
   * Equity or index ticker.
   */
  underlying_ticker: string;
  /**
   * Equity volatility surface (decimal vol per square-root year). Required
   * with `quanto`, where it drives the quanto drift.
   */
  vol_surface_id?: Id | null;
}
/**
 * Quanto adjustment parameters for instruments where payoff currency differs from
 * underlying currency.
 */
export interface QuantoSpec {
  /**
   * Currency in which the underlying asset is quoted and financed.
   */
  asset_currency: Currency;
  /**
   * Discount curve for financing the underlying in its asset currency.
   */
  asset_discount_curve_id: Id;
  /**
   * Correlation between the asset price and payoff-currency units per asset-currency unit.
   * Must be in [-1, 1].
   */
  correlation: CorrelationWire;
  /**
   * Required positive FX spot scalar in payoff-currency units per asset-currency unit.
   * A monetary scalar must use the payoff currency. The FX surface is queried
   * at the forward FX rate implied by the asset and payoff discount curves.
   */
  fx_spot_id: Id;
  /**
   * FX volatility surface ID (required for quanto vol lookup).
   */
  fx_vol_surface_id: Id;
}
/**
 * Exchange-listed option on an arbitrary equity or equity-index futures contract.
 */
export interface EquityFutureOption {
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs: the flat option volatility in
   * `market_quotes.implied_volatility` (required while live) and optional
   * tree-step overrides.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Complete listed or bilateral option-on-future terms.
   */
  terms: FutureOptionTerms;
}
/**
 * Exchange-listed equity or index total-return future.
 *
 * The clearing price follows the Eurex-style decomposition
 * `TRF = spot + accrued_distributions - accrued_funding + basis`, where
 * `basis = spot × spread_basis_points × 1e-4 × year_fraction(as_of, settlement)`.
 */
export interface EquityTotalReturnFuture {
  /**
   * Cumulative distribution points published by the exchange.
   */
  accrued_distributions_id: Id;
  /**
   * Cumulative funding points published by the exchange.
   */
  accrued_funding_id: Id;
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Current underlying close or exchange-prescribed reference level.
   */
  spot_id: Id;
  /**
   * Current annualized TRF spread scalar expressed in basis points.
   */
  spread_bp_id: Id;
  /**
   * Day-count basis used to convert the annualized spread into index points.
   */
  spread_day_count: DayCount;
  /**
   * Standard listed position and lifecycle terms.
   */
  terms: ListedFutureTerms;
  /**
   * Equity or equity-index ticker.
   */
  underlying_ticker: string;
}
/**
 * Cliquet option instrument.
 */
export interface CliquetOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID.
   *
   * `Some(id)`: lookup MUST succeed (a missing or non-unitless scalar
   * returns an error). `None`: no implicit default; treated as zero
   * continuous dividend yield. Set explicitly for index underlyings.
   */
  div_yield_id?: Id | null;
  /**
   * Explicit terminal expiry date for the structure.
   */
  expiry: DateWire;
  /**
   * Global cap on sum of all period returns
   */
  global_cap: number;
  /**
   * Global floor on sum of all period returns (default 0.0)
   */
  global_floor: number;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Strike-set underlying level anchoring the first period's return.
   *
   * Required after inception, including before the first period end.
   * Only an explicit strike-setting event today can establish this level
   * from the live spot.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Local cap on individual period returns
   */
  local_cap: number;
  /**
   * Local floor on individual period returns (default 0.0)
   */
  local_floor: number;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observed underlying fixings for seasoned trades (date, level pairs).
   *
   * Every period end on or before the valuation date must have a
   * matching fixing here; pricing errors otherwise. Locked-in period
   * returns are computed deterministically from these fixings (with local
   * cap/floor applied) and only the remaining future periods are simulated.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Evidence for the option payment. Required on and after its due date.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Contractual aggregation of locked period returns.
   */
  payoff_type: CliquetPayoffType;
  /**
   * Reset dates for periodic return locking
   */
  reset_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Inception fixing date. This event precedes every period end and
   * contributes no return. Required when the initial level is absent.
   */
  strike_setting_date?: DateWire | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Range accrual instrument.
 *
 * Range accrual notes pay coupons that accrue only when a reference rate or asset
 * stays within a specified range. The accrual is proportional to the number of
 * observation dates where the underlying is within [lower_bound, upper_bound].
 *
 * # Bounds Interpretation
 *
 * The `bounds_type` field controls how `lower_bound` and `upper_bound` are interpreted:
 * - `Absolute`: Bounds are absolute price levels (e.g., 4500.0 for SPX at 4700)
 * - `RelativeToInitialSpot`: Bounds are multipliers of `initial_level`, the underlying
 *   level fixed at inception (e.g., 0.95 = 95%). The band stays fixed as spot moves.
 *
 * # Historical Fixings
 *
 * For mid-life valuations, use `past_observations_in_range` to specify how many past
 * observations were in range. The pricer will add this to expected future fixings.
 *
 * # Rate-Linked Underlyings: Pricing Routing
 *
 * The rate-linked fields (`index_id`, `forward_curve_id`,
 * `index_tenor`) describe the contract but are **not priceable by the
 * standalone `RangeAccrual` pricers**, which support equity/FX (GBM)
 * underlyings only and return a validation error when these fields are set.
 * Price rate-linked range accrual notes through
 * [`CallableRangeAccrual`](crate::exotics::callable_range_accrual)
 * (whose `range_accrual` field carries these [`RangeAccrualTerms`]), which
 * models the reference rate under HW1F and reconstructs the term rate per
 * observation.
 */
export interface RangeAccrual {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes: Attributes;
  /**
   * How to interpret the range bounds (default: Absolute)
   */
  bounds_type?: BoundsType;
  /**
   * Coupon rate earned when in range (must be >= 0)
   */
  coupon_rate: number;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Rates forward curve that projects the observed index of a rate-linked range accrual.
   */
  forward_curve_id?: Id | null;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Rate-index identity (e.g. `USD-SOFR`) of a rate-linked range accrual.
   */
  index_id?: Id | null;
  /**
   * Contractual tenor of the observed rate index.
   */
  index_tenor?: Tenor | null;
  /**
   * Underlying level fixed at trade inception that scales relative bounds.
   *
   * Positive price in the units of `spot_id`, or a decimal rate for a
   * rate-linked note. Required when `bounds_type` is
   * `relative_to_initial_spot`, and rejected when it is `absolute`. It never
   * defaults to the current spot, which would move the contractual band.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Lower bound of accrual range (interpretation depends on bounds_type)
   */
  lower_bound: number;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observation dates for range checking (must be sorted ascending)
   */
  observation_dates: DateWire[];
  /**
   * Number of past observations that were in range (for mid-life valuations).
   * If None, past observations are not included in the accrual calculation.
   */
  past_observations_in_range?: number | null;
  /**
   * Optional payment date (defaults to last observation date)
   */
  payment_date?: DateWire | null;
  /**
   * Evidence for the single coupon. Required on and after its due date.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Optional quanto adjustment parameters. When provided, applies a drift
   * correction for instruments whose payoff currency differs from the
   * underlying asset currency.
   */
  quanto?: QuantoSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Contractual accrual-period start date.
   */
  start_date: DateWire;
  /**
   * Total number of past observations (for mid-life valuations).
   * Must be provided if `past_observations_in_range` is set.
   */
  total_past_observations?: number | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Upper bound of accrual range (must be > lower_bound)
   */
  upper_bound: number;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Target Redemption Note (TARN).
 *
 * Pays periodic coupons = max(fixed_rate - floating_rate, floor) until the
 * cumulative coupon reaches a target level, at which point the note redeems
 * at par. Path-dependent due to the knockout on cumulative coupon.
 *
 * # Coupon Formula
 *
 * ```text
 * c_i = max(fixed_rate - L_i, floor)
 * ```
 *
 * where L_i is the floating rate (e.g., SOFR) for period i.
 *
 * # Target Knockout
 *
 * ```text
 * If sum(c_1, ..., c_i) >= target => redeem at par, stop paying coupons
 * ```
 *
 * The final coupon is reduced so the cumulative equals the target exactly.
 *
 * # References
 *
 * - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models - Theory and
 *   Practice* (2nd ed.). Springer. Chapter 14: Exotic Derivatives. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
 */
export interface Tarn {
  /**
   * Attributes for scenario selection.
   */
  attributes: Attributes;
  /**
   * Floor on each period's coupon (typically 0.0).
   */
  coupon_floor: number;
  /**
   * Day count convention for coupon accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve ID for PV calculations.
   */
  discount_curve_id: Id;
  /**
   * Fixed coupon rate (the "strike" rate) as a decimal annual rate (0.05 = 5%).
   */
  fixed_rate: DecimalWire;
  /**
   * Rates forward curve that projects the floating index (also the fixing-series key).
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Contractual tenor of the observed floating index (e.g. 3M, 6M); must match the forward curve tenor.
   */
  index_tenor: Tenor;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. Period `i` accrues from the previous payment date (or
   * `start_date`) to `payment_dates[i]` and fixes in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Accrual start of the first coupon period; also the first in-advance
   * fixing date.
   */
  start_date: DateWire;
  /**
   * Target cumulative coupon level (triggers early redemption).
   *
   * A zero target is allowed and represents redemption at the first
   * future coupon date without coupon accrual.
   */
  target_coupon: number;
}
/**
 * Snowball structured note.
 *
 * The coupon in each period depends on the previous period's coupon,
 * creating a path-dependent "snowball" accumulation:
 *
 * ```text
 * c_i = max(c_{i-1} + fixed_rate - gearing * L_i, coupon_floor)
 * ```
 *
 * where L_i is the floating rate and c_0 = initial_coupon.
 *
 * If the floating rate stays low, coupons ratchet up over time.
 * If rates spike, the coupon floors at zero and must rebuild.
 *
 * # Variants
 *
 * - **Snowball**: Coupon depends on previous coupon (path-dependent)
 * - **Inverse Floater**: Coupon = fixed_rate - gearing * floating_rate
 *   (simpler, not path-dependent, but often combined with callability)
 *
 * # References
 *
 * - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models*. Chapter 14. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
 */
export interface Snowball {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Optional cap on each period coupon.
   */
  coupon_cap?: number | null;
  /**
   * Floor on each period coupon (typically 0.0).
   */
  coupon_floor: number;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Fixed rate component as a decimal annual rate (0.05 = 5%).
   */
  fixed_rate: DecimalWire;
  /**
   * Rates forward curve that projects the floating index (also the fixing-series key).
   */
  forward_curve_id: Id;
  /**
   * Multiplier on the floating fixing applied in both `Snowball` and `InverseFloater` variants.
   */
  gearing: number;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Contractual tenor of the observed floating index (must match the forward curve tenor).
   */
  index_tenor: Tenor;
  /**
   * Initial coupon for snowball (c_0); ignored for inverse floater.
   */
  initial_coupon: number;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. Period `i` accrues from the previous payment date (or
   * `start_date`) to `payment_dates[i]` and fixes in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Accrual start of the first coupon period; also the first in-advance
   * fixing date.
   */
  start_date: DateWire;
  /**
   * Snowball or inverse floater variant.
   */
  variant: SnowballVariant;
}
/**
 * CMS Spread Option.
 *
 * Option on the spread between two CMS rates of different tenors.
 *
 * ```text
 * Payoff = max(CMS_long - CMS_short - strike, 0) * notional    [for a call]
 * Payoff = max(strike - (CMS_long - CMS_short), 0) * notional   [for a put]
 * ```
 *
 * Typically: long tenor = 10Y or 30Y CMS, short tenor = 2Y CMS.
 *
 * # Pricing Approach
 *
 * 1. Each CMS rate has a lognormal payment-measure marginal from a flat-strike
 *    Black volatility surface (or a tenor-axis ATM surface).
 * 2. A Gaussian copula couples the two rates.
 * 3. The shared first-order CMS convexity approximation sets each marginal mean.
 *
 * Nonflat smiles and SABR cubes are unsupported and return a validation error.
 * The registered `StaticReplication` model key selects this approximation;
 * it does not implement SABR smile replication.
 *
 * # References
 *
 * - Hagan, P. S. (2003). "Convexity Conundrums." *Wilmott Magazine*. `docs/REFERENCES.md#hagan-2003-cms-convexity`
 * - Antonov, A., Konikov, M., & Spector, M. (2013). "SABR Spreads." *Risk*. `docs/REFERENCES.md#hagan-2002-sabr`
 */
export interface CmsSpreadOption {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Gaussian-copula correlation between the two CMS rates, a decimal in `[-1, 1]`.
   */
  correlation: CorrelationWire;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Option expiry date.
   */
  expiry: DateWire;
  /**
   * Forward curve ID (for swap rate projection).
   */
  forward_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Rate-index convention-registry key of the underlying CMS swaps (e.g. `EUR-ESTR-OIS`).
   *
   * Required for USD CMS; other supported currencies use their registered
   * overnight-index default when omitted. Supplies calendar, settlement lag
   * and default leg conventions. Individual leg fields override the index.
   */
  index_id?: Id | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit CMS benchmark fixing identifier for the long-tenor leg
   * (`FIXING:<long_cms_fixing_index_id>`), distinct from `forward_curve_id`,
   * `index_id`, and `short_cms_fixing_index_id`.
   */
  long_cms_fixing_index_id?: Id | null;
  /**
   * Long CMS tenor (e.g., 10Y).
   */
  long_cms_tenor: Tenor;
  /**
   * Black swaption volatility surface for the long tenor. The selected
   * expiry slice must be flat across strikes; tenor-axis ATM surfaces are valid.
   */
  long_vol_surface_id: Id;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount.
   */
  notional: Money;
  /**
   * Call or put on the spread `CMS_long - CMS_short`: a call pays
   * `max(spread - strike, 0)`, a put pays `max(strike - spread, 0)`.
   */
  option_type: OptionType;
  /**
   * Payment date (may differ from expiry).
   */
  payment_date: DateWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Explicit CMS benchmark fixing identifier for the short-tenor leg
   * (`FIXING:<short_cms_fixing_index_id>`), distinct from `forward_curve_id`,
   * `index_id`, and `long_cms_fixing_index_id`.
   */
  short_cms_fixing_index_id?: Id | null;
  /**
   * Short CMS tenor (e.g., 2Y).
   */
  short_cms_tenor: Tenor;
  /**
   * Black swaption volatility surface for the short tenor, subject to the
   * same flat-strike restriction as the long-tenor surface.
   */
  short_vol_surface_id: Id;
  /**
   * Strike on the CMS spread as a decimal rate (0.005 = 50bp).
   */
  strike: DecimalWire;
  /**
   * Fixed leg day count of the underlying CMS swaps (overrides convention).
   */
  swap_fixed_day_count?: DayCount | null;
  /**
   * Fixed leg frequency of the underlying CMS swaps (overrides convention).
   */
  swap_fixed_frequency?: Tenor | null;
  /**
   * Floating leg day count of the underlying CMS swaps (overrides convention).
   */
  swap_float_day_count?: DayCount | null;
  /**
   * Floating leg frequency of the underlying CMS swaps (overrides convention).
   */
  swap_float_frequency?: Tenor | null;
}
/**
 * Equity total-return swap exchanging price and net dividend return against
 * floating-rate financing plus a contractual spread.
 *
 * Seasoned trades require the observed level at the current period start in
 * `past_fixings`, except that `initial_level` may anchor the first period.
 *
 * # Construction
 */
export interface EquityTotalReturnSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Optional discrete cash dividends `(ex_date, amount)` for the underlying.
   *
   * When non-empty, pricing uses explicit period dividend pass-through and does
   * not add continuous-yield dividend return to avoid double counting.
   */
  discrete_dividends?: [DateWire, number][];
  /**
   * Settlement timing for explicit manufactured dividends.
   *
   * This field is mandatory because dividend-date and period-end settlement
   * differ by the funding carry between the two dates.
   */
  dividend_settlement: TrsDividendSettlement;
  /**
   * Dividend withholding tax rate for net return calculation.
   *
   * Specifies the fraction of dividends withheld for tax (e.g., 0.15 for 15% withholding).
   * When set to 0.0 (default), the TRS passes through 100% of dividends (gross return).
   * When set to a positive value, the dividend return component is reduced:
   * ```text
   * net_dividend_return = gross_dividend_return × (1 - dividend_tax_rate)
   * ```
   *
   * # Market Context
   *
   * Withholding tax varies by jurisdiction and investor domicile:
   * - US qualified dividends: typically 0% for domestic investors
   * - US non-qualified: up to 30% for foreign investors (varies by treaty)
   * - European: varies by country (15-30% typical)
   */
  dividend_tax_rate?: number;
  /**
   * Financing leg specification (curves, spread, day count).
   */
  financing_leg: FinancingLegSpec;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Optional struck first-period start level, agreed at trade.
   *
   * Pricing uses this for the first period when no matching entry exists
   * in `past_fixings`, whether that period is in progress or still forward
   * starting: a struck first period returns the forward level at its end
   * over this level, so PV and `delta` move with spot before the start.
   * Later periods start at their own reset levels. When omitted, a first
   * period that has not started (or starts on the valuation date) prices
   * as fully future (spot cancels from its return), so PV and `delta` do
   * not move with spot until the start level is recorded; it is never
   * defaulted to the live spot.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * Equity TRS use SIMM equity bucket for margin calculation.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for the swap.
   */
  notional: Money;
  /**
   * Observed underlying levels at contractual reset dates.
   *
   * Each entry carries the date after the move to the next trading day
   * (Tuesday 18 February 2025 for a boundary on Saturday the 15th before
   * Presidents' Day), and dates must lie between the first and last reset.
   * Provide `(reset_date, level)` for each reset on or before the
   * valuation date that is needed by an unpaid return period. This includes
   * the final reset when payment lag leaves its cashflow outstanding.
   * The first reset may use `initial_level`; a reset equal to `as_of`
   * may use live spot. Pricing errors when any other required fixing is
   * unavailable.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Schedule specification (reset and payment dates, and frequency).
   *
   * A reset on a weekend or holiday of the schedule's calendar moves to the
   * next trading day, even when the financing accruals are unadjusted
   * (`adjust_accrual_dates` false). Name the underlying's exchange calendar,
   * for example `nyse` or `nyse+usny`.
   */
  schedule: TrsScheduleSpec;
  /**
   * Trade side: `receive` receives the total-return leg and pays financing;
   * `pay` pays the total return and receives financing.
   */
  side: PayReceive;
  /**
   * Underlying equity parameters (spot ID, dividend yield, contract size).
   */
  underlying: EquityUnderlyingParams;
}
/**
 * Specification for TRS financing legs
 */
export interface FinancingLegSpec {
  /**
   * Rate-compounding convention of the financing rate.
   *
   * Defaults to `simple` (one term forward per period, e.g. 3M Term SOFR or
   * EURIBOR). Use a `compounded_*` variant for SOFR/SONIA/€STR
   * overnight-funded TRS so the financing rate captures the daily
   * compounding convexity (typically 12–15 bp of rate on an upward curve).
   * `simple_average` is rejected.
   */
  compounding?: FloatingLegCompounding;
  /**
   * Day count convention for accrual calculations
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Forward curve identifier (e.g., USD-SOFR-3M)
   */
  forward_curve_id: Id;
  /**
   * Spread in basis points over the floating rate (e.g., 50 = 50bp = 0.5%)
   */
  spread_bp: DecimalWire;
}
/**
 * Schedule specification for TRS payment periods.
 *
 * Defines the payment schedule and frequency for both legs of the TRS.
 * This is shared between equity and fixed income TRS instruments.
 *
 * # Reset dates
 *
 * The underlying is observed on *reset dates*: each accrual boundary moved to
 * the next business day of `params.get_calendar_id()` when it falls on a weekend or
 * holiday, whether or not `params.get_adjust_accrual_dates()` moves the financing
 * accruals. Both legs of a period pay `params.get_payment_lag_days()` business days
 * after its closing reset. The schedule calendar is therefore the
 * underlying's trading calendar. It is a required field and has no fallback:
 * name the exchange (`"nyse"`), or join it to the payment calendar
 * (`"nyse+usny"`) when resets must be good days in both.
 */
export interface TrsScheduleSpec {
  /**
   * End date for the TRS leg.
   */
  end: DateWire;
  /**
   * Schedule parameters (frequency, day count, business_day_convention, calendar, stub).
   *
   * `calendar_id` is also the underlying's trading calendar: a reset on a
   * non-business day moves to the next business day, even when
   * `adjust_accrual_dates` is false. `business_day_convention` moves the
   * accrual boundaries when `adjust_accrual_dates` is true, and term
   * financing resets.
   */
  params: ScheduleParams;
  /**
   * Start date for the TRS leg.
   */
  start: DateWire;
}
/**
 * Equity underlying parameters for options and equity-linked swaps.
 */
export interface EquityUnderlyingParams {
  /**
   * Base currency for pricing.
   */
  currency: Currency;
  /**
   * Optional dividend yield identifier.
   */
  div_yield_id?: Id | null;
  /**
   * Spot price identifier in market data.
   */
  spot_id: Id;
  /**
   * Underlying ticker/identifier.
   */
  ticker: string;
}
/**
 * Fixed-income index total-return swap priced with a carry analytic.
 *
 * For each wholly future scheduled period, the total-return leg uses
 * `exp(y × accrual_fraction) - 1`, where `y` is an annual continuously
 * compounded decimal yield and the accrual fraction uses the schedule day
 * count. Both legs are discounted with `financing.discount_curve_id`; the
 * financing leg projects `financing.forward_curve_id` plus `spread_bp`.
 * Receive-total-return value is `PV(total return) - PV(financing)`;
 * pay-total-return value reverses that sign.
 *
 * Index duration DV01 and CS01 measure the economic exposure of the
 * reference position using independent rate and credit spread durations.
 * CS01 requires `underlying.spread_duration_id`. A receiver loses
 * `notional × spread duration × 0.0001` for a one basis point widening
 * when spread duration is positive. Both are first-order index risks,
 * separate from the carry model and the financing leg's curve sensitivity.
 *
 * # Model limitations
 *
 * This deterministic carry analytic omits roll-down, underlying rate/spread
 * mark-to-market, stochastic credit, constituent decomposition, early
 * termination, and bespoke fees. The period in progress on the valuation
 * date is valued from the live index level (`underlying.index_id`) against
 * its historical reset level, then carried at the index yield to period end; a period
 * that has ended but is not yet paid uses the exact historical start and end
 * levels from `fixing_series_id`. Missing historical endpoints are errors.
 * Cashflow-schedule APIs
 * return projected or fixed net payments using the same calculations as
 * [`Self::pv_total_return_leg`] and [`Self::pv_financing_leg`] for projected
 * leg values.
 *
 * # Construction
 */
export interface FiIndexTotalReturnSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Financing leg specification (curves, spread, day count).
   */
  financing_leg: FinancingLegSpec;
  /**
   * Market time-series identifier containing positive total-return index levels
   * on contractual reset dates, including the final one. A reset on a non-business
   * day of the schedule's calendar is read on the next business day. Historical
   * endpoints require exact observations; no yield-based history is inferred.
   */
  fixing_series_id?: string | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Index level at the first contractual reset, in the
   * index's own units.
   *
   * Used only at inception when no fixing series is supplied; the
   * realized return to date is `index_level / initial_level`. Subsequent resets require `fixing_series_id`. Must be positive and finite when set.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Optional OTC margin specification for VM/IM.
   *
   * Fixed income index TRS use duration-based margin calculations.
   */
  margin_spec?: OtcMarginSpec | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount for the swap.
   */
  notional: Money;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Schedule specification (reset and payment dates, and frequency).
   *
   * A reset on a weekend or holiday of the schedule's calendar moves to the
   * next business day, even when the financing accruals are unadjusted
   * (`adjust_accrual_dates` false), so index levels are read on dates the
   * index publishes.
   */
  schedule: TrsScheduleSpec;
  /**
   * Trade side: `receive` receives the total-return leg and pays financing;
   * `pay` pays the total return and receives financing.
   */
  side: PayReceive;
  /**
   * Reference index, currency, carry yield, rate duration and optional credit spread duration.
   */
  underlying: IndexUnderlyingParams;
}
/**
 * Index underlying parameters for total return swaps and index-linked instruments.
 */
export interface IndexUnderlyingParams {
  /**
   * Currency the index (and so the swap notional) is denominated in.
   */
  currency: Currency;
  /**
   * Market scalar identifier for signed index duration in years. Required when
   * requesting FI TRS duration risk; the scalar must be unitless and finite.
   */
  duration_id?: Id | null;
  /**
   * Index identifier (e.g., "CDX.IG", "HY.BOND.INDEX")
   */
  index_id: Id;
  /**
   * Market scalar for a credit index's signed spread duration in years.
   * Supplying this ID enables CS01. A positive duration means the index
   * falls when spreads widen. Omit it for indices without credit exposure.
   */
  spread_duration_id?: Id | null;
  /**
   * Optional yield curve/scalar identifier for carry calculation
   */
  yield_id?: Id | null;
}
/**
 * Private markets fund investment instrument.
 *
 * Models a private equity, private credit, or alternative fund with a
 * cashflow waterfall that determines LP/GP allocation. Future LP cashflows
 * are selected relative to the caller's valuation date and optionally
 * discounted with `discount_curve_id`.
 */
export interface PrivateMarketsFund {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Functional currency of the fund.
   */
  currency: Currency;
  /**
   * Optional discount curve for future LP cashflows.
   *
   * When `None`, future cashflows are included undiscounted relative to the
   * caller's valuation date.
   */
  discount_curve_id?: Id | null;
  /**
   * Time-ordered list of fund events (contributions, proceeds, distributions).
   */
  events: FundEvent[];
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Unrealized net asset value attributable to the LP, stated as of the
   * fund's valuation date.
   *
   * Holder-view residual value : the fund's present
   * value is the PV of LP cashflows strictly after the valuation date plus
   * this NAV. When `None`, the residual value is zero — a fully realized
   * fund prices to ~0.
   *
   * **Do not combine a NAV mark with forecast distribution events after
   * the valuation date.** The NAV mark already embeds the value of the
   * fund's future realizations, so supplying both double counts them:
   * model either realized history + NAV mark (marked fund), or realized
   * history + projected future events with no NAV (cashflow projection).
   * The NAV is added undiscounted, taken as stated at the valuation date.
   */
  unrealized_nav?: Money | null;
  /**
   * Waterfall specification defining LP/GP allocation tiers.
   */
  waterfall_spec: PeFundWaterfallSpec;
}
/**
 * Single fund cash flow event.
 */
export interface FundEvent {
  /**
   * Amount (positive for all event types, sign determined by kind)
   */
  amount: Money;
  /**
   * Date of the event
   */
  date: DateWire;
  /**
   * Deal identifier. Required for every event in an American-style
   * deal-by-deal waterfall.
   */
  deal_id?: string | null;
  /**
   * Type of event
   */
  kind: FundEventKind;
}
/**
 * Complete waterfall specification.
 */
export interface PeFundWaterfallSpec {
  /**
   * Catch-up mode
   */
  catch_up_mode?: CatchUpMode;
  /**
   * Clawback specification; `None` means no clawback (presence is the switch)
   */
  clawback?: ClawbackSpec | null;
  /**
   * Day count for LP/fund IRR year fractions and hurdle compounding
   * `(1 + hurdle_irr)^years` (default Act/365F)
   */
  day_count?: DayCount;
  /**
   * Allocation style (European vs American)
   */
  style: WaterfallStyle;
  /**
   * Ordered sequence of waterfall tranches
   */
  tranches: PeFundWaterfallTranche[];
}
/**
 * Clawback specification for GP carry reconciliation, settled at fund end
 * (the date of the last fund event).
 */
export interface ClawbackSpec {
  /**
   * Optional share of GP carry held back until settlement, as a decimal
   * fraction in `[0, 1]` (`0.2` = 20%)
   */
  holdback_decimal?: number | null;
}
/**
 * Real estate asset valuation instrument.
 *
 * Supports DCF (explicit NOI schedule) and direct capitalization valuation.
 */
export interface RealEstateAsset {
  /**
   * Acquisition (closing) cost line items in instrument currency, as
   * positive outflow magnitudes deducted at `as_of` in DCF valuation.
   */
  acquisition_costs?: Money[];
  /**
   * Optional appraisal override value.
   */
  appraisal_value?: Money | null;
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Capitalization rate for direct cap (annualized).
   */
  cap_rate?: number | null;
  /**
   * Capital expenditure schedule (date, amount). Values are treated as **positive outflows**.
   *
   * When present, cashflows are valued as `NOI - CapEx` (unlevered net cash flow).
   */
  capex_schedule?: [DateWire, number][] | null;
  /**
   * Currency for valuation.
   */
  currency: Currency;
  /**
   * Day count convention for year fractions.
   */
  day_count: DayCount;
  /**
   * Discount rate for DCF (annualized).
   */
  discount_rate?: number | null;
  /**
   * Optional disposition cost percentage applied to terminal value.
   *
   * A value of `0.02` represents 2% selling costs. Must be in \([0, 1)\).
   */
  disposition_cost_decimal?: number | null;
  /**
   * Optional detailed disposition cost line items (positive outflows) deducted from terminal proceeds.
   */
  disposition_costs?: Money[];
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Net operating income schedule (date, amount).
   *
   * Entries must be **annual** NOI amounts: cap-rate formulas (direct cap,
   * exit-cap terminal value, going-in cap rate) apply a quoted annual cap
   * rate to a single schedule entry, so a monthly or quarterly schedule
   * would understate those values by 12x/4x. Flows dated exactly on the
   * valuation `as_of` are included in PV undiscounted (t = 0).
   */
  noi_schedule: [DateWire, number][];
  /**
   * Optional property type classification (for reporting).
   */
  property_type?: RealEstatePropertyType | null;
  /**
   * Optional purchase price (useful for IRR / cap rate metrics).
   */
  purchase_price?: Money | null;
  /**
   * Optional sale/exit date that truncates the DCF horizon.
   *
   * When set, DCF only values unlevered flows up to and including `sale_date`.
   * Terminal proceeds (if configured) are realized on `sale_date`.
   */
  sale_date?: DateWire | null;
  /**
   * Optional explicit gross sale price (terminal proceeds), before disposition costs.
   *
   * When set, this takes precedence over `terminal_cap_rate` for terminal proceeds.
   */
  sale_price?: Money | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional stabilized NOI override for direct cap.
   */
  stabilized_noi?: number | null;
  /**
   * Optional terminal cap rate for DCF (uses last NOI).
   */
  terminal_cap_rate?: number | null;
  /**
   * Optional terminal growth rate used to project `NOI_{N+1}` for exit valuation.
   *
   * Market convention for exit-cap terminal value is \(TV = NOI_{N+1} / cap\_rate\_exit\).
   * When not provided, defaults to 0 (uses last NOI as-is, i.e. a trailing-NOI
   * terminal value). Exactly **one** period of growth is applied to the last
   * NOI on/before the exit date — it is not compounded over any gap between
   * the last scheduled NOI and a later `sale_date`.
   * Validation range is \([-100\%, 20\%]\) to guard against configuration errors.
   */
  terminal_growth_rate?: number | null;
  /**
   * Valuation method (DCF or DirectCap).
   */
  valuation_method: RealEstateValuationMethod;
}
/**
 * Discounted Cash Flow instrument for corporate valuation.
 *
 * DCF values a company by discounting projected free cash flows and terminal value.
 * The equity value is calculated as: Enterprise Value - Net Debt (or structured bridge).
 *
 * # Equity Bridge
 *
 * [`equity_bridge`](Self::equity_bridge) is the single EV-to-equity channel; a
 * flat net-debt deduction sets only its `total_debt` and `cash`.
 *
 * # Discounting dates
 * Forecast receipts use their authored dates or exact period midpoints.
 * Terminal value uses its own date on the same ACT/365.25 clock.
 *
 * # Valuation Discounts
 *
 * Private company valuations can apply DLOM, DLOC, and other discounts via
 * [`valuation_discounts`](Self::valuation_discounts). These discounts apply
 * after the EV-to-equity bridge, so the reported enterprise value remains a
 * pre-discount enterprise value and does not equal discounted equity value
 * plus net debt.
 */
export interface DiscountedCashFlow {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Currency for all cashflows.
   */
  currency: Currency;
  /**
   * Dilutive securities (options, warrants, RSUs, convertibles) for treasury stock method.
   */
  dilution_securities?: DilutionSecurity[];
  /**
   * Equity bridge from enterprise value to equity value (debt, cash,
   * preferred equity, minority interest, non-operating assets and other
   * adjustments), in instrument currency.
   */
  equity_bridge: EquityBridge;
  /**
   * Explicit period free cash flows (date, amount pairs).
   */
  flows: [DateWire, Money][];
  /**
   * Authored receipt or actual midpoint timing for the explicit projection.
   */
  forecast_timing: ForecastTiming;
  /**
   * Unique identifier for the DCF.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Normalized signed annual FCFF at the terminal date, in instrument currency.
   * Required for Gordon and H-model, and absent for exit-multiple valuation.
   */
  normalized_annual_fcff?: Money | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Basic shares outstanding for per-share value calculation.
   */
  shares_outstanding?: number | null;
  /**
   * Terminal horizon on or after the final forecast end, independently discounted.
   */
  terminal_date: DateWire;
  /**
   * Terminal value specification.
   */
  terminal_value: TerminalValueSpec;
  /**
   * Valuation date (as-of date for the DCF).
   */
  valuation_date: DateWire;
  /**
   * Private company valuation discounts (DLOM, DLOC).
   */
  valuation_discounts?: ValuationDiscounts | null;
  /**
   * Weighted Average Cost of Capital (discount rate).
   */
  wacc: number;
}
/**
 * A dilutive security for the treasury stock method.
 *
 * Used to compute diluted shares outstanding from options, warrants,
 * RSUs, or convertible instruments.
 */
export interface DilutionSecurity {
  /**
   * Exercise or strike price per share (0.0 for RSUs/convertibles with no cost).
   */
  exercise_price: number;
  /**
   * Descriptive name (e.g., "Employee Stock Options").
   */
  name: string;
  /**
   * Number of shares issuable upon exercise/conversion.
   */
  quantity: number;
}
/**
 * Structured equity bridge for converting Enterprise Value to Equity Value.
 *
 * Standard professional bridge:
 * ```text
 * Equity = EV - Total Debt + Cash - Preferred Equity - Minority Interest
 *          + Non-Operating Assets + Σ(other adjustments)
 * ```
 *
 * Every [`DiscountedCashFlow`] carries one; a flat net-debt deduction is
 * written as `EquityBridge { total_debt, cash, ..Default::default() }`.
 */
export interface EquityBridge {
  /**
   * Cash and cash equivalents.
   */
  cash?: number;
  /**
   * Non-controlling (minority) interests.
   */
  minority_interest?: number;
  /**
   * Non-operating assets (excess cash, investments, real estate, etc.).
   */
  non_operating_assets?: number;
  /**
   * Named adjustments (e.g., unfunded pension, contingent liabilities).
   * Positive values increase equity; negative values decrease it.
   */
  other_adjustments?: [string, number][];
  /**
   * Preferred stock at liquidation preference.
   */
  preferred_equity?: number;
  /**
   * Total interest-bearing debt.
   */
  total_debt?: number;
}
/**
 * Valuation discounts for private company equity.
 *
 * Applied multiplicatively after the equity bridge:
 * ```text
 * FMV = Equity Value × (1 - DLOC) × (1 - DLOM) × (1 - other_discount)
 * ```
 *
 * The enterprise value reported by a DCF remains pre-discount. When discounts
 * are present, `enterprise_value - net_debt` reconciles to pre-discount
 * equity value, not to the discounted fair-market equity value.
 */
export interface ValuationDiscounts {
  /**
   * Discount for Lack of Control (0.0–1.0, e.g., 0.20 for 20%).
   */
  dloc?: number | null;
  /**
   * Discount for Lack of Marketability (0.0–1.0, e.g., 0.25 for 25%).
   */
  dlom?: number | null;
  /**
   * Additional discount (0.0–1.0).
   */
  other_discount?: number | null;
}
/**
 * Callable Range Accrual.
 *
 * Extends the existing range accrual concept with a Bermudan call provision
 * allowing the issuer to terminate early on specified call dates.
 *
 * The call decision interacts with the range accrual feature: the issuer
 * will call when the expected future value of remaining range accrual
 * coupons exceeds the call price (par). Pricing requires backward
 * induction (LSMC or HW tree) combined with forward range accrual
 * coupon simulation.
 *
 * # Pricing
 *
 * - **LSMC**: Simulate paths with HW1F short rate model. At each call
 *   date, compute continuation value via regression. Exercise if
 *   the call amount `notional * price_pct_of_par / 100` is below the
 *   continuation value.
 * - **HW Tree**: Build trinomial tree, attach range accrual cashflows
 *   at each node, apply backward induction with call decision.
 */
export interface CallableRangeAccrual {
  /**
   * Attributes.
   */
  attributes: Attributes;
  /**
   * Bermudan call provision.
   */
  call_provision: BermudanCallProvision;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Range accrual contract terms (no identity, attributes or overrides of their own).
   */
  range_accrual: RangeAccrualTerms;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Bermudan call provision for callable exotics.
 *
 * Allows the issuer to terminate the note on specified call dates
 * at a specified call price (typically par).
 */
export interface BermudanCallProvision {
  /**
   * Dates on which the issuer can call (must be sorted ascending).
   */
  call_dates: DateWire[];
  /**
   * End of the no-call (lockout) period. Call dates on or before this
   * date are dropped (exclusive bound); `None` means no lockout.
   */
  lockout_end?: DateWire | null;
  /**
   * Redemption price in percent of par (`100.0` = par). The pricer pays
   * `notional * price_pct_of_par / 100` at exercise.
   */
  price_pct_of_par: number;
}
/**
 * Contract terms of a range accrual note, without identity or pricing overrides.
 *
 * [`RangeAccrual`] flattens these terms into its own payload, and
 * [`CallableRangeAccrual`](crate::exotics::callable_range_accrual::CallableRangeAccrual)
 * nests them under `range_accrual`, so the callable note has exactly one
 * `id`, one `attributes` map and one set of pricing overrides.
 */
export interface RangeAccrualTerms {
  /**
   * How to interpret the range bounds (default: Absolute)
   */
  bounds_type?: BoundsType;
  /**
   * Coupon rate earned when in range (must be >= 0)
   */
  coupon_rate: number;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Rates forward curve that projects the observed index of a rate-linked range accrual.
   */
  forward_curve_id?: Id | null;
  /**
   * Rate-index identity (e.g. `USD-SOFR`) of a rate-linked range accrual.
   */
  index_id?: Id | null;
  /**
   * Contractual tenor of the observed rate index.
   */
  index_tenor?: Tenor | null;
  /**
   * Underlying level fixed at trade inception that scales relative bounds.
   *
   * Positive price in the units of `spot_id`, or a decimal rate for a
   * rate-linked note. Required when `bounds_type` is
   * `relative_to_initial_spot`, and rejected when it is `absolute`. It never
   * defaults to the current spot, which would move the contractual band.
   */
  initial_level?: number | null;
  /**
   * Lower bound of accrual range (interpretation depends on bounds_type)
   */
  lower_bound: number;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Observation dates for range checking (must be sorted ascending)
   */
  observation_dates: DateWire[];
  /**
   * Number of past observations that were in range (for mid-life valuations).
   * If None, past observations are not included in the accrual calculation.
   */
  past_observations_in_range?: number | null;
  /**
   * Optional payment date (defaults to last observation date)
   */
  payment_date?: DateWire | null;
  /**
   * Optional quanto adjustment parameters. When provided, applies a drift
   * correction for instruments whose payoff currency differs from the
   * underlying asset currency.
   */
  quanto?: QuantoSpec | null;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Contractual accrual-period start date.
   */
  start_date: DateWire;
  /**
   * Total number of past observations (for mid-life valuations).
   * Must be provided if `past_observations_in_range` is set.
   */
  total_past_observations?: number | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Upper bound of accrual range (must be > lower_bound)
   */
  upper_bound: number;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Bond future instrument.
 *
 * A standardized contract with a basket of eligible deliverables. The short
 * delivers the cheapest-to-deliver (CTD) bond, which valuation finds from the
 * basket each time. A change in yields can switch it.
 *
 * Give the future a one-bond basket to price it as if that bond were
 * delivered.
 */
export interface BondFuture {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes: Attributes;
  /**
   * Basket of deliverable bonds with conversion factors
   *
   * @minItems 1
   */
  deliverable_basket: [DeliverableBond, ...DeliverableBond[]];
  /**
   * First delivery date
   */
  delivery_start: DateWire;
  /**
   * Financing/discount curve identifier.
   *
   * Used to carry the deliverable bonds forward to the delivery date (the cost of
   * financing the position) whenever no explicit [`repo_curve_id`](Self::repo_curve_id)
   * is set. Must be provisionable as a discount curve in the market context.
   */
  discount_curve_id: Id;
  /**
   * Unique identifier for the contract
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Optional repo/financing curve identifier.
   *
   * When set, this curve is used for financing/carry calculations instead
   * of `discount_curve_id`. This allows capturing repo specials, where
   * specific collateral (e.g., on-the-run Treasuries) trades at rates
   * different from the general funding curve.
   *
   * If `None`, the `discount_curve_id` is used for financing calculations.
   */
  repo_curve_id?: Id | null;
  /**
   * Money-market day count of the implied repo rate: `act_360` for USD and
   * EUR contracts, `act_365f` for GBP contracts.
   */
  repo_day_count: RepoDayCountWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Standard listed position and lifecycle terms. `terms.multiplier` is the
   * currency value of one full price point (per-contract face / 100),
   * `terms.entry_price` the trade price per 100 face, `terms.last_trading_date`
   * the last trading day and `terms.settlement_date` the last delivery date.
   */
  terms: ListedFutureTerms;
}
/**
 * An eligible deliverable: the bond and its conversion factor.
 *
 * Pricing consumes the supplied factor and does not recalculate it. Use the
 * factor the exchange publishes for the security and delivery month.
 * [`super::ust_conversion_factor`] reproduces the CME calculation.
 */
export interface DeliverableBond {
  /**
   * Definition of the deliverable bond. A quoted clean price on the bond is
   * used as its market price; without one the bond is priced on its curve.
   */
  bond: Bond;
  /**
   * Positive conversion factor consumed by the model-price calculation.
   */
  conversion_factor: PositiveF64Wire;
}
/**
 * Unified structured credit instrument representation.
 *
 * This single type handles CLO, ABS, CMBS, and RMBS instruments using
 * composition for deal-specific differences.
 */
export interface StructuredCredit {
  /**
   * Attributes for scenario selection.
   */
  attributes: Attributes;
  /**
   * Business day convention for tranche payments (defaults to
   * ModifiedFollowing).
   */
  business_day_convention?: BusinessDayConvention | null;
  /**
   * Optional payment calendar identifier for schedule adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Assumed optional redemption for price-to-call analytics. A deal-scope
   * call liquidates the collateral at [`Self::liquidation_price_pct`] on
   * the first payment date at or after the call date and redeems every
   * note at the call price, ending the projection; a tranche-scope call
   * leaves the deal's cashflows unchanged and only truncates that class's
   * `*_to_call` metrics. `TrancheMetrics` always reports the to-maturity
   * figures (projected without the call) next to the twins.
   */
  call_assumption?: CallAssumption | null;
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: CardPortfolioSpec | null;
  /**
   * Clean-up call pool factor threshold as a decimal fraction of the
   * original balance (`0.10` = 10%).
   *
   * When the pool factor (current balance / original balance) drops below
   * this threshold, the deal is optionally redeemed and all outstanding
   * tranche balances are returned. Industry standard: typically 10%.
   *
   * Set to `None` to disable clean-up call (default).
   */
  cleanup_call_decimal?: number | null;
  /**
   * Key dates.
   * Deal closing date (issuance).
   */
  closing_date: DateWire;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: CorrelationStructure | null;
  /**
   * Collateral valuation rules for the OC tests: rating haircuts, the
   * value carried for defaulted collateral, the excess-CCC bucket and
   * discount obligations. `None` values performing collateral at par with
   * defaulted collateral at its modeled recovery. Attached to the template
   * waterfall by [`Self::create_waterfall`], and to a custom
   * [`Self::waterfall`] that carries no rules of its own.
   */
  coverage_rules?: CoverageRules | null;
  /**
   * Overcollateralization / interest-coverage tests evaluated each period.
   *
   * Each test names the tested class, its kind and level, and what a
   * failure does with the diverted interest. The synthesized template
   * places each test as a [`PaymentType::CoverageTest`] tier right after
   * the interest tier of its [`CoverageTestSpec::placement_tranche`]
   * (CLO/CBO: per-class interest tiers; ABS/RMBS/CMBS: after the single
   * interest tier, so only residual cash turbos). A custom
   * [`Self::waterfall`] receives them the same way. Only cash ranked below
   * the test position can be diverted. Empty (the default) means no
   * coverage tests run.
   */
  coverage_triggers?: CoverageTestSpec[];
  /**
   * Deal metadata (counterparties, identifiers).
   */
  deal_metadata?: Metadata;
  /**
   * Deal classification (ABS/CLO/CMBS/RMBS).
   */
  deal_type: DealType;
  /**
   * Required deterministic default model specification.
   */
  default_spec: DefaultModelSpec;
  /**
   * Optional roll-rate delinquency model with servicer advancing and loan
   * modification. Asset and rep-line pools only: the default model then
   * feeds the first delinquency bucket and only the roll out of the last
   * bucket charges off. See [`DelinquencyModel`].
   */
  delinquency?: DelinquencyModel | null;
  /**
   * Discount curve for valuation.
   */
  discount_curve_id: Id;
  /**
   * Senior transaction fees paid ahead of every note.
   *
   * `None` (the default) skips the fee tier. Use [`Self::with_standard_fees`]
   * to apply the deal-type calibration from `types/constants.rs`.
   */
  fees?: DealFees | null;
  /**
   * First payment date to tranches.
   */
  first_payment_date: DateWire;
  /**
   * Payment frequency for the structure.
   */
  frequency: Tenor;
  /**
   * Interest rate swaps settled through the waterfall: net receipts join
   * interest proceeds, net payments rank as senior or junior fees. See
   * [`HedgeSwap`].
   */
  hedge_swaps?: HedgeSwap[];
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Price at which the collateral is realized when the deal is called or
   * cleaned up, as a percent of par (`None` = par). The clean-up call is
   * only exercised when the liquidation proceeds, pending recoveries and
   * every cash account together cover the notes' claims.
   */
  liquidation_price_pct?: number | null;
  /**
   * How collateral losses reach the note balances.
   *
   * `None` (the default) selects the market convention for the deal type
   * via [`LossAllocationPolicy::default_for`]: realized-loss write-downs
   * for RMBS and CMBS, par-preserving balances for CLO/CBO/ABS/cards. Set
   * explicitly to override; see [`Self::effective_loss_allocation`].
   */
  loss_allocation?: LossAllocationPolicy | null;
  /**
   * When a collateral loss is booked: at default or when the defaulted
   * loan liquidates after the recovery lag.
   *
   * `None` (the default) selects the market convention for the deal type
   * via [`LossRecognition::default_for`]: at liquidation for RMBS and
   * CMBS, at default for CLO/CBO/ABS/cards. Set explicitly to override;
   * see [`Self::effective_loss_recognition`].
   */
  loss_recognition?: LossRecognition | null;
  /**
   * Optional market conditions; required for routes consuming `refi_rate`
   * (RefinancingBurnout stochastic prepayment).
   */
  market_conditions?: MarketConditions | null;
  /**
   * Legal final maturity date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Asset pool definition.
   */
  pool: AssetPool;
  /**
   * Required deterministic prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Whether the template waterfall pays senior fees and senior note
   * interest shortfalls from principal proceeds before any note is
   * redeemed (the CLO principal-waterfall convention).
   *
   * `None` (the default) follows the deal type: `true` for CLO/CBO,
   * `false` otherwise. Ignored by a custom [`Self::waterfall`], whose tiers
   * carry their own [`FundingSource`]; see
   * [`Waterfall::fund_senior_interest_from_principal`] and
   * [`Self::effective_principal_covers_senior_interest`].
   */
  principal_covers_senior_interest?: boolean | null;
  /**
   * Compounding of the deal's spread quotes: the Z-spread, discount margin
   * and spread risk of every note, and the OAS unless
   * `model_config.oas_quote_compounding` is set. Semiannual for US
   * securities, annual for most European ones, quarterly for CLOs and many
   * other floating notes. Never derived from the payment frequency.
   */
  quote_compounding: Compounding;
  /**
   * Buyer settlement date for clean/dirty price and spread metrics.
   * `None` uses the valuation date. Cashflows payable on or before settlement
   * belong to the seller; model PV remains measured on the valuation date.
   */
  quote_settlement_date?: DateWire | null;
  /**
   * Required deterministic recovery model specification.
   */
  recovery_spec: RecoveryModelSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional stochastic default model specification.
   */
  stochastic_default_spec?: StochasticDefaultSpec | null;
  /**
   * Optional stochastic prepayment model specification.
   */
  stochastic_prepay_spec?: StochasticPrepaySpec | null;
  /**
   * Optional stochastic recovery model for `price_stochastic`:
   * `LogisticNormal` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at the supplied flat recovery.
   */
  stochastic_recovery_spec?: RecoverySpec | null;
  /**
   * Scheduled lender draws on notes after closing, ascending by date
   * ([`TrancheDraw`]); empty for a fully funded structure.
   */
  tranche_draws?: TrancheDraw[];
  /**
   * Re-advance one note each revolving period up to its commitment and the
   * borrowing base ([`TrancheReadvance`]); `None` for no re-advances.
   */
  tranche_readvance?: TrancheReadvance | null;
  /**
   * Tranche structure.
   */
  tranches: TrancheStructure;
  /**
   * Custom payment waterfall used verbatim for pricing.
   *
   * `None` (the default) synthesizes the canonical sequential template from
   * the tranche structure ([`Waterfall::standard_sequential`]) plus any
   * [`Self::fees`]. When set, this waterfall is authoritative:
   * [`Self::create_waterfall`] returns it (with deal-level
   * [`Self::coverage_triggers`] appended) and no template is synthesized.
   * [`Self::waterfall_rules`] overlays (AFC, step-down, shifting interest,
   * controlled accumulation) still apply — they rewrite tiers generically by
   * `payment_type`, so they compose with custom structures.
   *
   * The waterfall also **defines each tranche's interest claim** (not just
   * cash allocation): an uncapped `TrancheInterest` recipient owes the full
   * coupon accrual, a `CappedTrancheInterest` recipient owes the capped
   * coupon (the capped-off portion is never owed and never defers), and a
   * debt tranche with **no** interest recipient owes nothing (a
   * principal-only class). Equity is exempt: its interest/principal split
   * is a reporting convention driven by the tranche's metadata coupon.
   *
   * Constraints, enforced by `validate_invariants` and at pricing time so
   * every construction path gets identical errors:
   * - every tranche referenced by a tier recipient or coverage trigger must
   *   exist in `tranches`, and tranche-keyed recipients must not target an
   *   equity tranche (the engine records equity flows under
   *   [`RecipientType::Equity`], paid via `ResidualCash`);
   * - at most one interest-type recipient may name a given tranche (the
   *   claim definition must be unambiguous);
   * - `fees` must be `None` — senior fees are expressed as *leading*
   *   [`PaymentType::Fee`] tiers of the custom waterfall, which then feed
   *   the IC numerator and excess-spread/reserve sizing exactly like
   *   template fees (fee tiers ranked below note interest are junior fees
   *   and are deliberately not netted as senior claims);
   * - the waterfall's `currency` must match the pool currency.
   */
  waterfall?: Waterfall | null;
  /**
   * Declarative waterfall rules (available-funds caps, etc.) layered onto the
   * base waterfall each period by the simulation engine. `None` reproduces the base
   * waterfall exactly.
   */
  waterfall_rules?: WaterfallRules | null;
}
/**
 * Assumed optional redemption on a date at a price.
 */
export interface CallAssumption {
  /**
   * For a deal-scope call: also redeem on the first payment date at or
   * after this many months past an early-amortization event, when that
   * comes before `date` (a facility's term-out clock starting at the
   * trigger). `None` keeps the scheduled date only.
   */
  after_early_amortization_months?: number | null;
  /**
   * Earliest redemption date; the call settles on the first payment date
   * at or after it.
   */
  date: DateWire;
  /**
   * Redemption price as a percent of the notes' current balance
   * (`100.0` = par; above par the premium is paid as interest, below par
   * the shortfall is a principal write-down).
   */
  price_pct: number;
  /**
   * Whole deal or a single class.
   */
  scope: CallScope;
}
/**
 * Collateral valuation rules for the OC tests: rating haircuts, the value
 * carried for defaulted collateral, the excess-CCC bucket and discount
 * obligations (CLO indenture conventions). Percentages are percent values
 * (`7.5` = 7.5%); haircuts are decimal fractions.
 */
export interface CoverageRules {
  /**
   * Advance rates and concentration limits evaluated by
   * `CoverageTestType::BorrowingBase` tests; `None` makes such a test a
   * validation error.
   */
  borrowing_base?: BorrowingBaseRules | null;
  /**
   * Excess-CCC bucket: collateral rated CCC+ and below beyond
   * `threshold_pct` of the performing pool is carried at market value or
   * excluded.
   */
  ccc_bucket?: CccBucketRule | null;
  /**
   * Value carried for defaulted collateral whose recovery cash has not yet
   * arrived.
   */
  defaulted_valuation?: DefaultedValuation;
  /**
   * Discount obligations: collateral bought below `price_threshold_pct` of
   * par is carried at its purchase price.
   */
  discount_obligation?: DiscountObligationRule | null;
  /**
   * Haircut applied to the par of performing collateral by rating bucket,
   * as a decimal fraction (`0.5` carries the asset at half par). Ratings
   * are looked up by their letter bucket (`B+`, `B` and `B-` all read the
   * `B` entry, see `CreditRating::bucket`). An `NR` entry applies to
   * unrated asset rows supplied by the caller; reinvestment purchases and
   * materialized instrument collateral are unrated by construction and
   * stay at par. Empty (the indenture par-value convention) by default.
   */
  rating_haircuts?: {
    [k: string]: number;
  };
}
/**
 * Excess-CCC bucket rule.
 */
export interface CccBucketRule {
  /**
   * `true` carries the excess at the assets' `market_price_pct` (assets
   * without a price stay at par); `false` excludes the excess entirely.
   */
  carry_at_market_value: boolean;
  /**
   * Share of the performing pool, in percent, that CCC+ and lower rated
   * collateral may occupy at par (`7.5` = 7.5%).
   */
  threshold_pct: number;
}
/**
 * Discount-obligation rule.
 */
export interface DiscountObligationRule {
  /**
   * Purchase price, in percent of par, below which an asset is a discount
   * obligation carried at its purchase price (`80.0` = 80% of par).
   */
  price_threshold_pct: number;
}
/**
 * One coverage test at a position in the waterfall.
 *
 * The ratio is computed on the period's collateral and note balances
 * (overcollateralization: collateral value over the tested class and every
 * class senior to it; interest coverage: interest collections net of senior
 * fees over the interest due to the same classes); the *position* of the
 * tier that carries the test decides which cash a failure can divert.
 */
export interface CoverageTestSpec {
  /**
   * What a failure does with the diverted interest.
   */
  action?: CoverageTestAction;
  /**
   * Cap on what a failure diverts, as a percent of the interest remaining
   * at the test tier (`50.0` diverts at most half); `None` diverts up to
   * the cure amount.
   */
  divert_pct?: number | null;
  /**
   * Unique test identifier, reported in `WaterfallDistribution::coverage_tests`
   * (`OC_<tranche>` / `IC_<tranche>` by convention).
   */
  id: string;
  /**
   * Overcollateralization or interest coverage.
   */
  kind: CoverageTestType;
  /**
   * Template placement of the test tier; `None` places it after the
   * tested tranche's own interest tier. Used only when the deal
   * synthesizes its waterfall; a custom waterfall places test tiers
   * explicitly.
   */
  placement?: CoveragePlacement | null;
  /**
   * Tested class; the ratio covers this class and every class senior to it.
   */
  tranche_id: string;
  /**
   * Minimum ratio that passes (1.20 means 120%).
   */
  trigger_level: number;
}
/**
 * Deal metadata (counterparties and identifiers).
 */
export interface Metadata {
  /**
   * Manager identifier (for CLO).
   */
  manager_id?: string | null;
  /**
   * Master servicer identifier (for CMBS/RMBS).
   */
  master_servicer_id?: string | null;
  /**
   * Servicer identifier (for ABS/RMBS/CMBS).
   */
  servicer_id?: string | null;
  /**
   * Special servicer identifier (for CMBS).
   */
  special_servicer_id?: string | null;
  /**
   * Trustee identifier (for ABS).
   */
  trustee_id?: string | null;
}
/**
 * An interest rate swap the deal pays and receives through its waterfall.
 */
export interface HedgeSwap {
  /**
   * Notional the flows track each period.
   */
  notional: SwapNotional;
  /**
   * Fee tier the net payments rank in.
   */
  priority: SwapPriority;
  /**
   * The swap; its `side` is the deal's side (`Pay` pays fixed and
   * receives floating), and its notional currency must be the deal's.
   */
  swap: InterestRateSwap;
}
/**
 * Market conditions that affect prepayment behavior.
 */
export interface MarketConditions {
  /**
   * Finite annual decimal refinancing rate for RefinancingBurnout incentives; may be negative.
   */
  refi_rate: number;
}
/**
 * A scheduled increase of one note's balance: the lender advances `amount`
 * into the deal on the first payment date at or after `date`; the cash
 * joins principal proceeds (recycled while the deal revolves).
 */
export interface TrancheDraw {
  /**
   * Amount advanced, in the deal currency.
   */
  amount: Money;
  /**
   * Earliest draw date; applied on the first payment date at or after it.
   */
  date: DateWire;
  /**
   * Id of the note drawn.
   */
  tranche_id: string;
}
/**
 * Re-advance one note each revolving period up to its commitment and the
 * borrowing base (`coverage_rules.borrowing_base` on the live collateral):
 * the draw is `max(0, min(commitment, borrowing base) − balance)`.
 */
export interface TrancheReadvance {
  /**
   * Commitment the note's balance may be drawn up to, in the deal currency.
   */
  commitment: Money;
  /**
   * Id of the note re-advanced.
   */
  tranche_id: string;
}
/**
 * Collection of tranches forming the capital structure
 */
export interface TrancheStructure {
  /**
   * Ordered tranches (typically sorted by payment priority)
   */
  tranches: Tranche[];
}
/**
 * Structured credit tranche with attachment/detachment points
 */
export interface Tranche {
  /**
   * Lower structural boundary as a percent of the capital structure
   * (`0.0` for the first-loss class). `None` until
   * [`TrancheStructure::new`] derives it from the balance shares in
   * payment-priority order; a declared value must match that share
   * within the structure's thickness tolerance.
   */
  attach_pct?: number | null;
  /**
   * Attributes for scenario selection
   */
  attributes: Attributes;
  /**
   * Interest specification
   */
  coupon: RateSpec;
  /**
   * Current outstanding balance (after amortization and losses)
   */
  current_balance: Money;
  /**
   * Day count convention for interest accrual
   */
  day_count: DayCount;
  /**
   * Accumulated deferred interest (if payment has been deferred)
   */
  deferred_interest: Money;
  /**
   * Upper structural boundary as a percent of the capital structure
   * (`100.0` for the most senior class); derived like
   * [`Self::attach_pct`](field@Self::attach_pct) when `None`.
   */
  detach_pct?: number | null;
  /**
   * Payment characteristics
   */
  frequency: Tenor;
  /**
   * Interest coverage trigger specification
   */
  ic_trigger?: CoverageTrigger | null;
  /**
   * Unique tranche identifier
   */
  id: Id;
  /**
   * Legal final maturity date
   */
  maturity: DateWire;
  /**
   * Whether the coupon is a non-deferrable claim the template pays from
   * principal proceeds when interest proceeds fall short (and the deal's
   * `principal_covers_senior_interest` allows it). `None` follows the
   * seniority convention: senior notes are non-deferrable, every other
   * class defers.
   */
  non_deferrable?: boolean | null;
  /**
   * Coverage test triggers
   */
  oc_trigger?: CoverageTrigger | null;
  /**
   * Size and balances
   */
  original_balance: Money;
  /**
   * Whether interest shortfalls capitalize into tranche balance (PIK accretion).
   *
   * When `true`, unpaid interest is added to the outstanding tranche balance
   * and accrues interest in subsequent periods (payment-in-kind).
   * When `false` (default for debt tranches), shortfalls are tracked but do
   * NOT increase the balance, matching standard CLO/ABS indenture treatment
   * where shortfalls are paid from future interest collections.
   */
  pik_enabled?: boolean;
  /**
   * Credit rating (if rated by agencies)
   */
  rating?: CreditRating | null;
  /**
   * Tranche characteristics
   */
  seniority: TrancheSeniority;
}
/**
 * Coverage-test trigger specification for a tranche or deal.
 */
export interface CoverageTrigger {
  /**
   * Date on which the breach was recorded, if one has occurred.
   */
  breach_date?: DateWire | null;
  /**
   * Consequence applied while the trigger is breached.
   */
  consequence: TriggerConsequence;
  /**
   * Optional higher coverage ratio required to cure a breach.
   */
  cure_level?: number | null;
  /**
   * Breach threshold, expressed as a coverage ratio (1.20 means 120%).
   */
  trigger_level: number;
}
/**
 * Main waterfall engine with tier-based distribution
 */
export interface Waterfall {
  /**
   * Collateral valuation rules for the OC tests; `None` values collateral
   * at par with defaulted assets at recovery.
   */
  coverage_rules?: CoverageRules | null;
  /**
   * Base currency
   */
  currency: Currency;
  /**
   * Ordered payment tiers, including [`PaymentType::CoverageTest`] positions
   */
  tiers: WaterfallTier[];
}
/**
 * Waterfall tier: a payment step with recipients, or a coverage-test
 * position ([`PaymentType::CoverageTest`]) carrying `tests` and no recipients.
 */
export interface WaterfallTier {
  /**
   * How to allocate within tier
   */
  allocation_mode: AllocationMode;
  /**
   * Collection account(s) this tier draws on; `None` uses
   * [`FundingSource::default_for`] the tier's `payment_type`. See
   * [`Self::effective_funding`].
   */
  funding?: FundingSource | null;
  /**
   * Unique tier identifier
   */
  id: string;
  /**
   * Payment type classification
   */
  payment_type: PaymentType;
  /**
   * Priority order (lower = higher priority)
   */
  priority: number;
  /**
   * Recipients in this tier (empty for a coverage-test tier)
   */
  recipients: Recipient[];
  /**
   * Coverage tests evaluated at this position (only for
   * [`PaymentType::CoverageTest`] tiers; empty otherwise). Every test in
   * one tier shares the same [`CoverageTestAction`].
   */
  tests?: CoverageTestSpec[];
}
/**
 * Individual payment recipient within a tier
 */
export interface Recipient {
  /**
   * How to calculate payment amount
   */
  calculation: PaymentCalculation;
  /**
   * Unique identifier
   */
  id: string;
  /**
   * Recipient type
   */
  recipient_type: RecipientType;
  /**
   * Weight for pro-rata distribution (None = equal weight)
   */
  weight?: number | null;
}
/**
 * Declarative, additively-applied waterfall rules layered onto a deal's base
 * waterfall.
 *
 * Each sub-spec is optional; when none are present the resolved waterfall is
 * identical to the base waterfall. The simulation engine applies them to
 * each period's copy of the waterfall.
 */
export interface WaterfallRules {
  /**
   * Available-funds / net-WAC cap on named tranches' interest.
   */
  afc?: AfcSpec | null;
  /**
   * Controlled accumulation: accumulate principal into a funding account and
   * repay the investor as a bullet at the accumulation end.
   */
  controlled_accumulation?: ControlledAccumulationSpec | null;
  /**
   * Early amortization: end a revolving period early on a performance breach
   * (master-trust style), switching the deal into amortization.
   */
  early_amortization?: EarlyAmortizationSpec | null;
  /**
   * Excess-spread (spread-account) capture and draw.
   */
  excess_spread?: ExcessSpreadSpec | null;
  /**
   * Reserve account target, replenishment, excess release and final
   * principal cover.
   */
  reserve?: ReserveAccountSpec | null;
  /**
   * Shifting interest: senior receives a scheduled (declining) share of
   * principal. Mutually exclusive with `step_down` (both govern principal
   * allocation); `shifting_interest` takes precedence when both are set.
   */
  shifting_interest?: ShiftingInterestSpec | null;
  /**
   * Step-down: switch principal allocation to pro-rata after a date when the
   * step-down trigger passes.
   */
  step_down?: StepDownSpec | null;
  /**
   * Targeted-overcollateralization amortization: notes are paid down each
   * period to the amount that holds the pool's overcollateralization at
   * the target, with the excess released to the residual holder.
   */
  target_oc?: TargetOcSpec | null;
}
/**
 * Controlled-accumulation specification for revolving (master-trust) deals.
 *
 * Between `start_date` and `bullet_date` the deal is in its controlled-
 * accumulation period: collected pool principal is held in a principal funding
 * account (investor balances stay flat, no pass-through paydown) rather than
 * recycled or distributed. At the first payment date on or after `bullet_date`
 * the entire account is released into the waterfall as a single bullet
 * principal payment. Accumulation is suspended while a revolving/reinvestment
 * period is still active (which recycles principal) and on early amortization
 * (which pays principal down immediately).
 *
 * `start_date` is typically the revolving-period end and `bullet_date` the
 * note's expected maturity (and at/before the legal final maturity, so the
 * release occurs before the deal winds down). If the deal terminates before
 * the bullet date (cleanup call, pool exhaustion, or a bullet date beyond the
 * last payment), any residual funding-account balance is swept to the
 * outstanding tranches senior-first at deal end, so accumulated principal is
 * never stranded.
 */
export interface ControlledAccumulationSpec {
  /**
   * Date the accumulated funding account is released as a bullet payment.
   */
  bullet_date: DateWire;
  /**
   * First date principal is accumulated into the funding account.
   */
  start: DateWire;
}
/**
 * Early-amortization specification for revolving (master-trust) deals.
 *
 * While a deal's reinvestment/revolving period is active, principal is recycled
 * and the investor (tranche) balances are held flat. If cumulative losses reach
 * `max_cumulative_loss` or the trailing excess spread falls below
 * `min_excess_spread_3m`, an early-amortization event is triggered: the
 * revolving period ends immediately and the deal begins paying principal down
 * (amortizing) even before its scheduled revolving-period end.
 */
export interface EarlyAmortizationSpec {
  /**
   * Cumulative-loss fraction (decimal, of the original pool balance) at or
   * above which the revolving period ends early and amortization begins.
   * `None` disables the loss test.
   */
  max_cumulative_loss?: number | null;
  /**
   * Annualized excess spread (decimal of the opening pool balance: pool
   * interest less debt coupons due, fees paid and net charge-offs) whose
   * three-period trailing average, once it falls below this floor, ends the
   * revolving period for good. `None` disables the excess-spread test.
   */
  min_excess_spread_3m?: number | null;
}
/**
 * Excess-spread / spread-account specification.
 *
 * Each period the account captures residual interest (that would otherwise be
 * distributed to equity) up to `target_balance`, and draws down to cover debt
 * tranche interest shortfalls — providing credit enhancement from excess
 * spread. At termination it pays deferred debt coupons; a breached loss trap
 * then applies remaining interest to debt principal before releasing the
 * surplus to the residual holder. Without `trap_loss_decimal` (and with no
 * breached coverage trigger) the account never repays principal: a note
 * written down at legal final gets nothing from it, and the residual holder
 * receives the captured interest at termination instead of as it was earned.
 */
export interface ExcessSpreadSpec {
  /**
   * Target funded balance of the spread account (currency units).
   */
  target_balance: Money;
  /**
   * Optional cumulative-loss fraction (decimal, e.g. `0.05` = 5% of the
   * original pool) at or above which terminal spread-account cash repays
   * debt principal after deferred coupons. Any surplus reaches the residual
   * holder. `None` releases surplus after deferred coupons without this
   * interest-to-principal transfer.
   */
  trap_loss_decimal?: number | null;
}
/**
 * Deal reserve account rules for the template waterfall.
 *
 * The account starts at `AssetPool::reserve_account`. Every period the
 * target is resolved from the live pool; a `ReserveReplenishment` recipient
 * after the last note coupon and the junior fees tops the account up from
 * interest proceeds (`replenish`), the balance above the target is released
 * into the waterfall's interest proceeds (`release_excess`), and the account
 * covers senior fees and note coupons whenever interest proceeds fall short.
 * At legal final the balance retires note principal by priority
 * (`covers_principal_at_final`) or goes straight to the residual holder.
 */
export interface ReserveAccountSpec {
  /**
   * At legal final, apply the balance to unpaid note principal by
   * priority before the residual holder. Defaults to `true`; `false`
   * releases it to the residual holder.
   */
  covers_principal_at_final?: boolean;
  /**
   * Release any balance above the target into the period's interest
   * proceeds. Defaults to `true`.
   */
  release_excess?: boolean;
  /**
   * Top the account up from interest proceeds after the note coupons and
   * junior fees. Defaults to `true`.
   */
  replenish?: boolean;
  /**
   * Required balance, re-evaluated every period.
   */
  target: ReserveTarget;
}
/**
 * Shifting-interest principal allocation (non-agency senior/sub RMBS).
 *
 * Scheduled principal is always paid pro-rata by current balance; the
 * schedule governs *unscheduled* principal (prepayments and recoveries).
 * Under [`ShiftMode::ShiftOfSubordinate`] (the default) each step is the
 * fraction of the subordinates' pro-rata share that shifts to the senior:
 * `1.0` is the full lockout, later steps (`0.7`, `0.6`, ...) release the
 * subordinates' share progressively, `0.0` is pro-rata. Under
 * [`ShiftMode::SeniorShare`] each step is the senior's share of unscheduled
 * principal directly. While any of `triggers` fails the shift reverts to the
 * full lockout regardless of the schedule.
 */
export interface ShiftingInterestSpec {
  /**
   * How the schedule values are read; `ShiftOfSubordinate` by default.
   */
  mode?: ShiftMode;
  /**
   * Schedule ascending by `months_from_closing`; each step's `senior_decimal`
   * is read per `mode`.
   */
  schedule: ShiftingInterestStep[];
  /**
   * Id of the senior tranche that receives the shifted principal.
   */
  senior_id: string;
  /**
   * Performance tests that must all pass for the schedule to apply; while
   * any fails the senior takes every unscheduled dollar (lockout).
   */
  triggers?: StepDownTrigger[];
}
/**
 * One step of a shifting-interest schedule: the senior's share of principal
 * from `months_from_closing` onward (until the next step).
 */
export interface ShiftingInterestStep {
  /**
   * Months from closing at which this senior share takes effect.
   */
  months_from_closing: number;
  /**
   * Senior share of principal (decimal, `1.0` = 100% lockout) from this step.
   */
  senior_decimal: number;
}
/**
 * Step-down specification for senior/subordinate principal allocation.
 *
 * Principal is paid sequentially (senior first) until the deal seasons past
 * `step_down_date`; from then on, *if* every configured [`StepDownTrigger`]
 * passes, principal switches to pro-rata across the debt tranches, releasing
 * subordination to the juniors. While any trigger is breached the deal reverts
 * to sequential, so the switch is re-evaluated every period (non-sticky). An
 * empty `triggers` list steps down purely on the date.
 */
export interface StepDownSpec {
  /**
   * Earliest date principal may switch to pro-rata.
   */
  step_down_date: DateWire;
  /**
   * Performance triggers; all must pass for the step-down to take effect.
   */
  triggers: StepDownTrigger[];
}
/**
 * Targeted overcollateralization amortization (auto and consumer ABS).
 *
 * Each period the notes are paid down to the amount that leaves the pool's
 * overcollateralization (`pool − notes`) at the target: the larger of
 * `fraction_of_current` of the pool balance after the period's collections and
 * `floor_fraction_of_original` of the cut-off balance. The required principal
 * distribution is `max(0, notes − max(pool − target, 0))`, paid to the
 * notes by priority from interest proceeds first and principal proceeds
 * for the rest; the collections above it are released to the residual
 * holder.
 */
export interface TargetOcSpec {
  /**
   * Floor on the target as a decimal fraction of the original (cut-off)
   * pool balance; `0.0` for no floor.
   */
  floor_fraction_of_original?: number;
  /**
   * Target overcollateralization as a decimal fraction of the current
   * pool balance (after the period's collections).
   */
  fraction_of_current: number;
}
/**
 * An independently held note priced through its originating deal's waterfall.
 */
export interface StructuredCreditTranche {
  deal: StructuredCredit;
  id: Id;
  tranche_id: string;
}
/**
 * Levered real estate equity = unlevered asset + financing.
 *
 * Value convention:
 * - `PV_equity = PV_asset - PV_financing` (financing valued from lender perspective).
 *
 * Return/coverage metrics are computed from a simplified equity cashflow schedule:
 * - Initial outflow: `-(purchase_price + Σ acquisition_costs)` at `as_of`
 * - Financing funding legs on/after `as_of` are included as equity inflows
 * - Interim equity CFs: `(NOI - CapEx) - debt_service_cash`
 * - Exit: `(sale_proceeds - financing_payoff)` at the asset horizon (`asset.sale_date`, else the last NOI date)
 *
 * Carry and theta on an existing holding follow the marked asset less its
 * financing. They exclude the hypothetical acquisition used to compute IRR
 * and respect each component's settlement dates.
 */
export interface LeveredRealEstateEquity {
  /**
   * Underlying unlevered asset.
   */
  asset: RealEstateAsset;
  /**
   * Attributes for tagging and scenarios.
   */
  attributes: Attributes;
  /**
   * Currency (must match asset currency; financing PV is validated at valuation time).
   */
  currency: Currency;
  /**
   * Supported borrower liabilities, valued from the lender perspective and
   * netted from asset PV.
   */
  financing?: RealEstateFinancing[];
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Priceable composite instrument containing an unresolved policy and resolved state.
 *
 * Valuation and risk use the current `spec` and `state` exactly as stored.
 * Call [`Self::rebalance`] to obtain a distinct instrument with newly resolved
 * quantities. Direct field edits must preserve the specification/state invariants.
 */
export interface CompositeInstrument {
  /**
   * Instrument-owned pricing inputs.
   *
   * A composite has no pricing model of its own, so this must stay empty;
   * set quotes and model inputs on each leg instead.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   *
   * Also applied to every leg as defaults: a leg's own setting wins, and
   * `bump_config.adaptive_bumps` is enabled on a leg when either sets it.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Scenario-only pricing adjustments.
   *
   * Applied to the composite value after leg aggregation.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Economic definition and future rebalance policy.
   */
  spec: CompositeSpec;
  /**
   * Frozen quantities used for every valuation until explicit rebalance.
   */
  state: CompositeState;
}
/**
 * Unresolved composite definition and rebalance policy.
 */
export interface CompositeSpec {
  /**
   * Scenario-selection and reporting metadata.
   */
  attributes: Attributes;
  /**
   * Positive return denominator per composite unit.
   */
  capital: Money;
  /**
   * Ordered market FX direction for whole-composite FX01.
   */
  fx01_pair?: FxPair | null;
  /**
   * Stable composite instrument identifier.
   */
  id: Id;
  /**
   * Self-contained underlying instrument definitions.
   */
  legs: CompositeLegSpec[];
  /**
   * Dates on which explicit dynamic resolution becomes eligible.
   */
  rebalance_rule: RebalanceRule;
  /**
   * Currency in which value, P&L, additive risk, and capital are reported.
   */
  reporting_currency: Currency;
  /**
   * Rule used to resolve quantities at initialization and rebalance.
   */
  weighting_method: WeightingMethod;
}
/**
 * FX pair identifier using base/quote currency ordering.
 */
export interface FxPair {
  /**
   * Base currency (numerator).
   */
  base: Currency;
  /**
   * Quote currency (denominator).
   */
  quote: Currency;
}
/**
 * One self-contained leg in a composite specification.
 */
export interface CompositeLegSpec {
  /**
   * Canonical typed definition of the underlying instrument.
   */
  instrument: InstrumentJson;
  /**
   * Stable identifier of the embedded instrument; must equal `instrument.id()`.
   */
  instrument_id: Id;
  /**
   * Signed leg score: the resolved unit quantity under
   * [`WeightingMethod::FixedQuantity`] and a scale-free signed target score
   * that every dynamic method normalizes.
   */
  score: number;
}
/**
 * Expression AST for structural DAG planning.
 *
 * Deserialization is strict (`deny_unknown_fields`): unknown fields on
 * inbound payloads are rejected rather than silently ignored.
 */
export interface Expr {
  /**
   * The actual expression node.
   */
  node: ExprNode;
}
/**
 * Immutable holdings state used by pricing, risk, scenarios, and history.
 */
export interface CompositeState {
  /**
   * Date from which the resolved quantities are effective.
   */
  effective_date: DateWire;
  /**
   * Resolved top-level quantities in specification order.
   */
  resolved_legs: ResolvedCompositeLeg[];
  /**
   * Finite scalar inputs retained for rebalance audit and reproducibility.
   */
  weighting_inputs: {
    [k: string]: number;
  };
}
/**
 * Immutable resolved quantity for one top-level composite leg.
 */
export interface ResolvedCompositeLeg {
  /**
   * Identifier of the corresponding leg specification.
   */
  instrument_id: Id;
  /**
   * Signed quantity held from the state's effective date until the next rebalance.
   */
  quantity: number;
}
/**
 * Configuration for basket pricing behaviour.
 */
export interface BasketPricingConfig {
  /**
   * FX policy hint for conversions when constituent currency != basket currency.
   */
  fx_policy: FxConversionPolicy;
}
/**
 * Parameters of [`ForecastSpec::Bootstrap`].
 */
export interface BootstrapParams {
  /**
   * At least 2 observations in the line's base units, oldest first.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * What to resample; defaults to growth rates.
   */
  mode: ForecastBootstrapMode;
  /**
   * Random seed; the same seed reproduces the same path.
   */
  seed: SeedWire;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Parameters of a method with only the cross-cutting bounds.
 */
export interface BoundsParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Per-level minimum-bucket-size thresholds used to gate fold-up of sparse
 * hierarchy buckets.
 */
export interface BucketSizeThresholds {
  /**
   * Threshold per hierarchy level. Levels beyond `per_level.len()` use the
   * default of 5.
   */
  per_level: number[];
}
/**
 * Reconciles retained earnings in every model period:
 * `closing = opening + net income + dividend effect + direct adjustments`.
 *
 * The first opening is the explicit `opening_balance` at the first period
 * boundary; each later opening is the close of the immediately adjacent
 * prior period. All inputs share one ownership scope, compatible units and
 * one currency; the check performs no FX conversion.
 *
 * # Sign convention
 *
 * * `net_income_node` is signed: a profit increases retained earnings and
 *   a loss decreases it.
 * * `dividends_node` is, by default
 *   ([`SignConventionPolicy::MagnitudePositive`]), a non-negative magnitude
 *   that the identity subtracts; a negative magnitude is rejected. Under
 *   [`SignConventionPolicy::InflowPositive`] it is a signed amount the
 *   identity adds.
 * * `other_adjustments` are signed entries recorded directly in retained
 *   earnings, each a distinct node included once. A restatement appears
 *   once: in an already-restated opening balance or as one such entry.
 *
 * Omit a dividend or adjustment series only when it does not apply; a
 * configured series without a value makes the period coverage_finding, and a
 * known zero is a typed zero. Monetary comparisons are exact and scalar
 * ones compensated. The relative reference of the tolerance is
 * `|opening retained earnings|`, with no floor. The check passes only when
 * every period is complete and within tolerance.
 */
export interface RetainedEarningsReconciliation {
  /**
   * Node for dividends recognized in retained earnings in each period.
   */
  dividends_node?: Id | null;
  /**
   * Sign convention of `dividends_node`. Defaults to
   * [`SignConventionPolicy::MagnitudePositive`].
   */
  dividends_sign_convention?: SignConventionPolicy;
  /**
   * Node for net income of each period, signed.
   */
  net_income_node: Id;
  /**
   * Opening retained earnings at the start of the model's first period.
   */
  opening_balance: DatedOpening;
  /**
   * Signed direct retained-earnings entries, each a distinct node.
   */
  other_adjustments?: Id[];
  /**
   * Node for the closing retained-earnings balance of each period.
   */
  retained_earnings_node: Id;
  /**
   * Absolute tolerance override in the balance units; replaces both terms
   * of the suite's [`CheckConfig`](crate::checks::CheckConfig) allowance.
   */
  tolerance?: number | null;
  [k: string]: unknown;
}
/**
 * An explicit opening balance at the first period boundary of a
 * roll-forward identity.
 */
export interface DatedOpening {
  /**
   * Date of the balance: the start of the model's first period.
   */
  date: DateWire;
  /**
   * The balance on that date, in the units and currency of the
   * reconciled balance node. A known zero is a typed zero.
   */
  value: AmountOrScalar;
}
/**
 * Reconciles closing cash to opening cash plus classified cash flows and
 * separately identified adjustments, and independently reconciles total
 * classified cash flows to CFO + CFI + CFF.
 *
 * The roll-forward is evaluated for every model period:
 * `closing = opening + total cash flow + adjustments`. The first opening is
 * the explicit `opening_balance` at the first period boundary; each later
 * opening is the close of the immediately adjacent prior period. Cash
 * inflows are positive and outflows negative. All inputs share one cash
 * scope, compatible units and one currency; the check performs no FX
 * conversion.
 *
 * The component identity `total cash flow = CFO + CFI + CFF` runs for every
 * period when all three component nodes are configured, and not at all when
 * none is; configuring only some of them is an error.
 *
 * Monetary comparisons are exact and scalar ones compensated. The relative
 * reference of the tolerance is `|opening cash|` for the roll-forward and
 * `|total cash flow|` for the components, with no floor. A comparison with
 * a missing input is incomplete; the check passes only when every enabled
 * comparison is complete and within tolerance.
 */
export interface CashReconciliation {
  /**
   * Signed FX and cash-scope adjustment nodes, each included once.
   */
  adjustment_nodes?: Id[];
  /**
   * Node for the closing cash balance of each period.
   */
  cash_balance_node: Id;
  /**
   * Node for cash from financing.
   */
  cff_node?: Id | null;
  /**
   * Node for cash from investing.
   */
  cfi_node?: Id | null;
  /**
   * Node for cash from operations; configure all three components or
   * none.
   */
  cfo_node?: Id | null;
  /**
   * Opening cash at the start of the model's first period.
   */
  opening_balance: DatedOpening;
  /**
   * Absolute tolerance override in the cash units; replaces both terms of
   * the suite's [`CheckConfig`](crate::checks::CheckConfig) allowance.
   */
  tolerance?: number | null;
  /**
   * Node for total classified cash flow of each period, inflows positive.
   */
  total_cash_flow_node: Id;
  [k: string]: unknown;
}
/**
 * Checks that every required node has a value in every period of the
 * selected scope.
 *
 * The required nodes and the period scope (actuals, forecasts or both) are
 * stated explicitly. An observation that is missing, or unavailable for a
 * stated reason, makes the covered scope incomplete: it is a coverage
 * finding, and the check's outcome is `incomplete`. A typed zero is a valid
 * observation. A scope with no required node or no period in it examines
 * nothing and is `unevaluated`. `evaluated` counts the required cells
 * examined; the findings list the missing and unavailable ones.
 *
 * A required node the model does not know, or one listed twice, is a
 * configuration error.
 */
export interface MissingValueCheck {
  /**
   * Nodes that must have a value in every in-scope period.
   */
  required_nodes: Id[];
  /**
   * Which periods are in scope: all, actuals only or forecasts only.
   */
  scope: PeriodScope;
  [k: string]: unknown;
}
/**
 * Flags finite values with an unexpected sign (revenue below zero, an
 * expense above zero).
 *
 * **Advisory only**: every finding is `Severity::Warning`, so the check
 * never fails. Zero is valid in either group, and a cell without a value is
 * not examined: mandatory sign rules belong to the operation that owns
 * them (the retained-earnings dividend convention, for example).
 *
 * A node the model does not know, a node listed twice, or a node in both
 * groups is a configuration error.
 */
export interface SignConventionCheck {
  /**
   * Nodes expected to be non-positive.
   */
  negative_nodes?: Id[];
  /**
   * Nodes expected to be non-negative.
   */
  positive_nodes?: Id[];
  [k: string]: unknown;
}
/**
 * Detects values that are not valid numbers: a NaN or an infinity.
 *
 * **Gating**: findings are `Severity::Error`, so one invalid value fails
 * the check, whether or not any other check requires the cell. A typed
 * zero is valid, and a cell that is missing, masked or unavailable for a
 * stated reason is not a value and is not examined: coverage belongs to
 * [`MissingValueCheck`](super::MissingValueCheck).
 *
 * The covered nodes are selected explicitly: all modeled nodes, or a named
 * list in which an unknown or repeated identifier is a configuration
 * error. A cell in a period the model's plan does not have, and a node
 * whose result units contradict the model's, are errors.
 */
export interface NonFiniteCheck {
  /**
   * The nodes to check: `"all"` or a list of node identifiers.
   */
  nodes: NodeSelection;
  [k: string]: unknown;
}
/**
 * Per-factor-type bump magnitudes for finite-difference sensitivity engines.
 *
 * Unknown fields are rejected on deserialization: every field here has a
 * serde default, so a typo'd key (e.g. `"credit_bp"`) would otherwise be
 * silently dropped and the bump would silently revert to 1.0.
 */
export interface BumpSizeConfig {
  /**
   * Default credit bump in CDS par-spread basis points: the issuer's stored
   * par spreads move by this amount and the hazard curve is re-solved, for
   * curve-mapped and hierarchy credit factors alike (never a
   * hazard-intensity bp, which is about `(1 − R)` of a spread bp).
   */
  credit_bp?: number;
  /**
   * Relative percent bump for equities and commodity price curves (`5.0` moves `80` to `84`).
   */
  equity_pct?: number;
  /**
   * Relative percent bump for FX spot (`1.0` multiplies spot by `1.01`).
   */
  fx_pct?: number;
  /**
   * Per-factor overrides that take precedence over factor-type defaults.
   */
  overrides?: {
    [k: string]: number;
  };
  /**
   * Default rates bump in basis points.
   */
  rates_bp?: number;
  /**
   * Default volatility bump in vol points (`1.0` = one vol point =
   * `0.01` absolute vol).
   */
  vol_points?: number;
}
/**
 * The outcome of one calibration, independent of any later transformations.
 */
export interface CalibrationOutcome {
  /**
   * Whether the original fit passed its recorded acceptance policy.
   */
  accepted: boolean;
  /**
   * Required external evaluators keyed by curve ID, excluding their recipe sidecars.
   */
  dependencies: {
    [k: string]: unknown;
  };
  /**
   * Original evaluator, excluding the recipe itself and post-fit FX policy.
   */
  output: {
    [k: string]: unknown;
  };
  /**
   * Implementation and release that produced this record.
   */
  producer: string;
  /**
   * Signed quote residuals in present value per unit of notional.
   */
  residuals_per_unit: {
    [k: string]: number;
  };
}
/**
 * Market identities of a calibrated cap/floor volatility strip.
 */
export interface CapFloorHullWhiteKey {
  /**
   * Discount curve used for premium and coupon present values.
   */
  discount_curve_id: Id;
  /**
   * Projection curve used for the coupon's term forward rate.
   */
  forward_curve_id: Id;
  /**
   * Contractual rate index defining the quoted caplet schedule.
   */
  index_id: Id;
}
/**
 * Complete fitted model for one cap/floor strip.
 */
export interface CapFloorHullWhiteModel {
  /**
   * Valuation date at which the volatility clock starts.
   */
  base_date: DateWire;
  /**
   * Mean reversion in inverse model years, finite and positive.
   */
  kappa: number;
  /**
   * Market roles identifying the fitted strip.
   */
  key: CapFloorHullWhiteKey;
  /**
   * Volatility fitted together with this mean reversion.
   */
  volatility: CapFloorHullWhiteVolatility;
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
    [k: string]: Money;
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
    [k: string]: CovenantBreach[];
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
    [k: string]: Money;
  };
  /**
   * Every FX conversion applied to form the consolidated `totals`, by
   * period: the currency pair, the rate, the date it was read on and how
   * it was obtained. Empty when every instrument is in the reporting
   * currency.
   */
  fx_conversions?: {
    [k: string]: FxConversionRecord[];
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
  reporting_currency?: Currency | null;
  /**
   * Closing reserve account balances by reserve id and period (for example
   * `"dsra"`). Populated only when `WaterfallSpec::reserves` is non-empty.
   */
  reserve_balances?: {
    [k: string]: {
      [k: string]: Money;
    };
  };
  /**
   * Total cash deposited into reserve accounts (replenishment plus trapped
   * cash retained in reserves) in each period, in the waterfall currency.
   */
  reserve_funding?: {
    [k: string]: Money;
  };
  /**
   * Total cash released from reserve accounts (debt-service draws plus
   * excess releases) in each period, in the waterfall currency.
   */
  reserve_release?: {
    [k: string]: Money;
  };
  /**
   * Residual cash the company retains per period: the cash left after the
   * payment stack when `Equity` is not a priority, and zero when it is.
   *
   * Only populated for periods in which a waterfall ran.
   */
  retained_cash?: {
    [k: string]: Money;
  };
  /**
   * Total dynamic revolving-credit liquidity draws funded by the waterfall
   * in each period, in the waterfall currency.
   *
   * Populated only for periods in which a waterfall with
   * `revolver_liquidity` ran; zero when no draw was needed.
   */
  revolver_draws?: {
    [k: string]: Money;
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
  accrued_interest: Money;
  /**
   * Revolving-credit facility commitment in force at the period close
   * (`0` before issue or on/after maturity). `Some` on evaluator-produced
   * breakdowns of a revolving credit facility.
   */
  commitment?: Money | null;
  /**
   * Outstanding debt balance at period end
   */
  debt_balance: Money;
  /**
   * Signed distress cash that settled in the period: recoveries, accrual
   * paid on default and protection payments, in the company's cash
   * perspective (a receipt positive, a payment negative). It is outside
   * scheduled debt service: it is no interest, principal or fee amount,
   * no waterfall claim, and changes no principal. The dated rows are in
   * [`CapitalStructureCashflows::distress_cash`]. `Some` on
   * evaluator-produced breakdowns.
   */
  distress_cash?: Money | null;
  /**
   * Fee cash the company received in the period: a rebate of a fee it
   * paid. A receipt, reported apart from `fees` and never a waterfall
   * claim. Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  fee_rebates?: Money | null;
  /**
   * Fees (commitment fees, etc.)
   */
  fees: Money;
  /**
   * Principal established by funding that took effect in the period:
   * draws and issuance at their explicit principal effect, whatever cash
   * was received. `Some` on evaluator-produced breakdowns of a borrowing.
   */
  funding_principal?: Money | null;
  /**
   * Signed company cash of the funding rows that settled in the period:
   * positive for proceeds received (net of any discount), negative for
   * cash paid. It is the cash, not the principal it establishes. `Some`
   * on evaluator-produced breakdowns of a borrowing.
   */
  funding_proceeds?: Money | null;
  /**
   * Cash interest already due and still unpaid at the period close:
   * overdue arrears carried as a claim into the next period. It is separate
   * from `accrued_interest`, which is interest earned but not yet due.
   * Positive amount in the breakdown's currency. Always `Some` on
   * breakdowns produced by the evaluator or the waterfall; `None` on
   * hand-built breakdowns.
   */
  interest_arrears?: Money | null;
  /**
   * Cash interest payments (coupons, floating resets)
   */
  interest_expense_cash: Money;
  /**
   * PIK (payment-in-kind) interest accrued but not paid in cash
   */
  interest_expense_pik: Money;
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
  interest_income_cash?: Money | null;
  /**
   * Letters of credit outstanding at the period close on a revolving
   * credit facility. `Some` on evaluator-produced breakdowns of a
   * revolving credit facility.
   */
  lc_outstanding?: Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `MandatoryPrepayment` priority (`WaterfallSpec.mandatory_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  mandatory_prepayment?: Money | null;
  /**
   * Original issue discount and upfront fees amortized in the period, a
   * non-cash financing cost apart from `interest_expense_cash` and
   * `interest_expense_pik`. Term loans follow the effective-interest method;
   * a revolver spreads its upfront fee evenly over the commitment. Outside
   * the waterfall. `Some` on evaluator-produced breakdowns of a term loan or
   * revolver.
   */
  oid_amortization?: Money | null;
  /**
   * Unamortized discount and upfront fees written off in the period because
   * a term loan was prepaid or either facility ended early. Non-cash. A part
   * prepayment writes off the share of principal it repaid. With
   * `prepayment_premium` it is the loss on extinguishment. `Some` as for
   * `oid_amortization`.
   */
  oid_write_off?: Money | null;
  /**
   * Outstanding debt balance at period start, before this period's draws,
   * repayments and PIK capitalization. Positive amount in the breakdown's
   * currency. On `totals` it is the sum across instruments.
   *
   * Always `Some` on breakdowns produced by the evaluator. `None` on
   * hand-built breakdowns and on JSON written before this field existed.
   */
  opening_balance?: Money | null;
  /**
   * Call premium paid in cash with the period's prepayments, above the
   * principal they repaid. It is part of neither `principal_payment` nor
   * interest expense. Zero when no premium was owed, and negative when a
   * refinancing called the debt below par. Same currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  prepayment_premium?: Money | null;
  /**
   * Face already paid for whose reduction takes effect after the period
   * close. It is still part of `debt_balance` and is reserved from further
   * prepayment until then. Positive amount in the breakdown's currency;
   * `Some` on evaluator-produced breakdowns.
   */
  principal_advance_reserve?: Money | null;
  /**
   * Scheduled principal cash due and still unpaid at the period close,
   * carried as a claim into the next period. It is a cash obligation
   * separate from `debt_balance`, which follows the contract's effective
   * dates whether or not the cash was paid. Positive amount in the
   * breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_arrears?: Money | null;
  /**
   * Principal repayments (amortization, maturity)
   */
  principal_payment: Money;
  /**
   * Scheduled principal cash whose face reduction is already effective
   * and whose payment falls due after the period close: owed, not yet
   * due. `debt_balance` is already net of that face. Positive amount in
   * the breakdown's currency; `Some` on evaluator-produced breakdowns.
   */
  principal_pending?: Money | null;
  /**
   * Principal cash the company received back in the period: a refund of a
   * repayment. A receipt, reported apart from `principal_payment`; the
   * balance moves only through the row's explicit principal effect.
   * Positive amount in the breakdown's currency; `Some` on
   * evaluator-produced breakdowns.
   */
  repayment_refunds?: Money | null;
  /**
   * Dynamic liquidity draw funded by the waterfall on a revolving credit
   * facility in this period (`0` when no dynamic draw occurred). `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  revolver_draw?: Money | null;
  /**
   * Scheduled cash interest that fell due in the period under the
   * borrowing's contractual schedule, recognized once on its due date
   * whether or not it was paid. It excludes PIK, fees, arrears settled
   * from an earlier period and hedge flows. Positive amount in the
   * breakdown's currency. `Some` on evaluator-produced breakdowns of a
   * borrowing; `None` for a hedge and on hand-built breakdowns.
   */
  scheduled_cash_interest_due?: Money | null;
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
  scheduled_principal?: Money | null;
  /**
   * Scheduled principal that fell due in the period under the borrowing's
   * contractual schedule (amortization and maturity), recognized once on
   * its due date whether or not it was paid. It excludes prepayments,
   * sweeps, arrears settled from an earlier period and advance payments.
   * Same sign, currency and absence rule as
   * [`Self::scheduled_cash_interest_due`].
   */
  scheduled_principal_due?: Money | null;
  /**
   * Part of `principal_payment` paid by the excess-cash-flow sweep at the
   * waterfall's `Sweep` priority. Zero when no waterfall ran. Same sign,
   * currency and absence rule as [`Self::scheduled_principal`].
   */
  sweep_prepayment?: Money | null;
  /**
   * Discount and upfront fees not yet amortized or written off at the period
   * close: the amount by which the carrying value of the debt is below
   * `debt_balance`. `Some` as for `oid_amortization`.
   */
  unamortized_oid?: Money | null;
  /**
   * Undrawn borrowing capacity at the period close:
   * `max(commitment - debt_balance - lc_outstanding, 0)`. `Some` on
   * evaluator-produced breakdowns of a revolving credit facility.
   */
  undrawn_capacity?: Money | null;
  /**
   * Part of `principal_payment` paid at the waterfall's
   * `VoluntaryPrepayment` priority (`WaterfallSpec.voluntary_prepayment`).
   * Zero when no waterfall ran. Same sign, currency and absence rule as
   * [`Self::scheduled_principal`].
   */
  voluntary_prepayment?: Money | null;
}
/**
 * Immutable captured breach episode and its cure and consequence progress.
 */
export interface CovenantBreach {
  /**
   * Completed action ID for incurrence breaches; `None` for maintenance.
   */
  action_id?: string | null;
  /**
   * Actual value that caused the breach (`None` for indeterminate breaches).
   */
  actual_value?: CovenantValue | null;
  /**
   * Agreement rounding actually applied when the breach was assessed.
   */
  applied_rounding?: ComparisonRounding | null;
  /**
   * Inequality direction captured at breach (used for numerical recovery).
   */
  bound_kind?: BoundKind | null;
  /**
   * Date of the first confirmed breach.
   */
  breach_date: DateWire;
  /**
   * Dated applied prefix of `consequences` for a single target `instrument_id`; retries resume at `len()`.
   */
  consequence_applications?: ConsequenceApplication[];
  /**
   * Consequences captured immutably from the effective specification at breach.
   */
  consequences: CovenantConsequence[];
  /**
   * Stable covenant instance identifier matching `Covenant::label`.
   */
  covenant_id: string;
  /**
   * Human-readable description aligned with the effective threshold at breach.
   */
  covenant_type: string;
  /**
   * Dated cure evidence when the episode has been cured.
   */
  cure?: CureRecord | null;
  /**
   * Captured cure rule governing whether and when numerical recovery may close this episode.
   */
  cure_rule: CureRule;
  /**
   * Stable episode identifier unique across `breach_history`.
   */
  episode_id: string;
  /**
   * Indeterminate reason when a contractual-breach election triggered this episode.
   */
  indeterminate_reason?: IndeterminateReason | null;
  /**
   * Scope of the breached covenant.
   */
  scope: CovenantScope;
  /**
   * Effective threshold captured at breach.
   */
  threshold?: CovenantValue | null;
  /**
   * Source of the captured threshold.
   */
  threshold_source?: ThresholdSource | null;
}
/**
 * Agreement-specified rounding applied before covenant compliance comparison.
 */
export interface ComparisonRounding {
  /**
   * Rounding mode specified by the credit agreement.
   */
  mode: RoundingMode;
  /**
   * Decimal places to round to (`0..=28`).
   */
  scale: number;
}
/**
 * Immutable dated record of a committed consequence application.
 */
export interface ConsequenceApplication {
  /**
   * Zero-based position in `CovenantBreach::consequences`.
   */
  action_index: number;
  /**
   * Date on which the consequence was committed.
   */
  applied_date: DateWire;
  /**
   * Consequence action executed.
   */
  consequence: CovenantConsequence;
  /**
   * Stable breach episode identifier.
   */
  episode_id: string;
  /**
   * Target instrument or facility identifier.
   */
  instrument_id: string;
  /**
   * Recorded outcome (`Applied` for committed prefix entries).
   */
  outcome: ConsequenceApplicationOutcome;
}
/**
 * Dated evidence recording how and when a breach episode cured.
 */
export interface CureRecord {
  /**
   * Permitted cure basis.
   */
  basis: CureBasis;
  /**
   * Calendar date on which cure occurred.
   */
  cured_date: DateWire;
  /**
   * Non-blank description or reference for the cure evidence.
   */
  evidence: string;
  /**
   * Observed value demonstrating numerical recovery when applicable.
   */
  observed_value?: CovenantValue | null;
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
  amount: Money;
  /**
   * Capital-structure identifier of the instrument.
   */
  instrument_id: string;
  /**
   * The cashflow kind: `recovery`, `accrued_on_default` or
   * `protection_payment`.
   */
  kind: CFKind;
  /**
   * Actual payment date of the cash.
   */
  payment_date: DateWire;
}
/**
 * One FX conversion applied to consolidate capital-structure totals.
 */
export interface FxConversionRecord {
  /**
   * Inclusive period-close date the rate was read on.
   */
  date: DateWire;
  /**
   * Native currency converted from.
   */
  from: Currency;
  /**
   * Units of `to` per unit of `from` (1.20 converts EUR 1 to USD 1.20).
   */
  rate: number;
  /**
   * How the rate was obtained: `direct` for a quoted pair, `triangulated`
   * when it was built through the FX matrix's pivot currency.
   */
  source: string;
  /**
   * Reporting currency converted to.
   */
  to: Currency;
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
  carried: Money;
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
  paid: Money;
  /**
   * Call premium paid in cash on top of `paid`, each loan's rounded to the
   * currency's minor unit. Zero for a prepayment at par.
   */
  premium: Money;
  /**
   * Principal the priority requested: the mandatory or voluntary amount, or
   * the sweep fraction of positive excess cash flow.
   */
  requested: Money;
  /**
   * `requested - paid`.
   */
  unpaid: Money;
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
  commitment_fee_delta_bp: DecimalWire;
  /**
   * First day of the new pricing.
   */
  effective_date: DateWire;
  /**
   * Capital-structure identifier of the facility.
   */
  instrument_id: string;
  /**
   * Margin this source adds to the loan's own, in basis points. Zero once the
   * source no longer applies.
   */
  margin_delta_bp: DecimalWire;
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
  date: DateWire;
  /**
   * Upfront fees of the replacement, paid from the proceeds.
   */
  fees: Money;
  /**
   * Gate metric at the previous close, when there is a gate and a value.
   */
  gate_value?: number | null;
  /**
   * Principal of the replacement.
   */
  issued: Money;
  /**
   * Proceeds left for the company: the new money, and any part of a cent by
   * which the issue was rounded up.
   */
  new_money: Money;
  /**
   * Call premium paid from the proceeds, negative for a call below par.
   */
  premium: Money;
  /**
   * Principal of the retired debt paid from the proceeds.
   */
  principal_repaid: Money;
  /**
   * Cash raised, after the replacement's discount and before its upfront fees.
   */
  proceeds: Money;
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
  uncovered: Money;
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
    [k: string]: CovenantObservationBinding;
  };
  /**
   * Agreement-specified policy governing competing breach consequences.
   */
  conflict_policy: ConsequenceConflictPolicy;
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
  specs: CovenantSpec[];
  /**
   * Optional lender waivers and threshold amendments.
   */
  waivers?: CovenantWaiver[];
}
/**
 * Bind one contractual covenant metric, denominator, or springing trigger to a named statement node.
 */
export interface CovenantObservationBinding {
  /**
   * Exact statement node identifier, with no name fallback.
   */
  node: string;
  /**
   * Expected monetary or ratio units.
   */
  unit: CovenantStatementUnit;
}
/**
 * Agreement-specified conflict resolution rules for competing breach consequences.
 */
export interface ConsequenceConflictPolicy {
  /**
   * Rule for combining multiple `AccelerateMaturity` actions.
   */
  accelerate_maturity: MaturityConflictRule;
  /**
   * Rule for combining multiple `CashSweep` actions.
   */
  cash_sweep: SweepConflictRule;
  /**
   * Rule for combining multiple `CashTrap` actions targeting the same reserve.
   */
  cash_trap: SweepConflictRule;
  /**
   * Rule for combining multiple `RateIncrease` actions.
   */
  rate_increase: RateConflictRule;
}
/**
 * Covenant evaluation specification with explicit metric and denominator bindings.
 */
export interface CovenantSpec {
  /**
   * Operative covenant terms.
   */
  covenant: Covenant;
  /**
   * Explicit denominator metric ID required for all built-in leverage and coverage
   * ratios, and optionally permitted for `Custom` covenants.
   */
  denominator_metric_id?: Id | null;
  /**
   * Exact metric ID for numeric covenants; must be `None` for qualitative covenants.
   */
  metric_id?: Id | null;
  /**
   * Time-varying threshold schedule overriding the static threshold from each date onward.
   */
  threshold_schedule?: ThresholdSchedule | null;
}
/**
 * Financial covenant terms with explicit scope, cadence, activation, cure, and consequences.
 *
 * No operative field defaults on construction or deserialization.
 */
export interface Covenant {
  /**
   * Optional agreement-specified rounding applied prior to comparison.
   */
  comparison_rounding?: ComparisonRounding | null;
  /**
   * Ordered actions taken if the covenant is breached (may be empty `[]`).
   */
  consequences: CovenantConsequence[];
  /**
   * Type of covenant (leverage, coverage, monetary, custom, basket, or qualitative).
   */
  covenant_type: CovenantType;
  /**
   * Explicit cure period in calendar days, or `None` for immediate enforcement
   * with no automatic numerical recovery. `Some(0)` protects the breach date itself.
   */
  cure_period_days: number | null;
  /**
   * Treatment of invalid ratio domains (defaults to `Indeterminate`).
   */
  indeterminate_policy?: IndeterminatePolicy;
  /**
   * Whether the covenant is currently active.
   */
  is_active: boolean;
  /**
   * Required instance label disambiguating covenants of the same type.
   *
   * Reports, waivers, and breach history key off this exact string.
   */
  label: string;
  /**
   * Whether the covenant is maintenance or incurrence.
   */
  scope: CovenantScope;
  /**
   * Optional activation condition for springing covenants.
   */
  springing_condition?: SpringingCondition | null;
  /**
   * Nominal test frequency recorded by the agreement (caller owns actual test dates).
   */
  test_frequency: Tenor;
}
/**
 * Optional activation condition for springing covenants.
 */
export interface SpringingCondition {
  /**
   * Metric that controls activation (e.g., revolver utilization).
   */
  metric_id: Id;
  /**
   * Inclusive threshold test applied deterministically to the metric.
   */
  test: ThresholdTest;
}
/**
 * A covenant waiver or threshold amendment granted by lenders.
 */
export interface CovenantWaiver {
  /**
   * Amended threshold (`None` = full waiver suppressing evaluation).
   */
  amended_threshold?: CovenantValue | null;
  /**
   * Stable instance identifier of the waived covenant (from [`Covenant::label`]).
   */
  covenant_id: string;
  /**
   * Free-text description of the waiver terms.
   */
  description: string;
  /**
   * Inclusive start date of the waiver period.
   */
  effective_date: DateWire;
  /**
   * Inclusive end date of the waiver period (`None` = open-ended).
   */
  expiry_date?: DateWire | null;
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
  reporting_currency?: Currency | null;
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
  margin_step_bp: DecimalWire;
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
  commitment_fee_delta_bp?: DecimalWire;
  /**
   * Change to the margin the loan states, in basis points (`-25` is 0.25% less).
   * It is measured against the loan's own margin, not the previous tier.
   */
  margin_delta_bp: DecimalWire;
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
  new_money?: Money | null;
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
  pik_fraction: DecimalWire;
  /**
   * Optional interest-rate margin step-up in basis points applied while the
   * PIK election is active (for example `75` for +75 bp during PIK, stepped
   * back down when reverting to cash). Defaults to `0`.
   */
  pik_margin_step_bp?: DecimalWire;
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
  rule: ProceedsSweepRule;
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
  opening_balance: Money;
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
 * Optional path and lattice diagnostics for the base price.
 */
export interface CaptureRequest {
  /**
   * Actual physical trajectories, including retained economic observations.
   */
  paths?: PathRequest | null;
  /**
   * Consecutive complete levels of the actual pricing lattice.
   */
  tree?: TreeWindow | null;
}
/**
 * Selection and retained contents of priced paths. Outcomes are always kept.
 * Disable states, events and cashflows for a scalar-only export.
 */
export interface PathRequest {
  /**
   * Retain typed cash emissions, schedules and dated discount factors.
   */
  cashflows?: boolean;
  /**
   * Exact sample size in physical paths. Omit for all paths.
   */
  count?: number | null;
  /**
   * Retain observed decisions, triggers and other economic events.
   */
  events?: boolean;
  /**
   * All trajectories or a fixed seeded subset.
   */
  mode: PathMode;
  /**
   * Include available read-only payoff snapshots at observed knots.
   */
  payoffs?: boolean;
  /**
   * Independent, unsigned 64-bit selection seed encoded as a decimal string.
   */
  seed?: SeedWire | null;
  /**
   * Retain the model's named state coordinates at the actual knots.
   */
  states?: boolean;
}
/**
 * Consecutive levels to retain, limited by both level count and node count.
 * Defaults to at most the first five complete levels and 4,096 nodes.
 */
export interface TreeWindow {
  /**
   * Maximum number of levels including the first, from 1 to 256.
   */
  levels?: number;
  /**
   * Maximum total number of nodes, from 1 to 100,000. A level that
   * does not fit and every subsequent level are excluded.
   */
  max_nodes?: number;
  /**
   * First retained level, counted from zero at the root of the actual grid.
   */
  start_step?: number;
}
/**
 * Monetary emission retaining separate observation and payment clocks.
 */
export interface CapturedCashflow {
  /**
   * Signed undiscounted cash and contractual currency.
   */
  amount: Money;
  /**
   * Source component of this cashflow.
   */
  component: string;
  /**
   * Applied factor from payment back to the valuation instant, including off-grid payments.
   */
  discount_factor?: number | null;
  /**
   * Contractual payment date, when supplied.
   */
  payment_date?: DateWire | null;
  /**
   * Actual payment in model years, when supplied.
   */
  payment_time?: number | null;
  /**
   * Index of the emitting knot.
   */
  step: number;
  /**
   * Time of emission in model years.
   */
  time: number;
}
/**
 * One priced trajectory. Coordinates are stored in knot-major order.
 */
export interface CapturedPath {
  /**
   * False for the primary leg, true for the reflected leg, absent for unpaired draws.
   */
  antithetic?: boolean | null;
  /**
   * Pathwise bank discounts from valuation to dated cash and recoveries.
   */
  bank_discounts?: [DateWire, number][] | null;
  /**
   * Timed emissions for paths without a product schedule.
   */
  cashflows: CapturedCashflow[];
  /**
   * Discounted control value on the same innovations as the target payoff.
   */
  control?: number | null;
  /**
   * Aligned observations. Numerical knots without a contractual date contain null.
   */
  dates: (DateWire | null)[];
  /**
   * Signed lender draw-option cost, when applicable.
   */
  draw_option_cost?: number | null;
  /**
   * Decisions and other observations in execution order.
   */
  events: PricingEvent[];
  /**
   * Independent simulation group containing this trajectory.
   */
  group: number;
  /**
   * Other named economic outcomes calculated by the instrument.
   */
  outcomes: {
    [k: string]: number;
  };
  /**
   * Physical ID of the other leg, even when it was not selected.
   */
  partner?: number | null;
  /**
   * Original zero-based physical trajectory ID.
   */
  path_id: number;
  /**
   * Optional intermediate payoff snapshots, one per observed step when requested.
   */
  payoffs: (number | null)[];
  /**
   * Point index within the Sobol replicate.
   */
  point_index?: number | null;
  /**
   * Discounted value used in pricing, in dataset currency.
   */
  pv: number;
  /**
   * Zero-based randomized Sobol replicate.
   */
  replicate?: number | null;
  /**
   * Full contractual schedule including principal, fixings and day count.
   */
  schedule?: CashFlowSchedule | null;
  /**
   * Exact pre-discount settlement in dataset currency, when applicable.
   */
  settlement?: Money | null;
  /**
   * Supplemental grid coordinates in step-major order using the simulation factors.
   */
  simulation_states?: number[];
  /**
   * Additional simulation knots in model years since the valuation date when
   * the pricing grid differs from the contractual observation schedule.
   */
  simulation_times?: number[];
  /**
   * Actual factor values flattened by step then coordinate.
   */
  states: number[];
  /**
   * Final economically active knot if the payoff stopped before the simulation horizon.
   */
  termination_step?: number | null;
  /**
   * Exact observed knots in model years, ending at termination.
   */
  times: number[];
}
/**
 * Economic observation including the alternatives available at that decision.
 */
export interface PricingEvent {
  /**
   * Estimated continuation at the decision, where evaluated.
   */
  continuation?: number | null;
  /**
   * Intrinsic or immediate exercise value, where evaluated.
   */
  exercise?: number | null;
  /**
   * Action or observation in the owning engine's vocabulary.
   */
  kind: string;
  /**
   * Index of the receiving knot, zero at origin.
   */
  step: number;
  /**
   * Actual observation time in model years, including off-grid events.
   */
  time: number;
  /**
   * Observed value in the action's units, if present.
   */
  value?: number | null;
}
/**
 * Detailed carry decomposition.
 *
 * When available, breaks carry into sub-components:
 * - **coupon_income**: Net cashflows (coupons, interest) received during the period
 * - **pull_to_par**: PV convergence toward par (time effect at flat yield)
 * - **roll_down**: Curve shape benefit from aging along a sloped curve
 * - **funding_cost**: Cost of financing the position
 *
 * Carry and endpoint P&L are both gross of financing:
 * `coupon_income + pull_to_par + roll_down = total`. Funding remains a
 * separately identified overlay; net financed carry is `total - funding_cost`.
 * Metrics-based attribution adds FundingCost back to the net CarryTotal metric.
 *
 * In metrics-based attribution, these fields are populated from pre-computed
 * carry decomposition metrics when available. In repricing-based attribution
 * methods, pull-to-par uses a flat curve that inverts the instrument's YTM
 * compounding convention, and `funding_cost` is isolated when a funding/repo
 * curve is configured and present on the carry market.
 *
 * `coupon_income` and `roll_down` are typed as [`SourceLine`] so that
 * callers with a `CreditFactorModel` may further split them into rates and
 * credit components.
 *
 * # Reference
 *
 * Bloomberg PORT decomposes carry into Carry (coupon/funding), Curve Roll-Down,
 * and Shift as distinct P&L components. `docs/REFERENCES.md#campisi-2000`
 */
export interface CarryDetail {
  /**
   * Coupon/interest income received during the period (with optional
   * rates / credit split).
   */
  coupon_income?: SourceLine | null;
  /**
   * Cost of financing the position. Pure rates, never split.
   */
  funding_cost?: Money | null;
  /**
   * PV convergence toward par (time effect at flat yield).
   *
   * The wire field is a single unsplit `Money` (v1 schema). When a
   * `CreditFactorModel` drives the carry split, its rates / credit shares
   * (same `s / (r + s)` ratio as `coupon_income`) enter
   * [`CreditCarryDecomposition::rates_carry_total`] and
   * [`CreditCarryDecomposition::credit_carry_total`], so those two totals
   * partition [`CarryDetail::total`] exactly.
   */
  pull_to_par?: Money | null;
  /**
   * Curve shape benefit from aging along a sloped curve, with optional
   * rates / credit split.
   *
   * This field includes slide/rolldown effects separate from pure pull-to-par.
   * On repricing paths where the full split is unavailable, the price-carry
   * residual is folded here so the partition invariant always holds.
   */
  roll_down?: SourceLine | null;
  /**
   * Gross carry P&L. Equals `CarryTotal + FundingCost` on the metrics-based
   * path, or the repricing-based time drift plus coupons paid on the
   * reprice paths. The populated sub-lines always partition this total.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * One source-line of carry, optionally split into rates / credit components.
 *
 * Used for `CarryDetail.coupon_income` and `CarryDetail.roll_down`. When no
 * `CreditFactorModel` is supplied to attribution, `rates_part` and
 * `credit_part` are both `None` and `total` carries the canonical scalar
 * value. When a model is supplied, the two parts sum to `total` at
 * 1e-8 absolute tolerance.
 */
export interface SourceLine {
  /**
   * Credit-only contribution (populated only when a credit factor model
   * drove the split).
   */
  credit_part?: Money | null;
  /**
   * Rates-only contribution (populated only when a credit factor model
   * drove the split).
   */
  rates_part?: Money | null;
  /**
   * Total signed amount for this line (always populated).
   */
  total: Money;
}
/**
 * The two values a check compared, their difference and the tolerance it
 * allowed.
 *
 * Recorded for every numeric comparison a check performs, whether it passed
 * or failed, so the verdict can be reconstructed from exported data: the
 * comparison fails exactly when `|difference| > tolerance`.
 *
 * Every value is typed in the units of the compared nodes: exact money in
 * their currency, or a scalar. `difference` is the one exact residual the
 * check computed (an exact sum for money), not a difference of the two
 * recorded sides; `tolerance` is an absolute amount in the same units.
 */
export interface CheckComparison {
  /**
   * Observed (left-hand) value, in the compared nodes' units.
   */
  actual: AmountOrScalar;
  /**
   * Signed residual `actual - expected`, in the same units.
   */
  difference: AmountOrScalar;
  /**
   * Value the identity requires (right-hand side), in the same units.
   */
  expected: AmountOrScalar;
  /**
   * Stable snake_case name of the identity that was tested (for example
   * `"balance_sheet_articulation"` or `"cash_flow_components"`); a check
   * that tests several identities per period uses a distinct label for each.
   */
  identity: string;
  /**
   * Period the comparison was evaluated for, if it is period-specific.
   */
  period?: string | null;
  /**
   * Absolute tolerance applied to `|difference|`, in the same units. This
   * is the effective tolerance: the per-check override when one is
   * configured, otherwise
   * `max(default_tolerance, default_relative_tolerance * |reference|)`.
   */
  tolerance: AmountOrScalar;
  [k: string]: unknown;
}
/**
 * Configuration parameters that govern check execution.
 *
 * The identity tolerance is zero unless one is stated: an identity then
 * holds only when its two sides are equal. An explicit tolerance allows
 * `|difference| <= max(default_tolerance, default_relative_tolerance *
 * |reference|)`, where the reference is the identity owner's (total assets
 * for the balance sheet, for example); a difference equal to the allowance
 * is within tolerance. A per-check absolute override replaces both terms.
 *
 * `materiality_threshold` and `min_severity` are reporting filters for
 * advisory findings. They never change a verdict, and they never remove an
 * error-severity finding, a coverage finding or a recorded comparison.
 */
export interface CheckConfig {
  /**
   * **Relative** tolerance as a fraction of the identity's reference
   * value (1e-9 allows 10 on a reference of 1e10). Zero, the default,
   * disables the relative term.
   */
  default_relative_tolerance?: number;
  /**
   * **Absolute** tolerance for equality comparisons, in the units of the
   * compared values (0.01 is one cent when nodes are in whole dollars).
   * Zero, the default, requires exact equality.
   */
  default_tolerance?: number;
  /**
   * Advisory findings whose absolute materiality is below this threshold
   * are left out of the report. Error-severity and coverage findings are
   * always reported.
   */
  materiality_threshold?: number;
  /**
   * Minimum severity an advisory finding must have to appear in the
   * report. Coverage findings are always reported.
   */
  min_severity?: CheckSeverity;
}
/**
 * A single finding produced by a check for a specific period or node.
 */
export interface CheckFinding {
  /**
   * Identifier of the check that produced this finding.
   */
  check_id: string;
  /**
   * The failed numeric comparison behind this finding (actual, expected and
   * tolerance). `None` for findings that do not compare two numbers:
   * skipped periods, missing or non-finite inputs, sign-convention
   * warnings, and formula checks without a tolerance (a formula check
   * with a tolerance compares its value against zero).
   */
  comparison?: CheckComparison | null;
  /**
   * True for a coverage finding: required data was missing or unavailable,
   * so the check could not evaluate the period or cell it names. A
   * coverage finding makes its check incomplete and is never removed by
   * the reporting filters.
   */
  coverage?: boolean;
  /**
   * Materiality context, if applicable.
   */
  materiality?: Materiality | null;
  /**
   * Human-readable description of the issue.
   */
  message: string;
  /**
   * Node identifiers involved in the finding.
   */
  nodes?: Id[];
  /**
   * Period the finding relates to, if applicable.
   */
  period?: string | null;
  /**
   * Severity of the finding.
   */
  severity: CheckSeverity;
  [k: string]: unknown;
}
/**
 * Materiality context attached to a finding, describing its quantitative
 * significance.
 */
export interface Materiality {
  /**
   * Absolute amount of the discrepancy.
   */
  absolute: number;
  /**
   * Human-readable label for the reference (e.g. "total_assets").
   */
  reference_label: string;
  /**
   * The reference (denominator) value used when computing `relative`.
   */
  reference_value: number;
  /**
   * Discrepancy as a decimal fraction of the reference value (0.025 is 2.5%);
   * `None` when the fraction is undefined (a zero reference) or does not apply.
   */
  relative?: number | null;
  [k: string]: unknown;
}
/**
 * Full report aggregating all [`CheckResult`]s from a check run.
 */
export interface CheckReport {
  /**
   * Verdict of the suite from the unfiltered check outcomes: `fail` when
   * any check failed, else `incomplete` when any check is incomplete,
   * else `pass` when at least one check passed, else `unevaluated` (an
   * empty suite, or one with no applicable check).
   */
  outcome: CheckOutcome;
  /**
   * Individual results for each check, in declared order.
   */
  results: CheckResult[];
  /**
   * Aggregate summary.
   */
  summary: CheckSummary;
  [k: string]: unknown;
}
/**
 * Outcome of a single check execution.
 */
export interface CheckResult {
  /**
   * Category this check belongs to.
   */
  category: CheckCategory;
  /**
   * Identifier of the check.
   */
  check_id: string;
  /**
   * Human-readable name of the check.
   */
  check_name: string;
  /**
   * Every numeric comparison the check evaluated, passing and failing
   * alike, in evaluation order. A passing check therefore still reports
   * the actual value, expected value and tolerance it was judged on.
   * Unlike `findings`, this list is not reduced by the suite's
   * `min_severity` / `materiality_threshold` reporting filters. Empty for
   * checks that do not compare two numbers, for periods a check skipped,
   * and for reports serialized before this field existed.
   */
  comparisons?: CheckComparison[];
  /**
   * Number of periods or cells the check examined.
   */
  evaluated: number;
  /**
   * Findings produced by the check. The suite's `min_severity` and
   * `materiality_threshold` filters remove advisory findings only: an
   * error-severity or coverage finding is always retained.
   */
  findings: CheckFinding[];
  /**
   * Verdict of the check, decided from all of its findings before the
   * suite's reporting filters: `fail` on an error-severity finding, else
   * `incomplete` on a coverage finding, else `unevaluated` when
   * `evaluated` is zero, else `pass`.
   */
  outcome: CheckOutcome;
  [k: string]: unknown;
}
/**
 * Aggregate counts for a completed check run.
 */
export interface CheckSummary {
  /**
   * Total number of error-severity findings across all checks.
   */
  errors: number;
  /**
   * Number of checks whose outcome is `fail` (an error-severity finding).
   */
  failed: number;
  /**
   * Number of checks whose outcome is `incomplete` (a coverage finding).
   */
  incomplete: number;
  /**
   * Total number of info-severity findings across all checks.
   */
  infos: number;
  /**
   * Number of checks whose outcome is `pass`.
   */
  passed: number;
  /**
   * Total number of checks executed.
   */
  total_checks: number;
  /**
   * Number of checks whose outcome is `unevaluated` (nothing examined).
   */
  unevaluated: number;
  /**
   * Total number of warning-severity findings across all checks.
   */
  warnings: number;
  [k: string]: unknown;
}
/**
 * Serializable check suite: built-in checks, formula checks and filtering configuration.
 */
export interface CheckSuiteSpec {
  /**
   * Built-in checks to include.
   */
  builtin_checks?: BuiltinCheckSpec[];
  /**
   * Suite configuration.
   */
  config?: CheckConfig;
  /**
   * Suite description.
   */
  description?: string | null;
  /**
   * User-defined formula checks.
   */
  formula_checks?: FormulaCheckSpec[];
  /**
   * Suite name.
   */
  name: string;
}
/**
 * Serializable, runnable user-defined formula-check specification.
 *
 * Full suite definitions (built-in + formula) can be stored as a single JSON
 * document and resolved directly with [`CheckSuiteSpec::resolve`].
 *
 * The mode and the period scope are stated explicitly. In each in-scope
 * period the check ends in one of three ways: pass, breach (a finding with
 * the configured `severity`), or incomplete. The formula is evaluated on
 * the typed cells of the verified run and consumes observations only on the
 * paths it takes: an untaken branch may read a missing cell, and an
 * explicit `coalesce` supplies a fallback. A period is incomplete (a
 * coverage finding) when a needed observation, or the eligibility
 * condition, is missing or unavailable. A division by zero, a domain error
 * or an overflow is an execution error, for an advisory check too.
 */
export interface FormulaCheckSpec {
  /**
   * Category grouping.
   */
  category: CheckCategory;
  /**
   * Optional Boolean formula; a period in which it is false is out of
   * scope, and one in which it has no value is incomplete.
   */
  eligibility?: string | null;
  /**
   * Statements DSL expression to evaluate: Boolean in predicate mode
   * (`"revenue > 0"`), a scalar or monetary amount in residual mode
   * (`"assets - liabilities - equity"`).
   *
   * Formula checks use the same evaluator as calculated statement nodes,
   * including time-series functions and `cs.*` capital-structure references.
   */
  formula: string;
  /**
   * Unique identifier for this check instance.
   */
  id: string;
  /**
   * Template for the breach message (`{period}` is replaced at runtime).
   */
  message_template: string;
  /**
   * Whether the formula is a Boolean predicate or a residual.
   */
  mode: FormulaCheckMode;
  /**
   * Human-readable name shown in reports.
   */
  name: string;
  /**
   * Which periods the check covers: all, actuals only or forecasts only.
   */
  scope: PeriodScope;
  /**
   * Severity assigned to a breach.
   */
  severity: CheckSeverity;
  /**
   * Residual mode only: finite, non-negative absolute bound in the
   * residual's units. Omitted means zero, an exact comparison.
   */
  tolerance?: number | null;
}
/**
 * CIR process parameters.
 */
export interface CirParams {
  /**
   * Positive mean reversion speed per model year.
   */
  kappa: number;
  /**
   * Diffusion in square-root factor units per square root model year.
   */
  sigma: number;
  /**
   * Nonnegative long-run level in factor units.
   */
  theta: number;
}
/**
 * Security of a claim over one pool.
 */
export interface ClaimLien {
  /**
   * Pool identifier.
   */
  pool: string;
  /**
   * Lien rank on the pool. The lowest is paid first and equal ranks share.
   */
  rank: number;
}
/**
 * Liability of one entity for a claim.
 */
export interface ClaimObligor {
  /**
   * Most the entity owes on the claim, as under a capped guarantee. The claim
   * also counts at no more than this against the entity's other creditors.
   */
  cap?: Money | null;
  /**
   * Entity identifier.
   */
  entity: string;
  /**
   * Rank at the entity. The lowest is paid first and equal ranks share.
   */
  rank: number;
}
/**
 * Recovery on one claim.
 */
export interface ClaimRecovery {
  /**
   * Amount owed.
   */
  amount: Money;
  /**
   * Claim identifier.
   */
  id: string;
  /**
   * Total paid.
   */
  recovered: Money;
  /**
   * `recovered / amount`, absent for a zero claim.
   */
  recovery_rate?: number | null;
  /**
   * `amount - recovered`.
   */
  shortfall: Money;
  /**
   * Payments by source. They add up to `recovered`.
   */
  sources: RecoverySource[];
}
/**
 * Payment on a claim by one pool or entity.
 */
export interface RecoverySource {
  /**
   * Amount paid.
   */
  amount: Money;
  /**
   * Pool or entity identifier.
   */
  id: string;
  /**
   * Kind of source.
   */
  kind: RecoverySourceKind;
}
/**
 * Assets pledged to claims.
 */
export interface CollateralPool {
  /**
   * Entity that owns the assets.
   */
  entity: string;
  /**
   * Fraction of the value lost on realization, from 0 to 1.
   */
  haircut?: ClosedUnitIntervalF64Wire;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Value before the haircut.
   */
  value: Money;
}
/**
 * Complete primitive decomposition with path, net, and gross views.
 */
export interface CompositeExposureReport {
  /**
   * Primitive aggregates ordered by identifier.
   */
  aggregates: PrimitiveAggregate[];
  /**
   * Every primitive path before overlap netting.
   */
  paths: PrimitiveExposure[];
  /**
   * Composite reporting currency.
   */
  reporting_currency: Currency;
}
/**
 * Net and gross exposure aggregated by primitive instrument identifier.
 */
export interface PrimitiveAggregate {
  /**
   * Sum of absolute path risk by metric.
   */
  gross_measures: {
    [k: string]: number;
  };
  /**
   * Sum of absolute path quantities.
   */
  gross_quantity: number;
  /**
   * Sum of absolute reporting-currency path values.
   */
  gross_value: Money;
  /**
   * Primitive instrument identifier.
   */
  instrument_id: Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Algebraic additive risk by metric.
   */
  net_measures: {
    [k: string]: number;
  };
  /**
   * Algebraic sum of path quantities.
   */
  net_quantity: number;
  /**
   * Algebraic reporting-currency value.
   */
  net_value: Money;
}
/**
 * Path-level primitive exposure in a resolved composite tree.
 */
export interface PrimitiveExposure {
  /**
   * Primitive instrument identifier.
   */
  instrument_id: Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Reporting-currency additive risk measures for this path.
   */
  measures: {
    [k: string]: number;
  };
  /**
   * Composite and leg identifiers from the root to the primitive.
   */
  path: string[];
  /**
   * Signed primitive quantity after multiplying every nested state quantity.
   */
  quantity: number;
  /**
   * Reporting-currency signed value for this path.
   */
  value: Money;
}
/**
 * One top-level leg result retained in composite valuation details.
 */
export interface CompositeLegValuation {
  /**
   * Identifier of the top-level leg specification.
   */
  instrument_id: Id;
  /**
   * Quantity-scaled value in the underlying instrument's native currency.
   */
  native_value: Money;
  /**
   * Signed frozen leg quantity applied to the unit valuation.
   */
  quantity: number;
  /**
   * Quantity-scaled value converted to the composite reporting currency.
   */
  reporting_value: Money;
  /**
   * Complete unit-instrument valuation, including nested details where applicable.
   */
  valuation: ValuationResult;
}
/**
 * Complete valuation result envelope with NPV, risk metrics, and metadata.
 *
 * This is the primary output structure returned by pricing operations.
 * It contains the instrument's present value, computed risk metrics,
 * calculation metadata, and optional explainability traces.
 *
 * # Interpretation Contract
 *
 * `ValuationResult` intentionally separates:
 *
 * - [`Self::value`]: the canonical present value as [`Money`], with currency
 *   information preserved
 * - [`Self::get_measures`]: additional scalar measures keyed by [`MetricId`]
 * - [`Self::meta`]: execution and policy context needed to interpret the result
 *
 * Consumers should **not** assume every entry in `measures` is a currency amount.
 * Measure semantics, units, bump conventions, and sign conventions are defined
 * by [`MetricId`] and the producing API.
 *
 * # Structure
 *
 * - **Value**: Present value in the instrument's native currency
 * - **Measures**: Risk metrics as key-value pairs (e.g., "dv01" → 500.0)
 * - **Metadata**: Calculation context (rounding, numeric mode, timing)
 * - **Explanation**: Optional computation trace for debugging
 * - **Capture**: Optional paths and lattice levels from base pricing
 *
 * # See Also
 *
 * - [`crate::metrics::MetricId`] for metric meanings, units, and bump/sign conventions
 * - [`crate::results`] for the public result-module surface
 *
 * # Metadata Stamping
 *
 * Fresh results identify the non-monetary numeric profile and package version.
 * Only producers with evidence can record applied IO rounding, FX policy,
 * execution mode or time.
 *
 * # Examples
 *
 * ## Basic Usage
 *
 * ## With Metrics
 */
export interface ValuationResult {
  /**
   * Valuation date (T+0) for the calculation.
   */
  as_of: DateWire;
  /**
   * Paths and lattice levels retained by the base pricing algorithm.
   * Requested with [`PricingOptions::with_capture`](crate::instruments::PricingOptions::with_capture).
   * Model values precede any scenario price adjustment recorded in `provenance`.
   */
  capture?: PricingCapture | null;
  /**
   * Optional rich model-specific pricing detail.
   */
  details?: ValuationDetails | null;
  /**
   * Optional computation explanation trace.
   *
   * Requested with [`PricingOptions::with_explain`](crate::instruments::PricingOptions::with_explain).
   * The generic trace reports reconciled cashflow and recovery rows with
   * their pre-truncation count, or an `unavailable_reason` and no rows
   * when the optional decomposition failed. The price remains valid.
   */
  explanation?: ExplanationTrace | null;
  /**
   * Unique identifier for the priced instrument.
   */
  instrument_id: string;
  /**
   * Computed risk measures and financial metrics.
   *
   * Contains **derived risk metrics** such as DV01, Delta, Vega, etc.
   * The present value (PV) is **not** included here - it is available
   * in the `value` field above.
   *
   * Keys are strongly-typed metric IDs (serialized as strings such as
   * "ytm", "dv01", "delta"). Use `MetricId` helpers for consistent lookups.
   *
   * # Interpretation
   *
   * Entries in this map are heterogeneous by design:
   * - some are currency amounts (`jump_to_default`)
   * - some are currency-per-bump sensitivities (`dv01`, `vega`, `rho`)
   * - some are decimal rates or probabilities (`ytm`, `default_probability`)
   * - some are ratios or counts (`tvpi_lp`, `constituent_count`)
   *
   * Always interpret a measure together with its [`MetricId`] contract.
   */
  measures: {
    [k: string]: number;
  };
  /**
   * Calculation metadata and policy stamps.
   *
   * Missing execution facts remain unknown on restoration.
   */
  meta: ResultsMeta;
  /**
   * Owner-declared normalization and denominator for quotes, amounts and
   * ratios. Other measures take their unit directly from the metric key.
   */
  metric_conventions?: {
    [k: string]: MetricConvention;
  };
  /**
   * Failure of a requested risk batch when best effort retained the admitted
   * base valuation. Absent for successful batches and PV-only requests.
   */
  metric_failure?: MetricFailure | null;
  /**
   * How the result was produced: model, requested date, declared market
   * dependencies, scenario adjustment and sensitivity bump sizes.
   *
   * Stamped by the pricer registry. Absent on results constructed directly.
   */
  provenance?: ValuationProvenance | null;
  /**
   * Required wire-format schema version. Only numeric `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Present value in the instrument's native currency.
   *
   * This is the primary pricing output and is **always available** regardless
   * of which metrics are requested. The PV is **not** included in the `measures`
   * map - it is provided here as a `Money` type with full currency information.
   *
   * For cross-currency instruments, this may be in a different currency than
   * the base calculation currency.
   */
  value: Money;
}
/**
 * Diagnostics of the base valuation. A failed capture cannot expose a partial dataset.
 */
export interface PricingCapture {
  /**
   * Diagnostic failure, independent of the validity of the financial price.
   */
  error?: string | null;
  /**
   * Decisions made on the aggregate valuation, after any individual
   * trajectories have settled, such as comparison to exercise today.
   */
  events?: PricingEvent[];
  /**
   * Selected physical trajectories and their outcomes, when retained in memory.
   */
  paths?: PathDataset | null;
  /**
   * Instrument ID of the contributing leg for a composite, absent for a direct price.
   */
  source?: string | null;
  /**
   * Number of paths successfully delivered to the export callback instead of retained.
   */
  streamed_paths: number;
  /**
   * Selected lattice levels, when the engine uses a tree.
   */
  tree?: TreeDataset | null;
}
/**
 * Sample, full population or bounded export block of actual pricing paths.
 */
export interface PathDataset {
  /**
   * Valuation anchor for the simulation clock, when supplied by the instrument.
   */
  as_of?: DateWire | null;
  /**
   * Quote convention for the recorded outcomes when they require position scaling.
   */
  basis?: string | null;
  /**
   * First physical path ID of a streamed block, absent for in-memory results.
   */
  chunk_start?: number | null;
  /**
   * Row-major correlation matrix in the engine's innovation order.
   */
  correlation?: number[] | null;
  /**
   * Reporting currency of all discounted path values.
   */
  currency: Currency;
  /**
   * Discounted PV distribution of these retained records.
   */
  distribution?: DistributionSummary | null;
  /**
   * State layout at each knot.
   */
  factors: FactorDescriptor[];
  /**
   * Name of the engine responsible for the observed states.
   */
  model: string;
  /**
   * Entire physical population before selection.
   */
  num_paths_total: number;
  /**
   * Effective named process parameters.
   */
  parameters: {
    [k: string]: number;
  };
  /**
   * Physical trajectories in original ascending ID order.
   */
  paths: CapturedPath[];
  /**
   * Size of each randomized Sobol replicate.
   */
  points_per_replicate?: number | null;
  /**
   * Selection policy independent of the pricing random stream.
   */
  request: PathRequest;
  /**
   * Execution metadata when known to the pricing owner.
   */
  run?: RunMetadata | null;
  /**
   * Coordinates on the additional simulation grid, absent for a single-grid price.
   */
  simulation_factors?: FactorDescriptor[];
}
/**
 * Five-number summary of a named monetary population.
 */
export interface DistributionSummary {
  /**
   * Number of observations contributing to the quantiles.
   */
  count: number;
  /**
   * Reporting currency for all five statistics.
   */
  currency: Currency;
  /**
   * Largest discounted value.
   */
  max: number;
  /**
   * Median discounted value.
   */
  median: number;
  /**
   * Smallest discounted value.
   */
  min: number;
  /**
   * Lower quartile of discounted values.
   */
  percentile_25: number;
  /**
   * Upper quartile of discounted values.
   */
  percentile_75: number;
  /**
   * Which observations were summarized, such as retained paths or independent estimator groups.
   */
  population: string;
}
/**
 * Coordinate in the exact order reported by the process.
 */
export interface FactorDescriptor {
  /**
   * Stable name used as the coordinate's column label.
   */
  name: string;
  /**
   * Measurement basis supplied by the engine, or model-native units.
   */
  unit: string;
}
/**
 * Reproducibility metadata stamped on a Monte Carlo pricing run.
 *
 * Records the execution policy that produced an estimate so results are
 * auditable and replayable: given the same model, payoff, scheme, stream profile,
 * inputs and execution settings, ordered reductions replay bit-for-bit on
 * the same build target; cross-target bit identity is not promised (see the
 * determinism notes on [`crate::monte_carlo::engine::McEngine::price`]).
 *
 * A run record must include `use_parallel`, `antithetic`, `chunk_size` and
 * `num_steps` and exact `times`. This describes execution only. Generic
 * callback implementations cannot be reconstructed from these fields.
 */
export interface RunMetadata {
  /**
   * Whether antithetic variates were enabled.
   */
  antithetic: boolean;
  /**
   * Effective chunk size of the deterministic reduction tree.
   */
  chunk_size: number;
  /**
   * Number of time-grid steps.
   */
  num_steps: number;
  /**
   * Root RNG seed, when the calling pricer derived the stream from one.
   *
   * `None` when the engine was driven by an externally constructed
   * [`crate::monte_carlo::traits::RandomStream`] whose seed the engine cannot observe.
   */
  seed?: SeedWire | null;
  /**
   * Ordered simulation knots in years, including the origin and final horizon.
   */
  times: number[];
  /**
   * Whether the run used the parallel execution path.
   */
  use_parallel: boolean;
}
/**
 * Connected levels observed during the actual pricing run. A node is
 * identified by its original (step, index) pair even in a non-root window.
 */
export interface TreeDataset {
  /**
   * Owner's description of the kernel quote or notional convention.
   */
  basis?: string | null;
  /**
   * ISO currency code of the valuation, when specified by the owner.
   */
  currency?: string | null;
  /**
   * Transitions ordered by (step, parent, child). No edges leave the window.
   */
  edges: TreeEdge[];
  /**
   * Last retained level in the original grid, inclusive.
   */
  end_step: number;
  /**
   * Kernel that ran, which may be embedded in another registered model.
   */
  model: string;
  /**
   * Complete retained levels ordered by (step, index).
   */
  nodes: TreeNode[];
  /**
   * Present value of payments before settlement, in valuation currency.
   * Add this to the discounted settlement-date position value.
   */
  pre_settlement_pv?: number | null;
  /**
   * Multiplier converting the kernel's native units to position units.
   */
  quantity?: number | null;
  /**
   * Quote offset for margined positions, in the kernel's native units.
   */
  reference_price?: number | null;
  /**
   * Kernel result at the root, even when the selected range starts later.
   * Absent when the lattice supplies states without a valuation rollback.
   */
  root_value?: number | null;
  /**
   * Factor discounting a settlement-date root to the valuation date.
   */
  settlement_discount_factor?: number | null;
  /**
   * First retained level in the original grid, inclusive.
   */
  start_step: number;
  /**
   * Number of intervals in the complete pricing grid, excluding the root.
   */
  total_steps: number;
  /**
   * True when any levels, including those before the window, are omitted.
   */
  truncated: boolean;
}
/**
 * One directed transition on consecutive levels of the retained lattice.
 */
export interface TreeEdge {
  /**
   * Local node index in the following level, at `step + 1`.
   */
  child: number;
  /**
   * Natural log of the conditional weight when rollback uses log arithmetic.
   * Use this value to price rare branches even if `probability` rounds to zero.
   */
  log_probability?: number | null;
  /**
   * Local node index in the departing level.
   */
  parent: number;
  /**
   * Conditional transition probability in [0, 1], before discounting.
   */
  probability: number;
  /**
   * Actual model step of the departing node.
   */
  step: number;
}
/**
 * One state in a pricing lattice. Missing quantities were not computed or
 * do not apply to this model. Values are in the kernel's native price units
 * before scaling by the position and applying scenario adjustments.
 */
export interface TreeNode {
  /**
   * Extra amount above call proceeds required for the issuer to call,
   * in the same price units as `call_value`. This amount is never paid.
   * Absent when the issuer follows a call rate.
   */
  call_friction?: number | null;
  /**
   * Chance that an issuer following a call rate calls at this node, in
   * `[0, 1]`. `raw_value` blends `call_value` and the held value by it.
   */
  call_probability?: number | null;
  /**
   * Redemption value on issuer call, excluding call friction.
   */
  call_value?: number | null;
  /**
   * Full one-step factor applied to the expected cash component, including
   * the risk-free discount and any credit or survival adjustment.
   */
  cash_discount_factor?: number | null;
  /**
   * Cash component of the node value in a split convertible model.
   */
  cash_value?: number | null;
  /**
   * Current contractual payment separate from exercise proceeds.
   */
  cashflow?: number | null;
  /**
   * Value of holding the instrument before the current exercise decision.
   */
  continuation?: number | null;
  /**
   * Value delivered on conversion at this node.
   */
  conversion_value?: number | null;
  /**
   * Exercise alternative immediately before a discrete dividend.
   */
  cum_exercise_value?: number | null;
  /**
   * Underlying quote immediately before a discrete dividend.
   */
  cum_spot?: number | null;
  /**
   * Pointwise action before any numerical smoothing of the boundary.
   */
  decision?: string | null;
  /**
   * Factor discounting the next level to this node, including any spread.
   */
  discount_factor?: number | null;
  /**
   * Exercise alternative at this node, in the same units as continuation.
   */
  exercise_value?: number | null;
  /**
   * Annualized effective decimal default intensity at this state.
   */
  hazard_rate?: number | null;
  /**
   * Zero-based storage index within this level. Along with step it uniquely
   * identifies a node. Node indices are not ordered by financial value.
   */
  index: number;
  /**
   * Redemption value on holder put.
   */
  put_value?: number | null;
  /**
   * Pointwise result including current cashflows before boundary smoothing.
   */
  raw_value?: number | null;
  /**
   * Discounted recovery contribution to continuation in native price units.
   */
  recovery?: number | null;
  /**
   * Annualized decimal short rate before any option-adjusted spread.
   */
  short_rate?: number | null;
  /**
   * Underlying quote in its pricing units, ex-dividend on dividend dates.
   */
  spot?: number | null;
  /**
   * Arrow–Debreu price today of one unit payable in this state.
   */
  state_price?: number | null;
  /**
   * Zero-based actual grid level, with zero denoting the root.
   */
  step: number;
  /**
   * Conditional probability of surviving the next model interval.
   */
  survival_probability?: number | null;
  /**
   * Elapsed model years from the root on the pricing grid.
   */
  time: number;
  /**
   * Actual value propagated to the preceding level after any smoothing.
   * Absent for a state lattice used only to generate simulation paths.
   */
  value?: number | null;
}
/**
 * Rich structured details attached to composite valuation results.
 */
export interface CompositeValuationDetails {
  /**
   * Recursive path-level and net/gross primitive exposures.
   */
  exposures: CompositeExposureReport;
  /**
   * Native and reporting-currency results for every top-level leg.
   */
  leg_results: CompositeLegValuation[];
  /**
   * Sizing, units and shock convention of each additive output. Preserve
   * the bases chosen by the contributing legs when exporting a valuation.
   */
  metric_bases: {
    [k: string]: MetricBasis;
  };
  /**
   * Currency of all reported values and additive risk measures.
   */
  reporting_currency: Currency;
  /**
   * Frozen top-level quantities used for this valuation.
   */
  resolved_legs: ResolvedCompositeLeg[];
  /**
   * Effective date of the frozen holdings state used for pricing.
   */
  state_effective_date: DateWire;
  /**
   * Scalar inputs retained when the state was resolved.
   */
  weighting_inputs: {
    [k: string]: number;
  };
}
/**
 * Unit and shock declaration for one emitted metric key. The key carries
 * the factor coordinates, and theta's companion supplies its horizon.
 */
export interface MetricBasis {
  /**
   * How signed holding size and reporting FX apply to this output.
   */
  aggregation: MetricAggregation;
  /**
   * Financial experiment that must agree before amounts can be combined.
   */
  shock: ShockBasis;
}
/**
 * Metadata for CDS-family valuation paths.
 */
export interface CreditDerivativeValuationDetails {
  /**
   * CDS integration method actually used, when applicable.
   */
  integration_method?: string | null;
  /**
   * Registered model key used by the pricer.
   */
  model_key: ModelKey;
}
/**
 * Stochastic pricing result for a structured credit deal.
 */
export interface StochasticPricingResult {
  /**
   * Requested physical paths for direct stochastic prices. Registry
   * prices attach the same capture once to the outer valuation result.
   */
  capture?: PricingCapture | null;
  /**
   * Clean price (percent of the sum of current tranche balances),
   * UNADJUSTED for accrued interest.
   *
   * This equals [`Self::dirty_price`]. The deal-level stochastic
   * result carries no per-tranche interest flows, so accrued cannot be
   * computed here (the same constraint documented on the accrued
   * calculator). It is reported unadjusted rather than fabricated: the
   * error is at most one period's accrued interest, in a known direction.
   * Use `tranche_metrics` when an accrued-adjusted clean price is
   * required.
   */
  clean_price: number;
  /**
   * Dirty price (percent of the sum of current tranche balances),
   * including accrued interest.
   *
   * This is the authoritative price: it is the present value of all future
   * cashflows from the valuation date, which by definition contains the
   * accrued portion of the next coupon. The face is the notes' current
   * balance, the same basis as the deterministic `dirty_price` metric,
   * so a deal whose notes total less than the pool prices near par rather
   * than at the note-to-pool ratio.
   */
  dirty_price: number;
  /**
   * Mean over paths of the draw option cost: the value to the deal of its
   * revolvers' simulated draws having been made at the contractual margin
   * instead of each path's fair spread, obtained per path as the present
   * value of the actual tranche cashflows less that of a counterfactual
   * run where every draw accrues at its fair spread. Negative when spreads
   * widen; zero for pools without stochastic revolvers.
   */
  draw_option_cost: Money;
  /**
   * Standard error of `draw_option_cost` in the NPV currency, from the
   * same independent estimators as `pv_std_error` (antithetic pairs
   * averaged); zero for pools without stochastic revolvers or when
   * every path is identical.
   */
  draw_option_cost_std_error: number;
  /**
   * ES confidence level used
   */
  es_confidence: number;
  /**
   * Mean over paths of the collateral draws funded through the reserve
   * account and principal collections (revolver utilization increases,
   * delayed draws and loan-equivalent draws at default).
   */
  expected_collateral_draws: Money;
  /**
   * Expected loss (probability-weighted average loss)
   */
  expected_loss: Money;
  /**
   * Expected shortfall (tail risk metric)
   */
  expected_shortfall: Money;
  /**
   * Net present value of the deal
   */
  npv: Money;
  /**
   * Number of simulated scenario paths (`2 × pricing_mode.num_paths` with
   * antithetic pairing, `pricing_mode.num_paths` without).
   */
  num_paths: number;
  /**
   * Pricing mode used.
   */
  pricing_mode: StructuredCreditPricingMode;
  /**
   * Two-sided 95% Student-t confidence interval for the mean PV, in the
   * NPV currency, using one fewer degree of freedom than the independent
   * estimator count. Coverage is approximate for non-Gaussian payoffs.
   *
   * @minItems 2
   * @maxItems 2
   */
  pv_confidence_interval: [number, number];
  /**
   * Sample standard error of the mean PV estimate, in the NPV currency.
   *
   * Uses Bessel-corrected variance over independent estimators; each
   * antithetic pair contributes one mean observation.
   */
  pv_std_error: number;
  /**
   * Tranche-level results
   */
  tranche_results: TranchePricingResult[];
  /**
   * Unexpected loss (loss standard deviation)
   */
  unexpected_loss: Money;
  /**
   * Fraction of paths on which a collateral draw could not be funded from
   * the reserve account and that period's principal collections (`0.0`
   * for pools without draws).
   */
  unfunded_draw_path_fraction?: number;
}
/**
 * Tranche-level pricing result.
 */
export interface TranchePricingResult {
  /**
   * Attachment point in percent of the capital structure (0 = first loss).
   */
  attach_pct: number;
  /**
   * Credit duration (price sensitivity to credit spread)
   */
  credit_duration: number;
  /**
   * Detachment point in percent of the capital structure (100 = most senior).
   */
  detach_pct: number;
  /**
   * This tranche's share of the deal's draw option cost: the mean over
   * paths of its present value on the actual run less that on the
   * counterfactual run where revolver draws accrue at their fair spread.
   * Tranche shares sum to the deal's `draw_option_cost` on every path.
   */
  draw_option_cost: Money;
  /**
   * Expected loss
   */
  expected_loss: Money;
  /**
   * Expected shortfall
   */
  expected_shortfall: Money;
  /**
   * Net present value
   */
  npv: Money;
  /**
   * Number of simulated paths on which the tranche received any
   * principal (the paths `wal` averages over).
   */
  paths_with_principal: number;
  /**
   * Mean present value as a percent of the tranche's current balance at
   * the valuation date (100 = par); `0.0` for a fully retired tranche.
   */
  price_pct: number;
  /**
   * Fraction of physical paths contributing to WAL, in [0, 1].
   */
  principal_path_fraction: number;
  /**
   * Tranche seniority level.
   */
  seniority: TrancheSeniority;
  /**
   * Tranche identifier
   */
  tranche_id: string;
  /**
   * Unexpected loss
   */
  unexpected_loss: Money;
  /**
   * Mean ACT/365F life of repaid par on contributing paths, absent
   * when no path contains an eligible principal repayment.
   */
  wal?: number | null;
}
/**
 * Metadata for FX-bearing valuation paths (FX forwards, FX options, quanto).
 *
 * Captures the FX policy applied at pricing time so downstream audit /
 * reconciliation can trace whether a quoted rate came from a direct
 * market quote or via triangulation through the matrix pivot currency.
 * Mirrors the "FX policy visibility" invariant in `ARCHITECTURE.md`: the
 * applied conversion strategy is recorded per layer (valuations, statements,
 * portfolio).
 */
export interface FxValuationDetails {
  /**
   * `true` when the FX spot was obtained via triangulation through the
   * [`FxMatrix`](finstack_quant_core::money::fx::FxMatrix) pivot currency
   * rather than a direct quote. Mirrors
   * [`FxRateResult.triangulated`](finstack_quant_core::money::fx::FxRateResult).
   * `None` when the instrument resolved spot from an explicit market
   * scalar (`fx_spot_id`) rather than the matrix.
   */
  fx_triangulated?: boolean | null;
}
/**
 * Reproducibility and convergence diagnostics for a Monte Carlo valuation.
 */
export interface MonteCarloValuationDetails {
  /**
   * Number of independent path estimators or Sobol replicate means.
   */
  estimator_paths: number;
  /**
   * Independent paths used to fit state-conditional make-whole reference
   * values. Zero when no stochastic make-whole stage is required.
   */
  make_whole_training_paths: number;
  /**
   * Total factor paths simulated for state-conditional make-whole training,
   * including antithetic partners. Zero when that stage is absent.
   */
  make_whole_training_simulated_paths: number;
  /**
   * Registered model used for the simulation.
   */
  model_key: ModelKey;
  /**
   * Estimator design, including block diagnostics for Sobol integration.
   */
  sampling: Sampling;
  /**
   * Deterministic random seed used for the run.
   */
  seed: SeedWire;
  /**
   * Total number of simulated paths, including antithetic partners.
   */
  simulated_paths: number;
  /**
   * Sampling standard error of the discounted PV mean in the result
   * currency. For LSMC valuations, this measures pricing-path uncertainty
   * under the frozen fitted exercise policy. It excludes regression
   * approximation, time-grid discretization, and model error.
   */
  standard_error?: number | null;
  /**
   * Simulation times in year fractions, including zero and maturity.
   */
  time_grid: number[];
  /**
   * Number of independent paths used to fit an exercise or control policy.
   *
   * Zero for Monte Carlo engines that do not have a separate training
   * stage.
   */
  training_paths: number;
  /**
   * Total factor paths simulated in the policy-training stage, including
   * antithetic partners. Zero when no policy is trained.
   */
  training_simulated_paths: number;
}
/**
 * Serial, unpaired Sobol integration with complete equal-size blocks.
 */
export interface SobolProfile {
  /**
   * Chronological increments or a terminal-first Brownian bridge.
   */
  construction: SobolConstruction;
  /**
   * Number of points starting at zero in each block. Must be a power of two.
   */
  points_per_replicate: number;
  /**
   * Number of separately permuted blocks, between 2 and 16 inclusive.
   */
  replicates: number;
  /**
   * Root seed, a decimal u64 string on the wire, including zero.
   */
  seed: SeedWire;
}
/**
 * Monte Carlo estimates from the same set of revolving credit paths.
 */
export interface RevolvingCreditValuationDetails {
  /**
   * Value to the lender of draws at the contractual margin relative to
   * the path's fair spread, in the commitment currency.
   */
  draw_option_cost: MoneyEstimate;
  /**
   * Present value of the facility in the commitment currency.
   */
  pv: MoneyEstimate;
}
/**
 * Discounted Monte Carlo estimate tagged with a currency.
 *
 * The engine computes these values from discounted path outcomes. `mean` and
 * `ci_95` are stored as [`Money`], while the auxiliary statistics remain raw
 * `f64` values in the same currency unit as `mean.amount()`.
 */
export interface MoneyEstimate {
  /**
   * 95% confidence interval, absent for deterministic or Sobol pricing.
   *
   * @minItems 2
   * @maxItems 2
   */
  ci_95: [Money, Money] | null;
  /**
   * Discounted mean present value.
   */
  mean: Money;
  /**
   * Independent estimator groups, or the number of equally sized Sobol blocks.
   *
   * See [`crate::monte_carlo::estimate::Estimate::num_paths`] for the full semantics,
   * including how antithetic variates split simulated work across
   * estimators.
   */
  num_paths: number;
  /**
   * Total number of simulated sample paths driving the estimator.
   *
   * See [`crate::monte_carlo::estimate::Estimate::num_simulated_paths`]. Equal to
   * `num_paths` without variance reduction, or `2 * num_paths` with
   * antithetic variates. Sobol counts all points. Policy training is separate.
   */
  num_simulated_paths: number;
  /**
   * Sampling design governing counts and uncertainty availability.
   */
  sampling: Sampling;
  /**
   * Optional sample standard deviation of independent discounted estimates
   * (pair averages when antithetic sampling is enabled).
   */
  std_dev?: number | null;
  /**
   * Standard error of the discounted mean in price units, when inferable.
   */
  stderr: number | null;
}
/**
 * An ordered, capped diagnostic trace with optional pricing reconciliation.
 */
export interface ExplanationTrace {
  entries: TraceEntry[];
  max_entries: number;
  total_entries?: number | null;
  truncated: boolean;
  type: string;
  unavailable_reason?: string | null;
}
/**
 * Economic interpretation owned by a metric calculator, independent of
 * whether its output can be sized or aggregated in a portfolio.
 */
export interface MetricConvention {
  /**
   * Economic base used in normalization, if applicable.
   */
  denominator?: MetricDenominator | null;
  /**
   * Scale of a declared amount, quote or normalized ratio.
   */
  normalization?: MetricNormalization | null;
  /**
   * Native unit before any reporting conversion.
   */
  unit: MetricUnit;
}
/**
 * An isolated risk calculation failed after the canonical model admitted PV.
 *
 * The failed batch publishes none of its measures. Values already supplied
 * by the base pricer remain in [`ValuationResult::get_measures`].
 */
export interface MetricFailure {
  /**
   * Typed error category, including the cause of a failed dependency.
   */
  cause: ErrorKind;
  /**
   * Diagnostic from the selected pricer and the failing calculation.
   */
  message: string;
  /**
   * Calculator or dependency that failed, absent for a batch-wide failure.
   */
  metric_id?: MetricId | null;
  /**
   * Other requested keys withheld atomically, in original request order.
   */
  withheld_metrics: MetricId[];
}
/**
 * How a valuation result was produced.
 *
 * Stamped by [`crate::pricer::PricerRegistry::price_with_metrics`] on every
 * result so the number can be reproduced from the result plus the archived
 * market: the model that priced it, the date the caller asked for, the market
 * data the instrument declares, any scenario adjustment applied to the value,
 * and the bump sizes behind its sensitivities.
 */
export interface ValuationProvenance {
  /**
   * Curves, surfaces, scalars, FX pairs and series the instrument declares
   * it reads. Identifiers refer to the `MarketContext` the result was
   * priced against.
   */
  market_dependencies: MarketDependencies;
  /**
   * Registered pricing model that produced `value`.
   */
  model: ModelKey;
  /**
   * Valuation date the caller requested.
   *
   * The result's `as_of` is the effective date after the instrument resolved
   * it (for example to the market's spot date); the two differ only when
   * the instrument moved it.
   */
  requested_as_of: DateWire;
  /**
   * Scenario price shock already applied to `value`, as a decimal
   * (`-0.10` = the model value was multiplied by 0.90). Absent when the
   * value is the unadjusted model value.
   */
  scenario_price_shock_decimal?: number | null;
  /**
   * Bump sizes in force for the requested metrics. Absent when no metric
   * was requested.
   */
  sensitivity_bumps?: SensitivityBumps | null;
}
/**
 * Unified dependency container for instrument market data requirements.
 */
export interface MarketDependencies {
  /**
   * Credit-index aggregates resolved through `MarketContext::get_credit_index`.
   *
   * These identifiers are distinct from direct hazard-curve IDs because a
   * credit index also carries base correlation and optional issuer curves.
   */
  credit_index_ids?: Id[];
  /**
   * Curve dependencies grouped by type.
   */
  curves: InstrumentCurves;
  /**
   * FX pairs required for pricing (spot matrices).
   */
  fx_pairs: FxPair[];
  /**
   * Scalar market-value identifiers resolved through `MarketContext::get_price`.
   *
   * This includes tradable spots and non-price unitless scalars such as
   * continuous dividend yields. [`Self::series_ids`] is reserved for
   * `MarketContext::get_series` dependencies.
   */
  market_scalar_ids: string[];
  /**
   * Scalar time series identifiers (e.g., OHLC price series for realized variance).
   */
  series_ids: string[];
  /**
   * Typed volatility dependencies in deterministic insertion order.
   */
  volatility_dependencies: VolatilityDependency[];
}
/**
 * Collection of curves used by an instrument, categorized by market role.
 */
export interface InstrumentCurves {
  /**
   * Credit/hazard curves used by the instrument.
   */
  credit_curves: Id[];
  /**
   * Discount curves used by the instrument (including primary and foreign).
   */
  discount_curves: Id[];
  /**
   * Forward/projection curves used by the instrument.
   */
  forward_curves: Id[];
  /**
   * Inflation curves or published inflation indices used by the instrument.
   */
  inflation_curves: Id[];
}
/**
 * A volatility-surface dependency with the context needed for diagnostics.
 */
export interface VolatilityDependency {
  /**
   * Optional contractual strike used by local volatility diagnostics.
   */
  reference_strike?: number | null;
  /**
   * Optional market-scalar id of the underlying spot paired with the surface.
   */
  spot_id?: Id | null;
  /**
   * Volatility surface identifier.
   */
  vol_surface_id: Id;
}
/**
 * Finite-difference bump sizes in force for a metric request.
 *
 * These are the values after layering the `valuations.sensitivities.v1`
 * configuration extension and the instrument's
 * `metric_pricing_overrides.bump_config` over the library defaults. Bumped
 * sensitivities are reported per unit bump (per 1bp, per 1 vol point), so
 * these sizes describe how the difference was taken, not the reporting unit.
 *
 * A calculator with a fixed, documented shock of its own (for example an
 * analytic greek, or a metric whose rustdoc names its shock) does not read
 * these values.
 */
export interface SensitivityBumps {
  /**
   * Whether spot and volatility bumps are rescaled by volatility, time to
   * expiry and moneyness instead of applied at the fixed sizes above.
   */
  adaptive_bumps?: boolean;
  /**
   * Credit-spread bump in basis points (1.0 = 1bp).
   */
  credit_spread_bump_bp: number;
  /**
   * Parallel interest-rate bump in basis points (1.0 = 1bp).
   */
  rate_bump_bp: number;
  /**
   * Spot bump as a decimal fraction of spot (0.01 = 1%).
   */
  spot_bump_decimal: number;
  /**
   * Absolute volatility bump in decimal volatility (0.01 = 1 vol point).
   */
  vol_bump_decimal: number;
  /**
   * Yield bump in basis points for numerical yield duration and convexity.
   * Absent when each calculator keeps its own default shock.
   */
  ytm_bump_bp?: number | null;
}
/**
 * Controls for nearest-correlation PSD projection under
 * [`CovarianceStrategy::FullSampleRepaired`] and [`CovarianceStrategy::Ridge`].
 */
export interface CorrelationRepairConfig {
  /**
   * Maximum allowed Frobenius distance `||rho_repaired - rho_raw||_F`.
   */
  max_distance?: number;
  /**
   * Maximum Higham alternating-projection iterations (must be `>= 1`).
   */
  max_iter?: number;
  /**
   * Frobenius convergence tolerance in `(0, 1)`.
   */
  tol?: number;
}
/**
 * Provenance, PSD repair metrics, and pre-regularization diagnostics for covariance estimation.
 */
export interface CovarianceCalibrationDiagnostics {
  /**
   * Annualization multiplier applied once (`252.0`, `12.0`, or `4.0`).
   */
  annualization_factor: number;
  /**
   * Configured maximum allowed Frobenius projection distance for repair strategies.
   */
  max_repair_distance?: number | null;
  /**
   * Number of aligned bp-change observations used to estimate covariance and variances.
   */
  observation_count: number;
  /**
   * Date span `(first_move_date, last_move_date)` of the aligned bp-change panel.
   */
  observation_span?: DateRange | null;
  /**
   * Sample (or repaired) Pearson correlation before diagonal ridge addition.
   */
  pre_ridge_correlation?: FactorCorrelationMatrix | null;
  /**
   * Whether nearest-correlation PSD projection ran on the sample correlation matrix.
   */
  repair_applied: boolean;
  /**
   * Actual Frobenius projection distance `||rho_repaired - rho_raw||_F` when projection ran.
   */
  repair_distance?: number | null;
  /**
   * Estimated Ledoit–Wolf shrinkage intensity `delta*` in `[0, 1]`, when `strategy == "ledoit_wolf"`.
   */
  shrinkage_intensity?: number | null;
  /**
   * Standalone annualized marginal factor variances (`Sample` or `Ewma`) for diagnostics.
   */
  standalone_factor_variances?: {
    [k: string]: number;
  };
  /**
   * Elected covariance strategy (`"diagonal"`, `"full_sample_repaired"`, `"ridge"`, or `"ledoit_wolf"`).
   */
  strategy: string;
  /**
   * Marginal variance estimator selected on the panel.
   */
  vol_model: VolModelChoice;
}
/**
 * A closed calendar-date interval `[start, end]`.
 *
 * Used to record the history window consumed by calibration.
 */
export interface DateRange {
  /**
   * Last date of the window (inclusive).
   */
  end: DateWire;
  /**
   * First date of the window (inclusive).
   */
  start: DateWire;
}
/**
 * Static factor correlation matrix `ρ` derived from the calibrated covariance matrix.
 *
 * `factor_ids` defines the row/column ordering; `data[i][j]` is
 * `Some(ρ_{i, j})` when both axes have strictly positive variance, and `None`
 * when either axis has zero variance (undefined Pearson correlation).
 */
export interface FactorCorrelationMatrix {
  /**
   * Row-major correlation entries (`None` when either axis has zero variance).
   */
  data: (number | null)[][];
  /**
   * Factor IDs in row/column order.
   */
  factor_ids: Id[];
}
/**
 * Explicit forecast configuration with no hidden defaults.
 */
export interface CovenantForecastConfig {
  /**
   * Explicit probability-alert cutoff in `[0, 1]` required for stochastic batch
   * forecasts and forbidden (`None`) for deterministic forecasts.
   *
   * Stochastic alerts are admitted only when `p > 0.0 && p >= cutoff`, so
   * cutoff `0.0` admits all strictly positive probabilities and excludes `0.0`.
   */
  breach_probability_cutoff?: number | null;
  /**
   * Explicit forecast calculation mode (`deterministic`, `analytic`, or `monte_carlo`).
   */
  mode: ForecastMode;
  /**
   * Maintenance or incurrence scope selected for batch forecasts.
   */
  scope: CovenantScope;
}
/**
 * Self-describing covenant check result.
 */
export interface CovenantReport {
  /**
   * Observed value when numerically assessed (`None` for indeterminate/unassessed).
   */
  actual_value?: CovenantValue | null;
  /**
   * Agreement rounding actually applied during comparison, if any.
   */
  applied_rounding?: ComparisonRounding | null;
  /**
   * Calendar observation date on which the covenant was assessed.
   */
  as_of: DateWire;
  /**
   * Stable machine-readable covenant instance identifier (`Covenant::label`).
   */
  covenant_id: string;
  /**
   * Human-readable covenant condition aligned with its effective threshold.
   */
  covenant_type: string;
  /**
   * Separate cure-period context when an uncured episode exists on `as_of`.
   */
  cure_status?: ReportCureStatus | null;
  /**
   * Optional human-readable explanation.
   */
  details?: string | null;
  /**
   * Relative cushion divided by `|threshold|` (positive => passing buffer).
   */
  headroom?: number | null;
  /**
   * Overflow classification when headroom arithmetic exceeded representable range.
   */
  headroom_overflow?: HeadroomOverflow | null;
  /**
   * Signed absolute cushion in the covenant metric's own units and precision.
   */
  headroom_raw?: CovenantValue | null;
  /**
   * Reason when a ratio domain was invalid.
   */
  indeterminate_reason?: IndeterminateReason | null;
  /**
   * Source actual vs projected classification when supplied by the caller.
   */
  is_actual?: boolean | null;
  /**
   * Applied engine configuration metadata, preserved verbatim on restore (`None` if unknown).
   */
  meta?: ResultsMeta | null;
  /**
   * Missing metric identifier when `outcome` is `Incomplete`.
   */
  missing_metric?: string | null;
  /**
   * Explicit evaluation outcome (`passed`/`breached` only for assessed tests).
   */
  outcome: CovenantOutcome;
  /**
   * Contractual scope of the covenant (`maintenance` or `incurrence`).
   */
  scope: CovenantScope;
  /**
   * Optional caller-supplied source/run identity.
   */
  source_id?: string | null;
  /**
   * Effective threshold after schedule and lender amendments.
   */
  threshold?: CovenantValue | null;
  /**
   * Source that produced `threshold` (`static`, `schedule`, or `amendment`).
   */
  threshold_source?: ThresholdSource | null;
}
/**
 * Cure-period context reported independently of the assessment outcome.
 */
export interface ReportCureStatus {
  /**
   * Date on which the active episode opened.
   */
  breach_date: DateWire;
  /**
   * Inclusive cure deadline if the captured cure rule permits numerical recovery.
   */
  cure_deadline?: DateWire | null;
  /**
   * Active breach episode identifier.
   */
  episode_id: string;
  /**
   * Whether `as_of` falls on or before an active inclusive cure deadline.
   */
  in_cure_period: boolean;
}
/**
 * Configuration for the calibrator.
 *
 * Every field has a serde default (see [`Default`]), so a partial JSON
 * object such as `{"hierarchy": {...}}` deserializes with the remaining
 * fields at their defaults. Unknown fields are still rejected.
 */
export interface CreditCalibrationConfig {
  /**
   * Permit the historical global pool after all bucket choices fail.
   * Requires an explicit minimum and applies the same peer count rule.
   */
  allow_global_residual_proxy?: boolean;
  /**
   * Authorize a recorded unit loading only for an unavailable issuer beta fit.
   * Defaults to false. An arithmetic failure never permits a proxy.
   */
  allow_unit_beta_proxy?: boolean;
  /**
   * Optional shrinkage applied to OLS β estimates.
   */
  beta_shrinkage?: BetaShrinkage;
  /**
   * Bucket-mean weighting. Default [`BucketWeighting::Dts`].
   *
   * [`BucketWeighting::Dts`] requires [`super::inputs::CreditCalibrationInputs::spread_durations`].
   */
  bucket_weighting?: BucketWeighting;
  /**
   * Nearest-correlation PSD projection limits and maximum distance cap.
   */
  correlation_repair?: CorrelationRepairConfig;
  /**
   * Covariance assembly strategy.
   */
  covariance_strategy?: CovarianceStrategy;
  /**
   * Hierarchy specification (broadest → narrowest).
   */
  hierarchy?: CreditHierarchySpec;
  /**
   * Per-level minimum-bucket-size thresholds.
   */
  min_bucket_size_per_level?: BucketSizeThresholds;
  /**
   * Minimum qualified own-history peers for residual volatility, at least two.
   * Omission disables peer estimates. Bucket search proceeds deepest first.
   */
  min_residual_peers?: number | null;
  /**
   * Regular observation frequency of the history panel.
   *
   * Derives the annualization used for variance and Ledoit-Wolf
   * (`252` / `12` / `4`). The panel dates must form a complete regular
   * grid of this frequency from `dates[0]`.
   */
  panel_frequency?: PanelFrequency;
  /**
   * Issuer-beta classification policy.
   */
  policy?: IssuerBetaPolicy;
  /**
   * Whether to differentiate the panel before peeling.
   */
  use_returns_or_levels?: PanelSpace;
  /**
   * Vol-model choice for the per-factor variance forecast (sample or EWMA).
   */
  vol_model?: VolModelChoice;
}
/**
 * Ordered list of hierarchy dimensions, broadest → narrowest.
 *
 * The ordering is significant: factor IDs and beta vectors are indexed
 * positionally from level 0 (broadest) to `levels.len()-1` (narrowest).
 */
export interface CreditHierarchySpec {
  /**
   * Ordered hierarchy levels, broadest first.
   */
  levels: HierarchyDimension[];
}
/**
 * Structured diagnostics attached to every calibrated artifact.
 *
 * Consumers can programmatically check coverage (e.g. "≥ 95 % of buckets
 * had ≥ 5 issuers") without parsing free-form log messages.
 *
 * This struct omits `#[serde(deny_unknown_fields)]` to allow additive
 * diagnostic fields in future calibration versions.
 */
export interface CreditCalibrationDiagnostics {
  /**
   * One entry per hierarchy level: `BTreeMap<bucket_path, member_count>`.
   * Counts every issuer assigned to the bucket regardless of
   * [`IssuerBetaMode`]; the same full-membership count gates fold-up.
   */
  bucket_sizes_per_level: {
    [k: string]: number;
  }[];
  /**
   * Covariance assembly diagnostics, repair distance, and estimator metadata.
   */
  covariance?: CovarianceCalibrationDiagnostics | null;
  /**
   * Log of all fold-up events triggered by insufficient bucket coverage.
   *
   * **Load-bearing, not purely diagnostic:**
   * [`decompose_levels`][crate::credit::decomposition::decompose_levels]
   * reads these records to reconstruct which `(issuer, level)` pairs were
   * folded during calibration. Stripping or editing them changes
   * decomposition results.
   */
  fold_ups: FoldUpRecord[];
  /**
   * Count of resolved [`IssuerBetaMode`] values.
   *
   * Keys are `"issuer_beta"` and `"bucket_only"`.
   */
  mode_counts: {
    [k: string]: number;
  };
  /**
   * Generic-factor application R² by range, with `(-inf,0.0)` for any negative results.
   */
  r_squared_histogram?: {
    [k: string]: number;
  } | null;
  /**
   * Canonical tag taxonomy observed during calibration.
   *
   * Keys are dimension names (e.g. `"rating"`, `"region"`, `"sector"`);
   * values are the set of distinct observed tag values.
   */
  tag_taxonomy: {
    [k: string]: string[];
  };
  [k: string]: unknown;
}
/**
 * Record of a single fold-up event during calibration.
 *
 * Fold-up means **omit the sparse child factor** and set `β_k = 0` at that
 * level. The issuer already sits in the parent bucket, so its residual
 * continues to contribute to the parent mean. This is not a re-tagging of
 * the issuer into a different leaf.
 *
 * # Where the folded risk lands
 *
 * No factor is re-assigned: the variation the sparse bucket's factor would
 * have carried stays in each member's residual and flows into the
 * per-issuer **adder** (idiosyncratic) vol. Members of the same folded
 * bucket therefore share a common component that Σ represents as
 * *uncorrelated* idiosyncratic risk — holding several names from one folded
 * bucket overstates diversification for that component. Lower the level's
 * [`BucketSizeThresholds`][crate::credit::calibration::BucketSizeThresholds]
 * entry if that correlation materially matters for a thin bucket.
 */
export interface FoldUpRecord {
  /**
   * Immediate parent bucket path (e.g. `"IG.EU"`), recorded for
   * diagnostics only. The member's risk is **not** re-assigned to this
   * bucket's factor — the parent level was already peeled at `k − 1` (if
   * active); the sparse bucket's own variation moves into the issuer adder
   * instead.
   */
  folded_to: string;
  /**
   * Issuer that was folded up.
   */
  issuer_id: Id;
  /**
   * Hierarchy level at which the fold-up occurred.
   */
  level_index: number;
  /**
   * Bucket path before the fold-up (e.g. `"IG.EU.FIN"`).
   */
  original_bucket: string;
  /**
   * Human-readable reason for the fold-up (e.g. `"fewer than 5 issuers"`).
   */
  reason: string;
}
/**
 * All inputs the calibrator needs for a single calibration run.
 */
export interface CreditCalibrationInputs {
  /**
   * Calibration anchor date (must equal the final panel date).
   */
  as_of: DateWire;
  /**
   * Issuer spreads at `as_of` in decimal units (level space).
   */
  as_of_spreads: {
    [k: string]: number;
  };
  /**
   * Generic factor series + spec.
   */
  generic_factor: GenericFactorSeries;
  /**
   * Complete regular issuer-spread history in decimal units.
   */
  history_panel: HistoryPanel;
  /**
   * Optional annualized idiosyncratic volatility overrides, in decimal
   * spread per square-root year (`0.001` means 10 bp per square-root year).
   *
   * Any finite nonnegative override, including zero, takes precedence.
   * Overridden issuers cannot contribute to bucket or global peer estimates.
   * Keys must identify panel issuers. The final volatility and variance
   * must be representable in bp and bp² respectively.
   */
  idiosyncratic_overrides: {
    [k: string]: number;
  };
  /**
   * Per-issuer hierarchy tags (point-in-time).
   */
  issuer_tags: IssuerTagPanel;
  /**
   * Option-adjusted spread duration in **years** (`> 0`) per issuer.
   *
   * Required when
   * [`CreditCalibrationConfig::bucket_weighting`][super::config::CreditCalibrationConfig::bucket_weighting]
   * is [`BucketWeighting::Dts`][super::config::BucketWeighting::Dts].
   * The historical peel weights each date by contemporaneous DTS
   * (`SD × panel spread_bp` at that date); the anchor uses as-of DTS.
   * Persisted on each
   * [`IssuerBetaRow`][crate::credit::hierarchy::IssuerBetaRow] so
   * decompose can rebuild DTS from the current spread. The duration is a
   * single value across the calibration window (no per-date duration
   * series).
   */
  spread_durations?: {
    [k: string]: number;
  };
}
/**
 * Generic (PC) factor reference and aligned values.
 */
export interface GenericFactorSeries {
  /**
   * Reference (name + series_id) embedded into the artifact.
   */
  spec: GenericFactorSpec;
  /**
   * Generic factor values aligned with [`HistoryPanel::dates`].
   *
   * Decimal units (`0.01` = 100 bp), same convention as issuer spreads.
   */
  values: number[];
}
/**
 * Reference to the generic (PC) time series used as the first factor.
 *
 * Values are not stored here; they live in
 * [`FactorHistories`] under the key `"credit::generic"`.
 */
export interface GenericFactorSpec {
  /**
   * Human-readable name for the generic factor (e.g. `"CDX IG 5Y"`).
   */
  name: string;
  /**
   * Caller's time-series identifier, used to look up the input data.
   */
  series_id: string;
}
/**
 * Issuer-spread history aligned to a complete regular date grid.
 *
 * `dates` is the sorted observation grid. `spreads[issuer]` has length
 * `dates.len()`. Every entry must be `Some(decimal_spread)` — gaps and
 * `None` are rejected at calibration. Callers pass **decimal** spreads
 * (`0.01` = 100 bp).
 *
 * Every spread must lie in the open decimal band `(-0.5, 2.0)` — i.e.
 * below 20,000 bp. Deeply distressed quotes at or above 200% running-spread
 * equivalents are rejected as looking like basis points; such names must be
 * excluded from the calibration universe.
 */
export interface HistoryPanel {
  /**
   * Observation dates (sorted ascending).
   */
  dates: DateWire[];
  /**
   * Per-issuer decimal spread series aligned with [`dates`][Self::dates].
   *
   * Each vector must be fully observed (`Some` at every date). Values are
   * decimal (`0.01` = 100 bp), converted to bp at calibrate entry.
   */
  spreads: {
    [k: string]: (number | null)[];
  };
}
/**
 * Point-in-time issuer tags at the calibration `as_of`.
 */
export interface IssuerTagPanel {
  /**
   * Tag map keyed by issuer.
   */
  tags: {
    [k: string]: IssuerTags;
  };
}
/**
 * Flat key-value taxonomy tags for an issuer.
 *
 * Uses `BTreeMap` so that serialization is deterministic and two artifacts
 * built from identical inputs produce byte-identical JSON.
 */
export interface IssuerTags {
  [k: string]: string;
}
/**
 * Per-factor breakdown of credit carry.
 */
export interface CreditCarryByLevel {
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`).
   */
  adder_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Sum of issuer-specific adder carry contributions.
   */
  adder_total: Money;
  /**
   * Generic (PC) factor contribution to credit carry.
   */
  generic: Money;
  /**
   * One entry per hierarchy level, in spec order.
   */
  levels: LevelCarry[];
  [k: string]: unknown;
}
/**
 * Carry contribution from a single hierarchy level.
 */
export interface LevelCarry {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`).
   */
  level_name: string;
  /**
   * Aggregate carry for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Factor-cut decomposition of carry under a calibrated `CreditFactorModel`.
 * Populated only when an `AttributionSpec.credit_factor_model` was supplied.
 * Purely additive — does not modify any existing field.
 *
 * # Reconciliation invariants (§7.4, all at 1e-8 absolute tolerance)
 *
 * With `w = s / (r + s)` the credit share used for the coupon split
 * (see `compute_carry_credit_split_and_decomposition`):
 *
 * - `rates_carry_total + credit_carry_total ≡ carry_detail.total` — the two
 *   legs partition the full carry, **including `pull_to_par`**, which is
 *   split on the same `w` (its wire field stays a single unsplit `Money`)
 * - `credit_carry_total ≡ Σ_lines SourceLine.credit_part + w × pull_to_par`
 *   (lines = coupon + roll)
 * - `credit_carry_total ≡ generic + Σ_levels(level.total) + adder_total`
 * - `rates_carry_total ≡ Σ_lines SourceLine.rates_part
 *   + (1 − w) × pull_to_par`
 * - `funding_cost` is a separate financing overlay outside both gross totals.
 *
 * # Attribution method coverage
 *
 * All four methods populate `carry_detail`: Parallel, Waterfall and Taylor
 * via `apply_total_return_carry` (theta + period economic cash, with financing
 * identified separately when configured), MetricsBased from the carry
 * decomposition metrics. `credit_carry_decomposition` is therefore emitted
 * on any path whose `carry_detail.coupon_income` is populated when a
 * `CreditFactorModel` is supplied — the decomposition logic is
 * method-agnostic.
 */
export interface CreditCarryDecomposition {
  /**
   * Per-factor breakdown of `credit_carry_total`.
   */
  credit_by_level: CreditCarryByLevel;
  /**
   * Sum of credit components across split source lines.
   */
  credit_carry_total: Money;
  /**
   * Deterministic traceability id of the model used (matches
   * `CreditFactorAttribution.model_id`).
   */
  model_id: string;
  /**
   * Sum of rates components across split source lines, minus funding cost.
   */
  rates_carry_total: Money;
  [k: string]: unknown;
}
/**
 * Complete future cash inputs and hazard reference for one identified exposure.
 */
export interface CreditMemberState {
  /**
   * ID of a hazard curve in the same market.
   */
  credit_curve_id: string;
  /**
   * Exact issuer identifier, independent of the hazard ID.
   */
  issuer_id: string;
  /**
   * Future cash recovery fraction.
   */
  recovery_rate: number;
  /**
   * Fraction of original pool notional.
   */
  weight: number;
}
/**
 * Hierarchy-level decomposition of credit P&L, opt-in via
 * `AttributionSpec.credit_factor_model`.
 *
 * The reconciliation invariant
 *
 * ```text
 * generic_pnl + Σ_levels(level.total) + adder_pnl_total + curve_shape_pnl ≡ credit_curves_pnl
 * ```
 *
 * holds at absolute tolerance `1e-8` for both metrics-based and Taylor methods.
 * `curve_shape_pnl` is the non-parallel hazard-curve residual;
 * for a purely parallel credit move it is zero and the invariant reduces to
 * the historical `generic + Σ levels + adder` form.
 *
 * **Single-instrument scope**: when produced via the valuations-layer
 * per-instrument attribution wire (`metrics_based`, `taylor`), each call
 * processes a single instrument. Therefore `LevelPnl.by_bucket` will contain
 * at most one entry per call (the issuer's bucket at that level).
 * Portfolio-level multi-bucket aggregation is provided at the portfolio layer.
 */
export interface CreditFactorAttribution {
  /**
   * Diagnostic: absolute magnitude of the per-issuer adder step P&L
   * (`|adder_pnl_total|`). Surfaced so downstream consumers can detect
   * when the adder is absorbing significant non-parallel curve moves.
   * A `tracing::warn!` is also emitted by the cascade builder when the
   * adder magnitude exceeds `credit_cascade::ADDER_MAGNITUDE_WARN_RATIO`
   * of total credit P&L.
   */
  adder_magnitude?: Money | null;
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`, default off).
   */
  adder_pnl_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Total adder P&L: `Σ_i CS01_i × Δadder_i` (canonical signed CS01).
   * This is the **parallel** issuer-idiosyncratic move only; non-parallel
   * curve-shape risk is reported separately in [`Self::curve_shape_pnl`].
   *
   * **Degenerate (no factor observations) semantics**: when the market
   * carries no scalar series for any credit factor, nothing about the
   * issuer's spread move is identifiably systematic, so the entire
   * parallel ΔS is routed here (generic and level components are zero).
   */
  adder_pnl_total: Money;
  /**
   * P&L attributed to the **non-parallel** part of the hazard-curve move
   * (steepening / twist / term-structure roll) — the curve-shape residual.
   *
   * On the linear (MetricsBased / Taylor) wire the parallel steps are
   * single-CS01 × Δbp products, so this closing residual also absorbs
   * **spread convexity** of large parallel moves — read it as
   * "non-parallel + higher-order", not pure curve shape, on that path.
   * The reprice-based parallel/waterfall cascades distribute convexity
   * into the steps via cumulative bumps.
   *
   * The reconciliation invariant is:
   * `generic + Σ levels + adder + curve_shape ≡ credit_curves_pnl`.
   */
  curve_shape_pnl: Money;
  /**
   * P&L attributed to the generic (PC) credit factor:
   * `Σ_i CS01_i × β_i^PC × ΔF_PC` (canonical signed CS01 = ∂PV/∂s,
   * negative for long credit — no extra negation).
   */
  generic_pnl: Money;
  /**
   * One entry per [`finstack_quant_factor::credit::hierarchy::HierarchyDimension`]
   * in the spec order recorded by the model's hierarchy.
   */
  levels: LevelPnl[];
  /**
   * Deterministic traceability ID for the calibrated model. Format:
   * `format!("{}/{:016x}", model.as_of, fnv1a64(serde_json::to_string(model)))`.
   */
  model_id: string;
  [k: string]: unknown;
}
/**
 * P&L contribution from a single hierarchy level.
 */
export interface LevelPnl {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path
   * (e.g. `"IG.EU.FIN"`). Empty when
   * `CreditFactorDetailOptions.include_per_bucket_breakdown == false`.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`, `"sector"`,
   * or a custom dimension key).
   */
  level_name: string;
  /**
   * Aggregate P&L for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Checked credit model with reusable validation and snapshot identity.
 *
 * Calibration and deserialization establish validity. Field access borrows
 * the underlying [`CreditModelData`]. Any mutable borrow, including a nested
 * field edit, invalidates both results before the caller can make changes.
 * Construct supplied models with [`CreditFactorModel::try_from`].
 */
export interface CreditFactorModel {
  /**
   * Factor level values at the calibration anchor date.
   */
  anchor_state: LevelsAtAnchor;
  /**
   * Calibration anchor date (`as_of`).
   */
  as_of: DateWire;
  /**
   * Bucket-mean weighting used at calibration and required at decompose.
   *
   * [`BucketWeighting::Equal`] artifacts must not be DTS-weighted at
   * decompose; [`BucketWeighting::Dts`] artifacts rebuild weights from
   * persisted [`IssuerBetaRow::spread_duration`] × current spread (bp).
   */
  bucket_weighting: BucketWeighting;
  /**
   * History window consumed by calibration.
   */
  calibration_window: DateRange;
  /**
   * Existing factor-model config (factors, covariance, matching).
   */
  config: FactorModelConfig;
  /**
   * Structured calibration diagnostics for programmatic coverage checks.
   */
  diagnostics: CreditCalibrationDiagnostics;
  /**
   * Embedded factor histories (recommended for self-contained artifacts).
   *
   * A calibrated source can replay its panel if this derived copy is omitted.
   */
  factor_histories?: FactorHistories | null;
  /**
   * Reference to the generic PC factor series.
   */
  generic_factor: GenericFactorSpec;
  /**
   * Ordered hierarchy specification (broadest → narrowest).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Per-issuer beta rows, sorted by `issuer_id` for wire stability.
   */
  issuer_betas: IssuerBetaRow[];
  /**
   * Regular observation frequency used to annualize variance (`252`/`12`/`4`).
   */
  panel_frequency: PanelFrequency;
  /**
   * Beta regression policy used during calibration.
   */
  policy: IssuerBetaPolicy;
  /**
   * Exact namespaced v1 schema marker.
   */
  schema: CreditFactorModelSchema;
  /**
   * Explicit source and calibration replay evidence.
   */
  source: CreditModelSource;
  /**
   * Correlation estimate derived from the authoritative covariance matrix.
   *
   * Both `static_correlation` and `vol_state.factors` reflect the final
   * `config.covariance` (including after ridge or Ledoit-Wolf shrinkage).
   * Zero-variance axes map to `None`. Diagnostic `pre_ridge_correlation`
   * and `standalone_factor_variances` are preserved separately in
   * `diagnostics.covariance`.
   */
  static_correlation: FactorCorrelationMatrix;
  /**
   * Whether calibration peeled a return panel or a raw level panel.
   */
  use_returns_or_levels: PanelSpace;
  /**
   * Factor variances derived from `config.covariance` and issuer residual
   * variances at the anchor date.
   *
   * `vol_state.factors` mirrors the diagonal of `config.covariance`;
   * standalone pre-regularization Sample/EWMA factor variances are recorded
   * in `diagnostics.covariance.standalone_factor_variances`.
   */
  vol_state: VolState;
}
/**
 * Snapshot of all factor levels at the calibration anchor date.
 *
 * Used as the carry term in attribution: `L(t) = L_anchor + ΔL(t)`.
 */
export interface LevelsAtAnchor {
  /**
   * Per-level anchor values in hierarchy spec order.
   */
  by_level: LevelAnchor[];
  /**
   * Value of the generic PC factor at `as_of`.
   */
  pc: number;
}
