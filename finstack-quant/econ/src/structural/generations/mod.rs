//! Overlapping generations and continuous-time household economies.
//!
//! [`crate::cohorts()`] follows demographic and fiscal effects on capital.
//! [`crate::continuous_economy()`] follows an asset distribution with Poisson income
//! transitions and optional illiquid saving.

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
