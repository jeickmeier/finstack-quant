//! Generated installments, capitalized interest and reported totals stay inside
//! `Decimal`'s 28-29 digits (records CASHFLOWS-004, 014 and 015, amendments of
//! 2026-12-21, and CASHFLOWS-005, amendment of 2026-12-22).
//!
//! Expected values come from an offline exact-rational worksheet: divide or
//! multiply, round half-even to 12 places, and carry the balance forward.
use finstack_quant_cashflows::CashflowScheduleBuildSpec;
use finstack_quant_cashflows::accrual::accrued_interest;
use finstack_quant_cashflows::aggregation::{aggregate_by_period, cash_total};
use finstack_quant_cashflows::builder::{CashFlowSchedule, merge_cashflow_schedules};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use time::macros::date;

struct Loan {
    amount: &'static str,
    amort: Value,
    rate: &'static str,
    months: u32,
    day_count: &'static str,
    maturity: &'static str,
    events: Value,
}

/// 1,000,000 USD at 8% 30/360 from 2025-01-15, repaid evenly over three years.
fn linear_loan() -> Loan {
    Loan {
        amount: "1000000",
        amort: json!({"linear_to": {"final_notional": {"amount": "0", "currency": "USD"}}}),
        rate: "0.08",
        months: 12,
        day_count: "30_360",
        maturity: "2028-01-15",
        events: json!([]),
    }
}

fn build(loan: Loan, coupon_type: Value) -> CashFlowSchedule {
    serde_json::from_value::<CashflowScheduleBuildSpec>(json!({
        "notional": {"initial": {"amount": loan.amount, "currency": "USD"}, "amort": loan.amort, "opening_date": "2025-01-15"},
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": loan.maturity,
        "principal_events": loan.events,
        "coupon_program": [{"kind": "fixed", "spec": {
            "coupon_type": coupon_type,
            "rate": loan.rate,
            "schedule": {
              "frequency": {"count": loan.months, "unit": "months"},
              "day_count": loan.day_count,
              "business_day_convention": "unadjusted",
              "calendar_id": "weekends_only",
              "stub": "short_front",
              "grid": "natural",
              "adjust_accrual_dates": false
            },
        }}],
    }))
    .expect("valid spec")
    .build(None, None)
    .expect("schedule builds")
}

fn cash_loan(loan: Loan) -> CashFlowSchedule {
    build(loan, json!("cash"))
}

fn repayments(schedule: &CashFlowSchedule) -> Vec<Decimal> {
    schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Amortization)
        .map(|cf| cf.get_amount().amount_decimal())
        .collect()
}

fn final_balance(schedule: &CashFlowSchedule) -> Money {
    schedule
        .outstanding_by_date()
        .expect("balances replay")
        .last()
        .expect("balance rows")
        .1
}

#[test]
fn linear_installments_keep_twelve_places_and_the_last_takes_the_remainder() {
    let thirds = cash_loan(linear_loan());
    assert_eq!(
        repayments(&thirds),
        [
            dec!(333333.333333333333),
            dec!(333333.333333333333),
            dec!(333333.333333333334),
        ]
    );

    let twelfths = cash_loan(Loan {
        amount: "10000000",
        months: 1,
        maturity: "2026-01-15",
        ..linear_loan()
    });
    let mut expected = vec![dec!(833333.333333333333); 11];
    expected.push(dec!(833333.333333333337));
    assert_eq!(repayments(&twelfths), expected);
}

#[test]
fn proportional_rules_keep_twelve_places() {
    let remaining = cash_loan(Loan {
        amort: json!({"percent_of_remaining_per_period": {"fraction": "0.142857142857"}}),
        ..linear_loan()
    });
    assert_eq!(
        repayments(&remaining),
        [
            dec!(142857.142857),
            dec!(122448.979591734694),
            dec!(104956.268221504373),
        ]
    );

    let weighted = cash_loan(Loan {
        amort: json!({"weighted_schedule": {
            "start": "2025-01-15",
            "end": "2028-01-15",
            "weights": [1.0, 2.0, 4.0],
            "final_notional": {"amount": "0", "currency": "USD"},
        }}),
        ..linear_loan()
    });
    assert_eq!(
        repayments(&weighted),
        [
            dec!(142857.142857142857),
            dec!(285714.285714285714),
            dec!(571428.571428571429),
        ]
    );
}

#[test]
fn level_payment_principal_keeps_twelve_places() {
    // 10% annual, three payments. The payment itself is a binary64 annuity.
    let level = cash_loan(Loan {
        amort: json!({"level_payment": {}}),
        rate: "0.1",
        ..linear_loan()
    });
    let principal = repayments(&level);
    let worksheet = [
        dec!(302114.803625377644),
        dec!(332326.283987915408),
        dec!(365558.912386706948),
    ];
    assert_eq!(principal.len(), worksheet.len());
    for (actual, expected) in principal.into_iter().zip(worksheet) {
        assert!((actual - expected).abs() < dec!(0.000000001), "{actual}");
        assert!(actual.scale() <= 12, "{actual}");
    }
}

#[test]
fn an_installment_below_the_scale_posts_no_row_and_stays_in_the_balance() {
    let loan = |fraction: &str| {
        cash_loan(Loan {
            amount: "1",
            amort: json!({"percent_of_original_per_period": {"fraction": fraction}}),
            ..linear_loan()
        })
    };
    // Half a unit of the last place goes to even: 0, then 2.
    assert_eq!(repayments(&loan("0.0000000000005")), []);
    assert_eq!(
        repayments(&loan("0.0000000000015")),
        [dec!(0.000000000002); 3]
    );
    let redemption = |schedule: &CashFlowSchedule| {
        schedule
            .get_flows()
            .iter()
            .rfind(|cf| cf.get_kind() == CFKind::Notional)
            .expect("redemption")
            .get_amount()
            .amount_decimal()
    };
    assert_eq!(redemption(&loan("0.0000000000005")), dec!(1));
    assert_eq!(redemption(&loan("0.0000000000015")), dec!(0.999999999994));
}

#[test]
fn a_draw_between_linear_installments_replays_to_zero() {
    let schedule = cash_loan(Loan {
        amount: "10000000",
        months: 1,
        maturity: "2026-01-15",
        events: json!([{
            "date": "2025-05-01",
            "payment_date": "2025-05-01",
            "cash": {"amount": "-422817", "currency": "USD"}, "delta": {"amount": "422817", "currency": "USD"},
            "kind": "notional",
        }]),
        ..linear_loan()
    });
    // Three installments, then the draw. How later installments treat the draw
    // is a separate rule; whatever it is, the loan must repay to exactly zero.
    let principal = repayments(&schedule);
    assert_eq!(principal.len(), 12);
    assert_eq!(principal[..3], [dec!(833333.333333333333); 3]);
    assert!(principal.iter().all(|amount| amount.scale() <= 12));
    let balances = schedule.outstanding_by_date().expect("balances replay");
    let after_draw = balances
        .iter()
        .find(|(day, _)| *day == date!(2025 - 05 - 01))
        .expect("draw date");
    assert_eq!(after_draw.1.amount_decimal(), dec!(7922817.000000000001));
    assert_eq!(final_balance(&schedule), Money::zero(Currency::USD));
}

#[test]
fn linear_loans_replay_separately_to_zero() {
    let quarterly = |amount| {
        cash_loan(Loan {
            amount,
            months: 3,
            ..linear_loan()
        })
    };
    let loans = [quarterly("1000000"), quarterly("2000000")];
    for (loan, final_principal) in loans
        .iter()
        .zip([dec!(83333.333333333337), dec!(166666.666666666663)])
    {
        let principal = repayments(loan);
        assert_eq!(principal.len(), 12);
        assert_eq!(principal.last(), Some(&final_principal));
        assert_eq!(final_balance(loan), Money::zero(Currency::USD));
    }
    assert!(merge_cashflow_schedules(loans).is_err());
}

#[test]
fn accrued_interest_uses_one_parent_amount_after_a_prepayment() {
    // Level-pay loan at 6%, 100,000 prepaid on 2026-02-02. The coupon paid on
    // 2026-04-15 covers two 30/360 balance intervals (17 and 73 days); 16 of 90 days have run.
    let schedule = cash_loan(Loan {
        amort: json!({"level_payment": {}}),
        rate: "0.06",
        months: 3,
        maturity: "2030-01-15",
        events: json!([{
            "date": "2026-02-02",
            "payment_date": "2026-02-02",
            "cash": {"amount": "100000", "currency": "USD"}, "delta": {"amount": "-100000", "currency": "USD"},
            "kind": "pre_payment",
        }]),
        ..linear_loan()
    });
    let accrued = accrued_interest(
        &schedule,
        date!(2026 - 01 - 31),
        finstack_quant_core::currency::Currency::USD,
        &[],
    )
    .expect("accrued interest");
    assert!(
        (accrued.amount() - 1_978.599_365_455_136_4).abs() < 1e-8,
        "{accrued}"
    );
}

#[test]
fn period_totals_round_once_when_the_exact_sum_needs_more_digits() {
    // 9% quarterly, half cash and half PIK: the cash the holder nets over five
    // years, from the closed-form balance 1,000,000 * 1.01125^k.
    let schedule = build(
        Loan {
            amort: json!("none"),
            rate: "0.09",
            months: 3,
            maturity: "2030-01-15",
            ..linear_loan()
        },
        json!({"split": {"cash_fraction": "0.5"}}),
    );
    let flows: Vec<(Date, Money)> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() != CFKind::Pik)
        .map(|cf| (cf.get_date(), cf.get_amount()))
        .collect();
    let total = cash_total(&flows, Currency::USD).expect("total");
    assert!(
        (total.amount_decimal() - dec!(501501.0416876307872681340)).abs() < dec!(0.000000000001),
        "{total}"
    );

    let mut reversed = flows.clone();
    reversed.reverse();
    assert_eq!(
        cash_total(&reversed, Currency::USD).expect("reversed total"),
        total
    );

    let years = build_periods("2025..2030", None).expect("periods");
    let by_year = aggregate_by_period(&flows, &years).expect("yearly totals");
    let yearly = years
        .iter()
        .filter_map(|year| by_year.get_period(year.get_id()).expect("in plan"))
        .map(|totals| totals[&Currency::USD]);
    let recombined = Money::zero(Currency::USD).checked_sum(yearly).expect("sum");
    assert!(
        (recombined.amount_decimal() - total.amount_decimal()).abs() < dec!(0.000000000000001),
        "{recombined} vs {total}"
    );
}

fn half_pik() -> Value {
    json!({"split": {"cash_fraction": "0.5"}})
}

fn draw(day: &str, amount: &str) -> Value {
    json!([{
        "date": day,
        "payment_date": day,
        "cash": {"amount": "0", "currency": "USD"}, "delta": {"amount": amount, "currency": "USD"},
        "kind": "notional",
    }])
}

/// Principal added by each capitalized-interest row.
fn capitalized(schedule: &CashFlowSchedule) -> Vec<Decimal> {
    schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Pik)
        .map(|cf| {
            assert!(cf.get_amount().amount_decimal().is_zero());
            cf.get_principal_delta()
                .expect("capitalized amount")
                .amount_decimal()
        })
        .collect()
}

/// Cash coupons in payment order.
fn cash_coupons(schedule: &CashFlowSchedule) -> Vec<Decimal> {
    schedule
        .coupons()
        .map(|cf| cf.get_amount().amount_decimal())
        .collect()
}

#[test]
fn capitalized_interest_keeps_twelve_places_and_cash_takes_the_remainder() {
    // 1,000,000 USD at 8.25% for five 30/360 quarters.
    let loan = || Loan {
        amort: json!("none"),
        rate: "0.0825",
        months: 3,
        maturity: "2026-04-15",
        ..linear_loan()
    };
    let pik = build(loan(), json!("pik"));
    assert_eq!(
        capitalized(&pik),
        [
            dec!(20625),
            dec!(21050.390625),
            dec!(21484.554931640625),
            dec!(21927.673877105713), // exactly ...712890625
            dec!(22379.932150821018), // exactly ...01822125
        ]
    );
    assert_eq!(cash_coupons(&pik), []);

    let split = build(loan(), half_pik());
    assert_eq!(
        capitalized(&split),
        [
            dec!(10312.5),
            dec!(10418.84765625),
            dec!(10526.292022705078),
            dec!(10634.844409189224),
            dec!(10744.516242158988),
        ]
    );
    assert_eq!(
        cash_coupons(&split),
        [
            dec!(10312.5),
            dec!(10418.84765625),
            dec!(10526.29202270507825),
            dec!(10634.84440918922448375),
            dec!(10744.51624215898822875),
        ]
    );
}

#[test]
fn capitalized_interest_below_the_scale_posts_no_row() {
    // 0.00000000001 USD at 8% for one 30/360 quarter earns 2e-13.
    let loan = || Loan {
        amount: "0.00000000001",
        amort: json!("none"),
        months: 3,
        maturity: "2025-04-15",
        ..linear_loan()
    };
    let redemption = |schedule: &CashFlowSchedule| {
        schedule
            .get_flows()
            .iter()
            .rfind(|cf| cf.get_kind() == CFKind::Notional)
            .expect("redemption")
            .get_amount()
            .amount_decimal()
    };
    let pik = build(loan(), json!("pik"));
    assert_eq!(capitalized(&pik), []);
    assert_eq!(redemption(&pik), dec!(0.00000000001));

    // A split then pays the whole coupon in cash.
    let split = build(loan(), half_pik());
    assert_eq!(capitalized(&split), []);
    assert_eq!(cash_coupons(&split), [dec!(0.0000000000002)]);
    assert_eq!(redemption(&split), dec!(0.00000000001));
}

#[test]
fn a_draw_after_capitalized_interest_replays_to_zero() {
    for (coupon, amort, amount, day, drawn) in [
        (
            half_pik(),
            linear_loan().amort,
            "1000000",
            "2026-02-14",
            "422817",
        ),
        (
            half_pik(),
            json!("none"),
            "1000000",
            "2026-02-14",
            "25000000",
        ),
        (
            json!("pik"),
            linear_loan().amort,
            "1000000",
            "2027-08-15",
            "1000000",
        ),
        (
            json!("pik"),
            json!("none"),
            "1000000",
            "2026-02-14",
            "25000000",
        ),
    ] {
        let schedule = build(
            Loan {
                amount,
                amort,
                rate: "0.0825",
                months: 3,
                day_count: "act_360",
                events: draw(day, drawn),
                ..linear_loan()
            },
            coupon,
        );
        let posted = capitalized(&schedule);
        // Twelve quarters; the draw splits one coupon into two balance intervals.
        assert_eq!(posted.len(), 12);
        assert!(posted.iter().all(|pik| pik.scale() <= 12), "{posted:?}");
        assert_eq!(final_balance(&schedule), Money::zero(Currency::USD));
    }
}

#[test]
fn loans_that_capitalize_interest_replay_separately_to_zero() {
    let quarterly = |amount, rate| {
        build(
            Loan {
                amount,
                amort: json!("none"),
                rate,
                months: 3,
                day_count: "act_360",
                maturity: "2031-01-15",
                ..linear_loan()
            },
            json!("pik"),
        )
    };
    let loans = [quarterly("5000000", "0.06"), quarterly("3000000", "0.0725")];
    // Offline worksheet: principal compounded over 24 ACT/360 quarters.
    for (loan, expected) in loans
        .iter()
        .zip([dec!(7183984.568391808025), dec!(4645262.748502979534)])
    {
        let redeemed = loan
            .get_flows()
            .iter()
            .rfind(|cf| cf.get_kind() == CFKind::Notional)
            .expect("redemption")
            .get_amount()
            .amount_decimal();
        assert!((redeemed - expected).abs() < dec!(0.00000001), "{redeemed}");
    }
    for loan in &loans {
        assert_eq!(capitalized(loan).len(), 24);
        assert_eq!(final_balance(loan), Money::zero(Currency::USD));
    }
    assert!(merge_cashflow_schedules(loans).is_err());
}

#[test]
fn a_supplied_deferral_of_the_whole_rounded_coupon_leaves_no_cash() {
    // One 30/360 quarter at 8.12345601%. The coupons are 20308.64022808640025
    // and 20308.64063425920075, so 12 places round one down and one up.
    for (amount, rounded) in [
        ("1000000.01", dec!(20308.6402280864)),
        ("1000000.03", dec!(20308.640634259201)),
    ] {
        let schedule = cash_loan(Loan {
            amount,
            amort: json!({"sculpted": {"items": [
                ["2025-04-15", {"amount": (-rounded).to_string(), "currency": "USD"}],
            ]}}),
            rate: "0.0812345601",
            months: 3,
            maturity: "2025-04-15",
            ..linear_loan()
        });
        assert_eq!(capitalized(&schedule), [rounded]);
        assert_eq!(cash_coupons(&schedule), [Decimal::ZERO]);
        assert_eq!(final_balance(&schedule), Money::zero(Currency::USD));
    }
}

/// 1,000,000 USD floating at index + 3.75% for twelve ACT/360 quarters, with
/// 25,000,000 drawn inside the ninth.
fn floating_loan(curve: ForwardCurve, compounding: &Value, coupon_type: Value) -> CashFlowSchedule {
    let index = curve.id().to_string();
    let market = MarketContext::new().insert(curve).expect("market");
    let application = (compounding != "simple").then_some("daily");
    serde_json::from_value::<CashflowScheduleBuildSpec>(json!({
        "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none", "opening_date": "2025-01-15"},
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2028-01-15",
        "principal_events": draw("2027-02-20", "25000000"),
        "coupon_program": [{"kind": "floating", "spec": {
            "coupon_type": coupon_type,
            "rate_spec": {
                "index_id": index,
                "forward_curve_id": index,
                "spread_bp": "375",
                "gearing": "1", "gearing_includes_spread": true, "overnight_index_constraints": application,
                "reset_lag_days": 0,
                "compounding": compounding},
            "schedule": {
              "frequency": {"count": 3, "unit": "months"},
              "day_count": "act_360",
              "business_day_convention": "unadjusted",
              "calendar_id": "weekends_only",
              "stub": "short_front",
              "grid": "natural",
              "adjust_accrual_dates": false
            },
        }}],
    }))
    .expect("valid spec")
    .build(Some(&market), Some(date!(2025 - 01 - 15)))
    .expect("schedule builds")
}

#[test]
fn floating_capitalized_interest_keeps_twelve_places() {
    for (index, compounding) in [
        ("USD-SOFR-3M", json!("simple")),
        (
            "USD-SOFR",
            json!({"compounded_in_arrears": {"lookback_days": 0}}),
        ),
    ] {
        let loan = |coupon_type| {
            let curve = ForwardCurve::flat(index, date!(2025 - 01 - 15), 0.045, DayCount::Act360)
                .expect("curve");
            floating_loan(curve, &compounding, coupon_type)
        };
        let split = loan(half_pik());
        for schedule in [&split, &loan(json!("pik"))] {
            let posted = capitalized(schedule);
            // The draw splits the ninth coupon into two balance intervals.
            assert_eq!(posted.len(), 12, "{index}");
            assert!(posted.iter().all(|pik| pik.scale() <= 12), "{posted:?}");
            assert_eq!(final_balance(schedule), Money::zero(Currency::USD));
        }
        // The first coupon has the same balance whatever its settlement.
        assert_eq!(
            split.get_meta().coupon_calculations[0]
                .total
                .amount_decimal(),
            cash_coupons(&loan(json!("cash")))[0],
            "{index}"
        );
    }
}

#[test]
fn a_fixed_payment_capitalizes_its_shortfall_to_twelve_places() {
    // One payment over 120 quarters covers a 3% rate, but not the 11% rate that
    // applies in 2026. 25,000,000 is drawn in 2027.
    let loan = |policy: &str| {
        serde_json::from_value::<CashflowScheduleBuildSpec>(json!({
            "principal_exchange": "initial_and_final",
            "notional": {
                "opening_date": "2025-01-15",
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": {"level_payment": {"amortization_periods": 120, "reset_policy": policy}},
            },
            "issue_date": "2025-01-15",
            "maturity": "2028-01-15",
            "principal_events": draw("2027-02-20", "25000000"),
            "coupon_program": [{"kind": "step_up", "spec": {
                "coupon_type": "cash",
                "initial_rate": "0.03",
                "step_schedule": [["2026-01-15", "0.11"], ["2027-01-15", "0.03"]],
                "schedule": {
                  "frequency": {"count": 3, "unit": "months"},
                  "day_count": "act_360",
                  "business_day_convention": "unadjusted",
                  "calendar_id": "weekends_only",
                  "stub": "short_front",
                  "grid": "natural",
                  "adjust_accrual_dates": false
                },
            }}],
        }))
        .expect("valid spec")
        .build(None, None)
        .expect("schedule builds")
    };
    let deferred = loan("fixed_payment_negative_amort");
    let posted = capitalized(&deferred);
    assert_eq!(posted.len(), 4, "{posted:?}");
    assert!(posted.iter().all(|pik| pik.scale() <= 12), "{posted:?}");
    assert_eq!(final_balance(&deferred), Money::zero(Currency::USD));

    // The first deferring coupon starts from the same balance under either
    // policy, so its cash and capitalized parts sum to the whole coupon.
    let capped = loan("fixed_payment_cap_zero");
    assert_eq!(
        cash_coupons(&deferred)[4] + posted[0],
        cash_coupons(&capped)[4]
    );
}

#[test]
fn an_undrawn_fee_needs_a_nonnegative_commitment() {
    let build = |commitment: &str| {
        serde_json::from_value::<CashflowScheduleBuildSpec>(json!({
            "principal_exchange": "initial_and_final",
            "notional": {
                "opening_date": "2025-01-15",
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
            },
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "fees": [{"periodic_bp": {
                "base": {"undrawn": {"commitment": {"amount": commitment, "currency": "USD"}}},
                "bp": "50",
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "unadjusted",
                "calendar_id": "weekends_only",
                "stub": "none",
                "accrual_basis": "opening",
            }}],
        }))
    };
    let fees = |schedule: CashFlowSchedule| {
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Fee)
            .map(|flow| flow.get_amount().amount_decimal())
            .collect::<Vec<_>>()
    };
    // 50bp for half a year on the undrawn 500,000.
    assert_eq!(
        fees(build("1500000").unwrap().build(None, None).expect("built")),
        [dec!(1250); 2]
    );
    assert_eq!(
        fees(build("0").unwrap().build(None, None).expect("built")),
        [Decimal::ZERO; 2]
    );
    for negative in ["-2000000", "-79228162514264337593543950335"] {
        let error = build(negative)
            .expect_err("negative commitment")
            .to_string();
        assert!(error.contains("commitment must be nonnegative"), "{error}");
    }
}
