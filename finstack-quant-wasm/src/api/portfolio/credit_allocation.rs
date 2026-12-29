//! Typed portfolio allocation for a dated credit book.

use crate::utils::input::{from_js_json, invalid_type, is_plain_object};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_portfolio::credit_decision::{CreditAllocationSpec, CreditPoliciesSpec};
use wasm_bindgen::prelude::*;

/// Choose one credit purchase or trim against the expected profit of making no trade.
///
/// Each facility competes for the same cash while all other balances stay
/// fixed. The opening book must comply with the mandate. Expected loss
/// reduces holding-period return once. Stress loss constrains size.
///
/// @param spec - Unique facilities and a single ISO decision date, currency and horizon in months. Zero funded principal identifies a candidate. Use base currency for cash, funding, tickets, commitment limits and portfolio loss limits. Give horizon returns, loss rates and trade costs as decimals, commitment ratios of at least one, concentration and turnover caps as fractions of capital and duration in years.
/// @returns The selected action (buy, trim, hold or pass), absolute amount and incremental profit in base currency, before and after exposures, binding limits and alternatives. Funded and committed returns are null for zero denominators.
/// @throws TypeError if the request is not a plain object or contains nonfinite numbers.
/// @throws FinstackError if required fields are missing, dates disagree or the portfolio inputs are invalid.
/// @example
/// ```typescript
/// import init, { portfolio } from "finstack-quant-wasm";
/// await init();
/// const loan = {
///   parent: "P", sector: "tech", rating: "BB", as_of: "2026-12-14",
///   minimum_ticket: 0, commitment_ratio: 1, duration: 2,
///   return_before_loss: 0.08, expected_loss: 0.01, stress_loss: 0.1, trade_cost: 0.001,
/// };
/// const review = portfolio.creditAllocation({
///   as_of: "2026-12-14", base_currency: "USD", horizon_months: 12,
///   capital: 100_000_000, cash_return: 0.02,
///   limits: {
///     cash_floor: 0, parent_cap: 0.1, sector_cap: 1, rating_cap: 1,
///     turnover_cap: 1, loss_limit: 1_000_000, stress_limit: 950_000,
///     committed_limit: 100_000_000, duration_limit: 10,
///   },
///   positions: [
///     { ...loan, id: "A", funded: 8_000_000, min_funded: 8_000_000, max_funded: 8_000_000 },
///     { ...loan, id: "B", funded: 0, min_funded: 0, max_funded: 5_000_000 },
///   ],
/// });
/// // USD 150,000 of stress capacity at a 10% loss rate, checked to one cent.
/// if (review.action !== "buy" || review.position_id !== "B" ||
///     !(Math.abs(review.amount - 1_500_000) < 0.01)) throw new Error("Unexpected credit allocation");
/// ```
#[wasm_bindgen(js_name = creditAllocation, unchecked_return_type = "generated.portfolio.CreditAllocation")]
pub fn credit_allocation(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.CreditAllocationSpec")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    if !is_plain_object(&spec) {
        return Err(invalid_type("spec", "expected a credit allocation object"));
    }
    let spec: CreditAllocationSpec = from_js_json(&spec, "spec")?;
    let allocation =
        finstack_quant_portfolio::credit_decision::credit_allocation(&spec).map_err(to_js_err)?;
    to_js_value(&allocation)
}

/// Compare the recommended ticket with simple policies on one opportunity set.
///
/// Every policy starts from the same opening book and is checked against the
/// same mandate. No trade keeps that book. Equal funds each facility with a
/// zero opening balance and a positive maximum by one common amount, the
/// largest that keeps the whole book inside the mandate, and is infeasible if
/// that is below any of their minimum tickets. The incumbent policy uses the
/// balances supplied and may break limits. To replay several dates, call this
/// once per date. Each date stands alone, so results do not compound.
///
/// @param spec - `allocation` in the form `creditAllocation` takes, optional `incumbent` closing balances in base currency by facility ID (facilities left out keep their opening balance) and optional `realized` horizon returns by facility ID, as decimal fractions of closing funded principal before trade cost.
/// @returns The policies `no_trade`, `equal`, `incumbent` (when supplied) and `recommended`, each with its closing book, expected profit after costs in `net_return`, every broken limit and the realized profit in base currency. Realized profit is null unless every funded facility has a realized return.
/// @throws TypeError if the request is not a plain object or contains nonfinite numbers.
/// @throws FinstackError if required fields are missing, dates disagree, the opening book violates the mandate, a facility ID is unknown or an incumbent balance is negative.
#[wasm_bindgen(js_name = creditPolicies, unchecked_return_type = "generated.portfolio.CreditPolicies")]
pub fn credit_policies(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.CreditPoliciesSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    if !is_plain_object(&spec) {
        return Err(invalid_type("spec", "expected a credit policies object"));
    }
    let spec: CreditPoliciesSpec = from_js_json(&spec, "spec")?;
    let policies =
        finstack_quant_portfolio::credit_decision::credit_policies(&spec).map_err(to_js_err)?;
    to_js_value(&policies)
}
