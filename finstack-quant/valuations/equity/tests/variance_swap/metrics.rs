//! Comprehensive tests for variance swap metrics.

use super::common::*;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;

/// Metric tests that value after inception use a complete realized history.
fn base_context() -> MarketContext {
    add_series(
        super::common::base_context(),
        &price_series(DAILY_DATES, RISING_4900),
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
        .get_measures()
        .get(MetricId::VarianceNotional.as_str())
        .unwrap();

    // Assert
    assert_eq!(notional, 1_000_000.);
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
        .get_measures()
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
        .get_measures()
        .get(MetricId::VarianceTimeToMaturity.as_str())
        .unwrap();

    // Assert
    assert!(ttm > 0.0);
}

#[test]
fn test_time_to_maturity_at_maturity_is_zero() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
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
        .get_measures()
        .get(MetricId::VarianceTimeToMaturity.as_str())
        .unwrap();

    // Assert
    assert_eq!(ttm, 0.0);
}

#[test]
fn test_time_to_maturity_decreases_over_time() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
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
            swap.publication.as_of = d;
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::VarianceTimeToMaturity],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .get_measures()[MetricId::VarianceTimeToMaturity.as_str()]
        })
        .collect();

    // Assert
    for window in ttms.windows(2) {
        assert!(window[0] >= window[1], "TTM must decrease over time");
    }
}

// Realized and Expected Variance Metrics Tests

#[test]
fn test_realized_variance_before_start_is_unavailable() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let result = swap.price_with_metrics(
        &ctx,
        as_of,
        &[MetricId::RealizedVariance],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_err());
}

#[test]
fn test_realized_variance_matches_series_calculation() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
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
        .get_measures()
        .get(MetricId::RealizedVariance.as_str())
        .unwrap();

    // USNY through January 31, twenty log returns on 4900..5000, A=252.
    assert!((rv - 0.00025714283527400336).abs() < EPSILON);
}

#[test]
fn test_expected_variance_before_start_uses_implied_vol() {
    // Arrange
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
    let ctx = base_context_without_vol();
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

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
        .get_measures()
        .get(MetricId::ExpectedVariance.as_str())
        .unwrap();

    // Independent discrete lognormal reference on 61 USNY intervals
    // including the dated carry of the December-base discount fixture.
    assert!((ev - 0.04875678372420323).abs() < 1e-12);
}

#[test]
fn test_expected_variance_blends_realized_and_forward_mid_period() {
    let (swap, market, as_of) = weekly_case();
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ExpectedVariance, MetricId::VarianceVega],
            Default::default(),
        )
        .unwrap();
    // Seven of thirteen weekly returns complete. Six remain, including the
    // partial move from 5020 to 5000, with payment 40 days away at 2%.
    assert!(
        (result.get_measures()[MetricId::ExpectedVariance.as_str()] - 0.017710672063585613).abs()
            < EPSILON
    );
    assert!(
        (result.get_measures()[MetricId::VarianceVega.as_str()] - 460527.97817343625).abs()
            < LOOSE_EPSILON
    );
}

#[test]
fn annual_flat_quote_risk_includes_carry_and_discount_exactly_once() {
    use finstack_quant_valuations_core::metrics::{MetricAggregation, MetricBasis, ShockBasis};

    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.25);
    swap.maturity = date(2026, 1, 2);
    swap.settlement_date = swap.maturity;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;
    let as_of = swap.start_date;
    let market = add_series(constant_rate_market(as_of), &[(as_of, 5000.)]);
    // ACT/365F one year at flat 2%. Independent Black lognormal moments
    // with volatility 24%, 25%, 26% and zero rates 1.99%, 2%, 2.01%.
    for (side, pv, vega, variance_vega, dv01) in [
        (
            PayReceive::Receive,
            22178.526543992375,
            4956.3745915756135,
            980198.6733067553,
            -4.42330066426257,
        ),
        (
            PayReceive::Pay,
            -22178.526543992375,
            -4956.3745915756135,
            -980198.6733067553,
            4.42330066426257,
        ),
    ] {
        swap.side = side;
        let result = swap
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::VarianceVega,
                    MetricId::Vega,
                    MetricId::Dv01,
                    MetricId::BucketedDv01,
                ],
                Default::default(),
            )
            .unwrap();
        assert!((result.value.amount() - pv).abs() < LOOSE_EPSILON);
        for (id, target) in [
            (MetricId::Vega, vega),
            (MetricId::VarianceVega, variance_vega),
            (MetricId::Dv01, dv01),
            (MetricId::BucketedDv01, dv01),
        ] {
            let actual = result.get_measures()[id.as_str()];
            assert!(
                (actual - target).abs() < LOOSE_EPSILON,
                "{id:?} got {actual} vs {target}"
            );
        }
        assert!((result.get_measures()["bucketed_dv01::USD_OIS::1y"] - dv01).abs() < LOOSE_EPSILON);
    }
    // The curve also supplies forward carry. Both the parallel and bucket
    // reprices therefore measure direct curve risk, with no rates held fixed.
    for id in [MetricId::Dv01, MetricId::BucketedDv01] {
        assert_eq!(
            swap.family()
                .metrics()
                .metric_basis_in_market(&id, &swap, &market),
            Some(MetricBasis::new(
                MetricAggregation::NativeMoney,
                ShockBasis::DirectRate,
            ))
        );
    }
}

#[test]
fn surface_quote_risk_reflects_the_actual_strike_grid() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.maturity = date(2026, 1, 2);
    swap.settlement_date = swap.maturity;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;
    let as_of = swap.start_date;
    let market = add_series(
        with_flat_surface(constant_rate_market(as_of), 0.20),
        &[(as_of, 5000.)],
    );
    // Offline Black prices from erfc at 19%, 20%, 21% on the forward-split
    // refined strike mesh over the seven quotes, plus both flat wings from
    // truncated lognormal moments.
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega, MetricId::VarianceVega],
            Default::default(),
        )
        .unwrap();
    assert!((result.value.amount() - 99.8403069728576).abs() < LOOSE_EPSILON);
    assert!(
        (result.get_measures()[MetricId::Vega.as_str()] - 3930.2767128801643).abs() < LOOSE_EPSILON
    );
    assert!(
        (result.get_measures()[MetricId::VarianceVega.as_str()] - 980198.6733067553).abs()
            < LOOSE_EPSILON
    );
}

#[test]
fn test_vega_sign_matches_swap_side() {
    // Arrange
    let receive = sample_swap(PayReceive::Receive);
    let pay = sample_swap(PayReceive::Pay);
    let ctx = with_flat_surface(base_context(), 0.25);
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
        .get_measures()[MetricId::Vega.as_str()];
    let vega_pay = pay
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()[MetricId::Vega.as_str()];

    // Assert
    assert!(vega_receive > 0.0);
    assert!(vega_pay < 0.0);
}

#[test]
fn test_vega_decreases_as_maturity_approaches() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let ctx = with_flat_surface(base_context(), 0.25);
    let dates = swap.observation_dates().expect("observation schedule");

    // Act
    let vegas: Vec<f64> = dates
        .iter()
        .map(|&d| {
            swap.publication.as_of = d;
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::Vega],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .get_measures()[MetricId::Vega.as_str()]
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
fn test_dv01_at_maturity_is_zero() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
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
    let dv01 = *result.get_measures().get(MetricId::Dv01.as_str()).unwrap();

    // Assert
    assert_eq!(dv01, 0.0);
}

#[test]
fn test_dv01_decreases_as_maturity_approaches() {
    // Arrange
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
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
            swap.publication.as_of = d;
            swap.price_with_metrics(
                &ctx,
                d,
                &[MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap()
            .get_measures()[MetricId::Dv01.as_str()]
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
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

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
                MetricId::VarianceNotional,
                MetricId::VarianceStrikeVol,
                MetricId::VarianceTimeToMaturity,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - available pre-start metrics should be present and finite
    assert!(result.get_measures().contains_key(MetricId::Vega.as_str()));
    assert!(result.get_measures().contains_key(MetricId::Dv01.as_str()));
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::VarianceVega.as_str())
    );
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::ExpectedVariance.as_str())
    );
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::VarianceNotional.as_str())
    );
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::VarianceStrikeVol.as_str())
    );
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::VarianceTimeToMaturity.as_str())
    );

    for (_, &value) in result.get_measures().iter() {
        assert!(value.is_finite(), "All metrics must be finite");
    }

    // Realized variance is unavailable before the swap accrues a completed return.
    assert!(
        swap.price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealizedVariance],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err()
    );
}

#[test]
fn test_all_metrics_mid_period() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, CLOSE_UP_5);
    let ctx = add_series(with_flat_surface(base_context(), 0.23), &prices);
    let dates = swap.observation_dates().expect("observation schedule");
    let as_of = dates[dates.len() / 2];
    swap.publication.as_of = as_of;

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
    for (_, &value) in result.get_measures().iter() {
        assert!(value.is_finite(), "All metrics must be finite");
    }

    // Realized variance should be positive mid-period
    assert!(result.get_measures()[MetricId::RealizedVariance.as_str()] >= 0.0);
}

#[test]
fn daily_variance_vega_uses_return_count() {
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.25);
    let as_of = date(2025, 1, 31);
    swap.publication.as_of = as_of;
    let market = add_series(
        constant_rate_market(as_of),
        &price_series(DAILY_DATES, RISING_4900),
    );
    // 41 of 61 intervals pending, 60 days to payment at flat two percent.
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::VarianceVega],
            Default::default(),
        )
        .unwrap();
    assert!(
        (result.get_measures()[MetricId::VarianceVega.as_str()] - 669925.029784555).abs()
            < LOOSE_EPSILON
    );
}

#[test]
fn fixed_equity_settlement_retains_discount_risk_only() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut swap = sample_swap(PayReceive::Receive);
    let today = swap.maturity;
    swap.publication.as_of = today;
    swap.settlement_date = date(2026, 4, 1);
    let discount = DiscountCurve::builder(DISC_ID)
        .base_date(today)
        .day_count(DayCount::Act365F)
        .knots([(0., 1.), (1., 0.99)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = add_series(
        MarketContext::new().insert(discount).unwrap(),
        &price_series(DAILY_DATES, CLOSE_UP_3),
    );
    // 61 USNY +3 log returns. USD -39912.48312041929 fixed for
    // payment in one year, factor .99, centered discount bumps of 1bp.
    let result = swap
        .price_with_metrics(
            &market,
            today,
            &[
                MetricId::ExpectedVariance,
                MetricId::Vega,
                MetricId::VarianceVega,
                MetricId::Dv01,
                MetricId::BucketedDv01,
            ],
            Default::default(),
        )
        .unwrap();
    assert!((result.value.amount() + 39513.358289215095).abs() < 1e-7);
    let export =
        finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows(
            &swap,
            &market,
            "2025-04-01",
            "discounting",
        )
        .unwrap();
    assert_eq!(export.flows.len(), 1);
    let row = &export.flows[0];
    assert_eq!(
        row.kind,
        finstack_quant_core::cashflow::CFKind::DerivativeSettlement
    );
    assert!((row.amount + 39912.48312041929).abs() < 1e-7);
    assert!((row.discount_factor.expect("discount factor") - 0.99).abs() < 1e-15);
    assert!((row.pv + 39513.358289215095).abs() < 1e-7);
    assert!((export.total_pv + 39513.358289215095).abs() < 1e-7);
    assert_eq!(row.settlement_source.as_ref().unwrap().id, swap.id.as_str());
    assert!(
        (result.get_measures()[MetricId::ExpectedVariance.as_str()] - 0.00008751687958070907).abs()
            < 1e-15
    );
    assert_eq!(result.get_measures()[MetricId::VarianceVega.as_str()], 0.);
    assert_eq!(result.get_measures()[MetricId::Vega.as_str()], 0.);
    for key in ["dv01", "bucketed_dv01", "bucketed_dv01::USD_OIS::1y"] {
        let actual = result.get_measures()[key];
        assert!(
            (actual - 3.9513358355079506).abs() < 1e-8,
            "{key} got {actual}"
        );
    }
}
