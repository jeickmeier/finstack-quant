//! Shared IRR calculation helpers for term loan yield metrics.
//!
//! This module provides unified IRR solving for YTM, YTC, YTW, and YT2Y/3Y/4Y metrics.
//!
//! All helpers select the schedule's cash-settlement flows (PIK excluded) paid
//! after settlement and on or before the exercise date; the redemption leg is
//! the claim remaining after exercise-date events.

use std::sync::Arc;

use crate::term_loan::TermLoan;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::MetricContext;

/// Return the term loan's full internal cashflow schedule — with historical
/// fixings applied to seasoned floating periods — populating the shared
/// `MetricContext` cache on first access.
///
/// Multiple yield/spread metrics on the same loan call this; the cache avoids
/// rebuilding the (potentially large) DDTL/PIK schedule per metric. Using the
/// pricer's `pricing_schedule` (rather than the raw generated schedule) keeps
/// every IRR flow set and settlement accrued consistent with the base PV: the
/// current-period coupon of a seasoned floater reflects its actual fixing, not
/// today's forward projection. The downcast is performed internally so callers
/// don't need to thread an immutable `&TermLoan` borrow through the
/// `&mut MetricContext` access.
pub(super) fn cached_full_schedule(
    context: &mut MetricContext,
) -> finstack_quant_core::Result<Arc<CashFlowSchedule>> {
    crate::loan_quotes::cached_schedule(
        context,
        crate::term_loan::pricing::TermLoanDiscountingPricer::pricing_schedule,
    )
}

/// Dirty purchase price implied by a clean price quote (% of outstanding).
///
/// Loan market convention (LSTA/LMA): a quoted price applies to the
/// **funded outstanding balance at settlement**, not the original commitment,
/// and the buyer additionally pays accrued cash interest:
///
/// `dirty = px/100 × outstanding(settlement) + accrued(settlement)`
///
/// For amortized or partially-drawn loans, quoting against `notional_limit`
/// would overstate the purchase price by the repaid/undrawn fraction.
pub(crate) fn quoted_dirty_from_clean_px(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    as_of: Date,
    px: f64,
) -> finstack_quant_core::Result<Money> {
    let settlement = loan.settlement_date(as_of)?;
    let outstanding = schedule.outstanding_at_dates(&[settlement])?[0].amount();
    let pending_principal = crate::balance_path::principal_due_unpaid(schedule, settlement);
    // A loan clean quote buys the funded balance plus current cash interest.
    let accrued = crate::bond::pricing::settlement::settlement_accrual(
        schedule,
        settlement,
        loan.currency,
        &[],
    )?
    .amount();
    Money::from_model_value(
        px / 100.0 * (outstanding + pending_principal) + accrued,
        loan.currency,
    )
}

/// Resolve the target purchase price for quote-derived term-loan yield metrics.
///
/// Uses the quoted clean price when present, converted to a dirty settlement
/// amount via [`quoted_dirty_from_clean_px`]. Otherwise the instrument PV on
/// `as_of` (`base_value`, from either pricing engine) is carried to the
/// settlement date the yield is measured from.
pub(super) fn target_price_from_quote_or_model(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
    base_value: Money,
) -> finstack_quant_core::Result<Money> {
    if let Some(px) = loan
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
    {
        quoted_dirty_from_clean_px(loan, schedule, as_of, px)
    } else {
        crate::term_loan::pricing::TermLoanDiscountingPricer::value_at_settlement(
            loan, market, as_of, schedule, base_value,
        )
    }
}

/// Solve IRR to an exercise date using kind-aware cashflow filtering.
///
/// This is the core IRR solver used by YTC and YTW metrics.
///
/// # Flow selection
///
/// Every cash-settlement flow ([`CFKind::is_cash_settlement`](finstack_quant_core::cashflow::CFKind::is_cash_settlement), the same set
/// YTM uses) paid after settlement and on or before `exercise_date` is
/// included: coupons, fees, scheduled amortization and redemptions, and
/// negative Notional DDTL funding legs. The redemption parameter is the claim
/// remaining after those exercise-date events, so nothing is counted twice.
/// PIK is excluded (capitalization, not cash). For the maturity leg, pass the
/// final *payment* date (see [`maturity_exercise_date`]) so a final payment
/// rolled past the unadjusted maturity is kept.
///
/// # Arguments
///
/// * `loan` - The term loan instrument
/// * `schedule` - Pre-computed full cashflow schedule (avoids regeneration)
/// * `as_of` - Valuation date
/// * `target_price` - Purchase price (dirty price, typically base PV)
/// * `exercise_date` - Exercise/call/maturity date
/// * `redemption` - Redemption amount at exercise date
///
/// # Returns
///
/// IRR (as decimal) that equates the initial price to the present value of
/// holder-view flows plus redemption.
pub(super) fn solve_irr_to_exercise(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    as_of: Date,
    target_price: Money,
    exercise_date: Date,
    redemption: Money,
) -> finstack_quant_core::Result<f64> {
    // Compute settlement date using loan calendar/business-day conventions.
    let settlement_date = loan.settlement_date(as_of)?;
    if exercise_date <= settlement_date {
        return Err(finstack_quant_core::InputError::InvalidDateRange.into());
    }

    let mut flows: Vec<(Date, f64)> = Vec::with_capacity(schedule.get_flows().len() + 2);

    // Initial price leg at settlement date (negative = cash outflow for purchase)
    flows.push((settlement_date, -target_price.amount()));

    // Scheduled cash paid on or before the exercise date. Redemption covers
    // the remaining claim after PIK capitalization and scheduled principal.
    for cf in schedule.get_flows() {
        if cf.get_date() <= settlement_date || cf.get_date() > exercise_date {
            continue;
        }
        // Same cash-settlement kinds as YTM; PIK is capitalized into the
        // remaining exercise claim.
        if cf.get_kind().is_cash_settlement() {
            flows.push((cf.get_date(), cf.get_amount().amount()));
        }
    }

    // Add explicit redemption at exercise date
    flows.push((exercise_date, redemption.amount()));

    finstack_quant_valuations_core::metrics::returns::xirr_on_basis(
        flows.as_slice(),
        loan.yield_basis,
    )
}

/// Exercise date of the hold-to-maturity leg: the final scheduled payment
/// date, or the contractual maturity if that is later.
///
/// A business-day convention can roll the final coupon and redemption past the
/// unadjusted `loan.maturity`; truncating at the unadjusted date would drop
/// them from the YTW maturity leg while YTM keeps them.
///
/// # Arguments
///
/// * `loan` - Term loan whose contractual `maturity` is the floor.
/// * `schedule` - Full internal cashflow schedule with adjusted payment dates.
pub(super) fn maturity_exercise_date(loan: &TermLoan, schedule: &CashFlowSchedule) -> Date {
    schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_date())
        .max()
        .map_or(loan.maturity, |last| last.max(loan.maturity))
}

/// Assumed par repayment `years` years after settlement: the exit date and the
/// cash the lender receives on it beyond the scheduled payments.
///
/// The exit is the exact calendar date `years` years after settlement, clamped
/// to the end of February, with no business-day roll. The cash is the remaining
/// principal, any principal due but not yet paid, and accrued cash interest.
/// Horizon yields and assumed-life margins share this exit.
///
/// # Arguments
///
/// * `loan` - Term loan whose settlement lag and maturity apply.
/// * `schedule` - Full internal cashflow schedule from [`cached_full_schedule`].
/// * `as_of` - Trade date the settlement date is measured from.
/// * `years` - Assumed life in whole years.
///
/// # Errors
///
/// Returns a validation error when the exit falls after the loan's maturity.
pub(super) fn assumed_exit(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    as_of: Date,
    years: i32,
) -> finstack_quant_core::Result<(Date, Money)> {
    let exit = loan.settlement_date(as_of)?.add_months(12 * years)?;
    if exit > loan.maturity {
        return Err(finstack_quant_core::Error::Validation(format!(
            "TermLoan '{}': repayment {years} years after settlement, on {exit}, falls after \
             maturity on {}",
            loan.id, loan.maturity
        )));
    }
    let (principal, owed) =
        super::super::pricing::call::ExerciseClaims::new(loan, schedule)?.at(exit)?;
    Ok((
        exit,
        Money::from_model_value(principal + owed, loan.currency)?,
    ))
}

/// Exercisable call candidates as `(exercise_date, dirty_redemption)` pairs.
///
/// A loan call entry is an effective-dated **standing** provision: it stays
/// exercisable until the next entry replaces it. Two families of candidates
/// result:
///
/// - **Future-dated provisions** (`call.date > as_of`): candidate at the
///   provision's own effective date, the standard yield-to-call convention.
/// - **The active standing provision** (last entry with `date <= as_of`): the
///   loan is callable *today* at that price — the normal state of a seasoned
///   leveraged loan past its soft-call window. Its candidate exercise date is
///   the first coupon date strictly after settlement (the market convention
///   for evaluating an immediately exercisable prepayment), matching the tree
///   engine's treatment of past-dated provisions as active from step 0.
///
/// Make-whole provisions use the same dated reference-curve redemption as
/// deterministic tree pricing, with the clean floor and accrued cash once.
///
/// # Arguments
///
/// * `loan` - Term loan whose `call_schedule` is resolved; entries after
///   `loan.maturity` are ignored.
/// * `schedule` - Full internal cashflow schedule used to locate the first
///   coupon date after settlement for the standing-call candidate.
/// * `as_of` - Valuation date separating standing from future provisions.
/// * `market` - Reference discount curves for make-whole redemptions.
///
/// Returns an empty vector when the loan has no exercisable calls.
pub(super) fn exercisable_call_candidates(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    as_of: Date,
    market: &finstack_quant_core::market_data::context::MarketContext,
) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
    let Some(cs) = &loan.call_schedule else {
        return Ok(Vec::new());
    };
    let settlement = loan.settlement_date(as_of)?;

    let mut candidates = cs
        .calls
        .iter()
        .filter(|c| c.date > settlement && c.date <= loan.maturity)
        .map(|c| (c.date, c))
        .collect::<Vec<_>>();

    // Active standing provision: only relevant when some entry is already
    // effective (`date <= settlement`). The candidate exercise date is the first
    // coupon date after settlement; the price is the provision active AT that
    // exercise date (a later entry may have replaced the one active today).
    if cs.calls.iter().any(|c| c.date <= settlement) {
        let first_coupon_after_settlement = schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                matches!(
                    cf.get_kind(),
                    finstack_quant_core::cashflow::CFKind::Fixed
                        | finstack_quant_core::cashflow::CFKind::Floating
                        | finstack_quant_core::cashflow::CFKind::Stub
                )
            })
            .map(|cf| cf.get_date())
            .filter(|date| *date > settlement)
            .min();
        if let Some(exercise) = first_coupon_after_settlement
            && let Some(call) = cs.call_in_force(exercise)
            && exercise < loan.maturity
            && !candidates.iter().any(|(d, _)| *d == exercise)
        {
            candidates.push((exercise, call));
        }
    }

    candidates.sort_by_key(|a| a.0);
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let claims = super::super::pricing::call::ExerciseClaims::new(loan, schedule)?;
    candidates
        .into_iter()
        .map(|(exercise, call)| {
            let (outstanding, accrued) = claims.at(exercise)?;
            let clean = super::super::pricing::call::clean_call_price(
                call,
                schedule,
                market,
                exercise,
                outstanding,
                accrued,
            )?;
            Ok((
                exercise,
                Money::from_model_value(clean + accrued, loan.currency)?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term_loan::cashflows::generate_cashflows;
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::{currency::Currency, market_data::context::MarketContext};
    use time::macros::date;

    #[test]
    fn clean_quote_selects_current_loan_claims_without_masking_early_payment() {
        let mut loan = TermLoan::example().expect("quarterly fixed loan");
        loan.issue_date = date!(2020 - 05 - 28);
        loan.maturity = date!(2021 - 11 - 28);
        loan.notional_limit = Money::from((36_000_i64, Currency::USD));
        loan.amortization = AmortizationSpec::None;
        loan.settlement_days = 0;
        loan.validate().expect("valid loan");
        let schedule = generate_cashflows(&loan, &MarketContext::new(), loan.issue_date)
            .expect("contractual schedule");
        // ACT/360 at 6% on USD 36,000 accrues USD 6 a day. August 2020 pays
        // on the 28th after 92 days. In 2021 the same 92-day period pays on
        // Monday 30 August, overlapping two days of the next coupon.
        for (date, expected) in [
            (date!(2020 - 08 - 27), 36_546.0),
            (date!(2020 - 08 - 28), 36_000.0),
            (date!(2020 - 08 - 29), 36_006.0),
            (date!(2021 - 02 - 28), 36_000.0),
            (date!(2021 - 03 - 01), 36_006.0),
            (date!(2021 - 08 - 28), 36_552.0),
            (date!(2021 - 08 - 29), 36_558.0),
            (date!(2021 - 08 - 30), 36_012.0),
        ] {
            let dirty = quoted_dirty_from_clean_px(&loan, &schedule, date, 100.0)
                .expect("supported settlement");
            assert!((dirty.amount() - expected).abs() < 1e-8, "{date}");
        }

        // Modified following rolls Sunday 28 February back to Friday 26.
        // The original period is unsupported both before and after payment.
        for date in [
            date!(2021 - 02 - 25),
            date!(2021 - 02 - 26),
            date!(2021 - 02 - 27),
        ] {
            let error = quoted_dirty_from_clean_px(&loan, &schedule, date, 100.0)
                .expect_err("early payment within settlement period");
            assert!(
                error
                    .to_string()
                    .contains("ending by payment on 2021-02-26")
            );
        }
    }
}
