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
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolSurface,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    fn build_market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let strikes = [50.0, 75.0, 90.0, 100.0, 110.0, 125.0, 150.0];
        let mut surface = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for _ in 0..4 {
            surface = surface.row(&[0.20; 7]);
        }
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface.build().expect("surface"))
            .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
            .insert_price(
                "SPX-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
    }

    #[test]
    fn replication_rejects_incompatible_surface_contracts() {
        let as_of = date!(2025 - 01 - 02);
        let target = date!(2026 - 01 - 02);
        let mut swap = VarianceSwap::example().expect("swap");
        swap.vol_surface_id = "SPX-VOL".into();
        swap.start_date = as_of;
        swap.maturity = target;
        let market = build_market(as_of);
        let base = market
            .get_surface("SPX-VOL")
            .expect("surface")
            .as_ref()
            .clone();
        let incompatible = [
            (
                finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                    &base,
                    VolQuoteType::Normal,
                )
                .expect("normal surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: base.secondary_axis(),
                        quote_type: VolQuoteType::ShiftedBlackLognormal,
                        interpolation_mode: base.interpolation_mode(),
                    },
                    Some(&[10.0; 4]),
                )
                .expect("shifted surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: VolSurfaceAxis::Tenor,
                        quote_type: base.quote_type(),
                        interpolation_mode: base.interpolation_mode(),
                    },
                    None,
                )
                .expect("tenor surface"),
                "strike",
            ),
        ];
        for (surface, expected) in incompatible {
            let invalid_market = market.clone().insert_surface(surface);
            let error = spot_variance_to_date(&swap, &invalid_market, as_of, target)
                .expect_err("Black replication requires unshifted Black strike surfaces");
            let message = error.to_string();
            assert!(message.contains("SPX-VOL"), "{message}");
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn three_target_bars_settle_the_full_overnight_gap() {
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let mut swap = VarianceSwap::example().unwrap();
        swap.discount_curve_id = "USD-OIS".into();
        swap.start_date = date!(2025 - 01 - 05);
        swap.maturity = date!(2025 - 01 - 08);
        swap.realized_var_method = finstack_quant_core::math::stats::RealizedVarMethod::YangZhang;
        swap.open_series_id = Some("bars".into());
        swap.high_series_id = Some("bars".into());
        swap.low_series_id = Some("bars".into());
        swap.close_series_id = Some("bars".into());
        let previous = date!(2025 - 01 - 03);
        swap.previous_close_date = Some(previous);
        let mut prices = vec![(previous, 100.0)];
        let days = swap.observation_dates().unwrap();
        assert_eq!(days.len(), 3);
        prices.extend(days.iter().map(|day| (*day, 110.0)));
        let market = build_market(swap.maturity).insert_series(
            ScalarTimeSeries::new(
                "bars",
                prices,
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
        let expected = 252.0 * 1.1_f64.ln().powi(2) / 3.0;
        assert!(
            (swap
                .seasoned_expected_variance(&market, swap.maturity)
                .unwrap()
                - expected)
                .abs()
                < 1e-12
        );
        let settlement = swap.effective_settlement_date().unwrap();
        let discount = market
            .get_discount("USD-OIS")
            .unwrap()
            .df_between_dates(swap.maturity, settlement)
            .unwrap();
        let expected_cash = swap.payoff(expected).unwrap().amount() * discount;
        assert!(
            (compute_pv(&swap, &market, swap.maturity).unwrap().amount() - expected_cash).abs()
                < 1e-7
        );
        assert!(swap.partial_realized_variance(&market, days[0]).is_err());
        swap.observation_business_day_convention =
            finstack_quant_core::dates::BusinessDayConvention::Preceding;
        assert_eq!(swap.observation_dates().unwrap()[0], previous);
        let error = swap
            .seasoned_expected_variance(&market, swap.maturity)
            .expect_err("an anchor on the first adjusted bar double-counts that close");
        assert!(error.to_string().contains("before the first target bar"));
        swap.previous_close_date = None;
        assert!(compute_pv(&swap, &market, swap.maturity).is_err());
        assert!(
            swap.seasoned_expected_variance(&market, swap.maturity)
                .is_err()
        );
    }

    #[test]
    fn m18_final_observation_expected_variance_matches_settlement() {
        use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
        let mut swap = VarianceSwap::example().expect("swap");
        swap.underlying_ticker = "SPX".into();
        swap.discount_curve_id = "USD-OIS".into();
        swap.start_date = date!(2025 - 01 - 06);
        swap.maturity = date!(2025 - 01 - 13);
        swap.instrument_pricing_overrides = swap
            .instrument_pricing_overrides
            .with_implied_volatility(0.2);
        let dates = swap.observation_dates().expect("dates");
        let final_date = *dates.last().expect("final observation");
        let prices: Vec<_> = dates
            .iter()
            .enumerate()
            .map(|(i, d)| (*d, 100.0 * (0.01 * i as f64).exp()))
            .collect();
        let market = build_market(final_date).insert_series(
            ScalarTimeSeries::new(
                "SPX",
                prices,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("series"),
        );
        let expected = swap
            .partial_realized_variance(&market, final_date)
            .expect("realized");
        let actual = swap
            .seasoned_expected_variance(&market, final_date)
            .expect("expected variance");
        assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
    }

    /// End-to-end wiring check of the EQUITY Carr-Madan path: a flat-in-strike,
    /// flat-in-time surface must replicate `K_var ≈ σ²` through
    /// `remaining_forward_variance`, with NONZERO rate and dividend yield so
    /// the equity-specific inputs (`fwd = spot/df·e^{−qt}`, `r = −ln df/t`,
    /// `bs_price(spot, k, r, q, …)`) are all exercised. A q-sign error, a
    /// spot/forward swap, or an inverted DF shifts the result far outside the
    /// tolerance. (The FX pricer shares the replication engine but not this
    /// wiring, so the FX test cannot catch equity-side regressions.)
    #[test]
    fn spot_started_flat_surface_replicates_sigma_squared_with_dividends() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use finstack_quant_valuations_core::instruments::PayReceive;

        let as_of = date!(2025 - 01 - 02);
        let maturity = date!(2026 - 01 - 02);

        let swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-FLAT"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
                "SPX-DIVYIELD",
            )))
            .notional(Money::from((
                1_000_000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .strike_variance(0.04)
            .start_date(as_of)
            .maturity(maturity)
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("spot-started swap");

        let vol = 0.20_f64;
        let strikes: Vec<f64> = (4..=60).map(|i| 5.0 * i as f64).collect(); // 20..300
        let mut builder = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for _ in 0..4 {
            builder = builder.row(&vec![vol; strikes.len()]);
        }
        let surface = builder.build().expect("surface");

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
            .insert_price(
                "SPX-DIVYIELD",
                MarketScalar::unitless(0.015).expect("valid scalar"),
            );

        let fair_var = swap
            .remaining_forward_variance(&market, as_of)
            .expect("fair variance");
        assert!(
            (fair_var - vol * vol).abs() < 5e-4,
            "flat-surface equity replication must give K_var ≈ σ² = {}: got {fair_var}",
            vol * vol
        );
    }

    /// A FORWARD-STARTING variance swap (`as_of < start_date`) accrues
    /// variance only over `[start_date, final_observation_date]`. The fair
    /// strike must therefore be the forward variance
    /// `(t1·K²[as_of,T] − t0·K²[as_of,start]) / (t1 − t0)` — not the
    /// spot-started `K²[as_of,T]`, which silently includes the pre-start
    /// window's volatility. The two coincide only for a flat vol term
    /// structure, which is why a term-structured surface is essential here.
    #[test]
    fn forward_starting_swap_excludes_pre_start_variance() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use finstack_quant_valuations_core::instruments::PayReceive;

        let as_of = date!(2024 - 07 - 01);
        let start = date!(2025 - 01 - 02); // ~6 months forward (business day)
        let maturity = date!(2025 - 07 - 01); // 1y from as_of (business day)

        let swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-FWDSTART"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
                "SPX-DIVYIELD",
            )))
            .notional(Money::from((
                1_000_000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .strike_variance(0.04)
            .start_date(start)
            .maturity(maturity)
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("forward-starting swap");

        // Term-structured, flat-in-strike surface: 30% vol to ~6m, 25% at 1y.
        // Total variance stays monotone (0.09·0.51 < 0.0625·1.0): no calendar
        // arbitrage, but a strongly downward-sloping forward vol.
        let strikes: Vec<f64> = (4..=60).map(|i| 5.0 * i as f64).collect(); // 20..300
        let vol_rows = [0.30_f64, 0.30, 0.25];
        let mut builder = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 0.51, 1.0])
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for v in vol_rows {
            builder = builder.row(&vec![v; strikes.len()]);
        }
        let surface = builder.build().expect("surface");

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
            .insert_price(
                "SPX-DIVYIELD",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            );

        let fwd = swap
            .remaining_forward_variance(&market, as_of)
            .expect("forward variance");

        // Independent expectation from the total-variance identity: both
        // sub-expiries sit in flat-in-t regions of the surface, so
        // K²[as_of,start] ≈ 0.30² and K²[as_of,T] ≈ 0.25² up to replication
        // discretization error.
        let t0 = DayCount::Act365F
            .year_fraction(as_of, start, Default::default())
            .expect("t0");
        let t1 = DayCount::Act365F
            .year_fraction(as_of, maturity, Default::default())
            .expect("t1");
        let expected = (0.25_f64.powi(2) * t1 - 0.30_f64.powi(2) * t0) / (t1 - t0);

        assert!(
            (fwd - expected).abs() < 2e-3,
            "forward-starting fair variance must exclude the pre-start window: \
             got {fwd}, expected ~{expected} (spot-started K²[as_of,T] would be ~0.0625)"
        );
        // And it must NOT be the spot-started variance.
        assert!(
            (fwd - 0.0625).abs() > 0.02,
            "forward variance ({fwd}) must differ from the spot-started total 0.0625"
        );
    }

    #[test]
    fn variance_swap_pricer_compute_pv_matches_instrument_value() {
        // Use as_of strictly before start_date so the swap has no past
        // observations; this exercises the pricer/instrument parity check
        // without requiring historical price data.
        let swap = VarianceSwap::example().expect("example swap");
        let as_of = date!(2023 - 12 - 31); // before example's start_date 2024-01-01
        let market = build_market(as_of);

        let via_pricer = compute_pv(&swap, &market, as_of).expect("pricer pv");
        let via_instrument = swap.value(&market, as_of).expect("instrument pv");

        assert_eq!(via_pricer, via_instrument);
    }

    #[test]
    fn missing_forward_volatility_is_a_pricing_error() {
        let swap = VarianceSwap::example().expect("example swap");
        let as_of = date!(2023 - 12 - 31);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let err = swap
            .remaining_forward_variance(&market, as_of)
            .expect_err("missing volatility must not manufacture a zero mark");
        assert!(err.to_string().contains("SPX-VOL"), "{err}");
    }

    /// Regression: when the swap has accrued past observations but no
    /// historical price data is in the market context, the pricer must
    /// error rather than silently mark to zero realised variance.
    #[test]
    fn pricer_errors_when_past_observations_have_no_data() {
        let swap = VarianceSwap::example().expect("example swap");
        // as_of well after start_date so past_dates.len() >= 2
        let as_of = date!(2024 - 06 - 01);
        let market = build_market(as_of); // intentionally no series provided

        let err = compute_pv(&swap, &market, as_of)
            .expect_err("missing historical data must error, not silently mark to zero");
        let msg = err.to_string();
        assert!(
            msg.contains("no historical price data") || msg.contains("realised variance"),
            "expected explicit data-availability error, got: {}",
            msg
        );
    }

    /// W-32: a seasoned variance swap on a weekend-skipping daily schedule
    /// near maturity must blend realized and forward variance by the
    /// settlement observation count. The two
    /// fractions diverge for non-uniform schedules and the MTM error is
    /// first-order near maturity.
    #[test]
    fn seasoned_mtm_uses_settlement_observation_weighting() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use finstack_quant_valuations_core::instruments::PayReceive;

        // Weekend-skipping daily schedule, ~6 months, valued near maturity.
        let start = date!(2025 - 01 - 06); // Monday
        let maturity = date!(2025 - 06 - 30); // Monday
        let as_of = date!(2025 - 06 - 27); // Friday, near maturity

        let swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-SEASONED"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(finstack_quant_core::types::PriceId::new(
                "SPX-DIVYIELD",
            )))
            .notional(Money::from((
                1_000_000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .strike_variance(0.04)
            .start_date(start)
            .maturity(maturity)
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("seasoned swap");

        // The count fraction must genuinely diverge from the time fraction;
        // otherwise the test would not distinguish the two weightings.
        let count_w = swap
            .realized_fraction_by_observations(as_of)
            .expect("observation fraction");
        let final_observation = swap.final_observation_date().expect("final observation");
        let year_fraction = |end: finstack_quant_core::dates::Date| {
            swap.day_count
                .year_fraction(swap.start_date, end, Default::default())
                .expect("year fraction")
        };
        let time_w = year_fraction(as_of) / year_fraction(final_observation);
        assert!(
            (count_w - time_w).abs() > 1e-4,
            "schedule must make count weight ({count_w}) differ from time weight ({time_w})"
        );

        // Close series on every past observation date with a non-trivial
        // return path so realized variance differs from the scalar-vol forward
        // variance supplied by `build_market`.
        let past: Vec<Date> = swap
            .observation_dates()
            .expect("observation schedule")
            .into_iter()
            .filter(|&d| d <= as_of)
            .collect();
        let obs: Vec<(Date, f64)> = past
            .iter()
            .enumerate()
            .map(|(i, &d)| (d, 100.0 * (1.0 + 0.001 * (i as f64 % 3.0 - 1.0))))
            .collect();
        let series = ScalarTimeSeries::new(
            "SPX",
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series");
        let market = build_market(as_of).insert_series(series);

        let pv = compute_pv(&swap, &market, as_of).expect("seasoned pv");

        let realized = swap
            .partial_realized_variance(&market, as_of)
            .expect("realized");
        let forward = swap
            .remaining_forward_variance(&market, as_of)
            .expect("forward");
        let expected_var = realized * count_w + forward * (1.0 - count_w);
        let disc = market.get_discount("USD-OIS").expect("curve");
        let df = disc
            .as_ref()
            .df_between_dates(as_of, swap.maturity)
            .expect("df");
        let expected_pv = swap
            .payoff(expected_var)
            .expect("valid payoff")
            .checked_mul_f64(df)
            .expect("finite discount factor");

        assert!(
            (pv.amount() - expected_pv.amount()).abs() < 1e-6,
            "seasoned MTM must use settlement observation weighting: pv={} expected={}",
            pv.amount(),
            expected_pv.amount()
        );

        let time_var = realized * time_w + forward * (1.0 - time_w);
        let time_pv = swap
            .payoff(time_var)
            .expect("payoff")
            .checked_mul_f64(df)
            .expect("finite discount factor");
        assert!((pv.amount() - time_pv.amount()).abs() > 1e-6);
    }

    /// Weekly and biweekly sampling counts calendar weeks rather than trading-day
    /// observations. Their annualization bases must preserve that distinction.
    #[test]
    fn weekly_and_biweekly_annualization_uses_calendar_observation_counts() {
        use finstack_quant_core::dates::{Tenor, TenorUnit};

        let mut swap = VarianceSwap::example().expect("example swap");

        swap.observation_frequency = Tenor::new(1, TenorUnit::Weeks).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 52.0);

        swap.observation_frequency = Tenor::new(2, TenorUnit::Weeks).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 26.0);

        swap.observation_frequency = Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 252.0);

        swap.observation_frequency = Tenor::new(7, TenorUnit::Days).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 36.0);
        swap.observation_frequency = Tenor::new(14, TenorUnit::Days).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 18.0);

        // The contract's trading_days_per_year replaces the 252 default.
        swap.trading_days_per_year = 260.0;
        swap.observation_frequency = Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 260.0);
        swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");
        assert_eq!(swap.annualization_factor(), 130.0);
        swap.trading_days_per_year = 252.0;

        swap.start_date = date!(2025 - 01 - 03); // Friday
        swap.maturity = date!(2025 - 01 - 15);
        swap.observation_frequency = Tenor::new(2, TenorUnit::Days).expect("valid tenor fixture");
        let dates = swap.observation_dates().expect("observation schedule");
        assert_eq!(dates[0], date!(2025 - 01 - 03));
        assert_eq!(dates[1], date!(2025 - 01 - 07));
        assert!(
            dates
                .iter()
                .all(|d| !matches!(d.weekday(), time::Weekday::Saturday | time::Weekday::Sunday))
        );
    }
}
