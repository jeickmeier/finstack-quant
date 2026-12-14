use finstack_quant_core::market_data::traits::Discounting;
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
    let terminal = vec![1.0; tree.num_nodes(end)];
    let price = || {
        tree.backward_induction(&terminal, |step, values, observed| {
            if step == event {
                if let Some(nodes) = observed {
                    for (node, &hold) in nodes.iter_mut().zip(values.iter()) {
                        node.set_claim(NodeClaim {
                            hold,
                            recovery: None,
                            floor: Some(1.5),
                            cap: None,
                            cashflow: 0.0,
                        });
                    }
                }
                for value in values {
                    *value = value.max(1.5);
                }
            }
            Ok(())
        })
    };
    let expected = price()?;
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
    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(data.root_value, Some(expected));
    assert!(data.truncated);
    assert_eq!(data.nodes[0].time, 0.37);
    assert_eq!(data.nodes[0].decision.as_deref(), Some("put"));
    assert_eq!(data.nodes[0].value, Some(1.5));
    for edge in &data.edges {
        let center = tree.branch_center(event, edge.parent);
        let (up, mid, down) = tree.probabilities(event, edge.parent);
        assert_eq!(edge.probability, [down, mid, up][edge.child + 1 - center]);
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

    // State prices should sum to discount factors. With the drift α
    // stored at the correct index (B4) the forward induction reprices
    // the curve essentially exactly; 0.1 bp leaves only solver/float
    // headroom. The pre-fix off-by-one bug produced ~0.8 bp errors on
    // this mild curve, which the old 1 bp tolerance could not see.
    for step in [20, 50, 100, 150, 200] {
        let t = tree.time_at_step(step);
        let target_df = curve.df(t).expect("valid");
        let sum_q: f64 = (0..tree.num_nodes(step))
            .map(|j| tree.state_price(step, j))
            .sum();

        let error = (sum_q - target_df).abs();
        let error_bp = (error / target_df) * 10000.0;

        assert!(
            error_bp < 0.1,
            "State price calibration error {:.6} ({:.4} bp) at step {} (t={:.2})",
            error,
            error_bp,
            step,
            t
        );
    }
}

#[test]
fn calibration_rejects_invalid_later_discount_targets() {
    struct InvalidLaterDiscount<'a> {
        curve: &'a DiscountCurve,
        target: f64,
    }
    impl Discounting for InvalidLaterDiscount<'_> {
        fn id(&self) -> &finstack_quant_core::types::CurveId {
            self.curve.id()
        }
        fn base_date(&self) -> finstack_quant_core::dates::Date {
            self.curve.base_date()
        }
        fn df(&self, time: f64) -> finstack_quant_core::Result<f64> {
            if time < 0.75 {
                self.curve.df(time)
            } else {
                Ok(self.target)
            }
        }
        fn instantaneous_forward(&self, time: f64) -> finstack_quant_core::Result<f64> {
            if time < 0.75 {
                self.curve.instantaneous_forward(time)
            } else {
                Ok(self.target)
            }
        }
    }
    let curve = test_discount_curve();
    let valid = HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 2), &curve, 1.0, &[])
        .expect("valid tree");
    for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
        assert!(valid.bond_price(0, 0, t, &curve).is_err());
    }
    assert!(valid.bond_price(1, 0, 0.0, &curve).is_err());
    assert!(valid.bond_price(0, 1, 0.0, &curve).is_err());
    assert!(valid.bond_price(usize::MAX, 0, 1.0, &curve).is_err());
    let terminal = vec![1.0; valid.num_nodes(valid.num_steps())];
    let failed = valid.backward_induction(&terminal, |_, _, _| {
        Err(Error::Validation("exercise lookup failed".into()))
    });
    assert!(matches!(failed, Err(Error::Validation(msg)) if msg == "exercise lookup failed"));
    for compounding in [Compounding::Continuous, Compounding::Simple] {
        for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
            let bad = InvalidLaterDiscount {
                curve: &curve,
                target,
            };
            assert!(valid.bond_price(0, 0, 1.0, &bad).is_err());
            assert!(valid.bond_price(valid.num_steps(), 0, 2.0, &bad).is_err());
            let config = HullWhiteTreeConfig {
                compounding,
                ..HullWhiteTreeConfig::new(0.03, 0.01, 2)
            };
            assert!(
                HullWhiteTree::calibrate(
                    config,
                    &InvalidLaterDiscount {
                        curve: &curve,
                        target
                    },
                    1.0,
                    &[],
                )
                .is_err(),
                "compounding={compounding:?}, target={target}"
            );
        }
    }
}

#[test]
fn falling_volatility_and_excessive_grids_fail_before_allocating_the_lattice() {
    let curve = test_discount_curve();
    for sigma in [1e-12, 1e-10] {
        let schedule = PiecewiseConstantCurve::new(vec![0.0, 1.0], vec![0.01, sigma]).unwrap();
        let config = HullWhiteTreeConfig::new(0.03, 0.01, 2).with_volatility(schedule);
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
        HullWhiteTreeConfig::new(0.03, 0.01, 40).with_volatility(schedule),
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
            (0.5, (-0.012_f64 * 0.5).exp()),
            (1.0, (-0.018_f64 * 1.0).exp()),
            (2.0, (-0.030_f64 * 2.0).exp()),
            (5.0, (-0.048_f64 * 5.0).exp()),
            (10.0, (-0.060_f64 * 10.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &[])
        .expect("Calibration should succeed");

    for step in [10, 20, 40, 100, 160, 200] {
        let t = tree.time_at_step(step);
        let target_df = steep_curve.df(t).expect("valid");
        let sum_q: f64 = (0..tree.num_nodes(step))
            .map(|j| tree.state_price(step, j))
            .sum();

        let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 0.1,
            "Steep-curve calibration error {:.4} bp at step {} (t={:.2})",
            error_bp,
            step,
            t
        );
    }

    // Backward induction of a unit payoff must also recover the curve.
    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step)];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    let target_df = steep_curve.df(10.0).expect("valid");
    let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
    assert!(
        error_bp < 0.1,
        "Steep-curve backward induction error {:.4} bp (value={:.8}, df={:.8})",
        error_bp,
        value,
        target_df
    );
}

#[test]
fn test_bond_price_at_maturity() {
    // Use 200 steps for production-quality < 1 bp accuracy
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 2.0, &[]).expect("Calibration should succeed");
    let final_step = tree.num_steps();
    let mid_node = tree.num_nodes(final_step) / 2;

    // Production standard: < 1 bp error
    let bp = tree
        .bond_price(final_step, mid_node, 2.0, &curve)
        .expect("valid node bond");
    let error_bp = (bp - 1.0).abs() * 10000.0;
    assert!(
        error_bp < 1.0,
        "Bond price at maturity should be 1.0, got {:.8} (error: {:.4} bp)",
        bp,
        error_bp
    );
}

#[test]
fn test_backward_induction_zero_payoff() {
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 10);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

    let terminal = vec![0.0; tree.num_nodes(10)];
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

    let terminal = vec![1.0; tree.num_nodes(final_step)];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");

    let target_df = curve.df(1.0).expect("valid");
    let error = (value - target_df).abs();
    let error_bp = (error / target_df) * 10000.0;

    // Production standard: pricing error < 1 basis point
    assert!(
        error_bp < 1.0,
        "Unit payoff value {:.8} should match df {:.8} (error: {:.4} bp)",
        value,
        target_df,
        error_bp
    );
}

#[test]
fn root_forward_swap_rate_matches_curve_par_rate_within_one_bp() {
    let curve = test_discount_curve();
    let tree = HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 80), &curve, 5.0, &[])
        .expect("calibration should succeed");
    let payment_times: Vec<f64> = (1..=10).map(|period| period as f64 * 0.5).collect();
    let accrual_fractions = [0.5; 10];

    let tree_annuity: f64 = payment_times
        .iter()
        .zip(accrual_fractions.iter())
        .map(|(&payment_time, &accrual)| {
            accrual
                * tree
                    .bond_price(0, 0, payment_time, &curve)
                    .expect("valid node bond")
        })
        .sum();
    let tree_forward =
        (1.0 - tree.bond_price(0, 0, 5.0, &curve).expect("valid node bond")) / tree_annuity;
    let market_annuity: f64 = payment_times
        .iter()
        .zip(accrual_fractions.iter())
        .map(|(&payment_time, &accrual)| accrual * curve.df(payment_time).expect("valid"))
        .sum();
    let market_forward =
        (curve.df(0.0).expect("valid") - curve.df(5.0).expect("valid")) / market_annuity;
    let error_bp = (tree_forward - market_forward).abs() * 10_000.0;

    assert!(
        tree_forward.is_finite() && error_bp < 1.0,
        "root tree forward {tree_forward:.8} must match curve par rate \
         {market_forward:.8} within 1 bp; error={error_bp:.4} bp"
    );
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
    let state_price_sum: f64 = (0..tree.num_nodes(midpoint))
        .map(|node| tree.state_price(midpoint, node))
        .sum();
    let target_df = curve.df(5.0).expect("valid");
    let error_bp = ((state_price_sum - target_df) / target_df).abs() * 10_000.0;
    assert!(
        error_bp < 1.0,
        "low-kappa tree must preserve the curve within 1 bp at 5Y; \
         error={error_bp:.4} bp"
    );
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
    let midpoint = steps / 2;

    let low_spread = low_vol.rate_at_node(midpoint, low_vol.num_nodes(midpoint) - 1)
        - low_vol.rate_at_node(midpoint, 0);
    let high_spread = high_vol.rate_at_node(midpoint, high_vol.num_nodes(midpoint) - 1)
        - high_vol.rate_at_node(midpoint, 0);

    assert!(low_spread.is_finite() && high_spread.is_finite());
    assert!(
        high_spread > low_spread,
        "higher Hull-White sigma must widen node-rate dispersion: \
         low={low_spread:.8}, high={high_spread:.8}"
    );
}

#[test]
fn backward_induction_rejects_mis_sized_terminal_values() {
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 50);
    let curve = test_discount_curve();
    let tree =
        HullWhiteTree::calibrate(config, &curve, 1.0, &[]).expect("Calibration should succeed");

    let expected = tree.num_nodes(tree.num_steps());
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
    // centers on the conditional mean x·(1 − κ·dt), so once |j|·κ·dt
    // exceeds 0.5 the central child rounds inward and growth stops at
    // roughly j ≈ 0.5/(κ·dt). With κ=0.15, steps=100, T=5 (dt=0.05),
    // that bound is j ≈ 67 (width ≈ 135) versus the uncontained 201.
    let config = HullWhiteTreeConfig::new(0.15, 0.01, 100);
    let curve = test_discount_curve();

    let tree =
        HullWhiteTree::calibrate(config, &curve, 5.0, &[]).expect("Calibration should succeed");

    // Verify mean reversion actually limits the width well below the
    // uncontained 2·steps + 1 node count.
    let final_width = tree.num_nodes(tree.num_steps());
    assert!(
        final_width < 150,
        "final width {} should be mean-reversion-contained (< 150)",
        final_width
    );

    // State prices should still approximately match discount factors
    // Relaxed tolerance to 5bp for boundary-heavy scenarios
    for step in [25, 50, 75, 100] {
        let t = tree.time_at_step(step);
        let target_df = curve.df(t).expect("valid");
        let sum_q: f64 = (0..tree.num_nodes(step))
            .map(|j| tree.state_price(step, j))
            .sum();

        let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 5.0,
            "Boundary-heavy calibration error {:.2} bp at step {} (t={:.2})",
            error_bp,
            step,
            t
        );
    }

    // Unit payoff backward induction should still approximately recover df
    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step)];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    let target_df = curve.df(5.0).expect("valid");
    let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
    assert!(
        error_bp < 5.0,
        "Backward induction error {:.2} bp with boundary nodes (value={:.8}, df={:.8})",
        error_bp,
        value,
        target_df
    );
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
        assert_eq!(tree.time_at_step(step), t);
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
            (0.5, (-0.012_f64 * 0.5).exp()),
            (1.0, (-0.018_f64 * 1.0).exp()),
            (2.0, (-0.030_f64 * 2.0).exp()),
            (5.0, (-0.048_f64 * 5.0).exp()),
            (10.0, (-0.060_f64 * 10.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let config = HullWhiteTreeConfig::new(0.03, 0.01, 200);
    let pillars = [0.5, 1.0, 2.0, 5.0];
    let tree = HullWhiteTree::calibrate(config, &steep_curve, 10.0, &pillars)
        .expect("Calibration should succeed");

    for &t in &pillars {
        let step = tree.step_at_time(t).expect("pillar on grid");
        let target_df = steep_curve.df(t).expect("valid");
        let sum_q: f64 = (0..tree.num_nodes(step))
            .map(|j| tree.state_price(step, j))
            .sum();
        let error_bp = ((sum_q - target_df) / target_df).abs() * 10000.0;
        assert!(
            error_bp < 0.1,
            "Steep-curve per-step-dt calibration error {:.4} bp at pillar t={:.2}",
            error_bp,
            t
        );
    }

    let final_step = tree.num_steps();
    let terminal = vec![1.0; tree.num_nodes(final_step)];
    let value = tree
        .backward_induction(&terminal, |_, _, _| Ok(()))
        .expect("terminal values sized to final step");
    let target_df = steep_curve.df(10.0).expect("valid");
    let error_bp = ((value - target_df) / target_df).abs() * 10000.0;
    assert!(
        error_bp < 0.1,
        "Steep-curve per-step-dt backward induction error {:.4} bp",
        error_bp
    );
}

#[test]
fn flat_hull_white_accessors_and_all_compounding_laws_reprice_curve() {
    let curve = test_discount_curve();
    for comp in [
        Compounding::Simple,
        Compounding::Continuous,
        Compounding::Periodic(std::num::NonZeroU32::new(2).expect("non-zero")),
    ] {
        let mut config = HullWhiteTreeConfig::new(0.04, 0.012, 40);
        config.compounding = comp;
        let tree = HullWhiteTree::calibrate(config, &curve, 5.0, &[1.0, 2.5])
            .expect("calibration succeeds");
        let n = tree.num_steps();
        let zcb = tree
            .backward_induction(&vec![1.0; tree.num_nodes(n)], |_, _, _| Ok(()))
            .expect("backward induction");
        let target = curve.df(5.0).expect("df");
        assert!(
            ((zcb - target) / target).abs() * 10_000.0 < 0.1,
            "comp={comp:?}: zcb={zcb} vs target={target}"
        );
        // Out-of-bounds accessor fallbacks remain deterministic.
        assert_eq!(
            tree.probabilities(n + 10, 0),
            (1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0)
        );
        assert_eq!(tree.branch_center(n + 10, 0), 0);
        assert_eq!(tree.state_price(n + 10, 0), 0.0);
    }
}
