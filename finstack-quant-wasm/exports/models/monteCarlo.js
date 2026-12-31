import * as wasm from '../../pkg/finstack_quant_wasm.js';

/**
 * Namespaced TypeScript entry points for Monte Carlo calculations.
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const contract = models.optionContractParams({ spot: 100, strike: 100, rate: 0.05, dividend_yield: 0, time_to_expiry: 1, option_type: "call" });
 * const heston = models.hestonParams({ v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 });
 * const { estimate } = models.monteCarlo.priceHeston(contract, heston, {
 *   time_grid: { type: "uniform", expiry: 1, num_steps: 52 },
 *   num_paths: 5000,
 *   seed: "42",
 *   currency: "USD",
 *   antithetic: false,
 *   use_parallel: false,
 * });
 * console.log(estimate.mean.amount, estimate.mean.currency);
 * ```
 */
export const monteCarlo = {
  EuropeanPricer: wasm.EuropeanPricer,
  PathDependentPricer: wasm.PathDependentPricer,
  LsmcPricer: wasm.LsmcPricer,
  monteCarloResult: wasm.monteCarloResult,
  priceHeston: wasm.priceHeston,
  simulatePaths: wasm.simulatePaths,
  strongError: wasm.strongError,
  pathStatistics: wasm.pathStatistics,
  estimatePanel: wasm.estimatePanel,
  finiteDiffDelta: wasm.finiteDiffDelta,
  finiteDiffGamma: wasm.finiteDiffGamma,
  relativeStderr: wasm.relativeStderr,
};
