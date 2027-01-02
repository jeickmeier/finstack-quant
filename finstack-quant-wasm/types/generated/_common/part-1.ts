// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { ActiveMarketBinding, AdvanceRate, AdvancingPolicy, AgencyMbsPassthrough, AgencyProgram, AmortizationEvent, AmortizationSpec, AntiDilutionPolicy, AssetDynamics, AssetType, AtHitPayment, Attributes, AttributionMethod, AveragingMethod, BarrierCrossing, BarrierDirection, BarrierType, BasketExpense, BondQuoteInput, BoundsType, BusinessDayConvention, CFKind, CalibrationParameter, CallExercisePolicy, CallScope, CapFloorVolType, CashSettlementMethod, CashflowRepresentation, CashflowSpec, CatchUpMode, CdsConvention, CdsDateRegime, CdsDocClause, CdsOptionOutcome, CdsOptionSpreadModel, CdsOptionStrike, CdsValuationConvention, ClearingStatus, CliquetPayoffType, CollateralAssetClass, CollateralType, CommitmentFeeBase, CommodityConvention, CommodityFutureFixing, CommodityFutureMarkBasis, CommoditySwaptionSettlement, Compounding, ConcentrationScope, ConstituentReference, ConstituentSizing, ConversionPolicy, CorporateBorrowingBaseSpec, CorrelationStructure, CorrelationWire, CouponType, CoveragePlacement, CoverageTestAction, CoverageTestType, CreditRating, CreditSpreadProcessSpec, CreditStateVariable, Currency, DateWire, DayCount, DayCountContextState, DealType, DecimalWire, DefaultModelSpec, DefaultedValuation, DeflationProtection, DigitalPayoutType, DividendAdjustment, DrawRepaySpec, DynamicRecoveryModel, ExecutionPolicy, ExerciseStyle, FinalPayoffType, FixedCompoundingBasis, FlatCarryPolicy, FloatingLegCompounding, ForecastTiming, FundEventKind, FundingLeg, FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FxBarrierObservation, FxConversionPolicy, FxFutureMarkSource, FxOptionDelivery, FxSpotBasis, GenericPoolAssumptions, GridMode, Id, ImMethodology, IndexEventCash, IndexPricing, IndexationMethod, InflationLag, InflationSeries, InflationVolatilityExpiry, InstrumentPricingOverrides, IntegralFeeKind, InterestRateProcessSpec, IssuePrice, IssuerCallState, LeverageHazardMap, ListedFutureSettlement, LoanCallType, LookbackType, LossAllocationPolicy, LossRecognition, MarginTenor, MertonBarrierType, MetricPricingOverrides, ModelKey, Money, Monitoring, NdfFixingSource, NdfQuoteConvention, NotionalExchange, NplResolutionAnchor, OidPolicy, OptionType, OveradvancePolicy, OvernightIndexConstraintApplication, OvernightSpreadCompounding, PayReceive, PaymentDisposition, PayoutTiming, PeFundWaterfallTranche, PikSchedule, Position, PositiveF64Wire, PrepaymentApplicationOrder, PrepaymentModelSpec, PrepaymentPenalty, ProceedsSource, ProtectionSettlement, ProtectionStartConvention, ProtectionWindow, PutExercisePolicy, RateOptionType, RateSpec, RealEstatePropertyType, RealEstateValuationMethod, RealYieldConvention, RealizedVarMethod, RecoveryModelSpec, RecoverySpec, RepoDayCountWire, ReserveInterestDestination, ReturnFloorKind, RoundingContext, SabrParameters, ScenarioPricingOverrides, SeedWire, SeriesAuthority, SeriesExtrapolation, SeriesInterpolation, SettlementType, SifmaSettlementClass, SimmCreditClassification, SnowballState, SnowballVariant, StochasticDefaultSpec, StochasticPrepaySpec, StubKind, SwapNotional, SwapPriority, TarnState, TbaDeliveryState, TbaTerm, Tenor, TerminalValueSpec, ThresholdDirection, ToggleExerciseModel, TouchType, TrancheClaimKind, TrancheClaims, TrancheCopula, TranchePayment, TrancheQuoteBasis, TrancheSchedule, TreeGridPolicy, TrsDividendSettlement, UpfrontFee, UtilizationProcess, VariancePayment, VariancePhase, VarianceWingPolicy, VolatilityModel, WaterfallStyle, YieldBasis, YieldCompounding } from './part-0.js';
import type { BasketPricingConfig, Tranche, Waterfall, WaterfallRules } from './part-2.js';

/**
 * Committed asset-backed facility (warehouse line) against a collateral pool.
 *
 * The facility lends `drawn` of a `commitment` against `collateral`; the
 * borrowing base is the advance-rate-weighted eligible collateral after the
 * concentration limits. Each period the structured-credit engine runs a
 * synthetic two-class deal (the facility note and the residual): a
 * borrowing-base deficiency is a mandatory repayment ahead of the residual,
 * collateral principal recycles into new collateral while revolving and
 * repays the facility sequentially afterwards, the undrawn commitment
 * accrues `commitment_fee_bp`, and the residual keeps what is left. See
 * [`Self::synthesized_deal`] for the exact mapping.
 *
 * Rates are decimals (`rate`) or basis points (`*_bp`); `*_pct` fields are
 * percent values (`20.0` = 20%) and loss thresholds are decimal fractions
 * (`max_cumulative_loss`).
 */
export interface AssetBackedFacility {
  /**
   * Events that end revolving early.
   */
  amortization_events?: AmortizationEvent[];
  /**
   * Free-form attributes (tags and metadata).
   */
  attributes?: Attributes;
  /**
   * Advance rates, eligibility and concentration limits that define the
   * borrowing base.
   */
  borrowing_base_rules: BorrowingBaseRules;
  /**
   * Holiday calendar for the payment schedule (e.g. `"nyse"`); required
   * for pricing.
   */
  calendar_id?: Id | null;
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: CardPortfolioSpec | null;
  /**
   * Closing date; the first payment date is one `frequency` later.
   */
  closing_date: DateWire;
  /**
   * Collateral pool the facility lends against (asset rows, rep lines or
   * instrument collateral).
   */
  collateral: AssetPool;
  /**
   * Total commitment in the collateral currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (`50` = 0.50%). Defaults to zero.
   */
  commitment_fee_bp?: DecimalWire;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: CorrelationStructure | null;
  /**
   * Accrual convention of the facility interest and commitment fee.
   */
  day_count?: DayCount;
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
   * Discount curve for the facility and residual cashflows.
   */
  discount_curve_id: Id;
  /**
   * Amount drawn at closing, in the collateral currency; non-negative and
   * at most the commitment. Zero drawn principal is admitted against a
   * live positive commitment.
   */
  drawn: Money;
  /**
   * Scheduled draws after closing, ascending by date; each funds on the
   * first payment date at or after its date. The advance buys collateral
   * while the line revolves, so draws need asset or rep-line collateral
   * (instrument collateral is rejected).
   */
  draws?: DrawEvent[];
  /**
   * Explicit annual mean-reversion speed `κ >= 0` for the systematic
   * stochastic factor (`0.0` = persistent single-draw factor across the
   * horizon). Required when running stochastic rate/default/recovery models
   * whose specification does not itself carry a mean-reversion speed
   * (Record 15 item 3).
   */
  factor_mean_reversion?: number | null;
  /**
   * Transaction fees paid through the synthetic deal's waterfall ahead of
   * the facility's interest (trustee, servicing, ...); `None` for none.
   */
  fees?: DealFees | null;
  /**
   * Payment frequency of interest, fees and the borrowing-base test.
   */
  frequency: Tenor;
  /**
   * Stable facility identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Price the collateral realizes when the term-out ends and the
   * remaining collateral is liquidated to repay the facility, as a percent
   * of par. Required whenever a term-out or early repayment liquidation
   * applies; automatic par liquidation is not assumed.
   */
  liquidation_price_pct?: number | null;
  /**
   * Legal final maturity of the facility.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Required deterministic prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Quote compounding of the facility's spread (z-spread CS01), stated
   * independently of `frequency` (record CORE-CONVENTIONS-007 #9, O6).
   */
  quote_compounding: Compounding;
  /**
   * Facility coupon: a fixed all-in rate (decimal) or a floating index
   * plus spread.
   */
  rate: RateSpec;
  /**
   * Re-advance the facility each revolving period up to the commitment
   * and the borrowing base; needs asset or rep-line collateral.
   */
  readvance_to_borrowing_base?: boolean;
  /**
   * Required deterministic recovery model specification.
   */
  recovery_spec: RecoveryModelSpec;
  /**
   * Optional explicit reinvestment window while the facility revolves.
   * No reinvestment is synthesized implicitly from collateral type.
   */
  reinvestment?: ReinvestmentPeriod | null;
  /**
   * Optional explicit retained residual capital basis for residual IRR
   * reporting when distinct from `collateral − drawn`.
   */
  residual_capital?: Money | null;
  /**
   * Scheduled end of the revolving period.
   */
  revolving_end: DateWire;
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
   * Term-out window after revolving; `None` lets the collateral run to
   * `maturity`.
   */
  term_out?: TermOutSpec | null;
}
/**
 * Advance rates and concentration limits that define a borrowing base.
 */
export interface BorrowingBaseRules {
  /**
   * Advance rate per collateral class (first match wins, `"*"` last).
   */
  advance_rates: AdvanceRate[];
  /**
   * Concentration limits applied to the eligible collateral before the
   * advance rates, in order.
   */
  concentration_limits?: ConcentrationLimit[];
}
/**
 * Cap on the eligible collateral any one obligor, industry or asset class
 * may contribute; balance above the cap is excluded from the borrowing base.
 */
export interface ConcentrationLimit {
  /**
   * Maximum share of the eligible collateral, in percent (`20.0` = 20%).
   */
  max_pct: number;
  /**
   * Dimension the cap is measured on.
   */
  scope: ConcentrationScope;
}
/**
 * Portfolio assumptions for a credit-card master trust.
 */
export interface CardPortfolioSpec {
  /**
   * Annual charge-off rate as a decimal of the receivables balance;
   * replaces the default model unless an asset carries `mdr_override`.
   */
  charge_off_rate: number;
  /**
   * Investor allocation of trust collections fixed at the end of the
   * revolving period, as a decimal in `(0, 1]`. `None` freezes the
   * allocation at the investor's floating share
   * `investor_interest / (investor_interest + seller_interest)`.
   */
  fixed_allocation_decimal?: number | null;
  /**
   * Share of the receivables balance paid down each month, as a decimal
   * (`0.15` = 15% monthly payment rate). Drives principal collections in
   * place of the prepayment model.
   */
  monthly_payment_rate: number;
  /**
   * Optional restored frozen investor principal numerator for a seasoned
   * master trust already past its revolving period at the valuation cut
   * (Record 07 item 3).
   */
  opening_frozen_investor_base?: Money | null;
  /**
   * Annual portfolio yield (finance charges, interchange and fees) as a
   * decimal of the receivables balance; replaces the assets' coupons.
   */
  portfolio_yield: number;
  /**
   * Seller's interest in the trust receivables at the deal's valuation
   * date, in the pool currency. The pool is the investor interest; the
   * trust receivables are the two together. `None` means no seller
   * interest.
   */
  seller_interest?: Money | null;
}
/**
 * Main asset pool structure
 */
export interface AssetPool {
  /**
   * Underlying assets
   */
  assets: PoolAsset[];
  /**
   * AssetPool-level accounts
   * Collection account balance (collected but not yet distributed)
   */
  collection_account: Money;
  /**
   * Performance tracking
   * Cumulative defaults to date
   */
  cumulative_defaults: Money;
  /**
   * Cumulative prepayments (voluntary early repayment)
   */
  cumulative_prepayments: Money;
  /**
   * Cumulative recoveries on defaulted assets
   */
  cumulative_recoveries: Money;
  /**
   * Cumulative scheduled amortization (level-pay principal for amortizing assets).
   *
   * Part of the reconstructed original balance
   * ([`AssetPool::original_balance_or_reconstructed`]) when no explicit
   * `original_balance` is supplied.
   */
  cumulative_scheduled_amortization: Money;
  /**
   * Base currency for every asset and pool-level account.
   */
  currency: Currency;
  /**
   * Deal type classification
   */
  deal_type: DealType;
  /**
   * Excess spread account (accumulated excess interest)
   */
  excess_spread_account: Money;
  /**
   * AssetPool identifier
   */
  id: Id;
  /**
   * Real instruments held as collateral (bonds, term loans, revolvers).
   * Must be used with an empty `assets` vector and no `rep_lines`; the
   * simulation engine drives period flows from the instruments' own
   * schedules and materializes them into asset rows for every balance
   * consumer.
   */
  instruments?: InstrumentCollateral | null;
  /**
   * Original (cut-off) pool balance the deal's cumulative-loss triggers,
   * clean-up call factor and cumulative-loss/timing default curves are
   * stated against. `None` reconstructs it as the current balance plus
   * `cumulative_defaults`, `cumulative_prepayments` and
   * `cumulative_scheduled_amortization` (see
   * [`Self::original_balance_or_reconstructed`]); supply it when those
   * tallies are incomplete. Target curves require an explicit positive balance.
   * Current collateral may exceed it following par build.
   */
  original_balance?: Money | null;
  /**
   * Selected dimensionless rating-factor snapshot for performing collateral.
   * A missing selection leaves optional WARF unavailable.
   */
  rating_factor_table?: RatingFactorTable | null;
  /**
   * Reinvestment management
   * Reinvestment period configuration (if applicable)
   */
  reinvestment_period?: ReinvestmentPeriod | null;
  /**
   * Aggregated representative lines (optional optimization)
   * Must be used with an empty `assets` vector; normalized into the same engine.
   */
  rep_lines?: RepLine[] | null;
  /**
   * Reserve account balance (for credit enhancement)
   */
  reserve_account: Money;
  /**
   * Annual simple interest rate (decimal, ACT/360 on the opening balance
   * per legal period) earned by `reserve_account`. Defaults to `0.0`.
   */
  reserve_account_rate?: number;
  /**
   * Where the interest earned on `reserve_account` is paid.
   */
  reserve_interest_destination?: ReserveInterestDestination;
  /**
   * Target reserve balance that revolver repayments replenish toward
   * before counting as principal collections. `None` disables
   * replenishment from repayments.
   */
  reserve_target?: Money | null;
}
/**
 * Individual asset held in a structured-credit collateral pool.
 *
 * Monetary fields use the asset's native currency. Rates are annual decimal
 * rates unless a field explicitly says basis points.
 */
export interface PoolAsset {
  /**
   * Date on which the pool acquired the asset, if known.
   */
  acquisition_date?: DateWire | null;
  /**
   * Opening outstanding servicer advances carried into the simulation for a
   * seasoned delinquent asset, in the asset's currency (Record 04 item 3).
   * `None` initializes opening advances to zero.
   */
  advances?: Money | null;
  /**
   * Amortization schedule length in months from origination
   * (`acquisition_date`, else the deal closing) for level-pay assets, e.g.
   * `360` for a 30-year schedule on a 10-year loan: the level payment is
   * sized over `term − age` and the unamortized balance pays as a balloon
   * at maturity. `None` amortizes fully by maturity. Ignored when
   * `contractual_payment` is set.
   */
  amortization_term_months?: number | null;
  /**
   * Opening accrued borrower interest arrears carried into the simulation
   * for a seasoned delinquent asset, in the asset's currency (Record 04 item 3).
   * `None` initializes opening interest arrears to zero.
   */
  arrears_interest?: Money | null;
  /**
   * Opening unpaid scheduled borrower principal arrears carried into the
   * simulation for a seasoned delinquent asset, in the asset's currency
   * (Record 04 item 3). `None` initializes opening principal arrears to zero.
   */
  arrears_principal?: Money | null;
  /**
   * Economic asset classification used by pool-level assumptions.
   */
  asset_type: AssetType;
  /**
   * Current outstanding principal balance in the asset currency.
   */
  balance: Money;
  /**
   * Balloon maturity behavior (commercial mortgages): the share that does
   * not refinance at maturity is extended instead of paid.
   */
  balloon?: BalloonSpec | null;
  /**
   * Total commitment for revolving or delayed-draw collateral; `balance` is
   * the drawn part. `None` for fully funded assets.
   */
  commitment?: Money | null;
  /**
   * Contractual periodic payment for level-pay assets. Required for exact
   * seasoned-loan amortization; when absent it is inferred once from the
   * current state and the amortization term (or the remaining contractual
   * periods to maturity).
   */
  contractual_payment?: Money | null;
  /**
   * Day-count convention used for coupon and accrual calculations.
   */
  day_count: DayCount;
  /**
   * Economic default date for the outstanding recovery claim; required for defaulted assets.
   */
  default_date?: DateWire | null;
  /**
   * Whether the asset has defaulted (optional on the wire, default `false`).
   */
  defaulted?: boolean;
  /**
   * Delinquent balance per bucket (30, 60, 90 days past due, ...) at the
   * valuation date, in the pool's currency. Requires
   * `credit_model.delinquency` with the same number of buckets; the sum
   * must not exceed `balance`. `None` for a fully current asset.
   */
  delinquency_buckets?: Money[] | null;
  /**
   * Rates forward-curve identifier for floating-rate assets, such as SOFR-3M.
   */
  forward_curve_id?: string | null;
  /**
   * Stable identifier used to match the asset to diagnostics and scenarios.
   */
  id: Id;
  /**
   * Floor on the floating index in basis points (100 = 1%), applied before
   * `spread_bp` is added, matching `FloatingRateSpec::index_floor_bp`;
   * `None` for no floor. Ignored on fixed-rate rows.
   */
  index_floor_bp?: number | null;
  /**
   * Optional industry classification used by concentration checks.
   */
  industry?: string | null;
  /**
   * Interest-only period in months from origination: no scheduled
   * principal while the loan is younger than this, then the level payment
   * over the remaining schedule. `None` for no interest-only period.
   */
  io_months?: number | null;
  /**
   * Non-performing loan resolution: the loan pays nothing until the
   * resolution date, where a share liquidates (a default whose recovery
   * is the net proceeds) and the rest re-performs. The timeline replaces
   * the default flag: `defaulted` stays `false` and
   * `recovery_amount`/`default_date` stay unset.
   */
  liquidation?: LiquidationSpec | null;
  /**
   * Market price as percent of par (`60.0` = 60% of par). Read by the
   * excess-CCC coverage rule; an asset without a price is carried at par.
   */
  market_price_pct?: number | null;
  /**
   * Contractual maturity date of the asset.
   */
  maturity: DateWire;
  /**
   * Optional decimal Monthly Default Rate override.
   */
  mdr_override?: number | null;
  /**
   * Net operating income per annum of the property securing the loan,
   * in the loan's currency. The only NOI input of the CMBS pool
   * debt-service coverage ratio.
   */
  noi?: Money | null;
  /**
   * Optional obligor identifier used for single-name concentration limits.
   */
  obligor_id?: string | null;
  /**
   * Origination date of the loan or receivable, if known: the anchor for
   * the seasoning-dependent prepayment/default curves (PSA, SDA, ABS,
   * vector) and the amortization schedule. Falls back to
   * `acquisition_date`, then to the deal closing date (new collateral).
   */
  origination_date?: DateWire | null;
  /**
   * Prepayment penalty the borrower pays on voluntary prepayment; the
   * premium is collected as interest.
   */
  prepayment_penalty?: PrepaymentPenalty | null;
  /**
   * Acquisition price in the asset currency, used for trading gain/loss.
   */
  purchase_price?: Money | null;
  /**
   * Current all-in coupon as an annual decimal rate.
   */
  rate: number;
  /**
   * Optional agency credit rating of the obligor or asset; drives WARF,
   * the CCC bucket and `CoverageRules.rating_haircuts`.
   */
  rating?: CreditRating | null;
  /**
   * Realized or modeled recovery amount when the asset is defaulted.
   */
  recovery_amount?: Money | null;
  /**
   * Per-asset recovery fraction in [0, 1]; overrides the deal recovery model.
   */
  recovery_rate?: number | null;
  /**
   * Business days before each coupon period start on which the floating
   * index fixes (positive T-minus; `2` for term-SOFR loans, `0` fixes on
   * the period start). Days count on the index's publication calendar, or
   * on a weekends-only calendar for an index without published conventions.
   * Required when `forward_curve_id` is set; must be absent on fixed-rate
   * rows.
   */
  reset_lag_days?: number | null;
  /**
   * Optional decimal Single Monthly Mortality override.
   */
  smm_override?: number | null;
  /**
   * Special-servicing state: an appraisal reduction cuts the interest
   * advanced on the loan, and the special servicing fee accrues on it.
   */
  special_servicing?: SpecialServicingSpec | null;
  /**
   * Spread over the reference index in basis points for floating-rate assets.
   * Weighted-average-spread calculations use this field rather than the
   * all-in coupon because the index component is not a credit spread.
   */
  spread_bp?: number | null;
}
/**
 * Balloon terms of a commercial mortgage at its maturity.
 *
 * The performing balance at maturity splits three ways: `loss_prob` defaults
 * (a workout that recovers `100 − severity_pct` percent after
 * `workout_months`), `extension_prob` is extended `extension_months` at
 * `extension_rate` (the loan's coupon when `None`), and the rest pays as the
 * balloon. An extended level-pay balance keeps its schedule scaled by the
 * extended fraction; a fixed `extension_rate` on a floating loan replaces the
 * index and spread (an all-in modification rate).
 */
export interface BalloonSpec {
  /**
   * Months the extended share is extended.
   */
  extension_months: number;
  /**
   * Share of the balloon balance that fails to refinance and is extended,
   * as a decimal in `[0, 1]`.
   */
  extension_prob: number;
  /**
   * Annual coupon of the extended balance as a decimal; `None` keeps the
   * loan's coupon (index plus spread for a floating loan). A value is an
   * all-in fixed rate that replaces the index and spread.
   */
  extension_rate?: number | null;
  /**
   * Share of the balloon balance that defaults at maturity, as a decimal
   * in `[0, 1]`; `extension_prob + loss_prob ≤ 1`. Defaults to `0.0`.
   */
  loss_prob?: number;
  /**
   * Loss severity on the defaulted share in percent of its balance
   * (`40.0` = a 60% recovery). Defaults to `0.0`.
   */
  severity_pct?: number;
  /**
   * Months from maturity until the workout recovery is received; `0`
   * uses the deal's recovery lag. Defaults to `0`.
   */
  workout_months?: number;
}
/**
 * Resolution timeline of a non-performing loan.
 *
 * The loan pays no interest or principal until its resolution date — either
 * the explicit literal [`Self::resolution_date`] or `months_to_resolution`
 * from [`Self::anchor`]. On that date the share `1 − reperformance_prob` of
 * the balance liquidates: gross proceeds are `proceeds_pct%`, carry costs are
 * `carry_cost_pct%` (`carry_cost_pct <= proceeds_pct`, no silent zero clamp),
 * net recovery is `(proceeds_pct − carry_cost_pct)%`, and net principal
 * shortfall is `(100 − (proceeds_pct − carry_cost_pct))%`. The share
 * `reperformance_prob` re-performs at `modified_rate` (the loan's coupon when
 * `None`) from the following period on.
 */
export interface LiquidationSpec {
  /**
   * Anchor convention for `months_to_resolution` (`acquisition` or `closing`).
   */
  anchor?: NplResolutionAnchor;
  /**
   * Carry costs over the workout (taxes, insurance, legal, servicing
   * advances) as a percent of the liquidated balance, deducted from the
   * proceeds. Must not exceed `proceeds_pct` (Record 05 item 5).
   */
  carry_cost_pct?: number;
  /**
   * Annual coupon the re-performing share pays as a decimal; `None` keeps
   * the loan's coupon.
   */
  modified_rate?: number | null;
  /**
   * Months from [`Self::anchor`] to the resolution date when
   * [`Self::resolution_date`] is `None`.
   */
  months_to_resolution: number;
  /**
   * Gross liquidation proceeds as a percent of the liquidated balance.
   */
  proceeds_pct: number;
  /**
   * Share of the balance that re-performs at resolution instead of
   * liquidating, as a decimal in `[0, 1]`.
   */
  reperformance_prob?: number;
  /**
   * Optional explicit literal resolution date (Record 05 item 1). Takes
   * precedence over `months_to_resolution` when set.
   */
  resolution_date?: DateWire | null;
}
/**
 * One step of a step-down prepayment penalty: `pct` applies to
 * prepayments on or before `through`.
 */
export interface PenaltyStep {
  /**
   * Premium in percent of the prepaid balance (`3.0` = 3%).
   */
  pct: number;
  /**
   * Last date this step applies.
   */
  through: DateWire;
}
/**
 * Special-servicing state of a commercial mortgage.
 *
 * The appraisal reduction cuts eligible interest advances on delinquent
 * loans (an appraisal subordinate entitlement reduction, ASER) without
 * altering borrower contractual dues or gross par. The special servicing fee
 * accrues only on specially serviced balances.
 */
export interface SpecialServicingSpec {
  /**
   * Appraisal reduction in percent of the loan balance (`40.0` = 40%).
   */
  appraisal_reduction_pct: number;
}
/**
 * Real instruments held as pool collateral.
 *
 * Exactly one collateral representation may be populated on an
 * [`super::AssetPool`]: `assets`, `rep_lines` or `instruments`.
 */
export interface InstrumentCollateral {
  /**
   * Bonds in any form: fixed, floating, step-up, amortizing, custom
   * cashflows, with call/put schedules and return floors.
   */
  bonds?: Bond[];
  /**
   * Deal-level call exercise rule.
   */
  call_exercise?: CallExercisePolicy;
  /**
   * Per-instrument exercise overrides.
   */
  overrides?: InstrumentExerciseOverride[];
  /**
   * Deal-level put exercise rule.
   */
  put_exercise?: PutExercisePolicy;
  /**
   * Revolving credit facilities.
   */
  revolvers?: RevolvingCredit[];
  /**
   * Term loans, including delayed-draw commitments, PIK and call schedules.
   */
  term_loans?: TermLoan[];
}
/**
 * Bond instrument with fixed, floating, or amortizing cashflows.
 *
 * Cashflow sign convention (holder view):
 * - All contractual cashflows **received by a long holder** (coupons,
 *   amortization, final redemption) are represented as **positive** amounts.
 * - Cash outflows for the holder (e.g., purchase price, funding, short
 *   positions) are represented as **negative** amounts and are handled at
 *   trade level rather than in the bond's contractual schedule.
 *
 * Supports call/put schedules, quoted prices for yield-to-maturity calculations,
 * and custom cashflow schedule overrides. Uses a clean `CashflowSpec` that wraps
 * the canonical builder coupon specs for maximum flexibility and parity.
 *
 * [`finstack_quant_valuations_core::instruments::Instrument::value`] is the **dirty NPV at `as_of`**,
 * not the market dirty quote at settlement. Quoted YTM, z-spread, and DM
 * remain settlement-anchored.
 */
export interface Bond {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Optional call/put schedule (dates and redemption prices as % of par amount).
   */
  call_put?: CallPutSchedule | null;
  /**
   * Cashflow specification (fixed, floating, or amortizing).
   */
  cashflow_spec: CashflowSpec;
  /**
   * Optional credit curve identifier (default intensity). When present,
   * credit-rate pricing is enabled.
   */
  credit_curve_id?: Id | null;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Optional explicit `(down_shock_bp, up_shock_bp)` asymmetric rate-bump
   * widths in basis points for `EffectiveDuration` and `EffectiveConvexity`
   * three-node unequal-grid stencils (VALUATIONS-BONDS-15 §6).
   *
   * Both widths must be finite and strictly positive. When `None`, symmetric
   * bumps from `BumpConfig.rate_bump_bp` are used.
   *
   * @minItems 2
   * @maxItems 2
   */
  effective_shocks_bp?: [number, number] | null;
  /**
   * Whether the offset denotes the last settlement carrying the coupon. For gilts,
   * settlement goes ex on the next eligible business day after this record date.
   */
  ex_coupon_after_record?: boolean;
  /**
   * Calendar identifier for ex-coupon day counting.
   */
  ex_coupon_calendar_id?: Id | null;
  /**
   * Number of ex-coupon days before coupon date.
   */
  ex_coupon_days?: number;
  /**
   * Unique identifier for the bond.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date of the bond.
   */
  issue_date: DateWire;
  /**
   * Explicit original issue investment binding for issue-to-exit return
   * metrics (`MetricId::Moic`, `MetricId::MoicToWorst`; VALUATIONS-BONDS-20 §1).
   */
  issue_price?: IssuePrice | null;
  /**
   * Maturity date of the bond.
   */
  maturity: DateWire;
  /**
   * Optional Merton Monte Carlo configuration for structural credit PIK/toggle pricing.
   *
   * Used when pricing this bond with the `"merton_mc"` model key.
   */
  merton_mc_config?: MertonMcConfig | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount of the bond.
   */
  notional: Money;
  /**
   * Quote compounding of the z-spread and OAS (spread pricing, quote
   * inversion and CS01), stated independently of the coupon frequency (record
   * CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Optional repo (financing) discount curve for carry cost computation.
   */
  repo_curve_id?: Id | null;
  /**
   * Optional guaranteed minimum-return ("return floor") call protection.
   *
   * When present, the bond is treated as prepayable across the protection
   * window with redemption floored so the investor meets the target MOIC/XIRR.
   * Deterministic pricing lowers it into `call_put`; stochastic
   * rates-credit pricing evaluates it against each simulated distribution
   * and balance path.
   */
  return_floor?: ReturnFloorSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Authoritative frozen ledger of covered settled cash receipts through
   * `through_date` for seasoned return-floor lowering and lifetime MOIC
   * metrics (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
   */
  settled_history?: SettledCashHistory | null;
  /**
   * Calendar for counting the regular-way secondary-market settlement lag.
   * When omitted, settlement uses the coupon schedule's calendar.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Number of settlement days after trade date (e.g., 2 for T+2).
   */
  settlement_days?: number;
  /**
   * Optional rates-only lattice grid admission policy (VALUATIONS-BONDS-04 §4
   * & Owner Decision #29).
   *
   * Defaults to [`TreeGridPolicy::ExactNodes`] (strict `N * d = j * D` on
   * uniform BDT/BK grids, no snapping or cash splitting). Set
   * [`TreeGridPolicy::SnappedSteps`] explicitly only for legacy fixed-step
   * vendor screens.
   */
  tree_grid_policy?: TreeGridPolicy | null;
  /**
   * Optional explicit quoted-yield compounding basis elected for registered
   * yield-risk metrics (`DurationMac`, `DurationMod`, `Convexity`, `YieldDv01`)
   * and constant-yield carry repricing (VALUATIONS-BONDS-14 & -19).
   *
   * When `None`, registered yield-risk metrics use the bond's canonical
   * Street basis (`YieldCompounding::Street`).
   */
  yield_risk_compounding?: YieldCompounding | null;
}
/**
 * Schedule of call and put options for a bond.
 *
 * Contains lists of call and put options that can be exercised during the bond's life.
 * Used for pricing callable/putable bonds and calculating yield-to-worst.
 */
export interface CallPutSchedule {
  /**
   * Call options (issuer can redeem early).
   */
  calls: CallPut[];
  /**
   * Put options (holder can redeem early).
   */
  puts: CallPut[];
}
/**
 * Call or put option on a bond.
 *
 * Represents a single call or put option with an exercise period and redemption price.
 * Call options allow the issuer to redeem early; put options allow the holder to redeem early.
 */
export interface CallPut {
  /**
   * Last date when the option can be exercised, inclusive.
   *
   * Use the same value as `start` for one-day/discrete exercise.
   */
  end: DateWire;
  /**
   * Optional make-whole call specification.
   *
   * When set, the call price is computed as:
   *   `max(clean_floor, PV of remaining cashflows - accrued) + accrued`
   *
   * Here `clean_floor` is notional times `price_pct_of_par / 100`; the
   * reference PV discounts remaining cashflows at the reference curve plus
   * spread, and accrued interest is paid exactly once.
   *
   * This ensures the holder is compensated at treasury + spread for early redemption.
   * Common in investment-grade corporate and convertible bonds.
   */
  make_whole?: MakeWholeSpec | null;
  /**
   * Clean redemption price as percentage of par amount (100 means par).
   * Accrued coupon interest at exercise is added to determine the cash payment.
   */
  price_pct_of_par: number;
  /**
   * First date when the option can be exercised.
   */
  start: DateWire;
}
/**
 * Make-whole call specification.
 *
 * Defines the reference curve and spread used to compute the make-whole redemption
 * price. The issuer pays the holder the greater of par and the present value of
 * remaining cashflows discounted at the reference rate plus a spread.
 *
 * # Industry Practice
 *
 * - Investment-grade corporates: typically Treasury + 25-50 bp
 * - High-yield: typically Treasury + 50-100 bp
 * - Convertibles: typically Treasury + 50 bp
 */
export interface MakeWholeSpec {
  /**
   * Reference curve identifier (e.g., "USD-TREASURY").
   */
  reference_curve_id: Id;
  /**
   * Spread over the reference curve in basis points (e.g., 50.0 = T+50bps).
   */
  spread_bp: number;
}
/**
 * Fixed-rate coupon specification.
 *
 * This type combines the coupon quote, payment behavior, and schedule
 * conventions required to emit a fixed-rate leg.
 */
export interface FixedCouponSpec {
  /**
   * Coupon settlement behavior: cash, PIK, or an explicit split of the
   * coupon amount.
   */
  coupon_type: CouponType;
  /**
   * Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
   */
  rate: DecimalWire;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
/**
 * Validated contractual schedule conventions for coupons and periodic fees.
 */
export interface ScheduleParams {
  /**
   * Apply the payment adjustment rule to each shared accrual boundary.
   */
  adjust_accrual_dates: boolean;
  /**
   * Adjustment applied to payment dates and, if selected, accrual dates.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Registered schedule calendar. Required for adjustments, positive payment lags and Bus/252.
   */
  calendar_id?: Id | null;
  /**
   * Contractual basis for coupon year fractions.
   */
  day_count: DayCount;
  /**
   * Positive interval between nominal coupons.
   */
  frequency: Tenor;
  /**
   * Natural tenor, calendar month-end or quarterly IMM roll.
   */
  grid: GridMode;
  /**
   * Nonnegative business days added after payment adjustment. Defaults to zero on the wire.
   */
  payment_lag_days?: number;
  /**
   * Which endpoint may depart from a regular grid and how to handle the stub.
   */
  stub: StubKind;
}
/**
 * Floating coupon specification (composes FloatingRateSpec).
 *
 * Used by the cashflow builder for instruments with floating rate coupons.
 * Embeds the canonical `FloatingRateSpec` for rate projection and adds
 * coupon-specific settings like payment frequency and PIK behavior.
 */
export interface FloatingCouponSpec {
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type: CouponType;
  /**
   * Floating rate specification (contains index, spread, floor, cap, etc).
   */
  rate_spec: FloatingRateSpec;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
/**
 * Floating coupon benchmark and exact controls. Simple term requests use
 * the registered benchmark tenor, independently of the payment frequency.
 */
export interface FloatingRateSpec {
  /**
   * Cap on all-in rate in basis points (applied after spread and gearing).
   *
   * Example: all_in_cap_bp = Some(1000.0) ensures all-in rate <= 10%.
   */
  all_in_cap_bp?: DecimalWire | null;
  /**
   * Floor on all-in rate in basis points (Min Coupon).
   *
   * Applied to the final calculated rate after gearing and spread.
   */
  all_in_floor_bp?: DecimalWire | null;
  /**
   * One term fixing (`Simple`) or an explicit overnight aggregation method.
   */
  compounding: FloatingLegCompounding;
  /**
   * Calendar on which the reset lag is counted and overnight rates are
   * observed.
   *
   * When omitted, a registered index uses its own fixing calendar (`sofr`
   * for `USD-SOFR`) and any other index uses weekends only. The coupon
   * schedule's calendar never supplies it.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Associated projection factor curve, required only for unpublished observations.
   */
  forward_curve_id?: Id | null;
  /**
   * Gearing/leverage multiplier, applied before the all-in
   * floor and cap; [`Self::gearing_includes_spread`] sets whether it also
   * scales the spread.
   *
   * Example: gearing = 2.0 with `gearing_includes_spread = true`
   * doubles `index + spread`.
   *
   * **Restriction:** gearing must be strictly positive (`gearing > 0`);
   * projection rejects zero or negative gearing, so inverse floaters
   * (negative gearing) are not currently expressible with this field.
   */
  gearing: DecimalWire;
  /**
   * Whether gearing includes the spread.
   *
   * - `true`: `rate = (index + spread) * gearing`
   * - `false`: `rate = (index * gearing) + spread` (Affine model)
   */
  gearing_includes_spread: boolean;
  /**
   * Cap on index rate in basis points (applied to index component).
   */
  index_cap_bp?: DecimalWire | null;
  /**
   * Annualization convention for a custom term benchmark. Registered indices
   * require the registered day count if this is supplied. Custom variable-term
   * observations require an explicit day count for their own index interval.
   */
  index_day_count?: DayCount | null;
  /**
   * Floor on index rate in basis points (applied to index component).
   *
   * Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
   */
  index_floor_bp?: DecimalWire | null;
  /**
   * Contractual index in the selected annual-decimal fixing snapshot.
   */
  index_id: Id;
  /**
   * Day-count basis for the overnight compounding denominator.
   *
   * This controls the annualization factor used when compounding daily
   * overnight fixings: 360 for SOFR and €STR, 365 for SONIA and TONA. It
   * belongs to the index and never comes from the coupon's accrual day count.
   *
   * When `None` and `compounding` is an overnight variant, a registered index
   * supplies its own day count. An index that is not registered needs an
   * explicit `Act360` or `Act365F`. A value that contradicts the registered
   * index is an error. Forbidden for term coupons.
   */
  overnight_basis?: DayCount | null;
  /**
   * Index floor/cap application policy for overnight-compounded coupons.
   *
   * With changing principal, the builder retains daily compounded-rate
   * increments. Any bound applied to the final period index or all-in
   * rate contributes a uniform annual-rate adjustment over the coupon's
   * contractual accrual time; interim cumulative prefixes are not bounded.
   */
  overnight_index_constraints?: OvernightIndexConstraintApplication | null;
  /**
   * Term reset lag in business days before the actual parent start. Overnight methods require zero.
   */
  reset_lag_days: number;
  /**
   * Spread/margin over index in basis points. Uses Decimal for exact representation.
   */
  spread_bp: DecimalWire;
}
/**
 * Step-up/step-down coupon specification.
 *
 * Defines a coupon that changes rate at specified dates, commonly used
 * in bank capital instruments (AT1/Tier 2) and some agency bonds.
 *
 * The rate for each coupon period is determined by the last step date
 * that falls on or before the period start date. If no step has occurred,
 * the initial rate is used.
 */
export interface StepUpCouponSpec {
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type: CouponType;
  /**
   * Initial coupon rate (annual, decimal). Used until the first step date.
   */
  initial_rate: DecimalWire;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
  /**
   * Step schedule: (effective_date, new_rate). Must be sorted by date.
   * Each entry sets the rate from that date forward until the next step.
   *
   * **Date convention:** `effective_date` is compared against each
   * accrual period's *unadjusted* `accrual_start`. Specify dates as
   * unadjusted accrual-period boundaries (typically the issue date plus
   * integer multiples of `frequency`); business-day adjustment is not
   * applied here. An off-cycle change waits for the next raw period start.
   */
  step_schedule: [DateWire, DecimalWire][];
}
/**
 * Couponless (zero-coupon) principal-only bond specification
 * (VALUATIONS-BONDS-01 §1–§2).
 *
 * Compiles only the contractual principal exchange (initial draw and literal
 * maturity redemption) without synthesizing a `0.0` fixed coupon schedule.
 */
export interface ZeroCouponSpec {
  /**
   * Business-day convention for settlement / exercise date adjustments.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for business-day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention used for yield and quote-time measurement.
   */
  day_count: DayCount;
  /**
   * Nominal yield compounding reference frequency (e.g., `Tenor::annual()`).
   */
  frequency: Tenor;
}
/**
 * Supplied validated cashflow schedule (single tagged election replacing the
 * competing `Bond::custom_cashflows` override per VALUATIONS-BONDS-01 §1, §3).
 */
export interface CustomCashflowSpec {
  /**
   * Optional explicit schedule conventions (day count, nominal frequency,
   * BDC, calendar) for downstream quote/yield/settlement consumers. Never
   * inferred from modal payment gaps.
   */
  conventions?: ScheduleParams | null;
  /**
   * Pre-built validated contractual cashflow schedule.
   */
  schedule: CashFlowSchedule;
}
/**
 * Immutable classified events, their source context and optional principal history.
 *
 * Both construction and deserialization go through [`Self::from_flows`].
 * Keeping the fields private preserves schedule validation for all readers.
 */
export interface CashFlowSchedule {
  flows: CashFlow[];
  meta: CashFlowMeta;
  opening?: Opening | null;
}
/**
 * A single dated cash-flow (payment or reset).
 *
 * Represents a monetary flow at a specific date with metadata
 * for proper classification and risk calculation.
 *
 * Deserialization validates the row (record CORE-CONVENTIONS-015 #10).
 */
export interface CashFlow {
  /**
   * Optional contractual accrual metadata owned by this flow.
   */
  accrual?: CashFlowAccrual | null;
  /**
   * Accrual factor used for coupon amount and sensitivity.
   */
  accrual_factor: number;
  /**
   * Monetary amount including its currency.
   */
  amount: Money;
  /**
   * Payment date (or payment date for principal/fee, or reset date for `CFKind::Floating`).
   */
  date: DateWire;
  /**
   * Category/kind of cash-flow.
   */
  kind: CFKind;
  /**
   * Economic date of the principal movement, independent of cash payment.
   * Required with `principal_delta` on every principal-like row and absent
   * otherwise; there is no payment-date fallback. PIK and write-down rows
   * are dated at it (record CORE-CONVENTIONS-015 #6).
   */
  principal_date?: DateWire | null;
  /**
   * Explicit change in outstanding principal, in the cashflow currency.
   * Positive increases outstanding. Required on every principal-like row
   * (zero included) and absent on every other kind; nothing is inferred
   * from the amount or kind (record CORE-CONVENTIONS-015 #4, #5).
   */
  principal_delta?: Money | null;
  /**
   * Effective rate used to calculate this cashflow (None if not rate-based or unknown).
   *
   * For interest/fees: the annual rate used in the calculation
   * For notional/amortization/PIK: typically None
   *
   * This is stored at cashflow creation time when available.
   * For instruments with intra-period events (e.g., revolving credit with draws/repays),
   * this may represent a time-weighted average rate across sub-periods.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  rate?: number | null;
  /**
   * Optional index reset date (for floating coupons).
   */
  reset_date?: DateWire | null;
  /**
   * Optional fixing provenance for derivative settlements.
   */
  settlement_source?: SettlementSource | null;
}
/**
 * Contractual accrual metadata attached to one cashflow.
 *
 * Deserialization validates the slice (record CORE-CONVENTIONS-015 #10).
 */
export interface CashFlowAccrual {
  /**
   * The complete day-count context the accrual factor was calculated with
   * (record CORE-CONVENTIONS-015 #7): the calendar for calendar-dependent
   * conventions (BUS/252 requires it; joint calendars use `+`), the coupon
   * frequency and the regular ICMA reference period or full ACT/365L coupon
   * bounds (`coupon_period`, retained for every subinterval of that
   * coupon), and whether `end` is the instrument termination date for the
   * 30E/360 ISDA February exception (`None` is unspecified, which that
   * convention rejects).
   */
  context: DayCountContextState;
  /**
   * Original payment-period accrual when this row represents only a component.
   */
  coupon_period?: CashFlowAccrual | null;
  /**
   * Day-count convention used for the accrual factor.
   */
  day_count: DayCount;
  /**
   * Contractual accrual-period end date.
   */
  end: DateWire;
  /**
   * Consecutive nominal boundaries for a coupon spanning multiple ICMA reference periods.
   *
   * @minItems 3
   */
  nominal_dates?: [DateWire, DateWire, DateWire, ...DateWire[]];
  /**
   * Projected index rate before spread, gearing, caps, or floors.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  projected_index_rate?: number | null;
  /**
   * Contractual accrual-period start date.
   */
  start: DateWire;
}
/**
 * Official observations supporting a fixed derivative settlement.
 */
export interface SettlementSource {
  /**
   * Publication authority and level adjustments for the observed values.
   */
  authority: SeriesAuthority;
  /**
   * Information cutoff for the observation set.
   */
  cutoff: DateWire;
  /**
   * Contract identifier for the observed payoff.
   */
  id: string;
}
/**
 * Metadata shared by an entire cashflow schedule.
 *
 * Carries the representation tag, the issue and maturity dates, projected
 * fixings for time rolls, and two informational fields (`calendar_ids`,
 * `commitment`) that no Rust engine reads.
 */
export interface CashFlowMeta {
  /**
   * Holiday calendar IDs used for schedule adjustments.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it; accrual uses each flow's `accrual.calendar_id`.
   */
  calendar_ids?: string[];
  /**
   * Total facility commitment for revolving and delayed-draw facilities;
   * `None` for instruments without one.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it.
   */
  commitment?: Money | null;
  /**
   * Owner-resolved coupon parents, preserving source identity across payment splits.
   */
  coupon_calculations?: CouponCalculation[];
  /**
   * Issue date of the instrument.
   */
  issue_date?: DateWire | null;
  /**
   * Contractual maturity date, distinct from an adjusted final payment date.
   */
  maturity?: DateWire | null;
  /**
   * Original overnight parents used to replay earned interest at an exercise cutoff.
   */
  overnight_coupons?: OvernightCoupon[];
  /**
   * Raw index observations used by projected floating coupons, before spread,
   * gearing, caps and floors; retained for deterministic time-roll fixings.
   */
  projected_fixings?: ProjectedFixing[];
  /**
   * Meaning of the schedule relative to waterfall policy.
   */
  representation: CashflowRepresentation;
  /**
   * Exact history used by a single-index schedule that has no ordinary coupon parents.
   * Prior hypothetical rows retain their model provenance separately from actual rows.
   */
  retained_fixings?: ScalarTimeSeries | null;
}
/**
 * Whole contractual coupon retained independently of its settlement rows.
 * The observation blocks of overnight coupons are retained in the schedule's
 * overnight parents. Composite cash rows deliberately omit single-slice context.
 */
export interface CouponCalculation {
  /**
   * Original contractual accrual, including any nominal reference intervals.
   */
  accrual: CashFlowAccrual;
  /**
   * Nominal schedule anchor.
   */
  anchor: DateWire;
  /**
   * Signed cash settled at the payment date.
   */
  cash: Money;
  /**
   * Ordered contributions covering the complete coupon.
   */
  contributions: CouponContribution[];
  /**
   * Contractual payment election.
   */
  coupon_type: CouponType;
  /**
   * Additional interest deferred by scheduled debt service, if any.
   */
  deferral?: CouponDeferral | null;
  /**
   * Publication adjustment after the reset lag. Absence means no adjustment.
   */
  fixing_convention?: BusinessDayConvention | null;
  /**
   * Floating controls, absent for fixed and step-selected rates.
   */
  floating?: FloatingRateSpec | null;
  /**
   * Whether the original accrual period is a stub.
   */
  is_stub: boolean;
  /**
   * Original accrual end if an explicit early termination cut this period short.
   */
  original_end?: DateWire | null;
  /**
   * True for the opposite side of a cash-only contract. Rates, growth
   * and principal remain in their original contractual convention.
   */
  payer?: boolean;
  /**
   * Parent cash date, independent of capitalization.
   */
  payment_date: DateWire;
  /**
   * Increase of principal from the coupon election at the accrual end.
   */
  pik: Money;
  /**
   * All-in annual decimal quote before cash or PIK allocation.
   */
  rate: DecimalWire;
  /**
   * Genuine single term observation before and after controls.
   */
  term?: TermObservation | null;
  /**
   * Signed amount before allocation, including the contractual side.
   */
  total: Money;
  /**
   * Unadjusted end of the contractual period.
   */
  unadjusted_end: DateWire;
  /**
   * Unadjusted start used to select the contractual rate.
   */
  unadjusted_start: DateWire;
}
/**
 * One constant economic balance over a contiguous part of an original coupon.
 * The first part starts on the parent start, and each following part starts on
 * the preceding end. The signed contribution is balance times unit growth.
 */
export interface CouponContribution {
  /**
   * Nonnegative principal held throughout the interval.
   */
  balance: Money;
  /**
   * Exclusive end of this interval.
   */
  end: DateWire;
  /**
   * Admitted year fraction from the original parent start through this end.
   */
  prefix: DecimalWire;
  /**
   * Signed exact rate-times-time or allocated overnight growth per unit of principal.
   */
  unit_growth: string;
}
/**
 * A scheduled payment below the contractual cash interest.
 */
export interface CouponDeferral {
  /**
   * Principal after intervening economic events and before the deferral.
   */
  opening: Money;
  /**
   * Extra capitalization in the amortization phase.
   */
  posted: Money;
}
/**
 * One admitted quote for one contractual reset, before and after exact controls.
 */
export interface TermObservation {
  /**
   * Positive year fraction in the index convention.
   */
  alpha: number;
  /**
   * Information date of the selected snapshot.
   */
  as_of: DateWire;
  /**
   * Principal denomination.
   */
  currency: Currency;
  /**
   * Exclusive end of the underlying index deposit.
   */
  end: DateWire;
  /**
   * Exact series observation key.
   */
  fixing_date: DateWire;
  /**
   * Contractual index independent of projection source.
   */
  index_id: Id;
  /**
   * Prior projection explicitly retained as a scenario observation.
   */
  model?: ProjectedFixing | null;
  /**
   * True only when this quote was taken from published history.
   */
  published: boolean;
  /**
   * Final contractual annual decimal rate.
   */
  rate: DecimalWire;
  /**
   * Annual decimal benchmark quote before controls.
   */
  raw_rate: number;
  /**
   * Selected projection curve, absent for observed values or external model quotes.
   */
  source?: Id | null;
  /**
   * Effective date of the underlying index deposit.
   */
  start: DateWire;
}
/**
 * A raw hypothetical observation frozen by a particular projection source.
 * Publication data never uses this representation.
 */
export interface ProjectedFixing {
  as_of: DateWire;
  date: DateWire;
  index_id: Id;
  source: string;
  value: number;
}
/**
 * An original overnight coupon retained for cutoff-specific exercise claims.
 */
export interface OvernightCoupon {
  /**
   * Original accrual period with its complete contractual day-count context.
   */
  accrual: CashFlowAccrual;
  /**
   * Currency of the funded balance to which the overnight rate applies.
   */
  currency: Currency;
  /**
   * Frozen observed and projected inputs used by this coupon.
   */
  observations: OvernightFixing[];
  /**
   * Cash settlement date for this parent; PIK capitalizes on its accrual end.
   */
  payment_date: DateWire;
  /**
   * Effective contractual rate, observation conventions and cash/PIK split.
   */
  spec: FloatingCouponSpec;
}
/**
 * One overnight fixing and what it adds to a coupon.
 */
export interface OvernightFixing {
  /**
   * Index return from the start of the period through this fixing, as a decimal.
   */
  accrued_return: number;
  /**
   * Simple growth over this fixing's days: `1 + rate * weight_days / basis`.
   */
  growth_factor: number;
  /**
   * Original projection of a model fixing materialized on an earlier roll.
   */
  model?: ProjectedFixing | null;
  /**
   * Business date whose benchmark rate is used.
   */
  observation_date: DateWire;
  /**
   * Exclusive end of the actual benchmark loan, independent of coupon clipping.
   */
  observation_end: DateWire;
  /**
   * Whether this quote was actually published, excluding materialized model history.
   */
  published: boolean;
  /**
   * Annual rate that accrues, as a decimal, after any daily index floor or cap.
   */
  rate: number;
  /**
   * Cumulative raw return before daily index controls.
   */
  raw_growth: number;
  /**
   * Decimal annual quote before daily index controls.
   */
  raw_rate: number;
  /**
   * Calendar days in `weight_start..weight_end`; three for a normal Friday.
   */
  weight_days: number;
  /**
   * Exclusive end of the days that supply this fixing's weight.
   */
  weight_end: DateWire;
  /**
   * Inclusive start of the days that supply this fixing's weight. Under
   * observation shift these are the shifted days, not the coupon days.
   */
  weight_start: DateWire;
}
/**
 * Date-indexed time series with flexible interpolation.
 *
 * Provides lightweight storage for historical or forecast data with step or
 * linear interpolation. Unlike full term structures, this is optimized for
 * sparse, irregularly-spaced observations.
 *
 * # Storage
 *
 * Uses columnar format with parallel arrays:
 * - Dates stored as i32 (days since Unix epoch) for compact size
 * - Values stored as f64
 * - Binary search for O(log n) lookup
 *
 * # Interpolation
 *
 * - **Step**: Last observation carried forward (LOCF)
 * - **Linear**: Linear interpolation between observations
 *
 * # Use Cases
 *
 * - **Economic indicators**: GDP, unemployment rate, PMI
 * - **Credit metrics**: Historical credit spreads, CDS levels
 * - **Commodity fundamentals**: Inventory levels, production data
 * - **Any sparse time series**: Where full curve infrastructure is overkill
 */
export interface ScalarTimeSeries {
  /**
   * Optional publisher, revision and level basis.
   */
  authority?: SeriesAuthority | null;
  /**
   * Optional currency
   */
  currency?: Currency | null;
  /**
   * Right-tail extrapolation policy
   */
  extrapolation: SeriesExtrapolation;
  /**
   * Series identifier
   */
  id: string;
  /**
   * Interpolation method
   */
  interpolation: SeriesInterpolation;
  /**
   * Hypothetical observations are disjoint from published observations.
   */
  model_fixings?: ProjectedFixing[];
  /**
   * Observations as (date, value) pairs
   */
  observations: [DateWire, number][];
}
/**
 * Principal immediately before all modeled movements on the opening date.
 */
export interface Opening {
  /**
   * Exact nonnegative opening principal in the tracked currency.
   */
  balance: Money;
  /**
   * First day of modeled activity, including movements on this date.
   */
  opening_date: DateWire;
  /**
   * Last economic date covered by the supplied history, inclusive.
   */
  through_date: DateWire;
}
/**
 * Configuration for Monte Carlo PIK bond pricing.
 */
export interface MertonMcConfig {
  /**
   * Barrier-crossing policy used for `MertonBarrierType::FirstPassage`.
   *
   * Default: `BrownianBridge` when the Merton model uses `FirstPassage`,
   * otherwise `Discrete`.
   */
  barrier_crossing: BarrierCrossing;
  /**
   * Deterministic cash or PIK elections for toggle dates in the no-default
   * benchmark only. Fixed cash, PIK and split dates keep their contract.
   * Without these elections a live toggle leaves loss and spread unavailable.
   */
  benchmark_pik_schedule?: PikSchedule | null;
  /**
   * Optional market-calibration specification.
   *
   * When set, the pricer first calibrates a structural parameter
   * (barrier or asset vol) to match a market quote using low-path MC
   * with common random numbers, then re-prices with full paths.
   */
  calibration?: MertonMcCalibrationSpec | null;
  /**
   * Optional explicit absolute PV tolerance (in native currency at `as_of`)
   * for the independent out-of-sample cash-validation stage after
   * calibration (VALUATIONS-BONDS-09 §7).
   *
   * Required whenever [`Self::calibration`] is `Some`: `|J_val(θ) − F·Q| <=
   * calibration_validation_tolerance_pv` is enforced directly. Must be
   * finite and strictly positive when supplied.
   */
  calibration_validation_tolerance_pv?: number | null;
  /**
   * Pre-computed discount factors for term-structure cashflow discounting.
   *
   * Each entry is `(year_fraction, discount_factor)`, sorted by time.
   * When set, cashflows are discounted using log-linear interpolation of
   * these factors instead of the flat `discount_rate`. The model's own
   * risk-free rate drives asset drift on either discount basis.
   */
  cashflow_dfs?: [number, number][] | null;
  /**
   * Optional dynamic (notional-dependent) recovery rate model.
   *
   * Recovery on default is evaluated pathwise as
   * `DynamicRecoverySpec::recovery_at_notional(N(τ))` with the selected
   * base plateau and contractual floor. A failed evaluation rejects pricing.
   */
  dynamic_recovery?: DynamicRecoverySpec | null;
  /**
   * Optional explicit decimal spread bracket `(lo, hi)` with `lo < hi`
   * required to solve `MertonMcResult::effective_spread_bp`
   * (VALUATIONS-BONDS-08 §10).
   *
   * When `None`, `effective_spread_bp` is reported as `None` without
   * auto-expanding a synthetic bracket.
   *
   * @minItems 2
   * @maxItems 2
   */
  effective_spread_bracket?: [number, number] | null;
  /**
   * Explicit annual leverage-intensity map required by a hazard toggle.
   * This map does not drive structural default.
   */
  endogenous_hazard?: EndogenousHazardSpec | null;
  /**
   * Merton structural credit model.
   */
  merton: MertonModel;
  /**
   * PIK schedule controlling per-coupon cash/PIK/toggle behavior.
   */
  pik_schedule: PikSchedule;
  /**
   * Recovery on default as a decimal fraction in `[0, 1]`.
   *
   * `dynamic_recovery`, when set, takes precedence over this flat rate.
   */
  recovery_rate: number;
  /**
   * Time steps per year for the simulation grid.
   */
  steps_per_year: number;
  /**
   * Required whenever [`PikSchedule`] includes [`PikMode::Toggle`].
   * Each equity comparison advances the configured PCG stream by
   * `(path * leg_count + leg) * coupon_count + coupon`, all zero-based.
   * Nonzero volatility requires streams disjoint from the outer simulation
   * when seeds match. A distance trigger requires positive remaining maturity.
   */
  toggle_model?: ToggleExerciseModel | null;
}
/**
 * Calibration settings for MC-to-market matching.
 *
 * When set on [`MertonMcConfig::calibration`], the pricer runs a low-path
 * bisection to solve for a structural parameter so that the cash base-case
 * MC price matches the target market quote, then re-prices with full paths.
 */
export interface MertonMcCalibrationSpec {
  /**
   * Search bracket for the calibrated parameter (low, high).
   * When `None`, auto-brackets based on the calibration parameter type.
   *
   * @minItems 2
   * @maxItems 2
   */
  bracket?: [number, number] | null;
  /**
   * Number of independent MC estimators used during calibration iterations (low paths).
   */
  low_paths: number;
  /**
   * Maximum bisection iterations.
   */
  max_iterations: number;
  /**
   * Which structural parameter to solve for.
   */
  parameter: CalibrationParameter;
  /**
   * Optional seed override used for the calibration run.
   */
  seed?: SeedWire | null;
  /**
   * Target market quote to match (interpreted at quote/settlement date).
   */
  target: BondQuoteInput;
  /**
   * Absolute tolerance on the **PV residual** (currency units at `as_of`).
   */
  tolerance_pv: number;
}
/**
 * Specification for dynamic (notional-dependent) recovery rate.
 *
 * Models the relationship between the accreted notional and the recovery
 * rate in default. As PIK accrual increases the notional relative to the
 * original base, recovery declines according to the chosen [`DynamicRecoveryModel`].
 * Deserialization enforces the same parameter invariants as the constructors.
 */
export interface DynamicRecoverySpec {
  /**
   * Base (reference) notional `N_0`.
   */
  base_notional?: number | null;
  /**
   * Base (reference) recovery rate `R_0`.
   */
  base_recovery: number;
  /**
   * Recovery model governing the notional-to-recovery mapping.
   */
  model: DynamicRecoveryModel;
}
/**
 * Specification for endogenous (leverage-dependent) hazard rate.
 *
 * Models the relationship between a firm's leverage and its instantaneous
 * hazard rate, allowing PIK accretion to change the hazard through the
 * updated debt balance.
 * Deserialization validates the parameters and rejects incomplete or
 * inconsistent tabular calibrations before they can be evaluated.
 */
export interface EndogenousHazardSpec {
  /**
   * Base (reference) hazard rate `lambda_0`.
   */
  base_hazard_rate?: number | null;
  /**
   * Base (reference) leverage level `L_0`.
   */
  base_leverage?: number | null;
  /**
   * Mapping function from leverage to hazard rate.
   */
  leverage_hazard_map: LeverageHazardMap;
}
/**
 * Merton structural credit model.
 *
 * Models a firm's equity as a call option on its assets, where default
 * occurs when asset value falls below the debt barrier.
 *
 * # Fields
 *
 * - `asset_value` (V_0): Current market value of the firm's assets.
 * - `asset_vol` (sigma_V): Annualized volatility of asset returns.
 * - `debt_barrier` (B): Face value of debt / default point.
 * - `risk_free_rate` (r): Continuous risk-free rate.
 * - `payout_rate` (q): Continuous dividend / payout yield on assets.
 * - `barrier_type`: Terminal or first-passage barrier monitoring.
 * - `dynamics`: Asset return dynamics specification.
 *
 * # Wire format
 *
 * Deserialization is routed through [`MertonModel::new`] via
 * `RawMertonModel`, so a model loaded from JSON satisfies exactly the same
 * invariants as one built in Rust. Unknown fields are rejected.
 */
export interface MertonModel {
  /**
   * Current firm asset value `V_0`, in the issuer's reporting currency.
   * Strictly positive.
   */
  asset_value: number;
  /**
   * Asset volatility `sigma_V`, annualized and expressed as a decimal
   * fraction (`0.25` is 25%). Strictly positive.
   */
  asset_vol: number;
  /**
   * Whether default is tested only at maturity or continuously over the
   * life of the debt.
   */
  barrier_type: MertonBarrierType;
  /**
   * Default barrier `B`, the debt face value the asset value is compared
   * against. Strictly positive and in the same currency as `asset_value`.
   */
  debt_barrier: number;
  /**
   * Stochastic process governing the asset value.
   */
  dynamics: AssetDynamics;
  /**
   * Continuous payout (dividend) rate on assets, as a decimal fraction.
   * Reduces the drift of the asset process under the risk-neutral measure.
   */
  payout_rate: number;
  /**
   * Continuously compounded risk-free rate `r`, as a decimal fraction.
   */
  risk_free_rate: number;
}
/**
 * Hard threshold toggle configuration.
 */
export interface ThresholdToggle {
  direction: ThresholdDirection;
  state_variable: CreditStateVariable;
  threshold: number;
}
/**
 * Logistic toggle configuration.
 */
export interface StochasticToggle {
  intercept: number;
  sensitivity: number;
  state_variable: CreditStateVariable;
}
/**
 * Validated comparison of two actions under a common discretely monitored GBM.
 */
export interface EquityComparison {
  /**
   * Nonnegative annual decimal volatility of assets.
   */
  asset_vol: number;
  /**
   * Positive horizon in model years.
   */
  horizon: number;
  /**
   * Positive number of paired paths.
   */
  paths: number;
  /**
   * Finite continuously compounded annual decimal risk-free rate.
   */
  risk_free_rate: number;
  /**
   * Exact PCG seed, serialized as a decimal string.
   */
  seed: SeedWire;
  /**
   * Positive number of discrete observation intervals including maturity.
   */
  steps: number;
  /**
   * Exact PCG stream, serialized as a decimal string.
   */
  stream: SeedWire;
  /**
   * Maximum admitted path-step pairs per decision, a positive safe integer.
   */
  work_budget: number;
}
/**
 * Guaranteed minimum-return call protection on a bond or loan.
 *
 * Attaching this spec declares that on any early issuer-called or prepaid
 * redemption within the protection window, the redemption price will be
 * floored so the investor's realized return meets the target. This is the
 * standard private-credit loan model (often called a "prepayment premium" or
 * "call protection" in credit agreements). The floor is anchored at the issue
 * date and issue price `V0`. The spec is lowered into a concrete call schedule
 * deterministically or evaluated path by path by the rates-credit LSMC engine.
 *
 * **Call-protection only**: the floor applies to EARLY issuer redemptions
 * within the [`ProtectionWindow`] and never at maturity. The held-to-maturity
 * path is unfloored. [`finstack_quant_valuations_core::metrics::MetricId::MoicToWorst`] is the
 * worst multiple of the issue price across all paths, the unfloored maturity path included.
 * The `xirr` metrics start from today's price, not from the issue price, so they do not
 * measure this floor.
 *
 * # Mathematical Foundation
 *
 * Let:
 * - `V0` = invested capital (issue price).
 * - `t` = early-redemption date.
 * - `cash_through(t)` = sum of positive cashflows received by the holder in
 *   the half-open interval `(issue, t]` (coupons and amortization; excludes
 *   the redemption itself).
 * - `yf(a, b)` = year fraction from date `a` to date `b` under `Act/365F`.
 *
 * **MOIC floor** — minimum money-on-invested-capital multiple `m`:
 *
 * ```text
 * dirty_required(t) = m · V0 − cash_through(t)
 * ```
 *
 * The clean redemption amount is `dirty_required(t) − accrued(t)`, floored by
 * the contractual clean call amount and par. The exercise engine adds
 * `accrued(t)` exactly once, so the holder's total cash meets the target when
 * the return floor binds.
 *
 * **XIRR floor** — minimum annualized IRR `r`:
 *
 * ```text
 * dirty_required(t) = (1 + r)^yf(issue, t)
 *                     · (V0 − Σ_{q ≤ t} coupon_q / (1 + r)^yf(issue, q))
 * ```
 *
 * The day-count convention for `yf` defaults to `Act/365F`, matching
 * [`finstack_quant_core::cashflow::xirr`] so the verification metrics
 * reproduce the floor target exactly.
 *
 * For both floors, accrued interest is subtracted before the clean redemption
 * is clamped at par and divided by outstanding notional. Accrued is added once
 * to the exercise proceeds by the pricing kernel.
 *
 * # Pricing behavior
 *
 * - Deterministic pricing produces a daily concrete call schedule.
 * - Stochastic factors use pathwise cash and PIK state in the bond LSMC engine,
 *   including term-reset and overnight floating coupons.
 * - Contractual make-whole calls compose with the floor: every issuer exercise
 *   amount is the greater of the return floor and that call's effective amount.
 * - Call-protection window and issue price must be supplied explicitly on
 *   every [`ReturnFloorSpec`] (no implicit par or full-window defaults per
 *   VALUATIONS-BONDS-05 §1–§2).
 *
 * # Invariants
 *
 * - MOIC multiple must be positive (`> 0`).
 * - XIRR rate must be finite and greater than `-1` (i.e., `-100%`).
 * - A [`ProtectionWindow::Between`] window must have `start <= end`.
 *
 * # References
 *
 * - **MOIC**: Standard private-equity and private-credit return metric.
 *   MOIC = total distributions / invested capital. See e.g. Rosenbaum, J. &
 *   Pearl, J. (2013). *Investment Banking: Valuation, Leveraged Buyouts, and
 *   Mergers & Acquisitions* (2nd ed.). Wiley Finance. `docs/REFERENCES.md#rosenbaum-pearl-2020`
 * - **XIRR / IRR**: Internal rate of return. See Brealey, R. A., Myers, S.
 *   C. & Allen, F. (2023). *Principles of Corporate Finance* (14th ed.).
 *   McGraw-Hill. Chapter 5 ("Net Present Value and Other Investment Criteria").
 * - **Call-protection / prepayment premiums**: Standard private-credit
 *   agreement term. LSTA (Loan Syndications and Trading Association).
 *   *The Handbook of Loan Syndications and Trading* (2nd ed.). Chapter on
 *   loan documentation and call protection.
 * - **Act/365F day count**: ISDA 2006 Definitions, Section 4.16(f). `docs/REFERENCES.md#isda-2006-definitions`
 */
export interface ReturnFloorSpec {
  /**
   * Issue price = invested capital `V0` (amount funded at issue; required per VALUATIONS-BONDS-05 §2).
   */
  issue_price: IssuePrice;
  /**
   * Which return metric is guaranteed, and its target.
   */
  kind: ReturnFloorKind;
  /**
   * Protection window (required per VALUATIONS-BONDS-05 §1).
   */
  window: ProtectionWindow;
}
/**
 * Authoritative frozen ledger of settled cash receipts through `through_date`
 * (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
 *
 * Empty `flows` with a valid `through_date >= as_of` explicitly documents
 * zero settled receipts through the valuation cut.
 */
export interface SettledCashHistory {
  /**
   * Authoritative dated settled cash receipts on or before `through_date`.
   */
  flows?: SettledCashflow[];
  /**
   * Inclusive date through which settled cash receipts are covered.
   */
  through_date: DateWire;
}
/**
 * One dated settled cash receipt in a [`SettledCashHistory`] ledger.
 */
export interface SettledCashflow {
  /**
   * Signed settled cash amount in the bond's native currency.
   */
  amount: Money;
  /**
   * Actual cash settlement date of the receipt.
   */
  date: DateWire;
}
/**
 * Per-instrument override of the deal-level exercise policies.
 */
export interface InstrumentExerciseOverride {
  /**
   * Call policy for this instrument; `None` keeps the deal-level policy.
   */
  call?: CallExercisePolicy | null;
  /**
   * Identifier of the bond or term loan the override applies to.
   */
  id: Id;
  /**
   * Put policy for this instrument; `None` keeps the deal-level policy.
   */
  put?: PutExercisePolicy | null;
}
/**
 * Revolving credit facility instrument.
 *
 * Models a credit facility with draws/repayments, interest payments on drawn
 * amounts, and fees (commitment, usage, facility, upfront). Supports both
 * deterministic schedules and stochastic utilization via Monte Carlo.
 *
 * See unit tests and `examples/` for usage.
 */
export interface RevolvingCredit {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Optional corporate ABL borrowing-base cap (`Schedule` or `Collateral`).
   *
   * When present, borrowing availability, draw checks, overadvance cure,
   * `available_capacity`, and stochastic utilization caps use
   * `effective_limit = min(commitment, borrowing_base)`. Contractual
   * commitment and facility fees continue accruing on `commitment`.
   */
  borrowing_base?: CorporateBorrowingBaseSpec | null;
  /**
   * Business-day convention applied to payment dates (interest, fees and
   * principal) and to the fixing-date roll. Accrual boundaries stay
   * unadjusted.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Holiday calendar identifier (for example `"usny"`) used to adjust
   * payment dates and count settlement days. `None` adjusts for weekends
   * only. Validation rejects an unknown identifier. Fixing dates use
   * `FloatingRateSpec::fixing_calendar_id`, or the index's own calendar.
   */
  calendar_id?: Id | null;
  /**
   * Opening commitment of the facility, in force from `issue_date`
   * until the first entry of `commitment_steps`.
   */
  commitment: Money;
  /**
   * Scheduled commitment changes (amortizing commitments, availability
   * expiries, accordions), each in force from its date until the next.
   * Dates must be strictly increasing, after `issue_date` and on or
   * before `maturity`; the drawn balance plus outstanding letters of
   * credit must never exceed the commitment in force. A step down pays its
   * `reduction_fee_bp` on the reduced amount. Empty by default.
   */
  commitment_steps?: CommitmentStep[];
  /**
   * Optional credit curve identifier for credit risk modeling.
   *
   * When provided, survival probabilities from the hazard curve are applied
   * to discount cashflows, adjusting for default risk.
   */
  credit_curve_id?: Id | null;
  /**
   * Day count convention for interest accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Draw and repayment schedule (deterministic or stochastic).
   */
  draw_repay_spec: DrawRepaySpec;
  /**
   * Opening funded drawn balance.
   *
   * In deterministic mode, `drawn` is the opening balance at `issue_date`
   * (or the seasoned snapshot at `as_of` when no historical events in
   * `(issue_date, as_of]` are present); historical events dated in
   * `(issue_date, as_of]` are replayed from `issue_date` to establish the
   * elapsed balance path in open coupon periods and the opening balance at
   * `as_of`. In stochastic mode, `drawn` is the funded balance at the
   * simulation anchor `max(issue_date, as_of)`.
   */
  drawn: Money;
  /**
   * Fee structure for the facility.
   */
  fees: RevolvingCreditFees;
  /**
   * Payment frequency for interest and fees.
   */
  frequency: Tenor;
  /**
   * Unique identifier for the facility.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Date when the facility becomes available.
   */
  issue_date: DateWire;
  /**
   * Letter-of-credit sub-facility. Outstanding letters of credit reduce
   * availability and the commitment-fee base, count as usage for fee
   * tiers, accrue the LC fee (the floating margin unless `fee_bp` is set)
   * plus the fronting fee, and are contingent exposure at default through
   * their own `leq`. `None` (the default) means no LC sublimit.
   */
  lc?: LetterOfCreditSpec | null;
  /**
   * Loan-equivalent exposure: the fraction of the undrawn commitment assumed
   * to be drawn at default (Basel credit conversion factor), as a decimal in
   * `[0, 1]`.
   *
   * Enters the default leg as additional exposure that the lender funds at
   * par and recovers at `recovery_rate`, so each unit of LEQ draw costs
   * `(1 − recovery_rate)` at default. Typical values are 0.3–0.75 depending
   * on rating and covenant protection. Defaults to `0.0` (no draw at
   * default), which reproduces the plain recovery leg.
   */
  leq?: number;
  /**
   * Dated margin changes, cumulative from their dates: a leverage or
   * ratings grid the analyst has forecast, a scheduled step-up or a
   * default-rate margin. `delta_bp` shifts the floating spread or the fixed
   * rate. Dates must be strictly increasing and strictly inside the
   * facility life. Empty by default.
   */
  margin_steps?: MarginStep[];
  /**
   * Date when the facility expires.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Effective-interest-rate reporting switch for the `oid_eir_rate` and
   * `effective_interest_adjustment` metrics. `None` (the default) excludes fees,
   * matching `Some(OidEirSpec::default())` where `integral_fees` is empty.
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy applied when a commitment step-down, borrowing-base contraction,
   * or LC issuance causes `drawn + lc_outstanding > effective_limit`.
   * Defaults to [`OveradvancePolicy::Error`].
   */
  overadvance_policy?: OveradvancePolicy;
  /**
   * Business days between an accrual end and its payment date, on
   * `calendar_id`. `0` (the default) pays on the adjusted accrual end.
   */
  payment_lag_days?: number;
  /**
   * Quote compounding of the discount margin and z-spread (pricing,
   * quote inversion and CS01), stated independently of `frequency`
   * (record CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Base rate specification (fixed or floating).
   */
  rate: RateSpec;
  /**
   * Recovery rate on default (used when credit_curve_id is present).
   *
   * Represents the fraction of exposure recovered in the event of default.
   * Typical values: 0.30-0.50 for senior secured facilities.
   * Callers must provide the value explicitly; zero recovery remains valid.
   */
  recovery_rate: number;
  /**
   * Independent term reset grid. Omit for one reset per payment period.
   */
  reset_frequency?: Tenor | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Dated fixed fees (amendment, waiver, extension, consent), each paid on
   * its date and emitted as a generic fee flow. Dates must lie after the
   * commitment date and on or before maturity. Empty by default.
   */
  scheduled_fees?: ScheduledFee[];
  /**
   * Business days from the valuation date to the settlement date used by
   * quote metrics (discount margin, yield, accrued interest). `0` (the
   * default) settles on the valuation date. The base present value is
   * always anchored at the valuation date.
   */
  settlement_days?: number;
  /**
   * Stub rule for schedule generation when dates don't align with frequency.
   *
   * Determines how to handle partial periods at the start or end of the schedule:
   * - `ShortFront`: Short stub at the beginning (most common for RCFs)
   * - `ShortBack`: Short stub at the end
   * - `LongFront`: Long stub at the beginning
   * - `LongBack`: Long stub at the end
   * - `None`: No stub allowed (dates must align exactly)
   *
   * Defaults to `ShortFront` for maximum flexibility with unaligned dates.
   */
  stub?: StubKind;
  /**
   * Optional term-out conversion turning the revolver into an amortizing
   * term loan on `conversion_date`.
   */
  term_out?: RevolverTermOutSpec | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count` (resolution O11, record
   * CORE-CONVENTIONS-017 #12). Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * A scheduled change of a facility's commitment.
 *
 * The commitment equals `amount` from `date` forward until the next step.
 * Steps down are amortizing commitments, availability expiries and voluntary
 * reductions; steps up are accordion exercises. Utilization is always drawn
 * balance over the commitment in force, so a stochastic revolving facility
 * books the implied principal change at the step.
 *
 * A delayed-draw term loan (`DdtlSpec::commitment_steps`) accepts only
 * non-increasing steps inside its availability window and no reduction fee
 * (`reduction_fee_bp` must be zero).
 */
export interface CommitmentStep {
  /**
   * Commitment in force from `date`, in the facility currency (zero ends
   * availability, as at a term-out). The drawn balance plus outstanding
   * letters of credit must not exceed it.
   */
  amount: Money;
  /**
   * Date the new commitment takes effect (strictly after the commitment
   * date, on or before maturity).
   */
  date: DateWire;
  /**
   * One-off reduction or cancellation fee, in basis points of the reduced
   * amount (not per annum), paid by the borrower on `date` when the
   * commitment steps down. Ignored on a step up. Defaults to zero.
   */
  reduction_fee_bp?: DecimalWire;
}
/**
 * A single draw or repayment event.
 */
export interface DrawRepayEvent {
  /**
   * Amount being drawn or repaid (absolute value).
   */
  amount: Money;
  /**
   * Date of the draw or repayment.
   */
  date: DateWire;
  /**
   * True if this is a draw, false if it's a repayment.
   */
  is_draw: boolean;
}
/**
 * Specification for stochastic utilization modeling.
 *
 * Defines the stochastic process for Monte Carlo pricing with uncertain
 * draw/repayment patterns. Credit risk is incorporated via hazard-rate
 * survival weighting (no explicit default events). The estimator count,
 * antithetic flag and seed label are pricing settings, read from
 * `instrument_pricing_overrides.model_config` (`mc_paths`, `mc_antithetic`,
 * `mc_seed_scenario`); see [`RevolvingCreditMcRun::resolve`].
 */
export interface StochasticUtilizationSpec {
  /**
   * Advanced Monte Carlo configuration (optional).
   *
   * When present, enables multi-factor modeling with credit spread
   * and interest rate dynamics, correlation, and default modeling.
   */
  mc_config?: McConfig | null;
  /**
   * Utilization process specification.
   */
  utilization_process: UtilizationProcess;
}
/**
 * Advanced Monte Carlo configuration for revolving credit facilities.
 *
 * Enables multi-factor modeling with credit risk, interest rate dynamics,
 * correlation between factors, and default modeling.
 */
export interface McConfig {
  /**
   * Correlation matrix (3x3) between [utilization, rate, credit].
   *
   * Must be symmetric, positive definite, with ones on diagonal.
   * If None, factors are assumed independent.
   *
   * @minItems 3
   * @maxItems 3
   */
  correlation_matrix?: [[number, number, number], [number, number, number], [number, number, number]] | null;
  /**
   * Credit spread process specification. Recovery on default is the
   * facility's `recovery_rate`; the hazard-to-spread mapping reads it there.
   */
  credit_spread_process: CreditSpreadProcessSpec;
  /**
   * Interest rate process specification (for floating rates).
   *
   * If absent, floating facilities use deterministic index forwards.
   */
  interest_rate_process?: InterestRateProcessSpec | null;
  /**
   * Optional utilization–credit correlation used when `correlation_matrix` is None.
   *
   * If provided, builds a 3×3 matrix with:
   *   [ [1, 0, rho], [0, 1, 0], [rho, 0, 1] ]
   * representing correlation between utilization and credit, with the rate
   * factor uncorrelated (kept fixed in 2‑factor mode).
   */
  util_credit_corr?: number | null;
}
/**
 * Fee structure for a revolving credit facility.
 *
 * Contains the various fees charged on the facility:
 * - Upfront: one-time fee at commitment
 * - Commitment: annual fee on undrawn amount (can be tiered by utilization)
 * - Usage: annual fee on drawn amount (can be tiered by utilization)
 * - Facility: annual fee on total commitment
 *
 * Flat fees can be represented as single-tier vectors.
 */
export interface RevolvingCreditFees {
  /**
   * Commitment fee tiers (utilization-based). Empty vector means no commitment fee.
   * Tiers should be sorted by threshold ascending.
   */
  commitment_fee_tiers?: FeeTier[];
  /**
   * Annual facility fee rate on total commitment (basis points).
   * Facility fee is not tiered (applies to total commitment regardless of utilization).
   */
  facility_fee_bp: number;
  /**
   * Dated fee changes, cumulative from their dates, each shifting every
   * tier of the corresponding fee in basis points per annum. Dates must be
   * strictly increasing and strictly inside the facility life. Empty by
   * default.
   */
  steps?: FeeStep[];
  /**
   * One-time upfront (arrangement or OID) fee paid by the borrower to the
   * lender on the commitment date, as an absolute amount or a fraction of
   * the opening commitment. Enters the present value only while the
   * commitment date lies after the valuation date, and the effective-rate
   * metrics always.
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Usage fee tiers (utilization-based). Empty vector means no usage fee.
   * Tiers should be sorted by threshold ascending.
   */
  usage_fee_tiers?: FeeTier[];
}
/**
 * Fee tier for utilization-based fee structures.
 *
 * The tier with the highest threshold not exceeding utilization applies, so
 * a higher utilization moves into a higher tier; below the lowest threshold
 * no tier applies. Tiers must be sorted by threshold (strictly ascending);
 * [`evaluate_fee_tiers`] rejects unordered tiers.
 */
export interface FeeTier {
  /**
   * Fee rate in basis points for this tier.
   */
  bp: DecimalWire;
  /**
   * Utilization threshold (0.0 to 1.0). Fee applies when utilization >= this threshold.
   */
  threshold: DecimalWire;
}
/**
 * A dated change of a revolving facility's running fees.
 *
 * Each delta shifts every tier of the corresponding fee, in basis points per
 * annum, from `date` forward. A leverage or ratings grid the analyst has
 * forecast is entered as one step per grid change.
 */
export interface FeeStep {
  /**
   * Change to the commitment fee on the undrawn commitment, in basis
   * points per annum. Defaults to `0.0`.
   */
  commitment_delta_bp?: number;
  /**
   * Date the deltas take effect (strictly inside the facility life).
   */
  date: DateWire;
  /**
   * Change to the facility fee on the total commitment, in basis points
   * per annum. Defaults to `0.0`.
   */
  facility_delta_bp?: number;
  /**
   * Change to the usage fee on the drawn balance, in basis points per
   * annum. Defaults to `0.0`.
   */
  usage_delta_bp?: number;
}
/**
 * Letter-of-credit sub-facility of a revolving credit facility.
 *
 * Outstanding letters of credit reduce availability and the commitment-fee
 * base, count as usage for fee tiers, accrue an LC fee plus a fronting fee,
 * and are contingent exposure at default. LC usage is deterministic in both
 * pricing modes; a stochastic utilization process is capped at
 * `1 − LC(t) / C(t)`.
 */
export interface LetterOfCreditSpec {
  /**
   * Future issuances and expiries, replayed on top of `outstanding`.
   */
  events?: LcEvent[];
  /**
   * LC fee on the outstanding face, in basis points per annum. `None`
   * accrues the facility's floating margin (the market convention for
   * standby letters of credit); a fixed-rate facility must supply it.
   */
  fee_bp?: number | null;
  /**
   * Fronting fee paid to the issuing bank on the outstanding face, in
   * basis points per annum. Defaults to `0.0`.
   */
  fronting_fee_bp?: number;
  /**
   * Fraction of the outstanding face assumed drawn at default (credit
   * conversion factor), as a decimal in `[0, 1]`; funded at par and
   * recovered at the facility recovery rate. Defaults to `0.0`.
   */
  leq?: number;
  /**
   * LC face outstanding at the simulation anchor, in the facility currency.
   */
  outstanding: Money;
  /**
   * Maximum LC face outstanding at any time, in the facility currency.
   */
  sublimit: Money;
}
/**
 * Issuance or expiry of a letter of credit under a facility's LC sublimit.
 */
export interface LcEvent {
  /**
   * Face amount issued or expiring, in the facility currency (positive).
   */
  amount: Money;
  /**
   * Date the letter of credit is issued or expires (strictly after the
   * simulation anchor, on or before maturity).
   */
  date: DateWire;
  /**
   * `true` for an issuance (LC outstanding rises), `false` for an expiry
   * or cancellation.
   */
  is_issue: boolean;
}
/**
 * Dated margin step (covenant penalty, scheduled change or pricing-grid move).
 *
 * Shifts the interest margin by `delta_bp` from `date` onward (effective-from
 * date). Steps are cumulative. A negative `delta_bp` steps the margin down (a
 * leverage-grid improvement); term loans accept only non-negative steps.
 */
export interface MarginStep {
  /**
   * Effective-from date of the margin change.
   */
  date: DateWire;
  /**
   * Change in margin, in basis points (`100` = 1%); negative steps down.
   */
  delta_bp: DecimalWire;
}
/**
 * Optional configuration for effective interest rate (EIR) amortization schedules.
 *
 * When enabled, EIR amortization schedules are computed for reporting using
 * the loan's full cashflow schedule (including OID effects) and only the fee
 * categories explicitly authorized in [`Self::integral_fees`].
 */
export interface OidEirSpec {
  /**
   * Explicit fee categories authorized as integral to the effective
   * interest rate (record VALUATIONS-OTHER-FIXED-INCOME-06 §7).
   *
   * Empty by default: no fee category enters EIR or discount amortization
   * unless explicitly elected.
   */
  integral_fees?: IntegralFeeKind[];
}
/**
 * A dated fixed fee under a facility: amendment, waiver, extension or
 * consent fees the borrower pays on a known date.
 */
export interface ScheduledFee {
  /**
   * Fee amount in the facility currency (non-negative).
   */
  amount: Money;
  /**
   * Payment date (strictly after the commitment date, on or before
   * maturity).
   */
  date: DateWire;
}
/**
 * Term-out conversion specification turning a revolving credit facility into
 * an amortizing term loan on [`conversion_date`](Self::conversion_date).
 *
 * On `conversion_date`:
 * - Revolving availability terminates (no further draws; undrawn commitment
 *   and facility fees cease).
 * - A one-off conversion fee (`term_out_fee_bp` × converted balance) is
 *   emitted if positive.
 * - `term_out_margin_step_bp` is added cumulatively to the coupon margin for
 *   the post-conversion amortizing leg.
 * - Remaining drawn balance amortizes from `conversion_date` to `maturity`
 *   under [`amortization`](Self::amortization) through `CashFlowBuilder`.
 */
export interface RevolverTermOutSpec {
  /**
   * Amortization schedule applied to the converted balance over
   * `[conversion_date, maturity]`.
   */
  amortization: AmortizationSpec;
  /**
   * Date the revolving period ends and the drawn balance converts to an
   * amortizing term loan (strictly inside `(issue_date, maturity)`).
   */
  conversion_date: DateWire;
  /**
   * One-off term-out conversion fee in basis points of the converted drawn
   * balance (non-negative; `50` = 0.50%). Defaults to zero.
   */
  term_out_fee_bp?: DecimalWire;
  /**
   * Cumulative margin step in basis points applied from `conversion_date`
   * onward (`100` = +1.00%). Defaults to zero.
   */
  term_out_margin_step_bp?: DecimalWire;
}
/**
 * Term loan instrument with covenant and DDTL support.
 *
 * Represents a fully-validated institutional term loan with support for:
 * - Fixed or floating interest rates
 * - Delayed-draw term loan (DDTL) features
 * - Payment-in-kind (PIK) interest
 * - Flexible amortization schedules
 * - Covenant-driven events (margin step-ups, cash sweeps, PIK toggles)
 * - Original issue discount (OID) handling
 * - Borrower call schedules
 *
 * # Construction
 *
 * Build with [`TermLoan::builder()`]; `build()` validates the complete
 * contract (dates, currencies, DDTL draws against the commitment in force,
 * covenant and call schedules):
 *
 * # Cashflow Generation
 *
 * Uses the [`CashflowProvider`](finstack_quant_cashflows::CashflowProvider) trait:
 * - `dated_cashflows()` returns signed canonical schedule flows (coupons, amortization, redemptions)
 * - `cashflow_schedule()` returns the signed canonical schedule with `CFKind` metadata
 *
 * # Pricing
 *
 * Implements [`Instrument::value()`](finstack_quant_valuations_core::instruments::Instrument::value)
 * using deterministic cashflow discounting. PIK interest is capitalized and excluded from PV.
 *
 * # Invariants
 *
 * - `issue < maturity`
 * - `notional_limit.currency() == currency`
 * - All monetary amounts are in the same currency
 * - Amortization does not exceed outstanding principal
 *
 * # Thread Safety
 *
 * This type is `Send + Sync` as all fields are thread-safe.
 */
export interface TermLoan {
  /**
   * Scheduled principal amortization (the shared cashflows
   * `AmortizationSpec`). All variants are supported; original-balance rules
   * (`LinearTo`, `PercentOfOriginalPerPeriod`, `WeightedSchedule`) and
   * `LinearBetween` / `LevelPayment` apply per funded draw.
   */
  amortization: AmortizationSpec;
  /**
   * Attributes for tagging and scenarios
   */
  attributes?: Attributes;
  /**
   * Business day convention
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Optional calendar id for adjustments
   */
  calendar_id?: Id | null;
  /**
   * Optional call schedule (borrower callability)
   */
  call_schedule?: LoanCallSchedule | null;
  /**
   * Coupon split type (Cash/PIK/Split)
   */
  coupon_type?: CouponType;
  /**
   * Optional covenant spec
   */
  covenants?: TermLoanCovenantEvents | null;
  /**
   * Optional credit curve identifier (explicit opt-in only; no fallback to `discount_curve_id`)
   */
  credit_curve_id?: Id | null;
  /**
   * Currency for all cashflows
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Optional DDTL parameters; None => plain term loan
   */
  ddtl?: DdtlSpec | null;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Payment frequency for coupons and fees. Simple term resets may be more
   * frequent, with their interest settling together on the payment date.
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue (effective) date
   */
  issue_date: DateWire;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Maximum commitment / notional limit
   */
  notional_limit: Money;
  /**
   * Optional EIR amortization settings for reporting schedules
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy controlling how unscheduled prepayments (cash sweeps, proceeds
   * sweeps, or external waterfall postings) reduce future scheduled
   * amortization installments. Defaults to
   * [`PrepaymentApplicationOrder::InverseOrder`].
   */
  prepayment_application_order?: PrepaymentApplicationOrder;
  /**
   * Quote compounding of the discount margin, z-spread and OAS (pricing,
   * quote inversion and CS01), stated independently of `frequency`.
   * Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Rate specification (fixed or floating)
   */
  rate: RateSpec;
  /**
   * Separate earning cadence for term coupons settling on each payment date.
   * Omit for one observation per payment period.
   */
  reset_frequency?: Tenor | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement days (T+n) used as the valuation/accrued anchor. Default is 2.
   *
   * Note: the LSTA target settlement for par/near-par secondary loan trades
   * is T+7 (with delayed compensation beyond T+7, and T+20 for distressed).
   * The T+2 default here is a pricing-anchor choice, not an LSTA
   * convention; set `settlement_days: 7` to anchor at the LSTA par-trade
   * target.
   */
  settlement_days?: number;
  /**
   * Stub rule
   */
  stub?: StubKind;
  /**
   * Upfront (arrangement or OID) fee paid on `issue_date`, as an amount or
   * a fraction of the commitment (the DDTL `commitment`, else
   * `notional_limit`).
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count`. Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * Complete call schedule for callable term loans.
 *
 * Aggregates all borrower call provisions, typically with step-down
 * premiums as the loan ages (e.g., 103% in year 1, 102% in year 2, par thereafter).
 */
export interface LoanCallSchedule {
  /**
   * Ordered call provisions (typically sorted by date with descending premiums)
   */
  calls: LoanCall[];
}
/**
 * Borrower call option on term loan.
 *
 * Represents the borrower's right to prepay the loan at a specified
 * redemption price (typically at premium to par for early calls,
 * approaching par near maturity).
 *
 * # Call Types
 *
 * The `call_type` field determines how the call is exercised:
 * - `Hard`: Standard call at `price_pct_of_par` on or after `date`
 * - `Soft`: Premium call during protection period
 * - `MakeWhole`: PV-based redemption at the reference curve plus spread
 *
 * For `MakeWhole` calls, `price_pct_of_par` serves as the minimum
 * (floor) redemption price. The actual price is the greater of
 * `price_pct_of_par` and the make-whole amount.
 */
export interface LoanCall {
  /**
   * Type of call provision. Defaults to `Hard` when unspecified.
   */
  call_type?: LoanCallType;
  /**
   * Call date (earliest prepayment date for this call provision)
   */
  date: DateWire;
  /**
   * Redemption price as percentage of par (e.g., 102.0 = 102% of par).
   * For make-whole calls, this is the minimum (floor) price.
   */
  price_pct_of_par: number;
}
/**
 * Covenant-driven events for term loans.
 *
 * Aggregates all covenant-triggered or scheduled events that modify
 * loan terms, including margin increases, PIK toggles, cash sweeps,
 * and draw restrictions.
 */
export interface TermLoanCovenantEvents {
  /**
   * Cash sweep (mandatory prepayment) schedule
   */
  cash_sweeps: CashSweepEvent[];
  /**
   * Dates on which draws are prohibited (covenant breach or scheduled)
   */
  draw_stop_dates: DateWire[];
  /**
   * Margin steps, each a non-negative cumulative bp change effective on an
   * original coupon period start date (off-grid dates are rejected per Rec 07 §5).
   */
  margin_steps: MarginStep[];
  /**
   * PIK toggle schedule
   */
  pik_toggles: PikToggle[];
  /**
   * Dated extraordinary proceeds events evaluated against `proceeds_rules`
   * to emit mandatory `CFKind::PrePayment` sweeps.
   */
  proceeds_events?: ProceedsEvent[];
  /**
   * Event-driven mandatory prepayment rules keyed by proceeds source
   * (asset sales, debt/equity issuances, insurance/condemnation recoveries,
   * extraordinary receipts). Each `ProceedsSource` may appear at most once.
   */
  proceeds_rules?: ProceedsSweepRule[];
}
/**
 * Cash sweep event (mandatory prepayment from excess cash flow).
 *
 * Represents scheduled or covenant-triggered prepayment from borrower's
 * excess cash flow, reducing outstanding principal.
 */
export interface CashSweepEvent {
  /**
   * Amount of mandatory prepayment
   */
  amount: Money;
  /**
   * Date of cash sweep prepayment
   */
  date: DateWire;
}
/**
 * Payment-in-kind (PIK) toggle event.
 *
 * When enabled, whole coupons are capitalized instead of paid in cash, from the
 * first interest period starting on or after the date.
 */
export interface PikToggle {
  /**
   * Date from which the change is effective. A date inside an interest period
   * applies from the start of the next one.
   */
  date: DateWire;
  /**
   * True to enable PIK, false to disable
   */
  enable_pik: boolean;
}
/**
 * Dated realization of extraordinary proceeds subject to a
 * [`ProceedsSweepRule`] on a standalone [`TermLoan`](crate::term_loan::TermLoan).
 */
export interface ProceedsEvent {
  /**
   * Economic date on which net cash proceeds were received.
   */
  date: DateWire;
  /**
   * Net cash proceeds received after expenses and taxes, in the loan
   * currency (non-negative).
   */
  net_proceeds: Money;
  /**
   * Optional portion reinvested within the rule's reinvestment window, in
   * the loan currency (`0 <= reinvested_amount <= net_proceeds`).
   */
  reinvested_amount?: Money | null;
  /**
   * Proceeds source category matching a configured [`ProceedsSweepRule`].
   */
  source: ProceedsSource;
}
/**
 * Contractual rule sizing and timing an event-driven mandatory prepayment
 * sweep from extraordinary cash proceeds (asset sales, debt/equity issuance,
 * insurance/condemnation recoveries, extraordinary receipts).
 *
 * Eligible net proceeds are `(net_proceeds - reinvested_amount).max(0)`.
 * When `de_minimis_threshold` is configured, only the net excess strictly
 * above the basket is swept:
 * `sweep = (eligible - threshold).max(0) * sweep_fraction`.
 */
export interface ProceedsSweepRule {
  /**
   * Optional prepayment application order override (`InverseOrder`,
   * `ProRata`, or `ForwardOrder`) for this source; `None` inherits the
   * loan's `prepayment_application_order`.
   */
  application_order?: PrepaymentApplicationOrder | null;
  /**
   * Optional de-minimis threshold basket in the facility or waterfall
   * currency; only eligible proceeds strictly exceeding this threshold are
   * swept.
   */
  de_minimis_threshold?: Money | null;
  /**
   * Optional reinvestment window in calendar days. When set, un-reinvested
   * proceeds sweep on `event_date + reinvestment_window_days` (capped at
   * effective maturity on a standalone loan).
   */
  reinvestment_window_days?: number | null;
  /**
   * Triggering proceeds source category (unique per rule list).
   */
  source: ProceedsSource;
  /**
   * Fraction of eligible excess net proceeds swept to mandatory prepayment,
   * as a decimal in `[0, 1]` (for example `1.0` for 100%).
   */
  sweep_fraction: number;
}
/**
 * Delayed-draw term loan (DDTL) specification.
 *
 * Models a term loan with commitment period during which borrower may draw
 * down funds, subject to availability dates, step-downs, and fees.
 *
 * # Industry Practice
 *
 * DDTLs are common in:
 * - **Construction financing**: Funds released as construction milestones are met
 * - **Acquisition financing**: Delayed funding for earn-outs or contingent payments
 * - **Working capital facilities**: Drawn as needed within commitment period
 *
 * Typical features:
 * - Commitment period: 6-24 months
 * - Commitment fees: 25-50 bp on undrawn amounts
 * - Usage fees: 0-25 bp on drawn amounts
 * - Step-downs: Commitment reduces at milestones (e.g., construction completion)
 *
 * # Fee Conventions
 *
 * - **Commitment fee**: Paid on undrawn commitment (compensates lender for availability)
 * - **Usage fee**: Paid on drawn amounts (additive to interest margin)
 * - **OID**: May be withheld at each draw or tracked separately
 */
export interface DdtlSpec {
  /**
   * Last date draws are permitted (commitment expiry)
   */
  availability_end: DateWire;
  /**
   * First date draws are permitted
   */
  availability_start: DateWire;
  /**
   * Total commitment available for draws, in the loan currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (non-negative; `50` = 0.50%).
   */
  commitment_fee_bp: DecimalWire;
  /**
   * Commitment steps, each effective from its date: strictly increasing
   * dates inside the availability window, non-increasing `amount`s in the
   * loan currency, and a zero `reduction_fee_bp` (term loans carry no
   * reduction fee).
   */
  commitment_steps: CommitmentStep[];
  /**
   * Scheduled or actual draw events
   */
  draws: DrawEvent[];
  /**
   * Basis for commitment fee calculation
   */
  fee_base: CommitmentFeeBase;
  /**
   * Original issue discount policy, if applicable
   */
  oid_policy?: OidPolicy | null;
  /**
   * Usage fee on drawn amounts, in basis points per annum (non-negative;
   * `25` = 0.25%).
   */
  usage_fee_bp: DecimalWire;
}
/**
 * A scheduled draw `{date, amount}` on a committed facility.
 *
 * A delayed-draw term loan funds on `date` (inside its availability
 * window); an asset-backed facility funds on the first payment date on or
 * after `date`.
 */
export interface DrawEvent {
  /**
   * Amount drawn from the available commitment, in the facility currency
   * (positive).
   */
  amount: Money;
  /**
   * Date of the draw.
   */
  date: DateWire;
}
/**
 * Ordered factors for one explicitly selected methodology.
 */
export interface RatingFactorTable {
  methodology: string;
  rows: RatingFactorRow[];
  snapshot: CalibrationSnapshot;
  units: string;
}
/**
 * One supplied source-to-canonical mapping and dimensionless factor.
 */
export interface RatingFactorRow {
  /**
   * Finite nonnegative factor, in the selected methodology's units.
   */
  factor: number;
  /**
   * Rated, non-default grade.
   */
  rating: CreditRating;
  /**
   * Source symbol mapped explicitly to the canonical rating.
   */
  source_symbol: string;
}
/**
 * Caller-selected immutable calibration identity and intended use.
 */
export interface CalibrationSnapshot {
  /**
   * Population, purpose and restrictions on use.
   */
  applicability: string;
  /**
   * Effective date of this version.
   */
  effective_date: DateWire;
  /**
   * Scale or table identifier, trimmed and normalized to ASCII lowercase on admission.
   */
  id: string;
  /**
   * Citation or provenance of the supplied data.
   */
  source: string;
  /**
   * Explicit source revision.
   */
  version: string;
}
/**
 * Deal-level reinvestment period and rules.
 *
 * While the period is active (`is_active` and the payment date is on or
 * before `end_date`), principal proceeds are recycled into collateral
 * instead of repaying the notes. Every note is held flat except those listed
 * in `amortizing_tranches`, which are paid down first; only the principal
 * left after their paydown is reinvested.
 */
export interface ReinvestmentPeriod {
  /**
   * Notes paid down from principal proceeds during the period, in the
   * principal waterfall's order; every other note is held flat. Must name
   * non-equity tranches of the deal.
   */
  amortizing_tranches?: string[];
  /**
   * Terms of the replacement collateral. `None` clones the surviving pool
   * pro rata; `Some` books each period's purchases as a synthetic
   * `REINVEST-{n}` first-lien row with these terms.
   */
  assumptions?: ReinvestmentAssumptions | null;
  /**
   * Eligibility criteria for purchases.
   */
  criteria: ReinvestmentCriteria;
  /**
   * Inclusive end date of the reinvestment period.
   */
  end: DateWire;
  /**
   * Whether reinvestment is currently active.
   */
  is_active: boolean;
}
/**
 * Terms of the collateral bought with reinvested principal.
 *
 * Each purchase creates a bullet first-lien row maturing `maturity_months`
 * after the purchase date, accruing ACT/360 at `forward_curve_id` plus `spread_bp`
 * (or at `spread_bp` as a fixed coupon when no index is given), bought at
 * `price_pct` percent of par. A discount price builds par.
 */
export interface ReinvestmentAssumptions {
  /**
   * Minimum all-in annual coupon in basis points (a floor on the resolved
   * index plus spread, 100 = 1%), if any.
   */
  all_in_floor_bp?: number | null;
  /**
   * Accrual day-count convention of replacement collateral rows (Record 10
   * item 2). Defaults to `DayCount::Act360` when omitted on the wire.
   */
  day_count?: DayCount;
  /**
   * Floating-rate index id (a forward curve in the market context), or
   * `None` for a fixed coupon.
   */
  forward_curve_id?: string | null;
  /**
   * Months from the purchase date to the bullet maturity.
   */
  maturity_months: number;
  /**
   * Purchase price as percent of par (`99.0` buys `100/99` of par per unit
   * of cash); must not exceed `ReinvestmentCriteria::max_price_pct`.
   */
  price_pct: number;
  /**
   * Business-day fixing lag of the purchased rows (see
   * `PoolAsset::reset_lag_days`); required when `forward_curve_id` is set.
   */
  reset_lag_days?: number | null;
  /**
   * Spread over the index in basis points (the whole coupon in basis
   * points when `forward_curve_id` is `None`).
   */
  spread_bp: number;
}
/**
 * Criteria for reinvestment during revolving period
 */
export interface ReinvestmentCriteria {
  /**
   * Maximum purchase price in percent of par (`100.0` = par).
   */
  max_price_pct: number;
  /**
   * Minimum annual decimal current yield: replacement coupon divided by
   * purchase-price fraction. Surviving assets below it are skipped when
   * the pool is replicated pro rata; a synthetic purchase below it is not
   * made.
   */
  min_yield: number;
}
/**
 * Representative line for aggregated pool modeling
 */
export interface RepLine {
  /**
   * Amortization schedule length in months from origination (see
   * `PoolAsset::amortization_term_months`); with `seasoning_months` the
   * line amortizes over `term − seasoning`.
   */
  amortization_term_months?: number | null;
  /**
   * Contractual asset classification; determines level-pay amortization.
   */
  asset_type: AssetType;
  /**
   * Aggregated balance
   */
  balance: Money;
  /**
   * Optional CDR override for this line
   */
  cdr?: number | null;
  /**
   * Contractual periodic payment for level-pay lines (see
   * `PoolAsset::contractual_payment`).
   */
  contractual_payment?: Money | null;
  /**
   * Optional CPR override for this line
   */
  cpr?: number | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Rates forward-curve identifier (if floating)
   */
  forward_curve_id?: string | null;
  /**
   * Unique identifier for the rep line
   */
  id: string;
  /**
   * Floor on the floating index in basis points (100 = 1%), applied before
   * `spread_bp`; `None` for no floor.
   */
  index_floor_bp?: number | null;
  /**
   * Interest-only months from origination (see `PoolAsset::io_months`).
   */
  io_months?: number | null;
  /**
   * Weighted average maturity date
   */
  maturity: DateWire;
  /**
   * Weighted average coupon
   */
  rate: number;
  /**
   * Optional recovery rate override
   */
  recovery_rate?: number | null;
  /**
   * Business-day fixing lag before each coupon period start (see
   * `PoolAsset::reset_lag_days`); required when `forward_curve_id` is set.
   */
  reset_lag_days?: number | null;
  /**
   * Weighted average seasoning in months
   */
  seasoning_months: number;
  /**
   * Weighted average spread (for floating rate)
   */
  spread_bp?: number | null;
}
/**
 * Roll-rate delinquency model with optional servicer advancing and loan
 * modification.
 *
 * `roll_rates[b]` and `cure_rates[b]` are monthly transition probabilities
 * for the balance in bucket `b` (bucket 0 = 30 days past due). The balance
 * that neither rolls nor cures stays in its bucket. The roll out of the last
 * bucket is the charge-off, so a 30/60/90 model with charge-off at 120 days
 * has three entries.
 */
export interface DelinquencyModel {
  /**
   * Servicer advancing of the interest and scheduled principal that
   * delinquent balances miss. Defaults to no advancing.
   */
  advancing?: AdvancingPolicy;
  /**
   * Monthly probability, per bucket, that the bucket's balance returns to
   * current. Decimals in `[0, 1]`, same length as `roll_rates`, with
   * `roll + cure ≤ 1` for every bucket.
   */
  cure_rates: number[];
  /**
   * Explicit monthly probability that a current loan enters the first
   * delinquency bucket, separate from the deal's default model (Record 04
   * item 1). When `None`, the conditional monthly default rate drives
   * bucket entry.
   */
  entry_rate?: number | null;
  /**
   * Loan modification program applied to delinquent balances every
   * month; `None` for no modifications.
   */
  modification?: ModificationSpec | null;
  /**
   * Monthly probability, per bucket, that the bucket's balance rolls to
   * the next bucket; the last entry rolls to charge-off. Decimals in
   * `[0, 1]`; the length is the number of buckets.
   */
  roll_rates: number[];
}
/**
 * Loan modification program: every month a share of each delinquency
 * bucket is modified back to current with a lower coupon and, for
 * level-pay collateral, a recast payment over an extended term.
 *
 * On a rep line the modified share blends into the line's coupon and level
 * payment; the line's maturity is unchanged, so principal the extended term
 * pushes past it is paid as a balloon on that date.
 */
export interface ModificationSpec {
  /**
   * Coupon reduction granted to modified balances, in basis points.
   */
  rate_reduction_bp: number;
  /**
   * Share of each bucket's balance modified per month, as a decimal in
   * `[0, 1]`.
   */
  share_of_delinquent: number;
  /**
   * Term extension granted to modified level-pay balances, in months.
   */
  term_extension_months: number;
}
/**
 * Fee structure for structured credit deals
 */
export interface DealFees {
  /**
   * Manager incentive fee paid from the residual once equity has earned
   * its hurdle IRR; `None` for deals without one.
   */
  incentive_fee?: IncentiveFeeSpec | null;
  /**
   * Special servicer liquidation fee as a percent of the liquidation
   * proceeds of defaulted loans (`1.0` = 1%), taken before the recovery
   * reaches the waterfall; `None` for no liquidation fee.
   */
  liquidation_fee_pct?: number | null;
  /**
   * Master servicer fee (for CMBS/RMBS, basis points)
   */
  master_servicer_fee_bp?: number | null;
  /**
   * Senior management fee (basis points per annum on collateral)
   */
  senior_mgmt_fee_bp: number;
  /**
   * Servicing fee (basis points per annum)
   */
  servicing_fee_bp: number;
  /**
   * Special servicer fee (for CMBS, basis points per annum on the
   * specially serviced balance: loans flagged at closing plus every loan
   * that has since defaulted or taken a balloon loss).
   */
  special_servicer_fee_bp?: number | null;
  /**
   * Subordinated management fee (basis points per annum), paid after every
   * note coupon.
   */
  subordinated_mgmt_fee_bp: number;
  /**
   * Fixed trustee fee per annum; the waterfall divides it by the payment
   * periods per year.
   */
  trustee_fee: Money;
  /**
   * Special servicer workout fee as a percent of the principal and
   * interest collected on specially serviced loans (`1.0` = 1%), taken
   * off the top of those collections; `None` for no workout fee.
   */
  workout_fee_pct?: number | null;
}
/**
 * Manager incentive fee: once the equity IRR to date (invested capital at
 * closing against every distribution to date, including the residual on the
 * current payment date) reaches `hurdle_irr`, the manager takes `share`
 * of the residual interest proceeds ahead of equity.
 */
export interface IncentiveFeeSpec {
  /**
   * Equity IRR hurdle as an annual decimal (`0.12` = 12%).
   */
  hurdle_irr: number;
  /**
   * Share of the residual paid to the manager once the hurdle is met, as
   * a decimal fraction in `[0, 1]`.
   */
  share: number;
}
/**
 * Normal-factor quadrature controls for a monthly default or prepayment expectation.
 */
export interface MonthlyControls {
  /**
   * Positive symmetric limit in standard deviations.
   */
  cutoff: number;
  /**
   * Maximum adaptive bisection depth per interval.
   */
  max_depth: number;
  /**
   * Total callback cap across all intervals.
   */
  max_evaluations: number;
  /**
   * Gauss–Legendre nodes per panel, one of 2, 4, 8 or 16.
   */
  order: number;
  /**
   * Maximum omitted two-sided probability in (0,1).
   */
  tail_budget: number;
  /**
   * Positive absolute error-estimator budget in monthly probability units.
   */
  tolerance: number;
}
/**
 * Term-out after revolving: collateral principal repays the facility
 * sequentially for `months` after the (possibly accelerated) revolving end,
 * and whatever collateral is left is then liquidated at the facility's
 * `liquidation_price_pct` to repay the balance (the residual takes the
 * rest).
 */
export interface TermOutSpec {
  /**
   * Months from the revolving end to the facility's final repayment date.
   */
  months: number;
}
/**
 * Filters on instrument metadata.
 *
 * All configured conditions are combined with logical AND.
 */
export interface AttributeFilter {
  /**
   * Metadata key/value pairs that must all match exactly.
   */
  meta?: [string, string][];
  /**
   * Tags that must all be present on the instrument.
   */
  tags?: string[];
}
/**
 * Attribution metadata.
 *
 * Records methodology, dates, repricing count, and residual statistics.
 */
export interface AttributionMeta {
  /**
   * Corresponding registry evidence for the closing instrument valuation.
   */
  closing_provenance?: ValuationProvenance | null;
  /**
   * Execution policy the attribution ran under (workspace
   * policy-visibility invariant: results stamp the parallel flag).
   * `None` for methods without a policy knob (metrics-based).
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * Whether Parallel evaluated all active factor pairs, even when none
   * produced a material interaction. Absent for other methodologies.
   */
  full_cross_attribution?: boolean | null;
  /**
   * FX policy metadata (if FX conversions were applied).
   */
  fx_policy?: FxPolicyMeta | null;
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Attribution method used.
   */
  method: AttributionMethod;
  /**
   * Diagnostic notes and warnings.
   */
  notes: string[];
  /**
   * Number of top-level valuation calls, including attempted carry-helper
   * metric, flat-yield and funding valuations. Internal risk-metric bump
   * valuations are not counted separately.
   */
  num_repricings: number;
  /**
   * Registry model, requested date, declared dependencies and bump policy
   * for the opening valuation. Required on a single-instrument scenario.
   */
  opening_provenance?: ValuationProvenance | null;
  /**
   * Residual as a percentage of total P&L (`25.0` = 25%). `None` when
   * total P&L is exactly zero, so the
   * share is undefined (the absolute residual still applies), or when the
   * residual could not be computed.
   */
  residual_pct?: number | null;
  /**
   * Requested presentation controls. These do not certify applied rounding.
   */
  rounding: RoundingContext;
  /**
   * Start date (T₀).
   */
  t0: DateWire;
  /**
   * End date (T₁).
   */
  t1: DateWire;
  /**
   * Absolute tolerance for residual validation, in the currency of
   * `total_pnl`; finite and non-negative.
   */
  tolerance_abs: number;
  /**
   * Relative tolerance for residual validation in **percent** of
   * `|total_pnl|` (`0.1` means 0.1%); finite and non-negative.
   */
  tolerance_pct: number;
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
   * Active market bindings resolved from the valuation market snapshot and
   * instrument overrides, kept distinct from declared `market_dependencies`.
   */
  active_bindings?: ActiveMarketBinding[];
  /**
   * Name of the effective-date rule applied by
   * [`crate::instruments::Instrument::resolve_pricing_as_of`]
   * (for example `"requested_as_of"` or `"instrument_valuation_date"`).
   */
  effective_as_of_rule?: string | null;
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
  /**
   * Unshocked model present value in the reporting currency before any
   * scenario price shock was applied.
   */
  unshocked_value?: Money | null;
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
   * Credit-spread bump in basis points (1.0 = 1bp).
   */
  credit_spread_bump_bp: number;
  /**
   * Effective CS01 key-rate bucket grid in years.
   */
  cs01_buckets_years?: number[] | null;
  /**
   * Effective DV01 key-rate bucket grid in years.
   */
  dv01_buckets_years?: number[] | null;
  /**
   * Effective horizon period (e.g. `"1D"`) in force for theta/carry/breakeven.
   */
  horizon_period?: string | null;
  /**
   * Named risk profile in force (`"standard"` when default controls apply,
   * `"custom"` when overridden by config or metric pricing overrides).
   */
  profile?: string | null;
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
 * Metadata describing the policy applied by the provider.
 *
 * Attach [`FxPolicyMeta`] to valuation results so auditors can understand how
 * FX conversions were sourced.
 */
export interface FxPolicyMeta {
  /**
   * Free-form provenance or audit notes supplied by the provider.
   */
  notes: string;
  /**
   * Strategy the provider actually applied or was instructed to apply.
   */
  strategy: FxConversionPolicy;
  /**
   * Optional target currency stamped onto the resulting valuation.
   */
  target_currency?: Currency | null;
}
/**
 * Configuration for Taylor-based P&L attribution.
 */
export interface TaylorAttributionConfig {
  /**
   * Credit spread bump size for CS01 computation (basis points).
   */
  credit_spread_bump_bp?: number;
  /**
   * Include second-order (gamma/convexity) terms.
   */
  include_gamma?: boolean;
  /**
   * Rate bump size for DV01 computation (basis points).
   */
  rate_bump_bp?: number;
  /**
   * Vol bump size for vega, in the unit the surface is quoted in: `0.01` is
   * one Black vol point and `0.0001` is one normal basis point. It must be
   * below the lowest quote on the surface. When absent, a Black surface is
   * bumped by one vol point and a normal surface by one basis point, or by
   * half the lowest quote if that is smaller.
   */
  vol_bump?: number | null;
}
/**
 * One contractual fixing, with a common payment date for earned coupon
 * and called principal. Observation-only rows omit the date.
 */
export interface AutocallRow {
  /**
   * Inclusive decimal call threshold as a ratio of the strike-set level.
   * Use 0.7 for 70%. None disables calling.
   */
  call?: number | null;
  /**
   * Inclusive decimal coupon threshold ratio and signed fraction of principal.
   * None leaves the memory balance untouched until call or maturity.
   *
   * @minItems 2
   * @maxItems 2
   */
  coupon?: [number, number] | null;
  /**
   * Evidence for the earned coupon when payment is due.
   */
  coupon_status?: PaymentDisposition | null;
  /**
   * Discrete fixing date. Also used for downside monitoring.
   */
  date: DateWire;
  /**
   * Contractual payment date, from fixing through maturity, inclusive.
   */
  payment_date?: DateWire | null;
}
/**
 * Autocallable structured product instrument.
 */
export interface Autocallable {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Day count convention for interest calculations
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
   * Redemption rule if the note is never called. Trigger ratios use
   * the exact shortest decimal spelling of the supplied numeric term.
   */
  final_payoff_type: FinalPayoffType;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Initial (strike-set) underlying level S_0 used as the reference for
   * barrier and payoff ratios.
   *
   * Required after inception, including before the first observation.
   */
  initial_level?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Memory ("Phoenix") coupon feature.
   *
   * When enabled, a coupon whose coupon barrier is missed accrues until a
   * later observation meets its coupon barrier. The current and all accrued
   * coupons are then paid on that observation's payment date. Coupon
   * eligibility remains independent of autocall eligibility.
   */
  memory_coupons: boolean;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Notional amount
   */
  notional: Money;
  /**
   * Strictly increasing discrete observation rows, including the final fixing.
   */
  observations: AutocallRow[];
  /**
   * Observed underlying fixings for seasoned trades (date, level pairs).
   *
   * For a mid-life autocallable, every observation date on or before the
   * valuation date must have a matching fixing here; pricing errors
   * otherwise. Past fixings are evaluated deterministically (autocall,
   * missed memory coupons, discrete knock-in monitoring) and only the
   * remaining future observation dates are simulated.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Disposition of the called or maturity principal once payment is due.
   */
  principal_status?: PaymentDisposition | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier for underlying asset
   */
  spot_id: Id;
  /**
   * Inception date, strictly before every observation. On this date
   * only, an omitted initial level selects the current spot.
   */
  strike_setting_date?: DateWire | null;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID for option pricing
   */
  vol_surface_id: Id;
}
/**
 * Barrier option with a total trade rebate and explicit contractual monitoring.
 * Continuous monitoring uses closed-form pricing by default. Discrete monitoring
 * observes only the supplied dates and uses Monte Carlo by default.
 */
export interface BarrierOption {
  /**
   * Dated evidence for nonzero at-hit cash earned by an observed hit.
   */
  at_hit_payment?: AtHitPayment | null;
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Barrier level: the absolute underlying price that triggers the
   * knock-in/out, in the same quote units as `strike`.
   */
  barrier: number;
  /**
   * Barrier type (up/down, in/out)
   */
  barrier_type: BarrierType;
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
   * Option expiry (determination) date
   */
  expiry: DateWire;
  /**
   * Terminal underlying fixing observed at expiry, in the same quote units
   * as `strike`.
   *
   * Required when valuing after expiry so the realized intrinsic value is
   * invariant to later market spot updates. At expiry, the current market
   * spot is used when this field is absent.
   */
  expiry_fixing?: number | null;
  /**
   * Financing carry policy for constant-coefficient analytical and PDE pricing
   * (defaults to `exact_constant`, requiring explicit `terminal_matched_proxy` on non-flat curves).
   */
  flat_carry_policy?: FlatCarryPolicy;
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
   * Contractual monitoring: continuous or an explicit, strictly increasing
   * set of observation dates no later than expiry. Discrete pricing does not
   * interpolate hits between those dates.
   */
  monitoring: Monitoring;
  /**
   * First eligible continuous observation date. An absent date requires
   * prior state evidence. Discrete eligibility follows the schedule.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Processed breach history. A prior hit does not establish payment.
   */
  observed_barrier_breached?: boolean | null;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Optional contractual cash payment date for earned intrinsic and deferred (`at_expiry`) rebates
   * (must be on or after `expiry`; defaults to `expiry`).
   */
  payment_date?: DateWire | null;
  /**
   * Settlement disposition for deferred (`at_expiry`) intrinsic or rebate claims.
   * Required on and after the contractual payment date.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Explicit caller-supplied PDE mesh, truncation, and work controls required when pricing
   * with `ModelKey::PdeCrankNicolson1D` via the registry.
   */
  pde_config?: BarrierPdeConfig | null;
  /**
   * Holder position direction (`long` receives option/rebate cash; `short` pays it).
   */
  position: Position;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Total contractual trade rebate in the payoff currency, independent of
   * notional. Knock-outs pay on a hit according to `rebate_timing`;
   * knock-ins pay at expiry only if no hit occurred.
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
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price
   */
  strike: number;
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
 * Explicit caller-supplied mesh, truncation, and work-limit controls for 1D log-spot
 * barrier PDE pricing (`VALUATIONS-FX-AND-EXOTICS-ASSET-BARRIER` #5).
 */
export interface BarrierPdeConfig {
  /**
   * Sinh grid concentration intensity around the strike or barrier (`> 0`).
   */
  grid_concentration: number;
  /**
   * Hard upper bound on grid-point × time-step updates (`nodes * total_steps`) per solve (`> 0`).
   */
  max_grid_work: number;
  /**
   * Minimum half-width in log-spot units for the truncation boundary (`> 0`).
   */
  min_truncation_half_width: number;
  /**
   * Minimum number of spatial log-spot nodes (must be `>= 5`).
   */
  space_points: number;
  /**
   * Number of base time steps across `[0, maturity]` (must be `>= 4`).
   */
  time_steps: number;
  /**
   * Number of diffusion standard deviations (`σ√T`) sizing the remote spatial boundary (`> 0`).
   */
  truncation_std_devs: number;
}
/**
 * Basis swap instrument that exchanges two floating rate payments with different tenors.
 *
 * A basis swap allows parties to exchange floating rate payments based on different
 * reference rates (e.g., 3M SOFR vs 6M SOFR) plus an optional spread on one leg.
 * The primary leg typically receives the spread, while the reference leg pays flat.
 *
 * Each leg owns its own dates, discount curve, calendar, and stub conventions,
 * following the IRS leg-centric pattern.
 *
 * # Cross-Currency (XCCY) Basis Swaps
 *
 * **Important**: This implementation supports **single-currency** basis swaps only.
 * For cross-currency basis swaps, use `XccySwap` instead.
 */
export interface BasisSwap {
  /**
   * Allow both legs to reference the same forward curve.
   *
   * When `false` (default), having identical forward curves on both legs produces
   * a validation error, as this is almost always a configuration mistake (NPV would
   * equal spread × annuity by construction). Set to `true` only for testing or
   * deliberate same-index spread trades.
   */
  allow_same_curve?: boolean;
  /**
   * Attributes for instrument selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Unique identifier for this instrument.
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
   * Notional amount for both legs.
   */
  notional: Money;
  /**
   * Primary leg that typically receives the spread.
   */
  primary_leg: FloatLegSpec;
  /**
   * Reference leg that typically pays flat.
   */
  reference_leg: FloatLegSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
}
/**
 * Specification for floating rate legs in interest rate swaps.
 */
export interface FloatLegSpec {
  /**
   * Adjustment for payments and for term fixings after the reset lag.
   * A fixing uses the joint fixing and publication calendar.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Optional calendar for business day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Compounding method for floating coupons.
   */
  compounding?: FloatingLegCompounding;
  /**
   * Coupon accrual basis. For a custom term index this also defines
   * the quote basis over the leg's own dates. Registered indices retain
   * their published deposit conventions.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * End date of the floating leg.
   */
  end: DateWire;
  /**
   * End-of-month roll convention (default: false).
   */
  end_of_month?: boolean;
  /**
   * Optional calendar for rate fixing (reset lag).
   */
  fixing_calendar_id?: Id | null;
  /**
   * Forward curve identifier for rate projections.
   */
  forward_curve_id: Id;
  /**
   * Payment frequency.
   */
  frequency: Tenor;
  /**
   * Contractual observed index identifying historical rate publications.
   */
  index_id: Id;
  /**
   * Payment lag in business days after period end (default: 0).
   */
  payment_lag_days?: number;
  /**
   * Reset lag in business days for floating rate fixing (default: 0).
   */
  reset_lag_days?: number;
  /**
   * Spread in basis points added to the forward rate.
   */
  spread_bp: DecimalWire;
  /**
   * Start date of the floating leg.
   */
  start: DateWire;
  /**
   * Stub period handling rule.
   */
  stub?: StubKind;
}
/**
 * Simplified basket instrument focused on pricing essentials.
 *
 * This basket represents a collection of financial instruments or market data references
 * that can be valued as a portfolio. It focuses purely on pricing functionality without
 * ETF-specific operational features like creation/redemption mechanics.
 */
export interface Basket {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Basket constituents (the actual holdings)
   */
  constituents: BasketConstituent[];
  /**
   * Explicit accrued expense election at the valuation cut.
   */
  expense: BasketExpense;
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
   * Pricing configuration
   */
  pricing_config: BasketPricingConfig;
  /**
   * Reporting currency of the basket: NAV and PV are stated in it and every
   * constituent in another currency is FX-converted into it.
   */
  reporting_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Position size as an explicit dimensionless count of basket units.
   *
   * PV is `NAV per basket unit × unit_count` in `reporting_currency`.
   */
  unit_count: number;
}
/**
 * Individual constituent in a basket
 */
export interface BasketConstituent {
  /**
   * Unique identifier for the constituent
   */
  id: string;
  /**
   * Reference to the underlying asset
   */
  reference: ConstituentReference;
  /**
   * Mutually exclusive sizing mode (`weight` or `units`) per basket unit.
   */
  sizing: ConstituentSizing;
  /**
   * Optional ticker symbol for reporting
   */
  ticker?: string | null;
}
/**
 * Convertible bond instrument with embedded equity conversion option.
 *
 * The default `tree` and optional `tsiveriotis_fernandes` lattices retain
 * completed coupon periods on conversion. A delayed coupon remains a cash
 * claim discounted to its contractual payment date.
 */
export interface ConvertibleBond {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Optional call/put schedule (issuer/holder redemption before maturity).
   */
  call_put?: CallPutSchedule | null;
  /**
   * Coupon leg (fixed, floating, step-up or amortizing), the same type as
   * `Bond.cashflow_spec`. A zero-coupon convertible is a fixed spec with
   * rate `0`.
   */
  cashflow_spec: CashflowSpec;
  /**
   * Conversion terms for equity conversion.
   */
  conversion: ConversionSpec;
  /**
   * Issuer hazard curve identifier. On `tree` (default), survival weights
   * continuation and default extinguishes equity. On `tsiveriotis_fernandes`
   * hazard supplies only the cash spread. Absence disables issuer credit.
   */
  credit_curve_id?: Id | null;
  /**
   * Curve identifier for risk-free discounting and equity financing.
   */
  discount_curve_id: Id;
  /**
   * Optional unitless continuous dividend-yield scalar id (decimal,
   * 0.02 = 2%). `None` means a zero dividend yield; a configured id must
   * resolve.
   */
  div_yield_id?: Id | null;
  /**
   * Unique identifier for the instrument.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date.
   */
  issue_date: DateWire;
  /**
   * Maturity date.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount.
   */
  notional: Money;
  /**
   * Quote compounding of the OAS, stated independently of the coupon
   * frequency. Required: there is no default. US issues are usually
   * semiannual (`{"periodic": 2}`) and European ones annual
   * (`{"periodic": 1}`).
   */
  quote_compounding: Compounding;
  /**
   * Recovery fraction in `[0, 1]`, required with a credit curve. `tree`
   * pays this fraction of outstanding principal at default, including
   * capitalized PIK and net of amortization. `tsiveriotis_fernandes` uses
   * it only in the cash spread `hazard * (1 - recovery_rate)`.
   */
  recovery_rate?: number | null;
  /**
   * Recorded exercise awaiting delivery, including retained coupons in
   * `cash`. This replaces the schedule and has zero value once delivered.
   * Without a record, mandatory shares settle on the conversion date and
   * earned, unpaid coupons retain their own payment dates.
   */
  resolved_settlement?: ConvertibleSettlement | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Number of business days from trade date to settlement date.
   *
   * When set, accrued interest and clean price are computed relative to the
   * settlement date (trade date + settlement_days business days) rather than
   * the valuation date. Standard values:
   * - **US corporate convertibles**: 2 (T+2)
   * - **US Treasury**: 1 (T+1)
   *
   * If `None`, settlement is assumed same-day (as_of = settlement date).
   */
  settlement_days?: number | null;
  /**
   * Optional soft-call trigger condition.
   *
   * When set, the issuer can only exercise call provisions if the underlying
   * stock price satisfies the trigger condition (e.g., above 130% of conversion
   * price for 20 of 30 trading days).
   *
   * **Modeling scope**: a single trigger gates the ENTIRE callable life —
   * every window in [`Self::call_put`] is subject to it. A soft-call period
   * followed by an unconditional hard-call period is not representable
   * (omit the trigger to model an unconditional call). On the one-factor
   * binomial lattice only single-observation triggers (`observation_days == 1`
   * and `required_days_above == 1`) are admitted; unresolved rolling-count
   * triggers fail model admission (Rec 02 §5).
   */
  soft_call_trigger?: PriceTrigger | null;
  /**
   * Market-scalar id (`MarketContext::get_price`) of the underlying share
   * price, as a price in the bond's currency or a unitless level.
   */
  spot_id: Id;
  /**
   * Equity volatility id: a volatility surface read at the conversion strike
   * and maturity, or a unitless scalar holding a flat volatility.
   */
  vol_surface_id: Id;
}
/**
 * Conversion specification for the instrument.
 */
export interface ConversionSpec {
  /**
   * Anti-dilution protection policy.
   */
  anti_dilution: AntiDilutionPolicy;
  /**
   * Historical dilution events recorded in chronological order.
   */
  dilution_events?: DilutionEvent[];
  /**
   * Dividend adjustment mechanism.
   */
  dividend_adjustment: DividendAdjustment;
  /**
   * Policy governing conversion timing/conditions.
   */
  policy: ConversionPolicy;
  /**
   * Conversion price (price per share). If not provided, derive from ratio.
   */
  price?: number | null;
  /**
   * Conversion ratio (shares per bond). If not provided, derive from price.
   */
  ratio?: number | null;
}
/**
 * A dilutive event that triggers anti-dilution adjustment.
 */
export interface DilutionEvent {
  /**
   * Date of the dilutive event.
   */
  date: DateWire;
  /**
   * New issue price per share (for below-market issuances).
   */
  new_issue_price: number;
  /**
   * Number of new shares issued.
   */
  new_shares_issued: number;
  /**
   * Number of shares outstanding before the event.
   */
  shares_outstanding_before: number;
}
/**
 * Share-price trigger of a convertible bond: the last sale price must be at
 * least `threshold_pct` of the conversion price on `required_days_above` of
 * `observation_days` consecutive trading days.
 */
export interface PriceTrigger {
  /**
   * Number of trading days in the observation window (e.g., 30).
   */
  observation_days: number;
  /**
   * Minimum number of days within the window on which the share price
   * must be at or above the level (e.g., 20 of 30).
   */
  required_days_above: number;
  /**
   * Trigger level as a percent of the conversion price (`130.0` = 130%);
   * must exceed 100.
   */
  threshold_pct: number;
}
/**
 * Resolved exercise claim after debt has been converted, called, put, or redeemed.
 *
 * These contractual amounts replace the debt and its future coupons. Any
 * earned but unpaid coupon must be included in `cash`. Shares are delivered
 * ex-dividend on `delivery_date`. Same-day completed exercise needs no record;
 * use this state to retain a delayed delivery without replaying the option.
 */
export interface ConvertibleSettlement {
  /**
   * Fixed cash consideration including any retained coupon, in bond currency.
   */
  cash: Money;
  /**
   * Contractual delivery/payment date; not earlier than exercise.
   */
  delivery_date: DateWire;
  /**
   * Date the holder's exercise decision extinguished the debt.
   */
  exercise_date: DateWire;
  /**
   * Part of `cash` eligible for principal recovery on default; excludes
   * uncapitalized coupon accrual. Must be between zero and `cash`.
   */
  recovery_basis: Money;
  /**
   * Fixed number of shares to deliver, finite and nonnegative.
   */
  shares: number;
}
/**
 * Inflation-Linked Bond instrument
 */
export interface InflationLinkedBond {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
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
  business_day_convention: BusinessDayConvention;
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
   * Explicit contractual or settlement reference date for the registered
   * `IndexRatio` metric (Rec 05 §5), decoupled from the valuation/information cutoff.
   */
  index_ratio_reference_date?: DateWire | null;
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
   * Comparable nominal coupon bond used by registered `BreakevenInflation`
   * metric per Rec 05 §4 (must carry its own quoted clean price and matching currency).
   */
  nominal_benchmark_bond?: Bond | null;
  /**
   * Notional amount (in real terms)
   */
  notional: Money;
  /**
   * Real coupon rate (as decimal)
   */
  real_coupon: DecimalWire;
  /**
   * Elected real-yield quote convention honored by registered `RealYield` and
   * `RealDuration` metrics (Rec 05 §2).
   */
  real_yield_convention?: RealYieldConvention;
  /**
   * Explicit solver bounds and tolerances for non-Street real-yield conventions
   * (`TipsAuction`, `UkDmo3Month`, `FrenchCnoAnnual`) per Rec 05 §3.
   */
  real_yield_solver_controls?: RealYieldSolverControls | null;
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
 * Explicit solver bracket, tolerance, and iteration controls for non-Street
 * real-yield inversion (Rec 05 §3).
 */
export interface RealYieldSolverControls {
  /**
   * Lower real-yield bound in decimal (finite, strictly less than `upper_bound`).
   */
  lower_bound: number;
  /**
   * Maximum Brent iterations (strictly positive).
   */
  max_iterations: number;
  /**
   * Positive finite absolute native real dirty-price residual tolerance before display rounding.
   */
  price_residual_tolerance: number;
  /**
   * Upper real-yield bound in decimal (finite, strictly greater than `lower_bound`).
   */
  upper_bound: number;
  /**
   * Positive finite yield coordinate tolerance for Brent root finding.
   */
  yield_tolerance: number;
}
/**
 * Dollar roll — simultaneous sale of a front-month TBA and purchase of a
 * back-month TBA on matching contractual terms (Rec 15 §§4–7).
 */
export interface DollarRoll {
  /**
   * Agency program.
   */
  agency: AgencyProgram;
  /**
   * Attributes for tagging and selection.
   */
  attributes?: Attributes;
  /**
   * Optional explicit assumed pool for the back TBA leg.
   */
  back_assumed_pool?: AgencyMbsPassthrough | null;
  /**
   * Delivery lifecycle state of the back TBA leg (Rec 15 §§1, 4).
   */
  back_delivery_state?: TbaDeliveryState;
  /**
   * Expressly authored generic collateral assumptions for the back TBA leg.
   */
  back_generic_assumptions?: GenericPoolAssumptions | null;
  /**
   * Back-month clean price (buy price, % of par).
   */
  back_price: number;
  /**
   * Explicit back-month settlement date override.
   */
  back_settlement_date?: DateWire | null;
  /**
   * Back-month settlement month (`1..=12`).
   */
  back_settlement_month: number;
  /**
   * Back-month settlement year.
   */
  back_settlement_year: number;
  /**
   * Optional explicit carry curve identifier for transporting foregone P&I
   * `W` to back settlement in surviving-face financing (Rec 15 §5).
   * When `None`, shares `repo_curve_id` if present (never falls back to
   * `discount_curve_id`).
   */
  carry_curve_id?: Id | null;
  /**
   * Pass-through coupon rate (annual decimal).
   */
  coupon: number;
  /**
   * Discount curve identifier for leg invoice valuation.
   */
  discount_curve_id: Id;
  /**
   * Optional explicit assumed pool for the front TBA leg.
   */
  front_assumed_pool?: AgencyMbsPassthrough | null;
  /**
   * Delivery lifecycle state of the front TBA leg (Rec 15 §§1, 4).
   */
  front_delivery_state?: TbaDeliveryState;
  /**
   * Expressly authored generic collateral assumptions for the front TBA leg.
   */
  front_generic_assumptions?: GenericPoolAssumptions | null;
  /**
   * Front-month clean price (sell price, % of par).
   */
  front_price: number;
  /**
   * Explicit front-month settlement date override.
   */
  front_settlement_date?: DateWire | null;
  /**
   * Front-month settlement month (`1..=12`).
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
   * Agreed trade current face (par amount).
   */
  notional: Money;
  /**
   * Optional explicit repo benchmark discount curve identifier for roll
   * specialness (and shared carry when `carry_curve_id` is omitted).
   * Required for `RollSpecialness`; never falls back to `discount_curve_id`.
   */
  repo_curve_id?: Id | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * SIFMA settlement class of the deliverable pools (A/B/C/D).
   */
  settlement_class: SifmaSettlementClass;
  /**
   * Original loan term.
   */
  term: TbaTerm;
  /**
   * Optional trade date.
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
  attributes?: Attributes;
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
  business_day_convention: BusinessDayConvention;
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
   * Explicit counterparty identifier for bilateral netting sets.
   *
   * Required by [`finstack_quant_valuations_core::margin::netting_set_id_from_spec`]
   * for bilateral trades so the agreement `csa.id` is never substituted for
   * the counterparty legal entity.
   */
  counterparty_id?: string | null;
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
   * Attributes for instrument selection and tagging.
   */
  attributes?: Attributes;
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
   * Optional authored MtM FX reset terms (benchmark FX index, fixing/value/settlement
   * lags, and spot-to-cash value-date bridge lag).
   */
  mtm_reset_spec?: MtMFxResetSpec | null;
  /**
   * Whether and when principal is exchanged.
   */
  notional_exchange: NotionalExchange;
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
 * Authored FX reset terms for an MtM-resetting cross-currency swap (Rec 16 Cl. 4–5).
 *
 * Separates the FX benchmark fixing identity, fixing lag, FX reference value
 * lag, principal rebalancing settlement lag, and spot-to-cash bridge lag so
 * historical lookup, CIP projection, and rebalancing payment dates are never
 * collapsed onto a single schedule date or implicit pair string.
 */
export interface MtMFxResetSpec {
  /**
   * Optional holiday calendar used for FX fixing and value-date lags;
   * defaults to the resetting leg's resolved calendar when omitted.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Non-negative business-day lag before each period's notional effective
   * date on which the FX fixing is observed (e.g. `2` for T-2 fixing).
   */
  fixing_lag_days: number;
  /**
   * Authored FX benchmark index identifier (e.g. `"WMR-EURUSD"`).
   * Fixing observations are resolved from `FIXING:{fx_index_id}`.
   */
  fx_index_id: Id;
  /**
   * Non-negative business-day lag from the FX fixing date to the FX
   * reference value date `L` at which the CIP forward `X_L` is formed.
   */
  fx_value_lag_days: number;
  /**
   * Non-negative business-day lag from the notional effective date to the
   * rebalancing principal exchange settlement date.
   */
  payment_lag_days: number;
  /**
   * Non-negative business-day lag from `as_of` to the spot FX quote value
   * date `P` used to bridge spot FX `S_P` to valuation-date cash FX
   * `X_V = S_P * D_C(as_of, P) / D_R(as_of, P)`.
   */
  spot_value_lag_days?: number;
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
  attributes?: Attributes;
  /**
   * Explicit Base CPI (reference index level at start with lag applied).
   * If not provided, it will be looked up/calculated from start date.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   */
  business_day_convention: BusinessDayConvention;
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
   * Fixed-leg compounding exponent basis (`DayCount` direct span vs product-owned
   * `AnnualGridShortFront` stub prorating).
   */
  fixed_compounding_basis?: FixedCompoundingBasis;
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
  attributes?: Attributes;
  /**
   * Observed contractual reference CPI at start, with lag and interpolation
   * already applied. If absent, start CPI must resolve from market observations.
   */
  base_cpi?: number | null;
  /**
   * Business day convention for payment date adjustment.
   */
  business_day_convention: BusinessDayConvention;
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
  attributes?: Attributes;
  /**
   * Business day convention for schedule and payments.
   */
  business_day_convention: BusinessDayConvention;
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
  volatility_expiry: InflationVolatilityExpiry;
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
  attributes?: Attributes;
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
   * Optional explicit benchmark index identifier (defaults to `forward_curve_id`).
   *
   * Separates the fixing-series / convention lookup key from the projection curve ID.
   */
  index_id?: Id | null;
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
  side: PayReceive;
  /**
   * Business-day adjusted accrual start and upfront payment date.
   */
  start_date: DateWire;
  /**
   * Explicitly opt into short-rate quote replay for `dv01`, `pv01`, and `gamma`.
   *
   * When `false` (default), rate risk always uses direct curve bumps even if
   * the forward curve carries `short_rate_quotes`.
   */
  use_quote_replay?: boolean;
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
  attributes?: Attributes;
  /**
   * Cash settlement annuity method (only used when settlement = Cash).
   *
   * - `CollateralizedCashPrice`: Actual collateral-discounted fixed-leg annuity
   * - `ParYield`: Flat-yield cash annuity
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
  attributes?: Attributes;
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
  attributes?: Attributes;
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
   * Underlying rate fixing date (must be supplied explicitly).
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
   * Explicit rate-index identity keying the historical fixing series.
   *
   * Fixing series are looked up strictly as `FIXING:{id}` without curve-ID
   * or alias fallback.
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
   * Rate period end date (must be supplied explicitly).
   */
  period_end?: DateWire | null;
  /**
   * Rate period start date (must be supplied explicitly).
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
  settlement: ListedFutureSettlement;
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
  position: Position;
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
  attributes?: Attributes;
  /**
   * Schedule business day convention
   */
  business_day_convention: BusinessDayConvention;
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
   * Volatility type convention (lognormal/Black, shifted-lognormal, or normal/Bachelier).
   *
   * **Critical**: This must match the convention of your vol surface data.
   * Using lognormal vol with a normal surface (or vice versa) will produce
   * incorrect prices. No implicit `Auto` default is inferred (Rec 05).
   *
   * - `Lognormal` requires unshifted Black quotes.
   * - `ShiftedLognormal` requires the exact configured displacement and
   *   positive shifted forward and strike.
   * - `Normal`: Bachelier model using normal quotes in decimal rate units;
   *   handles negative rates. Incompatible source conventions return errors.
   */
  vol_type: CapFloorVolType;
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
   * Optional authored finite support `[lower, upper]` for static replication
   * (`0 < lower < F < upper`, enclosing all quoted strikes).
   */
  replication_support?: ReplicationSupport | null;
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
 * Authored finite support endpoints `[lower, upper]` for a live CMS
 * replication strip.
 *
 * The support is an explicit economic input satisfying `0 < lower < F < upper`
 * with every quoted strike strictly in `(lower, upper)`. It is never inferred
 * from market quotes or surface boundaries.
 */
export interface ReplicationSupport {
  /**
   * Strictly positive lower support endpoint in decimal rate units.
   */
  lower: number;
  /**
   * Finite upper support endpoint in decimal rate units (`upper > F`).
   */
  upper: number;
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
   * Optional authored finite support `[lower, upper]` for static replication
   * (`0 < lower < F < upper`, enclosing all quoted strikes).
   */
  replication_support?: ReplicationSupport | null;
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
 * - `business_day_convention`: Explicit business day convention for date adjustment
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
  attributes?: Attributes;
  /**
   * Business day convention for date adjustments.
   *
   * Used to adjust the effective start/end dates to valid business days.
   */
  business_day_convention: BusinessDayConvention;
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
  attributes?: Attributes;
  /**
   * Business day convention
   */
  business_day_convention: BusinessDayConvention;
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
  business_day_convention: BusinessDayConvention;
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
  attributes?: Attributes;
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
  index_version?: number;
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
  attributes?: Attributes;
  /**
   * Currency in which the equity is quoted
   */
  currency: Currency;
  /**
   * Discount curve ID for pricing
   */
  discount_curve_id: Id;
  /**
   * Optional explicit discrete cash dividend events (`event_id`, `ex_date`, `pay_date`, `amount`).
   */
  discrete_dividends?: DividendEvent[];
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
   * Signed number of shares held (finite; fractional shares and `0.0` are
   * permitted, negative for a short position).
   */
  quantity: number;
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
 * One gross cash distribution per entitled share on its schedule's share basis.
 */
export interface DividendEvent {
  amount: Money;
  event_id: string;
  ex_date: DateWire;
  pay_date: DateWire;
}
/**
 * Equity option instrument
 */
export interface EquityOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Model year fraction for volatility, dividend carry and exercise times. Discount factors retain the curve's own date convention.
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional explicit discrete cash dividend events (`event_id`, `ex_date`, `pay_date`, `amount`).
   *
   * # Reference
   *
   * - Haug, Haug, Lewis (2003). "Back to Basics: a new approach to the
   *   discrete dividend problem"
   */
  discrete_dividends?: DividendEvent[];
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
   * this yield to exclude the scheduled cash. European Black pricing and
   * physical exercise delivery reject combining `div_yield_id` with future
   * `discrete_dividends`; callers must elect a single carry mode.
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
   * Optional contractual cash payment date `P >= expiry` (defaults to `expiry` when unset).
   *
   * European models discount the payoff fixed at `expiry` using `D(as_of, P)` instead of `D(as_of, expiry)`.
   */
  payment_date?: DateWire | null;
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
  settlement: SettlementType;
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
   * Proof that an exercised obligation has been settled/discharged (required when `as_of > settlement_date`).
   */
  discharged?: boolean;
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
  attributes?: Attributes;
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
   * Option expiry (determination) date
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
   * Publication authority and adjustment basis for `observed_min`, `observed_max`,
   * and `expiry_fixing`. Required whenever observations have elapsed or recorded values are set.
   */
  fixing_authority?: SeriesAuthority | null;
  /**
   * Financing carry policy for `LookbackOptionAnalyticalPricer` (defaults to `exact_constant`,
   * requiring explicit `terminal_matched_proxy` election on non-flat curves).
   */
  flat_carry_policy?: FlatCarryPolicy;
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
   * `continuous` prices with the Goldman-Sosin-Gatto closed form.
   * `discrete` observes the extremum only on the strictly increasing
   * `observation_dates` (no later than expiry) and prices by Monte Carlo.
   */
  monitoring: Monitoring;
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
   * Optional contractual cash payment date (must be on or after `expiry`; defaults to `expiry`).
   */
  payment_date?: DateWire | null;
  /**
   * Settlement disposition for the terminal cash claim. Required on and after the payment date.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (`long` receives the payoff; `short` pays it).
   */
  position: Position;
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
  attributes?: Attributes;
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
   * Explicit contractual annualization factor in target samples per year.
   *
   * Used directly across holidays, stubs, and partial realization without
   * deriving a divisor from `observation_frequency`. Must be finite and
   * positive (for example, `126.0` for two-business-day sampling on a
   * 252-day convention).
   */
  trading_days_per_year: number;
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
   * Optional discount curve ID used to discount confirmed unpaid SOQ variation
   * when `settlement_date <= as_of < payment_date`.
   */
  discount_curve_id?: Id | null;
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
   * Optional cash payment date (e.g., Cboe VX T+1 payable date separated from SOQ `settlement_date`).
   */
  payment_date?: DateWire | null;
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
 * Booked deliverable FX Spot exchange of fixed base and quote cash amounts on
 * a fixed contractual value date.
 */
export interface FxSpot {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Optional base currency calendar metadata.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (numerator of the pair and notional currency).
   */
  base_currency: Currency;
  /**
   * Booked outright contract rate (quote per base, strictly positive finite).
   */
  contract_rate: number;
  /**
   * Optional quote-currency discount curve for PV-ing the quote leg and spot bridge.
   */
  domestic_discount_curve_id?: Id | null;
  /**
   * Optional base-currency discount curve for PV-ing the base leg and spot bridge.
   */
  foreign_discount_curve_id?: Id | null;
  /**
   * Unique identifier for the FX spot trade.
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
   * Positive base-currency notional amount.
   */
  notional: Money;
  /**
   * Explicit settlement disposition on or after `settlement_date`.
   *
   * Ordinary clean-close valuation (`None`) excludes same-day cash. Set
   * `Some(PaymentDisposition::Pending)` for an explicitly entitled same-day cut.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder side (`long` receives base / pays quote; `short` pays base / receives quote).
   */
  position?: Position;
  /**
   * Optional explicitly rounded booked quote-currency leg magnitude (positive, in `quote_currency`).
   *
   * When omitted, the quote leg magnitude is materialized from `notional * contract_rate`.
   */
  quote_amount?: Money | null;
  /**
   * Optional quote currency calendar metadata.
   */
  quote_calendar_id?: Id | null;
  /**
   * Quote currency (denominator of the pair and PV currency).
   */
  quote_currency: Currency;
  /**
   * Optional market FX spot override (quote per base); `None` reads `FxMatrix`.
   */
  quoted_spot?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Fixed contractual settlement (value) date, preserved across reprices.
   */
  settlement_date: DateWire;
  /**
   * Value-date basis of the selected active FX spot quote.
   */
  spot_basis?: FxSpotBasis;
}
/**
 * FX Swap instrument definition
 */
export interface FxSwap {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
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
   * Explicit settlement disposition on or after `far_date`.
   */
  far_payment_status?: PaymentDisposition | null;
  /**
   * Optional explicitly rounded booked quote-currency leg magnitude on the far leg
   * (positive, in `quote_currency`).
   *
   * When omitted, the far quote leg magnitude is materialized from `notional * far_rate`.
   */
  far_quote_amount?: Money | null;
  /**
   * Booked far leg FX rate (quote per base, strictly positive finite).
   */
  far_rate: number;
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
   * Explicit settlement disposition on or after `near_date`.
   */
  near_payment_status?: PaymentDisposition | null;
  /**
   * Optional explicitly rounded booked quote-currency leg magnitude on the near leg
   * (positive, in `quote_currency`).
   *
   * When omitted, the near quote leg magnitude is materialized from `notional * near_rate`.
   */
  near_quote_amount?: Money | null;
  /**
   * Booked near leg FX rate (quote per base, strictly positive finite).
   */
  near_rate: number;
  /**
   * Notional amount in base currency (exchanged on near, reversed on far)
   */
  notional: Money;
  /**
   * Holder position direction (`long` receives base on near / pays base on far; `short` reverses both legs).
   */
  position?: Position;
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
  /**
   * Value-date basis of the active FX spot quote.
   */
  spot_basis?: FxSpotBasis;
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
  attributes?: Attributes;
  /**
   * Optional base currency calendar for business day adjustment.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (foreign currency, numerator of the pair).
   */
  base_currency: Currency;
  /**
   * Booked contract forward rate (quote per base, strictly positive finite).
   */
  contract_rate: number;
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
   * Explicit settlement disposition on or after `maturity`.
   *
   * Ordinary clean-close valuation (`None`) excludes same-day cash. Set
   * `Some(PaymentDisposition::Pending)` for an explicitly entitled same-day cut.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (`long` receives base / pays quote; `short` pays base / receives quote).
   */
  position?: Position;
  /**
   * Optional explicitly rounded booked quote-currency leg magnitude (positive, in `quote_currency`).
   *
   * When omitted, the quote leg magnitude is materialized from `notional * contract_rate`.
   */
  quote_amount?: Money | null;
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
  attributes?: Attributes;
  /**
   * Optional base currency calendar.
   */
  base_calendar_id?: Id | null;
  /**
   * Base currency (restricted/non-deliverable currency, numerator).
   */
  base_currency: Currency;
  /**
   * Optional benchmark reference value date for pre-fixing CIP projection.
   *
   * When omitted, pre-fixing CIP projection uses `maturity` (the payment date).
   */
  benchmark_value_date?: DateWire | null;
  /**
   * Booked contract forward rate (strictly positive finite). Interpretation depends on `quote_convention`:
   * - BasePerSettlement: base per settlement (e.g., 7.25 CNY per USD)
   * - SettlementPerBase: settlement per base (e.g., 0.138 USD per CNY)
   */
  contract_rate: number;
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
   * Explicit settlement disposition on or after `maturity`.
   *
   * Ordinary clean-close valuation (`None`) excludes same-day cash. Set
   * `Some(PaymentDisposition::Pending)` for an explicitly entitled same-day cut.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (`long` buys base / sells settlement; `short` sells base / buys settlement).
   */
  position?: Position;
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
  /**
   * Value-date basis of the selected spot quote for pre-fixing CIP projection.
   */
  spot_basis?: FxSpotBasis;
}
/**
 * European FX option with an explicit cash or physical settlement profile.
 */
export interface FxOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Base currency (foreign currency)
   */
  base_currency: Currency;
  /**
   * Optional independently booked option premium obligation.
   */
  booked_premium?: FxOptionPremium | null;
  /**
   * Day count convention
   */
  day_count: DayCount;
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
 * Independently booked option premium cashflow.
 *
 * Valued separately from the model option premium on its own currency curve
 * and payment date so an unpaid premium survives expiry/non-exercise until
 * discharged (`FX-VANILLA-DELTA` Clause 2).
 */
export interface FxOptionPremium {
  /**
   * Signed premium cashflow from the holder's perspective (negative when paid by the holder).
   */
  amount: Money;
  /**
   * Contractual payment date of the booked premium.
   */
  payment_date: DateWire;
  /**
   * Settlement disposition on or after `payment_date`.
   */
  payment_status?: PaymentDisposition | null;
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
 * Pays a single fixed native `Money` amount if the option expires strictly
 * in-the-money (`S > K` for a call, `S < K` for a put; equality pays zero):
 * - `CashOrNothing`: fixed positive quote-currency amount (`A_Q`)
 * - `AssetOrNothing`: fixed positive base-currency amount (`A_B`)
 *
 * # Pricing
 *
 * Uses dated Garman–Kohlhagen formulas on the qualified benchmark forward `F_L`
 * at `benchmark_value_date`, cash FX `X_V` bridged from `spot_basis`, and
 * discounting to `payment_date`:
 *
 * - **Cash-or-nothing**: `sign × A_Q × D_Q(V, T) × Φ(φ d₂)`
 * - **Asset-or-nothing**: `sign × A_B × X_V × D_B(V, T) × Φ(φ d₁)`
 *
 * # References
 *
 * - Reiner, E., & Rubinstein, M. (1991). "Unscrambling the Binary Code."
 *   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
 * - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
 */
export interface FxDigitalOption {
  /**
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Base currency (foreign currency).
   */
  base_currency: Currency;
  /**
   * Benchmark value date `L` used to project the trigger forward `F_L` (`>= expiry`).
   */
  benchmark_value_date: DateWire;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Domestic currency discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry observation date.
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID.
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
   * Authorized quote-per-base expiry fixing establishing post-expiry entitlement.
   */
  observed_fixing?: number | null;
  /**
   * Option type (call or put on base currency).
   */
  option_type: OptionType;
  /**
   * Contractual settlement / payout date `T` (`>= expiry`).
   */
  payment_date: DateWire;
  /**
   * Settlement disposition of the fixed claim on and after `payment_date`.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Fixed positive native payout amount (`quote_currency` for cash-or-nothing,
   * `base_currency` for asset-or-nothing).
   */
  payout_amount: Money;
  /**
   * Payout type (cash-or-nothing or asset-or-nothing).
   */
  payout_type: DigitalPayoutType;
  /**
   * Holder direction (`long` receives payout, `short` owes payout).
   */
  position: Position;
  /**
   * Quote currency (domestic currency).
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Value-date basis of the selected ordered FX spot quote.
   */
  spot_basis: FxSpotBasis;
  /**
   * Strike exchange rate (quote per base).
   */
  strike: number;
  /**
   * FX volatility surface ID.
   */
  vol_surface_id: Id;
}
/**
 * FX touch option (American binary option).
 *
 * Touch options pay a fixed quote-currency amount if the spot rate touches
 * (one-touch) or does not touch (no-touch) a barrier level during the
 * continuous monitoring window through `expiry`:
 * - `OneTouch` with `AtHit` pays immediately upon first passage.
 * - `OneTouch` / `NoTouch` with `AtExpiry` pays on the fixed `payment_date >= expiry`.
 */
export interface FxTouchOption {
  /**
   * Dated evidence for nonzero at-hit cash earned by an observed hit.
   */
  at_hit_payment?: AtHitPayment | null;
  /**
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Barrier level (exchange rate that triggers the touch).
   */
  barrier: number;
  /**
   * Barrier direction (up or down).
   */
  barrier_direction: BarrierDirection;
  /**
   * Provenance-backed touch observation state (first hit or certified no-hit coverage).
   */
  barrier_observation?: FxBarrierObservation | null;
  /**
   * Base currency (foreign currency).
   */
  base_currency: Currency;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Domestic currency discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry date (monitoring window close).
   */
  expiry: DateWire;
  /**
   * Foreign currency discount curve ID.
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
   * First date on which barrier monitoring is active.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Fixed deferred payment date (`>= expiry`). Used for `AtExpiry` / `NoTouch` payouts.
   */
  payment_date: DateWire;
  /**
   * Settlement disposition of a deferred (`AtExpiry` / `NoTouch`) payout on and after `payment_date`.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Fixed nonnegative quote-currency payout amount.
   */
  payout_amount: Money;
  /**
   * Payout timing (at hit or at expiry / fixed deferred payment date).
   */
  payout_timing: PayoutTiming;
  /**
   * Holder direction (`long` receives payout, `short` owes payout).
   */
  position: Position;
  /**
   * Quote currency (domestic / PV currency).
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Value-date basis of the selected ordered FX spot quote.
   */
  spot_basis: FxSpotBasis;
  /**
   * Touch type (one-touch or no-touch).
   */
  touch_type: TouchType;
  /**
   * FX volatility surface ID.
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
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Barrier level (exchange rate that triggers knock-in/out, dimensionless).
   */
  barrier: number;
  /**
   * Provenance-backed barrier observation state (breach or certified no-breach coverage).
   */
  barrier_observation?: FxBarrierObservation | null;
  /**
   * Barrier type (up/down, in/out).
   */
  barrier_type: BarrierType;
  /**
   * Base currency (foreign currency).
   */
  base_currency: Currency;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Domestic discount curve ID.
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry observation date.
   */
  expiry: DateWire;
  /**
   * Foreign discount curve ID.
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX spot scalar identifier.
   *
   * If omitted, pricing reads `FxMatrix(base_currency, quote_currency)`.
   */
  fx_spot_id?: Id | null;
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
   * Contractual barrier-monitoring convention.
   */
  monitoring: Monitoring;
  /**
   * First date on which barrier monitoring is active.
   */
  monitoring_start_date?: DateWire | null;
  /**
   * Notional amount in base (foreign) currency.
   */
  notional: Money;
  /**
   * Authorized quote-per-base expiry fixing establishing an active option's earned claim.
   */
  observed_fixing?: number | null;
  /**
   * Option type (call or put on foreign currency).
   */
  option_type: OptionType;
  /**
   * Contractual delivery / deferred-rebate payment date (`>= expiry`).
   */
  payment_date: DateWire;
  /**
   * Settlement disposition for deferred rebate or earned option delivery at `payment_date`.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder direction (`long` receives option/rebate, `short` owes option/rebate).
   */
  position: Position;
  /**
   * Quote currency (domestic / PV currency).
   */
  quote_currency: Currency;
  /**
   * Total contractual trade rebate, paid in the quote (settlement)
   * currency and independent of notional. Knock-outs pay on a hit according
   * to `rebate_timing`; knock-ins pay on `payment_date` only if no hit occurred.
   */
  rebate?: Money | null;
  /**
   * Payment timing of the rebate. Required exactly when `rebate` is set.
   */
  rebate_timing?: PayoutTiming | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement method for an active exercised option (`cash` or `physical`).
   */
  settlement_type?: SettlementType;
  /**
   * Value-date basis of the selected ordered FX spot quote.
   */
  spot_basis: FxSpotBasis;
  /**
   * Strike exchange rate (quote per base, dimensionless).
   */
  strike: number;
  /**
   * FX volatility surface ID.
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
  attributes?: Attributes;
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
   * Day count convention for time calculations.
   */
  day_count: DayCount;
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
   * Explicit contractual annualization factor in target samples per year.
   *
   * Used directly across holidays, stubs, and partial realization without
   * deriving a divisor from `observation_frequency`. Must be finite and
   * positive (for example, `126.0` for two-business-day sampling on a
   * 252-day convention).
   */
  trading_days_per_year: number;
  /**
   * FX volatility surface ID
   */
  vol_surface_id: Id;
  /**
   * Wing continuation policy outside the quoted strike strip during Carr-Madan replication.
   */
  wing_policy?: VarianceWingPolicy;
}
/**
 * Quanto option instrument.
 *
 * Quanto options have payoffs that depend on an underlying asset in one currency
 * (`base_currency`) settled in another currency (`quote_currency`) at a fixed
 * contractual conversion rate (`payoff_fx_rate`).
 */
export interface QuantoOption {
  /**
   * Attributes for scenario selection and grouping.
   */
  attributes?: Attributes;
  /**
   * Base currency (asset denomination).
   */
  base_currency: Currency;
  /**
   * Correlation between asset log-return and ordered quote-per-base FX log-return in `[-1, 1]`.
   */
  correlation: number;
  /**
   * Day count convention.
   */
  day_count: DayCount;
  /**
   * Optional dividend-yield scalar ID.
   */
  div_yield_id?: Id | null;
  /**
   * Discount curve ID (domestic / payout currency).
   */
  domestic_discount_curve_id: Id;
  /**
   * Option expiry / fixing observation date.
   */
  expiry: DateWire;
  /**
   * Discount curve ID (foreign / asset currency).
   */
  foreign_discount_curve_id: Id;
  /**
   * Optional FX rate identifier (quote currency per unit of base currency).
   */
  fx_spot_id?: Id | null;
  /**
   * Optional FX forward value date (`>= expiry`) used to project the ATM FX
   * forward for FX volatility lookup. Defaults to `expiry` when omitted.
   */
  fx_value_date?: DateWire | null;
  /**
   * Optional FX volatility surface ID (quote-per-base direction).
   */
  fx_vol_surface_id?: Id | null;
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
   * Strike-equivalent domestic reference notional.
   *
   * Must equal `quantity * payoff_fx_rate * strike`.
   */
  notional: Money;
  /**
   * Authorized underlying fixing in `base_currency` establishing post-expiry entitlement.
   */
  observed_fixing?: number | null;
  /**
   * Option type (call or put).
   */
  option_type: OptionType;
  /**
   * Contractual payout currency payment date (`>= expiry`).
   */
  payment_date: DateWire;
  /**
   * Settlement disposition of the fixed payout claim on and after `payment_date`.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Positive fixed payoff FX conversion rate from base-currency payoff into quote currency.
   *
   * Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD
   * conversion, `payoff_fx_rate` is `1.0 / 140.0` USD per JPY.
   */
  payoff_fx_rate: number;
  /**
   * Holder direction (`long` receives payoff, `short` owes payoff).
   */
  position: Position;
  /**
   * Positive number of underlying units covered by the option payoff.
   */
  quantity: number;
  /**
   * Quote currency (payment/settlement currency).
   */
  quote_currency: Currency;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Value-date basis of the selected ordered FX spot quote (quote per base).
   */
  spot_basis: FxSpotBasis;
  /**
   * Asset spot price identifier.
   */
  spot_id: Id;
  /**
   * Per-unit strike of the equity underlying, in `base_currency` price units.
   */
  strike: number;
  /**
   * Underlying equity ticker symbol.
   */
  underlying_ticker: string;
  /**
   * Asset volatility surface ID.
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
  day_count: DayCount;
  /**
   * Optional explicit physical commodity delivery date (on or after `expiry`).
   */
  delivery_date?: DateWire | null;
  /**
   * True once physical commodity delivery after exercise has been fulfilled,
   * leaving only any unpaid strike invoice.
   */
  delivery_fulfilled?: boolean;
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
   * Optional explicit physical strike invoice payment date (on or after `expiry`).
   */
  invoice_date?: DateWire | null;
  /**
   * Optional explicit Schwartz–Smith Monte Carlo configuration for pricing
   * under `ModelKey::MonteCarloSchwartzSmith`.
   */
  mc_params?: CommodityMcParams | null;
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
   * Optional explicit cash payment date (on or after `expiry`).
   *
   * Used for live European Black-76 / Schwartz–Smith discounting and cash
   * settlement. Defaults to `expiry` when omitted.
   */
  payment_date?: DateWire | null;
  /**
   * Recorded disposition of cash settlement or physical strike invoice payment.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (long or short); required on wire.
   */
  position: Position;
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
 * Monte Carlo configuration for European commodity spot-option pricing under
 * one exact joint Gaussian terminal Schwartz–Smith transition.
 *
 * Requires explicit pricing-measure parameters, authored initial short-term
 * log deviation `X_0`, path budget, and Philox seed. Uncalibrated defaults
 * and implicit seeds are never substituted.
 */
export interface CommodityMcParams {
  /**
   * Authored initial short-term log deviation `X_0`; `Y_0 = ln(S_0) - X_0`.
   */
  initial_short_deviation: number;
  /**
   * Number of independent Monte Carlo paths (estimators); must be positive.
   */
  num_paths: number;
  /**
   * Risk-neutral Schwartz-Smith two-factor process parameters.
   */
  params: SchwartzSmithParams;
  /**
   * Explicit Philox random seed for reproducibility.
   */
  seed: SeedWire;
}
/**
 * Validated coefficients under the caller's chosen measure.
 * Neither drift identifies a measure or attests to market calibration.
 */
export interface SchwartzSmithParams {
  /**
   * Mean reversion per model year.
   */
  kappa: number;
  /**
   * Signed constant short drift shift per model year.
   */
  lambda_x: number;
  /**
   * Effective long log drift per model year.
   */
  mu_y: number;
  /**
   * Instantaneous Brownian correlation.
   */
  rho_xy: number;
  /**
   * Short log volatility per square root of model year.
   */
  sigma_x: number;
  /**
   * Long log volatility per square root of model year.
   */
  sigma_y: number;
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
 * Uses distinct model keys matching `averaging_method`:
 * `AsianTurnbullWakeman` for arithmetic (two-moment lognormal fit to the
 * projected contribution, with the realized contribution kept fixed) and
 * `AsianGeometricBS` for geometric (exact discrete Kemna–Vorst law). Both
 * assume a single Brownian factor with constant annual volatility and a
 * separate dated forward for each pending fixing.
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
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations.
   */
  discount_curve_id: Id;
  /**
   * Option expiry/determination date for the payoff.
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
   * Optional explicit cash payment date (on or after `expiry`).
   *
   * Defaults to `expiry` when omitted. Retained fixed cash claims remain
   * valued and exportable through `payment_date` until discharged.
   */
  payment_date?: DateWire | null;
  /**
   * Recorded disposition of the fixed cash settlement claim.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (long or short); required on wire.
   */
  position: Position;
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
 * With signed notional quantity `sQ = sign(position) × Q × M`, contractual
 * price `K`, dated delivery factor `D_delivery = DF(T_delivery)`, and dated
 * payment factor `D_payment = DF(T_pay)`:
 *
 * - **Cash settlement**: `NPV = sQ × (F − K) × D_payment`
 * - **Physical settlement (outstanding exchange)**:
 *   `NPV = sQ × (F × D_delivery − K × D_payment)`
 * - **Physical settlement (after fulfilled delivery)**:
 *   `NPV = −sQ × K × D_payment` (unpaid invoice only)
 *
 * # Settlement
 *
 * The forward fixes/delivers on `maturity` (`T_delivery`) and pays on
 * [`CommodityForward::payment_date`] (`T_pay`), which is either an explicit
 * `payment_date` override or `maturity` plus the effective settlement lag in
 * business days on the effective settlement calendar, adjusted by the
 * effective business-day convention.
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
   * Booked contractual price `K` (required; finite signed prices admitted).
   */
  contract_price: number;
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
   * True once physical commodity delivery has been fulfilled, leaving only any unpaid invoice.
   */
  delivery_fulfilled?: boolean;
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
   * Optional explicit cash payment or physical invoice date (on or after `maturity`).
   *
   * When supplied, overrides the lag-derived payment date.
   */
  payment_date_override?: DateWire | null;
  /**
   * Recorded disposition of the cash settlement or physical invoice payment.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Position direction (long or short).
   *
   * - Long: buyer of the commodity at settlement
   * - Short: seller of the commodity at settlement
   */
  position: Position;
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
   */
  settlement: SettlementType;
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
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Payment calendar ID for payment-date adjustments and payment lag.
   *
   * Also used for floating-leg observations when `observation_calendar_id`
   * is omitted. At least one of `calendar_id` or `observation_calendar_id`
   * must be supplied.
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
   * Schedule metadata day-count convention (defaults to `Act365F`).
   */
  day_count?: DayCount;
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
   * Whether the final shifted observation window includes its right endpoint.
   */
  include_end?: boolean;
  /**
   * Optional index lag in **calendar days**: the floating-leg averaging
   * window is shifted back by exactly this many calendar days before applying
   * the observation calendar.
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
   * Optional separate observation calendar ID for filtering floating-leg
   * pricing dates. Falls back to `calendar_id` when omitted.
   */
  observation_calendar_id?: Id | null;
  /**
   * Realized floating-index fixings as `(date, price)` pairs.
   *
   * Observations strictly before the market information date must be present
   * here; observations on the information date consume a supplied fixing if
   * present and otherwise project from `forward_curve_id`.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Optional per-payment-date settlement dispositions (`Pending` or `Discharged`).
   *
   * Confirmed discharged periods are skipped before inactive fixing or curve
   * lookups.
   */
  payment_dispositions?: [DateWire, PaymentDisposition][];
  /**
   * Non-negative business-day lag applied on the payment calendar after the
   * adjusted period end date.
   */
  payment_lag_days?: number;
  /**
   * Optional explicit per-period (including stub) total quantities, one entry
   * per generated contractual period.
   */
  period_quantities?: number[] | null;
  /**
   * Notional quantity per period (used when `period_quantities` is not supplied).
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
  side: PayReceive;
  /**
   * Start date of the swap.
   */
  start_date: DateWire;
  /**
   * Stub rule for non-integer tenor multiples (defaults to `ShortBack`).
   */
  stub?: StubKind;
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
  business_day_convention: BusinessDayConvention;
  /**
   * Payment calendar ID for underlying swap date adjustments and payment lag.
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
  day_count: DayCount;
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
   * Whether the final shifted underlying observation window includes its right endpoint.
   */
  include_end?: boolean;
  /**
   * Optional index lookback in calendar days applied to underlying swap
   * observation windows before calendar filtering.
   */
  index_lag_days?: number | null;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Optional separate observation calendar ID for underlying swap averaging.
   * Falls back to `calendar_id` when omitted.
   */
  observation_calendar_id?: Id | null;
  /**
   * Recorded exercise, assignment, or lapse state.
   */
  observed_exercise?: CommoditySwaptionExercise | null;
  /**
   * Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).
   */
  option_type: OptionType;
  /**
   * Optional explicit cash closeout payment date (on or after `expiry`).
   *
   * For live `cash_closeout` swaptions with `payment_date > expiry`,
   * multiplies the live annuity price by the deterministic forward factor
   * `D(expiry, payment_date)`.
   */
  payment_date?: DateWire | null;
  /**
   * Non-negative business-day payment lag applied on the payment calendar.
   */
  payment_lag_days?: number;
  /**
   * Recorded disposition of a fixed cash-closeout payment.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Optional explicit per-period (including stub) quantities matching the
   * underlying swap schedule.
   */
  period_quantities?: number[] | null;
  /**
   * Holder position direction (long or short); required on wire.
   */
  position: Position;
  /**
   * Notional quantity per period (used when `period_quantities` is not supplied).
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement model at exercise (`swap_handoff` or `cash_closeout`).
   */
  settlement?: CommoditySwaptionSettlement;
  /**
   * Underlying swap stub rule (defaults to `ShortBack`).
   */
  stub?: StubKind;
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
 * Recorded exercise, assignment, or lapse of a commodity swaption.
 */
export interface CommoditySwaptionExercise {
  /**
   * Authorized non-negative closeout cash amount in contract currency for an
   * exercised cash-closeout swaption (unsigned from long holder perspective;
   * signed by `position`).
   */
  cash_settlement_amount?: number | null;
  /**
   * Exercise or lapse date (must equal contract `expiry`).
   */
  date: DateWire;
  /**
   * True if exercised or assigned; false if lapsed unexercised.
   */
  exercised: boolean;
  /**
   * Optional actual payment date for cash closeout (on or after `date`).
   */
  payment_date?: DateWire | null;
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
 * 1. Native forwards `F1_native, F2_native` from respective price curves, with
 *    ATM Black-lognormal volatilities `sigma1, sigma2` sampled before price-unit
 *    conversion and variance-bridged onto the fixing clock.
 * 2. Normalized forwards `F1 = F1_native * leg1_conversion`, `F2 = F2_native * leg2_conversion`
 * 3. Adjusted strike: `K_adj = F2 + K` (strictly positive)
 * 4. Weight: `w = F2 / K_adj`
 * 5. Cancellation-free Kirk volatility:
 *    `sigma_kirk = hypot(sigma1 - rho * w * sigma2, w * sigma2 * sqrt((1 - rho)(1 + rho)))`
 * 6. Direct Black-76 call or put on `(F1, K_adj, sigma_kirk, T)`, discounted to `payment_date`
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
  day_count: DayCount;
  /**
   * Discount curve ID for present value.
   */
  discount_curve_id: Id;
  /**
   * Option expiry/fixing date.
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
   * Positive unit-conversion and leg-ratio multiplier converting leg 1's
   * native price quote into common spread price units (defaults to `1.0`).
   */
  leg1_conversion?: PositiveF64Wire;
  /**
   * Forward/price curve ID for leg 1 (the "long" commodity).
   */
  leg1_forward_curve_id: Id;
  /**
   * Volatility surface ID for leg 1.
   */
  leg1_vol_surface_id: Id;
  /**
   * Positive unit-conversion and leg-ratio multiplier converting leg 2's
   * native price quote into common spread price units (defaults to `1.0`).
   */
  leg2_conversion?: PositiveF64Wire;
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
   * Optional authorized expiry fixing pair locking the cash claim.
   */
  observed_fixing?: CommoditySpreadObservedFixing | null;
  /**
   * Option type (call or put on the spread S1 - S2).
   */
  option_type: OptionType;
  /**
   * Optional explicit cash payment date (on or after `expiry`).
   *
   * Defaults to `expiry` when omitted. Retained fixed claims remain valued
   * and exportable through `payment_date` until discharged.
   */
  payment_date?: DateWire | null;
  /**
   * Recorded disposition of the fixed cash settlement claim.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (long or short); required on wire.
   */
  position: Position;
  /**
   * Notional quantity (number of common spread units).
   */
  quantity: PositiveF64Wire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spread strike price K in the common spread price unit.
   */
  strike: number;
}
/**
 * Authorized expiry fixing pair for a commodity spread option, in each leg's
 * native price units before applying `leg1_conversion` / `leg2_conversion`.
 */
export interface CommoditySpreadObservedFixing {
  /**
   * Authorized fixing date (must equal contract `expiry`).
   */
  date: DateWire;
  /**
   * Realized leg 1 price in leg 1 native price units (finite).
   */
  leg1_price: number;
  /**
   * Realized leg 2 price in leg 2 native price units (finite).
   */
  leg2_price: number;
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
   * True once physical commodity delivery has been fulfilled for a
   * physically settled future.
   */
  delivery_fulfilled?: boolean;
  /**
   * Optional discount curve used to value unpaid post-trading variation margin
   * prior to `terms.settlement_date`.
   */
  discount_curve_id?: Id | null;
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
   * Explicit live valuation mark election (observed exchange mark vs curve projection).
   */
  mark_basis?: CommodityFutureMarkBasis;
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
  /**
   * Recorded disposition of final variation-margin cash once trading ends.
   */
  variation_margin_status?: PaymentDisposition | null;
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
 * Exchange-listed future on a deliverable or cash-settled currency pair.
 *
 * Prices are quote-currency units per one base-currency unit. The listed
 * multiplier is the base-currency contract size, so a one-unit price move is
 * worth `multiplier` units of the quote currency per contract.
 */
export interface FxFuture {
  /**
   * Last applied clearing mark; when set, unpaid variation margin is measured
   * from this mark rather than `terms.entry_price`.
   */
  applied_clearing_price?: number | null;
  /**
   * Attributes for selection and reporting.
   */
  attributes?: Attributes;
  /**
   * Base currency, the numerator of the quoted pair.
   */
  base_currency: Currency;
  /**
   * Explicit settlement disposition for the physical delivery exchange on or after `terms.settlement_date`.
   */
  delivery_payment_status?: PaymentDisposition | null;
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
   * Explicit live futures mark election (observed exchange mark vs CIP proxy).
   */
  mark_source?: FxFutureMarkSource;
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
   * Settlement convention (`physical` delivery invoice vs `cash` net settlement).
   */
  settlement_type?: SettlementType;
  /**
   * Value-date basis of the active FX spot quote for CIP proxy and delivery valuation.
   */
  spot_basis?: FxSpotBasis;
  /**
   * Standard listed position and lifecycle terms. `terms.currency` is the
   * quote currency of the pair and the variation-margin currency.
   */
  terms: ListedFutureTerms;
  /**
   * Contractual payment date for unpaid final variation margin (defaults to `terms.settlement_date`).
   */
  variation_margin_payment_date?: DateWire | null;
  /**
   * Explicit settlement disposition for final variation margin on or after its payment date.
   */
  variation_margin_status?: PaymentDisposition | null;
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
   * Optional explicit discrete dividend events in `underlying_currency` index points.
   */
  discrete_dividends?: DividendEvent[];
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
   * Business-day convention applied when adjusting spread-clock endpoints.
   */
  spread_business_day_convention?: BusinessDayConvention;
  /**
   * Optional holiday calendar ID used to adjust spread-clock endpoints.
   */
  spread_calendar_id?: string | null;
  /**
   * Day-count basis used to convert the annualized spread into index points.
   */
  spread_day_count: DayCount;
  /**
   * Settlement lag in calendar/business days added to the valuation endpoint of the spread clock.
   */
  spread_settlement_lag_days?: number;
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
  attributes?: Attributes;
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
  attributes?: Attributes;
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
   * Publication authority and adjustment basis for certified historical observation tallies.
   * Required whenever historical observations have elapsed or `past_observations_in_range` is set.
   */
  observation_authority?: SeriesAuthority | null;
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
   * Holder position direction (`long` receives the conditional coupon; `short` pays it).
   */
  position: Position;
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
   * Explicit relative outer call-spread bandwidth `0 < b < 1` for static replication
   * (`K_0 = L(1 - b)`, `K_3 = U(1 + b)`). Required by `ModelKey::StaticReplication`
   * when live stochastic observations remain.
   */
  static_replication_bandwidth?: number | null;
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
 * Pays periodic coupons `max(fixed_rate - floating_rate, floor) * accrual_fraction`
 * until the cumulative coupon entitlement reaches `target_coupon`, at which
 * point the final coupon is truncated to the remaining target and the note
 * redeems at par on that period's payment date.
 *
 * # Target Knockout
 *
 * All contractual rate terms (`fixed_rate`, `coupon_floor`, `target_coupon`)
 * and cumulative entitlement accounting use exact [`Decimal`] arithmetic, and
 * coupon cash is computed via exact [`Money::checked_mul`]. A zero target
 * redeems par deterministically on the first payment date with zero interest
 * and zero Monte Carlo simulation.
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
  attributes?: Attributes;
  /**
   * Non-negative floor on each period's annual coupon rate (typically `0`).
   */
  coupon_floor: DecimalWire;
  /**
   * Day count convention for coupon accrual (and default index day count).
   */
  day_count: DayCount;
  /**
   * Discount curve ID for PV calculations.
   */
  discount_curve_id: Id;
  /**
   * Fixed coupon rate (the "strike" rate) as a decimal annual rate (`0.05` = 5%).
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
   * Notional face amount in the note currency.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. When `periods` is omitted, period `i` accrues from the
   * previous payment date (or `start_date`) to `payment_dates[i]` and fixes
   * in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Optional explicit per-period schedule separating fixing, index start/end,
   * accrual start/end, and payment dates (including overlapping reset/payment dates).
   */
  periods?: RateNotePeriod[] | null;
  /**
   * Holder position direction (`long` receives coupons and par; `short` pays).
   */
  position: Position;
  /**
   * Recorded settlement disposition of the par redemption once due.
   */
  principal_status?: PaymentDisposition | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Authorized historical fixing prefix or validated snapshot for seasoned notes.
   */
  seasoned_state?: TarnState | null;
  /**
   * Accrual start of the first coupon period (and first fixing date when `periods` is omitted).
   */
  start_date: DateWire;
  /**
   * Exact non-negative cumulative coupon entitlement target as a fraction of notional.
   *
   * A zero target schedules par redemption at the first contractual coupon
   * payment date with zero interest and zero simulated work.
   */
  target_coupon: DecimalWire;
}
/**
 * Explicit contractual schedule row for one coupon period of a structured rate note.
 *
 * Separates the in-advance fixing date, the observed floating index interval
 * `[index_start, index_end]` (with optional distinct index day count), the
 * coupon accrual interval `[accrual_start, accrual_end]`, and the actual
 * coupon payment date so overlapping resets and payments are represented
 * without approximation.
 */
export interface RateNotePeriod {
  /**
   * Contractual coupon accrual end date (strictly after `accrual_start`).
   */
  accrual_end: DateWire;
  /**
   * Contractual coupon accrual start date.
   */
  accrual_start: DateWire;
  /**
   * In-advance fixing date of the floating reference rate.
   */
  fixing_date: DateWire;
  /**
   * Optional day-count convention for the floating index period.
   * Defaults to the note's `day_count` when omitted.
   */
  index_day_count?: DayCount | null;
  /**
   * Maturity date of the observed floating index (strictly after `index_start`).
   */
  index_end: DateWire;
  /**
   * Value start date of the observed floating index (at or after `fixing_date`).
   */
  index_start: DateWire;
  /**
   * Actual coupon payment date (at or after `fixing_date`).
   */
  payment_date: DateWire;
}
/**
 * Recorded authorized fixing and optional payment disposition for one elapsed coupon period.
 */
export interface ObservedCouponFixing {
  /**
   * Explicit payment disposition for this period's coupon on or after its payment date.
   */
  coupon_status?: PaymentDisposition | null;
  /**
   * Contractual fixing date matching the corresponding coupon period.
   */
  fixing_date: DateWire;
  /**
   * Authorized annual decimal index fixing rate (for example, `0.025` for 2.5%).
   */
  rate: DecimalWire;
}
/**
 * Outstanding fixed unpaid coupon retained from a processed seasoned prefix.
 */
export interface PendingNoteCoupon {
  /**
   * Unsigned holder-perspective coupon cash amount in the note currency.
   */
  amount: Money;
  /**
   * Applied annual decimal coupon rate for this period.
   */
  coupon_rate: DecimalWire;
  /**
   * Explicit payment disposition on or after `payment_date`.
   */
  coupon_status?: PaymentDisposition | null;
  /**
   * Actual contractual payment date of this pending coupon.
   */
  payment_date: DateWire;
  /**
   * Zero-based index of the coupon period in the note schedule.
   */
  period_index: number;
}
/**
 * Snowball structured note.
 *
 * The coupon in each period depends on the previous period's coupon,
 * creating a path-dependent "snowball" accumulation:
 *
 * ```text
 * c_i = clamp(c_{i-1} + fixed_rate - L_i, coupon_floor, coupon_cap)
 * ```
 *
 * where `L_i` is the floating rate and `c_0 = initial_coupon`.
 *
 * # Variants
 *
 * - **Snowball**: Path-dependent recursion with unit gearing and `initial_coupon`.
 * - **Inverse Floater**: `clamp(fixed_rate - gearing * L_i, coupon_floor, coupon_cap)`
 *   with positive `gearing` and no prior-coupon state.
 *
 * # References
 *
 * - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models*. Chapter 14. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
 */
export interface Snowball {
  /**
   * Attributes.
   */
  attributes?: Attributes;
  /**
   * Optional cap on each period annual coupon rate (strictly above `coupon_floor`).
   */
  coupon_cap?: DecimalWire | null;
  /**
   * Non-negative floor on each period annual coupon rate (typically `0`).
   */
  coupon_floor: DecimalWire;
  /**
   * Day count convention for coupon accrual (and default index day count).
   */
  day_count: DayCount;
  /**
   * Discount curve ID.
   */
  discount_curve_id: Id;
  /**
   * Fixed rate component as a decimal annual rate (`0.05` = 5%).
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
   * Contractual tenor of the observed floating index (must match the forward curve tenor).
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
   * Notional face amount in the note currency.
   */
  notional: Money;
  /**
   * Coupon payment dates, one per period, strictly ascending and after
   * `start_date`. When `periods` is omitted, period `i` accrues from the
   * previous payment date (or `start_date`) to `payment_dates[i]` and fixes
   * in advance at its start.
   */
  payment_dates: DateWire[];
  /**
   * Optional explicit per-period schedule separating fixing, index start/end,
   * accrual start/end, and payment dates (including overlapping reset/payment dates).
   */
  periods?: RateNotePeriod[] | null;
  /**
   * Holder position direction (`long` receives coupons and par; `short` pays).
   */
  position: Position;
  /**
   * Recorded settlement disposition of maturity principal once due.
   */
  principal_status?: PaymentDisposition | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Authorized historical fixing prefix or validated snapshot for seasoned notes.
   */
  seasoned_state?: SnowballState | null;
  /**
   * Accrual start of the first coupon period (and first fixing date when `periods` is omitted).
   */
  start_date: DateWire;
  /**
   * Snowball or inverse floater variant with variant-specific parameters.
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
 * The registered `CmsSpreadLognormal` model key selects this approximation;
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
  attributes?: Attributes;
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
  attributes?: Attributes;
  /**
   * Optional separate equity carry curve ID (defaults to `financing_leg.discount_curve_id` when unset).
   */
  carry_curve_id?: Id | null;
  /**
   * Optional explicit discrete cash dividend events for the underlying.
   *
   * Mutually exclusive with `underlying.div_yield_id`: validation rejects
   * setting both simultaneously.
   */
  discrete_dividends?: DividendEvent[];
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
   * Must be explicitly supplied (`simple` or a `compounded_*` variant).
   * `simple_average` is rejected.
   */
  compounding: FloatingLegCompounding;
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
   * Contractual financing index identifier used for reset-lag and fixing lookup.
   */
  index_id: Id;
  /**
   * Contractual business-day reset lag prior to accrual start (non-negative).
   */
  reset_lag_days: number;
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
  attributes?: Attributes;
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
  /**
   * Optional market scalar identifier for an authorized variation-margin (VM) mark.
   *
   * Carry-only PV omits underlying index mark-to-market and cannot be selected
   * automatically for VM (Rec 16 §5). Supply an authorized VM mark in the
   * market context (in the swap's currency or unitless currency amount) via
   * this identifier to enable [`finstack_quant_margin::Marginable::mtm_for_vm`] on live trades.
   */
  vm_mark_id?: string | null;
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
   * Optional stable event identifier (unique across the fund when supplied).
   */
  event_id?: string | null;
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
 * (or at the explicit `settlement_date` following `liquidation_date`).
 */
export interface ClawbackSpec {
  /**
   * Optional share of GP carry held back until settlement, as a decimal
   * fraction in `[0, 1]` (`0.2` = 20%)
   */
  holdback_decimal?: number | null;
  /**
   * Optional fund liquidation cutoff date for events included in clawback reconciliation.
   */
  liquidation_date?: DateWire | null;
  /**
   * Optional cash settlement date for the clawback/escrow release row (must be >= `liquidation_date`).
   */
  settlement_date?: DateWire | null;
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
   * Optional explicit post-exit annual NOI used for exit-cap terminal value (`terminal_noi / terminal_cap_rate`).
   */
  terminal_noi?: Money | null;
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
  attributes?: Attributes;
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
   * Exercise or strike price per share in the DCF currency (zero for RSUs/convertibles with no cost).
   */
  exercise_price: Money;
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
 * induction (LSMC or deterministic zero-vol rollback) combined with forward
 * range accrual coupon simulation.
 *
 * # Pricing
 *
 * - **LSMC**: Simulate paths with HW1F short rate model. At each call
 *   date, compute continuation value via regression over `[1, x, x^2, h, x*h]`.
 *   Exercise when immediate holder cash is strictly below fitted continuation.
 *   Holder `position` sign is applied after issuer minimization.
 */
export interface CallableRangeAccrual {
  /**
   * Attributes.
   */
  attributes?: Attributes;
  /**
   * Bermudan call provision.
   */
  call_provision: BermudanCallProvision;
  /**
   * Recorded outcome of elapsed issuer call decisions.
   */
  call_state?: IssuerCallState | null;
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
   * Recorded settlement disposition once the final or called cash is due.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (`long` receives coupon and principal; `short` pays).
   */
  position: Position;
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
  attributes?: Attributes;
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
   * Required for model pricing, basis, and implied-repo calculations: the
   * financing curve must be bound explicitly rather than falling back to
   * `discount_curve_id`.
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
  attributes?: Attributes;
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
   * Explicitly request matched reference-path draw spread attribution for
   * pools containing stochastic revolvers (Record 16 items 5–6). When
   * `false`, `draw_spread_attribution` is omitted (`None`) and no
   * counterfactual waterfall replay is run.
   */
  compute_draw_spread_attribution?: boolean;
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
   * Explicit annual mean-reversion speed `κ >= 0` for the systematic
   * stochastic factor (`0.0` = persistent single-draw factor across the
   * horizon). Required when running stochastic rate/default/recovery models
   * whose specification does not itself carry a mean-reversion speed
   * (Record 15 item 3).
   */
  factor_mean_reversion?: number | null;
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
   * Explicit valuation-date cashflow entitlement cut (Record 01 item 5):
   * when `true`, cashflows payable on `as_of` are included in PV and
   * repayment life; when `false`, only cashflows strictly after `as_of` are
   * included.
   */
  include_same_day_cashflows?: boolean;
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
   * Required for pricing (Record 14 removed implicit family defaults).
   */
  loss_allocation?: LossAllocationPolicy | null;
  /**
   * When a collateral loss is booked: at default or when the defaulted
   * loan liquidates after the recovery lag.
   *
   * Required for pricing (Record 14 removed implicit family defaults).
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
   * Provenance of the versioned starter profile when constructed via
   * [`StructuredCredit::new_standard`] (Record 01 item 4).
   */
  starter_profile?: StarterProfileProvenance | null;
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
   * Explicit `u64` Philox RNG seed for stochastic Monte Carlo pricing
   * (Record 01 item 6, Record 15 item 5). Either `stochastic_seed` or
   * `instrument_pricing_overrides.model_config.mc_seed_scenario` must be
   * supplied for stochastic pricing; implicit ID/date FNV seeding is
   * retired.
   */
  stochastic_seed?: number | null;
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
  /**
   * Explicit opt-in to anchor registry CS01 / BucketedCs01 at zero Z-spread
   * when no external price quote is supplied (Record 21 item 3). When
   * `false` (default), registry CS01 requires a price quote (`quoted_clean_price_pct`
   * or `quoted_dirty_price_currency`) so an anchor spread is never silently
   * assumed.
   */
  zero_z_spread_cs01?: boolean;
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
   * Optional cure threshold (hysteresis; Record 12 item 5): once in breach,
   * the test remains in breach until the ratio reaches at least
   * `cure_threshold` (must satisfy `cure_threshold >= trigger_level`).
   * `None` uses `trigger_level` for both entry and cure.
   */
  cure_threshold?: number | null;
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
   * Opening breach state carried into the simulation for seasoned deals
   * (Record 12 item 5). Defaults to `false`.
   */
  in_breach?: boolean;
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
 * Provenance identifying the versioned starter assumption profile used to
 * construct a deal via [`StructuredCredit::new_standard`] (Record 01 item 4).
 */
export interface StarterProfileProvenance {
  /**
   * Starter profile identifier resolved in the embedded assumption registry.
   */
  profile_id: string;
  /**
   * Schema version of the embedded assumption registry document.
   */
  schema_version: string;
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
