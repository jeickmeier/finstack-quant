//! Tier 4 realistic end-to-end application workload scenarios (6 scenarios).

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::accrual::{
    AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount,
};
use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, aggregate_cashflows_checked, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, DefaultModelSpec,
    FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, LevelPaymentResetPolicy, Notional, OvernightIndexConstraintApplication,
    PrepaymentModelSpec, RateSpec, RecoveryModelSpec, RollRule, ScheduleParams, StepUpCouponSpec,
    merge_cashflow_schedules, outstanding_on,
};
use finstack_quant_cashflows::fixings::materialize_fixings;
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, Period, PeriodId, StubKind, Tenor, calendar_by_id_strict,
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
use time::{Duration, Month};

use super::support::{
    TestScheduleSource, assert_sculpt_table_matches_periods, d, exact_repayment_life_oracle,
    money_dec, usd, usd_dec, usd_i,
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
    let mortgage = b.build(None).expect("30Y monthly mortgage");
    mortgage.validate().expect("valid mortgage");

    let coupons: Vec<_> = mortgage.coupons().collect();
    assert_eq!(coupons.len(), 360);

    // Analytical monthly PMT = P * r / (1 - (1 + r)^-360) where r = 0.065 / 12.
    let r = 0.065_f64 / 12.0;
    let closed_pmt = 1_000_000.0 * r / (1.0 - (1.0 + r).powi(-360));
    let amorts: Vec<_> = mortgage
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    assert_eq!(amorts.len(), 360);

    let mut prev_prin = 0.0_f64;
    let mut prev_int = f64::INFINITY;
    for (c, a) in coupons.iter().zip(amorts.iter()) {
        let int_amt = c.get_amount().amount();
        let prin_amt = a.get_amount().amount();
        assert!(
            ((int_amt + prin_amt) - closed_pmt).abs() < 0.01,
            "monthly debt service {} differs from closed-form PMT {closed_pmt}",
            int_amt + prin_amt
        );
        assert!(prin_amt > prev_prin - 1e-6, "principal share must grow");
        assert!(int_amt < prev_int + 1e-6, "interest share must decline");
        prev_prin = prin_amt;
        prev_int = int_amt;
    }

    // Exact principal conservation via aggregate_cashflows_checked.
    let principal_repayments: Vec<(Date, Money)> = amorts
        .iter()
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let total_repaid =
        aggregate_cashflows_checked(&principal_repayments, Currency::USD).expect("repayment sum");
    assert_eq!(total_repaid.amount_decimal(), dec!(1000000));
    let path = mortgage.outstanding_by_date().expect("path");
    assert_eq!(
        path.last().expect("final").1.amount_decimal(),
        Decimal::ZERO
    );

    // Origination repayment_life (~19.5Y) matches exact BigRational oracle bit-for-bit.
    let wal_t0 = repayment_life(
        principal_repayments.iter().copied(),
        issue,
        Currency::USD,
        false,
    )
    .expect("wal t0");
    let oracle_t0 = exact_repayment_life_oracle(&principal_repayments, issue, false);
    assert_eq!(wal_t0.map(f64::to_bits), oracle_t0.map(f64::to_bits));
    let wal_t0_val = wal_t0.expect("some");
    assert!(
        wal_t0_val > 18.0 && wal_t0_val < 21.0,
        "30Y 6.5% mortgage WAL expected ~19.5Y, got {wal_t0_val}"
    );

    // Dense AccrualIndex bit-exactness across mid-month dates.
    let cfg = AccrualConfig::default();
    let index = AccrualIndex::build(&mortgage, &cfg).expect("mortgage AccrualIndex");
    for yr in 0..30 {
        let q = d(2025 + yr, Month::June, 15);
        let direct = accrued_interest_amount(&mortgage, q, &cfg).expect("direct");
        let indexed = index.accrued_at(q).expect("indexed");
        assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
    }

    // Mid-life season at Year 10 (2035-01-15) via CashflowProvider::cashflow_schedule (normalize_public).
    let year10 = d(2035, Month::January, 15);
    let expected_rebased = outstanding_on(&path, d(2035, Month::January, 14), 1_000_000.0);
    let provider = TestScheduleSource { raw: mortgage };
    let seasoned = provider
        .cashflow_schedule(&MarketContext::new(), year10)
        .expect("mid-life normalize_public");
    assert_eq!(seasoned.get_notional().amort, AmortizationSpec::None);
    assert!(
        (seasoned.get_notional().initial.amount() - expected_rebased).abs() < 1e-6,
        "rebased opening {} != outstanding_on {expected_rebased}",
        seasoned.get_notional().initial.amount()
    );

    let rem_repayments: Vec<(Date, Money)> = seasoned
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let rem_sum = aggregate_cashflows_checked(&rem_repayments, Currency::USD).expect("rem sum");
    assert_eq!(
        rem_sum.amount_decimal(),
        seasoned.get_notional().initial.amount_decimal()
    );
    let wal_y10 = repayment_life(rem_repayments.iter().copied(), year10, Currency::USD, false)
        .expect("wal y10");
    assert_eq!(
        wal_y10.map(f64::to_bits),
        exact_repayment_life_oracle(&rem_repayments, year10, false).map(f64::to_bits)
    );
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
            (2.0, (-0.078_f64).exp()),
            (5.0, (-0.215_f64).exp()),
            (10.0, (-0.470_f64).exp()),
            (11.0, (-0.525_f64).exp()),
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
    let mut cfads = Vec::with_capacity(120);
    for m in 1..=120 {
        let y = 2025 + (m / 12);
        let mo = Month::try_from((m % 12) as u8 + 1).expect("month");
        let season = match m % 12 {
            5..=8 => 1.15, // summer renewable peak
            11 | 0 | 1 => 0.90,
            _ => 1.00,
        };
        let base_cf = if m <= 6 {
            18.0 // construction ramp-up
        } else if m <= 72 {
            34.0 // contracted Years 1-6
        } else {
            27.0 // merchant Years 7-10
        };
        cfads.push((d(y, mo, 1), usd(base_cf * season)));
    }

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
        as_of: None,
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
    // Balloon (200.0) + grace + external USD-OIS curve must trigger non-naive Brent uplift!
    let naive_ratio = res.unconstrained_principal.amount() / res.sized_principal.amount();
    assert!(
        (res.dscr_uplift_factor - naive_ratio).abs() > 1e-4,
        "BrentSolver uplift {} must diverge from naive ratio {naive_ratio}",
        res.dscr_uplift_factor
    );

    let table = res.to_table().expect("40-row 15-col PF table");
    assert_sculpt_table_matches_periods(&table, &res.periods, "USD");
    // Verify exact balance conservation & continuity across all 40 periods (including USNY holiday payment_date != accrual_end)!
    assert!(
        res.periods.iter().any(|p| p.payment_date != p.accrual_end),
        "USNY ModifiedFollowing must produce holiday-adjusted payment_date != accrual_end"
    );
    assert_eq!(res.periods[0].opening_balance, res.sized_principal);
    let mut sum_prin = Decimal::ZERO;
    for (i, p) in res.periods.iter().enumerate() {
        if i > 0 {
            assert_eq!(p.opening_balance, res.periods[i - 1].closing_balance);
        }
        assert!(p.actual_dscr.expect("dscr") >= p.target_dscr - 1e-5);
        sum_prin += p.scheduled_principal.amount_decimal();
    }
    let final_closing = res.periods[39].closing_balance.amount_decimal();
    assert!(
        (res.periods[39].closing_balance.amount() - 200.0).abs() < 1e-4,
        "expected closing balloon 200.0, got {}",
        res.periods[39].closing_balance.amount()
    );
    assert_eq!(
        sum_prin + final_closing,
        res.sized_principal.amount_decimal(),
        "sum(scheduled_principal) + closing_balance must equal sized_principal"
    );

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
            let (start, end) = id.bounds().expect("bounds");
            Period {
                id,
                start,
                end,
                is_actual: false,
            }
        })
        .collect();
    // Shift monthly CFADS by -1 day so (accrual_start, accrual_end] maps onto half-open [start, end).
    let cfads_shifted: Vec<(Date, Money)> = llcr_req
        .cfads
        .iter()
        .map(|&(dt, amt)| (dt - Duration::days(1), amt))
        .collect();
    let agg_cfads = aggregate_by_period(&cfads_shifted, &quarters).expect("quarterly CFADS agg");
    assert_eq!(agg_cfads.len(), 40);
    for (p, q) in res.periods.iter().zip(quarters.iter()) {
        let agg_amt = agg_cfads
            .get_amount(&q.id.to_string(), Currency::USD)
            .expect("quarter CFADS");
        assert!((agg_amt.amount() - p.cfads.amount()).abs() < 1e-6);
    }

    let pvs: Vec<f64> = res
        .schedule
        .get_flows()
        .iter()
        .map(|f| f.get_amount().amount())
        .collect();
    let ladder = res.schedule.calendar_year_ladder(&pvs).expect("PF ladder");
    let ladder_non_prin: f64 = ladder.iter().map(|r| r.non_principal).sum();
    let periods_int_fees: f64 = res
        .periods
        .iter()
        .map(|p| p.interest.amount() + p.fees.amount())
        .sum();
    assert!((ladder_non_prin - periods_int_fees).abs() < 1e-3);
}

#[test]
fn tier4_scenario3_20y_usny_quarterly_frn_sofr_overnight_and_fixing_roll() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2045, Month::January, 15);
    let t0 = d(2025, Month::March, 1);

    // Seed realized daily SOFR history for 2025-01-08..=2025-02-27 (all published strictly before t0 = 2025-03-01;
    // Friday 2025-02-28 publishes Monday 2025-03-03 > t0, so it is projected at t0 and materialized on roll!).
    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr");
    let mut hist = Vec::new();
    let mut cur = d(2025, Month::January, 8);
    while cur <= d(2025, Month::February, 27) {
        if sofr_cal.is_business_day(cur).expect("sofr biz day") {
            hist.push((cur, 0.0435));
        }
        cur += Duration::days(1);
    }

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

    let s0 = b.build_as_of(&market0, t0).expect("20Y FRN at t0");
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
        cur_market = materialize_fixings(&cur_market, [&cur_sched], cur_date, next_date)
            .expect("sequential pre-release materialize");
        assert!(!cur_market.get_fixing_published("USD-SOFR", next_date));
        cur_sched = b
            .build_as_of(&cur_market, next_date)
            .expect("rebuild after sequential roll");
        // First 6 realized/rebuilt coupons stay consistent with opening schedule!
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
    let post_market0 = materialize_fixings(&market0, [&s0], t0, d(2025, Month::March, 4))
        .expect("populate Feb 28 fixing")
        .with_published_fixings(mon_t0, vec!["USD-SOFR".into()])
        .expect("mark published on mon_t0");
    let post_s0 = b
        .build_as_of(&post_market0, mon_t0)
        .expect("post-pub build at mon_t0");
    let post_rolled =
        materialize_fixings(&post_market0, [&post_s0], mon_t0, d(2025, Month::June, 2))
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
    for yr in [2026, 2030, 2035, 2040, 2044] {
        for mo in [Month::February, Month::May, Month::August, Month::November] {
            let q = d(yr, mo, 15);
            let direct = accrued_interest_amount(&cur_sched, q, &cfg).expect("direct");
            let indexed = idx.accrued_at(q).expect("indexed");
            assert_eq!(direct.amount().to_bits(), indexed.amount().to_bits());
        }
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
    let bond = b.build(None).expect("480-period callable-style bond");
    let coupons: Vec<_> = bond.coupons().collect();
    assert_eq!(coupons.len(), 480);
    // Verify exact step-up coupon rates per decade AND exact 1/12 ActActIsma accrual_factor on every regular EOM month!
    for (idx_m, c) in coupons.iter().enumerate() {
        let expected_rate = match idx_m {
            0..=119 => 0.045,
            120..=239 => 0.050,
            240..=359 => 0.055,
            _ => 0.060,
        };
        assert!(
            (c.get_rate().expect("rate") - expected_rate).abs() < 1e-12,
            "coupon #{idx_m} rate mismatch: {:?} vs {expected_rate}",
            c.get_rate()
        );
        assert!(
            (c.get_accrual_factor() - 1.0 / 12.0).abs() < 1e-12,
            "coupon #{idx_m} regular monthly ActActIsma EOM accrual_factor must be 1/12, got {}",
            c.get_accrual_factor()
        );
    }

    let cfg = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 6,
            calendar_id: Some("usny".into()),
        }),
        frequency: Some(Tenor::monthly()),
    };
    let index = AccrualIndex::build(&bond, &cfg).expect("480-period AccrualIndex");

    // Sweep 480 exercise dates across the entire 40-year horizon asserting bit-exactness!
    let mut query_dates = Vec::with_capacity(480);
    let mut saw_ex = 0usize;
    let mut saw_cum = 0usize;
    for idx_m in 0..480 {
        let y = 2025 + ((idx_m + 1) / 12);
        let m = Month::try_from(((idx_m + 1) % 12) as u8 + 1).expect("month");
        let day = if idx_m % 4 == 0 { 26 } else { 15 };
        let q = d(y, m, day);
        query_dates.push(q);
        let direct = accrued_interest_amount(&bond, q, &cfg).expect("direct 480");
        let indexed = index.accrued_at(q).expect("indexed 480");
        assert_eq!(
            direct.amount().to_bits(),
            indexed.amount().to_bits(),
            "bit mismatch at exercise date #{idx_m} ({q})"
        );
        if direct.amount() < 0.0 {
            saw_ex += 1;
        } else if direct.amount() > 0.0 {
            saw_cum += 1;
        }
    }
    assert!(saw_ex > 50 && saw_cum > 250);

    // Verify outstanding_at_dates matches outstanding_by_date across all 480 sorted exercise dates.
    let path = bond.outstanding_by_date().expect("bond path");
    let outs = bond
        .outstanding_at_dates(&query_dates)
        .expect("480 outstanding queries");
    assert_eq!(outs.len(), 480);
    for (q, got) in query_dates.iter().zip(outs.iter()) {
        let expected = outstanding_on(&path, *q, 10_000_000.0);
        assert!((got.amount() - expected).abs() < 1e-6);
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
            schedule: ScheduleParams::semiannual_30360(),
        });
    let s_usd = b_usd.build(None).expect("USD bond");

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
    let s_eur = b_eur.build(None).expect("EUR amort loan");

    // 3. GBP PIK-split note (exact Thirty360 so multi-year PIK compounding stays within 28-digit Decimal exactness)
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
    let s_gbp = b_gbp.build(None).expect("GBP split note");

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
    let s_jpy = b_jpy.build(None).expect("JPY facility");

    // Merge into untracked multi-currency collection via CashFlowSchedule::from_flows + merge.
    let as_untracked = |s: &CashFlowSchedule| {
        let mut meta = s.get_meta().clone();
        meta.untracked_principal = true;
        CashFlowSchedule::from_flows(
            s.get_flows().to_vec(),
            Notional::par(0.0, Currency::USD).expect("zero"),
            DayCount::Act365F,
            meta,
        )
        .expect("untracked copy")
    };
    let merged = merge_cashflow_schedules(
        [
            as_untracked(&s_usd),
            as_untracked(&s_eur),
            as_untracked(&s_gbp),
            as_untracked(&s_jpy),
        ],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
    )
    .expect("4-currency portfolio merge");
    assert!(merged.get_meta().untracked_principal);

    // 21 quarterly periods spanning 2025Q1..=2030Q1 (covers maturity 2030-01-01).
    let periods: Vec<Period> = (0..21)
        .map(|idx| {
            let id = PeriodId::quarter(2025 + (idx / 4), (idx % 4) as u8 + 1).expect("qid");
            let (start, end) = id.bounds().expect("bounds");
            Period {
                id,
                start,
                end,
                is_actual: false,
            }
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
    assert!(agg_tbl.row_count > 40);

    // Exact per-currency reconciliation across aggregate_by_period, aggregate_cashflows_checked,
    // and per-currency calendar_year_ladder + calendar_year_ladder_table!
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
        let direct = aggregate_cashflows_checked(&ccy_flows, ccy).expect("direct ccy sum");
        let bucket_pairs: Vec<(Date, Money)> = agg_sorted
            .iter()
            .filter_map(|(_, m)| m.get(&ccy).copied().map(|amt| (issue, amt)))
            .collect();
        let from_buckets = aggregate_cashflows_checked(&bucket_pairs, ccy).expect("bucket ccy sum");
        assert_eq!(
            direct.amount_decimal(),
            from_buckets.amount_decimal(),
            "currency {ccy} mismatch"
        );

        let pvs: Vec<f64> = single_sched
            .get_flows()
            .iter()
            .map(|f| f.get_amount().amount())
            .collect();
        let ladder = single_sched
            .calendar_year_ladder(&pvs)
            .expect("single ccy ladder");
        let ladder_tbl = single_sched
            .calendar_year_ladder_table(&pvs)
            .expect("single ccy ladder table");
        assert_eq!(ladder_tbl.row_count, ladder.len());
        let ladder_sum: f64 = ladder.iter().map(|r| r.non_principal + r.principal).sum();
        assert!(
            (ladder_sum - direct.amount()).abs() < 1e-2,
            "currency {ccy} ladder sum {ladder_sum} != exact cash sum {}",
            direct.amount()
        );
    }
}

#[test]
fn tier4_scenario6_360_month_mbs_abs_pool_credit_sweep_and_wal() {
    let as_of = d(2025, Month::January, 1);
    let original_balance = 10_000_000.0_f64;
    let wac_monthly = 0.06 / 12.0;

    let prepay = PrepaymentModelSpec::psa(1.5);
    let default_sda = DefaultModelSpec::sda(1.0);
    let timing_ref = DefaultModelSpec::timing(0.05, vec![1.0, 2.0, 2.0, 1.5, 1.0, 0.5]);
    let recovery =
        RecoveryModelSpec::with_lag(0.40, 12).with_severity_vector(vec![0.45, 0.50, 0.55, 0.60]);

    prepay.validate().expect("psa");
    default_sda.validate().expect("sda");
    timing_ref.validate().expect("timing");
    recovery.validate().expect("recovery");

    let mut balance = original_balance;
    let mut rem_dec = dec!(10000000);
    let mut total_sched = 0.0_f64;
    let mut total_prepay = 0.0_f64;
    let mut total_default = 0.0_f64;
    let mut pending_recoveries: Vec<(usize, f64)> = Vec::new();
    let mut flows = Vec::new();
    let mut prin_repayments: Vec<(Date, Money)> = Vec::new();

    // Opening balance draw on as_of.
    flows.push(
        CashFlowParams::new(as_of, None, usd_i(-10_000_000), CFKind::Notional, 0.0, None)
            .with_principal_delta(usd_i(10_000_000))
            .with_principal_date(as_of)
            .build()
            .expect("opening"),
    );

    for m in 1..=360usize {
        let dt = as_of + Duration::days((m as i64) * 30);
        let rem_months = (361 - m) as i32;
        let smm = prepay.smm(m as u32).expect("smm");
        let mdr = default_sda.mdr(m as u32).expect("mdr");
        let rec_rate = recovery.recovery_rate(m as u32).expect("rec");

        let interest = balance * wac_monthly;
        let level_pmt = if rem_months > 1 {
            balance * wac_monthly / (1.0 - (1.0 + wac_monthly).powi(-rem_months))
        } else {
            balance * (1.0 + wac_monthly)
        };
        let sched_prin = (level_pmt - interest).clamp(0.0, balance);
        let after_sched = (balance - sched_prin).max(0.0);
        let default_amt = after_sched * mdr;
        let prepay_amt = (after_sched - default_amt).max(0.0) * smm;
        let total_reduction = (sched_prin + default_amt + prepay_amt).min(balance);

        // Snap exact decimal reductions capped to exact remaining Decimal balance `rem_dec`!
        let sched_dec = Decimal::from_f64_retain(sched_prin)
            .expect("dec")
            .round_dp(6)
            .min(rem_dec);
        rem_dec -= sched_dec;
        let def_dec = Decimal::from_f64_retain(default_amt)
            .expect("dec")
            .round_dp(6)
            .min(rem_dec);
        rem_dec -= def_dec;
        let prepay_dec = Decimal::from_f64_retain(prepay_amt)
            .expect("dec")
            .round_dp(6)
            .min(rem_dec);
        rem_dec -= prepay_dec;
        let int_dec = Decimal::from_f64_retain(interest).expect("dec").round_dp(6);

        if int_dec > Decimal::ZERO {
            flows.push(
                CashFlowParams::new(
                    dt,
                    None,
                    usd_dec(int_dec),
                    CFKind::Fixed,
                    1.0 / 12.0,
                    Some(0.06),
                )
                .build()
                .expect("int"),
            );
        }
        if sched_dec > Decimal::ZERO {
            flows.push(
                CashFlowParams::new(
                    dt,
                    None,
                    usd_dec(sched_dec),
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal_delta(usd_dec(-sched_dec))
                .with_principal_date(dt)
                .build()
                .expect("sched"),
            );
            prin_repayments.push((dt, usd_dec(sched_dec)));
        }
        if prepay_dec > Decimal::ZERO {
            flows.push(
                CashFlowParams::new(dt, None, usd_dec(prepay_dec), CFKind::PrePayment, 0.0, None)
                    .with_principal_delta(usd_dec(-prepay_dec))
                    .with_principal_date(dt)
                    .build()
                    .expect("prepay"),
            );
            prin_repayments.push((dt, usd_dec(prepay_dec)));
        }
        if def_dec > Decimal::ZERO {
            flows.push(
                CashFlowParams::new(
                    dt,
                    None,
                    Money::zero(Currency::USD),
                    CFKind::DefaultedNotional,
                    0.0,
                    None,
                )
                .with_principal_delta(usd_dec(-def_dec))
                .with_principal_date(dt)
                .build()
                .expect("def"),
            );
            let rec_month = m + recovery.recovery_lag as usize;
            let rec_cash = default_amt * rec_rate;
            if rec_month <= 372 && rec_cash > 1e-6 {
                pending_recoveries.push((rec_month, rec_cash));
            }
        }

        balance = (balance - total_reduction).max(0.0);
        total_sched += sched_prin;
        total_prepay += prepay_amt;
        total_default += default_amt;
    }

    for (rec_month, rec_cash) in pending_recoveries {
        let dt = as_of + Duration::days((rec_month as i64) * 30);
        let rec_dec = Decimal::from_f64_retain(rec_cash).expect("dec").round_dp(6);
        if rec_dec > Decimal::ZERO {
            flows.push(
                CashFlowParams::new(dt, None, usd_dec(rec_dec), CFKind::Recovery, 0.0, None)
                    .build()
                    .expect("recovery"),
            );
        }
    }

    // Conservation of original pool balance: scheduled + prepaid + defaulted + remaining == original!
    assert!(
        ((total_sched + total_prepay + total_default + balance) - original_balance).abs() < 1e-4
    );
    assert!(
        balance < 1.0,
        "360-month amortizing pool must substantially pay off"
    );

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

    // Verify WAL against exact BigRational oracle bit-for-bit!
    let wal = repayment_life(prin_repayments.iter().copied(), as_of, Currency::USD, false)
        .expect("MBS wal");
    let oracle = exact_repayment_life_oracle(&prin_repayments, as_of, false);
    assert_eq!(wal.map(f64::to_bits), oracle.map(f64::to_bits));
    let wal_val = wal.expect("some");
    assert!(
        wal_val > 3.0 && wal_val < 15.0,
        "150% PSA MBS WAL expected ~7-9Y, got {wal_val}"
    );

    // Calendar year ladder spans ~30 years and excludes non-cash DefaultedNotional.
    let pvs: Vec<f64> = sched
        .get_flows()
        .iter()
        .map(|f| f.get_amount().amount())
        .collect();
    let ladder = sched.calendar_year_ladder(&pvs).expect("30Y MBS ladder");
    assert!(ladder.len() >= 29);

    // Cross-check Timing model conservation on same 72-month horizon.
    let mut t_bal = 1.0_f64;
    for m in 1..=72 {
        t_bal *= 1.0 - timing_ref.mdr(m).expect("timing mdr");
    }
    assert!(((1.0 - t_bal) - 0.05).abs() < 1e-12);
}
