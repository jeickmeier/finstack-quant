use crate::invalid_discount::InvalidAfter;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};

use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use time::Month;

fn test_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                .expect("Valid date"),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve")
}

// Independent NumPy lattices. At each level a three-point Vandermonde
// solve matches the exact OU moments, bisection fits the drift to the
// log-linearly interpolated discount and matrix propagation gives the
// Arrow–Debreu prices. Units are currency per unit of terminal redemption.
#[derive(serde::Deserialize)]
struct StateLevel {
    step: usize,
    time: f64,
    discount: f64,
    states: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct StatePrices {
    base: [StateLevel; 5],
    steep: [StateLevel; 6],
    low: [StateLevel; 1],
    high: [StateLevel; 4],
}

fn state_prices() -> StatePrices {
    serde_json::from_str(include_str!("../fixtures/hull_white_ou_states.json")).unwrap()
}

fn assert_state_level(tree: &HullWhiteTree, curve: &DiscountCurve, level: &StateLevel) {
    let step = tree.step_at_time(level.time).unwrap();
    assert_eq!(step, level.step);
    assert_eq!(
        tree.time_at_step(step).expect("valid lattice index"),
        level.time
    );
    assert!((curve.df(level.time).unwrap() - level.discount).abs() < 1e-12);
    assert_eq!(
        tree.num_nodes(step).expect("valid lattice index"),
        level.states.len()
    );
    for (node, &expected) in level.states.iter().enumerate() {
        let actual = tree.state_price(step, node).expect("valid lattice index");
        // Absolute tolerance covers 200 levels of accumulated binary64 noise.
        assert!(
            (actual - expected).abs() < 1e-12,
            "step {step}, state {node}, {actual} vs {expected}"
        );
    }
}

#[test]
fn capture_hull_white_follows_actual_grid_and_owner_decisions() -> Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    use finstack_quant_models::trees::tree_framework::NodeClaim;

    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(0.03, 0.01, 8),
        &test_discount_curve(),
        2.0,
        &[0.37],
    )?;
    let end = tree.num_steps();
    let event = tree.step_at_time(0.37)?;
    let terminal = vec![1.0; tree.num_nodes(end).expect("valid lattice index")];
    let price = || {
        tree.backward_induction(&terminal, |step, values, observed| {
            if step == event {
                let claims: Vec<_> = values
                    .iter()
                    .map(|&hold| NodeClaim {
                        hold,
                        recovery: None,
                        floor: Some(1.5),
                        cap: None,
                        cashflow: 0.0,
                    })
                    .collect();
                finstack_quant_models::trees::tree_framework::resolve_level(&claims, values)?;
                if let Some(nodes) = observed {
                    for (node, claim) in nodes.iter_mut().zip(claims) {
                        node.set_claim(claim);
                    }
                }
            }
            Ok(())
        })
    };
    // Unit claim exercised at 1.5 on the 0.37y curve point.
    let expected = 1.4833173262040924;
    let uncaptured = price()?;
    assert!((uncaptured - expected).abs() < 1e-12);
    let request = CaptureRequest {
        tree: Some(TreeWindow {
            start_step: event,
            levels: 2,
            ..Default::default()
        }),
        paths: None,
    };
    let (actual, capture) = with_capture(Some(&request), price)?;
    let data = capture.unwrap().tree.unwrap();
    data.validate()?;
    assert_eq!(actual.to_bits(), uncaptured.to_bits());
    assert_eq!(data.root_value, Some(uncaptured));
    assert!(data.truncated);
    assert_eq!(data.nodes[0].time, 0.37);
    assert_eq!(data.nodes[0].decision.as_deref(), Some("put"));
    assert_eq!(data.nodes[0].value, Some(1.5));
    // The first interval is 0.37 years. Matching the next OU moments
    // on a seven-step subdivision of the remaining horizon gives these
    // three ordered down/middle/up rows.
    let transitions = [
        (0, 0, 0.3223159830620861),
        (0, 1, 0.6045666943063166),
        (0, 2, 0.07311732263159731),
        (1, 1, 0.16666666666666666),
        (1, 2, 0.6666666666666666),
        (1, 3, 0.16666666666666666),
        (2, 2, 0.07311732263159731),
        (2, 3, 0.6045666943063166),
        (2, 4, 0.3223159830620861),
    ];
    assert_eq!(event, 1);
    assert_eq!(data.edges.len(), transitions.len());
    for (edge, (parent, child, probability)) in data.edges.iter().zip(transitions) {
        assert_eq!((edge.step, edge.parent, edge.child), (1, parent, child));
        assert!((edge.probability - probability).abs() < 1e-14);
    }
    for (parent, center) in [(0, 1), (1, 2), (2, 3)] {
        assert_eq!(
            tree.branch_center(event, parent)
                .expect("valid lattice index"),
            center
        );
    }
    Ok(())
}

#[test]
fn test_tree_calibration() {
    // Use 200 steps for production-quality < 1 bp calibration
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 5.0, &[]).expect("Calibration should succeed");

    assert_eq!(tree.num_steps(), 200);

    // A misplaced drift can preserve the final value while mispricing
    // earlier states. Check every state directly at all five dates.
    for level in state_prices().base {
        assert_state_level(&tree, &curve, &level);
    }
    let redemption = vec![1.0; tree.num_nodes(200).expect("valid lattice index")];
    let price = tree
        .backward_induction(&redemption, |_, _, _| Ok(()))
        .unwrap();
    assert!((price - 0.85).abs() < 1e-10);
}

#[test]
fn calibration_rejects_invalid_later_discount_targets() {
    // Validate malformed pillars via the real curve builder. A validated
    // 6M curve with no extrapolation exercises a failed second-step lookup.
    let builder = || {
        DiscountCurve::builder("USD-OIS")
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .unwrap(),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
    };
    for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
        assert!(
            builder()
                .knots([(0.0, 1.0), (0.5, 0.985), (1.0, target)])
                .build()
                .is_err()
        );
    }
    let limited = builder().knots([(0.0, 1.0), (0.5, 0.985)]).build().unwrap();
    assert_eq!(limited.df(0.5).unwrap(), 0.985);
    let curve = test_discount_curve();
    let valid = HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 2), &curve, 1.0, &[])
        .expect("valid tree");
    for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
        assert!(valid.bond_price(0, 0, t, &curve).is_err());
    }
    assert!(valid.bond_price(1, 0, 0.0, &curve).is_err());
    assert!(valid.bond_price(0, 1, 0.0, &curve).is_err());
    assert!(valid.bond_price(usize::MAX, 0, 1.0, &curve).is_err());
    let terminal = vec![
        1.0;
        valid
            .num_nodes(valid.num_steps())
            .expect("valid lattice index")
    ];
    let failed = valid.backward_induction(&terminal, |_, _, _| {
        valid.step_at_time(0.37)?;
        Ok(())
    });
    assert!(
        matches!(failed,Err(Error::Validation(msg)) if msg.contains("no grid point at t=0.37"))
    );
    assert!(valid.bond_price(0, 0, 1.0, &limited).is_err());
    assert!(
        valid
            .bond_price(valid.num_steps(), 0, 2.0, &limited)
            .is_err()
    );
    for compounding in [Compounding::Continuous, Compounding::Simple] {
        let config = HullWhiteTreeConfig {
            compounding,
            ..HullWhiteTreeConfig::new(0.03, 0.01, 2)
        };
        assert!(HullWhiteTree::calibrate(config, &limited, 1.0, &[]).is_err());
    }
    // `Discounting` is a public trait: a caller's own curve can return a
    // value the builder above rejects. It is valid through the first step
    // and invalid afterwards, so the tree's own guards must fire.
    for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
        let bad = InvalidAfter {
            curve: &curve,
            valid_until: 0.75,
            df: Some(target),
            forward: Some(target),
        };
        for bond in [
            valid.bond_price(0, 0, 1.0, &bad),
            valid.bond_price(valid.num_steps(), 0, 2.0, &bad),
        ] {
            assert!(
                matches!(&bond, Err(Error::Validation(msg))
                    if msg.contains("node bonds require positive finite curve discounts")),
                "target={target}: {bond:?}"
            );
        }
        for compounding in [Compounding::Continuous, Compounding::Simple] {
            let config = HullWhiteTreeConfig {
                compounding,
                ..HullWhiteTreeConfig::new(0.03, 0.01, 2)
            };
            let failed = HullWhiteTree::calibrate(config, &bad, 1.0, &[]);
            if compounding == Compounding::Simple {
                assert!(failed.is_err());
                continue;
            }
            assert!(
                matches!(&failed, Err(Error::Validation(msg)) if msg.contains(
                    "Hull-White calibration discount factor must be finite and positive"
                )),
                "compounding={compounding:?}, target={target}: {:?}",
                failed.err()
            );
        }
    }
}

#[test]
fn falling_volatility_and_excessive_grids_fail_before_allocating_the_lattice() {
    let curve = test_discount_curve();
    for sigma in [1e-12, 1e-10] {
        let schedule = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, sigma]).unwrap();
        let config = HullWhiteTreeConfig::scheduled(0.03, schedule, 2);
        assert!(matches!(
            HullWhiteTree::calibrate(config, &curve, 2.0, &[]),
            Err(Error::Validation(_))
        ));
    }
    for steps in [usize::MAX, 10_000_000, 10_001] {
        let config = HullWhiteTreeConfig::new(0.03, 0.01, steps);
        assert!(matches!(
            HullWhiteTree::calibrate(config, &curve, 2.0, &[]),
            Err(Error::Validation(_))
        ));
    }
}

#[test]
fn scheduled_tree_includes_volatility_knots_in_grid() {
    let curve = test_discount_curve();
    let schedule = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.02]).expect("schedule");
    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::scheduled(0.03, schedule, 40),
        &curve,
        2.0,
        &[],
    )
    .expect("scheduled tree");

    assert!(
        tree.time_grid()
            .iter()
            .any(|time| (*time - 1.0).abs() < 1.0e-12),
        "volatility knot must be a tree time"
    );
}

#[test]
fn test_tree_calibration_steep_curve() {
    // Regression: on a steep curve the off-by-one drift placement
    // produced 20-40 bp of ZCB bias. The calibrated tree must reprice
    // the input curve at every pillar to well under 0.1 bp.
    let steep_curve = DiscountCurve::builder("USD-OIS-STEEP")
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                .expect("Valid date"),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        // Zero rates rising ~1% -> ~6%: df(t) = exp(-z(t)*t)
        .knots([
            (0.0, 1.0),
            (0.5, 0.9940179640539353),
            (1.0, 0.9821610323583008),
            (2.0, 0.9417645335842487),
            (5.0, 0.7866278610665535),
            (10.0, 0.5488116360940264),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &[])
        .expect("Calibration should succeed");

    for level in state_prices().steep {
        assert_state_level(&tree, &steep_curve, &level);
    }

    // Backward induction of a unit payoff must also recover the curve.
    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step).expect("valid lattice index")];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    assert!((value - 0.5488116360940264).abs() < 1e-10);
}

#[test]
fn test_bond_price_at_maturity() {
    // Use 200 steps for production-quality < 1 bp accuracy
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 2.0, &[]).expect("Calibration should succeed");
    let final_step = tree.num_steps();
    let mid_node = tree.num_nodes(final_step).expect("valid lattice index") / 2;

    // Production standard: < 1 bp error
    let bp = tree
        .bond_price(final_step, mid_node, 2.0, &curve)
        .expect("valid node bond");
    assert_eq!(bp, 1.0);
}

#[test]
fn test_backward_induction_zero_payoff() {
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 10);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

    let terminal = vec![0.0; tree.num_nodes(10).expect("valid lattice index")];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");

    assert!(value.abs() < 1e-10, "Zero payoff should give zero value");
}

#[test]
fn test_backward_induction_unit_payoff() {
    // Use 200 steps for production-quality < 1 bp backward induction
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");
    let final_step = tree.num_steps();

    let terminal = vec![1.0; tree.num_nodes(final_step).expect("valid lattice index")];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");

    assert!((value - 0.97).abs() < 1e-10);
}

#[test]
fn root_bonds_match_the_semiannual_swap_payment_schedule() {
    let curve = test_discount_curve();
    let tree = HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 80), &curve, 5.0, &[])
        .expect("calibration should succeed");
    // Independently log-linearly interpolated USD-OIS discount factors.
    // The swap pricer lives downstream. Check all ten underlying node bonds.
    for (payment_time, expected) in [
        (0.5, 0.985),
        (1.0, 0.97),
        (1.5, 0.9548821916864928),
        (2.0, 0.94),
        (2.5, 0.924364019262725),
        (3.0, 0.9089881277739783),
        (3.5, 0.8938679992034617),
        (4.0, 0.8789993791851514),
        (4.5, 0.8643780841202411),
        (5.0, 0.85),
    ] {
        let price = tree
            .bond_price(0, 0, payment_time, &curve)
            .expect("valid node bond");
        assert!(
            (price - expected).abs() < 1e-12,
            "payment date {payment_time}"
        );
    }
}

#[test]
fn low_kappa_tree_calibrates_and_requires_exact_time_mapping() {
    let curve = test_discount_curve();
    let steps = 80;
    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(0.01, 0.01, steps),
        &curve,
        10.0,
        &[],
    )
    .expect("low-kappa calibration should succeed");

    for t in [
        f64::NAN,
        f64::NEG_INFINITY,
        f64::INFINITY,
        -1.0,
        15.0,
        5.0_f64.next_up(),
    ] {
        assert!(tree.step_at_time(t).is_err());
    }
    assert_eq!(tree.step_at_time(0.0).unwrap(), 0);
    assert_eq!(tree.step_at_time(10.0).unwrap(), steps);

    let midpoint = tree.step_at_time(5.0).unwrap();
    assert_eq!(midpoint, steps / 2);
    assert_state_level(&tree, &curve, &state_prices().low[0]);
}

#[test]
fn higher_volatility_increases_node_rate_dispersion() {
    let curve = test_discount_curve();
    let steps = 60;
    let low_vol = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(0.03, 0.005, steps),
        &curve,
        5.0,
        &[],
    )
    .expect("low-volatility calibration should succeed");
    let high_vol = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(0.03, 0.02, steps),
        &curve,
        5.0,
        &[],
    )
    .expect("high-volatility calibration should succeed");
    // Independent drift bisection at 2.5y and the two extreme OU nodes.
    for (tree, lower, upper) in [
        (&low_vol, -0.04128599167750413, 0.10852670348859181),
        (&high_vol, -0.2649173247441518, 0.33433345592023195),
    ] {
        assert_eq!(tree.num_nodes(30).expect("valid lattice index"), 61);
        assert!((tree.rate_at_node(30, 0).expect("valid lattice index") - lower).abs() < 1e-12);
        assert!((tree.rate_at_node(30, 60).expect("valid lattice index") - upper).abs() < 1e-12);
    }
}

#[test]
fn backward_induction_rejects_mis_sized_terminal_values() {
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 50);
    let curve = test_discount_curve();
    let tree =
        HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

    let expected = tree
        .num_nodes(tree.num_steps())
        .expect("valid lattice index");
    for bad_len in [0, expected - 1, expected + 1] {
        let terminal = vec![1.0; bad_len];
        let err = tree
            .backward_induction(&terminal, |_, _, _| Ok(()))
            .expect_err("mis-sized terminal values must be rejected");
        assert!(
            err.to_string().contains("terminal_values"),
            "error should name terminal_values: {err}"
        );
    }
}

#[test]
fn calibrate_rejects_non_positive_time_to_maturity() {
    // `calibrate` previously never validated `time_to_maturity`: a value
    // of `0` or negative produced `dt <= 0`, and the failure only
    // surfaced much later inside `compute_probabilities` with the
    // confusing message "probabilities require finite, positive inputs".
    // It must instead fail up front with a clear maturity error.
    let curve = test_discount_curve();
    for &bad_t in &[0.0_f64, -1.0, -5.0] {
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
        let err = HullWhiteTree::calibrate(config, &curve, bad_t, &[])
            .expect_err("non-positive time_to_maturity must be rejected");
        match err {
            finstack_quant_core::Error::Validation(msg) => {
                let lower = msg.to_lowercase();
                assert!(
                    lower.contains("maturity") || lower.contains("time"),
                    "error must clearly name the maturity input, got: {msg}"
                );
                assert!(
                    !lower.contains("probabilit"),
                    "error must be the up-front maturity check, not the \
                     downstream probability check: {msg}"
                );
            }
            other => panic!("expected a validation error, got {other:?}"),
        }
    }
}

#[test]
fn calibrate_accepts_small_positive_time_to_maturity() {
    // A genuinely small-but-positive horizon must still calibrate.
    let curve = test_discount_curve();
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 10);
    let tree = HullWhiteTree::calibrate(config, &curve, 0.25, &[])
        .expect("small positive maturity should calibrate");
    assert_eq!(tree.num_steps(), 10);
}

#[test]
fn test_high_kappa_boundary_nodes_hit() {
    // High mean reversion must contain the lattice width: branching
    // centers on the conditional mean x·exp(−κ·dt), so once |j|·(1−exp(−κ·dt))
    // exceeds 0.5 the central child rounds inward and growth stops at
    // roughly j ≈ 0.5/(κ·dt). With κ=0.15, steps=100, T=5 (dt=0.05),
    // that bound is j ≈ 67 (width ≈ 135) versus the uncontained 201.
    let config = HullWhiteTreeConfig::new(0.15, 0.01, 100);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 5.0, &[]).expect("Calibration should succeed");

    // Verify mean reversion actually limits the width well below the
    // uncontained 2·steps + 1 node count.
    let final_width = tree
        .num_nodes(tree.num_steps())
        .expect("valid lattice index");
    assert!(
        final_width < 150,
        "final width {} should be mean-reversion-contained (< 150)",
        final_width
    );

    for level in state_prices().high {
        assert_state_level(&tree, &curve, &level);
    }

    // Unit payoff backward induction should still approximately recover df
    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step).expect("valid lattice index")];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    assert!((value - 0.85).abs() < 1e-10);
}

#[test]
fn calibrate_places_mandatory_dates_on_grid() {
    let curve = test_discount_curve();
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
    // Irregular exercise dates that a uniform 100-step grid over 5y
    // (dt = 0.05) cannot represent exactly.
    let mandatory = [0.7123, 1.234, 2.5, 3.99];
    let tree = HullWhiteTree::calibrate(config, &curve, 5.0, &mandatory)
        .expect("Calibration should succeed");

    for &t in &mandatory {
        let step = tree
            .step_at_time(t)
            .expect("mandatory time must land exactly on a grid point");
        assert_eq!(tree.time_at_step(step).expect("valid lattice index"), t);
    }

    // Total step count stays close to the target.
    let n = tree.num_steps();
    assert!(
        (95..=110).contains(&n),
        "step count {} should stay near the 100-step target",
        n
    );

    // Off-grid events must be supplied as mandatory times.
    assert!(tree.step_at_time(0.7).is_err());
}

#[test]
fn steep_curve_recalibration_with_mandatory_pillars_stays_tight() {
    // Per-step dt regression: a non-uniform grid through every curve
    // pillar must still reprice the steep input curve to < 0.1 bp at
    // every pillar, both via state prices and backward induction.
    let steep_curve = DiscountCurve::builder("USD-OIS-STEEP")
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                .expect("Valid date"),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, 0.9940179640539353),
            (1.0, 0.9821610323583008),
            (2.0, 0.9417645335842487),
            (5.0, 0.7866278610665535),
            (10.0, 0.5488116360940264),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let pillars = [0.5, 1.0, 2.0, 5.0];
    let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &pillars)
        .expect("Calibration should succeed");

    // These pillars align with the independent 0.05y grid. Check the
    // intermediate 8y level and terminal level as well as every pillar.
    for level in state_prices().steep {
        assert_state_level(&tree, &steep_curve, &level);
    }

    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step).expect("valid lattice index")];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    assert!((value - 0.5488116360940264).abs() < 1e-10);
}

#[test]
fn checked_accessors_and_continuous_base_reprice_curve() {
    let curve = test_discount_curve();
    for comp in [
        Compounding::Simple,
        Compounding::Continuous,
        Compounding::Periodic(std::num::NonZeroU32::new(2).expect("non-zero")),
    ] {
        let mut config = HullWhiteTreeConfig::new(0.04, 0.012, 40);
        config.compounding = comp;
        if comp != Compounding::Continuous {
            assert!(HullWhiteTree::calibrate(config, &curve, 5.0, &[1.0, 2.5]).is_err());
            continue;
        }
        let tree = HullWhiteTree::calibrate(config, &curve, 5.0, &[1.0, 2.5])
            .expect("calibration succeeds");
        let n = tree.num_steps();
        let zcb = tree
            .backward_induction(
                &vec![1.0; tree.num_nodes(n).expect("valid lattice index")],
                |_, _, _| Ok(()),
            )
            .expect("backward induction");
        let target = 0.85;
        assert!(
            (zcb - target).abs() < 8.5e-6,
            "comp={comp:?}: zcb={zcb} vs target={target}"
        );
        assert!(tree.probabilities(n + 10, 0).is_err());
        assert!(tree.branch_center(n + 10, 0).is_err());
        assert!(tree.state_price(n + 10, 0).is_err());
        assert!(tree.rate_at_node(n, 0).is_err());
        assert!(tree.dt_at_step(n).is_err());
        assert!(tree.time_at_step(n + 1).is_err());
        assert!(tree.num_nodes(n + 1).is_err());
    }
}

#[test]
fn deterministic_intervals_contract_existing_states_and_expiry_has_no_interval() -> Result<()> {
    let curve = test_discount_curve();
    let expiry =
        HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.0, 0.0, 0), &curve, 0.0, &[0.0])?;
    assert_eq!(expiry.num_nodes(0)?, 1);
    assert!(expiry.calibration_result().is_none());
    assert!(expiry.rate_at_node(0, 0).is_err());
    assert_eq!(expiry.backward_induction(&[-3.0], |_, _, _| Ok(()))?, -3.0);
    let schedule = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, 0.0])?;
    let cfg = HullWhiteTreeConfig::scheduled(std::f64::consts::LN_2, schedule, 2);
    let tree = HullWhiteTree::calibrate(cfg, &curve, 2.0, &[1.0])?;
    assert_eq!(tree.num_nodes(1)?, 3);
    assert_eq!(tree.num_nodes(2)?, 3);
    assert_eq!(tree.probabilities(1, 2)?, (0., 1., 0.));
    assert_eq!(tree.branch_center(1, 2)?, 2);
    assert!(tree.centered_state(2, 2)? > 0.0);
    assert!(tree.centered_state(2, 2)? < tree.centered_state(1, 2)?);
    assert!((tree.backward_induction(&[1.0; 3], |_, _, _| Ok(()))? - 0.94).abs() < 1e-12);
    Ok(())
}

#[test]
fn frozen_grid_retains_exact_knots_and_rejects_missing_events() -> Result<()> {
    use finstack_quant_core::math::time_grid::TimeGrid;
    let grid = TimeGrid::from_times(vec![0.0, 0.125, 1.0])?;
    let curve = test_discount_curve();
    let config = HullWhiteTreeConfig::new(0.0, 0.0, 40);
    let fitted = HullWhiteTree::calibrate_grid(config.clone(), &curve, grid.clone(), &[0.125])?;
    assert_eq!(fitted.time_grid(), &[0.0, 0.125, 1.0]);
    assert_eq!(fitted.num_steps(), 2);
    assert!(
        HullWhiteTree::calibrate_grid(config, &curve, grid.clone(), &[0.12500000000000003])
            .is_err()
    );
    let law = PiecewiseConstantCurve::new(vec![0.0, 0.5], vec![0.0, 0.02])?;
    let scheduled = HullWhiteTreeConfig::scheduled(0.0, law, 2);
    assert!(scheduled.get_sigma().is_err());
    assert!(HullWhiteTree::calibrate_grid(scheduled, &curve, grid, &[]).is_err());
    Ok(())
}

#[test]
fn affine_projection_binds_full_curve_even_when_all_lattice_pillars_match() -> Result<()> {
    let market = test_discount_curve();
    let other = DiscountCurve::builder("USD-OIS")
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0., 1.),
            (0.5, 0.985),
            (1., 0.97),
            (2., 0.94),
            (5., 0.85),
            (10., 0.71),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(0.03, 0.01, 2),
        &market,
        1.,
        &[0.5, 0.5],
    )?;
    assert_eq!(tree.mandatory_times(), &[0.5, 0.5]);
    // Only the 10y knot differs. At the root the two-year bond is the
    // explicit market discount in either source, but reuse requires identity.
    assert!((tree.bond_price(0, 0, 2., &market)? - 0.94).abs() < 1e-14);
    assert!(tree.bond_price(0, 0, 2., &other).is_err());
    assert!(tree.bond_price(2, 1, 1., &other).is_err());
    Ok(())
}

#[test]
fn captured_hull_white_tree_preserves_zero_noise_levels() -> Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let curve = test_discount_curve();
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    // First a sole state, then three arrivals, then a deterministic contraction
    // of those three states. The two-year unit payoff costs the quoted factor.
    let schedule = PiecewiseConstantCurve::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.01, 0.0])?;
    let cfg = HullWhiteTreeConfig::scheduled(0.03, schedule, 3);
    let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![0., 0.5, 1., 2.])?;
    let tree = HullWhiteTree::calibrate_grid(cfg, &curve, grid, &[])?;
    let (pv, captured) = with_capture(Some(&request), || {
        tree.backward_induction(&[1.; 3], |_, _, _| Ok(()))
    })?;
    let data = captured.expect("capture").tree.expect("lattice");
    data.validate()?;
    assert_eq!(data.nodes.len(), 8);
    assert_eq!(data.edges.len(), 7);
    assert!((pv - 0.94).abs() < 1e-12);
    Ok(())
}
