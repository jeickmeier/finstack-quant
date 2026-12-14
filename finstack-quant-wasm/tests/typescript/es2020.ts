import {
  analytics,
  cashflows,
  core,
  features,
  models,
  portfolio,
  scenarios,
  valuations,
  type AttributionFactor,
  type FactorBrinsonResult,
  type CrossSectionalOp,
  type PairwiseOp,
  type TimeSeriesOp,
  type HorizonReport,
  type PnlBucketShare,
  type MaterializationPhases,
  type MaterializationReport,
  type WasmOwned,
  type ValuationResult,
} from '../../index.js';

const numberValues: number[] = [0, 1, 1, 0.99];
const typedValues = new Float64Array(numberValues);
declare const materializationReport: MaterializationReport;
const materializationPhases: MaterializationPhases = materializationReport.phase_nanos;
const materializationParseNanos: number = materializationPhases.parse;
const materializationTimingAvailable: boolean = materializationReport.timing_available;
const materializationDependencies: number = materializationReport.dependencies;

declare const price: () => ValuationResult;
declare const receive: () => void;
const streamedPrice: ValuationResult = models.capture.withPathChunks((chunk) => {
  chunk.outcomesTable();
  chunk.simulationTable();
}, price);
// @ts-expect-error The consumer must finish before the next chunk arrives.
models.capture.withPathChunks(async () => {}, price);
// @ts-expect-error A price returning a promise outlives its capture scope.
models.capture.withPathChunks(receive, async () => price());
declare const deferredChunk: () => Generator<number>;
declare const deferredPrice: () => AsyncGenerator<ValuationResult>;
// @ts-expect-error Returning a generator leaves the consumer body unexecuted.
models.capture.withPathChunks(deferredChunk, price);
// @ts-expect-error An async generator cannot produce a price synchronously.
models.capture.withPathChunks(receive, deferredPrice);

const discountInputs = {
  id: 'USD-OIS',
  baseDate: '2025-01-01',
  knots: numberValues,
};
const interp = 'monotone_convex';
const extrapolation = 'extend';
const dayCount = 'act_365f';
const discountOptions = { ...discountInputs, interp, extrapolation, dayCount };
const discountFromArray = new core.DiscountCurve(discountOptions);
// @ts-expect-error A discount curve requires an interpolation style.
new core.DiscountCurve({ ...discountInputs, extrapolation, dayCount });
// @ts-expect-error A discount curve requires an extrapolation policy.
new core.DiscountCurve({ ...discountInputs, interp, dayCount });
// @ts-expect-error A discount curve requires a day count.
new core.DiscountCurve({ ...discountInputs, interp, extrapolation });
// @ts-expect-error The constructor rejects validation presets.
new core.DiscountCurve({ ...discountOptions, validationMode: 'market_standard' });
// @ts-expect-error The constructor rejects forward floors.
new core.DiscountCurve({ ...discountOptions, forwardFloor: -0.01 });

const discountFromTyped = new core.DiscountCurve({
  id: 'USD-OIS-TYPED',
  baseDate: '2025-01-01',
  knots: typedValues,
  interp: 'linear',
  extrapolation: 'extend',
  dayCount: 'act_365f',
});

const forwardFromArray = new core.ForwardCurve({
  id: 'USD-SOFR-3M',
  baseDate: '2025-01-01',
  knots: numberValues,
  interp: 'log_linear',
  extrapolation: 'extend',
  dayCount: 'act_360',
  indexTenor: '3M',
});
const forwardFromTyped = new core.ForwardCurve({
  id: 'USD-SOFR-3M-TYPED',
  baseDate: '2025-01-01',
  knots: typedValues,
  interp: 'log_linear',
  extrapolation: 'extend',
  dayCount: 'act_360',
  indexTenor: '3M',
});

const cubeFromArrays = new core.VolCube(
  'USD-SWAPTION',
  [1],
  [5],
  [{ alpha: 0.02, beta: 0.5, rho: 0, nu: 0.3 }],
  [0.04]
);
const cubeFromTyped = new core.VolCube(
  'USD-SWAPTION-TYPED',
  new Float64Array([1]),
  new Float64Array([5]),
  [{ alpha: 0.02, beta: 0.5, rho: 0, nu: 0.3 }],
  new Float64Array([0.04])
);

const context = new core.DayCountContext(null, null, null, [0, 90]);
const period: readonly [number, number] | undefined = context.couponPeriod;
new core.DayCountContext(null, null, null, period);
const clock = new core.VolatilityClock(19723, 'act_365f');
const fxVolFromArrays = new core.FxDeltaVolSurface(
  'EURUSD',
  'EUR/USD',
  [0.25, 1],
  [0.08, 0.09],
  [0.01, 0.012],
  [0.005, 0.006],
  {
    rr10d: [0.02, 0.022],
    bf10d: [0.008, 0.009],
    expiryClock: clock,
  }
);
const fxVolFromTyped = new core.FxDeltaVolSurface(
  'EURUSD-TYPED',
  ['EUR', 'USD'],
  new Float64Array([0.25, 1]),
  new Float64Array([0.08, 0.09]),
  new Float64Array([0.01, 0.012]),
  new Float64Array([0.005, 0.006]),
  {
    rr10d: new Float64Array([0.02, 0.022]),
    bf10d: new Float64Array([0.008, 0.009]),
  }
);

const forwardFactors: Float64Array = forwardFromTyped.factors;
const expiries: Float64Array = fxVolFromTyped.expiries;
const asian = {
  strike: 100,
  option_type: 'call' as const,
  averaging: 'geometric' as const,
  volatility: 0.2,
  payment_time: 1.5,
  payment_df: 0.97,
  observed_fixings: [98],
  projected_fixings: [{ time: 1, forward: 101 }],
};
const asianPrice: number = models.asianOptionPrice(asian);
// @ts-expect-error The actual fixing schedule replaces a positional count.
models.asianOptionPrice(asian, 12);
// @ts-expect-error Averaging methods use strict lowercase labels.
models.asianOptionPrice({ ...asian, averaging: 'Geometric' });
// @ts-expect-error A projected time needs its own forward.
models.asianOptionPrice({ ...asian, projected_fixings: [{ time: 1 }] });

const pillarVols: Float64Array = models.volatility.getFxDeltaPillarVols(fxVolFromArrays, 0);
const fxStrike: number = models.volatility.deltaToStrike(true, 0.25, 1.1, 0.12, 1);
const fxDelta: number = models.volatility.strikeToDelta(true, 1.12, 1.1, 0.12, 1);
const fxStrikeSurface: InstanceType<typeof core.VolSurface> =
  models.volatility.materializeFxDeltaSurface(fxVolFromArrays, [1.105, 1.11], 'vol');
const factorReturns = analytics.constrainedLeastSquares([1], 1, [0.01], [1]);
const factorAttribution: FactorBrinsonResult = portfolio.factorBrinsonAttribution(
  '{}',
  factorReturns
);

const owned: WasmOwned[] = [
  discountFromArray,
  discountFromTyped,
  forwardFromArray,
  forwardFromTyped,
  cubeFromArrays,
  cubeFromTyped,
  clock,
  fxVolFromArrays,
  fxVolFromTyped,
  fxStrikeSurface,
];
owned.forEach((value) => value.free());

void forwardFactors;
void expiries;
void asianPrice;
void pillarVols;
void fxStrike;
void fxDelta;
void factorAttribution;
void materializationParseNanos;
void materializationTimingAvailable;
void materializationDependencies;
void streamedPrice;

features.riskScaledWeights([1, -1], ['d', 'd'], [0.1, 0.1]);
features.rankToWeights([1, 2], ['d', 'd']);
// @ts-expect-error This helper does not accept transform parameters.
features.riskScaledWeights([1, -1], ['d', 'd'], [0.1, 0.1], {});
// @ts-expect-error This helper does not accept transform parameters.
features.rankToWeights([1, 2], ['d', 'd'], {});

const timeSeriesOp: TimeSeriesOp = 'diff';
const crossSectionalOp: CrossSectionalOp = 'zscore';
const pairwiseOp: PairwiseOp = 'rolling_corr';
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], timeSeriesOp);
features.transformCrossSectional([1, 2], ['d', 'd'], crossSectionalOp);
features.transformCrossSectionalGrouped([1, 2], ['d', 'd'], ['g', 'g'], crossSectionalOp);
features.transformTimeseriesPairwise([1, 2], [2, 3], ['a', 'a'], ['1', '2'], pairwiseOp);
features.neutralizeAndZscore([1, 0, 0], ['d', 'd', 'd'], [[1, 2, 3]]);
// @ts-expect-error Time-series transforms reject operation-name misspellings.
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], 'rolling_meen');
// @ts-expect-error Cross-sectional selectors belong to their own operation family.
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], 'zscore');
// @ts-expect-error Cross-sectional transforms reject time-series selectors.
features.transformCrossSectional([1, 2], ['d', 'd'], 'returns');
// @ts-expect-error Grouped cross-sectional transforms reject pairwise selectors.
features.transformCrossSectionalGrouped([1, 2], ['d', 'd'], ['g', 'g'], 'rolling_corr');
// @ts-expect-error Pairwise transforms reject single-series selectors.
features.transformTimeseriesPairwise([1, 2], [2, 3], ['a', 'a'], ['1', '2'], 'rolling_mean');
// @ts-expect-error Neutralization and z-scoring always include an intercept; no parameters exist.
features.neutralizeAndZscore([1, 0, 0], ['d', 'd', 'd'], [[1, 2, 3]], { fit_intercept: false });

// Native output retains generated nested shapes and stricter emitted-field presence.
declare const valuation: ValuationResult;
const roundingMode: import('../../types/generated/index.js').valuations.ValuationResult['meta']['rounding']['mode'] =
  valuation.meta.rounding.mode;
const explanation:
  import('../../types/generated/index.js').valuations.ExplanationTrace | undefined =
  valuation.explanation;
// @ts-expect-error Native absence is omitted, never null.
valuation.explanation = null;
// @ts-expect-error Metadata is a complete canonical structure.
valuation.meta = {};
void [roundingMode, explanation];

const scenarioSpec = scenarios.parseScenarioSpec({ id: 'metadata', operations: [] });
const scenarioName: string | null | undefined = scenarioSpec.name;
scenarioSpec.name = null;
scenarioSpec.description = null;
const horizon = scenarios.computeHorizonReturn(
  '{}',
  '{}',
  '2025-01-15',
  '{}'
) satisfies HorizonReport;
const horizonExplain: string = horizon.explain;
const horizonBuckets: PnlBucketShare[] = horizon.attributionBuckets;
const horizonReturn: number | null | undefined = horizon.summary.total_return;
const horizonAnnualized: number | null | undefined = horizon.summary.annualized_return;
const horizonInitialAmount: string = horizon.initial_value.amount;
const horizonDays: number | null | undefined = horizon.horizon_days;
const horizonFactor: AttributionFactor = 'carry';
const carryContribution: number | null = horizon.summary.factor_contributions[horizonFactor];
const horizonOperations: number = horizon.scenario_report.operations_applied;
// @ts-expect-error Undefined compounded returns must be handled by the caller.
const requiredAnnualized: number = horizon.summary.annualized_return;
// @ts-expect-error Factor keys use canonical Rust attribution names.
void horizon.factor_contributions.rates;
void [
  scenarioName,
  horizonReturn,
  horizonAnnualized,
  horizonInitialAmount,
  horizonDays,
  carryContribution,
  horizonOperations,
  horizonExplain,
  horizonBuckets,
  requiredAnnualized,
];

// Rust tuple schemas must retain both element types and exact tuple lengths.
import type {
  AmortizationSpec,
  CashFlowAccrual,
  DefaultModelSpec,
  PrepaymentModelSpec,
  RecoveryModelSpec,
  StepUpCouponSpec,
} from '../../types/generated/cashflows/cashflows.js';
const defaultModel: DefaultModelSpec = cashflows.defaultModelSpecVector(new Float64Array([0.02]));
const prepaymentModel: PrepaymentModelSpec = cashflows.prepaymentModelSpecCmbsWithLockout(12, 0.1);
const recoveryModel: RecoveryModelSpec = cashflows.recoveryModelSpecWithSeverityVector(
  cashflows.recoveryModelSpecWithLag(0.4, 6),
  [0.6]
);
cashflows.defaultModelSpecMdr(defaultModel, 1);
cashflows.prepaymentModelSpecSmm(prepaymentModel, 1);
cashflows.recoveryModelSpecRecoveryRate(recoveryModel, 1);
// @ts-expect-error rate vectors require numbers
cashflows.prepaymentModelSpecVector(['0.02']);
// @ts-expect-error a default curve cannot replace the base recovery specification
cashflows.recoveryModelSpecWithSeverityVector(defaultModel, [0.6]);

type PrincipalDates = Extract<
  AmortizationSpec,
  { custom_principal: unknown }
>['custom_principal']['items'];
const principalDates: PrincipalDates = [['2025-01-15', { amount: '100', currency: 'USD' }]];
const couponDates: CashFlowAccrual['context']['coupon_period'] = ['2025-01-15', '2025-07-15'];
const absentCouponDates: CashFlowAccrual['context']['coupon_period'] = null;
const couponSteps: StepUpCouponSpec['step_schedule'] = [['2025-01-15', '0.05']];
// @ts-expect-error date-money pairs require a Money object in the second position
const badPrincipalAmount: PrincipalDates = [['2025-01-15', '100']];
// @ts-expect-error dates are ISO strings, not numeric timestamps
const badPrincipalDate: PrincipalDates = [[20250115, { amount: '100', currency: 'USD' }]];
// @ts-expect-error a principal tuple has exactly two elements
const longPrincipal: PrincipalDates = [['2025-01-15', { amount: '100', currency: 'USD' }, 1]];
// @ts-expect-error a coupon period must supply both boundaries
const shortCouponDates: CashFlowAccrual['coupon_period'] = ['2025-01-15'];
// @ts-expect-error a coupon boundary is a date string
const badCouponDate: CashFlowAccrual['coupon_period'] = ['2025-01-15', 20250715];
// @ts-expect-error decimal rates use the Rust string wire representation
const badCouponStep: StepUpCouponSpec['step_schedule'] = [['2025-01-15', 0.05]];
void [
  principalDates,
  couponDates,
  absentCouponDates,
  couponSteps,
  badPrincipalAmount,
  badPrincipalDate,
  longPrincipal,
  shortCouponDates,
  badCouponDate,
  badCouponStep,
];

// Pricing results are typed by the Rust `unchecked_return_type` attributes, not
// `any`: reading a field the result does not declare is an error.
declare const priced: ReturnType<typeof valuations.instruments.priceInstrument>;
// @ts-expect-error `ValuationResult` declares no `notAField`
void priced.notAField;
declare const cashflowBuilder: ReturnType<typeof cashflows.CashFlowSchedule.builder>;
declare const sculpted: ReturnType<typeof cashflows.sculptDebt>;
const capitalizedAmount: string = sculpted.periods[0].capitalized_interest.amount;
cashflowBuilder.amortization({
  sculpted: { items: [['2026-01-01', { amount: '-10', currency: 'USD' }]] },
});
void capitalizedAmount;
// @ts-expect-error the facade's `build(market?)` takes a `MarketContext`, not a string
cashflowBuilder.build('USD-OIS');

declare const typedMarket: InstanceType<typeof core.MarketContext>;
declare const typedMoney: InstanceType<typeof core.Money>;
typedMarket
  .insertPrice('SPOT-DECIMAL', '9007199254740993.25', 'USD')
  .insertPrice('SPOT-MONEY', typedMoney);
const cpiSnapshot = new core.InflationIndex(
  'US-CPI',
  [{ reference_month: '2025-01-01', value: 300, available_on: '2025-02-12' }],
  'USD',
  '2025-03-01'
);
cpiSnapshot.getObservation('2025-01-01').value satisfies number;
cpiSnapshot.free();

// A position reads its instrument back as the envelope its constructor takes and a typed class loads.
declare const heldPosition: InstanceType<typeof portfolio.Position>;
const heldEnvelope = heldPosition.instrument;
heldEnvelope.schema satisfies string;
const heldDeposit = valuations.instruments.Deposit.fromJson(heldEnvelope);
const rebuiltPosition = new portfolio.Position(
  heldPosition.positionId,
  heldEnvelope,
  heldPosition.quantity
);
heldDeposit.free();
rebuiltPosition.free();

const month = core.Tenor.parse('1M');
month.addToDate(0, null, 'unadjusted');
month.toYearsWithContext(0, core.DayCount.act360(), null, 'unadjusted');
// @ts-expect-error An explicit convention is required.
month.addToDate(0, null);
// @ts-expect-error An explicit convention is required.
month.toYearsWithContext(0, core.DayCount.act360(), null);
// @ts-expect-error Use null to omit the calendar.
month.addToDate(0, undefined, 'unadjusted');
// @ts-expect-error Use null to omit the calendar.
month.toYearsWithContext(0, core.DayCount.act360(), undefined, 'unadjusted');
const discountSource = core.DiscountCurve.flat('D', '2025-01-02', 0.04, 'act_365f');
discountSource.zeroRate(1, core.compoundingPeriodic(2));
const projectionMarket = new core.MarketContext();
projectionMarket.insertDiscountWithProjection(discountSource, null);
// @ts-expect-error Only explicit null clears a projection.
projectionMarket.insertDiscountWithProjection(discountSource);
core.PriceCurve.fromDates({
  id: 'P',
  baseDate: '2025-01-02',
  points: [
    ['2025-01-02', 1],
    ['2025-02-03', 2],
  ],
  kind: 'price',
  dayCount: 'bus_252',
  calendarId: 'nyse',
  interp: 'linear',
  extrapolation: 'flat',
});

// @ts-expect-error Dated curves require one named options object.
core.PriceCurve.fromDates('P', '2025-01-02', [], 'price', 'act_365f', 'linear', 'flat');
// @ts-expect-error The typed periodic frequency is numeric.
discountSource.zeroRate(1, { periodic: '2' });
