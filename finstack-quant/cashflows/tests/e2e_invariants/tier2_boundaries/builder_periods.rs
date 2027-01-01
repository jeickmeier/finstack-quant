//! Tier 2 boundary, corner-case, error, and invariant tests for Area 5:
//! Builder, Periods, Day Counts (`ActActIsma`, `Bus252`), Amortization (`LevelPayment`), and Fees.

use finstack_quant_cashflows::builder::{
    AmortizationSpec, BuildPeriodsParams, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase,
    FeeSpec, FeeTier, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, LevelPaymentResetPolicy, PrincipalEventSpec, ScheduleParams, build_periods,
    build_single_period, contractual_accrual, evaluate_fee_tiers, icma_coupon_period,
    period_accrual,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{
    annual_30360, assert_currency_mismatch, assert_input_err_contains, assert_input_not_found,
    assert_validation_err_contains, d, money_dec, usd_dec, usd_i,
};

#[test]
fn tier2_builder_rejected_updates_are_atomic() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);

    // Principal corrections may reverse signs. A mismatched currency
    // fails at the event boundary without poisoning a builder.
    let mut b1 = CashFlowSchedule::builder();
    b1.principal(usd_i(1000), issue, issue, mat)
        .expect("principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("exchange")
        .amortization(AmortizationSpec::None)
        .expect("amortization")
        .add_principal_event(
            PrincipalEventSpec::new(issue, issue, usd_i(100), usd_i(-100), CFKind::Amortization)
                .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(issue, issue, usd_i(-50), usd_i(50), CFKind::Notional)
                .expect("valid principal event"),
        )
        .expect("add principal event");
    assert_eq!(
        b1.build(None, None)
            .expect("signed corrections")
            .outstanding_at_dates(&[issue])
            .unwrap(),
        vec![usd_i(1050)]
    );
    assert_currency_mismatch(
        PrincipalEventSpec::new(
            issue,
            issue,
            usd_i(-100),
            money_dec(dec!(100), Currency::EUR),
            CFKind::Amortization,
        ),
        Currency::USD,
        Currency::EUR,
    );

    let mut b4 = CashFlowSchedule::builder();
    assert_validation_err_contains(
        b4.payment_splits_until(&[(issue, CouponType::Cash), (issue, CouponType::Pik)]),
        "strictly increasing",
    );
    b4.principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization");
    b4.build(None, None).expect("no partial instructions");

    let mut b5 = CashFlowSchedule::builder();
    assert_validation_err_contains(b5
        .float_margin_steps(
            &[(mat, dec!(100)), (issue, dec!(150))],
            FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: Some("USD-SOFR".into()),
                    spread_bp: dec!(50),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: Some(finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 0,
                    },
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: annual_30360(),
            },
        ), "strictly increasing");
    b5.principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization");
    b5.build(None, None).expect("no partial instructions");

    // Missing principal & issue >= maturity fail cleanly.
    let empty_b = CashFlowSchedule::builder();
    assert_input_not_found(empty_b.build(None, None), "principal");

    let mut rev_b = CashFlowSchedule::builder();
    assert_validation_err_contains(rev_b.principal(usd_i(1000), mat, mat, issue), "issue");
}

#[test]
fn tier2_builder_window_and_amortization_validation_boundaries() {
    let issue = d(2025, Month::January, 1);
    let mid = d(2026, Month::January, 1);
    let mat = d(2027, Month::January, 1);
    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
        schedule: annual_30360(),
    };

    // 1. Overlapping coupon windows.
    let mut b_overlap = CashFlowSchedule::builder();
    let _ = b_overlap
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_fixed_window(issue, d(2026, Month::June, 1), fixed_spec.clone())
        .expect("valid add fixed window")
        .add_fixed_window(mid, mat, fixed_spec.clone())
        .expect("valid add fixed window");
    assert_validation_err_contains(b_overlap.build(None, None), "ambiguous coupon coverage");

    // 2. Uncovered horizon gap.
    let mut b_gap = CashFlowSchedule::builder();
    let _ = b_gap
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_fixed_window(issue, mid, fixed_spec.clone())
        .expect("valid add fixed window");
    assert_validation_err_contains(b_gap.build(None, None), "no coupon window covers");

    // 3. Partially overlapping (non-nested) payment windows on exact annual grid boundaries
    //    ([2025..2027) and [2026..2028)) so validation reaches payment-window overlap (not NonIntegerScheduleTenor)!
    let mat3 = d(2028, Month::January, 1);
    let mut b_pay_overlap = CashFlowSchedule::builder();
    let _ = b_pay_overlap
        .principal(usd_i(1000), issue, issue, mat3)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed_spec.clone())
        .expect("valid fixed cf")
        .add_payment_window(issue, mat, CouponType::Pik)
        .expect("valid add payment window")
        .add_payment_window(mid, mat3, CouponType::Cash)
        .expect("valid add payment window");
    assert_validation_err_contains(b_pay_overlap.build(None, None), "overlap");

    // Duplicate identical payment windows ([issue, mat) Pik + [issue, mat) Cash) MUST ALSO fail
    // with overlap validation (guards strict `DateWindow::contains_window` vs `top.end >= cur.end`).
    let mut b_pay_dup = CashFlowSchedule::builder();
    let _ = b_pay_dup
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed_spec.clone())
        .expect("valid fixed cf")
        .add_payment_window(issue, mat, CouponType::Pik)
        .expect("valid add payment window")
        .add_payment_window(issue, mat, CouponType::Cash)
        .expect("valid add payment window");
    assert_validation_err_contains(b_pay_dup.build(None, None), "overlap");

    // 4. LevelPayment mutually exclusive final_notional & amortization_periods.
    let mut b_lp_both = CashFlowSchedule::builder();
    assert_validation_err_contains(
        b_lp_both.amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: Some(usd_i(100)),
            amortization_periods: Some(4),
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        }),
        "cannot specify both",
    );

    // 5. LevelPayment amortization_periods < active_boundaries (1 < 2).
    let mut b_lp_short = CashFlowSchedule::builder();
    let _ = b_lp_short
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: Some(1),
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .expect("valid amortization")
        .fixed_cf(fixed_spec.clone())
        .expect("valid fixed cf");
    assert_validation_err_contains(b_lp_short.build(None, None), "amortization_periods");

    // 6. WeightedSchedule mismatched length, negative weight, zero sum.
    for (bad_weights, needle) in [
        (vec![1.0], "weight count"),
        (vec![-1.0, 2.0], "non-negative"),
        (vec![0.0, 0.0], "positive"),
    ] {
        let mut b_ws = CashFlowSchedule::builder();
        let result = b_ws
            .principal(usd_i(1000), issue, issue, mat)
            .unwrap()
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .unwrap()
            .fixed_cf(fixed_spec.clone())
            .unwrap()
            .amortization(AmortizationSpec::WeightedSchedule {
                start: None,
                end: None,
                weights: bad_weights,
                final_notional: None,
            })
            .and_then(|builder| builder.build(None, None));
        assert_validation_err_contains(result, needle);
    }

    // 7. LinearBetween end not on coupon boundary & start < issue.
    for (s, e, needle) in [
        (issue, d(2026, Month::June, 15), "boundary"),
        (
            d(2024, Month::December, 1),
            mid,
            "outside the allowed range",
        ),
    ] {
        let mut b_lb = CashFlowSchedule::builder();
        let _ = b_lb
            .principal(usd_i(1000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LinearBetween { start: s, end: e })
            .expect("valid amortization")
            .fixed_cf(fixed_spec.clone())
            .expect("valid fixed cf");
        assert_validation_err_contains(b_lb.build(None, None), needle);
    }

    // 8. Principal event after Preceding-adjusted redemption_effective_date (2026-01-03 Sat -> Preceding Fri 2026-01-02).
    let sat_mat = d(2026, Month::January, 3);
    let mut b_post_red = CashFlowSchedule::builder();
    let _ = b_post_red
        .principal(usd_i(1000), issue, issue, sat_mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                sat_mat,
                sat_mat,
                usd_i(-100),
                usd_i(100),
                CFKind::PrePayment,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Preceding,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: true,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    assert_validation_err_contains(
        b_post_red.build(None, None),
        "effective terminal accrual date",
    );

    // 9. StepRemaining unfunded jump, CustomPrincipal overpayment by 1 cent, negative PIK.
    let mut b_step_bad = CashFlowSchedule::builder();
    let _ = b_step_bad
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::StepRemaining {
            schedule: vec![(mid, usd_i(1500))],
        })
        .expect("valid amortization")
        .fixed_cf(fixed_spec.clone())
        .expect("valid fixed cf");
    assert_validation_err_contains(b_step_bad.build(None, None), "exceeds");

    let mut b_over = CashFlowSchedule::builder();
    let _ = b_over
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::CustomPrincipal {
            items: vec![(mid, usd_dec(dec!(1000.01)))],
        })
        .expect("valid amortization")
        .fixed_cf(fixed_spec)
        .expect("valid fixed cf");
    assert_validation_err_contains(b_over.build(None, None), "exceeds");

    let mut b_neg_pik = CashFlowSchedule::builder();
    let _ = b_neg_pik
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Pik,
            rate: dec!(-0.02),
            schedule: annual_30360(),
        })
        .expect("valid fixed cf");
    assert_validation_err_contains(b_neg_pik.build(None, None), "pik");
}

#[test]
fn tier2_builder_level_payment_floating_neg_amort_and_cap_zero_boundaries() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2027, Month::January, 1);

    // Steep upward curve: ~2% in Y1, jumping to ~35% in Y2 so Y2 interest > Y1 origination PMT!
    let p_half = 0.9900498337491681;
    let p_1 = 0.9801986733067553;
    let p_1_5 = 0.8228346580560184;
    let p_2 = 0.6907343306373547;
    let fwd = ForwardCurve::builder("USD-STEEP")
        .base_date(issue)
        .day_count(DayCount::Thirty360)
        .index_tenor(Tenor::semi_annual())
        .knots([
            (0.0, 1.0),
            (0.5, p_half),
            (1.0, p_1),
            (1.5, p_1_5),
            (2.0, p_2),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("steep fwd");
    let market = MarketContext::new().insert(fwd).expect("market");

    let float_spec = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-STEEP".into(),
            forward_curve_id: Some(CurveId::new("USD-STEEP")),
            spread_bp: Decimal::ZERO,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(DayCount::Thirty360),
        },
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

    // 1. ReamortizeOnReset: ZERO maturity Notional balloon, 4 CFKind::Amortization rows,
    //    and each period's (interest + amortization) matches exact analytical re-amortized PMT!
    let mut b_reamort = CashFlowSchedule::builder();
    let _ = b_reamort
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .expect("valid amortization")
        .floating_cf(float_spec.clone())
        .expect("valid floating cf");
    let s_reamort = b_reamort
        .build(Some(&market), Some(issue))
        .expect("reamortize");
    assert!(
        s_reamort
            .get_flows()
            .iter()
            .all(|f| f.get_kind() != CFKind::Pik)
    );
    let mat_notional_reamort: Vec<_> = s_reamort
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Notional && f.get_date() == mat)
        .collect();
    assert!(
        mat_notional_reamort.is_empty(),
        "fully amortizing ReamortizeOnReset must leave ZERO maturity Notional balloon"
    );
    let coupons: Vec<_> = s_reamort.coupons().collect();
    let amorts: Vec<_> = s_reamort
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    let piks: Vec<_> = s_reamort
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik)
        .collect();
    let path = s_reamort.outstanding_by_date().expect("principal path");
    let references = [
        (
            d(2025, Month::July, 1),
            0.020100334168336113,
            1005.0167084168057,
        ),
        (
            d(2026, Month::January, 1),
            0.020100334168336113,
            757.5186875668752,
        ),
        (
            d(2026, Month::July, 1),
            0.38249243322471627,
            9657.930751614635,
        ),
        (
            d(2027, Month::January, 1),
            0.38249243322471627,
            5250.424795234394,
        ),
    ];
    assert_eq!(coupons.len(), references.len());
    for (f, (date, rate, cash)) in coupons.iter().zip(references) {
        assert_eq!(f.get_date(), date);
        assert!(
            (f.get_rate().expect("rate") - rate).abs() < 1e-12,
            "rate at {date} {:?}",
            f.get_rate()
        );
        assert!(
            (f.get_amount().amount() - cash).abs() < 1e-6,
            "interest at {date} {:?}",
            f.get_amount()
        );
    }
    let principal = [
        (d(2025, Month::July, 1), 24626.25932257505),
        (d(2026, Month::January, 1), 24873.75734342498),
        (d(2026, Month::July, 1), 23046.238688809866),
        (d(2027, Month::January, 1), 27453.744645190105),
    ];
    assert_eq!(amorts.len(), principal.len());
    for (f, (date, cash)) in amorts.iter().zip(principal) {
        assert_eq!(f.get_date(), date);
        assert!((f.get_amount().amount() - cash).abs() < 1e-6);
    }
    assert!(piks.is_empty());
    for (date, closing) in [
        (d(2025, Month::July, 1), 75373.74067742495),
        (d(2026, Month::January, 1), 50499.983333999975),
        (d(2026, Month::July, 1), 27453.744645190105),
    ] {
        assert!(
            (s_reamort
                .outstanding_at_dates(&[date])
                .expect("closing balance")[0]
                .amount()
                - closing)
                .abs()
                < 1e-6
        );
    }
    assert_eq!(
        path.last().expect("final").1.amount_decimal(),
        Decimal::ZERO
    );

    // 2. FixedPaymentCapZero: Y1 amortizes at origination 12-period PMT, Y2 interest exceeds PMT
    //    so Y2 has ZERO CFKind::Amortization, and maturity Notional balloon equals exact remaining balance!
    let mut b_cap = CashFlowSchedule::builder();
    let _ = b_cap
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: Some(12),
            reset_policy: LevelPaymentResetPolicy::FixedPaymentCapZero,
        })
        .expect("valid amortization")
        .floating_cf(float_spec.clone())
        .expect("valid floating cf");
    let s_cap = b_cap.build(Some(&market), Some(issue)).expect("cap zero");
    assert!(
        s_cap
            .get_flows()
            .iter()
            .all(|f| f.get_kind() != CFKind::Pik)
    );
    let coupons: Vec<_> = s_cap.coupons().collect();
    let amorts: Vec<_> = s_cap
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    let piks: Vec<_> = s_cap
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik)
        .collect();
    let path = s_cap.outstanding_by_date().expect("principal path");
    let references = [
        (
            d(2025, Month::July, 1),
            0.020100334168336113,
            1005.0167084168057,
        ),
        (
            d(2026, Month::January, 1),
            0.020100334168336113,
            925.7944710293892,
        ),
        (
            d(2026, Month::July, 1),
            0.38249243322471627,
            16094.405775307376,
        ),
        (
            d(2027, Month::January, 1),
            0.38249243322471627,
            16094.405775307376,
        ),
    ];
    assert_eq!(coupons.len(), references.len());
    for (f, (date, rate, cash)) in coupons.iter().zip(references) {
        assert_eq!(f.get_date(), date);
        assert!(
            (f.get_rate().expect("rate") - rate).abs() < 1e-12,
            "rate at {date} {:?}",
            f.get_rate()
        );
        assert!(
            (f.get_amount().amount() - cash).abs() < 1e-6,
            "interest at {date} {:?}",
            f.get_amount()
        );
    }
    let principal = [
        (d(2025, Month::July, 1), 7882.678638469067),
        (d(2026, Month::January, 1), 7961.900875856483),
    ];
    assert_eq!(amorts.len(), principal.len());
    for (f, (date, cash)) in amorts.iter().zip(principal) {
        assert_eq!(f.get_date(), date);
        assert!((f.get_amount().amount() - cash).abs() < 1e-6);
    }
    assert!(piks.is_empty());
    for (date, closing) in [
        (d(2025, Month::July, 1), 92117.32136153094),
        (d(2026, Month::January, 1), 84155.42048567445),
        (d(2026, Month::July, 1), 84155.42048567445),
    ] {
        assert!(
            (s_cap
                .outstanding_at_dates(&[date])
                .expect("closing balance")[0]
                .amount()
                - closing)
                .abs()
                < 1e-6
        );
    }
    assert_eq!(
        path.last().expect("final").1.amount_decimal(),
        Decimal::ZERO
    );
    let balloon = s_cap
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Notional && f.get_date() == mat)
        .collect::<Vec<_>>();
    assert_eq!(balloon.len(), 1);
    assert!((balloon[0].get_amount().amount() - 84155.42048567445).abs() < 1e-6);

    // 3. FixedPaymentNegativeAmort: Y2 cash coupon is capped at origination PMT,
    //    and exact `cash_coupon + pik == full_period_interest`!
    let mut b_neg = CashFlowSchedule::builder();
    let _ = b_neg
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: Some(12),
            reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
        })
        .expect("valid amortization")
        .floating_cf(float_spec)
        .expect("valid floating cf");
    let s_neg = b_neg.build(Some(&market), Some(issue)).expect("neg amort");
    let coupons: Vec<_> = s_neg.coupons().collect();
    let amorts: Vec<_> = s_neg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    let piks: Vec<_> = s_neg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik)
        .collect();
    let path = s_neg.outstanding_by_date().expect("principal path");
    let references = [
        (
            d(2025, Month::July, 1),
            0.020100334168336113,
            1005.0167084168057,
        ),
        (
            d(2026, Month::January, 1),
            0.020100334168336113,
            925.7944710293892,
        ),
        (
            d(2026, Month::July, 1),
            0.38249243322471627,
            8887.695346885874,
        ),
        (
            d(2027, Month::January, 1),
            0.38249243322471627,
            8887.695346885874,
        ),
    ];
    assert_eq!(coupons.len(), references.len());
    for (f, (date, rate, cash)) in coupons.iter().zip(references) {
        assert_eq!(f.get_date(), date);
        assert!(
            (f.get_rate().expect("rate") - rate).abs() < 1e-12,
            "rate at {date} {:?}",
            f.get_rate()
        );
        assert!(
            (f.get_amount().amount() - cash).abs() < 1e-6,
            "interest at {date} {:?}",
            f.get_amount()
        );
    }
    let principal = [
        (d(2025, Month::July, 1), 7882.678638469067),
        (d(2026, Month::January, 1), 7961.900875856483),
    ];
    assert_eq!(amorts.len(), principal.len());
    for (f, (date, cash)) in amorts.iter().zip(principal) {
        assert_eq!(f.get_date(), date);
        assert!((f.get_amount().amount() - cash).abs() < 1e-6);
    }
    let capitalized = [
        (d(2026, Month::July, 1), 7206.710428421503),
        (d(2027, Month::January, 1), 8584.966532077942),
    ];
    assert_eq!(piks.len(), capitalized.len());
    for (f, (date, delta)) in piks.iter().zip(capitalized) {
        assert_eq!(f.get_date(), date);
        assert!((f.get_principal_delta().expect("PIK principal").amount() - delta).abs() < 1e-6);
    }
    for (date, closing) in [
        (d(2025, Month::July, 1), 92117.32136153094),
        (d(2026, Month::January, 1), 84155.42048567445),
        (d(2026, Month::July, 1), 91362.13091409595),
    ] {
        assert!(
            (s_neg
                .outstanding_at_dates(&[date])
                .expect("closing balance")[0]
                .amount()
                - closing)
                .abs()
                < 1e-6
        );
    }
    assert_eq!(
        path.last().expect("final").1.amount_decimal(),
        Decimal::ZERO
    );
    let balloon = s_neg
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Notional && f.get_date() == mat)
        .collect::<Vec<_>>();
    assert_eq!(balloon.len(), 1);
    assert!((balloon[0].get_amount().amount() - 99947.0974461739).abs() < 1e-6);

    // 4. Zero-rate (0.0) LevelPayment + mid-life DDTL draw (+60,000 on Oct 1 2025 between P1 and P2):
    //    P1 (Jul 1) pays 100k / 4 = 25,000 (bal -> 75,000);
    //    DDTL draw (+60,000 on Oct 1) brings bal -> 135,000 and triggers needs_recalc;
    //    P2, P3, P4 pay 135k / 3 = 45,000 each with ZERO maturity Notional balloon!
    let mut b_zero = CashFlowSchedule::builder();
    let _ = b_zero
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .add_principal_event(
            PrincipalEventSpec::new(
                d(2025, Month::October, 1),
                d(2025, Month::October, 1),
                usd_i(60_000),
                usd_i(-60_000),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::ZERO,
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
        })
        .expect("valid fixed cf");
    let s_zero = b_zero
        .build(None, None)
        .expect("zero-rate level payment + DDTL");
    let zero_amorts: Vec<Decimal> = s_zero
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .map(|f| f.get_amount().amount_decimal())
        .collect();
    assert_eq!(
        zero_amorts,
        vec![dec!(25000), dec!(45000), dec!(45000), dec!(45000)],
        "zero-rate DDTL LevelPayment must recalculate exact installments after Oct 1 draw"
    );
    assert!(
        s_zero
            .get_flows()
            .iter()
            .all(|f| !(f.get_kind() == CFKind::Notional && f.get_date() == mat)),
        "zero-rate DDTL LevelPayment must leave ZERO maturity Notional balloon"
    );
    assert_eq!(
        s_zero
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
fn tier2_periods_icma_grid_limit_and_degenerate_inputs() {
    let base_sched = annual_30360();
    let d1 = d(2025, Month::January, 1);
    let d2 = d(2026, Month::January, 1);

    // start == end and start > end rejected.
    assert_validation_err_contains(
        build_periods(BuildPeriodsParams::from_schedule(
            &base_sched,
            d1,
            d1,
            None,
            None,
            Some(true),
        )),
        "before",
    );
    assert_validation_err_contains(
        build_periods(BuildPeriodsParams::from_schedule(
            &base_sched,
            d2,
            d1,
            None,
            None,
            Some(true),
        )),
        "before",
    );
    assert_validation_err_contains(
        build_single_period(BuildPeriodsParams::from_schedule(
            &base_sched,
            d1,
            d1,
            None,
            None,
            Some(true),
        )),
        "before",
    );

    for lag in [-1, i32::MIN] {
        let mut schedule = base_sched.clone();
        assert_validation_err_contains(
            schedule.update(|input| input.payment_lag_days = lag),
            "payment_lag_days",
        );
        assert_eq!(schedule.get_payment_lag_days(), 0);
    }
    assert_validation_err_contains(
        build_periods(BuildPeriodsParams::from_schedule(
            &base_sched,
            d1,
            d2,
            Some(-1),
            None,
            Some(true),
        )),
        "reset_lag_days",
    );
    let mut schedule = base_sched.clone();
    assert_validation_err_contains(
        schedule.update(|input| input.calendar_id = Some("E2E-UNKNOWN-CAL".into())),
        "E2E-UNKNOWN-CAL",
    );
    assert_validation_err_contains(
        schedule.update(|input| {
            input.frequency = Tenor::monthly();
            input.grid = finstack_quant_core::dates::GridMode::QuarterlyImm;
        }),
        "quarterly",
    );
    schedule
        .update(|input| {
            input.day_count = DayCount::ActActIsma;
            input.grid = finstack_quant_core::dates::GridMode::EndOfMonth;
        })
        .expect("annual EOM controls");
    assert_validation_err_contains(
        build_periods(BuildPeriodsParams::from_schedule(
            &schedule,
            d1,
            d2,
            None,
            None,
            Some(true),
        )),
        "month-end",
    );

    // Collapsed adjusted period across weekend (Sat 2025-01-04 -> Sun 2025-01-05 with Following -> both Mon Jan 6).
    let collapsed = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::daily(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    assert_validation_err_contains(
        build_single_period(BuildPeriodsParams::from_schedule(
            &collapsed,
            d(2025, Month::January, 4),
            d(2025, Month::January, 5),
            None,
            None,
            Some(true),
        )),
        "collapse",
    );

    // A monthly grid anchored on January 15 preserves its day across centuries.
    let anchor = d(2025, Month::January, 15);
    for (start, end, reference_end) in [
        (
            d(2025, Month::February, 15),
            d(2025, Month::February, 25),
            d(2025, Month::March, 15),
        ),
        (
            d(2027, Month::February, 15),
            d(2027, Month::February, 25),
            d(2027, Month::March, 15),
        ),
        (
            d(2055, Month::January, 15),
            d(2055, Month::January, 25),
            d(2055, Month::February, 15),
        ),
        (
            d(2224, Month::December, 15),
            d(2224, Month::December, 25),
            d(2225, Month::January, 15),
        ),
        (
            d(2225, Month::January, 15),
            d(2225, Month::January, 25),
            d(2225, Month::February, 15),
        ),
    ] {
        let pair = icma_coupon_period(
            start,
            end,
            Tenor::monthly(),
            StubKind::ShortBack,
            finstack_quant_core::dates::GridMode::Natural,
            anchor,
        )
        .expect("monthly reference");
        assert_eq!(pair, (start, reference_end));
    }

    // (b) Backward traversal (ShortFront & LongFront) using day-31 anchor (end_of_month = false)
    //     on clamped February-ending stubs so grid hit returns (Jan 31, Feb 28/29),
    //     whereas a grid miss falls back to step_tenor(Feb 28/29, -1M) == (Jan 28/29, Feb 28/29)!
    let back_anchor = d(2225, Month::January, 31);
    for stub in [StubKind::ShortFront, StubKind::LongFront] {
        // k = -1 regular check plus k = -12, -24, -360, and exact boundary k = -2400 grid-hit checks!
        assert_eq!(
            icma_coupon_period(
                d(2225, Month::January, 10),
                d(2225, Month::January, 31),
                Tenor::monthly(),
                stub,
                finstack_quant_core::dates::GridMode::Natural,
                back_anchor,
            )
            .expect("backward k=-1"),
            (d(2224, Month::December, 31), d(2225, Month::January, 31))
        );
        for (k, stub_start, exp_s, exp_e) in [
            (
                -12,
                d(2224, Month::February, 10),
                d(2224, Month::January, 31),
                d(2224, Month::February, 29),
            ),
            (
                -24,
                d(2223, Month::February, 10),
                d(2223, Month::January, 31),
                d(2223, Month::February, 28),
            ),
            (
                -360,
                d(2195, Month::February, 10),
                d(2195, Month::January, 31),
                d(2195, Month::February, 28),
            ),
            (
                -2400,
                d(2025, Month::February, 10),
                d(2025, Month::January, 31),
                d(2025, Month::February, 28),
            ),
        ] {
            let got = icma_coupon_period(
                stub_start,
                exp_e,
                Tenor::monthly(),
                stub,
                finstack_quant_core::dates::GridMode::Natural,
                back_anchor,
            )
            .unwrap_or_else(|e| panic!("backward {stub:?} k={k} must succeed: {e}"));
            assert_eq!(
                got,
                (exp_s, exp_e),
                "backward {stub:?} k={k} must preserve day-31 grid start (not fallback Jan 28/29)"
            );
        }
        // February clamps only that boundary, even after more than two centuries.
        let past_limit = icma_coupon_period(
            d(2025, Month::February, 10),
            d(2025, Month::February, 28),
            Tenor::monthly(),
            stub,
            finstack_quant_core::dates::GridMode::Natural,
            d(2225, Month::March, 31),
        )
        .expect("long grid retains its phase");
        assert_eq!(
            past_limit,
            (d(2025, Month::January, 31), d(2025, Month::February, 28))
        );
    }

    // (c) Forward day-31 clamping with end_of_month = false across non-leap & leap February!
    //     Use StubKind::ShortBack on a 10-day March stub so grid hit returns (Feb 28/29, Mar 31)
    //     while fallback would return (Feb 28/29, Mar 28/29)!
    let jan31 = d(2025, Month::January, 31);
    assert_eq!(
        icma_coupon_period(
            d(2027, Month::February, 28),
            d(2027, Month::March, 10),
            Tenor::monthly(),
            StubKind::ShortBack,
            finstack_quant_core::dates::GridMode::Natural,
            jan31,
        )
        .expect("non-leap Feb clamp stub"),
        (d(2027, Month::February, 28), d(2027, Month::March, 31))
    );
    assert_eq!(
        icma_coupon_period(
            d(2028, Month::February, 29),
            d(2028, Month::March, 10),
            Tenor::monthly(),
            StubKind::ShortBack,
            finstack_quant_core::dates::GridMode::Natural,
            jan31,
        )
        .expect("leap Feb clamp stub"),
        (d(2028, Month::February, 29), d(2028, Month::March, 31))
    );

    // (c2) Multi-month tenors (period_months > 1, end_of_month = false) non-regular stubs whose
    //      fallback strictly diverges from grid-hit output — guards `/ period_months` in O(1) k0
    //      and `k.abs() <= MAX_ICMA_GRID_STEPS` vs buggy `month_diff.abs() <= MAX_ICMA_GRID_STEPS`!
    // 1. Quarterly forward (k = 1): fallback would yield (2025-04-30, 2025-07-30) != Jul 31!
    assert_eq!(
        icma_coupon_period(
            d(2025, Month::April, 30),
            d(2025, Month::May, 15),
            Tenor::quarterly(),
            StubKind::ShortBack,
            finstack_quant_core::dates::GridMode::Natural,
            d(2025, Month::January, 31),
        )
        .expect("quarterly forward k=1 non-regular stub"),
        (d(2025, Month::April, 30), d(2025, Month::July, 31))
    );
    // 2. Semi-annual backward (k = -2): fallback would yield (2026-08-28, 2027-02-28) != Aug 31!
    assert_eq!(
        icma_coupon_period(
            d(2027, Month::January, 10),
            d(2027, Month::February, 28),
            Tenor::semi_annual(),
            StubKind::ShortFront,
            finstack_quant_core::dates::GridMode::Natural,
            d(2027, Month::August, 31),
        )
        .expect("semi-annual backward k=-2 non-regular stub"),
        (d(2026, Month::August, 31), d(2027, Month::February, 28))
    );
    // 3. High-k semi-annual (k = 500, month_diff = 3000 > 2400):
    //    fallback would yield (2274-07-25, 2275-01-25) != (2275-01-15, 2275-07-15)!
    assert_eq!(
        icma_coupon_period(
            d(2275, Month::January, 15),
            d(2275, Month::January, 25),
            Tenor::semi_annual(),
            StubKind::None,
            finstack_quant_core::dates::GridMode::Natural,
            d(2025, Month::January, 15),
        )
        .expect("semi-annual k=500 (month_diff=3000 > 2400) non-regular stub"),
        (d(2275, Month::January, 15), d(2275, Month::July, 15))
    );

    // (d) Exact analytical ActActIsma stub year fractions via build_periods (all four stubs):
    // ShortFront [2025-01-31, 2025-03-31] on semi-annual EOM (ref [2024-09-30, 2025-03-31] = 182d):
    //   59 / (2 * 182) exact!
    let sf_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::ActActIsma,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::EndOfMonth,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions");
    let sf_periods = build_periods(BuildPeriodsParams::from_schedule(
        &sf_params,
        d(2025, Month::January, 31),
        d(2026, Month::March, 31),
        None,
        None,
        Some(true),
    ))
    .expect("ShortFront ISMA");
    assert_eq!(sf_periods.len(), 3);
    assert!((sf_periods[0].get_accrual_year_fraction() - 0.1620879120879121).abs() < 1e-12);
    assert!((sf_periods[1].get_accrual_year_fraction() - 0.5).abs() < 1e-12);
    assert!((sf_periods[2].get_accrual_year_fraction() - 0.5).abs() < 1e-12);

    // LongFront [2025-01-31, 2025-09-30] = [Jan 31, Mar 31] (59/182) + [Mar 31, Sep 30] (183/183) / 2:
    let lf_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        stub: StubKind::LongFront,
        ..sf_params.get_input()
    })
    .expect("valid schedule conventions");
    let lf_periods = build_periods(BuildPeriodsParams::from_schedule(
        &lf_params,
        d(2025, Month::January, 31),
        d(2026, Month::March, 31),
        None,
        None,
        Some(true),
    ))
    .expect("LongFront ISMA");
    assert_eq!(lf_periods.len(), 2);
    let exp_lf = 0.6620879120879121;
    assert!((lf_periods[0].get_accrual_year_fraction() - exp_lf).abs() < 1e-12);
    assert!((lf_periods[1].get_accrual_year_fraction() - 0.5).abs() < 1e-12);

    // ShortBack [2025-03-31, 2026-05-31]: back stub [2026-03-31, 2026-05-31] (61d) in ref [2026-03-31, 2026-09-30] (183d):
    let sb_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        stub: StubKind::ShortBack,
        ..sf_params.get_input()
    })
    .expect("valid schedule conventions");
    let sb_periods = build_periods(BuildPeriodsParams::from_schedule(
        &sb_params,
        d(2025, Month::March, 31),
        d(2026, Month::May, 31),
        None,
        None,
        Some(true),
    ))
    .expect("ShortBack ISMA");
    assert_eq!(sb_periods.len(), 3);
    assert!((sb_periods[2].get_accrual_year_fraction() - 0.16666666666666666).abs() < 1e-12);

    // LongBack, quarterly to 2030-03-15: the last period starts on the month end 2029-10-31. It holds
    // one whole quarter and 43 of the 89 days of [2030-01-31, 2030-04-30]: (1 + 43 / 89) / 4.
    let lb_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        stub: StubKind::LongBack,
        ..sf_params.get_input()
    })
    .expect("valid schedule conventions");
    let lb_periods = build_periods(BuildPeriodsParams::from_schedule(
        &lb_params,
        d(2025, Month::January, 31),
        d(2030, Month::March, 15),
        None,
        None,
        Some(true),
    ))
    .expect("LongBack ISMA");
    assert_eq!(lb_periods.len(), 20);
    let last = &lb_periods[19];
    assert_eq!(last.get_accrual_start(), d(2029, Month::October, 31));
    assert!((last.get_accrual_year_fraction() - 0.3707865168539326).abs() < 1e-12);

    // DayCount::Bus252 without calendar fails; period_accrual out-of-range fails.
    assert_input_err_contains(
        contractual_accrual(
            DayCount::Bus252,
            (d1, d2),
            d1,
            d2,
            DayCountContext::default(),
        ),
        "bus252",
    );
    let bp = BuildPeriodsParams::from_schedule(&base_sched, d1, d2, None, None, Some(true));
    let p = build_single_period(bp).expect("single");
    assert_validation_err_contains(
        period_accrual(&p, d(2024, Month::December, 1), d2),
        "outside its contractual period",
    );
}

#[test]
fn tier2_fees_extreme_decimal_magnitudes_and_tier_errors() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);

    // 1. Huge notional (1e20) * large bp (1e10) -> 1e26 fits Decimal without intermediate overflow!
    let e20 = Money::from_decimal_str("100000000000000000000", Currency::USD).expect("1e20");
    let mut b_big = CashFlowSchedule::builder();
    let _ = b_big
        .principal(e20, issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: Decimal::from(10_000_000_000_i64),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    let s_big = b_big
        .build(None, None)
        .expect("whole-parent large fee must not overflow");
    let fee_big = s_big
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Fee)
        .expect("fee");
    assert_eq!(
        fee_big.get_amount().amount_decimal(),
        "100000000000000000000000000"
            .parse::<Decimal>()
            .expect("1e26")
    );

    // 2. Huge notional (1e28) * tiny bp (1e-25) -> 0.1 exact without underflowing bp/10000 to 0!
    let e28 =
        Money::from_decimal_str("10000000000000000000000000000", Currency::USD).expect("1e28");
    let mut b_tiny = CashFlowSchedule::builder();
    let _ = b_tiny
        .principal(e28, issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: Decimal::from_i128_with_scale(1, 25),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    let s_tiny = b_tiny
        .build(None, None)
        .expect("whole-parent tiny bp must not underflow");
    let fee_tiny = s_tiny
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Fee)
        .expect("fee");
    assert_eq!(fee_tiny.get_amount().amount_decimal(), dec!(0.1));

    // 3. Unrepresentable overflow returns Validation error.
    let mut b_ovf = CashFlowSchedule::builder();
    let _ = b_ovf
        .principal(usd_dec(Decimal::MAX), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: Decimal::from(10_000_000_000_i64),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    assert_validation_err_contains(b_ovf.build(None, None), "decimal");

    // 4. Undrawn currency mismatch errors with Error::Validation ("commitment currency"); outstanding > commitment clamps to 0.
    let mut b_undrawn_ccy = CashFlowSchedule::builder();
    let _ = b_undrawn_ccy
        .principal(usd_i(1000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: money_dec(dec!(2000), Currency::EUR),
            },
            bp: dec!(50),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    assert_validation_err_contains(b_undrawn_ccy.build(None, None), "commitment currency");

    let mut b_over_commit = CashFlowSchedule::builder();
    let _ = b_over_commit
        .principal(usd_i(2000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: usd_i(1000),
            },
            bp: dec!(50),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    let s_clamped = b_over_commit.build(None, None).expect("clamped undrawn");
    assert!(
        s_clamped
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Fee && f.get_amount().amount_decimal().is_zero())
    );

    // 5. evaluate_fee_tiers rejects duplicate or descending thresholds.
    let dup = vec![
        FeeTier {
            threshold: dec!(0.5),
            bp: dec!(10),
        },
        FeeTier {
            threshold: dec!(0.5),
            bp: dec!(20),
        },
    ];
    let desc = vec![
        FeeTier {
            threshold: dec!(0.6),
            bp: dec!(20),
        },
        FeeTier {
            threshold: dec!(0.3),
            bp: dec!(10),
        },
    ];
    assert_validation_err_contains(evaluate_fee_tiers(&dup, dec!(0.5)), "strictly ascending");
    assert_validation_err_contains(evaluate_fee_tiers(&desc, dec!(0.5)), "strictly ascending");
}

#[test]
fn tier2_contractual_accrual_leap_period_all_splits() {
    let start = d(2024, Month::January, 1);
    let end = d(2024, Month::July, 1);
    let ctx = DayCountContext {
        calendar: Some(calendar_by_id_strict("target2").expect("TARGET")),
        frequency: Some(Tenor::semi_annual()),
        bus_basis: None,
        coupon_period: Some((start, end)),
        end_is_termination_date: Some(false),
    };
    let conventions = [
        (DayCount::Act360, 0.5055555555555555),
        (DayCount::Act365F, 0.4986301369863014),
        (DayCount::Act365L, 0.4972677595628415),
        (DayCount::ActAct, 0.4972677595628415),
        (DayCount::ActActIsma, 0.5),
        (DayCount::Thirty360, 0.5),
        (DayCount::Bus252, 0.5),
    ];
    // Independent prefix and remaining accrual fractions at every possible division,
    // including leap day, both endpoints and the TARGET Easter holidays.
    let splits = include!("../fixtures/leap_period.in");
    assert_eq!(splits.len(), 183);
    for (mid, rows) in splits {
        assert_eq!(rows.len(), conventions.len());
        for ((dc, total), (prefix, suffix)) in conventions.into_iter().zip(rows) {
            for (a, b, expected) in [
                (start, mid, prefix),
                (mid, end, suffix),
                (start, end, total),
            ] {
                let accrued =
                    contractual_accrual(dc, (start, end), a, b, ctx).expect("contractual accrual");
                assert!(
                    (accrued - expected).abs() < 1e-12,
                    "{dc:?} {a} to {b} {accrued} vs {expected}"
                );
            }
        }
    }
}
