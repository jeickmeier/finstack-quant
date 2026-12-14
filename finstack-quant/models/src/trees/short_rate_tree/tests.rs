use super::black_karasinski::{compute_probabilities, transition_index, transition_offsets};
use super::*;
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

struct InvalidDiscountCurve<'a>(&'a DiscountCurve);

impl finstack_quant_core::market_data::traits::Discounting for InvalidDiscountCurve<'_> {
    fn id(&self) -> &finstack_quant_core::types::CurveId {
        self.0.id()
    }
    fn base_date(&self) -> finstack_quant_core::dates::Date {
        self.0.base_date()
    }
    fn df(&self, _t: f64) -> Result<f64> {
        Ok(f64::NAN)
    }
    fn instantaneous_forward(&self, _t: f64) -> Result<f64> {
        Ok(f64::NAN)
    }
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
        assert!(tree.calibrate(&InvalidDiscountCurve(&curve), 2.0).is_err());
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
    struct InvalidLaterDiscount<'a> {
        curve: &'a DiscountCurve,
        target: f64,
    }
    impl finstack_quant_core::market_data::traits::Discounting for InvalidLaterDiscount<'_> {
        fn id(&self) -> &finstack_quant_core::types::CurveId {
            self.curve.id()
        }
        fn base_date(&self) -> finstack_quant_core::dates::Date {
            self.curve.base_date()
        }
        fn df(&self, time: f64) -> Result<f64> {
            if time < 0.75 {
                self.curve.df(time)
            } else {
                Ok(self.target)
            }
        }
        fn instantaneous_forward(&self, time: f64) -> Result<f64> {
            if time < 0.75 {
                self.curve.instantaneous_forward(time)
            } else {
                Ok(self.target)
            }
        }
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
        for target in [0.0, -0.1, f64::NAN, f64::INFINITY] {
            let invalid = InvalidLaterDiscount {
                curve: &curve,
                target,
            };
            assert!(tree.calibrate(&invalid, 1.0).is_err(), "target={target}");
            assert_eq!(tree.rates, previous_rates);
            assert_eq!(
                tree.calibration_result()
                    .expect("prior quality")
                    .max_error_bp,
                previous_error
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
    let knots = [0.0, 0.25, 0.5, 1.0, 2.0, 5.0]
        .into_iter()
        .map(|t| (t, (-rate * t).exp()));
    DiscountCurve::builder(TEST_CURVE_ID)
        .base_date(
            finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
                .expect("should succeed"),
        )
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed")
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
}

impl TreeValuator for RateCallValuator {
    fn value_at_maturity(&self, state: &NodeState) -> Result<f64> {
        let rate = state
            .interest_rate
            .ok_or_else(|| Error::Internal("rate-call node missing interest rate".into()))?;
        Ok((rate - self.strike).max(0.0))
    }

    fn value_at_node(&self, _state: &NodeState, continuation_value: f64, _dt: f64) -> Result<f64> {
        Ok(continuation_value)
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
    let expected = curve.df(maturity).expect("valid");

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
        let expected = curve.df(maturity).expect("valid");
        assert!(
            ((actual - expected) / expected).abs() * 10_000.0 < 0.1,
            "{compounding:?}: zero coupon must reprice to <0.1bp: \
             actual={actual}, expected={expected}"
        );
    }
}

/// `rate_from_df` inverts `df` for every convention.
#[test]
fn tree_compounding_rate_from_df_inverts_df() {
    for compounding in [
        Compounding::Continuous,
        Compounding::Simple,
        Compounding::SEMI_ANNUAL,
        Compounding::QUARTERLY,
        Compounding::MONTHLY,
    ] {
        for rate in [-0.01, 0.0, 0.025, 0.10] {
            let dt = 0.25;
            let df = compounding.df_from_rate(rate, dt).unwrap();
            let recovered = compounding.rate_from_df(df, dt).unwrap();
            assert!(
                (recovered - rate).abs() < 1e-12,
                "{compounding:?}: rate_from_df(df({rate})) = {recovered}"
            );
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
fn test_bdt_calibration_populates_quality_metrics() {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::bdt(6, 0.20));
    let curve = create_test_curve();

    tree.calibrate(&curve, 2.0).expect("should succeed");

    assert_eq!(tree.rates.len(), 7);
    let quality = tree.calibration_result().expect("calibration result");
    assert!(quality.max_error_bp.is_finite());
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
    let expected = curve.df(maturity).expect("valid");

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

    for step in 0..=6 {
        assert_eq!(
            tree.rates[step].len(),
            step + 1,
            "BDT calibration is binomial-width at step {step}"
        );
    }
}

/// Terminal probability distribution over the BK trinomial lattice
/// (transition-probability measure, no discounting). Returns the node
/// probabilities and the terminal x-values `x = ln r − a_N`.
fn bk_terminal_x_distribution(tree: &ShortRateTree) -> (Vec<f64>, Vec<f64>) {
    let lattice = tree.bk_trinomial.as_ref().expect("BK trinomial lattice");
    let steps = tree.config.steps;
    let j_max = lattice.j_max;
    let dt = tree.time_steps[1] - tree.time_steps[0];
    let dx = tree.config.volatility * (3.0 * dt).sqrt();

    let mut dist = vec![1.0];
    for step in 0..steps {
        let curr_j_max = step.min(j_max);
        let next_j_max = (step + 1).min(j_max);
        let boundary = if curr_j_max == next_j_max {
            curr_j_max
        } else {
            usize::MAX
        };
        let mut next = vec![0.0; 2 * next_j_max + 1];
        for (j, &pj) in dist.iter().enumerate() {
            let j_signed = j as i32 - curr_j_max as i32;
            for (offset, p) in transition_offsets(j_signed, boundary, lattice.probs_at(j_signed)) {
                if let Some(idx) = transition_index(j_signed, offset, next_j_max) {
                    next[idx] += pj * p;
                }
            }
        }
        dist = next;
    }

    let term_j_max = steps.min(j_max);
    let xs: Vec<f64> = (0..dist.len())
        .map(|j| (j as i32 - term_j_max as i32) as f64 * dx)
        .collect();
    (xs, dist)
}

fn weighted_std(values: &[f64], weights: &[f64]) -> f64 {
    let total: f64 = weights.iter().sum();
    let mean: f64 = values.iter().zip(weights).map(|(v, w)| v * w).sum::<f64>() / total;
    let var: f64 = values
        .iter()
        .zip(weights)
        .map(|(v, w)| w * (v - mean) * (v - mean))
        .sum::<f64>()
        / total;
    var.sqrt()
}

/// The trinomial Black-Karasinski lattice still reprices the curve and
/// tightens the (probability-weighted) terminal log-rate dispersion
/// relative to Black-Derman-Toy.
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

    // Probability-weighted terminal ln-rate dispersion: κ > 0 tightens it.
    // Binomial κ=0 tree: terminal distribution is Binomial(steps, 1/2).
    let ln_rates_no_mr: Vec<f64> = tree_no_mr.rates[steps].iter().map(|r| r.ln()).collect();
    let mut binom_weights = vec![0.0_f64; steps + 1];
    let mut c = 1.0_f64;
    for (k, w) in binom_weights.iter_mut().enumerate() {
        *w = c * 0.5_f64.powi(steps as i32);
        c = c * (steps - k) as f64 / (k + 1) as f64;
    }
    let std_no_mr = weighted_std(&ln_rates_no_mr, &binom_weights);

    let (xs_mr, dist_mr) = bk_terminal_x_distribution(&tree_mr);
    let std_mr = weighted_std(&xs_mr, &dist_mr);

    assert!(
        std_mr < std_no_mr,
        "mean reversion should tighten terminal log-rate dispersion: \
         no_mr={std_no_mr:.6}, mr={std_mr:.6}"
    );

    let oas_bp = 0.0;
    let zcb = tree_mr
        .price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &ConstantValuator,
        )
        .expect("ZCB price");
    let target = curve.df(2.0).expect("valid");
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
    let target = curve.df(maturity).expect("valid");
    let error_bp = ((zcb - target) / target).abs() * 10_000.0;
    assert!(
        error_bp < 0.1,
        "BK backward induction must reprice ZCB to <0.1bp: \
         got={zcb:.8}, target={target:.8} ({error_bp:.4}bp)"
    );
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

    let (xs, dist) = bk_terminal_x_distribution(&tree);
    let std_x = weighted_std(&xs, &dist);

    let target = sigma * ((1.0 - (-2.0 * kappa * maturity).exp()) / (2.0 * kappa)).sqrt();
    let no_mr = sigma * maturity.sqrt();

    assert!(
        ((std_x - target) / target).abs() < 0.02,
        "terminal log-rate dispersion should match the OU limit: \
         got {std_x:.6}, target {target:.6} (σ√T = {no_mr:.6})"
    );
    assert!(
        std_x < 0.95 * no_mr,
        "dispersion must be materially below the κ=0 value σ√T: \
         got {std_x:.6} vs σ√T = {no_mr:.6}"
    );
}

/// as κ → 0 the trinomial BK lattice converges to the
/// binomial BDT lattice (same continuous model).
#[test]
fn bk_kappa_to_zero_converges_to_bdt() {
    let steps = 200;
    let maturity = 5.0;
    let sigma = 0.20;
    let curve = create_flat_curve(0.04);
    let valuator = RateCallValuator { strike: 0.04 };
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

    // Tiny terminal dispersion check: at κ→0 the OU limit is σ√T.
    let (xs, dist) = bk_terminal_x_distribution(&bk);
    let std_x = weighted_std(&xs, &dist);
    let target = sigma * maturity.sqrt();
    assert!(
        ((std_x - target) / target).abs() < 0.01,
        "κ→0 dispersion should approach σ√T: got {std_x:.6}, target {target:.6}"
    );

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
fn test_normal_to_lognormal_vol_conversion() {
    let normal_vol = 0.01; // 100 bp
    let rate_level = 0.05; // 5%

    let lognormal = convert_atm_volatility(
        normal_vol,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");

    // Roughly normal_vol / rate_level.
    assert!(
        lognormal > 0.15 && lognormal < 0.25,
        "lognormal vol {lognormal} out of range"
    );

    let recovered = convert_atm_volatility(
        lognormal,
        VolatilityConvention::Lognormal,
        VolatilityConvention::Normal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");
    assert!(
        (recovered - normal_vol).abs() < 1e-10,
        "Round-trip failed: got {recovered}, expected {normal_vol}"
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

    // Roughly lognormal_vol * rate_level.
    assert!(
        normal > 0.005 && normal < 0.015,
        "normal vol {normal} out of range"
    );

    let recovered = convert_atm_volatility(
        normal,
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
fn test_vol_conversion_roundtrip() {
    let original_normal = 0.012; // 120 bp
    let rate_level = 0.045; // 4.5%

    let lognormal = convert_atm_volatility(
        original_normal,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");
    let back_to_normal = convert_atm_volatility(
        lognormal,
        VolatilityConvention::Lognormal,
        VolatilityConvention::Normal,
        rate_level,
        1.0,
        1e-12,
        1e-9,
    )
    .expect("valid conversion");

    assert!(
        (back_to_normal - original_normal).abs() < 1e-6,
        "Roundtrip conversion should be exact"
    );
}

#[test]
fn test_normal_to_lognormal_errors_on_zero_rate() {
    let err = convert_atm_volatility(
        0.01,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        0.0,
        1.0,
        1e-12,
        1e-9,
    )
    .expect_err("should error");
    assert!(!err.to_string().is_empty());
}

#[test]
fn test_normal_to_lognormal_errors_on_negative_rate() {
    let err = convert_atm_volatility(
        0.01,
        VolatilityConvention::Normal,
        VolatilityConvention::Lognormal,
        -0.01,
        1.0,
        1e-12,
        1e-9,
    )
    .expect_err("should error");
    assert!(!err.to_string().is_empty());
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
        let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(4, 0.01));
        tree.config.compounding = compounding;
        tree.calibrate(&create_flat_curve(-0.005), 1.0).unwrap();
        assert!(
            tree.price(0.0, Compounding::Continuous, &ConstantValuator)
                .unwrap()
                > 1.0
        );
        tree.rates[0][0] = -100.0;
        assert!(
            tree.price(0.0, Compounding::Continuous, &ConstantValuator)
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
fn test_time_accessor_validates_bounds() {
    let mut tree = ShortRateTree::new(ShortRateTreeConfig::ho_lee(5, 0.01));
    let curve = create_test_curve();
    tree.calibrate(&curve, 1.0).expect("should succeed");

    assert_eq!(tree.time_at_step(0).expect("time"), 0.0);
    assert!(tree.time_at_step(5).expect("time").is_finite());
    assert!(tree.time_at_step(10).is_err());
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
    let kappa = 0.03;
    let dt = 0.05;
    let dx = 0.01 * (3.0_f64 * dt).sqrt();
    let j = 12;
    let j_max = 50;

    let (p_up, p_mid, p_down) =
        compute_probabilities(kappa, dt, dx, j, j_max).expect("probabilities");

    let m = kappa * dt;
    let expected_mean_offset = -(j as f64) * m;
    let expected_second_moment = 1.0 / 3.0 + expected_mean_offset * expected_mean_offset;

    let actual_mean_offset = p_up - p_down;
    let actual_second_moment = p_up + p_down;

    assert!(
        (actual_mean_offset - expected_mean_offset).abs() < 1e-12,
        "mean offset should pull positive j back toward zero: actual={actual_mean_offset}, expected={expected_mean_offset}"
    );
    assert!(
        (actual_second_moment - expected_second_moment).abs() < 1e-12,
        "second moment mismatch: actual={actual_second_moment}, expected={expected_second_moment}"
    );
    assert!((p_up + p_mid + p_down - 1.0).abs() < 1e-12);
}

#[test]
fn boundary_probabilities_match_shifted_branch_moments() {
    let kappa = 0.15;
    let dt = 0.05;
    let dx = 0.01 * (3.0_f64 * dt).sqrt();
    let j_max = 25;

    let (p_upper_0, p_upper_m1, p_upper_m2) =
        compute_probabilities(kappa, dt, dx, j_max as i32, j_max)
            .expect("upper boundary probabilities");
    let m = kappa * dt;
    let upper_expected_mean = -(j_max as f64) * m;
    let upper_expected_second = 1.0 / 3.0 + upper_expected_mean * upper_expected_mean;
    let upper_mean = -p_upper_m1 - 2.0 * p_upper_m2;
    let upper_second = p_upper_m1 + 4.0 * p_upper_m2;

    assert!((upper_mean - upper_expected_mean).abs() < 1e-12);
    assert!((upper_second - upper_expected_second).abs() < 1e-12);
    assert!((p_upper_0 + p_upper_m1 + p_upper_m2 - 1.0).abs() < 1e-12);

    let (p_lower_p2, p_lower_p1, p_lower_0) =
        compute_probabilities(kappa, dt, dx, -(j_max as i32), j_max)
            .expect("lower boundary probabilities");
    let lower_expected_mean = (j_max as f64) * m;
    let lower_expected_second = 1.0 / 3.0 + lower_expected_mean * lower_expected_mean;
    let lower_mean = 2.0 * p_lower_p2 + p_lower_p1;
    let lower_second = 4.0 * p_lower_p2 + p_lower_p1;

    assert!((lower_mean - lower_expected_mean).abs() < 1e-12);
    assert!((lower_second - lower_expected_second).abs() < 1e-12);
    assert!((p_lower_p2 + p_lower_p1 + p_lower_0 - 1.0).abs() < 1e-12);
}

#[test]
fn computed_probabilities_sum_to_one_in_release_builds() {
    // The probability-sum invariant must hold even when `debug_assert!`
    // is compiled out (release builds). Sweep interior and boundary
    // nodes across a range of mean-reversion regimes.
    for &(kappa, dt) in &[(0.03_f64, 0.05_f64), (0.15, 0.05), (0.50, 0.02)] {
        let dx = 0.01 * (3.0 * dt).sqrt();
        let j_max = (0.184 / (kappa * dt)).ceil() as usize;
        for j in -(j_max as i32)..=(j_max as i32) {
            let (p_up, p_mid, p_down) = compute_probabilities(kappa, dt, dx, j, j_max)
                .expect("probabilities should be valid");
            let sum = p_up + p_mid + p_down;
            assert!(
                (sum - 1.0).abs() < 1e-12,
                "probabilities must sum to 1 (kappa={kappa}, j={j}): sum={sum}"
            );
        }
    }
}

/// Valuator reading every node datum a short-rate tree hands to valuators.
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
        tree.price(
            oas_bp,
            finstack_quant_core::math::Compounding::Continuous,
            &NodeProbeValuator,
        )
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

#[test]
fn periodic_oas_is_added_to_each_node_rate_on_its_own_compounding() {
    let base_date = finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
        .expect("valid date");
    let flat_rate = 0.04_f64;
    let curve = DiscountCurve::builder("USD-FLAT")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, (-flat_rate).exp()),
            (2.0, (-2.0 * flat_rate).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat curve");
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
    assert!((continuous - (-2.0 * (flat_rate + 0.015)).exp()).abs() < 1e-10);

    let semiannual = tree
        .price(oas_bp, Compounding::SEMI_ANNUAL, &ConstantValuator)
        .expect("semiannual");
    let z = 2.0 * ((flat_rate / 2.0).exp() - 1.0);
    let expected = (1.0 + (z + 0.015) / 2.0).powf(-4.0);
    assert!(
        (semiannual - expected).abs() < 1e-10,
        "semiannual OAS must add to the semiannual node rate: got {semiannual}, expected {expected}"
    );
    // Compounding the spread on its own would discount more.
    let standalone = (1.0 + z / 2.0).powf(-4.0) * (1.0_f64 + 0.015 / 2.0).powf(-4.0);
    assert!(semiannual > standalone);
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
    for config in [
        ShortRateTreeConfig::ho_lee(8, 0.01),
        ShortRateTreeConfig::bdt(8, 0.2),
        ShortRateTreeConfig::black_karasinski(8, 0.2, 0.8),
    ] {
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
        for state in &data.nodes {
            assert_eq!(
                state.short_rate,
                Some(tree.rate_at_node(state.step, state.index)?)
            );
            if state.step < data.total_steps {
                let mut expectation = 0.0;
                for edge in data
                    .edges
                    .iter()
                    .filter(|e| e.step == state.step && e.parent == state.index)
                {
                    let child = data
                        .nodes
                        .iter()
                        .find(|n| n.step == edge.step + 1 && n.index == edge.child)
                        .unwrap();
                    expectation += edge.probability * child.value.unwrap();
                }
                assert!(
                    (state.value.unwrap() - state.discount_factor.unwrap() * expectation).abs()
                        < 1e-14
                );
            }
        }
    }
    Ok(())
}
