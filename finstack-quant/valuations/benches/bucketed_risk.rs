//! Bucketed risk benchmarks for DV01 and CS01.
//!
//! Measures performance of bucketed risk calculations with varying bucket counts:
//! - Bucketed DV01 (interest rate risk) for bonds and swaps
//! - Bucketed CS01 (credit spread risk) for CDS
//! - Standard 11-point rate buckets and 11 calibrated credit-quote pillars
//!
//! Each bucket requires a separate curve bump and repricing, so performance
//! should scale linearly with the number of buckets.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/support/credit.rs"]
mod credit_support;
#[allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]
#[path = "../rates/tests/support/rates.rs"]
mod rates_support;
mod support;
use std::hint::black_box;
use time::Month;

// Test Instrument Creation

fn create_bond(tenor_years: i32) -> Bond {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + tenor_years, Month::January, 1).unwrap();

    {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((format!("BOND-{}Y", tenor_years)).into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("Bond::fixed should succeed with valid parameters")
}

fn create_swap(tenor_years: i32) -> InterestRateSwap {
    let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let end = Date::from_calendar_date(2025 + tenor_years, Month::January, 1).unwrap();

    rates_support::usd_irs_swap(
        InstrumentId::new(format!("IRS-{}Y", tenor_years)),
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.04, // 4% fixed rate
        start,
        end,
        PayReceive::Pay,
    )
    .unwrap()
}

fn create_cds(tenor_years: i32) -> CreditDefaultSwap {
    let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2025 + tenor_years, Month::January, 1).unwrap();

    credit_support::cds_buy_protection(
        format!("CDS-{}Y", tenor_years),
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0, // 200 bp spread
        start,
        maturity,
        "USD-OIS",
        "CORP-HAZARD",
    )
    .unwrap()
}

// Market Data Creation

fn create_ir_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9900),
            (0.5, 0.9800),
            (1.0, 0.9600),
            (2.0, 0.9200),
            (3.0, 0.8850),
            (5.0, 0.8200),
            (7.0, 0.7600),
            (10.0, 0.6800),
            (15.0, 0.5700),
            (20.0, 0.4800),
            (30.0, 0.3500),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.995603443277304),
            (0.25, 0.991164266563056),
            (0.375, 0.986683213533127),
            (0.5, 0.982161032358301),
            (0.625, 0.977613750592859),
            (0.75, 0.973057113658814),
            (0.875, 0.968491449282078),
            (1.0, 0.96391708450028),
            (1.125, 0.959334345625215),
            (1.25, 0.954743558205581),
            (1.375, 0.950145046990009),
            (1.5, 0.945539135890396),
            (1.625, 0.940926147945548),
            (1.75, 0.936306405285127),
            (1.875, 0.931680229093923),
            (2.0, 0.927047939576442),
            (2.125, 0.922409855921826),
            (2.25, 0.917766296269099),
            (2.375, 0.91311757767276),
            (2.5, 0.908464016068706),
            (2.625, 0.90380592624051),
            (2.75, 0.899143621786045),
            (2.875, 0.894477415084467),
            (3.0, 0.889807617263556),
            (3.125, 0.885137995730962),
            (3.25, 0.880472243595892),
            (3.375, 0.875810558590072),
            (3.5, 0.871153137115433),
            (3.625, 0.866500174232784),
            (3.75, 0.861851863650715),
            (3.875, 0.857208397714698),
            (4.0, 0.852569967396423),
            (4.125, 0.847936762283342),
            (4.25, 0.843308970568431),
            (4.375, 0.83868677904018),
            (4.5, 0.834070373072787),
            (4.625, 0.829459936616585),
            (4.75, 0.824855652188679),
            (4.875, 0.820257700863806),
            (5.0, 0.815666262265412),
            (5.125, 0.811084682850305),
            (5.25, 0.806516236151136),
            (5.375, 0.801960990558474),
            (5.5, 0.797419013460093),
            (5.625, 0.792890371242445),
            (5.75, 0.788375129292187),
            (5.875, 0.783873351997788),
            (6.0, 0.779385102751198),
            (6.125, 0.774910443949589),
            (6.25, 0.770449436997162),
            (6.375, 0.76600214230702),
            (6.5, 0.761568619303111),
            (6.625, 0.757148926422234),
            (6.75, 0.752743121116107),
            (6.875, 0.74835125985351),
            (7.0, 0.743973398122479),
            (7.1875, 0.737432973620303),
            (7.375, 0.730924350336037),
            (7.5625, 0.72444770320041),
            (7.75, 0.71800320223969),
            (7.9375, 0.711591012595335),
            (8.125, 0.705211294544325),
            (8.3125, 0.698864203520175),
            (8.5, 0.69254989013459),
            (8.6875, 0.686268500199782),
            (8.875, 0.680020174751424),
            (9.0625, 0.673805050072225),
            (9.25, 0.667623257716134),
            (9.4375, 0.661474924533137),
            (9.625, 0.65536017269466),
            (9.8125, 0.649279119719555),
            (10.0, 0.64323187850066),
            (10.3125, 0.633240940299762),
            (10.625, 0.623368658822283),
            (10.9375, 0.613614332055767),
            (11.25, 0.6039772483811),
            (11.5625, 0.594456686888306),
            (11.875, 0.585051917690078),
            (12.1875, 0.575762202233005),
            (12.5, 0.56658679360638),
            (12.8125, 0.557524936848565),
            (13.125, 0.548575869250803),
            (13.4375, 0.539738820658446),
            (13.75, 0.531013013769514),
            (14.0625, 0.522397664430525),
            (14.375, 0.513891981929555),
            (14.6875, 0.505495169286444),
            (15.0, 0.497206423540117),
            (15.3125, 0.489029711690409),
            (15.625, 0.480968680164261),
            (15.9375, 0.473022046684402),
            (16.25, 0.465188536839901),
            (16.5625, 0.457466884153669),
            (16.875, 0.449855830147316),
            (17.1875, 0.442354124403371),
            (17.5, 0.434960524624916),
            (17.8125, 0.427673796692653),
            (18.125, 0.420492714719432),
            (18.4375, 0.413416061102268),
            (18.75, 0.406442626571897),
            (19.0625, 0.399571210239862),
            (19.375, 0.392800619643206),
            (19.6875, 0.386129670786761),
            (20.0, 0.37955718818309),
            (20.625, 0.366717287160628),
            (21.25, 0.354284062920776),
            (21.875, 0.342245637132131),
            (22.5, 0.330590443680698),
            (23.125, 0.31930722161358),
            (23.75, 0.308385008205549),
            (24.375, 0.297813132147495),
            (25.0, 0.28758120685574),
            (25.625, 0.277679123901158),
            (26.25, 0.268097046557022),
            (26.875, 0.258825403464479),
            (27.5, 0.249854882414506),
            (28.125, 0.241176424245205),
            (28.75, 0.232781216853253),
            (29.375, 0.224660689318307),
            (30.0, 0.216806506139151),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

fn create_credit_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9900),
            (0.5, 0.9800),
            (1.0, 0.9600),
            (2.0, 0.9200),
            (3.0, 0.8850),
            (5.0, 0.8200),
            (7.0, 0.7600),
            (10.0, 0.6800),
            (15.0, 0.5700),
            (20.0, 0.4800),
            (30.0, 0.3500),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Replayable par-spread quotes are required for quote-space CS01.
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let pillars =
        [91, 182, 365, 730, 1095, 1825, 2555, 3650, 5475, 7300, 10950].map(|days| (days, 200.0));
    let hazard = credit_support::calibrated_hazard_curve_with_pillars(
        &source_market,
        base,
        "CORP-HAZARD",
        "CORP",
        "USD-OIS",
        &pillars,
    )
    .expect("calibrated CDS benchmark hazard with replay metadata");

    source_market.insert(hazard).expect("insert market curve")
}

fn validate_metrics(result: &ValuationResult, metrics: &[MetricId], curves: &[&str]) {
    assert_eq!(result.value.currency(), Currency::USD);
    assert!(result.value.amount().is_finite());
    assert!(
        result
            .get_measures()
            .values()
            .all(|value| value.is_finite())
    );
    for metric in metrics {
        assert!(
            result.get_measures().contains_key(metric),
            "missing {metric}"
        );
        if metric == &MetricId::BucketedDv01 || metric == &MetricId::BucketedCs01 {
            let mut total = 0.0_f64;
            for curve_id in curves {
                let prefix = format!("{metric}::{curve_id}::");
                let buckets: Vec<_> = result
                    .get_measures()
                    .iter()
                    .filter(|(key, _)| key.as_str().starts_with(&prefix))
                    .collect();
                assert_eq!(buckets.len(), 11, "expected eleven {curve_id} buckets");
                assert!(buckets.iter().any(|(_, value)| **value != 0.0));
                total += buckets.iter().map(|(_, value)| **value).sum::<f64>();
            }
            let reported = result.get_measures()[metric];
            assert_ne!(reported, 0.0);
            assert_eq!(
                result.metric_series(metric).len(),
                curves.len() * 11,
                "unexpected extra curves in {metric}"
            );
            let tol = 1e-6_f64.max(1e-10 * reported.abs());
            assert!(
                (total - reported).abs() <= tol,
                "conservation {metric}: bucket sum {total} vs reported {reported}"
            );
        }
    }
}

// USD controls prepared independently using QuantLib US settlement and SOFR
// calendars, Hagan-West discounting and log-linear 3M projection. The columns
// give PV, parallel DV01 and the total of 11 triangular shocks per curve.
// The parallel swap shock moves both curves together. Absolute tolerances
// cover double-precision summation roundoff.
fn validate_rate_risk(result: &ValuationResult, metrics: &[MetricId], curves: &[&str]) {
    validate_metrics(result, metrics, curves);
    let (pv, parallel, bucketed) = match result.instrument_id.as_str() {
        "BOND-2Y" => (1014686.1546464516, -196.4485695444914, -196.44856950348407),
        "BOND-5Y" => (1043882.9872989828, -470.1928330580963, -470.1928324214551),
        "BOND-10Y" => (1088889.0281878386, -882.2464659093118, -882.2464580631802),
        "BOND-20Y" => (1172793.4937527678, -1587.388970651836, -1587.38887603269),
        "BOND-30Y" => (1246389.289916489, -2186.237537776359, -2186.237179456903),
        "IRS-5Y" => (47100.16104958404, 4544.262416960617, 4544.262242091042),
        "IRS-10Y" => (341971.78801118536, 8096.633622664504, 8096.6323929355385),
        "IRS-30Y" => (1769696.6042609822, 15249.215805069292, 15249.196329486062),
        id => panic!("missing rate reference for {id}"),
    };
    assert!((result.value.amount() - pv).abs() < 1e-7);
    if metrics.contains(&MetricId::Dv01) {
        assert!((result.get_measures()[&MetricId::Dv01] - parallel).abs() < 1e-7);
    }
    if metrics.contains(&MetricId::BucketedDv01) {
        assert!((result.get_measures()[&MetricId::BucketedDv01] - bucketed).abs() < 1e-7);
    }
}

// Bucketed DV01 Benchmarks

fn bench_bond_schedule_reuse(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_schedule_reuse");
    // Supply the contractual T-2 fixing for the first floating coupon.
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(time::macros::date!(2024 - 12 - 30), 0.035)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("historical floating coupon fixing");
    let market = create_ir_market()
        .insert_series(fixing)
        .insert_swaption_hw1f(
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: time::macros::date!(2025 - 01 - 02),
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                kappa: 0.03,
                sigma: 0.01,
            },
        )
        .expect("HW1F model block");
    let fixed = create_bond(5);
    let as_of = fixed.issue_date;
    let mut floating = Bond::example_floating().expect("floating bond");
    floating.issue_date = as_of;
    floating.maturity = fixed.maturity;
    let mut callable = fixed.clone();
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            end: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    for (case, bond, curves) in [
        ("fixed_11", &fixed, &["USD-OIS"][..]),
        ("floating_22", &floating, &["USD-OIS", "USD-SOFR-3M"][..]),
        ("callable_pv", &callable, &[][..]),
    ] {
        let metrics = if curves.is_empty() {
            &[][..]
        } else {
            &[MetricId::BucketedDv01][..]
        };
        group.bench_function(case, |b| {
            support::bench(
                b,
                || {
                    bond.price_with_metrics(&market, as_of, metrics, Default::default())
                        .expect("bond valuation")
                },
                |result| {
                    validate_metrics(result, metrics, curves);
                    assert!(result.value.amount() > 0.0);
                    if curves.is_empty() {
                        assert!(result.value.amount() < 1043882.9872989828);
                    }
                },
            );
        });
    }
    group.finish();
}

fn bench_bond_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_bucketed_dv01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // The standard buckets are: [0.25, 0.5, 1, 2, 3, 5, 7, 10, 15, 20, 30] = 11 buckets
    // We can't easily control bucket count via the metric system, but we can
    // benchmark the standard bucketed DV01 calculation
    group.bench_function("10Y_bond_11_buckets", |b| {
        let market = create_ir_market();
        let bond = create_bond(10);
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&[MetricId::BucketedDv01]),
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("bond requested risk metrics")
            },
            |result| validate_rate_risk(result, &[MetricId::BucketedDv01], &["USD-OIS"]),
        );
    });

    // For comparison: parallel DV01 (single bump)
    group.bench_function("10Y_bond_parallel", |b| {
        let market = create_ir_market();
        let bond = create_bond(10);
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&[MetricId::Dv01]),
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("bond requested risk metrics")
            },
            |result| validate_rate_risk(result, &[MetricId::Dv01], &["USD-OIS"]),
        );
    });

    group.finish();
}

fn bench_swap_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("swap_bucketed_dv01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Test with different tenor swaps
    for tenor in [5, 10, 30].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y_bucketed", tenor)),
            tenor,
            |b, _| {
                let market = create_ir_market();
                let swap = create_swap(*tenor);
                support::bench(
                    b,
                    || {
                        swap.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::BucketedDv01]),
                            finstack_quant_valuations::instruments::PricingOptions::default(),
                        )
                        .expect("swap requested risk metrics")
                    },
                    |result| {
                        validate_rate_risk(
                            result,
                            &[MetricId::BucketedDv01],
                            &["USD-OIS", "USD-SOFR-3M"],
                        )
                    },
                );
            },
        );

        // Parallel DV01 for comparison
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y_parallel", tenor)),
            tenor,
            |b, _| {
                let market = create_ir_market();
                let swap = create_swap(*tenor);
                support::bench(
                    b,
                    || {
                        swap.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::Dv01]),
                            finstack_quant_valuations::instruments::PricingOptions::default(),
                        )
                        .expect("swap requested risk metrics")
                    },
                    |result| {
                        validate_rate_risk(result, &[MetricId::Dv01], &["USD-OIS", "USD-SOFR-3M"])
                    },
                );
            },
        );
    }

    group.finish();
}

fn bench_bond_bucketed_dv01_by_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_bucketed_dv01_by_tenor");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Show how bucketed DV01 performance varies with instrument maturity
    for tenor in [2, 5, 10, 20, 30].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            tenor,
            |b, _| {
                let market = create_ir_market();
                let bond = create_bond(*tenor);
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::BucketedDv01]),
                            finstack_quant_valuations::instruments::PricingOptions::default(),
                        )
                        .expect("bond requested risk metrics")
                    },
                    |result| validate_rate_risk(result, &[MetricId::BucketedDv01], &["USD-OIS"]),
                );
            },
        );
    }

    group.finish();
}

// Bucketed CS01 Benchmarks

fn bench_cds_bucketed_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_bucketed_cs01");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Quote-space CS01 uses the eleven calibrated replay pillars.
    group.bench_function("10Y_cds_11_buckets", |b| {
        let market = create_credit_market();
        let cds = create_cds(10);
        support::bench(
            b,
            || {
                cds.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&[MetricId::BucketedCs01]),
                    credit_support::pricing_options(),
                )
                .expect("cds requested risk metrics")
            },
            |result| validate_metrics(result, &[MetricId::BucketedCs01], &["CORP-HAZARD"]),
        );
    });

    // Parallel CS01 for comparison
    group.bench_function("10Y_cds_parallel", |b| {
        let market = create_credit_market();
        let cds = create_cds(10);
        support::bench(
            b,
            || {
                cds.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&[MetricId::Cs01]),
                    credit_support::pricing_options(),
                )
                .expect("cds requested risk metrics")
            },
            |result| validate_metrics(result, &[MetricId::Cs01], &["CORP-HAZARD"]),
        );
    });

    group.finish();
}

fn bench_cds_bucketed_cs01_by_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("cds_bucketed_cs01_by_tenor");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Show how bucketed CS01 performance varies with CDS maturity
    for tenor in [2, 5, 10, 20, 30].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            tenor,
            |b, _| {
                let market = create_credit_market();
                let cds = create_cds(*tenor);
                support::bench(
                    b,
                    || {
                        cds.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::BucketedCs01]),
                            credit_support::pricing_options(),
                        )
                        .expect("cds requested risk metrics")
                    },
                    |result| validate_metrics(result, &[MetricId::BucketedCs01], &["CORP-HAZARD"]),
                );
            },
        );
    }

    group.finish();
}

// Combined Risk Calculations

fn bench_combined_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("combined_risk_metrics");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Bond: parallel DV01 vs bucketed DV01 vs both

    group.bench_function("bond_parallel_only", |b| {
        let ir_market = create_ir_market();
        let bond = create_bond(10);
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&ir_market),
                    black_box(as_of),
                    black_box(&[MetricId::Dv01]),
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("bond requested risk metrics")
            },
            |result| validate_rate_risk(result, &[MetricId::Dv01], &["USD-OIS"]),
        );
    });

    group.bench_function("bond_bucketed_only", |b| {
        let ir_market = create_ir_market();
        let bond = create_bond(10);
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&ir_market),
                    black_box(as_of),
                    black_box(&[MetricId::BucketedDv01]),
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("bond requested risk metrics")
            },
            |result| validate_rate_risk(result, &[MetricId::BucketedDv01], &["USD-OIS"]),
        );
    });

    group.bench_function("bond_both", |b| {
        let ir_market = create_ir_market();
        let bond = create_bond(10);
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&ir_market),
                    black_box(as_of),
                    black_box(&[MetricId::Dv01, MetricId::BucketedDv01]),
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("bond requested risk metrics")
            },
            |result| {
                validate_rate_risk(
                    result,
                    &[MetricId::Dv01, MetricId::BucketedDv01],
                    &["USD-OIS"],
                )
            },
        );
    });

    // CDS: parallel CS01 vs bucketed CS01 vs both

    group.bench_function("cds_parallel_only", |b| {
        let credit_market = create_credit_market();
        let cds = create_cds(10);
        support::bench(
            b,
            || {
                cds.price_with_metrics(
                    black_box(&credit_market),
                    black_box(as_of),
                    black_box(&[MetricId::Cs01]),
                    credit_support::pricing_options(),
                )
                .expect("cds requested risk metrics")
            },
            |result| validate_metrics(result, &[MetricId::Cs01], &["CORP-HAZARD"]),
        );
    });

    group.bench_function("cds_bucketed_only", |b| {
        let credit_market = create_credit_market();
        let cds = create_cds(10);
        support::bench(
            b,
            || {
                cds.price_with_metrics(
                    black_box(&credit_market),
                    black_box(as_of),
                    black_box(&[MetricId::BucketedCs01]),
                    credit_support::pricing_options(),
                )
                .expect("cds requested risk metrics")
            },
            |result| validate_metrics(result, &[MetricId::BucketedCs01], &["CORP-HAZARD"]),
        );
    });

    group.bench_function("cds_both", |b| {
        let credit_market = create_credit_market();
        let cds = create_cds(10);
        support::bench(
            b,
            || {
                cds.price_with_metrics(
                    black_box(&credit_market),
                    black_box(as_of),
                    black_box(&[MetricId::Cs01, MetricId::BucketedCs01]),
                    credit_support::pricing_options(),
                )
                .expect("cds requested risk metrics")
            },
            |result| {
                validate_metrics(
                    result,
                    &[MetricId::Cs01, MetricId::BucketedCs01],
                    &["CORP-HAZARD"],
                )
            },
        );
    });

    group.finish();
}

fn bench_quoted_credit_risk(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_quoted_credit_risk");
    for explicit in [false, true] {
        let label = if explicit { "oas_first" } else { "implicit" };
        group.bench_function(label, |b| {
            let market = create_credit_market();
            let mut bond = create_bond(5);
            bond.credit_curve_id = Some("CORP-HAZARD".into());
            // Supply the observed clean quote for both OAS request orders.
            bond.instrument_pricing_overrides = bond
                .instrument_pricing_overrides
                .with_quoted_clean_price_pct(98.0);
            let mut metrics = vec![
                MetricId::BucketedDv01,
                MetricId::Cs01,
                MetricId::BucketedCs01,
            ];
            if explicit {
                metrics.insert(0, MetricId::Oas);
            }
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        &market,
                        bond.issue_date,
                        &metrics,
                        credit_support::pricing_options(),
                    )
                    .expect("quoted bond with calibrated credit")
                },
                |result| {
                    validate_metrics(result, &[MetricId::BucketedDv01], &["USD-OIS"]);
                    validate_metrics(
                        result,
                        &[MetricId::Cs01, MetricId::BucketedCs01],
                        &["CORP-HAZARD"],
                    );
                    assert!(result.get_measures()[&MetricId::Cs01] < 0.0);
                },
            );
        });
    }
    group.finish();
}

fn bench_historical_credit_quote_replay(c: &mut Criterion) {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use finstack_quant_valuations::metrics::risk::{
        MarketScenario, RiskFactorShift, RiskFactorType, apply_market_scenario,
    };

    fn check_quotes(market: &MarketContext, id: &str, expected: &[f64]) {
        let hazard = market.get_hazard(id).expect("hazard");
        let recipe = hazard.hazard_calibration().expect("replay recipe");
        let inputs = recipe.spread_risk_inputs();
        assert_eq!(inputs.len(), expected.len());
        for (input, target) in inputs.iter().zip(expected) {
            let actual = input.quote["spread_bp"].as_f64().expect("par quote");
            assert!((actual - target).abs() < 1e-9, "{id} {actual} vs {target}");
        }
    }

    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration inputs");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let market = MarketContext::try_from(calibrated.result.final_market).expect("market");
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
    // Example 03 first IMM expiry June 20 2027, 408 ACT/360 days.
    check_quotes(&market, "ISSUER-A-CDS", &[80., 110., 130., 145., 155.]);
    let scenario = MarketScenario::new(
        hazard.base_date(),
        vec![RiskFactorShift {
            factor: RiskFactorType::CreditSpread {
                curve_id: "ISSUER-A-CDS".into(),
                tenor_years: 1.1333333333333333,
            },
            shift: 0.001,
        }],
    );
    let provider = CachedRecalibrationProvider::default();
    // Prime the persistent provider, verify a cache hit and a fresh provider.
    for source in [
        &provider,
        &provider,
        &CachedRecalibrationProvider::default(),
    ] {
        let shocked =
            apply_market_scenario(&scenario, &market, Some(source)).expect("exact quote replay");
        check_quotes(&shocked, "ISSUER-A-CDS", &[90., 110., 130., 145., 155.]);
    }
    c.bench_function("historical_credit_quote_replay_10bp/cached_result", |b| {
        b.iter(|| {
            black_box(
                apply_market_scenario(black_box(&scenario), black_box(&market), Some(&provider))
                    .expect("exact quote replay"),
            )
        });
    });
    c.bench_function("historical_credit_quote_replay_10bp/fresh_provider", |b| {
        b.iter(|| {
            let provider = CachedRecalibrationProvider::default();
            black_box(
                apply_market_scenario(black_box(&scenario), black_box(&market), Some(&provider))
                    .expect("uncached exact quote replay"),
            )
        });
    });
}

// Criterion Configuration

criterion_group!(
    benches,
    bench_bond_schedule_reuse,
    bench_quoted_credit_risk,
    bench_historical_credit_quote_replay,
    bench_bond_bucketed_dv01,
    bench_swap_bucketed_dv01,
    bench_bond_bucketed_dv01_by_tenor,
    bench_cds_bucketed_cs01,
    bench_cds_bucketed_cs01_by_tenor,
    bench_combined_metrics,
);
criterion_main!(benches);
