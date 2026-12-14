use super::super::super::process::rough_bergomi::{RoughBergomiParams, RoughBergomiProcess};
use super::*;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;

fn make_process() -> RoughBergomiProcess {
    let xi = ForwardVarianceCurve::flat(0.04).expect("valid flat curve");
    let hurst = HurstExponent::new(0.1).expect("valid hurst");
    let params = RoughBergomiParams::new(0.05, 0.02, hurst, 1.9, -0.9, xi).expect("valid");
    RoughBergomiProcess::new(params)
}

#[test]
fn zero_variance_preserves_history_and_checked_time_domain() {
    let xi = ForwardVarianceCurve::from_intervals(&[(1.0, 0.0), (2.0, 0.04)]).unwrap();
    let params =
        RoughBergomiParams::new(0.0, 0.0, HurstExponent::new(0.1).unwrap(), 1.0, 0.0, xi).unwrap();
    let process = RoughBergomiProcess::new(params);
    let mut state = [100.0];
    let mut history = [1000.0];
    let noise = [0.0, -1000.0, 0.0];
    RoughBergomiEuler::new()
        .step(&process, 0.5, 0.5, &mut state, &noise, &mut history)
        .unwrap();
    assert_eq!(state, [100.0]);
    assert_eq!(history, [0.0]);
    assert!(
        RoughBergomiEuler::new()
            .step(&process, -1.0, 1.0, &mut state, &noise, &mut history)
            .is_err()
    );
    RoughBergomiEuler::new()
        .step(&process, 1.0, 1.0, &mut state, &[0.0; 3], &mut history)
        .unwrap();
    assert!(state[0] < 100.0);
}

#[test]
fn test_single_step_zero_shocks() {
    let process = make_process();
    let disc = RoughBergomiEuler::new();

    let mut x = vec![100.0];
    let z = vec![0.0, 0.0, 0.0]; // No shocks: indep, ΔỸ, driving normal
    let mut work = vec![0.0];

    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // Spot should remain close to initial with small drift
    assert!(x[0] > 0.0, "Spot must remain positive");
    assert!(
        (x[0] - 100.0).abs() < 5.0,
        "Spot should stay near 100 with zero shocks: got {}",
        x[0]
    );
}

#[test]
fn test_single_step_deterministic() {
    let process = make_process();
    let disc = RoughBergomiEuler::new();
    let params = process.params();

    let s0 = 100.0;
    let dt = 0.01_f64;
    // Start mid-grid so the left-endpoint variance uses a non-zero time
    // and a non-zero accumulated Volterra level.
    let t = 0.5_f64;
    let h = params.hurst.get_value();
    let eta = params.eta;
    let r = params.r;
    let q = params.q;
    let rho = params.rho;

    let z_indep = 0.5;
    let d_y = 0.02; // RL Volterra increment ΔỸ for this step
    let z_drive = -0.3; // unit-variance driving Brownian normal Z̃
    let y_t = 0.03_f64; // Volterra level Ỹ_t accumulated before this step

    let mut x = vec![s0];
    let z = vec![z_indep, d_y, z_drive];
    let mut work = vec![y_t];

    disc.step(&process, t, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // Manually compute expected result: the spot step uses the LEFT-endpoint
    // variance V_t built from Ỹ_t (before ΔỸ) with convexity at time t.
    let two_h = 2.0 * h;
    let exponent = eta * y_t - 0.5 * eta * eta * t.powf(two_h);
    let v = (params.xi.get_value(t).unwrap() * exponent.exp()).max(0.0);

    // Spot–vol correlation uses the driving normal directly (no dt^H scale).
    let z_corr = rho * z_drive + (1.0 - rho * rho).max(0.0).sqrt() * z_indep;

    let drift = (r - q - 0.5 * v) * dt;
    let diff = v.sqrt() * dt.sqrt() * z_corr;
    let expected = s0 * (drift + diff).exp();

    assert!(
        (x[0] - expected).abs() < 1e-12,
        "Single step mismatch: got {}, expected {}",
        x[0],
        expected
    );
    // The Volterra accumulator advances to Ỹ_{t+dt} = Ỹ_t + ΔỸ.
    assert!(
        (work[0] - (y_t + d_y)).abs() < 1e-15,
        "work[0] should accumulate to Ỹ_t + ΔỸ"
    );
}

#[test]
fn test_variance_reconstruction() {
    let xi = ForwardVarianceCurve::flat(0.04).expect("valid flat curve");
    let h = 0.1_f64;
    let eta = 1.9_f64;
    let t = 0.5_f64;
    let w_h = 0.03_f64;

    // V_t = ξ₀(t) exp(η Ỹ_t − ½ η² t^{2H})
    let two_h = 2.0 * h;
    let exponent = eta * w_h - 0.5 * eta * eta * t.powf(two_h);
    let v = xi.get_value(t).unwrap() * exponent.exp();

    // With flat ξ₀ = 0.04 and small w_h, variance should be positive
    assert!(v > 0.0, "Reconstructed variance should be positive: {v}");

    // With zero accumulation, variance should equal ξ₀(t) * exp(-½η²t^{2H})
    let exponent_zero = -0.5 * eta * eta * t.powf(two_h);
    let v_zero = xi.get_value(t).unwrap() * exponent_zero.exp();
    assert!(v_zero > 0.0);
    assert!(
        v_zero < 0.04,
        "Variance should be below flat level due to convexity correction"
    );
}

#[test]
fn test_work_buffer_reset_across_paths() {
    let process = make_process();
    let disc = RoughBergomiEuler::new();

    let mut x = vec![100.0];
    let z = vec![0.0, 0.05, 0.0]; // Non-zero RL Volterra increment ΔỸ
    let mut work = vec![0.0];

    // Simulate a few steps of path 1
    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");
    disc.step(&process, 0.01, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    let w_h_after_path1 = work[0];
    assert!(
        w_h_after_path1.abs() > 1e-15,
        "Work buffer should accumulate RL Volterra increments"
    );

    // Start path 2 — engine zeros work buffer before each path
    x[0] = 100.0;
    work[0] = 0.0;
    disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // After a single step from t=0, work[0] should be exactly the single
    // RL Volterra increment (accumulator was zeroed by engine before path)
    assert!(
        (work[0] - 0.05).abs() < 1e-15,
        "Work buffer should reset at path start: got {}",
        work[0]
    );
}

#[test]
fn test_spot_stays_positive_under_large_shocks() {
    let process = make_process();
    let disc = RoughBergomiEuler::new();

    for &z_val in &[-3.0, -2.0, 2.0, 3.0] {
        let mut x = vec![100.0];
        // indep spot shock, RL Volterra increment, driving normal.
        let z = vec![z_val, z_val * 0.1, z_val];
        let mut work = vec![0.0];

        disc.step(&process, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            x[0] > 0.0,
            "Spot must remain positive with z={z_val}: got {}",
            x[0]
        );
    }
}

#[test]
fn prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change() {
    let xi_a = ForwardVarianceCurve::from_intervals(&[(0.4, 0.0), (1.0, 0.05), (2.0, 0.09)])
        .expect("valid interval curve");
    let xi_b = ForwardVarianceCurve::from_intervals(&[(0.4, 0.02), (1.0, 0.08), (2.0, 0.12)])
        .expect("valid interval curve");
    let h = HurstExponent::new(0.12).expect("valid hurst");
    let proc_a = RoughBergomiProcess::new(
        RoughBergomiParams::new(0.04, 0.01, h, 1.7, -0.75, xi_a).expect("valid"),
    );
    // Differs ONLY in ForwardVarianceCurve
    let proc_b = RoughBergomiProcess::new(
        RoughBergomiParams::new(0.04, 0.01, h, 1.7, -0.75, xi_b).expect("valid"),
    );

    let grids = [
        TimeGrid::uniform(1.0, 8).expect("uniform"),
        TimeGrid::from_times(vec![0.0, 0.1, 0.4, 0.75, 1.2, 2.0]).expect("non-uniform"),
    ];
    for grid in &grids {
        let mut prepared = RoughBergomiEuler::new();
        prepared.prepare(&proc_a, grid);
        assert!(prepared.prepared.is_some());
        let direct = RoughBergomiEuler::new();

        let mut x_prep = [100.0];
        let mut w_prep = [0.0];
        let mut x_dir = [100.0];
        let mut w_dir = [0.0];

        for i in 0..grid.num_steps() {
            let t = grid.time(i);
            let dt = grid.dt(i);
            let z = [0.25 * (i as f64 - 2.0), 0.03 * (i as f64 + 1.0), -0.4];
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
            assert_eq!(w_prep[0].to_bits(), w_dir[0].to_bits());
        }

        // Calling prepared scheme with proc_b (different curve only) must match direct proc_b.
        let mut x_b_prep = [100.0];
        let mut w_b_prep = [0.05];
        let mut x_b_dir = [100.0];
        let mut w_b_dir = [0.05];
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
        assert_eq!(w_b_prep[0].to_bits(), w_b_dir[0].to_bits());

        // Mismatched (t, dt) must fall back to direct step.
        let mut x_mis_prep = [100.0];
        let mut w_mis_prep = [0.05];
        let mut x_mis_dir = [100.0];
        let mut w_mis_dir = [0.05];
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
        assert_eq!(w_mis_prep[0].to_bits(), w_mis_dir[0].to_bits());

        // Empty grid clears cache.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&proc_a, &empty);
        assert!(prepared.prepared.is_none());
    }
}
