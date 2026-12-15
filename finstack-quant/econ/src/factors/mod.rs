//! Mixed-frequency dynamic factors with publication-date vintages.
//!
//! Follows Bańbura and Modugno (2014), doi:10.1002/jae.2306, for missing-data
//! EM and joint news projection. Here idiosyncratic shocks are independent
//! measurement errors at the series' publication frequency. Quarterly growth
//! uses the Mariano–Murasawa (2003) log-linear approximation.

mod em;
mod model;
mod updates;

use model::{Vintage, invalid};

#[cfg(test)]
pub(crate) use em::REPORTS;
pub(crate) use model::{dynamic_factor_example, factor_nowcast_example, quarter_block};
pub(crate) use updates::{news_example, quarter_updates};

pub use model::{
    DynamicFactorFit, DynamicFactorSpec, FactorAggregation, FactorNowcastFit, FactorNowcastSpec,
    FactorRelease, FactorSeries, dynamic_factor, factor_nowcast,
};
pub use updates::{NewsFit, NewsSpec, ReleaseContribution, news};

#[cfg(test)]
mod tests;
