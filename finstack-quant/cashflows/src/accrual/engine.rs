//! Cash-only quotation on original, complete coupon periods.

use crate::builder::CashFlowSchedule;
use crate::builder::coupon_amount::{exact, restore, weight};
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use rust_decimal::Decimal;
use std::sync::Arc;

/// Allocate the original cash coupons to a settlement date.
///
/// This is a quotation adjustment. It conveys neither an earned-interest
/// claim nor knowledge of projected amounts beyond the input snapshot.
///
/// # Arguments
///
/// * `schedule` - Complete original schedule. Each cash coupon must carry
///   its full contractual accrual clock and settle at or after accrual end.
/// * `as_of` - Settlement date. The adjustment resets on the payment date.
/// * `currency` - Expected currency of every cash coupon and of the result,
///   including zero for an empty set. No foreign exchange conversion occurs.
/// * `first_ex_dates` - One optional inclusive first-ex date per cash coupon
///   in schedule order. An empty slice explicitly elects cum treatment for all.
///
/// # Errors
///
/// Rejects incomplete or unowned segmented coupon inputs, currency or entitlement
/// mismatches, inadmissible accrual periods and unrepresentable net amounts.
pub fn accrued_interest(
    schedule: &CashFlowSchedule,
    as_of: Date,
    currency: Currency,
    first_ex_dates: &[Option<Date>],
) -> Result<Money> {
    AccrualIndex::build(schedule, currency, first_ex_dates)?.get_accrued(as_of)
}

/// Immutable, payment-ordered cash coupons for repeated quotation queries.
#[derive(Debug, Clone)]
pub struct AccrualIndex {
    pub(super) period_inputs: Vec<PeriodInputs>,
    pub(super) suffix_min_coupon_start: Vec<Date>,
    currency: Currency,
}

#[derive(Debug, Clone)]
pub(super) struct PeriodInputs {
    snapshot: Arc<CashFlowSchedule>,
    source: Parent,

    pub(super) payment_date: Date,
    pub(super) coupon_total: Money,
    pub(super) total_yf: Decimal,
    first_ex: Option<Date>,
    first_relevant_date: Date,
}

#[derive(Debug, Clone, Copy)]
enum Parent {
    Calculation(usize),
    WholeCoupon(usize),
}

impl Parent {
    fn accrual(self, schedule: &CashFlowSchedule) -> Result<&CashFlowAccrual> {
        let period = match self {
            Self::Calculation(i) => {
                let parent = &schedule.get_meta().coupon_calculations[i];
                // Independently settled term resets retain both their own earning
                // interval and the original payment period used for quotation.
                if parent.term.is_some() {
                    return Ok(parent
                        .accrual
                        .get_coupon_period()
                        .unwrap_or(&parent.accrual));
                }
                &parent.accrual
            }
            Self::WholeCoupon(i) => {
                let row = &schedule.get_flows()[i];
                row.get_accrual().as_ref().ok_or_else(|| {
                    Error::Validation(format!(
                        "cash coupon paid {} requires its original contractual accrual period",
                        row.get_date()
                    ))
                })?
            }
        };
        if period.get_coupon_period().is_some() {
            return Err(Error::Validation(
                "cash quotation requires an unsplit original accrual".into(),
            ));
        }
        Ok(period)
    }
}

impl PeriodInputs {
    pub(super) fn accrual(&self) -> Result<&CashFlowAccrual> {
        self.source.accrual(&self.snapshot)
    }

    fn prefix(&self, date: Date) -> Result<Decimal> {
        let original = self.accrual()?;
        let start = original.get_start();
        let prefix = if date <= start {
            Decimal::ZERO
        } else if date >= original.get_end() {
            self.total_yf
        } else if original.get_day_count() == finstack_quant_core::dates::DayCount::Act365L {
            weight(crate::builder::contractual_accrual(
                original.get_day_count(),
                (start, original.get_end()),
                start,
                date,
                original.day_count_context()?,
            )?)?
        } else {
            weight(original.subperiod(start, date)?.year_fraction()?)?
        };
        if prefix < Decimal::ZERO || prefix > self.total_yf {
            return Err(Error::Validation(format!(
                "coupon paid {} has a prefix outside its original accrual measure at {date}",
                self.payment_date
            )));
        }
        Ok(prefix)
    }
}

impl AccrualIndex {
    /// Freeze a quotation basis after checking every original cash coupon.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Ordered original cash components and their full
    ///   period contexts. PIK, fees and principal are outside this measure.
    /// * `currency` - Required currency of every cash coupon, even when zero.
    /// * `first_ex_dates` - One optional inclusive detachment date for each
    ///   cash coupon in order, or an empty slice to keep all coupons cum.
    ///
    /// # Errors
    ///
    /// Fails for incomplete or early-paid coupons, mixed currencies, unknown
    /// day-count context, nonzero cash on a zero clock or invalid first-ex dates.
    pub fn build(
        schedule: &CashFlowSchedule,
        currency: Currency,
        first_ex_dates: &[Option<Date>],
    ) -> Result<Self> {
        Self::build_for(schedule, currency, first_ex_dates, |_, _, _| true)
    }

    /// Freeze the product owner's selection of complete cash coupons.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Original schedule. All native parents and their settlement
    ///   rows are validated before the index can be returned.
    /// * `currency` - Required currency of the cash ledger, including omitted periods.
    /// * `first_ex_dates` - Inclusive first-ex dates in full cash settlement order,
    ///   or an empty slice for an entirely cum ledger.
    /// * `include` - Rust product policy receiving each complete quotation clock,
    ///   its payment date and its optional first-ex date. It selects whole claims
    ///   before quotation admission.
    ///
    /// # Errors
    ///
    /// Rejects malformed source ledgers, missing parent clocks, currency mismatches,
    /// invalid entitlement dates and unsupported selected payment profiles.
    pub fn build_for(
        schedule: &CashFlowSchedule,
        currency: Currency,
        first_ex_dates: &[Option<Date>],
        mut include: impl FnMut(&CashFlowAccrual, Date, Option<Date>) -> bool,
    ) -> Result<Self> {
        // CashFlowSchedule validates the entire immutable ledger at construction.
        // Check the quotation-specific rules below, including parent matching.
        let snapshot = Arc::new(schedule.clone());
        let mut period_inputs = Vec::new();
        let parents = schedule.get_coupon_parent_indices()?;
        let count = schedule.coupons().count();
        if !first_ex_dates.is_empty() && first_ex_dates.len() != count {
            return Err(Error::Validation("expected one first ex date per original cash coupon or an empty list for cum treatment".into()));
        }
        for (position, (ordinal, flow)) in schedule
            .get_flows()
            .iter()
            .enumerate()
            .filter(|(_, f)| f.get_kind().is_coupon())
            .enumerate()
        {
            let coupon_total = flow.get_amount();
            let actual = coupon_total.currency();
            if actual != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual,
                });
            }
            let payment_date = flow.get_date();
            let source = parents[ordinal].map_or(Parent::WholeCoupon(ordinal), Parent::Calculation);
            let accrual = source.accrual(schedule)?;
            accrual.validate()?;
            let first_ex = first_ex_dates.get(position).copied().flatten();
            if first_ex.is_some_and(|ex| ex > payment_date) {
                return Err(Error::Validation(format!(
                    "first ex date cannot follow payment on {payment_date}"
                )));
            }
            let total_yf = weight(accrual.year_fraction()?)?;
            if (total_yf.is_zero()
                || (matches!(source, Parent::WholeCoupon(_)) && flow.get_accrual_factor() == 0.0))
                && !coupon_total.amount_decimal().is_zero()
            {
                return Err(Error::Validation(format!(
                    "invalid full accrual measure for cash coupon paid {payment_date}"
                )));
            }
            if !include(accrual, payment_date, first_ex) {
                continue;
            }
            if accrual.get_end() > payment_date {
                return Err(Error::Validation(format!(
                    "cash quotation requires an unsplit original accrual ending by payment on {payment_date}"
                )));
            }
            period_inputs.push(PeriodInputs {
                snapshot: Arc::clone(&snapshot),
                source,
                payment_date,
                coupon_total,
                total_yf,
                first_ex,
                first_relevant_date: first_ex
                    .map_or(accrual.get_start(), |x| x.min(accrual.get_start())),
            });
        }
        let mut earliest = Date::MAX;
        let mut suffix_min_coupon_start: Vec<_> = period_inputs
            .iter()
            .rev()
            .map(|p| {
                earliest = earliest.min(p.first_relevant_date);
                earliest
            })
            .collect();
        suffix_min_coupon_start.reverse();
        Ok(Self {
            period_inputs,
            suffix_min_coupon_start,
            currency,
        })
    }

    /// Native currency in which every query returns its quotation.
    #[must_use]
    pub const fn get_currency(&self) -> Currency {
        self.currency
    }

    /// Return the complete linear quotation adjustment, rounded once.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Settlement date, inclusive for detachment and payment reset.
    ///
    /// # Errors
    ///
    /// Propagates failed prefix evaluations and monetary range errors.
    pub fn get_accrued(&self, as_of: Date) -> Result<Money> {
        self.get_accrued_after_payments(as_of, as_of)
    }

    /// Quote only the cash components left after separately booked payments.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Settlement date for computing accrual and entitlement.
    /// * `paid_through` - Inclusive last separately booked payment date.
    ///   Coupons resetting on or before settlement are always excluded.
    ///
    /// # Errors
    ///
    /// Propagates failed prefix evaluations and monetary range errors.
    pub fn get_accrued_after_payments(&self, as_of: Date, paid_through: Date) -> Result<Money> {
        let mut total = BigRational::from_integer(0.into());
        for parent in active_periods(
            &self.period_inputs[self.candidate_range(as_of, paid_through)],
            as_of,
        ) {
            let prefix = parent.prefix(as_of)?;
            if !parent.total_yf.is_zero() {
                let denominator = exact(parent.total_yf);
                let mut numerator = exact(prefix);
                if parent.first_ex.is_some_and(|ex| as_of >= ex) {
                    numerator -= &denominator;
                }
                total += exact(parent.coupon_total.amount_decimal()) * numerator / denominator;
            }
        }
        Ok(Money::from_decimal(restore(&total)?, self.currency))
    }

    pub(super) fn candidate_range(&self, date: Date, paid_through: Date) -> std::ops::Range<usize> {
        let first = self
            .period_inputs
            .partition_point(|p| p.payment_date <= date.max(paid_through));
        let end = self
            .suffix_min_coupon_start
            .partition_point(|&start| start <= date);
        first..end.max(first)
    }
}

pub(super) fn active_periods(
    inputs: &[PeriodInputs],
    date: Date,
) -> impl Iterator<Item = &PeriodInputs> {
    inputs
        .iter()
        .filter(move |p| date < p.payment_date && p.first_relevant_date <= date)
}
