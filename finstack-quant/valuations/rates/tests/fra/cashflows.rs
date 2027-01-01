//! FRA cashflow schedule generation tests.
//!
//! FRAs have a simple cashflow structure: settlement occurs at the start
//! of the accrual period (standard FRA convention). These tests validate
//! the CashflowProvider implementation.

use super::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_test_support::assertions::assert_positive;
use time::macros::date;

#[test]
fn test_cashflow_date_is_start_date() {
    let market = standard_market();
    let fra = create_standard_fra();

    let flows = fra
        .get_settlements(&market, BASE_DATE, BASE_DATE, true)
        .unwrap();
    assert_eq!(flows.len(), 1, "FRA should have one cashflow");
    let (date, _) = flows[0];

    assert_eq!(date, fra.start_date, "Cashflow should settle at start date");
}

#[test]
fn term_sofr_reset_respects_publication_holidays_and_precedes_settlement() {
    let mut fra = create_standard_fra();
    fra.forward_curve_id = "USD-SOFR-3M".into();
    fra.fixing_date = None;
    fra.start_date = date!(2026 - 07 - 06);
    fra.maturity = date!(2026 - 10 - 06);
    fra.fixing_business_day_convention = Some(BusinessDayConvention::ModifiedFollowing);
    assert_eq!(fra.resolved_fixing_date().unwrap(), date!(2026 - 07 - 01));

    fra.reset_lag_days = 0;
    fra.start_date = date!(2027 - 06 - 18);
    fra.maturity = date!(2027 - 09 - 20);
    fra.fixing_business_day_convention = Some(BusinessDayConvention::ModifiedFollowing);
    let err = fra.resolved_fixing_date().unwrap_err();
    assert!(err.to_string().contains("after payment"), "{err}");
}

#[test]
fn usd_term_sofr_settlement_keeps_reset_and_adjusted_accrual() {
    let as_of = date!(2026 - 12 - 18);
    let reset = date!(2027 - 03 - 16);
    let mut fra = create_standard_fra();
    fra.forward_curve_id = "USD-SOFR-3M".into();
    fra.fixing_date = None;
    fra.fixing_calendar_id = Some("sofr".into());
    fra.fixing_business_day_convention = Some(BusinessDayConvention::ModifiedFollowing);
    fra.start_date = date!(2027 - 03 - 18);
    fra.maturity = date!(2027 - 06 - 21);
    let market = MarketContext::new()
        .insert(build_flat_forward_curve(
            TERM_SOFR_FOUR_PERCENT,
            as_of,
            "USD-SOFR-3M",
        ))
        .unwrap();
    let projected = fra.cashflow_schedule(&market, as_of).unwrap();
    let meta = projected.get_meta();
    assert_eq!(meta.representation, CashflowRepresentation::Projected);
    assert_eq!(meta.projected_fixings.len(), 1);
    let fixing = &meta.projected_fixings[0];
    assert_eq!(fixing.index_id(), "USD-SOFR-3M");
    assert_eq!(fixing.date(), reset);
    let rate = fixing.value();
    assert_eq!(projected.get_flows().len(), 1);
    let flow = &projected.get_flows()[0];
    assert_eq!(flow.get_kind(), CFKind::Floating);
    assert_eq!(flow.get_reset_date(), Some(reset));
    assert_eq!(flow.get_date(), fra.start_date);
    assert_eq!(flow.get_principal_delta(), None);
    assert_eq!(flow.get_rate(), None);
    let accrual = flow.get_accrual().as_ref().unwrap();
    assert_eq!(accrual.get_start(), fra.start_date);
    assert_eq!(accrual.get_end(), date!(2027 - 06 - 21));
    assert_eq!(accrual.get_day_count(), DayCount::Act360);
    assert_eq!(accrual.get_projected_index_rate(), Some(rate));
    assert_eq!(flow.get_accrual_factor(), 0.263_888_888_888_888_9);

    fra.observed_fixing = Some(0.06);
    let locked = fra
        .cashflow_schedule(&MarketContext::new(), date!(2027 - 03 - 17))
        .unwrap();
    assert_eq!(
        locked.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    assert!(locked.get_meta().projected_fixings.is_empty());
    let payment = &locked.get_flows()[0];
    assert_eq!(payment.get_reset_date(), Some(reset));
    assert_negative(
        payment.get_amount().amount(),
        "locked receive-fixed settlement",
    );
    assert_eq!(payment.get_accrual_factor(), flow.get_accrual_factor());
}

#[test]
fn test_cashflow_amount_matches_npv() {
    let market = standard_market();
    let fra = TestFraBuilder::new().fixed_rate(0.06).build();

    let npv = fra.npv_raw(&market, BASE_DATE).unwrap();
    let schedule = fra.cashflow_schedule(&market, BASE_DATE).unwrap();
    let flow = &schedule.get_flows()[0];
    assert_positive(
        flow.get_amount().amount(),
        "In-the-money receive-fixed should have positive cashflow",
    );
    let disc = market.get_discounting(&fra.discount_curve_id).unwrap();
    let discounted = fra
        .discounted_cashflow(flow, disc.as_ref(), BASE_DATE)
        .unwrap()
        .expect("outstanding settlement");
    approx_eq(discounted.amount(), npv, 1e-9, "discounted settlement");
}

#[test]
fn test_no_cashflows_if_settled() {
    // If valuation date is after settlement, no future cashflows
    let market = standard_market();
    let fra = create_standard_fra();

    let after_settlement = date!(2024 - 07 - 01); // after start_date
    let flows = fra
        .get_settlements(&market, after_settlement, after_settlement, true)
        .unwrap();

    assert_eq!(flows.len(), 0, "No cashflows should exist after settlement");
}

#[test]
fn test_no_cashflows_on_settlement_date() {
    let market = standard_market();
    let fra = create_standard_fra();

    let on_settlement = fra.start_date;
    let flows = fra
        .get_settlements(&market, on_settlement, on_settlement, true)
        .unwrap();

    assert_eq!(flows.len(), 0, "No cashflows on settlement date itself");
}

#[test]
fn test_cashflows_before_settlement() {
    let market = standard_market();
    let fra = create_standard_fra();

    let before_settlement = date!(2024 - 03 - 01);
    let flows = fra
        .get_settlements(&market, before_settlement, before_settlement, true)
        .unwrap();

    assert_eq!(flows.len(), 1, "Should have cashflow before settlement");
}

#[test]
fn test_negative_cashflow_for_out_of_the_money() {
    let market = standard_market(); // 5% market
    let fra = TestFraBuilder::new()
        .fixed_rate(0.04) // receive 4% (below market)
        .receive_fixed(true) // receive fixed rate
        .build();

    let flows = fra
        .get_settlements(&market, BASE_DATE, BASE_DATE, true)
        .unwrap();
    let (_, amount) = flows[0];

    assert_negative(
        amount.amount(),
        "Out-of-the-money receive-fixed should have negative cashflow",
    );
}

#[test]
fn test_cashflow_currency_matches_notional() {
    use finstack_quant_core::currency::Currency;

    let market = standard_market();
    let fra = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::EUR)
        .build();

    let flows = fra
        .get_settlements(&market, BASE_DATE, BASE_DATE, true)
        .unwrap();
    let (_, amount) = flows[0];

    assert_eq!(amount.currency(), Currency::EUR);
}
