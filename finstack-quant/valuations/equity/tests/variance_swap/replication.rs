//! Forward variance replication and settlement for partially observed swaps.
use super::market::build_market;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;
use time::macros::date;

#[test]
fn three_target_bars_settle_the_full_overnight_gap() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let mut swap = VarianceSwap::example().unwrap();
    swap.discount_curve_id = "USD-OIS".into();
    swap.start_date = date!(2025 - 01 - 05);
    swap.maturity = date!(2025 - 01 - 08);
    swap.realized_var_method = finstack_quant_core::math::stats::RealizedVarMethod::YangZhang;
    swap.open_series_id = Some("bars".into());
    swap.high_series_id = Some("bars".into());
    swap.low_series_id = Some("bars".into());
    swap.close_series_id = Some("bars".into());
    let previous = date!(2025 - 01 - 03);
    swap.previous_close_date = Some(previous);
    let mut prices = vec![(previous, 100.0)];
    let days = swap.observation_dates().unwrap();
    assert_eq!(days.len(), 3);
    prices.extend(days.iter().map(|day| (*day, 110.0)));
    let market = build_market(swap.maturity).insert_series(
        ScalarTimeSeries::new(
            "bars",
            prices,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    // One 10% overnight gap in three Yang-Zhang bars, annualized at 252.
    let expected = 0.763058551443951;
    assert!(
        (swap
            .seasoned_expected_variance(&market, swap.maturity)
            .unwrap()
            - expected)
            .abs()
            < 1e-12
    );
    // Same-day settlement, USD 1m against 4% strike variance.
    let expected_cash = 723058.551443951;
    assert!(
        (swap.base_value(&market, swap.maturity).unwrap().amount() - expected_cash).abs() < 1e-7
    );
    assert!(swap.partial_realized_variance(&market, days[0]).is_err());
    swap.observation_business_day_convention =
        finstack_quant_core::dates::BusinessDayConvention::Preceding;
    assert_eq!(swap.observation_dates().unwrap()[0], previous);
    let error = swap
        .seasoned_expected_variance(&market, swap.maturity)
        .expect_err("an anchor on the first adjusted bar double-counts that close");
    assert!(error.to_string().contains("before the first target bar"));
    swap.previous_close_date = None;
    assert!(swap.base_value(&market, swap.maturity).is_err());
    assert!(
        swap.seasoned_expected_variance(&market, swap.maturity)
            .is_err()
    );
}

#[test]
fn m18_final_observation_expected_variance_matches_settlement() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    let mut swap = VarianceSwap::example().expect("swap");
    swap.underlying_ticker = "SPX".into();
    swap.discount_curve_id = "USD-OIS".into();
    swap.start_date = date!(2025 - 01 - 06);
    swap.maturity = date!(2025 - 01 - 13);
    swap.instrument_pricing_overrides = swap
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    let dates = swap.observation_dates().expect("dates");
    let final_date = *dates.last().expect("final observation");
    // Six closes with constant 1% log returns.
    assert_eq!(dates.len(), 6);
    let prices: Vec<_> = dates
        .into_iter()
        .zip([
            100.0,
            101.005_016_708_416_8,
            102.020_134_002_675_58,
            103.045_453_395_351_7,
            104.081_077_419_238_82,
            105.127_109_637_602_42,
        ])
        .collect();
    let market = build_market(final_date).insert_series(
        ScalarTimeSeries::new(
            "SPX",
            prices,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series"),
    );
    let expected = 0.0252;
    assert!(
        (swap.partial_realized_variance(&market, final_date).unwrap() - expected).abs() < 1e-12
    );
    let actual = swap
        .seasoned_expected_variance(&market, final_date)
        .expect("expected variance");
    assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
}

/// End-to-end wiring check of the EQUITY Carr-Madan path: a flat-in-strike,
/// flat-in-time surface must replicate `K_var ≈ σ²` through
/// `remaining_forward_variance`, with NONZERO rate and dividend yield so
/// the equity-specific inputs (`fwd = spot/df·e^{−qt}`, `r = −ln df/t`,
/// `bs_price(spot, k, r, q, …)`) are all exercised. A q-sign error, a
/// spot/forward swap, or an inverted DF shifts the result far outside the
/// tolerance. (The FX pricer shares the replication engine but not this
/// wiring, so the FX test cannot catch equity-side regressions.)
#[test]
fn spot_started_flat_surface_replicates_sigma_squared_with_dividends() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    let as_of = date!(2025 - 01 - 02);
    let maturity = date!(2026 - 01 - 02);

    let swap = VarianceSwap::builder()
        .id(InstrumentId::new("VARSPX-FLAT"))
        .underlying_ticker("SPX".to_string())
        .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
            "SPX-DIVYIELD",
        )))
        .notional(Money::from((
            1_000_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .strike_variance(0.04)
        .start_date(as_of)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("spot-started swap");

    let vol = 0.20_f64;
    let strikes: Vec<f64> = (4..=60).map(|i| 5.0 * i as f64).collect(); // 20..300
    let mut builder = VolSurface::builder("SPX-VOL")
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..4 {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    let surface = builder.build().expect("surface");

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.941764533584249)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.015).expect("valid scalar"),
        );

    let fair_var = swap
        .remaining_forward_variance(&market, as_of)
        .expect("fair variance");
    assert!(
        (fair_var - 0.04).abs() < 5e-4,
        "flat-surface equity replication must give K_var ≈ σ² = {}: got {fair_var}",
        0.04
    );
}

/// A FORWARD-STARTING variance swap (`as_of < start_date`) accrues
/// variance only over `[start_date, final_observation_date]`. The fair
/// strike must therefore be the forward variance
/// `(t1·K²[as_of,T] − t0·K²[as_of,start]) / (t1 − t0)` — not the
/// spot-started `K²[as_of,T]`, which silently includes the pre-start
/// window's volatility. The two coincide only for a flat vol term
/// structure, which is why a term-structured surface is essential here.
#[test]
fn forward_starting_swap_excludes_pre_start_variance() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    let as_of = date!(2024 - 07 - 01);
    let start = date!(2025 - 01 - 02); // ~6 months forward (business day)
    let maturity = date!(2025 - 07 - 01); // 1y from as_of (business day)

    let swap = VarianceSwap::builder()
        .id(InstrumentId::new("VARSPX-FWDSTART"))
        .underlying_ticker("SPX".to_string())
        .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
            "SPX-DIVYIELD",
        )))
        .notional(Money::from((
            1_000_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("forward-starting swap");

    // Term-structured, flat-in-strike surface: 30% vol to ~6m, 25% at 1y.
    // Total variance stays monotone (0.09·0.51 < 0.0625·1.0): no calendar
    // arbitrage, but a strongly downward-sloping forward vol.
    let strikes: Vec<f64> = (4..=60).map(|i| 5.0 * i as f64).collect(); // 20..300
    let vol_rows = [0.30_f64, 0.30, 0.25];
    let mut builder = VolSurface::builder("SPX-VOL")
        .expiries(&[0.25, 0.51, 1.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for v in vol_rows {
        builder = builder.row(&vec![v; strikes.len()]);
    }
    let surface = builder.build().expect("surface");

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.941764533584249)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );

    let fwd = swap
        .remaining_forward_variance(&market, as_of)
        .expect("forward variance");

    // Independent expectation from the total-variance identity: both
    // sub-expiries sit in flat-in-t regions of the surface, so
    // K²[as_of,start] ≈ 0.30² and K²[as_of,T] ≈ 0.25² up to replication
    // discretization error.
    let expected = 0.0342361111111111; // 185 days to start, 365 to expiry.

    assert!(
        (fwd - expected).abs() < 2e-3,
        "forward-starting fair variance must exclude the pre-start window: \
         got {fwd}, expected ~{expected} (spot-started K²[as_of,T] would be ~0.0625)"
    );
    // And it must NOT be the spot-started variance.
    assert!(
        (fwd - 0.0625).abs() > 0.02,
        "forward variance ({fwd}) must differ from the spot-started total 0.0625"
    );
}

#[test]
fn missing_forward_volatility_is_a_pricing_error() {
    let swap = VarianceSwap::example().expect("example swap");
    let as_of = date!(2023 - 12 - 31);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.970445533548508)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let err = swap
        .remaining_forward_variance(&market, as_of)
        .expect_err("missing volatility must not manufacture a zero mark");
    assert!(err.to_string().contains("SPX-VOL"), "{err}");
}

/// Regression: when the swap has accrued past observations but no
/// historical price data is in the market context, the pricer must
/// error rather than silently mark to zero realised variance.
#[test]
fn pricer_errors_when_past_observations_have_no_data() {
    let swap = VarianceSwap::example().expect("example swap");
    // as_of well after start_date so past_dates.len() >= 2
    let as_of = date!(2024 - 06 - 01);
    let market = build_market(as_of); // intentionally no series provided

    let err = swap
        .base_value(&market, as_of)
        .expect_err("missing historical data must error, not silently mark to zero");
    let msg = err.to_string();
    assert!(
        msg.contains("no historical price data") || msg.contains("realised variance"),
        "expected explicit data-availability error, got: {}",
        msg
    );
}

/// W-32: a seasoned variance swap on a weekend-skipping daily schedule
/// near maturity must blend realized and forward variance by the
/// settlement observation count. The two
/// fractions diverge for non-uniform schedules and the MTM error is
/// first-order near maturity.
#[test]
fn seasoned_mtm_uses_settlement_observation_weighting() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    // Weekend-skipping daily schedule, ~6 months, valued near maturity.
    let start = date!(2025 - 01 - 06); // Monday
    let maturity = date!(2025 - 06 - 30); // Monday
    let as_of = date!(2025 - 06 - 27); // Friday, near maturity

    let swap = VarianceSwap::builder()
        .id(InstrumentId::new("VARSPX-SEASONED"))
        .underlying_ticker("SPX".to_string())
        .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
            "SPX-DIVYIELD",
        )))
        .notional(Money::from((
            1_000_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("seasoned swap");

    // The count fraction must genuinely diverge from the time fraction;
    // otherwise the test would not distinguish the two weightings.
    let count_w = swap
        .realized_fraction_by_observations(as_of)
        .expect("observation fraction");
    // 120 of 121 USNY close returns, versus 172 of 175 calendar days.
    assert!((count_w - 0.991735537190083).abs() < 1e-12);
    assert!((count_w - 0.982857142857143).abs() > 1e-4);

    // Close series on every past observation date with a non-trivial
    // return path so realized variance differs from the scalar-vol forward
    // variance supplied by `build_market`.
    let past: Vec<Date> = swap
        .observation_dates()
        .expect("observation schedule")
        .into_iter()
        .filter(|&d| d <= as_of)
        .collect();
    let obs: Vec<(Date, f64)> = past
        .into_iter()
        .zip([99.9, 100.0, 100.1].into_iter().cycle())
        .collect();
    let series = ScalarTimeSeries::new(
        "SPX",
        obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    let market = build_market(as_of).insert_series(series);

    let pv = swap.base_value(&market, as_of).expect("seasoned pv");

    let realized = swap
        .partial_realized_variance(&market, as_of)
        .expect("realized");
    let forward = swap
        .remaining_forward_variance(&market, as_of)
        .expect("forward");
    // Offline 252-day realized variance and QuantLib 1.43 Black prices
    // on the seven-strike strip (64-panel wings). USD PV uses three
    // days of continuous 3% ACT/365F discounting.
    assert!((realized - 0.000504000378000236).abs() < 1e-12);
    assert!((forward - 0.176045683404835).abs() < 1e-10);
    assert!(
        (swap.seasoned_expected_variance(&market, as_of).unwrap() - 0.00195475808896581).abs()
            < 1e-10
    );
    assert!((pv.amount() - (-38035.8620489497)).abs() < 1e-6);
    // Exclude the calendar-day weighting explicitly.
    assert!((pv.amount() - (-36477.7180124399)).abs() > 1e-6);
}

/// Weekly and biweekly sampling counts calendar weeks rather than trading-day
/// observations. Their annualization bases must preserve that distinction.
#[test]
fn weekly_and_biweekly_annualization_uses_calendar_observation_counts() {
    use finstack_quant_core::dates::{Tenor, TenorUnit};

    let mut swap = VarianceSwap::example().expect("example swap");

    swap.observation_frequency = Tenor::new(1, TenorUnit::Weeks).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 52.0);

    swap.observation_frequency = Tenor::new(2, TenorUnit::Weeks).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 26.0);

    swap.observation_frequency = Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 252.0);

    swap.observation_frequency = Tenor::new(7, TenorUnit::Days).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 36.0);
    swap.observation_frequency = Tenor::new(14, TenorUnit::Days).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 18.0);

    // The contract's trading_days_per_year replaces the 252 default.
    swap.trading_days_per_year = 260.0;
    swap.observation_frequency = Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 260.0);
    swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");
    assert_eq!(swap.annualization_factor(), 130.0);
    swap.trading_days_per_year = 252.0;

    swap.start_date = date!(2025 - 01 - 03); // Friday
    swap.maturity = date!(2025 - 01 - 15);
    swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");
    let dates = swap.observation_dates().expect("observation schedule");
    assert_eq!(dates[0], date!(2025 - 01 - 03));
    assert_eq!(dates[1], date!(2025 - 01 - 07));
    assert!(
        dates
            .iter()
            .all(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
    );
}
