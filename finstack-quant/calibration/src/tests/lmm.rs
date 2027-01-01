#[path = "../../tests/support/lmm.rs"]
mod fixtures;

use super::*;
use finstack_quant_valuations_rates::swaption::BermudanSchedule;
use fixtures::{SURFACE_VOL, test_discount_curve, test_surface, test_swaption};

// Annual unit accruals. Rebonato controls were evaluated offline as the
// Euclidean norm of the two basket weights using discounted shifted
// forwards. ATM Black premiums use F erf(vol sqrt(T/8)).
const LOADINGS: [[f64; 3]; 4] = [[1., 0., 0.], [0.9, 0.1, 0.], [0.8, 0.2, 0.], [0.7, 0.3, 0.]];

#[test]
fn shape_factor_is_positive_and_finite() {
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.03, 0.032, 0.034, 0.036];
    let disp = vec![0.0; 4];
    let shapes = LOADINGS;
    let slice = CoTerminalSlice {
        tenors: &tenors,
        accrual_factors: &accruals,
        initial_forwards: &forwards,
        displacements: &disp,
        loading_shapes: &shapes,
    };
    let factors = rebonato_factors(&slice).expect("factors");
    assert!((factors.shape_factor - 0.8603796078809292).abs() < 1e-14);
    assert!((factors.swap_rate - 0.03291650693482555).abs() < 1e-14);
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

    // Across the reset the surviving forward retains its original 80/20 loading.
    for (as_of, expiry, forwards, scale) in [
        (
            time::macros::date!(2024 - 12 - 31),
            0.0027397260273972603,
            2,
            0.24259396320003546,
        ),
        (start, 1., 1, 0.2667891875399663),
        (
            time::macros::date!(2025 - 07 - 01),
            0.5041095890410959,
            1,
            0.2667891875399663,
        ),
    ] {
        let curve = test_discount_curve(as_of, "D");
        let market = MarketContext::new()
            .insert(curve.clone())
            .expect("insert market curve")
            .insert_surface(test_surface(as_of));
        let base_vol = calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
            .expect("remaining-exercise calibration");
        let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
            &swaption,
            &curve,
            as_of,
            base_vol,
            0.0,
            finstack_quant_valuations_rates::swaption::LmmLoadingProfile::LinearTwoFactorV1,
        )
        .expect("remaining-exercise model");
        assert!((base_vol - scale).abs() < 1e-12);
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
        assert!((factors.shape_factor - SURFACE_VOL).abs() < 1e-12);
    }
}

#[test]
fn calibrated_base_vol_reprices_swaption() {
    // The whole point: base_vol · R == market vol by construction.
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.03, 0.032, 0.034, 0.036];
    let disp = vec![0.0; 4];
    let shapes = LOADINGS;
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
    assert!((base_vol - 0.2557010858751624).abs() < 1e-12);
}

#[test]
fn trimmed_live_schedule_reprices() {
    // Match production: discard elapsed periods before building the slice.
    let tenors = [0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = [1.0; 4];
    let forwards = [0.03, 0.032, 0.034, 0.036];
    let disp = [0.0; 4];
    let shapes = LOADINGS;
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
    assert!((base_vol - 0.2530924163714315).abs() < 1e-12);
}

#[test]
fn rejects_degenerate_inputs() {
    let tenors = vec![0.0, 1.0];
    let accruals = vec![1.0];
    let forwards = vec![0.03];
    let disp = vec![0.0];
    let shapes = [[1., 0., 0.]];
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
    let shapes = LOADINGS;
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

    // Invert the analytical ATM premium at S+d, then divide by the independent shape.
    assert!((base_vol - 0.13318677777405005).abs() < 1e-12);
    assert!((factors.shifted_level - 0.03296527497239804).abs() < 1e-14);
    assert!((factors.shape_factor - 0.8584240518312793).abs() < 1e-14);
    let premium = black76_price(
        factors.swap_rate,
        factors.swap_rate,
        market_vol,
        expiry,
        finstack_quant_models::types::OptionType::Call,
    )
    .expect("Black");
    assert!((premium - 0.004729002416846635).abs() < 1e-14);
}

#[test]
fn displacement_shifts_basket() {
    // With a positive displacement the basket level rises, so for the
    // same market vol the calibrated base_vol changes — confirms the
    // shift feeds through the shape factor.
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let forwards = vec![0.01, 0.012, 0.014, 0.016];
    let shapes = LOADINGS;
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
    assert!((r0 - 0.8491617781744464).abs() < 1e-14);
    assert!((r1 - 0.8584240518312793).abs() < 1e-14);
}
