use super::period_helpers::SimulationPeriod;
use super::simulate_period::simulate_period;
use super::state::{SimulationState, StateTemplate, WRITEDOWN_DE_MINIMIS};
use crate::structured_credit::types::{
    CallScope, CoverageTestType, LossRecognition, StructuredCredit, TrancheCashflows,
    TrancheSeniority, Waterfall,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::HolidayCalendar;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, TenorUnit, adjust,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use super::diagnostics::{CallDecision, WaterfallObservations};
use super::*;

/// Record a residual principal distribution to a tranche at deal end: appends
/// the flow to the tranche's cashflows and principal flows and bumps its
/// `total_principal`. No-op if the tranche has no results entry. Shared by the
/// excess-spread and controlled-accumulation terminal sweeps and the call
/// residual. Cash reaching an equity tranche first pays the manager's
/// incentive share of the part above the equity hurdle, booked as a fee of
/// the last simulated period.
fn append_residual_principal(
    state: &mut SimulationState<'_>,
    tranche_id: &str,
    amount: Money,
    date: Date,
    source: NonWaterfallSource,
) -> Result<()> {
    let is_equity = state.tranches.tranches.iter().any(|tranche| {
        tranche.id.as_str() == tranche_id && tranche.seniority == TrancheSeniority::Equity
    });
    let zero = Money::from((0_i64, state.currency));
    let mut incentive_fee = zero;
    let amount = match (is_equity, state.incentive_fee) {
        (true, Some(spec)) => {
            let shortfall = state
                .equity_history()?
                .hurdle_shortfall(date, amount, spec.hurdle_irr)?
                .amount();
            let fee = (amount.amount() - shortfall).max(0.0) * spec.share;
            if fee > 0.0 {
                let fee = Money::from_model_value(fee, state.currency)?;
                if let Some(last) = state.period_diagnostics.last_mut() {
                    last.fees_paid = last.fees_paid.checked_add(fee)?;
                }
                incentive_fee = fee;
                amount.checked_sub(fee)?
            } else {
                amount
            }
        }
        _ => amount,
    };
    if let Some(res) = state.results.get_mut(tranche_id) {
        res.cashflows.push((date, amount));
        res.principal_flows.push((date, amount));
        res.total_principal = res.total_principal.checked_add(amount)?;
    }
    state.record_non_waterfall(NonWaterfallPayment {
        incentive_fee,
        ..NonWaterfallPayment::new(date, tranche_id, source, zero, amount)
    });
    Ok(())
}

/// At legal termination retained interest pays deferred coupons, then reaches
/// the residual holder. An active cash-trap rule first applies it to debt par.
/// Cash is never extinguished merely because a trap remains breached.
fn release_spread_account(
    state: &mut SimulationState<'_>,
    instrument: &StructuredCredit,
) -> Result<()> {
    let mut remaining = state
        .spread_account
        .checked_add(state.undistributed_interest)?
        .amount();
    let trapped = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.excess_spread.as_ref())
        .and_then(|spec| spec.trap_loss_decimal)
        .is_some_and(|threshold| {
            state.original_pool_balance.amount() > 0.0
                && state.cumulative_realized_loss / state.original_pool_balance.amount()
                    >= threshold
        })
        || state
            .tranche_triggers
            .iter()
            .any(|saved| saved.trigger.breach_date.is_some());
    let date = state.prev_date.unwrap_or(state.closing_date);
    let mut order: Vec<_> = (0..state.tranches.tranches.len()).collect();
    order.sort_by_key(|&i| state.tranches.tranches[i].payment_priority);
    for i in &order {
        let tranche = &state.tranches.tranches[*i];
        if tranche.seniority == TrancheSeniority::Equity {
            continue;
        }
        let id = tranche.id.to_string();
        let deferred = state
            .deferred_interest
            .get(&id)
            .map_or(0.0, |amount| amount.amount());
        let interest = remaining.min(deferred).max(0.0);
        if interest > 0.0 {
            append_terminal_interest(
                state,
                &id,
                Money::from_model_value(interest, state.currency)?,
                date,
            )?;
            state.deferred_interest.insert(
                id.clone(),
                Money::from_model_value(deferred - interest, state.currency)?,
            );
            remaining -= interest;
        }
        if trapped {
            let balance = state.tranche_balances[&id].amount();
            let principal = remaining.min(balance).max(0.0);
            if principal > 0.0 {
                append_residual_principal(
                    state,
                    &id,
                    Money::from_model_value(principal, state.currency)?,
                    date,
                    NonWaterfallSource::SpreadAccountRelease,
                )?;
                state.tranche_balances.insert(
                    id,
                    Money::from_model_value(balance - principal, state.currency)?,
                );
                remaining -= principal;
            }
        }
    }
    if remaining > 0.0
        && let Some(&i) = order.last()
    {
        let id = state.tranches.tranches[i].id.to_string();
        append_terminal_interest(
            state,
            &id,
            Money::from_model_value(remaining, state.currency)?,
            date,
        )?;
    }
    state.spread_account = Money::from((0_i64, state.currency));
    state.undistributed_interest = Money::from((0_i64, state.currency));
    Ok(())
}

fn append_terminal_interest(
    state: &mut SimulationState<'_>,
    id: &str,
    amount: Money,
    date: Date,
) -> Result<()> {
    if let Some(result) = state.results.get_mut(id) {
        result.cashflows.push((date, amount));
        result.interest_flows.push((date, amount));
        result.total_interest = result.total_interest.checked_add(amount)?;
    }
    let zero = Money::from((0_i64, state.currency));
    state.record_non_waterfall(NonWaterfallPayment::new(
        date,
        id,
        NonWaterfallSource::SpreadAccountRelease,
        amount,
        zero,
    ));
    Ok(())
}

/// Distribute terminal capital by note priority, then pay residual capital.
/// Principal collections cannot cure a deferred coupon without an explicit transfer.
fn distribute_terminal_principal(
    state: &mut SimulationState<'_>,
    amount: Money,
    date: Date,
    source: NonWaterfallSource,
) -> Result<()> {
    let mut remaining = amount.amount();
    let mut order: Vec<_> = (0..state.tranches.tranches.len()).collect();
    order.sort_by_key(|&i| state.tranches.tranches[i].payment_priority);
    for &i in &order {
        let id = state.tranches.tranches[i].id.to_string();
        let balance = state.tranche_balances[&id].amount();
        let paid = remaining.min(balance).max(0.0);
        if paid > 0.0 {
            append_residual_principal(
                state,
                &id,
                Money::from_model_value(paid, state.currency)?,
                date,
                source,
            )?;
            state
                .tranche_balances
                .insert(id, Money::from_model_value(balance - paid, state.currency)?);
            remaining -= paid;
        }
    }
    if remaining > 0.0
        && let Some(&i) = order.last()
    {
        let id = state.tranches.tranches[i].id.to_string();
        append_residual_principal(
            state,
            &id,
            Money::from_model_value(remaining, state.currency)?,
            date,
            source,
        )?;
    }
    Ok(())
}

/// Release funded reserves into principal at legal termination.
fn release_reserve_account(state: &mut SimulationState<'_>) -> Result<()> {
    let date = state.prev_date.unwrap_or(state.closing_date);
    if state.reserve_covers_principal_at_final {
        distribute_terminal_principal(
            state,
            state.reserve_balance,
            date,
            NonWaterfallSource::ReserveAccountRelease,
        )?;
    } else if state.reserve_balance.amount() > 0.0 {
        // The rules release the reserve to the residual holder instead of
        // the notes.
        let residual_id = state
            .tranches
            .tranches
            .iter()
            .max_by_key(|t| t.payment_priority)
            .map(|t| t.id.as_str().to_string());
        if let Some(id) = residual_id {
            append_residual_principal(
                state,
                &id,
                state.reserve_balance,
                date,
                NonWaterfallSource::ReserveAccountRelease,
            )?;
        }
    }
    state.reserve_balance = Money::from((0_i64, state.currency));
    Ok(())
}

/// Realize every note's unpaid principal as a write-down at legal final.
///
/// After the last period and the terminal sweeps nothing further can reach
/// the notes, so any balance still outstanding is a realized loss: under
/// `ParPreserving` this is where collateral losses finally reach the notes;
/// under `WriteDown` it catches the residual timing difference between the
/// at-default allocation and the cash actually collected. Recorded on the
/// final settlement date, junior first, so `total_principal + total_writedown`
/// reconciles to the starting balance of every note.
fn realize_principal_shortfall(state: &mut SimulationState<'_>, date: Date) -> Result<()> {
    let mut order: Vec<_> = (0..state.tranches.tranches.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(state.tranches.tranches[i].payment_priority));
    for i in order {
        let id = state.tranches.tranches[i].id.to_string();
        let current = state.tranche_balances[&id];
        if current.amount_decimal() <= rust_decimal::Decimal::ZERO {
            continue;
        }
        let shortfall = current;
        if let Some(res) = state.results.get_mut(&id) {
            res.writedown_flows.push((date, shortfall));
            res.total_writedown = res.total_writedown.checked_add(shortfall)?;
        }
        state
            .tranche_balances
            .insert(id, Money::from((0_i64, state.currency)));
    }
    Ok(())
}

/// Release undistributed and controlled-accumulation principal at termination.
fn release_principal_funding_account(state: &mut SimulationState<'_>) -> Result<()> {
    let amount = state
        .principal_funding_account
        .checked_add(state.undistributed_principal)?;
    distribute_terminal_principal(
        state,
        amount,
        state.prev_date.unwrap_or(state.closing_date),
        NonWaterfallSource::PrincipalAccountRelease,
    )?;
    state.principal_funding_account = Money::from((0_i64, state.currency));
    state.undistributed_principal = Money::from((0_i64, state.currency));
    Ok(())
}

/// Value of the remaining collateral when the deal is called or cleaned up:
/// performing par at `liquidation_fraction` of par, unresolved NPL rows at
/// their net liquidation proceeds and delinquent balances at `recovery_rate`.
fn liquidation_value(
    state: &SimulationState<'_>,
    liquidation_fraction: f64,
    recovery_rate: f64,
) -> f64 {
    let pool = &state.pool_state;
    (0..pool.len())
        .map(|i| {
            let balance = pool.balances[i].max(0.0);
            if balance <= 0.0 || pool.defaulted[i] {
                return 0.0;
            }
            if let Some(spec) = pool.liquidation[i] {
                return balance * spec.net_proceeds_fraction();
            }
            let delinquent =
                super::delinquency::delinquent_balance(&pool.delinquent[i]).min(balance);
            (balance - delinquent) * liquidation_fraction + delinquent * recovery_rate
        })
        .sum()
}

/// Realize the collateral still outstanding once the last contractual period
/// (the legal-final payment date) has run, and pay the proceeds by note
/// priority with any surplus to the residual class.
///
/// The notes are due at legal final, so nothing the pool would collect later
/// can reach them through the waterfall: an extended balloon or an asset
/// maturing after the notes is realized on the legal-final date at
/// [`StructuredCredit::liquidation_price_pct`] of par (par when unset),
/// unresolved NPL rows at their net liquidation proceeds and delinquent
/// balances at the recovery rate, exactly as a deal call values them.
/// Recovery claims already pending keep settling at their lagged dates.
/// Without this step the remaining balance was dropped and charged to the
/// notes as a principal shortfall.
fn liquidate_at_legal_final(
    state: &mut SimulationState<'_>,
    instrument: &StructuredCredit,
) -> Result<()> {
    let Some(date) = state.prev_date else {
        return Ok(());
    };
    let Some(liq_price_pct) = instrument.liquidation_price_pct else {
        // Record 14 item 5: never silently auto-liquidate remaining collateral
        // at par on legal final without an explicit liquidation authority.
        return Ok(());
    };
    let proceeds = liquidation_value(
        state,
        liq_price_pct / 100.0,
        instrument
            .credit_model
            .recovery_spec
            .get_rate(state.seasoning_months.max(1))?,
    );
    if proceeds <= 0.0 {
        return Ok(());
    }
    distribute_terminal_principal(
        state,
        Money::from_model_value(proceeds, state.currency)?,
        date,
        NonWaterfallSource::LegalFinalLiquidation,
    )?;
    let zero = Money::from((0_i64, state.currency));
    state.pool_outstanding = zero;
    state
        .pool_state
        .balances
        .iter_mut()
        .for_each(|balance| *balance = 0.0);
    Ok(())
}

/// Redeem every note in seniority order from `proceeds` at
/// `redemption_price_pct` (equity at par) plus deferred interest, then pay
/// the surplus to the most junior class. Consumes cash accounts so terminal
/// sweeps cannot pay them twice, while preserving pending lagged recoveries
/// in `state.recovery_queue` to settle on their contractual dates (Rec 14 item 4).
fn redeem(
    state: &mut SimulationState<'_>,
    proceeds: f64,
    redemption_price_pct: f64,
    pay_date: Date,
) -> Result<()> {
    let zero = Money::from((0_i64, state.currency));
    state.principal_funding_account = zero;
    state.reserve_balance = zero;
    state.spread_account = zero;
    state.undistributed_interest = zero;
    state.undistributed_principal = zero;
    let mut available = Money::from_model_value(proceeds, state.currency)?;
    // The deal validates one common currency for every claim and its proceeds.
    let lesser = |left: Money, right: Money| {
        if left.amount_decimal() <= right.amount_decimal() {
            left
        } else {
            right
        }
    };
    let mut redemption_order: Vec<usize> = (0..state.tranches.tranches.len()).collect();
    redemption_order.sort_by_key(|&i| state.tranches.tranches[i].payment_priority);

    for &idx in &redemption_order {
        if available.amount_decimal() <= zero.amount_decimal() {
            break;
        }
        let tranche = &state.tranches.tranches[idx];
        let id = tranche.id.as_str();
        let balance = state.tranche_balances.get(id).copied().unwrap_or(zero);
        if balance.amount_decimal() <= zero.amount_decimal() {
            continue;
        }
        let deferred = state.deferred_interest.get(id).copied().unwrap_or(zero);
        // A discount writes down part of face; a premium is an interest claim.
        // Equity redeems at par and receives any residual after the notes.
        let redemption_value = if tranche.seniority == TrancheSeniority::Equity {
            balance
        } else {
            balance.checked_mul_f64(redemption_price_pct / 100.0)?
        };
        let principal_claim = lesser(balance, redemption_value);
        let haircut = balance.checked_sum_exact([principal_claim.checked_neg()])?;
        let premium = redemption_value.checked_sum_exact([principal_claim.checked_neg()])?;
        let interest_claim = deferred.checked_add(premium)?;
        let interest_paid = lesser(available, interest_claim);
        available = available.checked_sub(interest_paid)?;
        let principal_paid = lesser(available, principal_claim);
        available = available.checked_sub(principal_paid)?;

        if let Some(res) = state.results.get_mut(id) {
            res.cashflows
                .push((pay_date, interest_paid.checked_add(principal_paid)?));
            if !interest_paid.amount_decimal().is_zero() {
                res.interest_flows.push((pay_date, interest_paid));
                res.total_interest = res.total_interest.checked_add(interest_paid)?;
            }
            if !principal_paid.amount_decimal().is_zero() {
                res.principal_flows.push((pay_date, principal_paid));
                res.total_principal = res.total_principal.checked_add(principal_paid)?;
            }
            if !haircut.amount_decimal().is_zero() {
                res.writedown_flows.push((pay_date, haircut));
                res.total_writedown = res.total_writedown.checked_add(haircut)?;
            }
        }
        state.record_non_waterfall(NonWaterfallPayment::new(
            pay_date,
            id,
            NonWaterfallSource::Redemption,
            interest_paid,
            principal_paid,
        ));
        if let Some(def) = state.deferred_interest.get_mut(id) {
            *def = def.checked_sub(lesser(deferred, interest_paid))?;
        }
        if let Some(stock) = state.tranche_balances.get_mut(id) {
            *stock = principal_claim.checked_sum_exact([principal_paid.checked_neg()])?;
        }
    }

    if available.amount_decimal() > zero.amount_decimal() {
        let residual_id = state
            .tranches
            .tranches
            .iter()
            .max_by_key(|t| t.payment_priority)
            .map(|t| t.id.as_str().to_string());
        if let Some(id) = residual_id {
            append_residual_principal(
                state,
                &id,
                available,
                pay_date,
                NonWaterfallSource::Redemption,
            )?;
        }
    }
    Ok(())
}

/// Loop-invariant deal simulation context built once per pricing run.
///
/// Validation, waterfall construction, calendar resolution, and the full
/// contractual schedule are pure functions of `(instrument, as_of)` — none of
/// them depends on path shocks. Preparing once and sharing read-only across
/// scenario paths is bit-identical and keeps that work out of the per-path
/// hot loop of the MC par-iter.
pub(crate) struct PreparedDealSimulation {
    /// Valuation date the simulation was prepared for (`as_of`).
    pub(crate) valuation_date: Date,
    /// Future-dated contractual payment dates (>= `valuation_date`).
    pub(crate) periods: Vec<finstack_quant_cashflows::builder::SchedulePeriod>,
    /// Last contractual boundary before `valuation_date`; anchors first accrual.
    pub(crate) state_anchor: Date,
    /// Concrete base waterfall (available-funds cap layered per period).
    pub(crate) waterfall: Waterfall,
    /// Resolved strict payment calendar.
    pub(crate) calendar: &'static dyn HolidayCalendar,
    /// Payment business-day convention.
    pub(crate) convention: BusinessDayConvention,
    /// Months per payment period.
    /// Frozen initial-state pieces shared by every path's [`SimulationState`].
    pub(crate) state_template: StateTemplate,
}

/// Prepare everything about a deal simulation that does not depend on path
/// shocks. Returns `None` when the pool is exhausted (zero balance), which
/// [`simulate_with_source`] returns an empty tranche map.
///
/// # Errors
///
/// Propagates invalid waterfall rules, invalid custom waterfalls, missing
/// payment calendars, and schedule-construction failures, in that order.
#[tracing::instrument(
    name = "structured_credit.simulation.prepare",
    level = "debug",
    skip(instrument),
    fields(
        inst_id = %instrument.id.as_str(),
        deal_type = ?instrument.deal_type,
        as_of = %as_of,
        tranche_count = instrument.tranches.tranches.len(),
    ),
    err,
)]
pub(crate) fn prepare_deal_simulation(
    instrument: &StructuredCredit,
    as_of: Date,
) -> Result<Option<PreparedDealSimulation>> {
    let pool = &instrument.pool;
    let tranches = &instrument.tranches;

    if pool.total_balance()?.amount() <= 0.0
        && pool.collection_account.amount() <= 0.0
        && pool.reserve_account.amount() <= 0.0
        && pool.excess_spread_account.amount() <= 0.0
        && !pool.assets.iter().any(|asset| {
            asset
                .recovery_amount
                .is_some_and(|amount| amount.amount() > 0.0)
        })
    {
        return Ok(None);
    }

    if pool
        .assets
        .iter()
        .any(|asset| asset.default_date.is_some_and(|date| date > as_of))
    {
        return Err(finstack_quant_core::Error::Validation(
            "defaulted collateral has a future default date".into(),
        ));
    }

    // Reject malformed declarative rules up front: an unresolved tranche-id
    // reference or an out-of-range trigger fraction would otherwise misprice
    // the deal *silently* (the cap/lock-out becomes a no-op). See
    // `WaterfallRules::validate`.
    if let Some(rules) = instrument.waterfall_rules.as_ref() {
        rules.validate(tranches, instrument.pool.get_currency())?;
    }

    // A custom waterfall must be structurally valid, reference only real
    // (non-equity) tranches, and not conflict with deal-level `fees`. The
    // engine can be reached without `validate_invariants`, so re-validate
    // here rather than pricing a silently-broken structure.
    instrument.validate_custom_waterfall()?;

    match instrument.frequency.months() {
        Some(_) => (),
        None => {
            return Err(finstack_quant_core::Error::Validation(
                "Structured credit instruments require month-based payment frequencies".to_string(),
            ));
        }
    };

    // Concrete base waterfall. The available-funds cap is *not* baked here:
    // it is layered onto the per-period waterfall inside `simulate_period` using
    // the live collateral WAC (`live_afc_cap_rate`), so the cap tracks pool
    // amortization/prepayment/defaults rather than being frozen at closing.
    let waterfall = instrument.create_waterfall()?;
    for tranche in &tranches.tranches {
        if waterfall.coverage_tests().any(|test| {
            test.tranche_id == tranche.id.as_str()
                && match test.kind {
                    CoverageTestType::Oc => tranche.oc_trigger.is_some(),
                    CoverageTestType::Ic => tranche.ic_trigger.is_some(),
                    CoverageTestType::BorrowingBase => false,
                }
        }) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "duplicate tranche/waterfall coverage configuration for {}",
                tranche.id
            )));
        }
    }

    // Resolve payment calendar - required for structured credit deals.
    // Silent fallback to weekends-only would shift coupons around holidays,
    // breaking WAC/WAL and OC tests.
    let calendar_id = instrument.calendar_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Structured credit instruments require a calendar_id for accurate \
             schedule generation. Specify a valid calendar ID (e.g., 'nyse', 'target2') \
             to ensure payment dates are adjusted correctly for business days."
                .to_string(),
        )
    })?;
    let calendar = finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?;

    let convention = instrument
        .business_day_convention
        .unwrap_or(BusinessDayConvention::ModifiedFollowing);

    // Generate the full contractual payment schedule, then filter future dates.
    // Re-anchoring the schedule at `as_of` would shift legal coupon dates for
    // seasoned deals valued between payment dates.
    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, build_periods, build_single_period,
    };
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::new(
        finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: instrument.frequency,
            // This shared grid supplies dates only. Each asset and tranche
            // accrues on its own day count, including the first coupon.
            day_count: DayCount::Act360,
            business_day_convention: convention,
            calendar_id: Some(calendar_id.into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        },
    )?;
    // Closing and first payment specify one dated interval, even if it
    // spans several regular coupons. The recurring grid starts only after it.
    let first_days = (instrument.first_payment_date - instrument.closing_date).whole_days();
    let first_period = build_single_period(BuildPeriodsParams {
        frequency: Tenor::new(
            u32::try_from(first_days).map_err(|_| {
                finstack_quant_core::Error::Validation(
                    "first payment must follow the structured credit closing date".into(),
                )
            })?,
            TenorUnit::Days,
        )?,
        stub: StubKind::None,
        ..BuildPeriodsParams::from_schedule(
            &schedule_params,
            instrument.closing_date,
            instrument.first_payment_date,
            None,
            None,
            Some(instrument.first_payment_date == instrument.maturity),
        )
    })?;
    let remaining_periods = if instrument.first_payment_date < instrument.maturity {
        build_periods(BuildPeriodsParams::from_schedule(
            &schedule_params,
            instrument.first_payment_date,
            instrument.maturity,
            None,
            None,
            Some(true),
        ))?
    } else {
        // A single contractual coupon has no schedule after its first payment.
        Vec::new()
    };
    let all_periods: Vec<_> = std::iter::once(first_period)
        .chain(remaining_periods)
        .collect();
    let state_anchor = all_periods
        .iter()
        .map(|period| period.get_payment_date())
        .filter(|date| *date < as_of)
        .max()
        .unwrap_or(instrument.closing_date);
    let periods = all_periods
        .into_iter()
        .filter(|period| period.get_payment_date() >= as_of)
        .collect();

    // Freeze the initial-state computation once; each path clones it.
    let state_template = StateTemplate::new(
        pool,
        tranches,
        instrument.closing_date,
        instrument.credit_model.recovery_spec.get_lag_months(),
    )?;

    Ok(Some(PreparedDealSimulation {
        valuation_date: as_of,
        periods,
        state_anchor,
        waterfall,
        calendar,
        convention,
        state_template,
    }))
}

/// Tranche cashflows plus the deal-level accounting of one simulation run.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct SimulationRun {
    /// Detailed cashflow results per tranche id.
    pub tranches: FxHashMap<String, TrancheCashflows>,
    /// Reserve, draw-funding and reserve-interest accounting.
    pub diagnostics: SimulationDiagnostics,
}

impl SimulationRun {
    /// The run of an exhausted pool: no tranche flows and zero accounting in
    /// `currency`.
    fn empty(currency: Currency) -> Self {
        let zero = Money::from((0_i64, currency));
        Self {
            tranches: FxHashMap::default(),
            diagnostics: SimulationDiagnostics {
                periods: Vec::new(),
                reserve_balance_path: Vec::new(),
                reserve_interest_paid: Vec::new(),
                draws_from_reserve: zero,
                draws_from_principal: zero,
                unfunded_draws: zero,
                reserve_replenished: zero,
                early_amortization_date: None,
                early_amortization_reason: None,
                tranche_draws: Vec::new(),
                first_breaches: Vec::new(),
            },
        }
    }
}

/// Execute the prepared period loop and return tranche results with the
/// deal-level diagnostics.
pub(crate) fn simulate_prepared<S: PoolFlowSource + ?Sized>(
    instrument: &StructuredCredit,
    context: &MarketContext,
    prepared: &PreparedDealSimulation,
    source: &mut S,
    observations: Option<&mut WaterfallObservations>,
) -> Result<SimulationRun> {
    simulate_prepared_with_mode(instrument, context, prepared, source, observations, true)
}

/// Execute the prepared period loop, optionally skipping per-period diagnostics,
/// opening accrual records, and non-repayment detail on uncaptured MC paths.
pub(crate) fn simulate_prepared_with_mode<S: PoolFlowSource + ?Sized>(
    instrument: &StructuredCredit,
    context: &MarketContext,
    prepared: &PreparedDealSimulation,
    source: &mut S,
    observations: Option<&mut WaterfallObservations>,
    collect_diagnostics: bool,
) -> Result<SimulationRun> {
    let pool = &instrument.pool;
    let tranches = &instrument.tranches;
    let as_of = prepared.valuation_date;

    // Balances supplied on the instrument are current-state balances. Anchor
    // the first projected accrual at the last contractual boundary, rather
    // than replaying pool dynamics from closing on those current balances.
    let mut state = SimulationState::from_template(
        &prepared.state_template,
        pool,
        tranches,
        instrument.closing_date,
        prepared.state_anchor,
        instrument.credit_model.recovery_spec.get_lag_months(),
    );
    state.observations = observations;
    state.collect_diagnostics = collect_diagnostics;
    state.valuation_date = as_of;
    state.incentive_fee = instrument.fees.as_ref().and_then(|fees| fees.incentive_fee);
    state.loss_recognition = instrument.effective_loss_recognition()?;
    state.reserve_covers_principal_at_final = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.reserve.as_ref())
        .is_none_or(|spec| spec.covers_principal_at_final);
    if let Some(ea) = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.early_amortization.as_ref())
    {
        state.excess_spread_history = ea
            .excess_spread_history
            .iter()
            .map(|obs| (obs.months, obs.annualized_rate))
            .collect();
        if let Some(date) = ea.early_amortization_date {
            state.early_amortization_triggered = true;
            state.early_amortization_date = Some(date);
            state.early_amortization_reason = ea.early_amortization_reason.clone();
        }
    }

    for test in prepared.waterfall.coverage_tests() {
        test.validate()?;
        state
            .coverage_test_breach_states
            .insert(test.id.clone(), test.in_breach);
    }

    // Hedge swaps depend on the market context, not on the path.
    state.hedge_schedules = super::hedges::hedge_schedules(instrument, context, as_of)?;

    // Simulate period-by-period
    let mut redeemed = false;
    for (period, contractual_period) in prepared.periods.iter().enumerate() {
        let pay_date = contractual_period.get_payment_date();
        // Pool exhaustion check without an arbitrary absolute threshold (Rec 14):
        // stop only when performing pool, pending recoveries, accounts,
        // undistributed cash, and scheduled draws are all exhausted.
        let has_remaining_draws = state.next_tranche_draw < instrument.tranche_draws.len();
        if state.pool_outstanding.amount_decimal() <= rust_decimal::Decimal::ZERO
            && state
                .recovery_queue
                .pending_par(state.currency)?
                .amount_decimal()
                <= rust_decimal::Decimal::ZERO
            && state.principal_funding_account.amount_decimal() <= rust_decimal::Decimal::ZERO
            && (state.reserve_balance.amount_decimal() <= rust_decimal::Decimal::ZERO
                || instrument.pool.reserve_account_rate == 0.0)
            && state.spread_account.amount_decimal() <= rust_decimal::Decimal::ZERO
            && state.undistributed_interest.amount_decimal() <= rust_decimal::Decimal::ZERO
            && state.undistributed_principal.amount_decimal() <= rust_decimal::Decimal::ZERO
            && !has_remaining_draws
        {
            state.prev_date = Some(state.prev_date.unwrap_or(as_of).max(as_of));
            break;
        }

        // Optional redemption: an assumed deal call on its date, or the
        // clean-up call once the pool factor (current / ORIGINAL balance at
        // period start) drops below the threshold. The redemption period is
        // first simulated like any other: the collateral's stub interest and
        // principal are collected, fees and note coupons are paid through the
        // waterfall, reinvestment is suspended and the equity residual is
        // withheld. The remaining collateral is then realized at
        // `liquidation_price_pct` (NPL rows at their net proceeds, delinquent
        // balances at the recovery rate) together with pending recoveries and
        // every cash account, and the notes are redeemed in seniority order at
        // the redemption price plus deferred interest. The clean-up call is
        // optional: it is only exercised when those proceeds cover the debt
        // notes' claims; a call assumption redeems regardless, bounded by the
        // proceeds. A premium over par is interest, a discount is a principal
        // write-down. Only principal retires notional.
        let deal_call = instrument
            .call_assumption
            .as_ref()
            .filter(|call| matches!(call.scope, CallScope::Deal));
        let deal_call = if let Some(call) = deal_call {
            // The scheduled date, or the term-out clock from an
            // early-amortization event when that comes first.
            let after_event = if let Some((months, event)) = call
                .after_early_amortization_months
                .zip(state.early_amortization_date)
            {
                pay_date
                    >= event.add_months(i32::try_from(months).map_err(|_| {
                        finstack_quant_core::Error::Validation(
                            "call term-out months exceed supported range".into(),
                        )
                    })?)?
            } else {
                false
            };
            (pay_date >= call.date || after_event).then_some(call)
        } else {
            None
        };
        let cleanup = instrument.cleanup_call_decimal.is_some_and(|threshold| {
            let pool_factor = if state.original_pool_balance.amount() > 0.0 {
                state.pool_outstanding.amount() / state.original_pool_balance.amount()
            } else {
                0.0
            };
            pool_factor <= threshold && pool_factor > 0.0
        });
        let redemption_due = deal_call.is_some() || cleanup;

        simulate_period(
            &mut state,
            instrument,
            &prepared.waterfall,
            SimulationPeriod {
                accrual_start: contractual_period.get_accrual_start(),
                accrual_end: contractual_period.get_accrual_end(),
                payment: pay_date,
                valuation: as_of,
                redemption: redemption_due,
            },
            context,
            contractual_months(
                contractual_period.get_accrual_start(),
                contractual_period.get_accrual_end(),
            )?,
            source,
        )?;

        if redemption_due {
            let redemption_price_pct = deal_call.map_or(100.0, |call| call.price_pct);
            let liq_price_pct =
                if state.pool_outstanding.amount_decimal() > rust_decimal::Decimal::ZERO {
                    instrument.liquidation_price_pct.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "deal call or clean-up liquidation with remaining collateral requires \
                         an explicit liquidation_price_pct (Record 14 item 4)"
                                .into(),
                        )
                    })?
                } else {
                    instrument.liquidation_price_pct.unwrap_or(0.0)
                };
            // Pending recoveries are NOT monetized immediately at call settlement
            // without explicit assignment consideration (Record 14 item 4); they
            // settle on their contractual lagged dates after redemption.
            let proceeds = liquidation_value(
                &state,
                liq_price_pct / 100.0,
                instrument
                    .credit_model
                    .recovery_spec
                    .get_rate(state.seasoning_months.max(1))?,
            ) + state.principal_funding_account.amount()
                + state.reserve_balance.amount()
                + state.spread_account.amount()
                + state.undistributed_interest.amount()
                + state.undistributed_principal.amount();

            // The debt notes' claims at the redemption price: the coupon for
            // the redemption period was paid by the waterfall above, so only
            // principal and any deferred interest remain.
            let claims: f64 = state
                .tranches
                .tranches
                .iter()
                .filter(|tranche| tranche.seniority != TrancheSeniority::Equity)
                .map(|tranche| {
                    let balance = state
                        .tranche_balances
                        .get(tranche.id.as_str())
                        .map_or(0.0, |m| m.amount());
                    let deferred = state
                        .deferred_interest
                        .get(tranche.id.as_str())
                        .map_or(0.0, |m| m.amount());
                    balance * redemption_price_pct / 100.0 + deferred
                })
                .sum();

            let accepted = deal_call.is_some() || proceeds + WRITEDOWN_DE_MINIMIS >= claims;
            if let Some(calls) = state.observations.as_mut().and_then(|o| o.calls.as_mut()) {
                calls.insert(
                    period,
                    CallDecision {
                        scheduled: deal_call.is_some(),
                        accepted,
                        proceeds,
                        claims,
                    },
                );
            }
            if accepted {
                redeem(&mut state, proceeds, redemption_price_pct, pay_date)?;
                redeemed = true;
                break; // Terminate simulation after the redemption
            }
        }
    }

    // Collateral outstanding after the legal-final payment date is realized
    // on that date rather than stranded (see `liquidate_at_legal_final`).
    if !redeemed {
        liquidate_at_legal_final(&mut state, instrument)?;
    }

    // Current terminal accounts settle before later, lagged recoveries.
    // The loss trap can transfer retained interest to outstanding debt par.
    release_spread_account(&mut state, instrument)?;

    // Release any controlled-accumulation funding-account balance that was never
    // paid out as a bullet — e.g. the deal hit a cleanup call or its scheduled
    // end before the bullet date. Prevents the accumulated principal from being
    // silently stranded.
    release_principal_funding_account(&mut state)?;

    // Release any reserve-account balance that survived to deal end. The
    // reserve is credit enhancement, drawn during the deal to cover interest
    // shortfalls; whatever remains belongs to the transaction. Without this the
    // account was a pure sink and every deposited dollar was destroyed.
    release_reserve_account(&mut state)?;

    // Each remaining recovery claim settles at its contractual lagged date,
    // after current terminal distributions have updated outstanding note par.
    let last_period_date = state.prev_date.unwrap_or(state.closing_date);
    let _recovery_tail_date =
        drain_pending_recoveries_at_end(&mut state, prepared.calendar, prepared.convention)?;

    // Legal-discharge dating (Record 14 item 5): unpaid note principal at
    // legal final is booked on the adjusted legal-final / last payment date
    // (not pushed past legal final by lagged recovery settlements).
    let discharge_date = last_period_date;
    realize_principal_shortfall(&mut state, discharge_date)?;
    attach_non_waterfall_payments(&mut state)?;

    let (tranches, diagnostics) = state.finalize_with_diagnostics()?;
    Ok(SimulationRun {
        tranches,
        diagnostics,
    })
}

/// Put the redemption and terminal payments on the deal's last period, or on a
/// settlement record of their own when no payment period ran.
fn attach_non_waterfall_payments(state: &mut SimulationState<'_>) -> Result<()> {
    if !state.collect_diagnostics {
        return Ok(());
    }
    let payments = std::mem::take(&mut state.pending_non_waterfall_payments);
    if payments.is_empty() {
        return Ok(());
    }
    if let Some(last) = state.period_diagnostics.last_mut() {
        last.non_waterfall_payments.extend(payments);
        return Ok(());
    }
    let date = state.prev_date.unwrap_or(state.closing_date);
    let mut fees_paid = Money::from((0_i64, state.currency));
    for payment in &payments {
        fees_paid = fees_paid.checked_add(payment.incentive_fee)?;
    }
    let record = PeriodDiagnostics {
        fees_paid,
        non_waterfall_payments: payments,
        ..PeriodDiagnostics::from_state(state, date)?
    };
    state.period_diagnostics.push(record);
    Ok(())
}

/// Resolve, prepare and simulate a deal, returning tranche results with the
/// deal-level diagnostics.
///
/// # Arguments
///
/// * `instrument` - Deal to simulate; it is resolved for pricing first.
/// * `context` - Market context used for rate resets and, for instrument
///   collateral, to project every instrument schedule.
/// * `as_of` - Valuation date.
/// * `source` - Pool flow source driving each period. `None` picks the
///   deal's own: the instruments' schedules when `pool.instruments` is
///   populated, the deterministic pool model otherwise.
#[tracing::instrument(
    name = "structured_credit.simulation.simulate",
    level = "debug",
    skip(instrument, context, source),
    fields(
        inst_id = %instrument.id.as_str(),
        deal_type = ?instrument.deal_type,
        as_of = %as_of,
        tranche_count = instrument.tranches.tranches.len(),
        instrument_collateral = instrument.pool.instruments.is_some(),
        custom_source = source.is_some(),
    ),
    err,
)]
pub(crate) fn simulate_with_source(
    instrument: &StructuredCredit,
    context: &MarketContext,
    as_of: Date,
    source: Option<&mut dyn PoolFlowSource>,
) -> Result<SimulationRun> {
    let instrument_collateral = instrument.pool.instruments.is_some();
    let resolved = instrument.resolved_for_pricing()?;
    let instrument = &resolved;
    // Exhausted pool: nothing to simulate, empty result.
    let Some(prepared) = prepare_deal_simulation(instrument, as_of)? else {
        return Ok(SimulationRun::empty(instrument.pool.get_currency()));
    };
    match source {
        Some(source) => simulate_prepared(instrument, context, &prepared, source, None),
        None if instrument_collateral => {
            let mut source = super::instrument_flows::InstrumentScheduleFlowSource::prepare(
                instrument, context, &prepared,
            )?;
            simulate_prepared(instrument, context, &prepared, &mut source, None)
        }
        None => simulate_prepared(
            instrument,
            context,
            &prepared,
            &mut DeterministicPoolFlowSource,
            None,
        ),
    }
}

/// Pay each outstanding recovery claim once, after its full contractual lag.
///
/// Returns the final settlement date of the simulation: the last recovery
/// release date, or the last payment date when no claim was pending.
fn drain_pending_recoveries_at_end(
    state: &mut SimulationState,
    calendar: &dyn HolidayCalendar,
    convention: BusinessDayConvention,
) -> Result<Date> {
    let pending = state.recovery_queue.drain_pending();
    let last_date = state.prev_date.unwrap_or(state.closing_date);
    let mut final_date = last_date;
    for (due_date, amount, par) in pending {
        // Claims settling after the last period book their loss now under
        // at-liquidation recognition.
        if state.loss_recognition == LossRecognition::AtLiquidation {
            state.cumulative_realized_loss += par.checked_sub(amount)?.amount().max(0.0);
        }
        let release_date = adjust(due_date.max(last_date), convention, calendar)?;
        final_date = final_date.max(release_date);
        distribute_terminal_principal(
            state,
            amount,
            release_date,
            NonWaterfallSource::RecoveryRelease,
        )?;
    }
    Ok(final_date)
}

/// Calendar-month exposure: whole contractual months plus the actual fraction
/// of the next calendar month. Annual CPR/CDR survival is raised to months/12.
fn contractual_months(start: Date, end: Date) -> Result<f64> {
    if end <= start {
        return Err(finstack_quant_core::Error::Validation(
            "pool accrual end must follow start".into(),
        ));
    }
    let mut whole = (end.year() - start.year()) * 12 + end.month() as i32 - start.month() as i32;
    if start.add_months(whole)? > end {
        whole -= 1;
    }
    let anchor = start.add_months(whole)?;
    let next = start.add_months(whole + 1)?;
    Ok(f64::from(whole) + (end - anchor).whole_days() as f64 / (next - anchor).whole_days() as f64)
}

/// Age at `date`, in whole model months, of collateral dated `anchor`.
///
/// Months are counted along the deal's payment schedule: both dates are placed
/// relative to the first payment date, from which every regular period is a
/// whole number of months. The age therefore grows by exactly the length of
/// each regular period, whatever the closing day, a month-end roll or a
/// business-day adjustment, so no curve month is skipped or repeated. The part
/// of a month left between the anchor and the schedule rounds to the nearest
/// month, the curve month that covers most of the accrual.
///
/// # Arguments
///
/// * `instrument` - Deal whose `first_payment_date` places the schedule.
/// * `anchor` - Closing, origination or acquisition date the age starts at.
/// * `date` - Unadjusted accrual boundary; the age is zero up to `anchor`.
pub(super) fn model_age(instrument: &StructuredCredit, anchor: Date, date: Date) -> Result<u32> {
    let first_payment = instrument.first_payment_date;
    let schedule_months = |date: Date| match date.cmp(&first_payment) {
        std::cmp::Ordering::Less => contractual_months(date, first_payment).map(|m| -m),
        std::cmp::Ordering::Equal => Ok(0.0),
        std::cmp::Ordering::Greater => contractual_months(first_payment, date),
    };
    let age = schedule_months(date)? - schedule_months(anchor)?;
    Ok(age.round().max(0.0) as u32)
}

#[cfg(test)]
mod duration_tests {
    use super::super::pool_flow_source::period_mortality;
    use super::contractual_months;
    use finstack_quant_cashflows::builder::DefaultModelSpec;
    use time::macros::date;
    #[test]
    fn mortality_uses_contractual_stub_duration() {
        let month =
            contractual_months(date!(2024 - 01 - 31), date!(2024 - 02 - 29)).expect("month");
        let quarter =
            contractual_months(date!(2024 - 01 - 31), date!(2024 - 04 - 30)).expect("quarter");
        let stub = contractual_months(date!(2024 - 01 - 01), date!(2024 - 01 - 16)).expect("stub");
        assert_eq!(month, 1.0);
        assert_eq!(quarter, 3.0);
        assert!((stub - 0.483_870_967_741_935_5).abs() < 1e-12);
        // Independent Decimal survival at 12% annual CDR for one month,
        // three months and the first 15 days of January.
        let monthly = DefaultModelSpec::constant_cdr(0.12)
            .expect("valid model")
            .mdr(1, None)
            .expect("monthly rate");
        assert!((period_mortality(monthly, month) - 0.010_596_241_035_319).abs() < 1e-12);
        assert!((period_mortality(monthly, quarter) - 0.031_453_071_883_099).abs() < 1e-12);
        assert!((period_mortality(monthly, stub) - 0.005_141_309_424_966).abs() < 1e-12);
    }
}
