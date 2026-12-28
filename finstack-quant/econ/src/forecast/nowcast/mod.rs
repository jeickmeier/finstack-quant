//! Vintage-matched quarterly bridge regressions. A partial monthly subtotal
//! is a separate predictor fitted on the same subset of historical months.
//! Replay errors reuse the current eligible equations, target lags and month positions.

mod bridge;
mod factor;
#[cfg(test)]
mod tests;

use bridge::{Archive, Slot};

pub use bridge::nowcast;

pub use bridge::{
    Aggregation, BridgeEquation, BridgeEstimate, BridgeRule, BridgeUpdate, FiscalPeriod,
    MonthlyRelease, NowcastAttempt, NowcastFit, NowcastSpec, NowcastStatus, Release,
};
pub use factor::NowcastFactors;
