//! Dated financial reviews and borrower downside scenarios.

use crate::utils::input::{from_js_json, invalid_type, is_plain_object};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements_analytics::analysis;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

fn specification<T: DeserializeOwned>(value: &JsValue) -> Result<T, JsValue> {
    if !is_plain_object(value) {
        return Err(invalid_type("spec", "expected a plain object"));
    }
    from_js_json(value, "spec")
}

/// Review an issuer's quarterly financial results using disclosures available by the decision date.
/// @param spec - Issuer, reporting currency, inclusive ISO as_of date and disclosures in major units of one currency. Use Gregorian quarters such as 2025Q1 or specify fiscal settings for labels such as FY2025Q1. The revision defaults to zero.
/// @returns Chronological quarters with selected sources, decimal margins, cash conversion and complete annual totals. Unavailable measures are null. Trailing twelve-month figures are null without four consecutive quarters.
/// @throws TypeError for a non-object specification or non-JSON values. Throws Error for invalid dates, missing fields, inconsistent disclosures or numerical failure.
#[wasm_bindgen(js_name = financialReview, unchecked_return_type = "generated.statements_analytics.FinancialReview")]
pub fn financial_review(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.FinancialReviewSpec")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: analysis::FinancialReviewSpec = specification(&spec)?;
    to_js_value(&analysis::financial_review(&spec).map_err(to_js_err)?)
}

/// Compare one borrower's base, downside and severe scenarios under a leverage limit.
/// @param spec - Disjoint tranches in major units of one currency, an inclusive debt-to-EBITDA limit in turns and three runs with unique IDs and matching, increasing ISO dates after as_of. Use contractual trailing EBITDA and decimal fractions in [0, 1] for one-year physical PD, LGD and credit conversion factors.
/// @returns Balances, exposure at default, leverage tests and first funding gaps. Absent events and tests with missing or nonpositive EBITDA are null. Undiscounted expected loss needs PD and LGD on material exposures. Recoveries require a separate net estate, paid to lower ranks first.
/// @throws TypeError for a non-object specification or non-JSON values. Throws Error for invalid exposures, scenario dates, probabilities, missing fields or numerical failure.
#[wasm_bindgen(js_name = creditDownside, unchecked_return_type = "generated.statements_analytics.CreditDownside")]
pub fn credit_downside(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.CreditDownsideSpec")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: analysis::CreditDownsideSpec = specification(&spec)?;
    to_js_value(&analysis::credit_downside(&spec).map_err(to_js_err)?)
}
