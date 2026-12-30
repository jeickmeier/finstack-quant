import * as wasm from '../../pkg/finstack_quant_wasm.js';

/**
 * Namespaced TypeScript entry points for correlation calculations and types.
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const bounds = models.correlation.correlationBounds(0.1, 0.2);
 * if (bounds !== null) console.log(bounds[0], bounds[1]);
 * ```
 */
export const correlation = {
  creditExposure: wasm.creditExposure,
  creditExposureOneFactor: wasm.creditExposureOneFactor,
  portfolioLossConfig: wasm.portfolioLossConfig,
  CopulaSpec: wasm.CopulaSpec,
  Copula: wasm.Copula,
  RecoverySpec: wasm.RecoverySpec,
  RecoveryModel: wasm.RecoveryModel,
  PortfolioLossResult: wasm.PortfolioLossResult,
  CorrelatedBernoulli: wasm.CorrelatedBernoulli,
  LatentFactorSpec: wasm.LatentFactorSpec,
  LatentFactorKind: wasm.LatentFactorKind,
  LatentSingleFactor: wasm.LatentSingleFactor,
  LatentTwoFactor: wasm.LatentTwoFactor,
  LatentMultiFactor: wasm.LatentMultiFactor,
  correlationBounds: wasm.correlationBounds,
  validateCorrelationMatrix: wasm.validateCorrelationMatrix,
  nearestCorrelation: wasm.nearestCorrelation,
  choleskyPsd: wasm.choleskyPsd,
  maxPortfolioLossPaths: wasm.maxPortfolioLossPaths,
  simulatePortfolioLoss: wasm.simulatePortfolioLoss,
};
