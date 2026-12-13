//! Contractual accrual uses the coupon's own schedule independently of
//! secondary-market ex-dividend settlement.

use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;

#[test]
fn bonds_accrue_contractually_without_a_settlement_window() {
    let bond = Bond::example().expect("bond");
    let convertible = ConvertibleBond::example().expect("convertible");

    let instruments: [&dyn Instrument; 2] = [&bond, &convertible];
    for instrument in instruments {
        let terms = instrument
            .contractual_accrual_config()
            .expect("a coupon-bearing debt instrument has earning terms");
        assert!(terms.ex_coupon.is_none(), "{}", instrument.id());
    }
}
