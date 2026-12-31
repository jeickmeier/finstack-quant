use super::*;
use crate::monte_carlo::payoff::asian::AveragingMethod;
use crate::types::{OptionMarketParams, OptionType};
use crate::volatility::heston::HestonParams;
use finstack_quant_core::types::{BarrierDirection, BarrierType};

#[test]
fn small_deviation_resolves_forward_cancellation_in_prices_greeks_and_bounds() {
    // 70-digit log and Gaussian series using the exact binary64 rate.
    // In double precision ln(S/K) + r rounds to zero, but d1 is 5.42731...
    let market = OptionMarketParams {
        spot: 100.0,
        strike: 110.0,
        rate: 0.095_310_179_804_324_87,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        volatility: 1e-18,
        option_type: OptionType::Call,
    };
    let price = bs_price(&market).unwrap();
    let greeks = bs_greeks(&market).unwrap().unwrap();
    assert!((price / 5.427_313_463_753_996e-16 - 1.0).abs() < 1e-13);
    assert!((greeks.get_delta() - 0.999_999_971_395_696_6).abs() < 1e-14);
    assert_eq!(bs_price_many(&market, None, None).unwrap(), [price]);
    assert_eq!(bs_greeks_many(&market, None, None).unwrap(), [Some(greeks)]);
    let model = OptionModel::BlackScholes {
        spot: market.spot,
        strike: market.strike,
        rate: market.rate,
        div_yield: 0.0,
        expiry: 1.0,
        is_call: true,
    };
    let controls = IvControls::new(5.0, 1e-12, 180, 1e-10, 1e-8).unwrap();
    assert!(implied_vol(&model, 0.0, &controls).is_err());
}

#[test]
fn deterministic_discount_retains_the_complete_spot_and_strike_legs() {
    for (spot, strike, rate, dividend_yield, option_type) in [
        (1e308, 1e-20, 0.0, 750.0, OptionType::Call),
        (1e-20, 1e308, 750.0, 0.0, OptionType::Put),
    ] {
        let market = OptionMarketParams {
            spot,
            strike,
            rate,
            dividend_yield,
            option_type,
            time_to_expiry: 1.0,
            volatility: 0.0,
        };
        // exp(-750) alone vanishes, but 1e308 exp(-750) - 1e-20 does not.
        let price = bs_price(&market).unwrap();
        assert!((price / 1.891_684_963_475_006_5e-18 - 1.0).abs() < 1e-13);
        assert_eq!(bs_price_many(&market, None, None).unwrap(), [price]);
    }
}

#[test]
fn black_forward_greeks_scale_before_rounding_the_denominator() {
    for (vol, expiry, vega) in [
        (2.0, 1.0, 2.419_707_245_191_433_6e307),
        (1.0, 4.0, 4.839_414_490_382_867e307),
    ] {
        let g = black76_greeks(1e308, 1e308, vol, expiry, OptionType::Call)
            .unwrap()
            .unwrap();
        let shifted = black_shifted_greeks(1e308, 1e308, vol, expiry, 0.0, OptionType::Call)
            .unwrap()
            .unwrap();
        // 100-digit Gaussian density at d1 = 1 in raw forward units.
        for greeks in [g, shifted] {
            assert!((greeks.get_gamma() - 1.209_853_622_595_72e-309).abs() < 1e-321);
            assert!((greeks.get_vega() / vega - 1.0).abs() < 5e-13);
        }
    }
}

#[test]
fn black_inverse_includes_the_repriced_upper_endpoint() {
    let model = OptionModel::Black76 {
        forward: 100.0,
        strike: 108.0,
        expiry: 1.0,
        is_call: true,
    };
    let controls = IvControls::new(0.2, 1e-12, 180, 1e-10, 1e-8).unwrap();
    // The binary64 volatility input gives 4.887684583857812329... by
    // high-precision Gaussian integration. The QuantLib quote is one ULP
    // below the rounded endpoint. Both belong to the requested bracket.
    let price = black76_price(100.0, 108.0, 0.2, 1.0, OptionType::Call).unwrap();
    assert!((price - 4.887_684_583_857_812).abs() < 1e-13);
    for quote in [4.887_684_583_857_811, 4.887_684_583_857_812] {
        let vol = implied_vol(&model, quote, &controls).unwrap();
        assert!(vol <= 0.2 && (vol - 0.2).abs() < 1e-12);
    }
    // Even a one-ULP excess falls outside the bracket, regardless of
    // the looser premium tolerance for the final repricing.
    assert!(implied_vol(&model, 4.887_684_583_857_813, &controls).is_err());
    assert!(implied_vol(&model, 4.887_684_583_867_812, &controls).is_err());

    // The ITM premium rounds to F at the upper endpoint but its time
    // value is far below the required F - (F - 1) = 1.
    let forward = 18_014_398_509_481_984.0;
    let model = OptionModel::Bachelier {
        forward,
        strike: 1.0,
        expiry: 1.0,
        is_call: true,
    };
    let controls = IvControls::new(1.5e15, 0.01, 120, 2.0, 0.0).unwrap();
    assert!(implied_vol(&model, forward, &controls).is_err());
}

#[test]
fn black_inverse_brackets_quotes_around_the_upper_endpoint_premium() {
    // In-the-money Black-76 call, F = 100, K = 80, T = 1, bracket top 0.5.
    // All four inputs are exact in binary64. 80-digit decimal arithmetic with
    // the Maclaurin series of the normal distribution gives the call premium
    // at volatility 0.5 as 29.4629657976505727022... and its vega as
    // 31.3064387... QuantLib 1.43 blackFormula agrees to 3e-15.
    let model = OptionModel::Black76 {
        forward: 100.0,
        strike: 80.0,
        expiry: 1.0,
        is_call: true,
    };
    // A zero relative allowance leaves the 1e-10 absolute premium gate alone.
    let controls = IvControls::new(0.5, 1e-12, 180, 1e-10, 0.0).unwrap();

    // Quote 1e-6 below the endpoint premium. The same decimal pricer inverts
    // the exact binary64 quote to 0.49999996805768903466..., which is 3.19e-8
    // inside the bracket. The accepted volatility reprices the quote within
    // 1e-10, so it lies within 1e-10 / 31.3 = 3.2e-12 of that root. The
    // bound below allows three times that distance.
    let vol = implied_vol(&model, 29.462_964_797_650_573, &controls).unwrap();
    assert!(vol <= 0.5, "{vol}");
    assert!((vol - 0.499_999_968_057_689_03).abs() < 1e-11, "{vol}");

    // Quote 1e-6 above the endpoint premium, still far below the cap F = 100.
    // No volatility in the bracket reaches it.
    assert!(implied_vol(&model, 29.462_966_797_650_573, &controls).is_err());
}

#[test]
fn normalized_time_value_resolves_nearly_coincident_gaussian_tails() {
    // Independently evaluated with 130-digit decimal arithmetic by integrating
    // the Gaussian power series from zero to each exercise threshold.
    for (distance, sd, expected) in [
        (0.04, 0.2, -2.812744666536281),
        (0.8, 0.1, -39.826164009147426),
        (3e-08, 1e-08, -26.29036681855539),
        (1e-16, 2e-17, -55.19510056299982),
    ] {
        let actual = black_log_time_value(distance, sd).unwrap();
        assert!((actual - expected).abs() < 2e-13, "{actual} vs {expected}");
    }
}

#[test]
fn tiny_atm_premiums_match_the_first_order_vega_limit() {
    for option_type in [OptionType::Call, OptionType::Put] {
        // 100-digit Gaussian integration at the stated variance. For the
        // arithmetic average, moment-match fixings at 0.5 and 1 offline.
        for (volatility, variance, expected, average) in [
            (
                1e-9,
                1e-18,
                3.989_422_804_014_327e-8,
                3.153_915_652_525_2e-8,
            ),
            (
                1e-18,
                1e-36,
                3.989_422_804_014_327e-17,
                3.153_915_652_525_2e-17,
            ),
        ] {
            let market = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.0,
                dividend_yield: 0.0,
                time_to_expiry: 1.0,
                volatility,
                option_type,
            };
            let heston = HestonParams::new(variance, 1.0, variance, 0.0, 0.0).unwrap();
            let batch = bs_price_many(&market, Some(&[100.0, 100.0]), None).unwrap();
            let asian = |averaging, times: &[f64]| {
                asian_option_price(&AsianPriceParams {
                    strike: market.strike,
                    option_type,
                    averaging,
                    volatility,
                    payment_time: market.time_to_expiry,
                    payment_df: 1.0,
                    observed_fixings: vec![],
                    projected_fixings: times
                        .iter()
                        .map(|&time| AsianProjection {
                            time,
                            forward: market.spot,
                        })
                        .collect(),
                })
                .unwrap()
            };
            for actual in [
                bs_price(&market).unwrap(),
                batch[0],
                batch[1],
                black76_price(100.0, 100.0, volatility, 1.0, option_type).unwrap(),
                quanto_option_price(&QuantoPriceParams {
                    spot: 100.,
                    strike: 100.,
                    time: 1.,
                    foreign_log_carry: 0.,
                    payment_df: 1.,
                    volatility,
                    fx_volatility: 0.1,
                    correlation: 0.,
                    option_type,
                })
                .unwrap(),
                heston_price(&market.contract(), &heston).unwrap(),
                asian(AveragingMethod::Arithmetic, &[1.0]),
                asian(AveragingMethod::Geometric, &[1.0]),
            ] {
                assert!(
                    (actual / expected - 1.0).abs() < 2e-14,
                    "{actual} vs {expected}"
                );
            }

            // Covariance of the Brownian average (W(1/2)+W(1))/2 is 5/8.
            let two_fixings = asian(AveragingMethod::Arithmetic, &[0.5, 1.0]);
            assert!((two_fixings / average - 1.0).abs() < 2e-14);
        }
    }
}

#[test]
fn deterministic_extrema_preserve_small_nonzero_drift() {
    let drift = 1.387_778_780_781_445_7e-17;
    for (side, rate) in [(OptionType::Call, drift), (OptionType::Put, -drift)] {
        let market = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate,
            dividend_yield: 0.0,
            volatility: 0.0,
            time_to_expiry: 1.0,
            option_type: side,
        };
        // The first omitted relative term, |r| / 2, is below half an ulp.
        let expected = 1.387_778_780_781_445_7e-15;
        for actual in [
            lookback_option_price(&LookbackPriceParams {
                spot: 100.,
                strike: Some(100.),
                time: 1.,
                carry: rate,
                discount: 1.,
                volatility: 0.,
                extremum: 100.,
                option_type: side,
            })
            .unwrap(),
            lookback_option_price(&LookbackPriceParams {
                spot: 100.,
                strike: None,
                time: 1.,
                carry: rate,
                discount: 1.,
                volatility: 0.,
                extremum: 100.,
                option_type: side,
            })
            .unwrap(),
            barrier_option_price(&market, 120.0, "up", "out").unwrap(),
        ] {
            assert!((actual / expected - 1.0).abs() < 1e-14);
        }
    }
}

#[test]
fn deterministic_strike_comparison_agrees_with_the_barrier() {
    // Rounded ln(2) is strictly below ln(2). The path misses the upper
    // barrier and leaves a positive put, even though both rounded legs tie.
    let spot = 1.208_925_819_614_629_2e24;
    let params = BarrierParams::new(
        spot,
        2.417_851_639_229_258_3e24,
        1.0,
        std::f64::consts::LN_2,
        0.0,
        0.0,
    )
    .unwrap();
    let actual = barrier_price(
        &params,
        2.417_851_639_229_258_3e24,
        BarrierType::UpAndOut,
        OptionType::Put,
    )
    .unwrap();
    // 90-digit evaluation of 2^80 (2 exp(-f64(ln 2)) - 1).
    let expected = 28_035_555.701_538_32;
    assert!((actual / expected - 1.0).abs() < 1e-14);
    let market = OptionMarketParams {
        spot,
        strike: 2.417_851_639_229_258_3e24,
        rate: std::f64::consts::LN_2,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        volatility: 0.0,
        option_type: OptionType::Put,
    };
    let cfg = crate::fourier::cos::CosConfig::new(32, 10.0, 1e-7).unwrap();
    let cos = crate::fourier::cos::bs_cos_price(&market, &cfg).unwrap();
    assert!((cos - expected).abs() <= 1e-7);
}

#[test]
fn deterministic_extrema_discount_before_restore() {
    let spot = 1.071_508_607_186_267_3e301;
    let expected = 1.0715086071862538e+301;
    for strike in [Some(spot), None] {
        let actual = lookback_option_price(&LookbackPriceParams {
            spot,
            strike,
            time: 32.,
            carry: 1.,
            discount: 1.2664165549094176e-14,
            volatility: 0.,
            extremum: spot,
            option_type: OptionType::Call,
        })
        .unwrap();
        assert!((actual / expected - 1.0).abs() < 1e-14);
    }
    let params = BarrierParams::new(100.0, 101.0, 1.0, -1000.0, -1001.0, 0.0).unwrap();
    assert_eq!(
        barrier_price(&params, 100., BarrierType::UpAndOut, OptionType::Call).unwrap(),
        0.0
    );
    assert_eq!(
        barrier_cash(
            &params,
            BarrierDirection::Up,
            BarrierCash::NoHitAtExpiry,
            1.
        )
        .unwrap(),
        0.0
    );
}

#[test]
fn deterministic_touch_and_rebates_respect_the_mathematical_path() {
    // 100 exp(exact_f64(0.05)) = 105.12710963760240426..., strictly between
    // these adjacent floats. Rounding the exponential first gives the upper one.
    // Offline deterministic first-passage and expiry payoffs coincide
    // to displayed precision at the lower barrier.
    for (barrier, premium, probability, rebate_ref) in [
        (105.127_109_637_602_42, 4.877_057_549_928_599, 0.0, 0.0),
        (105.127_109_637_602_4, 0.0, 1.0, 0.951_229_424_500_714),
    ] {
        let params = BarrierParams::new(100.0, barrier, 1.0, 0.05, 0.0, 0.0).unwrap();
        let price = barrier_price(&params, 100., BarrierType::UpAndOut, OptionType::Call).unwrap();
        assert!((price - premium).abs() < 1e-13);
        assert_eq!(
            barrier_touch_probability(&params, BarrierDirection::Up).unwrap(),
            probability
        );
        for timing in [BarrierCash::HitAtHit, BarrierCash::HitAtExpiry] {
            let rebate = barrier_cash(&params, BarrierDirection::Up, timing, 1.).unwrap();
            assert!((rebate - rebate_ref).abs() < 1e-14);
        }
    }
    // The represented ln(2) is slightly below the exact logarithm. A
    // falling path therefore remains above half the initial spot.
    for (drift, probability, expected) in [
        (std::f64::consts::LN_2, 0.0, 1.0),
        (std::f64::consts::LN_2.next_up(), 1.0, 0.0),
    ] {
        let params = BarrierParams::new(2.0, 1.0, 1.0, 0.0, drift, 0.0).unwrap();
        assert_eq!(
            barrier_touch_probability(&params, BarrierDirection::Down).unwrap(),
            probability
        );
        let put = barrier_price(&params, 2., BarrierType::DownAndOut, OptionType::Put).unwrap();
        assert_eq!(put, expected);
    }
}

#[test]
fn shifted_displacement_keeps_the_original_spread() {
    let k = 0.01_f64;
    for (f, k, side) in [
        (k.next_up(), k, OptionType::Call),
        (k, k.next_up(), OptionType::Put),
    ] {
        for (vol, t) in [(0.0, 1.0), (0.2, 0.0), (1e-18, 1.0)] {
            let premium = black_shifted_price(f, k, vol, t, 0.03, side).unwrap();
            assert_eq!(premium, 1.734_723_475_976_807e-18);
            if vol == 0.0 || t == 0.0 {
                assert!(
                    black_shifted_greeks(f, k, vol, t, 0.03, side)
                        .unwrap()
                        .is_none()
                );
            }
        }
    }
}

#[test]
fn lookbacks_resolve_comparable_carry_and_total_volatility() {
    let sigma = 5.960_464_477_539_063e-8;
    // Independent quadrature of extrema tail probabilities over 12
    // standard deviations, with floating-strike claims evaluated offline.
    for (carry, maximum, minimum, floating_put, floating_call) in [
        (
            5.960464477539063e-08,
            8.491636955830916e-06,
            2.5311721230210244e-06,
            2.5311723006561654e-06,
            8.491636778195776e-06,
        ),
        (
            -5.960464477539063e-08,
            2.5311721497870923e-06,
            8.491636272054247e-06,
            8.491636449690475e-06,
            2.531171972150865e-06,
        ),
        (
            -0.0,
            4.755762670660124e-06,
            4.75576249302444e-06,
            4.755762670660124e-06,
            4.75576249302444e-06,
        ),
    ] {
        for (actual, expected) in [
            (
                lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: Some(100.0),
                    time: 1.0,
                    carry,
                    discount: 1.,
                    volatility: sigma,
                    extremum: 100.0,
                    option_type: OptionType::Call,
                })
                .unwrap(),
                maximum,
            ),
            (
                lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: Some(100.0),
                    time: 1.0,
                    carry,
                    discount: 1.,
                    volatility: sigma,
                    extremum: 100.0,
                    option_type: OptionType::Put,
                })
                .unwrap(),
                minimum,
            ),
            (
                lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: None,
                    time: 1.0,
                    carry,
                    discount: 1.,
                    volatility: sigma,
                    extremum: 100.0,
                    option_type: OptionType::Put,
                })
                .unwrap(),
                floating_put,
            ),
            (
                lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: None,
                    time: 1.0,
                    carry,
                    discount: 1.,
                    volatility: sigma,
                    extremum: 100.0,
                    option_type: OptionType::Call,
                })
                .unwrap(),
                floating_call,
            ),
        ] {
            assert!(
                (actual / expected - 1.0).abs() < 1e-8,
                "{actual} vs {expected}"
            );
        }
    }
}

#[test]
fn positive_premiums_cannot_be_returned_as_zero() {
    // At more than 50 standard deviations the Gaussian right tail is
    // below the binary64 subnormal range. Each regular premium is positive.
    let market = OptionMarketParams {
        spot: 1.0,
        strike: 2.0,
        rate: 0.0,
        dividend_yield: 0.0,
        volatility: 0.01,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    };
    assert!(bs_price(&market).is_err());
    assert!(black76_price(1.0, 2.0, 0.01, 1.0, OptionType::Call).is_err());
    assert!(black_shifted_price(0.0, 1.0, 0.01, 1.0, 1.0, OptionType::Call).is_err());
    assert!(bachelier_price(1.0, 2.0, 0.01, 1.0, OptionType::Call).is_err());
    assert!(d1_d2_black76(1.0, 2.0, 0.2, 0.0).is_err());
    assert!(d1_d2_black76(1.0, 2.0, f64::NAN, 1.0).is_err());
}

#[test]
fn displaced_black_retains_the_original_payoff_and_small_deviation() {
    // MODELS-ANALYTIC-02 independent series. F+s and K+s round to 2^54.
    let shift = 18_014_398_509_481_984.0;
    assert_eq!(
        black_shifted_price(1.0, 0.0, 0.0, 1.0, shift, OptionType::Call).unwrap(),
        1.0
    );
    let p = black_shifted_price(
        1.0,
        0.0,
        5.551_115_123_125_783e-17,
        1.0,
        shift,
        OptionType::Call,
    )
    .unwrap();
    assert!((p - 1.083_315_47).abs() < 5e-9);
}
