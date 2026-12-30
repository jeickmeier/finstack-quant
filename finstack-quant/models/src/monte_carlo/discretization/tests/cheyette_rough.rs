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
    let dt = 0.01;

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

    // Python math, left-point Euler, compensated lognormal variance,
    // correlation -.30. Work holds the end-of-step Volterra level.
    assert!((x[0] - 0.0012275065784670717).abs() < 1e-14);
    assert!((x[1] - 0.00010004900244892735).abs() < 1e-14);
    assert!((work[0] - 0.035).abs() < 1e-15);
}

#[test]
fn volatility_level_controls_both_rate_and_accumulated_variance() {
    let process = make_process();
    let disc = CheyetteRoughEuler::new();
    // Python math, compensated variance at t=.5 with two initial driver levels.
    for (level, rate, variance) in [
        (0.0, 0.0012111942147762737, 0.00010003388696269671),
        (0.03, 0.001215984017824926, 0.00010003820837866296),
    ] {
        let mut state = [0.001, 0.0001];
        let mut work = [level];
        disc.step(
            &process,
            0.5,
            0.01,
            &mut state,
            &[0.5, 0.0, -0.7],
            &mut work,
        )
        .unwrap();
        assert!((state[0] - rate).abs() < 1e-14);
        assert!((state[1] - variance).abs() < 1e-14);
        assert_eq!(work, [level]);
    }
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

    assert!((x1[0] - 0.0012143754274454225).abs() < 1e-14);
    assert!((x1[1] - 0.00010003674624638995).abs() < 1e-14);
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
    assert!((x1[1] - 0.00010003674624638995).abs() < 1e-14);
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

        for i in 0..grid.get_num_steps() {
            let t = grid.get_time(i).unwrap();
            let dt = grid.get_dt(i).unwrap();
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
            t: grid.get_time(1).unwrap(),
            dt: grid.get_dt(1).unwrap(),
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
