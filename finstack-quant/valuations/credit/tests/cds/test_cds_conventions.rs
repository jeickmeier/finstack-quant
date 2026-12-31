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

fn cds_spec(
    currency: finstack_quant_core::currency::Currency,
    convention: CdsConvention,
) -> &'static finstack_quant_valuations_core::market::conventions::CdsConventionSpec {
    use finstack_quant_valuations_core::market::conventions::{
        ConventionRegistry, ids::CdsConventionKey,
    };
    ConventionRegistry::try_global()
        .expect("CDS registry")
        .resolve_cds(&CdsConventionKey {
            currency,
            doc_clause: convention.as_doc_clause(),
        })
        .expect("explicit CDS convention row")
}

/// Verify that all CDS convention calendar IDs resolve to valid calendars.
#[test]
fn test_cds_convention_calendars_resolve() {
    use finstack_quant_core::currency::Currency;
    let na_calendar_id = cds_spec(Currency::USD, CdsConvention::IsdaNa)
        .calendar_id
        .as_str();
    assert_eq!(na_calendar_id, "usny");
    assert!(calendar_by_id_strict(na_calendar_id).is_ok());

    let eu_calendar_id = cds_spec(Currency::EUR, CdsConvention::IsdaEu)
        .calendar_id
        .as_str();
    assert!(calendar_by_id_strict(eu_calendar_id).is_ok());

    let as_calendar_id = cds_spec(Currency::JPY, CdsConvention::IsdaAs)
        .calendar_id
        .as_str();
    assert!(calendar_by_id_strict(as_calendar_id).is_ok());
}

/// The regional records are separate from the clean CDS protection and cash clocks.
#[test]
fn test_cds_registry_settlement_days() {
    use finstack_quant_core::currency::Currency;
    for (currency, family, days) in [
        (Currency::USD, CdsConvention::IsdaNa, 3),
        (Currency::EUR, CdsConvention::IsdaEu, 1),
        (Currency::JPY, CdsConvention::IsdaAs, 3),
    ] {
        assert_eq!(cds_spec(currency, family).settlement_days, days);
    }
}

/// Verify day count conventions match ISDA standards.
///
/// - North America/Europe: ACT/360
/// - Asia: ACT/360
#[test]
fn test_cds_day_count_conventions() {
    use finstack_quant_core::currency::Currency;
    assert_eq!(
        cds_spec(Currency::USD, CdsConvention::IsdaNa).day_count,
        DayCount::Act360,
        "North American CDS should use ACT/360"
    );
    assert_eq!(
        cds_spec(Currency::EUR, CdsConvention::IsdaEu).day_count,
        DayCount::Act360,
        "European CDS should use ACT/360"
    );
    assert_eq!(
        cds_spec(Currency::JPY, CdsConvention::IsdaAs).day_count,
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

    use finstack_quant_core::currency::Currency;
    for (currency, convention, expected_business_day_convention) in [
        (
            Currency::USD,
            CdsConvention::IsdaNa,
            BusinessDayConvention::Following,
        ),
        (
            Currency::EUR,
            CdsConvention::IsdaEu,
            BusinessDayConvention::ModifiedFollowing,
        ),
        (
            Currency::JPY,
            CdsConvention::IsdaAs,
            BusinessDayConvention::ModifiedFollowing,
        ),
    ] {
        let spec = cds_spec(currency, convention);
        assert_eq!(
            spec.frequency.months(),
            Some(3),
            "{:?} should have quarterly (3M) payment frequency",
            convention
        );
        assert_eq!(
            spec.business_day_convention, expected_business_day_convention,
            "{:?} business day convention",
            convention
        );
        assert_eq!(
            spec.stub,
            finstack_quant_core::dates::StubKind::ShortFront,
            "{:?} should use Short Front stub convention",
            convention
        );
    }
}

/// Each supported currency must have its explicit regional row registered with no fallback.
#[test]
fn test_cds_convention_currency_rows_are_explicit() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_valuations_core::market::conventions::{
        ConventionRegistry, ids::CdsConventionKey,
    };

    let registry = ConventionRegistry::try_global().expect("CDS registry");
    for (currency, family) in [
        (Currency::USD, CdsConvention::IsdaNa),
        (Currency::CAD, CdsConvention::IsdaNa),
        (Currency::EUR, CdsConvention::IsdaEu),
        (Currency::GBP, CdsConvention::IsdaEu),
        (Currency::CHF, CdsConvention::IsdaEu),
        (Currency::JPY, CdsConvention::IsdaAs),
        (Currency::AUD, CdsConvention::IsdaAs),
        (Currency::HKD, CdsConvention::IsdaAs),
        (Currency::SGD, CdsConvention::IsdaAs),
    ] {
        let spec = registry
            .resolve_cds(&CdsConventionKey {
                currency,
                doc_clause: family.as_doc_clause(),
            })
            .expect("explicit CDS row");
        assert_eq!(spec.family, family);
    }
}

/// Standard CDS use the trade currency within the selected regional family.
#[test]
fn test_from_convention_resolves_currency_and_pays_protection_at_default() {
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

    // (convention, notional currency, calendar, rule)
    let cases = [
        (
            CdsConvention::IsdaNa,
            Currency::USD,
            "usny",
            BusinessDayConvention::Following,
        ),
        (
            CdsConvention::IsdaEu,
            Currency::EUR,
            "target2",
            BusinessDayConvention::ModifiedFollowing,
        ),
        (
            CdsConvention::IsdaAs,
            Currency::JPY,
            "jpto",
            BusinessDayConvention::ModifiedFollowing,
        ),
        (
            CdsConvention::IsdaAs,
            Currency::AUD,
            "auce",
            BusinessDayConvention::ModifiedFollowing,
        ),
        (
            CdsConvention::Custom,
            Currency::USD,
            "nyse",
            BusinessDayConvention::ModifiedFollowing,
        ),
    ];
    for (convention, currency, calendar, rule) in cases {
        let cds = build(convention, currency);
        use finstack_quant_valuations_core::market::conventions::{
            ConventionRegistry, ids::CdsConventionKey,
        };
        let spec = ConventionRegistry::try_global()
            .expect("CDS registry")
            .resolve_cds(&CdsConventionKey {
                currency,
                doc_clause: convention.as_doc_clause(),
            })
            .expect("CDS conventions");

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
        assert_eq!(cds.protection_leg.settlement_delay, 0);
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
