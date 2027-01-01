//! Monte Carlo GBM pricer for Asian options with geometric control-variate
//! variance reduction.

use super::inputs::{fixed_value, gbm_schedule, live_inputs};
use crate::exotics::asian_option::types::{AsianMcEstimator, AsianOption};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::control_variate::{AsianControl, Coefficient};
use finstack_quant_models::monte_carlo::payoff::asian::Asian;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::{
    attach_mc_diagnostics, check_mc_precision, merged_path_config,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Asian option Monte Carlo pricer.
pub struct AsianOptionMcPricer {
    pub(super) config: PathDependentPricerConfig,
}

struct AsianMcComputed {
    estimate: Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    diagnostics: Option<[(&'static str, f64); 4]>,
    mean: finstack_quant_core::money::Money,
}

impl AsianOptionMcPricer {
    /// Create a new Asian option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn price_internal(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        Ok(self.price_result(inst, curves, as_of)?.value)
    }

    fn compute_estimate(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<AsianMcComputed> {
        let overrides = &inst.instrument_pricing_overrides;
        let model = &overrides.model_config;
        model.validate()?;
        if let Some(value) = fixed_value(inst, curves, as_of, self.key().model)? {
            return Ok(AsianMcComputed {
                estimate: None,
                diagnostics: None,
                mean: value,
            });
        }
        let (bs, params) = live_inputs(inst, curves, as_of)?;
        let known = curves.get_information_date(as_of);
        let due = inst.effective_payment_date();
        let (fixing_grid, drift, fixing_multipliers) =
            gbm_schedule(&bs, &params.projected_fixings)?;
        let process = GbmProcess::new(GbmParams::new(bs.r_eff()?, bs.q, bs.sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config = merged_path_config(&self.config, overrides, &inst.id, Some("base"))?;
        let payoff = Asian::with_history(
            inst.option_type,
            inst.strike,
            inst.quantity,
            inst.averaging_method,
            fixing_grid.fixing_steps.clone(),
            &params.observed_fixings,
        )?
        .with_fixing_multipliers(&fixing_multipliers)?
        .with_observation_dates(
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &fixing_grid.time_grid,
                as_of,
                inst.expiry,
                params
                    .projected_fixings
                    .iter()
                    .map(|f| f.time)
                    .zip(inst.fixing_dates.iter().copied().filter(|&d| d > known)),
            ),
        );
        let pricer = PathDependentPricer::new(config).with_settlement_date(due);
        let sign = inst.position.sign();

        let (mut estimate, diagnostics) = match inst.mc_estimator {
            Some(AsianMcEstimator::GeometricControlVariate) => {
                let groups = model.asian_control_pilot_groups.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "AsianOption with mc_estimator = geometric_control_variate requires explicit model_config.asian_control_pilot_groups".into(),
                    )
                })?;
                let controlled = pricer.price_controlled_asian(
                    &process,
                    bs.spot,
                    fixing_grid.time_grid,
                    &payoff,
                    inst.currency,
                    AsianControl {
                        discount_factor: params.payment_df,
                        coefficient: Coefficient::Pilot(groups),
                    },
                )?;
                let diagnostics = [
                    ("mc_control_beta", controlled.beta),
                    (
                        "mc_geometric_control_pv",
                        controlled.expectation.amount() * sign,
                    ),
                    ("mc_pilot_groups", controlled.pilot_groups as f64),
                    (
                        "mc_pilot_trajectories",
                        controlled.pilot_trajectories as f64,
                    ),
                ];
                (controlled.pricing.estimate, Some(diagnostics))
            }
            Some(AsianMcEstimator::PlainGbm) => (
                pricer
                    .price(
                        &process,
                        bs.spot,
                        fixing_grid.time_grid,
                        &payoff,
                        inst.currency,
                        params.payment_df,
                    )?
                    .estimate,
                None,
            ),
            None => {
                return Err(finstack_quant_core::Error::Validation(
                    "AsianOption GBM Monte Carlo requires an explicit mc_estimator election (plain_gbm or geometric_control_variate)".into(),
                ));
            }
        };
        if sign < 0.0 {
            estimate.mean = estimate.mean.checked_neg();
            estimate.ci_95 = estimate
                .ci_95
                .map(|(lo, hi)| (hi.checked_neg(), lo.checked_neg()));
            estimate.validate()?;
        }
        check_mc_precision(&estimate, model.mc_target_ci_half_width)?;
        let mean = estimate.mean;
        Ok(AsianMcComputed {
            estimate: Some(estimate),
            diagnostics,
            mean,
        })
    }

    pub(crate) fn paired_spot_greek(
        &self,
        inst: &AsianOption,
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

        let overrides = &inst.instrument_pricing_overrides;
        overrides.model_config.validate()?;
        if fixed_value(inst, curves, as_of, ModelKey::MonteCarloGBM)?.is_some() {
            return Ok(None);
        }
        match inst.mc_estimator {
            Some(AsianMcEstimator::PlainGbm) => {}
            Some(AsianMcEstimator::GeometricControlVariate) => return Ok(None),
            None => {
                return Err(finstack_quant_core::Error::Validation(
                    "AsianOption GBM Monte Carlo requires an explicit mc_estimator election (plain_gbm or geometric_control_variate)".into(),
                ));
            }
        }
        let (bs, params) = live_inputs(inst, curves, as_of)?;
        let (fixing_grid, drift, fixing_multipliers) =
            gbm_schedule(&bs, &params.projected_fixings)?;
        let process = GbmProcess::new(GbmParams::new(bs.r_eff()?, bs.q, bs.sigma)?)
            .with_drift_schedule(std::sync::Arc::new(drift));
        let config = merged_path_config(&self.config, overrides, &inst.id, Some("base"))?;
        let payoff = Asian::with_history(
            inst.option_type,
            inst.strike,
            inst.quantity,
            inst.averaging_method,
            fixing_grid.fixing_steps,
            &params.observed_fixings,
        )?
        .with_fixing_multipliers(&fixing_multipliers)?;
        run_paired_mc_spot_greek(PairedMcSpotGreekParams {
            config: &config,
            time_grid: fixing_grid.time_grid,
            process: &process,
            disc: &ExactGbm::new(),
            payoff: &payoff,
            initial_spot: bs.spot,
            bump_fraction,
            unit,
            currency: inst.currency,
            discount_factor: params.payment_df,
            position_sign: inst.position.sign(),
        })
        .map(Some)
    }

    fn price_result(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<ValuationResult> {
        let computed = self.compute_estimate(inst, curves, as_of)?;
        let mut result = ValuationResult::stamped(inst.id(), as_of, computed.mean);
        if let Some(estimate) = computed.estimate {
            attach_mc_diagnostics(&mut result, &estimate)?;
        }
        if let Some(terms) = computed.diagnostics {
            for (name, value) in terms {
                result.set_measure(MetricId::custom(name), value)?;
            }
        }
        Ok(result)
    }
}

impl Default for AsianOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for AsianOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "asian_option.mc.price_dyn",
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
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
        self.price_result(asian, market, as_of).map_err(|e| {
            PricingError::from_core(
                e,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(asian)
                    .model(self.key().model),
            )
        })
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
        let computed = self.compute_estimate(asian, market, as_of).map_err(|e| {
            PricingError::from_core(
                e,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(asian)
                    .model(self.key().model),
            )
        })?;
        Ok((computed.mean.amount(), computed.mean.currency()))
    }
}
