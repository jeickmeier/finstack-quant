//! Commodity Asian option instrument module.
//!
//! Uses distinct model keys for exact geometric and fitted arithmetic Asian
//! options: `AsianGeometricBS` (Kemna–Vorst) and `AsianTurnbullWakeman`
//! (two-moment lognormal fit). Both take one dated price-curve forward per
//! pending fixing and discount once at payment.

/// Pricer for commodity Asian options.
pub(crate) mod pricer;
mod types;

/// Metrics for commodity Asian options.
pub(crate) mod metrics;

pub use pricer::{CommodityAsianGeometricPricer, CommodityAsianTurnbullWakemanPricer};
pub use types::{CommodityAsianOption, CommodityAsianOptionBuilder};
