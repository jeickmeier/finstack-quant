//! Floating rate projection for the cashflow builder and its consumers.
//!
//! Term and overnight projection, fixing cutoffs, and the gearing/spread/bound
//! arithmetic used by the schedule builder: bonds, term loans, structured
//! coupons and the bond LSMC pricer. Compounded overnight swap-style coupons
//! (IRS, basis, cross-currency, futures, cap/floor, TRS, revolver) project
//! through a separate engine, `finstack_quant_valuations_core::instruments::pricing::overnight`;
//! mirror overnight convention changes in both. See [`super::overnight`].
//!
//! ## Responsibilities
//!
//! - Project forward rates from market curves
//! - Apply floors and caps according to ISDA conventions
//! - Support gearing/leverage on rates
//! - Consistent floor/cap ordering
//!
//! ## API
//!
//! - [`project_floating_rate`]: all-in coupon rate from a resolved forward curve and params
//! - [`project_index_rate`] / [`project_overnight_rate`]: the raw term or overnight index rate
//! - [`observed_index_fixing`]: the realized term or overnight fixing at a valuation cutoff
//! - [`calculate_floating_rate`]: gearing, spread, floors and caps applied to an index rate
//! - [`apply_bp_bounds`]: basis-point floor and cap on a decimal rate
//!
//! ## Formulas
//!
//! ### Gearing Includes Spread (Default)
//! `rate = cap( max( all_in_floor, gearing * ( max(index, floor) + spread ) ) )`
//!
//! ### Gearing Excludes Spread (Affine Model)
//! `rate = cap( max( all_in_floor, (gearing * max(index, floor)) + spread ) )`

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, HolidayCalendar};
use finstack_quant_core::market_data::fixings::{FIXING_PREFIX, require_fixing_value_exact};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;

/// Parameters for floating rate projection.
#[derive(Debug, Clone)]
pub struct FloatingRateParams {
    /// Spread over index in basis points.
    pub spread_bp: f64,

    /// Gearing multiplier (default: 1.0).
    pub gearing: f64,

    /// Whether gearing includes the spread (default: true).
    /// - `true`: `(Index + Spread) * Gearing`
    /// - `false`: `(Index * Gearing) + Spread`
    pub gearing_includes_spread: bool,

    /// Floor on index rate in basis points (applied to index component).
    pub index_floor_bp: Option<f64>,

    /// Cap on index rate in basis points (applied to index component).
    pub index_cap_bp: Option<f64>,

    /// Floor on all-in rate in basis points (Min Coupon).
    pub all_in_floor_bp: Option<f64>,

    /// Cap on all-in rate in basis points (Max Coupon).
    pub all_in_cap_bp: Option<f64>,
}

impl Default for FloatingRateParams {
    fn default() -> Self {
        Self {
            spread_bp: 0.0,
            gearing: 1.0,
            gearing_includes_spread: true,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
        }
    }
}

impl FloatingRateParams {
    /// Validate the floating rate parameters.
    ///
    /// Checks that:
    /// - Spread and gearing are finite numbers
    /// - Gearing is positive (non-zero)
    /// - Floor/cap pairs are not contradictory (floor <= cap)
    ///
    /// # Arguments
    ///
    /// * `self` - Floating-rate quote and floor/cap configuration to validate.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all parameters are valid, otherwise returns an error
    /// describing the validation failure.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when any numeric input is non-finite,
    /// gearing is non-positive, or a floor exceeds its paired cap.
    pub fn validate(&self) -> Result<()> {
        if !self.spread_bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "floating rate spread_bp must be finite".to_string(),
            ));
        }

        if !self.gearing.is_finite() || self.gearing <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "floating rate gearing must be finite and positive".to_string(),
            ));
        }

        for v in [
            self.index_floor_bp,
            self.index_cap_bp,
            self.all_in_floor_bp,
            self.all_in_cap_bp,
        ]
        .into_iter()
        .flatten()
        {
            if !v.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "floating rate caps and floors must be finite".to_string(),
                ));
            }
        }

        if let (Some(floor), Some(cap)) = (self.index_floor_bp, self.index_cap_bp)
            && floor > cap
        {
            return Err(finstack_quant_core::Error::Validation(
                "index floor must not exceed index cap".to_string(),
            ));
        }

        if let (Some(floor), Some(cap)) = (self.all_in_floor_bp, self.all_in_cap_bp)
            && floor > cap
        {
            return Err(finstack_quant_core::Error::Validation(
                "all-in floor must not exceed all-in cap".to_string(),
            ));
        }

        Ok(())
    }
}

impl TryFrom<&crate::builder::specs::FloatingRateSpec> for FloatingRateParams {
    type Error = finstack_quant_core::Error;

    /// Canonical conversion from the serde-level `FloatingRateSpec` (Decimal) to
    /// the projection-level `FloatingRateParams` (f64).
    ///
    /// All numeric fields — including optional floor/cap constraints — error
    /// on `Decimal → f64` conversion failure; a silently dropped constraint
    /// would change coupon economics without notice.
    fn try_from(spec: &crate::builder::specs::FloatingRateSpec) -> Result<Self> {
        spec.validate()?;
        let spread_bp = spec.spread_bp.as_f64();
        let gearing = spec.gearing.as_f64();

        let params = FloatingRateParams {
            spread_bp,
            gearing,
            gearing_includes_spread: spec.gearing_includes_spread,
            index_floor_bp: spec.index_floor_bp.map(|d| d.as_f64()),
            index_cap_bp: spec.index_cap_bp.map(|d| d.as_f64()),
            all_in_floor_bp: spec.all_in_floor_bp.map(|d| d.as_f64()),
            all_in_cap_bp: spec.all_in_cap_bp.map(|d| d.as_f64()),
        };
        params.validate()?;
        Ok(params)
    }
}

/// All-in floating rate after index/all-in floors and caps, gearing, and spread.
///
/// Applies identically to a recorded fixing and a projected rate.
///
/// # Arguments
///
/// * `index_rate` - The underlying index rate (decimal, e.g., 0.03 for 3%)
/// * `params` - Floating rate parameters (spread, gearing, floors, caps)
///
/// # Returns
///
/// The all-in rate as a decimal (e.g., 0.05 for 5%).
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::{calculate_floating_rate, FloatingRateParams};
///
/// let params = FloatingRateParams {
///     spread_bp: 200.0, // 200 bp spread
///     ..Default::default()
/// };
/// let rate = calculate_floating_rate(0.03, &params); // 3% index + 2% spread = 5%
/// assert!((rate - 0.05).abs() < 0.0001);
/// ```
#[inline]
pub fn calculate_floating_rate(index_rate: f64, params: &FloatingRateParams) -> f64 {
    let eff_index = apply_bp_bounds(index_rate, params.index_floor_bp, params.index_cap_bp);
    let rate = if params.gearing_includes_spread {
        (eff_index + params.spread_bp * 1e-4) * params.gearing
    } else {
        (eff_index * params.gearing) + params.spread_bp * 1e-4
    };
    apply_bp_bounds(rate, params.all_in_floor_bp, params.all_in_cap_bp)
}

/// Clamp a decimal rate to optional floor and cap quoted in basis points.
///
/// The floor applies first, then the cap, so a cap below the floor wins
/// (validated specs reject that combination).
///
/// # Arguments
///
/// * `rate` - Decimal rate (`0.05` = 5%).
/// * `floor_bp` - Optional lower bound in basis points.
/// * `cap_bp` - Optional upper bound in basis points.
#[must_use]
#[inline]
pub fn apply_bp_bounds(rate: f64, floor_bp: Option<f64>, cap_bp: Option<f64>) -> f64 {
    let floored = floor_bp.map_or(rate, |floor| rate.max(floor * 1e-4));
    cap_bp.map_or(floored, |cap| floored.min(cap * 1e-4))
}

/// Project the all-in floating rate from a resolved forward curve and coupon parameters.
///
/// Projects the quote over its benchmark value interval, then applies
/// [`calculate_floating_rate`]. Spreads and rate bounds use the contractual
/// convention and are not rescaled.
///
/// # Arguments
///
/// * `fwd` - Resolved forward curve supplying the underlying index rate at the
///   reset date.
/// * `params` - Floating-rate adjustments: spread and gearing plus index and
///   all-in floors or caps, quoted in the documented parameter units.
/// * `accrual_start` - Effective date of the benchmark loan whose rate was requested.
/// * `accrual_end` - Exclusive end of that coupon period, after `accrual_start`.
/// * `accrual_year_fraction` - Finite positive contractual coupon accrual,
///   including any frequency, reference-period, stub, or termination context.
///
/// # Returns
///
/// All-in projected coupon rate as a decimal.
///
/// # Errors
///
/// Returns an error if:
///
/// - `params` fails validation
/// - the accrual window or fraction is invalid, or a required curve-time
///   conversion fails
///
/// # References
///
/// - `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
/// - `docs/REFERENCES.md#hull-options-futures`
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
/// use finstack_quant_core::market_data::term_structures::ForwardCurve;
/// use finstack_quant_core::math::Compounding;
/// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
/// use finstack_quant_cashflows::builder::{project_floating_rate, FloatingRateParams};
/// use time::Month;
///
/// let reset = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
/// let period_end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
///
/// let fwd = ForwardCurve::from_zero_rates(
///     "USD-SOFR-3M",
///     reset,
///     &[(0.0, 0.03), (1.0, 0.04)],
///     Compounding::Continuous,
///     DayCount::Act360,
///     InterpStyle::LogLinear,
///     ExtrapolationPolicy::Extend,
/// )?;
///
/// let params = FloatingRateParams {
///     spread_bp: 200.0, // SOFR + 200 bp
///     ..Default::default()
/// };
/// let accrual = DayCount::Act360.year_fraction(reset, period_end, DayCountContext::default())?;
/// let rate = project_floating_rate(&fwd, &params, reset, period_end, accrual)?;
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn project_floating_rate(
    fwd: &ForwardCurve,
    params: &FloatingRateParams,
    accrual_start: Date,
    accrual_end: Date,
    accrual_year_fraction: f64,
) -> Result<f64> {
    params.validate()?;
    let index_rate = project_index_rate(fwd, accrual_start, accrual_end, accrual_year_fraction)?;
    Ok(calculate_floating_rate(index_rate, params))
}

/// Recorded term or overnight index fixing at a valuation cutoff.
///
/// A fixing is required after its registered publication date. On that date, the
/// caller selects the benchmark release phase. Before release, the query projects.
/// Dates after `as_of` always return `None`, even if the series contains a
/// future observation. The forward curve's base date does not set this cutoff.
///
/// # Arguments
///
/// * `observation_date` - Contractual index value date (term reset or
///   overnight observation), without carrying earlier observations forward.
/// * `fixings` - Optional recorded `FIXING:{index_id}` series of decimal
///   annual rates. Missing exact historical observations are errors.
/// * `index_id` - Index identifier used for canonical-series guidance
///   and error diagnostics; this function does not look up a forward curve.
/// * `as_of` - Valuation date separating realized from projected observations.
/// * `published_today` - Whether this benchmark has released the observation scheduled for `as_of`.
///
/// # Errors
///
/// Returns a validation error when an observation before `as_of` has no
/// exact fixing, whether the series is absent or incomplete.
pub fn observed_index_fixing(
    observation_date: Date,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> Result<Option<f64>> {
    observed_published_fixing(
        observation_date,
        super::rate_publication_date(index_id, observation_date)?,
        fixings,
        index_id,
        as_of,
        published_today,
    )
}

/// Resolve an eligible exact-date fixing from a point-in-time market snapshot.
///
/// # Arguments
///
/// * `value_date` - Benchmark value date used as the exact observation key.
/// * `publication_date` - Earliest date on which this value is published.
/// * `fixings` - Selected publication vintage, containing observations available at the cutoff.
/// * `index_id` - Contractual benchmark identifier without the FIXING prefix.
/// * `as_of` - Valuation date. Earlier releases must be present and later releases project.
/// * `published_today` - Whether the scheduled publication on `as_of` has occurred.
///
/// # Errors
///
/// Missing required releases and inconsistent series identities are errors.
pub fn observed_published_fixing(
    value_date: Date,
    publication_date: Date,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> Result<Option<f64>> {
    if publication_date < as_of || (publication_date == as_of && published_today) {
        if let Some(series) = fixings
            && !index_id.is_empty()
            && index_id.trim() == index_id
            && !index_id.starts_with(FIXING_PREFIX)
            && series.id().as_str().strip_prefix(FIXING_PREFIX) == Some(index_id)
            && let Ok(value) = series.get_value_exact(value_date)
        {
            return Ok(Some(value));
        }
        return require_fixing_value_exact(fixings, index_id, value_date)
            .map(Some)
            .map_err(|err| {
                finstack_quant_core::Error::Validation(format!("{err} (valuation date: {as_of})"))
            });
    }
    Ok(None)
}

/// Project the overnight index quote over its full business-day value interval.
///
/// # Arguments
///
/// * `fwd` - Index projection factor curve.
/// * `observation_date` - Inclusive effective date of the overnight deposit.
/// * `observation_end` - Next fixing business day, independent of coupon weights.
/// * `day_count_basis` - Overnight index annualization denominator (360 or 365).
///
/// # Errors
///
/// Returns an error for an invalid basis, interval or unavailable projection factors.
pub fn project_overnight_rate(
    fwd: &ForwardCurve,
    observation_date: Date,
    observation_end: Date,
    day_count_basis: f64,
) -> Result<f64> {
    if ![360.0, 365.0].contains(&day_count_basis) {
        return Err(finstack_quant_core::Error::Validation(
            "overnight index basis must be 360 or 365".into(),
        ));
    }
    let accrual = (observation_end - observation_date).whole_days() as f64 / day_count_basis;
    fwd.rate_between_dates(observation_date, observation_end, accrual)
}

/// Project a term-index fixing in the contractual accrual convention from projection factors.
///
/// Evaluates `(P(accrual_start) / P(accrual_end) - 1) / accrual_year_fraction`
/// via [`ForwardCurve::rate_between_dates`], independently of the fixing date and curve origin.
///
/// # Arguments
///
/// * `fwd` - Term-index forward projection factor curve.
/// * `accrual_start` - Full contractual index period start.
/// * `accrual_end` - Exclusive full index period end after `accrual_start`.
/// * `accrual_year_fraction` - Finite positive accrual year fraction in the
///   contractual index convention.
///
/// # Errors
///
/// Returns a validation error for an empty or reversed period, a non-finite or non-positive accrual, or factor
/// evaluation failure.
pub fn project_index_rate(
    fwd: &ForwardCurve,
    accrual_start: Date,
    accrual_end: Date,
    accrual_year_fraction: f64,
) -> Result<f64> {
    fwd.rate_between_dates(accrual_start, accrual_end, accrual_year_fraction)
}

/// Project the term index a floating coupon resets on, over the index's own dates and basis.
///
/// `period` is the contractual component start, end and year fraction. Only a
/// custom index without its own tenor or day count reads them.
pub(crate) fn project_term_rate(
    spec: &super::FloatingRateSpec,
    reset_date: Date,
    period: (Date, Date, f64),
    curve: &ForwardCurve,
    fixing_calendar: &dyn HolidayCalendar,
) -> Result<f64> {
    let index_id = spec.index_id.as_str();
    super::validate_projection_tenor(index_id, spec.index_tenor, curve)?;
    let (start, end, alpha) = super::term_index_interval(
        index_id,
        spec.index_tenor,
        spec.index_day_count,
        reset_date,
        period,
        fixing_calendar,
    )?;
    project_index_rate(curve, start, end, alpha)
}
