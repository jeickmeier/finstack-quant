//! Pathwise numéraire tests for Bermudan swaptions.
//!
//! Combines two distinct layers:
//! 1. Independent closed-form analytical accuracy checks (displaced Black-76
//!    freezing for LMM Europeans and Jamshidian decomposition for Hull-White
//!    Europeans, free of RNG or step discretization).
//! 2. Segregated deterministic regression pins for Philox seed-7 LSMC paths
//!    (checked at 1 ppm against `swaption_numeraire.py`).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::process::lmm::LmmParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use time::macros::date;

use super::lmm_bermudan::{LmmBermudanSwap, price_bermudan_lmm};
use crate::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionPricer, BermudanSwaptionPricerConfig,
};

fn lmm_params() -> LmmParams {
    LmmParams {
        num_forwards: 4,
        num_factors: 2,
        tenors: vec![0.0, 1.0, 2.0, 3.0, 4.0],
        accrual_factors: vec![1.0, 1.0, 1.0, 1.0],
        displacements: vec![0.005; 4],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.12, 0.04, 0.0],
            [0.11, 0.05, 0.0],
            [0.10, 0.06, 0.0],
            [0.09, 0.07, 0.0],
        ]],
        initial_forwards: vec![0.03, 0.032, 0.034, 0.036],
    }
}

// Four-year discount factor on the flat continuously compounded 3% curve.
const LMM_SWAP: LmmBermudanSwap = LmmBermudanSwap {
    strike: 0.025,
    payer: true,
    notional: 1_000_000.0,
    discount_factor_terminal: 0.886_920_436_717_157_5,
    currency: Currency::USD,
};

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn lmm_single_exercise_matches_numeraire_correct_reference() {
    let config = Hw1fMcConfig {
        num_paths: 40_000,
        seed: 7,
        basis_degree: 2,
        antithetic: false,
        min_steps_between_events: 8,
        oos_lsmc: false,
    };
    // (a) Independent closed-form displaced-Black freezing checks (within 0.5%),
    // and (b) segregated Philox seed-7 path-reproducibility regression pins.
    for (expiry, analytic_black, expected) in [
        (1.0, 24_723.689_0, 24_730.323_187_133_6),
        (2.0, 18_183.723_5, 18_192.497_130_347_503),
        (3.0, 9_904.614_4, 9_919.293_499_73),
    ] {
        let price =
            price_bermudan_lmm(&lmm_params(), &[expiry], &LMM_SWAP, &config).expect("European LMM");
        assert!(
            (price.mean.amount() - analytic_black).abs() <= 0.005 * analytic_black,
            "expiry={expiry}, MC={price:?}, displaced_black={analytic_black}"
        );
        assert!(
            (price.mean.amount() - expected).abs() <= 1e-6 * expected,
            "expiry={expiry}, actual={price:?}, expected={expected}"
        );
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn lmm_bermudan_respects_coterminal_lower_bound() {
    let config = Hw1fMcConfig {
        num_paths: 30_000,
        seed: 7,
        basis_degree: 2,
        antithetic: true,
        min_steps_between_events: 8,
        oos_lsmc: false,
    };
    let price = price_bermudan_lmm(&lmm_params(), &[1.0, 2.0, 3.0], &LMM_SWAP, &config)
        .expect("Bermudan LMM");
    // Same independent estimator with 30k unpaired paths. Allow 2% for the
    // sampling difference between paired and unpaired streams.
    for european in [
        24_665.510_314_323_812,
        18_152.656_061_045_338,
        9_897.005_204_860_809,
    ] {
        assert!(
            price.mean.amount() >= european - 0.02 * european,
            "Bermudan {price:?}, European {european}"
        );
    }
}

// No leap days from 2097 to 2102, so the ACT/365F annual schedule lands on
// exact integer model years. Exercise uses the production affine cashflows.
fn hw_price(exercises: &[Date]) -> f64 {
    let as_of = date!(2097 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.04, 10.0))
        .expect("market");
    let mut option = BermudanSwaption::example().expect("3% payer");
    option.notional = Money::from((1_000_000_i64, Currency::USD));
    option.exercise_schedule = BermudanSchedule::new(exercises.to_vec());
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_hw1f_mean_reversion(0.1)
        .with_hw1f_sigma(0.03);
    let fixed = &mut option.underlying_fixed_leg;
    fixed.start = date!(2098 - 01 - 01);
    fixed.end = date!(2102 - 01 - 01);
    fixed.frequency = Tenor::annual();
    fixed.day_count = DayCount::Act365F;
    fixed.business_day_convention = BusinessDayConvention::Unadjusted;
    fixed.payment_lag_days = 0;
    let float = &mut option.underlying_float_leg;
    float.start = fixed.start;
    float.end = fixed.end;
    float.frequency = fixed.frequency;
    float.day_count = fixed.day_count;
    float.business_day_convention = fixed.business_day_convention;
    float.payment_lag_days = 0;
    float.reset_lag_days = 0;
    BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 60_000,
            seed: 7,
            antithetic: false,
            basis_degree: 3,
            ..Default::default()
        }),
        ..Default::default()
    })
    .price_dyn(&option, &market, as_of)
    .expect("HW LSMC")
    .value
    .amount()
}

// For each expiry the independent estimator discounted the positive
// annual swap value with the realized bank account, using exact joint
// Gaussian short-rate and bank-account draws on the event-only grid.
const HW_EXERCISES: [Date; 4] = [
    date!(2098 - 01 - 01),
    date!(2099 - 01 - 01),
    date!(2100 - 01 - 01),
    date!(2101 - 01 - 01),
];
const HW_JAMSHIDIAN: [f64; 4] = [
    56_039.732_579,
    50_751.989_547,
    38_146.905_340,
    20_832.176_000,
];
const HW_EUROPEANS: [f64; 4] = [
    56_364.589_218_504_96,
    51_074.412_520_128_65,
    38_399.260_521_191_36,
    20_973.637_423_688_64,
];

#[test]
fn lsmc_european_uses_pathwise_money_market_numeraire() {
    for ((exercise, jamshidian), expected) in HW_EXERCISES
        .into_iter()
        .zip(HW_JAMSHIDIAN)
        .zip(HW_EUROPEANS)
    {
        let price = hw_price(&[exercise]);
        assert!(
            (price - jamshidian).abs() <= 0.015 * jamshidian,
            "exercise={exercise:?}, MC={price}, jamshidian={jamshidian}"
        );
        assert!(
            (price - expected).abs() <= 1e-6 * expected,
            "exercise={exercise:?}, price={price}, expected={expected}"
        );
    }
}

#[test]
fn lsmc_bermudan_matches_pathwise_numeraire_reference() {
    // Offline Gaussian OU endpoint and integral draws. NumPy SVD and QR
    // agree on the centered-factor cubic with pathwise bank-account ratios
    // for both regression targets and final discounting (MC-24).
    let price = hw_price(&HW_EXERCISES);
    let expected = 68_003.635_663_048_79;
    assert!(
        (price - expected).abs() <= 1e-6 * expected,
        "price={price}, expected={expected}"
    );
    // The co-terminal Europeans use separate grids. Retain 2% MC slack.
    for european in HW_EUROPEANS {
        assert!(
            price >= european - 0.02 * european,
            "Bermudan {price}, European {european}"
        );
    }
}
