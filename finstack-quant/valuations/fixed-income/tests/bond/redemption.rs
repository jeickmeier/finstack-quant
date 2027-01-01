//! Redemption of a whole bond before maturity.
//!
//! The bond is USD 10 million, 6% semi-annual on 30/360, issued 1 January 2025.
//! Interest to 1 October 2025 is 90 days: 150,000.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::AmortizationSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, BondRedemption, CallPut, CallPutSchedule, CashflowSpec, MakeWholeSpec,
};
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);

fn call(start: Date, end: Date, price_pct_of_par: f64) -> CallPut {
    CallPut {
        start,
        end,
        price_pct_of_par,
        make_whole: None,
    }
}

fn bond(calls: Vec<CallPut>) -> Bond {
    let mut bond = {
        let __issue = ISSUE;
        let __maturity = date!(2027 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).expect("rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::None,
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("NOTES".into())
                .notional(Money::from((10_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id(CurveId::from("USD-OIS"))
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    bond.call_put = (!calls.is_empty()).then(|| CallPutSchedule {
        calls,
        puts: Vec::new(),
    });
    bond
}

fn redeem(
    bond: &Bond,
    market: &MarketContext,
    date: Date,
) -> finstack_quant_core::Result<Option<BondRedemption>> {
    let schedule = bond
        .raw_cashflow_schedule(market, ISSUE)
        .expect("fixed-rate schedule");
    bond.redeem(&schedule, market, date)
}

#[test]
fn a_called_bond_pays_earned_interest_and_par_on_the_date() {
    let callable = bond(vec![
        call(date!(2025 - 07 - 01), date!(2026 - 12 - 31), 103.0),
        call(date!(2025 - 10 - 01), date!(2026 - 12 - 31), 102.0),
    ]);
    let redemption = redeem(&callable, &MarketContext::new(), date!(2025 - 10 - 01))
        .expect("redemption")
        .expect("callable");
    // The cheaper of the two windows in force.
    assert!((redemption.price - 1.02).abs() < 1e-12);
    let parents = &redemption.schedule.get_meta().coupon_calculations;
    assert_eq!(parents.len(), 2);
    assert_eq!(parents[1].accrual.get_start(), date!(2025 - 07 - 01));
    assert_eq!(parents[1].accrual.get_end(), date!(2025 - 10 - 01));
    assert_eq!(parents[1].cash, Money::from((150_000_i64, Currency::USD)));
    redemption
        .schedule
        .get_coupon_parent_indices()
        .expect("every retained parent reconciles");

    let after_first_coupon: Vec<_> = redemption
        .schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() > date!(2025 - 07 - 01))
        .map(|flow| (flow.get_date(), flow.get_kind(), flow.get_amount().amount()))
        .collect();
    assert_eq!(after_first_coupon.len(), 2, "{after_first_coupon:?}");
    for (kind, amount) in [(CFKind::Fixed, 150_000.0), (CFKind::Notional, 10_000_000.0)] {
        assert!(
            after_first_coupon.iter().any(|(date, row_kind, paid)| {
                *date == date!(2025 - 10 - 01) && *row_kind == kind && (paid - amount).abs() < 0.005
            }),
            "{kind:?} {amount} in {after_first_coupon:?}"
        );
    }
    let balances = redemption.schedule.outstanding_by_date().expect("balances");
    assert_eq!(
        balances.last().map(|(_, balance)| balance.amount()),
        Some(0.0)
    );
}

#[test]
fn a_bond_outside_its_call_windows_is_not_redeemed() {
    let callable = bond(vec![call(
        date!(2025 - 10 - 02),
        date!(2026 - 12 - 31),
        102.0,
    )]);
    for bond in [callable, bond(Vec::new())] {
        assert!(
            redeem(&bond, &MarketContext::new(), date!(2025 - 10 - 01))
                .expect("valid date")
                .is_none()
        );
    }
}

/// At a zero reference rate the remaining payments are worth their sum: from
/// 1 October 2025 that is three coupons of 300,000 and par, less 150,000 accrued.
#[test]
fn a_make_whole_call_costs_the_reference_value_of_the_remaining_payments() {
    let mut whole = call(date!(2025 - 07 - 01), date!(2026 - 12 - 31), 100.0);
    whole.make_whole = Some(MakeWholeSpec {
        reference_curve_id: CurveId::from("USD-TSY"),
        spread_bp: 0.0,
    });
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-TSY", ISSUE, 0.0, DayCount::Act365F).expect("curve"))
        .expect("market");
    let redemption = redeem(&bond(vec![whole]), &market, date!(2025 - 10 - 01))
        .expect("redemption")
        .expect("callable");
    assert!(
        (redemption.price - 1.075).abs() < 1e-9,
        "{}",
        redemption.price
    );
}

/// One million of principal and a coupon of 300,000 fall due on Sunday 1 March 2026
/// and are paid on Monday. A call on that Sunday redeems the other 9 million. At a
/// zero reference rate its remaining payments are two coupons of 270,000 and par:
/// 106%. The million paid on Monday is not part of the call price.
#[test]
fn a_make_whole_call_leaves_out_an_instalment_already_due() {
    let sunday = date!(2026 - 03 - 01);
    let maturity = date!(2027 - 03 - 01);
    let mut whole = call(sunday, date!(2026 - 12 - 31), 100.0);
    whole.make_whole = Some(MakeWholeSpec {
        reference_curve_id: CurveId::from("USD-TSY"),
        spread_bp: 0.0,
    });
    let mut amortizing = bond(vec![whole]);
    amortizing.issue_date = date!(2025 - 03 - 01);
    amortizing.maturity = maturity;
    amortizing.cashflow_spec = CashflowSpec::amortizing(
        amortizing.cashflow_spec.clone(),
        AmortizationSpec::StepRemaining {
            schedule: vec![
                (sunday, Money::from((9_000_000_i64, Currency::USD))),
                (maturity, Money::from((0_i64, Currency::USD))),
            ],
        },
    );
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-TSY", ISSUE, 0.0, DayCount::Act365F).expect("curve"))
        .expect("market");
    let redemption = redeem(&amortizing, &market, sunday)
        .expect("redemption")
        .expect("callable");
    assert!(
        (redemption.price - 1.06).abs() < 1e-9,
        "{}",
        redemption.price
    );
}

#[test]
fn a_redemption_outside_the_life_of_the_bond_is_an_error() {
    let callable = bond(vec![call(ISSUE, date!(2026 - 12 - 31), 102.0)]);
    for date in [ISSUE, date!(2027 - 01 - 01)] {
        let error = redeem(&callable, &MarketContext::new(), date)
            .expect_err("outside the life")
            .to_string();
        assert!(error.contains("NOTES"), "{error}");
    }
}
