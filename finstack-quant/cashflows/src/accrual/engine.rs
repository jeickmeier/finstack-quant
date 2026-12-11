//! Accrual engine implementation.

use crate::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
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
            let cal = calendar_by_id_strict(cal_id)?;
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

/// Entitlement and reference-period inputs for cash-only linear quotation.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccrualConfig {
    /// Optional ex-coupon rule applied to coupon dates.
    pub ex_coupon: Option<ExCouponRule>,
    /// Coupon frequency used where the original context supplies none.
    ///
    /// If both frequency sources are absent, ACT/ACT ISMA returns
    /// [`InputError::MissingFrequencyForActActIsma`](finstack_quant_core::InputError::MissingFrequencyForActActIsma);
    /// Other day counts use their own contractual context.
    pub frequency: Option<Tenor>,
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
/// * `cfg` - Coupon frequency and ex-coupon terms.
///
/// # Returns
///
/// Accrued interest as [`Money`] in the schedule's coupon currency. Returns zero
/// when the schedule has no coupon periods or the `as_of` date is outside all
/// accrual-start-to-payment windows. When `as_of` falls inside an active
/// ex-coupon window the accrued interest is **negative** (the seller keeps
/// the coupon; the buyer is compensated for the remaining stub).
///
/// # Errors
///
/// Returns an error if:
///
/// - cash coupon flows mix currencies
/// - a cash coupon lacks its contractual accrual dates or its day-count calculation fails
/// - an ex-coupon calendar ID is configured but cannot be resolved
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
    // Priority 1: Schedule validation.
    schedule.validate()?;

    let mut selected_currency: Option<finstack_quant_core::currency::Currency> = None;
    let mut first_build_err: Option<finstack_quant_core::Error> = None;
    let mut active_groups = ActiveGroups::new();

    for flow in schedule.coupons() {
        // Priority 2: Currency homogeneity across ALL coupons (beats Priority 3).
        let actual = flow.get_amount().currency();
        if let Some(expected) = selected_currency {
            if actual != expected {
                return Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual });
            }
        } else {
            selected_currency = Some(actual);
        }

        // Once a Priority 3 error is recorded, keep scanning remaining coupons
        // strictly for Priority 2 currency mismatches.
        if first_build_err.is_some() {
            continue;
        }

        // Priority 3a: Every cash coupon requires its contractual accrual period.
        let Some(component) = flow.get_accrual().as_ref() else {
            first_build_err = Some(finstack_quant_core::Error::Validation(format!(
                "cash coupon paid {} requires its contractual accrual period for quotation",
                flow.get_date()
            )));
            continue;
        };

        let parent = component.get_coupon_period();
        let original = parent.unwrap_or(component);
        let payment_date = flow.get_date();
        let start = original.get_start();

        if start <= as_of && as_of < payment_date {
            // Active coupon flow: compute accrual factor (Priority 3b if segmented),
            // convert Decimal -> f64, and merge without cloning CashFlowAccrual.
            let accrual_factor = if parent.is_some() {
                match original.year_fraction() {
                    Ok(yf) => yf,
                    Err(err) => {
                        first_build_err = Some(err);
                        continue;
                    }
                }
            } else {
                flow.get_accrual_factor()
            };
            let cash_amount = flow.get_amount().amount();
            active_groups.merge_or_push(original, payment_date, cash_amount, accrual_factor);
        } else if parent.is_some()
            && let Err(err) = original.year_fraction()
        {
            // Inactive segmented coupon: validate parent.year_fraction() eagerly
            // (Priority 3b) without converting Money -> f64 or allocating.
            first_build_err = Some(err);
        }
    }

    // Priority 3: Surface first missing-accrual / segmented year_fraction error
    // before any Priority 5 active-period evaluation.
    if let Some(err) = first_build_err {
        return Err(err);
    }

    let currency = selected_currency.unwrap_or_else(|| schedule.notional.initial.currency());
    if active_groups.is_empty() {
        return Ok(Money::zero(currency));
    }

    // Priorities 4 & 5: Evaluate retained active groups in exact source order.
    let mut accrued = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut any_nonzero = false;
    let mut cached_ex_cal: Option<&'static dyn HolidayCalendar> = None;

    active_groups.try_for_each(|group| {
        let original = group.original;
        let start = original.get_start();
        let end = original.get_end();
        // Priority 4a: Reject non-finite coupon totals.
        if !group.cash_amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual: non-finite coupon total {} for period ending {end}",
                group.cash_amount
            )));
        }
        // Priority 4b: Drop zero-sum (including canceled +100/-100 segments) and
        // zero-factor groups BEFORE Priority 5 ex-coupon or calendar checks.
        if group.cash_amount == 0.0 || group.accrual_factor == 0.0 {
            return Ok(());
        }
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
        any_nonzero = true;
        accrued.add(compute_period_accrual(
            group.cash_amount,
            eval.total_yf,
            eval.end,
            elapsed_yf,
        )?)
    })?;

    if !any_nonzero {
        return Ok(Money::zero(currency));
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
    pub(super) currency: finstack_quant_core::currency::Currency,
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
    /// * `cfg` - Coupon frequency and ex-coupon terms bound into the
    ///   index. Build a separate index to accrue under a different config.
    ///
    /// # Errors
    ///
    /// Returns an error if the schedule fails validation, mixes currencies
    /// across selected coupon flows, carries a non-finite accrual factor, or if
    /// a required day-count calculation fails.
    pub fn build(
        schedule: &CashFlowSchedule,
        cfg: &AccrualConfig,
    ) -> finstack_quant_core::Result<Self> {
        schedule.validate()?;

        let flows = schedule.get_flows();
        let mut selected_currency: Option<finstack_quant_core::currency::Currency> = None;
        let mut first_build_err: Option<finstack_quant_core::Error> = None;
        let mut period_inputs: Vec<PeriodInputs> = Vec::new();
        let mut cal_cache = BuildCalendarCache::default();
        let mut dec_cache = DecimalF64Cache::default();

        // Since `schedule.validate()` enforces non-decreasing payment dates,
        // flows sharing a payment date are contiguous. Keep only the open
        // group(s) for the current date (stack-first for the 1-group/date case).
        let mut current_date: Option<Date> = None;
        let mut pending = PendingDate::default();

        for (flow_idx, flow) in flows.iter().enumerate() {
            if !flow.get_kind().is_coupon() {
                continue;
            }

            // Priority 2: Currency homogeneity across ALL coupons (beats Priority 3).
            let actual = flow.get_amount().currency();
            if let Some(expected) = selected_currency {
                if actual != expected {
                    return Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual });
                }
            } else {
                selected_currency = Some(actual);
            }

            // Once a Priority 3 error is recorded, keep scanning remaining coupons
            // strictly for Priority 2 currency mismatches.
            if first_build_err.is_some() {
                continue;
            }

            // Priority 3a: Every cash coupon requires its contractual accrual period.
            let Some(component) = flow.get_accrual().as_ref() else {
                first_build_err = Some(finstack_quant_core::Error::Validation(format!(
                    "cash coupon paid {} requires its contractual accrual period for quotation",
                    flow.get_date()
                )));
                continue;
            };

            let parent = component.get_coupon_period();
            let original = parent.unwrap_or(component);
            // Priority 3b: Segmented coupons evaluate `original.year_fraction()` eagerly.
            let accrual_factor = if parent.is_some() {
                match original.year_fraction() {
                    Ok(yf) => yf,
                    Err(err) => {
                        first_build_err = Some(err);
                        continue;
                    }
                }
            } else {
                flow.get_accrual_factor()
            };

            let date = flow.get_date();
            let cash_amount = dec_cache.money_to_f64(flow.get_amount());

            if current_date == Some(date) {
                pending.merge_or_push(original, cash_amount, accrual_factor);
            } else {
                if let Some(prev_date) = current_date {
                    if period_inputs.capacity() == 0 {
                        period_inputs.reserve(flows.len().saturating_sub(flow_idx) + 1);
                    }
                    if let Err(err) =
                        pending.flush_into(prev_date, &mut period_inputs, &mut cal_cache)
                    {
                        first_build_err = Some(err);
                        continue;
                    }
                }
                current_date = Some(date);
                pending.reset(PendingGroup {
                    original,
                    cash_amount,
                    accrual_factor,
                });
            }
        }

        if let Some(err) = first_build_err {
            return Err(err);
        }

        if let Some(last_date) = current_date {
            if period_inputs.capacity() == 0 {
                period_inputs.reserve(pending.len());
            }
            pending.flush_into(last_date, &mut period_inputs, &mut cal_cache)?;
        }

        let currency = selected_currency.unwrap_or_else(|| schedule.notional.initial.currency());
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
    pub const fn get_currency(&self) -> finstack_quant_core::currency::Currency {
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
    /// compensated for the remaining stub).
    ///
    /// # Errors
    ///
    /// Returns an error if a day-count calculation fails, a configured
    /// ex-coupon calendar ID cannot be resolved, or the accrued result is non-finite.
    pub fn accrued_at(&self, as_of: Date) -> finstack_quant_core::Result<Money> {
        if self.period_inputs.is_empty() {
            return Ok(Money::zero(self.currency));
        }

        // Payment dates retain schedule order. Suffix minima bound future
        // whole coupons without assuming that individual segment starts are sorted.
        let first = self
            .period_inputs
            .partition_point(|inputs| inputs.payment_date <= as_of);
        let Some(&min_start) = self.suffix_min_coupon_start.get(first) else {
            return Ok(Money::zero(self.currency));
        };
        if min_start > as_of {
            return Ok(Money::zero(self.currency));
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
        let Some(candidates) = self.period_inputs.get(first..upper) else {
            return Ok(Money::zero(self.currency));
        };

        let mut accrued = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut any_active = false;
        visit_active_periods_and_elapsed(candidates, as_of, &self.cfg, |inputs, elapsed_yf| {
            any_active = true;
            accrued.add(accrue_in_period(inputs, elapsed_yf)?)
        })?;
        if !any_active {
            return Ok(Money::zero(self.currency));
        }
        finalize_accrued_money(&accrued, self.currency)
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

    fn as_str(&self) -> &str {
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

impl serde::Serialize for CalendarSlot {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Cash payable for one original coupon with a single contractual clock.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(super) struct CouponPeriod {
    pub(super) accrual: CashFlowAccrual,
    pub(super) date: Date,
    pub(super) cash_amount: f64,
    pub(super) accrual_factor: f64,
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

struct PendingGroup<'a> {
    original: &'a CashFlowAccrual,
    cash_amount: f64,
    accrual_factor: f64,
}

/// Open same-payment-date coupon groups during single-pass [`AccrualIndex::build`].
#[derive(Default)]
struct PendingDate<'a> {
    first: Option<PendingGroup<'a>>,
    extra: Vec<PendingGroup<'a>>,
}

impl<'a> PendingDate<'a> {
    fn len(&self) -> usize {
        usize::from(self.first.is_some()) + self.extra.len()
    }

    fn reset(&mut self, group: PendingGroup<'a>) {
        self.first = Some(group);
        self.extra.clear();
    }

    fn merge_or_push(
        &mut self,
        original: &'a CashFlowAccrual,
        cash_amount: f64,
        accrual_factor: f64,
    ) {
        for group in self.extra.iter_mut().rev() {
            if group.accrual_factor.total_cmp(&accrual_factor).is_eq()
                && (std::ptr::eq(group.original, original) || group.original == original)
            {
                group.cash_amount += cash_amount;
                return;
            }
        }
        if let Some(first) = self.first.as_mut()
            && first.accrual_factor.total_cmp(&accrual_factor).is_eq()
            && (std::ptr::eq(first.original, original) || first.original == original)
        {
            first.cash_amount += cash_amount;
            return;
        }
        if self.first.is_none() {
            self.first = Some(PendingGroup {
                original,
                cash_amount,
                accrual_factor,
            });
        } else {
            self.extra.push(PendingGroup {
                original,
                cash_amount,
                accrual_factor,
            });
        }
    }

    fn flush_into(
        &mut self,
        payment_date: Date,
        out: &mut Vec<PeriodInputs>,
        cal_cache: &mut BuildCalendarCache<'a>,
    ) -> finstack_quant_core::Result<()> {
        if let Some(first) = self.first.take() {
            push_period_input(first, payment_date, out, cal_cache)?;
        }
        for group in self.extra.drain(..) {
            push_period_input(group, payment_date, out, cal_cache)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct DirectActiveGroup<'a> {
    original: &'a CashFlowAccrual,
    payment_date: Date,
    cash_amount: f64,
    accrual_factor: f64,
}

/// Stack-first buffer of active coupon groups for direct [`accrued_interest_amount`].
enum ActiveGroups<'a> {
    Inline {
        items: [Option<DirectActiveGroup<'a>>; 4],
        len: usize,
    },
    Heap(Vec<DirectActiveGroup<'a>>),
}

impl<'a> ActiveGroups<'a> {
    const fn new() -> Self {
        Self::Inline {
            items: [None; 4],
            len: 0,
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Inline { len, .. } => *len == 0,
            Self::Heap(vec) => vec.is_empty(),
        }
    }

    fn merge_or_push(
        &mut self,
        original: &'a CashFlowAccrual,
        payment_date: Date,
        cash_amount: f64,
        accrual_factor: f64,
    ) {
        match self {
            Self::Inline { items, len } => {
                let slice = items.get_mut(..*len).unwrap_or(&mut []);
                for slot in slice.iter_mut().rev() {
                    if let Some(group) = slot.as_mut() {
                        if group.payment_date != payment_date {
                            break;
                        }
                        if group.accrual_factor.total_cmp(&accrual_factor).is_eq()
                            && (std::ptr::eq(group.original, original)
                                || group.original == original)
                        {
                            group.cash_amount += cash_amount;
                            return;
                        }
                    }
                }
                let new_group = DirectActiveGroup {
                    original,
                    payment_date,
                    cash_amount,
                    accrual_factor,
                };
                if let Some(slot) = items.get_mut(*len) {
                    *slot = Some(new_group);
                    *len += 1;
                } else {
                    let mut heap = Vec::with_capacity(8);
                    for item in items.iter().flatten() {
                        heap.push(*item);
                    }
                    heap.push(new_group);
                    *self = Self::Heap(heap);
                }
            }
            Self::Heap(vec) => {
                for group in vec.iter_mut().rev() {
                    if group.payment_date != payment_date {
                        break;
                    }
                    if group.accrual_factor.total_cmp(&accrual_factor).is_eq()
                        && (std::ptr::eq(group.original, original) || group.original == original)
                    {
                        group.cash_amount += cash_amount;
                        return;
                    }
                }
                vec.push(DirectActiveGroup {
                    original,
                    payment_date,
                    cash_amount,
                    accrual_factor,
                });
            }
        }
    }

    fn try_for_each<F>(&self, mut f: F) -> finstack_quant_core::Result<()>
    where
        F: FnMut(DirectActiveGroup<'a>) -> finstack_quant_core::Result<()>,
    {
        match self {
            Self::Inline { items, len } => {
                for item in items.get(..*len).unwrap_or(&[]).iter().flatten() {
                    f(*item)?;
                }
            }
            Self::Heap(vec) => {
                for item in vec {
                    f(*item)?;
                }
            }
        }
        Ok(())
    }
}

/// Validate and append one finalized coupon period to `out`.
fn push_period_input<'a>(
    group: PendingGroup<'a>,
    payment_date: Date,
    out: &mut Vec<PeriodInputs>,
    cal_cache: &mut BuildCalendarCache<'a>,
) -> finstack_quant_core::Result<()> {
    let original = group.original;
    let start = original.get_start();
    let end = original.get_end();
    if !group.cash_amount.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "accrual: non-finite coupon total {} for period ending {end}",
            group.cash_amount
        )));
    }
    if group.cash_amount == 0.0 || group.accrual_factor == 0.0 {
        return Ok(());
    }
    let context = original.get_context();
    out.push(PeriodInputs {
        multi_period: (!original.get_nominal_dates().is_empty())
            .then(|| Box::new(original.clone())),
        frequency: context.get_frequency(),
        bus_basis: context.get_bus_basis(),
        payment_date,
        calendar_id: context.get_calendar_id().map(|id| cal_cache.resolve(id)),
        coupon_period: context.get_coupon_period().or(Some((start, end))),
        end_is_termination_date: context.get_end_is_termination_date(),
        start,
        end,
        day_count: original.get_day_count(),
        coupon_total: group.cash_amount,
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

/// Preserve each original coupon's boundaries and quoted full cash component.
#[cfg(test)]
pub(super) fn build_period_inputs(
    periods: &[CouponPeriod],
) -> finstack_quant_core::Result<Vec<PeriodInputs>> {
    let mut result = Vec::with_capacity(periods.len());
    let mut cal_cache = BuildCalendarCache::default();
    for p in periods {
        push_period_input(
            PendingGroup {
                original: &p.accrual,
                cash_amount: p.cash_amount,
                accrual_factor: p.accrual_factor,
            },
            p.date,
            &mut result,
            &mut cal_cache,
        )?;
    }
    Ok(result)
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

/// Evaluate [`ExCouponRule::ex_date`] while reusing a resolved calendar across
/// simultaneously active periods within the same query.
#[inline]
fn ex_date_with_cached_cal(
    ex: &ExCouponRule,
    payment_date: Date,
    cached_cal: &mut Option<&'static dyn HolidayCalendar>,
) -> finstack_quant_core::Result<Date> {
    if ex.days_before_coupon > MAX_EX_COUPON_DAYS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "ExCouponRule: days_before_coupon {} exceeds the maximum of {} days",
            ex.days_before_coupon, MAX_EX_COUPON_DAYS
        )));
    }
    let days = i32::try_from(ex.days_before_coupon).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "ExCouponRule: days_before_coupon {} does not fit in i32",
            ex.days_before_coupon
        ))
    })?;
    if let Some(cal_id) = &ex.calendar_id {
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
        } else if end == start {
            0.0
        } else {
            accrual.subperiod(start, end)?.year_fraction()?
        };
        return Ok((dc_elapsed, dc_total));
    }

    // Degenerate/inverted period bounds: delegate verbatim so exact subinterval
    // validation errors fire before context validation.
    if start >= end {
        let full_period = act365l_full_period(eval);
        let dc_elapsed = crate::builder::periods::contractual_accrual(
            eval.day_count,
            full_period,
            start,
            elapsed_end,
            day_count_context,
        )?
        .max(0.0);
        let dc_total = crate::builder::periods::contractual_accrual(
            eval.day_count,
            full_period,
            start,
            end,
            day_count_context,
        )?;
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
        let first_ex = ex_date_with_cached_cal(ex, eval.payment_date, cached_ex_cal)?;
        if first_ex <= eval.start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ex-coupon date {first_ex} must fall after coupon start {}",
                eval.start
            )));
        }
        first_ex <= as_of
    } else {
        false
    };

    let day_count_context = DayCountContext {
        calendar: eval.calendar.resolve()?,
        frequency: eval.frequency.or(cfg.frequency),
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

/// Zero-allocation visitor over active periods in exact source order.
#[inline]
fn visit_active_periods_and_elapsed<'a, F>(
    periods: &'a [PeriodInputs],
    as_of: Date,
    cfg: &AccrualConfig,
    mut on_active: F,
) -> finstack_quant_core::Result<()>
where
    F: FnMut(&'a PeriodInputs, f64) -> finstack_quant_core::Result<()>,
{
    let mut cached_ex_cal: Option<&'static dyn HolidayCalendar> = None;
    for inputs in periods {
        if inputs.start <= as_of && as_of < inputs.payment_date {
            let eval = PeriodEvalRef::from_inputs(inputs);
            let elapsed = compute_period_elapsed(&eval, as_of, cfg, &mut cached_ex_cal)?;
            on_active(inputs, elapsed)?;
        }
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
    visit_active_periods_and_elapsed(periods, as_of, cfg, |inputs, elapsed| {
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
    accrued: &finstack_quant_core::math::summation::NeumaierAccumulator,
    currency: finstack_quant_core::currency::Currency,
) -> finstack_quant_core::Result<Money> {
    let total = accrued.get_total()?;
    if !total.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "accrual: non-finite total accrued interest {total}"
        )));
    }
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
