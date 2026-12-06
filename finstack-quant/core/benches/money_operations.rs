//! Checked benchmarks for Money, Decimal conversion/parsing, rounding, formatting, and Currency operations.
//!
//! Fixture construction and independent checked preflight assertions run inside
//! each selected Criterion case closure before timing. String-returning
//! formatters include output allocation; `display_reused_buf` isolates
//! formatting into a preallocated `String` buffer.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::decimal::{f64_to_decimal, parse_decimal};
use finstack_quant_core::money::{FormatOpts, Money};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::hint::black_box;
use std::str::FromStr;

fn bench_money_construct(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_construct");

    group.bench_function("new_integer", |b| {
        let checked = Money::new(1_000_000.0, Currency::USD).expect("valid integer money");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::from(1_000_000));
        assert_eq!(checked.amount(), 1_000_000.0);
        b.iter(|| {
            let m = Money::new(black_box(1_000_000.0), black_box(Currency::USD))
                .expect("valid integer money");
            black_box(m)
        });
    });

    group.bench_function("new_fractional", |b| {
        let checked = Money::new(1234.56, Currency::USD).expect("valid fractional money");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(123_456, 2));
        assert_eq!(checked.amount(), 1234.56);
        b.iter(|| {
            let m = Money::new(black_box(1234.56), black_box(Currency::USD))
                .expect("valid fractional money");
            black_box(m)
        });
    });

    group.bench_function("from_model_value_normal", |b| {
        let checked =
            Money::from_model_value(1234.56789123, Currency::USD).expect("valid model value");
        assert_eq!(checked.currency(), Currency::USD);
        assert!((checked.amount() - 1234.56789123).abs() <= 1e-12);
        b.iter(|| {
            let m = Money::from_model_value(black_box(1234.56789123), black_box(Currency::USD))
                .expect("valid model value");
            black_box(m)
        });
    });

    group.bench_function("from_model_value_underflow_round", |b| {
        let checked = Money::from_model_value(1e-30, Currency::USD).expect("underflow model value");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::ZERO);
        b.iter(|| {
            let m = Money::from_model_value(black_box(1e-30), black_box(Currency::USD))
                .expect("underflow model value");
            black_box(m)
        });
    });

    group.bench_function("from_decimal_str_fixed", |b| {
        let checked =
            Money::from_decimal_str("1234567.89", Currency::USD).expect("fixed decimal string");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal().scale(), 2);
        assert_eq!(checked.amount_decimal(), Decimal::new(123_456_789, 2));
        b.iter(|| {
            let m = Money::from_decimal_str(black_box("1234567.89"), black_box(Currency::USD))
                .expect("fixed decimal string");
            black_box(m)
        });
    });

    group.bench_function("from_decimal_str_scientific", |b| {
        let checked = Money::from_decimal_str("1.23456789e6", Currency::USD)
            .expect("scientific decimal string");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(123_456_789, 2));
        b.iter(|| {
            let m = Money::from_decimal_str(black_box("1.23456789e6"), black_box(Currency::USD))
                .expect("scientific decimal string");
            black_box(m)
        });
    });

    group.finish();
}

fn bench_decimal_parse(c: &mut Criterion) {
    let mut group = c.benchmark_group("decimal_parse");

    group.bench_function("parse_decimal_2dp", |b| {
        let checked = parse_decimal("123456.78").expect("2dp decimal");
        assert_eq!(checked, Decimal::new(12_345_678, 2));
        assert_eq!(checked.scale(), 2);
        b.iter(|| black_box(parse_decimal(black_box("123456.78")).expect("2dp decimal")));
    });

    group.bench_function("parse_decimal_18dp", |b| {
        let s = "1234.567890123456789012";
        let checked = parse_decimal(s).expect("18dp decimal");
        assert_eq!(checked.scale(), 18);
        assert_eq!(checked.to_string(), s);
        b.iter(|| black_box(parse_decimal(black_box(s)).expect("18dp decimal")));
    });

    group.bench_function("parse_decimal_scientific", |b| {
        let checked = parse_decimal("9.87654321e-5").expect("scientific decimal");
        assert_eq!(checked, Decimal::new(987_654_321, 13));
        b.iter(|| black_box(parse_decimal(black_box("9.87654321e-5")).expect("scientific")));
    });

    group.bench_function("f64_to_decimal_fractional", |b| {
        let checked = f64_to_decimal(0.0525).expect("f64 to decimal");
        assert_eq!(checked, Decimal::new(525, 4));
        b.iter(|| black_box(f64_to_decimal(black_box(0.0525)).expect("f64 to decimal")));
    });

    group.finish();
}

fn bench_money_amount_to_f64(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_amount_to_f64");

    for (name, literal, expected_scale) in [
        ("scale_0", "123456", 0u32),
        ("scale_2", "1234.56", 2u32),
        ("scale_6", "1234.567891", 6u32),
        ("scale_18", "1234.567890123456789012", 18u32),
    ] {
        group.bench_function(name, |b| {
            let money = Money::from_decimal_str(literal, Currency::USD).expect("scale fixture");
            assert_eq!(money.amount_decimal().scale(), expected_scale);
            let expected: f64 = literal.parse().expect("f64 reference");
            let actual = money.amount();
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "{name}: {actual} != {expected}"
            );
            b.iter(|| black_box(black_box(&money).amount()));
        });
    }

    group.finish();
}

fn bench_money_arithmetic(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_arithmetic");

    group.bench_function("checked_add", |b| {
        let lhs = Money::from_decimal_str("1234.56", Currency::USD).expect("lhs");
        let rhs = Money::from_decimal_str("987.65", Currency::USD).expect("rhs");
        let checked = lhs.checked_add(rhs).expect("add");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(222_221, 2));
        b.iter(|| black_box(black_box(lhs).checked_add(black_box(rhs)).expect("add")));
    });

    group.bench_function("checked_sub", |b| {
        let lhs = Money::from_decimal_str("1234.56", Currency::USD).expect("lhs");
        let rhs = Money::from_decimal_str("987.65", Currency::USD).expect("rhs");
        let checked = lhs.checked_sub(rhs).expect("sub");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(24_691, 2));
        b.iter(|| black_box(black_box(lhs).checked_sub(black_box(rhs)).expect("sub")));
    });

    group.bench_function("checked_mul", |b| {
        let lhs = Money::from_decimal_str("1234.56", Currency::USD).expect("lhs");
        let factor = Decimal::new(10_525, 4);
        let checked = lhs.checked_mul(factor).expect("mul");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(12_993_744, 4));
        b.iter(|| black_box(black_box(lhs).checked_mul(black_box(factor)).expect("mul")));
    });

    group.bench_function("checked_mul_f64", |b| {
        let lhs = Money::from_decimal_str("1234.56", Currency::USD).expect("lhs");
        let checked = lhs.checked_mul_f64(1.0525).expect("mul_f64");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(12_993_744, 4));
        b.iter(|| {
            black_box(
                black_box(lhs)
                    .checked_mul_f64(black_box(1.0525))
                    .expect("mul_f64"),
            )
        });
    });

    group.bench_function("checked_div_f64", |b| {
        let lhs = Money::from_decimal_str("1234.56", Currency::USD).expect("lhs");
        let checked = lhs.checked_div_f64(1.0825).expect("div_f64");
        assert_eq!(checked.currency(), Currency::USD);
        assert!((checked.amount() - 1234.56 / 1.0825).abs() <= 1e-12);
        b.iter(|| {
            black_box(
                black_box(lhs)
                    .checked_div_f64(black_box(1.0825))
                    .expect("div_f64"),
            )
        });
    });

    group.bench_function("sum_1000_usd", |b| {
        let mut expected_cents: i64 = 0;
        let items: Vec<Money> = (0..1000_i64)
            .map(|i| {
                let cents = 10_000 + ((i * 7919) % 90_000);
                expected_cents += cents;
                Money::from_decimal(Decimal::new(cents, 2), Currency::USD)
            })
            .collect();
        let checked = items
            .iter()
            .try_fold(Money::zero(Currency::USD), |acc, &m| acc.checked_add(m))
            .expect("sum 1000 USD");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(expected_cents, 2));
        b.iter(|| {
            let total = black_box(items.as_slice())
                .iter()
                .try_fold(Money::zero(Currency::USD), |acc, &m| acc.checked_add(m))
                .expect("sum 1000 USD");
            black_box(total)
        });
    });

    group.finish();
}

fn bench_money_round(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_round");

    for (name, literal, ccy, scale, mode, expected) in [
        (
            "bankers_2dp",
            "1234.565",
            Currency::USD,
            2u32,
            RoundingMode::Bankers,
            Decimal::new(123_456, 2),
        ),
        (
            "midpoint_away_from_zero_2dp",
            "1234.565",
            Currency::USD,
            2u32,
            RoundingMode::MidpointAwayFromZero,
            Decimal::new(123_457, 2),
        ),
        (
            "bankers_0dp",
            "1234.5",
            Currency::JPY,
            0u32,
            RoundingMode::Bankers,
            Decimal::from(1234),
        ),
        (
            "midpoint_away_from_zero_0dp",
            "1234.5",
            Currency::JPY,
            0u32,
            RoundingMode::MidpointAwayFromZero,
            Decimal::from(1235),
        ),
    ] {
        group.bench_function(name, |b| {
            let money = Money::from_decimal_str(literal, ccy).expect("round fixture");
            let checked = money.round(scale, mode).expect("round");
            assert_eq!(checked.currency(), ccy);
            assert_eq!(checked.amount_decimal(), expected);
            b.iter(|| {
                black_box(
                    black_box(money)
                        .round(black_box(scale), black_box(mode))
                        .expect("round"),
                )
            });
        });
    }

    group.finish();
}

fn bench_money_convert(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_convert");

    group.bench_function("convert_at_rate_decimal", |b| {
        let eur = Money::from_decimal_str("1000000.50", Currency::EUR).expect("eur");
        let rate = Decimal::new(10_825, 4);
        let checked = eur
            .convert_at_rate(Currency::USD, rate)
            .expect("convert decimal");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(1_082_500_541_250, 6));
        b.iter(|| {
            black_box(
                black_box(eur)
                    .convert_at_rate(black_box(Currency::USD), black_box(rate))
                    .expect("convert decimal"),
            )
        });
    });

    group.bench_function("convert_at_rate_f64", |b| {
        let eur = Money::from_decimal_str("1000000.50", Currency::EUR).expect("eur");
        let checked = eur
            .convert_at_rate_f64(Currency::USD, 1.0825)
            .expect("convert f64");
        assert_eq!(checked.currency(), Currency::USD);
        assert_eq!(checked.amount_decimal(), Decimal::new(1_082_500_541_250, 6));
        b.iter(|| {
            black_box(
                black_box(eur)
                    .convert_at_rate_f64(black_box(Currency::USD), black_box(1.0825))
                    .expect("convert f64"),
            )
        });
    });

    group.finish();
}

fn bench_money_format(c: &mut Criterion) {
    let mut group = c.benchmark_group("money_format");

    group.bench_function("format_with_default", |b| {
        let money = Money::from_decimal_str("1234567.895", Currency::USD).expect("money");
        let opts = FormatOpts::default();
        let checked = money.format_with(opts);
        assert_eq!(checked, "USD 1234567.90");
        drop(checked);
        b.iter(|| black_box(black_box(&money).format_with(black_box(opts))));
    });

    group.bench_function("format_with_grouped", |b| {
        let money = Money::from_decimal_str("1234567.895", Currency::USD).expect("money");
        let opts = FormatOpts::new(Some(2), Some(true), Some(","), Some(RoundingMode::Bankers))
            .expect("grouped format opts");
        let checked = money.format_with(opts);
        assert_eq!(checked, "USD 1,234,567.90");
        drop(checked);
        b.iter(|| black_box(black_box(&money).format_with(black_box(opts))));
    });

    group.bench_function("display_to_string", |b| {
        let money = Money::from_decimal_str("1234567.895", Currency::USD).expect("money");
        let checked = money.to_string();
        assert_eq!(checked, "USD 1234567.90");
        drop(checked);
        b.iter(|| black_box(black_box(&money).to_string()));
    });

    group.bench_function("display_reused_buf", |b| {
        let money = Money::from_decimal_str("1234567.895", Currency::USD).expect("money");
        let mut buf = String::with_capacity(32);
        write!(&mut buf, "{money}").expect("display format");
        assert_eq!(buf, "USD 1234567.90");
        b.iter(|| {
            buf.clear();
            write!(&mut buf, "{}", black_box(&money)).expect("display format");
            black_box(buf.as_str());
        });
    });

    group.finish();
}

fn bench_currency_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("currency_ops");

    for (name, input, expected) in [
        ("from_str_usd", "USD", Currency::USD),
        ("from_str_eur", "EUR", Currency::EUR),
        ("from_str_jpy_lower", "jpy", Currency::JPY),
    ] {
        group.bench_function(name, |b| {
            let checked = Currency::from_str(input).expect("valid currency");
            assert_eq!(checked, expected);
            b.iter(|| black_box(Currency::from_str(black_box(input)).expect("valid currency")));
        });
    }

    group.bench_function("btreemap_lookup_16", |b| {
        let currencies = [
            Currency::AUD,
            Currency::BRL,
            Currency::CAD,
            Currency::CHF,
            Currency::CNY,
            Currency::DKK,
            Currency::EUR,
            Currency::GBP,
            Currency::HKD,
            Currency::JPY,
            Currency::MXN,
            Currency::NOK,
            Currency::NZD,
            Currency::SEK,
            Currency::SGD,
            Currency::USD,
        ];
        let mut map = BTreeMap::new();
        let mut expected_sum = 0.0;
        for (i, &ccy) in currencies.iter().enumerate() {
            let rate = 1.0 + 0.05 * i as f64;
            map.insert(ccy, rate);
            expected_sum += rate;
        }
        let checked: f64 = currencies
            .iter()
            .map(|ccy| *map.get(ccy).expect("currency present"))
            .sum();
        assert!((checked - expected_sum).abs() <= 1e-12);
        b.iter(|| {
            let sum: f64 = black_box(&currencies)
                .iter()
                .map(|ccy| *black_box(&map).get(black_box(ccy)).expect("present"))
                .sum();
            black_box(sum)
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_money_construct,
    bench_decimal_parse,
    bench_money_amount_to_f64,
    bench_money_arithmetic,
    bench_money_round,
    bench_money_convert,
    bench_money_format,
    bench_currency_ops,
);
criterion_main!(benches);
