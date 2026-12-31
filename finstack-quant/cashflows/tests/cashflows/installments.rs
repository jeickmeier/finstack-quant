//! Installments after draws and prepayments, and level payments whose
//! amortization runs past maturity.
//!
//! Level-payment values come from an offline 60-digit worksheet that rolls the
//! balance forward and solves for the payment that repays it. Other values are
//! hand arithmetic on round balances.
use finstack_quant_cashflows::CashflowScheduleBuildSpec;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use time::macros::date;

fn usd(amount: &str) -> Value {
    json!({"amount": amount, "currency": "USD"})
}

fn event(day: &str, delta: &str, cash: &str, kind: &str) -> Value {
    json!({"date": day, "payment_date": day, "delta": usd(delta), "cash":usd(cash), "kind": kind})
}

/// Fixed-rate loan with overridable build-spec and schedule fields.
fn loan(initial: &str, amort: Value, spec: Value, schedule: Value) -> CashFlowSchedule {
    let mut coupon = json!({
        "coupon_type": "cash",
        "rate": "0.08",
        "schedule": {
          "frequency": {"count": 3, "unit": "months"},
          "day_count": "30_360",
          "business_day_convention": "unadjusted",
          "calendar_id": "weekends_only",
          "stub": "short_front",
          "grid": "natural",
          "adjust_accrual_dates": false
        },
    });
    let mut build = json!({
        "notional": {"initial": usd(initial), "amort": amort, "opening_date": "2025-01-15"},
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2028-01-15",
    });
    for (key, value) in schedule.as_object().expect("coupon inputs") {
        if key == "rate" {
            coupon["rate"] = value.clone();
        } else {
            coupon["schedule"][key] = value.clone();
        }
    }
    for (key, value) in spec.as_object().expect("build inputs") {
        build[key] = value.clone();
    }
    build["notional"]["opening_date"] = build["issue_date"].clone();
    build["coupon_program"] = json!([{"kind": "fixed", "spec": coupon}]);
    serde_json::from_value::<CashflowScheduleBuildSpec>(build)
        .expect("valid spec")
        .build(None, None)
        .expect("schedule builds")
}

fn installments(schedule: &CashFlowSchedule) -> Vec<(Date, Decimal)> {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization)
        .map(|flow| (flow.get_date(), flow.get_amount().amount_decimal()))
        .collect()
}

fn assert_installments(schedule: &CashFlowSchedule, expected: &[(Date, Decimal)], label: &str) {
    let actual = installments(schedule);
    assert_eq!(actual.len(), expected.len(), "{label}: {actual:?}");
    for (row, wanted) in actual.iter().zip(expected) {
        assert_eq!(row.0, wanted.0, "{label}");
        assert!(
            (row.1 - wanted.1).abs() < dec!(0.000001),
            "{label}: {row:?}, expected {wanted:?}"
        );
    }
    let closing = schedule.outstanding_by_date().expect("balances replay");
    assert!(
        closing
            .last()
            .expect("balance rows")
            .1
            .amount_decimal()
            .is_zero()
    );
}

/// Interest plus principal on the first payment date.
fn first_payment(schedule: &CashFlowSchedule) -> Decimal {
    let first = schedule.coupons().next().expect("a coupon").get_date();
    let payments = schedule
        .get_settlements(first, true)
        .unwrap()
        .into_iter()
        .take_while(|(day, _)| *day == first)
        .collect::<Vec<_>>();
    finstack_quant_cashflows::aggregation::cash_total(
        &payments,
        finstack_quant_core::currency::Currency::USD,
    )
    .unwrap()
    .amount_decimal()
}

/// The payment repays 10,000,000 over the amortization term, wherever the loan
/// matures. It used to repeat the last period, so a one-day final stub cut a
/// 300-month payment from 64,430 to 53,325.
#[test]
fn a_level_payment_does_not_depend_on_the_maturity_date() {
    let monthly = json!({"count": 1, "unit": "months"});
    let quarterly = json!({"count": 3, "unit": "months"});
    let every_28_days = json!({"count": 28, "unit": "days"});
    for (issue, maturity, periods, expected, schedule) in [
        (
            "2025-01-15",
            "2035-01-15",
            300,
            dec!(64430.140148550),
            json!({"day_count": "30_360", "frequency": monthly}),
        ),
        (
            "2025-01-15",
            "2035-01-16",
            300,
            dec!(64430.140148550),
            json!({"day_count": "30_360", "frequency": monthly, "stub": "short_back"}),
        ),
        (
            "2025-01-15",
            "2035-01-20",
            300,
            dec!(64430.140148550),
            json!({"day_count": "30_360", "frequency": monthly, "stub": "short_back"}),
        ),
        (
            "2025-01-15",
            "2035-02-10",
            300,
            dec!(64430.140148550),
            json!({"day_count": "30_360", "frequency": monthly, "stub": "short_back"}),
        ),
        (
            "2025-01-15",
            "2035-02-10",
            300,
            dec!(64430.140148550),
            json!({"day_count": "30_360", "frequency": monthly, "stub": "long_back"}),
        ),
        // Ten days to 2025-01-15, then 299 regular months.
        (
            "2025-01-05",
            "2035-01-15",
            300,
            dec!(64216.441507925),
            json!({"day_count": "30_360", "frequency": monthly, "stub": "short_front"}),
        ),
        (
            "2025-01-15",
            "2035-02-15",
            300,
            dec!(64954.414877678),
            json!({"day_count": "act_360", "frequency": monthly}),
        ),
        (
            "2025-01-15",
            "2035-03-15",
            300,
            dec!(64954.414877678),
            json!({"day_count": "act_360", "frequency": monthly}),
        ),
        (
            "2025-01-15",
            "2035-04-20",
            300,
            dec!(64954.414877678),
            json!({"day_count": "act_360", "frequency": monthly, "stub": "short_back"}),
        ),
        (
            "2025-11-30",
            "2026-02-28",
            300,
            dec!(64963.072270018),
            json!({"day_count": "act_360", "frequency": monthly, "grid": "end_of_month"}),
        ),
        // The 30th returns after a February maturity.
        (
            "2025-11-30",
            "2026-02-28",
            300,
            dec!(64956.799165976),
            json!({"day_count": "act_360", "stub": "none", "frequency": monthly}),
        ),
        (
            "2025-03-19",
            "2027-03-17",
            40,
            dec!(335577.550859316),
            json!({"day_count": "act_360", "frequency": quarterly, "grid": "quarterly_imm"}),
        ),
        (
            "2025-01-15",
            "2026-02-01",
            130,
            dec!(102775.282641438),
            json!({"day_count": "act_360", "frequency": every_28_days, "stub": "short_back"}),
        ),
    ] {
        let mut schedule = schedule;
        schedule["rate"] = json!("0.06");
        let label = format!("{issue} to {maturity} {schedule}");
        let built = loan(
            "10000000",
            json!({"level_payment": {"amortization_periods": periods}}),
            json!({"issue_date": issue, "maturity": maturity}),
            schedule,
        );
        let payment = first_payment(&built);
        assert!(
            (payment - expected).abs() < dec!(0.000001),
            "{label}: {payment}, expected {expected}"
        );
    }
}

const QUARTERS: [Date; 12] = [
    date!(2025 - 04 - 15),
    date!(2025 - 07 - 15),
    date!(2025 - 10 - 15),
    date!(2026 - 01 - 15),
    date!(2026 - 04 - 15),
    date!(2026 - 07 - 15),
    date!(2026 - 10 - 15),
    date!(2027 - 01 - 15),
    date!(2027 - 04 - 15),
    date!(2027 - 07 - 15),
    date!(2027 - 10 - 15),
    date!(2028 - 01 - 15),
];

/// 1,000,000 at 2% a quarter. Each later installment is the original one times
/// 649,389.61 / 849,389.61, whenever in the third quarter 200,000 is prepaid.
#[test]
fn a_pro_rata_prepayment_scales_level_installments() {
    let scaled = [
        dec!(74559.59662295),
        dec!(76050.78855541),
        dec!(59306.49875346),
        dec!(60492.62872852),
        dec!(61702.48130310),
        dec!(62936.53092916),
        dec!(64195.26154774),
        dec!(65479.16677869),
        dec!(66788.75011427),
        dec!(68124.52511655),
        dec!(69487.01561889),
        dec!(70876.75593126),
    ];
    let expected: Vec<_> = QUARTERS.into_iter().zip(scaled).collect();
    for day in ["2025-07-16", "2025-08-31", "2025-10-15"] {
        for policy in [
            "reamortize_on_reset",
            "fixed_payment_cap_zero",
            "fixed_payment_negative_amort",
        ] {
            let schedule = loan(
                "1000000",
                json!({"level_payment": {"reset_policy": policy}}),
                json!({
                    "principal_events": [event(day, "-200000", "200000", "pre_payment")],
                    "prepayment_application_order": "pro_rata",
                }),
                json!({}),
            );
            assert_installments(&schedule, &expected, &format!("{day} {policy}"));
            let capitalized = schedule
                .get_flows()
                .iter()
                .any(|flow| flow.get_kind() == CFKind::Pik);
            assert!(!capitalized, "{day} {policy}");
        }
    }
}

/// 500,000 drawn on 30 September accrues 15 days in that quarter. The new
/// payment, 149,313.33, covers that interest and not a full quarter of it.
#[test]
fn a_level_payment_covers_the_interest_a_mid_period_draw_accrued() {
    let recast = [
        dec!(74559.59662295),
        dec!(76050.78855541),
        dec!(130658.87113609),
        dec!(124938.71522548),
        dec!(127437.48952999),
        dec!(129986.23932059),
        dec!(132585.96410700),
        dec!(135237.68338914),
        dec!(137942.43705693),
        dec!(140701.28579807),
        dec!(143515.31151403),
        dec!(146385.61774431),
    ];
    let expected: Vec<_> = QUARTERS.into_iter().zip(recast).collect();
    for policy in ["reamortize_on_reset", "fixed_payment_cap_zero"] {
        let schedule = loan(
            "1000000",
            json!({"level_payment": {"reset_policy": policy}}),
            json!({"principal_events": [event("2025-09-30", "500000", "-500000", "notional")]}),
            json!({}),
        );
        assert_installments(&schedule, &expected, policy);
    }
}

/// The loan is repaid in the third quarter and 500,000 is drawn on the fourth
/// date. The last eight dates repay the draw, with no credit left over from the
/// earlier prepayment.
#[test]
fn a_repaid_level_payment_loan_starts_again_on_a_later_draw() {
    let expected: Vec<_> = QUARTERS
        .into_iter()
        .take(2)
        .chain(QUARTERS.into_iter().skip(4))
        .zip([
            dec!(74559.59662295),
            dec!(76050.78855541),
            dec!(58254.89956688),
            dec!(59419.99755822),
            dec!(60608.39750938),
            dec!(61820.56545957),
            dec!(63056.97676876),
            dec!(64318.11630414),
            dec!(65604.47863022),
            dec!(66916.56820282),
        ])
        .collect();
    use finstack_quant_cashflows::builder::{
        AmortizationSpec, PrincipalEventSpec, PrincipalExchange,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    let issue = date!(2025 - 01 - 15);
    let draw = date!(2026 - 01 - 15);
    let principal = Money::from((1_000_000_i64, Currency::USD));
    for order in ["inverse_order", "forward_order", "pro_rata"] {
        let schedule = CashFlowSchedule::builder()
            .principal(principal, issue, issue, date!(2028 - 01 - 15))
            .unwrap()
            .principal_exchange(PrincipalExchange::InitialAndFinal)
            .unwrap()
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: None,
                reset_policy:
                    finstack_quant_cashflows::builder::LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .unwrap()
            .fixed_cf(
                serde_json::from_value(json!({
                    "coupon_type": "cash", "rate": "0.08",
                    "schedule": {
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "30_360", "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only", "stub": "short_front", "grid": "natural",
                        "adjust_accrual_dates": false
                    }
                }))
                .unwrap(),
            )
            .unwrap()
            .add_prepayment_sweep(
                date!(2025 - 08 - 31),
                principal,
                Some(serde_json::from_value(json!(order)).unwrap()),
            )
            .unwrap()
            .add_principal_event(
                PrincipalEventSpec::new(
                    draw,
                    draw,
                    Money::from((500_000_i64, Currency::USD)),
                    Money::from((-500_000_i64, Currency::USD)),
                    CFKind::Notional,
                )
                .unwrap(),
            )
            .unwrap()
            .build(None, None)
            .unwrap();
        assert_installments(&schedule, &expected, order);
    }
}

/// 10,000,000 pays 1,250,000, is repaid in full, and 6,000,000 is drawn with
/// six dates left.
#[test]
fn linear_between_forgets_prepayments_of_a_repaid_balance() {
    let expected: Vec<_> = std::iter::once((QUARTERS[0], dec!(1250000)))
        .chain(QUARTERS[2..8].iter().map(|day| (*day, dec!(1000000))))
        .collect();
    for order in ["inverse_order", "forward_order", "pro_rata"] {
        let schedule = loan(
            "10000000",
            json!({"linear_between": {"start": "2025-01-15", "end": "2027-01-15"}}),
            json!({
                "principal_events": [
                    event("2025-05-31", "-8750000", "8750000", "pre_payment"),
                    event("2025-08-31", "6000000", "-6000000", "notional"),
                ],
                "prepayment_application_order": order,
            }),
            json!({}),
        );
        assert_installments(&schedule, &expected, order);
    }
}

/// CASHFLOWS-004 sections 7 and 9 keep the original base after the draw.
/// On the ten-date grid the draw stays in the linear final sweep. The
/// weighted rule separately distributes each funded tranche over that grid.
#[test]
fn pro_rata_allocations_preserve_each_rules_principal_base() {
    let weights = vec![1.0; 10];
    for (label, amort, prepaid, cash, first, second, later, last) in [
        // 100 on the first date, eight halved installments, then the
        // remaining 50 of the opening stock and the full 500 draw.
        (
            "linear",
            json!({"linear_to": {"final_notional": usd("0")}}),
            "-450",
            "450",
            100,
            50,
            50,
            550,
        ),
        (
            "weighted",
            json!({"weighted_schedule": {"weights": weights, "final_notional": usd("0")}}),
            "-450",
            "450",
            100,
            50,
            100,
            200,
        ),
        // The halved target is 100, leaving 40 and the draw for date ten.
        (
            "balloon",
            json!({"linear_to": {"final_notional": usd("200")}}),
            "-460",
            "460",
            80,
            40,
            40,
            540,
        ),
        // The halved original installment is 25, without a final sweep.
        (
            "original",
            json!({"percent_of_original_per_period": {"fraction": "0.05"}}),
            "-475",
            "475",
            50,
            25,
            25,
            25,
        ),
        // Full pro-rata repayment leaves only the draw for the final sweep.
        (
            "repaid",
            json!({"linear_to": {"final_notional": usd("0")}}),
            "-900",
            "900",
            100,
            0,
            0,
            500,
        ),
    ] {
        let schedule = loan(
            "1000",
            amort,
            json!({
                "maturity": "2027-07-15",
                "principal_events": [
                    event("2025-05-31", prepaid, cash, "pre_payment"),
                    event("2025-08-31", "500", "-500", "notional"),
                ],
                "prepayment_application_order": "pro_rata",
            }),
            json!({}),
        );
        let amounts = [first, second]
            .into_iter()
            .chain(std::iter::repeat_n(later, 7))
            .chain([last]);
        let expected: Vec<_> = QUARTERS
            .into_iter()
            .zip(amounts)
            .filter(|(_, amount)| *amount != 0)
            .map(|(day, amount)| (day, Decimal::from(amount)))
            .collect();
        assert_eq!(installments(&schedule), expected, "{label}");
    }
}

/// `StepRemaining` fixes balances, so the order cannot move an installment.
#[test]
fn step_remaining_gives_the_same_payments_in_every_prepayment_order() {
    for order in ["inverse_order", "forward_order", "pro_rata"] {
        let schedule = loan(
            "1000",
            json!({"step_remaining": {"schedule": [
                ["2025-04-15", usd("800")],
                ["2025-07-15", usd("600")],
                ["2025-10-15", usd("400")],
            ]}}),
            json!({
                "principal_events": [event("2025-05-31", "-300", "300", "pre_payment")],
                "prepayment_application_order": order,
            }),
            json!({}),
        );
        // 800 - 300 is already below 600, and 100 more reaches 400.
        assert_eq!(
            installments(&schedule),
            [(QUARTERS[0], dec!(200)), (QUARTERS[2], dec!(100))],
            "{order}"
        );
    }
}
