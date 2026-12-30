//! Issuer forecasting, structural change and panel dynamics.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Search a regression history for changes in fitted coefficients.
/// @param spec - Give consecutive period ordinals, finite first-release outcomes `y` and one `x` row per period in `names` order. Omit the intercept and use empty rows for a change in mean. Supply nondecreasing publication days `available` and inclusive cutoff `as_of`, both in days since 1970-01-01. Require `min_segment` above the coefficient count including the intercept, and enough visible rows for `max_breaks + 1` segments with at least one break allowed. Choose sequential false alarm probability `alpha` in (0, 1). Supply at least two Gaussian bootstrap replications and an unsigned 32-bit seed for the single-look test.
/// @returns BIC by break count, first period of each new segment in the selected partition, intercept-first coefficients, CUSUM and a bootstrap p-value for the best single split. The separate sequential monitor reports the first alert in `alarm`, or null if none.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or periods have gaps, releases are out of order, the cutoff leaves too few rows, a segment lacks rank, a partition has zero residual variance or the search exceeds its budget. Also throws if the bootstrap F statistic cannot be represented.
/// @see Bai and Perron (2003). Computation and Analysis of Multiple Structural Change Models. https://doi.org/10.1002/jae.659
#[wasm_bindgen(js_name = breaks, unchecked_return_type = "generated.econ.BreaksFit")]
pub fn breaks(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BreaksSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::breaks(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a dynamic panel by Arellano–Bond difference GMM.
/// @param spec - Supply one finite level `y` per unique integer entity and period, in any row order. Flatten strictly exogenous levels `x` by row in `names` order. Exclude the constant and automatic `lag_y`. Use empty names and data without controls. Gaps restart histories. Require `2 <= min_lag <= max_lag` below the row count, with a continuous history reaching the last lag. Contributing issuers must outnumber instruments. Level instruments collapse by lag. Set `two_step` to true for efficient weighting with Windmeijer correction or false for one step without correction. Use `systemGmm` for independent choices.
/// @returns Slopes, issuer-robust covariance, instrument counts and differenced residuals in entity-period order. Use `rows` to locate original inputs. Hansen inference requires an overidentified two-step fit. If deleting an issuer loses identification, affected standard errors are null with reasons in `uncertainty_unavailable`.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or keys repeat, the lag window lacks support, instruments outnumber or equal contributing issuers, or the moment covariance or design is singular. Also throws if the covariance, serial test or Hansen statistic overflows.
/// @see Arellano and Bond (1991). Some Tests of Specification for Panel Data: Monte Carlo Evidence and an Application to Employment Equations. https://doi.org/10.2307/2297968
/// @see Windmeijer (2005). A finite sample correction for the variance of linear efficient two-step GMM estimators. https://doi.org/10.1016/j.jeconom.2004.02.005
#[wasm_bindgen(js_name = dynamicPanel, unchecked_return_type = "generated.econ.DynamicPanelFit")]
pub fn dynamic_panel(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicPanelSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_panel(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate sector effects and partially pooled issuer intercepts by restricted maximum likelihood.
/// @param spec - Give complete rows with a nonblank issuer ID, one stable sector per issuer, finite outcome `y` and finite predictor vector `x` in unique `names` order. Omit the intercept and use empty names and predictors for sector means alone. Optional `interactions` lists distinct predictors with sector-specific slopes and requires multiple sectors. Omit it for common slopes. Include repeated observations, more issuers than sectors and more rows than fixed coefficients.
/// @returns Fixed coefficients in `terms` order, issuer and residual variances in squared outcome units and shrunken issuer offsets in outcome units. The `random.competitors` list reports other minima within two criterion units that change an offset by at least 0.1 residual standard deviations.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or sector assignments conflict, interaction labels are invalid, support or rank is insufficient, or the restricted likelihood minimum cannot be resolved within the search budget. Also throws if the estimated variances or issuer effects overflow.
/// @see Bates, Mächler, Bolker and Walker (2015). Fitting Linear Mixed-Effects Models Using lme4. https://doi.org/10.18637/jss.v067.i01
#[wasm_bindgen(js_name = mixedEffects, unchecked_return_type = "generated.econ.MixedEffectsFit")]
pub fn mixed_effects(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MixedEffectsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::mixed_effects(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate asymmetric responses to increases and decreases in economic drivers.
/// @param spec - Use consecutive fiscal quarter ordinals in `periods` (Q1 divisible by four). Supply one outcome `y` per quarter, using null before release. Missing outcomes exclude affected lags without closing gaps. Supply complete finite driver levels in rows of `x` in `dynamics.names` order, with both increases and decreases. Set `dynamics.orders` to unique pairs of nonnegative lag counts `p` (outcomes) and `q` (last driver lag, zero for current only). Optional `dynamics.seasonal` adds quarterly indicators, off by default. Set `horizon` in quarters, zero for impact only. The first supplied quarter anchors the signed sums and sample window. Slice the histories before calling `nardl` to change the window. It ignores `dynamics.start`.
/// @returns Stable equation selected by BIC and signed responses to permanent +1 and −1 steps per driver, from impact through the horizon in outcome units. Symmetry tests condition on the selected order. Check driver warnings for unavailable tests or long-run effects.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the calendar has gaps, drivers are incomplete, no outcome has been released, no stable identified lag order fits or the requested path is too large. Also throws if accumulating signed changes or propagating the response path overflows.
/// @see Shin, Yu and Greenwood-Nimmo (2014). Modelling Asymmetric Cointegration and Dynamic Multipliers in a Nonlinear ARDL Framework. https://doi.org/10.1007/978-1-4899-8008-3_9
#[wasm_bindgen(js_name = nardl, unchecked_return_type = "generated.econ.NardlFit")]
pub fn nardl(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NardlSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::nardl(&specification(&spec)?).map_err(to_js_err)?)
}

/// Predict outcomes for established and unseen borrowers under partial pooling.
/// @param spec - Pass the complete `mixedEffects` result as `fit`, preserving its coefficient order and issuer effects. Match the training `names` exactly and supply one finite predictor vector `x` in that order and units without intercept or interactions. Give a nonblank issuer ID and a represented sector. A known issuer must retain its fitted sector.
/// @returns Population and conditional means in outcome units. For a known issuer, `offset` is the fitted adjustment, possibly zero. For an unseen issuer it is null and both means coincide.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or labels, sectors, dimensions or fitted values are invalid. Also throws if issuer weights disagree with counts and variances at the precision of the 12-digit examples or if adding the issuer offset overflows.
/// @see Bates, Mächler, Bolker and Walker (2015). Fitting Linear Mixed-Effects Models Using lme4. https://doi.org/10.18637/jss.v067.i01
#[wasm_bindgen(js_name = predictMixed, unchecked_return_type = "generated.econ.PredictMixedFit")]
pub fn predict_mixed(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictMixedSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_mixed(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate the issuer effects of a mixed-effects fit.
///
/// Free-function twin of Python `econ.mixed_effects_table` (Rust `MixedEffectsFit::to_table`).
/// @param fit - `MixedEffectsFit` returned by `mixedEffects`. The issuer counts, shrinkage weights and offsets come from `random.effects` in training issuer order.
/// @returns `TableEnvelope` with one row per training issuer: `issuer`, `sector`, `count`, `weight` (shrinkage weight) and `offset` (outcome units).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `MixedEffectsFit` schema.
#[wasm_bindgen(js_name = mixedEffectsTable, unchecked_return_type = "TableEnvelope")]
pub fn mixed_effects_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MixedEffectsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::MixedEffectsFit::to_table)
}
