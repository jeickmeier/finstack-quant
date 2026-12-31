//! Explicit unrated status has no generic rating factor.

use finstack_quant_core::types::CreditRating;

#[test]
fn selected_table_rejects_nr() {
    let table = crate::structured_credit::rating_factors();
    assert!(table.get_factor(CreditRating::NR).is_err());
}
