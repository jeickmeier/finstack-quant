//! Range accrual Monte Carlo and Analytical pricers.
//!
//! This module provides two pricing methods:
//!
//! 1. **Static Replication (Default, `ModelKey::StaticReplication`)**: Uses digital
//!    call spread replication to price the range accrual analytically. Captures
//!    volatility skew/smile naturally.
//!
//! 2. **Monte Carlo (`ModelKey::MonteCarloGBM`)**: Path-dependent simulation for
//!    complex cases.
//!
//! Both methods support:
//! - Absolute or relative bounds (via `BoundsType`)
//! - Quanto asset financing and drift adjustment from the nested `QuantoSpec`
//! - Historical fixings for mid-life valuations (via `past_observations_in_range`)

use crate::exotics::range_accrual::types::RangeAccrual;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::range_accrual::RangeAccrualPayoff;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::volatility::{
    FxVolatilityRequest, resolve_fx_sigma, resolve_sigma_at,
};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Resolve the asset spot in its financing currency.
fn asset_spot(inst: &RangeAccrual, curves: &MarketContext) -> Result<f64> {
    let scalar = curves.get_price(&inst.terms.spot_id)?;
    let expected = inst
        .terms
        .quanto
        .as_ref()
        .map_or(inst.terms.notional.currency(), |q| q.asset_currency);
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            scalar, expected,
        )?;
    finstack_quant_core::validation::validate_f64_positive(spot, "RangeAccrual asset spot")?;
    Ok(spot)
}

/// Expected asset growth under the payoff-currency measure at one observation.
fn asset_growth(
    inst: &RangeAccrual,
    curves: &MarketContext,
    as_of: Date,
    date: Date,
    sigma: f64,
) -> Result<f64> {
    let t = inst
        .terms
        .day_count
        .year_fraction(as_of, date, DayCountContext::default())?;
    let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
        curves,
        inst.terms.div_yield_id.as_ref(),
    )?;
    let payoff_df = curves
        .get_discount(inst.terms.discount_curve_id.as_str())?
        .df_between_dates(as_of, date)?;
    let Some(quanto) = &inst.terms.quanto else {
        return Ok((-q * t).exp() / payoff_df);
    };
    quanto.validate()?;
    let asset_df = curves
        .get_discount(quanto.asset_discount_curve_id.as_str())?
        .df_between_dates(as_of, date)?;
    let fx_spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            curves.get_price(quanto.fx_spot_id.as_str())?,
            inst.terms.notional.currency(),
        )?;
    finstack_quant_core::validation::validate_f64_positive(fx_spot, "RangeAccrual quanto FX spot")?;
    let fx_forward = fx_spot * asset_df / payoff_df;
    finstack_quant_core::validation::validate_f64_positive(
        fx_forward,
        "RangeAccrual quanto FX forward",
    )?;
    let fx_pair = finstack_quant_core::money::fx::CurrencyPair::new(
        quanto.asset_currency,
        inst.terms.notional.currency(),
    )?;
    let fx_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides::default();
    let sigma_fx = resolve_fx_sigma(FxVolatilityRequest {
        overrides: &fx_overrides,
        curves,
        vol_surface_id: quanto.fx_vol_surface_id.as_str(),
        pair: fx_pair,
        as_of,
        expiry: date,
        model_time: t,
        strike: fx_forward,
        forward: fx_forward,
    })?;
    Ok((-(q + quanto.correlation * sigma * sigma_fx) * t).exp() / asset_df)
}

/// Range accrual Monte Carlo pricer.
///
/// # Flat-volatility limitation (audit item 9)
///
/// This pricer simulates the underlying with a **single, constant** GBM
/// volatility — the active unshifted Black quote at the initial spot and
/// final maturity. Geometric Brownian motion is a constant-volatility process,
/// so the Monte Carlo path-set cannot represent a volatility **skew** or
/// **term structure**. On a non-flat surface this MC therefore diverges from
/// [`RangeAccrualStaticReplicationPricer`], which samples the surface
/// per-observation and per-strike (via the digital call-spread replication)
/// and so captures the smile and term structure exactly.
///
/// **Use the static-replication pricer (`ModelKey::StaticReplication`, the
/// default) for any surface that is not flat.** This MC path is retained for
/// flat-vol scenarios and as a cross-check; it is selected only explicitly
/// (`ModelKey::MonteCarloGBM`). Capturing skew/term-structure here would require
/// a local- or stochastic-volatility process, which is outside this crate.
pub struct RangeAccrualMcPricer {
    config: PathDependentPricerConfig,
}

impl RangeAccrualMcPricer {
    /// Create a new range accrual MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default(),
        }
    }

    /// Price a range accrual using Monte Carlo.
    fn price_internal(
        &self,
        inst: &RangeAccrual,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_core::money::Money> {
        inst.validate()?;
        if inst.terms.index_id.is_some() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rate-linked RangeAccrual '{}' cannot use the equity GBM Monte Carlo pricer",
                inst.id
            )));
        }
        let final_date = inst.terms.payment_date.unwrap_or(
            inst.terms
                .observation_dates
                .last()
                .copied()
                .unwrap_or(as_of),
        );
        if final_date <= as_of {
            return Ok(Money::from((0_i64, inst.terms.notional.currency())));
        }
        inst.terms
            .validate_historical_observations("RangeAccrual", &inst.id, as_of)?;

        let future_dates: Vec<Date> = inst
            .terms
            .observation_dates
            .iter()
            .copied()
            .filter(|&date| date > as_of)
            .collect();
        let observation_times = future_dates
            .iter()
            .map(|&date| {
                inst.terms
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())
            })
            .collect::<Result<Vec<_>>>()?;
        if future_dates.is_empty() {
            return compute_known_value(inst, curves, as_of, final_date);
        }

        let initial_spot = asset_spot(inst, curves)?;

        // Compute effective bounds based on BoundsType
        let effective_lower = inst.terms.effective_lower_bound(initial_spot);
        let effective_upper = inst.terms.effective_upper_bound(initial_spot);

        let t =
            inst.terms
                .day_count
                .year_fraction(as_of, final_date, DayCountContext::default())?;

        let disc_curve = curves.get_discount(inst.terms.discount_curve_id.as_str())?;
        let discount_factor = disc_curve.df_between_dates(as_of, final_date)?;
        let r =
            finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
                discount_factor,
                t,
                "range-accrual Monte Carlo drift",
            )?;

        // FLAT-VOL APPROXIMATION (audit item 9 — see the struct-level doc):
        // GBM is a constant-volatility process, so the whole simulation uses a
        // single ATM vol. This deliberately does NOT capture volatility skew or
        // term structure; on a non-flat surface this MC diverges from the
        // static-replication pricer (which samples per-observation and
        // per-strike). Use `ModelKey::StaticReplication` for non-flat surfaces.
        let sigma = resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            curves,
            inst.terms.vol_surface_id.as_str(),
            t,
            initial_spot,
        )?;

        // Match the asset's dated forward at every observation. The payment
        // horizon sets discounting; it does not replace earlier financing.
        let mut drift_dates = future_dates.clone();
        drift_dates.push(final_date);
        drift_dates.sort_unstable();
        drift_dates.dedup();
        let mut drift_times = vec![0.0];
        let mut cumulative_growth = vec![0.0];
        for date in drift_dates {
            let time =
                inst.terms
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
            let growth = asset_growth(inst, curves, as_of, date, sigma)?.ln();
            let last = drift_times.len() - 1;
            if time.total_cmp(&drift_times[last]) != std::cmp::Ordering::Equal {
                drift_times.push(time);
                cumulative_growth.push(growth);
            }
        }
        let drift = finstack_quant_models::monte_carlo::process::gbm::DriftSchedule::new(
            drift_times,
            cumulative_growth,
        )?;
        let observation_multipliers = future_dates
            .iter()
            .zip(&observation_times)
            .map(|(&date, &time)| {
                Ok(
                    (asset_growth(inst, curves, as_of, date, sigma)?.ln() - drift.cumulative(time))
                        .exp(),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let process = GbmProcess::new(GbmParams::new(r, 0.0, sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;
        let time_grid = config.build_time_grid(t, &observation_times)?;
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                final_date,
                observation_times.iter().copied().zip(future_dates),
            );

        // Create payoff with effective bounds and historical fixing info
        let payoff = RangeAccrualPayoff::new_with_history(
            observation_times,
            effective_lower,
            effective_upper,
            inst.terms.coupon_rate * inst.terms.accrual_year_fraction()?,
            inst.terms.notional.amount(),
            inst.terms.past_observations_in_range.unwrap_or(0),
            inst.terms.total_past_observations.unwrap_or(0),
        )?
        .with_observation_multipliers(&observation_multipliers)?
        .with_observation_dates(dates);

        let pricer = PathDependentPricer::new(config).with_settlement_date(final_date);
        let result = pricer.price(
            &process,
            initial_spot,
            time_grid,
            &payoff,
            inst.terms.notional.currency(),
            discount_factor,
        )?;

        Ok(result.estimate.mean)
    }
}

/// Compute the discounted value of a fully observed but unpaid range accrual.
fn compute_known_value(
    inst: &RangeAccrual,
    curves: &MarketContext,
    as_of: Date,
    payment_date: Date,
) -> Result<Money> {
    match (
        inst.terms.past_observations_in_range,
        inst.terms.total_past_observations,
    ) {
        (Some(in_range), Some(total)) if total > 0 => {
            let accrual_fraction = in_range as f64 / total as f64;
            let fv = inst.terms.notional.amount()
                * inst.terms.coupon_rate
                * inst.terms.accrual_year_fraction()?
                * accrual_fraction;
            let discount_factor = curves
                .get_discount(inst.terms.discount_curve_id.as_str())?
                .df_between_dates(as_of, payment_date)?;
            Ok(Money::from_model_value(
                fv * discount_factor,
                inst.terms.notional.currency(),
            )?)
        }
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "RangeAccrual '{}' is fully observed but historical fixing counts are missing or invalid",
            inst.id
        ))),
    }
}

impl Default for RangeAccrualMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for RangeAccrualMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::RangeAccrual, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "range_accrual.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let range_accrual = expect_inst::<RangeAccrual>(instrument, InstrumentType::RangeAccrual)?;

        let pv = self.price_internal(range_accrual, market, as_of)?;

        Ok(ValuationResult::stamped(range_accrual.id(), as_of, pv))
    }
}

/// Range accrual static replication pricer.
pub struct RangeAccrualStaticReplicationPricer;

impl Pricer for RangeAccrualStaticReplicationPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::RangeAccrual, ModelKey::StaticReplication)
    }

    #[tracing::instrument(
        name = "range_accrual.static_replication.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let range_accrual = expect_inst::<RangeAccrual>(instrument, InstrumentType::RangeAccrual)?;

        let pv = compute_pv(range_accrual, market, as_of)?;

        Ok(ValuationResult::stamped(range_accrual.id(), as_of, pv))
    }
}

/// Present value using Static Replication (Analytic).
///
/// Replicates the range accrual as a sum of digital options (binary call spreads).
/// Captures volatility skew/smile and term structure naturally from the surface.
///
/// This method:
/// - Uses effective bounds based on `BoundsType` (absolute or relative to initial spot)
/// - Projects in asset currency with quanto drift and discounts in payoff currency
/// - Includes historical fixings in the accrual calculation for mid-life valuations
pub(crate) fn compute_pv(
    inst: &RangeAccrual,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    use finstack_quant_core::math::special_functions::norm_cdf;
    use finstack_quant_models::closed_form::d1_d2_black76;

    inst.validate()?;
    if inst.terms.index_id.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Rate-linked RangeAccrual '{}' cannot use equity static replication",
            inst.id
        )));
    }

    let final_date = inst.terms.payment_date.unwrap_or(
        inst.terms
            .observation_dates
            .last()
            .copied()
            .unwrap_or(as_of),
    );
    if final_date <= as_of {
        return Ok(Money::from((0_i64, inst.terms.notional.currency())));
    }
    inst.terms
        .validate_historical_observations("RangeAccrual", &inst.id, as_of)?;

    let future_dates: Vec<Date> = inst
        .terms
        .observation_dates
        .iter()
        .copied()
        .filter(|&date| date > as_of)
        .collect();
    if future_dates.is_empty() {
        return compute_known_value(inst, market, as_of, final_date);
    }

    let initial_spot = asset_spot(inst, market)?;

    // Compute effective bounds based on BoundsType
    let effective_lower = inst.terms.effective_lower_bound(initial_spot);
    let effective_upper = inst.terms.effective_upper_bound(initial_spot);

    let disc_curve = market.get_discount(inst.terms.discount_curve_id.as_str())?;
    let discount_factor = disc_curve.df_between_dates(as_of, final_date)?;

    // Count future observations
    let future_obs_count = future_dates.len();
    let mut total_expected_in_range = 0.0;

    for &date in &future_dates {
        let t_obs = inst
            .terms
            .day_count
            .year_fraction(as_of, date, DayCountContext::default())?;

        if t_obs <= 0.0 {
            // Equal model time on a strictly future date (e.g., ThirtyE360
            // Jan 30 -> Jan 31): evaluate deterministically on its dated forward.
            let forward = initial_spot * asset_growth(inst, market, as_of, date, 0.0)?;
            if (effective_lower..=effective_upper).contains(&forward) {
                total_expected_in_range += 1.0;
            }
            continue;
        }

        let sigma = resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            market,
            inst.terms.vol_surface_id.as_str(),
            t_obs,
            initial_spot,
        )?;
        let forward = initial_spot * asset_growth(inst, market, as_of, date, sigma)?;

        // A zero quote at one strike does not establish a point mass. Require
        // an explicit flat zero override or an entirely zero quoted surface.
        let quotes = &inst.instrument_pricing_overrides.market_quotes;
        let deterministic = sigma == 0.0
            && match quotes.implied_volatility {
                Some(vol) => vol == 0.0,
                None => market
                    .get_surface(inst.terms.vol_surface_id.as_str())
                    .is_ok_and(|surface| surface.vols().iter().all(|&vol| vol == 0.0)),
            };
        if deterministic {
            total_expected_in_range += if (effective_lower..=effective_upper).contains(&forward) {
                1.0
            } else {
                0.0
            };
            continue;
        }

        // Digital Call Probability P(S_t > K) via finite-width call spread.
        //
        // Using a relative 1bp spread replaces the analytically thin N(d₂)
        // digital with a hedgeable call spread that captures the volatility
        // skew across arbitrary underlying scales (equity index vs FX rate).
        //
        //   P(S > K) ≈ [Call(K - h/2) - Call(K + h/2)] / h
        //
        // where h = K * DIGITAL_SPREAD_REL and Call(k) is the undiscounted
        // Black-76 call price at strike k.
        //
        // Lower node is clamped to DIGITAL_SPREAD_FLOOR to ensure K - h/2 > 0.
        const DIGITAL_SPREAD_REL: f64 = 1e-4; // 1 bp of strike
        const DIGITAL_SPREAD_FLOOR: f64 = 1e-12; // prevent non-positive strikes

        // Undiscounted Black-76 call price: F·N(d1) - K·N(d2)
        let black_call = |k: f64| -> Result<f64> {
            let vol = resolve_sigma_at(
                &inst.instrument_pricing_overrides.market_quotes,
                market,
                inst.terms.vol_surface_id.as_str(),
                t_obs,
                k,
            )?;
            let std_dev = vol * t_obs.sqrt();
            if std_dev < 1e-6 {
                return Ok((forward - k).max(0.0));
            }
            let (d1, d2) = d1_d2_black76(forward, k, vol, t_obs);
            Ok(forward * norm_cdf(d1)? - k * norm_cdf(d2)?)
        };

        // Digital call probability using finite-width call spread.
        // The spread half-width is clipped so K - h/2 ≥ DIGITAL_SPREAD_FLOOR.
        let calc_prob_above = |strike: f64| -> finstack_quant_core::Result<f64> {
            let half_h = 0.5 * strike * DIGITAL_SPREAD_REL;
            let k_lo = (strike - half_h).max(DIGITAL_SPREAD_FLOOR);
            let k_hi = strike + half_h;
            // Effective spread width (may be narrower near zero)
            let spread = k_hi - k_lo;
            if spread < 1e-12 {
                // Degenerate: fall back to a binary step on the forward
                return Ok(if forward > strike { 1.0 } else { 0.0 });
            }
            let prob = (black_call(k_lo)? - black_call(k_hi)?) / spread;
            Ok(prob.clamp(0.0, 1.0))
        };

        let p_lower = calc_prob_above(effective_lower)?;
        let p_upper = calc_prob_above(effective_upper)?;

        // Prob in range [L, U] = P(S > L) - P(S > U)
        let p_in_range = (p_lower - p_upper).clamp(0.0, 1.0);
        total_expected_in_range += p_in_range;
    }

    // Include historical fixings in the total
    // Total observations = past observations + future observations
    let past_in_range = inst.terms.past_observations_in_range.unwrap_or(0) as f64;
    let total_past_obs = inst.terms.total_past_observations.unwrap_or(0);

    // Total observations across full life of instrument
    let total_obs_count = total_past_obs + future_obs_count;
    if total_obs_count == 0 {
        return Ok(Money::from((0_i64, inst.terms.notional.currency())));
    }

    // Expected total days in range = known past + expected future
    let expected_total_in_range = past_in_range + total_expected_in_range;

    // Accrual fraction = expected days in range / total days
    let expected_fraction = expected_total_in_range / (total_obs_count as f64);

    // Future value and present value
    let fv = inst.terms.notional.amount()
        * inst.terms.coupon_rate
        * inst.terms.accrual_year_fraction()?
        * expected_fraction;
    let pv = fv * discount_factor;

    Money::from_model_value(pv, inst.terms.notional.currency())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exotics::range_accrual::types::RangeAccrual;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0, 140.0])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .build()
            .expect("surface");

        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(0.02).expect("valid scalar"),
            )
    }

    #[test]
    fn analytic_range_accrual_returns_zero_when_all_observations_are_past_and_no_history_is_supplied()
     {
        let as_of = date(2024, 4, 30);
        let mut inst = RangeAccrual::example().expect("example");
        inst.terms.start_date = date(2023, 12, 31);
        inst.terms.observation_dates = vec![as_of];
        inst.terms.payment_date = Some(as_of);
        inst.terms.past_observations_in_range = None;
        inst.terms.total_past_observations = None;

        let pv = compute_pv(&inst, &market(as_of), as_of).expect("pv");
        assert_eq!(pv.amount(), 0.0);
    }

    #[test]
    fn analytic_range_accrual_payment_date_changes_discounting_only() {
        let as_of = date(2024, 1, 1);
        let base = RangeAccrual::example().expect("example");
        let mut delayed = base.clone();
        delayed.terms.payment_date = Some(date(2025, 12, 31));

        let curves = market(as_of);
        let base_pv = compute_pv(&base, &curves, as_of).expect("base pv");
        let delayed_pv = compute_pv(&delayed, &curves, as_of).expect("delayed pv");

        assert!(base_pv.amount() > 0.0);
        assert!(delayed_pv.amount() > 0.0);
        assert!(delayed_pv.amount() < base_pv.amount());
    }

    #[test]
    fn fully_observed_unpaid_range_accrual_is_discounted() {
        let as_of = date(2024, 6, 30);
        let payment_date = date(2025, 6, 30);
        let mut inst = RangeAccrual::example().expect("example");
        inst.terms.observation_dates = vec![date(2024, 1, 31), date(2024, 2, 29)];
        inst.terms.payment_date = Some(payment_date);
        inst.terms.past_observations_in_range = Some(1);
        inst.terms.total_past_observations = Some(2);

        let curves = market(as_of);
        let pv = compute_pv(&inst, &curves, as_of).expect("known unpaid pv");
        let df = curves
            .get_discount(&inst.terms.discount_curve_id)
            .expect("curve")
            .df_between_dates(as_of, payment_date)
            .expect("df");
        let expected = inst.terms.notional.amount()
            * inst.terms.coupon_rate
            * inst.terms.accrual_year_fraction().expect("accrual factor")
            * 0.5
            * df;
        assert!((pv.amount() - expected).abs() < 1e-10);
    }

    #[test]
    fn paid_range_accrual_has_zero_value_without_live_market_inputs() {
        let as_of = date(2025, 7, 1);
        let mut inst = RangeAccrual::example().expect("example");
        inst.terms.observation_dates = vec![date(2024, 1, 31)];
        inst.terms.payment_date = Some(date(2025, 6, 30));
        inst.terms.past_observations_in_range = Some(1);
        inst.terms.total_past_observations = Some(1);

        let pv = compute_pv(&inst, &MarketContext::new(), as_of).expect("settled pv");
        assert_eq!(pv.amount(), 0.0);
    }

    #[test]
    fn configured_dividend_yield_must_exist_and_be_unitless() {
        let as_of = date(2024, 1, 1);
        let inst = RangeAccrual::example().expect("example");
        let base_market = market(as_of);
        let no_div_market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve")
            .insert_surface(
                VolSurface::builder("SPX-VOL")
                    .secondary_axis(VolSurfaceAxis::Strike)
                    .quote_type(VolQuoteType::BlackLognormal)
                    .interpolation_mode(VolInterpolationMode::Vol)
                    .expiries(&[0.25, 0.5, 1.0, 2.0])
                    .secondary_values(&[80.0, 100.0, 120.0, 140.0])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .build()
                    .expect("surface"),
            )
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        let price_div_market = market(as_of).insert_price(
            "SPX-DIV",
            MarketScalar::price(Money::from((2_i64, Currency::USD))),
        );

        assert!(compute_pv(&inst, &no_div_market, as_of).is_err());
        assert!(compute_pv(&inst, &price_div_market, as_of).is_err());
        let mut no_div_inst = inst;
        no_div_inst.terms.div_yield_id = None;
        let pv_explicit_none = compute_pv(&no_div_inst, &base_market, as_of)
            .expect("explicitly absent dividend yield is zero carry");
        assert!(pv_explicit_none.amount().is_finite());
    }

    #[test]
    fn registry_model_selection_is_independent_of_mc_seed_override() {
        let as_of = date(2024, 1, 1);
        let curves = market(as_of);
        let mut without_seed = RangeAccrual::example().expect("example");
        without_seed.terms.observation_dates = vec![date(2024, 6, 30), date(2024, 12, 31)];
        without_seed.terms.payment_date = Some(date(2025, 1, 2));
        let mut with_seed = without_seed.clone();
        with_seed
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("stress".to_string());

        let direct_analytic =
            compute_pv(&without_seed, &curves, as_of).expect("direct static-replication price");
        let default_without_seed = without_seed
            .price_with_metrics(
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("default model without seed");
        let default_with_seed = with_seed
            .price_with_metrics(
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("default model with seed");
        let direct_without_seed = without_seed
            .value(&curves, as_of)
            .expect("direct default model without seed");
        let direct_with_seed = with_seed
            .value(&curves, as_of)
            .expect("direct default model with seed");

        assert_eq!(default_without_seed.value, direct_analytic);
        assert_eq!(default_with_seed.value, direct_analytic);
        assert_eq!(default_with_seed.value, default_without_seed.value);
        assert_eq!(direct_without_seed, direct_analytic);
        assert_eq!(direct_with_seed, direct_analytic);

        without_seed.instrument_pricing_overrides = without_seed
            .instrument_pricing_overrides
            .clone()
            .with_mc_paths(256);
        with_seed.instrument_pricing_overrides = with_seed
            .instrument_pricing_overrides
            .clone()
            .with_mc_paths(256);
        let explicit_mc_without_seed = without_seed
            .price_with_metrics(
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default()
                    .with_model(ModelKey::MonteCarloGBM),
            )
            .expect("explicit MC without seed");
        let explicit_mc_with_seed = with_seed
            .price_with_metrics(
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default()
                    .with_model(ModelKey::MonteCarloGBM),
            )
            .expect("explicit MC with seed");
        let repeated_mc_with_seed = with_seed
            .price_with_metrics(
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default()
                    .with_model(ModelKey::MonteCarloGBM),
            )
            .expect("repeat explicit MC with seed");

        assert_eq!(repeated_mc_with_seed.value, explicit_mc_with_seed.value);
        assert_ne!(explicit_mc_without_seed.value, explicit_mc_with_seed.value);
    }

    #[test]
    fn default_registry_and_direct_paths_share_static_kernel() {
        let as_of = date(2024, 1, 1);
        let mut rate_linked = RangeAccrual::example().expect("example");
        rate_linked.terms.index_id = Some(finstack_quant_core::types::IndexId::new("SOFR"));
        rate_linked.terms.forward_curve_id =
            Some(finstack_quant_core::types::CurveId::new("SOFR-3M"));
        rate_linked.terms.index_tenor = Some(
            finstack_quant_core::dates::Tenor::new(
                3,
                finstack_quant_core::dates::TenorUnit::Months,
            )
            .expect("valid tenor fixture"),
        );

        let direct = rate_linked
            .value(&market(as_of), as_of)
            .expect_err("direct static path must reject a rate-linked contract");
        let registered = rate_linked
            .price_with_metrics(
                &market(as_of),
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect_err("registered static path must reject a rate-linked contract");

        let expected = "cannot use equity static replication";
        assert!(direct.to_string().contains(expected));
        assert!(registered.to_string().contains(expected));
        let settled_kernel = compute_pv(&rate_linked, &MarketContext::new(), date(2100, 1, 1))
            .expect_err("rate-linked guard must precede the settled-payment shortcut");
        assert!(settled_kernel.to_string().contains(expected));
    }

    fn deterministic_range(as_of: Date) -> RangeAccrual {
        let mut inst = RangeAccrual::example_absolute_bounds().expect("range");
        inst.terms.start_date = as_of;
        inst.terms.observation_dates = vec![date(2025, 7, 2)];
        inst.terms.payment_date = Some(date(2026, 1, 1));
        inst.terms.notional = Money::from((1_000_000_i64, Currency::USD));
        inst.terms.coupon_rate = 0.1;
        inst.terms.spot_id = "SPX-SPOT".into();
        inst.terms.vol_surface_id = "SPX-VOL".into();
        inst.terms.div_yield_id = None;
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(16);
        inst
    }

    #[test]
    fn capture_range_keeps_real_dates_and_leaves_numerical_steps_undated() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, 1, 1);
        let inst = deterministic_range(as_of);
        let market = market(as_of);
        let pricer = RangeAccrualMcPricer::new();
        let price = || pricer.price_internal(&inst, &market, as_of);
        let reference = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(2, 9)),
            tree: None,
        };
        let (value, capture) = with_capture(Some(&request), price).unwrap();
        assert_eq!(value, reference);
        let data = capture.unwrap().paths.unwrap();
        let observation = inst.terms.observation_dates[0];
        let time = inst
            .terms
            .day_count
            .year_fraction(as_of, observation, DayCountContext::default())
            .unwrap();
        for path in &data.paths {
            assert_eq!(path.dates.len(), path.times.len());
            assert!(path.dates.iter().any(Option::is_none));
            assert_eq!(
                path.dates.iter().flatten().copied().collect::<Vec<_>>(),
                [as_of, observation, inst.terms.payment_date.unwrap()]
            );
            let step = path
                .dates
                .iter()
                .position(|d| *d == Some(observation))
                .unwrap();
            assert_eq!(path.times[step], time);
        }
    }

    #[test]
    fn range_mc_uses_dated_carry_and_only_discounts_at_payment() {
        let as_of = date(2025, 1, 1);
        let mut inst = deterministic_range(as_of);
        inst.terms.lower_bound = 99.0;
        inst.terms.upper_bound = 101.0;
        inst.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, 1.0), (1.0, 0.9), (2.0, 0.8)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let curves = market(as_of).insert(curve).expect("insert market curve");
        for (payment, df) in [(date(2026, 1, 1), 0.9), (date(2027, 1, 1), 0.8)] {
            inst.terms.payment_date = Some(payment);
            let expected = 1_000_000.0 * 0.1 * 182.0 / 360.0 * df;
            let mc = RangeAccrualMcPricer::new()
                .price_internal(&inst, &curves, as_of)
                .expect("MC")
                .amount();
            let analytical = compute_pv(&inst, &curves, as_of)
                .expect("analytical")
                .amount();
            assert!((mc - expected).abs() < 1e-8, "{mc} vs {expected}");
            assert!((analytical - expected).abs() < 1e-8);
        }
    }

    #[test]
    fn deterministic_range_boundaries_are_inclusive_without_changing_stochastic_smiles() {
        let as_of = date(2025, 1, 1);
        let mut inst = deterministic_range(as_of);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 1.0])
            .secondary_values(&[90.0, 100.0, 110.0])
            .row(&[0.0, 0.0, 0.0])
            .row(&[0.0, 0.0, 0.0])
            .build()
            .expect("surface");
        let curves = market(as_of)
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface);
        let full_coupon = 1_000_000.0 * 0.1 * 182.0 / 360.0;
        for (lower, upper, fraction) in [
            (100.0, 110.0, 1.0),
            (90.0, 100.0, 1.0),
            (100.01, 110.0, 0.0),
            (90.0, 99.99, 0.0),
            (99.99, 100.01, 1.0),
        ] {
            inst.terms.lower_bound = lower;
            inst.terms.upper_bound = upper;
            let actual = compute_pv(&inst, &curves, as_of)
                .expect("analytical")
                .amount();
            assert!(
                (actual - full_coupon * fraction).abs() < 1e-8,
                "{actual} vs fraction {fraction}"
            );
        }
        // An isolated zero ATM quote is not a deterministic distribution.
        let smile = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 1.0])
            .secondary_values(&[90.0, 100.0, 110.0])
            .row(&[0.2, 0.0, 0.2])
            .row(&[0.2, 0.0, 0.2])
            .build()
            .expect("surface");
        inst.terms.lower_bound = 100.0;
        inst.terms.upper_bound = 110.0;
        let smile_price = compute_pv(&inst, &curves.clone().insert_surface(smile), as_of)
            .expect("smile price")
            .amount();
        assert!(
            smile_price < full_coupon * 0.9,
            "isolated zero quote incorrectly paid full coupon"
        );
        inst.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(1e-4);
        let positive_vol_price = compute_pv(&inst, &curves, as_of)
            .expect("small vol")
            .amount();
        assert!(positive_vol_price > full_coupon * 0.4 && positive_vol_price < full_coupon * 0.6);
    }

    #[test]
    fn equal_model_time_range_observations_use_their_own_dated_forward() {
        let as_of = date(2025, 1, 1);
        let first = date(2025, 1, 30);
        let second = date(2025, 1, 31);
        let mut inst = deterministic_range(as_of);
        inst.terms.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
        inst.terms.observation_dates = vec![first, second];
        inst.terms.payment_date = Some(second);
        inst.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-0.05_f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let first_forward = 100.0 / curve.df_between_dates(as_of, first).expect("first DF");
        let payment_df = curve.df_between_dates(as_of, second).expect("payment DF");
        inst.terms.lower_bound = first_forward - 0.0001;
        inst.terms.upper_bound = first_forward + 0.0001;
        let curves = market(as_of).insert(curve).expect("insert market curve");
        let expected = 1_000_000.0 * 0.1 * (29.0 / 360.0) * 0.5 * payment_df;
        let mc = RangeAccrualMcPricer::new()
            .price_internal(&inst, &curves, as_of)
            .expect("MC")
            .amount();
        let analytical = compute_pv(&inst, &curves, as_of)
            .expect("analytical")
            .amount();
        assert!((mc - expected).abs() < 1e-8, "{mc} vs {expected}");
        assert!(
            (analytical - expected).abs() < 1e-8,
            "{analytical} vs {expected}"
        );
    }

    #[test]
    fn positive_vol_quanto_range_matches_lognormal_probability() {
        let as_of = date(2025, 1, 1);
        let mut inst = deterministic_range(as_of);
        inst.terms.lower_bound = 100.0;
        inst.terms.upper_bound = 120.0;
        inst.terms.div_yield_id = Some("SPX-DIV".into());
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(40_000);
        let sigma = 0.20;
        let sigma_fx = 0.15;
        let q = 0.01;
        let t = 182.0 / 360.0;
        let payment_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (182.0 / 365.0, 0.99), (1.0, 0.90)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("USD curve");
        let asset_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (182.0 / 365.0, 0.98), (1.0, 0.92)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("EUR curve");
        let fx_surface = VolSurface::builder("EURUSD-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.1, 2.0])
            .secondary_values(&[0.5, 2.0])
            .row(&[sigma_fx; 2])
            .row(&[sigma_fx; 2])
            .build()
            .expect("FX vol");
        let curves = market(as_of)
            .insert(payment_curve)
            .expect("insert market curve")
            .insert(asset_curve)
            .expect("insert market curve")
            .insert_surface(fx_surface)
            .insert_price("SPX-DIV", MarketScalar::unitless(q).expect("valid scalar"))
            .insert_price("EURUSD", MarketScalar::unitless(1.1).expect("valid scalar"));
        let pricer = RangeAccrualMcPricer {
            config: PathDependentPricerConfig {
                steps_per_year: 4.0,
                min_steps: 1,
                use_parallel: false,
                antithetic: false,
                ..Default::default()
            },
        };
        let full_coupon = 1_000_000.0 * 0.1 * t * 0.90;
        for correlation in [-0.6, 0.6] {
            inst.terms.quanto = Some(
                finstack_quant_valuations_core::instruments::QuantoSpec::new(
                    correlation,
                    "EURUSD-VOL",
                    Currency::EUR,
                    "EUR-OIS",
                    "EURUSD",
                )
                .expect("quanto"),
            );
            // Q^USD forward for an EUR asset: S/DF_EUR * exp[-(q+rho*sigma*sigmaFX)*T].
            let forward = 100.0 / 0.98 * (-(q + correlation * sigma * sigma_fx) * t).exp();
            let std = sigma * t.sqrt();
            let z_lower = ((100.0_f64 / forward).ln() + 0.5 * sigma * sigma * t) / std;
            let z_upper = ((120.0_f64 / forward).ln() + 0.5 * sigma * sigma * t) / std;
            let probability = finstack_quant_core::math::special_functions::norm_cdf(z_upper)
                .expect("valid normal variate")
                - finstack_quant_core::math::special_functions::norm_cdf(z_lower)
                    .expect("valid normal variate");
            let expected = full_coupon * probability;
            let analytical = compute_pv(&inst, &curves, as_of)
                .expect("quanto analytical")
                .amount();
            assert!(
                (analytical - expected).abs() < 0.01,
                "rho={correlation}: analytic={analytical}, expected={expected}"
            );
            let mc = pricer
                .price_internal(&inst, &curves, as_of)
                .expect("quanto MC")
                .amount();
            let sampling_stderr =
                full_coupon * (probability * (1.0 - probability) / 40_000.0).sqrt();
            assert!(
                (mc - expected).abs() < 5.0 * sampling_stderr,
                "rho={correlation}: MC={mc}, expected={expected}, binomial stderr={sampling_stderr}"
            );
        }
    }

    #[test]
    fn deterministic_range_includes_nonflat_dated_forward_at_either_bound() {
        let as_of = date(2025, 1, 1);
        let mut inst = deterministic_range(as_of);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (182.0 / 365.0, 0.8), (1.0, 0.75)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let zero_surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.1, 2.0])
            .secondary_values(&[90.0, 150.0])
            .row(&[0.0; 2])
            .row(&[0.0; 2])
            .build()
            .expect("zero vol");
        let curves = market(as_of)
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(zero_surface);
        // S/DF at the observation is exactly 100 / .8 = 125; payment DF is .75.
        let expected = 1_000_000.0 * 0.1 * (182.0 / 360.0) * 0.75;
        for (lower, upper) in [(125.0, 135.0), (115.0, 125.0)] {
            inst.terms.lower_bound = lower;
            inst.terms.upper_bound = upper;
            let actual = compute_pv(&inst, &curves, as_of)
                .expect("dated boundary")
                .amount();
            assert!(
                (actual - expected).abs() < 1e-8,
                "[{lower}, {upper}]: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn rho_reprices_with_the_requested_model() {
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::{MetricId, bump_discount_curve_parallel};

        let as_of = date(2024, 1, 1);
        let curves = market(as_of);
        let mut inst = RangeAccrual::example().expect("example");
        inst.terms.observation_dates = vec![date(2024, 6, 30), date(2024, 12, 31)];
        inst.terms.payment_date = Some(date(2025, 1, 2));
        inst.instrument_pricing_overrides =
            inst.instrument_pricing_overrides.clone().with_mc_paths(256);
        let mc = || PricingOptions::default().with_model(ModelKey::MonteCarloGBM);

        let rho = inst
            .price_with_metrics(&curves, as_of, &[MetricId::Rho], mc())
            .expect("mc rho")
            .metric(MetricId::Rho)
            .expect("rho present");

        let mc_pv = |bp: f64| {
            let bumped = bump_discount_curve_parallel(&curves, &inst.terms.discount_curve_id, bp)
                .expect("bumped market");
            inst.price_with_metrics(&bumped, as_of, &[], mc())
                .expect("mc pv")
                .value
                .amount()
        };
        let expected = (mc_pv(1.0) - mc_pv(-1.0)) / 2.0;
        assert!(
            (rho - expected).abs() <= 1e-9 * expected.abs().max(1e-12),
            "MC rho {rho} must match the same-model central bump {expected}"
        );
    }

    #[test]
    fn static_replication_is_scale_invariant_across_spx_and_jpy_usd() {
        let as_of = date(2025, 1, 1);
        let sigma = 0.20_f64;
        let tau = 1.0_f64;
        let df = (-0.03_f64 * tau).exp();
        let obs = date(2026, 1, 1);

        let std = sigma * tau.sqrt();
        let fwd_scale = 1.0 / df;
        let z_lo = ((0.90_f64 / fwd_scale).ln() + 0.5 * sigma * sigma * tau) / std;
        let z_hi = ((1.10_f64 / fwd_scale).ln() + 0.5 * sigma * sigma * tau) / std;
        let prob = finstack_quant_core::math::special_functions::norm_cdf(z_hi).expect("norm")
            - finstack_quant_core::math::special_functions::norm_cdf(z_lo).expect("norm");

        for spot in [5_000.0_f64, 0.0065_f64] {
            let curve = DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, df)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve");
            let surface = VolSurface::builder("SPX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.25, 1.0, 2.0])
                .secondary_values(&[spot * 0.5, spot, spot * 1.5])
                .row(&[sigma; 3])
                .row(&[sigma; 3])
                .row(&[sigma; 3])
                .build()
                .expect("surface");
            let curves = MarketContext::new()
                .insert(curve)
                .expect("curve")
                .insert_surface(surface)
                .insert_price("SPX-SPOT", MarketScalar::unitless(spot).expect("spot"))
                .insert_price("SPX-DIV", MarketScalar::unitless(0.0).expect("div"));

            let mut inst = RangeAccrual::example().expect("example");
            inst.terms.start_date = as_of;
            inst.terms.observation_dates = vec![obs];
            inst.terms.payment_date = Some(obs);
            inst.terms.lower_bound = spot * 0.90;
            inst.terms.upper_bound = spot * 1.10;
            inst.terms.bounds_type = crate::exotics::range_accrual::BoundsType::Absolute;
            inst.terms.day_count = finstack_quant_core::dates::DayCount::Act365F;

            let expected = inst.terms.notional.amount() * inst.terms.coupon_rate * tau * df * prob;
            let actual = compute_pv(&inst, &curves, as_of).expect("pv").amount();
            assert!(
                (actual - expected).abs() < 1e-3 * expected.max(1.0),
                "spot={spot}: actual={actual}, expected={expected}"
            );
        }
    }

    #[test]
    fn validates_positive_bounds_phantom_history_and_thirty_e360_observation() {
        let as_of = date(2025, 1, 1);
        let mut neg_bound = RangeAccrual::example().expect("example");
        neg_bound.terms.lower_bound = -0.01;
        assert!(neg_bound.validate().is_err());

        let mut phantom_hist = RangeAccrual::example().expect("example");
        phantom_hist.terms.start_date = date(2025, 1, 1);
        phantom_hist.terms.observation_dates = vec![date(2025, 6, 30)];
        phantom_hist.terms.payment_date = Some(date(2025, 6, 30));
        phantom_hist.terms.past_observations_in_range = Some(1);
        phantom_hist.terms.total_past_observations = Some(1);
        assert!(compute_pv(&phantom_hist, &market(as_of), as_of).is_err());

        // Invalid settled contract must still error before returning 0.0.
        let mut bad_settled = RangeAccrual::example().expect("example");
        bad_settled.terms.lower_bound = -0.01;
        assert!(compute_pv(&bad_settled, &MarketContext::new(), date(2030, 1, 1)).is_err());

        // ThirtyE360 Jan 30 -> Jan 31 has t_obs == 0.0 despite date > as_of: must not be dropped.
        let jan30 = date(2025, 1, 30);
        let jan31 = date(2025, 1, 31);
        let mut thirty = deterministic_range(jan30);
        thirty.terms.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
        thirty.terms.observation_dates = vec![jan31, date(2025, 6, 30)];
        thirty.terms.payment_date = Some(date(2025, 6, 30));
        thirty.terms.lower_bound = 99.0;
        thirty.terms.upper_bound = 101.0;
        thirty
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);

        let curves = market(jan30);
        let pv = compute_pv(&thirty, &curves, jan30).expect("thirty e360 future obs");
        let df = curves
            .get_discount("USD-OIS")
            .expect("disc")
            .df_between_dates(jan30, date(2025, 6, 30))
            .expect("df");
        // jan31 (t_obs == 0.0 under ThirtyE360) has forward 100.0 (in range [99, 101]);
        // jun30 grows above 101.0 (out of range), so exactly 1 of 2 future observations accrues.
        let expected_jan30_obs_plus_jun30 = 1_000_000.0 * 0.1 * (150.0 / 360.0) * 0.5 * df;
        assert!(
            (pv.amount() - expected_jan30_obs_plus_jun30).abs() < 1e-6,
            "pv={}, expected={expected_jan30_obs_plus_jun30}",
            pv.amount()
        );
    }
}
