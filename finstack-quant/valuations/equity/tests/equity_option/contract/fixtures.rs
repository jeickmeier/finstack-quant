//! Shared market and instrument for public contract and internal pricing checks.
use super::EquityOption;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};

pub(super) const DISC_ID: &str = "USD-OIS";
pub(super) const SPOT_ID: &str = "SPX-SPOT";
pub(super) const VOL_ID: &str = "SPX-VOL";
pub(super) const DIV_ID: &str = "SPX-DIV";

pub(super) fn build_market_context(
    as_of: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
) -> MarketContext {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    MarketContext::new()
        .insert(flat_discount_with_tenor(DISC_ID, as_of, rate, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            VOL_ID,
            &expiries,
            &strikes,
            vol,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(SPOT_ID, MarketScalar::unitless(spot).expect("valid scalar"))
        .insert_price(
            DIV_ID,
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

pub(super) fn base_option(expiry: Date) -> EquityOption {
    EquityOption::builder()
        .id(InstrumentId::new("EQ-OPT"))
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id(CurveId::new(DISC_ID))
        .spot_id(SPOT_ID.into())
        .vol_surface_id(CurveId::new(VOL_ID))
        .div_yield_id_opt(Some(PriceId::new(DIV_ID)))
        .attributes(Attributes::new())
        .build()
        .expect("should succeed")
}
