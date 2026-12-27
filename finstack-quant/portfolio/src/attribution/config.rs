//! Shared reporting basis and period configuration for attribution models.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::wire::DateWire;
use serde::{Deserialize, Serialize};

/// The common return, valuation, FX and fee conventions for both sides of an
/// attribution comparison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportingBasis {
    /// Identifier of the portfolio realized return series.
    pub portfolio_series_id: String,
    /// Identifier of the benchmark realized return series.
    pub benchmark_series_id: String,
    /// Identifier of the common total-return policy, including reinvestment.
    pub return_policy: String,
    /// Identifier of the common valuation clock, settlement and price basis.
    pub valuation: String,
    /// Identifier of the common FX conversion policy.
    pub fx: String,
    /// Identifier of the common fee treatment.
    pub fees: String,
}

/// Opening and closing dates, reporting currency, and basis for one
/// single-period Brinson-Fachler or curve-by-sector grid attribution run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttributionPeriodConfig {
    /// Opening valuation date of the period.
    #[schemars(with = "DateWire")]
    pub start: Date,
    /// Closing valuation date strictly after [`start`](Self::start).
    #[schemars(with = "DateWire")]
    pub end: Date,
    /// Reporting currency for returns and weights.
    pub currency: Currency,
    /// Declared common observation, valuation, FX, and fee basis.
    pub basis: ReportingBasis,
}
