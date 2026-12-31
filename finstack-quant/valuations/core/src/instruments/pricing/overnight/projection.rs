//! Overnight-RFR coupon projection implementation.

use crate::instruments::pricing::default_rate_calendar_id;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor,
    adjust, calendar_by_id_strict,
};

use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::elementary::log1p;
use finstack_quant_core::math::scale_mul_exp;
use finstack_quant_core::math::summation::NeumaierAccumulator;

/// Curve source used to project future overnight fixings.
#[derive(Clone, Copy)]
pub enum OvernightProjectionCurve<'a> {
    /// Explicit overnight forward curve.
    Forward(&'a ForwardCurve),
    /// Single-curve OIS fallback projected from discount factors.
    Discount(&'a dyn Discounting),
}

impl OvernightProjectionCurve<'_> {
    /// Project an annualized simple overnight rate over `[obs_start, obs_end)`
    /// using a precomputed accrual year fraction.
    ///
    /// # Arguments
    ///
    /// * `obs_start` - Start date of the overnight observation interval.
    /// * `obs_end` - Exclusive end date of the observation interval (`obs_end > obs_start`).
    /// * `rate_accrual` - Positive, finite day-count fraction matching the
    ///   projection curve's annualization basis for `[obs_start, obs_end)`.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `rate_accrual` is not positive/finite,
    /// `obs_end <= obs_start`, or `obs_start` precedes a forward curve's base
    /// date (in which case a historical fixing must be supplied).
    pub fn projected_rate(&self, obs_start: Date, obs_end: Date, rate_accrual: f64) -> Result<f64> {
        if !rate_accrual.is_finite() || rate_accrual <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight projection requires positive curve time and index accrual for \
                 {obs_start} -> {obs_end}"
            )));
        }
        if obs_end <= obs_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight projection requires an ordered observation window for \
                 {obs_start} -> {obs_end}"
            )));
        }
        match *self {
            Self::Forward(forward) => forward.rate_between_dates(obs_start, obs_end, rate_accrual),
            Self::Discount(discount) => {
                Ok((1.0 / discount.df_between_dates(obs_start, obs_end)? - 1.0) / rate_accrual)
            }
        }
    }
}

/// Inputs for one compounded overnight coupon projection.
pub struct OvernightCouponProjectionInput<'a> {
    /// Whether the benchmark release scheduled for the valuation date is available.
    pub published_today: bool,
    /// Projection source for future observations.
    pub curve: OvernightProjectionCurve<'a>,
    /// Historical fixing series for observations before `as_of`.
    pub fixings: Option<&'a ScalarTimeSeries>,
    /// Fixing/index identifier used in missing-fixing errors.
    pub fixing_id: &'a str,
    /// Valuation date separating realized and projected observations.
    pub as_of: Date,
    /// Contractual accrual start.
    pub accrual_start: Date,
    /// Contractual accrual end.
    pub accrual_end: Date,
    /// Whether `accrual_end` is the instrument's contractual termination date;
    /// `None` when the caller has no schedule fact, which 30E/360 ISDA rejects.
    /// Only an interval ending on `accrual_end` inherits this status.
    pub end_is_termination_date: Option<bool>,
    /// Day-count basis for each overnight observation.
    pub day_count: DayCount,
    /// Coupon frequency required by context-sensitive day-count conventions.
    pub coupon_frequency: Option<Tenor>,
    /// Actual full coupon boundaries enclosing the accrual window; ACT/365L
    /// preserves this period's denominator when projecting a coupon slice.
    pub coupon_period: (Date, Date),
    /// Shared overnight compounding convention.
    pub compounding: &'a FloatingLegCompounding,
    /// Resolved fixing calendar.
    pub fixing_calendar: &'a dyn HolidayCalendar,
    /// Daily spread included inside each factor, in decimal rate units.
    pub compounded_spread: f64,
    /// When true, emit per-observation product-rule exposures.
    ///
    /// With no loadings, eligible coupons may use the discount identity.
    /// Use [`project_overnight_coupon_daily`] for daily arithmetic with or
    /// without the corresponding observation data.
    pub need_observation_exposures: bool,
}

/// First-order stochastic exposure of one overnight observation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OvernightObservationExposure {
    /// True only for rates projected by the opening curve, excluding exact observations.
    pub projected: bool,
    /// Date on which the overnight rate is observed and fixed.
    pub observation_start: Date,
    /// End of the overnight rate interval.
    pub observation_end: Date,
    /// Projected or realized overnight rate for the interval.
    pub projected_rate: f64,
    /// Day-count fraction used to quote the overnight interval rate.
    pub rate_accrual_year_fraction: f64,
    /// Day-count fraction multiplying this rate in the compounded coupon factor.
    ///
    /// This differs from the quoted-rate accrual under lookback without observation shift.
    pub factor_accrual_year_fraction: f64,
    /// Product-rule derivative of the annualized coupon rate to this interval rate.
    ///
    /// Historical observations carry zero derivative.
    pub coupon_forward_derivative: f64,
}

/// Projected economics of one compounded overnight coupon.
#[derive(Debug, Clone, PartialEq)]
pub struct OvernightCouponProjection {
    /// Equivalent simple annualized coupon rate.
    pub rate: f64,
    /// Coupon accrual fraction recomputed from the adjusted accrual boundaries.
    pub accrual_year_fraction: f64,
    /// Day-count fraction that annualizes the compounded product into `rate`.
    ///
    /// The observation window under an observation shift, which can span a
    /// different number of days; otherwise `accrual_year_fraction`.
    pub observation_year_fraction: f64,
    /// Growth of one unit over the coupon, `1 + rate * accrual_year_fraction`.
    ///
    /// Without an observation shift this is the compounded product
    /// `∏(1 + (rᵢ+s)dᵢ)` itself.
    pub compound_factor: f64,
    /// Derivative of `rate` to a parallel bump of every projected overnight rate.
    pub parallel_forward_sensitivity: f64,
    /// Second derivative of `rate` to the same parallel overnight-rate bump.
    pub parallel_forward_second_sensitivity: f64,
    /// Last distinct overnight observation date determining the coupon.
    pub fixing_date: Date,
    /// Per-observation derivatives used by date-specific stochastic models.
    pub observation_exposures: Vec<OvernightObservationExposure>,
}

impl OvernightCouponProjection {
    /// Raw projections used by the coupon, excluding exact observations.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Contractual overnight benchmark without the fixing namespace.
    /// * `as_of` - Opening valuation date of this coupon projection.
    /// * `source` - Identifier of the selected projection curve.
    pub fn projected_fixings(
        &self,
        index_id: &str,
        as_of: Date,
        source: &str,
    ) -> Result<Vec<ProjectedFixing>> {
        self.observation_exposures
            .iter()
            .filter(|row| row.projected)
            .map(|row| {
                ProjectedFixing::new(
                    index_id,
                    row.observation_start,
                    row.projected_rate,
                    as_of,
                    source,
                )
            })
            .collect()
    }

    /// Cash coupon from a compounded overnight projection plus an arithmetic spread.
    ///
    /// Index interest is `N × (compound_factor − 1)`. The spread accrues on the
    /// projector's holiday-adjusted year fraction, not the unadjusted schedule
    /// fraction. IRS, XCCY, TRS, and basis-swap overnight legs must use this
    /// helper so coupon amounts cannot drift apart.
    ///
    /// # Arguments
    ///
    /// * `notional` - Leg notional in currency units. Sign is the caller's
    ///   responsibility; this method returns an unsigned economic amount.
    /// * `spread` - Arithmetic spread in decimal rate units (not basis points).
    pub fn coupon_amount(&self, notional: f64, spread: f64) -> f64 {
        notional * (self.compound_factor - 1.0) + notional * spread * self.accrual_year_fraction
    }
}

/// Resolve the explicit or currency-standard fixing calendar for an RFR coupon.
pub fn resolve_overnight_fixing_calendar(
    calendar_id: Option<&str>,
    currency: Currency,
    instrument_label: &str,
) -> Result<&'static dyn HolidayCalendar> {
    let default_id = default_rate_calendar_id(currency);
    let id = calendar_id.or(default_id).ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{instrument_label} requires an explicit overnight fixing calendar for {currency}"
        ))
    })?;
    calendar_by_id_strict(id)
}

/// Roll an overnight coupon's accrual start and end on the leg's own coupon calendar.
///
/// Schedules built with unadjusted accrual dates need this roll before daily
/// compounding; dates already rolled on the same calendar do not move. A boundary
/// may still be a day without a fixing: SOFR is not published on Good Friday, when
/// New York is open. The projector then clips that fixing's weight to the coupon.
///
/// # Arguments
///
/// * `accrual_start` - First accrual date of the coupon, rolled or unrolled.
/// * `accrual_end` - Exclusive end date of the coupon, rolled or unrolled.
/// * `business_day_convention` - The leg's roll convention for both dates.
/// * `calendar` - Calendar the leg's coupon and payment dates roll on. The fixing
///   calendar is wrong here: it would move this leg's accrual off the other leg's.
///
/// # Errors
///
/// Returns an error when `calendar` does not cover a date or a roll leaves its range.
pub fn adjust_overnight_accrual_boundaries(
    accrual_start: Date,
    accrual_end: Date,
    business_day_convention: BusinessDayConvention,
    calendar: &dyn HolidayCalendar,
) -> Result<(Date, Date)> {
    Ok((
        adjust(accrual_start, business_day_convention, calendar)?,
        adjust(accrual_end, business_day_convention, calendar)?,
    ))
}

fn shifted_observation_days(compounding: &FloatingLegCompounding) -> Result<(i32, bool)> {
    match compounding {
        FloatingLegCompounding::Simple | FloatingLegCompounding::SimpleAverage => {
            let tag = finstack_quant_core::wire::serde_tag(compounding)?;
            Err(finstack_quant_core::Error::Validation(format!(
                "Overnight coupon projection requires a compounded convention, not {tag}"
            )))
        }
        FloatingLegCompounding::CompoundedInArrears { lookback_days } => {
            Ok((i32_days(*lookback_days)?, false))
        }
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
            Ok((i32_days(*shift_days)?, true))
        }
        FloatingLegCompounding::CompoundedWithRateCutoff { .. } => Ok((0, false)),
    }
}

/// Convert a business-day count to the signed day arithmetic used here.
fn i32_days(days: u32) -> Result<i32> {
    i32::try_from(days).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "overnight compounding day count {days} exceeds i32::MAX"
        ))
    })
}

fn cutoff_days(compounding: &FloatingLegCompounding) -> Result<Option<i32>> {
    match compounding {
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } if *cutoff_days > 0 => {
            let days = i32_days(*cutoff_days)?;
            days.checked_add(1).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "overnight rate cutoff {cutoff_days} overflows i32"
                ))
            })?;
            Ok(Some(days))
        }
        _ => Ok(None),
    }
}

fn discount_identity_eligible(input: &OvernightCouponProjectionInput<'_>) -> Result<bool> {
    Ok(input.accrual_start > input.as_of
        && !input.need_observation_exposures
        && input.compounded_spread == 0.0
        && matches!(input.curve, OvernightProjectionCurve::Discount(_))
        && matches!(
            input.compounding,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
        )
        // A partial weekend or holiday slice uses only part of the full fixing's weight.
        && input.fixing_calendar.is_business_day(input.accrual_start)?
        && input.fixing_calendar.is_business_day(input.accrual_end)?)
}

pub(super) fn last_overnight_observation(
    start: Date,
    end: Date,
    calendar: &dyn HolidayCalendar,
) -> Result<Date> {
    if end <= start {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Overnight identity has a non-positive observation window {start} -> {end}"
        )));
    }
    end.add_business_days(-1, calendar)
}

fn projection_from_compound_factor(
    compound_factor: f64,
    accrual_year_fraction: f64,
    fixing_date: Date,
) -> Result<OvernightCouponProjection> {
    if !compound_factor.is_finite() || compound_factor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Overnight compound product must remain finite and positive, got {compound_factor}"
        )));
    }
    let rate = (compound_factor - 1.0) / accrual_year_fraction;
    if !rate.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Overnight coupon rate and sensitivities must remain finite".into(),
        ));
    }
    Ok(OvernightCouponProjection {
        rate,
        accrual_year_fraction,
        observation_year_fraction: accrual_year_fraction,
        compound_factor,
        parallel_forward_sensitivity: 0.0,
        parallel_forward_second_sensitivity: 0.0,
        fixing_date,
        observation_exposures: Vec::new(),
    })
}

fn discount_compound_factor(discount: &dyn Discounting, start: Date, end: Date) -> Result<f64> {
    let df = discount.df_between_dates(start, end)?;
    if !df.is_finite() || df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Overnight discount identity requires a positive DF ratio for {start} -> {end}, got {df}"
        )));
    }
    Ok(1.0 / df)
}

fn project_overnight_coupon_discount_identity(
    input: OvernightCouponProjectionInput<'_>,
    accrual_year_fraction: f64,
) -> Result<OvernightCouponProjection> {
    let OvernightProjectionCurve::Discount(discount) = input.curve else {
        return Err(finstack_quant_core::Error::Internal(
            "discount identity selected without a discount curve".into(),
        ));
    };

    let compound_factor =
        discount_compound_factor(discount, input.accrual_start, input.accrual_end)?;
    let fixing_date = last_overnight_observation(
        input.accrual_start,
        input.accrual_end,
        input.fixing_calendar,
    )?;
    projection_from_compound_factor(compound_factor, accrual_year_fraction, fixing_date)
}

/// Narrow `end_is_termination_date` to the final interval of `[_, accrual_end)`.
///
/// Only an interval ending on `accrual_end` keeps the coupon's contractual
/// termination status; every other interval end is ordinary.
///
/// # Arguments
///
/// * `context` - Base coupon day-count context.
/// * `interval_end` - Exclusive end date of the current observation sub-interval.
/// * `accrual_end` - Exclusive end date of the full coupon accrual period.
pub fn interval_context<'a>(
    context: DayCountContext<'a>,
    interval_end: Date,
    accrual_end: Date,
) -> DayCountContext<'a> {
    DayCountContext {
        end_is_termination_date: context
            .end_is_termination_date
            .map(|terminal| terminal && interval_end == accrual_end),
        ..context
    }
}

/// Project one compounded overnight coupon and its parallel-forward sensitivity.
///
/// The sensitivity differentiates the complete product, not a simple endpoint
/// forward. Realized fixing factors have zero forward sensitivity; every future
/// factor contributes through the product rule.
///
/// # Arguments
///
/// * `input` - Coupon dates, conventions, fixing state, curve and exposure
///   request. Fully projected discount coupons without loadings can telescope.
pub fn project_overnight_coupon(
    input: OvernightCouponProjectionInput<'_>,
) -> Result<OvernightCouponProjection> {
    project_coupon(input, true, None)
}

/// Compound in observation order, preserving daily rounding even for coupons
/// whose discount factors would telescope. Use this for PVs that must match
/// exported daily cashflows without retaining their observation-level data.
///
/// # Arguments
///
/// * `input` - Coupon dates, day count, curve and fixing state. Set
///   `need_observation_exposures` only for individual risk loadings.
/// * `projected_fixings` - Optional schedule buffer. Appends the raw annualized
///   decimal rate for each observation of `input.fixing_id` in accrual order,
///   excluding exact observations. Unchanged on error.
pub fn project_overnight_coupon_daily(
    input: OvernightCouponProjectionInput<'_>,
    mut projected_fixings: Option<&mut Vec<ProjectedFixing>>,
) -> Result<OvernightCouponProjection> {
    let start = projected_fixings.as_ref().map_or(0, |rows| rows.len());
    let result = project_coupon(input, false, projected_fixings.as_deref_mut());
    if result.is_err()
        && let Some(rows) = projected_fixings
    {
        rows.truncate(start);
    }
    result
}

#[cfg(test)]
thread_local! {
    pub(super) static EXPOSURE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn project_coupon(
    input: OvernightCouponProjectionInput<'_>,
    allow_discount_identity: bool,
    projected_fixings: Option<&mut Vec<ProjectedFixing>>,
) -> Result<OvernightCouponProjection> {
    let day_count_context = DayCountContext {
        calendar: Some(input.fixing_calendar),
        frequency: input.coupon_frequency,
        coupon_period: Some(input.coupon_period),
        end_is_termination_date: input.end_is_termination_date,
        ..DayCountContext::default()
    };
    let accrual_year_fraction =
        input
            .day_count
            .year_fraction(input.accrual_start, input.accrual_end, day_count_context)?;
    if input.accrual_end <= input.accrual_start
        || !accrual_year_fraction.is_finite()
        || accrual_year_fraction <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Invalid overnight coupon accrual {} -> {} with year fraction {}",
            input.accrual_start, input.accrual_end, accrual_year_fraction
        )));
    }
    if !input.compounded_spread.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Compounded overnight spread must be finite".into(),
        ));
    }

    if allow_discount_identity && discount_identity_eligible(&input)? {
        return project_overnight_coupon_discount_identity(input, accrual_year_fraction);
    }

    let (shift_days, shift_dcf) = shifted_observation_days(input.compounding)?;
    let (window_start, window_end, lookback_days) = if shift_dcf {
        (
            input
                .accrual_start
                .add_business_days(-shift_days, input.fixing_calendar)?,
            input
                .accrual_end
                .add_business_days(-shift_days, input.fixing_calendar)?,
            0,
        )
    } else {
        (input.accrual_start, input.accrual_end, shift_days)
    };
    // ISDA annualizes a shifted product over the observation window, then pays
    // that rate on the calculation period's own day-count fraction.
    let shifted = shift_dcf && shift_days > 0;
    let observation_year_fraction = if shifted {
        let fraction = input.day_count.year_fraction(
            window_start,
            window_end,
            interval_context(day_count_context, window_end, input.accrual_end),
        )?;
        if window_end <= window_start || !fraction.is_finite() || fraction <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight coupon {} -> {} has an empty observation window {window_start} -> \
                 {window_end}",
                input.accrual_start, input.accrual_end
            )));
        }
        fraction
    } else {
        accrual_year_fraction
    };
    let cutoff = if let Some(days) = cutoff_days(input.compounding)? {
        let lockout_start = input
            .accrual_end
            .add_business_days(-days, input.fixing_calendar)?;
        let reference_start = lockout_start.add_business_days(-1, input.fixing_calendar)?;
        Some((lockout_start, reference_start, lockout_start))
    } else {
        None
    };

    let publication = finstack_quant_cashflows::builder::RatePublication::resolve(input.fixing_id)?;
    let first_obs_start = adjust(
        window_start,
        BusinessDayConvention::Preceding,
        input.fixing_calendar,
    )?;
    let all_future_projected = lookback_days == 0
        && cutoff.is_none()
        && publication.always_after(first_obs_start, window_end, input.as_of);
    let mut prev_disc_df: Option<(Date, f64)> = None;

    let mut compound_factor = 1.0_f64;
    let mut projected_log_growth = NeumaierAccumulator::new();
    let mut prefix_factor = 1.0;
    let mut factor_derivative = 0.0_f64;
    let mut factor_second_derivative = 0.0_f64;
    let mut fixing_date = None;
    let mut observation_factors = input.need_observation_exposures.then(Vec::new);
    let mut export = projected_fixings;
    let source = match input.curve {
        OvernightProjectionCurve::Forward(curve) => curve.id().as_str(),
        OvernightProjectionCurve::Discount(curve) => curve.id().as_str(),
    };
    let mut date = window_start;
    while date < window_end {
        let next_business_day = date.add_business_days(1, input.fixing_calendar)?;
        let step_end = next_business_day.min(window_end);
        // Only the first step can start on a holiday. The quoted overnight
        // interval stays whole even when the coupon ends partway through it.
        let mut obs_start = if date == window_start {
            first_obs_start
        } else {
            date
        };
        let mut obs_end = next_business_day;
        if lookback_days > 0 {
            obs_start = obs_start.add_business_days(-lookback_days, input.fixing_calendar)?;
            obs_end = obs_start.add_business_days(1, input.fixing_calendar)?;
        }
        if let Some((lockout_start, reference_start, reference_end)) = cutoff
            && date >= lockout_start
        {
            obs_start = reference_start;
            obs_end = reference_end;
        }
        if obs_end <= obs_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight observation period is not positive after adjustment: \
                 {obs_start} -> {obs_end}"
            )));
        }
        let (dcf_start, dcf_end) = (date, step_end);
        let dcf = input.day_count.year_fraction(
            dcf_start,
            dcf_end,
            interval_context(day_count_context, dcf_end, input.accrual_end),
        )?;
        if !dcf.is_finite() || dcf <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight observation has non-positive day-count fraction for \
                 {dcf_start} -> {dcf_end}"
            )));
        }
        let rate_accrual_year_fraction = if (dcf_start, dcf_end) == (obs_start, obs_end) {
            dcf
        } else {
            let yf = input.day_count.year_fraction(
                obs_start,
                obs_end,
                interval_context(day_count_context, obs_end, input.accrual_end),
            )?;
            if !yf.is_finite() || yf <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Overnight rate interval has non-positive day-count fraction for \
                     {obs_start} -> {obs_end}"
                )));
            }
            yf
        };

        let fixing = if all_future_projected {
            None
        } else {
            let release = publication.date(obs_start)?;
            finstack_quant_cashflows::builder::observed_published_fixing(
                obs_start,
                release,
                input.fixings,
                input.fixing_id,
                input.as_of,
                input.published_today,
            )?
        };
        let (rate, rate_sensitivity) = match fixing {
            Some(rate) => (rate, 0.0),
            None => {
                let projected = match input.curve {
                    OvernightProjectionCurve::Discount(disc) => {
                        let df_start = match prev_disc_df {
                            Some((prev_date, df)) if prev_date == obs_start => df,
                            _ => disc.df_on_date(obs_start)?,
                        };
                        let df_end = disc.df_on_date(obs_end)?;
                        prev_disc_df = Some((obs_end, df_end));
                        let rel_df = df_end / df_start;
                        if !rel_df.is_finite() || rel_df <= 0.0 {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "Invalid relative discount factor from {obs_start} to {obs_end}: {rel_df}"
                            )));
                        }
                        (1.0 / rel_df - 1.0) / rate_accrual_year_fraction
                    }
                    curve @ OvernightProjectionCurve::Forward(_) => {
                        curve.projected_rate(obs_start, obs_end, rate_accrual_year_fraction)?
                    }
                };
                (projected, 1.0)
            }
        };
        if !rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight observation rate must be finite for {obs_start} -> {obs_end}, got \
                 {rate}"
            )));
        }
        let increment = (rate + input.compounded_spread) * dcf;
        let factor = 1.0 + increment;
        if !factor.is_finite() || factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight compounding factor must be finite and positive for \
                 {obs_start} -> {obs_end}, got {factor}"
            )));
        }
        factor_second_derivative =
            factor_second_derivative * factor + 2.0 * factor_derivative * dcf * rate_sensitivity;
        factor_derivative = factor_derivative * factor + compound_factor * dcf * rate_sensitivity;
        if !factor_derivative.is_finite() || !factor_second_derivative.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Overnight compound sensitivities must remain finite".into(),
            ));
        }
        // A forward curve supplies a simple rate from the unrounded
        // factor difference. Preserve that increment across the projected
        // observations. A discount projection already starts from a
        // rounded gross DF ratio. Realized fixings are curve-independent.
        if fixing.is_none() && matches!(input.curve, OvernightProjectionCurve::Forward(_)) {
            projected_log_growth.add(log1p(increment))?;
            compound_factor = scale_mul_exp(prefix_factor, projected_log_growth.get_total()?)?;
        } else {
            compound_factor *= factor;
            prefix_factor = compound_factor;
            projected_log_growth = NeumaierAccumulator::new();
        }
        if !compound_factor.is_finite() || compound_factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight compound product must remain finite and positive, got \
                 {compound_factor}"
            )));
        }
        if fixing.is_none()
            && let Some(rows) = &mut export
        {
            rows.push(ProjectedFixing::new(
                input.fixing_id,
                obs_start,
                rate,
                input.as_of,
                source,
            )?);
        }
        if let Some(ref mut factors) = observation_factors {
            factors.push((
                obs_start,
                obs_end,
                rate,
                rate_accrual_year_fraction,
                dcf,
                factor,
                rate_sensitivity,
            ));
        }
        fixing_date = Some(fixing_date.map_or(obs_start, |current: Date| current.max(obs_start)));
        date = step_end;
    }

    let observation_exposures = if let Some(observation_factors) = observation_factors {
        #[cfg(test)]
        EXPOSURE_BUILDS.set(EXPOSURE_BUILDS.get() + 1);
        let mut prefixes = Vec::with_capacity(observation_factors.len() + 1);
        prefixes.push(1.0);
        for observation in &observation_factors {
            prefixes.push(prefixes.last().copied().unwrap_or(1.0) * observation.5);
        }
        let mut suffixes = vec![1.0; observation_factors.len() + 1];
        for index in (0..observation_factors.len()).rev() {
            suffixes[index] = suffixes[index + 1] * observation_factors[index].5;
        }
        observation_factors
            .iter()
            .enumerate()
            .map(
                |(
                    index,
                    &(
                        observation_start,
                        observation_end,
                        projected_rate,
                        rate_accrual_year_fraction,
                        factor_dcf,
                        _,
                        rate_sensitivity,
                    ),
                )| OvernightObservationExposure {
                    projected: rate_sensitivity != 0.0,
                    observation_start,
                    observation_end,
                    projected_rate,
                    rate_accrual_year_fraction,
                    factor_accrual_year_fraction: factor_dcf,
                    coupon_forward_derivative: factor_dcf
                        * prefixes[index]
                        * suffixes[index + 1]
                        * rate_sensitivity
                        / observation_year_fraction,
                },
            )
            .collect()
    } else {
        Vec::new()
    };

    let rate = (compound_factor - 1.0) / observation_year_fraction;
    let compound_factor = if shifted {
        1.0 + rate * accrual_year_fraction
    } else {
        compound_factor
    };
    let parallel_forward_sensitivity = factor_derivative / observation_year_fraction;
    let parallel_forward_second_sensitivity = factor_second_derivative / observation_year_fraction;
    if !rate.is_finite()
        || !parallel_forward_sensitivity.is_finite()
        || !parallel_forward_second_sensitivity.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "Overnight coupon rate and sensitivities must remain finite".into(),
        ));
    }

    Ok(OvernightCouponProjection {
        rate,
        accrual_year_fraction,
        observation_year_fraction,
        compound_factor,
        parallel_forward_sensitivity,
        parallel_forward_second_sensitivity,
        fixing_date: fixing_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Overnight coupon projection produced no observation periods".into(),
            )
        })?,
        observation_exposures,
    })
}
