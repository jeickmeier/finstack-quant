import * as wasm from '../pkg/finstack_quant_wasm.js';
import { capture } from './models/capture.js';
import { correlation } from './models/correlation.js';
import { credit } from './models/credit.js';
import { factor } from './models/factor.js';
import { liquidity } from './models/liquidity.js';
import { monteCarlo } from './models/monteCarlo.js';
import { rates } from './models/rates.js';
import { volatility } from './models/volatility.js';

// wasm-bindgen cannot reject extra arguments, including retired fixing counts.
/**
 * Price a discrete Asian option from observed levels and projected forwards.
 * Geometric prices are exact. Arithmetic prices match two moments of the
 * projected contribution and are generally approximate for distinct future times.
 * @param params - Object or JSON text with positive strike, call or put direction, arithmetic or geometric averaging, nonnegative annual decimal volatility, payment time in years, positive payment discount factor and both fixing arrays. Include at least one observation. Signed history is allowed only for arithmetic. Projected forwards must be positive at positive nondecreasing times through payment. Ties count separately.
 * @returns Per-unit premium in strike units discounted once at payment.
 * @throws TypeError for wrong arity or non-JSON inputs, FinstackError for invalid requests or unresolved pricing.
 * @facadeType (params: generated.models.AsianPriceParams | string) => number
 */
function asianOptionPrice(params) {
  if (arguments.length !== 1) {
    const error = new TypeError(
      'asianOptionPrice requires one explicit fixing and payment request'
    );
    error.kind = 'invalid_type';
    throw error;
  }
  return wasm.asianOptionPrice(params);
}

/**
 * Namespaced TypeScript entry points for reusable quantitative models.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * console.log(models.bsPrice({ spot: 100, strike: 100, rate: 0.03, dividend_yield: 0, volatility: 0.2, time_to_expiry: 1, option_type: 'call' }));
 * console.log(models.asianOptionPrice({
 *   strike: 100, option_type: 'call', averaging: 'geometric', volatility: 0.2,
 *   payment_time: 1.5, payment_df: 0.96, observed_fixings: [98],
 *   projected_fixings: [{ time: 0.5, forward: 101 }, { time: 1, forward: 103 }],
 * }));
 * ```
 */
export const models = {
  capture,
  correlation,
  credit,
  factor,
  liquidity,
  monteCarlo,
  rates,
  volatility,
  optionCalculation: wasm.optionCalculation,
  bsPrice: wasm.bsPrice,
  bsPriceMany: wasm.bsPriceMany,
  optionMarketParams: wasm.optionMarketParams,
  optionContractParams: wasm.optionContractParams,
  hestonParams: wasm.hestonParams,
  hestonParamsSatisfiesFeller: wasm.hestonParamsSatisfiesFeller,
  optionMarketParamsContract: wasm.optionMarketParamsContract,
  optionContractParamsWithVolatility: wasm.optionContractParamsWithVolatility,
  vanillaExpiryPayoff: wasm.vanillaExpiryPayoff,
  vanillaExpiryPayoffCurve: wasm.vanillaExpiryPayoffCurve,
  bsGreeks: wasm.bsGreeks,
  bsGreeksMany: wasm.bsGreeksMany,
  deltaHedge: wasm.deltaHedge,
  deltaHedgeTable: wasm.deltaHedgeTable,
  bsGreeksIsValid: wasm.bsGreeksIsValid,
  impliedVol: wasm.impliedVol,
  black76Price: wasm.black76Price,
  black76Greeks: wasm.black76Greeks,
  bachelierPrice: wasm.bachelierPrice,
  bachelierGreeks: wasm.bachelierGreeks,
  blackShiftedPrice: wasm.blackShiftedPrice,
  blackShiftedGreeks: wasm.blackShiftedGreeks,
  barrierOptionPrice: wasm.barrierOptionPrice,
  asianOptionPrice,
  lookbackOptionPrice: wasm.lookbackOptionPrice,
  quantoOptionPrice: wasm.quantoOptionPrice,
  hestonPrice: wasm.hestonPrice,
  satisfiesFeller: wasm.satisfiesFeller,
  bsCosPrice: wasm.bsCosPrice,
  vgCosPrice: wasm.vgCosPrice,
  mertonJumpCosPrice: wasm.mertonJumpCosPrice,
};
