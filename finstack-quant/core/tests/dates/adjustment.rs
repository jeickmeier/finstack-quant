//! Business day adjustment tests
//!
//! Tests for all business day conventions:
//! - Unadjusted
//! - Following
//! - Preceding
//! - ModifiedFollowing
//! - ModifiedPreceding
//! - Nearest
//!
//! Closure spans and unsupported dates use the crate-private Calendar
//! constructor in the calendar unit suite.

use super::common::make_date;
use finstack_quant_core::dates::{BusinessDayConvention, available_calendars};

// Available Calendars

#[test]
fn test_available_calendars() {
    let calendars = available_calendars();

    // Should have some calendars
    assert!(!calendars.is_empty());

    // Should contain some expected calendars
    assert!(calendars.contains(&"ficc_gsd"));
    assert!(calendars.contains(&"gblo"));
    assert!(calendars.contains(&"target2"));
}

// Business Day Convention Display

#[test]
fn business_day_convention_display_strings() {
    let values = [
        (BusinessDayConvention::Unadjusted, "unadjusted"),
        (BusinessDayConvention::Following, "following"),
        (
            BusinessDayConvention::ModifiedFollowing,
            "modified_following",
        ),
        (BusinessDayConvention::Preceding, "preceding"),
        (
            BusinessDayConvention::ModifiedPreceding,
            "modified_preceding",
        ),
        (BusinessDayConvention::Nearest, "nearest"),
    ];

    for (conv, expected) in values {
        assert_eq!(format!("{}", conv), expected);
        // Display is the serde name, so it round-trips through FromStr and
        // matches the JSON wire form.
        assert_eq!(conv.to_string().parse::<BusinessDayConvention>(), Ok(conv));
        assert_eq!(
            serde_json::to_string(&conv).expect("serialize"),
            format!("\"{expected}\"")
        );
    }
}

#[test]
fn business_day_convention_parser_accepts_only_normalized_canonical_names() {
    for convention in [
        BusinessDayConvention::Unadjusted,
        BusinessDayConvention::Following,
        BusinessDayConvention::ModifiedFollowing,
        BusinessDayConvention::Preceding,
        BusinessDayConvention::ModifiedPreceding,
        BusinessDayConvention::Nearest,
    ] {
        let name = format!(" {} ", convention.to_string().to_ascii_uppercase());
        assert_eq!(name.parse::<BusinessDayConvention>(), Ok(convention));
    }
    for alias in [
        "MF",
        "mf",
        "ModFollowing",
        "F",
        "P",
        "MP",
        "NONE",
        "modified-following",
    ] {
        assert!(alias.parse::<BusinessDayConvention>().is_err(), "{alias}");
    }
    let err = "bogus"
        .parse::<BusinessDayConvention>()
        .expect_err("unknown code")
        .to_string();
    assert!(err.contains("bogus") && err.contains("modified_following"));
}

// Joint business days T+0 behavior

#[test]
fn joint_business_days_t0_returns_start_unadjusted() {
    use finstack_quant_core::dates::{DateExt, calendar_by_id_strict};

    // Saturday Jan 4, 2025 is not a business day on either calendar, but
    // n_days = 0 pins the documented behavior: return start unadjusted.
    let saturday = make_date(2025, 1, 4);
    let result = calendar_by_id_strict("nyse+gblo")
        .and_then(|cal| saturday.add_business_days(0, cal))
        .expect("calendars resolve");
    assert_eq!(result, saturday, "T+0 returns start unadjusted");

    // Holiday (Jan 1, 2025, Wednesday) also returned unadjusted at T+0.
    let new_year = make_date(2025, 1, 1);
    let result = calendar_by_id_strict("nyse+gblo")
        .and_then(|cal| new_year.add_business_days(0, cal))
        .expect("calendars resolve");
    assert_eq!(result, new_year);
}
