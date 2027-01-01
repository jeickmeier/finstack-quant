//! Per-period cashflow extraction for a single instrument.
//!
//! The capital-structure evaluator calls this function for each instrument
//! and period and handles currency and FX bookkeeping. The function performs
//! four steps.
//!
//! 1. Pulls the full classified raw schedule, retaining history and PIK events.
//! 2. Requires the period-opening balance of the debt ledger to agree with
//!    the principal the dated schedule carries into the period; a
//!    disagreement is an error and no amount is rescaled.
//! 3. Classifies each in-period flow by `CFKind` into the
//!    [`CashflowBreakdown`] buckets (cash interest, PIK interest, principal,
//!    fees), hedge derivative settlements into net coupon cash, and distress
//!    cash into its own signed amount outside debt service. Margin,
//!    collateral and unknown kinds are rejected.
//! 4. Snapshots the closing balance at `period.end - 1` and the cash interest
//!    earned through the close of that day.

use crate::capital_structure::cashflows::CashflowBreakdown;
use crate::error::Result;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::pricer::InstrumentType;

/// Whose cash the signed amounts of a schedule are.
///
/// A schedule supplied to Statements states this; it is never inferred from
/// the amounts. Principal effects are signed changes of the outstanding
/// balance in either perspective and are not converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulePerspective {
    /// Positive is cash received by the holder of the instrument: the form
    /// every canonical instrument schedule has. For a borrowing the company
    /// is the issuer, so its cash is the negative; a hedge is held by the
    /// company, so its cash is the amount itself.
    Holder,
    /// Positive is cash received by the reporting company.
    Company,
}

impl SchedulePerspective {
    /// The company's signed cash for a schedule amount: receipts positive,
    /// payments negative. This is the one conversion at the boundary.
    fn company_money(self, amount: Money, is_debt: bool) -> Money {
        match self {
            Self::Holder if is_debt => amount.checked_neg(),
            Self::Holder | Self::Company => amount,
        }
    }
}

/// A custom or rebuilt schedule with its stated perspective.
#[derive(Debug, Clone, Copy)]
pub struct SuppliedSchedule<'a> {
    /// The schedule to read in place of the instrument's own.
    pub schedule: &'a CashFlowSchedule,
    /// Whose cash its signed amounts are.
    pub perspective: SchedulePerspective,
}

impl<'a> SuppliedSchedule<'a> {
    /// A schedule in the holder perspective, the form canonical instrument
    /// schedules and Statements' own residual rebuilds have.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Schedule whose positive amounts are cash received by
    ///   the instrument's holder.
    #[must_use]
    pub fn holder(schedule: &'a CashFlowSchedule) -> Self {
        Self {
            schedule,
            perspective: SchedulePerspective::Holder,
        }
    }
}

/// Principal established by a funding flow, independently of cash proceeds.
/// The positive balance delta includes withheld OID and any external
/// capitalization recorded as a zero-cash notional posting.
///
/// # Arguments
///
/// * `flow` - A raw classified cashflow; only notional and revolving funding
///   rows establish new principal. Cash amounts and their dates are preserved.
pub(crate) fn funding_principal(flow: &CashFlow) -> Option<Money> {
    if !matches!(flow.get_kind(), CFKind::Notional | CFKind::RevolvingDraw) {
        return None;
    }
    // New principal is the explicit positive delta, never the cash
    // (record CORE-CONVENTIONS-015 #4, #5).
    flow.get_principal_delta()
        .filter(|delta| delta.amount_decimal() > rust_decimal::Decimal::ZERO)
}

/// Half of `currency`'s minor unit (0.005 for USD, 0.5 for JPY): the bound
/// within which a debt ledger and its dated schedule agree on a balance.
pub(crate) fn half_minor_unit(currency: finstack_quant_core::currency::Currency) -> f64 {
    0.5 * 10f64.powi(-i32::from(currency.decimals()))
}

/// Capitalized amount of a PIK row: its explicit signed principal delta,
/// never its cash amount (record CORE-CONVENTIONS-015 #1, #4). A negative
/// delta is an authorized correction and reduces the capitalized total.
fn pik_capitalized(cf: &CashFlow) -> Result<Money> {
    cf.get_principal_delta().ok_or_else(|| {
        crate::error::Error::capital_structure(format!(
            "PIK row on {} has no principal_delta; its capitalized amount must be explicit",
            cf.get_date()
        ))
    })
}

/// Whether the declared financial-statement instrument carries borrowing principal.
///
/// # Arguments
///
/// * `kind` - Canonical instrument category whose cashflow view and borrowing
///   semantics must belong to the financial-statement instrument union.
pub(crate) fn is_debt_kind(kind: InstrumentType) -> Result<bool> {
    match kind {
        InstrumentType::Bond
        | InstrumentType::Convertible
        | InstrumentType::TermLoan
        | InstrumentType::RevolvingCredit => Ok(true),
        InstrumentType::Irs | InstrumentType::CapFloor | InstrumentType::Swaption => Ok(false),
        _ => Err(crate::error::Error::invalid_input(format!(
            "instrument type '{kind:?}' is not supported in a financial statement capital structure"
        ))),
    }
}

/// Snapshot date used for "end of period" quantities under half-open period semantics `[start, end)`.
///
/// We use `end - 1 day` so that cashflows dated exactly on `period.end` are attributed to the
/// *next* period and do not incorrectly affect the prior period's end-of-period balance/accrual.
pub(crate) fn period_snapshot_date(period: &Period) -> Date {
    period.get_end() - time::Duration::days(1)
}

/// Cash interest earned through the close of the period's last day and unpaid
/// at that close.
///
/// The close includes the interest of its last day, `end - 1`. That is the
/// interest earned before `end` net of settlements on `end`, plus the cash
/// coupons settling on `end`: they were unpaid at the close and cover interest
/// earned before it. A coupon settling on `end` whose accrual runs past `end`
/// would be partly unearned at the close and is rejected.
fn close_accrued_interest(
    instrument: &dyn Instrument,
    schedule: &CashFlowSchedule,
    period: &Period,
) -> Result<Money> {
    let end = period.get_end();
    let mut accrued = instrument.earned_cash_interest(schedule, end)?;
    let unearned = |kind: CFKind| {
        crate::error::Error::capital_structure(format!(
            "instrument '{}': the {kind:?} coupon paid on {end} accrues past its payment \
             date, so its interest earned at the period close is not determined",
            instrument.id(),
        ))
    };
    // A coupon spanning several principal balances carries its accrual clock
    // on the original calculation, not on the composite settlement row.
    let parents = &schedule.get_meta().coupon_calculations;
    if let Some(parent) = parents.iter().find(|parent| {
        parent.payment_date == end
            && !parent.coupon_type.get_cash_fraction().is_zero()
            && parent.accrual.get_end() > end
    }) {
        return Err(unearned(parent.get_kind()));
    }
    for flow in schedule.coupons().filter(|flow| flow.get_date() == end) {
        if parents.is_empty()
            && flow
                .get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_end() > end)
        {
            return Err(unearned(flow.get_kind()));
        }
        accrued = accrued.checked_add(flow.get_amount())?;
    }
    Ok(accrued)
}

/// Whether a holder-perspective flow returns principal to the lender:
/// amortization, prepayment, revolver repayment, or a positive notional
/// (redemption) row.
fn is_repayment_like(flow: &CashFlow) -> bool {
    flow.get_kind().is_repayment_like()
        && (flow.get_kind() != CFKind::Notional || flow.get_amount().amount() > 0.0)
}

/// Distress cash of one instrument in one period: recovery, accrual paid on
/// default and protection payments, each in the company's cash perspective
/// with its actual payment date. These amounts are outside scheduled debt
/// service and change no principal.
///
/// # Arguments
///
/// * `instrument_id` - Capital-structure identifier recorded on each row.
/// * `is_debt` - Whether the company is the issuer (a borrowing) or the
///   holder (a hedge) of the instrument.
/// * `supplied` - The schedule to read and the perspective of its amounts.
/// * `period` - Reporting period; a row belongs to it when its payment date
///   is in `[start, end)`.
pub(crate) fn period_distress_cash(
    instrument_id: &str,
    is_debt: bool,
    supplied: SuppliedSchedule<'_>,
    period: &Period,
) -> Vec<crate::capital_structure::DistressCashflow> {
    supplied
        .schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() >= period.get_start() && flow.get_date() < period.get_end())
        .filter(|flow| {
            matches!(
                flow.get_kind(),
                CFKind::Recovery | CFKind::AccruedOnDefault | CFKind::ProtectionPayment
            )
        })
        .map(|flow| crate::capital_structure::DistressCashflow {
            instrument_id: instrument_id.to_string(),
            payment_date: flow.get_date(),
            kind: flow.get_kind(),
            amount: supplied
                .perspective
                .company_money(flow.get_amount(), is_debt),
        })
        .collect()
}

/// The face a repayment row removes: its explicit principal delta, or its
/// cash when the row carries none.
fn repayment_face(flow: &CashFlow) -> Money {
    flow.get_principal_delta()
        .unwrap_or_else(|| flow.get_amount())
        .abs()
}

/// This period's scheduled principal claims, each with its due date, its
/// economic effective date, its cash and the face that cash settles.
///
/// A claim's identity is its due date, effective date and ordinal among the
/// rows that share both, so it is stable across reporting cadences.
pub(crate) fn period_principal_claims(
    schedule: &CashFlowSchedule,
    period: &Period,
) -> Vec<crate::capital_structure::PrincipalClaim> {
    let mut ordinals = std::collections::BTreeMap::<(Date, Date), usize>::new();
    schedule
        .get_flows()
        .iter()
        .filter(|flow| is_repayment_like(flow))
        .filter(|flow| flow.get_amount().amount() != 0.0)
        // A repayment row carries its explicit balance date.
        .filter_map(|flow| Some((flow, flow.get_balance_date()?)))
        .filter_map(|(flow, balance_date)| {
            let ordinal = ordinals.entry((flow.get_date(), balance_date)).or_default();
            let id = format!("{}/{}/{}", flow.get_date(), balance_date, *ordinal);
            *ordinal += 1;
            (flow.get_date() >= period.get_start() && flow.get_date() < period.get_end()).then(
                || crate::capital_structure::PrincipalClaim {
                    id,
                    payment_date: flow.get_date(),
                    balance_date,
                    amount: flow.get_amount().abs(),
                    face: repayment_face(flow),
                    payments: Vec::new(),
                },
            )
        })
        .collect()
}

/// Principal the schedule repays with effect on `date`.
pub(crate) fn principal_repaid_on(schedule: &CashFlowSchedule, date: Date) -> Result<Money> {
    let currency = schedule
        .get_opening()
        .ok_or_else(|| finstack_quant_core::Error::Validation("tracked principal required".into()))?
        .balance
        .currency();
    schedule
        .get_flows()
        .iter()
        .filter(|flow| is_repayment_like(flow) && flow.get_balance_date() == Some(date))
        .try_fold(Money::zero(currency), |total, flow| {
            Ok(total.checked_add(repayment_face(flow))?)
        })
}

/// Scheduled principal at a period close whose cash and face fall on
/// opposite sides of it: cash owed for a reduction already effective
/// (`pending`), and face not yet reduced whose cash was already due
/// (`advance`, a reserve when that cash was paid).
fn principal_across_close(
    schedule: &CashFlowSchedule,
    snapshot: Date,
    currency: finstack_quant_core::currency::Currency,
) -> Result<(Money, Money)> {
    let mut pending = Money::from((0_i64, currency));
    let mut advance = Money::from((0_i64, currency));
    for flow in schedule
        .get_flows()
        .iter()
        .filter(|flow| is_repayment_like(flow))
    {
        let Some(balance_date) = flow.get_balance_date() else {
            continue;
        };
        if balance_date <= snapshot && flow.get_date() > snapshot {
            pending = pending.checked_add(flow.get_amount().abs())?;
        } else if balance_date > snapshot && flow.get_date() <= snapshot {
            advance = advance.checked_add(repayment_face(flow))?;
        }
    }
    Ok((pending, advance))
}

/// Principal the dated schedule carries into a period that starts on
/// `period_start`: the balance strictly before that date.
///
/// A flow dated on `period_start` belongs to the period, so it does not move
/// the opening. At the start of principal coverage, use the explicitly declared
/// opening balance. Periods before scheduled issuance open at zero. [`calculate_period_flows`] requires the
/// opening balance it is given to agree with this amount.
///
/// # Arguments
///
/// * `schedule` - Dated holder-perspective schedule of one borrowing, raw
///   or rebuilt, with its notional, issue date and principal events.
/// * `period_start` - Inclusive first day of the reporting period; a flow
///   dated on it belongs to the period and does not move the opening.
///
/// # Returns
///
/// The non-negative principal outstanding strictly before `period_start`,
/// in the schedule's currency.
///
/// # Errors
///
/// Propagates the schedule's outstanding-path error.
pub fn scheduled_opening_principal(
    schedule: &CashFlowSchedule,
    period_start: Date,
) -> Result<Money> {
    let opening = schedule.get_opening().ok_or_else(|| {
        finstack_quant_core::Error::Validation("tracked principal required".into())
    })?;
    if opening.opening_date == period_start {
        return Ok(opening.balance);
    }
    if schedule
        .get_meta()
        .issue_date
        .is_some_and(|issue| issue > period_start)
        && period_start < opening.opening_date
    {
        return Ok(Money::zero(opening.balance.currency()));
    }
    let prior = period_start.previous_day().ok_or_else(|| {
        crate::error::Error::capital_structure("Reporting period starts before balance coverage")
    })?;
    scheduled_closing_principal(schedule, prior)
}

// A fully repaid borrowing no longer contributes debt after its declared
// maturity. Never carry an unresolved balance beyond the modeled horizon.
fn scheduled_closing_principal(schedule: &CashFlowSchedule, date: Date) -> Result<Money> {
    let opening = schedule.get_opening().ok_or_else(|| {
        finstack_quant_core::Error::Validation("tracked principal required".into())
    })?;
    if date < opening.opening_date
        && schedule
            .get_meta()
            .issue_date
            .is_some_and(|issue| date < issue)
    {
        return Ok(Money::zero(opening.balance.currency()));
    }
    if date > opening.through_date
        && schedule
            .get_meta()
            .maturity
            .is_some_and(|maturity| maturity <= opening.through_date)
    {
        let terminal = schedule.outstanding_at_dates(&[opening.through_date])?[0];
        if terminal.amount_decimal().is_zero() {
            return Ok(terminal);
        }
    }
    Ok(schedule.outstanding_at_dates(&[date])?[0])
}

/// Calculate contractual flows for a single period.
///
/// This helper extracts flows for a specific period from an instrument's full schedule,
/// returning a CashflowBreakdown for that period. Used for dynamic period-by-period evaluation.
///
/// Periods are treated with half-open semantics `[start, end)`. End-of-period
/// balances and accruals are therefore snapped at `period.end - 1 day` so
/// cashflows occurring exactly on the next period boundary are not attributed
/// to the prior period. Hedge trade notionals do not establish borrowing
/// principal: hedge cashflows use full notional scale, while debt balance,
/// new funding and debt accrued interest remain zero. Derivative accrual
/// valuation is outside this debt-service extraction contract.
///
/// # Arguments
///
/// * `instrument` - Canonical instrument whose declared kind fixes the interest
///   sign convention, even when `residual_schedule` is supplied. Bonds, convertible
///   bonds, loans and revolvers emit positive debt coupons as issuer expenses;
///   negative debt coupons are income. Rate hedges emit positive cash as holder
///   receipts and negative cash as payments. Supplies the raw schedule when no
///   residual schedule is provided.
/// * `period` - The period to extract flows for
/// * `opening_balance` - Opening balance at the start of the period
/// * `market_ctx` - Market context for pricing
/// * `as_of` - Valuation date used to generate the instrument's full cashflow
///   schedule and identify historical versus projected amounts.
/// * `residual_schedule` - Supplied or rebuilt schedule and its cash
///   perspective; `None` reads the instrument's raw schedule. Company
///   borrowing cash is normalized to the holder form used by the instrument's
///   accrual engine; dated principal effects are unchanged. An opening
///   balance that disagrees with the schedule by more than half a minor unit
///   is an error.
///
/// # Returns
///
/// Returns a tuple of:
/// - [`CashflowBreakdown`] for the period
/// - closing balance after scheduled flows
/// - newly funded principal, using explicit principal deltas rather than net cash
///   proceeds, and implicit initial face for a schedule without a funding leg
///
/// # Errors
///
/// Returns an error if the instrument schedule cannot be built, if currencies
/// are inconsistent, if implicit issuance principal is negative, or if accrued
/// interest cannot be computed, or the declared instrument kind is outside
/// the supported financial-statement instrument union, or the raw schedule
/// is a placeholder whose contingent payouts are not modeled.
///
/// # References
///
/// - Cashflow discounting and schedule context: `docs/REFERENCES.md#hull-options-futures`
/// - Fixed-income balance/risk interpretation: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
pub fn calculate_period_flows(
    instrument: &dyn Instrument,
    period: &Period,
    opening_balance: Money,
    market_ctx: &MarketContext,
    as_of: Date,
    residual_schedule: Option<SuppliedSchedule<'_>>,
) -> Result<(CashflowBreakdown, Money, Money)> {
    period_flows_with_postings(
        instrument,
        period,
        opening_balance,
        market_ctx,
        as_of,
        residual_schedule,
        &[],
    )
}

// A waterfall supplies the exact principal postings it moved to prior closes
// so the interest calculation can use the borrowing's contractual dates.
pub(crate) fn period_flows_with_postings(
    instrument: &dyn Instrument,
    period: &Period,
    opening_balance: Money,
    market_ctx: &MarketContext,
    as_of: Date,
    residual_schedule: Option<SuppliedSchedule<'_>>,
    postings: &[finstack_quant_valuations::instruments::fixed_income::loan_terms::PrincipalPosting],
) -> Result<(CashflowBreakdown, Money, Money)> {
    let is_debt = is_debt_kind(instrument.key())?;
    let full_schedule = match residual_schedule {
        Some(supplied) if is_debt && supplied.perspective == SchedulePerspective::Company => {
            let schedule = supplied.schedule;
            let holder_flows = schedule
                .get_flows()
                .iter()
                .map(|flow| {
                    let mut params = CashFlowParams::from(flow);
                    params.amount = params.amount.checked_neg();
                    params.build()
                })
                .collect::<finstack_quant_core::Result<Vec<_>>>()?;
            CashFlowSchedule::from_flows(
                holder_flows,
                schedule.get_opening().copied(),
                schedule.get_meta().clone(),
            )?
        }
        Some(supplied) => supplied.schedule.clone(),
        None => instrument.raw_cashflow_schedule(market_ctx, as_of)?,
    };
    let currency = if is_debt {
        full_schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance
            .currency()
    } else {
        opening_balance.currency()
    };
    if opening_balance.currency() != currency {
        return Err(crate::error::Error::CurrencyMismatch(
            currency,
            opening_balance.currency(),
        ));
    }
    let mut breakdown = CashflowBreakdown::with_currency(currency);
    let snapshot_date = period_snapshot_date(period);
    // Boundary convention: flows dated exactly on `period.start` belong to
    // *this* period (half-open `[start, end)`), so the scheduled opening is
    // the balance strictly *before* `period.start`, matching the
    // `end - 1 day` closing snapshot of the prior period.
    let mut scheduled_opening = if is_debt {
        scheduled_opening_principal(&full_schedule, period.get_start())?
    } else {
        Money::zero(currency)
    };

    // Funding establishes principal even from a zero opening. For schedules
    // without an issuance cash leg, recognize their initial face
    // once when issuance falls in this period. An explicit funding schedule
    // owns its economic draw timing; never infer an earlier draw from its commitment.
    // Debt face follows explicit principal deltas; cash proceeds remain intact
    // on the raw flow, so withheld OID does not reduce the amount owed.
    let mut has_funding_leg = false;
    let mut net_new_funding = 0.0;
    for flow in full_schedule.get_flows().iter().filter(|_| is_debt) {
        if let Some(principal) = funding_principal(flow) {
            has_funding_leg = true;
            if principal.currency() != currency {
                return Err(crate::error::Error::CurrencyMismatch(
                    currency,
                    principal.currency(),
                ));
            }
            if flow.get_amount().currency() != currency {
                return Err(crate::error::Error::CurrencyMismatch(
                    currency,
                    flow.get_amount().currency(),
                ));
            }
            if flow.get_balance_date().is_some_and(|funding_date| {
                funding_date >= period.get_start() && funding_date < period.get_end()
            }) {
                net_new_funding += principal.amount();
            }
        }
    }
    if is_debt
        && opening_balance.amount() == 0.0
        && !has_funding_leg
        && full_schedule
            .get_meta()
            .issue_date
            .is_some_and(|issue| issue >= period.get_start() && issue < period.get_end())
    {
        let initial = full_schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance
            .amount();
        if initial < 0.0 {
            return Err(crate::error::Error::capital_structure(
                "Implicit issuance funding requires nonnegative initial principal",
            ));
        }
        net_new_funding = initial;
        // Issued on the first day, it carries nothing in: its face is new here.
        scheduled_opening = Money::zero(currency);
    }
    // The dated schedule and the debt ledger must agree on the principal
    // carried into the period. Debt service is read from the schedule as it
    // stands; a disagreement is an error, never a rescaling of the period's
    // amounts. Half a minor unit is the same dust bound the ledger uses.
    if is_debt {
        let gap = opening_balance.amount() - scheduled_opening.amount();
        if gap.abs() > half_minor_unit(currency) {
            return Err(crate::error::Error::capital_structure(format!(
                "instrument '{}', period {}: the debt ledger opens at {} {currency} but its \
                 dated schedule carries {} {currency} into the period. The schedule and the \
                 ledger must agree on opening principal at the same boundary",
                instrument.id(),
                period.get_id(),
                opening_balance.amount(),
                scheduled_opening.amount(),
            )));
        }
    }

    // Company cash, receipts positive and payments negative, converted once
    // from the schedule's perspective. Coupons are netted with their sign, so
    // negative rates or a zero leg cannot turn a receipt into an expense.
    let mut net_coupon_cash = 0.0_f64;
    let mut fee_rebates = Money::from((0_i64, currency));
    let mut repayment_refunds = Money::from((0_i64, currency));
    let mut funding_proceeds = 0.0_f64;
    let mut distress_cash = Money::from((0_i64, currency));
    let unclassified = |cf: &CashFlow, why: &str| {
        crate::error::Error::capital_structure(format!(
            "instrument '{}': {:?} cashflow on {} {why}",
            instrument.id(),
            cf.get_kind(),
            cf.get_date()
        ))
    };

    for cf in full_schedule.get_flows() {
        if cf.get_date() >= period.get_start() && cf.get_date() < period.get_end() {
            // Currency safety: every in-period flow must share the breakdown
            // currency. Cross-currency instruments (e.g. xccy swaps) mix
            // currencies in one schedule and require explicit FX, which this
            // classifier does not perform. Reject rather than let `Money`
            // arithmetic panic on a currency mismatch.
            if cf.get_amount().currency() != currency {
                return Err(crate::error::Error::CurrencyMismatch(
                    currency,
                    cf.get_amount().currency(),
                ));
            }
            let signed_cash = SchedulePerspective::Holder.company_money(cf.get_amount(), is_debt);
            let cash = signed_cash.amount();
            // The row's own amount, exactly: no round trip through a float.
            let magnitude = cf.get_amount().abs();

            // Every kind is named: a new kind cannot be classified silently.
            match cf.get_kind() {
                CFKind::Fixed | CFKind::Floating | CFKind::Stub | CFKind::InflationCoupon => {
                    net_coupon_cash += cash;
                }
                // A hedge's net contractual settlement is its signed coupon
                // cash for the period; a borrowing has none.
                CFKind::DerivativeSettlement if !is_debt => {
                    net_coupon_cash += cash;
                }
                CFKind::DerivativeSettlement => {
                    return Err(unclassified(
                        cf,
                        "is a derivative settlement on a borrowing, which has no \
                         capital-structure classification",
                    ));
                }
                // Principal the company pays is a repayment; principal cash it
                // receives on a repayment row is a refund, a receipt of its
                // own and not a negative repayment.
                CFKind::Amortization | CFKind::PrePayment | CFKind::RevolvingRepayment
                    if cash > 0.0 =>
                {
                    repayment_refunds = repayment_refunds.checked_add(magnitude)?;
                }
                CFKind::Amortization | CFKind::PrePayment | CFKind::RevolvingRepayment => {
                    breakdown.principal_payment =
                        breakdown.principal_payment.checked_add(magnitude)?;
                }
                // A notional row is a redemption when the company pays it.
                CFKind::Notional if is_repayment_like(cf) => {
                    breakdown.principal_payment =
                        breakdown.principal_payment.checked_add(magnitude)?;
                }
                CFKind::CommitmentFee
                | CFKind::FacilityFee
                | CFKind::LcFee
                | CFKind::FrontingFee
                | CFKind::Fee
                | CFKind::UsageFee => {
                    // A fee the company pays is a claim; a fee it receives
                    // back is a rebate and stays a receipt.
                    if cash > 0.0 {
                        fee_rebates = fee_rebates.checked_add(magnitude)?;
                    } else {
                        breakdown.fees = breakdown.fees.checked_add(magnitude)?;
                    }
                }
                CFKind::Pik => {
                    let capitalized = pik_capitalized(cf)?;
                    breakdown.interest_expense_pik =
                        breakdown.interest_expense_pik.checked_add(capitalized)?;
                }
                // Rows with no debt-service amount of their own:
                // - funding (a notional row the company receives, or a draw)
                //   establishes principal through its explicit delta, read above;
                // - a write-down is a dated explicit principal change that
                //   moves the balance through the outstanding path;
                // - distress cash is reported apart from debt service, as
                //   the signed `distress_cash` amount and, with its payment
                //   date, by `period_distress_cash`.
                CFKind::Notional | CFKind::RevolvingDraw => {
                    // Funding cash is reported with its sign, apart from the
                    // principal it establishes.
                    if is_debt {
                        funding_proceeds += cash;
                    }
                }
                CFKind::DefaultedNotional => {}
                CFKind::Recovery | CFKind::AccruedOnDefault | CFKind::ProtectionPayment => {
                    distress_cash = distress_cash.checked_add(signed_cash)?;
                }
                CFKind::InitialMarginPost
                | CFKind::InitialMarginReturn
                | CFKind::VariationMarginReceive
                | CFKind::VariationMarginPay
                | CFKind::MarginInterest
                | CFKind::CollateralSubstitutionIn
                | CFKind::CollateralSubstitutionOut => {
                    return Err(unclassified(cf, "has no capital-structure classification"));
                }
                _ => {
                    return Err(unclassified(
                        cf,
                        "is an unknown kind with no capital-structure classification",
                    ));
                }
            }
        }
    }

    // Net company coupon cash C: expense max(-C, 0), income max(C, 0).
    let (expense, income) = ((-net_coupon_cash).max(0.0), net_coupon_cash.max(0.0));
    breakdown.interest_expense_cash = Money::new(expense, currency)?;
    breakdown.interest_income_cash = Some(Money::new(income, currency)?);
    breakdown.fee_rebates = Some(fee_rebates);
    breakdown.repayment_refunds = Some(repayment_refunds);
    breakdown.distress_cash = Some(distress_cash);
    if is_debt {
        breakdown.funding_proceeds = Some(Money::new(funding_proceeds, currency)?);
        breakdown.funding_principal = Some(Money::new(net_new_funding, currency)?);
    }

    // The close follows the dated schedule on one clock: every funding,
    // repayment and capitalization moves the balance on its
    // balance-effective date, whether the debt was carried in, newly issued
    // or redrawn, and whenever its cash settles.
    let closing_balance = if is_debt {
        scheduled_closing_principal(&full_schedule, snapshot_date)?
    } else {
        Money::from((0_i64, currency))
    };
    breakdown.debt_balance = closing_balance;

    // The product owns its earned-cash calculation, including observed overnight
    // rates and the balances remaining after contractual postings.
    breakdown.accrued_interest = if is_debt {
        let earnings;
        let schedule = if postings.is_empty() {
            &full_schedule
        } else {
            use super::residual_schedule::{PostingClock, move_postings};
            earnings = move_postings(
                instrument,
                &full_schedule,
                postings,
                PostingClock::Effective,
            )?;
            &earnings
        };
        let earned = close_accrued_interest(instrument, schedule, period)?;
        if earned.currency() != currency {
            return Err(crate::error::Error::CurrencyMismatch(
                currency,
                earned.currency(),
            ));
        }
        earned
    } else {
        Money::zero(currency)
    };

    // Audit detail: every contractual principal flow is scheduled principal.
    breakdown.opening_balance = Some(opening_balance);
    breakdown.mark_principal_as_scheduled();
    // Scheduled cash service of a borrowing is recognized once, on its
    // contractual due date, whether or not a waterfall then pays it.
    if is_debt {
        breakdown.scheduled_cash_interest_due = Some(breakdown.interest_expense_cash);
        breakdown.scheduled_principal_due = Some(breakdown.principal_payment);
    }
    // Principal whose cash and face fall on opposite sides of the close. On
    // the contractual path every scheduled payment is made when due, so
    // nothing is in arrears and cash paid ahead of its reduction is reserved.
    let (pending, advance) = if is_debt {
        principal_across_close(&full_schedule, snapshot_date, currency)?
    } else {
        let zero = Money::from((0_i64, currency));
        (zero, zero)
    };
    breakdown.principal_pending = Some(pending);
    breakdown.principal_advance_reserve = Some(advance);

    if let Some(revolver) = instrument.as_any().downcast_ref::<
        finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit,
    >() {
        let zero = Money::from((0_i64, currency));
        if snapshot_date >= revolver.issue_date && snapshot_date < revolver.maturity {
            let commitment = revolver.commitment_at(snapshot_date);
            let lc = revolver.lc_outstanding_at(snapshot_date)?;
            let utilized = closing_balance.checked_add(lc)?;
            let undrawn = if commitment.amount_decimal() > utilized.amount_decimal() {
                commitment.checked_sub(utilized)?
            } else {
                zero
            };
            breakdown.commitment = Some(commitment);
            breakdown.lc_outstanding = Some(lc);
            breakdown.undrawn_capacity = Some(undrawn);
        } else {
            breakdown.commitment = Some(zero);
            breakdown.lc_outstanding = Some(zero);
            breakdown.undrawn_capacity = Some(zero);
        }
        breakdown.revolver_draw = Some(zero);
    }

    // `net_new_funding` (draws plus explicit or implicit issuance principal in
    // this period) is returned so the waterfall can recover the payable balance
    // (`opening + funding`) and the draw-aware closing balance; without it the
    // waterfall would recompute closing as `opening - principal` and silently
    // wipe in-period draws.
    Ok((
        breakdown,
        closing_balance,
        Money::new(net_new_funding, currency)?,
    ))
}
