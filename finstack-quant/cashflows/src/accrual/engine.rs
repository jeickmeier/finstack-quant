//! Accrual engine implementation.

use crate::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::{CashFlow, CashFlowAccrual};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use smallvec::SmallVec;
use std::sync::Arc;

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
        self.ex_date_with_cached_cal(payment_date, &mut None)
    }

    // Overlapping coupons in the same query share the rule's calendar.
    fn ex_date_with_cached_cal(
        &self,
        payment_date: Date,
        cached_cal: &mut Option<&'static dyn HolidayCalendar>,
    ) -> finstack_quant_core::Result<Date> {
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
            let cal = if let Some(cal) = *cached_cal {
                cal
            } else {
                let resolved = calendar_by_id_strict(cal_id)?;
                *cached_cal = Some(resolved);
                resolved
            };
            Ok(payment_date.add_business_days(-days, cal)?)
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
    let mut active = CouponGroups::new();
    let mut detachment = Detachment::new(cfg, as_of);
    let currency = visit_coupons(schedule, |_, flow, original, accrual_factor| {
        let payment_date = flow.get_date();
        if as_of < payment_date
            && (original.get_start() <= as_of || detachment.applies(payment_date)?)
        {
            merge_coupon(&mut active, flow, original, accrual_factor);
        }
        Ok(())
    })?;

    let mut accrued = NeumaierAccumulator::default();
    let mut cached_ex_cal = None;
    for group in &active {
        let Some(cash) = group.net_cash()? else {
            continue;
        };
        let original = group.original;
        let start = original.get_start();
        let end = original.get_end();
        let context = original.get_context();
        let eval = PeriodEvalRef {
            multi_period: (!original.get_nominal_dates().is_empty()).then_some(original),
            bus_basis: context.get_bus_basis(),
            frequency: context.get_frequency(),
            payment_date: group.payment_date,
            calendar: match context.get_calendar_id() {
                Some(id) => PeriodCalendarRef::Raw(id),
                None => PeriodCalendarRef::None,
            },
            coupon_period: context.get_coupon_period().or(Some((start, end))),
            end_is_termination_date: context.get_end_is_termination_date(),
            start,
            end,
            day_count: original.get_day_count(),
            total_yf: group.accrual_factor,
        };
        let elapsed_yf = compute_period_elapsed(&eval, as_of, cfg, &mut cached_ex_cal)?;
        accrued.add(compute_period_accrual(
            cash.amount(),
            eval.total_yf,
            eval.end,
            elapsed_yf,
        )?)?;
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
        let mut period_inputs = Vec::new();
        let mut cal_cache = BuildCalendarCache::default();
        let mut dec_cache = DecimalF64Cache::default();
        let mut pending = CouponGroups::new();

        // A validated schedule has contiguous payment dates. Flush each date
        // only once all of its segments have been combined.
        let currency = visit_coupons(schedule, |idx, flow, original, accrual_factor| {
            let payment_date = flow.get_date();
            if pending
                .last()
                .is_some_and(|g| g.payment_date != payment_date)
            {
                if period_inputs.capacity() == 0 {
                    period_inputs.reserve(schedule.get_flows().len() - idx + 1);
                }
                for group in pending.drain(..) {
                    push_period_input(group, &mut period_inputs, &mut cal_cache, &mut dec_cache)?;
                }
            }
            merge_coupon(&mut pending, flow, original, accrual_factor);
            Ok(())
        })?;

        if period_inputs.capacity() == 0 {
            period_inputs.reserve(pending.len());
        }
        for group in pending {
            push_period_input(group, &mut period_inputs, &mut cal_cache, &mut dec_cache)?;
        }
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
        visit_active_periods_and_elapsed(
            unpaid,
            started.len(),
            as_of,
            &self.cfg,
            |inputs, elapsed_yf| accrued.add(accrue_in_period(inputs, elapsed_yf)?),
        )?;
        finalize_accrued_money(&accrued, self.currency)
    }

    /// Contiguous unpaid rows holding every coupon that has started.
    #[inline]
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

/// Cached calendar representation for [`PeriodInputs::calendar_id`].
///
/// - Canonical built-in calendars (`"weekends_only"`, `"usny"`, `"gblo"`, etc.)
///   store only `&'static dyn HolidayCalendar` (zero heap allocation, zero drop
///   cost, zero query-time registry lookup, exact ID via `metadata()`).
/// - Non-canonical or joint valid calendars (`"USNY"`, `"nyse+gblo"`) cache the
///   resolved `&'static dyn HolidayCalendar` alongside the exact original ID.
/// - Unknown or malformed calendar IDs are deferred lazily in `DeferredInvalid`
///   so [`AccrualIndex::build`] succeeds and active queries emit the exact
///   `calendar_by_id_strict` error with fuzzy suggestions.
#[derive(Clone)]
pub(super) struct CalendarSlot(CalendarSlotRepr);

#[derive(Clone)]
enum CalendarSlotRepr {
    Canonical(&'static dyn HolidayCalendar),
    Other(Arc<OtherCalendar>),
}

enum OtherCalendar {
    Resolved {
        id: Box<str>,
        cal: &'static dyn HolidayCalendar,
    },
    DeferredInvalid(Box<str>),
}

impl CalendarSlot {
    fn from_raw(raw_id: &str) -> Self {
        let repr = match calendar_by_id_strict(raw_id) {
            Ok(cal) => {
                if cal.metadata().is_some_and(|meta| meta.id == raw_id) {
                    CalendarSlotRepr::Canonical(cal)
                } else {
                    CalendarSlotRepr::Other(Arc::new(OtherCalendar::Resolved {
                        id: Box::from(raw_id),
                        cal,
                    }))
                }
            }
            Err(_) => {
                CalendarSlotRepr::Other(Arc::new(OtherCalendar::DeferredInvalid(Box::from(raw_id))))
            }
        };
        Self(repr)
    }

    pub(super) fn as_str(&self) -> &str {
        match &self.0 {
            CalendarSlotRepr::Canonical(cal) => cal.metadata().map_or("", |meta| meta.id),
            CalendarSlotRepr::Other(other) => match other.as_ref() {
                OtherCalendar::Resolved { id, .. } | OtherCalendar::DeferredInvalid(id) => id,
            },
        }
    }

    #[inline]
    fn resolve(&self) -> finstack_quant_core::Result<&'static dyn HolidayCalendar> {
        match &self.0 {
            CalendarSlotRepr::Canonical(cal) => Ok(*cal),
            CalendarSlotRepr::Other(other) => match other.as_ref() {
                OtherCalendar::Resolved { cal, .. } => Ok(*cal),
                OtherCalendar::DeferredInvalid(id) => calendar_by_id_strict(id),
            },
        }
    }
}

impl std::fmt::Debug for CalendarSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// Inputs required to apply the accrual formula for a single period.
#[derive(Debug, Clone)]
pub(super) struct PeriodInputs {
    pub(super) multi_period: Option<Box<CashFlowAccrual>>,
    pub(super) bus_basis: Option<u16>,
    pub(super) frequency: Option<Tenor>,
    pub(super) payment_date: Date,
    pub(super) calendar_id: Option<CalendarSlot>,
    pub(super) coupon_period: Option<(Date, Date)>,
    pub(super) end_is_termination_date: Option<bool>,
    pub(super) start: Date,
    pub(super) end: Date,
    pub(super) day_count: DayCount,
    pub(super) coupon_total: f64,
    pub(super) total_yf: f64,
}

/// One-slot stack cache for repeated coupon calendar IDs during index build.
#[derive(Default)]
struct BuildCalendarCache<'a> {
    last_id: Option<&'a str>,
    last_slot: Option<CalendarSlot>,
}

impl<'a> BuildCalendarCache<'a> {
    #[inline]
    fn resolve(&mut self, raw_id: &'a str) -> CalendarSlot {
        if let (Some(prev_id), Some(prev_slot)) = (self.last_id, &self.last_slot)
            && prev_id == raw_id
        {
            return prev_slot.clone();
        }
        let slot = CalendarSlot::from_raw(raw_id);
        self.last_id = Some(raw_id);
        self.last_slot = Some(slot.clone());
        slot
    }
}

const DECIMAL_CACHE_SLOTS: usize = 8;

/// Small exact-bit stack cache avoiding repeated slow `Decimal -> f64` parses
/// on recurring fixed coupon amounts during [`AccrualIndex::build`].
struct DecimalF64Cache {
    keys: [u128; DECIMAL_CACHE_SLOTS],
    values: [f64; DECIMAL_CACHE_SLOTS],
    len: usize,
    next_evict: usize,
}

impl Default for DecimalF64Cache {
    fn default() -> Self {
        Self {
            keys: [0; DECIMAL_CACHE_SLOTS],
            values: [0.0; DECIMAL_CACHE_SLOTS],
            len: 0,
            next_evict: 0,
        }
    }
}

impl DecimalF64Cache {
    #[inline]
    fn money_to_f64(&mut self, money: Money) -> f64 {
        let dec = money.amount_decimal();
        // Bypass cache when `Money::amount()` hits core's Clinger fast path.
        if dec.is_zero() || (dec.scale() <= 22 && dec.mantissa().unsigned_abs() <= (1_u128 << 53)) {
            return money.amount();
        }
        let key = u128::from_ne_bytes(dec.serialize());
        if let Some(used_keys) = self.keys.get(..self.len) {
            for (idx, &cached_key) in used_keys.iter().enumerate() {
                if cached_key == key
                    && let Some(&val) = self.values.get(idx)
                {
                    return val;
                }
            }
        }
        let value = money.amount();
        let slot = if self.len < DECIMAL_CACHE_SLOTS {
            let s = self.len;
            self.len += 1;
            s
        } else {
            let s = self.next_evict;
            self.next_evict = (s + 1) % DECIMAL_CACHE_SLOTS;
            s
        };
        if let (Some(k_slot), Some(v_slot)) = (self.keys.get_mut(slot), self.values.get_mut(slot)) {
            *k_slot = key;
            *v_slot = value;
        }
        value
    }
}

/// Validate all coupons, even those outside the direct query's active window.
/// A currency mismatch anywhere takes precedence over the first accrual error.
fn visit_coupons<'a>(
    schedule: &'a CashFlowSchedule,
    mut visit: impl FnMut(
        usize,
        &'a CashFlow,
        &'a CashFlowAccrual,
        f64,
    ) -> finstack_quant_core::Result<()>,
) -> finstack_quant_core::Result<Currency> {
    schedule.validate()?;
    let mut currency = None;
    let mut result = Ok(());
    for (idx, flow) in schedule.get_flows().iter().enumerate() {
        if !flow.get_kind().is_coupon() {
            continue;
        }
        let actual = flow.get_amount().currency();
        let expected = *currency.get_or_insert(actual);
        if actual != expected {
            return Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual });
        }
        if result.is_ok() {
            result = coupon_accrual(flow)
                .and_then(|(original, factor)| visit(idx, flow, original, factor));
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
    first: Money,
    additional: Vec<Money>,
    accrual_factor: f64,
}

impl CouponGroup<'_> {
    // Full-precision coupons can need more digits than Decimal holds. Sum the
    // whole group exactly and round once, before converting to f64 or resolving
    // any calendar.
    fn net_cash(&self) -> finstack_quant_core::Result<Option<Money>> {
        if self.accrual_factor == 0.0 {
            return Ok(None);
        }
        let net = self.first.checked_sum(self.additional.iter().copied())?;
        Ok((!net.amount_decimal().is_zero()).then_some(net))
    }
}

// Keep the common case inline for both the active window and a single payment date.
type CouponGroups<'a> = SmallVec<[CouponGroup<'a>; 4]>;

fn merge_coupon<'a>(
    groups: &mut CouponGroups<'a>,
    flow: &CashFlow,
    original: &'a CashFlowAccrual,
    accrual_factor: f64,
) {
    let payment_date = flow.get_date();
    for group in groups.iter_mut().rev() {
        if group.payment_date != payment_date {
            break;
        }
        if group.accrual_factor.total_cmp(&accrual_factor).is_eq()
            && (std::ptr::eq(group.original, original) || group.original == original)
        {
            group.additional.push(flow.get_amount());
            return;
        }
    }
    groups.push(CouponGroup {
        original,
        payment_date,
        first: flow.get_amount(),
        additional: Vec::new(),
        accrual_factor,
    });
}

/// Validate and append one finalized coupon period to `out`.
fn push_period_input<'a>(
    group: CouponGroup<'a>,
    out: &mut Vec<PeriodInputs>,
    cal_cache: &mut BuildCalendarCache<'a>,
    dec_cache: &mut DecimalF64Cache,
) -> finstack_quant_core::Result<()> {
    let Some(cash) = group.net_cash()? else {
        return Ok(());
    };
    let original = group.original;
    let start = original.get_start();
    let end = original.get_end();
    let context = original.get_context();
    out.push(PeriodInputs {
        multi_period: (!original.get_nominal_dates().is_empty())
            .then(|| Box::new(original.clone())),
        frequency: context.get_frequency(),
        bus_basis: context.get_bus_basis(),
        payment_date: group.payment_date,
        calendar_id: context.get_calendar_id().map(|id| cal_cache.resolve(id)),
        coupon_period: context.get_coupon_period().or(Some((start, end))),
        end_is_termination_date: context.get_end_is_termination_date(),
        start,
        end,
        day_count: original.get_day_count(),
        coupon_total: dec_cache.money_to_f64(cash),
        total_yf: group.accrual_factor,
    });
    Ok(())
}

/// Build monotone suffix minima of coupon starts in period input order.
fn build_suffix_min_coupon_start(period_inputs: &[PeriodInputs]) -> Vec<Date> {
    let Some(last) = period_inputs.last() else {
        return Vec::new();
    };
    let mut suffix_min = vec![last.start; period_inputs.len()];
    let mut running = last.start;
    for (slot, inputs) in suffix_min.iter_mut().zip(period_inputs.iter()).rev() {
        if inputs.start < running {
            running = inputs.start;
        }
        *slot = running;
    }
    suffix_min
}

#[derive(Clone, Copy)]
enum PeriodCalendarRef<'a> {
    None,
    Slot(&'a CalendarSlot),
    Raw(&'a str),
}

impl PeriodCalendarRef<'_> {
    #[inline]
    fn resolve(self) -> finstack_quant_core::Result<Option<&'static dyn HolidayCalendar>> {
        match self {
            Self::None => Ok(None),
            Self::Slot(slot) => slot.resolve().map(Some),
            Self::Raw(id) => calendar_by_id_strict(id).map(Some),
        }
    }
}

/// Borrowed view of a single period evaluated by both indexed and direct paths.
struct PeriodEvalRef<'a> {
    multi_period: Option<&'a CashFlowAccrual>,
    bus_basis: Option<u16>,
    frequency: Option<Tenor>,
    payment_date: Date,
    calendar: PeriodCalendarRef<'a>,
    coupon_period: Option<(Date, Date)>,
    end_is_termination_date: Option<bool>,
    start: Date,
    end: Date,
    day_count: DayCount,
    total_yf: f64,
}

impl<'a> PeriodEvalRef<'a> {
    #[inline]
    fn from_inputs(inputs: &'a PeriodInputs) -> Self {
        Self {
            multi_period: inputs.multi_period.as_deref(),
            bus_basis: inputs.bus_basis,
            frequency: inputs.frequency,
            payment_date: inputs.payment_date,
            calendar: match inputs.calendar_id.as_ref() {
                Some(slot) => PeriodCalendarRef::Slot(slot),
                None => PeriodCalendarRef::None,
            },
            coupon_period: inputs.coupon_period,
            end_is_termination_date: inputs.end_is_termination_date,
            start: inputs.start,
            end: inputs.end,
            day_count: inputs.day_count,
            total_yf: inputs.total_yf,
        }
    }
}

#[inline]
fn act365l_full_period(eval: &PeriodEvalRef<'_>) -> (Date, Date) {
    if eval.day_count == DayCount::Act365L {
        if let Some((cp_start, cp_end)) = eval.coupon_period {
            (eval.start.min(cp_start), eval.end.max(cp_end))
        } else {
            (eval.start, eval.end)
        }
    } else {
        (eval.start, eval.end)
    }
}

#[inline]
fn evaluate_period_fractions(
    eval: &PeriodEvalRef<'_>,
    elapsed_end: Date,
    day_count_context: DayCountContext<'static>,
) -> finstack_quant_core::Result<(f64, f64)> {
    let start = eval.start;
    let end = eval.end;

    if let Some(accrual) = eval.multi_period {
        let raw_elapsed = if elapsed_end == start {
            0.0
        } else {
            accrual.subperiod(start, elapsed_end)?.year_fraction()?
        };
        let dc_elapsed = raw_elapsed.max(0.0);
        let dc_total = if elapsed_end == end {
            raw_elapsed
        } else {
            accrual.subperiod(start, end)?.year_fraction()?
        };
        return Ok((dc_elapsed, dc_total));
    }

    match eval.day_count {
        DayCount::Act365F | DayCount::Act360 => {
            eval.day_count.validate_context(day_count_context)?;
            let denom = if eval.day_count == DayCount::Act365F {
                365.0
            } else {
                360.0
            };
            let start_jd = start.to_julian_day();
            let dc_elapsed = if elapsed_end == start {
                0.0
            } else {
                (f64::from(elapsed_end.to_julian_day() - start_jd) / denom).max(0.0)
            };
            let dc_total = if elapsed_end == end {
                dc_elapsed
            } else {
                (f64::from(end.to_julian_day() - start_jd) / denom).max(0.0)
            };
            Ok((dc_elapsed, dc_total))
        }
        DayCount::Thirty360
        | DayCount::Thirty360Isda
        | DayCount::ThirtyE360
        | DayCount::ThirtyE360Isda
        | DayCount::Thirty360It
        | DayCount::Nl365
        | DayCount::ActAct
        | DayCount::ActActAfb => {
            let ctx_elapsed = DayCountContext {
                end_is_termination_date: day_count_context
                    .end_is_termination_date
                    .map(|terminal| terminal && elapsed_end == end),
                ..day_count_context
            };
            let dc_elapsed = eval
                .day_count
                .year_fraction(start, elapsed_end, ctx_elapsed)?
                .max(0.0);
            let dc_total = if elapsed_end == end {
                dc_elapsed
            } else {
                eval.day_count
                    .year_fraction(start, end, day_count_context)?
                    .max(0.0)
            };
            Ok((dc_elapsed, dc_total))
        }
        DayCount::Bus252 => {
            // Evaluate `[start, elapsed_end)` directly on the happy path; on error,
            // check `[start, start)` first to preserve exact baseline coverage errors.
            let dc_elapsed =
                match eval
                    .day_count
                    .year_fraction(start, elapsed_end, day_count_context)
                {
                    Ok(v) => v.max(0.0),
                    Err(err) => {
                        if elapsed_end > start {
                            eval.day_count
                                .year_fraction(start, start, day_count_context)?;
                        }
                        return Err(err);
                    }
                };
            let dc_total = if elapsed_end == end {
                dc_elapsed
            } else {
                eval.day_count
                    .year_fraction(start, end, day_count_context)?
                    .max(0.0)
            };
            Ok((dc_elapsed, dc_total))
        }
        _ => {
            let full_period = act365l_full_period(eval);
            let raw_elapsed = crate::builder::periods::contractual_accrual(
                eval.day_count,
                full_period,
                start,
                elapsed_end,
                day_count_context,
            )?;
            let dc_elapsed = raw_elapsed.max(0.0);
            let dc_total = if elapsed_end == end {
                raw_elapsed
            } else {
                crate::builder::periods::contractual_accrual(
                    eval.day_count,
                    full_period,
                    start,
                    end,
                    day_count_context,
                )?
            };
            Ok((dc_elapsed, dc_total))
        }
    }
}

/// Compute elapsed (or negative ex-coupon) year fraction for one active period.
#[inline]
fn compute_period_elapsed(
    eval: &PeriodEvalRef<'_>,
    as_of: Date,
    cfg: &AccrualConfig,
    cached_ex_cal: &mut Option<&'static dyn HolidayCalendar>,
) -> finstack_quant_core::Result<f64> {
    let is_ex_coupon = if let Some(ref ex) = cfg.ex_coupon {
        ex.ex_date_with_cached_cal(eval.payment_date, cached_ex_cal)? <= as_of
    } else {
        false
    };

    let day_count_context = DayCountContext {
        calendar: eval.calendar.resolve()?,
        frequency: eval.frequency,
        coupon_period: eval.coupon_period,
        end_is_termination_date: eval.end_is_termination_date,
        bus_basis: eval.bus_basis,
    };

    let elapsed_end = as_of.clamp(eval.start, eval.end);
    let (dc_elapsed, dc_total) = evaluate_period_fractions(eval, elapsed_end, day_count_context)?;

    let elapsed = if dc_total.is_finite() && dc_total > 0.0 {
        eval.total_yf * dc_elapsed / dc_total
    } else {
        dc_elapsed
    };
    let elapsed = elapsed.clamp(0.0, eval.total_yf);

    if is_ex_coupon {
        Ok((elapsed - eval.total_yf).min(0.0))
    } else {
        Ok(elapsed)
    }
}

/// Finds future coupons already detached on a settlement date. Coupons are
/// tested in payment order, so the first attached payment settles all later ones.
struct Detachment<'a> {
    rule: Option<&'a ExCouponRule>,
    as_of: Date,
    attached_from: Option<Date>,
    calendar: Option<&'static dyn HolidayCalendar>,
}

impl<'a> Detachment<'a> {
    fn new(cfg: &'a AccrualConfig, as_of: Date) -> Self {
        Self {
            rule: cfg.ex_coupon.as_ref(),
            as_of,
            attached_from: None,
            calendar: None,
        }
    }

    fn applies(&mut self, payment_date: Date) -> finstack_quant_core::Result<bool> {
        let Some(rule) = self.rule else {
            return Ok(false);
        };
        if self.attached_from.is_some_and(|from| payment_date >= from) {
            return Ok(false);
        }
        let detached =
            rule.ex_date_with_cached_cal(payment_date, &mut self.calendar)? <= self.as_of;
        if !detached {
            self.attached_from = Some(payment_date);
        }
        Ok(detached)
    }
}

/// Zero-allocation visitor over active periods in exact source order.
///
/// `periods` are in payment order and every coupon that has started lies in
/// the first `started_len` rows; later rows matter only while they are detached.
#[inline]
fn visit_active_periods_and_elapsed<'a, F>(
    periods: &'a [PeriodInputs],
    started_len: usize,
    as_of: Date,
    cfg: &AccrualConfig,
    mut on_active: F,
) -> finstack_quant_core::Result<()>
where
    F: FnMut(&'a PeriodInputs, f64) -> finstack_quant_core::Result<()>,
{
    let mut cached_ex_cal: Option<&'static dyn HolidayCalendar> = None;
    let mut detachment = Detachment::new(cfg, as_of);
    for (row, inputs) in periods.iter().enumerate() {
        if as_of >= inputs.payment_date {
            continue;
        }
        if inputs.start > as_of && !detachment.applies(inputs.payment_date)? {
            if row >= started_len {
                break;
            }
            continue;
        }
        let eval = PeriodEvalRef::from_inputs(inputs);
        let elapsed = compute_period_elapsed(&eval, as_of, cfg, &mut cached_ex_cal)?;
        on_active(inputs, elapsed)?;
    }
    Ok(())
}

/// Locate the active period for `as_of` and compute elapsed year fraction.
#[cfg(test)]
pub(super) fn find_active_periods_and_elapsed<'a>(
    periods: &'a [PeriodInputs],
    as_of: Date,
    cfg: &AccrualConfig,
) -> finstack_quant_core::Result<Vec<(&'a PeriodInputs, f64)>> {
    let mut active = Vec::new();
    visit_active_periods_and_elapsed(periods, periods.len(), as_of, cfg, |inputs, elapsed| {
        active.push((inputs, elapsed));
        Ok(())
    })?;
    Ok(active)
}

#[inline]
fn compute_period_accrual(
    coupon_total: f64,
    total_yf: f64,
    end: Date,
    elapsed_yf: f64,
) -> finstack_quant_core::Result<f64> {
    if total_yf <= 0.0 {
        return Ok(0.0);
    }
    let accrued = coupon_total * (elapsed_yf / total_yf);
    if !accrued.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "accrual: non-finite accrued interest for period ending {end}"
        )));
    }
    Ok(accrued)
}

#[inline]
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

/// Allocate the whole cash coupon linearly on its original accrual clock.
pub(super) fn accrue_in_period(
    inputs: &PeriodInputs,
    elapsed_yf: f64,
) -> finstack_quant_core::Result<f64> {
    compute_period_accrual(inputs.coupon_total, inputs.total_yf, inputs.end, elapsed_yf)
}
