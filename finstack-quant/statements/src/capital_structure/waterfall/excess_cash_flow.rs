//! Excess-cash-flow sizing from the agreement's elected formula.

use crate::capital_structure::waterfall_spec::{EcfSweepSpec, EcfTerm};
use crate::error::Result;
use crate::evaluator::EvaluationContext;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

use super::cash_distribution::StagedInstrumentFlow;
use super::{eval_money, eval_number};

/// Debt service already paid by the priorities ahead of the ECF sweep.
pub(super) struct PaidAhead {
    /// Cash interest paid, including carried coupon arrears.
    pub cash_interest: Money,
    /// Scheduled principal paid, including carried amortization arrears.
    pub scheduled_principal: Money,
    /// Fees paid, including carried fee arrears.
    pub fees: Money,
    /// Voluntary prepayments paid by an earlier `VoluntaryPrepayment` rung.
    pub voluntary_prepayment: Money,
}

impl PaidAhead {
    pub(super) fn zero(currency: Currency) -> Self {
        let zero = Money::from((0_i64, currency));
        Self {
            cash_interest: zero,
            scheduled_principal: zero,
            fees: zero,
            voluntary_prepayment: zero,
        }
    }

    /// Combined paid scheduled debt service (`fees + cash_interest + scheduled_principal`).
    pub(super) fn scheduled_debt_service(&self) -> Result<Money> {
        Ok(self
            .fees
            .checked_add(self.cash_interest)?
            .checked_add(self.scheduled_principal)?)
    }
}

/// The amount the sweep requests in the period.
///
/// `ECF = cash_measure - Σ deductions + Σ credits`, every term elected by the
/// specification and summed in exact money; the request is the effective sweep
/// fraction (resolved via `step_down` if configured, otherwise
/// `spec.sweep_fraction`, and floored by `covenant_sweep_floor`) of a
/// positive ECF and zero otherwise. A paid-debt-service term is the amount the
/// earlier priorities actually allocated this period.
pub(super) fn calculate_ecf_sweep(
    context: &EvaluationContext,
    spec: &EcfSweepSpec,
    paid: &PaidAhead,
    staged: &[StagedInstrumentFlow],
    covenant_sweep_floor: f64,
    currency: Currency,
    warnings: &mut Vec<crate::evaluator::EvalWarning>,
) -> Result<Money> {
    let mut term = |term: &EcfTerm| -> Result<Money> {
        Ok(match term {
            EcfTerm::Input { expression } => eval_money(context, expression, currency, warnings)?,
            EcfTerm::PaidCashInterest => paid.cash_interest,
            EcfTerm::PaidFees => paid.fees,
            EcfTerm::PaidScheduledPrincipal => paid.scheduled_principal,
            EcfTerm::PaidVoluntaryPrepayment => paid.voluntary_prepayment,
        })
    };
    let mut ecf = term(&EcfTerm::Input {
        expression: spec.cash_measure.clone(),
    })?;
    for deduction in &spec.deductions {
        ecf = ecf.checked_sub(term(deduction)?)?;
    }
    for credit in &spec.credits {
        ecf = ecf.checked_add(term(credit)?)?;
    }
    if ecf.amount_decimal() <= rust_decimal::Decimal::ZERO {
        return Ok(Money::from((0_i64, currency)));
    }
    let base_fraction = match &spec.step_down {
        Some(step_down) => {
            if let Some(psl) = &step_down.pre_sweep_leverage {
                let denom = eval_money(context, &psl.denominator, currency, warnings)?;
                if denom.amount_decimal() <= rust_decimal::Decimal::ZERO {
                    spec.sweep_fraction
                } else {
                    let mut pre_sweep_debt = Money::from((0_i64, currency));
                    for s in staged {
                        if psl.facilities.includes(&s.instrument_id) {
                            pre_sweep_debt =
                                pre_sweep_debt.checked_add(s.principal.economic_balance())?;
                        }
                    }
                    let ratio = pre_sweep_debt.amount() / denom.amount();
                    step_down.resolve_fraction(ratio, spec.sweep_fraction)
                }
            } else {
                let metric_val = eval_number(context, &step_down.metric, warnings)?;
                step_down.resolve_fraction(metric_val, spec.sweep_fraction)
            }
        }
        None => spec.sweep_fraction,
    };
    let sweep_fraction = base_fraction.max(covenant_sweep_floor).clamp(0.0, 1.0);
    // The request is the swept fraction rounded to the currency's minor unit.
    Ok(ecf.checked_mul_f64(sweep_fraction)?.round(
        u32::from(currency.decimals()),
        finstack_quant_core::config::RoundingMode::MidpointAwayFromZero,
    )?)
}
