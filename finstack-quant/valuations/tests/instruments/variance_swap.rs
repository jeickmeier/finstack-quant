//! Cross-family parity tests for equity and FX variance swaps.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

#[test]
fn equity_and_fx_variance_swaps_match_on_identical_zero_dividend_and_foreign_rate_data() {
    let start = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 04 - 05);
    let maturity = date!(2025 - 10 - 02);

    let eq_swap = VarianceSwap::builder()
        .id(InstrumentId::new("EQ-PARITY"))
        .underlying_ticker("SPOT".into())
        .spot_id("SPOT".into())
        .vol_surface_id(CurveId::new("SHARED-VOL"))
        .div_yield_id_opt(None)
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::quarterly())
        .observation_calendar_id("USNY".into())
        .observation_business_day_convention(BusinessDayConvention::Following)
        .observation_end_of_month(false)
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("eq swap");

    let fx_swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FX-PARITY"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("SPOT".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .observation_frequency(Tenor::quarterly())
        .base_calendar_id("USNY".into())
        .quote_calendar_id("USNY".into())
        .observation_business_day_convention(BusinessDayConvention::Following)
        .observation_end_of_month(false)
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("SHARED-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .expect("fx swap");

    let dates = eq_swap.observation_dates().expect("eq schedule");
    assert_eq!(dates, fx_swap.observation_dates().expect("fx schedule"));
    let past: Vec<_> = dates
        .iter()
        .copied()
        .filter(|&d| d <= as_of)
        .enumerate()
        .map(|(i, d)| (d, 100.0 + 2.0 * i as f64))
        .collect();
    assert_eq!(past.len(), 2);

    let dom = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, (-0.08_f64).exp())])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd");
    let foreign = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur");
    let strikes: Vec<f64> = (4..=60).map(|i| 5.0 * i as f64).collect();
    let mut builder = VolSurface::builder("SHARED-VOL")
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..4 {
        builder = builder.row(&vec![0.20; strikes.len()]);
    }
    let surface = builder.build().expect("surface");
    let series = ScalarTimeSeries::new(
        "SPOT",
        past,
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series");
    let fx_provider = SimpleFxProvider::new();
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 105.0)])
        .expect("fx quote");

    let market = MarketContext::new()
        .insert(dom)
        .expect("insert dom")
        .insert(foreign)
        .expect("insert eur")
        .insert_surface(surface)
        .insert_series(series)
        .insert_price("SPOT", MarketScalar::unitless(105.0).expect("spot"))
        .insert_fx(FxMatrix::new(Arc::new(fx_provider), None));

    let eq_realized = eq_swap
        .partial_realized_variance(&market, as_of)
        .expect("eq realized")
        .expect("one completed return");
    let fx_realized = fx_swap
        .partial_realized_variance(&market, as_of)
        .expect("fx realized")
        .expect("one completed return");
    assert!((eq_realized - fx_realized).abs() < 1e-12);

    let eq_fwd = eq_swap
        .remaining_forward_variance(&market, as_of)
        .expect("eq fwd")
        .expect("pending intervals");
    let fx_fwd = fx_swap
        .remaining_forward_variance(&market, as_of)
        .expect("fx fwd")
        .expect("pending intervals");
    assert!((eq_fwd - fx_fwd).abs() < 1e-12);

    let eq_res = eq_swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ExpectedVariance],
            Default::default(),
        )
        .expect("eq priced");
    let fx_res = fx_swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ExpectedVariance],
            Default::default(),
        )
        .expect("fx priced");
    assert!(
        (eq_res.measures[MetricId::ExpectedVariance.as_str()]
            - fx_res.measures[MetricId::ExpectedVariance.as_str()])
        .abs()
            < 1e-12
    );
    assert!((eq_res.value.amount() - fx_res.value.amount()).abs() < 1e-6);
}
