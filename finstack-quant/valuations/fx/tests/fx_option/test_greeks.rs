//! FX option Greeks against offline analytical references and invariants.

use super::helpers::*;
use time::macros::date;

#[test]
fn test_delta_otm_call_approaches_zero() {
    // Arrange: Deep OTM call delta should approach 0
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.50; // Deep OTM (spot = 1.20)
    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Delta should be low
    assert!(
        greeks.delta < 200_000.0,
        "Deep OTM call delta should be low"
    );
    assert!(greeks.delta > 0.0, "Call delta should be positive");
}

#[test]
fn test_delta_gamma_and_vega_match_black_reference() {
    // QuantLib 1.43 BlackCalculator, EUR 1m, cash spot, 366 ACT/365F days.
    // Delta and gamma per unit of spot, USD vega per volatility point.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    let greeks = compute_greeks(&call, &market, as_of);
    assert_approx_eq(greeks.delta, 576_813.937_922_027_3, 1e-10, 1e-6, "Delta");
    assert_approx_eq(greeks.gamma, 2_144_065.220_957_715, 1e-10, 1e-6, "Gamma");
    assert_approx_eq(greeks.vega, 4_643.869_044_055_7, 1e-10, 1e-6, "Vega");
}

#[test]
fn test_gamma_maximized_atm() {
    // Arrange: Gamma is highest ATM
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let atm_call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let itm_call = build_call_option(as_of, expiry, 1.00, 1_000_000.0);
    let otm_call = build_call_option(as_of, expiry, 1.40, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let atm_greeks = compute_greeks(&atm_call, &market, as_of);
    let itm_greeks = compute_greeks(&itm_call, &market, as_of);
    let otm_greeks = compute_greeks(&otm_call, &market, as_of);

    assert!(
        itm_greeks.delta > 800_000.0,
        "Deep ITM call delta should exceed 800,000, got {}",
        itm_greeks.delta
    );
    assert!(atm_greeks.gamma > itm_greeks.gamma, "ATM gamma > ITM gamma");
    assert!(atm_greeks.gamma > otm_greeks.gamma, "ATM gamma > OTM gamma");
}

#[test]
fn test_atm_call_and_put_greeks() {
    // Check all six Greeks on the same at-the-money call and put.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let put = build_put_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let call_greeks = compute_greeks(&call, &market, as_of);
    let put_greeks = compute_greeks(&put, &market, as_of);

    assert!(
        call_greeks.delta.is_finite(),
        "ATM call delta must be finite"
    );
    in_range(call_greeks.delta, 300_000.0, 700_000.0, "ATM call delta");
    in_range(put_greeks.delta, -700_000.0, -300_000.0, "ATM put delta");
    assert!(call_greeks.gamma > 0.0, "Call gamma should be positive");
    // QuantLib 1.43 BlackCalculator, 366 ACT/365F days, USD per calendar day.
    assert!((call_greeks.theta - (-126.280_206_261_426_5)).abs() < 1e-10);
    assert!((put_greeks.theta - (-63.121_588_845_378_35)).abs() < 1e-10);
    assert!(
        call_greeks.rho > 0.0,
        "Call domestic rho should be positive"
    );
    assert!(
        call_greeks.foreign_rho < 0.0,
        "Call foreign rho should be negative"
    );
    assert!(call_greeks.vega > 0.0, "Call vega should be positive");
    assert!(put_greeks.vega > 0.0, "Put vega should be positive");

    // Call and put vega should be equal for same strike/expiry
    assert_approx_eq(
        call_greeks.vega,
        put_greeks.vega,
        1e-6,
        1e-6,
        "Call and put vega equal",
    );
}

#[test]
fn test_vega_higher_with_longer_expiry() {
    // Arrange: Longer dated options have higher vega
    let as_of = date!(2024 - 01 - 01);
    let expiry_3m = date!(2024 - 04 - 01);
    let expiry_1y = date!(2025 - 01 - 01);
    let call_3m = build_call_option(as_of, expiry_3m, 1.20, 1_000_000.0);
    let call_1y = build_call_option(as_of, expiry_1y, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let greeks_3m = compute_greeks(&call_3m, &market, as_of);
    let greeks_1y = compute_greeks(&call_1y, &market, as_of);

    // Assert: 1Y vega should be higher
    assert!(
        greeks_1y.vega > greeks_3m.vega,
        "Longer dated vega should be higher"
    );
}

#[test]
fn test_theta_day_basis_scales_analytic_theta() {
    // Offline QuantLib 1.43 BlackCalculator at 366 ACT/365F days, USD per
    // calendar or trading day. The absolute tolerance covers binary64 roundoff.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let calendar = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let mut trading = calendar.clone();
    trading.metric_pricing_overrides.theta_day_basis = Some(
        finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252,
    );
    let market = build_market_context(as_of, MarketParams::atm());

    let calendar_theta = compute_greeks(&calendar, &market, as_of).theta;
    let trading_theta = compute_greeks(&trading, &market, as_of).theta;

    assert!((calendar_theta - (-126.280_206_261_426_5)).abs() < 1e-10);
    assert!((trading_theta - (-182.905_854_307_224_87)).abs() < 1e-10);
}

#[test]
fn test_expired_call_greeks_static() {
    // Arrange: Expired ITM call
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.10;
    let spot = 1.20;
    let mut call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    call.delivery = finstack_quant_valuations_fx::fx_option::FxOptionDelivery::CashAtExpiry {
        position: finstack_quant_valuations_fx::fx_option::FxOptionPosition::Long,
        payment_date: None,
        observed_fixing: None,
        payment_status: Some(
            finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
        ),
    };
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Gamma, vega, theta should be zero; delta should be 1
    assert_approx_eq(
        greeks.delta,
        1_000_000.0,
        1e-6,
        1e-6,
        "Expired ITM call delta = notional",
    );
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn test_expired_put_greeks_static() {
    // Arrange: Expired ITM put
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.30;
    let spot = 1.20;
    let mut put = build_put_option(expiry, expiry, strike, 1_000_000.0);
    put.delivery = finstack_quant_valuations_fx::fx_option::FxOptionDelivery::CashAtExpiry {
        position: finstack_quant_valuations_fx::fx_option::FxOptionPosition::Long,
        payment_date: None,
        observed_fixing: None,
        payment_status: Some(
            finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
        ),
    };
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&put, &market, as_of);

    // Assert: Gamma, vega, theta should be zero; delta should be -1
    assert_approx_eq(
        greeks.delta,
        -1_000_000.0,
        1e-6,
        1e-6,
        "Expired ITM put delta = -notional",
    );
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn test_expired_otm_call_greeks_zero() {
    // Arrange: Expired OTM call
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.30;
    let spot = 1.20;
    let mut call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    call.delivery = finstack_quant_valuations_fx::fx_option::FxOptionDelivery::CashAtExpiry {
        position: finstack_quant_valuations_fx::fx_option::FxOptionPosition::Long,
        payment_date: None,
        observed_fixing: None,
        payment_status: Some(
            finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
        ),
    };
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: All greeks should be zero for expired OTM
    assert_eq!(greeks.delta, 0.0, "Expired OTM delta = 0");
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn exercised_exchange_retains_signed_delivery_risk_without_volatility() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fx::FxSpotBasis;
    use finstack_quant_valuations_fx::fx_option::{FxOptionDelivery, FxOptionPosition};

    let expiry = date!(2026 - 12 - 07);
    let delivery = date!(2026 - 12 - 09);
    let spot = 1.20;
    let strike = 1.10;
    // Offline two-currency cashflows at 4% USD / 2% EUR continuously compounded.
    // Signed receipts and deliveries, in order: USD PV, delta, USD rhos per bp, USD one-day theta
    // capped at delivery, EUR premium adjusted forward/spot, USD premium spot and forward delta.
    let dated = FxSpotBasis::ValueDate { date: delivery };
    let tomorrow = date!(2026 - 12 - 08);
    for (as_of, basis, receive, deliver) in [
        (
            expiry,
            FxSpotBasis::Cash,
            [
                100_109.569_827_149_91,
                999_890.416_963_563_8,
                0.602_607_633_166_644_6,
                -0.657_462_191_976_041_8,
                -54.780_110_296_807_834,
                916_566.215_549_933_6,
                916_465.775_440_938_7,
                999_890.416_963_563_8,
                1_000_000.0,
            ],
            [
                -100_109.569_827_149_91,
                -999_890.416_963_563_8,
                -0.602_607_633_166_644_6,
                0.657_462_191_976_041_8,
                54.780_110_296_807_834,
                -916_566.215_549_933_6,
                -916_465.775_440_938_7,
                -999_890.416_963_563_8,
                -1_000_000.0,
            ],
        ),
        (
            expiry,
            dated,
            [
                99_978.084_593_556_72,
                999_780.845_935_569_4,
                -0.054_782_512_106_058_48,
                0.0,
                10.957_102_799_526_183,
                916_666.666_666_666_7,
                916_666.666_666_666_7,
                1_000_000.0,
                1_000_000.0,
            ],
            [
                -99_978.084_593_556_72,
                -999_780.845_935_569_4,
                0.054_782_512_106_058_48,
                0.0,
                -10.957_102_799_526_183,
                -916_666.666_666_666_7,
                -916_666.666_666_666_7,
                -1_000_000.0,
                -1_000_000.0,
            ],
        ),
        (
            tomorrow,
            FxSpotBasis::Cash,
            [
                100_054.789_716_853_1,
                999_945.206_980_644_4,
                0.301_336_837_989_019_2,
                -0.328_749_109_144_321_4,
                -54.789_716_853_236_314,
                916_616.439_732_257_4,
                916_566.215_549_933_5,
                999_945.206_980_644_4,
                1_000_000.0,
            ],
            [
                -100_054.789_716_853_1,
                -999_945.206_980_644_4,
                -0.301_336_837_989_019_2,
                0.328_749_109_144_321_4,
                54.789_716_853_236_314,
                -916_616.439_732_257_4,
                -916_566.215_549_933_5,
                -999_945.206_980_644_4,
                -1_000_000.0,
            ],
        ),
        (
            tomorrow,
            dated,
            [
                99_989.041_696_356_25,
                999_890.416_963_563_8,
                -0.027_394_257_999_001_713,
                0.0,
                10.958_303_643_623_367,
                916_666.666_666_666_7,
                916_666.666_666_666_7,
                1_000_000.0,
                1_000_000.0,
            ],
            [
                -99_989.041_696_356_25,
                -999_890.416_963_563_8,
                0.027_394_257_999_001_713,
                0.0,
                -10.958_303_643_623_367,
                -916_666.666_666_666_7,
                -916_666.666_666_666_7,
                -1_000_000.0,
                -1_000_000.0,
            ],
        ),
        (
            delivery,
            FxSpotBasis::Cash,
            [
                100_000.0,
                1_000_000.0,
                0.0,
                0.0,
                0.0,
                916_666.666_666_666_7,
                916_666.666_666_666_7,
                1_000_000.0,
                1_000_000.0,
            ],
            [
                -100_000.0,
                -1_000_000.0,
                0.0,
                0.0,
                0.0,
                -916_666.666_666_666_7,
                -916_666.666_666_666_7,
                -1_000_000.0,
                -1_000_000.0,
            ],
        ),
        (
            delivery,
            dated,
            [
                100_000.0,
                1_000_000.0,
                0.0,
                0.0,
                0.0,
                916_666.666_666_666_7,
                916_666.666_666_666_7,
                1_000_000.0,
                1_000_000.0,
            ],
            [
                -100_000.0,
                -1_000_000.0,
                0.0,
                0.0,
                0.0,
                -916_666.666_666_666_7,
                -916_666.666_666_666_7,
                -1_000_000.0,
                -1_000_000.0,
            ],
        ),
    ] {
        let curves = MarketContext::new()
            .insert(build_flat_discount_curve(0.04, as_of, DOMESTIC_ID))
            .unwrap()
            .insert(build_flat_discount_curve(0.02, as_of, FOREIGN_ID))
            .unwrap()
            .insert_fx(create_fx_matrix(spot));
        let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
        let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
        use FxOptionPosition::{Long, Short};
        for (
            mut option,
            position,
            [
                pv,
                delta,
                rho,
                foreign_rho,
                theta,
                eur_forward,
                eur_spot,
                usd_spot,
                forward_delta,
            ],
        ) in [
            (call.clone(), Long, receive),
            (put.clone(), Short, receive),
            (call, Short, deliver),
            (put, Long, deliver),
        ] {
            option.delivery = FxOptionDelivery::Physical {
                date: delivery,
                position,
                exercised: Some(true),
                payment_status: Some(
                    finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
                ),
            };
            option.spot_basis = basis;
            let g = compute_greeks(&option, &curves, as_of);
            assert_approx_eq(
                option.value(&curves, as_of).unwrap().amount(),
                pv,
                1e-10,
                1e-6,
                "exchange PV",
            );
            assert_approx_eq(g.delta, delta, 1e-10, 1e-5, "active quote delta");
            assert_approx_eq(g.rho, rho, 1e-7, 1e-7, "domestic rho");
            assert_approx_eq(g.foreign_rho, foreign_rho, 1e-7, 1e-7, "foreign rho");
            assert_approx_eq(g.theta, theta, 1e-7, 1e-7, "theta to delivery");
            assert_eq!((g.gamma, g.vega), (0.0, 0.0));
            for (premium, forward, spot_hedge) in [
                (BASE, eur_forward, eur_spot),
                (QUOTE, forward_delta, usd_spot),
            ] {
                option.delta_convention.premium_currency = premium;
                let result = option
                    .price_with_metrics(
                        &curves,
                        as_of,
                        &[
                            MetricId::DeltaForward,
                            MetricId::DeltaPremiumAdjustedSpot,
                            MetricId::DeltaPremiumAdjustedForward,
                        ],
                        Default::default(),
                    )
                    .unwrap();
                assert_eq!(result.metric(MetricId::DeltaForward), Some(forward_delta));
                assert_approx_eq(
                    result
                        .metric(MetricId::DeltaPremiumAdjustedForward)
                        .unwrap(),
                    forward,
                    1e-10,
                    1e-6,
                    "forward hedge",
                );
                assert_approx_eq(
                    result.metric(MetricId::DeltaPremiumAdjustedSpot).unwrap(),
                    spot_hedge,
                    1e-10,
                    1e-6,
                    "spot hedge",
                );
            }
        }
    }
}

#[test]
fn a_live_option_with_zero_thirty_360_time_does_not_publish_expiry_greeks() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    // January 30 and 31 coincide on this clock but are different civil
    // dates. The live analytic bundle requires positive expiry time.
    let as_of = date!(2025 - 01 - 30);
    let mut call = build_call_option(as_of, date!(2025 - 01 - 31), 1.20, 1_000_000.0);
    call.day_count = DayCount::Thirty360;
    let market = build_market_context(as_of, MarketParams::atm());
    let error = call
        .price_with_metrics(&market, as_of, &[MetricId::Rho], Default::default())
        .expect_err("zero model time cannot produce a live Greek");
    assert!(error.to_string().contains("time"), "{error}");
}
