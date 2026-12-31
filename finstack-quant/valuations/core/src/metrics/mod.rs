//! Metrics framework for clean separation of pricing and financial measures.
//!
//! This module provides a trait-based architecture for computing financial
//! metrics independently from core pricing logic. Metrics can be computed
//! on-demand, have dependencies, and are cached for efficiency.
//!
//! # Metric Contract
//!
//! Metric values are returned as raw `f64` values, but they are not unitless.
//! The authoritative semantic contract for each measure lives on
//! [`crate::metrics::MetricId`],
//! including:
//!
//! - units such as currency, currency per bp, decimal rate, or vol point
//! - bump conventions such as per-1bp or per-1 vol point
//! - sign conventions for long-holder, payer/receiver, or spot-up interpretations
//! - distinctions between similarly named measures such as `Dv01`, `Pv01`,
//!   `YieldDv01`, and `Cs01`
//!
//! Consumers should interpret values from
//! [`crate::results::ValuationResult::get_measures`] through
//! [`crate::metrics::MetricId`] rather than assuming every `f64` is a currency
//! amount.
//!
//! # Key Features
//!
//! - **Trait-based design**: `MetricCalculator` trait for custom metric implementations
//! - **Dependency management**: Automatic computation ordering based on metric dependencies
//! - **Caching**: Built-in caching of intermediate results like cashflows and discount factors
//! - **Instrument-specific**: Metrics can be registered for specific instrument types
//! - **Universal registry**: every family registry starts from the universal calculators
//!
//! # Quick Start
//!
//! The umbrella crate's `metrics` module documentation shows bucketed DV01 on a
//! bond, DV01 on a seasoned swap and the Greeks of an equity option; every
//! example calls `Instrument::price_with_metrics` with the metric ids defined here.
//!
//! # Architecture
//!
//! - **`MetricId`**: Strongly-typed identifiers for all metrics
//! - **`MetricCalculator`**: Trait for implementing custom metrics
//! - **`MetricContext`**: Context containing instrument, market data, and cached results
//! - **`MetricRegistry`**: Registry for managing calculators and dependencies
//! - **Risk metrics**: Specialized calculators for DV01, bucketed risk, and time decay
//!
//! # References
//!
//! - Fixed-income risk measures: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
//! - Curve construction and sensitivities: `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
//! - VaR and Expected Shortfall interpretation: `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//!

// Internal submodules (organized by concern)

mod buckets;
pub(crate) mod finite_difference;
pub(crate) mod ids;
pub(crate) mod period_cash;
mod price_pct;
pub(crate) mod registration_macro;
pub(crate) mod registry;
pub mod returns;
pub mod risk;
#[doc(hidden)]
pub mod sensitivities;
pub(crate) mod traits;
pub(crate) mod universal;

// Core surface (supported)
pub use buckets::{
    STANDARD_BUCKET_LABELS, STANDARD_BUCKETS_YEARS, format_bucket_label, format_key_rate_label,
    parse_key_rate_label, validate_buckets_strictly_increasing,
};
pub use finite_difference::bump_surface_vol_absolute;
pub use ids::group::MetricGroup;
pub use ids::metric_id::MetricId;
#[doc(hidden)]
pub use ids::suggest::closest_metric_names;
pub use ids::unit::{MetricConvention, MetricDenominator, MetricNormalization, MetricUnit};
pub use period_cash::{PeriodCash, collect_period_cash};
#[doc(hidden)]
pub use price_pct::price_per_100;
pub use registry::engine::{
    DuplicateMetricRegistration, MetricAggregation, MetricBasis, MetricRegistry, ShockBasis,
};
pub use traits::{MetricCalculator, MetricContext, MetricSeed, metric_not_found};
#[doc(hidden)]
pub use universal::{PricerPublishedMetric, register_universal_metrics};

// Family-facing finite-difference helpers and calculators.
//
// Instrument families compose these; they are not a supported downstream API
// and stay out of the rendered documentation. The remaining family-facing
// calculators live at `metrics::sensitivities::<module>`.
#[doc(hidden)]
pub use finite_difference::{
    CORRELATION_BUMP, VOL_POINTS_PER_ABSOLUTE_VOL, active_minimum_vol,
    apply_parallel_surface_bumps_in_place, bump_active_volatility, bump_discount_curve_parallel,
    bump_scalar_price, bumped_volatility_override_dyn, central_diff_by_width, central_mixed_spans,
    min_grid_vol, replace_scalar_value, revert_scratch_bumps, scalar_numeric_value,
    scaled_central_diff_by_width, sensitivity_central_diff, unequal_three_node_curvature,
    unequal_three_node_derivative, volatility_override,
};
#[doc(hidden)]
pub use sensitivities::fd_greeks::bump::clone_with_crn_seed_if_supported;
