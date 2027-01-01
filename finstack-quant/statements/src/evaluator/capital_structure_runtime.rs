//! Capital-structure-specific evaluator runtime helpers.
//!
//! Statements consume raw classified schedules so historical periods and PIK
//! capitalization remain visible; public valuation schedules filter past cash
//! and normalize PIK into non-cash principal rows.

use super::engine::PeriodEval;
use super::{EvaluationContext, Evaluator};
use crate::capital_structure::{LoanPricingChange, LoanPricingSource};
use crate::error::Result;
use crate::evaluator::DependencyGraph;
use crate::types::{FinancialModelSpec, NodeId};
use finstack_quant_core::dates::{Date, Period, PeriodId};
use finstack_quant_core::money::Money;
use indexmap::{IndexMap, IndexSet};
use std::collections::HashSet;

pub(super) type Instruments = IndexMap<String, crate::capital_structure::Debt>;

/// Capital-structure inputs of [`Evaluator::evaluate_period_dynamic`].
pub(crate) struct CapitalStructureRun<'a> {
    /// Market the debt instruments' contractual flows are projected on.
    pub(crate) market_ctx: &'a finstack_quant_core::market_data::context::MarketContext,
    /// Valuation date of the contractual flows.
    pub(crate) as_of: Date,
    /// Debt instruments keyed by id.
    pub(crate) instruments: &'a Instruments,
    /// Balances carried across periods, updated by this period.
    pub(crate) state: &'a mut crate::capital_structure::CapitalStructureState,
    /// Nodes re-evaluated after a waterfall replaces the contractual flows.
    pub(crate) affected_nodes: &'a HashSet<NodeId>,
}

impl Evaluator {
    /// Build instruments from model specifications.
    pub(crate) fn build_instruments(
        &self,
        model: &FinancialModelSpec,
    ) -> Result<Option<Instruments>> {
        use crate::capital_structure::integration;

        let Some(cs_spec) = &model.capital_structure else {
            return Ok(None);
        };
        // Once per run: the cash pool may not depend, through any chain of
        // formulas and masks, on a same-period output of its own waterfall.
        if let Some(waterfall) = &cs_spec.waterfall {
            for (setting, expression) in waterfall.sizing_expressions() {
                crate::capital_structure::reject_pool_output_dependence(
                    &model.nodes,
                    setting,
                    expression,
                )?;
            }
        }
        let mut instruments = Instruments::new();

        for debt_spec in &cs_spec.debt_instruments {
            if instruments.contains_key(&debt_spec.id) {
                return Err(crate::error::Error::build(format!(
                    "capital structure: duplicate debt instrument id '{}'. Instrument ids must \
                     be unique; a duplicate would silently overwrite the earlier definition and \
                     understate debt service.",
                    debt_spec.id
                )));
            }
            let instrument = integration::build_instrument_from_spec(debt_spec)?;
            instruments.insert(debt_spec.id.clone(), instrument);
        }

        Ok(Some(instruments))
    }

    /// Evaluate a period with dynamic capital structure support.
    pub(crate) fn evaluate_period_dynamic(
        &mut self,
        eval: PeriodEval<'_>,
        context: &mut EvaluationContext,
        cs: CapitalStructureRun<'_>,
        mut mc: Option<(
            crate::forecast::stream::PathId,
            &mut super::engine::McZCache,
        )>,
    ) -> Result<crate::capital_structure::CapitalStructureCashflows> {
        let PeriodEval { model, period, .. } = eval;
        let CapitalStructureRun {
            market_ctx,
            as_of,
            instruments,
            state: committed_state,
            affected_nodes: cs_affected_nodes,
        } = cs;
        let period_id = period.get_id();
        // The period works on a staged copy of the debt state. It replaces
        // the committed state only after the statement cells that read the
        // final capital amounts have evaluated, so a period that fails
        // anywhere leaves the state of the last committed period.
        let mut staged_state = committed_state.clone();
        let cs_state = &mut staged_state;

        // New debt is decided before anything else in the period, on metrics of
        // the period before.
        let refinancings = model
            .capital_structure
            .as_ref()
            .map_or(&[][..], |spec| spec.refinancings.as_slice());
        let refinanced = super::refinancing::refinance(
            cs_state,
            refinancings,
            instruments,
            period,
            (market_ctx, as_of),
        )?;
        let instruments = &cs_state.current_instruments(instruments);

        let ContractualFlows {
            flows: mut contractual_flows,
            distress: distress_cash,
        } = compute_contractual_flows(instruments, cs_state, period, market_ctx, as_of)?;
        for outcome in refinanced
            .iter()
            .filter(|outcome| outcome.premium.amount() != 0.0)
        {
            if let Some(retired) = contractual_flows.get_mut(&outcome.retires) {
                retired.prepayment_premium = Some(outcome.premium);
            }
        }
        let mut waterfall_warnings = Vec::new();

        let fx_ctx = build_fx_context(model, market_ctx, period)?;
        let mut cs_cashflows = crate::capital_structure::CapitalStructureCashflows::new();
        merge_updated_flows(&mut cs_cashflows, &contractual_flows, period_id);
        if !distress_cash.is_empty() {
            cs_cashflows.distress_cash.insert(period_id, distress_cash);
        }
        recompute_cs_totals(&mut cs_cashflows, period_id, fx_ctx.as_ref())?;

        context.set_capital_structure_cashflows(cs_cashflows.clone());

        self.evaluate_nodes_in_order(
            eval,
            context,
            mc.as_ref().map(|(seed, _)| *seed),
            None,
            mc.as_mut().map(|(_, cache)| &mut **cache),
        )?;

        let mut waterfall_replaced_flows = false;
        if let Some(cs_spec) = &model.capital_structure
            && let Some(waterfall_spec) = &cs_spec.waterfall
        {
            // The debt ledger and the schedules the owners rebuild from
            // this period's principal changes live on the staged state, so
            // they commit together or not at all.
            let mut runtime_meta = build_waterfall_runtime_meta(
                instruments,
                &contractual_flows,
                cs_state,
                period,
                (market_ctx, as_of),
                (waterfall_spec, model.capital_structure_currency()?),
            )?;
            runtime_meta.refinancings.clone_from(&refinanced);
            let mut waterfall_result = crate::capital_structure::waterfall::execute_waterfall(
                context,
                waterfall_spec,
                cs_state,
                &contractual_flows,
                &runtime_meta,
            )?;
            settle_postings(
                cs_state,
                instruments,
                waterfall_spec.pik_toggle.as_ref(),
                period,
                (market_ctx, as_of),
                PeriodChanges {
                    postings: &waterfall_result.postings,
                    pik_request: waterfall_result.pik_request,
                },
            )?;
            write_off_prepaid_discount(
                cs_state,
                instruments,
                period,
                &waterfall_result.postings,
                &mut waterfall_result.flows,
            )?;

            merge_updated_flows(&mut cs_cashflows, &waterfall_result.flows, period_id);
            recompute_cs_totals(&mut cs_cashflows, period_id, fx_ctx.as_ref())?;
            if let Some(equity) = waterfall_result.equity_distribution {
                cs_cashflows.equity_distribution.insert(period_id, equity);
            }
            if !waterfall_result.prepayments.is_empty() {
                cs_cashflows
                    .prepayments
                    .insert(period_id, waterfall_result.prepayments);
            }
            if let Some(retained) = waterfall_result.retained_cash {
                cs_cashflows.retained_cash.insert(period_id, retained);
            }
            if let Some(cash) = waterfall_result.available_cash {
                cs_cashflows.available_cash.insert(period_id, cash);
            }
            if let Some(draws) = waterfall_result.revolver_draws {
                cs_cashflows.revolver_draws.insert(period_id, draws);
            }
            for (reserve_id, bal) in waterfall_result.reserve_balances {
                cs_cashflows
                    .reserve_balances
                    .entry(reserve_id)
                    .or_default()
                    .insert(period_id, bal);
            }
            if let Some(funded) = waterfall_result.reserve_funding {
                cs_cashflows.reserve_funding.insert(period_id, funded);
            }
            if let Some(released) = waterfall_result.reserve_release {
                cs_cashflows.reserve_release.insert(period_id, released);
            }
            waterfall_warnings = waterfall_result.warnings;
            context.set_capital_structure_cashflows(cs_cashflows);
            waterfall_replaced_flows = true;
        }

        if waterfall_replaced_flows && !cs_affected_nodes.is_empty() {
            self.evaluate_nodes_in_order(
                eval,
                context,
                mc.as_ref().map(|(seed, _)| *seed),
                Some(cs_affected_nodes),
                mc.as_mut().map(|(_, cache)| &mut **cache),
            )?;
        }

        // All statement and `cs.*` values of the period are final. Covenant
        // consequences and loan pricing read them here and act from the next
        // period, so same-period DAG acyclicity is preserved.
        let mut breaches = Vec::new();
        let mut pricing_changes = Vec::new();
        if let Some(cs_spec) = &model.capital_structure {
            let mut changed = IndexSet::new();
            if let Some(covenants_spec) = &cs_spec.covenants {
                let enforced = evaluate_and_enforce_covenants(
                    cs_state,
                    covenants_spec,
                    instruments,
                    (context, self.node_value_types.as_ref()),
                    period,
                )?;
                breaches = enforced.breaches;
                pricing_changes = enforced.pricing_changes;
                changed = enforced.changed_instruments;
            }
            let forecast_start = model
                .periods
                .iter()
                .find(|period| !period.is_actual())
                .map(Period::get_start);
            pricing_changes.extend(super::loan_pricing::update_loan_pricing(
                cs_state,
                cs_spec,
                instruments,
                context,
                period,
                forecast_start,
            )?);
            changed.extend(
                pricing_changes
                    .iter()
                    .map(|change| change.instrument_id.clone()),
            );
            for instrument_id in changed {
                if let Some(instrument) = instruments.get(&instrument_id)
                    && !cs_state.unissued.contains(&instrument_id)
                {
                    let schedule = rebuild_instrument_schedule(
                        cs_state,
                        &instrument_id,
                        instrument.as_ref(),
                        market_ctx,
                        as_of,
                    )?;
                    cs_state.residual_schedules.insert(instrument_id, schedule);
                }
            }
        }

        super::refinancing::read_gates(cs_state, refinancings, context)?;

        let mut period_cs_cashflows = context
            .capital_structure_cashflows
            .take()
            .unwrap_or_default();
        if !breaches.is_empty() {
            period_cs_cashflows
                .covenant_breaches
                .insert(period_id, breaches);
        }
        if !pricing_changes.is_empty() {
            period_cs_cashflows
                .pricing_changes
                .insert(period_id, pricing_changes);
        }

        if !refinanced.is_empty() {
            period_cs_cashflows
                .refinancings
                .insert(period_id, refinanced);
        }

        // The second `evaluate_nodes_in_order` pass re-evaluates cs-affected
        // nodes into the same context, so node-level warnings (e.g.
        // DivisionByZero) can be pushed twice for the same node/period.
        // Deduplicate while preserving first-occurrence order.
        let mut seen: HashSet<String> = HashSet::with_capacity(context.warnings.len());
        context.warnings.retain(|w| seen.insert(format!("{w:?}")));
        context.warnings.append(&mut waterfall_warnings);
        *committed_state = staged_state;
        Ok(period_cs_cashflows)
    }
}

/// Build per-instrument waterfall eligibility metadata for one period.
fn build_waterfall_runtime_meta(
    instruments: &Instruments,
    contractual_flows: &IndexMap<String, crate::capital_structure::CashflowBreakdown>,
    cs_state: &crate::capital_structure::CapitalStructureState,
    period: &Period,
    (market_ctx, as_of): (
        &finstack_quant_core::market_data::context::MarketContext,
        Date,
    ),
    (waterfall_spec, pool_currency): (
        &crate::capital_structure::WaterfallSpec,
        Option<finstack_quant_core::currency::Currency>,
    ),
) -> Result<crate::capital_structure::waterfall::WaterfallRuntimeMeta> {
    use crate::capital_structure::PrepaymentPrice;
    use crate::capital_structure::waterfall::{
        CallCost, InstrumentWaterfallMeta, WaterfallRuntimeMeta,
    };
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::PrepaymentPurpose;
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;

    // A prepayment is paid at the period close.
    let close = period.get_end() - time::Duration::days(1);
    let prepayments = waterfall_spec.prepayments();
    let mut inst_meta = IndexMap::with_capacity(instruments.len());
    for (id, instrument) in instruments {
        let any = instrument.as_any();
        let loan = any.downcast_ref::<TermLoan>();
        let prepayment_eligible = loan.is_some() || any.is::<RevolvingCredit>();
        let has_principal = contractual_flows
            .get(id)
            .is_some_and(|flow| flow.debt_balance.amount() > 0.0);
        let pays_call_price = prepayments.iter().any(|(_, terms)| {
            terms.price == Some(PrepaymentPrice::CallSchedule) && terms.facilities.includes(id)
        });
        let call_cost = match (loan, cs_state.residual_schedules.get(id)) {
            (Some(loan), Some(schedule)) if has_principal && pays_call_price => {
                match loan.prepayment_price(
                    schedule,
                    market_ctx,
                    close,
                    PrepaymentPurpose::Ordinary,
                ) {
                    Ok(Some(price)) => match rust_decimal::Decimal::try_from(price) {
                        Ok(price) => CallCost::Price(price),
                        Err(error) => CallCost::Unavailable(error.to_string()),
                    },
                    Ok(None) => CallCost::NotCallable,
                    Err(error) => CallCost::Unavailable(error.to_string()),
                }
            }
            (Some(_), None) if has_principal && pays_call_price => {
                CallCost::Unavailable("it has no residual schedule".to_string())
            }
            _ => CallCost::Price(rust_decimal::Decimal::ONE),
        };
        let (revolver_draw_capacity, revolver_repay_eligible) = if let Some(revolver) =
            any.downcast_ref::<RevolvingCredit>()
        {
            let effective_maturity = cs_state
                .accelerated_maturities
                .get(id)
                .copied()
                .map_or(revolver.maturity, |m| m.min(revolver.maturity));
            let draw_stopped = cs_state
                .draw_stops
                .get(id)
                .is_some_and(|ds| period.get_end() >= *ds);
            let anchor = revolver.issue_date.max(as_of);
            let can_post = revolver.is_deterministic() && period.get_end() > anchor;
            let repay_ok = can_post && period.get_end() <= effective_maturity;
            let term_out_ended = revolver
                .term_out
                .as_ref()
                .is_some_and(|spec| period.get_end() > spec.conversion_date);
            let draw_cap = if can_post
                && !draw_stopped
                && !term_out_ended
                && period.get_end() < effective_maturity
            {
                if let Some(breakdown) = contractual_flows.get(id) {
                    let ccy = breakdown.interest_expense_cash.currency();
                    let zero = Money::from((0_i64, ccy));
                    let close_undrawn = breakdown.undrawn_capacity.unwrap_or(zero);
                    let next_limit = revolver.effective_limit_at(period.get_end());
                    let next_lc = revolver.lc_outstanding_at(period.get_end())?;
                    let next_util = breakdown.debt_balance.checked_add(next_lc)?;
                    let next_undrawn = if next_limit.amount_decimal() > next_util.amount_decimal() {
                        next_limit.checked_sub(next_util)?
                    } else {
                        zero
                    };
                    Some(
                        if close_undrawn.amount_decimal() < next_undrawn.amount_decimal() {
                            close_undrawn
                        } else {
                            next_undrawn
                        },
                    )
                } else {
                    None
                }
            } else {
                None
            };
            (draw_cap, repay_ok)
        } else {
            (None, false)
        };
        inst_meta.insert(
            id.clone(),
            InstrumentWaterfallMeta {
                prepayment_eligible,
                call_cost,
                revolver_draw_capacity,
                revolver_repay_eligible,
            },
        );
    }

    Ok(WaterfallRuntimeMeta {
        pool_currency,
        is_actual: period.is_actual(),
        instruments: inst_meta,
        refinancings: Vec::new(),
    })
}

pub(crate) fn dependent_closure(
    graph: &DependencyGraph,
    seeds: &HashSet<NodeId>,
) -> HashSet<NodeId> {
    let mut visited: HashSet<NodeId> = seeds.iter().cloned().collect();
    let mut stack: Vec<NodeId> = seeds.iter().cloned().collect();

    while let Some(node) = stack.pop() {
        if let Some(dependents) = graph.dependents.get(node.as_str()) {
            for dependent in dependents {
                if visited.insert(dependent.clone()) {
                    stack.push(dependent.clone());
                }
            }
        }
    }

    visited
}

/// What one period's waterfall changed: its principal postings and the PIK
/// toggle's request.
struct PeriodChanges<'a> {
    /// Net principal change per instrument, in exact money.
    postings: &'a IndexMap<String, Money>,
    /// `Some(true)` asks for PIK, `Some(false)` for the base coupon terms.
    pik_request: Option<bool>,
}

/// Rebuild the schedule of every instrument whose principal the waterfall
/// changed this period or whose coupon election the PIK toggle changed.
///
/// Each principal change is appended to the instrument's posting ledger,
/// effective the day after the period close. In a forecast period the PIK
/// toggle's request becomes a dated coupon election at the start of each
/// authorized loan's next coupon period; an election lasts at least its
/// minimum number of coupon periods, counted from the election dates, so a
/// period evaluated again decides the same thing. The owner recompiles the
/// schedule from the contract and both ledgers. A schedule is accepted only
/// when the principal it carries into the next period equals the ledger's
/// closing balance. `state` is the period's staged copy: on an error the
/// caller discards it, so nothing here needs its own staging.
fn settle_postings(
    state: &mut crate::capital_structure::CapitalStructureState,
    instruments: &Instruments,
    pik_toggle: Option<&crate::capital_structure::PikToggleSpec>,
    period: &Period,
    (market_ctx, as_of): (
        &finstack_quant_core::market_data::context::MarketContext,
        Date,
    ),
    changes: PeriodChanges<'_>,
) -> Result<()> {
    use crate::capital_structure::period_flows::scheduled_opening_principal;
    use finstack_quant_cashflows::builder::CouponType;
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
        CouponElection, PrincipalPosting,
    };
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use rust_decimal::Decimal;

    let find = |instrument_id: &str| {
        instruments.get(instrument_id).ok_or_else(|| {
            crate::error::Error::capital_structure(format!(
                "'{instrument_id}' is not an instrument of the capital structure"
            ))
        })
    };

    let mut changed: indexmap::IndexSet<String> = indexmap::IndexSet::new();
    for (instrument_id, delta) in changes.postings {
        state
            .postings
            .entry(instrument_id.clone())
            .or_default()
            .push(PrincipalPosting {
                effective_date: period.get_end(),
                delta: *delta,
            });
        changed.insert(instrument_id.clone());
    }

    if let (Some(pik), Some(request), false) = (pik_toggle, changes.pik_request, period.is_actual())
    {
        for election in &pik.elections {
            if state.unissued.contains(&election.instrument_id) {
                continue;
            }
            let instrument = find(&election.instrument_id)?;
            let loan = instrument
                .as_any()
                .downcast_ref::<TermLoan>()
                .ok_or_else(|| {
                    crate::error::Error::capital_structure(format!(
                        "`pik_toggle.elections` names '{}', which is not a term loan and has \
                         no PIK coupon terms to elect",
                        election.instrument_id
                    ))
                })?;
            // The election takes effect at the start of the next coupon
            // period; a loan with none left has nothing to elect.
            let starts = loan.coupon_period_starts()?;
            // Notice runs from the close of the period that observed the
            // metric.
            let earliest = period.get_end() + time::Duration::days(i64::from(election.notice_days));
            let Some(effective) = starts.iter().copied().find(|start| *start >= earliest) else {
                continue;
            };
            let current = state
                .coupon_elections
                .get(&election.instrument_id)
                .cloned()
                .unwrap_or_default();
            // Elections are made in period order, so nothing is dated after
            // this one; deciding from the dates alone means a period
            // evaluated again reaches the same decision.
            let mut ledger: Vec<CouponElection> = current
                .iter()
                .copied()
                .filter(|made| made.effective_date <= effective)
                .collect();
            // The loan's own dated toggles and the elections share one
            // timeline of coupon terms; an election replaces a toggle of its
            // date, as the schedule builder applies them.
            let terms = |ledger: &[CouponElection]| -> Vec<(Date, CouponType)> {
                let mut dated = std::collections::BTreeMap::new();
                for toggle in loan
                    .covenants
                    .iter()
                    .flat_map(|covenants| &covenants.pik_toggles)
                    .filter(|toggle| toggle.date <= effective)
                {
                    dated.insert(
                        toggle.date,
                        if toggle.enable_pik {
                            CouponType::Pik
                        } else {
                            CouponType::Cash
                        },
                    );
                }
                for made in ledger {
                    dated.insert(made.effective_date, made.coupon_type);
                }
                dated.into_iter().collect()
            };
            // PIK is in force since the start of the latest run of terms
            // other than the loan's base terms, whoever set them.
            let in_pik_since = terms(&ledger)
                .iter()
                .rev()
                .take_while(|(_, coupon_type)| *coupon_type != loan.coupon_type)
                .last()
                .map(|(date, _)| *date);
            let elected = match (request, in_pik_since) {
                (true, None) => Some(if election.pik_fraction == Decimal::ONE {
                    CouponType::Pik
                } else {
                    CouponType::split(Decimal::ONE - election.pik_fraction)?
                }),
                // A PIK election ends only after its minimum number of
                // coupon periods, counting the first elected one. With no
                // minimum, one that has not started is simply withdrawn.
                (false, Some(since)) => {
                    let elapsed = starts
                        .iter()
                        .filter(|start| **start >= since && **start < effective)
                        .count();
                    (elapsed >= election.min_coupon_periods).then_some(loan.coupon_type)
                }
                _ => None,
            };
            if let Some(coupon_type) = elected {
                // One election per coupon period: a later request replaces
                // an election that has not started, and an election that
                // restores the terms already in force is no election.
                ledger.retain(|made| made.effective_date != effective);
                let in_force = terms(&ledger)
                    .iter()
                    .rev()
                    .find(|(date, _)| *date < effective)
                    .map_or(loan.coupon_type, |(_, coupon_type)| *coupon_type);
                if coupon_type != in_force {
                    let pik_margin_step_bp = if coupon_type == loan.coupon_type {
                        Decimal::ZERO
                    } else {
                        election.pik_margin_step_bp
                    };
                    ledger.push(CouponElection {
                        effective_date: effective,
                        coupon_type,
                        pik_margin_step_bp,
                    });
                }
            }
            if ledger != current {
                state
                    .coupon_elections
                    .insert(election.instrument_id.clone(), ledger);
                changed.insert(election.instrument_id.clone());
            }
        }
    }

    for instrument_id in changed {
        let instrument = find(&instrument_id)?;
        let schedule = rebuild_instrument_schedule(
            state,
            &instrument_id,
            instrument.as_ref(),
            market_ctx,
            as_of,
        )?;
        let carried = scheduled_opening_principal(&schedule, period.get_end())?;
        let closing = state
            .closing_balances
            .get(&instrument_id)
            .copied()
            .unwrap_or(carried);
        let effective_date = period.get_end();
        if closing.amount_decimal().is_zero()
            && changes
                .postings
                .get(&instrument_id)
                .is_some_and(|delta| delta.amount_decimal() < Decimal::ZERO)
            && schedule
                .get_meta()
                .coupon_calculations
                .iter()
                .any(|parent| {
                    let accrual = &parent.accrual;
                    !parent.pik.amount_decimal().is_zero()
                        && accrual.get_start() < effective_date
                        && accrual.get_coupon_period().unwrap_or(accrual).get_end()
                            >= effective_date
                })
        {
            return Err(crate::error::Error::capital_structure(format!(
                "instrument '{instrument_id}', period {}: full prepayment with earned, \
                 uncapitalized PIK requires contractual payoff terms",
                period.get_id()
            )));
        }
        // Half a minor unit is the dust bound the ledger itself uses.
        let bound = crate::capital_structure::period_flows::half_minor_unit(carried.currency());
        if (carried.amount() - closing.amount()).abs() > bound {
            return Err(crate::error::Error::capital_structure(format!(
                "instrument '{instrument_id}', period {}: the rebuilt schedule carries {} into \
                 the next period but the debt ledger closes at {}",
                period.get_id(),
                carried,
                closing
            )));
        }
        state.residual_schedules.insert(instrument_id, schedule);
    }
    Ok(())
}

/// Write off the unamortized discount of each term loan the waterfall prepaid.
///
/// A revolver repayment writes nothing off: its fee paid for the commitment,
/// which remains. Runs after the postings have rebuilt the schedules.
fn write_off_prepaid_discount(
    state: &mut crate::capital_structure::CapitalStructureState,
    instruments: &Instruments,
    period: &Period,
    postings: &IndexMap<String, Money>,
    flows: &mut IndexMap<String, crate::capital_structure::CashflowBreakdown>,
) -> Result<()> {
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;

    for (instrument_id, delta) in postings {
        let (Some(instrument), Some(schedule), Some(ledger), Some(breakdown)) = (
            instruments.get(instrument_id),
            state.residual_schedules.get(instrument_id),
            state.oid.get_mut(instrument_id),
            flows.get_mut(instrument_id),
        ) else {
            continue;
        };
        if !instrument.as_any().is::<TermLoan>() {
            continue;
        }
        let ended = crate::capital_structure::oid::ended_on(
            instrument.as_ref(),
            schedule,
            None,
            breakdown.debt_balance,
            period,
        )
        .is_some();
        ledger.prepay(delta.checked_neg(), ended, breakdown)?;
    }
    Ok(())
}

/// Net independent per-source margin steps (`pricing_grid`, `default_interest`,
/// covenant rate increases) into one cumulative delta per effective date before
/// forwarding into `LoanScheduleAdjustments`.
///
/// Preserves single-source opposite-sign conflict detection inside `TermLoan`
/// while allowing independent runtime sources (e.g. a pricing-grid step-down
/// and a default-interest step-up on the same date) to reprice cleanly.
fn net_margin_steps_by_date(
    steps: &[finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep],
    instrument_id: &str,
) -> Result<Vec<finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep>> {
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep;
    use rust_decimal::Decimal;

    let mut by_date = std::collections::BTreeMap::<Date, Decimal>::new();
    for step in steps {
        let entry = by_date.entry(step.date).or_insert(Decimal::ZERO);
        *entry = entry.checked_add(step.delta_bp).ok_or_else(|| {
            crate::error::Error::capital_structure(format!(
                "netted margin step delta for instrument '{instrument_id}' overflowed on {}",
                step.date
            ))
        })?;
    }
    Ok(by_date
        .into_iter()
        .map(|(date, delta_bp)| MarginStep { date, delta_bp })
        .collect())
}

/// Recompile one instrument's residual schedule using every dynamic adjustment
/// currently recorded on `state`.
pub(super) fn rebuild_instrument_schedule(
    state: &crate::capital_structure::CapitalStructureState,
    instrument_id: &str,
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    market_ctx: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    use finstack_quant_valuations::instruments::fixed_income::loan_terms::LoanScheduleAdjustments;
    let netted_margin_steps = net_margin_steps_by_date(
        state
            .margin_steps
            .get(instrument_id)
            .map_or(&[][..], Vec::as_slice),
        instrument_id,
    )?;
    let adjustments = LoanScheduleAdjustments {
        postings: state
            .postings
            .get(instrument_id)
            .map_or(&[][..], Vec::as_slice),
        elections: state
            .coupon_elections
            .get(instrument_id)
            .map_or(&[][..], Vec::as_slice),
        margin_steps: &netted_margin_steps,
        fee_steps: state
            .fee_steps
            .get(instrument_id)
            .map_or(&[][..], Vec::as_slice),
        draw_stop: state.draw_stops.get(instrument_id).copied(),
        accelerated_maturity: state.accelerated_maturities.get(instrument_id).copied(),
    };
    crate::capital_structure::residual_schedule::rebuild_from_adjustments(
        instrument,
        market_ctx,
        as_of,
        &adjustments,
    )
}

/// Start carrying an issued debt's contractual schedule and its discount ledger.
/// Does nothing for a debt whose schedule is already carried.
pub(super) fn open_schedule(
    state: &mut crate::capital_structure::CapitalStructureState,
    instrument_id: &str,
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    period: &Period,
    market_ctx: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<()> {
    if state.residual_schedules.contains_key(instrument_id) {
        return Ok(());
    }
    let schedule = instrument.raw_cashflow_schedule(market_ctx, as_of)?;
    if let Some(ledger) =
        crate::capital_structure::oid::OidLedger::open(instrument, &schedule, period.get_start())?
    {
        state.oid.insert(instrument_id.to_string(), ledger);
    }
    state
        .residual_schedules
        .insert(instrument_id.to_string(), schedule);
    Ok(())
}

/// What a period close's covenant tests recorded and changed.
struct CovenantEnforcement {
    /// Every breach recorded so far, cured or not.
    breaches: Vec<finstack_quant_covenants::CovenantBreach>,
    /// Rate increases imposed or lifted.
    pricing_changes: Vec<LoanPricingChange>,
    /// Instruments whose schedule the caller must rebuild.
    changed_instruments: IndexSet<String>,
}

/// Evaluate maintenance covenants at period close after Pass 2 and apply any
/// enforceable consequences to `state` starting at `period.get_end()` (period `t + 1`).
fn evaluate_and_enforce_covenants(
    state: &mut crate::capital_structure::CapitalStructureState,
    spec: &crate::capital_structure::CapitalStructureCovenantsSpec,
    instruments: &Instruments,
    (context, node_value_types): (
        &EvaluationContext,
        &IndexMap<crate::types::NodeId, crate::types::NodeValueType>,
    ),
    period: &Period,
) -> Result<CovenantEnforcement> {
    use crate::capital_structure::CovenantStatementUnit;
    use crate::evaluator::value::Value;
    use crate::types::NodeValueType;
    use finstack_quant_core::decimal::decimal_to_f64_nearest;
    use finstack_quant_covenants::{
        CovenantConsequence, CovenantMetricId, CovenantMetricSource, CovenantValue,
        MaturityConflictRule, RateConflictRule, SweepConflictRule, TrackingScope,
    };
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use rust_decimal::Decimal;

    struct ContextMetricSource<'a> {
        context: &'a EvaluationContext,
        node_value_types: &'a IndexMap<crate::types::NodeId, NodeValueType>,
        bindings: &'a std::collections::BTreeMap<
            String,
            crate::capital_structure::CovenantObservationBinding,
        >,
    }

    impl CovenantMetricSource for ContextMetricSource<'_> {
        fn get_metric(
            &self,
            metric: &CovenantMetricId,
        ) -> finstack_quant_core::Result<CovenantValue> {
            let name = metric.as_str();
            let binding = self.bindings.get(name).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "No statement binding configured for covenant metric '{name}'"
                ))
            })?;
            let expected = match binding.unit {
                CovenantStatementUnit::Ratio => NodeValueType::Scalar,
                CovenantStatementUnit::Money { currency } => NodeValueType::Monetary { currency },
            };
            if self.node_value_types.get(binding.node.as_str()) != Some(&expected) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Covenant metric '{name}' bound to node '{}' has a missing node or different stated units",
                    binding.node
                )));
            }
            let operand = self.context.get_operand(&binding.node).map_err(|_| {
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                    id: name.to_string(),
                })
            })?;
            match (binding.unit, operand) {
                (CovenantStatementUnit::Ratio, Value::Scalar(v)) if v.is_finite() => {
                    Ok(CovenantValue::Scalar(v))
                }
                (CovenantStatementUnit::Money { currency }, Value::Money(money))
                    if money.currency() == currency =>
                {
                    Ok(CovenantValue::Money(money))
                }
                (_, Value::Unavailable(_)) => Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NotFound {
                        id: name.to_string(),
                    },
                )),
                _ => Err(finstack_quant_core::Error::Validation(format!(
                    "Covenant metric '{name}' bound to node '{}' has invalid, mismatched, or unrepresentable units",
                    binding.node
                ))),
            }
        }
    }

    let Some(mut engine) = state.covenant_engine.take() else {
        return Ok(CovenantEnforcement {
            breaches: Vec::new(),
            pricing_changes: Vec::new(),
            changed_instruments: IndexSet::new(),
        });
    };
    let mut pricing_changes = Vec::new();
    let mut changed_instruments = IndexSet::new();
    let close = crate::capital_structure::period_flows::period_snapshot_date(period);
    let source = ContextMetricSource {
        context,
        node_value_types,
        bindings: &spec.bindings,
    };
    engine
        .evaluate_and_track(&source, close, TrackingScope::Maintenance)
        .map_err(|err| {
            crate::error::Error::capital_structure(format!(
                "covenant evaluation failed in period {}: {err}",
                period.get_id()
            ))
        })?;

    if spec.enforce_consequences && !period.is_actual() {
        // Identify breaches enforceable on `close`: uncured, breach occurred on or
        // before `close`, and any inclusive cure deadline has strictly elapsed.
        // Order independent episodes oldest-first with episode_id tie-breaking.
        let mut enforceable: Vec<(Date, String, Vec<CovenantConsequence>, usize)> = engine
            .active_breaches()
            .into_iter()
            .filter(|b| {
                close >= b.breach_date && b.cure_deadline().is_none_or(|deadline| close > deadline)
            })
            .map(|b| {
                (
                    b.breach_date,
                    b.episode_id.clone(),
                    b.consequences.clone(),
                    b.consequence_applications.len(),
                )
            })
            .collect();
        enforceable.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        // Check RejectConflict rules upfront before recording or mutating state.
        let mut rate_count = 0usize;
        let mut sweep_count = 0usize;
        let mut accel_count = 0usize;
        let mut trap_counts: IndexMap<Option<&str>, usize> = IndexMap::new();
        for (_, _, consequences, _) in &enforceable {
            for consequence in consequences {
                match consequence {
                    CovenantConsequence::RateIncrease { .. } => rate_count += 1,
                    CovenantConsequence::CashSweep { .. } => sweep_count += 1,
                    CovenantConsequence::CashTrap { reserve_id, .. } => {
                        *trap_counts.entry(reserve_id.as_deref()).or_insert(0) += 1;
                    }
                    CovenantConsequence::AccelerateMaturity { .. } => accel_count += 1,
                    _ => {}
                }
            }
        }
        let policy = spec.conflict_policy;
        if policy.rate_increase == RateConflictRule::RejectConflict && rate_count > 1 {
            return Err(crate::error::Error::capital_structure(
                "conflicting rate_increase consequences rejected by conflict_policy",
            ));
        }
        if policy.cash_sweep == SweepConflictRule::RejectConflict && sweep_count > 1 {
            return Err(crate::error::Error::capital_structure(
                "conflicting cash_sweep consequences rejected by conflict_policy",
            ));
        }
        if policy.cash_trap == SweepConflictRule::RejectConflict
            && trap_counts.values().any(|&c| c > 1)
        {
            return Err(crate::error::Error::capital_structure(
                "conflicting cash_trap consequences rejected by conflict_policy",
            ));
        }
        if policy.accelerate_maturity == MaturityConflictRule::RejectConflict && accel_count > 1 {
            return Err(crate::error::Error::capital_structure(
                "conflicting accelerate_maturity consequences rejected by conflict_policy",
            ));
        }

        let next_effective = period.get_end();
        for (_, ep_id, consequences, applied_len) in &enforceable {
            for (action_idx, consequence) in consequences.iter().enumerate() {
                if action_idx >= *applied_len
                    && let CovenantConsequence::AccelerateMaturity { new_maturity } = consequence
                    && *new_maturity < next_effective
                {
                    return Err(crate::error::Error::capital_structure(format!(
                        "accelerated maturity {new_maturity} for episode '{ep_id}' precedes next-period effective date {next_effective}"
                    )));
                }
            }
        }

        let mut block_distributions = false;
        let mut in_default = false;
        let mut sweep_floor_dec = Decimal::ZERO;
        let mut apply_draw_stop = false;
        let mut trapped_reserves_dec: IndexMap<Option<String>, Decimal> = IndexMap::new();
        let mut desired_penalty_bp = Decimal::ZERO;
        let mut desired_accel: Option<Date> = None;

        for (_, ep_id, consequences, _) in &enforceable {
            for consequence in consequences {
                match consequence {
                    CovenantConsequence::Default => {
                        in_default = true;
                        block_distributions = true;
                        apply_draw_stop = true;
                    }
                    CovenantConsequence::RateIncrease { bp_increase } => {
                        desired_penalty_bp = match policy.rate_increase {
                            RateConflictRule::Cumulative => desired_penalty_bp
                                .checked_add(*bp_increase)
                                .ok_or_else(|| {
                                    crate::error::Error::capital_structure(format!(
                                        "cumulative covenant rate increase overflowed after adding {bp_increase} bp"
                                    ))
                                })?,
                            RateConflictRule::MaxRate => desired_penalty_bp.max(*bp_increase),
                            RateConflictRule::RejectConflict => *bp_increase,
                        };
                    }
                    CovenantConsequence::CashSweep { sweep_fraction } => {
                        sweep_floor_dec = match policy.cash_sweep {
                            SweepConflictRule::MaxFraction => sweep_floor_dec.max(*sweep_fraction),
                            SweepConflictRule::RejectConflict => *sweep_fraction,
                        };
                    }
                    CovenantConsequence::BlockDistributions => {
                        block_distributions = true;
                    }
                    CovenantConsequence::DrawStop => {
                        apply_draw_stop = true;
                    }
                    CovenantConsequence::CashTrap {
                        reserve_id,
                        trap_fraction,
                    } => {
                        let entry = trapped_reserves_dec
                            .entry(reserve_id.clone())
                            .or_insert(Decimal::ZERO);
                        *entry = match policy.cash_trap {
                            SweepConflictRule::MaxFraction => (*entry).max(*trap_fraction),
                            SweepConflictRule::RejectConflict => *trap_fraction,
                        };
                    }
                    CovenantConsequence::AccelerateMaturity { new_maturity } => {
                        desired_accel = Some(match (policy.accelerate_maturity, desired_accel) {
                            (MaturityConflictRule::EarliestDate, Some(existing)) => {
                                existing.min(*new_maturity)
                            }
                            _ => *new_maturity,
                        });
                    }
                    // Record-only: recorded below as an applied consequence,
                    // with no mechanical effect on the capital structure.
                    CovenantConsequence::RequireCollateral { .. } => {}
                }
                engine
                    .record_applied_consequence(
                        ep_id,
                        "capital_structure",
                        close,
                        consequence.clone(),
                    )
                    .map_err(|err| {
                        crate::error::Error::capital_structure(format!(
                            "failed recording covenant consequence for '{ep_id}': {err}"
                        ))
                    })?;
            }
        }

        state.active_covenant_flags.default = in_default;
        state.active_covenant_flags.block_distributions = block_distributions;
        state.active_covenant_flags.covenant_sweep_floor = decimal_to_f64_nearest(sweep_floor_dec);
        state.active_covenant_flags.trapped_reserves = trapped_reserves_dec
            .into_iter()
            .map(|(k, v)| (k, decimal_to_f64_nearest(v)))
            .collect();

        // Apply instrument-level adjustments (margin step-up, draw stops,
        // and accelerated maturity) to targeted loans and revolvers.
        for (instrument_id, instrument) in instruments {
            if !spec.consequence_targets.includes(instrument_id)
                || state.unissued.contains(instrument_id)
            {
                continue;
            }
            let any = instrument.as_any();
            let maturity = if let Some(loan) = any.downcast_ref::<TermLoan>() {
                loan.maturity
            } else if let Some(revolver) = any.downcast_ref::<RevolvingCredit>() {
                if !revolver.is_deterministic() {
                    continue;
                }
                revolver.maturity
            } else {
                continue;
            };

            let current_eff_maturity = state
                .accelerated_maturities
                .get(instrument_id)
                .copied()
                .map_or(maturity, |m| m.min(maturity));
            if period.get_end() >= current_eff_maturity {
                continue;
            }

            let mut changed = false;
            let rate_increase = state.set_pricing(LoanPricingChange {
                instrument_id: instrument_id.clone(),
                source: LoanPricingSource::Covenant,
                effective_date: period.get_end(),
                margin_delta_bp: desired_penalty_bp,
                commitment_fee_delta_bp: Decimal::ZERO,
            })?;
            if let Some(change) = rate_increase {
                pricing_changes.push(change);
                changed = true;
            }

            if apply_draw_stop {
                if !state.draw_stops.contains_key(instrument_id) {
                    state
                        .draw_stops
                        .insert(instrument_id.clone(), period.get_end());
                    changed = true;
                }
            } else if state.draw_stops.shift_remove(instrument_id).is_some() {
                changed = true;
            }

            if let Some(target_mat) = desired_accel
                && target_mat < current_eff_maturity
            {
                state
                    .accelerated_maturities
                    .insert(instrument_id.clone(), target_mat);
                changed = true;
            }

            if changed {
                changed_instruments.insert(instrument_id.clone());
            }
        }
    }

    let breaches = engine.breach_history.clone();
    state.covenant_engine = Some(engine);
    Ok(CovenantEnforcement {
        breaches,
        pricing_changes,
        changed_instruments,
    })
}

pub(crate) fn resolve_opening_balance(
    instrument: &(dyn finstack_quant_cashflows::CashflowProvider + Send + Sync),
    market_ctx: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
    period_start: Date,
) -> Result<Money> {
    let schedule = instrument.raw_cashflow_schedule(market_ctx, as_of)?;
    crate::capital_structure::period_flows::scheduled_opening_principal(&schedule, period_start)
}

/// One period's contractual capital-structure reading.
struct ContractualFlows {
    /// Debt-service breakdown per instrument.
    flows: IndexMap<String, crate::capital_structure::CashflowBreakdown>,
    /// Distress cash rows of the period, outside debt service.
    distress: Vec<crate::capital_structure::DistressCashflow>,
}

fn compute_contractual_flows(
    instruments: &Instruments,
    cs_state: &mut crate::capital_structure::CapitalStructureState,
    period: &Period,
    market_ctx: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<ContractualFlows> {
    use crate::capital_structure::oid::ended_on;
    use crate::capital_structure::period_flows::{
        SuppliedSchedule, is_debt_kind, period_distress_cash, period_flows_with_postings,
    };
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;

    let mut flows = IndexMap::new();
    let mut distress = Vec::new();
    for (instrument_id, instrument) in instruments {
        // The run seeds every opening balance and each period carries its
        // close forward, so a missing one is a broken invariant.
        let opening_balance = cs_state
            .opening_balances
            .get(instrument_id)
            .copied()
            .ok_or_else(|| {
                crate::error::Error::capital_structure(format!(
                    "instrument '{instrument_id}' has no opening balance in period {}",
                    period.get_id()
                ))
            })?;
        let is_debt = is_debt_kind(instrument.key())?;
        let unissued = cs_state.unissued.contains(instrument_id);
        if is_debt && !unissued {
            open_schedule(
                cs_state,
                instrument_id,
                instrument.as_ref(),
                period,
                market_ctx,
                as_of,
            )?;
        }
        // A residual schedule is rebuilt from the instrument's own rows and
        // keeps their holder perspective.
        let nothing = unissued
            .then(|| no_cashflows(opening_balance.currency(), period))
            .transpose()?;
        let residual = nothing
            .as_ref()
            .or_else(|| cs_state.residual_schedules.get(instrument_id.as_str()))
            .map(SuppliedSchedule::holder);
        let (mut breakdown, closing_balance, _) = period_flows_with_postings(
            instrument.as_ref(),
            period,
            opening_balance,
            market_ctx,
            as_of,
            residual,
            cs_state
                .postings
                .get(instrument_id)
                .map_or(&[], Vec::as_slice),
        )?;
        let raw;
        let source = match residual {
            Some(supplied) => supplied,
            None => {
                raw = instrument.raw_cashflow_schedule(market_ctx, as_of)?;
                SuppliedSchedule::holder(&raw)
            }
        };
        distress.extend(period_distress_cash(
            instrument_id.as_str(),
            is_debt,
            source,
            period,
        ));
        let residual = residual.map(|supplied| supplied.schedule);
        if let (Some(schedule), Some(ledger)) = (residual, cs_state.oid.get_mut(instrument_id)) {
            let ended = ended_on(
                instrument.as_ref(),
                schedule,
                cs_state.accelerated_maturities.get(instrument_id).copied(),
                closing_balance,
                period,
            );
            ledger.amortize(period, ended, &mut breakdown)?;
        } else if unissued && instrument.as_any().is::<TermLoan>() {
            // The components exist from the start, so formulas may name them.
            let zero = Money::zero(opening_balance.currency());
            breakdown.oid_amortization = Some(zero);
            breakdown.oid_write_off = Some(zero);
            breakdown.unamortized_oid = Some(zero);
        }
        // Every instrument has dated principal claims for the period: a
        // borrowing's scheduled repayments, and none for a hedge, whose
        // notional is not borrowed principal.
        let principal_claims = residual.map_or_else(Vec::new, |schedule| {
            crate::capital_structure::period_flows::period_principal_claims(schedule, period)
        });
        cs_state.set_period_principal_flows(instrument_id.clone(), period, principal_claims)?;

        flows.insert(instrument_id.to_string(), breakdown);
        cs_state.set_closing_balance(instrument_id.to_string(), closing_balance);
    }
    Ok(ContractualFlows { flows, distress })
}

/// The schedule of debt that has not been issued.
fn no_cashflows(
    currency: finstack_quant_core::currency::Currency,
    period: &Period,
) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
    };
    Ok(CashFlowSchedule::from_flows(
        Vec::new(),
        Some(Opening {
            opening_date: period.get_start(),
            balance: finstack_quant_core::money::Money::zero(currency),
            through_date: period.get_end() - time::Duration::days(1),
        }),
        CashFlowMeta::new(CashflowRepresentation::NoResidual),
    )?)
}

/// Build the reporting-FX context for one period's `cs.*` totals.
///
/// Aggregated `cs.*` cash items and balances convert on the inclusive
/// period-end snapshot (`period.get_end() - 1 day` under half-open `[start, end)`)
/// with `CapitalStructureSpec.fx_policy`. There is no default policy: a
/// cross-currency conversion without one is an error. Per-flow FX is not
/// applied here.
fn build_fx_context<'a>(
    model: &FinancialModelSpec,
    market_ctx: &'a finstack_quant_core::market_data::context::MarketContext,
    period: &Period,
) -> crate::error::Result<Option<CsTotalsContext<'a>>> {
    let Some(cs_spec) = model.capital_structure.as_ref() else {
        return Ok(None);
    };
    let reporting_currency = model.capital_structure_currency()?;
    let fx_matrix = market_ctx.fx();
    let fx_policy = cs_spec.fx_policy;
    let snapshot_date = crate::capital_structure::period_flows::period_snapshot_date(period);
    Ok(Some(CsTotalsContext {
        reporting_currency,
        fx_matrix,
        fx_policy,
        snapshot_date,
    }))
}

struct CsTotalsContext<'a> {
    reporting_currency: Option<finstack_quant_core::currency::Currency>,
    fx_matrix: Option<&'a std::sync::Arc<finstack_quant_core::money::fx::FxMatrix>>,
    fx_policy: Option<crate::types::CapitalFxPolicy>,
    snapshot_date: finstack_quant_core::dates::Date,
}

fn recompute_cs_totals(
    cashflows: &mut crate::capital_structure::CapitalStructureCashflows,
    period_id: PeriodId,
    fx_ctx: Option<&CsTotalsContext<'_>>,
) -> crate::error::Result<()> {
    use finstack_quant_core::currency::Currency;

    let mut totals_by_currency: IndexMap<Currency, crate::capital_structure::CashflowBreakdown> =
        IndexMap::new();
    cashflows.totals.clear();
    cashflows.totals_by_currency.clear();
    cashflows.reporting_currency = None;

    for breakdown in cashflows
        .by_instrument
        .values()
        .filter_map(|pm| pm.get(&period_id))
    {
        let currency = breakdown.interest_expense_cash.currency();
        let entry = totals_by_currency.entry(currency).or_insert_with(|| {
            crate::capital_structure::CashflowBreakdown::with_currency(currency)
        });

        accumulate(entry, breakdown, Ok)?;
    }

    for (currency, breakdown) in &totals_by_currency {
        let mut period_map = IndexMap::new();
        period_map.insert(period_id, breakdown.clone());
        cashflows.totals_by_currency.insert(*currency, period_map);
    }

    if totals_by_currency.len() == 1 && fx_ctx.and_then(|ctx| ctx.reporting_currency).is_none() {
        if let Some((&currency, breakdown)) = totals_by_currency.iter().next() {
            cashflows.reporting_currency = Some(currency);
            cashflows.totals.insert(period_id, breakdown.clone());
        }
        return Ok(());
    }

    cashflows.fx_conversions.shift_remove(&period_id);
    cashflows.consolidation_unavailable.shift_remove(&period_id);
    let Some(ctx) = fx_ctx else {
        return Ok(());
    };
    let Some(rc) = ctx.reporting_currency else {
        // More than one native currency and no target currency: only the
        // per-instrument and native-currency scopes exist.
        let reason = if totals_by_currency.is_empty() {
            "the capital structure has no instrument and no reporting currency is set"
        } else {
            "the instruments are in more than one currency and no reporting currency is set"
        };
        cashflows
            .consolidation_unavailable
            .insert(period_id, reason.to_string());
        return Ok(());
    };
    cashflows.reporting_currency = Some(rc);

    // One period-close rate per native currency. A missing quote leaves the
    // consolidated scope unavailable; the native scopes are already stored.
    let mut rates: IndexMap<Currency, f64> = IndexMap::new();
    let mut records = Vec::new();
    for &currency in totals_by_currency.keys() {
        if currency == rc {
            continue;
        }
        if ctx.fx_policy.is_none() {
            return Err(crate::error::Error::capital_structure(format!(
                "Cannot convert {currency} to reporting currency {rc}: \
                 capital_structure.fx_policy is not set. Choose `period_end` explicitly."
            )));
        }
        match crate::capital_structure::integration::period_close_rate(
            currency,
            rc,
            ctx.snapshot_date,
            ctx.fx_matrix,
        ) {
            Ok(record) => {
                rates.insert(currency, record.rate);
                records.push(record);
            }
            Err(reason) => {
                cashflows
                    .consolidation_unavailable
                    .insert(period_id, reason);
                return Ok(());
            }
        }
    }
    let mut converted_total = crate::capital_structure::CashflowBreakdown::with_currency(rc);
    for (currency, breakdown) in &totals_by_currency {
        match rates.get(currency) {
            None => accumulate(&mut converted_total, breakdown, Ok)?,
            Some(&rate) => accumulate(&mut converted_total, breakdown, |money| {
                Ok(Money::new(money.amount() * rate, rc)?)
            })?,
        }
    }
    cashflows.totals.insert(period_id, converted_total);
    if !records.is_empty() {
        cashflows.fx_conversions.insert(period_id, records);
    }

    Ok(())
}

/// Add every component of `source` into `total`, passing each amount through
/// `convert` first (identity for same-currency sums, FX for reporting totals).
fn accumulate(
    total: &mut crate::capital_structure::CashflowBreakdown,
    source: &crate::capital_structure::CashflowBreakdown,
    convert: impl Fn(Money) -> crate::error::Result<Money>,
) -> crate::error::Result<()> {
    total.interest_expense_cash = total
        .interest_expense_cash
        .checked_add(convert(source.interest_expense_cash)?)?;
    total.interest_expense_pik = total
        .interest_expense_pik
        .checked_add(convert(source.interest_expense_pik)?)?;
    total.principal_payment = total
        .principal_payment
        .checked_add(convert(source.principal_payment)?)?;
    total.fees = total.fees.checked_add(convert(source.fees)?)?;
    total.debt_balance = total
        .debt_balance
        .checked_add(convert(source.debt_balance)?)?;
    total.accrued_interest = total
        .accrued_interest
        .checked_add(convert(source.accrued_interest)?)?;
    let mut income = total.interest_income_cash_or_zero();
    income = income.checked_add(convert(source.interest_income_cash_or_zero())?)?;
    total.interest_income_cash = Some(income);
    // Opening balance and principal components; one the source does not
    // record leaves the total untouched.
    for (total, part) in total
        .audit_detail_mut()
        .into_iter()
        .zip(source.audit_detail())
    {
        crate::capital_structure::add_optional_money(total, part.map(&convert).transpose()?)?;
    }
    Ok(())
}

fn merge_updated_flows(
    cs_cashflows: &mut crate::capital_structure::CapitalStructureCashflows,
    updated_flows: &IndexMap<String, crate::capital_structure::CashflowBreakdown>,
    period_id: PeriodId,
) {
    for (inst_id, breakdown) in updated_flows {
        cs_cashflows
            .by_instrument
            .entry(inst_id.clone())
            .or_default()
            .insert(period_id, breakdown.clone());
    }
}

#[cfg(test)]
mod opening_tests {
    use super::resolve_opening_balance;
    use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::cashflow::CashFlowParams;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use time::Month;

    struct ScheduleInstrument {
        schedule: CashFlowSchedule,
    }

    impl finstack_quant_cashflows::CashflowScheduleSource for ScheduleInstrument {
        fn raw_cashflow_schedule(
            &self,
            _curves: &MarketContext,
            _as_of: Date,
        ) -> finstack_quant_core::Result<CashFlowSchedule> {
            Ok(self.schedule.clone())
        }
    }

    /// First-period opening must use the same half-open `< start` snapshot as
    /// period flows. A coupon/amort dated on the first period start belongs
    /// to that period, so opening is the pre-payment outstanding.
    #[test]
    fn first_period_opening_excludes_coupon_dated_on_period_start() {
        let issue = Date::from_calendar_date(2024, Month::October, 1).expect("valid date");
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let coupon_date = period_start;

        let instrument = ScheduleInstrument {
            schedule: CashFlowSchedule::from_flows(
                vec![
                    {
                        let cash = Money::from((-1_000_000_i64, Currency::USD));
                        CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                            .with_principal(
                                finstack_quant_core::money::Money::zero(cash.currency()),
                                issue,
                            )
                            .build()
                            .expect("valid cashflow")
                    },
                    CashFlowParams::new(
                        coupon_date,
                        None,
                        Money::from((-20_000_i64, Currency::USD)),
                        CFKind::Fixed,
                        0.25,
                        Some(0.08),
                    )
                    .with_accrual(
                        finstack_quant_core::cashflow::CashFlowAccrual::new(
                            issue,
                            coupon_date,
                            DayCount::Act365F,
                            None,
                            Default::default(),
                        )
                        .expect("original coupon period"),
                    )
                    .build()
                    .expect("valid cashflow"),
                    {
                        let cash = Money::from((100_000_i64, Currency::USD));
                        CashFlowParams::new(
                            coupon_date,
                            None,
                            cash,
                            CFKind::Amortization,
                            0.0,
                            None,
                        )
                        .with_principal(cash.checked_neg(), coupon_date)
                        .build()
                        .expect("valid cashflow")
                    },
                ],
                Some(finstack_quant_cashflows::builder::Opening {
                    opening_date: issue,
                    balance: finstack_quant_core::money::Money::new(1_000_000.0, Currency::USD)
                        .expect("valid notional fixture"),
                    through_date: period_start,
                }),
                CashFlowMeta {
                    issue_date: Some(issue),
                    ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    )
                },
            )
            .expect("valid schedule fixture"),
        };

        let market_ctx = MarketContext::new();
        let opening = resolve_opening_balance(&instrument, &market_ctx, issue, period_start)
            .expect("opening balance");

        assert_eq!(
            opening.amount(),
            1_000_000.0,
            "opening must be the pre-payment outstanding, not the post-amort snapshot on period.get_start()"
        );
        assert_eq!(opening.currency(), Currency::USD);
    }

    #[test]
    fn first_period_opening_without_funding_uses_pre_event_face() {
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("valid date");
        for (issue, expected) in [
            (
                Date::from_calendar_date(2024, Month::January, 1).expect("issue"),
                100.0,
            ),
            (period_start, 100.0),
            (
                Date::from_calendar_date(2025, Month::January, 15).expect("issue"),
                0.0,
            ),
        ] {
            let instrument = ScheduleInstrument {
                schedule: CashFlowSchedule::from_flows(
                    vec![{
                        let cash = Money::from((100_i64, Currency::USD));
                        CashFlowParams::new(maturity, None, cash, CFKind::Notional, 0.0, None)
                            .with_principal(cash.checked_neg(), maturity)
                            .build()
                            .expect("valid cashflow")
                    }],
                    Some(finstack_quant_cashflows::builder::Opening {
                        opening_date: issue,
                        balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                            .expect("face"),
                        through_date: maturity,
                    }),
                    CashFlowMeta {
                        issue_date: Some(issue),
                        ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                        )
                    },
                )
                .expect("valid schedule fixture"),
            };
            let opening = resolve_opening_balance(
                &instrument,
                &MarketContext::new(),
                period_start,
                period_start,
            )
            .expect("opening principal");
            assert_eq!(opening.amount(), expected, "issue={issue}");
        }
    }

    #[test]
    fn first_period_opening_without_funding_does_not_apply_boundary_amortization() {
        let period_start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let instrument = ScheduleInstrument {
            schedule: CashFlowSchedule::from_flows(
                vec![{
                    let cash = Money::from((20_i64, Currency::USD));
                    CashFlowParams::new(period_start, None, cash, CFKind::Amortization, 0.0, None)
                        .with_principal(cash.checked_neg(), period_start)
                        .build()
                        .expect("valid cashflow")
                }],
                Some(finstack_quant_cashflows::builder::Opening {
                    opening_date: period_start,
                    balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("face"),
                    through_date: period_start,
                }),
                CashFlowMeta {
                    issue_date: Some(
                        Date::from_calendar_date(2024, Month::January, 1).expect("issue"),
                    ),
                    ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    )
                },
            )
            .expect("valid schedule fixture"),
        };
        let opening = resolve_opening_balance(
            &instrument,
            &MarketContext::new(),
            period_start,
            period_start,
        )
        .expect("opening principal");
        assert_eq!(opening.amount(), 100.0);
    }
}

#[cfg(test)]
mod fx_policy_tests {
    use super::build_fx_context;
    use crate::types::{CapitalStructureSpec, FinancialModelSpec};
    use finstack_quant_core::dates::{Period, PeriodId};
    use finstack_quant_core::market_data::context::MarketContext;

    #[test]
    fn omitted_fx_policy_has_no_default() {
        let period = Period::new(
            PeriodId::quarter(2025, 1).expect("valid period fixture"),
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            false,
        )
        .expect("canonical period");
        let mut model = FinancialModelSpec::new(
            "fx-default",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![period.clone()],
            )
            .expect("valid period plan"),
        );
        model.capital_structure = Some(CapitalStructureSpec {
            debt_instruments: vec![],
            meta: indexmap::IndexMap::new(),
            reporting_currency: None,
            fx_policy: None,
            waterfall: None,
            covenants: None,
            pricing_grids: Vec::new(),
            default_rate: None,
            refinancings: Vec::new(),
        });

        let market_ctx = MarketContext::new();
        let ctx = build_fx_context(&model, &market_ctx, &period)
            .expect("valid currencies")
            .expect("capital structure is present");
        assert_eq!(
            ctx.fx_policy, None,
            "an omitted fx_policy is not replaced by PeriodEnd"
        );
    }
}

#[cfg(test)]
mod election_tests {
    use super::{Instruments, settle_postings};
    use crate::capital_structure::{CapitalStructureState, PikElectionSpec, PikToggleSpec};
    use finstack_quant_cashflows::builder::CouponType;
    use finstack_quant_core::dates::{Period, PeriodId};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use std::sync::Arc;
    use time::macros::date;

    /// An election's duration is counted from its dates, so settling a
    /// period again, in any number of retries, counts each coupon period
    /// once and reaches the same decision.
    #[test]
    fn a_period_settled_again_makes_the_same_election() {
        // The example loan pays quarterly from 1 January 2024.
        let mut loan = TermLoan::example().expect("term loan");
        loan.id = "TL".into();
        let mut instruments = Instruments::new();
        instruments.insert("TL".into(), Arc::new(loan));
        let toggle = PikToggleSpec {
            liquidity_metric: "liquidity".into(),
            threshold: 1.0,
            elections: vec![PikElectionSpec {
                instrument_id: "TL".into(),
                pik_fraction: rust_decimal::Decimal::ONE,
                min_coupon_periods: 2,
                notice_days: 0,
                pik_margin_step_bp: rust_decimal::Decimal::ZERO,
            }],
        };
        let market = MarketContext::new();
        let mut state = CapitalStructureState::new();
        let mut settle = |quarter: u8, request: bool| {
            let period = Period::new(
                PeriodId::quarter(2024, quarter).expect("quarter"),
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                false,
            )
            .expect("canonical period");
            for _ in 0..3 {
                settle_postings(
                    &mut state,
                    &instruments,
                    Some(&toggle),
                    &period,
                    (&market, date!(2024 - 01 - 01)),
                    super::PeriodChanges {
                        postings: &indexmap::IndexMap::new(),
                        pik_request: Some(request),
                    },
                )
                .expect("settlement");
            }
            state
                .coupon_elections
                .get("TL")
                .map(|ledger| {
                    ledger
                        .iter()
                        .map(|made| (made.effective_date, made.coupon_type))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        let pik = (date!(2024 - 04 - 01), CouponType::Pik);
        // A request for PIK in the first quarter covers periods from 1 April.
        assert_eq!(settle(1, true), vec![pik]);
        // One coupon period has run by 1 July: the minimum of two holds.
        assert_eq!(settle(2, false), vec![pik]);
        // Two have run by 1 October: the election ends there.
        assert_eq!(
            settle(3, false),
            vec![pik, (date!(2024 - 10 - 01), CouponType::Cash)]
        );
    }
}

#[cfg(test)]
mod consolidation_tests {
    use super::{CsTotalsContext, recompute_cs_totals};
    use crate::capital_structure::{
        CapitalStructureCashflows, CashflowBreakdown, CsComponent, CsScope,
    };
    use crate::types::CapitalFxPolicy;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use std::sync::Arc;
    use time::macros::date;

    fn money(amount: i64, currency: Currency) -> Money {
        Money::from((amount, currency))
    }

    /// EUR 40 of scheduled and EUR 10 of sweep principal on one loan, USD 20
    /// of scheduled principal on another.
    fn two_currency_period(period: PeriodId) -> CapitalStructureCashflows {
        let mut cashflows = CapitalStructureCashflows::new();
        let mut euro = CashflowBreakdown::with_currency(Currency::EUR);
        euro.principal_payment = money(50, Currency::EUR);
        euro.scheduled_principal = Some(money(40, Currency::EUR));
        euro.sweep_prepayment = Some(money(10, Currency::EUR));
        let mut dollar = CashflowBreakdown::with_currency(Currency::USD);
        dollar.principal_payment = money(20, Currency::USD);
        dollar.scheduled_principal = Some(money(20, Currency::USD));
        dollar.sweep_prepayment = Some(money(0, Currency::USD));
        for (id, breakdown) in [("EUR-TL", euro), ("USD-TL", dollar)] {
            cashflows
                .by_instrument
                .entry(id.into())
                .or_default()
                .insert(period, breakdown);
        }
        cashflows
    }

    fn matrix(quotes: &[(Currency, Currency, f64)]) -> Arc<FxMatrix> {
        let provider = SimpleFxProvider::new();
        provider.set_quotes(quotes).expect("quotes");
        Arc::new(FxMatrix::new(Arc::new(provider), None))
    }

    /// The record's example: at USD 1.20 per EUR the structure consolidates
    /// to USD 80 of principal, USD 68 scheduled and USD 12 of sweep, and the
    /// conversion is retained with its pair, rate, date and source.
    #[test]
    fn native_totals_consolidate_at_the_period_close_rate() {
        let period = PeriodId::quarter(2025, 1).expect("quarter");
        let close = date!(2025 - 03 - 31);
        let fx = matrix(&[(Currency::EUR, Currency::USD, 1.2)]);
        let mut cashflows = two_currency_period(period);
        recompute_cs_totals(
            &mut cashflows,
            period,
            Some(&CsTotalsContext {
                reporting_currency: Some(Currency::USD),
                fx_matrix: Some(&fx),
                fx_policy: Some(CapitalFxPolicy::PeriodEnd),
                snapshot_date: close,
            }),
        )
        .expect("consolidation");

        let read = |component, scope: CsScope| {
            cashflows
                .get_money(component, &scope, &period)
                .expect("reported amount")
        };
        // Per-instrument and native-currency scopes are in their own currency.
        assert_eq!(
            read(
                CsComponent::PrincipalPayment,
                CsScope::Instrument("EUR-TL".into())
            ),
            money(50, Currency::EUR)
        );
        assert_eq!(
            read(
                CsComponent::SweepPrepayment,
                CsScope::NativeTotal(Currency::EUR)
            ),
            money(10, Currency::EUR)
        );
        assert_eq!(
            read(
                CsComponent::PrincipalPayment,
                CsScope::NativeTotal(Currency::USD)
            ),
            money(20, Currency::USD)
        );
        // The consolidated scope reconciles: 68 + 12 = 80.
        assert_eq!(
            read(CsComponent::PrincipalPayment, CsScope::Consolidated),
            money(80, Currency::USD)
        );
        assert_eq!(
            read(CsComponent::ScheduledPrincipal, CsScope::Consolidated),
            money(68, Currency::USD)
        );
        assert_eq!(
            read(CsComponent::SweepPrepayment, CsScope::Consolidated),
            money(12, Currency::USD)
        );
        // A component no breakdown recorded is unknown, not zero.
        assert!(
            cashflows
                .get_money(
                    CsComponent::MandatoryPrepayment,
                    &CsScope::Consolidated,
                    &period
                )
                .is_err()
        );
        let records = &cashflows.fx_conversions[&period];
        assert_eq!(records.len(), 1);
        assert_eq!(
            (
                records[0].from,
                records[0].to,
                records[0].rate,
                records[0].date
            ),
            (Currency::EUR, Currency::USD, 1.2, close)
        );
        assert_eq!(records[0].source, "direct");
        assert!(cashflows.consolidation_unavailable.is_empty());
    }

    /// Distress cash is a signed component of every scope: the EUR loan pays
    /// EUR 15 of recovery (company cash EUR -15) and the USD loan receives a
    /// USD 7 protection payment; at USD 1.20 per EUR the consolidated
    /// distress cash is USD -11, while principal stays USD 80.
    #[test]
    fn distress_cash_is_carried_into_native_and_consolidated_totals() {
        let period = PeriodId::quarter(2025, 1).expect("quarter");
        let fx = matrix(&[(Currency::EUR, Currency::USD, 1.2)]);
        let mut cashflows = two_currency_period(period);
        for (id, amount) in [
            ("EUR-TL", money(-15, Currency::EUR)),
            ("USD-TL", money(7, Currency::USD)),
        ] {
            cashflows.by_instrument[id]
                .get_mut(&period)
                .expect("breakdown")
                .distress_cash = Some(amount);
        }
        recompute_cs_totals(
            &mut cashflows,
            period,
            Some(&CsTotalsContext {
                reporting_currency: Some(Currency::USD),
                fx_matrix: Some(&fx),
                fx_policy: Some(CapitalFxPolicy::PeriodEnd),
                snapshot_date: date!(2025 - 03 - 31),
            }),
        )
        .expect("consolidation");
        let read = |component, scope: CsScope| {
            cashflows
                .get_money(component, &scope, &period)
                .expect("reported amount")
        };
        assert_eq!(
            read(
                CsComponent::DistressCash,
                CsScope::Instrument("EUR-TL".into())
            ),
            money(-15, Currency::EUR)
        );
        assert_eq!(
            read(
                CsComponent::DistressCash,
                CsScope::NativeTotal(Currency::USD)
            ),
            money(7, Currency::USD)
        );
        assert_eq!(
            read(CsComponent::DistressCash, CsScope::Consolidated),
            money(-11, Currency::USD)
        );
        assert_eq!(
            read(CsComponent::PrincipalPayment, CsScope::Consolidated),
            money(80, Currency::USD)
        );
    }

    /// A missing quote leaves the consolidated scope unavailable, with the
    /// reason, while the native scopes are reported as usual.
    #[test]
    fn a_missing_quote_makes_only_the_consolidated_scope_unavailable() {
        let period = PeriodId::quarter(2025, 1).expect("quarter");
        let fx = matrix(&[(Currency::GBP, Currency::USD, 1.3)]);
        let mut cashflows = two_currency_period(period);
        recompute_cs_totals(
            &mut cashflows,
            period,
            Some(&CsTotalsContext {
                reporting_currency: Some(Currency::USD),
                fx_matrix: Some(&fx),
                fx_policy: Some(CapitalFxPolicy::PeriodEnd),
                snapshot_date: date!(2025 - 03 - 31),
            }),
        )
        .expect("native totals still form");
        assert!(cashflows.totals.is_empty());
        assert!(cashflows.fx_conversions.is_empty());
        assert_eq!(cashflows.reporting_currency, Some(Currency::USD));
        let reason = &cashflows.consolidation_unavailable[&period];
        assert!(reason.contains("EUR/USD"), "{reason}");
        let error = cashflows
            .get_money(
                CsComponent::PrincipalPayment,
                &CsScope::Consolidated,
                &period,
            )
            .expect_err("unavailable consolidated total")
            .to_string();
        assert!(error.contains("unavailable"), "{error}");
        assert_eq!(
            cashflows
                .get_money(
                    CsComponent::PrincipalPayment,
                    &CsScope::NativeTotal(Currency::EUR),
                    &period
                )
                .expect("native total"),
            money(50, Currency::EUR)
        );

        // Without an explicit policy a cross-currency consolidation is an
        // error, never a default.
        let mut cashflows = two_currency_period(period);
        let error = recompute_cs_totals(
            &mut cashflows,
            period,
            Some(&CsTotalsContext {
                reporting_currency: Some(Currency::USD),
                fx_matrix: Some(&fx),
                fx_policy: None,
                snapshot_date: date!(2025 - 03 - 31),
            }),
        )
        .expect_err("no policy")
        .to_string();
        assert!(error.contains("fx_policy is not set"), "{error}");
    }
}
