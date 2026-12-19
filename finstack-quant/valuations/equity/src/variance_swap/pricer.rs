//! Variance swap pricing, observation schedule and variance estimators.
//!
use crate::variance_swap::VarianceSwap;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    OhlcHistory, OhlcSeriesIds, PendingVarianceInterval, PendingVarianceSummary,
    PreparedVarianceSchedule, VarianceObservationInput, blend_realized_and_pending_variance,
    check_replication_work_cap, evaluate_realized_variance, load_close_history, load_ohlc_history,
    project_pending_close_to_close,
};
use std::collections::HashMap;
use std::sync::Arc;

use finstack_quant_core::{Result, dates::Date, market_data::context::MarketContext, money::Money};

pub(crate) fn compute_pv(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    if !inst.strike_variance.is_finite() || inst.strike_variance < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap strike_variance ({:.6}) must be finite and non-negative",
            inst.strike_variance
        )));
    }

    inst.validate_as_of(curves, as_of)?;
    let schedule = prepare_schedule(inst, as_of)?;
    let settlement_date = inst.effective_settlement_date()?;

    if as_of > settlement_date {
        return Ok(Money::from((0_i64, inst.notional.currency())));
    }

    let disc = curves.get_discount(inst.discount_curve_id.as_str())?;
    let expected_var = seasoned_expected_variance_with_schedule(inst, curves, as_of, &schedule)?;
    let df = disc.as_ref().df_between_dates(as_of, settlement_date)?;
    inst.payoff(expected_var)?.checked_mul_f64(df)
}

pub(super) fn prepare_schedule(
    inst: &VarianceSwap,
    as_of: Date,
) -> Result<PreparedVarianceSchedule> {
    PreparedVarianceSchedule::prepare(inst.observation_dates()?, as_of, inst.realized_var_method)
}

fn require_close_to_close_forecast(inst: &VarianceSwap) -> Result<()> {
    if inst.realized_var_method.requires_ohlc() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}': pre-settlement forecasting is supported only for close_to_close; \
             {} requires an estimator-specific OHLC forecast model. Fully observed settlement remains supported.",
            inst.id, inst.realized_var_method
        )));
    }
    Ok(())
}

pub(super) fn equity_spot(inst: &VarianceSwap, context: &MarketContext) -> Result<f64> {
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            context.get_price(&inst.spot_id)?,
            inst.notional.currency(),
        )?;
    if !spot.is_finite() || spot <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' spot price must be finite and positive, got {spot}",
            inst.id
        )));
    }
    Ok(spot)
}

fn load_close_history_for_schedule(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<Vec<f64>> {
    if inst.theta_observations.is_empty() {
        let closes = load_close_history(schedule, context, inst.close_series_id(), as_of)?;
        if !closes.is_empty() || schedule.completed_dates().is_empty() {
            return Ok(closes);
        }
        if let Ok(spot) = equity_spot(inst, context) {
            return Ok(vec![spot]);
        }
        return Ok(Vec::new());
    }
    let close_id = inst.close_series_id();
    let series = context.get_series(close_id).ok();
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

fn load_ohlc_for_schedule(
    inst: &VarianceSwap,
    context: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<(OhlcHistory, Option<f64>)> {
    let default_close = inst.close_series_id();
    let method_label = inst.realized_var_method;
    let inst_id = inst.id.as_str().to_owned();

    let open_id = inst.open_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{inst_id}': 'open_series_id' is required for \
             realized_var_method={method_label}. Set the corresponding *_series_id field."
        ))
    })?;
    let high_id = inst.high_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{inst_id}': 'high_series_id' is required for \
             realized_var_method={method_label}. Set the corresponding *_series_id field."
        ))
    })?;
    let low_id = inst.low_series_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{inst_id}': 'low_series_id' is required for \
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
            close: default_close,
        },
        inst.previous_close_date,
    )
}

fn partial_realized_variance_with_schedule(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<Option<f64>> {
    let annualization_factor = inst.annualization_factor();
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

fn seasoned_expected_variance_with_schedule(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
) -> Result<f64> {
    if schedule.is_complete() {
        return partial_realized_variance_with_schedule(inst, curves, as_of, schedule)?.ok_or_else(
            || {
                finstack_quant_core::Error::Validation(
                    "insufficient target bars for contractual realized variance".into(),
                )
            },
        );
    }
    require_close_to_close_forecast(inst)?;
    if schedule.total_samples() == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "VarianceSwap requires at least two distinct adjusted observations".into(),
        ));
    }
    let prices = load_close_history_for_schedule(inst, curves, as_of, schedule)?;
    let realized = evaluate_realized_variance(
        RealizedVarMethod::CloseToClose,
        VarianceObservationInput::Close(&prices),
        inst.annualization_factor(),
    )?;
    let pending = project_pending_summary(inst, curves, as_of, schedule, &prices)?;
    blend_realized_and_pending_variance(schedule, realized, Some(&pending))
}

impl VarianceSwap {
    /// Expected contractual annualized variance, shared by PV and its metric.
    ///
    /// Uses the same sample-count basis as settlement. Completed observations use
    /// the contractual estimator and annualization; unfixed return intervals
    /// are projected individually on their contractual schedule. A fully observed
    /// swap needs no live spot, dividend yield, or volatility input.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context holding the close (or OHLC) series, discount curve, and
    ///   for uncompleted swaps the live spot, optional dividend yield and volatility input.
    /// * `as_of` - Valuation date; observations on this date count as completed.
    pub fn seasoned_expected_variance(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let schedule = prepare_schedule(self, as_of)?;
        seasoned_expected_variance_with_schedule(self, curves, as_of, &schedule)
    }

    /// Get observation dates based on frequency.
    ///
    /// Day tenors use the calendar in
    /// `attributes.meta["observation_calendar_id"]` (or `calendar_id`),
    /// defaulting to weekends-only. Non-business start and maturity dates are
    /// adjusted following and preceding, respectively.
    pub fn observation_dates(&self) -> Result<Vec<Date>> {
        finstack_quant_valuations_core::instruments::pricing::variance_observations::variance_observation_dates(
            self.start_date,
            self.maturity,
            self.observation_frequency,
            self.observation_business_day_convention,
            self.observation_end_of_month,
            finstack_quant_valuations_core::instruments::pricing::variance_observations::VarianceCalendar::Single(
                &self.observation_calendar_id,
            ),
        )
    }

    /// Calculate annualization factor based on observation frequency.
    ///
    /// Daily observations annualise with the contract's
    /// `trading_days_per_year` (252 by default, Demeterfi et al., 1999):
    /// σ²_annual = (trading_days_per_year/N) × Σ [ln(S_i/S_{i-1})]² for N
    /// observations. Weekly and month-based frequencies use 52 and 12.
    pub fn annualization_factor(&self) -> f64 {
        finstack_quant_valuations_core::instruments::pricing::variance_observations::annualization_factor(
            self.observation_frequency,
            self.trading_days_per_year,
        )
    }

    /// Fraction of contractual variance samples observed by valuation date.
    ///
    /// Close-to-close and Yang-Zhang exclude the initial anchoring level;
    /// other OHLC estimators count each observed bar. Uses the observation
    /// schedule, including its calendar adjustments, rather than elapsed days.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; scheduled observations on this date are included. Dates before inception return zero and dates at or after the final observation return one.
    pub fn realized_fraction_by_observations(&self, as_of: Date) -> Result<f64> {
        let all = self.observation_dates()?;
        if as_of < self.start_date {
            return Ok(0.0);
        }
        finstack_quant_valuations_core::instruments::pricing::variance_observations::realized_sample_fraction(
            &all,
            as_of,
            self.realized_var_method,
        )
    }

    /// Get historical prices aligned to observation dates when available.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the close-price series named by the swap and, as a fallback, its spot price.
    /// * `as_of` - Valuation date; scheduled observations on or before it are returned.
    pub fn get_historical_prices(&self, context: &MarketContext, as_of: Date) -> Result<Vec<f64>> {
        let schedule = prepare_schedule(self, as_of)?;
        load_close_history_for_schedule(self, context, as_of, &schedule)
    }

    /// Calculate partial realized variance for the elapsed period, returning `None`
    /// before the elected estimator reaches its minimum required sample count.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the close (or OHLC) series named by the swap.
    /// * `as_of` - Valuation date; observations on or before it enter the estimator.
    ///
    /// # Returns
    ///
    /// Annualized realized variance over completed contractual samples, or `None` before the
    /// estimator reaches its minimum required sample count.
    pub fn partial_realized_variance(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        let schedule = prepare_schedule(self, as_of)?;
        partial_realized_variance_with_schedule(self, context, as_of, &schedule)
    }

    /// Expected annualized variance of the still-unfixed return intervals.
    ///
    /// Uses the Carr–Madan (1998) replication formula on each pending expiry when a volatility
    /// surface is active, or the explicit flat implied-volatility override when supplied, and
    /// projects each unfixed close-to-close interval with `Q + (g + c - Q/2)^2`. Returns `None`
    /// once all scheduled observations are completed.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the spot, discount curve, optional dividend yield and volatility surface named by the swap.
    /// * `as_of` - Valuation date.
    ///
    /// # Returns
    ///
    /// Annualized expected variance over unfixed return intervals, or `None` when the swap is
    /// fully observed.
    pub fn remaining_forward_variance(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        let schedule = prepare_schedule(self, as_of)?;
        if schedule.is_complete() {
            return Ok(None);
        }
        let prices = load_close_history_for_schedule(self, context, as_of, &schedule)?;
        let summary = project_pending_summary(self, context, as_of, &schedule, &prices)?;
        Ok(Some(summary.annualized_variance))
    }
}

enum VariationSource {
    Flat { variance: f64 },
    Surface { spot: f64, surface: Arc<VolSurface> },
}

fn load_div_yield(inst: &VarianceSwap, context: &MarketContext) -> Result<f64> {
    let q = match &inst.div_yield_id {
        None => 0.0,
        Some(div_yield_id) => context
            .get_price(div_yield_id)?
            .get_unitless()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "VarianceSwap '{}' div_yield_id '{}' must be a unitless scalar",
                    inst.id, div_yield_id
                ))
            })?,
    };
    if !q.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' dividend yield must be finite, got {q}",
            inst.id
        )));
    }
    Ok(q)
}

fn cumulative_variation_for_endpoint(
    inst: &VarianceSwap,
    source: &VariationSource,
    disc: &finstack_quant_core::market_data::term_structures::DiscountCurve,
    q_div: f64,
    as_of: Date,
    end: Date,
    cache: &mut HashMap<Date, f64>,
) -> Result<f64> {
    if end <= as_of {
        return Ok(0.0);
    }
    if let Some(&cached) = cache.get(&end) {
        return Ok(cached);
    }
    let t = inst
        .day_count
        .year_fraction(as_of, end, Default::default())?;
    let w = match source {
        VariationSource::Flat { variance } => variance * t,
        VariationSource::Surface { spot, surface } => {
            spot_variance_with_surface(inst, *spot, surface, disc, q_div, as_of, end)? * t
        }
    };
    cache.insert(end, w);
    Ok(w)
}

fn project_pending_summary(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
    historical_prices: &[f64],
) -> Result<PendingVarianceSummary> {
    require_close_to_close_forecast(inst)?;
    let disc = context.get_discount(&inst.discount_curve_id)?;
    let source = if let Some(vol) = inst
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        if !vol.is_finite() || vol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' implied-volatility override must be finite and non-negative, got {vol}",
                inst.id
            )));
        }
        VariationSource::Flat {
            variance: vol * vol,
        }
    } else {
        let surface = context.get_surface(inst.vol_surface_id.as_str())?;
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        check_replication_work_cap(
            schedule.pending_intervals(),
            surface.secondary_values().len(),
        )?;
        let spot = equity_spot(inst, context)?;
        VariationSource::Surface { spot, surface }
    };
    let q_div = load_div_yield(inst, context)?;

    let mut endpoint_cache = HashMap::new();
    let mut intervals = Vec::with_capacity(schedule.pending_intervals());
    for window in schedule
        .dates()
        .windows(2)
        .filter(|window| window[1] > as_of)
    {
        let start = window[0].max(as_of);
        let end = window[1];
        let start_variation = cumulative_variation_for_endpoint(
            inst,
            &source,
            disc.as_ref(),
            q_div,
            as_of,
            start,
            &mut endpoint_cache,
        )?;
        let end_variation = cumulative_variation_for_endpoint(
            inst,
            &source,
            disc.as_ref(),
            q_div,
            as_of,
            end,
            &mut endpoint_cache,
        )?;
        let variance_increment = end_variation - start_variation;
        if variance_increment < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}': negative forward variation {variance_increment} over [{start}, {end}]",
                inst.id
            )));
        }
        let df_start = if start == as_of {
            1.0
        } else {
            disc.as_ref().df_between_dates(as_of, start)?
        };
        let df_end = disc.as_ref().df_between_dates(as_of, end)?;
        let dt = inst
            .day_count
            .year_fraction(start, end, Default::default())?;
        let carry = stable_positive_log_ratio(df_start, df_end)? - q_div * dt;
        let partial_return = if window[0] < as_of {
            let last_fixing = historical_prices.last().copied().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "VarianceSwap '{}' missing opening close for active return interval",
                    inst.id
                ))
            })?;
            let spot = match &source {
                VariationSource::Surface { spot, .. } => *spot,
                VariationSource::Flat { .. } => equity_spot(inst, context)?,
            };
            stable_positive_log_ratio(spot, last_fixing)?
        } else {
            0.0
        };
        intervals.push(PendingVarianceInterval {
            log_forward_ratio: partial_return + carry,
            variance_increment,
        });
    }
    project_pending_close_to_close(&intervals, inst.annualization_factor())
}

fn spot_variance_with_surface(
    inst: &VarianceSwap,
    spot: f64,
    surface: &VolSurface,
    disc: &finstack_quant_core::market_data::term_structures::DiscountCurve,
    q: f64,
    as_of: Date,
    target_date: Date,
) -> Result<f64> {
    let t = inst
        .day_count
        .year_fraction(as_of, target_date, Default::default())?;
    let df_mat = disc.df_between_dates(as_of, target_date)?;
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        df_mat,
        t,
        "variance-swap replication rate",
    )?;
    let fwd = spot / df_mat * (-q * t).exp();
    let strikes = surface.secondary_values();
    if t > 0.0 {
        let vol_fn = |t_exp: f64, k: f64| {
            finstack_quant_models::volatility::get_surface_vol_clamped(surface, t_exp, k)
        };
        let bs_fn = |k: f64, v: f64, opt: OptionType| {
            bs_price(&finstack_quant_models::types::OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: q,
                volatility: v,
                time_to_expiry: t,
                option_type: opt,
            })
        };
        return carr_madan_forward_variance(strikes, fwd, r, t, vol_fn, bs_fn).map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "variance-swap surface '{}' cannot support Carr-Madan replication: {error}",
                inst.vol_surface_id
            ))
        });
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "variance-swap surface '{}' cannot support Carr-Madan replication; \
         provide a wider OTM strike grid or an explicit implied-volatility override",
        inst.vol_surface_id
    )))
}

/// Spot-started expected variance over `[as_of, target_date]` (retained for direct unit tests).
#[cfg(test)]
fn spot_variance_to_date(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    target_date: Date,
) -> Result<f64> {
    if let Some(vol) = inst
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        if !vol.is_finite() || vol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' implied-volatility override must be finite and non-negative, got {vol}",
                inst.id
            )));
        }
        return Ok(vol * vol);
    }
    let surface = context.get_surface(inst.vol_surface_id.as_str())?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    let disc = context.get_discount(&inst.discount_curve_id)?;
    let spot = equity_spot(inst, context)?;
    let q = load_div_yield(inst, context)?;
    spot_variance_with_surface(inst, spot, &surface, disc.as_ref(), q, as_of, target_date)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
