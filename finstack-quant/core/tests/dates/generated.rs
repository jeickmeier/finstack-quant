//! Generated calendars wiring tests.
//!
//! These tests validate that build-time generated calendars are exposed through the
//! public `finstack_quant_core::dates` API (without relying on internal bitset helpers).

#[path = "../../build/generate_calendars.rs"]
mod generate_calendars;

use super::common::{by_id, make_date};
use finstack_quant_core::dates::calendar_by_id_strict;

#[test]
fn generated_calendar_constants_exist_and_work() {
    // Jan 1 is a holiday for TARGET2
    let jan1 = make_date(2025, 1, 1);
    assert!(by_id("target2").is_holiday(jan1).expect("calendar lookup"));

    // Weekends are never business days (trait default)
    let sat = make_date(2025, 1, 4);
    assert!(!by_id("usny").is_business_day(sat).expect("calendar lookup"));
}

#[test]
fn sse_published_2024_2025_closures_are_embedded() {
    for date in [
        make_date(2024, 2, 9),
        make_date(2024, 4, 5),
        make_date(2024, 6, 10),
        make_date(2024, 9, 16),
        make_date(2024, 9, 17),
        make_date(2025, 1, 28),
        make_date(2025, 6, 2),
        make_date(2025, 10, 8),
    ] {
        assert!(
            by_id("sse").is_holiday(date).expect("calendar lookup"),
            "missing SSE closure {date}"
        );
        assert!(
            !by_id("sse").is_business_day(date).expect("calendar lookup"),
            "SSE should be closed {date}"
        );
    }
}

#[test]
fn holiday_rules_respect_effective_year() {
    // Juneteenth: NYSE first closed in 2022. Pre-adoption dates must NOT be
    // holidays (regression: previously every year 1970–2150 was marked).
    assert!(
        !by_id("nyse")
            .is_holiday(make_date(1990, 6, 19))
            .expect("calendar lookup"),
        "Juneteenth must not be an NYSE holiday before 2022"
    );
    assert!(
        by_id("nyse")
            .is_holiday(make_date(2023, 6, 19))
            .expect("calendar lookup"),
        "Juneteenth 2023 (Monday) is an NYSE holiday"
    );

    // MLK Day (3rd Monday of January): NYSE observed from 1998.
    // 1990's 3rd Monday is Jan 15; must not be a holiday.
    assert!(
        !by_id("nyse")
            .is_holiday(make_date(1990, 1, 15))
            .expect("calendar lookup"),
        "MLK Day must not be an NYSE holiday before 1998"
    );
    // 2023's 3rd Monday is Jan 16.
    assert!(
        by_id("nyse")
            .is_holiday(make_date(2023, 1, 16))
            .expect("calendar lookup"),
        "MLK Day 2023 is an NYSE holiday"
    );

    // Tight boundary years — the exact off-by-one the gating prevents.
    // Juneteenth: 2021-06-19 was a Saturday (observed Fri 06-18), gated off
    // entirely; 2022-06-19 was a Sunday, observed Mon 06-20 — first NYSE close.
    assert!(
        !by_id("nyse")
            .is_holiday(make_date(2021, 6, 18))
            .expect("calendar lookup"),
        "Juneteenth must be absent in 2021 (year before from_year=2022)"
    );
    assert!(
        by_id("nyse")
            .is_holiday(make_date(2022, 6, 20))
            .expect("calendar lookup"),
        "Juneteenth observed Monday 2022-06-20 is the first NYSE closure"
    );
    // MLK: 1997 3rd Monday = Jan 20 (absent); 1998 3rd Monday = Jan 19 (present).
    assert!(
        !by_id("nyse")
            .is_holiday(make_date(1997, 1, 20))
            .expect("calendar lookup"),
        "MLK Day must be absent in 1997 (year before from_year=1998)"
    );
    assert!(
        by_id("nyse")
            .is_holiday(make_date(1998, 1, 19))
            .expect("calendar lookup"),
        "MLK Day 1998-01-19 is the first NYSE observance"
    );

    // Un-gated holidays remain valid historically.
    assert!(
        by_id("nyse")
            .is_holiday(make_date(1990, 1, 1))
            .expect("calendar lookup"),
        "New Year's Day is always an NYSE holiday"
    );
}

#[test]
fn domestic_market_calendars_apply_venue_dates_and_coverage() {
    for (id, date, open) in [
        ("sifma", make_date(1997, 1, 20), false),
        ("sifma", make_date(1999, 4, 2), true),
        ("sifma", make_date(2012, 10, 29), true),
        ("sifma", make_date(2012, 10, 30), false),
        ("sifma", make_date(2027, 3, 26), false),
        ("sofr", make_date(2018, 4, 2), true),
        ("sofr", make_date(2018, 12, 5), false),
        ("sofr", make_date(2025, 1, 9), true),
        ("usny", make_date(1977, 7, 14), false),
        ("usny", make_date(1978, 5, 29), true),
        ("usny", make_date(1978, 5, 30), false),
        ("tsx", make_date(2001, 9, 11), true),
        ("tsx", make_date(2001, 9, 12), false),
        ("tsx", make_date(2001, 9, 13), true),
        ("cato", make_date(2001, 9, 12), true),
    ] {
        assert_eq!(
            by_id(id).is_business_day(date).expect("covered"),
            open,
            "{id} {date}"
        );
    }
    for (id, date) in [
        ("sifma", make_date(1995, 12, 31)),
        ("sifma", make_date(2028, 1, 1)),
        ("sofr", make_date(2018, 3, 30)),
        ("usny", make_date(1970, 12, 31)),
        ("tsx", make_date(1989, 12, 29)),
        ("nerc", make_date(2010, 12, 31)),
        ("brbd", make_date(2000, 12, 29)),
    ] {
        assert!(by_id(id).is_business_day(date).is_err(), "{id} {date}");
    }
}

#[test]
fn calendar_resolver_resolves_generated_calendars() {
    let target2 = calendar_by_id_strict("target2").expect("TARGET2 should be resolvable");

    let jan1 = make_date(2025, 1, 1);
    assert!(target2.is_holiday(jan1).expect("calendar lookup"));
}

#[test]
fn audit_calendar_session_rolls() {
    use finstack_quant_core::dates::{BusinessDayConvention, adjust};
    for (id, from, expected) in [
        ("nse", make_date(2026, 1, 15), make_date(2026, 1, 16)),
        ("nyse", make_date(2012, 10, 29), make_date(2012, 10, 31)),
        ("sifma", make_date(2021, 12, 31), make_date(2021, 12, 31)),
    ] {
        assert_eq!(
            adjust(from, BusinessDayConvention::Following, by_id(id)).expect("covered date"),
            expected,
            "{id} following {from}"
        );
    }
}

#[test]
fn calendar_generator_requires_unambiguous_sourced_exceptions_and_exact_coverage() {
    use serde_json::json;

    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("market.json");
    let output = fixture.path().join("generated.rs");
    let row = json!({ "date": "2024-01-02", "status": "open", "reason": "Market notice", "source": "Venue notice https://venue.example/notice-2024.pdf" });
    let pinned = json!({
        "name": "Venue notice", "url": "https://venue.example/notice-2024.pdf",
        "edition": "2024 trading calendar", "retrieved": "2026-12-27",
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    });
    let period = json!({ "from": "2024-01-01", "through": "2024-01-31", "basis": "published" });
    let definition = json!({
        "id": "market", "name": "Market", "purpose": "exchange_trading",
        "ignore_weekends": false, "rules": [],
        "supported_periods": [period], "exceptions": [row], "sources": [pinned]
    });
    let generate = |patch: serde_json::Value| {
        let mut market = definition.clone();
        for (key, value) in patch.as_object().unwrap() {
            market[key] = value.clone();
        }
        std::fs::write(&source, market.to_string()).unwrap();
        generate_calendars::generate(fixture.path(), &output)
    };
    generate(json!({})).unwrap();
    generate(json!({"supported_periods": [], "exceptions": []})).unwrap();
    generate(json!({
        "supported_periods": [{ "from": "2024-01-01", "through": "2024-01-31", "basis": "secondary" }],
        "exceptions": [{ "date": "2024-01-02", "status": "open", "reason": "Market notice", "source": "Venue archive" }],
        "sources": []
    }))
    .unwrap();
    for patch in [
        json!({"rules": [{"type": "exact_date", "year": 2024, "month": "january", "day": 2}]}),
        json!({"supported_periods": null}),
        json!({"supported_periods": [{"through": "2024-02-01"}]}),
        json!({"supported_periods": [{"from": "2024-01-31", "through": "2024-01-01"}]}),
        json!({"supported_periods": [period, period]}),
        json!({"supported_periods": []}),
        json!({"supported_periods": [{"from": "2024-01-01", "through": "2024-01-31"}]}),
        json!({"supported_periods": [{"from": "2024-01-01", "through": "2024-01-31", "basis": "estimated"}]}),
        json!({"purpose": null}),
        json!({"purpose": "trading"}),
        json!({"purpose": "date_convention"}),
        json!({"exceptions": [row, row]}),
        json!({"sources": []}),
        json!({"sources": [{"name": "Venue notice", "url": "http://venue.example/notice-2024.pdf", "edition": "2024", "retrieved": "2026-12-27", "sha256": pinned["sha256"]}]}),
        json!({"sources": [{"name": "Venue notice", "url": pinned["url"], "edition": "2024", "retrieved": "27/12/2026", "sha256": pinned["sha256"]}]}),
        json!({"sources": [{"name": "Venue notice", "url": pinned["url"], "edition": "2024", "retrieved": "2026-12-27", "sha256": "ABC"}]}),
    ] {
        assert!(generate(patch.clone()).is_err(), "{patch}");
    }
    for (key, value) in [
        ("date", "2024-02-30"),
        ("date", "+2024-01-02"),
        ("date", "2024-02-01"),
        ("source", " "),
        ("source", "Venue archive"),
        ("reason", ""),
        ("status", "half_day"),
    ] {
        let mut invalid = row.clone();
        invalid[key] = json!(value);
        assert!(
            generate(json!({"exceptions": [invalid]})).is_err(),
            "{key}: {value}"
        );
    }
    let mut opposite = row.clone();
    opposite["status"] = json!("closed");
    assert!(generate(json!({"exceptions": [row, opposite]})).is_err());
}
