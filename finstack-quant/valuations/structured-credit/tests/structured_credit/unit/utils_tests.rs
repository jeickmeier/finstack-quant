//! Default WARF factor for unrated collateral.

use finstack_quant_core::types::CreditRating;
use finstack_quant_models::credit::moodys_warf_factor;

#[test]
fn test_moodys_warf_factor_nr() {
    assert_eq!(moodys_warf_factor(CreditRating::NR).unwrap(), 3650.0);
}
