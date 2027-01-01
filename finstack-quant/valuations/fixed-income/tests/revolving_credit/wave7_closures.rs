//! Wave 7 ADR 0039 independent-reference qualification tests for Records 10, 11, and 12.
//!
//! Every numerical target below is an offline 50-digit Python Decimal constant
//! prepared independently of the production code.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication, RateSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::metrics::returns::YieldBasis;
use finstack_quant_valuations_fixed_income::loan_terms::{
    FeeStep, LcEvent, LetterOfCreditSpec, MarginStep, UpfrontFee,
};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepayEvent, DrawRepaySpec, McConfig, RevolvingCredit,
    RevolvingCreditFees, StochasticUtilizationSpec, UtilizationProcess,
    cashflow_engine::{CashflowEngine, ThreeFactorPathData},
    weighted_average_cost_over_horizon,
};
use rust_decimal::Decimal;
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD")
}

fn flat_disc(base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, (-rate).exp()), (5.0, (-5.0 * rate).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve")
}

/// Record 10 §1 & Record 12 §2: 90-day ACT/360 fixed 12% facility with opening
/// balance 100, historical draw +100 on day 20 (balance 200 for days 20..90),
/// valued on day 30 (`as_of = 2025-01-31`, `settlement_days = 0`).
/// Offline references:
/// - Full period interest = 100 * 0.12 * 20/360 + 200 * 0.12 * 70/360 = 16/3
/// - Day-30 accrued = 100 * 0.12 * 20/360 + 200 * 0.12 * 10/360 = 4/3
/// - Schedule Opening balance at `as_of` = 200.0
#[test]
fn rec10_s1_historical_replay_open_period_interest_and_accrued() {
    let issue = date!(2025 - 01 - 01);
    let draw_date = date!(2025 - 01 - 21); // day 20
    let as_of = date!(2025 - 01 - 31); // day 30
    let maturity = date!(2025 - 04 - 01); // day 90

    let facility = RevolvingCredit::builder()
        .id("RC-REC10-S1".into())
        .commitment(usd(300.0))
        .drawn(usd(100.0))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(12, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: draw_date,
            amount: usd(100.0),
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .settlement_days(0)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("facility");

    let market = MarketContext::new()
        .insert(flat_disc(as_of, 0.04))
        .expect("insert disc");

    let schedule = facility
        .raw_cashflow_schedule(&market, as_of)
        .expect("schedule");
    assert_eq!(
        schedule.get_opening().expect("opening").balance,
        usd(200.0),
        "opening balance at as_of must replay the day-20 historical draw"
    );
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Fixed)
        .expect("fixed coupon")
        .get_amount()
        .amount();
    assert!(
        (coupon - 5.333_333_333_333_333).abs() < 1e-12,
        "full period interest expected 16/3, got {coupon}"
    );

    let priced = facility
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued],
            PricingOptions::default(),
        )
        .expect("accrued metric");
    let accrued = priced.get_measures()[&MetricId::Accrued];
    assert!(
        (accrued - 1.333_333_333_333_333_3).abs() < 1e-12,
        "day-30 accrued expected 4/3, got {accrued}"
    );
}

/// Record 10 §5: two 1-day ACT/360 overnight blocks at 3.6% and 7.2% with
/// funded balance 100 on day 1 and 200 on day 2 compound on the single full
/// parent growth chain to exact interest `0.050004` (NOT naive `0.05`) in BOTH
/// the deterministic and stochastic engines.
#[test]
fn rec10_s5_overnight_parent_compounding_matches_deterministic_and_stochastic() {
    let d0 = date!(2025 - 01 - 06); // Monday
    let d1 = date!(2025 - 01 - 07); // Tuesday
    let d2 = date!(2025 - 01 - 08); // Wednesday

    let float_spec = FloatingRateSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: Some("USD-SOFR-OIS".into()),
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        reset_lag_days: 0,
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    };

    // Published overnight fixings (3.6% on d0, 7.2% on d1) with payment on d2+1bd,
    // plus matching 2-day forward curve for live projection parity.
    let fixings = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        vec![(d0, 0.036), (d1, 0.072)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let fwd = ForwardCurve::from_dates(
        "USD-SOFR-OIS",
        d0,
        &[
            (d0, 1.0),
            (d1, 0.999_900_009_999_000_1),
            (d2, 0.999_700_069_985_003),
        ],
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        None,
    )
    .expect("fwd");

    let market = MarketContext::new()
        .insert(flat_disc(d0, 0.04))
        .expect("disc")
        .insert(fwd)
        .expect("fwd")
        .insert_series(fixings);

    let det = RevolvingCredit::builder()
        .id("RC-REC10-S5-DET".into())
        .commitment(usd(200.0))
        .drawn(usd(100.0))
        .issue_date(d0)
        .maturity(d2)
        .rate(RateSpec::Floating(float_spec.clone()))
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: d1,
            amount: usd(100.0),
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .payment_lag_days(2)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("det facility");

    // Observed-fixing valuation on d2 (payment on d2+2bd): exact 0.050004 to 1e-12.
    let det_fixed_interest = det
        .raw_cashflow_schedule(&market, d2)
        .expect("det fixed schedule")
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("det fixed coupon")
        .get_amount()
        .amount();
    assert!(
        (det_fixed_interest - 0.050_004).abs() < 1e-12,
        "deterministic observed overnight interest expected 0.050004, got {det_fixed_interest}"
    );

    // Live forward-curve valuation on d0: deterministic and stochastic must agree
    // to 1e-12 and match 0.050004 to 1e-12.
    let det_live_interest = det
        .raw_cashflow_schedule(&market, d0)
        .expect("det live schedule")
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("det live coupon")
        .get_amount()
        .amount();
    assert!(
        (det_live_interest - 0.050_004).abs() < 1e-12,
        "deterministic live overnight interest expected 0.050004, got {det_live_interest}"
    );

    let stoch = RevolvingCredit::builder()
        .id("RC-REC10-S5-STOCH".into())
        .commitment(usd(200.0))
        .drawn(usd(100.0))
        .issue_date(d0)
        .maturity(d2)
        .rate(RateSpec::Floating(float_spec))
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 1.0,
                    sigma: 0.0,
                    spread_sensitivity: 0.0,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default()
                .with_mc_paths(2)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .payment_lag_days(1)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("stoch facility");

    let path = ThreeFactorPathData {
        utilization_path: vec![0.5, 1.0, 1.0],
        short_rate_path: vec![0.04; 3],
        credit_spread_path: vec![0.0; 3],
        time_points: vec![0.0, 1.0 / 365.0, 2.0 / 365.0],
        payment_dates: vec![d0, d1, d2],
        bank_discounts: None,
    };
    let stoch_sched = CashflowEngine::new(&stoch, Some(&market), d0, None)
        .expect("stoch engine")
        .generate_stochastic_path(path)
        .expect("stoch path")
        .schedule;
    let stoch_interest = stoch_sched
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("stoch coupon")
        .get_amount()
        .amount();
    assert!(
        (stoch_interest - det_live_interest).abs() < 1e-12,
        "stochastic ({stoch_interest}) must match deterministic ({det_live_interest}) overnight interest"
    );
    assert!(
        (stoch_interest - 0.050_004).abs() < 1e-12,
        "stochastic overnight interest expected 0.050004, got {stoch_interest}"
    );
}

/// Record 10 §6: negative fees and negative LC balances/fees fail closed
/// instead of being silently clamped to zero.
#[test]
fn rec10_s6_negative_fees_and_lc_fail_closed() {
    assert!(RevolvingCreditFees::flat(-1.0, 0.0, 0.0).is_err());
    assert!(RevolvingCreditFees::flat(0.0, -0.5, 0.0).is_err());
    assert!(RevolvingCreditFees::flat(0.0, 0.0, -0.25).is_err());

    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);

    // Negative fee step driving commitment fee below zero is rejected.
    let mut bad_fees = RevolvingCreditFees::flat(25.0, 0.0, 0.0).expect("fees");
    bad_fees.steps.push(FeeStep {
        date: date!(2025 - 06 - 01),
        commitment_delta_bp: -50.0,
        usage_delta_bp: 0.0,
        facility_delta_bp: 0.0,
    });
    let res = RevolvingCredit::builder()
        .id("RC-NEG-FEE-STEP".into())
        .commitment(usd(1_000_000.0))
        .drawn(usd(500_000.0))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(bad_fees)
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build();
    assert!(res.is_err(), "negative effective fee step must be rejected");

    // Negative margin step driving floating LC fee below zero is rejected.
    let float_spec = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some("USD-SOFR-3M".into()),
        spread_bp: Decimal::from(50),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    };
    let lc_neg_fee = RevolvingCredit::builder()
        .id("RC-NEG-LC-FEE".into())
        .commitment(usd(1_000_000.0))
        .drawn(usd(200_000.0))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Floating(float_spec))
        .margin_steps(vec![MarginStep {
            date: date!(2025 - 06 - 01),
            delta_bp: Decimal::from(-100),
        }])
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .lc(LetterOfCreditSpec {
            sublimit: usd(300_000.0),
            outstanding: usd(100_000.0),
            events: vec![],
            fee_bp: None,
            fronting_fee_bp: 0.0,
            leq: 0.0,
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build();
    assert!(
        lc_neg_fee.is_err(),
        "negative effective LC fee from margin step must be rejected"
    );

    // LC release exceeding outstanding LC fails closed (no silent clamp to 0).
    let lc_over_release = RevolvingCredit::builder()
        .id("RC-NEG-LC-BAL".into())
        .commitment(usd(1_000_000.0))
        .drawn(usd(200_000.0))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .lc(LetterOfCreditSpec {
            sublimit: usd(300_000.0),
            outstanding: usd(100_000.0),
            events: vec![LcEvent {
                date: date!(2025 - 06 - 01),
                amount: usd(150_000.0),
                is_issue: false,
            }],
            fee_bp: Some(100.0),
            fronting_fee_bp: 0.0,
            leq: 0.0,
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build();
    assert!(
        lc_over_release.is_err(),
        "LC release below zero must be rejected"
    );
}

/// Record 10 §8:
/// 1. Intra-coupon draw 60 on day 10 + repayment 60 on day 20 at 10% continuous
///    ACT/365F discount emits both dated cashflows and yields exact PV `-0.16370945017573033`.
/// 2. Held balance 80 over 30-day ACT/360 at 10% accrues exact `2/3` even if
///    an LC event steps up at the right endpoint (day 30).
#[test]
fn rec10_s8_intra_coupon_roundtrip_pv_and_held_balance_under_endpoint_lc() {
    let d0 = date!(2025 - 01 - 01);
    let d10 = date!(2025 - 01 - 11);
    let d20 = date!(2025 - 01 - 21);
    let d30 = date!(2025 - 01 - 31);

    let facility = RevolvingCredit::builder()
        .id("RC-REC10-S8-RT".into())
        .commitment(usd(100.0))
        .drawn(usd(0.0))
        .issue_date(d0)
        .maturity(d30)
        .rate(RateSpec::Fixed {
            rate: Decimal::ZERO,
        })
        .day_count(DayCount::Act365F)
        .yield_basis(YieldBasis::Act365F)
        .frequency(Tenor::monthly())
        .quote_compounding(Compounding::MONTHLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![
            DrawRepayEvent {
                date: d10,
                amount: usd(60.0),
                is_draw: true,
            },
            DrawRepayEvent {
                date: d20,
                amount: usd(60.0),
                is_draw: false,
            },
        ]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("roundtrip facility");

    let market = MarketContext::new()
        .insert(flat_disc(d0, 0.10))
        .expect("disc");
    let sched = facility.raw_cashflow_schedule(&market, d0).expect("sched");
    let principal: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    assert_eq!(principal, vec![(d10, -60.0), (d20, 60.0)]);

    let pv = facility.value(&market, d0).expect("pv").amount();
    assert!(
        (pv - (-0.163_709_450_175_730_33)).abs() < 1e-12,
        "expected -0.16370945017573033, got {pv}"
    );

    // Held balance 80 over 30-day ACT/360 at 10% accrues 2/3 even with LC step on day 30.
    let held_lc = RevolvingCredit::builder()
        .id("RC-REC10-S8-LC".into())
        .commitment(usd(100.0))
        .drawn(usd(80.0))
        .issue_date(d0)
        .maturity(d30)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(10, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::monthly())
        .quote_compounding(Compounding::MONTHLY)
        .fees(RevolvingCreditFees::default())
        .lc(LetterOfCreditSpec {
            sublimit: usd(20.0),
            outstanding: usd(0.0),
            events: vec![LcEvent {
                date: d30,
                amount: usd(20.0),
                is_issue: true,
            }],
            fee_bp: Some(0.0),
            fronting_fee_bp: 0.0,
            leq: 0.0,
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("held LC facility");
    let cpn = held_lc
        .raw_cashflow_schedule(&market, d0)
        .expect("sched")
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Fixed)
        .expect("coupon")
        .get_amount()
        .amount();
    assert!(
        (cpn - 0.666_666_666_666_666_6).abs() < 1e-12,
        "expected 2/3, got {cpn}"
    );
}

/// Record 11 §§3, 6:
/// - Nonzero `spread_sensitivity` with `mc_config: None` fails closed.
/// - `MarketAnchored` rejects `tenor_years > remaining`.
/// - `MarketAnchored` rejects unattainable negative `theta` (steeply inverted hazard curve).
#[test]
fn rec11_s3_s6_spread_sensitivity_and_market_anchored_attainability_guards() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2027 - 01 - 01);

    // Nonzero spread_sensitivity with mc_config: None must fail closed.
    let bad_sens = RevolvingCredit::builder()
        .id("RC-BAD-SENS".into())
        .commitment(usd(1_000_000.0))
        .drawn(usd(500_000.0))
        .issue_date(start)
        .maturity(end)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
            StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 0.5,
                    sigma: 0.1,
                    spread_sensitivity: 0.5,
                },
                mc_config: None,
            },
        )))
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default()
                .with_mc_paths(8)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        )
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build();
    assert!(
        bad_sens.is_err(),
        "nonzero spread_sensitivity without mc_config must fail"
    );

    // MarketAnchored with tenor_years > remaining fails closed.
    let make_anchored = |id: &str, tenor_years: Option<f64>, kappa: f64| {
        RevolvingCredit::builder()
            .id(id.into())
            .commitment(usd(1_000_000.0))
            .drawn(usd(500_000.0))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed {
                rate: Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Stochastic(Box::new(
                StochasticUtilizationSpec {
                    utilization_process: UtilizationProcess::MeanReverting {
                        theta: 0.5,
                        kappa: 0.5,
                        sigma: 0.0,
                        spread_sensitivity: 0.0,
                    },
                    mc_config: Some(McConfig {
                        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                            credit_curve_id: "HZ-TEST".into(),
                            kappa,
                            implied_vol: 0.2,
                            tenor_years,
                        },
                        interest_rate_process: None,
                        correlation_matrix: None,
                        util_credit_corr: None,
                    }),
                },
            )))
            .instrument_pricing_overrides(
                InstrumentPricingOverrides::default()
                    .with_mc_paths(8)
                    .with_mc_antithetic(false)
                    .with_mc_seed_scenario("base"),
            )
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("HZ-TEST".into())
            .recovery_rate(0.4)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .build()
            .expect("facility")
    };

    let flat_hz = HazardCurve::builder("HZ-TEST")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.04), (5.0, 0.04)])
        .build()
        .expect("hz");
    let m_flat = MarketContext::new()
        .insert(flat_disc(start, 0.03))
        .expect("disc")
        .insert(flat_hz)
        .expect("hz");
    let err_tenor = make_anchored("RC-TENOR", Some(5.0), 0.5)
        .value(&m_flat, start)
        .expect_err("tenor_years > remaining must fail")
        .to_string();
    assert!(
        err_tenor.contains("tenor_years"),
        "expected tenor_years rejection, got {err_tenor}"
    );

    // Steeply inverted hazard curve (s_0 ≈ 10%, 1y average s_bar ≈ 2%) with kappa = 0.1
    // requires negative theta, which must be rejected instead of clamped to 0.
    let inverted_hz = HazardCurve::builder("HZ-TEST")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(0.05, 0.166_666_666_666_666_66), (1.0, 0.02), (5.0, 0.01)])
        .build()
        .expect("inverted hz");
    let m_inv = MarketContext::new()
        .insert(flat_disc(start, 0.03))
        .expect("disc")
        .insert(inverted_hz)
        .expect("hz");
    let err_theta = make_anchored("RC-INV", Some(1.0), 0.1)
        .value(&m_inv, start)
        .expect_err("unattainable negative CIR theta must fail")
        .to_string();
    assert!(
        err_theta.contains("theta") || err_theta.contains("attainable"),
        "expected attainability rejection, got {err_theta}"
    );
}

/// Record 11 §8: forward-start facility with 10-business-day post-maturity
/// payment lag (`2027-01-01` -> `2027-01-15`) receives exact open-window
/// recovery on both active `[issue, maturity)` and pending `[maturity, pay)`
/// matching 50-digit Python Decimal `-3.3606306259126887`.
#[test]
fn rec11_s8_forward_start_post_maturity_pending_recovery_matches_exact_decimal() {
    let as_of = date!(2025 - 01 - 01);
    let issue = date!(2026 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let facility = RevolvingCredit::builder()
        .id("RC-REC11-S8".into())
        .commitment(usd(100.0))
        .drawn(usd(40.0))
        .issue_date(issue)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: Decimal::ZERO,
        })
        .day_count(DayCount::Act365F)
        .yield_basis(YieldBasis::Act365F)
        .frequency(Tenor::annual())
        .quote_compounding(Compounding::ANNUAL)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("HZ-FLAT".into())
        .recovery_rate(0.40)
        .payment_lag_days(10)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("facility");

    let hz = HazardCurve::builder("HZ-FLAT")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.10), (5.0, 0.10)])
        .build()
        .expect("hz");
    let market = MarketContext::new()
        .insert(flat_disc(as_of, 0.04))
        .expect("disc")
        .insert(hz)
        .expect("hz");

    let pv = facility.value(&market, as_of).expect("pv").amount();
    assert!(
        (pv - (-3.360_630_625_912_689)).abs() < 1e-12,
        "expected -3.360630625912689, got {pv}"
    );
}

/// Record 12 §4 & Record 10 §7:
/// - Two 73-day ACT/365F periods (`C=1000, L=100, D=400 -> 600`, 8% coupon,
///   1% unused, 0.5% usage, 0.25% facility, 1.75% LC, plus a nonrecurring $50
///   upfront fee): `all_in_rate = 0.1015` (unchanged by the nonrecurring upfront
///   fee) and `weighted_average_cost_over_horizon = 0.04325`.
/// - Stochastic `all_in_rate` fails closed.
/// - Seasoned `OidEir` (`as_of > issue_date`) and stochastic `OidEir` fail closed.
/// - `Recovery01` on a knot-built (non-quote-replayable) hazard curve fails closed.
#[test]
fn rec12_s4_s9_all_in_rate_wac_oid_eir_and_recovery01_guards() {
    let start = date!(2025 - 01 - 01);
    let draw_date = date!(2025 - 03 - 15); // +73 days
    let maturity = date!(2025 - 05 - 27); // +146 days

    let mut fees = RevolvingCreditFees::flat(100.0, 50.0, 25.0).expect("fees");
    fees.upfront_fee = Some(UpfrontFee::Amount(usd(50.0)));

    let facility = RevolvingCredit::builder()
        .id("RC-REC12-S4".into())
        .commitment(usd(1_000.0))
        .drawn(usd(400.0))
        .issue_date(start)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: Decimal::new(8, 2),
        })
        .day_count(DayCount::Act365F)
        .yield_basis(YieldBasis::Act365F)
        .frequency(Tenor::quarterly())
        .quote_compounding(Compounding::QUARTERLY)
        .fees(fees)
        .lc(LetterOfCreditSpec {
            sublimit: usd(200.0),
            outstanding: usd(100.0),
            events: vec![],
            fee_bp: Some(175.0),
            fronting_fee_bp: 0.0,
            leq: 0.0,
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
            date: draw_date,
            amount: usd(200.0),
            is_draw: true,
        }]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("HZ-KNOT".into())
        .recovery_rate(0.4)
        .attributes(Attributes::new().with_meta("reporting_horizon_date", maturity.to_string()))
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .build()
        .expect("facility");

    let hz = HazardCurve::builder("HZ-KNOT")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.03), (5.0, 0.03)])
        .build()
        .expect("hz");
    let market = MarketContext::new()
        .insert(flat_disc(start, 0.04))
        .expect("disc")
        .insert(hz)
        .expect("hz");

    let priced = facility
        .price_with_metrics(
            &market,
            start,
            &[
                MetricId::AllInRate,
                MetricId::custom("weighted_average_cost"),
            ],
            PricingOptions::default(),
        )
        .expect("metrics");
    let all_in = priced.get_measures()[&MetricId::AllInRate];
    let wac = priced.get_measures()[&MetricId::custom("weighted_average_cost")];
    let wac_fn = weighted_average_cost_over_horizon(&facility, &market, start, maturity)
        .expect("wac over horizon");
    assert!(
        (all_in - 0.1015).abs() < 1e-12,
        "expected exact all_in_rate 0.1015 (excluding $50 upfront fee), got {all_in}"
    );
    assert!(
        (wac - 0.043_25).abs() < 1e-12,
        "expected exact wac 0.04325, got {wac}"
    );
    assert!((wac_fn - 0.043_25).abs() < 1e-12);

    // Seasoned OidEir (as_of > issue_date) fails closed.
    assert!(
        facility
            .price_with_metrics(
                &market,
                date!(2025 - 02 - 01),
                &[MetricId::custom("oid_eir_rate")],
                PricingOptions::default(),
            )
            .is_err(),
        "seasoned OidEir must fail closed"
    );

    // Recovery01 on knot-built (non-quote-replayable) credit curve fails closed (Rec 12 §9).
    let rec01_err = facility
        .price_with_metrics(
            &market,
            start,
            &[MetricId::Recovery01],
            PricingOptions::default(),
        )
        .expect_err("knot-built hazard curve must reject Recovery01")
        .to_string();
    assert!(
        rec01_err.contains("calibration recipe") || rec01_err.contains("Recovery01"),
        "unexpected Recovery01 error: {rec01_err}"
    );

    // Stochastic AllInRate and OidEir fail closed.
    let mut stoch = facility;
    stoch.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.4,
            kappa: 0.5,
            sigma: 0.1,
            spread_sensitivity: 0.0,
        },
        mc_config: None,
    }));
    stoch.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_mc_paths(8)
        .with_mc_antithetic(false)
        .with_mc_seed_scenario("base");
    assert!(
        stoch
            .price_with_metrics(
                &market,
                start,
                &[MetricId::AllInRate],
                PricingOptions::default(),
            )
            .is_err(),
        "stochastic AllInRate must fail closed"
    );
    assert!(
        stoch
            .price_with_metrics(
                &market,
                start,
                &[MetricId::custom("oid_eir_rate")],
                PricingOptions::default(),
            )
            .is_err(),
        "stochastic OidEir must fail closed"
    );
}
