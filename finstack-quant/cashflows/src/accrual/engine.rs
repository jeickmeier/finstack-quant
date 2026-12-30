//! Accrual engine implementation.

use crate::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::{CashFlow, CashFlowAccrual};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext, calendar_by_id_strict};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;

/// Maximum accepted `days_before_coupon` for an [`ExCouponRule`].
///
/// Real-world ex-coupon periods are a handful of days (six business days
/// from the first ex-dividend settlement to payment for UK gilts); anything beyond a full year (366 days) is treated as a
/// configuration error rather than silently producing an ex-date before the
/// coupon period even starts.
const MAX_EX_COUPON_DAYS: u32 = 366;

/// Ex-coupon rule applied to coupon flows.
///
/// Settlement on or after the ex-coupon date and strictly before the coupon
/// payment date trades ex-coupon. Product terms resolve the first ex-date.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExCouponRule {
    /// Number of days from the first ex-dividend settlement date to payment.
    ///
    /// Values greater than 366 are rejected by [`ExCouponRule::ex_date`].
    pub days_before_coupon: u32,
    /// Optional calendar ID for business day calculation.
    ///
    /// - `Some(id)`: Subtract N business days from payment date.
    /// - `None`: Subtract N calendar days from payment date.
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
}

impl ExCouponRule {
    /// Ex-coupon date for a coupon paid on `payment_date`.
    ///
    /// Settlement on or after this date and strictly before payment trades
    /// ex-coupon, so the seller keeps the coupon and accrued interest is the
    /// rebate of the remaining accrual period.
    ///
    /// # Errors
    ///
    /// Returns an error when:
    ///
    /// - `days_before_coupon` exceeds 366 (a configuration error — see
    ///   `MAX_EX_COUPON_DAYS`)
    /// - `calendar_id` is set but cannot be resolved
    /// - the calculated ex-date is outside the supported date range
    ///
    /// # Arguments
    ///
    /// * `payment_date` - Coupon payment date from which the first-ex
    ///   offset is counted backward (`days_before_coupon` business or
    ///   calendar days, depending on whether `calendar_id` is set).
    pub fn ex_date(&self, payment_date: Date) -> finstack_quant_core::Result<Date> {
        if self.days_before_coupon > MAX_EX_COUPON_DAYS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ExCouponRule: days_before_coupon {} exceeds the maximum of {} days",
                self.days_before_coupon, MAX_EX_COUPON_DAYS
            )));
        }
        let days = i32::try_from(self.days_before_coupon).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "ExCouponRule: days_before_coupon {} does not fit in i32",
                self.days_before_coupon
            ))
        })?;
        if let Some(cal_id) = &self.calendar_id {
            payment_date.add_business_days(-days, calendar_by_id_strict(cal_id)?)
        } else {
            payment_date
                .checked_sub(time::Duration::days(i64::from(days)))
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "coupon ex-date falls outside the supported date range".into(),
                    )
                })
        }
    }

    /// Whether settlement forfeits the imminent coupon.
    ///
    /// # Arguments
    ///
    /// * `payment_date` - Coupon payment date used to calculate its first ex-date.
    /// * `settlement_date` - Date on which ownership transfers; trades ex-coupon
    ///   when on or after the ex-coupon date and strictly before payment.
    ///   Trade dates must first be converted to settlement.
    ///
    /// # Errors
    ///
    /// Propagates invalid offset, unsupported date-range, and unknown-calendar
    /// errors from [`Self::ex_date`].
    pub fn is_ex_coupon(
        &self,
        payment_date: Date,
        settlement_date: Date,
    ) -> finstack_quant_core::Result<bool> {
        let ex_date = self.ex_date(payment_date)?;
        Ok(ex_date <= settlement_date && settlement_date < payment_date)
    }
}

/// Settlement entitlement for cash-only linear quotation.
/// Each coupon carries its own day-count context, including its ICMA frequency.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccrualConfig {
    /// Optional ex-coupon rule applied to coupon dates.
    pub ex_coupon: Option<ExCouponRule>,
}

/// Compute accrued interest as a scalar amount from a cashflow schedule.
///
/// Returns [`Money`] in the homogeneous currency of the selected coupon flows
/// (falling back to `schedule.notional.initial.currency()` when no selected
/// coupon flows exist).
///
/// # Arguments
///
/// * `schedule` - Canonical cashflow schedule containing coupon, PIK, and
///   notional flows.
/// * `as_of` - Accrual snapshot date. Interest earns through accrual end and
///   remains accrued until payment (exclusive), subject to ex-coupon entitlement.
/// * `cfg` - Ex-coupon settlement terms.
///
/// # Returns
///
/// Accrued interest as [`Money`] in the schedule's coupon currency. Returns zero
/// when the schedule has no coupon periods or the `as_of` date is outside all
/// accrual-start-to-payment windows. When `as_of` falls inside an active
/// ex-coupon window the accrued interest is **negative** (the seller keeps
/// the coupon; the buyer is compensated for the remaining stub). An ex-date
/// before the coupon starts detaches the whole coupon from that date.
///
/// # Errors
///
/// Returns an error if:
///
/// - cash coupon flows mix currencies
/// - a cash coupon lacks its contractual accrual dates or its day-count calculation fails
/// - an unpaid coupon's ex-date cannot be determined from the configured rule
/// - the exact net cash for a coupon cannot be represented as Money
/// - the accrued-interest formula or accumulated result is non-finite
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::builder::CashFlowSchedule;
/// use finstack_quant_cashflows::accrual::{accrued_interest_amount, AccrualConfig};
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::money::Money;
///
/// fn accrued_as_of(
///     schedule: &CashFlowSchedule,
///     as_of: Date,
/// ) -> finstack_quant_core::Result<Money> {
///     accrued_interest_amount(
///         schedule,
///         as_of,
///         &AccrualConfig::default(),
///     )
/// }
/// ```
pub fn accrued_interest_amount(
    schedule: &CashFlowSchedule,
    as_of: Date,
    cfg: &AccrualConfig,
) -> finstack_quant_core::Result<Money> {
    let mut active = Vec::new();
    let mut detachment = Detachment::new(cfg, as_of);
    let currency = visit_coupons(schedule, |flow, original, accrual_factor| {
        let payment_date = flow.get_date();
        if as_of < payment_date
            && (original.get_start() <= as_of || detachment.applies(payment_date)?)
        {
            merge_coupon(&mut active, flow, original, accrual_factor);
        }
        Ok(())
    })?;

    let mut accrued = NeumaierAccumulator::default();
    for group in &active {
        if let Some(inputs) = group.net()? {
            accrued.add(inputs.accrue(inputs.elapsed(as_of, cfg)?)?)?;
        }
    }
    finalize_accrued_money(&accrued, currency)
}

/// Precomputed accrual state for repeated [`Self::accrued_at`] queries.
///
/// Builds the original cash coupon periods once for a
/// `(schedule, config)` pair. Prefer this over [`accrued_interest_amount`] when
/// accruing the same schedule on many dates.
#[derive(Debug, Clone)]
pub struct AccrualIndex {
    /// Per-period accrual inputs; empty when the schedule has no coupon periods.
    pub(super) period_inputs: Vec<PeriodInputs>,
    /// Monotone suffix minima of whole-coupon starts, in period input order.
    pub(super) suffix_min_coupon_start: Vec<Date>,
    /// Currency of the indexed coupon flows (or schedule notional when empty).
    pub(super) currency: Currency,
    /// Configuration captured at build time; every query reuses it.
    pub(super) cfg: AccrualConfig,
}

impl AccrualIndex {
    /// Build reusable accrual state for `schedule` under `cfg`.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Canonical cashflow schedule containing coupon, PIK, and
    ///   notional flows.
    /// * `cfg` - Ex-coupon settlement terms bound into the
    ///   index. Build a separate index to accrue under a different config.
    ///
    /// # Errors
    ///
    /// Returns an error if the schedule fails validation, mixes currencies
    /// across selected coupon flows, the exact net cash for a coupon cannot be
    /// represented as Money, or a required day-count calculation fails.
    pub fn build(
        schedule: &CashFlowSchedule,
        cfg: &AccrualConfig,
    ) -> finstack_quant_core::Result<Self> {
        let mut coupons = Vec::new();
        let currency = visit_coupons(schedule, |flow, original, accrual_factor| {
            merge_coupon(&mut coupons, flow, original, accrual_factor);
            Ok(())
        })?;
        let period_inputs = coupons
            .iter()
            .filter_map(|group| group.net().transpose())
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let suffix_min_coupon_start = build_suffix_min_coupon_start(&period_inputs);

        Ok(Self {
            period_inputs,
            suffix_min_coupon_start,
            currency,
            cfg: cfg.clone(),
        })
    }

    /// Currency of the accrued interest returned by [`Self::accrued_at`].
    #[must_use]
    pub const fn get_currency(&self) -> Currency {
        self.currency
    }

    /// Accrued interest as of `as_of` using the prebuilt periods.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Accrual snapshot date. Interest earns through accrual end and
    ///   remains accrued until payment (exclusive), subject to ex-coupon entitlement.
    ///
    /// # Returns
    ///
    /// Accrued interest as [`Money`] in [`Self::get_currency`]. Negative inside an
    /// active ex-coupon window (the seller keeps the coupon; the buyer is
    /// compensated for the remaining stub). An ex-date before the coupon
    /// starts detaches the whole coupon from that date.
    ///
    /// # Errors
    ///
    /// Returns an error if a day-count calculation fails, an unpaid coupon's
    /// ex-date cannot be determined from the configured rule, or the accrued
    /// result is non-finite.
    pub fn accrued_at(&self, as_of: Date) -> finstack_quant_core::Result<Money> {
        self.accrued_after_payments(as_of, as_of)
    }

    /// Accrued interest excluding coupons already paid outside exercise.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Date through which remaining coupons earn interest under
    ///   the indexed day-count and ex-coupon conventions.
    /// * `paid_through` - Inclusive payment date of the last coupon already
    ///   booked. Payments on or before `as_of` are always excluded.
    ///
    /// # Errors
    ///
    /// Returns the same day-count, calendar or amount errors as [`Self::accrued_at`].
    pub fn accrued_after_payments(
        &self,
        as_of: Date,
        paid_through: Date,
    ) -> finstack_quant_core::Result<Money> {
        let started = self.candidate_range(as_of, paid_through);
        let unpaid = self.period_inputs.get(started.start..).unwrap_or_default();

        let mut accrued = NeumaierAccumulator::default();
        for (inputs, elapsed_yf) in active_periods(unpaid, started.len(), as_of, &self.cfg)? {
            accrued.add(inputs.accrue(elapsed_yf)?)?;
        }
        finalize_accrued_money(&accrued, self.currency)
    }

    /// Contiguous unpaid rows holding every coupon that has started.
    pub(super) fn candidate_range(
        &self,
        as_of: Date,
        paid_through: Date,
    ) -> std::ops::Range<usize> {
        // Payment dates retain schedule order. Suffix minima bound future
        // whole coupons without assuming that individual segment starts are sorted.
        let first = self
            .period_inputs
            .partition_point(|inputs| inputs.payment_date <= as_of.max(paid_through));
        let Some(&min_start) = self.suffix_min_coupon_start.get(first) else {
            return first..first;
        };
        if min_start > as_of {
            return first..first;
        }
        let upper = match self.suffix_min_coupon_start.get(first + 1) {
            Some(&next_start) if next_start <= as_of => {
                let tail_len = self
                    .suffix_min_coupon_start
                    .get(first + 2..)
                    .map_or(0, |tail| tail.partition_point(|&start| start <= as_of));
                (first + 2 + tail_len).min(self.period_inputs.len())
            }
            _ => (first + 1).min(self.period_inputs.len()),
        };
        first..upper
    }
}

/// One netted cash coupon on its original accrual clock.
#[derive(Debug, Clone)]
pub(super) struct PeriodInputs {
    pub(super) accrual: CashFlowAccrual,
    pub(super) payment_date: Date,
    pub(super) coupon_total: f64,
    pub(super) total_yf: f64,
}

impl PeriodInputs {
    /// Year fraction earned by `as_of`, negative once the coupon has detached.
    fn elapsed(&self, as_of: Date, cfg: &AccrualConfig) -> finstack_quant_core::Result<f64> {
        let is_ex_coupon = match &cfg.ex_coupon {
            Some(rule) => rule.ex_date(self.payment_date)? <= as_of,
            None => false,
        };
        let end = self.accrual.get_end();
        let context = self.accrual.day_count_context()?;
        let elapsed_end = as_of.clamp(self.accrual.get_start(), end);
        let raw = self.fraction_to(elapsed_end, context)?;
        let total = if elapsed_end == end {
            raw
        } else {
            self.fraction_to(end, context)?
        };
        let raw = raw.max(0.0);
        let elapsed = if total.is_finite() && total > 0.0 {
            self.total_yf * raw / total
        } else {
            raw
        }
        .clamp(0.0, self.total_yf);
        Ok(if is_ex_coupon {
            (elapsed - self.total_yf).min(0.0)
        } else {
            elapsed
        })
    }

    /// Contractual year fraction from the coupon's start to `end`.
    fn fraction_to(
        &self,
        end: Date,
        context: DayCountContext<'_>,
    ) -> finstack_quant_core::Result<f64> {
        let (start, full_end) = (self.accrual.get_start(), self.accrual.get_end());
        if !self.accrual.get_nominal_dates().is_empty() {
            return if end == start {
                Ok(0.0)
            } else {
                self.accrual.subperiod(start, end)?.year_fraction()
            };
        }
        // ACT/365L uses the original coupon, including for a balance segment.
        // ICMA's nominal dates come only from the supplied context.
        let full_period = if self.accrual.get_day_count() == DayCount::Act365L {
            context.coupon_period.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "ACT/365L accrual requires the full coupon period".into(),
                )
            })?
        } else {
            (start, full_end)
        };
        crate::builder::periods::contractual_accrual(
            self.accrual.get_day_count(),
            full_period,
            start,
            end,
            context,
        )
    }

    /// Allocate the whole cash coupon linearly on its original accrual clock.
    pub(super) fn accrue(&self, elapsed_yf: f64) -> finstack_quant_core::Result<f64> {
        if self.total_yf <= 0.0 {
            return Ok(0.0);
        }
        let accrued = self.coupon_total * (elapsed_yf / self.total_yf);
        if !accrued.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual: non-finite accrued interest for period ending {}",
                self.accrual.get_end()
            )));
        }
        Ok(accrued)
    }
}

/// Validate all coupons, even those outside the direct query's active window.
/// A currency mismatch anywhere takes precedence over the first accrual error.
fn visit_coupons<'a>(
    schedule: &'a CashFlowSchedule,
    mut visit: impl FnMut(&'a CashFlow, &'a CashFlowAccrual, f64) -> finstack_quant_core::Result<()>,
) -> finstack_quant_core::Result<Currency> {
    schedule.validate()?;
    let mut currency = None;
    let mut result = Ok(());
    for flow in schedule.get_flows() {
        if !flow.get_kind().is_coupon() {
            continue;
        }
        let actual = flow.get_amount().currency();
        let expected = *currency.get_or_insert(actual);
        if actual != expected {
            return Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual });
        }
        if result.is_ok() {
            result =
                coupon_accrual(flow).and_then(|(original, factor)| visit(flow, original, factor));
        }
    }
    result?;
    Ok(currency.unwrap_or_else(|| schedule.notional.initial.currency()))
}

fn coupon_accrual(flow: &CashFlow) -> finstack_quant_core::Result<(&CashFlowAccrual, f64)> {
    let component = flow.get_accrual().as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "cash coupon paid {} requires its contractual accrual period for quotation",
            flow.get_date()
        ))
    })?;
    match component.get_coupon_period() {
        Some(parent) => Ok((parent, parent.year_fraction()?)),
        None => Ok((component, flow.get_accrual_factor())),
    }
}

struct CouponGroup<'a> {
    original: &'a CashFlowAccrual,
    payment_date: Date,
    amounts: Vec<Money>,
    accrual_factor: f64,
}

impl CouponGroup<'_> {
    // Full-precision coupons can need more digits than Decimal holds. Sum the
    // whole group exactly and round once, before converting to f64 or resolving
    // any calendar.
    fn net(&self) -> finstack_quant_core::Result<Option<PeriodInputs>> {
        let Some(first) = self.amounts.first().filter(|_| self.accrual_factor != 0.0) else {
            return Ok(None);
        };
        let cash = Money::zero(first.currency()).checked_sum(self.amounts.iter().copied())?;
        Ok((!cash.amount_decimal().is_zero()).then(|| PeriodInputs {
            accrual: self.original.clone(),
            payment_date: self.payment_date,
            coupon_total: cash.amount(),
            total_yf: self.accrual_factor,
        }))
    }
}

/// Add one row to its coupon. Rows arrive in payment-date order.
fn merge_coupon<'a>(
    groups: &mut Vec<CouponGroup<'a>>,
    flow: &CashFlow,
    original: &'a CashFlowAccrual,
    accrual_factor: f64,
) {
    let payment_date = flow.get_date();
    let same_coupon = groups
        .iter_mut()
        .rev()
        .take_while(|group| group.payment_date == payment_date)
        .find(|group| {
            group.accrual_factor.total_cmp(&accrual_factor).is_eq() && group.original == original
        });
    if let Some(group) = same_coupon {
        group.amounts.push(flow.get_amount());
    } else {
        groups.push(CouponGroup {
            original,
            payment_date,
            amounts: vec![flow.get_amount()],
            accrual_factor,
        });
    }
}

/// Build monotone suffix minima of coupon starts in period input order.
fn build_suffix_min_coupon_start(period_inputs: &[PeriodInputs]) -> Vec<Date> {
    let Some(last) = period_inputs.last() else {
        return Vec::new();
    };
    let mut running = last.accrual.get_start();
    let mut suffix_min = vec![running; period_inputs.len()];
    for (slot, inputs) in suffix_min.iter_mut().zip(period_inputs).rev() {
        running = running.min(inputs.accrual.get_start());
        *slot = running;
    }
    suffix_min
}

/// Finds future coupons already detached on a settlement date. Coupons are
/// tested in payment order, so the first attached payment settles all later ones.
struct Detachment<'a> {
    rule: Option<&'a ExCouponRule>,
    as_of: Date,
    attached_from: Option<Date>,
}

impl<'a> Detachment<'a> {
    fn new(cfg: &'a AccrualConfig, as_of: Date) -> Self {
        Self {
            rule: cfg.ex_coupon.as_ref(),
            as_of,
            attached_from: None,
        }
    }

    fn applies(&mut self, payment_date: Date) -> finstack_quant_core::Result<bool> {
        let Some(rule) = self.rule else {
            return Ok(false);
        };
        if self.attached_from.is_some_and(|from| payment_date >= from) {
            return Ok(false);
        }
        let detached = rule.ex_date(payment_date)? <= self.as_of;
        if !detached {
            self.attached_from = Some(payment_date);
        }
        Ok(detached)
    }
}

/// Coupons accruing on `as_of` with their elapsed year fractions, in source order.
///
/// `periods` are in payment order and every coupon that has started lies in
/// the first `started_len` rows; later rows matter only while they are detached.
pub(super) fn active_periods<'a>(
    periods: &'a [PeriodInputs],
    started_len: usize,
    as_of: Date,
    cfg: &AccrualConfig,
) -> finstack_quant_core::Result<Vec<(&'a PeriodInputs, f64)>> {
    let mut active = Vec::new();
    let mut detachment = Detachment::new(cfg, as_of);
    for (row, inputs) in periods.iter().enumerate() {
        if as_of >= inputs.payment_date {
            continue;
        }
        if inputs.accrual.get_start() > as_of && !detachment.applies(inputs.payment_date)? {
            if row >= started_len {
                break;
            }
            continue;
        }
        active.push((inputs, inputs.elapsed(as_of, cfg)?));
    }
    Ok(active)
}

fn finalize_accrued_money(
    accrued: &NeumaierAccumulator,
    currency: Currency,
) -> finstack_quant_core::Result<Money> {
    let total = accrued.get_total()?;
    if total == 0.0 {
        return Ok(Money::zero(currency));
    }
    Money::from_model_value(total, currency)
}
