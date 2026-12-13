//! MODELS-ANALYTIC-04. Independent prices for discrete, equally weighted Asians.

use finstack_quant_core::math::integration::gauss_legendre_integrate_composite;
use finstack_quant_models::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::{Arithmetic, Geometric};
use finstack_quant_models::types::OptionType::{Call, Put};
use std::f64::consts::{SQRT_2, TAU};

fn fixing(time: f64, forward: f64) -> AsianProjection {
    AsianProjection { time, forward }
}

fn two_fixings() -> AsianPriceParams {
    AsianPriceParams {
        strike: 105.0,
        option_type: Call,
        averaging: Arithmetic,
        volatility: 0.2,
        payment_time: 1.25,
        payment_df: 0.96,
        observed_fixings: vec![],
        projected_fixings: vec![
            fixing(0.25, 100.0 * 0.0075_f64.exp()),
            fixing(1.0, 100.0 * 0.03_f64.exp()),
        ],
    }
}

fn check_price(params: &AsianPriceParams, expected: f64) {
    let actual = asian_option_price(params).unwrap();
    assert!(
        (actual / expected - 1.0).abs() < 1e-11,
        "{actual:e} vs {expected:e}"
    );
}

#[test]
fn irregular_forwards_match_independent_joint_normal_references() {
    // 150-digit Gaussian series. Arithmetic uses the raw double moment sum.
    // Geometric uses the joint normal law of the two log prices.
    let mut params = two_fixings();
    for (method, call, put) in [
        (Arithmetic, 3.919_744_577_626_791, 6.896_573_566_520_353),
        (Geometric, 3.722_314_860_302_978, 7.071_460_657_193_956),
    ] {
        params.averaging = method;
        params.option_type = Call;
        check_price(&params, call);
        params.option_type = Put;
        check_price(&params, put);
    }
}

#[test]
fn arithmetic_fit_is_distinct_from_the_true_two_fixing_payoff() {
    // Condition on the first Brownian increment. The second price then has
    // a lognormal law over the remaining 0.75 years. Integrate that payoff
    // against the first shock without using the production moment matcher.
    let integrand = |z: f64| {
        let first = 100.0 * (0.0075 + 0.1 * z - 0.005).exp();
        let forward = first * 0.0225_f64.exp();
        let strike = 210.0 - first;
        let payoff = if strike <= 0.0 {
            forward - strike
        } else {
            let sd = 0.2 * 0.75_f64.sqrt();
            let d1 = (forward / strike).ln() / sd + sd / 2.0;
            let cdf = |d: f64| 0.5 * libm::erfc(-d / SQRT_2);
            forward * cdf(d1) - strike * cdf(d1 - sd)
        };
        Ok(0.96 * 0.5 * payoff * (-0.5 * z * z).exp() / TAU.sqrt())
    };
    let actual = gauss_legendre_integrate_composite(integrand, -12.0, 12.0, 16, 24).unwrap();
    // Independent midpoint integration at 512 and 4096 intervals.
    assert!((actual - 3.918_979_520_387_045).abs() < 1e-12);
    let fitted = asian_option_price(&two_fixings()).unwrap();
    assert!((fitted - actual - 0.000_765_057_239_746).abs() < 1e-11);
}

#[test]
fn historical_levels_move_support_and_preserve_signed_arithmetic_payoffs() {
    let mut params = AsianPriceParams {
        strike: 90.0,
        payment_df: 1.0,
        observed_fixings: vec![200.0],
        projected_fixings: vec![fixing(1.0, 100.0)],
        ..two_fixings()
    };
    for (strike, expected) in [(90.0, 60.0), (100.0, 50.0)] {
        params.strike = strike;
        params.option_type = Call;
        check_price(&params, expected);
        params.option_type = Put;
        assert_eq!(asian_option_price(&params).unwrap(), 0.0);
    }
    params.strike = 90.0;
    params.observed_fixings[0] = -200.0;
    params.volatility = 0.0;
    check_price(&params, 140.0);
    params.averaging = Geometric;
    assert!(asian_option_price(&params).is_err());
}

#[test]
fn tied_projected_slots_share_one_shock_and_keep_each_weight() {
    // (-15 + 80X + 100X)/3 - 55 = 60(X - 1) for a unit-mean lognormal X.
    let mut params = AsianPriceParams {
        strike: 55.0,
        payment_df: 1.03,
        observed_fixings: vec![-15.0],
        projected_fixings: vec![fixing(1.0, 80.0), fixing(1.0, 100.0)],
        ..two_fixings()
    };
    let atm = libm::erf(0.1 / SQRT_2);
    for side in [Call, Put] {
        params.option_type = side;
        check_price(&params, 1.03 * 60.0 * atm);
    }
    // sqrt(81X * 121X) = 99X.
    params.averaging = Geometric;
    params.strike = 99.0;
    params.observed_fixings.clear();
    params.projected_fixings = vec![fixing(1.0, 81.0), fixing(1.0, 121.0)];
    check_price(&params, 1.03 * 99.0 * atm);
}

#[test]
fn observed_geometric_slot_halves_the_remaining_log_deviation() {
    // sqrt(100 * 100 exp(0.2 Z - 0.02)) = 100 exp(0.1 Z - 0.01).
    // At strike 100 the two Gaussian coordinates are 0 and -0.1.
    let params = AsianPriceParams {
        averaging: Geometric,
        strike: 100.0,
        observed_fixings: vec![100.0],
        projected_fixings: vec![fixing(1.0, 100.0)],
        ..two_fixings()
    };
    check_price(
        &params,
        0.96 * 50.0 * ((-0.005_f64).exp() - libm::erfc(0.1 / SQRT_2)),
    );
}

#[test]
fn payment_discount_is_independent_of_fixing_dates_and_carry() {
    let mut params = AsianPriceParams {
        strike: 110.0,
        payment_df: 0.81,
        volatility: 0.0,
        projected_fixings: vec![fixing(0.5, 100.0), fixing(1.0, 100.0 / 0.81)],
        ..two_fixings()
    };
    check_price(&params, 1.40);
    params.payment_time = 2.0;
    check_price(&params, 1.40);
    params.payment_df = 0.405;
    check_price(&params, 0.70);
}

#[test]
fn arithmetic_tail_is_not_floored_at_the_geometric_price() {
    let mut params = AsianPriceParams {
        strike: 10.0,
        payment_df: 1.0,
        payment_time: 2.0,
        volatility: 0.5,
        projected_fixings: vec![fixing(1.0, (-2.0_f64).exp()), fixing(2.0, (-4.0_f64).exp())],
        ..two_fixings()
    };
    // Independent Gaussian series in the wing. The fitted law can miss
    // the lower bound that holds for an actual sum of positive levels.
    check_price(&params, 9.671_485_465_813_299e-24);
    params.averaging = Geometric;
    check_price(&params, 2.700_970_473_200_803_5e-23);
}

#[test]
fn discounted_average_survives_extreme_intermediate_scales() {
    let mut params = AsianPriceParams {
        strike: 1.0,
        volatility: 2.0_f64.powi(-550),
        payment_df: 1.0,
        projected_fixings: vec![fixing(0.5, 1.0), fixing(1.0, 1.0)],
        ..two_fixings()
    };
    for method in [Arithmetic, Geometric] {
        params.averaging = method;
        // Var((W(0.5)+W(1))/2) = 5/8. The variance of the log average underflows.
        check_price(&params, params.volatility * (0.625 / TAU).sqrt());
    }
    let level = 2.0_f64.powi(600);
    params.strike = level;
    params.projected_fixings = vec![fixing(1.0, level)];
    params.payment_df = 0.5;
    params.volatility = 0.2;
    for method in [Geometric, Arithmetic] {
        params.averaging = method;
        check_price(&params, 0.5 * level * libm::erf(0.1 / SQRT_2));
    }
    params.strike = f64::MAX;
    params.averaging = Arithmetic;
    params.observed_fixings = vec![-f64::MAX];
    params.projected_fixings.clear();
    params.payment_df = 0.25;
    params.option_type = Put;
    check_price(&params, 0.5 * f64::MAX);
}

#[test]
fn deterministic_pricing_still_validates_the_complete_schedule() {
    let mut params = two_fixings();
    params.volatility = 0.0;
    for rows in [
        vec![],
        vec![fixing(0.0, 100.0)],
        vec![fixing(1.25_f64.next_up(), 100.0)],
        vec![fixing(1.0, 100.0), fixing(0.5, 120.0)],
        vec![fixing(1.0, 0.0)],
        vec![fixing(1.0, f64::INFINITY)],
    ] {
        params.projected_fixings = rows;
        assert!(asian_option_price(&params).is_err());
    }
    params.projected_fixings.clear();
    params.observed_fixings = vec![25.0, 100.0];
    params.payment_time = 0.0;
    params.payment_df = 1.0;
    params.averaging = Geometric;
    params.strike = 40.0;
    check_price(&params, 10.0);
    params.payment_df = 0.0;
    assert!(asian_option_price(&params).is_err());
}

#[test]
fn a_rounded_mean_cannot_turn_an_itm_spread_into_an_atm_premium() {
    // The two forwards average exactly half a representable spacing above 1.
    // Their mean rounds to the strike, despite the nonzero payoff.
    let p = AsianPriceParams {
        strike: 1.0,
        payment_df: 1.0,
        volatility: 1e-30,
        projected_fixings: vec![fixing(1.0, 1.0_f64.next_up()), fixing(1.0, 1.0)],
        ..two_fixings()
    };
    check_price(&p, f64::EPSILON / 2.0);
    let p = AsianPriceParams {
        projected_fixings: vec![fixing(1.0, 1.0_f64.next_down()), fixing(1.0, 1.0)],
        option_type: Put,
        ..p
    };
    check_price(&p, f64::EPSILON / 4.0);
}

#[test]
fn extreme_fixing_times_do_not_erase_the_geometric_innovation() {
    // Half the log-average is realized. The remaining Brownian time divided
    // by four lies below binary64, but the total log deviation fits.
    let t = f64::from_bits(1);
    let p = AsianPriceParams {
        strike: 1.0,
        payment_df: 1.0,
        volatility: 1.0,
        averaging: Geometric,
        observed_fixings: vec![1.0],
        projected_fixings: vec![fixing(t, 1.0)],
        ..two_fixings()
    };
    check_price(&p, 0.5 * t.sqrt() / TAU.sqrt());
}

#[test]
fn deterministic_geometric_products_retain_exact_ties_and_adjacent_spreads() {
    let mut p = AsianPriceParams {
        strike: 96.0,
        payment_df: 1.0,
        averaging: Geometric,
        observed_fixings: vec![64.0, 144.0],
        projected_fixings: vec![],
        ..two_fixings()
    };
    for side in [Put, Call] {
        p.option_type = side;
        assert_eq!(asian_option_price(&p).unwrap(), 0.0);
    }
    // sqrt(2^120 (1 + 2^-52)) - 2^60 = 128 to binary64 precision.
    p.strike = 2.0_f64.powi(60);
    p.observed_fixings = vec![1.0, 2.0_f64.powi(120).next_up()];
    check_price(&p, 128.0);
}

#[test]
fn one_fixing_handles_unrepresentable_variance_at_both_extremes() {
    let mut p = AsianPriceParams {
        strike: 110.0,
        payment_df: 1.0,
        volatility: 1e200,
        projected_fixings: vec![fixing(1.0, 100.0)],
        ..two_fixings()
    };
    for method in [Geometric, Arithmetic] {
        p.averaging = method;
        p.option_type = Call;
        check_price(&p, 100.0);
        p.option_type = Put;
        check_price(&p, 110.0);
    }
    p.strike = 2.0_f64.powi(600);
    p.volatility = 2.0_f64.powi(-700);
    p.projected_fixings = vec![fixing(2.0_f64.powi(-900), p.strike)];
    for method in [Arithmetic, Geometric] {
        p.averaging = method;
        check_price(&p, 2.0_f64.powi(-550) / TAU.sqrt());
    }
}
