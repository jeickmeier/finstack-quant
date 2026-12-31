use super::MetricRegistry;
use crate::metrics::{MetricAggregation, MetricGroup, MetricId, PricerPublishedMetric};
use std::sync::Arc;

#[test]
fn available_metrics_grouped_is_deterministic_and_standard_only() {
    let mut registry = MetricRegistry::new();

    for id in [
        MetricId::ThetaRollDown,
        MetricId::Dv01,
        MetricId::CleanPrice,
        MetricId::Theta,
        MetricId::custom("user_defined_metric"),
    ] {
        registry
            .register_metric(id.clone(), Arc::new(PricerPublishedMetric::new(id)), &[])
            .expect("unique test metric registration");
    }

    let first = registry.available_metrics_grouped();
    let second = registry.available_metrics_grouped();
    assert_eq!(first, second);

    assert_eq!(
        first,
        vec![
            (MetricGroup::Pricing, vec![MetricId::CleanPrice]),
            (
                MetricGroup::Carry,
                vec![MetricId::Theta, MetricId::ThetaRollDown],
            ),
            (MetricGroup::Sensitivity, vec![MetricId::Dv01]),
        ]
    );
}

#[test]
fn money_declarations_carry_a_currency_unit() {
    let mut declared = 0;
    for id in MetricId::get_standard() {
        let Some(basis) = id.basis() else { continue };
        declared += 1;
        if matches!(
            basis.aggregation,
            MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney
        ) {
            assert_eq!(id.unit(), crate::metrics::MetricUnit::Currency, "{id}");
        }
    }
    // Every name in the basis table is a standard key; a misspelt one would
    // match nothing and drop out of this count. (51 includes CrossGammaRatesVol.)
    assert_eq!(declared, 51);
    for key in [
        MetricId::VarianceVega,
        MetricId::EmbeddedOptionVega,
        MetricId::HwSigmaVega,
    ] {
        assert_eq!(
            key.basis().unwrap().aggregation,
            MetricAggregation::NativeMoney
        );
    }
}
