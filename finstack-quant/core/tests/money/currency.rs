//! Currency parsing and the rejection of cross-currency arithmetic.

use std::str::FromStr;

use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

#[test]
fn alphabetic_parsing_normalizes_case_without_trimming() {
    assert_eq!(Currency::from_str("usd").ok(), Some(Currency::USD));
    assert_eq!(Currency::from_str("xCg").ok(), Some(Currency::XCG));
    for text in [" USD", "USD ", "US D", "", "ABC", "USDX"] {
        let message = Currency::from_str(text)
            .expect_err("an unknown or padded code is an error")
            .to_string();
        assert!(
            message.contains(text.trim()),
            "{message} must name {text:?}"
        );
    }
}

#[test]
fn money_cross_currency_arithmetic_is_rejected() {
    let usd = Money::from((1_i64, Currency::USD));
    let eur = Money::from((1_i64, Currency::EUR));
    let zero_eur = Money::zero(Currency::EUR);
    for result in [
        usd.checked_add(eur),
        usd.checked_sub(zero_eur),
        usd.checked_sum([Money::from((1_i64, Currency::USD)), zero_eur]),
    ] {
        let error = result.expect_err("cross-currency arithmetic must fail");
        assert!(matches!(error, Error::CurrencyMismatch { .. }), "{error}");
    }
    let error = usd
        .ratio(zero_eur)
        .expect_err("cross-currency ratio must fail");
    assert!(matches!(error, Error::CurrencyMismatch { .. }), "{error}");
}
