//! Integration tests for cross-factor gamma metrics.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

fn build_discount_curve(id: &str, as_of: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0f64, 1.0f64),
            (
                1.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 1.0)
                    .expect("continuous zero rate"),
            ),
            (
                5.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
            (
                10.0f64,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 10.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build")
}

fn build_hazard_curve(id: &str, as_of: Date, hazard_rate: f64) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0f64, hazard_rate), (5.0f64, hazard_rate)])
        .build()
        .expect("hazard curve should build")
}

fn build_test_bond(as_of: Date) -> Bond {
    let mut bond = Bond::fixed(
        "CROSS-GAMMA-BOND",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond construction should succeed");
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond
}

fn build_market(as_of: Date, rate: f64, hazard_rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of, rate))
        .expect("insert market curve")
        .insert(build_hazard_curve("USD-CREDIT", as_of, hazard_rate))
        .expect("insert market curve")
}

#[test]
fn cross_gamma_credit_rejects_unreplayable_hazard_curve() {
    let as_of = date!(2025 - 01 - 01);
    let bond = build_test_bond(as_of);
    let market = build_market(as_of, 0.04, 0.02);
    let error = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CrossGammaRatesCredit],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("lossless calibration recipe"));
}

#[test]
fn cross_factor_metric_ids_round_trip_strict_parsing() {
    for id in [
        MetricId::CrossGammaRatesCredit,
        MetricId::CrossGammaSpotVol,
        MetricId::CrossGammaSpotCredit,
        MetricId::CrossGammaFxVol,
        MetricId::CrossGammaFxRates,
        MetricId::CrossGammaCreditVol,
    ] {
        let parsed = MetricId::parse_strict(id.as_str()).expect("metric id should parse");
        assert_eq!(parsed, id);
    }
}
