//! Overnight-RFR coupon projection implementation.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, HolidayCalendar, Tenor,
    adjust, calendar_by_id_strict,
};

use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::elementary::{exp, expm1, log, log1p};
use finstack_quant_core::math::scale_mul_exp;
use finstack_quant_core::math::summation::NeumaierAccumulator;

/// Maximum compiled observation blocks permitted for one overnight coupon.
pub const MAX_OVERNIGHT_BLOCKS: usize = 100_000;

/// Compute the cancellation-free positive log ratio `ln(df_start / df_end)`.
fn discount_log_ratio(df_start: f64, df_end: f64, context: &str) -> Result<f64> {
    if !df_start.is_finite() || df_start <= 0.0 || !df_end.is_finite() || df_end <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} requires finite positive discount factors, got start={df_start}, end={df_end}"
        )));
    }
    if df_start.to_bits() == df_end.to_bits() {
        return Ok(0.0);
    }
    let ratio = df_start / df_end;
    let diff = df_start - df_end;
    if ratio.is_finite() && ratio > 0.5 && ratio < 2.0 && diff.is_finite() {
        Ok(log1p(diff / df_end))
    } else {
        Ok(log(df_start) - log(df_end))
    }
}

/// Compute the simple annualized rate `(df_start / df_end - 1) / alpha` using
/// cancellation-free `log1p`/`expm1` arithmetic with domain and overflow checks.
fn discount_simple_rate_from_factors(
    df_start: f64,
    df_end: f64,
    alpha: f64,
    context: &str,
) -> Result<f64> {
    if !alpha.is_finite() || alpha <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} requires finite positive accrual fraction, got {alpha}"
        )));
    }
    let ell = discount_log_ratio(df_start, df_end, context)?;
    discount_simple_rate_from_log_ratio(ell, alpha, context)
}

fn discount_simple_rate_from_log_ratio(ell: f64, alpha: f64, context: &str) -> Result<f64> {
    if ell == 0.0 {
        return Ok(0.0);
    }
    let growth = expm1(ell);
    let rate = if growth.is_finite() {
        if ell < 0.0 && growth <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} inverse simple growth factor rounded onto zero boundary for ell={ell}"
            )));
        }
        growth / alpha
    } else if ell > 0.0 {
        exp(ell - log(alpha)) - 1.0 / alpha
    } else {
        f64::NAN
    };
    if !rate.is_finite() || rate == 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} simple rate overflowed or underflowed to zero (rate={rate}, ell={ell}, alpha={alpha})"
        )));
    }
    if rate < 0.0 && rate.mul_add(alpha, 1.0) <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} simple rate {rate} with alpha={alpha} hits non-positive gross factor domain"
        )));
    }
    Ok(rate)
}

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
                let df_start = discount.df_on_date(obs_start)?;
                let df_end = discount.df_on_date(obs_end)?;
                discount_simple_rate_from_factors(
                    df_start,
                    df_end,
                    rate_accrual,
                    "OvernightProjectionCurve::Discount",
                )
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
    /// Use [`project_overnight_coupon_daily`] for daily compounding with or
    /// without the corresponding observation-level exposure rows.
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

    /// Aggregate per-block observation exposures into distinct-quote rows,
    /// summing `coupon_forward_derivative` and `factor_accrual_year_fraction`
    /// across repeated references to the same `observation_start` quote (such
    /// as rate-cutoff lockouts).
    pub fn distinct_quote_exposures(&self) -> Vec<OvernightObservationExposure> {
        let mut out: Vec<OvernightObservationExposure> = Vec::new();
        let mut index_by_date = std::collections::HashMap::<Date, usize>::new();
        for &row in &self.observation_exposures {
            if let Some(&idx) = index_by_date.get(&row.observation_start) {
                out[idx].coupon_forward_derivative += row.coupon_forward_derivative;
                out[idx].factor_accrual_year_fraction += row.factor_accrual_year_fraction;
            } else {
                index_by_date.insert(row.observation_start, out.len());
                out.push(row);
            }
        }
        out
    }
}

/// Resolve the explicit or index-registered fixing calendar for an RFR coupon.
///
/// An explicit `calendar_id` always wins and is resolved strictly. When omitted,
/// delegates to [`finstack_quant_cashflows::builder::index_fixing_calendar_id`]
/// so a registered benchmark supplies its own publication calendar (for example,
/// `USD-SOFR` → `"sofr"` rather than `"usny"`), and any unregistered index
/// fixes on weekdays (`"weekends_only"`).
///
/// # Arguments
///
/// * `calendar_id` - Explicit contractual fixing calendar identifier, if supplied.
/// * `index_id` - Exact overnight benchmark identifier (e.g., `"USD-SOFR"`).
/// * `instrument_label` - Instrument label included in error diagnostics.
pub fn resolve_overnight_fixing_calendar(
    calendar_id: Option<&str>,
    index_id: &str,
    instrument_label: &str,
) -> Result<&'static dyn HolidayCalendar> {
    let id = finstack_quant_cashflows::builder::index_fixing_calendar_id(index_id, calendar_id)
        .map_err(|err| {
            finstack_quant_core::Error::Validation(format!(
                "{instrument_label}: failed to resolve overnight fixing calendar for '{index_id}': {err}"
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

#[cfg(test)]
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
///   request. Walks every compiled observation block and computes exact quote
///   derivatives (no discount-identity fast path).
pub fn project_overnight_coupon(
    input: OvernightCouponProjectionInput<'_>,
) -> Result<OvernightCouponProjection> {
    project_coupon(input, None)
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
    let result = project_coupon(input, projected_fixings.as_deref_mut());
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
    // Pre-compile block boundaries and enforce the 100,000-block cap and
    // cutoff bounds (`0 <= k < block_count`) before walking or allocating.
    let mut blocks: Vec<(Date, Date, Date)> = Vec::new();
    let mut scan_date = window_start;
    while scan_date < window_end {
        if blocks.len() >= MAX_OVERNIGHT_BLOCKS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight coupon {} -> {} exceeds {MAX_OVERNIGHT_BLOCKS} compiled observation blocks",
                input.accrual_start, input.accrual_end
            )));
        }
        let next_business_day = scan_date.add_business_days(1, input.fixing_calendar)?;
        let step_end = next_business_day.min(window_end);
        blocks.push((scan_date, step_end, next_business_day));
        scan_date = step_end;
    }
    let block_count = blocks.len();
    let cutoff = if let Some(days) = cutoff_days(input.compounding)? {
        let days_usize = usize::try_from(days).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "overnight rate cutoff {days} must be non-negative"
            ))
        })?;
        if days_usize >= block_count {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Overnight rate cutoff {days_usize} must satisfy 0 <= k < block_count ({block_count})"
            )));
        }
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
    for (date, step_end, next_business_day) in blocks {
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
        let (rate, rate_sensitivity, exact_log_step) = match fixing {
            Some(rate) => (rate, 0.0, None),
            None => {
                let (projected, log_step) = match input.curve {
                    OvernightProjectionCurve::Discount(disc) => {
                        let df_start = match prev_disc_df {
                            Some((prev_date, df)) if prev_date == obs_start => df,
                            _ => disc.df_on_date(obs_start)?,
                        };
                        let df_end = disc.df_on_date(obs_end)?;
                        prev_disc_df = Some((obs_end, df_end));
                        let ell = discount_log_ratio(
                            df_start,
                            df_end,
                            "OvernightProjectionCurve::Discount",
                        )?;
                        let rate = discount_simple_rate_from_log_ratio(
                            ell,
                            rate_accrual_year_fraction,
                            "OvernightProjectionCurve::Discount",
                        )?;
                        let exact_step = (input.compounded_spread == 0.0
                            && rate_accrual_year_fraction.to_bits() == dcf.to_bits())
                        .then_some((df_start, df_end));
                        (rate, exact_step)
                    }
                    curve @ OvernightProjectionCurve::Forward(_) => (
                        curve.projected_rate(obs_start, obs_end, rate_accrual_year_fraction)?,
                        None,
                    ),
                };
                (projected, 1.0, log_step)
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
        // Preserve projected increments via log1p / Neumaier / scale_mul_exp
        // on both forward and discount curve projection branches. For unspread,
        // unclipped discount blocks add `ln(df_start)` and `-ln(df_end)` directly
        // so adjacent shared discount factors cancel bit-for-bit in Neumaier summation.
        if fixing.is_none() {
            if let Some((df_start, df_end)) = exact_log_step {
                projected_log_growth.add(log(df_start))?;
                projected_log_growth.add(-log(df_end))?;
            } else {
                projected_log_growth.add(log1p(increment))?;
            }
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
