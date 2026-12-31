//! Contractual accrual uses the coupon's own schedule independently of
//! secondary-market ex-dividend settlement.

use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;

#[test]
fn bonds_accrue_contractually_without_a_settlement_window() {
    let bond = Bond::example().expect("bond");
    let convertible = ConvertibleBond::example().expect("convertible");

    let market = finstack_quant_core::market_data::context::MarketContext::new();
    let issue = time::macros::date!(2024 - 01 - 15);
    use finstack_quant_cashflows::CashflowScheduleSource;
    // The opening instant has no earned interest, independent of trade entitlement.
    for (instrument, schedule) in [
        (
            &bond as &dyn Instrument,
            bond.raw_cashflow_schedule(&market, issue).unwrap(),
        ),
        (
            &convertible as &dyn Instrument,
            convertible.raw_cashflow_schedule(&market, issue).unwrap(),
        ),
    ] {
        let cash = instrument
            .earned_cash_interest(&schedule, issue)
            .expect("cash earning");
        assert_eq!(
            cash,
            finstack_quant_core::money::Money::zero(finstack_quant_core::currency::Currency::USD)
        );
    }
}
