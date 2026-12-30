//! Mixed-frequency dynamic factors with publication-date vintages.
//!
//! Follows Bańbura and Modugno (2014), doi:10.1002/jae.2306, for missing-data
//! EM and joint news projection. Here idiosyncratic shocks are independent
//! measurement errors at the series' publication frequency. Quarterly growth
//! uses the Mariano–Murasawa (2003) log-linear approximation.

mod em;
pub(crate) mod model;
mod updates;

use model::invalid;

pub(crate) use em::training;
pub(crate) use model::{Vintage, quarter_block};
pub(crate) use updates::quarter_updates;

pub use model::{
    DynamicFactorFit, DynamicFactorSpec, FactorAggregation, FactorNowcastFit, FactorNowcastSpec,
    FactorRelease, FactorSeries, dynamic_factor, factor_nowcast,
};
pub use updates::{NewsFit, NewsSpec, ReleaseContribution, news};

#[cfg(test)]
mod tests;
