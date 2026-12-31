import * as wasm from '../../pkg/finstack_quant_wasm.js';

// wasm-bindgen cannot express the caller-selected generic return type of price.
/**
 * Deliver complete paths to a synchronous consumer in bounded chunks.
 * @param onChunk - Synchronous function receiving each dataset in physical path order. An exception, async or generator function, or returned thenable or generator object stops delivery and sets capture.error.
 * @param price - Synchronous function requesting a full path capture.
 * @returns The price result with completion status and streamed count. Discard provisional chunks on failure.
 * @throws TypeError for invalid callbacks, async or generator prices, or prices returning thenables or generator objects. Pricing exceptions propagate.
 * @facadeType <T, U>(onChunk: (chunk: PathDataset) => Exclude<U, PromiseLike<unknown> | Generator | AsyncGenerator>, price: () => Exclude<T, PromiseLike<unknown> | Generator | AsyncGenerator>) => T
 */
function withPathChunks(onChunk, price) {
  return wasm.withPathChunks(onChunk, price);
}

/**
 * Rust-backed projections of actual pricing paths and trees.
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const pricer = new models.monteCarlo.EuropeanPricer(32, 7, false, false);
 * const result = pricer.priceGbm(
 *   { spot: 100, strike: 100, rate: 0.03, dividend_yield: 0, volatility: 0.2, time_to_expiry: 1, option_type: "call" },
 *   { type: "uniform", expiry: 1, num_steps: 4 }, "USD", { mode: "sample", count: 3, seed: "42" }
 * );
 * const paths = result.capture?.paths;
 * if (paths) console.log(paths.pointsTable(), models.capture.pathDense(paths).values);
 * pricer.free();
 * ```
 */
export const capture = {
  withPathChunks,
  pricingCapture: wasm.pricingCapture,
  pathIsComplete: wasm.pathIsComplete,
  path: wasm.path,
  pathTerminalValues: wasm.pathTerminalValues,
  pathDense: wasm.pathDense,
  pathPointsTable: wasm.pathPointsTable,
  pathSimulationTable: wasm.pathSimulationTable,
  pathOutcomesTable: wasm.pathOutcomesTable,
  pathDatasetStatistics: wasm.pathDatasetStatistics,
  pathOutcomeStatistics: wasm.pathOutcomeStatistics,
  pathEventsTable: wasm.pathEventsTable,
  pathEventCounts: wasm.pathEventCounts,
  pathCashflowsTable: wasm.pathCashflowsTable,
  treeNodesTable: wasm.treeNodesTable,
  treeEdgesTable: wasm.treeEdgesTable,
  treeEventsTable: wasm.treeEventsTable,
};
