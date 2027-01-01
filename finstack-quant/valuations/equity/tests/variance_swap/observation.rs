//! Tests for observation dates, annualization factors, and time fractions.

use super::common::*;
use finstack_quant_core::dates::Tenor;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;

// Observation Dates Tests

#[test]
fn test_observation_dates_includes_start_and_maturity() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);

    // Act
    let dates = swap.observation_dates().expect("observation schedule");

    // Assert
    assert_eq!(swap.observation_frequency, Tenor::daily());
    assert_eq!(dates, DAILY_DATES);
    assert!(
        dates.len() > 60,
        "Expected over 60 daily observations, got {}",
        dates.len()
    );
    for window in dates.windows(2) {
        assert!(
            (window[1] - window[0]).whole_days() >= 1,
            "Observation dates must be strictly increasing, got {window:?}"
        );
    }
    assert_eq!(dates.first().copied(), Some(swap.start_date));
    assert_eq!(dates.last().copied(), Some(swap.maturity));
}

#[test]
fn test_observation_dates_monthly_frequency() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::monthly();
    swap.trading_days_per_year = 12.0;

    // Act
    let dates = swap.observation_dates().expect("observation schedule");

    // Assert
    // Start to end is 3 months => 4 dates (start + 3 months)
    assert!(dates.len() >= 3 && dates.len() <= 5);
}

#[test]
fn test_observation_dates_quarterly_frequency() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::quarterly();
    swap.trading_days_per_year = 4.0;

    // Act
    let dates = swap.observation_dates().expect("observation schedule");

    // Assert
    // Start to end is 3 months => at least start and end
    assert!(dates.len() >= 2);
}

#[test]
fn test_realized_variance_rejects_missing_exact_observation() {
    let swap = sample_swap(PayReceive::Receive);
    let dates = swap.observation_dates().expect("observation schedule");
    let as_of = dates[2];
    let mut swap = swap;
    swap.publication.as_of = as_of;
    let context = add_series(base_context(), &[(dates[0], 5_000.0), (dates[2], 5_010.0)]);

    let error = swap
        .partial_realized_variance(&context, as_of)
        .expect_err("missing contractual observation must not be carried forward");
    assert!(error.to_string().contains(&dates[1].to_string()));
    let error = swap
        .realized_fraction_by_observations(&context, as_of)
        .expect_err("a missing close is not an observation")
        .to_string();
    assert!(
        error.contains(&format!(
            "missing exact variance fixing 'SPX' on {}",
            dates[1]
        )),
        "{error}"
    );
}

// Annualization Factor Tests

#[test]
fn test_annualization_factor_weekly_uses_calendar_weeks() {
    // Arrange: weekly schedules step in calendar days, so there are 52
    // observations per year — not 252/7 (= 36), which mixes a trading-day
    // basis with a calendar-day step and understates realized variance.
    // Matches the FX variance-swap convention.
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;

    // Act
    let factor = swap.annualization_factor();

    // Assert: explicit annualization factor preserved directly
    assert_eq!(factor, 52.0);
}

#[test]
fn test_annualization_factor_monthly_equals_12() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::monthly();
    swap.trading_days_per_year = 12.0;

    // Act
    let factor = swap.annualization_factor();

    // Assert
    assert_eq!(factor, 12.0);
}

#[test]
fn test_annualization_factor_quarterly_equals_4() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::quarterly();
    swap.trading_days_per_year = 4.0;

    // Act
    let factor = swap.annualization_factor();

    // Assert
    assert_eq!(factor, 4.0);
}

#[test]
fn test_annualization_factor_semi_annual_equals_2() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::semi_annual();
    swap.trading_days_per_year = 2.0;

    // Act
    let factor = swap.annualization_factor();

    // Assert
    assert_eq!(factor, 2.0);
}

#[test]
fn test_annualization_factor_uses_contract_trading_days_per_year() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.trading_days_per_year = 260.0;

    // Act
    let factor = swap.annualization_factor();

    // Assert
    assert_eq!(factor, 260.0);
}

#[test]
fn test_trading_days_per_year_is_required_on_the_wire() {
    // Arrange
    let swap = sample_swap(PayReceive::Receive);
    let mut value = serde_json::to_value(&swap).expect("serialize");
    assert_eq!(value["trading_days_per_year"], 252.0);
    value
        .as_object_mut()
        .expect("object")
        .remove("trading_days_per_year");

    // Act / Assert: implicit 252.0 wire default is retired (Record 07 Cl. 3).
    assert!(serde_json::from_value::<VarianceSwap>(value).is_err());
}

#[test]
fn test_market_trading_days_scalar_is_not_an_override_channel() {
    // Arrange: the retired `TRADING_DAYS_PER_YEAR` market scalars no longer
    // change the contract's annualisation factor.
    let swap = sample_swap(PayReceive::Receive);
    let prices = price_series(DAILY_DATES, CLOSE_UP_3);
    let with_scalars = add_series(
        add_unitless(
            add_unitless(base_context(), "TRADING_DAYS_PER_YEAR", 250.0),
            format!("{}_TRADING_DAYS_PER_YEAR", UNDERLYING_ID),
            260.0,
        ),
        &prices,
    );
    let without_scalars = add_series(base_context(), &prices);
    let as_of = date(2025, 2, 1);

    // Act
    let realized_with = swap
        .partial_realized_variance(&with_scalars, as_of)
        .expect("realized with scalars")
        .expect("completed returns");
    let realized_without = swap
        .partial_realized_variance(&without_scalars, as_of)
        .expect("realized without scalars")
        .expect("completed returns");

    // Assert
    assert_eq!(swap.annualization_factor(), 252.0);
    assert_eq!(realized_with.to_bits(), realized_without.to_bits());
}

// Realized Fraction by Observations Tests

#[test]
fn test_realized_fraction_by_observations_boundaries() {
    let swap = sample_swap(PayReceive::Receive);
    let day = time::Duration::days(1);
    let ctx = add_series(base_context(), &price_series(DAILY_DATES, CLOSE_UP_3));

    let cases = [
        (swap.start_date - day, 0.0),
        (swap.start_date, 0.0),
        (swap.maturity, 1.0),
        (swap.maturity + day, 1.0),
    ];

    for (as_of, expected) in cases {
        let mut swap = swap.clone();
        swap.publication.as_of = as_of;
        let fraction = swap
            .realized_fraction_by_observations(&ctx, as_of)
            .expect("observation fraction");
        assert_eq!(fraction, expected, "unexpected fraction at {as_of}");
    }
}

#[test]
fn test_realized_fraction_by_observations_matches_observation_count() {
    // Arrange
    let mut swap = sample_swap(PayReceive::Receive);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    let dates = swap.observation_dates().expect("observation schedule");
    assert_eq!(dates, WEEKLY_DATES);
    let as_of = time::macros::date!(2025 - 02 - 20);
    let ctx = add_series(base_context(), &price_series(WEEKLY_DATES, CLOSE_UP_3));
    let start_fraction = swap
        .realized_fraction_by_observations(&ctx, swap.start_date)
        .expect("start fraction");
    swap.publication.as_of = swap.maturity;
    let end_fraction = swap
        .realized_fraction_by_observations(&ctx, swap.maturity)
        .expect("maturity fraction");

    // Act
    swap.publication.as_of = as_of;
    let fraction = swap
        .realized_fraction_by_observations(&ctx, as_of)
        .expect("observation fraction");
    // Seven of thirteen close-to-close returns through February 20.
    // Assert
    assert!(start_fraction < fraction);
    assert!(fraction < end_fraction);
    assert!((fraction - 0.5384615384615384).abs() < EPSILON);
}

#[test]
fn realized_ohlc_fraction_includes_first_observed_bar() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.start_date = time::macros::date!(2025 - 01 - 06);
    swap.realized_var_method = finstack_quant_core::math::stats::RealizedVarMethod::Parkinson;
    let dates = swap.observation_dates().expect("schedule");
    swap.publication.as_of = swap.start_date;
    swap.open_series_id = Some("SPX-OPEN".into());
    swap.high_series_id = Some("SPX-HIGH".into());
    swap.low_series_id = Some("SPX-LOW".into());
    let ctx = super::variance_calculation::add_ohlc_series(base_context(), &swap);
    let actual = swap
        .realized_fraction_by_observations(&ctx, dates[0])
        .expect("fraction");
    // USNY, January 6 through April 1 inclusive. The first OHLC day counts.
    assert_eq!(dates.len(), 60);
    assert!((actual - 0.016666666666666666).abs() < EPSILON);
}

#[test]
fn same_day_opening_requires_a_release_and_keeps_live_spot_separate() {
    use finstack_quant_valuations_core::instruments::Instrument;
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.20);
    let as_of = swap.start_date;
    swap.maturity = date(2026, 1, 2);
    swap.settlement_date = swap.maturity;
    swap.observation_frequency = Tenor::annual();
    swap.trading_days_per_year = 1.0;
    let market = add_unitless(
        add_unitless(constant_rate_market(as_of), "SPX-DIVYIELD", 0.02),
        "SPX",
        105.,
    );
    let with_close = add_series(market.clone(), &[(as_of, 100.), (swap.maturity, 120.)]);
    let changed = add_series(market.clone(), &[(as_of, 90.), (swap.maturity, 10.)]);
    // One year at 20% with yield equal to funding. Before close, no
    // observed move. Once published, spot 105 vs close 100 contributes.
    swap.publication.phase = VariancePhase::BeforeClose;
    for ctx in [&market, &with_close, &changed] {
        assert!(swap.get_historical_prices(ctx, as_of).unwrap().is_empty());
        let v = swap.seasoned_expected_variance(ctx, as_of).unwrap();
        assert!((v - 0.0404).abs() < 1e-14);
    }
    swap.publication.phase = VariancePhase::Unpublished;
    assert!(swap.value(&with_close, as_of).is_err());
    assert_eq!(
        swap.realized_fraction_by_observations(&with_close, as_of)
            .unwrap(),
        0.
    );
    swap.publication.phase = VariancePhase::Released;
    assert!(swap.value(&market, as_of).is_err());
    assert_eq!(
        swap.get_historical_prices(&with_close, as_of).unwrap(),
        [100.]
    );
    assert_eq!(
        swap.realized_fraction_by_observations(&with_close, as_of)
            .unwrap(),
        0.
    );
    let variance = swap.seasoned_expected_variance(&with_close, as_of).unwrap();
    assert!((variance - 0.04082887355290285).abs() < 1e-14);
    let future_changed = add_series(market, &[(as_of, 100.), (swap.maturity, 1000.)]);
    let variance = swap
        .seasoned_expected_variance(&future_changed, as_of)
        .unwrap();
    assert!((variance - 0.04082887355290285).abs() < 1e-14);
}

#[test]
fn exact_equity_rows_require_the_elected_authority_basis_and_cutoff() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let mut swap = sample_swap(PayReceive::Receive);
    let today = swap.start_date;
    let data = vec![(today, 5000.)];
    let missing = base_context().insert_series(
        ScalarTimeSeries::new(
            "SPX",
            data.clone(),
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    assert!(swap.get_historical_prices(&missing, today).is_err());
    let qualified = add_series(base_context(), &data);
    swap.publication.source = "alternate".into();
    assert!(swap.get_historical_prices(&qualified, today).is_err());
    swap.publication = VariancePublication::released(today);
    swap.publication.basis = "adjusted".into();
    assert!(swap.get_historical_prices(&qualified, today).is_err());
    swap.publication = VariancePublication::released(date(2025, 1, 3));
    assert!(swap.get_historical_prices(&qualified, today).is_err());
}

#[test]
fn holiday_adjustment_must_not_merge_the_last_regular_close_and_stub() {
    let mut swap = sample_swap(PayReceive::Receive);
    swap.start_date = date(2025, 1, 13);
    swap.maturity = date(2025, 1, 21);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    // January 20 is a USNY holiday and adjusts onto the stub date.
    assert!(swap.observation_dates().is_err());
}
