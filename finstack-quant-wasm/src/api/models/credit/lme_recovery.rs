//! WASM binding for recoveries before and after a liability management exercise.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/lme_recovery.rs`.
//! Inputs and the result cross as plain objects in their serde form.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::entity_recovery::RecoveryStructure;
use finstack_quant_models::credit::lme_recovery::{self as lme, LmeStep};
use wasm_bindgen::prelude::*;

/// Compare every claim's recovery with and without a liability management exercise.
///
/// The amounts are nominal recoveries in a default. To weigh an offer, discount them
/// and pass the values to `models.credit.liabilityManagement.analyzeExchangeOffer`.
/// @param structure - `RecoveryStructure` object or its JSON text: the group before the exercise, valued as in the default.
/// @param steps - Array of `LmeStep` objects or its JSON text, applied in order. `kind` is `drop_down` (moves assets and releases the liens on moved pools), `uptier` (exchanged claims rank ahead of the old ones and of everything at their rank or below), `new_debt` or `double_dip` (a finance entity borrows, lends the money on and is guaranteed). `participation` and `exchange_rate` are fractions, and `cash_kept` is the part of a loan still there in the default.
/// @returns The `LmeRecovery` object: the new structure, both sets of recoveries and one row per claim with its change.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const usd = (amount: string) => ({ amount, currency: "USD" as const });
/// const result = models.credit.lmeRecovery.lmeRecovery(
///   {
///     entities: [{ id: "Borrower", assets: usd("60") }],
///     claims: [{ id: "loan", amount: usd("100"), obligors: [{ entity: "Borrower", rank: 1 }] }],
///   },
///   [
///     {
///       kind: "uptier",
///       exchanges: [
///         { claim: "loan", participation: 0.6, exchange_rate: 0.9, new_claim: "first-out loan" },
///       ],
///     },
///   ],
/// );
/// console.log(result.claims.map((claim) => claim.change.amount)); // ["-18", "18"]
/// ```
///
/// # Errors
///
/// Throws a `TypeError` if an argument has the wrong type, and a `validation`
/// error if `steps` is empty or malformed, an id is unknown or repeated, a pool
/// belongs to another entity, more assets move than the entity has, a
/// participation, exchange rate or `cash_kept` is out of range, or a structure is
/// invalid.
#[wasm_bindgen(js_name = lmeRecovery, unchecked_return_type = "generated.models.LmeRecovery")]
pub fn lme_recovery(
    #[wasm_bindgen(unchecked_param_type = "generated.models.RecoveryStructure | string")]
    structure: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.LmeStep[] | string")] steps: JsValue,
) -> Result<JsValue, JsValue> {
    let structure: RecoveryStructure = from_js_json(&structure, "structure")?;
    let steps: Vec<LmeStep> = from_js_json(&steps, "steps")?;
    to_js_value(&lme::lme_recovery(&structure, &steps).map_err(to_js_err)?)
}
