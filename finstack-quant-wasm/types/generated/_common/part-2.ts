// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { AdderVolSource, AfcSpec, AllocationMode, AmountOrScalar, Attributes, AttributionFactor, BetaShrinkage, BetaSource, BreachInclusionReason, BucketWeighting, CapFloorHullWhiteVolatility, CapitalFxPolicy, CashTrapTrigger, ClosedUnitIntervalF64Wire, ComparisonRounding, CovarianceStrategy, CovenantConsequence, CovenantOutcome, CovenantScope, CovenantStatementUnit, CovenantType, CovenantValue, CreditCompositionState, CreditFactorModelSchema, CreditModelSource, CreditRating, Currency, CurveState, CurveType, DateWire, DayCount, DayCountContextState, DecimalWire, DependencyType, DownturnMethod, DrcSector, DrcSeniority, EcfTerm, ErrorKind, ExprNode, FacilitySelection, FactorCoordinate, FactorType, FinancialStatementInstrument, ForecastBootstrapMode, ForecastFadeShape, ForecastMode, ForecastSpec, ForecastTrendMethod, FundingSource, FxConversionPolicy, FxMatrixState, HeadroomOverflow, HierarchyDimension, Id, ImpliedWingPolicy, IndeterminatePolicy, IndeterminateReason, InflationSeries, InstrumentJson, InstrumentPricingOverrides, InstrumentSchema, Interpolation, IssuerBetaMode, IssuerBetaPolicy, LoadPhase, LocalVolGridKind, MarketDataTarget, MarketMapping, MarketScalar, MatchingConfig, MaturityConflictRule, MetricAggregation, MetricDenominator, MetricId, MetricNormalization, MetricPricingOverrides, MetricUnit, MissingMetric, ModelKey, Money, MoveUnit, NodeType, NodeValueType, NonNegativeF64Wire, PanelFrequency, PanelSpace, PathMode, PaymentCalculation, PaymentPriority, PaymentType, PeriodPlan, PiecewiseConstantCurve, PrepaymentPrice, RateConflictRule, RateSpec, RealEstateFinancing, RebalanceRule, RecipientType, RecoverySourceKind, RefinancingLimit, ReserveTarget, ReserveTargetSpec, ResidualContributionSource, ResultsMeta, RiskMeasure, RollupMethod, RoundingMode, Sampling, SamplingEndpointFlag, ScenarioPricingOverrides, SchemaVersion, ScoringModel, ScoringZone, SeasonalMode, SeedWire, Severity, ShiftMode, ShockBasis, SimmCreditSector, SimmRiskClass, SobolConstruction, StepDownTrigger, StochasticDiscountingBasis, StochasticProjectionMeasure, StochasticVolParameters, StructuredCreditPricingMode, SweepConflictRule, TableColumnData, TableColumnRole, Tenor, ThresholdSchedule, ThresholdSource, ThresholdTest, TraceEntry, TrancheCorrelationBinding, TrancheSeniority, TriggerConsequence, UnmatchedPolicy, UnmodelledReason, ValuationDetails, VarianceAmount, VolConstruction, VolInterpolationMode, VolModel, VolModelChoice, VolQuoteType, VolSurfaceAxis, WeightingMethod } from './part-0.js';
import type { AttributeFilter, AttributionMeta, CashFlowSchedule, CoverageRules, CoverageTestSpec, DividendEvent, FxPair, ProceedsSweepRule, RealEstateAsset, SabrParameterData, ScalarTimeSeries, StructuredCredit, ValuationProvenance } from './part-1.js';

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
   * Payment priority (1 = most senior, paid first).
   *
   * Optional wire field: `0` means unassigned (omitted on serialization) and
   * [`TrancheStructure::new`] ranks every tranche by structural seniority,
   * input order breaking ties. Positive values are persisted on the wire so
   * pari-passu structures sharing equal `payment_priority` round-trip
   * cleanly through JSON (Record 02 item 6).
   */
  payment_priority?: number;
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
   * Optional contractual maximum deposit per period into the principal
   * funding account (Record 13 item 4 / Record 07 item 4). Principal
   * collections above this cap overflow to the waterfall instead of being
   * trapped in the funding account. `None` captures all collected principal.
   */
  max_deposit_per_period?: Money | null;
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
 *
 * Seasoned deals can restore prior completed excess-spread history via
 * `excess_spread_history`, or restore an already-latched early-amortization
 * breach via `early_amortization_date` and `early_amortization_reason`
 * (Record 13 item 5).
 */
export interface EarlyAmortizationSpec {
  /**
   * Opening breach date when early amortization already triggered prior to
   * valuation; latches permanent early amortization from the start of the
   * simulation and anchors any post-early-amortization term-out rules.
   */
  early_amortization_date?: DateWire | null;
  /**
   * Opening breach reason recorded alongside `early_amortization_date`
   * (for example `"excess_spread_3m"` or `"cumulative_loss_threshold"`).
   */
  early_amortization_reason?: string | null;
  /**
   * Prior completed excess-spread observations, oldest first, carried into
   * the simulation to seed the trailing three-month window for seasoned
   * deals (Record 13 item 5).
   */
  excess_spread_history?: ExcessSpreadObservation[];
  /**
   * Cumulative-loss fraction (decimal, of the original pool balance) at or
   * above which the revolving period ends early and amortization begins.
   * `None` disables the loss test.
   */
  max_cumulative_loss?: number | null;
  /**
   * Annualized excess spread (decimal of the opening pool balance: pool
   * interest less debt coupons due, fees paid and net charge-offs) whose
   * three-month trailing average, once it falls below this floor, ends the
   * revolving period for good. `None` disables the excess-spread test.
   */
  min_excess_spread_3m?: number | null;
}
/**
 * Completed historical excess-spread observation for restoring a seasoned
 * deal's trailing three-month early-amortization window (Record 13 item 5).
 */
export interface ExcessSpreadObservation {
  /**
   * Realized annualized excess spread as a decimal fraction of the period's
   * opening pool balance (e.g. `0.025` for 2.5%).
   */
  annualized_rate: number;
  /**
   * Completed calendar months covered by this observation (must be positive,
   * e.g. `1.0` for a monthly period or `3.0` for a quarterly period).
   */
  months: number;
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
   * Whether the controlled-accumulation principal funding account is
   * included in the pool balance when resolving `FractionOfCurrent` reserve
   * targets (Record 10 item 3–4). Defaults to `true`.
   */
  include_funding_account_in_target?: boolean;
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
  attributes?: Attributes;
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
   * Also applied to every leg as defaults; a leg's own setting wins.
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
   * One strictly positive membership threshold per hierarchy level, in order.
   */
  per_level: number[];
}
/**
 * Explicit finite-difference magnitudes. A supplied ID overrides the asset
 * class. Custom factors always require an ID-specific magnitude.
 */
export interface BumpSizeConfig {
  /**
   * Basis points of hazard intensity for direct curves or CDS par spread
   * for quote replay and assignment-driven credit. The mapping selects the route.
   */
  credit_bp?: number | null;
  /**
   * Relative percent for equity and commodity prices (5 moves 80 to 84).
   */
  equity_pct?: number | null;
  /**
   * Relative percent for FX spot (1 multiplies spot by 1.01).
   */
  fx_pct?: number | null;
  /**
   * Positive finite magnitudes in the named factors' declared units.
   */
  overrides?: {
    [k: string]: number;
  };
  /**
   * Additive basis points for rates and CPI growth.
   */
  rates_bp?: number | null;
  /**
   * Additive volatility points (1 adds 0.01 to decimal sigma).
   */
  vol_points?: number | null;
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
   * Signed lender draw spread attribution, when applicable.
   */
  draw_spread_attribution?: number | null;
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
   * absent when matched accrued cashflows are unavailable.
   *
   * The deal-level stochastic result carries no per-tranche interest
   * flows, so accrued cannot be computed here and `clean_price` is
   * reported as `None` rather than copying `dirty_price`. Use
   * `tranche_metrics` when an accrued-adjusted clean price is required.
   */
  clean_price?: number | null;
  /**
   * Dirty price (percent of the sum of current tranche balances),
   * including accrued interest; absent when the current note balance is
   * not positive or the price has not been computed.
   *
   * This is the authoritative price: it is the present value of all future
   * cashflows from the valuation date, which by definition contains the
   * accrued portion of the next coupon. The face is the notes' current
   * balance, the same basis as the deterministic `dirty_price` metric,
   * so a deal whose notes total less than the pool prices near par rather
   * than at the note-to-pool ratio.
   */
  dirty_price?: number | null;
  /**
   * Discounting basis used to present-value simulated trajectories.
   */
  discounting_basis?: StochasticDiscountingBasis;
  /**
   * Mean over paths of the draw spread attribution when explicitly
   * requested (`compute_draw_spread_attribution = true`): the value to
   * the deal of its revolvers' simulated draws having been made at the
   * contractual margin instead of each reference path's fair spread.
   * Absent (`None`) when unrequested.
   */
  draw_spread_attribution?: Money | null;
  /**
   * Standard error of `draw_spread_attribution` in the NPV currency,
   * from the same independent estimators as `pv_std_error` (antithetic
   * pairs averaged); absent (`None`) when unrequested.
   */
  draw_spread_attribution_std_error?: number | null;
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
   * Projection measure under which collateral trajectories were simulated.
   */
  projection_measure?: StochasticProjectionMeasure;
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
   * Detachment point in percent of the capital structure (100 = most senior).
   */
  detach_pct: number;
  /**
   * This tranche's share of the deal's draw spread attribution when
   * requested: the mean over paths of its present value on the actual run
   * less that on the counterfactual run where revolver draws accrue at
   * their fair spread. Absent (`None`) when unrequested.
   */
  draw_spread_attribution?: Money | null;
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
   * the valuation date (100 = par); absent when the balance is zero or the
   * price has not been computed.
   */
  price_pct?: number | null;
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
  draw_spread_attribution: MoneyEstimate;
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
 * Versioned, namespaced extension map carried alongside the core config.
 *
 * Keys must match the `{crate}.{domain}.v{N}` pattern (one or more
 * dot-separated `snake_case` segments followed by a `v{N}` version segment,
 * e.g. `calibration.config.v1` or
 * `valuations.structured_credit.ytm.v1`). Deserialization rejects keys that
 * do not match, so obvious typos fail loudly instead of being silently
 * carried along.
 */
export interface ConfigExtensions {
  [k: string]: unknown;
}
/**
 * Controls for nearest-correlation PSD projection under
 * [`CovarianceStrategy::FullSampleRepaired`] and [`CovarianceStrategy::Ridge`].
 *
 * A computed negative pivot or nonzero residual in a discarded block triggers
 * projection. Both input and projected correlations require zero pivot tolerance.
 * The symmetric eigensolver uses binary64 machine epsilon and a 1,000-iteration
 * budget per projection step. Other numerical failures propagate directly.
 */
export interface CorrelationRepairConfig {
  /**
   * Maximum allowed Frobenius distance `||rho_repaired - rho_raw||_F`.
   */
  max_distance: number;
  /**
   * Maximum Higham alternating-projection iterations (must be `>= 1`).
   */
  max_iter: number;
  /**
   * Frobenius convergence tolerance in `(0, 1)`.
   */
  tol: number;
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
   * Original Pearson block when projection ran, flattened row-major in covariance
   * order restricted to positive standalone variances. This block failed PSD admission.
   */
  raw_active_correlation?: number[] | null;
  /**
   * Whether nearest-correlation PSD projection ran on the sample correlation matrix.
   */
  repair_applied: boolean;
  /**
   * Actual Frobenius projection distance `||rho_repaired - rho_raw||_F` when projection ran.
   */
  repair_distance?: number | null;
  /**
   * Admitted nearest-correlation iterate, in the same order as `raw_active_correlation`,
   * before conversion to covariance or any ridge addition.
   */
  repaired_active_correlation?: number[] | null;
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
  factor_ids: string[];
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
 * Explicit settings for one complete, aligned calibration panel.
 * No fitting, weighting, variance or covariance method is inferred.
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
  beta_shrinkage: BetaShrinkage;
  /**
   * Bucket-mean weighting on the declared panel.
   *
   * [`BucketWeighting::Dts`] requires [`super::inputs::CreditCalibrationInputs::spread_durations`].
   */
  bucket_weighting: BucketWeighting;
  /**
   * Nearest-correlation PSD projection limits and maximum distance cap.
   */
  correlation_repair: CorrelationRepairConfig;
  /**
   * Covariance assembly strategy.
   */
  covariance_strategy: CovarianceStrategy;
  /**
   * Registry calendar ID for Daily, including holidays and dated exceptions.
   * Required for Daily and absent for Monthly or Quarterly.
   */
  daily_calendar?: string | null;
  /**
   * Hierarchy specification (broadest → narrowest).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Per-level minimum-bucket-size thresholds.
   */
  min_bucket_size_per_level: BucketSizeThresholds;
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
  panel_frequency: PanelFrequency;
  /**
   * Issuer-beta classification policy.
   */
  policy: IssuerBetaPolicy;
  /**
   * Whether to differentiate the panel before peeling.
   */
  use_returns_or_levels: PanelSpace;
  /**
   * Vol-model choice for the per-factor variance forecast (sample or EWMA).
   */
  vol_model: VolModelChoice;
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
   * Eligible issuer count in this bucket before applying any folds.
   */
  member_count: number;
  /**
   * Bucket path before the fold-up (e.g. `"IG.EU.FIN"`).
   */
  original_bucket: string;
  /**
   * Human-readable reason for the fold-up (e.g. `"fewer than 5 issuers"`).
   */
  reason: string;
  /**
   * Elected minimum for this level, strictly larger than the observed count.
   */
  threshold: number;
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
   * Decimal spread levels at `as_of`, exactly equal to each issuer’s final panel observation.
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
   * A spread change uses its opening DTS. A level, including the anchor,
   * uses DTS on that observation date.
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
   * Nonblank source cut identifier shared by all aligned series (for example, "16:00 America/New_York").
   */
  observation_cut: string;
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
   * Nonblank source cut identifier shared by all aligned series (for example, "16:00 America/New_York").
   */
  observation_cut: string;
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
/**
 * Factor level values for a single hierarchy level at the calibration anchor date.
 */
export interface LevelAnchor {
  /**
   * Dimension identifier for this level.
   */
  dimension: HierarchyDimension;
  /**
   * Zero-based index of this level in [`CreditHierarchySpec::levels`].
   */
  level_index: number;
  /**
   * Factor level values keyed by dotted bucket path (e.g. `"IG.EU.FIN"`).
   *
   * `BTreeMap` for deterministic serialization order.
   */
  values: {
    [k: string]: number;
  };
}
/**
 * Serializable configuration bundle for constructing a factor-model workflow.
 *
 * The `factors` vector defines the canonical factor ordering. The covariance
 * matrix must use the same factor IDs and ordering, and the matching
 * configuration is expected to emit exposures against that same universe.
 */
export interface FactorModelConfig {
  /**
   * Finite-difference settings. Omit only for workflows without bumping,
   * such as storing the annual covariance of a calibration.
   */
  bump_config?: BumpSizeConfig | null;
  /**
   * Covariance matrix aligned to `factors`.
   */
  covariance: FactorCovarianceMatrix;
  /**
   * Factor definitions spanning the model universe.
   */
  factors: FactorDefinition[];
  /**
   * Finite nonnegative year fraction already represented by the covariance.
   */
  horizon_years: number;
  /**
   * Declarative dependency-to-factor matching configuration.
   */
  matching: MatchingConfig;
  /**
   * Risk measure used when aggregating factor sensitivities.
   */
  risk_measure: RiskMeasure;
  /**
   * Policy used when a dependency does not map to a configured factor.
   * `None` selects `Strict`, which fails the run. Select `Warn` explicitly
   * to continue with unmatched dependencies reported to the caller.
   */
  unmatched_policy?: UnmatchedPolicy | null;
}
/**
 * Factor covariance matrix with row-major storage.
 *
 * The factor ID order is part of the contract: row `i`, column `j`
 * corresponds to `factor_ids[i]` and `factor_ids[j]`.
 *
 * # Units contract
 *
 * Entries are **(co)variances of factor moves expressed in each
 * factor's canonical bump unit** — the same unit the sensitivity engines use
 * for deltas (see [`crate::BumpSizeConfig`] / [`crate::FactorType::bump_units`]):
 * basis points for rates/credit/inflation, percent for equity/commodity/FX,
 * vol points for volatility. With sensitivities `s` in P&L-per-canonical-unit
 * and `Σ` in canonical-unit², `sᵀΣs` gives P&L variance over the matrix horizon.
 * Credit calibration produces annual covariance. A forecast matrix already
 * covers the requested year fraction. The credit matching config carries
 * that fraction in `horizon_years` for the residual risk calculation.
 * Mixing conventions — e.g. a covariance in decimal² (`0.0001²` per bp²)
 * against per-bp sensitivities — mis-scales portfolio variance by `1e8`.
 * The credit calibrator produces matrices in this convention from the spread
 * panel's native units. A calibrated or forecast matrix carries the
 * originating coordinates and horizon through serialization. For external
 * matrices built with [`Self::new`], the caller declares the basis in the
 * enclosing [`crate::FactorModelConfig`] or [`crate::FactorBasis`].
 */
export interface FactorCovarianceMatrix {
  /**
   * Horizon (co)variances in row-major order, `n * n` entries, each in
   * its factors' canonical bump units squared. The matrix is symmetric, so
   * `data[i * n + j]` equals `data[j * n + i]`.
   */
  data: number[];
  /**
   * Unique, nonblank factor identifiers in the row and column order of `data`.
   */
  factor_ids: string[];
  /**
   * Matrix dimension. Equals `factor_ids.len()`.
   */
  n: number;
  /**
   * Present for model-produced covariance. External matrices take their
   * basis from the configuration or risk request.
   */
  origin?: FactorCovarianceOrigin | null;
}
/**
 * Financial coordinates attached by the producer of a covariance matrix.
 */
export interface FactorCovarianceOrigin {
  /**
   * Units of the ordered factor changes whose covariances are stored.
   */
  covariance_units: FactorCoordinate[];
  /**
   * Year fraction already represented by this matrix.
   */
  horizon_years: number;
}
/**
 * Complete definition of a risk factor.
 */
export interface FactorDefinition {
  /**
   * Optional free-form description.
   */
  description?: string | null;
  /**
   * Broad factor classification.
   */
  factor_type: FactorType;
  /**
   * Unique factor identifier.
   */
  id: string;
  /**
   * Mapping from factor move to market-data perturbation.
   */
  market_mapping: MarketMapping;
}
/**
 * A single matching rule from dependency and attribute filters to a factor.
 */
export interface MappingRule {
  /**
   * Instrument metadata filter.
   */
  attribute_filter: AttributeFilter;
  /**
   * Dependency-side filter.
   */
  dependency_filter: DependencyFilter;
  /**
   * Factor assigned when both filters match.
   */
  factor_id: string;
}
/**
 * Filters on an individual market dependency.
 */
export interface DependencyFilter {
  /**
   * Specific curve role that the dependency must match, when present.
   *
   * This is only evaluated for curve-like dependencies.
   */
  curve_type?: CurveType | null;
  /**
   * Dependency classification that the dependency must match, when present.
   */
  dependency_type?: DependencyType | null;
  /**
   * Exact dependency identifier that must match, when present.
   *
   * FX pairs use the canonical `BASE/QUOTE` form, for example `USD/EUR`.
   */
  id?: string | null;
}
/**
 * Declarative configuration for a dependency-scoped hierarchical matcher.
 */
export interface HierarchicalConfig {
  /**
   * Dependency filter applied before any tree traversal.
   */
  dependency_filter?: DependencyFilter;
  /**
   * Root of the attribute classification tree.
   */
  root: FactorNode;
}
/**
 * A node in a hierarchical factor classification tree.
 */
export interface FactorNode {
  /**
   * Child nodes representing more specific classifications.
   */
  children?: FactorNode[];
  /**
   * Factor assigned at this node when it is a valid classification level.
   */
  factor_id?: Id | null;
  /**
   * Filter that must match for this node to participate in traversal.
   */
  filter: AttributeFilter;
}
/**
 * Declarative configuration for a calibrated credit-hierarchy matcher.
 *
 * The matcher emits PC + per-level credit factors with calibrated betas
 * looked up from `issuer_betas`. `issuer_betas` must be unique by
 * `issuer_id`. `hierarchy` defines the level
 * ordering and dimension keys used to build factor IDs.
 */
export interface CreditHierarchicalConfig {
  /**
   * Dependency filter; defaults to "any credit-curve dependency".
   */
  dependency_filter?: DependencyFilter;
  /**
   * Hierarchy specification (level ordering and dimension keys).
   */
  hierarchy: CreditHierarchySpec;
  /**
   * Finite nonnegative year fraction already applied to the systematic
   * covariance. Portfolio risk applies it once to annual issuer variance.
   */
  horizon_years: NonNegativeF64Wire;
  /**
   * Issuer beta rows, sorted by `issuer_id`.
   */
  issuer_betas?: IssuerBetaRow[];
  /**
   * Explicitly authorized loadings for issuers outside the calibrated universe.
   */
  proxies?: {
    [k: string]: IssuerProxy;
  };
  /**
   * When true, absence of the issuer ID is a missing-tag error.
   * Otherwise a missing identity is unmatched.
   */
  require_issuer_id?: boolean;
}
/**
 * Per-issuer beta row in the calibrated artifact.
 *
 * Rows are stored sorted by `issuer_id` for wire stability: two calibrations
 * on identical inputs serialize to byte-identical JSON regardless of
 * iteration order inside the calibration loop.
 */
export interface IssuerBetaRow {
  /**
   * Value of the issuer's idiosyncratic adder at `as_of` (carry component).
   */
  adder_at_anchor: number;
  /**
   * Annualized idiosyncratic spread volatility in bp per square root year.
   */
  adder_vol_annualized: number;
  /**
   * Provenance of `adder_vol_annualized`.
   */
  adder_vol_source: AdderVolSource;
  /**
   * Applied loadings after optional shrinkage. Folded levels have zero
   * loading, and active `BucketOnly` factors have unit loading. Fitted
   * level slopes use centered OLS against the **leave-one-out** bucket
   * mean. The peel subtracts the applied loading times the **inclusive**
   * factor, retaining any intercept in the residual.
   */
  betas: IssuerBetas;
  /**
   * PC-regression fit statistics; `None` when `mode == BucketOnly`.
   */
  fit_quality?: FitQuality | null;
  /**
   * Unique issuer identifier (e.g. LEI or internal code).
   */
  issuer_id: Id;
  /**
   * Per-level regression fit statistics, aligned with `betas.levels`.
   *
   * `Some` where a per-level OLS fit ran (`IssuerBeta` mode, level not
   * folded, regressor not degenerate); `None` otherwise. Empty for
   * `BucketOnly` rows.
   */
  level_fit_quality: (FitQuality | null)[];
  /**
   * Applied loading decisions, generic first and then one per hierarchy level.
   */
  loadings: LoadingDecision[];
  /**
   * Resolved regression mode for this issuer.
   */
  mode: IssuerBetaMode;
  /**
   * Option-adjusted spread duration in **years** used for DTS weights.
   *
   * Calibration persists the caller-supplied duration. Decompose rebuilds
   * `DTS = spread_duration × current_spread_bp` when the artifact was
   * calibrated with [`BucketWeighting::Dts`].
   * DTS requires a positive duration. Equal weights preserve a supplied
   * duration and report `None` when no duration was observed.
   */
  spread_duration?: number | null;
  /**
   * Taxonomy tags used to assign the issuer to hierarchy buckets.
   */
  tags: IssuerTags;
}
/**
 * Factor beta loadings for a single issuer.
 *
 * `pc` is the loading on the generic (PC) factor.
 * `levels[i]` is the loading on the bucket factor at hierarchy level `i`.
 *
 * Consult the ordered loading decisions for provenance. A fitted zero
 * and a skipped hierarchy level both have zero systematic exposure.
 */
export interface IssuerBetas {
  /**
   * Betas on each hierarchy-level factor, in spec order.
   */
  levels: number[];
  /**
   * Beta on the generic credit PC factor.
   */
  pc: number;
}
/**
 * Regression quality statistics for a single issuer.
 *
 * Only present for `IssuerBeta` mode; `None` for `BucketOnly`.
 */
export interface FitQuality {
  /**
   * Number of aligned observations used in the regression.
   */
  n_obs: number;
  /**
   * Application R², one minus the ratio of residual squared errors to centered
   * response sum of squares. It can be negative. A constant response reports zero.
   */
  r_squared: number;
  /**
   * Root mean square of the applied through-origin peel residual
   * `y − β x` in basis points in the selected peel space. At a bucket,
   * `x` is its inclusive factor, even though fitting excludes this issuer.
   */
  residual_std: number;
}
/**
 * One loading selection in generic-then-hierarchy order.
 */
export interface LoadingDecision {
  /**
   * Available fit pairs, zero for decisions without a regression sample.
   */
  aligned_count: number;
  /**
   * Final dimensionless factor coefficient.
   */
  applied: number;
  /**
   * Centered OLS slope before shrinkage, present only for a fit.
   */
  raw_slope?: number | null;
  /**
   * Identification failure for an authorized unit proxy.
   */
  reason?: string | null;
  /**
   * Origin of the applied coefficient.
   */
  source: BetaSource;
}
/**
 * Explicit authorization to include a previously uncalibrated issuer.
 */
export interface IssuerProxy {
  /**
   * Finite applied loadings on the declared factor basis.
   */
  betas: IssuerBetas;
  /**
   * Nonblank provenance of the authorization.
   */
  source: string;
  /**
   * Sourced positive spread duration in years, required for DTS snapshots.
   */
  spread_duration?: number | null;
  /**
   * Complete hierarchy assignment for the proxy.
   */
  tags: IssuerTags;
}
/**
 * Embedded time series of factor levels or moves in bp, in the elected peel space.
 *
 * These are the official series for rebuilding vol/correlation and for
 * historical-simulation factor P&L. Every date is a real observation
 * (no `None → 0.0` holes). Under [`PanelSpace::Returns`]
 * the stored values are already period moves; under
 * [`PanelSpace::Levels`]
 * they are peeled levels and must be first-differenced before vol or P&L.
 *
 * `BTreeMap<FactorId, Vec<f64>>` for deterministic serialization. All value
 * vectors must have the same length as `dates`.
 */
export interface FactorHistories {
  /**
   * Ordered sequence of observation dates (aligned with value vectors).
   */
  dates: DateWire[];
  /**
   * Factor return series keyed by factor ID.
   *
   * Each vector must have `dates.len()` entries.
   */
  values: {
    [k: string]: number[];
  };
}
/**
 * Complete vol state for all factors and all issuers at the calibration date.
 *
 * Records the annual variance on the final systematic covariance diagonal
 * and the annual issuer residual variance. Standalone marginal estimates
 * before regularization belong to [`CovarianceCalibrationDiagnostics`].
 */
export interface VolState {
  /**
   * Final annual variance in bp² for each systematic factor. The tag records
   * the elected marginal estimator, even when Ridge or Ledoit-Wolf changes the variance.
   *
   * Keys are factor IDs from [`crate::FactorModelConfig`].
   * `BTreeMap` for deterministic serialization order.
   */
  factors: {
    [k: string]: VolModel;
  };
  /**
   * Idiosyncratic vol model for each issuer.
   *
   * `BTreeMap` for deterministic serialization order.
   */
  idiosyncratic: {
    [k: string]: VolModel;
  };
}
/**
 * Serializable state for credit index data.
 *
 * Instead of serializing `Arc<Curve>` directly, we store curve IDs that
 * reference curves present in the `MarketContextState`.
 */
export interface CreditIndexState {
  /**
   * ID of the base correlation curve (must exist in context curves)
   */
  base_correlation_curve_id: string;
  /**
   * Explicit anonymous or named exposure inputs.
   */
  composition: CreditCompositionState;
  /**
   * Exact dated numeric or fitted correlation sources for tranches of this index.
   */
  correlation_bindings?: TrancheCorrelationBinding[];
  /**
   * Unique identifier for this credit index
   */
  id: string;
  /**
   * ID of the index hazard curve (must exist in context curves)
   */
  index_credit_curve_id: string;
}
/**
 * Detailed attribution for cross-factor interaction terms.
 */
export interface CrossFactorDetail {
  /**
   * P&L by human-readable factor-pair label.
   */
  by_pair?: {
    [k: string]: Money;
  };
  /**
   * Total cross-factor P&L across all populated pairs.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * An ordered `base/quote` currency pair parsed from host text.
 *
 * [`FromStr`](std::str::FromStr) accepts the slash form `"EUR/USD"` and the
 * six-letter compact form `"EURUSD"`. Each half parses with [`Currency`]'s
 * case-insensitive, non-trimming parser, so a bad half reports the code it
 * rejected. Orientation is kept: a quote on the pair means
 * `1 base = rate quote`.
 */
export interface CurrencyPair {
  /**
   * Base (from) currency: one unit of it is worth `rate` quote units.
   */
  base: Currency;
  /**
   * Quote (to) currency in which the rate is expressed.
   */
  quote: Currency;
}
/**
 * Policy mapping that determines decimal places for each currency at ingest/output.
 *
 * The policy stores currency-specific overrides only.
 */
export interface CurrencyScalePolicy {
  /**
   * Explicit currency overrides, each within Decimal's supported 0..=28 scale.
   */
  overrides: {
    [k: string]: number;
  };
}
/**
 * Parameters of [`ForecastSpec::CurvePct`].
 */
export interface CurvePctParams {
  /**
   * Growth rate per forecast period as decimals, one per period in order.
   */
  curve: number[];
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
 * One structured finding produced while loading a persisted artifact.
 *
 * Field names and enum representations are a persisted JSON contract. Unknown
 * fields are rejected during deserialization.
 */
export interface Diagnostic {
  /**
   * Version found in the payload, when one was present.
   */
  actual_version?: number | null;
  /**
   * Canonical artifact digest, including its algorithm prefix, when available.
   */
  artifact_hash?: string | null;
  /**
   * Stable machine-readable code, such as `"contract/version-unsupported"`.
   */
  code: string;
  /**
   * Stable persisted contract identifier, when the finding is contract-specific.
   */
  contract?: string | null;
  /**
   * Version expected by the loader, when version context is available.
   */
  expected_version?: number | null;
  /**
   * Instrument identifier associated with the finding, when available.
   */
  instrument_id?: string | null;
  /**
   * Human-readable explanation with source details such as parse line and column.
   */
  message: string;
  /**
   * Loading stage that produced the finding.
   */
  phase: LoadPhase;
  /**
   * JSON Pointer locating the finding in the source document, when known.
   */
  pointer?: string | null;
  /**
   * Portfolio-position identifier associated with the finding, when available.
   */
  position_id?: string | null;
  /**
   * Storage revision identifier associated with the artifact, when available.
   */
  revision_id?: string | null;
  /**
   * Whether the finding is fatal or recoverable.
   */
  severity: Severity;
}
/**
 * Parameters of [`ForecastSpec::Normal`] and [`ForecastSpec::LogNormal`].
 */
export interface DistributionParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Mean shock per period, as the method applies it.
   */
  mean: number;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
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
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
}
/**
 * Validated distributions for one security, share basis and currency.
 */
export interface DividendSchedule {
  currency: Currency;
  events: DividendEvent[];
  id: Id;
  share_basis: string;
  underlying: Id;
}
/**
 * Downturn LGD adjuster.
 */
export interface DownturnLgd {
  method: DownturnMethod;
}
/**
 * A position subject to the Default Risk Charge.
 *
 * Per MAR22.9, gross JTD for a position is:
 *
 * ```text
 * long:  gross = max(LGD * notional + P&L, 0)
 * short: gross = min(LGD * notional + P&L, 0)
 * ```
 *
 * where the `P&L` term captures any mark-to-market adjustment already
 * reflected in the trading-book valuation (e.g. an underwater long bond
 * has a small negative `P&L` that reduces the exposed JTD). `jtd_amount`
 * represents the signed *notional* (positive = long, negative = short);
 * `FrtbSbaEngine` multiplies by [`DrcSeniority`]
 * LGD and then applies the `pnl_adjustment` and the sign-preserving floor.
 */
export interface DrcPosition {
  /**
   * Issuer identifier.
   */
  issuer: string;
  /**
   * Signed JTD *notional* (positive = long, negative = short). Does
   * **not** include the LGD multiplier — `FrtbSbaEngine` applies LGD.
   * It is not the pricing metric `jump_to_default`, a P&L after recovery.
   */
  jtd_amount: number;
  /**
   * Residual contractual maturity in years; scaled into [0.25, 1.0] for JTD.
   * Cash equities use the elected three-month or greater-than-one-year horizon.
   */
  maturity_years: number;
  /**
   * Mark-to-market / P&L adjustment from MAR22.9. Default 0. Add a
   * negative value for a long position with unrealised loss so the
   * gross JTD is correctly floored at zero when the mark-down already
   * exceeds `LGD * notional`.
   */
  pnl_adjustment?: number;
  /**
   * Credit rating bucket (1-based per FRTB specification).
   */
  rating_bucket: number;
  /**
   * Sector for DRC bucket assignment.
   */
  sector: DrcSector;
  /**
   * Seniority for LGD determination.
   */
  seniority: DrcSeniority;
}
/**
 * Exact inputs for replay of a pointwise Dupire extraction.
 */
export interface DupireInputs {
  forwards: number[];
  /**
   * @minItems 4
   * @maxItems 4
   */
  region: [number, number, number, number];
  sigma_strikes?: number | null;
  surface: VolSurface;
  wing_policy: ImpliedWingPolicy;
}
/**
 * Volatility surface defined on an expiry × secondary-coordinate grid.
 *
 * Internally stores annual volatilities in row-major order as a boxed slice.
 */
export interface VolSurface {
  construction?: VolConstruction | null;
  /**
   * Additive displacements in forward/strike units, one per expiry for shifted Black quotes.
   */
  displacements?: number[] | null;
  /**
   * Strictly positive option expiry times in years.
   */
  expiries: number[];
  /**
   * Optional calibration clock mapping calendar dates to source expiry year fractions.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Marks a flat surface: its one stored node (expiry 1, secondary
   * coordinate 1) is the volatility at every expiry and every strike or
   * tenor. Written only when true; a surface without it is an observed grid.
   */
  flat?: boolean;
  /**
   * Surface identifier.
   */
  id: string;
  /**
   * Interpolation contract.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Quote convention.
   */
  quote_type: VolQuoteType;
  /**
   * Semantic meaning of the secondary axis.
   */
  secondary_axis: VolSurfaceAxis;
  /**
   * Secondary-axis coordinates (absolute strikes or positive underlying tenors).
   */
  secondary_values: number[];
  /**
   * Volatility values in row-major order.
   */
  vols_row_major: number[];
}
/**
 * SABR volatility cube on an expiry x tenor grid.
 *
 * Each grid node stores a [`SabrParameterData`] and a forward rate. The
 * interpolation mode records how a models-layer evaluator should combine
 * nodes; core performs structural validation only.
 */
export interface VolCube {
  /**
   * Option expiries in years, strictly increasing. Indexes the first axis.
   */
  expiries: number[];
  expiry_clock?: VolatilityClock | null;
  /**
   * Row-major: forwards[expiry_idx * n_tenors + tenor_idx]
   */
  forwards: number[];
  /**
   * Identifier the cube is registered and looked up under.
   */
  id: string;
  /**
   * How volatilities are interpolated between the cube's grid points.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Row-major: params[expiry_idx * n_tenors + tenor_idx]
   */
  params: SabrParameterData[];
  /**
   * Underlying swap tenors in years, strictly increasing. Indexes the
   * second axis.
   */
  tenors: number[];
}
/**
 * Explicit day-count clock translating calendar expiry dates into year fractions
 * relative to a surface or cube reference date.
 *
 * Market data objects such as [`FxDeltaVolSurface`](crate::market_data::surfaces::FxDeltaVolSurface)
 * attach an optional `VolatilityClock` so downstream pricers can validate that
 * the surface anchor matches `as_of` and bridge between instrument day-counts
 * and surface variance time without silently assuming a day-count convention.
 */
export interface VolatilityClock {
  /**
   * Owned, canonicalized day-count context parameters.
   */
  context?: DayCountContextState;
  /**
   * Day-count convention used to measure expiry times from `reference_date`.
   */
  day_count: DayCount;
  /**
   * Valuation reference date anchored to year fraction `0.0`.
   */
  reference_date: DateWire;
}
/**
 * Delta-quoted FX volatility surface.
 *
 * Stores market-standard FX vol quotes (ATM DNS, 25-delta risk-reversal,
 * 25-delta arithmetic smile butterfly, optional 10-delta wings) together with
 * an explicit currency pair and optional [`VolatilityClock`]. Models-layer
 * functions perform delta conversion and volatility evaluation.
 *
 * The quote profile is fixed: wing deltas are premium-unadjusted forward
 * deltas (`Delta_call = N(d1)`), the ATM strike is the forward delta-neutral
 * straddle, and butterflies are arithmetic smile butterflies
 * (`BF = 0.5 * (sigma_call + sigma_put) - sigma_ATM`). Quotes in another
 * convention must be converted before construction.
 */
export interface FxDeltaVolSurface {
  /**
   * Positive ATM delta-neutral-straddle volatilities per expiry (decimal).
   */
  atm_vols: number[];
  /**
   * Optional 10-delta arithmetic smile butterflies per expiry; must be paired with `rr_10d`.
   */
  bf_10d?: number[] | null;
  /**
   * 25-delta arithmetic smile butterflies per expiry (decimal).
   */
  bf_25d: number[];
  /**
   * Strictly increasing positive expiry times in years.
   */
  expiries: number[];
  /**
   * Optional volatility clock translating calendar expiry dates into numeric expiry times.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Unique non-empty surface identifier.
   */
  id: Id;
  /**
   * Currency pair (`base/quote`) whose forward is expressed in quote units per base unit.
   */
  pair: CurrencyPair;
  /**
   * Optional 10-delta risk reversals per expiry; must be paired with `bf_10d`.
   */
  rr_10d?: number[] | null;
  /**
   * 25-delta risk reversals per expiry (`sigma_call - sigma_put`, decimal).
   */
  rr_25d: number[];
}
/**
 * Claim of a creditor outside the group. It needs a lien or an obligor.
 */
export interface EntityClaim {
  /**
   * Allowed amount: principal, accrued interest and fees.
   */
  amount: Money;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Pools pledged to the claim, in the order they pay it.
   */
  liens?: ClaimLien[];
  /**
   * Borrowers and guarantors, in the order they pay it.
   */
  obligors?: ClaimObligor[];
}
/**
 * Cash of one entity. What it has and receives is exactly what it pays, the
 * surplus included.
 */
export interface EntityOutcome {
  /**
   * Administrative cost paid. Below the input when the entity has too little.
   */
  administrative_cost: Money;
  /**
   * Its own assets plus what its pools did not need for liens.
   */
  assets: Money;
  /**
   * Entity identifier.
   */
  id: string;
  /**
   * Paid on intercompany claims.
   */
  paid_intercompany: Money;
  /**
   * Paid from general assets to creditors outside the group.
   */
  paid_to_creditors: Money;
  /**
   * Received from subsidiaries and on intercompany claims.
   */
  received: Money;
  /**
   * Surplus passed to the owner.
   */
  surplus: Money;
}
/**
 * Recoveries of claims on a group of legal entities.
 */
export interface EntityRecovery {
  /**
   * One row per claim, in input order.
   */
  claims: ClaimRecovery[];
  /**
   * Assets of all entities plus pools after haircut.
   */
  distributable_value: Money;
  /**
   * One row per entity, in input order.
   */
  entities: EntityOutcome[];
  /**
   * One row per intercompany claim, in input order.
   */
  intercompany: IntercompanyRecovery[];
  /**
   * Surplus paid to owners outside the group.
   */
  outside_equity: Money;
  /**
   * Paid to all claims.
   */
  total_recovered: Money;
}
/**
 * Payment on one intercompany claim.
 */
export interface IntercompanyRecovery {
  /**
   * Amount owed.
   */
  amount: Money;
  /**
   * Intercompany claim identifier.
   */
  id: string;
  /**
   * Amount paid.
   */
  recovered: Money;
}
/**
 * Declared financial basis of two matrices in their common factor-ID order.
 */
export interface FactorBasis {
  /**
   * Coordinates whose changes produced the covariance.
   */
  covariance_units: FactorCoordinate[];
  /**
   * Finite nonnegative years already represented by the supplied covariance.
   */
  horizon_years: number;
  /**
   * Currency of all monetary position sensitivities.
   */
  reporting_currency: Currency;
  /**
   * Denominators of the monetary sensitivity columns.
   */
  sensitivity_units: FactorCoordinate[];
}
/**
 * Contribution of a single factor to portfolio risk.
 *
 * See [`RiskDecomposition`] for the sign convention applied to each field.
 */
export interface FactorContribution {
  /**
   * Absolute contribution of the factor to the chosen risk measure.
   * Sign follows the measure's convention.
   */
  absolute_risk: number;
  /**
   * Identifier of the factor being reported.
   */
  factor_id: string;
  /**
   * Marginal sensitivity of portfolio risk to the factor, or `None` for
   * transformed measures (`Volatility`, `VaR`, `ExpectedShortfall`) when total
   * portfolio risk is verified zero. For `Variance`, `2 * (Σ b)_j` remains
   * defined (`Some`) even at zero portfolio variance.
   */
  marginal_risk?: number | null;
  /**
   * Contribution expressed as a share of total portfolio risk, or `None`
   * when total portfolio risk is verified zero. A diversifier has a
   * negative share, even if all position weights are positive.
   */
  relative_risk?: number | null;
  /**
   * Signed variance allocation before applying the requested measure.
   */
  variance_contribution: VarianceAmount;
  /**
   * Derivative of variance with respect to portfolio exposure, twice the linear product.
   */
  variance_derivative: VarianceAmount;
}
/**
 * Parameters of [`ForecastSpec::FadeToTarget`].
 */
export interface FadeToTargetParams {
  /**
   * Periods to close half the gap; required for, and legal only with, the exponential shape.
   */
  half_life?: number | null;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Path to the target; defaults to linear.
   */
  shape: ForecastFadeShape;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
  /**
   * Terminal level, in the line's base units.
   */
  target: number;
}
/**
 * Top-level financial model specification.
 *
 * This is the wire format for a complete financial statement model.
 * It can be serialized to/from JSON for storage and interchange.
 *
 * Period order in [`FinancialModelSpec::periods`] defines the evaluation timeline:
 * engines iterate periods in this sequence when resolving dependencies and rolling
 * windows.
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
  periods: PeriodPlan;
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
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
    [k: string]: DateWire;
  };
  /**
   * Forecast specification (for Mixed nodes)
   */
  forecast?: ForecastSpec | null;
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
  node_id: Id;
  /**
   * Node computation type
   */
  node_type: NodeType;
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
    [k: string]: AmountOrScalar;
  } | null;
  /**
   * Where clause for conditional evaluation (optional)
   */
  where_text?: string | null;
}
/**
 * Parameters of [`ForecastSpec::GrowthPct`].
 */
export interface GrowthPctParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Growth per period as a decimal: 0.03 = 3%.
   */
  rate: number;
  /**
   * Level at the opening of the forecast suffix, in the series' own units.
   * When omitted, the value of the slot immediately before the suffix is
   * the base.
   */
  start?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Override`].
 */
export interface OverrideParams {
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Exact levels by period id, in the line's base units; other periods carry forward.
   */
  overrides: {
    [k: string]: number;
  };
}
/**
 * Parameters of [`ForecastSpec::TimeSeries`].
 */
export interface TimeSeriesParams {
  /**
   * Level smoothing in (0, 1); required for the exponential method.
   */
  alpha?: number | null;
  /**
   * Trend smoothing in (0, 1); required for the exponential method.
   */
  beta?: number | null;
  /**
   * At least two observations in the line's base units, oldest first,
   * from consecutive reporting slots of the model's frequency; the last
   * one is the slot that ends where the forecast opens.
   */
  historical: number[];
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Trend model; required.
   */
  method: ForecastTrendMethod;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Trend damping in (0, 1]; legal only with the exponential method.
   */
  phi?: number | null;
  /**
   * Averaging window in periods; required for the moving-average method.
   */
  window?: number | null;
}
/**
 * Parameters of [`ForecastSpec::Seasonal`].
 */
export interface SeasonalParams {
  /**
   * Trend growth per period as a decimal: 0.03 = 3%; defaults to none.
   */
  growth?: number | null;
  /**
   * Observations in the line's base units, oldest first; at least two full cycles.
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
   * How the seasonal pattern combines with the trend.
   */
  mode: SeasonalMode;
  /**
   * Periods per seasonal cycle.
   */
  season_length: number;
}
/**
 * Parameters of [`ForecastSpec::MeanReverting`].
 */
export interface MeanRevertingParams {
  /**
   * Correlation with `correlation_with`, in [-1, 1]; Monte Carlo evaluation only.
   */
  correlation?: number | null;
  /**
   * Node whose shocks this one correlates with; Monte Carlo evaluation only.
   */
  correlation_with?: string | null;
  /**
   * Long-run level the process reverts to, in the line's base units.
   */
  long_run_mean: number;
  /**
   * Upper bound clamped onto generated values, in the line's base units.
   */
  max?: number | null;
  /**
   * Lower bound clamped onto generated values, in the line's base units.
   */
  min?: number | null;
  /**
   * Fraction of the gap closed each period, a decimal in (0, 1].
   */
  reversion_speed: number;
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
  /**
   * Standard deviation of the shock per period; non-negative.
   */
  std_dev: number;
}
/**
 * Rounding policy, numerical tolerance and versioned extension sections supplied to a calculation.
 */
export interface FinstackConfig {
  /**
   * Optional module-specific configuration sections (versioned, namespaced keys).
   *
   * Keys follow `{crate}.{domain}.v{N}`, e.g., `calibration.config.v1`.
   * Values are validated by the owning crate's strict serde schema.
   */
  extensions?: ConfigExtensions;
  /**
   * Detailed rounding policy (ingest/output scales by currency).
   */
  rounding: RoundingPolicy;
}
/**
 * Full rounding policy used at IO boundaries and normalization steps.
 */
export interface RoundingPolicy {
  ingest_scale: CurrencyScalePolicy;
  /**
   * Required whenever the ingest map has any entries.
   */
  mode?: RoundingMode | null;
  output_scale: CurrencyScalePolicy;
}
/**
 * Forward variance curve ξ₀(t) for rough volatility models.
 *
 * Represents `ξ₀(t) = E^Q[V_t | F₀]`, expected instantaneous variance under
 * the consuming model's pricing measure. Values are supplied or calibrated by
 * the caller. The integral sets the model's expected accumulated variance.
 *
 * Differencing ATM implied total variance is an optional proxy, not an exact
 * variance-swap bootstrap. This type interpolates the supplied curve; it does
 * not perform market calibration.
 */
export interface ForwardVarianceCurve {
  /**
   * Interpolation contract used by the constructor.
   */
  interpolation: Interpolation;
  /**
   * Point times or interval ends (strictly increasing year fractions).
   */
  times: number[];
  /**
   * Point samples or constant interval variances (all nonnegative).
   */
  values: number[];
}
/**
 * FRTB sensitivity inputs organized by risk class.
 */
export interface FrtbSensitivities {
  base_currency: Currency;
  commodity_curvature?: [string, number, number, number][];
  commodity_delta?: [string, number, string, string, number][];
  commodity_vega?: [string, number, string, number][];
  csr_nonsec_curvature?: [string, number, number, number][];
  csr_nonsec_delta?: [string, number, string, string, number][];
  csr_nonsec_vega?: [string, number, string, number][];
  csr_sec_ctp_curvature?: [string, number, number, number][];
  csr_sec_ctp_delta?: [string, number, string, string, number][];
  csr_sec_ctp_vega?: [string, number, string, number][];
  csr_sec_nonctp_curvature?: [string, number, number, number][];
  csr_sec_nonctp_delta?: [string, number, string, string, number][];
  csr_sec_nonctp_vega?: [string, number, string, number][];
  drc_positions?: DrcPosition[];
  equity_curvature?: [string, number, number, number][];
  equity_delta?: [string, number, number][];
  equity_repo_delta?: [string, number, number][];
  equity_vega?: [string, number, string, number][];
  fx_curvature?: [Currency, Currency, number, number][];
  fx_delta?: [Currency, Currency, number][];
  fx_vega?: [Currency, Currency, string, number][];
  girr_curvature?: [Currency, number, number][];
  girr_delta?: [Currency, Id, string, number][];
  girr_inflation_delta?: [Currency, number][];
  girr_vega?: [Currency, string, string, number][];
  girr_xccy_basis_delta?: [Currency, number][];
  rrao_exotic_notionals?: RraoPosition[];
}
/**
 * A position subject to the Residual Risk Add-On.
 *
 * RRAO applies to exotic instruments whose risks are not adequately
 * captured by the delta/vega/curvature framework -- instruments with
 * gap risk, correlation risk, or behavioral risk.
 */
export interface RraoPosition {
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Whether the instrument bears exotic underlying risk (1.0% weight)
   * or other residual risk (0.1% weight).
   */
  is_exotic: boolean;
  /**
   * Gross notional amount.
   */
  notional: number;
}
/**
 * A projected base-case breach or stochastic probability alert.
 */
export interface FutureBreach {
  /**
   * Test date of the breach or alert.
   */
  breach_date: DateWire;
  /**
   * Modeled marginal breach probability (`None` if non-positive/indeterminate).
   */
  breach_probability?: number | null;
  /**
   * Standard error associated with `breach_probability`.
   */
  breach_probability_stderr?: number | null;
  /**
   * Effective-threshold-aligned description on `breach_date`.
   */
  covenant_description: string;
  /**
   * Stable covenant instance identifier.
   */
  covenant_id: string;
  /**
   * Relative headroom when representable.
   */
  headroom?: number | null;
  /**
   * Overflow indicator when headroom calculation overflowed.
   */
  headroom_overflow?: HeadroomOverflow | null;
  /**
   * Signed absolute headroom when representable.
   */
  headroom_raw?: CovenantValue | null;
  /**
   * Non-empty reasons this record was included in the breach alert list.
   */
  inclusion_reasons: BreachInclusionReason[];
  /**
   * Indeterminate reason when contractual-breach election triggered the breach.
   */
  indeterminate_reason?: IndeterminateReason | null;
  /**
   * Outcome of the base-case assessment on `breach_date`.
   */
  outcome: CovenantOutcome;
  /**
   * Projected metric value when numerically assessed.
   */
  projected_value?: CovenantValue | null;
  /**
   * Monte Carlo endpoint flag when applicable.
   */
  sampling_endpoint_flag?: SamplingEndpointFlag | null;
  /**
   * Effective threshold on `breach_date`.
   */
  threshold: CovenantValue;
  /**
   * Source of `threshold`.
   */
  threshold_source: ThresholdSource;
}
/**
 * Geometric Brownian Motion parameters.
 */
export interface GbmParams {
  /**
   * Dividend/foreign rate (annual)
   */
  q: number;
  /**
   * Risk-free rate (annual)
   */
  r: number;
  /**
   * Volatility (annual)
   */
  sigma: number;
}
/**
 * A single node within [`MarketDataHierarchy`].
 *
 * Nodes can contain tags (key-value pairs for filtering), ordered child entries,
 * and typed [`MarketDataTarget`] associations.
 */
export interface HierarchyNode {
  /**
   * Ordered child entries at this level.
   */
  children?: HierarchyNodeEntry[];
  /**
   * Metadata tags for tag-filter selection.
   */
  tags?: {
    [k: string]: string;
  };
  /**
   * Typed market-data targets stored directly at this node in authored order.
   */
  targets?: MarketDataTarget[];
}
/**
 * Named child or root entry preserving authored sequence order at a hierarchy level.
 */
export interface HierarchyNodeEntry {
  /**
   * Exact node segment name at this hierarchy level.
   */
  name: string;
  /**
   * Node metadata tags, child entries, and typed market-data associations.
   */
  node: HierarchyNode;
}
/**
 * Validated Hull-White one-factor process parameters.
 */
export interface HullWhite1FParams {
  kappa: number;
  theta_curve: number[];
  theta_times: number[];
  volatility: PiecewiseConstantCurve;
  [k: string]: unknown;
}
/**
 * Validated constant-parameter Hull-White one-factor model.
 */
export interface HullWhiteCalibrationParams {
  kappa: number;
  sigma: number;
}
/**
 * Validated Hurst exponent H ∈ (0, 1).
 *
 * The Hurst exponent determines the roughness of fractional Brownian motion:
 *
 * - H < 0.5 — rough (anti-persistent increments)
 * - H = 0.5 — standard Brownian motion
 * - H > 0.5 — more regular paths with persistent increments
 */
export interface HurstExponent {
  h: number;
}
/**
 * One-way IM collateral account after applying the CSA's allocated threshold.
 */
export interface ImCollateralResult {
  /**
   * Existing nonnegative collateral balance in this one-way IM account.
   */
  current_collateral: Money;
  /**
   * Gross model IM after MPOR adjustment, before contractual thresholds.
   */
  gross_initial_margin: Money;
  /**
   * Target collateral balance, max(gross IM minus allocated CSA threshold, 0).
   */
  required_collateral: Money;
  /**
   * True requires separate custody with no reuse to satisfy VM obligations.
   */
  segregated: boolean;
  /**
   * Signed transfer: positive posts additional IM, negative returns excess.
   * Absolute transfers strictly below MTA are zero; equality triggers transfer.
   */
  transfer: Money;
}
/**
 * One expected-release schedule assumption for a monthly CPI/RPI reference period.
 */
export interface InflationExpectedRelease {
  /**
   * Scheduled or expected release date on or after `reference_month`.
   */
  expected_release: DateWire;
  /**
   * Inclusive date on or before the snapshot `knowledge_date` when this release assumption was known.
   */
  known_on: DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: DateWire;
}
/**
 * Immutable monthly CPI/RPI observation snapshot at an explicit knowledge date `K`.
 *
 * Stores strictly ordered, unique first-of-month [`InflationObservation`] records
 * whose `available_on` satisfies `reference_month <= available_on <= knowledge_date`,
 * together with distinct [`InflationExpectedRelease`] assumptions (`known_on <= knowledge_date`).
 * Empty histories are valid (allowing projection-only markets with release metadata).
 *
 * Lookups ([`get_observation`](Self::get_observation) and
 * [`qualified_monthly_observation`](Self::qualified_monthly_observation)) are exact
 * by canonical first-of-month key and perform no lag, interpolation, carry, or
 * seasonal adjustment.
 */
export interface InflationIndex {
  /**
   * Distinct strictly ascending monthly expected-release schedule assumptions.
   */
  expected_releases?: InflationExpectedRelease[];
  /**
   * Unique identifier.
   */
  id: string;
  /**
   * Inclusive end-of-day snapshot knowledge cutoff date `K`.
   */
  knowledge_date: DateWire;
  /**
   * Strictly ascending canonical monthly fixing observations.
   */
  observations: InflationObservation[];
  series: InflationSeries;
}
/**
 * One published monthly CPI/RPI fixing record inside an [`InflationIndex`] snapshot.
 */
export interface InflationObservation {
  /**
   * Inclusive end-of-day availability date for this selected observation version.
   */
  available_on: DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: DateWire;
  /**
   * Published finite, strictly positive index level.
   */
  value: number;
}
/**
 * Versioned envelope for JSON instrument definitions.
 */
export interface InstrumentEnvelope {
  /**
   * The instrument definition
   */
  instrument: InstrumentJson;
  /**
   * Required v1 instrument contract marker.
   */
  schema: InstrumentSchema;
}
/**
 * Loan from one entity of the group to another.
 */
export interface IntercompanyClaim {
  /**
   * Amount owed.
   */
  amount: Money;
  /**
   * Entity that owes it.
   */
  borrower: string;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Entity that is owed the money.
   */
  lender: string;
  /**
   * Rank at the borrower, on the same scale as [`ClaimObligor::rank`].
   */
  rank: number;
}
/**
 * Local volatility surface `σ_loc(T, K)` on a rectangular expiry-by-strike
 * grid. Explicit and pointwise grids interpolate bilinearly. Premium-calibrated
 * rows are constant across each preceding tenor interval and linear in strike.
 * Outside the grid only an explicit flat policy extends the nearest boundary.
 *
 * # Invariants
 *
 * - Expiries and strikes are finite and strictly increasing; expiries are
 *   non-negative and strikes positive.
 * - There is one finite, non-negative local volatility per grid node, stored
 *   row-major with the expiry as the slow axis.
 *
 * Deserialization enforces the same invariants.
 */
export interface LocalVolSurface {
  /**
   * Calibration carry basis indexed by time: inception spot followed by one outright forward per tenor.
   */
  calibration_forwards?: number[] | null;
  /**
   * Original implied quotes, forward association and query choices.
   */
  dupire?: DupireInputs | null;
  /**
   * Expiry axis in years, strictly increasing and non-negative.
   */
  expiries: number[];
  /**
   * Source and time interpolation policy.
   */
  kind: LocalVolGridKind;
  /**
   * Local volatilities as annualized decimals, finite and non-negative,
   * row-major: `local_vols[expiry_index * strikes.len() + strike_index]`.
   */
  local_vols: number[];
  /**
   * Strike axis in price units of the underlying, strictly increasing and
   * positive.
   */
  strikes: number[];
}
/**
 * Complete serializable state of a MarketContext.
 *
 * Provides a stable, versioned snapshot of all market data that can be
 * persisted to JSON and reconstructed deterministically.
 */
export interface MarketContextState {
  /**
   * Complete cap/floor calibrations in deterministic market-role order.
   */
  cap_floor_hw1f_models?: CapFloorHullWhiteModel[];
  /**
   * Credit index aggregates (references curves by ID)
   */
  credit_indices: CreditIndexState[];
  /**
   * All curves (discount, forward, hazard, inflation, base correlation)
   */
  curves: CurveState[];
  /**
   * Dividend schedules
   */
  dividends: DividendSchedule[];
  /**
   * Selected fixing information cutoff retained across scenario rolls.
   */
  fixing_cutoff?: DateWire | null;
  /**
   * Explicitly supplied complete fixing vintage for realized-cash schedules.
   */
  fixings_known_through?: DateWire | null;
  /**
   * FX matrix state (optional)
   */
  fx?: FxMatrixState | null;
  /**
   * FX delta-quoted volatility surfaces
   */
  fx_delta_vol_surfaces: FxDeltaVolSurface[];
  /**
   * Market data hierarchy snapshot, or `null` when no hierarchy is configured.
   *
   * The key is mandatory but its value is nullable: `deserialize_with` makes
   * serde demand the key, and the struct-level `required` extension keeps it
   * mandatory in the schema without stripping the `null` branch.
   */
  hierarchy: MarketDataHierarchy | null;
  /**
   * Inflation indices
   */
  inflation_indices: InflationIndex[];
  /**
   * Overnight roles by authoritative discount source, including conditioned and directly shocked curves.
   */
  overnight_projections?: {
    [k: string]: OvernightProjection;
  };
  /**
   * Market scalars and prices
   */
  prices: {
    [k: string]: MarketScalar;
  };
  /**
   * Exact benchmark IDs whose scheduled publication was available on the recorded date.
   */
  published_fixings?: {
    [k: string]: DateWire;
  };
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Generic time series
   */
  series: ScalarTimeSeries[];
  /**
   * Scoped stochastic-volatility parameter blocks in deterministic key order.
   */
  stochastic_vol_models?: StochasticVolModel[];
  /**
   * Dated single-tranche Student-t fits in authored ID order.
   */
  student_t_fits?: StudentTFit[];
  /**
   * Volatility surfaces
   */
  surfaces: VolSurface[];
  /**
   * Scoped swaption/tree Hull-White parameter blocks in curve-ID order.
   */
  swaption_hw1f_models?: SwaptionHullWhiteModel[];
  /**
   * SABR volatility cubes
   */
  vol_cubes: VolCube[];
}
/**
 * Top-level market-data hierarchy containing ordered root entries.
 *
 * Each root represents a major organizational branch (such as `"Rates"`,
 * `"Credit"`, `"FX"`, `"Equity"`, or `"Volatility"`). Roots and child levels
 * use explicit name/node entry arrays so numeric-looking names retain their
 * authored sequence across Rust, Python, and JavaScript.
 */
export interface MarketDataHierarchy {
  /**
   * Top-level ordered `(name, node)` entries.
   */
  roots: HierarchyNodeEntry[];
}
/**
 * A named overnight projection role supplied by the fitted discount evaluator.
 */
export interface OvernightProjection {
  /**
   * Exact overnight fixing benchmark authorized for discount-backed projection.
   */
  index_id: Id;
  /**
   * Market identifier for the projection role. A distinct ID publishes an exact named view.
   */
  projection_curve_id: Id;
}
/**
 * Complete stochastic-volatility parameter block scoped to an underlying,
 * calibration origin date, and model clock.
 */
export interface StochasticVolModel {
  /**
   * Calibration origin date at which the model parameters apply.
   */
  base_date: DateWire;
  /**
   * Day-count convention defining the model clock.
   */
  day_count: DayCount;
  /**
   * Complete model parameters for this underlying and clock.
   */
  parameters: StochasticVolParameters;
  /**
   * Non-blank underlying identifier (for example, `"SPX"` or `"AAPL"`).
   */
  underlying: string;
}
/**
 * Single-tranche Student-t fit on a dated index and a fixed asset correlation.
 */
export interface StudentTFit {
  /**
   * Original pool principal fraction at which losses begin to affect the tranche.
   */
  attachment: number;
  /**
   * Valuation close at calibration.
   */
  base_date: DateWire;
  /**
   * Fixed asset correlation applied at both active tranche boundaries.
   */
  correlation: number;
  /**
   * Unitless Student-t degrees of freedom inferred from the quote, in `(2, 1e8]`.
   */
  degrees_of_freedom: number;
  /**
   * Original pool principal fraction at which the tranche is exhausted.
   */
  detachment: number;
  /**
   * Discount role used to value premium, protection and settlement.
   */
  discount_curve_id: Id;
  /**
   * Canonical digest of the exact market ID, original exposures and hazard roles.
   */
  exposure_fingerprint: string;
  /**
   * Authored identifier selected by trades using this fitted law.
   */
  id: string;
  /**
   * Market identifier of the index pool.
   */
  index_id: string;
  /**
   * Published version within the index series.
   */
  index_version: number;
  /**
   * Literal contractual maturity of the quoted tranche.
   */
  maturity: DateWire;
  /**
   * Identifier of the original tranche quote.
   */
  quote_id: string;
  /**
   * Published index series.
   */
  series: number;
}
/**
 * Complete fitted constant-parameter Hull–White one-factor model for a
 * discount curve (swaption and bond tree family).
 *
 * Exact zero `kappa` and `sigma` are admitted so callers supporting the
 * deterministic limit can represent it explicitly without fallback defaults.
 */
export interface SwaptionHullWhiteModel {
  /**
   * Calibration origin date at which the model clock starts.
   */
  base_date: DateWire;
  /**
   * Discount curve identifier scoping this fitted parameter block.
   */
  curve_id: Id;
  /**
   * Day-count convention defining the model clock.
   */
  day_count: DayCount;
  /**
   * Mean reversion speed `kappa` in inverse model years, finite and non-negative.
   */
  kappa: number;
  /**
   * Absolute short-rate volatility `sigma` per square-root model year, finite and non-negative.
   */
  sigma: number;
}
/**
 * Monte Carlo sample count metadata disclosed on forecast outputs.
 */
export interface MonteCarloSamplingMeta {
  /**
   * Whether `(Z, -Z)` antithetic pairing was used.
   */
  antithetic: boolean;
  /**
   * Total simulated paths (equals `num_paths`).
   */
  executed_paths: number;
  /**
   * Independent sampling units (`num_paths / 2` when antithetic, else `num_paths`).
   */
  independent_samples: number;
}
/**
 * Complete P&L attribution result for a single instrument.
 *
 * Decomposes total P&L into constituent factors with optional detailed
 * breakdowns by curve, tenor, FX pair, etc.
 */
export interface PnlAttribution {
  /**
   * Carry P&L (theta + accruals).
   */
  carry: Money;
  /**
   * Detailed carry decomposition (theta + roll-down).
   */
  carry_detail?: CarryDetail | null;
  /**
   * Base correlation curves P&L.
   */
  correlations_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of carry.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was
   * supplied.
   */
  credit_carry_decomposition?: CreditCarryDecomposition | null;
  /**
   * Credit hazard curves P&L.
   */
  credit_curves_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of `credit_curves_pnl`.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was supplied
   * to the attribution call. When present, this is purely additive detail —
   * `credit_curves_pnl` itself is unchanged.
   */
  credit_factor_detail?: CreditFactorAttribution | null;
  /**
   * Detailed cross-factor attribution (by factor-pair label).
   */
  cross_factor_detail?: CrossFactorDetail | null;
  /**
   * Cross-factor interaction P&L (rates×credit, spot×vol, FX×rates, etc.).
   *
   * Stored as the **additive contribution to the attributed sum**: for the
   * parallel method this is the negated mixed second difference
   * `V(a@T₀) + V(b@T₀) − V(all-T₁) − V(ab@T₀)` summed over factor pairs,
   * so that extracting cross terms drives the residual toward zero; for
   * the metrics-based method it is the Taylor cross-gamma term, which is
   * additive by construction. A positive value means factor co-movement
   * added P&L beyond the sum of the isolated factor effects.
   */
  cross_factor_pnl: Money;
  /**
   * FX rate changes P&L — the **pricing-impact** component of FX moves on
   * cross-currency instruments (the FX matrix feeding into the instrument's
   * own pricer). For pure single-currency instruments this is zero.
   */
  fx_pnl: Money;
  /**
   * FX translation P&L — the **reporting-currency** component of FX moves.
   *
   * Populated only when the attribution call passed an explicit
   * `target_currency` that differs from the instrument's native pricing currency
   * (`val_t1.currency()`). In that case the native-currency P&L is
   * translated into `target_currency` using `market_t0`'s FX at T₀ and
   * `market_t1`'s FX at T₁; the difference between those two translated
   * totals lands here.
   *
   * For attribution calls that report in native currency (the default —
   * `target_currency = None`), this is always zero in the `total_pnl` currency.
   *
   * The field is always constructed in the same currency as `total_pnl`.
   */
  fx_translation_pnl: Money;
  /**
   * Inflation curves P&L.
   */
  inflation_curves_pnl: Money;
  /**
   * Pure mark-to-market change: `val_t1 − val_t0` with **no** intra-period
   * cashflow adjustment.
   *
   * Separates the raw user-input price change from
   * the total-return view stamped on `total_pnl`. When the attribution path
   * added period economic cash to `total_pnl` (the standard total-return convention
   * in parallel / waterfall / taylor attribution), this field still reports
   * the raw `val_t1 − val_t0` so a downstream consumer that computed their
   * own total from the underlying valuations can reconcile cleanly.
   *
   * Attribution paths that cannot provide the raw mark-to-market change use
   * `None`.
   */
  mark_to_market_pnl?: Money | null;
  /**
   * Market scalars P&L.
   */
  market_scalars_pnl: Money;
  /**
   * Attribution metadata.
   */
  meta: AttributionMeta;
  /**
   * Model parameters P&L.
   */
  model_params_pnl: Money;
  /**
   * Present value at T₀ on the T₀ market: the opening endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * `mark_to_market_pnl == pv_t1 − pv_t0`, and `total_pnl` adds the period
   * cash receipts the method documents. After a target-currency
   * translation this is the opening value converted at T₀ FX.
   *
   * Absent when the result was not produced from two endpoint valuations in
   * the `total_pnl` currency: a bare [`Self::new`] result, a payload
   * written before this field existed, or an opening value quoted in a
   * different currency from the closing value.
   */
  pv_t0?: Money | null;
  /**
   * Present value at T₁ on the T₁ market: the closing endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * After a target-currency translation this is the closing value
   * converted at T₁ FX. Absent under the same conditions as
   * [`Self::pv_t0`].
   */
  pv_t1?: Money | null;
  /**
   * Interest rate curves P&L.
   */
  rates_curves_pnl: Money;
  /**
   * Residual P&L (total - sum of attributed factors).
   */
  residual: Money;
  /**
   * True if residual computation encountered non-finite (NaN/Inf) inputs,
   * if any factor P&L value is non-finite, or if the metrics-based method
   * could not measure the move of a market source the instrument declares.
   * `meta.notes` says which. When `true`, the factors do not explain the
   * total and downstream callers should treat the attribution as invalid.
   */
  result_invalid: boolean;
  /**
   * The working behind each factor of a sensitivity-based attribution, in
   * the order computed: sensitivity, observed market move, first-order
   * P&L and second-order P&L (or the repriced value for factors isolated
   * by a reprice).
   *
   * Populated by the Taylor and metrics-based methods. Each factor bucket
   * equals the sum of `explained_pnl + gamma_pnl` over its rows, with two
   * metrics-based exceptions that have no rows: `carry` is read directly
   * from the T₀ carry metrics (see `carry_detail`), and `cross_factor_pnl`
   * is itemized by pair in `cross_factor_detail`. Empty for
   * the parallel and waterfall methods, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  sensitivity_steps?: SensitivityStep[];
  /**
   * Total P&L *as reported by this attribution*.
   *
   * In the standard total-return convention (the default carry path uses
   * the internal total-return carry helper), this is
   * `(val_t1 − val_t0) + economic_cash_between(T0, T1)`. Cashflows received
   * during the period are added back so that
   * `total_pnl == carry + factor_sum + residual` holds: the `carry` field
   * includes income and principal receipts, and reconciliation against the user's
   * observed val_t1 − val_t0 must subtract the economic cash out of
   * `total_pnl` to recover the pure mark-to-market move.
   *
   * **For a raw mark-to-market view that excludes intra-period cashflows,
   * read [`Self::mark_to_market_pnl`].** That field, when present, is the
   * untouched `val_t1 − val_t0` and never absorbs cash receipts.
   */
  total_pnl: Money;
  /**
   * Implied volatility changes P&L.
   */
  vol_pnl: Money;
  /**
   * Ordered repricing steps of a waterfall attribution: the running
   * present value before and after each factor, in the order applied.
   *
   * The step P&Ls chain from [`Self::pv_t0`] to the fully rolled value and
   * sum to `mark_to_market_pnl − residual`. After a target-currency
   * translation every step value is converted at T₁ FX, so the first
   * `pv_before` equals `pv_t0 + fx_translation_pnl`.
   *
   * Empty for every other method, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  waterfall_steps?: WaterfallStep[];
}
/**
 * The working behind one factor of a sensitivity-based (Taylor or
 * metrics-based) attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::sensitivity_steps`] in the
 * order the method computed them. A row's contribution to its factor bucket
 * is `explained_pnl + gamma_pnl`. Exactly one of four shapes applies:
 *
 * - **Scalar** (`sensitivity` and `market_move` present, `buckets` empty):
 *   `explained_pnl = sensitivity × market_move`.
 * - **Key-rate** (`buckets` non-empty): `explained_pnl = Σ bucket
 *   sensitivity × bucket market_move`.
 * - **Second-order only** (`market_move` present, no `sensitivity`, no
 *   `buckets`): `explained_pnl` is zero and `gamma_pnl` is the second-order
 *   term the metrics-based method computed from the T₀ convexity / gamma
 *   metric of the supplied valuation and this `market_move`.
 * - **Repriced** (`repriced_pv` present): the factor was isolated by a full
 *   reprice instead of a sensitivity. For the Taylor `Theta` row
 *   `repriced_pv` is the value at the T₁ date on the T₀ market and
 *   `explained_pnl = (repriced_pv − pv_t0) + period cash receipts`. For every
 *   other repriced row `repriced_pv` is the T₁ value with that factor
 *   restored to its T₀ state and `explained_pnl = pv_t1 − repriced_pv`.
 *
 * When a sensitivity or move is not finite the working is omitted (the row
 * keeps only `factor`, `explained_pnl` and `gamma_pnl`), a note records it
 * and the attribution is flagged invalid.
 *
 * After a target-currency translation every amount on a row is converted at
 * T₁ FX, so these identities still hold with one substitution: in the
 * `Theta` identity `pv_t0 + fx_translation_pnl` stands in for `pv_t0`
 * (which is converted at T₀ FX).
 *
 * # Factor labels
 *
 * | Method | Labels | Bucket |
 * |---|---|---|
 * | Taylor | `Rates:{curve}`, `Forward:{curve}` | `rates_curves_pnl` |
 * | Taylor | `Credit:{curve}` | `credit_curves_pnl` |
 * | Taylor | `Vol:{surface}`, `Vol:scalars` | `vol_pnl` |
 * | Taylor | `Fx`, `Inflation`, `Correlations`, `MarketScalars`, `ModelParameters` | the bucket of the same name |
 * | Taylor | `Theta` | `carry` |
 * | Metrics-based | `Rates:{curve}`, `Rates`, `RatesConvexity` | `rates_curves_pnl` |
 * | Metrics-based | `Credit:{curve}`, `Credit`, `CreditGamma` | `credit_curves_pnl` |
 * | Metrics-based | `Vol`, `Volga` | `vol_pnl` |
 * | Metrics-based | `Fx`, `FxGamma` | `fx_pnl` |
 * | Metrics-based | `Spot`, `SpotGamma` | `market_scalars_pnl` |
 * | Metrics-based | `Inflation`, `InflationConvexity` | `inflation_curves_pnl` |
 * | Metrics-based | `ModelParameters` | `model_params_pnl` |
 *
 * A label without a curve id (`Rates`, `Credit`) is the aggregate fallback:
 * one parallel sensitivity times the average move across the instrument's
 * curves.
 */
export interface SensitivityStep {
  /**
   * Per-tenor sensitivities and moves for key-rate factors; empty
   * otherwise.
   */
  buckets?: SensitivityBucket[];
  /**
   * First-order (or fully repriced) P&L of this factor, in the attribution
   * currency.
   */
  explained_pnl: Money;
  /**
   * Factor label, including its market-data id where one applies
   * (`"Rates:USD-OIS"`, `"Credit:ACME-HZD"`, `"Vol:SPX"`, `"Fx"`,
   * `"Theta"`).
   */
  factor: string;
  /**
   * Native second-order model output in major currency units, before
   * rounding the row to Decimal. Required to replay the producer's
   * first-plus-second-order reduction. Absent after scaling or translation.
   */
  gamma_model_value?: number | null;
  /**
   * Second-order (gamma / convexity / volga) P&L of this factor, in the
   * attribution currency. Absent when no second-order term was computed.
   */
  gamma_pnl?: Money | null;
  /**
   * Observed T₀ → T₁ market move in `move_unit`. For a second-order-only
   * row this is the (averaged) move the convexity term was applied to.
   * Absent for key-rate and repriced rows.
   */
  market_move?: number | null;
  /**
   * Unit of `market_move` and of the sensitivity denominator: basis points
   * for rates, credit and inflation rows, volatility points
   * for volatility rows, percent for the metrics-based `Fx` row and price
   * units for `Spot` rows. Absent for repriced rows.
   */
  move_unit?: MoveUnit | null;
  /**
   * Repriced present value used to isolate this factor, in the attribution
   * currency. Absent for sensitivity rows.
   */
  repriced_pv?: Money | null;
  /**
   * Scalar sensitivity: currency amount per one `move_unit`. Absent for
   * key-rate and repriced rows.
   */
  sensitivity?: Money | null;
  [k: string]: unknown;
}
/**
 * One tenor bucket of a key-rate [`SensitivityStep`].
 *
 * The bucket's first-order P&L is `sensitivity × market_move`; the bucket
 * products of one step sum to that step's `explained_pnl`.
 */
export interface SensitivityBucket {
  /**
   * Observed T₀ → T₁ market move at this tenor, in the step's `move_unit`.
   */
  market_move: number;
  /**
   * Bucket sensitivity: currency amount per one unit of the step's
   * `move_unit` (per basis point for key-rate DV01 / CS01).
   */
  sensitivity: Money;
  /**
   * Bucket tenor in years from the T₀ curve base date.
   */
  tenor_years: number;
  [k: string]: unknown;
}
/**
 * One sequential repricing step of a waterfall attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::waterfall_steps`] in the order
 * the waterfall applied them, so the present values chain:
 * `steps[0].pv_before` is the opening value, each `pv_after` is the next
 * row's `pv_before`, and the last `pv_after` is the value with every listed
 * factor moved to T₁.
 *
 * `step_pnl == pv_after − pv_before` for every row. The factor bucket on
 * [`crate::PnlAttribution`] equals `step_pnl`, except
 * [`AttributionFactor::Carry`]: the `carry` bucket is the carry row's
 * `step_pnl` plus the period cash receipts (`total_pnl −
 * mark_to_market_pnl`).
 *
 * A factor the instrument does not use is not repriced and appears with
 * `pv_after == pv_before`. When a credit-factor model replaces the single
 * credit step with a hierarchy cascade, the cascade is one
 * [`AttributionFactor::CreditCurves`] row spanning all of its sub-steps; the
 * per-level amounts are in `credit_factor_detail`.
 */
export interface WaterfallStep {
  /**
   * Factor moved from its T₀ state to its T₁ state in this step.
   */
  factor: AttributionFactor;
  /**
   * Running present value after this step, in the attribution currency.
   */
  pv_after: Money;
  /**
   * Running present value before this step, in the attribution currency.
   */
  pv_before: Money;
  /**
   * Zero-based position of this step in the applied factor order.
   */
  step_index: number;
  /**
   * P&L of this step, `pv_after − pv_before`, in the attribution currency.
   */
  step_pnl: Money;
  [k: string]: unknown;
}
/**
 * Contribution of a single position to a specific factor bucket.
 */
export interface PositionFactorContribution {
  /**
   * Identifier of the contributing factor.
   */
  factor_id: string;
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Risk attributed to this position-factor pair.
   */
  risk_contribution: number;
  /**
   * Weighted position sensitivity times the factor linear product.
   */
  variance_contribution: VarianceAmount;
}
/**
 * Signed allocation of a net source's horizon variance to one position.
 *
 * A hedge can receive a negative allocation. Only the full net source
 * variance has a volatility given by its square root. Use
 * `risk_contribution` for the allocation to the requested measure.
 */
export interface PositionResidualContribution {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Horizon variance allocated to this position's idiosyncratic risk.
   * A hedge sharing another position's issuer shock may receive a negative
   * allocation; the total residual variance must remain non-negative.
   */
  residual_variance: number;
  /**
   * Signed contribution after transforming the combined variance.
   */
  risk_contribution: number;
  /**
   * Where the residual variance came from.
   */
  source: ResidualContributionSource;
}
/**
 * One band of a scorecard scale: a label, its representative score and the
 * band's lower bound.
 */
export interface RatingLevel {
  /**
   * Inclusive lower bound of the band on the 0–100 scale.
   */
  min_score: number;
  /**
   * Band label, for example `AAA` or `Aaa`; outer whitespace trimmed.
   */
  name: string;
  /**
   * Representative score of the band on the inclusive 0–100 scale.
   */
  score: number;
}
/**
 * One registered scorecard scale with its normalized id and the provenance of its numbers.
 */
export interface RatingScaleEntry {
  /**
   * Scale identifier, outer-trimmed and ASCII-lowercased.
   */
  id: string;
  /**
   * The scale definition.
   */
  scale: ScorecardScale;
  /**
   * Provenance of the scale's numbers (policy, owner, vintage).
   */
  source: string;
}
/**
 * Scorecard rating-scale definition: a named, best-to-worst list of bands
 * that covers the whole `[0, 100]` score domain.
 *
 * Named `ScorecardScale` (rather than just `RatingScale`) to disambiguate
 * from `finstack_quant_models::credit::migration::RatingScale`, which models
 * the ordered state set of a credit-migration / transition matrix.
 */
export interface ScorecardScale {
  /**
   * Human-readable description.
   */
  description?: string | null;
  /**
   * Bands ordered best to worst.
   */
  ratings: RatingLevel[];
  /**
   * Scale name, for example `Internal corporate`; outer whitespace trimmed.
   */
  scale_name: string;
}
/**
 * One legal entity.
 */
export interface RecoveryEntity {
  /**
   * Cost of the proceedings, paid before every claim on the entity.
   */
  administrative_cost?: Money | null;
  /**
   * Realizable value of what the entity itself owns, with its cash. Leave out
   * its collateral pools, its shares in other entities and its intercompany
   * loans: the engine adds them.
   */
  assets: Money;
  /**
   * Identifier.
   */
  id: string;
  /**
   * Entity that holds the shares. Without one the surplus leaves the group.
   */
  owner?: string | null;
}
/**
 * A group of entities with everything they own and owe, in one currency.
 *
 * Amounts are rounded to the currency's minor unit before use. Identifiers are
 * case-sensitive and unique within their list.
 */
export interface RecoveryStructure {
  /**
   * Claims of creditors outside the group.
   */
  claims?: EntityClaim[];
  /**
   * Legal entities of the group.
   *
   * @minItems 1
   */
  entities: [RecoveryEntity, ...RecoveryEntity[]];
  /**
   * Loans between entities of the group.
   */
  intercompany?: IntercompanyClaim[];
  /**
   * Collateral pledged to claims.
   */
  pools?: CollateralPool[];
}
/**
 * Independent total for one residual shock at the common horizon.
 */
export interface ResidualSource {
  /**
   * Unique shock identity, shared by all hedging positions.
   */
  source: ResidualContributionSource;
  /**
   * Nonnegative total in reporting currency squared after netting.
   */
  variance: number;
}
/**
 * Portfolio-level decomposition of total risk across common factors and residuals.
 */
export interface RiskDecomposition {
  /**
   * Common monetary and factor coordinates and covariance horizon.
   */
  basis: FactorBasis;
  /**
   * Aggregate factor-level contributions to portfolio risk.
   */
  factor_contributions: FactorContribution[];
  /**
   * Risk measure used to aggregate and report the decomposition.
   */
  measure: RiskMeasure;
  /**
   * Per-position, per-factor contributions that roll up into the portfolio view.
   */
  position_factor_contributions: PositionFactorContribution[];
  /**
   * Exact ordered holding axis, retained even for a factorless portfolio.
   */
  position_ids: string[];
  /**
   * Per-position residual (idiosyncratic) variance contributions.
   *
   * Populated only by credit-aware position decomposers that have access to
   * per-issuer idiosyncratic vol estimates. Empty when the decomposer has no
   * position-level residual allocation.
   */
  position_residual_contributions: PositionResidualContribution[];
  /**
   * Unattributed or idiosyncratic risk left after factor aggregation.
   * Same sign convention as `total_risk`.
   */
  residual_risk: number;
  /**
   * Independent residual sources. Presence records a single, possibly empty,
   * overlay under zero systematic and inter-source cross-covariance.
   */
  residual_sources?: ResidualSource[] | null;
  /**
   * Sum of independently supplied source variances at the same horizon.
   */
  residual_variance: number;
  /**
   * Untransformed systematic variance in reporting currency squared.
   */
  systematic_variance: VarianceAmount;
  /**
   * Total portfolio risk under the selected `measure`. Sign follows the
   * measure's convention (see struct-level docs).
   */
  total_risk: number;
  /**
   * Risk the decomposition leaves out, per position, and why.
   *
   * Each entry is exposure the model could not measure: a dependency no
   * factor matched, a factor the matcher named that the model does not
   * declare (both only under `UnmatchedPolicy::Warn`; `Strict` fails), or a
   * credit position whose issuer has no calibrated idiosyncratic vol, whose
   * specific risk is therefore absent from `residual_risk`. Empty when the
   * decomposition covers every position completely.
   */
  unmodelled_risk?: UnmodelledRisk[];
}
/**
 * One position's risk that a decomposition leaves out.
 */
export interface UnmodelledRisk {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Which part of the position's risk is missing.
   */
  reason: UnmodelledReason;
}
/**
 * Local solver budgets and open physical search intervals.
 */
export interface SabrFitControls {
  /**
   * Positive attempted step budget per deterministic start.
   */
  max_iterations: number;
  /**
   * Strictly ordered nonnegative endpoints in inverse square root years.
   *
   * @minItems 2
   * @maxItems 2
   */
  nu_bounds: [number, number];
  /**
   * Positive stopping threshold for the weighted relative residual norm.
   */
  residual_tolerance: number;
  /**
   * Strictly ordered correlation endpoints in [-1,1].
   *
   * @minItems 2
   * @maxItems 2
   */
  rho_bounds: [number, number];
  /**
   * Positive Euclidean step threshold in log-alpha ratio (free fits only) and sinh of the nu and rho logits.
   */
  step_tolerance: number;
}
/**
 * Result from any academic scoring model.
 */
export interface ScoringResult {
  model: ScoringModel;
  model_probability?: number | null;
  score: number;
  zone?: ScoringZone | null;
}
/**
 * Explicit credit factor identity preserving issuer, seniority, payment
 * currency, and optional index series/version for ISDA SIMM.
 */
export interface SimmCreditIdentity {
  /**
   * Payment / denomination currency of the credit risk factor.
   */
  currency: Currency;
  /**
   * Issuer legal entity or credit index family name.
   */
  issuer: string;
  /**
   * Debt seniority tier (for example `"senior_unsecured"`, `"subordinated"`),
   * or index tranche qualifier.
   */
  seniority: string;
  /**
   * Optional index series number (for example `Some(42)` for CDX/iTraxx S42).
   */
  series?: number | null;
  /**
   * Optional index version number (for example `Some(1)` for V1).
   */
  version?: number | null;
}
/**
 * One volatility-weighted vega input before SIMM curvature scaling.
 *
 * The amount is `sigma * dPV/dsigma` in the sensitivity container's base
 * currency, before HVR, vega risk weights or concentration. For equity, FX
 * and commodity, `sigma` is the paragraph 10(b) prescribed volatility proxy;
 * for rates and credit it is the matching quoted ATM volatility. Preserve
 * separate expiries until `SF(t) = 0.5 * min(1, 14/t_days)` has been applied.
 */
export interface SimmCurvatureSensitivity {
  /**
   * Currency code for IR, credit sector for qualifying credit, numeric
   * commodity bucket, `fx` for FX, or `residual` for equity/non-qualifying credit.
   */
  bucket: string;
  /**
   * Option-expiry tenor from [`SIMM_TENORS`]. Two weeks means 14 calendar
   * days; months use 365/12 days and years use 365 days.
   */
  expiry_tenor: string;
  /**
   * IR subcurve name, credit issuer, equity underlier, commodity name,
   * or an FX currency pair such as `EUR/USD`; must be nonempty.
   */
  factor: string;
  /**
   * SIMM risk class selecting the prescribed bucket and correlation rules.
   */
  risk_class: SimmRiskClass;
  /**
   * IR or credit risk-factor tenor. Required for IR and credit; absent for
   * equity, commodity and FX. This is distinct from the option expiry.
   */
  risk_tenor?: string | null;
  /**
   * Signed base-currency `sigma * dPV/dsigma` before SF, HVR, VRW or concentration.
   */
  volatility_weighted_vega: number;
}
/**
 * JSON-friendly representation of `SimmSensitivities`.
 */
export interface SimmSensitivitiesJson {
  /**
   * Base currency for the sensitivities.
   */
  base_currency: Currency;
  /**
   * Commodity delta buckets as `(bucket, amount)`.
   */
  commodity_delta?: [string, number][];
  /**
   * Commodity vega buckets as `(bucket, amount)`.
   */
  commodity_vega?: [string, number][];
  /**
   * Credit non-qualifying delta buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_delta?: [string, string, number][];
  /**
   * Credit non-qualifying deltas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_non_qualifying_identified_delta?: [SimmCreditIdentity, string, number][];
  /**
   * Credit non-qualifying vegas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_non_qualifying_identified_vega?: [SimmCreditIdentity, string, number][];
  /**
   * Credit non-qualifying vega buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_vega?: [string, string, number][];
  /**
   * Credit qualifying deltas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_delta?: [SimmCreditSector, string, string, number][];
  /**
   * Credit qualifying deltas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_qualifying_identified_delta?: [SimmCreditSector, SimmCreditIdentity, string, number][];
  /**
   * Credit qualifying vegas preserving full issuer/seniority/currency/series/version identity.
   */
  credit_qualifying_identified_vega?: [SimmCreditSector, SimmCreditIdentity, string, number][];
  /**
   * Credit qualifying vegas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_vega?: [SimmCreditSector, string, string, number][];
  /**
   * Expiry-resolved volatility-weighted vega inputs before curvature scaling.
   */
  curvature?: SimmCurvatureSensitivity[];
  /**
   * Equity delta buckets as `(underlier, amount)`.
   */
  equity_delta?: [string, number][];
  /**
   * Equity vega buckets as `(underlier, amount)`.
   */
  equity_vega?: [string, number][];
  /**
   * FX delta buckets as `(currency, amount)`.
   */
  fx_delta?: [Currency, number][];
  /**
   * FX vega buckets as `(ccy1, ccy2, amount)`.
   */
  fx_vega?: [Currency, Currency, number][];
  /**
   * Interest-rate delta buckets as `(currency, tenor, amount)`.
   */
  ir_delta?: [Currency, string, number][];
  /**
   * Interest-rate delta buckets keyed by `(currency, subcurve, tenor, amount)`.
   */
  ir_subcurve_delta?: [Currency, string, string, number][];
  /**
   * Interest-rate vega buckets keyed by `(currency, subcurve, tenor, amount)`.
   */
  ir_subcurve_vega?: [Currency, string, string, number][];
  /**
   * Interest-rate vega buckets as `(currency, tenor, amount)`.
   */
  ir_vega?: [Currency, string, number][];
}
/**
 * SVI (Stochastic Volatility Inspired) raw parameterization.
 *
 * Represents one slice of the volatility surface at a fixed expiry
 * using five parameters that control the shape of the smile.
 */
export interface SviParams {
  /**
   * Overall variance level.
   */
  a: number;
  /**
   * Slope of the wings.
   */
  b: number;
  /**
   * Translation.
   */
  m: number;
  /**
   * Rotation / asymmetry parameter.
   */
  rho: number;
  /**
   * Smoothing parameter.
   */
  sigma: number;
}
/**
 * A single named column in a [`TableEnvelope`].
 */
export interface TableColumn {
  /**
   * Column values.
   */
  data: TableColumnData;
  /**
   * Optional per-column metadata.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Column name.
   */
  name: string;
  /**
   * Optional semantic hint for bindings and consumers.
   */
  role?: TableColumnRole | null;
}
/**
 * Column-oriented table with a shared row count and typed column storage.
 */
export interface TableEnvelope {
  /**
   * Ordered set of columns.
   */
  columns: TableColumn[];
  /**
   * Table-level metadata for downstream bindings and documentation.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Number of rows in the table.
   */
  row_count: number;
}
/**
 * A fixed-cap log. Severity and omission are independent of the retained entries.
 */
export interface ValidationReport {
  /**
   * Retained findings in encounter order.
   */
  diagnostics: Diagnostic[];
  /**
   * True if any finding, including omitted detail, was fatal.
   */
  has_errors: boolean;
  /**
   * Maximum number of findings retained in encounter order.
   */
  max_diagnostics: number;
  /**
   * True if any finding was omitted.
   */
  truncated: boolean;
}
