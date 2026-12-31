import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './cashflows/schema.js';
import { chain } from './chain.js';

// Rust `CashFlowBuilder::build` and `CashflowScheduleBuildSpec::build` take an
// optional market. wasm-bindgen cannot borrow an optional handle, so the
// `None` and `Some(market)` calls are exported separately and joined here.
/**
 * Build the schedule, projecting floating coupons from market curves when a market is given.
 *
 * The builder is not consumed and can be built again.
 *
 * @param market - Optional `MarketContext` handle holding the historical fixings and forward curves required by the floating legs.
 * @param asOf - ISO-8601 valuation date, required with a floating leg: earlier releases need exact historical fixings, and on this date the market snapshot identifies which indices have published.
 * @returns The built `CashFlowSchedule` handle; release it with free().
 * @throws If principal, amortization or exchange is missing, a referenced curve or fixing is missing (kind `not_found`), or schedule generation fails (kind `validation`).
 *
 * @facadeClass CashFlowBuilder
 * @member build(market?: MarketContext | null, asOf?: string | null): CashFlowSchedule
 */
const rawBuild = wasm.CashFlowBuilder.prototype.build;
const rawBuildWithMarket = wasm.CashFlowBuilder.prototype.buildWithMarket;
delete wasm.CashFlowBuilder.prototype.buildWithMarket;
// wasm-bindgen cannot borrow the optional market: joins the None and Some(market) exports.
wasm.CashFlowBuilder.prototype.build = function build(market = undefined, asOf = undefined) {
  return market === undefined || market === null
    ? rawBuild.call(this, asOf)
    : rawBuildWithMarket.call(this, market, asOf);
};

chain(wasm.CashFlowBuilder, [
  'principal',
  'principalExchange',
  'amortization',
  'prepaymentApplicationOrder',
  'addPrincipalEvent',
  'fixedCf',
  'floatingCf',
  'stepUpCf',
  'fee',
  'addFixedWindow',
  'addFloatingWindow',
  'addPaymentWindow',
  'paymentSplitsUntil',
  'fixedToFloat',
  'floatMarginSteps',
]);

/**
 * Cashflow schedules from the Rust `finstack-quant-cashflows` crate.
 *
 * `CashFlowSchedule`, `CashFlowBuilder` and `AccrualIndex` are handles. Specs,
 * flows and aggregations cross as plain objects that mirror the canonical Rust
 * serde model (types under `./types`), with their Rust constructors and
 * methods as free functions.
 * @example
 * ```typescript
 * import init, { cashflows } from "finstack-quant-wasm";
 * await init();
 * const schedule = cashflows.buildCashflowSchedule({
 *   notional: {
 *     initial: { amount: "1000000", currency: "USD" },
 *     opening_date: "2026-01-02",
 *     amort: "none"
 *   },
 *   principal_exchange: "initial_and_final",
 *   issue_date: "2026-01-02",
 *   maturity: "2027-01-02",
 *   coupon_program: [{
 *     kind: "fixed",
 *     spec: {
 *       coupon_type: "cash",
 *       rate: "0.05",
 *       schedule: {
 *         frequency: { count: 12, unit: "months" },
 *         day_count: "30_360",
 *         business_day_convention: "following",
 *         calendar_id: "weekends_only",
 *         stub: "none",
 *         grid: "natural",
 *         adjust_accrual_dates: false,
 *         payment_lag_days: 0
 *       }
 *     }
 *   }]
 * });
 * console.log(schedule.getSettlements('2025-01-01', true).length);
 * schedule.free();
 * ```
 */
export const cashflows = {
  AccrualIndex: wasm.AccrualIndex,
  CashFlowBuilder: wasm.CashFlowBuilder,
  CashFlowSchedule: wasm.CashFlowSchedule,
  absToSmm: wasm.absToSmm,
  accruedInterest: wasm.accruedInterest,
  aggregateByPeriod: wasm.aggregateByPeriod,
  amortizationSpecPercentOfOriginalPerPeriod: wasm.amortizationSpecPercentOfOriginalPerPeriod,
  amortizationSpecPercentOfRemainingPerPeriod: wasm.amortizationSpecPercentOfRemainingPerPeriod,
  annualToMonthly: wasm.annualToMonthly,
  // wasm-bindgen cannot borrow the optional market: joins the None and Some(market) exports.
  /**
   * Build a cashflow schedule from a build spec.
   *
   * @param spec - `CashflowScheduleBuildSpec` wire object or JSON: notional, issue and maturity dates, coupon program, fees and principal events.
   * @param market - Optional `MarketContext` handle holding the historical fixings and forward curves required by the floating legs.
   * @param asOf - Optional ISO-8601 valuation cutoff date overriding `spec.as_of`; published observations require exact value-date fixings. Same-day releases use the market snapshot’s publication status.
   * @returns The built `CashFlowSchedule` handle; release it with free().
   * @throws If `spec` does not match the build-spec schema (kind `invalid_type` or `validation`), `asOf` is not an ISO-8601 date string, a referenced curve or fixing is missing (kind `not_found`), or schedule construction fails (kind `validation`).
   *
   * @facadeType (spec: generated.cashflows.CashflowScheduleBuildSpec | string, market?: MarketContext | null, asOf?: string | null) => CashFlowSchedule
   */
  buildCashflowSchedule: (spec, market = undefined, asOf = undefined) =>
    market === undefined || market === null
      ? wasm.buildCashflowSchedule(spec, asOf)
      : wasm.buildCashflowScheduleWithMarket(spec, market, asOf),
  calendarYearLadder: wasm.calendarYearLadder,
  cashTotal: wasm.cashTotal,
  couponTypeGetCashFraction: wasm.couponTypeGetCashFraction,
  couponTypeGetPikFraction: wasm.couponTypeGetPikFraction,
  couponTypeSplit: wasm.couponTypeSplit,
  defaultModelSpecConstantCdr: wasm.defaultModelSpecConstantCdr,
  defaultModelSpecCumulativeLoss: wasm.defaultModelSpecCumulativeLoss,
  defaultModelSpecGetTarget: wasm.defaultModelSpecGetTarget,
  defaultModelSpecMdr: wasm.defaultModelSpecMdr,
  defaultModelSpecSdaAge: wasm.defaultModelSpecSdaAge,
  defaultModelSpecTiming: wasm.defaultModelSpecTiming,
  defaultModelSpecValidate: wasm.defaultModelSpecValidate,
  defaultModelSpecVector: wasm.defaultModelSpecVector,
  feeBaseUndrawn: wasm.feeBaseUndrawn,
  feeSpecPeriodicBp: wasm.feeSpecPeriodicBp,
  feeSpecGetAccrualBasis: wasm.feeSpecGetAccrualBasis,
  feeSpecGetStub: wasm.feeSpecGetStub,
  floatingLegCompoundingIsOvernight: wasm.floatingLegCompoundingIsOvernight,
  floatingRateSpecOvernightFixings: wasm.floatingRateSpecOvernightFixings,
  floatingRateSpecValidate: wasm.floatingRateSpecValidate,
  materializeFixings: wasm.materializeFixings,
  mergeCashflowSchedules: wasm.mergeCashflowSchedules,
  monthlyToAnnual: wasm.monthlyToAnnual,
  notionalNew: wasm.notionalNew,
  notionalValidate: wasm.notionalValidate,
  periodAggregationGetAmount: wasm.periodAggregationGetAmount,
  periodAggregationGetPeriod: wasm.periodAggregationGetPeriod,
  prepaymentModelSpecAbs: wasm.prepaymentModelSpecAbs,
  prepaymentModelSpecConstantCpr: wasm.prepaymentModelSpecConstantCpr,
  prepaymentModelSpecLockout: wasm.prepaymentModelSpecLockout,
  prepaymentModelSpecPsa: wasm.prepaymentModelSpecPsa,
  prepaymentModelSpecSmm: wasm.prepaymentModelSpecSmm,
  prepaymentModelSpecValidate: wasm.prepaymentModelSpecValidate,
  prepaymentModelSpecVector: wasm.prepaymentModelSpecVector,
  recoveryModelSpecConstant: wasm.recoveryModelSpecConstant,
  recoveryModelSpecGetLagMonths: wasm.recoveryModelSpecGetLagMonths,
  recoveryModelSpecGetRate: wasm.recoveryModelSpecGetRate,
  recoveryModelSpecGetSeverity: wasm.recoveryModelSpecGetSeverity,
  recoveryModelSpecValidate: wasm.recoveryModelSpecValidate,
  recoveryModelSpecVector: wasm.recoveryModelSpecVector,
  scheduleParamsValidate: wasm.scheduleParamsValidate,
  schema,
  // wasm-bindgen cannot borrow the optional market: joins the None and Some(market) exports.
  /**
   * Size debt capacity and sculpt a principal repayment schedule to target DSCR coverage.
   *
   * Periodic fees retain their contractual payment dates and count toward
   * coverage in the periods that earn them. When interest capitalizes, the
   * returned `sculpted` installments use positive amounts for repayments and
   * negative amounts for payment in kind (PIK).
   *
   * @param request - Loan terms and CFADS as a wire object or JSON. Use decimal annual rates and annual fees in basis points. Set `constraints.non_negative_principal` to `false` to permit PIK (default `true`).
   * @param market - Optional `MarketContext` handle supplying forward curves, fixings, and optional LLCR discount curve.
   * @returns Sized principal, replayable amortization, cashflows and coverage by accrual period. Each period reports `capitalized_interest` separately from cash debt service.
   * @throws If the request is malformed (kind `invalid_type`), a required curve is missing (kind `not_found`), or the terms are infeasible (kind `validation`), including a shortfall exceeding eligible coupon interest.
   *
   * @facadeType (request: generated.cashflows.SculptingRequest | string, market?: MarketContext | null) => generated.cashflows.SculptedDebtResult
   */
  sculptDebt: (request, market = undefined) =>
    market === undefined || market === null
      ? wasm.sculptDebt(request)
      : wasm.sculptDebtWithMarket(request, market),
};
