//! Rebuild a borrowing's schedule after the waterfall changes its principal.
//!
//! The instrument's owner recompiles the contractual schedule from its own
//! terms and the ledger of principal changes the waterfall has posted
//! (prepayments) and of the coupon elections its PIK toggle has made.
//! Statements infers no rate and rewrites no coupon row.

use crate::error::{Error, Result};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::{CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
    LoanScheduleAdjustments, PrincipalPosting,
};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;

/// Recompile `instrument`'s schedule with dynamic `adjustments` applied.
///
/// A posting made at a period close takes effect on the following day: the
/// close day still earns on the old principal. The owner dates the posting's
/// zero-cash principal row on that effective date; it is moved back to the
/// close here, so the schedule's balance at the close and the balance carried
/// into the next period both include the change.
///
/// # Arguments
///
/// * `instrument` - The borrowing. Only a term loan or a deterministic
///   revolver can recompile its schedule from adjustments.
/// * `market` - Market the owner projects floating coupons and reads locked
///   fixings from.
/// * `as_of` - Valuation date of the run, passed to the owner unchanged.
/// * `adjustments` - Postings, coupon elections, dynamic margin steps,
///   draw stop, and accelerated maturity currently in force for the instrument.
///
/// # Errors
///
/// Returns a capital-structure error when the instrument cannot rebuild from
/// adjustments or the owner rejects them, and when the rebuilt schedule does
/// not carry a posting.
pub(crate) fn rebuild_from_adjustments(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    adjustments: &LoanScheduleAdjustments<'_>,
) -> Result<CashFlowSchedule> {
    let any = instrument.as_any();
    let rebuilt = if let Some(loan) = any.downcast_ref::<TermLoan>() {
        loan.cashflow_schedule_with_adjustments(market, as_of, adjustments)
    } else if let Some(revolver) = any.downcast_ref::<RevolvingCredit>() {
        if !adjustments.elections.is_empty() {
            return Err(Error::capital_structure(format!(
                "instrument '{}' is a revolving credit facility, which has no PIK coupon \
                 terms to elect",
                instrument.id()
            )));
        }
        revolver.cashflow_schedule_with_adjustments(market, as_of, adjustments)
    } else {
        return Err(Error::capital_structure(format!(
            "instrument '{}' cannot rebuild its schedule after an adjustment: only a \
             term loan or a revolving credit facility recompiles its coupons, principal and \
             fees from dynamic adjustments",
            instrument.id()
        )));
    }
    .map_err(|error| {
        Error::capital_structure(format!(
            "instrument '{}' could not rebuild its schedule after an adjustment: {error}",
            instrument.id()
        ))
    })?;

    move_postings(
        instrument,
        &rebuilt,
        adjustments.postings,
        PostingClock::Close,
    )
}

pub(super) enum PostingClock {
    Close,
    Effective,
}

// The ledger carries a posting at close. The borrowing earns on the changed
// balance starting the next day. Only rows explicitly owned by the ledger
// move between these clocks.
pub(super) fn move_postings(
    instrument: &dyn Instrument,
    rebuilt: &CashFlowSchedule,
    postings: &[PrincipalPosting],
    clock: PostingClock,
) -> Result<CashFlowSchedule> {
    let currency = rebuilt
        .get_opening()
        .ok_or_else(|| finstack_quant_core::Error::Validation("tracked principal required".into()))?
        .balance
        .currency();
    let zero = Money::from((0_i64, currency));
    let mut flows: Vec<CashFlow> = rebuilt.get_flows().to_vec();
    let mut moved = vec![false; flows.len()];
    for posting in postings {
        let close = posting
            .effective_date
            .previous_day()
            .ok_or_else(|| Error::capital_structure("principal posting date is out of range"))?;
        let (source, target) = match clock {
            PostingClock::Close => (posting.effective_date, close),
            PostingClock::Effective => (close, posting.effective_date),
        };
        let index = flows
            .iter()
            .enumerate()
            .position(|(index, flow)| {
                !moved[index]
                    && flow.get_kind() == posting.get_kind()
                    && flow.get_date() == source
                    && flow.get_balance_date() == Some(source)
                    && flow.get_amount() == zero
                    && flow.get_principal_delta() == Some(posting.delta)
            })
            .ok_or_else(|| {
                Error::capital_structure(format!(
                    "instrument '{}': the rebuilt schedule does not carry the principal change \
                     of {} effective {}",
                    instrument.id(),
                    posting.delta,
                    posting.effective_date
                ))
            })?;
        flows[index] = CashFlowParams::new(target, None, zero, posting.get_kind(), 0.0, None)
            .with_principal(posting.delta, target)
            .build()?;
        moved[index] = true;
    }
    CashFlowSchedule::from_flows(
        flows,
        rebuilt.get_opening().copied(),
        rebuilt.get_meta().clone(),
    )
    .map_err(Into::into)
}
