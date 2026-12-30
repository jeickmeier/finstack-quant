//! Hamilton filtering, retrospective smoothing and predictive switching paths.
mod estimate;
mod filter;
mod model;
mod prediction;

pub use filter::markov_switching;
pub use model::{
    SwitchingFit, SwitchingForecast, SwitchingParameters, SwitchingPrediction, SwitchingSpec,
};
