import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './econ/schema.js';

/**
 * Econometric estimation, inference and macroeconomic models.
 *
 * Numeric matrices accept rows or flat row-major buffers. Supply observation
 * arrays in one common order and use the Rust schema's field names in specs.
 * @example
 * ```typescript
 * import init, { core, econ } from "finstack-quant-wasm";
 * await init();
 * const fit = econ.linear(new Float64Array([-2, -1, 0, 1, 2]), [0, 0, 2, 3, 5], {
 *   names: ["x"], intercept: true, covariance: "hc0", level: 0.95
 * });
 * const forecast = econ.predict(fit, [[0], [1]], ["x"]);
 * const table = econ.coefficientTable(fit);
 * if (table.columns.length !== 8) throw new Error("missing coefficients");
 * const check = (value: number, target: number) => {
 *   if (!(Math.abs(value - target) < 1e-8)) throw new Error("unexpected estimate");
 * };
 * check(forecast.mean[0], 2);
 * check(forecast.mean[1], 3.3);
 * const spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16];
 * const test = econ.adf(spread, { lags: 1, regression: "constant" });
 * // OLS, MacKinnon constant-case p-value and log increment dispersion slope.
 * check(test.p_value, 0.33222042737733815);
 * check(econ.hurst(spread, 4).exponent, 0.45602317694649647);
 * const { half_life: halfLife } = econ.meanReversion(spread);
 * if (halfLife === null || halfLife === undefined) throw new Error("expected a half-life");
 * check(halfLife, 1.4406486828235685);
 * const mean = (data: Float64Array | number[]) => {
 *   const value = core.mean(data);
 *   if (value === undefined) throw new Error("empty sample");
 *   return value;
 * };
 * const average = econ.metricTest(spread, null,
 *   mean,
 *   { seed: 42, block_length: 2, null_value: 18 }
 * );
 * // 999 circular block draws, seed 42. Columns are spread and spread gap.
 * check(average.estimate, 17.8125);
 * check(average.p_value, 0.903);
 * const family = econ.jointMetricTest(
 *   [[10, 10], [12, 11], [13, 11], [17, 14], [15, 11], [19, 14], [22, 16], [21, 14], [24, 16], [22, 13], [20, 10], [23, 12], [17, 5], [19, 6], [15, 1], [16, 1]],
 *   rows => ({
 *     meanSpread: mean(rows.map(row=>row[0])),
 *     meanGap: mean(rows.map(row=>row[1])),
 *   }),
 *   { names: ["spread", "gap"], seed: 42, block_length: 2 }
 * );
 * check(family.metrics[0].estimate, 10.3125);
 * check(family.metrics[1].estimate, 17.8125);
 * check(family.metrics[0].adjusted_p_value, 0.001);
 * check(family.metrics[1].adjusted_p_value, 0.001);
 * const comparison = econ.sharpeTest(
 *   [0.02, -0.01, 0.01, 0.03, -0.02, 0.01, 0.01, -0.01],
 *   [-0.01, -0.02, 0.01, 0.01, 0.01, 0.02, 0.01, -0.02],
 *   { periods_per_year: 12, bandwidth: 1, level: 0.95 }
 * );
 * check(comparison.difference, 0.7458084010846013);
 * check(comparison.p_value, 0.5931696916599634);
 * ```
 */
export const econ = {
  schema,
  folds: wasm.folds,
  penalized: wasm.penalized,
  predictPenalized: wasm.predictPenalized,
  encompassing: wasm.encompassing,
  modelConfidenceSet: wasm.modelConfidenceSet,
  recalibrate: wasm.recalibrate,
  evaluateSignals: wasm.evaluateSignals,
  signalsTable: wasm.signalsTable,
  eventStudy: wasm.eventStudy,
  eventStudyTable: wasm.eventStudyTable,
  predictive: wasm.predictive,
  predictiveTable: wasm.predictiveTable,
  mixedEffects: wasm.mixedEffects,
  predictMixed: wasm.predictMixed,
  breaks: wasm.breaks,
  nardl: wasm.nardl,
  dynamicPanel: wasm.dynamicPanel,
  survival: wasm.survival,
  competingRisks: wasm.competingRisks,
  predictSurvival: wasm.predictSurvival,
  facilityPath: wasm.facilityPath,
  evaluateSurvival: wasm.evaluateSurvival,
  migration: wasm.migration,
  predictMigration: wasm.predictMigration,
  evaluateMigration: wasm.evaluateMigration,
  localProjection: wasm.localProjection,
  panelProjection: wasm.panelProjection,
  dynamicFactor: wasm.dynamicFactor,
  factorNowcast: wasm.factorNowcast,
  news: wasm.news,
  regime: wasm.regime,
  threshold: wasm.threshold,
  dynamicRegression: wasm.dynamicRegression,
  ecm: wasm.ecm,
  vecm: wasm.vecm,
  vecmTable: wasm.vecmTable,
  varFevdTable: wasm.varFevdTable,
  penalizedTable: wasm.penalizedTable,
  encompassingTable: wasm.encompassingTable,
  modelConfidenceSetTable: wasm.modelConfidenceSetTable,
  mixedEffectsTable: wasm.mixedEffectsTable,
  newsTable: wasm.newsTable,
  dynamicFactorTable: wasm.dynamicFactorTable,
  quantileTable: wasm.quantileTable,
  rollingLinearTable: wasm.rollingLinearTable,
  didTable: wasm.didTable,
  correlogramTable: wasm.correlogramTable,
  garchTable: wasm.garchTable,
  regimeTable: wasm.regimeTable,
  kalmanTable: wasm.kalmanTable,
  arimaTable: wasm.arimaTable,
  forecastSummaryTable: wasm.forecastSummaryTable,
  decomposeTable: wasm.decomposeTable,
  spreadStudyTable: wasm.spreadStudyTable,
  riskReplayTable: wasm.riskReplayTable,
  pcaTable: wasm.pcaTable,
  equilibriumTable: wasm.equilibriumTable,
  balanceTable: wasm.balanceTable,
  explainForecastTable: wasm.explainForecastTable,
  dccScoresTable: wasm.dccScoresTable,
  jointMetricTable: wasm.jointMetricTable,
  trialStdDev: wasm.trialStdDev,
  dcc: wasm.dcc,
  bvar: wasm.bvar,
  sample: wasm.sample,
  ardl: wasm.ardl,
  predictArdl: wasm.predictArdl,
  nowcast: wasm.nowcast,
  nowcastTable: wasm.nowcastTable,
  conditionalVar: wasm.conditionalVar,
  conditionalVarTable: wasm.conditionalVarTable,
  combineForecasts: wasm.combineForecasts,
  simulateArdl: wasm.simulateArdl,
  ardlSimulationTable: wasm.ardlSimulationTable,
  releasesAsOf: wasm.releasesAsOf,
  spliceDrivers: wasm.spliceDrivers,
  explainForecast: wasm.explainForecast,
  evaluateForecasts: wasm.evaluateForecasts,
  forecastScoresTable: wasm.forecastScoresTable,
  forecastErrorsTable: wasm.forecastErrorsTable,
  evaluateEvents: wasm.evaluateEvents,
  eventReviewsTable: wasm.eventReviewsTable,
  linear: wasm.linear,
  rollingLinear: wasm.rollingLinear,
  waldTest: wasm.waldTest,
  wildCluster: wasm.wildCluster,
  adoption: wasm.adoption,
  andersonRubinSet: wasm.andersonRubinSet,
  attention: wasm.attention,
  attentionLogit: wasm.attentionLogit,
  autocovariances: wasm.autocovariances,
  bacon: wasm.bacon,
  binscatter: wasm.binscatter,
  censored: wasm.censored,
  choice: wasm.choice,
  compareGroups: wasm.compareGroups,
  countRegression: wasm.countRegression,
  customCovariance: wasm.customCovariance,
  density: wasm.density,
  densityJump: wasm.densityJump,
  discontinuity: wasm.discontinuity,
  goodnessOfFit: wasm.goodnessOfFit,
  heckman: wasm.heckman,
  kClass: wasm.kClass,
  localSmooth: wasm.localSmooth,
  modelSearch: wasm.modelSearch,
  nonlinearGmm: wasm.nonlinearGmm,
  normality: wasm.normality,
  panelArdl: wasm.panelArdl,
  panelChoice: wasm.panelChoice,
  panelErrors: wasm.panelErrors,
  panelIv: wasm.panelIv,
  panelTest: wasm.panelTest,
  penaltyPath: wasm.penaltyPath,
  quantileInference: wasm.quantileInference,
  regressionDiagnostic: wasm.regressionDiagnostic,
  resistant: wasm.resistant,
  sandwich: wasm.sandwich,
  smm: wasm.smm,
  spline: wasm.spline,
  staticPanel: wasm.staticPanel,
  systemGmm: wasm.systemGmm,
  systems: wasm.systems,
  chowTest: wasm.chowTest,
  cusumTest: wasm.cusumTest,
  predict: wasm.predict,
  logit: wasm.logit,
  predictLogit: wasm.predictLogit,
  quantile: wasm.econQuantile,
  predictQuantile: wasm.predictQuantile,
  robust: wasm.robust,
  predictRobust: wasm.predictRobust,
  coefficientTable: wasm.coefficientTable,
  fixedEffects: wasm.fixedEffects,
  panelDependence: wasm.panelDependence,
  iv: wasm.iv,
  andersonRubin: wasm.andersonRubin,
  gmm: wasm.gmm,
  did: wasm.did,
  rd: wasm.rd,
  pca: wasm.pca,
  projectPca: wasm.projectPca,
  reconstructPca: wasm.reconstructPca,
  correlogram: wasm.correlogram,
  hp: wasm.hp,
  spectrum: wasm.spectrum,
  metricTest: wasm.metricTest,
  jointMetricTest: wasm.jointMetricTest,
  adjustPValues: wasm.adjustPValues,
  sharpeTest: wasm.sharpeTest,
  deflatedSharpe: wasm.deflatedSharpe,
  realityCheck: wasm.realityCheck,
  spaTest: wasm.spaTest,
  forwardReturns: wasm.forwardReturns,
  signalStudy: wasm.signalStudy,
  signalStudyTable: wasm.signalStudyTable,
  famaMacbeth: wasm.famaMacbeth,
  famaMacbethTable: wasm.famaMacbethTable,
  adf: wasm.adf,
  kpss: wasm.kpss,
  hurst: wasm.hurst,
  varianceRatio: wasm.varianceRatio,
  varianceRatioTable: wasm.varianceRatioTable,
  meanReversion: wasm.meanReversion,
  halfLifeInterval: wasm.halfLifeInterval,
  ouFit: wasm.ouFit,
  engleGranger: wasm.engleGranger,
  johansen: wasm.johansen,
  reversionReport: wasm.reversionReport,
  reversionTable: wasm.reversionTable,
  spreadStudy: wasm.spreadStudy,
  archLm: wasm.archLm,
  distributionFit: wasm.distributionFit,
  garch: wasm.garch,
  volatilityForecast: wasm.volatilityForecast,
  riskBacktest: wasm.riskBacktest,
  riskReplay: wasm.riskReplay,
  var: wasm.econVar,
  selectLags: wasm.selectLags,
  arima: wasm.arima,
  kalman: wasm.kalman,
  leontief: wasm.leontief,
  balance: wasm.balance,
  decompose: wasm.decompose,
  equilibrium: wasm.equilibrium,
  bellman: wasm.bellman,
  transform: wasm.transform,
  inverseTransform: wasm.inverseTransform,
};
