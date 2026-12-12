//! Tier 5 adversarial regression tests for M4 Builder Pipeline, Compiler, Date-Gen,
//! ICMA, Fixed/Fee/Term, `LevelPayment`, `payoff_to`, `ResolvedTermConventions`,
//! `resolve_joint_calendar`, and `observed_published_fixing`, closing Challenger 2
//! `GAP-1`, `GAP-2`, `GAP-3`, and `GAP-8`.

use std::collections::BTreeSet;

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    LevelPaymentResetPolicy, OvernightIndexConstraintApplication, PrincipalEventSpec, RollRule,
    ScheduleParams, StepUpCouponSpec, icma_coupon_period, icma_year_fraction,
    observed_published_fixing, term_reset_date, term_reset_starts,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, InputError};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{
    annual_30360, assert_validation_err_contains, d, money_dec, quarterly_act360, usd_dec, usd_i,
};

fn custom_float_spec(
    index_id: &str,
    curve_id: &str,
    spread_bp: Decimal,
    calendar_id: &str,
    fixing_calendar_id: Option<&str>,
) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: index_id.into(),
            forward_curve_id: CurveId::new(curve_id),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            reset_lag_days: 2,
            fixing_calendar_id: fixing_calendar_id.map(Into::into),
            index_tenor: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: calendar_id.into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
    }
}

// ---------------------------------------------------------------------------
// GAP-1: FloatInputs::Multi, fee_overflow (>4), 128B fixing heap fallback,
//        CalendarCache eviction (>=3 cals), ActActIsma periodic fee, 0-bp undrawn
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap1_multi_curve_fee_overflow_128b_fixing_calendar_eviction_and_isma_undrawn_fee() {
    let y0 = d(2025, Month::January, 15);
    let y1 = d(2026, Month::January, 15);
    let y2 = d(2027, Month::January, 15);
    let y3 = d(2028, Month::January, 15);
    let y4 = d(2029, Month::January, 15);
    let draw_date = d(2025, Month::March, 1);

    // 121 chars + "FIXING:" (7) == 128 bytes exact stack cap; 122 chars + 7 == 129 bytes heap fallback.
    let idx_121 = "L".repeat(121);
    let idx_122 = "M".repeat(122);
    let series_121 = format!("FIXING:{idx_121}");
    let series_122 = format!("FIXING:{idx_122}");

    let fwd_a = ForwardCurve::flat("FWD-A", y0, 0.030, DayCount::Act360).expect("FWD-A");
    let fwd_b = ForwardCurve::flat("FWD-B", y0, 0.045, DayCount::Act360).expect("FWD-B");
    let fwd_c = ForwardCurve::flat("FWD-C", y0, 0.060, DayCount::Act360).expect("FWD-C");

    let market_full = MarketContext::new()
        .insert(fwd_a)
        .expect("insert A")
        .insert(fwd_b)
        .expect("insert B")
        .insert(fwd_c)
        .expect("insert C")
        .insert_series(
            ScalarTimeSeries::new(
                &series_121,
                vec![
                    (d(2025, Month::January, 13), 0.0325),
                    (d(2025, Month::April, 11), 0.0330),
                    (d(2025, Month::July, 11), 0.0335),
                    (d(2025, Month::October, 10), 0.0340),
                ],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("series 121 full"),
        )
        .insert_series(
            ScalarTimeSeries::new(
                &series_122,
                vec![(d(2026, Month::January, 13), 0.0475)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("series 122"),
        );

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(usd_i(1_000_000), y0, y4)
        // Intraperiod DDTL draw -> exercises `BalanceSegments::Many` across fees & coupons.
        .add_principal_event(PrincipalEventSpec::new(
            draw_date,
            draw_date,
            usd_i(250_000),
            CFKind::Notional,
        ))
        // 4 floating windows exercising FloatInputs::Multi dedup + CalendarCache >=3 eviction:
        .add_floating_window(
            y0,
            y1,
            custom_float_spec(&idx_121, "FWD-A", dec!(50), "usny", Some("usny")),
        )
        .add_floating_window(
            y1,
            y2,
            custom_float_spec(&idx_122, "FWD-B", dec!(75), "target2", Some("target2")),
        )
        .add_floating_window(
            y2,
            y3,
            custom_float_spec("CUSTOM-C", "FWD-C", dec!(100), "gblo", Some("gblo")),
        )
        // Repeats ("FWD-A", idx_121) -> hits `seen.get(&key)` reuse + evicts/re-resolves "usny" & "jpto".
        .add_floating_window(
            y3,
            y4,
            custom_float_spec(&idx_121, "FWD-A", dec!(125), "usny", Some("jpto")),
        );

    // Attach 6 FeeSpec::PeriodicBp legs (> 4 -> PipelineCursors::fee_overflow) across 5 distinct
    // calendars, Drawn/Undrawn, PointInTime/TimeWeightedAverage, and DayCount::ActActIsma + LongFront.
    let fee_specs = [
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(20),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: usd_i(2_000_000),
            },
            bp: dec!(15),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "target2".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::PointInTime,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(10),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::ActActIsma,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "gblo".into(),
            stub: StubKind::LongFront,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: usd_i(2_000_000),
            },
            bp: dec!(25),
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "jpto".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(30),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::PointInTime,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(12),
            frequency: Tenor::quarterly(),
            day_count: DayCount::ActActIsma,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "usny".into(),
            stub: StubKind::LongFront,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        },
    ];
    for fs in &fee_specs {
        let _ = builder.fee(fs.clone());
    }

    let as_of = d(2026, Month::January, 14);
    let sched = builder
        .build_as_of(&market_full, as_of)
        .expect("4-curve 6-fee schedule must build cleanly");
    sched.validate().expect("schedule validates");

    // Verify sorted deduplicated coupon-schedule calendar_ids (`"gblo"`, `"target2"`, `"usny"`).
    assert_eq!(
        sched.get_meta().calendar_ids,
        vec!["gblo", "target2", "usny"]
    );

    // Verify per-window coupon rates match exact realized fixings & curves:
    let coupons: Vec<_> = sched.coupons().collect();
    let q1_2025: Vec<_> = coupons
        .iter()
        .filter(|f| f.get_date() == d(2025, Month::April, 15))
        .collect();
    assert_eq!(
        q1_2025.len(),
        2,
        "Q1 2025 must split into 2 balance segments"
    );
    for f in q1_2025 {
        assert!((f.get_rate().expect("rate") - 0.0375).abs() < 1e-12);
    }
    // Q1 2026 (122-char heap fallback) uses realized fixing 0.0475 + 0.0075 = 0.0550!
    let q1_2026 = coupons
        .iter()
        .find(|f| f.get_date() == d(2026, Month::April, 15))
        .expect("Q1 2026");
    assert!((q1_2026.get_rate().expect("rate") - 0.0550).abs() < 1e-12);
    let y3_c = coupons
        .iter()
        .find(|f| {
            f.get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_start() >= y2)
        })
        .expect("Y3 Q1");
    let y4_c = coupons
        .iter()
        .find(|f| {
            f.get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_start() >= y3)
        })
        .expect("Y4 Q1");
    let fwd_c_curve = market_full.get_forward("FWD-C").expect("FWD-C in market");
    let fwd_a_curve = market_full.get_forward("FWD-A").expect("FWD-A in market");
    let y3_acc = y3_c.get_accrual().as_ref().expect("Y3 Q1 accrual");
    let y4_acc = y4_c.get_accrual().as_ref().expect("Y4 Q1 accrual");
    let expected_y3_rate = fwd_c_curve
        .rate_between_dates(
            y3_acc.get_start(),
            y3_acc.get_end(),
            y3_acc.year_fraction().expect("y3 yf"),
        )
        .expect("FWD-C rate")
        + 0.0100;
    let expected_y4_rate = fwd_a_curve
        .rate_between_dates(
            y4_acc.get_start(),
            y4_acc.get_end(),
            y4_acc.year_fraction().expect("y4 yf"),
        )
        .expect("FWD-A rate")
        + 0.0125;
    assert!(
        (y3_c.get_rate().expect("y3 rate") - expected_y3_rate).abs() < 1e-12,
        "Y3 Q1 rate mismatch: got {:?}, expected {expected_y3_rate}",
        y3_c.get_rate()
    );
    assert!(
        (y4_c.get_rate().expect("y4 rate") - expected_y4_rate).abs() < 1e-12,
        "Y4 Q1 rate mismatch: got {:?}, expected {expected_y4_rate}",
        y4_c.get_rate()
    );

    // Verify all 6 fee legs emitted, their total equals the sum of individual fee builds,
    // AND independently verify analytical ActActIsma + LongFront + Drawn/Undrawn fee amounts.
    let fee_flows: Vec<_> = sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fee)
        .collect();
    let fee_total: Decimal = fee_flows
        .iter()
        .map(|f| f.get_amount().amount_decimal())
        .sum();
    let mut expected_fee_total = Decimal::ZERO;
    for fs in &fee_specs {
        let mut single_b = CashFlowSchedule::builder();
        let _ = single_b
            .principal(usd_i(1_000_000), y0, y4)
            .add_principal_event(PrincipalEventSpec::new(
                draw_date,
                draw_date,
                usd_i(250_000),
                CFKind::Notional,
            ))
            .fee(fs.clone());
        let s = single_b.build(None).expect("single fee build");
        expected_fee_total += s
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fee)
            .map(|f| f.get_amount().amount_decimal())
            .sum::<Decimal>();
    }
    assert_eq!(
        fee_total, expected_fee_total,
        "6-fee overflow total must match sum of individual fee builds exactly"
    );

    // Independent analytical verification for ActActIsma + LongFront semi-annual (10 bp, Leg 2)
    // and quarterly (12 bp, Leg 5) fees across the 2025-03-01 draw boundary:
    let leg2_flows: Vec<_> = fee_flows
        .iter()
        .filter(|f| {
            f.get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_day_count() == DayCount::ActActIsma)
                && f.get_amount().amount_decimal() != dec!(150)
                && f.get_amount().amount_decimal() != dec!(187.5)
                && f.get_amount().amount_decimal() != dec!(375)
        })
        .collect();
    // Leg 2 has 9 flows (S1 split across 2025-03-01 on 181-day S1 + 7 regular 625.00 periods).
    assert_eq!(
        leg2_flows.len(),
        9,
        "ActActIsma semi-annual leg must emit 9 flows"
    );
    let leg2_sum: Decimal = leg2_flows
        .iter()
        .map(|f| f.get_amount().amount_decimal())
        .sum();
    // S1 = [2025-01-15, 2025-07-15) = 181 days; [Jan 15..Mar 1) = 45 days; [Mar 1..Jul 15) = 136 days.
    let analytical_leg2 = dec!(1_000_000) * dec!(0.0010) * dec!(0.5) * dec!(45) / dec!(181)
        + dec!(1_250_000) * dec!(0.0010) * dec!(0.5) * dec!(136) / dec!(181)
        + dec!(7) * dec!(1_250_000) * dec!(0.0010) * dec!(0.5);
    assert!(
        (leg2_sum - analytical_leg2).abs() <= dec!(0.000000000001),
        "ActActIsma semi-annual analytical mismatch: got {leg2_sum}, expected {analytical_leg2}"
    );

    // Every single ActActIsma quarterly flow (Leg 5, 12 bp) is identifiable by Q1 2025 split = 150 + 187.50
    // and regular quarterly flows = 375:
    let isma_all_sum: Decimal = fee_flows
        .iter()
        .filter(|f| {
            f.get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_day_count() == DayCount::ActActIsma)
        })
        .map(|f| f.get_amount().amount_decimal())
        .sum();
    let analytical_leg5 = dec!(150) + dec!(187.5) + dec!(15) * dec!(375);
    assert!(
        (isma_all_sum - analytical_leg2 - analytical_leg5).abs() <= dec!(0.000000000001),
        "ActActIsma total (Leg 2 + Leg 5) analytical mismatch: got {isma_all_sum}, expected {}",
        analytical_leg2 + analytical_leg5
    );

    // 2. `FeeBase::Undrawn` commitment currency mismatch MUST still fail when `bp == 0`!
    let mut bad_fee_b = CashFlowSchedule::builder();
    let _ = bad_fee_b
        .principal(usd_i(1_000), y0, y1)
        .fee(FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: money_dec(dec!(2000), Currency::EUR),
            },
            bp: Decimal::ZERO,
            frequency: Tenor::annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::PointInTime,
        });
    assert_validation_err_contains(bad_fee_b.build(None), "commitment currency");
}

// ---------------------------------------------------------------------------
// GAP-2: Mixed Float-to-Fixed LevelPayment, Overnight CachedFloatProjections
//        multi-segment fallback + RateCutoff, fixed multi-seg & Split neg-amort,
//        step_up_cf edge cases, and term_reset_starts + initial=0 DDTL
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap2_mixed_float_fixed_overnight_stepup_level_payment_and_neg_amort() {
    let y0 = d(2025, Month::January, 15);
    let y1 = d(2026, Month::January, 15);
    let y2 = d(2027, Month::January, 15);

    let steep_term = ForwardCurve::builder("USD-STEEP-3M")
        .base_date(y0)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.5, (-0.01_f64).exp()),
            (1.0, (-0.025_f64).exp()),
            (1.5, (-0.20_f64).exp()),
            (2.0, (-0.38_f64).exp()),
            (2.5, (-0.56_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("steep term");
    let steep_on = ForwardCurve::builder("USD-SOFR")
        .base_date(y0)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.5, (-0.01_f64).exp()),
            (1.0, (-0.025_f64).exp()),
            (1.5, (-0.20_f64).exp()),
            (2.0, (-0.38_f64).exp()),
            (2.5, (-0.56_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("steep sofr");
    let market = MarketContext::new()
        .insert(steep_term)
        .expect("insert term")
        .insert(steep_on)
        .expect("insert sofr");

    // 1. Float-to-Fixed `LevelPayment`: Y1 floating + Y2 fixed at 35% + mid-Q1 DDTL draw,
    //    across all 3 `LevelPaymentResetPolicy` variants.
    for policy in [
        LevelPaymentResetPolicy::ReamortizeOnReset,
        LevelPaymentResetPolicy::FixedPaymentCapZero,
        LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), y0, y2)
            .add_principal_event(PrincipalEventSpec::new(
                d(2025, Month::March, 1),
                d(2025, Month::March, 1),
                usd_i(20_000),
                CFKind::Notional,
            ))
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(85_000)),
                amortization_periods: None,
                reset_policy: policy,
            })
            .add_floating_window(
                y0,
                y1,
                FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: "CUSTOM-STEEP".into(),
                        forward_curve_id: CurveId::new("USD-STEEP-3M"),
                        spread_bp: dec!(50),
                        gearing: Decimal::ONE,
                        gearing_includes_spread: true,
                        index_floor_bp: None,
                        all_in_floor_bp: None,
                        index_cap_bp: None,
                        all_in_cap_bp: None,
                        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                        reset_frequency: Tenor::quarterly(),
                        reset_lag_days: 0,
                        fixing_calendar_id: None,
                        index_tenor: None,
                        compounding: None,
                        overnight_basis: None,
                        index_day_count: None,
                    },
                    coupon_type: CouponType::Cash,
                    schedule: quarterly_act360(),
                },
            )
            .add_fixed_window(
                y1,
                y2,
                FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.35),
                    schedule: quarterly_act360(),
                },
            );
        let sched = b
            .build_as_of(&market, y0)
            .unwrap_or_else(|err| panic!("Float-to-Fixed LevelPayment {policy:?} failed: {err}"));
        sched.validate().expect("validates");
        let last_bal = sched
            .outstanding_by_date()
            .expect("outstanding")
            .last()
            .expect("last")
            .1;
        assert_eq!(
            last_bal,
            usd_i(0),
            "{policy:?} must redeem remaining balloon to 0 at maturity"
        );
        if policy == LevelPaymentResetPolicy::ReamortizeOnReset {
            // Verify analytical LevelPayment PMT on Y2 (4 quarterly Act/360 periods at 35% fixed).
            let y2_dates = [
                d(2026, Month::April, 15),
                d(2026, Month::July, 15),
                d(2026, Month::October, 15),
                y2,
            ];
            let bal_y1 = sched.outstanding_at_dates(&[y1]).expect("bal y1")[0]
                .amount_decimal()
                .to_string()
                .parse::<f64>()
                .expect("bal_y1 f64");
            let y2_yfs = [90.0 / 360.0, 91.0 / 360.0, 92.0 / 360.0, 92.0 / 360.0];
            let mut d_k = 1.0_f64;
            let mut sum_d = 0.0_f64;
            for yf in y2_yfs {
                d_k /= 1.0 + 0.35 * yf;
                sum_d += d_k;
            }
            let expected_y2_pmt = (bal_y1 - 85_000.0 * d_k) / sum_d;
            for pd in &y2_dates[..3] {
                let cash_c: Decimal = sched
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_date() == *pd && f.get_kind() == CFKind::Fixed)
                    .map(|f| f.get_amount().amount_decimal())
                    .sum();
                let amort: Decimal = sched
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_date() == *pd && f.get_kind() == CFKind::Amortization)
                    .map(|f| f.get_amount().amount_decimal())
                    .sum();
                let total_pmt = (cash_c + amort)
                    .to_string()
                    .parse::<f64>()
                    .expect("pmt f64");
                assert!(
                    (total_pmt - expected_y2_pmt).abs() < 1e-6,
                    "ReamortizeOnReset Y2 {pd} PMT mismatch: got {total_pmt}, expected {expected_y2_pmt}"
                );
            }
        }
        if policy == LevelPaymentResetPolicy::FixedPaymentNegativeAmort {
            let pik_flows: Vec<_> = sched
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Pik && f.get_date() > y1)
                .collect();
            assert!(
                !pik_flows.is_empty(),
                "Y2 35% fixed leg under FixedPaymentNegativeAmort must capitalize PIK shortfall"
            );
            // Verify Y2 cash + PIK == 35% period interest and non-zero PIK shortfall.
            for (prev_pd, pd, yf_num) in [
                (y1, d(2026, Month::April, 15), 90_u32),
                (d(2026, Month::April, 15), d(2026, Month::July, 15), 91_u32),
                (
                    d(2026, Month::July, 15),
                    d(2026, Month::October, 15),
                    92_u32,
                ),
                (d(2026, Month::October, 15), y2, 92_u32),
            ] {
                let open_bal =
                    sched.outstanding_at_dates(&[prev_pd]).expect("open bal")[0].amount_decimal();
                let cash_c: Decimal = sched
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_date() == pd && f.get_kind() == CFKind::Fixed)
                    .map(|f| f.get_amount().amount_decimal())
                    .sum();
                let pik_c: Decimal = sched
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_date() == pd && f.get_kind() == CFKind::Pik)
                    .map(|f| {
                        f.get_principal_delta()
                            .map_or(Decimal::ZERO, |m| m.amount_decimal())
                    })
                    .sum();
                let expected_interest = open_bal * dec!(0.35) * Decimal::from(yf_num) / dec!(360);
                assert!(
                    (cash_c + pik_c - expected_interest).abs() <= dec!(0.000001),
                    "Y2 {pd} cash+PIK conservation mismatch: {} + {} vs {}",
                    cash_c,
                    pik_c,
                    expected_interest
                );
                assert!(
                    pik_c > Decimal::ZERO,
                    "Y2 {pd} 35% fixed rate must emit PIK shortfall"
                );
            }
        }
    }

    // 2. Overnight `LevelPayment` + mid-Q1 & mid-Q6 DDTL draws + `RateCutoff(2)` across
    //    `Cash` and `Split { 0.6, 0.4 }` and all 3 `LevelPaymentResetPolicy` variants.
    for coupon_type in [
        CouponType::Cash,
        CouponType::Split {
            cash_fraction: dec!(0.6),
            pik_fraction: dec!(0.4),
        },
    ] {
        for policy in [
            LevelPaymentResetPolicy::ReamortizeOnReset,
            LevelPaymentResetPolicy::FixedPaymentCapZero,
            LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
        ] {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(usd_i(100_000), y0, y2)
                .add_principal_event(PrincipalEventSpec::new(
                    d(2025, Month::March, 1),
                    d(2025, Month::March, 1),
                    usd_i(25_000),
                    CFKind::Notional,
                ))
                .add_principal_event(PrincipalEventSpec::new(
                    d(2026, Month::June, 1),
                    d(2026, Month::June, 1),
                    usd_i(15_000),
                    CFKind::Notional,
                ))
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: Some(usd_i(0)),
                    amortization_periods: None,
                    reset_policy: policy,
                })
                .floating_cf(FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: "USD-SOFR".into(),
                        forward_curve_id: CurveId::new("USD-SOFR"),
                        spread_bp: dec!(100),
                        gearing: Decimal::ONE,
                        gearing_includes_spread: true,
                        index_floor_bp: None,
                        all_in_floor_bp: None,
                        index_cap_bp: None,
                        all_in_cap_bp: None,
                        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                        reset_frequency: Tenor::quarterly(),
                        reset_lag_days: 0,
                        fixing_calendar_id: Some("usny".into()),
                        index_tenor: None,
                        compounding: Some(FloatingLegCompounding::CompoundedWithRateCutoff {
                            cutoff_days: 2,
                        }),
                        overnight_basis: Some(DayCount::Act360),
                        index_day_count: None,
                    },
                    coupon_type,
                    schedule: ScheduleParams {
                        frequency: Tenor::quarterly(),
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        calendar_id: "usny".into(),
                        stub: StubKind::None,
                        end_of_month: false,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                        roll_rule: RollRule::None,
                    },
                });
            let sched = b.build_as_of(&market, y0).unwrap_or_else(|err| {
                panic!("Overnight LevelPayment {coupon_type:?} {policy:?} failed: {err}")
            });
            sched.validate().expect("overnight LP validates");

            let q1_cash = sched
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Floating && f.get_date() == d(2025, Month::April, 15)
                })
                .count();
            let q2_cash = sched
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Floating && f.get_date() == d(2025, Month::July, 15)
                })
                .count();
            let q6_cash = sched
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Floating && f.get_date() == d(2026, Month::July, 15)
                })
                .count();
            assert_eq!(
                q1_cash, 2,
                "Q1 mid-period draw must emit 2 overnight segments"
            );
            assert_eq!(
                q2_cash, 1,
                "Q2 undisturbed period must emit 1 overnight segment"
            );
            assert_eq!(
                q6_cash, 2,
                "Q6 mid-period draw must emit 2 overnight segments"
            );

            // Verify NO duplicate `(series_id, date)` entries in `projected_fixings`
            // (proves `scratch_fixings` prevented Pass-1/Pass-2 duplication!).
            let mut seen_fixings = BTreeSet::new();
            for pf in &sched.get_meta().projected_fixings {
                assert!(
                    seen_fixings.insert((pf.series_id.as_str(), pf.date)),
                    "duplicate projected_fixing ({}, {}) in {coupon_type:?} {policy:?}",
                    pf.series_id,
                    pf.date
                );
            }

            let last_bal = sched
                .outstanding_by_date()
                .expect("outstanding")
                .last()
                .expect("last")
                .1;
            assert_eq!(last_bal, usd_i(0));

            // Verify exact principal conservation across draws (100_000 + 25_000 + 15_000 = 140_000)
            // and Split { 0.6, 0.4 } PIK emission on every period.
            let total_repaid: Decimal = sched
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Amortization
                        || (f.get_kind() == CFKind::Notional && f.get_date() == y2)
                })
                .map(|f| f.get_amount().amount_decimal())
                .sum();
            let total_pik: Decimal = sched
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Pik)
                .map(|f| {
                    f.get_principal_delta()
                        .map_or(Decimal::ZERO, |m| m.amount_decimal())
                })
                .sum();
            assert_eq!(
                total_repaid - total_pik,
                dec!(140_000),
                "Overnight LP {coupon_type:?} {policy:?} principal conservation"
            );
            if matches!(coupon_type, CouponType::Split { .. }) {
                assert!(
                    total_pik > Decimal::ZERO,
                    "Overnight Split {{ 0.6, 0.4 }} {policy:?} must emit PIK"
                );
            }
        }
    }

    // 2b. Overnight `FixedPaymentNegativeAmort` with balloon `final_notional: 95_000` so Y2 36%
    //     overnight interest exceeds origination PMT and triggers negative amortization on BOTH
    //     single- and multi-segment periods (`Cash` and `Split { 0.6, 0.4 }`).
    for coupon_type in [
        CouponType::Cash,
        CouponType::Split {
            cash_fraction: dec!(0.6),
            pik_fraction: dec!(0.4),
        },
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), y0, y2)
            .add_principal_event(PrincipalEventSpec::new(
                d(2025, Month::March, 1),
                d(2025, Month::March, 1),
                usd_i(25_000),
                CFKind::Notional,
            ))
            .add_principal_event(PrincipalEventSpec::new(
                d(2026, Month::June, 1),
                d(2026, Month::June, 1),
                usd_i(15_000),
                CFKind::Notional,
            ))
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(95_000)),
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
            })
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: CurveId::new("USD-SOFR"),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    index_cap_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                    reset_frequency: Tenor::quarterly(),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("usny".into()),
                    index_tenor: None,
                    compounding: Some(FloatingLegCompounding::CompoundedWithRateCutoff {
                        cutoff_days: 2,
                    }),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type,
                schedule: ScheduleParams {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: "usny".into(),
                    stub: StubKind::None,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
            });
        let sched = b
            .build_as_of(&market, y0)
            .expect("Overnight balloon neg-amort builds");
        sched
            .validate()
            .expect("Overnight balloon neg-amort validates");
        let q2_orig_pmt: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| {
                f.get_date() == d(2025, Month::July, 15)
                    && matches!(f.get_kind(), CFKind::Floating | CFKind::Amortization)
            })
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        let q5_pd = d(2026, Month::April, 15);
        let q5_cash: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q5_pd && f.get_kind() == CFKind::Floating)
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        let q5_pik: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q5_pd && f.get_kind() == CFKind::Pik)
            .map(|f| {
                f.get_principal_delta()
                    .map_or(Decimal::ZERO, |m| m.amount_decimal())
            })
            .sum();
        let q5_amort: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q5_pd && f.get_kind() == CFKind::Amortization)
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        assert!(
            q5_pik > Decimal::ZERO,
            "Overnight {coupon_type:?} FixedPaymentNegativeAmort on {q5_pd} must emit PIK"
        );
        assert_eq!(
            q5_amort,
            Decimal::ZERO,
            "Overnight {coupon_type:?} negative-amort period {q5_pd} must have 0 amort"
        );
        assert!(
            (q5_cash - q2_orig_pmt).abs() <= dec!(0.01),
            "Overnight {coupon_type:?} cash {q5_cash} on {q5_pd} must equal capped PMT {q2_orig_pmt}"
        );

        let q6_pd = d(2026, Month::July, 15);
        let q6_cash: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q6_pd && f.get_kind() == CFKind::Floating)
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        let q6_amort: Decimal = sched
            .get_flows()
            .iter()
            .filter(|f| f.get_date() == q6_pd && f.get_kind() == CFKind::Amortization)
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        assert!(
            q6_amort > Decimal::ZERO,
            "Overnight {coupon_type:?} mid-Q6 draw must recalculate PMT and emit positive amort on {q6_pd}"
        );
        assert!(
            q6_cash + q6_amort > q2_orig_pmt,
            "Overnight {coupon_type:?} re-solved Q6 payment ({} + {}) must exceed origination PMT {q2_orig_pmt}",
            q6_cash,
            q6_amort
        );
        assert_eq!(
            sched
                .outstanding_by_date()
                .expect("out")
                .last()
                .expect("last")
                .1,
            usd_i(0)
        );
    }

    // 3. Fixed multi-segment `FixedPaymentNegativeAmort` + `step_up_cf` edge cases:
    //    `Split { 0.8, 0.2 }`, pre-issue step, equal-rate merge step, 2 skipped steps between
    //    adjacent periods, and Y2 jump to 40% + mid-Q5 DDTL draw.
    let mut b_step = CashFlowSchedule::builder();
    let _ = b_step
        .principal(usd_i(100_000), y0, y2)
        .add_principal_event(PrincipalEventSpec::new(
            d(2026, Month::March, 1),
            d(2026, Month::March, 1),
            usd_i(30_000),
            CFKind::Notional,
        ))
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: Some(usd_i(85_000)),
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
        })
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Split {
                cash_fraction: dec!(0.8),
                pik_fraction: dec!(0.2),
            },
            initial_rate: dec!(0.02),
            step_schedule: vec![
                (d(2024, Month::June, 1), dec!(0.03)),
                (d(2025, Month::April, 15), dec!(0.03)),
                (d(2025, Month::May, 1), dec!(0.04)),
                (d(2025, Month::June, 1), dec!(0.05)),
                (y1, dec!(0.40)),
            ],
            schedule: quarterly_act360(),
        });
    let step_sched = b_step.build(None).expect("step-up multi-seg neg-amort");
    step_sched.validate().expect("step-up validates");
    let q5_fixed: Vec<_> = step_sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fixed && f.get_date() == d(2026, Month::April, 15))
        .collect();
    let q5_pik: Vec<_> = step_sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik && f.get_date() == d(2026, Month::April, 15))
        .collect();
    assert_eq!(q5_fixed.len(), 2, "Q5 must have 2 fixed cash segments");
    assert!(
        q5_pik.len() >= 2,
        "Q5 Split + FixedPaymentNegativeAmort must emit split PIK + neg-amort PIK"
    );
    // Verify exact step-up rates per period (pre-issue 2024-06-01 overrides initial_rate 0.02 -> 0.03;
    // equal-rate 2025-04-15 merges; May/Jun steps resolve to 0.05 by Q3; Y2 jumps to 0.40).
    for (pd, exp_rate) in [
        (d(2025, Month::April, 15), 0.03),
        (d(2025, Month::July, 15), 0.03),
        (d(2025, Month::October, 15), 0.05),
        (d(2026, Month::January, 15), 0.05),
        (d(2026, Month::April, 15), 0.40),
    ] {
        let rates: Vec<f64> = step_sched
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fixed && f.get_date() == pd)
            .map(|f| f.get_rate().expect("fixed step-up rate"))
            .collect();
        assert!(!rates.is_empty(), "missing Fixed flow on {pd}");
        for r in rates {
            assert!(
                (r - exp_rate).abs() < 1e-12,
                "step-up rate mismatch on {pd}: got {r}, expected {exp_rate}"
            );
        }
    }
    // Verify Q5 exact cash + PIK conservation on 40% coupon over 2 balance segments:
    let q5_cash_sum: Decimal = q5_fixed
        .iter()
        .map(|f| f.get_amount().amount_decimal())
        .sum();
    let q5_pik_sum: Decimal = q5_pik
        .iter()
        .map(|f| {
            f.get_principal_delta()
                .map_or(Decimal::ZERO, |m| m.amount_decimal())
        })
        .sum();
    let q5_open_bal =
        step_sched.outstanding_at_dates(&[y1]).expect("q5 open bal")[0].amount_decimal();
    let q5_mid_bal = q5_open_bal + dec!(30_000);
    // [2026-01-15, 2026-03-01) = 45 days; [2026-03-01, 2026-04-15) = 45 days on Act/360.
    let q5_expected_interest = (q5_open_bal * dec!(0.40) * dec!(45) / dec!(360))
        + (q5_mid_bal * dec!(0.40) * dec!(45) / dec!(360));
    assert!(
        (q5_cash_sum + q5_pik_sum - q5_expected_interest).abs() <= dec!(0.000001),
        "Q5 Split + neg-amort cash+PIK mismatch: {} + {} vs {}",
        q5_cash_sum,
        q5_pik_sum,
        q5_expected_interest
    );
    assert_eq!(
        step_sched
            .outstanding_by_date()
            .expect("out")
            .last()
            .expect("last")
            .1,
        usd_i(0)
    );

    // 4. `LevelPayment` + `term_reset_starts` + DDTL starting at `initial = 0`:
    //    semi-annual payment with quarterly `reset_frequency`, mid-P1 and mid-P3 draws.
    let ddtl_rate_spec = FloatingRateSpec {
        index_id: "CUSTOM-STEEP".into(),
        forward_curve_id: CurveId::new("USD-STEEP-3M"),
        spread_bp: dec!(50),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        index_cap_bp: None,
        all_in_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
        reset_frequency: Tenor::quarterly(),
        reset_lag_days: 0,
        fixing_calendar_id: None,
        index_tenor: None,
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    };
    let ddtl_sched_params = ScheduleParams {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    };
    let reset_starts = term_reset_starts(&ddtl_rate_spec, &ddtl_sched_params, y0, y2)
        .expect("term_reset_starts")
        .expect("quarterly sub-resets");
    assert_eq!(reset_starts.len(), 8);

    for policy in [
        LevelPaymentResetPolicy::ReamortizeOnReset,
        LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    ] {
        let mut b_ddtl = CashFlowSchedule::builder();
        let _ = b_ddtl
            .principal(usd_i(0), y0, y2)
            .add_principal_event(PrincipalEventSpec::new(
                d(2025, Month::March, 1),
                d(2025, Month::March, 1),
                usd_i(50_000),
                CFKind::Notional,
            ))
            .add_principal_event(PrincipalEventSpec::new(
                d(2026, Month::March, 1),
                d(2026, Month::March, 1),
                usd_i(50_000),
                CFKind::Notional,
            ))
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(0)),
                amortization_periods: None,
                reset_policy: policy,
            })
            .floating_cf(FloatingCouponSpec {
                rate_spec: ddtl_rate_spec.clone(),
                coupon_type: CouponType::Cash,
                schedule: ddtl_sched_params.clone(),
            })
            .term_reset_starts(reset_starts.clone());
        let sched_ddtl = b_ddtl
            .build_as_of(&market, y0)
            .unwrap_or_else(|err| panic!("DDTL term_reset_starts {policy:?} failed: {err}"));
        sched_ddtl.validate().expect("DDTL validates");
        // Verify P1 (2025-07-15) only accrues after the initial 2025-03-01 DDTL draw (zero balance skipped)
        // and total principal amortization + PIK matches total draws (100_000).
        let p1_flows: Vec<_> = sched_ddtl
            .get_flows()
            .iter()
            .filter(|f| {
                f.get_kind() == CFKind::Floating && f.get_date() == d(2025, Month::July, 15)
            })
            .collect();
        assert_eq!(
            p1_flows.len(),
            3,
            "P1 quarterly sub-resets across [Jan 15..Mar 1], [Mar 1..Apr 15], and [Apr 15..Jul 15]"
        );
        assert_eq!(
            p1_flows[0].get_amount().amount_decimal(),
            Decimal::ZERO,
            "P1 pre-draw segment [Jan 15..Mar 1] must have zero amount on DDTL with initial=0"
        );
        assert_eq!(
            p1_flows[1]
                .get_accrual()
                .as_ref()
                .expect("p1 second acc")
                .get_start(),
            d(2025, Month::March, 1)
        );
        assert!(
            p1_flows[1].get_amount().amount_decimal() > Decimal::ZERO
                && p1_flows[2].get_amount().amount_decimal() > Decimal::ZERO,
            "P1 post-draw segments must accrue positive coupons"
        );
        let total_repaid: Decimal = sched_ddtl
            .get_flows()
            .iter()
            .filter(|f| {
                f.get_kind() == CFKind::Amortization
                    || (f.get_kind() == CFKind::Notional && f.get_date() == y2)
            })
            .map(|f| f.get_amount().amount_decimal())
            .sum();
        let total_pik: Decimal = sched_ddtl
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Pik)
            .map(|f| {
                f.get_principal_delta()
                    .map_or(Decimal::ZERO, |m| m.amount_decimal())
            })
            .sum();
        assert_eq!(
            total_repaid - total_pik,
            dec!(100_000),
            "DDTL total repaid minus capitalized PIK must equal total 100_000 draws"
        );
        assert_eq!(
            sched_ddtl
                .outstanding_by_date()
                .expect("out")
                .last()
                .expect("last")
                .1,
            usd_i(0)
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-3: payoff_to exact-scale checked_sub scale-loss fallback
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap3_payoff_to_scale_loss_fallback_to_checked_sum_exact() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let one_e20 = Decimal::from_str_exact("100000000000000000000").expect("1e20");
    let one_e_neg10 = dec!(0.0000000001);

    // 1. `d1.scale() != s1` (`1e20 - 1e-10` loses scale in Decimal::checked_sub) ->
    //    must fall back to `checked_sum_exact` and reject with `InputError::ConversionOverflow`!
    let mut b1 = CashFlowSchedule::builder();
    let _ = b1
        .principal(usd_dec(one_e20), issue, mat)
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_dec(one_e_neg10),
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::ZERO,
            schedule: annual_30360(),
        });
    match b1.build(None) {
        Err(Error::Input(InputError::ConversionOverflow)) => {}
        other => panic!("expected InputError::ConversionOverflow on d1 scale loss, got: {other:?}"),
    }

    // 2. `target == 0`, same-day `reserved` draw of `1e-10` on maturity with `initial = 1e20` ->
    //    `d1 = 1e20 - 0` succeeds (`s1 == 0`), then `d2 = d1 - 1e-10` loses scale (`d2.scale() != s2`)
    //    -> must fall back to `checked_sum_exact` and reject with `InputError::ConversionOverflow`!
    let mut b2 = CashFlowSchedule::builder();
    let _ = b2
        .principal(usd_dec(one_e20), issue, mat)
        .add_principal_event(PrincipalEventSpec::new(
            mat,
            mat,
            usd_dec(one_e_neg10),
            CFKind::Notional,
        ))
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(0),
        })
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::ZERO,
            schedule: annual_30360(),
        });
    match b2.build(None) {
        Err(Error::Input(InputError::ConversionOverflow)) => {}
        other => panic!("expected InputError::ConversionOverflow on d2 scale loss, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// GAP-8: icma_coupon_period k=2401 & Date::MAX overflow, icma_year_fraction
//        p_start>start & grid-limit errors, deferred seasoned validation,
//        resolve_joint_calendar >128B, observed_published_fixing fallbacks
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap8_icma_bounds_deferred_seasoned_validation_joint_cal_and_observed_fixing() {
    // 1. `icma_coupon_period`: forward `k = 2401` falls back cleanly (contrast `k = 2400` Err!),
    //    and near-`Date::MAX` non-grid preserves date-range overflow Err.
    let anchor = d(2025, Month::January, 15);
    let k_2400_err = icma_coupon_period(
        d(2225, Month::January, 15),
        d(2225, Month::January, 25),
        Tenor::monthly(),
        StubKind::None,
        false,
        Some(anchor),
    );
    assert_validation_err_contains(k_2400_err, "nominal grid traversal");

    let k_2401_ok = icma_coupon_period(
        d(2225, Month::February, 15),
        d(2225, Month::February, 25),
        Tenor::monthly(),
        StubKind::None,
        false,
        Some(anchor),
    )
    .expect("forward k=2401 falls back cleanly outside MAX_ICMA_GRID_STEPS");
    assert_eq!(
        k_2401_ok,
        (d(2225, Month::January, 25), d(2225, Month::February, 25))
    );

    let max_overflow = icma_coupon_period(
        d(9999, Month::June, 1),
        d(9999, Month::June, 15),
        Tenor::annual(),
        StubKind::ShortBack,
        false,
        Some(d(9999, Month::January, 1)),
    );
    match max_overflow {
        Err(Error::Input(InputError::InvalidDateRange)) => {}
        Err(Error::Validation(ref msg)) if msg.to_lowercase().contains("date range") => {}
        other => panic!("expected date-range overflow error, got: {other:?}"),
    }

    // 2. `icma_year_fraction`: `p_start > start` loop & grid-limit errors (`q > 2400` and `q < -2400`).
    let start = d(2025, Month::January, 15);
    let end = d(2025, Month::April, 20);
    let cp = Some((d(2025, Month::January, 31), d(2025, Month::February, 28)));
    let yf_sliced =
        icma_year_fraction(DayCount::ActActIsma, Some(Tenor::monthly()), cp, start, end)
            .expect("p_start > start sliced year fraction");
    let expected_yf = (16.0 / 31.0 + 1.0 + 1.0 + 20.0 / 30.0) / 12.0;
    assert!(
        (yf_sliced - expected_yf).abs() < 1e-15,
        "got {yf_sliced}, expected {expected_yf}"
    );
    let core_check = DayCount::ActActIsma
        .year_fraction(
            start,
            d(2025, Month::January, 31),
            DayCountContext {
                frequency: Some(Tenor::monthly()),
                coupon_period: Some((d(2024, Month::December, 31), d(2025, Month::January, 31))),
                ..Default::default()
            },
        )
        .expect("s0")
        + (2.0 / 12.0)
        + DayCount::ActActIsma
            .year_fraction(
                d(2025, Month::March, 31),
                end,
                DayCountContext {
                    frequency: Some(Tenor::monthly()),
                    coupon_period: Some((d(2025, Month::March, 31), d(2025, Month::April, 30))),
                    ..Default::default()
                },
            )
            .expect("s3");
    assert!((yf_sliced - core_check).abs() < 1e-15);

    let cp_2025 = Some((d(2025, Month::January, 15), d(2025, Month::February, 15)));
    assert_validation_err_contains(
        icma_year_fraction(
            DayCount::ActActIsma,
            Some(Tenor::monthly()),
            cp_2025,
            d(2230, Month::January, 15),
            d(2230, Month::March, 15),
        ),
        "nominal grid traversal exceeded supported range",
    );
    assert_validation_err_contains(
        icma_year_fraction(
            DayCount::ActActIsma,
            Some(Tenor::monthly()),
            cp_2025,
            d(1820, Month::January, 15),
            d(1820, Month::March, 15),
        ),
        "nominal grid traversal exceeded supported range",
    );

    // 3. `ResolvedTermConventions::compile` deferred projection-only validation for seasoned coupons:
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::April, 15);
    let fwd_6m = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(d(2025, Month::January, 1))
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::semi_annual())
        .knots([(0.0, 1.0), (1.0, (-0.05_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("6m curve");
    let market_seasoned = MarketContext::new()
        .insert(fwd_6m)
        .expect("insert 6m")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(d(2025, Month::January, 13), 0.043)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("sofr 3m hist"),
        );
    let mut b_seasoned = CashFlowSchedule::builder();
    let _ = b_seasoned
        .principal(usd_i(100_000), issue, mat)
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-6M"),
                spread_bp: dec!(50),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                index_cap_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::quarterly(),
                reset_lag_days: 2,
                fixing_calendar_id: Some("usny".into()),
                index_tenor: Some(Tenor::semi_annual()),
                compounding: None,
                overnight_basis: None,
                index_day_count: Some(DayCount::Act365F),
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        });

    let seasoned_ok = b_seasoned
        .build_as_of(&market_seasoned, d(2025, Month::February, 1))
        .expect("seasoned coupon with historical fixing MUST defer projection validation");
    let c = seasoned_ok.coupons().next().expect("coupon");
    assert!(
        (c.get_rate().expect("rate") - 0.048).abs() < 1e-12,
        "seasoned rate must use historical 0.043 + 50bp = 0.048"
    );

    assert_validation_err_contains(
        b_seasoned.build_as_of(&market_seasoned, d(2025, Month::January, 1)),
        "differs",
    );

    // 4. `resolve_joint_calendar` crossing the 128-byte stack buffer boundary via `term_reset_date`.
    for len in [121_usize, 122, 123, 145] {
        let cal_name = "x".repeat(len);
        match term_reset_date(
            "USD-SOFR-3M",
            d(2025, Month::January, 15),
            2,
            Some(BusinessDayConvention::Preceding),
            Some(&cal_name),
        ) {
            Err(Error::Input(InputError::CalendarNotFound { requested, .. })) => {
                assert_eq!(
                    requested, cal_name,
                    "calendar lookup failed on unknown prefix"
                );
            }
            other => panic!("expected InputError::CalendarNotFound for len={len}, got: {other:?}"),
        }
    }

    // 5. `observed_published_fixing` fast-path & rejection fallbacks (`rate_helpers.rs:367-379`).
    let val_dt = d(2025, Month::January, 6);
    let pub_dt = d(2025, Month::January, 7);
    let as_of_after = d(2025, Month::January, 10);

    let good_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(val_dt, 0.042)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("good series");
    let wrong_series = ScalarTimeSeries::new(
        "FIXING:OTHER",
        vec![(val_dt, 0.042)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("wrong series");
    let unprefixed_series = ScalarTimeSeries::new(
        "USD-SOFR",
        vec![(val_dt, 0.042)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("unprefixed series");

    let got_val = observed_published_fixing(
        val_dt,
        pub_dt,
        Some(&good_series),
        "USD-SOFR",
        as_of_after,
        false,
    )
    .expect("valid observed fixing")
    .expect("Some");
    assert_eq!(got_val.to_bits(), 0.042_f64.to_bits());

    assert_eq!(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&good_series),
            "USD-SOFR",
            pub_dt,
            false
        )
        .expect("unpublished returns None"),
        None
    );

    assert_validation_err_contains(
        observed_published_fixing(val_dt, pub_dt, Some(&good_series), "", as_of_after, false),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&good_series),
            " USD-SOFR",
            as_of_after,
            false,
        ),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&good_series),
            "USD-SOFR ",
            as_of_after,
            false,
        ),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&good_series),
            "FIXING:USD-SOFR",
            as_of_after,
            false,
        ),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&wrong_series),
            "USD-SOFR",
            as_of_after,
            false,
        ),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            val_dt,
            pub_dt,
            Some(&unprefixed_series),
            "USD-SOFR",
            as_of_after,
            false,
        ),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(val_dt, pub_dt, None, "USD-SOFR", as_of_after, false),
        "valuation date",
    );
    assert_validation_err_contains(
        observed_published_fixing(
            d(2025, Month::January, 7),
            d(2025, Month::January, 8),
            Some(&good_series),
            "USD-SOFR",
            as_of_after,
            false,
        ),
        "valuation date",
    );
}
