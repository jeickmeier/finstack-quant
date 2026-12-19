//! Independent node grids use NumPy bisection on each Arrow–Debreu
//! discount equation. A three-point Vandermonde system matches the OU
//! drift and variance on the available child offsets, including boundaries.
//! Captured claims and option premiums are independently discounted over
//! these grids. Rate tolerances cover drift-solver error magnified by the
//! inverse step length. Branch probabilities allow only binary64 rounding.
use super::black_karasinski::compute_probabilities;
use super::*;
use crate::test_discounting::InvalidAfter;
use crate::trees::tree_framework::{NodeState, TreeValuator};
use crate::volatility::{VolatilityConvention, convert_atm_volatility};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::{Error, Result};
use time::Month;

const TEST_CURVE_ID: &str = "USD-OIS";

#[test]
fn remediation_invalid_oas_fails_before_rollback() {
    for config in [
        ShortRateTreeConfig::ho_lee(8, 0.01),
        ShortRateTreeConfig::black_karasinski(8, 0.2, 0.1),
    ] {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&create_flat_curve(0.05), 1.0).unwrap();
        for bp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
            assert!(
                tree.price(bp, Compounding::Continuous, &ConstantValuator)
                    .is_err()
            );
        }
        assert!(
            tree.price(0.0, Compounding::Simple, &ConstantValuator)
                .is_err()
        );
    }
}

fn assert_target_guard(result: Result<()>) {
    assert!(
        matches!(&result, Err(Error::Validation(msg))
            if msg.contains("short-rate tree discount factor must be finite and positive")),
        "expected the calibration target guard: {result:?}"
    );
}

fn limited_curve() -> DiscountCurve {
    DiscountCurve::builder(TEST_CURVE_ID)
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 0.99)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .unwrap()
}

#[test]
fn failed_recalibration_preserves_rates_times_and_transition_lattice() {
    let curve = create_flat_curve(0.05);
    for config in [
        ShortRateTreeConfig::ho_lee(8, 0.01),
        ShortRateTreeConfig::bdt(8, 0.2),
        ShortRateTreeConfig::black_karasinski(8, 0.2, 0.1),
    ] {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&curve, 1.0).expect("initial calibration");
        let before = tree.clone();
        let value_before = tree
            .price(
                0.0,
                finstack_quant_core::math::Compounding::Continuous,
                &ConstantValuator,
            )
            .expect("price");
        assert!((value_before - 0.951229424500714).abs() < 1e-9);
        assert!(tree.calibrate(&limited_curve(), 2.0).is_err());
        // A caller's own `Discounting` returning NaN at every time must be
        // stopped by the calibration target guard, not by the curve builder.
        let all_nan = InvalidAfter {
            curve: &curve,
            valid_until: f64::NEG_INFINITY,
            df: Some(f64::NAN),
            forward: Some(f64::NAN),
        };
        assert_target_guard(tree.calibrate(&all_nan, 2.0));
        assert_eq!(tree.time_steps, before.time_steps);
        assert_eq!(tree.rates, before.rates);
        assert_eq!(tree.bk_trinomial.is_some(), before.bk_trinomial.is_some());
        let quality = tree.calibration_result().expect("quality");
        let before_quality = before.calibration_result().expect("previous quality");
        assert_eq!(quality.max_error_bp, before_quality.max_error_bp);
        let value_after = tree
            .price(
                0.0,
                finstack_quant_core::math::Compounding::Continuous,
                &ConstantValuator,
            )
            .expect("price after failure");
        assert_eq!(value_after, value_before);
    }
}

#[test]
fn invalid_later_discount_targets_fail_without_replacing_calibration() {
    // A real curve rejects malformed later pillars at construction. A
    // shorter curve then exercises atomic failure on the second time step.
    for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
        let invalid = DiscountCurve::builder(TEST_CURVE_ID)
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .unwrap(),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, 0.99), (1.0, target)])
            .interp(InterpStyle::LogLinear)
            .build();
        assert!(invalid.is_err(), "target {target}");
    }
    let curve = create_flat_curve(0.02);
    for config in [
        ShortRateTreeConfig::ho_lee(2, 0.01),
        ShortRateTreeConfig::bdt(2, 0.2),
        ShortRateTreeConfig::black_karasinski(2, 0.2, 0.1),
    ] {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&curve, 1.0).expect("valid calibration");
        let previous_rates = tree.rates.clone();
        let previous_error = tree.calibration_result().expect("quality").max_error_bp;
        assert!(tree.calibrate(&limited_curve(), 1.0).is_err());
        assert_eq!(tree.rates, previous_rates);
        assert_eq!(
            tree.calibration_result().unwrap().max_error_bp,
            previous_error
        );
        // The first step is valid; the caller's curve turns invalid at the
        // second. The target guard must fire and keep the prior calibration.
        for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
            let invalid = InvalidAfter {
                curve: &curve,
                valid_until: 0.75,
                df: Some(target),
                forward: Some(target),
            };
            assert_target_guard(tree.calibrate(&invalid, 1.0));
            assert_eq!(tree.rates, previous_rates, "target={target}");
            assert_eq!(
                tree.calibration_result().unwrap().max_error_bp,
                previous_error,
                "target={target}"
            );
        }
    }
}

fn create_test_curve() -> DiscountCurve {
    DiscountCurve::builder(TEST_CURVE_ID)
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                .expect("should succeed"),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94), (5.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed")
}

fn create_flat_curve(rate: f64) -> DiscountCurve {
    DiscountCurve::flat(
        TEST_CURVE_ID,
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap()
}

struct ConstantValuator;

impl TreeValuator for ConstantValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> Result<f64> {
        Ok(1.0)
    }

    fn value_at_node(&self, _state: &NodeState, continuation_value: f64, _dt: f64) -> Result<f64> {
        Ok(continuation_value)
    }
}

struct RateCallValuator {
    strike: f64,
    oas_bp: f64,
    maturity_step: usize,
}

impl RateCallValuator {
    fn check_state(&self, state: &NodeState) -> Result<f64> {
        assert_eq!(state.oas_bp, self.oas_bp);
        assert_eq!((state.df, state.hazard_rate), (None, None));
        let rate = state
            .interest_rate
            .ok_or_else(|| Error::Internal("missing node rate".into()))?;
        assert!(rate.is_finite());
        Ok(rate)
    }
}

impl TreeValuator for RateCallValuator {
    fn value_at_maturity(&self, state: &NodeState) -> Result<f64> {
        assert_eq!(state.step, self.maturity_step);
        let rate = self.check_state(state)?;
        Ok(crate::types::OptionType::Call.intrinsic(rate, self.strike))
    }
    fn value_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<f64> {
        self.check_state(state)?;
        assert!(state.step < self.maturity_step);
        assert!(dt.is_finite() && dt > 0.0);
        Ok(continuation)
    }
}

#[test]
fn test_ho_lee_tree_creation() {
    let tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(50, 0.01));
    assert_eq!(tree.config.steps, 50);
    assert_eq!(tree.config.model, ShortRateModel::HoLee);
    assert_eq!(tree.config.volatility, 0.01);
}

#[test]
fn test_tree_calibration() {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(10, 0.015));
    let curve = create_test_curve();

    let result = tree.calibrate(&curve, 2.0);
    assert!(result.is_ok());

    assert_eq!(tree.rates.len(), 11); // 0 to 10 steps
    assert_eq!(tree.rates[0].len(), 1); // First step has one node
    assert_eq!(tree.rates[10].len(), 11); // Last step has 11 nodes
}

#[test]
fn ho_lee_stored_lattice_prices_zero_coupon_to_calibration_curve() {
    let steps = 12;
    let maturity = 2.0;
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(steps, 0.015));
    let curve = create_test_curve();
    tree.calibrate(&curve, maturity)
        .expect("Ho-Lee calibration");

    let actual = tree
        .price(
            0.0,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("Ho-Lee zero-coupon price");
    let expected = 0.94;

    assert!(
        (actual - expected).abs() < 1e-8,
        "Ho-Lee stored lattice should price a zero coupon to the calibration curve: actual={actual}, expected={expected}"
    );
}

/// calibration must honor `config.compounding`. A
/// Ho-Lee tree configured with non-continuous compounding must reprice
/// the calibration curve to <0.1 bp, because `price()` discounts with the
/// same convention.
#[test]
fn ho_lee_noncontinuous_compounding_reprices_curve() {
    for compounding in [
        Compounding::Simple,
        Compounding::SEMI_ANNUAL,
        Compounding::QUARTERLY,
        Compounding::MONTHLY,
    ] {
        let steps = 24;
        let maturity = 2.0;
        let config = ShortRateTreeConfig::ho_lee(steps, 0.012).with_compounding(compounding);
        let mut tree = ShortRateTree::new(config);
        let curve = create_test_curve();
        tree.calibrate(&curve, maturity)
            .expect("Ho-Lee calibration under non-continuous compounding");

        let quality = tree.calibration_result().expect("quality");
        assert!(
            quality.max_error_bp < 0.1,
            "{compounding:?}: calibration must reprice the curve to <0.1bp, \
             got {quality:?}"
        );

        let actual = tree
            .price(
                0.0,
                finstack_quant_core::math::Compounding::Continuous,
                &ConstantValuator,
            )
            .expect("zero-coupon price");
        let expected = 0.94;
        assert!(
            (actual - expected).abs() < 9.4e-6,
            "{compounding:?}: zero coupon must reprice to <0.1bp: \
             actual={actual}, expected={expected}"
        );
    }
}

/// Quarterly discount factors from independent annual quote conversions.
#[test]
fn tree_compounding_rate_from_df_inverts_df() {
    for (compounding, discounts) in [
        (
            Compounding::Continuous,
            [
                1.0025031276057952,
                1.0,
                0.9937694906233947,
                0.9753099120283326,
            ],
        ),
        (
            Compounding::Simple,
            [
                1.0025062656641603,
                1.0,
                0.9937888198757763,
                0.9756097560975611,
            ],
        ),
        (
            Compounding::SEMI_ANNUAL,
            [
                1.002509414234171,
                1.0,
                0.9938079899999066,
                0.9759000729485332,
            ],
        ),
        (
            Compounding::QUARTERLY,
            [
                1.0025062656641603,
                1.0,
                0.9937888198757763,
                0.9756097560975611,
            ],
        ),
        (
            Compounding::MONTHLY,
            [
                1.002504172460946,
                1.0,
                0.993775951525961,
                0.9754109511329275,
            ],
        ),
    ] {
        for (rate, expected) in [-0.01, 0.0, 0.025, 0.1].into_iter().zip(discounts) {
            let df = compounding.df_from_rate(rate, 0.25).unwrap();
            assert!((df - expected).abs() < 1e-14);
            let recovered = compounding.rate_from_df(expected, 0.25).unwrap();
            assert!((recovered - rate).abs() < 1e-12);
        }
    }
}

#[test]
fn ho_lee_calibration_flags_pathologically_extreme_node_discount_factors() {
    // P0/item-8: Ho-Lee correctly admits negative rates, but with an
    // extreme normal volatility the lattice produces wildly negative node
    // rates whose per-step discount factor `exp(-r*dt)` explodes far above
    // 1. That is a numerical-breakdown signal: the calibration must emit a
    // diagnostic error rather than silently returning an unusable tree.
    //
    // sigma = 8.0 (800%/yr normal vol), 60 steps, T = 30 => dt = 0.5,
    // sigma*sqrt(dt) ~ 5.66 per step; the lowest node after 60 steps sits
    // near -300, so its node DF is exp(150) — astronomically extreme.
    let curve = create_flat_curve(0.03);
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(60, 8.0));

    let result = tree.calibrate(&curve, 30.0);
    assert!(
        result.is_err(),
        "Ho-Lee calibration that yields pathologically extreme node \
         discount factors must report a diagnostic error"
    );
    let msg = result.expect_err("must error").to_string().to_lowercase();
    assert!(
        msg.contains("discount") || msg.contains("rate") || msg.contains("extreme"),
        "error should explain the extreme-node diagnostic, got: {msg}"
    );
}

#[test]
fn ho_lee_calibration_succeeds_for_a_normal_volatility_tree() {
    // The extreme-node guard must not reject ordinary trees: a normal
    // volatility (1%) Ho-Lee tree must still calibrate cleanly even with
    // many steps and a long horizon.
    let curve = create_test_curve();
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(60, 0.01));
    tree.calibrate(&curve, 5.0)
        .expect("a normal-volatility Ho-Lee tree must calibrate");
    tree.calibration_result().expect("quality");
}

#[test]
fn test_rate_access() {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(5, 0.01));
    let curve = create_test_curve();
    tree.calibrate(&curve, 1.0).expect("should succeed");

    let r0 = tree.rate_at_node(0, 0).expect("should succeed");
    assert!(r0 > 0.0);

    let r_final = tree.rate_at_node(5, 2).expect("should succeed");
    assert!(r_final.is_finite());

    assert!(tree.rate_at_node(10, 0).is_err());
    assert!(tree.rate_at_node(0, 5).is_err());

    assert_eq!(tree.time_at_step(0).expect("time"), 0.0);
    assert!(tree.time_at_step(5).expect("time").is_finite());
    assert!(tree.time_at_step(10).is_err());
}

#[test]
fn test_bdt_tree_creation() {
    // BDT with realistic 20% lognormal volatility
    let tree = ShortRateTree::new(ShortRateTreeConfig::bdt(25, 0.20));
    assert_eq!(tree.config.model, ShortRateModel::BlackDermanToy);
    assert_eq!(tree.config.volatility, 0.20);
    assert_eq!(tree.config.mean_reversion, 0.0);
}

#[test]
fn test_bdt_stored_lattice_prices_zero_coupon_to_calibration_curve() {
    let steps = 8;
    let maturity = 2.0;
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(steps, 0.20));
    let curve = create_test_curve();
    tree.calibrate(&curve, maturity).expect("BDT calibration");

    let oas_bp = 0.0;
    let actual = tree
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("BDT zero coupon price");
    let expected = 0.94;

    assert!(
        (actual - expected).abs() < 1e-8,
        "BDT stored lattice should price a zero coupon to the calibration curve: actual={actual}, expected={expected}"
    );
}

#[test]
fn test_bdt_config_uses_binomial_branching_matching_calibration_geometry() {
    let config = ShortRateTreeConfig::bdt(6, 0.20);
    let mut tree = ShortRateTree::new(config);
    let curve = create_test_curve();
    tree.calibrate(&curve, 2.0).expect("BDT calibration");

    assert_eq!(tree.rates.len(), 7);
    let quality = tree.calibration_result().expect("calibration result");
    assert!(quality.max_error_bp.is_finite());

    for (step, rates) in tree.rates.iter().enumerate().take(7) {
        assert_eq!(
            rates.len(),
            step + 1,
            "BDT calibration is binomial-width at step {step}"
        );
    }
}

// Mathematical BDT/BK terminal distributions and trinomial transition weights.
// For bdt200.json, nodes 0..23 test bdt.rs's private [1e-8, 5.0] rate clamp
// guardrail in `bdt_rate_clamp_guardrail_caps_extreme_upper_nodes`, while
// nodes 23..=200 match the unconstrained mathematical BDT lattice.
fn assert_terminal_grid(tree: &ShortRateTree, fixture: &str) {
    assert_terminal_grid_from(tree, fixture, 0);
}

fn assert_terminal_grid_from(tree: &ShortRateTree, fixture: &str, start_node: usize) {
    #[derive(serde::Deserialize)]
    struct Reference {
        terminal: Vec<f64>,
        transition: Vec<[f64; 3]>,
    }
    let reference: Reference = serde_json::from_str(fixture).unwrap();
    assert_eq!(
        tree.rates[tree.config.steps].len(),
        reference.terminal.len()
    );
    for (node, expected) in reference.terminal.into_iter().enumerate().skip(start_node) {
        let actual = tree.rate_at_node(tree.config.steps, node).unwrap();
        assert!(
            (actual - expected).abs() < 2e-8 * expected,
            "node {node} rate {actual} expected {expected}"
        );
    }
    match &tree.bk_trinomial {
        Some(lattice) => {
            assert_eq!(lattice.probs_by_j.len(), reference.transition.len());
            for (&(up, mid, down), expected) in lattice.probs_by_j.iter().zip(reference.transition)
            {
                for (actual, target) in [up, mid, down].into_iter().zip(expected) {
                    assert!((actual - target).abs() < 1e-14);
                }
            }
        }
        None => assert!(reference.transition.is_empty()),
    }
}

#[test]
fn test_bdt_mean_reversion_calibrates_and_tightens_rate_dispersion() {
    let steps = 50;
    let mut tree_no_mr = ShortRateTree::new(ShortRateTreeConfig::bdt(steps, 0.20));
    let mut tree_mr = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(steps, 0.20, 0.05));
    let curve = create_test_curve();

    tree_no_mr.calibrate(&curve, 2.0).expect("BDT(κ=0)");
    tree_mr.calibrate(&curve, 2.0).expect("BK(κ=0.05)");

    let quality = tree_mr.calibration_result().expect("quality");
    assert!(
        quality.is_acceptable(),
        "BK(κ=0.05) calibration: max_error={:.2}bp",
        quality.max_error_bp
    );

    // The independent terminal log-rate standard deviations are
    // 0.2828427125 for BDT and 0.2695290783 for the mean-reverting BK grid.
    assert_terminal_grid(&tree_no_mr, include_str!("bdt50.json"));
    assert_terminal_grid(&tree_mr, include_str!("bk50.json"));
    let option = RateCallValuator {
        strike: 0.04,
        oas_bp: 0.0,
        maturity_step: 50,
    };
    let bdt = tree_no_mr
        .price(0.0, Compounding::Continuous, &option)
        .unwrap();
    let bk = tree_mr
        .price(0.0, Compounding::Continuous, &option)
        .unwrap();
    assert!((bdt - 0.0010331326696834849).abs() < 1e-9);
    assert!((bk - 0.0008948251951258273).abs() < 1e-9);
    // Mean reversion tightens the terminal rate distribution, so the same
    // convex rate claim is worth strictly less on the mean-reverting lattice.
    assert!(
        bk < bdt,
        "mean reversion must cheapen the rate call: bdt={bdt}, bk={bk}"
    );

    let oas_bp = 0.0;
    let zcb = tree_mr
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("ZCB price");
    let target = 0.94;
    assert!(
        (zcb - target).abs() < 1e-6,
        "BK(κ=0.05) should still price ZCBs to curve: got={zcb:.8}, target={target:.8}"
    );
}

/// the BK trinomial lattice reprices the calibration
/// curve to <0.1 bp, both via Arrow-Debreu state prices and via the
/// dedicated backward induction in `price()`.
#[test]
fn bk_trinomial_reprices_curve_to_a_tenth_bp() {
    let steps = 200;
    let maturity = 5.0;
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(steps, 0.20, 0.03));
    let curve = create_test_curve();
    tree.calibrate(&curve, maturity).expect("BK calibration");

    let quality = tree.calibration_result().expect("quality");
    assert!(
        quality.max_error_bp < 0.1,
        "BK calibration must reprice the curve to <0.1bp, got {quality:?}"
    );

    let zcb = tree
        .price(
            0.0,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("ZCB price");
    assert!((zcb - 0.85).abs() < 8.5e-6, "5y ZCB {zcb}");
}

/// as Δt → 0 the terminal log-rate dispersion of the
/// BK lattice approaches the OU limit `σ√((1−e^{−2κT})/(2κ))` — about
/// 13% below σ√T at κ = 0.03, T = 10y — instead of growing like σ√T.
#[test]
fn bk_terminal_log_rate_dispersion_matches_ou_limit() {
    let steps = 400;
    let maturity = 10.0;
    let sigma = 0.20;
    let kappa = 0.03;
    let curve = create_flat_curve(0.04);

    let mut tree = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(steps, sigma, kappa));
    tree.calibrate(&curve, maturity).expect("BK calibration");

    // Independent lattice dispersion 0.5486232465 versus the continuous
    // OU limit 0.548447. Check the complete terminal grid and a convex
    // claim sensitive to the resulting distribution.
    assert_terminal_grid(&tree, include_str!("bk400.json"));
    let option = RateCallValuator {
        strike: 0.04,
        oas_bp: 0.0,
        maturity_step: 400,
    };
    let price = tree.price(0.0, Compounding::Continuous, &option).unwrap();
    assert!((price - 0.005685586979482783).abs() < 1e-9);
}

/// as κ → 0 the trinomial BK lattice converges to the
/// binomial BDT lattice (same continuous model).
#[test]
fn bk_kappa_to_zero_converges_to_bdt() {
    let steps = 200;
    let maturity = 5.0;
    let sigma = 0.20;
    let curve = create_flat_curve(0.04);
    let valuator = RateCallValuator {
        strike: 0.04,
        oas_bp: 0.0,
        maturity_step: 200,
    };
    let oas_bp = 0.0;

    let mut bdt = ShortRateTree::new(ShortRateTreeConfig::bdt(steps, sigma));
    bdt.calibrate(&curve, maturity).expect("BDT(κ=0)");
    let price_bdt = bdt
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &valuator,
        )
        .expect("BDT price");

    let mut bk = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(steps, sigma, 1e-4));
    bk.calibrate(&curve, maturity).expect("BK(κ→0)");
    assert!(bk.bk_trinomial.is_some(), "Black-Karasinski is trinomial");
    let price_bk = bk
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &valuator,
        )
        .expect("BK price");

    // Unconstrained mathematical BDT nodes (23..=200) and BK nodes (0..=400);
    // terminal log-rate deviations of 0.4472135955 and 0.4471023741.
    assert_terminal_grid_from(&bdt, include_str!("bdt200.json"), 23);
    assert_terminal_grid(&bk, include_str!("bk200.json"));
    assert!((price_bdt - 0.005765670747397457).abs() < 1e-9);
    assert!((price_bk - 0.00576466888145063).abs() < 1e-9);
    // As κ → 0 the two lattices must agree on the convex claim.
    assert!(
        price_bdt > 0.0 && price_bk > 0.0,
        "rate-call prices must be positive: bdt={price_bdt}, bk={price_bk}"
    );
    let rel = ((price_bk - price_bdt) / price_bdt).abs();
    assert!(
        rel < 0.05,
        "κ→0 BK lattice should converge to BDT: bdt={price_bdt:.8}, \
         bk={price_bk:.8} (rel diff {rel:.4})"
    );
}

#[test]
fn bdt_rate_clamp_guardrail_caps_extreme_upper_nodes() {
    let curve = create_flat_curve(0.04);
    let mut bdt = ShortRateTree::new(ShortRateTreeConfig::bdt(200, 0.20));
    bdt.calibrate(&curve, 5.0).expect("BDT(200, 0.20)");
    for node in 0..23 {
        assert_eq!(bdt.rate_at_node(200, node).unwrap(), 5.0);
    }
    assert!(bdt.rate_at_node(200, 23).unwrap() < 5.0);

    let mut wide = ShortRateTree::new(ShortRateTreeConfig::bdt(200, 8.0));
    let err = wide
        .calibrate(&curve, 5.0)
        .expect_err("extreme BDT volatility should fail calibration");
    let msg = err.to_string();
    assert!(
        msg.contains("node-rate clamp")
            || msg.contains("did not converge")
            || msg.contains("solver failed"),
        "unexpected BDT error: {msg}"
    );
}

#[test]
fn test_lognormal_to_normal_vol_conversion() {
    let lognormal_vol = 0.20; // 20%
    let rate_level = 0.05; // 5%

    let normal = convert_atm_volatility(
        lognormal_vol,
        VolatilityConvention::Lognormal,
        VolatilityConvention::Normal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");

    // Independent ATM Black premium converted to normal quote units.
    assert!((normal - 0.009983358303600337).abs() < 1e-12);
    let recovered = convert_atm_volatility(
        0.009983358303600337,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");
    assert!(
        (recovered - lognormal_vol).abs() < 1e-10,
        "Round-trip failed: got {recovered}, expected {lognormal_vol}"
    );
}

#[test]
fn test_calibration_result_quality_helpers_cover_thresholds() {
    let good = TreeCalibrationResult {
        max_error_bp: 0.05,
        max_error_step: 2,
    };
    assert!(good.is_acceptable());

    let acceptable_only = TreeCalibrationResult {
        max_error_bp: 0.5,
        max_error_step: 3,
    };
    assert!(acceptable_only.is_acceptable());

    let poor = TreeCalibrationResult {
        max_error_bp: 2.0,
        max_error_step: 1,
    };
    assert!(!poor.is_acceptable());
}

#[test]
fn invalid_compounding_is_never_repaired() {
    assert!(Compounding::Simple.df_from_rate(-1.0, 1.0).is_err());
    for compounding in [
        Compounding::Simple,
        Compounding::SEMI_ANNUAL,
        Compounding::MONTHLY,
    ] {
        let mut tree =
            ShortRateTree::new(ShortRateTreeConfig::ho_lee(4, 0.01).with_compounding(compounding));
        tree.calibrate(&create_flat_curve(-0.005), 1.0).unwrap();
        let pv = tree
            .price(0.0, Compounding::Continuous, &ConstantValuator)
            .unwrap();
        assert!((pv - 1.005012520859401).abs() < 1e-9);
        assert!(compounding.df_from_rate(-100.0, 0.25).is_err());
        assert!(
            tree.price(-1_000_000.0, compounding, &ConstantValuator)
                .is_err()
        );
    }
}

#[test]
fn bdt_calibrates_near_zero_flat_curve() {
    let curve = create_flat_curve(0.0001);
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(12, 0.20));

    tree.calibrate(&curve, 2.0)
        .expect("near-zero BDT calibration");

    let quality = tree.calibration_result().expect("quality");
    assert!(quality.is_acceptable(), "quality={quality:?}");
    for step in 0..=12 {
        for node in 0..=step {
            let rate = tree.rate_at_node(step, node).expect("rate");
            assert!(rate.is_finite() && rate > 0.0, "rate={rate}");
        }
    }
}

#[test]
fn bdt_calibrates_high_rate_flat_curve_with_finite_rates() {
    let curve = create_flat_curve(0.75);
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(12, 0.20));

    tree.calibrate(&curve, 2.0)
        .expect("high-rate BDT calibration");

    let quality = tree.calibration_result().expect("quality");
    assert!(quality.is_acceptable(), "quality={quality:?}");
    for step in 0..=12 {
        for node in 0..=step {
            let rate = tree.rate_at_node(step, node).expect("rate");
            assert!(rate.is_finite() && rate > 0.0, "rate={rate}");
        }
    }
}

#[test]
fn bdt_calibration_fails_when_node_rate_clamp_engages_materially() {
    // P0-6: BDT clamps every node rate to `[1e-8, 5.0]` inside the Brent
    // objective. For a tree that is too wide (high vol, many steps, long
    // horizon) the clamp saturates nodes with material Arrow-Debreu
    // weight, the objective stops responding to `alpha`, and the
    // calibrated tree silently *fails* to reprice the curve (here by many
    // thousands of basis points). Calibration must NOT report success in
    // that case — it must return an explicit error rather than a
    // quietly-mispriced tree.
    //
    // sigma = 1.50, 120 steps, T = 60 => step_vol ~ 1.50*sqrt(0.5) ~ 1.06,
    // u ~ 2.89; the lattice is so wide the clamp wrecks repricing.
    let curve = create_flat_curve(0.05);
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(120, 1.50));

    let result = tree.calibrate(&curve, 60.0);
    assert!(
        result.is_err(),
        "a BDT calibration whose node-rate clamp engages materially must \
         fail explicitly, not return a silently-mispriced tree"
    );
    let msg = result.expect_err("must error").to_string().to_lowercase();
    assert!(
        msg.contains("clamp") || msg.contains("reprice") || msg.contains("calibrat"),
        "error should explain the calibration / clamp failure, got: {msg}"
    );
}

#[test]
fn bdt_calibration_succeeds_for_a_normal_well_posed_tree() {
    // The clamp-engagement guard must not be over-eager: an ordinary
    // BDT tree (moderate vol, moderate horizon) whose node rates stay
    // comfortably inside `[1e-8, 5.0]` must still calibrate cleanly.
    let curve = create_test_curve();
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(40, 0.20));
    tree.calibrate(&curve, 5.0)
        .expect("a well-posed BDT tree must calibrate");
    let quality = tree.calibration_result().expect("quality");
    assert!(quality.is_acceptable(), "quality={quality:?}");
}

#[test]
fn test_config_ho_lee_factory() {
    let config = ShortRateTreeConfig::ho_lee(100, 0.008);
    assert_eq!(config.steps, 100);
    assert_eq!(config.model, ShortRateModel::HoLee);
    assert_eq!(config.volatility, 0.008);
    assert_eq!(config.mean_reversion, 0.0);
}

#[test]
fn test_config_bdt_factory() {
    let config = ShortRateTreeConfig::bdt(100, 0.20);
    assert_eq!(config.steps, 100);
    assert_eq!(config.model, ShortRateModel::BlackDermanToy);
    assert_eq!(config.volatility, 0.20);
    assert_eq!(config.mean_reversion, 0.0);
}

#[test]
fn test_config_black_karasinski_factory() {
    let config = ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03);
    assert_eq!(config.steps, 100);
    assert_eq!(config.model, ShortRateModel::BlackKarasinski);
    assert_eq!(config.volatility, 0.20);
    assert_eq!(config.mean_reversion, 0.03);
}

#[test]
fn bdt_rejects_nonzero_mean_reversion() {
    let mut config = ShortRateTreeConfig::bdt(10, 0.20);
    config.mean_reversion = 0.05;
    let mut tree = ShortRateTree::new(config);
    let err = tree
        .calibrate(&create_test_curve(), 2.0)
        .expect_err("BDT with mean reversion must be rejected");
    assert!(
        err.to_string()
            .contains("Black-Derman-Toy has no mean reversion"),
        "unexpected error: {err}"
    );
    assert!(tree.calibration_result().is_none());
}

#[test]
fn black_karasinski_requires_positive_mean_reversion() {
    let curve = create_test_curve();
    for kappa in [0.0, -0.05, f64::NAN, f64::INFINITY] {
        let mut tree = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(10, 0.20, kappa));
        let err = tree
            .calibrate(&curve, 2.0)
            .expect_err("Black-Karasinski needs a positive finite mean reversion");
        assert!(
            err.to_string().contains("mean reversion")
                || err.to_string().contains("mean_reversion"),
            "kappa={kappa}: unexpected error: {err}"
        );
    }
}

#[test]
fn lattice_follows_the_model_variant() {
    let curve = create_test_curve();
    let mut bdt = ShortRateTree::new(ShortRateTreeConfig::bdt(12, 0.20));
    bdt.calibrate(&curve, 2.0).expect("BDT");
    assert!(bdt.bk_trinomial.is_none(), "BDT is binomial");
    let mut bk = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(12, 0.20, 0.05));
    bk.calibrate(&curve, 2.0).expect("BK");
    assert!(bk.bk_trinomial.is_some(), "BK is trinomial");
    assert_eq!(bk.rates[12].len(), 25);
}

#[test]
fn test_calibrate_rejects_zero_steps_and_non_positive_horizon() {
    let curve = create_test_curve();

    let mut zero_steps = ShortRateTree::new(ShortRateTreeConfig::ho_lee(0, 0.01));
    let err = zero_steps
        .calibrate(&curve, 1.0)
        .expect_err("zero steps must be rejected");
    assert!(err.to_string().contains("at least one step"), "{err}");

    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(5, 0.20));
    for ttm in [0.0, -1.0, f64::NAN] {
        let err = tree
            .calibrate(&curve, ttm)
            .expect_err("non-positive horizon must be rejected");
        assert!(err.to_string().contains("time to maturity"), "{err}");
    }
}

#[test]
fn test_price_rejects_uncalibrated_tree() {
    let tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(5, 0.01));
    let err = tree
        .price(
            0.0,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect_err("uncalibrated tree should error");
    assert!(err.to_string().contains("must be calibrated"));
}

#[test]
fn test_ho_lee_rejects_nonzero_mean_reversion() {
    let config = ShortRateTreeConfig {
        steps: 10,
        model: ShortRateModel::HoLee,
        volatility: 0.01,
        mean_reversion: 0.05,
        compounding: Compounding::Continuous,
        curve_fit_tolerance_bp: DEFAULT_CURVE_FIT_TOLERANCE_BP,
    };
    let mut tree = ShortRateTree::new(config);
    let curve = create_test_curve();
    let err = tree
        .calibrate(&curve, 2.0)
        .expect_err("Ho-Lee with mean reversion must be rejected");
    assert!(
        err.to_string().contains("mean reversion"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_ho_lee_allows_zero_mean_reversion() {
    let config = ShortRateTreeConfig {
        steps: 10,
        model: ShortRateModel::HoLee,
        volatility: 0.01,
        mean_reversion: 0.0,
        compounding: Compounding::Continuous,
        curve_fit_tolerance_bp: DEFAULT_CURVE_FIT_TOLERANCE_BP,
    };
    let mut tree = ShortRateTree::new(config);
    let curve = create_test_curve();
    tree.calibrate(&curve, 2.0)
        .expect("Ho-Lee with κ=0 should succeed");
}

#[test]
fn probabilities_fail_fast_when_invalid() {
    let err = compute_probabilities(0.03, 0.25, 0.0, 1, 1).expect_err("should fail");
    match err {
        Error::Validation(msg) => {
            assert!(msg.contains("finite"), "message={msg}");
        }
        other => panic!("expected validation error, got {other:?}"),
    }
}

#[test]
fn interior_probabilities_match_mean_reversion_moments() {
    let (up, mid, down) = compute_probabilities(0.03, 0.05, 0.003872983346207417, 12, 50).unwrap();
    assert!((up - 0.15782866666666662).abs() < 1e-13);
    assert!((mid - 0.6663426666666667).abs() < 1e-13);
    assert!((down - 0.17582866666666666).abs() < 1e-13);
}

#[test]
fn transition_probabilities_match_interior_and_shifted_boundary_moments() {
    type Panel = (f64, f64, f64, usize, Vec<(i32, f64, f64, f64)>);
    let panels: Vec<Panel> =
        serde_json::from_str(include_str!("branch_probabilities.json")).unwrap();
    assert_eq!(panels.len(), 3);
    for ((kappa, dt, dx, cap, rows), count) in panels.into_iter().zip([247, 51, 39]) {
        assert_eq!(rows.len(), count);
        for (j, u, m, d) in rows {
            let (up, mid, down) = compute_probabilities(kappa, dt, dx, j, cap).unwrap();
            assert!(
                (up - u).abs() < 1e-13 && (mid - m).abs() < 1e-13 && (down - d).abs() < 1e-13,
                "kappa={kappa} j={j}"
            );
        }
    }
}

/// Valuator reading every node datum a short-rate tree hands to valuators.
///
/// An input probe, not a financial payoff: it folds the node rate, the OAS,
/// the step and the step length into the value so that any change to the
/// node state or to the backward-induction arithmetic moves the price bits.
struct NodeProbeValuator;

impl NodeProbeValuator {
    fn check_state(state: &NodeState) {
        assert!(state.interest_rate.is_some_and(f64::is_finite));
        assert!((state.oas_bp - 125.0).abs() < 1e-10);
        assert_eq!((state.hazard_rate, state.df), (None, None));
    }
}

impl TreeValuator for NodeProbeValuator {
    fn value_at_maturity(&self, state: &NodeState) -> Result<f64> {
        Self::check_state(state);
        let rate = state
            .interest_rate
            .ok_or_else(|| Error::Internal("probe node missing interest rate".into()))?;
        let oas_bp = state.oas_bp;
        Ok((rate - 0.03).max(0.0) + oas_bp / 10_000.0)
    }

    fn value_at_node(&self, state: &NodeState, continuation_value: f64, dt: f64) -> Result<f64> {
        Self::check_state(state);
        let rate = state.interest_rate.unwrap_or(0.0);
        let oas_bp = state.oas_bp;
        Ok(continuation_value + 1e-3 * rate * dt + 1e-6 * oas_bp + 1e-9 * state.step as f64)
    }
}

/// Bit-exact prices for every lattice with a non-zero OAS: the node state and
/// the OAS argument must not perturb the backward induction arithmetic.
/// The pins are the values recorded with this probe before the test rewrite.
#[test]
fn short_rate_tree_prices_are_bit_pinned() {
    let curve = create_test_curve();
    let bits: Vec<u64> = [
        ShortRateTreeConfig::ho_lee(24, 0.012),
        ShortRateTreeConfig::bdt(24, 0.20),
        ShortRateTreeConfig::black_karasinski(24, 0.20, 0.05),
    ]
    .into_iter()
    .map(|config| {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&curve, 2.0).expect("calibration");
        let oas_bp = 125.0;
        tree.price(oas_bp, Compounding::Continuous, &NodeProbeValuator)
            .expect("price")
            .to_bits()
    })
    .collect();
    assert_eq!(
        bits[..2],
        [4_581_796_644_146_762_626, 4_580_922_846_417_299_881]
    );
    // Black-Karasinski drift calibration gives a different result on
    // Ubuntu 24.04.5, runner image 20261111.127.1, with Rust 1.97.1.
    assert!(
        [4_580_880_735_554_359_575, 4_580_880_735_554_358_924].contains(&bits[2]),
        "Black-Karasinski price moved off the macOS and Linux pins: {bits:?}"
    );
}

/// Nonzero OAS with a unit redemption and a genuine rate-call payoff.
/// Repeatability is checked separately from the independent economics.
#[test]
fn short_rate_tree_prices_with_spread_match_independent_lattices() {
    let curve = create_test_curve();
    let call = RateCallValuator {
        strike: 0.04,
        oas_bp: 125.0,
        maturity_step: 24,
    };
    for (config, expected) in [
        (
            ShortRateTreeConfig::ho_lee(24, 0.012),
            0.0030554034374398803,
        ),
        (ShortRateTreeConfig::bdt(24, 0.2), 0.001018404032719723),
        (
            ShortRateTreeConfig::black_karasinski(24, 0.2, 0.05),
            0.000895404596164155,
        ),
    ] {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&curve, 2.0).unwrap();
        let unit = tree
            .price(125.0, Compounding::Continuous, &ConstantValuator)
            .unwrap();
        assert!((unit - 0.9167913173066327).abs() < 1e-10);
        let premium = tree.price(125.0, Compounding::Continuous, &call).unwrap();
        assert!((premium - expected).abs() < 1e-10, "premium {premium}");
        let repeat = tree.price(125.0, Compounding::Continuous, &call).unwrap();
        assert_eq!(repeat.to_bits(), premium.to_bits());
    }
}

#[test]
fn periodic_oas_is_added_to_each_node_rate_on_its_own_compounding() {
    let curve = create_flat_curve(0.04);
    // Zero volatility: every node carries the flat rate, so the semiannual
    // OAS has the closed form (1 + (z + s) / 2)^(-2T).
    let mut tree = ShortRateTree::new(ShortRateTreeConfig {
        steps: 24,
        model: ShortRateModel::HoLee,
        volatility: 0.0,
        ..ShortRateTreeConfig::default()
    });
    tree.calibrate(&curve, 2.0).expect("calibrate");

    let oas_bp = 150.0;
    let continuous = tree
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("continuous");
    let same = tree
        .price(oas_bp, Compounding::Continuous, &ConstantValuator)
        .expect("continuous via compounding");
    assert_eq!(continuous, same);
    assert!((continuous - 0.8958341352965282).abs() < 1e-10);

    let semiannual = tree
        .price(oas_bp, Compounding::SEMI_ANNUAL, &ConstantValuator)
        .expect("semiannual");
    // Independent semiannual quote conversion with a 150bp additive
    // spread. Separate spread discounting would instead give 0.8959344212.
    assert!((semiannual - 0.8964628746514834).abs() < 1e-10);
}

#[test]
fn bdt_solver_failure_is_immediate_and_preserves_previous_calibration() {
    let curve = create_flat_curve(0.05);
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(4, 0.1));
    tree.calibrate(&curve, 1.0).expect("initial calibration");
    let before = tree.clone();
    // A finite positive discount curve whose 1000% rate lies outside the
    // supported node-rate bound makes the first drift objective unbracketable.
    let unsupported = create_flat_curve(10.0);
    let error = tree
        .calibrate(&unsupported, 1.0)
        .expect_err("unbracketable drift");
    assert!(
        error
            .to_string()
            .contains("BDT calibration solver failed at step 0"),
        "{error}"
    );
    assert_eq!(tree.rates, before.rates);
    assert_eq!(tree.time_steps, before.time_steps);
    assert_eq!(
        tree.calibration_result().expect("quality").max_error_bp,
        before
            .calibration_result()
            .expect("previous quality")
            .max_error_bp
    );
    assert_eq!(
        tree.price(0.0, Compounding::Continuous, &ConstantValuator)
            .expect("price"),
        before
            .price(0.0, Compounding::Continuous, &ConstantValuator)
            .expect("previous price")
    );
}

#[test]
fn capture_rates_matches_pricer_including_branch_switching() -> Result<()> {
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};
    let curve = create_flat_curve(0.05);
    #[derive(serde::Deserialize)]
    struct Reference {
        nodes: Vec<Vec<(f64, f64, Option<f64>)>>,
        edges: Vec<(usize, usize, usize, f64)>,
    }
    let panels: [Reference; 3] = serde_json::from_str(include_str!("captured_nodes.json")).unwrap();
    for (config, reference) in [
        ShortRateTreeConfig::ho_lee(8, 0.01),
        ShortRateTreeConfig::bdt(8, 0.2),
        ShortRateTreeConfig::black_karasinski(8, 0.2, 0.8),
    ]
    .into_iter()
    .zip(panels)
    {
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(&curve, 2.0)?;
        let price = || tree.price(25.0, Compounding::Continuous, &ConstantValuator);
        let request = CaptureRequest {
            tree: Some(TreeWindow {
                levels: 9,
                ..Default::default()
            }),
            paths: None,
        };
        let expected = price()?;
        let (actual, capture) = with_capture(Some(&request), price)?;
        let data = capture.unwrap().tree.unwrap();
        data.validate()?;
        assert!(!data.truncated);
        assert_eq!(expected.to_bits(), actual.to_bits());
        assert_eq!(data.nodes[0].value, Some(expected));
        assert!((actual - 0.9003245225862655).abs() < 1e-10);
        assert_eq!(reference.nodes.len(), 9);
        assert_eq!(data.nodes.len(), reference.nodes.iter().flatten().count());
        for state in &data.nodes {
            let (rate, value, discount) = reference.nodes[state.step][state.index];
            assert_eq!(
                state.short_rate,
                Some(tree.rate_at_node(state.step, state.index)?)
            );
            assert!((state.short_rate.unwrap() - rate).abs() < 2e-10);
            assert!((state.value.unwrap() - value).abs() < 1e-10);
            match discount {
                Some(df) => assert!((state.discount_factor.unwrap() - df).abs() < 1e-10),
                None => assert_eq!(state.discount_factor, None),
            }
        }
        assert_eq!(data.edges.len(), reference.edges.len());
        for (edge, (step, parent, child, probability)) in data.edges.iter().zip(reference.edges) {
            assert_eq!((edge.step, edge.parent, edge.child), (step, parent, child));
            assert!((edge.probability - probability).abs() < 1e-14);
        }
    }
    Ok(())
}
