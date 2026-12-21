import * as wasm from '../../pkg/finstack_quant_wasm.js';

// wasm-bindgen cannot reject surplus JavaScript arguments. A five-input call
// would use a spread as the position value and its volatility as the stressed spread.
/**
 * Apply a one-way stressed spread to a loss-negative VaR.
 * @param varValue - Finite nonpositive base VaR in currency.
 * @param positionValue - Signed market value in the same currency.
 * @param stressedSpread - Nonnegative stressed full relative spread as a decimal fraction.
 * @returns Base VaR, spread cost, adjusted VaR and a ratio that is null at zero VaR.
 * @throws TypeError for an incorrect argument count or type, FinstackError for invalid or unrepresentable values.
 * @facadeType (varValue: number, positionValue: number, stressedSpread: number) => generated.models.LvarBangiaScalar
 */
function lvarBangia(varValue, positionValue, stressedSpread) {
  if (arguments.length !== 3) {
    const error = new TypeError('lvarBangia requires varValue, positionValue and stressedSpread');
    error.kind = 'invalid_type';
    throw error;
  }
  return wasm.lvarBangia(varValue, positionValue, stressedSpread);
}

/**
 * Product-independent liquidity risk and market-impact models.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * console.log(models.liquidity.daysToLiquidate(1_000_000, 250_000, 0.20));
 * ```
 */
export const liquidity = {
  AlmgrenChrissModel: wasm.AlmgrenChrissModel,
  KyleLambdaModel: wasm.KyleLambdaModel,
  rollEffectiveSpread: wasm.rollEffectiveSpread,
  amihudIlliquidity: wasm.amihudIlliquidity,
  daysToLiquidate: wasm.daysToLiquidate,
  liquidityTier: wasm.liquidityTier,
  lvarBangia,
  lvarBangiaFromReturnVar: wasm.lvarBangiaFromReturnVar,
  kyleVolumeProxy: wasm.kyleVolumeProxy,
  liquidityProfileSpread: wasm.liquidityProfileSpread,
  liquidityProfileRelativeSpread: wasm.liquidityProfileRelativeSpread,
  liquidityProfileHalfSpread: wasm.liquidityProfileHalfSpread,
  liquidityProfileRelativeSpreadVolatility: wasm.liquidityProfileRelativeSpreadVolatility,
  liquidityProfile: wasm.liquidityProfile,
  liquidityProfileMid: wasm.liquidityProfileMid,
  tradeParams: wasm.tradeParams,
  tradingLiquidity: wasm.tradingLiquidity,
  tradingLiquidityUnitsForValue: wasm.tradingLiquidityUnitsForValue,
};
