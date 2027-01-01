use super::{
    DealAccruals, StructuredCredit, TrancheAccrualPeriod, TrancheCashflows, TrancheSeniority,
};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricSeed};

impl CashflowScheduleSource for StructuredCredit {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        let current_face = self.tranches.tranches.iter().try_fold(
            Money::from((0_i64, self.tranches.currency())),
            |acc, tranche| acc.checked_add(tranche.current_balance),
        )?;
        Ok(Some(current_face))
    }

    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let mut tranches = self.run_simulation(context, as_of)?.tranches;
        let detailed_flows = self
            .tranches
            .tranches
            .iter()
            .filter_map(|tranche| tranches.remove(tranche.id.as_str()))
            .flat_map(|result| result.detailed_flows)
            .collect();
        let projected_fixings = self.collect_projected_fixings(context, as_of)?;
        self.projected_schedule(detailed_flows, projected_fixings)
    }
}

impl StructuredCredit {
    /// Collect raw projected benchmark fixings across hedge swaps, instrument
    /// collateral, floating pool assets/reinvestment terms, and floating debt
    /// tranches without altering `SimulationRun`'s wire schema.
    pub(crate) fn collect_projected_fixings(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        use crate::structured_credit::pricing::simulation_engine::period_helpers::{
            collateral_reset, project_term_index,
        };
        use finstack_quant_cashflows::fixings::ProjectedFixing;
        use finstack_quant_core::dates::DayCount;
        use std::collections::BTreeSet;

        let resolved = self.resolved_for_pricing()?;
        let Some(prepared) =
            crate::structured_credit::pricing::simulation_engine::prepare_deal_simulation(
                &resolved, as_of,
            )?
        else {
            return Ok(Vec::new());
        };

        let mut observations: Vec<ProjectedFixing> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut push_unique = |obs: ProjectedFixing| {
            let key = (
                obs.index_id().to_owned(),
                obs.date(),
                obs.as_of(),
                obs.source().to_owned(),
                obs.value().to_bits(),
            );
            if seen.insert(key) {
                observations.push(obs);
            }
        };

        // 1. Hedge swap schedules (canonical RateSpec/CashFlowSchedule).
        for hedge in &resolved.hedge_swaps {
            let schedule = hedge.swap.raw_cashflow_schedule(context, as_of)?;
            for pf in schedule.get_meta().projected_fixings.iter().cloned() {
                push_unique(pf);
            }
        }

        // 2. Instrument collateral schedules (canonical RateSpec/CashFlowSchedule).
        if let Some(collateral) = &resolved.pool.instruments {
            for bond in &collateral.bonds {
                let schedule = bond.raw_cashflow_schedule(context, as_of)?;
                for pf in schedule.get_meta().projected_fixings.iter().cloned() {
                    push_unique(pf);
                }
            }
            for loan in &collateral.term_loans {
                let schedule = loan.raw_cashflow_schedule(context, as_of)?;
                for pf in schedule.get_meta().projected_fixings.iter().cloned() {
                    push_unique(pf);
                }
            }
            for revolver in &collateral.revolvers {
                let schedule = revolver.raw_cashflow_schedule(context, as_of)?;
                for pf in schedule.get_meta().projected_fixings.iter().cloned() {
                    push_unique(pf);
                }
            }
        }

        // 3. Floating debt tranches (canonical RateSpec). Disagreeing canonical
        //    values are still forwarded so `fill_crossed_fixings` fails closed.
        for tranche in &resolved.tranches.tranches {
            if tranche.seniority == TrancheSeniority::Equity {
                continue;
            }
            for period in &prepared.periods {
                if let Some(request) = tranche.term_request(
                    period.get_accrual_start(),
                    period.get_accrual_end(),
                    as_of,
                    Some(context),
                )? && let Some(pf) = tranche.coupon.projected_fixing(request)?
                {
                    push_unique(pf);
                }
            }
        }

        let canonical_keys: BTreeSet<(String, Date)> = observations
            .iter()
            .map(|pf| (pf.index_id().to_owned(), pf.date()))
            .collect();

        // 4. Floating pool assets and reinvestment assumptions (unadjusted pool
        //    proxy). Only emit dates not already covered by canonical sources.
        let mut pool_term_keys: BTreeSet<(String, Date)> = BTreeSet::new();
        let mut pool_specs: Vec<(&str, DayCount, i32)> = resolved
            .pool
            .assets
            .iter()
            .filter_map(|asset| {
                let fwd_id = asset.forward_curve_id.as_deref()?;
                let lag = asset.reset_lag_days?;
                Some((fwd_id, asset.day_count, lag))
            })
            .collect();
        if let Some(reinv) = resolved
            .pool
            .reinvestment_period
            .as_ref()
            .and_then(|r| r.assumptions.as_ref())
            && let Some(fwd_id) = reinv.forward_curve_id.as_deref()
            && let Some(lag) = reinv.reset_lag_days
        {
            pool_specs.push((fwd_id, DayCount::Act360, lag));
        }
        for (fwd_id, day_count, reset_lag_days) in pool_specs {
            let fwd = context.get_forward(fwd_id)?;
            let series_id = fwd_id.to_owned();
            for period in &prepared.periods {
                let (fixing_date, published) = collateral_reset(
                    fwd_id,
                    context,
                    period.get_accrual_start(),
                    reset_lag_days,
                    as_of,
                )?;
                if published {
                    continue;
                }
                let key = (series_id.clone(), fixing_date);
                if canonical_keys.contains(&key) || !pool_term_keys.insert(key) {
                    continue;
                }
                let rate = project_term_index(
                    fwd.as_ref(),
                    fixing_date,
                    period.get_accrual_start(),
                    day_count,
                )?;
                observations.push(ProjectedFixing::new(
                    fwd_id,
                    fixing_date,
                    rate,
                    as_of,
                    fwd.id().as_str(),
                )?);
            }
        }

        Ok(observations)
    }

    /// Projected deal schedule from the detailed flows of one deterministic
    /// simulation run, in tranche iteration order.
    fn projected_schedule(
        &self,
        detailed_flows: Vec<CashFlow>,
        projected_fixings: Vec<finstack_quant_cashflows::fixings::ProjectedFixing>,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            detailed_flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta {
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                projected_fixings,
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
    }

    /// Deal NPV from one deterministic simulation run, plus that run's flows
    /// for metric evaluation.
    ///
    /// The value is the one [`Instrument::base_value`] computes (the same
    /// discounting of the same public schedule), so a registry valuation that
    /// prices through here and seeds its metric context with the returned
    /// [`SimulationMetricSeed`] runs the waterfall once.
    pub(crate) fn price_with_seed(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(Money, SimulationMetricSeed)> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let run = self.run_simulation(market, as_of)?.tranches;
        let flows = RunFlows {
            deal: self,
            run: &run,
        }
        .get_settlements(market, as_of, as_of, self.include_same_day_cashflows)?;
        let value = finstack_quant_core::cashflow::npv(
            disc.as_ref(),
            as_of,
            &flows,
            self.include_same_day_cashflows,
        )?;
        Ok((value, SimulationMetricSeed::from_run(run)))
    }
}

/// One simulation run as a schedule source, so its flows go through the same
/// public normalization as [`StructuredCredit`]'s own schedule.
struct RunFlows<'a> {
    deal: &'a StructuredCredit,
    run: &'a FxHashMap<String, TrancheCashflows>,
}

impl CashflowScheduleSource for RunFlows<'_> {
    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let detailed_flows = self
            .run
            .values()
            .flat_map(|result| result.detailed_flows.iter().cloned())
            .collect();
        self.deal.projected_schedule(detailed_flows, Vec::new())
    }
}

/// Deal flows and accrual records of one deterministic simulation run, as the
/// metric context reads them.
#[derive(Clone)]
pub(crate) struct SimulationMetricSeed {
    cashflows: Vec<(Date, Money)>,
    tagged_cashflows: Vec<CashFlow>,
    accruals: Vec<TrancheAccrualPeriod>,
}

impl SimulationMetricSeed {
    fn from_run(run: FxHashMap<String, TrancheCashflows>) -> Self {
        let mut flows = Vec::new();
        let mut accruals = Vec::new();
        for result in run.into_values() {
            flows.extend(result.detailed_flows);
            accruals.extend(result.accrual_periods);
        }
        flows.sort_by_key(|flow| flow.get_date());
        Self {
            cashflows: flows
                .iter()
                .filter(|flow| flow.get_kind().is_cash_settlement())
                .map(|flow| (flow.get_date(), flow.get_amount()))
                .collect(),
            tagged_cashflows: flows,
            accruals,
        }
    }

    fn install(self, context: &mut MetricContext) {
        context.cashflows = Some(self.cashflows);
        context.tagged_cashflows = Some(self.tagged_cashflows);
        context.set_ext(DealAccruals(self.accruals));
    }
}

impl std::fmt::Debug for SimulationMetricSeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimulationMetricSeed")
            .field("cashflows", &self.cashflows.len())
            .field("tagged_cashflows", &self.tagged_cashflows.len())
            .field("accruals", &self.accruals.len())
            .finish()
    }
}

impl MetricSeed for SimulationMetricSeed {
    fn seed(&self, context: &mut MetricContext) {
        self.clone().install(context);
    }
}

impl Instrument for StructuredCredit {
    fn credit_spread_basis(
        &self,
        _id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_valuations_core::metrics::ShockBasis {
        use finstack_quant_valuations_core::metrics::ShockBasis;
        ShockBasis::ZSpread
    }

    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.include_same_day_cashflows
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::StructuredCredit,
        crate::STRUCTURED_CREDIT
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());

        self.pool
            .add_market_dependencies(self.closing_date, &mut deps)?;
        for asset in &self.pool.assets {
            if let Some(id) = asset
                .prepayment_penalty
                .as_ref()
                .and_then(|p| p.discount_curve_id())
            {
                deps.add_discount_curve(id.clone());
            }
        }
        if let Some(reinv) = self
            .pool
            .reinvestment_period
            .as_ref()
            .and_then(|p| p.assumptions.as_ref())
            && let Some(fwd) = &reinv.forward_curve_id
        {
            deps.add_forward_curve(finstack_quant_core::types::CurveId::new(fwd.clone()));
            deps.add_series_id(fixing_series_id(fwd.as_str()));
        }
        for hedge in &self.hedge_swaps {
            deps.merge(hedge.swap.market_dependencies()?);
        }
        for tranche in &self.tranches.tranches {
            if let RateSpec::Floating(spec) = &tranche.coupon {
                if let Some(id) = &spec.forward_curve_id {
                    deps.add_forward_curve(id.clone());
                }
                deps.add_series_id(fixing_series_id(spec.index_id.as_str()));
            }
        }
        Ok(deps)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate_resolvable()?;
        if let Some(threshold) = self.cleanup_call_decimal
            && (!threshold.is_finite() || threshold <= 0.0 || threshold >= 1.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "cleanup_call_decimal must be finite and in (0, 1), got {threshold}"
            )));
        }
        self.validate_custom_waterfall()?;
        // A custom waterfall validates the deal-level triggers together with
        // its own test tiers; the template path validates them here.
        if self.waterfall.is_none() {
            self.validate_coverage_tests(self.coverage_triggers.iter())?;
        }
        self.pool.validate_original_balance()?;
        if self.credit_model.default_spec.is_target() && self.credit_model.card.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "card charge-off rates cannot be combined with target default curves".into(),
            ));
        }
        if self.credit_model.default_spec.is_target() && self.pool.original_balance.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "target defaults require explicit pool original_balance".into(),
            ));
        }
        let currency = self.pool.get_currency();
        for hedge in &self.hedge_swaps {
            hedge.validate(currency, &self.tranches)?;
        }
        if let Some(rules) = &self.coverage_rules {
            rules.validate()?;
        }
        if let Some(rules) = &self.waterfall_rules {
            rules.validate(&self.tranches, currency)?;
        }
        self.validate_delinquency()?;
        self.validate_cmbs_terms()?;
        self.validate_liquidation_terms()?;
        if let Some(call) = &self.call_assumption {
            call.validate(
                self.tranches
                    .tranches
                    .iter()
                    .filter(|tranche| tranche.seniority != TrancheSeniority::Equity)
                    .map(|tranche| tranche.id.as_str()),
            )?;
            if call.date < self.closing_date || call.date > self.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "call_assumption.date {} must lie between closing {} and maturity {}",
                    call.date, self.closing_date, self.maturity
                )));
            }
        }
        if let Some(price) = self.liquidation_price_pct
            && (!price.is_finite() || price <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "liquidation_price_pct ({price}) must be a finite positive percent of par"
            )));
        }
        self.validate_tranche_draws()?;
        if let Some(card) = &self.credit_model.card {
            card.validate()?;
            if self.pool.instruments.is_some() {
                return Err(finstack_quant_core::Error::Validation(
                    "credit_model.card applies to asset and rep-line pools, not instrument collateral"
                        .to_string(),
                ));
            }
        }
        Ok(())
    }

    fn base_value(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let disc = context.get_discount(self.discount_curve_id.as_str())?;
        let flows = self.get_settlements(context, as_of, as_of, self.include_same_day_cashflows)?;

        finstack_quant_core::cashflow::npv(
            disc.as_ref(),
            as_of,
            &flows,
            self.include_same_day_cashflows,
        )
    }

    fn base_value_raw_with_currency(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let disc = context.get_discount(self.discount_curve_id.as_str())?;
        let flows = self.get_settlements(context, as_of, as_of, self.include_same_day_cashflows)?;
        let Some(&(_, first)) = flows.first() else {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        };
        let ccy = first.currency();
        let mut raw_flows = Vec::with_capacity(flows.len());
        for &(date, amount) in &flows {
            if amount.currency() != ccy {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: ccy,
                    actual: amount.currency(),
                });
            }
            raw_flows.push((date, amount.amount()));
        }
        let pv = finstack_quant_core::cashflow::npv_amounts(
            disc.as_ref(),
            as_of,
            &raw_flows,
            self.include_same_day_cashflows,
        )?;
        Ok((pv, ccy))
    }

    fn seed_metric_context(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
        market: &MarketContext,
        as_of: Date,
    ) {
        context.discount_curve_id = Some(self.discount_curve_id.to_owned());
        // Deal-level prices are per CURRENT face: the sum of the current
        // tranche balances (debt and equity), the factor-adjusted quote basis.
        let current_face = self.tranches.tranches.iter().try_fold(
            Money::from((0_i64, self.tranches.currency())),
            |acc, tranche| acc.checked_add(tranche.current_balance),
        );
        context.notional = current_face.ok();
        // The discounting pricer seeds the flows of the run it priced; any
        // other path runs the waterfall here.
        if context.tagged_cashflows.is_some() {
            return;
        }
        if let Ok(results) = self.run_simulation(market, as_of).map(|run| run.tranches) {
            SimulationMetricSeed::from_run(results).install(context);
        }
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl StructuredCredit {
    /// Commercial-mortgage terms on every asset must be well formed and the
    /// property NOI must be a finite amount in the asset's currency.
    fn validate_cmbs_terms(&self) -> finstack_quant_core::Result<()> {
        for asset in &self.pool.assets {
            let origination = asset.acquisition_date.unwrap_or(self.closing_date);
            let months_to_maturity = if origination < asset.maturity {
                origination.months_until(asset.maturity)?
            } else {
                0
            };
            if let Some(term) = asset.amortization_term_months
                && (term == 0 || term < months_to_maturity)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "asset {} amortization_term_months ({term}) must be positive and at least the \
                         {months_to_maturity} months from origination to maturity",
                    asset.id
                )));
            }
            if let Some(io) = asset.io_months
                && (io > months_to_maturity
                    || asset
                        .amortization_term_months
                        .is_some_and(|term| io >= term))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "asset {} io_months ({io}) must not exceed the {months_to_maturity} months to \
                         maturity or reach the amortization term",
                    asset.id
                )));
            }
            if let Some(balloon) = asset.balloon {
                balloon.validate()?;
            }
            if let Some(penalty) = &asset.prepayment_penalty {
                penalty.validate()?;
            }
            if let Some(special) = asset.special_servicing {
                special.validate()?;
            }
            if let Some(noi) = asset.noi
                && (noi.currency() != asset.balance.currency() || !noi.amount().is_finite())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "asset {} noi must be a finite amount in {}",
                    asset.id,
                    asset.balance.currency()
                )));
            }
        }
        Ok(())
    }

    /// Non-performing loan terms: a valid timeline on an asset row that is
    /// carried as performing (the timeline replaces the default flag and the
    /// recovery inputs), resolving inside the deal's life.
    fn validate_liquidation_terms(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        for asset in &self.pool.assets {
            let Some(spec) = asset.liquidation else {
                continue;
            };
            spec.validate()?;
            if self.pool.instruments.is_some() {
                return Err(invalid(format!(
                    "asset {}: liquidation terms apply to asset rows, not instrument collateral",
                    asset.id
                )));
            }
            if asset.defaulted || asset.recovery_amount.is_some() || asset.default_date.is_some() {
                return Err(invalid(format!(
                    "asset {} carries liquidation terms: leave defaulted false and \
                     recovery_amount/default_date unset (the resolution timeline books the default)",
                    asset.id
                )));
            }
            let resolution_date = match spec.resolution_date {
                Some(date) => date,
                None => {
                    let months = i32::try_from(spec.months_to_resolution).map_err(|_| {
                        invalid(format!(
                            "asset {}: months_to_resolution is too large",
                            asset.id
                        ))
                    })?;
                    let anchor = match spec.anchor {
                        super::npl::NplResolutionAnchor::Acquisition => {
                            asset.acquisition_date.unwrap_or(self.closing_date)
                        }
                        super::npl::NplResolutionAnchor::Closing => self.closing_date,
                    };
                    anchor.add_months(months)?
                }
            };
            if resolution_date > self.maturity {
                return Err(invalid(format!(
                    "asset {} resolves on {resolution_date}, past the deal maturity {}",
                    asset.id, self.maturity
                )));
            }
        }
        Ok(())
    }

    /// Scheduled draws and re-advances name debt notes, carry positive
    /// deal-currency amounts, fall inside the deal's life and are ascending
    /// by date.
    fn validate_tranche_draws(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        let currency = self.pool.get_currency();
        let debt_note = |id: &str| {
            self.tranches
                .tranches
                .iter()
                .find(|t| t.id.as_str() == id)
                .filter(|t| t.seniority != TrancheSeniority::Equity)
        };
        let mut previous: Option<Date> = None;
        for draw in &self.tranche_draws {
            if debt_note(&draw.tranche_id).is_none() {
                return Err(invalid(format!(
                    "tranche_draws names unknown or equity tranche '{}'",
                    draw.tranche_id
                )));
            }
            if draw.amount.currency() != currency || draw.amount.amount() <= 0.0 {
                return Err(invalid(format!(
                    "tranche_draws amount for '{}' must be a positive {currency} amount, got {}",
                    draw.tranche_id, draw.amount
                )));
            }
            if draw.date <= self.closing_date || draw.date > self.maturity {
                return Err(invalid(format!(
                    "tranche_draws date {} must lie inside (closing, maturity]",
                    draw.date
                )));
            }
            if previous.is_some_and(|prev| draw.date < prev) {
                return Err(invalid(
                    "tranche_draws must be ascending by date".to_string(),
                ));
            }
            previous = Some(draw.date);
        }
        if let Some(readvance) = &self.tranche_readvance {
            let Some(note) = debt_note(&readvance.tranche_id) else {
                return Err(invalid(format!(
                    "tranche_readvance names unknown or equity tranche '{}'",
                    readvance.tranche_id
                )));
            };
            if readvance.commitment.currency() != currency
                || readvance.commitment.amount() < note.current_balance.amount()
            {
                return Err(invalid(format!(
                    "tranche_readvance commitment {} must be a {currency} amount at least the \
                     note's balance {}",
                    readvance.commitment, note.current_balance
                )));
            }
            if self
                .coverage_rules
                .as_ref()
                .and_then(|r| r.borrowing_base.as_ref())
                .is_none()
            {
                return Err(invalid(
                    "tranche_readvance requires coverage_rules.borrowing_base".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// The delinquency model and every asset's seeded buckets must agree.
    fn validate_delinquency(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        let model = self.credit_model.delinquency.as_ref();
        if let Some(model) = model {
            model.validate()?;
            if self.pool.instruments.is_some() {
                return Err(invalid(
                    "credit_model.delinquency applies to asset and rep-line pools, not instrument collateral"
                        .to_string(),
                ));
            }
            // A charge-off curve is inverted through the charge-off
            // probability to size the bucket entries; a bucket that never
            // rolls (or is fully modified every month) cannot be.
            let charge_off_curve = self.credit_model.default_spec.is_target();
            if charge_off_curve && model.charge_off_probability() <= 0.0 {
                return Err(invalid(
                    "credit_model.delinquency: every roll_rate must be positive and the \
                     modification share below 1 when the default model is a cumulative-loss or \
                     timing curve (the curve's charge-offs are inverted through the charge-off \
                     probability to size the delinquency entries)"
                        .to_string(),
                ));
            }
        }
        for asset in &self.pool.assets {
            let mut has_positive_arrears_or_advances = false;
            for (field, value) in [
                ("arrears_interest", asset.arrears_interest),
                ("arrears_principal", asset.arrears_principal),
                ("advances", asset.advances),
            ] {
                if let Some(amount) = value {
                    if amount.currency() != asset.balance.currency() || amount.amount() < 0.0 {
                        return Err(invalid(format!(
                            "asset {} {field} must be a non-negative amount in {}",
                            asset.id,
                            asset.balance.currency()
                        )));
                    }
                    if amount.amount() > 0.0 {
                        has_positive_arrears_or_advances = true;
                    }
                }
            }
            let Some(buckets) = &asset.delinquency_buckets else {
                if has_positive_arrears_or_advances {
                    return Err(invalid(format!(
                        "asset {} carries positive opening arrears/advances without delinquency_buckets and credit_model.delinquency",
                        asset.id
                    )));
                }
                continue;
            };
            let Some(model) = model else {
                return Err(invalid(format!(
                    "asset {} carries delinquency_buckets but the deal has no credit_model.delinquency",
                    asset.id
                )));
            };
            if buckets.len() != model.buckets() {
                return Err(invalid(format!(
                    "asset {} has {} delinquency buckets but the model defines {}",
                    asset.id,
                    buckets.len(),
                    model.buckets()
                )));
            }
            let mut total = 0.0;
            for bucket in buckets {
                if bucket.currency() != asset.balance.currency() || bucket.amount() < 0.0 {
                    return Err(invalid(format!(
                        "asset {} delinquency buckets must be non-negative amounts in {}",
                        asset.id,
                        asset.balance.currency()
                    )));
                }
                total += bucket.amount();
            }
            if has_positive_arrears_or_advances && total <= 0.0 {
                return Err(invalid(format!(
                    "asset {} carries positive opening arrears/advances without positive opening delinquent balance",
                    asset.id
                )));
            }
            if total > asset.balance.amount() * (1.0 + 1e-9) {
                return Err(invalid(format!(
                    "asset {} delinquent balance {total} exceeds its balance {}",
                    asset.id,
                    asset.balance.amount()
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::pricing::SIMULATION_RUNS;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    use finstack_quant_valuations_test_support::discount_forward_curves::{
        flat_discount_with_tenor, flat_forward_with_tenor,
    };
    use std::sync::Arc;

    fn simulation_runs() -> usize {
        SIMULATION_RUNS.with(std::cell::Cell::get)
    }

    #[test]
    fn price_with_metrics_runs_the_waterfall_once() {
        let deal = StructuredCredit::example().expect("example deal");
        let as_of = deal.closing_date;
        let dependencies = deal.market_dependencies().expect("dependencies");
        let mut market = MarketContext::new();
        for id in &dependencies.curves.discount_curves {
            market = market
                .insert(flat_discount_with_tenor(id.as_str(), as_of, 0.04, 30.0))
                .expect("insert market curve");
        }
        for id in &dependencies.curves.forward_curves {
            market = market
                .insert(flat_forward_with_tenor(id.as_str(), as_of, 0.04, 0.25))
                .expect("insert market curve");
        }
        let metrics = [MetricId::WAL];

        let before = simulation_runs();
        let priced = deal
            .price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
            .expect("price with metrics");
        assert_eq!(
            simulation_runs() - before,
            1,
            "one deterministic waterfall run per price_with_metrics"
        );

        // The seeded value and metrics match the unseeded paths bit for bit.
        assert_eq!(
            priced.value.amount().to_bits(),
            deal.value(&market, as_of)
                .expect("value")
                .amount()
                .to_bits()
        );
        let market = Arc::new(market);
        let mut context = MetricContext::new(
            Arc::new(deal.clone()),
            Arc::clone(&market),
            as_of,
            priced.value,
            MetricContext::default_config(),
        );
        // Seed only through the public instrument hook: no pricing-result seed.
        deal.seed_metric_context(&mut context, market.as_ref(), as_of);
        let unseeded = deal
            .family()
            .metrics()
            .compute(&metrics, &mut context)
            .expect("unseeded metrics");
        assert_eq!(
            priced.metric(MetricId::WAL).map(f64::to_bits),
            unseeded.get(&MetricId::WAL).copied().map(f64::to_bits)
        );
    }

    #[test]
    fn validate_delinquency_rejects_opening_arrears_or_advances_without_delinquency_model_or_balance()
     {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::money::Money;

        let base = StructuredCredit::example().expect("example deal");
        assert!(base.credit_model.delinquency.is_none());
        assert!(!base.pool.assets.is_empty());

        // Positive arrears_interest without delinquency_buckets or credit_model.delinquency must fail.
        let mut with_arrears_int = base.clone();
        with_arrears_int.pool.assets[0].arrears_interest =
            Some(Money::from((100_i64, Currency::USD)));
        assert!(with_arrears_int.validate_invariants().is_err());

        // Positive arrears_principal without delinquency_buckets or credit_model.delinquency must fail.
        let mut with_arrears_prin = base.clone();
        with_arrears_prin.pool.assets[0].arrears_principal =
            Some(Money::from((250_i64, Currency::USD)));
        assert!(with_arrears_prin.validate_invariants().is_err());

        // Positive advances without delinquency_buckets or credit_model.delinquency must fail.
        let mut with_advances = base.clone();
        with_advances.pool.assets[0].advances = Some(Money::from((500_i64, Currency::USD)));
        assert!(with_advances.validate_invariants().is_err());

        // Explicit zero arrears without delinquency model remains admitted.
        let mut with_zero = base;
        with_zero.pool.assets[0].arrears_interest = Some(Money::from((0_i64, Currency::USD)));
        assert!(with_zero.validate_invariants().is_ok());
    }
}
