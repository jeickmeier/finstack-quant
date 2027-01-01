//! Agency MBS passthrough pricing.
//!
//! Provides discounting-based pricing and schedule projection for agency MBS
//! passthroughs under Rec 13:
//! - Full-month investor interest uses `1/12` on the 30/360 parent unconditionally.
//! - Scheduled principal uses exact level-pay amortization `B r / expm1(n log1p(r))`.
//! - Opening accrual month is explicitly bound (never inferred from payment dates
//!   for seasoned pools); determined prior-month P&I lives in `pending_distributions`.
//! - The complete remaining WAM horizon is validated against `maturity` (or an
//!   authorized `terminal_principal_rule`) upfront without `WAM+12` caps or
//!   legal-maturity truncation.

use super::types::PendingDistributionStatus;
use super::{AgencyMbsPassthrough, PendingDistribution};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::elementary;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

/// Standard agency MBS full-month investor interest fraction on the 30/360 parent (Rec 13 §3).
pub(crate) const AGENCY_MONTHLY_ACCRUAL_FRACTION: f64 = 1.0 / 12.0;

/// Generated MBS cashflow for a single projected period.
#[derive(Debug, Clone)]
pub struct MbsCashflow {
    /// Accrual period start date (first calendar day of the accrual month).
    pub period_start: Date,
    /// Accrual period end date (last calendar day of the accrual month).
    pub period_end: Date,
    /// Actual adjusted payment date under the pool's explicit payment rule.
    pub payment_date: Date,
    /// Scheduled principal payment.
    pub scheduled_principal: f64,
    /// Prepayment (unscheduled voluntary principal).
    pub prepayment: f64,
    /// Investor interest payment (`beginning_balance * coupon / 12`).
    pub interest: f64,
    /// Total cashflow (`scheduled_principal + prepayment + interest`).
    pub total: f64,
    /// Beginning balance for this period.
    pub beginning_balance: f64,
    /// Ending balance after this period.
    pub ending_balance: f64,
    /// SMM used for this period.
    pub smm: f64,
    /// Investor accrual fraction (`1/12` under the 30/360 full-month convention).
    pub accrual_fraction: f64,
}

/// One MBS projection with its canonical schedule and row diagnostics.
pub(crate) struct MbsProjection {
    /// Canonical projected schedule consumed by pricing and export paths.
    pub(crate) schedule: CashFlowSchedule,
    /// Pool-state diagnostics aligned by payment date with schedule rows.
    pub(crate) diagnostics: Vec<MbsCashflow>,
}

/// Validate that the full continuing horizon fits within legal final maturity
/// (or an authorized [`TerminalPrincipalRule`](super::TerminalPrincipalRule))
/// and return the count of modeled installments.
pub(crate) fn validate_projection_horizon(
    mbs: &AgencyMbsPassthrough,
    first_accrual_start: Date,
    calendar: &dyn finstack_quant_core::dates::HolidayCalendar,
) -> Result<u32> {
    if mbs.current_face.amount() <= 0.0 {
        return Ok(0);
    }
    if mbs.wam_months == 0 {
        return Err(Error::Validation(
            "MBS wam_months must be positive when current_face is positive".into(),
        ));
    }
    let steps_minus_one = i32::try_from(mbs.wam_months - 1).map_err(|_| {
        Error::Validation(format!(
            "MBS '{}' wam_months ({}) exceeds supported calendar horizon",
            mbs.id, mbs.wam_months
        ))
    })?;
    let first_payment = mbs.payment_date_on(first_accrual_start, calendar)?;
    let _ = first_payment;

    if let Some(terminal_rule) = mbs.terminal_principal_rule {
        terminal_rule.validate(mbs.maturity)?;
        let term_month_start = terminal_rule
            .final_accrual_month_end
            .replace_day(1)
            .map_err(|e| Error::Validation(e.to_string()))?;
        if term_month_start < first_accrual_start {
            return Err(Error::Validation(format!(
                "MBS '{}' terminal_principal_rule month ({term_month_start}) precedes opening accrual month ({first_accrual_start})",
                mbs.id
            )));
        }
        let months_to_terminal = (term_month_start.year() - first_accrual_start.year()) * 12
            + i32::from(u8::from(term_month_start.month()))
            - i32::from(u8::from(first_accrual_start.month()))
            + 1;
        let terminal_count = u32::try_from(months_to_terminal)
            .map_err(|_| Error::Validation("invalid terminal principal horizon".into()))?;
        let final_accrual_start = first_accrual_start.add_months(steps_minus_one)?;
        let _ = mbs.payment_date_on(final_accrual_start, calendar)?;
        return Ok(mbs.wam_months.min(terminal_count));
    }

    let final_accrual_start = first_accrual_start.add_months(steps_minus_one)?;
    let final_accrual_end = final_accrual_start.end_of_month();
    let _ = mbs.payment_date_on(final_accrual_start, calendar)?;

    if final_accrual_end > mbs.maturity {
        return Err(Error::Validation(format!(
            "MBS '{}' modeled final accrual month end ({final_accrual_end}) for {} remaining \
             installments from {first_accrual_start} exceeds legal maturity ({}); supply an \
             aligned wam_months/opening state or an explicit terminal_principal_rule",
            mbs.id, mbs.wam_months, mbs.maturity
        )));
    }
    Ok(mbs.wam_months)
}

/// Generate projected continuing cashflows for an agency MBS, optionally
/// using per-month SMM overrides (for rate-shocked effective risk pricing).
pub(crate) fn generate_cashflows_with_smms(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
    smm_overrides: Option<&[f64]>,
) -> Result<Vec<MbsCashflow>> {
    mbs.validate()?;
    let calendar = calendar_by_id_strict(&mbs.payment_rule.calendar_id)?;

    // Check pending distributions for unresolved overdue claims before projecting.
    for pending in &mbs.pending_distributions {
        if pending.status == PendingDistributionStatus::PendingHolderReceivable
            && pending.cash_date < as_of
        {
            return Err(Error::Validation(format!(
                "MBS '{}' has an unresolved overdue pending distribution (cash_date {} < as_of {})",
                mbs.id, pending.cash_date, as_of
            )));
        }
    }

    let mut balance = mbs.current_face.amount();
    if balance <= 0.0 {
        return Ok(Vec::new());
    }

    let mut period_start = first_unpaid_accrual_start(mbs, as_of)?;
    let first_pay = mbs.payment_date_on(period_start, calendar)?;
    if first_pay < as_of {
        return Err(Error::Validation(format!(
            "MBS '{}' opening accrual month ({period_start}) is stale: its payment date \
             ({first_pay}) precedes valuation date ({as_of}); update factor_vintage or \
             last_paid_accrual_end",
            mbs.id
        )));
    }

    let full_horizon = validate_projection_horizon(mbs, period_start, calendar)?;
    let target_periods = match max_periods {
        Some(limit) => limit.min(full_horizon),
        None => full_horizon,
    };

    let mut cashflows = Vec::with_capacity(target_periods as usize);
    let terminal_rule = mbs.terminal_principal_rule;

    for idx in 0..target_periods {
        if balance <= 0.0 {
            break;
        }
        let period_end = period_start.end_of_month();
        let is_authorized_terminal =
            terminal_rule.is_some_and(|rule| period_end == rule.final_accrual_month_end);
        let payment_date = if is_authorized_terminal {
            match terminal_rule {
                Some(rule) => rule.payment_date,
                None => mbs.payment_date_on(period_start, calendar)?,
            }
        } else {
            mbs.payment_date_on(period_start, calendar)?
        };

        let accrual_period_end = next_month_start(period_start);
        let smm = if let Some(overrides) = smm_overrides {
            let override_smm = *overrides.get(idx as usize).ok_or_else(|| {
                Error::Validation(format!(
                    "MBS '{}' SMM override slice length {} is shorter than projection step {}",
                    mbs.id,
                    overrides.len(),
                    idx + 1
                ))
            })?;
            if !override_smm.is_finite() || !(0.0..=1.0).contains(&override_smm) {
                return Err(Error::Validation(format!(
                    "MBS '{}' override SMM must be finite in [0, 1], got {override_smm}",
                    mbs.id
                )));
            }
            override_smm
        } else {
            mbs.smm(accrual_period_end)?
        };

        // Remaining modeled installments shrink strictly by one per month.
        // Only an explicitly authorized terminal principal rule discharges the
        // residual early; legal maturity never silently forces remaining_months = 1.
        let remaining_months = if is_authorized_terminal {
            1
        } else {
            mbs.wam_months - idx
        };

        let step = pool_month_step(
            balance,
            remaining_months,
            mbs.wac,
            smm,
            mbs.coupon,
            AGENCY_MONTHLY_ACCRUAL_FRACTION,
        );
        let total_principal = step.scheduled_principal + step.prepayment;

        cashflows.push(MbsCashflow {
            period_start,
            period_end,
            payment_date,
            scheduled_principal: step.scheduled_principal,
            prepayment: step.prepayment,
            interest: step.interest,
            total: total_principal + step.interest,
            beginning_balance: balance,
            ending_balance: step.ending_balance,
            smm,
            accrual_fraction: AGENCY_MONTHLY_ACCRUAL_FRACTION,
        });

        balance = step.ending_balance;
        period_start = accrual_period_end;
    }

    Ok(cashflows)
}

/// Generate projected continuing cashflows for an agency MBS.
///
/// Exposed publicly for binding-layer consumers (e.g. the `instrument_cashflows`
/// export, which joins pool-state metadata — SMM, beginning/ending balance —
/// onto the canonical `CashFlowSchedule` rows). Internal details of
/// [`MbsCashflow`] may evolve between minor releases; callers should treat the
/// struct as a read-only diagnostic view.
///
/// # Arguments
///
/// * `mbs` - Agency passthrough definition and current pool state used to
///   project scheduled amortization, prepayments, and payment dates.
/// * `as_of` - Valuation date used to verify opening state currency and check
///   for overdue pending distributions.
/// * `max_periods` - Optional maximum number of monthly projection periods for
///   diagnostic truncation. `None` projects the complete authorized horizon.
pub fn generate_cashflows(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<Vec<MbsCashflow>> {
    generate_cashflows_with_smms(mbs, as_of, max_periods, None)
}

/// One month of a level-pay mortgage pool.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct PoolMonth {
    /// Level-pay scheduled principal.
    pub scheduled_principal: f64,
    /// Voluntary prepayment: SMM × the post-amortization balance.
    pub prepayment: f64,
    /// Investor interest: `balance * coupon * accrual_fraction`.
    pub interest: f64,
    /// Balance after scheduled principal and prepayment.
    pub ending_balance: f64,
}

/// Advance a level-pay mortgage pool by one month.
///
/// Shared by the deterministic projection, the MC-OAS paths and the CMO PAC
/// band so the three amortize identically. Scheduled principal is the
/// level-pay annuity on the monthly mortgage rate `wac / 12` (`B r / expm1(n log1p(r))`);
/// SMM applies to the balance left after scheduled principal.
///
/// # Arguments
///
/// * `balance` - Pool balance at the start of the month.
/// * `remaining_months` - Level payments left including this one; `0` or `1`
///   retires the whole balance.
/// * `wac` - Gross weighted-average mortgage coupon, annual decimal.
/// * `smm` - Single monthly mortality for the month, decimal in `[0, 1]`.
/// * `coupon` - Net investor coupon, annual decimal.
/// * `accrual_fraction` - Year fraction of the accrual month (`1/12` for
///   agency MBS).
#[doc(hidden)]
pub fn pool_month_step(
    balance: f64,
    remaining_months: u32,
    wac: f64,
    smm: f64,
    coupon: f64,
    accrual_fraction: f64,
) -> PoolMonth {
    let monthly_rate = wac / 12.0;
    let scheduled_principal = if remaining_months <= 1 {
        balance
    } else if monthly_rate > 0.0 {
        let growth =
            elementary::expm1(f64::from(remaining_months) * elementary::log1p(monthly_rate));
        balance * (monthly_rate / growth)
    } else {
        balance / f64::from(remaining_months)
    };
    let after_scheduled = (balance - scheduled_principal).max(0.0);
    let (prepayment, ending_balance) = if smm <= 0.0 {
        (0.0, after_scheduled)
    } else if smm >= 1.0 {
        (after_scheduled, 0.0)
    } else {
        let prepay = after_scheduled * smm;
        (prepay, (after_scheduled - prepay).max(0.0))
    };
    PoolMonth {
        scheduled_principal,
        prepayment,
        interest: balance * coupon * accrual_fraction,
        ending_balance,
    }
}

/// Build the canonical projected collateral schedule for an agency MBS,
/// including any eligible determined pending distributions.
pub(crate) fn build_projected_schedule(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<CashFlowSchedule> {
    Ok(project_cashflows(mbs, as_of, max_periods)?.schedule)
}

/// Project an MBS once and retain both schedule rows and pool diagnostics.
pub(crate) fn project_cashflows(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<MbsProjection> {
    let diagnostics = generate_cashflows(mbs, as_of, max_periods)?;
    let schedule = schedule_from_projection(mbs, as_of, &diagnostics)?;
    Ok(MbsProjection {
        schedule,
        diagnostics,
    })
}

/// Filter active holder-owned pending distributions at `as_of`, rejecting any
/// unresolved overdue claim (`cash_date < as_of`).
pub(crate) fn active_pending_distributions(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
) -> Result<Vec<&PendingDistribution>> {
    let mut active = Vec::new();
    for pending in &mbs.pending_distributions {
        if pending.status != PendingDistributionStatus::PendingHolderReceivable {
            continue;
        }
        if pending.cash_date < as_of {
            return Err(Error::Validation(format!(
                "MBS '{}' has an unresolved overdue pending distribution (cash_date {} < as_of {})",
                mbs.id, pending.cash_date, as_of
            )));
        }
        active.push(pending);
    }
    Ok(active)
}

fn schedule_from_projection(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    projected: &[MbsCashflow],
) -> finstack_quant_core::Result<CashFlowSchedule> {
    let pending = active_pending_distributions(mbs, as_of)?;
    let mut flows = Vec::with_capacity(projected.len() * 3 + pending.len() * 2);
    let mut opening_face = mbs.current_face;
    let ccy = opening_face.currency();
    let mut through_date = as_of;

    // Emit determined holder-owned pending P&I first, keeping principal
    // movement separate from the continuing track when already reflected in
    // opening `current_face` (Rec 13 §6, §8).
    for dist in pending {
        through_date = through_date.max(dist.cash_date);
        if !dist.interest.amount_decimal().is_zero() {
            flows.push(
                CashFlowParams::new(
                    dist.cash_date,
                    None,
                    dist.interest,
                    CFKind::Fixed,
                    0.0,
                    Some(mbs.coupon),
                )
                .build()?,
            );
        }
        if !dist.principal.amount_decimal().is_zero() {
            let mut params = CashFlowParams::new(
                dist.cash_date,
                None,
                dist.principal,
                CFKind::Amortization,
                0.0,
                None,
            );
            if !dist.reflected_in_current_face {
                params = params.with_principal(dist.principal.checked_neg(), dist.cash_date);
            }
            flows.push(params.build()?);
        }
    }

    for cf in projected {
        through_date = through_date.max(cf.payment_date);
        let interest = Money::from_model_value(cf.interest, ccy)?;
        if !interest.amount_decimal().is_zero() {
            flows.push(
                CashFlowParams::new(
                    cf.payment_date,
                    None,
                    interest,
                    CFKind::Fixed,
                    0.0,
                    Some(mbs.coupon),
                )
                .build()?,
            );
        }
        // Admit the projected stocks once. Their exact successive differences
        // telescope to the contractual face even at full prepayment or maturity.
        let closing_face = Money::from_model_value(cf.ending_balance, ccy)?;
        let after_scheduled = if cf.scheduled_principal == 0.0 {
            opening_face
        } else if cf.prepayment == 0.0 {
            closing_face
        } else {
            Money::from_model_value(cf.beginning_balance - cf.scheduled_principal, ccy)?
        };
        let scheduled = opening_face.checked_sum_exact([after_scheduled.checked_neg()])?;
        let prepaid = after_scheduled.checked_sum_exact([closing_face.checked_neg()])?;
        for (cash, kind) in [
            (scheduled, CFKind::Amortization),
            (prepaid, CFKind::PrePayment),
        ] {
            if !cash.amount_decimal().is_zero() {
                flows.push(
                    CashFlowParams::new(cf.payment_date, None, cash, kind, 0.0, None)
                        .with_principal(cash.checked_neg(), cf.payment_date)
                        .build()?,
                );
            }
        }
        opening_face = closing_face;
    }

    flows.sort_by_key(finstack_quant_core::cashflow::CashFlow::get_date);

    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: as_of,
            balance: mbs.current_face,
            through_date,
        }),
        CashFlowMeta {
            coupon_calculations: Vec::new(),
            retained_fixings: None,
            overnight_coupons: Vec::new(),
            projected_fixings: Vec::new(),
            representation: finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            calendar_ids: vec![mbs.payment_rule.calendar_id.clone()],
            commitment: None,
            issue_date: Some(mbs.issue_date),
            maturity: Some(mbs.maturity),
        },
    )
}

/// First day of the calendar month after `date`'s.
pub(crate) fn next_month_start(date: Date) -> Date {
    date.end_of_month() + time::Duration::days(1)
}

/// Interest purchased at settlement under the SIFMA 30/360 month-start rule
/// (Rec 13 §7): `current_face * coupon * (settlement_day - 1) / 360`,
/// giving `0` on day 1 and `30/360` on day 31.
pub(crate) fn settlement_accrued_interest(
    mbs: &AgencyMbsPassthrough,
    settlement: Date,
) -> Result<f64> {
    if settlement < mbs.issue_date || settlement >= mbs.maturity {
        return Ok(0.0);
    }
    let accrued_days = f64::from(settlement.day() - 1);
    Ok(mbs.current_face.amount() * mbs.coupon * (accrued_days / 360.0))
}

/// The pool as bought by a new purchaser settling on `settlement`.
///
/// A clean quote plus settlement-month accrued interest buys the
/// settlement-month accrual period onward. Any prior-month pending P&I
/// distribution (record date before settlement month) belongs to the seller
/// and is marked [`PendingDistributionStatus::SellerRetained`]. The
/// continuing projection opens at the settlement month.
///
/// # Arguments
///
/// * `mbs` - Pool whose `current_face` is the balance at the start of the
///   settlement month.
/// * `settlement` - Trade settlement date; its calendar month is the first
///   accrual period the buyer receives.
///
/// # Errors
///
/// Returns `Error::Validation` when `last_paid_accrual_end` already falls in
/// or after the settlement month.
#[doc(hidden)]
pub fn quote_basis_pool(
    mbs: &AgencyMbsPassthrough,
    settlement: Date,
) -> Result<AgencyMbsPassthrough> {
    let accrual_start = settlement
        .replace_day(1)
        .map_err(|err| Error::Validation(err.to_string()))?;
    if mbs
        .last_paid_accrual_end
        .is_some_and(|date| date >= accrual_start)
    {
        return Err(Error::Validation(format!(
            "MBS last_paid_accrual_end must precede the settlement month starting {accrual_start}"
        )));
    }
    let issue_month = mbs
        .issue_date
        .replace_day(1)
        .map_err(|err| Error::Validation(err.to_string()))?;
    let mut pool = mbs.clone();
    if accrual_start > issue_month {
        pool.last_paid_accrual_end = Some(accrual_start - time::Duration::days(1));
    } else {
        pool.last_paid_accrual_end = None;
    }
    if let Some(vintage) = &mut pool.factor_vintage {
        vintage.effective_year = accrual_start.year();
        vintage.effective_month = u8::from(accrual_start.month());
    }
    for pending in &mut pool.pending_distributions {
        if pending.record_date < accrual_start
            && pending.status == PendingDistributionStatus::PendingHolderReceivable
        {
            pending.status = PendingDistributionStatus::SellerRetained;
        }
    }
    Ok(pool)
}

/// First-of-month start of the opening continuing accrual period (Rec 13 §6).
///
/// Never infers `last_paid_accrual_end` by comparing delayed payment dates
/// with `as_of`:
/// 1. Explicit `last_paid_accrual_end` opens the immediately following month.
/// 2. Explicit `factor_vintage` opens `(effective_year, effective_month)`.
/// 3. For a newly issued or forward-start pool valued on or before the issue
///    month, opens `issue_date`'s month unambiguously.
/// 4. For a seasoned pool valued after its issue month with neither
///    `last_paid_accrual_end` nor `factor_vintage`, returns a validation error.
pub(crate) fn first_unpaid_accrual_start(mbs: &AgencyMbsPassthrough, as_of: Date) -> Result<Date> {
    let issue_month = mbs
        .issue_date
        .replace_day(1)
        .map_err(|e| Error::Validation(e.to_string()))?;

    if let Some(last_paid) = mbs.last_paid_accrual_end {
        let paid_month = last_paid
            .replace_day(1)
            .map_err(|e| Error::Validation(e.to_string()))?;
        return Ok(next_month_start(paid_month).max(issue_month));
    }

    if let Some(vintage) = &mbs.factor_vintage {
        let vintage_month = vintage.effective_month_start()?;
        if vintage_month < issue_month {
            return Err(Error::Validation(format!(
                "MBS '{}' factor_vintage effective month ({vintage_month}) precedes issue month ({issue_month})",
                mbs.id
            )));
        }
        return Ok(vintage_month);
    }

    let as_of_ym = (as_of.year(), u8::from(as_of.month()));
    let issue_ym = (mbs.issue_date.year(), u8::from(mbs.issue_date.month()));
    if as_of_ym <= issue_ym {
        return Ok(issue_month);
    }

    Err(Error::Validation(format!(
        "MBS '{}' valued at {as_of} after issue month {issue_month} requires explicit \
         last_paid_accrual_end or factor_vintage (date-based inference is retired per Rec 13 §6)",
        mbs.id
    )))
}

/// Discount continuing schedule rows and active pending holder distributions.
fn discount_projection(
    mbs: &AgencyMbsPassthrough,
    projected: &[MbsCashflow],
    curve: &DiscountCurve,
    as_of: Date,
) -> Result<f64> {
    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();

    for pending in active_pending_distributions(mbs, as_of)? {
        let total = pending.interest.amount() + pending.principal.amount();
        if total == 0.0 {
            continue;
        }
        let df = if pending.cash_date == as_of {
            1.0
        } else {
            curve.df_between_dates(as_of, pending.cash_date)?
        };
        pv.add(total * df)?;
    }

    for cf in projected {
        if cf.payment_date <= as_of {
            continue;
        }
        let df = curve.df_between_dates(as_of, cf.payment_date)?;
        pv.add(cf.total * df)?;
    }
    pv.get_total()
}

/// Price an agency MBS using discounting.
pub(crate) fn price_mbs(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let pv = price_mbs_raw(mbs, market, as_of)?;
    Money::from_model_value(pv, mbs.current_face.currency())
}

pub(crate) fn price_mbs_raw(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    price_mbs_raw_with_smms(mbs, market, as_of, None)
}

/// Price an agency MBS with optional per-month SMM overrides (used by Rec 14
/// effective rate-risk repricing).
pub(crate) fn price_mbs_raw_with_smms(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
    smm_overrides: Option<&[f64]>,
) -> Result<f64> {
    let projected = generate_cashflows_with_smms(mbs, as_of, None, smm_overrides)?;
    let pending = active_pending_distributions(mbs, as_of)?;

    let has_future_projected = projected.iter().any(|cf| cf.payment_date > as_of);
    let has_future_pending = pending.iter().any(|p| p.cash_date > as_of);
    let same_day_pending: f64 = pending
        .iter()
        .filter(|p| p.cash_date == as_of)
        .map(|p| p.interest.amount() + p.principal.amount())
        .sum();

    if !has_future_projected && !has_future_pending {
        return Ok(same_day_pending);
    }

    let discount_curve = market.get_discount(&mbs.discount_curve_id)?;
    discount_projection(mbs, &projected, &discount_curve, as_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mbs_passthrough::{
        AgencyProgram, FactorVintage, MbsPaymentRule, PoolType, TerminalPrincipalRule,
    };
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;
    use time::macros::date;

    fn create_test_mbs() -> AgencyMbsPassthrough {
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS"))
            .pool_id("TEST-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(date!(2024 - 01 - 01))
            .issue_loan_age_months(0)
            .maturity(date!(2054 - 01 - 01))
            .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs")
    }

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn monthly_principal_matches_independent_annuity_balances() {
        for (months, wac, expected) in [
            (1, 0.04, 100_000_000.0),
            (2, 0.12, 49_751_243.781_094_53),
            (12, 0.04, 8_181_657.086_222_459),
            (360, 0.045, 131_685.309_825_880_7),
            (360, 0.0, 277_777.777_777_777_75),
            (360, 1.2e-10, 277_777.777_279_166_7),
            (360, 1.2e-14, 277_777.777_777_727_9),
            (600, 0.25, 8.827_851_340_982_525),
        ] {
            let month = pool_month_step(100_000_000.0, months, wac, 0.0, 0.0, 0.0);
            assert!(
                (month.scheduled_principal - expected).abs() < 1e-8,
                "{months} months at {wac}: {}",
                month.scheduled_principal
            );
        }
    }

    /// Rec 13 independent arithmetic check:
    /// 120,000 continuing face, 2 installments, gross WAC 6%, coupon 5.5%,
    /// first-month SMM 0.25 -> scheduled = 24,000,000/401, prepay = 6,030,000/401,
    /// closing = 18,090,000/401, interest = 550 (even in February!).
    #[test]
    fn rec13_two_installment_arithmetic_and_february_twelfth_accrual() {
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("REC13-2M"))
            .pool_id("REC13".into())
            .agency(AgencyProgram::Fnma)
            .original_face(Money::from((120_000_i64, Currency::USD)))
            .current_face(Money::from((120_000_i64, Currency::USD)))
            .wac(0.06)
            .coupon(0.055)
            .wam_months(2)
            .issue_date(date!(2025 - 02 - 01))
            .issue_loan_age_months(0)
            .maturity(date!(2025 - 04 - 01))
            .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule"))
            .prepayment_spec(
                PrepaymentModelSpec::constant_cpr(1.0 - 0.75_f64.powi(12)).expect("cpr"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("mbs");
        let flows = generate_cashflows(&mbs, date!(2025 - 02 - 01), None).expect("flows");
        assert_eq!(flows.len(), 2);
        assert!((flows[0].scheduled_principal - 24_000_000.0 / 401.0).abs() < 1e-9);
        assert!((flows[0].prepayment - 6_030_000.0 / 401.0).abs() < 1e-9);
        assert!((flows[0].ending_balance - 18_090_000.0 / 401.0).abs() < 1e-9);
        assert!((flows[0].interest - 550.0).abs() < 1e-12);
        assert_eq!(flows[0].accrual_fraction, 1.0 / 12.0);
        // Second installment retires exact residual.
        assert!((flows[1].scheduled_principal - 18_090_000.0 / 401.0).abs() < 1e-9);
        assert_eq!(flows[1].ending_balance, 0.0);
    }

    #[test]
    fn earlier_legal_maturity_fails_without_explicit_terminal_rule() {
        let mut mbs = create_test_mbs();
        // 360 installments from Jan 2024 end Dec 2053, exceeding maturity 2040-01-01.
        mbs.maturity = date!(2040 - 01 - 01);
        // Even at 100% CPR (which would retire in month 1), Rec 13 §1 requires failure!
        mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(1.0).expect("cpr");
        let err = generate_cashflows(&mbs, date!(2024 - 01 - 15), None)
            .expect_err("earlier maturity without terminal_principal_rule must fail");
        assert!(err.to_string().contains("exceeds legal maturity"), "{err}");

        // Supplying an explicit TerminalPrincipalRule authorizes discharge on that phase.
        mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("cpr");
        mbs.terminal_principal_rule = Some(TerminalPrincipalRule {
            final_accrual_month_end: date!(2024 - 12 - 31),
            payment_date: date!(2025 - 01 - 27),
        });
        let flows = generate_cashflows(&mbs, date!(2024 - 01 - 15), None).expect("authorized");
        assert_eq!(flows.len(), 12);
        assert_eq!(flows[11].payment_date, date!(2025 - 01 - 27));
        assert_eq!(flows[11].ending_balance, 0.0);
    }

    #[test]
    fn seasoned_pool_rejects_omitted_opening_state_and_tracks_pending_separately() {
        let mut mbs = create_test_mbs();
        mbs.issue_date = date!(2024 - 01 - 01);
        mbs.maturity = date!(2055 - 01 - 01);
        // Valued in July 2025 with neither last_paid_accrual_end nor factor_vintage: fails.
        let err = generate_cashflows(&mbs, date!(2025 - 07 - 15), None)
            .expect_err("date-based inference must fail for seasoned pools");
        assert!(
            err.to_string().contains("date-based inference is retired"),
            "{err}"
        );

        // Rec 13 §6: original face 1M, adjacent factors 0.90 and 0.88, coupon 6%,
        // July factor vintage + separate June pending distribution (20,000 P + 4,500 I).
        mbs.current_face = Money::from((880_000_i64, Currency::USD));
        mbs.coupon = 0.06;
        mbs.wac = 0.065;
        mbs.wam_months = 342;
        mbs.factor_vintage = Some(FactorVintage {
            effective_year: 2025,
            effective_month: 7,
            published_factor: Some(0.88),
            publication_date: Some(date!(2025 - 07 - 07)),
            source: Some("fnma".into()),
            version: Some("v1".into()),
        });
        let pending = PendingDistribution::from_adjacent_factors(
            &mbs,
            0.90,
            0.88,
            date!(2025 - 06 - 01),
            PendingDistributionStatus::PendingHolderReceivable,
        )
        .expect("pending");
        mbs.pending_distributions.push(pending);

        let as_of = date!(2025 - 07 - 15);
        // Flat curve with DF(Jul 15, Jul 25) = 0.999 -> r = -ln(0.999)/(10/365).
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0 / 365.0, 0.999), (40.0, 0.25)])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(disc).expect("market");

        let holder_pv = price_mbs_raw(&mbs, &market, as_of).expect("holder pv");
        let buyer_pool = quote_basis_pool(&mbs, as_of).expect("buyer pool");
        let buyer_pv = price_mbs_raw(&buyer_pool, &market, as_of).expect("buyer pv");

        // Rec 13 §6 arithmetic: holder - buyer PV = (20,000 + 4,500) * 0.999 = 24,475.50!
        assert!(
            ((holder_pv - buyer_pv) - 24_475.50).abs() < 1e-8,
            "diff = {}",
            holder_pv - buyer_pv
        );

        // Overdue pending claim (as_of after cash_date without Settled status) fails.
        let err = price_mbs_raw(&mbs, &market, date!(2025 - 07 - 26))
            .expect_err("unresolved overdue claim must fail");
        assert!(err.to_string().contains("overdue"), "{err}");
    }

    #[test]
    fn zero_continuing_face_can_still_price_final_pending_distribution() {
        // Rec 13 §6: factors 0.10 and 0.00 at 6% coupon on 1M original face -> 100,500 pending.
        let mut mbs = create_test_mbs();
        mbs.original_face = Money::from((1_000_000_i64, Currency::USD));
        mbs.current_face = Money::zero(Currency::USD);
        mbs.wam_months = 0;
        mbs.coupon = 0.06;
        mbs.wac = 0.065;
        mbs.factor_vintage = Some(FactorVintage {
            effective_year: 2025,
            effective_month: 7,
            published_factor: Some(0.0),
            publication_date: Some(date!(2025 - 07 - 07)),
            source: Some("fnma".into()),
            version: Some("v1".into()),
        });
        let pending = PendingDistribution::from_adjacent_factors(
            &mbs,
            0.10,
            0.0,
            date!(2025 - 06 - 01),
            PendingDistributionStatus::PendingHolderReceivable,
        )
        .expect("pending");
        mbs.pending_distributions.push(pending);

        // On payment day itself (2025-07-25), unpaid same-day cash has factor 1.0 -> 100,500.
        let pv = price_mbs_raw(&mbs, &MarketContext::new(), date!(2025 - 07 - 25))
            .expect("same-day pending");
        assert!((pv - 100_500.0).abs() < 1e-9);
    }

    #[test]
    fn sifma_settlement_accrued_uses_day_minus_one_over_360() {
        // Rec 13 §7: 880,000 continuing face, 6% coupon, 99 clean on July 15 ->
        // 14/360 accrued -> dirty = 873,253.333333...
        let mut mbs = create_test_mbs();
        mbs.current_face = Money::from((880_000_i64, Currency::USD));
        mbs.coupon = 0.06;
        let ai_15 = settlement_accrued_interest(&mbs, date!(2025 - 07 - 15)).expect("ai");
        assert!((880_000.0 * 0.99 + ai_15 - 873_253.333_333_333_4).abs() < 1e-9);
        assert_eq!(
            settlement_accrued_interest(&mbs, date!(2025 - 07 - 01)).expect("day 1"),
            0.0
        );
        // Day 31 gives 30/360 (Rec 13 §7).
        let ai_31 = settlement_accrued_interest(&mbs, date!(2025 - 07 - 31)).expect("day 31");
        assert!((ai_31 - 880_000.0 * 0.06 * (30.0 / 360.0)).abs() < 1e-12);
    }

    #[test]
    fn investor_principal_receipts_repay_exactly_the_opening_face() {
        let mut pool = create_test_mbs();
        pool.current_face =
            Money::from_decimal_str("999999.99999999991111", Currency::USD).unwrap();
        let as_of = date!(2024 - 01 - 15);
        for speed in [0.0, 1.0, 5.0] {
            pool.prepayment_spec = PrepaymentModelSpec::psa(speed).expect("valid model");
            let schedule = build_projected_schedule(&pool, as_of, None).unwrap();
            assert_eq!(
                schedule.get_opening().expect("tracked principal").balance,
                pool.current_face
            );
            let balances = schedule.outstanding_by_date().expect("principal ledger");
            assert_eq!(
                balances.last().expect("terminal balance").1,
                Money::zero(Currency::USD)
            );
            for flow in schedule
                .get_flows()
                .iter()
                .filter(|flow| matches!(flow.get_kind(), CFKind::Amortization | CFKind::PrePayment))
            {
                let delta = flow.get_principal_delta().expect("principal movement");
                assert_eq!(flow.get_amount(), delta.checked_neg());
            }
        }
    }

    #[test]
    fn sifma_seasoned_pool_reads_its_loan_age_at_issue() {
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("GN-SIFMA-9.0"))
            .pool_id("SIFMA-SF7".into())
            .agency(AgencyProgram::GnmaI)
            .original_face(Money::from((100_000_000_i64, Currency::USD)))
            .current_face(Money::from((85_150_625_i64, Currency::USD)))
            .wac(0.095)
            .coupon(0.09)
            .servicing_fee_bp(44.0)
            .guarantee_fee_bp(6.0)
            .wam_months(344)
            .issue_date(date!(1988 - 03 - 01))
            .issue_loan_age_months(1)
            .last_paid_accrual_end(date!(1989 - 05 - 31))
            .maturity(date!(2018 - 02 - 01))
            .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::GnmaI, "usny").expect("rule"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.5).expect("valid model"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");
        let as_of = date!(1989 - 06 - 01);
        assert_eq!(mbs.seasoning_months(as_of), 16);

        let flows = generate_cashflows(&mbs, as_of, Some(24)).expect("cashflows");
        let june = &flows[0];
        assert_eq!(june.period_start, as_of);
        assert!((june.smm - 0.004_352_70).abs() < 1e-8, "{}", june.smm);
        assert!((june.scheduled_principal - 47_916.0).abs() < 1.0);
        assert!(
            (june.prepayment - 370_427.0).abs() < 1.0,
            "{}",
            june.prepayment
        );
        assert!((june.ending_balance - 84_732_282.0).abs() < 1.0);
    }

    #[test]
    fn test_price_mbs_and_prepayment_impact() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let mbs = create_test_mbs();
        let pv = price_mbs(&mbs, &market, as_of).expect("should price");
        assert!(pv.amount() > 500_000.0 && pv.amount() < 1_500_000.0);

        let mut mbs_slow = create_test_mbs();
        mbs_slow.prepayment_spec = PrepaymentModelSpec::psa(0.5).expect("valid model");

        let mut mbs_fast = create_test_mbs();
        mbs_fast.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("valid model");

        let pv_slow = price_mbs(&mbs_slow, &market, as_of).expect("should price");
        let pv_fast = price_mbs(&mbs_fast, &market, as_of).expect("should price");
        assert!((pv_slow.amount() - pv_fast.amount()).abs() > 1.0);
    }
}
