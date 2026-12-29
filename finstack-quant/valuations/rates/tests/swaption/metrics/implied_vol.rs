//! Independent USD premium inversion. QuantLib 1.43 BlackCalculator,
//! ACT/365F expiry, 5% continuous ACT/360 curve, 30/360 fixed and
//! quarterly ACT/360 projection. The initial surface is unrelated to the
//! target volatility. The absolute tolerance allows root-finder error.

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;

fn check_premium(strike: f64, premium: f64, expected: f64) {
    let (as_of, expiry, start, end) = standard_dates();
    let swaption = with_quoted_premium(
        create_standard_payer_swaption(expiry, start, end, strike),
        premium,
    );
    let market = create_flat_market(as_of, 0.05, 0.19);
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            PricingOptions::default(),
        )
        .unwrap();
    assert_approx_eq(
        result.get_measures()["implied_vol"],
        expected,
        1e-6,
        "implied volatility from USD premium",
    );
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
