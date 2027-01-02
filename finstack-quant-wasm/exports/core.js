import { chain } from './chain.js';
import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './core/schema.js';

// Rust `DayCount::year_fraction` / `signed_year_fraction` take a context; the
// published methods make it optional, which wasm-bindgen cannot express for a
// borrowed handle. An omitted context is the Rust default
// (`new DayCountContext()`), created once after `init()` and only borrowed.
// The Rust parameter is declared optional (`unchecked_optional_param_type`).
let defaultDayCountContext;
// wasm-bindgen cannot borrow an optional context: resolves an omitted one to the Rust default.
const dayCountContext = (ctx) =>
  ctx === undefined || ctx === null ? (defaultDayCountContext ??= new wasm.DayCountContext()) : ctx;
const rawYearFraction = wasm.DayCount.prototype.yearFraction;
const rawToYearsWithContext = wasm.Tenor.prototype.toYearsWithContext;
const rawSignedYearFraction = wasm.DayCount.prototype.signedYearFraction;
// wasm-bindgen cannot borrow an optional context: `dayCountContext` resolves it.
wasm.DayCount.prototype.yearFraction = function yearFraction(start, end, ctx = undefined) {
  return rawYearFraction.call(this, start, end, dayCountContext(ctx));
};
// wasm-bindgen cannot borrow an optional context: `dayCountContext` resolves it.
wasm.DayCount.prototype.signedYearFraction = function signedYearFraction(
  start,
  end,
  ctx = undefined
) {
  return rawSignedYearFraction.call(this, start, end, dayCountContext(ctx));
};
// wasm-bindgen cannot borrow an optional context: `dayCountContext` resolves it.
wasm.Tenor.prototype.toYearsWithContext = function toYearsWithContext(
  asOf,
  dayCount,
  calendarCode,
  convention,
  ctx = undefined
) {
  return rawToYearsWithContext.call(
    this,
    asOf,
    dayCount,
    calendarCode,
    convention,
    dayCountContext(ctx)
  );
};

// `MarketContext.insert(curve)` takes any of nine curve and surface classes.
// wasm-bindgen cannot express a borrowed union of handles, so the typed raw
// methods are bound in Rust and the dispatch on the handle's class is done
// here; the raw methods are removed from the published prototype (Rust marks
// them `skip_typescript`, so they are not declared either).
/**
 * Store a curve or surface under its own id, replacing any item with the same id.
 *
 * The class of the handle selects the store: discount, forward, hazard,
 * inflation, price and base-correlation curves; volatility surfaces; FX
 * delta-quoted surfaces; and SABR cubes. The context is changed in place.
 * A `DiscountCurve` without a calibration recipe keeps the overnight projection
 * already registered for its id; `insertDiscountWithProjection` sets or clears it.
 *
 * @param curve - A `DiscountCurve`, `ForwardCurve`, `HazardCurve`, `InflationCurve`, `PriceCurve`, `BaseCorrelationCurve`, `VolSurface`, `FxDeltaVolSurface` or `VolCube` handle; its data is shared with the context, not copied.
 * @returns This context, updated in place, so calls can be chained.
 * @throws `TypeError` (kind `invalid_type`) if `curve` is not one of those handles; `FinstackError` (kind `validation`) if a curve or surface `id` is empty/blank, replaces a curve of a different type, or invalidates a bound credit index.
 *
 * @facadeClass MarketContext
 * @member insert(curve: MarketContextCurve): this
 */
const marketContextInserts = [
  [wasm.DiscountCurve, 'insertDiscountCurve'],
  [wasm.ForwardCurve, 'insertForwardCurve'],
  [wasm.HazardCurve, 'insertHazardCurve'],
  [wasm.InflationCurve, 'insertInflationCurve'],
  [wasm.PriceCurve, 'insertPriceCurve'],
  [wasm.BaseCorrelationCurve, 'insertBaseCorrelationCurve'],
  [wasm.VolSurface, 'insertVolSurface'],
  [wasm.FxDeltaVolSurface, 'insertFxDeltaVolSurface'],
  [wasm.VolCube, 'insertVolCube'],
].map(([curveClass, name]) => {
  const insertTyped = wasm.MarketContext.prototype[name];
  delete wasm.MarketContext.prototype[name];
  return [curveClass, insertTyped];
});
// wasm-bindgen cannot express a borrowed union of handles: dispatches on the handle's class.
wasm.MarketContext.prototype.insert = function insert(curve) {
  for (const [curveClass, insertTyped] of marketContextInserts) {
    if (curve instanceof curveClass) {
      insertTyped.call(this, curve);
      return this;
    }
  }
  const error = new TypeError(
    'curve: expected a DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve, BaseCorrelationCurve, VolSurface, FxDeltaVolSurface or VolCube'
  );
  error.kind = 'invalid_type';
  throw error;
};

// `MarketContext.insertPrice` accepts a `Money` handle, an exact decimal
// string (with `currency`), or a `number`. wasm-bindgen cannot borrow a union
// of a handle and primitives, so the `Money` and scalar exports are joined here.
/**
 * Store a market scalar: a unitless number, or a monetary price in a currency
 * (Rust `MarketContext::insert_price_mut`).
 *
 * @param id - Identifier to store the scalar under.
 * @param value - Finite `number`, exact decimal `string` (when `currency` is supplied), or `Money` handle.
 * @param currency - ISO-4217 code that makes a `number` or decimal `string` a monetary price (must match `value.currency` if `value` is a `Money` handle); omitted stores a unitless number or keeps a `Money` handle's currency.
 * @returns This context, updated in place, so calls can be chained.
 * @throws `TypeError` (kind `invalid_type`) for a mistyped argument or a decimal string without `currency`; `FinstackError` (kind `validation`) for an unknown or mismatched currency, an unparsable decimal string, or a non-finite number.
 *
 * @facadeClass MarketContext
 * @member insertPrice(id: string, value: number | string | Money, currency?: string | null): this
 */
const rawInsertPriceMoney = wasm.MarketContext.prototype.insertPriceMoney;
const rawInsertPriceScalar = wasm.MarketContext.prototype.insertPriceScalar;
delete wasm.MarketContext.prototype.insertPriceMoney;
delete wasm.MarketContext.prototype.insertPriceScalar;
// wasm-bindgen cannot borrow a union of a `Money` handle and scalar primitives: dispatches on `instanceof Money`.
wasm.MarketContext.prototype.insertPrice = function insertPrice(id, value, currency = undefined) {
  if (value instanceof wasm.Money) {
    rawInsertPriceMoney.call(this, id, value, currency);
  } else {
    rawInsertPriceScalar.call(this, id, value, currency);
  }
  return this;
};

chain(wasm.MarketContext, [
  'insertDiscountWithProjection',
  'insertFx',
  'insertEquityQuote',
  'insertCreditIndex',
  'insertCreditIndexState',
  'insertSeries',
  'insertFixing',
  'insertInflationIndex',
  'insertStochasticVolModel',
  'setHierarchy',
]);
chain(wasm.ScheduleBuilder, [
  'frequency',
  'stubRule',
  'grid',
  'adjustWith',
  'unadjusted',
  'paymentLagDays',
  'fixingLagBusinessDays',
]);

/**
 * Namespaced TypeScript entry points for core calculations and types.
 * @example
 * ```typescript
 * import init, { core } from "finstack-quant-wasm";
 * await init();
 * console.log(core.mean([1, 2, 3]));
 * ```
 */
export const core = {
  ratingLevelTryNew: wasm.ratingLevelTryNew,
  scorecardScaleTryNew: wasm.scorecardScaleTryNew,
  scorecardScaleClassify: wasm.scorecardScaleClassify,
  scorecardScaleLevelPosition: wasm.scorecardScaleLevelPosition,
  ratingScaleEntryTryNew: wasm.ratingScaleEntryTryNew,
  sabrParameterDataNew: wasm.sabrParameterDataNew,
  Currency: wasm.Currency,
  Money: wasm.Money,
  Rate: wasm.Rate,
  Bps: wasm.Bps,
  CreditRating: wasm.CreditRating,
  Attributes: wasm.Attributes,
  RoundingMode: wasm.RoundingMode,
  FinstackConfig: wasm.FinstackConfig,
  RatingScaleRegistry: wasm.RatingScaleRegistry,
  registryFromConfig: wasm.registryFromConfig,
  ratingScalesExtensionKey: wasm.ratingScalesExtensionKey,
  DayCount: wasm.DayCount,
  DayCountContext: wasm.DayCountContext,
  VolatilityClock: wasm.VolatilityClock,
  Tenor: wasm.Tenor,
  TenorUnit: wasm.TenorUnit,
  createDate: wasm.createDate,
  dateFromEpochDays: wasm.dateFromEpochDays,
  daysSinceEpoch: wasm.daysSinceEpoch,
  HolidayCalendar: wasm.HolidayCalendar,
  adjust: wasm.adjust,
  availableCalendars: wasm.availableCalendars,
  addBusinessDays: wasm.addBusinessDays,
  addWeekdays: wasm.addWeekdays,
  addMonths: wasm.addMonths,
  endOfMonth: wasm.endOfMonth,
  isWeekend: wasm.isWeekend,
  quarter: wasm.quarter,
  fiscalYear: wasm.fiscalYear,
  monthsUntil: wasm.monthsUntil,
  PeriodKind: wasm.PeriodKind,
  PeriodId: wasm.PeriodId,
  FiscalConfig: wasm.FiscalConfig,
  buildPeriods: wasm.buildPeriods,
  buildFiscalPeriods: wasm.buildFiscalPeriods,
  Schedule: wasm.Schedule,
  ScheduleBuilder: wasm.ScheduleBuilder,
  thirdWednesday: wasm.thirdWednesday,
  thirdFriday: wasm.thirdFriday,
  nextImm: wasm.nextImm,
  isImmDate: wasm.isImmDate,
  isCdsDate: wasm.isCdsDate,
  nextCdsDate: wasm.nextCdsDate,
  prevCdsDate: wasm.prevCdsDate,
  prevCdsSemiannualRoll: wasm.prevCdsSemiannualRoll,
  nextSemiannualCdsMaturity: wasm.nextSemiannualCdsMaturity,
  nextThirdFriday: wasm.nextThirdFriday,
  SifmaSettlementClass: wasm.SifmaSettlementClass,
  sifmaSettlementDate: wasm.sifmaSettlementDate,
  nextSifmaSettlement: wasm.nextSifmaSettlement,
  DiscountCurve: wasm.DiscountCurve,
  HazardCurve: wasm.HazardCurve,
  ForwardCurve: wasm.ForwardCurve,
  InflationCurve: wasm.InflationCurve,
  PriceCurve: wasm.PriceCurve,
  BaseCorrelationCurve: wasm.BaseCorrelationCurve,
  CreditIndexData: wasm.CreditIndexData,
  VolSurface: wasm.VolSurface,
  VolCube: wasm.VolCube,
  VolCubeExpirySlice: wasm.VolCubeExpirySlice,
  FxDeltaVolSurface: wasm.FxDeltaVolSurface,
  ScalarTimeSeries: wasm.ScalarTimeSeries,
  InflationIndex: wasm.InflationIndex,
  MarketContext: wasm.MarketContext,
  ConvertedMoney: wasm.ConvertedMoney,
  Discounting: wasm.Discounting,
  FxConversionPolicy: wasm.FxConversionPolicy,
  FxRateResult: wasm.FxRateResult,
  FxMatrix: wasm.FxMatrix,
  FxPairConvention: wasm.FxPairConvention,
  invertFxRate: wasm.invertFxRate,
  applyLowerTriangular: wasm.applyLowerTriangular,
  applyLowerTriangularMany: wasm.applyLowerTriangularMany,
  choleskyDecomposition: wasm.choleskyDecomposition,
  choleskySolve: wasm.choleskySolve,
  symmetricEigen: wasm.symmetricEigen,
  ledoitWolfShrinkage: wasm.ledoitWolfShrinkage,
  mean: wasm.mean,
  variance: wasm.variance,
  populationVariance: wasm.populationVariance,
  stdDev: wasm.stdDev,
  meanVar: wasm.meanVar,
  median: wasm.median,
  finiteMin: wasm.finiteMin,
  finiteMax: wasm.finiteMax,
  finiteCount: wasm.finiteCount,
  logReturns: wasm.logReturns,
  correlation: wasm.correlation,
  covariance: wasm.covariance,
  quantile: wasm.quantile,
  expectedShortfall: wasm.expectedShortfall,
  ols: wasm.ols,
  realizedVariance: wasm.realizedVariance,
  realizedVarianceOhlc: wasm.realizedVarianceOhlc,
  normCdf: wasm.normCdf,
  logNormCdf: wasm.logNormCdf,
  normPdf: wasm.normPdf,
  normCdfWithParams: wasm.normCdfWithParams,
  normPdfWithParams: wasm.normPdfWithParams,
  standardNormalInvCdf: wasm.standardNormalInvCdf,
  studentTCdf: wasm.studentTCdf,
  studentTInvCdf: wasm.studentTInvCdf,
  erf: wasm.erf,
  lnGamma: wasm.lnGamma,
  kahanSum: wasm.kahanSum,
  neumaierSum: wasm.neumaierSum,
  compoundingConvertRate: wasm.compoundingConvertRate,
  compoundingDfFromRate: wasm.compoundingDfFromRate,
  compoundingPeriodic: wasm.compoundingPeriodic,
  compoundingRateFromDf: wasm.compoundingRateFromDf,
  cashFlowGetBalanceDate: wasm.cashFlowGetBalanceDate,
  cashFlowValidate: wasm.cashFlowValidate,
  cashFlowAccrualWithCouponPeriod: wasm.cashFlowAccrualWithCouponPeriod,
  cashFlowWithAccrual: wasm.cashFlowWithAccrual,
  cashFlowWithPrincipal: wasm.cashFlowWithPrincipal,
  cfKindIsCashSettlement: wasm.cfKindIsCashSettlement,
  cfKindIsCoupon: wasm.cfKindIsCoupon,
  cfKindIsPrincipalLike: wasm.cfKindIsPrincipalLike,
  cfKindFromName: wasm.cfKindFromName,
  schema,
};
