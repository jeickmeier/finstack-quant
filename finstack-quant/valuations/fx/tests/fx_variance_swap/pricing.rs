//! Pricing tests for FX variance swaps.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;

#[test]
fn test_forward_variance_flat_surface() {
    let as_of = date(2025, 1, 2);
    let maturity = date(2026, 1, 2);

    let dom_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.02, 2.0);
    let for_curve = flat_discount_with_tenor("EUR-OIS", as_of, 0.01, 2.0);

    let expiries = [1.0];
    // A dense strip isolates the variance model from a five-strike
    // quadrature error, which previously consumed most of the tolerance.
    let strikes: Vec<_> = (50..=600).map(|i| f64::from(i) * 0.005).collect();
    let vol = 0.20;
    let vol_surface = flat_vol_surface("EURUSD-VOL", &expiries, &strikes, vol);

    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
        .expect("valid rate");
    let fx_matrix = FxMatrix::new(fx_provider, None);

    let ctx = MarketContext::new()
        .insert(dom_curve)
        .expect("insert market curve")
        .insert(for_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_fx(fx_matrix);

    let swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike_variance(0.04)
        .start_date(as_of)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let fwd_var = swap
        .remaining_forward_variance(&ctx, as_of)
        .unwrap()
        .expect("forward swap has pending intervals");
    let dates = swap.observation_dates().expect("observation schedule");
    // Offline lognormal second moments on 246 joint TARGET/Fed returns,
    // annualized at 252. The 1e-5 allowance covers grid quadrature.
    assert_eq!(dates.len(), 247);
    let expected = 0.040_976_187_213_086_25;
    assert!(
        (fwd_var - expected).abs() < 1e-5,
        "forward variance {fwd_var} vs discrete lognormal expectation {expected}"
    );

    let fair_swap = FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-EURUSD-FAIR"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        // Independent QuantLib 1.43 Black strip on the quoted 0.005 grid.
        .strike_variance(0.040_978_887_583_326_84)
        .start_date(as_of)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let pv = fair_swap.value(&ctx, as_of).unwrap();
    assert!(pv.amount().abs() < 1e-6 * fair_swap.notional.amount());
}
