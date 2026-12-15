//! Borrower liquidity, leverage and recovery under three dated paths.

mod paths;
#[cfg(test)]
mod tests;

pub use paths::{
    CreditDownside, CreditDownsideSpec, DownsideExposure, DownsideFacility, DownsidePath,
    DownsidePeriod, DownsidePeriodResult, DownsideScenario, credit_downside,
};
