//! Monte Carlo pricing of structured-credit waterfalls using the selected
//! monthly prepayment, default and recovery assumptions.

#[cfg(test)]
pub(crate) mod calibrations;
pub(crate) mod pricer;
