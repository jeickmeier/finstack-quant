//! Tests for variance calculations (realized, forward, expected).

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;

#[test]
fn first_ohlc_bar_contributes_to_realized_and_seasoned_variance() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

    let as_of = date(2025, 1, 6);
    let mut swap = VarianceSwap::example().unwrap();
    swap.start_date = as_of;
    swap.maturity = date(2025, 1, 13);
    swap.settlement_date = swap.maturity;
    swap.publication.as_of = as_of;
    swap.open_series_id = Some("O".into());
    swap.high_series_id = Some("H".into());
    swap.low_series_id = Some("L".into());
    swap.close_series_id = Some("C".into());
    swap.instrument_pricing_overrides = swap
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);

    let curve = finstack_quant_core::market_data::term_structures::DiscountCurve::builder(
        swap.discount_curve_id.clone(),
    )
    .base_date(as_of)
    .knots([(0.0, 1.0), (1.0, 0.951229424500714)])
    .day_count(finstack_quant_core::dates::DayCount::Act365F)
    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
    .build()
    .unwrap();
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    for (id, value) in [("O", 100.0), ("H", 101.0), ("L", 99.0), ("C", 100.0)] {
        market = market.insert_series(
            ScalarTimeSeries::new(
                id,
                vec![(as_of, value)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .unwrap()
            .with_authority(swap.publication.authority())
            .unwrap(),
        );
    }
    // Offline annualized single-bar estimates. O=C=100, H=101, L=99, A=252.
    for (method, expected_realized) in [
        (RealizedVarMethod::Parkinson, 0.03635833894390461),
        (RealizedVarMethod::GarmanKlass, 0.050403360257620676),
        (RealizedVarMethod::RogersSatchell, 0.05040462038363276),
    ] {
        swap.realized_var_method = method;
        let realized = swap
            .partial_realized_variance(&market, as_of)
            .unwrap()
            .expect("single bar realized");
        assert!((realized - expected_realized).abs() < 1e-12);
        let weight = swap
            .realized_fraction_by_observations(&market, as_of)
            .unwrap();
        assert!((weight - 0.16666666666666666).abs() < 1e-12);
        let forecast_err = swap
            .seasoned_expected_variance(&market, as_of)
            .expect_err("OHLC pre-settlement forecast is unsupported");
        assert!(forecast_err.to_string().contains("close_to_close"));
        let pv_err = swap
            .value(&market, as_of)
            .expect_err("OHLC pre-settlement PV is unsupported");
        assert!(pv_err.to_string().contains("close_to_close"));
        let mut prior = swap.clone();
        prior.publication.as_of = as_of - time::Duration::days(1);
        assert!(
            prior
                .partial_realized_variance(&MarketContext::new(), as_of - time::Duration::days(1))
                .unwrap()
                .is_none()
        );
        assert!(
            swap.partial_realized_variance(&MarketContext::new(), as_of)
                .is_err()
        );
    }
}

// Historical Prices Tests

#[test]
fn test_get_historical_prices_prefers_time_series_over_spot() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, RISING_4900);
    let ctx = add_series(base_context(), &prices);

    // Act
    let extracted = swap.get_historical_prices(&ctx, swap.maturity).unwrap();

    // Assert
    assert_eq!(extracted.as_slice(), RISING_4900);
}

#[test]
fn test_get_historical_prices_rejects_spot_only_for_seasoned_swap() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let ctx = base_context(); // No series, just spot

    // Act
    let err = swap
        .get_historical_prices(&ctx, swap.maturity)
        .expect_err("seasoned swap must not synthesize history from spot");

    // Assert
    assert!(err.to_string().contains("SPX"));
}

#[test]
fn test_get_historical_prices_errors_when_past_observations_lack_data() {
    // Arrange: market with no series and no spot; valuing at maturity so
    // the swap has accrued past observations.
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
    let err = swap.get_historical_prices(&ctx, swap.maturity).expect_err(
        "missing historical data must error, not silently mark to zero realised variance",
    );

    // Assert
    let msg = err.to_string();
    assert!(
        msg.contains("SPX"),
        "expected explicit data-availability error, got: {}",
        msg
    );
}

#[test]
fn test_get_historical_prices_returns_empty_before_swap_starts() {
    // Arrange: market with no series and no spot, but valuing BEFORE the
    // swap starts so there are no past observations.
    let mut swap = sample_swap(PayReceive::Receive);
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

    // Act: as_of one day before start_date — no past observations expected
    let pre_start = swap.start_date - time::Duration::days(1);
    swap.publication.as_of = pre_start;
    let extracted = swap.get_historical_prices(&ctx, pre_start).unwrap();

    // Assert
    assert!(extracted.is_empty());
}

#[test]
fn test_get_historical_prices_filters_by_as_of_date() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, CLOSE_UP_2);
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let extracted = swap.get_historical_prices(&ctx, as_of).unwrap();

    // Assert
    assert_eq!(extracted.len(), 21);
}

// Realized Variance Tests

#[test]
fn test_partial_realized_variance_before_start_is_none() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let ctx = base_context();
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let realized = swap.partial_realized_variance(&ctx, as_of).unwrap();

    // Assert
    assert!(realized.is_none());
}

#[test]
fn test_partial_realized_variance_with_insufficient_prices_is_none() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = add_series(base_context(), &[(swap.start_date, 5000.)]);
    let as_of = swap.start_date;

    // Act
    let realized = swap.partial_realized_variance(&ctx, as_of).unwrap();

    // Assert
    assert!(realized.is_none());
}

#[test]
fn daily_realized_variance_uses_twenty_usny_returns() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, CLOSE_UP_2);
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let realized = swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();

    // 20 USNY returns on 5000..5040 in steps of two, A=252.
    assert!((realized - 0.000039999999470888316).abs() < EPSILON);
}

#[test]
fn test_partial_realized_variance_uses_contract_annualization() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.trading_days_per_year = 260.0;
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let realized = swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();

    // Same 20 USNY returns on 5000..5060 in steps of three, A=260.
    assert!((realized - 0.00009249011583514356).abs() < EPSILON);
}

#[test]
fn test_partial_realized_variance_is_always_non_negative() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, DECLINING); // Declining prices
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 15);

    // Act
    let realized = swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();

    // Assert
    assert!(realized >= 0.0, "Variance must be non-negative");
}

// Forward Variance Tests

#[test]
fn test_remaining_forward_variance_requires_market_volatility() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = add_series(base_context_without_vol(), &[(swap.start_date, 5000.)]);

    // Act
    let result = swap.remaining_forward_variance(&ctx, swap.start_date);

    // Assert
    assert!(result.is_err());
}

#[test]
fn test_remaining_forward_variance_uses_implied_vol_when_present() {
    // Arrange
    let swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.22);
    let ctx = add_series(base_context_without_vol(), &[(swap.start_date, 5000.)]);

    // Act
    let forward = swap
        .remaining_forward_variance(&ctx, swap.start_date)
        .unwrap()
        .expect("pending intervals");

    // Assert: 61 USNY intervals over 89/365 ACT/365F years with A=252 and carry convexity
    let expected = 0.04875678372420323;
    assert!(
        (forward - expected).abs() < 1e-12,
        "got {forward} vs {expected}"
    );
    assert!((forward - 0.0484).abs() > 1e-4);
}

#[test]
fn test_remaining_forward_variance_uses_surface_when_available() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    let surface = sample_surface();
    let ctx = add_unitless(
        add_surface(base_context(), surface),
        format!("{}-DIVYIELD", UNDERLYING_ID),
        0.01,
    );
    let as_of = date(2024, 12, 1);
    swap.publication.as_of = as_of;

    // Act
    let forward = swap
        .remaining_forward_variance(&ctx, as_of)
        .unwrap()
        .expect("pending intervals");

    assert!(forward > 0.0);
    assert!(forward.is_finite());
}

#[test]
fn test_remaining_forward_variance_is_always_positive() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let ctx = with_flat_surface(
        add_series(base_context(), &[(swap.start_date, 5000.)]),
        0.15,
    );

    // Act
    let forward = swap
        .remaining_forward_variance(&ctx, swap.start_date)
        .unwrap()
        .expect("pending intervals");

    // Assert
    assert!(forward > 0.0);
}

// Expected Variance Tests

#[test]
fn test_expected_variance_at_maturity_equals_realized() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.publication.as_of = swap.maturity;
    let prices = price_series(DAILY_DATES, CLOSE_UP_2);
    let ctx = add_series(base_context(), &prices);

    // Act
    let realized = swap
        .partial_realized_variance(&ctx, swap.maturity)
        .unwrap()
        .expect("completed returns");

    // Assert
    // 61 close-to-close returns on the daily +2 panel.
    assert!((realized - 0.00003935962463403298).abs() < EPSILON);
    let expected = swap
        .seasoned_expected_variance(&ctx, swap.maturity)
        .unwrap();
    assert!((expected - 0.00003935962463403298).abs() < EPSILON);
}

#[test]
fn test_expected_variance_mid_period_is_weighted_blend() {
    let (swap, ctx, as_of) = weekly_case();
    // Seven completed weekly squares and six pending, including a five-day
    // stub. The first outstanding move starts at 5020, spot is 5000.
    let realized = swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();
    let forward = swap
        .remaining_forward_variance(&ctx, as_of)
        .unwrap()
        .unwrap();
    let whole = swap.seasoned_expected_variance(&ctx, as_of).unwrap();
    assert!((realized - 0.0002092638841008638).abs() < EPSILON);
    assert!((forward - 0.03812898160631782).abs() < EPSILON);
    assert!((whole - 0.017710672063585613).abs() < EPSILON);
}

#[test]
fn test_expected_variance_transitions_smoothly() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let prices = price_series(WEEKLY_DATES, CLOSE_UP_5);
    let ctx = add_series(base_context(), &prices);
    let dates = swap.observation_dates().expect("observation schedule");

    // Act - compute at multiple points
    let mut prev_weight = 0.0;
    for &d in dates.iter().take(dates.len() - 1).skip(1) {
        swap.publication.as_of = d;
        let weight = swap.realized_fraction_by_observations(&ctx, d).unwrap();
        assert!(weight >= prev_weight, "Weight must increase over time");
        prev_weight = weight;
    }
}

// OHLC Estimator Routing Tests

/// Build OHLC series named `SPX-OPEN`, `SPX-HIGH`, `SPX-LOW`, and close under
/// the `UNDERLYING_ID` key.
pub(super) fn add_ohlc_series(ctx: MarketContext, swap: &VarianceSwap) -> MarketContext {
    use finstack_quant_core::market_data::scalars::{ScalarTimeSeries, SeriesInterpolation};
    let open_prices = price_series(DAILY_DATES, OPEN);
    let high_prices = price_series(DAILY_DATES, HIGH);
    let low_prices = price_series(DAILY_DATES, LOW);
    let mut close_prices = price_series(DAILY_DATES, CLOSE_UP_3);
    if let Some(anchor) = swap.previous_close_date {
        close_prices.insert(0, (anchor, 5000.0));
    }
    let mk_series = |id: &str, data: Vec<(Date, f64)>| {
        ScalarTimeSeries::new(
            id,
            data,
            None,
            SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap()
    };

    ctx.insert_series(mk_series("SPX-OPEN", open_prices))
        .insert_series(mk_series("SPX-HIGH", high_prices))
        .insert_series(mk_series("SPX-LOW", low_prices))
        .insert_series(mk_series(UNDERLYING_ID, close_prices))
}

/// Create a variance swap configured for a specific OHLC estimator.
fn ohlc_swap(method: RealizedVarMethod) -> VarianceSwap {
    let (start, end) = default_dates();
    VarianceSwap::builder()
        .id(InstrumentId::new(format!("VAR-OHLC-{method:?}")))
        .underlying_ticker(UNDERLYING_ID.to_string())
        .spot_id(PriceId::new(UNDERLYING_ID))
        .vol_surface_id(CurveId::new(VOL_SURFACE_ID))
        .div_yield_id_opt(Some(PriceId::new(format!("{}-DIVYIELD", UNDERLYING_ID))))
        .notional(Money::new(DEFAULT_NOTIONAL, Currency::USD).expect("valid money fixture"))
        .strike_variance(DEFAULT_STRIKE_VAR)
        .start_date(start)
        .maturity(end)
        .settlement_date(end)
        .publication(VariancePublication::released(start))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(method)
        .trading_days_per_year(252.0)
        .previous_close_date_opt(
            (method == RealizedVarMethod::YangZhang).then(|| date(2024, 12, 31)),
        )
        .open_series_id("SPX-OPEN".to_string())
        .high_series_id("SPX-HIGH".to_string())
        .low_series_id("SPX-LOW".to_string())
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new(DISC_ID))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

#[test]
fn test_ohlc_partial_realized_variance_differs_from_close_to_close() {
    let close_swap = sample_swap(PayReceive::Receive);
    let parkinson_swap = ohlc_swap(RealizedVarMethod::Parkinson);

    let ctx = add_ohlc_series(base_context(), &close_swap);
    let as_of = date(2025, 2, 1);

    let rv_close = close_swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();
    let rv_park = parkinson_swap
        .partial_realized_variance(&ctx, as_of)
        .unwrap()
        .unwrap();

    assert!(rv_close.is_finite() && rv_close > 0.0);
    assert!(rv_park.is_finite() && rv_park > 0.0);
    assert!(
        (rv_close - rv_park).abs() > 1e-12,
        "Parkinson ({rv_park}) should differ from CloseToClose ({rv_close})"
    );
}

#[test]
fn test_all_ohlc_estimators_produce_positive_variance() {
    let as_of = date(2025, 2, 1);

    for method in [
        RealizedVarMethod::Parkinson,
        RealizedVarMethod::GarmanKlass,
        RealizedVarMethod::RogersSatchell,
        RealizedVarMethod::YangZhang,
    ] {
        let swap = ohlc_swap(method);
        let ctx = add_ohlc_series(base_context(), &swap);

        let rv = swap.partial_realized_variance(&ctx, as_of);
        assert!(
            rv.is_ok(),
            "method {method:?} should succeed with OHLC data: {rv:?}"
        );
        let rv = rv.unwrap().expect("completed bars");
        assert!(rv.is_finite() && rv >= 0.0, "method {method:?} rv={rv}");
    }
}

#[test]
fn test_ohlc_missing_series_id_returns_error() {
    let (start, end) = default_dates();
    let bad_swap = VarianceSwap::builder()
        .id(InstrumentId::new("VAR-BAD-OHLC"))
        .underlying_ticker(UNDERLYING_ID.to_string())
        .spot_id(PriceId::new(UNDERLYING_ID))
        .vol_surface_id(CurveId::new(VOL_SURFACE_ID))
        .div_yield_id_opt(Some(PriceId::new(format!("{}-DIVYIELD", UNDERLYING_ID))))
        .notional(Money::new(DEFAULT_NOTIONAL, Currency::USD).expect("valid money fixture"))
        .strike_variance(DEFAULT_STRIKE_VAR)
        .start_date(start)
        .maturity(end)
        .settlement_date(end)
        .publication(VariancePublication::released(start))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::Parkinson)
        .trading_days_per_year(252.0)
        // Intentionally omit open/high/low series IDs
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new(DISC_ID))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let ctx = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    let result = bad_swap.partial_realized_variance(&ctx, as_of);
    assert!(
        result.is_err(),
        "Parkinson without OHLC series IDs should return Err"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("open_series_id"),
        "error should mention missing open_series_id: {msg}"
    );
}

#[test]
fn test_ohlc_at_maturity_valuation_succeeds() {
    let mut swap = ohlc_swap(RealizedVarMethod::GarmanKlass);
    swap.publication.as_of = swap.maturity;
    let ctx = add_ohlc_series(base_context(), &swap);

    let pv = swap.value(&ctx, swap.maturity);
    assert!(pv.is_ok(), "at-maturity OHLC valuation failed: {pv:?}");
    assert!(pv.unwrap().amount().is_finite());
}
