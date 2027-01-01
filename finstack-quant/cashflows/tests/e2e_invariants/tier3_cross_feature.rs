//! Tier 3 cross-feature pairwise and multi-feature combination tests (8 tests).

use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, calendar_year_ladder_table, cash_total, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec, IcmaGrid,
    LevelPaymentResetPolicy, Notional, OvernightIndexConstraintApplication,
    PrepaymentApplicationOrder, PrincipalEventSpec, PrincipalExchange, RateSpec, ScheduleParams,
    icma_coupon_period, icma_year_fraction, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleBuildSpec, CouponLegSpec, DatedFlowJson, PaymentProgramSpec,
    PaymentStepSpec,
};
use finstack_quant_core::cashflow::CFKind;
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
use time::{Duration, Month};

use super::support::{
    TestScheduleSource, aggregate_usd, annual_30360, assert_accrual_bit_exact, d,
    flat_forward_market, money_dec, quarterly_act360, rows_from_schedule_table, usd, usd_i,
};

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

#[test]
fn tier3_level_payment_with_floating_term_and_overnight_resets() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2027, Month::January, 1);
    // The overnight coupon can carry across New Year's Day. Its term counterpart
    // needs a publication on each unadjusted reset date. QuantLib 1.44.1 SOFR
    // confirms the 2nd of Jan, Apr, Jul and Oct in both 2025 and 2026.
    let term_issue = d(2025, Month::January, 2);
    let term_mat = d(2027, Month::January, 2);
    let old_date = d(2025, Month::January, 15);
    let new_date = d(2025, Month::March, 15);

    // Upward-sloping 3M term curve + steep overnight SOFR curve + historical fixings.
    let fwd_3m = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(term_issue)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (0.5, 0.9851119396030626),
            (1.0, 0.9656054162575665),
            (1.5, 0.9048374180359596),
            (2.0, 0.8025187979624785),
            (2.5, 0.7117703227626098),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("3M fwd");
    let fwd_sofr = ForwardCurve::flat("USD-SOFR", issue, 0.045, DayCount::Act360).expect("sofr");

    // SOFR calendar observations published before 15 January, including the
    // two business days of lookback. Dates tabulated offline with QuantLib.
    let sofr_hist = vec![
        (d(2024, Month::December, 27), 0.046),
        (d(2024, Month::December, 30), 0.046),
        (d(2024, Month::December, 31), 0.046),
        (d(2025, Month::January, 2), 0.046),
        (d(2025, Month::January, 3), 0.046),
        (d(2025, Month::January, 6), 0.046),
        (d(2025, Month::January, 7), 0.046),
        (d(2025, Month::January, 8), 0.046),
        (d(2025, Month::January, 9), 0.046),
        (d(2025, Month::January, 10), 0.046),
        (d(2025, Month::January, 13), 0.046),
    ];
    let market = MarketContext::new()
        .insert(fwd_3m)
        .expect("insert 3m")
        .insert(fwd_sofr)
        .expect("insert sofr")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(term_issue, 0.030)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("3m series"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                sofr_hist,
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("sofr series"),
        );

    let term_spec = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: dec!(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            ..quarterly_act360().get_input()
        })
        .expect("valid schedule conventions"),
    };

    // Exercise all 3 LevelPayment reset policies with term floating + periodic fee.
    for policy in [
        LevelPaymentResetPolicy::ReamortizeOnReset,
        LevelPaymentResetPolicy::FixedPaymentCapZero,
        LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(500_000), term_issue, term_issue, term_mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LevelPayment {
                start: Some(d(2025, Month::April, 2)),
                end: None,
                final_notional: None,
                amortization_periods: Some(40),
                reset_policy: policy,
            })
            .expect("valid amortization")
            .floating_cf(term_spec.clone())
            .expect("valid floating cf")
            .fee(FeeSpec::PeriodicBp {
                base: FeeBase::Drawn,
                bp: dec!(25),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                accrual_basis: FeeAccrualBasis::Opening,
            })
            .expect("valid fee");
        let sched = b
            .build(Some(&market), Some(old_date))
            .expect("term level payment");
        sched.validate().expect("valid");
        assert_eq!(
            sched
                .outstanding_by_date()
                .expect("path")
                .last()
                .expect("last")
                .1
                .amount_decimal(),
            Decimal::ZERO
        );

        // Guard M4 B1 active_rates alignment (start: Some(Apr 2) excludes period 0!):
        // 1. ZERO amortization on 2025-04-02.
        assert!(
            sched
                .get_flows()
                .iter()
                .all(|f| !(f.get_kind() == CFKind::Amortization
                    && f.get_balance_date() == Some(d(2025, Month::April, 2)))),
            "policy {policy:?}: start=Apr 2 must emit ZERO amortization on 2025-04-02"
        );
        // QuantLib SOFR T+2 gives Apr 4 to Jul 7 for the Apr 2 reset. The
        // 94-day deposit spans 88 days at 3% continuous and 6 at 4% on
        // ACT/360. Offline 48-digit Decimal discounting with the resulting
        // term rate plus 150 bp over 40 unadjusted quarters from Apr 2
        // gives USD 15,696.92495982881 per installment, including 91 days
        // of first-period interest on USD 500,000.
        let coupons: Vec<_> = sched.coupons().collect();
        assert_eq!(coupons.len(), 8);
        assert_eq!(coupons[1].get_date(), d(2025, Month::July, 2));
        let jul2_amort = sched
            .get_flows()
            .iter()
            .find(|f| {
                f.get_kind() == CFKind::Amortization
                    && f.get_balance_date() == Some(d(2025, Month::July, 2))
            })
            .expect("first active amortization on 2025-07-02");
        assert!(
            (coupons[1].get_rate().expect("term rate") - 0.04576117852700463).abs() < 1e-12,
            "rate {:?}",
            coupons[1].get_rate()
        );
        assert!((coupons[1].get_amount().amount() - 5783.704508274196).abs() < 1e-6);
        assert!(
            (jul2_amort.get_amount().amount() - 9913.220451554615).abs() < 1e-6,
            "July principal {:?}",
            jul2_amort.get_amount()
        );

        if policy == LevelPaymentResetPolicy::FixedPaymentNegativeAmort {
            assert!(
                sched
                    .get_flows()
                    .iter()
                    .any(|f| f.get_kind() == CFKind::Pik),
                "steep curve spike should trigger PIK under FixedPaymentNegativeAmort"
            );
        }
    }

    // Overnight SOFR (steep curve so Q1 != Q2!) + restricted start: Some(Apr 1) LevelPayment
    // ReamortizeOnReset + materialize_fixings stability + first active principal check!
    let fwd_sofr_steep = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9950124791926823), // ~2% in Q1
            (0.50, 0.9753099120283326), // ~8% in Q2
            (1.00, 0.9370674633774034),
            (2.00, 0.8650222931107413),
            (2.50, 0.8311042838521256),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("steep sofr");
    let ov_market = market
        .insert(fwd_sofr_steep)
        .expect("replace with steep sofr");

    let mut b_ov = CashFlowSchedule::builder();
    let _ = b_ov
        .principal(usd_i(500_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LevelPayment {
            start: Some(d(2025, Month::April, 1)),
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
                ..sofr_rate(dec!(125))
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        })
        .expect("valid floating cf");
    let s_ov_before = b_ov
        .build(Some(&ov_market), Some(old_date))
        .expect("overnight level payment before roll");
    // Verify ZERO amortization on Apr 1 and first active principal on Jul 1!
    assert!(
        s_ov_before
            .get_flows()
            .iter()
            .all(|f| !(f.get_kind() == CFKind::Amortization
                && f.get_balance_date() == Some(d(2025, Month::April, 1))))
    );
    let ov_coupons: Vec<_> = s_ov_before.coupons().collect();
    assert_eq!(ov_coupons.len(), 8);
    let ov_jul1_amort = s_ov_before
        .get_flows()
        .iter()
        .find(|f| {
            f.get_kind() == CFKind::Amortization
                && f.get_balance_date() == Some(d(2025, Month::July, 1))
        })
        .expect("overnight Jul 1 amort");
    // Two SOFR business days of lookback, actual calendar-day weights.
    assert!(
        (ov_coupons[1].get_rate().expect("overnight rate") - 0.09196251354574282).abs() < 1e-12,
        "rate {:?}",
        ov_coupons[1].get_rate()
    );
    assert!((ov_coupons[1].get_amount().amount() - 11623.03990647583).abs() < 1e-6);
    assert!((ov_jul1_amort.get_amount().amount() - 66627.08330210701).abs() < 1e-6);

    let rolled = roll_fixings(
        &ov_market,
        &s_ov_before.get_meta().projected_fixings,
        old_date,
        new_date,
    )
    .expect("materialize overnight fixings");
    let s_ov_after = b_ov
        .build(Some(&rolled), Some(new_date))
        .expect("overnight level payment after roll");

    let dates = [
        d(2025, Month::April, 1),
        d(2025, Month::July, 1),
        d(2025, Month::October, 1),
        d(2026, Month::January, 1),
        d(2026, Month::April, 1),
        d(2026, Month::July, 1),
        d(2026, Month::October, 1),
        d(2027, Month::January, 1),
    ];
    for schedule in [&s_ov_before, &s_ov_after] {
        assert_eq!(
            schedule.coupons().map(|f| f.get_date()).collect::<Vec<_>>(),
            dates
        );
    }
    for (a, b) in s_ov_before.coupons().zip(s_ov_after.coupons()) {
        assert!((a.get_amount().amount() - b.get_amount().amount()).abs() < 1e-5);
    }
    assert_eq!(
        s_ov_after
            .outstanding_by_date()
            .expect("path")
            .last()
            .expect("last")
            .1
            .amount_decimal(),
        Decimal::ZERO
    );
}

#[test]
fn tier3_act_act_isma_stubs_with_accrual_index_and_ex_coupon() {
    let issue = d(2024, Month::November, 15);
    let mat = d(2026, Month::March, 31);

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1_000_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.055),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("gblo".into()),
                stub: StubKind::LongFront,
                grid: finstack_quant_core::dates::GridMode::EndOfMonth,
                payment_lag_days: 2,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    let sched = b
        .build(None, None)
        .expect("ActActIsma LongFront EOM lagged bond");
    // The two semiannual parents following a long first stub.
    let cfg = [
        Some(d(2025, Month::September, 24)),
        Some(d(2026, Month::March, 25)),
    ];

    // Walk EVERY day across stub, regular, lag, and ex-coupon transitions asserting bit-exactness.
    let mut saw_positive = false;
    let mut saw_negative = false;
    let mut cur = issue - Duration::days(2);
    while cur <= mat + Duration::days(10) {
        let val = assert_accrual_bit_exact(&sched, &cfg, cur);
        if val.amount() > 0.0 {
            saw_positive = true;
        }
        if val.amount() < 0.0 {
            saw_negative = true;
        }
        cur += Duration::days(3);
    }
    assert!(
        saw_positive && saw_negative,
        "must span both cum- and ex-coupon regimes"
    );

    // Verify explicit IcmaGrid & icma_year_fraction agree with emitted regular period.
    let mut pay_dates = sched.coupons().map(|c| c.get_date());
    let first = pay_dates.next().expect("first coupon");
    let second = pay_dates.next().expect("second coupon");
    let coupon_period = icma_coupon_period(
        first,
        second,
        Tenor::semi_annual(),
        StubKind::None,
        finstack_quant_core::dates::GridMode::Natural,
        second,
    )
    .expect("coupon period");
    let grid = IcmaGrid {
        coupon_period,
        anchor: second,
    };
    let yf = icma_year_fraction(
        DayCount::ActActIsma,
        Some(Tenor::semi_annual()),
        Some(grid),
        grid.coupon_period.0,
        grid.coupon_period.1,
    )
    .expect("icma yf");
    assert!((yf - 0.5).abs() < 1e-12);
}

#[test]
fn tier3_float_margin_steps_pik_split_complete_schedule_and_table_roundtrip() {
    let issue = d(2025, Month::January, 1);
    let y1 = d(2026, Month::January, 1);
    let y2 = d(2027, Month::January, 1);
    let mat = d(2028, Month::January, 1);
    let as_of = d(2026, Month::April, 15);

    let market = flat_forward_market("USD-FLOAT", issue, 0.04, DayCount::Act360);
    let base_float = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-FLOAT".into(),
            forward_curve_id: Some(CurveId::new("USD-FLOAT")),
            spread_bp: dec!(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(DayCount::Act360),
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1_000_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .add_principal_event(
            PrincipalEventSpec::new(
                d(2025, Month::April, 1),
                d(2025, Month::April, 1),
                usd_i(200_000),
                usd_i(-200_000),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(400_000),
        })
        .expect("valid amortization")
        .float_margin_steps(&[(y1, dec!(225)), (y2, dec!(300))], base_float)
        .expect("valid float margin steps")
        .payment_splits_until(&[
            (y1, CouponType::Pik),
            (y2, CouponType::split(dec!(0.5)).expect("cash share")),
            (mat, CouponType::Cash),
        ])
        .expect("valid payment split program")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(30),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Integrated,
        })
        .expect("valid fee");
    let raw = b
        .build(Some(&market), Some(issue))
        .expect("multi-piece raw schedule");

    // Mid-life complete_schedule via CashflowProvider::cashflow_schedule.
    let provider = TestScheduleSource { raw };
    let seasoned = provider
        .cashflow_schedule(&market, as_of)
        .expect("complete_schedule mid-life");
    assert_eq!(seasoned.get_opening(), provider.raw.get_opening());
    assert_eq!(seasoned.get_flows(), provider.raw.get_flows());
    assert!(
        seasoned
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Pik)
    );

    // The reporting table carries binary64 cash. The exact original parent
    // rejects that lossy cash on quotation, while JSON preserves its value.
    let tbl = seasoned.to_table(true).expect("to_table(true)");
    assert_eq!(tbl.get_columns().len(), 12);
    let rows = rows_from_schedule_table(&tbl);
    let reported = CashFlowSchedule::from_rows(
        &rows,
        seasoned.get_opening().copied(),
        seasoned.get_meta().clone(),
    )
    .expect("table rows");
    assert!(
        finstack_quant_cashflows::accrual::AccrualIndex::build(&reported, Currency::USD, &[])
            .is_err()
    );
    let wire = serde_json::to_vec(&seasoned).expect("exact schedule wire");
    let rebuilt: CashFlowSchedule =
        serde_json::from_slice(&wire).expect("restore original parents");

    // Outstanding path, dated flows, AccrualIndex, and repayment_life agree across round-trip!
    let path_orig = seasoned.outstanding_by_date().expect("path orig");
    let path_rebuilt = rebuilt.outstanding_by_date().expect("path rebuilt");
    assert_eq!(path_orig.len(), path_rebuilt.len());
    for (o, r) in path_orig.iter().zip(path_rebuilt.iter()) {
        assert_eq!(o.0, r.0);
        assert!((o.1.amount() - r.1.amount()).abs() < 1e-6);
    }

    let cfg = [];
    let acc_orig = assert_accrual_bit_exact(&seasoned, &cfg, d(2026, Month::May, 1));
    let acc_rebuilt = assert_accrual_bit_exact(&rebuilt, &cfg, d(2026, Month::May, 1));
    assert!((acc_orig.amount() - acc_rebuilt.amount()).abs() < 1e-6);

    let extract_repayments = |s: &CashFlowSchedule| {
        s.get_flows()
            .iter()
            .filter(|f| {
                f.get_kind().is_principal_like() && f.get_amount().amount_decimal() > Decimal::ZERO
            })
            .map(|f| (f.get_date(), f.get_amount()))
            .collect::<Vec<_>>()
    };
    let wal_orig = repayment_life(extract_repayments(&seasoned), as_of, Currency::USD, false)
        .expect("wal orig")
        .expect("some");
    let wal_rebuilt = repayment_life(extract_repayments(&rebuilt), as_of, Currency::USD, false)
        .expect("wal rebuilt")
        .expect("some");
    assert!((wal_orig - wal_rebuilt).abs() < 1e-9);
}

#[test]
fn tier3_sculpt_aggregate_floating_fees_balloon_grace_llcr() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2030, Month::January, 1);
    let as_of = d(2025, Month::April, 5);

    // 5Y sloped USD-SOFR-6M forward curve + USD-OIS discount curve + seasoned fixings.
    let fwd = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(issue)
        .day_count(DayCount::Thirty360)
        .index_tenor(Tenor::semi_annual())
        .knots([
            (0.0, 1.0),
            (1.0, 0.9607894391523232),
            (3.0, 0.8737159116880344),
            (5.0, 0.7866278610665534),
            (6.0, 0.7445315874659093),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("6M fwd");
    let ois = DiscountCurve::flat("USD-OIS", issue, 0.042, DayCount::Act365F).expect("OIS");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("fwd")
        .insert(ois)
        .expect("ois")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-6M",
                vec![
                    (d(2024, Month::December, 30), 0.048),
                    (d(2025, Month::April, 1), 0.045),
                ],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );

    // 60 monthly CFADS aggregated into 10 semiannual periods.
    let monthly_cfads = vec![
        (d(2025, Month::February, 1), usd(28.15)),
        (d(2025, Month::March, 1), usd(28.3)),
        (d(2025, Month::April, 1), usd(28.45)),
        (d(2025, Month::May, 1), usd(28.6)),
        (d(2025, Month::June, 1), usd(28.75)),
        (d(2025, Month::July, 1), usd(28.9)),
        (d(2025, Month::August, 1), usd(29.05)),
        (d(2025, Month::September, 1), usd(29.2)),
        (d(2025, Month::October, 1), usd(29.35)),
        (d(2025, Month::November, 1), usd(29.5)),
        (d(2025, Month::December, 1), usd(29.65)),
        (d(2026, Month::January, 1), usd(29.8)),
        (d(2026, Month::February, 1), usd(29.95)),
        (d(2026, Month::March, 1), usd(30.1)),
        (d(2026, Month::April, 1), usd(30.25)),
        (d(2026, Month::May, 1), usd(30.4)),
        (d(2026, Month::June, 1), usd(30.55)),
        (d(2026, Month::July, 1), usd(30.7)),
        (d(2026, Month::August, 1), usd(30.85)),
        (d(2026, Month::September, 1), usd(31.0)),
        (d(2026, Month::October, 1), usd(31.15)),
        (d(2026, Month::November, 1), usd(31.3)),
        (d(2026, Month::December, 1), usd(31.45)),
        (d(2027, Month::January, 1), usd(31.6)),
        (d(2027, Month::February, 1), usd(8.0)),
        (d(2027, Month::March, 1), usd(8.0)),
        (d(2027, Month::April, 1), usd(8.0)),
        (d(2027, Month::May, 1), usd(8.0)),
        (d(2027, Month::June, 1), usd(8.0)),
        (d(2027, Month::July, 1), usd(8.0)),
        (d(2027, Month::August, 1), usd(32.65)),
        (d(2027, Month::September, 1), usd(32.8)),
        (d(2027, Month::October, 1), usd(32.95)),
        (d(2027, Month::November, 1), usd(33.1)),
        (d(2027, Month::December, 1), usd(33.25)),
        (d(2028, Month::January, 1), usd(33.4)),
        (d(2028, Month::February, 1), usd(33.55)),
        (d(2028, Month::March, 1), usd(33.7)),
        (d(2028, Month::April, 1), usd(33.85)),
        (d(2028, Month::May, 1), usd(34.0)),
        (d(2028, Month::June, 1), usd(34.15)),
        (d(2028, Month::July, 1), usd(34.3)),
        (d(2028, Month::August, 1), usd(34.45)),
        (d(2028, Month::September, 1), usd(34.6)),
        (d(2028, Month::October, 1), usd(34.75)),
        (d(2028, Month::November, 1), usd(34.9)),
        (d(2028, Month::December, 1), usd(35.05)),
        (d(2029, Month::January, 1), usd(35.2)),
        (d(2029, Month::February, 1), usd(35.35)),
        (d(2029, Month::March, 1), usd(35.5)),
        (d(2029, Month::April, 1), usd(35.65)),
        (d(2029, Month::May, 1), usd(35.8)),
        (d(2029, Month::June, 1), usd(35.95)),
        (d(2029, Month::July, 1), usd(36.1)),
        (d(2029, Month::August, 1), usd(36.25)),
        (d(2029, Month::September, 1), usd(36.4)),
        (d(2029, Month::October, 1), usd(36.55)),
        (d(2029, Month::November, 1), usd(36.7)),
        (d(2029, Month::December, 1), usd(36.85)),
        (d(2030, Month::January, 1), usd(37.0)),
    ];
    let req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads: monthly_cfads,
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Stepped {
            schedule: vec![(issue, 1.25), (d(2028, Month::January, 2), 1.40)],
        },
        rate: RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-6M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-6M")),
            spread_bp: dec!(200),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints {
            grace_end: Some(d(2026, Month::January, 1)), // first 2 periods IO
            target_balloon: Some(usd(80.0)),
            max_debt: None,
            min_llcr: Some(1.90),
            llcr_discount_curve_id: Some(CurveId::new("USD-OIS")),
            non_negative_principal: true,
        },
        as_of: Some(as_of),
    };

    let res = sculpt_debt(&req, Some(&market)).expect("full cross-feature sculpt");
    assert_eq!(res.periods.len(), 10);
    assert_eq!(res.binding_constraint, SculptingBindingConstraint::MinLlcr);
    assert!((res.llcr.expect("llcr") - 1.90).abs() < 1e-5);
    assert!(res.dscr_uplift_factor > 1.0);
    // External OIS, ACT/365F from origination through each adjusted settlement.
    assert!(
        (res.sized_principal.amount() - 845.1326206704184).abs() < 1e-6,
        "sized {:?}",
        res.sized_principal
    );
    let financing_dates = [
        (d(2025, Month::July, 1), d(2025, Month::July, 1), 171.15),
        (
            d(2026, Month::January, 1),
            d(2026, Month::January, 1),
            176.55,
        ),
        (d(2026, Month::July, 1), d(2026, Month::July, 1), 181.95),
        (
            d(2027, Month::January, 1),
            d(2027, Month::January, 1),
            187.35,
        ),
        (d(2027, Month::July, 1), d(2027, Month::July, 1), 48.0),
        (
            d(2028, Month::January, 1),
            d(2028, Month::January, 3),
            198.15,
        ),
        (d(2028, Month::July, 1), d(2028, Month::July, 3), 203.55),
        (
            d(2029, Month::January, 1),
            d(2029, Month::January, 1),
            208.95,
        ),
        (d(2029, Month::July, 1), d(2029, Month::July, 2), 214.35),
        (
            d(2030, Month::January, 1),
            d(2030, Month::January, 1),
            219.75,
        ),
    ];
    assert_eq!(res.periods.len(), financing_dates.len());
    for (period, (end, payment, cfads)) in res.periods.iter().zip(financing_dates) {
        assert_eq!(period.accrual_end, end);
        assert_eq!(period.payment_date, payment);
        assert!((period.cfads.amount() - cfads).abs() < 1e-8);
    }

    // One 6M observation per coupon. The Dec 30 fixing covers the whole
    // first period, so the intervening April quote has no effect.
    // Independent 60-digit Decimal balance recurrence with QuantLib SOFR
    // spot dates, ACT/360 quotes and 30/360 log-linear projection factors.
    assert!((res.periods[0].effective_rate - 0.068).abs() < 1e-13);
    assert!(
        (res.dscr_uplift_factor - 1.186840508559549).abs() < 1e-6,
        "uplift {}",
        res.dscr_uplift_factor
    );
    // First 2 periods are IO grace.
    assert_eq!(
        res.periods[0].scheduled_principal.amount_decimal(),
        Decimal::ZERO
    );
    assert_eq!(
        res.periods[1].scheduled_principal.amount_decimal(),
        Decimal::ZERO
    );
    assert!((res.periods[9].closing_balance.amount() - 80.0).abs() < 1e-5);

    let table = res.to_table().expect("debt-service table");
    super::support::assert_sculpt_table_matches_periods(&table, &res.periods, "USD");
    res.schedule.validate().expect("sculpted schedule valid");
}

#[test]
fn tier3_merge_schedules_materialize_fixings_aggregate_by_period_and_ladder() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2026, Month::January, 15);
    let old_date = d(2025, Month::January, 10);
    let new_date = d(2025, Month::February, 5);

    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", old_date, 0.045, DayCount::Act360).expect("sofr"))
        .expect("i1")
        .insert(ForwardCurve::flat("USD-SOFR-3M", old_date, 0.047, DayCount::Act360).expect("3m"))
        .expect("i2")
        .insert(ForwardCurve::flat("EUR-ESTR", old_date, 0.030, DayCount::Act360).expect("estr"))
        .expect("i3")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:EUR-ESTR",
                vec![],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        );

    let build_usd_sofr = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: sofr_rate(dec!(100)),
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        b.build(Some(mkt), Some(cutoff)).expect("usd sofr")
    };
    let build_usd_term_split = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(500_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR-3M".into(),
                    forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
                    spread_bp: dec!(150),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: None,
                    reset_lag_days: 2,
                    fixing_calendar_id: Some("usny".into()),
                    compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                    overnight_basis: None,
                    index_day_count: None,
                },
                coupon_type: CouponType::split(dec!(0.6)).expect("cash share"),
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        b.build(Some(mkt), Some(cutoff)).expect("usd term split")
    };
    let build_eur_estr = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(money_dec(dec!(800000), Currency::EUR), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "EUR-ESTR".into(),
                    forward_curve_id: Some(CurveId::new("EUR-ESTR")),
                    spread_bp: dec!(80),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("target2".into()),
                    compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        b.build(Some(mkt), Some(cutoff)).expect("eur estr")
    };

    let s1 = build_usd_sofr(&market, old_date);
    let s2 = build_usd_term_split(&market, old_date);
    let s3 = build_eur_estr(&market, old_date);

    assert!(merge_cashflow_schedules([s1.clone(), s2.clone()]).is_err());
    // Roll all schedules together via materialize_fixings.
    let rolled = roll_fixings(
        &market,
        [&s1, &s2, &s3]
            .into_iter()
            .flat_map(|s| &s.get_meta().projected_fixings),
        old_date,
        new_date,
    )
    .expect("materialize");
    assert!(rolled.get_series("FIXING:USD-SOFR").is_ok());
    assert!(rolled.get_series("FIXING:USD-SOFR-3M").is_ok());
    assert!(rolled.get_series("FIXING:EUR-ESTR").is_ok());

    // Rebuild after roll and reconcile multi-currency aggregate_by_period + single-currency ladder!
    let s1_r = build_usd_sofr(&rolled, new_date);
    let s2_r = build_usd_term_split(&rolled, new_date);
    let s3_r = build_eur_estr(&rolled, new_date);
    let mut all_dated = s1_r.get_settlements(Date::MIN, true).unwrap();
    all_dated.extend(s2_r.get_settlements(Date::MIN, true).unwrap());
    all_dated.extend(
        s3_r.get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .expect("eur dated"),
    );

    let periods: Vec<Period> = (1..=5)
        .map(|idx| {
            let id =
                PeriodId::quarter(2025 + (idx - 1) / 4, ((idx - 1) % 4) as u8 + 1).expect("qid");
            Period::new(
                id,
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                false,
            )
            .expect("canonical period")
        })
        .collect();
    let periods = finstack_quant_core::dates::PeriodPlan::new(
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        periods,
    )
    .expect("quarterly plan");
    let agg = aggregate_by_period(&all_dated, &periods).expect("multi-ccy period agg");

    // Reconcile each bucket once against the native cash on its independently
    // scheduled payment date. Summing already rounded bucket Money can lose
    // digits compared with restoring a single wide total over the entire year.
    assert_eq!(agg.iter().len(), 5);
    for (quarter, date) in [
        (PeriodId::quarter(2025, 1).unwrap(), issue),
        (
            PeriodId::quarter(2025, 2).unwrap(),
            d(2025, Month::April, 15),
        ),
        (
            PeriodId::quarter(2025, 3).unwrap(),
            d(2025, Month::July, 15),
        ),
        (
            PeriodId::quarter(2025, 4).unwrap(),
            d(2025, Month::October, 15),
        ),
        (PeriodId::quarter(2026, 1).unwrap(), mat),
    ] {
        for ccy in [Currency::USD, Currency::EUR] {
            let direct: Vec<_> = all_dated
                .iter()
                .copied()
                .filter(|(payment, amount)| *payment == date && amount.currency() == ccy)
                .collect();
            assert!(!direct.is_empty());
            assert_eq!(
                agg.get_amount(quarter, ccy).unwrap(),
                Some(cash_total(&direct, ccy).expect("one rounded native total"))
            );
        }
    }

    // Single-currency calendar_year_ladder before vs after roll matches closely.
    let ladder_before = s1.calendar_year_ladder().expect("ladder before");
    let ladder_after = s1_r.calendar_year_ladder().expect("ladder after");
    assert_eq!(ladder_before.len(), ladder_after.len());
    for (lb, la) in ladder_before.iter().zip(ladder_after.iter()) {
        assert_eq!(lb.get_year(), la.get_year());
        assert!((lb.get_other_cash().amount() - la.get_other_cash().amount()).abs() < 1e-4);
        assert!((lb.get_principal_cash().amount() - la.get_principal_cash().amount()).abs() < 1e-4);
    }
    let ladder_tbl = calendar_year_ladder_table(&ladder_after).expect("ladder table");
    assert_eq!(ladder_tbl.get_row_count(), ladder_after.len());
}

#[test]
fn tier3_overnight_shift_lockout_simple_avg_fixings_roll_and_accrual_index() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::July, 15);
    let as_of_0 = d(2025, Month::January, 10);
    let as_of_1 = d(2025, Month::February, 20);
    let market = flat_forward_market("USD-SOFR", as_of_0, 0.045, DayCount::Act360).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    );

    let methods = [
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        FloatingLegCompounding::SimpleAverage,
    ];
    let cfg = [];

    for method in methods {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    compounding: method,
                    ..sofr_rate(dec!(75))
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        let s0 = b.build(Some(&market), Some(as_of_0)).expect("s0");
        assert_eq!(s0.get_meta().overnight_coupons.len(), 2);

        let rolled_mat = roll_fixings(&market, &s0.get_meta().projected_fixings, as_of_0, as_of_1)
            .expect("materialize");
        {
            let rolled = &rolled_mat;
            let s1 = b.build(Some(rolled), Some(as_of_1)).expect("s1");
            assert_eq!(s1.get_meta().overnight_coupons.len(), 2);
            assert_eq!(s0.coupons().count(), 2);
            assert_eq!(s1.coupons().count(), 2);
            for (c0, c1) in s0.coupons().zip(s1.coupons()) {
                assert_eq!(c0.get_date(), c1.get_date());
                assert!(
                    (c0.get_amount().amount() - c1.get_amount().amount()).abs() < 1e-5,
                    "method {method:?} coupon drift across roll"
                );
            }
            // Verify AccrualIndex bit-exactness across 20 interior dates.
            for step in 0..20 {
                let q = issue + Duration::days(step * 9);
                let _ = assert_accrual_bit_exact(&s1, &cfg, q);
            }
        }
    }
}

#[test]
fn tier3_ddtl_prepayment_orders_with_level_payment_weighted_and_undrawn_fees() {
    let issue = d(2025, Month::January, 1);
    let draw1 = d(2025, Month::April, 1);
    let draw2 = d(2025, Month::July, 1);
    let prepay = d(2026, Month::April, 1);
    let mat = d(2029, Month::January, 1);

    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.065),
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    };

    for order in [
        PrepaymentApplicationOrder::InverseOrder,
        PrepaymentApplicationOrder::ProRata,
        PrepaymentApplicationOrder::ForwardOrder,
    ] {
        for amort in [
            AmortizationSpec::LevelPayment {
                start: Some(d(2026, Month::January, 1)),
                end: None,
                final_notional: None,
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            },
            AmortizationSpec::WeightedSchedule {
                start: Some(d(2026, Month::January, 1)),
                end: None,
                weights: vec![1.0, 1.0, 2.0, 2.0, 3.0, 3.0],
                final_notional: Some(usd_i(0)),
            },
        ] {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(Money::zero(Currency::USD), issue, issue, mat)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .prepayment_application_order(order)
                .expect("valid prepayment application order")
                .amortization(amort)
                .expect("valid amortization")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        draw1,
                        draw1,
                        usd_i(400_000),
                        usd_i(-400_000),
                        CFKind::Notional,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        draw2,
                        draw2,
                        usd_i(600_000),
                        usd_i(-600_000),
                        CFKind::Notional,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        prepay,
                        prepay,
                        usd_i(-250_000),
                        usd_i(250_000),
                        CFKind::PrePayment,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .fixed_cf(fixed_spec.clone())
                .expect("valid fixed cf")
                .fee(FeeSpec::PeriodicBp {
                    base: FeeBase::Undrawn {
                        commitment: usd_i(1_000_000),
                    },
                    bp: dec!(40),
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Thirty360,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: "weekends_only".into(),
                    stub: StubKind::None,
                    accrual_basis: FeeAccrualBasis::Integrated,
                })
                .expect("valid fee");
            let sched = b.build(None, None).expect("DDTL schedule");
            sched.validate().expect("valid DDTL");

            // Exact principal conservation: total draws (1_000_000) == total repayments (1_000_000).
            let repaid: Decimal = aggregate_usd(
                sched
                    .get_flows()
                    .iter()
                    .filter(|f| {
                        f.get_kind().is_principal_like()
                            && f.get_amount().amount_decimal() > Decimal::ZERO
                    })
                    .map(|f| (f.get_date(), f.get_amount())),
            );
            assert_eq!(repaid, dec!(1000000));

            let path = sched.outstanding_by_date().expect("path");
            let path_dates: Vec<Date> = path.iter().map(|(dt, _)| *dt).collect();
            let at_dates = sched.outstanding_at_dates(&path_dates).expect("at_dates");
            assert_eq!(at_dates.len(), path.len());
            for ((_, p_bal), a_bal) in path.iter().zip(at_dates.iter()) {
                assert_eq!(p_bal.amount_decimal(), a_bal.amount_decimal());
            }
            let extract_rep = |s: &CashFlowSchedule| {
                s.get_flows()
                    .iter()
                    .filter(|f| {
                        f.get_kind().is_principal_like()
                            && f.get_amount().amount_decimal() > Decimal::ZERO
                    })
                    .map(|f| (f.get_date(), f.get_amount()))
                    .collect::<Vec<_>>()
            };
            let wal_t0 = repayment_life(extract_rep(&sched), issue, Currency::USD, false)
                .expect("wal0")
                .expect("some");
            let mid = d(2026, Month::July, 15);
            let provider = TestScheduleSource { raw: sched };
            let seasoned = provider
                .cashflow_schedule(&MarketContext::new(), mid)
                .expect("seasoned DDTL");
            let wal_mid = repayment_life(extract_rep(&seasoned), mid, Currency::USD, false)
                .expect("wal mid")
                .expect("some");
            assert!(
                wal_mid < wal_t0,
                "seasoned WAL ({wal_mid}) must be shorter than origination ({wal_t0})"
            );
        }
    }
}

#[test]
fn tier3_json_spec_fixed_to_float_split_prepayment_and_table_lifecycle() {
    // Zero-lag Term SOFR must fix on the unadjusted anniversary. Jan 6 is
    // open in 2027 and 2028, while final payment rolls from Saturday in 2029.
    let issue = d(2025, Month::January, 6);
    let switch = d(2027, Month::January, 6);
    let mat = d(2029, Month::January, 6);
    let as_of = d(2025, Month::January, 6);
    let market = flat_forward_market("USD-SOFR-6M", issue, 0.042, DayCount::Act360);

    let spec =
        CashflowScheduleBuildSpec::new(finstack_quant_cashflows::CashflowScheduleBuildInput {
            notional: Notional {
                opening_date: issue,
                initial: usd_i(1_000_000),
                amort: AmortizationSpec::LinearTo {
                    final_notional: usd_i(200_000),
                },
            },
            issue_date: issue,
            maturity: mat,
            coupon_program: vec![CouponLegSpec::FixedToFloat {
                switch,
                fixed: FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: annual_30360(),
                },
                floating: FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: "USD-SOFR-6M".into(),
                        forward_curve_id: Some(CurveId::new("USD-SOFR-6M")),
                        spread_bp: dec!(175),
                        gearing: Decimal::ONE,
                        gearing_includes_spread: true,
                        index_floor_bp: Some(Decimal::ZERO),
                        all_in_floor_bp: None,
                        all_in_cap_bp: None,
                        index_cap_bp: None,
                        overnight_index_constraints: None,
                        reset_lag_days: 0,
                        fixing_calendar_id: None,
                        compounding:
                            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                        overnight_basis: None,
                        index_day_count: None,
                    },
                    coupon_type: CouponType::Cash,
                    schedule: ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: Tenor::annual(),
                            day_count: DayCount::Act360,
                            business_day_convention: BusinessDayConvention::ModifiedFollowing,
                            calendar_id: Some("usny".into()),
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("valid schedule conventions"),
                },
            }],
            payment_program: vec![PaymentProgramSpec::Program {
                steps: vec![
                    PaymentStepSpec {
                        until: switch,
                        split: CouponType::split(dec!(0.5)).expect("cash share"),
                    },
                    PaymentStepSpec {
                        until: mat,
                        split: CouponType::Cash,
                    },
                ],
            }],
            fees: vec![FeeSpec::PeriodicBp {
                base: FeeBase::Undrawn {
                    commitment: usd_i(1_500_000),
                },
                bp: dec!(25),
                frequency: Tenor::annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                accrual_basis: FeeAccrualBasis::Opening,
            }],
            principal_events: vec![
                PrincipalEventSpec::new(
                    d(2026, Month::July, 1),
                    d(2026, Month::July, 1),
                    usd_i(-150_000),
                    usd_i(150_000),
                    CFKind::PrePayment,
                )
                .expect("valid principal event")
                .with_application_order(Some(PrepaymentApplicationOrder::ProRata))
                .expect("prepayment allocation"),
            ],
            principal_exchange: PrincipalExchange::InitialAndFinal,
            prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
            as_of: Some(as_of),
        })
        .expect("valid cashflow program");

    // Round-trip spec JSON & confirm canonical snake_case day counts.
    let spec_json = serde_json::to_string(&spec).expect("serialize spec");
    assert!(spec_json.contains("\"30_360\""));
    assert!(spec_json.contains("\"act_360\""));
    let parsed_spec: CashflowScheduleBuildSpec =
        serde_json::from_str(&spec_json).expect("deserialize spec");
    let sched = parsed_spec.build(Some(&market), None).expect("build");

    // Round-trip CashFlowSchedule JSON serde.
    let sched_json = serde_json::to_string(&sched).expect("serialize schedule");
    let sched_back: CashFlowSchedule = serde_json::from_str(&sched_json).expect("deserialize");
    assert_eq!(sched_back.get_flows().len(), sched.get_flows().len());

    // Modified Following moves final cash beyond the last covered
    // economic principal date. Only the cash projection is available.
    assert!(sched.to_table(true).is_err());
    let tbl = sched.to_table(false).expect("settlement table");
    let rows = rows_from_schedule_table(&tbl);
    let from_tbl = CashFlowSchedule::from_rows(
        &rows,
        sched.get_opening().copied(),
        sched.get_meta().clone(),
    )
    .expect("from_rows");

    // DatedFlowJson round-trip on dated_flows().
    let dated = from_tbl
        .get_settlements(finstack_quant_core::dates::Date::MIN, true)
        .expect("dated");
    let dtos: Vec<DatedFlowJson> = dated.iter().copied().map(DatedFlowJson::from).collect();
    let dto_wire = serde_json::to_string(&dtos).expect("dto json");
    let dtos_back: Vec<DatedFlowJson> = serde_json::from_str(&dto_wire).expect("dto back");
    let pairs_back: Vec<(Date, Money)> = dtos_back.into_iter().map(Into::into).collect();
    assert_eq!(pairs_back, dated);

    // Require exact WAL preservation under both serialization paths.
    let life = |schedule: &CashFlowSchedule| {
        let rep = schedule
            .get_flows()
            .iter()
            .filter(|f| {
                f.get_kind().is_principal_like() && f.get_amount().amount_decimal() > Decimal::ZERO
            })
            .map(|f| (f.get_date(), f.get_amount()));
        repayment_life(rep, issue, Currency::USD, false)
            .expect("wal")
            .expect("repayments")
    };
    let wal = life(&sched);
    assert_eq!(life(&sched_back).to_bits(), wal.to_bits());
    assert_eq!(life(&from_tbl).to_bits(), wal.to_bits());
    let ladder = sched.calendar_year_ladder().expect("ladder");
    let ladder_tbl = calendar_year_ladder_table(&ladder).expect("ladder table");
    assert_eq!(ladder_tbl.get_columns().len(), 4);
    assert!(ladder_tbl.get_row_count() >= 4);
}
