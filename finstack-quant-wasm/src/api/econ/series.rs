//! Two-sided filtering and spectral estimates.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Separate a historical series into a Hodrick–Prescott trend and a cycle.
/// @param spec - Supply at least three finite levels in y, optional consecutive increasing integer periods (default zero-based), finite nonnegative lambda in sampling-period units and positive integer iterations. One pass is ordinary HP. Further passes smooth the residual and add it to the trend. Zero penalty interpolates the data.
/// @returns Trend and cycle in input units at every date, including endpoints, and the penalty and pass count. Both components use the whole sample, including later dates.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for gaps, fewer than three finite observations, invalid penalties or pass counts, excessive work, unresolved filter pivots or overflow.
/// @see Hodrick and Prescott (1997). Postwar U.S. Business Cycles: An Empirical Investigation. https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation
/// @see Phillips and Shi (2019, revised 2020). Boosting: Why You Can Use the HP Filter. https://arxiv.org/abs/1905.00175
#[wasm_bindgen(js_name = hp, unchecked_return_type = "generated.econ.HpFit")]
pub fn hp(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.HpSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::hp(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a one-sided periodogram, Welch average or smoothed cross spectrum.
/// @param spec - Supply at least three finite levels in y and optionally aligned other and consecutive increasing integer periods (default row order). Set demean to remove each segment mean and taper to the cosine fraction per end from 0 to 0.5. Choose segment_length from three to the sample size (default full sample), nonnegative overlap below this length and nonnegative Daniell half-width smooth in bins. The odd circular window must fit a segment. Zero overlap and smooth disable each operation.
/// @returns Frequencies in cycles per period, power in squared units per bin, segment counts and omitted tail length. With other as input X and y as response Y, includes Y times conjugate X, squared coherence, gain and phase in radians. Undefined ratios and angles are null at bins with insufficient power. In a single unsmoothed segment coherence is one by construction wherever both powers are positive.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for misaligned series or periods, nonfinite observations, invalid taper, segment or smoothing settings, excessive work or unrepresentable spectral power.
/// @see Welch (1967). The use of fast Fourier transform for the estimation of power spectra: A method based on time averaging over short, modified periodograms. https://doi.org/10.1109/TAU.1967.1161901
#[wasm_bindgen(js_name = spectrum, unchecked_return_type = "generated.econ.SpectrumFit")]
pub fn spectrum(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SpectrumSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::spectrum(&specification(&spec)?).map_err(to_js_err)?)
}
