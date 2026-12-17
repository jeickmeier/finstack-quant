import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './econ/schema.js';

/**
 * Econometric estimation, inference and macroeconomic models.
 *
 * Numeric matrices accept rows or flat row-major buffers. Supply observation
 * arrays in one common order and use the Rust schema's field names in specs.
 * @example
 * ```typescript
 * import init, { econ } from "finstack-quant-wasm";
 * await init();
 * const fit = econ.linear(new Float64Array([-2, -1, 0, 1, 2]), [0, 0, 2, 3, 5], {
 *   names: ["x"], intercept: true, covariance: "hc0", level: 0.95
 * });
 * const forecast = econ.predict(fit, [[0], [1]], ["x"]);
 * const table = econ.coefficientTable(fit);
 * console.log(forecast.mean, table.columns.map((column) => column.name));
 * const spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16];
 * const test = econ.adf(spread, { lags: 1, regression: "constant" });
 * console.log(test.p_value, econ.hurst(spread, 4).exponent, econ.meanReversion(spread).half_life);
 * const average = econ.metricTest(spread, null,
 *   sample => sample.reduce((sum, x) => sum + x, 0) / sample.length,
 *   { seed: 42, block_length: 2, null_value: 18 }
 * );
 * console.log(average.estimate, average.p_value);
 * const family = econ.jointMetricTest(
 *   spread.map((v, i) => [v, i]),
 *   rows => ({
 *     meanSpread: rows.reduce((sum, row) => sum + row[0], 0) / rows.length,
 *     meanGap: rows.reduce((sum, row) => sum + row[0] - row[1], 0) / rows.length,
 *   }),
 *   { names: ["a", "b"], seed: 42, block_length: 2 }
 * );
 * console.log(family.metrics.map(test => [test.name, test.adjusted_p_value]));
 * const comparison = econ.sharpeTest(
 *   [0.02, -0.01, 0.01, 0.03, -0.02, 0.01, 0.01, -0.01],
 *   [-0.01, -0.02, 0.01, 0.01, 0.01, 0.02, 0.01, -0.02],
 *   { periods_per_year: 12, bandwidth: 1, level: 0.95 }
 * );
 * console.log(comparison.difference, comparison.p_value);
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
  eventStudy: wasm.eventStudy,
  predictive: wasm.predictive,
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
  dcc: wasm.dcc,
  bvar: wasm.bvar,
  sample: wasm.sample,
  ardl: wasm.ardl,
  predictArdl: wasm.predictArdl,
  nowcast: wasm.nowcast,
  conditionalVar: wasm.conditionalVar,
  combineForecasts: wasm.combineForecasts,
  simulateArdl: wasm.simulateArdl,
  explainForecast: wasm.explainForecast,
  evaluateForecasts: wasm.evaluateForecasts,
  evaluateEvents: wasm.evaluateEvents,
  linear: wasm.linear,
  rollingLinear: wasm.rollingLinear,
  waldTest: wasm.waldTest,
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
  metricTest: wasm.metricTest,
  jointMetricTest: wasm.jointMetricTest,
  adjustPValues: wasm.adjustPValues,
  sharpeTest: wasm.sharpeTest,
  deflatedSharpe: wasm.deflatedSharpe,
  realityCheck: wasm.realityCheck,
  spaTest: wasm.spaTest,
  forwardReturns: wasm.forwardReturns,
  signalStudy: wasm.signalStudy,
  famaMacbeth: wasm.famaMacbeth,
  adf: wasm.adf,
  kpss: wasm.kpss,
  hurst: wasm.hurst,
  varianceRatio: wasm.varianceRatio,
  meanReversion: wasm.meanReversion,
  halfLifeInterval: wasm.halfLifeInterval,
  ouFit: wasm.ouFit,
  engleGranger: wasm.engleGranger,
  johansen: wasm.johansen,
  reversionReport: wasm.reversionReport,
  spreadStudy: wasm.spreadStudy,
  markovSwitching: wasm.markovSwitching,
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
