use super::super::tree_framework::{LatticeSpread, NodeClaim, NodeState, TreeValuator};

use finstack_quant_core::Result;

use super::*;
use finstack_quant_cashflows::builder::RateControls;

fn unbounded_rate_controls() -> RateControls {
    RateControls {
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
    }
}

use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;

// Offline decimal market data, one tuple per scenario containing ACT-year
// coordinates, discounts, local integrated hazards and recovery. The sloped cases use
// log-linear interpolation of the USD-OIS factors below and 2.5%, 3%, 3.5%
// hazard through years 2, 5 and 10. Other pairs of continuous rates and
// intensities are affine and conditional (3%, 2%), states (3%, 0.2%),
// antithetic (2.5%, 1.5%), band (3.5%, 2.5%) and near_zero (1e-6, 1e-8).
fn market(scenario: &str) -> RatesCreditCalibrationTargets {
    type Inputs = (Vec<f64>, Vec<f64>, Vec<f64>, f64);
    let mut cases: std::collections::HashMap<String, Inputs> =
        serde_json::from_str(include_str!("calibration_inputs.json")).expect("reference markets");
    let (times, discount_factors, integrated_hazards, recovery_rate) =
        cases.remove(scenario).expect("specified market");
    RatesCreditCalibrationTargets {
        times,
        discount_factors,
        integrated_hazards,
        recovery_rate,
    }
}

/// The default config is deterministic in both factors, so
/// `..Default::default()` construction can never silently price
/// optionality the caller did not request.
#[test]
fn default_config_is_deterministic_in_both_factors() {
    let cfg = RatesCreditConfig::default();
    assert_eq!(cfg.rate_vol, 0.0);
    assert_eq!(cfg.hazard_vol, 0.0);
    assert_eq!(cfg.correlation, None);
    assert_eq!(cfg.rate_mean_reversion, 0.0);
    assert_eq!(cfg.hazard_mean_reversion, 0.0);
}

#[test]
fn calibrated_factors_retain_one_affine_descriptor_per_step() {
    let steps = 64;
    let targets = market("affine");
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        correlation: Some(0.0),
        steps,
        rate_vol: 0.01,
        hazard_vol: 0.005,
        ..Default::default()
    });
    tree.calibrate(&targets).expect("calibrate affine rows");

    assert_eq!(tree.calibrated_rates.len(), steps + 1);
    assert_eq!(tree.calibrated_hazards.len(), steps + 1);
    // Independent active-set fit of floored Ho-Lee slices. Each row holds
    // the first and last short rates and last raw hazard. Allow the hazard
    // solver's 1e-12 survival residual over a 0.15625 year interval.
    let rows: Vec<[f64; 3]> = serde_json::from_str(include_str!("affine_nodes.json")).unwrap();
    assert_eq!(rows.len(), 65);
    for (step, [first, last, hazard]) in rows.into_iter().take(steps).enumerate() {
        let rate_row = tree.calibrated_rates[step];
        let hazard_row = tree.calibrated_hazards[step];
        assert_eq!(rate_row.nodes, step + 1);
        assert_eq!(hazard_row.nodes, step + 1);
        assert_eq!(tree.rate_at_node(step, 0).unwrap(), rate_row.anchor);
        assert!((tree.rate_at_node(step, 0).unwrap() - first).abs() < 1e-12);
        assert!((tree.rate_at_node(step, step).unwrap() - last).abs() < 1e-12);
        assert!((tree.hazard_at_node(step, step).unwrap() - hazard).abs() < 2e-11);
    }
}

#[test]
fn explicit_conditional_targets_define_levels_and_horizon() {
    let steps = 8;
    let targets = market("conditional");
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        ..Default::default()
    });
    tree.calibrate(&targets)
        .expect("explicit targets calibrate");

    assert_eq!(tree.time_grid().expect("grid"), targets.times);
    assert!((tree.rate_at_node(0, 0).expect("rate") - 0.03).abs() < 1e-12);
    assert!((tree.hazard_at_node(0, 0).expect("hazard") - 0.02).abs() < 1e-12);
    assert_eq!(tree.recovery_rate(), 0.35);
}

#[test]
fn calibration_rejects_origin_and_grid_ambiguity() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        ..Default::default()
    });
    let valid = RatesCreditCalibrationTargets {
        times: vec![0.0, 0.5, 1.0],
        discount_factors: vec![1.0, 0.98, 0.95],
        integrated_hazards: vec![0.01, 0.02],
        recovery_rate: 0.4,
    };

    let mut shifted_origin = valid.clone();
    shifted_origin.discount_factors[0] = 0.99;
    assert!(tree.calibrate(&shifted_origin).is_err());

    let mut uneven = valid.clone();
    uneven.times[1] = 0.4;
    assert!(tree.calibrate(&uneven).is_err());

    uneven.times[1] = 0.5_f64.next_up();
    assert!(tree.calibrate(&uneven).is_err());

    let mut increasing_survival = valid;
    increasing_survival.integrated_hazards[1] = -0.01;
    assert!(tree.calibrate(&increasing_survival).is_err());
}

#[test]
fn calibration_distinguishes_flat_and_tiny_positive_hazard() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 3,
        hazard_vol: 0.05,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0, 3.0],
        discount_factors: vec![1.0, 1.02, 0.98, 0.97],
        integrated_hazards: vec![0.02, 0.0, 8.673_617_379_884_035e-19],
        recovery_rate: 0.4,
    })
    .expect("fit flat and tiny interval");

    assert!(
        (tree
            .conditional_discount_factors(0, 3)
            .expect("zero coupon")[0]
            - 0.97)
            .abs()
            < 1e-12
    );
    assert!((tree.rate_at_node(0, 0).expect("rate") - (-0.019_802_627_296_179_713)).abs() < 1e-12);
    for node in 0..=1 {
        let state = tree.state_at(1, 0, node).expect("flat interval");
        assert_eq!(state.departing().unwrap().default_to_next, 0.0);
        assert_eq!(state.departing().unwrap().survival_to_next, 1.0);
    }
    // The upper node has 1/4 of the incoming survival mass. It is the only
    // active node, so its default probability is 4*(1-exp(-2^-60)).
    let upper = tree.state_at(2, 0, 2).expect("tiny positive interval");
    assert_eq!(upper.departing().unwrap().survival_to_next, 1.0);
    assert!((upper.departing().unwrap().default_to_next - 3.469_446_951_953_614e-18).abs() < 1e-29);
    let floor = tree.hazard_floor_saturation();
    assert_eq!(floor.zero_loss_steps, 1);
    assert_eq!(floor.max_mass_at_floor, 1.0);
    assert_eq!(floor.worst_step, 1);
}

#[test]
fn calibration_preserves_local_hazard_after_cumulative_survival_underflows() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 3,
        hazard_vol: 0.1,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0, 3.0],
        discount_factors: vec![1.0; 4],
        integrated_hazards: vec![1000.0, 0.02, 1000.0],
        recovery_rate: 0.4,
    })
    .expect("tail calibration");

    assert_eq!(
        tree.state_at(0, 0, 0)
            .expect("tail root")
            .departing()
            .unwrap()
            .survival_to_next,
        0.0
    );
    // The first step sends half of the surviving mass to each node. Only
    // the upper node defaults next, with survival 2*exp(-0.02)-1.
    let upper = tree.state_at(1, 0, 1).expect("higher hazard");
    assert!((upper.departing().unwrap().survival_to_next - 0.960_397_346_613_510_6).abs() < 1e-12);
    assert_eq!(
        tree.state_at(1, 0, 0)
            .expect("floored hazard")
            .departing()
            .unwrap()
            .survival_to_next,
        1.0
    );
    // The following all-active row has distances .4, .2, 0. The first two
    // intervals give weights .25/S, .5, (2*S-1)/(4*S) with S=exp(-.02).
    // A Decimal evaluation of the tail log-sum gives the top intensity.
    let last = tree.state_at(2, 0, 2).expect("stochastic tail");
    assert!((last.departing().unwrap().hazard_rate - 1_000.211_994_780_464_9).abs() < 1e-11);
    assert_eq!(last.departing().unwrap().survival_to_next, 0.0);
}

#[test]
fn failed_discount_replay_preserves_previous_calibration() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        ..Default::default()
    });
    let mut targets = RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0],
        discount_factors: vec![1.0, 0.97, 0.94],
        integrated_hazards: vec![0.02, 0.03],
        recovery_rate: 0.4,
    };
    tree.calibrate(&targets).expect("initial calibration");
    assert!(tree.state_at(1, 1, 1).is_err());
    let initial_fit = tree.fit();
    let initial_state = tree.state_at(1, 0, 0).expect("initial state");

    // The implied second-step discount is the smallest subnormal divided
    // by 0.7. No f64 departure factor matches it to the replay tolerance.
    targets.discount_factors = vec![1.0, 0.7, f64::from_bits(1)];
    targets.recovery_rate = 0.9;
    let error = tree.calibrate(&targets).expect_err("unrepresentable fit");
    assert!(
        error.to_string().contains("local discount fit at step 1"),
        "{error}"
    );
    assert_eq!(tree.fit(), initial_fit);
    assert_eq!(tree.state_at(1, 0, 0).expect("old state"), initial_state);
    assert_eq!(tree.recovery_rate(), 0.4);
}

#[test]
fn calibration_rejects_unrepresentable_positive_hazard_instead_of_flooring() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 1,
        ..Default::default()
    });
    let error = tree
        .calibrate(&RatesCreditCalibrationTargets {
            times: vec![0.0, 4.0],
            discount_factors: vec![1.0; 2],
            integrated_hazards: vec![f64::from_bits(1)],
            recovery_rate: 0.4,
        })
        .expect_err("smallest positive f64 cannot be distributed over four years");
    assert!(
        error
            .to_string()
            .contains("positive target intensity is not representable"),
        "{error}"
    );
    assert!(tree.fit().is_none());
}

#[test]
fn extrema_correlation_scan_matches_independent_exhaustive_bounds() {
    let steps = 16;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        correlation: Some(0.0),
        steps,
        rate_vol: 0.012,
        hazard_vol: 0.05,
        rate_mean_reversion: 0.10,
        hazard_mean_reversion: 0.08,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_16")).expect("calibrate");
    // 54-digit evaluation of the Fréchet odds at the two opposite
    // edge pairs of row fifteen. The centered law is symmetric.
    let (lo, hi) = tree.feasible_correlation().unwrap();
    assert!((lo + 0.4114582866335194).abs() < 1e-14);
    assert!((hi - 0.4114582866335194).abs() < 1e-14);
    let retention = tree.rate_variance_retention().unwrap();
    assert!((retention.min_retention - 0.787016381322785).abs() < 1e-12);
    assert_eq!(retention.worst_step, 15);
    for k in 0..16 {
        for i in 0..=k {
            for j in 0..=k {
                let law = tree.law(k, i, j).unwrap();
                assert_eq!(law.get_correlation(), Some(0.0));
            }
        }
    }
}

/// The node-terms tables are an optimization: every sampled state, in or out of
/// the tabulated band, must carry the same bits as the direct expressions.
#[test]
fn sampled_states_match_direct_node_terms_bit_for_bit() {
    let steps = 120;
    let targets = market("states");
    for (rate_vol, hazard_vol, correlation, rate_mean_reversion, hazard_mean_reversion) in [
        (0.01, 0.0, 0.0, 0.03, 0.0),
        (0.0, 0.02, 0.0, 0.0, 0.05),
        (0.01, 0.02, 0.3, 0.03, 0.02),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps,
            rate_vol,
            correlation: if rate_vol > 0.0 && hazard_vol > 0.0 {
                Some(correlation)
            } else {
                None
            },
            hazard_vol,
            rate_mean_reversion,
            hazard_mean_reversion,
            ..Default::default()
        });
        tree.calibrate(&targets).expect("calibrate");
        let dt = tree.calibrated_dt().expect("dt");
        for step in 0..steps {
            for node in tree.usual_rate_nodes(step) {
                let held = tree.rate_terms.get(step, node).expect("in-band rate");
                assert_eq!(
                    held,
                    tree.rate_node_terms(step, node, tree.rate_at_node(step, node).unwrap(), dt)
                );
            }
            let hazard_row = tree.calibrated_hazards[step];
            for node in super::tree::usual_band(hazard_row, step) {
                let held = tree.hazard_terms.get(step, node).expect("in-band hazard");
                assert_eq!(
                    held,
                    tree.hazard_node_terms(
                        step,
                        node,
                        tree.hazard_at_node(step, node).unwrap(),
                        dt
                    )
                );
            }
        }
        let mut path = Vec::new();
        for path_index in 0..200 {
            tree.sample_path_into(11, path_index, path_index % 2 == 1, &mut path)
                .expect("path");
            for state in &path {
                assert_eq!(
                    state.interval,
                    tree.state_at(state.step, state.rate_node, state.hazard_node)
                        .expect("state")
                        .interval
                );
            }
        }
    }
}

#[test]
fn sampled_paths_are_seeded_weighted_and_antithetic() {
    let steps = 12;
    let targets = market("antithetic");
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.01,
        hazard_vol: 0.01,
        correlation: Some(1.0),
        ..Default::default()
    });
    tree.calibrate(&targets).expect("calibrate");

    let sample = |antithetic: bool| {
        let mut path = Vec::new();
        tree.sample_path_into(42, 7, antithetic, &mut path)
            .expect("path");
        path
    };
    let path = sample(false);
    let replay = sample(false);
    let antithetic = sample(true);
    assert_eq!(path, replay);
    assert_eq!(path.len(), steps + 1);
    assert_eq!(antithetic.len(), steps + 1);

    // Independent discount, survival and default at every reachable state.
    let controls: Vec<Vec<[f64; 3]>> =
        serde_json::from_str(include_str!("antithetic_states.json")).unwrap();
    // Independent Random123 Philox4x32-10 walk for seed 42, stream 7.
    // Perfect correlation keeps the rate and hazard indices together.
    let expected_nodes = [
        (0, 0),
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 1),
        (3, 2),
        (3, 3),
        (4, 3),
        (4, 4),
        (5, 4),
        (5, 5),
        (5, 6),
        (6, 6),
    ];
    for ((left, right), (up, mirror)) in path.iter().zip(&antithetic).zip(expected_nodes) {
        assert_eq!(left.step, right.step);
        assert_eq!((left.rate_node, left.hazard_node), (up, up));
        assert_eq!((right.rate_node, right.hazard_node), (mirror, mirror));
        for state in [left, right] {
            if state.interval.is_none() {
                assert_eq!(state.step, 12);
                continue;
            }
            let row = &controls[state.step];
            assert!(
                (state.departing().unwrap().discount_to_next - row[state.rate_node][0]).abs()
                    < 1e-14
            );
            assert!(
                (state.departing().unwrap().survival_to_next - row[state.hazard_node][1]).abs()
                    < 1e-12
            );
            assert!(
                (state.departing().unwrap().default_to_next - row[state.hazard_node][2]).abs()
                    < 1e-12
            );
        }
    }
    let terminal = path.last().expect("terminal");
    assert!(terminal.interval.is_none());
    assert!(tree.rate_at_node(steps, 0).is_err());
    assert!(tree.hazard_at_node(steps, 0).is_err());
    let mut reused = vec![*terminal];
    tree.sample_path_into(42, 7, false, &mut reused)
        .expect("reused path");
    assert_eq!(reused, path);

    for (source, mirrored) in [(&path, false), (&antithetic, true)] {
        for (start, end) in [(0, 3), (1, 7), (5, steps), (steps, steps)] {
            let checkpoint = source[start].checkpoint().unwrap();
            tree.sample_path_segment_into(42, 7, mirrored, checkpoint, end, &mut reused)
                .expect("resumed segment");
            assert_eq!(reused, source[start..=end]);
        }
    }
}

#[test]
fn sampled_joint_moves_preserve_skewed_correlated_marginals() -> Result<()> {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 8,
        rate_vol: 0.01,
        hazard_vol: 0.02,
        correlation: Some(0.20),
        rate_mean_reversion: 0.10,
        hazard_mean_reversion: 0.08,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_2y_8"))?;

    // Offline Decimal, 52 digits, exact quarter-year OU conditional means
    // and a 20% Bernoulli innovation correlation. At the original opposite
    // wings the rate and hazard up probabilities are 0.5493801759433347
    // and 0.4603973466135106. Allow 1e-15 on each binary64 cell.
    let (uu, ud, du, dd) = tree.law(4, 0, 4)?.get_joint();
    for (actual, expected) in [
        (uu, 0.3025324217861801),
        (ud, 0.24684775415715454),
        (du, 0.1578649248273305),
        (dd, 0.29275489922933484),
    ] {
        assert!((actual - expected).abs() < 1e-15);
    }

    // Offline Random123 Philox4x32-10 streams reaching (4,0,4).
    // One genuine checkpoint per outgoing branch at those wings.
    let seed = 0x5eed;
    let mut path = Vec::new();
    for (id, expected) in [(262, (1, 4)), (580, (1, 5)), (899, (0, 4)), (7030, (0, 5))] {
        let root = tree.root_checkpoint(seed, id, false)?;
        tree.sample_path_segment_into(seed, id, false, root, 4, &mut path)?;
        assert_eq!((path[4].rate_node, path[4].hazard_node), (0, 4));
        let checkpoint = path[4].checkpoint()?;
        tree.sample_path_segment_into(seed, id, false, checkpoint, 5, &mut path)?;
        assert_eq!((path[1].rate_node, path[1].hazard_node), expected);
    }

    // Select the first 50,000 independent paths reaching (1,0,1).
    // This earlier skewed state occurs on 20% of paths and allows a
    // genuine checkpoint from every stream. Independent probabilities
    // are 0.5123450439858337, 0.49009933665337765 and 0.3010749235746974.
    // Retain the one-percentage-point count tolerance (500 observations).
    let mut selected = 0usize;
    let mut rate_up = 0usize;
    let mut hazard_up = 0usize;
    let mut both_up = 0usize;
    for id in 0..300_000 {
        let root = tree.root_checkpoint(seed, id, false)?;
        tree.sample_path_segment_into(seed, id, false, root, 1, &mut path)?;
        if (path[1].rate_node, path[1].hazard_node) != (0, 1) {
            continue;
        }
        let checkpoint = path[1].checkpoint()?;
        tree.sample_path_segment_into(seed, id, false, checkpoint, 2, &mut path)?;
        let next = path[1];
        assert!(matches!(next.rate_node, 0 | 1));
        assert!(matches!(next.hazard_node, 1 | 2));
        rate_up += usize::from(next.rate_node == 1);
        hazard_up += usize::from(next.hazard_node == 2);
        both_up += usize::from((next.rate_node, next.hazard_node) == (1, 2));
        selected += 1;
        if selected == 50_000 {
            break;
        }
    }
    assert_eq!(selected, 50_000);
    assert!(rate_up.abs_diff(25_617) < 500, "rate up {rate_up}");
    assert!(hazard_up.abs_diff(24_505) < 500, "hazard up {hazard_up}");
    assert!(both_up.abs_diff(15_054) < 500, "joint up {both_up}");
    Ok(())
}

#[test]
fn checkpoint_binds_model_path_and_leg_and_preserves_buffer_on_rejection() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 8,
        rate_vol: 0.01,
        ..Default::default()
    });
    let targets = market("conditional");
    tree.calibrate(&targets).unwrap();
    let mut path = Vec::new();
    tree.sample_path_into(13, 9, false, &mut path).unwrap();
    let token = path[3].checkpoint().unwrap();
    let original = path.clone();
    for (seed, id, leg, end) in [
        (14, 9, false, 8),
        (13, 10, false, 8),
        (13, 9, true, 8),
        (13, 9, false, 2),
    ] {
        assert!(
            tree.sample_path_segment_into(seed, id, leg, token, end, &mut path)
                .is_err()
        );
        assert_eq!(path, original);
    }
    assert!(tree.state_at(2, 0, 1).is_err());
    assert!(tree.state_at(2, 0, 0).unwrap().checkpoint().is_err());
    tree.calibrate(&targets).unwrap();
    assert!(
        tree.sample_path_segment_into(13, 9, false, token, 8, &mut path)
            .is_err()
    );
    assert_eq!(path, original);
}

#[test]
fn joint_calibration_rejects_undefined_missing_or_infeasible_dependence() {
    for (rate_vol, hazard_vol, correlation) in [
        (0.0, 0.0, Some(0.0)),
        (0.01, 0.0, Some(0.0)),
        (0.0, 0.01, Some(0.2)),
        (0.01, 0.01, None),
        (0.01, 0.01, Some(0.42)),
        (0.01, 0.01, Some(-0.42)),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 16,
            rate_vol,
            hazard_vol,
            correlation,
            rate_mean_reversion: 0.1,
            hazard_mean_reversion: 0.08,
            ..Default::default()
        });
        assert!(tree.calibrate(&market("sloped_5y_16")).is_err());
        assert!(tree.fit().is_none());
    }
}

/// The floor-saturation diagnostic is silent when the hazard lattice never
/// floors and positive when it does — the signal that a *relative* spread
/// vol was supplied where an *absolute* hazard vol belongs.
#[test]
fn hazard_floor_saturation_reports_binding_floor() {
    // Hazard ~2-3.5% with a small absolute vol: the lattice stays positive.
    let mut calm = RatesCreditTree::new(RatesCreditConfig {
        steps: 40,
        hazard_vol: 0.001,
        ..RatesCreditConfig::default()
    });
    calm.calibrate(&market("sloped_5y_40"))
        .expect("calibrate calm");
    let calm_saturation = calm.hazard_floor_saturation();
    assert!(
        calm_saturation.max_mass_at_floor == 0.0,
        "a small absolute hazard vol must not floor: {calm_saturation:?}"
    );
    assert_eq!(calm_saturation.zero_loss_steps, 0);

    // 0.20 absolute hazard vol against a ~3% hazard is roughly a 600%
    // relative vol: the floor must bind hard and say so.
    let mut violent = RatesCreditTree::new(RatesCreditConfig {
        steps: 40,
        hazard_vol: 0.20,
        ..RatesCreditConfig::default()
    });
    violent
        .calibrate(&market("sloped_5y_40"))
        .expect("calibrate violent");
    let violent_saturation = violent.hazard_floor_saturation();
    assert!(
        violent_saturation.max_mass_at_floor > 0.25,
        "an absurd absolute hazard vol must report heavy floor saturation: \
         {violent_saturation:?}"
    );
}

#[test]
fn support_and_retention_use_the_grid_and_deterministic_axes_have_no_innovation() {
    for (speed, threshold, admitted) in [(0.16, 0.25, true), (0.1, 0.80, false), (0.4, 0.01, false)]
    {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 16,
            rate_vol: 0.012,
            rate_mean_reversion: speed,
            hazard_mean_reversion: 1.0,
            min_retention: threshold,
            ..Default::default()
        });
        assert_eq!(tree.calibrate(&market("sloped_5y_16")).is_ok(), admitted);
        assert_eq!(tree.rate_variance_retention().is_some(), admitted);
        assert_eq!(tree.hazard_variance_retention(), None);
        assert_eq!(tree.feasible_correlation(), None);
    }
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 40,
        hazard_vol: 0.20,
        max_floor_mass: 0.25,
        ..Default::default()
    });
    assert!(tree.calibrate(&market("sloped_5y_40")).is_err());
}

/// Deterministic limits: the zero-vol lattice is the deterministic
/// backward induction, and both vols tending to zero converge to it.
/// There is no separate rate-only or hazard-only tree.
#[test]
fn zero_volatility_factors_are_deterministic_limits() {
    let price_at = |rate_vol: f64, hazard_vol: f64| -> f64 {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 40,
            rate_vol,
            hazard_vol,
            correlation: if rate_vol > 0.0 && hazard_vol > 0.0 {
                Some(0.0)
            } else {
                None
            },
            ..RatesCreditConfig::default()
        });
        tree.calibrate(&market("sloped_5y_40")).expect("calibrate");
        tree.price_with_node_coupons(LatticeSpread::continuous(0.0), &TerminalClaim(1.0), &[])
            .expect("price")
    };

    // zero/zero reprices the discount curve (TerminalClaim(1.0) pays 1 and
    // passes continuation through, so the tree price is the ZCB price).
    let deterministic = price_at(0.0, 0.0);
    let market_df = 0.78;
    assert!(
        (deterministic - market_df).abs() < 1e-4,
        "zero/zero must reprice the discount curve: tree={deterministic:.8}, \
         market={market_df:.8}"
    );

    // Each single-factor regime reprices the same curve.
    for (label, rate_vol, hazard_vol) in [("nonzero/zero", 0.01, 0.0), ("zero/nonzero", 0.0, 0.02)]
    {
        let price = price_at(rate_vol, hazard_vol);
        assert!(
            price.is_finite() && (price - market_df).abs() < 1e-4,
            "{label} must reprice the discount curve: {price:.8} vs {market_df:.8}"
        );
    }

    // Both vols tending to zero converge to the zero/zero result.
    let mut previous = f64::INFINITY;
    for (rate, hazard) in [(1e-4, 2e-4), (1e-5, 2e-5), (1e-6, 2e-6), (1e-7, 2e-7)] {
        let gap = (price_at(rate, hazard) - deterministic).abs();
        assert!(
            gap <= previous + 1e-12,
            "convergence must be monotone as vols shrink: gap={gap}, previous={previous}"
        );
        previous = gap;
    }
    assert!(
        previous < 1e-9,
        "the vanishing-vol limit must reach the deterministic price, gap={previous}"
    );
}

/// Independent symmetric Bernoulli tables in UU, UD, DU, DD order.
#[test]
fn joint_probabilities_realize_configured_correlation_when_unclamped() {
    for (correlation, expected) in [
        (
            -0.9,
            [0.024999999999999994, 0.475, 0.475, 0.024999999999999994],
        ),
        (-0.5, [0.125, 0.375, 0.375, 0.125]),
        (0.0, [0.25, 0.25, 0.25, 0.25]),
        (0.5, [0.375, 0.125, 0.125, 0.375]),
        (
            0.9,
            [0.475, 0.025000000000000022, 0.025000000000000022, 0.475],
        ),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 8,
            rate_vol: 0.01,
            hazard_vol: 0.2,
            correlation: Some(correlation),
            ..Default::default()
        });
        tree.calibrate(&market("conditional")).unwrap();
        let (uu, ud, du, dd) = tree.law(0, 0, 0).unwrap().get_joint();
        for (actual, reference) in [uu, ud, du, dd].into_iter().zip(expected) {
            assert!((actual - reference).abs() < 1e-14);
        }
    }
}

/// Unconditional terminal amount for the discount-only control. With
/// node coupons, isolates the fold after the reset interval.
struct TerminalClaim(f64);

/// Zero recovery, including survival from the root through reset.
struct AliveClaim(f64);

impl TreeValuator for AliveClaim {
    fn claim_at_maturity(&self, _state: &NodeState) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(self.0))
    }

    fn claim_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(
            state.survival_weighted(continuation, dt)?,
        ))
    }
}

#[test]
fn remediation_joint_invalid_oas_is_rejected() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 4,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_2y_4")).unwrap();
    for bp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
        assert!(
            tree.price_with_node_coupons(LatticeSpread::continuous(bp), &TerminalClaim(1.0), &[])
                .is_err()
        );
    }
}

impl TreeValuator for TerminalClaim {
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim> {
        assert_eq!(
            (state.interest_rate, state.hazard_rate, state.df),
            (None, None, None)
        );
        Ok(NodeClaim::settled(self.0))
    }
    fn claim_at_node(&self, state: &NodeState, continuation: f64, _dt: f64) -> Result<NodeClaim> {
        assert!(state.interest_rate.expect("departing rate").is_finite());
        assert!(state.hazard_rate.expect("departing hazard") >= 0.);
        assert!(state.df.expect("departing discount") > 0.);
        Ok(NodeClaim::settled(continuation))
    }
}

fn test_base_date() -> finstack_quant_core::dates::Date {
    finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date")
}

fn sloped_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(test_base_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (2.0, 0.91),
            (3.0, 0.86),
            (5.0, 0.78),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build")
}

/// With zero rate volatility every rate node collapses onto the
/// calibrated deterministic path, so the tree-conditional discount
/// factor must equal the market forward discount factor over the same
/// slice interval.
#[test]
fn conditional_discount_factors_match_curve_at_zero_rate_vol() {
    let steps = 40;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.0,
        hazard_vol: 0.0,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_40"))
        .expect("calibration");

    let (n, m) = (16usize, 20usize);
    // Log-linear discount over 2.0 to 2.5 years.
    let market_fwd_df = 0.9721393650372075;
    let conditional = tree
        .conditional_discount_factors(n, m)
        .expect("conditional discounting");
    assert_eq!(conditional.len(), 1);
    for (i, p) in conditional.iter().enumerate() {
        assert!(
            (p - market_fwd_df).abs() < 1e-9,
            "node {i}: conditional DF {p} must equal market forward DF {market_fwd_df} \
             when the rate factor is deterministic"
        );
    }
}

/// Higher rate nodes must produce smaller conditional discount factors,
/// and the derivation must ignore the OAS entirely (it takes no OAS
/// input — asserted here by construction through the API shape).
#[test]
fn conditional_discount_factors_decrease_in_rate_node() {
    let steps = 40;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.015,
        hazard_vol: 0.0,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_40"))
        .expect("calibration");

    let conditional = tree
        .conditional_discount_factors(16, 24)
        .expect("conditional discounting");
    // Forward mass propagation over the eight intervening rate slices.
    let expected = [
        1.0280807849905687,
        1.0172339671972976,
        1.0065015892982048,
        0.995882443889456,
        0.985375336305994,
        0.9749790844871332,
        0.9646925188435794,
        0.9545144821258482,
        0.9444438292940747,
        0.9344794273891935,
        0.924620155405481,
        0.9148649041644408,
        0.9052125761900192,
        0.8956620855851388,
        0.8862123579095339,
        0.8768623300588748,
        0.8676109501451661,
    ];
    assert_eq!(conditional.len(), expected.len());
    for (actual, reference) in conditional.iter().zip(expected) {
        assert!((actual - reference).abs() < 1e-12);
    }
    for pair in conditional.windows(2) {
        assert!(
            pair[1] < pair[0],
            "conditional DF must strictly decrease in the rate node: {conditional:?}"
        );
    }
    assert!(conditional.iter().all(|p| *p > 0.0 && p.is_finite()));
}

// 54-digit forward state-price propagation, solving hazard by its active floor set.
#[test]
fn full_coupon_prices_preserve_rate_credit_covariance() {
    let steps = 40;
    // Decimal simple forward from the 0.91 and 0.86 annual discount pillars.
    let (n, m) = (16usize, 20usize);
    let tau = 0.5;
    let slice_fwd = 0.057318191125253166;
    let coupon = NodeCoupon {
        reset_step: n,
        payment_step: m,
        accrual: tau,
        notional: finstack_quant_core::money::Money::new(
            1_000_000.0,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: slice_fwd,
        parent: n,
        index_start: n,
        index_end: m,
        index_accrual: tau,
        payer: false,
        params: unbounded_rate_controls(),
    };
    // Independent 36- and 52-digit Decimal forward state prices.
    // Carry fixing-weighted mass through payment. The fold control
    // starts default exposure after reset, the full claim at the root.
    // Both use the same OAS and USD 0.01 tolerance.
    for (rho, folded, full) in [
        (0.0, 23994.55508278984, 22740.650179934124),
        (0.5, 23972.7868518234, 22662.141606201145),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps,
            rate_vol: 0.015,
            hazard_vol: 0.01,
            correlation: Some(rho),
            ..Default::default()
        });
        tree.calibrate(&market("sloped_5y_40"))
            .expect("calibration");
        let spread = LatticeSpread::continuous(175.0);
        let coupons = std::slice::from_ref(&coupon);
        let component = tree
            .price_with_node_coupons(spread, &TerminalClaim(0.), coupons)
            .expect("coupon fold");
        let price = tree
            .price_with_node_coupons(spread, &AliveClaim(0.), coupons)
            .expect("full coupon");
        assert!((component - folded).abs() < 1e-2, "{component}");
        assert!((price - full).abs() < 1e-2, "{price}");
    }
}

/// The fold covers the interior intervals. Calling the production
/// survival adjustment adds the reset interval and earlier survival.
#[test]
fn interior_node_coupon_uses_survival_until_payment_under_positive_hazard() {
    let steps = 12;
    let (n, m) = (2usize, 7usize);
    let tau = 1.25;
    let notional = 1_000_000.0;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.0,
        hazard_vol: 0.0,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_3y_12"))
        .expect("calibration");
    assert!(tree.hazard_at_node(m, 0).expect("hazard") > 0.0);

    let reset_df = tree
        .conditional_discount_factors(n, m)
        .expect("conditional discount")[0];
    assert!((reset_df - 0.941267873466803).abs() < 1e-14);
    let coupon = NodeCoupon {
        reset_step: n,
        payment_step: m,
        accrual: tau,
        notional: finstack_quant_core::money::Money::new(
            notional,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: 0.04991745979123201,
        parent: n,
        index_start: n,
        index_end: m,
        index_accrual: tau,
        payer: false,
        params: unbounded_rate_controls(),
    };

    let oas_bp = 125.0;
    // Decimal log-linear discounting and 125 bp OAS with four 2.5%
    // hazard intervals. The 1e-8 cash tolerance covers binary64 rounding
    // of the one million notional on each independent route.
    let folded = tree
        .fold(
            std::slice::from_ref(&coupon),
            &LatticeSpread::continuous(125.0),
            0.25,
        )
        .unwrap();
    let reset_values = folded[2].as_ref().unwrap();
    assert_eq!(reset_values.len(), 1);
    assert!((reset_values[0] - 56393.94967676732).abs() < 1e-8);
    let price = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(oas_bp),
            &TerminalClaim(0.),
            std::slice::from_ref(&coupon),
        )
        .expect("node coupon");
    assert!((price - 54910.29645791807).abs() < 1e-8, "{price}");
    // Decimal DCF for the same gross coupon with all seven quarters
    // exposed to 2.5% annual default intensity through payment.
    let alive = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(oas_bp),
            &AliveClaim(0.),
            &[coupon],
        )
        .expect("full coupon");
    assert!((alive - 53890.32055535011).abs() < 1e-8, "{alive}");
}

#[test]
fn coupon_remains_representable_after_unit_survival_underflows() -> Result<()> {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0],
        discount_factors: vec![1.0; 3],
        integrated_hazards: vec![0.0, 750.0],
        recovery_rate: 0.0,
    })?;
    let coupon = NodeCoupon {
        parent: 0,
        reset_step: 0,
        index_start: 0,
        index_end: 1,
        payment_step: 2,
        accrual: 1.0,
        index_accrual: 1.0,
        notional: finstack_quant_core::money::Money::new(
            1e25,
            finstack_quant_core::currency::Currency::USD,
        )?,
        base_index_rate: 0.1,
        payer: false,
        params: unbounded_rate_controls(),
    };
    let price = tree.price_with_node_coupons(
        LatticeSpread::continuous(0.0),
        &TerminalClaim(0.0),
        &[coupon],
    )?;
    // 60-digit Decimal reference for 10^24 times exp(-750). One unit
    // alone rounds to zero. Allow 16 binary64 ulps on the full cash.
    assert!((price - 1.901_684_963_475_006_4e-302).abs() < 4.15e-317);
    Ok(())
}

/// Empty descriptor slices preserve the unmodified terminal redemption.
#[test]
fn empty_node_coupons_match_plain_price() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        correlation: Some(0.0),
        steps: 30,
        rate_vol: 0.012,
        hazard_vol: 0.015,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_30")).unwrap();
    let price = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(0.),
            &TerminalClaim(1_000_000.),
            &[],
        )
        .expect("plain price");
    assert!((price - 780_000.).abs() < 1e-8);
}

/// Descriptor invariants are enforced before any folding happens.
#[test]
fn node_coupon_descriptor_validation_rejects_bad_geometry() {
    let steps = 20;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.01,
        hazard_vol: 0.0,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_20"))
        .expect("calibration");
    let valuator = TerminalClaim(0.);

    let base = NodeCoupon {
        reset_step: 4,
        payment_step: 8,
        accrual: 1.0,
        notional: finstack_quant_core::money::Money::new(
            100.0,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: 0.03,
        parent: 4,
        index_start: 4,
        index_end: 8,
        index_accrual: 1.0,
        payer: false,
        params: unbounded_rate_controls(),
    };

    let collapsed = NodeCoupon {
        payment_step: 4,
        ..base
    };
    let err = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(0.0),
            &valuator,
            std::slice::from_ref(&collapsed),
        )
        .expect_err("collapsed reset/payment must be rejected");
    assert!(
        err.to_string().contains("ordered"),
        "unexpected error: {err}"
    );

    let beyond = NodeCoupon {
        payment_step: steps + 1,
        ..base
    };
    assert!(
        tree.price_with_node_coupons(
            LatticeSpread::continuous(0.0),
            &valuator,
            std::slice::from_ref(&beyond)
        )
        .is_err()
    );

    let bad_accrual = NodeCoupon {
        accrual: 0.0,
        ..base
    };
    assert!(
        tree.price_with_node_coupons(
            LatticeSpread::continuous(0.0),
            &valuator,
            std::slice::from_ref(&bad_accrual)
        )
        .is_err()
    );
}

#[test]
fn rates_credit_calibrated_prices_positive() {
    // Both factors stochastic: stated explicitly now that the default is
    // deterministic.
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        correlation: Some(0.0),
        steps: 40,
        rate_vol: 0.01,
        hazard_vol: 0.20,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_40"))
        .expect("calibration");

    let oas_bp = 0.0;
    let val = TerminalClaim(1.0);
    let price = tree
        .price_with_node_coupons(LatticeSpread::continuous(oas_bp), &val, &[])
        .expect("should succeed");
    assert!((price - 0.78).abs() < 1e-12);
}

/// Verify the production tree price against the five-year 0.78 discount pillar.
///
/// The TerminalClaim(1.0) passes continuation through unchanged and pays 1.0 at
/// maturity, so tree price = ZCB price ≈ disc.df(T) for any number of steps.
#[test]
fn calibration_quality_zcb_repricing() {
    let steps = 60;

    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.01,
        hazard_vol: 0.0, // no hazard vol → pure rate test
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_60")).expect("calibrate");

    let oas_bp = 0.0;
    let val = TerminalClaim(1.0);
    let tree_price = tree
        .price_with_node_coupons(LatticeSpread::continuous(oas_bp), &val, &[])
        .expect("price");
    let market_df = 0.78;

    assert!((tree_price - market_df).abs() < 1e-12);
}

/// With deterministic rates and zero OAS, a floating increment resetting
/// at the origin isolates the production survival fold. Independent decimal
/// controls use the market discount and the survival interval from step one
/// to each payment. The reset interval belongs to the instrument, so verify
/// its survival separately. A 1e-8 cash tolerance on 100 covers accumulated
/// 1e-12 hazard calibration residuals, including floored nodes.
fn assert_survival_folds(tree: &RatesCreditTree, first_survival: f64, reference: &str) {
    assert!(
        (tree
            .state_at(0, 0, 0)
            .unwrap()
            .departing()
            .unwrap()
            .survival_to_next
            - first_survival)
            .abs()
            < 1e-14
    );
    let payments: Vec<(usize, f64, f64, f64)> =
        serde_json::from_str(reference).expect("step, accrual and price");
    assert_eq!(payments.len(), tree.get_config().steps);
    for (payment_step, accrual, quote, expected) in payments {
        let coupon = NodeCoupon {
            reset_step: 0,
            payment_step,
            accrual,
            notional: finstack_quant_core::money::Money::new(
                100.,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("USD principal"),
            base_index_rate: quote,
            parent: 0,
            index_start: 0,
            index_end: payment_step,
            index_accrual: accrual,
            payer: false,
            params: unbounded_rate_controls(),
        };
        let price = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.), &TerminalClaim(0.), &[coupon])
            .expect("production survival fold");
        assert!(
            (price - expected).abs() < 1e-8,
            "step {payment_step} expected {expected} got {price}"
        );
    }
}

#[test]
fn calibration_quality_survival_matching() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 50,
        hazard_vol: 0.2,
        ..Default::default()
    });
    tree.calibrate(&market("sloped_5y_50")).expect("calibrate");
    assert_survival_folds(&tree, 0.9975031223974601, include_str!("survival_50.json"));
}

#[test]
fn near_zero_rates_with_mean_reversion_price_finitely() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        correlation: Some(0.0),
        steps: 20,
        rate_vol: 0.20,
        hazard_vol: 0.20,
        rate_mean_reversion: 0.001,
        hazard_mean_reversion: 0.001,
        ..Default::default()
    });

    tree.calibrate(&market("near_zero")).expect("calibration");

    let price = tree
        .price_with_node_coupons(LatticeSpread::continuous(0.0), &TerminalClaim(1.0), &[])
        .expect("pricing should succeed");

    assert!((price - 0.999998000002).abs() < 1e-12, "price={price}");
}

/// The tree must reprice the input discount curve **with mean reversion
/// active**. The `TerminalClaim(1.0)` pays 1.0 at maturity and passes
/// continuation through unchanged, so the tree price equals the implied
/// ZCB price, which must match `disc.df(T)`.
///
/// On the parent (`e7dd696da`) this test fails by hundreds of bp: the
/// calibration assumed `p = 0.5` while pricing used a different
/// mean-reversion-dependent probability, so the tree no longer repriced
/// the curve once `rate_mean_reversion != 0`.
///

#[test]
fn calibration_reprices_disc_curve_with_rate_mean_reversion() {
    for &kappa in &[0.05_f64, 0.10, 0.15] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 60,
            rate_vol: 0.012,
            hazard_vol: 0.0, // isolate the rate factor
            rate_mean_reversion: kappa,
            ..Default::default()
        });
        tree.calibrate(&market("sloped_5y_60")).expect("calibrate");

        let price = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &TerminalClaim(1.0), &[])
            .expect("price");
        let market_df = 0.78;
        assert!(
            (price - market_df).abs() < 1e-12,
            "kappa={kappa} price={price}"
        );
    }
}

/// The hazard factor must likewise reprice the survival curve when its own
/// mean reversion is active.
#[test]
fn calibration_reprices_survival_with_hazard_mean_reversion() {
    for hazard_mean_reversion in [0.05, 0.10, 0.15] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 60,
            hazard_vol: 0.2,
            hazard_mean_reversion,
            ..Default::default()
        });
        tree.calibrate(&market("sloped_5y_60")).expect("calibrate");
        assert_survival_folds(&tree, 0.9979188352992993, include_str!("survival_60.json"));
    }
}

/// At **zero** mean reversion the two-factor tree's rate factor must
/// reproduce a standalone Ho-Lee `ShortRateTree` node-for-node: both use
/// the identical additive lattice (`r ± σ√Δt`, `p = ½`, theta calibration).
#[test]
fn rate_factor_matches_short_rate_tree_at_zero_mean_reversion() {
    use super::super::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};

    let disc = sloped_discount_curve();
    let steps = 50;
    let ttm = 5.0;
    let vol = 0.011;

    let mut two_factor = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: vol,
        hazard_vol: 0.0,
        rate_mean_reversion: 0.0,
        ..Default::default()
    });
    two_factor
        .calibrate(&market("sloped_5y_50"))
        .expect("calibrate 2F");

    let mut short_rate = ShortRateTree::new(ShortRateTreeConfig::ho_lee(steps, vol));
    short_rate.calibrate(&disc, ttm).expect("calibrate SR");

    // Compare every calibrated rate node. The terminal row (step == steps)
    // is geometry-only and excluded from both trees' discounting, so the
    // comparison covers the discounting rows 0..steps.
    for step in 0..steps {
        for node in 0..=step {
            let r_2f = two_factor.rate_at_node(step, node).expect("2F node");
            let r_sr = short_rate.rate_at_node(step, node).expect("SR node");
            assert!(
                (r_2f - r_sr).abs() < 1e-10,
                "rate mismatch at (step={step}, node={node}): \
                 two_factor={r_2f:.12}, short_rate={r_sr:.12}",
            );
        }
    }
}

#[test]
fn negative_departing_rate_prices_a_floorlet_and_terminal_has_no_departing_interval() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0],
        discount_factors: vec![1.0, 1.010050167084168, 1.0202013400267558],
        integrated_hazards: vec![0.0; 2],
        recovery_rate: 0.4,
    })
    .expect("negative curve");
    // A short floating coupon capped at zero is a long zero-strike floorlet.
    // The production coupon uses a simple annual reset, discounted to the
    // origin at the continuous -1% curve. Decimal cash control at year two.
    let coupon = NodeCoupon {
        reset_step: 1,
        payment_step: 2,
        accrual: 1.,
        notional: finstack_quant_core::money::Money::new(
            100_000_000.,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: -0.009950166250831947,
        parent: 1,
        index_start: 1,
        index_end: 2,
        index_accrual: 1.,
        payer: true,
        params: RateControls {
            index_cap_bp: Some(rust_decimal::Decimal::ZERO),
            ..unbounded_rate_controls()
        },
    };
    let state = tree.state_at(1, 0, 0).unwrap();
    assert!((state.departing().unwrap().short_rate + 0.01).abs() < 1e-13);
    assert!((state.departing().unwrap().discount_to_next - 1.010050167084168).abs() < 1e-14);
    let pv = tree
        .price_with_node_coupons(LatticeSpread::continuous(0.), &TerminalClaim(0.), &[coupon])
        .expect("floorlet");
    assert!((pv - 1015117.2942587753).abs() < 1e-6, "{pv}");
}

#[test]
fn captured_joint_topology_and_rollback_share_the_calibrated_states() -> Result<()> {
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 8,
        rate_vol: 0.015,
        hazard_vol: 0.01,
        correlation: Some(0.5),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
        ..RatesCreditConfig::default()
    });
    tree.calibrate(&market("sloped_1y_8"))?;
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 7,
            levels: 2,
            ..Default::default()
        }),
    };
    let ((), topology) = with_capture(Some(&request), || tree.capture_topology())?;
    let topology = topology.expect("captured").tree.expect("topology");
    let price =
        || tree.price_with_node_coupons(LatticeSpread::continuous(125.0), &TerminalClaim(1.), &[]);
    let uncaptured = price()?;
    let expected = 0.9480746884741261;
    let (actual, rollback) = with_capture(Some(&request), price)?;
    let rollback = rollback.expect("captured").tree.expect("rollback");
    assert_eq!(actual.to_bits(), uncaptured.to_bits());
    assert!((actual - expected).abs() < 1e-12);
    assert_eq!(rollback.root_value, Some(actual));
    assert_eq!(topology.root_value, None);
    assert_eq!(rollback.nodes.len(), 145);
    assert_eq!(topology.nodes.len(), rollback.nodes.len());
    assert_eq!(topology.edges.len(), 256);
    for (state, node) in topology.nodes.iter().zip(&rollback.nodes) {
        assert_eq!(state.value, None);
        assert!(node.value.is_some());
        assert_eq!(state.short_rate, node.short_rate);
        assert_eq!(state.hazard_rate, node.hazard_rate);
        assert_eq!(state.survival_probability, node.survival_probability);
    }
    // Independent step-seven controls, ordered by rate then hazard node.
    // Columns are rate, floored hazard, unspread discount, survival, discount
    // at 125 bp and DD/DU/UD/UU probabilities. Calibration and branch
    // tolerances include the 1e-12 floor-solver survival residual.
    let nodes: Vec<[f64; 9]> = serde_json::from_str(include_str!("joint_nodes.json")).unwrap();
    assert_eq!(nodes.len(), 64);
    assert_eq!(rollback.edges.len(), 256);
    for (state, node) in topology
        .nodes
        .iter()
        .zip(&rollback.nodes)
        .filter(|(state, _)| state.step == 7)
    {
        let [r, h, df, s, spread_df, ..] = nodes[state.index];
        assert!((state.short_rate.unwrap() - r).abs() < 1e-12);
        assert!((state.hazard_rate.unwrap() - h).abs() < 1e-11);
        assert!((state.discount_factor.unwrap() - df).abs() < 1e-12);
        assert!((state.survival_probability.unwrap() - s).abs() < 1e-12);
        assert!((node.discount_factor.unwrap() - spread_df).abs() < 1e-12);
    }
    for trace in [&topology, &rollback] {
        for edges in trace.edges.as_chunks::<4>().0 {
            let [_, _, _, _, _, dd, du, ud, uu] = nodes[edges[0].parent];
            for (edge, expected) in edges.iter().zip([dd, du, ud, uu]) {
                assert!((edge.probability - expected).abs() < 1e-12);
            }
        }
    }
    Ok(())
}

/// Offline state-price propagation on the independent two-factor grid,
/// with a unit redemption and a floating increment due two steps after reset.
#[test]
fn rates_credit_rollback_matches_forward_state_prices() {
    let steps = 20;
    // Decimal simple forward from the 0.91 and 0.86 annual discount pillars.
    let (n, m) = (8usize, 10usize);
    let tau = 0.5;
    let slice_fwd = 0.057318191125253166;
    let coupon = NodeCoupon {
        reset_step: n,
        payment_step: m,
        accrual: tau,
        notional: finstack_quant_core::money::Money::new(
            100.0,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: slice_fwd,
        parent: n,
        index_start: n,
        index_end: m,
        index_accrual: tau,
        payer: false,
        params: unbounded_rate_controls(),
    };
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.015,
        hazard_vol: 0.01,
        correlation: Some(0.5),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
        ..RatesCreditConfig::default()
    });
    tree.calibrate(&market("sloped_5y_20"))
        .expect("calibration");
    let oas_bp = 175.0;
    let price = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(oas_bp),
            &TerminalClaim(1.),
            std::slice::from_ref(&coupon),
        )
        .expect("price");
    // Isolate the interior fold from the unconditional redemption.
    let reset = tree
        .price_with_node_coupons(
            LatticeSpread::continuous(oas_bp),
            &TerminalClaim(0.),
            std::slice::from_ref(&coupon),
        )
        .expect("pure reset");
    assert!((reset - 2.4071955111530144).abs() < 1e-12, "reset {reset}");
    assert!((price - 3.121846231040699).abs() < 1e-12, "price {price}");
    // Offline Decimal forward propagation at 36 and 52 digits, with
    // survival on every interval. USD 1e-12 allows binary64 roundoff.
    let spread = LatticeSpread::continuous(oas_bp);
    let interest = tree
        .price_with_node_coupons(spread, &AliveClaim(0.), std::slice::from_ref(&coupon))
        .expect("full coupon");
    let combined = tree
        .price_with_node_coupons(spread, &AliveClaim(1.), &[coupon])
        .expect("coupon and redemption");
    assert!((interest - 2.2671563053181485).abs() < 1e-12, "{interest}");
    assert!((combined - 2.889943720122283).abs() < 1e-12, "{combined}");
}

#[test]
fn band_table_edge_lookups_and_multi_batch_philox_segments_match_bit_for_bit() {
    use super::band_table::BandTable;

    let table = BandTable::build::<std::convert::Infallible>([0..1, 1..3, 2..2], |step, node| {
        Ok([[0, 1, 2], [100, 101, 102]][step][node])
    })
    .expect("infallible");
    assert_eq!(table.get(0, 0), Some(0));
    assert_eq!(table.get(0, 1), None);
    assert_eq!(table.get(1, 0), None);
    assert_eq!(table.get(1, 1), Some(101));
    assert_eq!(table.get(1, 2), Some(102));
    assert_eq!(table.get(1, 3), None);
    assert_eq!(table.get(2, 2), None);
    assert_eq!(table.get(3, 0), None);

    // >64 steps exercises multiple 64-element Philox batches and segment resume across boundaries.
    let steps = 140;
    let targets = market("band");
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps,
        rate_vol: 0.012,
        hazard_vol: 0.015,
        correlation: Some(0.25),
        rate_mean_reversion: 0.04,
        hazard_mean_reversion: 0.04,
        ..RatesCreditConfig::default()
    });
    tree.calibrate(&targets).expect("calibrate");

    let mut full = Vec::new();
    let mut seg = Vec::new();
    for path_index in 0..8_u64 {
        let antithetic = path_index % 2 == 1;
        tree.sample_path_into(77, path_index, antithetic, &mut full)
            .expect("full path");
        for &(start, end) in &[(0, 64), (63, 129), (64, 140), (128, 140)] {
            let ckpt = full[start].checkpoint().unwrap();
            tree.sample_path_segment_into(77, path_index, antithetic, ckpt, end, &mut seg)
                .expect("segment path");
            assert_eq!(
                seg.as_slice(),
                &full[start..=end],
                "segment [{start}..={end}] diverged on path {path_index}"
            );
        }
    }
}

#[test]
fn captured_joint_tree_retains_zero_and_one_active_axis() -> Result<()> {
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    let targets = RatesCreditCalibrationTargets {
        times: vec![0.0, 0.5, 1.0],
        discount_factors: vec![1.0, 0.98, 0.95],
        integrated_hazards: vec![0.01, 0.02],
        recovery_rate: 0.4,
    };
    // A default-free unit claim at the last knot costs the quoted 0.95.
    // The two intervals produce one state per row or widths 1, 2, 3.
    for (rate_vol, hazard_vol, nodes, edges) in
        [(0.0, 0.0, 3, 2), (0.01, 0.0, 6, 6), (0.0, 0.005, 6, 6)]
    {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 2,
            rate_vol,
            hazard_vol,
            ..Default::default()
        });
        tree.calibrate(&targets)?;
        let (_, topology) = with_capture(Some(&request), || tree.capture_topology())?;
        let (price, rollback) = with_capture(Some(&request), || {
            tree.price_with_node_coupons(LatticeSpread::continuous(0.0), &TerminalClaim(1.0), &[])
        })?;
        assert!((price - 0.95).abs() < 1e-12);
        for capture in [topology, rollback] {
            let data = capture.expect("captured").tree.expect("tree");
            data.validate()?;
            assert_eq!(data.nodes.len(), nodes);
            assert_eq!(data.edges.len(), edges);
        }
    }
    Ok(())
}
