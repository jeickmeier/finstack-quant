//! Accrual engine implementation.

use crate::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, DayCountContext, Tenor, calendar_by_id_strict,
};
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    AccrualIndex::build(schedule, cfg)?.accrued_at(as_of)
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
        let mut selected_currency = None;
        for flow in schedule.coupons() {
            let actual = flow.get_amount().currency();
            if let Some(expected) = selected_currency
                && actual != expected
            {
                return Err(finstack_quant_core::Error::CurrencyMismatch { expected, actual });
            }
            selected_currency = Some(actual);
        }
        let currency = selected_currency.unwrap_or_else(|| schedule.notional.initial.currency());

        let periods = build_coupon_periods(schedule)?;
        let period_inputs = build_period_inputs(&periods)?;

        let mut suffix_min_coupon_start: Vec<Date> = Vec::with_capacity(period_inputs.len());
        for inputs in period_inputs.iter().rev() {
            let minimum = suffix_min_coupon_start
                .last()
                .copied()
                .map_or(inputs.start, |minimum| minimum.min(inputs.start));
            suffix_min_coupon_start.push(minimum);
        }
        suffix_min_coupon_start.reverse();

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
        let upper = self
            .suffix_min_coupon_start
            .partition_point(|&start| start <= as_of);
        if first >= upper {
            return Ok(Money::zero(self.currency));
        }

        let active =
            find_active_periods_and_elapsed(&self.period_inputs[first..upper], as_of, &self.cfg)?;
        let mut accrued = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        for (inputs, elapsed_yf) in active {
            accrued.add(accrue_in_period(inputs, elapsed_yf)?)?;
        }
        let total = accrued.get_total()?;
        if !total.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual: non-finite total accrued interest {total}"
            )));
        }
        Money::from_model_value(total, self.currency)
    }
}

/// Cash payable for one original coupon with a single contractual clock.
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
    pub(super) multi_period: Option<CashFlowAccrual>,
    pub(super) bus_basis: Option<u16>,
    pub(super) frequency: Option<Tenor>,
    pub(super) payment_date: Date,
    pub(super) calendar_id: Option<String>,
    pub(super) coupon_period: Option<(Date, Date)>,
    pub(super) end_is_termination_date: Option<bool>,
    pub(super) start: Date,
    pub(super) end: Date,
    pub(super) day_count: DayCount,
    pub(super) coupon_total: f64,
    pub(super) total_yf: f64,
}

/// Day-count context of a coupon from its accrual metadata.
fn coupon_day_count_context(
    bus_basis: Option<u16>,
    calendar_id: Option<&str>,
    frequency: Option<Tenor>,
    coupon_period: Option<(Date, Date)>,
    end_is_termination_date: Option<bool>,
) -> finstack_quant_core::Result<DayCountContext<'static>> {
    Ok(DayCountContext {
        calendar: calendar_id.map(calendar_by_id_strict).transpose()?,
        frequency,
        coupon_period,
        end_is_termination_date,
        bus_basis,
    })
}

/// Collect cash components sharing a payment date and the complete original coupon clock.
pub(super) fn build_coupon_periods(
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<Vec<CouponPeriod>> {
    let mut periods: Vec<CouponPeriod> = Vec::new();
    for flow in schedule.coupons() {
        let component = flow.get_accrual().as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "cash coupon paid {} requires its contractual accrual period for quotation",
                flow.get_date()
            ))
        })?;
        let original = component.get_coupon_period().unwrap_or(component);
        let accrual_factor = if component.get_coupon_period().is_some() {
            original.year_fraction()?
        } else {
            flow.get_accrual_factor()
        };
        let date = flow.get_date();
        let cash_amount = flow.get_amount().amount();
        if let Some(parent) = periods
            .iter_mut()
            .rev()
            .take_while(|p| p.date == date)
            .find(|p| &p.accrual == original && p.accrual_factor.total_cmp(&accrual_factor).is_eq())
        {
            parent.cash_amount += cash_amount;
        } else {
            periods.push(CouponPeriod {
                accrual: original.clone(),
                date,
                cash_amount,
                accrual_factor,
            });
        }
    }
    Ok(periods)
}

/// Preserve each original coupon's boundaries and quoted full cash component.
pub(super) fn build_period_inputs(
    periods: &[CouponPeriod],
) -> finstack_quant_core::Result<Vec<PeriodInputs>> {
    let mut result = Vec::with_capacity(periods.len());
    for p in periods {
        let original = &p.accrual;
        let start = original.get_start();
        let end = original.get_end();
        if !p.cash_amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual: non-finite coupon total {} for period ending {end}",
                p.cash_amount
            )));
        }
        if p.cash_amount == 0.0 || p.accrual_factor == 0.0 {
            continue;
        }
        let context = original.get_context();
        result.push(PeriodInputs {
            multi_period: (!original.get_nominal_dates().is_empty()).then(|| original.clone()),
            frequency: context.get_frequency(),
            bus_basis: context.get_bus_basis(),
            payment_date: p.date,
            calendar_id: context.get_calendar_id().map(str::to_owned),
            coupon_period: context.get_coupon_period().or(Some((start, end))),
            end_is_termination_date: context.get_end_is_termination_date(),
            start,
            end,
            day_count: original.get_day_count(),
            coupon_total: p.cash_amount,
            total_yf: p.accrual_factor,
        });
    }
    Ok(result)
}

/// Locate the active period for `as_of` and compute elapsed year fraction.
///
/// # Year-Fraction Basis Consistency
///
/// Every cash coupon retains contractual accrual bounds independently of payment. Elapsed and total day
/// counts use the same context and are rescaled to the stored coupon fraction.
/// Interest stops earning at accrual end, but remains accrued until payment.
///
/// # Ex-Coupon Handling
///
/// If an ex-coupon rule is configured and the `as_of` date falls within the
/// ex-coupon window (between ex-date and payment date), the elapsed year
/// fraction is returned as `elapsed - period`, clamped to `≤ 0` (negative).
/// A detached original period deducts its entire cash coupon.
/// For a positive gilt coupon the remaining stub gives a negative quoted adjustment.
pub(super) fn find_active_periods_and_elapsed<'a>(
    periods: &'a [PeriodInputs],
    as_of: Date,
    cfg: &AccrualConfig,
) -> finstack_quant_core::Result<Vec<(&'a PeriodInputs, f64)>> {
    let mut active = Vec::new();
    for inputs in periods {
        if inputs.start <= as_of && as_of < inputs.payment_date {
            let is_ex_coupon = if let Some(ref ex) = cfg.ex_coupon {
                let first_ex = ex.ex_date(inputs.payment_date)?;
                if first_ex <= inputs.start {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "ex-coupon date {first_ex} must fall after coupon start {}",
                        inputs.start
                    )));
                }
                first_ex <= as_of
            } else {
                false
            };
            let day_count_context = coupon_day_count_context(
                inputs.bus_basis,
                inputs.calendar_id.as_deref(),
                inputs.frequency.or(cfg.frequency),
                inputs.coupon_period,
                inputs.end_is_termination_date,
            )?;
            let elapsed_end = as_of.clamp(inputs.start, inputs.end);
            let full_period = if inputs.day_count == DayCount::Act365L {
                if let Some((cp_start, cp_end)) = inputs.coupon_period {
                    (inputs.start.min(cp_start), inputs.end.max(cp_end))
                } else {
                    (inputs.start, inputs.end)
                }
            } else {
                (inputs.start, inputs.end)
            };
            let fraction = |end: Date| {
                if let Some(accrual) = &inputs.multi_period {
                    if end == inputs.start {
                        return Ok(0.0);
                    }
                    return accrual.subperiod(inputs.start, end)?.year_fraction();
                }
                crate::builder::periods::contractual_accrual(
                    inputs.day_count,
                    full_period,
                    inputs.start,
                    end,
                    day_count_context,
                )
            };
            let dc_elapsed = fraction(elapsed_end)?.max(0.0);
            let dc_total = fraction(inputs.end)?;
            let elapsed = if dc_total.is_finite() && dc_total > 0.0 {
                inputs.total_yf * dc_elapsed / dc_total
            } else {
                dc_elapsed
            };
            let elapsed = elapsed.clamp(0.0, inputs.total_yf);

            if is_ex_coupon {
                active.push((inputs, (elapsed - inputs.total_yf).min(0.0)));
                continue;
            }

            active.push((inputs, elapsed));
        }
    }

    Ok(active)
}

/// Allocate the whole cash coupon linearly on its original accrual clock.
pub(super) fn accrue_in_period(
    inputs: &PeriodInputs,
    elapsed_yf: f64,
) -> finstack_quant_core::Result<f64> {
    if inputs.total_yf <= 0.0 {
        return Ok(0.0);
    }
    let accrued = inputs.coupon_total * (elapsed_yf / inputs.total_yf);
    if !accrued.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "accrual: non-finite accrued interest for period ending {}",
            inputs.end
        )));
    }
    Ok(accrued)
}
