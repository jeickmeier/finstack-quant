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
use finstack_quant_models::volatility::variance_replication::{
    carr_madan_forward_variance, carr_madan_option_evaluations, replication_quote_time,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PendingVarianceInterval, PendingVarianceSummary, PreparedVarianceSchedule,
    check_replication_work_cap, project_pending_close_to_close,
};
use std::sync::Arc;

pub(crate) fn require_live_basis(inst: &FxVarianceSwap) -> Result<()> {
    if inst.publication.basis != "raw" {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' live quotes require raw FX levels, incompatible with observation basis '{}'",
            inst.id, inst.publication.basis
        )));
    }
    Ok(())
}

enum VariationSource {
    Flat { volatility: f64 },
    Surface { spot: f64, surface: Arc<VolSurface> },
}

struct VarianceReplicationContext {
    calendar: &'static dyn finstack_quant_core::dates::HolidayCalendar,
    fixing_value_lag_days: u32,
    spot: Option<f64>,
    source: VariationSource,
    dom: Arc<DiscountCurve>,
    foreign: Arc<DiscountCurve>,
}

impl VarianceReplicationContext {
    fn load(
        inst: &FxVarianceSwap,
        context: &MarketContext,
        as_of: Date,
        need_spot: bool,
    ) -> Result<Self> {
        let dom = context.get_discount(inst.domestic_discount_curve_id.as_str())?;
        let foreign = context.get_discount(inst.foreign_discount_curve_id.as_str())?;
        if as_of < dom.base_date() || as_of < foreign.base_date() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FX variance valuation date {as_of} precedes a discount curve base date"
            )));
        }
        let (source, spot) = if let Some(vol) = inst
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
        {
            if !vol.is_finite() || vol < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxVarianceSwap '{}' implied-volatility override must be finite and non-negative, got {vol}",
                    inst.id
                )));
            }
            let spot = need_spot
                .then(|| inst.spot_rate(context, as_of))
                .transpose()?;
            (VariationSource::Flat { volatility: vol }, spot)
        } else {
            let spot = inst.spot_rate(context, as_of)?;
            let surface = context.get_surface(inst.vol_surface_id.as_str())?;
            surface.require_quote_type(VolQuoteType::BlackLognormal)?;
            surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
            (VariationSource::Surface { spot, surface }, Some(spot))
        };
        Ok(Self {
            calendar: crate::market_inputs::joint_calendar(
                &inst.base_calendar_id,
                &inst.quote_calendar_id,
            )?,
            fixing_value_lag_days: inst.fixing_value_lag_days,
            spot,
            source,
            dom,
            foreign,
        })
    }

    // Model and quote clocks stop at the fixing. FX carry is between
    // reference value dates for the quoted pair, including its spot lag.
    fn value_date(&self, fixing: Date) -> Result<Date> {
        if self.fixing_value_lag_days == 0 {
            return Ok(fixing);
        }
        crate::market_inputs::spot_date_from_lag(fixing, self.fixing_value_lag_days, self.calendar)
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
    let projected = schedule.projection_intervals()?;
    require_live_basis(inst)?;
    let need_spot = projected.iter().any(|interval| interval.begun);
    let ctx = VarianceReplicationContext::load(inst, context, as_of, need_spot)?;
    if let VariationSource::Surface { surface, .. } = &ctx.source {
        check_replication_work_cap(
            schedule.replication_endpoints()?,
            carr_madan_option_evaluations(surface.secondary_values().len())?,
        )?;
    }

    let mut intervals = Vec::with_capacity(schedule.pending_intervals());
    let mut prior_boundary = None;
    for interval in projected {
        let start = interval.start;
        let end = interval.end;
        let start_variation = match prior_boundary {
            Some((date, variation)) if date == start => variation,
            _ => cumulative_variation_with_ctx(inst, &ctx, as_of, start)?,
        };
        let end_variation = cumulative_variation_with_ctx(inst, &ctx, as_of, end)?;
        prior_boundary = Some((end, end_variation));
        let value_start = ctx.value_date(start)?;
        let value_end = ctx.value_date(end)?;
        let carry = stable_positive_log_ratio(
            ctx.foreign.df_between_dates(value_start, value_end)?,
            ctx.dom.df_between_dates(value_start, value_end)?,
        )?;
        let partial_return = if interval.begun {
            let spot = ctx.spot.ok_or_else(|| {
                finstack_quant_core::Error::Validation("FX variance missing live spot".into())
            })?;
            let last_fixing = historical_prices.last().copied().ok_or_else(|| {
                finstack_quant_core::Error::Validation("FX variance missing latest fixing".into())
            })?;
            stable_positive_log_ratio(spot, last_fixing)?
        } else {
            0.0
        };
        intervals.push(PendingVarianceInterval::strip(
            partial_return + carry,
            start_variation,
            end_variation,
        )?);
    }
    project_pending_close_to_close(&intervals, annualization_factor(inst))
}

fn cumulative_variation_with_ctx(
    inst: &FxVarianceSwap,
    ctx: &VarianceReplicationContext,
    as_of: Date,
    end: Date,
) -> Result<f64> {
    if end == as_of {
        return Ok(0.0);
    }
    let t = inst
        .day_count
        .year_fraction(as_of, end, DayCountContext::default())?;
    let annualized = match &ctx.source {
        VariationSource::Flat { volatility } => volatility * volatility,
        VariationSource::Surface { spot, surface } => {
            let quote_time =
                replication_quote_time(surface, as_of, end, t, inst.theta_observations.opening)?;
            let (_, r_d, _, r_f) = crate::market_inputs::discount_rates_for_curves(
                ctx.dom.as_ref(),
                ctx.foreign.as_ref(),
                ctx.value_date(as_of)?,
                ctx.value_date(end)?,
                t,
                "FxVarianceSwap",
            )?;
            let fwd = *spot * ((r_d - r_f) * t).exp();
            let strikes = surface.secondary_values();
            let vol_fn = |_: f64, k: f64| {
                let quoted = finstack_quant_models::volatility::get_surface_vol_clamped(
                    surface, quote_time, k,
                )?;
                Ok(quoted * (quote_time / t).sqrt())
            };
            let bs_fn = |strike: f64, volatility: f64, option_type: OptionType| {
                bs_price(&OptionMarketParams {
                    spot: *spot,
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
            })?
        }
    };
    let integrated = annualized * t;
    if !integrated.is_finite() || (integrated == 0.0 && annualized != 0.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' integrated variation is unrepresentable at {end}",
            inst.id
        )));
    }
    Ok(integrated)
}

pub(crate) fn remaining_forward_variance(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Option<f64>> {
    let schedule = prepare_schedule(inst, as_of)?;
    if schedule.is_complete() {
        super::validate_history(inst, context, &schedule)?;
        return Ok(None);
    }
    require_close_to_close_forecast(inst)?;
    let prices = load_close_history_for_schedule(inst, context, &schedule)?;
    let summary = project_pending_summary(inst, context, as_of, &schedule, &prices)?;
    Ok(Some(summary.annualized_variance()?))
}
