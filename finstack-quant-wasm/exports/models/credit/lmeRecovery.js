import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * Recoveries before and after a liability management exercise.
 * Mirrors Rust `credit::lme_recovery`.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const usd = (amount: string) => ({ amount, currency: "USD" as const });
 * const result = models.credit.lmeRecovery.lmeRecovery(
 *   {
 *     entities: [{ id: "Borrower", assets: usd("60") }],
 *     claims: [{ id: "loan", amount: usd("50"), obligors: [{ entity: "Borrower", rank: 1 }] }],
 *   },
 *   [{ kind: "drop_down", from: "Borrower", to: "Subsidiary", assets: usd("20") }],
 * );
 * console.log(result.claims[0].change.amount); // "0"
 * ```
 */
export const lmeRecovery = {
  lmeRecovery: wasm.lmeRecovery,
};
