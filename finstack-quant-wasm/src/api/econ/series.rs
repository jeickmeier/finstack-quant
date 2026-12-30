//! Two-sided filtering and spectral estimates.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Separate a historical series into a Hodrick–Prescott trend and a cycle.
/// @param spec - Supply at least three finite levels in y, optional consecutive increasing integer periods (default zero-based), finite nonnegative lambda in sampling-period units and positive integer iterations. One pass is ordinary HP. Further passes smooth the residual and add it to the trend. Zero penalty interpolates the data.
/// @returns Trend and cycle in input units at every date, including endpoints, and the penalty and pass count. Both components use the whole sample, including later dates.
/// @throws Error - Throws for missing periods within the series, invalid input, excessive work or numerical failure.
#[wasm_bindgen(js_name = hp, unchecked_return_type = "generated.econ.HpFit")]
pub fn hp(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HpSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::hp(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a one-sided periodogram, Welch average or smoothed cross spectrum.
/// @param spec - Supply at least three finite levels in y and optionally aligned other and consecutive increasing integer periods (default row order). Set demean to remove each segment mean and taper to the cosine fraction per end from 0 to 0.5. Choose segment_length from three to the sample size (default full sample), nonnegative overlap below this length and nonnegative Daniell half-width smooth in bins. The odd circular window must fit a segment. Zero overlap and smooth disable each operation.
/// @returns Frequencies in cycles per period, power in squared units per bin, segment counts and omitted tail length. With other as input X and y as response Y, includes Y times conjugate X, squared coherence, gain and phase in radians. Undefined ratios and angles are null at bins with insufficient power.
/// @throws Error - Throws for missing periods within the series, invalid input, excessive work or numerical failure.
#[wasm_bindgen(js_name = spectrum, unchecked_return_type = "generated.econ.SpectrumFit")]
pub fn spectrum(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpectrumSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::spectrum(&specification(&spec)?).map_err(to_js_err)?)
}
