//! Quarterly nowcasts share a release archive and fiscal calendar. The bridge
//! and factor paths select inputs at each historical cutoff separately, then
//! contribute complete first-release errors to the same covariance calculation.

mod bridge;
mod factor;
mod releases;
#[cfg(test)]
mod tests;

use bridge::{Archive, Slot};

pub use bridge::nowcast;

pub use bridge::{
    Aggregation, BridgeEquation, BridgeEstimate, BridgeRule, BridgeUpdate, FiscalPeriod,
    MonthlyRelease, NowcastAttempt, NowcastFit, NowcastSpec, NowcastStatus,
};
pub use factor::NowcastFactors;
pub use releases::{Release, ReleaseRow, ReleasesAsOfSpec, releases_as_of};
