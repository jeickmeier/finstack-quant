//! Fixed income misc pricing benchmarks.
//!
//! Covers:
//! - [`TermLoan`]: fixed coupons, a floating discount-margin solve and a callable tree.
//! - [`RevolvingCredit`]: deterministic and Monte Carlo utilization, floating coupon.
//! - [`AgencyMbsPassthrough`] / [`AgencyTba`]: prepayment-adjusted cashflows and OAS.
//! - [`FiIndexTotalReturnSwap`]: carry-based TRS with yield/duration market data.
//! - [`DollarRoll`]: value of the front and back month settlements.
//!
//! Discount curves have ten knots. Agency CMO waterfall benchmarks live in
//! `finstack-quant-valuations-structured-credit`'s `cmo_pricing` target.

#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, PrepaymentModelSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{MarketScalar, ScalarTimeSeries};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, TrsScheduleSpec};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::dollar_roll::DollarRoll;
use finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations_fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, PoolType,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::tba::{AgencyTba, TbaTerm};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use std::hint::black_box;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

fn discount_market() -> MarketContext {
    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            AS_OF,
            InterpStyle::LogLinear,
        ))
        .expect("insert market curve")
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

fn check_metrics(result: &ValuationResult, metrics: &[MetricId]) {
    check_usd(&result.value);
    for metric in metrics {
        assert!(
            result.metric(metric.clone()).is_some_and(f64::is_finite),
            "{metric}"
        );
    }
}

fn maturity_in(years: i32) -> Date {
    AS_OF.add_months(12 * years).expect("maturity")
}

fn term_loan(maturity: Date) -> TermLoan {
    TermLoan::builder()
        .id("TL-BENCH".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .expect("term loan")
}

fn revolving_credit_floating(maturity: Date) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-BENCH".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Floating(
            finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: Decimal::ONE_HUNDRED,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            },
        ))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 0.0).expect("fees"))
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.40)
        .build()
        .expect("revolver")
}

fn revolving_credit_market() -> MarketContext {
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(AS_OF)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.994973612276838),
                (0.25, 0.989895150547585),
                (0.375, 0.984765672057704),
                (0.5, 0.979586240541114),
                (0.625, 0.974357925855023),
                (0.75, 0.969081803614301),
                (0.875, 0.963758954825533),
                (1.0, 0.958390465520947),
                (1.125, 0.953003484725143),
                (1.25, 0.947624573195168),
                (1.375, 0.942253936808714),
                (1.5, 0.93689177969888),
                (1.625, 0.931538304244979),
                (1.75, 0.926193711063598),
                (1.875, 0.920858198999918),
                (2.0, 0.915531965119288),
                (2.125, 0.910215204699056),
                (2.25, 0.90490811122066),
                (2.375, 0.899610876361968),
                (2.5, 0.894323689989879),
                (2.625, 0.889046740153173),
                (2.75, 0.883780213075625),
                (2.875, 0.878524293149362),
                (3.0, 0.873279162928479),
                (3.125, 0.868048393930323),
                (3.25, 0.862835474291493),
                (3.375, 0.857640459233966),
                (3.5, 0.852463402810924),
                (3.625, 0.847304357910418),
                (3.75, 0.842163376259109),
                (3.875, 0.837040508426073),
                (4.0, 0.831935803826672),
                (4.125, 0.826849310726495),
                (4.25, 0.821781076245362),
                (4.375, 0.816731146361392),
                (4.5, 0.811699565915137),
                (4.625, 0.806686378613781),
                (4.75, 0.801691627035395),
                (4.875, 0.79671535263326),
                (5.0, 0.791757595740247),
                (5.125, 0.786818395573262),
                (5.25, 0.781897790237742),
                (5.375, 0.77699581673222),
                (5.5, 0.772112510952935),
                (5.625, 0.767247907698516),
                (5.75, 0.762402040674702),
                (5.875, 0.757574942499135),
                (6.0, 0.752766644706196),
                (6.125, 0.747977177751902),
                (6.25, 0.743206571018849),
                (6.375, 0.738454852821215),
                (6.5, 0.733722050409809),
                (6.625, 0.729008189977171),
                (6.75, 0.724313296662723),
                (6.875, 0.719637394557969),
                (7.0, 0.714980506711743),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(date!(2024 - 12 - 30), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("revolver reset fixing");
    discount_market()
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings)
}

fn bench_term_loan_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("term_loan_pv");
    for years in [3, 5, 7] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{years}Y")),
            &years,
            |b, years| {
                let market = discount_market();
                let maturity = maturity_in(*years);
                let instrument = term_loan(maturity);
                support::bench(
                    b,
                    || {
                        instrument
                            .value(black_box(&market), black_box(AS_OF))
                            .expect("term_loan_pv")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

fn bench_revolving_credit_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("revolving_credit_pv");
    for years in [3, 5] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{years}Y")),
            &years,
            |b, years| {
                let market = revolving_credit_market();
                let maturity = maturity_in(*years);
                let instrument = revolving_credit_floating(maturity);
                support::bench(
                    b,
                    || {
                        instrument
                            .value(black_box(&market), black_box(AS_OF))
                            .expect("revolving_credit_pv")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

/// Floating 5Y term loan: the discount-margin solve reprices its flows at
/// every Brent iteration.
fn bench_term_loan_discount_margin(c: &mut Criterion) {
    let mut group = c.benchmark_group("term_loan_discount_margin_10_knots");

    group.bench_function("5Y_quarterly", |b| {
        let market = revolving_credit_market();
        let mut loan = term_loan(date!(2030 - 01 - 01));
        loan.rate = RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: Decimal::from(350),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        });
        loan.frequency = Tenor::quarterly();
        loan.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(98.5);

        support::bench(
            b,
            || {
                loan.price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    &[MetricId::DiscountMargin],
                    PricingOptions::default(),
                )
                .expect("term_loan_discount_margin")
            },
            |result| check_metrics(result, &[MetricId::DiscountMargin]),
        );
    });
    group.finish();
}

/// Callable 5Y fixed term loan on the short-rate tree.
fn bench_term_loan_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("term_loan_tree");

    group.bench_function("5Y_callable", |b| {
        use finstack_quant_valuations_fixed_income::term_loan::{
            LoanCall, LoanCallSchedule, LoanCallType,
        };

        let market = discount_market();
        let mut loan = term_loan(date!(2030 - 01 - 01));
        loan.call_schedule = Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        });

        support::bench(
            b,
            || {
                loan.value(black_box(&market), black_box(AS_OF))
                    .expect("term_loan_tree")
            },
            check_usd,
        );
    });
    group.finish();
}

/// Stochastic 3Y floating revolver: 512 three-factor paths.
fn bench_revolving_credit_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("revolving_credit_mc");
    group.bench_function("3Y_512_paths", |b| {
        use finstack_quant_valuations_fixed_income::revolving_credit::{
            StochasticUtilizationSpec, UtilizationProcess,
        };

        let market = revolving_credit_market();
        let mut facility = revolving_credit_floating(date!(2028 - 01 - 01));
        if let RateSpec::Floating(spec) = &mut facility.rate {
            // Reset on the valuation date: no historical fixing is needed.
            spec.reset_lag_days = 0;
        }
        facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.6,
                kappa: 1.0,
                sigma: 0.2,
                spread_sensitivity: 0.0,
            },
            mc_config: None,
        }));
        // 256 antithetic estimators simulate 512 paths.
        facility.instrument_pricing_overrides = facility
            .instrument_pricing_overrides
            .clone()
            .with_mc_paths(256)
            .with_mc_antithetic(true);

        support::bench(
            b,
            || {
                facility
                    .value(black_box(&market), black_box(AS_OF))
                    .expect("revolving_credit_mc")
            },
            check_usd,
        );
    });
    group.finish();
}

fn bench_agency_mbs_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("agency_mbs_pv");
    group.bench_function("passthrough_example", |b| {
        let market = discount_market();
        let mbs = AgencyMbsPassthrough::example().expect("example instrument");
        support::bench(
            b,
            || {
                mbs.value(black_box(&market), black_box(AS_OF))
                    .expect("MBS PV")
            },
            check_usd,
        );
    });
    group.bench_function("tba_example", |b| {
        let market = discount_market();
        let tba = AgencyTba::example().expect("example instrument");
        support::bench(
            b,
            || {
                tba.value(black_box(&market), black_box(AS_OF))
                    .expect("TBA PV")
            },
            check_usd,
        );
    });
    group.finish();
}

/// MBS risk metrics: 512-path MC-OAS solve plus effective duration/convexity.
fn bench_agency_mbs_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("agency_mbs_metrics_10_knots");
    for (label, metrics) in [
        ("oas", vec![MetricId::Oas]),
        (
            "duration_convexity",
            vec![MetricId::DurationMod, MetricId::Convexity],
        ),
    ] {
        group.bench_function(label, |b| {
            let market = discount_market();
            let mut mbs = AgencyMbsPassthrough::example().expect("example instrument");
            mbs.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(95.0);
            support::bench(
                b,
                || {
                    mbs.price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        &metrics,
                        PricingOptions::default(),
                    )
                    .expect("MBS metrics")
                },
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.finish();
}

/// OAS solves over five path and WAM sizes, and four payment and seasoning variants.
fn bench_agency_mbs_oas_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("agency_mbs_oas_scaling_10_knots");
    // Label, paths, remaining WAM, agency, stated delay, Act/360 pool at a
    // mid-month date, and seasoned pool.
    for (label, paths, months, agency, stated_delay_days, act360, seasoned) in [
        (
            "paths_512_months_360",
            512,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "paths_2048_months_360",
            2048,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "paths_8192_months_360",
            8192,
            360,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "paths_2048_months_60",
            2048,
            60,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "paths_2048_months_180",
            2048,
            180,
            AgencyProgram::Fnma,
            None,
            false,
            false,
        ),
        (
            "gnma_i_paths_2048_months_360",
            2048,
            360,
            AgencyProgram::GnmaI,
            None,
            false,
            false,
        ),
        (
            "delay_15_paths_2048_months_360",
            2048,
            360,
            AgencyProgram::Fnma,
            Some(15),
            false,
            false,
        ),
        (
            "fresh_act360_paths_2048_months_300",
            2048,
            300,
            AgencyProgram::Fnma,
            None,
            true,
            false,
        ),
        (
            "seasoned_act360_paths_2048_months_300",
            2048,
            300,
            AgencyProgram::Fnma,
            None,
            true,
            true,
        ),
    ] {
        group.bench_function(label, |b| {
            let as_of = if act360 {
                date!(2026 - 01 - 15)
            } else {
                date!(2025 - 01 - 01)
            };
            let accrual_start = as_of.replace_day(1).expect("accrual month");
            let issue_date = if seasoned {
                date!(2021 - 01 - 01)
            } else {
                accrual_start
            };
            let maturity = accrual_start
                .add_months(i32::try_from(months).expect("bounded WAM"))
                .expect("contractual maturity");
            let mut mbs = AgencyMbsPassthrough::builder()
                .id(InstrumentId::new("MBS-OAS"))
                .pool_id("MBS-OAS-POOL".into())
                .agency(agency)
                .pool_type(PoolType::Generic)
                .original_face(Money::from((1_000_000_i64, Currency::USD)))
                .current_face(Money::from((
                    if act360 { 850_000_i64 } else { 1_000_000_i64 },
                    Currency::USD,
                )))
                .wac(0.045)
                .coupon(0.04)
                .servicing_fee_bp(25.0)
                .guarantee_fee_bp(25.0)
                .wam_months(months)
                .issue_date(issue_date)
                .issue_loan_age_months(0)
                .maturity(maturity)
                .stated_delay_days_opt(stated_delay_days)
                .last_paid_accrual_end_opt(None)
                .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
                .discount_curve_id(CurveId::new("USD-OIS"))
                .day_count(if act360 {
                    DayCount::Act360
                } else {
                    DayCount::Thirty360
                })
                .build()
                .expect("MBS fixture");
            mbs.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(95.0);
            let model = &mut mbs.instrument_pricing_overrides.model_config;
            model.mc_paths = Some(paths);
            model.hw1f_mean_reversion = Some(0.05);
            model.hw1f_sigma = Some(0.01);
            model.mc_seed_scenario = Some("base".into());
            let market = MarketContext::new()
                .insert(discount::discount_curve(
                    "USD-OIS",
                    as_of,
                    InterpStyle::LogLinear,
                ))
                .expect("insert market curve");
            let metrics = [MetricId::Oas];
            support::bench(
                b,
                || {
                    mbs.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        PricingOptions::default(),
                    )
                    .expect("MBS OAS")
                },
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.finish();
}

// FI Index TRS

/// Market context for FI TRS: discount, forward, and scalar yield/duration data.
fn fi_trs_market() -> MarketContext {
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(AS_OF)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.994973612276838),
                (0.25, 0.989895150547585),
                (0.375, 0.984765672057704),
                (0.5, 0.979586240541114),
                (0.625, 0.974357925855023),
                (0.75, 0.969081803614301),
                (0.875, 0.963758954825533),
                (1.0, 0.958390465520947),
                (1.25, 0.947631976541066),
                (1.5, 0.936921058024467),
                (1.75, 0.926258836348441),
                (2.0, 0.915646413767819),
                (2.25, 0.905084868347009),
                (2.5, 0.894575253902205),
                (2.75, 0.884118599953674),
                (3.0, 0.873715911688034),
                (3.25, 0.863368169930418),
                (3.5, 0.853076331126421),
                (3.75, 0.842841327333738),
                (4.0, 0.832664066223354),
                (4.25, 0.822545431090202),
                (4.5, 0.812486280873149),
                (4.75, 0.802487450184198),
                (5.0, 0.792549749346778),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        // The first deposit starts on 1 January and fixes two business days before.
        vec![(date!(2024 - 12 - 30), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("SOFR fixing");
    discount_market()
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixings)
        .insert_price(
            "US-CORP-INDEX",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "US-CORP-YIELD",
            MarketScalar::unitless(0.055).expect("valid scalar"),
        )
        .insert_price(
            "US-CORP-DURATION",
            MarketScalar::unitless(5.5).expect("valid scalar"),
        )
        .insert_price(
            "US-CORP-CONVEXITY",
            MarketScalar::unitless(0.30).expect("valid scalar"),
        )
}

/// Scale FI TRS pricing vs tenor (1Y, 3Y, 5Y).
///
/// Measures the carry-based TRS model: per-period yield computation, financing
/// leg floating-rate projection, and discounting over the payment schedule.
fn bench_fi_trs_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("fi_trs_pv");
    for (label, years) in [("1Y", 1), ("3Y", 3), ("5Y", 5)] {
        group.bench_with_input(BenchmarkId::from_parameter(label), &years, |b, years| {
            let market = fi_trs_market();
            let maturity = maturity_in(*years);
            let mut trs = FiIndexTotalReturnSwap::example().expect("example instrument");
            trs.schedule = TrsScheduleSpec::from_params(
                AS_OF,
                maturity,
                finstack_quant_cashflows::builder::ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::quarterly(),
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::Following,
                        calendar_id: Some("weekends_only".into()),
                        stub: StubKind::None,
                        grid: finstack_quant_core::dates::GridMode::Natural,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                    },
                )
                .expect("valid schedule conventions"),
            );

            support::bench(
                b,
                || {
                    trs.value(black_box(&market), black_box(AS_OF))
                        .expect("FI TRS PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

// Dollar Roll

/// Dollar roll value: the discounted front and back month settlements.
fn bench_dollar_roll_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("dollar_roll_pv");
    for (label, drop_bp) in [
        ("tight_10bp", 0.10_f64),
        ("wide_50bp", 0.50),
        ("neg_neg10bp", -0.10),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &drop_bp,
            |b, drop_bp| {
                let market = discount_market();
                let front_price = 98.50_f64;
                let back_price = front_price - drop_bp;
                let roll = DollarRoll::builder()
                    .id(InstrumentId::new("ROLL-BENCH"))
                    .agency(AgencyProgram::Fnma)
                    .coupon(0.04)
                    .term(TbaTerm::ThirtyYear)
                    .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
                    .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                    .front_settlement_year(2025)
                    .front_settlement_month(3)
                    .back_settlement_year(2025)
                    .back_settlement_month(4)
                    .front_price(front_price)
                    .back_price(back_price)
                    .discount_curve_id(CurveId::new("USD-OIS"))
                    .build()
                    .expect("dollar roll");

                support::bench(
                    b,
                    || {
                        roll.value(black_box(&market), black_box(AS_OF))
                            .expect("dollar roll PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_term_loan_pv,
    bench_revolving_credit_pv,
    bench_term_loan_discount_margin,
    bench_term_loan_tree,
    bench_revolving_credit_mc,
    bench_agency_mbs_pv,
    bench_agency_mbs_metrics,
    bench_agency_mbs_oas_scaling,
    bench_fi_trs_pv,
    bench_dollar_roll_pv,
);
criterion_main!(benches);
