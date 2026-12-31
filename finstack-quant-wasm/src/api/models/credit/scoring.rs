//! WASM bindings for accounting-based credit scoring models.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/scoring.rs`. Every
//! scoring function takes its canonical input struct as a plain object and
//! returns the canonical `ScoringResult` (`score`, `zone`, `model_probability`,
//! `model`).

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::scoring::{
    self, AltmanZDoublePrimeInput, AltmanZPrimeInput, AltmanZScoreInput, CreditScoreRequest,
    OhlsonOScoreInput, ZmijewskiInput,
};
use wasm_bindgen::prelude::*;

checked_inputs! {
    /// Check public manufacturing Altman Z inputs before scoring.
    /// @param input - Five decimal ratios as an object or JSON text, using market equity relative to total liabilities.
    /// @returns The parsed input with finite predictors. The score calculation checks model-specific constraints.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn altman_z_score_input(input: AltmanZScoreInput => "generated.models.AltmanZScoreInput | string") -> "generated.models.AltmanZScoreInput" as altmanZScoreInput;

    /// Check private manufacturing Altman Z prime inputs before scoring.
    /// @param input - Five decimal ratios as an object or JSON text, using book equity relative to total liabilities.
    /// @returns The parsed input with finite predictors. The score calculation checks model-specific constraints.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn altman_z_prime_input(input: AltmanZPrimeInput => "generated.models.AltmanZPrimeInput | string") -> "generated.models.AltmanZPrimeInput" as altmanZPrimeInput;

    /// Check Altman Z double prime and emerging market inputs before scoring.
    /// @param input - Four decimal ratios as an object or JSON text, using book equity and excluding sales turnover.
    /// @returns The parsed input with finite predictors. The score calculation checks model-specific constraints.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn altman_z_double_prime_input(input: AltmanZDoublePrimeInput => "generated.models.AltmanZDoublePrimeInput | string") -> "generated.models.AltmanZDoublePrimeInput" as altmanZDoublePrimeInput;

    /// Check Ohlson O inputs before scoring.
    /// @param input - Nine predictors as an object or JSON text, including log adjusted assets, decimal ratios and the two binary indicators.
    /// @returns The parsed input with finite predictors. The score calculation checks model-specific constraints.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn ohlson_o_score_input(input: OhlsonOScoreInput => "generated.models.OhlsonOScoreInput | string") -> "generated.models.OhlsonOScoreInput" as ohlsonOScoreInput;

    /// Check Zmijewski probit inputs before scoring.
    /// @param input - Profitability, leverage and liquidity ratios as an object or JSON text, using decimals.
    /// @returns The parsed input with finite predictors. The score calculation checks model-specific constraints.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn zmijewski_input(input: ZmijewskiInput => "generated.models.ZmijewskiInput | string") -> "generated.models.ZmijewskiInput" as zmijewskiInput;
}

macro_rules! scoring_wasm_fn {
    ($(
        $(#[$doc:meta])*
        $fn_name:ident as $js_name:ident ($input_ty:ty, $param_ty:literal);
    )+) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.models.ScoringResult")]
            pub fn $fn_name(
                #[wasm_bindgen(unchecked_param_type = $param_ty)] input: JsValue,
            ) -> Result<JsValue, JsValue> {
                let input: $input_ty = from_js_json(&input, "input")?;
                to_js_value(&scoring::$fn_name(&input).map_err(to_js_err)?)
            }
        )+
    };
}

scoring_wasm_fn! {
    /// Original Altman (1968) Z-Score for publicly traded manufacturers.
    /// @param input - `AltmanZScoreInput` object or JSON text: `working_capital_to_total_assets` (X1), `retained_earnings_to_total_assets` (X2), `ebit_to_total_assets` (X3), `market_equity_to_total_liabilities` (X4, market equity over book liabilities) and `sales_to_total_assets` (X5), all decimal ratios.
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is `null`.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, or a ratio is non-finite.
    altman_z_score as altmanZScore (AltmanZScoreInput, "generated.models.AltmanZScoreInput | string");

    /// Altman Z'-Score for private firms (book equity replaces market equity).
    /// @param input - `AltmanZPrimeInput` object or JSON text: `working_capital_to_total_assets` (X1), `retained_earnings_to_total_assets` (X2), `ebit_to_total_assets` (X3), `book_equity_to_total_liabilities` (X4, book equity over book liabilities) and `sales_to_total_assets` (X5), all decimal ratios.
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is `null`.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, or a ratio is non-finite.
    altman_z_prime as altmanZPrime (AltmanZPrimeInput, "generated.models.AltmanZPrimeInput | string");

    /// Altman Z''-Score for non-manufacturers (no sales ratio).
    /// @param input - `AltmanZDoublePrimeInput` object or JSON text: `working_capital_to_total_assets` (X1), `retained_earnings_to_total_assets` (X2), `ebit_to_total_assets` (X3) and `book_equity_to_total_liabilities` (X4), all decimal ratios.
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is `null`.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, or a ratio is non-finite.
    altman_z_double_prime as altmanZDoublePrime (AltmanZDoublePrimeInput, "generated.models.AltmanZDoublePrimeInput | string");

    /// Altman emerging-market score: the Z''-Score plus a constant of 3.25.
    /// @param input - `AltmanZDoublePrimeInput` object or JSON text: `working_capital_to_total_assets` (X1), `retained_earnings_to_total_assets` (X2), `ebit_to_total_assets` (X3) and `book_equity_to_total_liabilities` (X4), all decimal ratios.
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is `null`.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, or a ratio is non-finite.
    altman_em_score as altmanEmScore (AltmanZDoublePrimeInput, "generated.models.AltmanZDoublePrimeInput | string");

    /// Ohlson (1980) O-Score logit bankruptcy model.
    /// @param input - `OhlsonOScoreInput` object or JSON text: `log_total_assets_adjusted` (log of nominal USD assets in dollars over the preceding year’s US GNP index, 1968 = 100), `total_liabilities_to_total_assets`, `working_capital_to_total_assets`, `current_liabilities_to_current_assets`, `liabilities_exceed_assets` (indicator, exactly 0 or 1), `net_income_to_total_assets`, `funds_from_operations_to_total_liabilities`, `negative_net_income_two_years` (indicator, exactly 0 or 1) and `net_income_change` (`(NI_t - NI_{t-1}) / (|NI_t| + |NI_{t-1}|)`).
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is the logistic probability and the zone is null.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, a ratio is non-finite, normalized change exceeds [-1,1], or an indicator is not exactly 0 or 1.
    ohlson_o_score as ohlsonOScore (OhlsonOScoreInput, "generated.models.OhlsonOScoreInput | string");

    /// Zmijewski (1984) probit financial-distress model.
    /// @param input - `ZmijewskiInput` object or JSON text: `net_income_to_total_assets` (ROA), `total_debt_to_total_assets` (debt ratio) and `current_assets_to_current_liabilities` (current ratio), all decimal ratios.
    /// @returns The `ScoringResult` object (`score`, `zone`, `model_probability`, `model`); `model_probability` is the probit probability and the zone is null.
    ///
    /// # Errors
    ///
    /// Throws a computation error on score overflow. Throws a `validation` error if the input is malformed, has an unknown
    /// field, or a ratio is non-finite.
    zmijewski_score as zmijewskiScore (ZmijewskiInput, "generated.models.ZmijewskiInput | string");
}

/// Score one explicitly selected historical model without grading.
/// @param request - `CreditScoreRequest` object or JSON text: `model` (`"altman_z_score"`, `"altman_z_prime"`, `"altman_z_double_prime"`, `"altman_em_score"`, `"ohlson_o_score"` or `"zmijewski_score"`) and `input` (that model's input ratios by Rust field name; `"altman_em_score"` takes the Z''-Score ratios).
/// @returns The model tag, raw score and either an Altman screen or a native probability.
/// @throws FinstackError for invalid predictors or an unrepresentable score.
#[wasm_bindgen(js_name = creditScore, unchecked_return_type = "generated.models.ScoringResult")]
pub fn credit_score(
    #[wasm_bindgen(unchecked_param_type = "generated.models.CreditScoreRequest | string")] request: JsValue,
) -> Result<JsValue, JsValue> {
    let request: CreditScoreRequest = from_js_json(&request, "request")?;
    to_js_value(&scoring::credit_score(&request).map_err(to_js_err)?)
}
