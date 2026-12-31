//! Issuer LSMC training and held-out pricing on a callable principal payment.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use super::principal_note;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_models::rates::hw1f::Hw1fLsmcPricer;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::{hull_white::HullWhiteParams, hw1f::FittedHullWhite};

#[test]
fn issuer_lsmc_prices_four_exercise_dates_and_a_discounted_first_call() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("FLAT")
        .base_date(as_of)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.778_800_783_071_404_9)])
        .build()
        .expect("flat curve");
    let pricer = Hw1fLsmcPricer {
        model: FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.012).expect("params"),
            std::sync::Arc::new(curve),
            as_of,
        )
        .expect("model"),
        training_groups: 1000,
        rank_tolerance: 1e-12,
        svd_iterations: 1000,
        terminal_time: 4.0,
        sampling_times: Vec::new(),
        event_times: vec![1.0, 2.0, 3.0, 4.0],
        exercise_times: vec![1.0, 2.0, 3.0, 4.0],
        config: Hw1fMcConfig {
            num_paths: 10_000,
            seed: 7,
            ..Default::default()
        }
        .sampling(),
        currency: Currency::USD,
    };
    let maturity = time::macros::date!(2028 - 12 - 31);
    let price = |first_call| {
        let calls = [
            (time::macros::date!(2026 - 01 - 01), first_call),
            (time::macros::date!(2027 - 01 - 01), 1.0),
            (time::macros::date!(2028 - 01 - 01), 1.0),
            (maturity, 1.0),
        ];
        let note = principal_note(4, maturity, 1_000_000.0, &calls, 0.025);
        pricer
            .price(|| note.clone(), None)
            .expect("issuer LSMC")
            .estimate
    };
    let par = price(1.0);
    assert_eq!(par.num_paths, 10_000);
    assert!(par.mean.amount().is_finite() && par.mean.amount() > 0.0);
    assert!(par.stderr.expect("sampled HW1F estimate") >= 0.0);
    // At 50% of par the issuer exercises on the first date for these
    // paths. USD 500,000 payable after one year at 2.5% continuous.
    let early = price(0.5);
    let expected = 487_654.956_014_166_3;
    assert!((early.mean.amount() - expected).abs() < 5.0 * early.stderr.expect("sampling error"));
    assert!(early.mean.amount() < par.mean.amount());
}
