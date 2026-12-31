//! Forward variance replication and settlement for partially observed swaps.
use super::common::{VariancePayment, VariancePublication, add_series};
use super::market::build_market;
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
    swap.settlement_date = swap.maturity;
    swap.publication.as_of = swap.maturity;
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
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap(),
    );
    // One +10% overnight return in three Yang-Zhang targets, A=252.
    let expected = 0.7630585514439508;
    assert!(
        (swap
            .seasoned_expected_variance(&market, swap.maturity)
            .unwrap()
            - expected)
            .abs()
            < 1e-12
    );
    // USD 1m receive at strike .04, payment on observation day.
    let expected_cash = 723058.5514439508;
    assert!(
        (swap.base_value(&market, swap.maturity).unwrap().amount() - expected_cash).abs() < 1e-7
    );
    swap.publication.as_of = days[0];
    assert!(
        swap.partial_realized_variance(&market, days[0])
            .expect("below Yang-Zhang minimum")
            .is_none()
    );
    swap.publication.as_of = swap.maturity;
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
    let mut swap = VarianceSwap::example().expect("swap");
    swap.underlying_ticker = "SPX".into();
    swap.discount_curve_id = "USD-OIS".into();
    swap.start_date = date!(2025 - 01 - 06);
    swap.maturity = date!(2025 - 01 - 13);
    swap.settlement_date = swap.maturity;
    swap.publication.as_of = swap.maturity;
    swap.instrument_pricing_overrides = swap
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    // Six NY sessions, five successive log returns of 1% annualized at 252.
    let final_date = date!(2025 - 01 - 13);
    let market = add_series(
        build_market(final_date),
        &[
            (date!(2025 - 01 - 06), 100.0),
            (date!(2025 - 01 - 07), 101.00501670841679),
            (date!(2025 - 01 - 08), 102.02013400267558),
            (date!(2025 - 01 - 09), 103.0454533953517),
            (date!(2025 - 01 - 10), 104.08107741923882),
            (final_date, 105.12710963760242),
        ],
    );
    let expected = 0.0252;
    let realized = swap
        .partial_realized_variance(&market, final_date)
        .unwrap()
        .unwrap();
    assert!((realized - expected).abs() < 1e-12);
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
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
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
        .knots([(0.0, 1.0), (2.0, 0.9417645335842487)])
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

    let market = add_series(market, &[(as_of, 100.)]);
    let fair_var = swap
        .remaining_forward_variance(&market, as_of)
        .expect("fair variance")
        .expect("pending intervals");
    // Contractual USNY daily annualization (252 / 250) times flat-surface variance plus
    // finite strike-grid replication error.
    assert!(
        (fair_var - 0.04032).abs() < 5e-4,
        "scaled discrete variance {fair_var}"
    );
}

#[test]
fn replication_rejects_a_strike_grid_below_the_forward() {
    let (swap, market) = coarse_grid_daily_swap_and_market(8_000.0, [[0.20; 5]; 4]);
    let error = swap
        .value(&market, date!(2025 - 01 - 15))
        .expect_err("no strikes above the forward")
        .to_string();
    assert!(error.contains("Carr-Madan"), "{error}");
}

/// Daily spot-started swap on a five-strike SPX-style grid (400-point
/// panels) with a flat 5% curve and 1.5% dividend, weekends_only.
fn coarse_grid_daily_swap_and_market(
    spot: f64,
    vols: [[f64; 5]; 4],
) -> (VarianceSwap, MarketContext) {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
    use finstack_quant_valuations_core::instruments::PayReceive;

    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2026 - 01 - 15);
    let swap = VarianceSwap::builder()
        .id(InstrumentId::new("VARSPX-COARSE"))
        .underlying_ticker("SPX".to_string())
        .spot_id(PriceId::new("SPX"))
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIVYIELD")))
        .notional(Money::from((
            1_000_000_i64,
            finstack_quant_core::currency::Currency::USD,
        )))
        .strike_variance(0.04)
        .start_date(as_of)
        .maturity(maturity)
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("weekends_only".into())
        .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("coarse-grid swap");
    let mut builder = VolSurface::builder("SPX-VOL")
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[4400.0, 4800.0, 5200.0, 5600.0, 6000.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for row in vols {
        builder = builder.row(&row);
    }
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, (-0.1_f64).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(builder.build().expect("surface"))
        .insert_price("SPX", MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.015).expect("valid scalar"),
        );
    (swap, add_series(market, &[(as_of, spot)]))
}

/// Regression: a five-strike surface failed to replicate some daily
/// expiries whose forward sat inside the quoted range. The K₀-split strip
/// went negative a day out at spot 4700 and its cumulative variation fell
/// between consecutive days at 5100 and 5500.
///
/// Flat 20%: independent erfc Black strips on the forward-split refined mesh
/// with truncated-moment flat wings, 261 weekday returns annualized at 252,
/// so the fair variance sits near 0.04 x 252/261 plus squared carry.
#[test]
fn coarse_five_strike_surface_prices_daily_strips_inside_its_range() {
    for (spot, expected) in [
        (4700.0, 0.03867658364922935),
        (5100.0, 0.038669427346831264),
        (5500.0, 0.03865554028367059),
    ] {
        let (swap, market) = coarse_grid_daily_swap_and_market(spot, [[0.20; 5]; 4]);
        let fair = swap
            .remaining_forward_variance(&market, date!(2025 - 01 - 15))
            .expect("coarse grid strip")
            .expect("pending intervals");
        assert!((fair - expected).abs() < 1e-12, "spot={spot} fair={fair}");
    }
}

/// The skewed grid samples the interpolated smile (linear in volatility
/// between quotes) at off-grid strikes. One skew row repeated at every
/// expiry isolates the strike interpolation; independent erfc Black strips
/// on the same forward-split refined mesh, with truncated-moment flat
/// wings, give the pinned fair variances.
#[test]
fn coarse_skewed_surface_prices_interpolated_smile() {
    const ROW: [f64; 5] = [0.248, 0.225, 0.206, 0.192, 0.183];
    for (spot, expected) in [
        (4700.0, 0.04851848958692125),
        (5100.0, 0.044732405286783225),
        (5500.0, 0.041287918964969514),
    ] {
        let (swap, market) = coarse_grid_daily_swap_and_market(spot, [ROW; 4]);
        let fair = swap
            .remaining_forward_variance(&market, date!(2025 - 01 - 15))
            .expect("skewed coarse strip")
            .expect("pending intervals");
        assert!((fair - expected).abs() < 1e-12, "spot={spot} fair={fair}");
    }
}

/// The same grid with the SPX skew prices every spot whose daily forwards
/// stay inside the quoted strikes, and its fair variance is continuous in
/// spot: a one-point move changes it by the smooth spot slope, which is
/// below 1e-5 per point for this smile (the reporter's 61-strike grid moved
/// about 1e-3 per 100 points), so 5e-5 bounds a one-point step with margin.
#[test]
fn coarse_skewed_surface_is_continuous_in_spot() {
    const SKEW: [[f64; 5]; 4] = [
        [0.270, 0.232, 0.200, 0.178, 0.168],
        [0.258, 0.228, 0.203, 0.186, 0.176],
        [0.248, 0.225, 0.206, 0.192, 0.183],
        [0.240, 0.222, 0.208, 0.196, 0.188],
    ];
    let fair = |spot: f64| {
        let (swap, market) = coarse_grid_daily_swap_and_market(spot, SKEW);
        swap.remaining_forward_variance(&market, date!(2025 - 01 - 15))
            .unwrap_or_else(|error| panic!("spot={spot}: {error}"))
            .expect("pending intervals")
    };
    for spot in (44..=57).map(|i| f64::from(i) * 100.0) {
        let (here, next) = (fair(spot), fair(spot + 1.0));
        assert!(
            (next - here).abs() < 5e-5,
            "spot={spot} fair={here} next={next}"
        );
    }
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
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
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
        .knots([(0.0, 1.0), (2.0, 0.9417645335842487)])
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
    // ACT/365F, 185 days to inception and 180 contractual calendar days.
    let expected = 0.03423611111111112;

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
        .knots([(0.0, 1.0), (1.0, 0.9704455335485082)])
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
        msg.contains("SPX"),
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
    use super::common::{constant_rate_market, sample_swap, with_implied_volatility};
    use finstack_quant_valuations_core::instruments::PayReceive;
    // Thursday to Monday. One of two returns is complete on Friday,
    // even though only a quarter of the time has elapsed.
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.20);
    let as_of = date!(2025 - 01 - 03);
    swap.publication.as_of = as_of;
    swap.maturity = date!(2025 - 01 - 06);
    swap.settlement_date = swap.maturity;
    let market = add_series(
        constant_rate_market(as_of),
        &[(date!(2025 - 01 - 02), 4900.), (as_of, 5000.)],
    );
    assert_eq!(
        swap.realized_fraction_by_observations(&market, as_of)
            .unwrap(),
        0.5
    );
    // Annualized realized square and three days at zero log drift, A=252.
    let variance = swap.seasoned_expected_variance(&market, as_of).unwrap();
    assert!((variance - 0.09285147978687326).abs() < 1e-12);
    let pv = swap.base_value(&market, as_of).unwrap();
    assert!((pv.amount() - 52842.79258642379).abs() < 1e-6);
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
    swap.settlement_date = swap.maturity;
    swap.publication.as_of = swap.maturity;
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
        .settlement_date(d2)
        .publication(VariancePublication::released(d0))
        .payment(VariancePayment::Unpaid)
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

    let market_carry = add_series(build_market(d0), &[(d0, 100.)]);
    let fwd_zero_vol = zero_vol_swap
        .remaining_forward_variance(&market_carry, d0)
        .expect("zero vol admitted")
        .expect("pending intervals");
    assert!(
        (fwd_zero_vol - 0.0004500303996997561).abs() < 1e-14,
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
    let flat_market = add_series(
        MarketContext::new()
            .insert(flat_disc)
            .expect("insert")
            .insert_price("SPX", MarketScalar::unitless(100.).unwrap()),
        &[(d0, 100.)],
    );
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
    .expect("series")
    .with_authority(q04_swap.publication.authority())
    .unwrap();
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
    // ACT/365F, 184 days of remaining variance at 20%, live 110 vs 100.
    assert!((expected_partial - 0.02742819350417821).abs() < 1e-12);

    let done_series = ScalarTimeSeries::new(
        "SPX",
        vec![(partial_dates[0], 100.0), (partial_dates[1], 110.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("done series")
    .with_authority(q04_swap.publication.authority())
    .unwrap();
    let disc_done = DiscountCurve::builder("USD-OIS")
        .base_date(partial_dates[1])
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let mut completed_swap = q04_swap;
    completed_swap.publication.as_of = d2;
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
    assert!((pv_done.amount() - 9084.03037433275).abs() < 1e-8);
}

#[test]
fn quarterly_decision_case_uses_actual_strip_quotes_and_later_payment() {
    use super::common::{DISC_ID, VOL_SURFACE_ID, sample_swap};
    use finstack_quant_core::{
        currency::Currency,
        dates::{DayCount, Tenor},
        money::Money,
    };
    use finstack_quant_valuations_core::instruments::PayReceive;
    let mut swap = sample_swap(PayReceive::Receive);
    let today = date!(2025 - 04 - 02);
    swap.observation_frequency = Tenor::quarterly();
    swap.maturity = date!(2025 - 10 - 02);
    swap.settlement_date = date!(2026 - 01 - 02);
    swap.publication.as_of = today;
    swap.notional = Money::from((1000_i64, Currency::USD));
    swap.strike_variance = 0.03;
    swap.day_count = DayCount::ThirtyE360;
    let discount = DiscountCurve::builder(DISC_ID)
        .base_date(today)
        .day_count(DayCount::ThirtyE360)
        .knots([(0., 1.), (0.25, 0.98), (0.50, 0.955), (0.75, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    // 30E/360 quarter dates, flat-in-strike Black quotes giving continuous
    // total variances .012 and .020 at .25 and .50 years respectively.
    let strikes: Vec<_> = (20..=1400).map(|i| f64::from(i) * 0.25).collect();
    let surface = VolSurface::builder(VOL_SURFACE_ID)
        .expiries(&[0.25, 0.50])
        .secondary_axis(VolSurfaceAxis::Strike)
        .secondary_values(&strikes)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&vec![0.21908902300206645; strikes.len()])
        .row(&vec![0.20; strikes.len()])
        .build()
        .unwrap();
    let market = add_series(
        MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert_price("SPX", MarketScalar::unitless(105.).unwrap())
            .insert_price("SPX-DIVYIELD", MarketScalar::unitless(0.02).unwrap())
            .insert_surface(surface),
        &[(date!(2025 - 01 - 02), 98.), (today, 100.)],
    );
    // Equity decision 15. Independent erfc Black prices on the forward-split
    // refinement of [5,350] at 0.25 spacing with 64 flat-vol trapezoids per
    // wing give integrated variances .01200083118309455 and .020000822034170994.
    // The finite-strip result differs slightly from the ideal integral.
    let realized = swap
        .partial_realized_variance(&market, today)
        .unwrap()
        .unwrap();
    let pending = swap
        .remaining_forward_variance(&market, today)
        .unwrap()
        .unwrap();
    let expected = swap.seasoned_expected_variance(&market, today).unwrap();
    let pv = swap.value(&market, today).unwrap();
    assert!((realized - 0.0016325975318294188).abs() < 1e-14);
    assert!((pending - 0.047295148393639394).abs() < 1e-12, "{pending}");
    assert!((expected - 0.0320742981063694).abs() < 1e-12, "{expected}");
    assert!((pv.amount() - 1.9498402199872373).abs() < 1e-9, "{pv:?}");
}
