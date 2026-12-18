//! Comprehensive tests for variance swap metrics.

use super::common::*;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;

/// Metric tests that value after inception use a complete realized history.
fn base_context() -> MarketContext {
    let swap = sample_swap(PayReceive::Receive);
    add_series(
        super::common::base_context(),
        &price_series(&swap, RISING_4900),
    )
}

// Basic Metrics Tests

#[test]
fn test_variance_notional_returns_correct_amount() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = swap.start_date;

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::VarianceNotional],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let notional = *result
        .measures
        .get(MetricId::VarianceNotional.as_str())
        .unwrap();

    // Assert
    assert_eq!(notional, swap.notional.amount());
}

#[test]
fn test_strike_vol_is_square_root_of_strike_variance() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = swap.start_date;

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::VarianceStrikeVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let strike_vol = *result
        .measures
        .get(MetricId::VarianceStrikeVol.as_str())
        .unwrap();

    // Assert
    assert!((strike_vol - 0.20).abs() < EPSILON);
}

#[test]
fn test_time_to_maturity_before_maturity_is_positive() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = swap.start_date;

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::VarianceTimeToMaturity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ttm = *result
        .measures
        .get(MetricId::VarianceTimeToMaturity.as_str())
        .unwrap();

    // Assert
    assert!(ttm > 0.0);
}

#[test]
fn test_time_to_maturity_at_maturity_is_zero() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            swap.maturity,
            &[MetricId::VarianceTimeToMaturity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ttm = *result
        .measures
        .get(MetricId::VarianceTimeToMaturity.as_str())
        .unwrap();

    // Assert
    assert_eq!(ttm, 0.0);
}

#[test]
fn test_time_to_maturity_decreases_over_time() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let dates = [
        date(2024, 12, 1),
        swap.start_date,
        date(2025, 2, 1),
        date(2025, 3, 1),
        swap.maturity,
    ];

    // Act
    let ttms: Vec<f64> = dates
        .iter()
        .map(|&d| {
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::VarianceTimeToMaturity],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .measures[MetricId::VarianceTimeToMaturity.as_str()]
        })
        .collect();

    // Assert
    for window in ttms.windows(2) {
        assert!(window[0] >= window[1], "TTM must decrease over time");
    }
}

// Realized and Expected Variance Metrics Tests

#[test]
fn test_realized_variance_before_start_is_zero() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 12, 1);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealizedVariance],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let rv = *result
        .measures
        .get(MetricId::RealizedVariance.as_str())
        .unwrap();

    // Assert
    assert_eq!(rv, 0.0);
}

#[test]
fn test_realized_variance_matches_series_calculation() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices: Vec<(finstack_quant_core::dates::Date, f64)> = swap
        .observation_dates()
        .expect("observation schedule")
        .into_iter()
        .map(|d| (d, 4_900.0 + (d.ordinal() as f64 % 30.0)))
        .collect();
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealizedVariance],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let rv = *result
        .measures
        .get(MetricId::RealizedVariance.as_str())
        .unwrap();

    // 20 USNY close-to-close log returns annualized at 252.
    assert!((rv - 0.000468989708867772).abs() < EPSILON);
}

#[test]
fn test_expected_variance_before_start_uses_implied_vol() {
    // Arrange
    let swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
    let ctx = base_context_without_vol();
    let as_of = date(2024, 12, 1);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedVariance],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ev = *result
        .measures
        .get(MetricId::ExpectedVariance.as_str())
        .unwrap();

    // Assert
    assert!((ev - 0.0484).abs() < EPSILON);
}

#[test]
fn test_expected_variance_blends_realized_and_forward_mid_period() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let prices: Vec<(finstack_quant_core::dates::Date, f64)> = swap
        .observation_dates()
        .expect("observation schedule")
        .into_iter()
        .map(|d| (d, 4_950.0 + (d.ordinal() as f64 % 20.0)))
        .collect();
    let as_of = swap.start_date + time::Duration::days(28);
    let ctx = add_unitless(
        add_series(base_context(), &prices),
        format!("{}_IMPL_VOL", UNDERLYING_ID),
        0.23,
    );

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedVariance],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ev = *result
        .measures
        .get(MetricId::ExpectedVariance.as_str())
        .unwrap();

    // Four weekly log returns annualized at 52 and nine unobserved
    // intervals. QuantLib 1.43 Black prices on the seven-strike strip
    // at 23% volatility, 64-panel wings and Hagan-West discounts.
    let expected = 0.0484929069449378;
    assert!((ev - expected).abs() < LOOSE_EPSILON);
}

// Vega and Variance Vega Tests

#[test]
fn test_vega_matches_formula() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let as_of = swap.start_date + time::Duration::days(21);
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.25);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let vega = *result.measures.get(MetricId::Vega.as_str()).unwrap();

    // USD per vol point, 10 of 13 weekly returns left. The forward
    // variance uses QuantLib 1.43 Black prices at 25% on the seven
    // strikes and 64-panel flat wings, discounted with Hagan-West.
    let expected = 4316.61983216684;
    assert!((vega - expected).abs() < LOOSE_EPSILON);
}

/// The vega / variance-vega chain-rule identity uses the current remaining
/// forward volatility because both metrics differentiate the PV axis.
#[test]
fn test_vega_and_variance_vega_satisfy_chain_rule_identity() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let as_of = swap.start_date + time::Duration::days(21);
    // Forward implied vol deliberately different from the strike vol (0.20)
    // so using strike volatility for PV vega would break the identity.
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.35);

    let opts = finstack_quant_valuations_core::instruments::PricingOptions::default();
    let vega = swap
        .price_with_metrics(&ctx, as_of, &[MetricId::Vega], opts.clone())
        .unwrap()
        .measures[MetricId::Vega.as_str()];
    let variance_vega = swap
        .price_with_metrics(&ctx, as_of, &[MetricId::VarianceVega], opts)
        .unwrap()
        .measures[MetricId::VarianceVega.as_str()];

    // Same independent strip at 35%. USD per unit of decimal variance
    // and USD per vol point, respectively.
    assert!((variance_vega - 763136.660873492).abs() < LOOSE_EPSILON);
    assert!((vega - 5808.69669022057).abs() < LOOSE_EPSILON);
}

#[test]
fn test_vega_sign_matches_swap_side() {
    // Arrange
    let receive = sample_swap(PayReceive::Receive);
    let pay = sample_swap(PayReceive::Pay);
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.25);
    let as_of = receive.start_date;

    // Act
    let vega_receive = receive
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures[MetricId::Vega.as_str()];
    let vega_pay = pay
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures[MetricId::Vega.as_str()];

    // Assert
    assert!(vega_receive > 0.0);
    assert!(vega_pay < 0.0);
}

#[test]
fn test_variance_vega_matches_formula() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let as_of = swap.start_date + time::Duration::days(21);
    let ctx = base_context();

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::VarianceVega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let var_vega = *result
        .measures
        .get(MetricId::VarianceVega.as_str())
        .unwrap();

    // USD 1m per variance unit, 10 of 13 returns remaining. Independent
    // Hagan-West discount from January 23 to April 1.
    let expected = 763136.660873492;
    assert!((var_vega - expected).abs() < LOOSE_EPSILON);
}

#[test]
fn test_vega_decreases_as_maturity_approaches() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.25);
    let dates = swap.observation_dates().expect("observation schedule");

    // Act
    let vegas: Vec<f64> = dates
        .iter()
        .map(|&d| {
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::Vega],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .measures[MetricId::Vega.as_str()]
        })
        .collect();

    // Assert - magnitude should decrease
    for window in vegas.windows(2) {
        assert!(
            window[0].abs() >= window[1].abs(),
            "Vega magnitude should decrease"
        );
    }
}

// DV01 Tests

#[test]
fn test_dv01_matches_bump_and_reprice() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let as_of = date(2025, 1, 10);
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.20);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01 = *result.measures.get(MetricId::Dv01.as_str()).unwrap();

    // USD change for +1 bp continuously compounded, including the
    // forward shift in the QuantLib 1.43 Black strip. Six of 61 daily
    // returns are fixed. Hagan-West discounts use the December 1 anchor.
    let expected_dv01 = 0.15041883457161;
    assert!((dv01 - expected_dv01).abs() < LOOSE_EPSILON);
}

#[test]
fn test_dv01_at_maturity_is_zero() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(&swap, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            swap.maturity,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01 = *result.measures.get(MetricId::Dv01.as_str()).unwrap();

    // Assert
    assert_eq!(dv01, 0.0);
}

#[test]
fn test_dv01_decreases_as_maturity_approaches() {
    // Arrange
    let swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
    let ctx = base_context();
    let dates = [
        date(2024, 12, 1),
        swap.start_date,
        date(2025, 2, 1),
        swap.maturity,
    ];

    // Act
    let dv01s: Vec<f64> = dates
        .iter()
        .map(|&d| {
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .measures[MetricId::Dv01.as_str()]
        })
        .collect();

    // Assert - magnitude should decrease
    for window in dv01s.windows(2) {
        assert!(
            window[0].abs() >= window[1].abs(),
            "DV01 magnitude should decrease"
        );
    }
}

// Combined Metrics Tests

#[test]
fn test_all_metrics_pre_start() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.22);
    let as_of = date(2024, 12, 1);

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::Vega,
                MetricId::Dv01,
                MetricId::VarianceVega,
                MetricId::ExpectedVariance,
                MetricId::RealizedVariance,
                MetricId::VarianceNotional,
                MetricId::VarianceStrikeVol,
                MetricId::VarianceTimeToMaturity,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - all metrics should be present and finite
    assert!(result.measures.contains_key(MetricId::Vega.as_str()));
    assert!(result.measures.contains_key(MetricId::Dv01.as_str()));
    assert!(
        result
            .measures
            .contains_key(MetricId::VarianceVega.as_str())
    );
    assert!(
        result
            .measures
            .contains_key(MetricId::ExpectedVariance.as_str())
    );
    assert!(
        result
            .measures
            .contains_key(MetricId::RealizedVariance.as_str())
    );
    assert!(
        result
            .measures
            .contains_key(MetricId::VarianceNotional.as_str())
    );
    assert!(
        result
            .measures
            .contains_key(MetricId::VarianceStrikeVol.as_str())
    );
    assert!(
        result
            .measures
            .contains_key(MetricId::VarianceTimeToMaturity.as_str())
    );

    for (_, &value) in result.measures.iter() {
        assert!(value.is_finite(), "All metrics must be finite");
    }
}

#[test]
fn test_all_metrics_mid_period() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    let prices = price_series(&swap, CLOSE_UP_5);
    let ctx = add_series(
        add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.23),
        &prices,
    );
    let dates = swap.observation_dates().expect("observation schedule");
    let as_of = dates[dates.len() / 2];

    // Act
    let result = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::Vega,
                MetricId::Dv01,
                MetricId::VarianceVega,
                MetricId::ExpectedVariance,
                MetricId::RealizedVariance,
                MetricId::VarianceNotional,
                MetricId::VarianceStrikeVol,
                MetricId::VarianceTimeToMaturity,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - all metrics should be present, finite, and reasonable
    for (_, &value) in result.measures.iter() {
        assert!(value.is_finite(), "All metrics must be finite");
    }

    // Realized variance should be positive mid-period
    assert!(result.measures[MetricId::RealizedVariance.as_str()] >= 0.0);
}

/// Variance vega follows the observed sample count even when weekends
/// and holidays make it differ from elapsed calendar time.
#[test]
fn test_variance_vega_on_daily_schedule() {
    let swap = sample_swap(PayReceive::Receive);
    let as_of = swap.start_date + time::Duration::days(45);
    let ctx = add_unitless(base_context(), format!("{}_IMPL_VOL", UNDERLYING_ID), 0.25);
    let variance_vega = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::VarianceVega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures[MetricId::VarianceVega.as_str()];
    // 30 of 61 USNY daily returns observed. The reference is USD per
    // variance unit, discounted from February 16 with Hagan-West.
    let expected = 505018.043589414;
    assert!((variance_vega - expected).abs() <= LOOSE_EPSILON * expected);
    let weight = swap.realized_fraction_by_observations(as_of).unwrap();
    assert!((weight - 0.491803278688525).abs() < EPSILON);
    assert!((weight - 0.50561797752809).abs() > 1e-3); // Calendar weighting.
}
