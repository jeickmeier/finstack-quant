//! Independent USD premium inversion via standalone `Swaption::implied_vol`
//! (legacy `MetricId::ImpliedVol` retired per Rec 07 cl. 10). QuantLib 1.43
//! BlackCalculator, ACT/365F expiry, 5% continuous ACT/360 curve, 30/360 fixed
//! and quarterly ACT/360 projection.

use crate::swaption::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::IvControls;

fn check_premium(strike: f64, premium: f64, expected: f64) {
    let (as_of, expiry, start, end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, start, end, strike);
    let market = create_flat_market(as_of, 0.05, 0.19);
    let controls = IvControls::new(5.0, 1e-12, 200, 1e-6, 1e-10).expect("controls");
    let iv = swaption
        .implied_vol(
            &market,
            as_of,
            Money::new(premium, Currency::USD).expect("premium"),
            &controls,
        )
        .unwrap();
    assert_approx_eq(iv, expected, 1e-6, "implied volatility from USD premium");
}

#[test]
fn test_implied_vol_inversion() {
    for (premium, vol) in [
        (23_873.236_234_705_15, 0.25),
        (28_009.071_771_002_367, 0.30),
        (36_246.536_353_974_12, 0.40),
    ] {
        check_premium(0.05, premium, vol);
    }
}

#[test]
fn test_implied_vol_consistency_across_strikes() {
    for (strike, premium) in [
        (0.03, 88_779.361_566_231_72),
        (0.05, 23_873.236_234_705_15),
        (0.07, 3_220.047_881_767_813_6),
    ] {
        check_premium(strike, premium, 0.25);
    }
}
