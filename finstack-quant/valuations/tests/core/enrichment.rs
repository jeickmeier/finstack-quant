//! Metric enrichment through a caller-supplied registry.

use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::{InstrumentType, ModelKey, PricerKey};
use std::sync::atomic::Ordering;
use time::macros::date;

#[test]
fn spread_equivalent_metric_preserves_selected_custom_registry() {
    let (bond, market) = super::registry::credit_bond();
    let (pricers, calls) =
        super::counted_registry(PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate));
    let result = pricers
        .price_with_metrics(
            &bond,
            ModelKey::HazardRate,
            &market,
            date!(2025 - 01 - 15),
            &[MetricId::ZSpread, MetricId::Dv01],
            Default::default(),
        )
        .expect("spread and risk through the selected registry");

    // Offline USD DCF for the zero-recovery bond. Bisection of the
    // semiannual zero-spread equation at T+1 gives 202.15734356 bp.
    assert!((result.value.amount() - 1043.7642633767).abs() < 1e-8);
    assert!((result.get_measures()["z_spread"] - 0.020215734356).abs() < 1e-9);
    assert!((result.get_measures()["dv01"] - (-0.479526862551)).abs() < 1e-9);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        3,
        "base and both DV01 repricings must use the selected pricer"
    );
}
