//! Agency MBS passthrough pricing.
//!
//! This module provides discounting-based pricing for agency MBS passthroughs,
//! generating projected cashflows with prepayment and payment delay adjustments.

use super::AgencyMbsPassthrough;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::elementary;
use finstack_quant_core::money::Money;

/// Generated MBS cashflow for a single period.
#[derive(Debug, Clone)]
pub struct MbsCashflow {
    /// Accrual period start date
    pub period_start: Date,
    /// Accrual period end date
    pub period_end: Date,
    /// Actual payment date (after delay)
    pub payment_date: Date,
    /// Scheduled principal payment
    pub scheduled_principal: f64,
    /// Prepayment (unscheduled principal)
    pub prepayment: f64,
    /// Interest payment
    pub interest: f64,
    /// Total cashflow
    pub total: f64,
    /// Beginning balance for this period
    pub beginning_balance: f64,
    /// Ending balance after this period
    pub ending_balance: f64,
    /// SMM used for this period
    pub smm: f64,
    /// Year fraction of the accrual month on the pool day count (1/12 on
    /// 30/360); investor interest is `beginning_balance × pass-through ×
    /// accrual_fraction`.
    pub accrual_fraction: f64,
}

/// One MBS projection with its canonical schedule and row diagnostics.
pub(crate) struct MbsProjection {
    /// Canonical projected schedule consumed by pricing and export paths.
    pub(crate) schedule: CashFlowSchedule,
    /// Pool-state diagnostics aligned by payment date with schedule rows.
    pub(crate) diagnostics: Vec<MbsCashflow>,
}

/// Generate projected cashflows for an agency MBS.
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
///   project scheduled amortization, prepayments, servicing, and payment dates.
/// * `as_of` - Valuation date used to find the earliest unpaid accrual period;
///   prior settled periods are omitted from the projection.
/// * `max_periods` - Optional maximum number of monthly projection periods.
///   `None` projects through the remaining weighted-average maturity.
pub fn generate_cashflows(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<Vec<MbsCashflow>> {
    use time::Duration;

    if mbs.wam_months == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "WAM must be positive".to_string(),
        ));
    }

    let cap = max_periods.unwrap_or(mbs.wam_months) as usize;
    let mut cashflows = Vec::with_capacity(cap);
    let mut balance = mbs.current_face.amount();

    // Start from the earliest unpaid accrual period. Agency P&I pays with a
    // delay, so the active receivable may belong to the prior calendar month.
    let mut period_start = first_unpaid_accrual_start(mbs, as_of)?;
    if mbs.issue_date > period_start && as_of < mbs.issue_date {
        period_start = period_start
            .checked_add(Duration::days(32))
            .and_then(|d| d.replace_day(1).ok())
            .unwrap_or(period_start);
    }

    let max_periods = max_periods.unwrap_or(mbs.wam_months);

    let calendar = finstack_quant_core::dates::calendar_by_id_strict("usny")?;
    let mut projected_count: u32 = 0;
    loop {
        if balance <= 0.0 || projected_count >= max_periods || period_start > mbs.maturity {
            break;
        }

        let period_end = period_start.end_of_month();
        let payment_date = mbs.payment_date_on(period_start, calendar)?;

        if payment_date < as_of {
            period_start = next_month_start(period_start);
            continue;
        }

        projected_count += 1;

        // PSA/CDR seasoning ramps key off loan age (WALA) at the end of the
        // accrual month: new loans read month 1 in the issue month.
        let accrual_period_end = next_month_start(period_start);
        let smm = mbs.smm(accrual_period_end)?;

        // `wam_months` is the *remaining* WAM at the valuation date, so the level-pay
        // amortization horizon shrinks by one per projected period — not by
        // the pool's seasoning, which would double-count the age already
        // netted out of a remaining WAM (matching the MC-OAS pricer).
        let remaining_months = if period_end >= mbs.maturity {
            1
        } else {
            mbs.wam_months.saturating_sub(projected_count - 1)
        };
        // Investor interest accrues at the pass-through rate over the actual
        // accrual-period day-count fraction, not a flat 1/12. The accrual
        // period is the full calendar month `[period_start, next_month_start)`.
        // For 30/360 this recovers exactly 1/12 each month, but Act/360 and
        // Act/365F vary by month length (28–31 days), so a fixed 1/12
        // mis-states accrued interest.
        let period_yf = mbs.day_count.year_fraction(
            period_start,
            accrual_period_end,
            DayCountContext::default(),
        )?;
        let step = pool_month_step(
            balance,
            remaining_months,
            mbs.wac,
            smm,
            mbs.coupon,
            period_yf,
        );
        let (scheduled_principal, prepayment, interest, ending_balance) = (
            step.scheduled_principal,
            step.prepayment,
            step.interest,
            step.ending_balance,
        );
        let total_principal = scheduled_principal + prepayment;

        cashflows.push(MbsCashflow {
            period_start,
            period_end,
            payment_date,
            scheduled_principal,
            prepayment,
            interest,
            total: total_principal + interest,
            beginning_balance: balance,
            ending_balance,
            smm,
            accrual_fraction: period_yf,
        });

        balance = ending_balance;
        period_start = next_month_start(period_start);

        if period_end >= mbs.maturity {
            break;
        }
    }

    Ok(cashflows)
}

/// One month of a level-pay mortgage pool.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct PoolMonth {
    /// Level-pay scheduled principal.
    pub scheduled_principal: f64,
    /// Voluntary prepayment: SMM × the post-amortization balance.
    pub prepayment: f64,
    /// Investor interest: balance × pass-through × accrual fraction.
    pub interest: f64,
    /// Balance after scheduled principal and prepayment, floored at 0.
    pub ending_balance: f64,
}

/// Advance a level-pay mortgage pool by one month.
///
/// Shared by the deterministic projection, the MC-OAS paths and the CMO PAC
/// band so the three amortize identically. Scheduled principal is the
/// level-pay annuity on the monthly mortgage rate `wac / 12` (the contractual
/// amortization convention, intentionally not day-counted); SMM applies to
/// the balance left after scheduled principal.
///
/// # Arguments
///
/// * `balance` - Pool balance at the start of the month.
/// * `remaining_months` - Level payments left including this one; `0` or `1`
///   retires the whole balance.
/// * `wac` - Gross weighted-average mortgage coupon, annual decimal.
/// * `smm` - Single monthly mortality for the month, decimal in `[0, 1]`.
/// * `coupon` - Net investor coupon, annual decimal.
/// * `accrual_fraction` - Year fraction of the accrual month on the pool day
///   count (1/12 on 30/360).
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
        // The principal part of a level payment is B r / ((1+r)^n - 1).
        // Evaluate the denominator accurately near zero and avoid subtracting
        // two nearly equal cash amounts on high-coupon, long-dated loans.
        let growth =
            elementary::expm1(f64::from(remaining_months) * elementary::log1p(monthly_rate));
        balance * (monthly_rate / growth)
    } else {
        balance / remaining_months as f64
    };
    let prepayment = (balance - scheduled_principal).max(0.0) * smm;
    PoolMonth {
        scheduled_principal,
        prepayment,
        interest: balance * coupon * accrual_fraction,
        ending_balance: (balance - scheduled_principal).max(0.0) * (1.0 - smm),
    }
}

/// Build the canonical projected collateral schedule for an agency MBS.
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
    let schedule = schedule_from_projection(mbs, &diagnostics)?;
    Ok(MbsProjection {
        schedule,
        diagnostics,
    })
}

fn schedule_from_projection(
    mbs: &AgencyMbsPassthrough,
    projected: &[MbsCashflow],
) -> finstack_quant_core::Result<CashFlowSchedule> {
    let mut flows = Vec::with_capacity(projected.len() * 3);
    let mut opening_face = mbs.current_face;
    let ccy = opening_face.currency();
    for cf in projected {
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

    finstack_quant_cashflows::schedule_from_classified_flows(
        flows,
        mbs.day_count,
        finstack_quant_cashflows::ScheduleBuildOpts {
            notional_hint: Some(mbs.current_face),
            meta: CashFlowMeta {
                overnight_coupons: Vec::new(),
                untracked_principal: false,
                projected_fixings: Vec::new(),
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                calendar_ids: Vec::new(),
                commitment: None,
                issue_date: Some(mbs.issue_date),
                maturity: None,
            },
        },
    )
}

/// First day of the calendar month after `date`'s.
fn next_month_start(date: Date) -> Date {
    date.end_of_month() + time::Duration::days(1)
}

/// Interest purchased at settlement, from the calendar-month accrual boundary.
pub(crate) fn settlement_accrued_interest(
    mbs: &AgencyMbsPassthrough,
    settlement: Date,
) -> Result<f64> {
    if settlement < mbs.issue_date || settlement >= mbs.maturity {
        return Ok(0.0);
    }
    let start = settlement
        .replace_day(1)
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?;
    Ok(mbs.current_face.amount()
        * mbs.coupon
        * mbs
            .day_count
            .year_fraction(start, settlement, DayCountContext::default())?)
}

/// The pool as bought by a new purchaser settling on `settlement`.
///
/// A clean quote plus settlement-month accrued interest buys the
/// settlement-month accrual period onward. The prior month's P&I, still in
/// flight until the agency payment date, belongs to the seller (the holder of
/// record at month end). This helper marks every accrual period before the
/// settlement month as paid, so quote-based spreads (MC-OAS, CMO Z-spread) and
/// the TBA delivered pool project exactly the cashflows the quote buys. The
/// holder NPV path (`price_mbs`) keeps the in-flight receivable and does not
/// use this helper.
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
/// or after the settlement month, which would mean the buyer's first accrual
/// period had been paid before it accrued.
#[doc(hidden)]
pub fn quote_basis_pool(
    mbs: &AgencyMbsPassthrough,
    settlement: Date,
) -> Result<AgencyMbsPassthrough> {
    let accrual_start = settlement
        .replace_day(1)
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?;
    if mbs
        .last_paid_accrual_end
        .is_some_and(|date| date >= accrual_start)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "MBS last_paid_accrual_end must precede the settlement month starting {accrual_start}"
        )));
    }
    let mut pool = mbs.clone();
    pool.last_paid_accrual_end = Some(accrual_start - time::Duration::days(1));
    Ok(pool)
}

/// First-of-month start of the earliest accrual period whose (delayed)
/// payment has not yet settled at `as_of`.
///
/// Shared with the Monte-Carlo OAS engine so both pricers project from the
/// same accrual period, including a prior-month in-flight receivable.
pub(crate) fn first_unpaid_accrual_start(mbs: &AgencyMbsPassthrough, as_of: Date) -> Result<Date> {
    let issue_month = mbs
        .issue_date
        .replace_day(1)
        .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;

    if let Some(last_paid) = mbs.last_paid_accrual_end {
        let paid_month = last_paid
            .replace_day(1)
            .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
        return Ok(next_month_start(paid_month).max(issue_month));
    }

    let effective_start = as_of.max(mbs.issue_date);
    let mut start = effective_start
        .replace_day(1)
        .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;

    while mbs.payment_date_for_accrual_period(start)? < as_of {
        start = next_month_start(start);
    }
    while start > issue_month {
        let previous = start.add_months(-1)?;
        if mbs.payment_date_for_accrual_period(previous)? < as_of {
            break;
        }
        start = previous;
    }
    Ok(start.max(issue_month))
}

/// Discount a set of MBS cashflows to present value.
///
/// Uses the curve's own day count for time calculation, applying an optional
/// spread adjustment: `DF_spread = DF_base × exp(-spread × t)`.
fn discount_schedule(
    schedule: &CashFlowSchedule,
    curve: &DiscountCurve,
    as_of: Date,
    spread: f64,
) -> Result<f64> {
    let day_count = curve.day_count();
    let mut pv = 0.0;
    for cf in schedule.get_flows() {
        if cf.get_date() <= as_of {
            continue;
        }
        let years = day_count.year_fraction(as_of, cf.get_date(), DayCountContext::default())?;
        let base_df = curve.df_between_dates(as_of, cf.get_date())?;
        let df = if spread.abs() > f64::EPSILON {
            base_df * elementary::exp(-spread * years)
        } else {
            base_df
        };
        pv += cf.get_amount().amount() * df;
    }
    Ok(pv)
}

/// Price an agency MBS using discounting.
///
/// Uses the discount curve's own day count convention for computing
/// year fractions, ensuring consistency with the curve's interpolation.
pub(crate) fn price_mbs(
    mbs: &AgencyMbsPassthrough,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let schedule = build_projected_schedule(mbs, as_of, Some(mbs.wam_months + 12))?;

    if schedule.get_flows().is_empty() {
        return Ok(Money::from((0_i64, mbs.current_face.currency())));
    }

    let discount_curve = market.get_discount(&mbs.discount_curve_id)?;
    let pv = discount_schedule(&schedule, &discount_curve, as_of, 0.0)?;

    Money::from_model_value(pv, mbs.current_face.currency())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    fn create_test_mbs() -> AgencyMbsPassthrough {
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS"))
            .pool_id("TEST-POOL".into())
            .agency(super::super::AgencyProgram::Fnma)
            .pool_type(super::super::PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(Date::from_calendar_date(2024, Month::January, 1).expect("valid"))
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2054, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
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
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn monthly_principal_matches_independent_annuity_balances() {
        // USD 100m. First principal from the difference of the opening
        // and next contractual annuity balances, evaluated offline with
        // 85-digit decimal arithmetic. Allow binary64 roundoff in USD.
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

    #[test]
    fn test_generate_cashflows() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let cashflows = generate_cashflows(&mbs, as_of, Some(12)).expect("should generate");

        assert!(!cashflows.is_empty());
        assert!(cashflows.len() <= 12);
        assert!((cashflows[0].beginning_balance - 1_000_000.0).abs() < 1.0);
        assert_eq!(
            cashflows[0].period_start,
            Date::from_calendar_date(2024, Month::January, 1).expect("valid")
        );

        for cf in &cashflows {
            assert!(cf.interest > 0.0);
            assert!(cf.total > 0.0);
        }

        for i in 1..cashflows.len() {
            assert!(cashflows[i].beginning_balance <= cashflows[i - 1].beginning_balance);
        }
    }

    #[test]
    fn delayed_receivable_starts_at_earliest_unpaid_accrual() {
        let mbs = create_test_mbs();
        let before_payment =
            Date::from_calendar_date(2024, Month::February, 10).expect("valid date");
        let before = generate_cashflows(&mbs, before_payment, Some(1)).expect("cashflows");
        assert_eq!(
            before[0].period_start,
            Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
        );
        assert_eq!(
            before[0].payment_date,
            Date::from_calendar_date(2024, Month::February, 26).expect("valid date")
        );

        let on_payment = Date::from_calendar_date(2024, Month::February, 26).expect("valid date");
        let same_day = generate_cashflows(&mbs, on_payment, Some(1)).expect("cashflows");
        assert_eq!(
            same_day[0].payment_date, on_payment,
            "raw projection must retain a same-day receivable for provider finalization"
        );

        let after_payment =
            Date::from_calendar_date(2024, Month::February, 27).expect("valid date");
        let after = generate_cashflows(&mbs, after_payment, Some(1)).expect("cashflows");
        assert_eq!(
            after[0].period_start,
            Date::from_calendar_date(2024, Month::February, 1).expect("valid date")
        );
    }

    /// Item 12 regression: monthly investor interest must use the pool's
    /// day-count fraction over the full calendar accrual month, not a flat
    /// `rate / 12`.
    ///
    /// Under Act/360 a 31-day accrual month accrues `31/360` of the annual
    /// pass-through rate (≈ 0.08611), materially larger than the flat `1/12`
    /// (≈ 0.08333). This test builds an Act/360 pool and checks the first
    /// month's interest matches the day-counted accrual over the full month
    /// `[1st, 1st-of-next-month)`, not `rate/12`.
    #[test]
    fn monthly_interest_uses_pool_day_count_not_flat_twelfth() {
        let mut mbs = create_test_mbs();
        mbs.day_count = DayCount::Act360;
        // January 2024 — a 31-day accrual month.
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid");

        let cashflows = generate_cashflows(&mbs, as_of, Some(1)).expect("should generate");
        let first = cashflows.first().expect("at least one cashflow");

        // Act/360 on $1m at 4% for 31 January days, in USD.
        assert!((first.accrual_fraction - 0.086_111_111_111_111_11).abs() < 1e-15);
        assert!((first.interest - 3_444.444_444_444_444_3).abs() < 1e-6);
    }

    /// Finding 15 regression: `wam_months` is the *remaining* WAM at the valuation
    /// date. A seasoned pool (issued 60 months before `as_of`) with a
    /// remaining WAM of 240 must amortize over 240 projected months — not
    /// `wam_months − seasoning = 180`, which double-counts the age already netted
    /// out of a remaining WAM. This matches the MC-OAS projection horizon
    /// (`wam_months − projection_step`).
    #[test]
    fn seasoned_pool_amortizes_over_remaining_wam_not_wam_minus_seasoning() {
        let wam: u32 = 240;
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("SEASONED-MBS"))
            .pool_id("SEASONED-POOL".into())
            .agency(super::super::AgencyProgram::Fnma)
            .pool_type(super::super::PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((850_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(wam)
            // Issued 5 years (60 months) before the valuation date.
            .issue_date(Date::from_calendar_date(2019, Month::January, 1).expect("valid"))
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2044, Month::January, 1).expect("valid"))
            // Zero prepayment so the payoff horizon is purely scheduled
            // level-pay amortization.
            .prepayment_spec(PrepaymentModelSpec::constant_cpr(0.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");

        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        assert!(
            mbs.seasoning_months(as_of) >= 59,
            "fixture must be seasoned"
        );

        let cashflows = generate_cashflows(&mbs, as_of, Some(252)).expect("should generate");

        assert_eq!(
            cashflows.len(),
            wam as usize,
            "zero-prepay pool with remaining WAM {wam} must amortize over exactly {wam} months"
        );
        let last = cashflows.last().expect("non-empty");
        assert!(
            last.ending_balance.abs() < 0.01,
            "pool must be fully paid off at the remaining WAM, residual {}",
            last.ending_balance
        );
    }

    #[test]
    fn investor_principal_receipts_repay_exactly_the_opening_face() {
        let mut pool = create_test_mbs();
        pool.current_face =
            Money::from_decimal_str("999999.99999999991111", Currency::USD).unwrap();
        let as_of = time::macros::date!(2024 - 01 - 15);
        for speed in [0.0, 1.0, 5.0] {
            pool.prepayment_spec = PrepaymentModelSpec::psa(speed);
            let schedule = build_projected_schedule(&pool, as_of, None).unwrap();
            assert_eq!(schedule.get_notional().initial, pool.current_face);
            let balances = schedule.outstanding_by_date().expect("principal ledger");
            assert_eq!(
                balances.last().expect("terminal balance").1,
                Money::zero(Currency::USD)
            );
            // Each investor receipt must exactly offset the signed ledger entry.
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
    fn test_projected_schedule_preserves_classified_rows() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let schedule = build_projected_schedule(&mbs, as_of, Some(3))
            .expect("projected schedule should build");

        assert!(!schedule.get_flows().is_empty());
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::Fixed)
        );
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| matches!(cf.get_kind(), CFKind::Amortization | CFKind::PrePayment))
        );
    }

    #[test]
    fn test_forward_start_no_cashflows_before_issue() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let future_issue = Date::from_calendar_date(2024, Month::March, 20).expect("valid");

        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("FORWARD-POOL"))
            .pool_id("FWD-POOL".into())
            .agency(super::super::AgencyProgram::Fnma)
            .pool_type(super::super::PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(future_issue)
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2054, Month::March, 20).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");

        let cashflows = generate_cashflows(&mbs, as_of, Some(12)).expect("should generate");

        for cf in &cashflows {
            assert!(
                cf.period_start >= Date::from_calendar_date(2024, Month::April, 1).expect("valid"),
                "Forward-start pool should not generate cashflows before issue_date; got {}",
                cf.period_start
            );
        }
    }

    #[test]
    fn test_payment_delay_in_cashflows() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let cashflows = generate_cashflows(&mbs, as_of, Some(3)).expect("should generate");

        // FNMA pays on the 25th of the following month, rolled forward.
        assert_eq!(cashflows.len(), 3);
        assert_eq!(
            cashflows[0].payment_date,
            time::macros::date!(2024 - 02 - 26)
        );
        assert_eq!(
            cashflows[1].payment_date,
            time::macros::date!(2024 - 03 - 25)
        );
        assert_eq!(
            cashflows[2].payment_date,
            time::macros::date!(2024 - 04 - 25)
        );
    }

    #[test]
    fn test_price_mbs() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let pv = price_mbs(&mbs, &market, as_of).expect("should price");

        assert!(pv.amount() > 0.0);
        assert!(pv.amount() > 500_000.0);
        assert!(pv.amount() < 1_500_000.0);
    }

    #[test]
    fn test_price_with_spread() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let curve = market.get_discount("USD-OIS").expect("discount curve");
        let schedule = build_projected_schedule(&mbs, as_of, None).expect("schedule");
        let pv_base = discount_schedule(&schedule, &curve, as_of, 0.0).expect("base");
        let pv_spread = discount_schedule(&schedule, &curve, as_of, 0.01).expect("spread");
        assert!(pv_spread < pv_base);
    }

    #[test]
    fn test_prepayment_impact() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let mut mbs_slow = create_test_mbs();
        mbs_slow.prepayment_spec = PrepaymentModelSpec::psa(0.5);

        let mut mbs_fast = create_test_mbs();
        mbs_fast.prepayment_spec = PrepaymentModelSpec::psa(2.0);

        let pv_slow = price_mbs(&mbs_slow, &market, as_of).expect("should price");
        let pv_fast = price_mbs(&mbs_fast, &market, as_of).expect("should price");

        assert!((pv_slow.amount() - pv_fast.amount()).abs() > 1.0);
    }

    /// Regression test for the SMM-clamp removal at the MBS-pricer layer.
    ///
    /// `PrepaymentModelSpec::smm` now treats 100% CPR as 100% SMM and rejects
    /// values above 100%. This test pins the SMM that arrives at
    /// `generate_cashflows` so the pricer layer does not reintroduce its own
    /// clamp.
    #[test]
    fn smm_at_max_cpr_passes_through_pricer_unchanged() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let mut mbs = create_test_mbs();
        mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(1.0);

        let expected_smm = 1.0;
        let cashflows = generate_cashflows(&mbs, as_of, Some(1)).expect("should generate");
        let first = cashflows.first().expect("at least one cashflow");

        // Pricer must propagate exactly what annual_to_monthly produced (no extra clamp).
        assert!(
            (first.smm - expected_smm).abs() < 1e-12,
            "SMM must reach the pricer unclamped: expected {expected_smm}, got {}",
            first.smm
        );
    }

    /// PSA month m runs at CPR = min(m, 30) / 30 · 6% · speed, SMM =
    /// 1 − (1 − CPR)^(1/12), and the accrual month that starts on the issue
    /// date is month 1. A pool issued 2024-10-01 and valued 2025-01-15 first
    /// projects the December 2024 accrual month (paid 2025-01-27), its third
    /// month, then months 4, 5, 6 with no repeat. Day-count ageing
    /// (days / 30.4375, floored) read months 2, 4, 4, 5 instead. SMMs at 100%
    /// PSA, computed outside the test: month 3 0.0005013802940021517,
    /// 4 0.0006691236782786492, 5 0.0008371773591205889,
    /// 6 0.0010055425391276573; month 30 and later 0.005143012831822946.
    #[test]
    fn psa_ramp_reads_one_month_per_accrual_month_from_issue() {
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("FN-NEW-5.0"))
            .pool_id("NEW50".into())
            .agency(super::super::AgencyProgram::Fnma)
            .pool_type(super::super::PoolType::Generic)
            .original_face(Money::from((10_000_000_i64, Currency::USD)))
            .current_face(Money::from((10_000_000_i64, Currency::USD)))
            .wac(0.0575)
            .coupon(0.05)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(50.0)
            .wam_months(357)
            .issue_date(Date::from_calendar_date(2024, Month::October, 1).expect("valid"))
            .issue_loan_age_months(0)
            .maturity(Date::from_calendar_date(2054, Month::October, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid");
        let flows = generate_cashflows(&mbs, as_of, Some(40)).expect("cashflows");

        assert_eq!(
            flows[0].period_start,
            Date::from_calendar_date(2024, Month::December, 1).expect("valid")
        );
        let expected = [
            0.000_501_380_294_002_151_7,
            0.000_669_123_678_278_649_2,
            0.000_837_177_359_120_588_9,
            0.001_005_542_539_127_657_3,
        ];
        for (flow, smm) in flows.iter().zip(expected) {
            assert!(
                (flow.smm - smm).abs() < 1e-15,
                "{}: {} vs {smm}",
                flow.period_start,
                flow.smm
            );
        }
        // March 2027 is the pool's 30th month: the plateau starts there and
        // every earlier month (February 2027 is month 29) is still on the ramp.
        let plateau = 0.005_143_012_831_822_946;
        let march_2027 = Date::from_calendar_date(2027, Month::March, 1).expect("valid");
        for flow in &flows {
            assert_eq!(
                (flow.smm - plateau).abs() < 1e-15,
                flow.period_start >= march_2027,
                "{}: {}",
                flow.period_start,
                flow.smm
            );
        }
    }

    /// SIFMA Standard Formulas, SF-7/8: Ginnie Mae I 9.0% pool issued March
    /// 1988 with loans one month old. June 1989 is month 17 on the PSA ramp.
    ///
    /// Published for a factor of .85150625, gross WAC 9.5%, WAM 344 and 150
    /// PSA: SMM 0.435270%, scheduled principal .00047916, prepayment
    /// .00370427 and closing factor .84732282 of original face. The later SMMs
    /// are 150 PSA at months 18, 19, 29 and 30, computed outside the test.
    #[test]
    fn sifma_seasoned_pool_reads_its_loan_age_at_issue() {
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("GN-SIFMA-9.0"))
            .pool_id("SIFMA-SF7".into())
            .agency(super::super::AgencyProgram::GnmaI)
            .original_face(Money::from((100_000_000_i64, Currency::USD)))
            .current_face(Money::from((85_150_625_i64, Currency::USD)))
            .wac(0.095)
            .coupon(0.09)
            .servicing_fee_bp(44.0)
            .guarantee_fee_bp(6.0)
            .wam_months(344)
            .issue_date(Date::from_calendar_date(1988, Month::March, 1).expect("valid"))
            .issue_loan_age_months(1)
            .last_paid_accrual_end(Date::from_calendar_date(1989, Month::May, 31).expect("valid"))
            .maturity(Date::from_calendar_date(2018, Month::February, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.5))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs");
        let as_of = Date::from_calendar_date(1989, Month::June, 1).expect("valid");
        assert_eq!(mbs.seasoning_months(as_of), 16);

        let flows = generate_cashflows(&mbs, as_of, Some(24)).expect("cashflows");
        let june = &flows[0];
        assert_eq!(june.period_start, as_of);
        // Tolerances are half a unit in the last published digit, plus the
        // half unit of the factor and SMM the prepayment is computed from.
        assert!((june.smm - 0.004_352_70).abs() < 1e-8, "{}", june.smm);
        assert!((june.scheduled_principal - 47_916.0).abs() < 1.0);
        assert!(
            (june.prepayment - 370_427.0).abs() < 1.0,
            "{}",
            june.prepayment
        );
        assert!((june.ending_balance - 84_732_282.0).abs() < 1.0);

        for (month, smm) in [
            (1, 0.004_615_375_430_047_641),
            (2, 0.004_878_809_452_940_613),
            (12, 0.007_556_256_724_542_187),
            (13, 0.007_828_420_342_483_211),
            (14, 0.007_828_420_342_483_211),
        ] {
            assert!(
                (flows[month].smm - smm).abs() < 1e-15,
                "{}: {} vs {smm}",
                flows[month].period_start,
                flows[month].smm
            );
        }
    }
    /// A pool without its loan age would price as new, so neither the builder
    /// nor JSON supplies one.
    #[test]
    fn loan_age_at_issue_has_no_default() {
        let pool = AgencyMbsPassthrough::example().expect("example");
        let mut json = serde_json::to_value(&pool).expect("json");
        json.as_object_mut()
            .expect("object")
            .remove("issue_loan_age_months");
        let error = serde_json::from_value::<AgencyMbsPassthrough>(json).expect_err("required");
        assert!(
            error.to_string().contains("issue_loan_age_months"),
            "{error}"
        );
    }
}
