//! Unit forward premiums, inverse acceptance and strict result restoration.
use finstack_quant_models::closed_form::{
    BsGreeks, ForwardGreeks, IvControls, OptionCalculation, OptionCalculationResult, OptionModel,
    OptionSolve, black_shifted_greeks, implied_vol, option_calculation,
};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::{VolatilityConvention as Law, convert_atm_volatility};

fn controls() -> IvControls {
    IvControls::new(50.0, 1e-14, 200, 0.0, 1e-9).unwrap()
}

#[test]
fn positive_normal_time_value_survives_level_and_tail_changes() {
    for (forward, strike, price, expected) in [
        // Independent φ(z) − z erfc(z/√2)/2 premiums around the tail transition.
        (0.0, 3.99, 7.468_752_424_444_152e-6, 1.0),
        (0.0, 4.0, 7.145_258_432_405_535e-6, 1.0),
        (0.0, 4.01, 6.835_149_135_881_824e-6, 1.0),
        (100.0, 108.0, 7.550_262_411_946_499e-17, 1.0),
        (0.0, 0.0, 1.0, 2.506_628_274_631_000_2_f64),
        (1e16, 1e16, 1.0, 2.506_628_274_631_000_2_f64),
    ] {
        let model = OptionModel::Bachelier {
            forward,
            strike,
            expiry: 1.0,
            is_call: true,
        };
        let direct = implied_vol(&model, price, &controls()).unwrap();
        let result = option_calculation(&OptionCalculation {
            model,
            solve: OptionSolve::ImpliedVol {
                price,
                controls: controls(),
            },
        })
        .unwrap();
        assert_eq!(result.get_price().to_bits(), price.to_bits());
        assert_eq!(result.get_vol().to_bits(), direct.to_bits());
        assert!((direct - expected).abs() < 1e-9);
    }
}

#[test]
fn strict_bounds_and_explicit_volatility_budget() {
    let black = |strike, expiry| OptionModel::Black76 {
        forward: 1.0,
        strike,
        expiry,
        is_call: true,
    };
    assert!(implied_vol(&black(1e-20, 1.0), 1.0, &controls()).is_err());
    assert!(implied_vol(&black(0.5, 1.0), 0.5_f64.next_down(), &controls()).is_err());
    assert!(implied_vol(&black(1.0, 0.0), 0.0, &controls()).is_err());
    assert_eq!(
        implied_vol(&black(0.5, 1.0), 0.5, &controls())
            .unwrap()
            .to_bits(),
        0.0_f64.to_bits()
    );
    let limited = IvControls::new(0.01, 1e-10, 20, 0.0, 1e-8).unwrap();
    assert!(implied_vol(&black(1.0, 1.0), 0.1, &limited).is_err());
    let loose = IvControls::new(1.0, 1.0, 2, 0.0, 1e-12).unwrap();
    assert!(implied_vol(&black(0.5, 1.0), 0.5_f64.next_up(), &loose).is_err());
    assert!(IvControls::new(1.0, 1e-6, 10, 0.0, 0.0).is_err());
    assert!(IvControls::new(1.0, 1e-6, 0, 1e-6, 0.0).is_err());
    let mut wire = serde_json::to_value(controls()).unwrap();
    wire["vol_tol"] = serde_json::json!(0.0);
    assert!(serde_json::from_value::<IvControls>(wire).is_err());
}

#[test]
fn shifted_coordinates_keep_their_original_strike_distance() {
    let f = 0.010_000_000_000_000_002;
    let g = |vol| black_shifted_greeks(f, 0.01, vol, 1.0, 0.03, OptionType::Call);
    assert!(g(0.0).unwrap().is_none());
    let model = OptionModel::ShiftedBlack {
        forward: -0.01,
        strike: -0.009,
        shift: 0.03,
        expiry: 1.0,
        is_call: true,
    };
    let result = option_calculation(&OptionCalculation {
        model,
        solve: OptionSolve::Price { vol: 0.25 },
    })
    .unwrap();
    assert!(result.get_greeks().is_some());
    assert!((implied_vol(&model, result.get_price(), &controls()).unwrap() - 0.25).abs() < 1e-10);
}

#[test]
fn restored_results_reject_invalid_nested_greeks_and_premiums() {
    for wire in [
        r#"{"price":-1,"vol":0,"greeks":null}"#,
        r#"{"price":0,"vol":-1,"greeks":null}"#,
        r#"{"price":1,"vol":0,"greeks":{"kind":"forward","delta":0.5,"gamma":1,"vega":2}}"#,
        r#"{"price":1,"vol":0.2,"greeks":{"kind":"forward","delta":0.5,"gamma":-1,"vega":2}}"#,
        r#"{"price":1,"vol":0.2,"greeks":{"kind":"black_scholes","delta":0.5,"gamma":1,"vega":2,"theta":0,"rho_r":-1,"rho_q":1}}"#,
    ] {
        assert!(
            serde_json::from_str::<OptionCalculationResult>(wire).is_err(),
            "{wire}"
        );
    }
    assert!(serde_json::from_str::<ForwardGreeks>(r#"{"delta":0,"gamma":1,"vega":2}"#).is_err());
    assert!(
        serde_json::from_str::<BsGreeks>(
            r#"{"delta":0.5,"gamma":-1,"vega":2,"theta":0,"rho_r":1,"rho_q":-1}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<OptionCalculationResult>(r#"{"price":1,"vol":0.2,"greeks":null}"#)
            .is_ok()
    );
}

#[test]
fn atm_conversion_validates_before_identity_and_preserves_tiny_shift_differences() {
    let a = Law::ShiftedLognormal { shift: 1e-13 };
    let b = Law::ShiftedLognormal { shift: 2e-13 };
    let convert =
        |vol, source, target, t| convert_atm_volatility(vol, source, target, 0.0, t, 1e-24, 1e-10);
    assert_eq!(
        convert(0.0, a, b, 1.0).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert!((convert(0.2, a, b, 1.0).unwrap() - 0.099_875_078_222_395_25).abs() < 1e-13);
    for t in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(convert(0.2, a, a, t).is_err());
    }
    assert!(convert(0.0, Law::Lognormal, b, 1.0).is_err());
    assert!(convert_atm_volatility(0.2, a, a, 0.0, 1.0, 1.0, 0.0).is_err());
}

#[test]
fn implied_vol_distinguishes_tiny_prices_and_the_open_black_cap() {
    let model = OptionModel::Black76 {
        forward: 1.0,
        strike: 1.0,
        expiry: 1.0,
        is_call: true,
    };
    let limits = IvControls::new(20.0, 1e-44, 300, 0.0, 1e-9).unwrap();
    let near_cap = implied_vol(&model, 1.0_f64.next_down(), &limits).unwrap();
    assert!((near_cap - 16.584_722_151_627_19).abs() < 1e-9);
    let tiny = implied_vol(&model, 2.0_f64.powi(-100), &limits).unwrap();
    assert!((tiny / 1.977_381_049_777_994e-30 - 1.0).abs() < 1e-10);
    let amount = 2.0_f64.powi(54);
    let normal = OptionModel::Bachelier {
        forward: amount,
        strike: 1.0,
        expiry: 1.0,
        is_call: true,
    };
    let limits = IvControls::new(amount, 1e-2, 300, 0.0, 1e-9).unwrap();
    assert!(implied_vol(&normal, amount, &limits).unwrap() > 0.0);
}

#[test]
fn atm_conversion_preserves_the_smallest_premium_component() {
    let shifted = |shift| Law::ShiftedLognormal { shift };
    let convert = |vol, from, to, t| convert_atm_volatility(vol, from, to, 1.0, t, 1e-12, 1e-9);
    let result = convert(20.0, Law::Lognormal, shifted(1e-20), 1.0).unwrap();
    assert!((result - 18.671_767).abs() < 1e-6);
    assert!(convert(20.0, Law::Lognormal, shifted(-1e-20), 1.0).is_err());
    let tiny = convert(1e-300, Law::Normal, Law::Lognormal, 1e-200).unwrap();
    assert!((tiny / 1e-300 - 1.0).abs() < 1e-12);
    let boundary = 2.506_628_274_631_000_2_f64;
    assert!(convert(boundary, Law::Normal, Law::Lognormal, 1.0).is_ok());
    assert!(convert(boundary.next_up(), Law::Normal, Law::Lognormal, 1.0).is_err());
}

#[test]
fn checked_forward_range_applies_to_the_requested_output() {
    use finstack_quant_models::closed_form::{
        bachelier_greeks, bachelier_price, black_shifted_price,
    };
    let vol = 2.0_f64.powi(1023);
    let price = bachelier_price(0.0, 0.0, vol, 4.0, OptionType::Call).unwrap();
    let greeks = bachelier_greeks(0.0, 0.0, vol, 4.0, OptionType::Call)
        .unwrap()
        .unwrap();
    assert!((price / 7.171_757_986_8e307 - 1.0).abs() < 1e-10);
    assert!((greeks.get_gamma() / 2.219_190_097_9e-309 - 1.0).abs() < 1e-10);
    assert!(bachelier_price(-f64::MAX, f64::MAX, vol, 4.0, OptionType::Call).unwrap() > 0.0);
    assert!(black_shifted_price(f64::MAX, 1.0, 0.0, 1.0, 1.0, OptionType::Call).is_err());
}

#[test]
fn spot_prices_and_greeks_scale_before_rounding_extreme_tails() {
    use finstack_quant_models::closed_form::{
        bs_greeks, bs_greeks_many, bs_price, bs_price_many, d1_d2,
    };
    use finstack_quant_models::types::OptionMarketParams;
    let mut market = OptionMarketParams {
        spot: 1e200,
        strike: 1e200,
        rate: -8.02,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    };
    // Independent 60-digit Gaussian tail expansion, retaining the input binary64 rates.
    let price = bs_price(&market).unwrap();
    assert!((price / 1.816_602_858_956_838_5e-152 - 1.0).abs() < 1e-12);
    assert_eq!(bs_price_many(&market, None, None).unwrap(), vec![price]);

    market.spot = 10.0;
    market.strike = 10.0;
    market.volatility = 78.0;
    market.rate = -60.0;
    market.dividend_yield = -60.0;
    let g = bs_greeks(&market).unwrap().unwrap();
    assert!((g.get_rho_r() / 6.113_301_584_639_954e-306 - 1.0).abs() < 1e-12);
    assert_eq!(bs_greeks_many(&market, None, None).unwrap(), vec![Some(g)]);

    // d1 = 0.1 and raw domestic rho is 1.840688650891884e308, beyond binary64.
    market.spot = 1e308;
    market.strike = 1e308;
    market.volatility = 0.1;
    market.time_to_expiry = 4.0;
    market.rate = 0.0;
    market.dividend_yield = 0.0;
    assert!(bs_greeks(&market).is_err());
    for (s, sigma, t) in [
        (0.0, 0.2, 1.0),
        (1.0, 0.0, 1.0),
        (1.0, 0.2, -1.0),
        (1.0, f64::NAN, 1.0),
    ] {
        assert!(d1_d2(s, 1.0, 0.0, sigma, t, 0.0).is_err());
    }
}

#[test]
fn both_gaussian_legs_survive_at_the_discounted_price_scale() {
    use finstack_quant_models::closed_form::{
        QuantoPriceParams, black76_price, bs_price, bs_price_many, quanto_option_price,
    };
    use finstack_quant_models::types::OptionMarketParams;
    // 60-digit normal tail expansion at 36 and 40. Only the second
    // probability rounds to zero, yet its scaled leg offsets 90% of the first.
    let expected = 4.177_124_093_437_676e-85;
    // Discounted Black legs tabulated independently at the same scale.
    for (side, rate, yield_rate, foreign_log_carry, payment_df, first, second) in [
        (
            OptionType::Call,
            -152.0,
            0.0,
            -152.0,
            1.0298198277160991e66,
            1e200,
            1.0298198277160991e+266,
        ),
        (
            OptionType::Put,
            0.0,
            -152.0,
            152.,
            1.,
            1.0298198277160991e+266,
            1e200,
        ),
    ] {
        let market = OptionMarketParams {
            spot: 1e200,
            strike: 1e200,
            rate,
            dividend_yield: yield_rate,
            volatility: 4.0,
            time_to_expiry: 1.0,
            option_type: side,
        };
        for premium in [
            bs_price(&market).unwrap(),
            bs_price_many(&market, None, None).unwrap()[0],
            quanto_option_price(&QuantoPriceParams {
                spot: 1e200,
                strike: 1e200,
                foreign_log_carry,
                payment_df,
                time: 1.,
                volatility: 4.,
                fx_volatility: 0.2,
                correlation: 0.,
                option_type: side,
            })
            .unwrap(),
            black76_price(first, second, 4.0, 1.0, side).unwrap(),
        ] {
            assert!(
                (premium / expected - 1.0).abs() < 1e-12,
                "{side:?} {premium:e}"
            );
        }
    }
}

#[test]
fn black_price_at_saturated_tails_retains_the_bounded_premium() {
    use finstack_quant_models::closed_form::black76_price;
    // With this deviation, both missing tail contributions are much
    // smaller than one ULP even though the total variance overflows.
    for (side, upper) in [(OptionType::Call, 100.0), (OptionType::Put, 90.0)] {
        let price = black76_price(100.0, 90.0, 1e200, 1.0, side).unwrap();
        assert_eq!(price, upper);
    }
}
