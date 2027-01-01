//! FX barrier expiry metadata and the shared theta horizon.

use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_barrier_option::{FxBarrierObservation, FxBarrierOption};
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;

#[test]
fn fx_barrier_generic_theta_horizon_caps_at_expiry() -> finstack_quant_core::Result<()> {
    let as_of = date(2024, 12, 30);
    let expiry = date(2025, 1, 1);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of, 0.01, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &[0.25, 0.5, 1.0, 2.0, 5.0],
            &[0.9, 1.0, 1.1, 1.2, 1.3],
            0.15,
            None,
        ))
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );
    let mut option = FxBarrierOption::example()?;
    option.expiry = expiry;
    option.payment_date = expiry;
    option.barrier = 1.60;
    option.monitoring_start_date = Some(as_of);
    option.barrier_observation = Some(FxBarrierObservation::not_breached(
        as_of, "WMR-4PM", "london",
    ));
    option.vol_surface_id = "EURUSD-VOL".into();
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option.metric_pricing_overrides.theta_period = Some(Tenor::weekly());

    assert_eq!(Instrument::expiry(&option), Some(expiry));
    assert_eq!(option.last_payment_date(&market, as_of)?, Some(expiry));
    let base_pv = option.value(&market, as_of)?.amount();
    let result = option.price_with_metrics(
        &market,
        as_of,
        &[
            MetricId::Theta,
            MetricId::ThetaCarry,
            MetricId::ThetaPeriodDays,
        ],
        PricingOptions::default(),
    )?;
    assert_eq!(result.metric(MetricId::ThetaPeriodDays), Some(7.0));
    assert_eq!(result.metric(MetricId::ThetaCarry), Some(0.0));
    // Offline QuantLib 1.43 AnalyticBarrierEngine, continuous up-and-out
    // call, two ACT/365F days. Spot at strike gives zero terminal intrinsic.
    assert!((base_pv - 4_932.566_047_045_074).abs() < 1e-8);
    assert!(
        (result.metric(MetricId::Theta).expect("theta") - (-4_932.566_047_045_074)).abs() < 1e-8
    );

    option.barrier_observation = Some(FxBarrierObservation::not_breached(
        expiry, "WMR-4PM", "london",
    ));
    option.payment_status = Some(PaymentDisposition::Discharged);
    let expired = option.price_with_metrics(
        &market,
        date(2025, 1, 2),
        &[MetricId::Theta, MetricId::ThetaPeriodDays],
        PricingOptions::default(),
    )?;
    assert_eq!(expired.metric(MetricId::Theta), Some(0.0));
    assert_eq!(expired.metric(MetricId::ThetaPeriodDays), Some(7.0));
    Ok(())
}
