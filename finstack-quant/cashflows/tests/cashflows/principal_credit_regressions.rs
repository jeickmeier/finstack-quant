//! Principal history, exact repayment, and periodic fee regression cases.

use finstack_quant_cashflows::CashflowScheduleBuildSpec;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use serde_json::{Value, json};

fn spec(initial: &str) -> Value {
    json!({
        "notional": {"initial": {"amount": initial, "currency": "USD"}, "amort": "none", "opening_date": "2024-01-10"},
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-01-10", "maturity": "2024-12-20"
    })
}

fn build(value: Value) -> finstack_quant_core::Result<CashFlowSchedule> {
    serde_json::from_value::<CashflowScheduleBuildSpec>(value)
        .expect("valid build specification")
        .build(None, None)
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= expected.abs().max(1.0) * 1e-12,
        "actual {actual}, expected {expected}"
    );
}

#[test]
fn custom_principal_preserves_exact_cents_and_rejects_real_overpayment() {
    let mut value = spec("0.3");
    value["notional"]["amort"] = json!({"custom_principal": {"items": [
        ["2024-04-01", {"amount": "0.1", "currency": "USD"}],
        ["2024-07-01", {"amount": "0.2", "currency": "USD"}]
    ]}});
    let schedule = build(value.clone()).expect("exact decimal principal conservation");
    close(
        schedule
            .outstanding_by_date()
            .expect("balances")
            .last()
            .expect("balance")
            .1
            .amount(),
        0.0,
    );
    value["notional"]["amort"]["custom_principal"]["items"][1][1]["amount"] = json!("0.21");
    assert!(
        build(value)
            .expect_err("one cent excess is not rounding noise")
            .to_string()
            .contains("exceeds outstanding principal")
    );
}

#[test]
fn explicit_amortization_uses_funding_on_its_effective_date() {
    for amort in [
        json!({"custom_principal": {"items": [
            ["2024-07-01", {"amount": "150", "currency": "USD"}]
        ]}}),
        json!({"step_remaining": {"schedule": [
            ["2024-04-01", {"amount": "50", "currency": "USD"}],
            ["2024-07-01", {"amount": "120", "currency": "USD"}]
        ]}}),
    ] {
        let mut value = spec("100");
        value["notional"]["amort"] = amort;
        value["principal_events"] = json!([{
            "date": "2024-07-01", "payment_date": "2024-07-01", "kind": "notional",
            "cash": {"amount": "-100", "currency": "USD"}, "delta": {"amount": "100", "currency": "USD"}
        }]);
        let schedule = build(value.clone()).expect("repayment funded by same-date draw");
        schedule.validate().expect("valid resolved principal path");
        value["principal_events"] = json!([]);
        assert!(
            build(value)
                .expect_err("repayment must not exceed live principal")
                .to_string()
                .contains("exceeds outstanding principal")
        );
    }
}

#[test]
fn explicit_amortization_can_repay_capitalized_pik_above_initial_principal() {
    let mut value = spec("100");
    value["issue_date"] = json!("2024-01-01");
    value["notional"]["opening_date"] = json!("2024-01-01");
    value["maturity"] = json!("2024-03-31");
    value["coupon_program"] = json!([{"kind": "fixed", "spec": {
        "coupon_type": "pik", "rate": "0.12", "schedule": {
            "frequency": {"count": 3, "unit": "months"}, "day_count": "act_360",
            "business_day_convention": "unadjusted", "calendar_id": "weekends_only",
            "stub": "short_back", "grid": "natural", "payment_lag_days": 0,
            "adjust_accrual_dates": false
        }
    }}]);
    value["notional"]["amort"] = json!({"custom_principal": {"items": [
        ["2024-03-31", {"amount": "103", "currency": "USD"}]
    ]}});
    let schedule = build(value).expect("90 days of PIK fund the three-unit excess repayment");
    let mut amortization = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization);
    let repayment = amortization.next().expect("one PIK-funded repayment");
    assert_eq!(repayment.get_date(), time::macros::date!(2024 - 03 - 31));
    close(repayment.get_amount().amount(), 103.0);
    assert!(amortization.next().is_none());
    close(
        schedule
            .outstanding_by_date()
            .expect("balances")
            .last()
            .expect("balance")
            .1
            .amount(),
        0.0,
    );
}

#[test]
fn periodic_fee_normalizes_basis_points_before_large_notional_multiplication() {
    let mut value = spec("100000000000000000000");
    value["issue_date"] = json!("2025-01-01");
    value["notional"]["opening_date"] = json!("2025-01-01");
    value["maturity"] = json!("2025-04-01");
    value["fees"] = json!([{"periodic_bp": {
        "base": "drawn", "bp": "10000000000", "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360", "business_day_convention": "unadjusted",
        "calendar_id": "weekends_only", "stub": "short_back", "accrual_basis":"opening"
    }}]);
    let schedule = build(value.clone()).expect("representable fee must not overflow intermediates");
    let fee = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Fee)
        .expect("fee");
    close(fee.get_amount().amount(), 2.5e25);
    value["fees"][0]["periodic_bp"]["bp"] = json!("100000000000000000000");
    assert!(
        build(value)
            .expect_err("unrepresentable final fee must return an error")
            .to_string()
            .contains("exact result exceeds Decimal range")
    );
}

#[test]
fn periodic_fee_preserves_tiny_quotes_on_large_notionals() {
    for (bp, expected_fee, expected_rate) in [
        ("0.000000000000000000000001", 0.25, 1e-28),
        ("0.0000000000000000000000000001", 0.000025, 1e-32),
        ("-0.000000000000000000000001", -0.25, -1e-28),
    ] {
        let mut value = spec("10000000000000000000000000000");
        value["issue_date"] = json!("2025-01-01");
        value["notional"]["opening_date"] = json!("2025-01-01");
        value["maturity"] = json!("2025-04-01");
        value["fees"] = json!([{"periodic_bp": {
            "base": "drawn", "bp": bp, "frequency": {"count": 3, "unit": "months"},
            "day_count": "act_360", "business_day_convention": "unadjusted",
            "calendar_id": "weekends_only", "stub": "short_back", "accrual_basis":"opening"
        }}]);
        let schedule = build(value).expect("representable fee from a tiny quote");
        let fee = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Fee)
            .expect("nonzero fee");
        close(fee.get_amount().amount(), expected_fee);
        // Match the raw decimal annual rate with 1e-12 relative
        // tolerance even for sub-Decimal quotes.
        assert!(
            (fee.get_rate().expect("annual rate metadata") - expected_rate).abs()
                <= expected_rate.abs() * 1e-12
        );
    }
}

// Record CORE-CONVENTIONS-015 #4-#6 balance roll-forward: explicit deltas move
// the declared opening balance once, cash amounts never do, and the balance
// moves on its principal date rather than the payment date.
#[test]
fn record_015_balance_roll_forward_uses_explicit_deltas_only() {
    use finstack_quant_core::cashflow::CashFlowParams;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;
    use time::Month;

    let d = |m: Month, day: u8| Date::from_calendar_date(2025, m, day).unwrap();
    let usd = |units: i64| Money::from((units, Currency::USD));
    let row = |date, cash, kind| CashFlowParams::new(date, None, usd(cash), kind, 0.0, None);
    let schedule = |opening: i64, funding_delta: i64| {
        let flows = vec![
            row(d(Month::January, 2), -98, CFKind::Notional)
                .with_principal(usd(funding_delta), d(Month::January, 2))
                .build()
                .unwrap(),
            row(d(Month::April, 1), 0, CFKind::Pik)
                .with_principal(usd(5), d(Month::April, 1))
                .build()
                .unwrap(),
            // Paid on 3 July, principal reduced on 30 June.
            row(d(Month::July, 3), 20, CFKind::Amortization)
                .with_principal(usd(-20), d(Month::June, 30))
                .build()
                .unwrap(),
            row(d(Month::September, 1), 0, CFKind::DefaultedNotional)
                .with_principal(usd(-60), d(Month::September, 1))
                .build()
                .unwrap(),
            row(d(Month::October, 1), 30, CFKind::Recovery)
                .build()
                .unwrap(),
        ];
        CashFlowSchedule::from_flows(
            flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: d(Month::January, 2),
                balance: usd(opening),
                through_date: d(Month::December, 31),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .unwrap()
        .outstanding_by_date()
        .unwrap()
    };
    let expected = vec![
        (d(Month::January, 2), usd(100)),
        (d(Month::April, 1), usd(105)),
        (d(Month::June, 30), usd(85)),
        (d(Month::September, 1), usd(25)),
    ];
    // Opening 0 with an inception delta, or opening 100 with a zero delta,
    // reach the same path; funding cash -98 never enters it.
    assert_eq!(schedule(0, 100), expected);
    assert_eq!(schedule(100, 0), expected);
}
