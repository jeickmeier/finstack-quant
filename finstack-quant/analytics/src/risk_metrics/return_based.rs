//! Validated return means, sample risk and explicitly selected reward ratios.

use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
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
    if len < 2 {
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
    let mut chunks = mid.chunks_exact(8);
    for c in &mut chunks {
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
    for &r in chunks.remainder() {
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

    let mut sq0 = 0.0_f64;
    let mut sq1 = 0.0_f64;
    let mut sq2 = 0.0_f64;
    let mut sq3 = 0.0_f64;
    let mut sr0 = 0.0_f64;
    let mut sr1 = 0.0_f64;
    let mut sr2 = 0.0_f64;
    let mut sr3 = 0.0_f64;
    let mut chunks2 = returns.chunks_exact(8);
    for c in &mut chunks2 {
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
    for &r in chunks2.remainder() {
        let d = (r - origin) - mean_dx;
        sq0 = d.mul_add(d, sq0);
        sr0 += d;
    }
    let sum_sq = (sq0 + sq1) + (sq2 + sq3);
    let sum_r = (sr0 + sr1) + (sr2 + sr3);
    let ss = sum_sq - (sum_r * sum_r) / n;
    let sd = (ss / ((len - 1) as f64)).sqrt();
    if !ss.is_finite()
        || ss <= f64::EPSILON.sqrt() * sum_sq
        || !sd.is_normal()
        || sd <= 1e-100
        || sd >= 1e100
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
            return Ok(val);
        }
    }
    validate_history(returns)?;
    Ok(stats::scaled_std_dev(returns, true, periods_per_year.sqrt())?.unwrap_or(f64::NAN))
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
    let value = (n.abs().ln() - d.ln()).exp().copysign(n);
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
    if let Some((origin, mean_dx, mean_abs_dx, sd)) = fast_history_mean_dx_sd(returns)? {
        let base = origin - cash;
        let excess_mean = base + mean_dx;
        let scale = base.abs() + mean_abs_dx;
        if sd > 0.0
            && (mean_dx == 0.0 || mean_dx.abs() > 1e-3 * mean_abs_dx)
            && (scale == 0.0 || excess_mean.abs() > 1e-3 * scale)
        {
            let ratio = (excess_mean / sd) * periods_per_year.sqrt();
            if ratio.is_finite() && (ratio != 0.0 || excess_mean == 0.0) {
                return Ok(ratio);
            }
        }
    }
    validate_history(returns)?;
    let outcome = stats::excess_risk_ratio(returns, cash, true, periods_per_year.sqrt())?;
    Ok(map_ratio_outcome(outcome))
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
    let cf = super::tail_risk::cornish_fisher_var(returns, confidence, None)?;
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
    use time::Month;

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
        assert!((tiny / 1e-200 - 2.0_f64.sqrt()).abs() < 1e-14);
        assert!((sharpe(&[0.0, 1e308], 0.0, 12.0).unwrap() - 6.0_f64.sqrt()).abs() < 1e-14);
        assert!(volatility(&[0.0, 1e308], 12.0).is_err());
        assert!(mean_return(&[0.0, 1e308], true, 12.0).is_err());
        assert_eq!(mean_return(&[1e308, 1e308], false, 1.0).unwrap(), 1e308);
        let smallest = f64::from_bits(1);
        let scaled_mean = mean_return(&[smallest, 0.0], true, 1e308).unwrap();
        assert!((scaled_mean / (smallest * 1e308) - 0.5).abs() < 1e-14);
    }

    #[test]
    fn signed_cancellation_preserves_a_resolved_nonzero_reward() {
        let returns = [1.0, 1e-20, -1.0];
        let expected_mean = 1e-20 / 3.0;
        assert!((mean_return(&returns, false, 1.0).unwrap() / expected_mean - 1.0).abs() < 1e-14);
        assert!((sharpe(&returns, 0.0, 1.0).unwrap() / expected_mean - 1.0).abs() < 1e-14);
        assert!((gain_to_pain(&returns).unwrap() / 1e-20 - 1.0).abs() < 1e-14);
    }

    #[test]
    fn cancelled_subnormal_reward_survives_requested_annual_scaling() {
        let smallest = f64::from_bits(1);
        let returns = [1.0, smallest, -1.0];
        assert!(mean_return(&returns, false, 1.0).is_err());
        let expected_mean = smallest * (1e308 / 3.0);
        let actual_mean = mean_return(&returns, true, 1e308).unwrap();
        assert!((actual_mean / expected_mean - 1.0).abs() < 1e-14);
        assert!(sharpe(&returns, 0.0, 1.0).is_err());
        let expected_sharpe = smallest * (1e154 / 3.0);
        let actual_sharpe = sharpe(&returns, 0.0, 1e308).unwrap();
        assert!((actual_sharpe / expected_sharpe - 1.0).abs() < 1e-14);
        let expected_sortino = smallest * (1e154 / 3.0_f64.sqrt());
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
