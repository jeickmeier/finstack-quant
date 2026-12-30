//! Hamilton filtering, retrospective smoothing and predictive switching paths.
//!
//! Each modeled row conditions on the current state and the previous
//! states needed to center the autoregression. The reported paths marginalize
//! that history to one probability per current state.

mod estimate;
mod filter;
mod model;
mod prediction;

pub use filter::markov_switching;
pub use model::{
    SwitchingFit, SwitchingForecast, SwitchingParameters, SwitchingPrediction, SwitchingSpec,
};
