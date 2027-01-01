//! Charm and color calculators for equity options.
//!
//! Both are one-day forward differences of a spot greek:
//!
//! - Charm (∂²V/∂S∂t, delta decay) ≈ (Delta(t+h) − Delta(t)) / h
//! - Color (∂³V/∂S²∂t, gamma decay) ≈ (Gamma(t+h) − Gamma(t)) / h
//!
//! Delta and gamma are taken at the valuation date and one calendar day later:
//! from the solved grid for the PDE models, and from central spot-bump
//! stencils for every other model.

use super::pde_grid::spot_greeks;
use crate::equity_option::EquityOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::bump_scalar_price;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Charm calculator for equity options.
pub(crate) struct CharmCalculator;

impl MetricCalculator for CharmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        spot_greek_decay(context, SpotGreek::Delta)
    }
}

/// Color calculator for equity options.
pub(crate) struct ColorCalculator;

impl MetricCalculator for ColorCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        spot_greek_decay(context, SpotGreek::Gamma)
    }
}

/// Spot greek whose one-day decay is measured.
#[derive(Clone, Copy)]
enum SpotGreek {
    /// Central first difference in spot (charm).
    Delta,
    /// Central second difference in spot (color).
    Gamma,
}

/// Forward difference of `greek` across `theta_period(context)`, annualized on
/// the option's `day_count`.
///
/// Returns `0.0` at or after expiry/exercise, and returns a validation error
/// when the configured roll approaches or crosses expiry (`t < 2 * h_years`).
fn spot_greek_decay(context: &MetricContext, greek: SpotGreek) -> Result<f64> {
    let option: &EquityOption = context.instrument_as()?;
    if option
        .exercise
        .is_some_and(|exercise| exercise.date <= context.as_of)
    {
        return Ok(0.0);
    }
    let as_of = context.as_of;

    let t = option.day_count.year_fraction(
        as_of,
        option.expiry,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    if t <= 0.0 {
        return Ok(0.0);
    }

    let current_spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            context.curves.get_price(&option.spot_id)?,
            option.currency,
        )?;

    let bump_fraction = super::spot_bump_decimal(context, option, current_spot)?;

    let period =
        finstack_quant_valuations_core::metrics::sensitivities::theta::theta_period(context);
    let rolled_date =
        finstack_quant_valuations_core::metrics::sensitivities::theta::calculate_theta_date(
            as_of, period, None,
        )?;
    let h_years = option.day_count.year_fraction(
        as_of,
        rolled_date,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    if h_years <= 0.0 || t < 2.0 * h_years {
        return Err(finstack_quant_core::Error::Validation(format!(
            "charm/color unavailable: theta roll ({h_years:.6}y) crosses or approaches expiry (t={t:.6}y)"
        )));
    }

    let held = option.theta_observed_state(
        &context.curves,
        as_of,
        rolled_date,
        context
            .pricing_model()
            .unwrap_or_else(|| option.default_model()),
    )?;
    let rolled = held.as_deref().unwrap_or(option);
    let rolled_curves = super::selected_model::re_anchor_stochastic_vol(
        context.curves.condition_from(as_of, rolled_date)?,
        &option.underlying_ticker,
        as_of,
        rolled_date,
    )?;
    if let Some(rolled) = rolled.as_any().downcast_ref::<EquityOption>()
        && let (Some(now), Some(later)) = (
            spot_greeks(context, option, &context.curves, as_of)?,
            spot_greeks(context, rolled, &rolled_curves, rolled_date)?,
        )
    {
        return Ok(match greek {
            SpotGreek::Delta => (later.delta - now.delta) / h_years,
            SpotGreek::Gamma => (later.gamma - now.gamma) / h_years,
        });
    }
    let spot_greek_at = |instrument: &dyn Instrument,
                         curves: &finstack_quant_core::market_data::context::MarketContext,
                         date,
                         base_pv: f64|
     -> Result<f64> {
        let curves_up = bump_scalar_price(curves, &option.spot_id, bump_fraction)?;
        let curves_down = bump_scalar_price(curves, &option.spot_id, -bump_fraction)?;
        let s_up =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves_up.get_price(&option.spot_id)?,
                option.currency,
            )?;
        let s_down =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves_down.get_price(&option.spot_id)?,
                option.currency,
            )?;
        let h_up = s_up - current_spot;
        let h_down = current_spot - s_down;
        if !(h_up.is_finite() && h_down.is_finite() && h_up > 0.0 && h_down > 0.0 && s_down > 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "charm/color spot stencil must be positive and strictly ordered (got [{s_down}, {current_spot}, {s_up}])"
            )));
        }
        let pv_up = context.reprice_instrument_raw(instrument, &curves_up, date)?;
        let pv_down = context.reprice_instrument_raw(instrument, &curves_down, date)?;
        Ok(match greek {
            SpotGreek::Delta => (pv_up - pv_down) / (s_up - s_down),
            SpotGreek::Gamma => {
                (2.0 / (h_up + h_down)) * ((pv_up - base_pv) / h_up - (base_pv - pv_down) / h_down)
            }
        })
    };

    let base_pv = match greek {
        SpotGreek::Delta => 0.0,
        SpotGreek::Gamma => context.reprice_instrument_raw(option, &context.curves, as_of)?,
    };
    let greek_t = spot_greek_at(option, &context.curves, as_of, base_pv)?;

    let base_pv_future = match greek {
        SpotGreek::Delta => 0.0,
        SpotGreek::Gamma => context.reprice_instrument_raw(rolled, &rolled_curves, rolled_date)?,
    };
    let greek_t_future = spot_greek_at(rolled, &rolled_curves, rolled_date, base_pv_future)?;

    Ok((greek_t_future - greek_t) / h_years)
}
