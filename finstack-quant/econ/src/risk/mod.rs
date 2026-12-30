//! Lower-tail backtests for one-period portfolio forecasts.
//!
//! Coverage uses the [Kupiec and Christoffersen likelihood ratios](https://www.mathworks.com/help/risk/varbacktest.cc.html).
//! Joint calibration uses the two-sided simple test of
//! [Nolde and Ziegel (2017)](https://doi.org/10.1214/17-AOAS1041).
//!
//! Use [`crate::risk_backtest()`] for aligned arrays and [`crate::risk_replay()`]
//! for issued or regenerated forecasts with an explicit period calendar.

mod backtest;
mod replay;

pub use backtest::{RiskBacktest, RiskSpec, RiskTest, risk_backtest};
pub use replay::{RiskAttempt, RiskForecast, RiskModel, RiskReplay, RiskReplaySpec, risk_replay};
