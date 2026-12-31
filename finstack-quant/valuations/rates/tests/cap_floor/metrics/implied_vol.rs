//! Implied volatility tests for interest rate options.
//!
//! Validates solving for Black volatility from market prices.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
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
use finstack_quant_valuations_rates::cap_floor::{
    CapFloor, CapFloorVolType, OvernightCouponConvention, OvernightSpreadCompounding,
    RateOptionType,
};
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
        .expiries(&[0.25, 1.0, 5.0, 10.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

/// Round-trip: pricing a caplet with a known flat surface vol and then solving
/// for the implied vol from that price must recover the input vol. This locks in
/// the dating consistency between the pricer and the implied-vol metric (same
/// fixing date, payment date, forward period, and accrual).
#[test]
fn test_implied_vol_round_trips_pricing_vol() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01);
    let end = date!(2024 - 06 - 01);
    let surface_vol = 0.30;

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(surface_vol, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let mut caplet = CapFloor {
        id: "CAPLET_RT".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: start,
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

    // Price the caplet with the surface vol, then feed that price back as the
    // market quote the implied-vol solver must match.
    let pv = caplet.value(&market, as_of).expect("caplet should price");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("implied vol should solve");
    let implied_vol = *result
        .get_measures()
        .get("implied_vol")
        .expect("implied_vol measure present");

    assert!(
        (implied_vol - surface_vol).abs() < 1e-4,
        "implied vol {implied_vol} should recover surface vol {surface_vol}"
    );
}

/// Implied vol calculation for CapFloor requires a market price
/// passed through pricing overrides on the MetricContext. Since CapFloor
/// does not carry pricing_overrides at the struct level, the implied vol metric
/// needs overrides to be set externally (e.g., via the pricing engine).
/// The metric fails with the canonical wire path when no observed premium is set.
#[test]
fn test_implied_vol_fails_without_market_price_override() {
    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01); // Future start to get t_fix > 0
    let end = date!(2024 - 06 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let vol_surface = build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let caplet = CapFloor {
        id: "CAPLET_TEST".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.05).expect("valid decimal"),
        start_date: start,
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

    // The premium comes only from market_quotes.quoted_premium. A clean price
    // in percent of par is a bond quote and must not be read as a caplet
    // premium, so the metric fails naming the canonical wire path.
    let mut caplet = caplet;
    let pv = caplet.value(&market, as_of).expect("caplet PV");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(pv.amount());
    let error = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("ImpliedVol needs market_quotes.quoted_premium");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.market_quotes.quoted_premium"),
        "{error}"
    );
}

#[test]
fn compounded_sofr_implied_vol_round_trip_uses_contractual_coupon_and_payment() {
    let as_of = date!(2024 - 12 - 02);
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 04 - 02);
    let surface_vol = 0.25;
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.04, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(
            ForwardCurve::builder("USD-SOFR-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act360)
                .knots([
                    (0.0, 1.0),
                    (0.1, 0.996755275533291),
                    (0.2, 0.993024442933235),
                    (0.3, 0.988813044611233),
                    (0.4, 0.984127320055285),
                    (0.5, 0.97897419042636),
                    (0.625, 0.97219087047314),
                    (0.75, 0.965303711708777),
                    (0.875, 0.958315594190528),
                    (1.0, 0.951229424500714),
                ])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("SOFR forward curve"),
        )
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(surface_vol, as_of, "USD_CAP_VOL"));
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SOFR-IV-ROUNDTRIP".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.04,
        start_date: start,
        maturity: end,
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    caplet.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });

    let pv = caplet
        .value(&market, as_of)
        .expect("compounded caplet price");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());
    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("compounded implied vol");
    let implied_vol = result.get_measures()["implied_vol"];
    assert!(
        (implied_vol - surface_vol).abs() < 1.0e-4,
        "shared compounded coupon/payment projection should round-trip {surface_vol}, got \
         {implied_vol}"
    );
}

#[test]
fn normal_implied_vol_round_trips_non_positive_forward() {
    let as_of = date!(2024 - 01 - 02);
    let surface_vol = 0.01;
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(-0.005, as_of, "NEGATIVE_TERM"))
        .expect("insert market curve")
        .insert_surface(
            finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                &build_flat_vol_surface(surface_vol, as_of, "USD_CAP_VOL"),
                finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
            )
            .expect("valid quote convention"),
        );
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "NORMAL-IV-NEGATIVE".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.0,
        start_date: date!(2024 - 07 - 02),
        maturity: date!(2024 - 10 - 02),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "NEGATIVE_TERM".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    caplet.vol_type = CapFloorVolType::Normal;
    let pv = caplet.value(&market, as_of).expect("normal price");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("normal implied vol");

    assert!(
        (result.get_measures()["implied_vol"] - surface_vol).abs() < 1.0e-6,
        "normal implied vol should round-trip a non-positive forward"
    );
}

#[test]
fn shifted_lognormal_implied_vol_round_trips_shifted_domain() {
    let as_of = date!(2024 - 01 - 02);
    let surface_vol = 0.30;
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(-0.005, as_of, "NEGATIVE_TERM"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(surface_vol, as_of, "USD_CAP_VOL"));
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SHIFTED-IV".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.0,
        start_date: date!(2024 - 07 - 02),
        maturity: date!(2024 - 10 - 02),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "NEGATIVE_TERM".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    caplet.vol_type = CapFloorVolType::ShiftedLognormal;
    caplet.vol_shift = 0.02;
    // An explicit displacement cannot relabel the original unshifted grid.
    let error = caplet
        .value(&market, as_of)
        .expect_err("zero strike on an unshifted source");
    assert!(
        error
            .to_string()
            .contains("Black strike must be finite and positive"),
        "{error}"
    );
    let surface = VolSurface::builder("USD_CAP_VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::ShiftedBlackLognormal)
        .displacements(&[0.02; 4])
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 5.0, 10.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[surface_vol; 5])
        .row(&[surface_vol; 5])
        .row(&[surface_vol; 5])
        .row(&[surface_vol; 5])
        .build()
        .expect("shifted source");
    let market = market.insert_surface(surface);
    let pv = caplet.value(&market, as_of).expect("shifted price");
    // QuantLib 1.44 displaced Black with 182 ACT/365F fixing days,
    // 92 ACT/360 accrual days and 274 ACT/360 discount days.
    assert!(
        (pv.amount() - 36.777_837_935_314_245).abs() < 1e-6,
        "{pv:?}"
    );
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("shifted implied vol");

    assert!(
        (result.get_measures()["implied_vol"] - surface_vol).abs() < 1.0e-4,
        "shifted-lognormal implied vol should round-trip on shifted positive rates"
    );
}

#[test]
fn same_day_caplet_does_not_synthesize_option_time() {
    let as_of = date!(2024 - 03 - 01);
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(0.12, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "SAME-DAY-IV".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.05,
        start_date: as_of,
        maturity: date!(2024 - 06 - 01),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    let intrinsic = caplet.value(&market, as_of).expect("intrinsic price");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(intrinsic.amount());

    let err = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("fixed/same-day caplet must not return 0.0 sentinel per Rec 06 Cl. 8-9");

    assert!(err.to_string().contains("time_to_fixing"), "{err}");
}

#[test]
fn auto_implied_vol_round_trips_negative_rate_normal_quote() {
    let as_of = date!(2024 - 01 - 02);
    let surface_vol = 0.01;
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(-0.005, as_of, "NEGATIVE_TERM"))
        .expect("insert market curve")
        .insert_surface(
            finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                &build_flat_vol_surface(surface_vol, as_of, "USD_CAP_VOL"),
                finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
            )
            .expect("valid quote convention"),
        );
    let mut caplet = CapFloor::new(finstack_quant_valuations_rates::cap_floor::CapFloorParams {
        id: "AUTO-IV-NEGATIVE".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.0,
        start_date: date!(2024 - 07 - 02),
        maturity: date!(2024 - 10 - 02),
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "NEGATIVE_TERM".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
    })
    .expect("caplet");
    caplet.vol_type = CapFloorVolType::Normal;
    let pv = caplet.value(&market, as_of).expect("normal price");
    caplet
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());

    let result = caplet
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("normal implied vol");

    assert!(
        (result.get_measures()["implied_vol"] - surface_vol).abs() < 1.0e-4,
        "Implied vol must invert the original normal quote"
    );
}

#[test]
fn test_standalone_implied_vol_and_model_dispatch_guards() {
    use finstack_quant_models::closed_form::IvControls;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = date!(2024 - 01 - 01);
    let start = date!(2024 - 03 - 01);
    let end = date!(2024 - 06 - 01);
    let controls = IvControls::new(5.0, 1e-10, 100, 1e-8, 1e-10).unwrap();

    let black_market = MarketContext::new()
        .insert(build_flat_discount_curve(0.05, as_of, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M"))
        .unwrap()
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_CAP_VOL"));

    let black_caplet = CapFloor {
        id: "STANDALONE-BLACK".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: Money::new(1_000_000.0, Currency::USD).unwrap(),
        strike: Decimal::try_from(0.05).unwrap(),
        start_date: start,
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
    assert_eq!(black_caplet.default_model(), ModelKey::Black76);

    // Round-trip via standalone CapFloor::implied_vol.
    let pv = black_caplet.value(&black_market, as_of).unwrap();
    let solved = black_caplet
        .implied_vol(&black_market, as_of, pv, &controls)
        .expect("standalone Black implied_vol");
    assert!((solved - 0.30).abs() < 1e-8, "solved={solved}");

    // Model mismatch: ModelKey::Normal rejects Lognormal caplet.
    assert!(
        black_caplet
            .price_with_metrics(
                &black_market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::Normal),
            )
            .is_err(),
        "ModelKey::Normal must reject Lognormal CapFloor"
    );

    // Currency mismatch rejection.
    let eur_price = Money::new(pv.amount(), Currency::EUR).unwrap();
    assert!(
        black_caplet
            .implied_vol(&black_market, as_of, eur_price, &controls)
            .is_err()
    );

    // Expired optionlet rejection.
    assert!(
        black_caplet
            .implied_vol(&black_market, end, pv, &controls)
            .is_err()
    );

    // Below-arbitrage-bound (negative price) rejection.
    let neg_price = Money::new(-1.0, Currency::USD).unwrap();
    assert!(
        black_caplet
            .implied_vol(&black_market, as_of, neg_price, &controls)
            .is_err()
    );

    // Multi-period Cap rejection.
    let mut cap = black_caplet.clone();
    cap.rate_option_type = RateOptionType::Cap;
    cap.maturity = date!(2025 - 03 - 01);
    assert!(
        cap.implied_vol(&black_market, as_of, pv, &controls)
            .is_err()
    );

    // Normal caplet: default_model() is Normal, ModelKey::Black76 rejects Normal.
    let normal_surface = VolSurface::builder("USD_NORMAL_VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 5.0])
        .secondary_values(&[0.01, 0.05, 0.10])
        .row(&[0.01, 0.01, 0.01])
        .row(&[0.01, 0.01, 0.01])
        .row(&[0.01, 0.01, 0.01])
        .build()
        .unwrap();
    let normal_market = MarketContext::new()
        .insert(build_flat_discount_curve(0.05, as_of, "USD_OIS"))
        .unwrap()
        .insert(build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M"))
        .unwrap()
        .insert_surface(normal_surface);
    let mut normal_caplet = black_caplet;
    normal_caplet.vol_type = CapFloorVolType::Normal;
    normal_caplet.vol_surface_id = "USD_NORMAL_VOL".into();
    assert_eq!(normal_caplet.default_model(), ModelKey::Normal);
    assert!(
        normal_caplet
            .price_with_metrics(
                &normal_market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::Black76),
            )
            .is_err(),
        "ModelKey::Black76 must reject Normal CapFloor"
    );
    let normal_pv = normal_caplet.value(&normal_market, as_of).unwrap();
    let solved_normal = normal_caplet
        .implied_vol(&normal_market, as_of, normal_pv, &controls)
        .expect("standalone Normal implied_vol");
    assert!(
        (solved_normal - 0.01).abs() < 1e-8,
        "solved_normal={solved_normal}"
    );
}
