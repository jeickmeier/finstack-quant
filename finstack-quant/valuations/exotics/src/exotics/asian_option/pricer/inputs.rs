//! Dated observations, payment discounting and shared Black-Scholes inputs.

use super::schedule::observed_fixings;
use crate::exotics::asian_option::types::{AsianMcEstimator, AsianOption};
use crate::exotics::bs_gbm::BlackScholesInputsDf;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_models::monte_carlo::process::gbm::DriftSchedule;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};
use finstack_quant_valuations_core::pricer::ModelKey;

/// Exact simulation grid and one event index for every future fixing.
/// Repeated indices retain contractual observations sharing a model time.
#[derive(Debug)]
pub(in crate::exotics::asian_option) struct FixingGrid {
    pub(in crate::exotics::asian_option) time_grid: finstack_quant_core::math::time_grid::TimeGrid,
    pub(in crate::exotics::asian_option) fixing_steps: Vec<usize>,
}

#[cfg(test)]
impl FixingGrid {
    pub(super) fn future_times(&self) -> Vec<f64> {
        self.fixing_steps
            .iter()
            .map(|&step| self.time_grid.get_times()[step])
            .collect()
    }
}

/// Insert contractual fixing times into the simulation grid, retaining their
/// multiplicity when the instrument's day count maps dates to the same time.
pub(in crate::exotics::asian_option) fn map_fixings_to_steps(
    fixing_dates: &[Date],
    day_count: finstack_quant_core::dates::DayCount,
    as_of: Date,
    known: Date,
    t: f64,
    config: &PathDependentPricerConfig,
) -> finstack_quant_core::Result<FixingGrid> {
    let fixing_times = fixing_dates
        .iter()
        .filter(|&&date| date > known)
        .map(|&date| day_count.year_fraction(as_of, date, DayCountContext::default()))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    let time_grid = config.build_time_grid(t, &fixing_times)?;
    let fixing_steps = fixing_times
        .iter()
        .map(|&time| time_grid.get_index(time))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    Ok(FixingGrid {
        time_grid,
        fixing_steps,
    })
}

/// Settle only a fully observed contract. Calendar dates determine whether
/// a payment discount is still due, even when the model clock has collapsed.
pub(in crate::exotics::asian_option) fn fixed_value(
    inst: &AsianOption,
    market: &MarketContext,
    as_of: Date,
    selected: ModelKey,
) -> Result<Option<Money>> {
    let config = &inst.instrument_pricing_overrides.model_config;
    if selected == ModelKey::MonteCarloGBM {
        match inst.mc_estimator {
            None => {
                return Err(Error::Validation(
                    "AsianOption GBM Monte Carlo requires an explicit mc_estimator election (plain_gbm or geometric_control_variate)".into(),
                ));
            }
            Some(AsianMcEstimator::PlainGbm) if config.asian_control_pilot_groups.is_some() => {
                return Err(Error::Validation(
                    "AsianOption with mc_estimator = plain_gbm cannot set asian_control_pilot_groups"
                        .into(),
                ));
            }
            Some(AsianMcEstimator::GeometricControlVariate) => {
                if inst.averaging_method != AveragingMethod::Arithmetic {
                    return Err(Error::Validation(
                        "Asian geometric control requires arithmetic averaging".into(),
                    ));
                }
                if config.asian_control_pilot_groups.is_none() {
                    return Err(Error::Validation(
                        "AsianOption with mc_estimator = geometric_control_variate requires explicit model_config.asian_control_pilot_groups".into(),
                    ));
                }
            }
            Some(AsianMcEstimator::PlainGbm) => {}
        }
    } else if config.asian_control_pilot_groups.is_some() {
        return Err(Error::Validation(
            "Asian geometric control requires arithmetic GBM Monte Carlo".into(),
        ));
    }
    let due = inst.effective_payment_date();
    if !PaymentDisposition::payable(inst.payment_status, due, as_of)? {
        inst.validate_invariants()?;
        return Ok(Some(Money::zero(inst.currency)));
    }
    let known = market.get_information_date(as_of);
    inst.validate_past_fixings_at(known)?;
    if let Some(&next) = inst.fixing_dates.iter().find(|&&date| date > known) {
        let time = inst
            .day_count
            .year_fraction(as_of, next, DayCountContext::default())?;
        if !time.is_finite() || time <= 0.0 {
            return Err(Error::Validation(format!(
                "AsianOption pending fixing on {next} requires positive model time"
            )));
        }
        return Ok(None);
    }
    let (payment_time, payment_df) = if as_of < due {
        let time = inst
            .day_count
            .year_fraction(as_of, due, DayCountContext::default())?;
        let discount = market.get_discount(inst.discount_curve_id.as_str())?;
        (time, discount.df_between_dates(as_of, due)?)
    } else {
        (0.0, 1.0)
    };
    let premium = asian_option_price(&AsianPriceParams {
        strike: inst.strike,
        option_type: inst.option_type,
        averaging: inst.averaging_method,
        volatility: 0.0,
        payment_time,
        payment_df,
        observed_fixings: observed_fixings(&inst.past_fixings, known),
        projected_fixings: Vec::new(),
    })?;
    Money::from_model_value(
        premium * inst.quantity * inst.position.sign(),
        inst.currency,
    )
    .map(Some)
}

/// The same contractual levels drive the analytical model and the GBM control.
/// Each fixing has its own dated financing factor, independent of payment.
pub(super) fn live_inputs(
    inst: &AsianOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<(BlackScholesInputsDf, AsianPriceParams)> {
    let known = market.get_information_date(as_of);
    let bs = crate::exotics::bs_gbm::collect_bs_inputs(
        market,
        as_of,
        crate::exotics::bs_gbm::BsMarketInputSpec {
            context_label: "AsianOption",
            day_count: inst.day_count,
            expiry: inst.expiry,
            discount_curve_id: &inst.discount_curve_id,
            spot_id: &inst.spot_id,
            vol_surface_id: &inst.vol_surface_id,
            div_yield_id: inst.div_yield_id.as_ref(),
            currency: inst.currency,
            market_quotes: &inst.instrument_pricing_overrides.market_quotes,
            vol_surface_extrapolation: inst
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            vol_strike: Some(inst.strike),
        },
    )?;
    let discount = market.get_discount(inst.discount_curve_id.as_str())?;
    let due = inst.effective_payment_date();
    let payment_time = inst
        .day_count
        .year_fraction(as_of, due, DayCountContext::default())?;
    let payment_df = discount.df_between_dates(as_of, due)?;
    let projected_fixings = inst
        .fixing_dates
        .iter()
        .filter(|&&date| date > known)
        .map(|&date| {
            let time = inst
                .day_count
                .year_fraction(as_of, date, DayCountContext::default())?;
            let df = discount.df_between_dates(as_of, date)?;
            let forward = bs.spot * (-bs.q * time).exp() / df;
            Ok(AsianProjection { time, forward })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((
        bs,
        AsianPriceParams {
            strike: inst.strike,
            option_type: inst.option_type,
            averaging: inst.averaging_method,
            volatility: bs.sigma,
            payment_time,
            payment_df,
            observed_fixings: observed_fixings(&inst.past_fixings, known),
            projected_fixings,
        },
    ))
}

/// Exact GBM needs only the distinct fixing times and the terminal knot.
/// Tied slots share the first dated forward's shock with their own scale.
pub(super) fn gbm_schedule(
    bs: &BlackScholesInputsDf,
    fixings: &[AsianProjection],
) -> Result<(FixingGrid, DriftSchedule, Vec<f64>)> {
    let mut times = vec![0.0];
    let mut cumulative = vec![0.0];
    let mut fixing_steps = Vec::with_capacity(fixings.len());
    let mut multipliers = Vec::with_capacity(fixings.len());
    let mut reference = bs.spot;
    for fixing in fixings {
        let time = fixing.time;
        if !(time > 0.0 && time <= bs.t) {
            return Err(Error::Validation(
                "AsianOption fixing must have positive model time no later than payment".into(),
            ));
        }
        if times.last() != Some(&time) {
            reference = fixing.forward;
            times.push(time);
            cumulative.push(finstack_quant_core::math::stable_positive_log_ratio(
                reference, bs.spot,
            )?);
        }
        fixing_steps.push(times.len() - 1);
        multipliers.push(fixing.forward / reference);
    }
    if times.last() != Some(&bs.t) {
        times.push(bs.t);
        cumulative.push(-bs.df.ln() - bs.q * bs.t);
    }
    let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(times.clone())?;
    let drift = DriftSchedule::new(times, cumulative)?;
    Ok((
        FixingGrid {
            time_grid,
            fixing_steps,
        },
        drift,
        multipliers,
    ))
}
