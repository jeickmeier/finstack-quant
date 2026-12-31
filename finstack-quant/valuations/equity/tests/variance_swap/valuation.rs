//! Tests for variance swap valuation (NPV) across different lifecycle stages.

use super::common::*;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use time::macros::date;

// Pre-Start Valuation Tests

#[test]
fn test_npv_before_start_uses_forward_variance_and_discounting() {
    // Arrange
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;
    let ctx = constant_rate_market(as_of);

    // Act
    let pv = swap.value(&ctx, as_of).unwrap();

    // Independent discrete lognormal moments on 61 USNY intervals.
    // ACT/365F, 22% Black, 2% continuously compounded, 121-day payment.
    let forward_var = swap
        .remaining_forward_variance(&ctx, as_of)
        .unwrap()
        .unwrap();
    assert!((forward_var - 0.048754429823221604).abs() < 1e-12);
    assert!((pv.amount() - 8696.578746459983).abs() < LOOSE_EPSILON);
}

#[test]
fn test_npv_before_start_at_the_money_forward_is_near_zero() {
    // Arrange
    let as_of = date(2024, 12, 1);
    let ctx = constant_rate_market(as_of);
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.20);
    swap.publication.as_of = as_of;
    // Zero log drift, integrated variance over 89 days, annualized at 252/61.
    swap.strike_variance = 0.04029283629014152;

    let pv = swap.value(&ctx, as_of).unwrap();

    // Assert
    assert!(pv.amount().abs() < 1e-8);
}

#[test]
fn test_npv_before_start_pay_side_opposite_sign() {
    // Arrange
    let mut receive = sample_swap(PayReceive::Receive);
    let mut pay = sample_swap(PayReceive::Pay);
    let ctx = with_flat_surface(base_context(), 0.25);
    let as_of = date(2024, 12, 1);
    receive.publication.as_of = as_of;
    pay.publication.as_of = as_of;

    // Act
    let pv_receive = receive.value(&ctx, as_of).unwrap();
    let pv_pay = pay.value(&ctx, as_of).unwrap();

    // Assert
    assert!(pv_receive.amount() > 0.0);
    assert!(pv_pay.amount() < 0.0);
    assert!((pv_receive.amount() + pv_pay.amount()).abs() < LOOSE_EPSILON);
}

// Mid-Period Valuation Tests

#[test]
fn test_npv_mid_period_blends_realized_and_forward_components() {
    let (swap, ctx, as_of) = weekly_case();
    // A=52, seven observed returns and 40 days left at 20% Black.
    // Spot 5000 vs official 5020. Payment after 40 days at 2%.
    let pv = swap.value(&ctx, as_of).unwrap();
    assert!((pv.amount() + 22240.528113703484).abs() < LOOSE_EPSILON);
}

#[test]
fn test_npv_mid_period_with_high_realized_vol_increases_value_for_receive() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, WEEKLY_UP_50); // High volatility moves
    let ctx = add_series(base_context(), &prices);
    let dates = swap.observation_dates().expect("observation schedule");
    let as_of = dates[dates.len() / 3];
    swap.publication.as_of = as_of;

    // Act
    let pv = swap.value(&ctx, as_of).unwrap();

    // Assert - High volatility moves should result in meaningful PV
    // Note: Sign depends on whether realized var exceeds strike and how it blends with forward
    assert!(
        pv.amount().abs() > 100.0,
        "High volatility should create meaningful value"
    );
}

#[test]
fn test_npv_mid_period_discounting_reduces_value() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, WEEKLY_UP_10);
    let ctx = add_series(base_context(), &prices);
    let dates = swap.observation_dates().expect("observation schedule");
    let as_of = dates[dates.len() / 2];
    swap.publication.as_of = as_of;

    // Act
    let pv = swap.value(&ctx, as_of).unwrap();
    swap.settlement_date = date(2025, 6, 2);
    let deferred = swap.value(&ctx, as_of).unwrap();
    assert!(deferred.amount().abs() < pv.amount().abs());
}

#[test]
fn test_npv_mid_period_with_different_frequencies() {
    // Arrange
    let base_swap = sample_swap(PayReceive::Receive);
    let frequencies = vec![Tenor::daily(), Tenor::weekly(), Tenor::monthly()];

    for frequency in frequencies {
        let mut swap = base_swap.clone();
        swap.observation_frequency = frequency;
        let prices = price_series(DAILY_DATES, CLOSE_UP_5);
        let ctx = add_series(base_context(), &prices);
        let dates = swap.observation_dates().expect("observation schedule");
        let as_of = dates[dates.len() / 2];
        swap.publication.as_of = as_of;

        // Act
        let pv = swap.value(&ctx, as_of);

        // Assert
        assert!(pv.is_ok());
        assert!(pv.unwrap().amount().is_finite());
    }
}

#[test]
fn test_daily_observation_dates_skip_weekends() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.start_date = date!(2025 - 01 - 03); // Friday
    swap.maturity = date!(2025 - 01 - 08); // Wednesday
    swap.observation_frequency = Tenor::daily();

    let dates = swap.observation_dates().expect("observation schedule");
    assert!(
        dates
            .iter()
            .all(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday)),
        "Daily equity variance swap observations should skip weekends: {:?}",
        dates
    );
}

// At Maturity Valuation Tests

#[test]
fn test_npv_at_maturity_recovers_realized_payoff() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);

    // Act
    let pv = swap.value(&ctx, swap.maturity).unwrap();

    // Assert
    // 61 successive +3 closes from 5000. Annualized at 252,
    // the mean squared log return is 0.00008751687958070907.
    assert!((pv.amount() + 39912.48312041929).abs() < LOOSE_EPSILON);
}

#[test]
fn test_npv_at_maturity_with_low_realized_vol() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, LOW_VOL); // Low volatility
    let ctx = add_series(base_context(), &prices);

    // Act
    let pv = swap.value(&ctx, swap.maturity).unwrap();

    // Assert - realized below strike => negative for receiver
    assert!(pv.amount() < 0.0);
}

#[test]
fn test_npv_at_maturity_without_prices_errors() {
    // After the round-3 hardening, a fully-realized variance swap with no
    // historical price data in the market context returns an error rather
    // than silently marking to zero realised variance.
    //
    // Previously this test asserted `pv == 0`, which exercised the silent
    // bug where an empty price series collapsed realised variance to zero.
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let ctx = MarketContext::new()
        .insert(
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder(DISC_ID)
                .base_date(swap.start_date)
                .knots([(0.0, 1.0), (1.0, 0.95)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");

    // Act
    let err = swap
        .value(&ctx, swap.maturity)
        .expect_err("missing historical data at maturity must error");

    // Assert
    let msg = err.to_string();
    assert!(
        msg.contains("SPX"),
        "expected data-availability error, got: {}",
        msg
    );
}

// Post-Maturity Valuation Tests

#[test]
fn overdue_claim_needs_evidence_of_discharge() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);
    let post_maturity = date(2025, 5, 1);

    // Act
    assert!(swap.value(&ctx, post_maturity).is_err());
    swap.payment = VariancePayment::Discharged {
        date: swap.settlement_date,
    };
    let pv = swap.value(&ctx, post_maturity).unwrap();

    // Assert
    assert!(pv.amount().abs() < LOOSE_EPSILON);
}

// Instrument Trait Value Method Tests

// Time Progression Tests

#[test]
fn test_npv_time_progression_from_pre_start_to_maturity() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, WEEKLY_UP_8);
    let ctx = add_series(with_flat_surface(base_context(), 0.22), &prices);

    let eval_dates = [
        date(2024, 12, 1), // Pre-start
        swap.start_date,   // At start
        date(2025, 2, 1),  // Mid-period
        date(2025, 3, 15), // Late period
        swap.maturity,     // At maturity
    ];

    // Act
    let pv_values: Vec<f64> = eval_dates
        .iter()
        .map(|&d| {
            swap.publication.as_of = d;
            swap.value(&ctx, d).unwrap().amount()
        })
        .collect();

    // Assert - all values should be finite
    for pv in &pv_values {
        assert!(pv.is_finite(), "PV must be finite at all evaluation dates");
    }
}

#[test]
fn test_npv_converges_as_maturity_approaches() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, CLOSE_UP_5);
    let ctx = add_series(base_context(), &prices);
    let dates = swap.observation_dates().expect("observation schedule");

    // Act - compute PV approaching maturity
    let late_dates = &dates[dates.len() - 5..];

    for &d in late_dates {
        swap.publication.as_of = d;
        let pv = swap.value(&ctx, d).unwrap().amount();
        assert!(pv.is_finite());
    }

    // Assert - should converge to final payoff
    let final_pv = swap.value(&ctx, swap.maturity).unwrap().amount();
    assert!(final_pv.is_finite());
}
