//! WASM binding for recoveries on claims against a group of legal entities.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/entity_recovery.rs`.
//! The structure and the result cross as plain objects in their serde form.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::entity_recovery::{self as recovery, RecoveryStructure};
use wasm_bindgen::prelude::*;

/// Distribute the value of a group of legal entities across its creditors.
///
/// A pool pays its liens by rank and an entity pays its administrative cost and
/// then its claims by rank, pro rata within a rank. A claim counts in full at
/// every obligor, less only what collateral of that same obligor paid, and never
/// collects more than it is owed. An entity's surplus goes to its owner, and what
/// it pays on an intercompany loan goes to the lender.
/// @param structure - `RecoveryStructure` object or its JSON text: `entities`, `pools`, `claims` and `intercompany` loans, with amounts in one currency. The lowest rank is paid first. Liens and obligors pay a claim in the order they are listed.
/// @returns The `EntityRecovery` object: one row per claim with its sources, one per entity and one per intercompany loan, and the value left for outside owners.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const usd = (amount: string) => ({ amount, currency: "USD" as const });
/// const result = models.credit.entityRecovery.entityRecovery({
///   entities: [
///     { id: "HoldCo", assets: usd("0") },
///     { id: "OpCo", assets: usd("100"), owner: "HoldCo" },
///   ],
///   claims: [
///     { id: "OpCo loan", amount: usd("80"), obligors: [{ entity: "OpCo", rank: 1 }] },
///     { id: "HoldCo notes", amount: usd("50"), obligors: [{ entity: "HoldCo", rank: 1 }] },
///   ],
/// });
/// console.log(result.claims.map((claim) => claim.recovery_rate)); // [1, 0.4]
/// ```
///
/// # Errors
///
/// Throws a `TypeError` if `structure` is neither a string nor a plain object,
/// and a `validation` error if it is malformed or empty, an id is blank, repeated
/// or unknown, an amount is negative or in another currency, a haircut is outside
/// `[0, 1]`, a claim has no lien or obligor, ownership runs in a circle, or
/// payments that run in a circle do not settle.
#[wasm_bindgen(js_name = entityRecovery, unchecked_return_type = "generated.models.EntityRecovery")]
pub fn entity_recovery(
    #[wasm_bindgen(unchecked_param_type = "generated.models.RecoveryStructure | string")]
    structure: JsValue,
) -> Result<JsValue, JsValue> {
    let structure: RecoveryStructure = from_js_json(&structure, "structure")?;
    to_js_value(&recovery::entity_recovery(&structure).map_err(to_js_err)?)
}
