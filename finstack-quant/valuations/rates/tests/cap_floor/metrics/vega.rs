//! Vega tests for interest rate options.
//!
//! Validates sensitivity to implied volatility.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorVolType, RateOptionType};
use rust_decimal::Decimal;
use time::macros::date;

fn build_flat_forward_curve(rate: f64, base_date: Date, curve_id: &str) -> ForwardCurve {
    ForwardCurve::flat(curve_id, base_date, rate, DayCount::Act360).unwrap()
}

fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(1.0, rate), (5.0, rate), (10.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn build_flat_vol_surface(vol: f64, _base_date: Date, vol_surface_id: &str) -> VolSurface {
    VolSurface::builder(vol_surface_id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 1.0, 5.0, 10.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

fn create_standard_cap(as_of: Date, end: Date, strike: f64) -> CapFloor {
    CapFloor {
        id: "CAP_TEST".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(strike).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn test_floor_vega_positive() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let floor = CapFloor {
        id: "FLOOR_TEST".into(),
        rate_option_type: RateOptionType::Floor,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: as_of,
        maturity: end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let vega = *result.get_measures().get("vega").unwrap();

    // Long floor has positive vega
    assert!(vega > 0.0, "Floor vega should be positive: {}", vega);
}

#[test]
fn test_atm_vega_higher_than_otm() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2027 - 01 - 01);

    let otm_cap = create_standard_cap(as_of, end, 0.10); // Far OTM
    let atm_cap = create_standard_cap(as_of, end, 0.05); // ATM

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // A Jan 2 first reset puts the first 10% strike more than 43
    // standard deviations OTM. PV is a required output alongside vega.
    let error = otm_cap
        .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
        .expect_err("unrepresentable first premium");
    assert!(
        error
            .to_string()
            .contains("Black-76 premium is outside the representable range"),
        "{error}"
    );
    let original_atm = atm_cap
        .price_with_metrics(&market, as_of, &[MetricId::Vega], Default::default())
        .expect("representable Jan 2 first reset");
    // QuantLib 1.44 BlackCalculator.vega per 0.01 quote move. The full
    // ATM strip includes the first USD 2.41046327 of one-day vega.
    assert!((original_atm.get_measures()["vega"] - 583.577_569_798_643_8).abs() < 1e-6);

    // Compare equal dates on the remaining eleven quarterly ACT/360
    // coupons. Both resets and payments use Fed Modified Following.
    let otm_cap = create_standard_cap(date!(2024 - 04 - 01), end, 0.10);
    let atm_cap = create_standard_cap(date!(2024 - 04 - 01), end, 0.05);
    let otm_vega = *otm_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    let atm_vega = *atm_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    assert!(
        (otm_vega - 173.505_748_971_108_37).abs() < 1e-6,
        "{otm_vega}"
    );
    assert!(
        (atm_vega - 581.167_106_526_838_7).abs() < 1e-6,
        "{atm_vega}"
    );
    // ATM options typically have higher vega than OTM
    assert!(
        atm_vega > otm_vega,
        "ATM vega ({}) should be > OTM vega ({})",
        atm_vega,
        otm_vega
    );
}

#[test]
fn test_vega_scales_with_maturity() {
    let as_of = date!(2024 - 01 - 01);

    let short_cap = create_standard_cap(as_of, date!(2025 - 01 - 01), 0.05);
    let long_cap = create_standard_cap(as_of, date!(2034 - 01 - 01), 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let short_vega = *short_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    let long_vega = *long_cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    // Longer maturity cap has more caplets, should have higher aggregate vega
    assert!(
        long_vega > short_vega,
        "10Y vega ({}) should be > 1Y vega ({})",
        long_vega,
        short_vega
    );
}

fn hull_white_term_sofr_cap(strike: f64) -> CapFloor {
    // With T+2 settlement the first fixing is Jan 2, before the Jan 4 start.
    let mut cap = create_standard_cap(date!(2024 - 01 - 04), date!(2029 - 01 - 04), strike);
    cap.forward_curve_id = "USD-SOFR-3M".into();
    cap.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    cap.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    cap
}

/// Market-quote vega and direct Hull-White σ vega live on distinct axes.
#[test]
fn test_hull_white_1f_market_and_sigma_vegas_are_distinct() {
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = date!(2024 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");
    let vol_surface = finstack_quant_valuations_test_support::volatility::relabel_quote_type(
        &build_flat_vol_surface(0.01, as_of, "USD_CAP_VOL"),
        VolQuoteType::Normal,
    )
    .expect("valid quote convention");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let opts = finstack_quant_valuations_core::instruments::PricingOptions::default()
        .with_model(ModelKey::HullWhite1F);

    // Explicit κ/σ make PV independent of the market surface, while direct
    // model-parameter σ sensitivity remains non-zero.
    let atm_cap = hull_white_term_sofr_cap(0.05);
    let err = atm_cap
        .price_with_metrics(&market, as_of, &[MetricId::Vega], opts.clone())
        .expect_err("HullWhite1F cap/floor must reject market surface Vega");
    assert!(
        err.to_string().contains("hw_sigma_vega"),
        "expected hw_sigma_vega guidance, got {err}"
    );
    let sigma_vega = *atm_cap
        .price_with_metrics(&market, as_of, &[MetricId::HwSigmaVega], opts.clone())
        .unwrap()
        .get_measures()
        .get("hw_sigma_vega")
        .unwrap();
    assert!(
        sigma_vega > 0.0,
        "HW1F direct sigma vega must be positive, got {sigma_vega}"
    );

    // Away from the money, changing σ changes direct model-parameter vega.
    let otm_cap = hull_white_term_sofr_cap(0.08);
    let low_sigma_vega = *otm_cap
        .price_with_metrics(&market, as_of, &[MetricId::HwSigmaVega], opts.clone())
        .unwrap()
        .get_measures()
        .get("hw_sigma_vega")
        .unwrap();

    let mut otm_cap_high = otm_cap;
    otm_cap_high
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.02);
    let high_sigma_vega = *otm_cap_high
        .price_with_metrics(&market, as_of, &[MetricId::HwSigmaVega], opts)
        .unwrap()
        .get_measures()
        .get("hw_sigma_vega")
        .unwrap();

    assert!(
        (high_sigma_vega - low_sigma_vega).abs() > 1e-6,
        "HW1F OTM vega must respond to hw1f_sigma: low_sigma={low_sigma_vega}, high_sigma={high_sigma_vega}"
    );
}

#[test]
fn test_hull_white_1f_pricing_does_not_sample_vol_surface() {
    use finstack_quant_core::market_data::bumps::{
        BumpMode, BumpSpec, BumpType, BumpUnits, MarketDataTarget,
    };
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = date!(2024 - 01 - 01);
    let cap = hull_white_term_sofr_cap(0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD-SOFR-3M");
    let vol_surface = finstack_quant_valuations_test_support::volatility::relabel_quote_type(
        &build_flat_vol_surface(0.01, as_of, "USD_CAP_VOL"),
        VolQuoteType::Normal,
    )
    .expect("valid quote convention");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);
    let shocked_market = market
        .bump([
            MarketDataTarget::VolSurface(CurveId::from("USD_CAP_VOL")).into_bump(BumpSpec {
                mode: BumpMode::Multiplicative,
                units: BumpUnits::Factor,
                value: 1.25,
                bump_type: BumpType::Parallel,
            }),
        ])
        .expect("surface shock");
    let opts = finstack_quant_valuations_core::instruments::PricingOptions::default()
        .with_model(ModelKey::HullWhite1F);

    let base = cap
        .price_with_metrics(&market, as_of, &[], opts.clone())
        .unwrap();
    let shocked = cap
        .price_with_metrics(&shocked_market, as_of, &[], opts.clone())
        .unwrap();

    let base_pv = base.value.amount();
    let shocked_pv = shocked.value.amount();
    assert_eq!(
        shocked_pv, base_pv,
        "HW cap pricing must not sample the volatility surface"
    );
    assert!(
        cap.price_with_metrics(&market, as_of, &[MetricId::Vega], opts)
            .is_err(),
        "HullWhite1F cap/floor must reject surface Vega"
    );
}

#[test]
fn test_vega_reasonable_magnitude() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cap = create_standard_cap(as_of, end, 0.05);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let result = cap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let vega = *result.get_measures().get("vega").unwrap();

    // Vega should be positive and reasonable (per 1% vol change for $1M 5Y cap at 30% vol)
    // Expected ~$5k-$30k for typical ATM cap; 50k is a generous upper sanity bound
    assert!(vega > 0.0, "Vega should be positive");
    assert!(
        vega < 50_000.0,
        "Vega should be reasonable for $1M 5Y cap: {}",
        vega
    );
}
