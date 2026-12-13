//! Barrier option pricers (Monte Carlo and analytical).

// Common imports for all pricers
use crate::exotics::barrier_option::types::BarrierOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::barrier::{BarrierBridge, BarrierOptionParams};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

// MC-specific imports
use finstack_quant_models::monte_carlo::payoff::barrier::BarrierOptionPayoff;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};

// Both engines resolve the same dated discount factor and active volatility quote.
pub(crate) fn collect_barrier_inputs(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<crate::exotics::bs_gbm::BlackScholesInputsDf> {
    crate::exotics::bs_gbm::collect_bs_inputs(
        curves,
        as_of,
        crate::exotics::bs_gbm::BsMarketInputSpec {
            context_label: "BarrierOption",
            day_count: inst.day_count,
            expiry: inst.expiry,
            discount_curve_id: &inst.discount_curve_id,
            spot_id: &inst.spot_id,
            vol_surface_id: &inst.vol_surface_id,
            div_yield_id: inst.div_yield_id.as_ref(),
            currency: inst.currency,
            market_quotes: &inst.instrument_pricing_overrides.market_quotes,
            vol_strike: Some(inst.strike),
        },
    )
}

/// Positive underlying spot from `spot_id`, in the option currency when quoted as a price.
pub(crate) fn resolve_spot(
    inst: &BarrierOption,
    curves: &MarketContext,
) -> finstack_quant_core::Result<f64> {
    crate::exotics::bs_gbm::resolve_positive_spot(
        curves,
        &inst.spot_id,
        inst.currency,
        "BarrierOption",
    )
}

/// Remaining known knock-out rebate, independent of spot, volatility and notional.
pub(crate) fn known_knock_out_value(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Option<Money>> {
    if inst.observed_barrier_breached != Some(true) || !inst.barrier_type.is_knock_out() {
        return Ok(None);
    }
    let mut value = match inst.rebate.zip(inst.rebate_timing) {
        Some((money, finstack_quant_core::types::PayoutTiming::AtExpiry)) => money.amount(),
        Some((_, finstack_quant_core::types::PayoutTiming::AtHit)) | None => 0.0,
    };
    if value != 0.0 && as_of < inst.expiry {
        value *= curves
            .get_discount(inst.discount_curve_id.as_str())?
            .df_between_dates(as_of, inst.expiry)?;
    }
    Money::from_model_value(value, inst.currency).map(Some)
}

/// Whether the instrument's rebate should be paid at the hit time.
///
/// When true, the MC payoff is configured via
/// [`BarrierOptionPayoff::with_rebate_at_hit`] so the rebate compounds
/// forward from the hit time τ at the flat rate and the engine's maturity
/// discount factor nets to `DF(τ)` — exact at-hit discounting, matching the
/// analytical [`finstack_quant_models::closed_form::barrier_rebate`] with
/// [`PayoutTiming::AtHit`](finstack_quant_core::types::PayoutTiming::AtHit).
pub(crate) fn wants_at_hit_rebate(inst: &BarrierOption) -> bool {
    use finstack_quant_core::types::PayoutTiming;
    inst.rebate.is_some() && inst.rebate_timing == Some(PayoutTiming::AtHit)
}

/// Value fixed by the contract state alone, shared by every barrier engine.
///
/// Validates the observed monitoring state, then returns the realized payoff
/// of an expired option or the known rebate of an option already knocked out;
/// `None` means the option is live and the engine must price it.
pub(crate) fn settled_barrier_value(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Option<Money>> {
    inst.validate_monitoring_state(as_of)?;
    if as_of >= inst.expiry {
        return price_expired_barrier(inst, curves, as_of).map(Some);
    }
    known_knock_out_value(inst, curves, as_of)
}

/// Black-Scholes vanilla value of a live option whose barrier was already
/// breached (a knocked-in option, since knocked-out ones are settled by
/// [`settled_barrier_value`]); `None` when no breach was observed.
pub(crate) fn knocked_in_vanilla_value(
    inst: &BarrierOption,
    inputs: &crate::exotics::bs_gbm::BlackScholesInputsDf,
) -> finstack_quant_core::Result<Option<Money>> {
    if inst.observed_barrier_breached != Some(true) {
        return Ok(None);
    }
    let unit = finstack_quant_models::closed_form::bs_price(
        &finstack_quant_models::types::OptionMarketParams {
            spot: inputs.spot,
            strike: inst.strike,
            rate: inputs.r_eff()?,
            dividend_yield: inputs.q,
            volatility: inputs.sigma,
            time_to_expiry: inputs.t,
            option_type: inst.option_type,
        },
    )?;
    Money::from_model_value(unit * inst.quantity, inst.currency).map(Some)
}

/// Preserve the total cash rebate and use the specified bridge variance law.
/// For at-hit payments, compound from the sampled passage to expiry using
/// the same continuous rate as the engine's settlement discount.
pub(crate) fn barrier_payoff(
    inst: &BarrierOption,
    as_of: Date,
    bridge: BarrierBridge,
    time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    monitoring: finstack_quant_models::monte_carlo::payoff::barrier::BarrierMonitoring,
    r: f64,
) -> BarrierOptionPayoff {
    let dates = inst
        .monitoring
        .capture_dates(time_grid, as_of, inst.expiry, None, &monitoring);
    let payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: inst.strike,
        barrier: inst.barrier,
        barrier_type: inst.barrier_type,
        option_type: inst.option_type,
        rebate: inst.rebate,
        notional: inst.quantity,
        maturity_step: time_grid.num_steps(),
        bridge,
        time_grid,
        monitoring,
    })
    .with_observation_dates(dates);
    if wants_at_hit_rebate(inst) {
        payoff.with_rebate_at_hit(r)
    } else {
        payoff
    }
}

/// Barrier option Monte Carlo pricer.
pub struct BarrierOptionMcPricer {
    config: PathDependentPricerConfig,
}

impl BarrierOptionMcPricer {
    /// Create a new barrier option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default(),
        }
    }

    /// Price a barrier option using Monte Carlo.
    ///
    /// # Day Count Convention Handling
    ///
    /// Uses separate day count bases for different purposes:
    /// - **Discounting**: Uses the discount curve's own day count for DF and zero rate calculations
    /// - **Volatility lookup**: Uses the instrument's day count (assumed to match vol surface calibration)
    /// - **Monte Carlo time grid**: Uses the vol surface time basis for proper barrier monitoring
    pub(crate) fn price_internal(
        &self,
        inst: &BarrierOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if let Some(value) = settled_barrier_value(inst, curves, as_of)? {
            return Ok(value);
        }
        let inputs = collect_barrier_inputs(inst, curves, as_of)?;
        if let Some(value) = knocked_in_vanilla_value(inst, &inputs)? {
            return Ok(value);
        }
        let (spot, q, sigma, t_vol, discount_factor) =
            (inputs.spot, inputs.q, inputs.sigma, inputs.t, inputs.df);
        let r = inputs.r_eff()?;

        let gbm_params = GbmParams::new(r, q, sigma)?;
        let process = GbmProcess::new(gbm_params)
            .with_drift_schedule(std::sync::Arc::new(barrier_drift(inst, curves, as_of, q)?));

        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;
        let (time_grid, monitoring) =
            inst.monitoring
                .time_grid(as_of, inst.day_count, None, t_vol, &config)?;
        // Payoff on the vol surface time basis used for the barrier adjustment.
        let payoff = barrier_payoff(
            inst,
            as_of,
            BarrierBridge::Gbm { sigma },
            &time_grid,
            monitoring,
            r,
        );

        // Price using path-dependent pricer (using vol surface time basis for simulation)
        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
        let result = pricer.price(
            &process,
            spot,
            time_grid,
            &payoff,
            inst.currency,
            discount_factor,
        )?;

        Ok(result.estimate.mean)
    }
}

impl Default for BarrierOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for BarrierOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::BarrierOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "barrier_option.mc.price_dyn",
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
        let barrier = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;

        let pv = self.price_internal(barrier, market, as_of)?;

        Ok(ValuationResult::stamped(barrier.id(), as_of, pv))
    }
}

/// Price an expired barrier option using explicit observed barrier state.
///
/// Terminal spot alone is insufficient to determine whether a barrier was
/// breached intralife and then later reversed, so expired contracts require
/// the caller to provide `observed_barrier_breached`.
/// The intrinsic value is `max(S - K, 0)` for calls and `max(K - S, 0)` for puts,
/// scaled by notional.
pub(crate) fn price_expired_barrier(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    if let Some(value) = known_knock_out_value(inst, curves, as_of)? {
        return Ok(value);
    }
    let spot = if let Some(fixing) = inst.expiry_fixing {
        fixing
    } else if as_of == inst.expiry {
        resolve_spot(inst, curves)?
    } else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "BarrierOption '{}' requires expiry_fixing when valued after expiry {}",
            inst.id, inst.expiry
        )));
    };

    let quantity = inst.quantity;

    let barrier_breached = inst.observed_barrier_breached.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Expired barrier option requires `observed_barrier_breached` to determine realized payoff"
                .to_string(),
        )
    })?;

    let intrinsic = match inst.option_type {
        finstack_quant_models::types::OptionType::Call => (spot - inst.strike).max(0.0) * quantity,
        finstack_quant_models::types::OptionType::Put => (inst.strike - spot).max(0.0) * quantity,
    };
    let rebate = inst
        .rebate
        .zip(inst.rebate_timing)
        .map(|(money, timing)| (money.amount(), timing));

    let pv = finstack_quant_models::closed_form::expired_barrier_payoff(
        inst.barrier_type,
        barrier_breached,
        intrinsic,
        rebate,
    );

    Money::from_model_value(pv, inst.currency)
}

use finstack_quant_models::closed_form::{BarrierParams, barrier_price, barrier_rebate};
/// Cached continuous analytical barrier inputs and unit PV seeded for batched FD Greeks.
#[derive(Debug, Clone, Copy)]
pub(in crate::exotics::barrier_option) struct BarrierContinuousSeed {
    spot: f64,
    q: f64,
    sigma: f64,
    min_vol: Option<f64>,
    t: f64,
    df: f64,
    pv_base: f64,
}

impl finstack_quant_valuations_core::metrics::MetricSeed for BarrierContinuousSeed {
    fn seed(&self, context: &mut finstack_quant_valuations_core::metrics::MetricContext) {
        context.set_ext(*self);
    }
}

/// Reiner-Rubinstein pricer for continuous contractual monitoring.
/// Discrete observation dates require the Monte Carlo or PDE engine.
pub(crate) struct BarrierOptionAnalyticalPricer;

impl Pricer for BarrierOptionAnalyticalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::BarrierOption, ModelKey::BarrierBSContinuous)
    }

    #[tracing::instrument(
        name = "barrier_option.analytical.price_dyn",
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
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[finstack_quant_valuations_core::metrics::MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let barrier_opt = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;
        let wrap = |error| {
            PricingError::from_core(error, PricingErrorContext::from_instrument(barrier_opt))
        };

        barrier_opt.validate_monitoring_state(as_of).map_err(wrap)?;
        if matches!(
            barrier_opt.monitoring,
            finstack_quant_valuations_core::instruments::Monitoring::Discrete { .. }
        ) {
            return Err(PricingError::model_failure_with_context(
                "Analytical barrier pricing requires continuous monitoring; use MC or PDE for discrete observation dates".to_string(),
                PricingErrorContext::from_instrument(barrier_opt),
            ));
        }

        if let Some(value) = settled_barrier_value(barrier_opt, market, as_of).map_err(wrap)? {
            return Ok(ValuationResult::stamped(barrier_opt.id(), as_of, value));
        }
        let bs_inputs = collect_barrier_inputs(barrier_opt, market, as_of).map_err(wrap)?;
        if let Some(value) = knocked_in_vanilla_value(barrier_opt, &bs_inputs).map_err(wrap)? {
            return Ok(ValuationResult::stamped(barrier_opt.id(), as_of, value));
        }
        let (spot, q, sigma, t, df) = (
            bs_inputs.spot,
            bs_inputs.q,
            bs_inputs.sigma,
            bs_inputs.t,
            bs_inputs.df,
        );

        let analytical_barrier_type = barrier_opt.barrier_type;

        let effective_barrier = barrier_opt.barrier;

        let params =
            BarrierParams::with_df(spot, barrier_opt.strike, effective_barrier, t, df, q, sigma)?;
        let price = barrier_price(&params, analytical_barrier_type, barrier_opt.option_type);

        let rebate_val =
            if let Some((rebate, timing)) = barrier_opt.rebate.zip(barrier_opt.rebate_timing) {
                barrier_rebate(&params, rebate.amount(), analytical_barrier_type, timing)
            } else {
                0.0
            };
        // The closed-form leaves return NaN sentinels for out-of-domain input;
        // convert that to an error before `Money::new` panics on non-finite.
        let pv_raw = finstack_quant_models::closed_form::checked_closed_form_value(
            price * barrier_opt.quantity + rebate_val,
            "barrier closed-form price",
        )?;

        let pv = Money::from_model_value(pv_raw, barrier_opt.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    barrier_opt,
                ),
            )
        })?;
        let mut result = ValuationResult::stamped(barrier_opt.id(), as_of, pv);
        if !metrics.is_empty() && as_of < barrier_opt.expiry {
            let min_vol = if let Some(sig) = barrier_opt
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
            {
                Some(sig)
            } else if let Ok(surface) = market.get_surface(barrier_opt.vol_surface_id.as_str()) {
                use finstack_quant_core::market_data::surfaces::VolInterpolationMode;
                if (surface.is_flat() || surface.interpolation_mode() == VolInterpolationMode::Vol)
                    && !surface.expiries().is_empty()
                    && !surface.secondary_values().is_empty()
                    && surface.vols().len()
                        == surface
                            .expiries()
                            .len()
                            .saturating_mul(surface.secondary_values().len())
                {
                    let mut mv = f64::INFINITY;
                    let mut valid = true;
                    for &v in surface.vols() {
                        if !v.is_finite() || v < 0.0 {
                            valid = false;
                            break;
                        }
                        if v < mv {
                            mv = v;
                        }
                    }
                    valid.then_some(mv)
                } else {
                    None
                }
            } else {
                None
            };
            result = result.with_metric_seed(std::sync::Arc::new(BarrierContinuousSeed {
                spot,
                q,
                sigma,
                min_vol,
                t,
                df,
                pv_base: pv_raw,
            }));
        }
        Ok(result)
    }
}

/// Batched finite-difference Greeks `[Delta, Gamma, Vega, Vanna, Volga]` for
/// live continuous-monitoring analytical barrier options without cloning
/// `MarketContext` or `VolSurface` per bump.
pub(in crate::exotics::barrier_option) fn compute_continuous_fd_greeks(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
    bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    seed: Option<&BarrierContinuousSeed>,
) -> finstack_quant_core::Result<Option<[f64; 5]>> {
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::surfaces::VolInterpolationMode;
    use finstack_quant_models::closed_form::checked_closed_form_value;
    use finstack_quant_valuations_core::instruments::Monitoring;
    use finstack_quant_valuations_core::instruments::pricing::market_inputs::{
        resolve_optional_dividend_yield, scalar_price_amount,
    };
    use finstack_quant_valuations_core::instruments::pricing::volatility::{
        resolve_sigma_at, validate_sigma,
    };
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::MIN_ABSOLUTE_BUMP;

    const VOL_POINTS_PER_ABSOLUTE_VOL: f64 = 100.0;

    if !matches!(inst.monitoring, Monitoring::Continuous)
        || inst.observed_barrier_breached == Some(true)
        || as_of >= inst.expiry
        || inst
            .scenario_pricing_overrides
            .scenario_price_shock_decimal
            .is_some()
    {
        return Ok(None);
    }

    inst.validate_monitoring_state(as_of)?;
    let (t, df, spot, q) = match seed {
        Some(s) => (s.t, s.df, s.spot, s.q),
        None => {
            let t = inst
                .day_count
                .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
            let df = curves
                .get_discount(inst.discount_curve_id.as_str())?
                .df_between_dates(as_of, inst.expiry)?;
            if !df.is_finite() || df <= 0.0 {
                return Ok(None);
            }
            let spot_scalar = curves.get_price(&inst.spot_id)?;
            let spot = scalar_price_amount(spot_scalar, inst.currency)?;
            finstack_quant_core::validation::validate_f64_positive(
                spot,
                "spot price for barrier fd greeks",
            )?;
            let q = resolve_optional_dividend_yield(curves, inst.div_yield_id.as_ref())?;
            (t, df, spot, q)
        }
    };
    if !df.is_finite() || df <= 0.0 {
        return Ok(None);
    }

    let (sigma, min_vol) = if let Some(s) = seed
        && let Some(mv) = s.min_vol
    {
        (s.sigma, mv)
    } else if let Some(sig) = inst
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        let sig = validate_sigma(sig)?;
        (sig, sig)
    } else {
        let surface = curves.get_surface(inst.vol_surface_id.as_str())?;
        if !surface.is_flat() && surface.interpolation_mode() != VolInterpolationMode::Vol {
            return Ok(None);
        }
        let expiries = surface.expiries();
        let strikes = surface.secondary_values();
        if expiries.is_empty() || strikes.is_empty() {
            return Ok(None);
        }
        let vols = surface.vols();
        if vols.len() != expiries.len().saturating_mul(strikes.len()) {
            return Ok(None);
        }
        let mut mv = f64::INFINITY;
        for &v in vols {
            if !v.is_finite() || v < 0.0 {
                return Ok(None);
            }
            if v < mv {
                mv = v;
            }
        }
        let sig = match seed {
            Some(s) => s.sigma,
            None => resolve_sigma_at(
                &inst.instrument_pricing_overrides.market_quotes,
                curves,
                inst.vol_surface_id.as_str(),
                t,
                inst.strike,
            )?,
        };
        (sig, mv)
    };

    if !min_vol.is_finite() || min_vol <= bumps.vol_bump_decimal {
        return Ok(None);
    }

    let k_abs = bumps.vol_bump_decimal;
    let sigma_up = validate_sigma(sigma + k_abs)?;
    let sigma_dn = validate_sigma(sigma - k_abs)?;

    let signed_relative = bumps.spot_bump_decimal.signum()
        * (spot * bumps.spot_bump_decimal)
            .abs()
            .max(MIN_ABSOLUTE_BUMP)
        / spot;
    let h_abs = (spot * signed_relative).abs();
    let spot_up = spot * (1.0 + signed_relative);
    let spot_dn = spot * (1.0 - signed_relative);
    if !spot_up.is_finite() || spot_up <= 0.0 || !spot_dn.is_finite() || spot_dn <= 0.0 {
        return Ok(None);
    }

    let eval = |s: f64, sig: f64| -> finstack_quant_core::Result<f64> {
        let params = BarrierParams::with_df(s, inst.strike, inst.barrier, t, df, q, sig)?;
        let price = barrier_price(&params, inst.barrier_type, inst.option_type);
        let rebate_val = if let Some((rebate, timing)) = inst.rebate.zip(inst.rebate_timing) {
            barrier_rebate(&params, rebate.amount(), inst.barrier_type, timing)
        } else {
            0.0
        };
        checked_closed_form_value(
            price * inst.quantity + rebate_val,
            "barrier closed-form price",
        )
    };

    let pv_base = match seed {
        Some(s) => s.pv_base,
        None => eval(spot, sigma)?,
    };
    let pv_s_up = eval(spot_up, sigma)?;
    let pv_s_dn = eval(spot_dn, sigma)?;
    let pv_v_up = eval(spot, sigma_up)?;
    let pv_v_dn = eval(spot, sigma_dn)?;
    let pv_pp = eval(spot_up, sigma_up)?;
    let pv_pm = eval(spot_up, sigma_dn)?;
    let pv_mp = eval(spot_dn, sigma_up)?;
    let pv_mm = eval(spot_dn, sigma_dn)?;

    let delta = (pv_s_up - pv_s_dn) / (2.0 * h_abs);
    let gamma = (pv_s_up - 2.0 * pv_base + pv_s_dn) / (h_abs * h_abs);
    let vol_width = k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
    let vega = (pv_v_up - pv_v_dn) / (2.0 * vol_width);
    let vanna = (pv_pp - pv_pm - pv_mp + pv_mm) / (4.0 * h_abs * vol_width);
    let volga = (pv_v_up - 2.0 * pv_base + pv_v_dn) / (vol_width * vol_width);

    if !(delta.is_finite()
        && gamma.is_finite()
        && vega.is_finite()
        && vanna.is_finite()
        && volga.is_finite())
    {
        return Ok(None);
    }
    Ok(Some([delta, gamma, vega, vanna, volga]))
}

/// Dated discount-curve carry, interpolated between calendar-day observations.
pub(crate) fn barrier_drift(
    inst: &BarrierOption,
    market: &MarketContext,
    as_of: Date,
    q: f64,
) -> finstack_quant_core::Result<finstack_quant_models::monte_carlo::process::gbm::DriftSchedule> {
    let discount = market.get_discount(inst.discount_curve_id.as_str())?;
    let mut times = vec![0.0];
    let mut carry = vec![0.0];
    let mut date = as_of;
    while date < inst.expiry {
        date = date.next_day().ok_or_else(|| {
            finstack_quant_core::Error::Validation("Barrier carry date overflow".into())
        })?;
        let t = inst.day_count.year_fraction(
            as_of,
            date,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        let m = -discount.df_between_dates(as_of, date)?.ln() - q * t;
        let last = times.len() - 1;
        if t > times[last] {
            times.push(t);
            carry.push(m);
        } else if t > 0.0 {
            carry[last] = m;
        }
    }
    finstack_quant_models::monte_carlo::process::gbm::DriftSchedule::new(times, carry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exotics::barrier_option::types::BarrierOption;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, DayCountContext};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_core::types::{BarrierType, PayoutTiming};
    use finstack_quant_models::closed_form::{BarrierParams, barrier_price, barrier_rebate};
    use finstack_quant_models::types::OptionType;
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
        let discount = DiscountCurve::builder("USD_DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, (-rate * 5.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let surface = VolSurface::builder("SPX_VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol, vol])
            .build()
            .expect("vol surface");

        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX_DIV",
                MarketScalar::unitless(div_yield).expect("valid scalar"),
            )
    }

    fn down_and_out_call(expiry: Date, strike: f64, barrier: f64) -> BarrierOption {
        BarrierOption {
            id: InstrumentId::new("BARRIER-BENCH"),
            underlying_ticker: "SPX".to_string(),
            strike,
            barrier,
            rebate: None,
            rebate_timing: None,
            option_type: OptionType::Call,
            barrier_type: BarrierType::DownAndOut,
            expiry,
            observed_barrier_breached: None,
            expiry_fixing: None,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
            discount_curve_id: "USD_DISC".into(),
            spot_id: "SPX".into(),
            vol_surface_id: "SPX_VOL".into(),
            div_yield_id: Some("SPX_DIV".into()),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        }
    }

    #[test]
    fn capture_barrier_labels_only_the_mapped_civil_dates_under_gbm_and_heston() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let observation = date(2025, 6, 5);
        let mut inst = down_and_out_call(expiry, 100.0, 70.0);
        inst.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![observation, expiry],
        };
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(8);
        let mut market = market(as_of, 100.0, 0.2, 0.03, 0.0);
        for (id, value) in [
            ("HESTON_KAPPA", 1.0),
            ("HESTON_THETA", 0.04),
            ("HESTON_SIGMA_V", 0.2),
            ("HESTON_RHO", -0.5),
            ("HESTON_V0", 0.04),
        ] {
            market = market.insert_price(id, MarketScalar::unitless(value).unwrap());
        }
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(2, 11)),
            tree: None,
        };
        let gbm = BarrierOptionMcPricer::new();
        let heston = super::super::heston_mc_pricer::BarrierOptionHestonMcPricer::new();
        for pricer in [&gbm as &dyn Pricer, &heston] {
            let price = || pricer.price_dyn(&inst, &market, as_of);
            let reference = price().unwrap();
            let (observed, captured) = with_capture(Some(&request), price).unwrap();
            assert_eq!(observed.value, reference.value);
            let data = captured.unwrap().paths.unwrap();
            assert_eq!(data.factors[0].unit, "spot_quote");
            if data.model == "Heston" {
                assert_eq!(data.factors[1].unit, "annual_variance");
            }
            for path in &data.paths {
                assert!(path.dates.iter().any(Option::is_none));
                assert_eq!(
                    path.dates.iter().flatten().copied().collect::<Vec<_>>(),
                    [as_of, observation, expiry]
                );
            }
        }
    }

    #[test]
    fn discrete_barrier_uses_intermediate_discount_curve_carry() {
        let as_of = date(2025, 1, 1);
        let expiry = date(2026, 1, 1);
        let observation = as_of + time::Duration::days(182);
        let curve = DiscountCurve::builder("USD_DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (182.0 / 365.0, 0.99), (1.0, 0.8)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("nonflat curve");
        let mut market = market(as_of, 100.0, 0.0, 0.0, 0.0)
            .insert(curve)
            .expect("insert market curve");
        let mut inst = down_and_out_call(expiry, 100.0, 110.0);
        inst.barrier_type = BarrierType::UpAndOut;
        inst.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![observation],
        };
        inst.instrument_pricing_overrides.model_config.mc_paths = Some(128);
        let pv = BarrierOptionMcPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect("GBM");
        // S(mid) = 100/.99 < 110; terminal S=125, discounted payoff=20.
        assert!((pv.amount() - 20.0).abs() < 1e-9, "{}", pv.amount());
        for (id, value) in [
            ("HESTON_KAPPA", 1.0),
            ("HESTON_THETA", 1e-24),
            ("HESTON_SIGMA_V", 1e-24),
            ("HESTON_RHO", 0.0),
            ("HESTON_V0", 1e-24),
        ] {
            market = market.insert_price(id, MarketScalar::unitless(value).expect("valid scalar"));
        }
        let pv = super::super::heston_mc_pricer::BarrierOptionHestonMcPricer::new()
            .price_dyn(&inst, &market, as_of)
            .expect("Heston");
        assert!(
            (pv.value.amount() - 20.0).abs() < 1e-9,
            "{}",
            pv.value.amount()
        );
    }

    #[test]
    fn analytical_pricer_matches_reiner_rubinstein_down_and_out_call() {
        let as_of = date(2024, 1, 1);
        let expiry = date(2024, 7, 1);
        let spot = 100.0;
        let strike = 100.0;
        let barrier = 80.0;
        let vol = 0.20;
        let rate = 0.05;
        let div_yield = 0.0;

        let option = down_and_out_call(expiry, strike, barrier);
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("barrier pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let expected = barrier_price(
            &BarrierParams::new(spot, strike, barrier, t, rate, div_yield, vol),
            BarrierType::DownAndOut,
            OptionType::Call,
        );

        assert!((pv - expected).abs() < 1e-12);
    }

    #[test]
    fn analytical_pricer_adds_reiner_rubinstein_rebate_value() {
        let as_of = date(2024, 1, 1);
        let expiry = date(2025, 1, 1);
        let spot = 100.0;
        let strike = 100.0;
        let barrier = 120.0;
        let vol = 0.18;
        let rate = 0.04;
        let div_yield = 0.01;
        let rebate = 2.5;

        let market = market(as_of, spot, vol, rate, div_yield);
        let base = BarrierOption {
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            barrier,
            ..down_and_out_call(expiry, strike, barrier)
        };
        let with_rebate = BarrierOption {
            rebate: Some(Money::new(rebate, Currency::USD).expect("valid money fixture")),
            rebate_timing: Some(finstack_quant_core::types::PayoutTiming::AtHit),
            ..base.clone()
        };
        let with_rebate_at_expiry = BarrierOption {
            rebate_timing: Some(finstack_quant_core::types::PayoutTiming::AtExpiry),
            ..with_rebate.clone()
        };

        let base_pv = base.value(&market, as_of).expect("base pv").amount();
        let rebate_pv = with_rebate
            .value(&market, as_of)
            .expect("rebate pv")
            .amount();
        let rebate_pv_at_expiry = with_rebate_at_expiry
            .value(&market, as_of)
            .expect("rebate pv at expiry")
            .amount();

        let t = with_rebate
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let p = BarrierParams::new(spot, barrier, barrier, t, rate, div_yield, vol);

        // Explicit at-hit timing values the discounted first-passage rebate.
        let expected_at_hit = finstack_quant_models::closed_form::barrier_rebate(
            &p,
            rebate,
            BarrierType::UpAndOut,
            finstack_quant_core::types::PayoutTiming::AtHit,
        );
        assert!(((rebate_pv - base_pv) - expected_at_hit).abs() < 1e-12);

        // Explicit AtExpiry values the rebate paid at expiry.
        let expected_at_expiry =
            barrier_rebate(&p, rebate, BarrierType::UpAndOut, PayoutTiming::AtExpiry);
        assert!(((rebate_pv_at_expiry - base_pv) - expected_at_expiry).abs() < 1e-12);

        // At-hit must dominate at-expiry under positive rates.
        assert!(rebate_pv >= rebate_pv_at_expiry);
    }

    #[test]
    fn expired_barrier_paths_cover_knock_in_and_knock_out_matrix() {
        let curves = MarketContext::new()
            .insert_price("SPX", MarketScalar::unitless(120.0).expect("valid scalar"));
        let base = down_and_out_call(date(2024, 7, 1), 100.0, 80.0);

        let knocked_out = BarrierOption {
            rebate: Some(Money::from((3_i64, Currency::USD))),
            rebate_timing: Some(PayoutTiming::AtExpiry),
            observed_barrier_breached: Some(true),
            ..base.clone()
        };
        let alive_knock_out = BarrierOption {
            observed_barrier_breached: Some(false),
            ..base.clone()
        };
        let knocked_in = BarrierOption {
            barrier_type: BarrierType::UpAndIn,
            observed_barrier_breached: Some(true),
            ..base.clone()
        };
        let no_hit_knock_in = BarrierOption {
            barrier_type: BarrierType::UpAndIn,
            rebate: Some(Money::new(2.5, Currency::USD).expect("valid money fixture")),
            rebate_timing: Some(PayoutTiming::AtExpiry),
            observed_barrier_breached: Some(false),
            ..base
        };

        assert_eq!(
            price_expired_barrier(&knocked_out, &curves, date(2024, 7, 1))
                .expect("ko")
                .amount(),
            3.0
        );
        assert_eq!(
            price_expired_barrier(&alive_knock_out, &curves, date(2024, 7, 1))
                .expect("alive ko")
                .amount(),
            20.0
        );
        assert_eq!(
            price_expired_barrier(&knocked_in, &curves, date(2024, 7, 1))
                .expect("ki")
                .amount(),
            20.0
        );
        assert_eq!(
            price_expired_barrier(&no_hit_knock_in, &curves, date(2024, 7, 1))
                .expect("no hit ki")
                .amount(),
            2.5
        );
    }

    #[test]
    fn analytical_pricer_rejects_discrete_monitoring() {
        let as_of = date(2024, 1, 1);
        let expiry = date(2024, 7, 1);
        let mut option = down_and_out_call(expiry, 100.0, 80.0);
        option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![expiry],
        };
        let market = market(as_of, 100.0, 0.2, 0.05, 0.0);
        let error = BarrierOptionAnalyticalPricer
            .price_dyn(&option, &market, as_of)
            .expect_err("discrete contract cannot use continuous formula");
        assert!(error.to_string().contains("continuous monitoring"));
    }

    /// Curves with different native day-count conventions but the same exact
    /// expiry DF must produce the same MC price. The stochastic process evolves
    /// on the instrument/volatility clock, so its rate must satisfy
    /// `exp(-r_model * t_vol) = DF`; using `-ln(DF) / t_disc` would create a
    /// spurious price difference.

    #[test]
    fn model_clock_drift_is_invariant_to_curve_day_count_for_same_df() {
        use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

        let as_of = date(2024, 1, 1);
        let expiry = date(2025, 1, 1); // 1 calendar year
        let spot = 100.0;
        let strike = 100.0;
        let barrier = 75.0;
        let vol = 0.25;
        let rate = 0.05;
        let div_yield = 0.0;

        let t_365 = DayCount::Act365F
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("Act/365F year fraction");
        let t_360 = DayCount::Act360
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("Act/360 year fraction");
        let df_at_expiry = (-rate * t_365).exp();

        // Put the common expiry DF at the expiry's native year-fraction knot
        // on each curve. The curves therefore differ only in their coordinate
        // system, not in the economic discount factor supplied to the pricer.
        let market_365 = {
            let disc = DiscountCurve::builder("USD_DISC")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (t_365, df_at_expiry)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("disc curve 365");
            let surface = VolSurface::builder("SPX_VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.25, 0.5, 1.0, 2.0])
                .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .build()
                .expect("surface");
            MarketContext::new()
                .insert(disc)
                .expect("insert market curve")
                .insert_surface(surface)
                .insert_price(
                    "SPX",
                    MarketScalar::price(
                        Money::new(spot, Currency::USD).expect("valid money fixture"),
                    ),
                )
                .insert_price(
                    "SPX_DIV",
                    MarketScalar::unitless(div_yield).expect("valid scalar"),
                )
        };
        let market_360 = {
            let disc = DiscountCurve::builder("USD_DISC")
                .base_date(as_of)
                .day_count(DayCount::Act360)
                .knots([(0.0, 1.0), (t_360, df_at_expiry)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("disc curve 360");
            let surface = VolSurface::builder("SPX_VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.25, 0.5, 1.0, 2.0])
                .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .row(&[vol; 5])
                .build()
                .expect("surface");
            MarketContext::new()
                .insert(disc)
                .expect("insert market curve")
                .insert_surface(surface)
                .insert_price(
                    "SPX",
                    MarketScalar::price(
                        Money::new(spot, Currency::USD).expect("valid money fixture"),
                    ),
                )
                .insert_price(
                    "SPX_DIV",
                    MarketScalar::unitless(div_yield).expect("valid scalar"),
                )
        };

        // Use the MC pricer explicitly so the drift branch is exercised.
        let mc_pricer = BarrierOptionMcPricer {
            config: PathDependentPricerConfig {
                num_paths: 4_000,
                seed: 42,
                steps_per_year: 50.0,
                min_steps: 50,
                ..Default::default()
            },
        };
        let option = down_and_out_call(expiry, strike, barrier);

        let pv_365 = mc_pricer
            .price_internal(&option, &market_365, as_of)
            .expect("price 365")
            .amount();
        let pv_360 = mc_pricer
            .price_internal(&option, &market_360, as_of)
            .expect("price 360")
            .amount();

        // Both prices must be finite and positive (ITM call, finite DF).
        assert!(pv_365.is_finite() && pv_365 > 0.0);
        assert!(pv_360.is_finite() && pv_360 > 0.0);

        // Identical DF, model clock, vol, spot, and random seed imply identical
        // simulated paths and discounted payoffs.
        let gap = (pv_365 - pv_360).abs();
        assert!(
            gap < 1e-12,
            "curve-coordinate choice changed the price despite identical expiry DFs: \
             pv_365={pv_365}, pv_360={pv_360}, gap={gap}"
        );
    }

    #[test]
    fn analytical_pricer_matches_put_reference_branch() {
        let as_of = date(2024, 1, 1);
        let expiry = date(2024, 9, 1);
        let spot = 100.0;
        let strike = 95.0;
        let barrier = 120.0;
        let vol = 0.22;
        let rate = 0.04;
        let div_yield = 0.01;

        let option = BarrierOption {
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Put,
            barrier,
            ..down_and_out_call(expiry, strike, barrier)
        };
        let market = market(as_of, spot, vol, rate, div_yield);
        let pv = option.value(&market, as_of).expect("put pv").amount();

        let t = option
            .day_count
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");
        let df = (-rate * t).exp();
        let p = BarrierParams::with_df(spot, strike, barrier, t, df, div_yield, vol)
            .expect("positive df constructs");
        let expected = barrier_price(&p, BarrierType::UpAndOut, OptionType::Put);

        assert!((pv - expected).abs() < 1e-12);
    }

    /// Verify that the MC pricer captures the terminal spot at the correct maturity step.
    ///
    /// A degenerate up-and-out call with barrier >> spot is effectively a vanilla call
    /// (zero knockout probability). Its MC price must therefore equal the Black-Scholes
    /// call price within MC standard error.
    ///
    /// To make the off-by-one detectable, we use `steps_per_year = 2.0` / `min_steps = 2`
    /// so the time grid has exactly 2 steps (dt = 0.5 years each).  With
    /// `maturity_step = num_steps - 1 = 1`, the payoff reads the spot at t = 0.5
    /// instead of t = 1.0 — a 50% underestimate of the horizon.  The resulting MC
    /// price would equal the BS call at T = 0.5 (≈ 6.89) rather than at T = 1.0
    /// (≈ 10.47), a gap of ~3.6 that is far outside 5 MC standard errors (≈ 0.22).
    ///
    /// After the fix (`maturity_step = num_steps = 2`), the terminal spot is correctly
    /// read at step 2 (t = 1.0) and the MC price converges to the 1-year BS call.
    /// Black-Scholes call price (norm_cdf via Horner rational approximation; max err < 7.5e-8).
    fn bs_call_price(spot: f64, strike: f64, t: f64, r: f64, q: f64, sigma: f64) -> f64 {
        fn n(x: f64) -> f64 {
            if x < -8.0 {
                return 0.0;
            }
            if x > 8.0 {
                return 1.0;
            }
            let tt = 1.0 / (1.0 + 0.2316419 * x.abs());
            let poly = tt
                * (0.319_381_53
                    + tt * (-0.356_563_782
                        + tt * (1.781_477_937 + tt * (-1.821_255_978 + tt * 1.330_274_429))));
            let phi = (-0.5 * x * x).exp() / (2.0 * std::f64::consts::PI).sqrt();
            let c = 1.0 - phi * poly;
            if x >= 0.0 { c } else { 1.0 - c }
        }
        let d1 = ((spot / strike).ln() + (r - q + 0.5 * sigma * sigma) * t) / (sigma * t.sqrt());
        let d2 = d1 - sigma * t.sqrt();
        spot * (-q * t).exp() * n(d1) - strike * (-r * t).exp() * n(d2)
    }

    /// W-43 / W-44 cross-check: the MC barrier pricer with the Brownian
    /// continuous bridge active estimates the
    /// *continuously*-monitored barrier price, because the bridge fills in
    /// between-step crossings. It must therefore agree with the analytical
    /// continuous-monitoring analytical pricer within Monte Carlo error.
    ///
    /// Before W-43 the MC payoff layered the Broadie–Glasserman–Kou barrier
    /// shift on top of the bridge, biasing the price by order `βσ√Δt`; the
    /// parity below would then fail. Before W-44 the shift also pointed the
    /// wrong way, compounding the error.
    #[test]
    fn mc_bridge_barrier_matches_analytical_continuous() {
        use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

        let as_of = date(2024, 1, 1);
        let expiry = date(2025, 1, 1); // 1 year
        let spot = 100.0;
        let strike = 100.0;
        let barrier = 80.0;
        let vol = 0.20;
        let rate = 0.05;
        let div_yield = 0.0;

        let market = market(as_of, spot, vol, rate, div_yield);

        // Analytical continuous-monitoring reference.
        let analytical = down_and_out_call(expiry, strike, barrier);
        let analytical_pv = analytical
            .value(&market, as_of)
            .expect("analytical pv")
            .amount();

        // MC with the bridge active. A fine time grid keeps the bridge
        // approximation tight; a large path count keeps MC error small.
        let mc_option = BarrierOption {
            monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
            ..down_and_out_call(expiry, strike, barrier)
        };
        let mc_pricer = BarrierOptionMcPricer {
            config: PathDependentPricerConfig {
                num_paths: 200_000,
                seed: 20240101,
                steps_per_year: 100.0,
                min_steps: 100,
                ..Default::default()
            },
        };
        let mc_pv = mc_pricer
            .price_internal(&mc_option, &market, as_of)
            .expect("mc pv")
            .amount();

        // The bridge MC must converge to the continuous-monitoring price.
        // A double-counted BGK shift of order βσ√Δt with σ=0.2, Δt=0.01
        // would bias the barrier by ~1.2% — far outside this tolerance.
        let tol = 0.15;
        assert!(
            (mc_pv - analytical_pv).abs() < tol,
            "MC barrier with bridge must match analytical continuous price \
             within {tol}: mc={mc_pv:.6}, analytical={analytical_pv:.6}, \
             diff={:.6}",
            (mc_pv - analytical_pv).abs()
        );
    }

    #[test]
    fn barrier_uao_degenerate_matches_bs() {
        use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

        let as_of = date(2024, 1, 1);
        let expiry = date(2025, 1, 1); // 1-year
        let spot = 100.0_f64;
        let strike = 100.0_f64;
        let barrier = 10_000.0_f64; // Far above spot: knockout probability ≈ 0
        let vol = 0.20_f64;
        let rate = 0.05_f64;
        let q = 0.0_f64;

        let t = DayCount::Act365F
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("year fraction");

        // Analytic Black-Scholes call at T = 1 year
        let bs_price_t1 = bs_call_price(spot, strike, t, rate, q, vol);

        // 2-step grid: num_steps = max(round(t * 2.0), 2) = 2.
        // Bug: maturity_step = 1 → spot read at t = 0.5 → price ≈ bs_call(t=0.5) ≈ 6.89.
        // Fix: maturity_step = 2 → spot read at t = 1.0 → price ≈ bs_call(t=1.0) ≈ 10.47.
        let mc_pricer = BarrierOptionMcPricer {
            config: PathDependentPricerConfig {
                num_paths: 200_000,
                seed: 20240101,
                steps_per_year: 2.0, // forces num_steps = 2
                min_steps: 2,
                ..Default::default()
            },
        };

        let option = BarrierOption {
            id: InstrumentId::new("BARRIER-UAO-DEGEN-UNIT"),
            expiry_fixing: None,
            underlying_ticker: "SPX".to_string(),
            strike,
            barrier,
            rebate: None,
            rebate_timing: None,
            option_type: OptionType::Call,
            barrier_type: BarrierType::UpAndOut,
            expiry,
            observed_barrier_breached: None,
            quantity: 1.0,
            currency: Currency::USD,
            day_count: DayCount::Act365F,
            monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
            discount_curve_id: "USD_DISC".into(),
            spot_id: "SPX".into(),
            vol_surface_id: "SPX_VOL".into(),
            div_yield_id: Some("SPX_DIV".into()),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        };

        let mkt = market(as_of, spot, vol, rate, q);
        let mc_pv = mc_pricer
            .price_internal(&option, &mkt, as_of)
            .expect("mc price")
            .amount();

        // MC std error ≈ BS/sqrt(N) ≈ 10.47/sqrt(200_000) ≈ 0.023.
        // Off-by-one bias with 2 steps ≈ bs_call(T=1) - bs_call(T=0.5) ≈ 3.58.
        // Tight tolerance: 0.25 (≈ 11 std errors).  Bug fails spectacularly; fix passes.
        let tolerance = 0.25_f64;
        println!("BS call (T=1): {bs_price_t1:.6}");
        println!("MC call:       {mc_pv:.6}");
        println!("Difference:    {:.6}", (mc_pv - bs_price_t1).abs());
        println!("Tolerance:     {tolerance:.6}");
        assert!(
            (mc_pv - bs_price_t1).abs() < tolerance,
            "MC up-and-out call with far barrier must match BS call at T=1 within {tolerance}: \
             mc={mc_pv:.6}, bs={bs_price_t1:.6}, diff={:.6}. \
             Likely cause: maturity_step is set one step too early.",
            (mc_pv - bs_price_t1).abs()
        );
    }

    #[test]
    fn missing_discount_curve_surfaces_as_not_found() {
        let as_of = date(2025, 1, 2);
        let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
        let mut option = down_and_out_call(date(2026, 1, 2), 100.0, 80.0);
        option.discount_curve_id = "MISSING_DISC".into();
        let err = option.value(&curves, as_of).expect_err("missing curve");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "missing discount curve must stay NotFound, got {err:?}"
        );
    }

    #[test]
    fn expired_barrier_rejects_foreign_currency_spot_price() {
        let expiry = date(2024, 7, 1);
        let curves = MarketContext::new().insert_price(
            "SPX",
            MarketScalar::price(Money::new(120.0, Currency::EUR).expect("valid money fixture")),
        );
        let alive_knock_out = BarrierOption {
            observed_barrier_breached: Some(false),
            ..down_and_out_call(expiry, 100.0, 80.0)
        };
        let err = price_expired_barrier(&alive_knock_out, &curves, expiry).expect_err("ccy");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR,
                }
            ),
            "{err:?}"
        );
        let err = alive_knock_out
            .value(&curves, expiry)
            .expect_err("value at expiry");
        assert!(err.to_string().contains("Currency mismatch"), "{err:?}");
    }
}
