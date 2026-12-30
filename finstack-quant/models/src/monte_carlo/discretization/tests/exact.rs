use super::super::super::process::gbm::{GbmParams, GbmProcess, MultiGbmProcess};
use super::*;

// Analytic GBM transitions evaluated offline with 60-digit Decimal.exp().
// Extreme inputs include a subnormal transition rounded to 7 binary64 units.

#[test]
fn exact_gbm_integrates_variance_before_rounding_extreme_annual_volatility() {
    use finstack_quant_core::math::time_grid::TimeGrid;
    // The integrated variance is one, although the annual variance overflows.
    let dt = 1e-310;
    let grid = TimeGrid::uniform(dt, 1).unwrap();
    let iv = StepInterval {
        index: 0,
        t: 0.,
        dt,
    };
    let params = GbmParams::new(0., 0., 1e155).unwrap();
    let multi = MultiGbmProcess::new(vec![params.clone()], None).unwrap();
    let single = GbmProcess::new(params);
    let mut one = ExactGbm::new();
    let mut many = ExactMultiGbm::new();
    for prepared in [false, true] {
        if prepared {
            one.prepare(&single, &grid);
            many.prepare(&multi, &grid);
        }
        let mut a = [100.];
        let mut b = a;
        one.step_at(iv, &single, &mut a, &[1.], &mut []).unwrap();
        many.step_at(iv, &multi, &mut b, &[1.], &mut []).unwrap();
        let expected = 164.87212707001282;
        for actual in [a[0], b[0]] {
            assert!((actual / expected - 1.).abs() < 1e-14);
        }
    }
    let mut state = [100.];
    assert!(
        one.step(&single, 0., 1., &mut state, &[1.], &mut [])
            .is_err()
    );
    assert_eq!(state, [100.]);
}

#[test]
fn test_exact_gbm_step() {
    let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
    let process = GbmProcess::new(params);
    let disc = ExactGbm::new();

    let mut x = vec![100.0];
    let z = vec![0.0]; // No shock
    let mut work = vec![];

    disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // With z=0, should get drift-only evolution
    // S(1) = 100 * exp((0.05 - 0.02 - 0.5*0.2²)*1.0 + 0) = 100 * exp(0.01)
    let expected = 101.0050167084168;
    assert!((x[0] - expected).abs() < 1e-10);
}

#[test]
fn test_exact_gbm_with_shock() {
    let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
    let process = GbmProcess::new(params);
    let disc = ExactGbm::new();

    let mut x = vec![100.0];
    let z = vec![1.0]; // +1 std dev shock
    let mut work = vec![];

    disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
        .expect("valid simulation step");

    // S(1) = 100 * exp((0.05 - 0.02 - 0.5*0.2²)*1.0 + 0.2*1.0*1.0)
    //      = 100 * exp(0.01 + 0.2) = 100 * exp(0.21)
    let expected = 123.36780599567433;
    assert!((x[0] - expected).abs() < 1e-10);
}

#[test]
fn test_exact_gbm_remains_finite_and_positive_for_extreme_shocks() {
    let cases = [
        (
            "five_sigma_down",
            0.20,
            0.0,
            1.0,
            1.0,
            1.0,
            -5.0,
            0.004991593906910216,
        ),
        (
            "five_sigma_up",
            -0.05,
            0.10,
            1.0,
            1_000.0,
            1.0,
            5.0,
            77478.46292526086,
        ),
        (
            "tiny_spot_low_vol",
            -0.02,
            0.01,
            0.01,
            1.0e-12,
            0.001,
            -5.0,
            9.98390108437831e-13,
        ),
    ];
    let disc = ExactGbm::new();

    for (name, rate, dividend_yield, volatility, spot, dt, shock, expected) in cases {
        let process = GbmProcess::new(
            GbmParams::new(rate, dividend_yield, volatility).expect("valid GBM parameters"),
        );
        let mut state = vec![spot];
        let mut work = vec![];

        disc.step(&process, 0.0, dt, &mut state, &[shock], &mut work)
            .expect("valid simulation step");

        assert!(
            (state[0] - expected).abs() < 1e-14 * expected,
            "{name}: exact GBM produced invalid state {}",
            state[0]
        );
    }
}

#[test]
fn test_exact_gbm_multiple_steps() {
    let params = GbmParams::new(0.05, 0.0, 0.2).unwrap();
    let process = GbmProcess::new(params);
    let disc = ExactGbm::new();

    let mut x = vec![100.0];
    let z_zero = vec![0.0];
    let mut work = vec![];

    // Take 10 steps of 0.1 each
    for _ in 0..10 {
        disc.step(&process, 0.0, 0.1, &mut x, &z_zero, &mut work)
            .expect("valid simulation step");
    }

    // Should equal single step of 1.0
    let mut x_single = vec![100.0];
    disc.step(&process, 0.0, 1.0, &mut x_single, &z_zero, &mut work)
        .expect("valid simulation step");

    assert!((x[0] - 103.04545339535169).abs() < 1e-12);
    assert!((x[0] - x_single[0]).abs() < 1e-10);
}

#[test]
fn exact_gbm_flat_schedule_matches_constant_drift() {
    // A schedule with M(t) = (r-q)*t reproduces the constant-drift step
    // exactly, so flat-curve pricing is unchanged by the schedule path.
    use super::super::super::process::gbm::DriftSchedule;
    use std::sync::Arc;

    let params = GbmParams::new(0.05, 0.02, 0.2).unwrap();
    let times = vec![0., 0.5, 1.];
    let cum = vec![0., 0.015, 0.03];
    let sched = Arc::new(DriftSchedule::new(times, cum).unwrap());

    let constant = GbmProcess::new(params.clone());
    let scheduled = GbmProcess::new(params).with_drift_schedule(sched);
    let disc = ExactGbm::new();

    let z = vec![0.7];
    let mut work = vec![];
    for &(t, dt) in &[(0.0, 0.5), (0.5, 0.5)] {
        let mut xc = vec![100.0];
        let mut xs = vec![100.0];
        disc.step(&constant, t, dt, &mut xc, &z, &mut work)
            .expect("valid simulation step");
        disc.step(&scheduled, t, dt, &mut xs, &z, &mut work)
            .expect("valid simulation step");
        assert!((xs[0] - 110.95948507440804).abs() < 1e-12);
        assert!(
            (xc[0] - xs[0]).abs() < 1e-12,
            "flat M(t)=(r-q)t schedule must match constant drift at t={t}"
        );
    }
}

#[test]
fn exact_gbm_front_loaded_schedule_shifts_intermediate_step() {
    // A front-loaded drift schedule (same terminal M, more drift early)
    // lifts the first-step spot above the constant-drift level, while the
    // matched terminal M leaves S(T) unchanged.
    use super::super::super::process::gbm::DriftSchedule;
    use std::sync::Arc;

    let params = GbmParams::new(0.04, 0.0, 0.2).unwrap();
    // Constant: M(1) = 0.04. Front-loaded: same M(1) but 0.03 by t = 0.5.
    let sched = Arc::new(DriftSchedule::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.03, 0.04]).unwrap());
    let constant = GbmProcess::new(params.clone());
    let scheduled = GbmProcess::new(params).with_drift_schedule(sched);
    let disc = ExactGbm::new();

    let z = vec![0.0]; // drift-only
    let mut work = vec![];

    let mut xc = vec![100.0];
    let mut xs = vec![100.0];
    disc.step(&constant, 0.0, 0.5, &mut xc, &z, &mut work)
        .expect("valid simulation step");
    disc.step(&scheduled, 0.0, 0.5, &mut xs, &z, &mut work)
        .expect("valid simulation step");
    assert!((xc[0] - 101.0050167084168).abs() < 1e-12);
    assert!((xs[0] - 102.02013400267558).abs() < 1e-12);
    assert!(
        xs[0] > xc[0],
        "front-loaded schedule must lift the first-step spot: {} vs {}",
        xs[0],
        xc[0]
    );

    disc.step(&constant, 0.5, 0.5, &mut xc, &z, &mut work)
        .expect("valid simulation step");
    disc.step(&scheduled, 0.5, 0.5, &mut xs, &z, &mut work)
        .expect("valid simulation step");
    assert!((xs[0] - 102.02013400267558).abs() < 1e-12);
    assert!(
        (xc[0] - xs[0]).abs() < 1e-12,
        "equal terminal M(1) must give equal S(1): {} vs {}",
        xc[0],
        xs[0]
    );
}

#[test]
fn exact_gbm_preserves_representable_spots_for_extreme_growth_factors() {
    use finstack_quant_core::math::time_grid::TimeGrid;
    let grid = TimeGrid::uniform(1.0, 1).unwrap();
    for (spot, rate, expected) in [
        (1e307, -744., 7.671944704179979e-17),
        (1e-307, 744., 1.303450479061926e16),
    ] {
        let process = GbmProcess::new(GbmParams::new(0.0, -rate, 0.0).unwrap());
        let mut disc = ExactGbm::new();
        let mut direct = [spot];
        disc.step(&process, 0.0, 1.0, &mut direct, &[0.0], &mut [])
            .unwrap();
        let mut prepared = [spot];
        disc.prepare(&process, &grid);
        disc.step_at(
            StepInterval {
                index: 0,
                t: 0.0,
                dt: 1.0,
            },
            &process,
            &mut prepared,
            &[0.0],
            &mut [],
        )
        .unwrap();
        assert!((direct[0] / expected - 1.0).abs() < 1e-13);
        assert_eq!(prepared, direct);
    }
}

#[test]
fn prepared_carry_stops_at_the_stored_endpoint() {
    use super::super::super::process::gbm::DriftSchedule;
    use finstack_quant_core::math::time_grid::TimeGrid;
    let end = 0.29_f64;
    let schedule = DriftSchedule::new(vec![0.0, end, end.next_up()], vec![0.0, 0.0, 0.25]).unwrap();
    let process = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.0).unwrap())
        .with_drift_schedule(std::sync::Arc::new(schedule));
    let grid = TimeGrid::from_times(vec![0.0, 0.03, end]).unwrap();
    let mut disc = ExactGbm::new();
    disc.prepare(&process, &grid);
    let mut spot = [100.0];
    disc.step_at(
        StepInterval {
            index: 1,
            t: grid.get_time(1).unwrap(),
            dt: grid.get_dt(1).unwrap(),
        },
        &process,
        &mut spot,
        &[0.0],
        &mut [],
    )
    .unwrap();
    assert_eq!(spot[0], 100.0);
}

#[test]
fn exact_gbm_prepared_step_at_matches_inline_bit_for_bit() {
    use super::super::super::process::gbm::DriftSchedule;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use std::sync::Arc;

    let params = GbmParams::new(0.04, 0.01, 0.25).unwrap();
    let sched = Arc::new(
        DriftSchedule::new(vec![0.0, 0.25, 0.7, 1.0], vec![0.0, 0.01, 0.025, 0.03]).unwrap(),
    );
    let process = GbmProcess::new(params).with_drift_schedule(sched);
    let grid = TimeGrid::from_times(vec![0.0, 0.15, 0.25, 0.6, 1.0]).unwrap();

    let inline = ExactGbm::new();
    let mut prepared = ExactGbm::new();
    prepared.prepare(&process, &grid);

    let shocks = [-1.2, 0.4, 2.1, -0.3];
    let mut x_inline = vec![100.0];
    let mut x_prepared = vec![100.0];
    let mut work = vec![];
    for (index, &shock) in shocks.iter().enumerate() {
        let t = grid.get_time(index).unwrap();
        let dt = grid.get_dt(index).unwrap();
        inline
            .step(&process, t, dt, &mut x_inline, &[shock], &mut work)
            .expect("inline step");
        prepared
            .step_at(
                StepInterval { index, t, dt },
                &process,
                &mut x_prepared,
                &[shock],
                &mut work,
            )
            .expect("prepared step");
        assert_eq!(x_prepared[0].to_bits(), x_inline[0].to_bits());
    }

    // Mismatched (t, dt) must fall back to inline computation bit-for-bit.
    let mut x_fallback = vec![100.0];
    let mut x_ref = vec![100.0];
    inline
        .step(&process, 0.2, 0.33, &mut x_ref, &[0.5], &mut work)
        .expect("inline fallback ref");
    prepared
        .step_at(
            StepInterval {
                index: 0,
                t: 0.2,
                dt: 0.33,
            },
            &process,
            &mut x_fallback,
            &[0.5],
            &mut work,
        )
        .expect("prepared fallback");
    assert_eq!(x_fallback[0].to_bits(), x_ref[0].to_bits());
}

#[test]
fn exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache() {
    use super::super::super::process::gbm::DriftSchedule;
    use finstack_quant_core::math::time_grid::TimeGrid;
    use std::sync::Arc;

    let params = GbmParams::new(0.04, 0.01, 0.25).unwrap();
    let sched = Arc::new(
        DriftSchedule::new(vec![0.0, 0.25, 0.7, 1.0], vec![0.0, 0.01, 0.025, 0.03]).unwrap(),
    );
    let process = GbmProcess::new(params).with_drift_schedule(sched);
    let grid = TimeGrid::from_times(vec![0.0, 0.15, 0.25, 0.6, 1.0]).unwrap();

    let inline = ExactGbm::new();
    let mut prepared = ExactGbm::new();
    prepared.prepare(&process, &grid);

    let other = GbmProcess::new(GbmParams::new(0.12, 0.0, 0.65).unwrap());
    let rescheduled = process.clone().with_drift_schedule(Arc::new(
        DriftSchedule::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.09, 0.14]).unwrap(),
    ));
    let iv0 = StepInterval {
        index: 0,
        t: grid.get_time(0).unwrap(),
        dt: grid.get_dt(0).unwrap(),
    };
    let mut work = vec![];
    for swapped in [&other, &rescheduled] {
        let mut x_swapped = vec![100.0];
        let mut x_expected = vec![100.0];
        prepared
            .step_at(iv0, swapped, &mut x_swapped, &[0.9], &mut work)
            .expect("swapped process fallback");
        inline
            .step(swapped, iv0.t, iv0.dt, &mut x_expected, &[0.9], &mut work)
            .expect("direct swapped ref");
        assert_eq!(x_swapped[0].to_bits(), x_expected[0].to_bits());
    }

    // Empty-grid prepare clears cached steps and process identity.
    let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
    prepared.prepare(&process, &empty);
    assert!(prepared.prepared.is_none());
}

#[test]
fn test_exact_multi_gbm_preserves_zero_and_evolves_small_positive_state() {
    let params = vec![
        GbmParams::new(0.05, 0.02, 0.2).unwrap(),
        GbmParams::new(0.05, 0.03, 0.3).unwrap(),
    ];
    let process = MultiGbmProcess::new(params, None).unwrap();
    let disc = ExactMultiGbm::new();

    let small_positive = 1e-300;
    let mut x = vec![0.0, small_positive];
    let z = vec![0.0, 0.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
        .expect("valid simulation step");

    let expected = 9.753099120283327e-301;
    assert_eq!(x[0], 0.0);
    assert!(x[0].is_finite());
    assert!(x[1].is_finite());
    assert!((x[1] - expected).abs() < 1e-312);
}

#[test]
fn exact_multi_gbm_rejects_underflow_of_positive_spot() {
    let params = vec![
        GbmParams::new(0.05, 0.02, 0.2).unwrap(),
        GbmParams::new(0.05, 0.03, 0.3).unwrap(),
    ];
    let process = MultiGbmProcess::new(params, None).unwrap();
    let disc = ExactMultiGbm::new();

    let smallest_subnormal = f64::from_bits(1);
    let mut x = vec![0.0, smallest_subnormal];
    let z = vec![0.0, -3.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    assert!(
        disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
            .is_err()
    );
    assert_eq!(x, [0.0, smallest_subnormal]);
}

#[test]
fn test_exact_multi_gbm_recovers_mixed_underflow_coefficients() {
    let params = vec![
        GbmParams::new(0.05, 0.02, 0.2).unwrap(),
        GbmParams::new(0.05, 0.03, 1.5).unwrap(),
    ];
    let process = MultiGbmProcess::new(params, None).unwrap();
    let disc = ExactMultiGbm::new();

    let smallest_subnormal = f64::from_bits(1);
    let mut x = vec![0.0, smallest_subnormal];
    let z = vec![0.0, 2.0];
    let mut work = vec![0.0; disc.work_size(&process)];

    disc.step(&process, 0.0, 1.0, &mut x, &z, &mut work)
        .expect("valid simulation step");

    let expected = f64::from_bits(7);
    assert_eq!(x[0], 0.0);
    assert_eq!(x[1], expected);
    assert!(x[1] > smallest_subnormal);
}

#[test]
fn test_exact_multi_gbm_prepared_step_at_and_fallback() {
    let params = vec![
        GbmParams::new(0.05, 0.02, 0.2).unwrap(),
        GbmParams::new(0.05, 0.03, 0.35).unwrap(),
        GbmParams::new(0.04, 0.01, 0.15).unwrap(),
    ];
    let process = MultiGbmProcess::new(params, None).unwrap();
    let grid =
        finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 12).expect("uniform grid");

    let mut prepared = ExactMultiGbm::new();
    assert_eq!(prepared.work_size(&process), 15);
    prepared.prepare(&process, &grid);
    assert_eq!(prepared.work_size(&process), 0);

    let direct = ExactMultiGbm::new();
    let mut x_prep = [100.0, 50.0, 0.0];
    let mut x_dir = x_prep;
    let mut work_dir = vec![0.0; direct.work_size(&process)];
    for i in 0..grid.get_num_steps() {
        let z = [0.3, -0.7, 1.1];
        let iv = StepInterval {
            index: i,
            t: grid.get_time(i).unwrap(),
            dt: grid.get_dt(i).unwrap(),
        };
        prepared
            .step_at(iv, &process, &mut x_prep, &z, &mut [])
            .expect("prepared multi-gbm step_at");
        direct
            .step(&process, iv.t, iv.dt, &mut x_dir, &z, &mut work_dir)
            .expect("direct multi-gbm step");
        for k in 0..3 {
            assert!((x_prep[k] - x_dir[k]).abs() <= 1e-12 * x_dir[k].abs().max(1.0));
        }
    }

    // Off-grid interval with empty work slice must fall back safely without panicking.
    let mut x_fb = [100.0, 50.0, 75.0];
    let mut x_ref = x_fb;
    prepared
        .step_at(
            StepInterval {
                index: 0,
                t: 0.25,
                dt: 0.33,
            },
            &process,
            &mut x_fb,
            &[0.5, -0.2, 0.8],
            &mut [],
        )
        .expect("fallback with empty work");
    direct
        .step(
            &process,
            0.25,
            0.33,
            &mut x_ref,
            &[0.5, -0.2, 0.8],
            &mut work_dir,
        )
        .expect("direct ref");
    for k in 0..3 {
        assert_eq!(x_fb[k].to_bits(), x_ref[k].to_bits());
    }
}

#[test]
fn test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache() {
    let params = vec![
        GbmParams::new(0.05, 0.02, 0.2).unwrap(),
        GbmParams::new(0.05, 0.03, 0.35).unwrap(),
        GbmParams::new(0.04, 0.01, 0.15).unwrap(),
    ];
    let process = MultiGbmProcess::new(params, None).unwrap();
    let grid =
        finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 12).expect("uniform grid");
    let direct = ExactMultiGbm::new();
    let mut prepared = ExactMultiGbm::new();
    prepared.prepare(&process, &grid);
    assert_eq!(prepared.work_size(&process), 0);

    // Same-dim, same-grid MultiGbmProcess swap must invalidate cache and match direct step.
    let other_params = vec![
        GbmParams::new(0.15, 0.0, 0.80).unwrap(),
        GbmParams::new(0.01, 0.04, 0.05).unwrap(),
        GbmParams::new(0.09, 0.02, 0.55).unwrap(),
    ];
    let other_process = MultiGbmProcess::new(other_params, None).unwrap();
    assert_eq!(prepared.work_size(&other_process), 15);
    let iv0 = StepInterval {
        index: 0,
        t: grid.get_time(0).unwrap(),
        dt: grid.get_dt(0).unwrap(),
    };
    let mut x_swap = [100.0, 50.0, 75.0];
    let mut x_swap_ref = x_swap;
    let mut work_other = vec![0.0; direct.work_size(&other_process)];
    prepared
        .step_at(iv0, &other_process, &mut x_swap, &[1.5, -1.2, 0.6], &mut [])
        .expect("swapped multi-gbm step_at");
    direct
        .step(
            &other_process,
            iv0.t,
            iv0.dt,
            &mut x_swap_ref,
            &[1.5, -1.2, 0.6],
            &mut work_other,
        )
        .expect("direct other ref");
    for k in 0..3 {
        assert_eq!(x_swap[k].to_bits(), x_swap_ref[k].to_bits());
    }

    // Cross-type 1D MultiGbmProcess -> GbmProcess swap must invalidate cache cleanly.
    let one_d_multi =
        MultiGbmProcess::new(vec![GbmParams::new(0.02, 0.0, 0.05).unwrap()], None).unwrap();
    let one_d_gbm = GbmProcess::new(GbmParams::new(0.12, 0.01, 0.60).unwrap());
    let mut cross = ExactMultiGbm::new();
    cross.prepare(&one_d_multi, &grid);
    assert_eq!(cross.work_size(&one_d_multi), 0);
    assert_eq!(cross.work_size(&one_d_gbm), 5);
    let mut x_cross = [100.0];
    let mut x_cross_ref = [100.0];
    let mut work_1d = vec![0.0; 5];
    cross
        .step_at(iv0, &one_d_gbm, &mut x_cross, &[1.3], &mut [])
        .expect("cross-type step_at");
    direct
        .step(
            &one_d_gbm,
            iv0.t,
            iv0.dt,
            &mut x_cross_ref,
            &[1.3],
            &mut work_1d,
        )
        .expect("cross-type direct");
    assert_eq!(x_cross[0].to_bits(), x_cross_ref[0].to_bits());

    assert!((x_cross[0] - 124.52462128012384).abs() < 1e-12);
    // The production one-factor process also exercises a cold cache and
    // a same-dimension parameter change without a synthetic diffusion.
    let first = GbmProcess::new(GbmParams::new(0.02, 0., 0.10).unwrap());
    let second = GbmProcess::new(GbmParams::new(0.15, 0., 0.70).unwrap());
    let mut disc = ExactMultiGbm::new();
    assert!(disc.prepared.is_none());
    assert_eq!(disc.work_size(&first), 5);
    let mut cold = [100.];
    disc.step_at(iv0, &second, &mut cold, &[0.9], &mut [])
        .unwrap();
    assert!((cold[0] - 118.99944796083112).abs() < 1e-12);
    disc.prepare(&first, &grid);
    assert_eq!(disc.work_size(&second), 5);
    let mut swapped = [100.];
    disc.step_at(iv0, &second, &mut swapped, &[0.9], &mut [])
        .unwrap();
    assert_eq!(swapped, cold);

    // Empty-grid prepare must clear ExactMultiGbm's prepared cache.
    let empty =
        finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0.0]).expect("empty grid");
    prepared.prepare(&process, &empty);
    assert!(prepared.prepared.is_none());
    assert_eq!(prepared.work_size(&process), 15);
}
