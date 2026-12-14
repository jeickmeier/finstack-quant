//! Bond future construction, validation, delivery, and instrument contracts.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, ListedFutureTerms, Position};
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{
    BondFuture, BondFutureSpecs, DeliverableBond,
};
use time::Month;

#[test]
fn test_deliverable_bond_construction() {
    let db = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };
    assert_eq!(db.conversion_factor, 0.8234);
    assert_eq!(db.bond_id.as_str(), "US912828XG33");
}

#[test]
fn test_bond_future_specs_default() {
    let specs = BondFutureSpecs::default();
    assert_eq!(specs.standard_coupon, 0.06);
    assert_eq!(specs.standard_maturity_years, 10.0);
}

#[test]
fn test_ust_10y_specs() {
    let specs = BondFutureSpecs::ust_10y();
    assert_eq!(specs.standard_coupon, 0.06);
    assert_eq!(specs.standard_maturity_years, 10.0);
    assert_eq!(specs.repo_day_count, DayCount::Act360);
}

#[test]
fn test_bond_future_construction() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid bond future");

    assert_eq!(future.id.as_str(), "TYH5");
    assert_eq!(future.terms.entry_price, 125.50);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_position_long() {
    let pos = Position::Long;
    assert_eq!(pos, Position::Long);
    assert_eq!(format!("{}", pos), "long");
}

#[test]
fn test_position_short() {
    let pos = Position::Short;
    assert_eq!(pos, Position::Short);
    assert_eq!(format!("{}", pos), "short");
}

#[test]
fn test_validation_date_ordering_expiry_after_delivery() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    // last_trading_date > settlement_date (invalid)
    let mut terms = ListedFutureTerms::new(
        10.0,
        1_000.0,
        Currency::USD,
        125.50,
        Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
        Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
        Position::Long,
    )
    .expect("terms");
    terms.last_trading_date = Date::from_calendar_date(2025, Month::April, 1).expect("Valid date");
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(terms)
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
    let err_msg = format!("{}", result.expect_err("Should have validation error"));
    assert!(err_msg.contains("last_trading_date") && err_msg.contains("settlement_date"));
}

#[test]
fn test_validation_date_ordering_delivery_start_after_end() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    // delivery_start > terms.settlement_date (invalid)
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 31).expect("Valid date")) // Wrong: after terms.settlement_date
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
}

#[test]
fn test_validation_allows_cme_ust_and_eurex_bund_delivery_conventions() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("DE0001102580"),
        conversion_factor: 0.85,
    };

    // CME UST: delivery_start (Mar 3) <= last_trading_date (Mar 20) <= settlement_date (Mar 31)
    let ust = BondFuture::builder()
        .id(InstrumentId::new("TYH5-CME"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                112.0,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 3).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable.clone()])
        .ctd_bond_id(InstrumentId::new("DE0001102580"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();
    assert!(ust.is_ok(), "CME UST ordering must pass: {ust:?}");

    // Eurex Bund: single delivery day (delivery_start == settlement_date)
    let bund = BondFuture::builder()
        .id(InstrumentId::new("FGBLH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::EUR,
                132.0,
                Date::from_calendar_date(2025, Month::March, 6).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 10).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 10).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("DE0001102580"))
        .discount_curve_id(CurveId::new("EUR-BUND"))
        .attributes(Attributes::new())
        .build();
    assert!(bund.is_ok(), "Eurex Bund ordering must pass: {bund:?}");
}

#[test]
fn test_validation_empty_basket() {
    // Empty deliverable basket (invalid)
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![]) // Invalid: empty
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
    let err_msg = format!("{}", result.expect_err("Should have validation error"));
    assert!(err_msg.contains("deliverable_basket") && err_msg.contains("empty"));
}

#[test]
fn test_validation_ctd_not_in_basket() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    // CTD bond not in basket (invalid)
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("UNKNOWN_BOND_ID")) // Invalid: not in basket
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
    let err_msg = format!("{}", result.expect_err("Should have validation error"));
    assert!(err_msg.contains("ctd_bond_id") && err_msg.contains("not found"));
}

#[test]
fn test_validation_negative_conversion_factor() {
    let deliverable_valid = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };
    let deliverable_invalid = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG34"),
        conversion_factor: -0.5, // Invalid: negative
    };

    // Negative conversion factor (invalid)
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable_valid, deliverable_invalid])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
    let err_msg = format!("{}", result.expect_err("Should have validation error"));
    assert!(err_msg.contains("conversion_factor") && err_msg.contains("positive"));
}

#[test]
fn test_validation_zero_conversion_factor() {
    let deliverable_invalid = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.0, // Invalid: zero
    };

    // Zero conversion factor (invalid)
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable_invalid])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
    let err_msg = format!("{}", result.expect_err("Should have validation error"));
    assert!(err_msg.contains("conversion_factor") && err_msg.contains("positive"));
}

#[test]
fn test_validation_success() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    // All validations should pass
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_ok());
    let future = result.expect("Should build valid BondFuture");
    assert_eq!(future.id.as_str(), "TYH5");
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_validation_allows_missing_ctd_with_single_deliverable() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_ok());
}

// Builder-based constructor tests for each contract spec
#[test]
fn test_ust_10y_builder() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid UST 10Y future");

    assert_eq!(future.id.as_str(), "TYH5");
    assert_eq!(future.terms.entry_price, 125.50);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.contract_specs.standard_coupon, 0.06);
    assert_eq!(future.contract_specs.standard_maturity_years, 10.0);
    assert_eq!(future.terms.multiplier, 1_000.0);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_ust_5y_builder() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.7890,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("FVH5"))
        .terms(
            ListedFutureTerms::new(
                5.0,
                1_000.0,
                Currency::USD,
                118.75,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs {
            standard_coupon: 0.06,
            standard_maturity_years: 5.0,
            repo_day_count: DayCount::Act360,
        })
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid UST 5Y future");

    assert_eq!(future.id.as_str(), "FVH5");
    assert_eq!(future.terms.entry_price, 118.75);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.contract_specs.standard_coupon, 0.06);
    assert_eq!(future.contract_specs.standard_maturity_years, 5.0);
    assert_eq!(future.terms.multiplier, 1_000.0);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_ust_2y_builder() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.9123,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TUH5"))
        .terms(
            ListedFutureTerms::new(
                2.0,
                2_000.0,
                Currency::USD,
                105.25,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs {
            standard_coupon: 0.06,
            standard_maturity_years: 2.0,
            repo_day_count: DayCount::Act360,
        })
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid UST 2Y future");

    assert_eq!(future.id.as_str(), "TUH5");
    assert_eq!(future.terms.entry_price, 105.25);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.contract_specs.standard_coupon, 0.06);
    assert_eq!(future.contract_specs.standard_maturity_years, 2.0);
    assert_eq!(future.terms.multiplier, 2_000.0);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_bund_builder() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("DE0001102473"),
        conversion_factor: 0.8567,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("FGBLH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::EUR,
                132.15,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("DE0001102473"))
        .discount_curve_id(CurveId::new("EUR-BUNDS"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid Bund future");

    assert_eq!(future.id.as_str(), "FGBLH5");
    assert_eq!(future.terms.entry_price, 132.15);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.contract_specs.standard_coupon, 0.06);
    assert_eq!(future.contract_specs.standard_maturity_years, 10.0);
    assert_eq!(future.terms.multiplier, 1_000.0);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_gilt_builder() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("GB00B128DH60"),
        conversion_factor: 0.7234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("GILTH5"))
        .terms(
            ListedFutureTerms::new(
                5.0,
                1_000.0,
                Currency::GBP,
                115.25,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs {
            standard_coupon: 0.04,
            standard_maturity_years: 10.0,
            repo_day_count: DayCount::Act365F,
        })
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("GB00B128DH60"))
        .discount_curve_id(CurveId::new("GBP-GILTS"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid Gilt future");

    assert_eq!(future.id.as_str(), "GILTH5");
    assert_eq!(future.terms.entry_price, 115.25);
    assert_eq!(future.terms.position, Position::Long);
    assert_eq!(future.contract_specs.standard_coupon, 0.04); // 4%, not 6%
    assert_eq!(future.contract_specs.standard_maturity_years, 10.0);
    assert_eq!(future.terms.multiplier, 1_000.0);
    assert_eq!(future.deliverable_basket.len(), 1);
}

#[test]
fn test_builder_short_position() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Short,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid short future");

    assert_eq!(future.terms.position, Position::Short);
}

#[test]
fn test_builder_validation_error() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    // Invalid: delivery_start after settlement_date
    let result = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 25).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::April, 1).expect("Valid date"))
        .contract_specs(BondFutureSpecs::ust_10y())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build();

    assert!(result.is_err());
}

#[test]
fn test_cashflow_provider_rejects_physical_delivery_schedule() {
    let ctd_bond_id = InstrumentId::new("US912828XG33");
    let ctd_bond = Bond::fixed(
        ctd_bond_id.as_str(),
        Money::from((100_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        Date::from_calendar_date(2020, Month::January, 15).expect("valid date"),
        Date::from_calendar_date(2030, Month::January, 15).expect("valid date"),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("valid bond");
    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                1.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![DeliverableBond {
            bond_id: ctd_bond_id.clone(),
            conversion_factor: 0.8234,
        }])
        .ctd_bond_id(ctd_bond_id)
        .ctd_bond_opt(Some(ctd_bond))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("valid future");

    let err = future
        .dated_cashflows(&MarketContext::new(), future.terms.last_trading_date)
        .expect_err("physical delivery requires the typed invoice result");
    assert!(
        err.to_string()
            .contains("physical delivery cannot be represented as a standalone cashflow schedule"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_instrument_trait_as_any_downcast() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid bond future");

    let instrument: &dyn Instrument = &future;
    let concrete_future: Option<&BondFuture> = instrument.as_any().downcast_ref::<BondFuture>();
    assert!(concrete_future.is_some());
    assert_eq!(
        concrete_future.expect("Should be BondFuture").id.as_str(),
        "TYH5"
    );
}

#[test]
fn test_required_discount_curves() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid bond future");

    let curves = future
        .market_dependencies()
        .expect("market_dependencies should succeed")
        .curves
        .discount_curves;
    assert_eq!(curves.len(), 1);
    assert_eq!(curves[0].as_str(), "USD-TREASURY");
}

#[test]
fn test_market_dependencies() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("US912828XG33"),
        conversion_factor: 0.8234,
    };

    let mut future = BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                Date::from_calendar_date(2025, Month::March, 20).expect("Valid date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("Valid date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 21).expect("Valid date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("US912828XG33"))
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("Valid bond future");

    let curves = future
        .market_dependencies()
        .expect("market_dependencies")
        .curves;
    assert_eq!(curves.discount_curves.len(), 1);
    assert_eq!(curves.discount_curves[0].as_str(), "USD-TREASURY");
    assert_eq!(curves.forward_curves.len(), 0);
    assert_eq!(curves.credit_curves.len(), 0);
    assert!(!curves.is_empty());
    assert_eq!(curves.len(), 1);

    // A configured repo curve is consumed via `get_discount`, so it must
    // be declared as a discount-curve dependency.
    future.repo_curve_id = Some(CurveId::new("USD-SPECIAL-REPO"));
    let curves = future
        .market_dependencies()
        .expect("market_dependencies with repo curve")
        .curves;
    assert_eq!(curves.discount_curves.len(), 2);
    assert_eq!(curves.discount_curves[1].as_str(), "USD-SPECIAL-REPO");
    assert_eq!(curves.forward_curves.len(), 0);
}

#[test]
fn test_serde_rejects_invalid_bond_future_specs_and_contract() {
    let mut specs = serde_json::to_value(BondFutureSpecs::default()).expect("serialize specs");
    specs["standard_maturity_years"] = serde_json::json!(-10.0);
    assert!(serde_json::from_value::<BondFutureSpecs>(specs).is_err());

    let mut future =
        serde_json::to_value(BondFuture::example().expect("example")).expect("serialize future");
    future["terms"]["last_trading_date"] = serde_json::json!("2030-01-01");
    assert!(serde_json::from_value::<BondFuture>(future).is_err());
}

#[test]
fn ust_10y_specs_match_cme_conventions() {
    let ust_10y = BondFutureSpecs::ust_10y();
    assert_eq!(ust_10y.standard_coupon, 0.06);
    assert_eq!(ust_10y.standard_maturity_years, 10.0);
    assert_eq!(ust_10y.repo_day_count, DayCount::Act360);
}

#[test]
fn repo_day_count_wire_accepts_only_supported_canonical_values() {
    for value in ["act_360", "act_365f"] {
        let mut json =
            serde_json::to_value(BondFutureSpecs::default()).expect("serialize bond future specs");
        json["repo_day_count"] = serde_json::json!(value);
        assert!(
            serde_json::from_value::<BondFutureSpecs>(json).is_ok(),
            "{value} must be accepted"
        );
    }

    for value in ["act360", "act365", "30_360", "act_act"] {
        let mut json =
            serde_json::to_value(BondFutureSpecs::default()).expect("serialize bond future specs");
        json["repo_day_count"] = serde_json::json!(value);
        assert!(
            serde_json::from_value::<BondFutureSpecs>(json).is_err(),
            "{value} must be rejected"
        );
    }
}
