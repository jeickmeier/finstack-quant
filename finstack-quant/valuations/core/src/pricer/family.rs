//! Instrument families: the registration unit of the valuations stack.
//!
//! A [`Family`] names one group of instruments and owns the two registration
//! tables that make them priceable: the pricers for each
//! `(InstrumentType, ModelKey)` pair and the metric calculators that apply to
//! them. Each built-in family is a `static` defined next to its instruments
//! (`instruments::rates::RATES`, `instruments::fx::FX`, ...), and every
//! built-in instrument names its family through
//! [`Instrument::family`](crate::instruments::Instrument::family).
//!
//! Pricing with no explicit registry resolves through the instrument's
//! family, so a family is self-contained: its own registries price its own
//! instruments and compute their metrics. The umbrella family
//! `STANDARD` (umbrella crate) merges every family for closed-world
//! callers: the JSON entry points, registry introspection, and the composite
//! instruments that can hold any leg.
//!
//! # Quick Example
//!
//! A family is a `static` built from its two registration functions. The
//! registries are built on first use and shared afterwards; the universal
//! metric calculators are part of every family's metric registry.
//!
//! ```rust
//! use finstack_quant_valuations_core::metrics::{MetricId, MetricRegistry, DuplicateMetricRegistration};
//! use finstack_quant_valuations_core::pricer::{
//!     Family, InstrumentType, ModelKey, PricerKey, PricerRegistry, PricingError,
//! };
//!
//! fn no_pricers(_: &mut PricerRegistry) -> Result<(), PricingError> {
//!     Ok(())
//! }
//! fn no_metrics(_: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
//!     Ok(())
//! }
//!
//! static EMPTY: Family = Family::new("empty", no_pricers, no_metrics);
//!
//! assert_eq!(EMPTY.name(), "empty");
//! assert!(EMPTY
//!     .pricers()
//!     .get_pricer(PricerKey::new(InstrumentType::Irs, ModelKey::Discounting))
//!     .is_none());
//! // Universal metrics (theta, carry) come with every family.
//! assert!(EMPTY.metrics().has_metric(MetricId::Theta));
//! ```

use std::sync::{Arc, OnceLock};

use super::{PricerRegistry, PricingError};
use crate::metrics::{DuplicateMetricRegistration, MetricRegistry, register_universal_metrics};

type RegisterPricers = fn(&mut PricerRegistry) -> Result<(), PricingError>;
type RegisterMetrics = fn(&mut MetricRegistry) -> Result<(), DuplicateMetricRegistration>;

/// A named group of instruments with the pricers and metrics that serve them.
///
/// Families are `static` values: the registries they build are initialised
/// once, on first use, and shared for the life of the process. Instruments
/// outside the built-in families belong to [`Family::unregistered`], which
/// registers no pricers and only the universal metrics.
///
/// # Invariants
/// - Every `(InstrumentType, ModelKey)` pricer is registered by exactly one
///   family; the umbrella merges families without duplicates.
/// - A family's metric registry contains the universal metrics plus the
///   family's own calculators, so `metrics_for_instrument` answers the same
///   for an owned type as the merged umbrella registry does.
pub struct Family {
    name: &'static str,
    pricer_table: RegisterPricers,
    metric_table: RegisterMetrics,
    registries: OnceLock<FamilyRegistries>,
}

struct FamilyRegistries {
    pricers: Arc<PricerRegistry>,
    metrics: Arc<MetricRegistry>,
}

static UNREGISTERED: Family = Family::new("unregistered", |_| Ok(()), |_| Ok(()));

impl Family {
    /// Declare a family from its registration tables.
    ///
    /// # Arguments
    ///
    /// * `name` - Stable snake_case family name used in diagnostics and
    ///   introspection (for example `"rates"`).
    /// * `pricer_table` - Adds every pricer the family owns to a registry. It
    ///   must not register an instrument type another family owns.
    /// * `metric_table` - Adds the family's metric calculators to a registry.
    ///   The universal metrics are added by the family itself; do not
    ///   register them here.
    pub const fn new(
        name: &'static str,
        pricer_table: fn(&mut PricerRegistry) -> Result<(), PricingError>,
        metric_table: fn(&mut MetricRegistry) -> Result<(), DuplicateMetricRegistration>,
    ) -> Self {
        Self {
            name,
            pricer_table,
            metric_table,
            registries: OnceLock::new(),
        }
    }

    /// The family of instruments that are not registered with any built-in
    /// family.
    ///
    /// Its pricer registry is empty and its metric registry holds only the
    /// universal metrics, so such an instrument is priced through its own
    /// `value` or through a registry the caller supplies in
    /// [`PricingOptions::registry`](crate::instruments::PricingOptions::registry).
    pub fn unregistered() -> &'static Family {
        &UNREGISTERED
    }

    /// Stable snake_case family name.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Add this family's pricers to `registry`.
    ///
    /// # Arguments
    ///
    /// * `registry` - Registry receiving the pricers; an already registered
    ///   `(InstrumentType, ModelKey)` key fails with
    ///   [`PricingError::DuplicateRegistration`].
    pub fn register_pricers(&self, registry: &mut PricerRegistry) -> Result<(), PricingError> {
        (self.pricer_table)(registry)
    }

    /// Add this family's metric calculators to `registry`.
    ///
    /// The universal metrics are not part of the family table; callers
    /// assembling a registry by hand add them with
    /// [`Family::build_metrics`] or the umbrella's standard registry.
    ///
    /// # Arguments
    ///
    /// * `registry` - Registry receiving the calculators; a metric slot that
    ///   already has an owner for one of the family's instrument types fails
    ///   with [`DuplicateMetricRegistration`].
    pub fn register_metrics(
        &self,
        registry: &mut MetricRegistry,
    ) -> Result<(), DuplicateMetricRegistration> {
        (self.metric_table)(registry)
    }

    /// Build a fresh pricer registry holding only this family's pricers.
    ///
    /// # Errors
    ///
    /// Returns the registry error when the family table registers a key
    /// twice.
    pub fn build_pricers(&self) -> Result<PricerRegistry, PricingError> {
        let mut registry = PricerRegistry::new();
        self.register_pricers(&mut registry)?;
        Ok(registry)
    }

    /// Build a fresh metric registry: the universal metrics plus this
    /// family's calculators.
    ///
    /// # Errors
    ///
    /// Returns the registry error when a metric slot has two owners.
    pub fn build_metrics(&self) -> Result<MetricRegistry, DuplicateMetricRegistration> {
        let mut registry = MetricRegistry::new();
        register_universal_metrics(&mut registry)?;
        self.register_metrics(&mut registry)?;
        Ok(registry)
    }

    fn registries(&'static self) -> &'static FamilyRegistries {
        self.registries.get_or_init(|| {
            let mut pricers = PricerRegistry::new();
            pricers.set_allow_overwrite(true);
            if let Err(err) = self.register_pricers(&mut pricers) {
                tracing::error!(
                    family = self.name,
                    error = %err,
                    "built-in pricer registration returned an error"
                );
            }
            pricers.set_allow_overwrite(false);

            let mut metrics = MetricRegistry::new();
            metrics.set_allow_overwrite(true);
            if let Err(err) = register_universal_metrics(&mut metrics) {
                tracing::error!(
                    family = self.name,
                    error = %err,
                    "universal metric registration returned an error"
                );
            }
            if let Err(err) = self.register_metrics(&mut metrics) {
                tracing::error!(
                    family = self.name,
                    error = %err,
                    "built-in metric registration returned an error"
                );
            }
            metrics.set_allow_overwrite(false);

            FamilyRegistries {
                pricers: Arc::new(pricers),
                metrics: Arc::new(metrics),
            }
        })
    }

    /// The family's shared pricer registry, built on first use.
    pub fn pricers(&'static self) -> &'static PricerRegistry {
        self.registries().pricers.as_ref()
    }

    /// The family's shared pricer registry as an `Arc` for pricing options
    /// and dispatch handles.
    pub fn shared_pricers(&'static self) -> Arc<PricerRegistry> {
        Arc::clone(&self.registries().pricers)
    }

    /// The family's shared metric registry, built on first use.
    pub fn metrics(&'static self) -> &'static MetricRegistry {
        self.registries().metrics.as_ref()
    }

    /// The family's shared metric registry as an `Arc` for pricing options.
    pub fn shared_metrics(&'static self) -> Arc<MetricRegistry> {
        Arc::clone(&self.registries().metrics)
    }
}

impl std::fmt::Debug for Family {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Family").field("name", &self.name).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::MetricId;

    #[test]
    fn unregistered_family_has_no_pricers_and_only_universal_metrics() {
        let family = Family::unregistered();
        assert_eq!(family.name(), "unregistered");
        assert!(family.pricers().all_models_grouped().is_empty());
        let metrics = family.metrics();
        assert!(metrics.available_metrics().contains(&MetricId::Theta));
        assert!(!metrics.available_metrics().contains(&MetricId::Ytm));
    }

    #[test]
    fn family_registries_are_shared_singletons() {
        let family = Family::unregistered();
        assert!(std::ptr::eq(family.pricers(), family.pricers()));
        assert!(Arc::ptr_eq(
            &family.shared_pricers(),
            &family.shared_pricers()
        ));
        assert!(std::ptr::eq(family.metrics(), family.metrics()));
    }

    #[test]
    fn duplicate_family_table_fails_strict_build_but_cached_accessors_stay_strict_after_init() {
        use crate::instruments::Instrument;
        use crate::metrics::{MetricCalculator, MetricContext};
        use crate::pricer::{InstrumentType, ModelKey, Pricer, PricerKey};
        use finstack_quant_core::dates::Date;
        use finstack_quant_core::market_data::context::MarketContext;

        struct StubPricer;
        impl Pricer for StubPricer {
            fn key(&self) -> PricerKey {
                PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
            }

            fn price_dyn(
                &self,
                _instrument: &dyn Instrument,
                _market: &MarketContext,
                _as_of: Date,
            ) -> Result<crate::results::ValuationResult, PricingError> {
                Err(PricingError::UnknownPricer {
                    key: self.key(),
                    available_models: Vec::new(),
                })
            }
        }

        struct StubMetric;
        impl MetricCalculator for StubMetric {
            fn calculate(&self, _context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
                Ok(0.0)
            }
        }

        fn dup_pricers(registry: &mut PricerRegistry) -> Result<(), PricingError> {
            registry.register(StubPricer)?;
            registry.register(StubPricer)
        }

        fn dup_metrics(registry: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
            registry.register_metric(
                MetricId::Ytm,
                Arc::new(StubMetric),
                &[InstrumentType::Bond],
            )?;
            registry.register_metric(MetricId::Ytm, Arc::new(StubMetric), &[InstrumentType::Bond])
        }

        static DUP_FAMILY: Family = Family::new("dup_test", dup_pricers, dup_metrics);

        assert!(matches!(
            DUP_FAMILY.build_pricers(),
            Err(PricingError::DuplicateRegistration { .. })
        ));
        assert!(matches!(
            DUP_FAMILY.build_metrics(),
            Err(DuplicateMetricRegistration { .. })
        ));

        // Cached &'static accessors initialize without panicking and reset strictness.
        let mut cloned_pricers = DUP_FAMILY.pricers().clone();
        assert!(
            cloned_pricers
                .get_pricer(PricerKey::new(InstrumentType::Bond, ModelKey::Discounting))
                .is_some()
        );
        assert!(matches!(
            cloned_pricers.register(StubPricer),
            Err(PricingError::DuplicateRegistration { .. })
        ));

        let mut cloned_metrics = DUP_FAMILY.metrics().clone();
        assert!(cloned_metrics.has_metric(MetricId::Ytm));
        assert!(matches!(
            cloned_metrics.register_metric(
                MetricId::Ytm,
                Arc::new(StubMetric),
                &[InstrumentType::Bond]
            ),
            Err(DuplicateMetricRegistration { .. })
        ));
    }
}
