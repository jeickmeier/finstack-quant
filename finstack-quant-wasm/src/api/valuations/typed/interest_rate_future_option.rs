//! Typed options on listed interest rate futures.

use finstack_quant_valuations::instruments::rates::ir_future_option::{
    InterestRateFutureOption, InterestRateFutureOptionBuilder,
};
use wasm_bindgen::prelude::*;

wasm_future_option!(
    JsInterestRateFutureOption,
    "InterestRateFutureOption",
    JsInterestRateFutureOptionBuilder,
    "InterestRateFutureOptionBuilder",
    InterestRateFutureOption,
    InterestRateFutureOptionBuilder,
    "generated.valuations.InterestRateFutureOption"
);

#[wasm_bindgen(js_class = "InterestRateFutureOption")]
impl JsInterestRateFutureOption {
    /// The same option with its stored futures price moved for a parallel rate shift.
    ///
    /// Moves the stored futures price by the contract's `underlying_price_change_per_bp`
    /// for each basis point of the shift, keeping every other term.
    /// @param shiftBp - Parallel rate shift in basis points; positive is a rise.
    /// @returns A new `InterestRateFutureOption` with the moved futures price.
    /// @throws FinstackError (kind `validation`) when the terms carry no `underlying_price_change_per_bp`, the shift is not finite, or the moved terms are invalid.
    #[wasm_bindgen(js_name = rateShifted)]
    pub fn rate_shifted(
        &self,
        #[wasm_bindgen(js_name = shiftBp, unchecked_param_type = "number")] shift_bp: JsValue,
    ) -> Result<JsInterestRateFutureOption, JsValue> {
        let shift_bp = crate::utils::input::js_f64(&shift_bp, "shiftBp")?;
        self.inner
            .rate_shifted(shift_bp)
            .map(|inner| Self { inner })
            .map_err(crate::utils::to_js_err)
    }
}
