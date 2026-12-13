//! Commodity Asian option instrument module.
//!
//! The `AsianTurnbullWakeman` model key dispatches on the booked average.
//! Arithmetic uses a two-moment lognormal fit to the projected contribution.
//! Geometric uses the exact discrete Kemna–Vorst law. Both take one dated
//! price-curve forward per pending fixing and discount once at payment.

/// Pricer for commodity Asian options.
pub(crate) mod pricer;
mod types;

/// Metrics for commodity Asian options.
pub(crate) mod metrics;

pub use pricer::CommodityAsianOptionAnalyticalPricer;
pub use types::{CommodityAsianOption, CommodityAsianOptionBuilder};
