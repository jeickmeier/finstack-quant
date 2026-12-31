//! Economic regressions for compiled coupon and principal programs.

use finstack_quant_cashflows::{CashflowScheduleBuildSpec, builder::CashFlowSchedule};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::{
    dates::{DayCount, parse_iso_date},
    market_data::{context::MarketContext, term_structures::ForwardCurve},
};
use serde_json::{Value, json};

fn date(value: &str) -> finstack_quant_core::dates::Date {
    parse_iso_date(value).expect("valid date")
}

fn spec(issue: &str, maturity: &str) -> Value {
    json!({
        "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none", "opening_date": issue},
        "principal_exchange": "initial_and_final",
        "issue_date": issue,
        "maturity": maturity,
        "coupon_program": [{"kind": "fixed", "spec": {
            "coupon_type": "cash", "rate": "0.04",
            "schedule": {
              "frequency": {"count": 3, "unit": "months"},
              "day_count": "act_360",
              "business_day_convention": "unadjusted",
              "calendar_id": "weekends_only",
              "stub": "short_back",
              "payment_lag_days": 0,
              "grid": "natural",
              "adjust_accrual_dates": false
            }
        }}]
    })
}

fn build(value: Value, market: Option<(&MarketContext, &str)>) -> CashFlowSchedule {
    serde_json::from_value::<CashflowScheduleBuildSpec>(value)
        .expect("valid build spec")
        .build(
            market.map(|(market, _)| market),
            market.map(|(_, as_of)| date(as_of)),
        )
        .expect("valid schedule")
}

// Monetary references use an independent Decimal ledger with contractual
// day counts. USD 1e-8 allows cancellation when extracting one-day returns
// and f64 conversion on multi-million principal.
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-8,
        "actual {actual}, expected {expected}"
    );
}

#[test]
fn adjoining_windows_must_share_the_actual_accrual_boundary() {
    let issue = "2024-12-02";
    let cut = "2025-05-31"; // Saturday; Following rolls to June 2.
    let maturity = "2025-12-01";
    let mut value = spec(issue, maturity);
    let mut coupon = value["coupon_program"][0]["spec"].clone();
    coupon["schedule"]["frequency"]["count"] = json!(12);
    coupon["schedule"]["business_day_convention"] = json!("following");
    for (adjust_left, adjust_right, diagnostic) in [
        (
            false,
            true,
            Some(
                "window boundary 2025-05-31: preceding accrual ends 2025-05-31, next accrual starts 2025-06-02",
            ),
        ),
        (
            true,
            false,
            Some(
                "window boundary 2025-05-31: preceding accrual ends 2025-06-02, next accrual starts 2025-05-31",
            ),
        ),
        (true, true, None),
    ] {
        let mut left = coupon.clone();
        left["schedule"]["adjust_accrual_dates"] = json!(adjust_left);
        left["schedule"]["payment_lag_days"] = json!(2);
        let mut right = coupon.clone();
        right["schedule"]["adjust_accrual_dates"] = json!(adjust_right);
        value["coupon_program"] = json!([
            {"kind": "fixed_window", "start": issue, "end": cut, "spec": left},
            {"kind": "fixed_window", "start": cut, "end": maturity, "spec": right}
        ]);
        let result = serde_json::from_value::<CashflowScheduleBuildSpec>(value.clone());
        if let Some(message) = diagnostic {
            let error = result.expect_err("gap or overlap").to_string();
            assert!(error.contains(message), "{error}");
        } else {
            let schedule = result
                .expect("matching adjusted boundary with distinct payment lags")
                .build(None, None)
                .expect("valid schedule");
            let mut coupons = schedule.coupons();
            let first = coupons.next().expect("left coupon");
            let second = coupons.next().expect("right coupon");
            assert_eq!(first.get_date(), date("2025-06-04"));
            assert_eq!(
                first
                    .get_accrual()
                    .as_ref()
                    .expect("coupon accrual")
                    .get_end(),
                date("2025-06-02")
            );
            assert_eq!(
                second
                    .get_accrual()
                    .as_ref()
                    .expect("coupon accrual")
                    .get_start(),
                date("2025-06-02")
            );
            assert!(coupons.next().is_none());
        }
    }
}

#[test]
fn principal_draw_overflow_returns_an_error_at_issue_and_later() {
    for event_date in ["2025-01-01", "2025-04-01"] {
        let mut value = spec("2025-01-01", "2026-01-01");
        value["notional"]["initial"]["amount"] = json!("50000000000000000000000000000");
        value["coupon_program"] = json!([]);
        value["principal_events"] = json!([{
            "date": event_date, "payment_date": event_date, "kind": "notional",
            "cash": {"amount": "-50000000000000000000000000000", "currency": "USD"}, "delta": {"amount": "50000000000000000000000000000", "currency": "USD"}
        }]);
        let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value)
            .expect("individually representable principal inputs")
            .build(None, None)
            .expect_err("sum exceeds the decimal balance range");
        assert!(matches!(
            error,
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::ConversionOverflow)
        ));
    }
}

#[test]
fn modelled_pik_posts_exact_changes_until_full_redemption() {
    let mut value = spec("2025-01-01", "2030-01-01");
    let coupon = &mut value["coupon_program"][0]["spec"];
    coupon["coupon_type"] = json!("pik");
    coupon["rate"] = json!("0.05");
    coupon["schedule"]["day_count"] = json!("act_365f");
    coupon["schedule"]["frequency"]["count"] = json!(6);
    let schedule = build(value, None);
    // Ten ACT/365F half-years, including the 182-day first half of 2028.
    let postings: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|row| row.get_kind() == CFKind::Pik)
        .collect();
    let expected = [
        ("2025-07-01", 24794.520547945205),
        ("2026-01-01", 25830.43723024958),
        ("2026-07-01", 26049.742103815515),
        ("2027-01-01", 27138.102024423275),
        ("2027-07-01", 27368.509197954038),
        ("2028-01-01", 28511.967293590045),
        ("2028-07-01", 28912.900913483827),
        ("2029-01-01", 29959.3886292204),
        ("2029-07-01", 30213.749013323755),
        ("2030-01-01", 31476.08141363521),
    ];
    assert_eq!(postings.len(), expected.len());
    for (flow, (day, delta)) in postings.iter().zip(expected) {
        assert_eq!(flow.get_date(), date(day));
        assert_eq!(flow.get_balance_date(), Some(date(day)));
        close(
            flow.get_principal_delta()
                .expect("capitalized principal")
                .amount(),
            delta,
        );
    }
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|row| row.get_kind() == CFKind::Notional && row.get_amount().amount() > 0.0)
        .expect("bullet redemption");
    close(redemption.get_amount().amount(), 1280255.3983676408);
    close(
        redemption
            .get_principal_delta()
            .expect("redemption delta")
            .amount(),
        -1280255.3983676408,
    );
    let terminal = schedule.outstanding_by_date().unwrap().last().unwrap().1;
    assert!(terminal.amount_decimal().is_zero());
}

#[test]
fn pik_balance_overflow_returns_an_error() {
    let mut value = spec("2025-01-01", "2026-01-01");
    value["notional"]["initial"]["amount"] = json!("70000000000000000000000000000");
    value["coupon_program"][0]["spec"]["coupon_type"] = json!("pik");
    value["coupon_program"][0]["spec"]["rate"] = json!("1.0");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(12);
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value)
        .expect("individually representable principal and coupon")
        .build(None, None)
        .expect_err("PIK capitalization exceeds the decimal balance range");
    assert!(error.to_string().contains("outstanding principal exceeds"));
}

#[test]
fn fixed_coupon_decimal_overflow_returns_an_error() {
    let mut value = spec("2025-01-01", "2026-01-01");
    value["notional"]["initial"]["amount"] = json!("50000000000000000000000000000");
    value["coupon_program"][0]["spec"]["rate"] = json!("2.0");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(12);
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value)
        .expect("representable principal and decimal rate")
        .build(None, None)
        .expect_err("coupon product exceeds the decimal amount range");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(message) if message == "exact result exceeds Decimal range")
    );
}

#[test]
fn ex_coupon_rebates_all_principal_segments_of_the_forfeited_payment() {
    use finstack_quant_cashflows::accrual::AccrualIndex;

    let mut value = spec("2025-01-01", "2025-07-01");
    value["notional"]["initial"]["amount"] = json!("100");
    value["coupon_program"][0]["spec"]["rate"] = json!("0.12");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(6);
    value["principal_events"] = json!([{
        "date": "2025-06-28", "payment_date": "2025-06-28", "kind": "notional",
        "cash": {"amount": "-100", "currency": "USD"}, "delta": {"amount": "100", "currency": "USD"}
    }]);
    let schedule = build(value, None);
    let config = [Some(date("2025-06-24"))];
    let index = AccrualIndex::build(
        &schedule,
        finstack_quant_core::currency::Currency::USD,
        &config,
    )
    .expect("segmented coupon index");
    // Reusing an existing parent for another settlement violates the
    // one-to-one association even when the duplicate cash row is identical.
    let (mut flows, opening, meta) = schedule.clone().into_parts();
    flows.push(schedule.coupons().next().expect("cash coupon").clone());
    let duplicated =
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(flows, opening, meta)
            .and_then(|input| {
                AccrualIndex::build(&input, finstack_quant_core::currency::Currency::USD, &[])
            });
    assert!(duplicated.is_err());
    // Rebate 6 or 2 of 181 days on the USD 6.1333333333 segmented coupon.
    for (as_of, expected) in [
        ("2025-06-25", -0.20331491712707184),
        ("2025-06-29", -0.06777163904235728),
    ] {
        close(
            index
                .get_accrued(date(as_of))
                .expect("valid ex-coupon rebate")
                .amount(),
            expected,
        );
        close(
            finstack_quant_cashflows::accrual::accrued_interest(
                &schedule,
                date(as_of),
                finstack_quant_core::currency::Currency::USD,
                &config,
            )
            .expect("direct segmented rebate")
            .amount(),
            expected,
        );
    }
}

#[test]
fn ex_coupon_future_segment_keeps_the_zero_balance_prefix_in_its_window() {
    let mut value = spec("2025-01-01", "2025-07-01");
    value["notional"]["initial"]["amount"] = json!("0");
    value["coupon_program"][0]["spec"]["rate"] = json!("0.12");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(6);
    value["principal_events"] = json!([{
        "date": "2025-06-28", "payment_date": "2025-06-28", "kind": "notional",
        "cash": {"amount": "-100", "currency": "USD"}, "delta": {"amount": "100", "currency": "USD"}
    }]);
    let schedule = build(value, None);
    let config = [Some(date("2025-06-24"))];
    close(
        finstack_quant_cashflows::accrual::accrued_interest(
            &schedule,
            date("2025-06-25"),
            finstack_quant_core::currency::Currency::USD,
            &config,
        )
        .expect("future coupon was forfeited despite the zero-balance prefix")
        .amount(),
        -0.0033149171270718232,
    );
}

#[test]
fn schedule_act365l_accrual_preserves_the_contractual_leap_denominator() {
    let mut value = spec("2023-03-01", "2024-03-01");
    value["notional"]["initial"]["amount"] = json!("100");
    value["coupon_program"][0]["spec"]["rate"] = json!("0.12");
    value["coupon_program"][0]["spec"]["schedule"]["day_count"] = json!("act_365l");
    value["coupon_program"][0]["spec"]["schedule"]["frequency"]["count"] = json!(12);
    let schedule = build(value, None);
    close(
        finstack_quant_cashflows::accrual::accrued_interest(
            &schedule,
            date("2023-04-01"),
            finstack_quant_core::currency::Currency::USD,
            &[],
        )
        .expect("elapsed accrual before the contractual leap day")
        .amount(),
        1.0163934426229508,
    );
}

#[test]
fn step_up_uses_contractual_start_under_both_adjustment_directions() {
    for (issue, maturity, convention, step, expected_rate, expected_cash) in [
        (
            "2025-01-05",
            "2025-07-05",
            "following",
            "2025-04-06",
            0.04,
            10111.111111111111,
        ),
        (
            "2025-01-06",
            "2025-07-06",
            "preceding",
            "2025-04-06",
            0.08,
            20222.222222222223,
        ),
    ] {
        let mut value = spec(issue, maturity);
        value["coupon_program"][0]["kind"] = json!("step_up");
        let coupon = value["coupon_program"][0]["spec"]
            .as_object_mut()
            .expect("coupon");
        coupon.remove("rate");
        coupon.insert("initial_rate".into(), json!("0.04"));
        coupon.insert("step_schedule".into(), json!([[step, "0.08"]]));
        coupon["schedule"]["business_day_convention"] = json!(convention);
        coupon["schedule"]["adjust_accrual_dates"] = json!(true);
        let schedule = build(value, None);
        let coupon = schedule.coupons().last().expect("last coupon");
        close(coupon.get_rate().expect("coupon rate"), expected_rate);
        close(coupon.get_amount().amount(), expected_cash);
    }
}

#[test]
fn principal_event_on_later_adjusted_end_settles_independently() {
    // Sunday March 30 rolls to Monday March 31. Two business days later
    // the remaining 900,000 settles. The prepayment cash settles separately.
    let mut value = spec("2024-12-31", "2025-03-30");
    let schedule = &mut value["coupon_program"][0]["spec"]["schedule"];
    schedule["business_day_convention"] = json!("following");
    schedule["adjust_accrual_dates"] = json!(true);
    schedule["payment_lag_days"] = json!(2);
    value["principal_events"] = json!([{
        "date": "2025-03-31", "payment_date":"2025-04-04","kind":"pre_payment",
        "cash":{"amount":"102000","currency":"USD"},
        "delta":{"amount":"-100000","currency":"USD"}
    }]);
    let schedule = build(value, None);
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Notional && flow.get_date() == date("2025-04-02"))
        .expect("lagged final redemption");
    assert_eq!(redemption.get_balance_date(), Some(date("2025-03-31")));
    assert_eq!(
        redemption.get_amount().amount_decimal(),
        rust_decimal_macros::dec!(900000)
    );
    let payment = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::PrePayment)
        .unwrap();
    assert_eq!(payment.get_date(), date("2025-04-04"));
    assert_eq!(
        payment.get_amount().amount_decimal(),
        rust_decimal_macros::dec!(102000)
    );
}

#[test]
fn principal_must_cover_adjusted_history_and_every_zero_event() {
    let mut value = spec("2025-02-01", "2025-05-01");
    let schedule = &mut value["coupon_program"][0]["spec"]["schedule"];
    schedule["business_day_convention"] = json!("preceding");
    schedule["adjust_accrual_dates"] = json!(true);
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value.clone()).unwrap_err();
    assert!(error.to_string().contains("opening date"));
    value["notional"]["opening_date"] = json!("2025-01-31");
    value["principal_events"] = json!([{
        "date":"2025-01-30","payment_date":"2025-02-01","kind":"notional",
        "cash":{"amount":"0","currency":"USD"},"delta":{"amount":"0","currency":"USD"}
    }]);
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value).unwrap_err();
    assert!(error.to_string().contains("before opening date"));
}

#[test]
fn principal_events_after_adjusted_terminal_boundary_are_rejected() {
    for (kind, amount) in [("notional", "100000"), ("amortization", "-100000")] {
        let mut value = spec("2024-12-31", "2025-03-30");
        value["coupon_program"][0]["spec"]["schedule"]["business_day_convention"] =
            json!("preceding");
        value["coupon_program"][0]["spec"]["schedule"]["adjust_accrual_dates"] = json!(true);
        value["principal_events"] = json!([{
            "date": "2025-03-30", "payment_date": "2025-03-30", "kind": kind,
            "cash": {"amount": "0", "currency": "USD"}, "delta": {"amount": amount, "currency": "USD"}
        }]);
        let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value.clone())
            .expect_err("event after final economic boundary");
        assert!(
            error
                .to_string()
                .contains("effective terminal accrual date 2025-03-28")
        );
        value["coupon_program"][0]["spec"]["schedule"]["adjust_accrual_dates"] = json!(false);
        let schedule = build(value, None);
        close(
            schedule
                .outstanding_by_date()
                .expect("balances")
                .last()
                .expect("terminal balance")
                .1
                .amount(),
            0.0,
        );
    }
}

#[test]
fn pik_and_same_date_draws_are_included_in_remaining_principal_targets() {
    let mut value = spec("2025-01-15", "2026-01-15");
    value["coupon_program"][0]["spec"]["coupon_type"] = json!("pik");
    value["notional"]["amort"] = json!({"step_remaining": {"schedule": [
        ["2025-04-15", {"amount": "800000", "currency": "USD"}]
    ]}});
    value["principal_events"] = json!([{
        "date": "2025-04-15", "payment_date": "2025-04-15", "kind": "notional",
        "cash": {"amount": "-50000", "currency": "USD"}, "delta": {"amount": "50000", "currency": "USD"}
    }]);
    let schedule = build(value, None);
    let remaining = schedule
        .outstanding_by_date()
        .expect("economic balance replay")
        .into_iter()
        .find(|(day, _)| *day == date("2025-04-15"))
        .expect("target boundary")
        .1;
    close(remaining.amount(), 800_000.0);
    let mut repayments = schedule.get_flows().iter().filter(|flow| {
        flow.get_kind() == CFKind::Amortization && flow.get_date() == date("2025-04-15")
    });
    close(
        repayments
            .next()
            .expect("target installment")
            .get_amount()
            .amount(),
        260_000.0,
    );
    assert!(repayments.next().is_none());
}

#[test]
fn linear_between_full_payoff_includes_final_pik_and_principal_movements() {
    let mut value = spec("2025-01-15", "2026-01-15");
    value["coupon_program"][0]["spec"]["coupon_type"] = json!("pik");
    value["notional"]["amort"] = json!({"linear_between": {
        "start": "2025-01-15", "end": "2025-07-15"
    }});
    value["principal_events"] = json!([{
        "date": "2025-07-15", "payment_date": "2025-07-15", "kind": "notional",
        "cash": {"amount": "-50000", "currency": "USD"}, "delta": {"amount": "50000", "currency": "USD"}
    }]);
    let schedule = build(value, None);
    let remaining = schedule
        .outstanding_by_date()
        .expect("economic balance replay")
        .into_iter()
        .find(|(day, _)| *day == date("2025-07-15"))
        .expect("full payoff boundary")
        .1;
    close(remaining.amount(), 0.0);
    assert!(
        !schedule
            .get_flows()
            .iter()
            .any(|flow| flow.get_kind() == CFKind::Pik && flow.get_date() > date("2025-07-15"))
    );
    assert!(
        !schedule
            .get_flows()
            .iter()
            .any(|flow| flow.get_kind() == CFKind::Notional && flow.get_amount().amount() > 0.0)
    );
    // First half of capitalized principal, then the remaining balance
    // with 91 days' interest and the same-day USD 50,000 draw.
    let amort: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
        .collect();
    let pik: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik)
        .collect();
    let ledger = [
        ("2025-04-15", 505_000.0, 10_000.0),
        ("2025-07-15", 560106.1111111111, 5106.111111111111),
    ];
    assert_eq!(amort.len(), ledger.len());
    assert_eq!(pik.len(), ledger.len());
    for ((payment, posted), (day, cash, delta)) in amort.iter().zip(pik).zip(ledger) {
        assert_eq!(payment.get_date(), date(day));
        assert_eq!(posted.get_date(), date(day));
        close(payment.get_amount().amount(), cash);
        close(
            posted.get_principal_delta().expect("PIK delta").amount(),
            delta,
        );
    }
}

#[test]
fn linear_between_installments_use_the_balance_entering_the_window() {
    for (event_date, kind, delta, expected_installment) in [
        ("2025-03-15", "notional", "1000000", 666666.6666666666),
        ("2025-03-15", "amortization", "-250000", 250_000.0),
        ("2025-04-16", "notional", "1000000", 666666.6666666666),
        ("2025-01-15", "notional", "1000000", 666666.6666666666),
    ] {
        let mut value = spec("2025-01-15", "2026-01-15");
        value["notional"]["amort"] = json!({"linear_between": {
            "start": "2025-04-16", "end": "2026-01-15"
        }});
        value["principal_events"] = json!([{
            "date": event_date, "payment_date": event_date, "kind": kind,
            "cash": {"amount": "0", "currency": "USD"}, "delta": {"amount": delta, "currency": "USD"}
        }]);
        let schedule = build(value, None);
        let installments: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| {
                flow.get_kind() == CFKind::Amortization && flow.get_date() > date("2025-04-16")
            })
            .collect();
        assert_eq!(installments.len(), 3);
        for (installment, day) in
            installments
                .iter()
                .zip(["2025-07-15", "2025-10-15", "2026-01-15"])
        {
            assert_eq!(installment.get_date(), date(day));
            close(installment.get_amount().amount(), expected_installment);
        }
    }
}

#[test]
fn linear_between_uses_effective_boundaries_and_lagged_cash_settlement() {
    let mut value = spec("2025-01-15", "2026-01-15");
    value["notional"]["amort"] = json!({"linear_between": {
        "start": "2025-01-15", "end": "2025-07-15"
    }});
    value["coupon_program"][0]["spec"]["schedule"]["payment_lag_days"] = json!(2);
    let schedule = build(value, None);
    let final_installment = schedule
        .get_flows()
        .iter()
        .rev()
        .find(|flow| flow.get_kind() == CFKind::Amortization)
        .expect("final installment");
    assert_eq!(
        final_installment.get_balance_date(),
        Some(date("2025-07-15"))
    );
    assert_eq!(final_installment.get_date(), date("2025-07-17"));
    let balance = schedule
        .outstanding_by_date()
        .expect("balance replay")
        .into_iter()
        .find(|(day, _)| *day == date("2025-07-15"))
        .expect("economic payoff date")
        .1;
    close(balance.amount(), 0.0);
}

#[test]
fn linear_between_rejects_unaligned_or_out_of_horizon_windows() {
    for (start, end, message) in [
        (
            "2025-01-15",
            "2025-07-16",
            "must be a coupon accrual boundary",
        ),
        ("2024-12-15", "2025-07-15", "outside"),
        (
            "2025-01-15",
            "2026-04-15",
            "effective terminal accrual date",
        ),
    ] {
        let mut value = spec("2025-01-15", "2026-01-15");
        value["notional"]["amort"] = json!({"linear_between": {"start": start, "end": end}});
        let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value)
            .expect_err("invalid economic amortization window");
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn explicit_amortization_after_adjusted_terminal_boundary_is_rejected() {
    for amortization in [
        json!({"custom_principal": {"items": [
            ["2025-03-30", {"amount": "500000", "currency": "USD"}]
        ]}}),
        json!({"step_remaining": {"schedule": [
            ["2025-03-30", {"amount": "500000", "currency": "USD"}]
        ]}}),
    ] {
        let mut value = spec("2024-12-31", "2025-03-30");
        value["notional"]["amort"] = amortization;
        value["coupon_program"][0]["spec"]["schedule"]["business_day_convention"] =
            json!("preceding");
        value["coupon_program"][0]["spec"]["schedule"]["adjust_accrual_dates"] = json!(true);
        let error = serde_json::from_value::<CashflowScheduleBuildSpec>(value.clone())
            .expect_err("amortization after final economic boundary");
        assert!(error.to_string().contains(
            "amortization on 2025-03-30 is after the effective terminal accrual date 2025-03-28"
        ));
        value["coupon_program"][0]["spec"]["schedule"]["adjust_accrual_dates"] = json!(false);
        let schedule = build(value, None);
        assert!(schedule.get_flows().iter().any(|flow| {
            flow.get_kind() == CFKind::Amortization
                && flow.get_balance_date() == Some(date("2025-03-30"))
        }));
    }
}

fn overnight_spec() -> Value {
    let mut value = spec("2025-01-06", "2025-01-08");
    value["coupon_program"][0]["kind"] = json!("floating");
    value["coupon_program"][0]["spec"]
        .as_object_mut()
        .expect("coupon")
        .remove("rate");
    value["coupon_program"][0]["spec"]["rate_spec"] = json!({
        "index_id": "RFR", "forward_curve_id": "RFR", "spread_bp": "0",
        "gearing": "1", "gearing_includes_spread": true, "reset_lag_days": 0,
        "compounding": {"compounded_in_arrears": {"lookback_days": 0}},
        "overnight_index_constraints": "period", "overnight_basis": "act_360"
    });
    value["principal_events"] = json!([{
        "date": "2025-01-07", "payment_date": "2025-01-07", "kind": "amortization",
        "cash": {"amount": "500000", "currency": "USD"}, "delta": {"amount": "-500000", "currency": "USD"}
    }]);
    value
}

fn overnight_market() -> MarketContext {
    let p_day1 = 0.9997222993612885;
    let curve = ForwardCurve::builder("RFR")
        .base_date(date("2025-01-06"))
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (0.002777777777777778, p_day1), (1.0, p_day1)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn assert_parent_cash(schedule: &CashFlowSchedule, payment: &str, expected: &[f64]) {
    let rows: Vec<_> = schedule.coupons().collect();
    assert_eq!(rows.len(), expected.len());
    for (row, amount) in rows.iter().zip(expected) {
        assert_eq!(row.get_date(), date(payment));
        close(row.get_amount().amount(), *amount);
    }
}

#[test]
fn overnight_period_bounds_use_final_rate_and_uniform_accrual_adjustment() {
    let market = overnight_market();
    let unbounded = build(overnight_spec(), Some((&market, "2025-01-06")));
    // Two daily deposits at 10% and 0%. The period accrues at 5% before
    // bounds. A binding bound shifts each day by 200 bp on USD 1m / 0.5m.
    // The two signed contributions settle in one parent cash row.
    let raw = [277.77777777777777];
    let capped = [194.44444444444446];
    let floored = [361.1111111111111];
    assert_parent_cash(&unbounded, "2025-01-08", &raw);
    for (field, bound, expected) in [
        ("index_cap_bp", "600", raw),
        ("index_floor_bp", "400", raw),
        ("index_cap_bp", "300", capped),
        ("index_floor_bp", "700", floored),
        ("all_in_cap_bp", "300", capped),
        ("all_in_floor_bp", "700", floored),
    ] {
        let mut value = overnight_spec();
        value["coupon_program"][0]["spec"]["rate_spec"][field] = json!(bound);
        let schedule = build(value, Some((&market, "2025-01-06")));
        assert_parent_cash(&schedule, "2025-01-08", &expected);
    }
}

#[test]
fn overnight_daily_bounds_are_applied_before_compounding() {
    let market = overnight_market();
    let mut value = overnight_spec();
    let rate = &mut value["coupon_program"][0]["spec"]["rate_spec"];
    rate["overnight_index_constraints"] = json!("daily");
    rate["index_cap_bp"] = json!("600");
    let schedule = build(value, Some((&market, "2025-01-06")));
    assert_parent_cash(&schedule, "2025-01-08", &[166.66666666666666]);
}

#[test]
fn bounded_split_pik_capitalizes_net_coupon_on_one_contractual_boundary() {
    let market = overnight_market();
    // Signed contributions from the same capped period, either wholly
    // capitalized or split into 40% cash and 60% principal.
    for (coupon_type, cash, pik, redemption) in [
        (
            json!("pik"),
            vec![],
            [194.44444444444446],
            500194.44444444444,
        ),
        (
            json!({"split": {"cash_fraction": "0.4"}}),
            vec![77.77777777777777],
            [116.66666666666667],
            500116.6666666667,
        ),
    ] {
        let mut value = overnight_spec();
        value["coupon_program"][0]["spec"]["coupon_type"] = coupon_type;
        value["coupon_program"][0]["spec"]["rate_spec"]["index_cap_bp"] = json!("300");
        let schedule = build(value, Some((&market, "2025-01-06")));
        assert_parent_cash(&schedule, "2025-01-08", &cash);
        let postings: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Pik)
            .collect();
        assert_eq!(postings.len(), pik.len());
        for (posting, delta) in postings.iter().zip(pik) {
            assert_eq!(posting.get_balance_date(), Some(date("2025-01-08")));
            close(
                posting.get_principal_delta().expect("PIK delta").amount(),
                delta,
            );
        }
        let repayment = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Notional && flow.get_amount().amount() > 0.0)
            .expect("redemption");
        close(repayment.get_amount().amount(), redemption);
        close(
            schedule
                .outstanding_by_date()
                .expect("balance replay")
                .last()
                .expect("final balance")
                .1
                .amount(),
            0.0,
        );
    }
}

#[test]
fn overnight_zero_daycount_segment_keeps_its_index_growth() {
    let mut value = overnight_spec();
    value["issue_date"] = json!("2025-01-30");
    value["maturity"] = json!("2025-02-03");
    value["principal_events"][0]["date"] = json!("2025-01-31");
    value["principal_events"][0]["payment_date"] = json!("2025-01-31");
    value["coupon_program"][0]["spec"]["schedule"]["day_count"] = json!("30_360");
    let cont_rate = 0.09998611368259186;
    let curve = ForwardCurve::flat("RFR", date("2025-01-30"), cont_rate, DayCount::Act360)
        .expect("flat curve");
    let schedule = build(
        value,
        Some((
            &MarketContext::new()
                .insert(curve)
                .expect("insert market curve"),
            "2025-01-30",
        )),
    );
    let calculation = &schedule.get_meta().coupon_calculations[0];
    let zero = &calculation.contributions[0];
    assert_eq!(zero.end, date("2025-01-31"));
    assert_eq!(zero.prefix, rust_decimal::Decimal::ZERO);
    assert!(zero.unit_growth > num_rational::BigRational::default());
    // Independent daily-deposit ledger: one day on 1m plus three on 0.5m.
    // The full 30/360 period scales the four observed days by 3/4.
    assert_parent_cash(&schedule, "2025-02-03", &[521.0069765968829]);
}

#[test]
fn weekend_balance_splits_record_one_raw_fixing_and_materialize_without_conflicts() {
    let mut value = overnight_spec();
    value["issue_date"] = json!("2025-01-04");
    value["notional"]["opening_date"] = json!("2025-01-04");
    value["maturity"] = json!("2025-01-07");
    value["principal_events"][0]["date"] = json!("2025-01-05");
    value["principal_events"][0]["payment_date"] = json!("2025-01-05");
    let base = date("2025-01-03");
    let curve = ForwardCurve::from_zero_rates(
        "RFR",
        base,
        &[(0.0, 0.02), (0.1, 0.15), (1.0, 0.15)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("sloped curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let market = market.insert_series(
        finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
            "FIXING:RFR",
            vec![],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    let schedule = build(value.clone(), Some((&market, "2025-01-03")));
    let known: Vec<_> = schedule
        .get_meta()
        .projected_fixings
        .iter()
        .filter(|fixing| fixing.date() == base)
        .collect();
    assert_eq!(known.len(), 1);
    // Friday's three-day deposit follows the 15% continuous slope.
    let expected = 0.15009378907471005;
    close(known[0].value(), expected);
    let realized = finstack_quant_cashflows::fixings::roll_fixings(
        &market,
        &schedule.get_meta().projected_fixings,
        date("2025-01-03"),
        date("2025-01-07"),
    )
    .expect("raw published observations have no conflicting slice-tenor values")
    .insert(
        ForwardCurve::flat("RFR", date("2025-01-07"), 0.3, DayCount::Act360)
            .expect("post-roll curve"),
    )
    .expect("insert market curve");
    let replayed = build(value, Some((&realized, "2025-01-07")));
    // Independent Decimal calculation at 60 digits with a continuous 15%
    // slope. The first Friday-weighted day at USD 1m earns 416.9271918741946.
    // The second day and Monday deposit at USD 0.5m earn 417.01409393690454.
    // CASHFLOWS-007 allocates both contributions to one parent settlement.
    let reference = [833.9412858110993];
    assert_parent_cash(&schedule, "2025-01-07", &reference);
    assert_parent_cash(&replayed, "2025-01-07", &reference);
}

#[test]
fn linear_between_includes_a_draw_on_its_funding_boundary() {
    let mut value = spec("2025-01-15", "2026-01-15");
    value["notional"]["amort"] = json!({"linear_between": {
        "start": "2025-01-15", "end": "2026-01-15"
    }});
    value["principal_events"] = json!([{
        "date": "2025-04-15", "payment_date": "2025-04-15", "kind": "notional",
        "cash": {"amount": "-600000", "currency": "USD"}, "delta": {"amount": "600000", "currency": "USD"}
    }]);
    let schedule = build(value, None);
    let amounts: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization)
        .map(|flow| flow.get_amount().amount())
        .collect();
    assert_eq!(amounts, vec![400_000.0; 4]);
}

#[test]
fn refinancing_on_an_installment_date_preserves_scheduled_amortization() {
    let mut value = spec("2025-01-15", "2025-07-15");
    value["notional"]["initial"]["amount"] = json!("100000000");
    value["notional"]["amort"] = json!({"linear_between": {
        "start": "2025-01-15", "end": "2025-07-15"
    }});
    for kind in ["notional", "revolving_draw"] {
        let draw = json!({
            "date": "2025-04-15", "payment_date": "2025-04-15", "kind": kind,
            "cash": {"amount": "-100000000", "currency": "USD"}, "delta": {"amount": "100000000", "currency": "USD"}
        });
        let repay = json!({
            "date": "2025-04-15", "payment_date": "2025-04-15", "kind": "revolving_repayment",
            "cash": {"amount": "100000000", "currency": "USD"}, "delta": {"amount": "-100000000", "currency": "USD"}
        });
        for events in [json!([repay, draw]), json!([draw, repay])] {
            value["principal_events"] = events;
            let schedule = build(value.clone(), None);
            let amounts: Vec<_> = schedule
                .get_flows()
                .iter()
                .filter(|flow| flow.get_kind() == CFKind::Amortization)
                .map(|flow| flow.get_amount().amount())
                .collect();
            assert_eq!(amounts, vec![50_000_000.0; 2]);
            let final_coupon = schedule.coupons().last().expect("final coupon");
            close(final_coupon.get_amount().amount(), 505555.55555555556);
        }
    }
}

#[test]
fn thirty_360_parent_prefixes_and_one_split_posting() {
    use rust_decimal_macros::dec;

    // CASHFLOWS-005 independent US 30/360 example. Original prefixes are
    // 2/360 and 29/360. Re-anchoring on Jan 31 would count one extra day.
    // Decimal expectations include the shortest binary64 spelling of each prefix.
    let mut input = spec("2025-01-29", "2025-02-28");
    input["notional"]["initial"]["amount"] = json!("100");
    input["principal_events"] = json!([{
        "date":"2025-01-31", "payment_date":"2025-01-31", "kind":"notional",
        "cash":{"amount":"-1","currency":"USD"}, "delta":{"amount":"1","currency":"USD"}
    }]);
    let coupon = &mut input["coupon_program"][0]["spec"];
    coupon["rate"] = json!("0.36");
    coupon["coupon_type"] = json!({"split":{"cash_fraction":"0.5"}});
    coupon["schedule"]["day_count"] = json!("30_360");
    coupon["schedule"]["payment_lag_days"] = json!(1);
    let schedule = build(input, None);
    let parents = &schedule.get_meta().coupon_calculations;
    assert_eq!(parents.len(), 1);
    let parent = &parents[0];
    assert_eq!(parent.contributions.len(), 2);
    assert_eq!(parent.contributions[0].prefix, dec!(0.005555555555555556));
    assert_eq!(parent.contributions[1].prefix, dec!(0.08055555555555556));
    assert_eq!(parent.total.amount_decimal(), dec!(2.92700000000000016144));
    assert!(parent.clone().negate_cash().is_err());
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), 1);
    assert_eq!(
        coupons[0].get_amount().amount_decimal(),
        dec!(1.46350000000000016144)
    );
    assert_eq!(coupons[0].get_date(), date("2025-03-03"));
    assert!(coupons[0].get_accrual().is_none());
    let pik: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik)
        .collect();
    assert_eq!(pik.len(), 1);
    assert!(pik[0].get_amount().amount_decimal().is_zero());
    assert_eq!(
        pik[0]
            .get_principal_delta()
            .expect("posted PIK")
            .amount_decimal(),
        dec!(1.4635)
    );
    assert_eq!(pik[0].get_balance_date(), Some(date("2025-02-28")));
    let mut wire = serde_json::to_value(schedule).expect("parent wire");
    wire["meta"]["coupon_calculations"][0]["contributions"][0]["prefix"] = json!("0.01");
    assert!(serde_json::from_value::<CashFlowSchedule>(wire).is_err());
}

#[test]
fn reversing_a_cash_leg_preserves_the_rate_and_changes_the_settlement_side() {
    use rust_decimal_macros::dec;

    // Act/360 over the 90-day first quarter of 2025 on USD 1m at four percent.
    let schedule = build(spec("2025-01-01", "2025-04-01"), None);
    let parent = &schedule.get_meta().coupon_calculations[0];
    let payer = parent.clone().negate_cash().expect("cash-only pay leg");
    assert_eq!(payer.rate, dec!(0.04));
    assert_eq!(payer.total.amount_decimal(), dec!(-10000));
    assert_eq!(payer.cash.amount_decimal(), dec!(-10000));
    payer.validate().expect("signed parent");
    let receiver = payer.negate_cash().expect("reverse payment side");
    assert_eq!(receiver.total.amount_decimal(), dec!(10000));
    assert_eq!(receiver.cash.amount_decimal(), dec!(10000));
    receiver.validate().expect("receiver parent");
}
