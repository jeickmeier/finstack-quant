//! Forward variance replication and settlement for partially observed swaps.
use super::market::build_market;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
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
    let expected = 252.0 * 1.1_f64.ln().powi(2) / 3.0;
    assert!(
        (swap
            .seasoned_expected_variance(&market, swap.maturity)
            .unwrap()
            - expected)
            .abs()
            < 1e-12
    );
    let settlement = swap.effective_settlement_date().unwrap();
    let discount = market
        .get_discount("USD-OIS")
        .unwrap()
        .df_between_dates(swap.maturity, settlement)
        .unwrap();
    let expected_cash = swap.payoff(expected).unwrap().amount() * discount;
    assert!(
        (swap.base_value(&market, swap.maturity).unwrap().amount() - expected_cash).abs() < 1e-7
    );
    assert!(
        swap.partial_realized_variance(&market, days[0])
            .expect("below Yang-Zhang minimum")
            .is_none()
    );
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
    let prices: Vec<_> = dates
        .iter()
        .enumerate()
        .map(|(i, d)| (*d, 100.0 * (0.01 * i as f64).exp()))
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
    let expected = swap
        .partial_realized_variance(&market, final_date)
        .expect("realized")
        .expect("completed returns");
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
        .knots([(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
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
        .expect("fair variance")
        .expect("pending intervals");
    // Contractual USNY daily annualization (252 / 250) times flat-surface variance plus
    // finite strike-grid replication error.
    let contractual_scale = 252.0 / 250.0;
    assert!(
        (fair_var - vol * vol * contractual_scale).abs() < 5e-4,
        "flat-surface equity replication must match scaled K_var ≈ {}: got {fair_var}",
        vol * vol * contractual_scale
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
        .knots([(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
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
        .expect("forward variance")
        .expect("pending intervals");

    // Independent expectation from the total-variance identity: both
    // sub-expiries sit in flat-in-t regions of the surface, so
    // K²[as_of,start] ≈ 0.30² and K²[as_of,T] ≈ 0.25² up to replication
    // discretization error.
    let t0 = DayCount::Act365F
        .year_fraction(as_of, start, Default::default())
        .expect("t0");
    let t1 = DayCount::Act365F
        .year_fraction(as_of, maturity, Default::default())
        .expect("t1");
    let expected = (0.25_f64.powi(2) * t1 - 0.30_f64.powi(2) * t0) / (t1 - t0);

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
        .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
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
    let final_observation = swap.final_observation_date().expect("final observation");
    let year_fraction = |end: finstack_quant_core::dates::Date| {
        swap.day_count
            .year_fraction(swap.start_date, end, Default::default())
            .expect("year fraction")
    };
    let time_w = year_fraction(as_of) / year_fraction(final_observation);
    assert!(
        (count_w - time_w).abs() > 1e-4,
        "schedule must make count weight ({count_w}) differ from time weight ({time_w})"
    );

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
        .iter()
        .enumerate()
        .map(|(i, &d)| (d, 100.0 * (1.0 + 0.001 * (i as f64 % 3.0 - 1.0))))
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
        .expect("realized")
        .expect("completed returns");
    let forward = swap
        .remaining_forward_variance(&market, as_of)
        .expect("forward")
        .expect("pending returns");
    let expected_var = realized * count_w + forward * (1.0 - count_w);
    let disc = market.get_discount("USD-OIS").expect("curve");
    let df = disc
        .as_ref()
        .df_between_dates(as_of, swap.maturity)
        .expect("df");
    let expected_pv = swap
        .payoff(expected_var)
        .expect("valid payoff")
        .checked_mul_f64(df)
        .expect("finite discount factor");

    assert!(
        (pv.amount() - expected_pv.amount()).abs() < 1e-6,
        "seasoned MTM must use settlement observation weighting: pv={} expected={}",
        pv.amount(),
        expected_pv.amount()
    );

    let time_var = realized * time_w + forward * (1.0 - time_w);
    let time_pv = swap
        .payoff(time_var)
        .expect("payoff")
        .checked_mul_f64(df)
        .expect("finite discount factor");
    assert!((pv.amount() - time_pv.amount()).abs() > 1e-6);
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

#[test]
fn slice44_zero_vol_exact_carry_q04_completed_no_spot_and_first_close_partial() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    // 1. Q = 0 (vol = 0.0 override) with nonzero carry still contributes c_i^2.
    let d0 = date!(2025 - 01 - 01);
    let d2 = date!(2026 - 01 - 01);
    let mut zero_vol_swap = VarianceSwap::builder()
        .id(InstrumentId::new("EQ-ZERO-VOL"))
        .underlying_ticker("SPX".into())
        .spot_id("SPX".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .notional(Money::from((
            1_000_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .strike_variance(0.0)
        .start_date(d0)
        .maturity(d2)
        .observation_frequency(Tenor::semi_annual())
        .observation_calendar_id("weekends_only".into())
        .observation_business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
        )
        .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("swap");
    zero_vol_swap.instrument_pricing_overrides = zero_vol_swap
        .instrument_pricing_overrides
        .with_implied_volatility(0.0);

    let market_carry = build_market(d0);
    let fwd_zero_vol = zero_vol_swap
        .remaining_forward_variance(&market_carry, d0)
        .expect("zero vol admitted")
        .expect("pending intervals");
    assert!(
        fwd_zero_vol > 0.0,
        "deterministic carry gives positive E[r^2]"
    );

    // 2. Q = 0.04, zero carry, single interval over 1 year with flat zero-rate curve => 0.0404.
    let mut q04_swap = zero_vol_swap;
    q04_swap.start_date = date!(2025 - 01 - 01);
    q04_swap.maturity = date!(2026 - 01 - 01);
    q04_swap.observation_frequency = Tenor::annual();
    q04_swap.trading_days_per_year = 1.0; // annualization = 1.0 for annual tenor
    q04_swap.instrument_pricing_overrides = q04_swap
        .instrument_pricing_overrides
        .with_implied_volatility(0.2); // Q = 0.2^2 * 1.0 = 0.04
    let flat_disc = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat");
    let flat_market = MarketContext::new().insert(flat_disc).expect("insert");
    let fwd_q04 = q04_swap
        .remaining_forward_variance(&flat_market, date!(2025 - 01 - 01))
        .expect("q04")
        .expect("1 interval");
    assert!((fwd_q04 - 0.0404).abs() < 1e-12, "got {fwd_q04}");

    // 3. First close on d0 < as_of < d1 feeds partial move g, and completed swap omits live inputs.
    let partial_dates = q04_swap.observation_dates().expect("dates");
    assert_eq!(partial_dates.len(), 2);
    let partial_as_of = date!(2025 - 07 - 01);
    let first_close_series = ScalarTimeSeries::new(
        "SPX",
        vec![(partial_dates[0], 100.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series");
    let flat_disc_mid = DiscountCurve::builder("USD-OIS")
        .base_date(partial_as_of)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat");
    let partial_market = MarketContext::new()
        .insert(flat_disc_mid)
        .expect("insert")
        .insert_price("SPX", MarketScalar::unitless(110.0).expect("spot"))
        .insert_series(first_close_series);
    assert!(
        q04_swap
            .partial_realized_variance(&partial_market, partial_as_of)
            .expect("0 completed returns")
            .is_none()
    );
    let expected_partial = q04_swap
        .seasoned_expected_variance(&partial_market, partial_as_of)
        .expect("partial first interval");
    let t_rem = DayCount::Act365F
        .year_fraction(partial_as_of, partial_dates[1], Default::default())
        .expect("t_rem");
    let q_rem = 0.04 * t_rem;
    let g = 1.1_f64.ln();
    let expected_manual = q_rem + (g - 0.5 * q_rem).powi(2);
    assert!((expected_partial - expected_manual).abs() < 1e-12);

    // Completed swap needs no live spot, dividend yield, or volatility surface.
    let done_series = ScalarTimeSeries::new(
        "SPX",
        vec![(partial_dates[0], 100.0), (partial_dates[1], 110.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("done series");
    let disc_done = DiscountCurve::builder("USD-OIS")
        .base_date(partial_dates[1])
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let mut completed_swap = q04_swap;
    completed_swap
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let completed_market = MarketContext::new()
        .insert(disc_done)
        .expect("insert")
        .insert_series(done_series);
    assert!(
        completed_swap
            .remaining_forward_variance(&completed_market, partial_dates[1])
            .expect("complete")
            .is_none()
    );
    let pv_done = completed_swap
        .base_value(&completed_market, partial_dates[1])
        .expect("completed pv without spot/vol/div");
    assert!((pv_done.amount() - 1_000_000.0 * 1.1_f64.ln().powi(2)).abs() < 1e-8);
}
