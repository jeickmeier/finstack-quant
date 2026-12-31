//! Hazard-time conversion, settlement dates, ISDA integration boundaries and
//! recovery-consistency checks shared by the CDS pricer.

use finstack_quant_core::dates::{Date, DateExt, DayCount, HolidayCalendar};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use time::Duration;

/// Require the exact recovery used to construct the hazard source.
/// Approximate agreement can hide a stale or partially shocked trade.
#[inline]
pub(crate) fn validate_hazard_terms(
    currency: finstack_quant_core::currency::Currency,
    cds_recovery: f64,
    surv: &HazardCurve,
) -> Result<()> {
    if let Some(source_currency) = surv.currency()
        && source_currency != currency
    {
        return Err(Error::Validation(format!(
            "CDS currency {currency} differs from hazard curve currency {source_currency}"
        )));
    }
    let curve_recovery = surv.recovery_rate();
    crate::legs::validate_positive_lgd_recovery(cds_recovery)?;
    if (cds_recovery - curve_recovery).abs() > 0.0 {
        return Err(Error::Validation(format!(
            "CDS recovery rate ({cds_recovery}) differs from the hazard curve's bootstrap recovery ({curve_recovery}). Re-bootstrap the curve with the trade's recovery."
        )));
    }
    Ok(())
}

// These helpers ensure we use the correct day-count conventions:
// - For discounting: use the discount curve's day-count convention
// - For survival: use the hazard curve's day-count convention
// - For accrual: use the instrument's premium leg day-count convention

/// Compute time from hazard curve's base date using its day-count and calendar context.
#[inline]
pub(crate) fn haz_t(surv: &HazardCurve, date: Date) -> Result<f64> {
    surv.day_count()
        .year_fraction(surv.base_date(), date, surv.day_count_context())
}

/// Map a named-convention grid boundary to its nearest calendar date.
/// Actual-day clocks round directly. Other clocks bracket the target with
/// dated year fractions, retaining the curve calendar and propagating
/// failures. Ties select the upper date, consistent with actual-day clocks.
#[inline]
pub(crate) fn date_from_hazard_time(surv: &HazardCurve, t: f64) -> Result<Date> {
    if !t.is_finite() {
        return Err(Error::Validation(format!(
            "hazard-curve time must be finite, got {t}"
        )));
    }
    let base = surv.base_date();
    if t <= 0.0 {
        return Ok(base);
    }
    let max_days = (Date::MAX - base).whole_days();
    let outside = || Error::Validation(format!("CDS hazard time {t} exceeds the date range"));
    let date_at = |days: i64| {
        if days > max_days {
            return Err(outside());
        }
        base.checked_add(Duration::days(days)).ok_or_else(outside)
    };
    match surv.day_count() {
        DayCount::Act360 => return date_at((t * 360.0).round() as i64),
        DayCount::Act365F => return date_at((t * 365.0).round() as i64),
        _ => {}
    }

    let mut lower = 0;
    let mut upper = ((t * 365.25).ceil() as i64).max(1).min(max_days);
    let mut low_time = 0.0;
    let mut high_time = haz_t(surv, date_at(upper)?)?;
    while high_time < t {
        if upper == max_days {
            return Err(outside());
        }
        lower = upper;
        low_time = high_time;
        upper = (upper * 2).min(max_days);
        high_time = haz_t(surv, date_at(upper)?)?;
    }
    while upper - lower > 1 {
        let mid = lower + (upper - lower) / 2;
        let mid_time = haz_t(surv, date_at(mid)?)?;
        if mid_time < t {
            lower = mid;
            low_time = mid_time;
        } else {
            upper = mid;
            high_time = mid_time;
        }
    }
    if t - low_time < high_time - t {
        return date_at(lower);
    }
    // Bisection finds the first date on the upper plateau. Select its last
    // date to respect the upper-date tie break (e.g. Mar 31 and Apr 1
    // have the same 30/360 time measured from Jan 1).
    while upper < max_days
        && haz_t(surv, date_at(upper + 1)?)?
            .total_cmp(&high_time)
            .is_eq()
    {
        upper += 1;
    }
    date_at(upper)
}

/// Resolve settlement date for a default occurring on `default_date`.
///
/// Zero lag returns `default_date` unchanged (contemporaneous settlement).
/// A positive `settlement_delay` requires an explicit holiday calendar (use
/// `"weekends_only"` for weekday-only settlement) and advances strictly after
/// `default_date` via [`DateExt::add_business_days`].
#[inline]
pub(crate) fn settlement_date(
    default_date: Date,
    settlement_delay: u16,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<Date> {
    if settlement_delay == 0 {
        return Ok(default_date);
    }

    let cal = calendar.ok_or_else(|| {
        Error::Validation(format!(
            "CDS default settlement_delay={settlement_delay} requires an explicit settlement \
             calendar on premium_leg.calendar_id (use \"weekends_only\" for a weekday-only \
             calendar, or set settlement_delay=0 for payment at default)"
        ))
    })?;
    default_date.add_business_days(settlement_delay as i32, cal)
}

/// Bloomberg DOCS 2057273 §3 protection-leg integration spec: "the
/// timeline from T to TM is discretized into segments that are
/// sufficiently small to justify constant forward discounting rates and
/// constant hazard rate on each segment (and in no case longer than any
/// accrual period of the premium leg)."
///
/// `25` sub-steps per year (matching FinancePy's `GLOB_NUM_STEPS_PER_YEAR`,
/// Bloomberg parity), giving ~14-day resolution: ~750 sub-windows for a 30Y
/// CDS. This is finer than any coupon period (~91 days) and finer than
/// typical discount-curve knot spacings, so within each segment both `r` and
/// `λ` are effectively constant under any reasonable interpolation. Hazard-
/// and discount-curve knots are always inserted as boundaries on top of these
/// sub-steps, so piecewise-constant hazard is honoured.
const PROTECTION_LEG_SUB_STEPS_PER_YEAR: f64 = 25.0;

/// Resolve discount-curve knot times to calendar dates once per curve snapshot.
pub(super) fn discount_knot_dates(disc: &dyn Discounting) -> Result<Vec<Date>> {
    let base = disc.base_date();
    let day_count = disc.day_count();
    let ctx = disc.day_count_context();
    let knot_times = disc.knot_times();
    let mut dates = Vec::with_capacity(knot_times.len());
    let fast_denom = match day_count {
        DayCount::Act365F => Some(365.0),
        DayCount::Act360 => Some(360.0),
        _ => None,
    };
    for &discount_time in knot_times {
        if !discount_time.is_finite() || discount_time < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "CDS discount-curve knot times must be finite and non-negative".into(),
            ));
        }
        if let Some(denom) = fast_denom {
            let approx = (discount_time * denom).round() as i64;
            let cand = base + Duration::days(approx.max(0));
            let t_cand = day_count.year_fraction(base, cand, ctx)?;
            if t_cand >= discount_time
                && (approx <= 0
                    || day_count.year_fraction(base, base + Duration::days(approx - 1), ctx)?
                        < discount_time)
            {
                dates.push(cand);
                continue;
            }
        }
        let mut lo = 0_i64;
        let mut hi = (discount_time * 400.0).ceil() as i64 + 366;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let date = base + Duration::days(mid);
            let t = day_count.year_fraction(base, date, ctx)?;
            if t < discount_time {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        dates.push(base + Duration::days(lo));
    }
    Ok(dates)
}

/// Sorted, de-duplicated integration grid on `[t_start, t_end]` (hazard-curve
/// years) using pre-converted discount knot times on the hazard curve clock.
pub(super) fn isda_standard_model_boundaries_from_disc_haz_times(
    t_start: f64,
    t_end: f64,
    surv: &HazardCurve,
    disc_haz_times: &[f64],
) -> Result<Vec<f64>> {
    let mut boundaries = Vec::with_capacity(surv.len() + disc_haz_times.len() + 2);
    boundaries.push(t_start);
    boundaries.push(t_end);
    boundaries.extend(
        surv.iter_knots()
            .map(|(t, _)| t)
            .filter(|&t| t > t_start && t < t_end),
    );
    for &hazard_time in disc_haz_times {
        if hazard_time > t_start && hazard_time < t_end {
            boundaries.push(hazard_time);
        }
    }
    // Sub-step subdivision per DOCS 2057273 §3.
    let dt = 1.0 / PROTECTION_LEG_SUB_STEPS_PER_YEAR;
    let n_steps = ((t_end - t_start) * PROTECTION_LEG_SUB_STEPS_PER_YEAR).ceil() as usize;
    if n_steps > 0 {
        for i in 1..n_steps {
            let t = t_start + (i as f64) * dt;
            if t > t_start && t < t_end {
                boundaries.push(t);
            }
        }
    }
    // Times come from finite year-fractions on the curve day-counts; NaN here
    // would indicate a corrupt curve and produce silently-wrong PV. Fail fast.
    if !boundaries.iter().all(|t| t.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(
            "CDS integration boundaries must be finite".into(),
        ));
    }
    boundaries.sort_by(f64::total_cmp);
    boundaries.dedup();
    Ok(boundaries)
}

/// Sorted, de-duplicated integration grid on `[t_start, t_end]` (hazard-curve
/// years): the interval ends, every hazard and discount knot inside it, and
/// the [`PROTECTION_LEG_SUB_STEPS_PER_YEAR`] sub-steps.
pub(super) fn isda_standard_model_boundaries(
    t_start: f64,
    t_end: f64,
    surv: &HazardCurve,
    disc: &dyn Discounting,
) -> Result<Vec<f64>> {
    let disc_dates = discount_knot_dates(disc)?;
    let surv_base = surv.base_date();
    let surv_dc = surv.day_count();
    let surv_ctx = surv.day_count_context();
    let mut disc_haz_times = Vec::with_capacity(disc_dates.len());
    for knot_date in disc_dates {
        disc_haz_times.push(surv_dc.signed_year_fraction(surv_base, knot_date, surv_ctx)?);
    }
    isda_standard_model_boundaries_from_disc_haz_times(t_start, t_end, surv, &disc_haz_times)
}

/// Conditional survival from valuation close, independent of the
/// probability of surviving the history before that valuation.
#[inline]
pub(super) fn sp_cond_to(surv: &HazardCurve, as_of: Date, date: Date) -> Result<f64> {
    if date <= as_of {
        return Ok(1.0);
    }
    Ok((-surv.integrated_hazard_between_dates(as_of, date)?).exp())
}
