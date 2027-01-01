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
            vol_surface_extrapolation: inst
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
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

/// Resolve a historical knockout, a failed knock-in, or a new eligible
/// origin contact before requesting volatility and carry.
fn known_rebate_value(
    inst: &BarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Option<Money>> {
    let recorded = inst.observed_barrier_breached == Some(true);
    if inst.barrier_type.is_knock_out() {
        if !recorded {
            if as_of >= inst.expiry || !inst.monitoring.observes(as_of, inst.monitoring_start_date)
            {
                return Ok(None);
            }
            let spot = resolve_spot(inst, curves)?;
            if (inst.barrier_type.is_up() && spot < inst.barrier)
                || (!inst.barrier_type.is_up() && spot > inst.barrier)
            {
                return Ok(None);
            }
        }
    } else if inst.observed_barrier_breached != Some(false)
        || (as_of < inst.expiry && !inst.monitoring.closed_before(as_of))
    {
        return Ok(None);
    }
    if let (Some(payment), Some(cash)) = (inst.at_hit_payment, inst.rebate) {
        return payment
            .value(cash, curves, inst.discount_curve_id.as_str(), as_of)
            .map(Some);
    }
    let mut value = match inst.rebate.zip(inst.rebate_timing) {
        Some((money, finstack_quant_core::types::PayoutTiming::AtExpiry)) => money.amount(),
        Some((cash, finstack_quant_core::types::PayoutTiming::AtHit)) => {
            if recorded && cash.amount() != 0. {
                return Err(finstack_quant_core::Error::Validation(
                    "missing at_hit_payment".into(),
                ));
            }
            return Ok(Some(cash));
        }
        None => 0.0,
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
/// At-hit cash uses the settlement curve bound to the simulation grid.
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
    known_rebate_value(inst, curves, as_of)
}

/// Live option remaining after a knock-in or a completed no-hit knock-out window.
pub(crate) fn vanilla_value(
    inst: &BarrierOption,
    as_of: Date,
    inputs: &crate::exotics::bs_gbm::BlackScholesInputsDf,
) -> finstack_quant_core::Result<Option<Money>> {
    if inst.observed_barrier_breached != Some(true) && !inst.monitoring.closed_before(as_of) {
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
/// For at-hit payments, carry from the sampled passage to expiry on the
/// same log-discount schedule used for the asset drift.
pub(crate) fn barrier_payoff(
    inst: &BarrierOption,
    as_of: Date,
    bridge: BarrierBridge,
    time_grid: &finstack_quant_core::math::time_grid::TimeGrid,
    monitoring: finstack_quant_models::monte_carlo::payoff::barrier::BarrierMonitoring,
    factors: Vec<f64>,
) -> finstack_quant_core::Result<BarrierOptionPayoff> {
    let dates = inst.monitoring.capture_dates(
        time_grid,
        as_of,
        inst.expiry,
        inst.monitoring_start_date,
        &monitoring,
    );
    let payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: inst.strike,
        barrier: inst.barrier,
        barrier_type: inst.barrier_type,
        option_type: inst.option_type,
        rebate: inst.rebate,
        notional: inst.quantity,
        maturity_step: time_grid.get_num_steps(),
        bridge,
        time_grid,
        monitoring,
    })
    .with_observation_dates(dates);
    if wants_at_hit_rebate(inst) {
        payoff.with_rebate_discounts(factors)
    } else {
        Ok(payoff)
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
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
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
    ///
    /// Returns the present value with the Monte Carlo estimate behind it;
    /// the estimate is `None` for a settled or already knocked-in contract,
    /// whose value is known without simulation.
    pub(crate) fn price_internal(
        &self,
        inst: &BarrierOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(
        finstack_quant_core::money::Money,
        Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    )> {
        if let Some(value) = settled_barrier_value(inst, curves, as_of)? {
            return Ok((value, None));
        }
        let inputs = collect_barrier_inputs(inst, curves, as_of)?;
        if let Some(value) = vanilla_value(inst, as_of, &inputs)? {
            return Ok((value, None));
        }
        let (spot, q, sigma, t_vol, discount_factor) =
            (inputs.spot, inputs.q, inputs.sigma, inputs.t, inputs.df);
        let r = inputs.r_eff()?;

        let gbm_params = GbmParams::new(r, q, sigma)?;

        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
                Some("base"),
            )?;
        let (time_grid, monitoring) = inst.monitoring.time_grid(
            as_of,
            inst.day_count,
            inst.monitoring_start_date,
            t_vol,
            &config,
        )?;
        let factors =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::barrier_discounts(
                curves
                    .get_discount(inst.discount_curve_id.as_str())?
                    .as_ref(),
                &time_grid,
                as_of,
                inst.expiry,
                inst.day_count,
            )?;
        let process = GbmProcess::new(gbm_params)
            .with_drift_schedule(std::sync::Arc::new(barrier_drift(&time_grid, &factors, q)?));
        // Payoff on the vol surface time basis used for the barrier adjustment.
        let payoff = barrier_payoff(
            inst,
            as_of,
            BarrierBridge::Gbm { sigma },
            &time_grid,
            monitoring,
            factors,
        )?;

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

        Ok((result.estimate.mean, Some(result.estimate)))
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

        let (pv, estimate) = self.price_internal(barrier, market, as_of)?;

        let mut result = ValuationResult::stamped(barrier.id(), as_of, pv);
        if let Some(estimate) = estimate {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate)?;
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let barrier = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;
        let (pv, _) = self.price_internal(barrier, market, as_of)?;
        Ok((pv.amount(), pv.currency()))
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
    if let Some(value) = known_rebate_value(inst, curves, as_of)? {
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

    let pv = if barrier_breached == inst.barrier_type.is_knock_in() {
        intrinsic
    } else if let Some((amount, finstack_quant_core::types::PayoutTiming::AtExpiry)) = rebate {
        amount
    } else {
        0.
    };

    Money::from_model_value(pv, inst.currency)
}

use finstack_quant_models::closed_form::{BarrierCash, BarrierParams, barrier_cash, barrier_price};
use finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df;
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

impl BarrierOptionAnalyticalPricer {
    fn price_raw_internal(
        barrier_opt: &BarrierOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, Option<BarrierContinuousSeed>), PricingError> {
        let wrap = |error| {
            PricingError::from_core(error, PricingErrorContext::from_instrument(barrier_opt))
        };

        barrier_opt.validate_monitoring_state(as_of).map_err(wrap)?;
        if matches!(
            barrier_opt.monitoring,
            finstack_quant_valuations_core::instruments::Monitoring::Continuous
        ) && barrier_opt
            .monitoring_start_date
            .is_some_and(|start| start > as_of)
        {
            return Err(PricingError::model_failure_with_context(
                "Future monitoring requires the Monte Carlo pricer".to_string(),
                PricingErrorContext::from_instrument(barrier_opt),
            ));
        }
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
            return Ok((value.amount(), None));
        }
        let bs_inputs = collect_barrier_inputs(barrier_opt, market, as_of).map_err(wrap)?;
        if let Some(value) = vanilla_value(barrier_opt, as_of, &bs_inputs).map_err(wrap)? {
            return Ok((value.amount(), None));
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

        let rate = zero_rate_from_df(df, t, "continuous barrier flat proxy")?;
        let params = BarrierParams::new(spot, effective_barrier, t, rate, q, sigma)?;
        let price = barrier_price(
            &params,
            barrier_opt.strike,
            analytical_barrier_type,
            barrier_opt.option_type,
        )?;
        let rebate_val =
            if let Some((rebate, timing)) = barrier_opt.rebate.zip(barrier_opt.rebate_timing) {
                barrier_cash(
                    &params,
                    analytical_barrier_type.direction(),
                    BarrierCash::from_rebate(analytical_barrier_type, timing)?,
                    rebate.amount(),
                )?
            } else {
                0.
            };
        let pv_raw = finstack_quant_models::closed_form::checked_closed_form_value(
            price * barrier_opt.quantity + rebate_val,
            "barrier closed-form price",
        )?;

        let seed = (as_of < barrier_opt.expiry).then(|| {
            let min_vol = if let Some(sig) = barrier_opt
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
            {
                Some(sig)
            } else if let Ok(surface) = market.get_surface(barrier_opt.vol_surface_id.as_str()) {
                use finstack_quant_core::market_data::surfaces::VolInterpolationMode;
                if surface.is_flat() || surface.interpolation_mode() == VolInterpolationMode::Vol {
                    finstack_quant_valuations_core::metrics::min_grid_vol(&surface)
                        .ok()
                        .flatten()
                } else {
                    None
                }
            } else {
                None
            };
            BarrierContinuousSeed {
                spot,
                q,
                sigma,
                min_vol,
                t,
                df,
                pv_base: pv_raw,
            }
        });
        Ok((pv_raw, seed))
    }
}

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
        let (pv_raw, seed) = Self::price_raw_internal(barrier_opt, market, as_of)?;
        let pv = Money::from_model_value(pv_raw, barrier_opt.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    barrier_opt,
                ),
            )
        })?;
        let mut result = ValuationResult::stamped(barrier_opt.id(), as_of, pv);
        if !metrics.is_empty()
            && let Some(seed) = seed
        {
            result = result.with_metric_seed(std::sync::Arc::new(seed));
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let barrier_opt = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;
        let (pv_raw, _) = Self::price_raw_internal(barrier_opt, market, as_of)?;
        Ok((pv_raw, barrier_opt.currency))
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
    use finstack_quant_valuations_core::metrics::VOL_POINTS_PER_ABSOLUTE_VOL;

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
        let Some(mv) = finstack_quant_valuations_core::metrics::min_grid_vol(&surface)? else {
            return Ok(None);
        };
        let sig = match seed {
            Some(s) => s.sigma,
            None => resolve_sigma_at(
                &inst.instrument_pricing_overrides.market_quotes,
                curves,
                inst.vol_surface_id.as_str(),
                t,
                inst.strike,
                inst.instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
                Some((as_of, inst.expiry)),
            )?,
        };
        (sig, mv)
    };

    if !min_vol.is_finite() || min_vol < bumps.vol_bump_decimal {
        return Ok(None);
    }

    let k_abs = bumps.vol_bump_decimal;
    let sigma_up = validate_sigma(sigma + k_abs)?;
    let sigma_dn = validate_sigma(sigma - k_abs)?;

    let rel = bumps.spot_bump_decimal;
    if !rel.is_finite() || !(rel > 0.0 && rel < 1.0) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spot bump fraction must be finite and in (0, 1), got {rel}"
        )));
    }
    let spot_up = spot * (1.0 + rel);
    let spot_dn = spot * (1.0 - rel);
    if !spot_up.is_finite()
        || !spot_dn.is_finite()
        || spot_dn <= 0.0
        || spot_dn >= spot
        || spot_up <= spot
    {
        return Ok(None);
    }
    let up_width = spot_up - spot;
    let dn_width = spot - spot_dn;
    let spot_span = up_width + dn_width;

    let eval = |s: f64, sig: f64| -> finstack_quant_core::Result<f64> {
        let rate = zero_rate_from_df(df, t, "continuous barrier flat proxy")?;
        let params = BarrierParams::new(s, inst.barrier, t, rate, q, sig)?;
        let price = barrier_price(&params, inst.strike, inst.barrier_type, inst.option_type)?;
        let rebate_val = if let Some((rebate, timing)) = inst.rebate.zip(inst.rebate_timing) {
            barrier_cash(
                &params,
                inst.barrier_type.direction(),
                BarrierCash::from_rebate(inst.barrier_type, timing)?,
                rebate.amount(),
            )?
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

    let delta = (pv_s_up - pv_s_dn) / spot_span;
    let gamma = finstack_quant_valuations_core::metrics::unequal_three_node_curvature(
        pv_s_dn, pv_base, pv_s_up, dn_width, up_width,
    )?;
    let vol_width = k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
    let vega = (pv_v_up - pv_v_dn) / (2.0 * vol_width);
    let vanna = finstack_quant_valuations_core::metrics::central_mixed_spans(
        pv_pp,
        pv_pm,
        pv_mp,
        pv_mm,
        spot_span,
        2.0 * vol_width,
    )?;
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

/// Keep every change in log carry on an actual simulation knot.
pub(crate) fn barrier_drift(
    grid: &finstack_quant_core::math::time_grid::TimeGrid,
    factors: &[f64],
    q: f64,
) -> finstack_quant_core::Result<finstack_quant_models::monte_carlo::process::gbm::DriftSchedule> {
    let times = grid.get_times().to_vec();
    let carry = times
        .iter()
        .zip(factors)
        .map(|(&t, &df)| -df.ln() - q * t)
        .collect();
    finstack_quant_models::monte_carlo::process::gbm::DriftSchedule::new(times, carry)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
