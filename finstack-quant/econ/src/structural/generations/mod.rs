//! Overlapping generations and continuous-time household economies.

mod cohorts;
mod continuous;
mod life;
mod youth;

pub use cohorts::{CohortFit, CohortSpec, cohorts};
pub use continuous::{
    ContinuousDate, ContinuousFit, ContinuousMarket, ContinuousSpec, IlliquidGrid,
    continuous_economy,
};
pub use life::{CohortDate, LifeCycleSpec};
pub use youth::{YouthDate, YouthSpec};
