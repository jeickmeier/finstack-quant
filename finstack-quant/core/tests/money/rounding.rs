//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_core::config::{CurrencyScalePolicy, FinstackConfig, RoundingMode};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::{FormatOpts, Money};

#[test]
fn money_preserves_nonzero_amount_at_maximum_configured_scale() {
    let mut cfg = FinstackConfig::default();
    cfg.rounding.mode = Some(RoundingMode::Bankers);
    cfg.rounding
        .ingest_scale
        .set_scale(Currency::USD, 28)
        .unwrap();
    cfg.rounding
        .output_scale
        .set_scale(Currency::USD, 28)
        .unwrap();
    let exact_amount = rust_decimal::Decimal::new(1, 28);
    let money = Money::from_decimal_with_config(exact_amount, Currency::USD, &cfg)
        .expect("configured ingest");
    assert_eq!(money.amount_decimal(), exact_amount);
    assert_eq!(
        money.format_with(
            FormatOpts::new(
                Some(cfg.output_scale(Currency::USD) as usize),
                Some(true),
                None,
                cfg.rounding.mode,
            )
            .expect("valid format options")
        ),
        "USD 0.0000000000000000000000000001"
    );
    assert!(
        !finstack_quant_core::config::RoundingContext::from(&cfg).is_effectively_zero(
            money.amount(),
            finstack_quant_core::config::ZeroKind::Money(Currency::USD)
        )
    );
}

#[test]
fn money_display_respects_output_scale() {
    let mut cfg = FinstackConfig::default();
    cfg.rounding.mode = Some(RoundingMode::MidpointAwayFromZero);
    // Keep ingest high so display rounding is the observable effect
    cfg.rounding.ingest_scale = CurrencyScalePolicy::default();
    cfg.rounding.output_scale = CurrencyScalePolicy::default();
    let m = Money::new_with_config(1.23456, Currency::USD, &cfg).expect("valid money fixture");
    // default USD decimals is 2 by ISO; override output to 3 for the test
    let mut cfg = FinstackConfig::default();
    cfg.rounding.mode = Some(RoundingMode::MidpointAwayFromZero);
    cfg.rounding.ingest_scale = CurrencyScalePolicy::default();
    cfg.rounding.output_scale =
        CurrencyScalePolicy::new(std::collections::BTreeMap::from([(Currency::USD, 3)]))
            .expect("supported decimal scale");
    let s = m.format_with(
        FormatOpts::new(
            Some(cfg.output_scale(Currency::USD) as usize),
            Some(true),
            None,
            cfg.rounding.mode,
        )
        .expect("valid format options"),
    );
    assert_eq!(s, "USD 1.235");
}

#[test]
fn money_display_matches_format_bankers_rounding() {
    // Regression: `Display` used a raw `{:.prec$}` on the Decimal, which
    // truncates (10.006 -> "10.00") while `format` banker's-rounds ("10.01").
    // Display must agree with `format(currency_decimals, true)` exactly.
    for amount in [10.005, 10.006, 99.9] {
        let usd = Money::new(amount, Currency::USD).expect("valid money fixture");
        assert_eq!(
            format!("{usd}"),
            usd.format_with(FormatOpts::default()),
            "Display and format() must agree for USD {amount}"
        );
    }
    // Concrete rounded values (not truncated).
    assert_eq!(
        format!(
            "{}",
            Money::new(10.006, Currency::USD).expect("valid money fixture")
        ),
        "USD 10.01"
    );
    // Updated f64
    // ingestion now uses shortest round-trip `Decimal::from_f64`, so `10.005`
    // ingests as exactly 10.005 — a true half tie — and banker's rounding
    // takes it to the even digit, 10.00. (Under the old `from_f64_retain`
    // it ingested as 10.0050000000000007..., which rounded up to 10.01.)
    assert_eq!(
        format!(
            "{}",
            Money::new(10.005, Currency::USD).expect("valid money fixture")
        ),
        "USD 10.00"
    );

    // 0-decimal currency: 99.9 JPY must banker's-round up to 100, not truncate to 99.
    let jpy = Money::new(99.9, Currency::JPY).expect("valid money fixture");
    assert_eq!(format!("{jpy}"), "JPY 100");
    assert_eq!(format!("{jpy}"), jpy.format_with(FormatOpts::default()));
}

#[test]
fn money_f64_ingestion_uses_shortest_round_trip() {
    // ): f64 ingestion uses
    // `Decimal::from_f64` (shortest round-trip) instead of
    // `from_f64_retain`, so the classic IEEE artifact disappears:
    // 0.1 + 0.2 == 0.3 exactly in the Decimal store.
    let sum = Money::new(0.1, Currency::USD)
        .expect("valid money fixture")
        .checked_add(Money::new(0.2, Currency::USD).expect("valid money fixture"))
        .unwrap();
    assert_eq!(
        sum,
        Money::new(0.3, Currency::USD).expect("valid money fixture")
    );

    // Wire format carries the shortest decimal, not 28 noise digits.
    let json = serde_json::to_string(&Money::new(0.1, Currency::USD).expect("valid money fixture"))
        .unwrap();
    assert!(
        json.contains("\"0.1\""),
        "Money(0.1) must serialize its amount as \"0.1\", got {json}"
    );
}

#[test]
fn money_integer_tuple_conversion_is_exact_above_2_pow_53() {
    // ): `From<(i64|u64, Currency)>` must
    // route through `Decimal::from` (exact), not `as f64`, which cannot
    // represent 2^53 + 1 and would silently round it to 2^53.
    let v: i64 = (1_i64 << 53) + 1; // 9_007_199_254_740_993
    let m = Money::from((v, Currency::USD));
    let exact = Money::from_decimal(rust_decimal::Decimal::from(v), Currency::USD);
    assert_eq!(m, exact);

    let u: u64 = (1_u64 << 53) + 1;
    let m = Money::from((u, Currency::USD));
    let exact = Money::from_decimal(rust_decimal::Decimal::from(u), Currency::USD);
    assert_eq!(m, exact);
}

#[test]
fn configured_decimal_ingestion_preserves_precision() {
    let amount = "9007199254740993.125".parse().unwrap();
    let mut cfg = FinstackConfig::default();
    cfg.rounding.mode = Some(RoundingMode::Floor);
    cfg.rounding
        .ingest_scale
        .set_scale(Currency::USD, 2)
        .expect("valid decimal scale");
    let money =
        Money::from_decimal_with_config(amount, Currency::USD, &cfg).expect("configured ingest");
    assert_eq!(
        money,
        Money::from_decimal("9007199254740993.12".parse().unwrap(), Currency::USD)
    );
    assert_ne!(money, Money::from_decimal(amount, Currency::USD));
}

#[test]
fn money_protocol_operations_preserve_currency_and_decimal_precision() {
    let negative = Money::from_decimal("-2.355".parse().unwrap(), Currency::USD);
    let positive = Money::from_decimal("2.355".parse().unwrap(), Currency::USD);
    assert_eq!(negative.abs(), positive);
    assert_eq!(
        positive
            .round_to_scale(2, RoundingMode::Bankers)
            .unwrap()
            .amount_decimal()
            .to_string(),
        "2.36"
    );
    assert!(positive.round_to_scale(29, RoundingMode::Bankers).is_err());
    assert_eq!(positive.ratio(negative).unwrap(), -1.0);
    assert!(
        positive
            .ratio(Money::new(0.0, Currency::USD).expect("valid money fixture"))
            .is_err()
    );
    assert!(
        positive
            .ratio(Money::new(1.0, Currency::EUR).expect("valid money fixture"))
            .is_err()
    );
}

fn money(text: &str, currency: Currency) -> Money {
    Money::from_decimal_str(text, currency).expect("valid money")
}

#[test]
fn checked_sum_is_exact_while_the_total_fits() {
    let usd = |text| money(text, Currency::USD);
    let total = usd("0.1")
        .checked_sum([usd("0.2"), usd("-0.0000000000000000000000000003")])
        .expect("representable total");
    assert_eq!(total, usd("0.2999999999999999999999999997"));
    assert_eq!(usd("7").checked_sum([]).expect("no movements"), usd("7"));
}

#[test]
fn checked_sum_rounds_the_total_once_half_even() {
    let usd = |text| money(text, Currency::USD);
    // Exactly 12.0000000000000000000000000008: 30 digits. The greatest scale
    // that holds 12 is 27 places, so it rounds up. Rounding after each addition
    // would drop 4 twice and return 12.
    let parts = [
        usd("6.0000000000000000000000000002"),
        usd("6.0000000000000000000000000002"),
        usd("0.0000000000000000000000000004"),
    ];
    let expected = usd("12.000000000000000000000000001");
    let zero = Money::zero(Currency::USD);
    assert_eq!(zero.checked_sum(parts).expect("total"), expected);
    assert_eq!(
        zero.checked_sum(parts.into_iter().rev()).expect("total"),
        expected
    );
    // The exact form still rejects the same total.
    assert!(zero.checked_sum_exact(parts).is_err());

    // A tie at 27 places goes to the even digit.
    assert_eq!(
        parts[0]
            .checked_sum([usd("6.0000000000000000000000000003")])
            .expect("total"),
        usd("12")
    );
}

#[test]
fn checked_sum_never_drops_a_minor_unit() {
    let big = "10000000000000000000000000000";
    let usd = |text| money(text, Currency::USD);
    // 29 integer digits leave no room for a cent, but yen have no minor unit.
    assert!(usd(big).checked_sum([usd("0.01")]).is_err());
    assert!(usd(big).checked_sum([usd("0.01"), usd("0.02")]).is_err());
    assert_eq!(
        money(big, Currency::JPY)
            .checked_sum([money("0.4", Currency::JPY)])
            .expect("whole yen total"),
        money(big, Currency::JPY)
    );
    // The exact intermediate total may pass the range when the result returns.
    assert_eq!(
        usd(big)
            .checked_sum([usd("0.01"), usd("-10000000000000000000000000000")])
            .expect("offsetting amounts"),
        usd("0.01")
    );
}

#[test]
fn checked_sum_rejects_another_currency() {
    let error = money("1", Currency::USD)
        .checked_sum([money("1", Currency::USD), money("1", Currency::EUR)])
        .expect_err("currency mismatch");
    assert!(matches!(
        error,
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));
}
