use super::*;

#[test]
fn boxed_payloads_keep_their_allocation() {
    macro_rules! assert_allocation_preserved {
        ($variant:ident, $ty:ty) => {{
            let instrument = Box::new(<$ty>::example().expect("example"));
            let original: *const $ty = instrument.as_ref();
            let loaded = InstrumentJson::$variant(instrument).into_boxed_unchecked();
            let concrete = loaded.as_any().downcast_ref::<$ty>().expect("same type");
            assert!(std::ptr::eq(original, concrete));
        }};
    }

    assert_allocation_preserved!(CallableRangeAccrual, CallableRangeAccrual);
    assert_allocation_preserved!(BondFuture, BondFuture);
    assert_allocation_preserved!(StructuredCredit, StructuredCredit);
    assert_allocation_preserved!(AssetBackedFacility, AssetBackedFacility);
    assert_allocation_preserved!(
        LeveredRealEstateEquity,
        crate::instruments::equity::real_estate::LeveredRealEstateEquity
    );
    assert_allocation_preserved!(Composite, CompositeInstrument);
}

#[test]
fn instrument_registry_is_cached_and_json_of_dispatches_plain_and_boxed() {
    let first = instrument_registry();
    let second = instrument_registry();
    assert!(std::ptr::eq(first.as_ptr(), second.as_ptr()));
    assert_eq!(first.len(), INSTRUMENT_TYPES.len());

    let bond = Bond::example().expect("bond example");
    assert!(matches!(
        instrument_json_of(&bond),
        Some(InstrumentJson::Bond(_))
    ));

    let composite = CompositeInstrument::example().expect("composite example");
    assert!(matches!(
        instrument_json_of(&composite),
        Some(InstrumentJson::Composite(_))
    ));
}
