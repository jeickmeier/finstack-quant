//! Waterfall period execution engine and cash-allocation helpers.

use crate::capital_structure::cashflows::{CashflowBreakdown, add_optional_money};
use crate::capital_structure::state::CapitalStructureState;
use crate::capital_structure::waterfall_spec::{PaymentPriority, WaterfallSpec};
use crate::error::Result;
use crate::evaluator::{CapitalStructureWarning, EvalWarning, EvaluationContext};
use finstack_quant_core::money::Money;
use indexmap::IndexMap;

use super::cash_distribution::{
    CallCost, PrepaymentPaid, PrincipalComponent, StagedInstrumentFlow, allocate_by_class,
    apply_cash_cap_to_category, apply_prepayment,
};
use super::excess_cash_flow::{PaidAhead, calculate_ecf_sweep};
use super::payment_in_kind::evaluate_pik_toggle;
use super::payment_stack::waterfall_currency;

/// Per-instrument runtime eligibility metadata supplied by the evaluator to the
/// waterfall engine.
#[derive(Debug, Clone)]
pub(crate) struct InstrumentWaterfallMeta {
    /// Whether the waterfall can prepay this instrument (term loans and
    /// revolvers; false for bonds, convertibles, and hedges).
    pub(crate) prepayment_eligible: bool,
    /// What the instrument's call terms charge for a prepayment this period.
    pub(crate) call_cost: CallCost,
    /// Maximum additional dynamic revolver draw permitted at `period.end`,
    /// or `None` when the instrument is not an active draw-eligible revolver.
    pub(crate) revolver_draw_capacity: Option<Money>,
    /// Whether this instrument is an active revolver eligible for period-end
    /// auto-repayment postings.
    pub(crate) revolver_repay_eligible: bool,
}

/// Runtime context for executing the waterfall on a single reporting period.
#[derive(Debug, Clone, Default)]
pub(crate) struct WaterfallRuntimeMeta {
    /// Pool/reporting currency used when `contractual_flows` is empty.
    pub(crate) pool_currency: Option<finstack_quant_core::currency::Currency>,
    /// Whether the period is an actual historical period (`period.is_actual`).
    /// Dynamic revolver auto-draw/auto-repay runs only in forecast periods.
    pub(crate) is_actual: bool,
    /// Per-instrument eligibility metadata. Instruments absent from this map
    /// (e.g. unit-test fixtures without real instruments) default to
    /// `prepayment_eligible = true` at par and derive revolver eligibility from
    /// `breakdown.undrawn_capacity` / `breakdown.commitment`.
    pub(crate) instruments: IndexMap<String, InstrumentWaterfallMeta>,
    /// Refinancings decided for the period. The proceeds of an issued one repay
    /// the retired debt before any priority runs.
    pub(crate) refinancings: Vec<crate::capital_structure::RefinancingOutcome>,
}

/// Result of executing the waterfall for a single period.
#[derive(Debug, Clone)]
pub(crate) struct WaterfallPeriodResult {
    /// Per-instrument cashflow breakdowns after sweep, PIK, and
    /// priority-of-payments allocation have been applied.
    pub(crate) flows: IndexMap<String, CashflowBreakdown>,
    /// Structured warnings raised during allocation (e.g. cash shortfalls).
    pub(crate) warnings: Vec<EvalWarning>,
    /// Residual cash distributed to equity: the cash left after the payment
    /// stack when `Equity` is its terminal priority, zero otherwise.
    /// `None` only when no waterfall ran because there was neither a debt
    /// instrument nor a pool currency to denominate it in.
    pub(crate) equity_distribution: Option<Money>,
    /// Residual cash kept by the company: the cash left after the payment
    /// stack when `Equity` is not a priority, zero otherwise. With the
    /// allocations in `flows`,
    /// `fees + cash interest + principal + prepayment premium + reserve funding +
    /// equity + retained == available cash` exactly. `None` as for `equity_distribution`.
    pub(crate) retained_cash: Option<Money>,
    /// What each configured prepayment requested, paid and left unpaid, in
    /// priority order.
    pub(crate) prepayments: Vec<crate::capital_structure::PrepaymentOutcome>,
    /// Cash the waterfall allocated from: pre-debt-service cash plus dynamic
    /// revolver draws, floored at zero, plus reserve releases and the proceeds of
    /// refinancings, in the waterfall's currency. With the
    /// allocations in `flows` it satisfies
    /// `fees + cash interest + principal + prepayment premium + reserve funding +
    /// equity + retained == available cash`.
    /// `None` as for `equity_distribution`.
    pub(crate) available_cash: Option<Money>,
    /// Total dynamic revolving-credit liquidity draws funded by the waterfall
    /// in this period (`Some` when `revolver_liquidity` is configured and a
    /// pool currency exists).
    pub(crate) revolver_draws: Option<Money>,
    /// Closing reserve account balances by reserve id (`WaterfallSpec::reserves`).
    pub(crate) reserve_balances: IndexMap<String, Money>,
    /// Total cash deposited into reserve accounts in this period.
    pub(crate) reserve_funding: Option<Money>,
    /// Total cash released from reserve accounts in this period.
    pub(crate) reserve_release: Option<Money>,
    /// Net principal change the waterfall posted, by instrument, in exact
    /// money: what the owners' schedules are rebuilt from.
    pub(crate) postings: IndexMap<String, Money>,
    /// The PIK toggle's request this period: `Some(true)` asks for PIK,
    /// `Some(false)` for the base coupon terms, `None` without a toggle.
    pub(crate) pik_request: Option<bool>,
}

/// The typed value of a waterfall input: a node of the model, or an inline
/// formula evaluated in the period's context.
///
/// Warnings raised while evaluating an inline expression are appended to
/// `warnings`. The expression runs against a scratch copy of the context, so
/// without this they would be dropped with the copy: an expression that guards
/// its own bad arithmetic (`coalesce(a / 0, 0)`) would otherwise hide it.
pub(crate) fn eval_input(
    context: &EvaluationContext,
    expr: &str,
    warnings: &mut Vec<EvalWarning>,
) -> Result<crate::evaluator::value::Value> {
    if let Ok(value) = context.get_operand(expr) {
        return Ok(value);
    }
    let compiled = crate::dsl::parse_and_compile(expr)?;
    let mut scratch = context.clone();
    // The scratch inherits the context's existing warnings; only those added
    // by this evaluation are new. Warnings are attributed to the expression
    // text: an inline waterfall expression has no node id of its own.
    let inherited = scratch.warnings.len();
    let result = crate::evaluator::formula::evaluate_value(&compiled, &mut scratch, Some(expr));
    warnings.extend(scratch.warnings.drain(inherited..));
    result
}

/// A waterfall input without a usable value: every input feeds a cash
/// allocation, where a silent zero would short every creditor.
pub(super) fn input_error(
    context: &EvaluationContext,
    expr: &str,
    why: &str,
) -> crate::error::Error {
    crate::error::Error::capital_structure(format!(
        "waterfall input '{expr}' {why} in period {}",
        context.period_id
    ))
}

/// A waterfall input as an exact amount in the waterfall `currency`.
///
/// Money keeps its exact amount and must be in `currency`; a unitless number
/// is an amount of `currency`. A value in another currency, a Boolean, or an
/// input with no value is an error naming the expression.
pub(super) fn eval_money(
    context: &EvaluationContext,
    expr: &str,
    currency: finstack_quant_core::currency::Currency,
    warnings: &mut Vec<EvalWarning>,
) -> Result<Money> {
    use crate::evaluator::value::Value;
    match eval_input(context, expr, warnings)? {
        Value::Money(money) if money.currency() == currency => Ok(money),
        Value::Money(money) => Err(input_error(
            context,
            expr,
            &format!(
                "is in {}, not the waterfall currency {currency}",
                money.currency()
            ),
        )),
        // `Money::new` rejects a non-finite or unrepresentable amount.
        Value::Scalar(amount) | Value::Number(amount) => {
            Money::new(amount, currency).map_err(|error| {
                input_error(
                    context,
                    expr,
                    &format!("produced {amount}, not a representable {currency} amount ({error})"),
                )
            })
        }
        Value::Bool(_) => Err(input_error(context, expr, "is a condition, not an amount")),
        Value::Unavailable(reason) => Err(input_error(
            context,
            expr,
            &format!("has no value ({})", reason.as_str()),
        )),
    }
}

/// A waterfall input as a number in its own units, for a threshold test.
pub(super) fn eval_number(
    context: &EvaluationContext,
    expr: &str,
    warnings: &mut Vec<EvalWarning>,
) -> Result<f64> {
    use crate::evaluator::value::Value;
    match eval_input(context, expr, warnings)? {
        Value::Money(money) => Ok(money.amount()),
        Value::Scalar(value) | Value::Number(value) if value.is_finite() => Ok(value),
        Value::Scalar(value) | Value::Number(value) => Err(input_error(
            context,
            expr,
            &format!("evaluated to the non-finite value {value}"),
        )),
        Value::Bool(_) => Err(input_error(context, expr, "is a condition, not a number")),
        Value::Unavailable(reason) => Err(input_error(
            context,
            expr,
            &format!("has no value ({})", reason.as_str()),
        )),
    }
}

/// A waterfall condition evaluated as a strict Boolean; truthiness is never
/// inferred from numbers or money.
pub(super) fn eval_bool(
    context: &EvaluationContext,
    expr: &str,
    warnings: &mut Vec<EvalWarning>,
) -> Result<bool> {
    use crate::evaluator::value::Value;
    match eval_input(context, expr, warnings)? {
        Value::Bool(value) => Ok(value),
        Value::Money(_) | Value::Scalar(_) | Value::Number(_) => Err(input_error(
            context,
            expr,
            "must evaluate to a Boolean condition, not a numeric or monetary value",
        )),
        Value::Unavailable(reason) => Err(input_error(
            context,
            expr,
            &format!("has no value ({})", reason.as_str()),
        )),
    }
}

/// Evaluate `WaterfallSpec::minimum_cash_node` (or zero when absent), rejecting
/// negative reserve targets.
fn eval_minimum_cash(
    context: &EvaluationContext,
    waterfall_spec: &WaterfallSpec,
    currency: finstack_quant_core::currency::Currency,
    warnings: &mut Vec<EvalWarning>,
) -> Result<Money> {
    let Some(expr) = &waterfall_spec.minimum_cash_node else {
        return Ok(Money::from((0_i64, currency)));
    };
    let min_cash = eval_money(context, expr, currency, warnings)?;
    if min_cash.amount_decimal() < rust_decimal::Decimal::ZERO {
        return Err(input_error(
            context,
            expr,
            &format!(
                "evaluated to negative minimum cash reserve {} {currency}; reserve cannot be \
                 negative",
                min_cash.amount()
            ),
        ));
    }
    Ok(min_cash)
}

/// Excess cash above `min_cash`, floored at zero.
fn spendable_excess(remaining_cash: Money, min_cash: Money) -> Result<Money> {
    if remaining_cash.amount_decimal() > min_cash.amount_decimal() {
        Ok(remaining_cash.checked_sub(min_cash)?)
    } else {
        Ok(Money::from((0_i64, remaining_cash.currency())))
    }
}

/// Payment-class rank for `instrument_id`. Empty `payment_classes` is rank `0`.
pub(super) fn class_rank_for(spec: &WaterfallSpec, instrument_id: &str) -> Result<u32> {
    if spec.payment_classes.is_empty() {
        return Ok(0);
    }
    // `WaterfallSpec::validate` rejects an instrument listed in two classes.
    spec.payment_classes
        .iter()
        .find(|class| class.instrument_ids.iter().any(|id| id == instrument_id))
        .map(|class| class.rank)
        .ok_or_else(|| {
            crate::error::Error::build(format!(
                "WaterfallSpec: instrument '{instrument_id}' is not in any payment class."
            ))
        })
}

/// Apply a mandatory or voluntary prepayment at its priority rung and return
/// what it requested and paid.
///
/// `component` selects the principal component of the breakdown that records
/// the cash paid at this rung. A negative request is an error.
pub(super) fn apply_named_prepay(
    context: &EvaluationContext,
    spec: &crate::capital_structure::PrepaymentSpec,
    staged: &mut [StagedInstrumentFlow],
    remaining_cash: &mut Money,
    warnings: &mut Vec<EvalWarning>,
    component: PrincipalComponent,
) -> Result<(Money, PrepaymentPaid)> {
    let requested = eval_money(context, &spec.amount, remaining_cash.currency(), warnings)?;
    let paid = apply_prepayment(staged, remaining_cash, requested, spec.terms(), component)?;
    Ok((requested, paid))
}

fn apply_untargeted_cash_trap(
    excess: Money,
    reserved: Money,
    state: &CapitalStructureState,
) -> Result<(Money, Money)> {
    let untargeted_trap_fraction = state
        .active_covenant_flags
        .trapped_reserves
        .get(&None)
        .copied()
        .unwrap_or(0.0);
    if untargeted_trap_fraction > 0.0 && excess.amount_decimal() > rust_decimal::Decimal::ZERO {
        let trapped = excess
            .checked_mul_f64(untargeted_trap_fraction)?
            .round(finstack_quant_core::config::RoundingMode::MidpointAwayFromZero);
        let trapped = if trapped.amount_decimal() > excess.amount_decimal() {
            excess
        } else {
            trapped
        };
        Ok((excess.checked_sub(trapped)?, reserved.checked_add(trapped)?))
    } else {
        Ok((excess, reserved))
    }
}

/// Execute waterfall logic for a single period.
///
/// This function:
/// 1. Records whether the PIK liquidity metric requests PIK (the election
///    itself is decided when the period's postings are settled)
/// 2. Allocates available cash according to the priority stack
/// 3. Sizes ECF at its sweep rung using debt service already paid
///
/// # Arguments
///
/// * `context` - Evaluation context providing statement values used by sweep,
///   PIK, and payment-priority rules.
/// * `waterfall_spec` - Validated priority-of-payments and allocation policy.
/// * `state` - Mutable capital-structure state updated with period balances
///   and carried claims.
/// * `contractual_flows` - Per-instrument contractual cashflow breakdowns to
///   allocate under the waterfall.
///
/// # Returns
///
/// Returns a [`WaterfallPeriodResult`] with per-instrument cashflow breakdowns
/// after sweep and priority-of-payments allocation have been applied, the
/// shortfall warnings, the equity residual, the principal it posted and the
/// PIK toggle's request. `state` is updated in place with closing balances
/// and carried claims.
///
/// # Limitations
///
/// Allocation within a payment category is pro-rata inside each payment
/// class, walking class rank. Empty `payment_classes` is one implicit class.
/// OID accretion is not modeled. See [`WaterfallSpec`] for details.
///
/// # Errors
///
/// Returns an error if required statement nodes are missing, if the waterfall
/// references inconsistent currencies, if sweep / PIK calculations fail, or if
/// computed allocations or balances cannot be represented as monetary values.
/// On an error `state` may be partly updated: the caller runs the period on
/// a staged copy and discards it.
///
/// # References
///
/// - Fixed-income capital structure context: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
pub(crate) fn execute_waterfall(
    context: &EvaluationContext,
    waterfall_spec: &WaterfallSpec,
    state: &mut CapitalStructureState,
    contractual_flows: &IndexMap<String, CashflowBreakdown>,
    runtime: &WaterfallRuntimeMeta,
) -> Result<WaterfallPeriodResult> {
    // The specification was validated with the model; it is not re-validated
    // (and its sizing formulas re-parsed) every period.
    // Equity receives the residual only when it is the terminal priority;
    // otherwise the company retains it.
    let terminal_equity =
        waterfall_spec.priority_of_payments.last() == Some(&PaymentPriority::Equity);

    // The waterfall is evaluated without debt claims too: the pool has no
    // claim to pay and is all residual. Only a structure with neither an
    // instrument nor a pool currency has nothing to denominate it in.
    if contractual_flows.is_empty() {
        let Some(currency) = runtime.pool_currency else {
            return Ok(WaterfallPeriodResult {
                flows: IndexMap::new(),
                warnings: Vec::new(),
                equity_distribution: None,
                retained_cash: None,
                prepayments: Vec::new(),
                available_cash: None,
                revolver_draws: None,
                reserve_balances: IndexMap::new(),
                reserve_funding: None,
                reserve_release: None,
                postings: IndexMap::new(),
                pik_request: None,
            });
        };
        let mut warnings = Vec::new();
        let zero = Money::from((0_i64, currency));
        let available_cash = available_cash(context, waterfall_spec, currency, &mut warnings)?;
        let min_cash = eval_minimum_cash(context, waterfall_spec, currency, &mut warnings)?;
        let excess = spendable_excess(available_cash, min_cash)?;
        let reserved = available_cash.checked_sub(excess)?;
        let (equity, retained) = if terminal_equity {
            let gate_open = !state.active_covenant_flags.block_distributions
                && match &waterfall_spec.distribution_gate {
                    Some(gate) => eval_bool(context, &gate.condition, &mut warnings)?,
                    None => true,
                };
            if gate_open {
                apply_untargeted_cash_trap(excess, reserved, state)?
            } else {
                if excess.amount_decimal() > rust_decimal::Decimal::ZERO {
                    warnings.push(EvalWarning::CapitalStructure {
                        period: context.period_id,
                        warning: CapitalStructureWarning::DistributionBlocked {
                            amount: excess.amount(),
                        },
                    });
                }
                (zero, available_cash)
            }
        } else {
            (zero, available_cash)
        };
        return Ok(WaterfallPeriodResult {
            flows: IndexMap::new(),
            warnings,
            equity_distribution: Some(equity),
            retained_cash: Some(retained),
            prepayments: Vec::new(),
            available_cash: Some(available_cash),
            revolver_draws: waterfall_spec.revolver_liquidity.as_ref().map(|_| zero),
            reserve_balances: IndexMap::new(),
            reserve_funding: (!waterfall_spec.reserves.is_empty()).then_some(zero),
            reserve_release: (!waterfall_spec.reserves.is_empty()).then_some(zero),
            postings: IndexMap::new(),
            pik_request: None,
        });
    }

    // Validate that configured prepayment / PIK / revolver-liquidity targets
    // actually name an instrument in this period. A typo (e.g. a trailing
    // space) would otherwise silently disable the mechanism, materially
    // shifting IRRs.
    for (name, terms) in waterfall_spec.prepayments() {
        if let crate::capital_structure::FacilitySelection::Named(ids) = terms.facilities {
            for id in ids {
                if !contractual_flows.contains_key(id) {
                    return Err(crate::error::Error::build(format!(
                        "WaterfallSpec: `{name}.facilities` entry '{id}' does not match any \
                         debt instrument; the prepayment would be silently dropped. Check for \
                         typos or trailing whitespace."
                    )));
                }
            }
        }
    }
    if let Some(pik) = &waterfall_spec.pik_toggle {
        for election in &pik.elections {
            if !contractual_flows.contains_key(&election.instrument_id) {
                return Err(crate::error::Error::build(format!(
                    "WaterfallSpec: `pik_toggle.elections` entry '{}' does not match any debt \
                     instrument; that loan would never elect PIK. Check for typos or trailing \
                     whitespace.",
                    election.instrument_id
                )));
            }
        }
    }
    if let Some(revolver) = &waterfall_spec.revolver_liquidity {
        for facility_id in &revolver.facility_ids {
            if !contractual_flows.contains_key(facility_id) {
                return Err(crate::error::Error::build(format!(
                    "WaterfallSpec: `revolver_liquidity.facility_ids` entry '{facility_id}' does \
                     not match any debt instrument. Check for typos or trailing whitespace."
                )));
            }
        }
    }

    let _span = tracing::info_span!(
        "statements.capital_structure.waterfall",
        period = context.period_id.to_string(),
        instruments = contractual_flows.len(),
        has_sweep = waterfall_spec.ecf_sweep.is_some(),
        has_pik_toggle = waterfall_spec.pik_toggle.is_some()
    )
    .entered();

    let mut result = IndexMap::new();
    let mut warnings: Vec<EvalWarning> = Vec::new();
    let cash_currency = waterfall_currency(contractual_flows)?;
    let zero_cash = Money::from((0_i64, cash_currency));

    // --- Step 1: PIK toggle ---
    //
    // The toggle only records its request. It never moves this period's
    // interest: an election takes effect at the start of a loan's next coupon
    // period, through the loan's own coupon terms, when the schedules are
    // rebuilt.
    let pik_request = match &waterfall_spec.pik_toggle {
        Some(pik_spec) => Some(evaluate_pik_toggle(context, pik_spec, &mut warnings)?),
        None => None,
    };

    // --- Step 2: Raw pre-debt-service cash & minimum cash reserve ---
    let raw_cash = eval_money(
        context,
        &waterfall_spec.available_cash_node,
        cash_currency,
        &mut warnings,
    )?;
    let min_cash = eval_minimum_cash(context, waterfall_spec, cash_currency, &mut warnings)?;

    // --- Step 3: Build staged per-instrument state ---
    //
    // Claims are collected before allocation. Principal capacity is consumed
    // only when its payment priority executes, never reserved for a later rung.
    let mut staged: Vec<StagedInstrumentFlow> = Vec::with_capacity(contractual_flows.len());
    for (instrument_id, breakdown) in contractual_flows {
        let currency = breakdown.interest_expense_cash.currency();
        let principal = state.stage_principal(instrument_id, breakdown)?;

        let mut staged_breakdown = breakdown.clone();
        // Carry forward any unpaid interest/fee shortfall from the prior
        // period as a claim in this period's interest category. It is removed
        // from state here and re-recorded below if it again goes unpaid.
        if let Some(shortfall) = state
            .interest_shortfall
            .shift_remove(instrument_id.as_str())
        {
            // A currency mismatch here means a creditor's carried claim would be
            // silently discarded. Instrument currency must not drift, so treat a
            // mismatch as a hard error rather than dropping the claim.
            if shortfall.amount() > 0.0 {
                if shortfall.currency() != currency {
                    return Err(crate::error::Error::CurrencyMismatch(
                        currency,
                        shortfall.currency(),
                    ));
                }
                staged_breakdown.interest_expense_cash = staged_breakdown
                    .interest_expense_cash
                    .checked_add(shortfall)?;
            }
        }
        if let Some(shortfall) = state.fee_shortfall.shift_remove(instrument_id.as_str())
            && shortfall.amount() > 0.0
        {
            if shortfall.currency() != currency {
                return Err(crate::error::Error::CurrencyMismatch(
                    currency,
                    shortfall.currency(),
                ));
            }
            staged_breakdown.fees = staged_breakdown.fees.checked_add(shortfall)?;
        }
        let scheduled_principal = principal.get_scheduled_capacity()?;
        let zero = Money::from((0_i64, currency));
        staged_breakdown.principal_payment = zero;
        // Principal is re-allocated rung by rung below; each rung records its
        // share so the components always sum to `principal_payment`.
        staged_breakdown.scheduled_principal = Some(zero);
        staged_breakdown.mandatory_prepayment = Some(zero);
        staged_breakdown.sweep_prepayment = Some(zero);
        staged_breakdown.voluntary_prepayment = Some(zero);
        staged_breakdown.prepayment_premium = Some(zero);
        if staged_breakdown.revolver_draw.is_some() {
            staged_breakdown.revolver_draw = Some(zero);
        }
        // The opening balance the principal allocation above was staged from.
        let opening = state.get_opening_balance(instrument_id, currency);
        staged_breakdown.opening_balance = Some(if opening.currency() == currency {
            opening
        } else {
            zero
        });
        let class_rank = class_rank_for(waterfall_spec, instrument_id)?;
        let (prepayment_eligible, call_cost, revolver_draw_capacity, revolver_repay_eligible) =
            match runtime.instruments.get(instrument_id.as_str()) {
                Some(meta) => (
                    meta.prepayment_eligible,
                    meta.call_cost.clone(),
                    meta.revolver_draw_capacity,
                    meta.revolver_repay_eligible,
                ),
                None => (
                    true,
                    CallCost::Price(rust_decimal::Decimal::ONE),
                    staged_breakdown.undrawn_capacity,
                    staged_breakdown.commitment.is_some(),
                ),
            };
        staged.push(StagedInstrumentFlow {
            instrument_id: instrument_id.clone(),
            breakdown: staged_breakdown,
            principal,
            class_rank,
            scheduled_principal,
            prepayment_eligible,
            call_cost,
            revolver_draw_capacity,
            revolver_repay_eligible,
            refinanced_fees: zero,
        });
    }

    // --- Step 3b: Refinancings ---
    //
    // Proceeds pay the replacement's own fees and the retired debt directly.
    // Those payments are no claims on the pool; only what is left joins it.
    let mut refinanced_cash = zero_cash;
    let mut new_money = zero_cash;
    for refinancing in runtime
        .refinancings
        .iter()
        .filter(|outcome| outcome.status == crate::capital_structure::RefinancingStatus::Issued)
    {
        for s in &mut staged {
            if s.instrument_id == refinancing.replacement {
                s.breakdown.fees = s.breakdown.fees.checked_sub(refinancing.fees)?;
                s.refinanced_fees = refinancing.fees;
            }
            if s.instrument_id == refinancing.retires {
                let repaid = refinancing.principal_repaid;
                s.principal.pay_scheduled(repaid)?;
                s.breakdown.principal_payment = repaid;
                s.breakdown.scheduled_principal = Some(repaid);
                s.breakdown.prepayment_premium = Some(refinancing.premium);
                s.scheduled_principal = s.principal.get_scheduled_capacity()?;
            }
        }
        refinanced_cash = refinanced_cash
            .checked_add(refinancing.proceeds)?
            .checked_sub(refinancing.new_money)?;
        new_money = new_money.checked_add(refinancing.new_money)?;
    }
    let raw_cash = raw_cash.checked_add(new_money)?;

    // --- Step 4a: Debt-service reserve draws (before revolver auto-draw or shortfalls) ---
    // Seed any uninitialized reserve accounts from their opening balances and
    // verify currency alignment against the waterfall pool currency.
    for reserve in &waterfall_spec.reserves {
        if reserve.opening_balance.currency() != cash_currency {
            return Err(crate::error::Error::CurrencyMismatch(
                cash_currency,
                reserve.opening_balance.currency(),
            ));
        }
        state
            .reserve_balances
            .entry(reserve.id.clone())
            .or_insert(reserve.opening_balance);
    }

    let mut scheduled_claims = zero_cash;
    for s in &staged {
        scheduled_claims = scheduled_claims
            .checked_add(s.breakdown.fees)?
            .checked_add(s.breakdown.interest_expense_cash)?
            .checked_add(s.scheduled_principal)?;
    }

    let mut total_reserve_release = zero_cash;
    let mut total_reserve_funding = zero_cash;
    if !waterfall_spec.reserves.is_empty() {
        let cash_for_ds = if raw_cash.amount_decimal() > rust_decimal::Decimal::ZERO {
            raw_cash
        } else {
            zero_cash
        };
        if cash_for_ds.amount_decimal() < scheduled_claims.amount_decimal() {
            let mut ds_deficit = scheduled_claims.checked_sub(cash_for_ds)?;
            for reserve in &waterfall_spec.reserves {
                if !reserve.allow_debt_service_draw
                    || ds_deficit.amount_decimal() <= rust_decimal::Decimal::ZERO
                {
                    continue;
                }
                if let Some(bal) = state.reserve_balances.get_mut(&reserve.id)
                    && bal.amount_decimal() > rust_decimal::Decimal::ZERO
                {
                    let draw = if ds_deficit.amount_decimal() < bal.amount_decimal() {
                        ds_deficit
                    } else {
                        *bal
                    };
                    *bal = bal.checked_sub(draw)?;
                    total_reserve_release = total_reserve_release.checked_add(draw)?;
                    ds_deficit = ds_deficit.checked_sub(draw)?;
                }
            }
        }
    }

    // --- Step 4b: Dynamic revolver auto-draw (forecast periods only; per-facility DrawStop via revolver_draw_capacity) ---
    let mut total_revolver_draws = zero_cash;
    let mut revolver_drawn_this_period: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    if !runtime.is_actual
        && let Some(rl) = &waterfall_spec.revolver_liquidity
        && rl.auto_draw
    {
        let target_pool = scheduled_claims.checked_add(min_cash)?;
        let cash_with_reserve = raw_cash.checked_add(total_reserve_release)?;
        if cash_with_reserve.amount_decimal() < target_pool.amount_decimal() {
            let mut remaining_shortfall = target_pool.checked_sub(cash_with_reserve)?;
            for facility_id in &rl.facility_ids {
                if remaining_shortfall.amount_decimal() <= rust_decimal::Decimal::ZERO {
                    break;
                }
                if let Some(s) = staged.iter_mut().find(|s| s.instrument_id == *facility_id)
                    && let Some(cap) = s.revolver_draw_capacity
                    && cap.amount_decimal() > rust_decimal::Decimal::ZERO
                {
                    let draw = if remaining_shortfall.amount_decimal() < cap.amount_decimal() {
                        remaining_shortfall
                    } else {
                        cap
                    };
                    s.principal.record_draw(draw)?;
                    add_optional_money(&mut s.breakdown.revolver_draw, Some(draw))?;
                    add_optional_money(&mut s.breakdown.funding_proceeds, Some(draw))?;
                    add_optional_money(&mut s.breakdown.funding_principal, Some(draw))?;
                    s.revolver_draw_capacity = Some(cap.checked_sub(draw)?);
                    total_revolver_draws = total_revolver_draws.checked_add(draw)?;
                    remaining_shortfall = remaining_shortfall.checked_sub(draw)?;
                    revolver_drawn_this_period.insert(facility_id.clone());
                }
            }
            if remaining_shortfall.amount_decimal() > rust_decimal::Decimal::ZERO {
                warnings.push(EvalWarning::CapitalStructure {
                    period: context.period_id,
                    warning: CapitalStructureWarning::RevolverExhausted {
                        shortfall: remaining_shortfall.amount(),
                    },
                });
            }
        }
    }

    let operating_plus_revolver = raw_cash.checked_add(total_revolver_draws)?;
    let floored_operating =
        if operating_plus_revolver.amount_decimal() < rust_decimal::Decimal::ZERO {
            warnings.push(EvalWarning::CapitalStructure {
                period: context.period_id,
                warning: CapitalStructureWarning::NegativeAvailableCashFloored {
                    node_id: waterfall_spec.available_cash_node.clone(),
                    amount: operating_plus_revolver.amount(),
                },
            });
            zero_cash
        } else {
            operating_plus_revolver
        };
    let initial_available_cash = floored_operating.checked_add(total_reserve_release)?;

    // --- Step 5: Available cash caps ---
    //
    // Each principal rung sees the balance and cash left by earlier rungs.
    // Separate maps keep caller-supplied instrument ids from colliding with
    // synthetic category prefixes such as `fees::` or `principal::`.
    let mut interest_shortfalls: IndexMap<String, Money> = IndexMap::new();
    let mut fee_shortfalls: IndexMap<String, Money> = IndexMap::new();
    let equity_distribution: Money;
    let retained_cash: Money;
    let mut prepayments = Vec::new();
    let mut postings = IndexMap::new();
    let available_cash;
    {
        let mut remaining_cash = initial_available_cash;
        // Snapshot planned interest and fees so every unpaid amount, however
        // small, is carried forward instead of evaporating when cash runs out.
        let planned_interest: Vec<Money> = staged
            .iter()
            .map(|s| s.breakdown.interest_expense_cash)
            .collect();
        let planned_fees: Vec<Money> = staged.iter().map(|s| s.breakdown.fees).collect();
        let mut paid = PaidAhead::zero(cash_currency);
        let mut auto_repay_done = false;
        let run_auto_repay = |staged: &mut [StagedInstrumentFlow],
                              remaining_cash: &mut Money,
                              auto_repay_done: &mut bool|
         -> Result<()> {
            if *auto_repay_done || runtime.is_actual {
                return Ok(());
            }
            *auto_repay_done = true;
            let Some(rl) = &waterfall_spec.revolver_liquidity else {
                return Ok(());
            };
            if !rl.auto_repay {
                return Ok(());
            }
            let mut excess = spendable_excess(*remaining_cash, min_cash)?;
            if excess.amount_decimal() <= rust_decimal::Decimal::ZERO {
                return Ok(());
            }
            for facility_id in rl.facility_ids.iter().rev() {
                if excess.amount_decimal() <= rust_decimal::Decimal::ZERO {
                    break;
                }
                if let Some(s) = staged.iter_mut().find(|s| {
                    s.instrument_id == *facility_id
                        && s.revolver_repay_eligible
                        && !revolver_drawn_this_period.contains(&s.instrument_id)
                }) {
                    let cap = s.principal.get_prepayment_capacity();
                    if cap.amount_decimal() > rust_decimal::Decimal::ZERO {
                        let repay = if excess.amount_decimal() < cap.amount_decimal() {
                            excess
                        } else {
                            cap
                        };
                        s.principal.pay_prepayment(repay)?;
                        s.breakdown.principal_payment =
                            s.breakdown.principal_payment.checked_add(repay)?;
                        add_optional_money(&mut s.breakdown.voluntary_prepayment, Some(repay))?;
                        excess = excess.checked_sub(repay)?;
                        *remaining_cash = remaining_cash.checked_sub(repay)?;
                    }
                }
            }
            Ok(())
        };
        let mut record = |kind: PaymentPriority,
                          requested: Money,
                          paid: PrepaymentPaid,
                          carried: bool|
         -> Result<()> {
            let unpaid = requested.checked_sub(paid.principal)?;
            prepayments.push(crate::capital_structure::PrepaymentOutcome {
                kind,
                requested,
                paid: paid.principal,
                premium: paid.premium,
                unpaid,
                carried: if carried { unpaid } else { zero_cash },
                not_callable: paid.not_callable,
            });
            Ok(())
        };
        for priority in &waterfall_spec.priority_of_payments {
            match priority {
                PaymentPriority::Fees => {
                    apply_cash_cap_to_category(&mut staged, &mut remaining_cash, "fee", |s| {
                        &mut s.breakdown.fees
                    })?;
                    for s in &staged {
                        paid.fees = paid.fees.checked_add(s.breakdown.fees)?;
                    }
                }
                PaymentPriority::Interest => {
                    apply_cash_cap_to_category(
                        &mut staged,
                        &mut remaining_cash,
                        "cash interest",
                        |s| &mut s.breakdown.interest_expense_cash,
                    )?;
                    for s in &staged {
                        paid.cash_interest = paid
                            .cash_interest
                            .checked_add(s.breakdown.interest_expense_cash)?;
                    }
                }
                PaymentPriority::Amortization => {
                    // Earlier prepayments extinguish the same principal as
                    // this scheduled claim. Only a remaining, unpaid claim
                    // may become arrears.
                    for s in &mut staged {
                        s.scheduled_principal = s.principal.get_scheduled_capacity()?;
                    }
                    let allocations = allocate_by_class(&mut staged, &mut remaining_cash, |s| {
                        Ok(s.scheduled_principal)
                    })?;
                    for (s, allocated) in staged.iter_mut().zip(allocations) {
                        s.scheduled_principal = allocated;
                        s.principal.pay_scheduled(s.scheduled_principal)?;
                        s.breakdown.principal_payment = s
                            .breakdown
                            .principal_payment
                            .checked_add(s.scheduled_principal)?;
                        add_optional_money(
                            &mut s.breakdown.scheduled_principal,
                            Some(s.scheduled_principal),
                        )?;
                    }
                    for s in &staged {
                        paid.scheduled_principal = paid
                            .scheduled_principal
                            .checked_add(s.scheduled_principal)?;
                    }
                }
                PaymentPriority::Reserve => {
                    use crate::capital_structure::{CashTrapTrigger, ReserveTargetSpec};
                    let period_months: f64 = context
                        .history
                        .period_bounds(&context.period_id)
                        .map_or(3.0, |(start, end)| {
                            let month_diff = (end.year() - start.year()) * 12
                                + (end.month() as i32 - start.month() as i32);
                            if month_diff >= 1 && start.day() == end.day() {
                                f64::from(month_diff)
                            } else {
                                ((end - start).whole_days() as f64 / (365.25 / 12.0)).max(1.0)
                            }
                        });
                    let paid_ds = paid.scheduled_debt_service()?;
                    for reserve in &waterfall_spec.reserves {
                        let mut bal = state
                            .reserve_balances
                            .get(&reserve.id)
                            .copied()
                            .unwrap_or(reserve.opening_balance);
                        let target = match &reserve.target {
                            ReserveTargetSpec::Fixed { amount } => *amount,
                            ReserveTargetSpec::Expression { expression } => {
                                let t =
                                    eval_money(context, expression, cash_currency, &mut warnings)?;
                                if t.amount_decimal() < rust_decimal::Decimal::ZERO {
                                    return Err(input_error(
                                        context,
                                        expression,
                                        "evaluated to negative reserve target",
                                    ));
                                }
                                t
                            }
                            ReserveTargetSpec::MonthsOfDebtService { months } => {
                                let factor = f64::from(*months) / period_months;
                                paid_ds.checked_mul_f64(factor)?.round(
                                    finstack_quant_core::config::RoundingMode::MidpointAwayFromZero,
                                )
                            }
                        };

                        // Determine whether an inline or covenant cash trap is active for this reserve.
                        let inline_trap_fraction = match &reserve.cash_trap {
                            Some(trap) => {
                                let triggered = match &trap.trigger {
                                    CashTrapTrigger::MinPaidDscr {
                                        cash_measure,
                                        threshold,
                                    } => {
                                        if paid_ds.amount_decimal() <= rust_decimal::Decimal::ZERO {
                                            false
                                        } else {
                                            let cfads = eval_money(
                                                context,
                                                cash_measure,
                                                cash_currency,
                                                &mut warnings,
                                            )?;
                                            (cfads.amount() / paid_ds.amount()) < *threshold
                                        }
                                    }
                                    CashTrapTrigger::Expression { condition } => {
                                        eval_bool(context, condition, &mut warnings)?
                                    }
                                };
                                if triggered { trap.trap_fraction } else { 0.0 }
                            }
                            None => 0.0,
                        };
                        let covenant_trap_fraction = state
                            .active_covenant_flags
                            .trapped_reserves
                            .get(&Some(reserve.id.clone()))
                            .copied()
                            .unwrap_or(0.0);
                        let effective_trap_fraction =
                            inline_trap_fraction.max(covenant_trap_fraction);

                        // 1. Replenish reserve up to target, or release excess when allowed and untrapped.
                        if bal.amount_decimal() < target.amount_decimal() {
                            let need = target.checked_sub(bal)?;
                            let excess = spendable_excess(remaining_cash, min_cash)?;
                            let fund = if need.amount_decimal() < excess.amount_decimal() {
                                need
                            } else {
                                excess
                            };
                            if fund.amount_decimal() > rust_decimal::Decimal::ZERO {
                                bal = bal.checked_add(fund)?;
                                remaining_cash = remaining_cash.checked_sub(fund)?;
                                total_reserve_funding = total_reserve_funding.checked_add(fund)?;
                            }
                        } else if bal.amount_decimal() > target.amount_decimal()
                            && reserve.release_excess
                            && effective_trap_fraction == 0.0
                        {
                            let release = bal.checked_sub(target)?;
                            bal = target;
                            remaining_cash = remaining_cash.checked_add(release)?;
                            total_reserve_release = total_reserve_release.checked_add(release)?;
                        }

                        // 2. Apply cash trap if triggered (sweeping to facilities or trapping in reserve).
                        if effective_trap_fraction > 0.0 {
                            let excess = spendable_excess(remaining_cash, min_cash)?;
                            if excess.amount_decimal() > rust_decimal::Decimal::ZERO {
                                let to_trap = excess
                                    .checked_mul_f64(effective_trap_fraction)?
                                    .round(
                                    finstack_quant_core::config::RoundingMode::MidpointAwayFromZero,
                                );
                                let to_trap = if to_trap.amount_decimal() > excess.amount_decimal()
                                {
                                    excess
                                } else {
                                    to_trap
                                };
                                let swept = if let Some(terms) = reserve.terms() {
                                    // A premium comes out of the trapped cash.
                                    let mut trapped = to_trap;
                                    let paid = apply_prepayment(
                                        &mut staged,
                                        &mut trapped,
                                        to_trap,
                                        terms,
                                        |b| &mut b.sweep_prepayment,
                                    )?;
                                    let cash = paid.cash()?;
                                    remaining_cash = remaining_cash.checked_sub(cash)?;
                                    record(PaymentPriority::Sweep, to_trap, paid, false)?;
                                    cash
                                } else {
                                    zero_cash
                                };
                                let trapped_in_reserve = to_trap.checked_sub(swept)?;
                                if trapped_in_reserve.amount_decimal() > rust_decimal::Decimal::ZERO
                                {
                                    bal = bal.checked_add(trapped_in_reserve)?;
                                    remaining_cash =
                                        remaining_cash.checked_sub(trapped_in_reserve)?;
                                    total_reserve_funding =
                                        total_reserve_funding.checked_add(trapped_in_reserve)?;
                                }
                            }
                        }

                        state.reserve_balances.insert(reserve.id.clone(), bal);
                    }
                }
                PaymentPriority::MandatoryPrepayment => {
                    run_auto_repay(&mut staged, &mut remaining_cash, &mut auto_repay_done)?;
                    if let Some(spec) = &waterfall_spec.mandatory_prepayment {
                        let mut excess = spendable_excess(remaining_cash, min_cash)?;
                        let (requested, prepaid) = apply_named_prepay(
                            context,
                            spec,
                            &mut staged,
                            &mut excess,
                            &mut warnings,
                            |b| &mut b.mandatory_prepayment,
                        )?;
                        remaining_cash = remaining_cash.checked_sub(prepaid.cash()?)?;
                        record(*priority, requested, prepaid, false)?;
                    }
                    for ps in &waterfall_spec.proceeds_sweeps {
                        let net_proceeds = eval_money(
                            context,
                            &ps.proceeds_expression,
                            cash_currency,
                            &mut warnings,
                        )?;
                        let reinvested = ps
                            .reinvestment_expression
                            .as_deref()
                            .map(|expr| eval_money(context, expr, cash_currency, &mut warnings))
                            .transpose()?;
                        let measured = ps
                            .rule
                            .compute_sweep_amount(net_proceeds, reinvested)
                            .map_err(|err| {
                                crate::error::Error::capital_structure(format!(
                                    "proceeds sweep ({:?}) in period {}: {err}",
                                    ps.rule.source, context.period_id
                                ))
                            })?
                            .round(finstack_quant_core::config::RoundingMode::MidpointAwayFromZero);
                        let mut excess = spendable_excess(remaining_cash, min_cash)?;
                        if let Some(window_days) = ps.rule.reinvestment_window_days {
                            let (_, period_end) = context
                                .history
                                .period_bounds(&context.period_id)
                                .ok_or_else(|| {
                                    crate::error::Error::capital_structure(format!(
                                        "a proceeds sweep with `reinvestment_window_days` needs the dates of period {}",
                                        context.period_id
                                    ))
                                })?;
                            let close = period_end - time::Duration::days(1);
                            let queue = state
                                .proceeds_obligations
                                .entry(ps.rule.source)
                                .or_default();
                            if measured.amount_decimal() > rust_decimal::Decimal::ZERO {
                                let due_date = close + time::Duration::days(i64::from(window_days));
                                queue.push((due_date, measured));
                            }
                            let mut due = zero_cash;
                            for (date, amount) in queue.iter() {
                                if *date <= close {
                                    due = due.checked_add(*amount)?;
                                }
                            }
                            let prepaid =
                                apply_prepayment(&mut staged, &mut excess, due, ps.terms(), |b| {
                                    &mut b.mandatory_prepayment
                                })?;
                            remaining_cash = remaining_cash.checked_sub(prepaid.cash()?)?;
                            let mut left = prepaid.principal;
                            for (date, amount) in queue.iter_mut() {
                                if *date <= close {
                                    let settled = if left.amount_decimal() < amount.amount_decimal()
                                    {
                                        left
                                    } else {
                                        *amount
                                    };
                                    *amount = amount.checked_sub(settled)?;
                                    left = left.checked_sub(settled)?;
                                }
                            }
                            queue.retain(|(_, amount)| {
                                amount.amount_decimal() > rust_decimal::Decimal::ZERO
                            });
                            if due.amount_decimal() > rust_decimal::Decimal::ZERO
                                || prepaid.principal.amount_decimal() > rust_decimal::Decimal::ZERO
                            {
                                record(*priority, due, prepaid, true)?;
                            }
                        } else {
                            let prepaid = apply_prepayment(
                                &mut staged,
                                &mut excess,
                                measured,
                                ps.terms(),
                                |b| &mut b.mandatory_prepayment,
                            )?;
                            remaining_cash = remaining_cash.checked_sub(prepaid.cash()?)?;
                            if measured.amount_decimal() > rust_decimal::Decimal::ZERO
                                || prepaid.principal.amount_decimal() > rust_decimal::Decimal::ZERO
                            {
                                record(*priority, measured, prepaid, false)?;
                            }
                        }
                    }
                }
                PaymentPriority::Sweep => {
                    run_auto_repay(&mut staged, &mut remaining_cash, &mut auto_repay_done)?;
                    if let Some(spec) = &waterfall_spec.ecf_sweep {
                        let measured = calculate_ecf_sweep(
                            context,
                            spec,
                            &paid,
                            &staged,
                            state.active_covenant_flags.covenant_sweep_floor,
                            cash_currency,
                            &mut warnings,
                        )?;
                        let mut excess = spendable_excess(remaining_cash, min_cash)?;
                        let Some(lag) = spec.payment_lag_days else {
                            // Paid in the period it is measured; an unpaid
                            // amount is reported, not carried.
                            let swept = apply_prepayment(
                                &mut staged,
                                &mut excess,
                                measured,
                                spec.terms(),
                                |b| &mut b.sweep_prepayment,
                            )?;
                            remaining_cash = remaining_cash.checked_sub(swept.cash()?)?;
                            record(*priority, measured, swept, false)?;
                            continue;
                        };
                        // A dated obligation: due `lag` days after this
                        // period's close, paid in the period that holds its
                        // due date, oldest first, with arrears carried.
                        let (_, period_end) = context
                            .history
                            .period_bounds(&context.period_id)
                            .ok_or_else(|| {
                                crate::error::Error::capital_structure(format!(
                                    "a sweep with `payment_lag_days` needs the dates of period {}",
                                    context.period_id
                                ))
                            })?;
                        let close = period_end - time::Duration::days(1);
                        if measured.amount_decimal() > rust_decimal::Decimal::ZERO {
                            state
                                .sweep_obligations
                                .push((close + time::Duration::days(i64::from(lag)), measured));
                        }
                        let mut due = zero_cash;
                        for (date, amount) in &state.sweep_obligations {
                            if *date <= close {
                                due = due.checked_add(*amount)?;
                            }
                        }
                        let swept =
                            apply_prepayment(&mut staged, &mut excess, due, spec.terms(), |b| {
                                &mut b.sweep_prepayment
                            })?;
                        remaining_cash = remaining_cash.checked_sub(swept.cash()?)?;
                        let mut left = swept.principal;
                        for (date, amount) in &mut state.sweep_obligations {
                            if *date <= close {
                                let settled = if left.amount_decimal() < amount.amount_decimal() {
                                    left
                                } else {
                                    *amount
                                };
                                *amount = amount.checked_sub(settled)?;
                                left = left.checked_sub(settled)?;
                            }
                        }
                        state.sweep_obligations.retain(|(_, amount)| {
                            amount.amount_decimal() > rust_decimal::Decimal::ZERO
                        });
                        record(*priority, due, swept, true)?;
                    }
                }
                PaymentPriority::VoluntaryPrepayment => {
                    run_auto_repay(&mut staged, &mut remaining_cash, &mut auto_repay_done)?;
                    if let Some(spec) = &waterfall_spec.voluntary_prepayment {
                        let mut excess = spendable_excess(remaining_cash, min_cash)?;
                        let (requested, prepaid) = apply_named_prepay(
                            context,
                            spec,
                            &mut staged,
                            &mut excess,
                            &mut warnings,
                            |b| &mut b.voluntary_prepayment,
                        )?;
                        remaining_cash = remaining_cash.checked_sub(prepaid.cash()?)?;
                        paid.voluntary_prepayment =
                            paid.voluntary_prepayment.checked_add(prepaid.principal)?;
                        record(*priority, requested, prepaid, false)?;
                    }
                }
                PaymentPriority::Equity => {
                    run_auto_repay(&mut staged, &mut remaining_cash, &mut auto_repay_done)?;
                }
            }
        }
        run_auto_repay(&mut staged, &mut remaining_cash, &mut auto_repay_done)?;

        // Terminal residual allocation: ring-fenced minimum cash stays in
        // `retained_cash`; excess above minimum cash goes to Equity unless
        // blocked by `distribution_gate` (which traps or sweeps it).
        let mut excess = spendable_excess(remaining_cash, min_cash)?;
        let reserved = remaining_cash.checked_sub(excess)?;
        if terminal_equity {
            let gate_open = !state.active_covenant_flags.block_distributions
                && match &waterfall_spec.distribution_gate {
                    Some(gate) => eval_bool(context, &gate.condition, &mut warnings)?,
                    None => true,
                };
            if gate_open {
                (equity_distribution, retained_cash) =
                    apply_untargeted_cash_trap(excess, reserved, state)?;
            } else {
                if excess.amount_decimal() > rust_decimal::Decimal::ZERO {
                    let blocked = excess;
                    warnings.push(EvalWarning::CapitalStructure {
                        period: context.period_id,
                        warning: CapitalStructureWarning::DistributionBlocked {
                            amount: blocked.amount(),
                        },
                    });
                    if let Some(gate) = &waterfall_spec.distribution_gate
                        && let Some(terms) = gate.terms()
                    {
                        let swept =
                            apply_prepayment(&mut staged, &mut excess, blocked, terms, |b| {
                                &mut b.sweep_prepayment
                            })?;
                        remaining_cash = remaining_cash.checked_sub(swept.cash()?)?;
                        record(PaymentPriority::Sweep, blocked, swept, false)?;
                    }
                }
                equity_distribution = zero_cash;
                retained_cash = remaining_cash;
            }
        } else {
            equity_distribution = zero_cash;
            retained_cash = remaining_cash;
        }

        // Per-instrument shortfall: planned − allocated, exactly. Unpaid debt
        // service does not evaporate, whatever its size — it is carried as a
        // claim in the next period. Interest and fees are tracked in
        // *separate* buckets so a fee arrears re-enters the fee category (not
        // demoted into interest, which ranks one rung lower).
        for (idx, s) in staged.iter().enumerate() {
            let unpaid_interest =
                planned_interest[idx].checked_sub(s.breakdown.interest_expense_cash)?;
            if unpaid_interest.amount_decimal() > rust_decimal::Decimal::ZERO {
                interest_shortfalls.insert(s.instrument_id.clone(), unpaid_interest);
                warnings.push(EvalWarning::CapitalStructure {
                    period: context.period_id,
                    warning: CapitalStructureWarning::InterestShortfall {
                        instrument_id: s.instrument_id.clone(),
                        amount: unpaid_interest.amount(),
                    },
                });
            }

            let unpaid_fees = planned_fees[idx].checked_sub(s.breakdown.fees)?;
            if unpaid_fees.amount_decimal() > rust_decimal::Decimal::ZERO {
                fee_shortfalls.insert(s.instrument_id.clone(), unpaid_fees);
                warnings.push(EvalWarning::CapitalStructure {
                    period: context.period_id,
                    warning: CapitalStructureWarning::FeeShortfall {
                        instrument_id: s.instrument_id.clone(),
                        amount: unpaid_fees.amount(),
                    },
                });
            }

            let unpaid_principal = s.principal.get_scheduled_capacity()?;
            if unpaid_principal.amount_decimal() > rust_decimal::Decimal::ZERO {
                warnings.push(EvalWarning::CapitalStructure {
                    period: context.period_id,
                    warning: CapitalStructureWarning::PrincipalShortfall {
                        instrument_id: s.instrument_id.clone(),
                        amount: unpaid_principal.amount(),
                    },
                });
            }
        }

        for s in &mut staged {
            s.breakdown.fees = s.breakdown.fees.checked_add(s.refinanced_fees)?;
        }

        // Whatever cash survives the priority stack is the residual. Total
        // sources (operating pool + revolver draws + reserve releases +
        // refinancing proceeds) reconcile exactly to total uses (debt service +
        // reserve funding + equity + retained).
        available_cash = floored_operating
            .checked_add(total_reserve_release)?
            .checked_add(refinanced_cash)?;
        let mut uses = equity_distribution
            .checked_add(retained_cash)?
            .checked_add(total_reserve_funding)?;
        for s in &staged {
            uses = uses
                .checked_add(s.breakdown.fees)?
                .checked_add(s.breakdown.interest_expense_cash)?
                .checked_add(s.breakdown.principal_payment)?;
            if let Some(premium) = s.breakdown.prepayment_premium {
                uses = uses.checked_add(premium)?;
            }
        }
        if uses != available_cash {
            return Err(crate::error::Error::capital_structure(format!(
                "Waterfall cash does not reconcile in {}: {} {cash_currency} allocated, funded, \
                 and retained against {} {cash_currency} available",
                context.period_id,
                uses.amount(),
                available_cash.amount()
            )));
        }
    }

    // --- Step 6: Period close ---
    //
    // For each instrument:
    // (a) principal_payment is the sum actually allocated by the payment
    // priorities, each bounded by the principal remaining at that rung.
    // (b) Dated principal accounting keeps economic balance changes separate
    // from settlement cash, including unpaid and early-settled installments.
    // (c) PIK is dated principal in the loan's own schedule; an elected
    // coupon capitalizes there, never in this close.
    // (d) accrued_interest retains interest earned but not yet due. Paying
    // principal or toggling a coupon does not extinguish that separate claim.
    // Any cash shortfall in the allocation is interest already due: it is reported
    // as interest_arrears, not accrued, and carried into the next period.
    for s in staged {
        let StagedInstrumentFlow {
            instrument_id,
            mut breakdown,
            principal,
            class_rank: _,
            scheduled_principal: _,
            prepayment_eligible: _,
            call_cost: _,
            revolver_draw_capacity: _,
            revolver_repay_eligible: _,
            refinanced_fees: _,
        } = s;
        let currency = breakdown.interest_expense_cash.currency();
        let zero = Money::from((0_i64, currency));

        // Each cash payment was capped by its dated principal account before
        // consuming cash. Settle that account without deducting cash whose
        // principal movement already occurred in a prior reporting period.
        let principal_close = principal.finish()?;
        let post_pay_amount = principal_close.economic.amount();
        let mut principal_arrears = zero;
        for claim in &principal_close.arrears {
            principal_arrears = principal_arrears.checked_add(claim.amount)?;
        }
        breakdown.principal_arrears = Some(principal_arrears);
        breakdown.principal_advance_reserve = Some(principal_close.reserve);
        let (principal_shortfalls, principal_advances) =
            (principal_close.arrears, principal_close.advances);
        // A materially negative balance means principal exceeded the payable
        // balance — an upstream accounting bug the dust floor must not mask.
        // The per-rung caps make this unreachable; keep it as a loud
        // invariant guard rather than letting the floor absorb it.
        let dust = crate::capital_structure::period_flows::half_minor_unit(currency);
        if post_pay_amount < -dust {
            return Err(crate::error::Error::capital_structure(format!(
                "Post-payment balance for instrument '{instrument_id}' is negative \
                 ({post_pay_amount}): principal payment exceeded the payable balance."
            )));
        }
        // Dust floor: collapse a residual below half a minor unit on full
        // paydown; contractual schedule amounts are not rounded to the unit.
        let post_sweep_balance = if post_pay_amount.abs() < dust {
            zero
        } else {
            Money::new(post_pay_amount, currency)?
        };
        // Contractual and elected PIK are already in payable principal: the
        // schedule capitalizes them on their coupon dates.
        let closing_balance = post_sweep_balance;
        state.set_closing_balance(instrument_id.to_string(), closing_balance);
        breakdown.debt_balance = closing_balance;
        if let Some(commitment) = breakdown.commitment {
            let lc = breakdown.lc_outstanding.unwrap_or(zero);
            let utilized = closing_balance.checked_add(lc)?;
            let undrawn = if commitment.amount_decimal() > utilized.amount_decimal() {
                commitment.checked_sub(utilized)?
            } else {
                zero
            };
            breakdown.undrawn_capacity = Some(undrawn);
        }
        // The net principal this waterfall changed outside the contractual
        // schedule: dynamic revolver draws less prepayments paid.
        let mut posted = breakdown.revolver_draw.unwrap_or(zero);
        for prepaid in [
            breakdown.mandatory_prepayment,
            breakdown.voluntary_prepayment,
            breakdown.sweep_prepayment,
        ]
        .into_iter()
        .flatten()
        {
            posted = posted.checked_sub(prepaid)?;
        }
        if posted != zero {
            postings.insert(instrument_id.clone(), posted);
        }

        // Unpaid interest from the available-cash cap is overdue: it is
        // reported as arrears and carried as a claim in the next period's
        // interest category.
        breakdown.interest_arrears = Some(zero);
        if let Some(shortfall) = interest_shortfalls.get(instrument_id.as_str()) {
            breakdown.interest_arrears = Some(*shortfall);
            state
                .interest_shortfall
                .insert(instrument_id.clone(), *shortfall);
        }
        if !principal_shortfalls.is_empty() {
            state
                .principal_shortfall
                .insert(instrument_id.clone(), principal_shortfalls);
        }
        if !principal_advances.is_empty() {
            state
                .principal_advance_payments
                .insert(instrument_id.clone(), principal_advances);
        }
        // Unpaid fees are carried in their own bucket so they re-enter the fee
        // category next period rather than being demoted into interest.
        if let Some(shortfall) = fee_shortfalls.get(instrument_id.as_str()) {
            state
                .fee_shortfall
                .insert(instrument_id.clone(), *shortfall);
        }

        breakdown.validate_currency_invariant().map_err(|e| {
            crate::error::Error::capital_structure(format!(
                "Currency invariant violated after waterfall mutation for {instrument_id}: {e}"
            ))
        })?;

        result.insert(instrument_id, breakdown);
    }

    let reserve_balances: IndexMap<String, Money> = waterfall_spec
        .reserves
        .iter()
        .filter_map(|r| {
            state
                .reserve_balances
                .get(&r.id)
                .map(|bal| (r.id.clone(), *bal))
        })
        .collect();
    let has_reserves = !waterfall_spec.reserves.is_empty();

    Ok(WaterfallPeriodResult {
        flows: result,
        warnings,
        equity_distribution: Some(equity_distribution),
        retained_cash: Some(retained_cash),
        prepayments,
        available_cash: Some(available_cash),
        revolver_draws: waterfall_spec
            .revolver_liquidity
            .as_ref()
            .map(|_| total_revolver_draws),
        reserve_balances,
        reserve_funding: has_reserves.then_some(total_reserve_funding),
        reserve_release: has_reserves.then_some(total_reserve_release),
        postings,
        pik_request,
    })
}

/// The period's allocatable cash: the pre-debt-service pool, with a negative
/// pool reported as a funding shortfall and allocated as zero.
pub(super) fn available_cash(
    context: &EvaluationContext,
    waterfall_spec: &WaterfallSpec,
    currency: finstack_quant_core::currency::Currency,
    warnings: &mut Vec<EvalWarning>,
) -> Result<Money> {
    let node = &waterfall_spec.available_cash_node;
    let cash = eval_money(context, node, currency, warnings)?;
    // The shortfall itself must stay visible: without this warning the period
    // simply shorts every creditor and the negative signal disappears.
    if cash.amount_decimal() < rust_decimal::Decimal::ZERO {
        warnings.push(EvalWarning::CapitalStructure {
            period: context.period_id,
            warning: CapitalStructureWarning::NegativeAvailableCashFloored {
                node_id: node.clone(),
                amount: cash.amount(),
            },
        });
        return Ok(Money::from((0_i64, currency)));
    }
    Ok(cash)
}
