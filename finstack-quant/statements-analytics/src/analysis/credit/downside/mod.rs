//! Borrower liquidity, leverage and recovery under three dated paths.

mod paths;
#[cfg(test)]
mod tests;

pub use paths::{
    CreditDownside, CreditDownsideSpec, DownsideConstraint, DownsideExposure, DownsideFacility,
    DownsidePath, DownsidePeriod, DownsidePeriodResult, DownsideScenario, FirstConstraint,
    credit_downside,
};
