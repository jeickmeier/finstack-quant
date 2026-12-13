use super::*;
use crate::monte_carlo::payoff::asian::AveragingMethod;
use crate::types::{OptionMarketParams, OptionType};
use crate::volatility::heston::HestonParams;
use finstack_quant_core::types::{BarrierType, PayoutTiming};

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
    let greeks = bs_greeks(&market, 365.0).unwrap().unwrap();
    assert!((price / 5.427_313_463_753_996e-16 - 1.0).abs() < 1e-13);
    assert!((greeks.get_delta() - 0.999_999_971_395_696_6).abs() < 1e-14);
    assert_eq!(bs_price_many(&market, None, None).unwrap(), [price]);
    assert_eq!(
        bs_greeks_many(&market, None, None, 365.0).unwrap(),
        [Some(greeks)]
    );
    let model = OptionModel::BlackScholes {
        spot: market.spot,
        strike: market.strike,
        rate: market.rate,
        div_yield: 0.0,
        expiry: 1.0,
        is_call: true,
        theta_days_per_year: None,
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
    for (vol, expiry) in [(2.0, 1.0), (1.0, 4.0)] {
        let g = black76_greeks(1e308, 1e308, vol, expiry, OptionType::Call)
            .unwrap()
            .unwrap();
        let shifted = black_shifted_greeks(1e308, 1e308, vol, expiry, 0.0, OptionType::Call)
            .unwrap()
            .unwrap();
        // d1 = 1 and gamma = phi(1) / (2F).
        assert!((g.get_gamma() * 1e308 - 0.120_985_362_259_571_68).abs() < 1e-13);
        assert!((g.get_vega() / (1e308 * 0.241_970_724_519_143_37) - expiry.sqrt()).abs() < 1e-12);
        assert!((g.get_gamma() / shifted.get_gamma() - 1.0).abs() < 1e-12);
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
    // Exact input reference 4.887684583857812329..., just above the quoted premium.
    let price = black76_price(100.0, 108.0, 0.2, 1.0, OptionType::Call).unwrap();
    assert!((implied_vol(&model, price, &controls).unwrap() - 0.2).abs() < 1e-12);
    assert!(implied_vol(&model, price + 1e-11, &controls).is_err());

    // The ITM premium rounds to F at the upper endpoint but its time
    // value is far below the required F - (F - 1) = 1.
    let forward = 2.0_f64.powi(54);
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
fn normalized_time_value_resolves_nearly_coincident_gaussian_tails() {
    // Independently evaluated with 130-digit decimal arithmetic by integrating
    // the Gaussian power series from zero to each exercise threshold.
    for (distance, sd, expected) in [
        (0.04, 0.2, 0.060_039_976_325_067_58),
        (0.8, 0.1, 5.054_948_501_302_132e-18),
        (3e-8, 1e-8, 3.821_543_113_154_093_5e-12),
        (1e-16, 2e-17, 1.069_233_106_766_565_6e-24),
    ] {
        let actual = black_log_time_value(distance, sd).unwrap().exp();
        assert!(
            (actual / expected - 1.0).abs() < 2e-13,
            "{actual} vs {expected}"
        );
    }
}

#[test]
fn tiny_atm_premiums_match_the_first_order_vega_limit() {
    for option_type in [OptionType::Call, OptionType::Put] {
        for volatility in [1e-9, 1e-18] {
            let market = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.0,
                dividend_yield: 0.0,
                time_to_expiry: 1.0,
                volatility,
                option_type,
            };
            // The first omitted relative term in the ATM premium is σ²T/24.
            let expected = 100.0 * volatility / (2.0 * std::f64::consts::PI).sqrt();
            let variance = volatility * volatility;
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
                quanto_option_price(&market, 0.0, 0.1, 0.0).unwrap(),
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
            assert!((two_fixings / (expected * 0.625_f64.sqrt()) - 1.0).abs() < 2e-14);
        }
    }
}

#[test]
fn deterministic_extrema_preserve_small_nonzero_drift() {
    let drift = 2.0_f64.powi(-56);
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
        let expected = 100.0 * drift;
        for actual in [
            lookback_option_price(&market, 100.0, "fixed").unwrap(),
            lookback_option_price(&market, 100.0, "floating").unwrap(),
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
    let spot = 2.0_f64.powi(80);
    let params = BarrierParams::new(
        spot,
        2.0 * spot,
        2.0 * spot,
        1.0,
        std::f64::consts::LN_2,
        0.0,
        0.0,
    );
    let actual = barrier_price(&params, BarrierType::UpAndOut, OptionType::Put);
    // 90-digit evaluation of 2^80 (2 exp(-f64(ln 2)) - 1).
    let expected = 28_035_555.701_538_32;
    assert!((actual / expected - 1.0).abs() < 1e-14);
    let market = OptionMarketParams {
        spot,
        strike: params.strike,
        rate: params.rate,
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
    let spot = 2.0_f64.powi(1000);
    let market = OptionMarketParams {
        spot,
        strike: spot,
        rate: 1.0,
        dividend_yield: 0.0,
        volatility: 0.0,
        time_to_expiry: 32.0,
        option_type: OptionType::Call,
    };
    let expected = spot * -(-32.0_f64).exp_m1();
    for style in ["fixed", "floating"] {
        let actual = lookback_option_price(&market, spot, style).unwrap();
        assert!((actual / expected - 1.0).abs() < 1e-14);
    }
    let params = BarrierParams::new(100.0, 100.0, 101.0, 1.0, -1000.0, -1001.0, 0.0);
    assert_eq!(
        barrier_price(&params, BarrierType::UpAndOut, OptionType::Call),
        0.0
    );
    assert_eq!(
        barrier_rebate(&params, 1.0, BarrierType::UpAndIn, PayoutTiming::AtExpiry),
        0.0
    );
}

#[test]
fn deterministic_touch_and_rebates_respect_the_mathematical_path() {
    // 100 exp(exact_f64(0.05)) = 105.12710963760240426..., strictly between
    // these adjacent floats. Rounding the exponential first gives the upper one.
    let upper = 105.127_109_637_602_42_f64;
    for (barrier, hit) in [(upper, false), (upper.next_down(), true)] {
        let params = BarrierParams::new(100.0, 100.0, barrier, 1.0, 0.05, 0.0, 0.0);
        let vanilla = 100.0 * -(-0.05_f64).exp_m1();
        let price = barrier_price(&params, BarrierType::UpAndOut, OptionType::Call);
        assert!((price - if hit { 0.0 } else { vanilla }).abs() < 1e-13);
        assert_eq!(
            barrier_touch_probability(100.0, barrier, 1.0, 0.05, 0.0, 0.0, true),
            if hit { 1.0 } else { 0.0 }
        );
        for timing in [PayoutTiming::AtHit, PayoutTiming::AtExpiry] {
            let rebate = barrier_rebate(&params, 1.0, BarrierType::UpAndOut, timing);
            assert!((rebate - if hit { (-0.05_f64).exp() } else { 0.0 }).abs() < 1e-14);
        }
    }
    // The represented ln(2) is slightly below the exact logarithm. A
    // falling path therefore remains above half the initial spot.
    let ln2 = std::f64::consts::LN_2;
    for (drift, hit) in [(ln2, false), (ln2.next_up(), true)] {
        let params = BarrierParams::new(2.0, 2.0, 1.0, 1.0, 0.0, drift, 0.0);
        assert_eq!(
            barrier_touch_probability(2.0, 1.0, 1.0, 0.0, drift, 0.0, false),
            if hit { 1.0 } else { 0.0 }
        );
        let put = barrier_price(&params, BarrierType::DownAndOut, OptionType::Put);
        assert_eq!(put, if hit { 0.0 } else { 1.0 });
    }
}

#[test]
fn shifted_displacement_keeps_the_original_spread() {
    let k = 0.01_f64;
    for (f, k, side) in [
        (k.next_up(), k, OptionType::Call),
        (k, k.next_up(), OptionType::Put),
    ] {
        assert_eq!(f + 0.03, k + 0.03);
        for (vol, t) in [(0.0, 1.0), (0.2, 0.0), (1e-18, 1.0)] {
            let premium = black_shifted_price(f, k, vol, t, 0.03, side).unwrap();
            assert_eq!(premium, (f - k).abs());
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
    let sigma = 2.0_f64.powi(-24);
    // Independent quadrature of P(max(log(S_t/S_0)) > x) * S_0 exp(x)
    // and its minimum counterpart on x/σ in [0,12], 10,000 Simpson panels.
    for (carry, maximum, minimum) in [
        (sigma, 8.491_636_955_830_916e-6, 2.531_172_123_021_024_4e-6),
        (-sigma, 2.531_172_149_787_092_3e-6, 8.491_636_272_054_247e-6),
        (0.0, 4.755_762_670_660_124e-6, 4.755_762_493_024_44e-6),
    ] {
        let drift = 100.0 * carry.exp_m1();
        for (actual, expected) in [
            (
                fixed_strike_lookback_call(100.0, 100.0, 1.0, 0.0, -carry, sigma, 100.0),
                maximum,
            ),
            (
                fixed_strike_lookback_put(100.0, 100.0, 1.0, 0.0, -carry, sigma, 100.0),
                minimum,
            ),
            (
                floating_strike_lookback_put(100.0, 1.0, 0.0, -carry, sigma, 100.0),
                maximum - drift,
            ),
            (
                floating_strike_lookback_call(100.0, 1.0, 0.0, -carry, sigma, 100.0),
                minimum + drift,
            ),
        ] {
            assert!(
                (actual / expected - 1.0).abs() < 1e-8,
                "{actual} vs {expected}"
            );
        }
    }
}
