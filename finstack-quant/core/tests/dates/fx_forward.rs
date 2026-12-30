//! Rejected inputs of `fx_forward_date`.

use std::str::FromStr;

use super::common::{by_id, make_date};
use finstack_quant_core::Error;
use finstack_quant_core::dates::fx::fx_forward_date;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};

/// Record CORE-CONVENTIONS-011 #9-#10 inputs that must fail on built-in
/// calendars: a preserved day or week tenor, a closed spot that is never
/// pre-rolled, a target past the calendar's coverage and a target past the
/// last representable date.
#[test]
fn fx_forward_date_rejects_record_boundaries() {
    let target2 = by_id("target2");
    let weekends = by_id("weekends_only");
    let tenor = |text: &str| Tenor::from_str(text).expect("tenor parses");
    let following = BusinessDayConvention::Following;

    for (spot, text) in [
        (make_date(2025, 4, 30), "1D"),
        (make_date(2025, 4, 30), "1W"),
    ] {
        let error = fx_forward_date(spot, tenor(text), following, true, target2)
            .expect_err("day and week tenors cannot preserve month end");
        assert!(
            error.to_string().contains("needs a month or year tenor"),
            "{spot} {text}: {error}"
        );
    }

    let error = fx_forward_date(
        make_date(2025, 12, 25),
        tenor("1M"),
        following,
        false,
        target2,
    )
    .expect_err("closed spot");
    assert!(
        error.to_string().contains("is not a business day"),
        "{error}"
    );

    let tokyo = by_id("jpto");
    let error = fx_forward_date(make_date(2150, 12, 1), tenor("1M"), following, false, tokyo)
        .expect_err("target beyond the calendar's 2150 coverage");
    assert!(error.to_string().contains("does not support"), "{error}");

    let error = fx_forward_date(Date::MAX, tenor("1D"), following, false, weekends)
        .expect_err("target past the last representable date");
    assert!(
        matches!(error, Error::Input(_) | Error::Validation(_)),
        "{error:?}"
    );
}
