//! Discrete quarterly credit histories. One spell belongs either to an issuer or
//! to one of its facilities. A closed loan never ends the issuer's own history.
//! See Aalen and Johansen (1978), <https://stat.ethz.ch/R-manual/R-devel/library/survival/doc/compete.pdf>
//! and Heyard et al. (2019), discrete competing-risk prediction.

mod curves;
mod evaluation;
mod facility;
mod hazards;

use curves::{Exposure, append, check_causes, check_entity, invalid};

pub(crate) use curves::{competing_risks_example, predict_survival_example, survival_example};
pub(crate) use evaluation::evaluate_survival_example;
pub(crate) use facility::facility_path_example;

pub use curves::{
    CompetingRisksFit, CompetingRisksSpec, ExitCause, PredictSurvivalFit, PredictSurvivalSpec,
    RiskPopulation, SurvivalFit, SurvivalHistory, SurvivalPoint, SurvivalQuarter, SurvivalSpec,
    competing_risks, predict_survival, survival,
};
pub use evaluation::{
    EvaluateSurvivalFit, EvaluateSurvivalSpec, SurvivalForecast, evaluate_survival,
};
pub use facility::{FacilityPathFit, FacilityPathSpec, facility_path};

#[cfg(test)]
mod tests;
