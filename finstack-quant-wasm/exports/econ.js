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
 * ```
 */
export const econ = {
  schema,
  sample: wasm.sample,
  forecast: wasm.forecast,
  explainForecast: wasm.explainForecast,
  evaluateForecasts: wasm.evaluateForecasts,
  evaluateEvents: wasm.evaluateEvents,
  linear: wasm.linear,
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
  panelIv: wasm.panelIv,
  andersonRubin: wasm.andersonRubin,
  gmm: wasm.gmm,
  did: wasm.did,
  rd: wasm.rd,
  pca: wasm.pca,
  projectPca: wasm.projectPca,
  reconstructPca: wasm.reconstructPca,
  correlogram: wasm.correlogram,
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
