//! Individual metric calculator tests.
//!
//! Tests each FX swap metric calculator in isolation to ensure
//! mathematical correctness and market convention compliance.

use super::fixtures::*;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use time::Month;

#[test]
fn test_forward_points_calculation() {
    // Forward points = far_rate - near_rate
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "FWD_POINTS",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::custom("forward_points")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let forward_points = *result.get_measures().get("forward_points").unwrap();

    // With USD rates > EUR rates, forward should be at premium (points > 0)
    // Model: far_rate = spot * df_for / df_dom
    // Approximately: 1.1 * 0.995 / 0.99 = 1.1055, so points ≈ 0.0055
    assert!(
        forward_points > 0.005 && forward_points < 0.006,
        "Forward points should be ~0.0055, got: {}",
        forward_points
    );
}

#[test]
fn test_forward_points_with_contract_rates() {
    // Test forward points when explicit rates are provided
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "FWD_POINTS_CONTRACT",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::custom("forward_points")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let forward_points = *result.get_measures().get("forward_points").unwrap();

    // Should be exactly 0.05 when contract rates are explicit
    approx_eq(
        forward_points,
        0.05,
        1e-10,
        "Forward points from contract rates",
    );
}

#[test]
fn test_ir01_domestic_sign() {
    // IR01 domestic: sensitivity to 1bp bump in domestic (USD) curve
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "IR01_DOM",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Dv01Domestic],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_domestic = *result.get_measures().get("dv01_domestic").unwrap();

    // Higher domestic rates reduce the fixed far quote-currency receipt more
    // than the much earlier near-date payment, so this contract loses value.
    assert!(
        dv01_domestic < 0.0,
        "Domestic DV01 should be negative, got: {}",
        dv01_domestic
    );

    // Magnitude check: should be non-zero for 1M notional, 1Y tenor
    assert!(
        dv01_domestic.abs() > 1e-10,
        "Domestic DV01 should be non-zero"
    );
}

#[test]
fn test_ir01_foreign_sign() {
    // IR01 foreign: sensitivity to 1bp bump in foreign (EUR) curve
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "IR01_FOR",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Dv01Foreign],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_foreign = *result.get_measures().get("dv01_foreign").unwrap();

    // Higher foreign rates reduce the fixed far base-currency liability more
    // than the near-date receipt, so this contract gains value.
    assert!(
        dv01_foreign.is_finite(),
        "Foreign DV01 should be finite, got: {}",
        dv01_foreign
    );
    assert!(dv01_foreign > 0.0, "Foreign DV01 should be positive");
}

#[test]
fn test_ir01_sensitivity_scales_with_tenor() {
    // IR01 should increase with longer tenor
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap_1m = create_fx_swap_with_rates(
        "IR01_1M",
        dates.near_date,
        dates.far_date_1m,
        1_000_000.0,
        1.10,
        1.15,
    );

    let swap_1y = create_fx_swap_with_rates(
        "IR01_1Y",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let result_1m = swap_1m
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Dv01Domestic],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let result_1y = swap_1y
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Dv01Domestic],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_1m = result_1m.get_measures()["dv01_domestic"];
    let dv01_1y = result_1y.get_measures()["dv01_domestic"];

    // Offline signed PV changes from the fixed USD flows' central +/-1 bp change.
    // Linear discounts at 2, 33, and 368 ACT/365F days.
    approx_eq(dv01_1m, -9.785_153_312_207_543, 1e-7, "1M domestic DV01");
    approx_eq(dv01_1y, -114.173_517_176_999_47, 1e-7, "1Y domestic DV01");

    assert!(
        dv01_1y.abs() > 10.0 * dv01_1m.abs(),
        "1Y fixed far receipt should carry much more domestic rate risk"
    );
}

#[test]
fn test_fx01_calculation() {
    // FX01: sensitivity to a 1% relative spot move (shared GenericFx01Calculator).
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("FX01", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Fx01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let fx01 = *result.get_measures().get("fx01").unwrap();

    // Omitted rates re-resolve to fair outright forwards after the spot bump,
    // preserving par value. Explicit-rate exposure is tested below.
    assert!(fx01.is_finite(), "FX01 should be finite, got: {}", fx01);
    assert!(
        fx01.abs() < 1e-8,
        "Market-default swap remains par after spot changes"
    );
}

#[test]
fn test_fx01_scales_with_notional() {
    // FX01 should scale linearly with notional
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap_1m = create_fx_swap_with_rates(
        "FX01_1M",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let swap_5m = create_fx_swap_with_rates(
        "FX01_5M",
        dates.near_date,
        dates.far_date_1y,
        5_000_000.0,
        1.10,
        1.15,
    );

    let result_1m = swap_1m
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Fx01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let result_5m = swap_5m
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Fx01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let fx01_1m = *result_1m.get_measures().get("fx01").unwrap();
    let fx01_5m = *result_5m.get_measures().get("fx01").unwrap();

    // Contract rates stay fixed, so FX01 is 1% of the foreign-leg PV converted
    // at spot and scales linearly with base notional.
    assert!(fx01_1m.abs() > 1e-10, "FX01 for 1M should be non-zero");
    assert!(fx01_5m.abs() > 1e-10, "FX01 for 5M should be non-zero");
    assert!(fx01_1m.is_finite(), "FX01 for 1M should be finite");
    assert!(fx01_5m.is_finite(), "FX01 for 5M should be finite");
    // USD per 1% spot move for the EUR 1m leg with linear discount factors.
    approx_eq(
        fx01_1m,
        55.150_684_931_506_85,
        1e-7,
        "FX01 from fixed base-currency cashflows",
    );
    approx_eq(
        fx01_5m,
        275.753_424_657_534_25,
        1e-7,
        "FX01 scales with notional",
    );
}

#[test]
fn test_dv01_calculation() {
    // DV01: dollar value of 1bp change in swap rate
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("DV01", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01 = *result.get_measures().get("dv01").unwrap();

    // DV01 for FX swap at inception with model-implied rates is very small
    // because the swap is close to fair value (PV ≈ 0)
    // The sign and magnitude depend on the specific market setup
    assert!(
        dv01.abs() < 100.0,
        "DV01 magnitude should be reasonable, got: {}",
        dv01
    );
    assert!(dv01.is_finite(), "DV01 should be finite");
}

#[test]
fn test_dv01_combined_bumps_both_curves() {
    // Test that Combined mode (default) bumps both domestic and foreign discount curves
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "DV01_COMBINED",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let fixed = create_fx_swap_with_rates(
        "DV01_FIXED",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    // A market-default swap stays at par under every shift. For fixed rates
    // the offline references are USD per bp from central 1 bp changes in
    // the four discounted cashflows at 2 and 368 ACT/365F days.
    for (contract, domestic, foreign, combined) in [
        (swap, 0.0, 0.0, 0.0),
        (
            fixed,
            -114.173_517_176_999_47,
            109.742_308_312_295_79,
            -4.431_208_864_703_677,
        ),
    ] {
        let result = contract
            .price_with_metrics(
                &market,
                dates.as_of,
                &[MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();
        let split = contract
            .price_with_metrics(
                &market,
                dates.as_of,
                &[MetricId::Dv01Domestic, MetricId::Dv01Foreign],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        approx_eq(
            result.get_measures()["dv01"],
            combined,
            1e-7,
            "combined DV01",
        );
        approx_eq(
            split.get_measures()["dv01_domestic"],
            domestic,
            1e-7,
            "domestic DV01",
        );
        approx_eq(
            split.get_measures()["dv01_foreign"],
            foreign,
            1e-7,
            "foreign DV01",
        );
    }
}

#[test]
fn test_dv01_zero_after_maturity() {
    // DV01 should be near zero when valued after far date (swap has no future cashflows)
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "DV01_EXPIRED",
        dates.near_date,
        dates.far_date_1m,
        1_000_000.0,
    );

    // Value after far date
    let as_of_after = Date::from_calendar_date(2024, Month::March, 1).unwrap();
    let result = swap
        .price_with_metrics(
            &market,
            as_of_after,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01 = *result.get_measures().get("dv01").unwrap();

    // Generic DV01 may return small non-zero values due to FD numerical precision
    assert!(
        dv01.abs() < 1.0,
        "DV01 should be near zero after maturity, got: {}",
        dv01
    );
}

#[test]
fn test_theta_calculation() {
    // Theta: time decay of PV (PV change from 1 day passage)
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("THETA", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.get_measures().get("theta").unwrap();

    // Theta should be finite
    assert!(theta.is_finite(), "Theta should be finite");
}

#[test]
fn test_base_leg_pv_calculation() {
    // Base-leg PV: translated PV of the outstanding base cash
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("CARRY_PV", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::custom("base_leg_pv")],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let base_leg_pv = *result.get_measures().get("base_leg_pv").unwrap();

    // Base-leg PV should be finite and reasonable
    assert!(base_leg_pv.is_finite(), "Base-leg PV should be finite");
}

#[test]
fn test_multiple_metrics_together() {
    // Test calculating multiple metrics in one call
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "MULTI_METRICS",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[
                MetricId::custom("forward_points"),
                MetricId::Fx01,
                MetricId::Dv01Domestic,
                MetricId::Dv01Foreign,
                MetricId::Dv01,
                MetricId::Theta,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // All metrics should be present
    assert!(result.get_measures().contains_key("forward_points"));
    assert!(result.get_measures().contains_key("fx01"));
    assert!(result.get_measures().contains_key("dv01_domestic"));
    assert!(result.get_measures().contains_key("dv01_foreign"));
    assert!(result.get_measures().contains_key("dv01"));
    assert!(result.get_measures().contains_key("theta"));
}

#[test]
fn test_bucketed_dv01_per_curve() {
    // Test that bucketed DV01 provides per-curve breakdown for both discount curves
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "BUCKETED_DV01",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let result = swap
        .price_with_metrics(
            &market,
            dates.as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Verify primary discount curve series exists under the standard aggregate key
    assert!(
        result.get_measures().contains_key("bucketed_dv01"),
        "Standard BucketedDv01 scalar should be present for BC"
    );

    // Verify per-bucket keys exist for domestic discount curve (now always curve-qualified)
    assert!(
        result
            .get_measures()
            .contains_key("bucketed_dv01::USD-OIS::1y"),
        "Domestic discount curve bucketed series should be present under curve-qualified key"
    );

    // Count per-curve series buckets (domestic USD and foreign EUR)
    let mut domestic_buckets = 0;
    let mut foreign_buckets = 0;

    for key in result.get_measures().keys() {
        if key.as_str().starts_with("bucketed_dv01::USD-OIS::") {
            domestic_buckets += 1;
        }
        if key.as_str().starts_with("bucketed_dv01::EUR-OIS::") {
            foreign_buckets += 1;
        }
    }

    // Should have buckets for both discount curves
    assert!(
        domestic_buckets > 0,
        "Should have domestic (USD) discount curve bucketed DV01s under bucketed_dv01::USD-OIS::*"
    );
    assert!(
        foreign_buckets > 0,
        "Should have foreign (EUR) discount curve bucketed DV01s under bucketed_dv01::EUR-OIS::*"
    );

    // Every bucket leaves the market-default swap at par. Allow USD
    // roundoff from the two legs and central differences.
    approx_eq(
        result.get_measures()["bucketed_dv01"],
        0.0,
        1e-7,
        "total DV01",
    );
    for (key, value) in result.get_measures() {
        if key.as_str().starts_with("bucketed_dv01::") {
            approx_eq(*value, 0.0, 1e-7, key.as_str());
        }
    }
}
