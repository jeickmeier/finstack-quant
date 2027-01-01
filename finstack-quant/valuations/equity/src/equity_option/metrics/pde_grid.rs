//! Spot and volatility Greeks of the PDE models, read from solved grids.
//!
//! A PDE price has an error that depends on where the strike and the spot fall
//! between the grid nodes, and every reprice builds its own grid. A second
//! difference of reprices divides the change in that error by the squared bump,
//! so a repriced gamma or volga can be wrong by more than its own size. The
//! functions here take delta and gamma from the solution of one grid and keep
//! one grid for the whole volatility stencil.
//!
//! Each returns `None` where the selected model has no such grid: another
//! model, a caller's replacement for the PDE pricer, an observed exercise or a
//! price known in closed form. The caller then differences reprices.

use std::sync::Arc;

use crate::equity_option::EquityOption;
use crate::equity_option::pricing::{
    EquityOptionHestonPdePricer, EquityOptionPdePricer, PdeGreeks,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::units::DECIMAL_TO_PERCENT;
use finstack_quant_valuations_core::instruments::lifecycle::apply_scenario_raw_value;
use finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cross_factor::{
    CrossFactorCalculator, make_spot_bumper, make_vol_bumper,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, VOL_POINTS_PER_ABSOLUTE_VOL, active_minimum_vol,
    bump_active_volatility,
};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricingDispatch};

struct CachedSpotGreeks {
    model: ModelKey,
    curves: Arc<MarketContext>,
    as_of: Date,
    greeks: Option<PdeGreeks>,
}

struct CachedVolatilityGreeks {
    curves: Arc<MarketContext>,
    as_of: Date,
    vol_bump_bits: u64,
    greeks: Option<VolatilityGreeks>,
}

/// The selected model, when the registry prices it with the built-in pricer.
fn built_in_model(context: &MetricContext) -> Option<ModelKey> {
    match context.clone_pricer_dispatch() {
        PricingDispatch::Registered { model, registry } => registry
            .has_canonical_kernel(InstrumentType::EquityOption, model)
            .then_some(model),
        PricingDispatch::FamilyDefault | PricingDispatch::RegistryDefault { .. } => None,
    }
}

/// Cached delta and gamma for the context's base instrument, market, and date.
pub(super) fn spot_greeks_cached(context: &mut MetricContext) -> Result<Option<PdeGreeks>> {
    let Some(model) = built_in_model(context) else {
        return Ok(None);
    };
    if let Some(cached) = context.ext::<CachedSpotGreeks>()
        && cached.model == model
        && Arc::ptr_eq(&cached.curves, &context.curves)
        && cached.as_of == context.as_of
    {
        return Ok(cached.greeks);
    }
    let option: &EquityOption = context.instrument_as()?;
    let greeks = spot_greeks(context, option, &context.curves, context.as_of)?;
    context.set_ext(CachedSpotGreeks {
        model,
        curves: Arc::clone(&context.curves),
        as_of: context.as_of,
        greeks,
    });
    Ok(greeks)
}

/// Delta and gamma of `option` in `market` at `as_of`, for the whole trade.
pub(super) fn spot_greeks(
    context: &MetricContext,
    option: &EquityOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<Option<PdeGreeks>> {
    let greeks = match built_in_model(context) {
        Some(ModelKey::PdeCrankNicolson1D) => EquityOptionPdePricer::default()
            .solve_grid(option, market, as_of, None)?
            .map(|solved| solved.greeks())
            .transpose()?,
        Some(ModelKey::PdeAdi2D) => {
            EquityOptionHestonPdePricer::default().greeks(option, market, as_of)?
        }
        _ => None,
    };
    greeks.map(|greeks| in_scenario(option, greeks)).transpose()
}

/// The scenario price shock that the registry applies to a reprice.
fn in_scenario(option: &EquityOption, greeks: PdeGreeks) -> finstack_quant_core::Result<PdeGreeks> {
    Ok(PdeGreeks {
        price: apply_scenario_raw_value(option, greeks.price)?,
        delta: apply_scenario_raw_value(option, greeks.delta)?,
        gamma: apply_scenario_raw_value(option, greeks.gamma)?,
    })
}

/// Vanna per volatility point and volga per volatility point squared.
#[derive(Clone, Copy)]
pub(super) struct VolatilityGreeks {
    pub(super) vanna: f64,
    pub(super) volga: f64,
}

/// Vanna and volga of the Black-Scholes PDE from an up, a base and a down
/// volatility solved on the grid of the up volatility, the widest of the three.
///
/// The Heston PDE does not read the Black volatility, so its reprices agree
/// exactly and need no common grid.
pub(super) fn volatility_greeks(context: &mut MetricContext) -> Result<Option<VolatilityGreeks>> {
    if built_in_model(context) != Some(ModelKey::PdeCrankNicolson1D) {
        return Ok(None);
    }
    let vol_bump = bump_config::resolve_greek_bumps(context)?.vol_bump_decimal;
    let vol_bump_bits = vol_bump.to_bits();
    if let Some(cached) = context.ext::<CachedVolatilityGreeks>()
        && Arc::ptr_eq(&cached.curves, &context.curves)
        && cached.as_of == context.as_of
        && cached.vol_bump_bits == vol_bump_bits
    {
        return Ok(cached.greeks);
    }
    let option: &EquityOption = context.instrument_as()?;
    let (market, as_of) = (context.curves.as_ref(), context.as_of);
    let surface = &option.vol_surface_id;
    let lowest = active_minimum_vol(option, market, std::slice::from_ref(surface))?;
    let greeks = if let Some(lowest) = lowest.filter(|volatility| *volatility > 0.0) {
        let step = vol_bump.min(0.5 * lowest);
        let pricer = EquityOptionPdePricer::default();
        let (up, up_market) = bump_active_volatility(option, market, surface.as_str(), step)?;
        match pricer.solve_grid(&up, &up_market, as_of, None)? {
            Some(up) => {
                let (down, down_market) =
                    bump_active_volatility(option, market, surface.as_str(), -step)?;
                match (
                    pricer.solve_grid(option, market, as_of, Some(up.grid()))?,
                    pricer.solve_grid(&down, &down_market, as_of, Some(up.grid()))?,
                ) {
                    (Some(base), Some(down)) => {
                        let up = in_scenario(option, up.greeks()?)?;
                        let base = in_scenario(option, base.greeks()?)?;
                        let down = in_scenario(option, down.greeks()?)?;
                        let width = step * VOL_POINTS_PER_ABSOLUTE_VOL;
                        Some(VolatilityGreeks {
                            vanna: (up.delta - down.delta) / (2.0 * width),
                            volga: (up.price - 2.0 * base.price + down.price) / (width * width),
                        })
                    }
                    _ => None,
                }
            }
            None => None,
        }
    } else {
        None
    };
    context.set_ext(CachedVolatilityGreeks {
        curves: Arc::clone(&context.curves),
        as_of: context.as_of,
        vol_bump_bits,
        greeks,
    });
    Ok(greeks)
}

/// Change in value for a one percent spot move and a one point volatility move.
pub(crate) struct CrossGammaCalculator;

impl MetricCalculator for CrossGammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        if let Some(greeks) = volatility_greeks(context)? {
            let option: &EquityOption = context.instrument_as()?;
            let spot =
                scalar_price_amount(context.curves.get_price(&option.spot_id)?, option.currency)?;
            return Ok(greeks.vanna * spot / DECIMAL_TO_PERCENT);
        }
        CrossFactorCalculator::new(make_spot_bumper, make_vol_bumper).calculate(context)
    }
}
