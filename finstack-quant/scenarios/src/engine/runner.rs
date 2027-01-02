//! [`ScenarioEngine`] execution driver.

use super::effects::{EffectSink, flush_pending_bumps, process_effects};
use super::hierarchy::{ExpansionOutcome, expand_hierarchy_operations, verify_active_target};
use super::statements::{apply_statement_operations, prepare_statement_model};
use crate::adapters::curves::{HazardApplyEnv, hazard_refit_id};
use crate::context::ExecutionContext;
use crate::error::Result;
use crate::report::actions::{ActionPhase, ActionReport};
use crate::report::application::ApplicationReport;
use crate::report::changes::{AppliedShock, ScenarioChangeManifest};
use crate::report::curves::{curve_delivery, curve_snapshot};
use crate::report::envelope::ApplicationResult;
use crate::spec::{OperationSpec, ScenarioSpec};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::recalibration::RecalibrationProvider;
use std::sync::Arc;

/// Error message for instrument-scoped operations applied without an inventory.
const MISSING_INSTRUMENTS: &str = "scenario contains instrument-scoped operations \
    (instrument_price_pct_by_*, instrument_spread_bp_by_*, asset_correlation_pts, \
    structured_credit_assumptions) but no instruments were supplied; supply the instrument \
    inventory or remove those operations";

/// Apply a scenario to owned contexts and return the updated state and report.
///
/// The result is admitted through the complete wire contract before return.
/// For custom, non-serializable instruments use [`ScenarioEngine::apply`].
/// The owned route uses the built-in recalibration provider and can retain
/// executable inputs by explicit election in [`crate::ScenarioOptions`].
///
/// # Arguments
///
/// * `scenario` - Validated market, model, or instrument shocks in application order.
/// * `market` - Opening market snapshot, consumed and returned with scenario changes.
/// * `as_of` - Opening valuation date used to resolve tenor and date operations.
/// * `model` - Optional statement forecast model consumed and returned after model shocks.
/// * `instruments` - Optional inventory consumed and returned in input order. Instrument
///   shocks require an inventory. An empty inventory remains distinct from an absent one.
/// * `config` - Caller configuration for scenario workflows. `None` uses
///   [`FinstackConfig::default`].
/// * `options` - Calendar, statement and replay elections. A statement action requires an explicit cutoff.
///
/// # Errors
///
/// Propagates scenario validation, missing data, or recalibration errors from
/// [`ScenarioEngine::apply`].
pub fn apply_scenario(
    scenario: &ScenarioSpec,
    mut market: MarketContext,
    as_of: Date,
    mut model: Option<FinancialModelSpec>,
    mut instruments: Option<Vec<Box<dyn Instrument>>>,
    config: Option<FinstackConfig>,
    options: Option<crate::ScenarioOptions>,
) -> Result<ApplicationResult> {
    scenario.validate()?;
    let config = config.unwrap_or_default();
    let options = options.unwrap_or_default();
    let replay = crate::report::envelope::ReplayInputs::capture(
        &options,
        &config,
        &mut market,
        model.as_ref(),
        instruments.as_deref(),
    )?;
    let mut context = ExecutionContext {
        market: &mut market,
        model: model.as_mut(),
        instruments: instruments.as_mut(),
        calendar: options
            .calendar_id
            .as_deref()
            .map(finstack_quant_core::dates::calendar_by_id_strict)
            .transpose()?,
        as_of,
    };
    let mut engine = ScenarioEngine::with_config(config);
    engine.statements = options.statements;
    let report = engine.apply(scenario, &mut context)?;
    ApplicationResult::admit(scenario, as_of, market, model, instruments, report, replay)
}

/// A requote establishes a new calibration source at the horizon. Other
/// operations use the frozen opening until a successful refit replaces it.
/// Reconstruct exactly the same per-curve authority when loading an archive.
pub(super) fn hazard_sources(
    ops: &[OperationSpec],
    opening: &MarketContext,
    staged: &MarketContext,
    time_roll: Option<&crate::RollForwardReport>,
) -> indexmap::IndexMap<finstack_quant_core::types::CurveId, Arc<MarketContext>> {
    let mut sources = indexmap::IndexMap::new();
    if ops.iter().any(|op| hazard_refit_id(op).is_some()) {
        let opening = Arc::new(opening.clone());
        let requoted = time_roll
            .filter(|roll| !roll.hazard_replays.is_empty())
            .map(|roll| (&roll.hazard_replays, Arc::new(staged.clone())));
        for id in ops.iter().filter_map(hazard_refit_id) {
            let source = match &requoted {
                Some((rows, market)) if rows.iter().any(|row| &row.election.hazard_id == id) => {
                    market
                }
                _ => &opening,
            };
            sources.insert(id.clone(), Arc::clone(source));
        }
    }
    sources
}

/// Deterministic scenario applicator.
///
/// Holds the pricing configuration and a factory for isolated request caches.
/// Every application constructs its own recalibration provider.
#[derive(Clone)]
pub struct ScenarioEngine {
    carry_positions: Option<Vec<crate::CarryPosition>>,
    statements: Option<crate::StatementConfig>,
    /// Caller configuration forwarded to pricing workflows.
    config: finstack_quant_core::config::FinstackConfig,
    recalibration_factory: fn() -> Arc<dyn RecalibrationProvider>,
}

impl Default for ScenarioEngine {
    fn default() -> Self {
        Self::with_config(finstack_quant_core::config::FinstackConfig::default())
    }
}

impl std::fmt::Debug for ScenarioEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ScenarioEngine")
            .field("config", &self.config)
            .finish()
    }
}

impl ScenarioEngine {
    /// Bind portfolio holding identities and signed multipliers to carry slots.
    ///
    /// # Arguments
    ///
    /// * `positions` - Portfolio-owner sizing in inventory order, one entry per
    ///   contract. Without this binding each slot represents one embedded deal.
    #[must_use]
    pub fn with_carry_positions(mut self, positions: Vec<crate::CarryPosition>) -> Self {
        self.carry_positions = Some(positions);
        self
    }

    /// Configure ordered rate assignments and the single final statement evaluation.
    ///
    /// # Arguments
    ///
    /// * `statements` - Explicit cutoff, bindings and optional checks reused
    ///   unchanged across this engine's applications.
    #[must_use]
    pub fn with_statements(mut self, statements: crate::StatementConfig) -> Self {
        self.statements = Some(statements);
        self
    }

    /// Create a scenario engine carrying the caller's active configuration.
    ///
    /// A fresh [`CachedRecalibrationProvider`]
    /// is attached, so solve-to-par ParCDS shocks and hazard time-roll replay
    /// work without further wiring.
    ///
    /// # Arguments
    ///
    /// * `config` - Requested library controls for pricing.
    #[must_use]
    pub fn with_config(config: finstack_quant_core::config::FinstackConfig) -> Self {
        Self {
            carry_positions: None,
            statements: None,
            config,
            recalibration_factory: || Arc::new(CachedRecalibrationProvider::default()),
        }
    }

    /// Choose a provider constructor for each independent application.
    ///
    /// # Arguments
    ///
    /// * `factory` - Builds a fresh provider with private financial caches.
    ///   Each instance must key replay by the immutable source and target states.
    #[must_use]
    pub fn with_recalibration_factory(
        mut self,
        factory: fn() -> Arc<dyn RecalibrationProvider>,
    ) -> Self {
        self.recalibration_factory = factory;
        self
    }

    /// Borrow the engine-owned configuration used for execution and reporting.
    pub(crate) fn get_config(&self) -> &finstack_quant_core::config::FinstackConfig {
        &self.config
    }

    /// Pricing options carrying this engine's configuration and recalibration provider.
    pub(crate) fn pricing_options(&self) -> finstack_quant_valuations::instruments::PricingOptions {
        finstack_quant_valuations::instruments::PricingOptions::default()
            .with_config(&self.config)
            .with_recalibration_provider((self.recalibration_factory)())
    }

    /// Apply a scenario specification to the execution context.
    ///
    /// Operations are applied in this order:
    /// 0. Time roll-forward, if present
    /// 1. Market data (FX, equities, vol surfaces, curves, base correlation,
    ///    instrument shocks), in operation order. Pending [`MarketBump`]s are
    ///    flushed before every operation, so each operation sees the market
    ///    left by the previous one; only the bumps one operation emits are
    ///    applied together.
    /// 2. Statement operations in operation order: forecast adjustments and
    ///    `RateBinding` operations
    ///
    /// Configured bindings precede inline statement operations. The resulting
    /// inputs are evaluated once. A roll-only request ends before this phase.
    ///
    /// # Atomicity
    ///
    /// Market, date, affected inventory and statement inputs are staged
    /// privately. Only a complete checked report publishes those states.
    /// Optional carry failures remain visible in the roll report.
    ///
    /// # Errors
    ///
    /// Rejects invalid specifications, missing prerequisites and failed
    /// required actions in phase order. A failed run leaves the caller's
    /// original state intact.
    ///
    /// # Arguments
    ///
    /// * `spec` - Scenario operations to apply, including hierarchy targets.
    /// * `ctx` - Mutable market, optional statements, instruments, and as-of date.
    #[tracing::instrument(skip_all, fields(scenario_id = %spec.id))]
    pub fn apply(
        &self,
        spec: &ScenarioSpec,
        ctx: &mut ExecutionContext,
    ) -> Result<ApplicationReport> {
        self.apply_inner(spec, ctx, None, false)
            .map(|(report, _)| report)
    }

    /// Apply the scenario and retain the actual market immediately after its
    /// roll and before shocks. Without a roll, return no intermediate market.
    ///
    /// # Arguments
    ///
    /// * `spec` - Ordered scenario actions and roll elections.
    /// * `ctx` - Opening state to replace with the shocked state on success.
    /// * `fixing_instrument` - External held deal that requires projected
    ///   fixings, or `None` when all positions are in the context inventory.
    ///
    /// # Errors
    ///
    /// Propagates the same validation, market and pricing failures as [`Self::apply`].
    #[tracing::instrument(skip_all, fields(scenario_id = %spec.id))]
    pub fn apply_for_attribution(
        &self,
        spec: &ScenarioSpec,
        ctx: &mut ExecutionContext,
        fixing_instrument: Option<&dyn finstack_quant_valuations::instruments::Instrument>,
    ) -> Result<(ApplicationReport, Option<MarketContext>)> {
        self.apply_inner(spec, ctx, fixing_instrument, true)
    }

    fn apply_inner(
        &self,
        spec: &ScenarioSpec,
        ctx: &mut ExecutionContext,
        extra_fixing_instrument: Option<&dyn finstack_quant_valuations::instruments::Instrument>,
        capture_roll: bool,
    ) -> Result<(ApplicationReport, Option<MarketContext>)> {
        spec.validate()?;
        if let Some(positions) = &self.carry_positions {
            let inventory = ctx.instruments.as_deref().ok_or_else(|| {
                crate::Error::Validation("carry position sizing requires inventory".into())
            })?;
            let mut ids = std::collections::HashSet::new();
            if positions.len() != inventory.len()
                || positions
                    .iter()
                    .zip(inventory)
                    .any(|(position, instrument)| {
                        position.position_id.trim().is_empty()
                            || !ids.insert(&position.position_id)
                            || position.instrument_id != instrument.id()
                    })
            {
                return Err(crate::Error::Validation(
                    "carry sizing does not match inventory".into(),
                ));
            }
        }
        if spec.mutates_instruments() && ctx.instruments.is_none() {
            return Err(crate::error::Error::Validation(
                MISSING_INSTRUMENTS.to_string(),
            ));
        }
        let roll_only = matches!(
            spec.operations.as_slice(),
            [OperationSpec::TimeRollForward {
                apply_shocks: false,
                ..
            }]
        );
        let mut candidate_model = if roll_only {
            None
        } else {
            prepare_statement_model(spec, ctx, self.statements.as_ref())?
        };
        let provider = (self.recalibration_factory)();
        let mut actions = Vec::new();

        let mut applied = 0;
        let mut warnings: Vec<Warning> = Vec::new();
        let initial_as_of = ctx.as_of;
        let mut changes = ScenarioChangeManifest::default();

        let user_operations = spec.operations.len();

        let ExpansionOutcome {
            operations: expanded_ops,
            required_targets,
            authored_indices,
            hierarchy_selections,
        } = expand_hierarchy_operations(&spec.operations, ctx.market, spec.resolution_mode)?;
        let expanded_operations = expanded_ops.len();

        let mut horizon_roll = None;
        let mut candidate_market = ctx.market.clone();
        let mut candidate_instruments: Option<Vec<_>> = ctx
            .instruments
            .as_deref()
            .filter(|_| spec.mutates_instruments())
            .map(|instruments| instruments.iter().map(|inst| inst.clone_box()).collect());
        let (time_roll, applied_shocks, committed_as_of, statements) = {
            let mut staged = ExecutionContext {
                market: &mut candidate_market,
                model: candidate_model.as_mut(),
                instruments: match candidate_instruments.as_mut() {
                    Some(candidate) => Some(candidate),
                    None => ctx.instruments.as_deref_mut(),
                },
                calendar: ctx.calendar,
                as_of: ctx.as_of,
            };

            let time_roll = if let Some((idx, period, roll_mode, policy)) = expanded_ops
                .iter()
                .enumerate()
                .find_map(|(idx, op)| match op {
                    OperationSpec::TimeRollForward {
                        period,
                        roll_mode,
                        policy,
                        ..
                    } => Some((idx, period, *roll_mode, policy)),
                    _ => None,
                }) {
                let _span = tracing::info_span!("phase_0_time_roll", period = %period).entered();
                let roll_report = crate::adapters::time_roll::apply_time_roll_forward(
                    &mut staged,
                    crate::adapters::time_roll::RollInputs {
                        period,
                        mode: roll_mode,
                        policy,
                        provider: provider.as_ref(),
                        pricing_options: &self.pricing_options(),
                        closing_options: &|| self.pricing_options(),
                        extra_fixing_instrument,
                        positions: self.carry_positions.as_deref(),
                    },
                )?;
                applied += 1;
                for (instrument_id, reason) in &roll_report.failed_instruments {
                    warnings.push(Warning::TimeRollInstrumentFailed {
                        instrument_id: instrument_id.clone(),
                        reason: reason.clone(),
                    });
                }
                changes.as_of_changed = staged.as_of != initial_as_of;
                changes.all_dirty |= changes.as_of_changed;
                actions.push(ActionReport {
                    operation_index: authored_indices[idx],
                    phase: ActionPhase::Roll,
                    shock_start: 0,
                    shock_count: 0,
                    changed_effects: usize::from(changes.as_of_changed),
                    curve: None,
                });
                // Horizon attribution must use this exact unshocked market,
                // including its vintage, volatility clocks and credit elections.
                if capture_roll {
                    horizon_roll = Some(staged.market.clone());
                }
                Some(roll_report)
            } else {
                None
            };

            let mut pending_bumps: Vec<MarketBump> = Vec::new();
            let mut applied_shocks: Vec<AppliedShock> = Vec::new();

            let mut hazard_sources =
                hazard_sources(&expanded_ops, ctx.market, staged.market, time_roll.as_ref());

            {
                let _span =
                    tracing::info_span!("phase_1_market", ops = expanded_operations).entered();
                let mut sink = EffectSink {
                    pending_bumps: &mut pending_bumps,
                    warnings: &mut warnings,
                    applied: &mut applied,
                    changes: &mut changes,
                    applied_shocks: &mut applied_shocks,
                };
                for (idx, op) in expanded_ops.iter().enumerate() {
                    if matches!(op, OperationSpec::TimeRollForward { .. }) || op.is_statement() {
                        continue;
                    }
                    if let Some(Some(target)) = required_targets.get(idx) {
                        verify_active_target(staged.market, target)?;
                    }
                    let env = HazardApplyEnv {
                        provider: provider.as_ref(),
                        source_market: hazard_refit_id(op).and_then(|id| hazard_sources.get(id)),
                    };
                    let shock_start = sink.applied_shocks.len();
                    let before = curve_snapshot(op, staged.market)?;
                    process_effects(op, &mut staged, &env, &mut sink)?;
                    flush_pending_bumps(sink.pending_bumps, staged.market)?;
                    let curve = curve_delivery(before, op, staged.market)?;
                    let shocks = &sink.applied_shocks[shock_start..];
                    actions.push(ActionReport::market(
                        authored_indices[idx],
                        shock_start,
                        shocks,
                        curve,
                    )?);
                    if let Some(curve_id) = hazard_refit_id(op) {
                        hazard_sources.insert(curve_id.clone(), Arc::new(staged.market.clone()));
                    }
                }
            }
            let statements = if roll_only {
                None
            } else {
                apply_statement_operations(&spec.operations, &mut staged, self.statements.as_ref())?
            };
            if let Some(report) = &statements {
                for action in &report.actions {
                    if !action.configured {
                        actions.push(ActionReport::statement(action, applied_shocks.len()));
                        applied += 1;
                    }
                }
            }
            (time_roll, applied_shocks, staged.as_of, statements)
        };
        changes.reconcile(
            ctx.market,
            &candidate_market,
            &applied_shocks,
            statements.as_ref(),
        )?;
        if let (Some(original), Some(candidate)) =
            (ctx.instruments.as_deref(), candidate_instruments.as_deref())
        {
            changes.reconcile_inventory(original, candidate)?;
        }
        let changed_actions = actions.iter().filter(|a| a.changed_effects != 0).count();
        let report = ApplicationReport {
            scenario_id: spec.id.clone(),
            operations_applied: applied,
            user_operations,
            expanded_operations,
            changed_actions,
            unchanged_actions: actions.len() - changed_actions,
            changed_effects: actions.iter().map(|a| a.changed_effects).sum(),
            actions,
            statements,
            template_lineage: spec.template_lineage.clone(),
            hierarchy_selections,
            changes,
            applied_shocks,
            warnings,
            meta: Some(finstack_quant_core::config::results_meta()),
            time_roll,
        };
        report.validate(spec)?;
        *ctx.market = candidate_market;
        ctx.as_of = committed_as_of;
        if let (Some(instruments), Some(candidate)) =
            (ctx.instruments.as_deref_mut(), candidate_instruments)
        {
            *instruments = candidate;
        }
        if report.statements.is_some()
            && let (Some(model), Some(candidate)) = (ctx.model.as_deref_mut(), candidate_model)
        {
            *model = candidate;
        }
        Ok((report, horizon_roll))
    }
}
