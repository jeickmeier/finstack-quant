//! Core [`StochasticPricer`] and [`PreparedRun`] engine.

use finstack_quant_cashflows::builder::PrepaymentModelSpec;

use super::super::config::StochasticPricerConfig;
use crate::structured_credit::pricing::simulation_engine::{
    PreparedDealSimulation, PreparedInstrumentSchedules, prepare_deal_simulation,
};
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::correlation::{RecoveryModel, RecoverySpec};
use finstack_quant_models::credit::pool::{
    StochasticDefault, StochasticPrepaySpec, StochasticPrepayment,
};
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode,
};

use super::capture::{SelectedScenario, batch_size};
use super::collector::ScenarioCollector;
use finstack_quant_models::capture::publish;

/// Stochastic pricing engine for structured credit.
///
/// Each scenario path feeds period SMM/MDR/recovery assumptions into the same
/// waterfall simulation used by deterministic tranche valuation. PV is computed
/// from actual dated tranche payments, not from terminal expected loss shortcuts.
pub(crate) struct StochasticPricer {
    pub(super) config: StochasticPricerConfig,
}

/// Selected prepayment branch, with no spec/model mismatch in path loops.
pub(super) enum PreparedPrepayment {
    Deterministic(PrepaymentModelSpec),
    Model(Box<dyn StochasticPrepayment>),
}

impl PreparedPrepayment {
    pub(super) fn new(spec: &StochasticPrepaySpec) -> Result<Self> {
        match (spec.build()?, spec) {
            (Some(model), _) => Ok(Self::Model(model)),
            (None, StochasticPrepaySpec::Deterministic(base)) => {
                Ok(Self::Deterministic(base.clone()))
            }
            (None, _) => Err(finstack_quant_core::Error::Internal(
                "stochastic prepayment specification built no model".into(),
            )),
        }
    }
}

/// Loop-invariant state built once per pricing run and shared read-only
/// across all paths.
///
/// The default/prepay model builds are pure functions of immutable config
/// fields, so building them once here — instead of inside every path's month
/// loop, where 10k paths × 360 months would mean millions of identical
/// `Box<dyn>` allocations plus deep hazard-curve clones — is bit-identical:
/// every trait method takes `&self` and no model carries cross-call state
/// (burnout and latent regimes live in the caller's
/// [`PrepaymentPath`](super::factors::PrepaymentPath)).
pub(crate) struct PreparedRun {
    /// Checked deterministic specification or built stochastic default model.
    /// Selects the monthly MDR calculation and sources copula marginal PDs.
    pub(super) default_model: Box<dyn StochasticDefault>,
    /// Canonical recovery distribution shared across path engines.
    pub(super) recovery_model: RecoveryModel,
    /// Checked deterministic specification or built stochastic prepayment model.
    /// Selects the SMM calculation and whether latent path state is advanced.
    pub(super) prepay_model: PreparedPrepayment,
    /// `Some(rho)` iff the default spec is a copula variant.
    /// Gates the per-name overlay channel;
    /// other stochastic default variants keep the pool-wide channel.
    pub(crate) copula_rho: Option<f64>,
    /// Configured systematic-factor mean-reversion speed κ (per year).
    pub(crate) factor_kappa: f64,
    /// Monthly autocorrelation φ = e^{−κ/12}.
    pub(crate) factor_phi: f64,
    /// Loop-invariant deal simulation (validation, calendar, schedule,
    /// waterfall) prepared once for this run's valuation date.
    pub(crate) sim: PreparedDealSimulation,
    /// Bucketed instrument schedules when the pool holds instrument
    /// collateral; every path drives the instrument engine from them.
    pub(crate) instrument_schedules: Option<PreparedInstrumentSchedules>,
    /// Deal asset correlation loading instrument-collateral spread shocks on
    /// the systematic factor.
    pub(crate) asset_correlation: Option<f64>,
    /// Precomputed Philox stream IDs for per-name default draws, indexed by pool asset.
    pub(crate) default_stream_ids: Option<std::sync::Arc<[u64]>>,
    /// Precomputed Philox stream IDs for per-name recovery draws, indexed by pool asset.
    pub(crate) recovery_stream_ids: Option<std::sync::Arc<[u64]>>,
    /// Precomputed Philox stream ID for shared copula mixing draws.
    pub(crate) mixing_stream_id: u64,
}

impl StochasticPricer {
    /// Create a new stochastic pricer.
    pub(crate) fn new(config: StochasticPricerConfig) -> Self {
        Self { config }
    }

    /// Build the loop-invariant [`PreparedRun`] for one pricing invocation.
    ///
    /// # Errors
    ///
    /// Propagates invalid default-spec construction (e.g. Student-t dof ≤ 2)
    /// and unsupported latent-factor specs, once and before any path runs.
    pub(super) fn prepare_run(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
    ) -> Result<PreparedRun> {
        if instrument.frequency.months().is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic pricing requires a month-based payment frequency, got {:?}",
                instrument.frequency
            )));
        }
        // Fail fast on invalid default specs and keep the built model so the
        // per-path hot loops can assume a validated, already-built spec.
        let default_model = self.config.tree_config.default_spec.build()?;
        // Prepare the loop-invariant deal simulation once. A `None` here
        // (exhausted pool) yields no tranche results, which the collector
        // reports as a missing-tranche validation error; raise it here with
        // the same message.
        let sim =
            prepare_deal_simulation(instrument, self.config.valuation_date)?.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "stochastic waterfall omitted tranche result '{}'",
                    instrument
                        .tranches
                        .tranches
                        .first()
                        .map(|t| t.id.as_str())
                        .unwrap_or_default()
                ))
            })?;
        if matches!(
            &self.config.tree_config.prepay_spec,
            finstack_quant_models::credit::pool::StochasticPrepaySpec::RefinancingBurnout { .. }
        ) && !self
            .config
            .tree_config
            .market_refi_rate
            .is_some_and(f64::is_finite)
        {
            return Err(finstack_quant_core::Error::Validation(
                "RefinancingBurnout stochastic prepayment requires an explicit finite market_refi_rate"
                    .into(),
            ));
        }
        let prepay_model = PreparedPrepayment::new(&self.config.tree_config.prepay_spec)?;
        let copula_rho = self.copula_rho();
        let (default_stream_ids, recovery_stream_ids) = if copula_rho.is_some()
            && instrument.pool.instruments.is_none()
        {
            let mut ids = std::collections::HashSet::with_capacity(instrument.pool.assets.len());
            let mut default_ids = Vec::with_capacity(instrument.pool.assets.len());
            let mut recovery_ids = Vec::with_capacity(instrument.pool.assets.len());
            for asset in &instrument.pool.assets {
                let id = asset.id.as_str();
                if id.trim().is_empty() || !ids.insert(id) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "copula pool requires unique nonempty asset IDs, got '{id}'"
                    )));
                }
                default_ids.push(finstack_quant_models::monte_carlo::seed::derive_stream_id(
                    id, "default",
                ));
                recovery_ids.push(finstack_quant_models::monte_carlo::seed::derive_stream_id(
                    id, "recovery",
                ));
            }
            (
                Some(std::sync::Arc::from(default_ids)),
                Some(std::sync::Arc::from(recovery_ids)),
            )
        } else {
            (None, None)
        };
        let mixing_stream_id =
            finstack_quant_models::monte_carlo::seed::derive_stream_id("", "mixing");
        let factor_kappa = self.factor_mean_reversion();
        let instrument_schedules = if instrument.pool.instruments.is_some() {
            Some(PreparedInstrumentSchedules::prepare(
                instrument, context, &sim,
            )?)
        } else {
            None
        };
        let asset_correlation = instrument.revolver_asset_correlation()?;
        Ok(PreparedRun {
            default_model,
            recovery_model: self.config.tree_config.recovery_spec.build()?,
            prepay_model,
            copula_rho,
            factor_kappa,
            factor_phi: (-factor_kappa / 12.0).exp(),
            sim,
            instrument_schedules,
            asset_correlation,
            default_stream_ids,
            recovery_stream_ids,
            mixing_stream_id,
        })
    }

    /// Price the full deal and all tranches through scenario-level waterfalls.
    #[tracing::instrument(
        name = "structured_credit.stochastic.price",
        level = "debug",
        skip(self, instrument, context),
        fields(
            inst_id = %instrument.id.as_str(),
            deal_type = ?instrument.deal_type,
            as_of = %self.config.valuation_date,
            tranche_count = instrument.tranches.tranches.len(),
        ),
        err,
    )]
    pub(crate) fn price(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
    ) -> Result<StochasticPricingResult> {
        let prepared = self.prepare_run(instrument, context)?;
        let StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        } = &self.config.pricing_mode;
        self.price_monte_carlo(instrument, context, *num_paths, *antithetic, &prepared)
    }

    /// Price the deal as an unrounded `f64` mean PV and currency without
    /// minor-unit `Money::new` rounding.
    pub(crate) fn price_raw(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        let prepared = self.prepare_run(instrument, context)?;
        let StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        } = self.config.pricing_mode;
        if num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo pricing requires at least two independent estimators \
                 (pricing_mode.monte_carlo.num_paths); each antithetic pair counts once"
                    .to_string(),
            ));
        }
        let total_paths = num_paths
            .checked_mul(if antithetic { 2 } else { 1 })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Monte Carlo pricing path count overflow".to_string(),
                )
            })?;
        let per_name_simulator = self.per_name_simulator()?;
        let track_option_cost = self.tracks_option_cost(&prepared);
        if !self.has_stochastic_rates()
            && per_name_simulator.is_none()
            && prepared.instrument_schedules.is_none()
        {
            let factors = self.monte_carlo_path_factors(instrument, 0, antithetic)?;
            let shocks = self.path_shocks_from_factors(
                instrument,
                &factors,
                (0, antithetic),
                &prepared,
                None,
            )?;
            let output = self.price_path(
                instrument,
                context,
                &prepared,
                shocks,
                None,
                (0, antithetic, None),
            )?;
            return ScenarioCollector::finalize_constant_raw(instrument, output);
        }
        let mut collector =
            ScenarioCollector::new(instrument, total_paths, antithetic, track_option_cost)?;
        let batch_size = batch_size();
        for start in (0..total_paths).step_by(batch_size) {
            let end = start.saturating_add(batch_size).min(total_paths);
            let outputs =
                finstack_quant_core::parallel::try_map_ordered(start..end, |path_index| {
                    let factors =
                        self.monte_carlo_path_factors(instrument, path_index, antithetic)?;
                    let shocks = self.path_shocks_from_factors(
                        instrument,
                        &factors,
                        (path_index, antithetic),
                        &prepared,
                        None,
                    )?;
                    let per_name_engine = per_name_simulator
                        .as_ref()
                        .map(|sim| self.per_name_engine(sim, path_index, antithetic, &prepared));
                    self.price_path(
                        instrument,
                        context,
                        &prepared,
                        shocks,
                        per_name_engine,
                        (path_index, antithetic, None),
                    )
                })?;
            for output in outputs {
                collector.record_output(output)?;
            }
        }
        collector.finalize_raw()
    }

    /// Price `num_paths` independent estimators, each path drawing its monthly
    /// factors from its own Philox substream inside the (parallel) path loop
    /// so no path's factors outlive its pricing.
    #[tracing::instrument(
        name = "structured_credit.stochastic.price_monte_carlo",
        level = "debug",
        skip(self, instrument, context, prepared),
        fields(
            inst_id = %instrument.id.as_str(),
            as_of = %self.config.valuation_date,
            num_paths = num_paths,
            antithetic = antithetic,
            periods = prepared.sim.periods.len(),
        ),
        err,
    )]
    pub(super) fn price_monte_carlo(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
        num_paths: usize,
        antithetic: bool,
        prepared: &PreparedRun,
    ) -> Result<StochasticPricingResult> {
        if num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo pricing requires at least two independent estimators \
                 (pricing_mode.monte_carlo.num_paths); each antithetic pair counts once"
                    .to_string(),
            ));
        }

        // `num_paths` counts independent estimators; antithetic pairing
        // simulates each estimator as a `(Z, -Z)` pair of adjacent
        // `(2k, 2k+1)` paths.
        let total_paths = num_paths
            .checked_mul(if antithetic { 2 } else { 1 })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Monte Carlo pricing path count overflow".to_string(),
                )
            })?;
        let per_name_simulator = self.per_name_simulator()?;
        let mut recorder = self.recorder(instrument, prepared, total_paths, antithetic)?;
        let track_option_cost = self.tracks_option_cost(prepared);
        let pricing_mode = StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        };
        if !self.has_stochastic_rates()
            && per_name_simulator.is_none()
            && prepared.instrument_schedules.is_none()
            && recorder.is_none()
        {
            // Fully deterministic inputs produce an identical outcome on every
            // path, so evaluate once and finalize exact constant statistics.
            let factors = self.monte_carlo_path_factors(instrument, 0, antithetic)?;
            let shocks = self.path_shocks_from_factors(
                instrument,
                &factors,
                (0, antithetic),
                prepared,
                None,
            )?;
            let output = self.price_path(
                instrument,
                context,
                prepared,
                shocks,
                None,
                (0, antithetic, None),
            )?;
            return ScenarioCollector::finalize_constant(
                instrument,
                output,
                total_paths,
                track_option_cost,
                pricing_mode,
            );
        }
        let mut collector =
            ScenarioCollector::new(instrument, total_paths, antithetic, track_option_cost)?;

        // Prepare the selection before entering Rayon. Workers only receive
        // immutable requests. Only the calling thread publishes diagnostics.
        // Preserve the original path order of Welford and paired reductions.
        let batch_size = batch_size();
        for start in (0..total_paths).step_by(batch_size) {
            let end = start.saturating_add(batch_size).min(total_paths);
            let outputs =
                finstack_quant_core::parallel::try_map_ordered(start..end, |path_index| {
                    let factors =
                        self.monte_carlo_path_factors(instrument, path_index, antithetic)?;
                    let mut selected =
                        recorder
                            .as_ref()
                            .filter(|r| r.includes(path_index))
                            .map(|r| {
                                SelectedScenario::new(
                                    r.request(),
                                    self.config.valuation_date,
                                    path_index,
                                    antithetic,
                                )
                            });
                    let shocks = self.path_shocks_from_factors(
                        instrument,
                        &factors,
                        (path_index, antithetic),
                        prepared,
                        selected.as_mut(),
                    )?;
                    let per_name_engine = per_name_simulator
                        .as_ref()
                        .map(|sim| self.per_name_engine(sim, path_index, antithetic, prepared));
                    self.price_path(
                        instrument,
                        context,
                        prepared,
                        shocks,
                        per_name_engine,
                        (path_index, antithetic, selected),
                    )
                })?;
            for mut output in outputs {
                if let (Some(recorder), Some(path)) = (&mut recorder, output.captured.take()) {
                    recorder.push(*path);
                }
                collector.record_output(output)?;
            }
        }
        let result = collector.finalize(StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        })?;
        if let Some(recorder) = recorder {
            publish(recorder.finish());
        }
        Ok(result)
    }

    /// Evaluate per-independent-group tranche present values for one Monte Carlo
    /// run with matched logical draws (antithetic pairs averaged within each
    /// independent group before returning), used by matched stochastic risk
    /// contrasts (Record 21 item 8).
    pub(crate) fn monte_carlo_group_tranche_pvs(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
        tranche_id: &str,
        num_paths: usize,
        antithetic: bool,
    ) -> Result<Vec<f64>> {
        if num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "matched stochastic contrast requires at least 2 independent groups".into(),
            ));
        }
        let prepared = self.prepare_run(instrument, context)?;
        let total_paths = num_paths
            .checked_mul(if antithetic { 2 } else { 1 })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Monte Carlo pricing path count overflow".to_string(),
                )
            })?;
        let tranche_index = instrument
            .tranches
            .tranches
            .iter()
            .position(|t| t.id.as_str() == tranche_id)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "stochastic contrast unknown tranche '{tranche_id}'"
                ))
            })?;
        let per_name_simulator = self.per_name_simulator()?;
        let path_pvs =
            finstack_quant_core::parallel::try_map_ordered(0..total_paths, |path_index| {
                let factors = self.monte_carlo_path_factors(instrument, path_index, antithetic)?;
                let shocks = self.path_shocks_from_factors(
                    instrument,
                    &factors,
                    (path_index, antithetic),
                    &prepared,
                    None,
                )?;
                let per_name_engine = per_name_simulator
                    .as_ref()
                    .map(|sim| self.per_name_engine(sim, path_index, antithetic, &prepared));
                let output = self.price_path(
                    instrument,
                    context,
                    &prepared,
                    shocks,
                    per_name_engine,
                    (path_index, antithetic, None),
                )?;
                output
                    .tranches
                    .iter()
                    .find(|(idx, _)| *idx == tranche_index)
                    .map(|(_, metrics)| metrics.pv)
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "stochastic contrast omitted tranche '{tranche_id}'"
                        ))
                    })
            })?;

        if antithetic {
            let mut groups = Vec::with_capacity(num_paths);
            for &[a, b] in path_pvs.as_chunks::<2>().0 {
                groups.push(0.5 * (a + b));
            }
            Ok(groups)
        } else {
            Ok(path_pvs)
        }
    }

    /// Whether the run computes explicitly requested draw spread attribution.
    pub(super) fn tracks_option_cost(&self, prepared: &PreparedRun) -> bool {
        self.config.compute_draw_spread_attribution
            && prepared
                .instrument_schedules
                .as_ref()
                .is_some_and(PreparedInstrumentSchedules::has_draw_spread_attribution)
    }

    pub(super) fn has_stochastic_rates(&self) -> bool {
        self.config.tree_config.prepay_spec.is_stochastic()
            || self.config.tree_config.default_spec.is_stochastic()
            || matches!(
                self.config.tree_config.recovery_spec,
                RecoverySpec::LogisticNormal { .. }
            )
    }

    pub(super) fn month_count(&self, instrument: &StructuredCredit) -> usize {
        let periods = self.payment_period_count(instrument);
        let months_per_period = instrument.frequency.months().unwrap_or(1).max(1) as usize;
        periods.saturating_mul(months_per_period).max(1)
    }

    pub(super) fn payment_period_count(&self, instrument: &StructuredCredit) -> usize {
        let months_per_period = instrument.frequency.months().unwrap_or(1).max(1) as usize;
        let base_periods = self
            .config
            .tree_config
            .num_periods
            .saturating_add(months_per_period - 1)
            / months_per_period;
        base_periods.saturating_add(2).max(1)
    }
}
