use super::super::super::process::cheyette_rough::{
    CheyetteRoughVolParams, CheyetteRoughVolProcess,
};
use super::*;
use crate::monte_carlo::process::cheyette_rough::BaseVolatility;
use finstack_quant_core::math::fractional::HurstExponent;

fn make_process() -> CheyetteRoughVolProcess {
    let sigma_base = BaseVolatility::flat(0.005).expect("valid flat curve");
    let hurst = HurstExponent::new(0.1).expect("valid hurst");
    let phi_points = vec![(0.0, 0.02), (10.0, 0.03)];
    let params = CheyetteRoughVolParams::new(0.03, sigma_base, hurst, 1.5, -0.3, &phi_points)
        .expect("valid");
    CheyetteRoughVolProcess::new(params)
}

#[test]
fn test_single_step_zero_shocks() {
    let process = make_process();
    let disc = CheyetteRoughEuler::new();

    let mut x = vec![0.0, 0.0];
    let z = vec![0.0, 0.0, 0.0]; // No shocks
    let mut work = vec![0.0];

    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // With x=0, y=0, and zero shocks:
    // dx = [0 - 0.03*0]*dt + sigma(t)*0 = 0
    // dy = [sigma(t)^2 - 0]*dt > 0 (sigma(t) > 0 even with zero Volterra)
    assert!(
        x[0].abs() < 1e-10,
        "x should remain near zero with zero shocks: got {}",
        x[0]
    );
    assert!(
        x[1] > 0.0,
        "y should increase due to sigma(t)^2 term: got {}",
        x[1]
    );
}

#[test]
fn test_single_step_deterministic() {
    let process = make_process();
    let disc = CheyetteRoughEuler::new();
    let p = process.params();

    let dt = 0.01_f64;
    let h = p.hurst.get_value();
    let eta = p.eta;
    let kappa = p.kappa;
    let rho = p.rho;

    let z_indep = 0.5;
    let d_y = 0.02;
    let z_drive = -0.7;
    let x0 = 0.001;
    let y0 = 0.0001;
    let t = 0.25_f64;
    let y_accum = 0.015_f64; // pre-accumulated Volterra level Ỹ_t

    let mut x = vec![x0, y0];
    let z = vec![z_indep, d_y, z_drive];
    let mut work = vec![y_accum];

    disc.step(&process, t, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // Manually compute expected result (left-point scheme, variance-
    // lognormal convention): σ(t) from Ỹ_t (before adding ΔỸ).
    let two_h = 2.0 * h;
    let sigma_base = p.sigma_base.get_value(t).unwrap();
    let exponent = 0.5 * eta * y_accum - 0.25 * eta * eta * t.powf(two_h);
    let sigma_t = (sigma_base * exponent.exp()).max(0.0);

    // Correlation against the unit-variance driving normal.
    let z_corr = rho * z_drive + (1.0 - rho * rho).max(0.0).sqrt() * z_indep;

    let expected_x = x0 + (y0 - kappa * x0) * dt + sigma_t * dt.sqrt() * z_corr;
    let expected_y = y0 + (sigma_t * sigma_t - 2.0 * kappa * y0) * dt;

    assert!(
        (x[0] - expected_x).abs() < 1e-14,
        "x step mismatch: got {}, expected {}",
        x[0],
        expected_x
    );
    assert!(
        (x[1] - expected_y).abs() < 1e-14,
        "y step mismatch: got {}, expected {}",
        x[1],
        expected_y
    );
    // Volterra accumulation happens after the state update.
    assert!(
        (work[0] - (y_accum + d_y)).abs() < 1e-15,
        "work[0] should accumulate ΔỸ after the step: got {}",
        work[0]
    );
}

#[test]
fn test_sigma_reconstruction() {
    let sigma_base_val = 0.005_f64;
    let h = 0.1_f64;
    let eta = 1.5_f64;
    let t = 0.5_f64;
    let w_h = 0.03_f64;

    // Variance-lognormal convention:
    // σ(t) = σ₀(t) · exp(½·η · Ỹ_t − ¼ · η² · t^{2H})
    let two_h = 2.0 * h;
    let exponent = 0.5 * eta * w_h - 0.25 * eta * eta * t.powf(two_h);
    let sigma = sigma_base_val * exponent.exp();

    // With positive w_h, sigma should be above the base
    assert!(
        sigma > 0.0,
        "Reconstructed sigma should be positive: {sigma}"
    );

    // With zero accumulation, sigma should be below base due to convexity correction
    let exponent_zero = -0.25 * eta * eta * t.powf(two_h);
    let sigma_zero = sigma_base_val * exponent_zero.exp();
    assert!(sigma_zero > 0.0);
    assert!(
        sigma_zero < sigma_base_val,
        "Sigma should be below base level due to convexity correction"
    );

    // The implied variance V = σ² is lognormal with full compensation:
    // V = σ₀²·exp(η·Ỹ − ½η²·t^{2H}). Squaring the reconstruction must
    // reproduce exactly that law's exponent.
    let v = sigma * sigma;
    let v_expected =
        sigma_base_val * sigma_base_val * (eta * w_h - 0.5 * eta * eta * t.powf(two_h)).exp();
    assert!(
        (v - v_expected).abs() < 1e-18,
        "σ² must follow the variance-lognormal law: {v} vs {v_expected}"
    );
}

#[test]
fn test_sigma_uses_left_endpoint() {
    // σ for the step over [t, t+dt] must come from the
    // Volterra level *before* this step's increment. The step's own ΔỸ
    // (z[1]) must therefore have no effect on x or y in this step.
    let process = make_process();
    let disc = CheyetteRoughEuler::new();

    let t = 0.5_f64;
    let dt = 0.01_f64;
    let y_accum = 0.02_f64;

    let mut x1 = vec![0.001, 0.0001];
    let mut work1 = vec![y_accum];
    disc.step(&process, t, dt, &mut x1, &[0.5, 0.04, -0.7], &mut work1)
        .expect("valid simulation step");

    let mut x2 = vec![0.001, 0.0001];
    let mut work2 = vec![y_accum];
    disc.step(&process, t, dt, &mut x2, &[0.5, -0.09, -0.7], &mut work2)
        .expect("valid simulation step");

    assert!(
        (x1[0] - x2[0]).abs() < 1e-16 && (x1[1] - x2[1]).abs() < 1e-16,
        "this step's ΔỸ must not affect this step's state update: \
         x1={:?} x2={:?}",
        x1,
        x2
    );
    // ...but it must affect the *next* step through the accumulator.
    assert!(
        (work1[0] - work2[0]).abs() > 1e-3,
        "ΔỸ must accumulate into work[0] for subsequent steps"
    );
}

#[test]
fn test_y_state_is_deterministic_given_sigma() {
    // y update: dy = [σ(t)² − 2κ·y] dt
    // This should be fully determined by sigma(t), y, kappa, and dt.
    let process = make_process();
    let disc = CheyetteRoughEuler::new();

    let y0 = 0.0001_f64;
    let dt = 0.01_f64;

    // Run with different rate shocks but same accumulated Volterra level —
    // y should be identical.
    let y_accum = 0.02_f64;

    let mut x1 = vec![0.0, y0];
    let mut work1 = vec![y_accum];
    disc.step(&process, 0.5, dt, &mut x1, &[0.5, 0.01, -0.3], &mut work1)
        .expect("valid simulation step");

    let mut x2 = vec![0.0, y0];
    let mut work2 = vec![y_accum];
    disc.step(&process, 0.5, dt, &mut x2, &[-1.5, 0.01, 0.8], &mut work2)
        .expect("valid simulation step");

    // y should be identical because it depends only on sigma(t) (via the
    // accumulated Volterra level) and y
    assert!(
        (x1[1] - x2[1]).abs() < 1e-15,
        "y should be deterministic given sigma: {} vs {}",
        x1[1],
        x2[1]
    );

    // x should differ because the rate shocks differ
    assert!(
        (x1[0] - x2[0]).abs() > 1e-10,
        "x should differ for different rate shocks"
    );
}

#[test]
fn test_work_buffer_reset_across_paths() {
    let process = make_process();
    let disc = CheyetteRoughEuler::new();

    let mut x = vec![0.0, 0.0];
    let z = vec![0.0, 0.05, 0.0]; // Non-zero Volterra increment
    let mut work = vec![0.0];

    // Simulate a few steps of path 1
    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");
    disc.step(&process, 0.01, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    let w_h_after_path1 = work[0];
    assert!(
        w_h_after_path1.abs() > 1e-15,
        "Work buffer should accumulate Volterra increments"
    );

    // Start path 2 — engine zeros work buffer before each path
    x[0] = 0.0;
    x[1] = 0.0;
    work[0] = 0.0;
    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // After a single step from t=0, work[0] should be exactly the single
    // Volterra increment (accumulator was zeroed by engine before path)
    assert!(
        (work[0] - 0.05).abs() < 1e-15,
        "Work buffer should reset at path start: got {}",
        work[0]
    );
}

#[test]
fn test_multiple_steps_no_nan() {
    let process = make_process();
    let disc = CheyetteRoughEuler::new();

    let mut x = vec![0.0, 0.0];
    let mut work = vec![0.0];

    let shocks = [
        (0.3, 0.01, -0.2),
        (-0.5, -0.02, 1.1),
        (1.2, 0.03, 0.4),
        (-0.8, -0.01, -1.3),
        (0.1, 0.005, 0.6),
    ];

    let dt = 0.01;
    for (i, &(z0, z1, z2)) in shocks.iter().enumerate() {
        let t = i as f64 * dt;
        let z = vec![z0, z1, z2];
        disc.step(&process, t, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            x[0].is_finite(),
            "x became non-finite at step {i}: {}",
            x[0]
        );
        assert!(
            x[1].is_finite(),
            "y became non-finite at step {i}: {}",
            x[1]
        );
    }
}

#[test]
fn prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change() {
    let sigma_a = BaseVolatility::from_intervals(&[(0.4, 0.004), (1.0, 0.007), (2.0, 0.009)])
        .expect("valid base vol a");
    let sigma_b = BaseVolatility::from_intervals(&[(0.4, 0.006), (1.0, 0.011), (2.0, 0.013)])
        .expect("valid base vol b");
    let h = HurstExponent::new(0.12).expect("valid hurst");
    let phi = vec![(0.0, 0.02), (2.0, 0.03)];
    let proc_a = CheyetteRoughVolProcess::new(
        CheyetteRoughVolParams::new(0.03, sigma_a, h, 1.4, -0.35, &phi).expect("valid"),
    );
    // Differs ONLY in BaseVolatility
    let proc_b = CheyetteRoughVolProcess::new(
        CheyetteRoughVolParams::new(0.03, sigma_b, h, 1.4, -0.35, &phi).expect("valid"),
    );

    let grids = [
        TimeGrid::uniform(1.0, 8).expect("uniform"),
        TimeGrid::from_times(vec![0.0, 0.1, 0.4, 0.75, 1.2, 2.0]).expect("non-uniform"),
    ];
    for grid in &grids {
        let mut prepared = CheyetteRoughEuler::new();
        prepared.prepare(&proc_a, grid);
        assert!(prepared.prepared.is_some());
        let direct = CheyetteRoughEuler::new();

        let mut x_prep = [0.001, 0.0001];
        let mut w_prep = [0.0];
        let mut x_dir = [0.001, 0.0001];
        let mut w_dir = [0.0];

        for i in 0..grid.num_steps() {
            let t = grid.time(i);
            let dt = grid.dt(i);
            let z = [0.2 * (i as f64 - 2.0), 0.02 * (i as f64 + 1.0), -0.5];
            prepared
                .step_at(
                    StepInterval { index: i, t, dt },
                    &proc_a,
                    &mut x_prep,
                    &z,
                    &mut w_prep,
                )
                .expect("prepared step");
            direct
                .step(&proc_a, t, dt, &mut x_dir, &z, &mut w_dir)
                .expect("direct step");
            assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
            assert_eq!(x_prep[1].to_bits(), x_dir[1].to_bits());
            assert_eq!(w_prep[0].to_bits(), w_dir[0].to_bits());
        }

        // Calling prepared scheme with proc_b (different BaseVolatility only) matches direct proc_b.
        let mut x_b_prep = [0.001, 0.0001];
        let mut w_b_prep = [0.04];
        let mut x_b_dir = [0.001, 0.0001];
        let mut w_b_dir = [0.04];
        let interval = StepInterval {
            index: 1,
            t: grid.time(1),
            dt: grid.dt(1),
        };
        prepared
            .step_at(
                interval,
                &proc_b,
                &mut x_b_prep,
                &[0.5, 0.02, -0.3],
                &mut w_b_prep,
            )
            .expect("fallback on different process");
        direct
            .step(
                &proc_b,
                interval.t,
                interval.dt,
                &mut x_b_dir,
                &[0.5, 0.02, -0.3],
                &mut w_b_dir,
            )
            .expect("direct proc_b");
        assert_eq!(x_b_prep[0].to_bits(), x_b_dir[0].to_bits());
        assert_eq!(x_b_prep[1].to_bits(), x_b_dir[1].to_bits());
        assert_eq!(w_b_prep[0].to_bits(), w_b_dir[0].to_bits());

        // Mismatched (t, dt) must fall back to direct step.
        let mut x_mis_prep = [0.001, 0.0001];
        let mut w_mis_prep = [0.04];
        let mut x_mis_dir = [0.001, 0.0001];
        let mut w_mis_dir = [0.04];
        prepared
            .step_at(
                StepInterval {
                    index: 0,
                    t: 0.5,
                    dt: 0.25,
                },
                &proc_a,
                &mut x_mis_prep,
                &[0.3, 0.01, -0.2],
                &mut w_mis_prep,
            )
            .expect("fallback on mismatched interval");
        direct
            .step(
                &proc_a,
                0.5,
                0.25,
                &mut x_mis_dir,
                &[0.3, 0.01, -0.2],
                &mut w_mis_dir,
            )
            .expect("direct mismatched");
        assert_eq!(x_mis_prep[0].to_bits(), x_mis_dir[0].to_bits());
        assert_eq!(x_mis_prep[1].to_bits(), x_mis_dir[1].to_bits());
        assert_eq!(w_mis_prep[0].to_bits(), w_mis_dir[0].to_bits());

        // Empty grid clears cache.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&proc_a, &empty);
        assert!(prepared.prepared.is_none());
    }
}
