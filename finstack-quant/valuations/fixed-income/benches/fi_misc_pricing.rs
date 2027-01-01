//! Fixed income misc pricing benchmarks.
//!
//! Covers:
//! - [`TermLoan`]: fixed/floating coupon schedule with amortization.
//! - [`RevolvingCredit`]: deterministic draw/repay schedule, floating coupon.
//! - [`AgencyMbsPassthrough`] / [`AgencyTba`]: prepayment-adjusted cashflows.
//! - [`FiIndexTotalReturnSwap`]: carry-based TRS with yield/duration market data.
//! - [`DollarRoll`]: front/back month settlement NPV and implied financing rate.
//!
//! Agency CMO waterfall benchmarks live in `finstack-quant-valuations-structured-credit`'s
//! `cmo_pricing` target.

#![allow(clippy::unwrap_used)]

#[path = "../../benches/support/record.rs"]
mod record;
#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, PrepaymentModelSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{MarketScalar, ScalarTimeSeries};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, TrsScheduleSpec};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::dollar_roll::DollarRoll;
use finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations_fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, PaymentDayRule, PoolType,
    PrepaymentResponseSpec,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::tba::{AgencyTba, GenericPoolAssumptions, TbaTerm};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use serde_json::json;
use std::hint::black_box;
use time::Month;

use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

fn check_money(value: &Money, currency: Currency) {
    assert_eq!(value.currency(), currency);
    assert!(value.amount().is_finite());
}

fn check_valuation(result: &ValuationResult, currency: Currency, metrics: &[MetricId]) {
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

/// Build the capture payload only inside the lazy `record::capture` closure.
fn mbs_fixture_record(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
    metrics: &[MetricId],
) -> serde_json::Value {
    // Only the holder schedule is public. The OAS simulation owns the
    // quote-basis payment clock, numerical settings and internal path grid.
    let schedule = mbs
        .cashflow_schedule(market, as_of)
        .expect("MBS holder schedule");
    json!({
        "instrument": mbs,
        "market": market,
        "as_of": as_of.to_string(),
        "model": mbs.default_model(),
        "requested_metrics": metrics,
        "holder_schedule": schedule,
    })
}

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn term_loan(maturity: Date) -> TermLoan {
    let base = as_of();
    TermLoan::builder()
        .id("TL-BENCH".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(base)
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
        .unwrap()
}

fn revolving_credit_floating(maturity: Date) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-BENCH".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of())
        .maturity(maturity)
        .rate(RateSpec::Floating(
            finstack_quant_cashflows::builder::FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some("USD-SOFR-3M".into()),
                spread_bp: Decimal::try_from(100.0).unwrap(),
                gearing: Decimal::try_from(1.0).unwrap(),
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
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 0.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.40)
        .build()
        .unwrap()
}

fn revolving_credit_market(as_of: Date) -> MarketContext {
    let disc =
        discount_forward_curve_support::flat_discount("USD-OIS", as_of, 0.05, DayCount::Act365F);
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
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
            .unwrap();
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(
            Date::from_calendar_date(2024, Month::December, 30).unwrap(),
            0.04,
        )],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("revolver reset fixing");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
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
                let as_of = as_of();
                let market = MarketContext::new()
                    .insert(discount_forward_curve_support::flat_discount(
                        "USD-OIS",
                        as_of,
                        0.05,
                        DayCount::Act365F,
                    ))
                    .expect("insert market curve");
                let maturity = Date::from_calendar_date(2025 + years, Month::January, 1).unwrap();
                let instrument = term_loan(maturity);
                support::bench(
                    b,
                    || {
                        instrument
                            .value(black_box(&market), black_box(as_of))
                            .expect("term_loan_pv")
                    },
                    |value| check_money(value, Currency::USD),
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
                let as_of = as_of();
                let market = revolving_credit_market(as_of);
                let maturity = Date::from_calendar_date(2025 + years, Month::January, 1).unwrap();
                let instrument = revolving_credit_floating(maturity);
                support::bench(
                    b,
                    || {
                        instrument
                            .value(black_box(&market), black_box(as_of))
                            .expect("revolving_credit_pv")
                    },
                    |value| {
                        check_money(value, Currency::USD);
                        let mut missing_fixing = market.clone();
                        missing_fixing.retain_series_mut(|_, _| false);
                        assert!(
                            instrument.value(&missing_fixing, as_of).is_err(),
                            "historical reset fixing must remain required"
                        );
                    },
                );
            },
        );
    }
    group.finish();
}

/// Floating 5Y term loan: the discount-margin solve reprices its flows at
/// every Brent iteration.
fn bench_term_loan_discount_margin(c: &mut Criterion) {
    let mut group = c.benchmark_group("term_loan_discount_margin");

    group.bench_function("5Y_quarterly", |b| {
        // PricingOptions is imported at module scope.

        let as_of = as_of();
        let market = revolving_credit_market(as_of);
        let mut loan = term_loan(Date::from_calendar_date(2030, Month::January, 1).unwrap());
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
                    black_box(as_of),
                    &[MetricId::DiscountMargin],
                    PricingOptions::default(),
                )
                .expect("term_loan_discount_margin")
            },
            |result| check_valuation(result, Currency::USD, &[MetricId::DiscountMargin]),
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

        let as_of = as_of();
        let disc = discount_forward_curve_support::flat_discount(
            "USD-OIS",
            as_of,
            0.05,
            DayCount::Act365F,
        );
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");
        let mut loan = term_loan(Date::from_calendar_date(2030, Month::January, 1).unwrap());
        loan.call_schedule = Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        });
        loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
        loan.instrument_pricing_overrides
            .model_config
            .substeps_per_day = Some(1);

        support::bench(
            b,
            || {
                loan.value(black_box(&market), black_box(as_of))
                    .expect("term_loan_tree")
            },
            |value| check_money(value, Currency::USD),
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

        let as_of = as_of();
        let market = revolving_credit_market(as_of);
        let mut facility =
            revolving_credit_floating(Date::from_calendar_date(2028, Month::January, 1).unwrap());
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
            .with_mc_antithetic(true)
            .with_mc_seed_scenario("base");

        support::bench(
            b,
            || {
                facility
                    .value(black_box(&market), black_box(as_of))
                    .expect("revolving_credit_mc")
            },
            |value| check_money(value, Currency::USD),
        );
    });
    group.finish();
}

fn bench_agency_mbs_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("agency_mbs_pv");
    group.bench_function("passthrough_example", |b| {
        let as_of = as_of();
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount(
                "USD-OIS",
                as_of,
                0.05,
                DayCount::Act365F,
            ))
            .expect("insert market curve");
        let mbs = AgencyMbsPassthrough::example().unwrap();
        support::bench(
            b,
            || {
                mbs.value(black_box(&market), black_box(as_of))
                    .expect("MBS PV")
            },
            |value| {
                check_money(value, Currency::USD);
                record::capture("agency_mbs_pv/passthrough_example", || {
                    json!({
                        "fixture": mbs_fixture_record(&mbs, &market, as_of, &[]),
                        "output": { "value": value, "measures": {} },
                    })
                });
            },
        );
    });
    group.bench_function("tba_example", |b| {
        let as_of = as_of();
        let market = MarketContext::new()
            .insert(discount_forward_curve_support::flat_discount(
                "USD-OIS",
                as_of,
                0.05,
                DayCount::Act365F,
            ))
            .expect("insert market curve");
        let tba = AgencyTba::example().unwrap();
        support::bench(
            b,
            || {
                tba.value(black_box(&market), black_box(as_of))
                    .expect("TBA PV")
            },
            |value| check_money(value, Currency::USD),
        );
    });
    group.finish();
}

/// MBS risk metrics: 512-path MC-OAS solve plus effective duration/convexity.
fn bench_agency_mbs_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("agency_mbs_metrics");
    for (label, metrics) in [
        ("oas", vec![MetricId::Oas]),
        (
            "duration_convexity",
            vec![MetricId::DurationMod, MetricId::Convexity],
        ),
    ] {
        group.bench_function(label, |b| {
            let as_of = as_of();
            let market = MarketContext::new()
                .insert(discount_forward_curve_support::flat_discount(
                    "USD-OIS",
                    as_of,
                    0.05,
                    DayCount::Act365F,
                ))
                .expect("insert market curve");
            let mut mbs = AgencyMbsPassthrough::example().unwrap();
            mbs.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(95.0);
            let model = &mut mbs.instrument_pricing_overrides.model_config;
            model.hw1f_mean_reversion = Some(0.05);
            model.hw1f_sigma = Some(0.01);
            model.mc_paths = Some(512);
            model.mc_antithetic = Some(true);
            model.mc_seed_scenario = Some("base".into());
            support::bench(
                b,
                || {
                    mbs.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        &metrics,
                        PricingOptions::default(),
                    )
                    .expect("MBS metrics")
                },
                |result| {
                    check_valuation(result, Currency::USD, &metrics);
                    if metrics.contains(&MetricId::Oas) {
                        assert!((-0.10..=0.20).contains(&result.get_measures()["oas"]));
                    }
                    let case = format!("agency_mbs_metrics/{label}");
                    record::capture(&case, || {
                        json!({
                            "fixture": mbs_fixture_record(&mbs, &market, as_of, &metrics),
                            "output": { "value": result.value, "measures": result.get_measures() },
                        })
                    });
                },
            );
        });
    }
    group.finish();
}

/// Frozen B4 OAS sweeps: five axis points and four payment/seasoning controls.
fn bench_agency_mbs_oas_scaling(c: &mut Criterion) {
    use time::macros::date;

    let mut group = c.benchmark_group("agency_mbs_oas_scaling");
    // Label, physical paths, remaining WAM, agency, custom stated delay,
    // Act/360 seasoning-pair fixture, and seasoned-versus-fresh member.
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
            let payment_rule = if stated_delay_days == Some(15) {
                MbsPaymentRule::new(
                    1,
                    PaymentDayRule::ExactDay(15),
                    BusinessDayConvention::Following,
                    "usny",
                )
                .expect("15th payment rule")
            } else {
                MbsPaymentRule::for_agency(agency, "usny").expect("agency payment rule")
            };
            let mut mbs = AgencyMbsPassthrough::builder()
                .id(InstrumentId::new("MBS-OAS-B4"))
                .pool_id("MBS-OAS-B4-POOL".into())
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
                .payment_rule(payment_rule)
                .last_paid_accrual_end_opt(None)
                .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
                .prepayment_response_opt(Some(
                    PrepaymentResponseSpec::responsive(std::f64::consts::LN_2 / 0.01, 120, None)
                        .expect("valid response"),
                ))
                .discount_curve_id(CurveId::new("USD-OIS"))
                .day_count(if act360 {
                    DayCount::Act360
                } else {
                    DayCount::Thirty360
                })
                .build()
                .expect("B4 MBS fixture");
            mbs.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(95.0);
            let model = &mut mbs.instrument_pricing_overrides.model_config;
            model.mc_paths = Some(paths);
            model.mc_antithetic = Some(true);
            model.hw1f_mean_reversion = Some(0.05);
            model.hw1f_sigma = Some(0.01);
            model.mc_seed_scenario = Some("base".into());
            let discount = DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .knots([(0.0, 1.0), (40.0, 0.135_335_283_236_612_7)])
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("B4 flat discount curve");
            let market = MarketContext::new()
                .insert(discount)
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
                    .expect("B4 MBS OAS")
                },
                |result| {
                    check_valuation(result, Currency::USD, &metrics);
                    assert!((-0.10..=0.20).contains(&result.get_measures()["oas"]));
                    assert_eq!(mbs.wam_months, months);
                    let model = &mbs.instrument_pricing_overrides.model_config;
                    assert_eq!(model.mc_paths, Some(paths));
                    assert_eq!(model.hw1f_mean_reversion, Some(0.05));
                    assert_eq!(model.hw1f_sigma, Some(0.01));
                    assert_eq!(model.mc_seed_scenario.as_deref(), Some("base"));
                    if seasoned {
                        assert!(mbs.seasoning_months(as_of) >= 59);
                    } else {
                        assert_eq!(mbs.seasoning_months(as_of), 0);
                    }
                    let first_payment = mbs
                        .payment_date_for_accrual_period(accrual_start)
                        .expect("first quote-basis payment");
                    assert!(first_payment > as_of);
                    if stated_delay_days == Some(15) {
                        assert_eq!(first_payment, date!(2025 - 02 - 18));
                    }
                    if agency == AgencyProgram::GnmaI {
                        // The 15th falls on Saturday, followed by Presidents' Day.
                        assert_eq!(first_payment, date!(2025 - 02 - 18));
                    }
                    let case = format!("agency_mbs_oas_scaling/{label}");
                    record::capture(&case, || {
                        json!({
                            "fixture": mbs_fixture_record(&mbs, &market, as_of, &metrics),
                            "output": { "value": result.value, "measures": result.get_measures() },
                        })
                    });
                },
            );
        });
    }
    group.finish();
}

// FI Index TRS

/// Market context for FI TRS: discount, forward, and scalar yield/duration data.
fn fi_trs_market(as_of: Date) -> MarketContext {
    let disc =
        discount_forward_curve_support::flat_discount("USD-OIS", as_of, 0.05, DayCount::Act365F);
    let fwd =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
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
            .unwrap();
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        // The first deposit starts on 1 January and fixes two business days before.
        vec![(time::macros::date!(2024 - 12 - 30), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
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
            let as_of = as_of();
            let market = fi_trs_market(as_of);
            let maturity =
                Date::from_calendar_date(as_of.year() + years, as_of.month(), 1).unwrap();
            let mut trs = FiIndexTotalReturnSwap::example().unwrap();
            trs.schedule = TrsScheduleSpec::from_params(
                as_of,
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
                    trs.value(black_box(&market), black_box(as_of))
                        .expect("FI TRS PV")
                },
                |value| check_money(value, Currency::USD),
            );
        });
    }
    group.finish();
}

// Dollar Roll

/// Dollar roll NPV and implied-financing computation.
///
/// Benchmarks the two-leg settlement NPV (front vs. back month price
/// difference discounted to as_of) plus the implied repo rate calculation.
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
                let as_of = as_of();
                let market = MarketContext::new()
                    .insert(discount_forward_curve_support::flat_discount(
                        "USD-OIS",
                        as_of,
                        0.05,
                        DayCount::Act365F,
                    ))
                    .expect("insert market curve");
                let front_price = 98.50_f64;
                let back_price = front_price - drop_bp;
                let rule = MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").unwrap();
                let resp =
                    PrepaymentResponseSpec::responsive(std::f64::consts::LN_2 / 0.01, 120, None)
                        .unwrap();
                let front_generic = GenericPoolAssumptions {
                    pool_factor: 1.0,
                    wac: 0.045,
                    servicing_fee_bp: Some(25.0),
                    guarantee_fee_bp: Some(25.0),
                    wam_months: 360,
                    issue_date: Date::from_calendar_date(2025, Month::March, 1).unwrap(),
                    issue_loan_age_months: 0,
                    maturity: Date::from_calendar_date(2055, Month::March, 1).unwrap(),
                    payment_rule: rule.clone(),
                    prepayment_spec: PrepaymentModelSpec::psa(1.0).unwrap(),
                    prepayment_response: Some(resp.clone()),
                };
                let back_generic = GenericPoolAssumptions {
                    pool_factor: 1.0,
                    wac: 0.045,
                    servicing_fee_bp: Some(25.0),
                    guarantee_fee_bp: Some(25.0),
                    wam_months: 360,
                    issue_date: Date::from_calendar_date(2025, Month::April, 1).unwrap(),
                    issue_loan_age_months: 0,
                    maturity: Date::from_calendar_date(2055, Month::April, 1).unwrap(),
                    payment_rule: rule,
                    prepayment_spec: PrepaymentModelSpec::psa(1.0).unwrap(),
                    prepayment_response: Some(resp),
                };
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
                    .front_generic_assumptions(front_generic)
                    .back_generic_assumptions(back_generic)
                    .discount_curve_id(CurveId::new("USD-OIS"))
                    .build()
                    .unwrap();

                support::bench(
                    b,
                    || {
                        roll.value(black_box(&market), black_box(as_of))
                            .expect("dollar roll PV")
                    },
                    |value| check_money(value, Currency::USD),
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
