//! Validate the admitted artifact against the scenario and owner states.

use super::snapshot::{
    Admission, PROVIDER, ReplayInputs, Snapshot, declaration_order, invalid, inventory,
    replay_error,
};
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_valuations::instruments::Instrument;

impl Snapshot {
    fn verify_prices(&self) -> crate::Result<()> {
        use crate::{AppliedShockTarget, ScenarioMarketTarget, ShockMagnitude};
        let mut equities = finstack_quant_core::FxHashSet::default();
        let mut latest_fx = true;
        for event in self.report.applied_shocks.iter().rev() {
            match (&event.applies_to, &event.shock) {
                (
                    AppliedShockTarget::Market {
                        target: ScenarioMarketTarget::EquityPrice { spot_id },
                    },
                    ShockMagnitude::Equity(quote),
                ) if equities.insert(spot_id) => {
                    if self.market.prices.get(spot_id.as_str()) != Some(&quote.after) {
                        return Err(invalid(
                            "equity evidence does not end at the published mark",
                        ));
                    }
                }
                (_, ShockMagnitude::Fx(delivery)) => {
                    if delivery.on != self.effective_as_of.0
                        || (latest_fx
                            && self.market.fx.as_ref() != Some(delivery.after_state.as_ref()))
                    {
                        return Err(invalid(
                            "FX evidence disagrees with the effective date or published quotes",
                        ));
                    }
                    latest_fx = false;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn verify_inventory(&self, holdings: &[Box<dyn Instrument>]) -> crate::Result<()> {
        use crate::{AppliedShockTarget, OperationSpec, ShockMagnitude};

        crate::adapters::structured_credit::verify_collateral(holdings, &self.report)?;
        let mut observed = finstack_quant_core::FxHashMap::default();
        // Report validation has checked all operation and shock intervals.
        for action in self.report.actions.iter().rev() {
            let op = &self.scenario.operations[action.operation_index];
            let shocks = &self.report.applied_shocks
                [action.shock_start..action.shock_start + action.shock_count];
            if !op.mutates_instruments() {
                if shocks
                    .iter()
                    .any(|s| matches!(s.applies_to, AppliedShockTarget::Instruments { .. }))
                {
                    return Err(invalid("unexpected inventory shock"));
                }
                continue;
            }
            let [event] = shocks else {
                return Err(invalid("expected one inventory shock"));
            };
            let AppliedShockTarget::Instruments { overrides, .. } = &event.applies_to else {
                return Err(invalid("expected an inventory target"));
            };
            if matches!(op, OperationSpec::StructuredCreditAssumptions { .. }) {
                if !overrides.is_empty()
                    || !matches!(event.shock, ShockMagnitude::CollateralAssumptions { .. })
                {
                    return Err(invalid("invalid collateral evidence"));
                }
                continue;
            }
            if crate::engine::requested_shock(op).as_ref() != Some(&event.shock)
                || overrides.is_empty()
                || event.level_change.is_some()
            {
                return Err(invalid("inconsistent instrument shock"));
            }
            if let OperationSpec::AssetCorrelationPts { instrument_ids, .. } = op {
                let mut slots = finstack_quant_core::FxHashMap::default();
                for (i, holding) in holdings.iter().enumerate() {
                    slots.entry(holding.id()).or_insert_with(Vec::new).push(i);
                }
                let mut rows = overrides.iter();
                for id in instrument_ids {
                    for index in slots
                        .get(id.as_str())
                        .ok_or_else(|| invalid("missing copula target"))?
                    {
                        if rows.next().is_none_or(|row| {
                            row.root_index != *index
                                || row.parameter != crate::InstrumentParameter::DefaultCopula
                                || !row.leg_path.is_empty()
                        }) {
                            return Err(invalid("incorrect copula occurrence"));
                        }
                    }
                }
                if rows.next().is_some() {
                    return Err(invalid("unexpected copula occurrence"));
                }
            } else {
                crate::adapters::instruments::verify_transitions(holdings, op, overrides)?;
            }

            for row in overrides {
                let instrument = holdings
                    .get(row.root_index)
                    .ok_or_else(|| invalid("missing instrument occurrence"))?;
                if instrument.id() != row.root_id {
                    return Err(invalid("incorrect instrument occurrence"));
                }
                let key = (row.root_index, &row.leg_path, row.parameter);
                if let Some(next) = observed.insert(key, row.before) {
                    if next != row.after {
                        return Err(invalid("discontinuous instrument overrides"));
                    }
                } else {
                    self.verify_slot(instrument.as_ref(), row, row.after)?;
                }
            }
        }
        Ok(())
    }

    fn verify_slot(
        &self,
        instrument: &dyn Instrument,
        row: &crate::InstrumentOverrideEffect,
        expected: Option<f64>,
    ) -> crate::Result<()> {
        if instrument.id() != row.root_id {
            return Err(invalid("incorrect instrument occurrence"));
        }
        if row.parameter == crate::InstrumentParameter::DefaultCopula {
            use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;
            let deal = instrument
                .as_any()
                .downcast_ref::<StructuredCredit>()
                .ok_or_else(|| invalid("expected a structured credit deal"))?;
            if !row.leg_path.is_empty()
                || expected.is_none()
                || crate::adapters::structured_credit::active_copula(deal, self.effective_as_of.0)?
                    != expected
            {
                return Err(invalid("invalid copula correlation evidence"));
            }
            return Ok(());
        }
        crate::adapters::instruments::verify_override(instrument, row, expected)
    }

    pub(super) fn verify(
        &self,
        market: &MarketContext,
        holdings: &[Box<dyn Instrument>],
        admission: Admission,
    ) -> crate::Result<()> {
        if self
            .report
            .meta
            .as_ref()
            .and_then(|meta| meta.get_version())
            .is_none()
        {
            return Err(invalid(
                "missing scenario execution metadata or producer version",
            ));
        }
        if self.canonical_version != CANONICAL_VERSION
            || self.specification_id != self.scenario.specification_id()?
            || self.application_id != self.application_identity(&self.report)?
        {
            return Err(invalid(
                "unsupported canonical version or mismatched snapshot identity",
            ));
        }
        if content_hash(&MarketContextState::try_from(market)?)? != content_hash(&self.market)? {
            return Err(invalid("market restoration is not lossless"));
        }
        self.report.validate(&self.scenario)?;
        if let Some(roll) = &self.report.time_roll {
            roll.validate_fixing_cutoff(
                &self.scenario,
                &self.market,
                self.replay.as_ref().map(|inputs| &inputs.market),
            )?;
        }
        self.verify_inventory(holdings)?;
        self.verify_prices()?;
        crate::adapters::basecorr::verify_delivery(market, self.effective_as_of.0, &self.report)?;
        // Conditioning retains the opening hierarchy unchanged, so membership
        // remains verifiable even without an elected executable manifest.
        let expanded = self
            .report
            .verify_hierarchy_selections(&self.scenario, market)?;
        self.report.validate_curve_shocks(&expanded, market)?;
        self.report
            .validate_vol_shocks(market, &self.scenario, self.effective_as_of.0)?;
        if self.effective_as_of.0 != self.report.effective_as_of(self.requested_as_of.0)
            || self.report.time_roll.as_ref().is_some_and(|r| {
                r.old_date != self.requested_as_of.0
                    || r.new_date < r.old_date
                    || r.days != (r.new_date - r.old_date).whole_days()
            })
            || self.report.changes.as_of_changed != (self.requested_as_of != self.effective_as_of)
        {
            return Err(invalid("inconsistent requested or effective date"));
        }
        let count = self.instruments.as_ref().map_or(0, Vec::len);
        if self
            .report
            .changes
            .changed_instrument_indices
            .iter()
            .any(|&i| i >= count)
            || (self.scenario.mutates_instruments() && self.instruments.is_none())
        {
            return Err(invalid("inconsistent inventory occurrences"));
        }
        if let Some(statement) = &self.report.statements {
            let model = self
                .model
                .as_ref()
                .ok_or_else(|| invalid("missing statement model"))?;
            let recovered = statement.verify_inputs(&self.scenario, market, model)?;
            if let Some(inputs) = &self.replay
                && (content_hash(&Some(&recovered))? != content_hash(&inputs.model)?
                    || recovered.node_ids().ne(declaration_order(&inputs.model)))
            {
                return Err(replay_error(
                    "opening statement model disagrees with delivered actions",
                ));
            }
            let run = statement
                .result
                .verified_run_of(model, Some(&statement.config.cutoff))?;
            let result = &statement.result;
            let periods = model.periods.get_periods();
            if result.rollup_provenance.is_some()
                || !result.normalizations.is_empty()
                || result.cells.len() != model.node_count()
                || result.node_value_types.len() != model.node_count()
                || model.nodes.iter().any(|(node, spec)| {
                    use finstack_quant_statements::types::NodeValueType;
                    let unit = spec.value_type.unwrap_or(NodeValueType::Scalar);
                    let currency = match unit {
                        NodeValueType::Monetary { currency } => Some(currency),
                        NodeValueType::Scalar => None,
                    };
                    result.node_value_types.get(node.as_str()) != Some(&unit)
                        || result.cells.get(node.as_str()).is_none_or(|cells| {
                            cells.len() != periods.len()
                                || periods.iter().any(|p| {
                                    cells.get(&p.get_id()).is_none_or(|cell| {
                                        cell.value.is_some_and(|v| {
                                            cell.source.is_none() || v.currency() != currency
                                        })
                                    })
                                })
                        })
                })
                || run.valuation_date != Some(self.effective_as_of.0)
                || run.market_content_hash != Some(content_hash(&self.market)?)
                || statement.result.check_report.is_some() != statement.config.checks.is_some()
            {
                return Err(invalid("inconsistent statement evaluation provenance"));
            }
        }
        if self.replay_id != self.replay_identity()? {
            return Err(replay_error("missing or mismatched opening inputs"));
        }
        if let Some(inputs) = &self.replay {
            if inputs
                .options
                .replay_build_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty() || id != id.trim())
                || inputs.package_version.trim().is_empty()
                || inputs.target.trim().is_empty()
                || inputs.provider != PROVIDER
                || inputs.instruments.as_ref().map(Vec::len)
                    != self.instruments.as_ref().map(Vec::len)
                || inputs.model.is_some() != self.model.is_some()
            {
                return Err(replay_error("incomplete build or opening-state evidence"));
            }
            if let Some(roll_calendar) = self
                .report
                .time_roll
                .as_ref()
                .and_then(|roll| roll.calendar_id.as_deref())
                && inputs
                    .options
                    .calendar_id
                    .as_deref()
                    .map(finstack_quant_core::dates::canonical_calendar_id)
                    .transpose()
                    .map_err(replay_error)?
                    .as_deref()
                    != Some(roll_calendar)
            {
                return Err(replay_error("roll calendar differs from elected calendar"));
            }
            if crate::engine::statements_active(
                &self.scenario.operations,
                inputs.options.statements.as_ref(),
            ) != self.report.statements.is_some()
            {
                return Err(replay_error("missing or unexpected statement delivery"));
            }
            if self.report.statements.is_none()
                && (content_hash(&inputs.model)? != content_hash(&self.model)?
                    || declaration_order(&inputs.model) != declaration_order(&self.model))
            {
                return Err(replay_error(
                    "statement state changed without recorded actions",
                ));
            }
            if let Some(statement) = &self.report.statements
                && content_hash(&inputs.options.statements)?
                    != content_hash(&Some(&statement.config))?
            {
                return Err(replay_error(
                    "statement elections disagree with the applied result",
                ));
            }
            let opening = MarketContext::try_from(inputs.market.clone()).map_err(replay_error)?;
            if content_hash(&MarketContextState::try_from(&opening)?)?
                != content_hash(&inputs.market)?
            {
                return Err(replay_error("opening market restoration is not lossless"));
            }
            // Selection was checked against the restored tree above. No
            // scenario action may alter even an unselected tag or branch.
            if opening.hierarchy() != market.hierarchy() {
                return Err(replay_error("market hierarchy changed during application"));
            }
            self.verify_manifest(inputs, &opening, market, holdings, &expanded, admission)?;
        }
        Ok(())
    }

    /// Rebuild the invalidation scope from the complete captured inputs,
    /// including untouched inventory entries that must remain identical.
    fn verify_manifest(
        &self,
        inputs: &ReplayInputs,
        opening: &MarketContext,
        closing: &MarketContext,
        holdings: &[Box<dyn Instrument>],
        expanded: &[crate::OperationSpec],
        admission: Admission,
    ) -> crate::Result<()> {
        use crate::{AppliedShockTarget, ScenarioChangeManifest, ShockMagnitude};
        let mut before = inventory(inputs.instruments.clone()).map_err(replay_error)?;
        let mut manifest = ScenarioChangeManifest {
            as_of_changed: self.requested_as_of != self.effective_as_of,
            ..Default::default()
        };
        for event in &self.report.applied_shocks {
            let AppliedShockTarget::Market { target } = &event.applies_to else {
                continue;
            };
            if matches!(&event.shock, ShockMagnitude::BaseCorrelation { levels, .. }
                if levels.iter().all(|level| level.before.to_bits() == level.after.to_bits()))
            {
                continue;
            }
            manifest.record_market_target(target.clone());
        }
        manifest
            .reconcile(
                opening,
                closing,
                &self.report.applied_shocks,
                self.report.statements.as_ref(),
            )
            .map_err(replay_error)?;
        if let Some(instruments) = &before {
            manifest.changed_instrument_indices = (0..instruments.len()).collect();
            manifest
                .reconcile_inventory(instruments, holdings)
                .map_err(replay_error)?;
        }
        self.verify_transitions(opening, before.as_mut(), expanded, inputs, admission)
            .map_err(replay_error)?;
        if self.report.changes != manifest {
            return Err(replay_error(
                "invalidation scope disagrees with the opening and final states",
            ));
        }
        Ok(())
    }

    /// Start with the complete frozen input, including data outside the
    /// report's target list. Reconstruct every permitted change in place.
    /// Owner-verified curve and hazard deliveries avoid repeating any fit.
    fn verify_transitions(
        &self,
        opening: &MarketContext,
        instruments: Option<&mut Vec<Box<dyn Instrument>>>,
        expanded: &[crate::OperationSpec],
        inputs: &ReplayInputs,
        admission: Admission,
    ) -> crate::Result<()> {
        use finstack_quant_valuations::instruments::json_loader::instrument_envelopes;
        let mut expected = opening.clone();
        if let Some(roll) = &self.report.time_roll
            && roll.old_date != roll.new_date
        {
            let policy = expanded
                .iter()
                .find_map(|op| match op {
                    crate::OperationSpec::TimeRollForward { policy, .. } => Some(policy),
                    _ => None,
                })
                .ok_or_else(|| replay_error("missing roll operation"))?;
            expected = crate::adapters::time_roll::condition_market(
                opening,
                instruments
                    .as_ref()
                    .map_or(&[][..], |items| items.as_slice()),
                None,
                roll.old_date,
                roll.new_date,
                policy,
            )?;
            for delivery in &roll.hazard_replays {
                let source = opening.get_hazard(&delivery.election.hazard_id)?;
                if content_hash(source.as_ref())? != content_hash(&delivery.source)? {
                    return Err(replay_error(
                        "hazard roll source differs from frozen opening",
                    ));
                }
                finstack_quant_calibration::recalibration::verify_hazard_source(
                    &source,
                    &delivery.election.discount_curve_id,
                    opening,
                )?;
                expected.insert_mut(delivery.replayed.clone())?;
            }
            // Carry belongs to the rolled market and original holdings,
            // before any later shock. The producer already measured these
            // rows. Only an external reader needs to corroborate them.
            if policy.carry
                && admission == Admission::Restoration
                && self.matches_runtime(inputs)?
            {
                let slots = instruments
                    .as_ref()
                    .ok_or_else(|| replay_error("missing carry inventory"))?;
                roll.verify_carry(slots, opening, &expected, policy, &inputs.config)?;
            }
        }
        let mut context = crate::ExecutionContext {
            market: &mut expected,
            model: None,
            instruments,
            calendar: None,
            as_of: self.effective_as_of.0,
        };
        crate::engine::verify_market_actions(opening, &mut context, expanded, &self.report)?;
        if let Some(items) = context.instruments {
            let observed = instrument_envelopes(items).map_err(replay_error)?;
            if content_hash(&Some(observed))? != content_hash(&self.instruments)? {
                return Err(replay_error(
                    "inventory differs outside authorized transitions",
                ));
            }
        }
        let state = MarketContextState::try_from(&expected)?;
        if content_hash(&state)? != content_hash(&self.market)? {
            return Err(replay_error(
                "market differs outside authorized transitions",
            ));
        }
        Ok(())
    }
}
