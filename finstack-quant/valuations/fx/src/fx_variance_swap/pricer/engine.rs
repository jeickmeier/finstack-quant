//! FX variance swap pricing and observation engine.

use crate::fx_variance_swap::FxVarianceSwap;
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
    let raw = compute_pv_raw(inst, context, as_of)?;
    Money::from_model_value(raw, inst.quote_currency)
}

pub(crate) fn compute_pv_raw(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let Some((due, cash)) = claim(inst, context, as_of, true)? else {
        return Ok(0.0);
    };
    if due == as_of {
        return Ok(cash.amount());
    }
    Ok(cash.amount() * payment_factor(inst, context, as_of, due)?)
}

pub(crate) fn payment_factor(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    due: Date,
) -> Result<f64> {
    let dom = context.get_discounting(inst.domestic_discount_curve_id.as_str())?;
    if as_of < dom.base_date() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' as_of ({as_of}) precedes domestic curve base date ({})",
            inst.id,
            dom.base_date()
        )));
    }
    dom.df_between_dates(as_of, due)
}

pub(crate) fn outstanding_cash(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Option<(Date, Money)>> {
    if !inst.theta_observations.closes.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "simulated FX fixings cannot establish contractual cash".into(),
        ));
    }
    claim(inst, context, as_of, false)
}

// Pricing may project unfixed samples. Contractual export never can.
fn claim(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
    project: bool,
) -> Result<Option<(Date, Money)>> {
    let schedule = prepare_schedule(inst, as_of)?;
    let Some((due, residual)) = inst.payment.resolve(as_of, inst.settlement_date)? else {
        return Ok(None);
    };
    if !schedule.is_complete() && (!project || residual.is_some()) {
        validate_history(inst, context, &schedule)?;
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' payoff is contingent on unpublished observations",
            inst.id,
        )));
    }
    let cash = if let Some(amount) = residual {
        validate_history(inst, context, &schedule)?;
        amount
    } else {
        inst.payoff(expected_variance_with_schedule(
            inst, context, as_of, &schedule,
        )?)?
    };
    Ok(Some((due, cash)))
}

pub(crate) fn prepare_schedule(
    inst: &FxVarianceSwap,
    as_of: Date,
) -> Result<PreparedVarianceSchedule> {
    PreparedVarianceSchedule::prepare(
        inst.validated_observation_dates()?,
        as_of,
        inst.realized_var_method,
        &inst.publication,
    )
}

pub(crate) fn qualified_schedule(
    inst: &FxVarianceSwap,
    market: &MarketContext,
    as_of: Date,
) -> Result<PreparedVarianceSchedule> {
    let schedule = prepare_schedule(inst, as_of)?;
    validate_history(inst, market, &schedule)?;
    Ok(schedule)
}

pub(crate) fn validate_history(
    inst: &FxVarianceSwap,
    market: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<()> {
    if inst.realized_var_method.requires_ohlc() {
        load_ohlc_for_schedule(inst, market, schedule)?;
    } else {
        load_close_history_for_schedule(inst, market, schedule)?;
    }
    Ok(())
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
    inst.trading_days_per_year
}

pub(super) fn load_close_history_for_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<Vec<f64>> {
    let id = inst.close_series_or_pair_id();
    let closes = load_close_history(schedule, context, &id, &inst.theta_observations.closes)
        .map_err(|err| {
            finstack_quant_core::Error::Validation(format!("FxVarianceSwap '{}': {err}", inst.id))
        })?;
    if closes.len() > inst.theta_observations.closes.len() {
        require_quote_currency(inst, context, &id)?;
    }
    Ok(closes)
}

// A dimensionless series is an outright ratio. A currency-bearing price
// must use the quote leg of the ordered pair.
fn require_quote_currency(inst: &FxVarianceSwap, context: &MarketContext, id: &str) -> Result<()> {
    if context
        .get_series(id)?
        .currency()
        .is_some_and(|ccy| ccy != inst.quote_currency)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' series '{id}' must be in {}",
            inst.id, inst.quote_currency,
        )));
    }
    Ok(())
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

    let missing = |name: &str| {
        finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' requires {name} for {}",
            inst.id, inst.realized_var_method,
        ))
    };
    let open_id = inst
        .open_series_id
        .as_deref()
        .ok_or_else(|| missing("open_series_id"))?;
    let high_id = inst
        .high_series_id
        .as_deref()
        .ok_or_else(|| missing("high_series_id"))?;
    let low_id = inst
        .low_series_id
        .as_deref()
        .ok_or_else(|| missing("low_series_id"))?;
    let history = load_ohlc_history(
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
    .map_err(|err| {
        finstack_quant_core::Error::Validation(format!("FxVarianceSwap '{}': {err}", inst.id))
    })?;
    if schedule.has_started() {
        for id in [open_id, high_id, low_id, &default_close] {
            require_quote_currency(inst, context, id)?;
        }
    }
    Ok(history)
}

pub(crate) fn partial_realized_variance(
    inst: &FxVarianceSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Option<f64>> {
    let schedule = prepare_schedule(inst, as_of)?;
    partial_realized_variance_with_schedule(inst, context, &schedule)
}

pub(super) fn partial_realized_variance_with_schedule(
    inst: &FxVarianceSwap,
    context: &MarketContext,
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
    let prices = load_close_history_for_schedule(inst, context, schedule)?;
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
        return partial_realized_variance_with_schedule(inst, context, schedule)?.ok_or_else(
            || {
                finstack_quant_core::Error::Validation(
                    "insufficient target bars for contractual realized variance".into(),
                )
            },
        );
    }
    replication::require_close_to_close_forecast(inst)?;
    if schedule.total_samples() == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "FX variance requires at least two distinct adjusted observations".into(),
        ));
    }
    let prices = load_close_history_for_schedule(inst, context, schedule)?;
    let pending = replication::project_pending_summary(inst, context, as_of, schedule, &prices)?;
    blend_realized_and_pending_variance(schedule, &prices, &pending)
}
