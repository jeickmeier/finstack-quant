//! Declarative macro for simplifying metric registration.
//!
//! This module provides a macro to reduce boilerplate in instrument metric registration.

/// Simplifies instrument-specific metric registration by providing a declarative syntax.
///
/// Each `(metric, instrument)` pair has one owner. Checked registration rejects
/// accidental duplicates while allowing a specialized calculator alongside the
/// registry's universal default. Intentional caller overrides use
/// [`MetricRegistry::replace_metric`](crate::metrics::MetricRegistry::replace_metric).
///
/// `metrics` entries name a built-in `MetricId` variant; the optional `custom`
/// list takes string ids registered through `MetricId::custom`. Every
/// calculator is wrapped in an `Arc`. The optional third tuple element
/// names a [`MetricAggregation`](crate::metrics::MetricAggregation) variant.
/// Without it the owner supplies no sizing or aggregation convention.
///
/// See unit tests and `examples/` for usage.
#[macro_export]
macro_rules! register_metrics {
    (
        registry: $registry:expr_2021,
        instrument: $instrument:expr_2021,
        metrics: [
            $(($metric_id:ident, $calculator:expr_2021 $(, $aggregation:ident)?)),* $(,)?
        ]
        $(, custom: [
            $(($custom_id:literal, $custom_calculator:expr_2021 $(, $custom_aggregation:ident)?)),* $(,)?
        ])?
        $(,)?
    ) => {{
        use $crate::metrics::MetricId;
        use std::sync::Arc;

        $(
            $crate::register_metrics!(@register $registry, MetricId::$metric_id,
                Arc::new($calculator), &[$instrument] $(, $aggregation)?);
        )*
        $($(
            $crate::register_metrics!(@register $registry, MetricId::custom($custom_id),
                Arc::new($custom_calculator), &[$instrument] $(, $custom_aggregation)?);
        )*)?
    }};
    (@register $registry:expr_2021, $id:expr_2021, $calculator:expr_2021, $instruments:expr_2021) => {
        $registry.register_metric($id, $calculator, $instruments)?
    };
    (@register $registry:expr_2021, $id:expr_2021, $calculator:expr_2021, $instruments:expr_2021,
        $aggregation:ident) => {
        $registry.register_aggregate_metric(
            $id, $calculator, $instruments, $crate::metrics::MetricAggregation::$aggregation,
        )?
    };
}

#[cfg(test)]
mod tests {
    use crate::metrics::{MetricCalculator, MetricContext, MetricId, MetricRegistry};
    use crate::pricer::InstrumentType;
    use finstack_quant_core::Result;

    struct DummyCalculator;
    impl MetricCalculator for DummyCalculator {
        fn calculate(&self, _context: &mut MetricContext) -> Result<f64> {
            Ok(42.0)
        }
    }

    #[test]
    fn macro_rejects_duplicate_instrument_owner() {
        fn register(
            registry: &mut MetricRegistry,
        ) -> std::result::Result<(), crate::metrics::DuplicateMetricRegistration> {
            register_metrics! {
                registry: registry,
                instrument: InstrumentType::Bond,
                metrics: [(Accrued, DummyCalculator)]
            }
            Ok(())
        }

        let mut registry = MetricRegistry::new();
        register(&mut registry).expect("first owner");
        assert!(matches!(
            register(&mut registry),
            Err(crate::metrics::DuplicateMetricRegistration {
                metric,
                instrument: Some(InstrumentType::Bond),
            }) if metric == MetricId::Accrued
        ));
    }

    #[test]
    fn test_register_metrics_macro()
    -> std::result::Result<(), crate::metrics::DuplicateMetricRegistration> {
        let mut registry = MetricRegistry::new();

        register_metrics! {
            registry: registry,
            instrument: InstrumentType::Bond,
            metrics: [
                (Accrued, DummyCalculator, NativeMoney),
                (Ytm, DummyCalculator),
            ],
            custom: [("custom_metric", DummyCalculator, NativeMoney)]
        }

        assert!(registry.is_applicable(&MetricId::Accrued, InstrumentType::Bond));
        assert!(registry.is_applicable(&MetricId::Ytm, InstrumentType::Bond));
        let custom = MetricId::custom("custom_metric");
        let basis = registry
            .declared_basis(&custom, InstrumentType::Bond)
            .unwrap();
        assert_eq!(
            basis.aggregation,
            crate::metrics::MetricAggregation::NativeMoney
        );
        assert!(
            registry
                .declared_basis(&MetricId::Ytm, InstrumentType::Bond)
                .is_none()
        );
        Ok(())
    }
}
