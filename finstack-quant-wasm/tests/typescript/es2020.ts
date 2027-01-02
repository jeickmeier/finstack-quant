import {
  analytics,
  cashflows,
  core,
  econ,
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
  type AdfSpec,
  type AdfTest,
  type ArdlFit,
  type ArdlPrediction,
  type ArdlPredictionSpec,
  type ArdlSimulation,
  type ArdlSimulationSpec,
  type ArdlSpec,
  type BootstrapSpec,
  type CombinationResult,
  type CombinationSpec,
  type ConditionalVarFit,
  type ConditionalVarSpec,
  type ExplanationSpec,
  type ForecastEvaluation,
  type ForecastExplanation,
  type HurstFit,
  type InstrumentTest,
  type JointMetricSpec,
  type JointMetricTest,
  type GarchFit,
  type NowcastFit,
  type NowcastSpec,
  type RiskBacktest,
  type WaldTest,
  type CustomCovarianceFit,
  type MomentFit,
  type MomentSpec,
  type WildClusterSpec,
  type WildClusterTest,
  type LinearFit,
  type LinearSpec,
  type LogitFit,
  type LogitSpec,
  type MeanReversion,
  type MetricSpec,
  type MetricTest,
  type PanelDependence,
  type PanelIndex,
  type PcaFit,
  type Prediction,
  type QuantileFit,
  type QuantilePrediction,
  type RobustFit,
  type SharpeSpec,
  type SharpeTest,
  type PnlBucketShare,
  type MaterializationPhases,
  type MaterializationReport,
  type WasmOwned,
  type ValuationResult,
  type TableEnvelope,
} from '../../index.js';

const numberValues: number[] = [0, 1, 1, 0.99];
const typedValues = new Float64Array(numberValues);

// Econ accepts flat numeric buffers or checked rows and returns plain schema values.
const predictorSpec: LinearSpec = { names: ['x'], intercept: true, covariance: 'hc0', level: 0.95 };
const linearFit: LinearFit = econ.linear(typedValues, numberValues, predictorSpec);
linearFit.covariance[0][1] satisfies number;
linearFit.lower[0] satisfies number | null;
// @ts-expect-error A term can lack support for a coefficient interval.
linearFit.upper[0] satisfies number;
econ.predict(linearFit, typedValues, ['x']) satisfies Prediction;
econ.predict(linearFit, typedValues, ['x']).lower[0] satisfies number;
econ.coefficientTable(linearFit).columns[0].name satisfies string;
// @ts-expect-error Prediction must use the ordered string labels from estimation.
econ.predict(linearFit, typedValues, [1]);
const logitSpec: LogitSpec = { names: ['x'], intercept: true, ridge: 0.25 };
const logitFit: LogitFit = econ.logit(typedValues, [0, 1, 0, 1], logitSpec);
logitFit.probabilities satisfies number[];
econ.predictLogit(logitFit, [[0], [1]], ['x']) satisfies Float64Array;
// @ts-expect-error Probability prediction requires a fitted logit model.
econ.predictLogit(linearFit, typedValues, ['x']);
// @ts-expect-error Ridge strength must be a number.
econ.logit(typedValues, [0, 1, 0, 1], { ...logitSpec, ridge: '0.25' });
const ardlX = Array.from({ length: 12 }, (_, t) => [(t * 3 + 1) % 7]);
const ardlY: Array<number | null> = Array.from(
  { length: 12 },
  (_, t) => 1 + 0.4 * (t % 5) + 0.5 * ardlX[t][0]
);
const ardlPeriods = Array.from({ length: 12 }, (_, t) => t);
const ardlSpec: ArdlSpec = { names: ['orders'], orders: [{ p: 1, q: 0 }], seasonal: false };
const ardlFit: ArdlFit = econ.ardl(ardlX, ardlY, new Int32Array(ardlPeriods), ardlSpec);
const ardlPredSpec: ArdlPredictionSpec = {
  history: [[11, 5]],
  drivers: [
    [11, [3]],
    [12, [4]],
  ],
  end: 12,
};
econ.predictArdl(ardlFit, ardlPredSpec) satisfies ArdlPrediction;
const nowcastSpec: NowcastSpec = {
  entity: 'macro',
  targets: ['output'],
  releases: Array.from({ length: 9 }, (_, p) => ({
    id: `q-${p}`,
    entity: 'macro',
    name: 'output',
    period: p,
    period_end: p * 90,
    available: p * 90 + 10,
    value: 1.5 + 0.3 * (((3 * p + 2) % 7) + 1) + 0.2 * (p % 4),
  })),
  monthly: Array.from({ length: 9 }, (_, p) => ({
    id: `ord-${p}-1`,
    name: 'orders',
    period: p,
    month: 1,
    available: p * 90 - 40,
    value: ((3 * p + 2) % 7) + 1,
  })),
  rules: [
    { target: 'output', indicator: 'orders', aggregation: 'sum', weights: null, growth: false },
  ],
  first: 8,
  last: 8,
  period_end: 720,
  cutoff: 710,
  min_history: 4,
  min_errors: 2,
};
econ.nowcast(nowcastSpec) satisfies NowcastFit;
const cvarSpec: ConditionalVarSpec = {
  names: ['orders'],
  history: ardlPeriods.map((t) => [t, [ardlX[t][0]]]),
  current: 11,
  end: 12,
  max_lags: 1,
};
const cvarFit: ConditionalVarFit = econ.conditionalVar(cvarSpec);
const combSpec: CombinationSpec = {
  combination: { models: ['m1', 'm2'], method: 'equal', window: 2 },
  history: [{ decision: 10, actual: 3, forecasts: [4, 5] }],
  current: [10, 6],
};
econ.combineForecasts(combSpec) satisfies CombinationResult;
const simSpec: ArdlSimulationSpec = {
  fit: ardlFit,
  history: [[11, 5]],
  drivers: [],
  path: cvarFit.paths[0],
  end: 12,
  simulation: { seed: 42, replications: 8, retain_draws: false },
};
econ.simulateArdl(simSpec) satisfies ArdlSimulation;
const explanationSpec: ExplanationSpec = {
  target: 'sales',
  period: 4,
  decision: 49,
  components: [{ model: 'seasonal', forecast: 12, weight: 1 }],
  actual: { first: 11, first_day: 60 },
};
const explanation: ForecastExplanation = econ.explainForecast(explanationSpec);
explanation.error?.residual_error satisfies number | null | undefined;
explanation.update?.change satisfies number | undefined;
econ.andersonRubin(
  [],
  [0, 6, 0, 6, 6, 12, 6, 12],
  [0, 2, 0, 2, 2, 4, 2, 4],
  [[0], [0], [0], [0], [1], [1], [1], [1]],
  {
    controls: [],
    instruments: ['z'],
    treatment: 'd',
    intercept: true,
    covariance: 'classical',
    level: 0.95,
  },
  3
) satisfies InstrumentTest;
// @ts-expect-error ARDL periods must be numbers or Int32Array.
econ.ardl(ardlX, ardlY, ['2025Q1'], ardlSpec);
// @ts-expect-error Forecast explanations require dated model contributions.
econ.explainForecast(ardlSpec);
const evaluation: ForecastEvaluation = econ.evaluateForecasts({
  models: ['peer', 'trend'],
  loss: 'squared',
  as_of: 30,
  schedule: [
    {
      id: 's',
      issuer: 'A',
      target: 'sales',
      unit: 'USD',
      origin: 1,
      origin_end: 10,
      period: 2,
      period_end: 20,
      decision: 10,
      cutoff: 9,
      slot: 'close',
      scenario: 'base',
      cohort: 'industrial',
    },
  ],
  forecasts: ['peer', 'trend'].map((model, value) => ({
    model,
    value,
    schedule_id: 's',
    issued: 9,
  })),
  actuals: [{ id: 'r', issuer: 'A', target: 'sales', period: 2, available: 20, value: 2 }],
});
evaluation.summaries[0].comparisons[0].mean_difference satisfies number;
const panel: PanelIndex = {
  entities: [1, 1, 1, 2, 2, 2],
  periods: [1, 2, 3, 1, 2, 3],
  time_effects: false,
};
const withinFit = econ.fixedEffects([1, -2, 1, 1, -2, 1], [0, -2, 2, 0, -2, 2], {
  names: ['x'],
  panel,
  covariance: 'cr0_two_way',
  level: 0.95,
});
withinFit.entities satisfies number[];
withinFit.periods satisfies number[];
withinFit.residual_tolerances satisfies number[];
econ.panelDependence(withinFit) satisfies PanelDependence;
econ.linear(typedValues, numberValues, {
  ...predictorSpec,
  covariance: 'cr1_two_way',
  clusters: [1, 1, 2, 2],
  other_clusters: [1, 2, 1, 2],
}) satisfies LinearFit;
const bootstrap: BootstrapSpec = { seed: 42, replications: 20, clusters: [1, 1, 2, 2] };
const quantileFit: QuantileFit = econ.quantile([], typedValues, {
  names: [],
  intercept: true,
  quantiles: [0.25, 0.75],
  bootstrap,
});
econ.predictQuantile(quantileFit, [], []) satisfies QuantilePrediction;
const robustFit: RobustFit = econ.robust([[1], [2], [3], [4]], typedValues, {
  names: ['x'],
  intercept: true,
  bootstrap,
});
econ.predictRobust(robustFit, typedValues, ['x']) satisfies Float64Array;
const pcaFit: PcaFit = econ.pca(
  [
    [1, 2],
    [3, 1],
    [1, 4],
  ],
  {
    names: ['a', 'b'],
    standardize: true,
    threshold: 0.9,
  }
);
const componentScores: number[][] = econ.projectPca(pcaFit, [[4, 3]], ['a', 'b']);
econ.reconstructPca(pcaFit, componentScores) satisfies number[][];
// @ts-expect-error Each quantile fit needs numerical probability levels.
econ.quantile([], numberValues, { names: [], intercept: true, quantiles: ['median'] });
// @ts-expect-error An OLS fit cannot supply the weights and scale of a robust fit.
econ.predictRobust(linearFit, typedValues, ['x']);
// @ts-expect-error The original training variable labels are required.
econ.projectPca(pcaFit, typedValues);
econ.linear([[1], [2], [3], [4]], typedValues, predictorSpec).residuals satisfies number[];
econ.transform(numberValues, 2) satisfies Float64Array;
const metricSpec: MetricSpec = { seed: 42, block_length: 1 };
const mean = (sample: Float64Array) => sample.reduce((sum, x) => sum + x, 0) / sample.length;
econ.metricTest(typedValues, null, mean, metricSpec) satisfies MetricTest;
econ.metricTest(typedValues, [1, 3, 2, 4], mean, metricSpec).p_value satisfies number;
// @ts-expect-error A metric must return its result synchronously.
econ.metricTest(typedValues, null, async () => 1, metricSpec);
const jointSpec: JointMetricSpec = {
  names: ['fund', 'benchmark'],
  seed: 42,
  block_length: 2,
  adjustment: 'romano_wolf',
};
const jointFit: JointMetricTest = econ.jointMetricTest(
  typedValues,
  (rows) => ({ active: rows[0][0] - rows[0][1] }),
  jointSpec
);
jointFit.metrics[0].adjusted_p_value satisfies number;
// @ts-expect-error A one-sided interval can have an unbounded endpoint.
jointFit.metrics[0].simultaneous_lower satisfies number;
// @ts-expect-error A joint metric callback must return finite numbers synchronously.
econ.jointMetricTest(typedValues, async () => 1, jointSpec);
econ.adjustPValues([0.02, 0.3], 'holm') satisfies Float64Array;
// @ts-expect-error Romano–Wolf requires common resamples.
econ.adjustPValues([0.02, 0.3], 'romano_wolf');
const hacFit = econ.linear(typedValues, numberValues, {
  ...predictorSpec,
  covariance: { hac: { bandwidth: 1, kernel: 'bartlett' } },
});
const wildSpec = {
  names: [],
  intercept: true,
  term: 'intercept',
  clusters: [1, 2, 3],
  nulls: [0],
  level: 0.75,
  restricted: true,
  weights: 'exact',
  draws: [],
} satisfies WildClusterSpec;
econ.wildCluster([], [1, 2, 3], wildSpec) satisfies WildClusterTest;
const moments = {
  parameters: ['location'],
  moments: ['mean'],
  initial: [2],
  observed: [[1], [2], [6]],
  weighting: 'identity',
} satisfies MomentSpec;
econ.nonlinearGmm(moments, (p) => [p, p, p]) satisfies MomentFit;
econ.smm(
  { model: moments, simulation_length: 3, burn_in: 0, innovations: [0, 0, 0] },
  ({ parameters }) => [parameters, parameters, parameters]
) satisfies MomentFit;
const interceptOnly = { names: [], intercept: true, x: [[], []], y: [0, 2] };
econ.customCovariance(interceptOnly, ({ names }) => ({
  names,
  matrix: [[0.5]],
})) satisfies CustomCovarianceFit;
// @ts-expect-error Covariance estimators must label both axes.
econ.customCovariance(interceptOnly, () => ({ matrix: [[0.5]] }));
// @ts-expect-error Moment callbacks must return their rows synchronously.
econ.nonlinearGmm(moments, async (p) => [p, p, p]);
econ.waldTest(hacFit, { restrictions: [[0, 1]], targets: [1] }) satisfies WaldTest;
const garchFit: GarchFit = econ.garch(typedValues, { model: 'egarch', distribution: 'student_t' });
econ.volatilityForecast(garchFit, { horizon: 1, seed: 42 }).variance satisfies number[];
econ.riskBacktest(numberValues, typedValues, null, { confidence: 0.95 }) satisfies RiskBacktest;
const sharpeSpec: SharpeSpec = { periods_per_year: 12, bandwidth: 1, level: 0.95 };
econ.sharpeTest(typedValues, [0.1, -0.1, 0.2, 0.05], sharpeSpec) satisfies SharpeTest;
const adfSpec: AdfSpec = { lags: 0, regression: 'constant' };
econ.adf(typedValues, adfSpec) satisfies AdfTest;
// @ts-expect-error Regression must use a supported deterministic term.
econ.adf(typedValues, { ...adfSpec, regression: 'quadratic' });
econ.hurst(typedValues, 2) satisfies HurstFit;
econ.hp({ y: [1, 2, 3], lambda: 1, iterations: 1 }).cycle satisfies number[];
econ.spectrum({ y: [0, 1, 0, -1], demean: true, taper: 0, overlap: 0, smooth: 0 })
  .power satisfies number[];
const reversion: MeanReversion = econ.meanReversion(numberValues);
// @ts-expect-error Nonstationary AR coefficients have no finite reversion half-life.
reversion.half_life satisfies number;
econ.selectLags(typedValues, { names: ['x'], lags: 1, intercept: false, horizon: 1 }).scores[0]
  .bic satisfies number;
// @ts-expect-error Required outcome rows cannot contain nulls.
econ.linear(typedValues, [1, 2, null, 3], predictorSpec);
// @ts-expect-error Covariance must use a supported wire label.
econ.linear(typedValues, numberValues, { ...predictorSpec, covariance: 'unknown' });
const adoptionSpec = {
  entities: [0, 0, 1, 1],
  periods: [0, 1, 0, 1],
  level: 0.95,
};
const adoption = econ.did(numberValues, [false, true, false, false], adoptionSpec);
adoption.simple.unavailable satisfies string | null | undefined;
// @ts-expect-error A singleton comparison can lack inferential support.
adoption.simple.lower satisfies number;
// @ts-expect-error Treatment status is a boolean indicator.
econ.did(numberValues, [0, 1, 0, 0], adoptionSpec);

declare const materializationReport: MaterializationReport;
const materializationPhases: MaterializationPhases = materializationReport.phase_nanos;
const materializationParseNanos: number = materializationPhases.parse;
const materializationTimingAvailable: boolean = materializationReport.timing_available;
const materializationDependencies: number = materializationReport.dependencies;

declare const price: () => ValuationResult;
declare const reprice: (shock: number) => ValuationResult;
type RiskLadder = import('../../types/generated/index.js').valuations.RiskLadder;
const ladder = valuations.instruments.riskLadder(reprice) satisfies RiskLadder;
valuations.instruments.riskLadder(reprice, 200, typedValues, 0.1) satisfies RiskLadder;
valuations.instruments.riskLadder(reprice, null, [-5, 0, 5]) satisfies RiskLadder;
valuations.instruments.riskLadderTable(ladder) satisfies TableEnvelope;
// @ts-expect-error The callback must return a valuation synchronously.
valuations.instruments.riskLadder(async () => price());
// @ts-expect-error A bare price omits the instrument, date and currency.
valuations.instruments.riskLadder(() => 1);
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
const positionReport = models.factor.risk.positionRiskReport({
  position_ids: ['A', 'B'],
  source: {
    kind: 'parametric',
    weights: [1, 1],
    covariance: [
      [1, 0],
      [0, 1],
    ],
    compute_incremental: false,
  },
  confidence: 0.95,
  units: 'USD',
  horizon_years: 1,
  budget: { targets: { A: 0, B: 1 }, utilization_threshold: 1 },
});
if (positionReport.budget) {
  const utilization: number = positionReport.budget.positions[0].utilization;
  void utilization;
}

const asianPrice: number = models.asianOptionPrice(asian);
// @ts-expect-error The actual fixing schedule replaces a positional count.
models.asianOptionPrice(asian, 12);
// @ts-expect-error Averaging methods use strict lowercase labels.
models.asianOptionPrice({ ...asian, averaging: 'Geometric' });
// @ts-expect-error A projected time needs its own forward.
models.asianOptionPrice({ ...asian, projected_fixings: [{ time: 1 }] });

const pillarVols: {
  atm: number;
  put_25d: number;
  call_25d: number;
  put_10d?: number;
  call_10d?: number;
} = models.volatility.getFxDeltaPillarVols(fxVolFromArrays, 0);
const fxStrike: number = models.volatility.deltaToStrike(true, 0.25, 1.1, 0.12, 1, 1e-3);
const directFxSigma: number = models.volatility.getFxDeltaVol(
  fxVolFromArrays,
  1,
  1.1,
  1.1,
  'strict',
  1e-3
).sigma;
void directFxSigma;
const fxDelta: number = models.volatility.strikeToDelta(true, 1.12, 1.1, 0.12, 1);
const fxStrikeSurface: InstanceType<typeof core.VolSurface> =
  models.volatility.materializeFxDeltaSurface(
    fxVolFromArrays,
    [1.105, 1.11],
    'vol',
    'FX-STRIKES',
    1e-3
  );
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
// @ts-expect-error This helper does not accept transform parameters.
features.riskScaledWeights([1, -1], ['d', 'd'], [0.1, 0.1], {});

const timeSeriesOp: TimeSeriesOp = 'diff';
const crossSectionalOp: CrossSectionalOp = 'zscore';
const pairwiseOp: PairwiseOp = 'rolling_corr';
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], timeSeriesOp);
features.transformCrossSectional([1, 2], ['d', 'd'], crossSectionalOp);
features.transformCrossSectional([1, 2], ['d', 'd'], crossSectionalOp, undefined, ['g', 'g']);
features.transformCrossSectional([1, 2], ['d', 'd'], crossSectionalOp, undefined, null);
const panelInput = { values: [1, 2], time_key: ['d', 'd'] };
const bucketOp = { family: 'cross_sectional', name: 'q', op: 'quantile_bucket' } as const;
features.transformPanel({ ...panelInput, operations: [{ ...bucketOp, params: { buckets: 2 } }] });
// @ts-expect-error A supplied panel parameter object cannot be null.
features.transformPanel({ ...panelInput, operations: [{ ...bucketOp, params: null }] });
features.transformPanel({
  ...panelInput,
  // @ts-expect-error Panel parameters cannot contain null members.
  operations: [{ ...bucketOp, params: { buckets: null } }],
});
features.transformTimeseriesPairwise([1, 2], [2, 3], ['a', 'a'], ['1', '2'], pairwiseOp);
features.neutralize([1, 0, 0], ['d', 'd', 'd'], [[1, 2, 3]], { output: 'zscore' });
// @ts-expect-error Time-series transforms reject operation-name misspellings.
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], 'rolling_meen');
// @ts-expect-error Cross-sectional selectors belong to their own operation family.
features.transformTimeseries([1, 2], ['a', 'a'], ['1', '2'], 'zscore');
// @ts-expect-error Cross-sectional transforms reject time-series selectors.
features.transformCrossSectional([1, 2], ['d', 'd'], 'returns');
// @ts-expect-error Cross-sectional transforms reject pairwise selectors even with groups.
features.transformCrossSectional([1, 2], ['d', 'd'], 'rolling_corr', undefined, ['g', 'g']);
// @ts-expect-error Explicit null params are rejected; omit or pass undefined.
features.transformCrossSectional([1, 2], ['d', 'd'], crossSectionalOp, null);
// @ts-expect-error Pairwise transforms reject single-series selectors.
features.transformTimeseriesPairwise([1, 2], [2, 3], ['a', 'a'], ['1', '2'], 'rolling_mean');
// @ts-expect-error Retired convenience helper must not exist on features.
void features.transformCrossSectionalGrouped;
// @ts-expect-error Retired convenience helper must not exist on features.
void features.rankToWeights;
// @ts-expect-error Retired convenience helper must not exist on features.
void features.neutralizeAndZscore;

// Native output retains generated nested shapes and stricter emitted-field presence.
declare const valuation: ValuationResult;
const roundingMode:
  | NonNullable<
      import('../../types/generated/index.js').valuations.ValuationResult['meta']['rounding_applied']
    >['mode']
  | undefined = valuation.meta.rounding_applied?.mode;
const valuationExplanation:
  import('../../types/generated/index.js').valuations.ExplanationTrace | undefined =
  valuation.explanation;
// @ts-expect-error Native absence is omitted, never null.
valuation.explanation = null;
// @ts-expect-error Metadata is a complete canonical structure.
valuation.meta = {};
void [roundingMode, valuationExplanation];

const scenarioSpec = scenarios.parseScenarioSpec({ id: 'metadata', operations: [] });
const scenarioName: string | null | undefined = scenarioSpec.name;
scenarioSpec.name = null;
scenarioSpec.description = null;
const horizon = scenarios.computeHorizonReturn('{}', '{}', '2025-01-15', '{}', {
  method: 'parallel',
  execution_policy: 'parallel',
  full_cross_attribution: false,
  residual_abs: 1,
  residual_fraction: 0.001,
}) satisfies HorizonReport;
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
const prepaymentModel: PrepaymentModelSpec = cashflows.prepaymentModelSpecLockout(12, 0.1);
const recoveryModel: RecoveryModelSpec = cashflows.recoveryModelSpecVector([0.6], 6);
cashflows.defaultModelSpecMdr(defaultModel, 1, null);
cashflows.prepaymentModelSpecSmm(prepaymentModel, 1);
cashflows.recoveryModelSpecGetRate(recoveryModel, 1);
// @ts-expect-error rate vectors require numbers
cashflows.prepaymentModelSpecVector(['0.02']);
// @ts-expect-error a default curve cannot replace the base recovery specification
cashflows.recoveryModelSpecGetSeverity(defaultModel, 1);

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
  {
    series_id: 'US-CPI-U',
    reference_base: 'fixture=100',
    seasonally_adjusted: false,
    currency: 'USD',
    selection: 'first',
  },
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

declare const typedBook: ReturnType<typeof portfolio.Portfolio.fromSpec>;
declare const typedConfig: InstanceType<typeof core.FinstackConfig>;
portfolio.primitiveExposures(typedBook, typedMarket, [], typedConfig);
portfolio.primitiveExposures(typedBook, typedMarket, [], null);
// @ts-expect-error primitiveExposures requires a FinstackConfig handle, not a plain object.
portfolio.primitiveExposures(typedBook, typedMarket, [], {});
// @ts-expect-error SectorPeriod requires portfolio_weight and benchmark_weight.
portfolio.brinsonFachler([{ sector: 'A' }], '{}');
// @ts-expect-error TwrrPeriod requires end, beginning_market_value, and ending_market_value.
portfolio.twrrModifiedDietz({ start: '2025-01-01' });
