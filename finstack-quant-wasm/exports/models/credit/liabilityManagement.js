import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * Liability-management analytics: exchange offers and LME transactions.
 * Mirrors Rust `credit::liability_management`.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const usd = (amount: string) => ({ amount, currency: "USD" as const });
 * const comparison = models.credit.liabilityManagement.analyzeExchangeOffer({
 *   position_id: "loan-42", valuation_date: "2026-03-31", exchange_type: "discount",
 *   holdout_pv: usd("45"), replacement_claims_pv: usd("80"), tender_cash_pv: usd("2"),
 *   equity_pv: usd("0"), minimum_gain: usd("1"), old_par: usd("100")
 * });
 * console.log(comparison.pv_gain.amount); // "37"
 * ```
 */
export const liabilityManagement = {
  analyzeExchangeOffer: wasm.analyzeExchangeOffer,
  analyzeLme: wasm.analyzeLme,
  lmeTerms: wasm.lmeTerms,
  exchangeOffer: wasm.exchangeOffer,
};
