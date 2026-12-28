use super::super::{CapFloorQuote, SwapFrequency};
use super::*;
use crate::hull_white::pricing::{
    scheduled_bachelier_cap_floor_price, scheduled_cap_floor_implied_normal_vol,
    scheduled_cap_floor_price,
};
use crate::hull_white::{
    CapFloorCalibrationConfig, PiecewiseSigmaCalibrationConfig,
    bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn,
    calibrate_hull_white_to_cap_floors_with_fn,
};
use finstack_quant_models::rates::hull_white::HullWhiteParams;

fn flat_df(rate: f64) -> impl Fn(f64) -> f64 {
    let curve = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
        "USD",
        time::macros::date!(2025 - 01 - 02),
        rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat discount");
    move |t| curve.df(t).expect("factor")
}

// Explicit model times and ACT/360 accrual where index and coupon coincide.
fn aligned_caplet(
    fixing_time: f64,
    start_time: f64,
    end_time: f64,
    payment_time: f64,
    accrual: f64,
) -> CapletSchedule {
    CapletSchedule {
        fixing_time,
        start_time,
        index_start_time: start_time,
        end_time,
        index_end_time: end_time,
        payment_time,
        accrual,
        index_accrual: accrual,
    }
}

// Simplified equal length model quarters with ACT/360 accruals.
// Dates supplied together with the index and contract fractions.
fn quarterly_act360_schedule() -> CapFloorSchedule {
    CapFloorSchedule {
        periods: vec![
            aligned_caplet(0.25, 0.25, 0.5, 0.5, 0.2534722222222222),
            aligned_caplet(0.5, 0.5, 0.75, 0.75, 0.2534722222222222),
            aligned_caplet(0.75, 0.75, 1.0, 1.0, 0.2534722222222222),
            aligned_caplet(1.0, 1.0, 1.25, 1.25, 0.2534722222222222),
            aligned_caplet(1.25, 1.25, 1.5, 1.5, 0.2534722222222222),
            aligned_caplet(1.5, 1.5, 1.75, 1.75, 0.2534722222222222),
            aligned_caplet(1.75, 1.75, 2.0, 2.0, 0.2534722222222222),
            aligned_caplet(2.0, 2.0, 2.25, 2.25, 0.2534722222222222),
            aligned_caplet(2.25, 2.25, 2.5, 2.5, 0.2534722222222222),
            aligned_caplet(2.5, 2.5, 2.75, 2.75, 0.2534722222222222),
            aligned_caplet(2.75, 2.75, 3.0, 3.0, 0.2534722222222222),
            aligned_caplet(3.0, 3.0, 3.25, 3.25, 0.2534722222222222),
            aligned_caplet(3.25, 3.25, 3.5, 3.5, 0.2534722222222222),
            aligned_caplet(3.5, 3.5, 3.75, 3.75, 0.2534722222222222),
            aligned_caplet(3.75, 3.75, 4.0, 4.0, 0.2534722222222222),
            aligned_caplet(4.0, 4.0, 4.25, 4.25, 0.2534722222222222),
            aligned_caplet(4.25, 4.25, 4.5, 4.5, 0.2534722222222222),
            aligned_caplet(4.5, 4.5, 4.75, 4.75, 0.2534722222222222),
            aligned_caplet(4.75, 4.75, 5.0, 5.0, 0.2534722222222222),
        ],
    }
}

fn config() -> CapFloorCalibrationConfig {
    CapFloorCalibrationConfig {
        fit_tolerance: 1e-9,
        frequency: SwapFrequency::Quarterly,
        fixed_kappa: Some(0.05),
        initial_guess: None,
    }
}

#[test]
fn contractual_act360_cap_reprices_in_production_term_kernel() {
    let df = flat_df(0.03);
    let quote = CapFloorQuote::new(5.0, 0.03, 0.01, true, true, true).expect("valid quote");
    let schedule = quarterly_act360_schedule();
    let (params, report) = calibrate_hull_white_to_cap_floors_with_fn(
        &df,
        &df,
        &[quote],
        Some(std::slice::from_ref(&schedule)),
        config(),
    )
    .expect("contractual calibration");
    assert!(report.success);
    // Independent ACT/360 counterexample: the old synthetic-year-fraction
    // calibration returned 0.0107077225833 and missed this premium by 1.4%.
    assert!((params.sigma - 0.0108559308318).abs() < 1e-10);
    let model = HullWhiteParams::constant(params.kappa, params.sigma).expect("valid model");
    let production_price =
        scheduled_cap_floor_price(&model, &df, &df, &schedule, quote.strike, true)
            .expect("contractual strip");
    assert!((production_price - 0.0256427899494).abs() < 1e-11);
}

#[test]
fn contractual_fixings_payments_and_stub_accruals_survive_calibration() {
    let discount_df = flat_df(0.025);
    let forward_df = flat_df(0.04);
    // Two days fixing lag, three days payment lag, last stub of 0.15 years.
    let schedule = CapFloorSchedule {
        periods: vec![
            aligned_caplet(
                0.19452054794520549,
                0.2,
                0.45,
                0.4582191780821918,
                0.2534722222222222,
            ),
            aligned_caplet(
                0.4445205479452055,
                0.45,
                0.7,
                0.7082191780821917,
                0.2534722222222222,
            ),
            aligned_caplet(
                0.6945205479452055,
                0.7,
                0.95,
                0.9582191780821917,
                0.2534722222222222,
            ),
            aligned_caplet(
                0.9445205479452055,
                0.95,
                1.1,
                1.108219178082192,
                0.15208333333333332,
            ),
        ],
    };
    let normal_vol = 0.009;
    let strike = 0.035;
    // Independent Bachelier strip, ACT/360, 2.5% discount and 4% projection.
    let expected_market = 0.0007969272356596456;
    let quote =
        CapFloorQuote::new(1.1, strike, normal_vol, false, true, true).expect("valid quote");
    let (params, report) = calibrate_hull_white_to_cap_floors_with_fn(
        &discount_df,
        &forward_df,
        &[quote],
        Some(std::slice::from_ref(&schedule)),
        config(),
    )
    .expect("stub floor calibration");
    assert!(report.success);
    let model = HullWhiteParams::constant(params.kappa, params.sigma).expect("valid model");
    let price =
        scheduled_cap_floor_price(&model, &discount_df, &forward_df, &schedule, strike, false)
            .expect("model price");
    assert!((price - expected_market).abs() < 1e-11);

    // These contractual times are financially observable, not cosmetic metadata.
    for (altered, expected) in [
        (
            CapFloorSchedule {
                periods: vec![
                    aligned_caplet(0.2, 0.2, 0.45, 0.4582191780821918, 0.2534722222222222),
                    aligned_caplet(0.45, 0.45, 0.7, 0.7082191780821917, 0.2534722222222222),
                    aligned_caplet(0.7, 0.7, 0.95, 0.9582191780821917, 0.2534722222222222),
                    aligned_caplet(0.95, 0.95, 1.1, 1.108219178082192, 0.15208333333333332),
                ],
            },
            0.0008061784857826187,
        ),
        (
            CapFloorSchedule {
                periods: vec![
                    aligned_caplet(0.19452054794520549, 0.2, 0.45, 0.45, 0.2534722222222222),
                    aligned_caplet(0.4445205479452055, 0.45, 0.7, 0.7, 0.2534722222222222),
                    aligned_caplet(0.6945205479452055, 0.7, 0.95, 0.95, 0.2534722222222222),
                    aligned_caplet(0.9445205479452055, 0.95, 1.1, 1.1, 0.15208333333333332),
                ],
            },
            0.0007970910046563621,
        ),
    ] {
        let altered_market = scheduled_bachelier_cap_floor_price(
            &discount_df,
            &forward_df,
            &altered,
            strike,
            normal_vol,
            false,
        )
        .expect("valid altered schedule");
        assert!((altered_market - expected).abs() < 1e-11);
    }
}

#[test]
fn off_the_money_cap_refits_when_lower_bracket_premiums_round_to_zero() {
    let df = flat_df(0.03);
    let schedule = quarterly_act360_schedule();
    let schedules = Some(std::slice::from_ref(&schedule));
    let strike = 0.0365;
    let kappa = 0.0342;
    let sigma_min = 1e-5;
    let trial = HullWhiteParams::constant(kappa, sigma_min).unwrap();
    let low = scheduled_cap_floor_price(&trial, &df, &df, &schedule, strike, true).unwrap();
    assert_eq!(low.to_bits(), 0.0_f64.to_bits());
    let prior = CapFloorQuote::new(5.0, strike, 0.02, true, true, true).unwrap();
    let (strip, report) = bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn(
        &df,
        &df,
        &[prior],
        schedules,
        PiecewiseSigmaCalibrationConfig {
            fit_tolerance: 1e-9,
            fixed_kappa: kappa,
            sigma_min,
            sigma_max: 2.0,
            frequency: SwapFrequency::Annual,
        },
    )
    .expect("piecewise cap bootstrap");
    assert!(report.success);
    let quote = CapFloorQuote::new(5.0, strike, 0.01, true, true, true).unwrap();
    let (params, report) = calibrate_hull_white_to_cap_floors_with_fn(
        &df,
        &df,
        &[quote],
        schedules,
        CapFloorCalibrationConfig {
            fixed_kappa: Some(kappa),
            ..config()
        },
    )
    .expect("scalar cap refit");
    assert!(report.success);
    let scalar = HullWhiteParams::constant(params.kappa, params.sigma).unwrap();
    // Independent ACT/360 Bachelier premiums for both OTM strips.
    for (model, vol, expected) in [
        (&strip, 0.02, 0.03911035782766881),
        (&scalar, 0.01, 0.014306801196158325),
    ] {
        let price = scheduled_cap_floor_price(model, &df, &df, &schedule, strike, true).unwrap();
        let market =
            scheduled_bachelier_cap_floor_price(&df, &df, &schedule, strike, vol, true).unwrap();
        assert!((price - expected).abs() < 1e-10);
        assert!((market - expected).abs() < 1e-10);
    }
}

#[test]
fn piecewise_bootstrap_sorts_quotes_with_contractual_schedules() {
    let df = flat_df(0.03);
    // Two-day reset and payment lags. Independent Gaussian change-of-measure
    // adjustment and normal-vol inversion at the last short-cap fixing.
    let schedules = [
        CapFloorSchedule {
            periods: vec![
                aligned_caplet(
                    0.24452054794520547,
                    0.25,
                    0.5,
                    0.5054794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    0.4945205479452055,
                    0.5,
                    0.75,
                    0.7554794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    0.7445205479452055,
                    0.75,
                    1.0,
                    1.0054794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    0.9945205479452055,
                    1.0,
                    1.25,
                    1.2554794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    1.2445205479452055,
                    1.25,
                    1.5,
                    1.5054794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    1.4945205479452055,
                    1.5,
                    1.75,
                    1.7554794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    1.7445205479452055,
                    1.75,
                    2.0,
                    2.0054794520547947,
                    0.2534722222222222,
                ),
            ],
        },
        CapFloorSchedule {
            periods: vec![
                aligned_caplet(
                    0.24452054794520547,
                    0.25,
                    0.5,
                    0.5054794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    0.4945205479452055,
                    0.5,
                    0.75,
                    0.7554794520547945,
                    0.2534722222222222,
                ),
                aligned_caplet(
                    0.7445205479452055,
                    0.75,
                    1.0,
                    1.0054794520547945,
                    0.2534722222222222,
                ),
            ],
        },
    ];
    let quotes = [(2., 0.010116986329864398), (1., 0.007793245838030063)]
        .map(|(t, vol)| CapFloorQuote::new(t, 0.03, vol, true, true, true).expect("cap"));
    let (fitted, report) = bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn(
        &df,
        &df,
        &quotes,
        Some(&schedules),
        PiecewiseSigmaCalibrationConfig {
            fit_tolerance: 1e-9,
            fixed_kappa: 0.05,
            sigma_min: 1e-5,
            sigma_max: 0.1,
            frequency: SwapFrequency::Quarterly,
        },
    )
    .expect("piecewise fit");
    assert!(report.success);
    assert_eq!(fitted.get_times(), &[0., 0.7445205479452055]);
    assert!((fitted.get_values()[0] - 0.008).abs() < 1e-9);
    assert!((fitted.get_values()[1] - 0.015).abs() < 1e-9);
    for (schedule, expected) in schedules
        .iter()
        .zip([0.006337725581094027, 0.0014765810049563025])
    {
        let price = scheduled_cap_floor_price(&fitted, &df, &df, schedule, 0.03, true)
            .expect("fitted strip");
        assert!((price - expected).abs() < 1e-10);
    }
}

#[test]
fn malformed_contractual_cap_schedules_fail_before_fitting() {
    let quote = CapFloorQuote::new(1.0, 0.03, 0.01, true, true, true).expect("valid quote");
    let valid = CapFloorSchedule {
        periods: vec![
            aligned_caplet(0.25, 0.25, 0.5, 0.5, 0.2534722222222222),
            aligned_caplet(0.5, 0.5, 0.75, 0.75, 0.2534722222222222),
            aligned_caplet(0.75, 0.75, 1.0, 1.0, 0.2534722222222222),
        ],
    };
    assert!(prepare_cap_floor_schedules(&[quote], Some(&[]), SwapFrequency::Quarterly).is_err());
    for case in 0..7 {
        let mut schedule = valid.clone();
        match case {
            0 => schedule.periods[0].fixing_time = 0.0,
            1 => schedule.periods[0].accrual = f64::NAN,
            2 => schedule.periods[0].payment_time = schedule.periods[0].start_time - 0.01,
            3 => schedule.periods[0].fixing_time = schedule.periods[0].start_time + 0.01,
            4 => schedule.periods[1].start_time = schedule.periods[0].end_time - 0.01,
            5 => schedule.periods[2].end_time = 1.1,
            _ => schedule.periods.clear(),
        }
        assert!(
            prepare_cap_floor_schedules(&[quote], Some(&[schedule]), SwapFrequency::Quarterly)
                .is_err()
        );
    }
}

#[test]
fn term_caplet_allows_payment_before_unadjusted_accrual_end() {
    let df = flat_df(0.03);
    let schedule = CapFloorSchedule {
        periods: vec![aligned_caplet(
            0.24452054794520547,
            0.25,
            0.5,
            0.49726027397260275,
            0.2534722222222222,
        )],
    };
    let source = HullWhiteParams::constant(0.05, 0.012).expect("valid model");
    let premium = scheduled_cap_floor_price(&source, &df, &df, &schedule, 0.03, true)
        .expect("term rate is fixed before its early payment");
    assert!((premium - 0.0005434576382363414).abs() < 1e-12);
    let normal_vol =
        scheduled_cap_floor_implied_normal_vol(premium, &df, &df, &schedule, 0.03, true)
            .expect("normal quote");
    let expected_vol = 0.011775865383238035;
    assert!((normal_vol - expected_vol).abs() < 1e-10);
    let quote = CapFloorQuote::new(0.5, 0.03, expected_vol, true, true, true).expect("quote");
    let (fitted, report) =
        calibrate_hull_white_to_cap_floors_with_fn(&df, &df, &[quote], Some(&[schedule]), config())
            .expect("valid early-payment calibration");
    assert!(report.success);
    assert!((fitted.sigma - 0.012).abs() < 1e-9);
}
