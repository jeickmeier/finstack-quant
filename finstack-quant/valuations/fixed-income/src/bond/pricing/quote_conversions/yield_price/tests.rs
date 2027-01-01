use super::super::types::YieldCompounding;

use super::*;
use crate::bond::pricing::settlement::QuoteDateContext;
use crate::bond::pricing::ytm_solver::{YtmPricingSpec, solve_bond_ytm};
use crate::bond::{
    Bond, CallPut, CallPutSchedule, MakeWholeSpec, ProtectionWindow, ReturnFloorSpec,
};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use time::macros::date;

#[test]
fn icma_ytm_is_invariant_to_weekend_payment_roll() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind};
    let as_of = date!(2025 - 04 - 01);
    let mut rolled = {
        let __issue = date!(2024 - 12 - 15);
        let __maturity = date!(2026 - 12 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("WEEKEND".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .unwrap();
    if let crate::bond::CashflowSpec::Fixed(spec) = &mut rolled.cashflow_spec {
        spec.schedule
            .update(|input| input.day_count = DayCount::ActActIsma)
            .expect("valid schedule update");
    }
    let mut unadjusted = rolled.clone();
    if let crate::bond::CashflowSpec::Fixed(spec) = &mut unadjusted.cashflow_spec {
        spec.schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
            .expect("valid schedule update");
    }
    let market = MarketContext::new();
    let rolled_flows = rolled.pricing_dated_cashflows(&market, as_of).unwrap();
    let unadjusted_flows = unadjusted.pricing_dated_cashflows(&market, as_of).unwrap();
    assert_ne!(rolled_flows[0].0, unadjusted_flows[0].0);
    let price = price_from_ytm(&unadjusted, &unadjusted_flows, as_of, 0.04).unwrap();
    assert!((price - 103.09718287261364).abs() < 1e-10, "{price}");
    let rolled_yield = solve_bond_ytm(
        &rolled,
        &rolled_flows,
        as_of,
        Money::new(103.09718287261364, Currency::USD).unwrap(),
        YtmPricingSpec {
            day_count: DayCount::ActActIsma,
            notional: rolled.notional,
            coupon_rate: 0.05,
            compounding: YieldCompounding::Street,
            frequency: rolled.cashflow_spec.frequency(),
        },
    )
    .unwrap();
    assert!((rolled_yield - 0.04).abs() < 1e-10, "{rolled_yield}");
}

#[test]
fn street_slots_preserve_payment_order_and_duplicate_cash_at_one_maturity() {
    use crate::bond::CashflowSpec;
    use finstack_quant_core::dates::{BusinessDayConvention, DateExt, StubKind, Tenor};
    let issue = date!(2025 - 01 - 15);
    let cash = Money::from((1_i64, Currency::USD));
    // US 30/360 monthly grid in exact year fractions.
    let times: Vec<f64> = serde_json::from_str(include_str!("monthly_times.json")).unwrap();
    for months in [12, 60, 360] {
        let maturity = issue.add_months(months).unwrap();
        let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("STREET-SLOTS".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();
        bond.cashflow_spec =
            CashflowSpec::fixed(0.05, Tenor::monthly(), DayCount::Thirty360).unwrap();
        if let CashflowSpec::Fixed(fixed) = &mut bond.cashflow_spec {
            fixed
                .schedule
                .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
                .expect("valid schedule update");
        }
        let mut flows: Vec<_> = (0..=months)
            .map(|slot| (issue.add_months(slot).unwrap(), cash))
            .collect();
        flows.push((maturity, bond.notional));
        conventions::SLOT_WORK.with(|work| work.set((0, 0)));
        let (timed, compounding) = street_flow_times(&bond, &flows, issue).unwrap();
        let payments = usize::try_from(months).unwrap();
        assert_eq!(
            conventions::SLOT_WORK.with(std::cell::Cell::get),
            (payments, payments + 1)
        );
        assert!(matches!(compounding, YieldCompounding::Street));
        assert_eq!(timed.len(), flows.len());
        for (index, &(date, time, amount)) in timed.iter().enumerate() {
            assert_eq!((date, amount), flows[index]);
            assert!((time - times[index.min(payments)]).abs() < 1e-14);
        }
        let missing = maturity.previous_day().unwrap();
        assert!(
            street_flow_times(&bond, &[(missing, cash)], issue)
                .unwrap_err()
                .to_string()
                .contains("cannot resolve the contractual coupon slot")
        );
    }
}

#[test]
fn street_slots_share_one_maturity_clock_across_yield_and_risk() {
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;

    let issue = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = issue;
        let __maturity = date!(2030 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("STREET-RISK".into())
                .notional(Money::from((1_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(98.0);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", issue, 0.04, DayCount::Act365F).unwrap())
        .unwrap();
    let mut menu = [
        MetricId::Ytm,
        MetricId::DurationMac,
        MetricId::DurationMod,
        MetricId::Convexity,
        MetricId::YieldDv01,
    ];
    for as_of in [issue, date!(2029 - 11 - 15)] {
        let price = |metrics: &[MetricId]| {
            bond.price_with_metrics(&market, as_of, metrics, Default::default())
                .unwrap()
        };
        let reference = menu
            .clone()
            .map(|id| price(std::slice::from_ref(&id)).get_measures()[&id]);
        conventions::SLOT_WORK.with(|work| work.set((0, 0)));
        let result = price(&menu);
        let (indexed, lookups) = conventions::SLOT_WORK.with(std::cell::Cell::get);
        assert_eq!(indexed, 10);
        let quote = QuoteDateContext::new(&bond, &market, as_of).unwrap();
        let flows = quote.entitled_flows(&bond, &market, as_of).unwrap();
        assert_eq!(
            lookups,
            flows
                .iter()
                .filter(|(date, _)| *date > quote.quote_date)
                .count(),
        );
        for (id, expected) in menu.iter().zip(reference) {
            assert_eq!(result.get_measures()[id], expected, "{id} at {as_of}");
        }
        menu.reverse();
    }
}

#[test]
fn street_slots_reject_ambiguous_payment_only_if_cash_requires_it() {
    let issue = date!(2025 - 01 - 15);
    let first = date!(2025 - 02 - 17);
    let duplicate = date!(2025 - 03 - 17);
    let amount = Money::from((1_i64, Currency::USD));
    let time = |date| {
        conventions::street_payment_times(
            [first, duplicate, duplicate].into_iter(),
            &[(date, amount)],
            issue,
            0,
            1.0,
            12.0,
        )
    };
    assert_eq!(
        time(first).unwrap(),
        vec![(first, 0.08333333333333333, amount)]
    );
    assert!(
        time(duplicate)
            .unwrap_err()
            .to_string()
            .contains("cannot resolve the contractual coupon slot")
    );
}

#[test]
fn street_yield_uses_simple_discounting_in_the_final_contractual_period() {
    let as_of = date!(2025 - 11 - 15);
    let bond = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2026 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("STREET-FINAL".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .unwrap();
    let flows = bond
        .pricing_dated_cashflows(&MarketContext::new(), as_of)
        .unwrap();
    // USD 102.50 due in 60/360 of a year at 12% simple, to rounding precision.
    let expected = 100.49019607843137;
    let actual = price_from_ytm(&bond, &flows, as_of, 0.12).unwrap();
    assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
}

#[test]
fn time_based_moosmuller_rejects_context_free_df_from_yield() {
    // VALUATIONS-BONDS-10 §5: context-free fractional-time Moosmüller fallback
    // is retired; callers must use dated-schedule `price_from_moosmuller_ytm`.
    for t in [0.125, 1.125] {
        let err = df_from_yield(
            0.04,
            t,
            YieldCompounding::Moosmuller,
            finstack_quant_core::dates::Tenor::semi_annual(),
        )
        .expect_err("context-free Moosmuller df_from_yield must be rejected");
        assert!(
            err.to_string().contains("price_from_moosmuller_ytm"),
            "{err}"
        );
    }
}

#[test]
fn exit_windows_keep_exact_contractual_boundaries() {
    let mut bond = Bond::example().expect("example bond");
    let start = date!(2027 - 01 - 10);
    let flow_date = date!(2027 - 01 - 15);
    let end = date!(2027 - 01 - 20);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start,
            end,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let flows = vec![(flow_date, Money::from((5_i64, Currency::USD)))];

    let dates: Vec<_> = enumerate_exit_paths(&bond, &flows, date!(2026 - 01 - 01))
        .into_iter()
        .map(|candidate| candidate.date)
        .collect();
    assert_eq!(dates, vec![start, flow_date, end]);
}

#[test]
fn same_date_calls_retain_distinct_make_whole_terms_while_puts_collapse() {
    let mut bond = Bond::example().expect("example bond");
    let exercise_date = date!(2027 - 01 - 15);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![
            CallPut {
                start: date!(2027 - 01 - 10),
                end: exercise_date,
                price_pct_of_par: 100.0,
                make_whole: Some(MakeWholeSpec {
                    reference_curve_id: "REF-A".into(),
                    spread_bp: 25.0,
                }),
            },
            CallPut {
                start: exercise_date,
                end: date!(2027 - 01 - 20),
                price_pct_of_par: 99.0,
                make_whole: Some(MakeWholeSpec {
                    reference_curve_id: "REF-B".into(),
                    spread_bp: 50.0,
                }),
            },
        ],
        puts: vec![
            CallPut {
                start: exercise_date,
                end: exercise_date,
                price_pct_of_par: 98.0,
                make_whole: None,
            },
            CallPut {
                start: exercise_date,
                end: exercise_date,
                price_pct_of_par: 101.0,
                make_whole: None,
            },
        ],
    });

    let candidates = enumerate_exit_paths(&bond, &[], date!(2026 - 01 - 01));
    let calls: Vec<_> = candidates
        .iter()
        .filter(|candidate| candidate.date == exercise_date)
        .filter_map(|candidate| candidate.make_whole.as_ref())
        .collect();
    let puts: Vec<_> = candidates
        .iter()
        .filter(|candidate| candidate.date == exercise_date && candidate.make_whole.is_none())
        .collect();

    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .any(|spec| spec.reference_curve_id.as_str() == "REF-A")
    );
    assert!(
        calls
            .iter()
            .any(|spec| spec.reference_curve_id.as_str() == "REF-B")
    );
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0].price_pct_of_par, 101.0);
}

#[test]
fn make_whole_redemption_uses_reference_value_above_fixed_floor() {
    let as_of = date!(2025 - 01 - 01);
    let exercise_date = date!(2026 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2027 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_decimal(0.10).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("MW-WORKOUT".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date,
            price_pct_of_par: 50.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "USD-REF".into(),
                spread_bp: 0.0,
            }),
        }],
        puts: Vec::new(),
    });
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("USD-REF")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("reference curve"),
        )
        .expect("insert market curve");
    let flows = bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("pricing flows");
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("cashflow schedule");
    let basis = RedemptionBasis::new(
        &schedule,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .expect("redemption basis");
    let candidate = enumerate_exit_paths(&bond, &flows, as_of)
        .into_iter()
        .find(|candidate| candidate.date == exercise_date)
        .expect("make-whole candidate");

    let redemption = exercise_redemption_amount(&bond, &market, &flows, &basis, &candidate)
        .expect("make-whole redemption");
    // The Jan 1 exercise precedes the rolled Jan 2 payment. At zero rates
    // all three outstanding USD 5 coupons and par remain.
    let remaining_reference_value = 115.0;

    assert!((redemption - remaining_reference_value).abs() < 1e-10);
    assert!(redemption > 100.0);
}

#[test]
fn quoted_workout_uses_make_whole_redemption_when_selecting_ytw_path() {
    let as_of = date!(2025 - 01 - 15);
    let exercise_date = date!(2025 - 12 - 15);
    let mut make_whole_bond = {
        let __issue = as_of;
        let __maturity = date!(2027 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_decimal(0.10).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("MW-QUOTED-WORKOUT".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    make_whole_bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    make_whole_bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date,
            price_pct_of_par: 50.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "USD-REF".into(),
                spread_bp: 0.0,
            }),
        }],
        puts: Vec::new(),
    });
    let mut fixed_strike_bond = make_whole_bond.clone();
    fixed_strike_bond
        .call_put
        .as_mut()
        .expect("call schedule")
        .calls[0]
        .make_whole = None;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("USD-REF")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("reference curve"),
        )
        .expect("insert market curve");

    let make_whole_flows = make_whole_bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("pricing flows");
    let make_whole_path = crate::bond::pricing::quote_conversions::quoted_workout_path(
        &make_whole_bond,
        &market,
        as_of,
        &make_whole_flows,
    )
    .expect("make-whole workout")
    .expect("callable workout path")
    .flows;
    let fixed_flows = fixed_strike_bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("pricing flows");
    let fixed_path = crate::bond::pricing::quote_conversions::quoted_workout_path(
        &fixed_strike_bond,
        &market,
        as_of,
        &fixed_flows,
    )
    .expect("fixed-strike workout")
    .expect("callable workout path")
    .flows;

    let make_whole_exit = make_whole_path
        .iter()
        .map(|(date, _)| *date)
        .max()
        .expect("make-whole exit date");
    let fixed_exit = fixed_path
        .iter()
        .map(|(date, _)| *date)
        .max()
        .expect("fixed-strike exit date");
    assert!(make_whole_exit > exercise_date);
    assert_eq!(fixed_exit, exercise_date);

    let target_ytw = 0.10;
    let maturity_price = price_from_ytm(
        &make_whole_bond,
        &make_whole_flows,
        date!(2025 - 01 - 16),
        target_ytw,
    )
    .expect("maturity price");
    let make_whole_price =
        price_from_ytw(&make_whole_bond, &market, as_of, target_ytw).expect("make-whole YTW price");
    let fixed_price = price_from_ytw(&fixed_strike_bond, &market, as_of, target_ytw)
        .expect("fixed-strike YTW price");
    assert!(
        (maturity_price - 100.02710932067316).abs() < 1e-10,
        "{maturity_price}"
    );
    assert!(
        (make_whole_price - 100.02710932067316).abs() < 1e-10,
        "{make_whole_price}"
    );
    assert!(
        (fixed_price - 54.308531982043036).abs() < 1e-10,
        "{fixed_price}"
    );
}

#[test]
fn price_from_ytw_matches_ytm_for_bullet_with_rolled_final_payment() {
    let as_of = date!(2025 - 01 - 03);
    let bond = {
        let __issue = as_of;
        let __maturity = date!(2026 - 01 - 03);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("YTW-ROLLED-MATURITY".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    let market = MarketContext::new();
    let quote_ctx = QuoteDateContext::new(&bond, &market, as_of).expect("quote context");
    let flows = quote_ctx
        .entitled_flows(&bond, &market, as_of)
        .expect("entitled flows");
    assert!(flows.iter().any(|(date, _)| *date > bond.maturity));

    let target_yield = 0.04;
    let expected =
        price_from_ytm(&bond, &flows, quote_ctx.quote_date, target_yield).expect("YTM price");
    let actual = price_from_ytw(&bond, &market, as_of, target_yield).expect("YTW inverse price");

    assert!((expected - 101.0041107478641).abs() < 1e-12, "{expected}");
    assert!((actual - 101.0041107478641).abs() < 1e-12, "{actual}");
}

#[test]
fn same_day_coupon_precedes_exercise_in_ytw_price_and_round_trip() {
    let issue = date!(2024 - 01 - 15);
    let as_of = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = issue;
        let __maturity = date!(2026 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_decimal(0.10).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("YTW-SAME-DAY-EXERCISE".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = MarketContext::new();
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("cashflow schedule");
    let inclusive_flows = bond
        .pricing_dated_cashflows_from_schedule_inclusive(&schedule, as_of, as_of)
        .expect("inclusive exercise flows");
    let coupon = inclusive_flows
        .iter()
        .find(|(date, _)| *date == as_of)
        .expect("same-day coupon");
    assert!((coupon.1.amount() - 5.0).abs() < 1e-10);
    // At the coupon yield the ex-coupon bullet is par. Including today's
    // USD 5, the maturity path costs USD 105 and the call pays USD 106.
    let target_ytw = 0.10;
    let maturity_price = 105.0;
    assert!(
        (price_from_ytm(&bond, &inclusive_flows, as_of, target_ytw).unwrap() - 100.0).abs() < 1e-10
    );

    let trade_date = date!(2025 - 01 - 14);
    let inverted =
        price_from_ytw(&bond, &market, trade_date, target_ytw).expect("same-day YTW price");
    assert!((inverted - maturity_price).abs() < 1e-10);

    let strict_flows = bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("strict quote flows");
    let (solved, selected_path) = solve_ytw_from_flows(
        &bond,
        &market,
        &strict_flows,
        as_of,
        Money::new(inverted, Currency::USD).expect("valid money fixture"),
        &schedule,
    )
    .expect("same-day YTW solve");
    assert!((solved - target_ytw).abs() < 1e-10);
    assert!(
        selected_path
            .iter()
            .any(|(date, amount)| *date == as_of && amount.amount() > 0.0)
    );
}

#[test]
fn price_from_ytw_lowers_return_floor_only_bond_into_workout_paths() {
    let as_of = date!(2025 - 01 - 15);
    let exercise_date = date!(2025 - 12 - 15);
    let bullet = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_decimal(0.10).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("YTW-RETURN-FLOOR".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    let mut floored = bullet.clone().with_return_floor(
        ReturnFloorSpec::moic(
            0.50,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::Between {
            start: exercise_date,
            end: exercise_date.next_day().expect("following date"),
        }),
    );
    // Attach separately authorized contractual call matching the test window
    // (VALUATIONS-BONDS-05).
    floored.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date.next_day().expect("following date"),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });

    let market = MarketContext::new();
    let target_ytw = 0.0;
    let bullet_price =
        price_from_ytw(&bullet, &market, as_of, target_ytw).expect("bullet YTW price");
    let floored_price =
        price_from_ytw(&floored, &market, as_of, target_ytw).expect("floor YTW price");

    let effective = floored
        .effective_for_pricing(&market, as_of)
        .expect("lowered floor");
    assert!(effective.return_floor.is_none());
    assert!(
        effective
            .call_put
            .as_ref()
            .is_some_and(CallPutSchedule::has_options)
    );
    let calls = effective.call_put.expect("effective call schedule").calls;
    assert_eq!(calls.len(), 2);
    for (call, day) in calls.iter().zip([exercise_date, date!(2025 - 12 - 16)]) {
        assert_eq!((call.start, call.end), (day, day));
        assert_eq!(call.price_pct_of_par, 100.0);
    }
    // At zero yield the bullet pays ten USD 5 coupons and par.
    // The December 15 call pays par and 150 days of 30/360 accrued.
    assert!((bullet_price - 150.0).abs() < 1e-12, "{bullet_price}");
    assert!(
        (floored_price - 109.16666666666667).abs() < 1e-12,
        "{floored_price}"
    );
}

#[test]
fn terminal_exercise_replaces_contractual_redemption() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let schedule = CashFlowSchedule::from_flows(
        vec![
            {
                let cash = Money::from((-100_i64, Currency::USD));
                CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(
                        finstack_quant_core::money::Money::zero(cash.currency()),
                        issue,
                    )
                    .build()
                    .expect("valid cashflow")
            },
            CashFlowParams::new(
                maturity,
                None,
                Money::from((5_i64, Currency::USD)),
                CFKind::Fixed,
                1.0,
                Some(0.05),
            )
            .with_accrual(
                finstack_quant_core::cashflow::CashFlowAccrual::new(
                    issue,
                    maturity,
                    DayCount::Act365F,
                    None,
                    Default::default(),
                )
                .expect("contractual coupon"),
            )
            .build()
            .expect("valid cashflow"),
            {
                let cash = Money::from((100_i64, Currency::USD));
                CashFlowParams::new(maturity, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(cash.checked_neg(), maturity)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");

    let (principal, replaced) =
        RedemptionBasis::new(&schedule, finstack_quant_core::currency::Currency::USD, &[])
            .expect("redemption basis")
            .exercise_principal_and_replaced_redemption(maturity, maturity)
            .expect("covered maturity");
    assert_eq!(principal, 100.0);
    assert_eq!(replaced, 100.0);
}
