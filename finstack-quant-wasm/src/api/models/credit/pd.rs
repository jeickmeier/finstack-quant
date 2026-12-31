//! WASM bindings for PD calibration: PIT/TTC conversion, central tendency,
//! the Basel IRB floor and master-scale mapping.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/pd.rs`. The data
//! types `MasterScaleGrade` and `MasterScaleResult` cross the boundary as
//! plain objects in their canonical serde form.

use crate::utils::input::{from_js_json, js_f64, js_f64_seq, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::pd::{self, MasterScale, MasterScaleGrade, PdCycleParams};
use wasm_bindgen::prelude::*;

checked_inputs! {
    /// Check one rating grade before assigning it to a scale.
    /// @param input - Grade object or JSON text with a label and finite decimal upper and central probabilities of default.
    /// @returns The parsed grade. The scale checks ranges and ordering when grades are assembled.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn master_scale_grade(input: MasterScaleGrade => "generated.models.MasterScaleGrade | string") -> "generated.models.MasterScaleGrade" as masterScaleGrade;
}

/// Convert a point-in-time PD to through-the-cycle under the Vasicek single-factor model.
/// @param pdPit - Point-in-time default probability in [0, 1].
/// @param assetCorrelation - Fraction of systematic variance in [0, 1). Zero preserves the supplied PD.
/// @param cycleIndex - Standardized credit-cycle index; positive in benign conditions, negative in stress.
/// @returns The through-the-cycle default probability.
///
/// # Errors
///
/// Throws a `validation` error for inputs outside their domains or nonfinite inputs.
/// A computation error signals an unresolved interior probability.
#[wasm_bindgen(js_name = pitToTtc)]
pub fn pit_to_ttc(
    #[wasm_bindgen(js_name = "pdPit", unchecked_param_type = "number")] pd_pit: JsValue,
    #[wasm_bindgen(js_name = "assetCorrelation", unchecked_param_type = "number")]
    asset_correlation: JsValue,
    #[wasm_bindgen(js_name = "cycleIndex", unchecked_param_type = "number")] cycle_index: JsValue,
) -> Result<f64, JsValue> {
    let pd_pit = js_f64(&pd_pit, "pdPit")?;
    let params = PdCycleParams {
        asset_correlation: js_f64(&asset_correlation, "assetCorrelation")?,
        cycle_index: js_f64(&cycle_index, "cycleIndex")?,
    };
    pd::pit_to_ttc(pd_pit, &params).map_err(to_js_err)
}

/// Convert a through-the-cycle PD to point-in-time under the Vasicek single-factor model.
/// @param pdTtc - Through-the-cycle default probability in [0, 1].
/// @param assetCorrelation - Fraction of systematic variance in [0, 1). Zero preserves the supplied PD.
/// @param cycleIndex - Standardized credit-cycle index; positive in benign conditions, negative in stress.
/// @returns The point-in-time default probability.
///
/// # Errors
///
/// Throws a `validation` error for inputs outside their domains or nonfinite inputs.
/// A computation error signals an unresolved interior probability.
#[wasm_bindgen(js_name = ttcToPit)]
pub fn ttc_to_pit(
    #[wasm_bindgen(js_name = "pdTtc", unchecked_param_type = "number")] pd_ttc: JsValue,
    #[wasm_bindgen(js_name = "assetCorrelation", unchecked_param_type = "number")]
    asset_correlation: JsValue,
    #[wasm_bindgen(js_name = "cycleIndex", unchecked_param_type = "number")] cycle_index: JsValue,
) -> Result<f64, JsValue> {
    let pd_ttc = js_f64(&pd_ttc, "pdTtc")?;
    let params = PdCycleParams {
        asset_correlation: js_f64(&asset_correlation, "assetCorrelation")?,
        cycle_index: js_f64(&cycle_index, "cycleIndex")?,
    };
    pd::ttc_to_pit(pd_ttc, &params).map_err(to_js_err)
}

/// Long-run central-tendency PD from a history of annual default rates.
/// @param annualDefaultRates - Annual default rates as decimals in `[0, 1]`, as a `number[]` or `Float64Array`; non-empty.
/// @returns The central-tendency default probability.
///
/// # Errors
///
/// Throws a `validation` error if the series is empty or a rate is non-finite
/// or outside `[0, 1]`.
#[wasm_bindgen(js_name = centralTendency)]
pub fn central_tendency(
    #[wasm_bindgen(js_name = "annualDefaultRates", unchecked_param_type = "NumericArray")]
    annual_default_rates: JsValue,
) -> Result<f64, JsValue> {
    let rates = js_f64_seq(&annual_default_rates, "annualDefaultRates")?;
    pd::central_tendency(&rates).map_err(to_js_err)
}

/// Rating master scale mapping default probabilities to grades.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = new models.credit.pd.MasterScale(
/// {id:"demo",version:"1",source:"Illustrative",effective_date:"2026-11-11",applicability:"Corporate"}, "annual-ttc", [
///   { label: "A", upper_pd: 0.01, central_pd: 0.005 },
///   { label: "B", upper_pd: 0.1, central_pd: 0.04 },
///   { label: "C", upper_pd: 1.0, central_pd: 0.3 },
/// ]);
/// console.log(scale.nGrades, scale.mapPd(0.02,"annual-ttc").grade);
/// scale.free();
/// ```
#[wasm_bindgen(js_name = MasterScale)]
pub struct JsMasterScale {
    pub(crate) inner: MasterScale,
}

json_round_trip!(JsMasterScale, MasterScale);

#[wasm_bindgen(js_class = MasterScale)]
impl JsMasterScale {
    /// Master scale from explicit grades.
    /// @param snapshot - Dated source identity with id, version, source, ISO effective_date and applicability.
    /// @param probabilityBasis - Qualification key for horizon, default event, population, measure and conditioning.
    /// @param grades - Array of `MasterScaleGrade` objects (`label`, `upper_pd`, `central_pd`) in ascending `upper_pd` order, or its JSON text.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the list is empty, a PD is out of range,
    /// the bands do not cover [0,1], labels clash or representatives fall outside their bands.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "JsonInput")] snapshot: JsValue,
        #[wasm_bindgen(js_name = "probabilityBasis", unchecked_param_type = "string")]
        probability_basis: JsValue,
        #[wasm_bindgen(
            unchecked_param_type = "readonly generated.models.MasterScaleGrade[] | string"
        )]
        grades: JsValue,
    ) -> Result<JsMasterScale, JsValue> {
        let grades: Vec<MasterScaleGrade> = from_js_json(&grades, "grades")?;
        MasterScale::new(
            from_js_json(&snapshot, "snapshot")?,
            js_string(&probability_basis, "probabilityBasis")?,
            grades,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Select the first grade with an inclusive upper bound at or above the supplied PD.
    /// @param basis - Exact qualification key for this PD, matching the selected scale.
    /// @param pd - Default probability as a decimal from 0 through 1.
    /// @returns The grade, index, input and central PD, plus the full selected scale for replay.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the basis differs or the PD is non-finite or outside `[0, 1]`.
    #[wasm_bindgen(js_name = mapPd, unchecked_return_type = "generated.models.MasterScaleResult")]
    pub fn map_pd(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] pd: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] basis: JsValue,
    ) -> Result<JsValue, JsValue> {
        let result = self
            .inner
            .map_pd(js_f64(&pd, "pd")?, &js_string(&basis, "basis")?)
            .map_err(to_js_err)?;
        to_js_value(&result)
    }

    /// Map a batch of PDs to their grades (Python exports the rows with scale identifiers in an Arrow table).
    /// @param basis - Exact qualification key for every PD in the batch, matching the selected scale.
    /// @param pds - Default probabilities as decimals from 0 through 1, as a `number[]` or `Float64Array`.
    /// @returns One `MasterScaleResult` object per PD, in input order.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the basis differs or any PD is non-finite or outside `[0, 1]`.
    #[wasm_bindgen(js_name = mapPds, unchecked_return_type = "generated.models.MasterScaleResult[]")]
    pub fn map_pds(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] pds: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] basis: JsValue,
    ) -> Result<JsValue, JsValue> {
        let pds = js_f64_seq(&pds, "pds")?;
        let rows = self
            .inner
            .map_pds(&pds, &js_string(&basis, "basis")?)
            .map_err(to_js_err)?;
        to_js_value(&rows)
    }
}

wasm_getters!(JsMasterScale, MasterScale |s| {
    /// Normalized identifier of the selected snapshot.
    snapshot_id as snapshotId -> String = s.inner.get_snapshot_id().to_owned();
    /// Qualification key for the source probabilities.
    probability_basis as probabilityBasis -> String = s.inner.probability_basis().to_owned();
    /// Number of grades in the scale.
    n_grades as nGrades -> usize = s.inner.n_grades();
    /// Grades in ascending PD order, as `MasterScaleGrade` objects.
    grades returns "generated.models.MasterScaleGrade[]" -> Result<JsValue, JsValue> = to_js_value(&s.inner.grades());
});
