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
/// @returns Balances, exposure at default, leverage tests and first funding gaps. `first_constraint` gives the earliest date with every constraint reached on it, or the date of a missing leverage test that leaves the order unknown. A maturity gap is always a cash shortfall too, so both are listed. Absent events and tests with missing or nonpositive EBITDA are null. Undiscounted expected loss needs PD and LGD on material exposures. Recoveries require a separate net estate, paid to lower ranks first.
/// @throws TypeError for a non-object specification or non-JSON values. Throws Error for invalid exposures, scenario dates, probabilities, missing fields or numerical failure.
#[wasm_bindgen(js_name = creditDownside, unchecked_return_type = "generated.statements_analytics.CreditDownside")]
pub fn credit_downside(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.CreditDownsideSpec")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: analysis::CreditDownsideSpec = specification(&spec)?;
    to_js_value(&analysis::credit_downside(&spec).map_err(to_js_err)?)
}

/// Rank borrowers for follow-up at one review date.
///
/// Breaches come first, then missing evidence, headroom below the minimum,
/// stale filings, escalated flags and clear borrowers. Within a category the
/// smallest headroom comes first and the issuer breaks ties. The rank is an
/// order, not a score. Waived, inactive and untriggered tests do not count.
/// @param spec - ISO `as_of` date, `maximum_filing_age` in days from the end of the latest filed quarter, `minimum_headroom` as a decimal share of the threshold, `flags` to escalate and `borrowers`. Each borrower has the `review` returned by `financialReview` and optional `covenants` returned by `assessStatementCovenants`, both at `as_of`. A borrower without covenant tests is unresolved.
/// @returns One row per borrower in rank order with its category, tightest test, filing age in days and every reason. Headroom is null without a numeric test.
/// @throws TypeError for a non-object specification or non-JSON values. Throws Error for negative or nonfinite limits, repeated issuers, evidence at another date or a filing published after `as_of`.
#[wasm_bindgen(js_name = creditWatchlist, unchecked_return_type = "generated.statements_analytics.WatchlistRow[]")]
pub fn credit_watchlist(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.CreditWatchlistSpec")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: analysis::CreditWatchlistSpec = specification(&spec)?;
    to_js_value(&analysis::credit_watchlist(&spec).map_err(to_js_err)?)
}

/// Tabulate a financial review: one row per quarter, in date order.
///
/// Free-function twin of Python `financial_review_table` (Rust `FinancialReview::to_table`).
/// @param review - `FinancialReview` returned by `financialReview`.
/// @returns `TableEnvelope` with columns `period`, `source`, `revision`, `available`, `revenue`, `reported_ebitda`, `adjusted_ebitda`, `contractual_ebitda`, `free_cash_flow`, `operating_cash_flow`, the decimal ratios `ebitda_margin`, `cogs_share`, `net_margin`, `debt_share`, `cash_share`, `cash_conversion` and `accruals`, the gaps `balance_gap`, `cash_gap` and `free_cash_flow_gap`, the peer margin quartiles `peer_count`, `peer_q1_margin`, `peer_median_margin` and `peer_q3_margin`, and the trailing four-quarter results `ttm_revenue`, `ttm_reported_ebitda`, `ttm_adjusted_ebitda`, `ttm_contractual_ebitda`, `ttm_free_cash_flow`, `ttm_cash_conversion`, `ttm_net_leverage`, `ttm_cash_interest_coverage`, `ttm_dso`, `ttm_dio`, `ttm_dpo` and `ttm_cash_conversion_cycle` (null across a data gap). Unavailable measures are null; flags are in `financialReviewFlagsTable`.
/// @throws Error if `review` does not match the `FinancialReview` schema.
#[wasm_bindgen(js_name = financialReviewTable, unchecked_return_type = "TableEnvelope")]
pub fn financial_review_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.FinancialReview")]
    review: JsValue,
) -> Result<JsValue, JsValue> {
    let review: analysis::FinancialReview = from_js_json(&review, "review")?;
    crate::utils::to_js_table_numeric(&review.to_table().map_err(to_js_err)?)
}

/// Tabulate each reviewed quarter against its prior quarter, year-ago quarter, budget and forecast.
///
/// Free-function twin of Python `financial_review_variance_table` (Rust `FinancialReview::to_variance_table`).
/// @param review - `FinancialReview` returned by `financialReview`.
/// @returns `TableEnvelope` with one row per quarter and comparison present: `period`, `comparison` (`prior`, `year_ago`, `budget` or `forecast`), `compared_period`, `source`, `available`, `revenue_change`, `revenue_growth`, `ebitda_change`, `ebitda_growth`, `free_cash_flow_change` and the sales bridge `sales_price`, `sales_volume`, `sales_mix`, `sales_interaction`, `sales_unexplained` and `sales_change` (null without product sales).
/// @throws Error if `review` does not match the `FinancialReview` schema.
#[wasm_bindgen(js_name = financialReviewVarianceTable, unchecked_return_type = "TableEnvelope")]
pub fn financial_review_variance_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.FinancialReview")]
    review: JsValue,
) -> Result<JsValue, JsValue> {
    let review: analysis::FinancialReview = from_js_json(&review, "review")?;
    crate::utils::to_js_table_numeric(&review.to_variance_table().map_err(to_js_err)?)
}

/// Tabulate a financial review's warning flags: one row per quarter and flag.
///
/// Free-function twin of Python `financial_review_flags_table` (Rust `FinancialReview::to_flags_table`).
/// @param review - `FinancialReview` returned by `financialReview`.
/// @returns `TableEnvelope` with columns `period` (the reviewed quarter) and `flag` (one evidence flag, such as `missing:total_assets`), in date order and then the order the review raised them; a quarter without flags has no row.
/// @throws Error if `review` does not match the `FinancialReview` schema.
#[wasm_bindgen(js_name = financialReviewFlagsTable, unchecked_return_type = "TableEnvelope")]
pub fn financial_review_flags_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.FinancialReview")]
    review: JsValue,
) -> Result<JsValue, JsValue> {
    let review: analysis::FinancialReview = from_js_json(&review, "review")?;
    crate::utils::to_js_table_numeric(&review.to_flags_table().map_err(to_js_err)?)
}

/// Tabulate a credit downside: one row per path and dated period.
///
/// Free-function twin of Python `credit_downside_table` (Rust `CreditDownside::to_table`).
/// @param downside - `CreditDownside` returned by `creditDownside`.
/// @returns `TableEnvelope` in `base`, `downside`, `severe` order with columns `path`, `run_id`, `date`, `pd`, `expected_loss`, `estate`, `recovery` (total distributed from the estate), the period inputs `debt`, `ebitda`, `cash_available`, `cash_due`, `principal_due` and `refinancing`, and the tests `leverage`, `breach`, `ebitda_boundary`, `ebitda_headroom`, `refinancing_need`, `maturity_gap`, `cash_shortfall` and `cash_headroom` (signed; negative is the shortfall). Unavailable measures are null.
/// @throws Error if `downside` does not match the `CreditDownside` schema.
#[wasm_bindgen(js_name = creditDownsideTable, unchecked_return_type = "TableEnvelope")]
pub fn credit_downside_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.CreditDownside")]
    downside: JsValue,
) -> Result<JsValue, JsValue> {
    let downside: analysis::CreditDownside = from_js_json(&downside, "downside")?;
    crate::utils::to_js_table_numeric(&downside.to_table().map_err(to_js_err)?)
}
