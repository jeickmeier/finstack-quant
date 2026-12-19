//! FX variance swap pricing and observation engine.

use crate::fx_variance_swap::FxVarianceSwap;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{
    Result, dates::Date, market_data::context::MarketContext, math::stats::RealizedVarMethod,
    money::Money,
};
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    OhlcHistory, OhlcSeriesIds, PreparedVarianceSchedule, VarianceObservationInput,
    blend_realized_and_pending_variance, evaluate_realized_variance, load_close_history,
    load_ohlc_history,
};

use super::replication;

pub(crate) fn compute_pv(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let schedule = prepare_schedule(inst, as_of)?;
    let final_observation = schedule.dates().last().copied().unwrap_or(inst.maturity);
    let settlement_date = inst.settlement_date.unwrap_or(final_observation);
    if as_of > settlement_date {
        return Ok(Money::from((0_i64, inst.notional.currency())));
    }
    inst.validate_as_of_with_dates(context, as_of, final_observation, settlement_date)?;

    let dom = context.get_discount(inst.domestic_discount_curve_id.as_str())?;
    let expected_var = expected_variance_with_schedule(inst, context, as_of, &schedule)?;
    let df = dom.df_between_dates(as_of, settlement_date)?;
    inst.payoff(expected_var)?.checked_mul_f64(df)
}

pub(crate) fn prepare_schedule(
    inst: &FxVarianceSwap,
    as_of: Date,
) -> Result<PreparedVarianceSchedule> {
    PreparedVarianceSchedule::prepare(observation_dates(inst)?, as_of, inst.realized_var_method)
}

pub(crate) fn observation_dates(inst: &FxVarianceSwap) -> Result<Vec<Date>> {
    finstack_quant_valuations_core::instruments::pricing::variance_observations::variance_observation_dates(
        inst.start_date,
        inst.maturity,
        inst.observation_frequency,
        inst.observation_business_day_convention,
        inst.observation_end_of_month,
        finstack_quant_valuations_core::instruments::pricing::variance_observations::VarianceCalendar::Joint {
            base: &inst.base_calendar_id,
            quote: &inst.quote_calendar_id,
        },
    )
}

pub(crate) fn annualization_factor(inst: &FxVarianceSwap) -> f64 {
    finstack_quant_valuations_core::instruments::pricing::variance_observations::annualization_factor(
        inst.observation_frequency,
        inst.trading_days_per_year,
    )
}

pub(crate) fn realized_fraction_by_observations(inst: &FxVarianceSwap, as_of: Date) -> Result<f64> {
    finstack_quant_valuations_core::instruments::pricing::variance_observations::realized_sample_fraction(
        &observation_dates(inst)?,
        as_of,
        inst.realized_var_method,
    )
}

pub(super) fn load_close_history_for_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<Vec<f64>> {
    let close_id = inst.close_series_or_pair_id();
    if inst.theta_observations.is_empty() {
        let closes = load_close_history(schedule, context, &close_id, as_of)?;
        if !closes.is_empty() || schedule.completed_dates().is_empty() {
            return Ok(closes);
        }
        return Ok(vec![inst.spot_rate(context, as_of)?]);
    }
    let series = context.get_series(&close_id).ok();
    schedule
        .completed_dates()
        .iter()
        .map(|&date| {
            if let Some(val) = series.and_then(|s| s.get_value_exact(date).ok()) {
                return Ok(val);
            }
            if let Some(val) = inst
                .theta_observations
                .iter()
                .find_map(|&(d, v)| (d == date).then_some(v))
            {
                return Ok(val);
            }
            Err(finstack_quant_core::Error::Validation(format!(
                "variance schedule has {} past observation dates but no historical price data \
                 is available in series '{close_id}' before/at {as_of}",
                schedule.completed_dates().len()
            )))
        })
        .collect()
}

/// Load aligned OHLC histories from the market context for OHLC-based estimators.
///
/// Returns `Err(Validation)` if any required series ID is missing.
pub(super) fn load_ohlc_for_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<(OhlcHistory, Option<f64>)> {
    let default_close = inst.close_series_or_pair_id();

    let method_label = inst.realized_var_method;
    let inst_id = inst.id.as_str().to_owned();

    let open_id = inst.open_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{inst_id}': 'open_series_id' is required for \
             realized_var_method={method_label}. Set the corresponding *_series_id field."
        ))
    })?;
    let high_id = inst.high_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{inst_id}': 'high_series_id' is required for \
             realized_var_method={method_label}. Set the corresponding *_series_id field."
        ))
    })?;
    let low_id = inst.low_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{inst_id}': 'low_series_id' is required for \
             realized_var_method={method_label}. Set the corresponding *_series_id field."
        ))
    })?;

    load_ohlc_history(
        schedule,
        context,
        OhlcSeriesIds {
            open: open_id,
            high: high_id,
            low: low_id,
            close: &default_close,
        },
        inst.previous_close_date,
    )
}

pub(crate) fn partial_realized_variance(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Option<f64>> {
    let schedule = prepare_schedule(inst, as_of)?;
    partial_realized_variance_with_schedule(inst, context, as_of, &schedule)
}

pub(super) fn partial_realized_variance_with_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<Option<f64>> {
    let annualization_factor = annualization_factor(inst);
    if inst.realized_var_method.requires_ohlc() {
        let (history, previous_close) = load_ohlc_for_schedule(inst, context, schedule)?;
        return evaluate_realized_variance(
            inst.realized_var_method,
            VarianceObservationInput::Ohlc {
                history: &history,
                previous_close,
            },
            annualization_factor,
        );
    }
    let prices = load_close_history_for_schedule(inst, context, as_of, schedule)?;
    evaluate_realized_variance(
        RealizedVarMethod::CloseToClose,
        VarianceObservationInput::Close(&prices),
        annualization_factor,
    )
}

/// Expected contractual annualized variance, shared by PV and its metric.
///
/// Known close-to-close squared log returns and the model's future squared
/// log returns receive the same `annualization / total_return_count` factor.
/// OHLC estimators retain their exact settlement definitions but have no
/// pre-settlement forecast model in this pricer.
pub(crate) fn expected_variance(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let schedule = prepare_schedule(inst, as_of)?;
    expected_variance_with_schedule(inst, context, as_of, &schedule)
}

pub(super) fn expected_variance_with_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<f64> {
    if schedule.is_complete() {
        return partial_realized_variance_with_schedule(inst, context, as_of, schedule)?
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "insufficient target bars for contractual realized variance".into(),
                )
            });
    }
    replication::require_close_to_close_forecast(inst)?;
    if schedule.total_samples() == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "FX variance requires at least two distinct adjusted observations".into(),
        ));
    }
    let prices = load_close_history_for_schedule(inst, context, as_of, schedule)?;
    let realized = evaluate_realized_variance(
        RealizedVarMethod::CloseToClose,
        VarianceObservationInput::Close(&prices),
        annualization_factor(inst),
    )?;
    let pending = replication::project_pending_summary(inst, context, as_of, schedule, &prices)?;
    blend_realized_and_pending_variance(schedule, realized, Some(&pending))
}
