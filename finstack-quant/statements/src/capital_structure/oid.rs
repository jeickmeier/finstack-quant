//! Unamortized original issue discount and upfront fees across periods.
//!
//! The facility owns the amortization path; this ledger carries what is left
//! of it. A write-off lowers the balance and the rest keeps amortizing at the
//! original effective rate, so amortization and write-offs always sum to the
//! discount and fees paid.

use super::cashflows::CashflowBreakdown;
use super::period_flows::funding_principal;
use crate::error::{Error, Result};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::loan_quotes::OidSchedule;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;

/// Unamortized discount and fees of one facility.
#[derive(Debug, Clone)]
pub(crate) struct OidLedger {
    /// The facility's contractual amortization.
    schedule: OidSchedule,
    /// Balance after the last period, net of write-offs.
    unamortized: Money,
}

impl OidLedger {
    /// Open the ledger of a term loan or revolver on the contractual balance
    /// carried into `period_start`; `None` for any other instrument.
    ///
    /// `contractual` is the facility's schedule before any waterfall change.
    pub(crate) fn open(
        instrument: &dyn Instrument,
        contractual: &CashFlowSchedule,
        period_start: Date,
    ) -> Result<Option<Self>> {
        let any = instrument.as_any();
        let schedule = if let Some(loan) = any.downcast_ref::<TermLoan>() {
            loan.oid_schedule(contractual)
        } else if let Some(revolver) = any.downcast_ref::<RevolvingCredit>() {
            revolver.oid_schedule()
        } else {
            return Ok(None);
        }
        .map_err(|error| {
            Error::capital_structure(format!(
                "instrument '{}': its discount and upfront fees cannot be amortized: {error}",
                instrument.id()
            ))
        })?;
        let unamortized = schedule.unamortized_before(period_start)?;
        Ok(Some(Self {
            schedule,
            unamortized,
        }))
    }

    /// Record one period's amortization on `breakdown`. A facility that has
    /// `ended` amortizes to that date, and what is left is written off.
    pub(crate) fn amortize(
        &mut self,
        period: &Period,
        ended: Option<Date>,
        breakdown: &mut CashflowBreakdown,
    ) -> Result<()> {
        let opening = self.unamortized;
        let (start, end) = (period.get_start(), period.get_end());
        let last = ended.map_or(end, |date| date.clamp(start, end));
        let mut rolled = self.schedule.roll(opening, start, last)?;
        if ended.is_some_and(|date| date >= start) && last < end {
            // Discount paid on the last day itself was still incurred. A later
            // draw was cancelled, and its discount was never paid.
            let next = last + time::Duration::days(1);
            let paid = self.schedule.roll(rolled.closing, last, next)?.paid;
            rolled.paid = rolled.paid.checked_add(paid)?;
            rolled.closing = rolled.closing.checked_add(paid)?;
        }
        self.unamortized = rolled.closing;
        breakdown.oid_amortization = Some(
            opening
                .checked_add(rolled.paid)?
                .checked_sub(rolled.closing)?,
        );
        breakdown.oid_write_off = Some(Money::zero(opening.currency()));
        breakdown.unamortized_oid = Some(rolled.closing);
        if ended.is_some() {
            self.write_off(rolled.closing, breakdown)?;
        }
        Ok(())
    }

    /// Write off the share of the balance that a prepayment of `repaid` retired,
    /// or all of it when the facility has `ended`.
    ///
    /// `breakdown` already carries the period's amortization and the principal
    /// left after the prepayment.
    pub(crate) fn prepay(
        &mut self,
        repaid: Money,
        ended: bool,
        breakdown: &mut CashflowBreakdown,
    ) -> Result<()> {
        let before = breakdown.debt_balance.checked_add(repaid)?;
        let amount = if ended || before.amount_decimal() <= Decimal::ZERO {
            self.unamortized
        } else {
            let share = repaid.amount() / before.amount();
            Money::from_model_value(self.unamortized.amount() * share, repaid.currency())?
        };
        self.write_off(amount, breakdown)
    }

    fn write_off(&mut self, amount: Money, breakdown: &mut CashflowBreakdown) -> Result<()> {
        self.unamortized = self.unamortized.checked_sub(amount)?;
        breakdown.unamortized_oid = Some(self.unamortized);
        super::add_optional_money(&mut breakdown.oid_write_off, Some(amount))
    }
}

/// Date on which the facility ended, when no debt remains and none can still
/// be drawn under its schedule at the close of `period`.
///
/// A term loan has ended when it was funded, its balance is zero and
/// `schedule` funds nothing later; the date is its last repayment. A revolver
/// ends only at its maturity, which an acceleration may bring forward: repaying
/// it leaves the commitment.
pub(crate) fn ended_on(
    instrument: &dyn Instrument,
    schedule: &CashFlowSchedule,
    accelerated_maturity: Option<Date>,
    closing_balance: Money,
    period: &Period,
) -> Option<Date> {
    if let Some(revolver) = instrument.as_any().downcast_ref::<RevolvingCredit>() {
        let maturity =
            accelerated_maturity.map_or(revolver.maturity, |date| date.min(revolver.maturity));
        return (maturity < period.get_end()).then_some(maturity);
    }
    if !closing_balance.amount_decimal().is_zero() {
        return None;
    }
    let mut funded = false;
    let mut last = None;
    for flow in schedule.get_flows() {
        let (Some(date), Some(delta)) = (flow.get_balance_date(), flow.get_principal_delta())
        else {
            continue;
        };
        if funding_principal(flow).is_some() {
            if date >= period.get_end() {
                return None;
            }
            funded = true;
        }
        if delta.amount_decimal() < Decimal::ZERO && date < period.get_end() {
            last = last.max(Some(date));
        }
    }
    last.filter(|_| funded)
}
