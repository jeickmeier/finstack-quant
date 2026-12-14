//! Benchmarks for lattice and tree pricing engines.
//!
//! Covers:
//! - Binomial CRR American put pricing (`BinomialTree`)
//! - Hull-White 1F trinomial calibration and callable-bond backward induction (`HullWhiteTree`)
//! - Short-rate tree calibration and callable-bond pricing (Ho-Lee, BDT, Black-Karasinski)
//! - Two-factor joint rates-credit lattice calibration, pricing, node-coupon folding, and path sampling (`RatesCreditTree`)
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::FloatingRateParams;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::trees::binomial_tree::BinomialTree;
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_min;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::{CallCap, NodeClaim, NodeState, TreeValuator};
use finstack_quant_models::trees::two_factor_rates_credit::{
    NodeCoupon, RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditPathState,
    RatesCreditTree,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use std::hint::black_box;
use time::Month;

/// QuantLib 1.43 `QdFpAmericanEngine` reference for the ATM American put fixture.
const ATM_AMERICAN_PUT_REF: f64 = 7.018_037_180_517_479;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid benchmark date")
}

fn benchmark_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, (-0.032_f64 * 0.5).exp()),
            (1.0, (-0.035_f64 * 1.0).exp()),
            (2.0, (-0.040_f64 * 2.0).exp()),
            (5.0, (-0.045_f64 * 5.0).exp()),
            (10.0, (-0.050_f64 * 10.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid benchmark discount curve")
}

fn benchmark_hazard_curve() -> HazardCurve {
    HazardCurve::builder("CORP-HAZ")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(2.0, 0.025), (5.0, 0.030), (10.0, 0.035)])
        .build()
        .expect("valid benchmark hazard curve")
}

fn straight_annual_bond_pv(curve: &DiscountCurve, coupon: f64, years: usize) -> f64 {
    let mut pv = 0.0_f64;
    for y in 1..=years {
        pv += coupon * curve.df(y as f64).expect("valid annual df");
    }
    pv + curve.df(years as f64).expect("valid maturity df")
}

struct ZeroCouponValuator;

impl TreeValuator for ZeroCouponValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(1.0)
    }

    fn value_at_node(
        &self,
        _state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        Ok(continuation_value)
    }
}

struct SurvivalOnlyValuator;

impl TreeValuator for SurvivalOnlyValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(1.0)
    }

    fn value_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        let h = state.hazard_rate.unwrap_or(0.0).max(0.0);
        let df = state.df.unwrap_or(1.0);
        Ok((-h * dt).exp() * (continuation_value / df))
    }
}

struct StraightBondValuator {
    coupon: f64,
    coupon_stride: usize,
}

impl TreeValuator for StraightBondValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(1.0 + self.coupon)
    }

    fn value_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        let cf = if state.step > 0 && state.step % self.coupon_stride == 0 {
            self.coupon
        } else {
            0.0
        };
        Ok(continuation_value + cf)
    }
}

struct CallableBondValuator {
    coupon: f64,
    coupon_stride: usize,
    call_price: f64,
}

impl TreeValuator for CallableBondValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(1.0 + self.coupon)
    }

    fn value_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.claim_at_node(state, continuation_value, dt)?.value())
    }

    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        if state.step > 0 && state.step % self.coupon_stride == 0 {
            Ok(NodeClaim {
                hold: continuation_value,
                recovery: None,
                floor: None,
                cap: Some(CallCap {
                    price: self.call_price,
                    friction: 0.0,
                }),
                cashflow: self.coupon,
            })
        } else {
            Ok(NodeClaim::settled(continuation_value))
        }
    }
}

struct RiskyBondValuator {
    steps: usize,
    coupon: f64,
    coupon_stride: usize,
    call_price: Option<f64>,
    recovery: f64,
}

impl TreeValuator for RiskyBondValuator {
    fn value_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(1.0 + self.coupon)
    }

    fn value_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        let h = state.hazard_rate.unwrap_or(0.0).max(0.0);
        let df = state.df.unwrap_or(1.0);
        let surv = (-h * dt).exp();
        let default_prob = -(-h * dt).exp_m1();
        let mut value = surv * continuation_value + default_prob * self.recovery * df;
        if state.step > 0 && state.step < self.steps && state.step % self.coupon_stride == 0 {
            if let Some(cap) = self.call_price {
                value = value.min(cap);
            }
            value += self.coupon;
        }
        Ok(value)
    }
}

struct SurvivalCashflowValuator {
    cashflows: Vec<f64>,
}

impl TreeValuator for SurvivalCashflowValuator {
    fn value_at_maturity(&self, state: &NodeState) -> finstack_quant_core::Result<f64> {
        Ok(self.cashflows[state.step])
    }

    fn value_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<f64> {
        let h = state.hazard_rate.unwrap_or(0.0).max(0.0);
        Ok(self.cashflows[state.step] + (-h * dt).exp() * continuation_value)
    }
}

fn build_rates_credit_targets(
    steps: usize,
    horizon: f64,
    disc: &DiscountCurve,
    haz: &HazardCurve,
) -> RatesCreditCalibrationTargets {
    let df0 = disc.df(0.0).expect("df(0)");
    let sp0 = haz.sp(0.0).expect("sp(0)");
    let mut times = Vec::with_capacity(steps + 1);
    let mut discount_factors = Vec::with_capacity(steps + 1);
    let mut survival_probabilities = Vec::with_capacity(steps + 1);
    for k in 0..=steps {
        let t = horizon * k as f64 / steps as f64;
        times.push(t);
        discount_factors.push(disc.df(t).expect("valid df") / df0);
        survival_probabilities.push(haz.sp(t).expect("valid sp") / sp0);
    }
    RatesCreditCalibrationTargets {
        times,
        discount_factors,
        survival_probabilities,
        recovery_rate: haz.recovery_rate(),
    }
}

fn rates_credit_config(steps: usize) -> RatesCreditConfig {
    RatesCreditConfig {
        steps,
        rate_vol: 0.012,
        hazard_vol: 0.015,
        correlation: 0.30,
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.05,
    }
}

fn bench_binomial_american_put(c: &mut Criterion) {
    let mut group = c.benchmark_group("binomial_american_put");

    for &steps in &[200_usize, 500, 1000] {
        let lattice_nodes = ((steps + 1) * (steps + 2) / 2) as u64;
        group.throughput(Throughput::Elements(lattice_nodes));
        group.bench_with_input(BenchmarkId::from_parameter(steps), &steps, |b, &steps| {
            let market = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.04,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Put,
            };
            let tree = BinomialTree::new(steps | 1);

            let p1 = tree.price_american(&market, &[]).expect("LR American put");
            let p2 = tree
                .price_american(&market, &[])
                .expect("LR American put repeat");
            let euro_bs = bs_price(&market).expect("BS European put");
            let crr_fine = BinomialTree::new(2001)
                .price_american(&market, &[])
                .expect("LR-2001 reference");
            assert!(p1.is_finite() && p1 > euro_bs && p1 >= (market.strike - market.spot).max(0.0));
            assert!(
                (p1 - ATM_AMERICAN_PUT_REF).abs() < 0.02,
                "LR-{} disagrees with QuantLib ref: {p1} vs {ATM_AMERICAN_PUT_REF}",
                steps | 1
            );
            assert!(
                (p1 - crr_fine).abs() < 0.015,
                "LR-{} disagrees with LR-2001: {p1} vs {crr_fine}",
                steps | 1
            );
            assert_eq!(p1.to_bits(), p2.to_bits());

            b.iter(|| {
                black_box(
                    tree.price_american(black_box(&market), &[])
                        .expect("bench: binomial American put"),
                )
            });
        });
    }

    group.finish();
}

fn bench_hw1f_trinomial(c: &mut Criterion) {
    let mut group = c.benchmark_group("hw1f_trinomial_calibrate_and_price");

    for &steps in &[50_usize, 100] {
        group.throughput(Throughput::Elements(steps as u64));
        group.bench_with_input(BenchmarkId::from_parameter(steps), &steps, |b, &steps| {
            let curve = benchmark_discount_curve();
            let maturity = 5.0_f64;
            let coupon = 0.05_f64;
            let call_times = [1.0_f64, 2.0, 3.0, 4.0];
            let config = HullWhiteTreeConfig::new(0.03, 0.01, steps);

            let run_once = |curve: &DiscountCurve| -> f64 {
                let tree = HullWhiteTree::calibrate(config.clone(), curve, maturity, &call_times)
                    .expect("HW1F calibrate");
                let n_steps = tree.num_steps();
                let mut is_call = vec![false; n_steps];
                for &t in &call_times {
                    let s = tree.step_at_time(t).expect("mandatory call time on grid");
                    is_call[s] = true;
                }
                let terminal = vec![1.0 + coupon; tree.num_nodes(n_steps)];
                let mut caps = Vec::new();
                tree.backward_induction(&terminal, |step, values, _| {
                    if is_call[step] {
                        caps.resize(values.len(), 1.0);
                        smoothed_min(values, &caps[..values.len()]);
                        for v in values.iter_mut() {
                            *v += coupon;
                        }
                    }
                    Ok(())
                })
                .expect("HW1F backward induction")
            };

            // Verify arrow-debreu calibration and analytical straight bond pricing.
            let tree = HullWhiteTree::calibrate(config.clone(), &curve, maturity, &call_times)
                .expect("HW1F preflight calibrate");
            let n_steps = tree.num_steps();
            for step in 1..=n_steps {
                let sum_q: f64 = (0..tree.num_nodes(step))
                    .map(|j| tree.state_price(step, j))
                    .sum();
                let target_df = curve.df(tree.time_at_step(step)).expect("target df");
                assert!(
                    (sum_q - target_df).abs() < 1e-8,
                    "HW1F state-price sum mismatch at step {step}: {sum_q} vs {target_df}"
                );
            }
            let zcb = tree
                .backward_induction(&vec![1.0; tree.num_nodes(n_steps)], |_, _, _| Ok(()))
                .expect("HW1F ZCB");
            let target_zcb = curve.df(maturity).expect("maturity df");
            assert!((zcb - target_zcb).abs() < 1e-8);

            let mut is_coupon = vec![false; n_steps];
            for &t in &call_times {
                is_coupon[tree.step_at_time(t).expect("coupon step")] = true;
            }
            let straight_tree = tree
                .backward_induction(
                    &vec![1.0 + coupon; tree.num_nodes(n_steps)],
                    |step, vals, _| {
                        if is_coupon[step] {
                            for v in vals.iter_mut() {
                                *v += coupon;
                            }
                        }
                        Ok(())
                    },
                )
                .expect("HW1F straight bond");
            let straight_analytical = straight_annual_bond_pv(&curve, coupon, 5);
            assert!(
                (straight_tree - straight_analytical).abs() < 1e-8,
                "HW1F straight bond mismatch: {straight_tree} vs {straight_analytical}"
            );

            let p1 = run_once(&curve);
            let p2 = run_once(&curve);
            assert!(p1.is_finite() && p1 > 0.0 && p1 < straight_analytical);
            assert_eq!(p1.to_bits(), p2.to_bits());

            b.iter(|| black_box(run_once(black_box(&curve))));
        });
    }

    group.finish();
}

fn bench_short_rate_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("short_rate_tree");
    group.throughput(Throughput::Elements(100));

    let cases = [
        ("ho_lee_100", ShortRateTreeConfig::ho_lee(100, 0.01)),
        ("bdt_100", ShortRateTreeConfig::bdt(100, 0.20)),
        (
            "bk_100",
            ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03),
        ),
    ];

    for (label, config) in cases {
        group.bench_with_input(BenchmarkId::from_parameter(label), &config, |b, config| {
            let curve = benchmark_discount_curve();
            let maturity = 5.0_f64;
            let coupon = 0.05_f64;
            let valuator = CallableBondValuator {
                coupon,
                coupon_stride: 20,
                call_price: 1.0,
            };

            let run_once = |curve: &DiscountCurve| -> f64 {
                let mut tree = ShortRateTree::new(config.clone());
                tree.calibrate(curve, maturity)
                    .expect("short-rate calibrate");
                tree.price(0.0, Compounding::Continuous, &valuator)
                    .expect("short-rate price")
            };

            // Calibration & straight-bond consistency check.
            let mut tree = ShortRateTree::new(config.clone());
            tree.calibrate(&curve, maturity)
                .expect("short-rate preflight calibrate");
            let cal = tree.calibration_result().expect("calibration result");
            assert!(
                cal.max_error_bp.is_finite() && cal.max_error_bp < 0.1,
                "{label} max calibration error too large: {} bp",
                cal.max_error_bp
            );
            let zcb = tree
                .price(0.0, Compounding::Continuous, &ZeroCouponValuator)
                .expect("short-rate ZCB");
            let target_zcb = curve.df(maturity).expect("maturity df");
            assert!(
                (zcb - target_zcb).abs() < 1e-6,
                "{label} ZCB mismatch: {zcb} vs {target_zcb}"
            );
            let straight_valuator = StraightBondValuator {
                coupon,
                coupon_stride: 20,
            };
            let straight_tree = tree
                .price(0.0, Compounding::Continuous, &straight_valuator)
                .expect("short-rate straight bond");
            let straight_analytical = straight_annual_bond_pv(&curve, coupon, 5);
            assert!(
                (straight_tree - straight_analytical).abs() < 1e-5,
                "{label} straight bond mismatch: {straight_tree} vs {straight_analytical}"
            );

            let p1 = run_once(&curve);
            let p2 = run_once(&curve);
            assert!(p1.is_finite() && p1 > 0.0 && p1 < straight_analytical);
            assert_eq!(p1.to_bits(), p2.to_bits());

            b.iter(|| black_box(run_once(black_box(&curve))));
        });
    }

    group.finish();
}

fn bench_rates_credit_2f_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_credit_2f_tree");

    // 1. calibrate_50
    group.throughput(Throughput::Elements(50));
    group.bench_function("calibrate_50", |b| {
        let disc = benchmark_discount_curve();
        let haz = benchmark_hazard_curve();
        let config = rates_credit_config(50);
        let targets = build_rates_credit_targets(50, 5.0, &disc, &haz);

        let mut t1 = RatesCreditTree::new(config.clone());
        t1.calibrate(&targets).expect("2F calibrate");
        let mut t2 = RatesCreditTree::new(config.clone());
        t2.calibrate(&targets).expect("2F calibrate repeat");
        assert_eq!(t1.hazard_floor_saturation().unreachable_steps, 0);
        assert_eq!(t1.rate_variance_retention().clamped_nodes, 0);
        assert_eq!(t1.time_grid().expect("time grid").len(), 51);
        let rf_zcb = t1
            .price_with_node_coupons(0.0, &ZeroCouponValuator, &[])
            .expect("2F risk-free ZCB");
        assert!(
            (rf_zcb - targets.discount_factors[50]).abs() < 1e-8,
            "2F risk-free ZCB mismatch: {rf_zcb} vs {}",
            targets.discount_factors[50]
        );
        let sp_5y = t1
            .price_with_node_coupons(0.0, &SurvivalOnlyValuator, &[])
            .expect("2F marginal survival");
        assert!(
            (sp_5y - targets.survival_probabilities[50]).abs() < 1e-8,
            "2F survival probability mismatch: {sp_5y} vs {}",
            targets.survival_probabilities[50]
        );
        assert_eq!(
            t1.rate_at_node(50, 25).expect("rate").to_bits(),
            t2.rate_at_node(50, 25).expect("rate repeat").to_bits()
        );
        assert_eq!(
            t1.hazard_at_node(50, 25).expect("hazard").to_bits(),
            t2.hazard_at_node(50, 25).expect("hazard repeat").to_bits()
        );

        b.iter(|| {
            let mut tree = RatesCreditTree::new(config.clone());
            tree.calibrate(black_box(&targets))
                .expect("bench: 2F calibrate");
            black_box(tree)
        });
    });

    // 2 & 3. price_50 and price_100
    for &(label, steps) in &[("price_50", 50_usize), ("price_100", 100_usize)] {
        let joint_evals = (steps * (steps + 1) * (2 * steps + 1) / 6) as u64;
        group.throughput(Throughput::Elements(joint_evals));
        group.bench_with_input(BenchmarkId::from_parameter(label), &steps, |b, &steps| {
            let disc = benchmark_discount_curve();
            let haz = benchmark_hazard_curve();
            let config = rates_credit_config(steps);
            let targets = build_rates_credit_targets(steps, 5.0, &disc, &haz);
            let mut tree = RatesCreditTree::new(config);
            tree.calibrate(&targets).expect("2F calibrate");

            let rf_zcb = tree
                .price_with_node_coupons(0.0, &ZeroCouponValuator, &[])
                .expect("2F risk-free ZCB");
            assert!((rf_zcb - targets.discount_factors[steps]).abs() < 1e-8);

            let straight_valuator = RiskyBondValuator {
                steps,
                coupon: 0.06,
                coupon_stride: steps / 5,
                call_price: None,
                recovery: 0.40,
            };
            let callable_valuator = RiskyBondValuator {
                steps,
                coupon: 0.06,
                coupon_stride: steps / 5,
                call_price: Some(1.0),
                recovery: 0.40,
            };
            let straight_pv = tree
                .price_with_node_coupons(50.0, &straight_valuator, &[])
                .expect("2F straight risky bond");
            let p1 = tree
                .price_with_node_coupons(50.0, &callable_valuator, &[])
                .expect("2F callable risky bond");
            let p2 = tree
                .price_with_node_coupons(50.0, &callable_valuator, &[])
                .expect("2F callable repeat");
            assert!(straight_pv.is_finite() && p1.is_finite() && p1 > 0.0 && p1 < straight_pv);
            assert_eq!(p1.to_bits(), p2.to_bits());

            b.iter(|| {
                black_box(
                    tree.price_with_node_coupons(black_box(50.0), &callable_valuator, &[])
                        .expect("bench: 2F price"),
                )
            });
        });
    }

    // 4. price_50_node_coupons
    let joint_evals_50 = (50 * 51 * 101 / 6) as u64;
    group.throughput(Throughput::Elements(joint_evals_50));
    group.bench_function("price_50_node_coupons", |b| {
        let disc = benchmark_discount_curve();
        let haz = benchmark_hazard_curve();
        let targets = build_rates_credit_targets(50, 5.0, &disc, &haz);
        let mut tree = RatesCreditTree::new(rates_credit_config(50));
        tree.calibrate(&targets).expect("2F calibrate");

        let coupons: Vec<NodeCoupon> = [(10_usize, 20_usize), (20, 30), (30, 40), (40, 50)]
            .into_iter()
            .map(|(reset_step, payment_step)| {
                let df_reset = targets.discount_factors[reset_step];
                let df_pay = targets.discount_factors[payment_step];
                let base_fwd = (df_reset / df_pay - 1.0) / 1.0;
                NodeCoupon {
                    reset_step,
                    payment_step,
                    accrual: 1.0,
                    notional: 1.0,
                    base_index_rate: base_fwd,
                    base_discount_forward: base_fwd,
                    timing_scale: 1.0,
                    params: FloatingRateParams::default(),
                }
            })
            .collect();
        let mut cashflows = vec![0.0_f64; 51];
        cashflows[10] = (targets.discount_factors[0] / targets.discount_factors[10] - 1.0) / 1.0;
        for coupon in &coupons {
            cashflows[coupon.payment_step] = coupon.base_index_rate;
        }
        cashflows[50] += 1.0;
        let valuator = SurvivalCashflowValuator { cashflows };

        let p_no_coupons = tree
            .price_with_node_coupons(50.0, &valuator, &[])
            .expect("2F no node coupons");
        let p1 = tree
            .price_with_node_coupons(50.0, &valuator, &coupons)
            .expect("2F node coupons");
        let p2 = tree
            .price_with_node_coupons(50.0, &valuator, &coupons)
            .expect("2F node coupons repeat");
        assert!(
            p1.is_finite() && p1 > 0.5 && p1 < 1.2,
            "unexpected 2F FRN price: {p1}"
        );
        assert!(
            p1 < p_no_coupons - 1e-6,
            "positive rate-credit correlation must make folded floating increments strictly negative: p1={p1}, p_no_coupons={p_no_coupons}"
        );
        assert_eq!(p1.to_bits(), p2.to_bits());

        // Zero-vol interior-coupon equivalence check: folded increment matches direct cashflow.
        let det_steps = 12_usize;
        let det_targets = build_rates_credit_targets(det_steps, 3.0, &disc, &haz);
        let mut det_tree = RatesCreditTree::new(RatesCreditConfig {
            steps: det_steps,
            ..RatesCreditConfig::default()
        });
        det_tree
            .calibrate(&det_targets)
            .expect("2F zero-vol calibrate");
        let (reset_step, pay_step) = (2_usize, 7_usize);
        let tau = (pay_step - reset_step) as f64 * (3.0 / det_steps as f64);
        let reset_df = det_tree
            .conditional_discount_factors(reset_step, pay_step)
            .expect("2F zero-vol conditional df")[0];
        let node_fwd = (1.0 / reset_df - 1.0) / tau;
        let det_coupon = NodeCoupon {
            reset_step,
            payment_step: pay_step,
            accrual: tau,
            notional: 1.0,
            base_index_rate: 0.0,
            base_discount_forward: 0.0,
            timing_scale: 1.0,
            params: FloatingRateParams::default(),
        };
        let folded_det = det_tree
            .price_with_node_coupons(
                50.0,
                &SurvivalCashflowValuator {
                    cashflows: vec![0.0; det_steps + 1],
                },
                std::slice::from_ref(&det_coupon),
            )
            .expect("2F zero-vol folded");
        let mut det_cashflows = vec![0.0; det_steps + 1];
        det_cashflows[pay_step] = tau * node_fwd;
        let direct_det = det_tree
            .price_with_node_coupons(
                50.0,
                &SurvivalCashflowValuator {
                    cashflows: det_cashflows,
                },
                &[],
            )
            .expect("2F zero-vol direct");
        assert!(
            (folded_det - direct_det).abs() < 1e-8 && folded_det > 0.0,
            "zero-vol folded coupon mismatch: folded={folded_det}, direct={direct_det}"
        );

        b.iter(|| {
            black_box(
                tree.price_with_node_coupons(black_box(50.0), &valuator, black_box(&coupons))
                    .expect("bench: 2F node coupons"),
            )
        });
    });

    // 5. sample_paths_2048x50
    group.throughput(Throughput::Elements(2048 * 50));
    group.bench_function("sample_paths_2048x50", |b| {
        let disc = benchmark_discount_curve();
        let haz = benchmark_hazard_curve();
        let targets = build_rates_credit_targets(50, 5.0, &disc, &haz);
        let mut tree = RatesCreditTree::new(rates_credit_config(50));
        tree.calibrate(&targets).expect("2F calibrate");

        let sample_all =
            |tree: &RatesCreditTree, path: &mut Vec<RatesCreditPathState>| -> (f64, f64) {
                let mut sum_df = 0.0_f64;
                let mut sum_sp = 0.0_f64;
                for path_idx in 0..2048_u64 {
                    tree.sample_path_into(42, path_idx, false, path)
                        .expect("sample 2F path");
                    let mut df_prod = 1.0_f64;
                    let mut sp_prod = 1.0_f64;
                    for state in &path[..50] {
                        df_prod *= state.discount_to_next;
                        sp_prod *= state.survival_to_next;
                    }
                    sum_df += df_prod;
                    sum_sp += sp_prod;
                }
                (sum_df / 2048.0, sum_sp / 2048.0)
            };

        let mut path = Vec::with_capacity(51);
        let (mean_df_1, mean_sp_1) = sample_all(&tree, &mut path);
        assert_eq!(path.len(), 51);
        assert!(
            mean_df_1.is_finite() && (mean_df_1 - targets.discount_factors[50]).abs() < 0.02,
            "2F sampled DF mismatch: {mean_df_1} vs {}",
            targets.discount_factors[50]
        );
        assert!(
            mean_sp_1.is_finite() && (mean_sp_1 - targets.survival_probabilities[50]).abs() < 0.02,
            "2F sampled SP mismatch: {mean_sp_1} vs {}",
            targets.survival_probabilities[50]
        );
        let (mean_df_2, mean_sp_2) = sample_all(&tree, &mut path);
        assert_eq!(mean_df_1.to_bits(), mean_df_2.to_bits());
        assert_eq!(mean_sp_1.to_bits(), mean_sp_2.to_bits());

        b.iter(|| black_box(sample_all(black_box(&tree), &mut path)));
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_binomial_american_put,
    bench_hw1f_trinomial,
    bench_short_rate_tree,
    bench_rates_credit_2f_tree
);
criterion_main!(benches);
