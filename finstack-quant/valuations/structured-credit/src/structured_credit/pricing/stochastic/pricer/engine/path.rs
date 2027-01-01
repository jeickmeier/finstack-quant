//! Per-path waterfall execution, per-name copula setup, and instrument-path streams.

use super::capture::SelectedScenario;
use super::collector::{PathScenarioOutput, PathTrancheMetrics};
use super::{PreparedRun, StochasticPricer};
use crate::structured_credit::pricing::simulation_engine::{
    InstrumentPathFlowSource, PathShocks, PerNameDefaultEngine, PeriodPoolShock, SimulationRun,
    StochasticPathFlowSource, simulate_prepared_with_mode,
};
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_models::credit::pool::{
    PerNameCopulaDefault, PoolGranularity, StochasticDefaultSpec,
};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use std::sync::Arc;

/// Domain separator for pool streams. Both antithetic members use the same
/// path key. The period offsets that key and the stream ID identifies the
/// asset and draw role, or the period's common mixing coordinate.
const PER_NAME_SEED_SALT: u64 = 0x5350_4552_4E41_4D45; // "SPERNAME"

/// Seed salt for the instrument-collateral process draws.
///
/// Revolver spread and utilization shocks of instrument pools are drawn from
/// a Philox stream seeded with `config.seed ^ INSTRUMENT_PATH_SEED_SALT`,
/// disjoint from the systematic-factor and per-name stream spaces, so adding
/// instrument collateral never perturbs the draws of the other channels.
const INSTRUMENT_PATH_SEED_SALT: u64 = 0x494E_5354_5255_4D50; // "INSTRUMP"

/// Versioned SplitMix64 mixer for collision-free integer Philox address keys
/// (Record 15 item 5: no `pair.to_string()` heap allocations and no
/// `wrapping_add(period)` cross-path collisions).
#[inline]
fn mix_u64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Version tag (`v1`) for structured-credit Philox per-name addressing.
const PER_NAME_ADDRESS_VERSION: u64 = 1;

impl StochasticPricer {
    /// Extract the copula specification and asset correlation when the
    /// scenario default model is a copula.
    ///
    /// Per-name simulation only applies to copula default models; other
    /// stochastic default models (factor-correlated, intensity-process,
    /// hazard-curve) keep the pool-wide MDR path.
    fn copula_default(&self) -> Option<(CopulaSpec, f64)> {
        match &self.config.tree_config.default_spec {
            StochasticDefaultSpec::Copula { copula_spec, .. } => {
                Some((copula_spec.clone(), self.copula_rho()?))
            }
            _ => None,
        }
    }

    /// The selected copula alone determines systematic default dependence.
    pub(super) fn copula_rho(&self) -> Option<f64> {
        self.config.tree_config.default_spec.correlation()
    }

    /// Build the per-name copula default simulator, if the scenario uses a
    /// copula default model. Shared (cheap `Arc` clone) across all paths.
    ///
    /// # Errors
    ///
    /// Propagates copula construction failures (no silent Gaussian fallback).
    pub(super) fn per_name_simulator(
        &self,
    ) -> Result<Option<(Arc<PerNameCopulaDefault>, PoolGranularity)>> {
        let Some((spec, correlation)) = self.copula_default() else {
            return Ok(None);
        };
        let granularity = self.config.pool_granularity.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "copula defaults require structured_credit_pool_granularity (per_name or conditional_fraction)"
                    .into(),
            )
        })?;
        Ok(Some((
            Arc::new(PerNameCopulaDefault::new(&spec, correlation)?),
            granularity,
        )))
    }

    /// Both members of an antithetic pair share all raw draws, addressed via
    /// versioned integer mixing of `(seed, version, estimator_id)`.
    pub(super) fn per_name_engine(
        &self,
        (simulator, granularity): &(Arc<PerNameCopulaDefault>, PoolGranularity),
        path_index: usize,
        antithetic: bool,
        prepared: &PreparedRun,
    ) -> PerNameDefaultEngine {
        let pair = if antithetic {
            path_index / 2
        } else {
            path_index
        };
        let key = mix_u64(
            self.config.tree_config.seed
                ^ PER_NAME_SEED_SALT
                ^ mix_u64(PER_NAME_ADDRESS_VERSION ^ mix_u64(pair as u64)),
        );
        let engine = PerNameDefaultEngine::new(
            Arc::clone(simulator),
            *granularity,
            key,
            antithetic && path_index % 2 == 1,
            prepared.recovery_model,
        );
        if let (Some(default_ids), Some(recovery_ids)) = (
            prepared.default_stream_ids.as_ref(),
            prepared.recovery_stream_ids.as_ref(),
        ) {
            engine.with_stream_ids(
                Arc::clone(default_ids),
                Arc::clone(recovery_ids),
                prepared.mixing_stream_id,
            )
        } else {
            engine
        }
    }

    /// Path-local stream for the instrument-collateral process draws.
    ///
    /// Mirrors the per-name pairing: antithetic pairs `(2k, 2k+1)` share
    /// `substream(k)` and the odd member negates its draws; independent
    /// paths use `substream(path_index)`.
    fn instrument_path_rng(&self, path_index: usize, antithetic: bool) -> (PhiloxRng, bool) {
        let base =
            PhiloxRng::with_stream(self.config.tree_config.seed ^ INSTRUMENT_PATH_SEED_SALT, 0);
        if antithetic {
            (base.substream((path_index / 2) as u64), path_index % 2 == 1)
        } else {
            (base.substream(path_index as u64), false)
        }
    }

    pub(super) fn price_path(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
        prepared: &PreparedRun,
        shocks: Vec<PeriodPoolShock>,
        per_name_engine: Option<PerNameDefaultEngine>,
        (path_index, antithetic, mut selected): (usize, bool, Option<SelectedScenario<'_>>),
    ) -> Result<PathScenarioOutput> {
        let collect_diagnostics = selected.is_some();
        let observations = selected.as_mut().map(|scenario| &mut scenario.observations);
        // Counterfactual run of the same path with revolver draws accruing at
        // their fair spread; retains its own tranche draws so cleanup-call
        // divergence cannot mix draws across runs.
        let mut counterfactual: Option<SimulationRun> = None;
        let run = match prepared.instrument_schedules.as_ref() {
            Some(schedules) => {
                let (rng, negate) = self.instrument_path_rng(path_index, antithetic);
                let replay = (self.config.compute_draw_spread_attribution
                    && schedules.has_draw_spread_attribution())
                .then(|| (shocks.clone(), per_name_engine.clone(), rng.clone()));
                let mut source = InstrumentPathFlowSource::new(
                    schedules,
                    PathShocks::new(shocks),
                    per_name_engine,
                    prepared.asset_correlation,
                    rng,
                    negate,
                );
                let run = simulate_prepared_with_mode(
                    instrument,
                    context,
                    &prepared.sim,
                    &mut source,
                    observations,
                    collect_diagnostics,
                )?;
                if let Some((shocks, per_name_engine, rng)) = replay {
                    // Matched reference-path replay (Record 16 items 5-6):
                    // same opening state, streams and logical shocks, tagging
                    // the reference path's OWN funded discretionary draws with
                    // `(D - r) / D` fungible principal retirement scaling.
                    let mut replayed = InstrumentPathFlowSource::new(
                        schedules,
                        PathShocks::new(shocks),
                        per_name_engine,
                        prepared.asset_correlation,
                        rng,
                        negate,
                    )
                    .with_reference_attribution();
                    counterfactual = Some(simulate_prepared_with_mode(
                        instrument,
                        context,
                        &prepared.sim,
                        &mut replayed,
                        None,
                        false,
                    )?);
                }
                run
            }
            None => {
                let mut source = match per_name_engine {
                    Some(engine) => StochasticPathFlowSource::with_per_name(shocks, engine),
                    None => StochasticPathFlowSource::new(shocks),
                };
                simulate_prepared_with_mode(
                    instrument,
                    context,
                    &prepared.sim,
                    &mut source,
                    observations,
                    collect_diagnostics,
                )?
            }
        };
        if let Some(scenario) = &mut selected {
            scenario.record_waterfall(instrument, prepared, &run.diagnostics);
        }
        let path_results = run.tranches;
        let unfunded_draws = run.diagnostics.unfunded_draws.amount() > 0.0;
        let collateral_draws = run.diagnostics.draws_from_reserve.amount()
            + run.diagnostics.draws_from_principal.amount();

        let mut deal_pv = 0.0;
        let mut deal_loss = 0.0;
        let mut draw_spread_attribution = 0.0;
        let mut tranches = Vec::with_capacity(instrument.tranches.tranches.len());
        for (idx, tranche) in instrument.tranches.tranches.iter().enumerate() {
            let tranche_result = path_results.get(tranche.id.as_str()).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "stochastic waterfall omitted tranche result '{}'",
                    tranche.id
                ))
            })?;
            let draw_slice =
                (!collect_diagnostics).then_some(run.diagnostics.tranche_draws.as_slice());
            let mut metrics = PathTrancheMetrics::from_cashflows_and_draws(
                tranche_result,
                self.config.valuation_date,
                &self.config.discount_curve,
                selected.as_mut().filter(|s| s.request.cashflows),
                draw_slice,
                self.config.include_same_day_cashflows,
            )?;
            let matched_pv = if let Some((cf, fair)) = counterfactual
                .as_ref()
                .and_then(|cf| cf.tranches.get(tranche.id.as_str()).map(|t| (cf, t)))
            {
                let fair_pv = PathTrancheMetrics::from_cashflows_and_draws(
                    fair,
                    self.config.valuation_date,
                    &self.config.discount_curve,
                    None,
                    Some(cf.diagnostics.tranche_draws.as_slice()),
                    self.config.include_same_day_cashflows,
                )?
                .pv;
                metrics.option_cost = metrics.pv - fair_pv;
                Some(fair_pv)
            } else {
                None
            };
            if let Some(scenario) = &mut selected {
                scenario.record_tranche(tranche_result, &metrics, matched_pv);
            }
            deal_pv += metrics.pv;
            deal_loss += metrics.loss;
            draw_spread_attribution += metrics.option_cost;
            tranches.push((idx, metrics));
        }
        let captured = selected.map(|scenario| {
            let mut path = scenario.path;
            path.pv = deal_pv;
            path.draw_spread_attribution =
                counterfactual.is_some().then_some(draw_spread_attribution);
            path.outcomes.insert("loss".into(), deal_loss);
            path.outcomes
                .insert("collateral_draws".into(), collateral_draws);
            path
        });
        Ok(PathScenarioOutput {
            captured,
            deal_pv,
            deal_loss,
            tranches,
            unfunded_draws,
            collateral_draws,
            draw_spread_attribution,
        })
    }
}
