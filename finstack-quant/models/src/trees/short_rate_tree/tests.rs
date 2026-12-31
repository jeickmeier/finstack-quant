//! Independent node grids use NumPy bisection on each Arrow–Debreu
//! discount equation. A three-point Vandermonde system matches the OU
//! drift and variance on the available child offsets, including boundaries.
//! Captured claims and option premiums are independently discounted over
//! these grids. Rate tolerances cover drift-solver error magnified by the
//! inverse step length. Branch probabilities allow only binary64 rounding.
use super::black_karasinski::compute_probabilities;
use super::*;
use crate::test_discounting::InvalidAfter;
use crate::trees::tree_framework::{LatticeSpread, NodeClaim, NodeState, TreeValuator};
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
                tree.price(LatticeSpread::continuous(bp), &ConstantValuator)
                    .is_err()
            );
        }
        assert!(
            tree.price(
                LatticeSpread {
                    compounding: Compounding::Simple,
                    ..LatticeSpread::continuous(0.0)
                },
                &ConstantValuator
            )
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
            .price(LatticeSpread::continuous(0.0), &ConstantValuator)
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
            .price(LatticeSpread::continuous(0.0), &ConstantValuator)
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
    fn claim_at_maturity(&self, _state: &NodeState) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(1.0))
    }

    fn claim_at_node(
        &self,
        _state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(continuation_value))
    }
}

struct StateProbe;

impl TreeValuator for StateProbe {
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim> {
        assert!(state.centered.is_some_and(f64::is_finite));
        assert_eq!(state.centered_hazard, None);
        assert_eq!(state.interest_rate, None);
        assert_eq!(state.df, None);
        assert_eq!(state.base_df, None);
        assert_eq!(state.shift, None);
        assert_eq!(state.oas_bp, 125.0);
        assert_eq!(state.time, 2.0);
        Ok(NodeClaim::settled(1.0))
    }
    fn claim_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<NodeClaim> {
        assert!(state.centered.is_some_and(f64::is_finite));
        assert!(state.interest_rate.is_some_and(f64::is_finite));
        assert_eq!(state.oas_bp, 125.0);
        assert_eq!(state.shift, Some(0.0125));
        assert_eq!(state.oas_basis, Some(Compounding::Continuous));
        assert_eq!(state.base_basis, Some(Compounding::Continuous));
        assert!(state.df.is_some_and(|df| df > 0.0));
        assert!(state.base_df.is_some_and(|df| df > 0.0));
        assert!(dt > 0.0);
        Ok(NodeClaim::settled(continuation))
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

    assert_eq!(tree.rates.len(), 10); // N outgoing rows
    assert_eq!(tree.rates[0].len(), 1); // First step has one node
    assert_eq!(tree.width(10), 11); // Last step has 11 nodes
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
        .price(LatticeSpread::continuous(0.0), &ConstantValuator)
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
            .price(LatticeSpread::continuous(0.0), &ConstantValuator)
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
fn ho_lee_terminal_state_has_no_fictional_extreme_discount() -> Result<()> {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(1, 20.0));
    tree.calibrate(&create_flat_curve(0.0), 1.0)?;
    assert!(tree.rate_at_node(1, 0).is_err());
    assert_eq!(
        tree.price(LatticeSpread::continuous(0.0), &ConstantValuator)?,
        1.0
    );
    Ok(())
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

    assert!(tree.rate_at_node(5, 2).is_err());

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
        .price(LatticeSpread::continuous(oas_bp), &ConstantValuator)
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

    assert_eq!(tree.rates.len(), 6);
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

#[test]
fn bk_replays_all_maturities() {
    let mut tree_mr = ShortRateTree::new(ShortRateTreeConfig::black_karasinski(50, 0.20, 0.05));
    tree_mr.calibrate(&create_test_curve(), 2.0).unwrap();
    let quality = tree_mr.calibration_result().unwrap();
    assert!(quality.max_error_bp <= DEFAULT_CURVE_FIT_TOLERANCE_BP);
    assert!((1..=50).contains(&quality.max_error_step));
    let oas_bp = 0.0;
    let zcb = tree_mr
        .price(LatticeSpread::continuous(oas_bp), &ConstantValuator)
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
        .price(LatticeSpread::continuous(0.0), &ConstantValuator)
        .expect("ZCB price");
    assert!((zcb - 0.85).abs() < 8.5e-6, "5y ZCB {zcb}");
}

// Decision records 004 and 005, independent two-step discount equations.
// The simple Ho–Lee trial centered at the previous rate is outside its domain.
// The upper BDT rate exceeds the retired ceiling of five.
#[test]
fn published_two_step_quotes() -> Result<()> {
    for (config, p2, rates) in [
        (
            ShortRateTreeConfig::ho_lee(2, 2.0),
            1.0101010101010102,
            [-0.5, 3.5],
        ),
        (
            ShortRateTreeConfig::bdt(2, std::f64::consts::LN_2),
            0.24675324675324675,
            [6.0, 1.5],
        ),
    ] {
        let curve = DiscountCurve::builder(TEST_CURVE_ID)
            .base_date(
                finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                    .unwrap(),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.9090909090909091), (2.0, p2)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()?;
        let mut tree = ShortRateTree::new(config.with_compounding(Compounding::Simple));
        tree.calibrate(&curve, 2.0)?;
        assert!((tree.rate_at_node(0, 0)? - 0.1).abs() < 1e-13);
        for (j, r) in rates.into_iter().enumerate() {
            assert!((tree.rate_at_node(1, j)? - r).abs() < 1e-10);
        }
        assert!(
            (tree.price(LatticeSpread::continuous(0.0), &ConstantValuator)? - p2).abs() < 1e-10
        );
    }
    Ok(())
}

#[test]
fn same_grid_zero_noise_has_one_state_and_retains_target_domain() -> Result<()> {
    for cfg in [
        ShortRateTreeConfig::bdt(12, 0.0),
        ShortRateTreeConfig::black_karasinski(12, 0.0, 0.5),
    ] {
        let mut tree = ShortRateTree::new(cfg);
        assert!(tree.calibrate(&create_flat_curve(0.0), 2.0).is_err());
        assert!(tree.calibrate(&create_flat_curve(-0.01), 2.0).is_err());
        tree.calibrate(&create_test_curve(), 2.0)?;
        assert_eq!(tree.width(12), 1);
        assert!(tree.rate_at_node(12, 0).is_err());
        assert!(
            (tree.price(LatticeSpread::continuous(125.0), &StateProbe)? - 0.9167913173066327).abs()
                < 1e-10
        );
    }
    Ok(())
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
fn lattice_limits_apply_before_publication() {
    for (max_pricing_nodes, max_calibration_work) in [(5, 100), (6, 1)] {
        let mut tree = ShortRateTree::new(ShortRateTreeConfig {
            max_pricing_nodes,
            max_calibration_work,
            ..ShortRateTreeConfig::bdt(2, 0.2)
        });
        assert!(tree.calibrate(&create_test_curve(), 2.0).is_err());
        assert!(tree.calibration_result().is_none());
    }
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
            .price(LatticeSpread::continuous(0.0), &ConstantValuator)
            .unwrap();
        assert!((pv - 1.005012520859401).abs() < 1e-9);
        assert!(compounding.df_from_rate(-100.0, 0.25).is_err());
        assert!(
            tree.price(
                LatticeSpread {
                    compounding,
                    ..LatticeSpread::continuous(-1_000_000.0)
                },
                &ConstantValuator
            )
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
    assert!(
        quality.max_error_bp <= DEFAULT_CURVE_FIT_TOLERANCE_BP,
        "quality={quality:?}"
    );
    for step in 0..12 {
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
    assert!(
        quality.max_error_bp <= DEFAULT_CURVE_FIT_TOLERANCE_BP,
        "quality={quality:?}"
    );
    for step in 0..12 {
        for node in 0..=step {
            let rate = tree.rate_at_node(step, node).expect("rate");
            assert!(rate.is_finite() && rate > 0.0, "rate={rate}");
        }
    }
}

#[test]
fn bdt_rejects_unrepresentable_departing_discounts() {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(120, 1.50));
    assert!(tree.calibrate(&create_flat_curve(0.05), 60.0).is_err());
    assert!(tree.calibration_result().is_none());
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
    assert!(
        quality.max_error_bp <= DEFAULT_CURVE_FIT_TOLERANCE_BP,
        "quality={quality:?}"
    );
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
    assert_eq!(bk.width(12), 25);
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
        .price(LatticeSpread::continuous(0.0), &ConstantValuator)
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
        ..ShortRateTreeConfig::ho_lee(10, 0.01)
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
        ..ShortRateTreeConfig::ho_lee(10, 0.01)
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
fn exact_ou_boundary_probabilities() -> Result<()> {
    // Record 006, h=1, kappa=ln(2), J=1. Interior and mirrored edges.
    for (j, weights) in [
        (
            -1,
            [0.041666666666666664, 0.4166666666666667, 0.5416666666666666],
        ),
        (
            0,
            [0.16666666666666666, 0.6666666666666666, 0.16666666666666666],
        ),
        (
            1,
            [0.5416666666666666, 0.4166666666666667, 0.041666666666666664],
        ),
    ] {
        let (up, mid, down) =
            compute_probabilities(std::f64::consts::LN_2, 1.0, std::f64::consts::LN_2, j, 1)?;
        for (got, target) in [up, mid, down].into_iter().zip(weights) {
            assert!((got - target).abs() < 1e-13);
        }
    }
    Ok(())
}

#[test]
fn unit_redemption_with_spread_and_no_terminal_shift() -> Result<()> {
    for cfg in [
        ShortRateTreeConfig::ho_lee(24, 0.012),
        ShortRateTreeConfig::bdt(24, 0.2),
        ShortRateTreeConfig::black_karasinski(24, 0.2, 0.05),
    ] {
        let mut tree = ShortRateTree::new(cfg);
        tree.calibrate(&create_test_curve(), 2.0)?;
        let unit = tree.price(LatticeSpread::continuous(125.0), &StateProbe)?;
        assert!((unit - 0.9167913173066327).abs() < 1e-10);
        assert_eq!(
            unit,
            tree.price(LatticeSpread::continuous(125.0), &StateProbe)?
        );
    }
    Ok(())
}

#[test]
fn periodic_oas_is_added_to_each_node_rate_on_its_own_compounding() {
    let curve = create_flat_curve(0.04);
    // Zero volatility: every node carries the flat rate, so the semiannual
    // OAS has the closed form (1 + (z + s) / 2)^(-2T).
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(24, 0.0));
    tree.calibrate(&curve, 2.0).expect("calibrate");

    let oas_bp = 150.0;
    let continuous = tree
        .price(LatticeSpread::continuous(oas_bp), &ConstantValuator)
        .expect("continuous");
    let same = tree
        .price(LatticeSpread::continuous(oas_bp), &ConstantValuator)
        .expect("continuous via compounding");
    assert_eq!(continuous, same);
    assert!((continuous - 0.8958341352965282).abs() < 1e-10);

    let semiannual = tree
        .price(
            LatticeSpread {
                compounding: Compounding::SEMI_ANNUAL,
                ..LatticeSpread::continuous(oas_bp)
            },
            &ConstantValuator,
        )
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
    tree.config.max_calibration_work = 1;
    assert!(tree.calibrate(&curve, 1.0).is_err());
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
        tree.price(LatticeSpread::continuous(0.0), &ConstantValuator)
            .expect("price"),
        before
            .price(LatticeSpread::continuous(0.0), &ConstantValuator)
            .expect("previous price")
    );
}

#[test]
fn capture_rates_matches_pricer_including_branch_switching() -> Result<()> {
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};
    let curve = create_flat_curve(0.05);
    type CapturedNode = (Option<f64>, f64, Option<f64>);
    #[derive(serde::Deserialize)]
    struct Reference {
        nodes: Vec<Vec<CapturedNode>>,
        edges: Vec<(usize, usize, usize, f64)>,
    }
    let [ho_lee, bdt]: [Reference; 2] =
        serde_json::from_str(include_str!("captured_nodes.json")).unwrap();
    let bk: Reference = serde_json::from_str(include_str!("bk_ou_capture.json")).unwrap();
    let panels = [ho_lee, bdt, bk];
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
        let price = || tree.price(LatticeSpread::continuous(25.0), &ConstantValuator);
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
            if state.step == 8 {
                assert_eq!(state.short_rate, None);
                assert_eq!(state.discount_factor, None);
            } else {
                assert_eq!(
                    state.short_rate,
                    Some(tree.rate_at_node(state.step, state.index)?)
                );
            }
            if let Some(rate) = rate {
                assert!((state.short_rate.unwrap() - rate).abs() < 2e-10);
            } else {
                assert_eq!(state.short_rate, None);
            }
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

/// The old grids extended the last shift into a fictional outgoing row.
/// Keep all five market cases, verify every last departure, and check
/// genuine terminal factors separately. Offline NumPy bisection used
/// positive state-price propagation and dense centered moment solves.
#[test]
fn independent_last_departures_and_terminal_states() -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Reference {
        departure: Vec<f64>,
        terminal_center: Vec<f64>,
        transition: Vec<[f64; 3]>,
    }
    let sloped = create_test_curve();
    let flat = create_flat_curve(0.04);
    for (config, curve, horizon, fixture) in [
        (
            ShortRateTreeConfig::bdt(50, 0.20),
            &sloped,
            2.0,
            include_str!("bdt50.json"),
        ),
        (
            ShortRateTreeConfig::black_karasinski(50, 0.20, 0.05),
            &sloped,
            2.0,
            include_str!("bk50.json"),
        ),
        (
            ShortRateTreeConfig::bdt(200, 0.20),
            &flat,
            5.0,
            include_str!("bdt200.json"),
        ),
        (
            ShortRateTreeConfig::black_karasinski(200, 0.20, 1e-4),
            &flat,
            5.0,
            include_str!("bk200.json"),
        ),
        (
            ShortRateTreeConfig::black_karasinski(400, 0.20, 0.03),
            &flat,
            10.0,
            include_str!("bk400.json"),
        ),
    ] {
        let last = config.steps;
        let mut tree = ShortRateTree::new(config);
        tree.calibrate(curve, horizon)?;
        let panel: Reference = serde_json::from_str(fixture).unwrap();
        assert_eq!(tree.width(last - 1), panel.departure.len());
        assert_eq!(tree.width(last), panel.terminal_center.len());
        for (node, expected) in panel.departure.into_iter().enumerate() {
            let actual = tree.rate_at_node(last - 1, node)?;
            assert!(
                (actual - expected).abs() < 2e-8 * expected,
                "step {last} node {node}: {actual} vs {expected}"
            );
        }
        for (node, expected) in panel.terminal_center.into_iter().enumerate() {
            assert!((tree.centered_state(last, node)? - expected).abs() < 1e-13);
            assert!(tree.rate_at_node(last, node).is_err());
        }
        if let Some(lattice) = &tree.bk_trinomial {
            assert_eq!(lattice.probs_by_j.len(), panel.transition.len());
            for (&(up, mid, down), expected) in lattice.probs_by_j.iter().zip(panel.transition) {
                for (actual, target) in [up, mid, down].into_iter().zip(expected) {
                    assert!((actual - target).abs() < 1e-14);
                }
            }
        } else {
            assert!(panel.transition.is_empty());
        }
    }
    Ok(())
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

#[test]
fn captured_zero_noise_tree_has_one_forward_edge_per_level() -> Result<()> {
    use crate::capture::{CaptureRequest, TreeWindow, with_capture};
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    for cfg in [
        ShortRateTreeConfig::ho_lee(2, 0.0),
        ShortRateTreeConfig::bdt(2, 0.0),
        ShortRateTreeConfig::black_karasinski(2, 0.0, 0.1),
    ] {
        let mut tree = ShortRateTree::new(cfg);
        tree.calibrate(&create_test_curve(), 2.0)?;
        let (pv, capture) = with_capture(Some(&request), || {
            tree.price(LatticeSpread::continuous(125.0), &StateProbe)
        })?;
        let data = capture.expect("capture").tree.expect("lattice");
        data.validate()?;
        assert_eq!(data.nodes.len(), 3);
        assert_eq!(data.edges.len(), 2);
        assert!((pv - 0.9167913173066327).abs() < 1e-10);
    }
    Ok(())
}
