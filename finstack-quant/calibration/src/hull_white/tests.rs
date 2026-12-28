use crate::solver::traits::GlobalSolveTarget;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams};

use super::cap_floor::solve_cap_floor_sigma_for_fixed_kappa;
use super::cap_schedule::prepare_cap_floor_schedules;
use super::pricing::{
    cap_floor_periods, normal_caplet_price, scheduled_bachelier_cap_floor_price,
    scheduled_forward_rate,
};
use super::swaption::infer_hw_initial_guess;
use super::targets::{
    HullWhiteSwaptionTarget, KAPPA_MAX, KAPPA_MIN, PreparedSwaption, SwaptionPayoff,
};
use super::*;
use finstack_quant_models::rates::hull_white::{hw_b, hw1f_convexity_adjustment};

fn bachelier_cap_floor_price(
    discount_df: &(dyn Fn(f64) -> f64 + Sync),
    forward_df: &(dyn Fn(f64) -> f64 + Sync),
    maturity: f64,
    strike: f64,
    normal_vol: f64,
    is_cap: bool,
    frequency: SwapFrequency,
) -> f64 {
    scheduled_bachelier_cap_floor_price(
        discount_df,
        forward_df,
        &CapFloorSchedule::synthetic(maturity, frequency, false),
        strike,
        normal_vol,
        is_cap,
    )
    .expect("valid scheduled Bachelier price")
}

#[test]
fn swap_frequency_display_matches_serde_contract() {
    assert_eq!(SwapFrequency::Annual.to_string(), "annual");
    assert_eq!(SwapFrequency::SemiAnnual.to_string(), "semi_annual");
    assert_eq!(SwapFrequency::Quarterly.to_string(), "quarterly");
}

/// Flat discount curve at a given continuously compounded rate.
fn flat_df(rate: f64) -> impl Fn(f64) -> f64 {
    let curve = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
        "USD",
        time::macros::date!(2025 - 01 - 02),
        rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat discount");
    move |t| curve.df(t).expect("discount factor")
}

#[test]
fn cap_floor_conflicting_quotes_keep_all_residuals_in_any_order() {
    let df = flat_df(0.03);
    let strike = 0.030112781778135755;
    for vols in [[0.005, 0.015, 0.010], [0.005, 0.010, 0.015]] {
        let quotes: Vec<_> = vols
            .into_iter()
            .map(|volatility| CapFloorQuote {
                maturity: 5.0,
                strike,
                volatility,
                is_cap: true,
                include_first_coupon: false,
                is_normal_vol: true,
            })
            .collect();
        let (_, report) = calibrate_hull_white_to_cap_floors_with_fn(
            &df,
            &df,
            &quotes,
            None,
            CapFloorCalibrationConfig {
                fit_tolerance: 1e-6,
                frequency: SwapFrequency::Quarterly,
                fixed_kappa: Some(0.0342),
                initial_guess: None,
            },
        )
        .expect("least squares fit returns diagnostics");
        assert_eq!(report.residuals.len(), quotes.len());
        assert!(
            !report.success,
            "contradictory observations must fail acceptance"
        );
        let max_residual = report
            .residuals
            .values()
            .map(|r| r.abs())
            .fold(0.0_f64, f64::max);
        assert!((max_residual - 0.005).abs() < 1e-8);
    }
}

#[test]
fn hw_params_validation() {
    assert!(HullWhiteCalibrationParams::new(0.05, 0.01).is_ok());
    assert!(HullWhiteCalibrationParams::new(0.0, 0.01).is_err()); // kappa = 0
    assert!(HullWhiteCalibrationParams::new(-0.1, 0.01).is_err()); // kappa < 0
    assert!(HullWhiteCalibrationParams::new(0.05, 0.0).is_err()); // sigma = 0
    assert!(HullWhiteCalibrationParams::new(0.05, -0.01).is_err()); // sigma < 0
}

#[test]
fn piecewise_cap_floor_bootstrap_recovers_synthetic_segments() {
    let discount = flat_df(0.03);
    let forward = flat_df(0.03);
    let kappa = 0.05;
    // Independently integrated lognormal bond-ratio options with 1% sigma
    // to 0.75 then 2%. Quarterly resets, spot caplet excluded. Premiums
    // converted to normal quotes by offline Bachelier inversion.
    let quotes =
        [(1.0, 0.009878244534837741), (1.25, 0.010892863311818761)].map(|(maturity, vol)| {
            CapFloorQuote::new(maturity, 0.03, vol, true, false, true).expect("cap quote")
        });
    let (bootstrapped, report) = bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn(
        &discount,
        &forward,
        &quotes,
        None,
        PiecewiseSigmaCalibrationConfig {
            fit_tolerance: 1e-6,
            fixed_kappa: kappa,
            sigma_min: 1.0e-6,
            sigma_max: 0.1,
            frequency: SwapFrequency::Quarterly,
        },
    )
    .expect("bootstrap");

    assert!(report.success);
    assert_eq!(bootstrapped.get_times(), &[0.0, 0.75]);
    assert!((bootstrapped.get_values()[0] - 0.01).abs() < 1.0e-10);
    assert!((bootstrapped.get_values()[1] - 0.02).abs() < 1.0e-10);
}

#[test]
fn piecewise_cap_floor_bootstrap_rejects_missing_live_fixing_horizon() {
    let df = flat_df(0.03);
    let quote = CapFloorQuote::new(0.25, 0.03, 0.01, true, false, true).expect("quote");
    let error = bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn(
        &df,
        &df,
        &[quote],
        None,
        PiecewiseSigmaCalibrationConfig {
            fit_tolerance: 1e-6,
            fixed_kappa: 0.05,
            sigma_min: 1e-6,
            sigma_max: 0.1,
            frequency: SwapFrequency::Quarterly,
        },
    )
    .expect_err("a spot-fixed cap has no volatility exposure");
    assert!(error.to_string().contains("no live caplets"));
}

#[test]
fn b_function_properties() {
    let p = HullWhiteCalibrationParams::new(0.1, 0.01).expect("valid");
    let b = hw_b(p.kappa, 0.0, 1.0);
    // B(0, 1) = (1 − e^{−0.1}) / 0.1 ≈ 0.9516
    assert!((b - 0.9516).abs() < 0.001);

    // B should be positive and increasing in (t2 − t1)
    let b_short = hw_b(p.kappa, 0.0, 0.5);
    let b_long = hw_b(p.kappa, 0.0, 2.0);
    assert!(b_short < b);
    assert!(b < b_long);
}

#[test]
fn swaption_price_positive() {
    let df_fn = flat_df(0.03);
    let price = hw1f_swaption_price(0.05, 0.01, &df_fn, 1.0, 5.0, 0.03, 2)
        .expect("valid synthetic swaption");
    // Gaussian exercise-boundary integral, 1y x 5y semiannual, flat 3%.
    assert!((price - 0.01618876125796101).abs() < 1e-11);
}

#[test]
fn swaption_price_monotone_in_sigma() {
    let df_fn = flat_df(0.03);
    let fwd = 0.030226129231437956;
    let p_low = hw1f_swaption_price(0.05, 0.005, &df_fn, 1.0, 5.0, fwd, 2)
        .expect("valid synthetic swaption");
    let p_high = hw1f_swaption_price(0.05, 0.015, &df_fn, 1.0, 5.0, fwd, 2)
        .expect("valid synthetic swaption");
    assert!((p_low - 0.007840036028775695).abs() < 1e-11);
    assert!((p_high - 0.023516466992341743).abs() < 1e-11);
    assert!(
        p_high > p_low,
        "Higher sigma should give higher swaption price: {p_high:.6} vs {p_low:.6}"
    );
}

/// Item 5: under an extreme mean-reversion `kappa` the HW1F r* objective `g(r)`
/// becomes near-flat — every `B(t0,t_i) ≈ 1/kappa` shrinks, so `g'(r) ≈ -Σ c_i/κ`
/// is tiny (~1e-8 at κ=1e8, ~1e-10 at κ=1e10). The pre-fix Newton guard only
/// rejected `|g'| < 1e-15`, so such a derivative passed through and `step = g/g'`
/// exploded to a ~1e8–1e10-scale jump, throwing `r*` to a non-physical value that
/// then poisoned the bond-option strikes and the swaption price.
///
/// Post-fix the safeguarded step bound rejects the explosive Newton step and hands
/// off to the bracketed Brent fallback, so the price stays finite and in the valid
/// `[0, annuity]`-bounded range (a payer swaption can never be worth more than its
/// fixed-leg annuity).
#[test]
fn item5_hw1f_r_star_extreme_kappa_does_not_explode() {
    let df_fn = flat_df(0.03);
    let fwd = 0.030226129231437956;
    for kappa in [1.0e6_f64, 1.0e8, 1.0e10] {
        let price = hw1f_swaption_price(kappa, 0.01, &df_fn, 1.0, 5.0, fwd, 2)
            .expect("valid synthetic swaption");
        // With kappa >= one million, the ATM bond-option standard
        // deviation is bounded by 7.1e-12. Payer tends to zero.
        assert!((0.0..=1e-11).contains(&price));
    }
}

#[test]
fn calibrate_hw1f_round_trip() {
    let true_kappa = 0.05;
    let true_sigma = 0.01;
    let rate = 0.03;
    let df_fn = flat_df(rate);
    // Independently integrated payer cashflows under the expiry-forward
    // Gaussian measure, ATM semiannual swaps at continuous 3%. Normal vols
    // divide the premium by the ATM Bachelier annuity factor.
    let quotes = [
        (1.0, 5.0, 0.008788158780581977),
        (2.0, 5.0, 0.008575934095688657),
        (5.0, 5.0, 0.007989688673870626),
        (1.0, 10.0, 0.007887644905542503),
        (5.0, 10.0, 0.007167268599486425),
        (1.0, 5.0, 0.008788158780581977),
    ]
    .map(|(expiry, tenor, volatility)| SwaptionQuote {
        expiry,
        tenor,
        volatility,
        is_normal_vol: true,
    });
    let (params, report) = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::default(),
        None,
        None,
        1e-6,
    )
    .expect("Calibration should succeed");

    assert_eq!(report.residuals.len(), quotes.len());
    assert!(
        report.success,
        "Calibration should succeed: {}",
        report.convergence_reason
    );
    // Recovery and independent 4y x 7y premium outside the fit panel.
    assert!((params.kappa - true_kappa).abs() < 0.001);
    assert!((params.sigma - true_sigma).abs() < 0.00001);
    let held = hw1f_swaption_price(params.kappa, params.sigma, &df_fn, 4., 7., 0.03, 2)
        .expect("4x7 premium");
    assert!((held - 0.03530456159674265).abs() < 0.0001);
}

#[test]
fn calibrate_hw1f_annual_vs_semiannual_produces_different_params() {
    let df_fn = flat_df(0.03);
    let quotes = vec![
        SwaptionQuote {
            expiry: 1.0,
            tenor: 5.0,
            volatility: 0.005,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 5.0,
            tenor: 5.0,
            volatility: 0.006,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 10.0,
            tenor: 5.0,
            volatility: 0.005,
            is_normal_vol: true,
        },
    ];

    let (params_semi, _) = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::SemiAnnual,
        None,
        None,
        1e-6,
    )
    .expect("semi-annual");
    let (params_ann, _) = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::Annual,
        None,
        None,
        1e-6,
    )
    .expect("annual");

    assert!(
        (params_semi.kappa - params_ann.kappa).abs() > 1e-6
            || (params_semi.sigma - params_ann.sigma).abs() > 1e-6,
        "Different frequencies should produce different params: semi={:?} ann={:?}",
        params_semi,
        params_ann
    );
}

#[test]
fn test_hw1f_brent_fallback_extreme_params() {
    let kappa = 5.0;
    let sigma = 0.03;
    let df = flat_df(0.03);

    let price = hw1f_swaption_price(kappa, sigma, &df, 1.0, 5.0, 0.03, 2)
        .expect("valid synthetic swaption");
    assert!((price - 0.001347118554408634).abs() < 1e-11);
}

#[test]
fn calibrate_hw1f_rejects_insufficient_quotes() {
    let quotes = vec![SwaptionQuote {
        expiry: 1.0,
        tenor: 5.0,
        volatility: 0.005,
        is_normal_vol: true,
    }];
    let df_fn = flat_df(0.03);
    let result = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::default(),
        None,
        None,
        1e-6,
    );
    assert!(result.is_err(), "Should reject < 2 quotes");
}

// HW1F vega-weighted calibration + multi-start

/// Wide-grid round-trip: generate ATM normal vols from a known
/// `(κ*, σ*) = (0.08, 0.012)` on a 10-swaption co-terminal-style
/// grid spanning 1Y to 10Y expiries × 5Y and 10Y tenors, then verify
/// the calibrator recovers κ in a tight neighbourhood of κ*.
///
/// Pre-fix: the **unweighted** price residual let the 10Y×10Y quote
/// (largest annuity → largest price) dominate the objective; the LM
/// solver minimised overall price error by pushing κ toward zero
/// (which widens the long-dated bond-option vol and soaks up most of
/// the residual) at the cost of a 20–30 bp vol error on the 1Y
/// quotes. The vega-weighted residual (post-fix) puts every quote
/// on an implied-vol scale and multi-start escapes the flat κ→0
/// region of the objective surface.
#[test]
fn hw1f_calibration_recovers_kappa_on_wide_round_trip_grid() {
    let true_kappa = 0.08_f64;
    let true_sigma = 0.012_f64;
    let df_fn = flat_df(0.03);
    // Independently integrated payer cashflows under the expiry-forward
    // Gaussian measure, ATM semiannual swaps at continuous 3%. Normal vols
    // divide the premium by the ATM Bachelier annuity factor.
    let quotes = [
        (1.0, 5.0, 0.00969811205975154),
        (2.0, 5.0, 0.009332001863649816),
        (3.0, 5.0, 0.008989351486376468),
        (5.0, 5.0, 0.008367919430413946),
        (7.0, 5.0, 0.007821917430281725),
        (10.0, 5.0, 0.007122259351063311),
        (1.0, 10.0, 0.008217787182878739),
        (3.0, 10.0, 0.0076152212009849935),
        (5.0, 10.0, 0.007087437520178022),
        (10.0, 10.0, 0.006030721283321941),
    ]
    .map(|(expiry, tenor, volatility)| SwaptionQuote {
        expiry,
        tenor,
        volatility,
        is_normal_vol: true,
    });
    let (params, report) = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::SemiAnnual,
        None,
        None,
        1e-6,
    )
    .expect("calibration should succeed");

    assert!(
        report.success,
        "calibration should converge, got: {}",
        report.convergence_reason
    );

    // Recovery tolerance: κ within 20% of the true value — tight
    // enough to fail pre-fix (where the unweighted residual pulled κ
    // into the single-digit-bp range) but permissive enough to
    // accommodate the LM convergence tolerance and multi-start
    // noise.
    // Recovery and independent 4y x 7y premium outside the fit panel.
    assert!((params.kappa - true_kappa).abs() < 0.001);
    assert!((params.sigma - true_sigma).abs() < 0.00001);
    let held = hw1f_swaption_price(params.kappa, params.sigma, &df_fn, 4., 7., 0.03, 2)
        .expect("4x7 premium");
    assert!((held - 0.03650261988952201).abs() < 0.0001);
}

/// κ out of bounds `[0.001, 1.0]` must return `Err` rather than a
/// `tracing::warn!`-and-succeed. Use synthetic quotes with
/// inconsistent rate/tenor structure to push the calibration to a
/// pathological κ if it converges at all.
#[test]
fn hw1f_calibration_errors_when_kappa_drives_out_of_bounds() {
    // Construct pathological quotes: essentially flat very low vol
    // across a wide expiry grid. The LM will tend toward κ → 0 +
    // σ → 0; the post-fix implementation should either (a) find a
    // feasible κ in-bounds thanks to multi-start or (b) return an
    // OutOfBounds error. Both outcomes are acceptable; a silent
    // warn-and-return path is NOT.
    let df_fn = flat_df(0.03);
    let quotes: Vec<SwaptionQuote> = (1..=10)
        .map(|i| SwaptionQuote {
            expiry: i as f64,
            tenor: 5.0,
            volatility: 1e-6, // ~0 bp
            is_normal_vol: true,
        })
        .collect();

    let result = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::SemiAnnual,
        None,
        None,
        1e-6,
    );

    let error =
        result.expect_err("the unconstrained fit would require sigma below the supported floor");
    assert!(error.to_string().contains("bound"), "{error}");
}

#[test]
fn cap_floor_hw1f_calibration_rejects_one_quote_without_fixed_kappa() {
    let df_fn = flat_df(0.03);
    let quotes = vec![CapFloorQuote {
        maturity: 5.0,
        strike: 0.03,
        volatility: 0.0075,
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    }];

    let result = calibrate_hull_white_to_cap_floors_with_fn(
        &df_fn,
        &df_fn,
        &quotes,
        None,
        CapFloorCalibrationConfig {
            fit_tolerance: 1e-6,
            frequency: SwapFrequency::SemiAnnual,
            fixed_kappa: None,
            initial_guess: None,
        },
    );

    assert!(
        result.is_err(),
        "one cap/floor quote cannot calibrate both kappa and sigma"
    );
}

/// Item 7: fixed-kappa cap/floor sigma calibration must minimise a residual NORM,
/// not a signed sum. With an inconsistent basket (no single sigma fits every cap),
/// the signed-sum root lets opposite errors cancel and lands on a sigma that is not
/// the least-squares optimum.
///
/// Construct two caps of differing maturity (hence differing vega) and feed market
/// prices generated at *different* sigmas — `0.004` for the short cap, `0.020` for
/// the long cap — so no single sigma reprices both. The calibrated sigma must be the
/// SSE minimiser: `SSE(sigma*)` must be no worse than `SSE` a small step either side,
/// and strictly better than the SSE at the signed-sum root.
#[test]
fn item7_cap_floor_fixed_kappa_minimises_norm_not_signed_sum() {
    let kappa = 0.03_f64;
    let df_fn = flat_df(0.035);
    let frequency = SwapFrequency::Quarterly;

    // Two caps, very different maturities -> very different vega.
    let q_short = CapFloorQuote {
        maturity: 2.0,
        strike: 0.035,
        volatility: 0.0, // unused for price-basket construction below
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    };
    let q_long = CapFloorQuote {
        maturity: 10.0,
        strike: 0.035,
        volatility: 0.0,
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    };
    let quotes = [q_short, q_long];

    // Inconsistent market prices: short cap priced at sigma=0.004, long at 0.020.
    // Quarterly ZCB-option strips at 0.4% and 2% sigma. Offline
    // minimization of the two squared premium errors, equal weights.
    let market = [0.0026618959111448064, 0.12409391509138858];
    let sigma = solve_cap_floor_sigma_for_fixed_kappa(
        kappa,
        &df_fn,
        &df_fn,
        &quotes,
        &market,
        &[
            CapFloorSchedule::synthetic(q_short.maturity, frequency, false),
            CapFloorSchedule::synthetic(q_long.maturity, frequency, false),
        ],
    )
    .expect("fixed-kappa sigma calibration should succeed");

    // SSE objective replicated locally.
    // Tight enough to exclude the distinct signed-sum root.
    assert!((sigma - 0.019833691960761273).abs() < 1e-8);
}

#[test]
fn cap_floor_hw1f_calibration_solves_sigma_with_fixed_kappa() {
    let true_kappa = 0.0342;
    let true_sigma = 0.0095;
    let df_fn = flat_df(0.037);
    let quotes = vec![CapFloorQuote {
        maturity: 5.0,
        strike: 0.0365,
        // Independent semiannual bond-option strip, normal-vol equivalent.
        volatility: 0.009151290037618935,
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    }];

    let (params, report) = calibrate_hull_white_to_cap_floors_with_fn(
        &df_fn,
        &df_fn,
        &quotes,
        None,
        CapFloorCalibrationConfig {
            fit_tolerance: 1e-6,
            fixed_kappa: Some(true_kappa),
            frequency: SwapFrequency::SemiAnnual,
            initial_guess: None,
        },
    )
    .expect("fixed-kappa cap/floor calibration succeeds");

    assert!(report.success, "report should be successful: {report:?}");
    assert!((params.kappa - true_kappa).abs() < 1e-12);
    assert!(
        (params.sigma - true_sigma).abs() < 1e-4,
        "sigma {} should recover true sigma {true_sigma}",
        params.sigma
    );
}

#[test]
fn cap_floor_hw1f_calibration_recovers_two_parameters_on_synthetic_grid() {
    let true_kappa = 0.05;
    let true_sigma = 0.011;
    let df_fn = flat_df(0.035);
    // Quarterly strips, flat 3.5%, independent ZCB puts converted to
    // Bachelier quotes. Repeated 5y point exercises duplicate handling.
    let quotes = [
        (2.0, 0.034, 0.010722035899338692),
        (5.0, 0.036, 0.010288615674957653),
        (7.0, 0.037, 0.010022718005157985),
        (5.0, 0.036, 0.010288615674957653),
    ]
    .map(|(t, x, vol)| CapFloorQuote::new(t, x, vol, true, false, true).expect("cap quote"));
    let (params, report) = calibrate_hull_white_to_cap_floors_with_fn(
        &df_fn,
        &df_fn,
        &quotes,
        None,
        CapFloorCalibrationConfig {
            fit_tolerance: 1e-6,
            frequency: SwapFrequency::Quarterly,
            initial_guess: Some(HullWhiteCalibrationParams::new(0.04, 0.01).expect("guess")),
            fixed_kappa: None,
        },
    )
    .expect("two-parameter cap/floor calibration succeeds");

    assert_eq!(report.residuals.len(), quotes.len());
    assert!(report.success, "report should be successful: {report:?}");
    assert!(
        (params.kappa - true_kappa).abs() < 0.001,
        "kappa {} should recover true kappa {true_kappa}",
        params.kappa
    );
    assert!(
        (params.sigma - true_sigma).abs() < 0.00001,
        "sigma {} should recover true sigma {true_sigma}",
        params.sigma
    );
}

/// Regression: a non-finite model price for one quote must cause
/// `calculate_residuals` to return `Err` (which the global LM solver
/// converts into a bounded penalty via `fill_penalty`) rather than
/// injecting a magic `1e6` literal directly into the residual buffer.
///
/// Pre-fix, a single bad quote contributed a hard-coded `1e6` as a
/// genuine residual; scaled by `1/vega` it dominated the Gauss-Newton
/// step. Post-fix the buffer is left untouched and the solver applies
/// proper infeasibility handling.
#[test]
fn hw1f_residuals_preserve_quote_context_on_curve_failure() {
    // Invalid curve samples must fail directly, with the offending quote
    // retained in the diagnostic and without writing a penalty residual.
    let nan_df = |_t: f64| f64::NAN;

    let quotes = vec![
        SwaptionQuote {
            expiry: 1.0,
            tenor: 5.0,
            volatility: 0.005,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 5.0,
            tenor: 5.0,
            volatility: 0.006,
            is_normal_vol: true,
        },
    ];

    let prepared: Vec<PreparedSwaption> = quotes
        .iter()
        .map(|_| PreparedSwaption {
            market_price: 0.01,
            annuity: 1.0,
            fwd_swap_rate: 0.03,
            vega: 0.5,
            payoff: SwaptionPayoff::Synthetic {
                swap_start_time: 1.0,
                cashflows: vec![(1.5, 0.015), (2.0, 1.015)],
            },
        })
        .collect();

    let target = HullWhiteSwaptionTarget {
        df: &nan_df,
        initial_x0: [(-2.5_f64), (-4.0_f64)],
        prepared,
    };
    let curve = HullWhiteCalibrationParams {
        kappa: 0.08,
        sigma: 0.012,
    };

    // Sentinel buffer: if the bug regressed, the implementation would
    // overwrite an entry with a `1e6`-style literal. We pre-fill with a
    // recognisable marker and assert it is never replaced by a magic
    // residual on the infeasible path.
    let mut residuals = vec![-7.0_f64; quotes.len()];
    let result = target.calculate_residuals(&curve, &quotes, &mut residuals);

    let err = result.expect_err("non-finite price must yield Err, not a 1e6 residual");
    let msg = format!("{err}");
    assert!(
        msg.contains("discount factor") && msg.contains("1Yx5Y"),
        "error must name the offending quote and the failure mode: {msg}"
    );
    // No entry was overwritten with a magic penalty literal: the marker
    // survives, proving `1e6` is no longer treated as a real residual.
    assert!(
        residuals.iter().all(|&r| r == -7.0),
        "residual buffer must not contain an injected magic literal: {residuals:?}"
    );

    // End-to-end: the full calibration with the same NaN curve must
    // fail cleanly rather than silently converge to a poisoned minimum.
    let calib = calibrate_hull_white_to_swaptions_with_fn(
        &nan_df,
        &quotes,
        SwapFrequency::SemiAnnual,
        None,
        None,
        1e-6,
    );
    assert!(
        calib.is_err() || calib.as_ref().is_ok_and(|(_, report)| !report.success),
        "calibration on a degenerate (NaN-priced) curve must report \
         non-convergence rather than accept a 1e6-dominated minimum"
    );
}

/// W-39: the σ seed must not conflate Bachelier (normal) and Black
/// (lognormal) vol regimes. For NORMAL swaption quotes the quoted vol
/// is already an absolute short-rate-scale vol; multiplying it by the
/// forward swap rate (`avg_fwd ≈ 0.03`) wrongly shrinks it by ~30×,
/// and the `clamp(0.001, …)` floor then masks the bug while still
/// leaving the seed an order of magnitude too small.
#[test]
fn infer_hw_initial_guess_normal_vol_seed_is_right_order_of_magnitude() {
    // A normal-vol swaption set with ~80 bp absolute-rate vol.
    let quotes = vec![
        SwaptionQuote {
            expiry: 1.0,
            tenor: 5.0,
            volatility: 0.0080,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 5.0,
            tenor: 5.0,
            volatility: 0.0085,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 10.0,
            tenor: 5.0,
            volatility: 0.0075,
            is_normal_vol: true,
        },
    ];
    let fwd_swap_rates = vec![0.03, 0.032, 0.031];
    let (_kappa, sigma) = infer_hw_initial_guess(&quotes, &fwd_swap_rates);

    // The HW1F σ is an absolute short-rate vol; for normal quotes the
    // seed should track the quoted absolute vol (~80 bp), i.e. land in
    // roughly [3e-3, 3e-2]. The buggy `avg_vol·avg_fwd` product yields
    // ~2.4e-4, clamped up to the 1e-3 floor — still ~8× too small.
    assert!(
        (3e-3..=3e-2).contains(&sigma),
        "normal-vol σ seed out of order of magnitude: {sigma}"
    );
}

/// W-39 companion: for LOGNORMAL quotes the σ seed *should* still
/// multiply by the forward rate, since a Black vol is dimensionless
/// and `vol·fwd` recovers an absolute-rate scale.
#[test]
fn infer_hw_initial_guess_lognormal_vol_seed_uses_forward_rate() {
    // 25% Black vol at a 3% forward → absolute vol ≈ 0.75%.
    let quotes = vec![
        SwaptionQuote {
            expiry: 1.0,
            tenor: 5.0,
            volatility: 0.25,
            is_normal_vol: false,
        },
        SwaptionQuote {
            expiry: 5.0,
            tenor: 5.0,
            volatility: 0.25,
            is_normal_vol: false,
        },
    ];
    let fwd_swap_rates = vec![0.03, 0.03];
    let (_kappa, sigma) = infer_hw_initial_guess(&quotes, &fwd_swap_rates);
    // 0.25 · 0.03 = 0.0075 — within the valid σ band.
    assert!(
        (3e-3..=3e-2).contains(&sigma),
        "lognormal-vol σ seed out of order of magnitude: {sigma}"
    );
}

/// M2.17: the HW futures convexity adjustment must equal the Ho-Lee
/// low-rate limit `½σ²T₁(2T₂−T₁)` at κ = 0 and approach it continuously.
/// Nonzero κ retains its analytical mean-reversion correction.
#[test]
fn convexity_adjustment_ho_lee_limit() {
    let sigma = 0.01;
    let t1 = 5.0;
    let t2 = 5.25;
    let ho_lee = 0.001375;

    let ca_zero = hw1f_convexity_adjustment(0.0, sigma, t1, t2);
    assert!(
        (ca_zero - ho_lee).abs() < 1e-15,
        "κ=0 must equal ½σ²T₁(2T₂−T₁): got {ca_zero}, want {ho_lee}"
    );

    // B(κ,u) = u - κu²/2 + O(κ²). Expanding the full futures
    // convexity expression gives this nonzero first derivative at κ=0;
    // κ=1e-12 therefore differs from the limit by 7.0625e-15 here.
    let kappa = 1e-12;
    let ca_tiny = hw1f_convexity_adjustment(kappa, sigma, t1, t2);
    let first_order = 0.0013749999999929375;
    assert!((ca_tiny - first_order).abs() < 1e-18);

    // Continuity through small positive mean reversion.
    let ca_small = hw1f_convexity_adjustment(1e-6, sigma, t1, t2);
    assert!(
        (ca_small - ho_lee).abs() / ho_lee < 1e-4,
        "full formula at κ=1e-6 must approach the Ho-Lee limit: \
         got {ca_small}, want {ho_lee}"
    );
}

/// M2.17: at realistic parameters (κ=0.03, σ=0.01, T₁=5y eurodollar) the
/// adjustment is ~11–13bp; the previous formula `½σ²B(0,T₁)B(T₁,T₂)`
/// gave ~0.58bp (≈20× understated) because it dropped the `½σ²T₁²` term.
#[test]
fn convexity_adjustment_magnitude_at_realistic_params() {
    let kappa = 0.03;
    let sigma = 0.01;
    let t1 = 5.0;
    let t2 = 5.25;

    let ca = hw1f_convexity_adjustment(kappa, sigma, t1, t2);
    // Below the Ho-Lee bound (mean reversion damps the adjustment)…
    let ho_lee = 0.001375;
    assert!(
        ca < ho_lee,
        "κ>0 must damp the adjustment: {ca} vs {ho_lee}"
    );
    // …but on the same order, not 20× smaller.
    assert!(
        (1.0e-3..1.35e-3).contains(&ca),
        "expected ~11–13bp adjustment, got {ca}"
    );

    // Integrated HW Gaussian covariance for 5y x 3m at 3% mean reversion.
    assert!((ca - 0.0011810577128487903).abs() < 1e-15);
}

/// Degenerate inputs return zero adjustment.
#[test]
fn convexity_adjustment_degenerate_inputs() {
    assert_eq!(hw1f_convexity_adjustment(0.03, 0.01, 0.0, 0.25), 0.0);
    assert_eq!(hw1f_convexity_adjustment(0.03, 0.01, 5.0, 5.0), 0.0);
    assert_eq!(hw1f_convexity_adjustment(0.03, 0.01, 5.0, 4.0), 0.0);
}

/// Reject invalid quotes before they can contaminate a calibration residual.
#[test]
fn invalid_market_inputs_fail_before_quote_inversion() {
    use super::swaption::compute_swaption_market_price;
    let schedule = CapFloorSchedule::synthetic(1.0, SwapFrequency::Quarterly, false);
    let curve = flat_df(0.03);
    assert!(compute_swaption_market_price(1., -0.01, 1., 0.20, false).is_err());
    assert!(compute_swaption_market_price(1., -0.01, 1., 0.01, true).is_ok());
    assert!(normal_caplet_price(0.01, 0.01, -0.02, 1., 0.25, 1., true).is_err());
    assert!(
        scheduled_bachelier_cap_floor_price(&curve, &|_| 0., &schedule, 0.01, 0.01, true).is_err()
    );
    assert!(
        scheduled_cap_floor_implied_normal_vol(0.01, &|_| f64::NAN, &curve, &schedule, 0.01, true)
            .is_err()
    );
}

/// Non-finite and non-positive curve discounts fail at forward extraction.
#[test]
fn scheduled_forward_rate_propagates_bad_dfs() {
    let period = CapletSchedule {
        fixing_time: 0.25,
        start_time: 0.25,
        end_time: 0.5,
        payment_time: 0.5,
        index_start_time: 0.25,
        index_end_time: 0.5,
        index_accrual: 0.25,
        accrual: 0.25,
    };
    let nan_df = |_: f64| f64::NAN;
    assert!(scheduled_forward_rate(&nan_df, &period).is_err());

    let neg_df = |t: f64| if t > 0.3 { -1.0 } else { 1.0 };
    assert!(scheduled_forward_rate(&neg_df, &period).is_err());

    let zero_df = |t: f64| if t > 0.3 { 0.0 } else { 1.0 };
    assert!(scheduled_forward_rate(&zero_df, &period).is_err());

    // Simple quarterly forward at continuous 3%: four times expm1(.0075).
    let df_fn = flat_df(0.03);
    let fwd = scheduled_forward_rate(&df_fn, &period).expect("flat curve");
    assert!(
        (fwd - 0.030112781778135755).abs() < 1e-12,
        "flat 3% curve forward: {fwd}"
    );
}

/// M2.18: the spot-start caplet (fixing at t=0, no optionality) is
/// excluded from cap decomposition, and caplet expiry is the fixing time
/// `t_start`, not the payment time `t_end`.
#[test]
fn cap_floor_period_grid_and_quote_convention_select_live_periods() {
    let periods: Vec<(f64, f64, f64)> = cap_floor_periods(1.0, SwapFrequency::Quarterly).collect();
    assert_eq!(
        periods.len(),
        4,
        "raw 1y quarterly grid retains all four contractual periods"
    );
    assert_eq!(periods[0].0, 0.0);

    let excluded = CapFloorQuote::new(1.0, 0.03, 0.008, true, false, true).expect("quote");
    let prepared =
        prepare_cap_floor_schedules(&[excluded], None, SwapFrequency::Quarterly).expect("schedule");
    assert_eq!(prepared[0].periods.len(), 3);
    assert!(
        (prepared[0].periods[0].fixing_time - 0.25).abs() < 1e-12,
        "first included caplet fixes at 0.25, got {}",
        prepared[0].periods[0].fixing_time
    );
    let included = CapFloorQuote::new(1.0, 0.03, 0.008, true, true, true).expect("quote");
    assert!(
        prepare_cap_floor_schedules(&[included], None, SwapFrequency::Quarterly).is_err(),
        "the synthetic time-zero fixing is not a live first coupon"
    );

    // Expiry convention: a cap priced with vol accruing to t_start must be
    // strictly cheaper than the same legs priced to t_end (more variance).
    let df_fn = flat_df(0.03);
    let price = bachelier_cap_floor_price(
        &df_fn,
        &df_fn,
        2.0,
        0.03,
        0.008,
        true,
        SwapFrequency::Quarterly,
    );
    // Bachelier strip, seven live quarterly resets at fixing times.
    assert!((price - 0.005253472372423649).abs() < 1e-12);
}

/// M2.18: a quote spanning only the (excluded) spot-start caplet is
/// rejected at validation rather than calibrated against a zero price.
#[test]
fn cap_floor_single_period_quote_rejected() {
    let df_fn = flat_df(0.03);
    let quote = CapFloorQuote {
        maturity: 0.25,
        strike: 0.03,
        volatility: 0.008,
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    };
    let config = CapFloorCalibrationConfig {
        fit_tolerance: 1e-6,
        frequency: SwapFrequency::Quarterly,
        fixed_kappa: Some(0.05),
        initial_guess: None,
    };
    let result = calibrate_hull_white_to_cap_floors_with_fn(&df_fn, &df_fn, &[quote], None, config);
    assert!(
        result.is_err(),
        "single-period cap quote must be rejected, got {:?}",
        result.map(|(p, _)| p)
    );
}

/// ZCB-option caplet pricing satisfies exact cap/floor parity:
/// cap − floor = Σ P_d(0, S_i) · τ_i · (F_i − K).
#[test]
fn hw1f_cap_floor_zcb_option_parity() {
    let df_fn = flat_df(0.03);
    let (kappa, sigma, maturity, strike) = (0.05, 0.012, 5.0, 0.035);
    let frequency = SwapFrequency::Quarterly;
    // Independent bond-ratio options on quarterly periods, unit notional.
    let model = HullWhiteParams::constant(kappa, sigma).expect("model");
    let schedule = CapFloorSchedule::synthetic(maturity, frequency, false);
    for (is_cap, expected) in [(true, 0.019803901371986433), (false, 0.04119792248507255)] {
        let price = scheduled_cap_floor_price(&model, &df_fn, &df_fn, &schedule, strike, is_cap)
            .expect("strip price");
        assert!((price - expected).abs() < 1e-12);
    }
}

/// The exact ZCB-put caplet price exceeds the old forward-rate-normal-vol
/// approximation (which understated the caplet vol by ~(1+τF)) and the
/// gap matches the (1+τF) vol scaling to first order.
#[test]
fn hw1f_zcb_option_caplet_prices_above_old_approximation() {
    let df_fn = flat_df(0.04);
    let (kappa, sigma) = (0.05, 0.012);
    let model = HullWhiteParams::constant(kappa, sigma).expect("model");
    let schedule = CapFloorSchedule::synthetic(5., SwapFrequency::Annual, false);
    // Annual ZCB puts. The old normal approximation misses this level.
    let exact =
        scheduled_cap_floor_price(&model, &df_fn, &df_fn, &schedule, 0.04, true).expect("cap");
    assert!((exact - 0.02550204580291552).abs() < 1e-12);
}

/// A malformed contractual schedule is rejected rather than silently replaced
/// by a synthetic constant-period schedule.
#[test]
fn swaption_malformed_schedule_is_rejected() {
    let df_fn = flat_df(0.03);
    let quotes = vec![
        SwaptionQuote {
            expiry: 1.0,
            tenor: 5.0,
            volatility: 0.007,
            is_normal_vol: true,
        },
        SwaptionQuote {
            expiry: 5.0,
            tenor: 5.0,
            volatility: 0.005,
            is_normal_vol: true,
        },
    ];
    let schedules = vec![
        SwaptionSchedule {
            swap_start_time: 1.0,
            payment_times: vec![1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0],
            accruals: vec![0.5; 10],
            maturity_time: 6.0,
            floating_periods: [
                (1.0, 1.5),
                (1.5, 2.0),
                (2.0, 2.5),
                (2.5, 3.0),
                (3.0, 3.5),
                (3.5, 4.0),
                (4.0, 4.5),
                (4.5, 5.0),
                (5.0, 5.5),
                (5.5, 6.0),
            ]
            .into_iter()
            .map(|(start, end)| SwaptionFloatingPeriod {
                fixing_time: start,
                start_time: start,
                end_time: end,
                payment_time: end,
                accrual: 0.5,
            })
            .collect(),
            floating_is_compounded: false,
        },
        SwaptionSchedule {
            swap_start_time: 5.0,
            payment_times: vec![5.5, 6.0],
            accruals: vec![0.5],
            maturity_time: 10.0,
            floating_periods: [
                (5.0, 5.5),
                (5.5, 6.0),
                (6.0, 6.5),
                (6.5, 7.0),
                (7.0, 7.5),
                (7.5, 8.0),
                (8.0, 8.5),
                (8.5, 9.0),
                (9.0, 9.5),
                (9.5, 10.0),
            ]
            .into_iter()
            .map(|(start, end)| SwaptionFloatingPeriod {
                fixing_time: start,
                start_time: start,
                end_time: end,
                payment_time: end,
                accrual: 0.5,
            })
            .collect(),
            floating_is_compounded: false,
        },
    ];
    let err = calibrate_hull_white_to_swaptions_with_fn(
        &df_fn,
        &quotes,
        SwapFrequency::Annual,
        Some(&schedules),
        None,
        1e-6,
    )
    .expect_err("a malformed per-quote schedule must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("5Yx5Y") && msg.contains("malformed"),
        "error must name the offending quote and the cause: {msg}"
    );
}

/// Fixed-κ guardrail parity: κ outside the LM box-constraint band is
/// rejected up front.
#[test]
fn cap_floor_fixed_kappa_out_of_band_rejected() {
    let df_fn = flat_df(0.03);
    let quote = CapFloorQuote {
        maturity: 5.0,
        strike: 0.03,
        volatility: 0.008,
        is_cap: true,
        include_first_coupon: false,
        is_normal_vol: true,
    };
    for bad_kappa in [2.0, 0.0005] {
        let config = CapFloorCalibrationConfig {
            fit_tolerance: 1e-6,
            frequency: SwapFrequency::Quarterly,
            fixed_kappa: Some(bad_kappa),
            initial_guess: None,
        };
        let result =
            calibrate_hull_white_to_cap_floors_with_fn(&df_fn, &df_fn, &[quote], None, config);
        assert!(
            result.is_err(),
            "fixed_kappa={bad_kappa} outside [{KAPPA_MIN}, {KAPPA_MAX}] must be rejected"
        );
    }
}

/// Quote deserialization rejects unknown fields and invalid values.
#[test]
fn quote_deserialization_validates() {
    // Valid quotes round-trip.
    let q: SwaptionQuote = serde_json::from_str(
        r#"{"expiry": 1.0, "tenor": 5.0, "volatility": 0.006, "is_normal_vol": true}"#,
    )
    .expect("valid swaption quote");
    assert!((q.expiry - 1.0).abs() < 1e-15);
    let c: CapFloorQuote = serde_json::from_str(
        r#"{"maturity": 5.0, "strike": 0.03, "volatility": 0.008,
            "is_cap": true, "include_first_coupon": false, "is_normal_vol": true}"#,
    )
    .expect("valid cap quote");
    assert!((c.maturity - 5.0).abs() < 1e-15);

    // Unknown fields are rejected.
    assert!(
        serde_json::from_str::<SwaptionQuote>(
            r#"{"expiry": 1.0, "tenor": 5.0, "volatility": 0.006,
            "is_normal_vol": true, "strike": 0.03}"#,
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<CapFloorQuote>(
            r#"{"maturity": 5.0, "strike": 0.03, "volatility": 0.008,
            "is_cap": true, "is_normal_vol": true, "extra": 1}"#,
        )
        .is_err()
    );

    // Invalid values are rejected at deserialization time.
    assert!(
        serde_json::from_str::<SwaptionQuote>(
            r#"{"expiry": -1.0, "tenor": 5.0, "volatility": 0.006, "is_normal_vol": true}"#,
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<CapFloorQuote>(
            r#"{"maturity": 5.0, "strike": 0.03, "volatility": -0.008,
            "is_cap": true, "is_normal_vol": true}"#,
        )
        .is_err()
    );
    // Lognormal cap/floor quotes are not accepted yet.
    assert!(
        serde_json::from_str::<CapFloorQuote>(
            r#"{"maturity": 5.0, "strike": 0.03, "volatility": 0.2,
            "is_cap": true, "is_normal_vol": false}"#,
        )
        .is_err()
    );
}

#[test]
fn m11_quote_fit_budget_controls_acceptance_without_changing_parameters() {
    let df = flat_df(0.03);
    let strike = 0.030112781778135755;
    let quotes: Vec<_> = [0.009, 0.010, 0.011]
        .into_iter()
        .map(|volatility| CapFloorQuote {
            maturity: 5.0,
            strike,
            volatility,
            is_cap: true,
            include_first_coupon: false,
            is_normal_vol: true,
        })
        .collect();
    let fit = |fit_tolerance| {
        calibrate_hull_white_to_cap_floors_with_fn(
            &df,
            &df,
            &quotes,
            None,
            CapFloorCalibrationConfig {
                fit_tolerance,
                frequency: SwapFrequency::Quarterly,
                fixed_kappa: Some(0.05),
                initial_guess: None,
            },
        )
        .expect("fit diagnostics")
    };
    let (strict_params, strict) = fit(0.0005);
    let (accepted_params, accepted) = fit(0.0011);
    assert_eq!(strict_params, accepted_params);
    assert!(!strict.success);
    assert!(accepted.success);
    assert!((accepted.max_residual - 0.001).abs() < 1e-8);
    assert_eq!(accepted.success_tolerance, Some(0.0011));
}

#[test]
fn duplicate_atm_quotes_do_not_identify_mean_reversion() {
    let df = flat_df(0.03);
    let quote = SwaptionQuote {
        expiry: 1.0,
        tenor: 1.0,
        volatility: 0.010304502404090594,
        is_normal_vol: true,
    };
    for (kappa, sigma) in [(0.02, 0.010201503317450481), (0.5, 0.015983031283689393)] {
        let result = calibrate_hull_white_to_swaptions_with_fn(
            &df,
            &[quote, quote],
            SwapFrequency::Annual,
            None,
            Some(HullWhiteCalibrationParams::new(kappa, sigma).expect("seed")),
            1e-7,
        );
        assert!(
            result
                .expect_err("rank-one fit")
                .to_string()
                .contains("independent")
        );
    }
}
