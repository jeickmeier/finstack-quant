//! Clean and dirty price calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

#[test]
fn test_clean_price_from_quoted() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = Bond::fixed(
        "CLEAN1",
        Money::new(80.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(97.5);

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::CleanPrice,
                MetricId::DirtyPrice,
                MetricId::Accrued,
                MetricId::CleanPricePct,
                MetricId::DirtyPricePct,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let clean = *result.get_measures().get("clean_price").unwrap();
    assert!((clean - 78.0).abs() < 1e-10);
    assert!((result.get_measures()["clean_price_pct"] - 97.5).abs() < 1e-10);
    // USD 80 at 5%, one day of 30/360 accrued by T+1.
    assert!((result.get_measures()["accrued"] - 0.011111111111111111).abs() < 1e-10);
    assert!((result.get_measures()["dirty_price"] - 78.0111111111111).abs() < 1e-10);
    assert!((result.get_measures()["dirty_price_pct"] - 97.51388888888889).abs() < 1e-10);
}

#[test]
fn model_price_metrics_are_settlement_anchored() {
    let as_of = date!(2025 - 01 - 01);
    let bond = Bond::fixed(
        "MODEL-CLEAN-DIRTY",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let pv_as_of = bond.value(&market, as_of).unwrap().amount();

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Accrued,
                MetricId::CleanPrice,
                MetricId::DirtyPrice,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let accrued = result.get_measures()["accrued"];
    let clean = result.get_measures()["clean_price"];
    let dirty = result.get_measures()["dirty_price"];

    // USD 2.50 semiannual coupons, Federal Reserve payment rolls, flat
    // continuous yield implied by the 5Y discount factor of 0.80.
    assert!((pv_as_of - 102.13657378994392).abs() < 1e-10, "{pv_as_of}");
    assert!((accrued - 0.01388888888888889).abs() < 1e-10, "{accrued}");
    assert!((dirty - 102.14906283717205).abs() < 1e-10, "{dirty}");
    assert!((clean - 102.13517394828317).abs() < 1e-10, "{clean}");
}
