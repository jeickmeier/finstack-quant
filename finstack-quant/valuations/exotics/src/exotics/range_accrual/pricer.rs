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
#[path = "tests/pricer.rs"]
mod tests;
