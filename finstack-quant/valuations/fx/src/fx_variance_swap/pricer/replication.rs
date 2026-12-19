//! Forward variance projection and Carr-Madan smile replication for FX variance swaps.

use super::{annualization_factor, load_close_history_for_schedule, prepare_schedule};
use crate::fx_variance_swap::FxVarianceSwap;
use finstack_quant_core::market_data::{
    surfaces::VolSurface, term_structures::DiscountCurve, traits::Discounting,
};
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::{
    Result,
    dates::{Date, DayCountContext},
    market_data::{
        context::MarketContext,
        surfaces::{VolQuoteType, VolSurfaceAxis},
    },
};
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PendingVarianceInterval, PendingVarianceSummary, PreparedVarianceSchedule,
    check_replication_work_cap, project_pending_close_to_close,
};
use std::sync::Arc;

struct VarianceReplicationContext {
    spot: f64,
    surface: Arc<VolSurface>,
    dom: Arc<DiscountCurve>,
    foreign: Arc<DiscountCurve>,
}

impl VarianceReplicationContext {
    fn load(inst: &FxVarianceSwap, context: &MarketContext, as_of: Date) -> Result<Self> {
        let dom = context.get_discount(inst.domestic_discount_curve_id.as_str())?;
        let foreign = context.get_discount(inst.foreign_discount_curve_id.as_str())?;
        let spot = inst.spot_rate(context, as_of)?;
        if !spot.is_finite() || spot <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FX variance forecast requires finite positive spot".into(),
            ));
        }
        let surface = context.get_surface(inst.vol_surface_id.as_str())?;
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        Ok(Self {
            spot,
            surface,
            dom,
            foreign,
        })
    }
}

pub(super) fn require_close_to_close_forecast(inst: &FxVarianceSwap) -> Result<()> {
    if inst.realized_var_method.requires_ohlc() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FX variance swap '{}': pre-settlement forecasting is supported only for close_to_close; {} requires an estimator-specific OHLC forecast model. Fully observed settlement remains supported.",
            inst.id, inst.realized_var_method,
        )));
    }
    Ok(())
}

/// Gaussian independent-increment projection calibrated to the smile-replicated
/// cumulative expected quadratic variation. Rates are deterministic domestic
/// and foreign discount curves. For each unsettled return, `E[R²] = q + m²`,
/// where m includes log FX carry, -q/2, and the observed partial return.
///
/// This is exact for deterministic instantaneous variance and deterministic
/// rates. A vanilla smile alone does not identify forward log-return second
/// moments under general stochastic volatility or stochastic rates; there is
/// no claim that this projection supplies that missing joint distribution.
pub(super) fn project_pending_summary(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
    historical_prices: &[f64],
) -> Result<PendingVarianceSummary> {
    require_close_to_close_forecast(inst)?;
    let ctx = VarianceReplicationContext::load(inst, context, as_of)?;
    check_replication_work_cap(
        schedule.pending_intervals(),
        ctx.surface.secondary_values().len(),
    )?;

    let mut intervals = Vec::with_capacity(schedule.pending_intervals());
    let mut prior_boundary = None;
    for window in schedule
        .dates()
        .windows(2)
        .filter(|window| window[1] > as_of)
    {
        let start = window[0].max(as_of);
        let end = window[1];
        let start_variation = match prior_boundary {
            Some((date, variation)) if date == start => variation,
            _ => cumulative_variation_with_ctx(inst, &ctx, as_of, start)?,
        };
        let end_variation = cumulative_variation_with_ctx(inst, &ctx, as_of, end)?;
        prior_boundary = Some((end, end_variation));
        let variance_increment = end_variation - start_variation;
        if variance_increment < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FX variance swap '{}': negative forward variation {variance_increment} over {start} to {end}; check smile calendar consistency and replication grid",
                inst.id,
            )));
        }
        let carry = stable_positive_log_ratio(
            ctx.foreign.df_between_dates(start, end)?,
            ctx.dom.df_between_dates(start, end)?,
        )?;
        let partial_return = if window[0] <= as_of {
            let last_fixing = historical_prices.last().copied().ok_or_else(|| {
                finstack_quant_core::Error::Validation("FX variance missing latest fixing".into())
            })?;
            stable_positive_log_ratio(ctx.spot, last_fixing)?
        } else {
            0.0
        };
        intervals.push(PendingVarianceInterval {
            log_forward_ratio: partial_return + carry,
            variance_increment,
        });
    }
    project_pending_close_to_close(&intervals, annualization_factor(inst))
}

fn cumulative_variation_with_ctx(
    inst: &FxVarianceSwap,
    ctx: &VarianceReplicationContext,
    as_of: Date,
    end: Date,
) -> Result<f64> {
    if end <= as_of {
        return Ok(0.0);
    }
    let t = inst
        .day_count
        .year_fraction(as_of, end, DayCountContext::default())?;
    Ok(replicated_variance_with_ctx(inst, ctx, as_of, end)? * t)
}

#[cfg(test)]
pub(super) fn cumulative_variation(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    end: Date,
) -> Result<f64> {
    let ctx = VarianceReplicationContext::load(inst, context, as_of)?;
    cumulative_variation_with_ctx(inst, &ctx, as_of, end)
}

pub(crate) fn remaining_forward_variance(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Option<f64>> {
    let schedule = prepare_schedule(inst, as_of)?;
    if schedule.is_complete() {
        return Ok(None);
    }
    let prices = load_close_history_for_schedule(inst, context, as_of, &schedule)?;
    let summary = project_pending_summary(inst, context, as_of, &schedule, &prices)?;
    Ok(Some(summary.annualized_variance))
}

#[cfg(test)]
pub(super) fn replicated_variance_to(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    final_observation_date: Date,
) -> Result<f64> {
    let ctx = VarianceReplicationContext::load(inst, context, as_of)?;
    replicated_variance_with_ctx(inst, &ctx, as_of, final_observation_date)
}

/// Smile-replicated annualized quadratic variation from as-of to one boundary.
fn replicated_variance_with_ctx(
    inst: &FxVarianceSwap,
    ctx: &VarianceReplicationContext,
    as_of: Date,
    final_observation_date: Date,
) -> Result<f64> {
    let t =
        inst.day_count
            .year_fraction(as_of, final_observation_date, DayCountContext::default())?;
    if t <= 0.0 {
        return Ok(0.0);
    }

    let (_, r_d, _, r_f) = crate::market_inputs::discount_rates_for_curves(
        ctx.dom.as_ref(),
        ctx.foreign.as_ref(),
        as_of,
        final_observation_date,
        t,
        "FxVarianceSwap",
    )?;
    let fwd = ctx.spot * ((r_d - r_f) * t).exp();
    let strikes = ctx.surface.secondary_values();
    let vol_fn = |t_exp: f64, k: f64| {
        finstack_quant_models::volatility::get_surface_vol_clamped(&ctx.surface, t_exp, k)
    };
    let bs_fn = |strike: f64, volatility: f64, option_type: OptionType| {
        bs_price(&OptionMarketParams {
            spot: ctx.spot,
            strike,
            rate: r_d,
            dividend_yield: r_f,
            volatility,
            time_to_expiry: t,
            option_type,
        })
    };
    carr_madan_forward_variance(strikes, fwd, r_d, t, vol_fn, bs_fn).map_err(|error| {
        finstack_quant_core::Error::Calibration {
            message: format!(
                "FX variance swap '{}': Carr-Madan replication failed. {error}. The supplied vol surface \
             must contain valid OTM put and call wings around forward {fwd} at maturity {t:.4}y \
             (received {} strikes); ATM-vol² fallback is disabled because it discards smile risk.",
                inst.id(),
                strikes.len()
            ),
            category: "fx_variance_swap_replication".to_string(),
        }
    })
}
