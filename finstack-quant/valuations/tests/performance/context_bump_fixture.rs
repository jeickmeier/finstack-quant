//! Fixed public EquityOption fixture shared by CCM context-bump consumers.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use time::{Duration, Month};

/// Valuation date for the fixed 365-day ACT/365F contract.
pub fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid CCM date")
}

/// Construct a surface-backed European call using the standard risk configuration.
pub fn option() -> EquityOption {
    EquityOption::builder()
        .id(InstrumentId::new("CCM-CONTEXT-CALL"))
        .underlying_ticker("CCM-EQUITY".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(as_of() + Duration::days(365))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id(CurveId::new("CCM-USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("CCM-EQ-VOL"))
        .div_yield_id_opt(Some(PriceId::new("CCM-DIV")))
        .attributes(Default::default())
        .build()
        .expect("valid CCM surface-backed call")
}

/// Construct one used curve and a fixed number of unrelated 40-knot curves.
///
/// # Arguments
///
/// * `unrelated_curves` - Number of unused discount curves; the total is one
///   larger because the option reads `CCM-USD-OIS`. Target-store sizes stay fixed.
pub fn market(unrelated_curves: usize) -> MarketContext {
    let points: Vec<_> = (0..40).map(|i| (f64::from(i) * 0.5, 0.05)).collect();
    let make_curve = |id: String| {
        DiscountCurve::from_zero_rates(
            id,
            as_of(),
            &points,
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .expect("valid CCM curve")
    };
    let mut market = MarketContext::new()
        .insert(make_curve("CCM-USD-OIS".into()))
        .expect("insert market curve");
    for index in 0..unrelated_curves {
        market
            .insert_mut(make_curve(format!("CCM-UNUSED-{index}")))
            .expect("insert market curve");
    }
    market.insert_surface_mut(
        VolSurface::from_grid(
            "CCM-EQ-VOL",
            &[0.001, 0.25, 1.0, 2.0],
            &[80.0, 100.0, 120.0],
            &[0.20; 12],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("valid CCM volatility surface")
        .with_expiry_clock(
            VolatilityClock::new(as_of(), DayCount::Act365F, Default::default())
                .expect("valid CCM equity volatility clock"),
        ),
    );
    market.insert_price_mut(
        "SPX-SPOT",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid spot")),
    );
    market.insert_price_mut(
        "CCM-DIV",
        MarketScalar::unitless(0.02).expect("valid yield"),
    );
    assert_eq!(market.curve_ids().len(), unrelated_curves + 1);
    market
}

/// Fixed (delta, vanna) in USD per spot unit and per spot unit per vol point.
/// Offline Black–Scholes finite differences use spot 99/101, volatility
/// 19/20/21%, 5%/2% continuous carry and one year. QuantLib 1.43 agrees to
/// 14 decimal places with the original four-corner Vanna reference.
pub const REFERENCE_GREEKS: (f64, f64) = (0.586_780_115_041_140_2, -0.000_948_656_513_001_466_8);
