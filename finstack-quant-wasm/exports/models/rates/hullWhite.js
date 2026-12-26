import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * Hull-White one-factor short-rate kernels: bond volatility, zero-coupon bond
 * options, caplet normal volatility, caps and floors, and the futures
 * convexity adjustment.
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const { HullWhiteParams, hw1fZcbOptionPrice } = models.rates.hullWhite;
 * const params = new HullWhiteParams(0.05, 0.01);
 * console.log(hw1fZcbOptionPrice(0.95, 0.8, 0.84, params.bondVol(0, 1, 5), true));
 * params.free();
 * ```
 */
export const hullWhite = {
  HullWhiteParams: wasm.HullWhiteParams,
  hw1fConvexityAdjustment: wasm.hw1fConvexityAdjustment,
  hw1fZcbOptionPrice: wasm.hw1fZcbOptionPrice,
  hw1fCapletForwardRateNormalVol: wasm.hw1fCapletForwardRateNormalVol,
  hw1fCapFloorPrice: wasm.hw1fCapFloorPrice,
};
