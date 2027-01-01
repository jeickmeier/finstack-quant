//! Day-count timing conventions (ICMA, Street, ACT/365L) and Japanese simple yield.

use super::super::types::YieldCompounding;
use crate::bond::Bond;
use finstack_quant_cashflows::builder::{BuildPeriodsParams, SchedulePeriod, build_periods};
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use rust_decimal::prelude::ToPrimitive;

/// Actual payment date, yield time in years and native-currency payment.
pub(crate) type TimedCashflows = Vec<(Date, f64, Money)>;

/// Measure raw dated cashflows using the context their dates can establish.
///
/// # Arguments
///
/// * `day_count` - Convention for elapsed yield time. ACT/365L and ACT/ACT (ICMA)
///   are errors: they need contractual coupons.
/// * `flows` - Dated signed cashflows in payment order.
/// * `as_of` - Yield settlement date; earlier or equal payments receive zero time.
pub(crate) fn flow_times(
    day_count: finstack_quant_core::dates::DayCount,
    flows: &[(Date, Money)],
    as_of: Date,
) -> finstack_quant_core::Result<TimedCashflows> {
    flows
        .iter()
        .map(|&(date, amount)| {
            let time = if date <= as_of {
                0.0
            } else {
                day_count.year_fraction(as_of, date, DayCountContext::default())?
            };
            Ok((date, time, amount))
        })
        .collect()
}

/// Measure ACT/365L bond flows on contractual coupon dates for quoted yield.
///
/// Operational payment adjustment or lag does not extend the coupon clock.
/// Actual payment dates remain on each flow for cashflow entitlement and curve
/// discounting. Custom flows sharing one payment date must identify one
/// contractual coupon end; aggregated distinct coupon ends are ambiguous.
///
/// # Arguments
///
/// * `bond` - Bond supplying coupon convention, tenor, and actual contractual periods.
/// * `flows` - Dated signed cashflows in payment order.
/// * `as_of` - Yield settlement date; earlier or equal payments receive zero time.
///
/// # References
///
/// - [OpenGamma Bond Pricing, section 7](https://quant.opengamma.io/Bond-Pricing-OpenGamma.pdf):
///   quoted yield uses contractual coupon timing independently of exact payment dates.
pub(crate) fn bond_flow_times(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
) -> finstack_quant_core::Result<TimedCashflows> {
    use finstack_quant_core::dates::DayCount;

    let day_count = bond.cashflow_spec.day_count();
    match day_count {
        DayCount::Act365L => {
            let coupons = crate::bond::pricing::time_basis::bond_coupon_dates(bond)?;
            act365l_flow_times(&coupons, flows, as_of)
        }
        DayCount::ActActIsma => IcmaClock::for_bond(bond)?.flow_times(flows, as_of),
        _ => flow_times(day_count, flows, as_of),
    }
}

/// ACT/ACT (ICMA) time on a contractual coupon grid.
///
/// The grid is unadjusted: payment adjustment and lag move cash, not time.
pub(crate) struct IcmaClock<'a> {
    params: BuildPeriodsParams<'a>,
    periods: Vec<SchedulePeriod>,
}

impl<'a> IcmaClock<'a> {
    /// Clock of a bond's own coupon schedule.
    ///
    /// # Arguments
    ///
    /// * `bond` - Bond supplying the schedule, issue date and maturity.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a custom cashflow schedule, which carries
    /// no contractual coupon grid.
    pub(crate) fn for_bond(bond: &'a Bond) -> finstack_quant_core::Result<Self> {
        if bond.has_custom_cashflows() {
            return Err(finstack_quant_core::Error::Validation(
                "ICMA bond timing requires a qualified contractual coupon grid".into(),
            ));
        }
        Self::new(BuildPeriodsParams::from_schedule(
            bond.cashflow_spec.require_schedule()?,
            bond.issue_date,
            bond.maturity,
            None,
            None,
            Some(true),
        ))
    }

    /// Clock of a coupon schedule, whatever its accrual day count.
    ///
    /// # Arguments
    ///
    /// * `params` - Contractual schedule from issue to maturity.
    pub(crate) fn new(mut params: BuildPeriodsParams<'a>) -> finstack_quant_core::Result<Self> {
        params.day_count = finstack_quant_core::dates::DayCount::ActActIsma;
        params.adjust_accrual_dates = false;
        let periods = build_periods(params)?;
        Ok(Self { params, periods })
    }

    /// Years from `start` to `end`.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive start, on or after issue.
    /// * `end` - Exclusive end. A date past maturity continues the coupon grid.
    pub(crate) fn years(&self, start: Date, end: Date) -> finstack_quant_core::Result<f64> {
        if start < self.params.start || end < start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ICMA time from {start} to {end} needs dates in order on or after issue {}",
                self.params.start
            )));
        }
        let mut years = NeumaierAccumulator::new();
        for period in &self.periods {
            let start = start.max(period.get_accrual_start());
            // Payment lags extend the terminal nominal grid beyond maturity.
            let end = if period.get_unadjusted_end() == self.params.end {
                end
            } else {
                end.min(period.get_unadjusted_end())
            };
            if start < end {
                years.add(period.nominal_accrual(start, end)?)?;
            }
        }
        years.get_total()
    }

    /// Time each cashflow at its contractual coupon end.
    ///
    /// # Arguments
    ///
    /// * `flows` - Dated signed cashflows in payment order.
    /// * `as_of` - Yield settlement date; earlier or equal payments receive zero time.
    pub(crate) fn flow_times(
        &self,
        flows: &[(Date, Money)],
        as_of: Date,
    ) -> finstack_quant_core::Result<TimedCashflows> {
        flows
            .iter()
            .map(|&(date, amount)| {
                if date <= as_of {
                    return Ok((date, 0.0, amount));
                }
                let mut matching_periods = self
                    .periods
                    .iter()
                    .filter(|period| period.get_payment_date() == date);
                let contractual_date = matching_periods
                    .next()
                    .map_or(date, |period| period.get_unadjusted_end());
                if matching_periods.any(|period| period.get_unadjusted_end() != contractual_date)
                    || contractual_date <= as_of
                    || contractual_date > self.params.end
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "ICMA quoted yield cannot resolve a contractual time for cash on {date}"
                    )));
                }
                Ok((date, self.years(as_of, contractual_date)?, amount))
            })
            .collect()
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static SLOT_WORK: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// One contractual slot per payment date. A second coupon on the same
/// adjusted date makes the slot ambiguous, even if the cash was aggregated.
///
/// # Arguments
///
/// * `payment_dates` - Adjusted payment dates in contractual coupon order.
/// * `flows` - Signed native-currency cash on each actual payment date.
/// * `as_of` - Settlement date. Cash already paid receives zero time.
/// * `first` - Index of the interval containing settlement.
/// * `fraction` - Remaining fraction of that interval under the coupon day count.
/// * `frequency` - Number of regular coupons per year.
pub(super) fn street_payment_times(
    payment_dates: impl ExactSizeIterator<Item = Date>,
    flows: &[(Date, Money)],
    as_of: Date,
    first: usize,
    fraction: f64,
    frequency: f64,
) -> finstack_quant_core::Result<TimedCashflows> {
    let mut slots = finstack_quant_core::FxHashMap::with_capacity_and_hasher(
        payment_dates.len(),
        Default::default(),
    );
    for (slot, date) in payment_dates.enumerate() {
        #[cfg(test)]
        SLOT_WORK.with(|work| work.set((work.get().0 + 1, work.get().1)));
        slots
            .entry(date)
            .and_modify(|entry| *entry = None)
            .or_insert(Some(slot));
    }
    flows
        .iter()
        .map(|&(date, amount)| {
            if date <= as_of {
                return Ok((date, 0.0, amount));
            }
            #[cfg(test)]
            SLOT_WORK.with(|work| work.set((work.get().0, work.get().1 + 1)));
            match slots.get(&date) {
                Some(&Some(slot)) if slot >= first => {
                    Ok((date, (fraction + (slot - first) as f64) / frequency, amount))
                }
                _ => Err(finstack_quant_core::Error::Validation(format!(
                    "Street yield cannot resolve the contractual coupon slot for cash on {date}"
                ))),
            }
        })
        .collect()
}

/// Prepare Street yield cash on the regular fixed-coupon bullet grid.
///
/// # Arguments
///
/// * `bond` - Bond supplying the contractual coupon intervals and payment dates.
/// * `flows` - Entitled native-currency cash by actual payment date.
/// * `as_of` - Buyer settlement date used for the broken coupon fraction.
pub(crate) fn street_flow_times(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
) -> finstack_quant_core::Result<(TimedCashflows, YieldCompounding)> {
    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, CouponType, build_periods, period_accrual,
    };
    use finstack_quant_core::dates::{DateExt, DayCount};

    let other_profile = || {
        Ok((
            bond_flow_times(bond, flows, as_of)?,
            YieldCompounding::Street,
        ))
    };
    let crate::bond::CashflowSpec::Fixed(spec) = &bond.cashflow_spec else {
        return other_profile();
    };
    let schedule = &spec.schedule;
    if spec.coupon_type != CouponType::Cash
        || !matches!(
            schedule.get_day_count(),
            DayCount::Thirty360 | DayCount::ActActIsma
        )
        || schedule.get_grid() == finstack_quant_core::dates::GridMode::QuarterlyImm
        || bond.has_custom_cashflows()
        || as_of < bond.issue_date
        || bond.maturity <= as_of
    {
        return other_profile();
    }
    let Some(months) = schedule
        .get_frequency()
        .months()
        .and_then(|months| i32::try_from(months).ok())
    else {
        return other_profile();
    };
    if months == 0 || 12 % months != 0 {
        return other_profile();
    }

    let mut params = BuildPeriodsParams::from_schedule(
        schedule,
        bond.issue_date,
        bond.maturity,
        None,
        None,
        Some(true),
    );
    params.adjust_accrual_dates = false;
    let periods = build_periods(params)?;
    if bond.has_exercise_rights()
        && !periods.last().is_some_and(|terminal| {
            flows
                .iter()
                .any(|(date, _)| *date == terminal.get_payment_date())
        })
    {
        // An exercise path has a different contractual endpoint.
        return other_profile();
    }
    for period in &periods {
        let regular_start = period.get_unadjusted_end().add_months(-months)?;
        let regular_start =
            if schedule.get_grid() == finstack_quant_core::dates::GridMode::EndOfMonth {
                regular_start.end_of_month()
            } else {
                regular_start
            };
        if period.get_unadjusted_start() != regular_start {
            return other_profile();
        }
    }
    let first = periods.partition_point(|period| period.get_unadjusted_end() <= as_of);
    let broken = periods.get(first).ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Street yield requires a remaining contractual coupon interval".into(),
        )
    })?;
    let full = period_accrual(broken, broken.get_accrual_start(), broken.get_accrual_end())?;
    let remaining = period_accrual(broken, as_of, broken.get_accrual_end())?;
    if !(full.is_finite() && remaining.is_finite() && remaining > 0.0 && remaining <= full) {
        return Err(finstack_quant_core::Error::Validation(
            "Street yield requires a positive broken coupon fraction on the contractual grid"
                .into(),
        ));
    }
    let fraction = remaining / full;
    let frequency = f64::from(12 / months);
    let timed = street_payment_times(
        periods.iter().map(|period| period.get_payment_date()),
        flows,
        as_of,
        first,
        fraction,
        frequency,
    )?;
    let compounding = if first + 1 == periods.len() {
        YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple)
    } else {
        YieldCompounding::Street
    };
    Ok((timed, compounding))
}

/// Prepare Moosmüller yield cash on the bond's contractual coupon grid
/// (VALUATIONS-BONDS-10 §5).
///
/// Anchors the simple-interest first-period fraction `w > 0` to the next
/// strictly future contractual coupon date even when that coupon is zero,
/// absent, or ex-coupon detached (e.g. inside the UK gilt 7-business-day
/// ex-dividend window). Declines off-grid or ICMA custom schedules, long first
/// periods, later stubs, and off-grid payment dates.
pub(crate) fn moosmuller_flow_times(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
) -> finstack_quant_core::Result<(TimedCashflows, f64)> {
    use finstack_quant_core::dates::{DateExt, DayCount};

    if as_of < bond.issue_date || bond.maturity <= as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Moosmüller yield requires settlement ({as_of}) in [issue_date {}, maturity {})",
            bond.issue_date, bond.maturity
        )));
    }
    let schedule = bond.cashflow_spec.require_schedule()?;
    let Some(months) = schedule
        .get_frequency()
        .months()
        .and_then(|months| i32::try_from(months).ok())
    else {
        return Err(finstack_quant_core::Error::Validation(
            "Moosmüller yield requires a regular monthly/periodic coupon frequency".into(),
        ));
    };
    if months <= 0 || 12 % months != 0 {
        return Err(finstack_quant_core::Error::Validation(
            "Moosmüller yield requires an integer payments-per-year frequency".into(),
        ));
    }
    let frequency = f64::from(12 / months);

    let mut params = BuildPeriodsParams::from_schedule(
        schedule,
        bond.issue_date,
        bond.maturity,
        None,
        None,
        Some(true),
    );
    params.adjust_accrual_dates = false;
    let periods = build_periods(params)?;
    if periods.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "Moosmüller yield requires at least one contractual coupon period".into(),
        ));
    }
    for (idx, period) in periods.iter().enumerate() {
        let regular_start = period.get_unadjusted_end().add_months(-months)?;
        let regular_start =
            if schedule.get_grid() == finstack_quant_core::dates::GridMode::EndOfMonth {
                regular_start.end_of_month()
            } else {
                regular_start
            };
        if idx == 0 {
            if period.get_unadjusted_start() < regular_start {
                return Err(finstack_quant_core::Error::Validation(
                    "Moosmüller yield declines long first coupon periods (VALUATIONS-BONDS-10 §5)"
                        .into(),
                ));
            }
        } else if period.get_unadjusted_start() != regular_start {
            return Err(finstack_quant_core::Error::Validation(
                "Moosmüller yield declines later stub coupon periods (VALUATIONS-BONDS-10 §5)"
                    .into(),
            ));
        }
    }

    let first = periods.partition_point(|period| period.get_unadjusted_end() <= as_of);
    let broken = periods.get(first).ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Moosmüller yield requires a strictly future contractual coupon slot".into(),
        )
    })?;
    let next_coupon = broken.get_unadjusted_end();
    let day_count = bond.cashflow_spec.day_count();
    let w = match day_count {
        DayCount::ActActIsma => IcmaClock::for_bond(bond)?.years(as_of, next_coupon)?,
        DayCount::Act365L => {
            let coupons = crate::bond::pricing::time_basis::bond_coupon_periods(bond)?;
            crate::bond::pricing::time_basis::act365l_year_fraction(&coupons, as_of, next_coupon)?
        }
        _ => day_count.year_fraction(
            as_of,
            next_coupon,
            DayCountContext {
                frequency: Some(schedule.get_frequency()),
                ..DayCountContext::default()
            },
        )?,
    };
    if !w.is_finite() || w <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Moosmüller first-period fraction w must be finite and positive, got {w}"
        )));
    }

    let mut slots =
        finstack_quant_core::FxHashMap::with_capacity_and_hasher(periods.len(), Default::default());
    for (slot, period) in periods.iter().enumerate() {
        slots
            .entry(period.get_payment_date())
            .and_modify(|entry| *entry = None)
            .or_insert(Some(slot));
    }
    if let Some(custom) = bond.custom_schedule() {
        for cf in custom.get_flows() {
            if cf.get_date() > as_of && cf.get_kind().is_cash_settlement() {
                match slots.get(&cf.get_date()) {
                    Some(&Some(slot)) if slot >= first => {}
                    _ => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Moosmüller yield declines custom cashflow on off-grid date {}",
                            cf.get_date()
                        )));
                    }
                }
            }
        }
    }
    let timed = flows
        .iter()
        .map(|&(date, amount)| {
            if date <= as_of {
                return Ok((date, 0.0, amount));
            }
            match slots.get(&date) {
                Some(&Some(slot)) if slot >= first => {
                    Ok((date, w + (slot - first) as f64 / frequency, amount))
                }
                _ => Err(finstack_quant_core::Error::Validation(format!(
                    "Moosmüller yield cannot resolve an on-grid contractual slot for cash on {date}"
                ))),
            }
        })
        .collect::<finstack_quant_core::Result<TimedCashflows>>()?;

    Ok((timed, w))
}

/// Whether `bond` satisfies the regular-grid contractual profile for Moosmüller yield.
pub(crate) fn is_moosmuller_applicable(bond: &Bond, as_of: Date) -> bool {
    moosmuller_flow_times(bond, &[], as_of).is_ok()
}

/// Measure ACT/365L quoted flows using explicit contractual coupon metadata.
///
/// Payment adjustment does not extend the contractual yield clock. Multiple
/// distinct coupon ends on one aggregated payment date cannot identify that
/// clock uniquely and are rejected.
///
/// # Arguments
///
/// * `coupons` - Payment dates and full accrual boundaries as `(payment, start, end)`.
/// * `flows` - Dated signed coupon and principal amounts in payment order.
/// * `as_of` - Settlement date; earlier or equal payments receive zero time.
pub(crate) fn act365l_flow_times(
    coupons: &[(Date, Date, Date)],
    flows: &[(Date, Money)],
    as_of: Date,
) -> finstack_quant_core::Result<TimedCashflows> {
    use crate::bond::pricing::time_basis::act365l_year_fraction;
    let mut periods: Vec<_> = coupons
        .iter()
        .map(|&(_, start, end)| (start, end))
        .collect();
    periods.sort_unstable();
    periods.dedup();
    flows
        .iter()
        .map(|&(date, amount)| {
            let time = if date <= as_of {
                0.0
            } else {
                let mut contractual_end = None;
                for &(_, _, end) in coupons.iter().filter(|&&(payment, _, _)| payment == date) {
                    if contractual_end.is_some_and(|previous| previous != end) {
                        return Err(finstack_quant_core::Error::Validation(
                            "ACT/365L quoted yield cannot time aggregated coupons with different \
                             contractual ends on one payment date"
                                .into(),
                        ));
                    }
                    contractual_end = Some(end);
                }
                // Workout dates inside a coupon retain the actual coupon's
                // denominator; ordinary coupon and redemption payments use
                // their contractual coupon end even when payment is delayed.
                let end = contractual_end.unwrap_or(date);
                if end <= as_of {
                    return Err(finstack_quant_core::Error::Validation(
                        "ACT/365L quoted yield requires settlement before the contractual end \
                         of an unpaid coupon"
                            .into(),
                    ));
                }
                act365l_year_fraction(&periods, as_of, end)?
            };
            Ok((date, time, amount))
        })
        .collect()
}

/// JSDA inputs of a Japanese simple yield (単利): annual coupon rate and
/// ACT/365F remaining life from `quote_date` to maturity.
///
/// Only bullet fixed-rate bonds carry a Tokyo simple yield; other coupon
/// shapes are rejected, as is a non-positive remaining life.
fn japanese_simple_yield_terms(
    bond: &Bond,
    quote_date: Date,
) -> finstack_quant_core::Result<(f64, f64)> {
    let crate::bond::CashflowSpec::Fixed(spec) = &bond.cashflow_spec else {
        return Err(finstack_quant_core::Error::Validation(
            "Japanese simple yield requires a fixed-coupon bond".to_string(),
        ));
    };
    if !matches!(
        spec.coupon_type,
        finstack_quant_cashflows::builder::CouponType::Cash
    ) || bond.has_custom_cashflows()
        || bond.has_exercise_rights()
    {
        return Err(finstack_quant_core::Error::Validation(
            "Japanese simple yield requires a straight level cash-pay bullet bond".to_string(),
        ));
    }
    let coupon = spec.rate.to_f64().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "bond '{}' coupon rate {} is not representable as f64",
            bond.id, spec.rate
        ))
    })?;
    let n = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
        quote_date,
        bond.maturity,
        DayCountContext::default(),
    )?;
    if n <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Japanese simple yield requires positive ACT/365F remaining life".to_string(),
        ));
    }
    Ok((coupon, n))
}

/// Japanese simple yield (単利) from a clean price, JSDA convention.
///
/// ```text
/// y = [C + (100 − P) / N] / P
/// ```
///
/// with `C` the annual coupon (% of par), `P` the CLEAN price (% of par) and
/// `N` the ACT/365F remaining life in years from `quote_date`. Accrued
/// interest plays no part in the formula.
///
/// # Arguments
///
/// * `bond` - Bullet fixed-rate bond supplying the coupon and maturity.
/// * `quote_date` - Settlement/quote date from which `N` is measured.
/// * `clean_price_pct` - Clean price as a percentage of par (e.g. `98.5`);
///   must be positive.
pub(crate) fn japanese_simple_yield(
    bond: &Bond,
    quote_date: Date,
    clean_price_pct: f64,
) -> finstack_quant_core::Result<f64> {
    let (coupon, n) = japanese_simple_yield_terms(bond, quote_date)?;
    if !clean_price_pct.is_finite() || clean_price_pct <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Japanese simple yield requires a positive clean price (got {clean_price_pct})"
        )));
    }
    let y = (100.0 * coupon + (100.0 - clean_price_pct) / n) / clean_price_pct;
    if !y.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Japanese simple yield produced non-finite value {y}"
        )));
    }
    // Verify clean-price repricing residual (VALUATIONS-BONDS-10 §6).
    let denom = 1.0 + y * n;
    let num = 1.0 + coupon * n;
    if !denom.is_finite() || denom <= 0.0 || !num.is_finite() || num <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Japanese simple yield violates positive growth-term domain".to_string(),
        ));
    }
    let repriced_clean = 100.0 * num / denom;
    let tol = 1e-8 * clean_price_pct.max(1.0);
    if !repriced_clean.is_finite() || (repriced_clean - clean_price_pct).abs() > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Japanese simple yield failed clean-price residual gate: repriced={repriced_clean}, target={clean_price_pct}, tol={tol}"
        )));
    }
    Ok(y)
}

/// Clean price (% of par) from a Japanese simple yield (単利), the exact
/// inverse of [`japanese_simple_yield`]:
///
/// ```text
/// P = 100 · (1 + C·N) / (1 + y·N)
/// ```
///
/// This is not a discount-factor convention and must not be used as
/// [`df_from_yield`](super::discounting::df_from_yield) compounding.
///
/// # Arguments
///
/// * `bond` - Bullet fixed-rate bond supplying the coupon and maturity.
/// * `quote_date` - Settlement/quote date from which ACT/365F remaining life
///   `N` is measured to `bond.maturity`.
/// * `simple_yield` - Tokyo simple yield as a decimal (e.g. `0.02` for 2%).
pub(crate) fn clean_price_from_japanese_simple_yield(
    bond: &Bond,
    quote_date: Date,
    simple_yield: f64,
) -> finstack_quant_core::Result<f64> {
    let (coupon, n) = japanese_simple_yield_terms(bond, quote_date)?;
    let denom = 1.0 + simple_yield * n;
    if denom <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Japanese simple yield denominator (1 + y*n) = {denom} is non-positive for y={simple_yield}, n={n}"
        )));
    }
    let clean_pct = 100.0 * (1.0 + coupon * n) / denom;
    if clean_pct <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Japanese simple yield implies a non-positive clean price".to_string(),
        ));
    }
    Ok(clean_pct)
}
