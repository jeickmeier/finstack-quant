import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * Accounting-based credit scores: Altman Z / Z' / Z'' / EM, Ohlson O-Score and Zmijewski.
 * Mirrors Rust `credit::scoring`: each scoring function takes its canonical input struct.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const input = {
 *   net_income_to_total_assets: 0.05,
 *   total_debt_to_total_assets: 0.6,
 *   current_assets_to_current_liabilities: 1.5,
 * };
 * console.log(models.credit.scoring.zmijewskiScore(input).model_probability);
 * console.log(models.credit.scoring.creditScore({ model: "zmijewski_score", input }).model);
 * ```
 */
export const scoring = {
  altmanZScoreInput: wasm.altmanZScoreInput,
  altmanZPrimeInput: wasm.altmanZPrimeInput,
  altmanZDoublePrimeInput: wasm.altmanZDoublePrimeInput,
  ohlsonOScoreInput: wasm.ohlsonOScoreInput,
  zmijewskiInput: wasm.zmijewskiInput,
  altmanZScore: wasm.altmanZScore,
  altmanZPrime: wasm.altmanZPrime,
  altmanZDoublePrime: wasm.altmanZDoublePrime,
  altmanEmScore: wasm.altmanEmScore,
  creditScore: wasm.creditScore,
  ohlsonOScore: wasm.ohlsonOScore,
  zmijewskiScore: wasm.zmijewskiScore,
};
