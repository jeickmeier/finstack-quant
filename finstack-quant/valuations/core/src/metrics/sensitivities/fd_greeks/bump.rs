//! Shared bump sizing, validation, CRN seeding, and scratch evaluation helpers
//! for generic finite-difference Greek calculators.

use crate::instruments::Instrument;
use crate::instruments::MarketDependencies;
use crate::metrics::MetricContext;
use crate::metrics::finite_difference::{
    active_minimum_vol, apply_parallel_surface_bumps_in_place, bumped_volatility_override_dyn,
    revert_scratch_bumps, scalar_numeric_value, volatility_override,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;

/// Common random number seed scenario for MC greek calculations.
///
/// Using the same seed for all bump scenarios (up/down/base) ensures that
/// Monte Carlo noise cancels in finite differences, providing stable greeks.
/// This is the standard "common random numbers" (CRN) variance reduction technique.
pub(super) const CRN_SEED_SCENARIO: &str = "greeks_crn";

/// Validate that spot price is positive and finite.
///
/// Returns an error if the spot is non-positive, NaN, or infinite.
pub(super) fn validate_spot(spot: f64, greek_name: &str) -> Result<()> {
    finstack_quant_core::validation::validate_f64_positive(
        spot,
        &format!("spot price for {greek_name}"),
    )
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SpotBump {
    pub(super) relative: f64,
    pub(super) up_width: f64,
    pub(super) down_width: f64,
}

/// Compute a represented relative spot bump without an absolute width floor.
///
/// Validates `0 < bump_fraction < 1` and verifies that the represented nodes
/// satisfy `0 < S_down < S0 < S_up`.
pub(super) fn effective_spot_bump(spot: f64, bump_fraction: f64) -> Result<SpotBump> {
    if !bump_fraction.is_finite() || !(bump_fraction > 0.0 && bump_fraction < 1.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spot bump fraction must be finite and in (0, 1), got {bump_fraction}"
        )));
    }
    let s_up = spot * (1.0 + bump_fraction);
    let s_down = spot * (1.0 - bump_fraction);
    if !s_up.is_finite() || !s_down.is_finite() || s_down <= 0.0 || s_down >= spot || s_up <= spot {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spot bump fraction {bump_fraction} collapsed or inverted represented spot nodes around {spot}"
        )));
    }
    Ok(SpotBump {
        relative: bump_fraction,
        up_width: s_up - spot,
        down_width: spot - s_down,
    })
}

/// Resolve the active grids when the instrument has no scalar override.
fn bumped_vol_surface_ids(
    instrument: &dyn Instrument,
    mut dependencies: MarketDependencies,
    market: &MarketContext,
    metric_name: &str,
) -> Result<Vec<CurveId>> {
    if volatility_override(instrument).is_some() {
        return Ok(Vec::new());
    }
    // The volatility axis follows the same underlying as the spot axis.
    // Keep all grids for that spot and unpaired grids (e.g. a forward).
    // A quanto's FX volatility still enters pricing at its original level.
    if let Some(primary) = dependencies.market_scalar_ids.first() {
        dependencies.volatility_dependencies.retain(|dep| {
            dep.spot_id
                .as_ref()
                .is_none_or(|spot| spot.as_str() == primary)
        });
    }
    if dependencies.volatility_dependencies.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Instrument missing volatility dependencies for {metric_name} calculation"
        )));
    }

    dependencies.grid_vol_surface_ids(market)
}

// First market scalar of the instrument: the spot the spot-bumped greeks move.
pub(super) fn spot_id<'a>(
    dependencies: &'a MarketDependencies,
    greek_name: &str,
) -> Result<&'a String> {
    dependencies.market_scalar_ids.first().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Instrument missing spot_id for {greek_name} calculation"
        ))
    })
}

// Validated level of `spot_id` in `market`.
pub(super) fn current_spot(market: &MarketContext, spot_id: &str, greek_name: &str) -> Result<f64> {
    let spot = scalar_numeric_value(market.get_price(spot_id)?);
    validate_spot(spot, greek_name)?;
    Ok(spot)
}

// Whether the option has expired at `as_of`; its FD higher-order greeks are then zero.
pub(super) fn is_expired(instrument: &dyn Instrument, as_of: Date) -> Result<bool> {
    let expiry = instrument.expiry().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Instrument missing expiry for finite-difference option Greeks".into(),
        )
    })?;
    Ok(as_of >= expiry)
}

/// Guard against NaN / ±Inf leaking out of finite-difference calculations.
pub(super) fn ensure_finite(value: f64, metric_name: &str) -> finstack_quant_core::Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "{metric_name} produced non-finite result: {value}"
        )))
    }
}

pub(super) fn clone_with_crn_seed(instrument: &dyn Instrument) -> Result<Box<dyn Instrument>> {
    // Preserve the instrument's configured seed/profile (never overwrite Sobol
    // profiles, which reject `mc_seed_scenario`) and allow deterministic
    // instruments without mutable overrides.
    Ok(instrument.clone_box())
}

/// Clone of `instrument` seeded with the shared `"greeks_crn"` CRN seed label so base and bumped
/// Monte Carlo reprices share random draws; any caller-set seed label is
/// replaced. Instruments without pricing overrides cannot be Monte Carlo
/// priced and are returned unchanged.
///
/// # Arguments
///
/// * `instrument` - Instrument cloned into a boxed trait object and seeded when
///   pricing overrides are exposed.
#[doc(hidden)]
pub fn clone_with_crn_seed_if_supported(instrument: &dyn Instrument) -> Box<dyn Instrument> {
    let mut seeded = instrument.clone_box();
    if let Some(overrides) = seeded.get_instrument_pricing_overrides_mut() {
        overrides.model_config.mc_seed_scenario = Some(CRN_SEED_SCENARIO.to_string());
    }
    seeded
}

pub(super) fn eval_raw_with_scratch_bumps(
    context: &MetricContext,
    scratch: &mut MarketContext,
    instrument: &dyn Instrument,
    as_of: Date,
    spot_bump: Option<(&str, f64)>,
    vol_bump: Option<(&[CurveId], f64)>,
) -> Result<f64> {
    let bumped_instrument = match vol_bump {
        Some((_, bump_abs)) => bumped_volatility_override_dyn(instrument, bump_abs, false)?,
        None => None,
    };
    let price_token = if let Some((spot_id, bump_fraction)) = spot_bump {
        Some(scratch.apply_price_bump_fraction_in_place(spot_id, bump_fraction)?)
    } else {
        None
    };

    let surface_tokens = match vol_bump.filter(|_| bumped_instrument.is_none()) {
        Some((vol_surface_ids, bump_abs)) => {
            match apply_parallel_surface_bumps_in_place(scratch, vol_surface_ids, bump_abs) {
                Ok(tokens) => Some(tokens),
                Err(err) => {
                    if let Some(token) = price_token {
                        scratch.revert_scratch_bump(token)?;
                    }
                    return Err(err);
                }
            }
        }
        None => None,
    };

    let value = context.reprice_instrument_raw(
        bumped_instrument.as_deref().unwrap_or(instrument),
        scratch,
        as_of,
    );
    if let Some(tokens) = surface_tokens {
        revert_scratch_bumps(scratch, tokens)?;
    }
    if let Some(token) = price_token {
        scratch.revert_scratch_bump(token)?;
    }
    value
}

/// One instrument, market and pricing dispatch per metric context. Only the
/// effective step can differ between calculators on the same axis (notably
/// when volga narrows its stencil near zero volatility).
#[derive(Clone, Copy, Default)]
struct FdPrices {
    base: Option<f64>,
    spot: Option<CentralPair>,
    vol: Option<CentralPair>,
}

#[derive(Clone)]
pub(super) struct FdSetup {
    pub(super) seeded: std::sync::Arc<dyn Instrument>,
    pub(super) spot_id: Option<String>,
    pub(super) vol_surface_ids: Option<Vec<CurveId>>,
    pub(super) min_vol: Option<Option<f64>>,
}

#[derive(Clone, Copy)]
struct CentralPair {
    step: f64,
    up: f64,
    down: f64,
}

pub(super) enum Axis<'a> {
    Spot(&'a str),
    Vol(&'a [CurveId]),
}

pub(super) fn cached_spot_and_surfaces(
    context: &mut MetricContext,
    need_spot: bool,
    need_vol: bool,
    greek_name: &str,
) -> Result<FdSetup> {
    let mut setup = if let Some(existing) = context.ext::<FdSetup>() {
        existing.clone()
    } else {
        FdSetup {
            seeded: std::sync::Arc::from(clone_with_crn_seed(context.instrument.as_ref())?),
            spot_id: None,
            vol_surface_ids: None,
            min_vol: None,
        }
    };

    let missing_spot = need_spot && setup.spot_id.is_none();
    let missing_vol = need_vol && setup.vol_surface_ids.is_none();
    let mut changed = context.ext::<FdSetup>().is_none();

    if missing_spot || missing_vol {
        let deps = context.instrument.market_dependencies()?;
        if missing_spot {
            setup.spot_id = Some(spot_id(&deps, greek_name)?.clone());
            changed = true;
        }
        if missing_vol {
            let ids = bumped_vol_surface_ids(
                context.instrument.as_ref(),
                deps,
                &context.curves,
                greek_name,
            )?;
            let min_vol = active_minimum_vol(context.instrument.as_ref(), &context.curves, &ids)?;
            setup.vol_surface_ids = Some(ids);
            setup.min_vol = Some(min_vol);
            changed = true;
        }
    }

    if changed {
        context.set_ext(setup.clone());
    }

    Ok(setup)
}

/// The reported base value may be rounded or use another Monte Carlo seed.
pub(super) fn seeded_base(context: &mut MetricContext, seeded: &dyn Instrument) -> Result<f64> {
    let mut prices = context.ext::<FdPrices>().copied().unwrap_or_default();
    if let Some(base) = prices.base {
        return Ok(base);
    }
    let base = context.reprice_instrument_raw(seeded, &context.curves, context.as_of)?;
    prices.base = Some(base);
    context.set_ext(prices);
    Ok(base)
}

pub(super) fn central_prices(
    context: &mut MetricContext,
    seeded: &dyn Instrument,
    axis: Axis<'_>,
    step: f64,
) -> Result<(f64, f64)> {
    let mut prices = context.ext::<FdPrices>().copied().unwrap_or_default();
    let slot = match axis {
        Axis::Spot(_) => &mut prices.spot,
        Axis::Vol(_) => &mut prices.vol,
    };
    if let Some(pair) = slot.as_ref()
        && pair.step.to_bits() == step.to_bits()
    {
        return Ok((pair.up, pair.down));
    }
    let (up, down) = context.with_market_scratch(|context, scratch| {
        let mut reprice = |shift| {
            let (spot, vol) = match axis {
                Axis::Spot(id) => (Some((id, shift)), None),
                Axis::Vol(ids) => (None, Some((ids, shift))),
            };
            eval_raw_with_scratch_bumps(context, scratch, seeded, context.as_of, spot, vol)
        };
        Ok((reprice(step)?, reprice(-step)?))
    })?;
    *slot = Some(CentralPair { step, up, down });
    context.set_ext(prices);
    Ok((up, down))
}
