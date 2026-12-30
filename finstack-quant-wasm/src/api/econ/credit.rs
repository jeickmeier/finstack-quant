//! Survival analysis, competing exits and ordered grade transitions.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Fit conditional exit probabilities for borrowers or individual facilities.
/// @param spec - Supply a survival sample with one finite x row per quarter in names order, known before the quarter. Set duration to include log age in quarters. Use nonnegative ridge on the raw slopes (zero disables shrinkage). For fixed-term facilities, set positive maturity_age in quarters and include maturity and at least one other cause. Omit maturity_age to estimate every exit.
/// @returns Log odds relative to continued exposure. Rows follow cause order, excluding deterministic maturity. Each row lists the intercept, named slopes and optional log-age slope. Counts start with continued exposure and include all causes.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when histories violate release or term rules, predictors do not match names, training lacks a reference outcome or fitted cause, or unpenalized outcomes are separated. Also throws if the hazard optimizer fails to converge or fitted scores exceed finite range.
/// @see Heyard et al. (2019). Dynamic clinical prediction models for discrete time-to-event data with competing risks. https://doi.org/10.1002/bimj.201700259
#[wasm_bindgen(js_name = competingRisks, unchecked_return_type = "generated.econ.CompetingRisksFit")]
pub fn competing_risks(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CompetingRisksSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::competing_risks(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate frozen rating forecasts against matured borrower outcomes.
/// @param spec - Supply 2 to 32 performing grades, best first, and one forecast per issuer and origin quarter. Use zero-based start and end indices and probabilities summing to one with default last. Set a positive horizon in quarters. Supply end and available together, with release at or after origin + horizon. Only outcomes released by as_of enter scores.
/// @returns Observed and expected counts by starting and ending grade, scored row indices, Brier loss with issuer-clustered uncertainty, log loss in nats and downgrade AUC. A zero probability on a realized grade increments impossible and leaves log_loss as null. AUC requires both classes.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when grade histories conflict, a decision repeats, a release precedes maturity or the probability vector is invalid. Also throws if losses or clustered uncertainty cannot be represented.
/// @see Brier (1950). Verification of Forecasts Expressed in Terms of Probability. https://journals.ametsoc.org/view/journals/mwre/78/1/1520-0493_1950_078_0001_vofeit_2_0_co_2.xml
#[wasm_bindgen(js_name = evaluateMigration, unchecked_return_type = "generated.econ.EvaluateMigrationFit")]
pub fn evaluate_migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateMigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Compare survival predictions with observed events and censored histories.
/// @param spec - Use one risk population and cause, a positive horizon in quarters and one probability per risk entity and origin. Borrower forecasts require `default`. Keep censored records and consistent event histories across origins. An observation enters only when `origin + horizon <= as_of` and `available <= as_of`, using quarter ordinals.
/// @returns Mature and pending counts, calibration, discrimination and issuer uncertainty. Events precede censoring at a tied close. The forecast mean includes mature censored rows. Missing censoring support withholds outcome scores. Inspect `warnings` for missing scores and standard errors.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when a probability or follow-up length is out of range, an entity and origin repeat, training uses future data, release precedes follow-up or first exits conflict. Also throws if the forecast mean or censoring-adjusted scores overflow.
/// @see Van Geloven et al. (2022). Validation of prediction models in the presence of competing risks: a guide through modern methods. https://doi.org/10.1136/bmj-2021-069249
#[wasm_bindgen(js_name = evaluateSurvival, unchecked_return_type = "generated.econ.EvaluateSurvivalFit")]
pub fn evaluate_survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_survival(&specification(&spec)?).map_err(to_js_err)?)
}

/// Combine borrower default and survivor-only loan exits for an open facility.
/// @param spec - Matching issuer and owner, loan ID, first risk quarter ordinal, one-based opening age and term in quarters. Set entry to borrower as_of + 2 - start and at most maturity_age. Both paths use the same origin, scenario and horizon. Supply default alone for the borrower and refinancing then prepayment for the facility, conditional on borrower survival before contractual maturity. Probabilities are fractions.
/// @returns Quarterly exposure and cumulative incidence in default, maturity, refinancing and prepayment order. Default takes precedence at maturity. Exposure remains zero after payoff.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws for inconsistent identifiers, ages, dates, cause order, path dimensions or probabilities.
/// @see Underlying survival model from Heyard et al. (2019). Dynamic clinical prediction models for discrete time-to-event data with competing risks. https://doi.org/10.1002/bimj.201700259
#[wasm_bindgen(js_name = facilityPath, unchecked_return_type = "generated.econ.FacilityPathFit")]
pub fn facility_path(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FacilityPathSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::facility_path(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate ordered borrower grade changes conditional on survival.
/// @param spec - List 2 to 32 performing grades from best to worst. Supply one row per issuer and origin quarter with zero-based start and finite x in names order. The starting grade enters automatically. Pair the next grade end (default follows the last grade) with available at or after origin + 1, or omit both. Only survivors released by as_of enter estimation. Set nonnegative ridge on standardized slopes, zero for no penalty.
/// @returns Ordered probit slopes in original units, starting grade first, increasing cutpoints, zero-based training indices and counts of excluded defaults and pending outcomes.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when borrower histories conflict, predictors are incomplete, an ending grade lacks surviving observations or the design lacks support. Also throws if the probit optimizer fails to converge or scores lose precision in the original units.
/// @see Nickell, Perraudin and Varotto (2001). Stability of ratings transitions. https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf
#[wasm_bindgen(js_name = migration, unchecked_return_type = "generated.econ.MigrationFit")]
pub fn migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Project rating probabilities with an absorbing default state.
/// @param spec - Supply a migration fit and one finite x row per future quarter, in fitted names order and units. Use a borrower default_risk path from predictSurvival with matching as_of quarter, nonblank scenario and horizon. Its only cause must be default. Use conditional hazards in [0, 1] shared across performing grades.
/// @returns Cumulative transition matrices starting at one quarter. Rows index original grades, columns index horizon grades and default is last on both axes and absorbing.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when the fit, labels, exposures or path dimensions disagree, or survival is inconsistent with the default hazards. Also throws if projection loses probability mass or a grade score exceeds finite range.
/// @see Nickell, Perraudin and Varotto (2001). Stability of ratings transitions. https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf
#[wasm_bindgen(js_name = predictMigration, unchecked_return_type = "generated.econ.PredictMigrationFit")]
pub fn predict_migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictMigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Accumulate conditional hazards along a future predictor path.
/// @param spec - Supply a competingRisks fit, a nonblank scenario and one-based entry age in quarters no later than any fixed maturity. Repeat the fitted names and provide one finite x row per future quarter in those units and order. Omit the intercept and log age from x. Use empty rows if there are no named predictors.
/// @returns Conditional hazards, survival and cumulative incidence as fractions in fitted cause order, starting at step one. At fixed maturity, remaining exposure pays off. Later hazards and survival are zero.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when the fitted counts or coefficients are invalid, the scenario is blank, the opening age is invalid or the predictor path is empty, nonfinite or misaligned. Also throws if a projected logit score exceeds finite range.
/// @see Heyard et al. (2019). Dynamic clinical prediction models for discrete time-to-event data with competing risks. https://doi.org/10.1002/bimj.201700259
#[wasm_bindgen(js_name = predictSurvival, unchecked_return_type = "generated.econ.PredictSurvivalFit")]
pub fn predict_survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictSurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_survival(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate nonparametric survival and cumulative incidence with competing exits.
/// @param spec - Use population borrower with default alone, or facility with distinct causes from default, maturity, refinancing and prepayment. Supply one history per issuer (and loan ID for facilities), one-based entry age and consecutive quarter ordinals through first exit. Set x to [], known before period and available at or after period. Training stops before the first outcome released after as_of. A final observed non-exit counts as censored.
/// @returns Risk and censoring counts by age, conditional hazards, survival and cumulative incidence in cause order. Probabilities condition on survival to the earliest observed age. Histories with no released first quarter count as pending.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when an entity repeats, ages are disconnected, timing or causes are invalid, observations continue after exit or no quarter is resolved by the cutoff.
/// @see Aalen and Johansen (1978). An Empirical Transition Matrix for Non-Homogeneous Markov Chains Based on Censored Observations. https://www.math.ku.dk/bibliotek/arkivet/preprints-fra-ims/1977/preprint_1977_-_no_6_aalen__odd__johansen__s_ren_-_an_empirical_transition_matrix_for_non-homogeneous---.pdf
#[wasm_bindgen(js_name = survival, unchecked_return_type = "generated.econ.SurvivalFit")]
pub fn survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::survival(&specification(&spec)?).map_err(to_js_err)?)
}
