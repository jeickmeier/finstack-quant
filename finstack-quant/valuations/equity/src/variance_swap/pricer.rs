//! Variance swap pricing, observation schedule and variance estimators.
//!
use crate::variance_swap::VarianceSwap;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::stable_positive_log_ratio;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::variance_replication::{
    carr_madan_forward_variance, carr_madan_option_evaluations, replication_quote_time,
};
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    OhlcHistory, OhlcSeriesIds, PendingVarianceInterval, PendingVarianceSummary,
    PreparedVarianceSchedule, VarianceObservationInput, blend_realized_and_pending_variance,
    check_replication_work_cap, evaluate_realized_variance, load_close_history, load_ohlc_history,
    project_pending_close_to_close, variance_cashflow_schedule,
};
use std::sync::Arc;

use finstack_quant_core::{Result, dates::Date, market_data::context::MarketContext, money::Money};

pub(crate) fn compute_pv(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let Some((due, amount)) = resolve_claim(inst, curves, as_of, true)? else {
        return Ok(Money::from((0_i64, inst.notional.currency())));
    };
    if due == as_of {
        return Ok(amount);
    }
    amount.checked_mul_f64(payment_factor(inst, curves, as_of, due)?)
}

fn discount_curve(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Arc<dyn Discounting>> {
    let disc = curves.get_discounting(inst.discount_curve_id.as_str())?;
    if as_of < disc.base_date() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' valuation date {as_of} is before discount curve '{}' base date {}",
            inst.id,
            inst.discount_curve_id,
            disc.base_date()
        )));
    }
    Ok(disc)
}

pub(super) fn payment_factor(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
    due: Date,
) -> Result<f64> {
    discount_curve(inst, curves, as_of)?
        .as_ref()
        .df_between_dates(as_of, due)
}

pub(super) fn settlement_schedule(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    let cash = resolve_claim(inst, curves, as_of, false)?;
    variance_cashflow_schedule(
        cash,
        inst.day_count,
        &inst.publication,
        inst.id.as_str(),
        inst.notional.currency(),
        as_of,
    )
}

fn resolve_claim(
    inst: &VarianceSwap,
    curves: &MarketContext,
    as_of: Date,
    allow_projection: bool,
) -> Result<Option<(Date, Money)>> {
    let schedule = prepare_schedule(inst, as_of)?;
    let Some((due, residual)) = inst.payment.resolve(as_of, inst.settlement_date)? else {
        return Ok(None);
    };
    if (!allow_projection
        && (!schedule.is_complete() || !inst.theta_observations.closes.is_empty()))
        || (residual.is_some() && !schedule.is_complete())
    {
        validate_history(inst, curves, &schedule)?;
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' settlement is contingent until all official observations are available",
            inst.id
        )));
    }
    let amount = if let Some(amount) = residual {
        validate_history(inst, curves, &schedule)?;
        amount
    } else {
        inst.payoff(seasoned_expected_variance_with_schedule(
            inst, curves, as_of, &schedule,
        )?)?
    };
    Ok(Some((due, amount)))
}

pub(super) fn prepare_schedule(
    inst: &VarianceSwap,
    as_of: Date,
) -> Result<PreparedVarianceSchedule> {
    PreparedVarianceSchedule::prepare(
        inst.validated_observation_dates()?,
        as_of,
        inst.realized_var_method,
        &inst.publication,
    )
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

// The live scalar, proportional carry and strike grid use raw equity units.
// An adjusted fixing series can establish realized returns and a fixed payoff,
// but cannot certify a consistent live adjustment for those quotes.
pub(super) fn require_live_basis(inst: &VarianceSwap) -> Result<()> {
    if inst.publication.basis != "raw" {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' live quotes require raw equity levels, incompatible with observation basis '{}'",
            inst.id, inst.publication.basis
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
    schedule: &PreparedVarianceSchedule,
) -> Result<Vec<f64>> {
    load_close_history(
        schedule,
        context,
        inst.close_series_id(),
        &inst.theta_observations.closes,
    )
    .map_err(|error| {
        finstack_quant_core::Error::Validation(format!("VarianceSwap '{}': {error}", inst.id))
    })
}

fn load_ohlc_for_schedule(
    inst: &VarianceSwap,
    context: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<(OhlcHistory, Option<f64>)> {
    let required = |name: &str| {
        finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}': '{name}' is required for realized_var_method={}",
            inst.id, inst.realized_var_method
        ))
    };
    load_ohlc_history(
        schedule,
        context,
        OhlcSeriesIds {
            open: inst
                .open_series_id
                .as_deref()
                .ok_or_else(|| required("open_series_id"))?,
            high: inst
                .high_series_id
                .as_deref()
                .ok_or_else(|| required("high_series_id"))?,
            low: inst
                .low_series_id
                .as_deref()
                .ok_or_else(|| required("low_series_id"))?,
            close: inst.close_series_id(),
        },
        inst.previous_close_date,
    )
    .map_err(|error| {
        finstack_quant_core::Error::Validation(format!("VarianceSwap '{}': {error}", inst.id))
    })
}

pub(super) fn validate_history(
    inst: &VarianceSwap,
    context: &MarketContext,
    schedule: &PreparedVarianceSchedule,
) -> Result<()> {
    if inst.realized_var_method.requires_ohlc() {
        load_ohlc_for_schedule(inst, context, schedule)?;
    } else {
        load_close_history_for_schedule(inst, context, schedule)?;
    }
    Ok(())
}

fn partial_realized_variance_with_schedule(
    inst: &VarianceSwap,
    context: &MarketContext,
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
    let prices = load_close_history_for_schedule(inst, context, schedule)?;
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
        return partial_realized_variance_with_schedule(inst, curves, schedule)?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "insufficient target bars for contractual realized variance".into(),
            )
        });
    }
    require_close_to_close_forecast(inst)?;
    let prices = load_close_history_for_schedule(inst, curves, schedule)?;
    let pending = project_pending_summary(inst, curves, as_of, schedule, &prices)?;
    blend_realized_and_pending_variance(schedule, &prices, &pending)
}

impl VarianceSwap {
    /// Expected contractual annualized variance, shared by PV and its metric.
    ///
    /// Uses the same sample-count basis as settlement. Completed observations use
    /// the contractual estimator and annualization; unfixed return intervals
    /// are projected individually on their contractual schedule. A fully observed
    /// swap needs no live spot, dividend yield, or volatility input. Live
    /// forecasts require raw observations on the same basis as the quotes.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context holding the close (or OHLC) series, discount curve, and
    ///   for uncompleted swaps the live spot, optional dividend yield and volatility input.
    /// * `as_of` - Valuation date; same-day observations follow the supplied publication phase.
    pub fn seasoned_expected_variance(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let schedule = prepare_schedule(self, as_of)?;
        seasoned_expected_variance_with_schedule(self, curves, as_of, &schedule)
    }

    /// Get observation dates based on frequency.
    ///
    /// Applies the elected business day convention on the observation calendar.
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
    /// returns. Divide the daily, weekly (52), or monthly (12) annual
    /// frequency by the contractual tenor count in that unit.
    pub fn annualization_factor(&self) -> f64 {
        finstack_quant_valuations_core::instruments::pricing::variance_observations::annualization_factor(
            self.observation_frequency,
            self.trading_days_per_year,
        )
    }

    /// Fraction of contractual variance samples observed by valuation date.
    ///
    /// Close-to-close uses adjacent returns. OHLC estimators count target bars.
    /// Missing eligible data or mismatched publication authority is an error.
    ///
    /// # Arguments
    ///
    /// * `context` - Market snapshot containing the official series for the elected estimator.
    /// * `as_of` - Valuation cutoff date, with same-day eligibility governed by publication phase.
    pub fn realized_fraction_by_observations(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let schedule = prepare_schedule(self, as_of)?;
        validate_history(self, context, &schedule)?;
        schedule.realized_fraction()
    }

    /// Get historical prices aligned to observation dates when available.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the close-price series named by the swap with matching authority.
    /// * `as_of` - Valuation date; returns only observations eligible by the publication cutoff.
    pub fn get_historical_prices(&self, context: &MarketContext, as_of: Date) -> Result<Vec<f64>> {
        let schedule = prepare_schedule(self, as_of)?;
        load_close_history_for_schedule(self, context, &schedule)
    }

    /// Calculate partial realized variance for the elapsed period, returning `None`
    /// before the elected estimator reaches its minimum required sample count.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the close (or OHLC) series named by the swap.
    /// * `as_of` - Valuation date; only eligible observations enter the estimator.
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
        partial_realized_variance_with_schedule(self, context, &schedule)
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
            validate_history(self, context, &schedule)?;
            return Ok(None);
        }
        require_close_to_close_forecast(self)?;
        let prices = load_close_history_for_schedule(self, context, &schedule)?;
        let summary = project_pending_summary(self, context, as_of, &schedule, &prices)?;
        Ok(Some(summary.annualized_variance()?))
    }
}

enum VariationSource {
    Flat { volatility: f64 },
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

fn project_pending_summary(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    schedule: &PreparedVarianceSchedule,
    historical_prices: &[f64],
) -> Result<PendingVarianceSummary> {
    // Reject unresolved event timing before any live market lookup.
    let windows = schedule.projection_intervals()?;
    require_live_basis(inst)?;
    let disc = discount_curve(inst, context, as_of)?;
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
        VariationSource::Flat { volatility: vol }
    } else {
        let surface = context.get_surface(inst.vol_surface_id.as_str())?;
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        check_replication_work_cap(
            schedule.replication_endpoints()?,
            carr_madan_option_evaluations(surface.secondary_values().len())?,
        )?;
        let spot = equity_spot(inst, context)?;
        VariationSource::Surface { spot, surface }
    };
    let q_div = load_div_yield(inst, context)?;

    // The prepared intervals are contiguous. Reuse each closing boundary
    // as the following opening, with no strip or discount lookup at time zero.
    let mut previous = None;
    let mut intervals = Vec::with_capacity(schedule.pending_intervals());
    for window in windows {
        let start = window.start;
        let end = window.end;
        let (df_start, start_variation) = match previous {
            Some(boundary) => boundary,
            None if start == as_of => (1.0, 0.0),
            None => {
                let df = disc.df_between_dates(as_of, start)?;
                let variation = match &source {
                    VariationSource::Surface { spot, surface } => {
                        cumulative_variation(inst, *spot, surface, df, q_div, as_of, start)?
                    }
                    VariationSource::Flat { .. } => 0.0,
                };
                (df, variation)
            }
        };
        let df_end = disc.df_between_dates(as_of, end)?;
        let dt = inst
            .day_count
            .year_fraction(start, end, Default::default())?;
        let carry = stable_positive_log_ratio(df_start, df_end)? - q_div * dt;
        let partial_return = if window.begun {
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
        let log_forward_ratio = partial_return + carry;
        let (interval, end_variation) = match &source {
            VariationSource::Flat { volatility } => (
                PendingVarianceInterval::flat(log_forward_ratio, *volatility, dt)?,
                0.0,
            ),
            VariationSource::Surface { spot, surface } => {
                let end_variation =
                    cumulative_variation(inst, *spot, surface, df_end, q_div, as_of, end)?;
                (
                    PendingVarianceInterval::strip(
                        log_forward_ratio,
                        start_variation,
                        end_variation,
                    )?,
                    end_variation,
                )
            }
        };
        intervals.push(interval);
        previous = Some((df_end, end_variation));
    }
    project_pending_close_to_close(&intervals, inst.annualization_factor())
}

fn cumulative_variation(
    inst: &VarianceSwap,
    spot: f64,
    surface: &VolSurface,
    df_mat: f64,
    q: f64,
    as_of: Date,
    target_date: Date,
) -> Result<f64> {
    let t = inst
        .day_count
        .year_fraction(as_of, target_date, Default::default())?;
    let quote_time = replication_quote_time(
        surface,
        as_of,
        target_date,
        t,
        inst.theta_observations.opening,
    )?;
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        df_mat,
        t,
        "variance-swap replication rate",
    )?;
    let fwd = spot / df_mat * (-q * t).exp();
    let strikes = surface.secondary_values();

    let adjustment = (quote_time / t).sqrt();
    let vol_fn = |_: f64, k: f64| {
        finstack_quant_models::volatility::get_surface_vol_clamped(surface, quote_time, k)
            .map(|sigma| sigma * adjustment)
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
    let annualized =
        carr_madan_forward_variance(strikes, fwd, r, t, vol_fn, bs_fn).map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "variance-swap surface '{}' cannot support Carr-Madan replication: {error}",
                inst.vol_surface_id
            ))
        })?;
    let integrated = annualized * t;
    if !integrated.is_finite() || (integrated == 0.0 && annualized != 0.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' integrated variation is unrepresentable at {target_date}",
            inst.id
        )));
    }
    Ok(integrated)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
