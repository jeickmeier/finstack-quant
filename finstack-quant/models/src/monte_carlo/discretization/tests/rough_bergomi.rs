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

    let s0 = 100.0;
    let dt = 0.01_f64;
    // Start mid-grid so the left-endpoint variance uses a non-zero time
    // and a non-zero accumulated Volterra level.
    let t = 0.5_f64;

    let z_indep = 0.5;
    let d_y = 0.02; // RL Volterra increment ΔỸ for this step
    let z_drive = -0.3; // unit-variance driving Brownian normal Z̃
    let y_t = 0.03_f64; // Volterra level Ỹ_t accumulated before this step

    let mut x = vec![s0];
    let z = vec![z_indep, d_y, z_drive];
    let mut work = vec![y_t];

    disc.step(&process, t, dt, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // Python math, compensated Bergomi log variance at the left endpoint.
    assert!((x[0] - 100.4844541470265).abs() < 1e-12);
    assert!((work[0] - 0.05).abs() < 1e-15);
}

#[test]
fn variance_history_controls_the_spot_step() {
    let process = make_process();
    let disc = RoughBergomiEuler::new();
    // Analytic log-spot transitions for zero and nonzero initial history.
    for (level, expected) in [(0.0, 100.47177770460438), (0.03, 100.4844541470265)] {
        let mut state = [100.0];
        let mut work = [level];
        disc.step(&process, 0.5, 0.01, &mut state, &[0.5, 0., -0.3], &mut work)
            .unwrap();
        assert!((state[0] - expected).abs() < 1e-12);
        assert_eq!(work, [level]);
    }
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

        for i in 0..grid.get_num_steps() {
            let t = grid.get_time(i).unwrap();
            let dt = grid.get_dt(i).unwrap();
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

#[test]
fn prepared_grid_uses_the_next_forward_variance_at_an_interval_boundary()
-> finstack_quant_core::Result<()> {
    // CORE-MARKET-17. Independent 60-digit Decimal log-Euler solution
    // with H=0.5, eta=1, zero carry and zero innovations. Left variances
    // are 0.04 and 0.12 exp(-0.125), both in variance per model year.
    let xi = ForwardVarianceCurve::from_intervals(&[(0.25, 0.04), (1.0, 0.12)])?;
    let params = RoughBergomiParams::new(0.0, 0.0, HurstExponent::new(0.5)?, 1.0, 0.0, xi)?;
    let process = RoughBergomiProcess::new(params);
    let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0.0, 0.25, 1.0])?;
    let mut disc = RoughBergomiEuler::new();
    disc.prepare(&process, &grid);
    let mut state = [100.0];
    let mut history = [0.0];
    for (index, expected) in [(0, 99.50124791926824), (1, 95.6272503911281)] {
        disc.step_at(
            StepInterval {
                index,
                t: grid.get_time(index)?,
                dt: grid.get_dt(index)?,
            },
            &process,
            &mut state,
            &[0.0; 3],
            &mut history,
        )?;
        assert!((state[0] - expected).abs() < 1e-12);
    }
    Ok(())
}
