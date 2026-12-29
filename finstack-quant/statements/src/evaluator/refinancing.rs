//! Issues replacement debt at the start of the period that contains its date.

use super::EvaluationContext;
use super::capital_structure_runtime::{Instruments, open_schedule, rebuild_instrument_schedule};
use crate::capital_structure::oid::OidLedger;
use crate::capital_structure::period_flows::{
    funding_principal, period_principal_claims, principal_repaid_on, scheduled_opening_principal,
};
use crate::capital_structure::waterfall::eval_input;
use crate::capital_structure::{
    CapitalStructureState, Debt, RefinancingOutcome, RefinancingSpec, RefinancingStatus,
};
use crate::error::{Error, Result};
use crate::evaluator::value::Value;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
    PrepaymentPurpose, UpfrontFee,
};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::{OidPolicy, TermLoan};
use rust_decimal::{Decimal, RoundingStrategy};
use std::sync::Arc;

/// Market the schedules are projected on, and the run's valuation date.
type Projection<'a> = (&'a MarketContext, Date);

/// Record each gate's metric at the close of `period`, for the refinancings that
/// come later. A metric without a value clears the reading.
pub(super) fn read_gates(
    state: &mut CapitalStructureState,
    refinancings: &[RefinancingSpec],
    context: &EvaluationContext,
) -> Result<()> {
    for refinancing in refinancings {
        let Some(gate) = &refinancing.gate else {
            continue;
        };
        if !state.unissued.contains(&refinancing.replacement) {
            continue;
        }
        // The status reports an unavailable gate; the metric's own warnings
        // would name a period in which nothing was decided.
        let value = match eval_input(context, &gate.metric, &mut Vec::new())? {
            Value::Money(money) => Some(money.amount()),
            Value::Scalar(metric) | Value::Number(metric) => Some(metric),
            Value::Bool(_) => {
                return Err(Error::capital_structure(format!(
                    "the gate metric '{}' of refinancing '{}' is a condition, not a number",
                    gate.metric, refinancing.replacement
                )));
            }
            Value::Unavailable(_) => None,
        };
        match value.filter(|metric| metric.is_finite()) {
            Some(metric) => {
                state
                    .gate_readings
                    .insert(refinancing.replacement.clone(), metric);
            }
            None => {
                state.gate_readings.shift_remove(&refinancing.replacement);
            }
        }
    }
    Ok(())
}

/// Decide and carry out the refinancings dated in `period`, in date order.
///
/// A replacement that is issued enters `state` with its own schedule, and the
/// retired debt's schedule ends on the refinancing date. Nothing changes for one
/// that does not happen.
pub(super) fn refinance(
    state: &mut CapitalStructureState,
    refinancings: &[RefinancingSpec],
    instruments: &Instruments,
    period: &Period,
    projection: Projection<'_>,
) -> Result<Vec<RefinancingOutcome>> {
    let mut due = Vec::new();
    for refinancing in refinancings {
        let replacement = find(instruments, &refinancing.replacement)?;
        let (date, _) = life(replacement)?;
        if period.get_start() <= date && date < period.get_end() {
            due.push((date, refinancing));
        }
    }
    due.sort_by_key(|(date, _)| *date);
    due.into_iter()
        .map(|(date, refinancing)| {
            refinance_one(state, refinancing, instruments, period, date, projection).map_err(
                |error| {
                    Error::capital_structure(format!(
                        "refinancing '{}' with '{}' on {date}: {error}",
                        refinancing.retires, refinancing.replacement
                    ))
                },
            )
        })
        .collect()
}

fn refinance_one(
    state: &mut CapitalStructureState,
    refinancing: &RefinancingSpec,
    instruments: &Instruments,
    period: &Period,
    date: Date,
    projection: Projection<'_>,
) -> Result<RefinancingOutcome> {
    let id = refinancing.retires.as_str();
    let retired = match state.issued.get(id) {
        Some(issued) => Arc::clone(issued),
        None => Arc::clone(find(instruments, id)?),
    };
    let template = find(instruments, &refinancing.replacement)?;
    let zero = Money::zero(principal_limit(template)?.currency());
    let gate_value = state.gate_readings.get(&refinancing.replacement).copied();
    let not_issued = |status| RefinancingOutcome {
        retires: refinancing.retires.clone(),
        replacement: refinancing.replacement.clone(),
        date,
        status,
        gate_value,
        issued: zero,
        proceeds: zero,
        fees: zero,
        principal_repaid: zero,
        premium: zero,
        uncovered: zero,
        new_money: zero,
    };

    if state.unissued.contains(id) {
        return Ok(not_issued(RefinancingStatus::NothingToRetire));
    }
    if let Some(gate) = &refinancing.gate {
        match gate_value {
            None => return Ok(not_issued(RefinancingStatus::GateUnavailable)),
            Some(metric) if !gate.limit.admits(metric) => {
                return Ok(not_issued(RefinancingStatus::GateFailed));
            }
            Some(_) => {}
        }
    }

    // In the model's first period nothing is carried yet. The discount ledger must
    // open on the whole schedule, before an early repayment shortens it.
    open_schedule(
        state,
        id,
        retired.as_ref(),
        period,
        projection.0,
        projection.1,
    )?;
    let contractual = state.residual_schedules.get(id).cloned().ok_or_else(|| {
        Error::capital_structure(format!("'{id}' has no cashflow schedule to end"))
    })?;
    let (_, stated_maturity) = life(&retired)?;
    let maturity = state
        .accelerated_maturities
        .get(id)
        .map_or(stated_maturity, |accelerated| {
            stated_maturity.min(*accelerated)
        });
    let last = date.min(maturity);
    if scheduled_opening_principal(&contractual, last)?.amount() <= 0.0 {
        return Ok(not_issued(RefinancingStatus::NothingToRetire));
    }

    let early = date < maturity;
    let instalments = principal_repaid_on(&contractual, date)?;
    let (ended, price) = if early {
        match end_early(state, id, retired.as_ref(), &contractual, date, projection)? {
            Some(ended) => ended,
            None => return Ok(not_issued(RefinancingStatus::NotCallable)),
        }
    } else {
        (contractual, 1.0)
    };
    // The payments that end the debt, scheduled instalments of that day included.
    let mut final_payment = zero;
    for claim in period_principal_claims(&ended, period) {
        if claim.balance_date >= last {
            final_payment = final_payment.checked_add(claim.amount)?;
        }
    }
    // Debt that was accelerated into an earlier period is all in arrears by now.
    if final_payment.amount() <= 0.0 && last >= period.get_start() {
        return Err(Error::capital_structure(
            "the final principal payment falls in another period. Date the replacement in the \
             period of that payment, on a business day",
        ));
    }
    let mut principal = final_payment;
    for unpaid in state.principal_shortfall.get(id).into_iter().flatten() {
        principal = principal.checked_add(unpaid.amount)?;
    }
    if principal.amount() <= 0.0 {
        return Ok(not_issued(RefinancingStatus::NothingToRetire));
    }
    // Arrears and an instalment due that day are owed at par, called or not.
    let premium = if early {
        rounded(final_payment.checked_sub(instalments)?, price - 1.0)?
    } else {
        zero
    };

    let new_money = refinancing.new_money.unwrap_or(zero);
    let need = principal.checked_add(premium)?.checked_add(new_money)?;
    let (issued, funding) = size(template, need, date, projection)?;
    let net = funding.net()?;
    if early && net.amount_decimal() < need.amount_decimal() {
        return Ok(not_issued(RefinancingStatus::MaximumTooSmall));
    }

    // The proceeds repay the retired debt before they reach the company.
    let least = |a: Money, b: Money| {
        if a.amount_decimal() < b.amount_decimal() {
            a
        } else {
            b
        }
    };
    // A call is paid in full, and below par it costs less than the principal.
    let principal_repaid = if early {
        principal
    } else {
        least(net, principal)
    };
    let outcome = RefinancingOutcome {
        status: RefinancingStatus::Issued,
        issued: principal_limit(&issued)?,
        proceeds: funding.cash,
        fees: funding.fees,
        principal_repaid,
        premium,
        uncovered: principal.checked_sub(principal_repaid)?,
        new_money: net.checked_sub(principal_repaid)?.checked_sub(premium)?,
        ..not_issued(RefinancingStatus::Issued)
    };

    if early {
        state.accelerated_maturities.insert(id.to_string(), date);
        state.residual_schedules.insert(id.to_string(), ended);
    }
    let replacement = refinancing.replacement.clone();
    // A pricing grid may have set the margin the new loan starts on.
    let schedule = if state.margin_steps.contains_key(&replacement) {
        rebuild_instrument_schedule(
            state,
            &replacement,
            issued.as_ref(),
            projection.0,
            projection.1,
        )?
    } else {
        funding.schedule
    };
    if let Some(ledger) = OidLedger::open(issued.as_ref(), &schedule, period.get_start())? {
        state.oid.insert(replacement.clone(), ledger);
    }
    state
        .residual_schedules
        .insert(replacement.clone(), schedule);
    state.unissued.shift_remove(&replacement);
    state.issued.insert(replacement, issued);
    Ok(outcome)
}

/// The retired debt's schedule cut short on `date`, and the clean price per unit
/// of principal. `None` when it cannot be called.
fn end_early(
    state: &CapitalStructureState,
    id: &str,
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    schedule: &CashFlowSchedule,
    date: Date,
    (market, as_of): Projection<'_>,
) -> Result<Option<(CashFlowSchedule, f64)>> {
    let any = instrument.as_any();
    if let Some(bond) = any.downcast_ref::<Bond>() {
        return Ok(bond
            .redeem(schedule, market, date)?
            .map(|redemption| (redemption.schedule, redemption.price)));
    }
    let price = match any.downcast_ref::<TermLoan>() {
        Some(loan) => {
            match loan.prepayment_price(schedule, market, date, PrepaymentPurpose::Refinancing)? {
                Some(price) => price,
                None => return Ok(None),
            }
        }
        None => 1.0,
    };
    let mut ended = state.clone();
    ended.accelerated_maturities.insert(id.to_string(), date);
    Ok(Some((
        rebuild_instrument_schedule(&ended, id, instrument, market, as_of)?,
        price,
    )))
}

/// Cash of a replacement on its issue date.
struct Funding {
    /// Its full contractual schedule.
    schedule: CashFlowSchedule,
    /// Funding received, net of withheld discount.
    cash: Money,
    /// Fees paid.
    fees: Money,
}

impl Funding {
    fn read(instrument: &Debt, date: Date, (market, as_of): Projection<'_>) -> Result<Self> {
        let schedule = instrument.raw_cashflow_schedule(market, as_of)?;
        let principal = principal_limit(instrument)?;
        let zero = Money::zero(principal.currency());
        let (mut cash, mut fees) = (zero, zero);
        for flow in schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_date() == date)
        {
            // Lender amounts: funding is negative and a fee positive.
            match flow.get_kind() {
                CFKind::Notional => cash = cash.checked_sub(flow.get_amount())?,
                CFKind::Fee => fees = fees.checked_add(flow.get_amount())?,
                _ => {}
            }
        }
        // A bond's schedule starts from its face without a funding row.
        if !schedule
            .get_flows()
            .iter()
            .any(|flow| funding_principal(flow).is_some())
        {
            cash = principal;
        }
        Ok(Self {
            schedule,
            cash,
            fees,
        })
    }

    fn net(&self) -> Result<Money> {
        Ok(self.cash.checked_sub(self.fees)?)
    }
}

/// The smallest issue whose cash after discount and fees is `need`, or the maximum
/// issue when that is less.
///
/// Discount and fees are fixed or proportional to the principal, so the net cash
/// is linear in it. The instrument's own schedule at its maximum gives the answer,
/// up to the rounding of each amount to the minor unit.
fn size(
    template: &Debt,
    need: Money,
    date: Date,
    projection: Projection<'_>,
) -> Result<(Debt, Funding)> {
    let limit = principal_limit(template)?;
    let full = Funding::read(template, date, projection)?;
    let net_full = full.net()?.amount_decimal();
    let (need, limit_amount) = (need.amount_decimal(), limit.amount_decimal());
    if net_full <= need {
        return Ok((Arc::clone(template), full));
    }
    let overflow = || Error::capital_structure("the size of the replacement overflowed");
    let scale = u32::from(limit.currency().decimals());
    let issue = |principal: Decimal| -> Result<(Debt, Funding)> {
        let debt = with_principal(template, Money::from_decimal(principal, limit.currency()))?;
        let funding = Funding::read(&debt, date, projection)?;
        Ok((debt, funding))
    };
    let up = |amount: Decimal| amount.round_dp_with_strategy(scale, RoundingStrategy::AwayFromZero);
    // Each unit of principal raises the same cash once the fixed costs are paid.
    let fixed = fixed_costs(template)?;
    let principal = need
        .checked_add(fixed)
        .zip(net_full.checked_add(fixed))
        .and_then(|(gross, gross_full)| gross.checked_mul(limit_amount)?.checked_div(gross_full))
        .ok_or_else(overflow)?;
    let mut best = issue(up(principal).min(limit_amount))?;
    // Separate rounding of discount and fees can leave it a minor unit short.
    let unit = Decimal::new(1, scale);
    for _ in 0..4 {
        let principal = principal_limit(&best.0)?.amount_decimal();
        if best.1.net()?.amount_decimal() >= need || principal >= limit_amount {
            break;
        }
        best = issue((principal + unit).min(limit_amount))?;
    }
    if best.1.net()?.amount_decimal() < need {
        return Err(Error::capital_structure(format!(
            "no principal up to {limit} raises exactly the {need} needed"
        )));
    }
    Ok(best)
}

/// Discount and upfront fee that do not depend on the principal.
fn fixed_costs(instrument: &Debt) -> Result<Decimal> {
    let Some(loan) = instrument.as_any().downcast_ref::<TermLoan>() else {
        return Ok(Decimal::ZERO);
    };
    let fee = match &loan.upfront_fee {
        Some(UpfrontFee::Amount(fee)) => fee.amount_decimal(),
        _ => Decimal::ZERO,
    };
    let discount = match loan.ddtl.as_ref().and_then(|ddtl| ddtl.oid_policy.as_ref()) {
        Some(OidPolicy::WithheldAmount(oid) | OidPolicy::SeparateAmount(oid)) => {
            oid.amount_decimal()
        }
        _ => Decimal::ZERO,
    };
    fee.checked_add(discount)
        .ok_or_else(|| Error::capital_structure("the fixed costs of the replacement overflowed"))
}

/// The replacement's maximum principal, or its principal once sized.
fn principal_limit(instrument: &Debt) -> Result<Money> {
    let any = instrument.as_any();
    if let Some(loan) = any.downcast_ref::<TermLoan>() {
        Ok(loan.notional_limit)
    } else if let Some(bond) = any.downcast_ref::<Bond>() {
        Ok(bond.notional)
    } else {
        Err(unsupported(instrument))
    }
}

/// The replacement with another principal and otherwise the same terms.
fn with_principal(template: &Debt, principal: Money) -> Result<Debt> {
    let any = template.as_any();
    if let Some(loan) = any.downcast_ref::<TermLoan>() {
        let mut loan = loan.clone();
        loan.notional_limit = principal;
        if let Some(ddtl) = &mut loan.ddtl {
            ddtl.commitment = principal;
            for draw in &mut ddtl.draws {
                draw.amount = principal;
            }
        }
        loan.validate()?;
        Ok(Arc::new(loan))
    } else if let Some(bond) = any.downcast_ref::<Bond>() {
        let mut bond = bond.clone();
        bond.notional = principal;
        bond.validate()?;
        Ok(Arc::new(bond))
    } else {
        Err(unsupported(template))
    }
}

/// Issue date and stated maturity.
fn life(instrument: &Debt) -> Result<(Date, Date)> {
    let any = instrument.as_any();
    if let Some(loan) = any.downcast_ref::<TermLoan>() {
        Ok((loan.issue_date, loan.maturity))
    } else if let Some(bond) = any.downcast_ref::<Bond>() {
        Ok((bond.issue_date, bond.maturity))
    } else if let Some(revolver) = any.downcast_ref::<RevolvingCredit>() {
        Ok((revolver.issue_date, revolver.maturity))
    } else {
        Err(unsupported(instrument))
    }
}

/// `amount * share`, rounded to the currency's minor unit.
fn rounded(amount: Money, share: f64) -> Result<Money> {
    let product = amount.checked_mul_f64(share)?;
    Ok(Money::from_decimal(
        product.amount_decimal().round_dp_with_strategy(
            u32::from(amount.currency().decimals()),
            RoundingStrategy::MidpointAwayFromZero,
        ),
        amount.currency(),
    ))
}

fn find<'a>(instruments: &'a Instruments, id: &str) -> Result<&'a Debt> {
    instruments.get(id).ok_or_else(|| {
        Error::capital_structure(format!(
            "'{id}' is not an instrument of the capital structure"
        ))
    })
}

fn unsupported(instrument: &Debt) -> Error {
    Error::capital_structure(format!(
        "'{}' is not a term loan, bond or revolver that can be refinanced",
        instrument.id()
    ))
}
