//! Stochastic structured-credit scenario waterfall pricing engine.

mod capture;
mod collector;
mod factors;
mod path;
mod pricer;
#[cfg(test)]
mod tests;

use pricer::PreparedPrepayment;
pub(crate) use pricer::{PreparedRun, StochasticPricer};
