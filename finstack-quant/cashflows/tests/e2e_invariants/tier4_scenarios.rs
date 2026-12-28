//! Tier 4 realistic end-to-end application workload scenarios (6 scenarios).

use finstack_quant_cashflows::accrual::{
    AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
};
use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, calendar_year_ladder_table, cash_total, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, DefaultModelSpec,
    FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, LevelPaymentResetPolicy, Notional, OvernightIndexConstraintApplication,
    PrepaymentModelSpec, RateSpec, RecoveryModelSpec, RollRule, ScheduleParams, StepUpCouponSpec,
    merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::materialize_fixings;
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_cashflows::{
    CashflowProvider, ScheduleBuildOpts, schedule_from_classified_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, Period, PeriodId, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::support::{
    TestScheduleSource, assert_sculpt_table_matches_periods, d, money_dec, usd, usd_dec, usd_i,
};

#[test]
fn tier4_scenario1_30y_monthly_level_payment_mortgage_wal_and_midlife_normalize() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2055, Month::January, 1);
    let principal = usd_i(1_000_000);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(principal, issue, mat)
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.065),
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let mortgage = b.build(None, None).expect("30Y monthly mortgage");
    mortgage.validate().expect("valid mortgage");

    let coupons: Vec<_> = mortgage.coupons().collect();
    assert_eq!(coupons.len(), 360);

    let amorts: Vec<_> = mortgage
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    assert_eq!(amorts.len(), 360);

    // Independent 30/360 annuity ledger. Check both allocations on every payment date.
    let ledger = include!("fixtures/mortgage.in");
    assert_eq!(coupons.len(), ledger.len());
    for ((coupon, principal), (payment_date, interest, repayment)) in
        coupons.iter().zip(&amorts).zip(ledger)
    {
        assert_eq!(coupon.get_date(), payment_date);
        assert_eq!(principal.get_date(), payment_date);
        assert!((coupon.get_amount().amount() - interest).abs() < 1e-6);
        assert!((principal.get_amount().amount() - repayment).abs() < 1e-6);
    }
    assert!(
        coupons
            .windows(2)
            .all(|w| w[0].get_amount().amount() > w[1].get_amount().amount())
    );
    assert!(
        amorts
            .windows(2)
            .all(|w| w[0].get_amount().amount() < w[1].get_amount().amount())
    );

    // Exact principal conservation via cash_total.
    let principal_repayments: Vec<(Date, Money)> = amorts
        .iter()
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let total_repaid = cash_total(&principal_repayments, Currency::USD).expect("repayment sum");
    assert_eq!(total_repaid.amount_decimal(), dec!(1000000));
    let path = mortgage.outstanding_by_date().expect("path");
    assert_eq!(
        path.last().expect("final").1.amount_decimal(),
        Decimal::ZERO
    );

    // ACT/365F life of the independent annuity ledger. Allow binary64
    // accumulation in the 360 level-payment allocations before exact WAL.
    let wal_t0 = repayment_life(
        principal_repayments.iter().copied(),
        issue,
        Currency::USD,
        false,
    )
    .expect("wal t0");
    assert!((wal_t0.expect("wal") - 19.63275208941793).abs() < 1e-11);
    let wal_t0_val = wal_t0.expect("some");
    assert!(
        wal_t0_val > 18.0 && wal_t0_val < 21.0,
        "30Y 6.5% mortgage WAL expected ~19.5Y, got {wal_t0_val}"
    );

    // Dense AccrualIndex bit-exactness across mid-month dates.
    let cfg = AccrualConfig::default();
    let index = AccrualIndex::build(&mortgage, &cfg).expect("mortgage AccrualIndex");
    // Annual 15 June queries, from the independent 30/360 annuity ledger.
    // Match its USD tolerance for accumulated allocation error.
    for (q, expected) in [
        (d(2025, Month::June, 15), 2516.2275997389897),
        (d(2026, Month::June, 15), 2487.2004469038397),
        (d(2027, Month::June, 15), 2456.2292918849594),
        (d(2028, Month::June, 15), 2423.1839412558065),
        (d(2029, Month::June, 15), 2387.9254822949456),
        (d(2030, Month::June, 15), 2350.3056990387204),
        (d(2031, Month::June, 15), 2310.1664492258915),
        (d(2032, Month::June, 15), 2267.3389995151047),
        (d(2033, Month::June, 15), 2221.643316180641),
        (d(2034, Month::June, 15), 2172.8873083047456),
        (d(2035, Month::June, 15), 2120.8660202851515),
        (d(2036, Month::June, 15), 2065.3607702633276),
        (d(2037, Month::June, 15), 2006.1382308516775),
        (d(2038, Month::June, 15), 1942.9494482953357),
        (d(2039, Month::June, 15), 1875.5287959454097),
        (d(2040, Month::June, 15), 1803.5928576443896),
        (d(2041, Month::June, 15), 1726.8392363298092),
        (d(2042, Month::June, 15), 1644.9452828478898),
        (d(2043, Month::June, 15), 1557.5667396334757),
        (d(2044, Month::June, 15), 1464.3362935547082),
        (d(2045, Month::June, 15), 1364.8620318390222),
        (d(2046, Month::June, 15), 1258.725794589651),
        (d(2047, Month::June, 15), 1145.481416967108),
        (d(2048, Month::June, 15), 1024.6528536463081),
        (d(2049, Month::June, 15), 895.7321776651075),
        (d(2050, Month::June, 15), 758.1774452520259),
        (d(2051, Month::June, 15), 611.4104176575261),
        (d(2052, Month::June, 15), 454.81413041211397),
        (d(2053, Month::June, 15), 287.7302997931543),
        (d(2054, Month::June, 15), 109.45655559796361),
    ] {
        let direct = accrued_interest_amount(&mortgage, q, &cfg).expect("direct");
        let indexed = index.accrued_at(q).expect("indexed");
        assert!(
            (direct.amount() - expected).abs() < 1e-6,
            "mortgage accrual at {q}"
        );
        assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
    }

    // Mid-life season at Year 10 (2035-01-15) via CashflowProvider::cashflow_schedule (normalize_public).
    let year10 = d(2035, Month::January, 15);
    let expected_rebased = 847761.2636301392;
    let prior = mortgage
        .outstanding_at_dates(&[d(2035, Month::January, 14)])
        .expect("prior balance")[0]
        .amount();
    assert!((prior - expected_rebased).abs() < 1e-6);
    let provider = TestScheduleSource { raw: mortgage };
    let seasoned = provider
        .cashflow_schedule(&MarketContext::new(), year10)
        .expect("mid-life normalize_public");
    assert_eq!(seasoned.get_notional().amort, AmortizationSpec::None);
    assert!(
        (seasoned.get_notional().initial.amount() - expected_rebased).abs() < 1e-6,
        "rebased opening {} != prior closing {expected_rebased}",
        seasoned.get_notional().initial.amount()
    );

    let rem_repayments: Vec<(Date, Money)> = seasoned
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let rem_sum = cash_total(&rem_repayments, Currency::USD).expect("rem sum");
    assert_eq!(
        rem_sum.amount_decimal(),
        seasoned.get_notional().initial.amount_decimal()
    );
    let wal_y10 = repayment_life(rem_repayments.iter().copied(), year10, Currency::USD, false)
        .expect("wal y10");
    assert_eq!(rem_repayments.len(), 240);
    assert!((wal_y10.expect("seasoned wal") - 12.11265297706854).abs() < 1e-11);
    assert!(wal_y10.expect("some") < wal_t0_val);
}

#[test]
fn tier4_scenario2_10y_project_finance_sculpted_floating_loan_and_table() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2035, Month::January, 1);

    // Upward-sloping 10Y+ USD-SOFR-3M forward curve + USD-OIS discount curve.
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (2.0, 0.9249644265435393),
            (5.0, 0.8065414401773269),
            (10.0, 0.6250022682827008),
            (11.0, 0.5915553643668151),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("10Y 3M fwd");
    let ois = DiscountCurve::flat("USD-OIS", issue, 0.042, DayCount::Act365F).expect("OIS");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("fwd")
        .insert(ois)
        .expect("ois");

    // 120 monthly CFADS with seasonal profile + Year 1 ramp-up + Year 7 merchant step-down.
    let cfads = vec![
        (d(2025, Month::February, 1), usd(16.2)),
        (d(2025, Month::March, 1), usd(18.0)),
        (d(2025, Month::April, 1), usd(18.0)),
        (d(2025, Month::May, 1), usd(18.0)),
        (d(2025, Month::June, 1), usd(20.7)),
        (d(2025, Month::July, 1), usd(20.7)),
        (d(2025, Month::August, 1), usd(39.1)),
        (d(2025, Month::September, 1), usd(39.1)),
        (d(2025, Month::October, 1), usd(34.0)),
        (d(2025, Month::November, 1), usd(34.0)),
        (d(2025, Month::December, 1), usd(30.6)),
        (d(2026, Month::January, 1), usd(30.6)),
        (d(2026, Month::February, 1), usd(30.6)),
        (d(2026, Month::March, 1), usd(34.0)),
        (d(2026, Month::April, 1), usd(34.0)),
        (d(2026, Month::May, 1), usd(34.0)),
        (d(2026, Month::June, 1), usd(39.1)),
        (d(2026, Month::July, 1), usd(39.1)),
        (d(2026, Month::August, 1), usd(39.1)),
        (d(2026, Month::September, 1), usd(39.1)),
        (d(2026, Month::October, 1), usd(34.0)),
        (d(2026, Month::November, 1), usd(34.0)),
        (d(2026, Month::December, 1), usd(30.6)),
        (d(2027, Month::January, 1), usd(30.6)),
        (d(2027, Month::February, 1), usd(30.6)),
        (d(2027, Month::March, 1), usd(34.0)),
        (d(2027, Month::April, 1), usd(34.0)),
        (d(2027, Month::May, 1), usd(34.0)),
        (d(2027, Month::June, 1), usd(39.1)),
        (d(2027, Month::July, 1), usd(39.1)),
        (d(2027, Month::August, 1), usd(39.1)),
        (d(2027, Month::September, 1), usd(39.1)),
        (d(2027, Month::October, 1), usd(34.0)),
        (d(2027, Month::November, 1), usd(34.0)),
        (d(2027, Month::December, 1), usd(30.6)),
        (d(2028, Month::January, 1), usd(30.6)),
        (d(2028, Month::February, 1), usd(30.6)),
        (d(2028, Month::March, 1), usd(34.0)),
        (d(2028, Month::April, 1), usd(34.0)),
        (d(2028, Month::May, 1), usd(34.0)),
        (d(2028, Month::June, 1), usd(39.1)),
        (d(2028, Month::July, 1), usd(39.1)),
        (d(2028, Month::August, 1), usd(39.1)),
        (d(2028, Month::September, 1), usd(39.1)),
        (d(2028, Month::October, 1), usd(34.0)),
        (d(2028, Month::November, 1), usd(34.0)),
        (d(2028, Month::December, 1), usd(30.6)),
        (d(2029, Month::January, 1), usd(30.6)),
        (d(2029, Month::February, 1), usd(30.6)),
        (d(2029, Month::March, 1), usd(34.0)),
        (d(2029, Month::April, 1), usd(34.0)),
        (d(2029, Month::May, 1), usd(34.0)),
        (d(2029, Month::June, 1), usd(39.1)),
        (d(2029, Month::July, 1), usd(39.1)),
        (d(2029, Month::August, 1), usd(39.1)),
        (d(2029, Month::September, 1), usd(39.1)),
        (d(2029, Month::October, 1), usd(34.0)),
        (d(2029, Month::November, 1), usd(34.0)),
        (d(2029, Month::December, 1), usd(30.6)),
        (d(2030, Month::January, 1), usd(30.6)),
        (d(2030, Month::February, 1), usd(30.6)),
        (d(2030, Month::March, 1), usd(34.0)),
        (d(2030, Month::April, 1), usd(34.0)),
        (d(2030, Month::May, 1), usd(34.0)),
        (d(2030, Month::June, 1), usd(39.1)),
        (d(2030, Month::July, 1), usd(39.1)),
        (d(2030, Month::August, 1), usd(39.1)),
        (d(2030, Month::September, 1), usd(39.1)),
        (d(2030, Month::October, 1), usd(34.0)),
        (d(2030, Month::November, 1), usd(34.0)),
        (d(2030, Month::December, 1), usd(30.6)),
        (d(2031, Month::January, 1), usd(30.6)),
        (d(2031, Month::February, 1), usd(24.3)),
        (d(2031, Month::March, 1), usd(27.0)),
        (d(2031, Month::April, 1), usd(27.0)),
        (d(2031, Month::May, 1), usd(27.0)),
        (d(2031, Month::June, 1), usd(31.05)),
        (d(2031, Month::July, 1), usd(31.05)),
        (d(2031, Month::August, 1), usd(31.05)),
        (d(2031, Month::September, 1), usd(31.05)),
        (d(2031, Month::October, 1), usd(27.0)),
        (d(2031, Month::November, 1), usd(27.0)),
        (d(2031, Month::December, 1), usd(24.3)),
        (d(2032, Month::January, 1), usd(24.3)),
        (d(2032, Month::February, 1), usd(24.3)),
        (d(2032, Month::March, 1), usd(27.0)),
        (d(2032, Month::April, 1), usd(27.0)),
        (d(2032, Month::May, 1), usd(27.0)),
        (d(2032, Month::June, 1), usd(31.05)),
        (d(2032, Month::July, 1), usd(31.05)),
        (d(2032, Month::August, 1), usd(31.05)),
        (d(2032, Month::September, 1), usd(31.05)),
        (d(2032, Month::October, 1), usd(27.0)),
        (d(2032, Month::November, 1), usd(27.0)),
        (d(2032, Month::December, 1), usd(24.3)),
        (d(2033, Month::January, 1), usd(24.3)),
        (d(2033, Month::February, 1), usd(24.3)),
        (d(2033, Month::March, 1), usd(27.0)),
        (d(2033, Month::April, 1), usd(27.0)),
        (d(2033, Month::May, 1), usd(27.0)),
        (d(2033, Month::June, 1), usd(31.05)),
        (d(2033, Month::July, 1), usd(31.05)),
        (d(2033, Month::August, 1), usd(31.05)),
        (d(2033, Month::September, 1), usd(31.05)),
        (d(2033, Month::October, 1), usd(27.0)),
        (d(2033, Month::November, 1), usd(27.0)),
        (d(2033, Month::December, 1), usd(24.3)),
        (d(2034, Month::January, 1), usd(24.3)),
        (d(2034, Month::February, 1), usd(24.3)),
        (d(2034, Month::March, 1), usd(27.0)),
        (d(2034, Month::April, 1), usd(27.0)),
        (d(2034, Month::May, 1), usd(27.0)),
        (d(2034, Month::June, 1), usd(31.05)),
        (d(2034, Month::July, 1), usd(31.05)),
        (d(2034, Month::August, 1), usd(31.05)),
        (d(2034, Month::September, 1), usd(31.05)),
        (d(2034, Month::October, 1), usd(27.0)),
        (d(2034, Month::November, 1), usd(27.0)),
        (d(2034, Month::December, 1), usd(24.3)),
        (d(2035, Month::January, 1), usd(24.3)),
    ];
    let schedule = ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "usny".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    };

    let base_req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Stepped {
            schedule: vec![(issue, 1.25), (d(2031, Month::January, 2), 1.45)],
        },
        rate: RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: dec!(225),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: Some(Tenor::quarterly()),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule,
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints {
            grace_end: Some(d(2025, Month::July, 1)), // 2-quarter construction IO grace
            target_balloon: Some(usd(200.0)),
            max_debt: None,
            min_llcr: None,
            llcr_discount_curve_id: Some(CurveId::new("USD-OIS")),
            non_negative_principal: true,
        },
        as_of: Some(issue),
    };

    // 1. DSCR-bound sizing.
    let res_dscr = sculpt_debt(&base_req, Some(&market)).expect("DSCR-bound 10Y PF loan");
    assert_eq!(
        res_dscr.binding_constraint,
        SculptingBindingConstraint::Dscr
    );
    assert_eq!(res_dscr.periods.len(), 40);
    assert_eq!(
        res_dscr.periods[0].scheduled_principal.amount_decimal(),
        Decimal::ZERO
    );
    assert_eq!(
        res_dscr.periods[1].scheduled_principal.amount_decimal(),
        Decimal::ZERO
    );

    // 2. LLCR-bound sizing with external USD-OIS discount curve + balloon (forces Brent!).
    let mut llcr_req = base_req;
    llcr_req.constraints.min_llcr = Some(1.65);
    let res = sculpt_debt(&llcr_req, Some(&market)).expect("LLCR-bound 10Y PF loan");
    assert_eq!(res.binding_constraint, SculptingBindingConstraint::MinLlcr);
    assert!((res.llcr.expect("llcr") - 1.65).abs() < 1e-5);
    assert!(res.dscr_uplift_factor > 1.0);
    assert!(res.sized_principal.amount() < res_dscr.sized_principal.amount());
    // External OIS, ACT/365F from origination through each adjusted settlement.
    assert!(
        (res.sized_principal.amount() - 1851.12541437263).abs() < 1e-6,
        "sized {:?}",
        res.sized_principal
    );
    let financing_dates = [
        (d(2025, Month::April, 1), d(2025, Month::April, 1), 52.2),
        (d(2025, Month::July, 1), d(2025, Month::July, 1), 59.4),
        (
            d(2025, Month::October, 1),
            d(2025, Month::October, 1),
            112.2,
        ),
        (d(2026, Month::January, 1), d(2026, Month::January, 2), 95.2),
        (d(2026, Month::April, 1), d(2026, Month::April, 1), 98.6),
        (d(2026, Month::July, 1), d(2026, Month::July, 1), 112.2),
        (
            d(2026, Month::October, 1),
            d(2026, Month::October, 1),
            112.2,
        ),
        (d(2027, Month::January, 1), d(2027, Month::January, 4), 95.2),
        (d(2027, Month::April, 1), d(2027, Month::April, 1), 98.6),
        (d(2027, Month::July, 1), d(2027, Month::July, 1), 112.2),
        (
            d(2027, Month::October, 1),
            d(2027, Month::October, 1),
            112.2,
        ),
        (d(2028, Month::January, 1), d(2028, Month::January, 3), 95.2),
        (d(2028, Month::April, 1), d(2028, Month::April, 3), 98.6),
        (d(2028, Month::July, 1), d(2028, Month::July, 3), 112.2),
        (
            d(2028, Month::October, 1),
            d(2028, Month::October, 2),
            112.2,
        ),
        (d(2029, Month::January, 1), d(2029, Month::January, 2), 95.2),
        (d(2029, Month::April, 1), d(2029, Month::April, 2), 98.6),
        (d(2029, Month::July, 1), d(2029, Month::July, 2), 112.2),
        (
            d(2029, Month::October, 1),
            d(2029, Month::October, 1),
            112.2,
        ),
        (d(2030, Month::January, 1), d(2030, Month::January, 2), 95.2),
        (d(2030, Month::April, 1), d(2030, Month::April, 1), 98.6),
        (d(2030, Month::July, 1), d(2030, Month::July, 1), 112.2),
        (
            d(2030, Month::October, 1),
            d(2030, Month::October, 1),
            112.2,
        ),
        (d(2031, Month::January, 1), d(2031, Month::January, 2), 95.2),
        (d(2031, Month::April, 1), d(2031, Month::April, 1), 78.3),
        (d(2031, Month::July, 1), d(2031, Month::July, 1), 89.1),
        (d(2031, Month::October, 1), d(2031, Month::October, 1), 89.1),
        (d(2032, Month::January, 1), d(2032, Month::January, 2), 75.6),
        (d(2032, Month::April, 1), d(2032, Month::April, 1), 78.3),
        (d(2032, Month::July, 1), d(2032, Month::July, 1), 89.1),
        (d(2032, Month::October, 1), d(2032, Month::October, 1), 89.1),
        (d(2033, Month::January, 1), d(2033, Month::January, 3), 75.6),
        (d(2033, Month::April, 1), d(2033, Month::April, 1), 78.3),
        (d(2033, Month::July, 1), d(2033, Month::July, 1), 89.1),
        (d(2033, Month::October, 1), d(2033, Month::October, 3), 89.1),
        (d(2034, Month::January, 1), d(2034, Month::January, 3), 75.6),
        (d(2034, Month::April, 1), d(2034, Month::April, 3), 78.3),
        (d(2034, Month::July, 1), d(2034, Month::July, 3), 89.1),
        (d(2034, Month::October, 1), d(2034, Month::October, 2), 89.1),
        (d(2035, Month::January, 1), d(2035, Month::January, 2), 75.6),
    ];
    assert_eq!(res.periods.len(), financing_dates.len());
    for (period, (end, payment, cfads)) in res.periods.iter().zip(financing_dates) {
        assert_eq!(period.accrual_end, end);
        assert_eq!(period.payment_date, payment);
        assert!((period.cfads.amount() - cfads).abs() < 1e-8);
    }

    let table = res.to_table().expect("40-row 16-col PF table");
    assert_sculpt_table_matches_periods(&table, &res.periods, "USD");
    // Verify exact balance conservation & continuity across all 40 periods (including USNY holiday payment_date != accrual_end)!
    assert!(
        res.periods.iter().any(|p| p.payment_date != p.accrual_end),
        "USNY ModifiedFollowing must produce holiday-adjusted payment_date != accrual_end"
    );
    assert_eq!(res.periods[0].opening_balance, res.sized_principal);
    for (i, p) in res.periods.iter().enumerate() {
        if i > 0 {
            assert_eq!(p.opening_balance, res.periods[i - 1].closing_balance);
        }
        assert!(p.actual_dscr.expect("dscr") >= p.target_dscr - 1e-5);
    }
    assert!(
        (res.periods[39].closing_balance.amount() - 200.0).abs() < 1e-4,
        "expected closing balloon 200.0, got {}",
        res.periods[39].closing_balance.amount()
    );
    let repayments = super::support::aggregate_usd(
        res.periods
            .iter()
            .map(|p| (p.payment_date, p.scheduled_principal))
            .chain([(mat, res.periods[39].closing_balance)]),
    );
    assert_eq!(repayments, res.sized_principal.amount_decimal());

    // Repayment life strictly between grace_end (0.5Y) and maturity (10Y).
    let prin_flows: Vec<(Date, Money)> = res
        .schedule
        .get_flows()
        .iter()
        .filter(|f| {
            f.get_kind().is_principal_like() && f.get_amount().amount_decimal() > Decimal::ZERO
        })
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let wal = repayment_life(prin_flows, issue, Currency::USD, false)
        .expect("PF wal")
        .expect("some");
    assert!(wal > 0.5 && wal < 10.0, "PF loan WAL out of bounds: {wal}");

    // Reconcile aggregate_by_period on the 120 monthly CFADS against sculpted quarterly periods
    // & reconcile calendar_year_ladder against res.periods totals!
    let quarters: Vec<Period> = (0..40)
        .map(|idx| {
            let id = PeriodId::quarter(2025 + (idx / 4), (idx % 4) as u8 + 1).expect("qid");
            Period::new(
                id,
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                false,
            )
            .expect("canonical period")
        })
        .collect();
    // Calendar buckets are half-open, unlike the contractual CFADS windows.
    // Both use the original dates. The last January payment lies outside 2034.
    let agg_cfads = aggregate_by_period(&llcr_req.cfads, &quarters).expect("quarterly CFADS agg");
    let calendar_amounts = [
        34.2, 56.7, 98.9, 98.6, 95.2, 107.1, 117.3, 98.6, 95.2, 107.1, 117.3, 98.6, 95.2, 107.1,
        117.3, 98.6, 95.2, 107.1, 117.3, 98.6, 95.2, 107.1, 117.3, 98.6, 81.9, 85.05, 93.15, 78.3,
        75.6, 85.05, 93.15, 78.3, 75.6, 85.05, 93.15, 78.3, 75.6, 85.05, 93.15, 78.3,
    ];
    assert_eq!(agg_cfads.len(), calendar_amounts.len());
    assert_eq!(quarters.len(), calendar_amounts.len());
    for (q, expected) in quarters.iter().zip(calendar_amounts) {
        let amount = agg_cfads
            .get_amount(q.get_id(), Currency::USD)
            .expect("CFADS");
        assert!((amount.amount() - expected).abs() < 1e-6);
    }
    let ladder = res.schedule.calendar_year_ladder().expect("PF ladder");
    assert_eq!(ladder.len(), 11);
    let costs = include!("fixtures/quarterly_service.in");
    assert_eq!(res.periods.len(), costs.len());
    for (period, (date, interest, fee, principal, closing)) in res.periods.iter().zip(costs) {
        assert_eq!(period.accrual_end, date);
        assert!(
            (period.interest.amount() - interest).abs() < 1e-6,
            "{date} interest {:?} vs {interest}",
            period.interest
        );
        assert!(
            (period.fees.amount() - fee).abs() < 1e-6,
            "{date} fee {:?} vs {fee}",
            period.fees
        );
        assert!(
            (period.scheduled_principal.amount() - principal).abs() < 1e-6,
            "{date} principal {:?} vs {principal}",
            period.scheduled_principal
        );
        assert!(
            (period.closing_balance.amount() - closing).abs() < 1e-6,
            "{date} closing {:?} vs {closing}",
            period.closing_balance
        );
    }
    assert!((res.dscr_uplift_factor - 1.1702507793914994).abs() < 1e-6);
    let annual = [
        (2025, -1804.7923369812725, 90.11303898335146),
        (2026, 172.21793862893313, 113.66950181691959),
        (2027, 175.1928628713921, 110.69457757446061),
        (2028, 185.33182951856764, 100.55561092728507),
        (2029, 199.31403166778995, 86.57340877806274),
        (2030, 209.49456214700646, 76.39287829884626),
        (2031, 154.14167631720485, 62.099625274340255),
        (2032, 144.53167908383105, 51.182339476970746),
        (2033, 156.19810411178682, 39.515914449014986),
        (2034, 168.64183226407567, 27.072186296726116),
        (2035, 239.72782037068478, 4.824964342343282),
    ];
    assert_eq!(ladder.len(), annual.len());
    for (row, (year, principal, cost)) in ladder.iter().zip(annual) {
        assert_eq!(row.year, year);
        assert!(
            (row.other_cash.amount() - cost).abs() < 1e-5,
            "{year} income {row:?}"
        );
        assert!(
            (row.principal_cash.amount() - principal).abs() < 1e-5,
            "{year} principal {row:?}"
        );
    }
}

#[test]
fn tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2045, Month::January, 15);
    let t0 = d(2025, Month::March, 1);

    // Seed realized daily SOFR history for 2025-01-08..=2025-02-27 (all published strictly before t0 = 2025-03-01;
    // Friday 2025-02-28 publishes Monday 2025-03-03 > t0, so it is projected at t0 and materialized on roll!).
    // QuantLib 1.43 SOFR business dates.
    let hist = vec![
        (d(2025, Month::January, 8), 0.0435),
        (d(2025, Month::January, 9), 0.0435),
        (d(2025, Month::January, 10), 0.0435),
        (d(2025, Month::January, 13), 0.0435),
        (d(2025, Month::January, 14), 0.0435),
        (d(2025, Month::January, 15), 0.0435),
        (d(2025, Month::January, 16), 0.0435),
        (d(2025, Month::January, 17), 0.0435),
        (d(2025, Month::January, 21), 0.0435),
        (d(2025, Month::January, 22), 0.0435),
        (d(2025, Month::January, 23), 0.0435),
        (d(2025, Month::January, 24), 0.0435),
        (d(2025, Month::January, 27), 0.0435),
        (d(2025, Month::January, 28), 0.0435),
        (d(2025, Month::January, 29), 0.0435),
        (d(2025, Month::January, 30), 0.0435),
        (d(2025, Month::January, 31), 0.0435),
        (d(2025, Month::February, 3), 0.0435),
        (d(2025, Month::February, 4), 0.0435),
        (d(2025, Month::February, 5), 0.0435),
        (d(2025, Month::February, 6), 0.0435),
        (d(2025, Month::February, 7), 0.0435),
        (d(2025, Month::February, 10), 0.0435),
        (d(2025, Month::February, 11), 0.0435),
        (d(2025, Month::February, 12), 0.0435),
        (d(2025, Month::February, 13), 0.0435),
        (d(2025, Month::February, 14), 0.0435),
        (d(2025, Month::February, 18), 0.0435),
        (d(2025, Month::February, 19), 0.0435),
        (d(2025, Month::February, 20), 0.0435),
        (d(2025, Month::February, 21), 0.0435),
        (d(2025, Month::February, 24), 0.0435),
        (d(2025, Month::February, 25), 0.0435),
        (d(2025, Month::February, 26), 0.0435),
        (d(2025, Month::February, 27), 0.0435),
    ];

    let market0 = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", t0, 0.0425, DayCount::Act360).expect("20Y SOFR"))
        .expect("insert fwd")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                hist,
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("hist series"),
        );

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(50_000_000), issue, mat)
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: CurveId::new("USD-SOFR"),
                spread_bp: dec!(150),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: Some(Decimal::ZERO),
                index_cap_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: Some(dec!(800)),
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::quarterly(),
                index_tenor: None,
                reset_lag_days: 0,
                fixing_calendar_id: Some("sofr".into()),
                compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 }),
                overnight_basis: Some(DayCount::Act360),
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 2,
                adjust_accrual_dates: true,
                roll_rule: RollRule::None,
            },
        });

    let s0 = b.build(Some(&market0), Some(t0)).expect("20Y FRN at t0");
    assert_eq!(s0.coupons().count(), 80);
    assert_eq!(s0.get_meta().overnight_coupons.len(), 80);
    // 20 years of daily business fixings -> ~4,900+ normalized observations!
    assert!(
        s0.get_meta().projected_fixings.len() > 4_500,
        "expected ~5000 projected fixings, got {}",
        s0.get_meta().projected_fixings.len()
    );
    // Good Friday 2025-04-18 is closed on "sofr" -> must not appear as an observation date!
    assert!(
        s0.get_meta()
            .projected_fixings
            .iter()
            .all(|pf| pf.date != d(2025, Month::April, 18))
    );

    // QuantLib 1.43 Federal Reserve payment dates and SOFR observations.
    // The Decimal ledger uses a two-business-day lookback with unshifted
    // ACT/360 weights, 4.35% history and 4.25% continuous forwards plus
    // 150 bp. Allow USD 1e-5 for binary64 compounding on USD 50 million.
    let payments = [
        (d(2025, Month::April, 17), 728274.538642063),
        (d(2025, Month::July, 17), 729607.8616733329),
        (d(2025, Month::October, 17), 737659.8381059547),
        (d(2026, Month::January, 20), 737663.3592963567),
        (d(2026, Month::April, 17), 721558.70191004),
        (d(2026, Month::July, 17), 729608.213781236),
        (d(2026, Month::October, 19), 737660.1903940395),
        (d(2027, Month::January, 20), 737660.8946376046),
        (d(2027, Month::April, 19), 721558.70191004),
        (d(2027, Month::July, 19), 729608.213781236),
        (d(2027, Month::October, 19), 737660.1903940395),
        (d(2028, Month::January, 20), 761811.8962119233),
        (d(2028, Month::April, 19), 721560.4618539569),
        (d(2028, Month::July, 19), 729609.9740715186),
        (d(2028, Month::October, 18), 729609.9739329363),
        (d(2029, Month::January, 18), 737657.7255969872),
        (d(2029, Month::April, 18), 721560.8140588749),
        (d(2029, Month::July, 18), 729612.4382451527),
        (d(2029, Month::October, 17), 729609.9739329363),
        (d(2030, Month::January, 17), 737660.8943051212),
        (d(2030, Month::April, 17), 721560.4618539569),
        (d(2030, Month::July, 17), 729610.6780933666),
        (d(2030, Month::October, 17), 737659.8381059547),
        (d(2031, Month::January, 17), 737664.7681714831),
        (d(2031, Month::April, 17), 721557.6453784866),
        (d(2031, Month::July, 17), 729609.9740715186),
        (d(2031, Month::October, 17), 737659.8381059547),
        (d(2032, Month::January, 20), 737663.3592963567),
        (d(2032, Month::April, 19), 729608.213781236),
        (d(2032, Month::July, 19), 729608.213781236),
        (d(2032, Month::October, 19), 737660.1903940395),
        (d(2033, Month::January, 20), 761811.8962119233),
        (d(2033, Month::April, 19), 697420.3742126523),
        (d(2033, Month::July, 19), 729608.5660277238),
        (d(2033, Month::October, 19), 753760.6233162456),
        (d(2034, Month::January, 19), 737655.9652375646),
        (d(2034, Month::April, 19), 721560.8140588749),
        (d(2034, Month::July, 19), 729609.6218250209),
        (d(2034, Month::October, 18), 729609.9739329363),
        (d(2035, Month::January, 18), 737657.7255969872),
        (d(2035, Month::April, 18), 721560.8140588749),
        (d(2035, Month::July, 18), 729612.4382451527),
        (d(2035, Month::October, 17), 729609.9739329363),
        (d(2036, Month::January, 17), 737660.8943051212),
        (d(2036, Month::April, 17), 729607.8615347506),
        (d(2036, Month::July, 17), 729609.9740715186),
        (d(2036, Month::October, 17), 737659.8381059547),
        (d(2037, Month::January, 20), 737663.3592963567),
        (d(2037, Month::April, 17), 721558.70191004),
        (d(2037, Month::July, 17), 729608.213781236),
        (d(2037, Month::October, 19), 737660.1903940395),
        (d(2038, Month::January, 20), 737660.8946376046),
        (d(2038, Month::April, 19), 721560.4618539569),
        (d(2038, Month::July, 19), 729606.4536295969),
        (d(2038, Month::October, 19), 737660.1903940395),
        (d(2039, Month::January, 20), 761811.8962119233),
        (d(2039, Month::April, 19), 697418.6148917914),
        (d(2039, Month::July, 19), 729608.213781236),
        (d(2039, Month::October, 19), 753760.6233162456),
        (d(2040, Month::January, 19), 737655.9652375646),
        (d(2040, Month::April, 18), 721560.8140588749),
        (d(2040, Month::July, 18), 729612.4382451527),
        (d(2040, Month::October, 17), 729609.9739329363),
        (d(2041, Month::January, 17), 737660.8943051212),
        (d(2041, Month::April, 17), 721560.4618539569),
        (d(2041, Month::July, 17), 729610.6780933666),
        (d(2041, Month::October, 17), 737659.8381059547),
        (d(2042, Month::January, 17), 737664.7681714831),
        (d(2042, Month::April, 17), 721557.9975833849),
        (d(2042, Month::July, 17), 729609.6218250209),
        (d(2042, Month::October, 17), 737659.8381059547),
        (d(2043, Month::January, 20), 737663.3592963567),
        (d(2043, Month::April, 17), 721558.70191004),
        (d(2043, Month::July, 17), 729608.213781236),
        (d(2043, Month::October, 19), 737660.1903940395),
        (d(2044, Month::January, 20), 737660.8946376046),
        (d(2044, Month::April, 19), 729609.9739329363),
        (d(2044, Month::July, 19), 729608.5660277238),
        (d(2044, Month::October, 19), 753760.6233162456),
        (d(2045, Month::January, 19), 737655.9652375646),
    ];
    for (coupon, (date, expected)) in s0.coupons().zip(payments) {
        assert_eq!(coupon.get_date(), date);
        assert!(
            (coupon.get_amount().amount() - expected).abs() < 1e-5,
            "coupon {date}: {:?} vs {expected}",
            coupon.get_amount()
        );
    }

    // 1. Roll sequentially across 4 quarterly horizons in pre-publication phase (t0 -> t1 -> t2 -> t3 -> t4).
    let horizons = [
        d(2025, Month::June, 2),
        d(2025, Month::September, 2),
        d(2025, Month::December, 1),
        d(2026, Month::March, 2),
    ];
    let mut cur_market = market0.clone();
    let mut cur_date = t0;
    let mut cur_sched = s0.clone();

    for next_date in horizons {
        cur_market = materialize_fixings(
            &cur_market,
            &cur_sched.get_meta().projected_fixings,
            cur_date,
            next_date,
        )
        .expect("sequential pre-release materialize");
        assert!(!cur_market.get_fixing_published("USD-SOFR", next_date));
        cur_sched = b
            .build(Some(&cur_market), Some(next_date))
            .expect("rebuild after sequential roll");
        assert_eq!(cur_sched.coupons().count(), payments.len());
        for (coupon, (date, expected)) in cur_sched.coupons().zip(payments) {
            assert_eq!(coupon.get_date(), date);
            assert!(
                (coupon.get_amount().amount() - expected).abs() < 1e-5,
                "coupon {date} at {next_date}"
            );
        }
        for (c0, ck) in s0.coupons().take(6).zip(cur_sched.coupons().take(6)) {
            assert!(
                (c0.get_amount().amount() - ck.get_amount().amount()).abs() < 1e-3,
                "FRN coupon drift at roll {next_date}"
            );
        }
        cur_date = next_date;
    }

    // 2. Also verify post-publication phase carry on a Monday publication date (2025-03-03 -> 2025-06-02).
    let mon_t0 = d(2025, Month::March, 3);
    let post_market0 = materialize_fixings(
        &market0,
        &s0.get_meta().projected_fixings,
        t0,
        d(2025, Month::March, 4),
    )
    .expect("populate Feb 28 fixing")
    .with_published_fixings(mon_t0, vec!["USD-SOFR".into()])
    .expect("mark published on mon_t0");
    let post_s0 = b
        .build(Some(&post_market0), Some(mon_t0))
        .expect("post-pub build at mon_t0");
    let post_rolled = materialize_fixings(
        &post_market0,
        &post_s0.get_meta().projected_fixings,
        mon_t0,
        d(2025, Month::June, 2),
    )
    .expect("post-pub roll to June 2");
    assert!(post_rolled.get_fixing_published("USD-SOFR", d(2025, Month::June, 2)));
    assert!(
        post_rolled
            .get_series("FIXING:USD-SOFR")
            .expect("series")
            .get_value_exact(d(2025, Month::May, 30))
            .is_ok(),
        "post-publication roll must materialize Friday 2025-05-30 published on Monday 2025-06-02"
    );

    // At t4 (2026-03-02), AccrualIndex matches direct accrued_interest_amount bit-for-bit!
    let cfg = AccrualConfig::default();
    let idx = AccrualIndex::build(&cur_sched, &cfg).expect("20Y FRN AccrualIndex");
    // Independent ACT/360 prorations of the same contractual ledger.
    for (q, expected) in [
        (d(2026, Month::February, 15), 248536.8862134582),
        (d(2026, Month::May, 15), 240530.18036744042),
        (d(2026, Month::August, 15), 248559.41198060024),
        (d(2026, Month::November, 15), 248559.6492800624),
        (d(2030, Month::February, 15), 248537.49241636295),
        (d(2030, Month::May, 15), 240530.9927780329),
        (d(2030, Month::August, 15), 248559.29327483254),
        (d(2030, Month::November, 15), 248560.95449256495),
        (d(2035, Month::February, 15), 240520.27135295828),
        (d(2035, Month::May, 15), 232513.85394625747),
        (d(2035, Month::August, 15), 240530.76063723175),
        (d(2035, Month::November, 15), 248559.64916802995),
        (d(2040, Month::February, 15), 232502.92897452632),
        (d(2040, Month::May, 15), 232513.85394625747),
        (d(2040, Month::August, 15), 240530.76063723175),
        (d(2040, Month::November, 15), 248559.64916802995),
        (d(2044, Month::February, 15), 248548.45265847282),
        (d(2044, Month::May, 15), 240530.2964926562),
        (d(2044, Month::August, 15), 248580.63109365548),
        (d(2044, Month::November, 15), 232521.98904227582),
    ] {
        let direct = accrued_interest_amount(&cur_sched, q, &cfg).expect("direct");
        let indexed = idx.accrued_at(q).expect("indexed");
        assert!((direct.amount() - expected).abs() < 1e-5, "FRN accrual {q}");
        assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
    }
}

#[test]
fn tier4_scenario4_callable_480_period_bond_accrual_index_sweep() {
    let issue = d(2025, Month::January, 31);
    let mat = d(2065, Month::January, 31);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(10_000_000), issue, mat)
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: dec!(0.045),
            step_schedule: vec![
                (d(2035, Month::January, 31), dec!(0.050)),
                (d(2045, Month::January, 31), dec!(0.055)),
                (d(2055, Month::January, 31), dec!(0.060)),
            ],
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::None,
                end_of_month: true,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let bond = b.build(None, None).expect("480-period callable-style bond");
    let coupons: Vec<_> = bond.coupons().collect();
    assert_eq!(coupons.len(), 480);
    // Independent unadjusted ICMA periods, Federal Reserve payment dates
    // and six-business-day ex dates. Decimal coupon and accrued amounts
    // allow USD 1e-9 for binary64 conversion and proration.
    let ledger = include!("fixtures/step_bond.in");
    assert_eq!(coupons.len(), ledger.len());
    let cfg = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 6,
            calendar_id: Some("usny".into()),
        }),
    };
    let index = AccrualIndex::build(&bond, &cfg).expect("480-period AccrualIndex");

    let mut query_dates = Vec::with_capacity(ledger.len());
    for (coupon, (pay, rate, cash, query, accrued)) in coupons.iter().zip(ledger) {
        assert_eq!(coupon.get_date(), pay);
        assert!(
            (coupon.get_rate().expect("rate") - rate).abs() < 1e-12,
            "rate at {pay}"
        );
        assert!((coupon.get_accrual_factor() - 0.08333333333333333).abs() < 1e-12);
        assert!(
            (coupon.get_amount().amount() - cash).abs() < 1e-9,
            "coupon at {pay}"
        );
        query_dates.push(query);
        let direct = accrued_interest_amount(&bond, query, &cfg).expect("direct 480");
        let indexed = index.accrued_at(query).expect("indexed 480");
        assert!(
            (direct.amount() - accrued).abs() < 1e-9,
            "accrual at {query}: {direct:?} vs {accrued}"
        );
        assert_eq!(
            direct.amount().to_bits(),
            indexed.amount().to_bits(),
            "exercise at {query}"
        );
    }

    // The bullet has no draw or repayment on any of the exercise dates.
    let outs = bond
        .outstanding_at_dates(&query_dates)
        .expect("480 outstanding queries");
    assert_eq!(outs.len(), 480);
    for (query, got) in query_dates.into_iter().zip(outs) {
        assert_eq!(got, usd_i(10_000_000), "outstanding at {query}");
    }
}

#[test]
fn tier4_scenario5_multi_currency_4ccy_portfolio_ladder_and_aggregation() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2030, Month::January, 1);

    // 1. USD fixed semi-annual bond
    let mut b_usd = CashFlowSchedule::builder();
    let _ = b_usd
        .principal(usd_i(1_000_000), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.055),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "weekends_only".into(),
                stub: StubKind::ShortFront,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let s_usd = b_usd.build(None, None).expect("USD bond");

    // 2. EUR amortizing loan
    let mut b_eur = CashFlowSchedule::builder();
    let _ = b_eur
        .principal(money_dec(dec!(800000), Currency::EUR), issue, mat)
        .amortization(AmortizationSpec::LinearTo {
            final_notional: money_dec(dec!(0), Currency::EUR),
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.040),
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "target2".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let s_eur = b_eur.build(None, None).expect("EUR amort loan");

    // 3. GBP PIK-split note (30/360, so every half-year is exactly half the annual rate)
    let mut b_gbp = CashFlowSchedule::builder();
    let _ = b_gbp
        .principal(money_dec(dec!(600000), Currency::GBP), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Split {
                cash_fraction: dec!(0.5),
                pik_fraction: dec!(0.5),
            },
            rate: dec!(0.080),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "gblo".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let s_gbp = b_gbp.build(None, None).expect("GBP split note");

    // 4. JPY fee-bearing facility
    let mut b_jpy = CashFlowSchedule::builder();
    let _ = b_jpy
        .principal(money_dec(dec!(100000000), Currency::JPY), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.015),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "jpto".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        })
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(20),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "jpto".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::PointInTime,
        });
    let s_jpy = b_jpy.build(None, None).expect("JPY facility");

    // A single tracked USD principal account cannot represent four currencies.
    let schedules = [&s_usd, &s_eur, &s_gbp, &s_jpy];
    let tracked = merge_cashflow_schedules(
        schedules.map(Clone::clone),
        Notional::par(1_000_000.0, Currency::USD).expect("USD principal"),
        DayCount::Act365F,
    );
    assert!(matches!(
        tracked,
        Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: Currency::USD,
            actual: Currency::EUR
        })
    ));

    // Import each validated classified ledger through the public native-cash
    // constructor. Its default terms carry no shared principal account.
    let collections = schedules.map(|schedule| {
        schedule.validate().expect("tracked instrument");
        schedule_from_classified_flows(
            schedule.get_flows().to_vec(),
            schedule.get_day_count(),
            ScheduleBuildOpts::default(),
        )
        .expect("native cash collection")
    });
    let merged = merge_cashflow_schedules(
        collections,
        Notional::par(0.0, Currency::USD).expect("display currency"),
        DayCount::Act365F,
    )
    .expect("4-currency portfolio merge");
    assert!(merged.get_meta().untracked_principal);
    assert!(merged.outstanding_by_date().is_err());

    // 21 quarterly periods spanning 2025Q1..=2030Q1 (covers maturity 2030-01-01).
    let periods: Vec<Period> = (0..21)
        .map(|idx| {
            let id = PeriodId::quarter(2025 + (idx / 4), (idx % 4) as u8 + 1).expect("qid");
            Period::new(
                id,
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                false,
            )
            .expect("canonical period")
        })
        .collect();

    let dated = merged.dated_flows().expect("portfolio dated flows");
    let mut scrambled = dated.clone();
    scrambled.reverse();

    let agg_sorted = aggregate_by_period(&dated, &periods).expect("agg sorted");
    let agg_scrambled = aggregate_by_period(&scrambled, &periods).expect("agg scrambled");
    assert_eq!(agg_sorted, agg_scrambled);
    let agg_tbl = agg_sorted.to_table().expect("agg table");
    assert_eq!(agg_tbl.columns.len(), 3);
    // Independent 30/360 Decimal ledger. EUR repays 40,000 per quarter,
    // GBP capitalizes 2% per half-year, rounded half-even to 12 places with the
    // rest of the coupon in cash, and JPY pays its fee in January.
    // Exact native-currency amounts include issuance and final redemption.
    let buckets = [
        ("2025Q1", Currency::EUR, dec!(-800000)),
        ("2025Q1", Currency::USD, dec!(-1000000)),
        ("2025Q1", Currency::GBP, dec!(-600000)),
        ("2025Q1", Currency::JPY, dec!(-100000000)),
        ("2025Q2", Currency::EUR, dec!(48000)),
        ("2025Q3", Currency::EUR, dec!(47600)),
        ("2025Q3", Currency::USD, dec!(27500)),
        ("2025Q3", Currency::GBP, dec!(12000.00)),
        ("2025Q3", Currency::JPY, dec!(750000)),
        ("2025Q4", Currency::EUR, dec!(47200)),
        ("2026Q1", Currency::EUR, dec!(46800)),
        ("2026Q1", Currency::USD, dec!(27500)),
        ("2026Q1", Currency::GBP, dec!(12240.0000)),
        ("2026Q1", Currency::JPY, dec!(950000)),
        ("2026Q2", Currency::EUR, dec!(46400)),
        ("2026Q3", Currency::EUR, dec!(46000)),
        ("2026Q3", Currency::USD, dec!(27500)),
        ("2026Q3", Currency::GBP, dec!(12484.800000)),
        ("2026Q3", Currency::JPY, dec!(750000)),
        ("2026Q4", Currency::EUR, dec!(45600)),
        ("2027Q1", Currency::EUR, dec!(45200)),
        ("2027Q1", Currency::USD, dec!(27500)),
        ("2027Q1", Currency::GBP, dec!(12734.49600000)),
        ("2027Q1", Currency::JPY, dec!(950000)),
        ("2027Q2", Currency::EUR, dec!(44800)),
        ("2027Q3", Currency::EUR, dec!(44400)),
        ("2027Q3", Currency::USD, dec!(27500)),
        ("2027Q3", Currency::GBP, dec!(12989.1859200000)),
        ("2027Q3", Currency::JPY, dec!(750000)),
        ("2027Q4", Currency::EUR, dec!(44000)),
        ("2028Q1", Currency::EUR, dec!(43600)),
        ("2028Q1", Currency::USD, dec!(27500)),
        ("2028Q1", Currency::GBP, dec!(13248.969638400000)),
        ("2028Q1", Currency::JPY, dec!(950000)),
        ("2028Q2", Currency::EUR, dec!(43200)),
        ("2028Q3", Currency::EUR, dec!(42800)),
        ("2028Q3", Currency::USD, dec!(27500)),
        ("2028Q3", Currency::GBP, dec!(13513.94903116800000)),
        ("2028Q3", Currency::JPY, dec!(750000)),
        ("2028Q4", Currency::EUR, dec!(42400)),
        ("2029Q1", Currency::EUR, dec!(42000)),
        ("2029Q1", Currency::USD, dec!(27500)),
        ("2029Q1", Currency::GBP, dec!(13784.2280117913600000)),
        ("2029Q1", Currency::JPY, dec!(950000)),
        ("2029Q2", Currency::EUR, dec!(41600)),
        ("2029Q3", Currency::EUR, dec!(41200)),
        ("2029Q3", Currency::USD, dec!(27500)),
        ("2029Q3", Currency::GBP, dec!(14059.9125720271874)),
        ("2029Q3", Currency::JPY, dec!(750000)),
        ("2029Q4", Currency::EUR, dec!(40800)),
        ("2030Q1", Currency::EUR, dec!(40400)),
        ("2030Q1", Currency::USD, dec!(1027500)),
        ("2030Q1", Currency::GBP, dec!(745737.76282032200888)),
        ("2030Q1", Currency::JPY, dec!(100950000)),
    ];
    assert_eq!(agg_tbl.row_count, buckets.len());
    for (quarter, currency, amount) in buckets {
        assert_eq!(
            agg_sorted.get_amount(quarter.parse().expect("period id"), currency),
            Some(money_dec(amount, currency)),
            "{quarter} {currency}"
        );
    }

    for (ccy, single_sched) in [
        (Currency::USD, &s_usd),
        (Currency::EUR, &s_eur),
        (Currency::GBP, &s_gbp),
        (Currency::JPY, &s_jpy),
    ] {
        let ccy_flows: Vec<(Date, Money)> = dated
            .iter()
            .copied()
            .filter(|(_, m)| m.currency() == ccy)
            .collect();
        let direct = cash_total(&ccy_flows, ccy).expect("direct ccy sum");
        // Contractual cash per native currency. A synthetic PV of 1.25
        // per input counts only settled entries, including the initial draw.
        let (count, total, expected) = match ccy {
            Currency::USD => (
                12,
                275000.0,
                [
                    (2025, -1000000.0, 27500.0),
                    (2026, 0.0, 55000.0),
                    (2027, 0.0, 55000.0),
                    (2028, 0.0, 55000.0),
                    (2029, 0.0, 55000.0),
                    (2030, 1000000.0, 27500.0),
                ],
            ),
            Currency::EUR => (
                41,
                84000.0,
                [
                    (2025, -680000.0, 22800.0),
                    (2026, 160000.0, 24800.0),
                    (2027, 160000.0, 18400.0),
                    (2028, 160000.0, 12000.0),
                    (2029, 160000.0, 5600.0),
                    (2030, 40000.0, 400.0),
                ],
            ),
            Currency::GBP => (
                22,
                262793.30399370857,
                [
                    (2025, -600000.0, 12000.0),
                    (2026, 0.0, 24724.8),
                    (2027, 0.0, 25723.68192),
                    (2028, 0.0, 26762.918669568),
                    (2029, 0.0, 27844.140583818546),
                    (2030, 731396.6519968542, 14341.11082346773),
                ],
            ),
            Currency::JPY => (
                17,
                8500000.0,
                [
                    (2025, -100000000.0, 750000.0),
                    (2026, 0.0, 1700000.0),
                    (2027, 0.0, 1700000.0),
                    (2028, 0.0, 1700000.0),
                    (2029, 0.0, 1700000.0),
                    (2030, 100000000.0, 950000.0),
                ],
            ),
            _ => unreachable!("portfolio currency"),
        };
        assert!(
            (direct.amount() - total).abs() < 1e-6,
            "{ccy} cash {:?}",
            direct
        );
        assert_eq!(single_sched.get_flows().len(), count);
        let ladder = single_sched.calendar_year_ladder().expect("native ladder");
        let ladder_tbl = calendar_year_ladder_table(&ladder).expect("ladder table");
        assert_eq!(ladder_tbl.row_count, expected.len());
        assert_eq!(ladder.len(), expected.len());
        for (row, (year, principal, income)) in ladder.iter().zip(expected) {
            assert_eq!(row.year, year);
            assert!(
                (row.principal_cash.amount() - principal).abs() < 1e-6,
                "{ccy} {year} {row:?}"
            );
            assert!(
                (row.other_cash.amount() - income).abs() < 1e-6,
                "{ccy} {year} {row:?}"
            );
        }
    }
}

#[test]
fn tier4_scenario6_360_month_mbs_abs_pool_credit_sweep_and_wal() {
    let as_of = d(2025, Month::January, 1);

    let prepay = PrepaymentModelSpec::psa(1.5).expect("valid model");
    let default_sda = DefaultModelSpec::sda(1.0).expect("valid model");
    let timing_ref =
        DefaultModelSpec::timing(0.05, vec![1.0, 2.0, 2.0, 1.5, 1.0, 0.5]).expect("valid model");
    let recovery = RecoveryModelSpec::with_lag(0.40, 12)
        .expect("valid model")
        .with_severity_vector(vec![0.45, 0.50, 0.55, 0.60])
        .expect("valid model");

    prepay.validate().expect("psa");
    default_sda.validate().expect("sda");
    timing_ref.validate().expect("timing");
    recovery.validate().expect("recovery");

    // Cashflows owns the model curves and schedule analytics. The dated pool
    // postings are independent inputs, including the 12-month recovery tail.
    assert_eq!(recovery.recovery_lag, 12);
    let dates = include!("fixtures/pool_dates.in");
    let records = include_str!("fixtures/pool.csv").lines().skip(1);
    assert_eq!(dates.len(), 360);
    assert_eq!(records.clone().count(), dates.len());
    let mut flows = vec![
        CashFlowParams::new(as_of, None, usd_i(-10_000_000), CFKind::Notional, 0.0, None)
            .with_principal(usd_i(10_000_000), as_of)
            .build()
            .expect("opening draw"),
    ];
    let mut balances = Vec::new();
    for (record, (date, recovery_date)) in records.zip(dates) {
        let mut fields = record.split(',');
        let month = fields
            .next()
            .expect("month")
            .parse::<u32>()
            .expect("seasoning");
        let mut rate = || {
            fields
                .next()
                .expect("rate")
                .parse::<f64>()
                .expect("decimal rate")
        };
        assert!((prepay.smm(month).expect("SMM") - rate()).abs() < 1e-15);
        assert!((default_sda.mdr(month).expect("MDR") - rate()).abs() < 1e-15);
        assert!((recovery.recovery_rate(month).expect("recovery rate") - rate()).abs() < 1e-15);
        let mut amount = || {
            usd_dec(
                fields
                    .next()
                    .expect("USD")
                    .parse::<Decimal>()
                    .expect("decimal amount"),
            )
        };
        flows.push(
            CashFlowParams::new(
                date,
                None,
                amount(),
                CFKind::Fixed,
                0.08333333333333333,
                Some(0.06),
            )
            .build()
            .expect("interest"),
        );
        flows.push(
            CashFlowParams::new(date, None, amount(), CFKind::Amortization, 0.0, None)
                .with_principal(amount(), date)
                .build()
                .expect("scheduled principal"),
        );
        let prepaid = amount();
        let prepayment_delta = amount();
        let default_delta = amount();
        let recovered = amount();
        balances.push((date, amount()));
        assert!(fields.next().is_none());
        if month < 360 {
            flows.push(
                CashFlowParams::new(date, None, prepaid, CFKind::PrePayment, 0.0, None)
                    .with_principal(prepayment_delta, date)
                    .build()
                    .expect("prepayment"),
            );
            flows.push(
                CashFlowParams::new(
                    date,
                    None,
                    Money::zero(Currency::USD),
                    CFKind::DefaultedNotional,
                    0.0,
                    None,
                )
                .with_principal(default_delta, date)
                .build()
                .expect("default"),
            );
            flows.push(
                CashFlowParams::new(recovery_date, None, recovered, CFKind::Recovery, 0.0, None)
                    .build()
                    .expect("recovery"),
            );
        } else {
            assert_eq!(prepaid, usd_i(0));
            assert_eq!(prepayment_delta, usd_i(0));
            assert_eq!(default_delta, usd_i(0));
            assert_eq!(recovered, usd_i(0));
        }
    }
    let sched = CashFlowSchedule::from_flows(
        flows,
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(as_of),
            ..Default::default()
        },
    )
    .expect("360-month MBS schedule");
    sched.validate().expect("MBS schedule valid");
    let path = sched.outstanding_by_date().expect("balance path");
    for (date, closing) in balances {
        assert_eq!(
            sched
                .outstanding_at_dates(&[date])
                .expect("closing balance"),
            [closing],
            "closing at {date}"
        );
    }
    assert_eq!(
        path.last().expect("final balance").1.amount_decimal(),
        Decimal::ZERO
    );
    let rep = sched
        .get_flows()
        .iter()
        .filter(|f| matches!(f.get_kind(), CFKind::Amortization | CFKind::PrePayment))
        .map(|f| (f.get_date(), f.get_amount()));
    let life = repayment_life(rep, as_of, Currency::USD, false).expect("MBS wal");
    assert_eq!(life, Some(9.1224397700304));
    let ladder = sched.calendar_year_ladder().expect("MBS ladder");
    let expected = [
        (2025, -9724167.11349, 544301.887911),
        (2026, 630108.691338, 570681.851527),
        (2027, 881521.433823, 531153.898618),
        (2028, 840473.477152, 481847.408053),
        (2029, 756475.863878, 430160.381411),
        (2030, 680767.114095, 382569.169102),
        (2031, 612993.117949, 338816.851281),
        (2032, 552385.246462, 298582.208221),
        (2033, 498132.476728, 262967.959927),
        (2034, 449520.739118, 231419.395681),
        (2035, 405850.018107, 203422.862442),
        (2036, 366307.906313, 179115.482696),
        (2037, 330434.616795, 158043.754768),
        (2038, 297895.563712, 139041.716996),
        (2039, 268386.481112, 121916.810556),
        (2040, 241630.681921, 106494.054932),
        (2041, 217376.56446, 92614.454438),
        (2042, 195395.344258, 80133.548743),
        (2043, 175478.990672, 68920.094504),
        (2044, 157438.349976, 58854.866182),
        (2045, 141101.437912, 49829.565393),
        (2046, 126311.886585, 41745.828846),
        (2047, 112927.53158, 34514.326039),
        (2048, 100819.12682, 28053.938624),
        (2049, 89869.175462, 22291.014014),
        (2050, 79970.866466, 17158.686539),
        (2051, 71027.10728, 12596.260047),
        (2052, 62949.643889, 8548.646416),
        (2053, 55658.260433, 4965.854898),
        (2054, 49080.051134, 1802.527715),
        (2055, 3813.798112, 22.189263),
    ];
    assert_eq!(ladder.len(), expected.len());
    for (row, (year, principal, income)) in ladder.iter().zip(expected) {
        assert_eq!(row.year, year);
        assert!((row.principal_cash.amount() - principal).abs() < 1e-8);
        assert!((row.other_cash.amount() - income).abs() < 1e-8);
    }
    let hazards = [
        0.0005208333333333333,
        0.0005211047420531527,
        0.0005213764337851929,
        0.0005216484089723526,
        0.0005219206680584552,
        0.0005221932114882506,
        0.0005224660397074191,
        0.0005227391531625719,
        0.0005230125523012553,
        0.0005232862375719519,
        0.0005235602094240838,
        0.0005238344683080147,
        0.0010482180293501049,
        0.001049317943336831,
        0.0010504201680672268,
        0.0010515247108307045,
        0.0010526315789473684,
        0.0010537407797681772,
        0.0010548523206751056,
        0.0010559662090813095,
        0.0010570824524312897,
        0.0010582010582010583,
        0.001059322033898305,
        0.0010604453870625664,
        0.0010615711252653928,
        0.0010626992561105209,
        0.0010638297872340426,
        0.0010649627263045794,
        0.0010660980810234541,
        0.0010672358591248667,
        0.0010683760683760685,
        0.0010695187165775401,
        0.0010706638115631692,
        0.0010718113612004287,
        0.001072961373390558,
        0.0010741138560687433,
        0.0008064516129032258,
        0.0008071025020177563,
        0.0008077544426494346,
        0.0008084074373484237,
        0.0008090614886731392,
        0.0008097165991902835,
        0.0008103727714748785,
        0.0008110300081103001,
        0.0008116883116883117,
        0.0008123476848090984,
        0.0008130081300813008,
        0.0008136696501220505,
        0.0005428881650380022,
        0.0005431830526887562,
        0.0005434782608695652,
        0.0005437737901033171,
        0.000544069640914037,
        0.0005443658138268917,
        0.0005446623093681918,
        0.0005449591280653951,
        0.0005452562704471102,
        0.0005455537370430988,
        0.0005458515283842796,
        0.0005461496450027308,
        0.000273224043715847,
        0.0002732987154960372,
        0.00027337342810278845,
        0.00027344818156959256,
        0.0002735229759299781,
        0.00027359781121751026,
        0.0002736726874657909,
        0.00027374760470845884,
        0.0002738225629791895,
        0.00027389756231169547,
        0.00027397260273972606,
        0.0002740476842970677,
    ];
    assert_eq!(hazards.len(), 72);
    for (month, hazard) in (1..=72).zip(hazards) {
        assert_eq!(timing_ref.mdr(month).expect("timing hazard"), hazard);
    }
    assert_eq!(
        timing_ref
            .cumulative_default_fraction(72)
            .expect("timing default"),
        Some(0.05)
    );
}
