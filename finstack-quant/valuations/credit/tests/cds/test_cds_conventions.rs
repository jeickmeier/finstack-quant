//! CDS conventions and calendar validation tests.
//!
//! Validates that:
//! 1. CDS convention calendar IDs resolve to valid holiday calendars
//! 2. Settlement delays match ISDA standards (T+3 NA, T+1 EU, T+3 Asia)
//! 3. Day counts match regional conventions
//!
//! # Market Standards References
//!
//! - ISDA 2014 Credit Derivatives Definitions
//! - ISDA "Big Bang" Protocol (June 20, 2009) - European T+1 settlement
//! - ISDA "Small Bang" Protocol (July 27, 2009) - European convention updates

use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{DayCount, calendar_by_id_strict};
use finstack_quant_valuations_core::market::conventions::CdsConvention;
use time::Month;

/// Verify that all CDS convention calendar IDs resolve to valid calendars.
#[test]
fn test_cds_convention_calendars_resolve() {
    // North American convention names the New York bank-holiday calendar
    let na_calendar_id = CdsConvention::IsdaNa
        .get_spec()
        .expect("CDS registry")
        .calendar_id
        .as_str();
    assert_eq!(na_calendar_id, "usny");
    let na_calendar = calendar_by_id_strict(na_calendar_id);
    assert!(
        na_calendar.is_ok(),
        "North American calendar '{}' should resolve to a valid calendar",
        na_calendar_id
    );

    // European convention should resolve to TARGET2 calendar
    let eu_calendar_id = CdsConvention::IsdaEu
        .get_spec()
        .expect("CDS registry")
        .calendar_id
        .as_str();
    let eu_calendar = calendar_by_id_strict(eu_calendar_id);
    assert!(
        eu_calendar.is_ok(),
        "European calendar '{}' should resolve to a valid calendar",
        eu_calendar_id
    );

    // Asian convention should resolve to Tokyo calendar
    let as_calendar_id = CdsConvention::IsdaAs
        .get_spec()
        .expect("CDS registry")
        .calendar_id
        .as_str();
    let as_calendar = calendar_by_id_strict(as_calendar_id);
    assert!(
        as_calendar.is_ok(),
        "Asian calendar '{}' should resolve to a valid calendar",
        as_calendar_id
    );
}

/// Verify settlement delays match ISDA standards.
///
/// - North America: T+3
/// - Europe: T+1 (post-2009 Big Bang protocol)
/// - Asia: T+3
#[test]
fn test_cds_settlement_delays_isda_standard() {
    // North American: T+3
    assert_eq!(
        CdsConvention::IsdaNa
            .get_spec()
            .expect("CDS registry")
            .settlement_days,
        3,
        "North American CDS should have T+3 settlement"
    );

    // European: T+1 (post-2009 Big Bang)
    assert_eq!(
        CdsConvention::IsdaEu
            .get_spec()
            .expect("CDS registry")
            .settlement_days,
        1,
        "European CDS should have T+1 settlement (post-2009 Big Bang protocol)"
    );

    // Asian: T+3
    assert_eq!(
        CdsConvention::IsdaAs
            .get_spec()
            .expect("CDS registry")
            .settlement_days,
        3,
        "Asian CDS should have T+3 settlement"
    );
}

/// Verify day count conventions match ISDA standards.
///
/// - North America/Europe: ACT/360
/// - Asia: ACT/360
#[test]
fn test_cds_day_count_conventions() {
    // North American: ACT/360
    assert_eq!(
        CdsConvention::IsdaNa
            .get_spec()
            .expect("CDS registry")
            .day_count,
        DayCount::Act360,
        "North American CDS should use ACT/360"
    );

    // European: ACT/360
    assert_eq!(
        CdsConvention::IsdaEu
            .get_spec()
            .expect("CDS registry")
            .day_count,
        DayCount::Act360,
        "European CDS should use ACT/360"
    );

    // Asian: ACT/360
    assert_eq!(
        CdsConvention::IsdaAs
            .get_spec()
            .expect("CDS registry")
            .day_count,
        DayCount::Act360,
        "Asian CDS should use ACT/360"
    );
}

/// Verify that the North American CDS calendar (`usny`) is the New York
/// bank-holiday calendar, not the stock-exchange one.
#[test]
fn test_usny_calendar_holidays() {
    let calendar = calendar_by_id_strict("usny").expect("usny calendar should exist");

    // US Independence Day (July 4th)
    let independence_day = Date::from_calendar_date(2025, Month::July, 4).unwrap();
    assert!(
        calendar
            .is_holiday(independence_day)
            .expect("calendar lookup"),
        "July 4th should be a usny holiday"
    );

    // Christmas Day
    let christmas = Date::from_calendar_date(2025, Month::December, 25).unwrap();
    assert!(
        calendar.is_holiday(christmas).expect("calendar lookup"),
        "December 25th should be a usny holiday"
    );

    // Columbus Day: banks close, the exchange trades
    let columbus_day = Date::from_calendar_date(2025, Month::October, 13).unwrap();
    assert!(
        calendar.is_holiday(columbus_day).expect("calendar lookup"),
        "Columbus Day should be a usny holiday"
    );

    // Good Friday: the exchange closes, banks open
    let good_friday = Date::from_calendar_date(2025, Month::April, 18).unwrap();
    assert!(
        !calendar.is_holiday(good_friday).expect("calendar lookup"),
        "Good Friday should not be a usny holiday"
    );

    // Regular business day
    let regular_day = Date::from_calendar_date(2025, Month::March, 10).unwrap();
    assert!(
        !calendar.is_holiday(regular_day).expect("calendar lookup"),
        "March 10, 2025 (Monday) should not be a usny holiday"
    );
}

/// Verify that the TARGET2 calendar correctly identifies ECB holidays.
#[test]
fn test_target2_calendar_holidays() {
    let calendar = calendar_by_id_strict("target2").expect("TARGET2 calendar should exist");

    // New Year's Day
    let new_year = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    assert!(
        calendar.is_holiday(new_year).expect("calendar lookup"),
        "January 1st should be a TARGET2 holiday"
    );

    // Good Friday (April 18, 2025)
    let good_friday = Date::from_calendar_date(2025, Month::April, 18).unwrap();
    assert!(
        calendar.is_holiday(good_friday).expect("calendar lookup"),
        "Good Friday should be a TARGET2 holiday"
    );

    // Easter Monday (April 21, 2025)
    let easter_monday = Date::from_calendar_date(2025, Month::April, 21).unwrap();
    assert!(
        calendar.is_holiday(easter_monday).expect("calendar lookup"),
        "Easter Monday should be a TARGET2 holiday"
    );

    // Regular business day
    let regular_day = Date::from_calendar_date(2025, Month::March, 10).unwrap();
    assert!(
        !calendar.is_holiday(regular_day).expect("calendar lookup"),
        "March 10, 2025 (Monday) should not be a TARGET2 holiday"
    );
}

/// Verify that the Tokyo calendar correctly identifies Japanese market holidays.
#[test]
fn test_tokyo_calendar_holidays() {
    let calendar = calendar_by_id_strict("jpto").expect("Tokyo calendar should exist");

    // New Year's Day
    let new_year = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    assert!(
        calendar.is_holiday(new_year).expect("calendar lookup"),
        "January 1st should be a Tokyo holiday"
    );

    // Coming of Age Day (2nd Monday of January - Jan 13, 2025)
    let coming_of_age = Date::from_calendar_date(2025, Month::January, 13).unwrap();
    assert!(
        calendar.is_holiday(coming_of_age).expect("calendar lookup"),
        "Coming of Age Day should be a Tokyo holiday"
    );

    // Regular business day
    let regular_day = Date::from_calendar_date(2025, Month::March, 10).unwrap();
    assert!(
        !calendar.is_holiday(regular_day).expect("calendar lookup"),
        "March 10, 2025 (Monday) should not be a Tokyo holiday"
    );
}

/// Verify all CDS conventions have consistent settings.
#[test]
fn test_cds_conventions_consistency() {
    use finstack_quant_core::dates::BusinessDayConvention;

    for (convention, expected_business_day_convention) in [
        (CdsConvention::IsdaNa, BusinessDayConvention::Following),
        (
            CdsConvention::IsdaEu,
            BusinessDayConvention::ModifiedFollowing,
        ),
        (
            CdsConvention::IsdaAs,
            BusinessDayConvention::ModifiedFollowing,
        ),
    ] {
        // All conventions should have quarterly payment frequency
        let frequency = convention.get_spec().expect("CDS registry").frequency;
        assert_eq!(
            frequency.months(),
            Some(3),
            "{:?} should have quarterly (3M) payment frequency",
            convention
        );

        // North America rolls Following; the other regional records carry
        // Modified Following. Standard CDS dates are 20ths, so the two rules
        // give the same coupon dates.
        let business_day_convention = convention
            .get_spec()
            .expect("CDS registry")
            .business_day_convention;
        assert_eq!(
            business_day_convention, expected_business_day_convention,
            "{:?} business day convention",
            convention
        );

        // All conventions should use Short Front stub
        let stub = convention.get_spec().expect("CDS registry").stub;
        assert_eq!(
            stub,
            finstack_quant_core::dates::StubKind::ShortFront,
            "{:?} should use Short Front stub convention",
            convention
        );
    }
}

/// Test that detect_from_currency returns expected conventions.
#[test]
fn test_cds_convention_currency_detection() {
    use finstack_quant_core::currency::Currency;

    // North American currencies
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::USD).expect("CDS registry"),
        CdsConvention::IsdaNa
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::CAD).expect("CDS registry"),
        CdsConvention::IsdaNa
    );

    // European currencies
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::EUR).expect("CDS registry"),
        CdsConvention::IsdaEu
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::GBP).expect("CDS registry"),
        CdsConvention::IsdaEu
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::CHF).expect("CDS registry"),
        CdsConvention::IsdaEu
    );

    // Asian currencies
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::JPY).expect("CDS registry"),
        CdsConvention::IsdaAs
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::AUD).expect("CDS registry"),
        CdsConvention::IsdaAs
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::HKD).expect("CDS registry"),
        CdsConvention::IsdaAs
    );
    assert_eq!(
        CdsConvention::detect_from_currency(Currency::SGD).expect("CDS registry"),
        CdsConvention::IsdaAs
    );
}

/// `CreditDefaultSwap::from_convention` builds both legs from the convention's
/// own registry record, whatever the currency of the notional.
#[test]
fn test_from_convention_reads_the_conventions_own_record() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::BusinessDayConvention;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_credit::CdsDateRegime;
    use finstack_quant_valuations_credit::cds::{CdsTradeParams, CreditDefaultSwap};
    use rust_decimal::Decimal;
    use time::macros::date;

    let build = |convention: CdsConvention, currency: Currency| {
        CreditDefaultSwap::from_convention(
            convention,
            Decimal::from(100),
            CdsTradeParams {
                include_valuation_date_cashflows: false,
                id: InstrumentId::new("CDS-FROM-CONVENTION"),
                notional: Money::from((10_000_000_i64, currency)),
                side: PayReceive::Pay,
                start: date!(2025 - 03 - 20),
                end: date!(2030 - 06 - 20),
                recovery_rate: 0.40,
                discount_curve_id: CurveId::new("OIS"),
                credit_curve_id: CurveId::new("HAZARD"),
            },
        )
        .expect("the convention constructor builds a valid CDS")
    };

    // (convention, notional currency, calendar, rule, settlement lag)
    let cases = [
        (
            CdsConvention::IsdaNa,
            Currency::USD,
            "usny",
            BusinessDayConvention::Following,
            3,
        ),
        (
            CdsConvention::IsdaEu,
            Currency::EUR,
            "target2",
            BusinessDayConvention::ModifiedFollowing,
            1,
        ),
        (
            CdsConvention::IsdaAs,
            Currency::JPY,
            "jpto",
            BusinessDayConvention::ModifiedFollowing,
            3,
        ),
        // The Asian family's own record is Tokyo. The registry's AUD record
        // (`auce`) is reached only by the currency-aware lookup, not here.
        (
            CdsConvention::IsdaAs,
            Currency::AUD,
            "jpto",
            BusinessDayConvention::ModifiedFollowing,
            3,
        ),
        (
            CdsConvention::Custom,
            Currency::USD,
            "nyse",
            BusinessDayConvention::ModifiedFollowing,
            3,
        ),
    ];
    for (convention, currency, calendar, rule, lag) in cases {
        let cds = build(convention, currency);
        let spec = convention.get_spec().expect("CDS registry");

        assert_eq!(cds.convention, convention);
        assert_eq!(cds.premium_leg.date_regime, CdsDateRegime::Standard);
        assert_eq!(
            cds.premium_leg.calendar_id.as_ref().map(|id| id.as_str()),
            Some(calendar)
        );
        assert_eq!(cds.premium_leg.business_day_convention, rule);
        assert_eq!(cds.premium_leg.day_count, spec.day_count);
        assert_eq!(cds.premium_leg.frequency, spec.frequency);
        assert_eq!(cds.premium_leg.stub, spec.stub);
        assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(100));
        assert_eq!(cds.protection_leg.settlement_delay, lag);
        assert_eq!(cds.upfront, None);
        assert_eq!(cds.doc_clause, None);
        assert_eq!(cds.protection_effective_date, None);
    }

    // The trade terms are validated: recovery outside [0, 1] is refused.
    let invalid = CreditDefaultSwap::from_convention(
        CdsConvention::IsdaNa,
        Decimal::from(100),
        CdsTradeParams {
            include_valuation_date_cashflows: false,
            id: InstrumentId::new("CDS-BAD-RECOVERY"),
            notional: Money::from((10_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            start: date!(2025 - 03 - 20),
            end: date!(2030 - 06 - 20),
            recovery_rate: 1.5,
            discount_curve_id: CurveId::new("OIS"),
            credit_curve_id: CurveId::new("HAZARD"),
        },
    );
    assert!(invalid.is_err());
}
