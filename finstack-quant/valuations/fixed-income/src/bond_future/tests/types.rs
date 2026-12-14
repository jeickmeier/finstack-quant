use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::Position;
use time::Month;

#[test]
fn test_embedded_ctd_rejects_mismatched_id_or_currency() {
    let deliverable = DeliverableBond {
        bond_id: InstrumentId::new("CTD-A"),
        conversion_factor: 0.85,
    };
    let wrong_id_bond = crate::bond::Bond::fixed(
        "WRONG-ID",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("rate"),
        Date::from_calendar_date(2024, Month::January, 15).expect("date"),
        Date::from_calendar_date(2034, Month::January, 15).expect("date"),
        finstack_quant_core::dates::StubKind::None,
        "USD-OIS",
    )
    .expect("bond");

    let mut future = BondFuture::builder()
        .id(InstrumentId::new("TY-MISMATCH"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.0,
                Date::from_calendar_date(2025, Month::March, 20).expect("date"),
                Date::from_calendar_date(2025, Month::March, 31).expect("date"),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(Date::from_calendar_date(2025, Month::March, 1).expect("date"))
        .contract_specs(BondFutureSpecs::default())
        .deliverable_basket(vec![deliverable])
        .ctd_bond_id(InstrumentId::new("CTD-A"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("base future builds");
    future.ctd_bond = Some(wrong_id_bond);
    assert!(future.embedded_ctd().is_err());

    let wrong_ccy_bond = crate::bond::Bond::fixed(
        "CTD-A",
        Money::from((1_000_000_i64, Currency::EUR)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("rate"),
        Date::from_calendar_date(2024, Month::January, 15).expect("date"),
        Date::from_calendar_date(2034, Month::January, 15).expect("date"),
        finstack_quant_core::dates::StubKind::None,
        "USD-OIS",
    )
    .expect("bond");
    future.ctd_bond = Some(wrong_ccy_bond);
    assert!(future.embedded_ctd().is_err());
}
