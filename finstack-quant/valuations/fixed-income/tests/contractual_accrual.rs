//! Bond and convertible balance sheets quote the cash coupon on its contractual
//! frequency, independently of secondary-market ex-dividend settlement.

use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;

#[test]
fn bonds_state_their_linear_cash_coupon_earning_terms() {
    let bond = Bond::example().expect("bond");
    let convertible = ConvertibleBond::example().expect("convertible");

    let instruments: [(&dyn Instrument, _); 2] = [
        (&bond, bond.cashflow_spec.frequency()),
        (&convertible, convertible.cashflow_spec.frequency()),
    ];
    for (instrument, frequency) in instruments {
        let terms = instrument
            .contractual_accrual_config()
            .expect("a coupon-bearing debt instrument has earning terms");
        assert_eq!(terms.frequency, Some(frequency), "{}", instrument.id());
        // The contractual basis has no settlement ex-coupon window and
        // excludes capitalized interest.
        assert!(terms.ex_coupon.is_none(), "{}", instrument.id());
    }
}
