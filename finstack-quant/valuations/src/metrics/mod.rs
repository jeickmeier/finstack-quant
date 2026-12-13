//! Metrics framework, registry, cross-instrument aggregation, and Historical VaR.

pub mod risk;

pub use finstack_quant_valuations_core::metrics::returns;
#[doc(hidden)]
pub use finstack_quant_valuations_core::metrics::sensitivities;
pub use finstack_quant_valuations_core::metrics::{
    DuplicateMetricRegistration, MetricAggregation, MetricBasis, MetricCalculator, MetricContext,
    MetricConvention, MetricDenominator, MetricGroup, MetricId, MetricNormalization,
    MetricRegistry, MetricSeed, MetricUnit, PeriodCash, STANDARD_BUCKETS_YEARS, ShockBasis,
    bump_surface_vol_absolute, collect_period_cash, format_key_rate_label, parse_key_rate_label,
    validate_buckets_strictly_increasing,
};
