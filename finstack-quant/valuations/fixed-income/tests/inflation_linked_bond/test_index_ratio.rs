//! Index ratio calculation tests for Inflation-Linked Bonds
//!
//! Tests cover:
//! - Index ratio calculations with linear interpolation (TIPS/Canadian)
//! - Index ratio with step interpolation (UK)
//! - Lag application (3-month, 8-month)
//! - Deflation protection (none, maturity-only, all payments)
//! - Index vs curve-based ratio calculations
//! - Market context routing

use super::common::*;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationIndex, InflationLag};
use finstack_quant_valuations_fixed_income::inflation_linked_bond::{
    DeflationProtection, IndexationMethod, InflationLinkedBond,
};

/// Unfloored contractual index ratio from an observed fixing snapshot alone,
/// through the live market-based path with the snapshot's knowledge cutoff.
fn index_ratio(
    bond: &InflationLinkedBond,
    date: Date,
    index: &InflationIndex,
) -> finstack_quant_core::Result<f64> {
    let market = MarketContext::new().insert_inflation_index(index.clone());
    bond.index_ratio_from_market(date, &market)
}

fn reference_cpi(index: &InflationIndex, date: Date) -> f64 {
    let market = MarketContext::new().insert_inflation_index(index.clone());
    finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
        &market,
        "US-CPI-U",
        index.get_series(),
        date,
        index.knowledge_date(),
        InflationLag::months(3),
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Linear,
    )
    .unwrap()
    .value
}

#[test]
fn test_index_ratio_basic_linear_interpolation() {
    // Arrange
    let ilb = sample_tips();
    let (_, index) = market_context_with_index();

    // Act - calculate index ratio for a date with 3-month lag
    let ratio = index_ratio(&ilb, d(2025, 4, 1), &index).unwrap();

    // Assert - ratio should be positive and reasonable (near 1.0 for small inflation)
    assert!(ratio > 0.9);
    assert!(ratio < 1.3);
}

#[test]
fn test_index_ratio_with_3month_lag() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.lag = InflationLag::months(3);
    ilb.base_cpi = 300.0;
    ilb.base_date = d(2024, 12, 1);

    // Create index with specific values for precise lag testing
    let observations = vec![
        (d(2024, 12, 1), 300.0), // Reference for Jan 1 (3mo lag)
        (d(2025, 1, 1), 301.0),  // Reference for Apr 1 (3mo lag)
    ];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 4, 1),
    )
    .unwrap();

    // Act - valuation date Apr 1, 2025 → reference date Jan 1, 2025 (3-month lag)
    let ratio = index_ratio(&ilb, d(2025, 4, 1), &index).unwrap();

    // Assert - should use Jan 1 CPI (301) vs base (300)
    relative_eq(ratio, 1.003_333_333_333_333_4, REL_TOL, "3-month lag ratio");
}

#[test]
fn test_index_ratio_with_8month_lag_uk() {
    // Arrange
    let mut ilb = sample_uk_linker();
    ilb.lag = InflationLag::months(8);
    ilb.base_cpi = 320.0;
    ilb.base_date = d(2024, 6, 1);

    // Create index with specific values for precise lag testing
    let observations = vec![
        (d(2024, 6, 1), 320.0), // Reference for Feb 1 (8mo lag)
        (d(2025, 2, 1), 326.4), // Reference for Oct 1 (8mo lag)
    ];
    let index = fixing_snapshot(
        "UK-RPI",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "UK-RPI",
            "fixture=100",
            false,
            finstack_quant_core::currency::Currency::GBP,
            "first",
        ),
        d(2025, 10, 1),
    )
    .unwrap();

    // Act - valuation date Oct 1, 2025 → reference date Feb 1, 2025 (8-month lag)
    let ratio = index_ratio(&ilb, d(2025, 10, 1), &index).unwrap();

    // Assert
    relative_eq(ratio, 1.02, REL_TOL, "8-month lag ratio");
}

/// Monthly US CPI-U (NSA) observations around early 2019, anchored at the
/// first of each month, as used by the published Treasury Ref CPI tables.
fn cpi_2019_index() -> finstack_quant_core::market_data::scalars::InflationIndex {
    let observations = vec![
        (d(2019, 1, 1), 251.712), // CPI-U Jan 2019
        (d(2019, 2, 1), 252.776), // CPI-U Feb 2019
        (d(2019, 3, 1), 254.202), // CPI-U Mar 2019
        (d(2019, 4, 1), 255.548), // CPI-U Apr 2019
    ];
    fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2019, 6, 1),
    )
    .unwrap()
}

#[test]
fn test_ref_cpi_mid_month_matches_treasury_value() {
    // Official TIPS formula for settlement 2019-04-15 with 3-month lag:
    // RefCPI = CPI(Jan) + (15−1)/30 × [CPI(Feb) − CPI(Jan)]
    //        = 251.712 + 14/30 × 1.064 = 252.20853 (Treasury-published value).
    let index = cpi_2019_index();
    let ref_cpi = reference_cpi(&index, d(2019, 4, 15));
    let expected = 252.208_533_333_333_33;
    relative_eq(ref_cpi, expected, 1e-12, "mid-month RefCPI");
    assert!(
        (ref_cpi - 252.20853).abs() < 5e-6,
        "Treasury value: {ref_cpi}"
    );

    // index_ratio routes through the same formula for TIPS-style bonds.
    let mut ilb = sample_tips();
    ilb.lag = InflationLag::months(3);
    ilb.base_cpi = 251.712;
    let ratio = index_ratio(&ilb, d(2019, 4, 15), &index).unwrap();
    relative_eq(
        ratio,
        1.001_972_624_798_711_7,
        1e-12,
        "mid-month index ratio",
    );
}

#[test]
fn test_ref_cpi_end_of_month_31_day_month() {
    // Settlement 2019-05-31 (31-day month): weight = (31−1)/31 against the
    // Feb/Mar anchors. The previous generic `add_months(-3)` lookup clamped
    // Feb 31 → Feb 28 and interpolated on the calendar axis, producing a kink
    // at month ends; the official formula weights by the settlement month.
    let index = cpi_2019_index();
    let bond = sample_tips();
    let ref_cpi = reference_cpi(&index, d(2019, 5, 31));
    relative_eq(ref_cpi, 254.156, 1e-12, "end-of-month RefCPI");
    relative_eq(
        index_ratio(&bond, d(2019, 5, 31), &index).unwrap(),
        1.016_624,
        1e-12,
        "end-of-month index ratio",
    );

    // One day later (June 1) the anchors roll to Mar/Apr with weight 0.
    let ref_cpi_next = reference_cpi(&index, d(2019, 6, 1));
    relative_eq(
        index_ratio(&bond, d(2019, 6, 1), &index).unwrap(),
        1.016_808,
        1e-12,
        "first-of-month index ratio",
    );
    relative_eq(ref_cpi_next, 254.202, 1e-12, "first-of-month RefCPI");
    // Continuity across the month boundary: the jump must be small (one
    // day's interpolation step), not a day-clamping artifact.
    assert!(
        (ref_cpi_next - ref_cpi).abs() < 0.1,
        "RefCPI discontinuity at month end: {ref_cpi} -> {ref_cpi_next}"
    );
}

#[test]
fn test_index_ratio_no_deflation_protection() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.deflation_protection = DeflationProtection::None;
    ilb.base_cpi = 300.0;

    // Create deflation scenario index
    let observations = vec![
        (d(2024, 10, 1), 295.0), // Deflation scenario
        (d(2025, 1, 1), 295.0),
    ];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 1, 1),
    )
    .unwrap();

    // Act - calculate ratio when CPI drops below base
    let ratio = index_ratio(&ilb, d(2025, 1, 1), &index).unwrap();

    // Assert - no floor, ratio can be < 1.0
    assert!(ratio < 1.0);
    relative_eq(
        ratio,
        0.983_333_333_333_333_3,
        REL_TOL,
        "deflation no protection",
    );
}

#[test]
fn test_index_ratio_maturity_only_deflation_protection() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.deflation_protection = DeflationProtection::MaturityOnly;
    ilb.base_cpi = 300.0;
    ilb.maturity = d(2025, 1, 15);

    // Create deflation scenario index
    let observations = vec![
        (d(2024, 10, 1), 295.0), // Deflation
        (d(2024, 11, 1), 295.0),
        (d(2025, 1, 1), 295.0),
    ];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 1, 15),
    )
    .unwrap();

    // index_ratio now returns the RAW ratio (no deflation floor).
    // Deflation protection is applied when building the cashflow schedule.
    let ratio_at_maturity = index_ratio(&ilb, ilb.maturity, &index).unwrap();
    let ratio_before_maturity = index_ratio(&ilb, d(2025, 1, 1), &index).unwrap();

    assert!(
        ratio_at_maturity < 1.0,
        "raw ratio should reflect deflation"
    );
    relative_eq(
        ratio_at_maturity,
        0.983_333_333_333_333_3,
        REL_TOL,
        "raw maturity ratio",
    );
    assert!(ratio_before_maturity < 1.0);
}

#[test]
fn test_index_ratio_all_payments_deflation_protection() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.deflation_protection = DeflationProtection::AllPayments;
    ilb.base_cpi = 300.0;

    // Create deflation scenario index
    let observations = vec![
        (d(2024, 10, 1), 295.0), // Deflation
        (d(2025, 1, 1), 295.0),
    ];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 1, 1),
    )
    .unwrap();

    // index_ratio now returns the RAW ratio (no deflation floor).
    // Deflation protection is applied when building the cashflow schedule.
    let ratio = index_ratio(&ilb, d(2025, 1, 1), &index).unwrap();

    assert!(ratio < 1.0, "raw ratio should reflect deflation");
    relative_eq(
        ratio,
        0.983_333_333_333_333_3,
        REL_TOL,
        "raw deflation ratio",
    );
}

#[test]
fn test_index_ratio_from_curve() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.base_cpi = 300.0;
    ilb.base_date = d(2024, 12, 1);

    let (market, _) = market_context_with_curve();

    // Act - calculate ratio using inflation curve (forward projection)
    let ratio = ilb
        .index_ratio_from_market(d(2026, 12, 1), &market)
        .unwrap();

    // Assert - ratio should reflect 2-year inflation at ~2% p.a.
    assert!(ratio > 1.03); // > 4% total
    assert!(ratio < 1.06); // < 6% total
}

#[test]
fn test_index_ratio_from_curve_official_weighting() {
    // The curve path follows the same official RefCPI weighting as the index
    // path: first-of-month anchors CPI(m−3)/CPI(m−2) weighted by (day−1)/D(m).
    // Query 2025-05-15 → anchors 2025-02-01 and 2025-03-01, weight 14/31.
    let mut ilb = sample_tips();
    ilb.base_cpi = 300.0;

    let (market, _) = market_context_with_curve();
    // ACT/365F log-linear growth from 300 to 303 over 0.5 years,
    // sampled 30 and 58 days after January 2.

    let ratio = ilb
        .index_ratio_from_market(d(2025, 5, 15), &market)
        .unwrap();

    relative_eq(
        ratio,
        1.002_328_109_328_862,
        REL_TOL,
        "curve RefCPI weighting",
    );
}

#[test]
fn test_index_ratio_from_market_routes_to_index() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, index) = market_context_with_index();

    // Act
    let ratio_from_market = ilb.index_ratio_from_market(d(2025, 4, 1), &ctx).unwrap();
    let ratio_from_index = index_ratio(&ilb, d(2025, 4, 1), &index).unwrap();

    // Assert - should be identical
    relative_eq(
        ratio_from_market,
        ratio_from_index,
        EPSILON,
        "market routing to index",
    );
}

#[test]
fn test_index_ratio_from_market_routes_to_curve() {
    // Arrange: use a date whose 3-month lagged reference is within the curve range
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_curve();

    let ratio_from_market = ilb.index_ratio_from_market(d(2025, 7, 1), &ctx).unwrap();
    // April 1 is 89 ACT/365F days along that first curve segment.
    let ratio_from_curve = 1.205_837_139_013_559_4;

    relative_eq(
        ratio_from_market,
        ratio_from_curve,
        EPSILON,
        "market routing to curve",
    );
}

#[test]
fn test_index_ratio_consistency_between_sources() {
    // Arrange: use a date whose 3-month lagged reference falls within both sources
    let ilb = sample_tips();
    let (ctx_index, _) = market_context_with_index();
    let (ctx_curve, _) = market_context_with_curve();

    let ratio_index = ilb
        .index_ratio_from_market(d(2025, 7, 1), &ctx_index)
        .unwrap();
    let ratio_curve = ilb
        .index_ratio_from_market(d(2025, 7, 1), &ctx_curve)
        .unwrap();

    // Assert - should be consistent (within tolerance due to different representations)
    // Index uses observations, curve uses forward projection - can differ significantly
    // due to different data sources and interpolation methods
    assert!(ratio_index > 0.0);
    assert!(ratio_curve > 0.0);
    // Both should be in reasonable range (0.8 to 1.5 for modest inflation)
    assert!(ratio_index > 0.8 && ratio_index < 1.5);
    assert!(ratio_curve > 0.8 && ratio_curve < 1.5);
}

#[test]
fn test_index_ratio_tips_requires_matching_reference_month() {
    // Arrange
    let ilb = sample_tips();
    let observations = vec![(d(2024, 12, 1), 300.0)];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 1, 1),
    )
    .unwrap();

    // Act & Assert - should fail validation
    let result = index_ratio(&ilb, d(2025, 1, 1), &index);
    assert!(result.is_err());
}

#[test]
fn test_index_ratio_uk_requires_matching_reference_month() {
    // Arrange
    let mut ilb = sample_uk_linker();
    ilb.indexation_method = IndexationMethod::Uk;

    let observations = vec![(d(2024, 6, 1), 320.0)];
    let index = fixing_snapshot(
        "UK-RPI",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "UK-RPI",
            "fixture=100",
            false,
            finstack_quant_core::currency::Currency::GBP,
            "first",
        ),
        d(2025, 1, 1),
    )
    .unwrap();

    // Act & Assert - should fail validation
    let result = index_ratio(&ilb, d(2025, 1, 1), &index);
    assert!(result.is_err());
}

#[test]
fn test_index_ratio_requires_matching_index_identity() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.indexation_method = IndexationMethod::Canadian;

    let observations = vec![(d(2024, 9, 1), 140.0)];
    let index = fixing_snapshot(
        "CA-CPI",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "CA-CPI",
            "fixture=100",
            false,
            finstack_quant_core::currency::Currency::CAD,
            "first",
        ),
        d(2025, 1, 1),
    )
    .unwrap();

    // Act & Assert - should fail validation
    let result = index_ratio(&ilb, d(2025, 1, 1), &index);
    assert!(result.is_err());
}

#[test]
fn test_index_ratio_rejects_zero_base_index() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.base_cpi = 0.0; // Invalid

    let (_, index) = market_context_with_index();

    // Act & Assert
    let result = index_ratio(&ilb, d(2025, 1, 1), &index);
    assert!(result.is_err());
}

#[test]
fn test_index_ratio_rejects_negative_base_index() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.base_cpi = -100.0; // Invalid

    let (_, index) = market_context_with_index();

    // Act & Assert
    let result = index_ratio(&ilb, d(2025, 1, 1), &index);
    assert!(result.is_err());
}

#[test]
fn test_index_ratio_extreme_inflation() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.base_cpi = 100.0;

    // Create extreme inflation scenario index
    let observations = vec![
        (d(2024, 10, 1), 500.0), // 400% inflation
        (d(2025, 1, 1), 500.0),
    ];
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 1, 1),
    )
    .unwrap();

    // Act
    let ratio = index_ratio(&ilb, d(2025, 1, 1), &index).unwrap();

    // Assert
    relative_eq(ratio, 5.0, REL_TOL, "extreme inflation");
}

#[test]
fn test_index_ratio_time_series() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.base_cpi = 300.0;
    ilb.lag = InflationLag::months(3);

    // Build a time series with steady 0.5% monthly inflation
    // Extend to 18 months (Jan 2024 to June 2025) to cover lagged query dates
    let observations = [
        300.0,
        301.5,
        303.0075,
        304.522_537_5,
        306.045_150_187_5,
        307.575_375_938_437_33,
        309.113_252_818_129_5,
        310.658_819_082_220_13,
        312.212_113_177_631_2,
        313.773_173_743_519_3,
        315.342_039_612_236_9,
        316.918_749_810_298_04,
        318.503_343_559_349_5,
        320.095_860_277_146_2,
        321.696_339_578_531_9,
        323.304_821_276_424_55,
        324.921_345_382_806_63,
        326.545_952_109_720_6,
    ]
    .into_iter()
    .zip(0..)
    .map(|(value, i)| {
        (
            d(2024, 1, 1).add_months(i).expect("monthly observation"),
            value,
        )
    })
    .collect();
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, 7, 1),
    )
    .unwrap();

    // Act - calculate ratios over time
    // April 2025 with 3mo lag → Jan 2025 (i=12)
    // Sept 2025 with 3mo lag → June 2025 (i=17)
    let ratio_1m = index_ratio(&ilb, d(2025, 4, 1), &index).unwrap();
    let ratio_6m = index_ratio(&ilb, d(2025, 9, 1), &index).unwrap();

    // Assert - ratios should increase over time
    assert!(ratio_6m > ratio_1m);
    assert!(ratio_1m > 1.0);
}
