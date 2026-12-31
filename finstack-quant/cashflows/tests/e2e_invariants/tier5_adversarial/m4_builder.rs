//! Tier 5 adversarial regression tests for M4 Builder Pipeline, Compiler, Date-Gen,
//! ICMA, Fixed/Fee/Term, `LevelPayment`, `payoff_to`, `ResolvedTermConventions`,
//! long joint-calendar ids, and `observed_published_fixing`, closing Challenger 2
//! `GAP-1`, `GAP-2`, `GAP-3`, and `GAP-8`.

use std::collections::BTreeSet;

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FeeAccrualBasis, FeeBase, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec, IcmaGrid,
    LevelPaymentResetPolicy, OvernightIndexConstraintApplication, PrincipalEventSpec,
    ScheduleParams, StepUpCouponSpec, icma_coupon_period, icma_year_fraction,
    observed_published_fixing, term_reset_date,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, StubKind, Tenor,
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
    aggregate_usd, annual_30360, assert_validation_err_contains, d, money_dec, quarterly_act360,
    usd_dec, usd_i,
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
            forward_curve_id: Some(CurveId::new(curve_id)),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: fixing_calendar_id.map(Into::into),
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(DayCount::Act360),
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some(calendar_id.into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    }
}

// ---------------------------------------------------------------------------
// GAP-1: FloatInputs::Multi, fee_overflow (>4), long fixing identifiers,
//        CalendarCache eviction (>=3 cals), ActActIsma periodic fee, 0-bp undrawn
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap1_multi_curve_fee_overflow_long_fixing_ids_calendar_eviction_and_isma_undrawn_fee() {
    let y0 = d(2025, Month::January, 15);
    let y1 = d(2026, Month::January, 15);
    let y2 = d(2027, Month::January, 15);
    let y3 = d(2028, Month::January, 15);
    let y4 = d(2029, Month::January, 15);
    let draw_date = d(2025, Month::March, 1);

    // Distinct long identifiers must resolve to their own compiled fixing series.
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
        .principal(usd_i(1_000_000), y0, y0, y4)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        // The intraperiod draw splits both fees and coupons into balance segments.
        .add_principal_event(
            PrincipalEventSpec::new(
                draw_date,
                draw_date,
                usd_i(250_000),
                usd_i(-250_000),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        // 4 floating windows exercising FloatInputs::Multi dedup + CalendarCache >=3 eviction:
        .add_floating_window(
            y0,
            y1,
            custom_float_spec(&idx_121, "FWD-A", dec!(50), "usny", Some("usny")),
        )
        .expect("valid add floating window")
        .add_floating_window(
            y1,
            y2,
            custom_float_spec(&idx_122, "FWD-B", dec!(75), "target2", Some("target2")),
        )
        .expect("valid add floating window")
        .add_floating_window(
            y2,
            y3,
            custom_float_spec("CUSTOM-C", "FWD-C", dec!(100), "gblo", Some("gblo")),
        )
        .expect("valid add floating window")
        // Repeats ("FWD-A", idx_121) -> hits `seen.get(&key)` reuse + evicts/re-resolves "usny" & "jpto".
        .add_floating_window(
            y3,
            y4,
            custom_float_spec(&idx_121, "FWD-A", dec!(125), "usny", Some("jpto")),
        )
        .expect("valid add floating window");

    // Attach 6 FeeSpec::PeriodicBp legs (> 4 -> PipelineCursors::fee_overflow) across 5 distinct
    // calendars, Drawn/Undrawn, Opening/Integrated, and DayCount::ActActIsma + LongFront.
    let fee_specs = [
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(20),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Integrated,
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
            accrual_basis: FeeAccrualBasis::Opening,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(10),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::ActActIsma,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "gblo".into(),
            stub: StubKind::LongFront,
            accrual_basis: FeeAccrualBasis::Integrated,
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
            accrual_basis: FeeAccrualBasis::Integrated,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(30),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::Opening,
        },
        FeeSpec::PeriodicBp {
            base: FeeBase::Drawn,
            bp: dec!(12),
            frequency: Tenor::quarterly(),
            day_count: DayCount::ActActIsma,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "usny".into(),
            stub: StubKind::LongFront,
            accrual_basis: FeeAccrualBasis::Integrated,
        },
    ];
    for fs in &fee_specs {
        let _ = builder.fee(fs.clone()).expect("valid fee");
    }

    let as_of = d(2026, Month::January, 14);
    let sched = builder
        .build(Some(&market_full), Some(as_of))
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
    // One cash parent contains both balances. ACT/360, 45 days on USD 1m
    // followed by 45 days on USD 1.25m at the same 3.75% fixing plus spread.
    assert_eq!(q1_2025.len(), 1);
    assert_eq!(q1_2025[0].get_amount(), usd_dec(dec!(10546.875)));
    let first = &sched.get_meta().coupon_calculations[0];
    assert_eq!(first.contributions.len(), 2);
    assert_eq!(first.rate, dec!(0.0375));
    // Q1 2026 uses the second index's fixing, 0.0475 + 0.0075 = 0.0550.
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
    // Quarterly ACT/360 simple forwards from the quoted flat continuous rates.
    let expected_y3_rate = 0.07045225846287592;
    let expected_y4_rate = 0.042614038080667944;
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

    // Each contractual rate uniquely identifies one of the six legs.
    // March changes integrated amounts within one parent. Opening legs retain the starting exposure.
    let legs = [
        (
            0.002,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2025, Month::April, 15),
                    562.5,
                ),
                (
                    d(2025, Month::April, 15),
                    d(2025, Month::July, 15),
                    631.9444444444445,
                ),
                (
                    d(2025, Month::July, 15),
                    d(2025, Month::October, 15),
                    638.8888888888889,
                ),
                (
                    d(2025, Month::October, 15),
                    d(2026, Month::January, 15),
                    638.8888888888889,
                ),
                (
                    d(2026, Month::January, 15),
                    d(2026, Month::April, 15),
                    625.0,
                ),
                (
                    d(2026, Month::April, 15),
                    d(2026, Month::July, 15),
                    631.9444444444445,
                ),
                (
                    d(2026, Month::July, 15),
                    d(2026, Month::October, 15),
                    638.8888888888889,
                ),
                (
                    d(2026, Month::October, 15),
                    d(2027, Month::January, 15),
                    638.8888888888889,
                ),
                (
                    d(2027, Month::January, 15),
                    d(2027, Month::April, 15),
                    625.0,
                ),
                (
                    d(2027, Month::April, 15),
                    d(2027, Month::July, 15),
                    631.9444444444445,
                ),
                (
                    d(2027, Month::July, 15),
                    d(2027, Month::October, 15),
                    638.8888888888889,
                ),
                (
                    d(2027, Month::October, 15),
                    d(2028, Month::January, 15),
                    638.8888888888889,
                ),
                (
                    d(2028, Month::January, 15),
                    d(2028, Month::April, 15),
                    631.9444444444445,
                ),
                (
                    d(2028, Month::April, 15),
                    d(2028, Month::July, 15),
                    631.9444444444445,
                ),
                (
                    d(2028, Month::July, 15),
                    d(2028, Month::October, 15),
                    638.8888888888889,
                ),
                (
                    d(2028, Month::October, 15),
                    d(2029, Month::January, 15),
                    638.8888888888889,
                ),
            ][..],
        ),
        (
            0.0015,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2025, Month::April, 15),
                    369.86301369863014,
                ),
                (
                    d(2025, Month::April, 15),
                    d(2025, Month::July, 15),
                    280.47945205479454,
                ),
                (
                    d(2025, Month::July, 15),
                    d(2025, Month::October, 15),
                    283.56164383561645,
                ),
                (
                    d(2025, Month::October, 15),
                    d(2026, Month::January, 15),
                    283.56164383561645,
                ),
                (
                    d(2026, Month::January, 15),
                    d(2026, Month::April, 15),
                    277.3972602739726,
                ),
                (
                    d(2026, Month::April, 15),
                    d(2026, Month::July, 15),
                    280.47945205479454,
                ),
                (
                    d(2026, Month::July, 15),
                    d(2026, Month::October, 15),
                    283.56164383561645,
                ),
                (
                    d(2026, Month::October, 15),
                    d(2027, Month::January, 15),
                    283.56164383561645,
                ),
                (
                    d(2027, Month::January, 15),
                    d(2027, Month::April, 15),
                    277.3972602739726,
                ),
                (
                    d(2027, Month::April, 15),
                    d(2027, Month::July, 15),
                    280.47945205479454,
                ),
                (
                    d(2027, Month::July, 15),
                    d(2027, Month::October, 15),
                    283.56164383561645,
                ),
                (
                    d(2027, Month::October, 15),
                    d(2028, Month::January, 15),
                    283.56164383561645,
                ),
                (
                    d(2028, Month::January, 15),
                    d(2028, Month::April, 15),
                    280.47945205479454,
                ),
                (
                    d(2028, Month::April, 15),
                    d(2028, Month::July, 15),
                    280.47945205479454,
                ),
                (
                    d(2028, Month::July, 15),
                    d(2028, Month::October, 15),
                    283.56164383561645,
                ),
                (
                    d(2028, Month::October, 15),
                    d(2029, Month::January, 15),
                    283.56164383561645,
                ),
            ][..],
        ),
        (
            0.001,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2025, Month::July, 15),
                    593.9226519337017,
                ),
                (d(2025, Month::July, 15), d(2026, Month::January, 15), 625.0),
                (d(2026, Month::January, 15), d(2026, Month::July, 15), 625.0),
                (d(2026, Month::July, 15), d(2027, Month::January, 15), 625.0),
                (d(2027, Month::January, 15), d(2027, Month::July, 15), 625.0),
                (d(2027, Month::July, 15), d(2028, Month::January, 15), 625.0),
                (d(2028, Month::January, 15), d(2028, Month::July, 15), 625.0),
                (d(2028, Month::July, 15), d(2029, Month::January, 15), 625.0),
            ][..],
        ),
        (
            0.0025,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2026, Month::January, 15),
                    1954.861111111111,
                ),
                (
                    d(2026, Month::January, 15),
                    d(2027, Month::January, 15),
                    1875.0,
                ),
                (
                    d(2027, Month::January, 15),
                    d(2028, Month::January, 15),
                    1875.0,
                ),
                (
                    d(2028, Month::January, 15),
                    d(2029, Month::January, 15),
                    1875.0,
                ),
            ][..],
        ),
        (
            0.003,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2025, Month::July, 15),
                    1508.3333333333333,
                ),
                (
                    d(2025, Month::July, 15),
                    d(2026, Month::January, 15),
                    1916.6666666666667,
                ),
                (
                    d(2026, Month::January, 15),
                    d(2026, Month::July, 15),
                    1885.4166666666667,
                ),
                (
                    d(2026, Month::July, 15),
                    d(2027, Month::January, 15),
                    1916.6666666666667,
                ),
                (
                    d(2027, Month::January, 15),
                    d(2027, Month::July, 15),
                    1885.4166666666667,
                ),
                (
                    d(2027, Month::July, 15),
                    d(2028, Month::January, 15),
                    1916.6666666666667,
                ),
                (
                    d(2028, Month::January, 15),
                    d(2028, Month::July, 15),
                    1895.8333333333333,
                ),
                (
                    d(2028, Month::July, 15),
                    d(2029, Month::January, 15),
                    1916.6666666666667,
                ),
            ][..],
        ),
        (
            0.0012,
            &[
                (
                    d(2025, Month::January, 15),
                    d(2025, Month::April, 15),
                    337.5,
                ),
                (d(2025, Month::April, 15), d(2025, Month::July, 15), 375.0),
                (d(2025, Month::July, 15), d(2025, Month::October, 15), 375.0),
                (
                    d(2025, Month::October, 15),
                    d(2026, Month::January, 15),
                    375.0,
                ),
                (
                    d(2026, Month::January, 15),
                    d(2026, Month::April, 15),
                    375.0,
                ),
                (d(2026, Month::April, 15), d(2026, Month::July, 15), 375.0),
                (d(2026, Month::July, 15), d(2026, Month::October, 15), 375.0),
                (
                    d(2026, Month::October, 15),
                    d(2027, Month::January, 15),
                    375.0,
                ),
                (
                    d(2027, Month::January, 15),
                    d(2027, Month::April, 15),
                    375.0,
                ),
                (d(2027, Month::April, 15), d(2027, Month::July, 15), 375.0),
                (d(2027, Month::July, 15), d(2027, Month::October, 15), 375.0),
                (
                    d(2027, Month::October, 15),
                    d(2028, Month::January, 15),
                    375.0,
                ),
                (
                    d(2028, Month::January, 15),
                    d(2028, Month::April, 15),
                    375.0,
                ),
                (d(2028, Month::April, 15), d(2028, Month::July, 15), 375.0),
                (d(2028, Month::July, 15), d(2028, Month::October, 15), 375.0),
                (
                    d(2028, Month::October, 15),
                    d(2029, Month::January, 15),
                    375.0,
                ),
            ][..],
        ),
    ];
    let fees = sched
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fee)
        .collect::<Vec<_>>();
    assert_eq!(fees.len(), 68);
    for (spec, (rate, ledger)) in fee_specs.iter().zip(legs) {
        let mut single_b = CashFlowSchedule::builder();
        let _ = single_b
            .principal(usd_i(1_000_000), y0, y0, y4)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    draw_date,
                    draw_date,
                    usd_i(250_000),
                    usd_i(-250_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .fee(spec.clone())
            .expect("valid fee");
        let single = single_b.build(None, None).expect("single fee build");
        for schedule in [&single, &sched] {
            let emitted = schedule
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Fee
                        && (f.get_rate().expect("fee rate") - rate).abs() < 1e-15
                })
                .collect::<Vec<_>>();
            assert_eq!(emitted.len(), ledger.len(), "fee rate {rate}");
            for (f, &(start, end, amount)) in emitted.iter().zip(ledger) {
                let accrual = f.get_accrual().as_ref().expect("fee interval");
                assert_eq!((accrual.get_start(), accrual.get_end()), (start, end));
                assert!(
                    (f.get_amount().amount() - amount).abs() < 1e-12,
                    "fee rate {rate} at {start} {:?} vs {amount}",
                    f.get_amount()
                );
            }
        }
    }

    let mut bad_fee_b = CashFlowSchedule::builder();
    let _ = bad_fee_b
        .principal(usd_i(1_000), y0, y0, y1)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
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
            accrual_basis: FeeAccrualBasis::Opening,
        })
        .expect("valid fee");
    assert_validation_err_contains(bad_fee_b.build(None, None), "commitment currency");
}

// ---------------------------------------------------------------------------
// GAP-2: Mixed Float-to-Fixed LevelPayment, Overnight CachedFloatProjections
//        multi-segment fallback + RateCutoff, fixed multi-seg & Split neg-amort,
//        step_up_cf edge cases, and quarterly resets + initial=0 DDTL
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap2_mixed_float_fixed_overnight_stepup_level_payment_and_neg_amort() {
    let y0 = d(2025, Month::January, 15);
    let y1 = d(2026, Month::January, 15);
    let y2 = d(2027, Month::January, 15);

    // Independent ledger figures combine both draw intervals offline for
    // each original coupon. Check posted principal deltas separately, including
    // separate split-coupon and negative-amortization postings on the same day.
    let verify_pik = |schedule: &CashFlowSchedule, ledger: &[(Date, f64)]| {
        let posted = schedule
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Pik)
            .collect::<Vec<_>>();
        assert_eq!(posted.len(), ledger.len(), "PIK rows {posted:?}");
        for &(day, amount) in ledger {
            let matches = posted
                .iter()
                .filter(|row| {
                    row.get_date() == day
                        && (row
                            .get_principal_delta()
                            .expect("PIK principal delta")
                            .amount()
                            - amount)
                            .abs()
                            < 1e-6
                })
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1, "PIK {day} {amount} vs {posted:?}");
            let row = matches[0];
            assert_eq!(row.get_date(), day);
            assert_eq!(row.get_balance_date(), Some(day));
            assert_eq!(row.get_amount(), usd_i(0));
            let delta = row.get_principal_delta().expect("PIK principal delta");
            assert!(
                (delta.amount() - amount).abs() < 1e-6,
                "PIK at {day} {delta:?} vs {amount}"
            );
        }
    };
    let verify_cash = |schedule: &CashFlowSchedule, ledger: &[(Date, f64, f64)]| {
        for &(day, interest, amort) in ledger {
            let coupons = aggregate_usd(
                schedule
                    .coupons()
                    .filter(|c| c.get_date() == day)
                    .map(|c| (day, c.get_amount())),
            );
            let principal = aggregate_usd(
                schedule
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_date() == day && f.get_kind() == CFKind::Amortization)
                    .map(|c| (day, c.get_amount())),
            );
            assert!(
                (usd_dec(coupons).amount() - interest).abs() < 1e-6,
                "cash at {day} {coupons} vs {interest}"
            );
            assert!(
                (usd_dec(principal).amount() - amort).abs() < 1e-6,
                "principal at {day} {principal} vs {amort}"
            );
        }
    };
    let steep_term = ForwardCurve::builder("USD-STEEP-3M")
        .base_date(y0)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.5, 0.9900498337491681),
            (1.0, 0.9753099120283326),
            (1.5, 0.8187307530779818),
            (2.0, 0.6838614092123558),
            (2.5, 0.5712090638488149),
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
            (0.5, 0.9900498337491681),
            (1.0, 0.9753099120283326),
            (1.5, 0.8187307530779818),
            (2.0, 0.6838614092123558),
            (2.5, 0.5712090638488149),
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
            .principal(usd_i(100_000), y0, y0, y2)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2025, Month::March, 1),
                    d(2025, Month::March, 1),
                    usd_i(20_000),
                    usd_i(-20_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(85_000)),
                amortization_periods: None,
                reset_policy: policy,
            })
            .expect("valid amortization")
            .add_floating_window(
                y0,
                y1,
                FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: "CUSTOM-STEEP".into(),
                        forward_curve_id: Some(CurveId::new("USD-STEEP-3M")),
                        spread_bp: dec!(50),
                        gearing: Decimal::ONE,
                        gearing_includes_spread: true,
                        index_floor_bp: None,
                        all_in_floor_bp: None,
                        index_cap_bp: None,
                        all_in_cap_bp: None,
                        overnight_index_constraints: None,
                        reset_lag_days: 0,
                        fixing_calendar_id: None,
                        compounding:
                            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                        overnight_basis: None,
                        index_day_count: Some(DayCount::Act360),
                    },
                    coupon_type: CouponType::Cash,
                    schedule: quarterly_act360(),
                },
            )
            .expect("valid add floating window")
            .add_fixed_window(
                y1,
                y2,
                FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.35),
                    schedule: quarterly_act360(),
                },
            )
            .expect("valid add fixed window");
        let sched = b
            .build(Some(&market), Some(y0))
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
        match policy {
            LevelPaymentResetPolicy::ReamortizeOnReset => {
                verify_cash(
                    &sched,
                    &[
                        (
                            d(2025, Month::April, 15),
                            688.877294534117,
                            4343.449819782017,
                        ),
                        (
                            d(2025, Month::July, 15),
                            735.5946593683232,
                            4299.628420939083,
                        ),
                        (
                            d(2025, Month::October, 15),
                            999.3068358901162,
                            4290.348949016023,
                        ),
                        (
                            d(2026, Month::January, 15),
                            1441.3864525216406,
                            4287.099491786436,
                        ),
                        (
                            d(2026, Month::April, 15),
                            8993.203915366688,
                            4009.353227159972,
                        ),
                        (
                            d(2026, Month::July, 15),
                            8738.412013634526,
                            4264.145128892134,
                        ),
                        (
                            d(2026, Month::October, 15),
                            8453.034427194621,
                            4549.522715332039,
                        ),
                        (
                            d(2027, Month::January, 15),
                            8046.104895434366,
                            4956.452247092294,
                        ),
                    ],
                );
                verify_pik(&sched, &[]);
            }
            LevelPaymentResetPolicy::FixedPaymentCapZero => {
                verify_cash(
                    &sched,
                    &[
                        (
                            d(2025, Month::April, 15),
                            688.877294534117,
                            4343.449819782017,
                        ),
                        (
                            d(2025, Month::July, 15),
                            735.5946593683232,
                            4296.732454947808,
                        ),
                        (
                            d(2025, Month::October, 15),
                            999.3328240241797,
                            4032.9942902919515,
                        ),
                        (
                            d(2026, Month::January, 15),
                            1444.8900831589056,
                            3587.4370311572256,
                        ),
                        (d(2026, Month::April, 15), 9077.196310334337, 0.0),
                        (d(2026, Month::July, 15), 9178.05404711583, 0.0),
                        (d(2026, Month::October, 15), 9278.911783897323, 0.0),
                        (d(2027, Month::January, 15), 9278.911783897323, 0.0),
                    ],
                );
                verify_pik(&sched, &[]);
            }
            LevelPaymentResetPolicy::FixedPaymentNegativeAmort => {
                verify_cash(
                    &sched,
                    &[
                        (
                            d(2025, Month::April, 15),
                            688.877294534117,
                            4343.449819782017,
                        ),
                        (
                            d(2025, Month::July, 15),
                            735.5946593683232,
                            4296.732454947808,
                        ),
                        (
                            d(2025, Month::October, 15),
                            999.3328240241797,
                            4032.9942902919515,
                        ),
                        (
                            d(2026, Month::January, 15),
                            1444.8900831589056,
                            3587.4370311572256,
                        ),
                        (d(2026, Month::April, 15), 5032.327114316131, 0.0),
                        (d(2026, Month::July, 15), 5032.327114316131, 0.0),
                        (d(2026, Month::October, 15), 5032.327114316131, 0.0),
                        (d(2027, Month::January, 15), 5032.327114316131, 0.0),
                    ],
                );
                verify_pik(
                    &sched,
                    &[
                        (d(2026, Month::April, 15), 4044.869196018206),
                        (d(2026, Month::July, 15), 4503.585499169642),
                        (d(2026, Month::October, 15), 5011.196450650771),
                        (d(2027, Month::January, 15), 5459.420133181201),
                    ],
                );
            }
        }
    }

    // 2. Overnight `LevelPayment` + mid-Q1 & mid-Q6 DDTL draws + `RateCutoff(2)` across
    //    `Cash` and `Split { 0.6, 0.4 }` and all 3 `LevelPaymentResetPolicy` variants.
    for coupon_type in [
        CouponType::Cash,
        CouponType::split(dec!(0.6)).expect("cash share"),
    ] {
        for policy in [
            LevelPaymentResetPolicy::ReamortizeOnReset,
            LevelPaymentResetPolicy::FixedPaymentCapZero,
            LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
        ] {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(usd_i(100_000), y0, y0, y2)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        d(2025, Month::March, 1),
                        d(2025, Month::March, 1),
                        usd_i(25_000),
                        usd_i(-25_000),
                        CFKind::Notional,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        d(2026, Month::June, 1),
                        d(2026, Month::June, 1),
                        usd_i(15_000),
                        usd_i(-15_000),
                        CFKind::Notional,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: Some(usd_i(0)),
                    amortization_periods: None,
                    reset_policy: policy,
                })
                .expect("valid amortization")
                .floating_cf(FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: "USD-SOFR".into(),
                        forward_curve_id: Some(CurveId::new("USD-SOFR")),
                        spread_bp: dec!(100),
                        gearing: Decimal::ONE,
                        gearing_includes_spread: true,
                        index_floor_bp: None,
                        all_in_floor_bp: None,
                        index_cap_bp: None,
                        all_in_cap_bp: None,
                        overnight_index_constraints: Some(
                            OvernightIndexConstraintApplication::Daily,
                        ),
                        reset_lag_days: 0,
                        fixing_calendar_id: Some("usny".into()),
                        compounding: FloatingLegCompounding::CompoundedWithRateCutoff {
                            cutoff_days: 2,
                        },
                        overnight_basis: Some(DayCount::Act360),
                        index_day_count: None,
                    },
                    coupon_type,
                    schedule: ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: Tenor::quarterly(),
                            day_count: DayCount::Act360,
                            business_day_convention: BusinessDayConvention::Unadjusted,
                            calendar_id: Some("usny".into()),
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("valid schedule conventions"),
                })
                .expect("valid floating cf");
            let sched = b.build(Some(&market), Some(y0)).unwrap_or_else(|err| {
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
                q1_cash, 1,
                "Q1 mid-period draw must preserve one parent settlement"
            );
            assert_eq!(
                q2_cash, 1,
                "Q2 undisturbed period must emit 1 overnight segment"
            );
            assert_eq!(
                q6_cash, 1,
                "Q6 mid-period draw must preserve one parent settlement"
            );

            // Verify NO duplicate `(series_id, date)` entries in `projected_fixings`
            // (proves `scratch_fixings` prevented Pass-1/Pass-2 duplication!).
            let mut seen_fixings = BTreeSet::new();
            for pf in &sched.get_meta().projected_fixings {
                assert!(
                    seen_fixings.insert((pf.index_id(), pf.date())),
                    "duplicate projected_fixing ({}, {}) in {coupon_type:?} {policy:?}",
                    pf.index_id(),
                    pf.date()
                );
            }

            let last_bal = sched
                .outstanding_by_date()
                .expect("outstanding")
                .last()
                .expect("last")
                .1;
            assert_eq!(last_bal, usd_i(0));

            if matches!(coupon_type, CouponType::Cash) {
                match policy {
                    LevelPaymentResetPolicy::ReamortizeOnReset => {
                        verify_pik(&sched, &[]);
                        verify_cash(
                            &sched,
                            &[
                                (
                                    d(2025, Month::April, 15),
                                    845.2356768239496,
                                    15306.844688385903,
                                ),
                                (
                                    d(2025, Month::July, 15),
                                    833.2429097123955,
                                    15318.846463277556,
                                ),
                                (
                                    d(2025, Month::October, 15),
                                    967.4918530201533,
                                    15327.46878933244,
                                ),
                                (
                                    d(2026, Month::January, 15),
                                    1165.1743851845354,
                                    15344.434267291075,
                                ),
                                (
                                    d(2026, Month::April, 15),
                                    5984.479730239898,
                                    13887.931990906678,
                                ),
                                (
                                    d(2026, Month::July, 15),
                                    5450.4717169104615,
                                    20153.656723034466,
                                ),
                                (
                                    d(2026, Month::October, 15),
                                    4418.011882653611,
                                    21277.9615280544,
                                ),
                                (
                                    d(2027, Month::January, 15),
                                    2313.040901194803,
                                    23382.855549717482,
                                ),
                            ],
                        );
                    }
                    LevelPaymentResetPolicy::FixedPaymentCapZero
                    | LevelPaymentResetPolicy::FixedPaymentNegativeAmort => {
                        verify_pik(&sched, &[]);
                        verify_cash(
                            &sched,
                            &[
                                (
                                    d(2025, Month::April, 15),
                                    845.2356768239496,
                                    15306.844688385903,
                                ),
                                (
                                    d(2025, Month::July, 15),
                                    833.2429097123955,
                                    15318.837455497458,
                                ),
                                (
                                    d(2025, Month::October, 15),
                                    967.4919453647115,
                                    15184.588419845142,
                                ),
                                (
                                    d(2026, Month::January, 15),
                                    1167.2806179217664,
                                    14984.799747288087,
                                ),
                                (
                                    d(2026, Month::April, 15),
                                    6031.689000279225,
                                    10120.391364930627,
                                ),
                                (
                                    d(2026, Month::July, 15),
                                    5857.050043473282,
                                    21451.219249524387,
                                ),
                                (
                                    d(2026, Month::October, 15),
                                    4712.062686068448,
                                    22596.20660692922,
                                ),
                                (
                                    d(2027, Month::January, 15),
                                    2476.680620219242,
                                    24831.588672778427,
                                ),
                            ],
                        );
                    }
                }
            } else {
                match policy {
                    LevelPaymentResetPolicy::ReamortizeOnReset => {
                        verify_pik(
                            &sched,
                            &[
                                (d(2025, Month::April, 15), 338.094_270_729_579_8),
                                (d(2025, Month::July, 15), 333.2971638849582),
                                (d(2025, Month::October, 15), 386.9967412080613),
                                (d(2026, Month::January, 15), 466.0697540738141),
                                (d(2026, Month::April, 15), 2393.791892095959),
                                (d(2026, Month::July, 15), 2180.1886867641846),
                                (d(2026, Month::October, 15), 1767.2047530614443),
                                (d(2027, Month::January, 15), 925.2163604779213),
                            ],
                        );
                        verify_cash(
                            &sched,
                            &[
                                (
                                    d(2025, Month::April, 15),
                                    507.1414060943697,
                                    15644.938959115483,
                                ),
                                (
                                    d(2025, Month::July, 15),
                                    499.9457458274373,
                                    15652.143627162513,
                                ),
                                (
                                    d(2025, Month::October, 15),
                                    580.495111812092,
                                    15714.465530540501,
                                ),
                                (
                                    d(2026, Month::January, 15),
                                    699.1046311107212,
                                    15810.50402136489,
                                ),
                                (
                                    d(2026, Month::April, 15),
                                    3590.6878381439387,
                                    16281.723883002638,
                                ),
                                (
                                    d(2026, Month::July, 15),
                                    3270.283030146277,
                                    22333.84540979865,
                                ),
                                (
                                    d(2026, Month::October, 15),
                                    2650.807129592167,
                                    23045.166281115842,
                                ),
                                (
                                    d(2027, Month::January, 15),
                                    1387.824540716882,
                                    24308.071910195406,
                                ),
                            ],
                        );
                    }
                    LevelPaymentResetPolicy::FixedPaymentCapZero
                    | LevelPaymentResetPolicy::FixedPaymentNegativeAmort => {
                        verify_pik(
                            &sched,
                            &[
                                (d(2025, Month::April, 15), 338.094_270_729_579_8),
                                (d(2025, Month::July, 15), 333.2971638849582),
                                (d(2025, Month::October, 15), 386.9967781458846),
                                (d(2026, Month::January, 15), 466.91224716870653),
                                (d(2026, Month::April, 15), 2412.67560011169),
                                (d(2026, Month::July, 15), 2342.8200173893126),
                                (d(2026, Month::October, 15), 1884.825074427379),
                                (d(2027, Month::January, 15), 990.6722480876969),
                            ],
                        );
                        verify_cash(
                            &sched,
                            &[
                                (
                                    d(2025, Month::April, 15),
                                    507.1414060943697,
                                    15644.938959115483,
                                ),
                                (
                                    d(2025, Month::July, 15),
                                    499.9457458274373,
                                    15652.134619382416,
                                ),
                                (
                                    d(2025, Month::October, 15),
                                    580.4951672188269,
                                    15571.585197991026,
                                ),
                                (
                                    d(2026, Month::January, 15),
                                    700.3683707530598,
                                    15451.711994456793,
                                ),
                                (
                                    d(2026, Month::April, 15),
                                    3619.013400167535,
                                    12533.066965042317,
                                ),
                                (
                                    d(2026, Month::July, 15),
                                    3514.2300260839693,
                                    23794.0392669137,
                                ),
                                (
                                    d(2026, Month::October, 15),
                                    2827.2376116410687,
                                    24481.0316813566,
                                ),
                                (
                                    d(2027, Month::January, 15),
                                    1486.0083721315452,
                                    25822.260920866123,
                                ),
                            ],
                        );
                    }
                }
            }
        }
    }

    // 2b. Overnight `FixedPaymentNegativeAmort` with balloon `final_notional: 95_000` so Y2 36%
    //     overnight interest exceeds origination PMT and triggers negative amortization on BOTH
    //     single- and multi-segment periods (`Cash` and `Split { 0.6, 0.4 }`).
    for coupon_type in [
        CouponType::Cash,
        CouponType::split(dec!(0.6)).expect("cash share"),
    ] {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), y0, y0, y2)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2025, Month::March, 1),
                    d(2025, Month::March, 1),
                    usd_i(25_000),
                    usd_i(-25_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2026, Month::June, 1),
                    d(2026, Month::June, 1),
                    usd_i(15_000),
                    usd_i(-15_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(95_000)),
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
            })
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: Some(CurveId::new("USD-SOFR")),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    index_cap_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("usny".into()),
                    compounding: FloatingLegCompounding::CompoundedWithRateCutoff {
                        cutoff_days: 2,
                    },
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type,
                schedule: ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::quarterly(),
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        calendar_id: Some("usny".into()),
                        stub: StubKind::None,
                        grid: finstack_quant_core::dates::GridMode::Natural,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                    },
                )
                .expect("valid schedule conventions"),
            })
            .expect("valid floating cf");
        let sched = b
            .build(Some(&market), Some(y0))
            .expect("Overnight balloon neg-amort builds");
        sched
            .validate()
            .expect("Overnight balloon neg-amort validates");
        if matches!(coupon_type, CouponType::Cash) {
            verify_pik(&sched, &[(d(2026, Month::April, 15), 5864.30879142813)]);
            verify_cash(
                &sched,
                &[
                    (
                        d(2025, Month::April, 15),
                        845.2356768239496,
                        3745.6591341798035,
                    ),
                    (
                        d(2025, Month::July, 15),
                        921.0631193102104,
                        3669.8316916935423,
                    ),
                    (
                        d(2025, Month::October, 15),
                        1205.4345727729926,
                        3385.4602382307603,
                    ),
                    (
                        d(2026, Month::January, 15),
                        1683.3286002731782,
                        2907.5662107305748,
                    ),
                    (d(2026, Month::April, 15), 4590.894811003753, 0.0),
                    (
                        d(2026, Month::July, 15),
                        11862.440462666995,
                        11812.076264559582,
                    ),
                    (
                        d(2026, Month::October, 15),
                        11904.841845152683,
                        11769.674882073894,
                    ),
                    (
                        d(2027, Month::January, 15),
                        10740.1850749032,
                        12934.331652323377,
                    ),
                ],
            );
        } else {
            verify_pik(
                &sched,
                &[
                    (d(2025, Month::April, 15), 338.094_270_729_579_8),
                    (d(2025, Month::July, 15), 368.42524772408416),
                    (d(2025, Month::October, 15), 482.173829109197),
                    (d(2026, Month::January, 15), 673.3314401092713),
                    (d(2026, Month::April, 15), 4182.081440972753),
                    (d(2026, Month::April, 15), 1682.2273504553766),
                    (d(2026, Month::July, 15), 4744.976185066798),
                    (d(2026, Month::October, 15), 4761.936738061073),
                    (d(2027, Month::January, 15), 4296.07402996128),
                ],
            );
            verify_cash(
                &sched,
                &[
                    (
                        d(2025, Month::April, 15),
                        507.1414060943697,
                        4083.753404909383,
                    ),
                    (
                        d(2025, Month::July, 15),
                        552.6378715861262,
                        4038.2569394176267,
                    ),
                    (
                        d(2025, Month::October, 15),
                        723.2607436637956,
                        3867.6340673399573,
                    ),
                    (
                        d(2026, Month::January, 15),
                        1009.9971601639069,
                        3580.897650839846,
                    ),
                    (d(2026, Month::April, 15), 4590.894811003753, 0.0),
                    (
                        d(2026, Month::July, 15),
                        7117.4642776001965,
                        16557.05244962638,
                    ),
                    (
                        d(2026, Month::October, 15),
                        7142.905107091609,
                        16531.611620134965,
                    ),
                    (
                        d(2027, Month::January, 15),
                        6444.111044941919,
                        17230.405682284658,
                    ),
                ],
            );
        }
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
    //    `Split { 0.8, 0.2 }`, issue-date step, equal-rate merge step, 2 skipped steps between
    //    adjacent periods, and Y2 jump to 40% + mid-Q5 DDTL draw.
    // CASHFLOWS-002 rejects a historical step, even if the first
    // in-horizon step would otherwise mask it.
    let mut invalid = CashFlowSchedule::builder();
    invalid
        .principal(usd_i(100_000), y0, y0, y2)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::None)
        .expect("valid amortization")
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: dec!(0.02),
            step_schedule: vec![(d(2024, Month::June, 1), dec!(0.03)), (y0, dec!(0.04))],
            schedule: quarterly_act360(),
        })
        .expect("ordered steps");
    assert_validation_err_contains(invalid.build(None, None), "outside the instrument horizon");

    let mut b_step = CashFlowSchedule::builder();
    let _ = b_step
        .principal(usd_i(100_000), y0, y0, y2)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .add_principal_event(
            PrincipalEventSpec::new(
                d(2026, Month::March, 1),
                d(2026, Month::March, 1),
                usd_i(30_000),
                usd_i(-30_000),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .amortization(AmortizationSpec::LevelPayment {
            start: None,
            end: None,
            final_notional: Some(usd_i(85_000)),
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
        })
        .expect("valid amortization")
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::split(dec!(0.8)).expect("cash share"),
            initial_rate: dec!(0.02),
            step_schedule: vec![
                (y0, dec!(0.03)),
                (d(2025, Month::April, 15), dec!(0.03)),
                (d(2025, Month::May, 1), dec!(0.04)),
                (d(2025, Month::June, 1), dec!(0.05)),
                (y1, dec!(0.40)),
            ],
            schedule: quarterly_act360(),
        })
        .expect("valid step up cf");
    let step_sched = b_step
        .build(None, None)
        .expect("step-up multi-seg neg-amort");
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
    // Q5 has one contractual split and no service deferral. Its draw
    // changes the two contributions, not the payment or PIK count.
    assert_eq!(
        step_sched.get_meta().coupon_calculations[4]
            .contributions
            .len(),
        2
    );
    assert_eq!(q5_fixed.len(), 1);
    assert_eq!(q5_pik.len(), 1);
    // Verify exact step-up rates per period (issue-date 2025-01-15 overrides initial_rate 0.02 -> 0.03;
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
    verify_pik(
        &step_sched,
        &[
            (d(2025, Month::April, 15), 150.0),
            (d(2025, Month::July, 15), 143.08599524667784),
            (d(2025, Month::October, 15), 226.55066156420918),
            (d(2026, Month::January, 15), 213.07053471889157),
            (d(2026, Month::April, 15), 1860.6638750216991),
            (d(2026, Month::July, 15), 2060.165278986685),
            (d(2026, Month::October, 15), 1977.3237648030922),
            (d(2027, Month::January, 15), 1863.3748280574353),
        ],
    );
    verify_cash(
        &step_sched,
        &[
            (d(2025, Month::April, 15), 600.0, 5807.585551640986),
            (
                d(2025, Month::July, 15),
                572.3439809867114,
                5835.241570654274,
            ),
            (
                d(2025, Month::October, 15),
                906.2026462568367,
                5501.382905384148,
            ),
            (
                d(2026, Month::January, 15),
                852.2821388755663,
                5555.303412765419,
            ),
            (
                d(2026, Month::April, 15),
                7442.655500086797,
                8017.552621270581,
            ),
            (
                d(2026, Month::July, 15),
                8240.66111594674,
                7219.547005410637,
            ),
            (
                d(2026, Month::October, 15),
                7909.295059212369,
                7550.913062145009,
            ),
            (
                d(2027, Month::January, 15),
                7453.499312229741,
                8006.708809127636,
            ),
        ],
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

    // 4. DDTL from a zero initial balance. One custom term quote per
    //    semiannual parent, with mid-P1 and mid-P3 draws.
    let ddtl_rate_spec = FloatingRateSpec {
        index_id: "CUSTOM-STEEP".into(),
        forward_curve_id: Some(CurveId::new("USD-STEEP-3M")),
        spread_bp: dec!(50),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        index_cap_bp: None,
        all_in_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: Some(DayCount::Act360),
    };
    let ddtl_sched_params =
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");

    for policy in [
        LevelPaymentResetPolicy::ReamortizeOnReset,
        LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
    ] {
        let mut b_ddtl = CashFlowSchedule::builder();
        let _ = b_ddtl
            .principal(usd_i(0), y0, y0, y2)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2025, Month::March, 1),
                    d(2025, Month::March, 1),
                    usd_i(50_000),
                    usd_i(-50_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .add_principal_event(
                PrincipalEventSpec::new(
                    d(2026, Month::March, 1),
                    d(2026, Month::March, 1),
                    usd_i(50_000),
                    usd_i(-50_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(usd_i(0)),
                amortization_periods: None,
                reset_policy: policy,
            })
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: ddtl_rate_spec.clone(),
                coupon_type: CouponType::Cash,
                schedule: ddtl_sched_params.clone(),
            })
            .expect("valid floating cf");
        let sched_ddtl = b_ddtl
            .build(Some(&market), Some(y0))
            .unwrap_or_else(|err| panic!("DDTL {policy:?} failed: {err}"));
        sched_ddtl.validate().expect("DDTL validates");
        // Independent ACT/360 log-linear reference. The first forward
        // spans 180 days at 2% then one at 3%, plus 50 bp spread.
        // Only the 136 days after the USD 50,000 draw earn interest.
        let parent = &sched_ddtl.get_meta().coupon_calculations[0];
        assert_eq!(parent.contributions.len(), 2);
        assert_eq!(parent.contributions[0].end, d(2025, Month::March, 1));
        assert_eq!(parent.contributions[0].balance, usd_i(0));
        assert_eq!(parent.contributions[1].balance, usd_i(50_000));
        let first = sched_ddtl.coupons().next().expect("first DDTL coupon");
        assert_eq!(first.get_date(), d(2025, Month::July, 15));
        assert!((first.get_amount().amount() - 475.1821338519565).abs() < 1e-8);
        let total_repaid: Decimal = aggregate_usd(
            sched_ddtl
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Amortization
                        || (f.get_kind() == CFKind::Notional && f.get_date() == y2)
                })
                .map(|f| (f.get_date(), f.get_amount())),
        );
        verify_pik(&sched_ddtl, &[]);
        assert_eq!(total_repaid, dec!(100000));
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
        .principal(usd_dec(one_e20), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_dec(one_e_neg10),
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::ZERO,
            schedule: annual_30360(),
        })
        .expect("valid fixed cf");
    match b1.build(None, None) {
        Err(Error::Input(InputError::ConversionOverflow)) => {}
        other => panic!("expected InputError::ConversionOverflow on d1 scale loss, got: {other:?}"),
    }

    // The principal batch precedes amortization. The new balance on the
    // maturity date would require 31 digits, beyond Decimal capacity.
    let mut b2 = CashFlowSchedule::builder();
    let _ = b2
        .principal(usd_dec(one_e20), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .add_principal_event(
            PrincipalEventSpec::new(
                mat,
                mat,
                usd_dec(one_e_neg10),
                usd_dec(dec!(-0.0000000001)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: usd_i(0),
        })
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::ZERO,
            schedule: annual_30360(),
        })
        .expect("valid fixed cf");
    assert!(matches!(
        b2.build(None, None),
        Err(Error::Input(InputError::ConversionOverflow))
    ));
}

// ---------------------------------------------------------------------------
// GAP-8: icma_coupon_period k=2401 & Date::MAX overflow, icma_year_fraction
//        p_start>start & grid-limit errors, deferred seasoned validation,
//        long joint-calendar ids, observed_published_fixing fallbacks
// ---------------------------------------------------------------------------

#[test]
fn tier5_m4_gap8_icma_bounds_deferred_seasoned_validation_joint_cal_and_observed_fixing() {
    // The 15th is the nominal anchor, independent of the requested stub end.
    let anchor = d(2025, Month::January, 15);
    let pair = icma_coupon_period(
        d(2225, Month::February, 15),
        d(2225, Month::February, 25),
        Tenor::monthly(),
        StubKind::ShortBack,
        finstack_quant_core::dates::GridMode::Natural,
        anchor,
    )
    .expect("long forward reference");
    assert_eq!(
        pair,
        (d(2225, Month::February, 15), d(2225, Month::March, 15))
    );

    let max_overflow = icma_coupon_period(
        d(9999, Month::June, 1),
        d(9999, Month::June, 15),
        Tenor::annual(),
        StubKind::ShortBack,
        finstack_quant_core::dates::GridMode::Natural,
        d(9999, Month::June, 1),
    );
    match max_overflow {
        Err(Error::Input(InputError::InvalidDateRange)) => {}
        Err(Error::Validation(ref msg)) if msg.to_lowercase().contains("date range") => {}
        other => panic!("expected date-range overflow error, got: {other:?}"),
    }

    // 2. `icma_year_fraction`: `p_start > start` loop & grid-limit errors (`q > 2400` and `q < -2400`).
    let start = d(2025, Month::January, 15);
    let end = d(2025, Month::April, 20);
    let cp = Some(IcmaGrid {
        coupon_period: (d(2025, Month::January, 31), d(2025, Month::February, 28)),
        anchor: d(2025, Month::January, 31),
    });
    let yf_sliced =
        icma_year_fraction(DayCount::ActActIsma, Some(Tenor::monthly()), cp, start, end)
            .expect("p_start > start sliced year fraction");
    let expected_yf = 0.26523297491039427;
    assert!(
        (yf_sliced - expected_yf).abs() < 1e-15,
        "got {yf_sliced}, expected {expected_yf}"
    );
    let first_stub = DayCount::ActActIsma
        .year_fraction(
            start,
            d(2025, Month::January, 31),
            DayCountContext {
                frequency: Some(Tenor::monthly()),
                coupon_period: Some((d(2024, Month::December, 31), d(2025, Month::January, 31))),
                ..Default::default()
            },
        )
        .expect("s0");
    let last_stub = DayCount::ActActIsma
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
    assert!((first_stub - 0.043010752688172046).abs() < 1e-15);
    assert!((last_stub - 0.05555555555555555).abs() < 1e-15);

    let cp_2025 = Some(IcmaGrid {
        coupon_period: (d(2025, Month::January, 15), d(2025, Month::February, 15)),
        anchor: d(2025, Month::January, 15),
    });
    // Two complete monthly coupons contribute two twelfths regardless of anchor distance.
    for year in [1820, 2230] {
        let value = icma_year_fraction(
            DayCount::ActActIsma,
            Some(Tenor::monthly()),
            cp_2025,
            d(year, Month::January, 15),
            d(year, Month::March, 15),
        )
        .expect("two monthly coupons");
        assert!((value - 0.166_666_666_666_666_66).abs() < 1e-15);
    }

    // 3. `ResolvedTermConventions::compile` deferred projection-only validation for seasoned coupons:
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::April, 15);
    let fwd_6m = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(d(2025, Month::January, 1))
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::semi_annual())
        .knots([(0.0, 1.0), (1.0, 0.951229424500714)])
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
        .principal(usd_i(100_000), issue, issue, mat)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some(CurveId::new("USD-SOFR-6M")),
                spread_bp: dec!(50),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                index_cap_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: Some("usny".into()),
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: Some(DayCount::Act360),
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        })
        .expect("valid floating cf");

    let seasoned_ok = b_seasoned
        .build(Some(&market_seasoned), Some(d(2025, Month::February, 1)))
        .expect("seasoned coupon with historical fixing MUST defer projection validation");
    let c = seasoned_ok.coupons().next().expect("coupon");
    assert!(
        (c.get_rate().expect("rate") - 0.048).abs() < 1e-12,
        "seasoned rate must use historical 0.043 + 50bp = 0.048"
    );

    assert_validation_err_contains(
        b_seasoned.build(Some(&market_seasoned), Some(d(2025, Month::January, 1))),
        "differs",
    );

    // 4. `term_reset_date` reports an unknown fixing calendar of any length in full.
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
