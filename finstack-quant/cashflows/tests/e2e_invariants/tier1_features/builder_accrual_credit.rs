//! Tier 1 happy-path tests for Areas 4, 5, and 9:
//! 4. Accrual Engine (`accrued_interest`, `AccrualIndex`)
//! 5. Builder, Periods, Day Counts (`ActActIsma`, `Bus252`), Amortization (`LevelPayment`), and Fees
//! 9. Credit-Rate Specs (`PrepaymentModelSpec`, `DefaultModelSpec`, `RecoveryModelSpec`, `credit_rates`)

use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, BuildPeriodsParams, CashFlowSchedule, CouponType, DefaultModelSpec,
    FeeAccrualBasis, FeeBase, FeeSpec, FeeTier, FixedCouponSpec, FloatingCouponSpec,
    FloatingRateSpec, LevelPaymentResetPolicy, PSA_RAMP_MONTHS, PSA_TERMINAL_CPR,
    PrepaymentApplicationOrder, PrepaymentModelSpec, PrincipalEventSpec, PrincipalExchange,
    RateControls, RecoveryModelSpec, SDA_PEAK_CDR, ScheduleParams, StepUpCouponSpec, abs_to_smm,
    annual_to_monthly, build_periods, build_single_period, calculate_floating_rate,
    contractual_accrual, evaluate_fee_tiers, icma_coupon_period, icma_grid_from_dates,
    icma_year_fraction, monthly_to_annual,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    aggregate_usd, annual_30360, assert_accrual_bit_exact, d, flat_forward_market,
    quarterly_act360, usd_i,
};

// ---------------------------------------------------------------------------
// Area 4: Accrual Engine (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_accrual_linear_fixed_and_floating_direct_vs_indexed() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);

    let mut fixed_builder = CashFlowSchedule::builder();
    let _ = fixed_builder
        .principal(usd_i(1_000_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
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
    let fixed_sched = fixed_builder.build(None, None).expect("fixed schedule");
    let cfg = [];

    // Before issue -> 0; at start -> 0; mid-period (Apr 1 = 90/180 of 30_000) -> 15_000;
    // on payment date (Jul 1) -> 0; post-maturity -> 0.
    assert_eq!(
        assert_accrual_bit_exact(&fixed_sched, &cfg, d(2024, Month::December, 31)).amount(),
        0.0
    );
    assert_eq!(
        assert_accrual_bit_exact(&fixed_sched, &cfg, issue).amount(),
        0.0
    );
    let mid = assert_accrual_bit_exact(&fixed_sched, &cfg, d(2025, Month::April, 1));
    assert!((mid.amount() - 15_000.0).abs() < 1e-10);
    assert_eq!(
        assert_accrual_bit_exact(&fixed_sched, &cfg, d(2025, Month::July, 1)).amount(),
        0.0
    );
    assert_eq!(
        assert_accrual_bit_exact(&fixed_sched, &cfg, d(2026, Month::January, 1)).amount(),
        0.0
    );
    assert_eq!(
        assert_accrual_bit_exact(&fixed_sched, &cfg, d(2026, Month::June, 1)).amount(),
        0.0
    );

    // Floating schedule direct vs indexed bit-exactness (start Jan 15 to avoid Jan 1 SOFR holiday).
    let float_issue = d(2025, Month::January, 15);
    let float_mat = d(2026, Month::January, 15);
    let market = flat_forward_market("USD-SOFR-3M", float_issue, 0.04, DayCount::Act360);
    let mut float_builder = CashFlowSchedule::builder();
    let _ = float_builder
        .principal(usd_i(1_000_000), float_issue, float_issue, float_mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
                spread_bp: dec!(100),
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
            schedule: quarterly_act360(),
        })
        .expect("valid floating cf");
    let float_sched = float_builder
        .build(Some(&market), Some(float_issue))
        .expect("float schedule");
    for query in [
        d(2025, Month::January, 15),
        d(2025, Month::March, 1),
        d(2025, Month::May, 15),
        d(2025, Month::October, 1),
        d(2025, Month::December, 15),
    ] {
        let val = assert_accrual_bit_exact(&float_sched, &cfg, query);
        assert!(val.amount() >= 0.0);
    }
}

#[test]
fn tier1_accrual_ex_coupon_calendar_and_business_day_windows() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("gblo".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    let sched = b.build(None, None).expect("gilt-like schedule");
    let cal_ex = d(2025, Month::June, 24);
    let cal_cfg = [Some(cal_ex), None];
    let cum = assert_accrual_bit_exact(&sched, &cal_cfg, d(2025, Month::June, 23));
    let ex = assert_accrual_bit_exact(&sched, &cal_cfg, cal_ex);
    assert!(cum.amount() > 0.0, "cum-coupon accrual must be positive");
    assert!(
        ex.amount() < 0.0,
        "ex-coupon accrual must be negative rebate"
    );

    // Business-day ex-coupon window (6 UK business days on "gblo").
    let biz_ex = d(2025, Month::June, 23);
    let biz_cfg = [Some(biz_ex), None];
    let pre_biz = assert_accrual_bit_exact(&sched, &biz_cfg, biz_ex - time::Duration::days(1));
    let on_biz = assert_accrual_bit_exact(&sched, &biz_cfg, biz_ex);
    assert!(pre_biz.amount() > 0.0);
    assert!(on_biz.amount() < 0.0);
}

#[test]
fn tier1_accrual_payment_lag_and_overlapping_periods() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::split(dec!(0.6)).expect("cash share"),
            rate: dec!(0.10),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 5,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    let sched = b.build(None, None).expect("lagged split schedule");
    let cfg = [];

    // First coupon ends 2025-07-01, pays 5 business days later (~2025-07-08).
    // On 2025-07-03, BOTH coupon 1 (fully earned pending payment) AND coupon 2 (2 days accrued)
    // are active simultaneously! Also PIK is excluded from accrued interest.
    let c1_cash = sched
        .coupons()
        .next()
        .expect("first cash coupon")
        .get_amount()
        .amount();
    let overlap_date = d(2025, Month::July, 3);
    let overlap_accrued = assert_accrual_bit_exact(&sched, &cfg, overlap_date);
    assert!(
        overlap_accrued.amount() > c1_cash,
        "overlapping periods must sum earned c1 ({c1_cash}) + accruing c2, got {}",
        overlap_accrued.amount()
    );

    // Once payment 1 settles, only coupon 2 remains accrued.
    let c1_pay = sched.coupons().next().expect("c1").get_date();
    let post_pay = assert_accrual_bit_exact(&sched, &cfg, c1_pay);
    assert!(post_pay.amount() < c1_cash && post_pay.amount() > 0.0);
}

#[test]
fn tier1_accrual_act_act_isma_long_stubs_and_act365l() {
    // ActActIsma LongFront EOM bond.
    let issue = d(2024, Month::November, 15);
    let mat = d(2026, Month::March, 31);
    let mut b_isma = CashFlowSchedule::builder();
    let _ = b_isma
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::LongFront,
                grid: finstack_quant_core::dates::GridMode::EndOfMonth,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf");
    let isma_sched = b_isma.build(None, None).expect("ISMA long front schedule");
    let cfg = [];
    let idx = AccrualIndex::build(
        &isma_sched,
        finstack_quant_core::currency::Currency::USD,
        &cfg,
    )
    .expect("ISMA AccrualIndex");
    assert_eq!(idx.get_currency(), Currency::USD);
    // Confirm the LongFront EOM stub carries genuine multi-period `nominal_dates`,
    // and guard `if end == inputs.start { return Ok(0.0); }` by querying at `as_of == issue`!
    let first_isma_accrual = &isma_sched
        .get_meta()
        .coupon_calculations
        .first()
        .expect("original ICMA parent")
        .accrual;
    assert!(
        !first_isma_accrual.get_nominal_dates().is_empty(),
        "LongFront EOM stub must carry non-empty nominal_dates (multi_period)"
    );
    let at_start = assert_accrual_bit_exact(&isma_sched, &cfg, issue);
    assert_eq!(at_start.currency(), Currency::USD);
    assert_eq!(
        at_start.amount().to_bits(),
        0.0_f64.to_bits(),
        "multi_period coupon at exact as_of == inputs.start must return 0.0 bit-exact"
    );
    let before_start = assert_accrual_bit_exact(&isma_sched, &cfg, issue - Duration::days(1));
    assert_eq!(before_start.amount().to_bits(), 0.0_f64.to_bits());
    let after_start = assert_accrual_bit_exact(&isma_sched, &cfg, issue + Duration::days(1));
    assert!(after_start.amount() > 0.0);

    for q in [
        d(2024, Month::December, 31),
        d(2025, Month::March, 31),
        d(2025, Month::June, 30),
        d(2025, Month::September, 30),
        d(2025, Month::December, 31),
    ] {
        let a = assert_accrual_bit_exact(&isma_sched, &cfg, q);
        assert!(a.amount() >= 0.0);
    }

    // Act365L spanning leap Feb 29, 2024.
    let mut b_365l = CashFlowSchedule::builder();
    let _ = b_365l
        .principal(
            usd_i(100_000),
            d(2023, Month::October, 1),
            d(2023, Month::October, 1),
            d(2024, Month::October, 1),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.04),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Act365L,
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
    let leap_sched = b_365l.build(None, None).expect("Act365L leap schedule");
    let leap_val = assert_accrual_bit_exact(&leap_sched, &cfg, d(2024, Month::April, 1));
    assert!(leap_val.amount() > 0.0);
}

#[test]
fn tier1_accrual_segmented_balance_changes_and_empty_schedule() {
    let issue = d(2025, Month::January, 1);
    let mid_draw = d(2025, Month::April, 1);
    let mat = d(2025, Month::July, 1);

    // Mid-period draw produces 2 fixed coupon segments sharing one parent accrual period.
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_draw,
                mid_draw,
                usd_i(100_000),
                usd_i(-100_000),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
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
    let seg_sched = b.build(None, None).expect("segmented schedule");
    assert_eq!(seg_sched.coupons().count(), 1, "one composite parent");
    let cfg = [Some(d(2025, Month::June, 24))];
    let cum = assert_accrual_bit_exact(&seg_sched, &cfg, d(2025, Month::May, 1));
    let ex = assert_accrual_bit_exact(&seg_sched, &cfg, d(2025, Month::June, 26));
    assert!(cum.amount() > 0.0);
    assert!(ex.amount() < 0.0);

    // Empty schedule returns 0.0 in the requested currency across extreme date bounds.
    let empty_sched = CashFlowSchedule::from_flows(
        vec![],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(500.0, Currency::EUR)
                .expect("EUR notional"),
            through_date: mat,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("empty schedule");
    let empty_cfg = [];
    let idx = AccrualIndex::build(&empty_sched, Currency::EUR, &empty_cfg).expect("empty index");
    assert_eq!(idx.get_currency(), Currency::EUR);
    for q in [
        d(2020, Month::January, 1),
        d(2025, Month::June, 15),
        d(2099, Month::December, 31),
    ] {
        let got = accrued_interest(&empty_sched, q, Currency::EUR, &empty_cfg).expect("direct");
        let got_idx = idx.get_accrued(q).expect("indexed");
        assert_eq!(got, Money::zero(Currency::EUR));
        assert_eq!(got.amount().to_bits(), got_idx.amount().to_bits());
    }
}

// ---------------------------------------------------------------------------
// Area 5: Builder, Periods, Day Counts, Amortization & Fees (5 isolated tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_builder_fixed_cash_pik_split_exact_conservation() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let sched_params =
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("usny".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 2,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");

    let build_one = |coupon_type| {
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
            .fixed_cf(FixedCouponSpec {
                coupon_type,
                rate: dec!(0.08),
                schedule: sched_params.clone(),
            })
            .expect("valid fixed cf");
        b.build(None, None).expect("build coupon_type schedule")
    };

    let cash_sched = build_one(CouponType::Cash);
    let pik_sched = build_one(CouponType::Pik);
    let split_sched = build_one(CouponType::split(dec!(0.4)).expect("cash share"));

    // Metadata populated by builder.
    assert_eq!(cash_sched.get_meta().issue_date, Some(issue));
    assert_eq!(cash_sched.get_meta().maturity, Some(mat));
    assert_eq!(cash_sched.get_meta().calendar_ids, vec!["usny"]);
    assert_eq!(
        cash_sched
            .coupons()
            .next()
            .unwrap()
            .get_accrual()
            .as_ref()
            .unwrap()
            .get_day_count(),
        DayCount::Thirty360
    );

    // Period 1 exact Decimal conservation: 1_000_000 * 0.08 * 0.5 = 40_000.
    // Split: cash = 16_000, pik = 24_000; cash + pik == 40_000 exact!
    let split_c1 = split_sched.coupons().next().expect("split c1");
    let split_p1 = split_sched
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Pik)
        .expect("split p1");
    assert_eq!(split_c1.get_amount().amount_decimal(), dec!(16000));
    assert_eq!(split_p1.get_amount(), Money::zero(Currency::USD));
    assert_eq!(
        split_p1
            .get_principal_delta()
            .expect("pik delta")
            .amount_decimal(),
        dec!(24000)
    );
    let cash_c1 = cash_sched.coupons().next().expect("whole cash coupon");
    assert_eq!(cash_c1.get_amount().amount_decimal(), dec!(40000));
    // PIK date sits on accrual_end (2025-07-01), NOT lagged payment_date (> 2025-07-01)!
    assert_eq!(split_p1.get_date(), d(2025, Month::July, 1));
    assert!(split_c1.get_date() > d(2025, Month::July, 1));

    // Full PIK compounds balance: 1_000_000 -> 1_040_000 -> 1_081_600 -> redeemed to 0.
    let pik_out = pik_sched.outstanding_by_date().expect("pik path");
    assert_eq!(pik_out[0], (issue, usd_i(1_000_000)));
    assert_eq!(pik_out[1], (d(2025, Month::July, 1), usd_i(1_040_000)));
    assert_eq!(pik_out[2], (mat, usd_i(0)));
}

#[test]
fn tier1_builder_periods_and_day_counts_act_act_isma_and_bus252() {
    // ActActIsma regular EOM + adjusted accrual + single-period equivalence.
    let isma_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::ActActIsma,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("target2".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::EndOfMonth,
        payment_lag_days: 0,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    let start = d(2025, Month::January, 31);
    let end = d(2026, Month::March, 31);
    let periods = build_periods(BuildPeriodsParams::from_schedule(
        &isma_params,
        start,
        end,
        None,
        None,
        Some(true),
    ))
    .expect("ISMA periods");
    assert_eq!(periods.len(), 3);
    assert!(periods.iter().all(|p| p.get_accrual_year_fraction() > 0.0));

    // build_single_period matches 1-period build_periods.
    let s1 = d(2025, Month::March, 31);
    let e1 = d(2025, Month::September, 30);
    let single = build_single_period(BuildPeriodsParams::from_schedule(
        &isma_params,
        s1,
        e1,
        None,
        None,
        Some(true),
    ))
    .expect("single period");
    let multi = build_periods(BuildPeriodsParams::from_schedule(
        &isma_params,
        s1,
        e1,
        None,
        None,
        Some(true),
    ))
    .expect("multi 1 period");
    assert_eq!(multi.len(), 1);
    assert_eq!(single.get_accrual_start(), multi[0].get_accrual_start());
    assert_eq!(single.get_accrual_end(), multi[0].get_accrual_end());
    assert_eq!(
        single.get_accrual_year_fraction().to_bits(),
        multi[0].get_accrual_year_fraction().to_bits()
    );

    // ICMA helpers: icma_coupon_period, icma_grid_from_dates, icma_year_fraction.
    let ref_period = icma_coupon_period(
        s1,
        e1,
        Tenor::semi_annual(),
        StubKind::None,
        finstack_quant_core::dates::GridMode::EndOfMonth,
        e1,
    )
    .expect("icma_coupon_period");
    assert_eq!(ref_period, (s1, e1));
    let pay_dates = [e1, d(2026, Month::March, 31)];
    let grid = icma_grid_from_dates(
        DayCount::ActActIsma,
        Tenor::semi_annual(),
        pay_dates,
        d(2025, Month::June, 15),
    );
    assert_eq!(grid.map(|grid| grid.coupon_period), Some(ref_period));
    let yf_isma = icma_year_fraction(
        DayCount::ActActIsma,
        Some(Tenor::semi_annual()),
        grid,
        s1,
        e1,
    )
    .expect("icma_year_fraction");
    assert!((yf_isma - 0.5).abs() < 1e-12);

    // Bus252 with target2 and contractual_accrual split additivity.
    let bus_sched = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Bus252,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("target2".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    let bus_periods = build_periods(BuildPeriodsParams::from_schedule(
        &bus_sched,
        d(2025, Month::January, 2),
        d(2026, Month::January, 2),
        None,
        None,
        Some(true),
    ))
    .expect("Bus252 periods");
    assert_eq!(bus_periods.len(), 4);
    let cal = calendar_by_id_strict("target2").expect("target2");
    let ctx = DayCountContext {
        calendar: Some(cal),
        frequency: Some(Tenor::quarterly()),
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };
    let p0 = bus_periods[0];
    let mid = d(2025, Month::February, 14);
    let left = contractual_accrual(
        DayCount::Bus252,
        (p0.get_accrual_start(), p0.get_accrual_end()),
        p0.get_accrual_start(),
        mid,
        ctx,
    )
    .expect("left");
    let right = contractual_accrual(
        DayCount::Bus252,
        (p0.get_accrual_start(), p0.get_accrual_end()),
        mid,
        p0.get_accrual_end(),
        ctx,
    )
    .expect("right");
    let full = contractual_accrual(
        DayCount::Bus252,
        (p0.get_accrual_start(), p0.get_accrual_end()),
        p0.get_accrual_start(),
        p0.get_accrual_end(),
        ctx,
    )
    .expect("full");
    assert!((left + right - full).abs() < 1e-14);

    // finstack_quant_core::dates::GridMode::QuarterlyImm quarterly schedule (3rd Wednesday of Mar/Jun/Sep/Dec).
    let imm_params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::QuarterlyImm,
        payment_lag_days: 0,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    let imm_periods = build_periods(BuildPeriodsParams::from_schedule(
        &imm_params,
        d(2025, Month::February, 1),
        d(2025, Month::December, 17),
        None,
        None,
        Some(true),
    ))
    .expect("IMM periods");
    assert_eq!(imm_periods.len(), 4);
    assert_eq!(
        imm_periods[0].get_unadjusted_end(),
        d(2025, Month::March, 19)
    );
    assert_eq!(
        imm_periods[1].get_unadjusted_end(),
        d(2025, Month::June, 18)
    );
    assert_eq!(
        imm_periods[2].get_unadjusted_end(),
        d(2025, Month::September, 17)
    );
    assert_eq!(
        imm_periods[3].get_unadjusted_end(),
        d(2025, Month::December, 17)
    );
}

#[test]
fn tier1_builder_amortization_all_variants_conservation() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2029, Month::January, 1);
    let initial = usd_i(1_000_000);
    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.06),
        schedule: annual_30360(),
    };

    let specs = vec![
        AmortizationSpec::LinearTo {
            final_notional: usd_i(200_000),
        },
        AmortizationSpec::StepRemaining {
            schedule: vec![
                (d(2026, Month::January, 1), usd_i(800_000)),
                (d(2027, Month::January, 1), usd_i(500_000)),
                (d(2028, Month::January, 1), usd_i(250_000)),
            ],
        },
        AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: Decimal::new(2, 1),
        },
        AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: Decimal::new(25, 2),
        },
        AmortizationSpec::LinearBetween {
            start: d(2026, Month::January, 1),
            end: d(2028, Month::January, 1),
        },
        // Include an off-coupon-date item (2026-06-15) alongside coupon-date items (guards collect_all_dates!).
        AmortizationSpec::CustomPrincipal {
            items: vec![
                (d(2026, Month::January, 1), usd_i(100_000)),
                (d(2026, Month::June, 15), usd_i(150_000)),
                (d(2027, Month::January, 1), usd_i(300_000)),
            ],
        },
        AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            weights: vec![1.0, 2.0, 3.0, 4.0],
            final_notional: Some(usd_i(0)),
        },
        AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        },
        AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: None,
            amortization_periods: Some(10),
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        },
    ];

    let mut built_schedules = Vec::with_capacity(specs.len());
    for (idx, amort) in specs.into_iter().enumerate() {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(initial, issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(amort)
            .expect("valid amortization")
            .fixed_cf(fixed_spec.clone())
            .expect("valid fixed cf");
        let sched = b.build(None, None).expect("build amort schedule");
        sched.validate().expect("valid amort schedule");

        let path = sched.outstanding_by_date().expect("path");
        assert_eq!(
            path.last().expect("final").1.amount_decimal(),
            Decimal::ZERO,
            "variant {idx} must finish at exact zero balance"
        );

        let repaid: Decimal = aggregate_usd(
            sched
                .get_flows()
                .iter()
                .filter(|f| f.get_kind().is_principal_like() && f.get_date() > issue)
                .map(|f| (f.get_date(), f.get_amount())),
        );
        assert_eq!(
            repaid,
            dec!(1000000),
            "variant {idx} principal conservation violated"
        );
        built_schedules.push(sched);
    }

    let amort_items = |s: &CashFlowSchedule| -> Vec<(finstack_quant_core::dates::Date, Decimal)> {
        s.get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .map(|f| (f.get_date(), f.get_amount().amount_decimal()))
            .collect()
    };
    let mat_notional = |s: &CashFlowSchedule| -> Decimal {
        aggregate_usd(
            s.get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Notional && f.get_date() == mat)
                .map(|f| (f.get_date(), f.get_amount())),
        )
    };

    // Exact non-maturity CFKind::Amortization oracles for EVERY variant (catching broken emit_amortization_on!):
    // 0: LinearTo { 200_000 } -> 4 * 200k + maturity Notional 200k
    assert_eq!(
        amort_items(&built_schedules[0]),
        vec![
            (d(2026, Month::January, 1), dec!(200000)),
            (d(2027, Month::January, 1), dec!(200000)),
            (d(2028, Month::January, 1), dec!(200000)),
            (d(2029, Month::January, 1), dec!(200000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[0]), dec!(200000));

    // 1: StepRemaining -> [200k, 300k, 250k] + maturity Notional 250k
    assert_eq!(
        amort_items(&built_schedules[1]),
        vec![
            (d(2026, Month::January, 1), dec!(200000)),
            (d(2027, Month::January, 1), dec!(300000)),
            (d(2028, Month::January, 1), dec!(250000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[1]), dec!(250000));

    // 2: PercentOfOriginalPerPeriod { 0.20 } -> 4 * 200k + maturity Notional 200k
    assert_eq!(
        amort_items(&built_schedules[2]),
        vec![
            (d(2026, Month::January, 1), dec!(200000)),
            (d(2027, Month::January, 1), dec!(200000)),
            (d(2028, Month::January, 1), dec!(200000)),
            (d(2029, Month::January, 1), dec!(200000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[2]), dec!(200000));

    // 3: PercentOfRemainingPerPeriod { 0.25 } -> [250k, 187.5k, 140.625k, 105.46875k] + maturity 316,406.25
    assert_eq!(
        amort_items(&built_schedules[3]),
        vec![
            (d(2026, Month::January, 1), dec!(250000)),
            (d(2027, Month::January, 1), dec!(187500)),
            (d(2028, Month::January, 1), dec!(140625)),
            (d(2029, Month::January, 1), dec!(105468.75)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[3]), dec!(316406.25));

    // 4: LinearBetween { 2026..2028 } -> 2 * 500k on 2027 & 2028 + 0 maturity Notional
    assert_eq!(
        amort_items(&built_schedules[4]),
        vec![
            (d(2027, Month::January, 1), dec!(500000)),
            (d(2028, Month::January, 1), dec!(500000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[4]), dec!(0));

    // 5: CustomPrincipal incl. off-coupon-date 2026-06-15 -> [100k, 150k, 300k] + maturity 450k
    assert_eq!(
        amort_items(&built_schedules[5]),
        vec![
            (d(2026, Month::January, 1), dec!(100000)),
            (d(2026, Month::June, 15), dec!(150000)),
            (d(2027, Month::January, 1), dec!(300000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[5]), dec!(450000));

    // 6: WeightedSchedule [1, 2, 3, 4] -> [100k, 200k, 300k, 400k] + 0 maturity Notional
    assert_eq!(
        amort_items(&built_schedules[6]),
        vec![
            (d(2026, Month::January, 1), dec!(100000)),
            (d(2027, Month::January, 1), dec!(200000)),
            (d(2028, Month::January, 1), dec!(300000)),
            (d(2029, Month::January, 1), dec!(400000)),
        ]
    );
    assert_eq!(mat_notional(&built_schedules[6]), dec!(0));

    // Offline annual 6% ledgers on USD 1M with four- and ten-year terms.
    // Check principal and interest separately within the sub-cent payment bound.
    for (index, ledger, balloon) in [
        (
            7,
            [
                (d(2026, Month::January, 1), 60000.0, dec!(228591.4923732734)),
                (
                    d(2027, Month::January, 1),
                    46284.510457603596,
                    dec!(242306.9819156699),
                ),
                (
                    d(2028, Month::January, 1),
                    31746.091542663402,
                    dec!(256845.4008306100),
                ),
                (
                    d(2029, Month::January, 1),
                    16335.3674928268,
                    dec!(272256.1248804466),
                ),
            ],
            dec!(-0.000000000),
        ),
        (
            8,
            [
                (d(2026, Month::January, 1), 60000.0, dec!(75867.9582203838)),
                (
                    d(2027, Month::January, 1),
                    55447.92250677697,
                    dec!(80420.0357136068),
                ),
                (
                    d(2028, Month::January, 1),
                    50622.72036396056,
                    dec!(85245.2378564233),
                ),
                (
                    d(2029, Month::January, 1),
                    45508.00609257517,
                    dec!(90359.9521278087),
                ),
            ],
            dec!(668106.816081777),
        ),
    ] {
        let schedule = &built_schedules[index];
        let coupons: Vec<_> = schedule.coupons().collect();
        let payments = amort_items(schedule);
        assert_eq!(coupons.len(), ledger.len());
        assert_eq!(payments.len(), ledger.len());
        assert!((mat_notional(schedule) - balloon).abs() < dec!(0.0001));
        for ((coupon, (date, principal)), (expected_date, interest, expected_principal)) in
            coupons.iter().zip(payments).zip(ledger)
        {
            assert_eq!(coupon.get_date(), expected_date);
            assert_eq!(date, expected_date);
            assert!((coupon.get_amount().amount() - interest).abs() < 1e-4);
            assert!((principal - expected_principal).abs() < dec!(0.0001));
        }
    }

    // Verify WeightedSchedule honors all 3 PrepaymentApplicationOrder policies with DISTINCT schedules!
    let mut order_amorts = Vec::new();
    for order in [
        PrepaymentApplicationOrder::InverseOrder,
        PrepaymentApplicationOrder::ProRata,
        PrepaymentApplicationOrder::ForwardOrder,
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(initial, issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .prepayment_application_order(order)
            .expect("valid prepayment application order")
            .amortization(AmortizationSpec::WeightedSchedule {
                start: None,
                end: None,
                weights: vec![1.0, 2.0, 3.0, 4.0],
                final_notional: Some(usd_i(0)),
            })
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2026, Month::July, 1),
                    d(2026, Month::July, 1),
                    usd_i(-200_000),
                    usd_i(200_000),
                    CFKind::PrePayment,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .fixed_cf(fixed_spec.clone())
            .expect("valid fixed cf");
        let sched = b.build(None, None).expect("weighted with prepayment");
        let repaid: Decimal = aggregate_usd(
            sched
                .get_flows()
                .iter()
                .filter(|f| f.get_kind().is_principal_like() && f.get_date() > issue)
                .map(|f| (f.get_date(), f.get_amount())),
        );
        assert_eq!(repaid, dec!(1000000));
        order_amorts.push(amort_items(&sched));
    }
    // InverseOrder reduces from the back: [100k, 200k, 300k, 200k]
    assert_eq!(
        order_amorts[0],
        vec![
            (d(2026, Month::January, 1), dec!(100000)),
            (d(2027, Month::January, 1), dec!(200000)),
            (d(2028, Month::January, 1), dec!(300000)),
            (d(2029, Month::January, 1), dec!(200000)),
        ]
    );
    // ForwardOrder credits the very next installment (2027's 200k wiped to 0): [100k, 300k, 400k]
    assert_eq!(
        order_amorts[2],
        vec![
            (d(2026, Month::January, 1), dec!(100000)),
            (d(2028, Month::January, 1), dec!(300000)),
            (d(2029, Month::January, 1), dec!(400000)),
        ]
    );
    // ProRata scales remaining [200k, 300k, 400k] by 7/9 -> distinct from both InverseOrder and ForwardOrder!
    assert_eq!(order_amorts[1].len(), 4);
    assert_eq!(
        order_amorts[1][0],
        (d(2026, Month::January, 1), dec!(100000))
    );
    for ((actual_date, actual), (date, amount)) in order_amorts[1][1..].iter().zip([
        (d(2027, Month::January, 1), dec!(155555.555555555556)),
        (d(2028, Month::January, 1), dec!(233333.333333333333)),
        (d(2029, Month::January, 1), dec!(311111.111111111111)),
    ]) {
        assert_eq!(*actual_date, date);
        assert!((*actual - amount).abs() < dec!(0.0001));
    }
    assert_ne!(order_amorts[1], order_amorts[0]);
    assert_ne!(order_amorts[1], order_amorts[2]);
}

#[test]
fn tier1_builder_floating_margin_steps_step_up_and_windows() {
    let issue = d(2025, Month::January, 15);
    let y1 = d(2026, Month::January, 15);
    let mat = d(2027, Month::January, 15);

    let market = flat_forward_market("USD-SOFR-3M", issue, 0.04, DayCount::Act360).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(d(2025, Month::January, 15), 0.055)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("series"),
    );

    let base_float = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(dec!(0)),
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

    // Build with float_margin_steps + quarterly resets + payment_splits_until + PrincipalExchange::None + a dated build.
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .principal_exchange(PrincipalExchange::None)
        .expect("valid principal exchange")
        .float_margin_steps(&[(y1, dec!(250))], base_float.clone())
        .expect("valid float margin steps")
        .payment_splits_until(&[
            (y1, CouponType::Cash),
            (mat, CouponType::split(dec!(0.5)).expect("cash share")),
        ])
        .expect("valid payment split program");
    let sched = b
        .build(Some(&market), Some(d(2025, Month::February, 1)))
        .expect("build");
    // PrincipalExchange::None emits no Notional rows.
    assert!(
        sched
            .get_flows()
            .iter()
            .all(|f| f.get_kind() != CFKind::Notional)
    );
    assert!(
        sched
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Pik)
    );

    // StepUpCouponSpec with MULTIPLE steps falling between two consecutive periods (guards O(N+S) while-loop!):
    let mut b_step = CashFlowSchedule::builder();
    let _ = b_step
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: dec!(0.04),
            step_schedule: vec![
                (d(2025, Month::April, 1), dec!(0.05)),
                (d(2025, Month::August, 1), dec!(0.06)),
                (y1, dec!(0.075)),
            ],
            schedule: annual_30360(),
        })
        .expect("valid step up cf");
    let step_sched = b_step.build(None, None).expect("multi-step step_up");
    let step_rates: Vec<f64> = step_sched
        .coupons()
        .map(|f| f.get_rate().expect("rate"))
        .collect();
    assert_eq!(
        step_rates,
        vec![0.04, 0.075],
        "multi-step pointer must advance past all intervening steps to 7.5%"
    );

    // Nested payment windows: default Cash over [2025, 2029), outer [2025, 2028) Split(0.5, 0.5),
    // inner [2026, 2027) Pik -> Y1 Split, Y2 Pik (innermost wins!), Y3 Split, Y4 Cash!
    let y0 = d(2025, Month::January, 1);
    let y1_n = d(2026, Month::January, 1);
    let y2_n = d(2027, Month::January, 1);
    let y3_n = d(2028, Month::January, 1);
    let y4_n = d(2029, Month::January, 1);
    let mut b_nested = CashFlowSchedule::builder();
    let _ = b_nested
        .principal(usd_i(100_000), y0, y0, y4_n)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.10),
            schedule: annual_30360(),
        })
        .expect("valid fixed cf")
        .add_payment_window(y0, y3_n, CouponType::split(dec!(0.5)).expect("cash share"))
        .expect("valid add payment window")
        .add_payment_window(y1_n, y2_n, CouponType::Pik)
        .expect("valid add payment window");
    let nested_sched = b_nested.build(None, None).expect("nested payment windows");
    let has_kind_on = |dt, kind| {
        nested_sched
            .get_flows()
            .iter()
            .any(|f| f.get_date() == dt && f.get_kind() == kind)
    };
    // Y1 (2026-01-01): outer Split -> both Fixed + Pik!
    assert!(has_kind_on(y1_n, CFKind::Fixed) && has_kind_on(y1_n, CFKind::Pik));
    // Y2 (2027-01-01): inner Pik overrides outer Split -> Pik ONLY (no cash Fixed)!
    assert!(!has_kind_on(y2_n, CFKind::Fixed) && has_kind_on(y2_n, CFKind::Pik));
    // Y3 (2028-01-01): back to outer Split -> both Fixed + Pik!
    assert!(has_kind_on(y3_n, CFKind::Fixed) && has_kind_on(y3_n, CFKind::Pik));
    // Y4 (2029-01-01): back to default Cash -> Fixed ONLY (no Pik)!
    assert!(has_kind_on(y4_n, CFKind::Fixed) && !has_kind_on(y4_n, CFKind::Pik));
    // By hand, 10% of 100,000, 105,000, 115,500 and 121,275 in turn. A PIK row
    // pays nothing and adds its interest to the principal repaid at maturity.
    let rows = |kind| -> Vec<(time::Date, f64)> {
        nested_sched
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == kind && flow.get_date() > y0)
            .map(|flow| {
                let amount = match kind {
                    CFKind::Pik => flow.get_principal_delta().expect("capitalized interest"),
                    _ => flow.get_amount(),
                };
                (flow.get_date(), amount.amount())
            })
            .collect()
    };
    assert_eq!(
        rows(CFKind::Fixed),
        [(y1_n, 5_000.0), (y3_n, 5_775.0), (y4_n, 12_127.5)]
    );
    assert_eq!(
        rows(CFKind::Pik),
        [(y1_n, 5_000.0), (y2_n, 10_500.0), (y3_n, 5_775.0)]
    );
    assert_eq!(rows(CFKind::Notional), [(y4_n, 121_275.0)]);
    let cash: Vec<(time::Date, f64)> = nested_sched
        .get_settlements(time::Date::MIN, true)
        .expect("dated cash")
        .iter()
        .filter(|(date, _)| *date > y0)
        .map(|(date, amount)| (*date, amount.amount()))
        .collect();
    assert_eq!(
        cash,
        [
            (y1_n, 5_000.0),
            (y3_n, 5_775.0),
            (y4_n, 12_127.5),
            (y4_n, 121_275.0)
        ]
    );

    // Sweep-line tie-break nesting over [y0, y4_n):
    // - Same-start nested windows registered INNER-FIRST: [y0, y1_n) Pik BEFORE [y0, y3_n) Split
    //   (guards `(start, Reverse(end))` sort tie-break regardless of registration order).
    // - Same-end nested window: [y2_n, y3_n) Pik inside [y0, y3_n) Split
    //   (guards `while` vs `if` stack pop at shared end y3_n so outer Split does NOT leak into Y4!).
    let mut b_tie_nested = CashFlowSchedule::builder();
    let _ = b_tie_nested
        .principal(usd_i(100_000), y0, y0, y4_n)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.10),
            schedule: annual_30360(),
        })
        .expect("valid fixed cf")
        .add_payment_window(y0, y1_n, CouponType::Pik)
        .expect("valid add payment window")
        .add_payment_window(y0, y3_n, CouponType::split(dec!(0.5)).expect("cash share"))
        .expect("valid add payment window")
        .add_payment_window(y2_n, y3_n, CouponType::Pik)
        .expect("valid add payment window");
    let tie_sched = b_tie_nested
        .build(None, None)
        .expect("same-start inner-first & same-end nested payment windows");
    let tie_has = |dt, kind| {
        tie_sched
            .get_flows()
            .iter()
            .any(|f| f.get_date() == dt && f.get_kind() == kind)
    };
    // Y1 (2026-01-01): inner [y0, y1) Pik overrides outer [y0, y3) Split -> Pik ONLY!
    assert!(
        !tie_has(y1_n, CFKind::Fixed) && tie_has(y1_n, CFKind::Pik),
        "Y1 must be Pik only (same-start inner-first)"
    );
    // Y2 (2027-01-01): outer [y0, y3) Split -> both Fixed + Pik!
    assert!(
        tie_has(y2_n, CFKind::Fixed) && tie_has(y2_n, CFKind::Pik),
        "Y2 must be Split (Fixed + Pik)"
    );
    // Y3 (2028-01-01): inner [y2, y3) Pik overrides outer [y0, y3) Split -> Pik ONLY!
    assert!(
        !tie_has(y3_n, CFKind::Fixed) && tie_has(y3_n, CFKind::Pik),
        "Y3 must be Pik only (same-end inner)"
    );
    // Y4 (2029-01-01): both [y0, y3) and [y2, y3) expire at y3 -> default Cash ONLY (no Split leak)!
    assert!(
        tie_has(y4_n, CFKind::Fixed) && !tie_has(y4_n, CFKind::Pik),
        "Y4 must be Cash only (no outer Split leak past shared end y3)"
    );

    let mut b_win = CashFlowSchedule::builder();
    let _ = b_win
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_fixed_window(
            issue,
            y1,
            FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: annual_30360(),
            },
        )
        .expect("valid add fixed window")
        .add_floating_window(
            y1,
            mat,
            FloatingCouponSpec {
                schedule: annual_30360(),
                ..base_float
            },
        )
        .expect("valid add floating window")
        .add_payment_window(issue, y1, CouponType::Pik)
        .expect("valid add payment window");
    let win_sched = b_win
        .build(Some(&market), Some(issue))
        .expect("windowed schedule");
    assert!(
        win_sched
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Pik)
    );
    assert!(
        win_sched
            .get_flows()
            .iter()
            .any(|f| f.get_kind() == CFKind::Floating)
    );

    // Verify calculate_floating_rate gearing modes and index vs all-in bounds.
    let params_inc = RateControls {
        spread_bp: rust_decimal::Decimal::new(1000, 1),
        gearing: rust_decimal::Decimal::new(20, 1),
        gearing_includes_spread: true,
        index_floor_bp: Some(rust_decimal::Decimal::new(2000, 1)),
        index_cap_bp: Some(rust_decimal::Decimal::new(5000, 1)),
        all_in_floor_bp: Some(rust_decimal::Decimal::new(5000, 1)),
        all_in_cap_bp: Some(rust_decimal::Decimal::new(11000, 1)),
    };
    // Index 0.01 floored to 0.02 -> (0.02 + 0.01) * 2 = 0.06 (inside [0.05, 0.11]).
    assert!(
        (calculate_floating_rate(0.01, &params_inc)
            .expect("contractual rate")
            .as_f64()
            - 0.06)
            .abs()
            < 1e-12
    );
    let params_exc = RateControls {
        gearing_includes_spread: false,
        ..params_inc
    };
    // Index 0.01 floored to 0.02 -> (0.02 * 2) + 0.01 = 0.05.
    assert!(
        (calculate_floating_rate(0.01, &params_exc)
            .expect("contractual rate")
            .as_f64()
            - 0.05)
            .abs()
            < 1e-12
    );
}

#[test]
fn tier1_builder_fees_fixed_periodic_integrated_undrawn_and_tiers() {
    let issue = d(2025, Month::January, 1);
    let mid = d(2025, Month::July, 1);
    let mat = d(2026, Month::January, 1);
    let pre_issue = d(2024, Month::December, 20);

    // DDTL: opening 400k, additional 400k draw at mid-year (commitment = 1M).
    let build_fee_sched = |basis: FeeAccrualBasis, base: FeeBase| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(400_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    mid,
                    mid,
                    usd_i(400_000),
                    usd_i(-400_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .fee(FeeSpec::Fixed {
                date: pre_issue,
                amount: usd_i(1_500),
            })
            .expect("valid fee")
            .fee(FeeSpec::Fixed {
                date: issue,
                amount: usd_i(-250), // negative rebate permitted
            })
            .expect("valid fee")
            .fee(FeeSpec::PeriodicBp {
                base,
                bp: dec!(100), // 1.00%
                frequency: Tenor::annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                accrual_basis: basis,
            })
            .expect("valid fee");
        b.build(None, None).expect("fee schedule")
    };

    // At 100 bp on two equal half-years, drawn balances are USD 400k
    // and 800k. Remaining commitments are USD 600k and 200k, respectively.
    for (basis, base, expected) in [
        (FeeAccrualBasis::Opening, FeeBase::Drawn, usd_i(4_000)),
        (FeeAccrualBasis::Integrated, FeeBase::Drawn, usd_i(6_000)),
        (
            FeeAccrualBasis::Integrated,
            FeeBase::Undrawn {
                commitment: usd_i(1_000_000),
            },
            usd_i(4_000),
        ),
    ] {
        let schedule = build_fee_sched(basis, base);
        let fees: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fee)
            .map(|f| (f.get_date(), f.get_amount()))
            .collect();
        assert_eq!(
            fees,
            [
                (pre_issue, usd_i(1_500)),
                (issue, usd_i(-250)),
                (mat, expected),
            ]
        );
    }

    // evaluate_fee_tiers across empty, below-lowest, exact threshold, and above-highest.
    let tiers = vec![
        FeeTier {
            threshold: dec!(0.25),
            bp: dec!(15),
        },
        FeeTier {
            threshold: dec!(0.50),
            bp: dec!(30),
        },
        FeeTier {
            threshold: dec!(0.75),
            bp: dec!(50),
        },
    ];
    assert_eq!(evaluate_fee_tiers(&[], dec!(0.50)).expect("empty"), None);
    assert_eq!(evaluate_fee_tiers(&tiers, dec!(0.24)).expect("below"), None);
    assert_eq!(
        evaluate_fee_tiers(&tiers, dec!(0.25)).expect("exact 1"),
        Some(dec!(15))
    );
    assert_eq!(
        evaluate_fee_tiers(&tiers, dec!(0.60)).expect("mid"),
        Some(dec!(30))
    );
    assert_eq!(
        evaluate_fee_tiers(&tiers, dec!(1.00)).expect("top"),
        Some(dec!(50))
    );
}

// ---------------------------------------------------------------------------
// Area 9: Credit-Rate Specs (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_credit_rate_conversions_and_constants() {
    assert_eq!(PSA_RAMP_MONTHS, 30);
    assert!((PSA_TERMINAL_CPR - 0.06).abs() < 1e-15);
    assert!((SDA_PEAK_CDR - 0.006).abs() < 1e-15);

    for annual in [0.0, 0.005, 0.06, 0.25, 0.75, 1.0] {
        let m = annual_to_monthly(annual).expect("annual_to_monthly");
        let back = monthly_to_annual(m).expect("monthly_to_annual");
        assert!(
            (back - annual).abs() < 1e-14,
            "roundtrip failed for {annual}"
        );
    }
    // Published PSA CPR checks: 100% PSA at month 15 = 3%, month 30 = 6%, month 60 = 6%.
    assert!(
        (PrepaymentModelSpec::psa(1.0)
            .expect("valid speed")
            .smm(15)
            .expect("psa 15")
            - 0.002535048613836719)
            .abs()
            < 1e-15
    );
    assert!(
        (PrepaymentModelSpec::psa(1.0)
            .expect("valid speed")
            .smm(30)
            .expect("psa 30")
            - 0.005143012831822946)
            .abs()
            < 1e-15
    );
    assert!(
        (PrepaymentModelSpec::psa(1.0)
            .expect("valid speed")
            .smm(60)
            .expect("psa 60")
            - 0.005143012831822946)
            .abs()
            < 1e-15
    );
    // High speed caps at 1.0.
    assert_eq!(
        PrepaymentModelSpec::psa(20.0)
            .expect("valid speed")
            .smm(30)
            .expect("psa cap"),
        1.0
    );

    // Fabozzi ABS formula: speed / (1 - speed * (m - 1)).
    let smm_1 = abs_to_smm(0.015, 1).expect("abs m1");
    let smm_10 = abs_to_smm(0.015, 10).expect("abs m10");
    assert!((smm_1 - 0.015).abs() < 1e-15);
    assert!((smm_10 - 0.017341040462427744).abs() < 1e-15);
}

#[test]
fn tier1_prepayment_all_five_variants() {
    let constant = PrepaymentModelSpec::constant_cpr(0.08).expect("valid model");
    constant.validate().expect("constant validate");
    assert!((constant.smm(1).expect("const m1") - 0.00692438262829944).abs() < 1e-15);
    assert_eq!(
        constant.smm(1).expect("m1").to_bits(),
        constant.smm(120).expect("m120").to_bits()
    );

    let psa = PrepaymentModelSpec::psa(1.5).expect("valid model");
    psa.validate().expect("psa validate");
    assert!(psa.smm(1).expect("psa m1") < psa.smm(30).expect("psa m30"));
    assert_eq!(
        psa.smm(30).expect("psa m30").to_bits(),
        psa.smm(60).expect("psa m60").to_bits()
    );

    let cmbs = PrepaymentModelSpec::lockout(24, 0.12).expect("valid model");
    cmbs.validate().expect("cmbs validate");
    assert_eq!(cmbs.smm(1).expect("lockout 1"), 0.0);
    assert_eq!(cmbs.smm(24).expect("lockout 24"), 0.0);
    assert!((cmbs.smm(25).expect("post 25") - 0.010596241035319002).abs() < 1e-15);

    let abs = PrepaymentModelSpec::abs(0.02).expect("valid model");
    abs.validate().expect("abs validate");
    assert!(abs.smm(1).expect("abs 1") < abs.smm(25).expect("abs 25"));
    assert_eq!(abs.smm(50).expect("abs exhaustion"), 1.0);

    let vec_spec = PrepaymentModelSpec::vector(vec![0.02, 0.04, 0.06]).expect("valid model");
    vec_spec.validate().expect("vec validate");
    assert!((vec_spec.smm(2).expect("v2") - 0.0033960531989175873).abs() < 1e-15);
    // Hold-last past vector end.
    assert_eq!(
        vec_spec.smm(3).expect("v3").to_bits(),
        vec_spec.smm(99).expect("v99").to_bits()
    );
}

#[test]
fn tier1_default_rate_based_constant_sda_vector() {
    let c = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
    c.validate().expect("constant cdr");
    assert_eq!(c.get_target(12).expect("cdf"), None);
    assert!(c.mdr(12, Some(0.5)).is_err());

    // 100% SDA across all 4 piecewise regimes:
    // 1..=30 ramp, 31..=60 plateau (0.6%), 61..=120 decline, >120 terminal (0.03%).
    let sda = DefaultModelSpec::sda_age(1.0).expect("valid model");
    sda.validate().expect("sda 100");
    assert_eq!(sda.get_target(30).expect("cdf"), None);
    let m15 = sda.mdr(15, None).expect("m15");
    let m30 = sda.mdr(30, None).expect("m30");
    let m45 = sda.mdr(45, None).expect("m45");
    let m60 = sda.mdr(60, None).expect("m60");
    let m90 = sda.mdr(90, None).expect("m90");
    let m120 = sda.mdr(120, None).expect("m120");
    let m240 = sda.mdr(240, None).expect("m240");
    assert!(m15 < m30);
    assert_eq!(m30.to_bits(), m45.to_bits());
    assert_eq!(m45.to_bits(), m60.to_bits());
    assert!(m60 > m90 && m90 > m120);
    assert_eq!(m120.to_bits(), m240.to_bits());
    assert!((m30 - 0.0005013802940021463).abs() < 1e-15);
    assert!((m120 - 2.5003438158998326e-05).abs() < 1e-15);

    let vec_cdr = DefaultModelSpec::vector(vec![0.01, 0.03]).expect("valid model");
    vec_cdr.validate().expect("vec cdr");
    assert_eq!(
        vec_cdr.mdr(2, None).expect("m2").to_bits(),
        vec_cdr.mdr(60, None).expect("hold last").to_bits()
    );
}

#[test]
fn tier1_default_target_based_cumulative_loss_and_timing() {
    // Timing model: 2-year 10% cumulative defaults, 40% Year 1 / 60% Year 2.
    let timing = DefaultModelSpec::timing(0.10, vec![40.0, 60.0]).expect("valid model");
    timing.validate().expect("timing validate");
    assert_eq!(timing.get_target(0).expect("m0"), Some(0.0));
    assert!((timing.get_target(12).expect("m12").expect("some") - 0.04).abs() < 1e-14);
    assert!((timing.get_target(24).expect("m24").expect("some") - 0.10).abs() < 1e-14);
    assert_eq!(timing.mdr(25, Some(0.9)).expect("post-horizon"), 0.0);

    // Monthly default rates for the two-year 40/60 allocation. Offline
    // rational ledger including the shrinking denominator for surviving loans.
    for (m, capacity, expected) in [
        (1, 1.0, 0.0033333333333333335),
        (2, 0.9966666666666667, 0.003344481605351171),
        (3, 0.9933333333333333, 0.0033557046979865775),
        (4, 0.99, 0.0033670033670033673),
        (5, 0.9866666666666667, 0.0033783783783783786),
        (6, 0.9833333333333333, 0.0033898305084745766),
        (7, 0.98, 0.0034013605442176874),
        (8, 0.9766666666666667, 0.0034129692832764505),
        (9, 0.9733333333333334, 0.0034246575342465756),
        (10, 0.97, 0.0034364261168384883),
        (11, 0.9666666666666667, 0.003448275862068966),
        (12, 0.9633333333333334, 0.0034602076124567475),
        (13, 0.96, 0.005208333333333334),
        (14, 0.955, 0.005235602094240838),
        (15, 0.95, 0.005263157894736842),
        (16, 0.945, 0.005291005291005292),
        (17, 0.94, 0.0053191489361702135),
        (18, 0.935, 0.005347593582887701),
        (19, 0.93, 0.005376344086021506),
        (20, 0.925, 0.005405405405405406),
        (21, 0.92, 0.005434782608695653),
        (22, 0.915, 0.00546448087431694),
        (23, 0.91, 0.005494505494505495),
        (24, 0.905, 0.005524861878453039),
    ] {
        assert!((timing.mdr(m, Some(capacity)).expect("monthly default") - expected).abs() < 1e-12);
    }

    // CumulativeLoss model (percentage units, severity = 0.5 -> 2x default fraction).
    let cum_loss =
        DefaultModelSpec::cumulative_loss(vec![0.5, 1.5, 3.0], 0.5).expect("valid model");
    cum_loss.validate().expect("cum_loss validate");
    assert_eq!(cum_loss.get_target(0).expect("m0"), Some(0.0));
    // Month 1: 0.5% loss / 0.5 severity = 1.0% defaults = 0.01.
    assert!((cum_loss.get_target(1).expect("m1").expect("some") - 0.01).abs() < 1e-14);
    assert!((cum_loss.get_target(3).expect("m3").expect("some") - 0.06).abs() < 1e-14);
    // Hold-last tail -> zero marginal default after month 3.
    assert_eq!(cum_loss.mdr(4, Some(0.94)).expect("tail"), 0.0);

    // Par-build surviving fraction > 1.0 is supported cleanly.
    let mdr_par_build = cum_loss.mdr(2, Some(1.25)).expect("par build");
    // Month 2 delta = (0.03 - 0.01) = 0.02; 0.02 / 1.25 = 0.016.
    assert!((mdr_par_build - 0.016).abs() < 1e-14);
}

#[test]
fn tier1_recovery_flat_and_severity_vector_hold_last() {
    let flat = RecoveryModelSpec::constant(0.45, 12).expect("valid model");
    flat.validate().expect("flat validate");
    assert_eq!(flat.get_lag_months(), 12);
    assert_eq!(flat.get_rate(1).expect("r1"), 0.45);
    assert_eq!(flat.get_rate(120).expect("r120"), 0.45);

    let vec_rec = RecoveryModelSpec::vector(vec![0.30, 0.55, 0.70], 6).expect("valid model");
    vec_rec.validate().expect("vec_rec validate");
    assert!((vec_rec.get_rate(1).expect("m1") - 0.70).abs() < 1e-15);
    assert!((vec_rec.get_rate(2).expect("m2") - 0.45).abs() < 1e-15);
    assert!((vec_rec.get_rate(3).expect("m3") - 0.30).abs() < 1e-15);
    // Hold-last past end of vector.
    assert_eq!(
        vec_rec.get_rate(3).expect("m3").to_bits(),
        vec_rec.get_rate(360).expect("m360").to_bits()
    );

    let wire = serde_json::to_string(&vec_rec).expect("serialize recovery");
    let parsed: RecoveryModelSpec = serde_json::from_str(&wire).expect("deserialize recovery");
    assert_eq!(parsed.get_lag_months(), 6);
    assert_eq!(
        parsed.get_rate(2).expect("parsed m2").to_bits(),
        vec_rec.get_rate(2).expect("orig m2").to_bits()
    );
}
