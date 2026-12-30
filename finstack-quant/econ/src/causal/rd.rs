//! Local polynomial regression discontinuity with a higher-order bias estimate.
//!
//! Calonico, Cattaneo and Titiunik (2014), Econometrica 82, sections 2 and 3.2.

use finstack_quant_core::math::elementary;
use finstack_quant_core::math::{stats::LeastSquares, summation::neumaier_sum};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Specification for a sharp or fuzzy discontinuity at a single score cutoff.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RdSpec {
    /// Finite score at which assignment changes. Ties belong to the right side.
    pub cutoff: f64,
    /// Positive finite half-width of the local-linear fit, in score units.
    pub bandwidth: f64,
    /// Positive finite half-width of the local-quadratic pilot, in score units.
    pub bias_bandwidth: f64,
    /// Two-sided normal interval coverage, strictly between zero and one.
    pub level: f64,
}

/// Right-minus-left discontinuity and pointwise normal intervals with HC0 errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RdFit {
    /// Local polynomial outcome jump, divided by the treatment jump for fuzzy designs.
    pub estimate: f64,
    /// Conventional HC0 standard error in effect units.
    pub std_error: f64,
    /// Lower endpoint of the conventional interval.
    pub lower: f64,
    /// Upper endpoint of the conventional interval.
    pub upper: f64,
    /// Estimate with the leading local polynomial bias removed.
    pub bias_corrected: f64,
    /// HC0 standard error accounting for estimation of the bias.
    pub robust_std_error: f64,
    /// Lower endpoint of the robust bias-corrected interval.
    pub robust_lower: f64,
    /// Upper endpoint of the robust bias-corrected interval.
    pub robust_upper: f64,
    /// Uncorrected outcome discontinuity in outcome units.
    pub outcome_jump: f64,
    /// Uncorrected first-stage discontinuity, absent for sharp designs.
    pub treatment_jump: Option<f64>,
    /// Conventional HC0 first-stage standard error, absent for sharp designs.
    pub treatment_std_error: Option<f64>,
    /// True when the fuzzy first-stage normal interval includes zero.
    pub weak_treatment: bool,
    /// Running-variable cutoff, assigned to the right side on equality.
    pub cutoff: f64,
    /// Local-linear estimation half-width in the original running-variable units.
    pub bandwidth: f64,
    /// Local-quadratic bias estimation half-width in the original running-variable units.
    pub bias_bandwidth: f64,
    /// Two-sided coverage probability for both intervals.
    pub level: f64,
    /// Estimation observations strictly below the cutoff.
    pub n_left: usize,
    /// Estimation observations at or above the cutoff.
    pub n_right: usize,
    /// Number of distinct scores on the left in the estimation sample.
    pub distinct_left: usize,
    /// Number of distinct scores on the right in the estimation sample.
    pub distinct_right: usize,
    /// Pilot observations strictly below the cutoff.
    pub pilot_n_left: usize,
    /// Pilot observations at or above the cutoff.
    pub pilot_n_right: usize,
    /// Number of distinct scores on the left in the pilot sample.
    pub pilot_distinct_left: usize,
    /// Number of distinct scores on the right in the pilot sample.
    pub pilot_distinct_right: usize,
    /// Zero-based original indices with positive estimation kernel weights.
    pub rows: Vec<usize>,
    /// Zero-based original indices with positive pilot kernel weights.
    pub pilot_rows: Vec<usize>,
}

/// Estimate a sharp or fuzzy regression discontinuity with triangular kernels.
///
/// The local-linear jump compares right and left intercepts. The quadratic
/// pilot estimates its leading bias. Fuzzy designs linearize the ratio at
/// the conventional jumps, accounting for the joint variation of outcome
/// and treatment. A weak first stage can invalidate the normal approximation.
/// Interpreting the jump as causal requires continuity at the cutoff and,
/// for a fuzzy local treatment effect, exclusion and monotone take-up.
///
/// # Arguments
///
/// * `score` - Finite running-variable values in the same units as the cutoff and
///   both bandwidths. Give one value per observation. Values equal to the cutoff
///   belong to the right side.
/// * `y` - One finite outcome in common units per score, in matching row order. The
///   sharp effect is the right-side minus left-side outcome jump.
/// * `treatment` - Use `None` for sharp assignment at the cutoff. For a fuzzy design
///   give one finite realized treatment receipt per score. The effect is expressed in
///   outcome units per unit of treatment received.
/// * `spec` - [`crate::RdSpec`] fixes the assignment cutoff, positive local-linear
///   and quadratic pilot half-widths in score units, and two-sided interval coverage
///   as a fraction in (0, 1). Each window excludes its zero-weight boundaries and
///   needs distinct score values on both sides.
///
/// # Returns
///
/// Conventional and bias-corrected effects with separate uncertainty and
/// row indices for the two bandwidths. In fuzzy designs, inspect the
/// first-stage jump and `weak_treatment` before interpreting the ratio.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{rd, RdSpec};
///
/// let design = RdSpec { cutoff: 0., bandwidth: 6., bias_bandwidth: 6., level: 0.95 };
/// let fit = rd(
///     &[-5., -4., -3., -2., -1., 0., 1., 2., 3., 4.],
///     &[-3., -2., -2., -0.5, 1., 4., 5., 5.5, 7., 7.5],
///     None, &design,
/// )?;
/// assert!(fit.treatment_jump.is_none());
/// assert_eq!(fit.n_right, 5);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns a validation error for invalid inputs, insufficient local support,
/// excessive workspace or a numerically unidentified treatment jump. Returns
/// a computation error if a finite result cannot be represented.
///
/// # References
///
/// Calonico, Cattaneo and Titiunik (2014), [Robust Nonparametric Confidence
/// Intervals for Regression-Discontinuity Designs](https://rdpackages.github.io/references/Calonico-Cattaneo-Titiunik_2014_ECMA.pdf).
/// The local-linear and quadratic pilot bandwidths are supplied by the caller.
pub fn rd(score: &[f64], y: &[f64], treatment: Option<&[f64]>, spec: &RdSpec) -> Result<RdFit> {
    polynomial_rd(
        score,
        y,
        treatment,
        spec,
        1,
        crate::CutoffKernel::Triangular,
    )
}

pub(crate) fn polynomial_rd(
    score: &[f64],
    y: &[f64],
    treatment: Option<&[f64]>,
    spec: &RdSpec,
    degree: usize,
    kernel: crate::CutoffKernel,
) -> Result<RdFit> {
    let critical = crate::normal_critical(spec.level)?;
    if score.len() != y.len() || treatment.is_some_and(|d| d.len() != y.len()) {
        return Err(Error::Validation(
            "RD requires aligned score, outcome and treatment rows".into(),
        ));
    }
    if !spec.cutoff.is_finite()
        || [spec.bandwidth, spec.bias_bandwidth]
            .iter()
            .any(|h| !h.is_finite() || *h <= 0.0)
    {
        return Err(Error::Validation(
            "RD requires a finite cutoff and positive finite bandwidths".into(),
        ));
    }
    // Peak row cost includes both index sets, retained local fits, the active
    // design, coefficient weights and scratch for the up to four-column thin SVD.
    crate::check_workspace(
        score
            .len()
            .saturating_mul(if degree == 1 { 64 } else { 90 }),
    )?;
    let mut rows = Vec::new();
    let mut pilot_rows = Vec::new();
    let mut sides = [Vec::new(), Vec::new()];
    for (i, &value) in score.iter().enumerate() {
        let d = treatment.map_or(0.0, |d| d[i]);
        if !value.is_finite() || !y[i].is_finite() || !d.is_finite() {
            return Err(Error::Validation(format!(
                "RD requires finite inputs at row {i}"
            )));
        }
        let delta = value - spec.cutoff;
        let h = kernel.weight(delta, spec.bandwidth);
        let b = kernel.weight(delta, spec.bias_bandwidth);
        if h > 0.0 {
            rows.push(i);
        }
        if b > 0.0 {
            pilot_rows.push(i);
        }
        if h > 0.0 || b > 0.0 {
            sides[usize::from(value >= spec.cutoff)].push(Point {
                x: delta,
                score: value,
                y: y[i],
                d,
                h,
                b,
            });
        }
    }
    let left = Side::fit(&mut sides[0], "left", degree)?;
    let right = Side::fit(&mut sides[1], "right", degree)?;
    let outcome_jump = crate::ensure_finite_computation(right.main.y - left.main.y, FINITE_ERROR)?;
    let fuzzy = treatment.is_some();
    let denominator = if fuzzy {
        let jump = crate::ensure_finite_computation(right.main.d - left.main.d, FINITE_ERROR)?;
        // Guard cancellation relative to the scale of the first-stage smoother.
        let scale =
            crate::ensure_finite_computation(left.main.scale + right.main.scale, FINITE_ERROR)?;
        if jump.abs() <= 64.0 * f64::EPSILON * scale {
            return Err(Error::Validation(
                "Fuzzy RD treatment jump is numerically zero".into(),
            ));
        }
        jump
    } else {
        1.0
    };
    let estimate = crate::ensure_finite_computation(outcome_jump / denominator, FINITE_ERROR)?;
    let ratio = if fuzzy { estimate } else { 0.0 };
    // The CCT fuzzy correction uses the gradient of the original ratio,
    // never a ratio of separately bias-corrected jumps.
    let bias = crate::ensure_finite_computation(
        (right.bias(ratio) - left.bias(ratio)) / denominator,
        FINITE_ERROR,
    )?;
    let bias_corrected = crate::ensure_finite_computation(estimate - bias, FINITE_ERROR)?;
    let mut std_error = 0.0_f64;
    let mut robust_std_error = 0.0_f64;
    let mut first_stage = 0.0_f64;
    for side in [&left, &right] {
        for (main, pilot) in side.main.scores.iter().zip(&side.pilot.scores) {
            let corrected = (-side.moment).mul_add(pilot.weight, main.weight);
            std_error = elementary::hypot(
                std_error,
                crate::ensure_finite_computation(
                    main.weight * main.residual(ratio) / denominator,
                    FINITE_ERROR,
                )?,
            );
            robust_std_error = elementary::hypot(
                robust_std_error,
                crate::ensure_finite_computation(
                    corrected * pilot.residual(ratio) / denominator,
                    FINITE_ERROR,
                )?,
            );
            first_stage = elementary::hypot(
                first_stage,
                crate::ensure_finite_computation(main.weight * main.d, FINITE_ERROR)?,
            );
        }
    }
    let (lower, upper) = interval(estimate, std_error, critical)?;
    let (robust_lower, robust_upper) = interval(bias_corrected, robust_std_error, critical)?;
    Ok(RdFit {
        estimate,
        std_error,
        lower,
        upper,
        bias_corrected,
        robust_std_error,
        robust_lower,
        robust_upper,
        outcome_jump,
        treatment_jump: fuzzy.then_some(denominator),
        treatment_std_error: fuzzy.then_some(first_stage),
        weak_treatment: fuzzy
            && denominator.abs()
                <= crate::ensure_finite_computation(critical * first_stage, FINITE_ERROR)?,
        cutoff: spec.cutoff,
        bandwidth: spec.bandwidth,
        bias_bandwidth: spec.bias_bandwidth,
        level: spec.level,
        n_left: left.main.n,
        n_right: right.main.n,
        distinct_left: left.main.distinct,
        distinct_right: right.main.distinct,
        pilot_n_left: left.pilot.n,
        pilot_n_right: right.pilot.n,
        pilot_distinct_left: left.pilot.distinct,
        pilot_distinct_right: right.pilot.distinct,
        rows,
        pilot_rows,
    })
}

const FINITE_ERROR: &str = "RD arithmetic exceeded finite range";

fn interval(value: f64, se: f64, critical: f64) -> Result<(f64, f64)> {
    Ok((
        crate::ensure_finite_computation((-critical).mul_add(se, value), FINITE_ERROR)?,
        crate::ensure_finite_computation(critical.mul_add(se, value), FINITE_ERROR)?,
    ))
}

fn evaluate(coefficients: &[f64], x: f64) -> f64 {
    coefficients
        .iter()
        .rev()
        .fold(0.0_f64, |value, &b| value.mul_add(x, b))
}

struct Point {
    x: f64,
    score: f64,
    y: f64,
    d: f64,
    h: f64,
    b: f64,
}

struct Score {
    weight: f64,
    y: f64,
    d: f64,
}

impl Score {
    fn residual(&self, ratio: f64) -> f64 {
        (-ratio).mul_add(self.d, self.y)
    }
}

struct Side {
    main: Local,
    pilot: Local,
    moment: f64,
}

impl Side {
    fn fit(points: &mut [Point], label: &str, degree: usize) -> Result<Self> {
        // Scale by observed distances so a very wide window does not cause
        // a polynomial regressor to underflow on a narrow score support.
        let radius = points.iter().map(|p| p.x.abs()).fold(0.0, f64::max);
        if radius > 0.0 {
            for p in points.iter_mut() {
                p.x /= radius;
            }
        }
        let main = Local::fit(points, label, false, degree)?;
        let pilot = Local::fit(points, label, true, degree + 1)?;
        // Shared score units cancel between the first omitted power of the
        // main fit and its pilot coefficient, even when h != b.
        let moment = neumaier_sum(
            main.scores
                .iter()
                .zip(points.iter())
                .map(|(s, p)| s.weight * elementary::powi(p.x, degree as i32 + 1)),
        )?;
        Ok(Self {
            main,
            pilot,
            moment,
        })
    }

    fn bias(&self, ratio: f64) -> f64 {
        self.moment * (-ratio).mul_add(self.pilot.d, self.pilot.y)
    }
}

struct Local {
    n: usize,
    distinct: usize,
    y: f64,
    d: f64,
    scale: f64,
    scores: Vec<Score>,
}

impl Local {
    fn fit(points: &[Point], label: &str, pilot: bool, degree: usize) -> Result<Self> {
        let kernel = |p: &Point| if pilot { p.b } else { p.h };
        let mut design = Vec::with_capacity(degree * points.len());
        let mut weights = Vec::with_capacity(points.len());
        let mut outcome = Vec::with_capacity(points.len());
        let mut treatment = Vec::with_capacity(points.len());
        let mut support = Vec::with_capacity(points.len());
        for p in points.iter().filter(|p| kernel(p) > 0.0) {
            for power in 1..=degree {
                design.push(elementary::powi(p.x, power as i32));
            }
            weights.push(kernel(p));
            outcome.push(p.y);
            treatment.push(p.d);
            support.push((p.score + 0.0).to_bits());
        }
        support.sort_unstable();
        support.dedup();
        let n = weights.len();
        let distinct = support.len();
        if distinct <= degree || n <= degree + 1 {
            return Err(Error::Validation(format!(
                "RD {label} degree {degree} has insufficient support ({n} observations, {distinct} distinct scores)"
            )));
        }
        let fit = LeastSquares::fit(&design, degree, &outcome, true, Some(&weights))?;
        let influence = fit.coefficient_weights()?;
        // Apply the same coefficient map to treatment. Centring around a
        // local receipt makes any constant first stage exact, including zero.
        let origin = treatment[0];
        let mut receipt = [0.0; 4];
        for (coef, row) in receipt.iter_mut().zip(influence.chunks_exact(n)) {
            *coef = neumaier_sum(row.iter().zip(&treatment).map(|(a, d)| a * (d - origin)))?;
        }
        receipt[0] = crate::ensure_finite_computation(receipt[0] + origin, FINITE_ERROR)?;
        let target = if pilot { degree } else { 0 };
        let beta = fit.coefficients();
        let scale = neumaier_sum(
            influence[..n]
                .iter()
                .zip(&treatment)
                .map(|(a, d)| (a * d).abs()),
        )?;
        let mut scores = Vec::with_capacity(points.len());
        let mut i = 0;
        for p in points {
            // RBC weights live on the union of windows. For h > b, evaluate
            // the pilot polynomial on the extra observations in the h window.
            let (weight, y) = if kernel(p) > 0.0 {
                let row = (influence[target * n + i], fit.residuals()[i]);
                i += 1;
                row
            } else if pilot {
                (
                    0.0,
                    crate::ensure_finite_computation(p.y - evaluate(beta, p.x), FINITE_ERROR)?,
                )
            } else {
                scores.push(Score {
                    weight: 0.0,
                    y: 0.0,
                    d: 0.0,
                });
                continue;
            };
            let d = crate::ensure_finite_computation(
                p.d - evaluate(&receipt[..=degree], p.x),
                FINITE_ERROR,
            )?;
            scores.push(Score { weight, y, d });
        }
        Ok(Self {
            n,
            distinct,
            y: beta[target],
            d: receipt[target],
            scale,
            scores,
        })
    }
}
