//! Bond pricing benchmarks.
//!
//! Measures performance of critical bond pricing operations:
//! - YTM solver convergence
//! - Duration and convexity calculations
//! - DV01 calculation
//! - Yield-basis DV01 calculation
//! - Clean/dirty price computation
//!
//! Market Standards Review (Week 5)

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use std::hint::black_box;
use time::Month;

fn check_money(value: &Money, currency: Currency) {
    assert_eq!(value.currency(), currency);
    assert!(value.amount().is_finite());
}

fn check_valuation(
    result: &finstack_quant_valuations_core::results::ValuationResult,
    currency: Currency,
    metrics: &[MetricId],
) {
    check_money(&result.value, currency);
    assert!(
        result
            .get_measures()
            .values()
            .all(|value| value.is_finite())
    );
    for metric in metrics {
        let prefix = format!("{}::", metric.as_str());
        assert!(
            result.get_measures().contains_key(metric)
                || result
                    .get_measures()
                    .keys()
                    .any(|key| key.as_str().starts_with(&prefix)),
            "missing requested metric {metric}"
        );
    }
}

fn create_test_bond(maturity_years: i32) -> Bond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + maturity_years, Month::January, 1).unwrap();

    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id((format!("BOND-{}Y", maturity_years)).into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters")
}

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
            (30.0, 0.40),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let forward_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.994375253456361),
            (0.25, 0.98875124572718),
            (0.375, 0.983128323134849),
            (0.5, 0.977506829936218),
            (0.625, 0.97188710829143),
            (0.75, 0.966269498233266),
            (0.875, 0.96065433763699),
            (1.0, 0.955041962190715),
            (1.125, 0.949436414095015),
            (1.25, 0.943841645801078),
            (1.375, 0.93825785526549),
            (1.5, 0.932685238506454),
            (1.625, 0.927123989596932),
            (1.75, 0.921574300658061),
            (1.875, 0.916036361852831),
            (2.0, 0.910510361380034),
            (2.125, 0.904996485468475),
            (2.25, 0.899494918371453),
            (2.375, 0.894005842361499),
            (2.5, 0.888529437725386),
            (2.625, 0.883065882759394),
            (2.75, 0.877615353764839),
            (2.875, 0.872178025043864),
            (3.0, 0.866754068895489),
            (3.125, 0.861347020242143),
            (3.25, 0.855960327750733),
            (3.375, 0.850594031924348),
            (3.5, 0.845248172059375),
            (3.625, 0.839922786250618),
            (3.75, 0.834617911396478),
            (3.875, 0.829333583204187),
            (4.0, 0.824069836195111),
            (4.125, 0.818826703710106),
            (4.25, 0.813604217914933),
            (4.375, 0.808402409805731),
            (4.5, 0.803221309214547),
            (4.625, 0.798060944814917),
            (4.75, 0.792921344127507),
            (4.875, 0.787802533525806),
            (5.0, 0.782704538241868),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(
            Date::from_calendar_date(2024, Month::December, 30).unwrap(),
            0.045,
        )],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(forward_curve)
        .expect("insert market curve")
        .insert_series(fixings)
}

fn create_hazard_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let hazard = HazardCurve::builder("USD-HAZARD")
        .base_date(base)
        .recovery_rate(0.40)
        .knots([(10.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    create_market().insert(hazard).expect("insert market curve")
}

fn bench_bond_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_pv");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = create_test_bond(*tenor);
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(as_of))
                            .expect("bond PV")
                    },
                    |value| check_money(value, Currency::USD),
                );
            },
        );
    }
    group.finish();
}

fn bench_street_coupon_slots(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_street_coupon_slots");
    for years in [1, 5, 30] {
        group.bench_function(BenchmarkId::from_parameter(years * 12), |b| {
            let market = create_market();
            let mut bond = create_test_bond(years);
            bond.cashflow_spec = CashflowSpec::fixed(0.05, Tenor::monthly(), DayCount::Thirty360)
                .expect("monthly fixed cash");
            bond.quote_compounding = finstack_quant_core::math::Compounding::MONTHLY;
            bond.settlement_convention = Some(
                finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                    settlement_days: 0,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: None,
                },
            );
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        &market,
                        bond.issue_date,
                        &[MetricId::Ytm],
                        Default::default(),
                    )
                    .expect("par monthly Street yield")
                },
                |result| {
                    check_valuation(result, Currency::USD, &[MetricId::Ytm]);
                    assert!((result.get_measures()[&MetricId::Ytm] - 0.05).abs() < 1e-8);
                },
            );
        });
    }
    group.finish();
}

fn bench_bond_ytm(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_ytm_solve");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let mut bond = create_test_bond(*tenor);
                bond.instrument_pricing_overrides =
                    InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
                let metrics = [MetricId::Ytm];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_valuation(result, Currency::USD, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_duration(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_duration");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = create_test_bond(*tenor);
                let metrics = [MetricId::DurationMod, MetricId::Convexity];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_valuation(result, Currency::USD, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_dv01");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = create_test_bond(*tenor);
                let metrics = [MetricId::Dv01];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_valuation(result, Currency::USD, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_yield_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_yield_dv01");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let mut bond = create_test_bond(*tenor);
                bond.instrument_pricing_overrides =
                    InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.25);
                let metrics = [MetricId::YieldDv01];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_valuation(result, Currency::USD, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn tree_market() -> MarketContext {
    create_market()
        .insert_swaption_hw1f(
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: time::macros::date!(2025 - 01 - 01),
                day_count: DayCount::Act365F,
                kappa: 0.03,
                sigma: 0.01,
            },
        )
        .expect("HW1F model block")
}

fn create_callable_bond(maturity_years: i32) -> Bond {
    let mut bond = create_test_bond(maturity_years);
    let call_dates = match maturity_years {
        5 => [2027, 2028],
        10 => [2030, 2031],
        30 => [2040, 2041],
        _ => unreachable!("benchmark maturities"),
    };
    bond.call_put = Some(CallPutSchedule {
        calls: call_dates
            .into_iter()
            .zip([101.0, 100.5])
            .map(|(year, price_pct_of_par)| {
                let date = Date::from_calendar_date(year, Month::January, 1).expect("call date");
                CallPut {
                    start: date,
                    end: date,
                    price_pct_of_par,
                    make_whole: None,
                }
            })
            .collect(),
        puts: Vec::new(),
    });
    bond.instrument_pricing_overrides.model_config.tree_model = Some(
        finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    bond
}

fn quoted_at_99(mut bond: Bond) -> Bond {
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(99.0);
    bond
}

fn create_floating_note(maturity_years: i32) -> Bond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + maturity_years, Month::January, 1).unwrap();
    let mut bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: format!("FRN-{}Y", maturity_years).into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .expect("Bond::floating should succeed with valid parameters");
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.25);
    bond
}

fn bench_callable_bond_tree_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_tree_pricing");
    for tenor in [5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = tree_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = create_callable_bond(*tenor);
                assert!(
                    bond.call_put
                        .as_ref()
                        .is_some_and(CallPutSchedule::has_options)
                );
                assert!(bond.credit_curve_id.is_none());
                assert!(
                    bond.instrument_pricing_overrides
                        .market_quotes
                        .quoted_clean_price_pct
                        .is_none()
                );
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(as_of))
                            .expect("callable tree PV")
                    },
                    |value| check_money(value, Currency::USD),
                );
            },
        );
    }
    group.finish();
}

/// OAS through the production metric (prepared tree, Brent on OAS).
fn bench_tree_oas_solver(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_tree_oas");
    for tenor in [5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = tree_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = quoted_at_99(create_callable_bond(*tenor));
                assert!(
                    bond.call_put
                        .as_ref()
                        .is_some_and(CallPutSchedule::has_options)
                );
                let metrics = [MetricId::Oas];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            &metrics,
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("tree OAS")
                    },
                    |result| check_valuation(result, Currency::USD, &metrics),
                );
            },
        );
    }
    group.finish();
}

/// OAS metric on a 10Y callable at an explicit 100-step Hull-White tree.
fn bench_tree_step_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("tree_step_scaling");
    let steps = 100;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}steps", steps)),
        &steps,
        |b, steps| {
            let market = tree_market();
            let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let mut bond = quoted_at_99(create_callable_bond(10));
            bond.instrument_pricing_overrides.model_config.tree_steps = Some(*steps);
            assert_eq!(
                bond.instrument_pricing_overrides.model_config.tree_steps,
                Some(100)
            );
            let metrics = [MetricId::Oas];
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        &metrics,
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("100-step tree OAS")
                },
                |result| check_valuation(result, Currency::USD, &metrics),
            );
        },
    );
    group.finish();
}

fn bench_spread_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_spread_metrics");
    for (label, metric) in [
        ("z_spread_10Y", MetricId::ZSpread),
        ("i_spread_10Y", MetricId::ISpread),
        ("asw_par_10Y", MetricId::ASWPar),
        ("asw_market_10Y", MetricId::ASWMarket),
    ] {
        group.bench_function(label, |b| {
            let market = create_market();
            let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let mut bond = create_test_bond(10);
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.25);
            let metrics = [metric.clone()];
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect(label)
                },
                |result| check_valuation(result, Currency::USD, &metrics),
            );
        });
    }
    group.bench_function("discount_margin_5Y", |b| {
        let market = create_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let frn = create_floating_note(5);
        let metrics = [MetricId::DiscountMargin];
        support::bench(
            b,
            || {
                frn.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("discount margin")
            },
            |result| check_valuation(result, Currency::USD, &metrics),
        );
    });
    group.finish();
}

const BOND_LSMC_BENCH_PATHS: usize = 64;

fn create_stochastic_hazard_callable(
    maturity_years: i32,
    floating_pik: bool,
    paths: usize,
) -> Bond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + maturity_years, Month::January, 1).unwrap();
    let mut bond = if floating_pik {
        let mut bond =
            finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
                finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
                    id: format!("FRN-PIK-CALL-{}Y", maturity_years).into(),
                    notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                    forward_curve_id: "USD-SOFR-3M".into(),
                    spread_bp: 200.into(),
                    issue_date: issue,
                    maturity,
                    frequency: Tenor::quarterly(),
                    quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                    day_count: DayCount::Act360,
                    discount_curve_id: "USD-OIS".into(),
                },
                finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
            )
            .expect("floating PIK benchmark bond");
        if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
            spec.coupon_type = CouponType::Pik;
            spec.rate_spec.index_floor_bp = Some(rust_decimal::Decimal::ZERO);
        }
        bond
    } else {
        create_test_bond(maturity_years)
    };
    bond.credit_curve_id = Some(CurveId::new("USD-HAZARD"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            end: Date::from_calendar_date(2024 + maturity_years, Month::January, 1).unwrap(),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let model = &mut bond.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.01);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.02);
    model.hazard_mean_reversion = Some(0.0);
    model.rate_credit_correlation = Some(0.25);
    model.mc_paths = Some(paths);
    model.mc_antithetic = Some(true);
    bond
}

/// Exercise the actual stochastic rates-credit LSMC path. Each case carries
/// an inclusive multi-year call window, so the engine builds daily exercise
/// opportunities. Routine runs use 64 paths to keep the full benchmark suite
/// bounded; the path count is included in every benchmark name.
fn bench_stochastic_hazard_callable_lsmc(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_stochastic_hazard_lsmc");
    let paths = BOND_LSMC_BENCH_PATHS;
    for tenor in [5, 10] {
        for (case, floating_pik) in [
            ("fixed_daily_call", false),
            ("floating_pik_daily_call", true),
        ] {
            let id = format!("{case}_{tenor}Y_{paths}paths");
            group.bench_function(id, |b| {
                let market = create_hazard_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let bond = create_stochastic_hazard_callable(tenor, floating_pik, paths);
                assert!(bond.credit_curve_id.is_some());
                assert!(
                    bond.call_put
                        .as_ref()
                        .is_some_and(CallPutSchedule::has_options)
                );
                assert_eq!(
                    bond.instrument_pricing_overrides.model_config.mc_paths,
                    Some(paths)
                );
                assert_eq!(
                    bond.instrument_pricing_overrides.model_config.hazard_sigma,
                    Some(0.02)
                );
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(as_of))
                            .expect("stochastic hazard bond")
                    },
                    |value| check_money(value, Currency::USD),
                );
            });
        }
    }
    group.finish();
}

/// A 10Y bond callable at par every day of a 5-year window (2030-2035),
/// priced on the Hull-White tree and through the production OAS metric.
fn create_call_window_bond() -> Bond {
    let mut bond = create_test_bond(10);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            end: Date::from_calendar_date(2035, Month::January, 1).unwrap(),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.instrument_pricing_overrides.model_config.tree_model = Some(
        finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    bond
}

fn bench_call_window(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_call_window");
    group.bench_function("tree_pv_5y_window", |b| {
        let market = tree_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let unquoted = create_call_window_bond();
        support::bench(
            b,
            || {
                unquoted
                    .value(black_box(&market), black_box(as_of))
                    .expect("call-window tree PV")
            },
            |value| check_money(value, Currency::USD),
        );
    });
    for (label, metrics) in [
        (
            "workout_metrics_5y_window",
            vec![
                MetricId::Ytw,
                MetricId::ISpread,
                MetricId::ZSpread,
                MetricId::DurationMac,
                MetricId::DurationMod,
                MetricId::Convexity,
                MetricId::YieldDv01,
                MetricId::ASWMarket,
            ],
        ),
        ("oas_metric_5y_window", vec![MetricId::Oas]),
    ] {
        group.bench_function(label, |b| {
            let market = tree_market();
            let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let quoted = quoted_at_99(create_call_window_bond());
            support::bench(
                b,
                || {
                    quoted
                        .price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            &metrics,
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect(label)
                },
                |result| check_valuation(result, Currency::USD, &metrics),
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_street_coupon_slots,
    bench_bond_pv,
    bench_bond_ytm,
    bench_bond_duration,
    bench_bond_dv01,
    bench_bond_yield_dv01,
    bench_callable_bond_tree_pv,
    bench_tree_oas_solver,
    bench_tree_step_scaling,
    bench_spread_metrics,
    bench_stochastic_hazard_callable_lsmc,
    bench_call_window
);
criterion_main!(benches);
