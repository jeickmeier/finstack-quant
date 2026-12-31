//! Black-Scholes DF-first inputs and curve-consistent GBM drift schedule for exotic pricers.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::{CurveId, PriceId};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::process::gbm::DriftSchedule;
use finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df;
use finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides;

/// Build a curve-consistent cumulative drift schedule from dated relative
/// discount factors `D(as_of, d_i)`.
///
/// Steps across every civil date from `as_of` through `expiry`, maps each date
/// onto `model_day_count`, and accumulates adjacent interval carry
/// `log(D_{i-1} / D_i) - q * (t_i - t_{i-1})`. Removes additive curve-time
/// sampling, terminal-rate rescaling, and near-zero fallbacks.
///
/// # Arguments
///
/// * `disc_curve` - Discount curve evaluated strictly via dated relative factors `df_between_dates`.
/// * `as_of` - Valuation date anchoring `t_0 = 0, D_0 = 1`.
/// * `expiry` - Last underlying fixing date covered by the schedule.
/// * `model_day_count` - Day-count convention mapping civil dates to model time `t_i`.
/// * `q` - Continuous dividend yield / foreign carry rate on `model_day_count`.
/// * `grid` - Simulation time grid verified to lie within `[0, t(expiry)]`.
///
/// # Errors
///
/// Returns an error if `expiry <= as_of`, `q` is non-finite, distinct civil
/// dates collapse onto the same model time, any dated discount factor is
/// non-positive/non-finite, `grid` extends beyond `t(expiry)`, or the
/// resulting [`DriftSchedule`] fails validation.
pub(crate) fn build_gbm_drift_schedule(
    disc_curve: &DiscountCurve,
    as_of: Date,
    expiry: Date,
    model_day_count: DayCount,
    q: f64,
    grid: &finstack_quant_core::math::time_grid::TimeGrid,
) -> Result<DriftSchedule> {
    if expiry <= as_of {
        return Err(Error::Validation(format!(
            "GBM drift schedule requires expiry {expiry} after as_of {as_of}"
        )));
    }
    if !q.is_finite() {
        return Err(Error::Validation(format!(
            "GBM drift schedule dividend yield must be finite, got {q}"
        )));
    }

    let mut times = vec![0.0_f64];
    let mut cumulative = vec![0.0_f64];
    let mut prev_t = 0.0_f64;
    let mut prev_ln_df = 0.0_f64;
    let mut acc = 0.0_f64;
    let mut date = as_of;
    let ctx = DayCountContext::default();

    while date < expiry {
        date = date
            .next_day()
            .ok_or_else(|| Error::Validation("GBM drift schedule date overflow".into()))?;
        let t_i = model_day_count.year_fraction(as_of, date, ctx)?;
        if !t_i.is_finite() || t_i <= prev_t {
            return Err(Error::Validation(format!(
                "GBM drift schedule: distinct carry date {date} collapses onto model time {prev_t}"
            )));
        }
        let df_i = disc_curve.df_between_dates(as_of, date)?;
        if !df_i.is_finite() || df_i <= 0.0 {
            return Err(Error::Validation(format!(
                "GBM drift schedule: invalid discount factor at {date}: {df_i}"
            )));
        }
        let ln_df_i = df_i.ln();
        let step_carry = (prev_ln_df - ln_df_i) - q * (t_i - prev_t);
        if !step_carry.is_finite() {
            return Err(Error::Validation(format!(
                "GBM drift schedule: non-finite interval carry at {date}"
            )));
        }
        acc += step_carry;
        times.push(t_i);
        cumulative.push(acc);
        prev_t = t_i;
        prev_ln_df = ln_df_i;
    }

    let schedule = DriftSchedule::new(times, cumulative)?;
    schedule.cumulative(grid.get_t_max())?;
    Ok(schedule)
}

/// Black-Scholes inputs with discount factor (DF-first approach).
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlackScholesInputsDf {
    /// Current spot price
    pub spot: f64,
    /// Discount factor from `as_of` to expiry (date-based)
    pub df: f64,
    /// Dividend yield / foreign rate (continuous)
    pub q: f64,
    /// Implied volatility
    pub sigma: f64,
    /// Time to expiry in years (vol surface basis)
    pub t: f64,
}

impl BlackScholesInputsDf {
    /// Derive an effective continuously-compounded rate consistent with `t` and `df`.
    ///
    /// Delegates directly to [`zero_rate_from_df`]. Callers handling terminal
    /// (`t == 0.0`) payoffs must branch before calling this helper.
    ///
    /// # Errors
    /// Returns [`Error::Validation`] if `t` is non-finite or non-positive, or if
    /// `df` is non-finite or non-positive, and [`Error::Computation`] if the
    /// inverse rate overflows or underflows to zero for non-unit `df`.
    #[inline]
    pub(crate) fn r_eff(&self) -> Result<f64> {
        zero_rate_from_df(self.df, self.t, "BlackScholesInputsDf")
    }
}

/// Resolve a strictly positive spot level from `spot_id`, enforcing currency consistency.
pub(crate) fn resolve_positive_spot(
    market: &MarketContext,
    spot_id: &PriceId,
    currency: Currency,
    context_label: &str,
) -> Result<f64> {
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            market.get_price(spot_id)?,
            currency,
        )?;
    finstack_quant_core::validation::validate_f64_positive(
        spot,
        &format!("{context_label} asset spot"),
    )?;
    Ok(spot)
}

/// Specification for collecting standard DF-first Black-Scholes market inputs.
pub(crate) struct BsMarketInputSpec<'a> {
    pub context_label: &'a str,
    pub day_count: DayCount,
    pub expiry: Date,
    pub discount_curve_id: &'a CurveId,
    pub spot_id: &'a PriceId,
    pub vol_surface_id: &'a CurveId,
    pub div_yield_id: Option<&'a PriceId>,
    pub currency: Currency,
    pub market_quotes: &'a MarketQuoteOverrides,
    /// Boundary extrapolation policy when querying the volatility surface.
    pub vol_surface_extrapolation:
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation,
    /// Explicit volatility lookup strike; `None` falls back to the resolved positive spot.
    pub vol_strike: Option<f64>,
}

/// Collect DF-first Black-Scholes inputs in a fixed order: time/discount curve,
/// positive spot, optional dividend yield, and volatility at strike.
pub(crate) fn collect_bs_inputs(
    market: &MarketContext,
    as_of: Date,
    spec: BsMarketInputSpec<'_>,
) -> Result<BlackScholesInputsDf> {
    let t = spec
        .day_count
        .year_fraction(as_of, spec.expiry, DayCountContext::default())?;
    let df = market
        .get_discount(spec.discount_curve_id.as_str())?
        .df_between_dates(as_of, spec.expiry)?;
    if !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(format!(
            "{}: invalid discount factor ({df:.6e}) between {as_of} and {}",
            spec.context_label, spec.expiry
        )));
    }
    let spot = resolve_positive_spot(market, spec.spot_id, spec.currency, spec.context_label)?;
    let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
        market,
        spec.div_yield_id,
    )?;
    let vol_strike = spec.vol_strike.unwrap_or(spot);
    let sigma = finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
        spec.market_quotes,
        market,
        spec.vol_surface_id.as_str(),
        t,
        vol_strike,
        spec.vol_surface_extrapolation,
        Some((as_of, spec.expiry)),
    )?;
    Ok(BlackScholesInputsDf {
        spot,
        df,
        q,
        sigma,
        t,
    })
}

#[cfg(test)]
mod tests {
    use super::{BlackScholesInputsDf, build_gbm_drift_schedule};
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::math::time_grid::TimeGrid;
    use time::macros::date;

    #[test]
    fn dated_gbm_drift_schedule_matches_record_02_act360_vs_act365f_example() {
        // Record 02 independent review example:
        // Curve on ACT/360, GBM model on ACT/365F, 365-day expiry, spot 100, q = 0.
        // On curve clock: U = 365/360, C(u) = 0.04 * (u/U) * (1 - u/U), D(u) = exp(-C(u)).
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01);
        let u_max = 365.0_f64 / 360.0_f64;
        let knots: Vec<(f64, f64)> = (0..=365)
            .map(|d| {
                let u = d as f64 / 360.0;
                let frac = u / u_max;
                let c = 0.04 * frac * (1.0 - frac);
                (u, (-c).exp())
            })
            .collect();
        let curve = DiscountCurve::builder("USD-ACT360")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots(knots)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("hump curve");
        let grid = TimeGrid::uniform(1.0, 365).expect("daily ACT/365F grid");

        let schedule =
            build_gbm_drift_schedule(&curve, as_of, expiry, DayCount::Act365F, 0.0, &grid)
                .expect("dated GBM drift schedule");

        let t_182 = 182.0_f64 / 365.0_f64;
        let expected_spot_182 = 100.0 * schedule.cumulative(t_182).expect("cum 182").exp();
        assert!(
            (expected_spot_182 - 101.005_009_126_88).abs() < 1e-8,
            "got {expected_spot_182}, expected 101.00500912688"
        );
        // Dated terminal carry is zero (NOT flattened at day 182).
        let terminal_cum = schedule.cumulative(1.0).expect("cum 365");
        assert!(terminal_cum.abs() < 1e-12, "terminal_cum={terminal_cum}");
    }

    #[test]
    fn black_scholes_inputs_df_r_eff_consistency() {
        let inputs = BlackScholesInputsDf {
            spot: 100.0,
            df: 0.95,
            q: 0.02,
            sigma: 0.20,
            t: 1.0,
        };
        let r_eff = inputs.r_eff().expect("valid inputs");
        // One-year continuously compounded rate for a 0.95 zero price.
        assert!((r_eff - 0.051_293_294_387_550_58).abs() < 1e-10);
    }

    #[test]
    fn black_scholes_inputs_df_edge_cases() {
        let short_horizon = BlackScholesInputsDf {
            spot: 100.0,
            df: 0.9999,
            q: 0.0,
            sigma: 0.20,
            t: 0.001,
        };
        let r_short = short_horizon.r_eff().expect("valid short horizon");
        assert!(r_short > 0.0 && r_short.is_finite());

        for invalid in [
            BlackScholesInputsDf {
                spot: 100.0,
                df: 1.0,
                q: 0.02,
                sigma: 0.20,
                t: 0.0,
            },
            BlackScholesInputsDf {
                spot: 100.0,
                df: f64::MIN_POSITIVE * 0.5,
                q: 0.0,
                sigma: 0.2,
                t: 1e-308,
            },
            BlackScholesInputsDf {
                spot: 100.0,
                df: -0.95,
                q: 0.0,
                sigma: 0.2,
                t: 1.0,
            },
            BlackScholesInputsDf {
                spot: 100.0,
                df: f64::NAN,
                q: 0.0,
                sigma: 0.2,
                t: 0.0,
            },
            BlackScholesInputsDf {
                spot: 100.0,
                df: 0.95,
                q: 0.0,
                sigma: 0.2,
                t: -0.1,
            },
        ] {
            assert!(invalid.r_eff().is_err());
        }
    }
}
