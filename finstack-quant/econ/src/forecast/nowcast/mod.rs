//! Vintage-matched quarterly bridge regressions. A partial monthly subtotal
//! is a separate predictor fitted on the same subset of historical months.
//! Replay errors reuse the current eligible equations, target lags and month positions.

mod bridge;
mod factor;

use bridge::{Archive, Slot};

pub(crate) use bridge::{NowcastRequest, nowcast, validate};

pub use bridge::{
    Aggregation, BridgeEquation, BridgeEstimate, BridgeRule, BridgeUpdate, MonthlyRelease,
    NowcastAttempt, NowcastFit, NowcastSpec, NowcastStatus,
};
pub use factor::NowcastFactors;
