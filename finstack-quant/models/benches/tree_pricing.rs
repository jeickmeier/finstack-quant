//! Benchmarks for lattice and tree pricing engines.
//!
//! Covers:
//! - Leisen–Reimer American put pricing (`BinomialTree`)
//! - Hull-White 1F trinomial calibration and callable-bond backward induction (`HullWhiteTree`)
//! - Short-rate tree calibration and callable-bond pricing (Ho-Lee, BDT, Black-Karasinski)
//! - Two-factor joint rates-credit lattice calibration, pricing, node-coupon folding, and path sampling (`RatesCreditTree`)
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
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

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::trees::binomial_tree::BinomialTree;
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_min;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::{
    CallCap, CallExercise, LatticeSpread, NodeClaim, NodeState, TreeValuator,
};
use finstack_quant_models::trees::two_factor_rates_credit::{
    NodeCoupon, RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditTree,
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
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        base_date(),
        &[
            (0.0, 0.032),
            (0.5, 0.032),
            (1.0, 0.035),
            (2.0, 0.040),
            (5.0, 0.045),
            (10.0, 0.050),
        ],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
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

// Independent log-linear discount worksheet for five unit-notional
// annual payments of 5%, including redemption at year five.
const STRAIGHT_FIVE_YEAR: f64 = 1.018_759_079_557_551_2;
const FIVE_YEAR_DF: f64 = 0.798_516_218_759_377_1;

struct ZeroCouponValuator;

impl TreeValuator for ZeroCouponValuator {
    fn claim_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(1.0))
    }

    fn claim_at_node(
        &self,
        _state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(continuation_value))
    }
}

// The production engine owns rollback, node-coupon folding and exercise.
// These callbacks only supply declared node data. Product recovery and
// exercise are benchmarked in valuations/fixed-income/benches/bond_rates_credit.rs.
struct Schedule {
    claims: Vec<NodeClaim>,
    joint: bool,
}

impl Schedule {
    fn new(terminal: usize, amount: f64, joint: bool) -> Self {
        let mut claims = vec![NodeClaim::settled(0.0); terminal + 1];
        claims[terminal] = NodeClaim::settled(amount);
        Self { claims, joint }
    }
}

impl TreeValuator for Schedule {
    fn claim_at_maturity(&self, state: &NodeState) -> finstack_quant_core::Result<NodeClaim> {
        Ok(self.claims[state.step])
    }
    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        // A joint payment is due only on survival, with zero recovery.
        let hold = if self.joint {
            state
                .df
                .filter(|d| d.is_finite() && *d > 0.0)
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "joint lattice requires a positive discount factor".into(),
                    )
                })?;
            state.survival_weighted(continuation_value, dt)?
        } else {
            continuation_value
        };
        Ok(NodeClaim {
            hold,
            ..self.claims[state.step]
        })
    }
}

const PAR_CAP: CallCap = CallCap {
    price: 1.0,
    exercise: CallExercise::Threshold { friction: 0.0 },
};

// Each offline row is [time, discount factor, survival probability].
// The 12-step grid spans three years. Both other grids span five.
fn tree_grid(steps: usize) -> Vec<[f64; 3]> {
    let mut grids: std::collections::BTreeMap<usize, Vec<[f64; 3]>> =
        serde_json::from_str(include_str!("support/tree.json")).expect("independent curve grids");
    let rows = grids.remove(&steps).expect("declared tree grid");
    assert_eq!(rows.len(), steps + 1);
    rows
}

fn rates_credit_targets(steps: usize) -> RatesCreditCalibrationTargets {
    let rows = tree_grid(steps);
    let disc = benchmark_discount_curve();
    let haz = benchmark_hazard_curve();
    for &[t, df, survival] in &rows {
        assert!((disc.df(t).expect("valid df") - df).abs() < 1e-12);
        assert!((haz.sp(t).expect("valid survival") - survival).abs() < 1e-12);
    }
    assert_eq!(haz.recovery_rate(), 0.40);
    RatesCreditCalibrationTargets {
        times: rows.iter().map(|r| r[0]).collect(),
        discount_factors: rows.iter().map(|r| r[1]).collect(),
        integrated_hazards: rows
            .windows(2)
            .map(|pair| {
                haz.integrated_hazard(pair[0][0], pair[1][0])
                    .expect("local intensity")
            })
            .collect(),
        recovery_rate: 0.40,
    }
}

fn rates_credit_config(steps: usize) -> RatesCreditConfig {
    RatesCreditConfig {
        steps,
        rate_vol: 0.012,
        hazard_vol: 0.015,
        correlation: Some(0.30),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.05,
        ..RatesCreditConfig::default()
    }
}

fn bench_binomial_american_put(c: &mut Criterion) {
    let mut group = c.benchmark_group("binomial_american_put");

    for &steps in &[201_usize, 501, 1001] {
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
            let tree = BinomialTree::new(steps, 10_000_000).expect("valid lattice count");

            let p1 = tree.price_american(&market, &[]).expect("LR American put");
            let p2 = tree
                .price_american(&market, &[])
                .expect("LR American put repeat");
            let euro_bs = bs_price(&market).expect("BS European put");
            assert!((euro_bs - 6.798_564_496_167_167).abs() < 1e-11);
            let lr_fine = BinomialTree::new(2001, 10_000_000)
                .expect("valid lattice count")
                .price_american(&market, &[])
                .expect("LR-2001 reference");
            assert!(p1.is_finite() && p1 > euro_bs && p1 >= 0.0);
            assert!(
                (p1 - ATM_AMERICAN_PUT_REF).abs() < 0.02,
                "LR-{steps} disagrees with QuantLib ref: {p1} vs {ATM_AMERICAN_PUT_REF}"
            );
            assert!(
                (p1 - lr_fine).abs() < 0.015,
                "LR-{steps} disagrees with LR-2001: {p1} vs {lr_fine}"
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
                let terminal = vec![1.05; tree.num_nodes(n_steps).expect("valid lattice index")];
                let mut caps = Vec::new();
                tree.backward_induction(&terminal, |step, values, _| {
                    if is_call[step] {
                        caps.resize(values.len(), 1.0);
                        smoothed_min(values, &caps[..values.len()]);
                        for v in values.iter_mut() {
                            *v = NodeClaim {
                                cashflow: coupon,
                                ..NodeClaim::settled(*v)
                            }
                            .value();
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
            assert_eq!(n_steps, steps);
            for (step, [t, target_df, _]) in tree_grid(steps).into_iter().enumerate().skip(1) {
                assert!((tree.time_at_step(step).expect("valid lattice index") - t).abs() < 1e-14);
                let mut sum_q = 0.0_f64;
                for j in 0..tree.num_nodes(step).expect("valid lattice index") {
                    let q = tree.state_price(step, j).expect("valid lattice index");
                    assert!(q >= 0.0);
                    sum_q += q;
                }
                assert!(
                    (sum_q - target_df).abs() < 1e-8,
                    "HW1F state-price sum mismatch at step {step}: {sum_q} vs {target_df}"
                );
            }
            let zcb = tree
                .backward_induction(
                    &vec![1.0; tree.num_nodes(n_steps).expect("valid lattice index")],
                    |_, _, _| Ok(()),
                )
                .expect("HW1F ZCB");
            let target_zcb = FIVE_YEAR_DF;
            assert!((zcb - target_zcb).abs() < 1e-8);

            let mut is_coupon = vec![false; n_steps];
            for &t in &call_times {
                is_coupon[tree.step_at_time(t).expect("coupon step")] = true;
            }
            let straight_tree = tree
                .backward_induction(
                    &vec![1.05; tree.num_nodes(n_steps).expect("valid lattice index")],
                    |step, vals, _| {
                        if is_coupon[step] {
                            for v in vals.iter_mut() {
                                *v = NodeClaim {
                                    cashflow: coupon,
                                    ..NodeClaim::settled(*v)
                                }
                                .value();
                            }
                        }
                        Ok(())
                    },
                )
                .expect("HW1F straight bond");
            let straight_analytical = STRAIGHT_FIVE_YEAR;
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
            let mut straight_valuator = Schedule::new(100, 1.05, false);
            let mut valuator = Schedule::new(100, 1.05, false);
            for step in [20, 40, 60, 80] {
                straight_valuator.claims[step].cashflow = 0.05;
                valuator.claims[step].cashflow = 0.05;
                valuator.claims[step].cap = Some(PAR_CAP);
            }
            let run_once = |curve: &DiscountCurve| -> f64 {
                let mut tree = ShortRateTree::new(config.clone());
                tree.calibrate(curve, maturity)
                    .expect("short-rate calibrate");
                tree.price(LatticeSpread::continuous(0.0), &valuator)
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
                .price(LatticeSpread::continuous(0.0), &ZeroCouponValuator)
                .expect("short-rate ZCB");
            let target_zcb = FIVE_YEAR_DF;
            assert!(
                (zcb - target_zcb).abs() < 1e-6,
                "{label} ZCB mismatch: {zcb} vs {target_zcb}"
            );
            let straight_tree = tree
                .price(LatticeSpread::continuous(0.0), &straight_valuator)
                .expect("short-rate straight bond");
            let straight_analytical = STRAIGHT_FIVE_YEAR;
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
        let config = rates_credit_config(50);
        let targets = rates_credit_targets(50);

        let mut t1 = RatesCreditTree::new(config.clone());
        t1.calibrate(&targets).expect("2F calibrate");
        let mut t2 = RatesCreditTree::new(config.clone());
        t2.calibrate(&targets).expect("2F calibrate repeat");
        assert_eq!(t1.hazard_floor_saturation().zero_loss_steps, 0);
        assert!(t1.rate_variance_retention().is_some());
        assert_eq!(t1.time_grid().expect("time grid").len(), 51);
        let rf_zcb = t1
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &ZeroCouponValuator, &[])
            .expect("2F risk-free ZCB");
        assert!(
            (rf_zcb - FIVE_YEAR_DF).abs() < 1e-8,
            "2F risk-free ZCB mismatch: {rf_zcb} vs {}",
            FIVE_YEAR_DF
        );
        // Independent intermediate survival from the piecewise hazard schedule
        // and a 54-digit Decimal OU fit using explicit hazard active sets.
        let root = t1.state_at(0, 0, 0).expect("joint root");
        assert!(
            (root.departing().expect("departing node").survival_to_next - 0.997_503_122_397_460_1)
                .abs()
                < 1e-10
        );
        assert!(
            (root.departing().expect("departing node").discount_to_next - 0.996_805_114_543_032_9)
                .abs()
                < 1e-10
        );
        for (step, node, expected_hazard, expected_surv) in [
            (10, 5, 0.024_826_085_219, 0.997_520_470_602),
            (20, 10, 0.029_761_558_470, 0.997_028_268_514),
            (25, 12, 0.024_816_690_605, 0.997_521_407_734),
            (30, 15, 0.029_459_024_175, 0.997_058_432_495),
            (40, 20, 0.029_230_329_075, 0.997_081_234_994),
            (49, 24, 0.024_292_801_616, 0.997_573_668_152),
        ] {
            let actual_hazard = t1.hazard_at_node(step, node).expect("calibrated hazard");
            let actual_surv = t1
                .state_at(step, 0, node)
                .expect("intermediate joint state")
                .departing()
                .expect("departing node")
                .survival_to_next;
            assert!(
                (actual_hazard - expected_hazard).abs() < 1e-10,
                "step {step} node {node} hazard: {actual_hazard} vs {expected_hazard}"
            );
            assert!(
                (actual_surv - expected_surv).abs() < 1e-10,
                "step {step} node {node} survival_to_next: {actual_surv} vs {expected_surv}"
            );
        }
        assert_eq!(
            t1.rate_at_node(49, 25).expect("rate").to_bits(),
            t2.rate_at_node(49, 25).expect("rate repeat").to_bits()
        );
        assert_eq!(
            t1.hazard_at_node(49, 25).expect("hazard").to_bits(),
            t2.hazard_at_node(49, 25).expect("hazard repeat").to_bits()
        );

        b.iter(|| {
            let mut tree = RatesCreditTree::new(config.clone());
            tree.calibrate(black_box(&targets))
                .expect("bench: 2F calibrate");
            black_box(tree)
        });
    });

    // 2 & 3. price_50 and price_100
    // Offline Decimal (36 and 52 digits). Fit the two marginal state-price
    // sums, floor negative hazards, then propagate surviving mass with 30%
    // correlated Bernoulli moves and 50 bp continuous spread. The par call
    // caps ex-coupon value at each annual date in a separate backward solve.
    // The 1e-8 unit-price tolerance allows binary64 fit and rollback errors.
    for &(label, steps, straight, callable) in &[
        (
            "price_50",
            50_usize,
            0.919_418_531_346_396,
            0.911_613_673_708_552_8,
        ),
        (
            "price_100",
            100_usize,
            0.919_433_949_959_275_4,
            0.911_685_162_640_970_8,
        ),
    ] {
        let joint_evals = (steps * (steps + 1) * (2 * steps + 1) / 6) as u64;
        group.throughput(Throughput::Elements(joint_evals));
        group.bench_with_input(BenchmarkId::from_parameter(label), &steps, |b, &steps| {
            let config = rates_credit_config(steps);
            let targets = rates_credit_targets(steps);
            let mut tree = RatesCreditTree::new(config);
            tree.calibrate(&targets).expect("2F calibrate");

            let rf_zcb = tree
                .price_with_node_coupons(LatticeSpread::continuous(0.0), &ZeroCouponValuator, &[])
                .expect("2F risk-free ZCB");
            assert!((rf_zcb - FIVE_YEAR_DF).abs() < 1e-8);

            let mut straight_valuator = Schedule::new(steps, 1.06, true);
            let mut callable_valuator = Schedule::new(steps, 1.06, true);
            let schedule = match steps {
                50 => [10, 20, 30, 40],
                100 => [20, 40, 60, 80],
                _ => unreachable!("undeclared joint grid"),
            };
            for step in schedule {
                straight_valuator.claims[step].cashflow = 0.06;
                callable_valuator.claims[step].cashflow = 0.06;
                callable_valuator.claims[step].cap = Some(PAR_CAP);
            }
            let straight_pv = tree
                .price_with_node_coupons(LatticeSpread::continuous(50.0), &straight_valuator, &[])
                .expect("2F scheduled payments");
            let p1 = tree
                .price_with_node_coupons(LatticeSpread::continuous(50.0), &callable_valuator, &[])
                .expect("2F capped payments");
            let p2 = tree
                .price_with_node_coupons(LatticeSpread::continuous(50.0), &callable_valuator, &[])
                .expect("2F callable repeat");
            assert!(
                (straight_pv - straight).abs() < 1e-8,
                "straight: {straight_pv}"
            );
            assert!((p1 - callable).abs() < 1e-8, "callable: {p1}");
            assert!(p1.is_finite() && p1 > 0.0 && p1 < straight_pv);
            assert_eq!(p1.to_bits(), p2.to_bits());

            b.iter(|| {
                black_box(
                    tree.price_with_node_coupons(
                        LatticeSpread::continuous(black_box(50.0)),
                        &callable_valuator,
                        &[],
                    )
                    .expect("bench: 2F price"),
                )
            });
        });
    }

    // 4. price_50_node_coupons
    let joint_evals_50 = (50 * 51 * 101 / 6) as u64;
    group.throughput(Throughput::Elements(joint_evals_50));
    group.bench_function("price_50_node_coupons", |b| {
        let targets = rates_credit_targets(50);
        let mut tree = RatesCreditTree::new(rates_credit_config(50));
        tree.calibrate(&targets).expect("2F calibrate");

        // Explicit annual forward quotes from the log-linear zero curve.
        let coupons: Vec<NodeCoupon> = [
            (10, 20, 0.046_027_859_908_716_94),
            (20, 30, 0.049_520_437_169_980_89),
            (30, 40, 0.049_520_437_169_980_89),
            (40, 50, 0.049_520_437_169_980_89),
        ]
        .into_iter()
        .map(|(reset_step, payment_step, rate)| NodeCoupon {
            reset_step,
            payment_step,
            accrual: 1.0,
            notional: finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("USD principal"),
            base_index_rate: rate,
            parent: reset_step,
            index_start: reset_step,
            index_end: payment_step,
            index_accrual: 1.0,
            payer: false,
            params: unbounded_rate_controls(),
        })
        .collect();
        let mut valuator = Schedule::new(50, 1.049_520_437_169_981, true);
        valuator.claims[10].cashflow = 0.035_619_708_799_623_284;
        valuator.claims[20].cashflow = 0.046_027_859_908_716_94;
        valuator.claims[30].cashflow = 0.049_520_437_169_980_89;
        valuator.claims[40].cashflow = 0.049_520_437_169_980_89;
        let fixed_pv = tree
            .price_with_node_coupons(LatticeSpread::continuous(50.0), &valuator, &[])
            .expect("2F no node coupons");
        // Same independent state prices, weighting each fixing at reset
        // by its rate-node forward and carrying it to payment on survival.
        assert!(
            (fixed_pv - 0.861_213_657_406_017_7).abs() < 1e-8,
            "fixed: {fixed_pv}"
        );
        let mut valuator = Schedule::new(50, 1.0, true);
        valuator.claims[10].cashflow = 0.035_619_708_799_623_284;
        let p1 = tree
            .price_with_node_coupons(LatticeSpread::continuous(50.0), &valuator, &coupons)
            .expect("2F node coupons");
        let p2 = tree
            .price_with_node_coupons(LatticeSpread::continuous(50.0), &valuator, &coupons)
            .expect("2F node coupons repeat");
        assert!(
            (p1 - 0.860_466_861_373_829_2).abs() < 1e-8,
            "floating: {p1}"
        );
        assert!(
            p1.is_finite() && p1 > 0.5 && p1 < 1.2,
            "unexpected 2F FRN price: {p1}"
        );
        assert!(
            p1 < fixed_pv - 1e-6,
            "folded coupons at positive correlation: {p1} vs {fixed_pv}"
        );
        assert_eq!(p1.to_bits(), p2.to_bits());

        // Zero-vol interior-coupon equivalence check: folded increment matches direct cashflow.
        let det_steps = 12_usize;
        let det_targets = rates_credit_targets(det_steps);
        let mut det_tree = RatesCreditTree::new(RatesCreditConfig {
            steps: det_steps,
            ..RatesCreditConfig::default()
        });
        det_tree
            .calibrate(&det_targets)
            .expect("2F zero-vol calibrate");
        let (reset_step, pay_step) = (2_usize, 7_usize);
        let tau = 1.25;
        let reset_df = det_tree
            .conditional_discount_factors(reset_step, pay_step)
            .expect("2F zero-vol conditional df")[0];
        assert!((reset_df - 0.948_617_137_124_764).abs() < 1e-10);
        let det_coupon = NodeCoupon {
            reset_step,
            payment_step: pay_step,
            accrual: tau,
            notional: finstack_quant_core::money::Money::new(
                1.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("USD principal"),
            base_index_rate: 0.04333285652500543,
            parent: reset_step,
            index_start: reset_step,
            index_end: pay_step,
            index_accrual: tau,
            payer: false,
            params: unbounded_rate_controls(),
        };
        let folded_det = det_tree
            .price_with_node_coupons(
                LatticeSpread::continuous(50.0),
                &Schedule::new(det_steps, 0.0, true),
                std::slice::from_ref(&det_coupon),
            )
            .expect("2F zero-vol folded");
        // The gross coupon covers 1.25 years. Independent Decimal DCF
        // through all seven quarters with integrated discount 0.06875,
        // 2.5% annual hazard and 50 bp continuous spread.
        let mut direct = Schedule::new(det_steps, 0.0, true);
        direct.claims[pay_step].cashflow = 0.054_166_070_656_256_79;
        assert!((folded_det - 0.047_980_981_314_291_474).abs() < 1e-8);
        let direct_det = det_tree
            .price_with_node_coupons(LatticeSpread::continuous(50.0), &direct, &[])
            .expect("2F zero-vol direct");
        assert!((direct_det - 0.047_980_981_314_291_474).abs() < 1e-8);
        assert!(
            (folded_det - direct_det).abs() < 1e-8 && folded_det > 0.0,
            "zero-vol folded coupon mismatch: folded={folded_det}, direct={direct_det}"
        );

        b.iter(|| {
            black_box(
                tree.price_with_node_coupons(
                    LatticeSpread::continuous(black_box(50.0)),
                    &valuator,
                    black_box(&coupons),
                )
                .expect("bench: 2F node coupons"),
            )
        });
    });

    // 5. sample_paths_2048x50
    group.throughput(Throughput::Elements(2048 * 50));
    group.bench_function("sample_paths_2048x50", |b| {
        let targets = rates_credit_targets(50);
        let mut tree = RatesCreditTree::new(rates_credit_config(50));
        tree.calibrate(&targets).expect("2F calibrate");

        // Check aggregate marginals with production rollbacks. Sample
        // addresses below independently test the path generator.
        let df = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &ZeroCouponValuator, &[])
            .expect("2F risk-free ZCB");
        let (_, outcomes) = tree
            .price_with_outcomes(
                LatticeSpread::continuous(0.0),
                &Schedule::new(50, 1.0, true),
                &[],
            )
            .expect("2F surviving principal");
        assert!((df - FIVE_YEAR_DF).abs() < 1e-8);
        assert!((outcomes.maturity - 0.869_358_235_398_805_9).abs() < 1e-8);

        let mut path = Vec::with_capacity(51);
        let mut replay = Vec::with_capacity(51);
        for path_idx in 0..2048_u64 {
            tree.sample_path_into(42, path_idx, false, &mut path)
                .expect("sample 2F path");
            tree.sample_path_into(42, path_idx, false, &mut replay)
                .expect("replay 2F path");
            assert_eq!(path.len(), 51);
            assert_eq!(path, replay);
            assert!(
                (path[0]
                    .departing()
                    .expect("departing node")
                    .discount_to_next
                    - 0.996_805_114_543_032_9)
                    .abs()
                    < 1e-10
            );
            assert!(
                (path[0]
                    .departing()
                    .expect("departing node")
                    .survival_to_next
                    - 0.997_503_122_397_460_1)
                    .abs()
                    < 1e-10
            );
            assert!(path[50].interval.is_none());
            // Offline Random123 Philox4x32-10, seed 42. Decimal OU
            // transition cuts, branch order UU, UD, DU, DD.
            let addresses = match path_idx {
                0 => Some([(16, 13), (32, 23)]),
                127 => Some([(11, 11), (25, 25)]),
                1023 => Some([(14, 12), (31, 23)]),
                2047 => Some([(8, 14), (20, 27)]),
                _ => None,
            };
            if let Some([mid, end]) = addresses {
                assert_eq!((path[25].rate_node, path[25].hazard_node), mid);
                assert_eq!((path[50].rate_node, path[50].hazard_node), end);
            }
            for (step, node) in path.iter().enumerate() {
                assert_eq!(
                    node.interval,
                    tree.state_at(step, node.rate_node, node.hazard_node)
                        .expect("lattice state")
                        .interval
                );
            }
        }
        b.iter(|| {
            for path_idx in 0..2048_u64 {
                tree.sample_path_into(42, path_idx, false, &mut path)
                    .expect("sample 2F path");
                black_box(&path);
            }
        });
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
