//! Report serialization tests for scenarios.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    CarryStage, CarryStatus, OperationSpec, RollFixings, RollForwardReport, RollVolatility,
    ScenarioSpec, TimeRollMode, TimeRollPolicy, apply_scenario,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::{bond::Bond, term_loan::TermLoan};
use time::macros::date;

fn roundtrip_json<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(value).expect("serialization should succeed");
    serde_json::from_str(&json).expect("deserialization should succeed")
}

fn assert_roundtrip_value<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let restored = roundtrip_json(value);
    assert_eq!(
        serde_json::to_value(value).expect("value serialization should succeed"),
        serde_json::to_value(&restored).expect("value reserialization should succeed")
    );
}

fn january_roll(
    market: MarketContext,
    inventory: Option<Vec<Box<dyn Instrument>>>,
    carry: bool,
) -> RollForwardReport {
    let scenario = ScenarioSpec {
        id: "january".into(),
        operations: vec![OperationSpec::time_roll_forward(
            "1M",
            false,
            TimeRollMode::CalendarDays,
            TimeRollPolicy {
                fixings: RollFixings::Preserve,
                volatility: RollVolatility::Preserve,
                carry,
                hazard_rolls: vec![],
            },
        )],
        ..Default::default()
    };
    apply_scenario(
        &scenario,
        market,
        date!(2025 - 01 - 01),
        None,
        inventory,
        None,
        None,
    )
    .expect("January roll")
    .report
    .time_roll
    .expect("roll evidence")
}

#[test]
fn test_roll_forward_report_roundtrip() {
    // Both zeros redeem on Friday 31 January at a directly quoted 127/128
    // discount factor. Opening values are 63,500 and 95,250. At the close
    // the claims are extinguished and 64,000 and 96,000 have settled.
    // The unpriced loan contributes nothing to the USD 500 + 750 subtotal.
    let maturity = date!(2025 - 01 - 31);
    let discount = DiscountCurve::from_dates(
        "USD-STRIP",
        date!(2025 - 01 - 01),
        &[(maturity, 0.9921875), (date!(2026 - 01 - 01), 0.92)],
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
        None,
    )
    .expect("dated strip curve");
    let market = MarketContext::new().insert(discount).expect("market");
    let bond = |id: &str, face: i64| {
        Bond::zero_coupon(
            id,
            Money::from((face, Currency::USD)),
            date!(2024 - 01 - 31),
            maturity,
            Compounding::Continuous,
            "USD-STRIP",
        )
        .expect("zero coupon bond")
    };
    let mut loan = TermLoan::example().expect("fixed rate loan");
    loan.id = "LOAN_B".into();
    // The loan requires USD-OIS, absent from this strip-only market.
    let inventory: Vec<Box<dyn Instrument>> = vec![
        Box::new(bond("BOND_A", 64_000)),
        Box::new(loan),
        Box::new(bond("BOND_C", 96_000)),
    ];
    let roll = january_roll(market, Some(inventory), true);
    assert_eq!(roll.old_date, date!(2025 - 01 - 01));
    assert_eq!(roll.new_date, date!(2025 - 02 - 01));
    assert_eq!(roll.days, 31);
    assert_eq!(roll.coverage.status, CarryStatus::Incomplete);
    assert_eq!(roll.coverage.requested, 3);
    assert_eq!(roll.coverage.successful, 2);
    assert_eq!(roll.coverage.failed, 1);
    let [first, failed, last] = roll.coverage.rows.as_slice() else {
        panic!("expected three inventory slots");
    };
    assert_eq!(
        first.opening,
        Some(Money::from((63_500_i64, Currency::USD)))
    );
    assert_eq!(last.opening, Some(Money::from((95_250_i64, Currency::USD))));
    assert_eq!(
        first.cash[&Currency::USD],
        Money::from((64_000_i64, Currency::USD))
    );
    assert_eq!(
        last.cash[&Currency::USD],
        Money::from((96_000_i64, Currency::USD))
    );
    assert_eq!(first.closing, Some(Money::zero(Currency::USD)));
    assert_eq!(last.closing, Some(Money::zero(Currency::USD)));
    assert_eq!(failed.instrument_id, "LOAN_B");
    assert_eq!(failed.failure, Some(CarryStage::OpeningPrice));
    assert!(failed.carry.is_empty());
    assert_eq!(roll.failed_instruments[0].0, "LOAN_B");
    assert!(
        roll.failed_instruments[0].1.contains("USD-OIS"),
        "{:?}",
        roll.failed_instruments
    );
    assert_eq!(
        roll.instrument_carry,
        vec![
            ("BOND_A".to_string(), Money::from((500_i64, Currency::USD))),
            ("BOND_C".to_string(), Money::from((750_i64, Currency::USD))),
        ]
    );
    assert_eq!(roll.total_carry.len(), 1);
    assert_eq!(
        roll.total_carry[&Currency::USD],
        Money::from((1250_i64, Currency::USD))
    );
    assert_roundtrip_value(&roll);

    // The second key contains the correct value. Last-key-wins decoding
    // would let this report pass all subtotal and coverage checks.
    let encoded = serde_json::to_string(&roll).expect("measured carry");
    for (map, location) in [
        ("cash", "/coverage/rows/0/cash/USD"),
        ("carry", "/coverage/rows/0/carry/USD"),
        ("total_carry", "/total_carry/USD"),
    ] {
        let prefix = format!(r#""{map}":{{"USD":"#);
        let duplicate = encoded.replacen(
            &prefix,
            &format!(r#"{prefix}{{"amount":"1","currency":"USD"}},"USD":"#),
            1,
        );
        let error = serde_json::from_str::<RollForwardReport>(&duplicate)
            .expect_err("repeated native currency key");
        assert!(
            error.to_string().contains("duplicate key 'USD'")
                && error.to_string().contains(location),
            "{map}: {error}"
        );
    }

    let mut wire = serde_json::to_value(&roll).expect("measured carry");
    wire["total_carry"]["USD"]["amount"] = serde_json::json!("500");
    let error = serde_json::from_value::<RollForwardReport>(wire)
        .expect_err("a subtotal cannot silently drop the second successful row");
    assert!(
        error
            .to_string()
            .contains("inconsistent scenario carry evidence")
    );
}

#[test]
fn skipped_roll_rejects_the_original_mixed_carry_wire() {
    let roll = january_roll(MarketContext::new(), None, false);
    assert_eq!(roll.coverage.status, CarryStatus::Skipped);
    let mut wire = serde_json::to_value(&roll).expect("skipped measurement");
    wire["instrument_carry"] = serde_json::json!([["BOND_A", {"amount":"500","currency":"USD"}]]);
    wire["total_carry"] = serde_json::json!({"USD":{"amount":"1250","currency":"USD"}});
    wire["failed_instruments"] = serde_json::json!([["LOAN_B", "missing carry inputs"]]);
    let error = serde_json::from_value::<RollForwardReport>(wire)
        .expect_err("skipped coverage cannot include carry or failed rows");
    assert!(
        error
            .to_string()
            .contains("inconsistent scenario carry evidence")
    );
}

#[test]
fn standalone_roll_rejects_a_false_span() {
    let roll = january_roll(MarketContext::new(), None, false);
    let mut wire = serde_json::to_value(&roll).expect("roll dates");
    wire["days"] = serde_json::json!(30);
    let error = serde_json::from_value::<RollForwardReport>(wire).expect_err("January has 31 days");
    assert!(
        error
            .to_string()
            .contains("inconsistent scenario roll dates")
    );
}

#[test]
fn test_roll_forward_report_rejects_unknown_fields() {
    let mut value = serde_json::to_value(january_roll(MarketContext::new(), None, false))
        .expect("serialization should succeed");
    value
        .as_object_mut()
        .expect("object")
        .insert("unexpected".into(), serde_json::json!(1));
    let err = serde_json::from_value::<RollForwardReport>(value)
        .expect_err("unknown field must be rejected");
    assert!(err.to_string().contains("unexpected"), "{err}");
}
