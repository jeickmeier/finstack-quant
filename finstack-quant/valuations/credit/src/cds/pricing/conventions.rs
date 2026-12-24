//! Hazard-time conversion, settlement dates, ISDA integration boundaries and
//! recovery-consistency checks shared by the CDS pricer.

use crate::constants::credit;
use finstack_quant_core::dates::{Date, DateExt, DayCount, HolidayCalendar};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::constants::TRADING_DAYS_PER_YEAR;
use time::Duration;

/// Tolerance for recovery-rate consistency between the CDS instrument and the
/// hazard curve. Quoted recoveries are typically ≤4 decimals (40 bp resolution),
/// so anything beyond 1e-6 is an actual configuration mismatch.
const RECOVERY_CONSISTENCY_TOL: f64 = 1e-6;

/// Ensure the CDS protection-leg recovery rate matches the recovery used to
/// bootstrap the hazard curve.
///
/// The ISDA Standard Model requires the same R in both legs: λ was bootstrapped
/// under `R_bootstrap`, and the protection-leg multiplier (1 − R_pricing) must
/// agree. If they diverge by more than [`RECOVERY_CONSISTENCY_TOL`], the
/// protection-leg PV is silently mis-scaled. This is a configuration bug, not
/// a legitimate use case, so we surface it as a hard error at the pricer entry.
#[inline]
pub(in crate::cds) fn validate_recovery_consistency(
    cds_recovery: f64,
    surv: &HazardCurve,
) -> Result<()> {
    let curve_recovery = surv.recovery_rate();
    if (cds_recovery - curve_recovery).abs() > RECOVERY_CONSISTENCY_TOL {
        return Err(Error::Validation(format!(
            "CDS recovery rate ({}) differs from the hazard curve's bootstrap \
             recovery ({}) by more than {:.0e}. The ISDA Standard Model requires \
             the same R in both legs; pricing with mismatched recoveries silently \
             mis-scales the protection leg. Re-bootstrap the curve with the \
             trade's recovery, or use the curve's recovery on the trade.",
            cds_recovery, curve_recovery, RECOVERY_CONSISTENCY_TOL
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

/// Inverse mapping from hazard-curve time (years) to a calendar date.
///
/// Walks calendar days from `surv.base_date()` until the hazard-curve
/// day-count year-fraction matches `t` to within one calendar day. This is
/// exact for `Act/360`/`Act/365F` (the existing fast path) and *correct* for
/// `30/360`, `30E/360`, `Bus/252`, `ActAct*` — where the previous fixed
/// `days_per_year` inverse drifted by tens of days at multi-year horizons.
///
/// Why it matters: the returned date is then used with
/// [`Discounting::df_between_dates`] on the *discount* curve. When
/// `surv.day_count() != disc.day_count()`, an off-by-N-days inverse
/// mis-attributes the discount lookup, shifting CDS protection-leg PV by tens
/// of dollars per million on cross-currency or mixed-convention setups. See C2
/// in the calibration code review.
///
/// Convergence: starts from a `365.25`-days-per-year estimate and refines
/// using forward differences on the supplied day-count. Almost always
/// terminates in 1-2 iterations; capped at 30 to bound worst-case cost on
/// non-monotone day-counts (none of the supported conventions exhibit this).
#[inline]
pub(crate) fn date_from_hazard_time(surv: &HazardCurve, t: f64) -> Result<Date> {
    if !t.is_finite() {
        return Err(Error::Validation(format!(
            "hazard-curve time must be finite, got {t}"
        )));
    }
    let t = t.max(0.0);
    if t == 0.0 {
        return Ok(surv.base_date());
    }
    let day_count = surv.day_count();
    let base = surv.base_date();

    // Fast paths: Act/360 and Act/365F have exact closed-form inverses.
    match day_count {
        DayCount::Act360 => return Ok(base + Duration::days((t * 360.0).round() as i64)),
        DayCount::Act365F => return Ok(base + Duration::days((t * 365.0).round() as i64)),
        _ => {}
    }

    // Universal path: start from a generous 365.25 d/y estimate, then
    // refine using forward differences. For 30/360 this typically
    // converges in 1 step; for Bus/252 (which depends on the hazard
    // curve's holiday calendar) it uses the curve's own day-count context.
    let mut date = base + Duration::days((t * 365.25).round() as i64);
    let ctx = surv.day_count_context();
    for _ in 0..30 {
        let Ok(yf) = day_count.year_fraction(base, date, ctx) else {
            return Ok(date);
        };
        let err_days = ((t - yf) * 365.25).round() as i64;
        if err_days == 0 {
            break;
        }
        date += Duration::days(err_days);
    }
    Ok(date)
}

/// Resolve settlement date for a default occurring on `default_date`.
///
/// With a holiday calendar the `settlement_delay` business days are applied
/// exactly via [`DateExt::add_business_days`]. Without a calendar the delay
/// is approximated as calendar days (`settlement_delay · 365 / 252`, the US
/// business-day year); the raw calendar-day jump can land on a weekend, so
/// the result is then rolled forward to the next weekday
/// (`BusinessDayConvention::Following`, weekends only). A settlement date is
/// by definition a business day — the previous implementation could return
/// a Saturday or Sunday.
#[inline]
pub(super) fn settlement_date(
    default_date: Date,
    settlement_delay: u16,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<Date> {
    if settlement_delay == 0 {
        return Ok(default_date);
    }

    if let Some(cal) = calendar {
        return default_date.add_business_days(settlement_delay as i32, cal);
    }

    // Fallback: approximate business days into calendar days, then roll the
    // result forward off any weekend so settlement always lands on a weekday.
    let delay_days = ((settlement_delay as f64)
        * finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR
        / TRADING_DAYS_PER_YEAR)
        .round() as i64;
    let mut settle = default_date + Duration::days(delay_days);
    while settle.is_weekend() {
        settle += Duration::days(1);
    }
    Ok(settle)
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
    boundaries.dedup_by(|a, b| (*a - *b).abs() <= ZERO_TOLERANCE);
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

/// Compute conditional survival probability: S(date | survived to as_of).
/// Returns S(t_date) / S(t_asof) where times are computed using hazard curve's day-count.
///
/// Uses `credit::SURVIVAL_PROBABILITY_FLOOR` to prevent division by near-zero
/// values that could produce inf/NaN results.
#[inline]
pub(super) fn sp_cond_to_with_asof(
    surv: &HazardCurve,
    as_of: Date,
    date: Date,
    sp_asof: f64,
) -> Result<f64> {
    if date <= as_of {
        return Ok(1.0);
    }
    if sp_asof > credit::SURVIVAL_PROBABILITY_FLOOR {
        Ok(1.0 - surv.conditional_default_prob_on_dates(as_of, date)?)
    } else {
        Ok(0.0) // Already defaulted (or effectively defaulted) by as_of
    }
}

/// Compute conditional survival probability: S(date | survived to as_of).
/// Returns S(t_date) / S(t_asof) where times are computed using hazard curve's day-count.
///
/// Uses `credit::SURVIVAL_PROBABILITY_FLOOR` to prevent division by near-zero
/// values that could produce inf/NaN results.
#[inline]
pub(super) fn sp_cond_to(surv: &HazardCurve, as_of: Date, date: Date) -> Result<f64> {
    if date <= as_of {
        return Ok(1.0);
    }
    sp_cond_to_with_asof(surv, as_of, date, surv.sp_on_date(as_of)?)
}
