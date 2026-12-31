//! Rating-factor table WASM bindings.

use crate::utils::input::js_f64;
use crate::utils::to_js_err;
use crate::utils::wire::js_parse;
use finstack_quant_core::types::CreditRating;
use finstack_quant_models::credit::RatingFactorTable;
use wasm_bindgen::prelude::*;

/// Rating-to-factor table used for WARF-style portfolio credit quality.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const table = models.credit.RatingFactorTable.fromJson(JSON.stringify({
///   snapshot: {id:"demo",version:"1",effective_date:"2026-11-11",source:"Illustrative",applicability:"Corporate"},
///   methodology:"Illustrative factor",units:"dimensionless",rows:[{source_symbol:"B2",rating:"B",factor:2720}]
/// }));
/// console.log(table.snapshotId, table.getFactor("B2"));
/// table.free();
/// ```
#[wasm_bindgen(js_name = RatingFactorTable)]
pub struct JsRatingFactorTable {
    pub(crate) inner: RatingFactorTable,
}

json_round_trip!(JsRatingFactorTable, RatingFactorTable);

#[wasm_bindgen(js_class = RatingFactorTable)]
impl JsRatingFactorTable {
    /// Invert the selected factors by exact distance, preferring the higher factor on a tie.
    /// @param warf - Finite dimensionless value within this table's observed range.
    /// @returns The canonical symbol of the unique grade at the selected factor.
    /// @throws FinstackError if the value is outside the table range or the selected factor is ambiguous.
    #[wasm_bindgen(js_name=ratingFromWarf)]
    pub fn rating_from_warf(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] warf: JsValue,
    ) -> Result<String, JsValue> {
        self.inner
            .rating_from_warf(js_f64(&warf, "warf")?)
            .and_then(|r| finstack_quant_core::wire::serde_label(&r))
            .map_err(to_js_err)
    }

    /// Factor assigned to one rating; unlisted ratings raise a not-found error.
    /// @param rating - Rating label such as `"Baa3"`, `"BBB-"` or `"B2"`.
    /// @returns The dimensionless rating factor for that rating.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `rating` is not a string, and a `validation`
    /// error if it is not a recognized rating.
    #[wasm_bindgen(js_name = getFactor)]
    pub fn get_factor(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] rating: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .get_factor(js_parse::<CreditRating>(&rating, "rating")?)
            .map_err(to_js_err)
    }
}

wasm_getters!(JsRatingFactorTable, RatingFactorTable |s| {
    /// Normalized identifier of the selected factor snapshot.
    snapshot_id as snapshotId -> String = s.inner.get_snapshot_id().to_owned();
    /// Methodology label of the table, such as the CLO methodology it was taken from.
    methodology -> String = s.inner.methodology().to_string();
});
