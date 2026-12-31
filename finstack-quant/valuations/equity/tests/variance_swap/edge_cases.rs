//! Edge case and boundary condition tests for variance swaps.

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;

// Extreme Market Conditions

#[test]
fn test_valuation_with_extreme_high_volatility() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(add_series(base_context(), &[(swap.start_date, 5000.)]), 2.0); // 200% vol
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
    assert!(pv.amount() > 0.0); // Receive side profits from high vol
}

#[test]
fn test_valuation_with_near_zero_volatility() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.01,
    ); // 1% vol
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
    assert!(pv.amount() < 0.0); // Receive side loses when vol below strike
}

#[test]
fn test_valuation_with_extreme_price_moves() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, JUMPS);
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
}

#[test]
fn test_valuation_with_negative_rates() {
    // Arrange
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.20);
    // Use earlier base date to allow pre-start valuation
    let curve_base = date(2024, 12, 1);
    swap.publication.as_of = curve_base;
    let disc_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder(DISC_ID)
            .base_date(curve_base)
            .knots([
                (0.0, 1.0),
                (0.25, 1.005), // Negative rates => DF > 1
                (0.5, 1.01),
                (1.0, 1.02),
            ])
            // Increasing DFs for negative rates
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear) // MonotoneConvex doesn't work for increasing DFs
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let ctx = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_price(
            UNDERLYING_ID,
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(5_000.0)
                .expect("valid scalar"),
        )
        .insert_price(
            format!("{}-DIVYIELD", UNDERLYING_ID),
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(0.0)
                .expect("valid scalar"),
        );
    let as_of = curve_base;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

// Extreme Notionals and Strike Values

#[test]
fn test_valuation_with_very_large_notional() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.notional = Money::new(1e12, Currency::USD).expect("valid money fixture"); // $1 trillion
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );
    let as_of = swap.start_date;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

#[test]
fn test_valuation_with_very_small_notional() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.notional = Money::new(1.0, Currency::USD).expect("valid money fixture"); // $1
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );
    let as_of = swap.start_date;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
    assert!(pv.amount().abs() < 1.0); // Small notional => small PV
}

#[test]
fn test_valuation_with_very_high_strike_variance() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.strike_variance = 4.0; // 200% vol strike
    let ctx = with_flat_surface(add_series(base_context(), &[(swap.start_date, 5000.)]), 0.5); // 50% vol
    let as_of = swap.start_date;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
    assert!(pv.amount() < 0.0); // Market vol far below strike
}

#[test]
fn test_valuation_with_very_low_strike_variance() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.strike_variance = 0.0001; // ~1% vol strike
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.20,
    );
    let as_of = swap.start_date;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    assert!(pv.amount().is_finite());
    assert!(pv.amount() > 0.0); // Market vol far above strike
}

// Edge Cases in Time

#[test]
fn test_valuation_with_very_short_tenor() {
    // Arrange
    let start = date(2025, 1, 2);
    let end = date(2025, 1, 9); // 1 week
    let mut swap = sample_swap(PayReceive::Receive);
    swap.start_date = start;
    swap.maturity = end;
    swap.settlement_date = end;
    swap.observation_frequency = Tenor::daily();
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );

    // Act
    let pv = swap.value(&ctx, start);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

#[test]
fn test_valuation_with_very_long_tenor() {
    // Arrange
    let start = date(2025, 1, 2);
    let end = date(2035, 1, 2); // 10 years
    let mut swap = sample_swap(PayReceive::Receive);
    swap.start_date = start;
    swap.maturity = end;
    swap.settlement_date = end;
    swap.observation_frequency = Tenor::monthly();
    swap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.22);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );

    // Act
    let pv = swap.value(&ctx, start);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

#[test]
fn test_valuation_on_exact_start_date() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );

    // Act
    let pv = swap.value(&ctx, swap.start_date);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

#[test]
fn test_valuation_one_day_before_maturity() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);
    let as_of = swap.maturity - time::Duration::days(1);
    let mut swap = swap;
    swap.publication.as_of = as_of;

    // Act
    let pv = swap.value(&ctx, as_of);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

// Observation Tenor Edge Cases

#[test]
fn test_valuation_with_single_observation() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    // Set maturity very close to start for minimal observations
    swap.maturity = swap.start_date + time::Duration::days(1);
    swap.observation_frequency = Tenor::daily();
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );

    // Act
    let pv = swap.value(&ctx, swap.start_date);

    // Assert
    assert!(pv.is_ok());
    assert!(pv.unwrap().amount().is_finite());
}

// Missing or Incomplete Data

#[test]
fn test_valuation_with_missing_discount_curve_fails_gracefully() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = MarketContext::new().insert_price(
        UNDERLYING_ID,
        finstack_quant_core::market_data::scalars::MarketScalar::unitless(5_000.0)
            .expect("valid scalar"),
    );
    let as_of = swap.start_date;
    let ctx = add_series(ctx, &[(as_of, 5000.)]);

    // Act
    let result = swap.value(&ctx, as_of);

    // Assert - should return error, not panic
    assert!(result.is_err());
}

#[test]
fn test_metrics_with_missing_implied_vol_returns_error() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context_without_vol();
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let result = swap.price_with_metrics(
        &ctx,
        as_of,
        &[MetricId::ExpectedVariance],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_err());
}

// Currency Edge Cases

#[test]
fn test_valuation_preserves_currency() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.notional = Money::new(DEFAULT_NOTIONAL, Currency::EUR).expect("valid money fixture");
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );
    let as_of = swap.start_date;

    // Act
    let pv = swap.value(&ctx, as_of).unwrap();

    // Assert
    assert_eq!(pv.currency(), Currency::EUR);
}

#[test]
fn test_payoff_preserves_currency_across_calculations() {
    // Arrange
    let currencies = vec![Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];

    for ccy in currencies {
        let mut swap = sample_swap(PayReceive::Receive);
        swap.notional = Money::new(DEFAULT_NOTIONAL, ccy).expect("valid money fixture");
        let realized_var = 0.06;

        // Act
        let payoff = swap.payoff(realized_var).expect("valid variance payoff");

        // Assert
        assert_eq!(payoff.currency(), ccy);
    }
}

// Numerical Stability

#[test]
fn test_valuation_is_stable_under_repeated_calculations() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );
    let as_of = swap.start_date;

    // Act - compute multiple times
    let pv1 = swap.value(&ctx, as_of).unwrap().amount();
    let pv2 = swap.value(&ctx, as_of).unwrap().amount();
    let pv3 = swap.value(&ctx, as_of).unwrap().amount();

    // Assert - should be exactly the same (deterministic)
    assert_eq!(pv1, pv2);
    assert_eq!(pv2, pv3);
}

#[test]
fn test_metrics_are_stable_under_repeated_calculations() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.22,
    );
    let as_of = swap.start_date;

    // Act
    let result1 = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result2 = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Vega, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    assert_eq!(
        result1.get_measures()[MetricId::Vega.as_str()],
        result2.get_measures()[MetricId::Vega.as_str()]
    );
    assert_eq!(
        result1.get_measures()[MetricId::Dv01.as_str()],
        result2.get_measures()[MetricId::Dv01.as_str()]
    );
}

#[test]
fn test_payoff_is_linear_in_variance_difference() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    // Contractual USD amounts for USD 1m notional and a 4% variance strike.
    for (variance, expected) in [
        (0.05, 10_000.),
        (0.06, 20_000.),
        (0.07, 30_000.),
        (0.08, 40_000.),
    ] {
        let payoff = swap.payoff(variance).expect("valid variance payoff");
        assert_eq!(payoff.currency(), Currency::USD);
        assert!((payoff.amount() - expected).abs() < EPSILON);
    }
}

// As-Of Date Validation Tests

#[test]
fn test_valuation_fails_when_as_of_before_discount_curve_base() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    // Try to value before the discount curve base date (2024-12-01)
    let as_of = date(2024, 11, 30);
    swap.publication.as_of = as_of;

    // Act
    let result = swap.value(&ctx, as_of);

    // Assert - should return validation error
    assert!(result.is_err());
    let err_msg = format!("{:?}", result.unwrap_err());
    assert!(err_msg.contains("Validation"));
    assert!(err_msg.contains("base date"));
}

#[test]
fn test_price_with_metrics_fails_when_as_of_before_discount_curve_base() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 11, 30);
    swap.publication.as_of = as_of;

    // Act
    let result = swap.price_with_metrics(
        &ctx,
        as_of,
        &[MetricId::Vega],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_err());
    // The date-alignment failure is a validation error and must keep that
    // kind through the pricer boundary (host bindings map it to `ValueError`).
    let err_msg = format!("{:?}", result.unwrap_err());
    assert!(err_msg.contains("InvalidInput"), "got: {err_msg}");
}

#[test]
fn test_valuation_succeeds_when_as_of_equals_discount_curve_base() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 12, 1); // Equals discount curve base date
    swap.publication.as_of = as_of;

    // Act
    let result = swap.value(&ctx, as_of);

    // Assert
    assert!(result.is_ok());
    assert!(result.unwrap().amount().is_finite());
}

// CashflowProvider Tests

#[test]
fn contingent_cash_is_unavailable_even_with_a_forecast() {
    use finstack_quant_cashflows::CashflowProvider;
    let swap = sample_swap(PayReceive::Receive);
    let ctx = add_series(base_context(), &[(swap.start_date, 5000.)]);
    assert!(swap.value(&ctx, swap.start_date).is_ok());
    assert!(swap.cashflow_schedule(&ctx, swap.start_date).is_err());
    assert!(
        swap.get_settlements(&ctx, swap.start_date, swap.start_date, true)
            .is_err()
    );
}

#[test]
fn fixed_cash_preserves_currency_side_and_observation_authority() {
    use finstack_quant_cashflows::CashflowProvider;
    let mut swap = sample_swap(PayReceive::Pay);
    swap.notional = Money::new(DEFAULT_NOTIONAL, Currency::EUR).unwrap();
    swap.publication.as_of = swap.maturity;
    swap.settlement_date = date(2025, 4, 3);
    let ctx = add_series(MarketContext::new(), &price_series(DAILY_DATES, CLOSE_UP_3));
    let schedule = swap.cashflow_schedule(&ctx, swap.maturity).unwrap();
    assert!(schedule.get_opening().is_none());
    assert_eq!(schedule.get_flows().len(), 1);
    let flow = &schedule.get_flows()[0];
    assert_eq!(
        flow.get_kind(),
        finstack_quant_core::cashflow::CFKind::DerivativeSettlement
    );
    let provenance = flow.get_settlement_source().unwrap();
    assert_eq!(provenance.id, swap.id.as_str());
    assert_eq!(provenance.cutoff, swap.maturity);
    assert_eq!(provenance.authority, swap.publication.authority());
    let flows = swap
        .get_settlements(&ctx, swap.maturity, swap.maturity, true)
        .unwrap();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].0, date(2025, 4, 3));
    assert_eq!(flows[0].1.currency(), Currency::EUR);
    // 61 log returns on the +3 close fixture, payer side.
    assert!((flows[0].1.amount() - 39912.48312041929).abs() < LOOSE_EPSILON);
}

#[test]
fn residual_cash_and_discharge_need_evidence_in_the_settlement_currency() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    let mut swap = sample_swap(PayReceive::Receive);
    swap.notional = Money::from((1_000_000_i64, Currency::EUR));
    swap.publication.as_of = swap.maturity;
    let terms = date(2025, 4, 3);
    let market = add_series(MarketContext::new(), &price_series(DAILY_DATES, CLOSE_UP_3));
    swap.payment = VariancePayment::Residual {
        amount: Money::from((-1500_i64, Currency::EUR)),
        due: terms,
    };
    let amount = swap.value(&market, terms).unwrap();
    assert_eq!(amount, Money::from((-1500_i64, Currency::EUR)));
    assert!(swap.value(&market, date(2025, 4, 4)).is_err());
    assert!(swap.value(&MarketContext::new(), terms).is_err());
    assert_eq!(
        swap.get_settlements(&market, terms, terms, true).unwrap(),
        [(terms, Money::from((-1500_i64, Currency::EUR)))]
    );
    swap.payment = VariancePayment::Discharged { date: terms };
    let cleared = swap.cashflow_schedule(&market, terms).unwrap();
    assert!(cleared.get_flows().is_empty());
    assert_eq!(
        cleared.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(cleared.get_opening().is_none());
    assert_eq!(
        swap.value(&market, terms).unwrap(),
        Money::zero(Currency::EUR)
    );
}
