import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * Recoveries on claims against a group of legal entities.
 * Mirrors Rust `credit::entity_recovery`.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * const result = models.credit.entityRecovery.entityRecovery({
 *   entities: [{ id: "Borrower", assets: { amount: "40", currency: "USD" } }],
 *   claims: [
 *     {
 *       id: "loan",
 *       amount: { amount: "100", currency: "USD" },
 *       obligors: [{ entity: "Borrower", rank: 1 }],
 *     },
 *   ],
 * });
 * console.log(result.claims[0].recovery_rate); // 0.4
 * ```
 */
export const entityRecovery = {
  entityRecovery: wasm.entityRecovery,
};
