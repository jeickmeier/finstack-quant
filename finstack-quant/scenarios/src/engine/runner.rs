//! [`ScenarioEngine`] execution driver and statement/market operation runners.

use super::effects::{
    EffectSink, apply_generated_effects, flush_pending_bumps,
    generate_replace_curve_effects_parallel, independent_replace_curve_run_len, process_effects,
    should_parallel_replace_curves,
};
use super::hierarchy::{ExpansionOutcome, expand_hierarchy_operations, verify_active_target};
use super::types::ApplicationResult;
use super::*;
use crate::error::Result;
use crate::spec::{OperationSpec, RateBindingSpec, ScenarioSpec};
use crate::warning::Warning;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::{Date, HolidayCalendar};
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::NodeId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::recalibration::RecalibrationProvider;
use std::sync::Arc;

/// Apply one rate binding, recording a warning instead of a hard error.
///
/// Returns `true` when the binding assigned at least one forecast value, and
/// `false` when it had no forecast period to assign or failed.
pub(super) fn apply_rate_binding(
    binding: &RateBindingSpec,
    model: &mut FinancialModelSpec,
    market: &mut MarketContext,
    calendar: Option<&dyn HolidayCalendar>,
    warnings: &mut Vec<Warning>,
) -> bool {
    match crate::adapters::statements::update_rate_from_binding(binding, model, market, calendar) {
        Ok(0) => {
            warnings.push(Warning::RateBindingNoForecastValues {
                node_id: binding.node_id.as_str().to_string(),
                curve_id: binding.curve_id.as_str().to_string(),
            });
            false
        }
        Ok(_) => true,
        Err(e) => {
            warnings.push(Warning::RateBindingFailed {
                node_id: binding.node_id.as_str().to_string(),
                curve_id: binding.curve_id.as_str().to_string(),
                reason: e.to_string(),
            });
            false
        }
    }
}

/// A statement operation deferred until every market operation has applied.
pub(super) enum StatementOp<'a> {
    /// Percentage forecast adjustment on a statement node.
    ForecastPercent { node_id: &'a NodeId, pct: f64 },
    /// Absolute forecast assignment on a statement node.
    ForecastAssign { node_id: &'a NodeId, value: f64 },
    /// Statement rate binding applied after market shocks.
    RateBinding(&'a RateBindingSpec),
}

impl<'a> StatementOp<'a> {
    fn from_operation(op: &'a OperationSpec) -> Option<Self> {
        match op {
            OperationSpec::StmtForecastPercent { node_id, pct } => {
                Some(Self::ForecastPercent { node_id, pct: *pct })
            }
            OperationSpec::StmtForecastAssign { node_id, value } => Some(Self::ForecastAssign {
                node_id,
                value: *value,
            }),
            OperationSpec::RateBinding { binding } => Some(Self::RateBinding(binding)),
            _ => None,
        }
    }
}

pub(super) fn statement_model<'m>(
    model: &'m mut Option<&mut FinancialModelSpec>,
    operation: &str,
) -> Result<&'m mut FinancialModelSpec> {
    model
        .as_deref_mut()
        .ok_or_else(|| crate::error::Error::MissingStatementModel {
            operation: operation.to_string(),
        })
}

pub(super) fn record_forecast_result(
    result: Result<usize>,
    node_id: &NodeId,
    op: &str,
    applied: &mut usize,
    warnings: &mut Vec<Warning>,
) {
    match result {
        Ok(0) => {}
        Ok(_) => *applied += 1,
        Err(e) => warnings.push(Warning::StatementOpFailed {
            node_id: node_id.as_str().to_string(),
            op: op.to_string(),
            reason: e.to_string(),
        }),
    }
}

/// Fail before any mutation when a statement operation or rate binding has no
/// model, names a model node or curve that does not exist, or a forecast shock
/// has nothing to change.
///
/// Statement and rate-binding operations run after the market is committed,
/// so these lookups are checked up front: a forecast shock or binding on a
/// missing node is [`Error::NodeNotFound`](crate::error::Error::NodeNotFound),
/// and a binding to a curve in neither the discount nor the forward
/// collection is [`Error::MarketDataNotFound`](crate::error::Error::MarketDataNotFound).
/// A forecast shock on a node with no explicit forecast value and no forecast
/// spec is a validation error. Scenario operations never add curves or remove
/// forecast periods, so the opening market and model decide.
fn check_statement_targets(spec: &ScenarioSpec, ctx: &ExecutionContext) -> Result<()> {
    let mut bindings = Vec::new();
    for op in &spec.operations {
        match op {
            OperationSpec::RateBinding { binding } => {
                if ctx.model.is_none() {
                    return Err(crate::error::Error::MissingStatementModel {
                        operation: "statement operation or rate binding".to_string(),
                    });
                }
                if let Some(model) = ctx.model.as_deref()
                    && model.get_node(binding.node_id.as_str()).is_none()
                {
                    return Err(crate::error::Error::NodeNotFound {
                        node_id: binding.node_id.as_str().to_string(),
                    });
                }
                bindings.push(binding);
            }
            OperationSpec::StmtForecastPercent { node_id, .. }
            | OperationSpec::StmtForecastAssign { node_id, .. } => {
                let Some(model) = ctx.model.as_deref() else {
                    return Err(crate::error::Error::MissingStatementModel {
                        operation: "statement operation or rate binding".to_string(),
                    });
                };
                if !crate::adapters::statements::has_forecast_targets(model, node_id.as_str())? {
                    return Err(crate::error::Error::Validation(format!(
                        "Statement node '{node_id}' has no forecast period to shock: it holds no \
                         explicit forecast value and has no forecast spec"
                    )));
                }
            }
            _ => {}
        }
    }
    for binding in bindings {
        let curve_id = binding.curve_id.as_str();
        if let (Err(disc_err), Err(fwd_err)) = (
            ctx.market.get_discount(curve_id),
            ctx.market.get_forward(curve_id),
        ) {
            let mapped = crate::adapters::curves::map_curve_lookup_err(curve_id, disc_err);
            if matches!(mapped, crate::error::Error::Core(_)) {
                return Err(mapped);
            }
            return Err(crate::adapters::curves::map_curve_lookup_err(
                curve_id, fwd_err,
            ));
        }
    }
    Ok(())
}

pub(super) fn par_cds_ids(op: &OperationSpec) -> Option<(&CurveId, Option<&CurveId>)> {
    match op {
        OperationSpec::CurveParallelBp {
            curve_kind: crate::CurveKind::ParCDS,
            curve_id,
            discount_curve_id,
            ..
        }
        | OperationSpec::CurveNodeBp {
            curve_kind: crate::CurveKind::ParCDS,
            curve_id,
            discount_curve_id,
            ..
        } => Some((curve_id, discount_curve_id.as_ref())),
        _ => None,
    }
}

pub(super) fn par_cds_hazard_rolls(
    ops: &[OperationSpec],
    market: &MarketContext,
) -> Result<Vec<(CurveId, CurveId)>> {
    let mut hazard_rolls = Vec::new();
    for op in ops {
        let Some((curve_id, discount_curve_id)) = par_cds_ids(op) else {
            continue;
        };
        if hazard_rolls.iter().any(|(id, _)| id == curve_id) {
            continue;
        }
        let discount_id = crate::adapters::curves::resolve_discount_curve_id(
            market,
            discount_curve_id,
            curve_id,
        )?;
        hazard_rolls.push((curve_id.clone(), discount_id));
    }
    Ok(hazard_rolls)
}

/// Error message for instrument-scoped operations applied without an inventory.
pub(super) const MISSING_INSTRUMENTS: &str = "scenario contains instrument-scoped operations \
    (instrument_price_pct_by_*, instrument_spread_bp_by_*, asset_correlation_pts, \
    structured_credit_assumptions) but no instruments were supplied; supply the instrument \
    inventory or remove those operations";

/// Apply a scenario to owned contexts and return the updated state and report.
///
/// The engine uses its default recalibration provider. For explicit rate
/// bindings, a holiday calendar, or a shared provider, use
/// [`ScenarioEngine::apply`] with a configured engine and execution context.
///
/// # Arguments
///
/// * `scenario` - Validated market, model, or instrument shocks in application order.
/// * `market` - Opening market snapshot, consumed and returned with scenario changes.
/// * `as_of` - Opening valuation date used to resolve tenor and date operations.
/// * `model` - Optional statement forecast model consumed and returned after model shocks.
/// * `instruments` - Optional inventory consumed and returned in input order. Instrument
///   shocks require an inventory. An empty inventory remains distinct from an absent one.
/// * `config` - Numerical and rounding policy stamped into the report. `None` uses
///   [`FinstackConfig::default`].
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
) -> Result<ApplicationResult> {
    let mut context = ExecutionContext {
        market: &mut market,
        model: model.as_mut(),
        instruments: instruments.as_mut(),
        calendar: None,
        as_of,
    };
    let report =
        ScenarioEngine::with_config(config.unwrap_or_default()).apply(scenario, &mut context)?;
    Ok(ApplicationResult {
        market,
        model,
        instruments,
        report,
    })
}

/// Deterministic scenario applicator.
///
/// Owns the active [`FinstackConfig`]
/// (stamped into reports) and the quote-recalibration provider used by
/// solve-to-par ParCDS shocks and hazard time-roll replay. Every constructor
/// attaches a fresh [`CachedRecalibrationProvider`]; callers sharing one cache
/// across an immutable batch replace it with
/// [`with_recalibration_provider`](Self::with_recalibration_provider).
/// All other mutable inputs come from [`ExecutionContext`].
#[derive(Clone)]
pub struct ScenarioEngine {
    /// Active configuration; its rounding mode is stamped into
    /// [`ApplicationReport::meta`].
    config: finstack_quant_core::config::FinstackConfig,
    /// Provider reused across calls belonging to one immutable batch.
    recalibration_provider: Arc<dyn RecalibrationProvider>,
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
    /// Create a scenario engine carrying the caller's active configuration.
    ///
    /// The configuration's rounding mode is stamped into
    /// [`ApplicationReport::meta`]. A fresh [`CachedRecalibrationProvider`]
    /// is attached, so solve-to-par ParCDS shocks and hazard time-roll replay
    /// work without further wiring.
    ///
    /// # Arguments
    ///
    /// * `config` - Active library configuration whose rounding mode is
    ///   recorded in every application report.
    #[must_use]
    pub fn with_config(config: finstack_quant_core::config::FinstackConfig) -> Self {
        Self {
            config,
            recalibration_provider: Arc::new(CachedRecalibrationProvider::default()),
        }
    }

    /// Replace the default quote-recalibration service with one shared across
    /// an immutable scenario batch.
    ///
    /// # Arguments
    ///
    /// * `provider` - Shared service used for subsequent quote-replay
    ///   operations on this engine.
    #[must_use]
    pub fn with_recalibration_provider(mut self, provider: Arc<dyn RecalibrationProvider>) -> Self {
        self.recalibration_provider = provider;
        self
    }

    /// The recalibration provider this engine uses: the default
    /// [`CachedRecalibrationProvider`] or the one attached with
    /// [`with_recalibration_provider`](Self::with_recalibration_provider).
    #[must_use]
    pub fn get_recalibration_provider(&self) -> &Arc<dyn RecalibrationProvider> {
        &self.recalibration_provider
    }

    /// Borrow the engine-owned configuration used for execution and reporting.
    pub(crate) fn get_config(&self) -> &finstack_quant_core::config::FinstackConfig {
        &self.config
    }

    /// Pricing options carrying this engine's configuration and recalibration provider.
    pub(crate) fn pricing_options(&self) -> finstack_quant_valuations::instruments::PricingOptions {
        finstack_quant_valuations::instruments::PricingOptions::default()
            .with_config(&self.config)
            .with_recalibration_provider(Arc::clone(&self.recalibration_provider))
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
    /// The engine does not evaluate the statement model; callers that want
    /// results evaluate the returned model.
    ///
    /// If a [`crate::spec::OperationSpec::TimeRollForward`] sets
    /// `apply_shocks = false`, the engine returns immediately after phase 0 and
    /// does not apply the remaining operations in `spec`.
    /// Advancing calibrated hazard curves requires a recalibration provider;
    /// a missing provider fails before changing the market or valuation date.
    /// A business-day adjustment to the opening date leaves the market unchanged.
    ///
    /// # Atomicity
    ///
    /// A failed application leaves `ctx` unchanged. Hierarchy expansion
    /// (Phase −1), time roll-forward (Phase 0), and market operations (Phase 1)
    /// run against private clones of `ctx.market` and, when `spec` shocks
    /// instruments, of `ctx.instruments`, with a local `as_of`; all three are
    /// committed together once Phase 1 succeeds. Statement operations then run
    /// on the committed market. Their missing prerequisites are rejected before
    /// any phase, and a later calculation failure is reported as a warning and
    /// leaves that node unchanged, so they cannot fail the application.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `spec` contains instrument-scoped
    /// operations (instrument price or spread shocks, asset correlation
    /// shocks, or structured-credit assumption changes) and `ctx.instruments`
    /// is `None`; this check runs
    /// after spec validation and before any mutation. Returns validation
    /// errors for an invalid spec, unsupported operation data, hierarchy
    /// expansion failures, missing or wrong-kind active market objects, or
    /// hierarchy-targeted operations without an attached hierarchy. A
    /// statement operation or rate binding without a model, or a forecast
    /// shock on a node with no explicit forecast value and no forecast spec,
    /// is a validation error before any mutation. A statement operation or
    /// rate binding naming a missing model node returns
    /// `NodeNotFound`, and a rate binding to a missing curve returns
    /// `MarketDataNotFound`, both before any mutation. An equity id or
    /// instrument filter that resolves to nothing is not an error: it is
    /// reported as a `UnresolvedTarget` warning and not counted.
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
        self.apply_inner(spec, ctx, None)
    }

    /// Apply a scenario while projecting pre-roll fixing observations for an
    /// external held instrument (used by horizon analysis without duplicating
    /// `time_roll`'s date resolution, materialization, or error mapping).
    #[tracing::instrument(skip_all, fields(scenario_id = %spec.id))]
    pub(crate) fn apply_with_fixing_instrument(
        &self,
        spec: &ScenarioSpec,
        ctx: &mut ExecutionContext,
        fixing_instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    ) -> Result<ApplicationReport> {
        self.apply_inner(spec, ctx, Some(fixing_instrument))
    }

    fn apply_inner(
        &self,
        spec: &ScenarioSpec,
        ctx: &mut ExecutionContext,
        extra_fixing_instrument: Option<&dyn finstack_quant_valuations::instruments::Instrument>,
    ) -> Result<ApplicationReport> {
        spec.validate()?;
        if spec.mutates_instruments() && ctx.instruments.is_none() {
            return Err(crate::error::Error::Validation(
                MISSING_INSTRUMENTS.to_string(),
            ));
        }
        check_statement_targets(spec, ctx)?;

        let mut applied = 0;
        let mut warnings: Vec<Warning> = Vec::new();
        let initial_as_of = ctx.as_of;
        let mut changes = ScenarioChangeManifest::default();

        let user_operations = spec.operations.len();

        let ExpansionOutcome {
            operations: expanded_ops,
            required_targets,
        } = expand_hierarchy_operations(&spec.operations, ctx.market, spec.resolution_mode)?;
        let expanded_operations = expanded_ops.len();

        let mut candidate_market = ctx.market.clone();
        let mut candidate_instruments: Option<Vec<_>> = ctx
            .instruments
            .as_deref()
            .filter(|_| spec.mutates_instruments())
            .map(|instruments| instruments.iter().map(|inst| inst.clone_box()).collect());
        let time_roll = {
            let mut staged = ExecutionContext {
                market: &mut candidate_market,
                model: ctx.model.as_deref_mut(),
                instruments: match candidate_instruments.as_mut() {
                    Some(candidate) => Some(candidate),
                    None => ctx.instruments.as_deref_mut(),
                },
                calendar: ctx.calendar,
                as_of: ctx.as_of,
            };

            let time_roll = if let Some((period, apply_shocks, roll_mode)) =
                expanded_ops.iter().find_map(|op| match op {
                    OperationSpec::TimeRollForward {
                        period,
                        apply_shocks,
                        roll_mode,
                    } => Some((period, *apply_shocks, *roll_mode)),
                    _ => None,
                }) {
                let _span = tracing::info_span!("phase_0_time_roll", period = %period).entered();
                let credit_ops = if apply_shocks {
                    expanded_ops.as_ref()
                } else {
                    &[]
                };
                let hazard_rolls = par_cds_hazard_rolls(credit_ops, staged.market)?;
                let pricing_options = self.pricing_options();
                let roll_report = crate::adapters::time_roll::apply_time_roll_forward(
                    &mut staged,
                    period,
                    roll_mode,
                    &hazard_rolls,
                    &*self.recalibration_provider,
                    &pricing_options,
                    extra_fixing_instrument,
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
                if !apply_shocks {
                    let committed_as_of = staged.as_of;
                    *ctx.market = candidate_market;
                    ctx.as_of = committed_as_of;
                    return Ok(ApplicationReport {
                        operations_applied: applied,
                        user_operations,
                        expanded_operations,
                        changes,
                        applied_shocks: Vec::new(),
                        warnings,
                        meta: Some(finstack_quant_core::config::results_meta(&self.config)),
                        time_roll: Some(roll_report),
                    });
                }
                Some(roll_report)
            } else {
                None
            };

            let mut pending_bumps: Vec<MarketBump> = Vec::new();
            let mut applied_shocks: Vec<AppliedShock> = Vec::new();

            // Retain each hazard's calibration market lazily only when the scenario
            // actually contains a ParCDS rebuild operation.
            let mut hazard_sources = if expanded_ops.iter().any(|op| par_cds_ids(op).is_some()) {
                let initial_market = Arc::new(staged.market.clone());
                let sources: indexmap::IndexMap<_, _> = staged
                    .market
                    .iter_curves()
                    .filter(|(_, curve)| {
                        matches!(
                            curve,
                            finstack_quant_core::market_data::context::CurveStorage::Hazard(_)
                        )
                    })
                    .map(|(id, _)| (id.clone(), Arc::clone(&initial_market)))
                    .collect();
                Some(sources)
            } else {
                None
            };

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
                let mut idx = 0;
                while idx < expanded_ops.len() {
                    if let OperationSpec::TimeRollForward { .. } = &expanded_ops[idx] {
                        idx += 1;
                        continue;
                    }
                    if StatementOp::from_operation(&expanded_ops[idx]).is_some() {
                        idx += 1;
                        continue;
                    }

                    flush_pending_bumps(sink.pending_bumps, staged.market)?;

                    let env = HazardApplyEnv {
                        provider: &*self.recalibration_provider,
                        source_markets: hazard_sources.as_ref(),
                    };
                    let run_len = independent_replace_curve_run_len(&expanded_ops[idx..]);
                    let run = &expanded_ops[idx..idx + run_len];
                    let parallel_run = should_parallel_replace_curves(run);
                    let check_len = if parallel_run { run_len } else { 1 };
                    for target in required_targets
                        .get(idx..idx + check_len)
                        .into_iter()
                        .flatten()
                        .flatten()
                    {
                        verify_active_target(staged.market, target)?;
                    }
                    let processed = if parallel_run {
                        let batches = generate_replace_curve_effects_parallel(run, &staged, &env)?;
                        for (op, effects) in run.iter().zip(batches) {
                            apply_generated_effects(op, effects, &mut staged, &mut sink)?;
                        }
                        run_len
                    } else {
                        process_effects(&expanded_ops[idx], &mut staged, &env, &mut sink)?;
                        1
                    };
                    if let Some(sources) = hazard_sources.as_mut() {
                        for op in &expanded_ops[idx..idx + processed] {
                            if let Some((curve_id, _)) = par_cds_ids(op) {
                                sources.insert(curve_id.clone(), Arc::new(staged.market.clone()));
                            }
                        }
                    }
                    idx += processed;
                }

                flush_pending_bumps(sink.pending_bumps, staged.market)?;
            }

            let committed_as_of = staged.as_of;
            (time_roll, applied_shocks, committed_as_of)
        };
        let (time_roll, applied_shocks, committed_as_of) = time_roll;
        *ctx.market = candidate_market;
        ctx.as_of = committed_as_of;
        if let (Some(instruments), Some(candidate)) =
            (ctx.instruments.as_deref_mut(), candidate_instruments)
        {
            *instruments = candidate;
        }

        let deferred_stmts: Vec<StatementOp<'_>> = expanded_ops
            .iter()
            .filter_map(StatementOp::from_operation)
            .collect();

        if !deferred_stmts.is_empty() {
            let _span = tracing::info_span!("phase_2_statements").entered();
            let model = statement_model(&mut ctx.model, "statement operation or rate binding")?;
            for statement_op in deferred_stmts {
                match statement_op {
                    StatementOp::RateBinding(binding) => {
                        if apply_rate_binding(
                            binding,
                            model,
                            ctx.market,
                            ctx.calendar,
                            &mut warnings,
                        ) {
                            applied += 1;
                        }
                    }
                    StatementOp::ForecastPercent { node_id, pct } => {
                        record_forecast_result(
                            crate::adapters::statements::apply_forecast_percent(
                                model,
                                node_id.as_str(),
                                pct,
                                ctx.market,
                                ctx.as_of,
                            ),
                            node_id,
                            "forecast_percent",
                            &mut applied,
                            &mut warnings,
                        );
                    }
                    StatementOp::ForecastAssign { node_id, value } => {
                        record_forecast_result(
                            crate::adapters::statements::apply_forecast_assign(
                                model,
                                node_id.as_str(),
                                value,
                            ),
                            node_id,
                            "forecast_assign",
                            &mut applied,
                            &mut warnings,
                        );
                    }
                }
            }
        }

        changes.as_of_changed = ctx.as_of != initial_as_of;
        changes.all_dirty |= changes.as_of_changed;

        Ok(ApplicationReport {
            operations_applied: applied,
            user_operations,
            expanded_operations,
            changes,
            applied_shocks,
            warnings,
            meta: Some(finstack_quant_core::config::results_meta(&self.config)),
            time_roll,
        })
    }
}
