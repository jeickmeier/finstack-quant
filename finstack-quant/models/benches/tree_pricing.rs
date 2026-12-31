//! Benchmarks for lattice and tree pricing engines.
//!
//! Covers:
//! - Leisen–Reimer American put pricing (`BinomialTree`)
//! - Hull-White 1F trinomial calibration and callable-bond backward induction (`HullWhiteTree`)
//! - Short-rate tree calibration and callable-bond pricing (Ho-Lee, BDT, Black-Karasinski)
//! - Two-factor joint rates-credit lattice calibration, pricing, node-coupon folding, and path sampling (`RatesCreditTree`)
//!
//! Curves have ten knots. Each selected case builds its curves, targets and
//! claims before timing. The Hull-White and short-rate groups also time calibration.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::RateControls;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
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

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid benchmark date")
}

/// Ten knots on a zero curve rising from 3.2% to 4.95% over 15 years.
fn benchmark_discount_curve() -> DiscountCurve {
    let zero_rates = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0, 15.0]
        .map(|t: f64| (t, 0.050 - 0.018 * (-t / 4.0).exp()));
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        base_date(),
        &zero_rates,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("valid benchmark discount curve")
}

/// Ten annual hazard rates rising from 2.1% to 3.4%.
fn benchmark_hazard_curve() -> HazardCurve {
    HazardCurve::builder("CORP-HAZ")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots((1..=10).map(|year| {
            let t = f64::from(year);
            (t, 0.035 - 0.018 * (-t / 4.0).exp())
        }))
        .build()
        .expect("valid benchmark hazard curve")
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

/// Targets on `steps` equal intervals over five years.
fn rates_credit_targets(steps: usize) -> RatesCreditCalibrationTargets {
    let discount = benchmark_discount_curve();
    let hazard = benchmark_hazard_curve();
    let times: Vec<f64> = (0..=steps).map(|i| 5.0 * i as f64 / steps as f64).collect();
    RatesCreditCalibrationTargets {
        discount_factors: times
            .iter()
            .map(|&t| discount.df(t).expect("discount factor"))
            .collect(),
        integrated_hazards: times
            .windows(2)
            .map(|pair| {
                hazard
                    .integrated_hazard(pair[0], pair[1])
                    .expect("interval hazard")
            })
            .collect(),
        times,
        recovery_rate: hazard.recovery_rate(),
    }
}

fn calibrated_rates_credit_tree(steps: usize) -> RatesCreditTree {
    let mut tree = RatesCreditTree::new(rates_credit_config(steps));
    tree.calibrate(&rates_credit_targets(steps))
        .expect("2F calibrate");
    tree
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

    for &steps in &[50_usize, 100, 200] {
        group.throughput(Throughput::Elements(steps as u64));
        let id = format!("{steps}_steps_10_knots");
        group.bench_with_input(BenchmarkId::from_parameter(id), &steps, |b, &steps| {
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

            // The four call dates must not add steps to the grid.
            let tree = HullWhiteTree::calibrate(config.clone(), &curve, maturity, &call_times)
                .expect("HW1F calibrate");
            assert_eq!(tree.num_steps(), steps);

            b.iter(|| black_box(run_once(black_box(&curve))));
        });
    }

    group.finish();
}

fn bench_short_rate_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("short_rate_tree");
    group.throughput(Throughput::Elements(100));

    let cases = [
        (
            "ho_lee_100_steps_10_knots",
            ShortRateTreeConfig::ho_lee(100, 0.01),
        ),
        (
            "bdt_100_steps_10_knots",
            ShortRateTreeConfig::bdt(100, 0.20),
        ),
        (
            "bk_100_steps_10_knots",
            ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03),
        ),
    ];

    for (label, config) in cases {
        group.bench_with_input(BenchmarkId::from_parameter(label), &config, |b, config| {
            let curve = benchmark_discount_curve();
            let maturity = 5.0_f64;
            let mut valuator = Schedule::new(100, 1.05, false);
            for step in [20, 40, 60, 80] {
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

            b.iter(|| black_box(run_once(black_box(&curve))));
        });
    }

    group.finish();
}

fn bench_rates_credit_2f_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_credit_2f_tree");

    for steps in [50_usize, 100] {
        group.throughput(Throughput::Elements(steps as u64));
        let id = format!("calibrate_{steps}_steps");
        group.bench_with_input(BenchmarkId::from_parameter(id), &steps, |b, &steps| {
            let config = rates_credit_config(steps);
            let targets = rates_credit_targets(steps);
            let grid = calibrated_rates_credit_tree(steps);
            assert_eq!(grid.time_grid().expect("time grid").len(), steps + 1);

            b.iter(|| {
                let mut tree = RatesCreditTree::new(config.clone());
                tree.calibrate(black_box(&targets))
                    .expect("bench: 2F calibrate");
                black_box(tree)
            });
        });
    }

    for &(label, steps) in &[("price_50", 50_usize), ("price_100", 100_usize)] {
        let joint_evals = (steps * (steps + 1) * (2 * steps + 1) / 6) as u64;
        group.throughput(Throughput::Elements(joint_evals));
        group.bench_with_input(BenchmarkId::from_parameter(label), &steps, |b, &steps| {
            let tree = calibrated_rates_credit_tree(steps);
            let mut callable_valuator = Schedule::new(steps, 1.06, true);
            for year in 1..5 {
                let claim = &mut callable_valuator.claims[year * steps / 5];
                claim.cashflow = 0.06;
                claim.cap = Some(PAR_CAP);
            }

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

    let joint_evals_50 = (50 * 51 * 101 / 6) as u64;
    group.throughput(Throughput::Elements(joint_evals_50));
    group.bench_function("price_50_node_coupons", |b| {
        let tree = calibrated_rates_credit_tree(50);

        // Annual forwards of the curve. The first coupon is fixed; the other
        // four reset one year before payment.
        let discount_factors = rates_credit_targets(50).discount_factors;
        let forward =
            |payment: usize| discount_factors[payment - 10] / discount_factors[payment] - 1.0;
        let coupons: Vec<NodeCoupon> = [20, 30, 40, 50]
            .into_iter()
            .map(|payment_step| NodeCoupon {
                reset_step: payment_step - 10,
                payment_step,
                accrual: 1.0,
                notional: 1.0,
                base_index_rate: forward(payment_step),
                base_discount_forward: forward(payment_step),
                timing_scale: 1.0,
                params: RateControls {
                    spread_bp: rust_decimal::Decimal::ZERO,
                    gearing: rust_decimal::Decimal::ONE,
                    gearing_includes_spread: false,
                    index_floor_bp: None,
                    index_cap_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                },
            })
            .collect();
        let mut valuator = Schedule::new(50, 1.0 + forward(50), true);
        for payment in [10, 20, 30, 40] {
            valuator.claims[payment].cashflow = forward(payment);
        }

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

    group.throughput(Throughput::Elements(2048 * 50));
    group.bench_function("sample_paths_2048x50", |b| {
        let tree = calibrated_rates_credit_tree(50);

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
        tree.sample_path_into(42, 0, false, &mut path)
            .expect("sample 2F path");
        assert_eq!(path.len(), 51);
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
