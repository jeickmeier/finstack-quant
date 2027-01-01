//! Monte Carlo pricer for continuous and discrete FX barrier options.

use super::{
    BarrierState, FxBarrierLiveInputs, barrier_pricing_context, barrier_state,
    validate_monitoring_state,
};
use crate::fx_barrier_option::types::FxBarrierOption;
use crate::market_inputs::FxOptionInputs;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::PayoutTiming;
use finstack_quant_models::monte_carlo::payoff::barrier::{
    BarrierBridge, BarrierOptionParams, BarrierOptionPayoff,
};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{DriftSchedule, GbmParams, GbmProcess};
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::barrier_discounts;
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

struct FxBarrierPricingOutcome {
    value: Money,
    diagnostics: Option<finstack_quant_valuations_core::results::MonteCarloValuationDetails>,
}

impl FxBarrierPricingOutcome {
    fn deterministic(value: Money) -> Self {
        Self {
            value,
            diagnostics: None,
        }
    }
}

/// FX barrier option Monte Carlo pricer.
pub struct FxBarrierOptionMcPricer {
    pub(super) config: PathDependentPricerConfig,
}

impl FxBarrierOptionMcPricer {
    /// Create a new FX barrier option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
        }
    }

    /// Price an FX barrier option using Monte Carlo.
    fn price_internal(
        &self,
        inst: &FxBarrierOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<FxBarrierPricingOutcome> {
        let FxBarrierLiveInputs {
            option:
                FxOptionInputs {
                    spot: fx_spot,
                    r_domestic: r_dom,
                    r_foreign: r_for,
                    sigma,
                    t,
                    df_domestic: discount_factor,
                    ..
                },
            d_q_lag,
            d_b_lag,
        } = match barrier_state(inst, curves, as_of)? {
            BarrierState::Fixed(amount) => {
                return Ok(FxBarrierPricingOutcome::deterministic(amount));
            }
            BarrierState::Live(live) => live,
        };

        // For FX, drift is r_dom - r_for.
        // In GBM process param 'q' is subtracted from r to get drift (r-q).
        // So q should be r_for.
        let q = r_for;
        let gbm_params = GbmParams::new(r_dom, q, sigma)?;

        let config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
                Some("base"),
            )?;

        let seed = config.seed;

        let (time_grid, monitoring) = inst.monitoring.time_grid(
            as_of,
            inst.day_count,
            inst.monitoring_start_date,
            t,
            &config,
        )?;
        let dates = inst.monitoring.capture_dates(
            &time_grid,
            as_of,
            inst.expiry,
            inst.monitoring_start_date,
            &monitoring,
        );
        let domestic = barrier_discounts(
            curves
                .get_discount(inst.domestic_discount_curve_id.as_str())?
                .as_ref(),
            &time_grid,
            as_of,
            inst.expiry,
            inst.day_count,
        )?;
        let foreign = barrier_discounts(
            curves
                .get_discount(inst.foreign_discount_curve_id.as_str())?
                .as_ref(),
            &time_grid,
            as_of,
            inst.expiry,
            inst.day_count,
        )?;
        let carry = domestic
            .iter()
            .zip(foreign)
            .map(|(d, f)| f.ln() - d.ln())
            .collect();
        let schedule = DriftSchedule::new(time_grid.get_times().to_vec(), carry)?;
        let process =
            GbmProcess::new(gbm_params).with_drift_schedule(std::sync::Arc::new(schedule));

        let (eff_strike, eff_notional) = match inst.settlement_type {
            SettlementType::Cash => (inst.strike, inst.notional.amount() * d_q_lag),
            SettlementType::Physical => (
                inst.strike * d_q_lag / d_b_lag,
                inst.notional.amount() * d_b_lag,
            ),
        };
        let eff_rebate = match (inst.rebate, inst.rebate_timing) {
            (Some(rebate), Some(PayoutTiming::AtExpiry)) if inst.payment_date > inst.expiry => {
                Some(Money::from_model_value(
                    rebate.amount() * d_q_lag,
                    rebate.currency(),
                )?)
            }
            (rebate, _) => rebate,
        };

        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: eff_strike,
            barrier: inst.barrier,
            barrier_type: inst.barrier_type,
            option_type: inst.option_type,
            rebate: eff_rebate,
            notional: eff_notional,
            maturity_step: time_grid.get_num_steps(),
            bridge: BarrierBridge::Gbm { sigma },
            time_grid: &time_grid,
            monitoring,
        })
        .with_observation_dates(dates);
        // Apply the same domestic factors as the settlement and FX drift.
        if inst.rebate.is_some() && inst.rebate_timing == Some(PayoutTiming::AtHit) {
            payoff = payoff.with_rebate_discounts(domestic)?;
        }

        let time_grid_values = time_grid.get_times().to_vec();
        let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
        let result = pricer
            .price(
                &process,
                fx_spot,
                time_grid,
                &payoff,
                inst.quote_currency,
                discount_factor,
            )?
            .estimate;

        let signed_value = Money::from_model_value(
            inst.position.sign() * result.mean.amount(),
            inst.quote_currency,
        )?;

        Ok(FxBarrierPricingOutcome {
            value: signed_value,
            diagnostics: Some(
                finstack_quant_valuations_core::results::MonteCarloValuationDetails {
                    model_key: ModelKey::MonteCarloGBM,
                    standard_error: result.stderr,
                    training_paths: 0,
                    training_simulated_paths: 0,
                    make_whole_training_paths: 0,
                    make_whole_training_simulated_paths: 0,
                    estimator_paths: result.num_paths,
                    simulated_paths: result.num_simulated_paths,
                    seed,
                    time_grid: time_grid_values,
                    sampling: result.sampling,
                },
            ),
        })
    }

    pub(crate) fn paired_spot_greek(
        &self,
        inst: &FxBarrierOption,
        curves: &MarketContext,
        as_of: Date,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
        use finstack_quant_valuations_core::instruments::pricing::monte_carlo::{
            PairedMcSpotGreekParams, run_paired_mc_spot_greek,
        };

        validate_monitoring_state(inst, as_of)?;
        let FxBarrierLiveInputs {
            option:
                FxOptionInputs {
                    spot: fx_spot,
                    r_domestic: r_dom,
                    r_foreign: r_for,
                    sigma,
                    t,
                    df_domestic: discount_factor,
                    ..
                },
            d_q_lag,
            d_b_lag,
        } = match barrier_state(inst, curves, as_of)? {
            BarrierState::Fixed(_) => return Ok(None),
            BarrierState::Live(live) => live,
        };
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
            t,
            &config,
        )?;
        let domestic = barrier_discounts(
            curves
                .get_discount(inst.domestic_discount_curve_id.as_str())?
                .as_ref(),
            &time_grid,
            as_of,
            inst.expiry,
            inst.day_count,
        )?;
        let foreign = barrier_discounts(
            curves
                .get_discount(inst.foreign_discount_curve_id.as_str())?
                .as_ref(),
            &time_grid,
            as_of,
            inst.expiry,
            inst.day_count,
        )?;
        let carry = domestic
            .iter()
            .zip(foreign)
            .map(|(d, f)| f.ln() - d.ln())
            .collect();
        let schedule = DriftSchedule::new(time_grid.get_times().to_vec(), carry)?;
        let process = GbmProcess::new(GbmParams::new(r_dom, r_for, sigma)?)
            .with_drift_schedule(std::sync::Arc::new(schedule));
        let (eff_strike, eff_notional) = match inst.settlement_type {
            SettlementType::Cash => (inst.strike, inst.notional.amount() * d_q_lag),
            SettlementType::Physical => (
                inst.strike * d_q_lag / d_b_lag,
                inst.notional.amount() * d_b_lag,
            ),
        };
        let eff_rebate = match (inst.rebate, inst.rebate_timing) {
            (Some(rebate), Some(PayoutTiming::AtExpiry)) if inst.payment_date > inst.expiry => {
                Some(Money::from_model_value(
                    rebate.amount() * d_q_lag,
                    rebate.currency(),
                )?)
            }
            (rebate, _) => rebate,
        };
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: eff_strike,
            barrier: inst.barrier,
            barrier_type: inst.barrier_type,
            option_type: inst.option_type,
            rebate: eff_rebate,
            notional: eff_notional,
            maturity_step: time_grid.get_num_steps(),
            bridge: BarrierBridge::Gbm { sigma },
            time_grid: &time_grid,
            monitoring,
        });
        if inst.rebate.is_some() && inst.rebate_timing == Some(PayoutTiming::AtHit) {
            payoff = payoff.with_rebate_discounts(domestic)?;
        }
        run_paired_mc_spot_greek(PairedMcSpotGreekParams {
            config: &config,
            time_grid,
            process: &process,
            disc: &ExactGbm::new(),
            payoff: &payoff,
            initial_spot: fx_spot,
            bump_fraction,
            unit,
            currency: inst.quote_currency,
            discount_factor,
            position_sign: inst.position.sign(),
        })
        .map(Some)
    }
}

impl Default for FxBarrierOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for FxBarrierOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::FxBarrierOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "fx_barrier_option.mc.price_dyn",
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
        let fx_barrier =
            expect_inst::<FxBarrierOption>(instrument, InstrumentType::FxBarrierOption)?;

        let context = barrier_pricing_context(fx_barrier, ModelKey::MonteCarloGBM);
        validate_monitoring_state(fx_barrier, as_of)
            .map_err(|error| PricingError::from_core(error, context.clone()))?;

        let outcome = self
            .price_internal(fx_barrier, market, as_of)
            .map_err(|error| PricingError::from_core(error, context))?;
        let mut result = ValuationResult::stamped(fx_barrier.id(), as_of, outcome.value);
        if let Some(diagnostics) = outcome.diagnostics {
            result = result.with_details(
                finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(diagnostics),
            );
        } else if let Some(details) = fx_barrier.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let fx_barrier =
            expect_inst::<FxBarrierOption>(instrument, InstrumentType::FxBarrierOption)?;
        let context = barrier_pricing_context(fx_barrier, ModelKey::MonteCarloGBM);
        validate_monitoring_state(fx_barrier, as_of)
            .map_err(|error| PricingError::from_core(error, context.clone()))?;
        let outcome = self
            .price_internal(fx_barrier, market, as_of)
            .map_err(|error| PricingError::from_core(error, context))?;
        Ok((outcome.value.amount(), outcome.value.currency()))
    }
}

/// Present value using Monte Carlo.
pub(crate) fn compute_pv(
    inst: &FxBarrierOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    validate_monitoring_state(inst, as_of)?;
    let pricer = FxBarrierOptionMcPricer::new();
    pricer
        .price_internal(inst, curves, as_of)
        .map(|outcome| outcome.value)
}
