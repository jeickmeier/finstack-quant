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
//! - Absolute bounds, or bounds relative to the level fixed at inception (via `BoundsType`)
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
use finstack_quant_valuations_core::instruments::pricing::volatility::{
    FxVolatilityRequest, resolve_fx_sigma, resolve_sigma_at,
};
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};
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
    quanto_yield: f64,
) -> Result<f64> {
    let t = inst
        .terms
        .day_count
        .year_fraction(as_of, date, DayCountContext::default())?;
    let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
        curves,
        inst.terms.div_yield_id.as_ref(),
    )?;
    let curve = inst
        .terms
        .quanto
        .as_ref()
        .map_or(&inst.terms.discount_curve_id, |quanto| {
            &quanto.asset_discount_curve_id
        });
    let asset_df = curves
        .get_discount(curve.as_str())?
        .df_between_dates(as_of, date)?;
    Ok((-(q + quanto_yield) * t).exp() / asset_df)
}

/// Freeze both volatilities at the selected quote horizon. The GBM owner
/// selects its last fixing once, while static replication selects each date.
fn quanto_yield(
    inst: &RangeAccrual,
    curves: &MarketContext,
    as_of: Date,
    date: Date,
    t: f64,
    sigma: f64,
) -> Result<f64> {
    let Some(quanto) = &inst.terms.quanto else {
        return Ok(0.0);
    };
    quanto.validate()?;
    let payoff_df = curves
        .get_discount(inst.terms.discount_curve_id.as_str())?
        .df_between_dates(as_of, date)?;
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
        delta_rel_tol: 1e-3,
        overrides: &fx_overrides,
        curves,
        vol_surface_id: quanto.fx_vol_surface_id.as_str(),
        pair: fx_pair,
        as_of,
        expiry: date,
        model_time: t,
        strike: fx_forward,
        forward: fx_forward,
        extrapolation: inst
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation,
    })?;
    Ok(quanto.correlation * sigma * sigma_fx)
}

/// Range accrual Monte Carlo pricer.
///
/// # Flat-volatility limitation (audit item 9)
///
/// This pricer simulates the underlying with a **single, constant** GBM
/// volatility — the active unshifted Black quote at the initial spot and
/// last live observation. Geometric Brownian motion is a constant-volatility process,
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
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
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
        let final_date = inst.last_payment_date(curves, as_of)?.unwrap_or(as_of);
        if !PaymentDisposition::payable(inst.payment_status, final_date, as_of)? {
            return Ok(Money::from((0_i64, inst.terms.notional.currency())));
        }
        let known = curves.get_information_date(as_of);
        inst.validate_historical_observations_at(known)?;

        let future_dates: Vec<Date> = inst
            .terms
            .observation_dates
            .iter()
            .copied()
            .filter(|&date| date > known)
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

        let (effective_lower, effective_upper) = inst.terms.effective_bounds()?;

        let last_fixing = *future_dates.last().ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing last range fixing".into())
        })?;
        let t =
            inst.terms
                .day_count
                .year_fraction(as_of, last_fixing, DayCountContext::default())?;
        if observation_times
            .iter()
            .any(|time| !time.is_finite() || *time <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "a future range fixing requires a positive model time for GBM".into(),
            ));
        }

        let disc_curve = curves.get_discount(inst.terms.discount_curve_id.as_str())?;
        let discount_factor = disc_curve.df_between_dates(as_of, final_date)?;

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
            inst.instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            Some((as_of, last_fixing)),
        )?;

        // Match the asset's dated forward at every observation. The payment
        // horizon sets discounting; it does not replace earlier financing.
        let mut drift_times = vec![0.0];
        let mut cumulative_growth = vec![0.0];
        let mut observation_multipliers = Vec::with_capacity(future_dates.len());
        let adjustment = quanto_yield(inst, curves, as_of, last_fixing, t, sigma)?;
        for (&date, &time) in future_dates.iter().zip(&observation_times) {
            let growth = asset_growth(inst, curves, as_of, date, adjustment)?.ln();
            let last = drift_times.len() - 1;
            if time.total_cmp(&drift_times[last]).is_eq() {
                observation_multipliers.push((growth - cumulative_growth[last]).exp());
            } else {
                drift_times.push(time);
                cumulative_growth.push(growth);
                observation_multipliers.push(1.0);
            }
        }
        let drift = finstack_quant_models::monte_carlo::process::gbm::DriftSchedule::new(
            drift_times,
            cumulative_growth,
        )?;
        // The dated schedule supplies the entire drift, including financing.
        let process = GbmProcess::new(GbmParams::new(0.0, 0.0, sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
                Some("base"),
            )?;
        let time_grid = config.build_time_grid(t, &observation_times)?;
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                last_fixing,
                observation_times.iter().copied().zip(future_dates),
            );

        // Create payoff with effective bounds and historical fixing info
        let payoff = RangeAccrualPayoff::new_with_history(
            observation_times,
            effective_lower,
            effective_upper,
            inst.terms.coupon_rate * inst.terms.accrual_year_fraction()?,
            inst.terms.notional,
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

        let sign = inst.position.sign();
        if sign < 0.0 {
            Money::from_model_value(
                result.estimate.mean.amount() * sign,
                inst.terms.notional.currency(),
            )
        } else {
            Ok(result.estimate.mean)
        }
    }

    pub(crate) fn paired_spot_greek(
        &self,
        inst: &RangeAccrual,
        curves: &MarketContext,
        as_of: Date,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> Result<Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>>
    {
        use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
        use finstack_quant_valuations_core::instruments::pricing::monte_carlo::{
            PairedMcSpotGreekParams, run_paired_mc_spot_greek,
        };

        if inst.terms.index_id.is_some() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Rate-linked RangeAccrual '{}' cannot use the equity GBM Monte Carlo pricer",
                inst.id
            )));
        }
        let final_date = inst.last_payment_date(curves, as_of)?.unwrap_or(as_of);
        if !PaymentDisposition::payable(inst.payment_status, final_date, as_of)? {
            return Ok(None);
        }
        let known = curves.get_information_date(as_of);
        inst.validate_historical_observations_at(known)?;
        let future_dates: Vec<Date> = inst
            .terms
            .observation_dates
            .iter()
            .copied()
            .filter(|&date| date > known)
            .collect();
        if future_dates.is_empty() {
            return Ok(None);
        }
        let observation_times = future_dates
            .iter()
            .map(|&date| {
                inst.terms
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())
            })
            .collect::<Result<Vec<_>>>()?;
        let initial_spot = asset_spot(inst, curves)?;
        let (effective_lower, effective_upper) = inst.terms.effective_bounds()?;
        let last_fixing = *future_dates.last().ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing last range fixing".into())
        })?;
        let t =
            inst.terms
                .day_count
                .year_fraction(as_of, last_fixing, DayCountContext::default())?;
        if observation_times
            .iter()
            .any(|time| !time.is_finite() || *time <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "a future range fixing requires a positive model time for GBM".into(),
            ));
        }
        let disc_curve = curves.get_discount(inst.terms.discount_curve_id.as_str())?;
        let discount_factor = disc_curve.df_between_dates(as_of, final_date)?;
        let sigma = resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            curves,
            inst.terms.vol_surface_id.as_str(),
            t,
            initial_spot,
            inst.instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            Some((as_of, last_fixing)),
        )?;
        let mut drift_times = vec![0.0];
        let mut cumulative_growth = vec![0.0];
        let mut observation_multipliers = Vec::with_capacity(future_dates.len());
        let adjustment = quanto_yield(inst, curves, as_of, last_fixing, t, sigma)?;
        for (&date, &time) in future_dates.iter().zip(&observation_times) {
            let growth = asset_growth(inst, curves, as_of, date, adjustment)?.ln();
            let last = drift_times.len() - 1;
            if time.total_cmp(&drift_times[last]).is_eq() {
                observation_multipliers.push((growth - cumulative_growth[last]).exp());
            } else {
                drift_times.push(time);
                cumulative_growth.push(growth);
                observation_multipliers.push(1.0);
            }
        }
        let drift = finstack_quant_models::monte_carlo::process::gbm::DriftSchedule::new(
            drift_times,
            cumulative_growth,
        )?;
        let process = GbmProcess::new(GbmParams::new(0.0, 0.0, sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
                Some("base"),
            )?;
        let time_grid = config.build_time_grid(t, &observation_times)?;
        let payoff = RangeAccrualPayoff::new_with_history(
            observation_times,
            effective_lower,
            effective_upper,
            inst.terms.coupon_rate * inst.terms.accrual_year_fraction()?,
            inst.terms.notional,
            inst.terms.past_observations_in_range.unwrap_or(0),
            inst.terms.total_past_observations.unwrap_or(0),
        )?
        .with_observation_multipliers(&observation_multipliers)?;
        run_paired_mc_spot_greek(PairedMcSpotGreekParams {
            config: &config,
            time_grid,
            process: &process,
            disc: &ExactGbm::new(),
            payoff: &payoff,
            initial_spot,
            bump_fraction,
            unit,
            currency: inst.terms.notional.currency(),
            discount_factor,
            position_sign: inst.position.sign(),
        })
        .map(Some)
    }
}

/// Compute the discounted value of a fully observed but unpaid range accrual.
fn compute_known_value(
    inst: &RangeAccrual,
    curves: &MarketContext,
    as_of: Date,
    payment_date: Date,
) -> Result<Money> {
    let coupon = inst.terms.fixed_coupon("RangeAccrual", &inst.id)?;
    let signed_coupon = if inst.position.sign() < 0.0 {
        coupon.checked_mul_f64(-1.0)?
    } else {
        coupon
    };
    if as_of == payment_date {
        return Ok(signed_coupon);
    }
    let discount_factor = curves
        .get_discount(inst.terms.discount_curve_id.as_str())?
        .df_between_dates(as_of, payment_date)?;
    signed_coupon.checked_mul_f64(discount_factor)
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

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let range_accrual = expect_inst::<RangeAccrual>(instrument, InstrumentType::RangeAccrual)?;
        let pv = self.price_internal(range_accrual, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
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

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let range_accrual = expect_inst::<RangeAccrual>(instrument, InstrumentType::RangeAccrual)?;
        let raw = compute_pv_raw(range_accrual, market, as_of)?;
        Ok((raw, range_accrual.terms.notional.currency()))
    }
}

/// Present value using Static Replication (Analytic).
///
/// Replicates the range accrual as a sum of digital options (binary call spreads).
/// Captures volatility skew/smile and term structure naturally from the surface.
///
/// This method:
/// - Uses the contractual range from `RangeAccrualTerms::effective_bounds`
/// - Projects in asset currency with quanto drift and discounts in payoff currency
/// - Includes historical fixings in the accrual calculation for mid-life valuations
pub(crate) fn compute_pv(
    inst: &RangeAccrual,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = compute_pv_raw(inst, market, as_of)?;
    Money::from_model_value(raw, inst.terms.notional.currency())
}

/// Raw full-precision present value using Static Replication (Analytic).
pub(crate) fn compute_pv_raw(
    inst: &RangeAccrual,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    use finstack_quant_models::{closed_form::black76_price, types::OptionType};

    inst.validate()?;
    if inst.terms.index_id.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Rate-linked RangeAccrual '{}' cannot use equity static replication",
            inst.id
        )));
    }

    let final_date = inst.last_payment_date(market, as_of)?.unwrap_or(as_of);
    if !PaymentDisposition::payable(inst.payment_status, final_date, as_of)? {
        return Ok(0.0);
    }
    let known = market.get_information_date(as_of);
    inst.validate_historical_observations_at(known)?;

    let future_dates: Vec<Date> = inst
        .terms
        .observation_dates
        .iter()
        .copied()
        .filter(|&date| date > known)
        .collect();
    if future_dates.is_empty() {
        return compute_known_value(inst, market, as_of, final_date).map(|m| m.amount());
    }

    let initial_spot = asset_spot(inst, market)?;

    let (effective_lower, effective_upper) = inst.terms.effective_bounds()?;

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
            inst.instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            Some((as_of, date)),
        )?;
        let adjustment = quanto_yield(inst, market, as_of, date, t_obs, sigma)?;
        let forward = initial_spot * asset_growth(inst, market, as_of, date, adjustment)?;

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

        // Exact positive-asset support (`VALUATIONS-FX-AND-EXOTICS-ASSET-RANGE-ACCRUAL` #4):
        // A strictly positive asset S_T > 0 has zero mass on (-inf, 0].
        // - If U <= 0: [L, U] ∩ (0, inf) = ∅, so P(L <= S_T <= U) = 0 exactly.
        // - If L <= 0 < U: [L, U] ∩ (0, inf) = (0, U], so P(L <= S_T <= U) = 1 - P(S_T > U),
        //   evaluated via the checked outer upper call spread on [U, K_3 = U(1 + b)]
        //   with C(0) = F and lower slope magnitude s_0 = 1.
        if effective_upper <= 0.0 {
            continue;
        }

        // Outer call-spread static replication (`VALUATIONS-FX-AND-EXOTICS-ASSET-RANGE-ACCRUAL` #4):
        //
        // For positive bounds L < U and explicit relative bandwidth 0 < b < 1,
        // define K_0 = L(1 - b), K_1 = L, K_2 = U, K_3 = U(1 + b).
        // Evaluate undiscounted Black-76 calls on the same fixing forward F,
        // verify call bounds, monotonicity (0 <= s_i <= 1), and convexity
        // (s_0 >= s_1 >= s_2) without clamping, and take:
        //
        //   P_collar([L, U]) = (C(K_0) - C(L)) / (L - K_0) - (C(U) - C(K_3)) / (K_3 - U).
        let bandwidth = inst.static_replication_bandwidth.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' static replication requires explicit static_replication_bandwidth in (0, 1)",
                inst.id
            ))
        })?;
        // Undiscounted Black-76 call price: F·N(d1) - K·N(d2)
        let black_call = |k: f64| -> Result<f64> {
            let vol = resolve_sigma_at(
                &inst.instrument_pricing_overrides.market_quotes,
                market,
                inst.terms.vol_surface_id.as_str(),
                t_obs,
                k,
                inst.instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
                Some((as_of, date)),
            )?;
            black76_price(forward, k, vol, t_obs, OptionType::Call)
        };

        let bound_tol = 1e-12 * forward.max(1.0);
        let slope_tol = 1e-12;
        let check_call_bounds = |strike: f64, call: f64| -> Result<()> {
            let intrinsic = (forward - strike).max(0.0);
            if !call.is_finite() || call < intrinsic - bound_tol || call > forward + bound_tol {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RangeAccrual '{}' sampled call price {call} at strike {strike} violates no-arbitrage bounds [{intrinsic}, {forward}] on {date}",
                    inst.id
                )));
            }
            Ok(())
        };

        let k2 = effective_upper;
        let k3 = effective_upper * (1.0 + bandwidth);
        let w2 = k3 - k2;

        let (s0, s1, s2) = if effective_lower <= 0.0 {
            if !(k2.is_finite() && k3.is_finite() && k2 > 0.0 && k2 < k3 && w2 > 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RangeAccrual '{}' outer upper call-spread strikes [{k2}, {k3}] are not representable and strictly increasing",
                    inst.id
                )));
            }
            let s0_preview = 1.0_f64;
            let upper_negligible = if let Some(vol) = quotes.implied_volatility
                && vol > 0.0
            {
                let (_, d2) =
                    finstack_quant_models::closed_form::d1_d2_black76(forward, k2, vol, t_obs)?;
                let half_gap_log =
                    (s0_preview - s0_preview.next_down()).ln() - std::f64::consts::LN_2;
                d2 < 0.0 && -0.5 * d2 * d2 < half_gap_log
            } else {
                false
            };
            let (c2, c3) = if upper_negligible {
                (0.0, 0.0)
            } else {
                (black_call(k2)?, black_call(k3)?)
            };
            check_call_bounds(k2, c2)?;
            check_call_bounds(k3, c3)?;
            (1.0, (forward - c2) / k2, (c2 - c3) / w2)
        } else {
            let k0 = effective_lower * (1.0 - bandwidth);
            let k1 = effective_lower;
            let w0 = k1 - k0;
            let w1 = k2 - k1;
            if !(k0.is_finite()
                && k3.is_finite()
                && k0 > 0.0
                && k0 < k1
                && k1 < k2
                && k2 < k3
                && w0 > 0.0
                && w1 > 0.0
                && w2 > 0.0)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RangeAccrual '{}' outer call-spread strikes [{k0}, {k1}, {k2}, {k3}] are not representable and strictly increasing",
                    inst.id
                )));
            }
            let c0 = black_call(k0)?;
            let c1 = black_call(k1)?;
            let s0_preview = (c0 - c1) / w0;
            // With a single positive flat-vol override, if even the upper Chernoff
            // bound on P(S > K_2) = Phi(d2(K_2)) cannot affect the binary64 value
            // of s0, treat the negligible deep-OTM upper calls (c2, c3) as exact 0.0
            // rather than triggering subnormal underflow in `black76_price`.
            let upper_negligible = if let Some(vol) = quotes.implied_volatility
                && vol > 0.0
                && s0_preview > 0.0
            {
                let (_, d2) =
                    finstack_quant_models::closed_form::d1_d2_black76(forward, k2, vol, t_obs)?;
                let half_gap_log =
                    (s0_preview - s0_preview.next_down()).ln() - std::f64::consts::LN_2;
                d2 < 0.0 && -0.5 * d2 * d2 < half_gap_log
            } else {
                false
            };
            let (c2, c3) = if upper_negligible {
                (0.0, 0.0)
            } else {
                (black_call(k2)?, black_call(k3)?)
            };
            for (strike, call) in [(k0, c0), (k1, c1), (k2, c2), (k3, c3)] {
                check_call_bounds(strike, call)?;
            }
            ((c0 - c1) / w0, (c1 - c2) / w1, (c2 - c3) / w2)
        };

        if !(s0.is_finite() && s1.is_finite() && s2.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' non-finite outer call-spread slopes on {date}",
                inst.id
            )));
        }
        if s0 < -slope_tol
            || s1 < -slope_tol
            || s2 < -slope_tol
            || s0 > 1.0 + slope_tol
            || s1 > 1.0 + slope_tol
            || s2 > 1.0 + slope_tol
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' sampled call-spread slopes ({s0:.8}, {s1:.8}, {s2:.8}) violate monotonicity/unit-slope bounds on {date}",
                inst.id
            )));
        }
        if s0 + slope_tol < s1 || s1 + slope_tol < s2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' sampled call-spread slopes ({s0:.8}, {s1:.8}, {s2:.8}) violate convexity (smile arbitrage) on {date}",
                inst.id
            )));
        }

        let p_in_range = (s0 - s2).max(0.0);
        if p_in_range > 1.0 + slope_tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrual '{}' outer call-spread weight {p_in_range} exceeds 1 on {date}",
                inst.id
            )));
        }
        total_expected_in_range += p_in_range;
    }

    // Include historical fixings in the total
    // Total observations = past observations + future observations
    let past_in_range = inst.terms.past_observations_in_range.unwrap_or(0) as f64;
    let total_past_obs = inst.terms.total_past_observations.unwrap_or(0);

    // Total observations across full life of instrument
    let total_obs_count = total_past_obs + future_obs_count;
    if total_obs_count == 0 {
        return Ok(0.0);
    }

    // Expected total days in range = known past + expected future
    let expected_total_in_range = past_in_range + total_expected_in_range;

    // Accrual fraction = expected days in range / total days
    let expected_fraction = expected_total_in_range / (total_obs_count as f64);

    // Future value and present value
    let fv = inst.terms.notional.amount()
        * inst.terms.coupon_rate
        * inst.terms.accrual_year_fraction()?
        * expected_fraction
        * inst.position.sign();
    Ok(fv * discount_factor)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
