//! Variance swap pricing, observation schedule and variance estimators.
//!
use crate::variance_swap::VarianceSwap;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::preceding_close;

type OhlcVecs = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);
use finstack_quant_core::{
    Result, dates::Date, market_data::context::MarketContext, math::stats::realized_variance,
    money::Money,
};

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
    let disc = curves.get_discount(inst.discount_curve_id.as_str())?;
    let final_observation_date = inst.final_observation_date()?;
    let settlement_date = inst.effective_settlement_date()?;

    if as_of > settlement_date {
        return Ok(Money::from((0_i64, inst.notional.currency())));
    }

    if as_of >= final_observation_date {
        let realized_var =
            realized_variance_with_factor(inst, curves, as_of, inst.annualization_factor())?;
        let df = disc.as_ref().df_between_dates(as_of, settlement_date)?;
        return inst.payoff(realized_var)?.checked_mul_f64(df);
    }

    if as_of < inst.start_date {
        let forward_var = inst.remaining_forward_variance(curves, as_of)?;
        let undiscounted = inst.payoff(forward_var)?;
        let df = disc.as_ref().df_between_dates(as_of, settlement_date)?;
        return undiscounted.checked_mul_f64(df);
    }

    // Seasoned mark-to-market: the observation-count blend of realized-to-date
    // and remaining forward variance. Shared with the `ExpectedVariance` metric via
    // `seasoned_expected_variance` so the reported metric can never drift from the
    // variance implied by this PV (W-32/W-33).
    let expected_var = inst.seasoned_expected_variance(curves, as_of)?;
    let undiscounted = inst.payoff(expected_var)?;
    let df = disc.as_ref().df_between_dates(as_of, settlement_date)?;
    undiscounted.checked_mul_f64(df)
}

impl VarianceSwap {
    /// Seasoned mark-to-market expected variance: the observation-count
    /// blend of realized-to-date and remaining forward variance.
    ///
    /// Uses the same sample-count basis as settlement. The observed part uses
    /// the contractual estimator and annualization; remaining samples use
    /// forward variance. A fully observed swap needs no volatility input.
    ///
    /// This is exactly the expected variance the pricer feeds into the payoff for
    /// a partially-observed swap (`start_date <= as_of < maturity`), so the
    /// `ExpectedVariance` metric and the swap's PV stay consistent (W-33).
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context holding the close (or OHLC) series, spot, discount curve and volatility surface named by the swap.
    /// * `as_of` - Valuation date; observations on this date count as realized.
    pub fn seasoned_expected_variance(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let w = self.realized_fraction_by_observations(as_of)?;
        if w == 0.0 {
            return self.remaining_forward_variance(curves, as_of);
        }
        let forward = (w < 1.0)
            .then(|| self.remaining_forward_variance(curves, as_of))
            .transpose()?;
        let dates = self.observation_dates()?;
        if w < 1.0
            && self.realized_var_method
                == finstack_quant_core::math::stats::RealizedVarMethod::YangZhang
            && dates.partition_point(|date| *date <= as_of) < 2
        {
            return Ok(forward.unwrap_or(0.0));
        }
        let realized = self.partial_realized_variance(curves, as_of)?;
        match forward {
            Some(fwd) => Ok(realized * w + fwd * (1.0 - w)),
            None => Ok(realized),
        }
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
        let close_id = self.close_series_id();
        let past_dates: Vec<Date> = self
            .observation_dates()?
            .into_iter()
            .filter(|&d| d <= as_of)
            .collect();

        if let Ok(series) = context.get_series(close_id)
            && past_dates.len() >= 2
        {
            return past_dates
                .iter()
                .map(|&date| series.get_value_exact(date))
                .collect();
        }
        if past_dates.len() >= 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' has {} past observation dates but no historical price data is available in series '{}'. Provide the time series before pricing a seasoned swap.",
                self.id.as_str(),
                past_dates.len(),
                close_id
            )));
        }
        if let Ok(scalar) = context.get_price(&self.spot_id) {
            let spot =
                finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                    scalar,
                    self.notional.currency(),
                )?;
            return Ok(vec![spot]);
        }

        // Only acceptable in two cases: (a) the swap hasn't accrued any past
        // observations yet, or (b) it has accrued ≤ 1, in which case realised
        // variance is 0 by definition. Otherwise this is a data-availability
        // failure and must error rather than silently mark the swap to zero
        // realised variance.
        Ok(vec![])
    }

    /// Calculate partial realized variance for the elapsed period.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the close (or OHLC) series named by the swap.
    /// * `as_of` - Valuation date; observations on or before it enter the estimator.
    pub fn partial_realized_variance(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        realized_variance_with_factor(self, context, as_of, self.annualization_factor())
    }

    /// Calculate implied forward variance for the remaining period.
    ///
    /// Uses the Carr-Madan (1998) replication formula when a volatility surface is available:
    /// ```text
    /// E[σ²] = (2·e^{rT}/T) × ∫ [V(K)/K²] dK − (2/T)·[(F/K₀ − 1) − ln(F/K₀)]
    /// ```
    /// where V(K) are OTM put/call prices, F is the forward price, and K₀ is the highest
    /// strike at or below the forward. The anchor term is the EXACT Demeterfi et al.
    /// log-contract correction (not its second-order Taylor expansion). For a
    /// forward-starting swap (`as_of < start_date`) the pre-start leg is removed
    /// via the total-variance identity. Sparse or missing surfaces error unless
    /// the instrument carries an explicit flat implied-volatility override.
    ///
    /// References: Carr, P. & Madan, D. (1998). "Towards a Theory of Volatility Trading";
    /// Demeterfi, Derman, Kamal & Zou (1999). "More Than You Ever Wanted to Know About
    /// Volatility Swaps."
    ///
    /// Forward (remaining) variance for the swap's accrual window.
    ///
    /// For a live or seasoned swap (`as_of >= start_date`) this is the expected
    /// variance over `[as_of, final_observation_date]`. For a FORWARD-STARTING
    /// swap (`as_of < start_date`) variance accrues only from `start_date`, so the
    /// spot-started replication over `[as_of, T]` must have the pre-start leg
    /// removed via the total-variance identity (Demeterfi et al. 1999, forward
    /// variance):
    ///
    /// ```text
    /// K²[start,T] = (t1·K²[as_of,T] − t0·K²[as_of,start]) / (t1 − t0)
    /// ```
    ///
    /// A negative result means the supplied term structure violates calendar
    /// monotonicity and is rejected as an arbitrageable input.
    ///
    /// # Arguments
    ///
    /// * `context` - Market context holding the spot, discount curve, optional dividend yield and volatility surface named by the swap.
    /// * `as_of` - Valuation date; the forward window starts here, or at `start_date` for a forward-starting swap.
    pub fn remaining_forward_variance(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        let final_observation_date = self.final_observation_date()?;
        let var_to_end = spot_variance_to_date(self, context, as_of, final_observation_date)?;

        if as_of >= self.start_date {
            return Ok(var_to_end);
        }

        let t0 = self
            .day_count
            .year_fraction(as_of, self.start_date, Default::default())?;
        let t1 = self
            .day_count
            .year_fraction(as_of, final_observation_date, Default::default())?;
        if t0 <= FORWARD_START_MIN_T || (t1 - t0) <= FORWARD_START_MIN_T {
            return Ok(var_to_end);
        }

        let var_to_start = spot_variance_to_date(self, context, as_of, self.start_date)?;
        let fwd = (var_to_end * t1 - var_to_start * t0) / (t1 - t0);
        if fwd < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}': forward variance is negative over [{}, {}]: \
                 start_variance={var_to_start}, end_variance={var_to_end}, result={fwd}",
                self.id, self.start_date, final_observation_date
            )));
        }
        Ok(fwd)
    }
}

/// Load aligned OHLC histories from the market context for OHLC-based estimators.
///
/// Returns `Err(Validation)` if any required series ID is missing.
fn get_historical_ohlc(
    inst: &VarianceSwap,
    context: &MarketContext,
    dates: &[Date],
) -> Result<OhlcVecs> {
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

    if dates.is_empty() {
        return Ok((vec![], vec![], vec![], vec![]));
    }

    let exact_values = |id: &str| -> Result<Vec<f64>> {
        let series = context.get_series(id)?;
        dates
            .iter()
            .map(|&date| series.get_value_exact(date))
            .collect()
    };
    let open_vals = exact_values(open_id)?;
    let high_vals = exact_values(high_id)?;
    let low_vals = exact_values(low_id)?;
    let close_vals = exact_values(default_close)?;

    Ok((open_vals, high_vals, low_vals, close_vals))
}

/// Realized variance over the elapsed window, annualized with an explicit
/// annualization factor.
///
/// Annualize the configured observed-sample estimator on the settlement basis.
fn realized_variance_with_factor(
    inst: &VarianceSwap,
    context: &MarketContext,
    as_of: Date,
    annualization_factor: f64,
) -> Result<f64> {
    if inst.realized_var_method.requires_ohlc() {
        let dates = inst.observation_dates()?;
        let observed = &dates[..dates.partition_point(|date| *date <= as_of)];
        if observed.is_empty() {
            return Ok(0.0);
        }
        let (open, high, low, close) = get_historical_ohlc(inst, context, observed)?;
        let anchor = preceding_close(
            inst.realized_var_method,
            inst.previous_close_date,
            &dates,
            context,
            inst.close_series_id(),
        )?;
        return finstack_quant_core::math::stats::realized_variance_ohlc(
            &open,
            &high,
            &low,
            &close,
            Some(inst.realized_var_method),
            Some(annualization_factor),
            anchor,
        )?
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "insufficient target bars for contractual realized variance".into(),
            )
        });
    }
    let prices = inst.get_historical_prices(context, as_of)?;
    // Before the first return interval, the contractual accrued contribution is zero.
    Ok(realized_variance(&prices, Some(annualization_factor))?.unwrap_or(0.0))
}

/// Minimum year-fraction below which the forward-start subtraction is skipped
/// (the pre-start gap or the accrual window is economically degenerate).
const FORWARD_START_MIN_T: f64 = 1e-6;

/// Spot-started expected variance over `[as_of, target_date]`.
///
/// An explicit `market_quotes.implied_volatility` override is accepted as a
/// caller-selected flat-volatility assumption. Otherwise canonical pricing
/// requires a volatility surface with a strike grid sufficient for Carr–Madan
/// OTM option-strip replication; sparse surfaces and missing surfaces fail.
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
        if !vol.is_finite() || vol <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' implied-volatility override must be finite and positive, got {vol}",
                inst.id
            )));
        }
        return Ok(vol * vol);
    }

    let t = inst
        .day_count
        .year_fraction(as_of, target_date, Default::default())?;

    let surface = context.get_surface(inst.vol_surface_id.as_str())?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    let disc = context.get_discount(&inst.discount_curve_id)?;
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            context.get_price(&inst.spot_id)?,
            inst.notional.currency(),
        )?;
    // Date-based zero rate over [as_of, target_date]: avoids the
    // axis bias of `disc.zero_rate(t, Continuous)` when curve base != as_of.
    let df_mat = disc.as_ref().df_between_dates(as_of, target_date)?;
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        df_mat,
        t,
        "variance-swap replication rate",
    )?;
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
    let fwd = spot / df_mat * (-q * t).exp();
    let strikes = surface.secondary_values();
    if t > 0.0 {
        let vol_fn = |t_exp: f64, k: f64| {
            finstack_quant_models::volatility::get_surface_vol_clamped(&surface, t_exp, k)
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

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
