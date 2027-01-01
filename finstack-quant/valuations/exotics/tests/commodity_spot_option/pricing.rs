//! Pricing tests for commodity options.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;

#[test]
fn test_black76_futures_based_pricing() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0);
    // Use PriceCurve with flat forward price of 100
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let option = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    let pv = option.value(&market, as_of).expect("should price");
    // Black-76, F = K = 100, one year at 20% vol and 3% continuously compounded.
    assert_eq!(
        option.forward_price(&market, as_of).expect("forward"),
        100.0
    );
    let expected = 7.730_149_359_277_918;

    // Allow small tolerance for day count/interpolation differences
    assert!(
        (pv.amount() - expected).abs() < 0.01,
        "PV mismatch: {} vs expected {}",
        pv.amount(),
        expected
    );
}

#[test]
fn test_flat_forward_spot_american_close_to_european() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.02, 1.0);
    // Use PriceCurve with flat forward price of 100
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[90.0, 100.0, 110.0], 0.25, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let build = |style| {
        CommoditySpotOption::builder()
            .id(InstrumentId::new("CL-CALL-BASE"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(style)
            .expiry(expiry)
            .spot_id("CL-SPOT".into())
            .quantity(1.0)
            .multiplier(1.0)
            .settlement(SettlementType::Cash)
            .forward_curve_id(CurveId::new("CL-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("should build")
    };

    let european = build(ExerciseStyle::European);
    let american = build(ExerciseStyle::American);

    let pv_eur = european.value(&market, as_of).expect("price european");
    let pv_amer = american.value(&market, as_of).expect("price american");

    // At this near-ATM flat-forward point, the observed-spot tree is close to Black.
    // Allow wider tolerance for tree vs closed-form numerical differences
    assert!(
        (pv_amer.amount() - pv_eur.amount()).abs() < 0.1,
        "American={} vs European={}",
        pv_amer.amount(),
        pv_eur.amount()
    );
}

#[test]
fn test_spot_bermudan_prices_between_european_and_american() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.02, 1.0);
    let price_curve = flat_price_curve("CL-FWD", as_of, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[90.0, 100.0, 110.0], 0.25, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let build = |style| {
        CommoditySpotOption::builder()
            .id(InstrumentId::new("CL-CALL-BERM"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(style)
            .exercise_dates_opt(Some(vec![
                date(2025, 4, 1),
                date(2025, 7, 1),
                date(2025, 10, 1),
                expiry,
            ]))
            .expiry(expiry)
            .spot_id("CL-SPOT".into())
            .quantity(1.0)
            .multiplier(1.0)
            .settlement(SettlementType::Cash)
            .forward_curve_id(CurveId::new("CL-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("should build")
    };

    let european = build(ExerciseStyle::European);
    let bermudan = build(ExerciseStyle::Bermudan);
    let american = build(ExerciseStyle::American);

    let pv_eur = european.value(&market, as_of).expect("price european");
    let pv_berm = bermudan.value(&market, as_of).expect("price bermudan");
    let pv_amer = american.value(&market, as_of).expect("price american");

    assert!(
        pv_berm.amount() + 1e-6 >= pv_eur.amount(),
        "Bermudan should not price below European: bermudan={}, european={}",
        pv_berm.amount(),
        pv_eur.amount()
    );
    assert!(
        pv_berm.amount() <= pv_amer.amount() + 1e-6,
        "Bermudan should not price above American: bermudan={}, american={}",
        pv_berm.amount(),
        pv_amer.amount()
    );
}

/// QuantLib 1.44.1 `FdBlackScholesVanillaEngine` (3200 time by 6400 space
/// steps): spot 95, 5% rate, 2% convenience yield, 30% volatility, exercise
/// after 91, 182 and 273 of 364 days. The quarter points need an even grid.
#[test]
fn bermudan_put_prices_on_an_even_event_grid() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 1);
    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            MarketScalar::unitless(95.0).expect("valid scalar"),
        )
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.05, 1.0))
        .expect("insert market curve")
        .insert(flat_price_curve(
            "CL-FWD",
            as_of,
            97.885135041379,
            DayCount::Act365F,
        ))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "CL-VOL",
            &[0.5, 1.0],
            &[80.0, 100.0, 120.0],
            0.30,
            None,
        ));
    let option = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-PUT-BERM"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(100.0)
        .option_type(OptionType::Put)
        .exercise_style(ExerciseStyle::Bermudan)
        .exercise_dates_opt(Some(vec![
            date(2025, 4, 3),
            date(2025, 7, 3),
            date(2025, 10, 2),
            expiry,
        ]))
        .expiry(expiry)
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");
    let pv = option.value(&market, as_of).expect("Bermudan put").amount();
    assert!((pv - 12.582_696).abs() < 0.003, "{pv}");
}

#[test]
fn test_spot_based_american_put_above_european() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.05, 1.0);
    // Price curve shows forward at 90 * exp(0.02 * 1) ≈ 91.8 (contango)
    let price_curve = flat_price_curve("CL-FWD", as_of, 91.8, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.30, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "CL-SPOT",
            MarketScalar::unitless(90.0).expect("valid scalar"),
        );

    let build = |style| {
        CommoditySpotOption::builder()
            .id(InstrumentId::new("CL-PUT-BASE"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(100.0)
            .option_type(OptionType::Put)
            .exercise_style(style)
            .expiry(expiry)
            .spot_id("CL-SPOT".into())
            .quantity(1.0)
            .multiplier(1.0)
            .settlement(SettlementType::Cash)
            .forward_curve_id(CurveId::new("CL-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .spot_id_opt(Some("CL-SPOT".into()))
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("should build")
    };

    let european = build(ExerciseStyle::European);
    let american = build(ExerciseStyle::American);

    let pv_eur = european.value(&market, as_of).expect("price european");
    let pv_amer = american.value(&market, as_of).expect("price american");

    assert!(pv_amer.amount() + 1e-6 >= pv_eur.amount());
}

#[test]
fn test_post_expiry_returns_zero() {
    let expiry = date(2025, 6, 15);
    let as_of_after_expiry = date(2025, 6, 16); // 1 day after expiry

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of_after_expiry, 0.03, 1.0);
    let price_curve = flat_price_curve("CL-FWD", as_of_after_expiry, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // ITM call option (forward 100 > strike 90)
    let itm_call = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-EXPIRED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(90.0) // ITM: forward 100 > strike 90
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .exercise(
            finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOptionExercise {
                date: expiry,
                spot: 100.0,
                settlement_date: expiry,
                exercised: true,
            },
        )
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    // After expiry, NPV should be 0 (option is fully settled)
    let pv = itm_call
        .value(&market, as_of_after_expiry)
        .expect("should price");
    assert_eq!(
        pv.amount(),
        0.0,
        "Post-expiry option NPV should be 0, got {}",
        pv.amount()
    );

    // ITM put option
    let itm_put = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-PUT-EXPIRED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(110.0) // ITM: strike 110 > forward 100
        .option_type(OptionType::Put)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .exercise(
            finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOptionExercise {
                date: expiry,
                spot: 100.0,
                settlement_date: expiry,
                exercised: true,
            },
        )
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    let pv_put = itm_put
        .value(&market, as_of_after_expiry)
        .expect("should price");
    assert_eq!(
        pv_put.amount(),
        0.0,
        "Post-expiry put NPV should be 0, got {}",
        pv_put.amount()
    );
}

#[test]
fn test_at_expiry_returns_intrinsic() {
    let expiry = date(2025, 6, 15);
    let as_of_at_expiry = expiry; // Exactly at expiry

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of_at_expiry, 0.03, 1.0);
    let price_curve = flat_price_curve("CL-FWD", as_of_at_expiry, 100.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface("CL-VOL", &[1.0], &[80.0, 100.0, 120.0], 0.20, None);

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // ITM call: forward 100 > strike 90, intrinsic = 10
    let itm_call = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-AT-EXPIRY"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(90.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    let pv = itm_call
        .value(&market, as_of_at_expiry)
        .expect("should price");
    // Forward = 100, Strike = 90, intrinsic = max(100 - 90, 0) = 10
    assert!(
        (pv.amount() - 10.0).abs() < 0.01,
        "At-expiry ITM call should have intrinsic value ~10, got {}",
        pv.amount()
    );

    // OTM call: forward 100 < strike 110, intrinsic = 0
    let otm_call = CommoditySpotOption::builder()
        .id(InstrumentId::new("CL-CALL-OTM-AT-EXPIRY"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(110.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .spot_id("CL-SPOT".into())
        .quantity(1.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("CL-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");

    let pv_otm = otm_call
        .value(&market, as_of_at_expiry)
        .expect("should price");
    assert!(
        pv_otm.amount().abs() < 0.01,
        "At-expiry OTM call should have intrinsic value ~0, got {}",
        pv_otm.amount()
    );
}

/// European put-call parity: C - P = DF × (F - K)
///
/// This is a fundamental no-arbitrage relationship for Black-76 options.
/// Verifies that the pricing implementation produces consistent call and put values.
#[test]
fn test_put_call_parity_european() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 7, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.05, 1.0);
    let price_curve = flat_price_curve("CL-FWD", as_of, 80.0, DayCount::Act365F);
    let vol_surface = flat_vol_surface(
        "CL-VOL",
        &[0.25, 0.5, 1.0],
        &[60.0, 70.0, 80.0, 90.0, 100.0],
        0.30,
        None,
    );

    let market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    // Offline Black-76 unit USD premiums, 181/365 years at 30% vol, F=80.
    // Half of the one-cent parity allowance per leg bounds the joint error.
    for (strike, call_ref, put_ref) in [
        (65.0, 15.907232419200314, 1.2745773377144665),
        (75.0, 9.091952258955269, 4.214400565126654),
        (80.0, 6.56506500287808, 6.56506500287808),
        (85.0, 4.607184287262844, 9.484735981091458),
        (95.0, 2.1019237213742983, 16.734578802860142),
    ] {
        let build = |opt_type| {
            CommoditySpotOption::builder()
                .id(InstrumentId::new("PCP-TEST"))
                .underlying(CommodityUnderlyingParams::new(
                    "Energy",
                    "CL",
                    "BBL",
                    Currency::USD,
                ))
                .strike(strike)
                .option_type(opt_type)
                .exercise_style(ExerciseStyle::European)
                .expiry(expiry)
                .spot_id("CL-SPOT".into())
                .quantity(1.0)
                .multiplier(1.0)
                .settlement(SettlementType::Cash)
                .forward_curve_id(CurveId::new("CL-FWD"))
                .discount_curve_id(CurveId::new("USD-OIS"))
                .vol_surface_id(CurveId::new("CL-VOL"))
                .day_count(DayCount::Act365F)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .position(finstack_quant_valuations_core::instruments::Position::Long)
                .build()
                .expect("should build")
        };

        let call = build(OptionType::Call);
        let put = build(OptionType::Put);

        let call_pv = call
            .value(&market, as_of)
            .expect("call should price")
            .amount();
        let put_pv = put
            .value(&market, as_of)
            .expect("put should price")
            .amount();

        assert_eq!(call.forward_price(&market, as_of).expect("forward"), 80.0);
        assert!(
            (call_pv - call_ref).abs() < 0.005,
            "K={strike}: call={call_pv}"
        );
        assert!((put_pv - put_ref).abs() < 0.005, "K={strike}: put={put_pv}");
    }
}

/// Test that vol surface skew is correctly picked up by the pricing model.
///
/// With a skewed vol surface (lower vol at high strikes), ITM calls with
/// high strikes should be priced with lower vol than ATM calls.
#[test]
fn test_non_flat_vol_surface_skew() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 7, 1);

    // Create a skewed vol surface (commodity-style: higher vol at lower strikes)
    let strikes = [60.0, 70.0, 80.0, 90.0, 100.0];
    let expiries = [0.25, 0.5, 1.0];
    // Skew: 35% at K=60, 30% at K=70, 25% at K=80 (ATM), 22% at K=90, 20% at K=100
    let skew_row = [0.35, 0.30, 0.25, 0.22, 0.20];

    let skewed_surface = VolSurface::builder("CL-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes)
        .row(&skew_row)
        .row(&skew_row)
        .row(&skew_row)
        .build()
        .expect("skewed vol surface");

    let flat_surface = flat_vol_surface("CL-VOL", &expiries, &strikes, 0.25, None);

    let skewed_market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
        .expect("insert market curve")
        .insert(flat_price_curve("CL-FWD", as_of, 80.0, DayCount::Act365F))
        .expect("insert market curve")
        .insert_surface(skewed_surface);

    let flat_market = MarketContext::new()
        .insert_price(
            "CL-SPOT",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                .expect("valid scalar"),
        )
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
        .expect("insert market curve")
        .insert(flat_price_curve("CL-FWD", as_of, 80.0, DayCount::Act365F))
        .expect("insert market curve")
        .insert_surface(flat_surface);

    // Build ATM call (strike = 80, same vol in both surfaces)
    let build_option = |strike, opt_type| {
        CommoditySpotOption::builder()
            .id(InstrumentId::new("SKEW-TEST"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(strike)
            .option_type(opt_type)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .spot_id("CL-SPOT".into())
            .quantity(1.0)
            .multiplier(1.0)
            .settlement(SettlementType::Cash)
            .forward_curve_id(CurveId::new("CL-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("should build")
    };

    // ATM call at K=80: both surfaces have 25% vol, so prices should match
    let atm_call = build_option(80.0, OptionType::Call);
    let atm_flat = atm_call
        .value(&flat_market, as_of)
        .expect("flat price")
        .amount();
    let atm_skew = atm_call
        .value(&skewed_market, as_of)
        .expect("skew price")
        .amount();
    assert!(
        (atm_flat - atm_skew).abs() < 0.01,
        "ATM prices should match: flat={}, skew={}",
        atm_flat,
        atm_skew
    );

    // Low-strike put (K=60): skewed surface has 35% vs flat 25%, should be more expensive
    let low_put = build_option(60.0, OptionType::Put);
    let low_flat = low_put
        .value(&flat_market, as_of)
        .expect("flat price")
        .amount();
    let low_skew = low_put
        .value(&skewed_market, as_of)
        .expect("skew price")
        .amount();
    assert!(
        low_skew > low_flat,
        "Low-strike put should be more expensive with skew (35% vs 25%): skew={}, flat={}",
        low_skew,
        low_flat
    );

    // High-strike call (K=100): skewed surface has 20% vs flat 25%, should be cheaper
    let high_call = build_option(100.0, OptionType::Call);
    let high_flat = high_call
        .value(&flat_market, as_of)
        .expect("flat price")
        .amount();
    let high_skew = high_call
        .value(&skewed_market, as_of)
        .expect("skew price")
        .amount();
    assert!(
        high_skew < high_flat,
        "High-strike call should be cheaper with skew (20% vs 25%): skew={}, flat={}",
        high_skew,
        high_flat
    );

    // Verify put-call parity still holds with skew
    let call_100 = build_option(100.0, OptionType::Call);
    let put_100 = build_option(100.0, OptionType::Put);
    let call_pv = call_100
        .value(&skewed_market, as_of)
        .expect("call")
        .amount();
    let put_pv = put_100.value(&skewed_market, as_of).expect("put").amount();

    // Same split tolerance, skew's K=100 quote of 20% and 3% discount rate.
    assert_eq!(
        call_100
            .forward_price(&skewed_market, as_of)
            .expect("forward"),
        80.0
    );
    assert!((call_pv - 0.298_698_412_142_372_9).abs() < 0.005);
    assert!((put_pv - 20.003_366_397_084_065).abs() < 0.005);
}
