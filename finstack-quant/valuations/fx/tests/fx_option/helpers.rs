//! Shared test utilities for FX option tests.
//!
//! Provides common fixtures, builders, and assertion helpers to reduce
//! duplication across test files.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxMatrix;
use finstack_quant_core::money::fx::SimpleFxProvider;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_test_utils::assert::approx_eq;
pub use finstack_quant_test_utils::assert::in_range;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_option::{FxDeltaConvention, FxOption};
use std::sync::Arc;

/// Standard currency pairs for testing.
pub const BASE: Currency = Currency::EUR;
pub const QUOTE: Currency = Currency::USD;
pub const DOMESTIC_ID: &str = "USD-OIS";
pub const FOREIGN_ID: &str = "EUR-OIS";
pub const VOL_ID: &str = "EURUSD-VOL";

/// Market parameters for standard test scenarios.
#[derive(Clone, Copy, Debug)]
pub struct MarketParams {
    pub spot: f64,
    pub vol: f64,
    pub r_domestic: f64,
    pub r_foreign: f64,
}

impl Default for MarketParams {
    fn default() -> Self {
        Self {
            spot: 1.20,
            vol: 0.15,
            r_domestic: 0.03,
            r_foreign: 0.01,
        }
    }
}

impl MarketParams {
    /// ATM scenario with moderate vol.
    pub fn atm() -> Self {
        Self::default()
    }

    /// High volatility scenario.
    pub fn high_vol() -> Self {
        Self {
            vol: 0.35,
            ..Self::default()
        }
    }

    /// Low volatility scenario.
    pub fn low_vol() -> Self {
        Self {
            vol: 0.05,
            ..Self::default()
        }
    }

    /// Steep rate differential (carry).
    #[allow(dead_code)]
    pub fn steep_carry() -> Self {
        Self {
            r_domestic: 0.05,
            r_foreign: 0.01,
            ..Self::default()
        }
    }
}

/// Build a flat discount curve.
pub fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    finstack_quant_valuations_test_support::discount_forward_curves::flat_discount(
        curve_id,
        base_date,
        rate,
        DayCount::Act365F,
    )
}

/// Build a flat undated volatility surface.
pub fn build_flat_vol_surface(vol: f64, vol_surface_id: &str) -> VolSurface {
    finstack_quant_valuations_test_support::volatility::flat_vol_surface(
        vol_surface_id,
        &[0.25, 0.5, 1.0, 2.0, 5.0],
        &[0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4],
        vol,
        None,
    )
}

/// Create FX matrix with a given spot rate.
pub fn create_fx_matrix(eur_usd_rate: f64) -> FxMatrix {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(BASE, QUOTE, eur_usd_rate)])
        .expect("valid rate");
    FxMatrix::new(provider, None)
}

/// Build complete market context from parameters.
pub fn build_market_context(as_of: Date, params: MarketParams) -> MarketContext {
    let disc_curve_usd = build_flat_discount_curve(params.r_domestic, as_of, DOMESTIC_ID);
    let disc_curve_eur = build_flat_discount_curve(params.r_foreign, as_of, FOREIGN_ID);
    let vol_surface = build_flat_vol_surface(params.vol, VOL_ID);
    let fx_matrix = create_fx_matrix(params.spot);

    MarketContext::new()
        .insert(disc_curve_usd)
        .expect("insert market curve")
        .insert(disc_curve_eur)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_fx(fx_matrix)
}

/// Build a standard European call option.
pub fn build_call_option(_as_of: Date, expiry: Date, strike: f64, notional: f64) -> FxOption {
    let mut option = FxOption::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .delivery(finstack_quant_valuations_fx::fx_option::FxOptionDelivery::cash_at_expiry())
        .id(InstrumentId::new("FX_CALL_TEST"))
        .base_currency(BASE)
        .quote_currency(QUOTE)
        .strike(strike)
        .option_type(OptionType::Call)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(expiry)
        .day_count(DayCount::Act365F)
        .notional(Money::new(notional, BASE).expect("valid money fixture"))
        .domestic_discount_curve_id(CurveId::new(DOMESTIC_ID))
        .foreign_discount_curve_id(CurveId::new(FOREIGN_ID))
        .vol_surface_id(CurveId::new(VOL_ID))
        .attributes(Attributes::new())
        .build()
        .unwrap();
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option
}

/// Build a standard European put option.
pub fn build_put_option(_as_of: Date, expiry: Date, strike: f64, notional: f64) -> FxOption {
    let mut option = FxOption::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .delivery(finstack_quant_valuations_fx::fx_option::FxOptionDelivery::cash_at_expiry())
        .id(InstrumentId::new("FX_PUT_TEST"))
        .base_currency(BASE)
        .quote_currency(QUOTE)
        .strike(strike)
        .option_type(OptionType::Put)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(expiry)
        .day_count(DayCount::Act365F)
        .notional(Money::new(notional, BASE).expect("valid money fixture"))
        .domestic_discount_curve_id(CurveId::new(DOMESTIC_ID))
        .foreign_discount_curve_id(CurveId::new(FOREIGN_ID))
        .vol_surface_id(CurveId::new(VOL_ID))
        .attributes(Attributes::new())
        .build()
        .unwrap();
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option
}

/// USD per EUR 1m from QuantLib 1.43 BlackCalculator, strike and spot 1.20,
/// flat USD 3% and EUR 1% continuous, 15% volatility and 366 ACT/365F days.
pub(super) const ATM_CALL_USD: f64 = 82_837.193_474_097_48;

/// Snapshot of FX option greeks from the metrics API.
#[derive(Clone, Copy, Debug)]
pub struct GreeksSnapshot {
    pub delta: f64,
    pub gamma: f64,
    pub vega: f64,
    pub theta: f64,
    pub rho: f64,
    pub foreign_rho: f64,
}

/// Compute FX option greeks via `price_with_metrics`.
pub fn compute_greeks(option: &FxOption, market: &MarketContext, as_of: Date) -> GreeksSnapshot {
    let metrics = [
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Vega,
        MetricId::Theta,
        MetricId::Rho,
        MetricId::ForeignRho,
    ];
    let result = option
        .price_with_metrics(
            market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metrics should compute");
    let measures = result.get_measures();
    GreeksSnapshot {
        delta: *measures.get(&MetricId::Delta).expect("delta"),
        gamma: *measures.get(&MetricId::Gamma).expect("gamma"),
        vega: *measures.get(&MetricId::Vega).expect("vega"),
        theta: *measures.get(&MetricId::Theta).expect("theta"),
        rho: *measures.get(&MetricId::Rho).expect("rho"),
        foreign_rho: *measures.get(&MetricId::ForeignRho).expect("foreign_rho"),
    }
}

/// Assert `actual` is within `abs_tol` of `expected`, or within `rel_tol`
/// relative to `|expected|` (relative tolerance is read as absolute when
/// `|expected| <= 1e-12`).
pub fn assert_approx_eq(actual: f64, expected: f64, rel_tol: f64, abs_tol: f64, msg: &str) {
    let scale = if expected.abs() > 1e-12 {
        expected.abs()
    } else {
        1.0
    };
    approx_eq(actual, expected, abs_tol.max(rel_tol * scale), msg);
}
