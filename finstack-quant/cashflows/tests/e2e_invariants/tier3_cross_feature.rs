//! Tier 3 cross-feature pairwise and multi-feature combination tests (8 tests).

use finstack_quant_cashflows::accrual::{AccrualConfig, ExCouponRule};
use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, aggregate_cashflows_checked, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    LevelPaymentResetPolicy, Notional, OvernightIndexConstraintApplication,
    PrepaymentApplicationOrder, PrincipalEventSpec, PrincipalExchange, RateSpec, RollRule,
    ScheduleParams, icma_reference_period, icma_year_fraction, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::{materialize_fixings, project_fixings};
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
    TestScheduleSource, annual_30360, assert_accrual_bit_exact, d, exact_repayment_life_oracle,
    flat_forward_market, money_dec, quarterly_act360, rows_from_schedule_table, usd, usd_i,
};

#[test]
fn tier3_level_payment_with_floating_term_and_overnight_resets() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2027, Month::January, 1);
    let old_date = d(2025, Month::January, 15);
    let new_date = d(2025, Month::March, 15);

    // Upward-sloping 3M term curve + steep overnight SOFR curve + historical fixings.
    let fwd_3m = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (0.5, (-0.015_f64).exp()),
            (1.0, (-0.035_f64).exp()),
            (1.5, (-0.10_f64).exp()),
            (2.0, (-0.22_f64).exp()),
            (2.5, (-0.34_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("3M fwd");
    let fwd_sofr = ForwardCurve::flat("USD-SOFR", issue, 0.045, DayCount::Act360).expect("sofr");

    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr cal");
    let mut sofr_hist = Vec::new();
    let mut cur = d(2024, Month::December, 20);
    // Seed only observations published strictly before old_date = 2025-01-15 (T+1 pub -> value_date <= 2025-01-13).
    while cur <= d(2025, Month::January, 13) {
        if sofr_cal.is_business_day(cur).expect("sofr biz day") {
            sofr_hist.push((cur, 0.046));
        }
        cur += Duration::days(1);
    }
    let market = MarketContext::new()
        .insert(fwd_3m)
        .expect("insert 3m")
        .insert(fwd_sofr)
        .expect("insert sofr")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(d(2025, Month::January, 2), 0.030)],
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
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: dec!(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: Some(Tenor::quarterly()),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny".into(),
            ..quarterly_act360()
        },
    };

    // Exact analytical level-payment solver matching active_rates slice (tail synthetic periods).
    let solve_lp_oracle = |bal: f64, pairs: &[(f64, f64)], tail: usize, hold_first: bool| -> f64 {
        let mut d_k = 1.0_f64;
        let mut sum_d = 0.0_f64;
        for &(r, yf) in pairs {
            let eff_r = if hold_first { pairs[0].0 } else { r };
            d_k /= 1.0 + eff_r * yf;
            sum_d += d_k;
        }
        if tail > 0 {
            let (last_r, last_yf) = *pairs.last().expect("last");
            let eff_r = if hold_first { pairs[0].0 } else { last_r };
            let u = 1.0 / (1.0 + eff_r * last_yf);
            sum_d += d_k * u * (1.0 - u.powi(tail as i32)) / (1.0 - u);
        }
        bal / sum_d
    };

    // Exercise all 3 LevelPayment reset policies with term floating + periodic fee.
    for policy in [
        LevelPaymentResetPolicy::ReamortizeOnReset,
        LevelPaymentResetPolicy::FixedPaymentCapZero,
        LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(500_000), issue, mat)
            .amortization(AmortizationSpec::LevelPayment {
                start: Some(d(2025, Month::April, 1)),
                end: None,
                final_notional: None,
                amortization_periods: Some(40),
                reset_policy: policy,
            })
            .floating_cf(term_spec.clone())
            .fee(FeeSpec::PeriodicBp {
                base: FeeBase::Drawn,
                bp: dec!(25),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                accrual_basis: FeeAccrualBasis::PointInTime,
            });
        let sched = b
            .build_as_of(&market, old_date)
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

        // Guard M4 B1 active_rates alignment (start: Some(Apr 1) excludes period 0!):
        // 1. ZERO amortization on 2025-04-01.
        assert!(
            sched
                .get_flows()
                .iter()
                .all(|f| !(f.get_kind() == CFKind::Amortization
                    && f.get_balance_date() == Some(d(2025, Month::April, 1)))),
            "policy {policy:?}: start=Apr 1 must emit ZERO amortization on 2025-04-01"
        );
        // 2. First active amortization on 2025-07-01 MUST match oracle solved from projected_rates[1..]
        //    and DIFFER materially from a buggy shifted projected_rates[0..7]!
        let coupons: Vec<_> = sched.coupons().collect();
        assert_eq!(coupons.len(), 8);
        let rate_yf_all: Vec<(f64, f64)> = coupons
            .iter()
            .map(|c| (c.get_rate().expect("rate"), c.get_accrual_factor()))
            .collect();
        // Floating ARM LevelPayment always holds the active period's reset rate flat across remaining periods.
        let expected_pmt = solve_lp_oracle(500_000.0, &rate_yf_all[1..], 33, true);
        let shifted_wrong_pmt = solve_lp_oracle(500_000.0, &rate_yf_all[..7], 33, true);
        assert!(
            (expected_pmt - shifted_wrong_pmt).abs() > 10.0,
            "oracle rates[1..] ({expected_pmt}) must diverge from buggy shifted rates[0..7] ({shifted_wrong_pmt})"
        );
        let jul1_amort = sched
            .get_flows()
            .iter()
            .find(|f| {
                f.get_kind() == CFKind::Amortization
                    && f.get_balance_date() == Some(d(2025, Month::July, 1))
            })
            .expect("first active amortization on 2025-07-01");
        let got_jul1_pmt = coupons[1].get_amount().amount() + jul1_amort.get_amount().amount();
        assert!(
            (got_jul1_pmt - expected_pmt).abs() < 1e-2,
            "policy {policy:?} Jul 1 PMT {got_jul1_pmt} != rates[1..] oracle {expected_pmt}"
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
    // ReamortizeOnReset + materialize_fixings stability + exact rates[1..] oracle check!
    let fwd_sofr_steep = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.25, (-0.005_f64).exp()), // ~2% in Q1
            (0.50, (-0.025_f64).exp()), // ~8% in Q2
            (1.00, (-0.065_f64).exp()),
            (2.00, (-0.145_f64).exp()),
            (2.50, (-0.185_f64).exp()),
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
        .principal(usd_i(500_000), issue, mat)
        .amortization(AmortizationSpec::LevelPayment {
            start: Some(d(2025, Month::April, 1)),
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 }),
                ..FloatingRateSpec::sofr(dec!(125))
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        });
    let s_ov_before = b_ov
        .build_as_of(&ov_market, old_date)
        .expect("overnight level payment before roll");
    // Verify ZERO amortization on Apr 1 and exact rates[1..] oracle on Jul 1!
    assert!(
        s_ov_before
            .get_flows()
            .iter()
            .all(|f| !(f.get_kind() == CFKind::Amortization
                && f.get_balance_date() == Some(d(2025, Month::April, 1))))
    );
    let ov_coupons: Vec<_> = s_ov_before.coupons().collect();
    assert_eq!(ov_coupons.len(), 8);
    let ov_rate_yf: Vec<(f64, f64)> = ov_coupons
        .iter()
        .map(|c| (c.get_rate().expect("ov rate"), c.get_accrual_factor()))
        .collect();
    let ov_exp_pmt = solve_lp_oracle(500_000.0, &ov_rate_yf[1..], 0, true);
    let ov_shifted_pmt = solve_lp_oracle(500_000.0, &ov_rate_yf[..7], 0, true);
    assert!(
        (ov_exp_pmt - ov_shifted_pmt).abs() > 100.0,
        "overnight rates[1..] ({ov_exp_pmt}) must diverge from buggy shifted rates[0..7] ({ov_shifted_pmt})"
    );
    let ov_jul1_amort = s_ov_before
        .get_flows()
        .iter()
        .find(|f| {
            f.get_kind() == CFKind::Amortization
                && f.get_balance_date() == Some(d(2025, Month::July, 1))
        })
        .expect("overnight Jul 1 amort");
    let got_ov_jul1_pmt = ov_coupons[1].get_amount().amount() + ov_jul1_amort.get_amount().amount();
    assert!(
        (got_ov_jul1_pmt - ov_exp_pmt).abs() < 1e-2,
        "overnight Jul 1 PMT {got_ov_jul1_pmt} != rates[1..] oracle {ov_exp_pmt}"
    );

    let rolled = materialize_fixings(&ov_market, [&s_ov_before], old_date, new_date)
        .expect("materialize overnight fixings");
    let s_ov_after = b_ov
        .build_as_of(&rolled, new_date)
        .expect("overnight level payment after roll");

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
        .principal(usd_i(1_000_000), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.055),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "gblo".into(),
                stub: StubKind::LongFront,
                end_of_month: true,
                payment_lag_days: 2,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let sched = b.build(None).expect("ActActIsma LongFront EOM lagged bond");
    let cfg = AccrualConfig {
        ex_coupon: Some(ExCouponRule {
            days_before_coupon: 6,
            calendar_id: Some("gblo".into()),
        }),
        frequency: Some(Tenor::semi_annual()),
    };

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

    // Verify icma_reference_period & icma_year_fraction agree with emitted regular period.
    let pay_dates: Vec<Date> = sched.coupons().map(|c| c.get_date()).collect();
    let ref_p = icma_reference_period(
        DayCount::ActActIsma,
        Tenor::semi_annual(),
        pay_dates,
        d(2025, Month::December, 15),
    )
    .expect("reference period");
    let yf = icma_year_fraction(
        DayCount::ActActIsma,
        Some(Tenor::semi_annual()),
        Some(ref_p),
        ref_p.0,
        ref_p.1,
    )
    .expect("icma yf");
    assert!((yf - 0.5).abs() < 1e-12);
}

#[test]
fn tier3_float_margin_steps_pik_split_normalize_public_and_table_roundtrip() {
    let issue = d(2025, Month::January, 1);
    let y1 = d(2026, Month::January, 1);
    let y2 = d(2027, Month::January, 1);
    let mat = d(2028, Month::January, 1);
    let as_of = d(2026, Month::April, 15);

    let market = flat_forward_market("USD-FLOAT", issue, 0.04, DayCount::Act360);
    let base_float = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-FLOAT".into(),
            forward_curve_id: CurveId::new("USD-FLOAT"),
            spread_bp: dec!(150),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::semi_annual(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1_000_000), issue, mat)
        .add_principal_event(PrincipalEventSpec::new(
            d(2025, Month::April, 1),
            d(2025, Month::April, 1),
            usd_i(200_000),
            CFKind::Notional,
        ))
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(400_000),
        })
        .float_margin_steps(&[(y1, dec!(225)), (y2, dec!(300))], base_float)
        .payment_split_program(&[
            (y1, CouponType::Pik),
            (
                y2,
                CouponType::Split {
                    cash_fraction: dec!(0.5),
                    pik_fraction: dec!(0.5),
                },
            ),
            (mat, CouponType::Cash),
        ])
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(30),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        });
    let raw = b.build(Some(&market)).expect("multi-piece raw schedule");

    // Mid-life normalize_public via CashflowProvider::cashflow_schedule.
    let provider = TestScheduleSource { raw };
    let seasoned = provider
        .cashflow_schedule(&market, as_of)
        .expect("normalize_public mid-life");
    assert_eq!(seasoned.get_notional().amort, AmortizationSpec::None);
    assert!(seasoned.get_flows().iter().all(|f| f.get_date() >= as_of));
    assert!(
        seasoned
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Pik)
    );

    // Table export + CashFlowSchedule::from_rows round-trip!
    let tbl = seasoned.to_table(true).expect("to_table(true)");
    assert_eq!(tbl.columns.len(), 11);
    let rows = rows_from_schedule_table(&tbl);
    let rebuilt = CashFlowSchedule::from_rows(
        &rows,
        seasoned.get_notional().clone(),
        seasoned.get_day_count(),
        seasoned.get_meta().clone(),
    )
    .expect("from_rows roundtrip");

    // Outstanding path, dated flows, AccrualIndex, and repayment_life agree across round-trip!
    let path_orig = seasoned.outstanding_by_date().expect("path orig");
    let path_rebuilt = rebuilt.outstanding_by_date().expect("path rebuilt");
    assert_eq!(path_orig.len(), path_rebuilt.len());
    for (o, r) in path_orig.iter().zip(path_rebuilt.iter()) {
        assert_eq!(o.0, r.0);
        assert!((o.1.amount() - r.1.amount()).abs() < 1e-6);
    }

    let cfg = AccrualConfig::default();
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
fn tier3_sculpt_aggregate_floating_fees_balloon_grace_llcr_brent() {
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
            (1.0, (-0.040_f64).exp()),
            (3.0, (-0.135_f64).exp()),
            (5.0, (-0.240_f64).exp()),
            (6.0, (-0.295_f64).exp()),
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
                    (d(2025, Month::January, 2), 0.048),
                    (d(2025, Month::April, 1), 0.045),
                ],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );

    // 60 monthly CFADS aggregated into 10 semiannual periods.
    let mut monthly_cfads = Vec::with_capacity(60);
    for m in 1..=60 {
        let y = 2025 + (m / 12);
        let mo = Month::try_from((m % 12) as u8 + 1).expect("month");
        let amt = if (25..=30).contains(&m) {
            8.0 // Mid-life maintenance dip
        } else {
            28.0 + (m as f64) * 0.15
        };
        monthly_cfads.push((d(y, mo, 1), usd(amt)));
    }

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
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            spread_bp: dec!(200),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            index_tenor: Some(Tenor::semi_annual()),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule: ScheduleParams::semiannual_30360(),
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
    let naive = res.unconstrained_principal.amount() / res.sized_principal.amount();
    assert!(
        (res.dscr_uplift_factor - naive).abs() > 1e-3,
        "Brent uplift expected"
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

    let table = res.to_table().expect("15-col table");
    assert_eq!(table.columns.len(), 15);
    assert_eq!(table.row_count, 10);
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
        .expect("i3");

    let build_usd_sofr = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000_000), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec::sofr(dec!(100)),
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        b.build_as_of(mkt, cutoff).expect("usd sofr")
    };
    let build_usd_term_split = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(500_000), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR-3M".into(),
                    forward_curve_id: CurveId::new("USD-SOFR-3M"),
                    spread_bp: dec!(150),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: Some(Tenor::quarterly()),
                    reset_lag_days: 2,
                    fixing_calendar_id: Some("usny".into()),
                    compounding: None,
                    overnight_basis: None,
                    index_day_count: None,
                },
                coupon_type: CouponType::Split {
                    cash_fraction: dec!(0.6),
                    pik_fraction: dec!(0.4),
                },
                schedule: quarterly_act360(),
            });
        b.build_as_of(mkt, cutoff).expect("usd term split")
    };
    let build_eur_estr = |mkt: &MarketContext, cutoff: Date| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(money_dec(dec!(800000), Currency::EUR), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "EUR-ESTR".into(),
                    forward_curve_id: CurveId::new("EUR-ESTR"),
                    spread_bp: dec!(80),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("target2".into()),
                    compounding: Some(FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 2,
                    }),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        b.build_as_of(mkt, cutoff).expect("eur estr")
    };

    let s1 = build_usd_sofr(&market, old_date);
    let s2 = build_usd_term_split(&market, old_date);
    let s3 = build_eur_estr(&market, old_date);

    // Merge the two USD schedules -> retains overnight_coupons & normalized projected_fixings.
    let merged_usd = merge_cashflow_schedules(
        [s1, s2],
        Notional::par(1_500_000.0, Currency::USD).expect("combined initial"),
        DayCount::Act360,
    )
    .expect("merge USD schedules");
    assert!(!merged_usd.get_meta().overnight_coupons.is_empty());
    assert!(!merged_usd.get_meta().projected_fixings.is_empty());

    // Roll all schedules together via materialize_fixings.
    let rolled =
        materialize_fixings(&market, [&merged_usd, &s3], old_date, new_date).expect("materialize");
    assert!(rolled.get_series("FIXING:USD-SOFR").is_ok());
    assert!(rolled.get_series("FIXING:USD-SOFR-3M").is_ok());
    assert!(rolled.get_series("FIXING:EUR-ESTR").is_ok());

    // Rebuild after roll and reconcile multi-currency aggregate_by_period + single-currency ladder!
    let s1_r = build_usd_sofr(&rolled, new_date);
    let s2_r = build_usd_term_split(&rolled, new_date);
    let s3_r = build_eur_estr(&rolled, new_date);
    let merged_usd_r = merge_cashflow_schedules(
        [s1_r, s2_r],
        Notional::par(1_500_000.0, Currency::USD).expect("combined initial"),
        DayCount::Act360,
    )
    .expect("merge USD rebuilt");

    let mut all_dated = merged_usd_r.dated_flows().expect("usd dated");
    all_dated.extend(s3_r.dated_flows().expect("eur dated"));

    let periods: Vec<Period> = (1..=5)
        .map(|idx| {
            let id =
                PeriodId::quarter(2025 + (idx - 1) / 4, ((idx - 1) % 4) as u8 + 1).expect("qid");
            let (start, end) = id.bounds().expect("bounds");
            Period {
                id,
                start,
                end,
                is_actual: false,
            }
        })
        .collect();
    let agg = aggregate_by_period(&all_dated, &periods).expect("multi-ccy period agg");

    for ccy in [Currency::USD, Currency::EUR] {
        let direct: Vec<_> = all_dated
            .iter()
            .copied()
            .filter(|(_, m)| m.currency() == ccy)
            .collect();
        let total_direct = aggregate_cashflows_checked(&direct, ccy).expect("direct total");
        let bucket_pairs: Vec<_> = agg
            .iter()
            .filter_map(|(_, map)| map.get(&ccy).copied().map(|m| (issue, m)))
            .collect();
        let total_buckets = aggregate_cashflows_checked(&bucket_pairs, ccy).expect("bucket total");
        assert_eq!(
            total_direct.amount_decimal(),
            total_buckets.amount_decimal()
        );
    }

    // Single-currency calendar_year_ladder before vs after roll matches closely.
    let pvs_before: Vec<f64> = merged_usd
        .get_flows()
        .iter()
        .map(|f| f.get_amount().amount())
        .collect();
    let pvs_after: Vec<f64> = merged_usd_r
        .get_flows()
        .iter()
        .map(|f| f.get_amount().amount())
        .collect();
    let ladder_before = merged_usd
        .calendar_year_ladder(&pvs_before)
        .expect("ladder before");
    let ladder_after = merged_usd_r
        .calendar_year_ladder(&pvs_after)
        .expect("ladder after");
    assert_eq!(ladder_before.len(), ladder_after.len());
    for (lb, la) in ladder_before.iter().zip(ladder_after.iter()) {
        assert_eq!(lb.year, la.year);
        assert!((lb.non_principal - la.non_principal).abs() < 1e-4);
        assert!((lb.principal - la.principal).abs() < 1e-4);
    }
    let ladder_tbl = merged_usd_r
        .calendar_year_ladder_table(&pvs_after)
        .expect("ladder table");
    assert_eq!(ladder_tbl.row_count, ladder_after.len());
}

#[test]
fn tier3_overnight_shift_lockout_simple_avg_fixings_roll_and_accrual_index() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::July, 15);
    let as_of_0 = d(2025, Month::January, 10);
    let as_of_1 = d(2025, Month::February, 20);
    let market = flat_forward_market("USD-SOFR", as_of_0, 0.045, DayCount::Act360);

    let methods = [
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        FloatingLegCompounding::SimpleAverage,
    ];
    let cfg = AccrualConfig::default();

    for method in methods {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000_000), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    compounding: Some(method),
                    ..FloatingRateSpec::sofr(dec!(75))
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        let s0 = b.build_as_of(&market, as_of_0).expect("s0");
        assert_eq!(s0.get_meta().overnight_coupons.len(), 2);

        let rolled_mat =
            materialize_fixings(&market, [&s0], as_of_0, as_of_1).expect("materialize");
        let rolled_proj = project_fixings(&market, &s0, as_of_0, as_of_1).expect("project");

        for rolled in [&rolled_mat, &rolled_proj] {
            let s1 = b.build_as_of(rolled, as_of_1).expect("s1");
            assert_eq!(s1.get_meta().overnight_coupons.len(), 2);
            for (c0, c1) in s0.coupons().zip(s1.coupons()) {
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
        schedule: ScheduleParams {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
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
                .principal(Money::zero(Currency::USD), issue, mat)
                .prepayment_application_order(order)
                .amortization(amort)
                .add_principal_event(PrincipalEventSpec::new(
                    draw1,
                    draw1,
                    usd_i(400_000),
                    CFKind::Notional,
                ))
                .add_principal_event(PrincipalEventSpec::new(
                    draw2,
                    draw2,
                    usd_i(600_000),
                    CFKind::Notional,
                ))
                .add_principal_event(PrincipalEventSpec {
                    date: prepay,
                    payment_date: prepay,
                    delta: usd_i(-250_000),
                    cash: None,
                    kind: CFKind::PrePayment,
                    cap_to_outstanding: true,
                    application_order: None,
                })
                .fixed_cf(fixed_spec.clone())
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
                    accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
                });
            let sched = b.build(None).expect("DDTL schedule");
            sched.validate().expect("valid DDTL");

            // Exact principal conservation: total draws (1_000_000) == total repayments (1_000_000).
            let repaid: Decimal = sched
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind().is_principal_like()
                        && f.get_amount().amount_decimal() > Decimal::ZERO
                })
                .map(|f| f.get_amount().amount_decimal())
                .sum();
            assert_eq!(repaid, dec!(1000000));

            let path = sched.outstanding_by_date().expect("path");
            let path_dates: Vec<Date> = path.iter().map(|(dt, _)| *dt).collect();
            let at_dates = sched.outstanding_at_dates(&path_dates).expect("at_dates");
            for ((_, p_bal), a_bal) in path.iter().zip(at_dates.iter()) {
                assert_eq!(p_bal.amount_decimal(), a_bal.amount_decimal());
            }
            assert_eq!(
                sched.balances_by_flow().expect("bbf").len(),
                sched.get_flows().len()
            );

            // Mid-life normalize_public strictly shortens remaining repayment_life!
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
    let issue = d(2025, Month::January, 1);
    let switch = d(2027, Month::January, 1);
    let mat = d(2029, Month::January, 1);
    let as_of = d(2025, Month::January, 1);
    let market = flat_forward_market("USD-SOFR-6M", issue, 0.042, DayCount::Act360);

    let spec = CashflowScheduleBuildSpec {
        notional: Notional {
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
                    forward_curve_id: CurveId::new("USD-SOFR-6M"),
                    spread_bp: dec!(175),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: Some(Decimal::ZERO),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                    reset_frequency: Tenor::annual(),
                    index_tenor: Some(Tenor::semi_annual()),
                    reset_lag_days: 0,
                    fixing_calendar_id: None,
                    compounding: None,
                    overnight_basis: None,
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: ScheduleParams {
                    frequency: Tenor::annual(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: "usny".into(),
                    stub: StubKind::None,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
            },
        }],
        payment_program: vec![PaymentProgramSpec::Program {
            steps: vec![
                PaymentStepSpec {
                    date: switch,
                    split: CouponType::Split {
                        cash_fraction: dec!(0.5),
                        pik_fraction: dec!(0.5),
                    },
                },
                PaymentStepSpec {
                    date: mat,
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
            accrual_basis: FeeAccrualBasis::PointInTime,
        }],
        principal_events: vec![PrincipalEventSpec {
            date: d(2026, Month::July, 1),
            payment_date: d(2026, Month::July, 1),
            delta: usd_i(-150_000),
            cash: None,
            kind: CFKind::PrePayment,
            cap_to_outstanding: false,
            application_order: Some(PrepaymentApplicationOrder::ProRata),
        }],
        principal_exchange: PrincipalExchange::InitialAndFinal,
        prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
        as_of: Some(as_of),
    };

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

    // Round-trip via to_table(true) -> from_rows.
    let tbl = sched.to_table(true).expect("to_table(true)");
    let rows = rows_from_schedule_table(&tbl);
    let from_tbl = CashFlowSchedule::from_rows(
        &rows,
        sched.get_notional().clone(),
        sched.get_day_count(),
        sched.get_meta().clone(),
    )
    .expect("from_rows");

    // DatedFlowJson round-trip on dated_flows().
    let dated = from_tbl.dated_flows().expect("dated");
    let dtos: Vec<DatedFlowJson> = dated.iter().copied().map(DatedFlowJson::from).collect();
    let dto_wire = serde_json::to_string(&dtos).expect("dto json");
    let dtos_back: Vec<DatedFlowJson> = serde_json::from_str(&dto_wire).expect("dto back");
    let pairs_back: Vec<(Date, Money)> = dtos_back.into_iter().map(Into::into).collect();
    assert_eq!(pairs_back, dated);

    // Verify repayment_life matches exact BigRational oracle & calendar_year_ladder_table succeeds.
    let rep: Vec<(Date, Money)> = sched
        .get_flows()
        .iter()
        .filter(|f| {
            f.get_kind().is_principal_like() && f.get_amount().amount_decimal() > Decimal::ZERO
        })
        .map(|f| (f.get_date(), f.get_amount()))
        .collect();
    let wal = repayment_life(rep.iter().copied(), issue, Currency::USD, false).expect("wal");
    assert_eq!(
        wal.map(f64::to_bits),
        exact_repayment_life_oracle(&rep, issue, false).map(f64::to_bits)
    );
    let pvs: Vec<f64> = sched
        .get_flows()
        .iter()
        .map(|f| f.get_amount().amount())
        .collect();
    let ladder_tbl = sched
        .calendar_year_ladder_table(&pvs)
        .expect("ladder table");
    assert_eq!(ladder_tbl.columns.len(), 4);
    assert!(ladder_tbl.row_count >= 4);
}
