//! Survival analysis, competing exits and ordered grade transitions.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Fit conditional exit probabilities for borrowers or individual facilities.
/// @param spec - At-risk observations, outcome causes and predictors available at the start of each period. Keep borrower and facility histories separate.
/// @returns Multinomial hazard coefficients and estimation diagnostics relative to continued exposure.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = competingRisks, unchecked_return_type = "generated.econ.CompetingRisksFit")]
pub fn competing_risks(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CompetingRisksSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::competing_risks(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate frozen rating forecasts against matured borrower outcomes.
/// @param spec - Grade distributions, observed transitions and issuer identifiers on the same ordered rating scale.
/// @returns Transition counts, probabilistic scores and calibration diagnostics.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = evaluateMigration, unchecked_return_type = "generated.econ.EvaluateMigrationFit")]
pub fn evaluate_migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateMigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Compare survival predictions with observed events and censored histories.
/// @param spec - Dated probability forecasts and follow-up through the scoring cutoff with issuer identifiers for repeated observations.
/// @returns Horizon-specific calibration and discrimination with censoring and support diagnostics.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = evaluateSurvival, unchecked_return_type = "generated.econ.EvaluateSurvivalFit")]
pub fn evaluate_survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_survival(&specification(&spec)?).map_err(to_js_err)?)
}

/// Combine borrower default and survivor-only loan exits for an open facility.
/// @param spec - Matching issuer and owner, loan ID, first risk quarter ordinal, one-based opening age and term in quarters. Both paths use the same origin, scenario and horizon. Supply default alone for the borrower and refinancing then prepayment for the facility, conditional on borrower survival before contractual maturity. Probabilities are fractions.
/// @returns Quarterly exposure and cumulative incidence in default, maturity, refinancing and prepayment order. Default takes precedence at maturity. Exposure remains zero after payoff.
/// @throws Error - Throws for inconsistent identifiers, ages, dates, cause order, path dimensions or probabilities.
#[wasm_bindgen(js_name = facilityPath, unchecked_return_type = "generated.econ.FacilityPathFit")]
pub fn facility_path(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FacilityPathSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::facility_path(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate ordered borrower grade changes conditional on survival.
/// @param spec - Borrower observations, surviving grades ordered best to worst, starting grades, predictors and training cutoff.
/// @returns Ordered probit slopes, grade thresholds and estimation evidence.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = migration, unchecked_return_type = "generated.econ.MigrationFit")]
pub fn migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Project rating probabilities with an absorbing default state.
/// @param spec - Fitted grade model and future paths with matching borrower population and default probabilities in decimal units.
/// @returns Transition probabilities by horizon including default.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = predictMigration, unchecked_return_type = "generated.econ.PredictMigrationFit")]
pub fn predict_migration(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictMigrationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_migration(&specification(&spec)?).map_err(to_js_err)?)
}

/// Accumulate conditional hazards along a future predictor path.
/// @param spec - A fitted hazard model and ordered scenario predictors in training units for each projection period.
/// @returns Conditional exit probabilities, survival and cumulative incidence for each cause.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = predictSurvival, unchecked_return_type = "generated.econ.PredictSurvivalFit")]
pub fn predict_survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictSurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predict_survival(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate nonparametric survival and cumulative incidence with competing exits.
/// @param spec - Dated risk histories with observed exit causes and censoring. Use one time grid and one risk population.
/// @returns Risk counts, survival and cause-specific cumulative probabilities by period.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = survival, unchecked_return_type = "generated.econ.SurvivalFit")]
pub fn survival(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SurvivalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::survival(&specification(&spec)?).map_err(to_js_err)?)
}
