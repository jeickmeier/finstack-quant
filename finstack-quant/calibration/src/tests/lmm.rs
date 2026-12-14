#[path = "../../tests/support/lmm.rs"]
mod fixtures;

use super::*;
use finstack_quant_valuations_rates::swaption::BermudanSchedule;
use fixtures::{SURFACE_VOL, test_discount_curve, test_surface, test_swaption};

/// Build the linear-decay loading shapes used by the LMM Bermudan pricer.
fn loading_shapes(n: usize, alpha: f64) -> Vec<[f64; 3]> {
    (0..n)
        .map(|i| {
            let frac = i as f64 / n.max(1) as f64;
            [1.0 - alpha * frac, alpha * frac, 0.0]
        })
        .collect()
}

fn implied_swaption_vol(slice: &CoTerminalSlice<'_>, base_vol: f64, expiry: f64) -> f64 {
    let factors = rebonato_factors(slice).expect("factors");
    let premium = black76_price(
        factors.shifted_level,
        factors.shifted_level,
        base_vol * factors.shape_factor,
        expiry,
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    implied_vol(
        &OptionModel::Black76 {
            forward: factors.swap_rate,
            strike: factors.swap_rate,
            expiry,
            is_call: true,
        },
        premium,
        &IvControls::new(20.0, 1e-14, 150, 0.0, 1e-9).expect("controls"),
    )
    .expect("Black equivalent of displaced premium")
}

#[test]
fn shape_factor_is_positive_and_finite() {
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.03, 0.032, 0.034, 0.036];
    let disp = vec![0.0; 4];
    let shapes = loading_shapes(4, 0.4);
    let slice = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &disp,
        loading_shapes: &shapes,
    };
    let r = rebonato_factors(&slice).expect("factors").shape_factor;
    assert!(
        r.is_finite() && r > 0.0,
        "R must be positive finite, got {r}"
    );
}

#[test]
fn calibration_uses_next_exercise_before_on_and_between_exercise_dates() {
    let start = time::macros::date!(2025 - 01 - 01);
    let next_exercise = time::macros::date!(2026 - 01 - 01);
    let end = time::macros::date!(2027 - 01 - 01);
    let mut swaption = test_swaption();
    swaption.underlying_fixed_leg.start = start;
    swaption.underlying_fixed_leg.end = end;
    swaption.underlying_float_leg.start = start;
    swaption.underlying_float_leg.end = end;
    swaption.exercise_schedule = BermudanSchedule::new(vec![start, next_exercise]);

    for (as_of, first_exercise, forwards) in [
        (time::macros::date!(2024 - 12 - 31), start, 2),
        (start, next_exercise, 1),
        (time::macros::date!(2025 - 07 - 01), next_exercise, 1),
    ] {
        let curve = test_discount_curve(as_of, "D");
        let market = MarketContext::new()
            .insert(curve.clone())
            .expect("insert market curve")
            .insert_surface(test_surface(as_of));
        let base_vol = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
            .expect("remaining-exercise calibration");
        let params =
            BermudanSwaptionLmmPricer::build_lmm_params(&swaption, &curve, as_of, base_vol)
                .expect("remaining-exercise model");
        let expiry = finstack_quant_models::rates::clock::model_time(as_of, first_exercise);
        assert_eq!(params.num_forwards, forwards);
        assert_eq!(params.tenors[0], expiry);
        assert!(params.tenors.iter().all(|tenor| *tenor > 0.0));
        let factors = rebonato_factors(&CoTerminalSlice {
            tenors: &params.tenors,
            accrual_factors: &params.accrual_factors,
            initial_forwards: &params.initial_forwards,
            displacements: &params.displacements,
            loading_shapes: &params.vol_values[0],
        })
        .expect("actual calibrated loadings");
        let model_premium = black76_price(
            factors.shifted_level,
            factors.shifted_level,
            factors.shape_factor,
            expiry,
            finstack_quant_models::types::OptionType::Call,
        )
        .expect("valid option inputs");
        let market_premium = black76_price(
            factors.swap_rate,
            factors.swap_rate,
            SURFACE_VOL,
            expiry,
            finstack_quant_models::types::OptionType::Call,
        )
        .expect("valid option inputs");
        assert!((model_premium - market_premium).abs() < 1e-14);
    }
}

#[test]
fn calibrated_base_vol_reprices_swaption() {
    // The whole point: base_vol · R == market vol by construction.
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.03, 0.032, 0.034, 0.036];
    let disp = vec![0.0; 4];
    let shapes = loading_shapes(4, 0.4);
    let slice = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &disp,
        loading_shapes: &shapes,
    };
    let market_vol = 0.22;
    let base_vol = super::calibrate_base_vol(
        &rebonato_factors(&slice).expect("valid factors"),
        market_vol,
        2.0,
    )
    .expect("calibration");
    let implied_swaption_vol = implied_swaption_vol(&slice, base_vol, 2.0);
    assert!(
        (implied_swaption_vol - market_vol).abs() < 1e-12,
        "calibrated LMM should reprice swaption vol {market_vol}, got {}",
        implied_swaption_vol
    );
    // base_vol differs from the raw surface vol — this is the defect fix:
    // feeding `market_vol` directly as base_vol would mis-price by 1/R.
    assert!(
        (base_vol - market_vol).abs() > 1e-6,
        "shape factor R must be != 1, otherwise calibration is a no-op"
    );
}

#[test]
fn trimmed_live_schedule_reprices() {
    // Match production: discard elapsed periods before building the slice.
    let tenors = [0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = [1.0; 4];
    let forwards = [0.03, 0.032, 0.034, 0.036];
    let disp = [0.0; 4];
    let shapes = loading_shapes(4, 0.4);
    let slice = CoTerminalSlice {
        tenors: &tenors[2..],
        accrual_factors: &accruals[2..],
        initial_forwards: &forwards[2..],
        displacements: &disp[2..],
        loading_shapes: &shapes[2..],
    };
    let base_vol =
        super::calibrate_base_vol(&rebonato_factors(&slice).expect("valid factors"), 0.20, 2.0)
            .expect("calibration");
    assert!(base_vol.is_finite() && base_vol > 0.0);
    let implied_swaption_vol = implied_swaption_vol(&slice, base_vol, 2.0);
    assert!((implied_swaption_vol - 0.20).abs() < 1e-12);
}

#[test]
fn rejects_degenerate_inputs() {
    let tenors = vec![0.0, 1.0];
    let accruals = vec![1.0];
    let forwards = vec![0.03];
    let disp = vec![0.0];
    let shapes = loading_shapes(1, 0.4);
    let slice = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &disp,
        loading_shapes: &shapes,
    };
    let empty = CoTerminalSlice {
        tenors: &tenors[..1],
        accrual_factors: &[],
        initial_forwards: &[],
        displacements: &[],
        loading_shapes: &[],
    };
    assert!(rebonato_factors(&empty).is_none());
    // Non-positive market vol rejected.
    let live_slice = slice;
    assert!(
        super::calibrate_base_vol(
            &rebonato_factors(&live_slice).expect("valid factors"),
            0.0,
            1.0
        )
        .is_err()
    );
    assert!(
        super::calibrate_base_vol(
            &rebonato_factors(&live_slice).expect("valid factors"),
            -0.1,
            1.0
        )
        .is_err()
    );
    for expiry in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            super::calibrate_base_vol(
                &rebonato_factors(&live_slice).expect("valid factors"),
                0.2,
                expiry
            )
            .is_err()
        );
    }
}

#[test]
fn displaced_calibration_preserves_finite_expiry_atm_premium() {
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.01, 0.012, 0.014, 0.016];
    let shapes = loading_shapes(4, 0.4);
    let shifted = vec![0.02; 4];
    let slice = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &shifted,
        loading_shapes: &shapes,
    };
    let market_vol = 0.30;
    let expiry = 10.0;
    let base_vol = super::calibrate_base_vol(
        &rebonato_factors(&slice).expect("valid factors"),
        market_vol,
        expiry,
    )
    .expect("calibration");
    let factors = rebonato_factors(&slice).expect("factors");

    // Instantaneous absolute-volatility matching is insufficient at
    // finite expiry. Compare premiums rather than inverting that ratio.
    let instantaneous_base =
        market_vol * factors.swap_rate / factors.shifted_level / factors.shape_factor;
    assert!(
        (base_vol - instantaneous_base).abs() > 1e-4,
        "finite-expiry premium matching must differ from the instantaneous approximation"
    );
    let market_premium = black76_price(
        factors.swap_rate,
        factors.swap_rate,
        market_vol,
        expiry,
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    let model_premium = black76_price(
        factors.shifted_level,
        factors.shifted_level,
        base_vol * factors.shape_factor,
        expiry,
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("valid option inputs");
    assert!(
        (model_premium - market_premium).abs() < 1e-14,
        "model premium {model_premium} must match market premium {market_premium}"
    );
    // The Black-convention implied vol still round-trips.
    let implied_swaption_vol = implied_swaption_vol(&slice, base_vol, expiry);
    assert!(
        (implied_swaption_vol - market_vol).abs() < 1e-12,
        "implied Black vol {} should round-trip market {market_vol}",
        implied_swaption_vol
    );
}

#[test]
fn displacement_shifts_basket() {
    // With a positive displacement the basket level rises, so for the
    // same market vol the calibrated base_vol changes — confirms the
    // shift feeds through the shape factor.
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.01, 0.012, 0.014, 0.016];
    let shapes = loading_shapes(4, 0.4);
    let no_shift = vec![0.0; 4];
    let shifted = vec![0.02; 4];
    let base = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &no_shift,
        loading_shapes: &shapes,
    };
    let shifted_slice = CoTerminalSlice {
        displacements: &shifted,
        ..base.clone()
    };
    let r0 = rebonato_factors(&base).expect("base factors").shape_factor;
    let r1 = rebonato_factors(&shifted_slice)
        .expect("shifted factors")
        .shape_factor;
    assert!(
        (r0 - r1).abs() > 1e-9,
        "displacement must change the shape factor"
    );
}
