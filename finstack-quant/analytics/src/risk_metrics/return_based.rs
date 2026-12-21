//! Validated return means, sample risk and explicitly selected reward ratios.

use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::math::elementary::{exp, log};
use finstack_quant_core::math::stats::{self, ScaledRatioOutcome};
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::validation::validate_f64_positive;
use finstack_quant_core::{Error, Result};

use crate::returns::{finite_result, periodic_risk_free_rate, validate_cash, validate_history};

/// Day-count convention applied to actual opening and closing valuations.
///
/// The default is Actual/365 Fixed. Explicit alternatives retain their core
/// calendar, coupon and termination context requirements.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CagrDayCount {
    /// Actual elapsed calendar days divided by 365.25, selected explicitly.
    Act365_25,
    /// A core convention evaluated with the caller's complete context.
    DayCount(DayCount),
}

impl Default for CagrDayCount {
    fn default() -> Self {
        Self::DayCount(DayCount::Act365F)
    }
}

impl std::str::FromStr for CagrDayCount {
    type Err = Error;

    /// Parse an exact canonical CAGR clock label.
    ///
    /// # Arguments
    ///
    /// * `label` - `act365_25` or a canonical core day-count token, without aliases or padding.
    fn from_str(label: &str) -> Result<Self> {
        match label {
            "act365_25" => Ok(Self::Act365_25),
            other => finstack_quant_core::wire::serde_parse::<DayCount>(other).map(Self::DayCount),
        }
    }
}

impl std::fmt::Display for CagrDayCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Act365_25 => f.write_str("act365_25"),
            Self::DayCount(day_count) => write!(f, "{day_count}"),
        }
    }
}

/// Validate clock context even when a selected ticker has no observations.
///
/// Delegates to the core boundary: a core convention validates its own
/// requirements, and `act365_25`, which needs no context, still rejects
/// structurally invalid supplied fields through a context-free convention.
pub(crate) fn validate_cagr_context(
    day_count: CagrDayCount,
    context: DayCountContext<'_>,
) -> Result<()> {
    match day_count {
        CagrDayCount::Act365_25 => DayCount::Act365F.validate_context(context),
        CagrDayCount::DayCount(convention) => convention.validate_context(context),
    }
}

/// Annualize compounded log growth on an actual dated interval.
pub(crate) fn cagr(
    returns: &[f64],
    start: Date,
    end: Date,
    day_count: CagrDayCount,
    context: DayCountContext<'_>,
) -> Result<f64> {
    validate_cagr_context(day_count, context)?;
    validate_history(returns)?;
    if start >= end {
        return Err(Error::Validation(
            "CAGR opening must precede closing".into(),
        ));
    }
    let years = match day_count {
        CagrDayCount::Act365_25 => (end - start).whole_days() as f64 / 365.25,
        CagrDayCount::DayCount(convention) => convention.year_fraction(start, end, context)?,
    };
    if !years.is_finite() || years < 0.0 {
        return Err(Error::Internal(
            "invalid computed CAGR year fraction".into(),
        ));
    }
    let Some((log_growth, terminal)) =
        finstack_quant_core::math::growth::compound_log_growth_with_status(returns)?
    else {
        return Ok(f64::NAN);
    };
    finstack_quant_core::math::growth::annualize_log_growth(log_growth, terminal, years, "CAGR")
}

fn map_ratio_outcome(outcome: ScaledRatioOutcome) -> f64 {
    match outcome {
        ScaledRatioOutcome::Insufficient => f64::NAN,
        ScaledRatioOutcome::ZeroDispersion { numerator_sign } => {
            zero_denom_ratio(f64::from(numerator_sign))
        }
        ScaledRatioOutcome::Finite(val) => val,
    }
}

// Scalar projections do not carry a per-slide certificate. Use the full
// ordinary dispersion allowance when screening for exact final rounding.
const SCALAR_SD_EPS: f64 = 66.0;

// Upper bound on the distance to the independently rounded target.
// The real-value error is already outward. Add one relative epsilon on
// the larger endpoint to cover nearest rounding, even over a binade.
#[inline]
fn rounded_radius(value: f64, real_error: f64) -> f64 {
    if !real_error.is_finite() || real_error < 0.0 {
        return f64::INFINITY;
    }
    let upper = (value.abs() + real_error).next_up();
    (real_error + (upper * f64::EPSILON).next_up()).next_up()
}

// Convert the two nonnegative error contributions from epsilon units.
// Allow for the rounding in the short positive coefficient expressions
// as well as the outward operations here.
#[inline]
fn projection_radius(value: f64, relative: f64, additive: f64) -> f64 {
    if !(relative >= 0.0 && additive >= 0.0) {
        return f64::INFINITY;
    }
    let units = (value.abs() * relative).next_up() + additive;
    let radius = units.next_up() * (1.0 + 8.0 * f64::EPSILON);
    rounded_radius(value, (radius.next_up() * f64::EPSILON).next_up())
}

// Require the entire possible rounded target interval to have a single
// sign and normal range. Use its lowest magnitude for relative error and
// retain the padded transitions and stricter absolute cap above 1e16.
#[inline]
fn certified_risk(value: f64, error: f64) -> bool {
    let low = (value.abs() - error).next_down();
    let high = (value.abs() + error).next_up();
    if !(error >= 0.0 && low.is_normal() && low > 0.0 && high.is_finite()) {
        return false;
    }
    let budget = if low > 0.01 + 1e-12 {
        1e-12_f64.next_down()
    } else {
        (low * 4e-15_f64.next_down()).next_down()
    };
    error < budget
}

// The caller has already established positive risk and sample size >= 2.
// Bound the final sample scaling and annualization in EPSILON units.
#[inline]
pub(super) fn project_volatility(
    values: &[f64],
    annualization: f64,
    projected: f64,
    sd_eps: f64,
) -> Result<f64> {
    let error = projection_radius(projected, sd_eps + 4.0, 0.0);
    if sd_eps >= 0.0
        && projected > 1e-12 + 3e-14
        && projected > 2.0 * f64::MIN_POSITIVE * annualization.sqrt().max(1.0)
        && certified_risk(projected, error)
    {
        return Ok(projected);
    }
    exact_volatility(values, annualization)
}

pub(super) fn exact_volatility(values: &[f64], annualization: f64) -> Result<f64> {
    stats::exact::sample_volatility(values, annualization)
}

#[inline]
pub(super) fn project_sharpe(
    values: &[f64],
    cash: f64,
    annualization: f64,
    projected: f64,
    sd_eps: f64,
) -> Result<f64> {
    // Cash subtraction contributes an additive error after dividing by
    // SD. The remaining arithmetic contributes relative error.
    let error = projection_radius(projected, sd_eps + 6.0, 2.0 * annualization.sqrt());
    if sd_eps >= 0.0 && certified_risk(projected, error) {
        return Ok(projected);
    }
    exact_sharpe(values, cash, annualization)
}

pub(super) fn exact_sharpe(values: &[f64], cash: f64, annualization: f64) -> Result<f64> {
    stats::exact::sample_excess_ratio(values, cash, annualization).map(map_ratio_outcome)
}

/// Stable mean and centered sample SD of arbitrary finite arithmetic observations.
pub(crate) fn mean_sample_sd(values: &[f64]) -> Result<(f64, f64)> {
    let mean = stats::mean(values)?.unwrap_or(f64::NAN);
    let sd = stats::std_dev(values)?.unwrap_or(f64::NAN);
    Ok((mean, sd))
}

/// Stable arithmetic mean, with linear annualization only when requested.
pub(crate) fn mean_return(returns: &[f64], annualize: bool, ann_factor: f64) -> Result<f64> {
    validate_history(returns)?;
    if annualize {
        validate_f64_positive(ann_factor, "observation frequency")?;
    }
    Ok(
        stats::scaled_mean_excess(returns, 0.0, if annualize { ann_factor } else { 1.0 })?
            .unwrap_or(f64::NAN),
    )
}

/// Fast 8-way block-compensated validation, mean-offset, and sample SD for normal-range
/// finite investment returns (`|r| < 1e100`, `r > -1` except optional final `-1`).
/// Returns `Ok(None)` when `returns.len() < 2` or when the exact scaled path is needed.
fn fast_history_mean_dx_sd(returns: &[f64]) -> Result<Option<(f64, f64, f64, f64)>> {
    let len = returns.len();
    if len < 2 || !super::rolling::certified_width(len) {
        validate_history(returns)?;
        return Ok(None);
    }
    let origin = returns[0];
    if !((origin > -1.0) & (origin < 1e100)) {
        validate_history(returns)?;
        return Ok(None);
    }
    let mut ok = true;
    let mut acc_dx = NeumaierAccumulator::new();
    let mut abs_dx = 0.0_f64;

    let mid = &returns[1..len - 1];
    let (chunks, chunks_rem) = mid.as_chunks::<8>();
    for c in chunks {
        let r0 = c[0];
        let r1 = c[1];
        let r2 = c[2];
        let r3 = c[3];
        let r4 = c[4];
        let r5 = c[5];
        let r6 = c[6];
        let r7 = c[7];
        ok &= (r0 > -1.0) & (r0 < 1e100);
        ok &= (r1 > -1.0) & (r1 < 1e100);
        ok &= (r2 > -1.0) & (r2 < 1e100);
        ok &= (r3 > -1.0) & (r3 < 1e100);
        ok &= (r4 > -1.0) & (r4 < 1e100);
        ok &= (r5 > -1.0) & (r5 < 1e100);
        ok &= (r6 > -1.0) & (r6 < 1e100);
        ok &= (r7 > -1.0) & (r7 < 1e100);
        let d0 = r0 - origin;
        let d1 = r1 - origin;
        let d2 = r2 - origin;
        let d3 = r3 - origin;
        let d4 = r4 - origin;
        let d5 = r5 - origin;
        let d6 = r6 - origin;
        let d7 = r7 - origin;
        let block = ((d0 + d1) + (d2 + d3)) + ((d4 + d5) + (d6 + d7));
        if acc_dx.add(block).is_err() {
            ok = false;
        }
        abs_dx += ((d0.abs() + d1.abs()) + (d2.abs() + d3.abs()))
            + ((d4.abs() + d5.abs()) + (d6.abs() + d7.abs()));
    }
    for &r in chunks_rem {
        ok &= (r > -1.0) & (r < 1e100);
        let d = r - origin;
        if acc_dx.add(d).is_err() {
            ok = false;
        }
        abs_dx += d.abs();
    }
    let last = returns[len - 1];
    ok &= (-1.0..1e100).contains(&last);
    if !ok {
        validate_history(returns)?;
        return Ok(None);
    }
    let d_last = last - origin;
    if acc_dx.add(d_last).is_err() {
        return Ok(None);
    }
    abs_dx += d_last.abs();

    let Ok(sum_dx) = acc_dx.get_total() else {
        return Ok(None);
    };
    if !sum_dx.is_finite() || !abs_dx.is_finite() {
        return Ok(None);
    }
    if abs_dx == 0.0 {
        return Ok(Some((origin, 0.0, 0.0, 0.0)));
    }
    let n = len as f64;
    let mean_dx = sum_dx / n;

    // Each lane has at most 69 FMAs including the tail. The worst-case
    // relative contribution to SD is below 18 EPSILON, independent of
    // history length. Compensate both totals across these bounded blocks.
    let mut squares = NeumaierAccumulator::new();
    let mut residuals = NeumaierAccumulator::new();
    for block in returns.chunks(256) {
        let mut sq0 = 0.0_f64;
        let mut sq1 = 0.0_f64;
        let mut sq2 = 0.0_f64;
        let mut sq3 = 0.0_f64;
        let mut sr0 = 0.0_f64;
        let mut sr1 = 0.0_f64;
        let mut sr2 = 0.0_f64;
        let mut sr3 = 0.0_f64;
        let (chunks2, chunks2_rem) = block.as_chunks::<8>();
        for c in chunks2 {
            let d0 = (c[0] - origin) - mean_dx;
            let d1 = (c[1] - origin) - mean_dx;
            let d2 = (c[2] - origin) - mean_dx;
            let d3 = (c[3] - origin) - mean_dx;
            let d4 = (c[4] - origin) - mean_dx;
            let d5 = (c[5] - origin) - mean_dx;
            let d6 = (c[6] - origin) - mean_dx;
            let d7 = (c[7] - origin) - mean_dx;
            sq0 = d0.mul_add(d0, sq0);
            sq1 = d1.mul_add(d1, sq1);
            sq2 = d2.mul_add(d2, sq2);
            sq3 = d3.mul_add(d3, sq3);
            sq0 = d4.mul_add(d4, sq0);
            sq1 = d5.mul_add(d5, sq1);
            sq2 = d6.mul_add(d6, sq2);
            sq3 = d7.mul_add(d7, sq3);
            sr0 += d0 + d4;
            sr1 += d1 + d5;
            sr2 += d2 + d6;
            sr3 += d3 + d7;
        }
        for &r in chunks2_rem {
            let d = (r - origin) - mean_dx;
            sq0 = d.mul_add(d, sq0);
            sr0 += d;
        }
        squares.add((sq0 + sq1) + (sq2 + sq3))?;
        residuals.add((sr0 + sr1) + (sr2 + sr3))?;
    }
    let sum_sq = squares.get_total()?;
    let sum_r = residuals.get_total()?;
    let ss = sum_sq - (sum_r * sum_r) / n;
    let sd = (ss / ((len - 1) as f64)).sqrt();
    if !ss.is_finite()
        || ss <= f64::EPSILON.sqrt() * sum_sq
        || !sd.is_normal()
        || sd <= 1e-100
        || sd >= 1e100
        // An isolated first observation can make rounding r-origin
        // dominate the spread. Bound the displacement norm even at
        // n = 2, leaving room for the block sums and corrections.
        || mean_dx.abs() > 32.0 * sd
    {
        return Ok(None);
    }
    Ok(Some((origin, mean_dx, abs_dx / n, sd)))
}

/// Annualized centered sample standard deviation, using an n−1 denominator.
///
/// # Arguments
///
/// * `returns` - Finite chronological decimal investment returns greater than -1, allowing one final terminal -1; empty or singleton history is undefined.
/// * `periods_per_year` - Explicit positive finite observation count per year; sample SD is multiplied by its square root.
///
/// # Returns
///
/// Decimal annualized sample volatility; NaN when fewer than two observations exist.
///
/// # Errors
///
/// Returns an input error for invalid history/frequency and a calculation error
/// when a positive requested risk cannot be represented.
pub fn volatility(returns: &[f64], periods_per_year: f64) -> Result<f64> {
    validate_f64_positive(periods_per_year, "observation frequency")?;
    if let Some((_, _, _, sd)) = fast_history_mean_dx_sd(returns)? {
        if sd == 0.0 {
            return Ok(0.0);
        }
        let val = sd * periods_per_year.sqrt();
        if val.is_finite() && val > 0.0 {
            return project_volatility(returns, periods_per_year, val, SCALAR_SD_EPS);
        }
    }
    // fast_history_mean_dx_sd already validated every observation.
    if returns.len() < 2 {
        return Ok(f64::NAN);
    }
    exact_volatility(returns, periods_per_year)
}

fn quotient_checked(n: f64, d: f64, metric: &str) -> Result<f64> {
    if d == 0.0 {
        return Ok(zero_denom_ratio(n));
    }
    if n == 0.0 {
        return Ok(0.0);
    }
    let direct = n / d;
    if direct.is_finite() && direct != 0.0 {
        return Ok(direct);
    }
    let value = exp(log(n.abs()) - log(d)).copysign(n);
    if value == 0.0 {
        return Err(Error::Internal(format!("{metric} underflowed")));
    }
    finite_result(value, metric)
}

/// Annualized arithmetic excess return per unit of centered sample risk.
///
/// # Arguments
///
/// * `returns` - Chronological finite decimal investment returns, allowing a final terminal -1; at least two are needed for a ratio.
/// * `risk_free_rate` - Explicit finite annual-effective decimal cash return strictly greater than -1; converted geometrically to one observation period.
/// * `periods_per_year` - Explicit positive finite observations per year used for cash conversion and square-root scaling.
///
/// # Returns
///
/// Dimensionless Sharpe, NaN for insufficient history or zero-over-zero;
/// signed infinity for a genuine constant sample with nonzero excess reward.
///
/// # Errors
///
/// Invalid history, cash or frequency is rejected before sample availability;
/// unrepresentable finite calculations return a calculation error.
pub fn sharpe(returns: &[f64], risk_free_rate: f64, periods_per_year: f64) -> Result<f64> {
    let cash = periodic_risk_free_rate(risk_free_rate, periods_per_year)?;
    let multiplier = periods_per_year.sqrt();
    if let Some((origin, mean_dx, mean_abs_dx, sd)) = fast_history_mean_dx_sd(returns)? {
        let base = origin - cash;
        let magnitude = base.abs() + mean_abs_dx;
        if let Some(ratio) = fast_sharpe(base + mean_dx, magnitude, sd, multiplier) {
            // The scalar mean uses first-observation offsets, unlike the
            // rolling mean of excesses. Charge subtraction and the three
            // pairwise reductions against the actual offset magnitude.
            let reward_error = 6.0 * multiplier * (magnitude / sd);
            let error = projection_radius(ratio, SCALAR_SD_EPS + 6.0, reward_error);
            if certified_risk(ratio, error) {
                return Ok(ratio);
            }
            return exact_sharpe(returns, cash, periods_per_year);
        }
    }
    // fast_history_mean_dx_sd already validated every observation.
    checked_sharpe(returns, cash, periods_per_year)
}

// Both the anchored scalar mean and compensated rolling mean can lose the
// sign of the reward through cancellation. Limit the condition number of
// the additions to 1,000 (~1e-12 relative error including the block sums).
#[inline]
pub(super) fn reliable_reward(excess: f64, magnitude: f64) -> bool {
    magnitude >= 0.0 && excess.abs() > 1e-3 * magnitude
}

// Any unreliable intermediate delegates the whole ratio to scaled Core.
#[inline]
pub(super) fn fast_sharpe(excess: f64, magnitude: f64, sd: f64, multiplier: f64) -> Option<f64> {
    // An infinite or NaN magnitude fails the strict reliability comparison
    // for finite excess. Check both stages of the quotient, including
    // subnormal results.
    let normal = f64::MIN_POSITIVE..=f64::MAX;
    let raw = excess / sd;
    let ratio = raw * multiplier;
    ((2.0 * f64::MIN_POSITIVE..=f64::MAX / 2.0).contains(&sd)
        & normal.contains(&excess.abs())
        & reliable_reward(excess, magnitude)
        & normal.contains(&raw.abs())
        & normal.contains(&ratio.abs()))
    .then_some(ratio)
}

#[inline(never)]
pub(super) fn checked_sharpe(returns: &[f64], cash: f64, annualization: f64) -> Result<f64> {
    let (outcome, bound) =
        match stats::excess_risk_ratio_with_error(returns, cash, true, annualization.sqrt()) {
            Ok(outcome) => outcome,
            Err(Error::Internal(_)) => return exact_sharpe(returns, cash, annualization),
            Err(error) => return Err(error),
        };
    match (outcome, bound) {
        (ScaledRatioOutcome::Insufficient, _) if returns.len() < 2 => Ok(f64::NAN),
        (ScaledRatioOutcome::ZeroDispersion { numerator_sign }, _)
            if returns
                .iter()
                .all(|x| x.partial_cmp(&returns[0]) == Some(std::cmp::Ordering::Equal)) =>
        {
            Ok(zero_denom_ratio(f64::from(numerator_sign)))
        }
        // The multiplier is positive. Only exact grid cancellation can
        // certify zero, even when a scaled intermediate vanished.
        (ScaledRatioOutcome::Finite(0.0), Some(0.0)) => Ok(0.0),
        (ScaledRatioOutcome::Finite(ratio), Some(error))
            if certified_risk(ratio, rounded_radius(ratio, error)) =>
        {
            Ok(ratio)
        }
        _ => exact_sharpe(returns, cash, annualization),
    }
}

/// Maximum loss from a running unit-wealth peak, including exact terminal zero.
///
/// # Arguments
///
/// * `returns` - Finite chronological decimal investment returns, with one -1 allowed only as the final observation.
///
/// # Returns
///
/// A nonpositive decimal depth, exactly -1 after a terminal loss; NaN for empty history.
///
/// # Errors
///
/// Rejects invalid financial histories and unresolved numerical drawdown paths.
pub fn max_drawdown(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    Ok(crate::drawdown::deepest(
        &crate::drawdown::to_drawdown_series(returns)?,
    ))
}

/// All-observation annualized shortfall RMS; explicit MAR is in observation-period units.
pub(crate) fn downside_deviation(returns: &[f64], mar: f64, ann_factor: f64) -> Result<f64> {
    validate_history(returns)?;
    validate_f64_positive(ann_factor, "observation frequency")?;
    Ok(stats::downside_deviation_scaled(returns, mar, ann_factor.sqrt())?.unwrap_or(f64::NAN))
}

/// Annualized mean reward above MAR per unit of full-sample shortfall RMS.
///
/// # Arguments
///
/// * `returns` - Chronological finite decimal investment returns, with one final -1 permitted; fewer than two observations produce an undefined ratio.
/// * `mar` - Explicit finite minimum acceptable return per observation, in decimal units; every finite real hurdle is allowed.
/// * `periods_per_year` - Positive finite observations per year used for square-root scaling.
///
/// # Returns
///
/// Dimensionless Sortino; NaN for insufficient history or all-at-MAR returns,
/// and positive infinity when reward is positive with genuinely no shortfall.
///
/// # Errors
///
/// Returns input errors for invalid history, MAR or frequency, and calculation
/// errors when positive finite risk or the requested finite ratio is unrepresentable.
pub fn sortino(returns: &[f64], mar: f64, periods_per_year: f64) -> Result<f64> {
    validate_history(returns)?;
    validate_f64_positive(periods_per_year, "observation frequency")?;
    let outcome = stats::downside_risk_ratio(returns, mar, periods_per_year.sqrt())?;
    Ok(map_ratio_outcome(outcome))
}

/// Annualized `(sortino, downside_deviation)` computed from a shared downside scan.
pub(crate) fn sortino_and_downside(
    returns: &[f64],
    mar: f64,
    ann_factor: f64,
) -> Result<(f64, f64)> {
    validate_history(returns)?;
    validate_f64_positive(ann_factor, "observation frequency")?;
    let (downside, outcome) = stats::downside_deviation_and_ratio(returns, mar, ann_factor.sqrt())?;
    Ok((map_ratio_outcome(outcome), downside.unwrap_or(f64::NAN)))
}

/// Observation-period geometric mean on the validated investment domain.
pub(crate) fn geometric_mean(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    let Some((log_growth, terminal)) =
        finstack_quant_core::math::growth::compound_log_growth_with_status(returns)?
    else {
        return Ok(f64::NAN);
    };
    finstack_quant_core::math::growth::annualize_log_growth(
        log_growth,
        terminal,
        returns.len() as f64,
        "geometric mean",
    )
}

/// Shared ACT/365F CAGR and geometric mean reusing one log-growth evaluation.
pub(crate) fn cagr_and_geom_mean(
    returns: &[f64],
    holding_period: Option<(Date, Date)>,
) -> Result<(f64, f64)> {
    validate_history(returns)?;
    let Some((log_growth, terminal)) =
        finstack_quant_core::math::growth::compound_log_growth_with_status(returns)?
    else {
        return Ok((f64::NAN, f64::NAN));
    };
    let geom = finstack_quant_core::math::growth::annualize_log_growth(
        log_growth,
        terminal,
        returns.len() as f64,
        "geometric mean",
    )?;
    let cagr_val = match holding_period {
        None => f64::NAN,
        Some((start, end)) => {
            if start >= end {
                return Err(Error::Validation(
                    "CAGR opening must precede closing".into(),
                ));
            }
            let years = DayCount::Act365F.year_fraction(start, end, DayCountContext::default())?;
            if !years.is_finite() || years < 0.0 {
                return Err(Error::Internal(
                    "invalid computed CAGR year fraction".into(),
                ));
            }
            if years == 0.0 {
                f64::NAN
            } else {
                finstack_quant_core::math::growth::annualize_log_growth(
                    log_growth, terminal, years, "CAGR",
                )?
            }
        }
    };
    Ok((cagr_val, geom))
}

/// Empirical unannualized gain/shortfall ratio above an explicit finite threshold.
pub(crate) fn omega_ratio(returns: &[f64], threshold: f64) -> Result<f64> {
    validate_history(returns)?;
    if !threshold.is_finite() {
        return Err(Error::Validation("Omega threshold must be finite".into()));
    }
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    let scale = returns
        .iter()
        .fold(threshold.abs(), |s, x| s.max(x.abs()))
        .max(f64::MIN_POSITIVE);
    let mut gains = NeumaierAccumulator::new();
    let mut losses = NeumaierAccumulator::new();
    for &r in returns {
        let d = r - threshold;
        let d = if d.is_finite() {
            d / scale
        } else {
            r / scale - threshold / scale
        };
        if r > threshold {
            gains.add(d)?;
        } else if r < threshold {
            losses.add(-d)?;
        }
    }
    let gains = gains.get_total()?;
    let losses = losses.get_total()?;
    if (gains == 0.0 && returns.iter().any(|&r| r > threshold))
        || (losses == 0.0 && returns.iter().any(|&r| r < threshold))
    {
        return Err(Error::Internal(
            "Omega gain or shortfall was lost numerically".into(),
        ));
    }
    if losses == 0.0 {
        return Ok(super::zero_denom_ratio(gains));
    }
    quotient_checked(gains, losses, "Omega")
}

/// Arithmetic net-return sum per unit of negative-return magnitude, without annualization.
pub(crate) fn gain_to_pain(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    let scale = returns
        .iter()
        .fold(0.0_f64, |s, x| s.max(x.abs()))
        .max(f64::MIN_POSITIVE);
    let net = neumaier_sum(returns.iter().map(|r| r / scale))?;
    let losses = neumaier_sum(returns.iter().filter(|&&r| r < 0.0).map(|r| -r / scale))?;
    if losses == 0.0 {
        if returns.iter().any(|&r| r < 0.0) {
            return Err(Error::Internal(
                "positive loss magnitude was lost numerically".into(),
            ));
        }
        return Ok(super::zero_denom_ratio(net));
    }
    quotient_checked(net, losses, "gain-to-pain")
}

/// Observation-period excess mean over the independently valid negative CF quantile.
pub(crate) fn modified_sharpe(
    returns: &[f64],
    risk_free_rate: f64,
    confidence: f64,
    ann_factor: f64,
) -> Result<f64> {
    validate_history(returns)?;
    validate_cash(risk_free_rate)?;
    let cash = periodic_risk_free_rate(risk_free_rate, ann_factor)?;
    // An unordered CF curve has no quantile, so the ratio is unavailable.
    let Some(cf) = super::tail_risk::cornish_fisher_quantile(returns, confidence, None)? else {
        return Ok(f64::NAN);
    };
    if returns.len() < 4 || cf.is_nan() || cf >= 0.0 {
        return Ok(f64::NAN);
    }
    let inv_cf = 1.0 / cf.abs();
    if inv_cf.is_finite() && inv_cf > 0.0 {
        return Ok(stats::scaled_mean_excess(returns, cash, inv_cf)?.unwrap_or(f64::NAN));
    }
    let mean_excess = stats::scaled_mean_excess(returns, cash, 1.0)?.unwrap_or(f64::NAN);
    quotient_checked(mean_excess, cf.abs(), "modified Sharpe")
}

/// `numerator / 0.0` with signed infinity for nonzero finite numerators and
/// `NaN` for zero or non-finite numerators.
#[inline]
pub(crate) fn zero_denom_ratio(numerator: f64) -> f64 {
    if !numerator.is_finite() || numerator == 0.0 {
        f64::NAN
    } else if numerator > 0.0 {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::TenorUnit;
    use finstack_quant_test_utils::assert::{contains_eps, matches_risk};
    use time::Month;

    #[test]
    fn checked_projection_needs_a_strict_interior_certificate() {
        // Adjacent binary64 radii around each downward-rounded absolute
        // budget. The middle radius is exactly on the strict guard.
        let (ratio, inside, equal, outside) =
            (1.0, 9.999999999999996e-13, 9.999999999999998e-13, 1e-12);
        assert!(certified_risk(ratio, inside));
        assert!(!certified_risk(ratio, equal));
        assert!(!certified_risk(ratio, outside));
        // Below 0.01 the relative 4e-15 bound stays continuous without jumping
        // to 3e-14 (which would admit 1.5–3% relative error near 1e-12).
        assert!(certified_risk(-0.002, 7.9e-18));
        assert!(!certified_risk(-0.002, 8.1e-18));
        assert!(!certified_risk(-0.002, 2.9999999999999986e-14));
        // A nominal result in the wider band cannot claim that band
        // when its lower endpoint intersects the narrower guard.
        assert!(!certified_risk(0.0100000000011, 2e-13));
        assert!(!certified_risk(1.04e-12, 2e-14));
        assert!(certified_risk(-1e-15, 3.9e-30));
        assert!(!certified_risk(-1e-15, 4e-30));
        assert!(!certified_risk(f64::MIN_POSITIVE, f64::from_bits(1)));
        assert!(!certified_risk(f64::MAX, 0.0));
        assert!(!certified_risk(0.1, 0.1));
        for invalid in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY, -1e-22] {
            assert!(!certified_risk(1.0, invalid));
            assert!(!certified_risk(1.0, rounded_radius(1.0, invalid)));
        }
        for value in [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!certified_risk(value, 0.0));
        }
        // The stricter absolute limit persists even if the upper
        // endpoint crosses 1e16, or both endpoints are beyond it.
        for value in [9_999_999_999_999_998.0, 1e16, 10_000_000_000_000_002.0] {
            assert!(!certified_risk(value, 2.0));
        }
        assert!(!certified_risk(1.0, projection_radius(1.0, 1e16, 0.0)));
        assert!(projection_radius(f64::MIN_POSITIVE, 0.01, 0.0) > 0.0);
        assert!(!certified_risk(1.0, projection_radius(f64::MAX, 66.0, 0.0)));
    }

    #[test]
    fn anchored_dispersion_encloses_independent_block_and_ulp_references() {
        // Exact binary64 fractions, bracketed by offline integer square
        // roots.
        for (width, first, rest, lower, upper, target, ratio) in [
            (
                255,
                0.1,
                -0.2,
                "18786728732554485747661/1000000000000000000000000",
                "18786728732554485747662/1000000000000000000000000",
                0.018786728732554485,
                -10.583190519339027,
            ),
            (
                256,
                0.1,
                -0.2,
                "10808639105689191/576460752303423488",
                "10808639105689191/576460752303423488",
                0.018750000000000003,
                -10.604166666666666,
            ),
            (
                257,
                0.1,
                -0.2,
                "18713485846554161386906/1000000000000000000000000",
                "18713485846554161386907/1000000000000000000000000",
                0.018713485846554162,
                -10.625101408432418,
            ),
            (
                257,
                -0.2,
                0.1,
                "18713485846554161386906/1000000000000000000000000",
                "18713485846554161386907/1000000000000000000000000",
                0.018713485846554162,
                5.281361561138619,
            ),
            (
                1024,
                1.0,
                0.002071,
                "287633451042701549/9223372036854775808",
                "287633451042701549/9223372036854775808",
                0.03118528125,
                0.09765953414521474,
            ),
            (
                4,
                1.0000000000000002,
                1.0,
                "1/9007199254740992",
                "1/9007199254740992",
                1.1102230246251565e-16,
                9007199254740992.0,
            ),
        ] {
            let mut history = vec![rest; width];
            history[0] = first;
            let (_, _, _, sd) = fast_history_mean_dx_sd(&history).unwrap().unwrap();
            assert!(contains_eps(sd, SCALAR_SD_EPS, true, lower, upper));
            assert!(matches_risk(volatility(&history, 1.0).unwrap(), target));
            assert!(matches_risk(sharpe(&history, 0.0, 1.0).unwrap(), ratio));
        }

        // Every physical square rounds to zero. The sample is varying
        // and its positive sample risk and ratio are both representable.
        let collapsed = [0.0, 0.0, 0.0, 1e-200];
        assert!(fast_history_mean_dx_sd(&collapsed).unwrap().is_none());
        assert_eq!(volatility(&collapsed, 1.0).unwrap(), 5e-201);
        assert_eq!(sharpe(&collapsed, 0.0, 1.0).unwrap(), 0.5);
    }

    #[test]
    fn range_boundaries_use_the_original_annualization() {
        // With u = 2^-1074 the volatility equals u/2 at unit frequency.
        // For the second sample, the ratio lies just below u/2 at 9/16.
        // In each case the next binary64 frequency rounds the answer to u.
        let u = f64::from_bits(1);
        let small = [0.0, 0.0, 0.0, u];
        assert!(matches!(volatility(&small, 1.0), Err(Error::Internal(_))));
        assert_eq!(volatility(&small, 1.0000000000000002).unwrap().to_bits(), 1);
        for value in [u, -u] {
            let cancellation = [value, -0.5, 0.5];
            assert!(matches!(
                sharpe(&cancellation, 0.0, 0.5625),
                Err(Error::Internal(_))
            ));
            assert_eq!(
                sharpe(&cancellation, 0.0, 0.5625000000000001)
                    .unwrap()
                    .to_bits(),
                value.to_bits()
            );
        }
    }

    #[test]
    fn rolling_tiny_rewards_preserve_sign_and_magnitude() {
        use crate::risk_metrics::rolling::rolling_sharpe_prevalidated;
        use time::macros::date;
        let dates = [
            date!(2024 - 01 - 01),
            date!(2024 - 01 - 02),
            date!(2024 - 01 - 03),
        ];
        for (reward, expected) in [
            (1e-20, 5.291502622129181e-18),
            (-1e-20, -5.291502622129181e-18),
        ] {
            // Independent Decimal reference for the daily three-value witness.
            let history = [0.01, -0.01, reward];
            let ratio = rolling_sharpe_prevalidated(&history, &dates, 3, 252.0, 0.0).unwrap();
            assert!((ratio.values[0] - expected).abs() < 2e-32);
            assert!((sharpe(&history, 0.0, 252.0).unwrap() - expected).abs() < 2e-32);
        }
    }

    #[test]
    fn long_and_outlier_anchored_samples_use_bounded_sums() {
        // Fixed references from independent 160-digit Decimal arithmetic
        // on exact binary64 observations using two-value sample variances.
        let long = [0.0, 0.1].repeat(125_000);
        assert!((volatility(&long, 252.0).unwrap() - 0.7937269807749262).abs() < 3e-14);
        assert!((sharpe(&long, 0.0, 252.0).unwrap() - 15.87447611734006).abs() < 1e-12);
        let mut isolated = vec![0.002071; 2048];
        isolated[0] = 1.0;
        assert!((volatility(&isolated, 178167.0).unwrap() - 9.30782696436806).abs() < 3e-14);
        assert!((sharpe(&isolated, 0.0, 178167.0).unwrap() - 48.96946369058011).abs() < 1e-12);
    }

    #[test]
    fn checked_near_zero_cash_difference_retains_the_reward() {
        // Annual cash 2^256 gives a periodic rate rounding to 1. The
        // independent Decimal reference keeps the binary64 value of 2.03.
        let mut values = vec![1.0; 2048];
        values[0] = 0.0;
        values[2047] = 2.03;
        let ratio = sharpe(&values, 1.157920892373162e77, 256.0).unwrap();
        assert!((ratio - 0.007386552570740766).abs() < 3e-14, "{ratio:?}");
    }

    #[test]
    fn request_errors_are_not_hidden_by_insufficient_samples() {
        assert!(volatility(&[], 0.0).is_err());
        assert!(sharpe(&[], f64::NAN, 12.0).is_err());
        assert!(sortino(&[], f64::INFINITY, 12.0).is_err());
        assert!(volatility(&[f64::NAN], 12.0).is_err());
        assert!(volatility(&[-1.0, 0.0], 12.0).is_err());
        assert!(volatility(&[0.1], 12.0).unwrap().is_nan());
        assert!(volatility(&[], 12.0).unwrap().is_nan());
    }

    #[test]
    fn independent_extreme_scale_reference_values() {
        let tiny = volatility(&[1e-200, -1e-200], 1.0).unwrap();
        assert!((tiny - 1.414213562373095e-200).abs() < 1e-214);
        assert!((sharpe(&[0.0, 1e308], 0.0, 12.0).unwrap() - 2.449489742783178).abs() < 1e-14);
        assert!(volatility(&[0.0, 1e308], 12.0).is_err());
        assert!(mean_return(&[0.0, 1e308], true, 12.0).is_err());
        assert_eq!(mean_return(&[1e308, 1e308], false, 1.0).unwrap(), 1e308);
        let smallest = f64::from_bits(1);
        let scaled_mean = mean_return(&[smallest, 0.0], true, 1e308).unwrap();
        assert!((scaled_mean - 2.4703282292062327e-16).abs() < 4.9e-30);
    }

    #[test]
    fn signed_cancellation_preserves_a_resolved_nonzero_reward() {
        let returns = [1.0, 1e-20, -1.0];
        let expected_mean = 3.3333333333333333e-21;
        assert!((mean_return(&returns, false, 1.0).unwrap() / expected_mean - 1.0).abs() < 1e-14);
        assert!((sharpe(&returns, 0.0, 1.0).unwrap() / expected_mean - 1.0).abs() < 1e-14);
        assert!((gain_to_pain(&returns).unwrap() / 1e-20 - 1.0).abs() < 1e-14);
    }

    #[test]
    fn cancelled_subnormal_reward_survives_requested_annual_scaling() {
        let smallest = f64::from_bits(1);
        let returns = [1.0, smallest, -1.0];
        assert!(mean_return(&returns, false, 1.0).is_err());
        let expected_mean = 1.6468854861374884e-16;
        let actual_mean = mean_return(&returns, true, 1e308).unwrap();
        assert!((actual_mean / expected_mean - 1.0).abs() < 1e-14);
        assert!(sharpe(&returns, 0.0, 1.0).is_err());
        let expected_sharpe = 1.6468854861374885e-170;
        let actual_sharpe = sharpe(&returns, 0.0, 1e308).unwrap();
        assert!((actual_sharpe / expected_sharpe - 1.0).abs() < 1e-14);
        let expected_sortino = 2.8524893362379e-170;
        let actual_sortino = sortino(&returns, 0.0, 1e308).unwrap();
        assert!((actual_sortino / expected_sortino - 1.0).abs() < 1e-14);
    }

    #[test]
    fn accepted_zero_risk_and_unavailable_outcomes() {
        assert_eq!(volatility(&[0.1, 0.1], 12.0).unwrap(), 0.0);
        assert!(sharpe(&[0.0, 0.0], 0.0, 12.0).unwrap().is_nan());
        assert_eq!(sharpe(&[0.1, 0.1], 0.0, 12.0).unwrap(), f64::INFINITY);
        assert!(sortino(&[0.0, 0.0], 0.0, 12.0).unwrap().is_nan());
        assert!(omega_ratio(&[0.0, 0.0], 0.0).unwrap().is_nan());
        assert!(gain_to_pain(&[0.0, 0.0]).unwrap().is_nan());
        assert!(downside_deviation(&[], 0.0, 12.0).unwrap().is_nan());
    }

    #[test]
    fn downside_all_observation_denominator_and_any_finite_mar() {
        let returns = [0.02, 0.0, -0.01];
        assert!((downside_deviation(&returns, 0.0, 12.0).unwrap() - 0.02).abs() < 1e-15);
        assert!((sortino(&returns, 0.0, 12.0).unwrap() - 2.0).abs() < 1e-14);
        assert_eq!(downside_deviation(&returns, -2.0, 12.0).unwrap(), 0.0);
        assert_eq!(sortino(&returns, -2.0, 12.0).unwrap(), f64::INFINITY);
    }

    #[test]
    fn underflow_cannot_manufacture_zero_in_a_positive_ratio() {
        let smallest = f64::from_bits(1);
        assert!(omega_ratio(&[-0.75, -0.75, -0.75, smallest], 0.0).is_err());
    }

    #[test]
    fn empty_history_does_not_hide_invalid_coupon_context() {
        let context = DayCountContext {
            frequency: Some(finstack_quant_core::dates::Tenor::new(1, TenorUnit::Days).unwrap()),
            ..DayCountContext::default()
        };
        assert!(
            validate_cagr_context(CagrDayCount::DayCount(DayCount::ActActIsma), context).is_err()
        );
        assert!(geometric_mean(&[f64::from_bits(1), 0.0]).is_err());
    }

    #[test]
    fn dated_cagr_default_is_fixed_365_and_terminal_is_exact() {
        let start = Date::from_calendar_date(2024, Month::January, 1).unwrap();
        let end = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let c = cagr(
            &[0.1],
            start,
            end,
            CagrDayCount::default(),
            DayCountContext::default(),
        )
        .unwrap();
        assert!((c - 0.09971358593414137).abs() < 1e-14);
        assert_eq!(
            cagr(
                &[-1.0],
                start,
                end,
                CagrDayCount::default(),
                DayCountContext::default()
            )
            .unwrap(),
            -1.0
        );
        assert_eq!(geometric_mean(&[0.1, -1.0]).unwrap(), -1.0);
        assert!(
            cagr(
                &[],
                start,
                end,
                CagrDayCount::DayCount(DayCount::Bus252),
                DayCountContext::default()
            )
            .is_err()
        );
    }
}
