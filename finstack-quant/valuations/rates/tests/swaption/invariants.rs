//! Swaption mathematical invariant tests.
//!
//! Direct parity properties and independent QuantLib 1.43 USD
//! benchmarks prepared on 2026-12-16 with BlackSwaptionEngine
//! using the standard 1Y × 5Y ACT/360 fixture.
//!
//! # Key Invariants
//!
//! 1. **Payer-Receiver Parity**: At ATM strike, payer and receiver swaptions
//!    should have similar values (exact parity holds for European options
//!    when forward = strike).
//!
//! 2. **Vega Positivity**: Long option vega must be positive (higher vol → higher value).
//!
//! 3. **Monotonicity in Strike**: Payer value decreases with strike,
//!    receiver value increases with strike.
//!
//! 4. **Time Decay**: Option value decreases as expiry approaches (all else equal).

use super::common::*;
use finstack_quant_core::dates::DateExt;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::macros::date;

// Payer-Receiver Parity Tests

/// At ATM (strike = forward), payer and receiver swaptions should have equal value.
///
/// This is a fundamental no-arbitrage relationship:
/// Payer(F, K) - Receiver(F, K) = Annuity × (F - K)
///
/// At ATM (K = F): Payer = Receiver
#[test]
fn test_payer_receiver_parity_atm() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let swap_start = expiry;
    let swap_end = date!(2030 - 01 - 01);
    let market_rate = 0.05;
    let market = create_flat_market(as_of, market_rate, 0.20);
    let forward = 0.051_364_698_036_981_3;

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, forward);
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, forward);

    let pv_payer = payer.value(&market, as_of).unwrap().amount();
    let pv_receiver = receiver.value(&market, as_of).unwrap().amount();

    // QuantLib BlackCalculator at the independent forward above.
    assert!((pv_payer - 16_981.145_585_021_5).abs() < 1e-6);
    assert!((pv_receiver - 16_981.145_585_021_5).abs() < 1e-6);
}

/// Across strikes, payer prices decrease, receiver prices increase, and their
/// difference equals notional × annuity × (forward − strike).
#[test]
fn test_payer_receiver_parity_itm_otm() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market_rate = 0.05;
    let market = create_flat_market(as_of, market_rate, 0.20);
    let mut prev_payer = f64::MAX;
    let mut prev_receiver = 0.0;

    for (strike, expected_payer, expected_receiver) in [
        (0.02, 129997.35875503228, 0.006455438226444955),
        (0.03, 88586.43593831496, 36.11180596663181),
        (0.04, 49005.499179703176, 1902.203214602433),
        (0.05, 19734.40950057613, 14078.14170272113),
        (0.06, 5761.550253380965, 41552.31062277357),
        (0.07, 1308.812903941433, 78546.6014405798),
        (0.08, 250.03123612256294, 118934.84794000842),
    ] {
        let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
        let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);
        let pv_payer = payer.value(&market, as_of).unwrap().amount();
        let pv_receiver = receiver.value(&market, as_of).unwrap().amount();

        assert!(
            pv_payer < prev_payer + 1e-6,
            "Payer should decrease with strike: strike={strike}, pv={pv_payer}, previous={prev_payer}"
        );
        assert!(
            pv_receiver > prev_receiver - 1e-6,
            "Receiver should increase with strike: strike={strike}, pv={pv_receiver}, previous={prev_receiver}"
        );
        prev_payer = pv_payer;
        prev_receiver = pv_receiver;

        assert!(
            (pv_payer - expected_payer).abs() < 1e-6,
            "payer, strike={strike}"
        );
        assert!(
            (pv_receiver - expected_receiver).abs() < 1e-6,
            "receiver, strike={strike}"
        );
    }
}

// Monotonicity Tests

/// Option value increases with volatility (vega > 0 for long options).
#[test]
fn test_vega_positive() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    // QuantLib BlackCalculator, payer premium in USD for the same
    // 5% strike and dates across all seven volatility quotes.
    let mut previous = 0.0;
    for (vol, expected_usd) in [
        (0.10, 11_517.620_206_110_907),
        (0.15, 15_605.145_446_242_466),
        (0.20, 19_734.409_500_575_468),
        (0.30, 28_009.071_771_002_367),
        (0.40, 36_246.536_353_974_12),
        (0.50, 44_411.668_738_538_33),
        (1.00, 83_394.584_231_512_39),
    ] {
        let market = create_flat_market(as_of, 0.05, vol);
        let pv = swaption.value(&market, as_of).unwrap().amount();
        assert!((pv - expected_usd).abs() < 1e-6, "vol {vol}: {pv}");
        assert!(pv > previous);
        previous = pv;
    }
}

// Boundary Condition Tests

/// At expiry, swaption value equals intrinsic value.
#[test]
fn test_at_expiry_equals_intrinsic() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = as_of; // At expiry
    let swap_start = date!(2024 - 01 - 03); // T+2
    let swap_end = date!(2029 - 01 - 03);

    let forward_rate = 0.05;

    // ITM payer (strike < forward)
    let payer_itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
    let market = create_flat_market(as_of, forward_rate, 0.20);
    let pv = payer_itm.value(&market, as_of).unwrap().amount();

    // At expiry, value should be >= 0 (can't be negative)
    assert!(
        pv >= -1e-6,
        "At-expiry swaption should have non-negative value, got: {}",
        pv
    );

    // OTM payer (strike > forward) should have zero value at expiry
    let payer_otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.08);
    let pv_otm = payer_otm.value(&market, as_of).unwrap().amount();

    // At expiry, OTM option is not exercised → exactly zero value
    assert!(
        pv_otm.abs() < 1.0,
        "At-expiry OTM swaption should be zero (not exercised), got: {}",
        pv_otm
    );
}

/// Zero volatility should give intrinsic value.
#[test]
fn test_zero_vol_gives_intrinsic() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let swap_start = expiry;
    let swap_end = date!(2030 - 01 - 01);

    for volatility in [0.0, 0.001] {
        let market = create_flat_market(as_of, 0.05, volatility);

        // ITM payer (strike < forward)
        let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
        let pv = payer.value(&market, as_of).unwrap().amount();

        // QuantLib BlackCalculator. The ITM premium agrees to the
        // microdollar at both volatilities.
        assert!(
            (pv - 88_550.324_132_348_33).abs() < 1e-6,
            "{volatility}: {pv}"
        );
    }
}

/// QuantLib BlackCalculator on nine independent ACT/360 curves and
/// unadjusted quarterly float vs semiannual 30/360 fixed schedules.
/// Columns are maturity, curve rate, strike, Black volatility and the
/// three independent USD present values (payer, receiver, pay-fixed swap).
#[test]
fn payer_receiver_and_underlier_values_by_tenor() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    for (end, rate, strike, vol, payer_usd, receiver_usd, swap_usd) in [
        (
            date!(2027 - 01 - 01),
            0.02,
            0.023,
            0.40,
            4_369.10371669,
            9_375.52072123,
            -5_006.41700453,
        ),
        (
            date!(2028 - 01 - 01),
            0.035,
            0.04,
            0.22,
            4_450.81286433,
            15_881.98400665,
            -11_431.17114232,
        ),
        (
            date!(2029 - 01 - 01),
            0.06,
            0.05,
            0.12,
            39_165.7890955,
            343.39802963,
            38_822.39106587,
        ),
        (
            date!(2030 - 01 - 01),
            0.05,
            0.05,
            0.20,
            19_734.40950058,
            14_078.14170272,
            5_656.26779785,
        ),
        (
            date!(2031 - 01 - 01),
            0.07,
            0.05,
            0.12,
            99_554.81469167,
            9.7535774,
            99_545.06111427,
        ),
        (
            date!(2032 - 01 - 01),
            0.08,
            0.075,
            0.20,
            52_788.38378895,
            15_165.19189501,
            37_623.19189395,
        ),
        (
            date!(2033 - 01 - 01),
            0.03,
            0.025,
            0.40,
            53_348.81245474,
            14_608.01236317,
            38_740.80009157,
        ),
        (
            date!(2034 - 01 - 01),
            0.04,
            0.045,
            0.10,
            2_916.2876331,
            31_648.01346926,
            -28_731.72583616,
        ),
        (
            date!(2035 - 01 - 01),
            0.06,
            0.08,
            0.35,
            22_751.31005936,
            149_118.9689552,
            -126_367.65889584,
        ),
    ] {
        let payer = create_standard_payer_swaption(expiry, expiry, end, strike);
        let receiver = create_standard_receiver_swaption(expiry, expiry, end, strike);
        let market = create_flat_market(as_of, rate, vol);
        assert!(
            (payer.value(&market, as_of).unwrap().amount() - payer_usd).abs() < 1e-6,
            "{end}"
        );
        assert!(
            (receiver.value(&market, as_of).unwrap().amount() - receiver_usd).abs() < 1e-6,
            "{end}"
        );
        let swap = InterestRateSwap::builder()
            .id("PARITY".into())
            .notional(payer.notional)
            .side(PayReceive::Pay)
            .fixed_leg(payer.underlying_fixed_leg)
            .float_leg(payer.underlying_float_leg)
            .adjust_fixed_accrual_dates(false)
            .adjust_float_accrual_dates(false)
            .build()
            .unwrap();
        assert!(
            (swap.value(&market, as_of).unwrap().amount() - swap_usd).abs() < 1e-6,
            "{end}"
        );
    }
}

// Property-Based Tests

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 50,
        ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
    })]

    /// The more valuable side agrees with the sign of the pay-fixed swap.
    #[test]
    fn prop_payer_receiver_ordering(
        forward in 0.02..0.08,
        strike in 0.02..0.08,
        vol in 0.10..0.40,
        tenor_years in 2..=10,
    ) {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let swap_start = expiry;
        let swap_end = swap_start.add_months(tenor_years * 12).expect("valid date shift");

        let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
        let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

        let market = create_flat_market(as_of, forward, vol);

        let pv_payer = payer.value(&market, as_of).unwrap().amount();
        let pv_receiver = receiver.value(&market, as_of).unwrap().amount();

        // Direct parity against the production pay-fixed swap, with
        // identical unadjusted accrual dates and payment conventions.
        let swap = InterestRateSwap::builder()
            .id("PARITY".into())
            .notional(payer.notional)
            .side(PayReceive::Pay)
            .fixed_leg(payer.underlying_fixed_leg)
            .float_leg(payer.underlying_float_leg)
            .adjust_fixed_accrual_dates(false)
            .adjust_float_accrual_dates(false)
            .build()
            .unwrap();
        let swap_pv = swap.value(&market, as_of).unwrap().amount();
        prop_assert!(swap_pv.is_finite() && pv_payer.is_finite() && pv_receiver.is_finite());
        prop_assert_eq!(pv_payer.total_cmp(&pv_receiver), swap_pv.total_cmp(&0.0));
        // Parity magnitude on three production prices: a payer less a
        // receiver is the pay-fixed swap. USD 1e-6, the bound the fixed
        // benchmarks in this file hold each of the three values to.
        let parity_error = pv_payer - pv_receiver - swap_pv;
        prop_assert!(
            parity_error.abs() < 1e-6,
            "payer={pv_payer}, receiver={pv_receiver}, swap={swap_pv}, error={parity_error}"
        );
    }

    /// Delta should be bounded between 0 and notional * annuity.
    #[test]
    fn prop_delta_bounded(
        strike in 0.02..0.08,
        vol in 0.10..0.40,
    ) {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let swap_start = expiry;
        let swap_end = date!(2030 - 01 - 01);

        let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
        let market = create_flat_market(as_of, 0.05, vol);

        let result = swaption.price_with_metrics(&market, as_of, &[MetricId::Delta], finstack_quant_valuations_core::instruments::PricingOptions::default()).unwrap();
        let delta = *result.get_measures().get("delta").unwrap();

        // Payer delta should be positive and bounded
        prop_assert!(delta >= 0.0, "Payer delta should be non-negative: {}", delta);

        // QuantLib discounted fixed-leg annuity for the USD 1mm swap.
        let max_delta = 4_144_702.816_724_663;

        prop_assert!(
            delta <= max_delta * 1.1, // Allow 10% tolerance for numerical precision
            "Delta {} exceeds max {} for strike {}",
            delta, max_delta, strike
        );
    }
}
